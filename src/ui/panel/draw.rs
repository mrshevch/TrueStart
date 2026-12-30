//! Drawing the panel: the Direct2D target, fonts, the account picture, row icons and the frame itself.

use std::ffi::c_void;

use windows::Foundation::Numerics::{Matrix3x2, Vector2};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::Graphics::Dwm::DwmGetColorizationColor;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Gdi::{HBITMAP, HPALETTE};
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::Security::Authentication::Identity::{GetUserNameExW, NameDisplay};
use windows::Win32::Security::Authorization::ConvertSidToStringSidW;
use windows::Win32::Security::{GetTokenInformation, TOKEN_QUERY, TOKEN_USER, TokenUser};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
use windows::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW};
use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
use windows::core::*;

use super::notes::{self, Field, Notes};
use super::{Panel, RECYCLE_BIN, SETTINGS_APP, report};
use crate::config::Render;
use crate::search::EntryKind;
use crate::ui::bbs;
use crate::ui::icons::{self, Key};
use crate::ui::layout::{self, Place, Row, RowKind};
use crate::ui::light;
use crate::ui::menus;
use crate::ui::searchbox::SearchBox;
use crate::ui::strings as s;
use crate::notes::Body;
use crate::win::wide;

fn rgba(r: f32, g: f32, b: f32, a: f32) -> D2D1_COLOR_F {
    D2D1_COLOR_F { r, g, b, a }
}

/// Black wash over the acrylic and the opacity of dimmed text. Together they keep dimmed text at a contrast of 4.5 or more
/// over a white window: 5.5 on the panel, 4.6 on the field and the right block. Under a highlight it turns white.
pub const WASH: f32 = 0.40;
pub const DIM: f32 = 0.83;
/// A row under the pointer, or whose list is open: glass that lets 62% through instead of 60%, with 11% white, and its edge.
/// It replaces what is under it; a white veil on top would make the glass duller. Over a white window 4.5 for white text.
pub const LIT: D2D1_COLOR_F = D2D1_COLOR_F { r: 0.11 / 0.38, g: 0.11 / 0.38, b: 0.11 / 0.38, a: 0.38 };
pub const EDGE: D2D1_COLOR_F = D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a: 0.24 };
/// Content padding inside any container.
pub(super) const PAD: f32 = 12.0;
/// DWM's rounded window corner (DWMWCP_ROUND), in 96-DPI px; inner shapes reuse it.
pub(in crate::ui) const CORNER: f32 = 8.0;

pub(super) fn rect(x: f32, y: f32, w: f32, h: f32) -> D2D_RECT_F {
    D2D_RECT_F { left: x, top: y, right: x + w, bottom: y + h }
}

pub(super) fn accent() -> D2D1_COLOR_F {
    let (mut c, mut opaque) = (0u32, BOOL(0));
    // SAFETY: valid out pointers.
    if unsafe { DwmGetColorizationColor(&mut c, &mut opaque) }.is_err() {
        return rgba(0.0, 0.47, 0.84, 1.0);
    }
    let ch = |shift: u32| ((c >> shift) & 0xFF) as f32 / 255.0;
    rgba(ch(16), ch(8), ch(0), 1.0)
}

/// The text font of Windows 11 at its two optical sizes: 14 px, and 12 px.
pub const TEXT: PCWSTR = w!("Segoe UI Variable Text");
pub const SMALL: PCWSTR = w!("Segoe UI Variable Small");

/// Vertically centred single-line text formats at one DPI.
pub(super) struct Fonts {
    /// All of them are the pixel font of the look "BBS 90s". The panel wears that look exactly as long as it has these.
    pub bbs: bool,
    /// 14 px, leading and trailing.
    pub text: IDWriteTextFormat,
    end: IDWriteTextFormat,
    /// 12 px: captions and second lines; centred in the drop zone.
    small: IDWriteTextFormat,
    hint: IDWriteTextFormat,
    /// 16 px centred glyphs of the Windows 11 icon font.
    icon: IDWriteTextFormat,
    /// 10 px arrows of the same font, trailing.
    arrow: IDWriteTextFormat,
    /// 10 px centred: the tick in its circle.
    tick: IDWriteTextFormat,
    /// 16 px: the title of a note.
    title: IDWriteTextFormat,
}

impl Fonts {
    pub(super) fn new(dw: &IDWriteFactory, scale: f32, bbs: bool) -> Result<Fonts> {
        let make = |family, px: f32, align| -> Result<IDWriteTextFormat> {
            if bbs {
                return bbs::font(dw, scale, align);
            }
            // SAFETY: plain DirectWrite factory calls.
            unsafe {
                let f = dw.CreateTextFormat(family, None, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, px * scale, w!("ru-ru"))?;
                f.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
                f.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
                f.SetTextAlignment(align)?;
                let trim = DWRITE_TRIMMING { granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER, ..Default::default() };
                f.SetTrimming(&trim, &dw.CreateEllipsisTrimmingSign(&f)?)?;
                Ok(f)
            }
        };
        Ok(Fonts {
            bbs,
            text: make(TEXT, 14.0, DWRITE_TEXT_ALIGNMENT_LEADING)?,
            end: make(TEXT, 14.0, DWRITE_TEXT_ALIGNMENT_TRAILING)?,
            small: make(SMALL, 12.0, DWRITE_TEXT_ALIGNMENT_LEADING)?,
            hint: make(SMALL, 12.0, DWRITE_TEXT_ALIGNMENT_CENTER)?,
            icon: make(w!("Segoe Fluent Icons"), 16.0, DWRITE_TEXT_ALIGNMENT_CENTER)?,
            arrow: make(w!("Segoe Fluent Icons"), 10.0, DWRITE_TEXT_ALIGNMENT_TRAILING)?,
            tick: make(w!("Segoe Fluent Icons"), 10.0, DWRITE_TEXT_ALIGNMENT_CENTER)?,
            title: make(TEXT, 16.0, DWRITE_TEXT_ALIGNMENT_LEADING)?,
        })
    }

    /// Text of any length, broken into lines of `width`.
    pub(super) fn wrapped(&self, dw: &IDWriteFactory, t: &str, small: bool, width: f32) -> Option<IDWriteTextLayout> {
        let u: Vec<u16> = t.encode_utf16().collect();
        // SAFETY: plain DirectWrite calls.
        unsafe {
            // Room for every line: the ellipsis of the format would cut what goes below the box.
            let l = if self.bbs { bbs::layout(dw, &self.text, t, width, 1.0e6) } else { dw.CreateTextLayout(&u, if small { &self.small } else { &self.text }, width, 1.0e6) }.ok()?;
            let (mut how, mut high, mut base) = Default::default();
            l.GetLineSpacing(&mut how, &mut high, &mut base).ok()?;
            if how == DWRITE_LINE_SPACING_METHOD_UNIFORM {
                // The pixel font: its lines touch each other. Two thirds of a line between them is a whole number for each of its sizes.
                l.SetLineSpacing(how, high * 5.0 / 3.0, base + high / 3.0).ok()?;
            }
            l.SetWordWrapping(DWRITE_WORD_WRAPPING_EMERGENCY_BREAK).ok()?;
            l.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_NEAR).ok()?;
            Some(l)
        }
    }
}

pub(super) fn display_name() -> String {
    let mut buf = [0u16; 256];
    let mut n = buf.len() as u32;
    // SAFETY: buffer and its length in characters.
    if unsafe { GetUserNameExW(NameDisplay, Some(PWSTR(buf.as_mut_ptr())), &mut n) } != 0 && n > 0 {
        return String::from_utf16_lossy(&buf[..n as usize]);
    }
    // Local accounts have no display name.
    std::env::var("USERNAME").unwrap_or_default()
}

fn current_sid() -> Option<String> {
    // SAFETY: token handle closed below; the buffer outlives the SID pointer; the string is LocalFree'd.
    unsafe {
        let mut token = HANDLE::default();
        OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token).ok()?;
        let mut buf = [0u64; 64]; // u64 for TOKEN_USER alignment
        let mut len = 0;
        let r = GetTokenInformation(token, TokenUser, Some(buf.as_mut_ptr() as *mut c_void), size_of_val(&buf) as u32, &mut len);
        let _ = CloseHandle(token);
        r.ok()?;
        let user = &*(buf.as_ptr() as *const TOKEN_USER);
        let mut s = PWSTR::null();
        ConvertSidToStringSidW(user.User.Sid, &mut s).ok()?;
        let out = s.to_string().ok();
        let _ = LocalFree(Some(HLOCAL(s.0 as *mut c_void)));
        out
    }
}

/// The account picture, decoded once into premultiplied BGRA. None → generic glyph.
pub(super) fn load_avatar() -> Option<IWICBitmap> {
    let key = wide(format!(r"SOFTWARE\Microsoft\Windows\CurrentVersion\AccountPicture\Users\{}", current_sid()?));
    let mut path = [0u16; 520];
    let mut size = size_of_val(&path) as u32;
    // SAFETY: registry read into a bounded buffer; WIC calls on the UI thread (COM initialised).
    unsafe {
        RegGetValueW(HKEY_LOCAL_MACHINE, PCWSTR(key.as_ptr()), w!("Image96"), RRF_RT_REG_SZ, None, Some(path.as_mut_ptr() as *mut c_void), Some(&mut size))
            .ok()
            .ok()?;
        let wic: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).ok()?;
        let dec = wic.CreateDecoderFromFilename(PCWSTR(path.as_ptr()), None, GENERIC_READ, WICDecodeMetadataCacheOnDemand).ok()?;
        let conv = wic.CreateFormatConverter().ok()?;
        conv.Initialize(&dec.GetFrame(0).ok()?, &GUID_WICPixelFormat32bppPBGRA, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeMedianCut).ok()?;
        wic.CreateBitmapFromSource(&conv, WICBitmapCacheOnLoad).ok()
    }
}

/// Premultiplied BGRA pixels in rows of `w`.
fn bitmap(t: &ID2D1RenderTarget, px: &[u32], w: u32) -> Result<ID2D1Bitmap> {
    let props = D2D1_BITMAP_PROPERTIES { pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED }, dpiX: 96.0, dpiY: 96.0 };
    let size = D2D_SIZE_U { width: w, height: px.len() as u32 / w.max(1) };
    // SAFETY: the pixels of the whole picture, which D2D copies.
    unsafe { t.CreateBitmap(size, Some(px.as_ptr().cast()), w * 4, &props) }
}

/// How a row looks now, in every look.
pub(super) struct Shown {
    /// Under the pointer, or selected with the keyboard.
    pub hot: bool,
    /// It is being dragged; then it is hot as well.
    pub held: bool,
    /// Its list is open; does the list stand on its left?
    pub open: Option<bool>,
    /// On the page of notes: the field that is typed into.
    pub typing: bool,
    /// On the page of notes: what the sheet shows.
    pub chosen: bool,
    /// Only this part of it is seen.
    pub area: Option<layout::Rect>,
}

impl Panel {
    /// The rows with their state, in the order in which they are drawn, without those that are scrolled out of sight.
    pub(super) fn shown(&self) -> impl Iterator<Item = (Row, Shown)> {
        let page = self.notes.open.then_some(&self.notes);
        // The program being dragged comes last, over the others, at the pointer's height.
        let held = self.drag.and_then(|d| Some((self.hot?, d.top?)));
        let order = self.rows.iter().copied().enumerate().filter(move |&(i, _)| held.is_none_or(|(h, _)| h != i));
        order.chain(held.map(|(i, y)| (i, Row { y, ..self.rows[i] }))).filter_map(move |(i, r)| {
            let hot = self.ahead.map_or(self.hot, |a| a.0) == Some(i) || r.kind == RowKind::Notes && self.icon_hot;
            let area = page.and_then(|n| layout::band(r.kind).map(|b| n.at.bands[b]));
            if area.is_some_and(|a| r.y >= a.y + a.h || r.y + r.h <= a.y) {
                return None;
            }
            let typing = page.is_some_and(|n| r.kind == match n.field { Field::Note => RowKind::Search, Field::Todo => RowKind::AddTodo, Field::Name => RowKind::ListName });
            let chosen = matches!((page, r.kind), (Some(n), RowKind::Note(i)) if Some(&n.entries[i].path) == n.chosen.as_ref());
            // With the pointer on another row nothing stays here, although the list is still there.
            let open = self.open.filter(|&(o, _)| o == i && (self.ahead.is_none() || hot)).map(|(_, on_left)| on_left);
            Some((r, Shown { hot, held: hot && held.is_some(), open, typing, chosen, area }))
        })
    }

    /// The block under the right column, as tall as the left column (down to "All programs").
    pub(super) fn block(&self) -> Option<D2D_RECT_F> {
        let f = self.rows.iter().find(|r| matches!(r.kind, RowKind::Recent | RowKind::PinnedFolder(_) | RowKind::Place(_)))?;
        let a = self.rows.iter().find(|r| r.kind == RowKind::AllPrograms)?;
        let i = (layout::I * self.scale()).round();
        Some(D2D_RECT_F { left: f.x - i, top: f.y - i, right: f.x + f.w + i, bottom: a.y + a.h })
    }

    /// The gaps between groups of the right column: the row above, and the middle.
    pub(super) fn gaps(&self) -> impl Iterator<Item = (Row, f32)> {
        let gap = |p: &&[Row]| p[0].x == p[1].x && matches!(p[1].kind, RowKind::Place(_)) && p[1].y > p[0].y + p[0].h + 1.0;
        self.rows.windows(2).filter(gap).map(|p| (p[0], (p[0].y + p[0].h + p[1].y) / 2.0))
    }

    /// The only pinned program is the recent one being dragged: its place is the drop zone. And whether a release pins now.
    pub(super) fn zone(&self) -> Option<(Row, bool)> {
        let d = self.drag.filter(|d| d.at != d.from && matches!(d.from, RowKind::Frequent(_)) && self.model.pinned.len() == 1)?;
        Some((*self.rows.iter().find(|r| r.kind == d.at)?, d.keep))
    }

    /// How far the content stands inside a row, and the text behind that, px.
    pub(super) fn indent(&self, k: RowKind) -> (f32, f32) {
        // Right rows already sit layout::I inside their block.
        let pad = if matches!(k, RowKind::Recent | RowKind::PinnedFolder(_) | RowKind::Place(_) | RowKind::Todo(_) | RowKind::AddTodo) { PAD - layout::I } else { PAD };
        // Rows with an icon column: the icon at the left edge, the text after it.
        let shift = match k {
            RowKind::PinnedProgram(_) | RowKind::Frequent(_) => 36.0,
            RowKind::Recent | RowKind::PinnedFolder(_) | RowKind::Place(_) | RowKind::Result(_) | RowKind::Explorer | RowKind::Todo(_) | RowKind::AddTodo => 32.0,
            RowKind::Note(_) | RowKind::NotesFolder | RowKind::ListName => 28.0,
            RowKind::Search if self.notes.open => 28.0,
            _ => 0.0,
        };
        (pad * self.scale(), shift * self.scale())
    }

    /// The scroll bars of the page of notes, where there is something to scroll.
    pub(super) fn bars(&self, n: &Notes) -> impl Iterator<Item = D2D_RECT_F> {
        let sc = self.scale();
        (0..2).filter(|&b| n.at.max[b] > 0.0).map(move |b| {
            let a = n.at.bands[b];
            let long = (a.h * a.h / (a.h + n.at.max[b])).max(24.0 * sc);
            // Beside the lists it stands in the gap before the sheet, on the sheet at its edge.
            let x = if b == 0 { a.x + a.w + sc } else { a.x + a.w - 4.0 * sc };
            rect(x, a.y + (a.h - long) * n.at.scroll[b] / n.at.max[b], 3.0 * sc, long)
        })
    }

    pub(super) fn drop_target(&mut self) {
        self.avatar_bmp = None;
        self.bitmaps.clear();
        self.lens_bmps.clear();
        self.target = None;
    }

    /// Hardware by default; software if hardware creation fails or is chosen.
    pub(super) fn ensure_target(&mut self) -> Result<()> {
        if self.target.is_some() {
            return Ok(());
        }
        let make = |ty| {
            let props = D2D1_RENDER_TARGET_PROPERTIES {
                r#type: ty,
                pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
                ..Default::default()
            };
            let hprops = D2D1_HWND_RENDER_TARGET_PROPERTIES {
                hwnd: self.hwnd,
                pixelSize: D2D_SIZE_U { width: self.size.0 as u32, height: self.size.1 as u32 },
                presentOptions: D2D1_PRESENT_OPTIONS_NONE,
            };
            // SAFETY: both property structs outlive the call.
            unsafe { self.d2d.CreateHwndRenderTarget(&props, &hprops) }
        };
        let t = match self.render {
            Render::Hardware if !self.hw_failed => make(D2D1_RENDER_TARGET_TYPE_HARDWARE).or_else(|_| make(D2D1_RENDER_TARGET_TYPE_SOFTWARE))?,
            _ => make(D2D1_RENDER_TARGET_TYPE_SOFTWARE)?,
        };
        // SAFETY: plain calls on the new target. 96 DPI: layout is already in physical pixels.
        unsafe {
            t.SetDpi(96.0, 96.0);
            // ClearType needs an opaque background; ours is transparent over acrylic.
            t.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
        }
        self.target = Some(t);
        Ok(())
    }

    /// Draw; on a lost device (D2DERR_RECREATE_TARGET) recreate the target and draw once more.
    pub(super) fn paint(&mut self) {
        if let Err(e) = self.ensure_target() {
            return report("render target", Err(e));
        }
        self.sync_icons();
        match self.draw() {
            Err(e) if e.code() == D2DERR_RECREATE_TARGET => {
                self.drop_target();
                let mut r = self.redraw();
                if matches!(&r, Err(e) if e.code() == D2DERR_RECREATE_TARGET) {
                    // A fresh target is lost again: stop recreating hardware on every paint.
                    self.hw_failed = true;
                    self.drop_target();
                    r = self.redraw();
                }
                report("redraw", r);
            }
            r => report("draw", r),
        }
    }

    /// Draw on a fresh target; its icon bitmaps are remade first.
    fn redraw(&mut self) -> Result<()> {
        self.ensure_target()?;
        self.sync_icons();
        self.draw()
    }

    /// Shell parsing name and size of a row's icon: 24 px on the left, 20 px on the right (at DPI).
    pub(super) fn icon_key(&self, k: RowKind) -> Option<Key> {
        let (name, px) = match k {
            RowKind::PinnedProgram(i) => (self.model.pinned[i].target.clone(), 24.0),
            RowKind::Frequent(i) => (menus::launch_target(&self.model.frequent[i].launch), 24.0),
            // Windows' own folder of recent files, for its icon only.
            RowKind::Recent => ("shell:Recent".into(), 20.0),
            RowKind::PinnedFolder(i) => (self.model.folders[i].path.to_string_lossy().into_owned(), 20.0),
            // The row opens This PC but shows Explorer's own icon.
            RowKind::Place(Place::Explorer) | RowKind::Explorer => (std::env::var("WINDIR").ok()? + r"\explorer.exe", 20.0),
            RowKind::Place(Place::RecycleBin) => (RECYCLE_BIN.into(), 20.0),
            RowKind::Place(p @ (Place::Terminal | Place::Screenshot)) => (menus::launch_target(&self.place_launch(p)?), 20.0),
            RowKind::Result(i) => match self.results[i].kind {
                EntryKind::App => (menus::launch_target(self.model.launches.get(&self.results[i].id)?), 20.0),
                EntryKind::Setting => (SETTINGS_APP.into(), 20.0),
            },
            RowKind::Place(p @ (Place::Browser | Place::Editor)) => (menus::launch_target(&self.handler(p)?.launch), if self.fonts.bbs { 20.0 } else { 24.0 }),
            RowKind::Place(Place::Settings) => (SETTINGS_APP.into(), 20.0),
            // The Run CLSID has no parsing name for an icon; the per-user Start menu ships a Run shortcut.
            RowKind::Place(Place::Run) => (std::env::var("APPDATA").ok()? + r"\Microsoft\Windows\Start Menu\Programs\System Tools\Run.lnk", 20.0),
            _ => return None,
        };
        Some((name, (px * self.scale()).round() as u32))
    }

    /// Makes D2D bitmaps for the account picture, the rim and cached row icons, and asks the worker for missing ones; never extracts here.
    pub(super) fn sync_icons(&mut self) {
        if self.avatar_bmp.is_none() {
            self.avatar_bmp = self.face();
        }
        if let (true, Some(t)) = (self.lens_bmps.is_empty(), &self.target) {
            // All or none: a rim with a side missing would look broken.
            self.lens_bmps = self.lens.iter().map(|p| bitmap(t, &p.px, p.w)).collect::<Result<_>>().unwrap_or_default();
        }
        // A missing folder keeps its cached icon but asks for none: a dead share would hold up the worker for 20 s.
        let missing = |k| matches!(k, RowKind::PinnedFolder(f) if !self.model.folder_info[f].1);
        for (k, missing) in self.rows.iter().filter_map(|r| Some((self.icon_key(r.kind)?, missing(r.kind)))).collect::<Vec<_>>() {
            if self.bitmaps.contains_key(&k) {
                continue;
            }
            match icons::cached(&k) {
                Some(h) => {
                    if let Some(b) = self.d2d_bitmap(h) {
                        let hue = icons::hue(&k);
                        self.bitmaps.insert(k, (b, hue));
                    }
                }
                None if missing => {}
                None => icons::request(self.hwnd, k, false),
            }
        }
    }

    fn wic(&mut self) -> Option<&IWICImagingFactory> {
        if self.wic.is_none() {
            // SAFETY: COM is initialised on the UI thread.
            self.wic = unsafe { CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER) }.ok();
        }
        self.wic.as_ref()
    }

    fn d2d_bitmap(&mut self, h: HBITMAP) -> Option<ID2D1Bitmap> {
        if self.fonts.bbs {
            let (px, w) = light::pixels(h);
            return bitmap(self.target.as_ref()?, &bbs::dotted(&px, w, self.scale()), w as u32).ok();
        }
        // SAFETY: a live bitmap from the icon cache; WIC copies it, D2D copies the WIC bitmap.
        unsafe {
            let wb = self.wic()?.CreateBitmapFromHBITMAP(h, HPALETTE::default(), WICBitmapUsePremultipliedAlpha).ok()?;
            self.target.as_ref()?.CreateBitmapFromWicBitmap(&wb, None).ok()
        }
    }

    /// The account picture for the target; in the look "BBS 90s" with one pixel for each dot it is drawn in.
    fn face(&mut self) -> Option<ID2D1Bitmap> {
        let mut picture: IWICBitmapSource = self.avatar.as_ref()?.cast().ok()?;
        // SAFETY: plain WIC and D2D calls on live objects.
        unsafe {
            if self.fonts.bbs {
                let dots = (40.0 * self.scale() / bbs::fine_dot(self.scale())) as u32;
                let small = self.wic()?.CreateBitmapScaler().ok()?;
                small.Initialize(&picture, dots, dots, WICBitmapInterpolationModeFant).ok()?;
                picture = small.cast().ok()?;
            }
            self.target.as_ref()?.CreateBitmapFromWicBitmap(&picture, None).ok()
        }
    }

    fn draw(&self) -> Result<()> {
        let Some(t) = &self.target else { return Ok(()) };
        // SAFETY: D2D calls on the UI thread that owns the target; EndDraw always follows BeginDraw.
        unsafe {
            t.BeginDraw();
            let r = self.draw_content(t);
            t.EndDraw(None, None).and(r)
        }
    }

    pub(super) fn label(&self, k: RowKind) -> &str {
        match k {
            RowKind::Search => s::SEARCH_PLACEHOLDER.get(),
            RowKind::Result(i) => &self.results[i].name,
            RowKind::Explorer => &self.explorer_row,
            RowKind::PinnedProgram(i) => &self.model.pinned[i].name,
            RowKind::Frequent(i) => &self.model.frequent[i].name,
            RowKind::AllPrograms => s::ALL_PROGRAMS.get(),
            RowKind::Recent => s::RECENT_FILES.get(),
            RowKind::PinnedFolder(i) => &self.model.folder_info[i].0,
            RowKind::Place(Place::Explorer) => s::EXPLORER.get(),
            RowKind::Place(Place::Browser) => s::BROWSER.get(),
            RowKind::Place(Place::Editor) => s::EDITOR.get(),
            RowKind::Place(Place::RecycleBin) => s::RECYCLE_BIN.get(),
            RowKind::Place(Place::Terminal) => self.terminal().1,
            RowKind::Place(Place::Screenshot) => s::SCREENSHOT.get(),
            RowKind::Place(Place::Settings) => s::SETTINGS.get(),
            RowKind::Place(Place::Run) => s::RUN.get(),
            RowKind::Lock => "\u{E72E}",
            RowKind::Sleep => "\u{E708}",
            RowKind::Power => s::POWER.get(),
            RowKind::Notes if self.notes.open => s::NOTES_BACK.get(),
            RowKind::Notes => s::NOTES_TIP.get(),
            RowKind::NewList | RowKind::ListName => s::NEW_LIST.get(),
            RowKind::Note(i) => &self.notes.entries[i].name,
            RowKind::NotesFolder => s::OPEN_NOTES.get(),
            RowKind::OpenNote => s::OPEN_IN_EDITOR.get(),
            RowKind::Todo(i) => match &self.notes.body {
                Some(Body::Todos { items, .. }) => &items[i].text,
                _ => "",
            },
            RowKind::AddTodo => s::ANOTHER_TODO.get(),
        }
    }

    /// The dimmed second line: a program's description, or which program is the default browser or editor.
    pub(super) fn sub_label(&self, k: RowKind) -> Option<&str> {
        match k {
            RowKind::PinnedProgram(i) => self.model.descs.get(&self.model.pinned[i].id).map(String::as_str),
            RowKind::Frequent(i) => self.model.frequent[i].desc.as_deref(),
            RowKind::Place(p) => self.handler(p).map(|h| h.name.as_str()),
            _ => None,
        }
    }

    unsafe fn draw_content(&self, t: &ID2D1HwndRenderTarget) -> Result<()> {
        if self.fonts.bbs {
            // SAFETY: as below.
            return unsafe { self.draw_bbs(t) };
        }
        let sc = self.scale();
        // SAFETY: caller is between BeginDraw and EndDraw on the UI thread.
        unsafe {
            t.Clear(Some(&rgba(0.0, 0.0, 0.0, 0.0)));
            let white = t.CreateSolidColorBrush(&rgba(1.0, 1.0, 1.0, 1.0), None)?;
            // The light at the bottom and the shading of the blocks make the ground brighter: less dimmed there, for the same contrast.
            let dim = t.CreateSolidColorBrush(&rgba(1.0, 1.0, 1.0, if light::on() { 0.88 } else { DIM }), None)?;
            let line = t.CreateSolidColorBrush(&rgba(1.0, 1.0, 1.0, 0.12), None)?;
            let accent = t.CreateSolidColorBrush(&self.accent, None)?;
            // A dragged row: opaque, so that the rows beneath do not show through, over a soft shadow.
            let lifted = t.CreateSolidColorBrush(&rgba(0.24, 0.24, 0.255, 1.0), None)?;
            let shade = t.CreateSolidColorBrush(&rgba(0.0, 0.0, 0.0, 0.08), None)?;
            let text = |s: &str, fmt: &IDWriteTextFormat, r: D2D_RECT_F, b: &ID2D1SolidColorBrush| {
                let u: Vec<u16> = s.encode_utf16().collect();
                t.DrawText(&u, fmt, &r, b, D2D1_DRAW_TEXT_OPTIONS_CLIP, DWRITE_MEASURING_MODE_NATURAL);
            };
            // Buttons, the field and the right block share the window's own corner radius.
            let shape = |r: D2D_RECT_F| D2D1_ROUNDED_RECT { rect: r, radiusX: CORNER * sc, radiusY: CORNER * sc };
            let fill = |r: D2D_RECT_F, b: &ID2D1SolidColorBrush| t.FillRoundedRectangle(&shape(r), b);
            // Controls: a faint face and rim, both brighter when hot; the focused field gets the brightest rim.
            let brush = |a: f32| t.CreateSolidColorBrush(&rgba(1.0, 1.0, 1.0, a), None);
            let (face, edge, edge_focus) = (brush(0.08)?, brush(0.16)?, brush(0.32)?);
            let (lit, edge_hot) = (t.CreateSolidColorBrush(&LIT, None)?, t.CreateSolidColorBrush(&EDGE, None)?);
            let over: ID2D1DeviceContext = t.cast()?;
            let pen = light::pen(sc);
            // The rim lies inside: Power's list covers its button exactly, and nothing may stick out.
            let inner = |r: D2D_RECT_F| D2D_RECT_F { left: r.left + pen / 2.0, top: r.top + pen / 2.0, right: r.right - pen / 2.0, bottom: r.bottom - pen / 2.0 };
            let rim = |r: D2D_RECT_F, b: &ID2D1Brush| {
                // The curve of its outer edge is that of the shape itself.
                let round = if light::on() { CORNER * sc - pen / 2.0 } else { CORNER * sc };
                t.DrawRoundedRectangle(&D2D1_ROUNDED_RECT { rect: inner(r), radiusX: round, radiusY: round }, b, pen, None)
            };
            let control = |r: D2D_RECT_F, face: &ID2D1SolidColorBrush, edge: &ID2D1SolidColorBrush, hot: bool| -> Result<()> {
                if light::on() {
                    // How bright the edge is at the top left, in between and at the bottom right.
                    let [a, b, c] = match edge.GetColor().a {
                        a if a > 0.5 => [0.85, 0.55, 0.70],
                        a if a > 0.3 => [0.62, 0.24, 0.42],
                        _ => [0.42, 0.10, 0.27],
                    };
                    let (w, h) = (r.right - r.left, r.bottom - r.top);
                    // A large block is shaded at its ends only.
                    let shading = if h > 100.0 * sc { [(0.0, 0.063), (0.12, 0.06), (0.9, 0.05), (1.0, 0.072)] } else { light::SHADE[hot as usize] };
                    let face = light::line(t, 1.0, (0.0, r.top), (0.0, r.bottom), &shading)?;
                    t.FillRoundedRectangle(&shape(r), &face);
                    rim(r, &light::line(t, 1.0, (r.left, r.top), (r.left + w.min(h) * 0.6, r.bottom), &[(0.0, a), (0.45, b), (1.0, c)])?.cast()?);
                    return Ok(());
                }
                fill(inner(r), face);
                rim(r, edge);
                Ok(())
            };
            // What the pointer is on. `at`: where the light stands; `control`: it has a shading under it.
            let lit_up = |r: D2D_RECT_F, hue: Option<D2D1_COLOR_F>, at: f32, control: bool| -> Result<()> {
                if light::on() {
                    let (fill, edge) = light::glow(t, r, hue, at, [0.0; 2], control)?;
                    t.FillRoundedRectangle(&shape(r), &fill);
                    rim(r, &edge);
                    return Ok(());
                }
                over.SetPrimitiveBlend(D2D1_PRIMITIVE_BLEND_COPY);
                fill(r, &lit);
                over.SetPrimitiveBlend(D2D1_PRIMITIVE_BLEND_SOURCE_OVER);
                rim(r, &edge_hot);
                Ok(())
            };
            let hline = |x0: f32, x1: f32, y: f32| t.DrawLine(Vector2 { x: x0, y }, Vector2 { x: x1, y }, &line, 1.0, None);

            // A light dark wash keeps white text readable over bright wallpapers.
            let wash = t.CreateSolidColorBrush(&rgba(0.0, 0.0, 0.0, WASH), None)?;
            t.FillRectangle(&rect(0.0, 0.0, self.size.0 as f32, self.size.1 as f32), &wash);
            for (b, p) in self.lens_bmps.iter().zip(&self.lens) {
                t.DrawBitmap(b, Some(&p.at), 1.0, D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, None);
            }
            if let Some(r) = self.block() {
                control(r, &face, &edge, false)?;
            }

            // Header: avatar (or an accent disc) and display name.
            let (cx, cy, rad) = ((PAD + 20.0) * sc, (PAD + 20.0) * sc, 20.0 * sc);
            let disc = D2D1_ELLIPSE { point: Vector2 { x: cx, y: cy }, radiusX: rad, radiusY: rad };
            match &self.avatar_bmp {
                Some(b) => {
                    let bb = t.CreateBitmapBrush(b, None, None)?;
                    let sz = b.GetSize();
                    bb.SetTransform(&(Matrix3x2::scale(2.0 * rad / sz.width, 2.0 * rad / sz.height) * Matrix3x2::translation(cx - rad, cy - rad)));
                    t.FillEllipse(&disc, &bb);
                }
                None => t.FillEllipse(&disc, &accent),
            }
            let name_x = cx + rad + PAD * sc;
            text(&self.name, &self.fonts.text, rect(name_x, cy - rad, self.rows.iter().find(|r| r.kind == RowKind::Notes).map_or(self.size.0 as f32, |r| r.x) - name_x - PAD * sc, 2.0 * rad), &white);
            let page = self.notes.open.then_some(&self.notes);
            if let Some(n) = page {
                self.draw_page(t, n, &white, &dim, &|r| control(r, &face, &edge, false))?;
            }
            // A line of typed text. A long one shows its end, where one types; breaks stand as "…".
            let typed = |q: &SearchBox, hint: &str, faint: &ID2D1SolidColorBrush, on: bool, tr: D2D_RECT_F| -> Result<()> {
                let caret = |x: f32| t.FillRectangle(&rect(x, tr.top + 8.0 * sc, 1.0 * sc, tr.bottom - tr.top - 16.0 * sc), &white);
                let on = on && self.caret == Some(true);
                if q.text().is_empty() {
                    text(hint, &self.fonts.text, tr, faint);
                    if on {
                        caret(tr.left);
                    }
                    return Ok(());
                }
                // More characters than any field shows.
                let skip = if page.is_some() { q.text().chars().count().saturating_sub(300) } else { 0 };
                let u: Vec<u16> = q.text().chars().skip(skip).map(|c| if c == '\n' { '…' } else { c }).collect::<String>().encode_utf16().collect();
                let l = self.dw.CreateTextLayout(&u, &self.fonts.text, 1.0e4, tr.bottom - tr.top)?;
                let mut m = DWRITE_TEXT_METRICS::default();
                l.GetMetrics(&mut m)?;
                let width = m.widthIncludingTrailingWhitespace;
                let end = (tr.left + width).min(tr.right);
                if q.selected() {
                    t.FillRectangle(&rect(tr.left, tr.top + 6.0 * sc, end - tr.left, tr.bottom - tr.top - 12.0 * sc), &accent);
                } else if on {
                    caret(end);
                }
                // shortcut: the caret is always at the end; no horizontal scroll, long text is clipped.
                if page.is_none() {
                    text(q.text(), &self.fonts.text, tr, &white);
                } else {
                    t.PushAxisAlignedClip(&tr, D2D1_ANTIALIAS_MODE_ALIASED);
                    t.DrawTextLayout(Vector2 { x: end - width, y: tr.top }, &l, &white, D2D1_DRAW_TEXT_OPTIONS_NONE);
                    t.PopAxisAlignedClip();
                }
                Ok(())
            };
            let edge_typing = brush(0.6)?;

            // Captions fill the bands the layout left above the two program sections; a dragged row covers them.
            for (kind, caption) in [(RowKind::PinnedProgram(0), s::PINNED.get()), (RowKind::Frequent(0), s::RECENT.get())] {
                if let Some(r) = self.rows.iter().find(|r| r.kind == kind) {
                    let h = layout::CAPTION * sc;
                    text(caption, &self.fonts.small, rect(r.x + PAD * sc, r.y - h, r.w - 2.0 * PAD * sc, h), &dim);
                }
            }
            if let Some((r, keep)) = self.zone() {
                let dash = D2D1_STROKE_STYLE_PROPERTIES { dashStyle: D2D1_DASH_STYLE_DASH, ..Default::default() };
                let zone = shape(rect(r.x + sc, r.y + sc, r.w - 2.0 * sc, r.h - 2.0 * sc));
                t.FillRoundedRectangle(&zone, &face);
                t.DrawRoundedRectangle(&zone, if keep { &white } else { &edge_focus }, 1.5 * sc, &self.d2d.CreateStrokeStyle(&dash, None)?);
                text(s::PIN_ZONE.get(), &self.fonts.hint, rect(r.x + PAD * sc, r.y, r.w - 2.0 * PAD * sc, r.h), &dim);
            }

            for (r, Shown { hot, held, open, typing, chosen, area }) in self.shown() {
                if let Some(a) = area {
                    t.PushAxisAlignedClip(&rect(a.x, a.y, a.w, a.h), D2D1_ANTIALIAS_MODE_ALIASED);
                }
                let whole = rect(r.x, r.y, r.w, r.h);
                let (p, shift) = self.indent(r.kind);
                // Dimmed text would be too faint on a highlight.
                let quiet = if hot || chosen || open.is_some() { &white } else { &dim };
                // The earlier look does not light up the field.
                let light_x = self.ahead.map(|a| a.1).or(self.light_x);
                let pointed = light::on() && hot && light_x.is_some();
                let faint = if pointed { &white } else { &dim };
                let label = rect(r.x + p + shift, r.y, r.w - 2.0 * p - shift, r.h);
                let icon = self.icon_key(r.kind).and_then(|k| Some((self.bitmaps.get(&k)?, k.1 as f32)));
                let hue = icon.and_then(|(b, _)| b.1);
                // Without the pointer the light stands at the icon, on a small button in its middle.
                let still = r.x + (p + if shift > 32.0 * sc { 12.0 } else { 10.0 } * sc).min(r.w / 2.0);
                let at = light_x.filter(|_| hot).unwrap_or(still);
                let light = |r| lit_up(r, hue, at, false);
                // Under the pointer the light lies over the control; in the earlier look it takes its place.
                let shaded = |edge: &ID2D1SolidColorBrush, hot: bool| -> Result<()> {
                    if !hot || light::on() {
                        control(whole, &face, edge, hot)?;
                    }
                    if hot { lit_up(whole, hue, at, true) } else { Ok(()) }
                };
                // Row backgrounds go under the icon, so a hover never washes it out. The row rect is the drawn rect.
                match (r.kind, open) {
                    (_, Some(on_left)) => {
                        // One shape with its list: the side where they meet lies outside the clip.
                        let far = 2.0 * CORNER * sc;
                        let (left, right) = layout::opened(&r, sc, pen);
                        let whole = if on_left { D2D_RECT_F { left, ..whole } } else { D2D_RECT_F { right, ..whole } };
                        let long = if on_left { D2D_RECT_F { left: whole.left - far, ..whole } } else { D2D_RECT_F { right: whole.right + far, ..whole } };
                        t.PushAxisAlignedClip(&whole, D2D1_ANTIALIAS_MODE_ALIASED);
                        if light::on() {
                            let control = r.kind == RowKind::AllPrograms;
                            t.FillRoundedRectangle(&shape(long), &light::dusk(t, if on_left { whole.left } else { whole.right }, on_left, sc)?);
                            let end = light::FADE.0 * sc;
                            let ends = if on_left { [end, 0.0] } else { [0.0, end] };
                            let (glow, edge) = light::glow(t, whole, hue, at, ends, control)?;
                            let shade = light::line(t, 1.0, (0.0, r.y), (0.0, r.y + r.h), &light::SHADE[1])?;
                            light::faded(t, whole, ends, || {
                                if control {
                                    t.FillRoundedRectangle(&shape(long), &shade);
                                }
                                t.FillRoundedRectangle(&shape(long), &glow);
                            })?;
                            rim(long, &edge);
                        } else {
                            lit_up(long, None, 0.0, false)?;
                        }
                        t.PopAxisAlignedClip();
                    }
                    // The brighter rim is where the keyboard is: in a field or on a row.
                    _ if typing => shaded(if self.notes.keys { &edge } else { &edge_typing }, pointed)?,
                    (RowKind::Search, _) => shaded(if page.is_some() { &edge } else { &edge_focus }, pointed)?,
                    (RowKind::Notes, _) => shaded(&edge, hot || page.is_some())?,
                    _ if page.is_some() && hot && self.notes.keys => {
                        light(whole)?;
                        rim(whole, &edge_typing);
                    }
                    (RowKind::Note(_), _) if chosen => light(whole)?,
                    (RowKind::AllPrograms | RowKind::Lock | RowKind::Sleep | RowKind::Power, _) => shaded(&edge, hot)?,
                    _ if held => {
                        for n in 1..=6 {
                            let e = n as f32 * sc;
                            let shadow = D2D_RECT_F { left: whole.left - e, top: whole.top - e, right: whole.right + e, bottom: whole.bottom + 2.0 * e };
                            fill(shadow, &shade);
                        }
                        fill(whole, &lifted);
                        t.DrawRoundedRectangle(&shape(whole), &edge_hot, 1.0, None);
                    }
                    _ if hot => light(whole)?,
                    _ => {}
                }
                if let Some(((b, _), px)) = icon {
                    let top = (r.y + (r.h - px) / 2.0).floor();
                    t.DrawBitmap(b, Some(&rect((r.x + p).round(), top, px, px)), 1.0, D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, None);
                }
                match r.kind {
                    RowKind::Search if page.is_none() => typed(&self.search, s::SEARCH_PLACEHOLDER.get(), faint, true, label)?,
                    RowKind::Search | RowKind::AddTodo | RowKind::ListName => {
                        let (field, glyph) = match r.kind {
                            RowKind::Search => (Field::Note, "\u{E70F}"),
                            RowKind::AddTodo => (Field::Todo, "\u{E710}"),
                            _ => (Field::Name, "\u{E9D5}"),
                        };
                        let (q, hint) = self.notes.shown(field);
                        text(glyph, &self.fonts.icon, rect(r.x + p, r.y, 16.0 * sc, r.h), &white);
                        typed(q, hint, faint, typing, label)?;
                    }
                    RowKind::Notes => text("\u{E70B}", &self.fonts.icon, whole, &white),
                    RowKind::NewList => text("\u{E710}", &self.fonts.icon, whole, &white),
                    RowKind::OpenNote => text("\u{E8A7}", &self.fonts.icon, whole, &white),
                    RowKind::NotesFolder => {
                        text("\u{E838}", &self.fonts.icon, rect(r.x + p, r.y, 16.0 * sc, r.h), &white);
                        text(self.label(r.kind), &self.fonts.text, label, &white);
                    }
                    RowKind::Note(n) => {
                        let e = &self.notes.entries[n];
                        text(if e.todo { "\u{E9D5}" } else { "\u{E8A5}" }, &self.fonts.icon, rect(r.x + p, r.y, 16.0 * sc, r.h), &white);
                        let (mid, w) = (r.y + r.h / 2.0, label.right - label.left);
                        text(&e.name, &self.fonts.text, rect(label.left, mid - 18.0 * sc, w, 19.0 * sc), &white);
                        text(&notes::about(e), &self.fonts.small, rect(label.left, mid + sc, w, 16.0 * sc), quiet);
                    }
                    RowKind::Todo(n) => {
                        let done = matches!(&self.notes.body, Some(Body::Todos { items, .. }) if items[n].done);
                        let ring = D2D1_ELLIPSE { point: Vector2 { x: r.x + p + 8.0 * sc, y: r.y + r.h / 2.0 }, radiusX: 7.5 * sc, radiusY: 7.5 * sc };
                        if done {
                            t.FillEllipse(&ring, &white);
                            text("\u{E73E}", &self.fonts.tick, rect(r.x + p, r.y, 16.0 * sc, r.h), &lifted);
                        } else {
                            t.DrawEllipse(&ring, &white, 1.2 * sc, None);
                        }
                        let u: Vec<u16> = self.label(r.kind).encode_utf16().collect();
                        let l = self.dw.CreateTextLayout(&u, &self.fonts.text, label.right - label.left, r.h)?;
                        l.SetStrikethrough(done, DWRITE_TEXT_RANGE { startPosition: 0, length: u.len() as u32 })?;
                        t.DrawTextLayout(Vector2 { x: label.left, y: label.top }, &l, if done { quiet } else { &white }, D2D1_DRAW_TEXT_OPTIONS_CLIP);
                    }
                    RowKind::Result(i) => {
                        text(self.label(r.kind), &self.fonts.text, label, &white);
                        if self.results[i].kind == EntryKind::Setting {
                            text(s::SETTING_TAG.get(), &self.fonts.end, label, quiet);
                        }
                    }
                    RowKind::Lock | RowKind::Sleep => text(self.label(r.kind), &self.fonts.icon, whole, &white),
                    RowKind::Power => {
                        text("\u{E7E8}", &self.fonts.icon, rect(r.x + p, r.y, 16.0 * sc, r.h), &white);
                        text(self.label(r.kind), &self.fonts.text, rect(r.x + p + 24.0 * sc, r.y, r.w - 2.0 * p - 24.0 * sc, r.h), &white);
                        text("\u{E70D}", &self.fonts.arrow, rect(r.x, r.y, r.w - p, r.h), &white);
                    }
                    RowKind::PinnedFolder(f) if !self.model.folder_info[f].1 => {
                        text(&format!("{} {}", self.model.folder_info[f].0, s::NOT_FOUND.get()), &self.fonts.text, label, quiet);
                    }
                    k => {
                        let arrow = matches!(k, RowKind::AllPrograms | RowKind::Recent | RowKind::PinnedFolder(_));
                        match self.sub_label(k) {
                            // Two lines: the name, and what it is dimmed beneath it.
                            Some(sub) => {
                                let (mid, w) = (r.y + r.h / 2.0, label.right - label.left);
                                text(self.label(k), &self.fonts.text, rect(label.left, mid - 18.0 * sc, w, 19.0 * sc), &white);
                                text(sub, &self.fonts.small, rect(label.left, mid + sc, w, 16.0 * sc), quiet);
                            }
                            None => text(self.label(k), &self.fonts.text, D2D_RECT_F { right: label.right - if arrow { 16.0 * sc } else { 0.0 }, ..label }, &white),
                        }
                        if arrow {
                            text("\u{E76C}", &self.fonts.arrow, label, &white);
                        }
                    }
                }
                if area.is_some() {
                    t.PopAxisAlignedClip();
                }
            }
            if let Some(n) = page {
                for bar in self.bars(n) {
                    t.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: bar, radiusX: 1.5 * sc, radiusY: 1.5 * sc }, &brush(0.55)?);
                }
                if let Some(l) = &n.err_text {
                    let e = n.at.error;
                    let r = rect(e.x, e.y, e.w, e.h);
                    fill(inner(r), &t.CreateSolidColorBrush(&rgba(0.353, 0.165, 0.2, 1.0), None)?);
                    rim(r, &edge_focus);
                    let mut m = DWRITE_TEXT_METRICS::default();
                    l.GetMetrics(&mut m)?;
                    t.DrawTextLayout(Vector2 { x: e.x + PAD * sc, y: (e.y + (e.h - m.height) / 2.0).round() }, l, &white, D2D1_DRAW_TEXT_OPTIONS_NONE);
                }
            }
            if self.tip
                && let Some(r) = self.rows.iter().find(|r| r.kind == RowKind::Notes)
                && let Some(l) = self.fonts.wrapped(&self.dw, self.label(RowKind::Notes), true, 1.0e4)
            {
                let mut m = DWRITE_TEXT_METRICS::default();
                l.GetMetrics(&mut m)?;
                let (w, h) = ((m.width + 20.0 * sc).ceil(), (28.0 * sc).round());
                let b = rect(r.x + r.w - 4.0 * sc - w, r.y + r.h + 6.0 * sc, w, h);
                let tip = |r, k: f32| D2D1_ROUNDED_RECT { rect: r, radiusX: k * sc, radiusY: k * sc };
                t.FillRoundedRectangle(&tip(b, 4.0), &t.CreateSolidColorBrush(&rgba(0.169, 0.169, 0.169, 1.0), None)?);
                t.DrawRoundedRectangle(&tip(inner(b), 4.0), &t.CreateSolidColorBrush(&rgba(0.271, 0.271, 0.271, 1.0), None)?, 1.0, None);
                t.DrawTextLayout(Vector2 { x: b.left + 10.0 * sc, y: b.top + (h - m.height) / 2.0 }, &l, &white, D2D1_DRAW_TEXT_OPTIONS_NONE);
            }
            // A separator in every gap between groups of the right column.
            for (r, y) in self.gaps() {
                let q = self.indent(r.kind).0;
                hline(r.x + q, r.x + r.w - q, y.floor() + 0.5);
            }
        }
        Ok(())
    }

    /// Under the rows of the page: the sheet with its title and text, the captions and hints.
    unsafe fn draw_page(&self, t: &ID2D1HwndRenderTarget, n: &Notes, white: &ID2D1SolidColorBrush, dim: &ID2D1SolidColorBrush, block: &dyn Fn(D2D_RECT_F) -> Result<()>) -> Result<()> {
        let sc = self.scale();
        let (at, pad) = (&n.at, PAD * sc);
        // SAFETY: as in `draw_content`.
        unsafe {
            let text = |s: &str, fmt: &IDWriteTextFormat, r: D2D_RECT_F, b: &ID2D1SolidColorBrush| {
                let u: Vec<u16> = s.encode_utf16().collect();
                t.DrawText(&u, fmt, &r, b, D2D1_DRAW_TEXT_OPTIONS_CLIP, DWRITE_MEASURING_MODE_NATURAL);
            };
            let clip = |r: layout::Rect| t.PushAxisAlignedClip(&rect(r.x, r.y, r.w, r.h), D2D1_ANTIALIAS_MODE_ALIASED);
            let sheet = at.sheet;
            block(rect(sheet.x, sheet.y, sheet.w, sheet.h))?;
            if let (Some(e), Some(b)) = (n.entry(), self.rows.iter().find(|r| r.kind == RowKind::OpenNote)) {
                text(&e.name, &self.fonts.title, rect(sheet.x + pad, b.y, b.x - sheet.x - 1.5 * pad, b.h), white);
            }
            clip(at.bands[1]);
            let top = at.bands[1].y - at.scroll[1];
            match &n.body {
                Some(Body::Text { .. }) => {
                    if let Some(l) = &n.text {
                        t.DrawTextLayout(Vector2 { x: sheet.x + pad, y: top }, l, white, D2D1_DRAW_TEXT_OPTIONS_NONE);
                    }
                }
                Some(Body::Todos { more: true, .. }) => {
                    let end = self.rows.iter().rfind(|r| matches!(r.kind, RowKind::Todo(_))).map_or(top, |r| r.y + r.h);
                    text(s::MORE_IN_EDITOR.get(), &self.fonts.text, rect(sheet.x + pad, end, sheet.w - 2.0 * pad, 40.0 * sc), dim);
                }
                _ => {}
            }
            t.PopAxisAlignedClip();
            clip(at.bands[0]);
            let left = at.bands[0];
            let line = |s: &str, y: f32| text(s, &self.fonts.small, rect(left.x + pad, y, left.w - 2.0 * pad, layout::CAPTION * sc), dim);
            if n.loaded {
                line(s::TODOS.get(), at.captions[0]);
                line(s::NOTES.get(), at.captions[1]);
            } else if n.slow {
                line(s::READING_NOTES.get(), at.captions[0]);
            }
            if n.loaded
                && n.entries.iter().all(|e| e.todo)
                && let Some(l) = self.fonts.wrapped(&self.dw, s::NO_NOTES.get(), false, left.w - 2.0 * pad)
            {
                t.DrawTextLayout(Vector2 { x: left.x + pad, y: at.captions[1] + layout::CAPTION * sc }, &l, dim, D2D1_DRAW_TEXT_OPTIONS_NONE);
            }
            t.PopAxisAlignedClip();
        }
        Ok(())
    }
}
