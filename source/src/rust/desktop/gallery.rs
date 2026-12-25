//! The dialog owns its thumbnails. Decode at most one saved sheet per timer
//! tick and free it before loading the next. No live cat or INI changes here.
use super::*;
use crate::catalog::{FIRST, Grid, THUMB, thumbnail};
use core::cell::OnceCell;

imports! {
    CheckRadioButton(Handle,i32,i32,i32)->i32;
    IsDlgButtonChecked(Handle,i32)->u32;
    EnableWindow(Handle,i32)->i32;
    InvalidateRect(Handle,*const Rect,i32)->i32;
    DrawTextW(Handle,W,i32,*mut Rect,u32)->i32;
    DrawFocusRect(Handle,*const Rect)->i32;
    SetTextColor(Handle,u32)->u32;
    SetBkMode(Handle,i32)->i32;
    SetStretchBltMode(Handle,i32)->i32;
    SetBrushOrgEx(Handle,i32,i32,*mut Point)->i32;
    CreateSolidBrush(u32)->Handle;
    CreateRoundRectRgn(i32,i32,i32,i32,i32,i32)->Handle;
    FillRgn(Handle,Handle,Handle)->i32;
    StretchDIBits(Handle,i32,i32,i32,i32,i32,i32,i32,i32,*const u8,*const BitmapInfo,u32,u32)->i32;
}

const LOAD_TIMER: usize = 2;
const CAPTION: W = w!("保存した猫の一覧");
struct Preview {
    thumbnail: Block,
    snapshot: Snapshot,
}
struct Card {
    slot: usize,
    preview: OnceCell<Option<Preview>>,
}
impl Card {
    fn load(&self) -> Option<Preview> {
        let source = LIBRARY[self.slot].get().source;
        if source.origin >= 2 {
            return None;
        }
        let heap = HEAP.get();
        let decoded;
        let (first, snapshot) = if source.file == 0 {
            (
                FRAMES.get()[source.origin as usize][0],
                Snapshot::Builtin(source.origin),
            )
        } else {
            let path = Target::Slot(self.slot).path(source.file);
            decoded = png::open(path.as_ptr()).ok()?;
            (decoded.pixels.ptr, Snapshot::Png(decoded.id))
        };
        if first.is_null() {
            return None;
        }
        let out = Block::new(heap, THUMB * THUMB * 4)?;
        // Read the first complete frame while its owner is still alive.
        let src =
            unsafe { core::slice::from_raw_parts(first.cast::<gesture::Pixel>(), SIDE * SIDE) };
        let dest = unsafe {
            core::slice::from_raw_parts_mut(out.ptr.cast::<gesture::Pixel>(), THUMB * THUMB)
        };
        for (pixel, value) in dest.iter_mut().zip(thumbnail(src)) {
            *pixel = value;
        }
        Some(Preview {
            thumbnail: out,
            snapshot,
        })
    }
    fn enabled(&self) -> bool {
        matches!(self.preview.get(), Some(Some(_)))
    }
    fn name(&self) -> Name {
        LIBRARY[self.slot].get().name
    }
}
struct Gallery {
    target: usize,
    grid: Grid,
    cards: [Card; SLOTS],
    choice: Cell<Option<usize>>,
}
const TARGETS: [i32; 2] = [200, 201];

// Both initialization and a later click require exactly one selected cat.
fn selected_target(hwnd: Handle) -> Option<usize> {
    match TARGETS.map(|id| unsafe { IsDlgButtonChecked(hwnd, id) }) {
        [1, 0] => Some(0),
        [0, 1] => Some(1),
        _ => None,
    }
}

impl Gallery {
    fn get(&self, id: i32) -> Option<&Card> {
        self.cards.get(self.grid.slot(id)?)
    }
    fn init_targets(&self, hwnd: Handle) -> bool {
        for (i, id) in TARGETS.into_iter().enumerate() {
            let mut text = label(i, true, &[]);
            if PETS[i].get().visible == 0 {
                text.push(wide!("  非表示"), false)
            }
            if unsafe { SetDlgItemTextW(hwnd, id, text.as_ptr()) } == 0 {
                return false;
            }
        }
        unsafe {
            CheckRadioButton(hwnd, TARGETS[0], TARGETS[1], TARGETS[self.target]) != 0
                && selected_target(hwnd) == Some(self.target)
        }
    }

    fn init(&self, hwnd: Handle) -> bool {
        if !self.init_targets(hwnd) {
            return false;
        }
        unsafe {
            for i in 0..self.grid.count.max(4).next_multiple_of(4) {
                let id = FIRST + i as i32;
                let button = GetDlgItem(hwnd, id);
                if let Some(card) = self.get(id) {
                    if button == 0 {
                        return false;
                    }
                    let mut text = Label::from(number(card.slot as i32 + 1).units());
                    text.push(wide!("　"), false);
                    text.push(card.name().units(), true);
                    if SetDlgItemTextW(hwnd, id, text.as_ptr()) == 0 {
                        return false;
                    }
                    EnableWindow(button, 0);
                } else if button != 0 {
                    ShowWindow(button, 0);
                }
            }
            if SetTimer(hwnd, LOAD_TIMER, 15, 0) == 0 {
                while self.load_next(hwnd) {}
            }
        }
        true
    }
    fn load_next(&self, hwnd: Handle) -> bool {
        for (i, &slot) in self.grid.slots().iter().enumerate() {
            let card = &self.cards[slot];
            if card.preview.get().is_some() {
                continue;
            }
            unsafe {
                let control = GetDlgItem(hwnd, FIRST + i as i32);
                if control == 0 {
                    EndDialog(hwnd, -1);
                    return false;
                }
                let _ = card.preview.set(card.load());
                EnableWindow(control, card.enabled() as i32);
                InvalidateRect(control, null(), 0);
            }
            return i + 1 < self.grid.count;
        }
        false
    }
}

fn rounded(dc: Handle, r: Rect, radius: i32, color: u32) {
    unsafe {
        let region = CreateRoundRectRgn(r.left, r.top, r.right + 1, r.bottom + 1, radius, radius);
        let brush = CreateSolidBrush(color);
        if brush != 0 && region != 0 {
            FillRgn(dc, region, brush);
        }
        if brush != 0 {
            DeleteObject(brush);
        }
        if region != 0 {
            DeleteObject(region);
        }
    }
}
fn inset(r: Rect, n: i32) -> Rect {
    Rect {
        left: r.left + n,
        top: r.top + n,
        right: r.right - n,
        bottom: r.bottom - n,
    }
}
fn text(dc: Handle, mut rect: Rect, label: W, color: u32) {
    unsafe {
        let old = SetTextColor(dc, color);
        // Centered, one line, literal ampersands, ellipsis for long names.
        DrawTextW(dc, label, -1, &mut rect, 1 | 4 | 0x20 | 0x800 | 0x8000);
        SetTextColor(dc, old);
    }
}
fn paint(card: &Card, item: &DrawItem) {
    let dc = item.dc;
    let rect = item.rect;
    let width = rect.right - rect.left;
    let height = rect.bottom - rect.top;
    let line = height / 5;
    let focus = item.state & 0x10 != 0;
    let accent = focus || item.state & (1 | 0x40) != 0;
    let old = unsafe { SetBkMode(dc, 1) };
    rounded(dc, rect, 14, if accent { 0x728134 } else { 0xdadcd6 });
    let inside = inset(rect, if accent { 2 } else { 1 });
    rounded(dc, inside, 12, 0xffffff);
    let face = Rect {
        bottom: inside.bottom - line,
        ..inside
    };
    if let Some(Some(image)) = card.preview.get() {
        let side = (face.bottom - face.top - 4).min(width - 8);
        let n = THUMB as i32;
        unsafe {
            // The default monochrome stretch combines colors with bitwise
            // AND. Use halftone filtering for photographic fur and edges.
            let mode = SetStretchBltMode(dc, 4);
            let mut origin = Point::default();
            SetBrushOrgEx(dc, 0, 0, &mut origin);
            StretchDIBits(
                dc,
                rect.left + (width - side) / 2,
                face.top + (face.bottom - face.top - side) / 2,
                side,
                side,
                0,
                0,
                n,
                n,
                image.thumbnail.ptr,
                &BitmapInfo::square(n),
                0,
                0xcc0020,
            );
            SetStretchBltMode(dc, mode);
            SetBrushOrgEx(dc, origin.x, origin.y, null_mut());
        }
    } else {
        text(
            dc,
            face,
            if card.preview.get().is_none() {
                w!("読み込み中…")
            } else {
                w!("画像なし")
            },
            0x4b537e,
        );
    }
    let badge = Rect {
        left: rect.left + 5,
        top: rect.top + 5,
        right: rect.left + 5 + line,
        bottom: rect.top + 5 + line * 3 / 4,
    };
    rounded(dc, badge, 10, 0xeaf3eb);
    text(dc, badge, number(card.slot as i32 + 1).as_ptr(), 0x4e6023);
    let name = Rect {
        top: face.bottom - 3,
        ..inset(inside, 5)
    };
    text(
        dc,
        name,
        card.name().as_ptr(),
        if card.enabled() { 0x343c26 } else { 0x747474 },
    );
    unsafe {
        if focus && item.state & 0x200 == 0 {
            DrawFocusRect(dc, &inset(rect, 4));
        }
        SetBkMode(dc, old);
    }
}

extern "win64" fn dialog(hwnd: Handle, msg: u32, wp: usize, lp: isize) -> isize {
    // DialogBoxParamW is synchronous. The shared state outlives this window.
    let ptr = if msg == INIT {
        lp
    } else {
        unsafe { GetWindowLongPtrW(hwnd, USER_DATA) }
    };
    let Some(view) = (unsafe { (ptr as *const Gallery).as_ref() }) else {
        return 0;
    };
    match msg {
        INIT => {
            if !bind_dialog(hwnd, lp) || !view.init(hwnd) {
                unsafe {
                    EndDialog(hwnd, -1);
                }
            }
        }
        0x113 if wp == LOAD_TIMER => {
            if !view.load_next(hwnd) {
                unsafe {
                    KillTimer(hwnd, LOAD_TIMER);
                }
            }
        }
        0x2b if lp != 0 => {
            let Some(card) = view.get(wp as i32) else {
                return 0;
            };
            paint(card, unsafe { &*(lp as *const DrawItem) });
        }
        CLOSE | COMMAND if msg == CLOSE || wp as u16 == 2 => unsafe {
            EndDialog(hwnd, 0);
        },
        COMMAND if wp >> 16 == 0 => {
            let Some(card) = view.get(wp as i32) else {
                return 0;
            };
            if card.enabled() {
                let Some(target) = selected_target(hwnd) else {
                    message(hwnd, w!("切り替える猫を1匹選んでください。"), CAPTION, 0);
                    return 1;
                };
                view.choice.set(view.grid.choice(wp as i32, target == 1));
                unsafe {
                    EndDialog(hwnd, 1);
                }
            }
        }
        _ => return 0,
    }
    1
}

// The dialog releases all thumbnails. Only the selected sheet identity escapes.
pub(super) struct Choice {
    pub index: usize,
    pub snapshot: Snapshot,
}

pub(super) fn open(target: usize) -> Option<Choice> {
    let grid = Grid::new(|i| !LIBRARY[i].get().name.empty());
    let Some(resource) = grid.resource() else {
        tell(
            w!(
                "まだ保存した猫がいません。\n\n「猫を保存・切り替え」で保存したい猫を選び、「＋ 空き枠」をクリックしてください。"
            ),
            CAPTION,
        );
        return None;
    };
    let view = Gallery {
        target,
        grid,
        cards: core::array::from_fn(|slot| Card {
            slot,
            preview: OnceCell::new(),
        }),
        choice: Cell::new(None),
    };
    let result = unsafe {
        DialogBoxParamW(
            INSTANCE.get(),
            resource as W,
            CONTROLLER.get(),
            dialog,
            &raw const view as isize,
        )
    };
    if result == -1 {
        tell(w!("一覧を開けませんでした。"), CAPTION);
    }
    if result != 1 {
        return None;
    }
    let index = view.choice.get()?;
    let snapshot = view.cards[index % SLOTS].preview.get()?.as_ref()?.snapshot;
    Some(Choice { index, snapshot })
}
