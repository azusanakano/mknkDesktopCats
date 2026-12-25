//! Notification icon, context menu and native dialogs.
use super::autostart::Registration;
use super::*;
use crate::behavior::{ACTION_COUNT, supports_action};

const SAVE: u32 = 1400;
const LOAD: u32 = SAVE + 2 * SLOTS as u32;
const DELETE: u32 = LOAD + 2 * SLOTS as u32;
const END: u32 = DELETE + SLOTS as u32;
pub(super) const GALLERY: u32 = 1470;
const LIB_TITLE: W = w!("猫を保存・切り替え");
const RENAME: W = w!("猫の名前を変更");
const CHOOSE: W = w!("猫の画像を変更");
const DEFAULT_TITLE: &str = concat!("ゆりちゃん ＆ オニャンコポン  v", env!("CATS_VERSION"));
#[used]
static DEFAULT_TITLE_W: [u16; DEFAULT_TITLE.len() + 1] = crate::text::literal(DEFAULT_TITLE);

pub(super) fn label(cat: usize, numbered: bool, suffix: &[u16]) -> Label {
    let numbered = numbered || current(0) == current(1);
    let mut s = Label::default();
    if numbered {
        s.push(
            if cat == 0 {
                wide!("1匹目（")
            } else {
                wide!("2匹目（")
            },
            false,
        )
    }
    s.push(current(cat).units(), true);
    if numbered {
        s.push(wide!("）"), false)
    }
    s.push(suffix, false);
    s
}
fn title(menu: bool) -> Label {
    let unsaved = settings_unsaved();
    if !unsaved && (0..2).all(|cat| custom_name(cat).empty()) {
        return Label::from(&DEFAULT_TITLE_W);
    }
    let mut s = Label::default();
    s.push(current(0).units(), menu);
    s.push(wide!(" ＆ "), false);
    s.push(current(1).units(), menu);
    s.push(wide!(concat!("  v", env!("CATS_VERSION"))), false);
    if unsaved {
        s.push(wide!("（設定未保存）"), false);
    }
    s
}

const NIM_ADD: u32 = 0;
const NIM_MODIFY: u32 = 1;
const NIM_DELETE: u32 = 2;
const RETRY_MS: u32 = 5000;

#[derive(Clone, Copy, PartialEq, Eq)]
enum TrayState {
    Off,
    Active,
    Retry(u32),
}
static TRAY_STATE: Local<TrayState> = Local::new(TrayState::Off);

fn notify(op: u32) -> bool {
    let mut icon = SMALL_ICON.get();
    if icon == 0 {
        icon = unsafe { LoadIconW(INSTANCE.get(), ICON) }
    }
    let mut note = Tray {
        bytes: size_of::<Tray>() as u32,
        owner: CONTROLLER.get(),
        id: 1,
        flags: 7,
        message: TRAY,
        icon,
        tip: title(false).0,
        rest: [0; 680],
    };
    unsafe { Shell_NotifyIconW(op, &mut note) != 0 }
}

pub(super) fn refresh_tip() {
    // Pending retries pick up the latest names without resetting the timer.
    if TRAY_STATE.get() == TrayState::Active && !notify(NIM_MODIFY) {
        TRAY_STATE.set(TrayState::Retry(0));
    }
}

pub(super) fn add_tray() {
    TRAY_STATE.set(if notify(NIM_ADD) {
        TrayState::Active
    } else {
        TrayState::Retry(0)
    });
}

pub(super) fn retry_tray(ms: u32) {
    let TrayState::Retry(elapsed) = TRAY_STATE.get() else {
        return;
    };
    let elapsed = elapsed.saturating_add(ms);
    if elapsed < RETRY_MS {
        TRAY_STATE.set(TrayState::Retry(elapsed));
    } else if notify(NIM_MODIFY) {
        // A failed add can mean the shell already has this icon.
        TRAY_STATE.set(TrayState::Active);
    } else {
        // A failed update can mean the shell lost the icon.
        add_tray();
    }
}

pub(super) fn remove_tray() {
    if TRAY_STATE.0.replace(TrayState::Off) != TrayState::Off {
        notify(NIM_DELETE);
    }
}

fn toggle_startup(shown: Option<&Registration>) {
    let state = autostart::registration();
    if shown.is_some_and(|previous| *previous != state) {
        tell(
            w!("自動起動の登録が変わりました。メニューを開き直して確認してください。"),
            PRODUCT,
        );
        return;
    }
    if matches!(state, Registration::Other { .. })
        && (message(
            CONTROLLER.get(),
            w!("別の場所または異なる起動設定が登録されています。現在のアプリで上書きしますか？"),
            PRODUCT,
            4 | 0x100,
        ) != 6
            || READY.get() == 0)
    {
        return;
    }
    if !autostart::toggle(&state) {
        tell(w!("自動起動の設定を変更できませんでした。"), PRODUCT);
    }
}

fn popup() -> Handle {
    unsafe { CreatePopupMenu() }
}
fn item(menu: Handle, id: u32, text: W, checked: bool) {
    unsafe {
        AppendMenuW(menu, if checked { 8 } else { 0 }, id as usize, text);
    }
}
fn disabled(menu: Handle, text: W) {
    unsafe {
        AppendMenuW(menu, 1, 0, text);
    }
}
fn divider(menu: Handle) {
    unsafe {
        AppendMenuW(menu, 0x800, 0, null());
    }
}
fn submenu(menu: Handle, child: Handle, text: W) {
    if child != 0 && unsafe { AppendMenuW(menu, 0x10, child, text) == 0 } {
        unsafe {
            DestroyMenu(child);
        }
    }
}
const ACTIONS: [W; ACTION_COUNT] = [
    w!("歩く"),
    w!("座る（まばたき）"),
    w!("眠る"),
    w!("伸びをする"),
    w!("前足を振る"),
    w!("ジャンプする"),
    w!("こちらを見る"),
    w!("走る"),
    w!("首をかしげる"),
    w!("しょんぼりする"),
    w!("あたりを見回す"),
    w!("手元を確かめる"),
    w!("パソコンを打つ"),
    w!("パソコンを操作する（ネズミと一緒）"),
];
const BASES: [u32; 2] = [1100, 1120];
fn action_items(cat: usize) -> impl Iterator<Item = (u32, i32, W)> {
    let full = IMAGES[cat].get().has_gestures();
    ACTIONS.iter().enumerate().filter_map(move |(i, &text)| {
        let state = i as i32;
        supports_action(state, full).then_some((BASES[cat] + i as u32, state, text))
    })
}
pub(super) fn actions(cat: usize) -> Handle {
    let menu = popup();
    if menu != 0 {
        let active = PETS[cat].get().motion.behavior.state;
        for (id, state, text) in action_items(cat) {
            item(menu, id, text, active == state)
        }
    }
    menu
}
pub(super) fn dispatch(id: u32) -> bool {
    for (i, pet) in PETS.iter().enumerate() {
        if let Some((_, state, _)) = action_items(i).find(|&(key, _, _)| key == id) {
            begin(pet, state);
            pet.edit(|p| p.motion.fresh = 0);
            MEETING.edit(|m| m.cooldown = 600);
            return true;
        }
    }
    false
}
fn slot_label(slot: usize, menu: bool) -> Label {
    let mut text = Label::from(number(slot as i32 + 1).units());
    text.push(wide!("　"), false);
    let name = LIBRARY[slot].get().name;
    text.push(
        if name.empty() {
            wide!("＋ 空き枠")
        } else {
            name.units()
        },
        menu,
    );
    text
}
fn slots(base: u32) -> Handle {
    let menu = popup();
    if menu == 0 {
        return 0;
    }
    let mut empty = true;
    for (i, slot) in LIBRARY.iter().enumerate() {
        if base >= LOAD && slot.get().name.empty() {
            continue;
        }
        item(menu, base + i as u32, slot_label(i, true).as_ptr(), false);
        empty = false;
    }
    if empty {
        disabled(menu, w!("まだ保存した猫がいません"))
    }
    menu
}
pub(super) fn library_menu(parent: Handle) {
    let menu = popup();
    if menu == 0 {
        return;
    }
    for (base, verb) in [(SAVE, wide!("を保存")), (LOAD, wide!("を切り替え"))] {
        for i in 0..2 {
            submenu(
                menu,
                slots(base + (i * SLOTS) as u32),
                label(i, true, verb).as_ptr(),
            )
        }
        divider(menu);
    }
    submenu(menu, slots(DELETE), w!("保存した猫を削除"));
    submenu(parent, menu, LIB_TITLE);
}
fn edit_menus(menu: Handle) {
    let images = popup();
    if images != 0 {
        for i in 0..2 {
            let img = IMAGES[i].get();
            item(
                images,
                1300 + i as u32,
                label(i, true, wide!("の画像を選ぶ…")).as_ptr(),
                img.count > 0 || img.source.origin as usize != i,
            );
        }
        divider(images);
        item(images, 1302, w!("1匹目の画像を元に戻す"), false);
        item(images, 1303, w!("2匹目の画像を元に戻す"), false);
        divider(images);
        item(images, 1304, w!("画像の作り方…"), false);
        submenu(menu, images, CHOOSE);
    }
    let names = popup();
    if names != 0 {
        for i in 0..2 {
            item(
                names,
                1310 + i as u32,
                label(i, true, wide!("…")).as_ptr(),
                false,
            )
        }
        submenu(menu, names, RENAME);
    }
}

const STARTUP: u32 = 1011;

fn startup_item(menu: Handle) -> Registration {
    let startup = autostart::registration();
    let text = match startup {
        Registration::Other { .. } => w!("Windowsと同時に起動（別の登録あり）…"),
        Registration::Unavailable => w!("Windowsと同時に起動（確認できません）"),
        _ => w!("Windowsと同時に起動"),
    };
    if startup == Registration::Unavailable {
        disabled(menu, text);
    } else {
        item(menu, STARTUP, text, startup == Registration::Current);
    }
    startup
}

fn choose_item(menu: Handle, point: Point, startup: &Registration) {
    const TPM_RIGHTBUTTON: u32 = 2;
    const TPM_NONOTIFY: u32 = 0x80;
    const TPM_RETURNCMD: u32 = 0x100;
    let hwnd = CONTROLLER.get();
    let selected = unsafe {
        SetForegroundWindow(hwnd);
        // Return the item without posting a second WM_COMMAND. Keep the
        // registration that produced the check mark until the choice is known.
        let id = TrackPopupMenu(
            menu,
            TPM_RIGHTBUTTON | TPM_NONOTIFY | TPM_RETURNCMD,
            point.x,
            point.y,
            0,
            hwnd,
            null(),
        );
        PostMessageW(hwnd, 0, 0, 0);
        DestroyMenu(menu);
        id
    };
    if selected > 0 && READY.get() != 0 {
        if selected as u32 == STARTUP {
            modal_command(STARTUP, Some(startup));
        } else {
            unsafe { PostMessageW(hwnd, COMMAND, selected as usize, 0) };
        }
    }
}

pub(super) fn context_menu(cat: usize) {
    let mut point = Point::default();
    if MODAL.get() || READY.get() == 0 || unsafe { GetCursorPos(&mut point) == 0 } {
        return;
    }
    let menu = popup();
    if menu == 0 {
        return;
    }
    let s = SETTINGS.get();
    disabled(menu, title(true).as_ptr());
    disabled(menu, w!("ネコシステム社・歩行とくつろぎ"));
    divider(menu);
    item(menu, GALLERY + cat as u32, w!("保存した猫の一覧…"), false);
    library_menu(menu);
    edit_menus(menu);
    divider(menu);
    for i in 0..2 {
        item(
            menu,
            1001 + i as u32,
            label(i, false, wide!("を表示")).as_ptr(),
            PETS[i].get().visible != 0,
        )
    }
    item(menu, 1003, w!("動きを一時停止"), s.paused != 0);
    item(menu, 1004, w!("クリックをすり抜ける"), s.through != 0);
    for i in 0..2 {
        submenu(menu, actions(i), label(i, false, wide!("の動作")).as_ptr())
    }
    for (base, name, selected, choices) in [
        (
            1005,
            w!("大きさ"),
            s.size,
            [w!("小さめ"), w!("ふつう"), w!("大きめ")],
        ),
        (
            1008,
            w!("動く速さ"),
            s.speed,
            [w!("ゆっくり"), w!("ふつう"), w!("元気")],
        ),
    ] {
        let sub = popup();
        if sub != 0 {
            for (i, text) in choices.into_iter().enumerate() {
                item(sub, base + i as u32, text, selected == i as i32)
            }
            submenu(menu, sub, name);
        }
    }
    divider(menu);
    let startup = startup_item(menu);
    item(menu, 1012, w!("全画面中は隠す"), s.auto_hide != 0);
    item(menu, 1013, w!("2匹を呼び戻す"), false);
    divider(menu);
    let updates = popup();
    if updates != 0 {
        disabled(updates, update::status().as_ptr());
        divider(updates);
        item(updates, update::TOGGLE, w!("自動更新"), update::enabled());
        if update::can_check() {
            item(updates, update::CHECK, w!("今すぐ確認"), false);
        } else {
            disabled(updates, w!("今すぐ確認"));
        }
        submenu(menu, updates, w!("アップデート"));
    }
    item(menu, 1200, w!("バージョン情報…"), false);
    item(menu, 1014, w!("終了"), false);
    choose_item(menu, point, &startup);
}

#[path = "dialogs.rs"]
mod dialogs;
pub(super) use dialogs::{about, cat_command};

// Keep all commands that may re-enter the controller under the same guard.
fn modal_command(id: u32, shown: Option<&Registration>) -> bool {
    if MODAL.0.replace(true) {
        return true;
    }
    let handled = match id {
        1014 => {
            update::begin_exit();
            unsafe { DestroyWindow(CONTROLLER.get()) };
            true
        }
        STARTUP => {
            toggle_startup(shown);
            true
        }
        _ => about(id) || update::command(id) || cat_command(id),
    };
    MODAL.set(false);
    handled
}

pub(super) fn command(id: u32) {
    if modal_command(id, None) {
        return;
    }
    // Charge elapsed time to the previous pause, action and visibility state.
    update();
    if dispatch(id) {
        visibility();
        return;
    }
    match id {
        1001 | 1002 => PETS[(id - 1001) as usize].edit(|p| p.visible ^= 1),
        1003 => SETTINGS.edit(|s| s.paused ^= 1),
        1004 => SETTINGS.edit(|s| s.through ^= 1),
        1005..=1007 => {
            if !resize((id - 1005) as i32) {
                return;
            }
        }
        1008..=1010 => SETTINGS.edit(|s| s.speed = (id - 1008) as i32),
        1012 => SETTINGS.edit(|s| s.auto_hide ^= 1),
        1013 => {
            if !reset() {
                return;
            }
        }
        _ => return,
    }
    visibility();
    save_interactive();
}
