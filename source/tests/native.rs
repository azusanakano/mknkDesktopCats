//! Use the Windows codecs, INI APIs and popup menus, only inside a temporary profile.
use super::*;
use std::fs;

#[cfg_attr(target_env = "msvc", link(name = "gdiplus"))]
#[cfg_attr(target_env = "msvc", link(name = "winhttp"))]
#[link(name = "gdi32")]
#[link(name = "bcrypt")]
#[cfg_attr(target_env = "msvc", link(name = "shlwapi"))]
#[link(name = "comdlg32")]
#[link(name = "user32")]
#[link(name = "shell32")]
unsafe extern "system" {
    fn GetProcessHeap() -> Handle;
    fn GetSubMenu(h: Handle, i: i32) -> Handle;
    fn GetMenuItemCount(h: Handle) -> i32;
    fn GetMenuItemID(h: Handle, i: i32) -> u32;
    fn GetMenuStringW(h: Handle, i: u32, text: *mut u16, max: i32, flags: u32) -> i32;
}
fn menu() {
    unsafe {
        let parent = CreatePopupMenu();
        assert_ne!(parent, 0);
        library_menu(parent);
        let lib = GetSubMenu(parent, 0);
        assert_eq!(GetMenuItemCount(lib), 7);
        for i in 0..2 {
            let save = GetSubMenu(lib, i);
            let load = GetSubMenu(lib, i + 3);
            assert_eq!((GetMenuItemCount(save), GetMenuItemCount(load)), (12, 3));
            assert_eq!(
                (GetMenuItemID(save, 11), GetMenuItemID(load, 2)),
                (1411 + i as u32 * 12, 1435 + i as u32 * 12)
            );
            let mut text = [0; 128];
            let n = GetMenuStringW(load, 0, text.as_mut_ptr(), 128, 0x400);
            assert!(n > 0);
            assert_eq!(String::from_utf16_lossy(&text[..n as usize]), "1　麦&&空🐾");
        }
        assert_eq!(GetMenuItemID(GetSubMenu(lib, 6), 2), 1459);
        assert_ne!(DestroyMenu(parent), 0);
    }
}

fn computer_menu() {
    unsafe {
        for (cat, base) in [1100, 1120].into_iter().enumerate() {
            let choices = actions(cat);
            let index = crate::behavior::COMPUTER;
            assert_eq!(GetMenuItemID(choices, index), base + index as u32);
            let mut text = [0; 64];
            let n = GetMenuStringW(choices, index as u32, text.as_mut_ptr(), 64, 0x400);
            assert_eq!(
                String::from_utf16_lossy(&text[..n as usize]),
                "パソコンを操作する（ネズミと一緒）"
            );
            assert_ne!(DestroyMenu(choices), 0);
        }
    }
}

fn pixels(block: &Block, count: usize) -> &[u8] {
    unsafe { std::slice::from_raw_parts(block.ptr, count * FRAME_BYTES) }
}

// Simulate a restore both before publishing an inactive PNG and while
// committing its INI selector. Neither step may silently mix the two saves.
fn concurrent_png_restore(dir: &std::path::Path) {
    let dest = dir.join("inactive.png");
    let original = fs::read("build/assets/yuri_walk8.png").unwrap();
    let restored = fs::read("build/assets/yuri_all.png").unwrap();
    let selected = fs::read("build/assets/onyankopon_walk8.png").unwrap();
    fs::write(&dest, &original).unwrap();
    let mut published = false;
    let accepted = stage_image(
        DIRECTORY.get().as_ptr(),
        path(&dest).as_ptr(),
        &selected,
        |temp, raw| {
            assert!(png::write_staged(temp, raw));
            fs::write(&dest, &restored).unwrap();
            true
        },
        || {
            published = true;
            true
        },
    );
    assert!(!accepted, "overwrote a restored PNG");
    assert!(
        !published,
        "committed the selector after a conflicting restore"
    );
    assert!(fs::read(&dest).unwrap() == restored);
    let mut write_error = None;
    let saved = png::load(
        w!("build\\assets\\onyankopon_walk8.png"),
        DIRECTORY.get().as_ptr(),
        path(&dest).as_ptr(),
        None,
        || {
            write_error = fs::write(&dest, &restored)
                .err()
                .and_then(|e| e.raw_os_error());
            true
        },
    );
    assert!(saved.is_ok());
    assert_eq!(
        write_error,
        Some(32),
        "PNG must be read-only during selector commit"
    );
    assert!(
        fs::read(&dest).unwrap() == selected,
        "published a different image"
    );
    fs::remove_file(&dest).unwrap();
}

fn blocked_png_restore(dir: &std::path::Path) {
    use std::os::windows::fs::OpenOptionsExt;
    let original = dir.join("existing.png");
    let input = "build/assets/yuri_walk8.png";
    fs::copy(input, &original).unwrap();
    let mut reader = None;
    let result = png::load(
        w!("build\\assets\\onyankopon_walk8.png"),
        DIRECTORY.get().as_ptr(),
        path(&original).as_ptr(),
        None,
        || {
            // Simulate another program opening the new PNG before the INI fails.
            reader = Some(
                fs::OpenOptions::new()
                    .read(true)
                    .share_mode(3)
                    .open(&original)
                    .unwrap(),
            );
            false
        },
    );
    assert_eq!(result.err(), Some(SAVE_ERROR));
    drop(reader);
    let backups: Vec<_> = fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|p| p.extension().is_some_and(|s| s.eq_ignore_ascii_case("tmp")))
        .collect();
    assert_eq!(backups.len(), 1);
    assert_eq!(fs::read(&backups[0]).unwrap(), fs::read(input).unwrap());
    fs::remove_file(&backups[0]).unwrap();
    fs::remove_file(original).unwrap();
}

fn codec(dir: &std::path::Path) {
    let blob = fs::read("build/assets/sprites.rle").unwrap();
    let mut expected = vec![0; COUNT * FRAME_BYTES];
    Sprites::parse(&blob)
        .unwrap()
        .decode_all(&mut expected)
        .unwrap();
    let saved = dir.join("saved.png");
    fs::write(&saved, []).unwrap();
    let path = path(&saved);
    let open = |src, folder, dest| {
        png::load(src, folder, dest, None, || true).map(|image| (image.count, image.pixels))
    };
    assert_eq!(open(path.as_ptr(), null(), null()).err(), Some(READ_ERROR));
    for (i, file) in [
        w!("build\\assets\\yuri_all.png"),
        w!("build\\assets\\onyankopon_all.png"),
    ]
    .into_iter()
    .enumerate()
    {
        let (n, block) = open(file, DIRECTORY.get().as_ptr(), path.as_ptr()).unwrap();
        assert_eq!(n, 31);
        let raw = pixels(&block, 31);
        assert!(
            raw[..15 * FRAME_BYTES] == expected[i * 15 * FRAME_BYTES..(i + 1) * 15 * FRAME_BYTES]
        );
        assert!(
            raw[15 * FRAME_BYTES..]
                == expected[(30 + i * 16) * FRAME_BYTES..(46 + i * 16) * FRAME_BYTES]
        );
        assert_eq!(
            open(
                w!("build\\assets\\sprites.rle"),
                DIRECTORY.get().as_ptr(),
                path.as_ptr()
            )
            .err(),
            Some(READ_ERROR)
        );
        assert_eq!(
            open(
                w!("build\\assets\\yuri_walk8.png"),
                w!("build\\assets\\sprites.rle\\bad"),
                path.as_ptr()
            )
            .err(),
            Some(SAVE_ERROR)
        );
        let (n, again) = open(path.as_ptr(), null(), null()).unwrap();
        assert_eq!(n, 31);
        assert!(raw == pixels(&again, 31));
    }
    let (n, walk) = open(w!("build\\assets\\onyankopon_walk8.png"), null(), null()).unwrap();
    assert_eq!(n, 8);
    assert!(pixels(&walk, 8) == &expected[15 * FRAME_BYTES..23 * FRAME_BYTES]);
    let (n, sit) = open(w!("build\\assets\\rest\\yuri_sit.png"), null(), null()).unwrap();
    assert_eq!(n, 1);
    assert_eq!(
        pixels(&sit, 1)
            .chunks_exact(4)
            .rposition(|p| p[3] >= 20)
            .unwrap()
            / SIDE
            + 1,
        349
    );
    fs::remove_file(saved).unwrap();
    assert_eq!(open(path.as_ptr(), null(), null()).err(), Some(MISSING));
}

// The 8-pose and 31-pose sheets begin with the exact same walk cycle.
fn gallery_sheet_change(dir: &std::path::Path) {
    let file = dir.join("saved-cat1-b.png");
    let decoded = png::open(path(&file).as_ptr()).unwrap();
    assert_eq!(decoded.count, 8);
    let snapshot = Some(Snapshot::Png(decoded.id));
    drop(decoded);
    let ini = dir.join("settings.ini");
    let before = fs::read(&ini).unwrap();
    let old = dir.join("custom-cat2-b.png");
    let live = fs::read(&old).unwrap();
    fs::copy("build/assets/yuri_all.png", &file).unwrap();
    assert_eq!(select(1, 0, snapshot), IMAGE_CHANGED);
    assert_eq!(fs::read(&ini).unwrap(), before);
    assert_eq!(fs::read(&old).unwrap(), live);
    assert!(!dir.join("custom-cat2.png").exists());
    assert_eq!(counts(), [0, 1]);
    assert_eq!(name(1), "ミケ");
    fs::copy("build/assets/yuri_walk8.png", file).unwrap();
    assert_eq!(select(1, 0, snapshot), OK);
}

// Two transparent 64x64 PNGs. Only red at (31,31) changes from 0 to 1.
// With alpha 64 both colors round to zero in the display buffer.
fn save_before_color_rounding(dir: &std::path::Path) {
    use base64::{Engine, engine::general_purpose::STANDARD};
    let original = STANDARD.decode("iVBORw0KGgoAAAANSUhEUgAAAEAAAABACAYAAACqaXHeAAAACXBIWXMAAAPoAAAD6AG1e1JrAAAAOUlEQVR42u3QMQ0AAAjAMKQhBelIwQEXfG0yA4sAAAAAAAAA+FCdawYYYIABBhhgAAAAAAAAAMClAcz0YAEO5RYyAAAAAElFTkSuQmCC").unwrap();
    let changed = STANDARD.decode("iVBORw0KGgoAAAANSUhEUgAAAEAAAABACAYAAACqaXHeAAAACXBIWXMAAAPoAAAD6AG1e1JrAAAAQElEQVR42u3SQQ0AMAgEQeoMKZVeKXXAj/BgJjkDm4sAAAAAAAAA6HBflhNAgD0BjgcIIIAA6wIAAAAAAAAAEz7tmGACe2zbHAAAAABJRU5ErkJggg==").unwrap();
    let input = dir.join("input.png");
    let live = dir.join("custom-cat1-b.png");
    let ini = dir.join("settings.ini");
    fs::write(&input, &original).unwrap();
    assert_eq!(set_image(0, path(&input).as_ptr()), OK);
    assert_eq!(save_slot(11, 1), OK);
    let before = fs::read(&ini).unwrap();
    for restored in [false, true] {
        if restored {
            restart();
        }
        fs::write(&live, &changed).unwrap();
        assert_eq!(save_slot(11, 0), IMAGE_CHANGED);
        assert_eq!(fs::read(&ini).unwrap(), before);
        assert_eq!(LIBRARY[11].get().source.file, 0);
        assert!(!dir.join("saved-cat12-b.png").exists());
        fs::write(&live, &original).unwrap();
    }
    assert_eq!(save_slot(11, 0), OK);
    assert_eq!(fs::read(dir.join("saved-cat12-b.png")).unwrap(), original);
    assert_eq!(delete(11), OK);
    assert_eq!(set_image(0, null()), OK);
    fs::remove_file(input).unwrap();
}

// If settings.ini cannot be read on startup, the occupied slot must never
// be offered as empty. Trying to fill it could erase its active PNG.
fn locked_start(dir: &std::path::Path) {
    use std::os::windows::fs::OpenOptionsExt;
    let settings = dir.join("settings.ini");
    let saved = dir.join("saved-cat1-b.png");
    let before = fs::read(&settings).unwrap();
    let image = fs::read(&saved).unwrap();
    free_sprites();
    let lock = fs::OpenOptions::new()
        .read(true)
        .share_mode(0)
        .open(&settings)
        .unwrap();
    // Failure must stop startup before any defaults can replace live data.
    assert_eq!(load_profile(), Err(32));
    assert_eq!(LIBRARY[0].get().source.file, 2);
    assert_eq!(SETTINGS.get().speed, 2);
    assert_eq!(name(0), "麦&空🐾");
    drop(lock);
    assert_eq!(fs::read(&settings).unwrap(), before);
    assert!(
        fs::read(&saved).is_ok_and(|v| v == image),
        "a failed save deleted the occupied slot's active PNG"
    );
    assert_eq!(load_profile(), Ok([OK, OK]));
    assert_eq!(counts(), [8, 0]);
    assert_eq!(LIBRARY[0].get().source.file, 2);
    assert_eq!(name(0), "麦&空🐾");
}

// A damaged selector cannot tell us which PNG was in use. If the INI
// replacement fails, both the old image and the damaged record must survive.
fn failed_slot_recovery(dir: &std::path::Path) {
    use std::os::windows::fs::OpenOptionsExt;
    let settings = dir.join("settings.ini");
    let saved = dir.join("saved-cat3-b.png");
    let other = dir.join("saved-cat3.png");
    fs::copy("build/assets/yuri_walk8.png", &saved).unwrap();
    ini(w!("saved-cats"), w!("3"), w!("broken"));
    load_library();
    assert_eq!(select(0, 2, None), READ_ERROR);
    let before = fs::read(&settings).unwrap();
    let original = fs::read(&saved).unwrap();
    let reader = fs::OpenOptions::new()
        .read(true)
        .share_mode(3)
        .open(&settings)
        .unwrap();
    assert_eq!(save_slot(2, 1), SAVE_ERROR);
    drop(reader);
    assert_eq!(fs::read(&settings).unwrap(), before);
    assert!(
        fs::read(&saved).is_ok_and(|bytes| bytes == original),
        "lost the previous PNG"
    );
    assert!(!other.exists());
    assert_eq!(select(0, 2, None), READ_ERROR);
    assert_eq!(save_slot(2, 1), OK);
    restart();
    assert_eq!(
        fs::read(&saved).unwrap(),
        fs::read("build/assets/rest/onyankopon_sit.png").unwrap()
    );
    assert_eq!(delete(2), OK);
}

// The menu still shows the slots loaded at startup. Restore a different
// INI and PNG without relaunching, then try the original menu operations.
fn changed_slot(dir: &std::path::Path) {
    let ini = dir.join("settings.ini");
    let image = dir.join("saved-cat9-b.png");
    let other = dir.join("saved-cat9.png");
    let slot = 8;
    let external = |name, file| {
        let data = Saved {
            name: Name::from(name),
            source: Source { origin: 0, file },
        };
        assert!(write_record(
            &PROFILE.get(),
            w!("saved-cats"),
            w!("9"),
            &data
        ));
    };
    assert!(LIBRARY[slot].get().name.empty());
    fs::copy("build/assets/yuri_walk8.png", &image).unwrap();
    let pixels = fs::read(&image).unwrap();
    external(wide!("空"), 2);
    let before = fs::read(&ini).unwrap();
    let result = save_slot(slot, 1);
    assert!(
        fs::read(&image).is_ok_and(|b| b == pixels),
        "overwrote a newly occupied slot"
    );
    assert_eq!(fs::read(&ini).unwrap(), before);
    assert_eq!(result, SLOT_CHANGED);
    assert!(LIBRARY[slot].get().name.empty());
    // An unrelated slot can still be saved and removed.
    assert_eq!(save_slot(7, 0), OK);
    assert_eq!(delete(7), OK);
    assert_eq!(fs::read(&image).unwrap(), pixels);
    load_library();
    assert_eq!(LIBRARY[slot].get().name, Name::from(wide!("空")));

    // A temporary lock must keep the usual save error.
    let before = fs::read(&ini).unwrap();
    {
        use std::os::windows::fs::OpenOptionsExt;
        let _lock = fs::OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(&ini)
            .unwrap();
        assert_eq!(delete(slot), SAVE_ERROR);
    }
    assert_eq!(fs::read(&ini).unwrap(), before);
    assert_eq!(fs::read(&image).unwrap(), pixels);

    // A changed name alone must invalidate both kinds of selection and
    // deletion, even if the whole PNG still matches the gallery preview.
    let snapshot = Snapshot::Png(png::open(path(&image).as_ptr()).unwrap().id);
    external(wide!("星"), 2);
    let before = fs::read(&ini).unwrap();
    for choice in [None, Some(snapshot)] {
        assert_eq!(select(0, slot, choice), result);
    }
    assert_eq!(delete(slot), result);
    assert_eq!(save_slot(slot, 0), result);
    assert_eq!(fs::read(&ini).unwrap(), before);
    assert_eq!(counts(), [0, 1]);
    assert_eq!(name(0), "後から変更");
    assert_eq!(LIBRARY[slot].get().name, Name::from(wide!("空")));

    // The same name can also point at another file.
    fs::copy("build/assets/onyankopon_walk8.png", &other).unwrap();
    let replacement = fs::read(&other).unwrap();
    external(wide!("空"), 1);
    let before = fs::read(&ini).unwrap();
    assert_eq!(save_slot(slot, 1), result);
    assert_eq!(delete(slot), result);
    assert_eq!(fs::read(&ini).unwrap(), before);
    assert_eq!(fs::read(&image).unwrap(), pixels);
    assert_eq!(fs::read(&other).unwrap(), replacement);
    restart();
    assert_eq!(LIBRARY[slot].get().source.file, 1);
    assert_eq!(delete(slot), OK);
    assert!(!other.exists());
    assert_eq!(fs::read(&image).unwrap(), pixels);
    fs::remove_file(image).unwrap();
}

fn restart() {
    free_sprites();
    assert_eq!(load_profile(), Ok([OK, OK]));
}
fn path(p: &std::path::Path) -> Path {
    let units: Vec<_> = p.to_str().unwrap().encode_utf16().collect();
    assert!(units.len() < 260);
    Path::from(&units)
}
fn name(cat: usize) -> String {
    String::from_utf16_lossy(current(cat).units())
}
fn counts() -> [i32; 2] {
    IMAGES.each_ref().map(|p| p.get().count)
}
fn ini(section: W, key: W, v: W) {
    assert_ne!(
        unsafe { WritePrivateProfileStringW(section, key, v, PROFILE.get().as_ptr()) },
        0
    )
}

// The profile parent may be unavailable on the first attempt at login.
// Retry must create the app directory once the parent becomes available.
fn profile_directory_retry(dir: &std::path::Path) {
    let parent = dir.join("offline");
    let folder = parent.join("mknkDesktopCats");
    DIRECTORY.set(Wide::from(path(&folder).units()));
    PROFILE.set(path(&folder.join("settings.ini")));
    assert!(load_profile().is_err());
    fs::create_dir(&parent).unwrap();
    assert_eq!(load_profile(), Ok([OK, OK]));
    assert!(folder.is_dir());
    fs::remove_dir(folder).unwrap();
    fs::remove_dir(parent).unwrap();
}

fn thin_png_roundtrip(dir: &std::path::Path) {
    // A 400 x 64 transparent PNG with just one opaque row, at y=32.
    use base64::{Engine, engine::general_purpose::STANDARD};
    let input = dir.join("thin.png");
    let png = STANDARD.decode("iVBORw0KGgoAAAANSUhEUgAAAZAAAABACAYAAAA09iFXAAAAAXNSR0IArs4c6QAAAARnQU1BAACxjwv8YQUAAAAJcEhZcwAADsMAAA7DAcdvqGQAAACASURBVHhe7cOxCQAACAOw/v+0/lAQHBJIAgAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA/jaoWAQAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAALi2bdI6AdORuTwAAAABJRU5ErkJggg==").unwrap();
    fs::write(&input, &png).unwrap();
    assert_eq!(set_image(0, path(&input).as_ptr()), OK);
    assert_eq!(fs::read(dir.join("custom-cat1-b.png")).unwrap(), png);
    assert!(matches!(
        read_record::<Name>(&PROFILE.get(), SECTION, w!("cat1-name")),
        Ok(None)
    ));
    restart();
    assert_eq!(counts(), [1, 0]);
    let image = IMAGES[0].get();
    // One decoded frame is live until the reset below.
    let src =
        unsafe { std::slice::from_raw_parts(image.frame(0).cast::<gesture::Pixel>(), SIDE * SIDE) };
    for side in SIZES {
        for left in [false, true] {
            let mut visible = 0;
            gesture::render(src, side as usize, left, false, 0, |_, pixel| {
                visible += usize::from(pixel[3] >= crate::cat_image::VISIBLE_ALPHA)
            });
            assert!(visible > 0, "lost thin PNG at {side}px, left={left}");
        }
    }
    assert_eq!(set_image(0, null()), OK);
    fs::remove_file(input).unwrap();
}

fn changed_live_cat(dir: &std::path::Path) {
    // Restore a name behind a running copy, then request an image-only reset.
    let profile = PROFILE.get();
    let ini = dir.join("settings.ini");
    let old_name = Name::from(wide!("表示中"));
    let restored = Name::from(wide!("復元後"));
    assert_eq!(rename(0, old_name.units()), OK);
    assert_eq!(set_image(0, w!("build\\assets\\yuri_walk8.png")), OK);
    assert_eq!(save_slot(7, 1), OK);
    let a = dir.join("custom-cat1.png");
    let b = dir.join("custom-cat1-b.png");
    let previous = fs::read(&b).unwrap();
    assert!(write_record(&profile, SECTION, w!("cat1-name"), &restored));
    let before = fs::read(&ini).unwrap();
    assert_eq!(set_image(0, null()), LIVE_CHANGED);
    assert_eq!(rename(0, wide!("別の名前")), LIVE_CHANGED);
    assert_eq!(fs::read(&ini).unwrap(), before);
    assert_eq!(fs::read(&b).unwrap(), previous);
    assert_eq!(name(0), "表示中");
    assert_eq!(counts(), [8, 0]);

    // Restore only the selector. Neither of the two managed copies may be touched.
    assert!(write_record(&profile, SECTION, w!("cat1-name"), &old_name));
    fs::copy("build/assets/onyankopon_walk8.png", &a).unwrap();
    let fresh = Source { origin: 1, file: 1 };
    assert!(write_record(&profile, SECTION, w!("cat1-image"), &fresh));
    let first = fs::read(&a).unwrap();
    let before = fs::read(&ini).unwrap();
    assert_eq!(
        set_image(0, w!("build\\assets\\rest\\yuri_sit.png")),
        LIVE_CHANGED
    );
    assert_eq!(select(0, 7, None), LIVE_CHANGED);
    assert_eq!(fs::read(&ini).unwrap(), before);
    assert_eq!(fs::read(&a).unwrap(), first);
    assert_eq!(fs::read(&b).unwrap(), previous);
    assert_eq!(IMAGES[0].get().source.file, 2);
    assert_eq!(rename(1, wide!("別の猫")), OK);
    restart();
    assert_eq!(IMAGES[0].get().source.file, 1);
    assert_eq!(name(1), "別の猫");
    assert_eq!(set_image(0, null()), OK);
    restart();
    assert_eq!(name(0), "表示中");
    assert_eq!(counts(), [0, 0]);
    assert_eq!(delete(7), OK);
    fs::remove_file(b).unwrap();
}

// Exercise the whole sequence in one test, on the same thread as the app globals.
#[test]
fn windows_png_library_migration_and_recovery() {
    let scratch = tempfile::tempdir_in(std::env::current_dir().unwrap().join("build")).unwrap();
    let dir = scratch.path();
    let settings = dir.join("settings.ini");
    HEAP.set(unsafe { GetProcessHeap() });
    profile_directory_retry(dir);
    DIRECTORY.set(Wide::from(path(dir).units()));
    PROFILE.set(path(&settings));
    assert_eq!(load_profile(), Ok([OK, OK]));
    assert!(!settings.exists());
    computer_menu();
    codec(dir);
    blocked_png_restore(dir);
    concurrent_png_restore(dir);
    ini(w!("other"), w!("keep"), w!("42"));
    load_settings();
    let s = SETTINGS.get();
    assert_eq!(
        (s.size, s.speed, s.auto_hide, s.visible, s.positions[0].x),
        (1, 1, 1, [1, 1], -30000)
    );
    ini(SECTION, w!("speed"), w!("9"));
    ini(SECTION, w!("yuri-x"), w!("-202"));
    load_settings();
    assert_eq!(
        (SETTINGS.get().speed, SETTINGS.get().positions[0].x),
        (2, -202)
    );
    let old = dir.join("custom-cat1.png");
    fs::copy("build/assets/yuri_walk8.png", &old).unwrap();
    assert_eq!(rename(0, wide!("麦&空🐾")), OK);
    restart();
    assert_eq!(counts(), [8, 0]);
    assert_eq!(save_slot(0, 0), OK);
    assert_eq!(save_slot(11, 1), OK);
    locked_start(dir);
    fs::copy("build/assets/onyankopon_walk8.png", &old).unwrap();
    assert_eq!(save_slot(11, 0), IMAGE_CHANGED);
    assert_eq!(set_image(0, null()), OK);
    // Deny replacement while keeping the INI readable for CopyFileW.
    let before = fs::read(&settings).unwrap();
    {
        use std::os::windows::fs::OpenOptionsExt;
        let _reader = fs::OpenOptions::new()
            .read(true)
            .share_mode(1 | 2)
            .open(&settings)
            .unwrap();
        assert_eq!(rename(0, wide!("後から変更")), MISSING);
        assert_eq!(name(0), "麦&空🐾");
        assert_eq!(fs::read(&settings).unwrap(), before);
    }
    assert_eq!(rename(0, wide!("後から変更")), OK);
    load_live_records();
    assert_eq!(name(0), "後から変更");
    assert_eq!(
        set_image(1, w!("build\\assets\\rest\\onyankopon_sit.png")),
        OK
    );
    assert_eq!(rename(1, wide!("ミケ")), OK);
    failed_slot_recovery(dir);
    assert_eq!(save_slot(1, 1), OK);
    restart();
    menu();
    changed_slot(dir);
    assert_eq!(select(0, 11, None), OK);
    assert_eq!(IMAGES[0].get().source.origin, 1);
    assert_eq!(name(0), "オニャンコポン");
    gallery_sheet_change(dir);
    assert_eq!(IMAGES[1].get().source.origin, 0);
    assert_eq!(name(1), "麦&空🐾");
    let writable = settings.metadata().unwrap().permissions();
    let mut perms = writable.clone();
    perms.set_readonly(true);
    fs::set_permissions(&settings, perms).unwrap();
    for result in [select(1, 1, None), save_slot(1, 1), delete(0)] {
        assert_eq!(result, SAVE_ERROR)
    }
    assert_eq!(counts(), [0, 8]);
    assert_eq!(name(1), "麦&空🐾");
    fs::set_permissions(&settings, writable).unwrap();
    restart();
    assert_eq!(IMAGES[0].get().source.origin, 1);
    assert_eq!(counts(), [0, 8]);
    assert_eq!(name(1), "麦&空🐾");
    // Switching from a built-in cat to a saved single image also ends the mouse gesture.
    assert!(dispatch(1113));
    assert_eq!(select(0, 1, None), OK);
    assert_eq!(PETS[0].get().motion.behavior.state, crate::behavior::WALK);
    assert!(!dispatch(1113));
    unsafe {
        let choices = actions(0);
        assert_eq!(GetMenuItemCount(choices), 13);
        assert_eq!(GetMenuItemID(choices, 12), 1112);
        assert_ne!(DestroyMenu(choices), 0);
    }
    assert_eq!(name(0), "ミケ");
    assert_eq!(save_slot(0, 0), OK);
    assert_eq!(select(0, 0, None), OK);
    assert_eq!(counts(), [1, 8]);
    let saved = dir.join(if LIBRARY[0].get().source.file == 2 {
        "saved-cat1-b.png"
    } else {
        "saved-cat1.png"
    });
    fs::copy("build/assets/sprites.rle", &saved).unwrap();
    assert_eq!(select(1, 0, None), READ_ERROR);
    fs::remove_file(&saved).unwrap();
    assert!(select(1, 0, None) <= 0);
    assert_eq!(counts(), [1, 8]);
    assert_eq!(name(1), "麦&空🐾");
    for i in [0, 1, 11] {
        assert_eq!(delete(i), OK)
    }
    restart();
    assert!(LIBRARY.iter().all(|item| item.get().name.empty()));
    assert_eq!(counts(), [1, 8]);
    assert_eq!(name(0), "ミケ");
    assert_eq!(name(1), "麦&空🐾");
    assert_eq!(save_slot(0, 0), OK);
    assert_eq!(set_image(0, w!("build\\assets\\yuri_all.png")), OK);
    assert_eq!(rename(0, wide!("全動作の猫")), OK);
    assert_eq!(save_slot(11, 0), OK);
    let snapshot = || {
        fs::read_dir(dir)
            .unwrap()
            .map(|entry| {
                let file = entry.unwrap().path();
                (file.clone(), fs::read(file).unwrap())
            })
            .collect::<std::collections::BTreeMap<_, _>>()
    };
    let before = snapshot();
    restart();
    assert_eq!(snapshot(), before);
    assert_eq!(counts(), [31, 8]);
    assert_eq!(name(0), "全動作の猫");
    assert_eq!(select(0, 0, None), OK);
    assert_eq!(counts(), [1, 8]);
    assert_eq!(select(0, 11, None), OK);
    assert_eq!(counts(), [31, 8]);
    assert_eq!(delete(11), OK);
    assert_eq!(delete(0), OK);
    for i in 0..2 {
        assert_eq!(set_image(i, null()), OK)
    }
    assert_eq!(
        unsafe { GetPrivateProfileIntW(w!("other"), w!("keep"), 0, PROFILE.get().as_ptr()) },
        42
    );
    for value in [w!("broken"), w!("?")] {
        ini(w!("saved-cats"), w!("12"), value);
        load_library();
        assert!(!LIBRARY[11].get().name.empty());
        assert_eq!(select(0, 11, None), READ_ERROR);
    }
    assert_eq!(delete(11), OK);
    save_before_color_rounding(dir);
    ini(SECTION, w!("cat1-image"), w!("broken"));
    load_live_records();
    assert_eq!(restore(0), READ_ERROR);
    free_sprites();
    fs::remove_file(&settings).unwrap();
    assert_eq!(fs::read_dir(dir).unwrap().count(), 0);
    restart();
    thin_png_roundtrip(dir);
    changed_live_cat(dir);
    restored_during_save(dir);
    free_sprites();
}

// Restore a different, equally long INI after the copy has been made.
fn restored_during_save(dir: &std::path::Path) {
    let path = dir.join("settings.ini");
    let original = fs::read(&path).unwrap();
    ini(w!("other"), w!("keep"), w!("41"));
    let accepted = commit(|temp| {
        let ok = unsafe {
            WritePrivateProfileStringW(SECTION, w!("speed"), w!("1"), temp.as_ptr()) != 0
        };
        assert!(ok);
        ini(w!("other"), w!("keep"), w!("42"));
        true
    });
    assert!(!accepted, "committed an outdated settings.ini");
    assert_eq!(
        unsafe { GetPrivateProfileIntW(w!("other"), w!("keep"), 0, PROFILE.get().as_ptr()) },
        42
    );
    fs::write(&path, original).unwrap();
}
