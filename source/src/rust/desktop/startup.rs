//! Freestanding PE entry point. No CRT, external runtime or installer.
use super::*;
const PET: W = w!("mknkDesktopCats.Pet");
const CONTROL: W = w!("mknkDesktopCats.Controller");
imports! {
    ExitProcess(u32)->!;
    GetModuleHandleW(W)->Handle;
    GetProcessHeap()->Handle;
    CreateMutexW(usize,i32,W)->Handle;
    SetProcessDPIAware()->i32;
    LoadImageW(Handle,W,u32,i32,i32,u32)->Handle;
    DestroyIcon(Handle)->i32;
    LoadCursorW(Handle,W)->Handle;
    RegisterClassExW(*const WindowClass)->u16;
    RegisterWindowMessageW(W)->u32;
    CreateWindowExW(u32,W,W,u32,i32,i32,i32,i32,Handle,Handle,Handle,usize)->Handle;
    GetMessageW(*mut Message,Handle,u32,u32)->i32;
    TranslateMessage(*const Message)->i32;
    DispatchMessageW(*const Message)->isize;
}

#[panic_handler]
fn panic(_: &core::panic::PanicInfo<'_>) -> ! {
    unsafe { ExitProcess(7) }
}

// LLVM emits standard memory primitives even in a freestanding program.
// The x64 ABI clears DF on entry. No Rust slice operations inside these
// definitions, since they could lower to calls to themselves.
#[unsafe(no_mangle)]
unsafe extern "C" fn memcpy(to: *mut u8, from: *const u8, n: usize) -> *mut u8 {
    unsafe {
        core::arch::asm!("rep movsb",inout("rdi")to=>_,inout("rsi")from=>_,inout("rcx")n=>_,options(nostack,preserves_flags));
    }
    to
}
#[unsafe(no_mangle)]
unsafe extern "C" fn memset(to: *mut u8, value: i32, n: usize) -> *mut u8 {
    unsafe {
        core::arch::asm!("rep stosb",inout("rdi")to=>_,in("al")value as u8,inout("rcx")n=>_,options(nostack,preserves_flags));
    }
    to
}
#[unsafe(no_mangle)]
unsafe extern "C" fn memcmp(a: *const u8, b: *const u8, n: usize) -> i32 {
    for i in 0..n {
        let diff = unsafe { a.add(i).read_volatile() as i32 - b.add(i).read_volatile() as i32 };
        if diff != 0 {
            return diff;
        }
    }
    0
}
fn register() -> bool {
    let instance = INSTANCE.get();
    unsafe {
        let small = LoadImageW(
            instance,
            ICON,
            1,
            GetSystemMetrics(49),
            GetSystemMetrics(50),
            0,
        );
        SMALL_ICON.set(small);
        let mut class = WindowClass {
            bytes: size_of::<WindowClass>() as u32,
            style: 8,
            proc: pet_proc,
            extra: [0; 2],
            instance,
            icon: LoadIconW(instance, ICON),
            cursor: LoadCursorW(0, 32512 as W),
            background: 0,
            menu: null(),
            name: PET,
            small,
        };
        if RegisterClassExW(&class) == 0 {
            return false;
        }
        class.style = 0;
        class.proc = controller_proc;
        class.name = CONTROL;
        RegisterClassExW(&class) != 0
    }
}

fn create_pets(restored: [i32; 2]) -> bool {
    let mut mode = [0; 2];
    let review = unsafe {
        GetEnvironmentVariableW(w!("MKNK_DESKTOP_REVIEW"), mode.as_mut_ptr(), 2) == 1
            && mode[0] == 49
    };
    for (i, pet) in PETS.iter().enumerate() {
        if restored[i] <= 0 {
            tell(
                if i == 0 {
                    w!(
                        "1匹目の画像を開けないため、内蔵の猫を表示します。保存した猫に切り替えるか、画像を選び直してください。"
                    )
                } else {
                    w!(
                        "2匹目の画像を開けないため、内蔵の猫を表示します。保存した猫に切り替えるか、画像を選び直してください。"
                    )
                },
                w!("猫の画像を変更"),
            );
        }
        let seed = (unsafe { GetTickCount64() } as u32).wrapping_add(i as u32 * 2654435761);
        pet.edit(|p| {
            p.id = i as i32;
            p.visible = SETTINGS.get().visible[i];
            p.motion.direction = if i == 0 { 1 } else { -1 };
            p.motion.behavior = crate::behavior::Behavior::new(seed, 120 + i as u32 * 50);
            if review {
                p.motion.behavior.remaining = 0x7fffffff
            }
        });
        // Review windows are capturable. Normal pets are nonactivating tool windows.
        let style = 0x80000 | 8 | if review { 0 } else { 0x80 | 0x08000000 };
        let hwnd = unsafe {
            CreateWindowExW(
                style,
                PET,
                current(i).as_ptr(),
                0x80000000,
                0,
                0,
                size(),
                size(),
                0,
                0,
                INSTANCE.get(),
                pet.ptr() as usize,
            )
        };
        pet.edit(|p| p.hwnd = hwnd);
        if hwnd == 0 || !create_surface(pet, size()) {
            tell(w!("猫の表示ウィンドウを作成できませんでした。"), PRODUCT);
            return false;
        }
    }
    place();
    if READY.get() == 0 {
        tell(
            w!(
                "画面の作業領域を取得できませんでした。画面の設定を確認して、もう一度起動してください。"
            ),
            PRODUCT,
        );
        return false;
    }
    true
}

fn run() -> u32 {
    init_path();
    let restored = loop {
        if let Ok(images) = load_profile() {
            break images;
        }
        // MB_RETRYCANCEL, IDRETRY. Wait before starting the desktop or enabling writes.
        if message(
            0,
            w!(
                "設定ファイル（settings.ini）を読み込めません。\n保存した猫を保護するため、起動を一時停止しています。\n\nファイルを開いている場合は閉じ、読み取り権限を確認して「再試行」を押してください。\n「キャンセル」で設定を変更せずに終了します。"
            ),
            PRODUCT,
            5,
        ) != 4
        {
            return 1;
        }
    };
    if !decode(include_bytes!("../../../build/assets/sprites.rle")) {
        tell(
            w!("内蔵されている猫の画像を読み込めませんでした。"),
            PRODUCT,
        );
        return 2;
    }
    if !register() {
        tell(w!("ウィンドウの初期化に失敗しました。"), PRODUCT);
        return 3;
    }
    let hwnd = unsafe {
        CreateWindowExW(
            0,
            CONTROL,
            PRODUCT,
            0x80000000,
            0,
            0,
            1,
            1,
            0,
            0,
            INSTANCE.get(),
            0,
        )
    };
    if hwnd == 0 {
        return 4;
    }
    CONTROLLER.set(hwnd);
    if !create_pets(restored) {
        unsafe {
            DestroyWindow(hwnd);
        }
        return 6;
    }
    TASKBAR.set(unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) });
    add_tray();
    visibility();
    update::init();
    LAST.set(unsafe { GetTickCount64() });
    let mut msg = Message([0; 6]);
    unsafe {
        loop {
            match GetMessageW(&mut msg, 0, 0, 0) {
                0 => return 0,
                -1 => {
                    DestroyWindow(hwnd);
                    return 5;
                }
                _ => {
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            }
        }
    }
}

#[unsafe(no_mangle)]
pub extern "win64" fn WinMainCRTStartup() -> ! {
    unsafe {
        HEAP.set(GetProcessHeap());
        INSTANCE.set(GetModuleHandleW(null()));
        SetProcessDPIAware();
        let lock = CreateMutexW(0, 0, w!("Local\\mknkDesktopCats.Singleton"));
        if lock == 0 {
            tell(w!("起動状態を確認できませんでした。"), PRODUCT);
            ExitProcess(1)
        }
        if GetLastError() == 183 {
            tell(w!("猫たちは、すでにデスクトップにいます。"), PRODUCT);
            CloseHandle(lock);
            ExitProcess(0)
        }
        let code = run();
        PETS.iter().for_each(destroy_surface);
        free_sprites();
        if SMALL_ICON.get() != 0 {
            DestroyIcon(SMALL_ICON.get());
        }
        if code == 0 {
            update::finish();
        }
        CloseHandle(lock);
        ExitProcess(code)
    }
}
