//! Windows UI, always on the startup thread. Win32 can call back synchronously
//! (ReleaseCapture, DialogBox, ShowWindow). Read small values by copy and
//! publish the change before calling out. Never borrow the app across a call.
use crate::{
    behavior::{JUMP, PAW},
    gait, gesture,
    motion::{self, Bounds as Rect, Meeting, Motion},
    sprites::{COUNT, FRAME_BYTES, SIDE, Sprites},
    text::{Label, Name, Wide, number, wide},
};
use core::{
    cell::Cell,
    ptr::{null, null_mut},
};
mod win;
use win::*;
macro_rules! w {
    ($s:expr) => {
        wide!($s).as_ptr()
    };
}

#[repr(transparent)]
struct Local<T>(Cell<T>);
// SAFETY: Private to this module, only the UI thread and its synchronous
// callbacks access these statics. Test programs are single-threaded too.
unsafe impl<T> Sync for Local<T> {}
impl<T> Local<T> {
    const fn new(t: T) -> Self {
        Self(Cell::new(t))
    }
    fn set(&self, t: T) {
        self.0.set(t)
    }
    fn ptr(&self) -> *mut T {
        self.0.as_ptr()
    }
}
impl<T: Copy> Local<T> {
    fn get(&self) -> T {
        self.0.get()
    }
    // Only for pure state transitions. The closure must not call Windows.
    fn edit(&self, f: impl FnOnce(&mut T)) {
        let mut t = self.get();
        f(&mut t);
        self.set(t);
    }
}

macro_rules! local {
    ($name:ident:$ty:ty=$value:expr) => {
        pub(in crate::desktop) static $name: Local<$ty> = Local::new($value);
    };
}
local!(HEAP:Handle=0);
local!(CONTROLLER:Handle=0);
local!(INSTANCE:Handle=0);
local!(SMALL_ICON:Handle=0);
local!(READY:i32=0);
local!(HIDDEN:i32=0);
local!(LAST:u64=0);
local!(TIMER:u32=0);
local!(MEETING:Meeting=unsafe{core::mem::zeroed()});
static TASKBAR: Local<u32> = Local::new(0);
static POLL: Local<u32> = Local::new(0);
static MODAL: Local<bool> = Local::new(false);

#[derive(Clone, Copy, Default)]
#[repr(u8)]
enum Placement {
    #[default]
    Confirmed,
    Recheck,
    // Keep saving the last confirmed point until the drop can be validated.
    Dropped(Point),
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Pet {
    id: i32,
    hwnd: Handle,
    surface: render::Surface,
    motion: Motion,
    cache: *mut u8,
    rendered: i32,
    frame: i32,
    pose: i32,
    direction: i32,
    hearts: i32,
    position: Point,
    presented_side: i32,
    visible: i32,
    dragging: i32,
    moved: i32,
    cursor: Point,
    drag_start: Point,
    drag_base: i32,
    placement: Placement,
}
type Window = Local<Pet>;
// Zero is the empty state for all handles, buffers and clocks.
static PETS: [Window; 2] = [const { Window::new(unsafe { core::mem::zeroed() }) }; 2];
const SIZES: [i32; 3] = [176, 224, 288];
fn size() -> i32 {
    SIZES[SETTINGS.get().size as usize]
}

const OK: i32 = 1;
const MISSING: i32 = 0;
const READ_ERROR: i32 = -1;
const SAVE_ERROR: i32 = -3;
use crate::catalog::SLOTS;
const PRODUCT: W = w!("mknkDesktopCats");

fn message(owner: Handle, text: W, title: W, style: u32) -> i32 {
    let params = MessageBox {
        bytes: size_of::<MessageBox>() as u32,
        owner,
        instance: INSTANCE.get(),
        text,
        caption: title,
        style: 0x80 | style,
        icon: ICON,
        rest: [0; 3],
    };
    unsafe { MessageBoxIndirectW(&params) }
}
fn tell(text: W, title: W) {
    message(CONTROLLER.get(), text, title, 0);
}

// Buffers are Windows heap blocks. The caller taking a raw block owns its
// release. Temporary reads and previews retain a guard until the last use.
struct Block {
    heap: Handle,
    ptr: *mut u8,
}
impl Block {
    fn new(heap: Handle, bytes: usize) -> Option<Self> {
        let ptr = unsafe { HeapAlloc(heap, 8, bytes) };
        (!ptr.is_null()).then_some(Self { heap, ptr })
    }
    fn take(self) -> *mut u8 {
        let ptr = self.ptr;
        core::mem::forget(self);
        ptr
    }
}
impl Drop for Block {
    fn drop(&mut self) {
        if !self.ptr.is_null() {
            unsafe {
                HeapFree(self.heap, 0, self.ptr);
            }
        }
    }
}
fn free(ptr: *mut u8) {
    drop(Block {
        heap: HEAP.get(),
        ptr,
    })
}

mod autostart;
mod cpu;
mod profile;
mod update;
use profile::*;
mod library;
mod png;
use library::*;
mod render;
use render::*;
mod gallery;
mod menu;
use menu::*;
mod windows;
use windows::*;
#[cfg(all(test, not(all(windows, feature = "native"))))]
#[path = "../../../tests/desktop.rs"]
mod mock;
#[cfg(all(test, windows, feature = "native"))]
#[path = "../../../tests/native.rs"]
mod native;
#[cfg(windows_app)]
mod startup;
