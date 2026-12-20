//! Stage a complete INI beside the original. Preserve unrelated sections,
//! the encoding and the previous known-good file on every failure.
use super::*;

pub(super) type Path = Wide<640>;
local!(DIRECTORY:Wide<560>=Wide([0;560]));
local!(PROFILE:Path=Wide([0;640]));
pub(super) const SECTION: W = w!("desktop-cats");
// Keep the actual compatibility path inspectable in optimized PE builds.
#[used]
static SETTINGS_FILE: [u16; 14] = crate::text::literal("\\settings.ini");

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub(super) struct Settings {
    pub visible: [i32; 2],
    pub paused: i32,
    pub through: i32,
    pub auto_hide: i32,
    pub size: i32,
    pub speed: i32,
    pub positions: [Point; 2],
}
local!(SETTINGS:Settings=unsafe{core::mem::zeroed()});

fn absolute(path: &[u16]) -> bool {
    match path {
        [65..=90 | 97..=122, 58, 47 | 92, ..] => true,
        [47 | 92, 47 | 92, c, ..] => !matches!(c, 0 | 47 | 92),
        _ => false,
    }
}
pub(super) fn init_path() {
    PROFILE.set(Path::default());
    let mut dir = Wide::<560>::default();
    let len = unsafe { GetEnvironmentVariableW(w!("APPDATA"), dir.0.as_mut_ptr(), 520) };
    if len == 0 || len >= 520 || !absolute(dir.units()) {
        return;
    }
    dir.push(wide!("\\mknkDesktopCats"), false);
    DIRECTORY.set(dir);
    unsafe {
        CreateDirectoryW(dir.as_ptr(), 0);
    }
    let mut path = Path::from(dir.units());
    path.push(&SETTINGS_FILE, false);
    PROFILE.set(path);
}

// The profile APIs return defaults for both absent and inaccessible keys.
// Keep an existing INI readable and stable until all of its selectors have
// been consumed. A missing file is a legitimate first run or legacy profile.
pub(super) fn load_profile() -> Result<[i32; 2], u32> {
    let path = PROFILE.get();
    let _guard = if path.empty() {
        None
    } else {
        match retry_conflict(|| Reader::open(path.as_ptr())) {
            Ok(file) => Some(file),
            Err(ERROR_FILE_NOT_FOUND) => None,
            Err(error) => return Err(error),
        }
    };
    load_settings();
    load_names();
    load_library();
    Ok([restore(0), restore(1)])
}

const KEYS: [W; 11] = [
    w!("yuri-visible"),
    w!("onyankopon-visible"),
    w!("paused"),
    w!("click-through"),
    w!("auto-hide-fullscreen"),
    w!("size"),
    w!("speed"),
    w!("yuri-x"),
    w!("yuri-y"),
    w!("onyankopon-x"),
    w!("onyankopon-y"),
];

pub(super) fn load_settings() {
    let path = PROFILE.get();
    let read = |i: usize, fallback: i32| {
        if path.empty() {
            fallback
        } else {
            unsafe { GetPrivateProfileIntW(SECTION, KEYS[i], fallback, path.as_ptr()) as i32 }
        }
    };
    let yes = |i, f| i32::from(read(i, f) != 0);
    let point = |i| Point {
        x: read(i, -30000),
        y: read(i + 1, -30000),
    };
    SETTINGS.set(Settings {
        visible: [yes(0, 1), yes(1, 1)],
        paused: yes(2, 0),
        through: yes(3, 0),
        auto_hide: yes(4, 1),
        size: read(5, 1).clamp(0, 2),
        speed: read(6, 1).clamp(0, 2),
        positions: [point(7), point(9)],
    });
}

pub(super) fn save_settings() {
    if READY.get() == 0 {
        return;
    }
    let [a, b] = PETS.each_ref().map(Local::get);
    let s = SETTINGS.get();
    let values = [
        a.visible,
        b.visible,
        s.paused,
        s.through,
        s.auto_hide,
        s.size,
        s.speed,
        a.motion.x,
        a.motion.base_y,
        b.motion.x,
        b.motion.base_y,
    ];
    commit(|path| {
        KEYS.into_iter().zip(values).all(|(key, value)| unsafe {
            WritePrivateProfileStringW(SECTION, key, number(value).as_ptr(), path) != 0
        })
    });
}

// Bound retries on the UI thread. Only retry the failing Windows operation.
fn retry_conflict<T>(mut attempt: impl FnMut() -> Result<T, u32>) -> Result<T, u32> {
    const ERROR_ACCESS_DENIED: u32 = 5;
    const ERROR_SHARING_VIOLATION: u32 = 32;
    for delay_ms in [1, 4, 16] {
        match attempt() {
            Err(ERROR_ACCESS_DENIED | ERROR_SHARING_VIOLATION) => unsafe { Sleep(delay_ms) },
            result => return result,
        }
    }
    attempt()
}

// Reuse the completed file. Never repeat the writer or remove the old file.
fn replace_staged(temp: W, dest: W) -> bool {
    retry_conflict(|| unsafe {
        if MoveFileExW(temp, dest, 1 | 8) != 0 {
            Ok(())
        } else {
            Err(GetLastError())
        }
    })
    .is_ok()
}

pub(super) fn stage(dir: W, prefix: W, dest: W, write: impl FnOnce(W) -> bool) -> bool {
    let mut temp = Path::default();
    unsafe {
        if GetTempFileNameW(dir, prefix, 0, temp.0.as_mut_ptr()) == 0 {
            return false;
        }
        if write(temp.as_ptr()) && replace_staged(temp.as_ptr(), dest) {
            return true;
        }
        DeleteFileW(temp.as_ptr());
    }
    false
}
pub(super) fn commit(write: impl FnOnce(W) -> bool) -> bool {
    let path = PROFILE.get();
    if path.empty() {
        return false;
    }
    let attr = unsafe { GetFileAttributesW(path.as_ptr()) };
    let exists = attr != u32::MAX;
    // Reject read-only files, directories, reparse points and unknown errors.
    if exists && attr & (1 | 16 | 0x400) != 0 {
        return false;
    }
    if !exists && unsafe { GetLastError() != ERROR_FILE_NOT_FOUND } {
        return false;
    }
    stage(DIRECTORY.get().as_ptr(), w!("mkn"), path.as_ptr(), |temp| {
        (!exists || unsafe { CopyFileW(path.as_ptr(), temp, 0) != 0 }) && write(temp)
    })
}

// Only the three fixed, padding-free UTF-16 record types implement this
// private trait. Every bit pattern is valid before semantic validation.
pub(super) trait Record: Copy + Default {}
impl Record for Name {}
impl Record for Source {}
impl Record for Saved {}

pub(super) fn read_record<T: Record>(section: W, key: W) -> Result<Option<T>, ()> {
    let path = PROFILE.get();
    if path.empty() {
        return Ok(None);
    }
    let mut value = T::default();
    unsafe {
        if GetPrivateProfileStructW(
            section,
            key,
            (&raw mut value).cast(),
            size_of::<T>() as u32,
            path.as_ptr(),
        ) != 0
        {
            return Ok(Some(value));
        }
        // A failed checksum is not an empty slot or a pre-v1.14 profile.
        // Two different defaults also distinguish a literal "?" from absence.
        for marker in [b'?', b'!'] {
            let fallback = [u16::from(marker), 0];
            let mut buf = [0; 3];
            GetPrivateProfileStringW(
                section,
                key,
                fallback.as_ptr(),
                buf.as_mut_ptr(),
                3,
                path.as_ptr(),
            );
            if buf[..2] != fallback {
                return Err(());
            }
        }
        Ok(None)
    }
}
pub(super) fn write_record<T: Record>(path: W, section: W, key: W, value: &T) -> bool {
    unsafe {
        WritePrivateProfileStructW(
            section,
            key,
            (value as *const T).cast(),
            size_of::<T>() as u32,
            path,
        ) != 0
    }
}
