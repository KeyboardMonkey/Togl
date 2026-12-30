//! The only code in Togl that uses the internet. It runs when the currency tile
//! is switched on, asks one fixed address for one fixed table, and at most once
//! a day. No amount, no currency and nothing about the PC is part of the call.

use super::util::wide;
use crate::currency::{Rates, MAX_ANSWER};
use std::ffi::c_void;
use windows::core::{w, Result, PCWSTR};
use windows::Win32::Foundation::{E_FAIL, E_OUTOFMEMORY};
use windows::Win32::Networking::WinHttp::*;

const HOST: PCWSTR = w!("api.frankfurter.dev");
const PATH: PCWSTR = w!("/v2/rates?base=EUR");

struct Handle(*mut c_void);

impl Handle {
    fn new(h: *mut c_void) -> Result<Handle> {
        if h.is_null() {
            Err(windows::core::Error::from_thread())
        } else {
            Ok(Handle(h))
        }
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        unsafe {
            let _ = WinHttpCloseHandle(self.0);
        }
    }
}

fn option(h: &Handle, option: u32, value: u32) -> Result<()> {
    unsafe { WinHttpSetOption(Some(h.0), option, Some(&value.to_le_bytes())) }
}

pub fn fetch() -> Result<Rates> {
    unsafe {
        let agent = wide(concat!("Togl/", env!("CARGO_PKG_VERSION")));
        // A proxy set for the whole PC is used. Togl does not search for one.
        let session =
            Handle::new(WinHttpOpen(PCWSTR(agent.as_ptr()), WINHTTP_ACCESS_TYPE_DEFAULT_PROXY, None, None, 0))?;
        WinHttpSetTimeouts(session.0, 5000, 5000, 5000, 10000)?;
        let connection = Handle::new(WinHttpConnect(session.0, HOST, INTERNET_DEFAULT_HTTPS_PORT, 0))?;
        let request = Handle::new(WinHttpOpenRequest(
            connection.0,
            w!("GET"),
            PATH,
            None,
            None,
            std::ptr::null(),
            WINHTTP_FLAG_SECURE,
        ))?;
        option(&request, WINHTTP_OPTION_REDIRECT_POLICY, WINHTTP_OPTION_REDIRECT_POLICY_NEVER)?;
        option(
            &request,
            WINHTTP_OPTION_DISABLE_FEATURE,
            WINHTTP_DISABLE_COOKIES | WINHTTP_DISABLE_AUTHENTICATION | WINHTTP_DISABLE_REDIRECTS,
        )?;
        WinHttpSendRequest(request.0, None, None, 0, 0, 0)?;
        WinHttpReceiveResponse(request.0, std::ptr::null_mut())?;

        let (mut status, mut len) = (0u32, 4u32);
        WinHttpQueryHeaders(
            request.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            None,
            Some(&mut status as *mut u32 as _),
            &mut len,
            std::ptr::null_mut(),
        )?;
        if status != 200 {
            return Err(E_FAIL.into());
        }
        let mut body = Vec::new();
        loop {
            let mut part = [0u8; 8192];
            let mut n = 0;
            WinHttpReadData(request.0, part.as_mut_ptr() as _, part.len() as u32, &mut n)?;
            if n == 0 {
                break;
            }
            body.extend_from_slice(&part[..n as usize]);
            if body.len() > MAX_ANSWER {
                return Err(E_OUTOFMEMORY.into());
            }
        }
        Rates::from_json(&body).ok_or_else(|| E_FAIL.into())
    }
}
