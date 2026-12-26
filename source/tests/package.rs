use super::*;

const VERSION: &str = "1.2.3";
const ARCHIVE: &str = "mknkDesktopCats_v1.2.3_Windows_x64_RustTools.zip";
const DOWNLOAD: &str = "https://github.com/azusanakano/mknkDesktopCats/releases/download/v1.2.3/mknkDesktopCats_v1.2.3_Windows_x64_RustTools.zip";

// Keep these tests independent of the actual companion release outside source/.
fn build_fixture(root: &Path) -> Result<PathBuf> {
    assemble(root, VERSION, &sha(COMPANION))
}

fn fixture() -> Result<tempfile::TempDir> {
    let temp = tempfile::tempdir()?;
    let root = temp.path();
    for file in FILES.lines() {
        write(root.join(file), file)?;
    }
    write(
        root.join("README.md"),
        format!("**[Windows版]({DOWNLOAD})**\n"),
    )?;
    write(root.join("はじめに.txt"), format!("  {DOWNLOAD}\r\n"))?;
    write(
        root.join(COMPANION_LIST),
        format!("{}  mknkKotaroChako.exe\r\n", sha(COMPANION)),
    )?;
    for file in ["VERSION.txt", "source/VERSION"] {
        write(root.join(file), VERSION)?;
    }
    write(root.join("source/dist").join(EXE), EXE)?;
    write(
        root.join("preview/asset-report.json"),
        json!({"version":VERSION}).to_string(),
    )?;
    write(
        root.join("preview/walk-check.html"),
        "<title>v1.2.3</title>",
    )?;
    let built = root.join("source/build/assets");
    for name in FILES
        .lines()
        .filter(|p| p.starts_with("preview/") && (p.ends_with(".png") || p.ends_with(".json")))
    {
        let target = name.trim_start_matches("preview/").replace("_frames/", "/");
        write(built.join(target), read(root.join(name))?)?;
    }
    for (cat, label) in [("yuri", "ゆりちゃん"), ("onyankopon", "オニャンコポン")] {
        write(
            built.join(format!("{cat}_all.png")),
            read(root.join(format!("猫の着せ替え/全動作/{label}.png")))?,
        )?;
    }
    for file in [
        "sprites.rle",
        "yuri_run_cycle.png",
        "onyankopon_run_cycle.png",
    ] {
        write(built.join(file), file)?;
    }
    let sources = inputs(root, true)?;
    let assets = asset_stamp(root)?;
    write(
        root.join(PREVIEW_RECORD),
        preview_record(
            &sources,
            &assets,
            &read(root.join(VIEWER))?,
            &read(root.join(VIDEO))?,
        ),
    )?;
    let report = json!({"premultipliedPixelsChecked":11198750, "generatedAssetsSha256":assets, "sourceSha256":sources, "result":"PASS","version":VERSION,"transformedRgbaMismatches":0,
        "originalSourceBytesVerified":true,"versionInformation":{"productVersion":VERSION},"exeSha256":sha(EXE)});
    record_validation(root, report.to_string().as_bytes())?;
    Ok(temp)
}

#[test]
fn repeatable_verified_release_excludes_private_files() -> Result<()> {
    let dir = fixture()?;
    let root = dir.path();
    for file in [
        ".git/config",
        ".env",
        "old.zip",
        "source/target/debug/private.exe",
        "source/tools/private.rs",
        "source/build/log.txt",
        "preview/notes.txt",
        "猫の着せ替え/内緒.png",
    ] {
        write(root.join(file), "private")?;
    }
    let first = read(build_fixture(root)?)?;
    let output = build_fixture(root)?;
    assert_eq!(sha(&first), sha(read(&output)?));
    let mut archive = ZipArchive::new(fs::File::open(output)?)?;
    let prefix = ARCHIVE.trim_end_matches(".zip");
    let manifest = fs::read_to_string(root.join(MANIFEST))?;
    let mut stored = String::new();
    archive
        .by_name(&format!("{prefix}/{MANIFEST}"))?
        .read_to_string(&mut stored)?;
    assert_eq!(manifest, stored);
    assert_eq!(archive.len(), manifest.lines().count() + 1);
    for line in manifest.lines() {
        let (hash, name) = line.split_once("  ").unwrap();
        let mut data = vec![];
        archive
            .by_name(&format!("{prefix}/{name}"))?
            .read_to_end(&mut data)?;
        assert_eq!(sha(&data), hash);
        assert_ne!(data, b"private");
        assert!(!name.starts_with("source/dist/") && !name.ends_with(".zip"));
    }
    for file in [
        EXE,
        "source/Cargo.lock",
        "source/.cargo/config.toml",
        "source/src/rust/desktop/gallery.rs",
        "source/tests/native.rs",
        "source/tools/main.rs",
    ] {
        assert!(manifest.contains(&format!("  {file}\n")));
    }
    let folder = format!("{prefix}/猫の着せ替え/");
    let templates: BTreeSet<_> = archive
        .file_names()
        .filter_map(|name| name.strip_prefix(&folder))
        .collect();
    assert_eq!(
        templates,
        BTreeSet::from([
            "全動作/AIに渡す文.txt",
            "全動作/ゆりちゃん.png",
            "全動作/オニャンコポン.png",
        ])
    );
    assert_eq!(manifest.matches("/walk_frames/").count(), 16);
    assert_eq!(manifest.matches("/rest_frames/").count(), 12);
    Ok(())
}

#[test]
fn stale_download_links_keep_the_previous_release() -> Result<()> {
    let dir = fixture()?;
    let root = dir.path();
    write(root.join(ARCHIVE), "previous")?;
    write(root.join(MANIFEST), "previous")?;
    for name in ["README.md", "はじめに.txt"] {
        let path = root.join(name);
        let valid = fs::read_to_string(&path)?;
        for invalid in [
            valid.replace("/v1.2.3/", "/v1.2.2/"),
            valid.replace("1.2.3", "1.2.2") + &valid,
            valid.replace("_v1.2.3_", "_v1.2.2_"),
            valid.replace(".zip", ".zip.bak"),
            valid.replace(DOWNLOAD, ""),
        ] {
            write(&path, invalid)?;
            let err = build_fixture(root).expect_err("packaged stale download instructions");
            assert!(err.to_string().contains(name), "{err}");
            assert_eq!(read(root.join(ARCHIVE))?, b"previous");
            assert_eq!(read(root.join(MANIFEST))?, b"previous");
        }
        write(&path, valid)?;
    }
    build_fixture(root)?;
    Ok(())
}

#[test]
fn unusable_prompt_keeps_the_previous_release() -> Result<()> {
    let dir = fixture()?;
    let root = dir.path();
    let name = "猫の着せ替え/全動作/AIに渡す文.txt";
    write(root.join(ARCHIVE), "previous")?;
    write(root.join(MANIFEST), "previous")?;
    for invalid in [
        b"".as_slice(),
        "\u{feff}　\r\n".as_bytes(),
        b"\xff",
        b"text\0",
    ] {
        write(root.join(name), invalid)?;
        let err = build_fixture(root).expect_err("packaged unusable prompt");
        assert!(err.to_string().contains(name), "{err}");
        assert_eq!(read(root.join(ARCHIVE))?, b"previous");
        assert_eq!(read(root.join(MANIFEST))?, b"previous");
    }
    write(root.join(name), "\u{feff}見本に合わせてください。\r\n")?;
    build_fixture(root)?;
    Ok(())
}

#[test]
fn invalid_inputs_preserve_last_release() -> Result<()> {
    let dir = fixture()?;
    let root = dir.path();
    write(root.join(ARCHIVE), "previous")?;
    write(root.join(MANIFEST), "previous")?;
    for file in [
        "source/dist/mknkDesktopCats.exe",
        EXE,
        "source/VERSION",
        "VERSION.txt",
        "source/tests/validation-report.json",
        "preview/asset-report.json",
        "preview/walk-check.html",
        "preview/rest_frames/yuri_sleep.png",
        "source/tools/main.rs",
    ] {
        let path = root.join(file);
        let original = read(&path)?;
        if file.ends_with(".png") || file.ends_with(".rs") {
            fs::remove_file(&path)?
        } else {
            write(&path, "stale")?
        }
        assert!(build_fixture(root).is_err(), "{file}");
        assert_eq!(read(root.join(ARCHIVE))?, b"previous");
        assert_eq!(read(root.join(MANIFEST))?, b"previous");
        write(path, original)?;
    }
    Ok(())
}

#[cfg(windows)]
#[test]
fn locked_build_output_reports_path_and_keeps_previous_file() -> Result<()> {
    use std::os::windows::fs::OpenOptionsExt;
    let dir = tempfile::tempdir()?;
    let output = dir.path().join("sprites.rle");
    write(&output, b"previous")?;
    let reader = fs::OpenOptions::new()
        .read(true)
        .share_mode(3)
        .open(&output)?;
    let error = write(&output, b"new").unwrap_err();
    assert_eq!(read(&output)?, b"previous");
    assert!(error.to_string().contains("sprites.rle"), "{error:#}");
    assert_eq!(fs::read_dir(dir.path())?.count(), 1);
    // Release the reader exactly at the first retry, without a timing race.
    let mut staged = NamedTempFile::new_in(dir.path())?;
    staged.write_all(b"new")?;
    let mut lock = Some(reader);
    persist_with(staged.into_temp_path(), &output, |_| drop(lock.take()))?;
    assert!(lock.is_none());
    assert_eq!(read(&output)?, b"new");
    assert_eq!(fs::read_dir(dir.path())?.count(), 1);
    Ok(())
}

#[test]
fn check_and_preview_reject_changes_before_and_during_processing() -> Result<()> {
    let dir = fixture()?;
    let root = dir.path();
    let assets = asset_stamp(root)?;
    let before = inputs(root, false)?;
    let record = json!({"inputs":before, "exe":sha(EXE), "assets":assets});
    write(root.join("source").join(COMPILED), record.to_string())?;
    let build = verify_build(root)?;
    assert_eq!(build.assets, assets);
    build.ensure_current(root)?;
    let tests = root.join("source/tests/core.rs");
    let original = read(&tests)?;
    write(&tests, "edited test")?;
    assert!(build.ensure_current(root).is_err());
    write(&tests, original)?;
    build.ensure_current(root)?;
    for file in [
        "source/src/rust/motion.rs",
        "source/dist/mknkDesktopCats.exe",
        "source/build/assets/sprites.rle",
    ] {
        let path = root.join(file);
        let old = read(&path)?;
        write(&path, b"changed")?;
        assert!(verify_build(root).is_err(), "accepted stale {file}");
        assert!(
            build.ensure_current(root).is_err(),
            "missed mid-run change to {file}"
        );
        write(path, old)?;
        build.ensure_current(root)?;
    }
    Ok(())
}

#[test]
fn changed_frame_cannot_be_published_with_an_earlier_stamp() -> Result<()> {
    let dir = fixture()?;
    let root = dir.path();
    let sources = inputs(root, true)?;
    let hashes = generated(root)?;
    let frame = root.join("source/build/assets/walk/yuri_walk_08.png");
    let original = read(&frame)?;
    let report = root.join("preview/asset-report.json");
    write(&report, b"previous")?;
    let paths = [
        "preview/asset-report.json",
        "preview/walk_frames/yuri_walk_08.png",
        VIEWER,
        VIDEO,
        PREVIEW_RECORD,
    ];
    let before = paths
        .iter()
        .map(|p| read(root.join(p)))
        .collect::<Result<Vec<_>>>()?;
    // A concurrent build replaces one frame after the final check.
    write(&frame, b"new frame")?;
    let publish = || publish_preview(root, &sources, &hashes, b"html", b"video");
    let error = publish().expect_err("published an unchecked frame");
    assert!(error.to_string().contains("yuri_walk_08.png"), "{error:#}");
    for (path, previous) in paths.into_iter().zip(before) {
        assert_eq!(read(root.join(path))?, previous, "{path}");
    }
    write(frame, original)?;
    publish()?;
    assert_eq!(read(root.join(VIEWER))?, b"html");
    assert_eq!(read(root.join(VIDEO))?, b"video");
    assert_eq!(
        json_file(root.join(PREVIEW_RECORD))?["assets"],
        asset_stamp(root)?
    );
    Ok(())
}

#[cfg(windows)]
#[test]
fn locked_preview_rolls_back_changed_and_new_files() -> Result<()> {
    use std::os::windows::fs::OpenOptionsExt;
    let dir = fixture()?;
    let root = dir.path();
    let missing = root.join("preview/walk_frames/yuri_walk_01.png");
    fs::remove_file(&missing)?;
    let report = root.join("preview/asset-report.json");
    write(&report, b"previous")?;
    let viewer = read(root.join(VIEWER))?;
    let record = read(root.join(PREVIEW_RECORD))?;
    let video = root.join(VIDEO);
    let lock = fs::OpenOptions::new()
        .read(true)
        .share_mode(3)
        .open(&video)?;
    let hashes = generated(root)?;
    let update = || publish_preview(root, "inputs", &hashes, b"html", b"video");
    let error = update().unwrap_err();
    assert!(error.to_string().contains("walk-preview.mp4"), "{error:#}");
    assert_eq!(read(&report)?, b"previous");
    assert_eq!(read(root.join(VIEWER))?, viewer);
    assert_eq!(read(root.join(PREVIEW_RECORD))?, record);
    assert!(!missing.exists());
    drop(lock);
    update()?;
    assert!(missing.exists());
    assert_eq!(read(root.join(VIEWER))?, b"html");
    assert_eq!(read(video)?, b"video");
    assert_eq!(
        json_file(root.join(PREVIEW_RECORD))?["video"],
        sha(b"video")
    );
    Ok(())
}

#[test]
fn failed_validation_update_keeps_the_previous_pair() -> Result<()> {
    let dir = fixture()?;
    let root = dir.path();
    let reference = root.join(REFERENCE);
    let report = root.join(REPORT);
    let baseline = read(&reference)?;
    fs::remove_file(&report)?;
    fs::create_dir(&report)?;
    assert!(record_validation(root, b"next").is_err());
    assert_eq!(read(&reference)?, baseline);
    fs::remove_dir(&report)?;
    record_validation(root, b"next")?;
    assert_eq!(read(&reference)?, b"next");
    assert_eq!(read(&report)?, b"next");
    Ok(())
}

#[test]
fn stale_frames_templates_and_reports_are_rejected() -> Result<()> {
    let dir = fixture()?;
    let root = dir.path();
    write(root.join(ARCHIVE), "previous")?;
    write(root.join(MANIFEST), "previous")?;
    for file in [
        "preview/walk_frames/yuri_walk_01.png",
        "preview/rest_frames/onyankopon_sleep.png",
        "preview/onyankopon_walk8.png",
        "猫の着せ替え/全動作/ゆりちゃん.png",
        "猫の着せ替え/全動作/オニャンコポン.png",
        "preview/asset-report.json",
        "preview/reference-import.json",
        "preview/rest-import.json",
    ] {
        let path = root.join(file);
        let original = read(&path)?;
        write(&path, r#"{"version":"1.2.3","width":1}"#)?;
        let err = build_fixture(root).unwrap_err().to_string();
        assert!(err.contains(file), "{err}");
        assert_eq!(read(root.join(ARCHIVE))?, b"previous");
        assert_eq!(read(root.join(MANIFEST))?, b"previous");
        write(path, original)?;
    }
    Ok(())
}

#[test]
fn blocked_manifest_preserves_archive() -> Result<()> {
    let dir = fixture()?;
    let root = dir.path();
    write(root.join(ARCHIVE), "old archive")?;
    fs::create_dir(root.join(MANIFEST))?;
    assert!(build_fixture(root).is_err());
    assert_eq!(read(root.join(ARCHIVE))?, b"old archive");
    Ok(())
}

#[test]
fn reject_tool_built_in_another_checkout() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let compiled = dir.path().join("first");
    let selected = dir.path().join("second");
    fs::create_dir_all(compiled.join("tools"))?;
    fs::create_dir(&selected)?;
    check_source_dir(&compiled, &compiled)?;
    check_source_dir(&compiled, &compiled.join("tools/.."))?;
    let error = check_source_dir(&compiled, &selected).expect_err("accepted another checkout");
    assert!(error.to_string().contains("CARGO_TARGET_DIR"));
    assert!(check_source_dir(&dir.path().join("missing"), &selected).is_err());
    Ok(())
}

#[test]
fn paired_outputs_need_distinct_destinations() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let output = dir.path().join("movie.mp4");
    fs::create_dir(dir.path().join("sub"))?;
    let mut aliases = vec![output.clone(), dir.path().join("sub/../movie.mp4")];
    if cfg!(windows) {
        aliases.push(dir.path().join("MOVIE.mp4"));
    }
    for path in aliases {
        for existing in [false, true] {
            if existing {
                write(&output, b"previous")?;
            }
            let mut video = NamedTempFile::new_in(dir.path())?;
            video.write_all(b"video")?;
            let result = publish_pair(video.into_temp_path(), &output, &path, "sample");
            assert!(
                result.is_err(),
                "accepted duplicate output {}",
                path.display()
            );
            if existing {
                assert_eq!(read(&output)?, b"previous");
                fs::remove_file(&output)?;
            } else {
                assert!(!output.exists());
            }
        }
    }
    Ok(())
}

#[test]
fn failed_zip_replacement_rolls_back_manifest() -> Result<()> {
    let dir = fixture()?;
    let root = dir.path();
    let manifest = root.join(MANIFEST);
    fs::create_dir(root.join(ARCHIVE))?;
    assert!(build_fixture(root).is_err());
    assert!(!manifest.exists());
    write(&manifest, "old manifest\r\n")?;
    assert!(build_fixture(root).is_err());
    assert_eq!(read(manifest)?, b"old manifest\r\n");
    Ok(())
}

#[test]
fn stale_previews_and_inputs_cannot_replace_a_release() -> Result<()> {
    let dir = fixture()?;
    let root = dir.path();
    write(root.join(ARCHIVE), "previous")?;
    write(root.join(MANIFEST), "previous")?;
    for file in [
        "preview/walk-preview.mp4",
        "preview/walk-check.html",
        "source/src/rust/desktop/library.rs",
        "source/tests/core.rs",
        "source/art_source/walk/yuri_cycle.png",
    ] {
        let path = root.join(file);
        let original = read(&path)?;
        // Same version label and existing filename, but a different payload.
        write(&path, "<title>v1.2.3</title>stale")?;
        assert!(build_fixture(root).is_err(), "accepted stale {file}");
        assert_eq!(read(root.join(ARCHIVE))?, b"previous");
        assert_eq!(read(root.join(MANIFEST))?, b"previous");
        write(path, original)?;
    }
    build_fixture(root)?;
    Ok(())
}

#[test]
fn preview_and_check_must_use_the_same_run_atlas() -> Result<()> {
    let dir = fixture()?;
    let root = dir.path();
    let atlas = root.join("source/build/assets/yuri_run_cycle.png");
    let original = read(&atlas)?;
    write(&atlas, "different run")?;
    let changed = asset_stamp(root)?;
    fs::write(atlas, original)?;
    // Simulate previewing a second build, then restoring the checked files.
    write(
        root.join(PREVIEW_RECORD),
        preview_record(
            &inputs(root, true)?,
            &changed,
            &read(root.join(VIEWER))?,
            &read(root.join(VIDEO))?,
        ),
    )?;
    let err = build_fixture(root).unwrap_err().to_string();
    assert!(err.contains("changed since preview"), "{err}");
    assert!(!root.join(ARCHIVE).exists());
    Ok(())
}

#[test]
fn matching_but_unverified_assets_cannot_replace_a_release() -> Result<()> {
    let dir = fixture()?;
    let root = dir.path();
    write(root.join(ARCHIVE), "previous")?;
    write(root.join(MANIFEST), "previous")?;
    for (source, copy) in [
        (
            "walk/yuri_walk_08.png",
            "preview/walk_frames/yuri_walk_08.png",
        ),
        ("rest-import.json", "preview/rest-import.json"),
        (
            "onyankopon_all.png",
            "猫の着せ替え/全動作/オニャンコポン.png",
        ),
    ] {
        let built = root.join("source/build/assets").join(source);
        let path = root.join(copy);
        let original = read(&built)?;
        for p in [&built, &path] {
            write(p, "unverified")?;
        }
        assert!(build_fixture(root).is_err(), "accepted unchecked {source}");
        assert_eq!(read(root.join(ARCHIVE))?, b"previous");
        assert_eq!(read(root.join(MANIFEST))?, b"previous");
        for p in [&built, &path] {
            write(p, &original)?;
        }
    }
    build_fixture(root)?;
    Ok(())
}

// A valid JSON file may retain "PASS", the version and the same EXE hash
// even after edits to detailed results outside the old field checks.
#[test]
fn reject_edited_validation_details() -> Result<()> {
    let dir = fixture()?;
    let root = dir.path();
    let mut report = json_file(root.join(REPORT))?;
    report["premultipliedPixelsChecked"] = json!(0);
    write(root.join(REPORT), report.to_string())?;
    let err = build_fixture(root).expect_err("accepted edited validation details");
    assert!(err.to_string().contains(REPORT), "{err}");
    assert!(!root.join(ARCHIVE).exists());
    Ok(())
}

#[test]
fn reject_changed_companion_even_with_recomputed_checksums() -> Result<()> {
    let dir = fixture()?;
    let root = dir.path();
    let exe = root.join(COMPANION);
    let sums = root.join(COMPANION_LIST);
    let original = read(&exe)?;
    write(root.join(ARCHIVE), "previous")?;
    write(root.join(MANIFEST), "previous")?;
    for (binary, list) in [(true, false), (true, true), (false, true)] {
        write(
            &exe,
            if binary {
                b"changed"
            } else {
                original.as_slice()
            },
        )?;
        if list {
            write(&sums, format!("{}  mknkKotaroChako.exe\n", sha(b"changed")))?;
        }
        assert!(
            build_fixture(root).is_err(),
            "accepted companion change {binary} / {list}"
        );
        assert_eq!(read(root.join(ARCHIVE))?, b"previous");
        assert_eq!(read(root.join(MANIFEST))?, b"previous");
    }
    Ok(())
}
