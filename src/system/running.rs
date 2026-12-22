//! Finds the open window of a program, so that launching it again shows that window.

use std::path::Path;

use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute};
use windows::Win32::Storage::EnhancedStorage::PKEY_AppUserModel_ID;
use windows::Win32::Storage::Packaging::Appx::GetApplicationUserModelId;
use windows::Win32::System::Com::StructuredStorage::PropVariantToStringAlloc;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Shell::PropertiesSystem::{IPropertyStore, SHGetPropertyStoreForWindow};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, PWSTR};

use crate::catalog::Launch;
use crate::catalog::scan::read_link;
use crate::win::pwstr_to_string;

/// Who a program or a window is: its AppUserModelID and its executable, each if known.
#[derive(Default)]
struct Identity {
    aumid: Option<String>,
    exe: Option<String>,
}

/// The app id decides when both have one: Firefox and its private window share an exe.
fn same_app(app: &Identity, win: &Identity) -> bool {
    let eq = |a: &str, b: &str| a.to_lowercase() == b.to_lowercase();
    match (&app.aumid, &win.aumid) {
        (Some(a), Some(b)) => eq(a, b),
        _ => matches!((&app.exe, &win.exe), (Some(a), Some(b)) if eq(a, b)),
    }
}

fn of_launch(l: &Launch) -> Identity {
    let exe = |p: &Path| Some(p.to_string_lossy().into_owned());
    match l {
        Launch::Packaged(a) => Identity { aumid: Some(a.clone()), exe: None },
        Launch::Link(p) if p.extension().is_some_and(|x| x.eq_ignore_ascii_case("lnk")) => {
            let Ok(link) = read_link(p) else { return Identity::default() };
            // With arguments the exe alone does not name the program: many shortcuts share cmd.exe.
            Identity { exe: link.target.filter(|_| link.args.is_empty()).and_then(|t| exe(&t)), aumid: link.aumid }
        }
        Launch::Link(p) => Identity { aumid: None, exe: exe(p) },
    }
}

/// The full path of the program that owns `h`.
pub fn exe_of(h: HWND) -> Option<String> {
    let mut buf = [0u16; 1024];
    let mut n = buf.len() as u32;
    // SAFETY: plain queries; the buffer outlives its call and the process handle is closed.
    unsafe {
        let mut pid = 0;
        GetWindowThreadProcessId(h, Some(&mut pid));
        let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let r = QueryFullProcessImageNameW(p, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut n);
        let _ = CloseHandle(p);
        r.ok()?;
    }
    Some(String::from_utf16_lossy(&buf[..n as usize]))
}

fn of_window(h: HWND) -> Identity {
    let mut id = Identity::default();
    // SAFETY: plain queries; buffers outlive their calls and the process handle is closed.
    unsafe {
        if let Ok(ps) = SHGetPropertyStoreForWindow::<IPropertyStore>(h)
            && let Ok(v) = ps.GetValue(&PKEY_AppUserModel_ID)
        {
            id.aumid = PropVariantToStringAlloc(&v).ok().map(pwstr_to_string).filter(|s| !s.is_empty());
        }
        let mut pid = 0;
        GetWindowThreadProcessId(h, Some(&mut pid));
        let Ok(p) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return id };
        let mut buf = [0u16; 1024];
        let mut n = buf.len() as u32;
        if id.aumid.is_none() && GetApplicationUserModelId(p, &mut n, Some(PWSTR(buf.as_mut_ptr()))) == ERROR_SUCCESS {
            // The length counts the terminating zero.
            id.aumid = Some(String::from_utf16_lossy(&buf[..(n as usize).saturating_sub(1)]));
        }
        let _ = CloseHandle(p);
        id.exe = exe_of(h);
    }
    id
}

/// A window the user would see on the taskbar.
/// shortcut: windows on other virtual desktops are cloaked and skipped (the program then just starts);
/// ask IVirtualDesktopManager if switching desktops is wanted.
fn is_app_window(h: HWND) -> bool {
    let mut cloaked = 0u32;
    // SAFETY: plain queries, valid out pointer.
    unsafe {
        let ex = WINDOW_EX_STYLE(GetWindowLongPtrW(h, GWL_EXSTYLE) as u32);
        let _ = DwmGetWindowAttribute(h, DWMWA_CLOAKED, &mut cloaked as *mut u32 as _, 4);
        IsWindowVisible(h).as_bool() && cloaked == 0 && !ex.contains(WS_EX_TOOLWINDOW) && GetWindow(h, GW_OWNER).is_err() && GetWindowTextLengthW(h) > 0
    }
}

unsafe extern "system" fn collect(h: HWND, out: LPARAM) -> BOOL {
    if is_app_window(h) {
        // SAFETY: `out` is the Vec that `show_window` passes for the length of EnumWindows.
        unsafe { (*(out.0 as *mut Vec<HWND>)).push(h) };
    }
    true.into()
}

/// Brings the program's most recently used window to the front; false if it has none that can be shown.
pub fn show_window(l: &Launch) -> bool {
    let app = of_launch(l);
    if app.aumid.is_none() && app.exe.is_none() {
        return false;
    }
    let mut wins: Vec<HWND> = Vec::new();
    // SAFETY: `wins` outlives the synchronous enumeration; the rest are plain window calls.
    unsafe {
        let _ = EnumWindows(Some(collect), LPARAM(&mut wins as *mut _ as isize));
        // EnumWindows goes from the top of the Z-order down.
        let Some(&h) = wins.iter().find(|&&h| same_app(&app, &of_window(h))) else { return false };
        // Async: a hung program must not hang the menu. Windows refuses to restore an administrator window:
        // start the program then, and one like Task Manager shows its own window.
        if IsIconic(h).as_bool() && !ShowWindowAsync(h, SW_RESTORE).as_bool() {
            return false;
        }
        // From here found is found: a refused foreground must not start a second copy.
        // An open dialog of the window gets the focus, as from the taskbar.
        let _ = SetForegroundWindow(GetLastActivePopup(h));
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn app_id_decides_then_exe() {
        let id = |a: Option<&str>, e: Option<&str>| Identity { aumid: a.map(Into::into), exe: e.map(Into::into) };
        assert!(same_app(&id(Some("Firefox"), Some(r"C:\ff.exe")), &id(Some("firefox"), None)));
        assert!(!same_app(&id(Some("Firefox"), Some(r"C:\ff.exe")), &id(Some("Firefox;Private"), Some(r"C:\ff.exe"))));
        // One side has no app id: the exe decides.
        assert!(same_app(&id(Some("Code"), Some(r"C:\Code.exe")), &id(None, Some(r"c:\code.EXE"))));
        assert!(!same_app(&id(None, Some(r"C:\a.exe")), &id(None, Some(r"C:\b.exe"))));
        // Nothing known never matches.
        assert!(!same_app(&id(None, None), &id(None, None)));
        assert!(!same_app(&id(Some("X"), None), &id(None, Some(r"C:\a.exe"))));
    }
}
