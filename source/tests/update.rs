use super::*;
use sha2::{Digest, Sha256};

const COMPAT: &str = "mknkDesktopCats/win64/profile1/png1-8-31/slots12";

#[test]
fn checks_are_bounded_and_incomplete_or_oversized_responses_fail() {
    let mut dst = [0; 6];
    let mut chunks = [b"AB".as_slice(), b"CDE", b""].into_iter();
    let read = |out: &mut [u8]| {
        let part = chunks.next().unwrap();
        out[..part.len()].copy_from_slice(part);
        Ok(part.len())
    };
    assert_eq!(read_bounded(&mut dst, read), Ok(5));
    assert_eq!(&dst[..5], b"ABCDE");
    assert_eq!(read_bounded(&mut dst, |out| Ok(out.len())), Err(()));
    assert_eq!(read_bounded(&mut dst, |_| Err(())), Err(()));
    assert_eq!(read_bounded(&mut dst, |_| Ok(0)), Err(()));
}

#[cfg(all(windows, feature = "native"))]
#[test]
fn native_replace_running_copy_on_exit() {
    check_running_copy(false);
}

#[cfg(all(windows, feature = "native"))]
#[test]
#[ignore = "run after signing the release in the repository root"]
fn signed_release_on_exit() {
    check_running_copy(true);
}

// Compare the publisher's verification with the bytes accepted by the desktop.
// Use a signed local release without ever editing the publisher's update.txt.
#[cfg(all(windows, feature = "native"))]
#[test]
#[ignore = "requires a signed local release and PowerShell 7.1+"]
fn signed_release_encoding() {
    use std::{fs, process::Command};
    let scratch = tempfile::tempdir_in("build").unwrap();
    let root = scratch.path();
    for file in [
        "mknkDesktopCats.exe",
        "source/VERSION",
        "source/tests/validation-report.json",
        "source/src/rust/desktop/update-key.bin",
        "source/tools/sign-update.ps1",
    ] {
        let copy = root.join(file);
        fs::create_dir_all(copy.parent().unwrap()).unwrap();
        fs::copy(std::path::Path::new("..").join(file), copy).unwrap();
    }
    let record = fs::read_to_string("../update.txt").unwrap();
    let body = record.trim_end_matches(['\r', '\n']);
    let bom = format!("\u{feff}{body}\n");
    for (bytes, valid) in [
        (body.as_bytes().to_vec(), true),
        (format!("{body}\n").into_bytes(), true),
        (format!("{body}\r\n").into_bytes(), true),
        (bom.as_bytes().to_vec(), false),
        (
            bom.encode_utf16().flat_map(u16::to_le_bytes).collect(),
            false,
        ),
        (
            bom.encode_utf16().flat_map(u16::to_be_bytes).collect(),
            false,
        ),
        (format!("{body}\n\n").into_bytes(), false),
    ] {
        let accepted = offer(&bytes, "0.0.0", |data, sig| verify(KEY, data, sig)).is_ok();
        assert_eq!(accepted, valid);
        let feed = root.join("update.txt");
        fs::write(&feed, &bytes).unwrap();
        let result = Command::new("pwsh")
            .args(["-NoProfile", "-NonInteractive", "-File"])
            .arg(root.join("source/tools/sign-update.ps1"))
            .arg("-VerifyOnly")
            .output()
            .unwrap();
        assert_eq!(
            result.status.success(),
            accepted,
            "publisher disagreed on {} bytes: {}",
            bytes.len(),
            String::from_utf8_lossy(&result.stderr)
        );
        assert_eq!(fs::read(feed).unwrap(), bytes);
    }
}

#[cfg(all(windows, feature = "native"))]
#[test]
fn native_readonly_startup_retry() {
    use std::{fs, process::Command};
    let exe = std::env::current_exe().unwrap();
    if std::env::var_os("CATS_READONLY_COPY").as_deref() == Some(exe.as_os_str()) {
        let mut perms = exe.metadata().unwrap().permissions();
        assert!(perms.readonly());
        ENABLED.set(false);
        init();
        ENABLED.set(true);
        poll_with(0, || panic!("worker started on read-only EXE"));
        assert_eq!(PHASE.load(SeqCst), FAILED);
        assert!(can_check());
        perms.set_readonly(false);
        fs::set_permissions(&exe, perms).unwrap();
        assert!(install::target().is_some());
        assert!(
            TARGET.get().is_some(),
            "lost the startup identity on a read-only file"
        );
        poll_with(DAY - 1, || panic!("early retry"));
        poll_with(DAY, || true);
        assert_eq!(PHASE.load(SeqCst), CHECKING);
        publish(Ok(None));
        assert_eq!(PHASE.load(SeqCst), CURRENT);
        // A manual check can run before the next scheduled one.
        assert!(command_with(CHECK, || true));
        assert_eq!(PHASE.load(SeqCst), CHECKING);
        publish(Ok(None));
        // A fresh copy at the same path has a different Windows file ID.
        let original = exe.with_extension("original");
        fs::rename(&exe, &original).unwrap();
        fs::copy(&original, &exe).unwrap();
        assert!(command_with(CHECK, || panic!("accepted a replacement")));
        assert_eq!(PHASE.load(SeqCst), FAILED);
        poll_with(NEXT.get(), || panic!("retried on a different EXE"));
        assert_eq!(PHASE.load(SeqCst), FAILED);
        TARGET.set(None);
        assert!(!can_check());
        assert!(String::from_utf16_lossy(status().units()).contains("再起動"));
        return;
    }
    let scratch = tempfile::tempdir_in(std::env::current_dir().unwrap().join("build")).unwrap();
    let app = scratch.path().join("mknkDesktopCats.exe");
    fs::copy(&exe, &app).unwrap();
    let writable = app.metadata().unwrap().permissions();
    let mut readonly = writable.clone();
    readonly.set_readonly(true);
    fs::set_permissions(&app, readonly).unwrap();
    let child = Command::new(&app)
        .env("CATS_READONLY_COPY", &app)
        .arg("native_readonly_startup_retry")
        .arg("--nocapture")
        .status();
    fs::set_permissions(&app, writable).unwrap();
    assert!(child.unwrap().success());
}

#[cfg(all(windows, feature = "native"))]
fn check_running_copy(signed: bool) {
    use std::{fs, process::Command};
    // The child exercises the same Windows image lock as the desktop EXE.
    let exe = std::env::current_exe().unwrap();
    let candidate = |mut bytes: Vec<u8>| {
        if signed {
            return fs::read("../mknkDesktopCats.exe").unwrap();
        }
        // The test runner itself is a console program. Model the release PE.
        let pe = u32::from_le_bytes(bytes[60..64].try_into().unwrap()) as usize;
        bytes[pe + 92] = 2;
        bytes.extend_from_slice(MARKER);
        bytes
    };
    if std::env::var_os("CATS_UPDATE_TEST_COPY").as_deref() == Some(exe.as_os_str()) {
        let target = install::target().unwrap();
        let mut bytes = candidate(fs::read(&exe).unwrap());
        let release = Release {
            version: version(env!("CATS_VERSION")).unwrap(),
            bytes: bytes.len(),
            digest: Sha256::digest(&bytes).into(),
        };
        let on_disk = fs::read(&exe).unwrap();
        bytes[500] ^= 1;
        assert!(install::prepare(&target, release, &mut bytes).is_err());
        bytes[500] ^= 1;
        assert!(release.matches(&bytes));
        let temp = exe.with_file_name("mknkDesktopCats.exe.update.tmp");
        let backup = exe.with_file_name(concat!(
            "mknkDesktopCats.exe.v",
            env!("CATS_VERSION"),
            ".bak"
        ));
        fs::write(&temp, b"keep").unwrap();
        assert!(install::prepare(&target, release, &mut bytes).is_err());
        assert_eq!(fs::read(&temp).unwrap(), b"keep");
        fs::remove_file(&temp).unwrap();
        // Cancellation both before and after the worker publishes its result.
        for late in [true, false] {
            PHASE.store(CHECKING, SeqCst);
            let staged = install::prepare(&target, release, &mut bytes).unwrap();
            assert!(fs::write(&temp, b"changed").is_err());
            if late {
                assert!(stop().is_none());
            }
            publish(Ok(Some((release, staged))));
            assert_eq!(stop().is_some(), !late);
            assert!(!temp.exists());
        }
        fs::write(&backup, b"keep").unwrap();
        let staged = install::prepare(&target, release, &mut bytes).unwrap();
        assert!(install::apply(&target, staged).is_err());
        assert_eq!(fs::read(&backup).unwrap(), b"keep");
        fs::remove_file(&backup).unwrap();
        assert_eq!(fs::read(&exe).unwrap(), on_disk);
        let ready = install::prepare(&target, release, &mut bytes).unwrap();
        let failed = install::apply_with(&target, ready, |_, _| {
            assert_eq!(fs::read(&backup).unwrap(), on_disk);
            assert!(!exe.exists());
            false
        });
        assert!(failed.is_err());
        assert_eq!(fs::read(&exe).unwrap(), on_disk);
        assert!(!temp.exists() && !backup.exists());
        // A worker finishing while WM_DESTROY saves the profile is too late.
        ENABLED.set(true);
        RUNNING.set(true);
        PHASE.store(CHECKING, SeqCst);
        begin_exit();
        publish(Ok(Some((
            release,
            install::prepare(&target, release, &mut bytes).unwrap(),
        ))));
        assert!(stop().is_none());
        assert!(!can_check());
        assert!(!temp.exists());
        assert_eq!(fs::read(&exe).unwrap(), on_disk);
        let pending = if signed {
            let record = fs::read("../update.txt").unwrap();
            let fetch = |file, buf: &mut [u8]| {
                let data = match file {
                    network::File::Record => &record,
                    network::File::App => &bytes,
                };
                buf[..data.len()].copy_from_slice(data);
                Ok(data.len())
            };
            assert!(download(env!("CATS_VERSION"), fetch).unwrap().is_none());
            download("2.2.4", fetch).unwrap().unwrap()
        } else {
            (
                release,
                install::prepare(&target, release, &mut bytes).unwrap(),
            )
        };
        assert_eq!(fs::read(&exe).unwrap(), on_disk);
        ENABLED.set(true);
        RUNNING.set(true);
        TARGET.set(Some(target));
        PHASE.store(CHECKING, SeqCst);
        publish(Ok(Some(pending)));
        assert!(!can_check());
        assert!(String::from_utf16_lossy(status().units()).contains(env!("CATS_VERSION")));
        begin_exit();
        finish();
        assert_eq!(fs::read(&exe).unwrap(), bytes);
        return;
    }
    let scratch = tempfile::tempdir_in("build").unwrap();
    let dir = scratch.path().join("猫の 更新テスト");
    fs::create_dir(&dir).unwrap();
    let app = dir.join("mknkDesktopCats.exe");
    fs::copy(&exe, &app).unwrap();
    let preserved = [
        "settings.ini",
        "custom-cat1.png",
        "custom-cat2-b.png",
        "saved-cat1.png",
        "saved-cat12-b.png",
        "着せ替え.png",
    ];
    for file in preserved {
        fs::write(dir.join(file), file).unwrap();
    }
    let mut child = Command::new(&app);
    child.env("CATS_UPDATE_TEST_COPY", std::path::absolute(&app).unwrap());
    if signed {
        child.args(["signed_release_on_exit", "--ignored"]);
    } else {
        child.arg("native_replace_running_copy_on_exit");
    }
    assert!(child.arg("--nocapture").status().unwrap().success());
    let old = fs::read(&exe).unwrap();
    assert_eq!(
        fs::read(dir.join(concat!(
            "mknkDesktopCats.exe.v",
            env!("CATS_VERSION"),
            ".bak"
        )))
        .unwrap(),
        old
    );
    assert_eq!(fs::read(app).unwrap(), candidate(old));
    for file in preserved {
        assert_eq!(fs::read(dir.join(file)).unwrap(), file.as_bytes());
    }
    assert_eq!(fs::read_dir(dir).unwrap().count(), preserved.len() + 2);
}

#[cfg(all(windows, feature = "native"))]
#[test]
#[ignore = "explicit online check against the public repository"]
fn fetch_published_exe_over_https() {
    let mut data = vec![0u8; MAX_BYTES + 1];
    let n = network::get(network::File::App, &mut data, || true).unwrap();
    assert_eq!(&data[..2], b"MZ");
    println!("GitHub EXE: {n} bytes, {:x}", Sha256::digest(&data[..n]));
}
const SIGNATURE: &str = "4fe5f23d01ef913efcad71655930645d564034feb5687090976bd3211ef78102f9f4ba24387a732083acfc8acd8e5cc60404df78fb26e5583262b0b03d2fd52f";
fn fixture() -> String {
    format!("{COMPAT} 2.10.0 12345678 {} {SIGNATURE}\n", "ab".repeat(32))
}

#[test]
fn only_newer_compatible_complete_releases_are_eligible() {
    let input = fixture();
    let read = |s: &str| offer(s.as_bytes(), "2.9.9", |_, _| true);
    assert_eq!(
        read(&input),
        Ok(Some(Release {
            version: [2, 10, 0],
            bytes: 12345678,
            digest: [0xab; 32]
        }))
    );
    for version in ["2.9.9", "2.9.8", "1.20.0"] {
        assert_eq!(read(&input.replace("2.10.0", version)), Ok(None));
    }
    for version in [
        "02.10.0",
        "2.10",
        "2.10.0.0",
        "2.10.0-rc",
        "2.+10.0",
        "2.65536.0",
    ] {
        assert!(read(&input.replace("2.10.0", version)).is_err());
    }
    for (from, to) in [
        ("profile1", "profile2"),
        ("png1-8-31", "png1-8"),
        ("slots12", "slots8"),
        ("win64", "win32"),
        ("12345678", "0"),
        ("12345678", "33554433"),
        ("abab", "x1"),
        ("4fe5", "4feg"),
    ] {
        assert!(read(&input.replace(from, to)).is_err(), "{to}");
    }
    assert!(read(&input.repeat(2)).is_err());
    assert!(read(&input[..input.len() - 2]).is_err());
    assert!(offer(input.as_bytes(), "2.9.9", |_, _| false).is_err());
}

#[test]
fn mismatched_file_or_wrong_product_is_never_installed() {
    let mut exe = vec![0; 1024];
    exe[..2].copy_from_slice(b"MZ");
    exe[60] = 128;
    exe[128..134].copy_from_slice(b"PE\0\0\x64\x86");
    exe[152..154].copy_from_slice(&[0x0b, 2]);
    exe[220] = 2;
    let marker = format!("{COMPAT} 2.10.0\0");
    exe[400..400 + marker.len()].copy_from_slice(marker.as_bytes());
    let mut release = Release {
        version: [2, 10, 0],
        bytes: 1024,
        digest: Sha256::digest(&exe).into(),
    };
    assert!(release.matches(&exe));
    assert!(!release.matches(&exe[..1023]));
    exe[991] ^= 1;
    assert!(!release.matches(&exe));
    for index in [0, 60, 132, 153, 220, 401, 400 + marker.len() - 2] {
        exe[index] ^= 1;
        release.digest = Sha256::digest(&exe).into();
        assert!(!release.matches(&exe), "offset {index}");
        exe[index] ^= 1;
    }
}

#[cfg(all(windows, feature = "native"))]
#[test]
fn native_signature_covers_the_entire_record_and_is_bound_to_the_key() {
    let key=hex::<72>(b"454353312000000049ff064f4dcc7887f9cb12d5f2b70bad451a5c561d27d1f7d00e20b0f38170cbcf53aab8ec9e7554061b6e4facac7f95239f1b1189b05295145113bc1831ee38").unwrap();
    let input = fixture();
    let check = |s: &str| offer(s.as_bytes(), "2.9.9", |data, sig| verify(&key, data, sig));
    assert!(check(&input).unwrap().is_some());
    for (from, to) in [
        ("2.10.0", "2.11.0"),
        ("12345678", "12345679"),
        ("abab", "baba"),
        ("4fe5", "4fe6"),
    ] {
        assert!(check(&input.replace(from, to)).is_err());
    }
    assert!(
        offer(input.as_bytes(), "2.9.9", |data, sig| verify(
            KEY, data, sig
        ))
        .is_err()
    );
}
