//! One system-wide sample per second, shared by both cats on the UI thread.
use super::{GetSystemTimes, Local};

const INTERVAL_MS: u64 = 1000;
const START_PERCENT: u64 = 80;
const STOP_PERCENT: u64 = 60;

#[derive(Clone, Copy)]
struct Times {
    idle: u64,
    kernel: u64,
    user: u64,
}

impl Times {
    fn read() -> Option<Self> {
        let (mut idle, mut kernel, mut user) = (0, 0, 0);
        // Win64 FILETIME is two little-endian DWORDs. Each output has eight
        // writable bytes and at least the alignment required by FILETIME.
        let ok = unsafe { GetSystemTimes(&mut idle, &mut kernel, &mut user) };
        (ok != 0).then_some(Self { idle, kernel, user })
    }

    fn should_switch(self, previous: Self, high: bool) -> Option<bool> {
        // GetSystemTimes includes idle time in kernel time.
        let kernel = self.kernel.checked_sub(previous.kernel)?;
        let user = self.user.checked_sub(previous.user)?;
        let idle = self.idle.checked_sub(previous.idle)?;
        let total = kernel.checked_add(user)?;
        if total == 0 || idle > kernel {
            return None;
        }
        let busy = (total - idle).checked_mul(100)?;
        Some(if high {
            busy <= total.checked_mul(STOP_PERCENT)?
        } else {
            busy >= total.checked_mul(START_PERCENT)?
        })
    }
}

#[derive(Clone, Copy)]
struct Load {
    next_ms: u64,
    previous: Option<Times>,
    high: bool,
    pending: bool,
}

impl Load {
    const NEW: Self = Self {
        next_ms: 0,
        previous: None,
        high: false,
        pending: false,
    };

    fn poll(&mut self, now: u64, read: impl FnOnce() -> Option<Times>) -> bool {
        if now < self.next_ms {
            return self.high;
        }
        // Discard stale history after sleep or an extended timer stall.
        if now - self.next_ms > 2 * INTERVAL_MS {
            self.previous = None;
        }
        self.next_ms = now.saturating_add(INTERVAL_MS);
        let previous = core::mem::replace(&mut self.previous, read());
        let change = self
            .previous
            .zip(previous)
            .and_then(|(current, old)| current.should_switch(old, self.high));
        // Both transitions require two consecutive qualifying intervals.
        match change {
            Some(true) if self.pending => {
                self.high = !self.high;
                self.pending = false;
            }
            Some(change) => self.pending = change,
            None => {
                self.high = false;
                self.pending = false;
            }
        }
        self.high
    }
}

pub(super) fn high(now: u64) -> bool {
    static LOAD: Local<Load> = Local::new(Load::NEW);
    let mut load = LOAD.get();
    let high = load.poll(now, Times::read);
    LOAD.set(load);
    high
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compare_cpu_deltas_without_rounding_or_double_counting_idle() {
        let old = Times {
            idle: 900,
            kernel: 1200,
            user: 3700,
        };
        let sample = |idle| Times {
            idle: old.idle + idle,
            kernel: old.kernel + 500,
            user: old.user + 500,
        };
        assert_eq!(sample(200).should_switch(old, false), Some(true));
        assert_eq!(sample(201).should_switch(old, false), Some(false));
        assert_eq!(sample(399).should_switch(old, true), Some(false));
        assert_eq!(sample(400).should_switch(old, true), Some(true));
        assert_eq!(sample(501).should_switch(old, false), None);
        assert_eq!(old.should_switch(old, false), None);
        assert_eq!(old.should_switch(sample(0), false), None);
    }

    #[test]
    fn a_failed_read_or_a_long_gap_needs_a_fresh_baseline() {
        let mut load = Load::NEW;
        let sample = |user| {
            Some(Times {
                idle: 0,
                kernel: 0,
                user,
            })
        };
        assert!(!load.poll(0, || sample(10)));
        assert!(!load.poll(999, || panic!("polled early")));
        assert!(!load.poll(1000, || sample(20)));
        assert!(!load.poll(2000, || None));
        assert!(!load.poll(3000, || sample(30)));
        assert!(!load.poll(4000, || sample(40)));
        assert!(load.poll(5000, || sample(50)));
        assert!(!load.poll(60000, || sample(600)));
        assert!(!load.poll(61000, || sample(610)));
        assert!(load.poll(62000, || sample(620)));
    }
}

#[cfg(all(test, windows, feature = "native"))]
mod native {
    use super::Times;

    #[test]
    fn windows_cpu_times_advance() {
        let first = Times::read().expect("GetSystemTimes");
        std::thread::sleep(std::time::Duration::from_millis(150));
        let second = Times::read().expect("GetSystemTimes");
        assert!(second.should_switch(first, false).is_some());
    }
}
