//! Window messages of the panel: pointer, keys, typing, timers.

use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::{ClientToScreen, ScreenToClient, ValidateRect};
use windows::Win32::System::Threading::{GetCurrentProcess, SetProcessWorkingSetSize};
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

use super::draw::accent;
use super::{CARET_TIMER, CASCADE_TIMER, Drag, Panel, TRIM_TIMER};
use crate::messages::WM_APP_PLACE;
use crate::ui::layout::{self, Nav, RowKind};
use crate::ui::menus::menu_delay;
use crate::win::{clipboard_text, post_box};

/// What Ctrl+V sends as WM_CHAR, on any keyboard layout.
const CTRL_V: u16 = 0x16;
/// The left button is down (wParam of the mouse messages); its constant would need another feature of `windows`.
const MK_LBUTTON: usize = 1;
/// A drag starts after this way up or down (px at 96 DPI): twice Windows' own 4 px, or a trembling click would start nothing.
const DRAG_START: f32 = 8.0;

impl Panel {
    pub fn wndproc(&mut self, msg: u32, wp: WPARAM, lp: LPARAM) -> Option<LRESULT> {
        let xy = || ((lp.0 & 0xFFFF) as i16 as f32, ((lp.0 >> 16) & 0xFFFF) as i16 as f32);
        if self.moving() && (matches!(msg, WM_CHAR | WM_CONTEXTMENU) || msg == WM_KEYDOWN && wp.0 != VK_ESCAPE.0 as usize) {
            return Some(LRESULT(0));
        }
        match msg {
            WM_ERASEBKGND => return Some(LRESULT(1)),
            WM_PAINT => {
                // SAFETY: validating our own client area.
                unsafe {
                    let _ = ValidateRect(Some(self.hwnd), None);
                }
                if self.visible {
                    self.paint();
                }
            }
            WM_MOUSEMOVE => {
                if !self.tracking_leave {
                    let mut tme = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: self.hwnd, dwHoverTime: 0 };
                    // SAFETY: valid struct for our own window.
                    self.tracking_leave = unsafe { TrackMouseEvent(&mut tme) }.is_ok();
                }
                let (x, y) = xy();
                let mut sp = POINT { x: x as i32, y: y as i32 };
                // SAFETY: valid point, our own window.
                let _ = unsafe { ClientToScreen(self.hwnd, &mut sp) };
                if self.last_mouse.replace((sp.x, sp.y)) == Some((sp.x, sp.y)) {
                    return Some(LRESULT(0));
                }
                if wp.0 & MK_LBUTTON == 0 {
                    // The release went elsewhere, for example to the UAC desktop.
                    if self.end_drag(false) {
                        self.paint();
                    }
                } else if self.drag_to(y) {
                    self.paint();
                    return Some(LRESULT(0));
                }
                let hit = layout::hit(&self.rows, x, y);
                if hit != self.hot {
                    // Asked for on every row: only the first one after a cascade may skip the delay.
                    let delay = hit.map(|i| (i, menu_delay())).filter(|&(i, _)| self.cascades(i));
                    // SAFETY: timers on our own window.
                    unsafe {
                        let _ = KillTimer(Some(self.hwnd), CASCADE_TIMER);
                        if let Some((_, ms)) = delay {
                            SetTimer(Some(self.hwnd), CASCADE_TIMER, ms, None);
                        }
                    }
                }
                self.set_hot(hit);
            }
            WM_TIMER if wp.0 == TRIM_TIMER => {
                // SAFETY: a timer on our own window; (MAX, MAX) is the documented "empty the working set" request.
                unsafe {
                    let _ = KillTimer(Some(self.hwnd), TRIM_TIMER);
                    if !self.visible {
                        let _ = SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX);
                    }
                }
            }
            WM_TIMER if wp.0 == CARET_TIMER => {
                self.caret = self.caret.map(|on| !on);
                if self.visible {
                    self.paint();
                }
            }
            WM_TIMER if wp.0 == CASCADE_TIMER => {
                // SAFETY: a timer on our own window.
                let _ = unsafe { KillTimer(Some(self.hwnd), CASCADE_TIMER) };
                // Not in the middle of a click: the menu loop of the cascade would eat the release.
                // SAFETY: plain query.
                let clicking = unsafe { GetKeyState(VK_LBUTTON.0 as i32) } < 0;
                if let Some(i) = self.hot.filter(|&i| self.visible && !clicking && self.cascades(i)) {
                    self.cascade(i);
                }
            }
            WM_MOUSELEAVE => {
                self.tracking_leave = false;
                // SAFETY: a timer on our own window.
                let _ = unsafe { KillTimer(Some(self.hwnd), CASCADE_TIMER) };
                self.set_hot(None);
            }
            WM_CONTEXTMENU => {
                let pt = POINT { x: (lp.0 & 0xFFFF) as i16 as i32, y: ((lp.0 >> 16) & 0xFFFF) as i16 as i32 };
                // (-1, -1): Shift+F10 or the Menu key, on the selected row.
                let (row, pt) = if pt.x == -1 && pt.y == -1 {
                    let Some(i) = self.hot else { return Some(LRESULT(0)) };
                    (Some(i), self.row_point(i))
                } else {
                    let mut c = pt;
                    // SAFETY: valid point, our own window.
                    let _ = unsafe { ScreenToClient(self.hwnd, &mut c) };
                    (layout::hit(&self.rows, c.x as f32, c.y as f32), pt)
                };
                if let Some(i) = row {
                    self.context_menu(i, pt);
                }
            }
            WM_LBUTTONDOWN => {
                let (x, y) = xy();
                self.end_drag(false);
                self.pressed = layout::hit(&self.rows, x, y);
                if let Some(RowKind::PinnedProgram(p)) = self.pressed.map(|i| self.rows[i].kind)
                    && self.pin_tops().len() > 1
                {
                    self.drag = Some(Drag { from: p, to: p, press_y: y, top: None });
                    // SAFETY: our own window; `end_drag` releases it.
                    unsafe { SetCapture(self.hwnd) };
                }
            }
            WM_LBUTTONUP => {
                let (x, y) = xy();
                self.drag_to(y);
                if self.end_drag(true) {
                    self.paint();
                    return Some(LRESULT(0));
                }
                let pressed = self.pressed.take();
                if let Some(i) = layout::hit(&self.rows, x, y).filter(|&i| pressed == Some(i)) {
                    self.activate(i);
                }
            }
            WM_CAPTURECHANGED => {
                if self.end_drag(false) {
                    self.paint();
                }
            }
            WM_CHAR if self.visible => {
                self.on_char(wp.0 as u16);
                return Some(LRESULT(0));
            }
            // The tray menu leaves the keyboard with the hidden window.
            WM_KEYDOWN if self.visible => {
                let nav = match VIRTUAL_KEY(wp.0 as u16) {
                    VK_ESCAPE => {
                        let repeat = lp.0 & (1 << 30) != 0;
                        self.esc_spent &= repeat;
                        if self.end_drag(false) {
                            self.esc_spent = true;
                            self.paint();
                        } else if self.esc_spent {
                        } else if self.search.text().is_empty() {
                            self.hide();
                        } else {
                            self.search.clear();
                            self.text_changed();
                        }
                        return Some(LRESULT(0));
                    }
                    VK_RETURN => {
                        if let Some(i) = self.hot {
                            self.activate(i);
                        }
                        return Some(LRESULT(0));
                    }
                    // SAFETY: plain query.
                    VK_INSERT if unsafe { GetKeyState(VK_SHIFT.0 as i32) } < 0 => {
                        self.on_char(CTRL_V);
                        return Some(LRESULT(0));
                    }
                    VK_RIGHT if self.hot.is_some_and(|i| self.cascades(i)) => {
                        self.cascade(self.hot.unwrap_or_default());
                        return Some(LRESULT(0));
                    }
                    // Search results: one list, Up/Down only.
                    VK_UP | VK_DOWN if self.searching() => {
                        let last = self.rows.len() - 1;
                        let cur = self.hot.unwrap_or(1);
                        self.set_hot(Some(if VIRTUAL_KEY(wp.0 as u16) == VK_UP { cur.saturating_sub(1).max(1) } else { (cur + 1).min(last) }));
                        return Some(LRESULT(0));
                    }
                    VK_UP => Nav::Up,
                    VK_DOWN => Nav::Down,
                    VK_LEFT => Nav::Left,
                    VK_RIGHT => Nav::Right,
                    _ => return None,
                };
                // Nothing selected yet: start from the search row (index 0).
                let next = layout::navigate(&self.rows, self.hot.unwrap_or(0), nav);
                self.set_hot(Some(next));
            }
            WM_ACTIVATE if (wp.0 & 0xFFFF) as u32 == WA_INACTIVE => {
                // Taking the foreground in `show` can deactivate us for a moment; app.rs re-posts that message
                // once the panel is free, when it is stale and must not hide the menu just opened.
                // SAFETY: plain query.
                if self.visible && unsafe { GetForegroundWindow() } != self.hwnd {
                    self.hide();
                }
            }
            // `show` has already laid out for the DPI it caused; any other one came under the open menu.
            WM_DPICHANGED => {
                if self.visible && (wp.0 & 0xFFFF) as u32 != self.dpi {
                    self.hide();
                }
            }
            WM_DWMCOLORIZATIONCOLORCHANGED => {
                self.accent = accent();
                if self.visible {
                    self.paint();
                }
            }
            _ => return None,
        }
        Some(LRESULT(0))
    }

    fn moving(&self) -> bool {
        self.drag.is_some_and(|d| d.top.is_some())
    }

    /// Tops of the pinned programs' rows.
    fn pin_tops(&self) -> Vec<f32> {
        self.rows.iter().filter(|r| matches!(r.kind, RowKind::PinnedProgram(_))).map(|r| r.y).collect()
    }

    /// Takes the grabbed program along to the pointer's height; false while the press may still be a click.
    fn drag_to(&mut self, y: f32) -> bool {
        let Some(mut d) = self.drag else { return false };
        // SAFETY: plain query.
        let start = (DRAG_START * self.scale()).max(unsafe { GetSystemMetrics(SM_CYDRAG) } as f32);
        if d.top.is_none() && (y - d.press_y).abs() < start {
            return false;
        }
        let tops = self.pin_tops();
        let top = (tops[d.from] + y - d.press_y).clamp(tops[0], tops[tops.len() - 1]);
        // The place its middle is over.
        let to = tops.iter().rposition(|t| top + (tops[1] - tops[0]) / 2.0 >= *t).unwrap_or(0);
        let p = self.model.pinned.remove(d.to);
        self.model.pinned.insert(to, p);
        (d.to, d.top) = (to, Some(top));
        self.drag = Some(d);
        self.hot = self.rows.iter().position(|r| r.kind == RowKind::PinnedProgram(to));
        true
    }

    /// Lets go of the grabbed program: `keep` saves its new place, else the old order comes back. True if it was moving.
    pub(super) fn end_drag(&mut self, keep: bool) -> bool {
        let Some(d) = self.drag.take() else { return false };
        // SAFETY: plain call; the capture is ours since the press.
        let _ = unsafe { ReleaseCapture() };
        if d.top.is_none() {
            return false;
        }
        self.pressed = None;
        // The next move marks the row under the pointer, and starts its cascade timer.
        self.hot = None;
        if keep && d.to != d.from {
            let _ = post_box(self.hwnd, WM_APP_PLACE, (self.model.pinned[d.to].id.clone(), d.to));
        } else {
            let p = self.model.pinned.remove(d.to);
            self.model.pinned.insert(d.from, p);
        }
        true
    }

    fn on_char(&mut self, u: u16) {
        let changed = if u == CTRL_V { clipboard_text(self.hwnd).is_some_and(|t| self.search.paste(&t)) } else { self.search.on_utf16(u) };
        if changed {
            self.text_changed();
        }
    }

    /// The query changed: new results, new layout, repaint.
    fn text_changed(&mut self) {
        self.caret = self.caret.map(|_| true);
        self.requery();
        if self.visible {
            self.place();
            self.paint();
            self.announce();
        } else {
            self.relayout();
        }
    }

    fn set_hot(&mut self, h: Option<usize>) {
        // While searching, only a result or the Explorer row can be selected: Enter must have something to start.
        if h != self.hot && (!self.searching() || h.is_some_and(|i| i > 0)) {
            self.hot = h;
            if self.visible {
                self.paint();
                self.announce();
            }
        }
    }

    /// Typing works without it; the caret only marks that the user clicked the field.
    pub(super) fn show_caret(&mut self) {
        self.caret = Some(true);
        // SAFETY: a timer on our own window; INFINITE blink time means a steady caret.
        unsafe {
            let ms = GetCaretBlinkTime();
            if ms != 0 && ms != u32::MAX {
                SetTimer(Some(self.hwnd), CARET_TIMER, ms, None);
            }
        }
        self.paint();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Render;
    use crate::search::{Entry, EntryKind, Index};
    use crate::ui::panel::PanelModel;
    use std::collections::HashMap;
    use windows::core::w;

    #[test]
    fn pointer_off_the_results_keeps_the_selection() {
        // SAFETY: a plain system-class window; `Panel::new` shows it once, cloaked.
        let h = unsafe { CreateWindowExW(WS_EX_TOOLWINDOW, w!("STATIC"), None, WS_POPUP, 0, 0, 0, 0, None, None, None, None) }.unwrap();
        let mut p = Panel::new(h, Render::Software).unwrap();
        p.on_char(u16::from(b'a'));
        assert_eq!(p.hot, Some(1));
        let r = p.rows[0];
        p.wndproc(WM_MOUSEMOVE, WPARAM(0), LPARAM(((r.y as isize + 5) << 16) | (r.x as isize + 5)));
        assert_eq!(p.hot, Some(1));
        p.wndproc(WM_MOUSELEAVE, WPARAM(0), LPARAM(0));
        assert_eq!(p.hot, Some(1));
    }

    #[test]
    fn a_click_needs_press_and_release_on_one_row() {
        // SAFETY: as above.
        let h = unsafe { CreateWindowExW(WS_EX_TOOLWINDOW, w!("STATIC"), None, WS_POPUP, 0, 0, 0, 0, None, None, None, None) }.unwrap();
        let mut p = Panel::new(h, Render::Software).unwrap();
        let mut at = |msg, row: usize| {
            let r = p.rows[row];
            p.wndproc(msg, WPARAM(0), LPARAM(((r.y as isize + 5) << 16) | (r.x as isize + 5)));
            p.caret.is_some() // the search field, row 0, was activated
        };
        assert!(!at(WM_LBUTTONUP, 0));
        at(WM_LBUTTONDOWN, 1);
        assert!(!at(WM_LBUTTONUP, 0));
        at(WM_LBUTTONDOWN, 0);
        assert!(at(WM_LBUTTONUP, 0));
    }

    #[test]
    fn a_dragged_pin_takes_the_place_it_is_released_on() {
        // SAFETY: as above.
        let h = unsafe { CreateWindowExW(WS_EX_TOOLWINDOW, w!("STATIC"), None, WS_POPUP, 0, 0, 0, 0, None, None, None, None) }.unwrap();
        let mut p = Panel::new(h, Render::Software).unwrap();
        let pin = |id: &str| crate::config::PinnedProgram { id: id.into(), name: id.into(), target: id.into() };
        let model = |ids: &[&str]| PanelModel {
            pinned: ids.iter().map(|i| pin(i)).collect(),
            frequent: Vec::new(),
            folders: Vec::new(),
            folder_info: Vec::new(),
            index: Index::new(Vec::new()),
            launches: HashMap::new(),
            descs: HashMap::new(),
            browser: None,
            editor: None,
        };
        p.set_model(model(&["a", "b", "c"]));
        let (x, y, rh, s) = (p.rows[1].x as isize + 5, p.rows[1].y as isize + 5, p.rows[1].h as isize, p.scale());
        // Row 0 is the first pin; `dy` in px at 96 DPI.
        let at = |p: &mut Panel, msg, held: usize, row: isize, dy: f32| {
            p.wndproc(msg, WPARAM(held), LPARAM((((y + row * rh + (dy * s) as isize) & 0xFFFF) << 16) | x));
        };
        let ids = |p: &Panel| p.model.pinned.iter().map(|q| q.id.as_str()).collect::<String>();
        let placed = || {
            let mut m = MSG::default();
            // SAFETY: a message of our own window; its lParam is the box from `end_drag`, taken once.
            unsafe { PeekMessageW(&mut m, Some(h), WM_APP_PLACE, WM_APP_PLACE, PM_REMOVE).as_bool().then(|| *Box::from_raw(m.lParam.0 as *mut (String, usize))) }
        };

        at(&mut p, WM_LBUTTONDOWN, 1, 0, 0.0);
        at(&mut p, WM_MOUSEMOVE, 1, 0, 7.0);
        assert!(!p.moving(), "a trembling click is no drag");
        at(&mut p, WM_MOUSEMOVE, 1, 1, 0.0);
        assert_eq!(ids(&p), "bac");
        at(&mut p, WM_LBUTTONUP, 0, 40, 0.0); // far below the list
        assert_eq!((ids(&p).as_str(), placed(), p.hot), ("bca", Some(("a".into(), 2)), None));

        // Esc brings the old order back, and holding it does not close the menu.
        p.visible = true;
        at(&mut p, WM_LBUTTONDOWN, 1, 2, 0.0);
        at(&mut p, WM_MOUSEMOVE, 1, -40, 0.0);
        assert_eq!(ids(&p), "abc");
        p.wndproc(WM_KEYDOWN, WPARAM(VK_ESCAPE.0 as usize), LPARAM(0));
        assert_eq!(p.hot, None, "another program stands there now");
        p.wndproc(WM_KEYDOWN, WPARAM(VK_ESCAPE.0 as usize), LPARAM(1 << 30));
        at(&mut p, WM_MOUSEMOVE, 1, 1, 0.0);
        at(&mut p, WM_LBUTTONUP, 0, 2, 0.0);
        assert_eq!((ids(&p).as_str(), placed(), p.visible), ("bca", None, true));
        p.wndproc(WM_KEYDOWN, WPARAM(VK_ESCAPE.0 as usize), LPARAM(0));
        assert!(!p.visible);

        // The release was lost: the next move without the button ends the drag.
        at(&mut p, WM_LBUTTONDOWN, 1, 0, 0.0);
        at(&mut p, WM_MOUSEMOVE, 1, 2, 0.0);
        at(&mut p, WM_MOUSEMOVE, 0, 1, 0.0);
        assert_eq!((ids(&p).as_str(), p.moving()), ("bca", false));

        // A new model under the drag: fewer pins, no old index left.
        at(&mut p, WM_LBUTTONDOWN, 1, 0, 0.0);
        at(&mut p, WM_MOUSEMOVE, 1, 2, 0.0);
        p.set_model(model(&["c"]));
        at(&mut p, WM_MOUSEMOVE, 1, 0, 0.0);
        at(&mut p, WM_LBUTTONUP, 0, 0, 0.0);
        assert_eq!((ids(&p).as_str(), placed()), ("c", None));
    }

    #[test]
    fn a_hidden_panel_takes_no_keys() {
        // SAFETY: as above.
        let h = unsafe { CreateWindowExW(WS_EX_TOOLWINDOW, w!("STATIC"), None, WS_POPUP, 0, 0, 0, 0, None, None, None, None) }.unwrap();
        let mut p = Panel::new(h, Render::Software).unwrap();
        p.wndproc(WM_KEYDOWN, WPARAM(VK_DOWN.0 as usize), LPARAM(0));
        assert_eq!(p.hot, None);
        p.visible = true;
        p.wndproc(WM_KEYDOWN, WPARAM(VK_DOWN.0 as usize), LPARAM(0));
        assert!(p.hot.is_some());
    }

    #[test]
    fn another_dpi_closes_the_open_menu() {
        // SAFETY: as above.
        let h = unsafe { CreateWindowExW(WS_EX_TOOLWINDOW, w!("STATIC"), None, WS_POPUP, 0, 0, 0, 0, None, None, None, None) }.unwrap();
        let mut p = Panel::new(h, Render::Software).unwrap();
        p.visible = true;
        p.wndproc(WM_DPICHANGED, WPARAM(p.dpi as usize), LPARAM(0));
        assert!(p.visible);
        p.wndproc(WM_DPICHANGED, WPARAM(p.dpi as usize + 24), LPARAM(0));
        assert!(!p.visible);
    }

    #[test]
    fn a_new_model_keeps_the_selected_result() {
        // SAFETY: as above.
        let h = unsafe { CreateWindowExW(WS_EX_TOOLWINDOW, w!("STATIC"), None, WS_POPUP, 0, 0, 0, 0, None, None, None, None) }.unwrap();
        let mut p = Panel::new(h, Render::Software).unwrap();
        let model = |names: &[&str]| PanelModel {
            pinned: Vec::new(),
            frequent: Vec::new(),
            folders: Vec::new(),
            folder_info: Vec::new(),
            index: Index::new(names.iter().map(|n| Entry { name: n.to_string(), keywords: Vec::new(), kind: EntryKind::App, id: n.to_string(), freq: 0.0 }).collect()),
            launches: HashMap::new(),
            descs: HashMap::new(),
            browser: None,
            editor: None,
        };
        // Visible only for the key: without a place on the screen a visible panel does not lay out.
        let press = |p: &mut Panel, k: VIRTUAL_KEY| {
            p.visible = true;
            p.wndproc(WM_KEYDOWN, WPARAM(k.0 as usize), LPARAM(0));
            p.visible = false;
        };
        p.set_model(model(&["ab", "ad"]));
        p.on_char(u16::from(b'a'));
        press(&mut p, VK_DOWN);
        assert_eq!(p.results[1].id, "ad");
        p.set_model(model(&["aa", "ab", "ac", "ad"]));
        assert_eq!((p.hot, &*p.results[3].id), (Some(4), "ad"));
        press(&mut p, VK_DOWN);
        p.set_model(model(&["ab", "ad"]));
        assert_eq!(p.hot, Some(3)); // the Explorer row
        press(&mut p, VK_UP);
        p.set_model(model(&["ab", "ac"]));
        assert_eq!(p.hot, Some(1)); // "ad" is gone
    }
}
