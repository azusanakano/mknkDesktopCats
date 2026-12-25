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

#[derive(Clone, Copy, PartialEq, Eq)]
enum SaveState {
    Saved,
    PendingWarning,
    Warned,
}

static SAVE_STATE: Local<SaveState> = Local::new(SaveState::Saved);

pub(super) fn settings_unsaved() -> bool {
    SAVE_STATE.get() != SaveState::Saved
}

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
    let mut path = Path::from(dir.units());
    path.push(&SETTINGS_FILE, false);
    PROFILE.set(path);
}

// The profile APIs return defaults for both absent and inaccessible keys.
// Only an absent file can safely be interpreted as a first run.
pub(super) fn open_profile(path: &Path) -> Result<Option<Reader>, u32> {
    match retry_conflict(|| Reader::open(path.as_ptr())) {
        Ok(file) => Ok(Some(file)),
        Err(ERROR_FILE_NOT_FOUND) => Ok(None),
        Err(error) => Err(error),
    }
}

pub(super) fn load_profile() -> Result<[i32; 2], u32> {
    let path = PROFILE.get();
    let _guard = if path.empty() {
        None
    } else {
        // The profile parent can become available between startup retries.
        unsafe { CreateDirectoryW(DIRECTORY.get().as_ptr(), 0) };
        open_profile(&path)?
    };
    load_settings();
    load_live_records();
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
    update::load_preference();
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
    let saved = commit(|path| {
        KEYS.into_iter().zip(values).all(|(key, value)| unsafe {
            WritePrivateProfileStringW(SECTION, key, number(value).as_ptr(), path.as_ptr()) != 0
        })
    });
    let next = match (saved, SAVE_STATE.get()) {
        (true, _) => SaveState::Saved,
        (false, SaveState::Saved) => SaveState::PendingWarning,
        (false, state) => state,
    };
    if SAVE_STATE.0.replace(next) != next {
        refresh_tip();
    }
}

// Keep shutdown non-interactive. Warn once until a later save succeeds.
pub(super) fn save_interactive() {
    save_settings();
    if READY.get() != 0 && SAVE_STATE.get() == SaveState::PendingWarning && !MODAL.0.replace(true) {
        SAVE_STATE.set(SaveState::Warned);
        tell(
            w!(
                "設定を保存できませんでした。変更は現在の起動中のみ有効です。空き容量と書き込み権限を確認してください。次の設定変更時と終了時に再試行します。"
            ),
            PRODUCT,
        );
        MODAL.set(false);
    }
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

// A new file must never overwrite an existing one. For an INI replacement
// the digest is mandatory. Image rollback uses the saved copy instead.
enum Destination {
    New,
    Image,
    Profile([u8; 32]),
}

// Reuse the completed file. Never repeat the writer or remove the old file.
fn move_staged(temp: W, dest: W, target: Destination) -> bool {
    let replace = !matches!(target, Destination::New);
    retry_conflict(|| unsafe {
        // A sharing violation can give another writer time to restore an INI.
        if let Destination::Profile(before) = target
            && ini_hash(dest)? != before
        {
            return Ok(false);
        }
        // MOVEFILE_WRITE_THROUGH, optionally MOVEFILE_REPLACE_EXISTING.
        if MoveFileExW(temp, dest, 8 | u32::from(replace)) != 0 {
            Ok(true)
        } else {
            Err(GetLastError())
        }
    })
    .unwrap_or(false)
}

fn temporary(dir: W, prefix: W) -> Option<Path> {
    let mut temp = Path::default();
    let id = unsafe { GetTempFileNameW(dir, prefix, 0, temp.0.as_mut_ptr()) };
    (id != 0).then_some(temp)
}

fn stage(dir: W, prefix: W, publish: impl FnOnce(&Path) -> bool) -> bool {
    let Some(temp) = temporary(dir, prefix) else {
        return false;
    };
    if publish(&temp) {
        return true;
    }
    unsafe { DeleteFileW(temp.as_ptr()) };
    false
}

// Only a missing file or a writable regular file can be a staging target.
fn existing_file(path: W) -> Option<bool> {
    let attr = unsafe { GetFileAttributesW(path) };
    if attr == u32::MAX {
        return (unsafe { GetLastError() } == ERROR_FILE_NOT_FOUND).then_some(false);
    }
    (attr & (1 | 16 | 0x400) == 0).then_some(true)
}

// An inactive side can still hold an earlier PNG after an interrupted
// save or a damaged selector. Retain its bytes until the INI is committed.
pub(super) fn stage_image(
    dir: W,
    dest: W,
    write: impl FnOnce(W) -> bool,
    commit_selector: impl FnOnce() -> bool,
) -> bool {
    let Some(exists) = existing_file(dest) else {
        return false;
    };
    let backup = if exists {
        let Some(backup) = temporary(dir, w!("bak")) else {
            return false;
        };
        if unsafe { CopyFileW(dest, backup.as_ptr(), 0) } == 0 {
            unsafe { DeleteFileW(backup.as_ptr()) };
            return false;
        }
        Some(backup)
    } else {
        None
    };
    let installed = stage(dir, w!("cat"), |temp| {
        let target = if exists {
            Destination::Image
        } else {
            Destination::New
        };
        write(temp.as_ptr()) && move_staged(temp.as_ptr(), dest, target)
    });
    let committed = installed && commit_selector();
    if installed && !committed {
        if let Some(backup) = backup {
            // If another reader blocks restoration, leave the backup intact.
            move_staged(backup.as_ptr(), dest, Destination::Image);
        } else {
            unsafe { DeleteFileW(dest) };
        }
    } else if let Some(backup) = backup {
        unsafe { DeleteFileW(backup.as_ptr()) };
    }
    committed
}

// Include every section and the original encoding, even keys we don't edit.
fn ini_hash(path: W) -> Result<[u8; 32], u32> {
    let data = Reader::open(path)?.read_all(HEAP.get(), 0..=u32::MAX)?;
    sha256(data.as_slice()).ok_or(ERROR_INVALID_DATA)
}

pub(super) fn commit(write: impl FnOnce(&Path) -> bool) -> bool {
    let path = PROFILE.get();
    if path.empty() {
        return false;
    }
    let Some(exists) = existing_file(path.as_ptr()) else {
        return false;
    };
    stage(DIRECTORY.get().as_ptr(), w!("mkn"), |temp| {
        let target = if exists {
            if unsafe { CopyFileW(path.as_ptr(), temp.as_ptr(), 0) } == 0 {
                return false;
            }
            let Ok(hash) = ini_hash(temp.as_ptr()) else {
                return false;
            };
            Destination::Profile(hash)
        } else {
            Destination::New
        };
        write(temp) && move_staged(temp.as_ptr(), path.as_ptr(), target)
    })
}

// Only the three fixed, padding-free UTF-16 record types implement this
// private trait. Every bit pattern is valid before semantic validation.
pub(super) trait Record: Copy + Default {}
impl Record for Name {}
impl Record for Source {}
impl Record for Saved {}

pub(super) fn read_record<T: Record>(path: &Path, section: W, key: W) -> Result<Option<T>, ()> {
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
pub(super) fn write_record<T: Record>(path: &Path, section: W, key: W, value: &T) -> bool {
    unsafe {
        WritePrivateProfileStructW(
            section,
            key,
            (value as *const T).cast(),
            size_of::<T>() as u32,
            path.as_ptr(),
        ) != 0
    }
}
