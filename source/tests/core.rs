//! Cross-language fixtures recorded with the original v1.12.6 driver.
//! Hash little-endian fields and pixels, never Rust layout or padding.
use crate::{behavior::*, gait::*, gesture::*, sprites::SIDE};
use sha2::{Digest, Sha256};

fn fields(h: &mut Sha256, values: &[u32]) {
    for v in values {
        h.update(v.to_le_bytes())
    }
}

#[test]
fn gait_trace_v1126() {
    let mut h = Sha256::new();
    for speed in 1..=3 {
        for slot in 0..8 {
            for phase in 0..300 {
                for dt in [0, 1, 16, 33, 50, 100, 149, 150, 249, 250, 251, u32::MAX] {
                    for run in [false, true] {
                        let mut g = Gait {
                            phase,
                            remainder: 102371,
                            motion: 0,
                            slot,
                        };
                        if run {
                            run_advance(&mut g, dt, speed)
                        } else {
                            reference_advance(&mut g, dt, speed);
                        }
                        let stride = if run {
                            144
                        } else if slot % 2 == 1 {
                            112
                        } else {
                            48
                        };
                        fields(
                            &mut h,
                            &[
                                g.slot as u32,
                                g.phase,
                                g.motion,
                                run_pose(&g) as u32,
                                reference_step_pixels(&mut g, 224, stride) as u32,
                                g.remainder,
                                g.motion,
                            ],
                        );
                    }
                }
            }
        }
    }
    assert_eq!(format!("{:x}", h.finalize()), crate::traces::GAIT);
}
#[test]
fn behavior_trace_v1126() {
    let mut h = Sha256::new();
    for state in WALK..=TYPE {
        let mut b = Behavior::new((state as u32).wrapping_mul(2654435761), 0);
        b.begin(state);
        for i in 0..10000 {
            fields(
                &mut h,
                &[
                    b.state as u32,
                    b.remaining,
                    b.elapsed,
                    b.random,
                    b.moving() as u32,
                    b.frame(i % 8) as u32,
                    b.jump_offset(176) as u32,
                    b.jump_offset(224) as u32,
                    b.jump_offset(288) as u32,
                    gesture_pose(b.state, b.elapsed) as u32,
                ],
            );
            b.tick(false); // Original action set for images without a mouse.
        }
    }
    assert_eq!(format!("{:x}", h.finalize()), crate::traces::BEHAVIOR);
}
fn raster(src: &[Pixel], side: usize, left: bool, ony: bool, pose: i32) -> Vec<Pixel> {
    let mut out = vec![[0; 4]; side * side];
    render(src, side, left, ony, pose, |i, p| out[i] = p);
    out
}

#[test]
fn fine_lines_survive_desktop_scaling() {
    let mut src = vec![[0; 4]; 400 * 64];
    src[32 * 400..33 * 400].fill([30, 60, 90, 255]);
    let mut mid = vec![[0; 4]; SIDE * SIDE];
    assert_eq!(crate::cat_image::prepare(&src, 400, 64, &mut mid), 1);
    for side in [224, 176, 288] {
        for left in [false, true] {
            let image = raster(&mid, side, left, false, 0);
            assert!(
                image.iter().any(|p| p[3] >= 20),
                "lost subject at {side}px, left={left}"
            );
            assert!(image.iter().all(|p| p[..3].iter().all(|&c| c <= p[3])));
        }
    }
}

#[test]
fn thin_sheet_keeps_a_visible_subject_during_gestures() {
    let width = 4 * SIDE;
    let mut sheet = vec![[0; 4]; width * 8 * SIDE];
    // Rows skipped by nearest-neighbour sampling at all three desktop sizes.
    for cell in (0..32).filter(|&i| i != 15) {
        for y in [331, 344] {
            let start = (cell / 4 * SIDE + y) * width + cell % 4 * SIDE;
            sheet[start..start + SIDE].fill([30, 60, 90, 255]);
        }
    }
    let mut frames = vec![[0; 4]; 31 * SIDE * SIDE];
    assert_eq!(
        crate::cat_image::prepare(&sheet, width, 8 * SIDE, &mut frames),
        31
    );
    let sit = &frames[8 * SIDE * SIDE..9 * SIDE * SIDE];
    for side in [176, 224, 288] {
        for left in [false, true] {
            let still = raster(sit, side, left, false, 0);
            assert!(still.iter().any(|p| p[3] >= VISIBLE_ALPHA));
            for (state, tick) in [(SIT, 14), (TILT, 16), (BOW, 18), (LOOK, 20), (REVIEW, 12)] {
                let pose = gesture_pose(state, tick);
                assert_ne!(pose, 0);
                for ony in [false, true] {
                    let frame = raster(sit, side, left, ony, pose);
                    assert!(
                        frame == still,
                        "lost lines at {side}px, left={left}, pose={pose}"
                    );
                }
            }
        }
    }
}

#[test]
fn computer_moves_the_mouse_then_alternates_paws_on_stationary_keys() {
    use crate::sprites::Sprites;
    let bytes = std::fs::read("build/assets/sprites.rle").unwrap();
    let sprites = Sprites::parse(&bytes).unwrap();
    let mut src = vec![[0; 4]; SIDE * SIDE];
    for cat in 0..2 {
        sprites
            .decode(cat * 15 + 14, src.as_flattened_mut())
            .unwrap();
        let frame = |t, left| raster(&src, SIDE, left, cat == 1, gesture_pose(COMPUTER, t));
        let start = frame(0, false);
        assert!(start == frame(COMPUTER_TICKS - 1, false));
        // The mouse and tail move again after the typing interlude.
        let foreground = 310 * SIDE..340 * SIDE;
        for tick in [23, 153] {
            assert!(start[foreground.clone()] != frame(tick, false)[foreground.clone()]);
        }
        let down = frame(71, false);
        let near = frame(73, false);
        let far = frame(77, false);
        // Sample the middle of each paw. The far leg passes behind the
        // upper outline of the near paw when lifted.
        let changes = |image: &[Pixel], x: usize| {
            (259..268).any(|y| {
                let i = y * SIDE + x;
                image[i..i + 21] != down[i..i + 21]
            })
        };
        assert!(changes(&near, 207) && !changes(&near, 253));
        assert!(!changes(&far, 207) && changes(&far, 253));
        assert!(near[foreground.clone()] == down[foreground.clone()]);
        assert!(down[foreground.clone()] != frame(100, false)[foreground.clone()]);
        for tick in [0, 23, 63, 77, 109, 121, 159, 199] {
            let right = frame(tick, false);
            let left = frame(tick, true);
            assert!(right[349 * SIDE..].iter().all(|p| *p == [0; 4]));
            for (i, pixel) in right.iter().enumerate() {
                let (x, y) = (i % SIDE, i / SIDE);
                assert_eq!(*pixel, left[y * SIDE + SIDE - 1 - x]);
                assert!(pixel[..3].iter().all(|c| *c <= pixel[3]));
                if x > 310 || (279..283).contains(&y) && x >= 253 {
                    assert_eq!(*pixel, start[i], "screen or keyboard moved at ({x}, {y})");
                }
            }
        }
    }
}
#[test]
fn gesture_trace_v1126() {
    let src: Vec<Pixel> = (0..SIDE * SIDE)
        .map(|i| {
            std::array::from_fn(|c| {
                let j = i * 4 + c;
                if c == 3 {
                    255
                } else {
                    (j * 37 + j / 425) as u8
                }
            })
        })
        .collect();
    let mut seen = [false; 256];
    let mut h = Sha256::new();
    for state in WALK..=TYPE {
        for t in 0..256 {
            let pose = gesture_pose(state, t);
            fields(&mut h, &[pose as u32]);
            if std::mem::replace(&mut seen[pose as usize], true) {
                continue;
            }
            for ony in [false, true] {
                for left in [true, false] {
                    h.update(raster(&src, 224, left, ony, pose).as_flattened());
                }
            }
        }
    }
    assert_eq!(format!("{:x}", h.finalize()), crate::traces::GESTURES);
}

#[test]
fn ordered_walk_stride_and_timing() {
    for speed in [4, -1, 0] {
        let mut g = Gait::default();
        run_advance(&mut g, 150, speed);
        assert_eq!(g.motion, 150)
    }
    for speed in 1..=3 {
        for stride in [48, 112] {
            let mut g = Gait::default();
            let mut seen = [false; 8];
            for _ in 0..1000 {
                let old = g.slot;
                reference_advance(&mut g, 33, speed);
                assert!(g.slot == old || g.slot == (old + 1) % 8);
                seen[g.slot as usize] = true;
                reference_step_pixels(&mut g, 224, stride);
            }
            assert!(seen.into_iter().all(|x| x));
            let mut g = Gait::default();
            let (mut steps, mut distance) = (0, 0);
            for _ in 0..2400 {
                let old = g.slot;
                let changed = reference_advance(&mut g, 1, speed);
                steps += changed;
                assert_eq!(g.slot, (old + changed) % 8);
                distance += reference_step_pixels(&mut g, 256, stride);
            }
            assert_eq!(
                (steps, g.slot, g.phase, distance),
                (8 * speed, 0, 0, stride as i32 * speed)
            );
        }
    }
    for size in (176..=288).step_by(16) {
        let mut g = Gait::default();
        let d: i32 = (0..128)
            .map(|_| {
                reference_advance(&mut g, 150, 2);
                reference_step_pixels(&mut g, size, 48)
            })
            .sum();
        assert_eq!(d, 16 * 48 * size as i32 / 256);
    }
    let mut c = Gait::default();
    let (mut steps, mut d) = (0, 0);
    for i in 0..400 {
        steps += reference_advance(&mut c, 33, 2);
        d += reference_step_pixels(&mut c, 256, 48);
        if i == 0 {
            assert_eq!((c.slot, d), (0, 1))
        }
    }
    assert_eq!((steps, c.slot, c.phase, d), (88, 0, 0, 528));
}
#[test]
fn stalls_and_speed_changes() {
    let mut g = Gait::default();
    assert_eq!(reference_advance(&mut g, 120, 2), 0);
    assert_eq!(g.phase, 240);
    assert_eq!(reference_advance(&mut g, 19, 3), 0);
    assert_eq!(reference_advance(&mut g, 1, 3), 1);
    assert_eq!((g.phase, g.slot), (0, 1));
    let mut g = Gait::default();
    for i in 0..1000 {
        let old = g.slot;
        let changed = reference_advance(
            &mut g,
            [15, 33, 49, 75, 150, 300, 999999][i % 7],
            i as i32 % 3 + 1,
        );
        assert_eq!(g.slot, (old + changed) % 8);
        assert!(g.phase < 300);
        assert!(reference_step_pixels(&mut g, 288, 48) <= 14);
        assert_eq!(reference_step_pixels(&mut g, 288, 48), 0);
    }
}
#[test]
fn rest_frames_and_jump_bounds() {
    let mut b = Behavior::new(42, 120);
    assert_eq!((b.state, b.remaining, b.elapsed), (WALK, 120, 0));
    for (s, frame) in [
        (SIT, 8),
        (SLEEP, 9),
        (STRETCH, 10),
        (PAW, 11),
        (JUMP, 12),
        (ALERT, 13),
        (TILT, 8),
        (BOW, 8),
        (LOOK, 8),
        (REVIEW, 8),
        (TYPE, 14),
        (COMPUTER, 14),
    ] {
        b.begin(s);
        let duration = b.remaining;
        assert!(duration > 0 && !b.moving());
        for t in 0..duration {
            assert_eq!((b.state, b.elapsed, b.remaining), (s, t, duration - t));
            for i in 0..8 {
                assert_eq!(b.frame(i), frame)
            }
            b.tick(true)
        }
        assert!(b.remaining > 0 && b.elapsed == 0);
        if s == SLEEP {
            assert_eq!(b.state, STRETCH)
        }
    }
    for state in [WALK, RUN] {
        b.begin(state);
        assert!(b.moving());
        for i in 0..8 {
            assert_eq!(b.frame(i), i)
        }
        assert_eq!((b.frame(-1), b.frame(8)), (0, 0));
    }
    for size in [176, 224, 288] {
        b.begin(JUMP);
        let mut peak = 0;
        for t in 0..=40 {
            b.elapsed = t;
            let y = b.jump_offset(size);
            assert!((0..=size / 3).contains(&y));
            if t == 0 || t == 40 {
                assert_eq!(y, 0)
            }
            peak = peak.max(y)
        }
        assert_eq!(peak, size / 3);
        b.begin(SIT);
        assert_eq!(b.jump_offset(size), 0);
    }
}
#[test]
fn every_seed_reaches_each_action_and_walks_again() {
    for seed in 0..8 {
        let (mut a, mut b) = (Behavior::new(seed, 1), Behavior::new(seed, 1));
        let (mut seen, mut rest, mut resumed) = (0u16, 0u16, 0u16);
        for tick in 0..200000 {
            assert!(
                (WALK..=COMPUTER).contains(&a.state)
                    && (1..=320).contains(&a.remaining)
                    && (0..15).contains(&a.frame(tick % 8))
            );
            seen |= 1 << a.state;
            if !a.moving() {
                rest |= 1 << a.state
            } else if a.state == WALK {
                resumed |= rest;
                rest = 0
            }
            a.tick(true);
            b.tick(true);
            assert_eq!(
                (a.state, a.elapsed, a.remaining, a.random),
                (b.state, b.elapsed, b.remaining, b.random)
            )
        }
        assert_eq!(seen, (1 << ACTION_COUNT) - 1);
        assert_eq!(resumed, seen & !(1 << WALK | 1 << RUN));
    }
}
#[test]
fn gestures_mirror_and_keep_anchored_pixels() {
    let mut src = vec![[0; 4]; SIDE * SIDE];
    for y in 32..349 {
        for x in 45..370 {
            src[y * SIDE + x] = [
                (x % 128) as u8,
                (y % 128) as u8,
                ((x + y) % 128) as u8,
                (128 + (x + y) % 128) as u8,
            ]
        }
    }
    for ony in [false, true] {
        assert!(src == raster(&src, SIDE, false, ony, 0));
        for (state, t) in [
            (SIT, 14),
            (TILT, 16),
            (BOW, 18),
            (LOOK, 20),
            (REVIEW, 12),
            (PAW, 6),
            (TYPE, 5),
        ] {
            let pose = gesture_pose(state, t);
            assert_ne!(pose, 0);
            let right = raster(&src, SIDE, false, ony, pose);
            let left = raster(&src, SIDE, true, ony, pose);
            let mut changed = 0;
            for (i, p) in right.iter().enumerate() {
                let (x, y) = (i % SIDE, i / SIDE);
                assert_eq!(*p, left[y * SIDE + SIDE - 1 - x]);
                assert!(p[..3].iter().all(|&c| c <= p[3]));
                if *p != src[i] {
                    assert!(y < 350 && x <= 315);
                    changed += 1
                }
            }
            assert!(changed > 50);
            let diff = |v: &[Pixel], x: usize, y: usize| v[y * SIDE + x] != src[y * SIDE + x];
            match state {
                PAW => {
                    let (x, y) = if ony { (77, 264) } else { (94, 281) };
                    assert!(diff(&right, x, y) && !diff(&right, 140, 330))
                }
                TYPE => {
                    assert_eq!((gesture_pose(TYPE, 0), gesture_pose(TYPE, 6)), (0, 0));
                    assert!(right[326 * SIDE..] == src[326 * SIDE..]);
                    assert!(diff(&right, 222, 315) && !diff(&right, 264, 303));
                    let far = raster(&src, SIDE, false, ony, gesture_pose(TYPE, 9));
                    assert!(!diff(&far, 222, 315) && diff(&far, 264, 303));
                }
                SIT => {
                    assert!(right[200 * SIDE..201 * SIDE] == src[200 * SIDE..201 * SIDE]);
                    assert_eq!((gesture_pose(SIT, 10), gesture_pose(SIT, 24)), (0, 0))
                }
                _ => {}
            }
        }
    }
}
