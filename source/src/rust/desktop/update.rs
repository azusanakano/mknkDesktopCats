//! The release record carries data only. It cannot choose a URL, path or command.
use super::*;
use core::sync::atomic::{AtomicU64, AtomicUsize, Ordering::SeqCst};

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

// Callers reserve one byte beyond the accepted length. Reject overlong
// responses even when the server omits or misreports Content-Length.
fn read_bounded(
    out: &mut [u8],
    mut read: impl FnMut(&mut [u8]) -> Result<usize, ()>,
) -> Result<usize, ()> {
    let mut used = 0;
    while used < out.len() {
        let chunk = read(&mut out[used..])?;
        if chunk == 0 {
            return (used != 0).then_some(used).ok_or(());
        }
        used = used.checked_add(chunk).ok_or(())?;
    }
    Err(())
}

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
#[cfg(any(windows_app, all(windows, feature = "native")))]
mod install;
#[cfg(any(windows_app, all(windows, feature = "native")))]
mod network;
#[cfg(test)]
#[path = "../../../tests/update.rs"]
mod tests;

pub(super) const TOGGLE: u32 = 1201;
pub(super) const CHECK: u32 = 1202;
const PREF: W = w!("auto-update");
const DAY: u64 = 24 * 60 * 60 * 1000;
const IDLE: u64 = 0;
const CHECKING: u64 = 1;
const CANCELLING: u64 = 2;
const CURRENT: u64 = 3;
const FAILED: u64 = 4;
const PREPARED: u64 = 1 << 48;
static ENABLED: Local<bool> = Local::new(false);
static RUNNING: Local<bool> = Local::new(false);
static NEXT: Local<u64> = Local::new(0);
#[cfg(any(windows_app, all(windows, feature = "native")))]
static TARGET: Local<Option<install::Target>> = Local::new(None);

// Only the UI accesses Local. The worker owns the staged handle until it
// publishes PREPARED with the three version words in the low 48 bits.
static PHASE: AtomicU64 = AtomicU64::new(IDLE);
static STAGED: AtomicUsize = AtomicUsize::new(0);

pub(super) fn enabled() -> bool {
    ENABLED.get()
}
fn has_target() -> bool {
    #[cfg(any(windows_app, all(windows, feature = "native")))]
    return TARGET.get().is_some();
    #[cfg(not(any(windows_app, all(windows, feature = "native"))))]
    true
}
pub(super) fn can_check() -> bool {
    RUNNING.get()
        && enabled()
        && has_target()
        && matches!(PHASE.load(SeqCst), IDLE | CURRENT | FAILED)
}
// Read with the rest of the profile, while load_profile still has its guard.
pub(super) fn load_preference() {
    let profile = PROFILE.get();
    ENABLED.set(
        !profile.empty()
            && unsafe { GetPrivateProfileIntW(SECTION, PREF, 1, profile.as_ptr()) != 0 },
    );
}
pub(super) fn init() {
    RUNNING.set(true);
    #[cfg(any(windows_app, all(windows, feature = "native")))]
    TARGET.set(install::target());
    poll(unsafe { GetTickCount64() });
}
pub(super) fn begin_exit() {
    // Freeze eligibility before profile saving or window teardown. A published
    // file stays available to finish(), while a late completion is discarded.
    RUNNING.set(false);
    let _ = PHASE.compare_exchange(CHECKING, CANCELLING, SeqCst, SeqCst);
}
pub(super) fn status() -> Label {
    if !enabled() {
        return Label::from(wide!("自動更新はオフです"));
    }
    if !has_target() {
        return Label::from(wide!(
            "更新先を確認できません。EXEの名前と場所を確認して再起動してください"
        ));
    }
    let phase = PHASE.load(SeqCst);
    Label::from(match phase {
        CURRENT => wide!("お使いの版は最新です"),
        FAILED => wide!("更新を確認・準備できませんでした"),
        PREPARED.. => {
            let mut text = Label::from(wide!("終了時に v"));
            for bits in [32, 16, 0] {
                if bits != 32 {
                    text.push(wide!("."), false)
                }
                text.push(number((phase >> bits) as u16 as i32).units(), false);
            }
            text.push(wide!(" に更新します"), false);
            return text;
        }
        _ => wide!("更新を確認しています…"),
    })
}

pub(super) fn command(id: u32) -> bool {
    command_with(id, start_worker)
}

fn command_with(id: u32, start: impl FnOnce() -> bool) -> bool {
    if !RUNNING.get() {
        return false;
    }
    match id {
        TOGGLE => {
            let on = !enabled();
            if !commit(|path| unsafe {
                WritePrivateProfileStringW(
                    SECTION,
                    PREF,
                    if on { w!("1") } else { w!("0") },
                    path.as_ptr(),
                ) != 0
            }) {
                tell(w!("自動更新の設定を保存できませんでした。"), PRODUCT);
                return true;
            }
            ENABLED.set(on);
            if !on {
                drop(stop());
                return true;
            }
        }
        CHECK if can_check() => {}
        _ => return false,
    }
    NEXT.set(0);
    poll_with(unsafe { GetTickCount64() }, start);
    true
}

pub(super) fn poll(now: u64) {
    poll_with(now, start_worker);
}

fn poll_with(now: u64, start: impl FnOnce() -> bool) {
    if now < NEXT.get() || !can_check() {
        return;
    }
    NEXT.set(now.saturating_add(DAY));
    PHASE.store(CHECKING, SeqCst);
    #[cfg(any(windows_app, all(windows, feature = "native")))]
    if !TARGET.get().is_some_and(|target| target.writable()) {
        PHASE.store(FAILED, SeqCst);
        return;
    }
    if !start() {
        PHASE.store(FAILED, SeqCst);
    }
}

fn start_worker() -> bool {
    #[cfg(any(windows_app, all(windows, feature = "native")))]
    {
        imports! { CreateThread(usize,usize,extern "win64" fn(Handle)->u32,Handle,u32,usize)->Handle; }
        let thread = unsafe { CreateThread(0, 0, worker, 0, 0, 0) };
        if thread != 0 {
            unsafe {
                CloseHandle(thread);
            }
            return true;
        }
    }
    false
}

fn take_file() -> Option<Reader> {
    let raw = STAGED.swap(0, SeqCst);
    (raw != 0).then(|| Reader(raw))
}

// Cancellation and publication race through a single state transition.
// Never wait for a network operation from the message loop or on exit.
fn stop() -> Option<Reader> {
    let previous = PHASE
        .fetch_update(SeqCst, SeqCst, |p| {
            Some(match p {
                CHECKING | CANCELLING => CANCELLING,
                _ => IDLE,
            })
        })
        .unwrap();
    if previous >= PREPARED {
        take_file()
    } else {
        None
    }
}

fn publish(result: Result<Option<(Release, Reader)>, ()>) {
    let state = match result {
        Err(()) => FAILED,
        Ok(None) => CURRENT,
        Ok(Some((release, file))) => {
            let [major, minor, patch] = release.version.map(u64::from);
            STAGED.store(file.0, SeqCst);
            core::mem::forget(file);
            PREPARED | (major << 32) | (minor << 16) | patch
        }
    };
    if PHASE
        .compare_exchange(CHECKING, state, SeqCst, SeqCst)
        .is_err()
    {
        drop(take_file());
        PHASE.store(IDLE, SeqCst);
    }
}

#[cfg(any(windows_app, all(windows, feature = "native")))]
extern "win64" fn worker(_: Handle) -> u32 {
    let active = || PHASE.load(SeqCst) == CHECKING;
    publish(download(env!("CATS_VERSION"), |file, out| {
        network::get(file, out, active)
    }));
    0
}

#[cfg(any(windows_app, all(windows, feature = "native")))]
fn download(
    current: &str,
    get: impl Fn(network::File, &mut [u8]) -> Result<usize, ()>,
) -> Result<Option<(Release, Reader)>, ()> {
    // Use a private buffer on the process heap, never UI globals or profile data.
    imports! {GetProcessHeap()->Handle;}
    let mut record = [0; RECORD_BYTES + 1];
    let n = get(network::File::Record, &mut record)?;
    let Some(release) = offer(&record[..n], current, |body, sig| verify(KEY, body, sig))? else {
        return Ok(None);
    };
    let target = install::target().ok_or(())?;
    let block = Block::new(unsafe { GetProcessHeap() }, release.bytes + 1).ok_or(())?;
    let data = unsafe { core::slice::from_raw_parts_mut(block.ptr, release.bytes + 1) };
    let n = get(network::File::App, data)?;
    if n != release.bytes {
        return Err(());
    }
    let file = install::prepare(&target, release, &mut data[..n])?;
    Ok(Some((release, file)))
}

#[cfg(any(windows_app, all(windows, feature = "native")))]
pub(super) fn finish() {
    let Some(file) = stop() else { return };
    if enabled()
        && let Some(target) = TARGET.get()
        && let Err(path) = install::apply(&target, file)
    {
        let mut text = Wide::<800>::from(wide!(
            "更新できませんでした。以前の版は次の場所にあります。\n"
        ));
        text.push(path.units(), false);
        message(0, text.as_ptr(), PRODUCT, 0);
    }
}
