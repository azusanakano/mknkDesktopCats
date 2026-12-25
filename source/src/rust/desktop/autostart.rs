//! Per-user Windows startup registration. Compare the complete command so a
//! moved copy or an entry with extra arguments is never silently removed.
use super::*;

const RUN_KEY: W = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
const USER: Handle = 0x80000001u32 as i32 as isize as usize;
const REG_SZ: u32 = 1;
const PATH_CAPACITY: usize = 895;
type CommandLine = Wide<{ PATH_CAPACITY + 2 }>;

#[derive(PartialEq, Eq)]
pub(super) enum Registration {
    Off,
    Current,
    Other {
        kind: u32,
        len: u32,
        value: CommandLine,
    },
    Unavailable,
}

fn startup_line() -> Option<CommandLine> {
    let mut line = CommandLine::default();
    let n =
        unsafe { GetModuleFileNameW(0, line.0[1..].as_mut_ptr(), PATH_CAPACITY as u32) } as usize;
    if n == 0 || n >= PATH_CAPACITY {
        return None;
    }
    line.0[0] = 34;
    line.0[n + 1] = 34;
    Some(line)
}

fn matches_path(command: &[u16], quoted: &[u16]) -> bool {
    let expected = if command.len() == quoted.len() {
        quoted
    } else {
        &quoted[1..quoted.len() - 1]
    };
    command.len() == expected.len()
        && unsafe {
            CompareStringOrdinal(
                command.as_ptr(),
                command.len() as i32,
                expected.as_ptr(),
                expected.len() as i32,
                1,
            ) == 2
        }
}

struct RunKey(Handle);

impl Drop for RunKey {
    fn drop(&mut self) {
        unsafe { RegCloseKey(self.0) };
    }
}

impl RunKey {
    fn read(&self) -> Registration {
        let mut value = CommandLine::default();
        let (mut len, mut kind) = (core::mem::size_of_val(&value) as u32, 0);
        let status = unsafe {
            RegQueryValueExW(
                self.0,
                PRODUCT,
                null_mut(),
                &mut kind,
                value.0.as_mut_ptr().cast(),
                &mut len,
            )
        };
        match status {
            0 => classify(kind, len, value),
            2 => Registration::Off,
            // An oversized value cannot be compared after confirmation.
            _ => Registration::Unavailable,
        }
    }

    fn set_current(&self) -> bool {
        let Some(line) = startup_line() else {
            return false;
        };
        unsafe {
            RegSetValueExW(
                self.0,
                PRODUCT,
                0,
                REG_SZ,
                line.as_ptr().cast(),
                ((line.units().len() + 1) * 2) as u32,
            ) == 0
        }
    }
}

// Preserve the exact type, length and raw data for any non-matching entry.
fn classify(kind: u32, len: u32, value: CommandLine) -> Registration {
    if kind == REG_SZ && len % 2 == 0 {
        let Some(line) = startup_line() else {
            return Registration::Unavailable;
        };
        let units = &value.0[..len as usize / 2];
        if matches_path(units.strip_suffix(&[0]).unwrap_or(units), line.units()) {
            return Registration::Current;
        }
    }
    Registration::Other { kind, len, value }
}

pub(super) fn registration() -> Registration {
    let mut key = 0;
    match unsafe { RegOpenKeyExW(USER, RUN_KEY, 0, 1, &mut key) } {
        0 => RunKey(key).read(),
        2 => Registration::Off,
        _ => Registration::Unavailable,
    }
}

pub(super) fn toggle(expected: &Registration) -> bool {
    if *expected == Registration::Unavailable {
        return false;
    }
    let mut key = 0;
    if unsafe { RegCreateKeyExW(USER, RUN_KEY, 0, null_mut(), 0, 3, 0, &mut key, null_mut()) } != 0
    {
        return false;
    }
    let key = RunKey(key);
    // Recheck after the dialog on the same handle used for the change.
    if key.read() != *expected {
        return false;
    }
    if *expected == Registration::Current {
        matches!(unsafe { RegDeleteValueW(key.0, PRODUCT) }, 0 | 2)
    } else {
        key.set_current()
    }
}
