//! Monitor placement, clocks and the two native window procedures.
use super::*;

pub(super) fn ground(side: i32) -> i32 {
    (349 * side + 424) / 425
}

// Only validate rectangles returned by Windows. A pet's movement bounds
// may legitimately collapse to a single point on a small screen.
fn nonempty(rect: Rect) -> Option<Rect> {
    (rect.left < rect.right && rect.top < rect.bottom).then_some(rect)
}

fn desktop() -> Option<Rect> {
    unsafe {
        let (left, top) = (GetSystemMetrics(76), GetSystemMetrics(77));
        nonempty(Rect {
            left,
            top,
            right: left.checked_add(GetSystemMetrics(78))?,
            bottom: top.checked_add(GetSystemMetrics(79))?,
        })
    }
}
fn monitor(handle: Handle) -> Option<Monitor> {
    let mut info = Monitor {
        bytes: size_of::<Monitor>() as u32,
        screen: Rect::default(),
        work: Rect::default(),
        flags: 0,
    };
    (handle != 0 && unsafe { GetMonitorInfoW(handle, &mut info) != 0 }).then_some(info)
}

// Geometry and settings use the base of a jump, never the airborne window.
impl Pet {
    fn base_position(&self) -> Point {
        Point {
            x: self.motion.x,
            y: self.motion.base_y,
        }
    }

    pub(super) fn saved_position(&self) -> Point {
        match self.placement {
            Placement::Dropped(previous) => previous,
            _ if self.dragging != 0 => Point {
                x: self.drag_start.x,
                y: self.drag_base,
            },
            _ => self.base_position(),
        }
    }

    pub(super) fn confirm_position(&mut self, point: Point, side: i32) {
        self.motion.x = point.x;
        self.motion.base_y = point.y;
        self.motion.y = point.y - self.motion.behavior.jump_offset(side);
        self.placement = Placement::Confirmed;
    }
}

fn work_area(at: Point, side: i32) -> Option<Rect> {
    let rect = Rect {
        left: at.x,
        top: at.y,
        right: at.x.saturating_add(side),
        bottom: at.y.saturating_add(ground(side)),
    };
    nonempty(monitor(unsafe { MonitorFromRect(&rect, 2) })?.work)
}

fn bounds(at: Point, side: i32) -> Option<Rect> {
    let mut r = work_area(at, side)?;
    r.right = (r.right - side).max(r.left);
    r.bottom = (r.bottom - ground(side)).max(r.top);
    Some(r)
}

fn fit(at: Point, side: i32) -> Option<Point> {
    let r = bounds(at, side)?;
    Some(Point {
        x: at.x.clamp(r.left, r.right),
        y: at.y.clamp(r.top, r.bottom),
    })
}

// Complete a pending drag at the old size before preserving the center
// and ground line. Only the caller installs the two prepared positions.
pub(super) fn resized_positions(old: i32, new: i32) -> Option<[Point; 2]> {
    let resize = |pet: &Window| {
        let p = pet.get();
        let mut at = p.base_position();
        if p.dragging != 0 || matches!(p.placement, Placement::Dropped(_)) {
            at = fit(at, old)?;
        }
        at.x += (old - new) / 2;
        at.y += ground(old) - ground(new);
        fit(at, new)
    };
    Some([resize(&PETS[0])?, resize(&PETS[1])?])
}

fn adjust_position(pet: &Window) -> bool {
    let side = size();
    let Some(point) = fit(pet.get().base_position(), side) else {
        return false;
    };
    pet.edit(|p| p.confirm_position(point, side));
    true
}

// A transient monitor failure must not strand a sleeping or hidden pet.
fn check_positions(display_changed: bool) {
    let [first, second] = PETS.each_ref().map(|pet| {
        let p = pet.get();
        if p.dragging != 0 || (!display_changed && matches!(p.placement, Placement::Confirmed)) {
            return false;
        }
        let placed = adjust_position(pet);
        if !placed && matches!(p.placement, Placement::Confirmed) {
            pet.edit(|p| p.placement = Placement::Recheck);
        }
        if display_changed {
            pet.edit(|p| p.rendered = 0);
            render(pet);
        }
        placed && matches!(p.placement, Placement::Dropped(_))
    });
    if first || second {
        save_settings();
    }
}

fn finish(pet: &Window, release: bool) {
    let previous = pet.get().saved_position();
    pet.edit(|p| p.dragging = 0);
    if !adjust_position(pet) {
        pet.edit(|p| p.placement = Placement::Dropped(previous));
    }
    if release {
        unsafe {
            ReleaseCapture();
        }
    }
}
fn cancel(pet: &Window) -> bool {
    let p = pet.get();
    if p.dragging == 0 {
        return false;
    }
    finish(pet, unsafe { GetCapture() == p.hwnd });
    true
}
pub(super) fn cancel_drags() {
    for pet in &PETS {
        cancel(pet);
    }
}

// Use one pair of grounded positions for first launch and recall. Keep
// the usual margin only if there is room for both windows side by side.
fn home_positions(area: Rect, side: i32) -> [Point; 2] {
    let room = (area.right - area.left - side).max(0);
    let margin = ((room - side) / 2).clamp(0, 70);
    let y = area.top.max(area.bottom - ground(side));
    [margin, room - margin].map(|offset| Point {
        x: area.left + offset,
        y,
    })
}

fn homes() -> Option<[Point; 2]> {
    let side = size();
    let area = work_area(PETS[0].get().base_position(), side)?;
    Some(home_positions(area, side))
}

pub(super) fn reset() -> bool {
    let Some(homes) = homes() else { return false };
    cancel_drags();
    for (i, pet) in PETS.iter().enumerate() {
        pet.edit(|p| {
            p.visible = 1;
            p.motion.direction = if i == 0 { 1 } else { -1 };
            p.confirm_position(homes[i], size());
        });
    }
    true
}
pub(super) fn place() {
    let Some(homes) = homes() else { return };
    let Some(screen) = desktop() else { return };
    for (i, pet) in PETS.iter().enumerate() {
        let saved = SETTINGS.get().positions[i];
        let point = if saved.x > screen.left - 500
            && saved.x < screen.right + 500
            && saved.y > screen.top - 500
            && saved.y < screen.bottom + 500
        {
            saved
        } else {
            homes[i]
        };
        let Some(point) = fit(point, size()) else {
            return;
        };
        pet.edit(|p| p.confirm_position(point, size()));
    }
    READY.set(1);
}
// A missing foreground window or an incomplete geometry query can be
// transient. Keep the last decision until we have a usable observation.
fn fullscreen() -> Option<bool> {
    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd == 0 {
            return None;
        }
        if hwnd == CONTROLLER.get()
            || PETS.iter().any(|p| p.get().hwnd == hwnd)
            || hwnd == GetShellWindow()
            || hwnd == GetDesktopWindow()
            || IsWindowVisible(hwnd) == 0
        {
            return Some(false);
        }
        let mut r = Rect::default();
        if GetWindowRect(hwnd, &mut r) == 0 {
            return None;
        }
        let r = nonempty(r)?;
        let s = nonempty(monitor(MonitorFromWindow(hwnd, 2))?.screen)?;
        Some(
            r.left <= s.left + 2
                && r.top <= s.top + 2
                && r.right >= s.right - 2
                && r.bottom >= s.bottom - 2,
        )
    }
}

fn refresh_auto_hide() -> bool {
    let hidden = if SETTINGS.get().auto_hide == 0 {
        0
    } else if let Some(full) = fullscreen() {
        i32::from(full)
    } else {
        return false;
    };
    HIDDEN.0.replace(hidden) != hidden
}

// Startup and explicit changes must not wait for the next timer poll.
pub(super) fn visibility() {
    refresh_auto_hide();
    apply_visibility();
}

// A user setting already requires one interactive save, even if applying
// it also ends a drag. Automatic changes only save interrupted drags.
pub(super) fn save_visibility() {
    refresh_auto_hide();
    sync_windows();
    save_interactive();
}

fn apply_visibility() {
    if sync_windows() {
        save_settings();
    }
}

fn sync_windows() -> bool {
    let mut interrupted = false;
    let through = SETTINGS.get().through != 0;
    for pet in &PETS {
        let show = pet.get().visible != 0 && HIDDEN.get() == 0;
        if !show || through {
            interrupted |= cancel(pet);
        }
        let p = pet.get();
        if p.hwnd == 0 {
            continue;
        }
        unsafe {
            let style = GetWindowLongPtrW(p.hwnd, -20);
            let next = if through { style | 32 } else { style & !32 };
            if style != next {
                SetWindowLongPtrW(p.hwnd, -20, next);
            }
            ShowWindow(p.hwnd, if show { 4 } else { 0 });
            if show {
                SetWindowPos(
                    p.hwnd,
                    usize::MAX,
                    p.motion.x,
                    p.motion.y,
                    size(),
                    size(),
                    0x50,
                );
                render(pet);
            }
        }
    }
    refresh_timer();
    interrupted
}
pub(super) fn active(p: &Pet) -> bool {
    p.visible != 0 && p.dragging == 0 && SETTINGS.get().paused == 0 && HIDDEN.get() == 0
}
pub(super) fn begin(pet: &Window, state: i32) {
    pet.edit(|p| p.motion.begin(state, motion::Control::User))
}
pub(super) fn simulate(elapsed: u32, high: bool) {
    let [mut a, mut b] = PETS.each_ref().map(Local::get);
    let activity = [&a, &b].map(|pet| {
        if !active(pet) {
            motion::Activity::Frozen
        } else if !IMAGES[pet.id as usize].get().has_gestures() {
            motion::Activity::Basic
        } else if high {
            motion::Activity::HighCpu
        } else {
            motion::Activity::Normal
        }
    });
    MEETING.edit(|clock| {
        motion::motion_simulate(
            &mut a.motion,
            &mut b.motion,
            clock,
            activity,
            size(),
            elapsed,
        )
    });
    PETS[0].set(a);
    PETS[1].set(b);
}
pub(super) fn walk(pet: &Window, elapsed: u32) {
    let p = pet.get();
    if !active(&p) || !p.motion.behavior.moving() || matches!(p.placement, Placement::Dropped(_)) {
        return;
    }
    if let Some(r) = bounds(p.base_position(), size()) {
        let stride = if IMAGES[p.id as usize].get().source.origin == 1 {
            112
        } else {
            48
        };
        pet.edit(|p| {
            motion::motion_walk(
                &mut p.motion,
                &r,
                size(),
                SETTINGS.get().speed,
                stride,
                elapsed,
            )
        });
    }
}
pub(super) fn refresh_timer() {
    let wanted = PETS.iter().fold(200, |ms, pet| {
        let p = pet.get();
        if !active(&p) {
            ms
        } else {
            ms.min(p.motion.behavior.timer_ms(SETTINGS.get().speed))
        }
    });
    let hwnd = CONTROLLER.get();
    if hwnd != 0 && wanted != TIMER.get() && unsafe { SetTimer(hwnd, 1, wanted, 0) != 0 } {
        TIMER.set(wanted)
    }
}
pub(super) fn update() {
    let now = unsafe { GetTickCount64() };
    let elapsed = now.wrapping_sub(LAST.0.replace(now)).min(250) as u32;
    retry_tray(elapsed);
    simulate(elapsed, cpu::high(now));
    for p in &PETS {
        walk(p, elapsed)
    }
    POLL.set(POLL.get() + elapsed);
    if POLL.get() >= 500 {
        POLL.set(POLL.get() - 500);
        update::poll(now);
        check_positions(false);
        if refresh_auto_hide() {
            apply_visibility();
            return;
        }
    }
    PETS.iter().for_each(render);
    refresh_timer();
}

fn coords(lp: isize) -> Point {
    Point {
        x: lp as i16 as i32,
        y: (lp >> 16) as i16 as i32,
    }
}
fn cursor(hwnd: Handle, lp: isize) -> Option<Point> {
    let mut point = coords(lp);
    (unsafe { ClientToScreen(hwnd, &mut point) } != 0).then_some(point)
}
fn start_drag(pet: &Window, hwnd: Handle, lp: isize) {
    if pet.get().dragging != 0 {
        return;
    }
    let Some(point) = cursor(hwnd, lp) else {
        return;
    };
    update();
    if pet.get().visible == 0 || HIDDEN.get() != 0 || SETTINGS.get().through != 0 {
        return;
    }
    unsafe {
        SetCapture(hwnd);
        if GetCapture() != hwnd {
            return;
        }
    }
    pet.edit(|p| {
        p.cursor = point;
        p.drag_start = Point {
            x: p.motion.x,
            y: p.motion.y,
        };
        p.drag_base = p.motion.base_y;
        p.moved = 0;
        p.dragging = 1;
    });
    refresh_timer();
}
fn drag(p: &mut Pet, point: Point) {
    let (dx, dy) = (point.x - p.cursor.x, point.y - p.cursor.y);
    if p.moved == 0 && dx.abs() <= 2 && dy.abs() <= 2 {
        return;
    }
    p.moved = 1;
    p.motion.x = p.drag_start.x + dx;
    p.motion.y = p.drag_start.y + dy;
    p.motion.base_y = p.drag_base + dy;
}
pub(super) fn end_drag(pet: &Window, msg: u32) {
    if pet.get().dragging == 0 {
        return;
    }
    update();
    if pet.get().dragging == 0 {
        return;
    }
    finish(pet, msg != LOST_CAPTURE);
    if msg == LEFT_UP && pet.get().moved == 0 && SETTINGS.get().paused == 0 {
        pet.edit(|p| p.motion.love_ticks = 70);
        begin(pet, PAW);
    }
    render(pet);
    refresh_timer();
    if msg == LEFT_UP {
        save_interactive();
    } else {
        save_settings();
    }
}
fn hit(hwnd: Handle, point: Point, p: Pet) -> isize {
    if SETTINGS.get().through != 0 {
        return -1;
    }
    let mut rect = Rect::default();
    if unsafe { GetWindowRect(hwnd, &mut rect) } == 0
        || p.covers(point.x - rect.left, point.y - rect.top)
    {
        1
    } else {
        -1
    }
}
pub(super) extern "win64" fn pet_proc(hwnd: Handle, msg: u32, wp: usize, lp: isize) -> isize {
    let default = || unsafe { DefWindowProcW(hwnd, msg, wp, lp) };
    // WM_NCCREATE supplies CREATESTRUCTW, whose first field is lpCreateParams.
    let ptr = if msg == 0x81 {
        unsafe { *(lp as *const isize) }
    } else {
        unsafe { GetWindowLongPtrW(hwnd, USER_DATA) }
    };
    let Some((cat, pet)) = PETS
        .iter()
        .enumerate()
        .find(|(_, p)| p.ptr() as isize == ptr)
    else {
        return default();
    };
    match msg {
        0x81 => {
            unsafe {
                SetWindowLongPtrW(hwnd, USER_DATA, ptr);
            }
            pet.edit(|p| p.hwnd = hwnd);
            return default();
        }
        0x84 => return hit(hwnd, coords(lp), pet.get()),
        0x201 => start_drag(pet, hwnd, lp),
        0x200 | LEFT_UP => {
            if pet.get().dragging == 0 {
                return 0;
            }
            if let Some(point) = cursor(hwnd, lp) {
                pet.edit(|p| drag(p, point))
            } else if msg == LEFT_UP {
                end_drag(pet, CANCEL);
                return 0;
            }
            if msg == LEFT_UP {
                end_drag(pet, msg)
            } else {
                render(pet)
            }
        }
        CANCEL | LOST_CAPTURE => end_drag(pet, msg),
        DOUBLE => {
            update();
            if active(&pet.get()) && SETTINGS.get().through == 0 {
                pet.edit(|p| p.motion.love_ticks = 90);
                begin(pet, JUMP);
                render(pet);
                refresh_timer();
            }
        }
        RIGHT_UP => context_menu(cat),
        CLOSE => {
            update();
            pet.edit(|p| p.visible = 0);
            save_visibility();
        }
        _ => return default(),
    }
    0
}

pub(super) extern "win64" fn controller_proc(
    hwnd: Handle,
    msg: u32,
    wp: usize,
    lp: isize,
) -> isize {
    if msg == TASKBAR.get() && msg != 0 && READY.get() != 0 {
        add_tray();
        return 0;
    }
    match msg {
        1 => {
            if unsafe { SetTimer(hwnd, 1, 33, 0) } == 0 {
                return -1;
            }
            TIMER.set(33);
        }
        0x113 if READY.get() != 0 && wp == 1 => update(),
        0x7e | 0x1a if msg == 0x7e || wp == 0x2f => {
            if READY.get() != 0 {
                check_positions(true);
            }
        }
        COMMAND => {
            if READY.get() != 0 && !MODAL.get() {
                command(wp as u16 as u32)
            }
        }
        TRAY => {
            if READY.get() != 0 && !MODAL.get() {
                match lp as u32 {
                    RIGHT_UP | 0x7b => context_menu(0),
                    LEFT_UP | DOUBLE => {
                        update();
                        let both_hidden = PETS.iter().all(|p| p.get().visible == 0);
                        for pet in &PETS {
                            pet.edit(|p| {
                                if both_hidden {
                                    p.visible = 1
                                }
                                p.motion.love_ticks = 80;
                            })
                        }
                        save_visibility();
                    }
                    _ => (),
                }
            }
        }
        0x11 => {
            cancel_drags();
            save_settings();
            return 1;
        }
        CLOSE => unsafe {
            DestroyWindow(hwnd);
        },
        2 => {
            update::begin_exit();
            unsafe {
                KillTimer(hwnd, 1);
            }
            remove_tray();
            cancel_drags();
            save_settings();
            READY.set(0);
            for pet in &PETS {
                let w = pet.get().hwnd;
                if w != 0 {
                    pet.edit(|p| p.hwnd = 0);
                    unsafe {
                        DestroyWindow(w);
                    }
                }
            }
            unsafe {
                PostQuitMessage(0);
            }
        }
        _ => return unsafe { DefWindowProcW(hwnd, msg, wp, lp) },
    }
    0
}
