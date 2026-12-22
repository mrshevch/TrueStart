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
use windows::Win32::UI::Controls::{DRAWITEMSTRUCT, MEASUREITEMSTRUCT, ODS_SELECTED, ODT_MENU};
use windows::Win32::UI::HiDpi::{GetDpiForWindow, SystemParametersInfoForDpi};
use windows::Win32::UI::Shell::FOLDERID_Windows;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, PCSTR, PCWSTR, PWSTR, w};

use super::strings as s;
use crate::catalog::{App, Folder, Launch};
use crate::config::{Config, PinnedFolder, PinnedProgram};
use crate::catalog::folders::{self, DirEntry};
use crate::input::hooks;
use crate::ui::icons::{self, Key};
use crate::config::pins::{self, Dir};
use crate::win::known_folder;

pub enum CascadeRoot {
    AllPrograms,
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
    /// Owner-drawn items (itemData = index + 1): native dark menus cannot wrap into columns.
    items: Vec<Item>,
    look: Look,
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
    /// The pointer is on another part of the panel: where it was when LEAVE_TIMER last started.
    static LEAVING: Cell<Option<POINT>> = const { Cell::new(None) };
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
/// A cascade closes this long after the pointer, on other rows, last moved towards it.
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

/// Menu text: `&` would otherwise underline the next letter.
fn text(t: &str) -> Vec<u16> {
    t.replace('&', "&&").encode_utf16().chain(Some(0)).collect()
}

/// One owner-drawn cascade item.
struct Item {
    label: Vec<u16>,
    icon: Option<Key>,
    popup: bool,
    grayed: bool,
    separator: bool,
}

/// Fonts, brushes and metrics of one open cascade chain (dark, XP-style columns).
struct Look {
    font: HFONT,
    bg: HBRUSH,
    hot: HBRUSH,
    /// Item height, px, and the monitor DPI that scales every other size.
    item_h: i32,
    dpi: i32,
    /// Items per column: a longer menu wraps into a new column instead of scrolling.
    per_col: i32,
    /// Widest item, px: a longer name ends with an ellipsis.
    max_w: i32,
}

const BG: COLORREF = COLORREF(0x002C2C2C);
const HOT: COLORREF = COLORREF(0x00454545);
const FG: COLORREF = COLORREF(0x00FFFFFF);
const DIM: COLORREF = COLORREF(0x00888888);

impl Look {
    fn new(owner: HWND) -> Look {
        // SAFETY: plain metric, monitor and GDI creation calls; the objects are deleted in `drop`.
        unsafe {
            let dpi = GetDpiForWindow(owner).max(96);
            let mut ncm = NONCLIENTMETRICSW { cbSize: size_of::<NONCLIENTMETRICSW>() as u32, ..Default::default() };
            let _ = SystemParametersInfoForDpi(SPI_GETNONCLIENTMETRICS.0, ncm.cbSize, Some(&mut ncm as *mut _ as *mut c_void), 0, dpi);
            let mut mi = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
            let u = |n: i32| n * dpi as i32 / 96;
            let found = GetMonitorInfoW(MonitorFromWindow(owner, MONITOR_DEFAULTTONEAREST), &mut mi).as_bool();
            let (work_w, work_h) = if found { (mi.rcWork.right - mi.rcWork.left, mi.rcWork.bottom - mi.rcWork.top) } else { (u(1920), u(1080)) };
            let item_h = u(28);
            Look {
                font: CreateFontIndirectW(&ncm.lfMenuFont),
                bg: CreateSolidBrush(BG),
                hot: CreateSolidBrush(HOT),
                item_h,
                dpi: dpi as i32,
                // Room for the menu border.
                per_col: ((work_h - u(8)) / item_h).max(8),
                max_w: u(480).min(work_w - u(32)),
            }
        }
    }
}

impl Drop for Look {
    fn drop(&mut self) {
        // SAFETY: objects created in `new`, no longer selected anywhere once the menus are destroyed.
        unsafe {
            let _ = DeleteObject(self.font.into());
            let _ = DeleteObject(self.bg.into());
            let _ = DeleteObject(self.hot.into());
        }
    }
}

/// Dark background for a cascade menu (the parts items do not cover).
fn paint_bg(menu: HMENU, bg: HBRUSH) {
    let mi = MENUINFO { cbSize: size_of::<MENUINFO>() as u32, fMask: MIM_BACKGROUND, hbrBack: bg, ..Default::default() };
    // SAFETY: a menu of ours; the brush outlives the menu.
    unsafe {
        let _ = SetMenuInfo(menu, &mi);
    }
}

impl Model {
    /// Appends an owner-drawn item; a full column starts a new one. The label is kept as the item's
    /// string too, for screen readers and letter-key navigation.
    fn add(&mut self, menu: HMENU, id: usize, sub: Option<HMENU>, item: Item) -> bool {
        // SAFETY: a menu of ours; InsertMenuItemW copies the string.
        unsafe {
            let n = GetMenuItemCount(Some(menu));
            let mut f = MFT_OWNERDRAW;
            if n > 0 && n % self.look.per_col == 0 {
                f |= MFT_MENUBREAK;
            }
            if item.separator {
                f |= MFT_SEPARATOR;
            }
            let mut label = text(&String::from_utf16_lossy(&item.label));
            let mii = MENUITEMINFOW {
                cbSize: size_of::<MENUITEMINFOW>() as u32,
                fMask: MIIM_FTYPE | MIIM_STRING | MIIM_DATA | MIIM_ID | MIIM_STATE | if sub.is_some() { MIIM_SUBMENU } else { MENU_ITEM_MASK(0) },
                fType: f,
                fState: if item.grayed { MFS_GRAYED } else { MFS_ENABLED },
                wID: id as u32,
                hSubMenu: sub.unwrap_or_default(),
                dwItemData: self.items.len() + 1,
                dwTypeData: PWSTR(label.as_mut_ptr()),
                ..Default::default()
            };
            self.items.push(item);
            InsertMenuItemW(menu, n as u32, true, &mii).is_ok()
        }
    }

    fn entry(label: &str, icon: Option<Key>) -> Item {
        Item { label: label.encode_utf16().collect(), icon, popup: false, grayed: false, separator: false }
    }

    fn item(&mut self, menu: HMENU, label: &str, p: Picked, icon: Option<String>) {
        self.cmds.push(p);
        let k = self.icon(menu, icon);
        let id = self.cmds.len();
        self.add(menu, id, None, Model::entry(label, k));
    }

    fn submenu(&mut self, menu: HMENU, label: &str, node: Node, icon: Option<String>) {
        // SAFETY: menus of ours; the parent owns and destroys the submenu.
        unsafe {
            let Ok(sub) = CreatePopupMenu() else { return };
            let k = self.icon(menu, icon);
            if !self.add(menu, 0, Some(sub), Item { popup: true, ..Model::entry(label, k) }) {
                let _ = DestroyMenu(sub);
                return;
            }
            paint_bg(sub, self.look.bg);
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
                if l.truncated {
                    self.add(menu, 0, None, Item { separator: true, ..Model::entry("", None) });
                    self.item(menu, s::OPEN_FOLDER.get(), Picked::Open(dir.clone()), None);
                }
            }
        }
        self.empty(menu);
    }

    /// An empty popup is a bare sliver: say it is empty.
    fn empty(&mut self, menu: HMENU) {
        // SAFETY: a menu of ours.
        if unsafe { GetMenuItemCount(Some(menu)) } == 0 {
            self.add(menu, 0, None, Item { grayed: true, ..Model::entry(s::EMPTY.get(), None) });
        }
    }

    fn measure(&self, mis: &mut MEASUREITEMSTRUCT) {
        let Some(it) = self.items.get(mis.itemData.wrapping_sub(1)) else { return };
        let dpi = self.look.dpi;
        let u = |n: i32| n * dpi / 96;
        if it.separator {
            mis.itemHeight = (u(9)) as u32;
            return;
        }
        let mut sz = SIZE::default();
        // SAFETY: a screen DC released below; our font.
        unsafe {
            let dc = GetDC(None);
            let old = SelectObject(dc, self.look.font.into());
            let _ = GetTextExtentPoint32W(dc, &it.label, &mut sz);
            SelectObject(dc, old);
            ReleaseDC(None, dc);
        }
        // pad | icon | gap | text | gap | arrow | pad
        mis.itemWidth = (u(8) + self.px as i32 + u(10) + sz.cx + u(16) + u(12)).min(self.look.max_w) as u32;
        mis.itemHeight = self.look.item_h as u32;
    }

    fn draw(&self, dis: &DRAWITEMSTRUCT) {
        let Some(it) = self.items.get(dis.itemData.wrapping_sub(1)) else { return };
        let dpi = self.look.dpi;
        let u = |n: i32| n * dpi / 96;
        let (r, dc) = (dis.rcItem, dis.hDC);
        let selected = dis.itemState.0 & ODS_SELECTED.0 != 0 && !it.grayed;
        // SAFETY: the DC and rectangle the menu gave us for this item; GDI objects are restored.
        unsafe {
            FillRect(dc, &r, if selected { self.look.hot } else { self.look.bg });
            if it.separator {
                let y = (r.top + r.bottom) / 2;
                let line = RECT { left: r.left + u(8), top: y, right: r.right - u(8), bottom: y + u(1).max(1) };
                FillRect(dc, &line, self.look.hot);
                return;
            }
            let px = self.px as i32;
            let ix = r.left + u(8);
            if let Some(h) = it.icon.as_ref().and_then(icons::cached) {
                let mem = CreateCompatibleDC(Some(dc));
                let old = SelectObject(mem, h.into());
                let bf = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8 };
                let _ = AlphaBlend(dc, ix, (r.top + r.bottom - px) / 2, px, px, mem, 0, 0, px, px, bf);
                SelectObject(mem, old);
                let _ = DeleteDC(mem);
            }
            SetBkMode(dc, TRANSPARENT);
            SetTextColor(dc, if it.grayed { DIM } else { FG });
            let old = SelectObject(dc, self.look.font.into());
            let mut tr = RECT { left: ix + px + u(10), right: r.right - u(28), ..r };
            let mut label = it.label.clone();
            DrawTextW(dc, &mut label, &mut tr, DT_SINGLELINE | DT_VCENTER | DT_LEFT | DT_END_ELLIPSIS | DT_NOPREFIX);
            if it.popup {
                let mut ar = RECT { left: r.right - u(22), right: r.right - u(8), ..r };
                let mut arrow: Vec<u16> = "\u{203A}".encode_utf16().collect();
                DrawTextW(dc, &mut arrow, &mut ar, DT_SINGLELINE | DT_VCENTER | DT_RIGHT | DT_NOPREFIX);
                // The menu draws its own (light) submenu arrow after us; keep it off this item.
                let _ = ExcludeClipRect(dc, r.left, r.top, r.right, r.bottom);
            }
            SelectObject(dc, old);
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
    let px = 16 * unsafe { GetDpiForWindow(owner) }.max(96) / 96;
    CATALOG.with(|c| {
        let c = c.borrow();
        let apps = c.iter().flat_map(|t| &t.apps).map(|a| launch_target(&a.launch));
        for n in folder_icon().into_iter().chain(apps) {
            icons::request(owner, (n, px), true);
        }
    })
}

/// Shows the cascade at `at` (screen px) and returns what was chosen. Submenus fill as they open.
pub fn open_cascade(owner: HWND, at: POINT, anchor: RECT, root: CascadeRoot) -> Option<Picked> {
    ANCHOR.set(anchor);
    // SAFETY: menu, hook and tracking calls on the UI thread that owns `owner`; all are undone below.
    unsafe {
        let menu = CreatePopupMenu().ok()?;
        let node = match root {
            CascadeRoot::AllPrograms => Node::Catalog(Vec::new()),
            CascadeRoot::Folder(p) => Node::Dir(p),
        };
        let mut m = Model {
            owner,
            root: menu,
            tree: CATALOG.with(|c| c.borrow().clone()),
            cap: CAP.get(),
            px: 16 * GetDpiForWindow(owner).max(96) / 96,
            items: Vec::new(),
            look: Look::new(owner),
            subs: HashMap::new(),
            cmds: Vec::new(),
            slots: Vec::new(),
            picked: None,
        };
        // The root fills on its own WM_INITMENUPOPUP, like every submenu.
        m.subs.insert(menu.0 as isize, (node, false));
        paint_bg(menu, m.look.bg);
        MENU.with(|x| *x.borrow_mut() = Some(m));
        let hook = SetWindowsHookExW(WH_MSGFILTER, Some(filter), None, GetCurrentThreadId()).ok();
        TRACKING.set(true);
        icons::hold(true);
        hooks::set_popup_open(true);
        let cmd = TrackPopupMenuEx(menu, (TPM_RETURNCMD | TPM_LEFTALIGN | TPM_TOPALIGN).0, at.x, at.y, owner, None).0;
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
        // Owner-drawn items get no built-in letter navigation: select the next item starting with the letter.
        WM_MENUCHAR => with_model(|m| {
            let menu = HMENU(lp.0 as _);
            let ch = char::from_u32((wp.0 & 0xFFFF) as u32)?.to_lowercase().next()?;
            m.subs.contains_key(&(menu.0 as isize)).then_some(())?;
            // SAFETY: plain queries on a menu of ours.
            let n = unsafe { GetMenuItemCount(Some(menu)) };
            let cur = (0..n).find(|&i| unsafe { GetMenuState(menu, i as u32, MF_BYPOSITION) } & MF_HILITE.0 != 0).unwrap_or(-1);
            let hit = (1..=n).map(|k| (cur + k).rem_euclid(n)).find(|&i| {
                let mut mii = MENUITEMINFOW { cbSize: size_of::<MENUITEMINFOW>() as u32, fMask: MIIM_DATA, ..Default::default() };
                // SAFETY: a menu of ours and a struct that outlives the call.
                unsafe { GetMenuItemInfoW(menu, i as u32, true, &mut mii) }.is_ok()
                    && m.items.get(mii.dwItemData.wrapping_sub(1)).is_some_and(|it| {
                        !it.separator && String::from_utf16_lossy(&it.label).chars().next().and_then(|c| c.to_lowercase().next()) == Some(ch)
                    })
            })?;
            Some(LRESULT(((MNC_SELECT as isize) << 16) | hit as isize))
        }),
        // SAFETY (both): for ODT_MENU, lParam points at the struct the menu passes for this item.
        WM_MEASUREITEM if unsafe { (*(lp.0 as *const MEASUREITEMSTRUCT)).CtlType } == ODT_MENU => with_model(|m| {
            m.measure(unsafe { &mut *(lp.0 as *mut MEASUREITEMSTRUCT) });
            Some(LRESULT(1))
        }),
        WM_DRAWITEM if unsafe { (*(lp.0 as *const DRAWITEMSTRUCT)).CtlType } == ODT_MENU => with_model(|m| {
            m.draw(unsafe { &*(lp.0 as *const DRAWITEMSTRUCT) });
            Some(LRESULT(1))
        }),
        WM_TIMER if wp.0 == LEAVE_TIMER => {
            let mut pt = POINT::default();
            // SAFETY: our own timer; valid out pointer; EndMenu closes the cascade being tracked.
            unsafe {
                let _ = KillTimer(Some(owner), LEAVE_TIMER);
                let _ = GetCursorPos(&mut pt);
                if LEAVING.take().is_some() && TRACKING.get() && strayed(owner, pt) {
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
        if msg.message == WM_LBUTTONUP && open_dir_under(msg.pt) {
            return LRESULT(1);
        }
        if msg.message == WM_MOUSEMOVE
            && let Some((owner, root)) = with_model(|m| Some((m.owner, m.root)))
        {
            if !strayed(owner, msg.pt) {
                LEAVING.set(None);
            // Measured from the last start, not the last move: single steps of a slow hand point anywhere.
            } else if LEAVING.get().is_none_or(|from| towards(from, msg.pt, menu_rect(root))) {
                LEAVING.set(Some(msg.pt));
                // SAFETY: a timer on our own window.
                unsafe { SetTimer(Some(owner), LEAVE_TIMER, LEAVE_MS, None) };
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
            items.push((NewWindow, s::NEW_WINDOW.get(), true));
            if let Launch::Link(p) = &app.launch {
                items.push((OpenLocation, s::OPEN_LOCATION.get(), true));
                if pins::classify(p, false).is_some() {
                    items.push((RunAsAdmin, s::RUN_AS_ADMIN.get(), true));
                }
            }
            (*pinned, *up, *down)
        }
        ContextTarget::Folder { pinned, exists, up, down, .. } => {
            items.push((Open, s::OPEN.get(), *exists));
            (*pinned, *up, *down)
        }
    };
    items.push(if pinned { (Unpin, s::UNPIN.get(), true) } else { (Pin, s::PIN.get(), true) });
    if pinned {
        items.push((MoveUp, s::MOVE_UP.get(), up));
        items.push((MoveDown, s::MOVE_DOWN.get(), down));
    }
    let labels: Vec<_> = items.iter().map(|&(_, label, on)| (label, on)).collect();
    popup(owner, &labels, TPM_LEFTALIGN, at).map(|n| items[n].0)
}

/// A flat popup menu of (label, enabled) items at `at` (screen px), also on top of an open cascade; the index of the chosen one.
pub fn popup(owner: HWND, items: &[(&str, bool)], align: TRACK_POPUP_MENU_FLAGS, at: POINT) -> Option<usize> {
    let nested = TRACKING.get();
    // SAFETY: a menu we own, destroyed before return; AppendMenuW copies the strings.
    let cmd = unsafe {
        let menu = CreatePopupMenu().ok()?;
        for (n, (label, on)) in items.iter().enumerate() {
            let flags = if *on { MF_STRING } else { MF_STRING | MF_GRAYED };
            let _ = AppendMenuW(menu, flags, n + 1, PCWSTR(text(label).as_ptr()));
        }
        let flags = TPM_RETURNCMD | TPM_RIGHTBUTTON | align | if nested { TPM_RECURSE } else { Default::default() };
        hooks::set_popup_open(true);
        let cmd = TrackPopupMenuEx(menu, flags.0, at.x, at.y, owner, None).0;
        hooks::set_popup_open(nested);
        let _ = DestroyMenu(menu);
        cmd
    };
    (cmd as usize).checked_sub(1).filter(|&n| n < items.len())
}

#[cfg(test)]
mod tests {
    use super::*;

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
        let app = |id: &str| App { id: id.into(), name: id.into(), desc: None, launch: Launch::Packaged(format!("{id}!App")) };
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
