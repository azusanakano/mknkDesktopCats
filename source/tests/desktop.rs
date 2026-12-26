//! A single test owns the UI thread and all its callbacks.
use super::*;
use crate::behavior::*;
use sha2::{Digest, Sha256};
#[path = "api.rs"]
mod api;
#[path = "render.rs"]
mod drawing;
pub(super) use api::*;

fn mouse(msg: u32, x: i32, y: i32) {
    sim(|s| s.cursor = Point { x, y });
    let m = PETS[0].get().motion;
    let lp = u32::from((x - m.x) as u16) | (u32::from((y - m.y) as u16) << 16);
    pet_proc(1, msg, 0, lp as isize);
}

fn interaction() {
    SETTINGS.set(Settings {
        size: 1,
        speed: 1,
        ..Settings::default()
    });
    HIDDEN.set(0);
    MEETING.set(Meeting::default());
    LAST.set(sim(|s| s.time));
    for (i, p) in PETS.iter().enumerate() {
        assert!(p.get().cache.is_null());
        p.set(Pet {
            id: i as i32,
            visible: 1,
            motion: Motion {
                x: 100 + (i * 10) as i32,
                y: 100,
                base_y: 100,
                direction: 1,
                behavior: Behavior::new(i as u32 + 1, 120),
                ..Motion::default()
            },
            ..Pet::default()
        });
    }
}
fn tick(dt: u64) {
    sim(|s| s.time += dt);
    update()
}
fn area() {
    sim(|s| {
        s.work = Rect {
            left: -1920,
            top: -200,
            right: 1920,
            bottom: 1080,
        }
    })
}

fn desktop_trace() {
    use std::fmt::Write;
    let mut events = String::new();
    CONTROLLER.set(2);
    READY.set(1);
    for base in [1100, 1120] {
        for speed in 0..3 {
            for state in 0..13 {
                interaction();
                command(1008 + speed);
                command(base + state);
                for i in 0..120 {
                    sim(|s| s.time += i * 37 % 271);
                    match i {
                        3 | 8 => command(1003),
                        10 | 28 => command(1002),
                        30 => mouse(0x201, 100, 120),
                        31 => mouse(0x200, -300, 310),
                        32 => mouse(LEFT_UP, -330, 300),
                        39 => mouse(DOUBLE, -300, 310),
                        50 => command(1013),
                        70 => {
                            controller_proc(0, 0x7e, 0, 0);
                        }
                        _ => update(),
                    }
                    for pet in &PETS {
                        let p = pet.get();
                        let m = p.motion;
                        let b = m.behavior;
                        let g = m.gait;
                        let s = SETTINGS.get();
                        writeln!(
                            events,
                            "{} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {}",
                            p.visible,
                            p.dragging,
                            m.x,
                            m.y,
                            m.base_y,
                            m.direction,
                            b.state,
                            m.frame,
                            b.remaining,
                            b.elapsed,
                            m.behavior_ms,
                            g.phase,
                            g.remainder,
                            g.motion,
                            g.slot,
                            m.love_ticks,
                            MEETING.get().cooldown,
                            s.size,
                            s.speed,
                            s.paused
                        )
                        .unwrap();
                    }
                }
            }
        }
    }
    assert_eq!(events.lines().count(), crate::traces::STATES);
    assert_eq!(
        format!("{:x}", Sha256::digest(events)),
        crate::traces::DESKTOP
    );
}
#[test]
fn single_threaded_windows_scenarios() {
    area();
    desktop_trace();
    paths_settings_names();
    settings_save_warning();
    startup_registration();
    update_preference();
    initial_positions();
    tray_recovery();
    input_and_clocks();
    fullscreen_visibility();
    cpu_computer();
    assert!(
        second_cat_input(),
        "second cat input went to the wrong window"
    );
    assert!(
        startup_during_menu(),
        "toggled an outdated startup registration"
    );
    assert!(
        restoration_during_retry(),
        "overwrote a restored profile on retry"
    );
    incomplete_startup_geometry();
    incomplete_fullscreen_rectangles();
    unconfirmed_drag_position();
    display_change_recovery();
    drawing::scenarios();
}

fn unconfirmed_drag_position() {
    for end in [LEFT_UP, LOST_CAPTURE] {
        interaction();
        POLL.set(0);
        SETTINGS.edit(|s| s.paused = 1);
        let saved = || {
            sim(|s| {
                ["yuri-x", "yuri-y"].map(|key| {
                    std::str::from_utf8(&s.settings[key])
                        .unwrap()
                        .parse::<i32>()
                        .unwrap()
                })
            })
        };
        mouse(0x201, 150, 150);
        mouse(0x200, 1900, 1060);
        command(1008);
        let during = saved();
        if end == LOST_CAPTURE {
            sim(|s| s.captured = 0);
        }
        fail("monitor", 1);
        mouse(end, 1900, 1060);
        assert_eq!(sim(|s| s.captured), 0);
        assert_eq!(PETS[0].get().dragging, 0);
        let after = saved();
        let before = sim(|s| s.writes);
        // A second failure must neither lose the pending drop nor write again.
        fail("monitor", 1);
        tick(250);
        tick(250);
        assert_eq!(sim(|s| s.writes), before);
        tick(250);
        tick(250);
        assert_eq!(
            (during, after, saved()),
            ([100, 100], [100, 100], [1696, 896])
        );
        let m = PETS[0].get().motion;
        assert_eq!((m.x, m.y, m.base_y), (1696, 896, 896));
        tick(250);
        tick(250);
        assert_eq!(sim(|s| s.writes) - before, 11);
        load_settings();
        place();
        assert_eq!(PETS[0].get().motion.x, 1696);
    }
}

fn display_change_recovery() {
    for (msg, wp, nth, waiting) in [(0x7e, 0, 1, [100, -224]), (0x1a, 0x2f, 2, [-224, 110])] {
        interaction();
        POLL.set(0);
        SETTINGS.edit(|s| s.paused = 1);
        PETS[1].edit(|p| p.visible = 0);
        let xs = || PETS.each_ref().map(|pet| pet.get().motion.x);
        sim(|s| s.work.right = 0);
        fail("monitor", nth);
        controller_proc(0, msg, wp, 0);
        assert_eq!(xs(), waiting);
        tick(250);
        tick(250);
        assert_eq!(xs(), [-224, -224], "missed a work area change while paused");
        area();
    }
}

// Startup needs both the virtual desktop and each monitor's work area.
fn incomplete_startup_geometry() {
    interaction();
    SETTINGS.edit(|s| s.positions = [Point { x: -650, y: 75 }, Point { x: 715, y: 92 }]);
    let before = sim(|s| s.settings.clone());
    let expect_no_save = || {
        READY.set(0);
        place();
        save_settings();
        assert_eq!(READY.get(), 0, "placed cats with incomplete screen data");
        assert!(sim(|s| s.settings == before), "stored incomplete positions");
    };
    for nth in 1..=3 {
        fail("monitor", nth);
        expect_no_save();
    }
    for metric in [78, 79] {
        sim(|s| s.missing_metric = Some(metric));
        expect_no_save();
    }
    sim(|s| s.missing_metric = None);
    place();
    assert_eq!(READY.get(), 1);
    let positions = || {
        PETS.each_ref()
            .map(|p| (p.get().motion.x, p.get().motion.y))
    };
    let original = [(-650, 75), (715, 92)];
    assert_eq!(positions(), original);
    fail("monitor", 1);
    assert!(!reset(), "recalled cats without a work area");
    assert_eq!(positions(), original);
}

fn incomplete_fullscreen_rectangles() {
    interaction();
    let pet = &PETS[0];
    pet.edit(|p| p.hwnd = 1);
    SETTINGS.edit(|s| s.auto_hide = 1);
    sim(|s| {
        s.foreground = APP_WINDOW;
        s.foreground_rect = s.work;
    });
    visibility();
    assert_eq!(HIDDEN.get(), 1);
    sim(|s| s.foreground_rect = Rect::default());
    visibility();
    assert_eq!(HIDDEN.get(), 1, "empty window exposed hidden cats");
    sim(|s| {
        s.foreground_rect = Rect {
            left: -100,
            top: -100,
            right: 100,
            bottom: 100,
        };
    });
    visibility();
    assert_eq!(HIDDEN.get(), 0);
    mouse(0x201, 150, 150);
    assert_eq!(pet.get().dragging, 1);
    sim(|s| s.monitor_screen = Some(Rect::default()));
    visibility();
    assert_eq!((HIDDEN.get(), pet.get().dragging), (0, 1));
    sim(|s| {
        s.monitor_screen = None;
        s.foreground_rect = s.work;
    });
    visibility();
    assert_eq!((HIDDEN.get(), pet.get().dragging), (1, 0));
    sim(|s| s.foreground = 0);
    destroy_surface(pet);
}

// The timer, the last mouse message and action commands can all notice
// fullscreen while the first cat still owns the mouse capture.
fn fullscreen_drag() {
    for cause in ["timer", "release", "action"] {
        interaction();
        let pet = &PETS[0];
        pet.edit(|p| p.hwnd = 1);
        SETTINGS.edit(|s| s.auto_hide = 1);
        POLL.set(0);
        mouse(0x201, 150, 150);
        mouse(0x200, 230, 170);
        assert_eq!(pet.get().dragging, 1);
        sim(|s| {
            s.foreground = APP_WINDOW;
            s.foreground_rect = s.work;
        });
        let before = sim(|s| s.writes);
        if cause == "action" {
            command(1121);
        } else {
            POLL.set(499);
            sim(|s| s.time += 1);
            if cause == "release" {
                mouse(LEFT_UP, 235, 175);
            } else {
                update();
            }
        }
        let p = pet.get();
        assert_eq!((p.dragging, HIDDEN.get(), p.motion.love_ticks), (0, 1, 0));
        sim(|s| {
            assert_eq!(s.captured, 0);
            assert_eq!(s.writes - before, 11, "lost drag on {cause}");
            assert_eq!(
                s.settings["yuri-x"],
                if cause == "release" { b"185" } else { b"180" }
            );
            assert_eq!(
                s.settings["yuri-y"],
                if cause == "release" { b"125" } else { b"120" }
            );
            s.foreground = unsafe { GetDesktopWindow() };
        });
        tick(250);
        tick(250);
        assert_eq!(HIDDEN.get(), 0);
        assert_eq!(sim(|s| s.writes) - before, 11);
        sim(|s| s.foreground = 0);
        destroy_surface(pet);
    }
    interaction();
}

fn second_cat_input() -> bool {
    interaction();
    let [first, second] = &PETS;
    second.edit(|p| {
        p.motion.x = 700;
        p.motion.y = 300;
        p.motion.base_y = 300;
    });
    let mut at = Point { x: 11, y: 21 };
    assert_ne!(unsafe { ClientToScreen(2, &mut at) }, 0);
    let lp = |x: u16, y: u16| (u32::from(x) | (u32::from(y) << 16)) as isize;
    pet_proc(2, 0x201, 0, lp(11, 21));
    let grabbed = (first.get().dragging, second.get().dragging);
    pet_proc(2, LEFT_UP, 0, lp(31, 41));
    let a = first.get().motion;
    let b = second.get().motion;
    (at.x, at.y) == (711, 321)
        && grabbed == (0, 1)
        && (a.x, a.base_y, b.x, b.base_y) == (100, 100, 720, 320)
}

fn startup_during_menu() -> bool {
    let current = Some(String::from(r#""C:\Now\mknkDesktopCats.exe""#));
    let mut preserved = true;
    for (shown, changed, expected) in [
        (current.clone(), None, None),
        (None, current.clone(), current.clone()),
        (None, None, current.clone()),
        (current.clone(), current, None),
    ] {
        sim(|s| {
            s.startup_path = shown;
            s.change_startup_in_menu = Some(changed.clone());
        });
        context_menu(1);
        if let Some(id) = sim(|s| s.posted.take()) {
            controller_proc(CONTROLLER.get(), COMMAND, id, 0);
        }
        preserved &= sim(|s| s.startup_path == expected);
    }
    // Unrelated choices still use the normal controller message. Cancel posts nothing.
    sim(|s| s.menu_choice = Some(1200));
    context_menu(1);
    assert_eq!(sim(|s| s.posted.take()), Some(1200));
    context_menu(0);
    assert!(sim(|s| s.posted.is_none()));
    sim(|s| s.startup_path = None);
    preserved
}

fn restoration_during_retry() -> bool {
    let before = sim(|s| s.settings.clone());
    fail("profile-restored", 1);
    let accepted = commit(|path| unsafe {
        WritePrivateProfileStringW(SECTION, w!("speed"), w!("0"), path.as_ptr()) != 0
    });
    let retained = sim(|s| {
        assert!(s.failure.is_none() && s.stage.is_none());
        s.settings.remove("restored") == Some(b"keep".to_vec()) && s.settings == before
    });
    sim(|s| s.settings = before);
    !accepted && retained
}

fn settings_save_warning() {
    interaction();
    add_tray();
    let before = sim(|s| s.messages.len());
    // Interrupted drags save silently. A later menu failure still needs a warning.
    mouse(0x201, 150, 150);
    sim(|s| s.captured = 0);
    fail("move", 1);
    mouse(LOST_CAPTURE, 150, 150);
    assert_eq!(sim(|s| s.messages.len()), before);
    assert!(sim(|s| s.tray_tip.contains("設定未保存")));
    for _ in 0..2 {
        fail("move", 1);
        command(1008);
    }
    let warnings = sim(|s| {
        s.messages[before..]
            .iter()
            .filter(|m| m.1.contains("設定を保存できません"))
            .count()
    });
    assert_eq!(warnings, 1);
    assert!(sim(|s| s.tray_tip.contains("設定未保存")));
    command(1010);
    assert!(!sim(|s| s.tray_tip.contains("設定未保存")));
    // A new failure after recovery starts a fresh warning period.
    fail("move", 1);
    command(1009);
    assert_eq!(sim(|s| s.messages.len()), before + 2);
    command(1010);
    remove_tray();
    load_settings();
    assert_eq!(SETTINGS.get().speed, 2);
}

fn startup_registration() {
    let checked = |path: Option<&str>| {
        sim(|s| {
            s.startup_path = path.map(String::from);
            s.startup_checked = None;
        });
        context_menu(0);
        sim(|s| s.startup_checked.unwrap())
    };
    assert!(!checked(None));
    assert!(checked(Some(r#""C:\Now\mknkDesktopCats.exe""#)));
    assert!(!checked(Some(r#""C:\Old\mknkDesktopCats.exe""#)));
    command(1011);
    assert!(sim(|s| s.startup_path.as_deref().unwrap().contains("Old")));
    fail("startup-changed", 1);
    command(1011);
    assert_eq!(
        sim(|s| s.startup_path.clone()).as_deref(),
        Some(r#""C:\Third\mknkDesktopCats.exe""#)
    );
    assert!(sim(|s| s
        .messages
        .last()
        .unwrap()
        .1
        .contains("変更できません")));
    fail("confirm-yes", 1);
    command(1011);
    let exe = r#""C:\Now\mknkDesktopCats.exe""#;
    assert_eq!(sim(|s| s.startup_path.clone()).as_deref(), Some(exe));
    command(1011);
    assert!(sim(|s| s.startup_path.is_none()));
    command(1011);
    assert_eq!(sim(|s| s.startup_path.clone()).as_deref(), Some(exe));
    assert!(checked(Some(r"c:\now\MKNKDesktopCats.exe")));
    assert!(!checked(Some(&format!("{exe} --args"))));
    assert!(!checked(Some(&"x".repeat(930))));
    fail("confirm-yes", 1);
    command(1011);
    assert_eq!(sim(|s| s.startup_path.clone()), Some("x".repeat(930)));
    sim(|s| s.failure = None);
    assert!(!checked(None));
}

fn update_preference() {
    load_settings();
    update::init();
    assert!(update::enabled());
    let saved = sim(|s| s.settings.clone());
    command(1201);
    // The profile can become unavailable while a startup dialog is open.
    load_settings();
    let key = sim(|s| s.settings.remove("auto-update").unwrap());
    update::init();
    assert!(!update::enabled() && !update::can_check());
    sim(|s| s.settings.insert("auto-update".into(), key));
    assert_eq!(
        sim(|s| s.settings.get("auto-update").cloned()),
        Some(b"0".to_vec())
    );
    fail("key", 1);
    command(1201);
    assert!(!update::enabled());
    assert_eq!(
        sim(|s| s.settings.get("auto-update").cloned()),
        Some(b"0".to_vec())
    );
    command(1201);
    assert!(update::enabled());
    let mut expected = saved;
    expected.insert("auto-update".into(), b"1".to_vec());
    assert_eq!(sim(|s| s.settings.clone()), expected);
}

fn fullscreen_visibility() {
    interaction();
    let [a, b] = &PETS;
    begin(a, COMPUTER);
    b.edit(|p| p.visible = 0);
    SETTINGS.edit(|s| s.auto_hide = 1);
    POLL.set(0);
    sim(|s| {
        s.foreground = APP_WINDOW;
        s.foreground_rect = s.work;
        s.foreground_rect.right -= 2;
    });
    // Startup must hide before the first half-second poll.
    place();
    visibility();
    assert_eq!(HIDDEN.get(), 1, "showed the cat on startup");
    let poll = || {
        tick(250);
        tick(250);
    };
    poll();
    assert_eq!(HIDDEN.get(), 1);
    assert_eq!(TIMER.get(), 200);
    let frozen = a.get().motion.behavior.elapsed;
    for error in ["rect", "monitor"] {
        fail(error, 1);
        poll();
        assert!(sim(|s| s.failure.is_none()));
        assert_eq!(HIDDEN.get(), 1, "{error} failure showed the cat");
    }
    sim(|s| s.foreground = 0);
    poll();
    assert_eq!(HIDDEN.get(), 1);
    assert_eq!(a.get().motion.behavior.elapsed, frozen);
    command(1012);
    assert_eq!((HIDDEN.get(), TIMER.get()), (0, 50));
    assert!(active(&a.get()) && !active(&b.get()));
    sim(|s| s.foreground = APP_WINDOW);
    command(1012);
    assert_eq!(HIDDEN.get(), 1, "showed the cat when enabling auto-hide");
    sim(|s| s.foreground_rect.right -= 1);
    poll();
    assert_eq!(HIDDEN.get(), 0);
    assert_eq!(a.get().motion.behavior.elapsed, frozen);
    tick(50);
    assert_eq!(a.get().motion.behavior.elapsed, frozen + 1);
    assert_eq!(b.get().visible, 0);

    // A failed query also keeps a visible cat visible. The next valid
    // observation takes effect, including a return to the desktop.
    sim(|s| s.foreground_rect = s.work);
    fail("rect", 1);
    poll();
    assert_eq!(HIDDEN.get(), 0);
    poll();
    assert_eq!(HIDDEN.get(), 1);
    sim(|s| s.foreground = unsafe { GetDesktopWindow() });
    poll();
    assert_eq!(HIDDEN.get(), 0);
    sim(|s| s.foreground = 0);
}

fn cpu_second(usage: u64) {
    sim(|s| {
        let [idle, kernel, user] = s.cpu_times.as_mut().unwrap();
        *idle += 100 - usage;
        *kernel += 100 - usage / 2;
        *user += usage / 2;
    });
    for _ in 0..20 {
        tick(50);
    }
}

fn cpu_computer() {
    interaction();
    let [a, b] = &PETS;
    b.edit(|p| p.motion.x = 900);
    let states = || PETS.each_ref().map(|p| p.get().motion.behavior.state);
    sim(|s| s.cpu_times = Some([50, 100, 200]));
    tick(1000); // Baseline, regardless of the previous test's polling deadline.
    let reads = sim(|s| s.cpu_reads);
    cpu_second(99);
    cpu_second(79);
    cpu_second(80);
    assert_eq!(states(), [WALK, WALK]);
    cpu_second(80);
    assert_eq!(states(), [COMPUTER, COMPUTER]);
    assert_eq!(sim(|s| s.cpu_reads), reads + 4);
    assert_eq!(TIMER.get(), 50);
    let start = a.get().motion;
    for second in 1..=11 {
        cpu_second(70);
        let m = a.get().motion;
        assert_eq!(
            (m.behavior.state, m.frame, m.x, m.y),
            (COMPUTER, 14, start.x, start.y)
        );
        assert_eq!(m.behavior.elapsed, (second % 10) * 20);
    }
    command(1101); // Explicit sit wins until its last tick.
    cpu_second(95);
    assert_eq!(states(), [SIT, COMPUTER]);
    mouse(DOUBLE, 0, 0);
    cpu_second(95);
    assert_eq!(states(), [JUMP, COMPUTER]);
    assert!(a.get().motion.y < a.get().motion.base_y);
    // Seed 2 draws a second jump. A busy CPU should take over at landing,
    // while the other cat continues its current mouse sequence.
    a.edit(|p| p.motion.behavior.random = 2);
    let mut normal = a.get().motion.behavior;
    for _ in 0..normal.remaining {
        normal.tick(true);
    }
    assert_eq!(normal.state, JUMP);
    for _ in 1..JUMP_TICKS / 2 {
        tick(TICK.into());
        assert_eq!(states(), [JUMP, COMPUTER]);
    }
    b.edit(|p| {
        p.motion.begin(COMPUTER, motion::Control::Automatic);
        p.motion.behavior.elapsed = 2;
        p.motion.behavior.remaining -= 2;
    });
    sim(|s| s.cpu_times.as_mut().unwrap()[2] += 100);
    tick(TICK.into());
    assert_eq!(
        (
            states(),
            a.get().motion.behavior.random,
            b.get().motion.behavior.elapsed
        ),
        ([COMPUTER, COMPUTER], 2, 3)
    );
    assert_eq!(a.get().motion.y, a.get().motion.base_y);
    command(1003);
    let frozen = b.get().motion.behavior.elapsed;
    cpu_second(95);
    assert_eq!(b.get().motion.behavior.elapsed, frozen);
    command(1003);
    cpu_second(60);
    cpu_second(61);
    cpu_second(60);
    assert_eq!(states(), [COMPUTER, COMPUTER]);
    command(1112); // A manually selected typing action can outlast the load.
    cpu_second(60);
    assert_eq!(states(), [TYPE, WALK]);

    interaction();
    b.edit(|p| p.visible = 0);
    a.edit(|p| p.dragging = 1);
    cpu_second(100);
    cpu_second(100);
    assert_eq!(states(), [WALK, WALK]);
    a.edit(|p| p.dragging = 0);
    tick(50);
    assert_eq!(states(), [COMPUTER, WALK]);
    sim(|s| s.cpu_times = None);
    tick(1000);
    assert_eq!(states(), [WALK, WALK]);
    interaction();
}

fn paths_settings_names() {
    interaction();
    for path in ["", "relative", r"C:relative", "/single", &"a".repeat(520)] {
        sim(|s| s.appdata = path.into());
        init_path();
        assert!(PROFILE.get().empty())
    }
    assert_eq!(sim(|s| s.dirs), 0);
    for dir in [r"\\server\share\profile", "d:/profiles", r"C:\Test"] {
        sim(|s| s.appdata = dir.into());
        init_path();
        assert_eq!(
            string(PROFILE.get().as_ptr()),
            format!(r"{dir}\mknkDesktopCats\settings.ini")
        );
    }
    assert_eq!(string(number(i32::MIN).as_ptr()), "-2147483648");
    READY.set(0);
    save_settings();
    controller_proc(0, COMMAND, 1310, 0);
    sim(|s| {
        assert!(s.dialogs.is_empty());
        s.work = Rect::default()
    });
    SETTINGS.edit(|s| s.positions[0] = Point { x: -120, y: 40 });
    place();
    save_settings();
    assert_eq!(READY.get(), 0);
    assert_eq!(sim(|s| s.writes), 0);
    area();
    place();
    assert_eq!(PETS[0].get().motion.x, -120);
    save_settings();
    assert_eq!(sim(|s| s.writes), 11);
    let saved = sim(|s| s.settings.clone());
    assert_eq!(saved.len(), 11);
    assert_eq!(saved["yuri-x"], b"-120");
    PETS[0].edit(|p| p.visible = 0);
    PETS[1].edit(|p| p.motion.base_y = 85);
    for (kind, n) in [
        ("temp", 1),
        ("copy", 1),
        ("hash", 1),
        ("hash", 2),
        ("key", 1),
        ("key", 6),
        ("key", 11),
        ("move", 1),
    ] {
        fail(kind, n);
        save_settings();
        sim(|s| {
            assert_eq!(s.settings, saved);
            assert!(s.stage.is_none() && s.failure.is_none())
        });
    }
    save_settings();
    load_settings();
    assert_eq!(
        (SETTINGS.get().visible[0], SETTINGS.get().positions[1].y),
        (0, 85)
    );

    SMALL_ICON.set(0);
    fail("notify", 1);
    add_tray();
    assert!(!sim(|s| s.tray_present));
    assert_eq!(sim(|s| s.notified.last().unwrap().1), 91);
    SMALL_ICON.set(55);
    retry_tray(4999);
    assert!(!sim(|s| s.tray_present));
    retry_tray(1);
    assert!(sim(|s| s.tray_present));
    assert_eq!(sim(|s| s.notified.last().unwrap().1), 55);
    for (i, p) in PETS.iter().enumerate() {
        p.edit(|p| p.hwnd = i + 1)
    }
    assert_eq!(rename(0, wide!("　 こむぎ&麦　")), OK);
    fail("notify", 1);
    assert_eq!(rename(1, wide!("くろ🐾")), OK);
    let n = sim(|s| s.notified.len());
    retry_tray(4999);
    assert_eq!(sim(|s| s.notified.len()), n);
    retry_tray(1);
    retry_tray(5000);
    sim(|s| {
        assert_eq!(s.titles, ["こむぎ&麦", "くろ🐾"]);
        assert_eq!(s.notified.len(), n + 1);
        assert_eq!(
            s.notified.last().unwrap().2,
            format!("こむぎ&麦 ＆ くろ🐾  v{}", env!("CATS_VERSION"))
        );
    });
    assert_eq!(
        string(label(0, false, wide!("の動作")).as_ptr()),
        "こむぎ&&麦の動作"
    );
    assert_eq!(
        string(label(1, true, wide!("…")).as_ptr()),
        "2匹目（くろ🐾）…"
    );
    let saved_name = sim(|s| s.settings.remove("cat2-name").unwrap());
    load_live_records();
    assert_eq!(string(current(1).as_ptr()), "オニャンコポン");
    sim(|s| s.settings.insert("cat2-name".into(), saved_name));
    load_live_records();
    assert_eq!(string(current(1).as_ptr()), "くろ🐾");
    for kind in ["record", "move", "copy"] {
        fail(kind, 1);
        assert_eq!(rename(0, wide!("別の猫")), MISSING);
        assert_eq!(string(current(0).as_ptr()), "こむぎ&麦");
        assert!(sim(|s| s.stage.is_none()));
    }
    // A reader may release settings.ini between replacement attempts.
    for (error, name) in [(5, "後から変更"), (32, "こむぎ&麦")] {
        sim(|s| s.move_errors = vec![error; 2]);
        let text: Vec<_> = name.encode_utf16().collect();
        assert_eq!(rename(0, &text), OK, "temporary Windows error {error}");
        assert_eq!(sim(|s| s.titles[0].clone()), name);
        load_live_records();
        assert_eq!(string(current(0).as_ptr()), name);
    }
    // A persistent lock must leave the previous name and other settings intact.
    let before = sim(|s| s.settings.clone());
    sim(|s| s.move_errors = vec![5; 32]);
    assert_eq!(rename(0, wide!("未保存")), MISSING);
    sim(|s| {
        s.move_errors.clear();
        assert_eq!(s.settings, before);
        assert_eq!(s.titles[0], "こむぎ&麦");
        assert!(s.stage.is_none());
    });
    assert_eq!(string(current(0).as_ptr()), "こむぎ&麦");
    for invalid in [
        &[0xd800, 0][..],
        wide!("a\tb"),
        wide!("1234567890123456789012345"),
    ] {
        assert!(rename(1, invalid) < 0)
    }
    assert_eq!(rename(1, wide!(" 　")), OK);
    assert_eq!(string(current(1).as_ptr()), "オニャンコポン");
    assert_eq!(rename(1, wide!("こむぎ&麦")), OK);
    assert_eq!(
        string(label(0, false, wide!("を表示")).as_ptr()),
        "1匹目（こむぎ&&麦）を表示"
    );
    assert_eq!(
        string(label(1, false, wide!("の動作")).as_ptr()),
        "2匹目（こむぎ&&麦）の動作"
    );
    for i in 0..2 {
        assert_eq!(rename(i, wide!("")), OK)
    }
    assert_eq!(string(current(0).as_ptr()), "ゆりちゃん");
    let before = sim(|s| s.settings.clone());
    assert!(!about(1199) && about(1200) && !about(1201));
    sim(|s| {
        assert_eq!(
            *s.messages.last().unwrap(),
            (
                2,
                format!(
                    "ゆりちゃん ＆ オニャンコポン\nバージョン: {}\nWindows x64\n\nネコシステム社",
                    env!("CATS_VERSION")
                ),
                "バージョン情報".into(),
                1
            )
        );
        assert_eq!(s.settings, before);
    });
    remove_tray();
    assert!(!sim(|s| s.tray_present));
}

fn initial_positions() {
    for side in 0..3 {
        interaction();
        SETTINGS.edit(|s| {
            s.size = side;
            s.positions = [Point {
                x: -30000,
                y: -30000,
            }; 2];
        });
        let d = size();
        let positions = || {
            PETS.each_ref().map(|p| {
                let m = p.get().motion;
                (m.x, m.base_y, m.y)
            })
        };
        for width in [1920, 2 * d, d + 80, d, d - 1, 2 * d + 140] {
            let left = -200;
            sim(|s| {
                s.work = Rect {
                    left,
                    top: -50,
                    right: left + width,
                    bottom: 700,
                }
            });
            place();
            let placed = positions();
            let [(x, y, top), (other, y2, top2)] = placed;
            let floor = 700 - ground(d);
            assert_eq!((y, top, y2, top2), (floor, floor, floor, floor));
            assert!(left <= x && x <= other && other <= left + (width - d).max(0));
            if width >= 2 * d {
                assert!(other >= x + d, "windows overlap at width {width}, side {d}");
            }
            if width >= 2 * d + 140 {
                assert_eq!((x, other), (left + 70, left + width - d - 70));
            }
            assert!(reset());
            assert_eq!(positions(), placed);
        }
        area();
        SETTINGS.edit(|s| s.positions[0] = Point { x: -120, y: 40 });
        place();
        assert_eq!(positions()[0], (-120, 40, 40));
    }
}

fn tray_recovery() {
    let calls = || sim(|s| s.notified.len());
    let present = || sim(|s| s.tray_present);
    let tip = || sim(|s| s.tray_tip.clone());
    let version = env!("CATS_VERSION");
    add_tray();
    assert!(present());

    // The shell lost the icon without a TaskbarCreated notification.
    sim(|s| s.tray_present = false);
    assert_eq!(rename(0, wide!("雪")), OK);
    let n = calls();
    retry_tray(4999);
    assert_eq!(calls(), n);
    retry_tray(1);
    assert!(present(), "a missing icon needs to be added again");
    assert_eq!(tip(), format!("雪 ＆ オニャンコポン  v{version}"));

    // A second creation notice can also arrive while the icon still exists.
    TASKBAR.set(0xc001);
    controller_proc(CONTROLLER.get(), TASKBAR.get(), 0, 0);
    TASKBAR.set(0);
    retry_tray(4999);
    assert_eq!(rename(0, wide!("")), OK);
    retry_tray(1);
    assert_eq!(tip(), format!("ゆりちゃん ＆ オニャンコポン  v{version}"));
    let n = calls();
    retry_tray(5000);
    assert_eq!(calls(), n, "a recovered icon needs no polling");

    fail("notify", 1);
    refresh_tip();
    remove_tray();
    let n = calls();
    retry_tray(5000);
    assert_eq!(calls(), n, "removal must cancel retries");
    assert!(!present());
}

fn input_and_clocks() {
    interaction();
    let [a, b] = &PETS;
    let ma = || a.get().motion;
    begin(a, SIT);
    b.edit(|p| p.visible = 0);
    POLL.set(0);
    HIDDEN.set(1);
    for _ in 0..3 {
        tick(200)
    }
    assert_eq!((HIDDEN.get(), ma().behavior.elapsed), (0, 0));
    tick(40);
    SETTINGS.edit(|s| s.paused = 1);
    tick(19);
    SETTINGS.edit(|s| s.paused = 0);
    tick(10);
    assert_eq!(ma().behavior.elapsed, 1);
    b.edit(|p| p.visible = 1);
    begin(b, SLEEP);
    a.edit(|p| p.dragging = 1);
    tick(141);
    a.edit(|p| p.dragging = 0);
    tick(9);
    assert_eq!(
        (ma().behavior.elapsed, b.get().motion.behavior.elapsed),
        (1, 3)
    );
    tick(41);
    a.edit(|p| p.visible = 0);
    tick(149);
    a.edit(|p| p.visible = 1);
    tick(1);
    assert_eq!(ma().behavior.elapsed, 2);
    for split in [false, true] {
        interaction();
        if split {
            simulate(33, false);
            simulate(50, false)
        } else {
            simulate(83, false)
        }
        assert_eq!(
            (
                ma().behavior.state,
                ma().behavior_ms,
                b.get().motion.behavior_ms
            ),
            (ALERT, 33, 33)
        );
        simulate(17, false);
        assert_eq!(
            (
                ma().behavior.elapsed,
                ma().love_ticks,
                MEETING.get().cooldown
            ),
            (1, 63, 599)
        );
    }
    for (i, base) in [1100u32, 1120].into_iter().enumerate() {
        for state in WALK..=COMPUTER {
            interaction();
            let old = PETS[1 - i].get().motion.behavior;
            assert!(dispatch(base + state as u32));
            assert_ne!(actions(i), 0);
            let motion = PETS[i].get().motion;
            assert_eq!(
                (motion.behavior.state, motion.frame),
                (state, motion.behavior.frame(0))
            );
            assert_eq!(PETS[1 - i].get().motion.behavior.remaining, old.remaining);
            assert!(MEETING.get().cooldown > 0);
            sim(|s| {
                assert_eq!(s.items.len(), ACTION_COUNT);
                for (j, (id, flags, text)) in s.items.iter().enumerate() {
                    assert_eq!(*id, base as usize + j);
                    assert!(!text.is_empty());
                    assert_eq!(flags & 8 != 0, j == state as usize);
                }
            });
        }
        assert!(!dispatch(base + ACTION_COUNT as u32));
    }
    assert!(!dispatch(1003));
    interaction();
    b.edit(|p| p.visible = 0);
    for (id, phase, distance) in [(1100, 66, 1), (1107, 132, 6)] {
        interaction();
        b.edit(|p| p.visible = 0);
        command(id);
        assert_eq!((ma().x, ma().gait.phase), (100, 0));
        tick(33);
        assert_eq!((ma().x, ma().gait.phase), (100 + distance, phase));
    }
    begin(a, SLEEP);
    TIMER.set(0);
    refresh_timer();
    assert_eq!(TIMER.get(), 200);
    let n = sim(|s| s.timers.len());
    refresh_timer();
    assert_eq!(sim(|s| s.timers.len()), n);
    for (state, ms) in [
        (SIT, 50),
        (SLEEP, 200),
        (ALERT, 200),
        (STRETCH, 200),
        (WALK, 33),
        (JUMP, 33),
        (BOW, 50),
    ] {
        begin(a, state);
        refresh_timer();
        assert_eq!(TIMER.get(), ms)
    }
    begin(a, RUN);
    SETTINGS.edit(|s| s.speed = 2);
    refresh_timer();
    assert_eq!(TIMER.get(), 16);
    for mode in 0..6 {
        interaction();
        begin(a, WALK);
        match mode {
            0 => SETTINGS.edit(|s| s.paused = 1),
            1 => HIDDEN.set(1),
            2 => a.edit(|p| p.dragging = 1),
            3 => a.edit(|p| p.visible = 0),
            4 => SETTINGS.edit(|s| s.through = 1),
            _ => {}
        }
        b.edit(|p| p.visible = 0);
        refresh_timer();
        if mode < 4 {
            assert_eq!(TIMER.get(), 200)
        }
        mouse(DOUBLE, 0, 0);
        if mode == 5 {
            assert_eq!((ma().behavior.state, ma().love_ticks), (JUMP, 90))
        } else {
            assert_eq!((ma().behavior.state, ma().love_ticks), (WALK, 0))
        }
    }
    interaction();
    mouse(0x201, 150, 150);
    mouse(LEFT_UP, 150, 150);
    assert_eq!((ma().behavior.state, ma().love_ticks), (PAW, 70));
    interaction();
    mouse(0x201, 150, 150);
    mouse(0x200, -50, 153);
    mouse(LEFT_UP, -50, 153);
    assert_eq!(
        (ma().x, ma().base_y, ma().love_ticks, a.get().dragging),
        (-100, 103, 0, 0)
    );
    interaction();
    mouse(0x201, 150, 150);
    mouse(0x200, 153, 150);
    mouse(LEFT_UP, 151, 151);
    assert_eq!((ma().x, ma().y, ma().behavior.state), (101, 101, WALK));
    interaction();
    fail("capture", 1);
    mouse(0x201, 150, 150);
    assert_eq!(a.get().dragging, 0);
    mouse(0x201, 150, 150);
    fail("position", 1);
    mouse(LEFT_UP, 150, 150);
    assert_eq!((a.get().dragging, ma().love_ticks), (0, 0));
    for reason in [CANCEL, LOST_CAPTURE, LEFT_UP] {
        interaction();
        begin(a, SIT);
        mouse(0x201, 150, 150);
        let before = sim(|s| s.writes);
        if reason == LOST_CAPTURE {
            sim(|s| s.captured = 0)
        }
        mouse(reason, 150, 150);
        assert_eq!(sim(|s| s.writes), before + 11);
        assert_eq!(a.get().dragging, 0);
        assert_eq!(ma().love_ticks, if reason == LEFT_UP { 70 } else { 0 })
    }
    interaction();
    a.edit(|p| {
        p.motion.x = -1600;
        p.motion.base_y = 900;
        p.motion.direction = -1;
    });
    b.edit(|p| {
        p.motion.x = 1400;
        p.motion.base_y = 900;
        p.visible = 0;
    });
    begin(a, JUMP);
    a.edit(|p| p.motion.behavior.elapsed = 20);
    sim(|s| {
        s.work = Rect {
            left: 0,
            top: 0,
            right: 1280,
            bottom: 720,
        }
    });
    controller_proc(0, 0x1a, 0, 0);
    assert_eq!(ma().x, -1600);
    controller_proc(0, 0x7e, 0, 0);
    assert_eq!((ma().x, ma().base_y, ma().y), (0, 536, 462));
    assert_eq!((b.get().motion.x, b.get().visible), (1056, 0));
    b.edit(|p| p.dragging = 1);
    sim(|s| {
        s.work = Rect {
            left: -600,
            top: 0,
            right: 0,
            bottom: 600,
        }
    });
    controller_proc(0, 0x1a, 0x2f, 0);
    assert_eq!((ma().x, b.get().motion.x), (-224, 1056));
    sim(|s| s.work = Rect::default());
    assert!(!reset());
    assert_eq!(ma().x, -224);
    area();
    interaction();
}
