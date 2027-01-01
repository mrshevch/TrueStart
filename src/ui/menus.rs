//! Native popup menus: dark theme, lazily filled cascades for All programs and pinned
//! folders, and the item context menu. The panel is borrowed while a menu tracks, so the menu
//! model lives here and `on_message` serves WM_INITMENUPOPUP and WM_MENURBUTTONUP from it.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::ffi::c_void;
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::UNIX_EPOCH;

use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Storage::FileSystem::{FILE_ATTRIBUTE_HIDDEN, FILE_ATTRIBUTE_SYSTEM};
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Controls::{DRAWITEMSTRUCT, MEASUREITEMSTRUCT, ODT_MENU};
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Shell::FOLDERID_Windows;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, PCSTR, w};

use super::strings as s;
use crate::catalog::{App, Folder, Launch};
use crate::config::{Config, PinnedFolder, PinnedProgram};
use crate::catalog::folders::{self, DirEntry};
use crate::catalog::recent;
use crate::input::hooks;
use crate::ui::icons::{self, Key};
use crate::ui::menulook::{self, Item};
use crate::ui::water;
use crate::config::pins::{self, Dir};
use crate::win::known_folder;

pub enum CascadeRoot {
    AllPrograms,
    Recent,
    Folder(PathBuf),
}

/// What the user chose in a cascade; the panel carries it out (launch path, record, hide).
pub enum Picked {
    Launch(App),
    Open(PathBuf),
    Context(ContextTarget, ContextAction),
}

#[derive(Clone, Debug, PartialEq)]
pub enum ContextTarget {
    Program { app: App, pinned: bool, up: bool, down: bool },
    Folder { path: PathBuf, pinned: bool, exists: bool, up: bool, down: bool },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ContextAction {
    NewWindow,
    OpenLocation,
    RunAsAdmin,
    Open,
    Pin,
    Unpin,
    MoveUp,
    MoveDown,
}

/// What an empty submenu is filled from on WM_INITMENUPOPUP.
#[derive(Clone)]
enum Node {
    /// Index path from the catalog root.
    Catalog(Vec<usize>),
    Recent,
    Dir(PathBuf),
}

/// One open cascade chain; exists only while `open_cascade` tracks.
struct Model {
    owner: HWND,
    root: HMENU,
    /// Snapshot: a rescan arriving mid-cascade must not shift the index paths.
    tree: Option<Rc<Folder>>,
    cap: usize,
    px: u32,
    /// Submenu handle → its node and whether it was filled.
    subs: HashMap<isize, (Node, bool)>,
    /// Command id n is cmds[n - 1].
    cmds: Vec<Picked>,
    /// Items still waiting for their icon: menu, position, key.
    slots: Vec<(HMENU, u32, Key)>,
    /// Chosen without a command id: a folder click or a context-menu action.
    picked: Option<Picked>,
}

thread_local! {
    static CATALOG: RefCell<Option<Rc<Folder>>> = const { RefCell::new(None) };
    /// A scan came since the last show: an updated program may have a new icon under the same key.
    static STALE: Cell<bool> = const { Cell::new(false) };
    static CAP: Cell<usize> = const { Cell::new(30) };
    static MENU: RefCell<Option<Model>> = const { RefCell::new(None) };
    /// A cascade is tracking: a context menu on top of it needs TPM_RECURSE.
    static TRACKING: Cell<bool> = const { Cell::new(false) };
    /// The panel row (screen px) that opened the cascade.
    static ANCHOR: Cell<RECT> = const { Cell::new(RECT { left: 0, top: 0, right: 0, bottom: 0 }) };
    /// The pointer is off the row whose list is open: its move when LEAVE_TIMER last started.
    static LEAVING: Cell<Option<MSG>> = const { Cell::new(None) };
    /// The last cascade closed because the pointer went to another row: that row need not wait again.
    static SWITCHING: Cell<bool> = const { Cell::new(false) };
    /// A repaint of open menus is scheduled: icons arriving in a burst repaint once, not once each.
    static REPAINT: Cell<bool> = const { Cell::new(false) };
    /// Items whose icon changed since the last repaint: menu handle, position.
    static DIRTY: RefCell<Vec<(isize, u32)>> = const { RefCell::new(Vec::new()) };
}

/// Timer ids on the owner (panel) window; see panel.rs CASCADE_TIMER for the others.
const REPAINT_TIMER: usize = 3;
const LEAVE_TIMER: usize = 4;
/// A list closes this long after the pointer, on other rows, last moved towards it.
const LEAVE_MS: u32 = 60;

/// The pointer is on the panel but off the row that opened the cascade.
fn strayed(owner: HWND, pt: POINT) -> bool {
    let a = ANCHOR.get();
    // SAFETY: plain query.
    let over = unsafe { WindowFromPoint(pt) } == owner;
    over && !(pt.x >= a.left && pt.x < a.right && pt.y >= a.top && pt.y < a.bottom)
}

/// The way from `from` to `to` leads into the cascade at `r`, on either side of the panel.
fn towards(from: POINT, to: POINT, r: RECT) -> bool {
    let (dx, dy) = (to.x - from.x, to.y - from.y);
    let gap = if from.x < r.left { r.left - from.x } else { r.right - from.x };
    // Steeper than 4:1 is a hand going down the rows with a drift, even if a tall cascade lies that way.
    dx * gap > 0 && dy.abs() <= 4 * dx.abs() && (r.top..=r.bottom).contains(&(from.y + dy * gap / dx))
}

/// The window of an open menu, screen px.
fn menu_rect(menu: HMENU) -> RECT {
    let mut r = RECT::default();
    // SAFETY: plain queries into a valid struct; without a window the first finds the menu's own.
    unsafe {
        let _ = GetMenuItemRect(None, menu, 0, &mut r);
        let _ = GetWindowRect(WindowFromPoint(POINT { x: r.left, y: r.top }), &mut r);
    }
    r
}

/// How long the pointer rests on the row it has just entered before its cascade opens.
pub fn menu_delay() -> u32 {
    if SWITCHING.take() {
        return 0;
    }
    let mut ms = 400u32;
    // SAFETY: valid out pointer for SPI_GETMENUSHOWDELAY.
    let _ = unsafe { SystemParametersInfoW(SPI_GETMENUSHOWDELAY, 0, Some(&mut ms as *mut u32 as *mut c_void), Default::default()) };
    ms
}

pub fn set_catalog(tree: Rc<Folder>) {
    CATALOG.with(|c| *c.borrow_mut() = Some(tree));
    STALE.set(true);
}

pub fn set_folder_cap(cap: usize) {
    CAP.set(cap);
}

/// Undocumented uxtheme ordinals 135 (SetPreferredAppMode) and 136 (FlushMenuThemes); missing → light menus.
pub fn dark_menus() {
    // SAFETY: the ordinals are transmuted to their known signatures only when they resolve.
    unsafe {
        let Ok(h) = LoadLibraryW(w!("uxtheme.dll")) else { return };
        if let Some(f) = GetProcAddress(h, PCSTR(135 as *const u8)) {
            let f: extern "system" fn(i32) -> i32 = std::mem::transmute(f);
            f(2); // ForceDark
        }
        if let Some(f) = GetProcAddress(h, PCSTR(136 as *const u8)) {
            let f: extern "system" fn() = std::mem::transmute(f);
            f();
        }
    }
}

/// The shell string that launches `l`; also its icon's parsing name.
pub fn launch_target(l: &Launch) -> String {
    match l {
        Launch::Link(p) => p.to_string_lossy().into_owned(),
        Launch::Packaged(a) => format!(r"shell:AppsFolder\{a}"),
    }
}

/// Icon name for every catalog folder: merged from two roots, it has no path of its own, and Windows' own directory
/// always exists, is local and has the plain folder icon.
fn folder_icon() -> Option<String> {
    known_folder(&FOLDERID_Windows).map(|p| p.to_string_lossy().into_owned())
}

/// Inverse of `launch_target`, for a pinned program's stored target.
pub fn launch_of(target: &str) -> Launch {
    match target.strip_prefix(r"shell:AppsFolder\") {
        Some(a) => Launch::Packaged(a.to_string()),
        None => Launch::Link(target.into()),
    }
}

/// Applies a pin action to the config; true if it changed.
pub fn apply_pin(cfg: &mut Config, t: &ContextTarget, a: ContextAction) -> bool {
    let key = match t {
        ContextTarget::Program { app, .. } => app.id.clone(),
        ContextTarget::Folder { path, .. } => path.to_string_lossy().into_owned(),
    };
    match (a, t) {
        (ContextAction::Pin, ContextTarget::Program { app, .. }) => {
            pins::pin_program(cfg, PinnedProgram { id: app.id.clone(), name: app.name.clone(), target: launch_target(&app.launch) })
        }
        (ContextAction::Pin, ContextTarget::Folder { path, .. }) => pins::pin_folder(cfg, PinnedFolder { path: path.clone(), name: None }),
        (ContextAction::Unpin, _) => pins::unpin(cfg, &key),
        (ContextAction::MoveUp, _) => pins::move_pin(cfg, &key, Dir::Up),
        (ContextAction::MoveDown, _) => pins::move_pin(cfg, &key, Dir::Down),
        _ => false,
    }
}

impl Model {
    fn entry(label: &str, icon: Option<Key>) -> Item {
        Item { label: label.into(), icon, ..Default::default() }
    }

    fn item(&mut self, menu: HMENU, label: &str, p: Picked, icon: Option<String>) {
        self.noted(menu, label, String::new(), p, icon);
    }

    fn noted(&mut self, menu: HMENU, label: &str, note: String, p: Picked, icon: Option<String>) {
        self.cmds.push(p);
        let k = self.icon(menu, icon);
        let id = self.cmds.len();
        menulook::add(menu, id, None, Item { note, ..Model::entry(label, k) });
    }

    fn submenu(&mut self, menu: HMENU, label: &str, node: Node, icon: Option<String>) {
        // SAFETY: menus of ours; the parent owns and destroys the submenu.
        unsafe {
            let Ok(sub) = CreatePopupMenu() else { return };
            let k = self.icon(menu, icon);
            if !menulook::add(menu, 0, Some(sub), Model::entry(label, k)) {
                let _ = DestroyMenu(sub);
                return;
            }
            self.subs.insert(sub.0 as isize, (node, false));
        }
    }

    /// Icon key for the item about to be appended; if not cached, the worker delivers it and the item repaints.
    fn icon(&mut self, menu: HMENU, name: Option<String>) -> Option<Key> {
        let k = (name?, self.px);
        if icons::cached(&k).is_none() {
            icons::request(self.owner, k.clone(), false);
            // SAFETY: a menu of ours.
            let pos = unsafe { GetMenuItemCount(Some(menu)) };
            self.slots.push((menu, pos as u32, k.clone()));
        }
        Some(k)
    }

    fn fill(&mut self, menu: HMENU, node: &Node) {
        match node {
            Node::Catalog(path) => {
                let Some(tree) = self.tree.clone() else { return self.empty(menu) };
                let Some(f) = path.iter().try_fold(&*tree, |f, &i| f.folders.get(i)) else { return self.empty(menu) };
                if path.is_empty() {
                    menulook::fit(f.folders.iter().map(|x| &*x.name).chain(f.apps.iter().map(|a| &*a.name)));
                }
                let icon = folder_icon();
                for (i, sub) in f.folders.iter().enumerate() {
                    let mut p = path.clone();
                    p.push(i);
                    self.submenu(menu, &sub.name, Node::Catalog(p), icon.clone());
                }
                for a in &f.apps {
                    self.item(menu, &a.name, Picked::Launch(a.clone()), Some(launch_target(&a.launch)));
                }
            }
            Node::Recent => {
                let files = recent::latest();
                if files.as_ref().is_none_or(|f| f.is_empty()) {
                    let text = if files.is_some() { s::NO_RECENT_FILES } else { s::LOOKING };
                    menulook::add(menu, 0, None, Item { grayed: true, bare: true, ..Model::entry(text.get(), None) });
                }
                // One column: with large text fewer of them.
                for f in files.into_iter().flatten().take(menulook::column()) {
                    let icon = f.path.to_string_lossy().into_owned();
                    icons::reload(self.owner, (icon.clone(), self.px));
                    let name = f.path.file_name().unwrap_or_default().to_string_lossy().into_owned();
                    self.noted(menu, &name, f.folder, Picked::Open(f.path), Some(icon));
                }
            }
            Node::Dir(dir) => {
                let l = folders::arrange(list(dir), self.cap);
                // A cached icon shows at once and is extracted again: nothing tells when a file's icon changes.
                for d in &l.dirs {
                    let p = dir.join(&d.name);
                    let icon = p.to_string_lossy().into_owned();
                    icons::reload(self.owner, (icon.clone(), self.px));
                    self.submenu(menu, &d.name, Node::Dir(p), Some(icon));
                }
                for f in &l.files {
                    let p = dir.join(&f.name);
                    let icon = p.to_string_lossy().into_owned();
                    icons::reload(self.owner, (icon.clone(), self.px));
                    self.item(menu, &f.name, Picked::Open(p), Some(icon));
                }
            }
        }
        self.empty(menu);
    }

    /// An empty popup is a bare sliver: say it is empty.
    fn empty(&mut self, menu: HMENU) {
        // SAFETY: a menu of ours.
        if unsafe { GetMenuItemCount(Some(menu)) } == 0 {
            menulook::add(menu, 0, None, Item { grayed: true, ..Model::entry(s::EMPTY.get(), None) });
        }
    }

}

/// A fresh listing for a folder cascade; unreadable entries are skipped.
fn list(dir: &Path) -> Vec<DirEntry> {
    let Ok(rd) = std::fs::read_dir(dir) else { return Vec::new() };
    let hidden = FILE_ATTRIBUTE_HIDDEN.0 | FILE_ATTRIBUTE_SYSTEM.0;
    rd.flatten()
        .filter_map(|e| {
            let md = e.metadata().ok()?;
            Some(DirEntry {
                name: e.file_name().to_string_lossy().into_owned(),
                // Only a link needs a second look at the disk: slow in a folder of thousands of files.
                is_dir: md.is_dir() || md.is_symlink() && e.path().is_dir(),
                modified: md.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs()),
                hidden_or_system: md.file_attributes() & hidden != 0,
            })
        })
        .collect()
}

fn with_model<R>(f: impl FnOnce(&mut Model) -> Option<R>) -> Option<R> {
    MENU.with(|m| f(m.try_borrow_mut().ok()?.as_mut()?))
}

/// Queues the missing icons of the All programs top level and the folder icon all its levels share, so that it opens
/// with them instead of repainting as they arrive.
pub fn prefetch(owner: HWND) {
    // Here and not when the scan arrives: no cascade is open now that would lose its icons.
    if STALE.take() {
        icons::forget();
    }
    // SAFETY: plain query on our own window.
    let px = menulook::icon_px(unsafe { GetDpiForWindow(owner) }.max(96));
    CATALOG.with(|c| {
        let c = c.borrow();
        let apps = c.iter().flat_map(|t| &t.apps).map(|a| launch_target(&a.launch));
        for n in folder_icon().into_iter().chain(apps) {
            icons::request(owner, (n, px), true);
        }
    })
}

/// Shows the cascade of the panel's row at `anchor` (screen px) and returns what was chosen. Submenus fill as they open.
/// `tell` hears once the list has its place, and where the pointer goes.
pub fn open_cascade(owner: HWND, anchor: RECT, root: CascadeRoot, tell: &mut dyn FnMut(menulook::Told) -> bool) -> Option<Picked> {
    ANCHOR.set(anchor);
    let at = POINT { x: anchor.right, y: anchor.top };
    let _dressed = menulook::dress(at)?;
    // SAFETY: menu, hook and tracking calls on the UI thread that owns `owner`; all are undone below.
    unsafe {
        let menu = CreatePopupMenu().ok()?;
        let node = match root {
            CascadeRoot::AllPrograms => Node::Catalog(Vec::new()),
            CascadeRoot::Recent => Node::Recent,
            CascadeRoot::Folder(p) => Node::Dir(p),
        };
        let mut m = Model {
            owner,
            root: menu,
            tree: CATALOG.with(|c| c.borrow().clone()),
            cap: CAP.get(),
            px: menulook::icon_px(GetDpiForWindow(owner).max(96)),
            subs: HashMap::new(),
            cmds: Vec::new(),
            slots: Vec::new(),
            picked: None,
        };
        // The root fills on its own WM_INITMENUPOPUP, like every submenu.
        m.subs.insert(menu.0 as isize, (node, false));
        MENU.with(|x| *x.borrow_mut() = Some(m));
        menulook::grow(menu, anchor, tell);
        let hook = SetWindowsHookExW(WH_MSGFILTER, Some(filter), None, GetCurrentThreadId()).ok();
        TRACKING.set(true);
        icons::hold(true);
        hooks::set_popup_open(true);
        let cmd = TrackPopupMenuEx(menu, (TPM_RETURNCMD | TPM_NOANIMATION | TPM_LEFTALIGN | TPM_TOPALIGN).0, at.x, at.y, owner, None).0;
        hooks::set_popup_open(false);
        TRACKING.set(false);
        LEAVING.set(None);
        let _ = KillTimer(Some(owner), LEAVE_TIMER);
        if let Some(h) = hook {
            let _ = UnhookWindowsHookEx(h);
        }
        let _ = DestroyMenu(menu);
        // The menus that shared the cached bitmaps are gone.
        icons::hold(false);
        let mut m = MENU.with(|x| x.borrow_mut().take())?;
        m.picked.or_else(|| (cmd as usize).checked_sub(1).filter(|&i| i < m.cmds.len()).map(|i| m.cmds.swap_remove(i)))
    }
}

/// Serves menu messages that reach the owner while the panel is busy tracking.
pub fn on_message(owner: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> Option<LRESULT> {
    match msg {
        WM_INITMENUPOPUP => {
            let menu = HMENU(wp.0 as _);
            with_model(|m| {
                let node = match m.subs.get_mut(&(menu.0 as isize)) {
                    Some((n, filled)) if !*filled => {
                        *filled = true;
                        n.clone()
                    }
                    _ => return None,
                };
                m.fill(menu, &node);
                Some(LRESULT(0))
            })
        }
        WM_MENURBUTTONUP => context_in_cascade(owner, HMENU(lp.0 as _), wp.0 as i32),
        // SAFETY (both): for ODT_MENU, lParam points at the struct the menu passes for this item.
        WM_MEASUREITEM if unsafe { (*(lp.0 as *const MEASUREITEMSTRUCT)).CtlType } == ODT_MENU => menulook::measure(unsafe { &mut *(lp.0 as *mut MEASUREITEMSTRUCT) }),
        WM_DRAWITEM if unsafe { (*(lp.0 as *const DRAWITEMSTRUCT)).CtlType } == ODT_MENU => menulook::draw(unsafe { &*(lp.0 as *const DRAWITEMSTRUCT) }),
        WM_TIMER if wp.0 == LEAVE_TIMER => {
            let mut pt = POINT::default();
            // SAFETY: our own timer; valid out pointer; EndMenu closes the cascade being tracked.
            unsafe {
                let _ = KillTimer(Some(owner), LEAVE_TIMER);
                let _ = GetCursorPos(&mut pt);
                let pt = menulook::on_way(pt).unwrap_or(pt);
                if let Some(m) = LEAVING.get().filter(|_| menulook::off_row(pt).is_some()) {
                    // The menu gets the move that was held back, and all that follow.
                    LEAVING.set(Some(MSG { message: WM_NULL, ..m }));
                    let _ = PostMessageW(Some(m.hwnd), WM_MOUSEMOVE, m.wParam, m.lParam);
                } else if LEAVING.take().is_some() && TRACKING.get() && strayed(owner, pt) {
                    SWITCHING.set(true);
                    let _ = EndMenu();
                }
            }
            Some(LRESULT(0))
        }
        WM_TIMER if wp.0 == REPAINT_TIMER => {
            REPAINT.set(false);
            // SAFETY: our own timer; enumerating this thread's windows, the callback only invalidates menu windows.
            unsafe {
                let _ = KillTimer(Some(owner), REPAINT_TIMER);
                let _ = EnumThreadWindows(GetCurrentThreadId(), Some(repaint_menu), LPARAM(0));
            }
            // Items of menus not open now paint with their icon when they open.
            DIRTY.with(|d| d.borrow_mut().clear());
            Some(LRESULT(0))
        }
        _ => None,
    }
}

/// Right-click on a cascade item: an app or a subfolder gets the context menu on top of the cascade.
// shortcut: files in folder cascades get none, and pinned state is unknown here (Pin on a pinned app is a no-op).
fn context_in_cascade(owner: HWND, menu: HMENU, i: i32) -> Option<LRESULT> {
    let target = with_model(|m| {
        if !m.subs.contains_key(&(menu.0 as isize)) {
            return None; // not a cascade menu, e.g. the context menu itself
        }
        // SAFETY: plain queries on a menu handle from the system.
        let (sub, id) = unsafe { (GetSubMenu(menu, i), GetMenuItemID(menu, i)) };
        match m.subs.get(&(sub.0 as isize)) {
            Some((Node::Dir(p), _)) => Some(ContextTarget::Folder { path: p.clone(), pinned: false, exists: true, up: false, down: false }),
            Some(_) => None,
            None => match m.cmds.get((id as usize).wrapping_sub(1)) {
                Some(Picked::Launch(a)) => Some(ContextTarget::Program { app: a.clone(), pinned: false, up: false, down: false }),
                _ => None,
            },
        }
    })?;
    let mut pt = POINT::default();
    // SAFETY: valid out pointer.
    unsafe {
        let _ = GetCursorPos(&mut pt);
    }
    if let Some(a) = item_context_menu(owner, pt, &target) {
        with_model(|m| m.picked.replace(Picked::Context(target, a)));
        // SAFETY: closes the cascade this message came from.
        unsafe {
            let _ = EndMenu();
        }
    }
    Some(LRESULT(0))
}

/// The worker delivered `k`: set it on the items waiting for it and repaint open menus.
pub fn icon_ready(k: &Key) {
    if icons::cached(k).is_none() {
        return;
    }
    let mut any = false;
    let owner = with_model(|m| {
        m.slots.retain(|(menu, pos, sk)| {
            if sk != k {
                return true;
            }
            DIRTY.with(|d| d.borrow_mut().push((menu.0 as isize, *pos)));
            any = true;
            false
        });
        Some(m.owner)
    });
    if let Some(owner) = owner.filter(|_| any && !REPAINT.replace(true)) {
        // SAFETY: a timer on our own window.
        unsafe { SetTimer(Some(owner), REPAINT_TIMER, USER_TIMER_MINIMUM, None) };
    }
}

unsafe extern "system" fn repaint_menu(w: HWND, _: LPARAM) -> BOOL {
    let mut c = [0u16; 8];
    // SAFETY: a window of this thread and a bounded buffer.
    unsafe {
        let n = GetClassNameW(w, &mut c) as usize;
        if String::from_utf16_lossy(&c[..n]) != "#32768" {
            return TRUE;
        }
        // Only the changed items: repainting a whole long menu per batch of icons flickers.
        let menu = SendMessageW(w, MN_GETHMENU, None, None).0;
        DIRTY.with(|d| {
            for &(m, pos) in d.borrow().iter().filter(|(m, _)| *m == menu) {
                let mut r = RECT::default();
                if GetMenuItemRect(Some(w), HMENU(m as _), pos, &mut r).is_ok() {
                    let (mut a, mut b) = (POINT { x: r.left, y: r.top }, POINT { x: r.right, y: r.bottom });
                    let _ = (ScreenToClient(w, &mut a), ScreenToClient(w, &mut b));
                    let _ = InvalidateRect(Some(w), Some(&RECT { left: a.x, top: a.y, right: b.x, bottom: b.y }), false);
                }
            }
        });
    }
    TRUE
}

/// Native menus ignore a click on a submenu item; for a folder it opens the folder.
unsafe extern "system" fn filter(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if code == MSGF_MENU as i32 {
        // SAFETY: for WH_MSGFILTER, lp points at the MSG being processed.
        let msg = unsafe { &*(lp.0 as *const MSG) };
        if menulook::mute(msg) {
            return LRESULT(1);
        }
        if msg.message == WM_LBUTTONUP && open_dir_under(msg.pt) {
            return LRESULT(1);
        }
        if msg.message == WM_MOUSEMOVE {
            menulook::pointer_moved(msg.pt);
        }
        if msg.message == WM_MOUSEMOVE {
            // The menu of the tray icon has no panel to stray from.
            let root = with_model(|m| Some((m.owner, m.root)));
            let owner = root.map_or(msg.hwnd, |r| r.0);
            let sub = menulook::off_row(msg.pt);
            let list = sub.or_else(|| root.filter(|_| strayed(owner, msg.pt)).map(|r| menu_rect(r.1)));
            if list.is_none() {
                LEAVING.set(None);
            }
            // Measured from the last start, not the last move: single steps of a slow hand point anywhere.
            let pt = menulook::hand(msg.pt);
            if list.is_some_and(|r| LEAVING.get().is_none_or(|from| towards(from.pt, pt, r))) {
                LEAVING.set(Some(MSG { pt, ..*msg }));
                // SAFETY: a timer on our own window.
                unsafe { SetTimer(Some(owner), LEAVE_TIMER, LEAVE_MS, None) };
            }
            // Held back: the menu would go to the row under the pointer, at once if Windows has no delay set.
            if sub.is_some() && LEAVING.get().is_some_and(|m| m.message != WM_NULL && m.pt == pt) {
                return LRESULT(1);
            }
        }
    }
    // SAFETY: forwarding the hook chain.
    unsafe { CallNextHookEx(None, code, wp, lp) }
}

fn open_dir_under(pt: POINT) -> bool {
    // SAFETY: only windows of this thread (our menu windows) receive MN_GETHMENU.
    let dir = unsafe {
        let w = WindowFromPoint(pt);
        if GetWindowThreadProcessId(w, None) != GetCurrentThreadId() {
            return false;
        }
        let menu = HMENU(SendMessageW(w, MN_GETHMENU, None, None).0 as _);
        if menu.is_invalid() {
            return false;
        }
        let i = MenuItemFromPoint(None, menu, pt);
        if i < 0 {
            return false;
        }
        let sub = GetSubMenu(menu, i);
        with_model(|m| match m.subs.get(&(sub.0 as isize)) {
            Some((Node::Dir(p), _)) => Some(p.clone()),
            _ => None,
        })
    };
    let Some(dir) = dir else { return false };
    with_model(|m| m.picked.replace(Picked::Open(dir)));
    // SAFETY: closes the cascade being tracked.
    unsafe {
        let _ = EndMenu();
    }
    true
}

/// The item context menu at `at` (screen px). Hidden: file location and admin for packaged apps, admin for all but .exe and .lnk.
pub fn item_context_menu(owner: HWND, at: POINT, target: &ContextTarget) -> Option<ContextAction> {
    use ContextAction::*;
    let mut items = Vec::new();
    let (pinned, up, down) = match target {
        ContextTarget::Program { app, pinned, up, down } => {
            items.push((NewWindow, s::NEW_WINDOW.get(), "\u{E78B}", true));
            if let Launch::Link(p) = &app.launch {
                items.push((OpenLocation, s::OPEN_LOCATION.get(), "\u{E838}", true));
                if pins::classify(p, false).is_some() {
                    items.push((RunAsAdmin, s::RUN_AS_ADMIN.get(), "\u{E7EF}", true));
                }
            }
            (*pinned, *up, *down)
        }
        ContextTarget::Folder { pinned, exists, up, down, .. } => {
            items.push((Open, s::OPEN.get(), "\u{E8E5}", *exists));
            (*pinned, *up, *down)
        }
    };
    items.push(if pinned { (Unpin, s::UNPIN.get(), "\u{E77A}", true) } else { (Pin, s::PIN.get(), "\u{E718}", true) });
    if pinned {
        items.push((MoveUp, s::MOVE_UP.get(), "\u{E74A}", up));
        items.push((MoveDown, s::MOVE_DOWN.get(), "\u{E74B}", down));
    }
    let shown = items.iter().map(|&(_, label, glyph, on)| Item { label: label.into(), glyph: Some(glyph), grayed: !on, ..Default::default() }).collect();
    popup(owner, shown, TPM_LEFTALIGN, at).map(|n| items[n].0)
}

/// Appends `items` with their submenus. `n` counts the lines in the order they are read, without those that open a submenu.
fn append(menu: HMENU, items: Vec<Item>, n: &mut usize) {
    for mut item in items {
        let sub = std::mem::take(&mut item.sub);
        if sub.is_empty() {
            *n += 1;
            menulook::add(menu, *n, None, item);
            continue;
        }
        // SAFETY: a menu of ours; the parent owns and destroys it, unless it was not taken.
        unsafe {
            let Ok(h) = CreatePopupMenu() else { continue };
            append(h, sub, n);
            if !menulook::add(menu, 0, Some(h), item) {
                let _ = DestroyMenu(h);
            }
        }
    }
}

/// Clicks from while nothing was seen must not choose a line of the menu that comes now, "Exit" among them.
fn forget_clicks() {
    let mut m = MSG::default();
    // SAFETY: takes messages of this thread out of its queue.
    while unsafe { PeekMessageW(&mut m, None, WM_LBUTTONDOWN, WM_MBUTTONDBLCLK, PM_REMOVE) }.as_bool() {}
}

/// A popup menu at `at` (screen px), also on top of an open cascade; the index of the chosen one, counted as in `append`.
pub fn popup(owner: HWND, items: Vec<Item>, align: TRACK_POPUP_MENU_FLAGS, at: POINT) -> Option<usize> {
    track(owner, items.clone(), align, at).unwrap_or_else(|| {
        forget_clicks();
        // This time as "Living light".
        water::dry();
        let n = track(owner, items, align, at).flatten();
        water::close();
        n
    })
}

/// `None`: the glass of the look "Aquarium" could not be drawn, and nothing was seen.
fn track(owner: HWND, items: Vec<Item>, align: TRACK_POPUP_MENU_FLAGS, at: POINT) -> Option<Option<usize>> {
    let nested = TRACKING.get();
    let Some(_dressed) = menulook::dress(at) else { return Some(None) };
    // SAFETY: a menu we own, destroyed before return, and a hook of this thread, released with it.
    let cmd = unsafe {
        let Ok(menu) = CreatePopupMenu() else { return Some(None) };
        append(menu, items, &mut 0);
        let flags = TPM_RETURNCMD | TPM_NOANIMATION | TPM_RIGHTBUTTON | align | if nested { TPM_RECURSE } else { Default::default() };
        hooks::set_popup_open(true);
        // A cascade beneath has its own.
        let hook = if menulook::wet() && !nested { SetWindowsHookExW(WH_MSGFILTER, Some(filter), None, GetCurrentThreadId()).ok() } else { None };
        let cmd = TrackPopupMenuEx(menu, flags.0, at.x, at.y, owner, None).0;
        if let Some(h) = hook {
            let _ = UnhookWindowsHookEx(h);
        }
        hooks::set_popup_open(nested);
        let _ = DestroyMenu(menu);
        cmd
    };
    (!menulook::dried()).then_some((cmd as usize).checked_sub(1))
}

#[cfg(test)]
mod tests {
    use windows::Win32::UI::Input::KeyboardAndMouse::VK_DOWN;

    use super::*;
    use crate::ui::aqua::{Lit, Plate};

    #[test]
    fn a_list_of_the_tray_menu_stays_while_the_pointer_heads_for_it() {
        let _dressed = menulook::dress(POINT::default()).unwrap();
        // SAFETY: a menu of ours that is never shown; the hook is called as Windows does it, with a message that outlives the call.
        unsafe {
            let menu = CreatePopupMenu().unwrap();
            append(menu, vec![Item { label: "Style".into(), sub: vec![Item::default()], ..Default::default() }, Item::default()], &mut 0);
            menulook::pretend_open(menu, RECT { left: 0, top: 0, right: 100, bottom: 60 }, None);
            menulook::pretend_open(GetSubMenu(menu, 0), RECT { left: 110, top: 0, right: 210, bottom: 200 }, Some(RECT { left: 0, top: 0, right: 100, bottom: 30 }));
            let held = |x, y| {
                let m = MSG { message: WM_MOUSEMOVE, pt: POINT { x, y }, ..Default::default() };
                filter(MSGF_MENU as i32, WPARAM(0), LPARAM(&raw const m as isize)).0 == 1
            };
            assert!(!held(40, 15), "on its own line nothing is held back");
            assert!(held(50, 35) && held(80, 50), "over the next line, on the way to the list");
            assert!(!held(60, 55), "back again, away from the list");
            assert!(!held(150, 50), "in the list");
            let _ = DestroyMenu(menu);
        }
    }

    /// Lists inside each other, each from the second line of the one before: line 1 is a folder, 0, 2 and 3 are not.
    fn nested(depth: usize) -> Vec<HMENU> {
        let line = || Item { label: "a".into(), ..Default::default() };
        let items = (0..depth).fold(Vec::new(), |sub, _| vec![line(), Item { sub, ..line() }, line(), line()]);
        // SAFETY: menus of ours that are never shown; they go with the process.
        unsafe {
            let first = CreatePopupMenu().unwrap();
            append(first, items, &mut 0);
            std::iter::successors(Some(first), |&m| Some(GetSubMenu(m, 1)).filter(|s| !s.is_invalid())).collect()
        }
    }

    /// The scene in px: `u` scales, `line` is the place of a line in a list.
    fn u(scale: f32, v: i32) -> i32 {
        (v as f32 * scale).round() as i32
    }

    fn line(at: RECT, scale: f32, n: i32) -> RECT {
        let (ring, h) = (u(scale, 6), u(scale, 32));
        RECT { left: at.left + ring, top: at.top + ring + n * h, right: at.right - ring, bottom: at.top + ring + (n + 1) * h }
    }

    /// What Windows and `filter` make of a message at `x`, `y`: the place it is then about, and whether the menu gets it.
    fn told(message: u32, (x, y): (i32, i32)) -> ((i32, i32), bool) {
        // SAFETY: a plain call. No timer can be set on this window, and none is needed.
        let hwnd = unsafe { GetDesktopWindow() };
        let mut m = MSG { hwnd, message, pt: POINT { x, y }, lParam: LPARAM(((y << 16) | (x & 0xFFFF)) as isize), ..Default::default() };
        menulook::pretend_message(&mut m);
        assert_eq!((m.lParam.0 as i16 as i32, (m.lParam.0 >> 16) as i16 as i32), (m.pt.x, m.pt.y));
        // SAFETY: the hook as Windows calls it, with a message that outlives the call.
        let held = unsafe { filter(MSGF_MENU as i32, WPARAM(0), LPARAM(&raw const m as isize)) }.0 == 1;
        ((m.pt.x, m.pt.y), !held)
    }

    fn screen() -> RECT {
        let mut r = RECT::default();
        // SAFETY: a query into a valid struct.
        unsafe { SystemParametersInfoW(SPI_GETWORKAREA, 0, Some(&raw mut r as *mut c_void), Default::default()).unwrap() };
        r
    }

    fn panel(place: RECT) {
        water::root(Plate { place, corner: Plate::PANEL, field: false, focus: false });
    }

    /// Between `a` and `b`, whichever is on the left, from `top` to `bottom`.
    fn between(a: RECT, b: RECT, (top, bottom): (i32, i32)) -> RECT {
        if a.right <= b.left { RECT { left: a.right, top, right: b.left, bottom } } else { RECT { left: b.right, top, right: a.left, bottom } }
    }

    fn pixels(r: RECT) -> impl Iterator<Item = (i32, i32)> {
        (r.top..r.bottom).flat_map(move |y| (r.left..r.right).map(move |x| (x, y)))
    }

    fn has(r: &RECT, (x, y): (i32, i32)) -> bool {
        (r.left..r.right).contains(&x) && (r.top..r.bottom).contains(&y)
    }

    fn nearest(r: RECT, (x, y): (i32, i32)) -> (i32, i32) {
        (x.clamp(r.left, r.right - 1), y.clamp(r.top, r.bottom - 1))
    }

    /// A list without the ring around its lines.
    fn within(at: RECT, scale: f32) -> RECT {
        let ring = u(scale, 6);
        RECT { left: at.left + ring, top: at.top + ring, right: at.right - ring, bottom: at.bottom - ring }
    }

    #[test]
    fn every_pixel_between_a_row_and_its_list_counts_as_the_row() {
        let work = screen();
        for (scale, on_left) in [1.0, 1.5, 2.0].into_iter().flat_map(|s| [(s, false), (s, true)]) {
            let _dressed = menulook::dress(POINT::default()).unwrap();
            menulook::pretend_glass(scale);
            let px = |v| u(scale, v);
            let left = if on_left { work.right - px(80) } else { work.left };
            let glass = RECT { left, top: work.top + px(20), right: left + px(80), bottom: work.top + px(220) };
            panel(glass);
            // With the 16 units of a row in the right column on both sides.
            let mut row = RECT { left: left + px(16), top: glass.top + px(40), right: glass.right - px(16), bottom: glass.top + px(72) };
            let (mut from, mut way, mut lists) = (glass, Vec::new(), Vec::new());
            for menu in nested(3) {
                let at = menulook::pretend_hung(menu, (px(72), px(140)), row, None);
                assert_eq!(at.left < from.left, on_left, "the scene");
                assert_eq!(between(from, at, (0, 0)).right - between(from, at, (0, 0)).left, px(9), "the scene");
                way.push((between(from, at, (at.top, at.bottom)), row));
                way.push((between(row, at, (row.top, row.bottom)), row));
                lists.push(at);
                (from, row) = (at, line(at, scale, 1));
            }
            let all = RECT { left: glass.left.min(from.left) - 5, top: glass.top - 5, right: glass.right.max(from.right) + 5, bottom: from.bottom.max(glass.bottom) + 5 };
            for p in pixels(all) {
                // Moving onto it and resting there, which Windows reports again.
                match way.iter().find(|(r, _)| has(r, p)) {
                    Some(&(_, row)) => {
                        assert_eq!([told(WM_MOUSEMOVE, p), told(WM_MOUSEMOVE, p)], [(nearest(row, p), true); 2], "{scale} {on_left} {p:?}");
                        assert!(LEAVING.get().is_none(), "nothing is going to close {p:?}");
                    }
                    // In a list as always, a ring's width inside of it; elsewhere where it is.
                    None => assert_eq!(told(WM_MOUSEMOVE, p).0, lists.iter().find(|r| has(r, p)).map_or(p, |&r| nearest(within(r, scale), p)), "{scale} {on_left} {p:?}"),
                }
            }
        }
    }

    /// At 100 %: a panel, whose row is `row`, and three lists to the right of it.
    fn three_lists(third: Option<RECT>) -> (RECT, Vec<HMENU>, Vec<RECT>) {
        menulook::pretend_glass(1.0);
        let work = screen();
        let glass = RECT { left: work.left, top: work.top + 20, right: work.left + 80, bottom: work.top + 220 };
        panel(glass);
        let row = RECT { left: glass.left + 16, top: glass.top + 40, right: glass.right - 16, bottom: glass.top + 72 };
        let (menus, mut lists, mut from) = (nested(3), Vec::new(), row);
        for (&menu, at) in menus.iter().zip([None, None, third]) {
            lists.push(menulook::pretend_hung(menu, (72, 140), from, at));
            from = line(lists[lists.len() - 1], 1.0, 1);
        }
        (row, menus, lists)
    }

    /// On the folder's row Enter is about the folder, not about the line the pointer has come from.
    #[test]
    fn a_list_forgets_its_line_when_the_pointer_leaves_it() {
        let _dressed = menulook::dress(POINT::default()).unwrap();
        let (_, menus, lists) = three_lists(None);
        let (third, row) = (line(lists[2], 1.0, 2), line(lists[1], 1.0, 1));
        let (inside, gap) = ((third.left + 20, third.top + 9), (lists[1].right + 4, row.top + 9));
        // SAFETY: a plain system-class window, menus of ours.
        unsafe {
            let h = CreateWindowExW(Default::default(), w!("STATIC"), None, WS_POPUP, 0, 0, 0, 0, Some(HWND_MESSAGE), None, None, None).unwrap();
            let told = |(x, y): (i32, i32)| {
                let mut m = MSG { hwnd: h, message: WM_MOUSEMOVE, pt: POINT { x, y }, lParam: LPARAM(((y << 16) | (x & 0xFFFF)) as isize), ..Default::default() };
                menulook::pretend_message(&mut m);
                (m.pt.x, m.pt.y)
            };
            let again = || PeekMessageW(&mut MSG::default(), Some(h), WM_MOUSEMOVE, WM_MOUSEMOVE, PM_REMOVE).as_bool();
            let choose = |on: bool| _ = HiliteMenuItem(h, menus[2], 2, MF_BYPOSITION.0 | if on { MF_HILITE.0 } else { 0 });
            for to in [gap, (row.left + 20, row.top + 9)] {
                told(inside);
                choose(true);
                assert!(told(to).0 < -30000 && again(), "first it is nowhere");
                // Also if Windows did not take the line away: no endless round.
                assert_eq!(told(to), nearest(row, to));
                assert!(!again());
                choose(false);
            }
            told(inside);
            assert_eq!((told(gap), again()), (nearest(row, gap), false), "no line was chosen");
            DestroyWindow(h).unwrap();
        }
    }

    #[test]
    fn the_way_over_the_corner_of_another_row_leads_into_the_list() {
        let _dressed = menulook::dress(POINT::default()).unwrap();
        let (_, _, lists) = three_lists(None);
        let (right, row) = (lists[1].right, line(lists[1], 1.0, 1));
        assert!(told(WM_MOUSEMOVE, (right - 14, row.bottom - 16)).1, "on the row itself");
        // The last one lies beside the next row, where Windows is told a place 5 px further left.
        for p in [(right - 9, row.bottom + 2), (right - 2, row.bottom + 20)] {
            assert!(!told(WM_MOUSEMOVE, p).1, "{p:?}");
        }
        let p = (right + 4, row.bottom + 34);
        assert_eq!(told(WM_MOUSEMOVE, p), (nearest(row, p), true));
        LEAVING.set(None);
    }

    #[test]
    fn a_list_on_the_far_side_of_the_panel_leaves_the_other_column_alone() {
        let _dressed = menulook::dress(POINT::default()).unwrap();
        menulook::pretend_glass(1.0);
        let work = screen();
        let glass = RECT { left: work.right - 200, top: work.top + 20, right: work.right, bottom: work.top + 220 };
        panel(glass);
        let (top, bottom) = (glass.top + 40, glass.top + 72);
        let (other, row) = (RECT { left: glass.left + 16, top, right: glass.left + 92, bottom }, RECT { left: glass.left + 108, top, right: glass.right - 16, bottom });
        let at = menulook::pretend_hung(nested(1)[0], (72, 140), row, None);
        assert_eq!(at.right, glass.left - 9, "the scene");
        for p in pixels(RECT { left: at.right, right: row.left, ..at }) {
            let to = if p.0 < glass.left || (top..bottom).contains(&p.1) && p.0 >= other.right { nearest(row, p) } else { p };
            assert_eq!(told(WM_MOUSEMOVE, p), (to, true), "{p:?}");
            assert_eq!(told(WM_LBUTTONDOWN, p), (p, to == p), "{p:?}");
        }
    }

    #[test]
    fn between_two_lists_under_a_third_nothing_beneath_is_reached() {
        let _dressed = menulook::dress(POINT::default()).unwrap();
        // Right of the panel at 80: the first list from 89 to 161, the second from 170. The third, a short one, hangs back over the first
        // and covers the lowest 6 px of the row there whose list the second is.
        let work = screen();
        let over = RECT { left: work.left + 89, top: work.top + 118, right: work.left + 161, bottom: work.top + 178 };
        let (_, _, lists) = three_lists(Some(over));
        let (first, second) = (line(lists[0], 1.0, 1), line(lists[1], 1.0, 1));
        assert_eq!((lists[0].right, lists[1].left, lists[2]), (over.right, over.right + 9, over), "the scene");
        for p in pixels(RECT { left: lists[0].left, top: lists[1].top, right: lists[1].left, bottom: lists[1].bottom }) {
            let (to, _) = told(WM_MOUSEMOVE, p);
            if has(&over, p) {
                assert_eq!(to, nearest(within(over, 1.0), p), "{p:?}");
            } else if p.0 >= over.right && p.1 >= over.top {
                assert_eq!(to, nearest(second, p), "the third goes first {p:?}");
            } else if p.0 >= over.right {
                assert_eq!(to, nearest(first, p), "{p:?}");
            }
            assert!(!has(&over, to) || has(&over, p), "a line of the third is lit from outside {p:?}");
        }
    }

    #[test]
    fn a_click_between_a_row_and_its_list_does_nothing() {
        let _dressed = menulook::dress(POINT::default()).unwrap();
        let (row, _, lists) = three_lists(None);
        let get = |message, p| told(message, p).1;
        let inside = (lists[2].left + 20, lists[2].top + 20);
        let buttons = [(WM_LBUTTONDOWN, WM_LBUTTONUP), (WM_LBUTTONDBLCLK, WM_LBUTTONUP), (WM_RBUTTONDOWN, WM_RBUTTONUP), (WM_RBUTTONDBLCLK, WM_RBUTTONUP), (WM_MBUTTONDOWN, WM_MBUTTONUP)];
        let gaps = [(row, lists[0]), (lists[0], lists[1]), (lists[1], lists[2])].map(|(a, b)| between(a, b, (row.top, row.bottom)));
        let last = RECT { top: lists[2].top, bottom: lists[2].bottom, ..gaps[2] };
        // Beside the panel's row, at its height, and at the full height of the last list.
        for p in pixels(gaps[0]).chain(pixels(last)) {
            for (down, up) in buttons {
                assert!(!get(down, p) && !get(up, p), "{down:#x} {p:?}");
            }
            assert!(!get(WM_MOUSEWHEEL, p) && !get(WM_MOUSEHWHEEL, p), "{p:?}");
        }
        let p = (last.left + 1, last.top + 90);
        assert!(!get(WM_LBUTTONDOWN, p) && !get(WM_LBUTTONUP, inside), "pressed there, let go on a line");
        assert!(get(WM_LBUTTONDOWN, inside) && !get(WM_LBUTTONUP, p), "pressed on a line, let go there");
        for (down, up) in buttons {
            assert!(get(down, inside) && get(up, inside), "afterwards as before");
        }
        // The small menu of the right button lies above: beside the list beneath is a free place like any other.
        // SAFETY: a creation call; the menu goes with the process.
        menulook::pretend_open(unsafe { CreatePopupMenu() }.unwrap(), RECT { left: inside.0, top: inside.1, right: inside.0 + 50, bottom: inside.1 + 50 }, None);
        assert!(get(WM_LBUTTONDOWN, p) && get(WM_LBUTTONUP, p), "it closes that menu");
    }

    #[test]
    fn a_click_between_power_and_its_list_does_nothing() {
        let _dressed = menulook::dress(POINT::default()).unwrap();
        menulook::pretend_glass(1.0);
        let work = screen();
        let place = |left, top, right, bottom| RECT { left: work.left + left, top: work.top + top, right: work.left + right, bottom: work.top + bottom };
        let button = place(104, 304, 196, 336);
        water::root(Plate { place: place(20, 300, 200, 340), corner: Plate::LARGE, field: false, focus: false });
        menulook::above(button);
        // Its lower edge 8 above the plate, its right one level with it.
        let at = menulook::pretend_hung(nested(1)[0], (120, 140), button, None);
        assert_eq!(at, place(80, 152, 200, 292), "the scene");
        for p in pixels(place(60, 292, 220, 304)) {
            let way = p.0 >= at.left && p.0 < at.right;
            assert_eq!([told(WM_LBUTTONDOWN, p).1, told(WM_LBUTTONUP, p).1], [!way; 2], "{p:?}");
            assert_eq!(told(WM_MOUSEMOVE, p), (p, true), "{p:?}");
        }
    }

    #[test]
    fn after_a_key_a_resting_pointer_is_not_heard() {
        let _dressed = menulook::dress(POINT::default()).unwrap();
        let (_, menus, lists) = three_lists(None);
        let light = |menu: HMENU, n: u32, on| {
            let state = MENUITEMINFOW { cbSize: size_of::<MENUITEMINFOW>() as u32, fMask: MIIM_STATE, fState: if on { MFS_HILITE } else { MFS_ENABLED }, ..Default::default() };
            // SAFETY: a menu of ours and a valid struct.
            unsafe { SetMenuItemInfoW(menu, n, true, &state) }.unwrap();
        };
        let lit = |menu: HMENU, n| water::chosen_line() == Some(Lit::Line(menu.0 as u64, n));
        // The capsule lies on what Enter starts: the folder, and on the way back the line Windows still has.
        let p = (lists[1].left - 4, lists[1].bottom - 5);
        light(menus[0], 1, true);
        let on_row = told(WM_MOUSEMOVE, p);
        assert!(on_row.1 && lit(menus[0], 1));
        light(menus[1], 3, true);
        told(WM_MOUSEMOVE, (lists[1].left + 20, lists[1].bottom - 10));
        assert!(told(WM_MOUSEMOVE, p).1 && lit(menus[1], 3));
        // The key closes the list beside which the pointer rests: reported once more, it has not moved for Windows.
        for p in [(lists[2].left - 4, lists[2].bottom - 5), p] {
            let before = told(WM_MOUSEMOVE, p);
            menulook::pretend_message(&mut MSG { message: WM_KEYDOWN, wParam: WPARAM(VK_DOWN.0 as usize), ..Default::default() });
            menulook::pretend_closed();
            assert_eq!(told(WM_MOUSEMOVE, p), before);
            assert!(lit(menus[1], 3), "the key's choice stays");
        }
    }

    #[test]
    fn a_click_from_before_the_tray_menu_was_seen_chooses_nothing() {
        let _dressed = menulook::dress(POINT::default()).unwrap();
        menulook::pretend_glass(1.0);
        water::claim();
        menulook::pretend_open(nested(1)[0], RECT { left: 0, top: 0, right: 72, bottom: 140 }, None);
        let get = |message, time| !menulook::mute(&MSG { message, time, pt: POINT { x: 20, y: 20 }, ..Default::default() });
        assert!(!get(WM_LBUTTONDOWN, 5) && !get(WM_LBUTTONUP, 5), "it is not there yet");
        // The clock of Windows starts again from 0 after 49.7 days.
        for seen in [1000u32, 100, u32::MAX - 10] {
            menulook::pretend_seen(seen);
            let at = |ms: i32| seen.wrapping_add_signed(ms);
            for (down, up) in [(WM_LBUTTONDOWN, WM_LBUTTONUP), (WM_RBUTTONDOWN, WM_RBUTTONUP)] {
                assert!(!get(down, at(-500)) && !get(up, at(-400)), "{seen}");
                assert!(!get(down, at(-50)) && !get(up, at(50)), "let go after it was seen {seen}");
                assert!(get(down, at(100)) && get(up, at(200)), "{seen}");
            }
        }
        water::close();
    }

    /// The glass was waited for in vain, and the same menu comes as "Living light".
    #[test]
    fn clicks_from_before_the_other_look_came_are_forgotten_and_nothing_else_is() {
        // SAFETY: a plain system-class window, messages to it and valid out pointers.
        unsafe {
            let h = CreateWindowExW(Default::default(), w!("STATIC"), None, WS_POPUP, 0, 0, 0, 0, Some(HWND_MESSAGE), None, None, None).unwrap();
            for click in WM_LBUTTONDOWN..=WM_MBUTTONDBLCLK {
                PostMessageW(Some(h), click, WPARAM(0), LPARAM(0)).unwrap();
                PostMessageW(Some(h), WM_KEYDOWN, WPARAM(click as usize), LPARAM(0)).unwrap();
            }
            forget_clicks();
            let mut m = MSG::default();
            let left: Vec<_> = std::iter::from_fn(|| PeekMessageW(&mut m, Some(h), 0, 0, PM_REMOVE).as_bool().then_some((m.message, m.wParam.0 as u32))).collect();
            assert_eq!(left, (WM_LBUTTONDOWN..=WM_MBUTTONDBLCLK).map(|click| (WM_KEYDOWN, click)).collect::<Vec<_>>());
            DestroyWindow(h).unwrap();
        }
    }

    #[test]
    fn a_large_folder_ends_with_the_last_of_its_30_newest_files() {
        let dir = std::env::temp_dir().join(format!("truestart-folder-{}", std::process::id()));
        for (files, first) in [(214, 184), (30, 0)] {
            std::fs::create_dir_all(&dir).unwrap();
            for n in 0..files {
                let file = std::fs::File::create(dir.join(format!("{n:03}.txt"))).unwrap();
                file.set_modified(UNIX_EPOCH + std::time::Duration::from_secs(1_000_000 + n)).unwrap();
            }
            let _dressed = menulook::dress(POINT::default()).unwrap();
            // SAFETY: a menu of ours that is never shown; it goes with the process.
            let menu = unsafe { CreatePopupMenu() }.unwrap();
            let mut m = Model { owner: HWND::default(), root: menu, tree: None, cap: 30, px: 16, subs: HashMap::new(), cmds: Vec::new(), slots: Vec::new(), picked: None };
            m.fill(menu, &Node::Dir(dir.clone()));
            std::fs::remove_dir_all(&dir).unwrap();
            let opens: Vec<_> = m.cmds.iter().map(|c| if let Picked::Open(p) = c { p.strip_prefix(&dir).unwrap().to_string_lossy().into_owned() } else { String::new() }).collect();
            assert_eq!(opens, (first..files).map(|n| format!("{n:03}.txt")).collect::<Vec<_>>());
            // SAFETY: a plain query.
            assert_eq!(unsafe { GetMenuItemCount(Some(menu)) }, 30, "no line and nothing after them");
        }
    }

    #[test]
    fn only_the_way_into_the_cascade_is_towards() {
        let p = |x, y| POINT { x, y };
        let right = RECT { left: 400, top: 100, right: 700, bottom: 900 };
        let left = RECT { left: -300, ..RECT { right: 0, ..right } };
        for (r, from, side) in [(right, 380, 1), (left, 20, -1)] {
            assert!(towards(p(from, 150), p(from + 5 * side, 155), r));
            assert!(towards(p(from, 150), p(from + side, 150), r));
            assert!(!towards(p(from, 150), p(from, 180), r)); // down the rows
            assert!(!towards(p(from, 150), p(from + 3 * side, 180), r)); // with a drift
            assert!(!towards(p(from, 150), p(from - 5 * side, 155), r));
            assert!(!towards(p(from, 880), p(from + 5 * side, 890), r)); // past the lower corner
        }
    }

    #[test]
    fn pin_packaged_round_trips_and_moves() {
        let app = |id: &str| App { id: id.into(), name: id.into(), desc: None, launch: Launch::Packaged(format!("{id}!App")), exe: None };
        let mut c = Config::default();
        let t = |id: &str| ContextTarget::Program { app: app(id), pinned: false, up: false, down: false };
        assert!(apply_pin(&mut c, &t("a"), ContextAction::Pin));
        assert!(apply_pin(&mut c, &t("b"), ContextAction::Pin));
        assert_eq!(c.pinned_programs[0].target, r"shell:AppsFolder\a!App");
        assert_eq!(launch_of(&c.pinned_programs[0].target), app("a").launch);
        assert!(apply_pin(&mut c, &t("b"), ContextAction::MoveUp));
        assert_eq!(c.pinned_programs[0].id, "b");
        assert!(apply_pin(&mut c, &t("a"), ContextAction::Unpin));
        assert_eq!(c.pinned_programs.len(), 1);
        let f = ContextTarget::Folder { path: "C:/Docs".into(), pinned: false, exists: true, up: false, down: false };
        assert!(apply_pin(&mut c, &f, ContextAction::Pin));
        assert!(!apply_pin(&mut c, &f, ContextAction::Pin));
    }
}
