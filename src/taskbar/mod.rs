//! Tracks the taskbar Start button rects: Explorer's `Start` window, else UI Automation. No polling.
//! shortcut: no property-changed event (windows 0.101 bug).

pub mod placement;

use std::sync::atomic::{AtomicU32, Ordering::Relaxed};

use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, PCWSTR, Ref, Result, implement, w};

use crate::messages::{WM_APP_REFRESH, WM_APP_TOGGLE};
use crate::input::hooks;
use crate::taskbar::placement::Rect;

const TIMER_DEBOUNCE: usize = 1;

/// Registered "TaskbarCreated" message id, readable while the Tracker is borrowed.
pub static TASKBAR_CREATED: AtomicU32 = AtomicU32::new(0);

#[derive(Clone, Copy, Debug)]
pub struct TaskbarInfo {
    pub start: Rect,
    pub taskbar: Rect,
    pub monitor: Rect,
    pub work: Rect,
    /// Under a program in full screen: Explorer has then taken it out of the topmost windows.
    pub covered: bool,
}

/// Taskbar icons centred (Settings > Taskbar behaviours)? A missing value is Windows 11's default: centred.
pub fn centered() -> bool {
    let (mut v, mut size) = (1u32, 4u32);
    // SAFETY: `v` and `size` are valid for the call; a failed read leaves v at 1.
    unsafe {
        let _ = RegGetValueW(
            HKEY_CURRENT_USER,
            w!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced"),
            w!("TaskbarAl"),
            RRF_RT_REG_DWORD,
            None,
            Some(&mut v as *mut u32 as *mut _),
            Some(&mut size),
        );
    }
    v != 0
}

fn rect(r: RECT) -> Rect {
    Rect { left: r.left, top: r.top, right: r.right, bottom: r.bottom }
}

/// Where the Start button of taskbar `tray` is right now: Explorer keeps a hidden "Start" child window on it.
/// Quick enough for the mouse hook. None if this Windows has no such window: use the UIA rect then.
pub fn live_start_rect(tray: HWND) -> Option<Rect> {
    let mut r = RECT::default();
    // SAFETY: plain window queries, valid out pointer.
    unsafe {
        let h = FindWindowExW(Some(tray), None, w!("Start"), None).ok()?;
        GetWindowRect(h, &mut r).ok()?;
    }
    (r.right > r.left && r.bottom > r.top).then(|| rect(r))
}

fn taskbars() -> Vec<HWND> {
    unsafe extern "system" fn cb(h: HWND, lp: LPARAM) -> BOOL {
        let mut buf = [0u16; 64];
        // SAFETY: lp is the &mut Vec passed below; buf is a valid local.
        unsafe {
            let n = GetClassNameW(h, &mut buf) as usize;
            let name = String::from_utf16_lossy(&buf[..n]);
            if name == "Shell_TrayWnd" || name == "Shell_SecondaryTrayWnd" {
                (*(lp.0 as *mut Vec<HWND>)).push(h);
            }
        }
        TRUE
    }
    let mut v: Vec<HWND> = Vec::new();
    // SAFETY: v outlives the synchronous enumeration.
    unsafe {
        let _ = EnumWindows(Some(cb), LPARAM(&mut v as *mut _ as isize));
    }
    v
}

/// Every taskbar with its Start button. UI Automation is asked only where Explorer has no `Start` window; one failed
/// answer keeps the rect from `old`. A taskbar with neither stays listed with an empty rect: the mouse hook tracks
/// only listed ones, and asks again when the cursor enters it.
fn find_start_buttons(uia: &IUIAutomation, old: &[(HWND, Rect)]) -> Vec<(HWND, Rect)> {
    let known = |h| old.iter().find(|(o, _)| *o == h).map(|&(_, r)| r);
    taskbars().into_iter().map(|h| (h, live_start_rect(h).or_else(|| uia_start_rect(uia, h)).or_else(|| known(h)).unwrap_or_default())).collect()
}

fn uia_start_rect(uia: &IUIAutomation, tray: HWND) -> Option<Rect> {
    // SAFETY: COM calls on the UI thread.
    unsafe {
        let cond = uia.CreatePropertyCondition(UIA_AutomationIdPropertyId, &VARIANT::from("StartButton")).ok()?;
        uia.ElementFromHandle(tray).and_then(|root| root.FindFirst(TreeScope_Descendants, &cond)).and_then(|b| b.CurrentBoundingRectangle()).ok().map(rect).filter(|r| r.right > r.left && r.bottom > r.top)
    }
}

/// Runs on a UIA thread: only posts to the UI thread.
// No property-changed handler: windows 0.101's shim takes the caller-owned VARIANT by value and drops it,
// so UIA's own clear double-frees (heap corruption). Structure events cover the rect changes.
#[implement(IUIAutomationStructureChangedEventHandler)]
struct Handler(isize);

impl IUIAutomationStructureChangedEventHandler_Impl for Handler_Impl {
    fn HandleStructureChangedEvent(&self, _s: Ref<'_, IUIAutomationElement>, _t: StructureChangeType, _id: *const windows::Win32::System::Com::SAFEARRAY) -> Result<()> {
        // SAFETY: PostMessageW is safe from any thread; a stale HWND just fails.
        unsafe {
            let _ = PostMessageW(Some(HWND(self.0 as *mut _)), WM_APP_REFRESH, WPARAM(0), LPARAM(0));
        }
        Ok(())
    }
}

pub struct Tracker {
    ui: HWND,
    uia: IUIAutomation,
    handler: IUIAutomationStructureChangedEventHandler,
    taskbar_created: u32,
    rects: Vec<(HWND, Rect)>,
    debounce_armed: bool,
    registered_ok: bool,
}

impl Tracker {
    pub fn new(ui: HWND) -> Result<Tracker> {
        // SAFETY: COM was initialised on this (UI) thread by the caller.
        let (uia, taskbar_created) = unsafe { (CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)?, RegisterWindowMessageW(w!("TaskbarCreated"))) };
        let mut t = Tracker { ui, uia, handler: Handler(ui.0 as isize).into(), taskbar_created, rects: Vec::new(), debounce_armed: false, registered_ok: false };
        TASKBAR_CREATED.store(taskbar_created, Relaxed);
        t.rebind();
        Ok(t)
    }

    /// Re-registers the UIA events on the current taskbars, then refreshes.
    fn rebind(&mut self) {
        // SAFETY: COM calls on the UI thread.
        unsafe {
            let _ = self.uia.RemoveAllEventHandlers();
            let bars = taskbars();
            let mut ok = !bars.is_empty();
            for b in bars {
                let r = self.uia.ElementFromHandle(b).and_then(|root| self.uia.AddStructureChangedEventHandler(&root, TreeScope_Subtree, None, &self.handler));
                if let Err(e) = r {
                    eprintln!("truestart: UIA event registration failed: {e}");
                    ok = false;
                }
            }
            self.refresh();
            // A toggle retries the rebind while this is false (no polling timer).
            self.registered_ok = ok;
        }
    }

    pub fn refresh(&mut self) {
        self.rects = find_start_buttons(&self.uia, &self.rects);
        hooks::set_start_rects(&self.rects);
    }

    /// true = handled. WM_APP_TOGGLE is never consumed: it only schedules a refresh.
    pub fn on_message(&mut self, msg: u32, wp: WPARAM, lp: LPARAM) -> bool {
        // SAFETY: timer and string reads on our own window, UI thread.
        unsafe {
            match msg {
                m if m == self.taskbar_created || m == WM_DISPLAYCHANGE => self.rebind(),
                WM_SETTINGCHANGE => {
                    if lp.0 != 0 && PCWSTR(lp.0 as *const u16).to_string().is_ok_and(|s| s == "TraySettings") {
                        self.arm_debounce();
                    }
                    return false;
                }
                // The cursor entered a taskbar: a click may follow at once.
                WM_APP_REFRESH if wp.0 == 1 => self.refresh(),
                WM_APP_REFRESH => self.arm_debounce(),
                WM_APP_TOGGLE => {
                    if self.registered_ok {
                        self.arm_debounce();
                    } else {
                        self.rebind();
                    }
                    return false;
                }
                WM_TIMER if wp.0 == TIMER_DEBOUNCE => {
                    let _ = KillTimer(Some(self.ui), TIMER_DEBOUNCE);
                    self.debounce_armed = false;
                    self.refresh();
                }
                _ => return false,
            }
        }
        true
    }

    /// Refresh at most 250 ms after the FIRST event of a burst, so a steady stream cannot starve it.
    fn arm_debounce(&mut self) {
        if !self.debounce_armed {
            self.debounce_armed = true;
            // SAFETY: timer on our own window.
            unsafe { SetTimer(Some(self.ui), TIMER_DEBOUNCE, 250, None) };
        }
    }

    pub fn for_rect_index(&self, i: usize) -> Option<TaskbarInfo> {
        let &(tray, start) = self.rects.get(i)?;
        info(tray, start)
    }

    /// The taskbar on the monitor under (x, y): the Win key opens the menu where the cursor is.
    pub fn for_point(&self, x: i32, y: i32) -> Option<TaskbarInfo> {
        // SAFETY: plain monitor queries.
        let mon = unsafe { MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST) };
        let &(tray, start) = self.rects.iter().find(|(h, _)| unsafe { MonitorFromWindow(*h, MONITOR_DEFAULTTONEAREST) } == mon)?;
        info(tray, start)
    }
}

fn info(tray: HWND, start: Rect) -> Option<TaskbarInfo> {
    let start = live_start_rect(tray).unwrap_or(start);
    if start == Rect::default() {
        return None; // not known yet: the menu opens at the corner of the screen under the cursor
    }
    // SAFETY: GetWindowRect/GetMonitorInfoW write into valid locals.
    unsafe {
        let mut tb = RECT::default();
        GetWindowRect(tray, &mut tb).ok()?;
        let mut mi = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        GetMonitorInfoW(MonitorFromWindow(tray, MONITOR_DEFAULTTONEAREST), &mut mi).ok().ok()?;
        Some(TaskbarInfo { start, taskbar: rect(tb), monitor: rect(mi.rcMonitor), work: rect(mi.rcWork), covered: GetWindowLongPtrW(tray, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST.0 == 0 })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_taskbar_that_is_not_topmost_is_covered() {
        for (ex, covered) in [(WS_EX_TOPMOST, false), (WS_EX_TOOLWINDOW, true)] {
            // SAFETY: a plain system-class window in the place of a taskbar.
            let bar = unsafe { CreateWindowExW(ex, w!("STATIC"), None, WS_POPUP, 0, 0, 9, 9, None, None, None, None) }.unwrap();
            assert_eq!(info(bar, Rect { left: 0, top: 0, right: 9, bottom: 9 }).unwrap().covered, covered);
        }
    }
}
