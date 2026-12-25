//! Frame ownership, optional scale cache and layered-window presentation.
use super::*;
use crate::gesture::Pixel;
use core::{mem::MaybeUninit, slice};

// SAFETY: The caller provides one immutable 425-square BGRA source frame
// and a separate writable size-square cache slot or DIB. Pixel alignment is 1.
unsafe fn gesture_render(
    output: *mut MaybeUninit<Pixel>,
    input: *const Pixel,
    size: i32,
    left: bool,
    second: bool,
    pose: i32,
) {
    if output.is_null() || input.is_null() || !(1..=SIDE as i32).contains(&size) {
        return;
    }
    let size = size as usize;
    let src = unsafe { slice::from_raw_parts(input, SIDE * SIDE) };
    let dest = unsafe { slice::from_raw_parts_mut(output, size * size) };
    gesture::render(src, size, left, second, pose, |i, pixel| {
        dest[i].write(pixel);
    });
}

// SAFETY: The complete DIB has already been initialized by rendering or
// copying a cache slot. Only the UI thread accesses it during this call.
unsafe fn draw_heart(output: *mut Pixel, size: i32) {
    if output.is_null() || !(1..=SIDE as i32).contains(&size) {
        return;
    }
    let size = size as usize;
    crate::heart::draw(
        unsafe { slice::from_raw_parts_mut(output, size * size) },
        size,
    );
}

const BASE: usize = 15;
const RUN: usize = 16;
local!(BUNDLE:*mut u8=null_mut());
local!(FRAMES:[[*mut u8;BASE];2]=[[null_mut();BASE];2]);
local!(RUN_FRAMES:[[*mut u8;RUN];2]=[[null_mut();RUN];2]);

pub(super) fn decode(blob: &[u8]) -> bool {
    if !BUNDLE.get().is_null() {
        return false;
    }
    let Ok(sprites) = Sprites::parse(blob) else {
        return false;
    };
    let len = FRAME_BYTES * COUNT;
    let Some(block) = Block::new(HEAP.get(), len) else {
        return false;
    };
    // SAFETY: allocation is zeroed and exclusive until we publish the slots.
    let dst = unsafe { core::slice::from_raw_parts_mut(block.ptr, len) };
    if sprites.decode_all(dst).is_err() {
        return false;
    }
    let frame = |i: usize| block.ptr.wrapping_add(i * FRAME_BYTES);
    FRAMES.set(core::array::from_fn(|i| {
        core::array::from_fn(|j| frame(i * BASE + j))
    }));
    RUN_FRAMES.set(core::array::from_fn(|i| {
        core::array::from_fn(|j| frame(2 * BASE + i * RUN + j))
    }));
    BUNDLE.set(block.take());
    true
}
pub(super) fn free_sprites() {
    clear_images();
    FRAMES.set([[null_mut(); BASE]; 2]);
    RUN_FRAMES.set([[null_mut(); RUN]; 2]);
    free(BUNDLE.0.replace(null_mut()));
}

impl Image {
    pub(super) fn has_gestures(self) -> bool {
        // Only the full template has anchors for the face, eyes and keyboard.
        matches!(self.count, 0 | 31)
    }

    fn frames(self) -> usize {
        if self.count == 0 {
            BASE + RUN
        } else {
            self.count as usize
        }
    }
    fn index(self, frame: usize) -> usize {
        match self.count {
            1 => 0,
            8 if frame >= BASE => (frame - BASE) / 2,
            8 if frame >= 8 => 0,
            _ => frame,
        }
    }
    pub(super) fn frame(self, index: usize) -> *const u8 {
        if self.count > 0 {
            return self.pixels.wrapping_add(self.index(index) * FRAME_BYTES);
        }
        let cat = self.source.origin as usize;
        if index < BASE {
            FRAMES.get()[cat][index]
        } else {
            RUN_FRAMES.get()[cat][index - BASE]
        }
    }
}
pub(super) fn cache(pet: &Window, side: i32) {
    let p = pet.get();
    let image = IMAGES[p.id as usize].get();
    let bytes = side as usize * side as usize * 4;
    let count = image.frames();
    pet.edit(|p| p.cache = null_mut());
    free(p.cache);
    let Some(block) = Block::new(HEAP.get(), 2 * count * bytes) else {
        return;
    };
    for i in 0..count * 2 {
        // Every direction/frame pair owns a distinct complete output slot.
        unsafe {
            gesture_render(
                block.ptr.add(i * bytes).cast(),
                image.frame(i % count).cast(),
                side,
                i >= count,
                image.source.origin != 0,
                0,
            )
        }
    }
    pet.edit(|p| p.cache = block.take());
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub(super) struct Surface {
    dc: Handle,
    bitmap: Handle,
    previous: Handle,
    pub pixels: *mut u8,
    pub side: i32,
}
impl Surface {
    fn release(self) {
        unsafe {
            if self.previous != 0 {
                SelectObject(self.dc, self.previous);
            }
            if self.dc != 0 {
                DeleteDC(self.dc);
            }
            if self.bitmap != 0 {
                DeleteObject(self.bitmap);
            }
        }
    }
    // Build on a separate DC. A selection failure cannot unseat a live DIB.
    pub fn prepare(side: i32) -> Option<Self> {
        let mut s = Self {
            side,
            ..Self::default()
        };
        unsafe {
            let screen = GetDC(0);
            if screen == 0 {
                return None;
            }
            s.dc = CreateCompatibleDC(screen);
            if s.dc != 0 {
                s.bitmap =
                    CreateDIBSection(screen, &BitmapInfo::square(side), 0, &mut s.pixels, 0, 0);
            }
            ReleaseDC(0, screen);
            if s.bitmap != 0 && !s.pixels.is_null() {
                s.previous = SelectObject(s.dc, s.bitmap);
            }
        }
        if s.previous == 0 {
            s.release();
            None
        } else {
            Some(s)
        }
    }
    fn install(self, pet: &Window) {
        pet.get().surface.release();
        pet.edit(|p| {
            p.surface = self;
            p.rendered = 0;
        });
        cache(pet, self.side);
    }
}

pub(super) fn create_surface(pet: &Window, side: i32) -> bool {
    let Some(s) = Surface::prepare(side) else {
        return false;
    };
    s.install(pet);
    true
}
pub(super) fn destroy_surface(pet: &Window) {
    let p = pet.get();
    free(p.cache);
    p.surface.release();
    pet.edit(|p| {
        p.cache = null_mut();
        p.surface = Surface::default();
        p.presented_side = 0;
        p.rendered = 0;
    });
}

pub(super) fn resize(index: i32) -> bool {
    let old = size();
    let new = SIZES[index as usize];
    if old == new {
        return true;
    }
    let Some(first) = Surface::prepare(new) else {
        return false;
    };
    let Some(second) = Surface::prepare(new) else {
        first.release();
        return false;
    };
    cancel_drags();
    SETTINGS.edit(|s| s.size = index);
    for (pet, s) in PETS.iter().zip([first, second]) {
        s.install(pet);
        pet.edit(|p| {
            p.motion.x += (old - new) / 2;
            p.motion.base_y += ground(old) - ground(new);
            p.motion.y = p.motion.base_y;
        });
        clamp(pet);
    }
    true
}

// A DIB is scratch space. A failed upload, or a resize before the first
// paint, can leave it different from the layer that still receives clicks.
// Keep the last accepted silhouette out of Pet so copying Pet stays cheap.
fn hit_mask(cat: usize) -> &'static [Cell<bool>] {
    const MAX: usize = SIZES[2] as usize;
    static MASKS: [Local<[bool; MAX * MAX]>; 2] = [const { Local::new([false; MAX * MAX]) }; 2];
    let cells: &Cell<[bool]> = &MASKS[cat].0;
    cells.as_slice_of_cells()
}

impl Pet {
    fn remember_mask(&mut self) {
        let side = self.surface.side as usize;
        // SAFETY: the installed DIB was fully initialized for this upload.
        // No Windows calls occur while borrowing its pixels.
        let pixels =
            unsafe { slice::from_raw_parts(self.surface.pixels.cast::<Pixel>(), side * side) };
        for (hit, pixel) in hit_mask(self.id as usize).iter().zip(pixels) {
            hit.set(pixel[3] >= crate::cat_image::VISIBLE_ALPHA);
        }
        self.presented_side = self.surface.side;
    }

    pub(super) fn covers(&self, x: i32, y: i32) -> bool {
        let side = self.presented_side;
        (0..side).contains(&x)
            && (0..side).contains(&y)
            && hit_mask(self.id as usize)[(y * side + x) as usize].get()
    }
}

pub(super) fn render(pet: &Window) {
    let p = pet.get();
    if p.hwnd == 0 || p.visible == 0 || HIDDEN.get() != 0 {
        return;
    }
    let side = size();
    if (p.surface.pixels.is_null() || p.surface.side != side) && !create_surface(pet, side) {
        return;
    }
    let p = pet.get();
    let image = IMAGES[p.id as usize].get();
    let m = p.motion;
    let state = m.behavior.state;
    let frame = image.index(if gait::uses_run_gait(state, SETTINGS.get().speed) {
        BASE + gait::run_pose(&m.gait) as usize
    } else {
        m.frame.clamp(0, BASE as i32 - 1) as usize
    });
    let pose = if image.has_gestures() {
        gesture::gesture_pose(state, m.behavior.elapsed)
    } else {
        0
    };
    let hearts = i32::from(m.love_ticks > 0);
    let dest = Point { x: m.x, y: m.y };
    let same = p.rendered != 0
        && p.frame == frame as i32
        && p.pose == pose
        && p.direction == m.direction
        && p.hearts == hearts;
    if same && p.position.x == m.x && p.position.y == m.y {
        return;
    }
    let ok = if same {
        // A move alone reuses the compositor's existing pixels.
        unsafe { UpdateLayeredWindow(p.hwnd, 0, &dest, null(), 0, null(), 0, null(), 0) }
    } else {
        let out = p.surface.pixels;
        // SAFETY: the installed DIB and each cache slot are side² BGRA pixels.
        // The immutable frame is distinct and lives until the next menu command.
        unsafe {
            if pose == 0 && !p.cache.is_null() {
                let len = side as usize * side as usize * 4;
                let i = frame + if m.direction < 0 { image.frames() } else { 0 };
                core::ptr::copy_nonoverlapping(p.cache.add(i * len), out, len);
            } else {
                gesture_render(
                    out.cast(),
                    image.frame(frame).cast(),
                    side,
                    m.direction < 0,
                    image.source.origin != 0,
                    pose,
                );
            }
            if hearts != 0 {
                draw_heart(out.cast(), side);
            }
            UpdateLayeredWindow(
                p.hwnd,
                0,
                &dest,
                &Point { x: side, y: side },
                p.surface.dc,
                &Point::default(),
                0,
                &[0, 0, 255, 1],
                2,
            )
        }
    };
    // A synchronous callback may have replaced the drawing surface.
    if pet.get().surface.pixels != p.surface.pixels {
        return;
    }
    pet.edit(|p| {
        p.rendered = i32::from(ok != 0);
        if ok != 0 {
            if !same {
                p.remember_mask();
            }
            p.position = dest;
            p.frame = frame as i32;
            p.pose = pose;
            p.direction = m.direction;
            p.hearts = hearts;
        }
    });
}
