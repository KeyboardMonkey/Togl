//! The admin helper, and the panel's side of the pipe to it.
//!
//! The panel never runs with admin rights. When the user asks for the device
//! switches, Windows shows its admin prompt and starts this same exe a second
//! time with `--helper`. That process has no window, no network and no settings
//! file. It knows four switches and ends together with the panel.

use super::devices;
use super::util::{text, wide, Com, Owned};
use crate::proto::{Outcome, Request, LEN};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use windows::core::{w, Error, Result, PCWSTR, PWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Security::Authorization::{
    ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
};
use windows::Win32::Security::*;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::Pipes::*;
use windows::Win32::System::RemoteDesktop::*;
use windows::Win32::System::Threading::*;
use windows::Win32::System::IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED};
use windows::Win32::UI::Shell::{ShellExecuteExW, SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW};
use windows::Win32::UI::WindowsAndMessaging::{GetShellWindow, GetWindowThreadProcessId, SW_HIDE};

const PREFIX: &str = r"\\.\pipe\togl-";
/// Read and write data and attributes, without the right to add another pipe
/// under the same name.
const CLIENT_ACCESS: u32 = 0x0012_019B;

/// The helper ends after 15 minutes without a request.
const IDLE: u32 = 15 * 60 * 1000;

/// The random part of a pipe name: 32 hexadecimal digits.
pub fn valid_name(random: &str) -> bool {
    random.len() == 32 && random.bytes().all(|b| b.is_ascii_hexdigit())
}

/// The full path of a program, in small letters.
pub fn image(process: HANDLE) -> Option<String> {
    let mut buf = vec![0u16; 32768];
    let mut len = buf.len() as u32;
    unsafe { QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len).ok()? };
    Some(text(&buf[..len as usize]).to_lowercase())
}

fn session(pid: u32) -> Option<u32> {
    let mut s = 0;
    unsafe { ProcessIdToSessionId(pid, &mut s).ok()? };
    Some(s)
}

fn sid_text(sid: PSID) -> Option<String> {
    unsafe {
        let mut s = PWSTR::null();
        ConvertSidToStringSidW(sid, &mut s).ok()?;
        let sid = s.to_string().ok();
        let _ = LocalFree(Some(HLOCAL(s.0 as _)));
        sid
    }
}

/// The user who owns the desktop. With a separate admin account this differs
/// from the account the helper runs under.
fn desktop_user() -> Option<String> {
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(GetShellWindow(), Some(&mut pid)) };
    // Another account may not be allowed to read Explorer's token. Then, and
    // without Explorer, it is the user who is signed in to this session.
    process_user(pid).or_else(session_user)
}

fn process_user(pid: u32) -> Option<String> {
    unsafe {
        let process = Owned(OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?);
        let mut token = HANDLE::default();
        OpenProcessToken(process.0, TOKEN_QUERY, &mut token).ok()?;
        let token = Owned(token);
        let mut buf = [0u64; 32];
        let mut len = 0;
        GetTokenInformation(token.0, TokenUser, Some(buf.as_mut_ptr() as _), size_of_val(&buf) as u32, &mut len)
            .ok()?;
        sid_text((*(buf.as_ptr() as *const TOKEN_USER)).User.Sid)
    }
}

fn session_text(what: WTS_INFO_CLASS) -> Option<String> {
    unsafe {
        let mut s = PWSTR::null();
        let mut len = 0;
        WTSQuerySessionInformationW(None, WTS_CURRENT_SESSION, what, &mut s, &mut len).ok()?;
        let out = s.to_string().ok();
        WTSFreeMemory(s.0 as _);
        out.filter(|s| !s.is_empty())
    }
}

/// The user who is signed in to this session.
pub fn session_user() -> Option<String> {
    let account = wide(&format!("{}\\{}", session_text(WTSDomainName)?, session_text(WTSUserName)?));
    let mut sid = [0u64; 16];
    let mut size = size_of_val(&sid) as u32;
    let mut domain = [0u16; 256];
    let mut domain_len = domain.len() as u32;
    let mut kind = SID_NAME_USE(0);
    let sid = PSID(sid.as_mut_ptr() as _);
    unsafe {
        LookupAccountNameW(
            None,
            PCWSTR(account.as_ptr()),
            Some(sid),
            &mut size,
            Some(PWSTR(domain.as_mut_ptr())),
            &mut domain_len,
            &mut kind,
        )
        .ok()?;
    }
    (kind == SidTypeUser).then(|| sid_text(sid))?
}

/// The user this process runs as. For tests.
#[doc(hidden)]
pub fn own_user() -> Option<String> {
    process_user(std::process::id())
}

/// An event and the overlapped call that signals it.
struct Wait {
    event: Owned,
    io: OVERLAPPED,
}

impl Wait {
    fn new() -> Result<Box<Wait>> {
        let event = Owned(unsafe { CreateEventW(None, true, false, None)? });
        let io = OVERLAPPED { hEvent: event.0, ..Default::default() };
        // Boxed, because Windows keeps the address while the call runs.
        Ok(Box::new(Wait { event, io }))
    }

    /// Waits for the call, the end of `process` or the time limit. The call is
    /// over when this returns, whatever the result.
    fn finish(&mut self, pipe: HANDLE, started: Result<()>, process: Option<HANDLE>, limit: u32) -> Option<u32> {
        if let Err(e) = started {
            if e.code() == ERROR_PIPE_CONNECTED.to_hresult() {
                return Some(0);
            }
            if e.code() != ERROR_IO_PENDING.to_hresult() {
                return None;
            }
        }
        let mut n = 0;
        unsafe {
            let handles: Vec<HANDLE> = [Some(self.event.0), process].into_iter().flatten().collect();
            let done = WaitForMultipleObjects(&handles, false, limit) == WAIT_OBJECT_0;
            if !done {
                let _ = CancelIoEx(pipe, Some(&self.io));
            }
            let r = GetOverlappedResult(pipe, &self.io, &mut n, true);
            (done && r.is_ok()).then_some(n)
        }
    }
}

/// Entry point of the helper process.
pub fn serve(random: &str) {
    if valid_name(random) {
        let _ = serve_pipe(random);
    }
}

fn serve_pipe(random: &str) -> Result<()> {
    let _com = Com::new();
    let fail = || Error::from(E_FAIL);
    let sid = desktop_user().ok_or_else(fail)?;
    // One person may connect, from a normal process.
    let sddl = wide(&format!("D:P(A;;{CLIENT_ACCESS:#x};;;{sid})S:(ML;;NW;;;ME)"));
    let name = wide(&format!("{PREFIX}{random}"));
    let pipe = unsafe {
        let mut descriptor = PSECURITY_DESCRIPTOR::default();
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            PCWSTR(sddl.as_ptr()),
            SDDL_REVISION_1,
            &mut descriptor,
            None,
        )?;
        let attributes = SECURITY_ATTRIBUTES {
            nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: descriptor.0,
            bInheritHandle: false.into(),
        };
        let h = CreateNamedPipeW(
            PCWSTR(name.as_ptr()),
            PIPE_ACCESS_DUPLEX | FILE_FLAG_FIRST_PIPE_INSTANCE | FILE_FLAG_OVERLAPPED,
            PIPE_TYPE_MESSAGE | PIPE_READMODE_MESSAGE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
            1,
            LEN as u32,
            LEN as u32,
            0,
            Some(&attributes),
        );
        let error = Error::from_thread();
        let _ = LocalFree(Some(HLOCAL(descriptor.0)));
        if h.is_invalid() {
            return Err(error);
        }
        Owned(h)
    };

    let mut wait = Wait::new()?;
    let started = unsafe { ConnectNamedPipe(pipe.0, Some(&mut wait.io)) };
    wait.finish(pipe.0, started, None, 30_000).ok_or_else(fail)?;

    let panel = unsafe {
        let mut pid = 0;
        GetNamedPipeClientProcessId(pipe.0, &mut pid)?;
        let panel = Owned(OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE, false, pid)?);
        let me = GetCurrentProcessId();
        let same_exe = image(panel.0).is_some() && image(panel.0) == image(GetCurrentProcess());
        if !same_exe || session(pid).is_none() || session(pid) != session(me) {
            return Err(fail());
        }
        panel
    };
    devices::tidy();

    loop {
        let mut message = [0u8; LEN];
        let mut wait = Wait::new()?;
        let started = unsafe { ReadFile(pipe.0, Some(&mut message), None, Some(&mut wait.io)) };
        let n = wait.finish(pipe.0, started, Some(panel.0), IDLE).ok_or_else(fail)?;
        // One wrong message ends the helper.
        let request = Request::decode(&message[..n as usize]).ok_or_else(fail)?;
        let answer = devices::switch(request.tile, request.on).encode();
        let mut wait = Wait::new()?;
        let started = unsafe { WriteFile(pipe.0, Some(&answer), None, Some(&mut wait.io)) };
        wait.finish(pipe.0, started, Some(panel.0), 10_000).ok_or_else(fail)?;
    }
}

/// The panel's connection to a running helper.
static LINK: Mutex<Option<Link>> = Mutex::new(None);

struct Link(Owned);

// A pipe handle may be used from any thread, and the lock admits one at a time.
unsafe impl Send for Link {}

pub fn unlocked() -> bool {
    // A held lock means a request is running, which needs a helper.
    let Ok(mut link) = LINK.try_lock() else { return true };
    let alive = |l: &Link| unsafe { PeekNamedPipe(l.0 .0, None, 0, None, None, None).is_ok() };
    if !link.as_ref().is_some_and(alive) {
        *link = None;
    }
    link.is_some()
}

/// Shows Windows' admin prompt and connects to the helper it starts.
pub fn unlock() -> std::result::Result<(), String> {
    let mut link = LINK.lock().map_err(|_| "Restart Togl")?;
    if link.is_none() {
        *link = Some(start().map_err(|e| {
            if e.code() == ERROR_CANCELLED.to_hresult() {
                "Not unlocked"
            } else {
                "Admin helper did not start"
            }
        })?);
    }
    Ok(())
}

fn start() -> Result<Link> {
    let random = format!("{:032x}", windows::core::GUID::new()?.to_u128());
    let exe = std::env::current_exe().map_err(|_| Error::from(E_FAIL))?;
    let exe = wide(&exe.to_string_lossy());
    let args = wide(&format!("--helper {random}"));
    unsafe {
        let mut info = SHELLEXECUTEINFOW {
            cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
            fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC,
            lpVerb: w!("runas"),
            lpFile: PCWSTR(exe.as_ptr()),
            lpParameters: PCWSTR(args.as_ptr()),
            nShow: SW_HIDE.0,
            ..Default::default()
        };
        ShellExecuteExW(&mut info)?;
        let helper = Owned(info.hProcess);
        connect(&random, GetProcessId(helper.0), || WaitForSingleObject(helper.0, 0) == WAIT_OBJECT_0)
    }
}

/// Opens the pipe and makes sure that the expected process is behind it.
fn connect(random: &str, pid: u32, ended: impl Fn() -> bool) -> Result<Link> {
    let name = wide(&format!("{PREFIX}{random}"));
    let start = Instant::now();
    // The helper may identify the panel and cannot act in its name.
    let flags = SECURITY_SQOS_PRESENT | SECURITY_IDENTIFICATION;
    loop {
        let opened = unsafe {
            CreateFileW(PCWSTR(name.as_ptr()), CLIENT_ACCESS, FILE_SHARE_NONE, None, OPEN_EXISTING, flags, None)
        };
        match opened {
            Ok(h) => {
                let pipe = Owned(h);
                let mut server = 0;
                unsafe {
                    GetNamedPipeServerProcessId(pipe.0, &mut server)?;
                    if server != pid || pid == 0 {
                        return Err(E_ACCESSDENIED.into());
                    }
                    SetNamedPipeHandleState(pipe.0, Some(&PIPE_READMODE_MESSAGE), None, None)?;
                }
                return Ok(Link(pipe));
            }
            Err(e) if ended() || start.elapsed() > Duration::from_secs(10) => return Err(e),
            Err(_) => std::thread::sleep(Duration::from_millis(100)),
        }
    }
}

/// Connects to a helper that runs inside this process. For tests.
#[doc(hidden)]
pub fn connect_here(random: &str) -> bool {
    let link = connect(random, std::process::id(), || false).ok();
    let mut slot = LINK.lock().unwrap_or_else(|e| e.into_inner());
    *slot = link;
    slot.is_some()
}

/// Sends one switch to the helper and waits for its answer.
pub fn send(request: Request) -> std::result::Result<Outcome, String> {
    let mut link = LINK.lock().map_err(|_| "Restart Togl")?;
    let pipe = link.as_ref().ok_or("Unlock with admin first")?.0 .0;
    let mut answer = [0u8; LEN];
    let mut n = 0;
    let result = unsafe {
        WriteFile(pipe, Some(&request.encode()), None, None)
            .and_then(|_| ReadFile(pipe, Some(&mut answer), Some(&mut n), None))
    };
    match result.ok().and_then(|_| Outcome::decode(&answer[..n as usize])) {
        Some(outcome) => Ok(outcome),
        None => {
            *link = None;
            Err("Admin helper ended".into())
        }
    }
}

/// True when Togl itself was started with "Run as administrator".
pub fn started_elevated() -> bool {
    unsafe {
        let mut token = HANDLE::default();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token).is_err() {
            return false;
        }
        let token = Owned(token);
        let mut kind = TOKEN_ELEVATION_TYPE(0);
        let mut len = 0;
        let size = size_of_val(&kind) as u32;
        GetTokenInformation(token.0, TokenElevationType, Some(&mut kind as *mut _ as _), size, &mut len).is_ok()
            && kind == TokenElevationTypeFull
    }
}
