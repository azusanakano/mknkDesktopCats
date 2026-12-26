//! Render on mock bitmaps with identifiable frames, real poses and both directions.
use super::*;
fn heart(side: usize) {
    let mut pixels = vec![[0; 4]; side * side];
    crate::heart::draw(&mut pixels, side);
    let scale = if side == 288 { 2 } else { 1 };
    let width = 17 * scale;
    let mut last = 0;
    for y in 0..13 * scale {
        let start = (8 + y) * side + side / 2 - width / 2;
        let row = &pixels[start..start + width];
        assert!(row.iter().eq(row.iter().rev()));
        let mut previous = false;
        let (mut painted, mut spans) = (0, 0);
        for p in row {
            let on = p[3] != 0;
            if on {
                painted += 1;
                if !previous {
                    spans += 1
                }
            }
            previous = on;
        }
        assert_eq!(spans, if y < 3 * scale { 2 } else { 1 });
        if y == 4 * scale {
            assert_eq!(painted, width)
        }
        if y >= 5 * scale && y % scale == 0 {
            assert!(painted < last)
        }
        last = painted;
    }
    assert_eq!(last, scale);
}
fn uploads() -> (usize, usize) {
    sim(|s| (s.uploads, s.moves))
}
fn check_cache(pet: &Window) {
    let p = pet.get();
    let side = p.surface.side as usize;
    assert!(!p.cache.is_null());
    for index in 0..62 {
        let frame = IMAGES[p.id as usize].get().frame(index % 31);
        let raw = unsafe { std::slice::from_raw_parts(frame.cast::<[u8; 4]>(), SIDE * SIDE) };
        let scaled = unsafe {
            std::slice::from_raw_parts(
                p.cache.cast::<[u8; 4]>().add(index * side * side),
                side * side,
            )
        };
        for (i, pixel) in scaled.iter().enumerate() {
            let x = (i % side) * SIDE / side;
            let y = (i / side) * SIDE / side;
            assert_eq!(
                *pixel,
                raw[y * SIDE + if index < 31 { x } else { SIDE - 1 - x }]
            );
        }
    }
}
fn picture(p: &Window) -> Vec<u8> {
    unsafe { std::slice::from_raw_parts(p.get().surface.pixels, (size() * size() * 4) as usize) }
        .to_vec()
}
fn hit_after_upload_failure() {
    let pet = &PETS[0];
    let hwnd = pet.get().hwnd;
    let left = -370;
    let top = -60;
    let probe = |x: i32, y: i32| {
        let lp = u32::from((left + x) as u16) | (u32::from((top + y) as u16) << 16);
        pet_proc(hwnd, 0x84, 0, lp as isize)
    };
    pet.edit(|p| {
        p.motion.x = left;
        p.motion.base_y = top;
        p.motion.love_ticks = 0;
    });
    let x = size() / 2;
    begin(pet, SIT);
    render(pet);
    assert_eq!(probe(x, x), 1);
    for (px, py) in [(0, 0), (-1, x), (x, -1), (size(), x), (x, size())] {
        assert_eq!(probe(px, py), -1);
    }
    fail("rect", 1);
    assert_eq!(probe(x, x), 1);

    // The heart toggles an otherwise clear pixel. The shell still shows
    // the previous frame until a new bitmap has been accepted.
    for (ticks, old, new) in [(70, -1, 1), (0, 1, -1)] {
        assert_eq!(probe(x, 12), old);
        let (uploads_before, moves) = uploads();
        pet.edit(|p| p.motion.love_ticks = ticks);
        fail("upload", 1);
        render(pet);
        assert_eq!(uploads(), (uploads_before, moves));
        assert_eq!(probe(x, 12), old, "used pixels from an unpublished frame");
        SETTINGS.edit(|s| s.through = 1);
        assert_eq!(probe(x, x), -1);
        SETTINGS.edit(|s| s.through = 0);
        render(pet);
        render(pet);
        assert_eq!(probe(x, 12), new);
        assert_eq!(uploads(), (uploads_before + 1, moves));
    }

    // A new DIB has no initialized pixels yet. Even after an upload
    // failure the old layer and its original dimensions are still valid.
    assert!(resize(0));
    assert_eq!(probe(x, x), 1);
    fail("upload", 1);
    render(pet);
    assert_eq!(pet.get().presented_side, 224);
    assert_eq!(probe(x, x), 1);
    render(pet);
    assert_eq!(pet.get().presented_side, 176);
    assert!(resize(1));
}

fn moving(p: &Window, cat: usize) {
    for direction in [-1, 1] {
        for speed in 0..3 {
            SETTINGS.edit(|s| s.speed = speed);
            for state in [WALK, RUN] {
                p.edit(|p| {
                    p.motion.direction = direction;
                    p.motion.x = 300;
                    p.motion.gait = gait::Gait::default();
                    p.motion.love_ticks = 0
                });
                begin(p, state);
                walk(p, 0);
                render(p);
                let run = state == RUN || speed == 2;
                let (slots, first, stride) = if run {
                    (16, 15, 144)
                } else {
                    (8, 0, [48, 112][cat])
                };
                let period = 2400 / (speed + 1) / if state == RUN { 2 } else { 1 };
                for ms in 1..=period {
                    let prev = p.get().frame;
                    let x = p.get().motion.x;
                    let (up, moves) = uploads();
                    walk(p, 1);
                    render(p);
                    let slot = ms * slots / period % slots;
                    assert_eq!(p.get().frame, first + slot);
                    assert_eq!(
                        uploads(),
                        (
                            up + usize::from(prev != first + slot),
                            moves + usize::from(prev == first + slot && p.get().motion.x != x)
                        )
                    );
                }
                let m = p.get().motion;
                assert_eq!(
                    (m.gait.slot, m.gait.phase, m.x),
                    (0, 0, 300 + direction * (stride * size() / 256))
                );
                if run {
                    walk(p, 250);
                    render(p);
                    assert_eq!(p.get().frame, 16);
                    assert!((p.get().motion.x - m.x) * direction <= 144 * size() / 4096 + 1);
                }
            }
        }
    }
}
fn stationary(p: &Window) {
    let other = &PETS[1 - p.get().id as usize];
    other.edit(|p| p.visible = 0);
    for state in [
        SIT, SLEEP, STRETCH, PAW, JUMP, ALERT, TILT, BOW, LOOK, REVIEW, TYPE, COMPUTER,
    ] {
        begin(p, state);
        render(p);
        let m = p.get().motion;
        let mut changes = 0;
        for _ in 0..m.behavior.remaining - 1 {
            let last = p.get().pose;
            let old = uploads().0;
            simulate(50, false);
            walk(p, 50);
            render(p);
            let next = p.get();
            let n = next.motion;
            assert_eq!(
                (n.gait.phase, n.gait.slot, n.x, n.base_y, n.frame),
                (m.gait.phase, m.gait.slot, m.x, m.base_y, m.frame)
            );
            assert_eq!(n.y, m.base_y - n.behavior.jump_offset(size()));
            assert_eq!(next.pose, gesture::gesture_pose(state, n.behavior.elapsed));
            assert_eq!(uploads().0 - old, usize::from(last != next.pose));
            changes += usize::from(last != next.pose);
        }
        if matches!(
            state,
            SIT | TILT | BOW | LOOK | REVIEW | TYPE | PAW | COMPUTER
        ) {
            assert!(changes > 0)
        }
        let frozen = p.get();
        let before = picture(p);
        for mode in 0..3 {
            match mode {
                0 => p.edit(|p| p.dragging = 1),
                1 => p.edit(|p| p.visible = 0),
                _ => SETTINGS.edit(|s| s.paused = 1),
            }
            simulate(200, false);
            walk(p, 200);
            render(p);
            assert_eq!(
                p.get().motion.behavior.remaining,
                frozen.motion.behavior.remaining
            );
            assert!(picture(p) == before);
            p.edit(|p| {
                p.dragging = 0;
                p.visible = 1
            });
            SETTINGS.edit(|s| s.paused = 0);
        }
        simulate(50, false);
        if state == SLEEP {
            assert_eq!(p.get().motion.behavior.state, STRETCH)
        }
        begin(p, WALK);
        walk(p, 0);
        walk(p, 100);
        assert_ne!(p.get().motion.x, m.x);
    }
    other.edit(|p| p.visible = 1);
}
// Modal calls can run the controller's shutdown handler before returning.
fn late_dialog_results() {
    let before = sim(|s| s.settings.clone());
    let live = IMAGES[0].get().pixels;
    let saved = LIBRARY[4].get().name;
    for (id, failure) in [
        (1300, "exit-picker"),
        (1416, "exit-confirm"),
        (1452, "exit-confirm"),
        (1310, "exit-name"),
    ] {
        let (dialogs, messages) = sim(|s| (s.dialogs.len(), s.messages.len()));
        fail(failure, 1);
        command(id);
        assert_eq!(READY.get(), 0);
        READY.set(1);
        assert_eq!(
            IMAGES[0].get().pixels,
            live,
            "installed image after shutdown"
        );
        assert_eq!(LIBRARY[4].get().name, saved, "changed slot after shutdown");
        sim(|s| {
            assert!(s.failure.is_none() && s.stage.is_none());
            assert_eq!(s.settings, before);
            assert_eq!(s.dialogs.len(), dialogs + usize::from(id == 1310));
            assert_eq!(
                s.messages.len(),
                messages + usize::from(failure == "exit-confirm")
            );
        });
    }
}

fn slot_changed_during_copy() {
    let before = sim(|s| s.settings.clone());
    fail("lock-stage", 1);
    assert_eq!(save_slot(8, 1), SAVE_ERROR);
    sim(|s| {
        assert!(s.failure.is_none() && s.stage.is_none());
        assert_eq!(s.settings, before);
    });
    fail("slot-created", 1);
    command(1408); // Slot 9 becomes occupied after the menu's initial check.
    assert!(LIBRARY[8].get().name.empty(), "published a stale save");
    sim(|s| {
        assert!(s.failure.is_none() && s.stage.is_none());
        assert!(s.messages.last().unwrap().1.contains("保存枠"));
        assert_eq!(s.settings.remove("9").unwrap(), before["5"]);
        assert_eq!(s.settings, before);
    });
}

// Capture the choice before a bad target could replace a live PNG.
fn gallery_targets() {
    sim(|s| s.selection = 300);
    for (kind, nth, radio) in [
        ("dialog-data", 1, None),
        ("set-text", 1, None),
        ("radio", 1, None),
        ("set-text", 2, None),
        ("set-text", 3, None),
        ("neither", 1, Some([0, 0])),
        ("both", 1, Some([1, 1])),
        ("no-card", 1, None),
        ("no-card", 2, None),
    ] {
        if radio.is_none() {
            fail(kind, nth);
        }
        let warnings = sim(|s| {
            s.switch_to = radio;
            s.messages.len()
        });
        assert!(gallery::open(1).is_none(), "accepted {kind} #{nth}");
        sim(|s| {
            assert!(s.failure.is_none() && !s.invalidated_null);
            assert_eq!(s.messages.len(), warnings + 1, "{kind} #{nth}");
        });
    }
}

fn rename_dialog() {
    assert_eq!(rename(1, wide!("月")), OK);
    let names = [current(0), current(1)];
    let saved = sim(|s| s.settings.clone());
    for (kind, nth, input) in [
        ("dialog-data", 1, Some("新しい名前")),
        ("lost-target", 1, Some("新しい名前")),
        ("set-text", 1, Some("新しい名前")),
        ("set-text", 2, Some("新しい名前")),
        ("set-text", 3, None),
        ("read-name", 1, Some("新しい名前")),
        ("empty-read", 1, Some("新しい名前")),
        ("move", 1, Some("新しい名前")),
    ] {
        let warnings = sim(|s| {
            s.selection = 1;
            s.input = input;
            s.messages.len()
        });
        fail(kind, nth);
        command(1311);
        assert_eq!([current(0), current(1)], names, "{kind} #{nth}");
        sim(|s| {
            assert!(s.failure.is_none() && s.stage.is_none());
            assert_eq!(s.settings, saved, "{kind} #{nth}");
            assert_eq!(s.messages.len(), warnings + 1, "{kind} #{nth}");
            let retryable = matches!(kind, "move" | "read-name" | "empty-read");
            assert_eq!(s.can_retry_save, retryable, "{kind} #{nth}");
            if retryable {
                assert_eq!(s.edit, "新しい名前");
            }
        });
    }
    let full = "1234567890123456789012🐾";
    sim(|s| s.input = Some(full));
    command(1311);
    load_live_records();
    assert_eq!(string(current(1).as_ptr()), full);
    sim(|s| s.input = Some(""));
    command(1311);
    load_live_records();
    assert_eq!(string(current(1).as_ptr()), "オニャンコポン");
    assert_eq!(string(current(0).as_ptr()), "雪&あめ🐾");
}

fn image_guidance() {
    use crate::cat_image::{cat_frame_count, prepare};
    let before = sim(|s| s.settings.clone());
    let image = IMAGES[0].get().pixels;
    let warning = |status| {
        assert!(status < 0);
        let n = sim(|s| {
            s.image_count = status;
            s.messages.len()
        });
        command(1300);
        assert_eq!(IMAGES[0].get().pixels, image);
        sim(|s| {
            assert_eq!(s.settings, before);
            assert_eq!(s.messages.len(), n + 1);
            s.messages[n].1.clone()
        })
    };
    for (height, count) in [(128, 8), (512, 31)] {
        let src = vec![[0; 4]; 256 * height];
        let mut dest = vec![[0; 4]; SIDE * SIDE * count];
        let message = warning(prepare(&src, 256, height, &mut dest));
        assert_eq!(message.contains("4段目"), count == 31, "{message}");
        assert_eq!(message.contains("8コマ"), count == 8, "{message}");
    }
    for (width, height) in [(252, 126), (257, 514)] {
        let message = warning(cat_frame_count(width, height));
        assert!(
            message.contains("横幅") && !message.contains("4段目"),
            "{message}"
        );
    }
    command(1304);
    sim(|s| {
        let help = &s.messages.last().unwrap().1;
        for name in [
            "ゆりちゃん.png",
            "オニャンコポン.png",
            "AIに渡す文.txt",
            "31コマ",
        ] {
            assert!(help.contains(name), "{name}");
        }
        assert!(!help.contains("8コマ") && !help.contains("1枚絵"));
    });
}

fn gallery_and_png() {
    let [a, b] = &PETS;
    SETTINGS.edit(|s| s.paused = 1);
    command(1470);
    assert!(sim(|s| s.messages.last().unwrap().1.contains("まだ保存")));
    assert!(!cat_command(1399) && !cat_command(1460) && !cat_command(1472));
    image_guidance();
    let initial = IMAGES[0].get().pixels;
    for n in [0, -1, -2] {
        sim(|s| s.image_count = n);
        command(1300);
        assert_eq!(IMAGES[0].get().pixels, initial);
    }
    for n in [1, 8, 31] {
        sim(|s| s.image_count = n);
        command(1300);
        let image = IMAGES[0].get();
        assert_eq!(image.count, n);
        assert_eq!(IMAGES[1].get().count, 0);
        assert_eq!(
            sim(|s| s.last_alloc),
            (2 * n * size() * size() * 4) as usize
        );
        assert_eq!(
            unsafe { *image.frame(30) },
            match n {
                1 => 100,
                8 => 107,
                _ => 130,
            }
        );
        assert_eq!(unsafe { *image.frame(9) }, if n == 31 { 109 } else { 100 });
        let old = image.pixels;
        let before = sim(|s| s.settings.clone());
        for frame in 0..n as usize {
            sim(|s| s.changed_frame = Some(frame));
            command(1404);
            sim(|s| {
                assert!(s.messages.last().unwrap().1.contains("保存を中止しました"));
                assert_eq!(s.settings, before);
                assert!(s.stage.is_none());
                s.changed_frame = None;
            });
            assert!(LIBRARY[4].get().name.empty());
            assert_eq!(IMAGES[0].get().pixels, old);
        }
        for id in [1300, 1404] {
            fail("hash", 1);
            command(id);
            assert_eq!(IMAGES[0].get().pixels, old);
            assert!(LIBRARY[4].get().name.empty());
            sim(|s| assert_eq!(s.settings, before));
        }
        fail("move", 1);
        command(1300);
        assert_eq!(IMAGES[0].get().pixels, old);
    }
    assert_eq!(rename(0, wide!("雪&あめ🐾")), OK);
    command(1404);
    command(1422); // slots 5 and 11, two distinct origins
    late_dialog_results();
    slot_changed_during_copy();
    command(1302);
    assert_eq!(IMAGES[0].get().count, 0);
    gallery_targets();
    rename_dialog();
    begin(a, SIT);
    begin(b, SLEEP);
    sim(|s| s.selection = 2);
    command(1471);
    assert_eq!(IMAGES[1].get().count, 0);
    assert_eq!(SETTINGS.get().paused, 1);
    assert!(sim(|s| s.enabled[..2] == [true, true] && s.radio == [0, 1]));
    // An edit in any pose between preview and click must leave both cats alone.
    let before = sim(|s| s.settings.clone());
    let old_name = current(1);
    for count in [31, 8, 1] {
        for frame in (0..count).rev() {
            let messages = sim(|s| {
                s.selection = 300;
                s.image_count = count as i32;
                s.change_during_gallery = Some(frame);
                s.messages.len()
            });
            command(1471);
            assert_eq!(
                IMAGES[1].get().count,
                0,
                "accepted edit in frame {} of {count}",
                frame + 1
            );
            assert_eq!(current(1), old_name);
            sim(|s| {
                assert_eq!(s.settings, before);
                assert!(s.stage.is_none());
                assert_eq!(s.messages.len(), messages + 1);
                assert!(
                    s.messages
                        .last()
                        .unwrap()
                        .1
                        .contains("一覧の表示後に画像が変わりました")
                );
                s.change_during_gallery = None;
                s.changed_frame = None;
            });
        }
    }
    sim(|s| s.image_count = 31);
    // Neither a failed capture nor a failed comparison may apply the slot.
    for attempt in [1, 2] {
        fail("hash", attempt);
        command(1471);
        assert_eq!(sim(|s| s.enabled[0]), attempt == 2);
        assert_eq!(IMAGES[1].get().count, 0);
        assert_eq!(current(1), old_name);
        sim(|s| assert_eq!(s.settings, before));
    }
    // The current radio choice takes precedence over the opening target.
    sim(|s| s.switch_to = Some([0, 1]));
    command(1470);
    assert_eq!(IMAGES[1].get().count, 31);
    assert_eq!(string(current(1).as_ptr()), "雪&あめ🐾");
    assert_eq!(IMAGES[0].get().count, 0);
    sim(|s| s.selection = 301);
    command(1470);
    assert_eq!(IMAGES[0].get().source.origin, 1);
    assert_eq!(string(current(0).as_ptr()), "オニャンコポン");
    sim(|s| {
        s.image_count = -1;
        s.selection = 300
    });
    command(1470);
    assert!(!sim(|s| s.enabled[0]));
    assert_eq!(IMAGES[0].get().source.origin, 1);
    command(1452);
    command(1404);
    assert_eq!(string(LIBRARY[4].get().name.as_ptr()), "雪&あめ🐾");
    assert_eq!(SETTINGS.get().paused, 1);
}
fn cpu_gestures() {
    // The gallery scenario left a built-in cat and a full custom sheet.
    let [a, b] = &PETS;
    assert_eq!(IMAGES.each_ref().map(|i| i.get().count), [0, 31]);
    SETTINGS.edit(|s| s.paused = 0);
    assert!(reset());
    for pet in &PETS {
        pet.edit(|p| p.motion.begin(WALK, motion::Control::Automatic));
    }
    sim(|s| s.cpu_times = Some([0; 3]));
    tick(1000);
    cpu_second(90);
    cpu_second(90);
    let resting = picture(a);
    tick(150);
    for pet in &PETS {
        assert_eq!(
            (pet.get().frame, pet.get().pose),
            (14, gesture::gesture_pose(COMPUTER, 3))
        );
    }
    assert_ne!(a.get().pose, 0);
    assert!(picture(a) != resting);
    for n in [8, 1, 31] {
        sim(|s| s.image_count = n);
        assert_eq!(set_image(1, w!("cat.png")), OK);
        tick(50);
        assert_eq!(
            b.get().motion.behavior.state,
            if n == 31 { COMPUTER } else { WALK }
        );
        assert_eq!(a.get().motion.behavior.state, COMPUTER);
        assert_eq!(dispatch(1133), n == 31);
        if n == 31 {
            render(b);
            assert_eq!(
                (b.get().frame, b.get().pose),
                (14, gesture::gesture_pose(COMPUTER, 0))
            );
        }
    }
    sim(|s| s.cpu_times = None);
    tick(1000);
}

fn change_during_computer() {
    let [other, pet] = &PETS;
    for (count, owner) in [(1, motion::Control::User), (8, motion::Control::Automatic)] {
        assert_eq!(set_image(1, null()), OK);
        pet.edit(|p| p.motion.begin(COMPUTER, owner));
        simulate(217, false);
        SETTINGS.edit(|s| s.paused = 1);
        let before = pet.get().motion;
        let unchanged = || {
            let m = pet.get().motion;
            assert_eq!(
                (m.behavior.state, m.behavior.elapsed, m.behavior_ms),
                (COMPUTER, 4, 17)
            );
            assert!(m.control == owner);
            assert_eq!(m.behavior.random, before.behavior.random);
        };
        // A different full sheet can continue the same gesture.
        sim(|s| s.image_count = 31);
        assert_eq!(set_image(1, w!("full.png")), OK);
        unchanged();
        sim(|s| s.image_count = count);
        fail("move", 1);
        assert_eq!(set_image(1, w!("basic.png")), SAVE_ERROR);
        unchanged();
        let neighbor = picture(other);
        assert_eq!(set_image(1, w!("basic.png")), OK);
        assert!(!dispatch(1133));
        assert_ne!(actions(1), 0);
        let m = pet.get().motion;
        assert_eq!(
            m.behavior.state, WALK,
            "unsupported gesture still has {} ticks",
            m.behavior.remaining
        );
        assert!(m.control == motion::Control::Automatic);
        assert_eq!(
            (m.x, m.y, m.gait.phase),
            (before.x, before.y, before.gait.phase)
        );
        assert_eq!(SETTINGS.get().paused, 1);
        assert!(picture(other) == neighbor);
        sim(|s| {
            assert_eq!(s.items.len(), 13);
            assert_eq!(s.items[0].1 & 8, 8);
        });
        simulate(200, false);
        assert_eq!(pet.get().motion.behavior.elapsed, 0);
        SETTINGS.edit(|s| s.paused = 0);
        tick(50);
        tick(50);
        assert_ne!(pet.get().motion.x, before.x);
    }
}

fn resize_during_drag() {
    interaction();
    let pet = &PETS[0];
    pet.edit(|p| p.hwnd = 1);
    begin(pet, JUMP);
    simulate(1000, false);
    SETTINGS.edit(|s| s.paused = 1);
    mouse(0x201, 150, 150);
    mouse(0x200, 1900, 1060);
    let before = sim(|s| s.writes);
    for nth in 1..=3 {
        fail("monitor", nth);
        command(1005);
        assert_eq!(
            (size(), pet.get().dragging, sim(|s| s.captured)),
            (224, 1, 1)
        );
        assert_eq!(sim(|s| s.writes), before);
    }
    command(1005);
    assert_eq!(
        (size(), pet.get().dragging, sim(|s| s.captured)),
        (176, 0, 0)
    );
    let m = pet.get().motion;
    assert_eq!((m.x, m.base_y, m.y), (1720, 935, 935 - 176 / 3));
    PETS.iter().for_each(destroy_surface);
    interaction();
}

pub(super) fn scenarios() {
    interaction();
    let bundle = std::fs::read("build/assets/sprites.rle").unwrap();
    assert!(!decode(&bundle[..27]));
    fail("heap", 1);
    assert!(!decode(&bundle));
    assert!(decode(&bundle));
    assert!(!decode(&bundle));
    fullscreen_drag();
    resize_during_drag();
    for index in 0..3 {
        SETTINGS.edit(|s| s.size = index);
        heart(size() as usize);
        assert_eq!(ground(425), 349);
        assert!(reset());
        for p in &PETS {
            assert_eq!(p.get().motion.base_y + ground(size()), 1080)
        }
        for (cat, p) in PETS.iter().enumerate() {
            p.edit(|p| p.hwnd = cat + 1);
            assert!(create_surface(p, size()));
            check_cache(p);
            if index == 0 {
                assert!(!p.get().covers(size() / 2, size() / 2));
            }
            render(p);
            let layer = p.get();
            let width = size() as usize;
            for (i, pixel) in picture(p).chunks_exact(4).enumerate() {
                assert_eq!(
                    layer.covers((i % width) as i32, (i / width) as i32),
                    pixel[3] >= 20
                );
            }
            let n = uploads();
            for _ in 0..100 {
                render(p)
            }
            assert_eq!(uploads(), n);
            p.edit(|p| p.motion.x += 1);
            render(p);
            assert_eq!(uploads(), (n.0, n.1 + 1));
            for t in [10, 9, 0] {
                p.edit(|p| p.motion.love_ticks = t);
                render(p)
            }
            assert_eq!(uploads().0, n.0 + 2);
            moving(p, cat);
        }
    }
    for cat in &PETS {
        stationary(cat)
    }
    let before = PETS.each_ref().map(|p| p.get().surface.pixels);
    for kind in ["monitor", "screen", "dc", "bitmap", "select"] {
        for nth in [1, 2] {
            fail(kind, nth);
            assert!(!resize(1), "accepted resize after {kind} failure #{nth}");
            assert_eq!(size(), 288);
            assert_eq!(PETS.each_ref().map(|p| p.get().surface.pixels), before);
            assert_eq!(sim(|s| (s.bitmaps, s.screens, s.dcs)), (2, 0, 2));
        }
    }
    assert!(resize(1));
    hit_after_upload_failure();
    let a = &PETS[0];
    begin(a, WALK);
    render(a);
    let old = picture(a);
    fail("heap", 1);
    cache(a, size());
    assert!(a.get().cache.is_null());
    a.edit(|p| p.rendered = 0);
    render(a);
    assert!(old == picture(a));
    for id in [1001, 1004, 1013, 1005, 1007] {
        a.edit(|p| p.visible = 1);
        SETTINGS.edit(|s| s.through = 0);
        mouse(0x201, 100, 100);
        assert_eq!(a.get().dragging, 1);
        command(id);
        assert_eq!(a.get().dragging, 0);
        assert_eq!(sim(|s| s.captured), 0);
    }
    gallery_and_png();
    cpu_gestures();
    change_during_computer();
    PETS.iter().for_each(destroy_surface);
    free_sprites();
    sim(|s| {
        assert_eq!((s.bitmaps, s.screens, s.dcs), (0, 0, 0));
        assert!(s.allocations.is_empty() && s.stage.is_none())
    });
}
