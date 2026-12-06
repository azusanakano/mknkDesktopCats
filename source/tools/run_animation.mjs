import fs from 'node:fs';
import path from 'node:path';

const header = fs.readFileSync(new URL('../src/run_animation.h', import.meta.url), 'utf8');
export const RUN_STRIDE = Number(header.match(/^#define RUN_STRIDE (\d+)u?$/m)[1]);
export const RUN_POSES = Number(header.match(/^#define RUN_POSES (\d+)u?$/m)[1]);
export const RUN_COLUMNS = 4;

// One-based drawing numbers on the original 4 x 4 sheets, in playback order.
// Each cat uses a single registration for the entire stride, including flight.
const layouts = {
  yuri:       {top: 40, order: [1, 2, 13, 14, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 15, 16]},
  onyankopon: {top: 32, order: [2, 16, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 1, 15]},
};
const origins = [0, 314, 627, 941];

export async function importRun(sharp, sourceDir, name, cellSize) {
  const file = path.join(sourceDir, name + '_run_sheet.png');
  const {data, info} = await sharp(file).raw().toBuffer({resolveWithObject: true});
  if (info.width !== 1254 || info.height !== 1254 || info.channels !== 4)
    throw new Error('Unexpected run sheet geometry: ' + file);

  // Remove the residual near-transparent matte on the PNG. Use one alpha
  // transfer for the entire sheet so fine fur keeps its antialiased edge.
  for (let p = 3; p < data.length; p += 4)
    data[p] = Math.max(0, Math.min(255, Math.round((data[p] - 4) * 255 / 249)));

  const sheet = sharp(data, {raw: {width: info.width, height: info.height, channels: 4}});
  const {top, order} = layouts[name];
  if (order.length !== RUN_POSES) throw new Error('Run sheet and playback frame counts differ');
  const frames = [];
  for (const drawing of order) {
    const index = drawing - 1;
    const crop = {left: origins[index % RUN_COLUMNS], top: origins[Math.floor(index / RUN_COLUMNS)] + 32,
      width: 312, height: 249};
    // Fit the complete drawing at exactly 4/3 scale, then pad to the runtime cell.
    const frame = await sheet.clone().extract(crop).resize(416, 332, {kernel: 'lanczos3'})
      .extend({left: 4, right: cellSize - 416 - 4, top, bottom: cellSize - 332 - top,
        background: {r: 0, g: 0, b: 0, alpha: 0}})
      .raw().toBuffer();
    frames.push(frame);
  }
  return frames;
}
