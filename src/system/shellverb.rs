//! Explorer context-menu verbs "Pin to TrueStart", for every user of the PC (HKLM, ADR 0004).

use std::path::Path;

use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS};
use windows::Win32::System::Registry::*;
use windows::core::{PCWSTR, Result};

use crate::ui::strings::PIN_TO_TRUESTART;
use crate::win::wide;

const KEY: &str = "TrueStartPin";
/// Programs and folders; classic menu entries, shown under "Show more options" on Windows 11.
const PARENTS: [&str; 3] = [r"SystemFileAssociations\.exe", r"SystemFileAssociations\.lnk", "Directory"];

fn command_line(exe: &Path) -> String {
    format!("\"{}\" --pin \"%1\"", exe.display())
}

fn base(parent: &str) -> Vec<u16> {
    wide(format!(r"Software\Classes\{parent}\shell\{KEY}"))
}

fn set_default(key: HKEY, value: &str) -> Result<()> {
    let v: Vec<u8> = wide(value).iter().flat_map(|u| u.to_le_bytes()).collect();
    // SAFETY: an open key and a buffer that outlives the call.
    unsafe { RegSetValueExW(key, PCWSTR::null(), None, REG_SZ, Some(&v)).ok() }
}

/// Administrators only.
pub fn register(exe: &Path) -> Result<()> {
    let cmd = command_line(exe);
    for parent in PARENTS {
        let path = base(parent);
        // SAFETY: subkeys of ours; every handle is closed.
        unsafe {
            let mut k = HKEY::default();
            RegCreateKeyExW(HKEY_LOCAL_MACHINE, PCWSTR(path.as_ptr()), None, PCWSTR::null(), REG_OPTION_NON_VOLATILE, KEY_WRITE, None, &mut k, None).ok()?;
            let r = set_default(k, PIN_TO_TRUESTART.get());
            let _ = RegCloseKey(k);
            r?;
            let mut c = HKEY::default();
            let sub = wide(format!(r"Software\Classes\{parent}\shell\{KEY}\command"));
            RegCreateKeyExW(HKEY_LOCAL_MACHINE, PCWSTR(sub.as_ptr()), None, PCWSTR::null(), REG_OPTION_NON_VOLATILE, KEY_WRITE, None, &mut c, None).ok()?;
            let r = set_default(c, &cmd);
            let _ = RegCloseKey(c);
            r?;
        }
    }
    Ok(())
}

pub fn unregister(root: HKEY) -> Result<()> {
    for parent in PARENTS {
        let path = base(parent);
        // SAFETY: deletes our own subtree.
        let e = unsafe { RegDeleteTreeW(root, PCWSTR(path.as_ptr())) };
        if e != ERROR_SUCCESS && e != ERROR_FILE_NOT_FOUND {
            return Err(windows::core::Error::from(e.to_hresult()));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_is_quoted() {
        assert_eq!(command_line(Path::new(r"C:\Program Files\O\truestart.exe")), r#""C:\Program Files\O\truestart.exe" --pin "%1""#);
    }
}
