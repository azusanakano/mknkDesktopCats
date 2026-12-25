//! No Windows handles or callbacks cross into the simulation.
use crate::behavior::{ALERT, Behavior, COMPUTER, JUMP, RUN, TICK, WALK};
use crate::gait::{Gait, reference_advance, reference_step_pixels, run_advance, uses_run_gait};

const RUN_STRIDE: u32 = 144;

#[derive(Clone, Copy, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum Control {
    #[default]
    Automatic,
    User,
    Cpu,
}

// Input for this update only. A frozen cat keeps its clocks and its owner.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Activity {
    Frozen,
    Basic, // Single picture or walk-only sheet, without the computer pose.
    Normal,
    HighCpu,
}

#[derive(Clone, Copy, Default)]
pub struct Motion {
    pub x: i32,
    pub y: i32,
    pub base_y: i32,
    pub direction: i32,
    pub behavior: Behavior,
    pub control: Control,
    pub behavior_ms: u32,
    pub fresh: i32,
    pub frame: i32,
    pub love_ticks: i32,
    pub gait: Gait,
}

#[derive(Clone, Copy, Default)]
pub struct Meeting {
    pub cooldown: i32,
    elapsed: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Bounds {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

const _: () = {
    assert!(size_of::<Bounds>() == 16);
};

impl Motion {
    pub fn begin(&mut self, state: i32, control: Control) {
        self.behavior.begin(state);
        self.control = control;
        self.behavior_ms = 0;
        self.frame = self.behavior.frame(self.gait.slot);
        self.y = self.base_y;
        self.fresh = 1;
    }

    fn respond_to_cpu(&mut self, activity: Activity) {
        match (self.control, activity) {
            (Control::Automatic, Activity::HighCpu) => match self.behavior.state {
                JUMP => {} // Finish the current jump before using the computer.
                COMPUTER => self.control = Control::Cpu,
                _ => self.begin(COMPUTER, Control::Cpu),
            },
            (Control::Cpu, Activity::Normal | Activity::Basic) => {
                self.begin(WALK, Control::Automatic)
            }
            _ => {}
        }
    }

    fn advance(&mut self, elapsed: u32, size: i32, activity: Activity) {
        if activity == Activity::Frozen {
            return;
        }
        self.behavior_ms += elapsed;
        while self.behavior_ms >= TICK {
            self.behavior_ms -= TICK;
            if self.love_ticks > 0 {
                self.love_ticks -= 1;
            }
            if self.behavior.remaining == 1
                && (activity == Activity::HighCpu || self.control == Control::Cpu)
            {
                // Take over at the exact boundary, before a random jump can
                // start. Keep any partial tick from this timer callback.
                self.behavior.begin(COMPUTER);
                self.control = Control::Cpu;
            } else {
                self.behavior.tick(activity != Activity::Basic);
                if self.behavior.elapsed == 0 {
                    self.control = Control::Automatic;
                    self.fresh = 1;
                }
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
            p.begin(ALERT, Control::Automatic);
            p.love_ticks = 64;
        }
        self.cooldown = 600;
    }
}

// A meeting resets both clocks. Consume the time up to each possible
// meeting first, then apply any remaining time to the resulting actions.
pub fn motion_simulate(
    a: &mut Motion,
    b: &mut Motion,
    meeting: &mut Meeting,
    [first, second]: [Activity; 2],
    size: i32,
    mut elapsed: u32,
) {
    let together = first != Activity::Frozen && second != Activity::Frozen;
    while elapsed > 0 {
        let step = if together {
            elapsed.min(TICK - meeting.elapsed)
        } else {
            elapsed
        };
        a.advance(step, size, first);
        b.advance(step, size, second);
        elapsed -= step;
        if together {
            meeting.elapsed += step;
            if meeting.elapsed == TICK {
                meeting.elapsed = 0;
                meeting.check(a, b, size);
            }
        }
    }
    a.respond_to_cpu(first);
    b.respond_to_cpu(second);
}

pub fn motion_walk(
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
    let stride = if uses_run_gait(p.behavior.state, speed_index) {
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
    use crate::behavior::{PAW, SIT, TYPE};
    use Activity::*;

    #[test]
    fn high_cpu_switches_plain_typing_but_keeps_a_mouse_sequence_in_progress() {
        let mut a = Motion::default();
        let mut b = Motion::default();
        let mut meeting = Meeting::default();
        a.begin(TYPE, Control::Automatic);
        b.begin(COMPUTER, Control::Automatic);
        motion_simulate(&mut a, &mut b, &mut meeting, [Normal; 2], 224, 3_717);
        motion_simulate(&mut a, &mut b, &mut meeting, [HighCpu; 2], 224, 0);
        assert_eq!((a.behavior.state, a.behavior.elapsed), (COMPUTER, 0));
        assert_eq!(
            (b.behavior.state, b.behavior.elapsed, b.behavior_ms),
            (COMPUTER, 74, 17)
        );
        motion_simulate(&mut a, &mut b, &mut meeting, [Normal; 2], 224, 0);
        assert_eq!((a.behavior.state, b.behavior.state), (WALK, WALK));
    }

    #[test]
    fn busy_handoff_keeps_the_remainder_and_never_draws_an_extra_action() {
        for (state, owner) in [
            (JUMP, Control::Automatic),
            (JUMP, Control::User),
            (PAW, Control::User),
            (SIT, Control::User),
            (TYPE, Control::User),
            (COMPUTER, Control::User),
            (COMPUTER, Control::Cpu),
        ] {
            let mut a = Motion::default();
            a.begin(state, owner);
            a.behavior.random = 2;
            let mut b = Motion::default();
            let mut meeting = Meeting::default();
            let mut run = |pet: &mut Motion, mode, ms| {
                motion_simulate(pet, &mut b, &mut meeting, [mode, Frozen], 224, ms);
            };
            while a.behavior.remaining > 1 {
                run(&mut a, HighCpu, TICK);
                assert_eq!(a.behavior.state, state);
            }
            run(&mut a, Frozen, 250);
            assert_eq!(a.behavior.remaining, 1);
            run(&mut a, HighCpu, 2 * TICK + 17);
            assert_eq!(
                (a.behavior.state, a.behavior.elapsed, a.behavior_ms),
                (COMPUTER, 1, 17)
            );
            assert_eq!((a.behavior.random, a.y), (2, a.base_y));
            run(&mut a, Normal, 0);
            assert_eq!(a.behavior.state, WALK);
        }
    }

    #[test]
    fn meeting_keeps_partial_time_while_one_cat_is_hidden() {
        let mut a = Motion::default();
        let mut b = Motion::default();
        a.behavior.remaining = 100;
        b.behavior.remaining = 100;
        let mut clock = Meeting::default();
        motion_simulate(&mut a, &mut b, &mut clock, [Normal; 2], 224, 49);
        motion_simulate(&mut a, &mut b, &mut clock, [Normal, Frozen], 224, 250);
        assert_eq!(
            (clock.elapsed, a.behavior.elapsed, b.behavior.elapsed),
            (49, 5, 0)
        );
        motion_simulate(&mut a, &mut b, &mut clock, [Normal; 2], 224, 1);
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
