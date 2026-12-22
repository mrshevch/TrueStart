//! Small helpers around Win32 strings and folders, shared by every module that calls the shell.

use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};

use windows::Win32::Foundation::{HGLOBAL, HWND, LPARAM, WPARAM};
use windows::Win32::Storage::FileSystem::GetDriveTypeW;
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoTaskMemFree, CoUninitialize};
use windows::Win32::System::DataExchange::{CloseClipboard, GetClipboardData, OpenClipboard};
use windows::Win32::System::Memory::{GlobalLock, GlobalSize, GlobalUnlock};
use windows::Win32::System::Ole::CF_UNICODETEXT;
use windows::Win32::UI::Shell::{KF_FLAG_DEFAULT, SHGetKnownFolderPath};
use windows::Win32::UI::WindowsAndMessaging::{
    IDYES, MB_DEFBUTTON2, MB_ICONINFORMATION, MB_ICONWARNING, MB_OK, MB_SETFOREGROUND, MB_YESNO, MESSAGEBOX_RESULT, MESSAGEBOX_STYLE, MessageBoxW, PostMessageW,
};
use windows::core::{GUID, PCWSTR, PWSTR, w};

/// NUL-terminated UTF-16.
pub fn wide(s: impl AsRef<OsStr>) -> Vec<u16> {
    s.as_ref().encode_wide().chain(Some(0)).collect()
}

pub(crate) fn pwstr_to_string(p: PWSTR) -> String {
    // SAFETY: p came from a shell allocation and is NUL-terminated; freed right after the copy.
    unsafe {
        let s = p.to_string().unwrap_or_default();
        CoTaskMemFree(Some(p.0 as _));
        s
    }
}

/// UTF-16 up to the first NUL, or the whole buffer.
pub(crate) fn from_utf16z(buf: &[u16]) -> String {
    String::from_utf16_lossy(buf.split(|&c| c == 0).next().unwrap_or_default())
}

/// The clipboard's text; None if it has none or another program holds it.
pub fn clipboard_text(owner: HWND) -> Option<String> {
    // SAFETY: the clipboard and the lock are released on every path; the slice stays inside the block.
    unsafe {
        OpenClipboard(Some(owner)).ok()?;
        let text = GetClipboardData(CF_UNICODETEXT.0 as u32).ok().and_then(|h| {
            let h = HGLOBAL(h.0);
            let p = GlobalLock(h) as *const u16;
            if p.is_null() {
                return None;
            }
            let t = from_utf16z(std::slice::from_raw_parts(p, GlobalSize(h) / 2));
            let _ = GlobalUnlock(h);
            Some(t)
        });
        let _ = CloseClipboard();
        text
    }
}

/// The program has no console: anything the user must know goes through this box.
pub fn message(text: &str) {
    show_box(text, MB_OK | MB_ICONINFORMATION);
}

/// A Yes/No warning; No is the default.
pub fn confirm(text: &str) -> bool {
    show_box(text, MB_YESNO | MB_ICONWARNING | MB_DEFBUTTON2) == IDYES
}

fn show_box(text: &str, style: MESSAGEBOX_STYLE) -> MESSAGEBOX_RESULT {
    // SAFETY: both buffers outlive the call.
    unsafe { MessageBoxW(None, PCWSTR(wide(text).as_ptr()), w!("TrueStart"), style | MB_SETFOREGROUND) }
}

/// Posts `v` to a window as a `Box` pointer in lParam: the receiver reclaims it exactly once. Gives `v` back if posting fails.
pub fn post_box<T>(to: HWND, msg: u32, v: T) -> Result<(), T> {
    let p = Box::into_raw(Box::new(v));
    // SAFETY: posting is safe from any thread; after a failure nobody else has the pointer.
    unsafe { PostMessageW(Some(to), msg, WPARAM(0), LPARAM(p as isize)).map_err(|_| *Box::from_raw(p)) }
}

pub fn known_folder(id: &GUID) -> Option<PathBuf> {
    // SAFETY: plain shell call; result freed in pwstr_to_string.
    unsafe { SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None).ok() }.map(|p| PathBuf::from(pwstr_to_string(p)))
}

/// Runs `f` on a new thread with COM.
pub fn com_thread(f: impl FnOnce() + Send + 'static) {
    std::thread::spawn(|| {
        // SAFETY: balanced below; `f` has released its interfaces by then.
        let com = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.is_ok();
        f();
        if com {
            // SAFETY: this thread initialised COM.
            unsafe { CoUninitialize() };
        }
    });
}

/// A share or a mapped drive: it can take 20 s to say that it is gone.
pub fn is_network(path: &Path) -> bool {
    const DRIVE_REMOTE: u32 = 4;
    let p = path.to_string_lossy();
    // SAFETY: the string outlives the call, which asks Windows and not the drive.
    p.starts_with(r"\\") || p.get(..3).is_some_and(|root| unsafe { GetDriveTypeW(PCWSTR(wide(root).as_ptr())) } == DRIVE_REMOTE)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_box_that_cannot_be_posted_comes_back() {
        assert_eq!(post_box(HWND(1 as _), 0x8000, "v".to_string()), Err("v".into()));
    }
}
