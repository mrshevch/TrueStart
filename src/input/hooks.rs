//! Low-level keyboard and mouse hooks on a dedicated thread. Callbacks do O(1) work:
//! atomics, one short mutex, SendInput for the mask, and PostMessageW. No allocation, no COM.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicIsize, AtomicUsize, Ordering::Relaxed};

use windows::Win32::Foundation::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::Security::{GetSidSubAuthority, GetTokenInformation, TOKEN_MANDATORY_LABEL, TOKEN_QUERY, TokenIntegrityLevel};
use windows::Win32::System::SystemServices::SECURITY_MANDATORY_MEDIUM_RID;
use windows::Win32::System::Threading::{
    CreateMutexW, GetCurrentThread, OpenProcess, OpenProcessToken, PROCESS_QUERY_LIMITED_INFORMATION, SetThreadPriority, THREAD_PRIORITY_HIGHEST,
};
use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{Result, w};

use crate::messages::{WM_APP_CLOSE, WM_APP_REFRESH, WM_APP_TOGGLE};
use crate::taskbar::placement::Rect;
use crate::taskbar::live_start_rect;
use crate::input::winkey::{Action, MASK_VK, Verdict, WinKey};

const MAX_RECTS: usize = 8;

static UI_HWND: AtomicIsize = AtomicIsize::new(0);
/// This process is the elevated helper (`--keys`), not the menu.
static HELPER: AtomicBool = AtomicBool::new(false);
static BTN_DOWN_SWALLOWED: AtomicBool = AtomicBool::new(false);
// Tray HWND that owns each rect: the hook swallows only when the click really lands on that window.
static RECT_HWND: [AtomicIsize; MAX_RECTS] = [const { AtomicIsize::new(0) }; MAX_RECTS];
static RECT_N: AtomicUsize = AtomicUsize::new(0);
// shortcut: rects are written field by field, so a hook read can tear mid-update; lock-free seqlock if it ever shows.
static RECTS: [[AtomicI32; 4]; MAX_RECTS] = [const { [const { AtomicI32::new(0) }; 4] }; MAX_RECTS];
// The cursor is over a taskbar: entering one re-reads the Start rects once.
static OVER_TRAY: AtomicBool = AtomicBool::new(false);
// Visible panel's screen rect; a click outside it closes the panel even when activation failed.
static PANEL_VISIBLE: AtomicBool = AtomicBool::new(false);
static PANEL_RECT: [AtomicI32; 4] = [const { AtomicI32::new(0) }; 4];
// One of our popup menus is open: its clicks lie outside the panel rect but must not close it.
static POPUP_OPEN: AtomicBool = AtomicBool::new(false);
// Locked by the hook thread per key event and by the UI thread only for reset(); never held across SendInput.
static WK: Mutex<Option<WinKey>> = Mutex::new(None);

/// WM_KEYDOWN/WM_SYSKEYDOWN -> Some(true), the matching ups -> Some(false), anything else None.
pub fn key_event(wm: u32) -> Option<bool> {
    match wm {
        WM_KEYDOWN | WM_SYSKEYDOWN => Some(true),
        WM_KEYUP | WM_SYSKEYUP => Some(false),
        _ => None,
    }
}

/// Publishes the Start-button rects (physical px) and their tray windows to the mouse hook.
pub fn set_start_rects(rects: &[(HWND, Rect)]) {
    let rects = &rects[..rects.len().min(MAX_RECTS)];
    for (i, (h, r)) in rects.iter().enumerate() {
        for (slot, v) in RECTS[i].iter().zip([r.left, r.top, r.right, r.bottom]) {
            slot.store(v, Relaxed);
        }
        RECT_HWND[i].store(h.0 as isize, Relaxed);
    }
    RECT_N.store(rects.len(), Relaxed);
}

/// The panel's screen rect while visible, None when hidden.
pub fn set_panel_rect(r: Option<Rect>) {
    if let Some(r) = r {
        for (slot, v) in PANEL_RECT.iter().zip([r.left, r.top, r.right, r.bottom]) {
            slot.store(v, Relaxed);
        }
    }
    PANEL_VISIBLE.store(r.is_some(), Relaxed);
}

pub fn set_popup_open(open: bool) {
    POPUP_OPEN.store(open, Relaxed);
}

pub fn reset_winkey() {
    BTN_DOWN_SWALLOWED.store(false, Relaxed);
    if let Ok(mut g) = WK.lock()
        && let Some(w) = g.as_mut()
    {
        w.reset();
    }
}

fn send_mask() {
    let mk = |flags| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: VIRTUAL_KEY(MASK_VK), dwFlags: flags, ..Default::default() } },
    };
    let i = [mk(KEYBD_EVENT_FLAGS(0)), mk(KEYEVENTF_KEYUP)];
    // SAFETY: valid INPUT slice.
    unsafe { SendInput(&i, size_of::<INPUT>() as i32) };
}

fn post_toggle(trigger: usize, rect: usize) {
    let h = UI_HWND.load(Relaxed);
    // SAFETY: PostMessageW is safe from any thread; a stale HWND just fails.
    unsafe {
        let _ = PostMessageW(Some(HWND(h as *mut _)), WM_APP_TOGGLE, WPARAM(trigger), LPARAM(rect as isize));
    }
}

/// Does the window in front outrank an ordinary program? Windows hides its keys from the menu's own hook, so
/// the helper answers exactly these presses and no press is handled twice.
fn elevated_in_front() -> bool {
    // SAFETY: plain queries; both handles are closed; the buffer is aligned and outlives the label read from it.
    unsafe {
        let mut pid = 0;
        GetWindowThreadProcessId(GetForegroundWindow(), Some(&mut pid));
        let Ok(process) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return false };
        let mut token = HANDLE::default();
        let opened = OpenProcessToken(process, TOKEN_QUERY, &mut token);
        let _ = CloseHandle(process);
        if opened.is_err() {
            return false;
        }
        let mut buf = [0u64; 16];
        let mut n = 0;
        let read = GetTokenInformation(token, TokenIntegrityLevel, Some(buf.as_mut_ptr() as _), size_of_val(&buf) as u32, &mut n);
        let _ = CloseHandle(token);
        // The integrity label SID has one sub-authority: the level.
        read.is_ok() && *GetSidSubAuthority((*(buf.as_ptr() as *const TOKEN_MANDATORY_LABEL)).Label.Sid, 0) > SECURITY_MANDATORY_MEDIUM_RID as u32
    }
}

fn helper_toggle() {
    // SAFETY: plain window calls; without a running menu the system Start opens as usual.
    unsafe {
        let Ok(panel) = FindWindowW(w!("TrueStart.Panel"), None) else { return };
        send_mask();
        // Our injected key gave us the foreground right: hand it on, or the menu would open behind.
        let mut pid = 0;
        GetWindowThreadProcessId(panel, Some(&mut pid));
        let _ = AllowSetForegroundWindow(pid);
        let _ = PostMessageW(Some(panel), WM_APP_TOGGLE, WPARAM(0), LPARAM(0));
    }
}

unsafe extern "system" fn kb_proc(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        // SAFETY: for WH_KEYBOARD_LL with HC_ACTION, lp points at a KBDLLHOOKSTRUCT.
        let k = unsafe { &*(lp.0 as *const KBDLLHOOKSTRUCT) };
        if let Some(down) = key_event(wp.0 as u32) {
            let injected = k.flags.0 & LLKHF_INJECTED.0 != 0;
            // The guard is a temporary: it is dropped before SendInput can re-enter this hook.
            let dec = WK.lock().ok().and_then(|mut g| g.as_mut().map(|w| w.on_key(k.vkCode as u16, down, injected)));
            if let Some(dec) = dec {
                if HELPER.load(Relaxed) {
                    if dec.action == Action::Toggle && elevated_in_front() {
                        helper_toggle();
                    }
                    // SAFETY: forwarding the hook chain.
                    return unsafe { CallNextHookEx(None, code, wp, lp) };
                }
                // Mask first, then toggle: the injected input gives the UI thread the foreground right.
                if dec.verdict == Verdict::MaskThenPass {
                    send_mask();
                }
                if dec.action == Action::Toggle {
                    post_toggle(0, 0);
                }
                if dec.verdict == Verdict::Swallow {
                    return LRESULT(1);
                }
            }
        }
    }
    // SAFETY: forwarding the hook chain.
    unsafe { CallNextHookEx(None, code, wp, lp) }
}

/// Index of the taskbar whose Start button contains (x, y) and whose window is the one under the point
/// (a fullscreen app or a dead explorer must not lose clicks).
fn hits_start(x: i32, y: i32) -> Option<usize> {
    (0..RECT_N.load(Relaxed).min(MAX_RECTS)).find(|&i| {
        let tray = HWND(RECT_HWND[i].load(Relaxed) as *mut _);
        let [left, top, right, bottom] = RECTS[i].each_ref().map(|v| v.load(Relaxed));
        let r = live_start_rect(tray).unwrap_or(Rect { left, top, right, bottom });
        // `<=` on the right: Explorer's window ends 1 px before the button (seen at 200%).
        if !(x >= r.left && x <= r.right && y >= r.top && y < r.bottom) {
            return false;
        }
        // SAFETY: plain hit-test calls, no blocking.
        unsafe { IsWindow(Some(tray)).as_bool() && GetAncestor(WindowFromPoint(POINT { x, y }), GA_ROOT) == tray }
    })
}

/// Is (x, y) inside a taskbar we track?
fn over_tray(x: i32, y: i32) -> bool {
    RECT_HWND[..RECT_N.load(Relaxed).min(MAX_RECTS)].iter().any(|h| {
        let mut r = RECT::default();
        // SAFETY: valid out pointer; a dead window just fails.
        unsafe { GetWindowRect(HWND(h.load(Relaxed) as *mut _), &mut r) }.is_ok() && x >= r.left && x < r.right && y >= r.top && y < r.bottom
    })
}

unsafe extern "system" fn ms_proc(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        let msg = wp.0 as u32;
        if msg == WM_MOUSEMOVE {
            // SAFETY: for WH_MOUSE_LL with HC_ACTION, lp points at an MSLLHOOKSTRUCT.
            let m = unsafe { &*(lp.0 as *const MSLLHOOKSTRUCT) };
            let over = over_tray(m.pt.x, m.pt.y);
            // UIA events miss some moves of the button (a new taskbar alignment): re-read it before it can be clicked.
            if over != OVER_TRAY.swap(over, Relaxed) && over {
                let h = UI_HWND.load(Relaxed);
                // SAFETY: PostMessageW is safe from any thread; a stale HWND just fails.
                unsafe {
                    let _ = PostMessageW(Some(HWND(h as *mut _)), WM_APP_REFRESH, WPARAM(1), LPARAM(0));
                }
            }
        }
        if matches!(msg, WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN) && PANEL_VISIBLE.load(Relaxed) && !POPUP_OPEN.load(Relaxed) {
            // SAFETY: for WH_MOUSE_LL with HC_ACTION, lp points at an MSLLHOOKSTRUCT.
            let m = unsafe { &*(lp.0 as *const MSLLHOOKSTRUCT) };
            let r = &PANEL_RECT;
            let (x, y) = (m.pt.x, m.pt.y);
            let inside = x >= r[0].load(Relaxed) && x < r[2].load(Relaxed) && y >= r[1].load(Relaxed) && y < r[3].load(Relaxed);
            // The Start button keeps its toggle; the click itself always passes through.
            if m.flags & LLMHF_INJECTED == 0 && !inside && hits_start(x, y).is_none() {
                let h = UI_HWND.load(Relaxed);
                // SAFETY: PostMessageW is safe from any thread; a stale HWND just fails.
                unsafe {
                    let _ = PostMessageW(Some(HWND(h as *mut _)), WM_APP_CLOSE, WPARAM(0), LPARAM(0));
                }
            }
        }
        if msg == WM_LBUTTONDOWN || msg == WM_LBUTTONUP {
            // SAFETY: for WH_MOUSE_LL with HC_ACTION, lp points at an MSLLHOOKSTRUCT.
            let m = unsafe { &*(lp.0 as *const MSLLHOOKSTRUCT) };
            // Injected buttons are never swallowed and never touch the swallow flag.
            let injected = m.flags & LLMHF_INJECTED != 0;
            if !injected {
                if msg == WM_LBUTTONDOWN {
                    if hits_start(m.pt.x, m.pt.y).is_some() {
                        BTN_DOWN_SWALLOWED.store(true, Relaxed);
                        return LRESULT(1);
                    }
                } else if BTN_DOWN_SWALLOWED.swap(false, Relaxed) {
                    // We swallowed the real down, so the real up goes too.
                    if let Some(i) = hits_start(m.pt.x, m.pt.y) {
                        // As for the Win key: the swallowed click gives no foreground right, our own input does.
                        send_mask();
                        post_toggle(1, i);
                    }
                    return LRESULT(1);
                }
            }
        }
    }
    // SAFETY: forwarding the hook chain.
    unsafe { CallNextHookEx(None, code, wp, lp) }
}

fn hook_thread(ready: std::sync::mpsc::Sender<Result<()>>) {
    // SAFETY: standard hook install and message loop on this thread; the loop never ends, the OS removes the hooks at process exit.
    unsafe {
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST);
        let hooks = GetModuleHandleW(None).map(|h| HINSTANCE(h.0)).and_then(|hi| {
            let kb = SetWindowsHookExW(WH_KEYBOARD_LL, Some(kb_proc), Some(hi), 0)?;
            match SetWindowsHookExW(WH_MOUSE_LL, Some(ms_proc), Some(hi), 0) {
                Ok(ms) => Ok((kb, ms)),
                Err(e) => {
                    let _ = UnhookWindowsHookEx(kb);
                    Err(e)
                }
            }
        });
        let (kb, ms) = match hooks {
            Ok(h) => h,
            Err(e) => {
                let _ = ready.send(Err(e));
                return;
            }
        };
        let _ = ready.send(Ok(()));
        // Hooks are removed by the OS when the process exits; GetMessageW only ends on WM_QUIT.
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        let _ = UnhookWindowsHookEx(kb);
        let _ = UnhookWindowsHookEx(ms);
    }
}

pub unsafe extern "system" fn on_desktop_switch(_: HWINEVENTHOOK, _: u32, _: HWND, _: i32, _: i32, _: u32, _: u32) {
    reset_winkey();
}

/// The helper's whole life: the keyboard hook and a message loop until the installer closes its window.
pub fn run_keys() -> Result<()> {
    // SAFETY: standard registrations on this thread; the OS removes the hook at process exit.
    unsafe {
        let _single = CreateMutexW(None, false, w!("Local\\TrueStart.Keys"))?;
        if GetLastError() == ERROR_ALREADY_EXISTS {
            return Ok(());
        }
        HELPER.store(true, Relaxed);
        *WK.lock().expect("WK not poisoned") = Some(WinKey::new(false));
        let hinst = HINSTANCE(GetModuleHandleW(None)?.0);
        let class = WNDCLASSW { lpfnWndProc: Some(keys_wndproc), hInstance: hinst, lpszClassName: w!("TrueStart.Keys"), ..Default::default() };
        if RegisterClassW(&class) == 0 {
            return Err(windows::core::Error::from_thread());
        }
        CreateWindowExW(WINDOW_EX_STYLE(0), w!("TrueStart.Keys"), None, WS_POPUP, 0, 0, 0, 0, None, None, Some(hinst), None)?;
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST);
        SetWindowsHookExW(WH_KEYBOARD_LL, Some(kb_proc), Some(hinst), 0)?;
        // Locking the PC or Ctrl+Alt+Del can hide a key-up from us.
        SetWinEventHook(EVENT_SYSTEM_DESKTOPSWITCH, EVENT_SYSTEM_DESKTOPSWITCH, None, Some(on_desktop_switch), 0, 0, WINEVENT_OUTOFCONTEXT);
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
            DispatchMessageW(&msg);
        }
    }
    Ok(())
}

unsafe extern "system" fn keys_wndproc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    // SAFETY: standard window procedure.
    unsafe {
        if m == WM_DESTROY {
            PostQuitMessage(0);
        }
        DefWindowProcW(h, m, wp, lp)
    }
}

/// Spawns the hook thread and returns once both hooks are installed. `ui` receives WM_APP_TOGGLE.
pub fn start(ui: HWND) -> Result<()> {
    UI_HWND.store(ui.0 as isize, Relaxed);
    // stage2 = false: Win+S/Q interception is off.
    *WK.lock().expect("WK not poisoned") = Some(WinKey::new(false));
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || hook_thread(tx));
    rx.recv().expect("hook thread reports")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_event_maps_sys_messages() {
        assert_eq!(key_event(WM_SYSKEYDOWN), Some(true));
        assert_eq!(key_event(WM_SYSKEYUP), Some(false));
        assert_eq!(key_event(WM_KEYDOWN), Some(true));
        assert_eq!(key_event(WM_KEYUP), Some(false));
        assert_eq!(key_event(WM_CHAR), None);
    }
}
