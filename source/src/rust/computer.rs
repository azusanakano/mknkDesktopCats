//! The foreground paw, mouse and keyboard share a timeline in 425px artwork
//! coordinates. Keep all three inside the usual 349px desktop ground line.
use super::{Pixel, SIDE, Sample, pulse};

// Raise the entire typing portrait to leave space in front of the keys.
const RISE: i32 = 48;
const DESK_TOP: i32 = 259;
const GROUND: i32 = 349;
const WIDTH: usize = 126;
const HEIGHT: usize = 68;
// Six top-down, premultiplied BGRA cels from the supplied video, facing right.
const MOUSE: &[u8; 6 * WIDTH * HEIGHT * 4] = include_bytes!("../../art_source/typing/mouse.bgra");
const DESK: &[u8; (GROUND - DESK_TOP) as usize * SIDE * 4] =
    include_bytes!("../../art_source/typing/desk.bgra");

fn ease(t: i32, from: i32, to: i32) -> f32 {
    let v = ((t - from) as f32 / (to - from) as f32).clamp(0., 1.);
    v * v * (3. - 2. * v)
}

fn slide(t: i32) -> f32 {
    // The first sweep is long and quick. The return ends in a smaller nudge.
    158. + 58. * ease(t, 3, 23) - 65. * ease(t, 25, 37)
        + 18. * ease(t, 39, 51)
        + 40. * ease(t, 130, 153)
        - 39. * ease(t, 162, 182)
        - 12. * ease(t, 184, 193)
}

fn over(back: Pixel, front: Pixel, opacity: f32) -> Pixel {
    let a = opacity.clamp(0., 1.);
    let b = 1. - a * front[3] as f32 / 255.;
    core::array::from_fn(|i| (back[i] as f32 * b + front[i] as f32 * a + 0.5) as u8)
}

fn sample(src: &[Pixel], x: f32, y: f32) -> Pixel {
    Sample {
        x: (x * 64.) as i32,
        y: (y * 64.) as i32,
        crease: 0,
    }
    .pixel(src)
}

// Local coordinates along the forearm and across it. Rotate at the elbow
// and keep the last 25px rigid so the toes don't stretch during a reach.
struct Arm {
    x: f32,
    y: f32,
    cos: f32,
    sin: f32,
    wrist: f32,
}

impl Arm {
    fn new(x: f32, y: f32, paw_x: f32, paw_y: f32) -> Self {
        let (dx, dy) = (paw_x - x, paw_y - y);
        let len = (((dx * dx + dy * dy) * 4096.) as u32).isqrt() as f32 / 64.;
        Self {
            x,
            y,
            cos: dx / len,
            sin: dy / len,
            wrist: len - 25.,
        }
    }

    fn draw(&self, src: &[Pixel], x: i32, y: i32, back: Pixel) -> Pixel {
        let (dx, dy) = (x as f32 - self.x, y as f32 - self.y);
        let across = dy * self.cos - dx * self.sin;
        let along = dx * self.cos + dy * self.sin;
        let s = if along < self.wrist {
            along * 47. / self.wrist
        } else {
            along - self.wrist + 47.
        };
        if !(-15.0..92.0).contains(&s) || !(-32.0..23.0).contains(&across) {
            return back;
        }
        // Outline of the near leg in the two typing portraits, measured
        // from the elbow. Feather into the shoulder, never into the keys.
        let upper = if s < 21. {
            33. - 0.58 * s
        } else if s < 49. {
            21. - 0.32 * (s - 21.)
        } else if s < 78. {
            12. + 0.06 * (s - 49.)
        } else {
            14. - 0.046 * (s - 78.) * (s - 78.)
        };
        let lower = if s < 32. {
            21. - 0.17 * s
        } else if s < 69. {
            15.5
        } else {
            15.5 - 0.49 * (s - 69.) - 0.018 * (s - 69.) * (s - 69.)
        };
        let edge = (across + upper).min(lower - across).min(91. - s);
        if edge < -1. {
            return back;
        }
        let color = sample(
            src,
            160. + 0.865 * s - 0.502 * across,
            278. + 0.502 * s + 0.865 * across,
        );
        over(
            back,
            color,
            ((s + 14.) / 22.).min(1.) * (0.5 + edge * 0.65).clamp(0., 1.),
        )
    }
}

pub(super) struct Scene {
    mouse_x: i32,
    mouse_y: i32,
    mouse_frame: usize,
    trail: f32,
    arm: Arm,
    far_lift: i32,
    nod: f32,
}

impl Scene {
    pub(super) fn new(t: i32) -> Self {
        let mx = slide(t);
        let my = 275
            - (4. * ease(t, 4, 32) - 4. * ease(t, 33, 50) + 3. * ease(t, 132, 148)
                - 3. * ease(t, 153, 182)) as i32;
        // Raise the paw at 2.8s, type at 3.55s and return at 6.3s.
        let reach = ease(t, 56, 71) - ease(t, 113, 126);
        let lift = 4. * reach * (1. - reach);
        let beat = (t - 71).rem_euclid(8);
        let typing = (71..111).contains(&t);
        let near_lift = if typing {
            pulse(beat, 0, 2, 0, 2, 10)
        } else {
            0
        };
        let far_lift = if typing {
            pulse(beat, 4, 2, 0, 2, 10)
        } else {
            0
        };
        let paw_x = mx + (222. - mx) * reach + 5. * lift + near_lift as f32 * 0.4;
        let click =
            pulse(t, 48, 2, 1, 3, 4) + pulse(t, 152, 2, 1, 2, 4) + pulse(t, 157, 2, 1, 2, 4);
        let paw_y = (my + RISE + 11 + click) as f32 * (1. - reach) + 314. * reach
            - 35. * lift
            - near_lift as f32;
        let arm = Arm::new(
            145. + 15. * reach - 11. * lift,
            278. - 12. * lift,
            paw_x,
            paw_y,
        );
        // The mouse looks up and turns towards the viewer while the paw is away.
        let mouse_frame = match t {
            69..=73 | 122..=124 => 1,
            74..=79 | 120..=121 => 2,
            80..=83 | 118..=119 => 3,
            84..=100 | 115..=117 => 4,
            101..=114 => 5,
            _ => 0,
        };
        Self {
            mouse_x: (mx + 0.5) as i32 - 40,
            mouse_y: my,
            mouse_frame,
            trail: slide(t - 6) - mx,
            arm,
            far_lift,
            nod: ease(t, 1, 15) - ease(t, 39, 67) - 0.35 * ease(t, 69, 84)
                + 1.45 * ease(t, 107, 124)
                - 1.1 * ease(t, 136, 152)
                + 0.55 * (ease(t, 170, 181) - ease(t, 185, 199)),
        }
    }

    // Reconstruct only the narrow strip revealed behind the near leg.
    // Use the cat's own chest, far foreleg and adjacent row of laptop keys.
    fn portrait(&self, src: &[Pixel], x: i32, y: i32) -> Pixel {
        if y >= SIDE as i32 {
            return [0; 4];
        }
        if self.nod != 0. && (120..292).contains(&x) && (110..258).contains(&y) {
            let w = ((258 - y) as f32 / 35.).clamp(0., 1.)
                * ((x - 120) as f32 / 48.).clamp(0., 1.)
                * self.nod;
            return sample(
                src,
                x as f32 + w * (y - 191) as f32 * 0.105,
                y as f32 - w * (5. + (x - 201) as f32 * 0.105),
            );
        }
        if (160..282).contains(&x) && (255..329).contains(&y) {
            let travel = (self.far_lift as f32 * ease(x, 199, 262) + 0.5) as i32;
            let sy = y + travel;
            let d = (x - 192).abs();
            let outline = (286
                + if d < 10 {
                    d * d * 3 / 100
                } else {
                    (d - 5) * 3 / 5
                })
            .min(316);
            if sy > outline && y < (305 + (x - 165) * 5 / 9).min(328) {
                let keyboard = (331 - (x - 164) / 4).max(311);
                if y < keyboard {
                    return [0; 4];
                }
                if x < 245 || y < 318 {
                    let key_y = (320 + y - keyboard).min(331);
                    return src[key_y as usize * SIDE + (248 + x % 35) as usize];
                }
            } else if sy <= outline {
                let top = 265 + (x - 184) * 2 / 3;
                if (189..245).contains(&x) && sy >= top {
                    let fur = src[(top - (sy - top) / 3 - 1) as usize * SIDE + x as usize];
                    let original = src[sy as usize * SIDE + x as usize];
                    return over(original, fur, ease(x, 189, 203));
                }
                return src[sy as usize * SIDE + x as usize];
            }
        }
        src[y as usize * SIDE + x as usize]
    }

    fn mouse(&self, x: i32, y: i32, mut back: Pixel) -> Pixel {
        let (u, v) = (x - self.mouse_x, y - self.mouse_y);
        if !(0..HEIGHT as i32).contains(&v) {
            return back;
        }
        // The thin end trails the mouse as it changes direction.
        if u < 15 {
            let t = (14 - u) as f32 / (81. - self.trail);
            if t < 1. {
                let tail = 41. + 13. * t - 64. * t * (1. - t) * (1. - 2. * t);
                let width = 2.25 - 1.7 * t;
                let d = (v as f32 - tail).abs();
                back = over(back, [65, 80, 130, 255], width + 0.9 - d);
                back = over(back, [164, 185, 244, 255], width - d);
            }
        }
        if !(0..WIDTH as i32).contains(&u) {
            return back;
        }
        let shadow = 1. - ((u - 57) * (u - 57)) as f32 / 3100. - ((v - 60) * (v - 60)) as f32 / 48.;
        if shadow > 0. {
            back = over(back, [13, 22, 38, 255], shadow * 0.44);
        }
        let i = (self.mouse_frame * HEIGHT + v as usize) * WIDTH + u as usize;
        over(back, MOUSE.as_chunks::<4>().0[i], 1.)
    }

    pub(super) fn pixel(&self, src: &[Pixel], x: i32, y: i32) -> Pixel {
        let mut color = self.portrait(src, x, y + RISE);
        if (DESK_TOP..GROUND).contains(&y) {
            let i = (y - DESK_TOP) as usize * SIDE + x as usize;
            color = over(DESK.as_chunks::<4>().0[i], color, 1.);
            color = self.mouse(x, y, color);
        }
        if (106..258).contains(&x) && (180..321).contains(&y) {
            color = self.arm.draw(src, x, y + RISE, color);
        }
        color
    }
}
