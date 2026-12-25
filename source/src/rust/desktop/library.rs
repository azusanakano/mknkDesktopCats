//! Two live cats and twelve independent snapshots. Only the INI selector
//! commits a change. The previous PNG stays in place until that succeeds.
use super::*;
use crate::behavior::{WALK, supports_action};

#[derive(Clone, Copy, Default, PartialEq, Eq)]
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
#[derive(Clone, Copy, Default, PartialEq, Eq)]
#[repr(C)]
pub(super) struct Saved {
    pub name: Name,
    pub source: Source,
}
const _: () =
    assert!(size_of::<Saved>() == 54 && size_of::<Source>() == 4 && size_of::<Name>() == 50);

pub(super) static IMAGES: [Local<Image>; 2] =
    [Local::new(Image::builtin(0)), Local::new(Image::builtin(1))];
// Keep the exact records we saw, including missing legacy keys and damaged values.
#[derive(Clone, Copy, PartialEq, Eq)]
struct LiveRecord {
    name: Result<Option<Name>, ()>,
    image: Result<Option<Source>, ()>,
}
static LIVE: [Local<LiveRecord>; 2] = [const {
    Local::new(LiveRecord {
        name: Ok(None),
        image: Ok(None),
    })
}; 2];

impl LiveRecord {
    fn read(cat: usize, path: &Path) -> Self {
        Self {
            name: read_record(path, SECTION, NAME_KEYS[cat]),
            image: read_record(path, SECTION, IMAGE_KEYS[cat]),
        }
    }
    fn unchanged(cat: usize, path: &Path) -> bool {
        Self::read(cat, path) == LIVE[cat].get()
    }
}

pub(super) fn custom_name(cat: usize) -> Name {
    LIVE[cat]
        .get()
        .name
        .ok()
        .flatten()
        .and_then(normalized)
        .unwrap_or_default()
}

pub(super) static LIBRARY: [Local<Saved>; SLOTS] =
    [const { Local::new(unsafe { core::mem::zeroed() }) }; SLOTS];
// Even if decoding the live PNG failed, a retry must stage on the other side.
static UNREADABLE: [Local<u16>; 2] = [const { Local::new(0) }; 2];

const NAME_KEYS: [W; 2] = [w!("cat1-name"), w!("cat2-name")];
const IMAGE_KEYS: [W; 2] = [w!("cat1-image"), w!("cat2-image")];
const SAVED: W = w!("saved-cats");
pub(super) const ORIGINAL: [&[u16]; 2] = [wide!("ゆりちゃん"), wide!("オニャンコポン")];

pub(super) fn current(cat: usize) -> Name {
    let name = custom_name(cat);
    if name.empty() {
        Name::from(ORIGINAL[cat])
    } else {
        name
    }
}
fn normalized(raw: Name) -> Option<Name> {
    if raw.0[crate::text::NAME_LIMIT] != 0 {
        return None;
    }
    crate::text::name(&raw.0)
}
pub(super) fn load_live_records() {
    let path = PROFILE.get();
    for (cat, saved) in LIVE.iter().enumerate() {
        saved.set(LiveRecord::read(cat, &path));
    }
}
fn refresh_name(cat: usize) {
    let hwnd = PETS[cat].get().hwnd;
    if hwnd != 0 {
        unsafe {
            SetWindowTextW(hwnd, current(cat).as_ptr());
        }
    }
    refresh_tip();
}
pub(super) fn rename(cat: usize, text: &[u16]) -> i32 {
    let Some(name) = crate::text::name(text) else {
        return READ_ERROR;
    };
    if custom_name(cat) == name {
        return OK;
    }
    let mut error = MISSING;
    if !commit(|path| {
        if !LiveRecord::unchanged(cat, path) {
            error = LIVE_CHANGED;
            return false;
        }
        write_record(path, SECTION, NAME_KEYS[cat], &name)
    }) {
        return error;
    }
    LIVE[cat].edit(|saved| saved.name = Ok(Some(name)));
    refresh_name(cat);
    OK
}

// Interpret missing and damaged slots identically at startup and on a write.
fn read_slot(path: &Path, slot: usize) -> Saved {
    let key = number(slot as i32 + 1);
    let result = read_record::<Saved>(path, SAVED, key.as_ptr());
    if let Ok(None) = result {
        return Saved::default();
    }
    if let Ok(Some(s)) = result
        && s.source.valid()
        && let Some(name) = normalized(s.name)
        && !name.empty()
    {
        return Saved { name, ..s };
    }
    Saved {
        name: Name::from(wide!("読み込み不可")),
        source: Source { origin: 2, file: 0 },
    }
}

pub(super) fn load_library() {
    let path = PROFILE.get();
    for (slot, item) in LIBRARY.iter().enumerate() {
        item.set(read_slot(&path, slot));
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
    let saved = match LIVE[cat].get().image {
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
pub(super) const SLOT_CHANGED: i32 = -6;
pub(super) const LIVE_CHANGED: i32 = -7;
// Built-in frames are immutable. For external images, keep the full sheet ID.
#[derive(Clone, Copy)]
pub(super) enum Snapshot {
    Builtin(u16),
    Png(png::SheetId),
}

// Only publish a new live image after its INI selector has been committed.
// A walk-only sheet cannot display a pending mouse sequence.
fn install(cat: usize, image: Image) {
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
    refresh_name(cat);
}

// Only a selection changes both fields. A save or deletion edits one slot.
#[derive(Clone, Copy)]
enum Change {
    Image(usize),
    Select { cat: usize, slot: usize },
    Slot(usize),
}

impl Change {
    fn target(self) -> Target {
        match self {
            Self::Image(cat) | Self::Select { cat, .. } => Target::Live(cat),
            Self::Slot(slot) => Target::Slot(slot),
        }
    }
    fn verify(self, path: &Path) -> Result<(), i32> {
        let _guard = open_profile(path).map_err(|_| SAVE_ERROR)?;
        if let Target::Live(cat) = self.target()
            && !LiveRecord::unchanged(cat, path)
        {
            return Err(LIVE_CHANGED);
        }
        if let Self::Slot(i) | Self::Select { slot: i, .. } = self
            && read_slot(path, i) != LIBRARY[i].get()
        {
            return Err(SLOT_CHANGED);
        }
        Ok(())
    }
    fn write(self, path: &Path, data: &Saved) -> bool {
        match self {
            Self::Image(i) => write_record(path, SECTION, IMAGE_KEYS[i], &data.source),
            Self::Select { cat, .. } => {
                write_record(path, SECTION, NAME_KEYS[cat], &data.name)
                    && write_record(path, SECTION, IMAGE_KEYS[cat], &data.source)
            }
            Self::Slot(i) => {
                let key = number(i as i32 + 1);
                if data.name.empty() {
                    unsafe {
                        WritePrivateProfileStringW(SAVED, key.as_ptr(), null(), path.as_ptr()) != 0
                    }
                } else {
                    write_record(path, SAVED, key.as_ptr(), data)
                }
            }
        }
    }

    fn publish(self, record: Saved, decoded: Option<png::Decoded>) {
        match self.target() {
            Target::Slot(i) => LIBRARY[i].set(record),
            Target::Live(i) => {
                LIVE[i].edit(|saved| {
                    saved.image = Ok(Some(record.source));
                    if matches!(self, Self::Select { .. }) {
                        saved.name = Ok(Some(record.name));
                    }
                });
                let image = match decoded {
                    Some(png) => Image::from_png(record.source, png),
                    None => Image::builtin(record.source.origin as usize),
                };
                install(i, image);
            }
        }
    }
}

fn store(change: Change, name: Name, origin: u16, input: W, expected: Option<Snapshot>) -> i32 {
    let target = change.target();
    let profile = PROFILE.get();
    if profile.empty() {
        return SAVE_ERROR;
    }
    // Check before touching either PNG, then check the exact INI copy we edit.
    if let Err(status) = change.verify(&profile) {
        return status;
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
    let mut save_error = SAVE_ERROR;
    let mut commit_selector = || {
        commit(|path| {
            if let Err(status) = change.verify(path) {
                save_error = status;
                return false;
            }
            change.write(path, &record)
        })
    };
    let decoded = if input.is_null() {
        if !commit_selector() {
            return save_error;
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
            Err(SAVE_ERROR) => return save_error,
            Err(MISSING) => return READ_ERROR,
            Err(status) => return status,
        }
    };
    target.discard(old);
    change.publish(record, decoded);
    OK
}
pub(super) fn set_image(cat: usize, path: W) -> i32 {
    store(Change::Image(cat), Name::default(), cat as u16, path, None)
}
fn copy_record(from: Target, to: Change, data: Saved, expected: Option<Snapshot>) -> i32 {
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
        Change::Slot(slot),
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
        Change::Select { cat, slot },
        LIBRARY[slot].get(),
        snapshot,
    )
}
pub(super) fn delete(slot: usize) -> i32 {
    if LIBRARY[slot].get().name.empty() {
        return MISSING;
    }
    store(Change::Slot(slot), Name::default(), 0, null(), None)
}
