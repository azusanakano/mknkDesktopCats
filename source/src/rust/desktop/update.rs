//! The release record carries data only. It cannot choose a URL, path or command.
use super::*;

macro_rules! compatibility {
    () => {
        "mknkDesktopCats/win64/profile1/png1-8-31/slots12"
    };
}
#[used]
static MARKER: &[u8] = concat!(compatibility!(), " ", env!("CATS_VERSION"), "\0").as_bytes();
const KEY: &[u8; 72] = include_bytes!("update-key.bin");
const MAX_BYTES: usize = 32 * 1024 * 1024;
const RECORD_BYTES: usize = 320;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Release {
    version: [u16; 3],
    bytes: usize,
    digest: [u8; 32],
}

fn decimal(text: &str) -> Result<usize, ()> {
    if text.is_empty()
        || text.len() > 1 && text.starts_with('0')
        || !text.bytes().all(|c| c.is_ascii_digit())
    {
        return Err(());
    }
    text.parse().map_err(|_| ())
}

fn version(text: &str) -> Result<[u16; 3], ()> {
    let mut parts = text.split('.');
    let mut result = [0; 3];
    for part in &mut result {
        *part = decimal(parts.next().ok_or(())?)?
            .try_into()
            .map_err(|_| ())?;
    }
    parts.next().is_none().then_some(result).ok_or(())
}

fn hex<const N: usize>(text: &[u8]) -> Result<[u8; N], ()> {
    if text.len() != 2 * N {
        return Err(());
    }
    let digit = |ch: u8| match ch {
        b'0'..=b'9' => Ok(ch - b'0'),
        b'a'..=b'f' => Ok(ch - b'a' + 10),
        _ => Err(()),
    };
    let mut data = [0; N];
    for (out, pair) in data.iter_mut().zip(text.chunks_exact(2)) {
        *out = digit(pair[0])? * 16 + digit(pair[1])?;
    }
    Ok(data)
}

fn offer(
    input: &[u8],
    current: &str,
    verify: impl FnOnce(&[u8], &[u8; 64]) -> bool,
) -> Result<Option<Release>, ()> {
    if input.len() > RECORD_BYTES {
        return Err(());
    }
    let line = core::str::from_utf8(input).map_err(|_| ())?;
    let line = line
        .strip_suffix("\r\n")
        .or_else(|| line.strip_suffix('\n'))
        .unwrap_or(line);
    let (body, signature) = line.rsplit_once(' ').ok_or(())?;
    let mut fields = body.split(' ');
    if fields.next() != Some(compatibility!()) {
        return Err(());
    }
    let release = Release {
        version: version(fields.next().ok_or(())?)?,
        bytes: decimal(fields.next().ok_or(())?)?,
        digest: hex(fields.next().ok_or(())?.as_bytes())?,
    };
    if fields.next().is_some()
        || !(512..=MAX_BYTES).contains(&release.bytes)
        || !verify(body.as_bytes(), &hex(signature.as_bytes())?)
    {
        return Err(());
    }
    Ok((release.version > version(current)?).then_some(release))
}

impl Release {
    fn matches(self, bytes: &[u8]) -> bool {
        if bytes.len() != self.bytes || bytes.len() < 512 || !bytes.starts_with(b"MZ") {
            return false;
        }
        let pe = u32::from_le_bytes(bytes[60..64].try_into().unwrap()) as usize;
        if bytes.get(pe..pe + 6) != Some(b"PE\0\0\x64\x86")
            || bytes.get(pe + 24..pe + 26) != Some(&[0x0b, 2])
            || bytes.get(pe + 92..pe + 94) != Some(&[2, 0])
            || sha256(bytes) != Some(self.digest)
        {
            return false;
        }
        let mut marker = [0; 80];
        let prefix = compatibility!().as_bytes();
        marker[..prefix.len()].copy_from_slice(prefix);
        let mut n = prefix.len();
        for part in self.version {
            marker[n] = if n == prefix.len() { b' ' } else { b'.' };
            n += 1;
            for &unit in number(part.into()).units() {
                marker[n] = unit as u8;
                n += 1;
            }
        }
        bytes.windows(n + 1).any(|window| window == &marker[..=n])
    }
}

#[cfg(any(windows_app, all(windows, feature = "native")))]
fn verify(key: &[u8; 72], body: &[u8], signature: &[u8; 64]) -> bool {
    imports! {
        BCryptOpenAlgorithmProvider(*mut Handle,W,W,u32)->i32;
        BCryptCloseAlgorithmProvider(Handle,u32)->i32;
        BCryptImportKeyPair(Handle,Handle,W,*mut Handle,*const u8,u32,u32)->i32;
        BCryptDestroyKey(Handle)->i32;
        BCryptVerifySignature(Handle,usize,*const u8,u32,*const u8,u32,u32)->i32;
    }
    let Some(hash) = sha256(body) else {
        return false;
    };
    let (mut algorithm, mut public) = (0, 0);
    unsafe {
        if BCryptOpenAlgorithmProvider(&mut algorithm, w!("ECDSA_P256"), null(), 0) != 0 {
            return false;
        }
        let valid = if BCryptImportKeyPair(
            algorithm,
            0,
            w!("ECCPUBLICBLOB"),
            &mut public,
            key.as_ptr(),
            72,
            0,
        ) == 0
        {
            let ok =
                BCryptVerifySignature(public, 0, hash.as_ptr(), 32, signature.as_ptr(), 64, 0) == 0;
            BCryptDestroyKey(public);
            ok
        } else {
            false
        };
        BCryptCloseAlgorithmProvider(algorithm, 0);
        valid
    }
}
#[cfg(test)]
#[path = "../../../tests/update.rs"]
mod tests;
