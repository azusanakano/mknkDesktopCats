//! Fixed UTF-16 buffers shared with Win32. Always reserve a terminator.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Wide<const N: usize>(pub [u16; N]);
// UTF-16 code units, excluding the fixed record's trailing NUL.
pub const NAME_LIMIT: usize = 24;
pub type Name = Wide<{ NAME_LIMIT + 1 }>;
pub type Label = Wide<128>;

impl<const N: usize> Default for Wide<N> {
    fn default() -> Self {
        Self([0; N])
    }
}

impl<const N: usize> Wide<N> {
    pub fn as_ptr(&self) -> *const u16 {
        self.0.as_ptr()
    }
    pub fn units(&self) -> &[u16] {
        terminated(&self.0)
    }
    pub fn empty(&self) -> bool {
        self.0[0] == 0
    }
    pub fn from(s: &[u16]) -> Self {
        let mut result = Self::default();
        result.push(s, false);
        result
    }
    pub fn push(&mut self, s: &[u16], escape: bool) {
        let mut n = self.units().len();
        for &c in terminated(s) {
            let twice = escape && c == 38;
            // Do not cut a surrogate pair or menu escape in half.
            let extra = twice || (0xd800..=0xdbff).contains(&c);
            if n + 1 + extra as usize >= N {
                break;
            }
            if twice {
                self.0[n] = c;
                n += 1;
            }
            self.0[n] = c;
            n += 1;
        }
        self.0[n] = 0;
    }
}

pub fn terminated(s: &[u16]) -> &[u16] {
    &s[..s.iter().position(|&c| c == 0).unwrap_or(s.len())]
}

pub fn name(s: &[u16]) -> Option<Name> {
    let mut s = terminated(s);
    while matches!(s.first(), Some(32 | 0x3000)) {
        s = &s[1..];
    }
    while matches!(s.last(), Some(32 | 0x3000)) {
        s = &s[..s.len() - 1];
    }
    if s.len() > NAME_LIMIT
        || s.iter()
            .any(|&c| matches!(c, 0..=31 | 127 | 0x2028 | 0x2029))
        || char::decode_utf16(s.iter().copied()).any(|c| c.is_err())
    {
        return None;
    }
    Some(Name::from(s))
}

pub fn number(value: i32) -> Wide<12> {
    let mut buf = [0; 12];
    let mut pos = 11;
    let mut n = value.unsigned_abs();
    loop {
        pos -= 1;
        buf[pos] = 48 + (n % 10) as u16;
        n /= 10;
        if n == 0 {
            break;
        }
    }
    if value < 0 {
        pos -= 1;
        buf[pos] = 45;
    }
    Wide::from(&buf[pos..])
}

// The source is a valid Rust literal. Encode once at compile time, including
// embedded NULs in file-picker filters. No code page or runtime allocation.
pub const fn literal<const N: usize>(s: &str) -> [u16; N] {
    let b = s.as_bytes();
    let mut out = [0; N];
    let (mut i, mut j) = (0, 0);
    while i < b.len() {
        let first = b[i];
        i += 1;
        let mut code = match first {
            0..=127 => first,
            192..=223 => first & 31,
            224..=239 => first & 15,
            _ => first & 7,
        } as u32;
        while i < b.len() && b[i] & 192 == 128 {
            code = (code << 6) | (b[i] & 63) as u32;
            i += 1;
        }
        if code >= 65536 {
            code -= 65536;
            out[j] = 0xd800 + (code >> 10) as u16;
            j += 1;
            code = 0xdc00 + (code & 1023);
        }
        out[j] = code as u16;
        j += 1;
    }
    out
}

macro_rules! wide {
    ($s:expr) => {{
        const DATA: [u16; $s.len() + 1] = $crate::text::literal($s);
        &DATA as &[u16]
    }};
}
pub(crate) use wide;

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn utf16_and_limits() {
        assert_eq!(
            terminated(wide!("青🐾")),
            "青🐾".encode_utf16().collect::<Vec<_>>()
        );
        assert_eq!(&wide!("a\0b")[..4], &[97, 0, 98, 0]);
        assert_eq!(
            name(wide!("　雪&🐈 ")).unwrap().units(),
            terminated(wide!("雪&🐈"))
        );
        assert!(name(&[0xdc00]).is_none() && name(&[65; 25]).is_none());
        assert!(name(&[65; 24]).is_some() && name(wide!("  ")).unwrap().empty());
        let mut v = Wide::<4>::default();
        let label = Label::from(wide!("長い名前"));
        assert_eq!(label.as_ptr(), label.0.as_ptr());
        v.push(wide!("a&🐈"), true);
        assert_eq!(v.0, [97, 38, 38, 0]);
        assert_eq!(number(i32::MIN).units(), terminated(wide!("-2147483648")));
    }
}
