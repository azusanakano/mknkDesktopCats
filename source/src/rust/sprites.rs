//! MKCT v2. Validate the complete packed directory before decoding any run.
pub const SIDE: usize = 425;
pub const FRAME_BYTES: usize = SIDE * SIDE * 4;
pub const COUNT: usize = 2 * (15 + 16);
const HEADER: usize = 28;
const DATA: usize = HEADER + COUNT * 8;

pub struct Sprites<'a> {
    frames: [&'a [u8]; COUNT],
}

fn word(bytes: &[u8]) -> u32 {
    u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])
}

impl<'a> Sprites<'a> {
    pub fn parse(blob: &'a [u8]) -> Result<Self, &'static str> {
        let geometry = [2, SIDE as u32, SIDE as u32, 2, 15, 32];
        if blob.len() < DATA
            || &blob[..4] != b"MKCT"
            || !blob[4..HEADER].chunks_exact(4).map(word).eq(geometry)
        {
            return Err("Invalid sprite header");
        }
        let mut frames = [&[][..]; COUNT];
        let mut next = DATA;
        for (frame, entry) in frames.iter_mut().zip(blob[HEADER..DATA].chunks_exact(8)) {
            let offset = word(entry) as usize;
            let length = word(&entry[4..]) as usize;
            if offset != next || length == 0 || length > blob.len() - next {
                return Err("Invalid sprite range");
            }
            next += length;
            *frame = &blob[offset..next];
        }
        if next != blob.len() {
            return Err("Trailing sprite data");
        }
        Ok(Self { frames })
    }

    pub fn decode(&self, index: usize, dest: &mut [u8]) -> Result<(), &'static str> {
        if dest.len() != FRAME_BYTES {
            return Err("Invalid frame buffer");
        }
        let data = self.frames.get(index).ok_or("Invalid frame")?;
        unpack(data, dest)
    }

    pub fn decode_all(&self, dest: &mut [u8]) -> Result<(), &'static str> {
        if dest.len() != COUNT * FRAME_BYTES {
            return Err("Invalid sprite buffer");
        }
        for (index, frame) in dest.chunks_exact_mut(FRAME_BYTES).enumerate() {
            self.decode(index, frame)?;
        }
        Ok(())
    }
}

fn unpack(mut source: &[u8], mut dest: &mut [u8]) -> Result<(), &'static str> {
    while let Some((&tag, rest)) = source.split_first() {
        let bytes = usize::from(tag & 127) * 4;
        if bytes == 0 {
            return Err("Invalid sprite run");
        }
        let (pixels, next) = dest
            .split_at_mut_checked(bytes)
            .ok_or("Invalid sprite run")?;
        dest = next;
        if tag & 128 != 0 {
            pixels.fill(0);
            source = rest;
        } else {
            let (literal, left) = rest.split_at_checked(bytes).ok_or("Truncated sprite run")?;
            pixels.copy_from_slice(literal);
            source = left;
        }
    }
    if !dest.is_empty() {
        return Err("Incomplete sprite frame");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reject_corrupt_runs() {
        for input in [&[0u8][..], &[128], &[1, 2, 3], &[131], &[129], &[130, 129]] {
            assert!(unpack(input, &mut [0; 8]).is_err());
        }
    }

    #[test]
    fn transparent_runs_overwrite_old_pixels() {
        let mut output = [255; 12];
        unpack(&[129, 1, 1, 2, 3, 4, 129], &mut output).unwrap();
        assert_eq!(output, [0, 0, 0, 0, 1, 2, 3, 4, 0, 0, 0, 0]);
    }
}
