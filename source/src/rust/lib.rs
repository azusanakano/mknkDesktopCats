//! The desktop links this core statically. All Windows handles, heap
//! allocations and GDI objects remain owned by the UI thread in main.c.
#![cfg_attr(not(test), no_std)]
#![deny(unsafe_op_in_unsafe_fn)]

mod behavior;
mod gait;
mod gesture;
mod heart;
mod motion;
mod sprites;

use core::{mem::MaybeUninit, slice};
use gesture::Pixel;
use sprites::{COUNT, FRAME_BYTES, SIDE, Sprites};

#[cfg(not(test))]
#[panic_handler]
fn panic(_: &core::panic::PanicInfo<'_>) -> ! {
    unsafe extern "C" {
        fn abort() -> !;
    }
    // SAFETY: The freestanding EXE supplies a non-returning ExitProcess
    // adapter. Host C tests use the C runtime's abort.
    unsafe { abort() }
}

// SAFETY: For the duration of the call, input points to the immutable PE
// resource and output (if supplied) to a distinct, zero-initialized heap block.
// A null output with zero length requests directory validation before allocation.
#[unsafe(no_mangle)]
unsafe extern "C" fn sprite_decode(
    input: *const u8,
    len: usize,
    output: *mut u8,
    capacity: usize,
) -> i32 {
    if input.is_null() || len > isize::MAX as usize {
        return 0;
    }
    let Ok(bundle) = Sprites::parse(unsafe { slice::from_raw_parts(input, len) }) else {
        return 0;
    };
    if output.is_null() {
        return (capacity == 0) as i32;
    }
    if capacity != FRAME_BYTES * COUNT {
        return 0;
    }
    let dest = unsafe { slice::from_raw_parts_mut(output, capacity) };
    bundle.decode_all(dest).is_ok() as i32
}

// SAFETY: The caller provides one immutable 425-square BGRA source frame
// and a separate writable size-square cache slot or DIB. Pixel alignment is 1.
#[unsafe(no_mangle)]
unsafe extern "C" fn gesture_render(
    output: *mut MaybeUninit<Pixel>,
    input: *const Pixel,
    size: i32,
    direction: i32,
    cat: i32,
    pose: i32,
) {
    if output.is_null() || input.is_null() || !(1..=SIDE as i32).contains(&size) {
        return;
    }
    let size = size as usize;
    let src = unsafe { slice::from_raw_parts(input, SIDE * SIDE) };
    let dest = unsafe { slice::from_raw_parts_mut(output, size * size) };
    gesture::render(src, size, direction < 0, cat != 0, pose, |i, pixel| {
        dest[i].write(pixel);
    });
}

// SAFETY: The complete DIB has already been initialized by rendering or
// copying a cache slot. Only the UI thread accesses it during this call.
#[unsafe(no_mangle)]
unsafe extern "C" fn draw_heart(output: *mut Pixel, size: i32) {
    if output.is_null() || !(1..=SIDE as i32).contains(&size) {
        return;
    }
    let size = size as usize;
    heart::draw(
        unsafe { slice::from_raw_parts_mut(output, size * size) },
        size,
    );
}
