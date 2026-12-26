//! New versions, fetched from the GitHub releases of the repository that built this copy.
//!
//! Only copies built by the repository's own workflow know where to look; one built at
//! home never asks. A new version is used only if its SHA-256 is the one GitHub names. It
//! takes the place of the old program, which stays next to it as `windows-flow-previous.exe`.

use crate::{
    store,
    win::{wide, wide_path},
};
use flow_core::release::{self, Release};
use std::path::{Path, PathBuf};
use windows::{
    core::{w, Error, Result, PCWSTR},
    Win32::{
        Foundation::{CloseHandle, E_FAIL},
        Networking::WinHttp::*,
        Security::Cryptography::*,
        Storage::FileSystem::*,
        System::Threading::*,
    },
};

/// The version of this copy: numbered by the workflow, or as in Cargo.toml.
pub const VERSION: &str = match option_env!("FLOW_VERSION") {
    Some(v) => v,
    None => env!("CARGO_PKG_VERSION"),
};
/// Address that tells of the newest release.
const FEED: Option<&str> = option_env!("FLOW_FEED");
const FILE: &str = "windows-flow.exe";
/// The last version that was put in place, so that none is ever installed twice.
const NOTE: &str = "updated-to";
const MOST: usize = 64 << 20;

pub fn possible() -> bool {
    FEED.is_some()
}

/// What a look for a new version found.
pub enum Found {
    /// Put in place; runs from the next start on.
    New(String),
    Nothing,
    /// GitHub could not be asked, or gave something that cannot be trusted.
    Failed,
}

/// Look for a new version and put it in place.
pub fn fetch() -> Found {
    let ask = || {
        let answer = get(FEED?, 4 << 20).ok()?;
        release::read(std::str::from_utf8(&answer).ok()?, FILE)
    };
    let Some(new) = ask() else { return Found::Failed };
    // Already in place, and waiting for a restart, or taken back by hand.
    let seen = store::read(NOTE).is_some_and(|v| v.trim() == new.version);
    if seen || !release::newer(&new.version, VERSION) {
        return Found::Nothing;
    }
    let Ok(program) = get(&new.url, MOST) else { return Found::Failed };
    if !program.starts_with(b"MZ") || sha256(&program).as_ref() != Some(&new.sha256) {
        return Found::Failed;
    }
    swap(&program, &new).map_or(Found::Failed, Found::New)
}

fn rename(from: &Path, to: &Path) -> bool {
    let (from, to) = (wide_path(from), wide_path(to));
    let how = MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH;
    unsafe { MoveFileExW(PCWSTR(from.as_ptr()), PCWSTR(to.as_ptr()), how) }.is_ok()
}

/// A running program cannot be overwritten, but it can be renamed.
fn swap(program: &[u8], new: &Release) -> Option<String> {
    let me = home();
    let fresh = me.with_file_name("windows-flow-new.exe");
    let previous = me.with_file_name("windows-flow-previous.exe");
    std::fs::write(&fresh, program).ok()?;
    if !rename(&me, &previous) {
        let _ = std::fs::remove_file(&fresh);
        return None;
    }
    if !rename(&fresh, &me) {
        // Never leave the place empty.
        rename(&previous, &me);
        return None;
    }
    store::write(NOTE, &new.version);
    Some(new.version.clone())
}

/// Start the program that is in our place now; it waits until we are gone.
pub fn start_new() -> bool {
    std::process::Command::new(home()).args(["--after", &std::process::id().to_string()]).spawn().is_ok()
}

/// Where this program lives. Asked once, at the start, before an update can rename us.
pub fn home() -> PathBuf {
    static HOME: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
    HOME.get_or_init(|| std::env::current_exe().unwrap_or_default()).clone()
}

/// Wait for another copy to end, but not for ever.
pub fn wait_for(pid: u32) {
    unsafe {
        if let Ok(p) = OpenProcess(PROCESS_SYNCHRONIZE, false, pid) {
            WaitForSingleObject(p, 15_000);
            let _ = CloseHandle(p);
        }
    }
}

fn sha256(data: &[u8]) -> Option<String> {
    let mut sum = [0u8; 32];
    let done = unsafe { BCryptHash(BCRYPT_SHA256_ALG_HANDLE, None, data, &mut sum) };
    done.is_ok().then(|| sum.iter().map(|b| format!("{b:02x}")).collect())
}

/// A handle of WinHTTP that closes itself.
struct Net(*mut std::ffi::c_void);

impl Net {
    fn new(h: *mut std::ffi::c_void) -> Result<Self> {
        if h.is_null() {
            Err(Error::from_thread())
        } else {
            Ok(Self(h))
        }
    }
}

impl Drop for Net {
    fn drop(&mut self) {
        unsafe {
            let _ = WinHttpCloseHandle(self.0);
        }
    }
}

/// Fetch an address, at most `most` bytes. Follows redirects, but never from https to http.
fn get(url: &str, most: usize) -> Result<Vec<u8>> {
    let bad = || Error::from(E_FAIL);
    let (secure, rest) = match (url.strip_prefix("https://"), url.strip_prefix("http://")) {
        (Some(r), _) => (true, r),
        // Only for trying this out against a server on the same computer.
        (_, Some(r)) if r.starts_with("127.0.0.1:") => (false, r),
        _ => return Err(bad()),
    };
    let (place, path) = rest.split_at(rest.find('/').unwrap_or(rest.len()));
    let (host, port) = match place.split_once(':') {
        Some((h, p)) => (h, p.parse().map_err(|_| bad())?),
        None => (place, if secure { 443 } else { 80 }),
    };
    let (host, path) = (wide(host), wide(path));
    unsafe {
        let proxy = WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY;
        let session = Net::new(WinHttpOpen(w!("Windows Flow"), proxy, None, None, 0))?;
        WinHttpSetTimeouts(session.0, 10_000, 10_000, 30_000, 30_000)?;
        let server = Net::new(WinHttpConnect(session.0, PCWSTR(host.as_ptr()), port, 0))?;
        let flags = if secure { WINHTTP_FLAG_SECURE } else { WINHTTP_OPEN_REQUEST_FLAGS(0) };
        let path = PCWSTR(path.as_ptr());
        let ask = WinHttpOpenRequest(server.0, w!("GET"), path, None, None, std::ptr::null(), flags);
        let ask = Net::new(ask)?;
        WinHttpSendRequest(ask.0, None, None, 0, 0, 0)?;
        WinHttpReceiveResponse(ask.0, std::ptr::null_mut())?;
        let (mut status, mut size) = (0u32, 4u32);
        WinHttpQueryHeaders(
            ask.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            None,
            Some((&raw mut status).cast()),
            &mut size,
            std::ptr::null_mut(),
        )?;
        if status != 200 {
            return Err(bad());
        }
        let (mut all, mut part) = (Vec::new(), vec![0u8; 64 << 10]);
        loop {
            let mut n = 0;
            WinHttpReadData(ask.0, part.as_mut_ptr().cast(), part.len() as u32, &mut n)?;
            if n == 0 {
                return Ok(all);
            }
            all.extend_from_slice(&part[..n as usize]);
            if all.len() > most {
                return Err(bad());
            }
        }
    }
}
