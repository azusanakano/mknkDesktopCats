//! Behavior ticks are 50 ms. The caller freezes them for inactive pets.
//! State IDs follow the action menu. Invalid inputs fall back to walking.
pub const WALK: i32 = 0;
pub const SIT: i32 = 1;
pub const SLEEP: i32 = 2;
pub const STRETCH: i32 = 3;
pub const PAW: i32 = 4;
pub const JUMP: i32 = 5;
pub const ALERT: i32 = 6;
pub const RUN: i32 = 7;
pub const TILT: i32 = 8;
pub const BOW: i32 = 9;
pub const LOOK: i32 = 10;
pub const REVIEW: i32 = 11;
pub const TYPE: i32 = 12;
pub const COMPUTER: i32 = 13;
pub const ACTION_COUNT: usize = COMPUTER as usize + 1;
pub const COMPUTER_TICKS: u32 = 200;
pub const JUMP_TICKS: u32 = 40;
pub const TICK: u32 = 50;

struct Action {
    frame: i32,
    ticks: u32,
    random_ticks: u32,
    chance: u32,
}

const fn action(frame: i32, ticks: u32, random_ticks: u32, chance: u32) -> Action {
    Action {
        frame,
        ticks,
        random_ticks,
        chance,
    }
}

// In PetState order. A negative frame follows the shared gait clock.
static ACTIONS: [Action; ACTION_COUNT] = [
    action(-1, 100, 220, 38), // walk
    action(8, 45, 70, 12),    // sit
    action(9, 110, 150, 9),   // sleep
    action(10, 30, 0, 7),     // stretch
    action(11, 30, 0, 6),     // paw
    action(12, JUMP_TICKS, 0, 3),
    action(13, 35, 35, 4),            // alert
    action(-1, 45, 55, 4),            // run
    action(8, 52, 0, 4),              // tilt
    action(8, 40, 0, 3),              // bow
    action(8, 84, 0, 4),              // look
    action(8, 48, 0, 3),              // review
    action(14, 96, 0, 2),             // type
    action(14, COMPUTER_TICKS, 0, 1), // mouse and keyboard
];

// Use the same eligibility rule for the menu, random draws and live image changes.
pub fn supports_action(state: i32, with_mouse: bool) -> bool {
    (WALK..ACTION_COUNT as i32).contains(&state) && (state != COMPUTER || with_mouse)
}

#[derive(Clone, Copy, Default)]
pub struct Behavior {
    pub state: i32,
    pub remaining: u32,
    pub elapsed: u32,
    pub(crate) random: u32,
}

impl Behavior {
    pub fn new(seed: u32, initial: u32) -> Self {
        let mut b = Self {
            random: seed,
            ..Self::default()
        };
        // Consume the first random draw even when a startup duration is given.
        b.begin(WALK);
        if initial != 0 {
            b.remaining = initial;
        }
        b
    }

    pub fn timer_ms(&self, speed_index: i32) -> u32 {
        match self.state {
            RUN if speed_index == 2 => 16,
            JUMP => 33,
            SLEEP | STRETCH | ALERT => 200,
            _ if self.moving() => 33,
            _ => TICK,
        }
    }

    fn next_random(&mut self) -> u32 {
        self.random = self.random.wrapping_mul(1664525).wrapping_add(1013904223);
        self.random
    }

    pub fn begin(&mut self, state: i32) {
        self.state = if supports_action(state, true) {
            state
        } else {
            WALK
        };
        self.elapsed = 0;
        let entry = &ACTIONS[self.state as usize];
        self.remaining = entry.ticks;
        if entry.random_ticks != 0 {
            self.remaining += self.next_random() % entry.random_ticks;
        }
    }

    pub fn tick(&mut self, with_mouse: bool) {
        if self.remaining > 1 {
            self.remaining -= 1;
            self.elapsed = self.elapsed.wrapping_add(1);
        } else if self.state == SLEEP {
            self.begin(STRETCH);
        } else {
            let mut roll = self.next_random() % 100;
            for (id, a) in ACTIONS.iter().enumerate() {
                if roll < a.chance {
                    // The last roll used to select typing. Keep its original
                    // duration for sheets without the computer artwork.
                    let state = id as i32;
                    self.begin(if supports_action(state, with_mouse) {
                        state
                    } else {
                        TYPE
                    });
                    break;
                }
                roll -= a.chance;
            }
        }
    }

    pub fn moving(&self) -> bool {
        matches!(self.state, WALK | RUN)
    }

    pub fn frame(&self, slot: i32) -> i32 {
        match ACTIONS.get(self.state as usize) {
            Some(a) if a.frame >= 0 => a.frame,
            _ if (0..8).contains(&slot) => slot,
            _ => 0,
        }
    }

    pub fn jump_offset(&self, size: i32) -> i32 {
        if self.state != JUMP || self.elapsed >= JUMP_TICKS || size <= 0 {
            return 0;
        }
        // Translate the complete drawing on the original integer parabola.
        let t = u64::from(self.elapsed);
        let end = u64::from(JUMP_TICKS);
        (4 * (size / 3) as u64 * t * (end - t) / (end * end)) as i32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invalid_actions_restart_a_walk_without_indexing_the_table() {
        for state in [i32::MIN, -1, COMPUTER + 1, i32::MAX] {
            let mut b = Behavior::default();
            b.begin(state);
            assert_eq!(b.state, WALK);
            assert!((100..320).contains(&b.remaining));
            assert_eq!(b.frame(-1), 0);
        }
    }

    #[test]
    fn every_action_has_a_duration_and_the_chances_cover_all_rolls() {
        assert!(ACTIONS.iter().all(|a| a.ticks > 0));
        assert_eq!(ACTIONS.iter().map(|a| a.chance).sum::<u32>(), 100);
    }

    #[test]
    fn mouse_roll_keeps_the_original_timing_on_simple_sheets() {
        let mut full = Behavior {
            remaining: 1,
            random: 48_420,
            ..Behavior::default()
        };
        let mut basic = full;
        full.tick(true);
        basic.tick(false);
        assert_eq!(full.random, basic.random);
        assert_eq!((full.state, full.remaining * TICK), (COMPUTER, 10_000));
        assert_eq!((basic.state, basic.remaining * TICK), (TYPE, 4_800));
    }
}
