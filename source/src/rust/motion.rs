//! No Windows handles or callbacks cross into the simulation.
use crate::behavior::{ALERT, Behavior, RUN, TICK};
use crate::gait::{Gait, reference_advance, reference_step_pixels, run_advance, uses_run_gait};

const RUN_STRIDE: u32 = 144;

#[repr(C)]
#[derive(Default)]
pub struct Motion {
    x: i32,
    y: i32,
    base_y: i32,
    direction: i32,
    behavior: Behavior,
    behavior_ms: u32,
    fresh: i32,
    frame: i32,
    love_ticks: i32,
    gait: Gait,
}

#[repr(C)]
#[derive(Default)]
pub struct Meeting {
    cooldown: i32,
    elapsed: u32,
}

#[repr(C)]
pub struct Bounds {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

const _: () = {
    assert!(size_of::<Motion>() == 64);
    assert!(size_of::<Meeting>() == 8);
    assert!(size_of::<Bounds>() == 16);
};

#[unsafe(no_mangle)]
pub extern "C" fn motion_begin(p: &mut Motion, state: i32) {
    p.behavior.begin(state);
    p.behavior_ms = 0;
    p.frame = p.behavior.frame(p.gait.slot);
    p.y = p.base_y;
    p.fresh = 1;
}

impl Motion {
    fn advance(&mut self, elapsed: u32, size: i32) {
        self.behavior_ms += elapsed;
        while self.behavior_ms >= TICK {
            self.behavior_ms -= TICK;
            if self.love_ticks > 0 {
                self.love_ticks -= 1;
            }
            self.behavior.tick();
            if self.behavior.elapsed == 0 {
                self.fresh = 1;
            }
            self.frame = self.behavior.frame(self.gait.slot);
            self.y = self.base_y.saturating_sub(self.behavior.jump_offset(size));
        }
    }
}

impl Meeting {
    fn check(&mut self, a: &mut Motion, b: &mut Motion, size: i32) {
        if self.cooldown > 0 {
            self.cooldown -= 1;
            return;
        }
        if !a.behavior.moving() || !b.behavior.moving() {
            return;
        }
        // Compare without adding half-width to either signed screen coordinate.
        if a.x.abs_diff(b.x) >= (size * 2 / 3) as u32
            || a.base_y.abs_diff(b.base_y) >= (size / 3) as u32
        {
            return;
        }
        a.direction = if a.x < b.x { 1 } else { -1 };
        b.direction = -a.direction;
        for p in [a, b] {
            motion_begin(p, ALERT);
            p.love_ticks = 64;
        }
        self.cooldown = 600;
    }
}

// A meeting resets both clocks. Consume the time up to each possible
// meeting first, then apply any remaining time to the resulting actions.
#[unsafe(no_mangle)]
pub extern "C" fn motion_simulate(
    a: &mut Motion,
    b: &mut Motion,
    meeting: &mut Meeting,
    active_a: i32,
    active_b: i32,
    size: i32,
    mut elapsed: u32,
) {
    let together = active_a != 0 && active_b != 0;
    while elapsed > 0 {
        let step = if together {
            elapsed.min(TICK - meeting.elapsed)
        } else {
            elapsed
        };
        if active_a != 0 {
            a.advance(step, size);
        }
        if active_b != 0 {
            b.advance(step, size);
        }
        elapsed -= step;
        if together {
            meeting.elapsed += step;
            if meeting.elapsed == TICK {
                meeting.elapsed = 0;
                meeting.check(a, b, size);
            }
        }
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn motion_walk(
    p: &mut Motion,
    bounds: &Bounds,
    size: i32,
    speed_index: i32,
    walk_stride: u32,
    mut elapsed: u32,
) {
    // Time spent resting cannot advance the next walk.
    if p.fresh != 0 {
        p.fresh = 0;
        elapsed = 0;
    }
    if p.behavior.state == RUN {
        elapsed = elapsed.saturating_mul(2);
    }
    let speed_index = speed_index.clamp(0, 2);
    let speed = speed_index + 1;
    let stride = if uses_run_gait(p.behavior.state, speed_index) != 0 {
        run_advance(&mut p.gait, elapsed, speed);
        RUN_STRIDE
    } else {
        reference_advance(&mut p.gait, elapsed, speed);
        walk_stride
    };
    let step = reference_step_pixels(&mut p.gait, size as u32, stride);
    p.x = p.x.saturating_add(p.direction * step);
    if p.x <= bounds.left {
        p.x = bounds.left;
        p.direction = 1;
    } else if p.x >= bounds.right {
        p.x = bounds.right;
        p.direction = -1;
    }
    p.base_y = p.base_y.clamp(bounds.top, bounds.bottom);
    p.y = p.base_y;
    p.frame = p.gait.slot;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn meeting_keeps_partial_time_while_one_cat_is_hidden() {
        let mut a = Motion::default();
        let mut b = Motion::default();
        a.behavior.remaining = 100;
        b.behavior.remaining = 100;
        let mut clock = Meeting::default();
        motion_simulate(&mut a, &mut b, &mut clock, 1, 1, 224, 49);
        motion_simulate(&mut a, &mut b, &mut clock, 1, 0, 224, 250);
        assert_eq!(
            (clock.elapsed, a.behavior.elapsed, b.behavior.elapsed),
            (49, 5, 0)
        );
        motion_simulate(&mut a, &mut b, &mut clock, 1, 1, 224, 1);
        assert_eq!((a.behavior.state, b.behavior.state), (ALERT, ALERT));
        assert_eq!((a.love_ticks, b.love_ticks, clock.cooldown), (64, 64, 600));
    }

    #[test]
    fn opposite_signed_coordinate_limits_are_far_apart() {
        let mut a = Motion {
            x: i32::MIN,
            ..Motion::default()
        };
        let mut b = Motion {
            x: i32::MAX,
            ..Motion::default()
        };
        let mut clock = Meeting::default();
        clock.check(&mut a, &mut b, 288);
        assert_eq!(clock.cooldown, 0);
    }
}
