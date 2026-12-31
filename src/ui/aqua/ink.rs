//! Words, icons and signs of a sheet as a picture with transparency, by Direct2D. It is drawn finer than the screen: the capsule makes
//! the words larger.

use windows::Foundation::Numerics::{Matrix3x2, Vector2};
use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::Graphics::Dxgi::IDXGISurface;
use windows::Win32::UI::Shell::SHCreateMemStream;
use windows::core::*;

use super::gpu::{FORMAT, Gpu, Pic};
use super::state::Span;
use super::{Drawn, End, Icon, Kind, Plate, Row, Scene, Sign, UNIT, Zone, attempt};
use crate::ui::light;
use crate::ui::panel::{SMALL, TEXT};

/// The picture of the words of one sheet. `at`: its top left texel in the picture of all words.
pub struct Page {
    pub pic: Pic,
    pub at: [f32; 2],
}

/// How many texels a px has. Small text needs more of them.
pub fn fine(scale: f32) -> f32 {
    (2.4 / scale).clamp(1.2, 2.0)
}

/// Captions, second lines and notes. The bright water leaves less room for a dimmed white.
fn dim(bright: bool) -> f32 {
    if bright { 1.0 } else { 0.88 }
}

/// A sign on the water: a little lighter, over the bright one as light as it takes to be seen on blue. A `thin` one is lighter still, as
/// none of its pixels is covered whole.
fn on_water(c: [f32; 3], bright: bool, thin: bool) -> [f32; 3] {
    let white = |c: [f32; 3], t: f32| c.map(|v| v + (1.0 - v) * t);
    let mut c = white(c.map(|v| if v.is_finite() { v.clamp(0.0, 1.0) } else { 1.0 }), 0.1);
    while light::luminance(c) < if bright { 0.68 } else { 0.3 } + if thin { 0.12 } else { 0.0 } {
        c = white(c, 0.06);
    }
    c
}

struct Pen<'a> {
    g: &'a Gpu,
    /// px at 100 % and at this text size.
    unit: f32,
    text: f32,
    big: IDWriteTextFormat,
    little: IDWriteTextFormat,
    white: ID2D1SolidColorBrush,
    dim: ID2D1SolidColorBrush,
    off: ID2D1SolidColorBrush,
    bright: bool,
}

/// What a sheet has to say.
pub enum Says<'a> {
    /// And the row that is being dragged.
    Panel(&'a Scene, Option<usize>),
    List(&'a [Row], f32),
}

/// Draws a page for the sheet at `at` (px of the screen). `corner`: the top left corner of the canvas on the screen. Returns also the places of
/// the words, in drawing units from `window`.
pub fn page(g: &Gpu, says: Says, at: RECT, corner: (i32, i32), window: (i32, i32), scale: f32, bright: bool) -> Result<(Page, Vec<Span>)> {
    let z = fine(scale);
    let (left, top) = (((at.left - corner.0) as f32 * z).floor(), ((at.top - corner.1) as f32 * z).floor());
    let size = |px: i32| (px.max(1) as f32 * z).ceil() as u32 + 2;
    let pic = g.pic(size(at.right - at.left), size(at.bottom - at.top))?;
    let text = match says {
        Says::Panel(s, _) => s.text,
        Says::List(_, text) => text,
    };
    // SAFETY: Direct2D and DirectWrite calls on objects of this thread; the target is let go before the picture is used.
    unsafe {
        let surface: IDXGISurface = pic.tex.cast()?;
        let props = D2D1_BITMAP_PROPERTIES1 {
            pixelFormat: D2D1_PIXEL_FORMAT { format: FORMAT, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
            dpiX: 96.0,
            dpiY: 96.0,
            bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET | D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
            ..Default::default()
        };
        let target = attempt(|| g.d2.CreateBitmapFromDxgiSurface(&surface, Some(&props)))?;
        let brush = |a: f32| attempt(|| g.d2.CreateSolidColorBrush(&light::white(a), None));
        let pen = Pen {
            g,
            unit: scale,
            text,
            big: format(&g.dw, TEXT, 14.0 * text, DWRITE_TEXT_ALIGNMENT_LEADING)?,
            little: format(&g.dw, SMALL, 12.0 * text, DWRITE_TEXT_ALIGNMENT_LEADING)?,
            white: brush(1.0)?,
            dim: brush(dim(bright))?,
            off: brush(0.5)?,
            bright,
        };
        g.d2.SetTarget(&target);
        g.d2.BeginDraw();
        g.d2.Clear(None);
        g.d2.SetTransform(&Matrix3x2 { m11: z, m12: 0.0, m21: 0.0, m22: z, m31: -left - corner.0 as f32 * z, m32: -top - corner.1 as f32 * z });
        let drawn = match says {
            Says::Panel(s, held) => pen.panel(s, held),
            Says::List(rows, _) => rows.iter().map(|r| pen.row(r)).collect(),
        };
        // Both before the first error: a context that is still drawing would refuse the next page.
        let ended = g.d2.EndDraw(None, None);
        g.d2.SetTarget(None);
        let mut spans = drawn?;
        attempt(|| ended)?;
        let k = UNIT / scale;
        for s in spans.iter_mut().filter(|s| s.from != 0.0) {
            (s.from, s.stop) = ((s.from - window.0 as f32) * k, (s.stop - window.0 as f32) * k);
            if s.end != 0.0 {
                (s.next, s.end) = ((s.next - window.0 as f32) * k, (s.end - window.0 as f32) * k);
            }
        }
        Ok((Page { pic, at: [left, top] }, spans))
    }
}

fn format(dw: &IDWriteFactory, family: PCWSTR, px: f32, align: DWRITE_TEXT_ALIGNMENT) -> Result<IDWriteTextFormat> {
    // SAFETY: creation calls.
    unsafe {
        let f = attempt(|| dw.CreateTextFormat(family, None, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, px, w!("")))?;
        f.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
        f.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
        f.SetTextAlignment(align)?;
        let trim = DWRITE_TRIMMING { granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER, ..Default::default() };
        f.SetTrimming(&trim, &attempt(|| dw.CreateEllipsisTrimmingSign(&f))?)?;
        Ok(f)
    }
}

fn rect(r: RECT) -> D2D_RECT_F {
    D2D_RECT_F { left: r.left as f32, top: r.top as f32, right: r.right as f32, bottom: r.bottom as f32 }
}

/// With round ends.
fn pill(rect: D2D_RECT_F) -> D2D1_ROUNDED_RECT {
    let r = (rect.right - rect.left).min(rect.bottom - rect.top) / 2.0;
    D2D1_ROUNDED_RECT { rect, radiusX: r, radiusY: r }
}

impl Drawn {
    /// How thick its lines are, and the lines, as SVG on a grid of 24. FULL and PALE stand for a filling.
    fn paths(self) -> (f32, &'static str) {
        let paths = match self {
            Drawn::All => {
                let four = "<circle cx='7' cy='7.2' r='4.3' PALE/><circle cx='17.4' cy='6.6' r='3.5' PALE/><circle cx='6.6' cy='17.4' r='3.5' PALE/><circle cx='16.8' cy='16.8' r='4.3' PALE/>";
                return (1.55, four);
            }
            Drawn::Lock => "<path d='M8 10.4V7.9a4 4 0 0 1 8 0v2.5'/><rect x='4.9' y='10.4' width='14.2' height='10' rx='3.7' PALE/><circle cx='12' cy='15.4' r='1.5' FULL stroke='none'/>",
            Drawn::Sleep => "<path d='M20.3 13.7A8.5 8.5 0 1 1 10.3 3.7a7.1 7.1 0 0 0 10 10z' PALE/>",
            Drawn::Power => "<path d='M12 3v8.4'/><path d='M7 6.5a8.1 8.1 0 1 0 10 0'/>",
            Drawn::Restart => "<path d='M19.9 12.7A7.9 7.9 0 1 1 18.4 7.4'/><path d='M18.4 2.7v4.7h-4.7'/>",
            Drawn::SignOut => "<path d='M10.4 4H7.6A3.6 3.6 0 0 0 4 7.6v8.8A3.6 3.6 0 0 0 7.6 20h2.8'/><path d='M10.2 12h10M16.2 7.9l4.1 4.1-4.1 4.1'/>",
            Drawn::NewWindow => "<rect x='4' y='5' width='16' height='14.4' rx='3.6' PALE/><path d='M12 9.1v6.2M8.9 12.2h6.2'/>",
            Drawn::Location => "<path d='M4 8.2A2.7 2.7 0 0 1 6.7 5.5h2.6l2.2 2.6h5.8A2.7 2.7 0 0 1 20 10.8v5.5a2.7 2.7 0 0 1-2.7 2.7H6.7A2.7 2.7 0 0 1 4 16.3z' PALE/>",
            Drawn::Admin => "<path d='M12 3.6l7 2.5v5.2c0 4.3-2.9 7.4-7 9.1-4.1-1.7-7-4.8-7-9.1V6.1z' PALE/>",
            Drawn::Pin => "<path d='M9 4h6l-.7 6 3 3.3H6.7l3-3.3z' PALE/><path d='M12 13.5V20'/>",
            Drawn::Unpin => "<path d='M9 4h6l-.7 6 3 3.3H6.7l3-3.3z' PALE/><path d='M12 13.5V20M4.4 5l15 14.4'/>",
            Drawn::Up => "<path d='M12 19V5.6M6.4 11L12 5.4l5.6 5.6'/>",
            Drawn::Down => "<path d='M12 5v13.4M6.4 13L12 18.6l5.6-5.6'/>",
        };
        (2.1, paths)
    }
}

impl Pen<'_> {
    fn layout(&self, text: &str, f: &IDWriteTextFormat, w: f32, h: f32) -> Result<(IDWriteTextLayout, f32)> {
        let text: Vec<u16> = text.encode_utf16().collect();
        let mut m = DWRITE_TEXT_METRICS::default();
        // SAFETY: the layout copies the text.
        unsafe {
            let l = attempt(|| self.g.dw.CreateTextLayout(&text, f, w.max(0.0), h.max(0.0)))?;
            l.GetMetrics(&mut m)?;
            Ok((l, m.width))
        }
    }

    /// One line, cut with "…" where it is too long. Returns its width.
    fn words(&self, text: &str, f: &IDWriteTextFormat, at: [f32; 4], brush: &ID2D1SolidColorBrush) -> Result<f32> {
        let (l, w) = self.layout(text, f, at[2], at[3])?;
        // SAFETY: drawing between BeginDraw and EndDraw.
        unsafe { self.g.d2.DrawTextLayout(Vector2 { x: at[0], y: at[1] }, &l, brush, D2D1_DRAW_TEXT_OPTIONS_NONE) };
        Ok(w)
    }

    fn glyph(&self, c: char, size: f32, color: [f32; 3], a: f32, mid: (f32, f32)) -> Result<()> {
        let f = format(&self.g.dw, w!("Segoe Fluent Icons"), size, DWRITE_TEXT_ALIGNMENT_CENTER)?;
        let [r, g, b] = color;
        // SAFETY: a creation call.
        let brush = attempt(|| unsafe { self.g.d2.CreateSolidColorBrush(&D2D1_COLOR_F { r, g, b, a }, None) })?;
        self.words(&c.to_string(), &f, [mid.0 - size, mid.1 - size, 2.0 * size, 2.0 * size], &brush)?;
        Ok(())
    }

    /// Without it the row still has its words: an error is no reason to show no menu.
    fn drawn(&self, sign: Drawn, size: f32, color: [f32; 3], a: f32, mid: (f32, f32)) -> Result<()> {
        let [r, g, b] = color.map(|v| (v * 255.0).round() as u8);
        let (wide, paths) = sign.paths();
        let text = format!(
            "<svg xmlns='http://www.w3.org/2000/svg'><g opacity='{a}' fill='none' stroke='#{r:02x}{g:02x}{b:02x}' stroke-width='{wide}' stroke-linecap='round' stroke-linejoin='round'>{}</g></svg>",
            paths.replace("FULL", &format!("fill='#{r:02x}{g:02x}{b:02x}'")).replace("PALE", &format!("fill='#{r:02x}{g:02x}{b:02x}' fill-opacity='.24'"))
        );
        // SAFETY: the stream copies the text; drawing between BeginDraw and EndDraw, and the transform is put back.
        unsafe {
            let d2: ID2D1DeviceContext5 = self.g.d2.cast()?;
            let svg = d2.CreateSvgDocument(SHCreateMemStream(Some(text.as_bytes())).as_ref(), D2D_SIZE_F { width: 24.0, height: 24.0 })?;
            let (mut old, k) = (Matrix3x2::default(), size / 24.0);
            d2.GetTransform(&mut old);
            let (x, y) = (mid.0 - size / 2.0, mid.1 - size / 2.0);
            d2.SetTransform(&Matrix3x2 { m11: old.m11 * k, m22: old.m22 * k, m31: old.m31 + old.m11 * x, m32: old.m32 + old.m22 * y, ..old });
            d2.DrawSvgDocument(&svg);
            d2.SetTransform(&old);
        }
        Ok(())
    }

    fn bitmap(&self, icon: &Icon) -> Result<Option<ID2D1Bitmap1>> {
        let n = icon.size;
        if n == 0 || icon.px.len() != n as usize * n as usize {
            return Ok(None);
        }
        let props = D2D1_BITMAP_PROPERTIES1 { pixelFormat: D2D1_PIXEL_FORMAT { format: FORMAT, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED }, dpiX: 96.0, dpiY: 96.0, ..Default::default() };
        // SAFETY: n rows of n pixels, checked above; Direct2D copies them.
        attempt(|| unsafe { self.g.d2.CreateBitmap(D2D_SIZE_U { width: n, height: n }, Some(icon.px.as_ptr().cast()), n * 4, &props) }).map(Some)
    }

    fn icon(&self, icon: &Icon, at: D2D_RECT_F, a: f32) -> Result<()> {
        if let Some(b) = self.bitmap(icon)? {
            // SAFETY: drawing between BeginDraw and EndDraw.
            unsafe { self.g.d2.DrawBitmap(&b, Some(&at), a, D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC, None, None) };
        }
        Ok(())
    }

    fn row(&self, r: &Row) -> Result<Span> {
        let (x, y, w, h) = (r.place.left as f32, r.place.top as f32, (r.place.right - r.place.left) as f32, (r.place.bottom - r.place.top) as f32);
        let (mid, pad, size) = (y + h / 2.0, r.pad as f32, r.sign_size as f32);
        let mut span = Span::default();
        if r.kind == Kind::Separator {
            let line = self.unit.round().max(1.0);
            let top = (mid - line / 2.0).round();
            self.rule(D2D_RECT_F { left: x + pad, top, right: x + w - pad, bottom: top + line })?;
            return Ok(span);
        }
        let a = if r.kind == Kind::Off { 0.5 } else { 1.0 };
        let only = r.text.is_empty();
        let sign_x = if only { x + ((w - size) / 2.0).floor() } else { x + pad };
        match &r.sign {
            Sign::None => {}
            Sign::Icon(i) => {
                let top = (mid - size / 2.0).floor();
                self.icon(i, D2D_RECT_F { left: sign_x, top, right: sign_x + size, bottom: top + size }, a)?;
            }
            Sign::Glyph(c, color) => self.glyph(*c, size, on_water(*color, self.bright, false), a, (sign_x + size / 2.0, mid))?,
            Sign::Drawn(d, color) => _ = self.drawn(*d, size, on_water(*color, self.bright, false), a, (sign_x + size / 2.0, mid)),
        }
        if only {
            (span.from, span.stop) = (x + w / 2.0, x + w / 2.0);
            return Ok(span);
        }
        let (main, second) = match r.kind {
            Kind::Off => (&self.off, &self.off),
            Kind::Words => (&self.dim, &self.dim),
            _ => (&self.white, &self.dim),
        };
        let left = if size > 0.0 { sign_x + size + r.gap as f32 } else { x + pad };
        let mut right = x + w - pad;
        let mark = match r.end {
            End::None => None,
            End::Right => Some('\u{E76C}'),
            End::Up => Some('\u{E70E}'),
            End::Check => Some('\u{E73E}'),
        };
        if let Some(c) = mark {
            let size = if r.end == End::Check { 14.0 } else { 10.0 } * self.unit;
            // The arrow of an open row has the colour of its icon.
            let color = if r.open { on_water(r.hue.unwrap_or([1.0; 3]), self.bright, true) } else { [1.0; 3] };
            self.glyph(c, size, color, a, (right - size / 2.0, mid))?;
            (span.next, span.end) = (right - size, right - size / 2.0);
            right -= size + 8.0 * self.unit;
        }
        if !r.note.is_empty() {
            let (_, wide) = self.layout(&r.note, &self.little, (right - left) * 0.5, h)?;
            let wide = wide.min((right - left) * 0.5).ceil();
            self.words(&r.note, &self.little, [right - wide, y, wide, h], second)?;
            if span.end == 0.0 {
                span.end = right - 2.0;
            }
            span.next = right - wide;
            right -= wide + 12.0 * self.unit;
        }
        let room = (right - left).max(0.0);
        let wide = if r.second.is_empty() {
            self.words(&r.text, &self.big, [left, y, room, h], main)?
        } else {
            let line = 19.0 * self.text;
            let a = self.words(&r.text, &self.big, [left, mid - line + self.unit, room, line], main)?;
            a.max(self.words(&r.second, &self.little, [left, mid + self.unit, room, 16.0 * self.text], second)?)
        };
        span.from = if size > 0.0 { sign_x + 8.0 * self.unit } else { left };
        span.stop = left + wide.min(room);
        span.small = !r.second.is_empty() || !r.note.is_empty();
        Ok(span)
    }

    fn rule(&self, r: D2D_RECT_F) -> Result<()> {
        // SAFETY: a brush, and drawing between BeginDraw and EndDraw.
        unsafe {
            let line = attempt(|| self.g.d2.CreateSolidColorBrush(&light::white(0.16), None))?;
            self.g.d2.FillRectangle(&r, &line);
        }
        Ok(())
    }

    fn panel(&self, s: &Scene, held: Option<usize>) -> Result<Vec<Span>> {
        if let Some((at, icon)) = &s.avatar {
            self.avatar(rect(*at), icon)?;
        }
        let at = |r: RECT| [r.left as f32, r.top as f32, (r.right - r.left) as f32, (r.bottom - r.top) as f32];
        self.words(&s.title.text, &self.big, at(s.title.place), &self.white)?;
        for c in &s.captions {
            self.words(&c.text, &self.little, at(c.place), &self.dim)?;
        }
        for r in &s.rules {
            self.rule(rect(*r))?;
        }
        if let Some(q) = &s.search {
            let place = at(q.place);
            if q.selected && !q.hint {
                let (_, wide) = self.layout(&q.text, &self.big, place[2], place[3])?;
                let edge = 7.0 * self.unit;
                let r = D2D_RECT_F { left: place[0], top: place[1] + edge, right: place[0] + wide.min(place[2]), bottom: place[1] + place[3] - edge };
                // Darker, not lighter: white letters gain by it.
                let band = D2D1_COLOR_F { a: 0.35, ..Default::default() };
                // SAFETY: a brush, and drawing between BeginDraw and EndDraw.
                unsafe { self.g.d2.FillRectangle(&r, &attempt(|| self.g.d2.CreateSolidColorBrush(&band, None))?) };
            }
            let wide = self.words(&q.text, &self.big, place, if q.hint { &self.dim } else { &self.white })?;
            if q.caret {
                let x = (place[0] + if q.hint { 0.0 } else { wide.min(place[2]) }).round();
                let (edge, line) = (8.0 * self.unit, self.unit.round().max(1.0));
                let r = D2D_RECT_F { left: x, top: place[1] + edge, right: x + line, bottom: place[1] + place[3] - edge };
                // SAFETY: drawing between BeginDraw and EndDraw.
                unsafe { self.g.d2.FillRectangle(&r, &self.white) };
            }
        }
        if let Some(z) = &s.zone {
            self.zone(z)?;
        }
        let span = |(i, r)| if held == Some(i) { Ok(Span::default()) } else { self.row(r) };
        let mut spans = s.rows.iter().enumerate().map(span).collect::<Result<Vec<_>>>()?;
        if let Some((r, i)) = held.and_then(|i| Some((s.rows.get(i)?, i))) {
            // The capsule lies over other rows: their words would shine through between its own. Its wall bends in what lies 2 px beside it.
            let (p, more) = (rect(r.place), 2.0 * self.unit);
            let p = D2D_RECT_F { left: p.left - more, top: p.top - more, right: p.right + more, bottom: p.bottom + more };
            // SAFETY: drawing between BeginDraw and EndDraw.
            unsafe {
                let nothing = attempt(|| self.g.d2.CreateSolidColorBrush(&D2D1_COLOR_F::default(), None))?;
                self.g.d2.SetPrimitiveBlend(D2D1_PRIMITIVE_BLEND_COPY);
                self.g.d2.FillRoundedRectangle(&pill(p), &nothing);
                self.g.d2.SetPrimitiveBlend(D2D1_PRIMITIVE_BLEND_SOURCE_OVER);
            }
            spans[i] = self.row(r)?;
        }
        Ok(spans)
    }

    /// Where the first program can be dropped: a dashed frame.
    fn zone(&self, z: &Zone) -> Result<()> {
        let (r, pad) = (rect(z.place), 12.0 * self.unit);
        // SAFETY: creation calls, and drawing between BeginDraw and EndDraw.
        unsafe {
            let how = D2D1_STROKE_STYLE_PROPERTIES { dashStyle: D2D1_DASH_STYLE_DASH, ..Default::default() };
            let dashes = attempt(|| self.g.d2.GetFactory()?.CreateStrokeStyle(&how, None))?;
            let line = attempt(|| self.g.d2.CreateSolidColorBrush(&light::white(if z.bright { 1.0 } else { 0.5 }), None))?;
            let half = 0.75 * self.unit;
            let inside = D2D_RECT_F { left: r.left + half, top: r.top + half, right: r.right - half, bottom: r.bottom - half };
            self.g.d2.DrawRoundedRectangle(&pill(inside), &line, 2.0 * half, &dashes);
        }
        self.words(&z.text, &self.little, [r.left + pad, r.top, r.right - r.left - 2.0 * pad, r.bottom - r.top], if z.bright { &self.white } else { &self.dim })?;
        Ok(())
    }

    /// The picture of the user: a square with round corners and a thin bright edge.
    fn avatar(&self, at: D2D_RECT_F, icon: &Icon) -> Result<()> {
        let Some(b) = self.bitmap(icon)? else { return Ok(()) };
        let k = (at.right - at.left) / icon.size as f32;
        let round = |inset: f32| D2D1_ROUNDED_RECT {
            rect: D2D_RECT_F { left: at.left + inset, top: at.top + inset, right: at.right - inset, bottom: at.bottom - inset },
            radiusX: Plate::SMALL * self.unit - inset,
            radiusY: Plate::SMALL * self.unit - inset,
        };
        let place = D2D1_BRUSH_PROPERTIES { opacity: 1.0, transform: Matrix3x2 { m11: k, m12: 0.0, m21: 0.0, m22: k, m31: at.left, m32: at.top } };
        // SAFETY: brushes, and drawing between BeginDraw and EndDraw.
        unsafe {
            let how = D2D1_BITMAP_BRUSH_PROPERTIES1 { extendModeX: D2D1_EXTEND_MODE_CLAMP, extendModeY: D2D1_EXTEND_MODE_CLAMP, interpolationMode: D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC };
            let brush = attempt(|| self.g.d2.CreateBitmapBrush(&b, Some(&how), Some(&place)))?;
            self.g.d2.FillRoundedRectangle(&round(0.0), &brush);
            let edge = attempt(|| self.g.d2.CreateSolidColorBrush(&light::white(0.45), None))?;
            self.g.d2.DrawRoundedRectangle(&round(self.unit / 2.0), &edge, self.unit, None);
        }
        Ok(())
    }
}
