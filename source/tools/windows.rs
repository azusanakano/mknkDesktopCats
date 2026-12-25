//! Cross-build the Windows x64 executable without a C compiler or a Windows SDK.
use super::*;
const DLLS: &[(&str, &str)] = &[
    (
        "kernel32",
        "ExitProcess GetModuleHandleW GetTickCount64 GetSystemTimes GetLastError Sleep CreateMutexW CloseHandle
        GetProcessHeap HeapAlloc HeapFree GetEnvironmentVariableW CreateDirectoryW
        GetModuleFileNameW CompareStringOrdinal GetPrivateProfileIntW GetPrivateProfileStringW
        WritePrivateProfileStringW GetPrivateProfileStructW WritePrivateProfileStructW
        GetFileAttributesW GetTempFileNameW CopyFileW MoveFileExW DeleteFileW CreateFileW
        GetFileSizeEx ReadFile WriteFile GetFileInformationByHandle SetFileInformationByHandle
        SetFilePointerEx FlushFileBuffers CreateThread",
    ),
    (
        "user32",
        "RegisterClassExW RegisterWindowMessageW CreateWindowExW DefWindowProcW ShowWindow
        UpdateWindow DestroyWindow PostQuitMessage GetMessageW TranslateMessage
        DispatchMessageW SetTimer KillTimer UpdateLayeredWindow GetDC ReleaseDC
        SetWindowPos GetSystemMetrics GetCursorPos ClientToScreen SetCapture GetCapture
        ReleaseCapture LoadIconW LoadImageW DestroyIcon LoadCursorW CreatePopupMenu
        AppendMenuW TrackPopupMenu DestroyMenu GetWindowRect MonitorFromWindow
        MonitorFromRect GetMonitorInfoW GetForegroundWindow GetShellWindow GetDesktopWindow
        IsWindowVisible MessageBoxIndirectW SetProcessDPIAware GetWindowLongPtrW
        SetWindowLongPtrW DialogBoxParamW EndDialog SetDlgItemTextW GetDlgItemTextW
        SendDlgItemMessageW SetWindowTextW SetForegroundWindow PostMessageW GetDlgItem
        CheckRadioButton IsDlgButtonChecked EnableWindow InvalidateRect DrawTextW
        DrawFocusRect",
    ),
    (
        "gdi32",
        "CreateCompatibleDC DeleteDC CreateDIBSection SelectObject DeleteObject
        StretchDIBits SetStretchBltMode SetBrushOrgEx SetTextColor SetBkMode
        CreateSolidBrush CreateRoundRectRgn FillRgn",
    ),
    ("shell32", "Shell_NotifyIconW"),
    (
        "advapi32",
        "RegCreateKeyExW RegOpenKeyExW RegSetValueExW RegDeleteValueW RegCloseKey
        RegQueryValueExW",
    ),
    ("comdlg32", "GetOpenFileNameW CommDlgExtendedError"),
    ("bcrypt", "BCryptHash BCryptOpenAlgorithmProvider BCryptCloseAlgorithmProvider
        BCryptImportKeyPair BCryptDestroyKey BCryptVerifySignature"),
    ("shlwapi", "SHCreateMemStream"),
    ("winhttp", "WinHttpOpen WinHttpConnect WinHttpOpenRequest WinHttpSetTimeouts
        WinHttpSetOption WinHttpSendRequest WinHttpReceiveResponse WinHttpQueryHeaders
        WinHttpReadData WinHttpCloseHandle"),
    (
        "gdiplus",
        "GdiplusStartup GdiplusShutdown GdipCreateBitmapFromStream GdipGetImageWidth
        GdipGetImageHeight GdipBitmapLockBits GdipBitmapUnlockBits GdipDisposeImage",
    ),
];

pub fn build(v: &str) -> Result<()> {
    fs::create_dir_all("dist")?;
    fs::create_dir_all("build/imports")?;
    run(
        Command::new(env::var_os("RUSTC").unwrap_or_else(|| "rustc".into()))
            .env("CATS_VERSION", v)
            .args([
                "--edition=2024",
                "--target",
                "x86_64-pc-windows-gnu",
                "--cfg",
                "windows_app",
                "--crate-type=staticlib",
                "--crate-name",
                "cats_core",
                "-C",
                "panic=abort",
                "-C",
                "opt-level=3",
                "-C",
                "codegen-units=1",
                "-C",
                "lto=fat",
                "src/rust/lib.rs",
                "-o",
                "build/libcats_windows.a",
            ]),
    )?;
    let mut link = Command::new("ld");
    link.args([
        "-mi386pep",
        "--subsystem",
        "windows",
        "-u",
        "WinMainCRTStartup",
        "--entry",
        "WinMainCRTStartup",
        "--image-base",
        "0x140000000",
        "--disable-runtime-pseudo-reloc",
        "--disable-auto-import",
        "--dynamicbase",
        "--nxcompat",
        "--strip-all",
        "--no-insert-timestamp",
        "-o",
        "dist/mknkDesktopCats.exe",
        "build/libcats_windows.a",
        "build/version_resource.o",
    ]);
    // Only the import tables enter the application. These DLLs are build intermediates.
    for &(dll, symbols) in DLLS {
        let path = format!("build/imports/stub_{dll}");
        let mut stub = String::from(".text\n");
        for name in symbols.split_whitespace() {
            stub.push_str(&format!(".globl {name}\n{name}:\n  ret\n"));
        }
        write(format!("{path}.s"), stub)?;
        let lib = format!("build/imports/lib{dll}.a");
        run(Command::new("as").args(["--64", &format!("{path}.s"), "-o", &format!("{path}.o")]))?;
        run(Command::new("ld").args([
            "-mi386pep",
            "--shared",
            "--entry",
            "0",
            "--out-implib",
            &lib,
            "--export-all-symbols",
            "-o",
            &format!("build/imports/{dll}.dll"),
            &format!("{path}.o"),
        ]))?;
        link.arg(lib);
    }
    run(&mut link)?;
    println!(
        "mknkDesktopCats {v}: {}",
        sha(read("dist/mknkDesktopCats.exe")?)
    );
    Ok(())
}
