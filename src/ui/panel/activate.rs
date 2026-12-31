//! What a row does: launching, cascades, context menus and the power menu.

use std::time::Instant;

use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct2D::Common::{D2D_RECT_F, D2D1_COLOR_F};
use windows::Win32::Graphics::Gdi::ClientToScreen;
use windows::Win32::UI::Input::KeyboardAndMouse::GetDoubleClickTime;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::Result;

use super::{Hit, Panel, RECYCLE_BIN, SNIPPING_ID, TERMINAL_ID, powershell, report};
use crate::catalog::defaults::Handler;
use crate::catalog::{self, Launch};
use crate::input::hooks;
use crate::messages::{WM_APP_LAUNCHED, WM_APP_PIN};
use crate::search::EntryKind;
use crate::system::actions::{self, Power};
use crate::system::running;
use crate::ui::layout::{self, Place, RowKind};
use crate::ui::light;
use crate::ui::menulook::{self, Item, PowerRow, Told};
use crate::ui::menus::{self, CascadeRoot, ContextAction, ContextTarget, Picked};
use crate::ui::strings as s;
use crate::ui::water;
use crate::win::{com_thread, confirm, message, post_box};

fn tell(what: &str, r: Result<()>) {
    if let Err(e) = &r {
        let text = s::failed(e);
        // On its own thread: the box must not hold the panel.
        std::thread::spawn(move || message(&text));
    }
    report(what, r);
}

impl Panel {
    pub(super) fn activate(&mut self, i: usize) {
        match self.rows[i].kind {
            RowKind::Search => self.show_caret(),
            RowKind::Result(k) => {
                let Hit { kind, id, .. } = &self.results[k];
                let id = id.clone();
                match kind {
                    EntryKind::Setting => self.explorer("open setting", None, move || actions::open_uri(&id)),
                    EntryKind::App => {
                        if let Some(l) = self.model.launches.get(&id).cloned() {
                            self.launch(l, Some(id));
                        }
                    }
                }
            }
            RowKind::Explorer => {
                let q = self.search.text().trim().to_string();
                self.explorer("explorer search", None, move || actions::explorer_search(&q));
            }
            RowKind::AllPrograms | RowKind::Recent => self.cascade(i),
            RowKind::PinnedProgram(p) => {
                let p = &self.model.pinned[p];
                let (l, id) = (menus::launch_of(&p.target), p.id.clone());
                self.launch(l, Some(id));
            }
            RowKind::Frequent(f) => {
                let a = &self.model.frequent[f];
                let (l, id) = (a.launch.clone(), a.id.clone());
                self.launch(l, Some(id));
            }
            // A missing folder offers Unpin.
            RowKind::PinnedFolder(f) if !self.model.folder_info[f].1 => self.context_menu(i, self.row_point(i)),
            RowKind::PinnedFolder(f) => {
                let path = self.model.folders[f].path.clone();
                self.explorer("open folder", None, move || actions::open_path(&path));
            }
            RowKind::Place(Place::Explorer) => self.explorer("Explorer", None, || actions::open_uri("shell:MyComputerFolder")),
            RowKind::Place(Place::Settings) => self.explorer("Settings", None, || actions::open_uri("ms-settings:")),
            RowKind::Place(Place::Run) => self.explorer("Run", None, actions::run_dialog),
            RowKind::Place(p @ (Place::Browser | Place::Editor | Place::Terminal | Place::Screenshot)) => {
                // Not recorded in Frequent: the row is always there anyway.
                if let Some(l) = self.place_launch(p) {
                    self.launch(l, None);
                }
            }
            RowKind::Place(Place::RecycleBin) => self.explorer("Recycle Bin", None, || actions::open_uri(RECYCLE_BIN)),
            RowKind::Lock => self.power(Power::Lock),
            RowKind::Sleep => self.power(Power::Sleep),
            RowKind::Power => self.power_menu(i),
        }
    }

    /// Windows Terminal, or PowerShell where it is not installed.
    pub(super) fn terminal(&self) -> (Launch, &'static str) {
        match self.model.launches.get(TERMINAL_ID) {
            Some(l) => (l.clone(), s::TERMINAL.get()),
            None => (Launch::Link(powershell()), s::POWERSHELL),
        }
    }

    fn power(&mut self, p: Power) {
        // First: the call that puts the PC to sleep returns only after it has woken up.
        self.leave();
        match actions::power(p, false) {
            Err(e) if e.code() == ERROR_SHUTDOWN_USERS_LOGGED_ON.to_hresult() => {
                // On its own thread: the question must not hold the panel.
                std::thread::spawn(move || {
                    if confirm(s::OTHERS_SIGNED_IN.get())
                        && let Err(e) = actions::power(p, true)
                    {
                        message(&s::failed(&e));
                    }
                });
            }
            r => tell("power", r),
        }
    }

    /// What the browser, editor, terminal and screenshot rows start.
    pub(super) fn place_launch(&self, p: Place) -> Option<Launch> {
        match p {
            Place::Terminal => Some(self.terminal().0),
            Place::Screenshot => self.model.launches.get(SNIPPING_ID).cloned(),
            _ => self.handler(p).map(|h| h.launch.clone()),
        }
    }

    pub(super) fn handler(&self, p: Place) -> Option<&Handler> {
        match p {
            Place::Browser => self.model.browser.as_ref(),
            Place::Editor => self.model.editor.as_ref(),
            _ => None,
        }
    }

    /// Closes the menu after a choice: a double-click's second click must not reach the window beneath.
    fn leave(&mut self) {
        hooks::expect_second_click();
        self.hide();
    }

    /// Closes the menu and makes a call into Explorer on its own thread: over a broken shortcut Explorer shows a box,
    /// and the call returns only when that is closed. After a success the app counts `id` for Frequent.
    fn explorer(&mut self, what: &'static str, id: Option<String>, call: impl FnOnce() -> Result<()> + Send + 'static) {
        actions::hand_on_foreground();
        self.leave();
        let ui = self.hwnd.0 as isize;
        com_thread(move || {
            let r = call();
            match (&r, id) {
                (Ok(()), Some(id)) => drop(post_box(HWND(ui as _), WM_APP_LAUNCHED, id)),
                (Err(e), _) => message(&s::failed(e)),
                _ => {}
            }
            report(what, r);
        });
    }

    /// Shows the program's open window, or starts the program if it has none.
    fn launch(&mut self, l: Launch, id: Option<String>) {
        // Here, while the menu is in front: only then may it bring another window forward.
        if running::show_window(&l) {
            if let Some(id) = id {
                let _ = post_box(self.hwnd, WM_APP_LAUNCHED, id);
            }
            return self.leave();
        }
        self.explorer("launch", id, move || actions::start(&l));
    }

    /// Rows that open a cascade: All programs, the recent files and pinned folders that exist.
    pub(super) fn cascades(&self, i: usize) -> bool {
        match self.rows[i].kind {
            RowKind::AllPrograms | RowKind::Recent => true,
            RowKind::PinnedFolder(f) => self.model.folder_info[f].1,
            _ => false,
        }
    }

    /// Screen point at a row's bottom-left text edge, for keyboard-opened menus.
    pub(super) fn row_point(&self, i: usize) -> POINT {
        let r = &self.rows[i];
        let mut pt = POINT { x: (r.x + 16.0 * self.scale()) as i32, y: (r.y + r.h) as i32 };
        // SAFETY: valid point, our own window.
        let _ = unsafe { ClientToScreen(self.hwnd, &mut pt) };
        pt
    }

    fn after_popup(&mut self) {
        // A click elsewhere dismissed the popup and moved the foreground; the panel goes too.
        // SAFETY: plain query.
        if unsafe { GetForegroundWindow() } != self.hwnd {
            self.hide();
        }
    }

    pub(super) fn cascade(&mut self, i: usize) {
        let r = self.rows[i];
        let root = match r.kind {
            RowKind::AllPrograms => CascadeRoot::AllPrograms,
            RowKind::Recent => CascadeRoot::Recent,
            RowKind::PinnedFolder(f) => CascadeRoot::Folder(self.model.folders[f].path.clone()),
            _ => return,
        };
        let mut o = POINT::default();
        // SAFETY: valid point, our own window.
        let _ = unsafe { ClientToScreen(self.hwnd, &mut o) };
        let (left, right) = layout::opened(&r, self.scale(), light::pen(self.scale()));
        let (y, h) = (r.y as i32 + o.y, r.h as i32);
        let row = if menulook::wet() {
            water::root(self.plate_of(i));
            self.on_screen(r.x, r.y, r.w, r.h)
        } else {
            RECT { left: left as i32 + o.x, top: y, right: right as i32 + o.x, bottom: y + h }
        };
        // The row opens and closes with its list, not before: a slow folder is read first.
        let picked = menus::open_cascade(self.hwnd, row, root, &mut |told| match told {
            Told::Joined(left) => {
                self.open = Some((i, left));
                // The light stays at the pointer that rests on the row.
                self.ahead = self.light_x.take().map(|x| (Some(i), x));
                self.paint();
                false
            }
            Told::Pointer(pt) => {
                let (x, y) = ((pt.x - o.x) as f32, (pt.y - o.y) as f32);
                // SAFETY: plain query.
                let at = (unsafe { WindowFromPoint(pt) } == self.hwnd).then(|| (layout::hit(&self.rows, x, y), x));
                if std::mem::replace(&mut self.ahead, at) != at {
                    self.paint();
                }
                at.is_some_and(|a| a.0 != Some(i))
            }
        });
        self.open = None;
        self.after_popup();
        match picked {
            Some(Picked::Launch(a)) => self.launch(a.launch, Some(a.id)),
            Some(Picked::Open(p)) => self.explorer("open", None, move || actions::open_path(&p)),
            Some(Picked::Context(t, a)) => self.context_action(t, a),
            None if self.visible => self.paint(),
            None => {}
        }
    }

    pub(super) fn context_menu(&mut self, i: usize, at: POINT) {
        let (np, nf) = (self.model.pinned.len(), self.model.folders.len());
        let t = match self.rows[i].kind {
            RowKind::PinnedProgram(p) => {
                let pin = &self.model.pinned[p];
                let app = catalog::App { id: pin.id.clone(), name: pin.name.clone(), desc: None, launch: menus::launch_of(&pin.target), exe: None };
                ContextTarget::Program { app, pinned: true, up: p > 0, down: p + 1 < np }
            }
            RowKind::Frequent(f) => {
                let app = self.model.frequent[f].clone();
                let pinned = self.model.pinned.iter().any(|p| p.id == app.id);
                ContextTarget::Program { app, pinned, up: false, down: false }
            }
            RowKind::PinnedFolder(f) => {
                let path = self.model.folders[f].path.clone();
                ContextTarget::Folder { path, pinned: true, exists: self.model.folder_info[f].1, up: f > 0, down: f + 1 < nf }
            }
            RowKind::Result(k) if self.results[k].kind == EntryKind::App => {
                let Hit { name, id, .. } = &self.results[k];
                let Some(launch) = self.model.launches.get(id).cloned() else { return };
                let pinned = self.model.pinned.iter().any(|p| &p.id == id);
                ContextTarget::Program { app: catalog::App { id: id.clone(), name: name.clone(), desc: None, launch, exe: None }, pinned, up: false, down: false }
            }
            RowKind::Place(Place::RecycleBin) => return self.bin_menu(at),
            RowKind::Place(p @ (Place::Browser | Place::Editor | Place::Terminal | Place::Screenshot)) => {
                if self.popup(&[(s::NEW_WINDOW.get(), "\u{E78B}", true)], TPM_LEFTALIGN, at).is_some()
                    && let Some(l) = self.place_launch(p)
                {
                    self.explorer("new window", None, move || actions::start(&l));
                }
                return;
            }
            _ => return,
        };
        let a = menus::item_context_menu(self.hwnd, at, &t);
        self.after_popup();
        if let Some(a) = a {
            self.context_action(t, a);
        }
    }

    fn context_action(&mut self, t: ContextTarget, a: ContextAction) {
        match (a, t) {
            (ContextAction::NewWindow, ContextTarget::Program { app, .. }) => self.explorer("new window", Some(app.id), move || actions::start(&app.launch)),
            (ContextAction::OpenLocation, ContextTarget::Program { app, .. }) => self.explorer("open location", None, move || actions::open_location(&app.launch)),
            (ContextAction::RunAsAdmin, ContextTarget::Program { app, .. }) => match actions::run_as_admin(&app.launch) {
                // UAC cancelled: nothing happened.
                Err(e) if e.code() == ERROR_CANCELLED.to_hresult() => {}
                r => {
                    self.leave();
                    tell("run as admin", r);
                }
            },
            (ContextAction::Open, ContextTarget::Folder { path, .. }) => {
                self.explorer("open", None, move || actions::open_path(&path));
            }
            // Pins live in the app's config: it applies, saves and re-lays out the panel.
            (a, t) => {
                let _ = post_box(self.hwnd, WM_APP_PIN, (t, a));
            }
        }
    }

    fn power_menu(&mut self, row: usize) {
        // Red, green and amber as the buttons of Windows XP had them, on glass that lets 45% through; `k` is the most with
        // which white text keeps 4.5:1 over a white window.
        let glass = |r: f32, g: f32, b: f32, k: f32| D2D1_COLOR_F { r: r / 255.0 * k / 0.55, g: g / 255.0 * k / 0.55, b: b / 255.0 * k / 0.55, a: 0.55 };
        let powers = [
            (Power::Shutdown, s::SHUT_DOWN.get(), "\u{E7E8}", glass(196.0, 43.0, 28.0, 0.60)),
            (Power::Restart, s::RESTART.get(), "\u{E72C}", glass(43.0, 125.0, 49.0, 0.49)),
            (Power::SignOut, s::SIGN_OUT.get(), "\u{F3B1}", glass(179.0, 98.0, 0.0, 0.46)),
        ];
        let r = self.rows[row];
        let mut o = POINT::default();
        // SAFETY: valid point, our own window.
        let _ = unsafe { ClientToScreen(self.hwnd, &mut o) };
        let (x, y) = (r.x + o.x as f32, r.y + o.y as f32);
        let button = D2D_RECT_F { left: x, top: y, right: x + r.w, bottom: y + r.h };
        let pt = POINT { x: button.right.round() as i32, y: button.bottom.round() as i32 };
        let opened = Instant::now();
        let chosen = loop {
            let item = |label: &str, power| Item { label: label.into(), power: Some(power), ..Default::default() };
            if menulook::wet() {
                water::root(self.plate_of(row));
                let _dressed = menulook::dress(pt);
                menulook::above(self.on_screen(r.x, r.y, r.w, r.h));
                self.open = Some((row, false));
                self.paint();
                let n = menus::popup(self.hwnd, powers.iter().map(|&(_, label, glyph, hue)| item(label, PowerRow::Action(glyph, hue))).collect(), TPM_RIGHTALIGN | TPM_BOTTOMALIGN, pt);
                self.open = None;
                self.paint();
                break n;
            }
            let items = powers.iter().map(|&(_, label, glyph, hue)| item(label, PowerRow::Action(glyph, hue))).chain([item(s::CLOSE_LIST.get(), PowerRow::Button)]).collect::<Vec<_>>();
            let _dressed = menulook::dress(pt);
            menulook::on_button(button, &items);
            let n = menus::popup(self.hwnd, items, TPM_RIGHTALIGN | TPM_BOTTOMALIGN, pt);
            // The second click of a double-click lands on the button's row and must not close the list.
            // SAFETY: plain query.
            if n != Some(powers.len()) || opened.elapsed().as_millis() >= unsafe { GetDoubleClickTime() } as u128 {
                break n;
            }
        };
        self.after_popup();
        if let Some(&(p, ..)) = chosen.and_then(|n| powers.get(n)) {
            self.power(p);
        }
    }

    fn bin_menu(&mut self, at: POINT) {
        match self.popup(&[(s::OPEN.get(), "\u{E8E5}", true), (s::EMPTY_BIN.get(), "\u{E74D}", !actions::bin_is_empty())], TPM_LEFTALIGN, at) {
            Some(0) => self.explorer("Recycle Bin", None, || actions::open_uri(RECYCLE_BIN)),
            // Not hidden here: the confirmation takes the foreground from the panel, which closes it.
            Some(_) => actions::empty_bin(),
            None => {}
        }
    }

    /// A flat popup menu of (label, line icon, enabled) items at `pt` (screen px); the index of the chosen one.
    fn popup(&mut self, items: &[(&str, &'static str, bool)], align: TRACK_POPUP_MENU_FLAGS, pt: POINT) -> Option<usize> {
        let shown = items.iter().map(|&(label, glyph, on)| Item { label: label.into(), glyph: Some(glyph), grayed: !on, ..Default::default() }).collect();
        let n = menus::popup(self.hwnd, shown, align, pt);
        self.after_popup();
        n
    }
}
