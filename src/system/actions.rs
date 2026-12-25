//! Launch and system actions. Everything that starts a program goes through Explorer's
//! `IShellDispatch2::ShellExecute`, so children never inherit a future UIAccess token.
//! What calls Explorer (`start`, `open_*`, `explorer_search`, `run_dialog`) can wait for a box of its own: call it through
//! `Panel::explorer`, never on the UI thread.

use crate::catalog::Launch;
use crate::catalog::scan::read_link;
use crate::win::{com_thread, wide};
use std::fmt::Write as _;
use std::path::Path;
use windows::Win32::Foundation::{CloseHandle, E_NOTIMPL, HANDLE, LUID};
use windows::Win32::Security::{
    AdjustTokenPrivileges, LookupPrivilegeValueW, SE_PRIVILEGE_ENABLED, TOKEN_ADJUST_PRIVILEGES, TOKEN_PRIVILEGES,
};
use windows::Win32::System::Com::*;
use windows::Win32::System::Power::SetSuspendState;
use windows::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_DWORD, RegGetValueW};
use windows::Win32::System::Shutdown::{
    EWX_LOGOFF, ExitWindowsEx, InitiateShutdownW, LockWorkStation, SHTDN_REASON_FLAG_PLANNED, SHUTDOWN_FLAGS, SHUTDOWN_FORCE_OTHERS, SHUTDOWN_HYBRID, SHUTDOWN_POWEROFF, SHUTDOWN_RESTART,
};
use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Shell::Common::ITEMIDLIST;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::{ASFW_ANY, AllowSetForegroundWindow, SW_SHOWNORMAL};
use windows::core::*;

/// The menu holds the foreground now; pass that right on, or the program Explorer starts (or its
/// instance already running) opens behind the current window. ANY: that process is not known here.
/// Call it before the menu hides: hiding keeps the grant, but we could not give it any more.
pub fn hand_on_foreground() {
    // SAFETY: plain call; it fails harmlessly when we are not in the foreground.
    unsafe {
        let _ = AllowSetForegroundWindow(ASFW_ANY);
    }
}

/// Explorer's own `Shell.Application` object: calls made on it run in Explorer's process.
fn shell_app() -> Result<IShellDispatch2> {
    // SAFETY: COM calls on a thread that initialised it.
    unsafe {
        let sw: IShellWindows = CoCreateInstance(&ShellWindows, None, CLSCTX_LOCAL_SERVER)?;
        let mut hwnd = 0i32;
        let disp = sw.FindWindowSW(&VARIANT::from(CSIDL_DESKTOP as i32), &VARIANT::default(), SWC_DESKTOP, &mut hwnd, SWFO_NEEDDISPATCH)?;
        let sp: IServiceProvider = disp.cast()?;
        let browser: IShellBrowser = sp.QueryService(&SID_STopLevelBrowser)?;
        let view = browser.QueryActiveShellView()?;
        let bg: IDispatch = view.GetItemObject(SVGIO_BACKGROUND)?;
        let folder: IShellFolderViewDual = bg.cast()?;
        folder.Application()?.cast()
    }
}

fn shell_execute(file: &str, args: &VARIANT) -> Result<()> {
    // SAFETY: plain COM call on a live interface.
    unsafe {
        shell_app()?.ShellExecute(&BSTR::from(file), args, &VARIANT::default(), &VARIANT::default(), &VARIANT::from(1i32))
    }
}

/// Starts the program even if it already has a window.
pub fn start(l: &Launch) -> Result<()> {
    start_with(l, &VARIANT::default())
}

/// Opens a file in a program that is not registered for its ending.
pub fn open_with(l: &Launch, file: &Path) -> Result<()> {
    // A path holds no quotes.
    start_with(l, &VARIANT::from(BSTR::from(format!("\"{}\"", file.display()))))
}

fn start_with(l: &Launch, args: &VARIANT) -> Result<()> {
    match l {
        Launch::Link(p) => shell_execute(&p.to_string_lossy(), args),
        Launch::Packaged(aumid) => shell_execute(&format!(r"shell:AppsFolder\{aumid}"), args),
    }
}

/// Folder or file, opened by the shell.
pub fn open_path(p: &Path) -> Result<()> {
    shell_execute(&p.to_string_lossy(), &VARIANT::default())
}

pub fn open_uri(uri: &str) -> Result<()> {
    shell_execute(uri, &VARIANT::default())
}

pub fn run_as_admin(l: &Launch) -> Result<()> {
    let Launch::Link(p) = l else {
        return Err(Error::new(E_NOTIMPL, "packaged apps cannot run as administrator"));
    };
    let file = wide(p);
    let mut info = SHELLEXECUTEINFOW {
        cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
        // The caller reports the failure.
        fMask: SEE_MASK_FLAG_NO_UI,
        lpVerb: w!("runas"),
        lpFile: PCWSTR(file.as_ptr()),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    // SAFETY: `info` and `file` outlive the call.
    unsafe { ShellExecuteExW(&mut info) }
}

fn select_in_explorer(p: &Path) -> Result<()> {
    // SAFETY: the pidl is freed after use.
    unsafe {
        let mut pidl: *mut ITEMIDLIST = std::ptr::null_mut();
        SHParseDisplayName(PCWSTR(wide(p).as_ptr()), None, &mut pidl, 0, None)?;
        let r = SHOpenFolderAndSelectItems(pidl, None, 0);
        CoTaskMemFree(Some(pidl as _));
        r
    }
}

pub fn open_location(l: &Launch) -> Result<()> {
    let Launch::Link(lnk) = l else {
        return Err(Error::new(E_NOTIMPL, "packaged apps have no file location"));
    };
    match read_link(lnk).ok().and_then(|l| l.target) {
        Some(t) if select_in_explorer(&t).is_ok() => Ok(()),
        _ => select_in_explorer(lnk),
    }
}

/// `search-ms:` URI for Explorer. Everything except ASCII unreserved characters is percent-encoded.
pub fn search_ms_uri(query: &str, profile: &Path) -> String {
    fn enc(s: &str, out: &mut String) {
        for b in s.bytes() {
            if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~') {
                out.push(b as char);
            } else {
                let _ = write!(out, "%{b:02X}");
            }
        }
    }
    let mut u = String::from("search-ms:query=");
    enc(query, &mut u);
    u.push_str("&crumb=location:");
    enc(&profile.to_string_lossy(), &mut u);
    u
}

pub fn explorer_search(query: &str) -> Result<()> {
    let profile = std::env::var_os("USERPROFILE").unwrap_or_default();
    open_uri(&search_ms_uri(query, Path::new(&profile)))
}

pub fn bin_is_empty() -> bool {
    let mut info = SHQUERYRBINFO { cbSize: size_of::<SHQUERYRBINFO>() as u32, ..Default::default() };
    // SAFETY: valid struct; no path means the bins of all drives.
    unsafe { SHQueryRecycleBinW(None, &mut info) }.is_ok() && info.i64NumItems == 0
}

/// Empties the bins of all drives after Windows' own confirmation. On its own thread: the dialog
/// and the deletion must not block the menu.
pub fn empty_bin() {
    com_thread(|| {
        // SAFETY: no owner window and no path are documented as valid.
        let _ = unsafe { SHEmptyRecycleBinW(None, None, 0) };
    });
}

pub fn run_dialog() -> Result<()> {
    // SAFETY: plain COM call on a live interface.
    unsafe { shell_app()?.FileRun() }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Power {
    Shutdown,
    Restart,
    Sleep,
    SignOut,
    Lock,
}

fn fast_startup_on() -> bool {
    let mut v = 0u32;
    let mut size = 4u32;
    // SAFETY: `v` and `size` are valid for the call; a missing value leaves v == 0 (off).
    let r = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            w!(r"SYSTEM\CurrentControlSet\Control\Session Manager\Power"),
            w!("HiberbootEnabled"),
            RRF_RT_REG_DWORD,
            None,
            Some(&mut v as *mut u32 as *mut _),
            Some(&mut size),
        )
    };
    r.is_ok() && v != 0
}

fn enable_shutdown_privilege() -> Result<()> {
    // SAFETY: the token handle is closed on every path.
    unsafe {
        let mut token = HANDLE::default();
        OpenProcessToken(GetCurrentProcess(), TOKEN_ADJUST_PRIVILEGES, &mut token)?;
        let mut tp = TOKEN_PRIVILEGES { PrivilegeCount: 1, ..Default::default() };
        let r = LookupPrivilegeValueW(None, w!("SeShutdownPrivilege"), &mut tp.Privileges[0].Luid as *mut LUID)
            .and_then(|_| {
                tp.Privileges[0].Attributes = SE_PRIVILEGE_ENABLED;
                AdjustTokenPrivileges(token, false, Some(&tp), 0, None, None)
            });
        let _ = CloseHandle(token);
        r
    }
}

/// `force_others` signs out the other users, who lose unsaved work. Without it, shutdown and restart fail with
/// ERROR_SHUTDOWN_USERS_LOGGED_ON while somebody else is signed in.
pub fn power(p: Power, force_others: bool) -> Result<()> {
    // SAFETY: plain Win32 calls with valid arguments.
    unsafe {
        match p {
            Power::Shutdown | Power::Restart => {
                enable_shutdown_privilege()?;
                let mut flags = if p == Power::Restart {
                    SHUTDOWN_RESTART
                } else if fast_startup_on() {
                    SHUTDOWN_POWEROFF | SHUTDOWN_HYBRID
                } else {
                    SHUTDOWN_POWEROFF
                };
                if force_others {
                    flags |= SHUTDOWN_FORCE_OTHERS;
                }
                let err = InitiateShutdownW(PCWSTR::null(), PCWSTR::null(), 0, SHUTDOWN_FLAGS(flags.0), SHTDN_REASON_FLAG_PLANNED);
                WIN32_ERROR(err).ok()
            }
            Power::Sleep => {
                if SetSuspendState(0, 0, 0) != 0 { Ok(()) } else { Err(Error::from_thread()) }
            }
            Power::SignOut => ExitWindowsEx(EWX_LOGOFF, Default::default()),
            Power::Lock => LockWorkStation(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn search_uri_escapes() {
        assert_eq!(
            search_ms_uri("a&b c", Path::new(r"C:\Users\A")),
            "search-ms:query=a%26b%20c&crumb=location:C%3A%5CUsers%5CA"
        );
    }

    #[test]
    fn search_uri_cyrillic() {
        assert!(search_ms_uri("вд", Path::new("")).starts_with("search-ms:query=%D0%B2%D0%B4&"));
    }
}
