//! What a row does: launching, cascades, context menus and the power menu.

use std::sync::atomic::Ordering::Relaxed;

use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::ClientToScreen;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{PCWSTR, Result};

use super::{Hit, Panel, RECYCLE_BIN, SNIPPING_ID, TERMINAL_ID, report};
use crate::catalog::defaults::Handler;
use crate::catalog::{self, Launch};
use crate::config::{Language, Render};
use crate::input::hooks;
use crate::messages::{WM_APP_LANGUAGE, WM_APP_LAUNCHED, WM_APP_PIN, WM_APP_RENDER};
use crate::search::EntryKind;
use crate::system::actions::{self, Power};
use crate::system::stage2;
use crate::ui::layout::{Place, RowKind};
use crate::ui::menus::{self, CascadeRoot, ContextAction, ContextTarget, Picked};
use crate::ui::strings as s;
use crate::win::{message, post_box, wide};

impl Panel {
    pub(super) fn activate(&mut self, i: usize) {
        match self.rows[i].kind {
            RowKind::Search => self.show_caret(),
            RowKind::Result(k) => {
                let Hit { kind, id, .. } = &self.results[k];
                match kind {
                    EntryKind::Setting => {
                        let r = actions::open_uri(id);
                        self.done("open setting", r);
                    }
                    EntryKind::App => {
                        let id = id.clone();
                        if let Some(l) = self.model.launches.get(&id).cloned() {
                            self.launch(&l, id);
                        }
                    }
                }
            }
            RowKind::Explorer => {
                let r = actions::explorer_search(self.search.text().trim());
                self.done("explorer search", r);
            }
            RowKind::AllPrograms => self.cascade(i),
            RowKind::PinnedProgram(p) => {
                let p = &self.model.pinned[p];
                let (l, id) = (menus::launch_of(&p.target), p.id.clone());
                self.launch(&l, id);
            }
            RowKind::Frequent(f) => {
                let a = &self.model.frequent[f];
                let (l, id) = (a.launch.clone(), a.id.clone());
                self.launch(&l, id);
            }
            // A missing folder offers Unpin.
            RowKind::PinnedFolder(f) if !self.model.folder_info[f].1 => self.context_menu(i, self.row_point(i)),
            RowKind::PinnedFolder(f) => {
                let path = self.model.folders[f].path.clone();
                self.done("open folder", actions::open_path(&path));
            }
            RowKind::Place(Place::Explorer) => self.done("Explorer", actions::open_uri("shell:MyComputerFolder")),
            RowKind::Place(Place::Settings) => self.done("Settings", actions::open_uri("ms-settings:")),
            RowKind::Place(Place::Run) => self.done("Run", actions::run_dialog()),
            RowKind::Place(p @ (Place::Browser | Place::Editor | Place::Terminal | Place::Screenshot)) => {
                // Not recorded in Frequent: the row is always there anyway.
                if let Some(l) = self.place_launch(p) {
                    self.done("launch", actions::launch(&l));
                }
            }
            RowKind::Place(Place::RecycleBin) => self.done("Recycle Bin", actions::open_uri(RECYCLE_BIN)),
            RowKind::Lock => self.power(Power::Lock),
            RowKind::Sleep => self.power(Power::Sleep),
            RowKind::Power => self.power_menu(i),
        }
    }

    /// Windows Terminal, or PowerShell where it is not installed.
    pub(super) fn terminal(&self) -> (Launch, &'static str) {
        match self.model.launches.get(TERMINAL_ID) {
            Some(l) => (l.clone(), s::TERMINAL.get()),
            None => (Launch::Link((std::env::var("WINDIR").unwrap_or_default() + r"\System32\WindowsPowerShell\v1.0\powershell.exe").into()), s::POWERSHELL),
        }
    }

    fn power(&mut self, p: Power) {
        self.done("power", actions::power(p));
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

    fn done(&mut self, what: &str, r: Result<()>) {
        self.hide();
        if let Err(e) = &r {
            let text = s::failed(e);
            // On its own thread: the box must not hold the panel.
            std::thread::spawn(move || message(&text));
        }
        report(what, r);
    }

    /// On success the app records the launch when it handles WM_APP_LAUNCHED.
    fn launch(&mut self, l: &Launch, id: String) {
        self.launched(actions::launch(l), id);
    }

    /// Counts a successful launch for Frequent and closes the menu.
    fn launched(&mut self, r: Result<()>, id: String) {
        if r.is_ok() {
            let _ = post_box(self.hwnd, WM_APP_LAUNCHED, id);
        }
        self.done("launch", r);
    }

    /// Rows that open a cascade: All programs and pinned folders that exist.
    pub(super) fn cascades(&self, i: usize) -> bool {
        match self.rows[i].kind {
            RowKind::AllPrograms => true,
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
            RowKind::PinnedFolder(f) => CascadeRoot::Folder(self.model.folders[f].path.clone()),
            _ => return,
        };
        let mut pt = POINT { x: (r.x + r.w) as i32, y: r.y as i32 };
        // SAFETY: valid point, our own window.
        let _ = unsafe { ClientToScreen(self.hwnd, &mut pt) };
        let (mut a, mut b) = (POINT { x: r.x as i32, y: r.y as i32 }, POINT { x: (r.x + r.w) as i32, y: (r.y + r.h) as i32 });
        // SAFETY: valid points, our own window.
        let _ = unsafe { (ClientToScreen(self.hwnd, &mut a), ClientToScreen(self.hwnd, &mut b)) };
        let picked = menus::open_cascade(self.hwnd, pt, RECT { left: a.x, top: a.y, right: b.x, bottom: b.y }, root);
        self.after_popup();
        match picked {
            Some(Picked::Launch(a)) => self.launch(&a.launch, a.id),
            Some(Picked::Open(p)) => self.done("open", actions::open_path(&p)),
            Some(Picked::Context(t, a)) => self.context_action(t, a),
            None => {}
        }
    }

    pub(super) fn context_menu(&mut self, i: usize, at: POINT) {
        let (np, nf) = (self.model.pinned.len(), self.model.folders.len());
        let t = match self.rows[i].kind {
            RowKind::PinnedProgram(p) => {
                let pin = &self.model.pinned[p];
                let app = catalog::App { id: pin.id.clone(), name: pin.name.clone(), desc: None, launch: menus::launch_of(&pin.target) };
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
                ContextTarget::Program { app: catalog::App { id: id.clone(), name: name.clone(), desc: None, launch }, pinned, up: false, down: false }
            }
            RowKind::Place(Place::RecycleBin) => return self.bin_menu(at),
            RowKind::Place(p @ (Place::Browser | Place::Editor | Place::Terminal | Place::Screenshot)) => {
                if self.popup(&[(s::NEW_WINDOW.get(), true)], TPM_LEFTALIGN, at).is_some()
                    && let Some(l) = self.place_launch(p)
                {
                    self.done("new window", actions::start(&l));
                }
                return;
            }
            RowKind::Lock | RowKind::Sleep | RowKind::Power => return self.footer_menu(at),
            _ => return,
        };
        let a = menus::item_context_menu(self.hwnd, at, &t);
        self.after_popup();
        if let Some(a) = a {
            self.context_action(t, a);
        }
    }

    fn context_action(&mut self, t: ContextTarget, a: ContextAction) {
        match (a, &t) {
            (ContextAction::NewWindow, ContextTarget::Program { app, .. }) => self.launched(actions::start(&app.launch), app.id.clone()),
            (ContextAction::OpenLocation, ContextTarget::Program { app, .. }) => self.done("open location", actions::open_location(&app.launch)),
            (ContextAction::RunAsAdmin, ContextTarget::Program { app, .. }) => match actions::run_as_admin(&app.launch) {
                // UAC cancelled: nothing happened.
                Err(e) if e.code() == ERROR_CANCELLED.to_hresult() => {}
                r => self.done("run as admin", r),
            },
            (ContextAction::Open, ContextTarget::Folder { path, .. }) => {
                let r = actions::open_path(path);
                self.done("open", r);
            }
            // Pins live in the app's config: it applies, saves and re-lays out the panel.
            _ => {
                let _ = post_box(self.hwnd, WM_APP_PIN, (t, a));
            }
        }
    }

    fn power_menu(&mut self, row: usize) {
        let powers = [(Power::Shutdown, s::SHUT_DOWN.get()), (Power::Restart, s::RESTART.get()), (Power::SignOut, s::SIGN_OUT.get())];
        let mut items = powers.map(|(_, label)| (label, true)).to_vec();
        if stage2::BLOCKED.load(Relaxed) {
            items.push((s::RESTORE_START.get(), true));
        }
        let r = self.rows[row];
        let mut pt = POINT { x: (r.x + r.w) as i32, y: r.y as i32 };
        // SAFETY: valid point, our own window.
        let _ = unsafe { ClientToScreen(self.hwnd, &mut pt) };
        let Some(n) = self.popup(&items, TPM_RIGHTALIGN | TPM_BOTTOMALIGN, pt) else { return };
        match powers.get(n) {
            Some((p, _)) => self.power(*p),
            // Its own process: it waits for UAC and shows the result itself.
            None => {
                let r = std::env::current_exe().and_then(|exe| std::process::Command::new(exe).arg("--restore-system-start").spawn());
                self.done("restore Start", r.map(drop).map_err(Into::into));
            }
        }
    }

    fn bin_menu(&mut self, at: POINT) {
        match self.popup(&[(s::OPEN.get(), true), (s::EMPTY_BIN.get(), !actions::bin_is_empty())], TPM_LEFTALIGN, at) {
            Some(0) => self.done("Recycle Bin", actions::open_uri(RECYCLE_BIN)),
            // Not hidden here: the confirmation takes the foreground from the panel, which closes it.
            Some(_) => actions::empty_bin(),
            None => {}
        }
    }

    /// A flat popup menu of (label, enabled) items at `pt` (screen px); the index of the chosen one.
    fn popup(&mut self, items: &[(&str, bool)], align: TRACK_POPUP_MENU_FLAGS, pt: POINT) -> Option<usize> {
        // SAFETY: a menu we own, destroyed before return; strings outlive AppendMenuW (it copies them).
        let cmd = unsafe {
            let menu = CreatePopupMenu().ok()?;
            for (n, (label, on)) in items.iter().enumerate() {
                let w = wide(label);
                let _ = AppendMenuW(menu, if *on { MF_STRING } else { MF_STRING | MF_GRAYED }, n + 1, PCWSTR(w.as_ptr()));
            }
            hooks::set_popup_open(true);
            let cmd = TrackPopupMenuEx(menu, (TPM_RETURNCMD | TPM_RIGHTBUTTON | align).0, pt.x, pt.y, self.hwnd, None).0;
            hooks::set_popup_open(false);
            let _ = DestroyMenu(menu);
            cmd
        };
        self.after_popup();
        (cmd as usize).checked_sub(1).filter(|&n| n < items.len())
    }

    /// Footer popup: the renderer and the language, a submenu each. The app applies and saves the choice once this handler
    /// has released the panel.
    fn footer_menu(&mut self, at: POINT) {
        let (gpu, ru) = (self.render == Render::Hardware, s::russian());
        let render = |r, label: s::Text, on| (WM_APP_RENDER, r as usize, label.get(), on);
        let language = |l, label, on| (WM_APP_LANGUAGE, l as usize, label, on);
        let groups = [
            (s::RENDERING.get(), [render(Render::Hardware, s::RENDER_GPU, gpu), render(Render::Software, s::RENDER_CPU, !gpu)]),
            (s::LANGUAGE, [language(Language::Ru, s::LANGUAGE_RU, ru), language(Language::En, s::LANGUAGE_EN, !ru)]),
        ];
        let mut choices = Vec::new();
        // SAFETY: menus we own, destroyed before return (a submenu is destroyed with its parent); strings outlive AppendMenuW (it copies them).
        let cmd = unsafe {
            let Ok(menu) = CreatePopupMenu() else { return };
            for (title, items) in groups {
                let Ok(sub) = CreatePopupMenu() else { continue };
                for (msg, choice, label, on) in items {
                    choices.push((msg, choice));
                    let id = choices.len();
                    let _ = AppendMenuW(sub, MF_STRING, id, PCWSTR(wide(label).as_ptr()));
                    if on {
                        let _ = CheckMenuRadioItem(sub, id as u32, id as u32, id as u32, MF_BYCOMMAND.0);
                    }
                }
                let _ = AppendMenuW(menu, MF_POPUP, sub.0 as usize, PCWSTR(wide(title).as_ptr()));
            }
            hooks::set_popup_open(true);
            let cmd = TrackPopupMenuEx(menu, (TPM_RETURNCMD | TPM_RIGHTBUTTON).0, at.x, at.y, self.hwnd, None).0;
            hooks::set_popup_open(false);
            let _ = DestroyMenu(menu);
            cmd
        };
        self.after_popup();
        if let Some(&(msg, choice)) = (cmd as usize).checked_sub(1).and_then(|n| choices.get(n)) {
            // SAFETY: posting to our own window.
            let _ = unsafe { PostMessageW(Some(self.hwnd), msg, WPARAM(choice), LPARAM(0)) };
        }
    }
}
