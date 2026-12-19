use crate::gesture::Pixel;

const HEART: [&[u8; 17]; 13] = [
    b"..####.....####..",
    b".######...######.",
    b"########.########",
    b"#################",
    b"#################",
    b".###############.",
    b"..#############..",
    b"...###########...",
    b"....#########....",
    b".....#######.....",
    b"......#####......",
    b".......###.......",
    b"........#........",
];

pub fn draw(frame: &mut [Pixel], size: usize) {
    let scale = if size >= 270 { 2 } else { 1 };
    let width = HEART[0].len() * scale;
    if size < width || size < 8 + HEART.len() * scale {
        return;
    }
    let left = size / 2 - width / 2;
    for y in 0..HEART.len() * scale {
        for x in 0..width {
            if HEART[y / scale][x / scale] != b'#' {
                continue;
            }
            let pixel = &mut frame[(y + 8) * size + left + x];
            // Premultiplied BGRA, with the original separate integer rounding.
            for (dest, color) in pixel.iter_mut().zip([156u16, 92, 255, 255]) {
                *dest = (color * 232 / 255 + u16::from(*dest) * 23 / 255) as u8;
            }
        }
    }
}
