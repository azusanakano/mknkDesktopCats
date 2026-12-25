//! Windows x64 ABI. Use the system import slots or Rust test doubles.
use super::{Block, Rect};
pub type Handle = usize;
pub type W = *const u16;
pub type Proc = extern "win64" fn(Handle, u32, usize, isize) -> isize;
pub const USER_DATA: i32 = -21;
pub const COMMAND: u32 = 0x111;
pub const INIT: u32 = 0x110;
pub const CLOSE: u32 = 0x10;
pub const TRAY: u32 = 0x8001;
pub const RIGHT_UP: u32 = 0x205;
pub const LEFT_UP: u32 = 0x202;
pub const DOUBLE: u32 = 0x203;
pub const LOST_CAPTURE: u32 = 0x215;
pub const CANCEL: u32 = 0x1f;
pub const ICON: W = 1 as W;

#[derive(Default, Clone, Copy)]
#[repr(C)]
pub struct Point {
    pub x: i32,
    pub y: i32,
}
#[repr(C)]
pub struct Monitor {
    pub bytes: u32,
    pub screen: Rect,
    pub work: Rect,
    pub flags: u32,
}
#[repr(C)]
pub struct BitmapInfo {
    bytes: u32,
    width: i32,
    height: i32,
    planes: u16,
    bits: u16,
    rest: [u32; 7],
}
impl BitmapInfo {
    pub fn square(size: i32) -> Self {
        Self {
            bytes: 40,
            width: size,
            height: -size,
            planes: 1,
            bits: 32,
            rest: [0; 7],
        }
    }
}
#[repr(C)]
pub struct DrawItem {
    pub kind: u32,
    pub id: u32,
    pub item: u32,
    pub action: u32,
    pub state: u32,
    pub control: Handle,
    pub dc: Handle,
    pub rect: Rect,
    pub data: usize,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Tray {
    pub bytes: u32,
    pub owner: Handle,
    pub id: u32,
    pub flags: u32,
    pub message: u32,
    pub icon: Handle,
    pub tip: [u16; 128],
    pub rest: [u8; 680],
}
#[repr(C)]
pub struct MessageBox {
    pub bytes: u32,
    pub owner: Handle,
    pub instance: Handle,
    pub text: W,
    pub caption: W,
    pub style: u32,
    pub icon: W,
    pub rest: [usize; 3],
}
#[repr(C)]
pub struct WindowClass {
    pub bytes: u32,
    pub style: u32,
    pub proc: Proc,
    pub extra: [i32; 2],
    pub instance: Handle,
    pub icon: Handle,
    pub cursor: Handle,
    pub background: Handle,
    pub menu: W,
    pub name: W,
    pub small: Handle,
}
#[repr(C)]
pub struct Message(pub [usize; 6]);
const _: () = {
    assert!(size_of::<BitmapInfo>() == 44 && size_of::<Monitor>() == 40);
    assert!(size_of::<MessageBox>() == 80 && size_of::<Tray>() == 976);
    assert!(size_of::<WindowClass>() == 80 && size_of::<Message>() == 48);
    assert!(size_of::<DrawItem>() == 64);
};

macro_rules! imports{
    ($($(#[$meta:meta])* $name:ident($($arg:ty),*) $(->$ret:ty)?;)*)=>{
        #[cfg(all(test,not(all(windows,feature="native"))))]
        pub(super) use crate::desktop::mock::{$($name,)*};
        #[cfg(any(not(test), all(windows,feature="native")))]
        unsafe extern "win64"{
            $(
                $(#[$meta])*
                #[link_name=concat!("__imp_",stringify!($name))]
                pub(super) static $name:unsafe extern "win64" fn($($arg),*) $(->$ret)?;
            )*
        }
    }
}
pub(super) use imports;

imports! {
    GetTickCount64()->u64;
    GetSystemTimes(*mut u64,*mut u64,*mut u64)->i32;
    GetLastError()->u32;
    Sleep(u32);
    CloseHandle(Handle)->i32;
    CreateFileW(W,u32,u32,usize,u32,u32,usize)->Handle;
    GetFileSizeEx(Handle,*mut i64)->i32;
    ReadFile(Handle,*mut u8,u32,*mut u32,usize)->i32;
    WriteFile(Handle,*const u8,u32,*mut u32,usize)->i32;
    HeapAlloc(Handle,u32,usize)->*mut u8;
    HeapFree(Handle,u32,*mut u8)->i32;
    BCryptHash(Handle,*const u8,u32,*const u8,u32,*mut u8,u32)->i32;
    GetEnvironmentVariableW(W,*mut u16,u32)->u32;
    CreateDirectoryW(W,usize)->i32;
    GetModuleFileNameW(Handle,*mut u16,u32)->u32;
    CompareStringOrdinal(W,i32,W,i32,i32)->i32;
    GetPrivateProfileIntW(W,W,i32,W)->u32;
    GetPrivateProfileStringW(W,W,W,*mut u16,u32,W)->u32;
    GetPrivateProfileStructW(W,W,*mut u8,u32,W)->i32;
    WritePrivateProfileStructW(W,W,*const u8,u32,W)->i32;
    WritePrivateProfileStringW(W,W,W,W)->i32;
    GetFileAttributesW(W)->u32;
    GetTempFileNameW(W,W,u32,*mut u16)->u32;
    CopyFileW(W,W,i32)->i32;
    MoveFileExW(W,W,u32)->i32;
    DeleteFileW(W)->i32;
    DefWindowProcW(Handle,u32,usize,isize)->isize;
    ShowWindow(Handle,i32)->i32;
    DestroyWindow(Handle)->i32;
    PostQuitMessage(i32);
    SetTimer(Handle,usize,u32,usize)->usize;
    KillTimer(Handle,usize)->i32;
    UpdateLayeredWindow(Handle,Handle,*const Point,*const Point,Handle,*const Point,u32,*const [u8;4],u32)->i32;
    GetDC(Handle)->Handle;
    ReleaseDC(Handle,Handle)->i32;
    SetWindowPos(Handle,Handle,i32,i32,i32,i32,u32)->i32;
    GetSystemMetrics(i32)->i32;
    GetCursorPos(*mut Point)->i32;
    ClientToScreen(Handle,*mut Point)->i32;
    SetCapture(Handle)->Handle;
    GetCapture()->Handle;
    ReleaseCapture()->i32;
    LoadIconW(Handle,W)->Handle;
    CreatePopupMenu()->Handle;
    AppendMenuW(Handle,u32,usize,W)->i32;
    TrackPopupMenu(Handle,u32,i32,i32,i32,Handle,*const Rect)->i32;
    DestroyMenu(Handle)->i32;
    GetWindowRect(Handle,*mut Rect)->i32;
    MonitorFromWindow(Handle,u32)->Handle;
    MonitorFromRect(*const Rect,u32)->Handle;
    GetMonitorInfoW(Handle,*mut Monitor)->i32;
    GetForegroundWindow()->Handle;
    GetShellWindow()->Handle;
    GetDesktopWindow()->Handle;
    IsWindowVisible(Handle)->i32;
    MessageBoxIndirectW(*const MessageBox)->i32;
    GetWindowLongPtrW(Handle,i32)->isize;
    SetWindowLongPtrW(Handle,i32,isize)->isize;
    SetForegroundWindow(Handle)->i32;
    PostMessageW(Handle,u32,usize,isize)->i32;
    DialogBoxParamW(Handle,W,Handle,Proc,isize)->isize;
    EndDialog(Handle,isize)->i32;
    GetDlgItem(Handle,i32)->Handle;
    SetDlgItemTextW(Handle,i32,W)->i32;
    GetDlgItemTextW(Handle,i32,*mut u16,i32)->u32;
    SendDlgItemMessageW(Handle,i32,u32,usize,isize)->isize;
    SetWindowTextW(Handle,W)->i32;
    CreateCompatibleDC(Handle)->Handle;
    DeleteDC(Handle)->i32;
    CreateDIBSection(Handle,*const BitmapInfo,u32,*mut *mut u8,Handle,u32)->Handle;
    SelectObject(Handle,Handle)->Handle;
    DeleteObject(Handle)->i32;
    Shell_NotifyIconW(u32,*mut Tray)->i32;
    RegCreateKeyExW(Handle,W,u32,*mut u16,u32,u32,usize,*mut Handle,*mut u32)->i32;
    RegOpenKeyExW(Handle,W,u32,u32,*mut Handle)->i32;
    RegQueryValueExW(Handle,W,*mut u32,*mut u32,*mut u8,*mut u32)->i32;
    RegCloseKey(Handle)->i32;
    RegDeleteValueW(Handle,W)->i32;
    RegSetValueExW(Handle,W,u32,u32,*const u8,u32)->i32;
}

// SetWindowLongPtrW returns the previous value, normally zero even on success.
// The two modal dialogs reserve zero for missing state.
pub(super) fn bind_dialog(hwnd: Handle, data: isize) -> bool {
    unsafe {
        SetWindowLongPtrW(hwnd, USER_DATA, data);
        GetWindowLongPtrW(hwnd, USER_DATA) == data
    }
}

pub(super) fn sha256(bytes: &[u8]) -> Option<[u8; 32]> {
    // Windows 10+ SHA-256 pseudo-handle. No provider needs to be closed.
    let mut hash = [0; 32];
    let len = u32::try_from(bytes.len()).ok()?;
    let status = unsafe {
        BCryptHash(
            0x41,
            core::ptr::null(),
            0,
            bytes.as_ptr(),
            len,
            hash.as_mut_ptr(),
            32,
        )
    };
    (status == 0).then_some(hash)
}

pub(super) const ERROR_INVALID_DATA: u32 = 13;
pub(super) const ERROR_FILE_NOT_FOUND: u32 = 2;

// The byte count is checked once against the read result. Only the
// initialized prefix of the allocation is exposed, including empty INIs.
pub(super) struct FileBytes {
    storage: Block,
    len: usize,
}
impl FileBytes {
    pub fn as_slice(&self) -> &[u8] {
        unsafe { core::slice::from_raw_parts(self.storage.ptr, self.len) }
    }
}

// Share reads only. A successful open prevents replacement and writes
// while the caller inspects this file, including on early return paths.
pub(super) struct Reader(pub Handle);
impl Reader {
    pub fn open(path: W) -> Result<Self, u32> {
        unsafe {
            let handle = CreateFileW(path, 0x80000000, 1, 0, 3, 0, 0);
            if handle == usize::MAX {
                Err(GetLastError())
            } else {
                Ok(Self(handle))
            }
        }
    }

    pub fn read_all(
        &self,
        heap: Handle,
        sizes: core::ops::RangeInclusive<u32>,
    ) -> Result<FileBytes, u32> {
        let mut len = 0;
        if unsafe { GetFileSizeEx(self.0, &mut len) } == 0 {
            return Err(unsafe { GetLastError() });
        }
        let len = u32::try_from(len).map_err(|_| ERROR_INVALID_DATA)?;
        if !sizes.contains(&len) {
            return Err(ERROR_INVALID_DATA);
        }
        let storage = Block::new(heap, len.max(1) as usize).ok_or(ERROR_INVALID_DATA)?;
        let mut got = 0;
        if unsafe { ReadFile(self.0, storage.ptr, len, &mut got, 0) } == 0 || got != len {
            return Err(ERROR_INVALID_DATA);
        }
        Ok(FileBytes {
            storage,
            len: len as usize,
        })
    }
}
impl Drop for Reader {
    fn drop(&mut self) {
        unsafe {
            CloseHandle(self.0);
        }
    }
}
