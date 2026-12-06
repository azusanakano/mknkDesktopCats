import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import {createRequire} from 'node:module';

const require = createRequire(import.meta.url);
const sharp = require(process.env.CODEX_PRIMARY_RUNTIME_NODE_MODULES
  ? path.join(process.env.CODEX_PRIMARY_RUNTIME_NODE_MODULES, 'sharp') : 'sharp');
const artwork = new URL('../art_source/icon/', import.meta.url);
const original = fs.readFileSync(new URL('mknkDesktopCats.png', artwork));
const {data: master, info} = await sharp(original).ensureAlpha().raw().toBuffer({resolveWithObject: true});
const ico = fs.readFileSync(new URL('mknkDesktopCats.ico', artwork));
const sizes = [16, 20, 24, 32, 40, 48, 64, 128, 256];
assert.equal(ico.readUInt16LE(4), sizes.length);
for (const [index, size] of sizes.entries()) {
  const entry = 6 + index * 16;
  assert.equal(ico[entry] || 256, size);
  const start = ico.readUInt32LE(entry + 12);
  const image = ico.subarray(start, start + ico.readUInt32LE(entry + 8));
  const frame = await sharp(image).ensureAlpha().raw().toBuffer({resolveWithObject: true});
  assert.equal(frame.info.width, size);
  assert.equal(frame.info.height, size);
  for (let y = 0; y < size; y++) {
    const sy = Math.floor((y + 0.5) * info.height / size);
    for (let x = 0; x < size; x++) {
      const sx = Math.floor((x + 0.5) * info.width / size);
      assert.equal(frame.data.readUInt32LE((y * size + x) * 4),
        master.readUInt32LE((sy * info.width + sx) * 4), `Different artwork at ${size}px (${x}, ${y})`);
    }
  }
}
console.log('App icon: all nine ICO images match the same complete pixel-art original.');
