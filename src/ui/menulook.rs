//! The look of every popup menu: the system's own menus with the panel's acrylic, corners, font and colours.

use std::cell::{Cell, RefCell};
use std::ffi::c_void;

use windows::Foundation::Numerics::Vector2;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::Graphics::Dwm::{DWMWA_BORDER_COLOR, DWMWA_COLOR_NONE};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW};
use windows::Win32::UI::Controls::{DRAWITEMSTRUCT, MEASUREITEMSTRUCT, ODS_CHECKED, ODS_SELECTED};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{PWSTR, Result, w};

use super::icons::{self, Key};
use super::panel::{CORNER, DIM, WASH, dwm_set, font_family, glass};
use super::strings as s;

/// One menu item. `indent` keeps the column of icons and marks free; without it the mark stands on the right, where the arrows are.
#[derive(Default)]
pub struct Item {
    pub label: String,
    pub icon: Option<Key>,
    pub indent: bool,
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
    mouse: Option<HHOOK>,
    /// The menu window, screen px, and the heights of its rows: the actions and, at the bottom, the button.
    at: RECT,
    row_h: i32,
    button_h: i32,
    /// From whole pixels to where the panel draws the button: without it the text jumps on opening.
    off: (f32, f32),
    /// The button's text, which does not follow the text size of Windows.
    font: IDWriteTextFormat,
    icon: IDWriteTextFormat,
}

/// Where the text of a power row begins, as on the button, and the least room after it.
const POWER_TEXT: f32 = 36.0;
const POWER_END: f32 = 7.0;
/// White over the button's row, at rest and selected: it alone divides the row from the others. White text keeps 4.5:1 on
/// it over a white window.
const BUTTON: (f32, f32) = (0.22, 0.30);

struct Row {
    item: Item,
    popup: bool,
    text: IDWriteTextLayout,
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

/// One buffer for all rows, grown to the largest: the menu's own DC has no alpha to draw on.
/// Direct2D draws into `wic`; drawing straight into a DC costs 0.2 ms more for each row, 12 ms for a long menu.
struct Canvas {
    wic: IWICBitmap,
    target: ID2D1RenderTarget,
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
            target.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            let brush = target.CreateSolidColorBrush(&grey(1.0, 1.0), None)?;
            let (dib, bits) = bitmap(w, h)?;
            let mem = CreateCompatibleDC(None);
            SelectObject(mem, dib.into());
            Ok(Canvas { wic, target, brush, mem, dib, bits, w, h })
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
    /// Widest text, px: a longer name ends with an ellipsis.
    max_text: f32,
    power: Option<PowerList>,
    rows: Vec<Row>,
    hook: Option<HHOOK>,
}

thread_local! {
    static LOOK: RefCell<Option<Look>> = const { RefCell::new(None) };
    /// "Simple menus" in the tray menu: opaque and square, as up to 0.2.0.
    static SIMPLE: Cell<bool> = const { Cell::new(false) };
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

/// While it lives, the menus of this thread get the look; a menu on top of another one shares it.
pub struct Dressed(bool);

pub fn dress(at: POINT) -> Option<Dressed> {
    let outer = LOOK.with(|l| l.borrow().is_none());
    if outer {
        let look = Look::new(at).ok()?;
        LOOK.with(|l| *l.borrow_mut() = Some(look));
    }
    Some(Dressed(outer))
}

impl Drop for Dressed {
    fn drop(&mut self) {
        if self.0 {
            LOOK.with(|l| l.borrow_mut().take());
        }
    }
}

fn grey(v: f32, a: f32) -> D2D1_COLOR_F {
    D2D1_COLOR_F { r: v, g: v, b: v, a }
}

/// The user's own colours in a contrast theme, else those of the chosen look.
fn colours() -> Colours {
    let mut hc = HIGHCONTRASTW { cbSize: size_of::<HIGHCONTRASTW>() as u32, ..Default::default() };
    // SAFETY: a valid struct of the size it names.
    let asked = unsafe { SystemParametersInfoW(SPI_GETHIGHCONTRAST, hc.cbSize, Some(&mut hc as *mut _ as *mut c_void), Default::default()) };
    if asked.is_ok() && hc.dwFlags.contains(HCF_HIGHCONTRASTON) {
        let sys = |i| {
            // SAFETY: plain query.
            let c = unsafe { GetSysColor(i) };
            let ch = |shift: u32| (c >> shift & 0xFF) as f32 / 255.0;
            D2D1_COLOR_F { r: ch(0), g: ch(8), b: ch(16), a: 1.0 }
        };
        let text = sys(COLOR_WINDOWTEXT);
        return Colours { bg: sys(COLOR_WINDOW), hot: sys(COLOR_HIGHLIGHT), line: text, text, hot_text: sys(COLOR_HIGHLIGHTTEXT), off: sys(COLOR_GRAYTEXT), contrast: true };
    }
    let white = grey(1.0, 1.0);
    if simple() {
        let hot = grey(69.0 / 255.0, 1.0);
        return Colours { bg: grey(44.0 / 255.0, 1.0), hot, line: hot, text: white, hot_text: white, off: grey(136.0 / 255.0, 1.0), contrast: false };
    }
    Colours { bg: grey(0.0, WASH), hot: grey(1.0, 0.14), line: grey(1.0, 0.12), text: white, hot_text: white, off: grey(1.0, 0.5), contrast: false }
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
    (((work_h - 8.0 * scale) / (28.0 * text_scale).round()) as i32).max(8)
}

fn max_text(work_w: f32, scale: f32, text_scale: f32) -> f32 {
    (480.0 * text_scale).min(work_w - 100.0 * scale)
}

fn font(dw: &IDWriteFactory, text_scale: f32) -> Result<IDWriteTextFormat> {
    // SAFETY: creation calls.
    unsafe {
        let font = dw.CreateTextFormat(font_family(dw)?, None, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, if simple() { 12.0 } else { 14.0 } * text_scale, w!(""))?;
        font.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
        font.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
        let trim = DWRITE_TRIMMING { granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER, ..Default::default() };
        font.SetTrimming(&trim, &dw.CreateEllipsisTrimmingSign(&font)?)?;
        Ok(font)
    }
}

/// The largest text scale up to `text_scale`, but not under `scale`, at which all columns are on the screen: a menu does not
/// scroll sideways. `widths` are those of the texts at `text_scale`.
fn fitting(widths: &[f32], text_scale: f32, scale: f32, work: (f32, f32)) -> f32 {
    let mut t = text_scale;
    while t > scale {
        let column = |c: &[f32]| {
            let widest = c.iter().fold(0.0, |m, &x| f32::max(m, x * t / text_scale));
            // Icon, arrow and spaces, and what Windows adds for its own mark.
            widest.min(max_text(work.0, scale, t)) + 90.0 * scale
        };
        if widths.chunks(per_col(work.1, scale, t) as usize).map(column).sum::<f32>() <= work.0 {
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
        let widths: Vec<f32> = labels.filter_map(|s| Some(l.layout(s)?.1)).collect();
        let t = fitting(&widths, l.text_scale, l.scale, l.work);
        if t < l.text_scale {
            l.font = font(&l.dw, t).ok()?;
            l.text_scale = t;
            l.per_col = per_col(l.work.1, l.scale, t);
            l.max_text = max_text(l.work.0, l.scale, t);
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
        let widest = actions.filter_map(|i| Some(l.layout(&i.label)?.1)).fold(1.0, f32::max);
        let around = (POWER_TEXT + POWER_END) * l.scale;
        let t = power_scale(widest, b.right.round() - b.left.round() - around, l.text_scale, l.scale);
        // The simple look has 12 px already.
        if t < l.text_scale && !simple() {
            l.font = font(&l.dw, t).ok()?;
        }
        // SAFETY: creation calls.
        let icon = unsafe {
            let f = l.dw.CreateTextFormat(w!("Segoe Fluent Icons"), None, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, 16.0 * l.scale, w!("")).ok()?;
            f.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER).ok()?;
            f
        };
        // The other looks need no hook for their colours, but the width has to be corrected in each.
        if l.hook.is_none() {
            // SAFETY: a hook of this thread, released in `drop`.
            l.hook = unsafe { SetWindowsHookExW(WH_CBT, Some(on_create), None, GetCurrentThreadId()).ok() };
        }
        let width = (b.right.round() - b.left.round()).max((widest * t / l.text_scale + around).ceil()) as i32;
        let (right, bottom, button_h) = (b.right.round() as i32, b.bottom.round() as i32, (b.bottom.round() - b.top.round()) as i32);
        let row_h = (36.0 * l.text_scale).round() as i32;
        let at = RECT { left: right - width, top: bottom - button_h - row_h * (items.len() as i32 - 1), right, bottom };
        // 14 px in the simple look too, whose own texts have 12: the button does not change.
        let font = font(&l.dw, if simple() { l.scale * 14.0 / 12.0 } else { l.scale }).ok()?;
        // SAFETY: a hook of this thread, released in `drop`.
        let mouse = unsafe { SetWindowsHookExW(WH_GETMESSAGE, Some(on_message), None, GetCurrentThreadId()).ok() };
        l.power = Some(PowerList { mouse, at, row_h, button_h, off: (b.right - b.right.round(), b.top - b.top.round()), font, icon });
        Some(())
    });
}

impl Look {
    fn layout(&self, s: &str) -> Option<(IDWriteTextLayout, f32)> {
        let mut m = DWRITE_TEXT_METRICS::default();
        // SAFETY: a creation call and a valid out pointer.
        unsafe {
            let text = self.dw.CreateTextLayout(&s.encode_utf16().collect::<Vec<_>>(), &self.font, 1.0e4, 100.0).ok()?;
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
            let work = ((mi.rcWork.right - mi.rcWork.left) as f32, (mi.rcWork.bottom - mi.rcWork.top) as f32);

            let dw: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;

            let colours = colours();
            Ok(Look {
                font: font(&dw, text_scale)?,
                dw,
                d2d: D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?,
                wic: CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?,
                canvas: None,
                bg: alpha_brush(colours.bg)?,
                scale,
                text_scale,
                work,
                per_col: per_col(work.1, scale, text_scale),
                max_text: max_text(work.0, scale, text_scale),
                power: None,
                rows: Vec::new(),
                hook: if colours.bg.a == 1.0 { None } else { SetWindowsHookExW(WH_CBT, Some(on_create), None, GetCurrentThreadId()).ok() },
                colours,
            })
        }
    }

    /// Where the text of an item begins, and the room its row needs beside the text.
    fn insets(&self, it: &Item) -> (f32, f32) {
        if it.power.is_some() {
            let left = POWER_TEXT * self.scale;
            return (left, left);
        }
        let left = if it.indent { 12.0 + 16.0 + 12.0 } else { 12.0 } * self.scale;
        (left, left + 28.0 * self.scale)
    }

    fn draw(&mut self, dis: &DRAWITEMSTRUCT) -> Result<()> {
        let Some(row) = self.rows.get(dis.itemData.wrapping_sub(1)) else { return Ok(()) };
        let (it, sc, r, c) = (&row.item, self.scale, dis.rcItem, &self.colours);
        let (w, h) = (r.right - r.left, r.bottom - r.top);
        // The rest of a power row lies outside its window, see `on_menu_window`.
        let fw = self.power.as_ref().map_or(w, |p| p.at.right - p.at.left) as f32;
        let fh = h as f32;
        let hot = dis.itemState.0 & ODS_SELECTED.0 != 0;
        // SAFETY: the DC and rectangle the menu gave us for this item; our own canvas.
        unsafe {
            let (cw, ch) = self.canvas.as_ref().map_or((0, 0), |c| (c.w, c.h));
            if w > cw || h > ch {
                self.canvas = Some(Canvas::new(&self.d2d, &self.wic, w.max(cw), h.max(ch))?);
            }
            let Some(cv) = &self.canvas else { return Ok(()) };
            let t = &cv.target;
            let brush = |c: &D2D1_COLOR_F| {
                cv.brush.SetColor(c);
                &cv.brush
            };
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
                    // The only grey item with an indent is "(empty)", which is there to be read.
                    (true, _) if it.indent && c.bg.a < 1.0 => &grey(1.0, DIM),
                    (true, _) => &c.off,
                    (false, true) => &c.hot_text,
                    (false, false) => &c.text,
                };
                let (left, around) = self.insets(it);
                if let (Some(row), Some(p)) = (it.power, &self.power) {
                    let x = 12.0 * sc;
                    let (dx, dy, height) = if matches!(row, PowerRow::Button) { (p.off.0, p.off.1, fh) } else { (0.0, 0.0, fh) };
                    let put = |s: &str, f: &IDWriteTextFormat, left: f32| {
                        let at = D2D_RECT_F { left: left + dx, top: dy, right: fw - x + dx, bottom: dy + height };
                        t.DrawText(&s.encode_utf16().collect::<Vec<_>>(), f, &at, brush(colour), D2D1_DRAW_TEXT_OPTIONS_CLIP, DWRITE_MEASURING_MODE_NATURAL);
                    };
                    if let PowerRow::Action(glyph, _) = row {
                        put(glyph, &p.icon, x);
                    } else {
                        put("\u{E7E8}", &p.icon, x);
                        put(s::POWER.get(), &p.font, left);
                        p.font.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_TRAILING)?;
                        put("▴", &p.font, x);
                        p.font.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_LEADING)?;
                        if c.contrast {
                            t.FillRectangle(&D2D_RECT_F { bottom: sc.floor(), ..row_rect }, brush(&c.line));
                        }
                    }
                }
                row.text.SetMaxWidth((fw - around).max(1.0))?;
                row.text.SetMaxHeight(fh)?;
                if let Some(p) = &self.power {
                    // The rim of the whole shape, on top of the fill; this row shows its part.
                    let (width, height, top) = (p.at.right - p.at.left, p.at.bottom - p.at.top, r.top);
                    let round = if c.bg.a < 1.0 { CORNER * sc } else { 0.0 };
                    let rect = D2D_RECT_F { left: 0.5, top: 0.5 - top as f32, right: width as f32 - 0.5, bottom: (height - top) as f32 - 0.5 };
                    let rim = if c.contrast { c.line } else { grey(1.0, 0.24) };
                    t.DrawRoundedRectangle(&D2D1_ROUNDED_RECT { rect, radiusX: round, radiusY: round }, brush(&rim), 1.0, None);
                }
                if !matches!(it.power, Some(PowerRow::Button)) {
                    t.DrawTextLayout(Vector2 { x: left, y: 0.0 }, &row.text, brush(colour), D2D1_DRAW_TEXT_OPTIONS_CLIP);
                }
                let arrow = D2D_RECT_F { left: fw - 24.0 * sc, top: 0.0, right: fw, bottom: fh };
                if row.popup {
                    t.DrawText(&"▸".encode_utf16().collect::<Vec<_>>(), &self.font, &arrow, brush(colour), D2D1_DRAW_TEXT_OPTIONS_CLIP, DWRITE_MEASURING_MODE_NATURAL);
                }
                if dis.itemState.0 & ODS_CHECKED.0 != 0 {
                    let mark = if it.indent { D2D_RECT_F { left: 14.0 * sc, right: left, ..arrow } } else { arrow };
                    t.DrawText(&"✓".encode_utf16().collect::<Vec<_>>(), &self.font, &mark, brush(colour), D2D1_DRAW_TEXT_OPTIONS_CLIP, DWRITE_MEASURING_MODE_NATURAL);
                }
            }
            t.EndDraw(None, None)?;
            // GDI must not still be drawing there.
            let _ = GdiFlush();
            let pixels = std::slice::from_raw_parts_mut(cv.bits as *mut u8, (cv.w * cv.h * 4) as usize);
            cv.wic.CopyPixels(std::ptr::null(), (cv.w * 4) as u32, pixels)?;
            if let Some((h_icon, px)) = it.icon.as_ref().and_then(|k| Some((icons::cached(k)?, k.1 as i32))) {
                let dc = CreateCompatibleDC(None);
                let old = SelectObject(dc, h_icon.into());
                let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8 };
                let _ = AlphaBlend(cv.mem, (12.0 * sc) as i32, (h - px) / 2, px, px, dc, 0, 0, px, px, blend);
                SelectObject(dc, old);
                let _ = DeleteDC(dc);
            }
            BitBlt(dis.hDC, r.left, r.top, w, h, Some(cv.mem), 0, 0, SRCCOPY)?;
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
            for h in [self.hook, self.power.as_ref().and_then(|p| p.mouse)].into_iter().flatten() {
                let _ = UnhookWindowsHookEx(h);
            }
            let _ = DeleteObject(self.bg.into());
        }
    }
}

/// The power list has no frame, but Windows still leaves one out when it looks for the row under the pointer: on the outermost
/// pixels the pointer counts as just inside of them.
unsafe extern "system" fn on_message(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    // SAFETY: lp is the MSG about to be delivered, which this hook may change.
    unsafe {
        let m = &mut *(lp.0 as *mut MSG);
        if code == HC_ACTION as i32
            && ((WM_MOUSEFIRST..=WM_MOUSELAST).contains(&m.message) || (WM_NCMOUSEMOVE..=WM_NCMBUTTONDBLCLK).contains(&m.message))
            && let Some(at) = with(|l| l.power.as_ref().map(|p| p.at))
            && PtInRect(&at, m.pt).as_bool()
        {
            let (fx, fy) = (GetSystemMetrics(SM_CXFIXEDFRAME), GetSystemMetrics(SM_CYFIXEDFRAME));
            let to = POINT { x: m.pt.x.clamp(at.left + fx, at.right - fx - 1), y: m.pt.y.clamp(at.top + fy, at.bottom - fy - 1) };
            let (x, y) = (m.lParam.0 as i16 as i32 + to.x - m.pt.x, (m.lParam.0 >> 16) as i16 as i32 + to.y - m.pt.y);
            m.lParam = LPARAM(((y << 16) | (x & 0xFFFF)) as isize);
            m.pt = to;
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
        if msg == WM_NCDESTROY {
            let _ = RemoveWindowSubclass(h, Some(on_menu_window), id);
        }
        if let Some(at) = with(|l| l.power.as_ref().map(|p| p.at)) {
            match msg {
                // Windows adds a column for check marks to every owner-drawn menu and tells its width nowhere; the power list
                // has to lie exactly on its button. What the flags exclude is ignored.
                WM_WINDOWPOSCHANGING => {
                    let p = &mut *(lp.0 as *mut WINDOWPOS);
                    (p.x, p.y, p.cx, p.cy) = (at.left, at.top, at.right - at.left, at.bottom - at.top);
                }
                // No frame around the rows: their colour reaches the edge of the shape.
                WM_NCCALCSIZE | WM_NCPAINT => return LRESULT(0),
                _ => {}
            }
        }
        let r = DefSubclassProc(h, msg, wp, lp);
        if msg == WM_CREATE && with(|l| Some(l.colours.bg.a < 1.0)) == Some(true) {
            let _ = glass(h);
            // Acrylic turns grey in an inactive window, and a menu never becomes active: tell DWM otherwise.
            DefWindowProcW(h, WM_NCACTIVATE, WPARAM(1), LPARAM(-1));
            // The power list draws its own rim: that of DWM lies beside the fill, not on it.
            if with(|l| l.power.as_ref().map(|_| ())).is_some() {
                let _ = dwm_set(h, DWMWA_BORDER_COLOR, DWMWA_COLOR_NONE as i32);
            }
        }
        r
    }
}

/// Appends an item; a full column starts a new one. The label is kept as the item's string too, for screen readers.
pub fn add(menu: HMENU, id: usize, sub: Option<HMENU>, item: Item) -> bool {
    // Menu text: `&` would otherwise underline the next letter.
    let mut label: Vec<u16> = item.label.replace('&', "&&").encode_utf16().chain(Some(0)).collect();
    let mut kind = MFT_OWNERDRAW;
    if item.separator {
        kind |= MFT_SEPARATOR;
    }
    let state = if item.grayed { MFS_GRAYED } else { MFS_ENABLED } | if item.checked { MFS_CHECKED } else { MFS_UNCHECKED };
    // SAFETY: a menu of ours; InsertMenuItemW copies the string.
    unsafe {
        let n = GetMenuItemCount(Some(menu));
        let Some((index, bg, per_col)) = with(|l| {
            let (text, width) = l.layout(&item.label)?;
            l.rows.push(Row { item, popup: sub.is_some(), text, width });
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

pub fn measure(mis: &mut MEASUREITEMSTRUCT) -> Option<LRESULT> {
    with(|l| {
        let row = l.rows.get(mis.itemData.wrapping_sub(1))?;
        if let (Some(power), Some(p)) = (row.item.power, &l.power) {
            mis.itemWidth = (p.at.right - p.at.left) as u32;
            mis.itemHeight = if matches!(power, PowerRow::Action(..)) { p.row_h } else { p.button_h } as u32;
            return Some(LRESULT(1));
        }
        mis.itemWidth = (l.insets(&row.item).1 + row.width.min(l.max_text)).ceil() as u32 + 1;
        mis.itemHeight = if row.item.separator { 9.0 * l.scale } else { 28.0 * l.text_scale }.round() as u32;
        Some(LRESULT(1))
    })
}

pub fn draw(dis: &DRAWITEMSTRUCT) -> Option<LRESULT> {
    with(|l| {
        let _ = l.draw(dis);
        Some(LRESULT(1))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
