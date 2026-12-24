//! Two live cats and twelve independent snapshots. Only the INI selector
//! commits a change. The previous PNG stays in place until that succeeds.
use super::*;
use crate::behavior::{WALK, supports_action};

#[derive(Clone, Copy, Default)]
#[repr(C)]
pub(super) struct Source {
    pub origin: u16,
    pub file: u16,
}
impl Source {
    fn valid(self) -> bool {
        self.origin < 2 && self.file <= 2
    }
}
#[derive(Clone, Copy)]
pub(super) struct Image {
    pub pixels: *mut u8,
    pub count: i32,
    pub source: Source,
    sheet: Option<png::SheetId>,
}
impl Image {
    const fn builtin(cat: usize) -> Self {
        Self {
            pixels: null_mut(),
            sheet: None,
            count: 0,
            source: Source {
                origin: cat as u16,
                file: 0,
            },
        }
    }
    fn from_png(source: Source, decoded: png::Decoded) -> Self {
        Self {
            source,
            pixels: decoded.pixels.take(),
            count: decoded.count,
            sheet: Some(decoded.id),
        }
    }
    fn snapshot(self) -> Snapshot {
        match self.sheet {
            Some(id) => Snapshot::Png(id),
            None => Snapshot::Builtin(self.source.origin),
        }
    }
}
#[derive(Clone, Copy, Default)]
#[repr(C)]
pub(super) struct Saved {
    pub name: Name,
    pub source: Source,
}
const _: () =
    assert!(size_of::<Saved>() == 54 && size_of::<Source>() == 4 && size_of::<Name>() == 50);

pub(super) static IMAGES: [Local<Image>; 2] =
    [Local::new(Image::builtin(0)), Local::new(Image::builtin(1))];
pub(super) static NAMES: [Local<Name>; 2] = [const { Local::new(Wide([0; 25])) }; 2];
pub(super) static LIBRARY: [Local<Saved>; SLOTS] =
    [const { Local::new(unsafe { core::mem::zeroed() }) }; SLOTS];
// Even if decoding the live PNG failed, a retry must stage on the other side.
static UNREADABLE: [Local<u16>; 2] = [const { Local::new(0) }; 2];

const NAME_KEYS: [W; 2] = [w!("cat1-name"), w!("cat2-name")];
const IMAGE_KEYS: [W; 2] = [w!("cat1-image"), w!("cat2-image")];
const SAVED: W = w!("saved-cats");
pub(super) const ORIGINAL: [&[u16]; 2] = [wide!("ゆりちゃん"), wide!("オニャンコポン")];

pub(super) fn current(cat: usize) -> Name {
    let name = NAMES[cat].get();
    if name.empty() {
        Name::from(ORIGINAL[cat])
    } else {
        name
    }
}
fn normalized(raw: Name) -> Option<Name> {
    if raw.0[24] != 0 {
        return None;
    }
    crate::text::name(&raw.0)
}
pub(super) fn load_names() {
    for cat in 0..2 {
        NAMES[cat].set(
            read_record(SECTION, NAME_KEYS[cat])
                .ok()
                .flatten()
                .and_then(normalized)
                .unwrap_or_default(),
        );
    }
}
pub(super) fn publish(cat: usize, name: Name) {
    NAMES[cat].set(name);
    let hwnd = PETS[cat].get().hwnd;
    if hwnd != 0 {
        unsafe {
            SetWindowTextW(hwnd, current(cat).as_ptr());
        }
    }
    if TRAY_ADDED.get() != 0 {
        refresh_tip()
    }
}
pub(super) fn rename(cat: usize, text: &[u16]) -> i32 {
    let Some(name) = crate::text::name(text) else {
        return READ_ERROR;
    };
    if NAMES[cat].get() == name {
        return OK;
    }
    if !commit(|path| write_record(path, SECTION, NAME_KEYS[cat], &name)) {
        return MISSING;
    }
    publish(cat, name);
    OK
}

pub(super) fn load_library() {
    for (slot, item) in LIBRARY.iter().enumerate() {
        let key = number(slot as i32 + 1);
        let result = read_record::<Saved>(SAVED, key.as_ptr());
        let invalid = Saved {
            name: Name::from(wide!("読み込み不可")),
            source: Source { origin: 2, file: 0 },
        };
        item.set(match result {
            Ok(None) => Saved::default(),
            Ok(Some(s)) if s.source.valid() => match normalized(s.name) {
                Some(name) if !name.empty() => Saved { name, ..s },
                _ => invalid,
            },
            _ => invalid,
        });
    }
}
#[derive(Clone, Copy)]
pub(super) enum Target {
    Live(usize),
    Slot(usize),
}
impl Target {
    pub fn path(self, side: u16) -> Path {
        let mut path = Path::from(DIRECTORY.get().units());
        let (prefix, index) = match self {
            Self::Live(i) => (wide!("\\custom-cat") as &[u16], i),
            Self::Slot(i) => (wide!("\\saved-cat") as &[u16], i),
        };
        path.push(prefix, false);
        path.push(number(index as i32 + 1).units(), false);
        path.push(
            if side == 2 {
                wide!("-b.png")
            } else {
                wide!(".png")
            },
            false,
        );
        path
    }
    fn previous(self) -> u16 {
        match self {
            Self::Live(cat) => IMAGES[cat].get().source.file.max(UNREADABLE[cat].get()),
            Self::Slot(slot) => LIBRARY[slot].get().source.file,
        }
    }
    fn write(self, path: W, data: &Saved) -> bool {
        match self {
            Self::Live(i) => {
                write_record(path, SECTION, NAME_KEYS[i], &data.name)
                    && write_record(path, SECTION, IMAGE_KEYS[i], &data.source)
            }
            Self::Slot(i) => {
                let key = number(i as i32 + 1);
                if data.name.empty() {
                    unsafe { WritePrivateProfileStringW(SAVED, key.as_ptr(), null(), path) != 0 }
                } else {
                    write_record(path, SAVED, key.as_ptr(), data)
                }
            }
        }
    }
    fn discard(self, side: u16) {
        if side != 0 {
            unsafe {
                DeleteFileW(self.path(side).as_ptr());
            }
        }
    }
}
fn replace(cat: usize, image: Image) {
    free(IMAGES[cat].0.replace(image).pixels);
    UNREADABLE[cat].set(0);
}
pub(super) fn clear_images() {
    for i in 0..2 {
        replace(i, Image::builtin(i))
    }
}
pub(super) fn restore(cat: usize) -> i32 {
    if PROFILE.get().empty() {
        return OK;
    }
    let saved = match read_record::<Source>(SECTION, IMAGE_KEYS[cat]) {
        Ok(v) => v,
        Err(_) => return READ_ERROR,
    };
    let source = saved.unwrap_or(Source {
        origin: cat as u16,
        file: 1,
    });
    if !source.valid() {
        return READ_ERROR;
    }
    let image = if source.file == 0 {
        Image::builtin(source.origin as usize)
    } else {
        let path = Target::Live(cat).path(source.file);
        match png::open(path.as_ptr()) {
            Ok(decoded) => Image::from_png(source, decoded),
            Err(MISSING) if saved.is_none() => Image::builtin(cat),
            Err(_) => {
                UNREADABLE[cat].set(source.file);
                return READ_ERROR;
            }
        }
    };
    replace(cat, image);
    OK
}

pub(super) const IMAGE_CHANGED: i32 = -5;
// Built-in frames are immutable. For external images, keep the full sheet ID.
#[derive(Clone, Copy)]
pub(super) enum Snapshot {
    Builtin(u16),
    Png(png::SheetId),
}

// Only publish a new live image after its INI selector has been committed.
// A walk-only sheet cannot display a pending mouse sequence.
fn install(cat: usize, image: Image, name: Name) {
    replace(cat, image);
    let pet = &PETS[cat];
    pet.edit(|p| {
        p.rendered = 0;
        if !supports_action(p.motion.behavior.state, image.has_gestures()) {
            p.motion.begin(WALK, motion::Control::Automatic);
        }
    });
    if pet.get().hwnd != 0 {
        cache(pet, size());
        render(pet);
        refresh_timer();
    }
    publish(cat, name);
}

fn store(target: Target, name: Name, origin: u16, input: W, expected: Option<Snapshot>) -> i32 {
    if PROFILE.get().empty() {
        return SAVE_ERROR;
    }
    let expected_id = match expected {
        Some(Snapshot::Png(id)) if !input.is_null() => Some(id),
        Some(Snapshot::Builtin(cat)) if input.is_null() && cat == origin => None,
        Some(_) => return IMAGE_CHANGED,
        None => None,
    };
    let old = target.previous();
    let file = match (input.is_null(), old) {
        (true, _) => 0,
        (false, 2) => 1,
        (false, _) => 2,
    };
    let source = Source { origin, file };
    let record = Saved { name, source };
    let commit_selector = || commit(|path| target.write(path, &record));
    let decoded = if input.is_null() {
        if !commit_selector() {
            return SAVE_ERROR;
        }
        None
    } else {
        let dest = target.path(file);
        match png::load(
            input,
            DIRECTORY.get().as_ptr(),
            dest.as_ptr(),
            expected_id,
            commit_selector,
        ) {
            Ok(image) => Some(image),
            Err(MISSING) => return READ_ERROR,
            Err(status) => return status,
        }
    };
    target.discard(old);
    match target {
        Target::Slot(i) => LIBRARY[i].set(record),
        Target::Live(i) => {
            let image = match decoded {
                Some(png) => Image::from_png(source, png),
                None => Image::builtin(origin as usize),
            };
            install(i, image, name);
        }
    }
    OK
}
pub(super) fn set_image(cat: usize, path: W) -> i32 {
    store(Target::Live(cat), NAMES[cat].get(), cat as u16, path, None)
}
fn copy_record(from: Target, to: Target, data: Saved, expected: Option<Snapshot>) -> i32 {
    if data.name.empty() {
        return MISSING;
    }
    if !data.source.valid() {
        return READ_ERROR;
    }
    let path = from.path(data.source.file);
    store(
        to,
        data.name,
        data.source.origin,
        if data.source.file == 0 {
            null()
        } else {
            path.as_ptr()
        },
        expected,
    )
}
pub(super) fn save_slot(slot: usize, cat: usize) -> i32 {
    let image = IMAGES[cat].get();
    copy_record(
        Target::Live(cat),
        Target::Slot(slot),
        Saved {
            name: current(cat),
            source: image.source,
        },
        Some(image.snapshot()),
    )
}
pub(super) fn select(cat: usize, slot: usize, snapshot: Option<Snapshot>) -> i32 {
    copy_record(
        Target::Slot(slot),
        Target::Live(cat),
        LIBRARY[slot].get(),
        snapshot,
    )
}
pub(super) fn delete(slot: usize) -> i32 {
    if LIBRARY[slot].get().name.empty() {
        return MISSING;
    }
    store(Target::Slot(slot), Name::default(), 0, null(), None)
}
