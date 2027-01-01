//! The look of every popup menu: the system's own menus with the panel's acrylic, corners, font and colours.

use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use std::time::Instant;

use windows::Foundation::Numerics::Vector2;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::Graphics::Dwm::{DwmExtendFrameIntoClientArea, DWMWA_BORDER_COLOR, DWMNCRP_DISABLED, DWMWA_COLOR_NONE, DWMWA_NCRENDERING_POLICY, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DONOTROUND};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Controls::{DRAWITEMSTRUCT, MEASUREITEMSTRUCT, ODS_CHECKED, ODS_SELECTED, MARGINS};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::Input::KeyboardAndMouse::{VIRTUAL_KEY, VK_CONTROL, VK_SHIFT};
use windows::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{Interface, PCWSTR, PWSTR, Result, w};

use super::icons::{self, Key};
use super::{bbs, light, water};
use super::panel::{CORNER, DIM, EDGE, LIT, SMALL, TEXT, WASH, dwm_set};
use super::sheet::{self, Sheet};
use super::strings as s;

#[path = "menubbs.rs"]
mod menubbs;
#[path = "menuaqua.rs"]
mod menuaqua;
pub use menuaqua::{above, dried, mute, on_way, wet};
#[cfg(test)]
pub use menuaqua::{pretend_closed, pretend_glass, pretend_hung, pretend_seen};

/// One menu item.
#[derive(Clone, Default)]
pub struct Item {
    pub label: String,
    /// Dimmed at the right end: the folder of a recent file.
    pub note: String,
    /// A line of text alone in its list, with no room for an icon or an arrow.
    pub bare: bool,
    pub icon: Option<Key>,
    /// In a small menu: its line icon, or "" for text alone. The rows are as high as those of Power.
    pub glyph: Option<&'static str>,
    pub grayed: bool,
    pub checked: bool,
    pub separator: bool,
    /// A submenu, if not empty: `menus::popup` builds it.
    pub sub: Vec<Item>,
    /// A row of the power list.
    pub power: Option<PowerRow>,
}

#[derive(Clone, Copy)]
pub enum PowerRow {
    /// A glyph of the icon font and the colour of the highlight.
    Action(&'static str, D2D1_COLOR_F),
    /// The button itself, which the list covers; its label is for screen readers only.
    Button,
}

struct PowerList {
    /// The menu window, screen px, and the heights of its rows: the actions and, at the bottom, the button.
    at: RECT,
    row_h: i32,
    button_h: i32,
    /// With larger text the list is wider than the button.
    button_w: i32,
    /// The button's text and arrow, which do not follow the text size of Windows.
    font: IDWriteTextFormat,
    arrow: IDWriteTextFormat,
}

/// Where the text of a power row begins, as on the button, and the least room after it.
const POWER_TEXT: f32 = 36.0;
const POWER_END: f32 = 7.0;
/// White over the button's row in the simple look, at rest and selected: it alone divides the row from the others.
const BUTTON: (f32, f32) = (0.22, 0.30);

/// The rows of a list, as high as the folders in the panel. Those of small menus have 36 px, like Power.
const ROW: f32 = 32.0;

/// The space before a note, and the most a note takes.
const NOTE_GAP: f32 = 24.0;
const NOTE: f32 = 160.0;

struct Row {
    item: Item,
    /// Its menu and place there, and the submenu it opens.
    menu: HMENU,
    pos: u32,
    popup: Option<HMENU>,
    text: IDWriteTextLayout,
    /// The note and the room it takes, with the space before it.
    note: Option<(IDWriteTextLayout, f32)>,
    /// Of the text and the note.
    width: f32,
}

struct Colours {
    bg: D2D1_COLOR_F,
    hot: D2D1_COLOR_F,
    line: D2D1_COLOR_F,
    text: D2D1_COLOR_F,
    hot_text: D2D1_COLOR_F,
    off: D2D1_COLOR_F,
    /// A contrast theme: `off` is readable on `bg` only, so a selected grey item gets a frame instead of the highlight.
    contrast: bool,
}

/// An open menu whose frame, glass and rim are ours.
struct Win {
    hwnd: HWND,
    menu: HMENU,
    /// Screen px.
    at: RECT,
    joint: Option<Joint>,
    sheet: Option<Sheet>,
    /// In the look "Aquarium": what it grows from, since when it is there, and whether a click has to wait until it can be read.
    hangs: Option<super::aqua::From>,
    born: Instant,
    guarded: bool,
}

/// Where a list has grown out of a row, with which it is one shape.
struct Joint {
    /// The list stands on the left of the row.
    left: bool,
    /// The row, screen px, and its place in `Look::rows`; the panel's rows have none.
    row: RECT,
    from: Option<usize>,
    /// In the look "Aquarium": where the glass of the row ends on that side.
    edge: i32,
}

/// The panel row a cascade opens from.
struct Root {
    menu: HMENU,
    row: RECT,
    tell: *mut dyn FnMut(Told) -> bool,
    /// The pointer is on the panel, but not on the row.
    left: bool,
    /// It has heard on which side: that is told once, for the panel paints itself then.
    joined: bool,
}

/// What the panel hears while a list of it is open. It answers whether the pointer has left the row for another place on it.
pub enum Told {
    /// The list has joined the row; true: on its left.
    Joined(bool),
    /// The pointer moved, screen px.
    Pointer(POINT),
}

/// A list of `size` beside `row`: top to top, else bottom to bottom, else at the edge of the screen but still along the
/// whole row. The second value: it stands on the left, tried first with `left_first`. `None`: no room on either side.
fn beside(row: RECT, size: (i32, i32), work: RECT, left_first: bool) -> Option<(RECT, bool)> {
    let fits = |left: bool| if left { row.left - size.0 >= work.left } else { row.right + size.0 <= work.right };
    let left = [left_first, !left_first].into_iter().find(|&l| fits(l))?;
    let y = if row.top + size.1 <= work.bottom {
        row.top
    } else if row.bottom - size.1 >= work.top {
        row.bottom - size.1
    } else {
        (work.bottom - size.1).max(row.bottom - size.1).min(row.top)
    };
    let x = if left { row.left - size.0 } else { row.right };
    Some((RECT { left: x, top: y, right: x + size.0, bottom: y + size.1 }, left))
}

/// What is left of `from..to` without `gaps`.
fn pieces(from: i32, to: i32, gaps: &[(i32, i32)]) -> Vec<(i32, i32)> {
    let mut left = vec![(from, to)];
    for &(a, b) in gaps {
        left = left.into_iter().flat_map(|(x, y)| [(x, y.min(a)), (x.max(b), y)]).filter(|(x, y)| x < y).collect();
    }
    left
}

/// One buffer for all rows, grown to the largest: the menu's own DC has no alpha to draw on.
/// Direct2D draws into `wic`; drawing straight into a DC costs 0.2 ms more for each row, 12 ms for a long menu.
struct Canvas {
    wic: IWICBitmap,
    target: ID2D1RenderTarget,
    /// The target again, for its blend modes.
    over: ID2D1DeviceContext,
    brush: ID2D1SolidColorBrush,
    mem: HDC,
    dib: HBITMAP,
    bits: *mut u32,
    w: i32,
    h: i32,
}

impl Canvas {
    fn new(d2d: &ID2D1Factory, wic: &IWICImagingFactory, w: i32, h: i32) -> Result<Canvas> {
        let props = D2D1_RENDER_TARGET_PROPERTIES {
            r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
            pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
            dpiX: 96.0,
            dpiY: 96.0,
            ..Default::default()
        };
        // SAFETY: creation calls; the GDI objects are released in `drop`.
        unsafe {
            let wic = wic.CreateBitmap(w as u32, h as u32, &GUID_WICPixelFormat32bppPBGRA, WICBitmapCacheOnLoad)?;
            let target = d2d.CreateWicBitmapRenderTarget(&wic, &props)?;
            target.SetTextAntialiasMode(if in_bbs() { D2D1_TEXT_ANTIALIAS_MODE_ALIASED } else { D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE });
            if in_bbs() {
                target.SetAntialiasMode(D2D1_ANTIALIAS_MODE_ALIASED);
            }
            let brush = target.CreateSolidColorBrush(&grey(1.0, 1.0), None)?;
            let (dib, bits) = bitmap(w, h)?;
            let mem = CreateCompatibleDC(None);
            SelectObject(mem, dib.into());
            Ok(Canvas { wic, over: target.cast()?, target, brush, mem, dib, bits, w, h })
        }
    }

    /// Ends the drawing and brings it into the bitmap for GDI.
    fn finish(&self) -> Result<()> {
        // SAFETY: our own target and bitmap, `w` x `h` pixels of 4 bytes.
        unsafe {
            self.target.EndDraw(None, None)?;
            // GDI must not still be drawing there.
            let _ = GdiFlush();
            let pixels = std::slice::from_raw_parts_mut(self.bits as *mut u8, (self.w * self.h * 4) as usize);
            self.wic.CopyPixels(std::ptr::null(), (self.w * 4) as u32, pixels)
        }
    }
}

impl Drop for Canvas {
    fn drop(&mut self) {
        // SAFETY: our own objects, used by nobody else.
        unsafe {
            let _ = DeleteDC(self.mem);
            let _ = DeleteObject(self.dib.into());
        }
    }
}

struct Look {
    dw: IDWriteFactory,
    font: IDWriteTextFormat,
    small: IDWriteTextFormat,
    d2d: ID2D1Factory,
    wic: IWICImagingFactory,
    canvas: Option<Canvas>,
    colours: Colours,
    /// Background of the parts no item covers.
    bg: HBRUSH,
    /// Monitor scaling, and the same times the text size set in Windows.
    scale: f32,
    text_scale: f32,
    /// Size of the monitor without the taskbar.
    work: (f32, f32),
    /// Items per column: a longer menu wraps into a new column instead of scrolling.
    per_col: i32,
    /// A menu and its widest text, px: a longer name ends with an ellipsis.
    max_text: (HMENU, f32),
    /// Line icons, 16 px, and arrows and check marks, 10 px.
    icon: IDWriteTextFormat,
    mark: IDWriteTextFormat,
    power: Option<PowerList>,
    root: Option<Root>,
    rows: Vec<Row>,
    /// The open menus, the topmost last.
    wins: Vec<Win>,
    hooks: Vec<HHOOK>,
    /// The pointer since its last move, screen px; None after a key: then the light stands at the icon.
    pointer: Option<POINT>,
    /// The look "Aquarium": the menus are empty, the glass above them shows everything. See `menuaqua.rs`.
    wet: bool,
    above: Option<RECT>,
    /// The last place of the pointer, also after a key, as Windows was told; and where it really was.
    rested: Option<POINT>,
    raw: Option<POINT>,
    /// It is between a list and what the list hangs from.
    way: bool,
    /// It has just left the last list, and Windows was told that it is nowhere.
    left: bool,
    /// The press that did not count, whose release must not either.
    muted: bool,
    /// The sheet of a menu without a panel is there, or it could not be drawn.
    poured: bool,
    dried: bool,
    /// Since when that sheet is seen, in the time of `MSG`.
    seen: Option<u32>,
}

thread_local! {
    static LOOK: RefCell<Option<Look>> = const { RefCell::new(None) };
    /// "Simple menus" in the tray menu: opaque and square, as up to 0.2.0.
    static SIMPLE: Cell<bool> = const { Cell::new(false) };
    /// A whole menu window is painting, not one row that has changed.
    static PAINTING: Cell<bool> = const { Cell::new(false) };
}

fn with<R>(f: impl FnOnce(&mut Look) -> Option<R>) -> Option<R> {
    LOOK.with(|l| f(l.try_borrow_mut().ok()?.as_mut()?))
}

pub fn simple() -> bool {
    SIMPLE.get()
}

pub fn set_simple(on: bool) {
    SIMPLE.set(on);
}

/// Are the menus in the look "BBS 90s"? The simple ones are not, nor is anything in a contrast theme.
pub fn in_bbs() -> bool {
    bbs::on() && !simple()
}

/// The size of the icons in a list, px.
pub fn icon_px(dpi: u32) -> u32 {
    (if in_bbs() { 20 } else { 16 }) * dpi / 96
}

/// While it lives, the menus of this thread get the look; a menu on top of another one shares it.
pub struct Dressed {
    outer: bool,
    /// It has the glass for itself, without the panel.
    alone: bool,
}

pub fn dress(at: POINT) -> Option<Dressed> {
    let outer = LOOK.with(|l| l.borrow().is_none());
    if outer {
        light::refresh();
        let dressed = Dressed { outer, alone: !simple() && water::ready() };
        if dressed.alone {
            water::claim();
        }
        let look = Look::new(at).ok()?;
        LOOK.with(|l| *l.borrow_mut() = Some(look));
        return Some(dressed);
    }
    Some(Dressed { outer, alone: false })
}

impl Drop for Dressed {
    fn drop(&mut self) {
        if self.outer {
            LOOK.with(|l| l.borrow_mut().take());
        }
        if self.alone {
            water::close();
        }
    }
}

fn grey(v: f32, a: f32) -> D2D1_COLOR_F {
    D2D1_COLOR_F { r: v, g: v, b: v, a }
}

/// The user's own colours in a contrast theme, else those of the chosen look.
fn colours() -> Colours {
    if light::contrast_theme() {
        let sys = |i| {
            // SAFETY: plain query.
            let c = unsafe { GetSysColor(i) };
            let ch = |shift: u32| (c >> shift & 0xFF) as f32 / 255.0;
            D2D1_COLOR_F { r: ch(0), g: ch(8), b: ch(16), a: 1.0 }
        };
        let text = sys(COLOR_WINDOWTEXT);
        return Colours { bg: sys(COLOR_WINDOW), hot: sys(COLOR_HIGHLIGHT), line: text, text, hot_text: sys(COLOR_HIGHLIGHTTEXT), off: sys(COLOR_GRAYTEXT), contrast: true };
    }
    if wet() {
        return Colours { bg: grey(0.0, 0.0), hot: LIT, line: grey(1.0, 0.12), text: grey(1.0, 1.0), hot_text: grey(1.0, 1.0), off: grey(1.0, 0.5), contrast: false };
    }
    // Before the question for the glass, which would make it.
    if in_bbs() {
        return Colours { bg: bbs::BACK, hot: bbs::LIT, line: bbs::LINE, text: bbs::TEXT, hot_text: bbs::LIT_TEXT, off: bbs::OFF, contrast: false };
    }
    let white = grey(1.0, 1.0);
    if simple() || !sheet::available() {
        let hot = grey(69.0 / 255.0, 1.0);
        return Colours { bg: grey(44.0 / 255.0, 1.0), hot, line: hot, text: white, hot_text: white, off: grey(136.0 / 255.0, 1.0), contrast: false };
    }
    Colours { bg: grey(0.0, WASH), hot: LIT, line: grey(1.0, 0.12), text: white, hot_text: white, off: grey(1.0, 0.5), contrast: false }
}

/// The text size from Settings > Accessibility, 1.0 to 2.25.
fn text_size() -> f32 {
    let (mut v, mut n) = (100u32, 4u32);
    // SAFETY: a DWORD and its size; a missing value leaves the default.
    let _ = unsafe {
        RegGetValueW(HKEY_CURRENT_USER, w!(r"Software\Microsoft\Accessibility"), w!("TextScaleFactor"), RRF_RT_REG_DWORD, None, Some(&mut v as *mut u32 as *mut c_void), Some(&mut n))
    };
    v.clamp(100, 225) as f32 / 100.0
}

/// A 32-bit bitmap to draw on, and its pixels.
fn bitmap(w: i32, h: i32) -> Result<(HBITMAP, *mut u32)> {
    let header = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() };
    let mut bits = std::ptr::null_mut();
    // SAFETY: a valid header and out pointer.
    let b = unsafe { CreateDIBSection(None, &BITMAPINFO { bmiHeader: header, ..Default::default() }, DIB_RGB_COLORS, &mut bits, None, 0) }?;
    Ok((b, bits as *mut u32))
}

/// A brush that also fills the alpha channel, as a solid one cannot.
fn alpha_brush(c: D2D1_COLOR_F) -> Result<HBRUSH> {
    let ch = |v: f32| (v * c.a * 255.0).round() as u32;
    let (b, bits) = bitmap(8, 8)?;
    // SAFETY: 8 x 8 pixels, just created; the brush keeps its own copy.
    unsafe {
        std::slice::from_raw_parts_mut(bits, 64).fill(ch(1.0) << 24 | ch(c.r) << 16 | ch(c.g) << 8 | ch(c.b));
        let brush = CreatePatternBrush(b);
        let _ = DeleteObject(b.into());
        Ok(brush)
    }
}

fn per_col(work_h: f32, scale: f32, text_scale: f32) -> i32 {
    // Room for the menu border.
    (((work_h - 8.0 * scale) / (ROW * text_scale).round()) as i32).max(8)
}

fn max_text(work_w: f32, scale: f32, text_scale: f32) -> f32 {
    (480.0 * text_scale).min(work_w - 100.0 * scale)
}

/// Width of a menu whose texts are cut at `max`. Icon, arrow and spaces, and what Windows adds for its own mark, take 90 px.
fn width(texts: &[f32], per_col: i32, max: f32, scale: f32) -> f32 {
    texts.chunks(per_col as usize).map(|c| c.iter().fold(0.0, |m, &x| f32::max(m, x)).min(max) + 90.0 * scale).sum()
}

/// The widest text, not under 60 px, at which all columns are on the screen.
fn cut(texts: &[f32], per_col: i32, max: f32, scale: f32, work_w: f32) -> f32 {
    let mut max = max;
    while max > 60.0 * scale && width(texts, per_col, max, scale) > work_w {
        max -= 4.0 * scale;
    }
    max
}

fn font(dw: &IDWriteFactory, text_scale: f32) -> Result<IDWriteTextFormat> {
    if in_bbs() {
        return bbs::font(dw, text_scale, DWRITE_TEXT_ALIGNMENT_LEADING);
    }
    if simple() { format(dw, SMALL, 12.0 * text_scale) } else { format(dw, TEXT, 14.0 * text_scale) }
}

fn format(dw: &IDWriteFactory, family: PCWSTR, px: f32) -> Result<IDWriteTextFormat> {
    // SAFETY: creation calls.
    unsafe {
        let font = dw.CreateTextFormat(family, None, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, px, w!(""))?;
        font.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
        font.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
        let trim = DWRITE_TRIMMING { granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER, ..Default::default() };
        font.SetTrimming(&trim, &dw.CreateEllipsisTrimmingSign(&font)?)?;
        Ok(font)
    }
}

/// The icon font of Windows 11.
fn glyphs(dw: &IDWriteFactory, px: f32) -> Result<IDWriteTextFormat> {
    // SAFETY: creation calls.
    unsafe {
        let f = dw.CreateTextFormat(w!("Segoe Fluent Icons"), None, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, px, w!(""))?;
        f.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
        Ok(f)
    }
}

/// The largest text scale up to `text_scale`, but not under `scale`, at which all columns are on the screen: a menu does not
/// scroll sideways. `widths` are those of the texts at `text_scale`.
fn fitting(widths: &[f32], text_scale: f32, scale: f32, work: (f32, f32)) -> f32 {
    // The pixel font has a few sizes only: the rows get lower before the letters get smaller.
    let letter = |t: f32| if in_bbs() { bbs::size(t).cell } else { t };
    let mut t = text_scale;
    while t > scale {
        let texts: Vec<f32> = widths.iter().map(|x| x * letter(t) / letter(text_scale)).collect();
        if width(&texts, per_col(work.1, scale, t), max_text(work.0, scale, t), scale) <= work.0 {
            return t;
        }
        t -= 0.05 * scale;
    }
    scale
}

/// Makes the text smaller where a first menu with these labels would not fit on the screen.
pub fn fit<'a>(labels: impl Iterator<Item = &'a str>) {
    with(|l| {
        if l.text_scale <= l.scale || !l.rows.is_empty() {
            return None;
        }
        let widths: Vec<f32> = labels.filter_map(|s| Some(l.layout(s, &l.font)?.1)).collect();
        let t = fitting(&widths, l.text_scale, l.scale, l.work);
        if t < l.text_scale {
            l.font = font(&l.dw, t).ok()?;
            l.mark = glyphs(&l.dw, 10.0 * t).ok()?;
            l.text_scale = t;
            l.per_col = per_col(l.work.1, l.scale, t);
        }
        Some(())
    });
}

/// The text scale of the power list: smaller, down to 12 px, where the widest text does not fit into `room`. Whoever has set a
/// larger text in Windows keeps it, and the list gets wider than the button.
fn power_scale(widest: f32, room: f32, text_scale: f32, scale: f32) -> f32 {
    if text_scale > scale { text_scale } else { (text_scale * room / widest).clamp(scale * 12.0 / 14.0, text_scale) }
}

/// The next menu is the power list and lies on this button, screen px.
pub fn on_button(b: D2D_RECT_F, items: &[Item]) {
    with(|l| {
        let actions = items.iter().filter(|i| matches!(i.power, Some(PowerRow::Action(..))));
        let widest = actions.filter_map(|i| Some(l.layout(&i.label, &l.font)?.1)).fold(1.0, f32::max);
        let around = (POWER_TEXT + POWER_END) * l.scale;
        // The pixel font has no size in between: that list gets wider.
        let t = if in_bbs() { l.text_scale } else { power_scale(widest, b.right.round() - b.left.round() - around, l.text_scale, l.scale) };
        // The simple look has 12 px already.
        if t < l.text_scale && !simple() {
            l.font = font(&l.dw, t).ok()?;
        }
        // The other looks need no hooks for their colours, but the width has to be corrected in each.
        l.hook();
        let width = (b.right.round() - b.left.round()).max((widest * t / l.text_scale + around).ceil()) as i32;
        let (right, bottom, button_h) = (b.right.round() as i32, b.bottom.round() as i32, (b.bottom.round() - b.top.round()) as i32);
        let row_h = (36.0 * l.text_scale).round() as i32;
        let at = RECT { left: right - width, top: bottom - button_h - row_h * (items.len() as i32 - 1), right, bottom };
        // 14 px in the simple look too, whose own texts have 12: the button does not change.
        let font = font(&l.dw, if simple() { l.scale * 14.0 / 12.0 } else { l.scale }).ok()?;
        let arrow = glyphs(&l.dw, 10.0 * l.scale).ok()?;
        // SAFETY: plain call.
        unsafe { arrow.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_TRAILING).ok()? };
        l.power = Some(PowerList { at, row_h, button_h, button_w: (b.right.round() - b.left.round()) as i32, font, arrow });
        Some(())
    });
}

/// `menu` grows out of the panel's `row`; `tell` hears on which side, unless there is no room for that. It has to live until
/// the menu has closed.
pub fn grow(menu: HMENU, row: RECT, tell: &mut dyn FnMut(Told) -> bool) {
    // SAFETY: only the lifetime changes: it is called while the menu is open.
    let tell = unsafe { std::mem::transmute::<*mut dyn FnMut(Told) -> bool, *mut (dyn FnMut(Told) -> bool + 'static)>(tell) };
    with(|l| {
        l.root = Some(Root { menu, row, tell, left: false, joined: false });
        Some(())
    });
}

/// The light in the panel follows the pointer while a list is open.
pub fn pointer_moved(pt: POINT) {
    if let Some(tell) = with(|l| l.root.as_ref().filter(|_| l.lit()).map(|r| r.tell)) {
        // SAFETY: the caller of `grow` keeps it alive while the menu is open.
        let left = unsafe { (*tell)(Told::Pointer(pt)) };
        with(|l| {
            let root = l.root.as_mut().filter(|r| r.left != left)?;
            root.left = left;
            // Its list closes its rim there, or opens it again.
            let w = l.wins.iter().find(|w| w.joint.as_ref().is_some_and(|j| j.from.is_none()))?;
            let j = w.joint.as_ref()?;
            let x = if j.left { w.at.right - w.at.left - l.pen() } else { 0 };
            // SAFETY: an open menu window of ours.
            unsafe { InvalidateRect(Some(w.hwnd), Some(&RECT { left: x, top: j.row.top - w.at.top, right: x + l.pen(), bottom: j.row.bottom - w.at.top }), false) }.ok().ok()
        });
    }
}

/// Where the hand is while Windows is told `pt`: which way it goes is seen only there.
pub fn hand(pt: POINT) -> POINT {
    with(|l| l.raw.filter(|_| l.wet)).unwrap_or(pt)
}

/// `pt` is in a list, but off the row there whose own list is open: the place of that one.
pub fn off_row(pt: POINT) -> Option<RECT> {
    // SAFETY: plain calls.
    let over = |r: &RECT| unsafe { PtInRect(r, pt) }.as_bool();
    with(|l| {
        let menu = l.wins.iter().rev().find(|w| over(&w.at))?.menu;
        l.wins.iter().find(|w| w.joint.as_ref().is_some_and(|j| j.from.is_some_and(|f| l.rows[f].menu == menu) && !over(&j.row))).map(|w| w.at)
    })
}

impl Look {
    /// Catches the menu windows and the pointer on their edges.
    fn hook(&mut self) {
        if self.hooks.is_empty() {
            // SAFETY: hooks of this thread, released in `drop`.
            unsafe {
                let me = GetCurrentThreadId();
                self.hooks.extend(SetWindowsHookExW(WH_CBT, Some(on_create), None, me).into_iter().chain(SetWindowsHookExW(WH_GETMESSAGE, Some(on_message), None, me)));
            }
        }
    }

    fn glass(&self) -> bool {
        self.colours.bg.a < 1.0
    }

    /// The frame is ours, and a list is one shape with the row it has grown from.
    fn framed(&self) -> bool {
        self.glass() || in_bbs()
    }

    /// Lit edges and coloured light: only over glass.
    fn lit(&self) -> bool {
        self.glass() && light::on()
    }

    /// Width of the rim, px.
    fn pen(&self) -> i32 {
        if self.lit() || in_bbs() { light::pen(self.scale) as i32 } else { 1 }
    }

    /// The rim of a window, brightest at the corner beside its row, else at the top left. `part` of the window is on the canvas.
    fn edge(&self, cv: &Canvas, w: &Win, part: RECT) -> Result<ID2D1LinearGradientBrush> {
        let left = w.joint.as_ref().is_some_and(|j| j.left);
        let low = w.joint.as_ref().is_some_and(|j| j.row.bottom == w.at.bottom && j.row.top != w.at.top);
        let (x, y) = ((w.at.right - w.at.left) as f32, (w.at.bottom - w.at.top) as f32);
        let at = |right: bool, bottom: bool| (if right { x } else { 0.0 } - part.left as f32, if bottom { y } else { 0.0 } - part.top as f32);
        light::line(&cv.target, 1.0, at(left, low), at(!left, !low), &[(0.0, if w.joint.is_some() { light::JOINT } else { 0.5 }), (0.4, 0.19), (1.0, 0.376)])
    }

    /// Radius of the corners, px.
    fn round(&self) -> i32 {
        if self.glass() { (CORNER * self.scale).round() as i32 } else { 0 }
    }

    /// Which corners of a menu are square, from the top left, clockwise.
    fn square(&self, w: &Win) -> [bool; 4] {
        let r = self.round();
        if r == 0 {
            return [true; 4];
        }
        let mut square = [false; 4];
        // The whole side is straight along which a list has grown out of its row.
        if let Some(j) = &w.joint {
            square = if j.left { [false, true, true, false] } else { [true, false, false, true] };
        }
        // And where another one stands at a corner, that one has no curve either.
        for (list, j) in self.children(w) {
            let (top, bottom) = if j.left { (0, 3) } else { (1, 2) };
            square[top] |= list.top < w.at.top + r;
            square[bottom] |= list.bottom > w.at.bottom - r && list.top < w.at.bottom;
        }
        square
    }

    /// The lists that have grown out of the edge of `w`, and how. One from an inner column lies over the next one.
    fn children(&self, w: &Win) -> impl Iterator<Item = (RECT, &Joint)> {
        let (menu, at) = (w.menu, w.at);
        let lists = self.wins.iter().filter_map(|c| Some((c.at, c.joint.as_ref()?)));
        lists.filter(move |(_, j)| self.parent(j) == Some(menu) && if j.left { j.row.left == at.left } else { j.row.right == at.right })
    }

    fn parent(&self, j: &Joint) -> Option<HMENU> {
        Some(self.rows.get(j.from?)?.menu)
    }

    /// Where the left and the right edge of a menu have no rim.
    fn bare(&self, w: &Win) -> [Vec<(i32, i32)>; 2] {
        let mut bare = [Vec::new(), Vec::new()];
        // The rims of both reach the first and the last pixel of the row, so that they meet.
        let p = self.pen();
        let row = |j: &Joint| (j.row.top - w.at.top + p, j.row.bottom - w.at.top - p);
        if let Some(j) = &w.joint {
            bare[j.left as usize].extend((!self.gone(j)).then(|| row(j)));
            if let Some(p) = self.wins.iter().find(|p| self.children(p).any(|(list, _)| list == w.at)) {
                // Along its parent the rim of that one is enough.
                bare[j.left as usize].push((p.at.top - w.at.top, p.at.bottom - w.at.top));
            }
        }
        for (_, j) in self.children(w) {
            bare[!j.left as usize].extend((!self.gone(j)).then(|| row(j)));
        }
        bare
    }

    /// The pointer is beside the row, on what the row belongs to: until Windows closes the list, the two are not one shape.
    fn gone(&self, j: &Joint) -> bool {
        // SAFETY: a plain call.
        let off = |p: POINT| self.under(p).is_some_and(|w| Some(w.menu) == self.parent(j)) && !unsafe { PtInRect(&j.row, p) }.as_bool();
        self.lit() && if j.from.is_some() { self.pointer.is_some_and(off) } else { self.root.as_ref().is_some_and(|r| r.left) }
    }

    /// Brings the glass of a menu in line with its outline, and paints again what lies at a corner that has changed.
    fn corners(&mut self, i: usize) {
        let (square, r) = (self.square(&self.wins[i]), self.round());
        let w = &mut self.wins[i];
        let (x, y) = (w.at.right - w.at.left - r, w.at.bottom - w.at.top - r);
        let Some(sheet) = &mut w.sheet else { return };
        for (n, (x, y)) in [(0, 0), (x, 0), (x, y), (0, y)].into_iter().enumerate() {
            if sheet.square[n] != square[n] {
                // SAFETY: an open menu window of ours.
                let _ = unsafe { InvalidateRect(Some(w.hwnd), Some(&RECT { left: x, top: y, right: x + r, bottom: y + r }), false) };
            }
        }
        sheet.shape(r as f32, square);
    }

    /// The corners and the rim of a menu, on top of what is drawn; `part` of its window is on the canvas.
    /// `edges` are lines across it, in `hue` or like the rim.
    fn rim(&self, cv: &Canvas, win: &Win, part: RECT, edges: &[i32], hue: Option<&ID2D1Brush>) -> Result<()> {
        let p = self.pen();
        let (w, h, r) = (win.at.right - win.at.left, win.at.bottom - win.at.top, self.round());
        let (square, bare) = (self.square(win), self.bare(win));
        let rect = |x0: i32, y0: i32, x1: i32, y1: i32| {
            let (dx, dy) = (part.left as f32, part.top as f32);
            D2D_RECT_F { left: x0 as f32 - dx, top: y0 as f32 - dy, right: x1 as f32 - dx, bottom: y1 as f32 - dy }
        };
        let c = if self.colours.contrast { self.colours.line } else { EDGE };
        let lit = if self.lit() { Some(self.edge(cv, win, part)?) } else { None };
        // SAFETY: drawing calls between BeginDraw and EndDraw.
        unsafe {
            let plain = cv.target.CreateSolidColorBrush(&c, None)?;
            let pen: &ID2D1Brush = lit.as_ref().map_or(&plain, |l| l);
            let whole = rect(0, 0, w, h);
            // Moved outwards by `d`, with the curve moved as well.
            let around = |d: f32| {
                let to = D2D_RECT_F { left: whole.left - d, top: whole.top - d, right: whole.right + d, bottom: whole.bottom + d };
                D2D1_ROUNDED_RECT { rect: to, radiusX: r as f32 + d, radiusY: r as f32 + d }
            };
            let (curve, outside) = (around(-p as f32 / 2.0), around(r as f32 / 2.0));
            for (square, (x, y)) in square.into_iter().zip([(0, 0), (w - r, 0), (w - r, h - r), (0, h - r)]) {
                if !square {
                    cv.target.PushAxisAlignedClip(&rect(x, y, x + r, y + r), D2D1_ANTIALIAS_MODE_ALIASED);
                    // Beyond the curve nothing is left of the row.
                    cv.over.SetPrimitiveBlend(D2D1_PRIMITIVE_BLEND_COPY);
                    cv.brush.SetColor(&grey(0.0, 0.0));
                    cv.target.DrawRoundedRectangle(&outside, &cv.brush, r as f32, None);
                    cv.over.SetPrimitiveBlend(D2D1_PRIMITIVE_BLEND_SOURCE_OVER);
                    cv.target.DrawRoundedRectangle(&curve, pen, p as f32, None);
                    cv.target.PopAxisAlignedClip();
                }
            }
            let end = |i: usize| if square[i] { 0 } else { r };
            for (y, a, b) in [(0, end(0), end(1)), (h - p, end(3), end(2))] {
                cv.target.FillRectangle(&rect(a, y, w - b, y + p), pen);
            }
            // The pixel of a square corner belongs to the lines above.
            let sides = [(end(0), end(3), &bare[0]), (end(1), end(2), &bare[1])].map(|(a, b, bare)| pieces(a.max(p), h - b.max(p), bare));
            for (x, side) in [0, w - p].into_iter().zip(&sides) {
                for &(a, b) in side {
                    cv.target.FillRectangle(&rect(x, a, x + p, b), pen);
                }
            }
            // No pixel twice, or it would be lighter: at both ends of a list the rim is the edge, and a line ends at the rim.
            for &y in edges.iter().filter(|&&y| y > 0 && y < h - p) {
                let [left, right] = sides.each_ref().map(|s| s.iter().any(|&(a, b)| (a..b).contains(&y)) as i32 * p);
                cv.target.FillRectangle(&rect(left, y, w - right, y + p), hue.unwrap_or(pen));
            }
        }
        Ok(())
    }

    /// The row a menu grew from, after a change: its colour, and the corners of its own menu.
    fn repaint_row(&mut self, from: usize) {
        let row = &self.rows[from];
        let (menu, pos) = (row.menu, row.pos);
        let Some(i) = self.wins.iter().position(|w| w.menu == menu) else { return };
        self.corners(i);
        let w = &self.wins[i];
        let mut r = RECT::default();
        // SAFETY: an open menu window of ours.
        unsafe {
            if GetMenuItemRect(Some(w.hwnd), menu, pos, &mut r).is_ok() {
                let _ = OffsetRect(&mut r, -w.at.left, -w.at.top);
                // The rows beside it as well: they share its edges.
                let _ = InflateRect(&mut r, 0, 1);
                let _ = InvalidateRect(Some(w.hwnd), Some(&r), false);
            }
        }
    }

    /// The light goes with the pointer: Windows itself paints a row again only when another one is selected.
    fn follow(&mut self, to: Option<POINT>) -> Option<()> {
        if self.wet {
            self.swim(to);
            return None;
        }
        if !self.lit() {
            return None;
        }
        let from = std::mem::replace(&mut self.pointer, to);
        // The row it left as well: Windows may not have chosen it at all, see `menus::filter`.
        for pt in [from, to].into_iter().flatten().filter(|_| from != to) {
            let Some(w) = self.under(pt) else { continue };
            // SAFETY: queries on an open menu window of ours.
            unsafe {
                let mut r = RECT::default();
                if GetMenuItemRect(Some(w.hwnd), w.menu, MenuItemFromPoint(Some(w.hwnd), w.menu, pt) as u32, &mut r).is_ok() {
                    let _ = OffsetRect(&mut r, -w.at.left, -w.at.top);
                    let _ = InvalidateRect(Some(w.hwnd), Some(&r), false);
                }
            }
        }
        // Into another list or out of one: the open rows get their light back or lose it.
        let list = |pt: Option<POINT>| Some(self.under(pt?)?.menu);
        if list(from) != list(to) {
            let open: Vec<usize> = self.wins.iter().filter_map(|w| w.joint.as_ref()?.from).collect();
            open.into_iter().for_each(|n| self.repaint_row(n));
        }
        Some(())
    }

    /// The list at a point of the screen.
    fn under(&self, pt: POINT) -> Option<&Win> {
        // SAFETY: a plain call.
        self.wins.iter().rev().find(|w| unsafe { PtInRect(&w.at, pt) }.as_bool())
    }

    /// Makes the canvas large enough.
    fn grow_canvas(&mut self, w: i32, h: i32) -> Result<()> {
        let (cw, ch) = self.canvas.as_ref().map_or((0, 0), |c| (c.w, c.h));
        if w > cw || h > ch {
            self.canvas = Some(Canvas::new(&self.d2d, &self.wic, w.max(cw), h.max(ch))?);
        }
        Ok(())
    }

    /// Copies the canvas to `part` of a menu.
    fn put(cv: &Canvas, dc: HDC, part: RECT) -> Result<()> {
        // SAFETY: the DC of the menu and our own bitmap.
        unsafe {
            BitBlt(dc, part.left, part.top, part.right - part.left, part.bottom - part.top, Some(cv.mem), 0, 0, SRCCOPY)
        }
    }

    /// The parts of a menu no item paints: between its columns, and under a shorter last one.
    fn blank(&mut self, h: HWND) -> Option<()> {
        let i = self.wins.iter().position(|w| w.hwnd == h)?;
        let (menu, at) = (self.wins[i].menu, self.wins[i].at);
        let whole = RECT { left: 0, top: 0, right: at.right - at.left, bottom: at.bottom - at.top };
        let mut parts = Vec::new();
        let mut last = RECT::default();
        // SAFETY: queries on an open menu of ours, and its own DC.
        unsafe {
            for n in 0..GetMenuItemCount(Some(menu)).max(0) as u32 {
                let mut r = RECT::default();
                GetMenuItemRect(Some(h), menu, n, &mut r).ok()?;
                let _ = OffsetRect(&mut r, -at.left, -at.top);
                if n > 0 && r.left > last.right {
                    parts.push(RECT { left: last.right, right: r.left, ..whole });
                }
                last = r;
            }
            parts.push(RECT { left: last.left, top: last.bottom, ..whole });
            let dc = GetDC(Some(h));
            // In pieces as high as a row: a canvas for the whole height would take 8 MB.
            let row = (last.bottom - last.top).max(1);
            let pieces = parts.into_iter().flat_map(|p| (p.top..p.bottom).step_by(row as usize).map(move |top| RECT { top, bottom: (top + row).min(p.bottom), ..p }));
            // Away from the edges the background brush of the menu is enough.
            let r = self.round().max(self.pen());
            let inner = |p: &RECT| p.left > 0 && p.right < whole.right && p.top >= r && p.bottom <= whole.bottom - r;
            for part in pieces.filter(|p| p.left < p.right && !inner(p)) {
                let _ = self.grow_canvas(part.right - part.left, part.bottom - part.top);
                let Some(cv) = &self.canvas else { break };
                cv.target.BeginDraw();
                cv.target.Clear(Some(&self.colours.bg));
                if in_bbs() {
                    self.lines(cv, &self.wins[i], part);
                } else {
                    let _ = self.rim(cv, &self.wins[i], part, &[], None);
                }
                let _ = cv.finish().and_then(|_| Self::put(cv, dc, part));
            }
            ReleaseDC(Some(h), dc);
        }
        Some(())
    }

    fn layout(&self, s: &str, font: &IDWriteTextFormat) -> Option<(IDWriteTextLayout, f32)> {
        let mut m = DWRITE_TEXT_METRICS::default();
        // SAFETY: a creation call and a valid out pointer.
        unsafe {
            let text = if in_bbs() { bbs::layout(&self.dw, font, s, 1.0e4, 100.0) } else { self.dw.CreateTextLayout(&s.encode_utf16().collect::<Vec<_>>(), font, 1.0e4, 100.0) }.ok()?;
            text.GetMetrics(&mut m).ok()?;
            Some((text, m.width))
        }
    }

    /// For menus that open at `at` (screen px).
    fn new(at: POINT) -> Result<Look> {
        // SAFETY: plain queries and creation calls; the GDI objects and the hook are released in `drop`.
        unsafe {
            let monitor = MonitorFromPoint(at, MONITOR_DEFAULTTONEAREST);
            let (mut dpi, mut dy) = (96, 96);
            let _ = GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut dy);
            let scale = dpi as f32 / 96.0;
            let text_scale = scale * text_size();
            let mut mi = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
            GetMonitorInfoW(monitor, &mut mi).ok()?;
            let around = if wet() { 2.0 * (menuaqua::RING * scale).round() } else { 0.0 };
            let work = ((mi.rcWork.right - mi.rcWork.left) as f32 - around, (mi.rcWork.bottom - mi.rcWork.top) as f32 - around);

            let dw: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;

            let colours = colours();
            let font = font(&dw, text_scale)?;
            let mut look = Look {
                small: if in_bbs() { font.clone() } else { format(&dw, SMALL, 12.0 * text_scale)? },
                font,
                icon: glyphs(&dw, 16.0 * scale)?,
                mark: glyphs(&dw, 10.0 * text_scale)?,
                dw,
                d2d: D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?,
                wic: CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?,
                canvas: None,
                bg: alpha_brush(colours.bg)?,
                scale,
                text_scale,
                work,
                per_col: per_col(work.1, scale, text_scale),
                max_text: Default::default(),
                power: None,
                root: None,
                rows: Vec::new(),
                wins: Vec::new(),
                hooks: Vec::new(),
                pointer: None,
                wet: wet(),
                above: None,
                rested: None,
                raw: None,
                way: false,
                left: false,
                muted: false,
                poured: false,
                dried: false,
                seen: None,
                colours,
            };
            if look.framed() {
                look.hook();
            }
            Ok(look)
        }
    }

    /// Where the text of an item begins, and the room its row needs beside the text.
    fn insets(&self, it: &Item) -> (f32, f32) {
        if it.power.is_some() {
            let left = POWER_TEXT * self.scale;
            return (left, left);
        }
        if it.bare || in_bbs() && it.icon.is_none() && it.glyph.is_none() {
            return (12.0 * self.scale, 24.0 * self.scale);
        }
        if in_bbs() && it.icon.is_some() {
            // Icons are larger here and arrows smaller: together as wide as in the other looks, see `width`.
            let left = 44.0 * self.scale;
            return (left, left + 12.0 * self.scale + if it.note.is_empty() { 12.0 * self.text_scale } else { 0.0 });
        }
        let left = if it.glyph == Some("") { 12.0 } else { 12.0 + 16.0 + 12.0 } * self.scale;
        // The arrows and marks on the right grow with the text.
        (left, left + 12.0 * self.scale + if it.note.is_empty() { 16.0 * self.text_scale } else { 0.0 })
    }

    fn draw(&mut self, dis: &DRAWITEMSTRUCT) -> Result<()> {
        let r = dis.rcItem;
        // For one row that has changed Windows asks for all of them.
        // SAFETY: a plain query on the DC the menu gave us.
        if !unsafe { RectVisible(dis.hDC, &r) }.as_bool() {
            return Ok(());
        }
        if self.wet {
            // SAFETY: the DC the menu gave us for this item. Black without alpha is nothing, and Windows draws no arrow there.
            unsafe {
                let _ = PatBlt(dis.hDC, r.left, r.top, r.right - r.left, r.bottom - r.top, BLACKNESS);
                let _ = ExcludeClipRect(dis.hDC, r.left, r.top, r.right, r.bottom);
            }
            return Ok(());
        }
        let (w, h) = (r.right - r.left, r.bottom - r.top);
        self.grow_canvas(w, h)?;
        let (Some(row), Some(cv)) = (self.rows.get(dis.itemData.wrapping_sub(1)), &self.canvas) else { return Ok(()) };
        if in_bbs() {
            return self.draw_bbs(dis, row, cv);
        }
        let (it, sc, c) = (&row.item, self.scale, &self.colours);
        // The rest of a power row lies outside its window, see `on_menu_window`.
        let fw = self.power.as_ref().map_or(w, |p| p.at.right - p.at.left) as f32;
        let fh = h as f32;
        let win = self.wins.iter().find(|w| w.menu == row.menu);
        // The light is where the pointer is, also while Windows still waits whether it goes to an open list.
        let pointed = self.pointer.filter(|_| self.lit()).and_then(|p| Some((p, self.under(p)?)));
        let here = pointed.filter(|(_, w)| w.menu == row.menu);
        let at = here.map(|(p, w)| (p.x - w.at.left, p.y - w.at.top)).filter(|(x, y)| (r.left..r.right).contains(x) && (r.top..r.bottom).contains(y));
        let hot = if pointed.is_some() { at.is_some() } else { dis.itemState.0 & ODS_SELECTED.0 != 0 };
        let n = dis.itemData - 1;
        // Until Windows closes its submenu; in the new look no longer than the pointer is on it or in that list: whatever stayed
        // on the row would look like a light that lags. Power's button is a row whose list is open.
        let is_open = |k: usize| {
            let from = |w: &Win| w.joint.as_ref()?.from;
            let off = (k as i32 - n as i32) * (r.bottom - r.top);
            let left = here.is_some_and(|(p, w)| !(r.left..r.right).contains(&(p.x - w.at.left)) || !(r.top + off..r.bottom + off).contains(&(p.y - w.at.top)));
            self.rows.get(k).is_some_and(|x| x.menu == row.menu && matches!(x.item.power, Some(PowerRow::Button))) || !left && self.wins.iter().filter_map(from).any(|f| f == k)
        };
        let open = is_open(n);
        // SAFETY: the DC and rectangle the menu gave us for this item; our own canvas.
        unsafe {
            let t = &cv.target;
            let brush = |c: &D2D1_COLOR_F| {
                cv.brush.SetColor(c);
                &cv.brush
            };
            let mut edges = Vec::new();
            let mut hue: Option<ID2D1Brush> = None;
            t.BeginDraw();
            t.Clear(Some(&c.bg));
            if it.separator {
                let y = (fh / 2.0).floor();
                t.FillRectangle(&D2D_RECT_F { left: 12.0 * sc, top: y, right: fw - 12.0 * sc, bottom: y + sc.floor() }, brush(&c.line));
            } else {
                let row_rect = D2D_RECT_F { left: 0.0, top: 0.0, right: fw, bottom: fh };
                if hot && it.grayed && c.contrast {
                    // Half of the stroke lies outside the row.
                    t.DrawRectangle(&row_rect, brush(&c.hot), 4.0 * sc, None);
                } else if (open || hot) && self.glass() {
                    let button = matches!(it.power, Some(PowerRow::Button));
                    if !self.lit() {
                        // Clearer glass than around it, with a light edge. Next to an open row that one's edge is enough.
                        t.Clear(Some(if let Some(PowerRow::Action(_, hue)) = &it.power { hue } else { &LIT }));
                    } else if hot || !button {
                        let colour = match it.power {
                            Some(PowerRow::Action(_, c)) => Some(light::lamp([c.r, c.g, c.b])),
                            _ => it.icon.as_ref().and_then(icons::hue),
                        };
                        let still = (if it.bare { 12.0 } else { 20.0 }) * sc;
                        let x = at.map_or(still, |(x, _)| (x - r.left) as f32);
                        let mut ends = [0.0; 2];
                        // The row this list came from, if it stands beside this one.
                        if let Some((w, j)) = win.and_then(|w| Some((w, w.joint.as_ref()?)))
                            && w.at.top + r.top < j.row.bottom
                            && w.at.top + r.bottom > j.row.top
                            && if j.left { r.right == w.at.right - w.at.left } else { r.left == 0 }
                        {
                            ends[j.left as usize] = light::FADE.1 * sc;
                        }
                        // Its own list, if it stands beside this row: a list from an inner column lies over the next one.
                        if let Some((w, j)) = self.wins.iter().filter_map(|w| Some((w, w.joint.as_ref()?))).find(|(_, j)| j.from == Some(n)) {
                            ends[!j.left as usize] = light::FADE.0 * sc;
                            let beyond = POINT { x: if j.left { w.at.right - 1 } else { w.at.left }, y: j.row.top };
                            if self.wins.iter().any(|o| o.menu != w.menu && PtInRect(&o.at, beyond).as_bool()) {
                                t.FillRectangle(&row_rect, &light::dusk(t, if j.left { 0.0 } else { fw }, j.left, sc)?);
                            }
                        }
                        let (fill, edge) = light::glow(t, row_rect, colour, x, ends, false)?;
                        light::faded(t, row_rect, ends, || t.FillRectangle(&row_rect, &fill))?;
                        hue = Some(edge);
                    } else {
                        hue = Some(t.CreateSolidColorBrush(&c.line, None)?.cast()?);
                    }
                    if open || !is_open(n.wrapping_sub(1)) {
                        edges.push(r.top);
                    }
                    if open || !is_open(n + 1) {
                        edges.push(r.bottom - self.pen());
                    }
                } else if hot {
                    let hue = match it.power {
                        Some(PowerRow::Action(_, hue)) if !c.contrast => hue,
                        Some(PowerRow::Button) if !c.contrast => grey(1.0, BUTTON.1),
                        _ => c.hot,
                    };
                    t.FillRectangle(&row_rect, brush(&hue));
                } else if matches!(it.power, Some(PowerRow::Button)) && !c.contrast {
                    t.FillRectangle(&row_rect, brush(&grey(1.0, BUTTON.0)));
                }
                let colour = match (it.grayed, hot) {
                    // The only grey item of a list is "(empty)", which is there to be read.
                    (true, false) if it.glyph.is_none() && self.glass() => &grey(1.0, DIM),
                    (true, true) if it.glyph.is_none() && self.glass() => &c.text,
                    (true, _) => &c.off,
                    (false, true) => &c.hot_text,
                    (false, false) => &c.text,
                };
                let (left, around) = self.insets(it);
                if let (Some(row), Some(p)) = (it.power, &self.power) {
                    let x = 12.0 * sc;
                    let put = |s: &str, f: &IDWriteTextFormat, left: f32| {
                        let at = D2D_RECT_F { left, top: 0.0, right: fw - x, bottom: fh };
                        t.DrawText(&s.encode_utf16().collect::<Vec<_>>(), f, &at, brush(colour), D2D1_DRAW_TEXT_OPTIONS_CLIP, DWRITE_MEASURING_MODE_NATURAL);
                    };
                    if let PowerRow::Action(glyph, _) = row {
                        put(glyph, &self.icon, x);
                    } else {
                        put("\u{E7E8}", &self.icon, x);
                        put(s::POWER.get(), &p.font, left);
                        put("\u{E70E}", &p.arrow, x);
                        if c.contrast {
                            t.FillRectangle(&D2D_RECT_F { bottom: sc.floor(), ..row_rect }, brush(&c.line));
                        }
                    }
                }
                let note = row.note.as_ref().map_or(0.0, |n| n.1);
                row.text.SetMaxWidth((fw - around - note).max(1.0))?;
                row.text.SetMaxHeight(fh)?;
                if !matches!(it.power, Some(PowerRow::Button)) {
                    t.DrawTextLayout(Vector2 { x: left, y: 0.0 }, &row.text, brush(colour), D2D1_DRAW_TEXT_OPTIONS_CLIP);
                }
                if let Some((text, room)) = &row.note {
                    let dim = grey(1.0, DIM);
                    text.SetMaxHeight(fh)?;
                    t.DrawTextLayout(Vector2 { x: fw - 12.0 * sc - room + NOTE_GAP * sc, y: 0.0 }, text, brush(if hot || c.contrast { colour } else { &dim }), D2D1_DRAW_TEXT_OPTIONS_CLIP);
                }
                let glyph = |s: &str, f: &IDWriteTextFormat, left: f32| {
                    let at = D2D_RECT_F { left, top: 0.0, right: fw, bottom: fh };
                    t.DrawText(&s.encode_utf16().collect::<Vec<_>>(), f, &at, brush(colour), D2D1_DRAW_TEXT_OPTIONS_NONE, DWRITE_MEASURING_MODE_NATURAL);
                };
                let right = fw - 12.0 * sc - 10.0 * self.text_scale;
                if let Some(s) = it.glyph {
                    glyph(s, &self.icon, 12.0 * sc);
                }
                if row.popup.is_some() {
                    glyph("\u{E76C}", &self.mark, right);
                }
                if dis.itemState.0 & ODS_CHECKED.0 != 0 {
                    glyph("\u{E73E}", &self.mark, right);
                }
            }
            if let Some(win) = win {
                self.rim(cv, win, r, &edges, hue.as_ref())?;
            }
            cv.finish()?;
            if let Some((h_icon, px)) = it.icon.as_ref().and_then(|k| Some((icons::cached(k)?, k.1 as i32))) {
                let dc = CreateCompatibleDC(None);
                let old = SelectObject(dc, h_icon.into());
                let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8 };
                let _ = AlphaBlend(cv.mem, (12.0 * sc) as i32, (h - px) / 2, px, px, dc, 0, 0, px, px, blend);
                SelectObject(dc, old);
                let _ = DeleteDC(dc);
            }
            Self::put(cv, dis.hDC, r)?;
            // The menu draws its own submenu arrow after us; keep it off this item.
            let _ = ExcludeClipRect(dis.hDC, r.left, r.top, r.right, r.bottom);
        }
        Ok(())
    }
}

impl Drop for Look {
    fn drop(&mut self) {
        // SAFETY: objects of `new`; the menus that used them are destroyed.
        unsafe {
            for h in self.hooks.drain(..) {
                let _ = UnhookWindowsHookEx(h);
            }
            let _ = DeleteObject(self.bg.into());
        }
    }
}

/// Outside of every menu.
const NOWHERE: POINT = POINT { x: -32000, y: -32000 };

/// The message is about another place of the screen.
fn shift(m: &mut MSG, to: POINT) {
    let (x, y) = (m.lParam.0 as i16 as i32 + to.x - m.pt.x, (m.lParam.0 >> 16) as i16 as i32 + to.y - m.pt.y);
    m.lParam = LPARAM(((y << 16) | (x & 0xFFFF)) as isize);
    m.pt = to;
}

/// The menus have no frame, but Windows still leaves one out when it looks for the row under the pointer: on the outermost
/// pixels the pointer counts as just inside of them. Between a list of "Aquarium" and its row it counts as on the row.
unsafe extern "system" fn on_message(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    // SAFETY: lp is the MSG about to be delivered, which this hook may change.
    unsafe {
        let m = &mut *(lp.0 as *mut MSG);
        let taken = wp.0 == PM_REMOVE.0 as usize;
        if code == HC_ACTION as i32 && m.message == WM_KEYDOWN && ![VK_SHIFT, VK_CONTROL].contains(&VIRTUAL_KEY(m.wParam.0 as u16)) {
            with(|l| l.follow(None));
        }
        // A button or the wheel there does nothing: `mute` drops it.
        let dead = code == HC_ACTION as i32 && m.message != WM_MOUSEMOVE && on_way(m.pt).is_some();
        if dead && m.message == WM_LBUTTONUP {
            water::press(false);
        }
        if code == HC_ACTION as i32 && m.message == WM_MOUSEMOVE && with(|l| Some(l.wet && l.leaves(m.pt, taken))).unwrap_or_default() {
            // On the row the list hangs from, Windows would keep its line, and Enter would start that.
            if taken {
                let _ = PostMessageW(Some(m.hwnd), m.message, m.wParam, m.lParam);
            }
            shift(m, NOWHERE);
            return CallNextHookEx(None, code, wp, lp);
        }
        if code == HC_ACTION as i32 && m.message == WM_MOUSEMOVE {
            if let Some(to) = with(|l| l.wet.then(|| l.settle(m.pt))) {
                shift(m, to);
            }
            with(|l| if l.under(m.pt).is_none() { l.follow(l.wet.then_some(m.pt)) } else { None });
        }
        if code == HC_ACTION as i32
            && !dead
            && ((WM_MOUSEFIRST..=WM_MOUSELAST).contains(&m.message) || (WM_NCMOUSEMOVE..=WM_NCMBUTTONDBLCLK).contains(&m.message))
            && let Some(at) = with(|l| l.wins.iter().rev().map(|w| w.at).find(|r| PtInRect(r, m.pt).as_bool()))
        {
            if m.message == WM_LBUTTONDOWN || m.message == WM_LBUTTONUP {
                water::press(m.message == WM_LBUTTONDOWN);
            }
            // In "Aquarium" the rows do not reach the edge, but answer up to there.
            let ring = with(|l| l.wet.then(|| l.ring())).unwrap_or_default();
            let (fx, fy) = (GetSystemMetrics(SM_CXFIXEDFRAME).max(ring), GetSystemMetrics(SM_CYFIXEDFRAME).max(ring));
            let to = POINT { x: m.pt.x.clamp(at.left + fx, at.right - fx - 1), y: m.pt.y.clamp(at.top + fy, at.bottom - fy - 1) };
            shift(m, to);
            if m.message == WM_MOUSEMOVE {
                with(|l| l.follow(Some(to)));
            }
        }
        CallNextHookEx(None, code, wp, lp)
    }
}

/// Catches each menu window as it is created.
unsafe extern "system" fn on_create(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    // SAFETY: for HCBT_CREATEWND, wp is the new window and lp its CBT_CREATEWNDW; 0x8000 is the class atom of menus.
    unsafe {
        if code == HCBT_CREATEWND as i32 && (*(*(lp.0 as *const CBT_CREATEWNDW)).lpcs).lpszClass.0 as usize == 0x8000 {
            // Too early for DWM: it forgets what it is told before WM_CREATE.
            let _ = SetWindowSubclass(HWND(wp.0 as _), Some(on_menu_window), 1, 0);
        }
        CallNextHookEx(None, code, wp, lp)
    }
}

unsafe extern "system" fn on_menu_window(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM, id: usize, _: usize) -> LRESULT {
    // SAFETY: a menu window of this thread; the subclass goes away before the window does.
    unsafe {
        let ring = with(|l| l.wet.then(|| l.ring()));
        match msg {
            WM_NCDESTROY => {
                part(h);
                let _ = RemoveWindowSubclass(h, Some(on_menu_window), id);
            }
            WM_WINDOWPOSCHANGED if (*(lp.0 as *const WINDOWPOS)).flags.contains(SWP_HIDEWINDOW) => part(h),
            WM_WINDOWPOSCHANGING => place(h, &mut *(lp.0 as *mut WINDOWPOS)),
            WM_NCCALCSIZE if ring.is_some() => {
                // The new place is the first thing in both forms of the message.
                let _ = InflateRect(&mut *(lp.0 as *mut RECT), -ring.unwrap_or_default(), -ring.unwrap_or_default());
                return LRESULT(0);
            }
            WM_NCPAINT if ring.is_some() => {
                // Nothing is seen there either: the corners of the glass are round.
                let dc = GetWindowDC(Some(h));
                let mut r = RECT::default();
                let _ = GetWindowRect(h, &mut r);
                let _ = PatBlt(dc, 0, 0, r.right - r.left, r.bottom - r.top, BLACKNESS);
                ReleaseDC(Some(h), dc);
                return LRESULT(0);
            }
            // No frame around the rows: their colour reaches the edge of the shape.
            WM_NCCALCSIZE | WM_NCPAINT => return LRESULT(0),
            _ => {}
        }
        if msg == WM_PAINT {
            // Before the rows: until it is seen takes a frame.
            with(|l| {
                l.wins.iter().find(|w| w.hwnd == h)?.sheet.as_ref()?.show(h);
                Some(())
            });
        }
        PAINTING.set(msg == WM_PAINT);
        let r = DefSubclassProc(h, msg, wp, lp);
        PAINTING.set(false);
        if ring.is_some() && msg == WM_WINDOWPOSCHANGED {
            water::raise();
        }
        if msg == WM_CREATE && with(|l| Some(l.framed())) == Some(true) {
            // What we draw keeps its transparency, over the sheet of glass under the menu.
            let _ = DwmExtendFrameIntoClientArea(h, &MARGINS { cxLeftWidth: -1, cxRightWidth: -1, cyTopHeight: -1, cyBottomHeight: -1 });
            let _ = dwm_set(h, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DONOTROUND.0);
            // We draw the rim: that of DWM lies beside the fill, not on it, and does not open at a joint.
            let _ = dwm_set(h, DWMWA_BORDER_COLOR, DWMWA_COLOR_NONE as i32);
            if ring.is_some() {
                // No shadow either.
                let _ = dwm_set(h, DWMWA_NCRENDERING_POLICY, DWMNCRP_DISABLED.0);
            }
        }
        if msg == WM_PAINT && ring.is_some() {
            menuaqua::painted(h);
        } else if msg == WM_PAINT {
            with(|l| l.blank(h));
        }
        r
    }
}

/// Gives a menu window its place and size without the frame. Windows first sets the size, then the place.
unsafe fn place(h: HWND, p: &mut WINDOWPOS) {
    // SAFETY: queries on a menu window of this thread, and valid out pointers.
    unsafe {
        let menu = HMENU(SendMessageW(h, MN_GETHMENU, None, None).0 as _);
        let Some((power, ring)) = with(|l| Some((l.power.as_ref().map(|p| p.at), if l.wet { l.ring() } else { 0 }))) else { return };
        let (fx, fy) = (GetSystemMetrics(SM_CXFIXEDFRAME), GetSystemMetrics(SM_CYFIXEDFRAME));
        let (sized, moved) = (!p.flags.contains(SWP_NOSIZE), !p.flags.contains(SWP_NOMOVE));
        if sized {
            (p.cx, p.cy) = power.map_or((p.cx + 2 * (ring - fx), p.cy + 2 * (ring - fy)), |r| (r.right - r.left, r.bottom - r.top));
        } else if moved {
            let mut r = RECT::default();
            let _ = GetWindowRect(h, &mut r);
            (p.cx, p.cy) = (r.right - r.left, r.bottom - r.top);
        }
        if !moved {
            return;
        }
        // The rows stay where Windows wants them. The power list has to lie on its button: Windows adds a column for check
        // marks to every owner-drawn menu and tells its width nowhere.
        let mut at = power.unwrap_or({
            let (x, y) = (p.x + fx - ring, p.y + fy - ring);
            RECT { left: x, top: y, right: x + p.cx, bottom: y + p.cy }
        });
        // The row it grows from, the menu window of that row, and whether that one stands on the left of its own row.
        let from = with(|l| {
            if let Some(r) = l.root.as_ref().filter(|r| r.menu == menu) {
                return Some((None, r.row, false));
            }
            let from = l.rows.iter().position(|r| r.popup == Some(menu))?;
            let parent = l.wins.iter().find(|w| w.menu == l.rows[from].menu)?;
            let mut row = RECT::default();
            GetMenuItemRect(Some(parent.hwnd), parent.menu, l.rows[from].pos, &mut row).ok()?;
            Some((Some(from), row, parent.joint.as_ref().is_some_and(|j| j.left)))
        });
        let (mut joint, mut hangs) = (None, None);
        if let Some(moored) = with(|l| l.wet.then(|| l.moor(at, from))) {
            (at, joint, hangs) = moored;
        } else if let Some((from, row, left_first)) = from {
            let mut mi = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
            let _ = GetMonitorInfoW(MonitorFromRect(&row, MONITOR_DEFAULTTONEAREST), &mut mi);
            if let Some((r, left)) = beside(row, (at.right - at.left, at.bottom - at.top), mi.rcWork, left_first) {
                at = r;
                joint = Some(Joint { left, row, from, edge: if left { row.left } else { row.right } });
            }
        }
        (p.x, p.y, p.cx, p.cy) = (at.left, at.top, at.right - at.left, at.bottom - at.top);
        part(h);
        with(|l| {
            // Where a list covers the pointer, a click may have been meant for what was there.
            let mut pt = POINT::default();
            let _ = GetCursorPos(&mut pt);
            let guarded = hangs.is_some() && (l.above.is_some() || PtInRect(&at, pt).as_bool());
            l.wins.push(Win { hwnd: h, menu, at, joint, sheet: None, hangs, born: Instant::now(), guarded });
            if l.glass() && !l.wet {
                let w = l.wins.last()?;
                let sheet = Sheet::new(at, l.round() as f32, l.square(w));
                l.wins.last_mut()?.sheet = sheet;
            }
            if let Some(from) = l.wins.last().and_then(|w| w.joint.as_ref()?.from) {
                l.repaint_row(from);
            }
            Some(())
        });
    }
}

/// The first row of a menu is drawn: the panel's row it grew from opens, so that both appear together.
fn shown(menu: HMENU) {
    let root = with(|l| {
        let j = l.wins.iter().find(|w| w.menu == menu)?.joint.as_ref().filter(|j| j.from.is_none())?;
        let root = l.root.as_mut().filter(|r| !r.joined)?;
        root.joined = true;
        Some((root.tell, j.left))
    });
    if let Some((tell, left)) = root {
        // SAFETY: the caller of `grow` keeps it alive while the menu is open.
        let _ = unsafe { (*tell)(Told::Joined(left)) };
    }
}

/// A menu window goes away: the row it grew from closes.
fn part(h: HWND) {
    with(|l| {
        let i = l.wins.iter().position(|w| w.hwnd == h)?;
        let gone = l.wins.remove(i);
        if l.wet {
            menuaqua::parted(l, &gone);
        }
        l.repaint_row(gone.joint.as_ref()?.from?);
        Some(())
    });
}

/// Appends an item; a full column starts a new one. The label is kept as the item's string too, for screen readers.
pub fn add(menu: HMENU, id: usize, sub: Option<HMENU>, item: Item) -> bool {
    let string = if item.note.is_empty() { item.label.clone() } else { format!("{}, {}", item.label, item.note) };
    // Menu text: `&` would otherwise underline the next letter.
    let mut label: Vec<u16> = string.replace('&', "&&").encode_utf16().chain(Some(0)).collect();
    let mut kind = MFT_OWNERDRAW;
    if item.separator {
        kind |= MFT_SEPARATOR;
    }
    let state = if item.grayed { MFS_GRAYED } else { MFS_ENABLED } | if item.checked { MFS_CHECKED } else { MFS_UNCHECKED };
    // SAFETY: a menu of ours; InsertMenuItemW copies the string.
    unsafe {
        let n = GetMenuItemCount(Some(menu));
        let Some((index, bg, per_col)) = with(|l| {
            let (text, width) = l.layout(&item.label, &l.font)?;
            let note = l.layout(&item.note, &l.small).filter(|_| !item.note.is_empty()).map(|(note, w)| {
                let w = w.min(NOTE * l.text_scale).ceil();
                let _ = note.SetMaxWidth(w);
                (note, w + NOTE_GAP * l.scale)
            });
            let width = width + note.as_ref().map_or(0.0, |n| n.1);
            l.rows.push(Row { item, menu, pos: n as u32, popup: sub, text, note, width });
            Some((l.rows.len(), l.bg, l.per_col))
        }) else {
            return false;
        };
        if n == 0 {
            let _ = SetMenuInfo(menu, &MENUINFO { cbSize: size_of::<MENUINFO>() as u32, fMask: MIM_BACKGROUND, hbrBack: bg, ..Default::default() });
        }
        if n > 0 && n % per_col == 0 {
            kind |= MFT_MENUBREAK;
        }
        let mii = MENUITEMINFOW {
            cbSize: size_of::<MENUITEMINFOW>() as u32,
            fMask: MIIM_FTYPE | MIIM_STRING | MIIM_DATA | MIIM_ID | MIIM_STATE | if sub.is_some() { MIIM_SUBMENU } else { MENU_ITEM_MASK(0) },
            fType: kind,
            fState: state,
            wID: id as u32,
            hSubMenu: sub.unwrap_or_default(),
            dwItemData: index,
            dwTypeData: PWSTR(label.as_mut_ptr()),
            ..Default::default()
        };
        InsertMenuItemW(menu, n as u32, true, &mii).is_ok()
    }
}

/// How many items the first column of a menu takes.
pub fn column() -> usize {
    with(|l| Some(l.per_col as usize)).unwrap_or_default()
}

pub fn measure(mis: &mut MEASUREITEMSTRUCT) -> Option<LRESULT> {
    with(|l| {
        let row = l.rows.get(mis.itemData.wrapping_sub(1))?;
        if let (Some(power), Some(p)) = (row.item.power, &l.power) {
            mis.itemWidth = (p.at.right - p.at.left) as u32;
            mis.itemHeight = if matches!(power, PowerRow::Action(..)) { p.row_h } else { p.button_h } as u32;
            return Some(LRESULT(1));
        }
        if l.max_text.0 != row.menu {
            let texts: Vec<f32> = l.rows.iter().filter(|r| r.menu == row.menu).map(|r| r.width).collect();
            l.max_text = (row.menu, cut(&texts, l.per_col, max_text(l.work.0, l.scale, l.text_scale), l.scale, l.work.0));
        }
        mis.itemWidth = (l.insets(&row.item).1 + row.width.min(l.max_text.1)).ceil() as u32 + 1;
        let px = if row.item.glyph.is_some() || row.item.power.is_some() { 36.0 } else { ROW } * l.text_scale;
        mis.itemHeight = if row.item.separator { 9.0 * l.scale } else { px }.round() as u32;
        // A list of one row is as high as the panel's row beside it: no step.
        // SAFETY: plain query on a menu of ours.
        if let Some(r) = l.root.as_ref().filter(|r| r.menu == row.menu && l.framed() && !l.wet && unsafe { GetMenuItemCount(Some(r.menu)) } == 1) {
            mis.itemHeight = mis.itemHeight.max((r.row.bottom - r.row.top) as u32);
        }
        Some(LRESULT(1))
    })
}

pub fn draw(dis: &DRAWITEMSTRUCT) -> Option<LRESULT> {
    with(|l| {
        let _ = l.draw(dis);
        Some(())
    })?;
    if wet() && !PAINTING.get() {
        menuaqua::redrawn();
    }
    shown(HMENU(dis.hwndItem.0));
    Some(LRESULT(1))
}

/// The hook of Windows, as it is called for each message of an open menu.
#[cfg(test)]
pub fn pretend_message(m: &mut MSG) {
    let mut seen = *m;
    // SAFETY: messages that outlive the calls.
    unsafe {
        on_message(HC_ACTION as i32, WPARAM(PM_NOREMOVE.0 as usize), LPARAM(&raw mut seen as isize));
        on_message(HC_ACTION as i32, WPARAM(PM_REMOVE.0 as usize), LPARAM(&raw mut *m as isize));
    }
    assert_eq!(seen, *m, "the same when it is looked at and when it is taken");
}

/// A menu at `at` as if it were open; with `row` it is the list of the line that lies there.
#[cfg(test)]
pub fn pretend_open(menu: HMENU, at: RECT, row: Option<RECT>) {
    let joint = row.map(|row| Joint { left: false, row, edge: row.right, from: with(|l| l.rows.iter().position(|r| r.popup == Some(menu))) });
    with(|l| {
        l.wins.push(Win { hwnd: HWND::default(), menu, at, joint, sheet: None, hangs: None, born: Instant::now(), guarded: false });
        Some(())
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_list_stands_beside_its_row() {
        let work = RECT { left: 0, top: 0, right: 1000, bottom: 800 };
        let row = RECT { left: 100, top: 300, right: 400, bottom: 340 };
        let at = |row, size, left| beside(row, size, work, left).map(|(r, l)| (r.left, r.top, l));
        assert_eq!(at(row, (300, 200), false), Some((400, 300, false)));
        // Bottom to bottom, then at the edge of the screen.
        assert_eq!(at(RECT { top: 700, bottom: 740, ..row }, (300, 330), false), Some((400, 410, false)));
        assert_eq!(at(RECT { top: 700, bottom: 740, ..row }, (300, 790), false), Some((400, 10, false)));
        // On the left where the right has no room, or where its parent already stands on the left.
        let far = RECT { left: 600, right: 900, ..row };
        assert_eq!(at(far, (300, 200), false), Some((300, 300, true)));
        assert_eq!(at(RECT { left: 400, right: 500, ..row }, (300, 200), true), Some((100, 300, true)));
        assert_eq!(at(far, (700, 200), false), None);
    }

    #[test]
    fn the_rim_is_open_where_two_shapes_meet() {
        assert_eq!(pieces(8, 92, &[]), [(8, 92)]);
        assert_eq!(pieces(8, 92, &[(40, 60)]), [(8, 40), (60, 92)]);
        assert_eq!(pieces(8, 92, &[(1, 27), (0, 50)]), [(50, 92)]);
        assert!(pieces(8, 92, &[(0, 100)]).is_empty());
    }

    #[test]
    fn power_list_fits_its_button_or_grows_with_large_text() {
        assert_eq!(power_scale(94.0, 104.0, 1.0, 1.0), 1.0);
        // The button on a low screen: 130 px.
        let t = power_scale(94.0, 87.0, 1.0, 1.0);
        assert!(94.0 * t <= 87.0 && t * 14.0 >= 12.0, "{t}");
        assert_eq!(power_scale(300.0, 87.0, 1.0, 1.0), 12.0 / 14.0);
        assert_eq!(power_scale(141.0, 87.0, 1.5, 1.0), 1.5);
    }

    #[test]
    fn large_text_shrinks_until_every_column_is_on_the_screen() {
        let work = (1920.0, 1030.0);
        let names = vec![180.0; 218];
        // Large text stays where the list fits.
        assert_eq!(fitting(&names[..54], 1.5, 1.0, work), 1.5);
        // 218 names at 150% need ten columns, which is too wide.
        let t = fitting(&names, 1.5, 1.0, work);
        assert!((1.0..1.5).contains(&t), "{t}");
        let columns = 218f32 / per_col(work.1, 1.0, t) as f32;
        assert!(columns.ceil() * (180.0 * t / 1.5 + 90.0) <= work.0, "{t}");
        // Never smaller than without large text, however long the list.
        assert_eq!(fitting(&vec![180.0; 5000], 2.25, 1.0, work), 1.0);
        assert_eq!(fitting(&names, 1.0, 1.0, work), 1.0);
    }

    #[test]
    fn long_names_are_cut_until_every_column_is_on_the_screen() {
        let mut texts = vec![480.0; 130];
        // One column of short names leaves its room to the others.
        texts[93..124].fill(100.0);
        let max = cut(&texts, 31, 480.0, 1.0, 1920.0);
        assert!((300.0..480.0).contains(&max) && width(&texts, 31, max, 1.0) <= 1920.0, "{max}");
        assert_eq!(cut(&texts[..62], 31, 480.0, 1.0, 1920.0), 480.0);
        assert!(cut(&vec![480.0; 9000], 31, 480.0, 1.0, 1920.0) > 0.0);
    }
}
