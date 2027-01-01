//! App skeleton: single-instance mutex, hidden panel window, hooks, session and desktop-switch resets.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::mpsc::{self, Sender};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::*;
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::RemoteDesktop::{NOTIFY_FOR_THIS_SESSION, WTSRegisterSessionNotification};
use windows::Win32::System::SystemInformation::{GetLocalTime, GetTickCount};
use windows::Win32::System::Threading::{CreateMutexW, OpenMutexW, SYNCHRONIZATION_SYNCHRONIZE};
use windows::Win32::UI::Accessibility::SetWinEventHook;
use windows::Win32::UI::Shell::{FOLDERID_Documents, FOLDERID_Downloads, FOLDERID_Music, FOLDERID_Pictures, FOLDERID_RoamingAppData, FOLDERID_Videos};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{Result, w};

use crate::catalog::{self, Folder};
use crate::catalog::scan;
use crate::cli::Command;
use crate::catalog::defaults::Handler;
use crate::config::{self, Animation, Config, Language, LoadOutcome, Look, Menus, Render};
use crate::config::frequent;
use crate::input::hooks;
use crate::search::{Entry, EntryKind, Index};
use crate::search::settings_pages::PAGES;
use crate::ui::icons;
use crate::ipc;
use crate::messages::*;
use crate::config::pins;
use crate::system::away::Mode;
use crate::system::{away, install, stage2};
use crate::ui::{light, menulook, strings, tray, water};
use crate::win::{is_network, known_folder};
pub use crate::win::message;
use crate::taskbar::{self, Tracker};
use crate::ui::menus::{self, ContextAction, ContextTarget};
use crate::ui::panel::{self, Panel, PanelModel};
use std::sync::atomic::Ordering::Relaxed;

/// Takes configs to save; its thread ends after the last one once the sender is dropped.
type Saver = (Sender<Config>, JoinHandle<()>);

/// Config and catalog. Never borrowed across a modal loop, so it is always free when a message arrives.
struct State {
    cfg: Config,
    /// None when the config could not be read: saving then would overwrite the user's data.
    saver: Option<Saver>,
    catalog: Option<Rc<Folder>>,
    /// No usage yet (a new config, or one written by --pin): seed the starter set with the first catalog.
    seed_pending: bool,
    /// Default browser and editor, as last resolved.
    defaults: (Option<Handler>, Option<Handler>),
    /// Pinned folder → shown name and whether it exists, as last checked by a worker.
    folders: HashMap<PathBuf, (String, bool)>,
}

impl State {
    fn save(&self) {
        if let Some((tx, _)) = &self.saver {
            let _ = tx.send(self.cfg.clone());
        }
    }

    /// The process ends: waits for the last save, but not for a disk that hangs or an open error box.
    fn end(self) {
        if let Some((tx, thread)) = self.saver {
            drop(tx);
            let start = Instant::now();
            while !thread.is_finished() && start.elapsed() < Duration::from_secs(2) {
                std::thread::sleep(Duration::from_millis(5));
            }
        }
    }

    fn model(&self) -> PanelModel {
        let (index, launches) = self.search_index();
        let pinned: HashSet<String> = self.cfg.pinned_programs.iter().map(|p| p.id.clone()).collect();
        let frequent = self.catalog.as_ref().map_or_else(Vec::new, |tree| {
            let apps: HashMap<&str, &catalog::App> = catalog::all_apps(tree).into_iter().map(|a| (a.id.as_str(), a)).collect();
            // Most used first, then the Start menu's top-level programs fill the free cells;
            // the layout shows as many as fit. Ids of uninstalled apps do not resolve and drop out.
            let ranked = frequent::top(&self.cfg.usage, &pinned, now_unix(), usize::MAX);
            frequent::fill(ranked, tree.apps.iter().map(|a| a.id.clone()), &pinned)
                .iter()
                .filter_map(|id| apps.get(id.as_str()).map(|a| (*a).clone()))
                .collect()
        });
        let descs = self.catalog.iter().flat_map(|t| catalog::all_apps(t)).filter_map(|a| Some((a.id.clone(), a.desc.clone()?))).collect();
        let (browser, editor) = self.defaults.clone();
        // A network folder counts as missing until the worker reaches it: opening a dead one would freeze the menu.
        let unchecked = |f: &config::PinnedFolder| (panel::folder_label(f), !is_network(&f.path));
        let folder_info = self.cfg.pinned_folders.iter().map(|f| self.folders.get(&f.path).cloned().unwrap_or_else(|| unchecked(f))).collect();
        let mut pinned = self.cfg.pinned_programs.clone();
        for p in &mut pinned {
            // An update may have renamed the shortcut since it was pinned; the stored target serves while the catalog has none.
            if let Some(l) = launches.get(&p.id) {
                p.target = menus::launch_target(l);
            }
        }
        let mut m = PanelModel { pinned, frequent: Vec::new(), folders: self.cfg.pinned_folders.clone(), folder_info, index, launches, descs, browser, editor };
        m.frequent = frequent.into_iter().filter(|a| !m.on_right(a)).collect();
        m
    }

    /// Apps (with their launch targets, for activation) and Settings pages; rebuilt with the model, not per keystroke.
    fn search_index(&self) -> (Index, HashMap<String, catalog::Launch>) {
        let now = now_unix();
        let apps = self.catalog.as_ref().map_or_else(Vec::new, |t| catalog::all_apps(t));
        let mut entries: Vec<Entry> = apps
            .iter()
            .map(|a| Entry {
                name: a.name.clone(),
                keywords: Vec::new(),
                kind: EntryKind::App,
                id: a.id.clone(),
                freq: self.cfg.usage.get(&a.id).map_or(0.0, |u| frequent::score(u, now)),
            })
            .collect();
        entries.extend(PAGES.iter().map(|p| Entry {
            name: strings::Text(p.ru, p.en).get().into(),
            // Both names: a page is found by either language, whichever is shown.
            keywords: [p.ru, p.en].into_iter().chain(p.keywords.iter().copied()).map(String::from).collect(),
            kind: EntryKind::Setting,
            id: p.uri.into(),
            freq: 0.0,
        }));
        (Index::new(entries), apps.iter().map(|a| (a.id.clone(), a.launch.clone())).collect())
    }
}

thread_local! {
    static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
    static TRACKER: RefCell<Option<Tracker>> = const { RefCell::new(None) };
    /// Borrowed for the whole panel handler, including its modal popup loop.
    static PANEL: RefCell<Option<Panel>> = const { RefCell::new(None) };
    /// The panel model changed in the background: rebuilt once the panel is hidden, or a click could meet another row.
    static MODEL_DIRTY: Cell<bool> = const { Cell::new(false) };
    /// The user changed the model, or the panel has no programs yet: rebuilt as soon as the panel is free.
    static MODEL_NOW: Cell<bool> = const { Cell::new(false) };
    /// Names or existence of pinned folders changed: they show at once, as no row moves.
    static FOLDERS_DIRTY: Cell<bool> = const { Cell::new(false) };
    /// Icons arrived while the panel was busy: repaint once it is free.
    static ICONS_DIRTY: Cell<bool> = const { Cell::new(false) };
    /// A message that needs the panel but came while it was busy; posted again once it is free. The last one wins.
    static DEFERRED: Cell<Option<(u32, WPARAM, LPARAM)>> = const { Cell::new(None) };
}

fn now_unix() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

fn with_state(f: impl FnOnce(&mut State)) {
    STATE.with(|s| {
        if let Ok(mut g) = s.try_borrow_mut()
            && let Some(st) = g.as_mut()
        {
            f(st);
        }
    });
}

fn flush_model(hwnd: HWND) {
    if !MODEL_DIRTY.get() && !MODEL_NOW.get() && !FOLDERS_DIRTY.get() && !ICONS_DIRTY.get() && DEFERRED.get().is_none() {
        return;
    }
    PANEL.with(|p| {
        let Ok(mut p) = p.try_borrow_mut() else {
            // A popup's modal loop may hold the panel: end it, or the deferred message waits for the user.
            if DEFERRED.get().is_some() {
                // SAFETY: ends a menu of this thread, if any.
                let _ = unsafe { EndMenu() };
            }
            return;
        };
        if let Some((msg, wp, lp)) = DEFERRED.take() {
            // SAFETY: posting to our own window.
            let _ = unsafe { PostMessageW(Some(hwnd), msg, wp, lp) };
        }
        let Some(p) = p.as_mut() else { return };
        if ICONS_DIRTY.replace(false) {
            p.refresh();
        }
        if FOLDERS_DIRTY.replace(false) {
            with_state(|s| p.set_folder_info(&s.folders));
        }
        if !(MODEL_NOW.get() || MODEL_DIRTY.get() && !p.visible()) {
            return;
        }
        let Some(m) = STATE.with(|s| s.try_borrow().ok().and_then(|s| s.as_ref().map(State::model))) else { return };
        panel::check_folders(hwnd, m.folders.clone());
        p.set_model(m);
        MODEL_DIRTY.set(false);
        MODEL_NOW.set(false);
    });
}

/// The cause of a deaf mouse hook is not known for sure: this shows whether an administrator window was in front.
fn log_lost_mouse(admin: bool) {
    // SAFETY: plain query.
    let t = unsafe { GetLocalTime() };
    let line = format!("{}-{:02}-{:02} {:02}:{:02} the mouse hook missed moves; administrator window in front: {}\n", t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, if admin { "yes" } else { "no" });
    if let Some(d) = known_folder(&FOLDERID_RoamingAppData) {
        let _ = append(&d.join("TrueStart").join("mouse-hook.log"), &line);
    }
}

/// Adds the line; a file of 64 KB or more starts afresh.
fn append(log: &Path, line: &str) -> std::io::Result<()> {
    let full = log.metadata().is_ok_and(|m| m.len() >= 64 * 1024);
    std::fs::File::options().create(true).write(true).append(!full).truncate(full).open(log)?.write_all(line.as_bytes())
}

/// The taskbar to open at: the clicked Start button, or the one on the cursor's monitor for the Win key.
fn toggle_target(wp: WPARAM, lp: LPARAM) -> Option<taskbar::TaskbarInfo> {
    TRACKER.with(|t| {
        let t = t.try_borrow().ok()?;
        let t = t.as_ref()?;
        if wp.0 == 1 {
            return t.for_rect_index(lp.0 as usize);
        }
        let mut pt = POINT::default();
        // SAFETY: valid out pointer.
        unsafe { GetCursorPos(&mut pt) }.ok()?;
        t.for_point(pt.x, pt.y)
    })
}

/// The menu was slow to open. What was pressed and clicked meanwhile counts together, in its order: whether the menu is to be open after all
/// that. One by one it would go on opening and closing. `open`: whether it still is, for another window may have come in front.
fn wanted_after(hwnd: HWND, open: impl Fn() -> bool) -> bool {
    let mut m = MSG::default();
    // SAFETY: valid out pointer, a window of this thread.
    let mut all = |msg| std::iter::repeat_with(|| unsafe { PeekMessageW(&mut m, Some(hwnd), msg, msg, PM_REMOVE).as_bool().then_some((m.time, msg)) }).map_while(|m| m).collect::<Vec<_>>();
    let mut told = [all(WM_APP_CLOSE), all(WM_APP_TOGGLE)].concat();
    // SAFETY: plain query. The clock starts again at 0 after 49 days.
    let now = unsafe { GetTickCount() };
    told.sort_by_key(|t| std::cmp::Reverse(now.wrapping_sub(t.0)));
    told.iter().fold(open(), |open, t| t.1 == WM_APP_TOGGLE && !open)
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    // A UIA call on this STA can pump a sent message back into us while the tracker is borrowed.
    let handled = TRACKER.with(|t| match t.try_borrow_mut() {
        Ok(mut t) => t.as_mut().is_some_and(|t| t.on_message(msg, wp, lp)),
        Err(_) => {
            // Only the rebind triggers must survive; re-queue the original so it is not downgraded to a refresh.
            if msg == WM_DISPLAYCHANGE || msg == WM_APP_REFRESH || msg == taskbar::TASKBAR_CREATED.load(Relaxed) {
                // SAFETY: posting to our own window.
                unsafe { let _ = PostMessageW(Some(hwnd), msg, wp, lp); }
            }
            false
        }
    });
    if handled {
        if msg == WM_DISPLAYCHANGE {
            // The open menu was laid out for the old screen. Posted: a popup may hold the panel.
            // SAFETY: posting to our own window.
            unsafe { let _ = PostMessageW(Some(hwnd), WM_APP_CLOSE, WPARAM(0), LPARAM(0)); }
        }
        if msg == WM_DISPLAYCHANGE || msg == taskbar::TASKBAR_CREATED.load(Relaxed) {
            tray::update(hwnd);
        }
        return LRESULT(0);
    }
    // SAFETY: all calls below run on the UI thread that owns hwnd.
    let r = unsafe { handle(hwnd, msg, wp, lp) };
    flush_model(hwnd);
    r
}

unsafe fn handle(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    // SAFETY: see wndproc.
    unsafe {
        match msg {
            WM_APP_TOGGLE => {
                let at = toggle_target(wp, lp);
                let lost = hooks::mouse_lost();
                with_state(|s| s.folders.retain(|path, _| !is_network(path)));
                let shown = PANEL.with(|p| p.try_borrow_mut().ok().map(|mut p| p.as_mut().map(|p| {
                    p.doubt_network();
                    p.toggle(at);
                    p.visible()
                })));
                match shown {
                    Some(Some(true)) => {
                        scan::spawn_recheck(hwnd);
                        if let Some(admin) = lost {
                            hooks::renew_mouse();
                            std::thread::spawn(move || log_lost_mouse(admin));
                        }
                        with_state(|s| panel::check_folders(hwnd, s.cfg.pinned_folders.clone()));
                        let open = || PANEL.with_borrow(|p| p.as_ref().is_some_and(Panel::visible));
                        if wanted_after(hwnd, open) != open() {
                            return handle(hwnd, WM_APP_TOGGLE, wp, lp);
                        }
                    }
                    Some(_) => {}
                    None => DEFERRED.set(Some((msg, wp, lp))),
                }
                return LRESULT(0);
            }
            WM_APP_CATALOG => {
                // SAFETY: lParam is the Box<Folder> leaked by scan::post_catalog; reclaimed exactly once.
                let tree = *Box::from_raw(lp.0 as *mut Folder);
                with_state(|s| {
                    if std::mem::take(&mut s.seed_pending) {
                        // Launches recorded before the first scan win over the seed.
                        for (id, u) in scan::seed_usage(&tree, now_unix()) {
                            s.cfg.usage.entry(id).or_insert(u);
                        }
                        s.save();
                    }
                    if s.catalog.is_none() {
                        MODEL_NOW.set(true);
                    }
                    let tree = Rc::new(tree);
                    menus::set_catalog(tree.clone());
                    s.catalog = Some(tree);
                });
                MODEL_DIRTY.set(true);
                return LRESULT(0);
            }
            WM_APP_CLOSE | WM_APP_GLASS => {
                if msg == WM_APP_GLASS {
                    // The menu of the tray icon has no panel to close.
                    let _ = EndMenu();
                }
                let free = PANEL.with(|p| p.try_borrow_mut().ok().map(|mut p| p.as_mut().map(Panel::close)));
                if free.is_none() {
                    DEFERRED.set(Some((msg, wp, lp)));
                }
                return LRESULT(0);
            }
            // Alt+F4 closes the menu, not the program. The installer sends WM_CLOSE itself.
            WM_SYSCOMMAND if wp.0 as u32 & 0xFFF0 == SC_CLOSE => {
                let _ = PostMessageW(Some(hwnd), WM_APP_CLOSE, WPARAM(0), LPARAM(0));
                return LRESULT(0);
            }
            WM_APP_FOLDERS => {
                // SAFETY: lParam is the box posted by panel::check_folders; reclaimed exactly once.
                let found = *Box::from_raw(lp.0 as *mut Vec<(PathBuf, (String, bool))>);
                with_state(|s| {
                    for (path, info) in found {
                        if s.folders.insert(path, info.clone()) != Some(info) {
                            FOLDERS_DIRTY.set(true);
                        }
                    }
                });
                return LRESULT(0);
            }
            WM_APP_LAUNCHED => {
                // SAFETY: lParam is the Box<String> leaked by Panel::launch; reclaimed exactly once.
                let id = Box::from_raw(lp.0 as *mut String);
                with_state(|s| {
                    frequent::record_launch(&mut s.cfg.usage, &id, now_unix());
                    s.save();
                });
                MODEL_DIRTY.set(true);
                return LRESULT(0);
            }
            WM_APP_PIN => {
                // SAFETY: lParam is the Box leaked by Panel::context_action; reclaimed exactly once.
                let (t, a) = *Box::from_raw(lp.0 as *mut (ContextTarget, ContextAction));
                with_state(|s| {
                    if menus::apply_pin(&mut s.cfg, &t, a) {
                        s.save();
                    }
                });
                MODEL_NOW.set(true);
                return LRESULT(0);
            }
            WM_APP_PLACE => {
                // SAFETY: lParam is the Box leaked by Panel::end_drag; reclaimed exactly once.
                let (p, to) = *Box::from_raw(lp.0 as *mut (config::PinnedProgram, usize));
                with_state(|s| {
                    pins::place_program(&mut s.cfg, p, to);
                    s.save();
                });
                // The panel shows the order already; a rebuild now would also move the recent rows under the pointer.
                MODEL_DIRTY.set(true);
                return LRESULT(0);
            }
            WM_APP_DEFAULTS => {
                // SAFETY: lParam is the box posted by scan::post_defaults; reclaimed exactly once.
                let d = *Box::from_raw(lp.0 as *mut (Option<Handler>, Option<Handler>));
                with_state(|s| {
                    if s.defaults != d {
                        s.defaults = d;
                        MODEL_DIRTY.set(true);
                    }
                });
                return LRESULT(0);
            }
            WM_APP_RENDER => {
                let r = if wp.0 == Render::Software as usize { Render::Software } else { Render::Hardware };
                let done = PANEL.with(|p| p.try_borrow_mut().ok().map(|mut p| p.as_mut().map(|p| p.set_render(r))));
                if done.is_none() {
                    let _ = PostMessageW(Some(hwnd), msg, wp, lp);
                } else {
                    with_state(|s| {
                        s.cfg.render = r;
                        s.save();
                    });
                }
                return LRESULT(0);
            }
            WM_APP_LANGUAGE => {
                let l = if wp.0 == Language::Ru as usize { Language::Ru } else { Language::En };
                strings::set(l);
                with_state(|s| {
                    s.cfg.language = l;
                    // They hold names in the old language; the worker asks again.
                    s.folders.clear();
                    s.save();
                });
                MODEL_NOW.set(true);
                tray::update(hwnd);
                return LRESULT(0);
            }
            WM_APP_MENUS => {
                let simple = !menulook::simple();
                menulook::set_simple(simple);
                with_state(|s| {
                    s.cfg.menus = if simple { Menus::Simple } else { Menus::Glass };
                    s.save();
                });
                return LRESULT(0);
            }
            WM_APP_ANIMATION => {
                let to = if light::animation() == Animation::On { Animation::Off } else { Animation::On };
                light::animate(to);
                with_state(|s| {
                    s.cfg.animation = to;
                    s.save();
                });
                return LRESULT(0);
            }
            WM_APP_LIGHT => {
                let look = [Look::Frosted, Look::Bbs, Look::Light].into_iter().find(|&l| wp.0 == l as usize).unwrap_or_default();
                light::choose(look);
                with_state(|s| {
                    s.cfg.look = look;
                    s.save();
                    water::prepare(hwnd, s.cfg.render);
                });
                return LRESULT(0);
            }
            WM_APP_TRAY => {
                let mut render = Render::default();
                with_state(|s| render = s.cfg.render);
                tray::on_message(hwnd, wp, lp, render, |on| {
                    PANEL.with(|p| {
                        if let Ok(p) = p.try_borrow()
                            && let Some(p) = p.as_ref()
                        {
                            p.stand_ready(on);
                        }
                    })
                });
                return LRESULT(0);
            }
            WM_APP_MODE => {
                take_mode(hwnd);
                return LRESULT(0);
            }
            WM_APP_ICON => {
                // SAFETY: lParam is the box posted by the icon worker; reclaimed exactly once.
                let key = icons::on_result(lp);
                menus::icon_ready(&key);
                ICONS_DIRTY.set(true);
                return LRESULT(0);
            }
            WM_COPYDATA => {
                // Untrusted: check the magic, the pointer and the length before reading, then decode strictly.
                let cds = lp.0 as *const windows::Win32::System::DataExchange::COPYDATASTRUCT;
                if cds.is_null() || (*cds).dwData != ipc::MAGIC || (*cds).lpData.is_null() || (*cds).cbData as usize > ipc::MAX_LEN {
                    return LRESULT(0);
                }
                // SAFETY: the sender keeps the payload alive for this synchronous call; length checked above.
                let bytes = std::slice::from_raw_parts((*cds).lpData as *const u8, (*cds).cbData as usize);
                match ipc::decode(bytes) {
                    Some(Command::Show) => {
                        let _ = PostMessageW(Some(hwnd), WM_APP_TOGGLE, WPARAM(0), LPARAM(0));
                    }
                    Some(c @ (Command::Pin(_) | Command::Unpin(_))) => {
                        // Success also when nothing changed (already pinned); failure only when the state was unavailable.
                        let mut handled = false;
                        with_state(|s| {
                            handled = true;
                            if ipc::apply(&mut s.cfg, &c) {
                                s.save();
                                MODEL_NOW.set(true);
                            }
                        });
                        if !handled {
                            return LRESULT(0);
                        }
                    }
                    _ => return LRESULT(0),
                }
                return LRESULT(1);
            }
            WM_WTSSESSION_CHANGE => {
                if wp.0 as u32 == WTS_SESSION_LOCK || wp.0 as u32 == WTS_SESSION_UNLOCK {
                    hooks::reset_winkey();
                }
                return LRESULT(0);
            }
            WM_DESTROY => {
                tray::remove(hwnd);
                PostQuitMessage(0);
                return LRESULT(0);
            }
            _ => {}
        }
        // Cascades track while the panel is borrowed; their messages are served from the menu model.
        if let Some(r) = menus::on_message(hwnd, msg, wp, lp) {
            return r;
        }
        let r = PANEL.with(|p| p.try_borrow_mut().ok().map(|mut p| p.as_mut().and_then(|p| p.wndproc(msg, wp, lp))));
        match r {
            Some(r) => r.unwrap_or_else(|| DefWindowProcW(hwnd, msg, wp, lp)),
            None => {
                // The panel is busy (a popup or a pumping COM call): deactivation must still close it later.
                // So must a new scaling; its RECT in lParam does not outlive this call and is not used.
                if msg == WM_ACTIVATE && (wp.0 & 0xFFFF) as u32 == WA_INACTIVE || msg == WM_DPICHANGED {
                    DEFERRED.set(Some((msg, wp, LPARAM(0))));
                }
                DefWindowProcW(hwnd, msg, wp, lp)
            }
        }
    }
}

/// Takes over the saved mode: at the start and after each change.
fn take_mode(hwnd: HWND) {
    let mode = away::load();
    if mode == Mode::Exited {
        // SAFETY: posting to our own window; the same end as when the installer closes the menu.
        let _ = unsafe { PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0)) };
        return;
    }
    hooks::set_away(mode != Mode::Active);
    tray::update(hwnd);
}

fn create_window() -> Result<HWND> {
    // SAFETY: standard class registration and window creation on the UI thread.
    unsafe {
        let hinst: HINSTANCE = GetModuleHandleW(None)?.into();
        let class = w!("TrueStart.Panel");
        let wc = WNDCLASSW {
            lpfnWndProc: Some(wndproc),
            hInstance: hinst,
            lpszClassName: class,
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            ..Default::default()
        };
        if RegisterClassW(&wc) == 0 {
            return Err(windows::core::Error::from_thread());
        }
        // Created hidden (no WS_VISIBLE); the panel sizes and places it on each show.
        CreateWindowExW(WS_EX_TOPMOST | WS_EX_TOOLWINDOW, class, w!("TrueStart"), WS_POPUP, 0, 0, 0, 0, None, None, Some(hinst), None)
    }
}

/// One saver thread writes the latest config; saves never block the UI thread.
fn spawn_saver(save: impl Fn(&Config) -> std::io::Result<()> + Send + 'static) -> Saver {
    let (tx, rx) = mpsc::channel::<Config>();
    let thread = std::thread::spawn(move || {
        while let Ok(mut cfg) = rx.recv() {
            while let Ok(newer) = rx.try_recv() {
                cfg = newer;
            }
            if let Err(e) = save(&cfg) {
                // On this thread: newer configs wait and coalesce while the box is open.
                message(&strings::config_not_saved(&e));
            }
        }
    });
    (tx, thread)
}

fn config_path() -> Option<PathBuf> {
    known_folder(&FOLDERID_RoamingAppData).map(|d| d.join("TrueStart").join("config.toml"))
}

/// Before the first text is shown, for every command but `--keys`: the elevated helper must not read the user's settings.
pub fn set_language() {
    strings::set(config_path().map_or(Language::Auto, |p| config::language(&p)));
}

/// The folders pinned on the first run.
fn standard_folders() -> Vec<PathBuf> {
    [&FOLDERID_Documents, &FOLDERID_Downloads, &FOLDERID_Pictures, &FOLDERID_Videos, &FOLDERID_Music].into_iter().filter_map(known_folder).collect()
}

fn load_state() -> State {
    let path = config_path();
    let (cfg, seed_pending, path) = match path.as_ref().map(|p| config::load(p, now_unix())) {
        // A config written by --pin before the first run has no usage yet: still seed it.
        Some(Ok(LoadOutcome::Loaded(c))) => {
            let seed = c.usage.is_empty();
            (c, seed, path)
        }
        Some(Ok(LoadOutcome::Missing)) => {
            (config::first_run(standard_folders()), true, path)
        }
        // The corrupt file was renamed aside by config::load.
        Some(Ok(LoadOutcome::Corrupt { backup })) => {
            std::thread::spawn(move || message(&strings::config_reset(&backup)));
            (config::first_run(standard_folders()), true, path)
        }
        Some(Err(e)) => {
            std::thread::spawn(move || message(&strings::config_unreadable(&e)));
            (Config::default(), false, None)
        }
        None => (Config::default(), false, None),
    };
    State { cfg, saver: path.map(|p| spawn_saver(move |cfg| config::save(&p, cfg))), catalog: None, seed_pending, defaults: (None, None), folders: HashMap::new() }
}

/// Takes the mutex, which is held until the process ends. An elevated copy refuses it to us: it runs, too.
fn may_run(auto: bool, mode: Mode, mutex: windows::core::PCWSTR) -> bool {
    // First: a start by hand at this moment must find the mutex free.
    if auto && mode == Mode::Exited {
        return false;
    }
    // SAFETY: plain calls; the name is a constant.
    unsafe { CreateMutexW(None, false, mutex).is_ok() && GetLastError() != ERROR_ALREADY_EXISTS }
}

/// `auto`: started by the scheduled task, not by the user.
fn run_app(auto: bool) -> Result<i32> {
    // SAFETY: COM init, mutex and registrations on the UI thread; the mutex handle lives until exit.
    unsafe {
        // Before anything that can fail, and quiet: the scheduler starts a copy each minute (ADR 0004), and only the one
        // that holds the mutex may keep an error box open.
        let mode = away::load();
        if !may_run(auto, mode, w!("Local\\TrueStart")) {
            return Ok(0); // A plain second launch does nothing; commands go through `client`.
        }
        if mode == Mode::Exited {
            away::save(Mode::Active)?;
        }
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
        let state = load_state();
        menus::dark_menus();
        menus::set_folder_cap(state.cfg.folder_cascade_cap);
        menulook::set_simple(state.cfg.menus == Menus::Simple);
        light::choose(state.cfg.look);
        light::animate(state.cfg.animation);
        let hwnd = create_window()?;
        let mut panel = Panel::new(hwnd, state.cfg.render)?;
        panel.set_model(state.model());
        STATE.with(|s| *s.borrow_mut() = Some(state));
        PANEL.with(|p| *p.borrow_mut() = Some(panel));
        WTSRegisterSessionNotification(hwnd, NOTIFY_FOR_THIS_SESSION)?;
        if SetWinEventHook(EVENT_SYSTEM_DESKTOPSWITCH, EVENT_SYSTEM_DESKTOPSWITCH, None, Some(hooks::on_desktop_switch), 0, 0, WINEVENT_OUTOFCONTEXT).0.is_null() {
            return Err(windows::core::Error::from_thread());
        }
        // Only touch on the Start button needs it, so a failure is not worth stopping for.
        SetWinEventHook(EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND, None, Some(hooks::on_foreground), 0, 0, WINEVENT_OUTOFCONTEXT);
        TRACKER.with(|t| Tracker::new(hwnd).map(|tr| *t.borrow_mut() = Some(tr)))?;
        hooks::start(hwnd)?;
        take_mode(hwnd);
        scan::spawn_scan(hwnd);
        scan::spawn_watchers(hwnd);
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        // Now, not in the thread-local destructors: releasing Direct2D during process exit crashes with 0x87A.
        PANEL.take();
        water::end();
        TRACKER.take();
        if let Some(s) = STATE.take() {
            s.end();
        }
        Ok(0)
    }
}

fn instance_running() -> bool {
    // SAFETY: opens and closes a handle to our own named mutex.
    unsafe {
        OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE, false, w!("Local\\TrueStart")).map(|h| { let _ = CloseHandle(h); }).is_ok()
    }
}

/// Edits the config file directly; only valid while no instance runs, or its in-memory copy would win.
// shortcut: two concurrent --pin runs with no instance can lose one pin (read-modify-write race); serialise with a named mutex if it matters.
fn edit_config(cmd: &Command) -> std::io::Result<()> {
    // SAFETY: read_link needs COM on this thread; the process exits right after.
    unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().map_err(std::io::Error::other)? };
    let path = config_path().ok_or_else(|| std::io::Error::other(strings::NO_SYSTEM_FOLDER.get()))?;
    let mut cfg = match config::load(&path, now_unix())? {
        LoadOutcome::Loaded(c) => c,
        LoadOutcome::Missing => config::first_run(standard_folders()),
        LoadOutcome::Corrupt { backup } => return Err(std::io::Error::other(strings::config_reset(&backup))),
    };
    if ipc::apply(&mut cfg, cmd) {
        config::save(&path, &cfg)?;
    }
    Ok(())
}

/// A second invocation: forward to the running instance, or (pin/unpin only) edit the config when none runs.
fn client(cmd: Command) -> i32 {
    let cmd = match cmd {
        Command::Pin(p) => Command::Pin(std::path::absolute(&p).unwrap_or(p)),
        Command::Unpin(p) => Command::Unpin(std::path::absolute(&p).unwrap_or(p)),
        c => c,
    };
    let Some(bytes) = ipc::encode(&cmd) else {
        message(strings::PIN_REJECTED.get()); // the path is not valid Unicode
        return 2;
    };
    if let Command::Pin(p) = &cmd
        && (ipc::decode(&bytes).is_none() || pins::classify(p, p.is_dir()).is_none())
    {
        message(strings::PIN_REJECTED.get());
        return 2;
    }
    // The instance may still be starting: its mutex exists before its window does.
    for _ in 0..10 {
        if ipc::send(&bytes) {
            return 0;
        }
        if !instance_running() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    if instance_running() {
        message(strings::NOT_ACCEPTED.get());
        return 1;
    }
    match cmd {
        Command::Pin(_) | Command::Unpin(_) => edit_config(&cmd).map_or_else(
            |e| {
                message(&strings::failed(&e));
                1
            },
            |()| 0,
        ),
        _ => {
            message(strings::NOT_RUNNING.get());
            1
        }
    }
}

/// Reports the result of a command that needs administrator rights; the elevated half only reports failures.
fn setup(r: std::io::Result<bool>, elevated: bool, done: &str) -> i32 {
    match r {
        Ok(true) => {
            if !elevated {
                message(done);
            }
            0
        }
        Ok(false) => 1,
        Err(e) => {
            message(&strings::failed(&e));
            1
        }
    }
}

pub fn run(cmd: Command) -> i32 {
    match cmd {
        Command::Run | Command::Auto => run_app(cmd == Command::Auto).unwrap_or_else(|e| {
            message(&strings::failed(&e));
            1
        }),
        Command::Keys => hooks::run_keys().map_or_else(
            |e| {
                eprintln!("truestart: {e}");
                1
            },
            |()| 0,
        ),
        Command::Show | Command::Pin(_) | Command::Unpin(_) => client(cmd),
        Command::Install { elevated } => setup(install::install(elevated), elevated, strings::INSTALLED.get()),
        Command::Uninstall { elevated } => setup(install::uninstall(elevated), elevated, strings::UNINSTALLED.get()),
        Command::BlockSystemStart { elevated } => {
            let r = stage2::block(elevated);
            if !elevated && matches!(r, Ok(true)) {
                // The system Start is gone: a menu that had stepped aside takes over again.
                let _ = away::save(Mode::Active);
                // SAFETY: plain window calls; without a running menu nothing is posted.
                unsafe {
                    if let Ok(menu) = FindWindowW(w!("TrueStart.Panel"), None) {
                        let _ = PostMessageW(Some(menu), WM_APP_MODE, WPARAM(0), LPARAM(0));
                    }
                }
            }
            setup(r, elevated, strings::START_BLOCKED.get())
        }
        Command::RestoreSystemStart { elevated } => setup(stage2::restore(elevated), elevated, strings::START_RESTORED.get()),
        Command::Status => setup(stage2::status().map(|s| {
            message(match s {
                stage2::Status::Off => strings::START_OFF.get(),
                stage2::Status::Blocked => strings::START_BLOCKED.get(),
                stage2::Status::Undone => strings::START_UNDONE.get(),
            });
            true
        }), true, ""),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_scheduled_start_after_exit_leaves_the_mutex_free() {
        let name = w!("Local\\TrueStart.Test");
        assert!(!may_run(true, Mode::Exited, name));
        assert!(may_run(false, Mode::Exited, name));
        assert!(!may_run(true, Mode::Active, name));
    }

    #[test]
    fn a_pin_follows_its_renamed_shortcut() {
        let pin = |id: &str| config::PinnedProgram { id: id.into(), name: id.into(), target: r"C:\App 1.2.lnk".into() };
        let app = catalog::App { id: "app".into(), name: "App".into(), desc: None, launch: catalog::Launch::Link(r"C:\App 1.3.lnk".into()), exe: None };
        let state = State {
            cfg: Config { pinned_programs: vec![pin("app"), pin("gone")], ..Default::default() },
            saver: None,
            catalog: Some(Rc::new(Folder { apps: vec![app], ..Default::default() })),
            seed_pending: false,
            defaults: (None, None),
            folders: HashMap::new(),
        };
        let targets: Vec<_> = state.model().pinned.into_iter().map(|p| p.target).collect();
        assert_eq!(targets, [r"C:\App 1.3.lnk", r"C:\App 1.2.lnk"]);
    }

    #[test]
    fn recent_programs_have_no_row_elsewhere() {
        const TERMINAL: &str = "Microsoft.WindowsTerminal_8wekyb3d8bbwe!App";
        let powershell = std::env::var("WINDIR").unwrap().to_lowercase() + r"\system32\windowspowershell\v1.0\powershell.exe";
        let app = |id: &str, exe: Option<&str>| catalog::App { id: id.into(), name: id.into(), desc: None, launch: catalog::Launch::Link(format!("{id}.lnk").into()), exe: exe.map(Into::into) };
        let handler = |exe: &str, id: Option<&str>| Some(Handler { name: "x".into(), launch: catalog::Launch::Link(exe.into()), app_id: id.map(Into::into) });
        let mut apps = vec![
            app("pinned", None),
            app("Microsoft.Windows.Explorer", None),
            app("Microsoft.Windows.Shell.RunDialog", None),
            app("Microsoft.ScreenSketch_8wekyb3d8bbwe!App", None),
            app("windows.immersivecontrolpanel_cw5n1h2txyewy!microsoft.windows.immersivecontrolpanel", None),
            app(TERMINAL, None),
            app("308046B0AF4A39CB", Some(r"C:\Firefox\firefox.exe")),
            app("308046B0AF4A39CB;Private", Some(r"C:\Firefox\private_browsing.exe")),
            app("Chrome", None),
            app("dev shell", None),
            app(&powershell, Some(&powershell)),
        ];
        let recent = |apps: &[catalog::App], defaults| {
            // Every second one was used; the others only fill free places.
            let usage = apps.iter().step_by(2).map(|a| (a.id.clone(), config::Usage { count: 1.0, last_launch: now_unix() })).collect();
            let pinned_programs = vec![config::PinnedProgram { id: "pinned".into(), name: String::new(), target: String::new() }];
            let catalog = Some(Rc::new(Folder { apps: apps.to_vec(), ..Default::default() }));
            let state = State { cfg: Config { pinned_programs, usage, ..Default::default() }, saver: None, catalog, seed_pending: false, defaults, folders: HashMap::new() };
            let mut ids: Vec<_> = state.model().frequent.into_iter().map(|a| a.id).collect();
            ids.sort();
            ids
        };
        // Windows names no id for Firefox; the shortcut of Chrome has arguments, so its file is not known.
        let defaults = || (handler(r"c:\firefox\FIREFOX.exe", None), handler(r"C:\chrome.exe", Some("Chrome")));
        assert_eq!(recent(&apps, defaults()), ["308046B0AF4A39CB;Private", &powershell, "dev shell"]);
        // Other defaults: the old ones are back.
        assert_eq!(recent(&apps, (None, None)), ["308046B0AF4A39CB", "308046B0AF4A39CB;Private", "Chrome", &powershell, "dev shell"]);
        // Without Terminal, PowerShell has its row.
        apps.retain(|a| a.id != TERMINAL);
        assert_eq!(recent(&apps, defaults()), ["308046B0AF4A39CB;Private", "dev shell"]);
    }

    #[test]
    fn settings_are_found_in_both_languages() {
        let state = State { cfg: Config::default(), saver: None, catalog: None, seed_pending: false, defaults: (None, None), folders: HashMap::new() };
        let (index, _) = state.search_index();
        for q in ["звук", "sound"] {
            assert_eq!(index.query(q, 1)[0].id, "ms-settings:sound", "{q}");
        }
    }

    fn temp_dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("truestart-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    /// Changes a setting, ends at once, and tells how long the end took.
    fn ends_with(save: impl Fn(&Config) -> std::io::Result<()> + Send + 'static) -> Duration {
        let cfg = Config { folder_cascade_cap: 7, ..Default::default() };
        let state = State { cfg, saver: Some(spawn_saver(save)), catalog: None, seed_pending: false, defaults: (None, None), folders: HashMap::new() };
        state.save();
        let t = Instant::now();
        state.end();
        t.elapsed()
    }

    #[test]
    fn a_change_right_before_the_end_is_saved() {
        let dir = temp_dir("saver");
        let path = dir.join("config.toml");
        let to = path.clone();
        ends_with(move |cfg| {
            std::thread::sleep(Duration::from_millis(300));
            config::save(&to, cfg)
        });
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("folder_cascade_cap = 7"), "{text}");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_hanging_save_does_not_hold_the_end() {
        let t = ends_with(|_| {
            std::thread::sleep(Duration::from_secs(60));
            Ok(())
        });
        assert!(t >= Duration::from_millis(1900) && t < Duration::from_secs(3), "{t:?}");
    }

    #[test]
    fn a_log_of_64_kb_starts_afresh() {
        let dir = temp_dir("log");
        let log = dir.join("mouse-hook.log");
        append(&log, "one\n").unwrap();
        append(&log, "two\n").unwrap();
        assert_eq!(std::fs::read_to_string(&log).unwrap(), "one\ntwo\n");
        std::fs::write(&log, vec![b'x'; 65535]).unwrap();
        append(&log, "three\n").unwrap();
        assert_eq!(log.metadata().unwrap().len(), 65541);
        std::fs::write(&log, vec![b'x'; 65536]).unwrap();
        append(&log, "four\n").unwrap();
        assert_eq!(std::fs::read_to_string(&log).unwrap(), "four\n");
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// A hidden window of this test's thread; messages are given to `wndproc` directly.
    fn window() -> HWND {
        // SAFETY: a plain system-class window.
        unsafe { CreateWindowExW(Default::default(), w!("STATIC"), None, WS_POPUP, 0, 0, 0, 0, Some(HWND_MESSAGE), None, None, None) }.unwrap()
    }

    fn posted(h: HWND, msg: u32) -> Option<LPARAM> {
        let mut m = MSG::default();
        // SAFETY: valid out pointer, this thread's queue.
        unsafe { PeekMessageW(&mut m, Some(h), msg, msg, PM_REMOVE) }.as_bool().then_some(m.lParam)
    }

    fn send(h: HWND, msg: u32, wp: usize) {
        // SAFETY: the window belongs to this thread.
        unsafe { wndproc(h, msg, WPARAM(wp), LPARAM(0)) };
    }

    #[test]
    fn close_while_busy_waits_instead_of_spinning() {
        let h = window();
        PANEL.with(|p| {
            let _busy = p.borrow_mut();
            send(h, WM_APP_CLOSE, 0);
            assert!(posted(h, WM_APP_CLOSE).is_none());
        });
        send(h, WM_NULL, 0);
        assert!(posted(h, WM_APP_CLOSE).is_some());
        send(h, WM_NULL, 0);
        assert!(posted(h, WM_APP_CLOSE).is_none());
    }

    /// S20, S34: the first press opened the menu; the rest came while it was still to appear.
    #[test]
    fn presses_that_piled_up_count_together_and_nothing_else_is_lost() {
        let h = window();
        // w: the Win key, c: a click elsewhere. In front of them: whether the menu is still open.
        for (still, came, open) in [
            (true, "", true), (true, "w", false), (true, "ww", true), (true, "wwwww", false), (true, "wwwwww", true),
            (true, "c", false), (true, "cw", true), (true, "wcw", true), (true, "cww", false), (true, "wc", false),
            (false, "", false), (false, "w", true), (false, "cw", true), (false, "wcw", true), (false, "wc", false), (false, "c", false),
        ] {
            for (i, what) in came.chars().enumerate() {
                // SAFETY: posting to our own window.
                unsafe {
                    PostMessageW(Some(h), if what == 'w' { WM_APP_TOGGLE } else { WM_APP_CLOSE }, WPARAM(0), LPARAM(0)).unwrap();
                    PostMessageW(Some(h), WM_CHAR, WPARAM(0), LPARAM(i as isize)).unwrap();
                }
                // The clock of messages has steps of 16 ms.
                std::thread::sleep(std::time::Duration::from_millis(35));
            }
            assert_eq!(wanted_after(h, || still), open, "{still} {came}");
            assert!(posted(h, WM_APP_TOGGLE).is_none() && posted(h, WM_APP_CLOSE).is_none(), "{came}: one is left");
            assert_eq!(std::iter::from_fn(|| posted(h, WM_CHAR)).map(|l| l.0 as usize).collect::<Vec<_>>(), (0..came.len()).collect::<Vec<_>>());
        }
    }

    #[test]
    fn a_chosen_look_applies_at_once_and_is_saved() {
        let h = window();
        let (tx, saved) = mpsc::channel();
        let saver = spawn_saver(move |cfg| tx.send((cfg.look, cfg.animation)).map_err(std::io::Error::other));
        STATE.set(Some(State { cfg: Config::default(), saver: Some(saver), catalog: None, seed_pending: false, defaults: (None, None), folders: HashMap::new() }));
        for look in [Look::Bbs, Look::Frosted, Look::Light, Look::Aquarium] {
            send(h, WM_APP_LIGHT, look as usize);
            assert_eq!((light::chosen(), saved.recv_timeout(Duration::from_secs(5))), (look, Ok((look, Animation::On))));
        }
        for want in [Animation::Off, Animation::On] {
            send(h, WM_APP_ANIMATION, 0);
            assert_eq!((light::animation(), saved.recv_timeout(Duration::from_secs(5))), (want, Ok((Look::Aquarium, want))));
        }
        STATE.take();
    }

    #[test]
    fn a_background_change_waits_until_the_menu_closes() {
        // A real top-level window: DWM refuses a message-only one. SAFETY: a plain system-class window.
        let h = unsafe { CreateWindowExW(WS_EX_TOOLWINDOW, w!("STATIC"), None, WS_POPUP, 0, 0, 0, 0, None, None, None, None) }.unwrap();
        let mut p = Panel::new(h, Render::Software).unwrap();
        p.pretend_visible();
        PANEL.set(Some(p));
        STATE.set(Some(State { cfg: Config::default(), saver: None, catalog: None, seed_pending: false, defaults: (None, None), folders: HashMap::new() }));
        let catalog = || {
            let tree = Box::into_raw(Box::new(Folder::default()));
            // SAFETY: as in `send`; the handler reclaims the box.
            unsafe { wndproc(h, WM_APP_CATALOG, WPARAM(0), LPARAM(tree as isize)) };
            MODEL_DIRTY.get()
        };
        assert!(!catalog()); // the first one shows at once
        assert!(catalog());
        send(h, WM_APP_CLOSE, 0);
        assert!(!MODEL_DIRTY.get());
        PANEL.take();
    }

    #[test]
    fn alt_f4_keeps_the_window() {
        let h = window();
        send(h, WM_SYSCOMMAND, SC_CLOSE as usize);
        // SAFETY: plain query.
        assert!(unsafe { IsWindow(Some(h)) }.as_bool());
        assert!(posted(h, WM_APP_CLOSE).is_some());
    }

    #[test]
    fn worker_reports_which_folders_exist() {
        let h = window();
        let folder = |p: PathBuf| config::PinnedFolder { path: p, name: Some("n".into()) };
        panel::check_folders(h, vec![folder(std::env::temp_dir()), folder(r"C:\no such folder".into())]);
        let lp = (0..500).find_map(|_| {
            std::thread::sleep(std::time::Duration::from_millis(10));
            posted(h, WM_APP_FOLDERS)
        });
        // SAFETY: the box posted by check_folders, reclaimed once.
        let found = unsafe { *Box::from_raw(lp.unwrap().0 as *mut Vec<(PathBuf, (String, bool))>) };
        assert_eq!(found.iter().map(|f| f.1.1).collect::<Vec<_>>(), [true, false]);
    }
}
