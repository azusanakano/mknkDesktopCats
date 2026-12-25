//! Deterministic gesture keys and sampling shared by the desktop and viewer.
//! All displacements use 1/64 of a pixel on the unmirrored source artwork.
use crate::behavior::{BOW, COMPUTER, COMPUTER_TICKS, LOOK, PAW, REVIEW, SIT, TILT, TYPE};
use crate::sprites::SIDE;
#[path = "computer.rs"]
mod computer;
pub type Pixel = [u8; 4];
pub(crate) const VISIBLE_ALPHA: u8 = 20;

const BLINK: i32 = 1;
const ROLL: i32 = 2;
const NOD: i32 = 3;
const SCAN: i32 = 4;
const CHECK: i32 = 5;
const WAVE: i32 = 6;
const KEYS: i32 = 7;
// The longer mouse sequence needs one repaint key per tick.
const COMPUTER_KEY: i32 = 8 * 32;

fn pulse(tick: i32, start: i32, rise: i32, hold: i32, fall: i32, peak: i32) -> i32 {
    let t = tick - start;
    let end = rise + hold + fall;
    if t <= 0 || t >= end {
        0
    } else if t < rise {
        (t * peak + rise / 2) / rise
    } else if t < rise + hold {
        peak
    } else {
        ((end - t) * peak + fall / 2) / fall
    }
}

// Holds share a repaint key. Zero selects the cached, unmodified frame.
pub fn gesture_pose(state: i32, elapsed: u32) -> i32 {
    let t = (elapsed % 256) as i32;
    let (kind, phase) = match state {
        SIT => (BLINK, pulse(t % 54, 12, 2, 1, 3, 8)),
        TILT => (ROLL, pulse(t, 3, 10, 19, 13, 12)),
        BOW => (NOD, pulse(t, 1, 12, 10, 13, 12)),
        LOOK => {
            let turn = pulse(t, 1, 12, 8, 14, 12) - pulse(t, 36, 14, 12, 16, 12);
            if turn == 0 {
                return 0;
            }
            (SCAN, turn + 13)
        }
        REVIEW => (CHECK, pulse(t, 0, 9, 6, 8, 12) + pulse(t, 23, 7, 5, 10, 9)),
        PAW => (WAVE, pulse(t, 0, 6, 1, 7, 12) + pulse(t, 12, 6, 2, 8, 11)),
        COMPUTER => return COMPUTER_KEY + (elapsed % COMPUTER_TICKS) as i32,
        TYPE => {
            let tick = (elapsed % 12) as i32;
            let press = pulse(tick % 6, 0, 3, 1, 2, 6);
            if press == 0 {
                return 0;
            }
            (KEYS, press + if tick >= 6 { 8 } else { 0 })
        }
        _ => return 0,
    };
    if phase == 0 { 0 } else { kind * 32 + phase }
}

#[derive(Default)]
struct Head {
    angle: i32, // sine of roll, scaled by 256
    side: i32,
    drop: i32,
    turn: i32,
    shorten: i32,
    eyelid: i32,
}

enum Pose {
    Rest,
    Head(Head),
    Paw(i32),
    Keys(i32),
    Computer(computer::Scene),
}

impl Pose {
    fn from_key(key: i32) -> Self {
        if (COMPUTER_KEY..COMPUTER_KEY + COMPUTER_TICKS as i32).contains(&key) {
            return Self::Computer(computer::Scene::new(key - COMPUTER_KEY));
        }
        let p = key % 32;
        let mut h = Head::default();
        match key / 32 {
            BLINK => h.eyelid = p,
            ROLL => {
                h.angle = 5 * p;
                h.side = p / 3;
            }
            NOD => {
                h.drop = p * 2;
                h.shorten = p * 3;
                h.eyelid = p * 8 / 12;
            }
            SCAN => {
                h.turn = p - 13;
                h.side = h.turn;
                h.drop = -(12 - (h.turn.abs() * 2 - 12).abs()) / 2;
                h.angle = h.turn * 2;
            }
            CHECK => {
                h.drop = p;
                h.shorten = p * 2;
                h.angle = -p * 2;
            }
            WAVE => return Self::Paw(p * 4),
            KEYS => return Self::Keys(p),
            _ => return Self::Rest,
        }
        Self::Head(h)
    }

    fn pixel(&self, src: &[Pixel], x: i32, y: i32, ony: bool) -> Pixel {
        let mut sample = Sample {
            x: x * 64,
            y: y * 64,
            crease: 0,
        };
        match self {
            Self::Computer(scene) => return scene.pixel(src, x, y),
            Self::Head(head) if y < 245 && x < 307 => sample.head(head, ony, x, y),
            Self::Paw(lift) if x < 200 && (187..350).contains(&y) => sample.paw(ony, x, y, *lift),
            Self::Keys(phase) if (171..294).contains(&x) && (263..326).contains(&y) => {
                sample.keystroke(x, y, *phase)
            }
            _ => return src[y as usize * SIDE + x as usize],
        }
        sample.pixel(src)
    }
}

struct Sample {
    x: i32,
    y: i32,
    crease: i32,
}

impl Sample {
    // As the eye closes, sample fur from just outside the shrinking opening.
    fn lid(&mut self, cx: i32, cy: i32, slope: i32, width: i32, amount: i32) {
        let dx = self.x - cx * 64;
        if dx.abs() >= width * 64 {
            return;
        }
        let dy = self.y - cy * 64 - dx * slope / 64;
        let d = dy.abs();
        let radius = 8 * 64 - dx * dx / (width * width * 8);
        let limit = radius + 7 * 64;
        if radius < 16 || d >= limit {
            return;
        }
        if amount >= 6 {
            let distance = (dy + radius / 8).abs();
            let opacity = (140 - distance).clamp(0, 126) * (amount - 5) / 3;
            self.crease += opacity * radius.min(160) / 160;
        }
        let mut travel = radius * amount / 8;
        let opening = radius - travel;
        if d <= opening && opening > 0 {
            travel = travel * d / opening;
        } else if d > opening {
            travel = travel * (limit - d) / (limit - opening);
        }
        self.y += if dy <= 0 { -travel } else { travel };
    }

    // Fade the inverse head rotation across the shoulders. The projecting
    // muzzle moves farther than the cheeks and ears when turning.
    fn head(&mut self, h: &Head, ony: bool, x: i32, y: i32) {
        let (nx, ny) = if ony { (188, 164) } else { (168, 172) };
        let weight = ((ny + 69 - y) * 4).clamp(0, 256) * ((nx + 119 - x) * 4).clamp(0, 256) / 256;
        let dx = x - nx - h.side;
        let dy = y - ny - h.drop;
        let loss = h.angle * h.angle / 512;
        self.x += ((h.angle * dy - loss * dx) / 4 - h.side * 64) * weight / 256;
        self.y += ((-h.angle * dx + (h.shorten - loss) * dy) / 4 - h.drop * 64) * weight / 256;
        if h.turn != 0 {
            let (cx, cy) = if ony { (188, 140) } else { (164, 151) };
            let cheek = (60 - (self.x / 64 - cx).abs()).max(0);
            let muzzle = (62 - (self.y / 64 - cy).abs()).max(0);
            self.x -= h.turn * cheek * muzzle / 54;
        }
        if h.eyelid != 0 && y < 195 {
            if ony {
                self.lid(165, 122, 22, 12, h.eyelid);
                self.lid(208, 116, -25, 12, h.eyelid);
            } else {
                self.lid(145, 128, 31, 10, h.eyelid);
                self.lid(185, 135, -18, 11, h.eyelid);
            }
        }
    }

    fn paw(&mut self, ony: bool, x: i32, y: i32, lift: i32) {
        let (tip_x, tip_y, pivot) = if ony { (77, 289, 169) } else { (94, 306, 164) };
        let arm = ((pivot - x) * 256 / (pivot - tip_x)).clamp(0, 256);
        let upper = ((y - (tip_y - 99)) * 6).clamp(0, 256);
        let sample = y * 64 + lift * arm * upper / 1024;
        if (116..pivot).contains(&x) {
            // Keep the far paw planted and reveal fur along its shin.
            let gap = if ony { 323 } else { 318 } - (x - 120) * 3 / 4;
            if y >= gap {
                return;
            }
            if sample > gap * 64 {
                let reveal = gap - y;
                self.x -= reveal * 52;
                self.y = (gap + reveal) * 64;
                return;
            }
        }
        self.y = sample;
    }

    // Displacement tapers to zero at the stationary keyboard.
    fn keystroke(&mut self, x: i32, y: i32, phase: i32) {
        let (px, py, press) = if phase > 8 {
            (265, 315, phase - 8)
        } else {
            (225, 326, phase)
        };
        let along = (40 - (x - px + 12).abs()).clamp(0, 32);
        let across = (18 - (y - (py - 10 + (x - px) * 3 / 5)).abs()).clamp(0, 14);
        let above = (py - y).clamp(0, 9);
        self.y -= press * 64 * along * across * above / (32 * 14 * 9);
    }

    fn pixel(self, src: &[Pixel]) -> Pixel {
        const END: i32 = (SIDE as i32 - 1) * 64;
        if !(0..=END).contains(&self.x) || !(0..=END).contains(&self.y) {
            return [0; 4];
        }
        let (x, y) = ((self.x / 64) as usize, (self.y / 64) as usize);
        let (fx, fy) = (self.x % 64, self.y % 64);
        let i = y * SIDE + x;
        let mut pixel = src[i];
        if fx != 0 || fy != 0 {
            let right = i + usize::from(x < SIDE - 1);
            let below = if y < SIDE - 1 { SIDE } else { 0 };
            for (c, value) in pixel.iter_mut().enumerate() {
                let mix = |a: usize, b: usize| {
                    i32::from(src[a][c]) * (64 - fx) + i32::from(src[b][c]) * fx
                };
                let sum = mix(i, right) * (64 - fy) + mix(i + below, right + below) * fy;
                *value = ((sum + 2048) / 4096) as u8;
            }
        }
        if self.crease != 0 {
            for value in &mut pixel[..3] {
                *value = (i32::from(*value) * (256 - self.crease) / 256) as u8;
            }
        }
        pixel
    }
}

fn source_x(px: usize, size: usize, left: bool) -> usize {
    let x = px * SIDE / size;
    if left { SIDE - 1 - x } else { x }
}

// Only used if every normal point sample missed. Keep each cell's most
// opaque source pixel intact, including its premultiplied color.
fn render_thin(src: &[Pixel], size: usize, left: bool, mut write: impl FnMut(usize, Pixel)) {
    let cell = |i: usize| i * SIDE / size..(i + 1) * SIDE / size;
    for py in 0..size {
        for px in 0..size {
            let mut best = [0; 4];
            for y in cell(py) {
                for x in cell(px) {
                    let pixel = src[y * SIDE + x];
                    if pixel[3] > best[3] {
                        best = pixel;
                    }
                }
            }
            let dest_x = if left { size - 1 - px } else { px };
            write(py * size + dest_x, best);
        }
    }
}

// Both directions use canonical coordinates, including the keyboard.
// The indexed sink can point at an uninitialized DIB. If every sample misses,
// the fallback overwrites the whole buffer before presentation.
pub fn render(
    src: &[Pixel],
    size: usize,
    left: bool,
    ony: bool,
    key: i32,
    mut write: impl FnMut(usize, Pixel),
) {
    let pose = Pose::from_key(key);
    let mut visible = false;
    for py in 0..size {
        let y = (py * SIDE / size) as i32;
        for px in 0..size {
            let x = source_x(px, size, left) as i32;
            let pixel = pose.pixel(src, x, y, ony);
            visible |= pixel[3] >= VISIBLE_ALPHA;
            write(py * size + px, pixel);
        }
    }
    if size < SIDE && !visible {
        render_thin(src, size, left, write);
    }
}
