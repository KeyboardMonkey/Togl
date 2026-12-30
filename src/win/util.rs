//! Small helpers around strings, the registry and system DLLs.

use windows::core::{PCSTR, PCWSTR};
use windows::Win32::Foundation::{CloseHandle, ERROR_SUCCESS, HANDLE};
use windows::Win32::Storage::FileSystem::{GetFileInformationByHandle, BY_HANDLE_FILE_INFORMATION};
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32};
use windows::Win32::System::Registry::{
    RegCloseKey, RegCreateKeyExW, RegDeleteValueW, RegEnumKeyExW, RegGetValueW, RegOpenKeyExW, RegSetValueExW, HKEY,
    KEY_ENUMERATE_SUB_KEYS, KEY_SET_VALUE, REG_DWORD, REG_OPTION_NON_VOLATILE, REG_SZ, RRF_RT_REG_BINARY,
    RRF_RT_REG_DWORD, RRF_RT_REG_SZ,
};

pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

/// Reads a wide string up to its first zero.
pub fn text(buf: &[u16]) -> String {
    let end = buf.iter().position(|c| *c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..end])
}

/// Whether two paths lead to one file.
pub fn same_file(a: &str, b: &str) -> bool {
    use std::os::windows::{fs::OpenOptionsExt, io::AsRawHandle};
    let id = |path: &str| {
        // No access is asked for: only the file's number on its drive is read.
        let file = std::fs::OpenOptions::new().access_mode(0).open(path).ok()?;
        let mut info = BY_HANDLE_FILE_INFORMATION::default();
        unsafe { GetFileInformationByHandle(HANDLE(file.as_raw_handle()), &mut info).ok()? };
        Some((info.dwVolumeSerialNumber, info.nFileIndexHigh, info.nFileIndexLow))
    };
    id(a).is_some_and(|a| id(b) == Some(a))
}

/// Splits a list of zero-terminated strings.
pub fn multi(buf: &[u16]) -> Vec<String> {
    buf.split(|c| *c == 0).filter(|s| !s.is_empty()).map(String::from_utf16_lossy).collect()
}

pub fn reg_dword(root: HKEY, path: &str, name: &str) -> Option<u32> {
    let (p, n) = (wide(path), wide(name));
    let mut v = 0u32;
    let mut len = 4u32;
    let r = unsafe {
        RegGetValueW(
            root,
            PCWSTR(p.as_ptr()),
            PCWSTR(n.as_ptr()),
            RRF_RT_REG_DWORD,
            None,
            Some(&mut v as *mut u32 as _),
            Some(&mut len),
        )
    };
    (r == ERROR_SUCCESS).then_some(v)
}

pub fn reg_string(root: HKEY, path: &str, name: &str) -> Option<String> {
    let (p, n) = (wide(path), wide(name));
    let mut buf = vec![0u16; 4096];
    let mut len = (buf.len() * 2) as u32;
    let r = unsafe {
        RegGetValueW(
            root,
            PCWSTR(p.as_ptr()),
            PCWSTR(n.as_ptr()),
            RRF_RT_REG_SZ,
            None,
            Some(buf.as_mut_ptr() as _),
            Some(&mut len),
        )
    };
    (r == ERROR_SUCCESS).then(|| text(&buf))
}

/// The first byte of a binary value.
pub fn reg_first_byte(root: HKEY, path: &str, name: &str) -> Option<u8> {
    let (p, n) = (wide(path), wide(name));
    let mut buf = [0u8; 64];
    let mut len = buf.len() as u32;
    let r = unsafe {
        RegGetValueW(
            root,
            PCWSTR(p.as_ptr()),
            PCWSTR(n.as_ptr()),
            RRF_RT_REG_BINARY,
            None,
            Some(buf.as_mut_ptr() as _),
            Some(&mut len),
        )
    };
    (r == ERROR_SUCCESS && len > 0).then_some(buf[0])
}

/// The names of the keys below a key.
pub fn reg_keys(root: HKEY, path: &str) -> Vec<String> {
    let p = wide(path);
    let mut key = HKEY::default();
    let mut out = Vec::new();
    unsafe {
        if RegOpenKeyExW(root, PCWSTR(p.as_ptr()), None, KEY_ENUMERATE_SUB_KEYS, &mut key) != ERROR_SUCCESS {
            return out;
        }
        loop {
            let mut name = [0u16; 256];
            let mut len = name.len() as u32;
            let name_ptr = Some(windows::core::PWSTR(name.as_mut_ptr()));
            if RegEnumKeyExW(key, out.len() as u32, name_ptr, &mut len, None, None, None, None) != ERROR_SUCCESS {
                break;
            }
            out.push(text(&name));
        }
        let _ = RegCloseKey(key);
    }
    out
}

fn reg_write(
    root: HKEY,
    path: &str,
    name: &str,
    kind: windows::Win32::System::Registry::REG_VALUE_TYPE,
    data: &[u8],
) -> bool {
    let (p, n) = (wide(path), wide(name));
    let mut key = HKEY::default();
    unsafe {
        if RegCreateKeyExW(
            root,
            PCWSTR(p.as_ptr()),
            None,
            None,
            REG_OPTION_NON_VOLATILE,
            KEY_SET_VALUE,
            None,
            &mut key,
            None,
        ) != ERROR_SUCCESS
        {
            return false;
        }
        let r = RegSetValueExW(key, PCWSTR(n.as_ptr()), None, kind, Some(data));
        let _ = RegCloseKey(key);
        r == ERROR_SUCCESS
    }
}

pub fn reg_set_dword(root: HKEY, path: &str, name: &str, value: u32) -> bool {
    reg_write(root, path, name, REG_DWORD, &value.to_le_bytes())
}

pub fn reg_set_string(root: HKEY, path: &str, name: &str, value: &str) -> bool {
    let bytes: Vec<u8> = wide(value).iter().flat_map(|c| c.to_le_bytes()).collect();
    reg_write(root, path, name, REG_SZ, &bytes)
}

pub fn reg_delete(root: HKEY, path: &str, name: &str) -> bool {
    let (p, n) = (wide(path), wide(name));
    let mut key = HKEY::default();
    unsafe {
        if RegCreateKeyExW(
            root,
            PCWSTR(p.as_ptr()),
            None,
            None,
            REG_OPTION_NON_VOLATILE,
            KEY_SET_VALUE,
            None,
            &mut key,
            None,
        ) != ERROR_SUCCESS
        {
            return false;
        }
        let r = RegDeleteValueW(key, PCWSTR(n.as_ptr()));
        let _ = RegCloseKey(key);
        r == ERROR_SUCCESS
    }
}

/// Finds a function of a Windows DLL that not every version has. The DLL is
/// looked for in System32 only.
pub fn system_fn(dll: &str, name: PCSTR) -> Option<unsafe extern "system" fn() -> isize> {
    let d = wide(dll);
    unsafe {
        let module = LoadLibraryExW(PCWSTR(d.as_ptr()), None, LOAD_LIBRARY_SEARCH_SYSTEM32).ok()?;
        GetProcAddress(module, name)
    }
}

/// A handle that closes itself.
pub struct Owned(pub HANDLE);

impl Drop for Owned {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            unsafe {
                let _ = CloseHandle(self.0);
            }
        }
    }
}

/// COM for the current thread, for as long as the value lives.
pub struct Com(());

impl Com {
    pub fn new() -> Com {
        unsafe {
            let _ =
                windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED);
        }
        Com(())
    }
}

impl Default for Com {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        unsafe { windows::Win32::System::Com::CoUninitialize() }
    }
}

/// The number of the running Windows build, for example 26200.
pub fn build() -> u32 {
    reg_string(
        windows::Win32::System::Registry::HKEY_LOCAL_MACHINE,
        r"SOFTWARE\Microsoft\Windows NT\CurrentVersion",
        "CurrentBuildNumber",
    )
    .and_then(|s| s.parse().ok())
    .unwrap_or(0)
}
