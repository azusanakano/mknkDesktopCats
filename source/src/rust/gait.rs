//! Walking and running share one phase. A late update may advance at most
//! one drawing. Only time accepted by this clock contributes to distance.
use crate::behavior::{RUN, WALK};

const UNITS: u32 = 300;
const SLOTS: i32 = 8;
const CYCLE: u64 = UNITS as u64 * SLOTS as u64 * 256;

#[derive(Clone, Copy, Default)]
pub struct Gait {
    pub(crate) phase: u32,
    pub(crate) remainder: u32,
    pub(crate) motion: u32,
    pub slot: i32,
}

pub fn reference_advance(c: &mut Gait, elapsed: u32, speed: i32) -> i32 {
    let mut units = c.phase + elapsed.min(250) * speed.clamp(1, 3) as u32;
    if units >= 2 * UNITS {
        units = UNITS;
    }
    c.motion = units - c.phase;
    c.phase = units % UNITS;
    if units < UNITS {
        return 0;
    }
    c.slot = (c.slot + 1) % SLOTS;
    1
}

pub fn reference_step_pixels(c: &mut Gait, size: u32, stride: u32) -> i32 {
    let distance =
        u64::from(c.remainder) + u64::from(stride) * u64::from(size) * u64::from(c.motion);
    c.motion = 0;
    c.remainder = (distance % CYCLE) as u32;
    (distance / CYCLE) as i32
}

pub fn uses_run_gait(state: i32, speed_index: i32) -> bool {
    state == RUN || (state == WALK && speed_index == 2)
}

pub fn run_pose(c: &Gait) -> i32 {
    c.slot * 2 + (c.phase >= UNITS / 2) as i32
}

pub fn run_advance(c: &mut Gait, elapsed: u32, speed: i32) {
    let speed = speed.clamp(1, 3);
    let limit = UNITS / 2 / speed as u32;
    reference_advance(c, elapsed.min(limit), speed);
}
