//! Convert a single transparent portrait or a sheet of complete poses.
//! GDI+ supplies straight BGRA. The layer cache expects premultiplied BGRA.
use crate::{gesture::Pixel, sprites::SIDE};

pub(crate) use crate::gesture::VISIBLE_ALPHA;
const FRAME: usize = SIDE * SIDE;
const BAD_IMAGE: i32 = -1;
pub(crate) const BAD_ALPHA: i32 = -2;
pub(crate) const BAD_FULL_GRID: i32 = -4;
pub(crate) const BAD_SHEET_WIDTH: i32 = -8;
pub(crate) const BAD_WALK_GRID: i32 = -9;

// Only these two exact aspect ratios are reserved for animation sheets.
pub fn cat_frame_count(w: u32, h: u32) -> i32 {
    if !(64..=4096).contains(&w) || !(64..=4096).contains(&h) {
        return BAD_IMAGE;
    }
    if w == 2 * h || h == 2 * w {
        if w % 4 != 0 || w < 256 {
            return BAD_SHEET_WIDTH;
        }
        if w > h { 8 } else { 31 }
    } else {
        1
    }
}

struct Area {
    x: usize,
    y: usize,
    w: usize,
    h: usize,
}

fn draw(src: &[Pixel], stride: usize, crop: Area, dest: &mut [Pixel], target: Area) {
    for y in 0..target.h {
        let sy = crop.y + (2 * y + 1) * crop.h / (2 * target.h);
        let start = (target.y + y) * SIDE + target.x;
        for (x, out) in dest[start..start + target.w].iter_mut().enumerate() {
            let sx = crop.x + (2 * x + 1) * crop.w / (2 * target.w);
            let [b, g, r, a] = src[sy * stride + sx];
            let premul = |c: u8| ((c as u32 * a as u32 + 127) / 255) as u8;
            *out = [premul(b), premul(g), premul(r), a];
        }
    }
}

pub(crate) fn prepare(pixels: &[Pixel], w: usize, h: usize, dest: &mut [Pixel]) -> i32 {
    let count = cat_frame_count(w as u32, h as u32);
    // A pose can be absent on the sheet or disappear when scaled down.
    let missing_pose = match count {
        1 => BAD_ALPHA,
        8 => BAD_WALK_GRID,
        31 => BAD_FULL_GRID,
        error => return error,
    };
    if pixels.len() != w * h || dest.len() != count as usize * FRAME {
        return BAD_IMAGE;
    }
    let grid = count != 1;
    let (cw, ch) = if grid { (w / 4, w / 4) } else { (w, h) };
    let mut frames = dest.chunks_exact_mut(FRAME);
    for slot in 0..(w / cw) * (h / ch) {
        let (ox, oy) = (slot % (w / cw) * cw, slot / (w / cw) * ch);
        let (mut left, mut top, mut right, mut bottom) = (cw, ch, 0, 0);
        let (mut visible, mut clear) = (0, 0);
        for y in 0..ch {
            let start = (oy + y) * w + ox;
            for (x, p) in pixels[start..start + cw].iter().enumerate() {
                if p[3] < 8 {
                    clear += 1;
                }
                if p[3] >= VISIBLE_ALPHA {
                    visible += 1;
                    left = left.min(x);
                    top = top.min(y);
                    right = right.max(x + 1);
                    bottom = bottom.max(y + 1);
                }
            }
        }
        if slot == 15 {
            if visible > 0 {
                return BAD_FULL_GRID;
            }
            continue;
        }
        // Require both transparent padding and a visible subject in every
        // used cell. Ignore isolated flecks and nearly transparent noise.
        if clear < cw * ch / 32 {
            return BAD_ALPHA;
        }
        if visible < cw * ch / 256 {
            return missing_pose;
        }
        let Some(frame) = frames.next() else {
            return BAD_IMAGE;
        };
        if grid {
            // Registration is shared across all poses, including airborne ones.
            draw(
                pixels,
                w,
                Area {
                    x: ox,
                    y: oy,
                    w: cw,
                    h: ch,
                },
                frame,
                Area {
                    x: 0,
                    y: 0,
                    w: SIDE,
                    h: SIDE,
                },
            );
        } else {
            let (sw, sh) = (right - left, bottom - top);
            let (dw, dh) = if sw * 320 > sh * 400 {
                (400, (sh * 400 / sw).max(1))
            } else {
                ((sw * 320 / sh).max(1), 320)
            };
            frame.fill([0; 4]);
            draw(
                pixels,
                w,
                Area {
                    x: left,
                    y: top,
                    w: sw,
                    h: sh,
                },
                frame,
                Area {
                    x: (SIDE - dw) / 2,
                    y: 349 - dh,
                    w: dw,
                    h: dh,
                },
            );
        }
        // A fine transparent pattern can lose every visible sample on resize.
        if !frame.iter().any(|pixel| pixel[3] >= VISIBLE_ALPHA) {
            return missing_pose;
        }
    }
    count
}

#[cfg(test)]
mod tests {
    use super::*;
    const CLEAR: Pixel = [0; 4];
    const INK: Pixel = [220, 128, 0, 128];

    #[test]
    fn centers_single_body_on_the_floor_and_premultiplies_translucent_fur() {
        let mut src = vec![CLEAR; 100 * 100];
        for y in 1..61 {
            src[y * 100 + 10..y * 100 + 40].fill(INK);
        }
        let mut dest = vec![CLEAR; SIDE * SIDE];
        assert_eq!(prepare(&src, 100, 100, &mut dest), 1);
        assert_eq!(dest[348 * SIDE + 212], [110, 64, 0, 128]);
        assert_eq!(dest[348 * SIDE + 120], CLEAR);
        assert!(dest[349 * SIDE..].iter().all(|p| *p == CLEAR));
        let drawn = dest.iter().filter(|p| p[3] > 0).count();
        let width = dest[348 * SIDE..349 * SIDE]
            .iter()
            .filter(|p| p[3] > 0)
            .count();
        assert!(width > 130 && drawn / width == 2 * width);
    }

    #[test]
    fn rejects_a_subject_lost_during_downsampling() {
        let mut src = vec![CLEAR; 640 * 640];
        // The only ink lies between the rows sampled for a 320px portrait.
        for row in src.chunks_exact_mut(640).step_by(2) {
            row.fill(INK);
        }
        src[639 * 640] = INK;
        let mut dest = vec![CLEAR; FRAME];
        assert_eq!(prepare(&src, 640, 640, &mut dest), BAD_ALPHA);
    }

    #[test]
    fn refuses_blank_opaque_and_incomplete_images() {
        let mut dest = vec![CLEAR; SIDE * SIDE];
        for px in [CLEAR, [230, 255, 255, 255]] {
            assert_eq!(prepare(&vec![px; 64 * 64], 64, 64, &mut dest), -2);
        }
        assert!(prepare(&[], 64, 64, &mut dest) < 0);
        assert!(prepare(&[INK; 64 * 64], 64, 64, &mut []) < 0);
        assert!(prepare(&[], 4097, 100, &mut dest) < 0);
    }

    #[test]
    fn sheet_width_errors_are_distinct_from_missing_poses() {
        for (w, h) in [(252, 126), (258, 129), (252, 504), (257, 514)] {
            assert_eq!(cat_frame_count(w, h), BAD_SHEET_WIDTH);
            assert_eq!(
                prepare(&[], w as usize, h as usize, &mut []),
                BAD_SHEET_WIDTH
            );
        }
        for (w, h, frames) in [
            (256, 128, 8),
            (4096, 2048, 8),
            (256, 512, 31),
            (2048, 4096, 31),
            (257, 513, 1),
        ] {
            assert_eq!(cat_frame_count(w, h), frames);
        }
    }

    #[test]
    fn pose_lost_on_resize_reports_the_same_sheet_as_an_empty_cell() {
        let cell = SIDE + 3;
        let width = 4 * cell;
        let mut sampled = vec![false; cell];
        for y in 0..SIDE {
            sampled[(2 * y + 1) * cell / (2 * SIDE)] = true;
        }
        for (rows, count) in [(2, 8), (8, 31)] {
            let height = rows * cell;
            let mut src = vec![CLEAR; width * height];
            let mut dest = vec![CLEAR; count * FRAME];
            let fill_pose = |sheet: &mut [Pixel], slot: usize| {
                let at = (slot / 4 * cell + 20) * width + slot % 4 * cell + 20;
                for y in 0..40 {
                    sheet[at + y * width..at + y * width + 40].fill(INK);
                }
            };
            for slot in (1..4 * rows).filter(|&i| i != 15) {
                fill_pose(&mut src, slot);
            }
            let empty = prepare(&src, width, height, &mut dest);
            assert!(empty < 0);
            // Three inked rows pass the minimum area test in the first cell.
            for (y, &seen) in sampled.iter().enumerate() {
                if !seen {
                    src[y * width..y * width + cell].fill(INK);
                }
            }
            assert_eq!(prepare(&src, width, height, &mut dest), empty);
            fill_pose(&mut src, 0);
            assert_eq!(prepare(&src, width, height, &mut dest), count as i32);
        }
    }

    #[test]
    fn imports_complete_cycles_and_never_shows_the_spacer() {
        for (rows, count) in [(2, 8), (8, 31)] {
            let mut src = vec![CLEAR; 256 * rows * 64];
            for i in 0..4 * rows {
                if i == 15 {
                    continue;
                }
                for y in 10..52 {
                    let offset = (i / 4 * 64 + y) * 256 + i % 4 * 64;
                    src[offset + 10..offset + 54].fill([i as u8, 1, 2, 255]);
                }
            }
            let mut dest = vec![CLEAR; SIDE * SIDE * count];
            assert_eq!(prepare(&src, 256, rows * 64, &mut dest), count as i32);
            for (i, cell) in dest.chunks_exact(SIDE * SIDE).enumerate() {
                let tag = if i < 15 { i } else { i + 1 };
                assert_eq!(cell[212 * SIDE + 212], [tag as u8, 1, 2, 255]);
                assert_eq!(cell[0], CLEAR);
            }
            if rows == 8 {
                src[200 * 256 + 200] = INK;
                assert_eq!(prepare(&src, 256, rows * 64, &mut dest), BAD_FULL_GRID);
                src[200 * 256 + 200] = CLEAR;
            }
            src[..256 * 64].fill(CLEAR);
            let missing = if rows == 2 {
                BAD_WALK_GRID
            } else {
                BAD_FULL_GRID
            };
            assert_eq!(prepare(&src, 256, rows * 64, &mut dest), missing);
        }
    }
}
