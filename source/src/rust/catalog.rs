//! Compact the occupied slots for display, retaining each original number.
//! The menu and the gallery share the same 2 × 12 command layout.
use crate::{gesture::Pixel, sprites::SIDE};
pub const SLOTS: usize = 12;
pub const THUMB: usize = 160;
pub const FIRST: i32 = 300;

pub struct Grid {
    slots: [usize; SLOTS],
    pub count: usize,
}
impl Grid {
    pub fn new(occupied: impl Fn(usize) -> bool) -> Self {
        let mut grid = Self {
            slots: [0; SLOTS],
            count: 0,
        };
        for i in 0..SLOTS {
            if occupied(i) {
                grid.slots[grid.count] = i;
                grid.count += 1;
            }
        }
        grid
    }
    pub fn slots(&self) -> &[usize] {
        &self.slots[..self.count]
    }
    pub fn slot(&self, control: i32) -> Option<usize> {
        self.slots()
            .get(control.checked_sub(FIRST)? as usize)
            .copied()
    }
    pub fn resource(&self) -> Option<usize> {
        match self.count {
            0 => None,
            1..=3 => Some(104 + self.count),
            _ => Some(101 + self.count.div_ceil(4)),
        }
    }
    pub fn choice(&self, control: i32, second: bool) -> Option<usize> {
        Some(usize::from(second) * SLOTS + self.slot(control)?)
    }
}

// Composite premultiplied BGRA on white. Average each source rectangle so
// fine contours survive the reduction. Every output pixel is initialized.
pub fn thumbnail(src: &[Pixel]) -> impl Iterator<Item = Pixel> + '_ {
    (0..THUMB * THUMB).map(move |index| {
        let (x, y) = (index % THUMB, index / THUMB);
        let mut sum = [0u32; 3];
        let mut count = 0;
        for sy in y * SIDE / THUMB..(y + 1) * SIDE / THUMB {
            for sx in x * SIDE / THUMB..(x + 1) * SIDE / THUMB {
                let p = src[sy * SIDE + sx];
                for c in 0..3 {
                    sum[c] += u32::from(p[c]) + 255 - u32::from(p[3]);
                }
                count += 1;
            }
        }
        [
            (sum[0] / count) as u8,
            (sum[1] / count) as u8,
            (sum[2] / count) as u8,
            255,
        ]
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_subset_keeps_slot_and_target() {
        for mask in 0..1u32 << SLOTS {
            let grid = Grid::new(|i| mask & (1 << i) != 0);
            for target in [false, true] {
                let mut slots = mask;
                let mut id = FIRST;
                while slots != 0 {
                    let slot = slots.trailing_zeros() as usize;
                    assert_eq!(
                        grid.choice(id, target),
                        Some(slot + if target { 12 } else { 0 })
                    );
                    slots &= slots - 1;
                    id += 1;
                }
                assert_eq!(grid.choice(id, target), None);
            }
            assert_eq!(grid.slot(FIRST - 1), None);
            assert_eq!(grid.count, mask.count_ones() as usize);
            assert_eq!(
                grid.resource(),
                match grid.count {
                    0 => None,
                    1..=3 => Some(104 + grid.count),
                    4 => Some(102),
                    5..=8 => Some(103),
                    _ => Some(104),
                }
            );
        }
    }

    #[test]
    fn white_background_keeps_translucent_color_and_edges() {
        let mut frame = vec![[0; 4]; SIDE * SIDE];
        for row in frame.chunks_exact_mut(SIDE).take(2) {
            row[..2].fill([50, 60, 80, 100])
        }
        frame[SIDE * SIDE - 1] = [0, 0, 0, 255];
        let dest: Vec<_> = thumbnail(&frame).collect();
        assert_eq!(dest[0], [205, 215, 235, 255]);
        assert_eq!(dest[1], [255; 4]);
        assert_eq!(dest.last(), Some(&[226, 226, 226, 255]));
    }
}
