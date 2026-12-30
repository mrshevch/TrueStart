//! The panel in the look "BBS 90s": filled boxes and pixel letters on black. Every place is a whole pixel, nothing is smoothed.

use windows::Foundation::Numerics::Vector2;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows::core::Result;

use super::Panel;
use super::draw::{PAD, Shown, rect};
use super::notes::{self, Field, Notes};
use crate::notes::Body;
use crate::search::EntryKind;
use crate::ui::bbs::{self, BACK, CAPTION, ERROR, FIELD, FRAME, FRAME_INNER, LINE, LIT, LIT_TEXT, OFF, PROMPT, SUB, TEXT, WHITE};
use crate::ui::layout::{self, Row, RowKind};
use crate::ui::light;
use crate::ui::searchbox::SearchBox;
use crate::ui::strings as s;

/// What stands in an empty field.
const HINT: D2D1_COLOR_F = TEXT;

/// What one frame is drawn with. Made by `draw_bbs` only, so its calls stand between BeginDraw and EndDraw on the UI thread.
struct Ink<'a> {
    t: &'a ID2D1RenderTarget,
    brush: ID2D1SolidColorBrush,
    dw: &'a IDWriteFactory,
    font: &'a IDWriteTextFormat,
    letter: bbs::Size,
    sc: f32,
    pen: f32,
}

impl Drop for Ink<'_> {
    /// The other looks share the target.
    fn drop(&mut self) {
        // SAFETY: plain calls on a live target.
        unsafe {
            self.t.SetAntialiasMode(D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
            self.t.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
        }
    }
}

impl Ink<'_> {
    /// Whole px for a length at 100%.
    fn px(&self, v: f32) -> f32 {
        (v * self.sc).round()
    }

    /// What is drawn already keeps its colour.
    fn brush(&self, c: D2D1_COLOR_F) -> &ID2D1SolidColorBrush {
        // SAFETY: see `Ink`.
        unsafe { self.brush.SetColor(&c) };
        &self.brush
    }

    fn fill(&self, r: D2D_RECT_F, c: D2D1_COLOR_F) {
        let r = D2D_RECT_F { left: r.left.round(), top: r.top.round(), right: r.right.round(), bottom: r.bottom.round() };
        // SAFETY: see `Ink`.
        unsafe { self.t.FillRectangle(&r, self.brush(c)) };
    }

    /// Four lines inside the edge of `r`.
    fn frame(&self, r: D2D_RECT_F, c: D2D1_COLOR_F) {
        let p = self.pen;
        for line in [D2D_RECT_F { bottom: r.top + p, ..r }, D2D_RECT_F { top: r.bottom - p, ..r }, D2D_RECT_F { right: r.left + p, ..r }, D2D_RECT_F { left: r.right - p, ..r }] {
            self.fill(line, c);
        }
    }

    /// A glyph of the icon font as its picture, in the middle of `r`.
    fn picture(&self, glyph: &str, r: D2D_RECT_F, c: D2D1_COLOR_F) {
        for b in bbs::picture(glyph, r, self.sc) {
            self.fill(b, c);
        }
    }

    fn bitmap(&self, b: &ID2D1Bitmap, at: D2D_RECT_F, opacity: f32) {
        // SAFETY: see `Ink`.
        unsafe { self.t.DrawBitmap(b, Some(&at), opacity, D2D1_BITMAP_INTERPOLATION_MODE_NEAREST_NEIGHBOR, None) };
    }

    /// Draws only inside `r`.
    fn clip(&self, r: D2D_RECT_F, draw: impl FnOnce() -> Result<()>) -> Result<()> {
        // SAFETY: see `Ink`.
        unsafe { self.t.PushAxisAlignedClip(&r, D2D1_ANTIALIAS_MODE_ALIASED) };
        let done = draw();
        // SAFETY: see `Ink`.
        unsafe { self.t.PopAxisAlignedClip() };
        done
    }

    fn put(&self, l: &IDWriteTextLayout, x: f32, y: f32, c: D2D1_COLOR_F) {
        // SAFETY: see `Ink`.
        unsafe { self.t.DrawTextLayout(Vector2 { x: x.round(), y: y.round() }, l, self.brush(c), D2D1_DRAW_TEXT_OPTIONS_NONE) };
    }

    /// One line of text in a box twice as high as its letters, and its width. What is wider than `room` is cut with an ellipsis.
    fn line(&self, text: &str, room: f32) -> Result<(IDWriteTextLayout, f32)> {
        let l = bbs::layout(self.dw, self.font, text, room.max(0.0), 2.0 * self.letter.px)?;
        let mut m = DWRITE_TEXT_METRICS::default();
        // SAFETY: a valid out pointer.
        unsafe { l.GetMetrics(&mut m)? };
        Ok((l, m.widthIncludingTrailingWhitespace))
    }

    /// One line at the height `mid`; of the free room between the two places the part `at` is left of it: 0, a half or 1.
    /// Returns from where to where it reaches.
    fn text(&self, text: &str, (from, to): (f32, f32), at: f32, mid: f32, c: D2D1_COLOR_F) -> Result<(f32, f32)> {
        let (l, w) = self.line(text, to - from)?;
        let x = (from + (to - from - w) * at).round();
        self.put(&l, x, mid - self.letter.px, c);
        Ok((x, x + w))
    }

    /// A caption in the band that begins at `top`, and behind it, up to `end`, a line that thins out.
    fn caption(&self, text: &str, (left, end): (f32, f32), top: f32) -> Result<()> {
        let mid = (top + layout::CAPTION * self.sc / 2.0).round();
        let (_, from) = self.text(text, (left + self.px(PAD), end), 0.0, mid, CAPTION)?;
        let dot = |x: f32| (x / self.pen).round() as i32;
        let (from, end) = (dot(from + self.px(8.0)), dot(end));
        let set = |x: &i32| (x * 7 % 10) * (end - from) >= 10 * (x - from);
        let mut x = from;
        while x < end {
            // Dots side by side are one box.
            let n = (x..end).take_while(set).count() as i32;
            if n > 0 {
                self.fill(rect(x as f32 * self.pen, mid, n as f32 * self.pen, self.pen), FRAME_INNER);
            }
            x += n + 1;
        }
        Ok(())
    }

    /// Typed text between two places, or the `hint` while there is none, and behind it the block, if it is to be `seen`.
    /// Of a long text the end stays in sight, in whole letters.
    fn typed(&self, q: &SearchBox, hint: (&str, D2D1_COLOR_F), (from, to): (f32, f32), mid: f32, seen: bool) -> Result<()> {
        let (high, cell) = (self.letter.px, self.letter.cell);
        let block = |x: f32| {
            if seen {
                self.fill(rect(x, mid - high / 2.0, cell, high), WHITE);
            }
        };
        if q.text().is_empty() {
            let (_, end) = self.text(hint.0, (from, to), 0.0, mid, hint.1)?;
            block(end + self.px(4.0));
            return Ok(());
        }
        // More characters than any field shows; breaks stand as "…".
        let skip = q.text().chars().count().saturating_sub(300);
        let (l, whole) = self.line(&q.text().chars().skip(skip).map(|c| if c == '\n' { '…' } else { c }).collect::<String>(), 1.0e5)?;
        let (mut letters, mut n) = ([DWRITE_CLUSTER_METRICS::default(); 600], 0);
        // SAFETY: a buffer whose length goes along; 300 characters are 600 units of UTF-16 at most.
        unsafe { l.GetClusterMetrics(Some(&mut letters), &mut n)? };
        let room = to - from - self.pen - cell;
        let mut w = 0.0;
        for c in letters[..n as usize].iter().rev() {
            if w + c.width > room {
                break;
            }
            w += c.width;
        }
        if q.selected() {
            self.fill(rect(from, mid - 0.75 * high, w, 1.5 * high), LIT);
        } else {
            block(from + w + self.pen);
        }
        self.clip(rect(from, (mid - high).round(), w, 2.0 * high), || {
            self.put(&l, from + w - whole, mid - high, if q.selected() { LIT_TEXT } else { WHITE });
            Ok(())
        })
    }
}

fn area(r: layout::Rect) -> D2D_RECT_F {
    rect(r.x, r.y, r.w, r.h)
}

impl Panel {
    /// # Safety
    /// Between BeginDraw and EndDraw, on the UI thread that owns the target.
    pub(super) unsafe fn draw_bbs(&self, t: &ID2D1RenderTarget) -> Result<()> {
        let sc = self.scale();
        // SAFETY: per the contract above.
        let k = unsafe {
            t.Clear(Some(&BACK));
            let k = Ink { t, brush: t.CreateSolidColorBrush(&WHITE, None)?, dw: &self.dw, font: &self.fonts.text, letter: bbs::size(sc), sc, pen: light::pen(sc) };
            t.SetAntialiasMode(D2D1_ANTIALIAS_MODE_ALIASED);
            t.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_ALIASED);
            k
        };
        let (w, h) = (self.size.0 as f32, self.size.1 as f32);
        k.frame(rect(0.0, 0.0, w, h), FRAME);
        let inside = k.px(3.0);
        k.frame(rect(inside, inside, w - 2.0 * inside, h - 2.0 * inside), FRAME_INNER);

        let (pad, side, mid) = (k.px(PAD), k.px(40.0), k.px(PAD + 20.0));
        match &self.avatar_bmp {
            Some(b) => {
                // SAFETY: a plain query.
                let (dots, dot) = (unsafe { b.GetPixelSize() }, bbs::fine_dot(sc));
                k.bitmap(b, rect(pad, pad, dots.width as f32 * dot, dots.height as f32 * dot), 1.0);
            }
            None => {
                k.fill(rect(pad, pad, side, side), LIT);
                k.text(&self.name.chars().take(1).collect::<String>(), (pad, pad + side), 0.5, mid, WHITE)?;
            }
        }
        let button = self.rows.iter().find(|r| r.kind == RowKind::Notes);
        k.text(&self.name, (2.0 * pad + side, button.map_or(w, |r| r.x) - pad), 0.0, mid, WHITE)?;

        if let Some(r) = self.block() {
            k.frame(r, LINE);
            for (_, y) in self.gaps() {
                let top = (y - k.pen / 2.0).floor();
                k.fill(D2D_RECT_F { top, bottom: top + k.pen, ..r }, LINE);
            }
        }
        for (kind, caption) in [(RowKind::PinnedProgram(0), s::PINNED), (RowKind::Frequent(0), s::RECENT)] {
            if let Some(r) = self.rows.iter().find(|r| r.kind == kind) {
                k.caption(caption.get(), (r.x, r.x + r.w), r.y - layout::CAPTION * sc)?;
            }
        }
        if let Some((r, keep)) = self.zone() {
            k.frame(rect(r.x, r.y, r.w, r.h), FIELD);
            k.text(s::PIN_ZONE.get(), (r.x + k.px(4.0), r.x + r.w - k.px(4.0)), 0.5, r.y + r.h / 2.0, if keep { WHITE } else { TEXT })?;
        }
        let page = self.notes.open.then_some(&self.notes);
        if let Some(n) = page {
            self.draw_bbs_page(&k, n)?;
        }
        for (r, shown) in self.shown() {
            match shown.area {
                Some(a) => k.clip(area(a), || self.draw_bbs_row(&k, &r, &shown))?,
                None => self.draw_bbs_row(&k, &r, &shown)?,
            }
        }
        if let Some(n) = page {
            for b in self.bars(n) {
                k.fill(b, LINE);
            }
            if let Some(l) = &n.err_text {
                let r = area(n.at.error);
                k.fill(r, BACK);
                k.frame(r, ERROR);
                let mut m = DWRITE_TEXT_METRICS::default();
                // SAFETY: a valid out pointer.
                unsafe { l.GetMetrics(&mut m)? };
                k.put(l, r.left + pad, (r.top + r.bottom - m.height) / 2.0, WHITE);
            }
        }
        if let Some(b) = button.filter(|_| self.tip) {
            let (l, wide) = k.line(self.label(b.kind), w)?;
            let (right, top) = (b.x + b.w, b.y + b.h + k.px(6.0));
            let r = D2D_RECT_F { left: right - wide - 2.0 * pad, top, right, bottom: top + k.px(28.0) };
            k.fill(r, BACK);
            k.frame(r, FIELD);
            k.put(&l, r.left + pad, (r.top + r.bottom) / 2.0 - k.letter.px, WHITE);
        }
        Ok(())
    }

    fn draw_bbs_row(&self, k: &Ink, r: &Row, shown: &Shown) -> Result<()> {
        let (whole, mid) = (rect(r.x, r.y, r.w, r.h), r.y + r.h / 2.0);
        let page = self.notes.open;
        // A field is not lit: its sign and the block say where one types.
        let field = shown.typing || r.kind == RowKind::Search;
        let lit = !field && (shown.hot || shown.chosen || shown.open.is_some() || r.kind == RowKind::Notes && page);
        let c = |plain| if lit { LIT_TEXT } else { plain };
        if lit {
            // Towards its open list it covers the line of the block.
            let (left, right) = layout::opened(r, k.sc, 0.0);
            k.fill(match shown.open {
                Some(true) => D2D_RECT_F { left, ..whole },
                Some(false) => D2D_RECT_F { right, ..whole },
                None => whole,
            }, LIT);
        }
        match r.kind {
            _ if shown.held => k.frame(whole, FIELD),
            RowKind::Search => k.frame(whole, FIELD),
            RowKind::AllPrograms | RowKind::Lock | RowKind::Sleep | RowKind::Power if !lit => k.frame(whole, LINE),
            _ => {}
        }

        let (pad, shift) = self.indent(r.kind);
        let (x, end) = ((r.x + pad).round(), (r.x + r.w - pad).round());
        // Icon or sign first, then the text.
        let (sign, text) = (rect(x, r.y, k.px(16.0), r.h), ((x + shift).round(), end));
        let missing = matches!(r.kind, RowKind::PinnedFolder(f) if !self.model.folder_info[f].1);
        if let Some((b, px)) = self.icon_key(r.kind).and_then(|key| Some((&self.bitmaps.get(&key)?.0, key.1 as f32))) {
            k.bitmap(b, rect(x, (r.y + (r.h - px) / 2.0).floor(), px, px), if missing { 0.45 } else { 1.0 });
        }
        let dot = bbs::fine_dot(k.sc);
        // An arrow is an odd number of dots high: its middle one stands below the middle of the row, on the grid of the letters.
        let arrow = |glyph, left, right, colour| k.picture(glyph, D2D_RECT_F { left, right, bottom: whole.bottom + dot, ..whole }, c(colour));
        let two = |name: &str, sub: &str| -> Result<()> {
            k.text(name, text, 0.0, mid - k.px(8.0), c(TEXT))?;
            k.text(sub, text, 0.0, mid + k.px(8.0), c(SUB))?;
            Ok(())
        };
        match r.kind {
            RowKind::Search | RowKind::AddTodo | RowKind::ListName => {
                // On the page of notes the keyboard may stand on a row instead.
                let here = !page || shown.typing && !self.notes.keys;
                let colour = c(if here { PROMPT } else { WHITE });
                let (q, hint) = match r.kind {
                    RowKind::Search if !page => (&self.search, s::SEARCH_PLACEHOLDER.get()),
                    RowKind::Search => self.notes.shown(Field::Note),
                    RowKind::AddTodo => self.notes.shown(Field::Todo),
                    _ => self.notes.shown(Field::Name),
                };
                let mut from = text.0;
                match r.kind {
                    RowKind::Search => {
                        k.text(">", (x, end), 0.0, mid, colour)?;
                        from = x + k.px(16.0);
                    }
                    RowKind::AddTodo => drop(k.text("[+]", (x, end), 0.0, mid, colour)?),
                    _ => k.picture("\u{E9D5}", sign, colour),
                }
                k.typed(q, (hint, if r.kind == RowKind::AddTodo { OFF } else { HINT }), (from, end), mid, here && self.caret != Some(false))?;
            }
            RowKind::Notes => k.picture("\u{E70B}", whole, c(WHITE)),
            RowKind::OpenNote => k.picture("\u{E8A7}", whole, c(WHITE)),
            RowKind::Lock | RowKind::Sleep => k.picture(self.label(r.kind), whole, c(WHITE)),
            RowKind::NewList => {
                // At some sizes its three letters are wider than the button.
                let (middle, room) = (r.x + r.w / 2.0, 2.0 * k.letter.cell);
                k.text("[+]", (middle - room, middle + room), 0.5, mid, c(WHITE))?;
            }
            RowKind::NotesFolder => {
                k.picture("\u{E838}", sign, c(WHITE));
                k.text(self.label(r.kind), text, 0.0, mid, c(TEXT))?;
            }
            RowKind::Note(n) => {
                let e = &self.notes.entries[n];
                k.picture(if e.todo { "\u{E9D5}" } else { "\u{E8A5}" }, sign, c(WHITE));
                two(&e.name, &notes::about(e))?;
            }
            RowKind::Todo(n) => {
                let done = matches!(&self.notes.body, Some(Body::Todos { items, .. }) if items[n].done);
                k.text(if done { "[x]" } else { "[ ]" }, (x, end), 0.0, mid, c(if done { OFF } else { WHITE }))?;
                let (l, _) = k.line(self.label(r.kind), text.1 - text.0)?;
                // SAFETY: a plain call on the new layout.
                unsafe { l.SetStrikethrough(done, DWRITE_TEXT_RANGE { startPosition: 0, length: u32::MAX })? };
                k.put(&l, text.0, mid - k.letter.px, c(if done { OFF } else { TEXT }));
            }
            RowKind::Result(i) => {
                let setting = self.results[i].kind == EntryKind::Setting;
                let to = if setting { k.text(s::SETTING_TAG.get(), text, 1.0, mid, c(SUB))?.0 - k.px(8.0) } else { end };
                k.text(self.label(r.kind), (text.0, to), 0.0, mid, c(TEXT))?;
            }
            RowKind::Power => {
                // The list of the button draws it once more, at the same places.
                let (x, end) = (r.x + k.px(8.0), r.x + r.w - k.px(8.0));
                k.picture("\u{E7E8}", rect(x, r.y, k.px(16.0), r.h), c(WHITE));
                let (label, tip) = (self.label(r.kind), end - 9.0 * dot);
                let from = bbs::button_text(x + k.px(28.0), tip, k.line(label, 1.0e4)?.1, k.px(4.0));
                k.text(label, (from, tip), 0.0, mid, c(WHITE))?;
                arrow("\u{E70D}", end - 9.0 * dot, end, WHITE);
            }
            _ if missing => drop(k.text(&format!("{} {}", self.label(r.kind), s::GONE.get()), text, 0.0, mid, c(OFF))?),
            RowKind::AllPrograms | RowKind::Recent | RowKind::PinnedFolder(_) => {
                k.text(self.label(r.kind), (text.0, end - k.px(16.0)), 0.0, mid, c(if r.kind == RowKind::AllPrograms { WHITE } else { TEXT }))?;
                arrow("\u{E76C}", end - 6.0 * dot, end - dot, CAPTION);
            }
            kind => match self.sub_label(kind) {
                Some(sub) => two(self.label(kind), sub)?,
                None => drop(k.text(self.label(kind), text, 0.0, mid, c(TEXT))?),
            },
        }
        Ok(())
    }

    /// Under the rows of the page: the sheet with its title and text, the captions and hints.
    fn draw_bbs_page(&self, k: &Ink, n: &Notes) -> Result<()> {
        let (sheet, [lists, body], pad) = (area(n.at.sheet), n.at.bands.map(area), k.px(PAD));
        k.frame(sheet, LINE);
        if let (Some(e), Some(b)) = (n.entry(), self.rows.iter().find(|r| r.kind == RowKind::OpenNote)) {
            k.text(&e.name, (sheet.left + pad, b.x), 0.0, b.y + b.h / 2.0, WHITE)?;
        }
        k.clip(body, || {
            let (left, top) = (sheet.left + pad, body.top - n.at.scroll[1]);
            match (&n.body, &n.text) {
                (Some(Body::Text { .. }), Some(l)) => k.put(l, left, top, TEXT),
                (Some(Body::Todos { more: true, .. }), _) => {
                    let end = self.rows.iter().rfind(|r| matches!(r.kind, RowKind::Todo(_))).map_or(top, |r| r.y + r.h);
                    k.text(s::MORE_IN_EDITOR.get(), (left, sheet.right - pad), 0.0, end + k.px(20.0), HINT)?;
                }
                _ => {}
            }
            Ok(())
        })?;
        k.clip(lists, || {
            let (left, end) = (lists.left + pad, lists.right - pad);
            if n.loaded {
                let button = self.rows.iter().find(|r| r.kind == RowKind::NewList).map_or(lists.right, |r| r.x + r.w / 2.0 - 1.5 * k.letter.cell);
                k.caption(s::TODOS.get(), (lists.left, button - k.px(8.0)), n.at.captions[0])?;
                k.caption(s::NOTES.get(), (lists.left, lists.right), n.at.captions[1])?;
                if n.entries.iter().all(|e| e.todo)
                    && let Some(l) = self.fonts.wrapped(&self.dw, s::NO_NOTES.get(), false, end - left)
                {
                    k.put(&l, left, n.at.captions[1] + layout::CAPTION * k.sc, HINT);
                }
            } else if n.slow {
                k.text(s::READING_NOTES.get(), (left, end), 0.0, n.at.captions[0] + layout::CAPTION * k.sc / 2.0, HINT)?;
            }
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::super::draw::Fonts;
    use super::super::{Drag, PanelModel};
    use super::*;
    use crate::config::{Look, PinnedFolder, PinnedProgram, Render};
    use crate::notes::{Entry, Todo};
    use windows::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute};
    use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
    use windows::Win32::Graphics::Imaging::*;
    use windows::Win32::System::Com::*;
    use windows::Win32::UI::WindowsAndMessaging::*;
    use windows::core::w;

    /// A panel in this look: one pinned program, one recent one with a second line, a folder that is there and one that is not.
    fn panel(percent: u32) -> Panel {
        // SAFETY: a plain system-class window; `Panel::new` shows it once, cloaked.
        let h = unsafe { CreateWindowExW(WS_EX_TOOLWINDOW, w!("STATIC"), None, WS_POPUP, 0, 0, 0, 0, None, None, None, None) }.unwrap();
        let mut p = Panel::new(h, Render::Software).unwrap();
        p.dpi = percent * 96 / 100;
        p.fonts = Fonts::new(&p.dw, p.scale(), true).unwrap();
        p.menu_h = (671.0 * p.scale()).round();
        (p.avatar, p.avatar_bmp, p.name) = (None, None, "Ada".into());
        let app = |n: &str| crate::catalog::App { id: n.into(), name: n.into(), desc: Some("łódź 微信 😀".into()), launch: super::super::menus::launch_of(n), exe: None };
        p.set_model(PanelModel {
            pinned: vec![PinnedProgram { id: "One".into(), name: "One".into(), ..Default::default() }],
            frequent: vec![app("Two")],
            folders: vec![PinnedFolder::default(), PinnedFolder::default()],
            folder_info: vec![("Here".into(), true), ("Gone".into(), false)],
            ..Default::default()
        });
        p
    }

    /// What the panel draws: rows of 0xRRGGBB.
    fn drawn(p: &Panel) -> Vec<Vec<u32>> {
        let (w, h) = (p.size.0 as u32, p.size.1 as u32);
        // SAFETY: COM of this thread, a target of our own, a buffer of its size.
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let wic: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).unwrap();
            let bmp = wic.CreateBitmap(w, h, &GUID_WICPixelFormat32bppPBGRA, WICBitmapCacheOnLoad).unwrap();
            let format = D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED };
            let props = D2D1_RENDER_TARGET_PROPERTIES { r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE, pixelFormat: format, dpiX: 96.0, dpiY: 96.0, ..Default::default() };
            let t = p.d2d.CreateWicBitmapRenderTarget(&bmp, &props).unwrap();
            t.BeginDraw();
            p.draw_bbs(&t).unwrap();
            t.EndDraw(None, None).unwrap();
            let mut px = vec![0u32; (w * h) as usize];
            bmp.CopyPixels(std::ptr::null(), w * 4, std::slice::from_raw_parts_mut(px.as_mut_ptr().cast(), px.len() * 4)).unwrap();
            // All of it is opaque.
            px.chunks(w as usize).map(|r| r.iter().map(|c| c ^ 0xFF00_0000).collect()).collect()
        }
    }

    fn at(p: &Panel, k: RowKind) -> Option<usize> {
        Some(p.rows.iter().position(|r| r.kind == k).unwrap())
    }

    #[test]
    fn every_pixel_has_a_colour_of_the_look_at_every_scale() {
        const COLOURS: [u32; 10] = [0, 0x0000AA, 0x00AAAA, 0xAAAAAA, 0x5555FF, 0x55FFFF, 0xFFFF55, 0xFFFFFF, 0xFF5555, 0x8A8A8A];
        for (n, percent) in [100, 110, 125, 150, 175, 200, 225, 250, 300].into_iter().enumerate() {
            let mut p = panel(percent);
            // Some rows at each scale: all of them would take minutes.
            let some = |p: &Panel| (n..p.rows.len()).step_by(9);
            let check = |p: &Panel, state: &str| {
                for (y, row) in drawn(p).iter().enumerate() {
                    if let Some(c) = row.chunk_by(|a, b| a == b).find(|c| !COLOURS.contains(&c[0])) {
                        panic!("{percent}% {state}: {:06X} in line {y}", c[0]);
                    }
                }
            };
            for i in some(&p) {
                p.hot = Some(i);
                check(&p, &format!("{:?}", p.rows[i].kind));
            }
            // Between two places, as the pointer leaves it.
            p.hot = at(&p, RowKind::PinnedProgram(0));
            p.drag = Some(Drag { from: RowKind::Frequent(0), at: RowKind::PinnedProgram(0), press_y: 0.0, start: 0.0, keep: true, top: Some(131.7) });
            check(&p, "dragged");
            (p.drag, p.hot, p.caret) = (None, None, Some(true));
            p.search.paste("łódź 微信 😀 ш");
            p.requery();
            check(&p, "typed");
            p.search.clear();
            p.requery();
            let note = |n: &str, todo| Entry { path: n.into(), name: n.into(), todo, time: std::time::UNIX_EPOCH, cloud: false, new: false, about: None };
            (p.notes.open, p.notes.loaded, p.notes.keys) = (true, true, true);
            (p.notes.entries, p.notes.chosen) = (vec![note("List", true), note("Note", false)], Some("List".into()));
            p.notes.body = Some(Body::Todos { items: (0..40).map(|n| Todo { line: n, text: format!("łódź 微信 😀 {n}"), done: n % 2 == 0 }).collect(), more: true });
            for scroll in [0.0, 17.3] {
                p.notes.at.scroll = [0.0, scroll];
                p.lay_out();
                for i in some(&p) {
                    p.hot = Some(i);
                    check(&p, &format!("page {:?}", p.rows[i].kind));
                }
            }
            (p.notes.body, p.notes.err) = (Some(Body::Text { text: "łódź 微信 😀 ".repeat(20), more: true }), Some("It failed. ".repeat(9)));
            p.lay_out();
            check(&p, "text");
        }
    }

    #[test]
    fn boxes_stand_where_they_are_drawn_in_the_design() {
        let (blue, frame, line, lit) = (0x0000AA, 0x5555FF, 0x00AAAA, 0x0000AA);
        // Places at 100%.
        let still = [
            // The two frames of the menu, the square for the account picture, the field, the block of the right column, "All programs".
            (0, 0, blue), (1, 1, 0), (536, 670, blue), (3, 3, frame), (4, 4, 0), (533, 667, frame),
            (12, 12, blue), (51, 51, blue), (52, 51, 0),
            (12, 60, 0x55FFFF), (13, 61, 0), (524, 95, 0x55FFFF),
            (298, 104, line), (299, 105, 0), (524, 618, line), (525, 618, 0),
            (12, 579, line), (289, 618, line), (290, 618, 0),
            // An arrow points at the right edge of its row; a folder that is gone has none.
            (508, 124, 0x55FFFF), (508, 156, 0x55FFFF), (508, 188, 0),
        ];
        let hot = [(12, 128, lit), (289, 167, lit), (290, 167, 0), (12, 168, 0)];
        // The row of a folder whose list is open covers the line of the block on that side only.
        let open = [(302, 140, lit), (524, 140, lit), (524, 171, lit), (524, 172, line), (298, 156, line), (300, 156, 0)];
        for percent in [100, 200] {
            let mut p = panel(percent);
            let k = percent as usize / 100;
            let check = |p: &Panel, places: &[(usize, usize, u32)]| {
                let px = drawn(p);
                for &(x, y, want) in places {
                    for (x, y) in [(x * k, y * k), (x * k + k - 1, y * k + k - 1)] {
                        assert_eq!(px[y][x], want, "{percent}% at {x}, {y}: {:06X}, not {want:06X}", px[y][x]);
                    }
                }
            };
            check(&p, &still);
            p.hot = at(&p, RowKind::PinnedProgram(0));
            check(&p, &hot);
            p.hot = at(&p, RowKind::PinnedFolder(0));
            p.open = p.hot.map(|h| (h, false));
            check(&p, &open);
        }
    }

    #[test]
    fn of_a_long_text_the_end_is_seen_in_whole_letters() {
        let mut p = panel(100);
        let mut field = |text: &str| {
            p.search.clear();
            p.search.paste(text);
            p.requery();
            let px = drawn(&p)[62..94].to_vec();
            let last = px.iter().filter_map(|r| r[..520].iter().rposition(|&c| c == 0xFFFFFF)).max();
            p.search.select_all();
            assert!(drawn(&p)[62..94].iter().flatten().all(|&c| c != 0xFFFFFF), "a selected text is yellow and has no block");
            (px, last.unwrap())
        };
        // From 40 to 513 there is room for 58 letters of 8 px, 1 px and the block of 8 px.
        let long: String = "шhлбж".chars().cycle().take(200).collect();
        let end = |n: usize| long[long.char_indices().nth(200 - n).unwrap().0..].to_string();
        assert_eq!(field(&end(57)).1, 504);
        let full = field(&end(58));
        assert_eq!(full.1, 512);
        assert!(field(&end(59)) == full && field(&long) == full);
    }

    #[test]
    fn the_panel_changes_its_look_when_it_opens() {
        light::choose(Look::Frosted);
        let mut p = panel(100);
        p.fonts = Fonts::new(&p.dw, 1.0, false).unwrap();
        for look in [Look::Bbs, Look::Light, Look::Frosted, Look::Bbs] {
            light::choose(look);
            p.wear();
            // In a contrast theme it is never worn.
            assert_eq!(p.fonts.bbs, bbs::on(), "{look:?}");
            assert_eq!(bbs::on(), look == Look::Bbs && !light::contrast_theme());
        }
    }

    /// Shown but cloaked, it opens in a tenth of the time. The glass of the other looks would come back grey.
    #[test]
    fn only_this_look_stands_ready_while_the_menu_is_closed() {
        let mut p = panel(100);
        for look in [Look::Bbs, Look::Frosted, Look::Bbs, Look::Light] {
            light::choose(look);
            p.wear();
            p.hide();
            let mut cloaked = 0u32;
            // SAFETY: plain queries of our own window; the pointer is to a live u32 and its size.
            let shown = unsafe {
                DwmGetWindowAttribute(p.hwnd, DWMWA_CLOAKED, &mut cloaked as *mut u32 as _, 4).unwrap();
                IsWindowVisible(p.hwnd).as_bool()
            };
            assert_eq!(shown, p.fonts.bbs, "{look:?}");
            assert!(!shown || cloaked != 0, "{look:?}");
        }
    }

    /// The closed panel owns the lists of the tray menu. Those of a cloaked window are cloaked as well: they opened, and nobody saw them.
    #[test]
    fn a_list_over_the_closed_menu_can_be_seen() {
        let mut p = panel(100);
        for look in [Look::Frosted, Look::Bbs] {
            light::choose(look);
            p.wear();
            p.hide();
            p.stand_ready(false);
            let mut cloaked = 0u32;
            // SAFETY: a plain system-class window outside the screen; the pointer is to a live u32 and its size.
            unsafe {
                let list = CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, w!("STATIC"), None, WS_POPUP, -9000, -9000, 1, 1, Some(p.hwnd), None, None, None).unwrap();
                let _ = ShowWindow(list, SW_SHOWNOACTIVATE);
                DwmGetWindowAttribute(list, DWMWA_CLOAKED, &mut cloaked as *mut u32 as _, 4).unwrap();
                let _ = DestroyWindow(list);
                p.stand_ready(true);
                assert_eq!((cloaked, IsWindowVisible(p.hwnd).as_bool()), (0, p.fonts.bbs), "{look:?}");
            }
        }
    }
}
