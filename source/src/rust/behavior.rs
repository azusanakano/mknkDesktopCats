//! Behavior ticks are 50 ms. The caller freezes them for inactive pets.
//! Keep integer state IDs at the C boundary, including invalid menu inputs.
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
const JUMP_TICKS: u32 = 40;
pub const TICK: u32 = 50;

#[repr(C)]
pub struct Action {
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
#[unsafe(no_mangle)]
pub static pet_actions: [Action; 13] = [
    action(-1, 100, 220, 38), // walk
    action(8, 45, 70, 12),    // sit
    action(9, 110, 150, 9),   // sleep
    action(10, 30, 0, 7),     // stretch
    action(11, 30, 0, 6),     // paw
    action(12, JUMP_TICKS, 0, 3),
    action(13, 35, 35, 4), // alert
    action(-1, 45, 55, 4), // run
    action(8, 52, 0, 4),   // tilt
    action(8, 40, 0, 3),   // bow
    action(8, 84, 0, 4),   // look
    action(8, 48, 0, 3),   // review
    action(14, 96, 0, 3),  // type
];

#[repr(C)]
#[derive(Default)]
pub struct Behavior {
    pub state: i32,
    pub remaining: u32,
    pub elapsed: u32,
    random: u32,
}

impl Behavior {
    fn next_random(&mut self) -> u32 {
        self.random = self.random.wrapping_mul(1664525).wrapping_add(1013904223);
        self.random
    }

    pub fn begin(&mut self, state: i32) {
        self.state = if (WALK..=TYPE).contains(&state) {
            state
        } else {
            WALK
        };
        self.elapsed = 0;
        let entry = &pet_actions[self.state as usize];
        self.remaining = entry.ticks;
        if entry.random_ticks != 0 {
            self.remaining += self.next_random() % entry.random_ticks;
        }
    }

    pub fn tick(&mut self) {
        if self.remaining > 1 {
            self.remaining -= 1;
            self.elapsed = self.elapsed.wrapping_add(1);
        } else if self.state == SLEEP {
            self.begin(STRETCH);
        } else {
            let mut roll = self.next_random() % 100;
            for (id, a) in pet_actions.iter().enumerate() {
                if roll < a.chance {
                    self.begin(id as i32);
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
        match pet_actions.get(self.state as usize) {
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

#[unsafe(no_mangle)]
pub extern "C" fn pet_behavior_init(
    out: &mut core::mem::MaybeUninit<Behavior>,
    seed: u32,
    initial: u32,
) {
    let b = out.write(Behavior {
        random: seed,
        ..Behavior::default()
    });
    b.begin(WALK);
    if initial != 0 {
        b.remaining = initial;
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn pet_behavior_begin(b: &mut Behavior, state: i32) {
    b.begin(state)
}
#[unsafe(no_mangle)]
pub extern "C" fn pet_behavior_tick(b: &mut Behavior) {
    b.tick()
}
#[unsafe(no_mangle)]
pub extern "C" fn pet_behavior_moves(b: &Behavior) -> i32 {
    b.moving() as i32
}
#[unsafe(no_mangle)]
pub extern "C" fn pet_behavior_frame(b: &Behavior, slot: i32) -> i32 {
    b.frame(slot)
}
#[unsafe(no_mangle)]
pub extern "C" fn pet_behavior_jump_offset(b: &Behavior, size: i32) -> i32 {
    b.jump_offset(size)
}

#[unsafe(no_mangle)]
pub extern "C" fn pet_behavior_timer(b: &Behavior, speed_index: i32) -> u32 {
    match b.state {
        RUN if speed_index == 2 => 16,
        JUMP => 33,
        SLEEP | STRETCH | ALERT => 200,
        _ if b.moving() => 33,
        _ => TICK,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invalid_actions_restart_a_walk_without_indexing_the_table() {
        for state in [i32::MIN, -1, TYPE + 1, i32::MAX] {
            let mut b = Behavior::default();
            b.begin(state);
            assert_eq!(b.state, WALK);
            assert!((100..320).contains(&b.remaining));
            assert_eq!(b.frame(-1), 0);
        }
    }

    #[test]
    fn every_action_has_a_duration_and_the_chances_cover_all_rolls() {
        assert!(pet_actions.iter().all(|a| a.ticks > 0));
        assert_eq!(pet_actions.iter().map(|a| a.chance).sum::<u32>(), 100);
    }
}
