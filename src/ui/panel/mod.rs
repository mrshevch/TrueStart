//! The D2 panel: DWM acrylic popup, Direct2D/DirectWrite drawing, hover, keys, activation.
//! Show path: cloak → ShowWindow → draw → uncloak; the target lives while hidden.

mod activate;
mod bbs;
mod draw;
mod input;
mod lens;
mod scene;

use std::collections::{HashMap, HashSet};
use std::ffi::c_void;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use windows::UI::ViewManagement::UISettings;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct2D::Common::{D2D_SIZE_U, D2D1_COLOR_F};
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::DirectWrite::{DWRITE_FACTORY_TYPE_SHARED, DWriteCreateFactory, IDWriteFactory};
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint, ValidateRect};
use windows::Win32::Graphics::Imaging::{IWICBitmap, IWICImagingFactory};
use windows::Win32::System::SystemInformation::GetTickCount;
use windows::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
use windows::Win32::UI::Accessibility::NotifyWinEvent;
use windows::Win32::UI::Controls::MARGINS;
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, GetDpiForWindow, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::Input::KeyboardAndMouse::SetFocus;
use windows::Win32::UI::Shell::{
    FOLDERID_Desktop, FOLDERID_Documents, FOLDERID_Downloads, FOLDERID_Music, FOLDERID_Pictures, FOLDERID_Videos, IShellItem, SHCreateItemFromParsingName, SIGDN_NORMALDISPLAY,
};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::*;

use self::draw::{Fonts, accent, display_name, load_avatar};
pub(super) use self::scene::rgb;
pub(super) use self::draw::{CORNER, DIM, EDGE, LIT, SMALL, TEXT, WASH};
use super::aqua::Icon;
use super::icons::{self, Key};
use super::light;
use super::layout::{self, Counts, Place, Row, RowKind};
use super::menus;
use super::searchbox::SearchBox;
use super::strings as s;
use super::water;
use crate::catalog::defaults::Handler;
use crate::catalog::{self, Launch, recent};
use crate::config::{self, Render};
use crate::input::hooks;
use crate::search::{EntryKind, Index};
use crate::taskbar::placement::{self, Rect};
use crate::taskbar::{self, TaskbarInfo};
use crate::messages::WM_APP_FOLDERS;
use crate::win::{com_thread, is_network, known_folder, post_box, pwstr_to_string, wide};

#[derive(Default)]
pub struct PanelModel {
    pub pinned: Vec<config::PinnedProgram>,
    pub frequent: Vec<catalog::App>,
    pub folders: Vec<config::PinnedFolder>,
    /// Per pinned folder: display name and whether it exists.
    pub folder_info: Vec<(String, bool)>,
    pub index: Index,
    /// App id → launch target, for activating a search result.
    pub launches: HashMap<String, Launch>,
    /// App id → description, for the second line of the left rows.
    pub descs: HashMap<String, String>,
    /// The user's default browser and text editor; rows are shown only for resolved ones.
    pub browser: Option<Handler>,
    pub editor: Option<Handler>,
}

impl PanelModel {
    /// Whether the right column has a row for the program.
    pub fn on_right(&self, a: &catalog::App) -> bool {
        let starts = |exe: &Path| a.exe.as_ref().is_some_and(|e| e.to_string_lossy().to_lowercase() == exe.to_string_lossy().to_lowercase());
        [EXPLORER_ID, RUN_ID, SNIPPING_ID, TERMINAL_ID].contains(&a.id.as_str())
            || SETTINGS_APP.strip_prefix(r"shell:AppsFolder\") == Some(&a.id)
            || !self.launches.contains_key(TERMINAL_ID) && starts(&powershell())
            || [&self.browser, &self.editor].into_iter().flatten().any(|h| h.app_id.as_ref() == Some(&a.id) || matches!(&h.launch, Launch::Link(exe) if starts(exe)))
    }
}

/// A search result row: what to show and what Enter does.
struct Hit {
    name: String,
    kind: EntryKind,
    id: String,
}

/// A pinned or recent program under the pressed left button. While it moves, the model already holds it at its new place.
#[derive(Clone, Copy)]
struct Drag {
    from: RowKind,
    at: RowKind,
    press_y: f32,
    /// Where its row was at the press: rows move during the drag.
    start: f32,
    /// A release now leaves it where it is.
    keep: bool,
    /// Where its row is drawn; None until the pointer has gone far enough.
    top: Option<f32>,
}

pub struct Panel {
    hwnd: HWND,
    render: Render,
    /// Hardware lost its device twice in a row: use software until the user picks a renderer again.
    hw_failed: bool,
    d2d: ID2D1Factory,
    dw: IDWriteFactory,
    fonts: Fonts,
    /// It wears the look "Aquarium": this window is empty, and the glass above it shows everything.
    wet: bool,
    /// The picture of the user for the glass.
    portrait: Arc<Icon>,
    target: Option<ID2D1HwndRenderTarget>,
    avatar: Option<IWICBitmap>,
    avatar_bmp: Option<ID2D1Bitmap>,
    name: String,
    model: PanelModel,
    rows: Vec<Row>,
    size: (i32, i32),
    /// The search caret: None until the user clicks the field, then its blink phase.
    caret: Option<bool>,
    /// Menu height in px: a fixed share of the work area, as XP sized its menu to the screen.
    menu_h: f32,
    dpi: u32,
    at: Option<TaskbarInfo>,
    hot: Option<usize>,
    /// The row whose list is open, and whether the list stands on its left.
    open: Option<(usize, bool)>,
    /// The row under the last left press; a click counts only if it is released there.
    pressed: Option<usize>,
    drag: Option<Drag>,
    /// This press of Esc ended a drag: its repeats must not close the menu.
    esc_spent: bool,
    accent: D2D1_COLOR_F,
    visible: bool,
    /// When its first picture came, ms of `GetTickCount`.
    born: Option<u32>,
    tracking_leave: bool,
    /// Last real pointer position (screen px): moving or resizing the panel sends a WM_MOUSEMOVE
    /// with the pointer standing still, which must not steal the keyboard selection.
    last_mouse: Option<(i32, i32)>,
    /// Row icons as D2D bitmaps, which belong to the current target, and the colour of their light. The icon cache they are made
    /// from may be emptied meanwhile.
    bitmaps: HashMap<Key, (ID2D1Bitmap, Option<D2D1_COLOR_F>)>,
    wic: Option<IWICImagingFactory>,
    search: SearchBox,
    results: Vec<Hit>,
    explorer_row: String,
    /// Where the pointer has the light, px; None after a key: then it stands at the icon.
    light_x: Option<f32>,
    /// While a list is open, and until the pointer moves again: it is on the panel, on which row, and where the light stands in it.
    /// `hot` is still the row of the list, or the next list would not open.
    ahead: Option<(Option<usize>, f32)>,
    /// The rim while the menu is open, and its bitmaps, which belong to the current target.
    lens: Vec<lens::Part>,
    lens_bmps: Vec<ID2D1Bitmap>,
    settings: Option<UISettings>,
    /// The window that brought the taskbar back, see `taskbar_caller`.
    caller: Option<HWND>,
}

/// Timer id for opening a cascade after the pointer rests on its row.
/// Timer ids share the panel window: 1 is the taskbar tracker's debounce, 3 is menus.rs's repaint.
const CASCADE_TIMER: usize = 2;
/// Blinks the search caret at the system rate once the user clicked the field.
const CARET_TIMER: usize = 5;
/// One shot after start and after each hide: gives the resident memory back to Windows.
const TRIM_TIMER: usize = 6;
const TRIM_AFTER_MS: u32 = 60_000;

/// Its icon shows whether the bin is full, so it is extracted again on every show.
const RECYCLE_BIN: &str = "shell:RecycleBinFolder";
const EXPLORER_ID: &str = "Microsoft.Windows.Explorer";
const RUN_ID: &str = "Microsoft.Windows.Shell.RunDialog";
const SNIPPING_ID: &str = "Microsoft.ScreenSketch_8wekyb3d8bbwe!App";
const TERMINAL_ID: &str = "Microsoft.WindowsTerminal_8wekyb3d8bbwe!App";
const SETTINGS_APP: &str = r"shell:AppsFolder\windows.immersivecontrolpanel_cw5n1h2txyewy!microsoft.windows.immersivecontrolpanel";

/// Stands in the right column where Windows Terminal is not installed.
fn powershell() -> PathBuf {
    (std::env::var("WINDIR").unwrap_or_default() + r"\System32\WindowsPowerShell\v1.0\powershell.exe").into()
}

fn report(what: &str, r: Result<()>) {
    #[cfg(debug_assertions)]
    if let Err(e) = r {
        eprintln!("truestart: {what}: {e}");
    }
    #[cfg(not(debug_assertions))]
    let _ = (what, r);
}

pub(super) fn dwm_set(hwnd: HWND, attr: DWMWINDOWATTRIBUTE, v: i32) -> Result<()> {
    // SAFETY: pointer to a live i32 and its size.
    unsafe { DwmSetWindowAttribute(hwnd, attr, &v as *const i32 as *const c_void, 4) }
}

/// The panel's material on a window: dark acrylic all over, round corners.
pub(super) fn glass(hwnd: HWND) -> Result<()> {
    dwm_set(hwnd, DWMWA_USE_IMMERSIVE_DARK_MODE, 1)?;
    dwm_set(hwnd, DWMWA_SYSTEMBACKDROP_TYPE, DWMSBT_TRANSIENTWINDOW.0)?;
    dwm_set(hwnd, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND.0)?;
    let m = MARGINS { cxLeftWidth: -1, cxRightWidth: -1, cyTopHeight: -1, cyBottomHeight: -1 };
    // SAFETY: a window of this process and a struct that outlives the call.
    unsafe { DwmExtendFrameIntoClientArea(hwnd, &m) }
}

/// Glass, or for the looks "BBS 90s" and "Aquarium" (`wet`) nothing behind what is drawn, square corners and no line around it.
fn material(hwnd: HWND, bbs: bool, wet: bool) -> Result<()> {
    glass(hwnd)?;
    // The glass above has a shadow of its own.
    dwm_set(hwnd, DWMWA_NCRENDERING_POLICY, if wet { DWMNCRP_DISABLED } else { DWMNCRP_USEWINDOWSTYLE }.0)?;
    if bbs || wet {
        dwm_set(hwnd, DWMWA_SYSTEMBACKDROP_TYPE, DWMSBT_NONE.0)?;
        dwm_set(hwnd, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DONOTROUND.0)?;
        dwm_set(hwnd, DWMWA_BORDER_COLOR, DWMWA_COLOR_NONE as i32)?;
    }
    Ok(())
}

/// XP's menu took about 62% of a 1024x768 screen's height; the work area excludes the taskbar.
const MENU_SHARE: f32 = 0.65;

/// The user's standard folders in the menu's own language, others by the last path component. No disk access.
pub fn folder_label(f: &config::PinnedFolder) -> String {
    standard_label(f).unwrap_or_else(|| f.path.file_name().unwrap_or(f.path.as_os_str()).to_string_lossy().into_owned())
}

fn standard_label(f: &config::PinnedFolder) -> Option<String> {
    if f.name.is_some() {
        return f.name.clone();
    }
    let standard = [
        (&FOLDERID_Desktop, s::DESKTOP.get()),
        (&FOLDERID_Documents, s::DOCUMENTS.get()),
        (&FOLDERID_Downloads, s::DOWNLOADS.get()),
        (&FOLDERID_Pictures, s::PICTURES.get()),
        (&FOLDERID_Videos, s::VIDEOS.get()),
        (&FOLDERID_Music, s::MUSIC.get()),
    ];
    let (_, name) = standard.iter().find(|(id, _)| known_folder(id).is_some_and(|p| p.to_string_lossy().to_lowercase() == f.path.to_string_lossy().to_lowercase()))?;
    Some(name.to_string())
}

/// As the panel names it, or as Windows does.
fn shell_label(f: &config::PinnedFolder) -> String {
    standard_label(f).unwrap_or_else(|| {
        // SAFETY: the path outlives the call.
        let item = unsafe { SHCreateItemFromParsingName::<_, _, IShellItem>(PCWSTR(wide(&f.path).as_ptr()), None).and_then(|i| i.GetDisplayName(SIGDN_NORMALDISPLAY)) };
        item.map_or_else(|_| folder_label(f), pwstr_to_string)
    })
}

/// Shell names and existence of the pinned folders, posted as `WM_APP_FOLDERS`, and a new search for their recent files.
/// On workers: a dead share takes 20 s to answer.
pub fn check_folders(ui: HWND, folders: Vec<config::PinnedFolder>) {
    recent::refresh(folders.clone(), shell_label);
    let ui = ui.0 as isize;
    let (network, local): (Vec<_>, Vec<_>) = folders.into_iter().partition(|f| is_network(&f.path));
    // Each share on its own: a dead one must not hold up the others.
    for folders in network.into_iter().map(|f| vec![f]).chain([local]) {
        com_thread(move || {
            let found: Vec<_> = folders.iter().map(|f| (f.path.clone(), (shell_label(f), f.path.is_dir()))).collect();
            let _ = post_box(HWND(ui as _), WM_APP_FOLDERS, found);
        });
    }
}

/// No tracked taskbar: anchor at the bottom-left of the work area of the monitor under the cursor.
fn cursor_info() -> Option<TaskbarInfo> {
    // SAFETY: plain cursor and monitor queries into valid locals.
    unsafe {
        let mut pt = POINT::default();
        GetCursorPos(&mut pt).ok()?;
        let mut mi = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        GetMonitorInfoW(MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST), &mut mi).ok().ok()?;
        let (m, w) = (mi.rcMonitor, mi.rcWork);
        let monitor = Rect { left: m.left, top: m.top, right: m.right, bottom: m.bottom };
        let work = Rect { left: w.left, top: w.top, right: w.right, bottom: w.bottom };
        let taskbar = Rect { top: w.bottom, ..monitor };
        Some(TaskbarInfo { start: Rect { left: w.left, top: w.bottom, right: w.left, bottom: m.bottom }, taskbar, monitor, work, covered: false })
    }
}

/// Explorer lifts the taskbar over a program in full screen when an ordinary window comes in front, but not for the menu: tool windows and
/// topmost ones do not count. So this one of 1 px goes first and stays until the menu closes. Layered without attributes it is never drawn,
/// and `WS_EX_NOACTIVATE` keeps it out of the taskbar.
fn taskbar_caller(at: Rect) -> Result<HWND> {
    // SAFETY: a window of a system class on the UI thread; `hide` destroys it.
    unsafe { CreateWindowExW(WS_EX_LAYERED | WS_EX_NOACTIVATE, w!("Static"), None, WS_POPUP, (at.left + at.right) / 2, (at.top + at.bottom) / 2, 1, 1, None, None, None, None) }
}

fn to_front(h: HWND) {
    // SAFETY: plain window calls on a window of ours.
    unsafe {
        let _ = SetForegroundWindow(h);
        if GetForegroundWindow() != h {
            // Refused by the foreground lock: borrow the foreground thread's input state for one call.
            let fg = GetWindowThreadProcessId(GetForegroundWindow(), None);
            let me = GetCurrentThreadId();
            if fg != 0 && fg != me && AttachThreadInput(fg, me, true).as_bool() {
                let _ = SetForegroundWindow(h);
                let _ = AttachThreadInput(fg, me, false);
            }
        }
    }
}

impl Panel {
    pub fn new(hwnd: HWND, render: Render) -> Result<Panel> {
        let (bbs, wet) = (super::bbs::on(), water::wanted(render));
        water::prepare(hwnd, render);
        material(hwnd, bbs, wet)?;
        // SAFETY: factory creation and window queries on the UI thread.
        let (d2d, dw, dpi, screen_h) = unsafe {
            (
                D2D1CreateFactory::<ID2D1Factory>(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?,
                DWriteCreateFactory::<IDWriteFactory>(DWRITE_FACTORY_TYPE_SHARED)?,
                GetDpiForWindow(hwnd).max(96),
                GetSystemMetrics(SM_CYSCREEN),
            )
        };
        let fonts = Fonts::new(&dw, dpi as f32 / 96.0, bbs)?;
        let avatar = load_avatar();
        let mut p = Panel {
            hwnd,
            wet,
            portrait: Panel::portrait(avatar.as_ref(), accent()),
            render,
            hw_failed: false,
            d2d,
            dw,
            fonts,
            target: None,
            avatar,
            avatar_bmp: None,
            name: display_name(),
            model: PanelModel::default(),
            rows: Vec::new(),
            size: (0, 0),
            menu_h: (screen_h as f32 * MENU_SHARE).round(),
            caret: None,
            dpi,
            at: None,
            hot: None,
            open: None,
            pressed: None,
            drag: None,
            esc_spent: false,
            accent: accent(),
            visible: false,
            born: None,
            tracking_leave: false,
            last_mouse: None,
            bitmaps: HashMap::new(),
            wic: None,
            search: SearchBox::default(),
            results: Vec::new(),
            explorer_row: String::new(),
            light_x: None,
            ahead: None,
            lens: Vec::new(),
            lens_bmps: Vec::new(),
            settings: UISettings::new().ok(),
            caller: None,
        };
        p.relayout();
        p.prime();
        Ok(p)
    }

    pub fn visible(&self) -> bool {
        self.visible
    }

    /// Open as far as the logic goes, with nothing on the screen.
    #[cfg(test)]
    pub fn pretend_visible(&mut self) {
        self.visible = true;
    }

    pub fn toggle(&mut self, at: Option<TaskbarInfo>) {
        if self.visible {
            self.hide();
        } else {
            self.show(at);
        }
    }

    pub fn set_model(&mut self, m: PanelModel) {
        self.end_drag(false);
        // The selected result by its id: the new model may put it on another row.
        let (explorer, id) = match self.hot.map(|i| self.rows[i].kind) {
            Some(RowKind::Explorer) => (true, None),
            Some(RowKind::Result(k)) => (false, Some(self.results[k].id.clone())),
            _ => (false, None),
        };
        self.model = m;
        self.requery();
        let kept = if explorer { Some(self.results.len()) } else { id.and_then(|id| self.results.iter().position(|h| h.id == id)) };
        if let Some(k) = kept {
            self.hot = Some(k + 1); // row 0 is the search field
        }
        if self.visible {
            self.place();
            self.paint();
        } else {
            self.relayout();
        }
    }

    /// New names and existence of the pinned folders. No row moves, so it is safe under a resting pointer.
    pub fn set_folder_info(&mut self, found: &HashMap<PathBuf, (String, bool)>) {
        for (f, info) in self.model.folders.iter().zip(&mut self.model.folder_info) {
            if let Some(i) = found.get(&f.path) {
                info.clone_from(i);
            }
        }
        if self.visible {
            self.paint();
        }
    }

    /// Network folders count as missing until the worker has reached them again: one that died would freeze the menu.
    pub fn doubt_network(&mut self) {
        for (f, info) in self.model.folders.iter().zip(&mut self.model.folder_info) {
            info.1 &= !is_network(&f.path);
        }
    }

    /// Takes in icons that arrived: repaints, or while hidden converts them now to keep the show path lean.
    pub fn refresh(&mut self) {
        // It may be the Recycle Bin's new icon: remake that bitmap from the cache.
        self.bitmaps.retain(|k, _| k.0 != RECYCLE_BIN);
        if self.visible {
            self.paint();
        } else if self.target.is_some() {
            self.sync_icons();
        }
    }

    /// Drops the target and creates `r` at once; choosing Hardware again retries the GPU.
    pub fn set_render(&mut self, r: Render) {
        self.render = r;
        self.hw_failed = false;
        self.drop_target();
        water::prepare(self.hwnd, r);
        // Also while hidden: a GPU target that never drew keeps its memory, 3 MB for each change.
        self.paint();
    }

    fn searching(&self) -> bool {
        !self.search.text().trim().is_empty()
    }

    /// Per keystroke: one index query. The selection starts on the first result.
    fn requery(&mut self) {
        let q = self.search.text().trim();
        self.results = self.model.index.query(q, 10).into_iter().map(|e| Hit { name: e.name.clone(), kind: e.kind, id: e.id.clone() }).collect();
        self.explorer_row = if q.is_empty() { String::new() } else { s::explorer_row(q) };
        self.hot = self.searching().then_some(1);
        self.light_x = None;
        self.ahead = None;
    }

    /// Screen readers take the panel for one control named by its title (shown nowhere): put the selected row there.
    /// shortcut: only the selected row can be read, not the whole list; write a UI Automation provider if that is asked for.
    fn announce(&self) {
        let kind = self.hot.map_or(RowKind::Search, |i| self.rows[i].kind);
        let text = match kind {
            // Their labels are icon glyphs.
            RowKind::Lock => s::LOCK.get().into(),
            RowKind::Sleep => s::SLEEP.get().into(),
            RowKind::PinnedFolder(f) if !self.model.folder_info[f].1 => format!("{} {}", self.label(kind), s::NOT_FOUND.get()),
            k => self.label(k).to_string(),
        };
        // SAFETY: our own window; the string outlives the call.
        unsafe {
            let _ = SetWindowTextW(self.hwnd, PCWSTR(wide(&text).as_ptr()));
            NotifyWinEvent(EVENT_OBJECT_FOCUS, self.hwnd, OBJID_CLIENT.0, CHILDID_SELF as i32);
        }
    }

    fn scale(&self) -> f32 {
        self.dpi as f32 / 96.0
    }

    /// Rows and size for the current model, DPI and height cap. Rows that overflow their band are
    /// dropped. shortcut: no scrolling of the middle band; only a very long pin list overflows (frequent rows go first).
    fn relayout(&mut self) {
        self.end_drag(false);
        self.pressed = None;
        self.lay_out();
    }

    fn lay_out(&mut self) {
        let c = Counts { pinned_programs: self.model.pinned.len(), frequent: self.model.frequent.len(), pinned_folders: self.model.folders.len(), browser: self.model.browser.is_some(), editor: self.model.editor.is_some(), screenshot: self.model.launches.contains_key(SNIPPING_ID) };
        let (w, h, mut rows) = if self.wet { layout::aquarium } else { layout::layout }(&c, self.scale(), self.menu_h);
        let tank = if self.wet { layout::TANK } else { 0.0 };
        if self.searching() {
            let (w, h, rows) = layout::search_layout(self.results.len(), self.scale(), w, h, tank);
            (self.rows, self.size) = (rows, (w.ceil() as i32, h.ceil() as i32));
            return;
        }
        // Both columns end where "All programs" ends; rows past that do not fit.
        let ap = rows.iter().find(|r| r.kind == RowKind::AllPrograms).map_or((h, h), |r| (r.y, r.y + r.h));
        rows.retain(|r| match r.kind {
            RowKind::PinnedProgram(_) | RowKind::Frequent(_) => r.y + r.h <= ap.0 - tank * self.scale() + 0.5,
            RowKind::Recent | RowKind::PinnedFolder(_) | RowKind::Place(_) => r.y + r.h <= ap.1 + 0.5,
            _ => true,
        });
        self.rows = rows;
        self.size = (w.ceil() as i32, h.ceil() as i32);
    }

    /// Picks up the monitor DPI, lays out and moves the window next to the Start button.
    fn place(&mut self) {
        let Some(at) = self.at else { return };
        // SAFETY: plain monitor and window calls on the UI thread.
        unsafe {
            let centre = POINT { x: (at.monitor.left + at.monitor.right) / 2, y: (at.monitor.top + at.monitor.bottom) / 2 };
            let (mut dx, mut dy) = (0, 0);
            if GetDpiForMonitor(MonitorFromPoint(centre, MONITOR_DEFAULTTONEAREST), MDT_EFFECTIVE_DPI, &mut dx, &mut dy).is_ok() && dx != self.dpi && dx >= 96 {
                match Fonts::new(&self.dw, dx as f32 / 96.0, self.fonts.bbs) {
                    Ok(f) => (self.dpi, self.fonts, self.avatar_bmp) = (dx, f, None),
                    Err(e) => report("text format", Err(e)),
                }
            }
            let work_h = (at.work.bottom - at.work.top) as f32;
            self.menu_h = (work_h * MENU_SHARE).max((layout::MIN_H + if self.wet { layout::TANK } else { 0.0 }) * self.scale()).min(work_h).round();
            self.relayout();
            let (w, h) = self.size;
            let (x, y) = placement::place_menu(taskbar::centered(), w, h, at.start, at.taskbar, at.monitor, at.work);
            report("SetWindowPos", SetWindowPos(self.hwnd, Some(HWND_TOPMOST), x, y, w, h, SWP_NOACTIVATE));
            if self.visible {
                hooks::set_panel_rect(self.screen_rect());
            }
            if let Some(t) = &self.target
                && t.Resize(&D2D_SIZE_U { width: w as u32, height: h as u32 }).is_err()
            {
                self.drop_target();
            }
        }
    }

    /// Creates the surfaces once at startup while cloaked, so the first open costs no more than later ones.
    fn prime(&mut self) {
        let _ = dwm_set(self.hwnd, DWMWA_CLOAK, 1);
        // SAFETY: plain window calls on our own window.
        unsafe {
            let _ = SetWindowPos(self.hwnd, None, 0, 0, self.size.0, self.size.1, SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE);
            let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
            self.paint();
            SetTimer(Some(self.hwnd), TRIM_TIMER, TRIM_AFTER_MS, None);
            // The looks without glass of Windows stay ready, as after `hide`.
            if self.fonts.bbs || self.wet {
                return;
            }
            let _ = ShowWindow(self.hwnd, SW_HIDE);
        }
        let _ = dwm_set(self.hwnd, DWMWA_CLOAK, 0);
    }

    /// Puts on the look in use if it is not the one of the last opening. The two looks of glass wear the same. `wet`: the glass of
    /// "Aquarium" can be drawn.
    fn wear(&mut self, wet: bool) {
        let bbs = super::bbs::on();
        if (bbs, wet) == (self.fonts.bbs, self.wet) {
            return;
        }
        if bbs != self.fonts.bbs {
            match Fonts::new(&self.dw, self.scale(), bbs) {
                Ok(f) => self.fonts = f,
                // Without them it stays as it was: the menu has to open.
                Err(e) => return report("text format", Err(e)),
            }
        }
        self.wet = wet;
        if wet {
            self.drop_target();
            // Until the glass is seen the pointer goes through, as when it stands ready.
            let _ = dwm_set(self.hwnd, DWMWA_CLOAK, 1);
        }
        // The other looks open from a hidden window: glass first seen inactive stays grey.
        // SAFETY: plain window call on our own window.
        unsafe {
            let _ = ShowWindow(self.hwnd, SW_HIDE);
        }
        report("material", material(self.hwnd, bbs, wet));
        self.bitmaps.clear();
        self.avatar_bmp = None;
    }

    /// Showing a window takes Windows 8 ms. "BBS 90s" pays them when it closes, while nobody waits: its window stands ready, cloaked.
    /// It has no glass, which would turn grey from this; nor has "Aquarium". Not while the menu of the tray icon is open: this window owns its lists,
    /// and what a cloaked window owns is cloaked too.
    pub fn stand_ready(&self, on: bool) {
        if self.visible || !(self.fonts.bbs || self.wet) {
            return;
        }
        // SAFETY: plain window calls on our own window.
        unsafe {
            if on {
                let _ = dwm_set(self.hwnd, DWMWA_CLOAK, 1);
                let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
            } else {
                let _ = ShowWindow(self.hwnd, SW_HIDE);
                let _ = dwm_set(self.hwnd, DWMWA_CLOAK, 0);
            }
        }
    }

    /// The first frame: draws it and lets the window be seen.
    fn first_frame(&mut self) {
        self.paint();
        // Drawn already: drop the WM_PAINT that ShowWindow queued.
        // SAFETY: plain window call on our own window.
        unsafe {
            let _ = ValidateRect(Some(self.hwnd), None);
        }
        let _ = dwm_set(self.hwnd, DWMWA_CLOAK, 0);
    }

    // No disk, UIA or catalog work here: this is the measured open path.
    fn show(&mut self, at: Option<TaskbarInfo>) {
        hooks::dismiss_host();
        light::refresh();
        self.wear(water::ready());
        if !self.wet {
            water::dry();
        }
        self.at = at.or_else(cursor_info);
        self.accent = accent();
        self.hot = None;
        self.place();
        if self.at.is_some_and(|at| at.covered) {
            self.caller = self.screen_rect().and_then(|r| taskbar_caller(r).ok());
            if let Some(h) = self.caller {
                // SAFETY: plain window call on our own window.
                let _ = unsafe { ShowWindow(h, SW_SHOWNOACTIVATE) };
                to_front(h);
            }
        }
        // An empty window needs no cloak, and each change of it waits for the screen, 7 ms.
        if !self.wet {
            let _ = dwm_set(self.hwnd, DWMWA_CLOAK, 1);
        }
        self.visible = true;
        // Before the first picture nobody sees where it will be: whoever clicks anywhere does not want the menu any more.
        hooks::set_panel_rect(Some(Default::default()));
        // SAFETY: plain window calls on our own window.
        unsafe {
            let _ = ShowWindow(self.hwnd, SW_SHOWNORMAL);
            if self.wet {
                match self.dive() {
                    Ok(()) => {
                        // It is still cloaked, and the pointer would go through.
                        let _ = dwm_set(self.hwnd, DWMWA_CLOAK, 0);
                        water::raise();
                    }
                    // Nothing comes in front of the window the user types into by now.
                    Err(true) => return self.hide(),
                    Err(false) => {
                        // This time as "Living light"; the next opening tries again.
                        self.wear(false);
                        self.place();
                        let _ = dwm_set(self.hwnd, DWMWA_CLOAK, 1);
                        let _ = ShowWindow(self.hwnd, SW_SHOWNORMAL);
                    }
                }
            }
            if !self.wet {
                self.surface();
            }
            self.born = Some(GetTickCount());
        }
        hooks::set_panel_rect(self.screen_rect());
        self.announce();
        // The bin first: `prefetch` may empty the cache, and every icon that arrives remakes the bin's bitmap from it.
        if let Some(k) = self.icon_key(RowKind::Place(Place::RecycleBin)) {
            icons::reload(self.hwnd, k);
        }
        // After the first frame: warm the All programs icons so the cascade opens with them.
        menus::prefetch(self.hwnd);
    }

    /// The first frame of the looks that this window shows itself.
    fn surface(&mut self) {
        // SAFETY: plain window calls on our own window.
        unsafe {
            // Taking the foreground is 5 ms of waiting for Windows. "BBS 90s" has no glass to keep from turning grey: it is seen first.
            if self.fonts.bbs {
                self.first_frame();
            }
            // Foreground before the first visible frame: DWM draws solid grey instead of acrylic for a
            // window first seen inactive, and keeps it grey after activation until the next show.
            to_front(self.hwnd);
            // Detaching can leave us in front with no keyboard focus (seen when the taskbar was in front):
            // keys then come as WM_SYSCHAR and are lost, and a click does not help, the window being active already.
            let _ = SetFocus(Some(self.hwnd));
            // Not earlier: until we have the keyboard, what is typed goes to another window. Nor later: the menu would see itself.
            // With transparency effects off, or in battery saver, there is no glass to look through.
            if light::on() && self.settings.as_ref().is_some_and(|s| s.AdvancedEffectsEnabled().unwrap_or(false)) {
                self.lens = lens::take(self.hwnd, self.scale()).unwrap_or_default();
            }
            // The rim has its own line of light; the grey one Windows draws would lie over it.
            if !self.fonts.bbs {
                let _ = dwm_set(self.hwnd, DWMWA_BORDER_COLOR, if self.lens.is_empty() { DWMWA_COLOR_DEFAULT } else { DWMWA_COLOR_NONE } as i32);
                self.first_frame();
            }
        }
    }

    fn screen_rect(&self) -> Option<Rect> {
        let mut r = RECT::default();
        // SAFETY: valid out pointer, our own window.
        unsafe { GetWindowRect(self.hwnd, &mut r) }.ok()?;
        Some(Rect { left: r.left, top: r.top, right: r.right, bottom: r.bottom })
    }

    pub fn close(&mut self) {
        if self.visible {
            self.hide();
        }
    }

    fn hide(&mut self) {
        water::close();
        hooks::shield(None);
        hooks::set_panel_rect(None);
        self.visible = false;
        self.hot = None;
        self.tracking_leave = false;
        self.light_x = None;
        (self.lens, self.lens_bmps) = Default::default();
        self.caret = None;
        self.search.clear();
        self.requery();
        self.relayout();
        // SAFETY: plain window calls on our own window. The target is kept.
        unsafe {
            let _ = KillTimer(Some(self.hwnd), CASCADE_TIMER);
            let _ = KillTimer(Some(self.hwnd), CARET_TIMER);
            // First: Windows would hand the foreground to it, not to the program before.
            if let Some(h) = self.caller.take() {
                let _ = DestroyWindow(h);
            }
            // Hidden in every look: that hands the foreground back to the program before.
            let _ = ShowWindow(self.hwnd, SW_HIDE);
            self.stand_ready(true);
            SetTimer(Some(self.hwnd), TRIM_TIMER, TRIM_AFTER_MS, None);
        }
        // The render target keeps only the panel's own icons while hidden.
        let keep: HashSet<Key> = self.rows.iter().filter_map(|r| self.icon_key(r.kind)).collect();
        self.bitmaps.retain(|k, _| keep.contains(k));
        icons::drop_queued();
        // A contrast theme may have come or gone.
        water::prepare(self.hwnd, self.render);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_window_that_calls_the_taskbar_is_an_ordinary_one_and_goes_with_the_menu() {
        // SAFETY: plain calls on windows of this thread.
        unsafe {
            let h = CreateWindowExW(WS_EX_TOOLWINDOW, w!("STATIC"), None, WS_POPUP, 0, 0, 0, 0, None, None, None, None).unwrap();
            let mut p = Panel::new(h, Render::Software).unwrap();
            let caller = taskbar_caller(Rect { left: 0, top: 0, right: 10, bottom: 10 }).unwrap();
            // Explorer leaves topmost, tool and owned windows out; an ordinary one without NOACTIVATE gets a button.
            let ex = WINDOW_EX_STYLE(GetWindowLongPtrW(caller, GWL_EXSTYLE) as u32);
            assert!(!ex.contains(WS_EX_TOPMOST) && !ex.contains(WS_EX_TOOLWINDOW) && ex.contains(WS_EX_NOACTIVATE) && ex.contains(WS_EX_LAYERED));
            assert!(GetWindow(caller, GW_OWNER).is_err());
            let mut r = RECT::default();
            GetWindowRect(caller, &mut r).unwrap();
            assert_eq!(r, RECT { left: 5, top: 5, right: 6, bottom: 6 });
            p.caller = Some(caller);
            p.pretend_visible();
            p.close();
            assert!(!IsWindow(Some(caller)).as_bool());
        }
    }
}
