//! Decode and, if requested, store the same bounded PNG snapshot. No file
//! handle, codec lock or temporary buffer survives an unsuccessful import.
use super::*;
use crate::cat_image::{cat_frame_count, prepare};

#[repr(C)]
pub(super) struct Picker {
    bytes: u32,
    owner: Handle,
    instance: Handle,
    filter: W,
    custom: W,
    max_custom: u32,
    index: u32,
    file: *mut u16,
    max_file: u32,
    file_title: *mut u16,
    title_size: u32,
    dir: W,
    title: W,
    flags: u32,
    offset: u16,
    extension: u16,
    default_ext: W,
    data: isize,
    hook: usize,
    template: W,
    reserved: usize,
    reserved_word: u32,
    extra: u32,
}
#[repr(C)]
pub(super) struct Startup {
    version: u32,
    debug: usize,
    no_thread: i32,
    no_external: i32,
}
#[repr(C)]
pub(super) struct Lock {
    width: u32,
    height: u32,
    stride: i32,
    format: i32,
    pixels: *mut u8,
    reserved: usize,
}
#[repr(C)]
pub(super) struct Stream {
    vtable: *const Methods,
}
#[repr(C)]
struct Methods {
    query: usize,
    add_ref: usize,
    release: unsafe extern "win64" fn(*mut Stream) -> u32,
}
const _: () =
    assert!(size_of::<Picker>() == 152 && size_of::<Startup>() == 24 && size_of::<Lock>() == 32);
imports! {
    GetOpenFileNameW(*mut Picker)->i32;
    CommDlgExtendedError()->u32;
    GetFileSizeEx(Handle,*mut i64)->i32;
    ReadFile(Handle,*mut u8,u32,*mut u32,usize)->i32;
    WriteFile(Handle,*const u8,u32,*mut u32,usize)->i32;
    SHCreateMemStream(*const u8,u32)->*mut Stream;
    GdiplusStartup(*mut usize,*const Startup,usize)->i32;
    GdiplusShutdown(usize);
    BCryptHash(Handle,*const u8,u32,*const u8,u32,*mut u8,u32)->i32;
    GdipCreateBitmapFromStream(*mut Stream,*mut Handle)->i32;
    GdipGetImageWidth(Handle,*mut u32)->i32;
    GdipGetImageHeight(Handle,*mut u32)->i32;
    GdipBitmapLockBits(Handle,usize,u32,i32,*mut Lock)->i32;
    GdipBitmapUnlockBits(Handle,*mut Lock)->i32;
    GdipDisposeImage(Handle)->i32;
}

pub(super) fn choose(cat: usize, file: &mut Wide<1024>) -> i32 {
    let owner = CONTROLLER.get();
    #[cfg(all(test, not(all(windows, feature = "native"))))]
    if let Some(status) = mock::pick(cat, file) {
        return status;
    }
    let mut picker = Picker {
        bytes: size_of::<Picker>() as u32,
        owner,
        file: file.0.as_mut_ptr(),
        max_file: file.0.len() as u32,
        filter: w!("透過PNG画像 (*.png)\0*.png\0"),
        index: 1,
        title: if cat == 0 {
            w!("1匹目の画像を選ぶ")
        } else {
            w!("2匹目の画像を選ぶ")
        },
        // Explorer, existing file/path, no cwd change, read-only box or history.
        flags: 0x80000 | 0x1000 | 0x800 | 8 | 4 | 0x2000000,
        ..unsafe { core::mem::zeroed() }
    };
    unsafe {
        if GetOpenFileNameW(&mut picker) != 0 {
            OK
        } else if CommDlgExtendedError() != 0 {
            READ_ERROR
        } else {
            MISSING
        }
    }
}

struct Decoder {
    token: usize,
    stream: *mut Stream,
    bitmap: Handle,
}
impl Drop for Decoder {
    fn drop(&mut self) {
        unsafe {
            if self.bitmap != 0 {
                GdipDisposeImage(self.bitmap);
            }
            if !self.stream.is_null() {
                ((*(*self.stream).vtable).release)(self.stream);
            }
            GdiplusShutdown(self.token);
        }
    }
}

// The whole source sheet is still available under the GDI+ lock. Compare
// its straight BGRA pixels before any resampling, independent of PNG encoding.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct SheetId {
    width: u32,
    height: u32,
    sha256: [u8; 32],
}

pub(super) struct Decoded {
    pub count: i32,
    pub pixels: Block,
    pub id: SheetId,
}

impl SheetId {
    fn checked(width: u32, height: u32, bytes: &[u8], expected: Option<Self>) -> Result<Self, i32> {
        // Windows 10+ SHA-256 pseudo-handle. No provider needs to be closed.
        const BCRYPT_SHA256_ALG_HANDLE: Handle = 0x41;
        let mut sha256 = [0; 32];
        let len = u32::try_from(bytes.len()).map_err(|_| READ_ERROR)?;
        let status = unsafe {
            BCryptHash(
                BCRYPT_SHA256_ALG_HANDLE,
                null(),
                0,
                bytes.as_ptr(),
                len,
                sha256.as_mut_ptr(),
                sha256.len() as u32,
            )
        };
        if status != 0 {
            return Err(READ_ERROR);
        }
        let id = SheetId {
            width,
            height,
            sha256,
        };
        if expected.is_some_and(|previous| previous != id) {
            return Err(IMAGE_CHANGED);
        }
        Ok(id)
    }
}

fn decode(heap: Handle, data: &[u8], expected: Option<SheetId>) -> Result<Decoded, i32> {
    if data.len() < 45
        || !data.starts_with(b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR")
        || !data.ends_with(b"\0\0\0\0IEND\xaeB\x60\x82")
    {
        return Err(READ_ERROR);
    }
    let width = u32::from_be_bytes(data[16..20].try_into().unwrap());
    let height = u32::from_be_bytes(data[20..24].try_into().unwrap());
    let count = cat_frame_count(width, height);
    if count <= 0 {
        return Err(count);
    }
    let input = Startup {
        version: 1,
        debug: 0,
        no_thread: 0,
        no_external: 1,
    };
    let mut token = 0;
    // SAFETY: decoder owns the stream and bitmap until after the lock is
    // released. Only accept a contiguous top-down BGRA buffer of known size.
    unsafe {
        if GdiplusStartup(&mut token, &input, 0) != 0 {
            return Err(READ_ERROR);
        }
        let mut d = Decoder {
            token,
            stream: SHCreateMemStream(data.as_ptr(), data.len() as u32),
            bitmap: 0,
        };
        let (mut w, mut h) = (0, 0);
        if d.stream.is_null()
            || GdipCreateBitmapFromStream(d.stream, &mut d.bitmap) != 0
            || d.bitmap == 0
            || GdipGetImageWidth(d.bitmap, &mut w) != 0
            || GdipGetImageHeight(d.bitmap, &mut h) != 0
            || (w, h) != (width, height)
        {
            return Err(READ_ERROR);
        }
        let len = count as usize * FRAME_BYTES;
        let pixels = Block::new(heap, len).ok_or(READ_ERROR)?;
        let mut lock: Lock = core::mem::zeroed();
        if GdipBitmapLockBits(d.bitmap, 0, 1, 0x26200a, &mut lock) != 0 {
            return Err(READ_ERROR);
        }
        let result = if lock.stride == (4 * w) as i32
            && (lock.width, lock.height) == (w, h)
            && !lock.pixels.is_null()
        {
            // The lock owns a contiguous top-down input. The new zeroed
            // block is distinct and both slices end before UnlockBits.
            let src = core::slice::from_raw_parts(lock.pixels.cast(), (w * h) as usize);
            let dest = core::slice::from_raw_parts_mut(pixels.ptr.cast(), len / 4);
            let status = prepare(src, w as usize, h as usize, dest);
            if status <= 0 {
                Err(status)
            } else {
                SheetId::checked(w, h, src.as_flattened(), expected)
            }
        } else {
            Err(READ_ERROR)
        };
        if GdipBitmapUnlockBits(d.bitmap, &mut lock) != 0 {
            return Err(READ_ERROR);
        }
        Ok(Decoded {
            count,
            pixels,
            id: result?,
        })
    }
}

fn read(heap: Handle, file: W) -> Result<(Block, usize), i32> {
    let handle = Reader::open(file).map_err(|e| {
        if e == ERROR_FILE_NOT_FOUND {
            MISSING
        } else {
            READ_ERROR
        }
    })?;
    unsafe {
        let (mut len, mut got) = (0, 0);
        let result = (GetFileSizeEx(handle.0, &mut len) != 0
            && (45..=32 * 1024 * 1024).contains(&len))
        .then(|| Block::new(heap, len as usize))
        .flatten()
        .filter(|b| ReadFile(handle.0, b.ptr, len as u32, &mut got, 0) != 0 && got == len as u32);
        result.map(|b| (b, len as usize)).ok_or(READ_ERROR)
    }
}

pub(super) fn open(file: W) -> Result<Decoded, i32> {
    load(file, null(), null(), None, || true)
}

pub(super) fn load(
    file: W,
    dir: W,
    dest: W,
    expected: Option<SheetId>,
    commit_selector: impl FnOnce() -> bool,
) -> Result<Decoded, i32> {
    let heap = HEAP.get();
    #[cfg(all(test, not(all(windows, feature = "native"))))]
    if let Some(result) = mock::image(heap, file, dir, dest) {
        let (count, pixels) = result?;
        // The mock supplies a packed column of full-size poses.
        let bytes =
            unsafe { core::slice::from_raw_parts(pixels.ptr, count as usize * FRAME_BYTES) };
        let id = SheetId::checked(SIDE as u32, SIDE as u32 * count as u32, bytes, expected)?;
        if !dest.is_null() && !commit_selector() {
            return Err(SAVE_ERROR);
        }
        return Ok(Decoded { count, pixels, id });
    }
    let (raw, len) = read(heap, file)?;
    let decoded = decode(
        heap,
        unsafe { core::slice::from_raw_parts(raw.ptr, len) },
        expected,
    )?;
    let write = |temp| unsafe {
        let handle = CreateFileW(temp, 0x40000000, 0, 0, 3, 0, 0);
        if handle == usize::MAX {
            return false;
        }
        let mut written = 0;
        let ok =
            WriteFile(handle, raw.ptr, len as u32, &mut written, 0) != 0 && written == len as u32;
        CloseHandle(handle) != 0 && ok
    };
    if !dest.is_null() && !stage_image(dir, dest, write, commit_selector) {
        return Err(SAVE_ERROR);
    }
    Ok(decoded)
}
