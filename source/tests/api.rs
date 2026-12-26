//! Deterministic Win64 test doubles. No profile, registry, or shell access.
#![allow(non_snake_case)]
use super::png::{Lock, Picker, Startup, Stream};
use super::*;
use std::{cell::RefCell, collections::BTreeMap};
type Ini = BTreeMap<String, Vec<u8>>;
#[derive(Default)]
pub(super) struct Sim {
    pub(super) time: u64,
    pub(super) cpu_times: Option<[u64; 3]>,
    pub(super) cpu_reads: usize,
    pub(super) work: Rect,
    pub(super) missing_metric: Option<i32>,
    pub(super) monitor_screen: Option<Rect>,
    pub(super) foreground: Handle,
    pub(super) foreground_rect: Rect,
    pub(super) cursor: Point,
    pub(super) captured: Handle,
    pub(super) releases: usize,
    pub(super) presented: [Rect; 2],
    pub(super) uploads: usize,
    pub(super) moves: usize,
    pub(super) positions: usize,
    pub(super) timers: Vec<u32>,
    pub(super) allocations: BTreeMap<usize, Box<[u8]>>,
    pub(super) screens: usize,
    pub(super) dcs: usize,
    pub(super) bitmaps: usize,
    pub(super) last_alloc: usize,
    pub(super) failure: Option<(&'static str, usize)>,
    pub(super) appdata: String,
    pub(super) dirs: usize,
    pub(super) settings: Ini,
    pub(super) stage: Option<Ini>,
    reading_ini: bool,
    reading_stage: bool,
    pub(super) move_errors: Vec<u32>,
    last_error: u32,
    pub(super) writes: usize,
    pub(super) tray_present: bool,
    pub(super) tray_tip: String,
    pub(super) notified: Vec<(u32, usize, String)>,
    pub(super) titles: [String; 2],
    pub(super) items: Vec<(usize, u32, String)>,
    pub(super) startup_path: Option<String>,
    pub(super) startup_checked: Option<bool>,
    pub(super) change_startup_in_menu: Option<Option<String>>,
    pub(super) menu_choice: Option<i32>,
    pub(super) posted: Option<usize>,
    pub(super) dialogs: Vec<usize>,
    pub(super) messages: Vec<(usize, String, String, usize)>,
    pub(super) image_count: i32,
    pub(super) change_during_gallery: Option<usize>,
    pub(super) changed_frame: Option<usize>,
    pub(super) data: isize,
    pub(super) selection: usize,
    pub(super) input: Option<&'static str>,
    pub(super) edit: String,
    pub(super) can_retry_save: bool,
    pub(super) radio: [u32; 2],
    pub(super) switch_to: Option<[u32; 2]>,
    pub(super) invalidated_null: bool,
    pub(super) enabled: [bool; 12],
    pub(super) dialog_result: Option<isize>,
}
impl Sim {
    fn fail(&mut self, kind: &str) -> bool {
        let Some((name, n)) = self.failure else {
            return false;
        };
        if name != kind {
            return false;
        }
        self.failure = (n > 1).then_some((name, n - 1));
        n == 1
    }
    fn allocate(&mut self, len: usize) -> *mut u8 {
        let mut bytes = vec![0u8; len].into_boxed_slice();
        let ptr = bytes.as_mut_ptr();
        self.allocations.insert(ptr as usize, bytes);
        ptr
    }
}
thread_local! {static SIM:RefCell<Sim>=RefCell::new(Sim::default());}
pub(super) fn sim<T>(f: impl FnOnce(&mut Sim) -> T) -> T {
    SIM.with_borrow_mut(f)
}
pub(super) fn fail(kind: &'static str, index: usize) {
    sim(|s| s.failure = Some((kind, index)))
}
pub(super) fn string(ptr: W) -> String {
    if ptr.is_null() {
        return String::new();
    }
    // The API double receives a live NUL-terminated string for the duration of the call.
    unsafe {
        let mut n = 0;
        while *ptr.add(n) != 0 {
            n += 1
        }
        String::from_utf16(std::slice::from_raw_parts(ptr, n)).unwrap()
    }
}
fn fill(ptr: *mut u16, cap: usize, text: &str) -> u32 {
    let buf: Vec<_> = text.encode_utf16().chain([0]).collect();
    if buf.len() > cap {
        return buf.len() as u32;
    }
    unsafe { std::ptr::copy_nonoverlapping(buf.as_ptr(), ptr, buf.len()) };
    (buf.len() - 1) as u32
}
const TMP: &str = r"C:\Test\mknkDesktopCats\cat.tmp";
pub(in crate::desktop) fn pick(_: usize, file: &mut Wide<1024>) -> Option<i32> {
    if sim(|s| s.fail("exit-picker")) {
        READY.set(0);
    }
    *file = Wide::from(wide!("cat.png"));
    Some(i32::from(sim(|s| s.image_count) != 0))
}
pub(in crate::desktop) fn image(
    heap: Handle,
    _: W,
    _: W,
    _: W,
) -> Option<Result<(i32, Block), i32>> {
    let n = sim(|s| s.image_count);
    if n <= 0 {
        return Some(Err(n));
    }
    let block = Block::new(heap, n as usize * FRAME_BYTES).unwrap();
    for i in 0..n as usize {
        unsafe { std::ptr::write_bytes(block.ptr.add(i * FRAME_BYTES), 100 + i as u8, FRAME_BYTES) }
    }
    if let Some(frame) = sim(|s| s.changed_frame) {
        // Change just one color channel of the last pixel of this pose.
        assert!(frame < n as usize);
        unsafe {
            *block.ptr.add((frame + 1) * FRAME_BYTES - 4) -= 1;
        }
    }
    Some(Ok((n, block)))
}
pub(in crate::desktop) unsafe fn BCryptHash(
    algorithm: Handle,
    secret: *const u8,
    secret_len: u32,
    data: *const u8,
    len: u32,
    out: *mut u8,
    out_len: u32,
) -> i32 {
    assert_eq!(algorithm, 0x41);
    assert!(secret.is_null() && secret_len == 0);
    assert_eq!(out_len, 32);
    if sim(|s| s.fail("hash")) {
        return -1;
    }
    let bytes = unsafe { std::slice::from_raw_parts(data, len as usize) };
    let digest = Sha256::digest(bytes);
    unsafe { std::ptr::copy_nonoverlapping(digest.as_ptr(), out, 32) };
    0
}
pub(in crate::desktop) unsafe fn GetTickCount64() -> u64 {
    sim(|s| s.time)
}
pub(in crate::desktop) unsafe fn GetSystemTimes(
    idle: *mut u64,
    kernel: *mut u64,
    user: *mut u64,
) -> i32 {
    let Some(times) = sim(|s| {
        s.cpu_reads += 1;
        s.cpu_times
    }) else {
        return 0;
    };
    // The caller supplies three writable FILETIME outputs.
    unsafe { [*idle, *kernel, *user] = times };
    1
}
pub(in crate::desktop) unsafe fn Sleep(_: u32) {}
pub(in crate::desktop) unsafe fn GetLastError() -> u32 {
    sim(|s| s.last_error)
}
pub(in crate::desktop) unsafe fn HeapAlloc(_: Handle, _: u32, len: usize) -> *mut u8 {
    sim(|s| {
        s.last_alloc = len;
        if s.fail("heap") {
            null_mut()
        } else {
            s.allocate(len)
        }
    })
}
pub(in crate::desktop) unsafe fn HeapFree(_: Handle, _: u32, p: *mut u8) -> i32 {
    sim(|s| assert!(s.allocations.remove(&(p as usize)).is_some()));
    1
}
pub(in crate::desktop) unsafe fn GetEnvironmentVariableW(key: W, out: *mut u16, cap: u32) -> u32 {
    assert_eq!(string(key), "APPDATA");
    sim(|s| fill(out, cap as usize, &s.appdata))
}
pub(in crate::desktop) unsafe fn CreateDirectoryW(path: W, security: usize) -> i32 {
    assert_eq!(string(path), string(DIRECTORY.get().as_ptr()));
    assert_eq!(security, 0);
    sim(|s| s.dirs += 1);
    1
}
pub(in crate::desktop) unsafe fn GetPrivateProfileIntW(_: W, key: W, fallback: i32, _: W) -> u32 {
    sim(|s| {
        s.settings.get(&string(key)).map_or(fallback, |v| {
            std::str::from_utf8(v).unwrap().parse().unwrap()
        })
    }) as u32
}
pub(in crate::desktop) unsafe fn GetPrivateProfileStringW(
    _: W,
    _: W,
    fallback: W,
    out: *mut u16,
    len: u32,
    _: W,
) -> u32 {
    fill(out, len as usize, &string(fallback))
}
pub(in crate::desktop) unsafe fn GetPrivateProfileStructW(
    _: W,
    key: W,
    out: *mut u8,
    len: u32,
    file: W,
) -> i32 {
    sim(|s| {
        let ini = if string(file) == TMP {
            s.stage.as_ref().unwrap()
        } else {
            assert_eq!(string(file), string(PROFILE.get().as_ptr()));
            &s.settings
        };
        let Some(src) = ini.get(&string(key)) else {
            return 0;
        };
        assert_eq!(src.len(), len as usize);
        unsafe { std::ptr::copy_nonoverlapping(src.as_ptr(), out, src.len()) };
        1
    })
}
pub(in crate::desktop) unsafe fn WritePrivateProfileStructW(
    _: W,
    key: W,
    val: *const u8,
    len: u32,
    file: W,
) -> i32 {
    assert_eq!(string(file), TMP);
    sim(|s| {
        assert!(!s.reading_ini);
        if s.fail("record") {
            return 0;
        }
        let data = unsafe { std::slice::from_raw_parts(val, len as usize) };
        s.stage.as_mut().unwrap().insert(string(key), data.to_vec());
        1
    })
}
pub(in crate::desktop) unsafe fn WritePrivateProfileStringW(
    _: W,
    key: W,
    value: W,
    file: W,
) -> i32 {
    assert_eq!(string(file), TMP);
    sim(|s| {
        assert!(!s.reading_ini);
        s.writes += 1;
        if s.fail("key") {
            return 0;
        }
        let ini = s.stage.as_mut().unwrap();
        if value.is_null() {
            ini.remove(&string(key));
        } else {
            ini.insert(string(key), string(value).into_bytes());
        }
        1
    })
}
const INI_HANDLE: Handle = 87;
pub(in crate::desktop) unsafe fn CreateFileW(
    file: W,
    access: u32,
    share: u32,
    security: usize,
    disposition: u32,
    flags: u32,
    template: usize,
) -> Handle {
    assert_eq!(
        (access, share, security, disposition, flags, template),
        (0x80000000, 1, 0, 3, 0, 0)
    );
    sim(|s| {
        assert!(!s.reading_ini);
        s.reading_stage = string(file) == TMP;
        if s.reading_stage {
            assert!(s.stage.is_some());
            if s.fail("lock-stage") {
                s.last_error = 33;
                return usize::MAX;
            }
        } else {
            assert_eq!(string(file), string(PROFILE.get().as_ptr()));
            if s.settings.is_empty() {
                s.last_error = ERROR_FILE_NOT_FOUND;
                return usize::MAX;
            }
        }
        s.reading_ini = true;
        INI_HANDLE
    })
}
fn ini_bytes(handle: Handle) -> Vec<u8> {
    assert_eq!(handle, INI_HANDLE);
    sim(|s| {
        assert!(s.reading_ini);
        let ini = if s.reading_stage {
            s.stage.as_ref().unwrap()
        } else {
            &s.settings
        };
        format!("{ini:?}").into_bytes()
    })
}
pub(in crate::desktop) unsafe fn GetFileSizeEx(handle: Handle, out: *mut i64) -> i32 {
    unsafe { *out = ini_bytes(handle).len() as i64 };
    1
}
pub(in crate::desktop) unsafe fn ReadFile(
    handle: Handle,
    out: *mut u8,
    len: u32,
    count: *mut u32,
    _: usize,
) -> i32 {
    let bytes = ini_bytes(handle);
    assert_eq!(len as usize, bytes.len());
    unsafe {
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), out, bytes.len());
        *count = len;
    }
    1
}
pub(in crate::desktop) unsafe fn CloseHandle(handle: Handle) -> i32 {
    assert_eq!(handle, INI_HANDLE);
    sim(|s| assert!(std::mem::take(&mut s.reading_ini)));
    1
}
pub(in crate::desktop) unsafe fn GetFileAttributesW(path: W) -> u32 {
    assert_eq!(string(path), string(PROFILE.get().as_ptr()));
    sim(|s| {
        if s.settings.is_empty() {
            s.last_error = 2;
            u32::MAX
        } else {
            0
        }
    })
}
pub(in crate::desktop) unsafe fn GetTempFileNameW(dir: W, _: W, id: u32, out: *mut u16) -> u32 {
    assert_eq!(string(dir), string(DIRECTORY.get().as_ptr()));
    assert_eq!(id, 0);
    sim(|s| {
        assert!(s.stage.is_none());
        if s.fail("temp") {
            return 0;
        }
        s.stage = Some(Ini::new());
        fill(out, 260, TMP);
        1
    })
}
pub(in crate::desktop) unsafe fn CopyFileW(src: W, dst: W, exclusive: i32) -> i32 {
    assert_eq!(string(src), string(PROFILE.get().as_ptr()));
    assert_eq!(string(dst), TMP);
    assert_eq!(exclusive, 0);
    sim(|s| {
        if s.fail("copy") {
            return 0;
        }
        if s.fail("slot-created") {
            let slot = s.settings["5"].clone();
            s.settings.insert("9".into(), slot);
        }
        s.stage = Some(s.settings.clone());
        1
    })
}
pub(in crate::desktop) unsafe fn MoveFileExW(src: W, dst: W, flags: u32) -> i32 {
    assert_eq!(string(src), TMP);
    assert_eq!(string(dst), string(PROFILE.get().as_ptr()));
    sim(|s| {
        assert_eq!(flags, 8 | u32::from(!s.settings.is_empty()));
        if s.fail("profile-restored") {
            s.settings.insert("restored".into(), b"keep".to_vec());
            s.last_error = 32;
            return 0;
        }
        if let Some(error) = s.move_errors.pop() {
            s.last_error = error;
            return 0;
        }
        if s.fail("move") {
            s.last_error = 2;
            return 0;
        }
        s.settings = s.stage.take().unwrap();
        1
    })
}
pub(in crate::desktop) unsafe fn DeleteFileW(file: W) -> i32 {
    if string(file) == TMP {
        sim(|s| assert!(s.stage.take().is_some()))
    }
    1
}
pub(in crate::desktop) unsafe fn DefWindowProcW(_: Handle, _: u32, _: usize, _: isize) -> isize {
    0
}
pub(in crate::desktop) unsafe fn ShowWindow(_: Handle, _: i32) -> i32 {
    1
}
pub(in crate::desktop) unsafe fn SetTimer(_: Handle, id: usize, ms: u32, _: usize) -> usize {
    sim(|s| s.timers.push(ms));
    id
}
pub(in crate::desktop) unsafe fn KillTimer(_: Handle, _: usize) -> i32 {
    1
}
pub(in crate::desktop) unsafe fn UpdateLayeredWindow(
    hwnd: Handle,
    target: Handle,
    dst: *const Point,
    sz: *const Point,
    dc: Handle,
    src: *const Point,
    _: u32,
    blend: *const [u8; 4],
    flags: u32,
) -> i32 {
    assert!(!dst.is_null());
    if sim(|s| s.fail("upload")) {
        return 0;
    }
    sim(|s| {
        let Point { x, y } = unsafe { *dst };
        let last = s.presented[hwnd - 1];
        let side = if dc == 0 {
            assert!(target == 0 && sz.is_null() && src.is_null() && blend.is_null() && flags == 0);
            s.moves += 1;
            last.right - last.left
        } else {
            assert!(!sz.is_null() && !src.is_null() && !blend.is_null() && flags == 2);
            s.uploads += 1;
            unsafe { (*sz).x }
        };
        s.presented[hwnd - 1] = Rect {
            left: x,
            top: y,
            right: x + side,
            bottom: y + side,
        };
    });
    1
}
pub(in crate::desktop) unsafe fn GetDC(_: Handle) -> Handle {
    sim(|s| {
        if s.fail("screen") {
            0
        } else {
            s.screens += 1;
            1
        }
    })
}
pub(in crate::desktop) unsafe fn ReleaseDC(_: Handle, dc: Handle) -> i32 {
    assert_eq!(dc, 1);
    sim(|s| s.screens -= 1);
    1
}
pub(in crate::desktop) unsafe fn SetWindowPos(
    _: Handle,
    _: Handle,
    _: i32,
    _: i32,
    _: i32,
    _: i32,
    _: u32,
) -> i32 {
    sim(|s| s.positions += 1);
    1
}
pub(in crate::desktop) unsafe fn GetSystemMetrics(metric: i32) -> i32 {
    if sim(|s| s.missing_metric) == Some(metric) {
        return 0;
    }
    let screen = sim(|s| s.work);
    match metric {
        76 => screen.left,
        77 => screen.top,
        78 => screen.right - screen.left,
        79 => screen.bottom - screen.top,
        _ => 0,
    }
}
pub(in crate::desktop) unsafe fn GetCursorPos(p: *mut Point) -> i32 {
    unsafe { *p = sim(|s| s.cursor) };
    1
}
pub(in crate::desktop) unsafe fn ClientToScreen(hwnd: Handle, p: *mut Point) -> i32 {
    if sim(|s| s.fail("position")) {
        return 0;
    }
    let m = PETS[hwnd - 1].get().motion;
    unsafe {
        (*p).x += m.x;
        (*p).y += m.y
    }
    1
}
pub(in crate::desktop) unsafe fn SetCapture(w: Handle) -> Handle {
    sim(|s| {
        if s.fail("capture") {
            0
        } else {
            std::mem::replace(&mut s.captured, w)
        }
    })
}
pub(in crate::desktop) unsafe fn GetCapture() -> Handle {
    sim(|s| s.captured)
}
pub(in crate::desktop) unsafe fn ReleaseCapture() -> i32 {
    let w = sim(|s| {
        s.releases += 1;
        std::mem::take(&mut s.captured)
    });
    if w != 0 {
        pet_proc(w, LOST_CAPTURE, 0, 0);
    }
    1
}
pub(in crate::desktop) unsafe fn LoadIconW(_: Handle, icon: W) -> Handle {
    assert_eq!(icon, ICON);
    91
}
pub(in crate::desktop) unsafe fn CreatePopupMenu() -> Handle {
    sim(|s| s.items.clear());
    1
}
pub(in crate::desktop) unsafe fn AppendMenuW(_: Handle, flags: u32, id: usize, label: W) -> i32 {
    if id == 1011 {
        sim(|s| s.startup_checked = Some(flags & 8 != 0));
    } else if string(label) == "Windowsと同時に起動（確認できません）" {
        assert_ne!(flags & 1, 0);
        sim(|s| s.startup_checked = Some(false));
    }
    sim(|s| s.items.push((id, flags, string(label))));
    1
}
pub(in crate::desktop) unsafe fn DestroyMenu(_: Handle) -> i32 {
    1
}
pub(in crate::desktop) unsafe fn MonitorFromWindow(_: Handle, _: u32) -> Handle {
    1
}
pub(in crate::desktop) unsafe fn MonitorFromRect(_: *const Rect, _: u32) -> Handle {
    1
}
pub(in crate::desktop) unsafe fn GetMonitorInfoW(_: Handle, p: *mut Monitor) -> i32 {
    if sim(|s| s.fail("monitor")) {
        return 0;
    }
    unsafe {
        (*p).work = sim(|s| s.work);
        (*p).screen = sim(|s| s.monitor_screen.unwrap_or(s.work))
    }
    1
}
pub(in crate::desktop) unsafe fn GetWindowRect(hwnd: Handle, out: *mut Rect) -> i32 {
    if sim(|s| s.fail("rect")) {
        return 0;
    }
    unsafe {
        *out = sim(|s| {
            if hwnd == APP_WINDOW {
                s.foreground_rect
            } else {
                s.presented[hwnd - 1]
            }
        });
    }
    1
}
pub(super) const APP_WINDOW: Handle = 50;
pub(in crate::desktop) unsafe fn GetForegroundWindow() -> Handle {
    sim(|s| s.foreground)
}
pub(in crate::desktop) unsafe fn GetShellWindow() -> Handle {
    51
}
pub(in crate::desktop) unsafe fn GetDesktopWindow() -> Handle {
    52
}
pub(in crate::desktop) unsafe fn IsWindowVisible(hwnd: Handle) -> i32 {
    i32::from(hwnd == APP_WINDOW)
}
pub(in crate::desktop) unsafe fn MessageBoxIndirectW(p: *const MessageBox) -> i32 {
    let p = unsafe { &*p };
    sim(|s| {
        s.messages
            .push((p.owner, string(p.text), string(p.caption), p.icon as usize))
    });
    if sim(|s| s.fail("exit-confirm")) {
        READY.set(0);
        return 6;
    }
    if sim(|s| s.fail("startup-changed")) {
        sim(|s| s.startup_path = Some(r#""C:\Third\mknkDesktopCats.exe""#.into()));
        return 6;
    }
    if sim(|s| s.fail("confirm-yes")) {
        return 6;
    }
    7
}
pub(in crate::desktop) unsafe fn GetWindowLongPtrW(w: Handle, index: i32) -> isize {
    if index != USER_DATA {
        0
    } else if w == 99 {
        sim(|s| s.data)
    } else {
        PETS[w - 1].ptr() as isize
    }
}
pub(in crate::desktop) unsafe fn SetWindowLongPtrW(w: Handle, index: i32, value: isize) -> isize {
    if w == 99 && index == USER_DATA && !sim(|s| s.fail("dialog-data")) {
        sim(|s| s.data = value)
    }
    0
}
pub(in crate::desktop) unsafe fn DialogBoxParamW(
    _: Handle,
    id: W,
    _: Handle,
    callback: Proc,
    arg: isize,
) -> isize {
    let input = sim(|s| {
        s.dialogs.push(id as usize);
        s.data = 0;
        s.edit.clear();
        s.can_retry_save = false;
        s.radio = [0, 0];
        s.enabled.fill(false);
        s.dialog_result = None;
        s.input.take()
    });
    callback(99, INIT, 0, arg);
    if let Some(result) = sim(|s| s.dialog_result) {
        return result;
    }
    if id as usize == 101 {
        let submit = sim(|s| {
            if s.fail("exit-name") {
                READY.set(0);
                s.edit = "未確定".into();
                return true;
            }
            if s.fail("lost-target") {
                s.data = 0;
            }
            if let Some(value) = input {
                s.edit = value.into();
            }
            input.is_some() || s.selection == 1
        });
        if submit {
            callback(99, COMMAND, 1, 0);
            sim(|s| s.can_retry_save = s.dialog_result.is_none());
        }
    } else {
        for _ in 0..12 {
            callback(99, 0x113, 2, 0);
            if let Some(result) = sim(|s| s.dialog_result) {
                return result;
            }
        }
        if MODAL.get() {
            controller_proc(1, COMMAND, 1003, 0);
        }
        let choice = sim(|s| {
            if let Some(radio) = s.switch_to.take() {
                s.radio = radio;
            }
            s.changed_frame = s.change_during_gallery;
            s.selection
        });
        callback(99, COMMAND, choice, 0);
    }
    if sim(|s| s.dialog_result.is_none()) {
        callback(99, CLOSE, 0, 0);
    }
    sim(|s| s.dialog_result.unwrap())
}
pub(in crate::desktop) unsafe fn EndDialog(_: Handle, result: isize) -> i32 {
    sim(|s| s.dialog_result = Some(result));
    1
}
pub(in crate::desktop) unsafe fn GetDlgItemTextW(
    _: Handle,
    _: i32,
    text: *mut u16,
    cap: i32,
) -> u32 {
    sim(|s| {
        if s.fail("read-name") {
            return 0;
        }
        if s.fail("empty-read") {
            return fill(text, cap as usize, "");
        }
        fill(text, cap as usize, &s.edit)
    })
}
pub(in crate::desktop) unsafe fn SetDlgItemTextW(_: Handle, id: i32, value: W) -> i32 {
    sim(|s| {
        if s.fail("set-text") {
            return 0;
        }
        if id == 100 {
            s.edit = string(value);
        }
        1
    })
}
pub(in crate::desktop) unsafe fn SendDlgItemMessageW(
    _: Handle,
    id: i32,
    msg: u32,
    wp: usize,
    _: isize,
) -> isize {
    assert_eq!(id, 100);
    match msg {
        0xc5 => {
            assert_eq!(wp, 24);
            0
        }
        0x0e => sim(|s| s.edit.encode_utf16().count() as isize),
        _ => panic!("unexpected edit message {msg}"),
    }
}
pub(in crate::desktop) unsafe fn SetWindowTextW(hwnd: Handle, title: W) -> i32 {
    sim(|s| s.titles[hwnd - 1] = string(title));
    1
}
pub(in crate::desktop) unsafe fn CreateCompatibleDC(_: Handle) -> Handle {
    sim(|s| {
        if s.fail("dc") {
            0
        } else {
            s.dcs += 1;
            2
        }
    })
}
pub(in crate::desktop) unsafe fn DeleteDC(dc: Handle) -> i32 {
    assert_eq!(dc, 2);
    sim(|s| s.dcs -= 1);
    1
}
pub(in crate::desktop) unsafe fn CreateDIBSection(
    _: Handle,
    info: *const BitmapInfo,
    _: u32,
    out: *mut *mut u8,
    _: Handle,
    _: u32,
) -> Handle {
    sim(|s| {
        if s.fail("bitmap") {
            return 0;
        }
        let side = unsafe { *info.cast::<u32>().add(1) } as usize;
        let p = s.allocate(side * side * 4);
        s.bitmaps += 1;
        unsafe { *out = p };
        p as usize
    })
}
pub(in crate::desktop) unsafe fn SelectObject(dc: Handle, obj: Handle) -> Handle {
    assert_eq!(dc, 2);
    assert_ne!(obj, 0);
    usize::from(!sim(|s| s.fail("select")))
}
pub(in crate::desktop) unsafe fn DeleteObject(p: Handle) -> i32 {
    sim(|s| {
        assert!(s.allocations.remove(&p).is_some());
        s.bitmaps -= 1
    });
    1
}
pub(in crate::desktop) unsafe fn Shell_NotifyIconW(op: u32, p: *mut Tray) -> i32 {
    let t = unsafe { &*p };
    sim(|s| {
        s.notified.push((op, t.icon, string(t.tip.as_ptr())));
        if s.fail("notify") {
            return 0;
        }
        match (op, s.tray_present) {
            (0, false) | (1, true) => {
                s.tray_present = true;
                s.tray_tip = string(t.tip.as_ptr());
            }
            (2, true) => s.tray_present = false,
            _ => return 0,
        }
        1
    })
}
pub(in crate::desktop) unsafe fn GetDlgItem(_: Handle, id: i32) -> Handle {
    if id == 300 && sim(|s| s.fail("no-card")) {
        return 0;
    }
    id as usize
}
pub(in crate::desktop) unsafe fn CheckRadioButton(_: Handle, _: i32, _: i32, checked: i32) -> i32 {
    sim(|s| {
        if s.fail("radio") {
            return 0;
        }
        s.radio = [u32::from(checked == 200), u32::from(checked == 201)];
        1
    })
}
pub(in crate::desktop) unsafe fn IsDlgButtonChecked(_: Handle, id: i32) -> u32 {
    sim(|s| s.radio[(id - 200) as usize])
}
pub(in crate::desktop) unsafe fn EnableWindow(id: Handle, on: i32) -> i32 {
    if id == 0 {
        return 0;
    }
    sim(|s| s.enabled[id - 300] = on != 0);
    1
}
pub(in crate::desktop) unsafe fn InvalidateRect(hwnd: Handle, _: *const Rect, _: i32) -> i32 {
    sim(|s| s.invalidated_null |= hwnd == 0);
    1
}

// Unexpected calls fail the test instead of reaching the real desktop.
macro_rules! unused_api {
    ($($name:ident($($param:ty),*) $(->$ret:ty)?;)*) => {$(
        pub(in crate::desktop) unsafe fn $name($(_: $param),*) $(->$ret)?{
            panic!("unexpected Win32 call: {}",stringify!($name))
        }
    )*}
}
pub(in crate::desktop) unsafe fn CompareStringOrdinal(
    a: W,
    n: i32,
    b: W,
    m: i32,
    ignore: i32,
) -> i32 {
    assert_eq!(ignore, 1);
    let text = |s: W, k: i32| {
        String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(s, k as usize) })
            .to_lowercase()
    };
    if text(a, n) == text(b, m) { 2 } else { 1 }
}
pub(in crate::desktop) unsafe fn GetModuleFileNameW(_: Handle, out: *mut u16, cap: u32) -> u32 {
    fill(out, cap as usize, r"C:\Now\mknkDesktopCats.exe")
}
pub(in crate::desktop) unsafe fn RegOpenKeyExW(
    _: Handle,
    _: W,
    _: u32,
    _: u32,
    key: *mut Handle,
) -> i32 {
    unsafe {
        *key = 3;
    }
    0
}
pub(in crate::desktop) unsafe fn RegCloseKey(_: Handle) -> i32 {
    0
}
pub(in crate::desktop) unsafe fn RegCreateKeyExW(
    _: Handle,
    _: W,
    _: u32,
    _: *mut u16,
    _: u32,
    _: u32,
    _: usize,
    key: *mut Handle,
    _: *mut u32,
) -> i32 {
    unsafe {
        *key = 3;
    }
    0
}
pub(in crate::desktop) unsafe fn RegDeleteValueW(_: Handle, n: W) -> i32 {
    assert_eq!(string(n), "mknkDesktopCats");
    sim(|s| s.startup_path = None);
    0
}
pub(in crate::desktop) unsafe fn RegSetValueExW(
    _: Handle,
    n: W,
    _: u32,
    kind: u32,
    data: *const u8,
    len: u32,
) -> i32 {
    assert_eq!((string(n), kind), ("mknkDesktopCats".to_owned(), 1));
    let line = string(data.cast());
    assert_eq!(len as usize, (line.encode_utf16().count() + 1) * 2);
    sim(|s| s.startup_path = Some(line));
    0
}
pub(in crate::desktop) unsafe fn RegQueryValueExW(
    _: Handle,
    n: W,
    _: *mut u32,
    kind: *mut u32,
    out: *mut u8,
    len: *mut u32,
) -> i32 {
    assert_eq!(string(n), "mknkDesktopCats");
    let Some(value) = sim(|s| s.startup_path.clone()) else {
        return 2;
    };
    let bytes: Vec<u8> = value
        .encode_utf16()
        .chain([0])
        .flat_map(u16::to_le_bytes)
        .collect();
    unsafe {
        *kind = 1;
        if !out.is_null() {
            if (*len as usize) < bytes.len() {
                return 234;
            }
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), out, bytes.len());
        }
        *len = bytes.len() as u32;
    }
    0
}
pub(in crate::desktop) unsafe fn SetForegroundWindow(_: Handle) -> i32 {
    1
}
pub(in crate::desktop) unsafe fn TrackPopupMenu(
    _: Handle,
    flags: u32,
    _: i32,
    _: i32,
    _: i32,
    _: Handle,
    _: *const Rect,
) -> i32 {
    let choice = sim(|s| {
        if let Some(value) = s.change_startup_in_menu.take() {
            s.startup_path = value;
            1011
        } else {
            s.menu_choice.take().unwrap_or(0)
        }
    });
    if flags & 0x100 != 0 {
        return choice;
    }
    if choice != 0 && flags & 0x80 == 0 {
        sim(|s| s.posted = Some(choice as usize));
    }
    1
}
pub(in crate::desktop) unsafe fn PostMessageW(_: Handle, msg: u32, wp: usize, _: isize) -> i32 {
    if msg == COMMAND {
        sim(|s| s.posted = Some(wp));
    }
    1
}

unused_api! {
    DestroyWindow(Handle)->i32;
    PostQuitMessage(i32);
    GetOpenFileNameW(*mut Picker)->i32;
    CommDlgExtendedError()->u32;
    WriteFile(Handle,*const u8,u32,*mut u32,usize)->i32;
    SHCreateMemStream(*const u8,u32)->*mut Stream;
    GdiplusStartup(*mut usize,*const Startup,usize)->i32;
    GdiplusShutdown(usize);
    GdipCreateBitmapFromStream(*mut Stream,*mut Handle)->i32;
    GdipGetImageWidth(Handle,*mut u32)->i32;
    GdipGetImageHeight(Handle,*mut u32)->i32;
    GdipBitmapLockBits(Handle,usize,u32,i32,*mut Lock)->i32;
    GdipBitmapUnlockBits(Handle,*mut Lock)->i32;
    GdipDisposeImage(Handle)->i32;
    DrawTextW(Handle,W,i32,*mut Rect,u32)->i32;
    DrawFocusRect(Handle,*const Rect)->i32;
    SetTextColor(Handle,u32)->u32;
    SetBkMode(Handle,i32)->i32;
    SetStretchBltMode(Handle,i32)->i32;
    SetBrushOrgEx(Handle,i32,i32,*mut Point)->i32;
    CreateSolidBrush(u32)->Handle;
    CreateRoundRectRgn(i32,i32,i32,i32,i32,i32)->Handle;
    FillRgn(Handle,Handle,Handle)->i32;
    StretchDIBits(Handle,i32,i32,i32,i32,i32,i32,i32,i32,*const u8,*const BitmapInfo,u32,u32)->i32;
}
