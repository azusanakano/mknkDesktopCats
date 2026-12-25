use super::*;
use crate::text::NAME_LIMIT;

pub(crate) fn about(id: u32) -> bool {
    if id != 1200 {
        return false;
    }
    tell(
        w!(concat!(
            "ゆりちゃん ＆ オニャンコポン\nバージョン: ",
            env!("CATS_VERSION"),
            "\nWindows x64\n\nネコシステム社"
        )),
        w!("バージョン情報"),
    );
    true
}

const NAME_EDIT: i32 = 100;
const EM_SETLIMITTEXT: u32 = 0xc5;
const WM_GETTEXTLENGTH: u32 = 0x0e;

fn init_name(dialog: Handle, cat: usize, after_image: bool) -> bool {
    // Zero means the dialog lost its target. Never treat it as cat one.
    if !bind_dialog(dialog, cat as isize + 1) {
        return false;
    }
    let mut prompt = Label::from(if cat == 0 {
        wide!("1匹目の")
    } else {
        wide!("2匹目の")
    });
    if after_image {
        prompt.push(wide!("画像を変更しました。名前も変更できます。"), false);
        if unsafe { SetDlgItemTextW(dialog, 2, w!("名前はそのまま")) } == 0 {
            return false;
        }
    } else {
        prompt.push(wide!("名前を入力してください。"), false);
    }
    let mut hint = Label::from(wide!("空欄で保存すると「"));
    hint.push(ORIGINAL[cat], false);
    hint.push(wide!("」に戻ります。"), false);
    unsafe {
        SendDlgItemMessageW(dialog, NAME_EDIT, EM_SETLIMITTEXT, NAME_LIMIT, 0);
        SetDlgItemTextW(dialog, 101, prompt.as_ptr()) != 0
            && SetDlgItemTextW(dialog, 102, hint.as_ptr()) != 0
            && SetDlgItemTextW(dialog, NAME_EDIT, current(cat).as_ptr()) != 0
    }
}

// Zero characters can mean either an intentional reset or a failed read.
// Require the Unicode edit to write the terminator at its reported length.
fn read_name_input(dialog: Handle) -> Option<Wide<{ NAME_LIMIT + 2 }>> {
    let mut text = [u16::MAX; NAME_LIMIT + 2];
    let length = unsafe { SendDlgItemMessageW(dialog, NAME_EDIT, WM_GETTEXTLENGTH, 0, 0) };
    let n = unsafe { GetDlgItemTextW(dialog, NAME_EDIT, text.as_mut_ptr(), text.len() as i32) }
        as usize;
    if unsafe { GetDlgItem(dialog, NAME_EDIT) } == 0
        || n as isize != length
        || text.get(n) != Some(&0)
    {
        return None;
    }
    Some(Wide(text))
}

// None keeps the edit open for another save attempt.
fn submit_name(dialog: Handle) -> Option<isize> {
    let warn = |text| {
        message(dialog, text, RENAME, 0);
    };
    let target = unsafe { GetWindowLongPtrW(dialog, USER_DATA) };
    if !(1..=2).contains(&target) {
        warn(w!(
            "名前を変更する猫を確認できませんでした。もう一度開いてください。"
        ));
        return Some(2);
    }
    let Some(input) = read_name_input(dialog) else {
        warn(w!(
            "入力した名前を読み取れませんでした。もう一度「保存」を押してください。"
        ));
        return None;
    };
    match rename(target as usize - 1, input.units()) {
        OK => return Some(1),
        LIVE_CHANGED => {
            warn(LIVE_WARNING);
            return Some(2);
        }
        MISSING => warn(w!(
            "名前を保存できませんでした。設定フォルダーをご確認ください。"
        )),
        _ => warn(w!("名前を短くして、改行を入れずに入力してください。")),
    }
    None
}

extern "win64" fn name_proc(dialog: Handle, msg: u32, wp: usize, lp: isize) -> isize {
    let id = wp as u16;
    let result = match msg {
        INIT => (!init_name(dialog, lp as usize & 1, lp >= 2)).then_some(-1),
        CLOSE => Some(2),
        COMMAND if id == 2 || READY.get() == 0 => Some(2),
        COMMAND if id == 1 => submit_name(dialog),
        _ => return 0,
    };
    if let Some(result) = result {
        unsafe {
            EndDialog(dialog, result);
        }
    }
    1
}

fn prompt(cat: usize, after_image: bool) {
    let arg = cat as isize + if after_image { 2 } else { 0 };
    if unsafe { DialogBoxParamW(INSTANCE.get(), 101 as W, CONTROLLER.get(), name_proc, arg) } == -1
    {
        tell(w!("名前の入力画面を開けませんでした。"), RENAME);
    }
}
const LIVE_WARNING: W = w!(
    "表示中の猫の名前か画像の設定が変わったため、操作を中止しました。アプリを再起動して確認してください。"
);
fn change_image(cat: usize, reset: bool) {
    let mut file = Wide::default();
    let status = if PROFILE.get().empty() {
        SAVE_ERROR
    } else if reset {
        set_image(cat, null())
    } else {
        // The picker runs a nested message loop. Shutdown can finish before it returns.
        match png::choose(cat, &mut file) {
            _ if READY.get() == 0 => return,
            MISSING => return,
            OK => set_image(cat, file.as_ptr()),
            _ => READ_ERROR,
        }
    };
    if status == OK {
        if !reset {
            prompt(cat, true)
        }
        return;
    }
    tell(
        match status {
            LIVE_CHANGED => LIVE_WARNING,
            -2 => w!(
                "背景が透明になっていないか、猫が見えません。AIに「背景を透明にしたPNGで」と頼んでください。"
            ),
            -4 => w!(
                "コマの配置を確認してください。横長（2対1）は4列×2段、縦長（1対2）は4列×8段で16番目だけ空欄です。1枚絵は正方形がおすすめです。"
            ),
            SAVE_ERROR => w!(
                "画像の設定を保存できませんでした。保存先の空き容量と書き込み権限を確認してください。"
            ),
            _ => w!(
                "画像を読み込めませんでした。縦横64〜4096ピクセル、32MB以内の透過PNGを選んでください。"
            ),
        },
        CHOOSE,
    );
}
fn confirm(slot: usize, replacement: Option<Name>) -> bool {
    let mut text = slot_label(slot, false);
    if let Some(name) = replacement {
        text.push(wide!("\n\nこの保存枠を「"), false);
        text.push(name.units(), false);
        text.push(wide!("」の画像と名前で上書きしますか？"), false);
    } else {
        text.push(
            wide!("\n\n保存した画像と名前を削除しますか？\n表示中の猫はそのままです。"),
            false,
        );
    }
    message(CONTROLLER.get(), text.as_ptr(), LIB_TITLE, 4 | 0x100) == 6 && READY.get() != 0
}
fn library_command(id: u32, snapshot: Option<Snapshot>) {
    let slot = (id - SAVE) as usize % SLOTS;
    let occupied = !LIBRARY[slot].get().name.empty();
    let result = if id < LOAD {
        let cat = (id - SAVE) as usize / SLOTS;
        if occupied && !confirm(slot, Some(current(cat))) {
            return;
        }
        let result = save_slot(slot, cat);
        if result == OK {
            let mut text = slot_label(slot, false);
            text.push(wide!("\n\n画像と名前を保存しました。\n「保存した猫の一覧」で画像をクリックすると切り替えられます。"),false);
            tell(text.as_ptr(), LIB_TITLE);
        }
        result
    } else if !occupied {
        return;
    } else if id < DELETE {
        select((id - LOAD) as usize / SLOTS, slot, snapshot)
    } else if confirm(slot, None) {
        delete(slot)
    } else {
        return;
    };
    if result <= 0 {
        tell(
            if result == LIVE_CHANGED {
                LIVE_WARNING
            } else if result == SLOT_CHANGED {
                w!(
                    "保存枠の情報が変わったため、操作を中止しました。アプリを再起動して、保存した猫を確認してください。"
                )
            } else if result == IMAGE_CHANGED && id < LOAD {
                w!(
                    "表示中の猫の画像ファイルが変わったため、保存を中止しました。「猫の画像を変更」から画像を選び直してください。"
                )
            } else if result == IMAGE_CHANGED {
                w!("一覧の表示後に画像が変わりました。もう一度一覧を開き、画像を確認してください。")
            } else if result == SAVE_ERROR {
                w!(
                    "保存できませんでした。空き容量と設定フォルダーへの書き込み権限を確認してください。"
                )
            } else {
                w!(
                    "画像を読み込めませんでした。表示中の猫は変わりません。元のPNGから画像を選び直してください。"
                )
            },
            LIB_TITLE,
        );
    }
}
pub(crate) fn cat_command(id: u32) -> bool {
    match id {
        1300..=1303 => change_image((id & 1) as usize, id >= 1302),
        1304 => tell(
            w!(
                "猫の写真を画像生成AIに渡し、次のように頼んでください。\n\n「写真の猫を右向きの全身イラストにしてください。背景は透明、正方形のPNGで、猫は1匹だけ。耳としっぽも入れてください。」\n\n保存したPNGを「猫の画像を変更」から選びます。1枚絵は同じ姿で移動します。足も動かすには、同梱の「猫の着せ替え」フォルダーの見本と依頼文を使えます。"
            ),
            w!("画像の作り方"),
        ),
        1310 | 1311 => prompt((id & 1) as usize, false),
        SAVE..END => library_command(id, None),
        GALLERY | 1471 => {
            if let Some(choice) = gallery::open((id - GALLERY) as usize) {
                if READY.get() != 0 {
                    library_command(LOAD + choice.index as u32, Some(choice.snapshot))
                }
            }
        }
        _ => return false,
    }
    true
}
