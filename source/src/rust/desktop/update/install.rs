//! Never unpack a ZIP or look up the profile. The only target is this module's
//! executable. Keep the replacement locked from creation through final rename.
use super::*;

const DELETE: u32 = 0x10000;
const BACKUP: &[u16] = wide!(concat!(".v", env!("CATS_VERSION"), ".bak"));
const TEMP: &[u16] = wide!(".update.tmp");

#[repr(C)]
struct Rename {
    replace: u32,
    root: Handle,
    bytes: u32,
    name: [u16; 640],
}
const _: () = assert!(core::mem::offset_of!(Rename, name) == 20);

// BY_HANDLE_FILE_INFORMATION is thirteen DWORDs, including volume and file ID.
#[derive(Clone, Copy, PartialEq, Eq)]
#[repr(C)]
pub(super) struct FileInfo {
    attributes: u32,
    created: [u32; 2],
    accessed: [u32; 2],
    written: [u32; 2],
    volume: u32,
    size: [u32; 2],
    links: u32,
    id: [u32; 2],
}
imports! {
    GetFileInformationByHandle(Handle,*mut FileInfo)->i32;
    SetFileInformationByHandle(Handle,u32,*const u8,u32)->i32;
    SetFilePointerEx(Handle,i64,usize,u32)->i32;
    FlushFileBuffers(Handle)->i32;
}

#[derive(Clone, Copy)]
pub(super) struct Target {
    path: Path,
    original: FileInfo,
}

fn identify(file: &Reader) -> Option<FileInfo> {
    let mut data: FileInfo = unsafe { core::mem::zeroed() };
    if unsafe { GetFileInformationByHandle(file.0, &mut data) } == 0
        || data.attributes & (16 | 0x400) != 0
    {
        return None;
    }
    // Access time is volatile. NORMAL is the placeholder for no other attributes.
    data.accessed = [0; 2];
    data.attributes &= !0x80;
    Some(data)
}

impl Target {
    fn matches(&self, current: &Reader) -> bool {
        // Remember the startup identity even when read-only. Only accept the
        // original file, and only while the read-only flag is clear.
        let mut expected = self.original;
        expected.attributes &= !1;
        identify(current) == Some(expected)
    }

    pub(super) fn writable(&self) -> bool {
        Reader::open(self.path.as_ptr()).is_ok_and(|file| self.matches(&file))
    }
}

pub(super) fn target() -> Option<Target> {
    let mut path = Path::default();
    let len = unsafe { GetModuleFileNameW(0, path.0.as_mut_ptr(), path.0.len() as u32) } as usize;
    if len == 0
        || len + BACKUP.len().max(TEMP.len()) >= path.0.len()
        || !path
            .units()
            .ends_with(crate::text::terminated(wide!("\\mknkDesktopCats.exe")))
    {
        return None;
    }
    let original = identify(&Reader::open(path.as_ptr()).ok()?)?;
    Some(Target { path, original })
}

fn disposition(file: &Reader, delete: bool) -> bool {
    let flag = i32::from(delete);
    unsafe { SetFileInformationByHandle(file.0, 4, (&raw const flag).cast(), 4) != 0 }
}

pub(super) fn prepare(target: &Target, release: Release, bytes: &mut [u8]) -> Result<Reader, ()> {
    if !target.writable() || !release.matches(bytes) {
        return Err(());
    }
    let mut temp = target.path;
    temp.push(TEMP, false);
    unsafe {
        // CREATE_NEW and no sharing. Never truncate or follow an existing path.
        let handle = CreateFileW(temp.as_ptr(), 0xc0000000 | DELETE, 0, 0, 1, 0x80, 0);
        if handle == usize::MAX {
            return Err(());
        }
        let file = Reader(handle);
        // Closing the handle (including process shutdown) discards the file.
        if !disposition(&file, true) {
            return Err(());
        }
        let mut n = 0;
        let size = bytes.len() as u32;
        if WriteFile(handle, bytes.as_ptr(), size, &mut n, 0) == 0
            || n != size
            || FlushFileBuffers(handle) == 0
            || SetFilePointerEx(handle, 0, 0, 0) == 0
            || ReadFile(handle, bytes.as_mut_ptr(), size, &mut n, 0) == 0
            || n != size
            || sha256(bytes) != Some(release.digest)
        {
            return Err(());
        }
        Ok(file)
    }
}

fn rename_file(file: &Reader, destination: &Path) -> bool {
    let info = Rename {
        replace: 0,
        root: 0,
        bytes: (destination.units().len() * 2) as u32,
        name: destination.0,
    };
    unsafe {
        SetFileInformationByHandle(
            file.0,
            3,
            (&raw const info).cast(),
            size_of::<Rename>() as u32,
        ) != 0
    }
}

pub(super) fn apply(target: &Target, ready: Reader) -> Result<(), Path> {
    apply_with(target, ready, rename_file)
}

pub(super) fn apply_with(
    target: &Target,
    ready: Reader,
    place: impl FnOnce(&Reader, &Path) -> bool,
) -> Result<(), Path> {
    let path = target.path;
    let mut backup = path;
    backup.push(BACKUP, false);
    // Open the file itself (never a reparse target) and check it still refers
    // to the build observed at startup. Both renames refuse to overwrite.
    let raw = unsafe { CreateFileW(path.as_ptr(), DELETE | 0x80, 1, 0, 3, 0x00200000, 0) };
    if raw == usize::MAX {
        return Err(path);
    }
    let old = Reader(raw);
    if !target.matches(&old) || !disposition(&ready, false) {
        return Err(path);
    }
    let moved = rename_file(&old, &backup);
    if moved && place(&ready, &path) {
        return Ok(());
    }
    let restored = !moved || rename_file(&old, &path);
    disposition(&ready, true);
    Err(if restored { path } else { backup })
}
