import {execFileSync} from 'node:child_process';
import {createHash} from 'node:crypto';
import {createRequire} from 'node:module';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';

const require = createRequire(import.meta.url);
const sharp = require(process.env.CODEX_PRIMARY_RUNTIME_NODE_MODULES
  ? path.join(process.env.CODEX_PRIMARY_RUNTIME_NODE_MODULES, 'sharp') : 'sharp');
const side = 224;
const frameBytes = side * side * 4;

// Read the same premultiplied pixels that the executable embeds.
function unpackFrame(blob, frame) {
  const pixels = Buffer.alloc(425 * 425 * 4);
  let pos = blob.readUInt32LE(28 + 8 * frame);
  const end = pos + blob.readUInt32LE(32 + 8 * frame);
  let dest = 0;
  while (pos < end) {
    const tag = blob[pos++];
    const length = (tag & 127) * 4;
    if (!(tag & 128)) {
      blob.copy(pixels, dest, pos, pos + length);
      pos += length;
    }
    dest += length;
  }
  if (pos !== end || dest !== pixels.length) throw new Error('Invalid sprite data');
  return pixels;
}

function toRgba(bgra) {
  const rgba = Buffer.from(bgra);
  for (let p = 0; p < rgba.length; p += 4) {
    const alpha = bgra[p + 3];
    if (!alpha) continue;
    for (let c = 0; c < 3; ++c) rgba[p + c] = Math.round(bgra[p + 2 - c] * 255 / alpha);
  }
  return rgba;
}

export async function buildGesturePreviews(project) {
  const scratch = fs.mkdtempSync(path.join(os.tmpdir(), 'mknk-gesture-preview-'));
  try {
    const windows = process.platform === 'win32';
    const helper = path.join(scratch, windows ? 'preview.exe' : 'preview');
    const source = path.resolve(project, 'tools/render_gesture_preview.c');
    if (windows) execFileSync('cl.exe', ['/nologo', '/utf-8', '/O2', '/std:c11', source, '/Fe' + helper], {cwd: scratch});
    else execFileSync(process.env.CC || 'cc', ['-std=c11', '-O2', source, '-o', helper], {cwd: scratch});
    const blob = fs.readFileSync(path.join(project, 'build/assets/sprites.rle'));
    const frameCount = blob.readUInt32LE(20);
    const cats = [];
    for (const cat of [0, 1]) {
      const frames = [], indexByHash = new Map(), actions = {};
      const base = cat * frameCount;
      const sit = unpackFrame(blob, base + 8);
      const portraits = {paw: unpackFrame(blob, base + 11), type: unpackFrame(blob, base + 14)};
      for (const action of ['sit', 'paw', 'tilt', 'bow', 'look', 'review', 'type']) {
        const output = execFileSync(helper, [String(cat), action], {
          input: portraits[action] || sit,
          maxBuffer: 128 * 1024 * 1024, windowsHide: true
        });
        if (!output.length || output.length % frameBytes) throw new Error('Incomplete gesture preview: ' + action);
        actions[action] = [];
        for (let start = 0; start < output.length; start += frameBytes) {
          const bgra = output.subarray(start, start + frameBytes);
          const key = createHash('sha256').update(bgra).digest('hex');
          if (!indexByHash.has(key)) {
            indexByHash.set(key, frames.length);
            frames.push(toRgba(bgra));
          }
          actions[action].push(indexByHash.get(key));
        }
      }
      const columns = Math.ceil(Math.sqrt(frames.length));
      const width = columns * side, height = Math.ceil(frames.length / columns) * side;
      const atlas = Buffer.alloc(width * height * 4);
      for (const [index, frame] of frames.entries()) {
        const x = index % columns * side, y = Math.floor(index / columns) * side;
        for (let row = 0; row < side; ++row) {
          frame.copy(atlas, ((y + row) * width + x) * 4, row * side * 4, (row + 1) * side * 4);
        }
      }
      const webp = await sharp(atlas, {raw: {width, height, channels: 4}}).webp({lossless: true, effort: 2}).toBuffer();
      cats.push({side, columns, actions, image: 'data:image/webp;base64,' + webp.toString('base64')});
    }
    return cats;
  } finally {
    fs.rmSync(scratch, {recursive: true, force: true});
  }
}
