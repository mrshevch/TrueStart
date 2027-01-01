//! Low-level keyboard and mouse hooks on a dedicated thread. Callbacks do O(1) work:
//! atomics, one short mutex, SendInput for the mask, and PostMessageW. No allocation, no COM.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicIsize, AtomicU32, AtomicUsize, Ordering::Relaxed};

use windows::Win32::Foundation::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::Security::{GetSidSubAuthority, GetTokenInformation, TOKEN_MANDATORY_LABEL, TOKEN_QUERY, TokenIntegrityLevel};
use windows::Win32::System::SystemInformation::GetTickCount;
use windows::Win32::System::SystemServices::SECURITY_MANDATORY_MEDIUM_RID;
use windows::Win32::System::Threading::{
    CreateMutexW, GetCurrentThread, GetCurrentThreadId, INFINITE, OpenProcess, OpenProcessToken, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE, SetThreadPriority,
    THREAD_PRIORITY_HIGHEST, WaitForSingleObject,
};
use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{PCWSTR, Result, w};

use crate::messages::{WM_APP_CLOSE, WM_APP_REFRESH, WM_APP_TOGGLE};
use crate::taskbar::placement::Rect;
use crate::system::away::{self, Mode};
use crate::system::running::exe_of;
use crate::taskbar::live_start_rect;
use crate::input::winkey::{Action, MASK_VK, Verdict, WinKey};

const MAX_RECTS: usize = 8;

static UI_HWND: AtomicIsize = AtomicIsize::new(0);
/// This process is the elevated helper (`--keys`), not the menu.
static HELPER: AtomicBool = AtomicBool::new(false);
/// The left press that was swallowed, whose release must be too: on a Start button (true) or the second half of a double-click.
static PRESS: Mutex<Option<bool>> = Mutex::new(None);
/// The hook thread, and where its mouse hook last saw the pointer.
static HOOK_THREAD: AtomicU32 = AtomicU32::new(0);
static SEEN: [AtomicI32; 2] = [const { AtomicI32::new(0) }; 2];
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
// The pointer is between a row and its list: see `set_way`.
static WAY: AtomicBool = AtomicBool::new(false);
// Where lists run back: see `shield`.
static SHIELDS: Shields = Shields::new();
// The right (1) or middle (2) button went down there: its release is held back as well.
static HELD_BACK: AtomicU32 = AtomicU32::new(0);
// The last real left press (ms, x, y). SECOND_CLICK: it chose something and closed the menu, so a second press right after it
// is the rest of a double-click.
static LAST_DOWN: (AtomicU32, AtomicI32, AtomicI32) = (AtomicU32::new(0), AtomicI32::new(0), AtomicI32::new(0));
static SECOND_CLICK: AtomicBool = AtomicBool::new(false);
// For `on_foreground`: when the hooks last saw a real key or mouse button (ms of GetTickCount; our own injected keys follow
// every tap), the taskbar that is in front or 0, when the panel was last hidden.
static INPUT_AT: AtomicU32 = AtomicU32::new(0);
static TRAY: AtomicIsize = AtomicIsize::new(0);
static HIDDEN_AT: AtomicU32 = AtomicU32::new(0);
// The system Start is in use (ADR 0006): Win, Ctrl+Esc and the Start button pass. The window property tells the helper.
static AWAY: AtomicBool = AtomicBool::new(false);
const AWAY_PROP: PCWSTR = w!("TrueStart.Away");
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
    } else {
        // SAFETY: plain query.
        HIDDEN_AT.store(unsafe { GetTickCount() }, Relaxed);
    }
    PANEL_VISIBLE.store(r.is_some(), Relaxed);
}

pub fn set_popup_open(open: bool) {
    WAY.store(false, Relaxed);
    POPUP_OPEN.store(open, Relaxed);
}

/// Whether the pointer is between a row and its open list, in the look "Aquarium". Windows gives a click there to the program beneath,
/// whose window would come in front and close the menu.
pub fn set_way(on: bool) {
    WAY.store(on, Relaxed);
}

/// Is a press kept from what is beneath? `way`: see `set_way`; `back`: on a list that runs back.
fn kept_off(panel: bool, popup: bool, way: bool, back: bool) -> bool {
    if popup { way } else { panel && back }
}

/// A list of the look "Aquarium" still runs back there, though its window is gone: a click on it must not reach what is beneath.
pub fn shield(r: Option<Rect>) {
    // SAFETY: plain query.
    SHIELDS.set(r, unsafe { GetTickCount() });
}

/// The places of the last lists that ran back, and since when (ms). A list and those that hang from it go together.
struct Shields {
    slots: [([AtomicI32; 4], AtomicU32); 8],
    next: AtomicUsize,
}

impl Shields {
    const fn new() -> Self {
        Shields { slots: [const { ([const { AtomicI32::new(0) }; 4], AtomicU32::new(0)) }; 8], next: AtomicUsize::new(0) }
    }

    /// None: no list runs back any more.
    fn set(&self, r: Option<Rect>, now: u32) {
        let put = |(slot, since): &([AtomicI32; 4], AtomicU32), r: Rect| {
            slot.iter().zip([r.left, r.top, r.right, r.bottom]).for_each(|(s, v)| s.store(v, Relaxed));
            since.store(now, Relaxed);
        };
        match r {
            Some(r) => put(&self.slots[self.next.fetch_add(1, Relaxed) % 8], r),
            None => self.slots.iter().for_each(|s| put(s, Rect::default())),
        }
    }

    /// Whether a press at `ms`, `x`, `y` falls on one of them.
    fn cover(&self, (ms, x, y): (u32, i32, i32)) -> bool {
        self.slots.iter().any(|(r, since)| {
            let r = r.each_ref().map(|v| v.load(Relaxed));
            ms.wrapping_sub(since.load(Relaxed)) <= 250 && (r[0]..r[2]).contains(&x) && (r[1]..r[3]).contains(&y)
        })
    }
}

/// Right and middle button: whether the event is kept from the window beneath. A press on a list that runs back is, and its release.
fn keep(held: &AtomicU32, msg: u32, shielded: bool) -> bool {
    let button = if matches!(msg, WM_RBUTTONDOWN | WM_RBUTTONUP) { 1 } else { 2 };
    match msg {
        WM_RBUTTONDOWN | WM_MBUTTONDOWN if shielded => {
            held.fetch_or(button, Relaxed);
            true
        }
        WM_RBUTTONDOWN | WM_MBUTTONDOWN => {
            held.fetch_and(!button, Relaxed);
            false
        }
        WM_RBUTTONUP | WM_MBUTTONUP => held.fetch_and(!button, Relaxed) & button != 0,
        _ => false,
    }
}

/// The user chose something in the menu, which now closes: see SECOND_CLICK.
pub fn expect_second_click() {
    SECOND_CLICK.store(true, Relaxed);
}

/// Are two presses (ms, x, y) one double-click?
/// Windows allows 2 px of movement at any scaling, too little for a hand on a 4K screen.
fn is_second_click(first: (u32, i32, i32), second: (u32, i32, i32), limit_ms: u32) -> bool {
    second.0.wrapping_sub(first.0) <= limit_ms && (second.1 - first.1).abs() <= 16 && (second.2 - first.2).abs() <= 16
}

/// A real left press (`down`) or release: swallow it, and toggle the menu? `start`: it is on a Start button of ours.
fn on_left(press: &mut Option<bool>, down: bool, second: bool, start: bool) -> (bool, bool) {
    if down {
        *press = (second || start).then_some(!second);
        return (press.is_some(), false);
    }
    // Swallowed exactly if its press was.
    press.take().map_or((false, false), |on_start| (true, on_start && start))
}

fn pointer() -> (i32, i32) {
    let mut p = POINT::default();
    // SAFETY: valid out pointer.
    let _ = unsafe { GetCursorPos(&mut p) };
    (p.x, p.y)
}

/// Has the pointer moved without the mouse hook? Then: is an administrator window in front, which hides the mouse from it?
pub fn mouse_lost() -> Option<bool> {
    missed((SEEN[0].load(Relaxed), SEEN[1].load(Relaxed)), pointer()).then(elevated_in_front)
}

/// The hook sees each place one event late, hence the distance.
fn missed(seen: (i32, i32), now: (i32, i32)) -> bool {
    (now.0 - seen.0).abs().max((now.1 - seen.1).abs()) > 50
}

/// Installs the mouse hook again: Windows removes a slow one without a word.
pub fn renew_mouse() {
    // SAFETY: posting to our own thread.
    let _ = unsafe { PostThreadMessageW(HOOK_THREAD.load(Relaxed), WM_APP, WPARAM(0), LPARAM(0)) };
}

pub fn reset_winkey() {
    if let Ok(mut p) = PRESS.lock() {
        *p = None;
    }
    if let Ok(mut g) = WK.lock()
        && let Some(w) = g.as_mut()
    {
        w.reset();
    }
}

pub fn away() -> bool {
    AWAY.load(Relaxed)
}

/// Only after `start`, which knows the window.
pub fn set_away(on: bool) {
    let h = HWND(UI_HWND.load(Relaxed) as *mut _);
    // SAFETY: a property of our own window; the value is a mere flag.
    unsafe {
        let _ = if on { SetPropW(h, AWAY_PROP, Some(HANDLE(1 as _))) } else { RemovePropW(h, AWAY_PROP).map(drop) };
    }
    AWAY.store(on, Relaxed);
    reset_winkey();
}

fn send_key(vk: VIRTUAL_KEY, flags: &[KEYBD_EVENT_FLAGS]) {
    let mk = |&flags| INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: vk, dwFlags: flags, ..Default::default() } } };
    let i: Vec<INPUT> = flags.iter().map(mk).collect();
    // SAFETY: valid INPUT slice.
    unsafe { SendInput(&i, size_of::<INPUT>() as i32) };
}

const DOWN_UP: [KEYBD_EVENT_FLAGS; 2] = [KEYBD_EVENT_FLAGS(0), KEYEVENTF_KEYUP];

fn send_mask() {
    send_key(VIRTUAL_KEY(MASK_VK), &DOWN_UP);
}

/// Does `h` belong to the system Start or to Search?
fn is_host(h: HWND) -> bool {
    let exe = exe_of(h).unwrap_or_default();
    ["SearchHost.exe", "StartMenuExperienceHost.exe"].iter().any(|n| exe.rsplit('\\').next().is_some_and(|e| e.eq_ignore_ascii_case(n)))
}

/// Closes the system Start or Search if it is in front: Windows then refuses the foreground to everybody else, and the menu
/// would open without the keyboard. Waits until it is gone (about 20 ms), 200 ms at most. Our hooks ignore this Esc.
pub fn dismiss_host() {
    // SAFETY: plain queries.
    unsafe {
        let front = GetForegroundWindow();
        if !is_host(front) {
            return;
        }
        // Opened by Ctrl+Esc, Ctrl is still down and would make our Esc the same shortcut.
        for vk in [VK_LCONTROL, VK_RCONTROL].into_iter().filter(|vk| GetAsyncKeyState(vk.0 as i32) < 0) {
            send_key(vk, &[KEYEVENTF_KEYUP]);
        }
        send_key(VK_ESCAPE, &DOWN_UP);
        for _ in 0..40 {
            if GetForegroundWindow() != front {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }
}

fn post(msg: u32, wp: usize, lp: usize) {
    let h = UI_HWND.load(Relaxed);
    // SAFETY: PostMessageW is safe from any thread; a stale HWND just fails.
    unsafe {
        let _ = PostMessageW(Some(HWND(h as *mut _)), msg, WPARAM(wp), LPARAM(lp as isize));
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

/// The running menu's window, unless the system Start is in use.
fn active_menu() -> Option<HWND> {
    // SAFETY: plain window queries.
    unsafe { FindWindowW(w!("TrueStart.Panel"), None).ok().filter(|&h| GetPropW(h, AWAY_PROP).is_invalid()) }
}

fn helper_toggle() {
    // Without a running menu the system Start opens as usual.
    let Some(panel) = active_menu() else { return };
    // SAFETY: plain window calls.
    unsafe {
        send_mask();
        // Our injected key gave us the foreground right: hand it on, or the menu would open behind.
        let mut pid = 0;
        GetWindowThreadProcessId(panel, Some(&mut pid));
        let _ = AllowSetForegroundWindow(pid);
        let _ = PostMessageW(Some(panel), WM_APP_TOGGLE, WPARAM(0), LPARAM(0));
    }
}

/// Windows hides key-ups while an administrator window is in front: before a press, lets go of every Shift, Ctrl, Alt and Win
/// that is up by now. Not of the pressed key itself: inside the hook Windows does not count it as down yet.
fn release_hidden(w: &mut WinKey, pressed: u16, is_down: impl Fn(u16) -> bool) {
    for vk in (VK_LSHIFT.0..=VK_RMENU.0).chain([VK_LWIN.0, VK_RWIN.0]).filter(|&vk| vk != pressed && !is_down(vk)) {
        // The decision is dropped: a Win released long ago must not open the menu now.
        w.on_key(vk, false, false);
    }
}

unsafe extern "system" fn kb_proc(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        // SAFETY: for WH_KEYBOARD_LL with HC_ACTION, lp points at a KBDLLHOOKSTRUCT.
        let k = unsafe { &*(lp.0 as *const KBDLLHOOKSTRUCT) };
        if let Some(down) = key_event(wp.0 as u32) {
            let injected = k.flags.0 & LLKHF_INJECTED.0 != 0;
            if !injected {
                INPUT_AT.store(k.time, Relaxed);
            }
            if away() {
                // SAFETY: forwarding the hook chain.
                return unsafe { CallNextHookEx(None, code, wp, lp) };
            }
            // The guard is a temporary: it is dropped before SendInput can re-enter this hook.
            let dec = WK.lock().ok().and_then(|mut g| g.as_mut().map(|w| {
                if down && !injected {
                    // SAFETY: plain query.
                    release_hidden(w, k.vkCode as u16, |vk| unsafe { GetAsyncKeyState(vk as i32) } < 0);
                }
                w.on_key(k.vkCode as u16, down, injected)
            }));
            if let Some(dec) = dec {
                if HELPER.load(Relaxed) {
                    // The helper swallows nothing, so Ctrl+Esc over an administrator window stays with Windows.
                    if dec.action == Action::Toggle && dec.verdict != Verdict::Swallow && elevated_in_front() {
                        helper_toggle();
                    }
                    // SAFETY: forwarding the hook chain.
                    return unsafe { CallNextHookEx(None, code, wp, lp) };
                }
                // Mask first, then toggle: the injected input gives the UI thread the foreground right.
                if dec.verdict == Verdict::MaskThenPass || dec.action == Action::Toggle {
                    send_mask();
                }
                match dec.action {
                    Action::Toggle => post(WM_APP_TOGGLE, 0, 0),
                    Action::Close if PANEL_VISIBLE.load(Relaxed) => post(WM_APP_CLOSE, 0, 0),
                    _ => {}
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
        // SAFETY: plain query.
        on_button(r, x, y) && unsafe { IsWindow(Some(tray)) }.as_bool() && root_at(x, y) == tray
    })
}

fn on_button(r: Rect, x: i32, y: i32) -> bool {
    // `<=` on the right: Explorer's window ends 1 px before the button (seen at 200%).
    x >= r.left && x <= r.right && y >= r.top && y < r.bottom
}

fn root_at(x: i32, y: i32) -> HWND {
    // SAFETY: plain hit-test calls, no blocking.
    unsafe { GetAncestor(WindowFromPoint(POINT { x, y }), GA_ROOT) }
}

fn class_of(h: HWND) -> String {
    let mut buf = [0u16; 64];
    // SAFETY: a bounded buffer.
    let n = unsafe { GetClassNameW(h, &mut buf) } as usize;
    String::from_utf16_lossy(&buf[..n])
}

fn is_tray(h: HWND) -> bool {
    matches!(class_of(h).as_str(), "Shell_TrayWnd" | "Shell_SecondaryTrayWnd")
}

/// The helper's `hits_start`: it tracks no taskbars. A press counts only where the menu's own hook is blind.
fn helper_hits_start(x: i32, y: i32, down: bool) -> bool {
    let tray = root_at(x, y);
    is_tray(tray) && live_start_rect(tray).is_some_and(|r| on_button(r, x, y)) && (!down || active_menu().is_some() && elevated_in_front())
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
        // SAFETY: for WH_MOUSE_LL with HC_ACTION, lp points at an MSLLHOOKSTRUCT.
        let m = unsafe { &*(lp.0 as *const MSLLHOOKSTRUCT) };
        // The place before this event: a move's own point can lie outside the screen.
        let (x, y) = pointer();
        SEEN[0].store(x, Relaxed);
        SEEN[1].store(y, Relaxed);
        if msg == WM_MOUSEMOVE {
            let over = over_tray(m.pt.x, m.pt.y);
            // UIA events miss some moves of the button (a new taskbar alignment): re-read it before it can be clicked.
            if over != OVER_TRAY.swap(over, Relaxed) && over {
                post(WM_APP_REFRESH, 1, 0);
            }
        } else if m.flags & LLMHF_INJECTED == 0 {
            INPUT_AT.store(m.time, Relaxed);
        }
        let press = matches!(msg, WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN);
        let shielded = press && kept_off(PANEL_VISIBLE.load(Relaxed), POPUP_OPEN.load(Relaxed), WAY.load(Relaxed), SHIELDS.cover((m.time, m.pt.x, m.pt.y)));
        if press && !shielded && PANEL_VISIBLE.load(Relaxed) && !POPUP_OPEN.load(Relaxed) {
            let r = &PANEL_RECT;
            let (x, y) = (m.pt.x, m.pt.y);
            let inside = x >= r[0].load(Relaxed) && x < r[2].load(Relaxed) && y >= r[1].load(Relaxed) && y < r[3].load(Relaxed);
            // The Start button keeps its toggle; the click itself always passes through.
            if m.flags & LLMHF_INJECTED == 0 && !inside && hits_start(x, y).is_none() {
                post(WM_APP_CLOSE, 0, 0);
            }
        }
        if m.flags & LLMHF_INJECTED == 0 && keep(&HELD_BACK, msg, shielded) {
            return LRESULT(1);
        }
        if (msg == WM_LBUTTONDOWN || msg == WM_LBUTTONUP) && !away() {
            // Injected buttons are never swallowed and never touch the press.
            if m.flags & LLMHF_INJECTED == 0 {
                let (down, helper) = (msg == WM_LBUTTONDOWN, HELPER.load(Relaxed));
                let second = shielded || down && {
                    let first = (LAST_DOWN.0.swap(m.time, Relaxed), LAST_DOWN.1.swap(m.pt.x, Relaxed), LAST_DOWN.2.swap(m.pt.y, Relaxed));
                    // SAFETY: plain query.
                    SECOND_CLICK.swap(false, Relaxed) && is_second_click(first, (m.time, m.pt.x, m.pt.y), unsafe { GetDoubleClickTime() })
                };
                let hit = if helper { None } else { hits_start(m.pt.x, m.pt.y) };
                let start = hit.is_some() || helper && helper_hits_start(m.pt.x, m.pt.y, down);
                // The guard is a temporary: it is dropped before SendInput can re-enter this hook.
                let (swallow, toggle) = PRESS.lock().map_or((false, false), |mut p| on_left(&mut p, down, second, start));
                if toggle && helper {
                    helper_toggle();
                } else if toggle {
                    // As for the Win key: the swallowed click gives no foreground right, our own input does.
                    send_mask();
                    post(WM_APP_TOGGLE, 1, hit.unwrap_or(0));
                }
                if swallow {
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
        HOOK_THREAD.store(GetCurrentThreadId(), Relaxed);
        let set_mouse = || SetWindowsHookExW(WH_MOUSE_LL, Some(ms_proc), Some(GetModuleHandleW(None)?.into()), 0);
        let hooks = GetModuleHandleW(None).and_then(|hi| {
            let kb = SetWindowsHookExW(WH_KEYBOARD_LL, Some(kb_proc), Some(hi.into()), 0)?;
            match set_mouse() {
                Ok(ms) => Ok((kb, ms)),
                Err(e) => {
                    let _ = UnhookWindowsHookEx(kb);
                    Err(e)
                }
            }
        });
        let (kb, mut ms) = match hooks {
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
            if msg.hwnd.is_invalid() && msg.message == WM_APP && let Ok(new) = set_mouse() {
                let _ = UnhookWindowsHookEx(std::mem::replace(&mut ms, new));
            }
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

/// Was the Start button tapped with a finger, and does that open the menu? None: no tap. Whether a taskbar was in front just
/// before the host, and ages in ms: since the hooks saw a key or a mouse button (Search can be slow to come after Win+S),
/// since the panel was hidden (a tap on Start over the open panel hides it, and must not open it again).
fn tapped_start(from_tray: bool, input: u32, hidden: u32) -> Option<bool> {
    (from_tray && input > 1000).then_some(hidden > 500)
}

/// The taskbar takes touch as pointer input, which no hook sees. What shows is the foreground: it goes to the taskbar, if it
/// is not there yet, and on to a window of the system Start or, where that is blocked, of Search. Runs on the UI thread.
/// shortcut: a tap on the taskbar's search box looks the same and opens TrueStart too; tell them apart if somebody minds.
pub unsafe extern "system" fn on_foreground(_: HWINEVENTHOOK, _: u32, h: HWND, _: i32, _: i32, _: u32, time: u32) {
    if away() {
        return;
    }
    // SAFETY: plain queries.
    let (root, now) = unsafe { (GetAncestor(h, GA_ROOT), GetTickCount()) };
    if is_tray(root) {
        TRAY.store(root.0 as isize, Relaxed);
        return;
    }
    // Taken, so one tap opens once, also if both hosts come to the front.
    let tray = TRAY.swap(0, Relaxed);
    let visible = PANEL_VISIBLE.load(Relaxed);
    let hidden = if visible { 0 } else { now.wrapping_sub(HIDDEN_AT.load(Relaxed)) };
    let Some(open) = tapped_start(tray != 0, time.wrapping_sub(INPUT_AT.load(Relaxed)), hidden) else { return };
    if !is_host(root) {
        return;
    }
    if !open {
        if visible {
            // Still open under a popup: the Esc below may give it the foreground back before it notices the loss.
            post(WM_APP_CLOSE, 0, 0);
        }
        return dismiss_host();
    }
    // As for a click: our own input gives the foreground right.
    send_mask();
    match RECT_HWND[..RECT_N.load(Relaxed).min(MAX_RECTS)].iter().position(|r| r.load(Relaxed) == tray) {
        Some(i) => post(WM_APP_TOGGLE, 1, i),
        None => post(WM_APP_TOGGLE, 0, 0),
    }
}

/// Ends the helper together with the menu, which an administrator's process cannot be told to do by the menu. The task's minute
/// trigger brings both back, unless the user chose "Exit".
fn end_with_menu() {
    for _ in 0..60 {
        // SAFETY: plain calls; the handle lives until this process ends.
        unsafe {
            if let Ok(panel) = FindWindowW(w!("TrueStart.Panel"), None) {
                let mut pid = 0;
                GetWindowThreadProcessId(panel, Some(&mut pid));
                if let Ok(menu) = OpenProcess(PROCESS_SYNCHRONIZE, false, pid) {
                    WaitForSingleObject(menu, INFINITE);
                    break;
                }
            }
        }
        // At sign-in the helper can be the first.
        std::thread::sleep(std::time::Duration::from_secs(1));
    }
    std::process::exit(0);
}

/// The helper's whole life: the keyboard and mouse hooks and a message loop until the menu ends or the installer closes its window.
pub fn run_keys() -> Result<()> {
    // SAFETY: standard registrations on this thread; the OS removes the hooks at process exit.
    unsafe {
        let _single = CreateMutexW(None, false, w!("Local\\TrueStart.Keys"))?;
        if GetLastError() == ERROR_ALREADY_EXISTS {
            return Ok(());
        }
        if away::load() == Mode::Exited {
            return Ok(());
        }
        std::thread::spawn(end_with_menu);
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
        SetWindowsHookExW(WH_MOUSE_LL, Some(ms_proc), Some(hinst), 0)?;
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
    let (x, y) = pointer();
    SEEN[0].store(x, Relaxed);
    SEEN[1].store(y, Relaxed);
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

    #[test]
    fn a_list_running_back_takes_the_click_for_a_quarter_of_a_second() {
        // The clock runs over in between.
        let since = u32::MAX - 100;
        let lists = Shields::new();
        let at = |ms: u32, x, y| lists.cover((since.wrapping_add(ms), x, y));
        assert!(!at(0, 0, 0), "no list runs back");
        lists.set(Some(Rect { left: 100, top: 50, right: 300, bottom: 400 }), since);
        // The list that hung from it.
        lists.set(Some(Rect { left: 310, top: 60, right: 500, bottom: 100 }), since);
        assert!(at(0, 310, 60) && !at(0, 305, 80) && !at(251, 310, 60));
        for (x, y) in [(100, 50), (299, 399), (200, 200)] {
            assert!(at(0, x, y) && at(250, x, y), "{x} {y}");
            assert!(!at(251, x, y), "{x} {y}");
        }
        for (x, y) in [(99, 200), (300, 200), (200, 49), (200, 400)] {
            assert!(!at(0, x, y), "{x} {y}");
        }
        lists.set(None, since);
        assert!(!at(0, 200, 200) && !at(0, 310, 60));
    }

    #[test]
    fn a_press_between_a_row_and_its_list_never_reaches_the_window_beneath() {
        for (panel, back) in [(false, false), (false, true), (true, false), (true, true)] {
            // The menu of the tray icon has no panel.
            assert!(kept_off(panel, true, true, back));
            assert!(!kept_off(panel, true, false, back), "elsewhere a click closes the lists");
            assert_eq!(kept_off(panel, false, true, back), panel && back, "no list is open");
        }
    }

    #[test]
    fn a_press_on_a_list_running_back_is_kept_with_its_release() {
        let held = AtomicU32::new(0);
        let kept = |msg, shielded| keep(&held, msg, shielded);
        for (down, up, other) in [(WM_RBUTTONDOWN, WM_RBUTTONUP, WM_MBUTTONUP), (WM_MBUTTONDOWN, WM_MBUTTONUP, WM_RBUTTONUP)] {
            assert!(kept(down, true) && !kept(other, false) && kept(up, false) && !kept(up, false));
            assert!(!kept(down, false) && !kept(up, false));
        }
        assert!(!kept(WM_LBUTTONDOWN, true) && !kept(WM_MOUSEMOVE, true));
    }

    #[test]
    fn a_hidden_release_does_not_spoil_the_next_keys() {
        const N1: u16 = 0x31;
        let (esc, shift, ctrl, lwin, rwin) = (VK_ESCAPE.0, VK_LSHIFT.0, VK_LCONTROL.0, VK_LWIN.0, VK_RWIN.0);
        // `seen` reaches the hook; then the keys of `held` are really down and the last key is pressed.
        let last = |seen: &[(u16, bool)], held: &[u16], pressed: u16| {
            let mut w = WinKey::new(false);
            for &(vk, down) in seen {
                w.on_key(vk, down, false);
            }
            release_hidden(&mut w, pressed, |vk| held.contains(&vk));
            let press = w.on_key(pressed, true, false);
            (press.verdict, press.action, w.on_key(pressed, false, false).action)
        };
        // Win+1, the release of Win is hidden, Ctrl+Esc.
        assert_eq!(last(&[(lwin, true), (N1, true), (N1, false), (ctrl, true)], &[ctrl], esc), (Verdict::Swallow, Action::Toggle, Action::None));
        // The same, then Ctrl+Left in the search.
        assert_eq!(last(&[(lwin, true), (N1, true), (N1, false), (ctrl, true)], &[ctrl], VK_LEFT.0), (Verdict::Pass, Action::None, Action::None));
        // The release of Shift is hidden, Win+Ctrl+D.
        assert_eq!(last(&[(shift, true), (lwin, true), (ctrl, true)], &[lwin, ctrl], 0x44), (Verdict::Pass, Action::Close, Action::None));
        // Right Win+1, its release is hidden, the left Win alone.
        assert_eq!(last(&[(rwin, true), (N1, true), (N1, false)], &[], lwin), (Verdict::Pass, Action::None, Action::Toggle));
        // Win alone, its release is hidden, a plain Esc.
        assert_eq!(last(&[(lwin, true)], &[], esc), (Verdict::Pass, Action::None, Action::None));
        // Win is really held: Win+Ctrl+Esc is not ours.
        assert_eq!(last(&[(lwin, true), (N1, true), (N1, false), (ctrl, true)], &[lwin, ctrl], esc), (Verdict::Pass, Action::None, Action::None));
    }

    #[test]
    fn only_a_quick_near_press_is_a_second_click() {
        let first = (u32::MAX - 100, 50, 50);
        assert!(is_second_click(first, (99, 55, 45), 500)); // the tick count wrapped
        assert!(!is_second_click(first, (600, 50, 50), 500));
        assert!(!is_second_click(first, (99, 50, 90), 500));
    }

    #[test]
    fn a_deaf_mouse_hook_is_noticed() {
        assert!(!missed((10, 2150), (0, 2159)));
        assert!(missed((900, 500), (10, 2150)));
        assert!(missed((0, 0), (0, -51)));
    }

    #[test]
    fn a_swallowed_press_takes_its_release_along() {
        // (down, second half of a double-click, on Start) -> (swallow, toggle)
        for (first, then, want) in [
            ((true, false, true), (false, false, true), (true, true)),
            ((true, false, true), (false, false, false), (true, false)), // released elsewhere
            ((true, false, false), (false, false, true), (false, false)), // pressed elsewhere
            ((true, true, true), (false, false, true), (true, false)),
        ] {
            let mut press = None;
            let step = |p: &mut _, (d, second, start)| on_left(p, d, second, start);
            assert_eq!(step(&mut press, first).0, want.0, "{first:?}");
            assert_eq!(step(&mut press, then), want, "{first:?}");
            assert_eq!(step(&mut press, then), (false, false), "one release for one press");
        }
    }

    #[test]
    fn a_tap_is_a_taskbar_then_a_host_with_no_input() {
        assert_eq!(tapped_start(true, 5000, 5000), Some(true));
        assert_eq!(tapped_start(false, 5000, 5000), None); // not from the taskbar
        assert_eq!(tapped_start(true, 800, 5000), None); // Win+S, or a mouse click on the search box
        assert_eq!(tapped_start(true, 40, 60), None); // the same while the panel was open
        assert_eq!(tapped_start(true, 5000, 60), Some(false)); // the same tap closed the panel
    }
}
