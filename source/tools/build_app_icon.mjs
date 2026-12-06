import fs from 'node:fs';
import path from 'node:path';
import {createRequire} from 'node:module';

const require = createRequire(import.meta.url);
const sharp = require(process.env.CODEX_PRIMARY_RUNTIME_NODE_MODULES
  ? path.join(process.env.CODEX_PRIMARY_RUNTIME_NODE_MODULES, 'sharp') : 'sharp');
const [input, output] = process.argv.slice(2);
if (!input || !output) throw new Error('usage: build_app_icon.mjs <master.png> <output.ico>');
const original = fs.readFileSync(input);
const {data, info} = await sharp(original).ensureAlpha().raw().toBuffer({resolveWithObject: true});
if (info.width !== info.height) throw new Error('Expected a square icon master');

const sizes = [16, 20, 24, 32, 40, 48, 64, 128, 256];
const directory = Buffer.alloc(6 + 16 * sizes.length);
directory.writeUInt16LE(1, 2); // ICO
directory.writeUInt16LE(sizes.length, 4);
const images = [];
let offset = directory.length;
for (const [i, size] of sizes.entries()) {
  let image = original;
  if (size !== info.width) {
    // Sample the centre of every destination pixel to preserve the original palette and silhouette.
    const pixels = Buffer.alloc(size * size * 4);
    for (let y = 0; y < size; y++) {
      const sy = Math.floor((y + 0.5) * info.height / size);
      for (let x = 0; x < size; x++) {
        const sx = Math.floor((x + 0.5) * info.width / size);
        const src = (sy * info.width + sx) * 4;
        data.copy(pixels, (y * size + x) * 4, src, src + 4);
      }
    }
    image = await sharp(pixels, {raw: {width: size, height: size, channels: 4}})
      .png({compressionLevel: 9}).toBuffer();
  }
  const entry = 6 + i * 16;
  directory[entry] = directory[entry + 1] = size === 256 ? 0 : size;
  directory.writeUInt16LE(1, entry + 4);
  directory.writeUInt16LE(32, entry + 6);
  directory.writeUInt32LE(image.length, entry + 8);
  directory.writeUInt32LE(offset, entry + 12);
  images.push(image);
  offset += image.length;
}
const temporary = output + '.' + process.pid + '.tmp';
try {
  fs.writeFileSync(temporary, Buffer.concat([directory, ...images]));
  fs.renameSync(temporary, output);
} finally {
  fs.rmSync(temporary, {force: true});
}
