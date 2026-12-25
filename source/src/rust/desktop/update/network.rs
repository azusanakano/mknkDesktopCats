//! Synchronous WinHTTP on one worker thread. No URLs or request headers are
//! derived from the user's profile or from the release record.
use super::*;

imports! {
    WinHttpOpen(W,u32,W,W,u32)->Handle;
    WinHttpConnect(Handle,W,u16,u32)->Handle;
    WinHttpOpenRequest(Handle,W,W,W,W,*const W,u32)->Handle;
    WinHttpSetTimeouts(Handle,i32,i32,i32,i32)->i32;
    WinHttpSetOption(Handle,u32,*const u32,u32)->i32;
    WinHttpSendRequest(Handle,W,u32,usize,u32,u32,usize)->i32;
    WinHttpReceiveResponse(Handle,usize)->i32;
    WinHttpQueryHeaders(Handle,u32,W,*mut u32,*mut u32,usize)->i32;
    WinHttpReadData(Handle,*mut u8,u32,*mut u32)->i32;
    WinHttpCloseHandle(Handle)->i32;
}

struct Http(Handle);
impl Http {
    fn new(raw: Handle) -> Result<Self, ()> {
        (raw != 0).then(|| Self(raw)).ok_or(())
    }
}
impl Drop for Http {
    fn drop(&mut self) {
        unsafe {
            WinHttpCloseHandle(self.0);
        }
    }
}

pub(super) enum File {
    Record,
    App,
}

pub(super) fn get(file: File, out: &mut [u8], active: impl Fn() -> bool) -> Result<usize, ()> {
    let path = match file {
        File::Record => w!("/azusanakano/mknkDesktopCats/main/update.txt"),
        File::App => w!("/azusanakano/mknkDesktopCats/main/mknkDesktopCats.exe"),
    };
    unsafe {
        let started = GetTickCount64();
        let session = Http::new(WinHttpOpen(w!("mknkDesktopCats"), 4, null(), null(), 0))?;
        if WinHttpSetTimeouts(session.0, 5000, 5000, 10000, 15000) == 0 {
            return Err(());
        }
        let host = Http::new(WinHttpConnect(
            session.0,
            w!("raw.githubusercontent.com"),
            443,
            0,
        ))?;
        // WINHTTP_FLAG_SECURE | WINHTTP_FLAG_REFRESH. Leave TLS checks enabled.
        let request = Http::new(WinHttpOpenRequest(
            host.0,
            w!("GET"),
            path,
            null(),
            null(),
            null(),
            0x00800100,
        ))?;
        let handle = request.0;
        let disabled = 1 | 2 | 4; // cookies, redirects and automatic authentication
        let (mut status, mut length) = (0, 4);
        if WinHttpSetOption(handle, 63, &disabled, 4) == 0
            || !active()
            || WinHttpSendRequest(handle, null(), 0, 0, 0, 0, 0) == 0
            || WinHttpReceiveResponse(handle, 0) == 0
            || WinHttpQueryHeaders(handle, 19 | 0x20000000, null(), &mut status, &mut length, 0)
                == 0
            || status != 200
        {
            return Err(());
        }
        read_bounded(out, |chunk| {
            let mut n = 0;
            if !active()
                || GetTickCount64().wrapping_sub(started) > 120_000
                || WinHttpReadData(
                    handle,
                    chunk.as_mut_ptr(),
                    chunk.len().min(64 * 1024) as u32,
                    &mut n,
                ) == 0
            {
                return Err(());
            }
            Ok(n as usize)
        })
    }
}
