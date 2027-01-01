//! Draws the state of the menu: which picture is made from which, how large they are, and what is kept between frames.

#[cfg(test)]
#[path = "tests.rs"]
mod tests;

use std::time::Instant;

use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Threading::WaitForSingleObject;
use windows::core::*;

use super::gpu::*;
use super::ink::{self, Page, Says};
use super::live::Stage;
use super::motion::{Box4, mix};
use super::state::{Cap, Sheet, State, meet};
use super::tone::Tone;
use super::{List, Plate, Scene, UNIT, attempt};
use crate::ui::light::luminance;

/// The canvas: room around the panel for its shadow, and beside it for an ordinary list. px at 100 %.
const AROUND: i32 = 24;
const SHADOW: i32 = 36;
const BESIDE: i32 = 345;
/// The panel is measured in cells of this many drawing units.
const CELL: f32 = 26.0;
/// A frame that takes longer to draw is slow; so many in a row end the motion.
const SLOW: f32 = 33.0;
const SLOW_RUN: u32 = 3;

/// What is handed to Windows frame by frame.
struct Chain {
    chain: IDXGISwapChain2,
    /// Signalled when Windows can take the next frame.
    wait: HANDLE,
}

impl Drop for Chain {
    fn drop(&mut self) {
        // SAFETY: the handle is ours.
        let _ = unsafe { CloseHandle(self.wait) };
    }
}

impl Chain {
    fn new(g: &Gpu, w: u32, h: u32) -> Result<Chain> {
        let d = DXGI_SWAP_CHAIN_DESC1 {
            Width: w,
            Height: h,
            Format: FORMAT,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
            BufferCount: 2,
            Scaling: DXGI_SCALING_STRETCH,
            SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
            AlphaMode: DXGI_ALPHA_MODE_PREMULTIPLIED,
            Flags: DXGI_SWAP_CHAIN_FLAG_FRAME_LATENCY_WAITABLE_OBJECT.0 as u32,
            ..Default::default()
        };
        // SAFETY: creation calls; the handle is closed in `drop`.
        unsafe {
            let chain: IDXGISwapChain2 = attempt(|| g.factory.CreateSwapChainForComposition(&g.dev, &d, None))?.cast()?;
            attempt(|| chain.SetMaximumFrameLatency(1))?;
            let wait = chain.GetFrameLatencyWaitableObject();
            Ok(Chain { chain, wait })
        }
    }
}

/// Waits until Windows can take a frame. Frames handed over without waiting, as in `wipe`, leave signals behind: with them the queue would
/// grow at each opening, and every letter would be seen two refreshes later than after the last one.
fn next_refresh(wait: HANDLE) {
    // SAFETY: a live handle; a screen that is off must not hold the thread for long.
    unsafe {
        WaitForSingleObject(wait, 100);
        while WaitForSingleObject(wait, 0) == WAIT_OBJECT_0 {}
    }
}

/// The part of the window that is drawn on, and its pictures.
struct Canvas {
    /// In px of the window.
    at: RECT,
    /// The screen behind, and what lies under the layer being drawn, in seven sizes.
    back: Pic,
    ground: Pic,
    small: Vec<Pic>,
    /// Everything at rest; the same with the lamp in its rims; what moves on top of it.
    kept: Pic,
    lamps: Pic,
    top: Pic,
    /// All words.
    ink: Pic,
    /// None: a test, which looks at `shown`.
    chain: Option<Chain>,
    shown: Option<Pic>,
}

impl Canvas {
    fn new(g: &Gpu, at: RECT, scale: f32, screen: bool) -> Result<Canvas> {
        let (w, h) = size(at);
        let pic = || g.pic(w, h);
        let z = ink::fine(scale);
        Ok(Canvas {
            at,
            back: pic()?,
            ground: pic()?,
            small: (1..=6).map(|k| g.pic(w >> k, h >> k)).collect::<Result<_>>()?,
            kept: pic()?,
            lamps: pic()?,
            top: pic()?,
            ink: g.pic((w as f32 * z).ceil() as u32, (h as f32 * z).ceil() as u32)?,
            chain: if screen { Some(Chain::new(g, w, h)?) } else { None },
            shown: if screen { None } else { Some(pic()?) },
        })
    }

    /// px of the window to px of the canvas, cut to it.
    fn cut(&self, r: Box4) -> RECT {
        let (w, h) = size(self.at);
        let on = |v: f32, from: i32, most: u32| (v - from as f32).clamp(0.0, most as f32) as i32;
        RECT { left: on(r[0].floor(), self.at.left, w), top: on(r[1].floor(), self.at.top, h), right: on(r[2].ceil(), self.at.left, w), bottom: on(r[3].ceil(), self.at.top, h) }
    }

    fn wipe(&self, g: &Gpu) -> Result<()> {
        for p in [&self.back, &self.ground, &self.kept, &self.lamps, &self.top, &self.ink].into_iter().chain(&self.small) {
            g.clear(p, [0.0; 4]);
        }
        if let Some(c) = &self.chain {
            for _ in 0..2 {
                // SAFETY: buffers of a live chain; the window is cloaked.
                unsafe {
                    let to = target(g, &c.chain)?;
                    g.ctx.ClearRenderTargetView(&to, &[0.0; 4]);
                    c.chain.Present(0, DXGI_PRESENT(0)).ok()?;
                }
            }
        }
        // SAFETY: hands the work over, or the copy would stay until the next opening; and the driver gives back what it had set aside for it,
        // several MB more after each of the first openings.
        unsafe {
            g.ctx.Flush();
            g.dev.cast::<IDXGIDevice3>()?.Trim();
        }
        Ok(())
    }
}

fn target(g: &Gpu, chain: &IDXGISwapChain2) -> Result<ID3D11RenderTargetView> {
    // SAFETY: the buffer to be drawn next.
    unsafe {
        let buffer: ID3D11Texture2D = chain.GetBuffer(0)?;
        super::made(|r| g.dev.CreateRenderTargetView(&buffer, None, Some(r)))
    }
}

fn size(r: RECT) -> (u32, u32) {
    ((r.right - r.left).max(0) as u32, (r.bottom - r.top).max(0) as u32)
}

fn union(a: RECT, b: RECT) -> RECT {
    RECT { left: a.left.min(b.left), top: a.top.min(b.top), right: a.right.max(b.right), bottom: a.bottom.max(b.bottom) }
}

fn both(a: RECT, b: RECT) -> RECT {
    RECT { left: a.left.max(b.left), top: a.top.max(b.top), right: a.right.min(b.right), bottom: a.bottom.min(b.bottom) }
}

fn moved(r: RECT, x: i32, y: i32) -> RECT {
    RECT { left: r.left + x, top: r.top + y, right: r.right + x, bottom: r.bottom + y }
}

/// A sheet with its shadow, and more on the sides where there is none: glass is blurred beyond its edge.
fn roomy(r: RECT, scale: f32) -> RECT {
    let [a, s] = [AROUND, SHADOW].map(|v| (v as f32 * scale).ceil() as i32);
    RECT { left: r.left - a, top: r.top - a, right: r.right + s, bottom: r.bottom + s }
}

/// The canvas a menu begins with: the panel and room for a list on the side where there is more of it. In px of the screen.
fn home(panel: RECT, area: RECT, scale: f32) -> RECT {
    let mut r = roomy(panel, scale);
    let beside = (BESIDE as f32 * scale).ceil() as i32;
    if area.right - panel.right >= beside.min(panel.left - area.left) {
        r.right = panel.right + beside;
    } else {
        r.left = panel.left - beside;
    }
    both(r, area)
}

/// `r`, enlarged to the size of a canvas there is. None: it is too small for `r`, or too large for `area`.
fn stretched(r: RECT, (w, h): (u32, u32), area: RECT) -> Option<RECT> {
    let (w, h) = (w as i32, h as i32);
    let left = (r.right - w).max(area.left).min(r.left);
    let top = (r.bottom - h).max(area.top).min(r.top);
    let all = RECT { left, top, right: left + w, bottom: top + h };
    (union(all, r) == all && both(all, area) == all).then_some(all)
}

/// The canvas with room for these lists as well.
fn room(canvas: RECT, lists: impl Iterator<Item = RECT>, area: RECT, scale: f32) -> RECT {
    lists.fold(canvas, |all, l| union(all, both(roomy(l, scale), area)))
}

/// Pixels of the screen, from the top row down, opaque.
fn grab<T>(at: RECT, f: impl FnOnce(&[u32]) -> Result<T>) -> Result<T> {
    let (w, h) = (at.right - at.left, at.bottom - at.top);
    let header = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() };
    let mut bits = std::ptr::null_mut();
    // SAFETY: a bitmap of w x h pixels that lives until `f` is done; everything is released on every path.
    unsafe {
        let bitmap = attempt(|| CreateDIBSection(None, &BITMAPINFO { bmiHeader: header, ..Default::default() }, DIB_RGB_COLORS, &mut bits, None, 0))?;
        let (screen, mem) = (GetDC(None), CreateCompatibleDC(None));
        let old = SelectObject(mem, bitmap.into());
        let copied = attempt(|| BitBlt(mem, 0, 0, w, h, Some(screen), at.left, at.top, SRCCOPY));
        let _ = GdiFlush();
        let r = copied.and_then(|_| {
            let px = std::slice::from_raw_parts_mut(bits as *mut u32, w as usize * h as usize);
            px.iter_mut().for_each(|p| *p |= 0xFF00_0000);
            f(px)
        });
        SelectObject(mem, old);
        let _ = DeleteDC(mem);
        ReleaseDC(None, screen);
        let _ = DeleteObject(bitmap.into());
        r
    }
}

/// A menu that is open.
struct Open {
    state: State,
    /// Where may be drawn: the work area, in px of the screen. The window lies over all of it.
    area: RECT,
    canvas: Canvas,
    /// How much of the canvas has the copy of the screen, in px of the window.
    seen: RECT,
    /// The words of the panel and of the lists; None: they have changed.
    panel: Option<Page>,
    /// The row that was being dragged when they were drawn.
    held: Option<usize>,
    pages: Vec<(u64, Page)>,
    /// The lists in the picture of all words, none of them in motion. None: it has to be put together again.
    inked: Option<Vec<u64>>,
    /// The layers in `kept`, and the lamp in `lamps`.
    layers: Vec<Vec<Shape>>,
    lamp: f32,
    slow: u32,
    /// The canvas is larger than it was at the opening.
    grown: bool,
}

pub struct View {
    g: Gpu,
    /// None in tests that draw into a picture.
    pub stage: Option<Stage>,
    tone: Tone,
    /// Whether the last opening that could see the screen had the bright water.
    last: bool,
    open: Option<Open>,
    /// Kept while the menu is hidden: the canvas, and the words of the panel with what they were drawn for.
    spare: Option<(Canvas, f32)>,
    words: Option<(Page, Vec<super::state::Span>, Scene, bool, POINT)>,
    #[cfg(test)]
    pub scenery: fn(i32, i32) -> u32,
}

fn shape(at: Box4, form: Box4, tint: [f32; 3], amount: f32) -> Shape {
    Shape { at, form, tint: v4(tint, amount), ..Shape::default() }
}

fn v4(c: [f32; 3], a: f32) -> Box4 {
    [c[0], c[1], c[2], a]
}

fn blend(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [0, 1, 2].map(|i| mix(a[i], b[i], t))
}

/// Corner, width of the bent edge, how far it bends, blur.
fn form(px: f32, corner: f32, at: Box4, bevel: f32, bend: f32, blur: f32) -> Box4 {
    let half = at[3] / 2.0;
    let r = corner.min(at[2] / 2.0).min(half);
    [r, bevel.min((r * 1.3).max(5.0)).min(half).max(2.0), bend, (blur * px / 0.84).max(1.0).log2()]
}

impl View {
    /// `wake` is set when the device is lost.
    pub fn new(stage: Option<Stage>, wake: HANDLE) -> Result<View> {
        Ok(View {
            g: Gpu::new(wake)?,
            stage,
            tone: Tone::default(),
            last: false,
            open: None,
            spare: None,
            words: None,
            #[cfg(test)]
            scenery: |_, _| 0xFF00_0000,
        })
    }

    pub fn state(&mut self) -> Option<&mut State> {
        self.open.as_mut().map(|o| &mut o.state)
    }

    pub fn lost(&self) -> bool {
        self.g.lost()
    }

    /// Everything up to the first frame. `area`: where may be drawn, inside one monitor.
    pub fn open(&mut self, scene: Scene, area: RECT, moving: bool, solid: bool) -> Result<()> {
        self.open = None;
        let scale = scene.scale;
        let panel = both(scene.place, area);
        if size(panel).0 == 0 || size(panel).1 == 0 || !scale.is_finite() || !(0.5..=8.0).contains(&scale) {
            return Err(E_INVALIDARG.into());
        }
        let at = home(panel, area, scale);
        let spare = self.spare.take().filter(|(_, z)| *z == scale).and_then(|(c, _)| Some((stretched(at, size(c.at), area)?, c)));
        let canvas = match spare {
            Some((at, c)) => Canvas { at: moved(at, -area.left, -area.top), ..c },
            None => Canvas::new(&self.g, moved(at, -area.left, -area.top), scale, self.stage.is_some())?,
        };
        let at = canvas.at;
        let mut seen = at;
        // Clear, not black, wherever the screen has not been copied.
        self.g.clear(&canvas.back, [0.0, 0.0, 0.0, 1.0]);
        if solid {
            self.tone = Tone::SOLID;
        } else {
            // The copy is what an opening waits for: only what the panel needs. `complete` takes the rest.
            seen = both(moved(roomy(panel, scale), -area.left, -area.top), at);
            let (last, on) = (self.last, moved(panel, -area.left - seen.left, -area.top - seen.top));
            self.tone = self.look(&canvas, moved(seen, area.left, area.top), moved(seen, -at.left, -at.top), |px, w| {
                Tone::of(&cells(px, w, on, CELL * scale / UNIT), last)
            })?;
            self.last = self.tone.bright;
        }
        let state = State::new(scene, POINT { x: area.left, y: area.top }, moving);
        self.open = Some(Open { state, area, canvas, seen, panel: None, held: None, pages: vec![], inked: None, layers: vec![], lamp: f32::NAN, slow: 0, grown: false });
        self.colour()?;
        if let Some((page, spans, scene, bright, corner)) = self.words.take()
            && let Some(o) = &mut self.open
            && scene == o.state.scene
            && bright == self.tone.bright
            && corner == o.corner()
        {
            (o.panel, o.state.spans) = (Some(page), spans);
        }
        self.frame(0.0).map(|_| ())
    }

    /// Copies the screen at `from` to `to` in the canvas and lets `f` look at the pixels, whose rows are as long as `to` is wide.
    fn look<T>(&self, c: &Canvas, from: RECT, to: RECT, f: impl FnOnce(&[u32], usize) -> T) -> Result<T> {
        let w = (to.right - to.left) as u32;
        let take = |px: &[u32]| {
            let part = D3D11_BOX { left: to.left as u32, top: to.top as u32, front: 0, right: to.right as u32, bottom: to.bottom as u32, back: 1 };
            // SAFETY: as many pixels as the box holds, copied during the call.
            unsafe { self.g.ctx.UpdateSubresource(&c.back.tex, 0, Some(&part), px.as_ptr().cast(), w * 4, 0) };
            Ok(f(px, w as usize))
        };
        #[cfg(test)]
        if self.stage.is_none() {
            return take(&(from.top..from.bottom).flat_map(|y| (from.left..from.right).map(move |x| (x, y))).map(|(x, y)| (self.scenery)(x, y)).collect::<Vec<_>>());
        }
        grab(from, take)
    }

    /// Copies the part of the screen behind the canvas that the first frame did without: there are only lists, and none has been drawn yet.
    pub fn complete(&mut self) -> Result<()> {
        let Some(o) = self.open.as_ref().filter(|o| o.seen != o.canvas.at) else { return Ok(()) };
        self.strips(&o.canvas, o.seen, o.area)?;
        if let Some(o) = &mut self.open {
            // What is at rest is drawn on the copy.
            o.layers.clear();
            (o.seen, o.lamp) = (o.canvas.at, f32::NAN);
        }
        Ok(())
    }

    /// Copies the screen behind all of the canvas but `seen`: there it may already show the menu.
    fn strips(&self, c: &Canvas, seen: RECT, area: RECT) -> Result<()> {
        let RECT { left, top, right, bottom } = c.at;
        let strips = [(left, top, right, seen.top), (left, seen.bottom, right, bottom), (left, seen.top, seen.left, seen.bottom), (seen.right, seen.top, right, seen.bottom)];
        for (l, t, r, b) in strips.into_iter().filter(|s| s.0 < s.2 && s.1 < s.3) {
            let strip = RECT { left: l, top: t, right: r, bottom: b };
            self.look(c, moved(strip, area.left, area.top), moved(strip, -left, -top), |_, _| ())?;
        }
        Ok(())
    }

    fn colour(&mut self) -> Result<()> {
        if let Some(s) = &mut self.stage {
            s.colour(&self.tone)?;
        }
        self.under()?;
        if let (Some(s), Some(o)) = (&mut self.stage, &self.open)
            && let Some(c) = &o.canvas.chain
        {
            s.picture(&c.chain, o.canvas.at)?;
        }
        Ok(())
    }

    /// Transparency has been turned off while the menu is open. It stays off until the next opening: the screen behind cannot be
    /// copied any more, the menu itself is on it.
    pub fn harden(&mut self) -> Result<()> {
        let Some(o) = &mut self.open else { return Ok(()) };
        if self.tone.solid {
            return Ok(());
        }
        self.g.clear(&o.canvas.back, [0.0, 0.0, 0.0, 1.0]);
        o.seen = o.canvas.at;
        o.forget();
        self.tone = Tone::SOLID;
        self.frame(0.0)?;
        if let Some(s) = &mut self.stage {
            s.colour(&self.tone)?;
        }
        self.under()
    }

    pub fn update(&mut self, scene: Scene) {
        if let Some(o) = &mut self.open
            && o.state.scene != scene
            && scene.scale == o.state.scene.scale
        {
            (o.state.scene, o.panel) = (scene, None);
        }
    }

    pub fn list(&mut self, list: List) {
        if let Some(o) = &mut self.open {
            o.pages.retain(|p| p.0 != list.id);
            o.state.list(list);
        }
    }

    /// Hides nothing by itself: wipes the copy of the screen and gets ready for the next opening.
    pub fn close(&mut self) -> Result<()> {
        let Some(o) = self.open.take() else { return Ok(()) };
        let (scale, corner) = (o.state.scene.scale, o.corner());
        o.canvas.wipe(&self.g)?;
        if !o.grown {
            if let Some(page) = o.panel.filter(|_| o.held.is_none()) {
                self.words = Some((page, o.state.spans, o.state.scene, self.tone.bright, corner));
            }
            self.spare = Some((o.canvas, scale));
        } else {
            // It had grown for a wide list.
            drop(o.canvas);
            let home = moved(home(both(o.state.scene.place, o.area), o.area, scale), -o.area.left, -o.area.top);
            self.spare = Some((Canvas::new(&self.g, home, scale, self.stage.is_some())?, scale));
        }
        Ok(())
    }

    /// `dt` seconds later, drawn and handed over. False: nothing moves any more.
    pub fn frame(&mut self, dt: f32) -> Result<bool> {
        if self.open.as_ref().is_some_and(|o| !o.state.sheets.is_empty()) {
            self.complete()?;
        }
        self.grow()?;
        self.pages()?;
        let Some(o) = &mut self.open else { return Ok(false) };
        if let Some(c) = &o.canvas.chain {
            next_refresh(c.wait);
        }
        let began = Instant::now();
        let busy = o.state.step(dt.max(0.001));
        self.g.clock_in();
        let drawn = self.draw();
        let card = self.g.clock_out();
        drawn?;
        self.under()?;
        // Tests draw on the processor: always slow.
        if !cfg!(test) {
            self.pace(card.unwrap_or(0.0).max(began.elapsed().as_secs_f32() * 1000.0));
        }
        Ok(busy)
    }

    /// Too slow for motion: three frames in a row end it for this opening.
    fn pace(&mut self, ms: f32) {
        if let Some(o) = &mut self.open {
            o.slow = if ms > SLOW { o.slow + 1 } else { 0 };
            if o.slow >= SLOW_RUN {
                o.state.moving = false;
            }
        }
    }

    /// The canvas grows for a list that needs more room: a new one, drawn before it takes the place of the old one.
    fn grow(&mut self) -> Result<()> {
        let Some(o) = &self.open else { return Ok(()) };
        let (scale, old) = (o.state.scene.scale, o.canvas.at);
        let (x, y) = (o.area.left, o.area.top);
        let sheets = o.state.sheets.iter().map(|s| s.list.place).chain([o.state.scene.place]);
        let need = moved(room(moved(old, x, y), sheets, o.area, scale), -x, -y);
        if need == old {
            return Ok(());
        }
        self.complete()?;
        let Some(o) = &self.open else { return Ok(()) };
        let new = Canvas::new(&self.g, need, scale, self.stage.is_some())?;
        self.g.clear(&new.back, [0.0, 0.0, 0.0, 1.0]);
        let (dx, dy) = (old.left - need.left, old.top - need.top);
        // SAFETY: the old picture fits into the new one.
        unsafe { self.g.ctx.CopySubresourceRegion(&new.back.tex, 0, dx as u32, dy as u32, 0, &o.canvas.back.tex, 0, None) };
        if !self.tone.solid {
            self.strips(&new, old, o.area)?;
        }
        let Some(o) = &mut self.open else { return Ok(()) };
        // Kept until the new one is on the screen.
        let _old = std::mem::replace(&mut o.canvas, new);
        o.forget();
        (o.grown, o.seen) = (true, need);
        self.pages()?;
        self.draw()?;
        if let (Some(s), Some(c)) = (&mut self.stage, self.open.as_ref().map(|o| &o.canvas))
            && let Some(chain) = &c.chain
        {
            s.picture(&chain.chain, c.at)?;
            super::hand_over();
        }
        Ok(())
    }

    /// Draws the words that have changed.
    pub fn pages(&mut self) -> Result<()> {
        let (g, bright) = (&self.g, self.tone.bright);
        let Some(o) = &mut self.open else { return Ok(()) };
        let (corner, window) = (o.corner(), (o.area.left, o.area.top));
        let (corner, scale) = ((corner.x, corner.y), o.state.scene.scale);
        let held = o.state.held();
        if o.panel.is_none() || o.held != held {
            o.held = held;
            let (page, spans) = ink::page(g, Says::Panel(&o.state.scene, held), o.state.scene.place, corner, window, scale, bright)?;
            (o.panel, o.state.spans, o.inked) = (Some(page), spans, None);
        }
        o.pages.retain(|p| o.state.sheets.iter().any(|s| s.list.id == p.0));
        for s in o.state.sheets.iter_mut().filter(|s| !s.drop.leaving) {
            if !o.pages.iter().any(|p| p.0 == s.list.id) {
                let (page, spans) = ink::page(g, Says::List(&s.list.rows, s.list.text), s.list.place, corner, window, scale, bright)?;
                o.pages.push((s.list.id, page));
                (s.spans, o.inked) = (spans, None);
            }
        }
        Ok(())
    }

    /// The live picture under everything that is at rest.
    fn under(&mut self) -> Result<()> {
        let (Some(stage), Some(o)) = (&mut self.stage, &self.open) else { return Ok(()) };
        let px = |b: Box4| b.map(|v| (v * o.state.px).round());
        let corner = super::motion::CORNER;
        let lists: Vec<_> = o.state.sheets.iter().take(LIVES - 1).filter(|s| s.drop.still).map(|s| (s.list.id, px(s.drop.goal), corner * o.state.px)).collect();
        stage.show((px(o.state.units(o.state.scene.place)), Plate::PANEL * UNIT * o.state.px), &lists)
    }

    // What everything looks like.

    fn panel(&self, s: &State) -> Shape {
        let at = s.units(s.scene.place);
        Shape {
            cast: [20.0, 24.0, 5.0, 0.115],
            more: [0.5, 1.0, 1.25, 0.6],
            dyed: [1.0, self.tone.shows(), 1.0, 0.0],
            ..shape(at, form(s.px, Plate::PANEL * UNIT, at, 15.0, 34.0, 18.0), self.veil(), VEIL)
        }
    }

    fn veil(&self) -> [f32; 3] {
        if self.tone.bright { self.tone.water().1 } else { [0.043, 0.2, 0.34] }
    }

    fn plate(&self, s: &State, p: &Plate) -> Shape {
        let at = s.units(p.place);
        let (tint, thin) = if self.tone.bright { ([0.25, 0.55, 1.0], 0.6) } else { ([0.62, 0.68, 0.82], 1.0) };
        let (amount, rim, cast) = match (p.field, p.focus) {
            (false, _) => (0.07, 1.0, [8.0, 9.0, 7.0, 0.07]),
            (true, false) => (0.09, 1.0, [7.0, 11.0, 7.0, 0.085]),
            (true, true) => (0.20, 1.5, [7.0, 11.0, 7.0, 0.085]),
        };
        Shape {
            cast,
            more: [0.5, 1.0, rim, 0.35],
            dyed: [0.0, 0.0, 0.0, 1.0],
            ..shape(at, form(s.px, p.corner * UNIT, at, 9.0, 15.3, 5.0), tint, amount * thin)
        }
    }

    /// `live`: there is a live picture under it when it is at rest.
    fn sheet(&self, s: &State, q: &Sheet, live: bool) -> Shape {
        let skin = q.drop.skin();
        let m = if q.drop.still { 1.0 } else { q.drop.matt.clamp(0.0, 1.0) };
        let round = skin.at[2].min(skin.at[3]) / 2.0;
        // Over the panel nothing is seen through its first drop, or the rows under it would look like stains.
        let shows = if meet(q.drop.goal, s.units(s.scene.place)) { m * self.tone.shows() } else { self.tone.shows() };
        Shape {
            cast: [mix(5.0, 12.0, m), mix(9.0, 18.0, m), 8.0, 0.17 * mix(0.6, 1.0, m)],
            more: [1.0 - m, 1.0, mix(1.25, 1.0, m), 0.6 * m],
            root: skin.root,
            wave: skin.wave,
            bead: skin.bead,
            off: skin.off,
            dyed: [if self.tone.solid { 1.0 } else { mix(0.4, 1.0, m) }, shows, if live && q.drop.still { q.clear } else { 0.0 }, 0.0],
            ..shape(
                skin.at,
                form(s.px, skin.corner, skin.at, mix(round.min(24.0), 13.0, m), mix((20.0 + round * 0.5).min(62.0), 23.8, m), mix(1.6, 18.0, m)),
                self.veil(),
                mix(0.12, VEIL, m),
            )
        }
    }

    fn capsule(&self, q: &Cap) -> Shape {
        let mut c = q.hue;
        if self.tone.bright && c[2] > c[0] + 0.12 && c[1] > c[0] {
            // Blue would not be seen on blue.
            c = blend(c, [0.05, 0.78, 0.93], 0.6);
        }
        let mut calm = c;
        while luminance(calm) > 0.21 {
            calm = blend(calm, [0.02, 0.05, 0.16], 0.06);
        }
        let ([x, y, w, h], span, goal) = (q.place(), q.span, q.goal);
        let mut oil = q.oil.line(w, h);
        // In rows with two lines it lies between them.
        oil[3] -= h * 0.068 * ((h / UNIT - 40.0) / 4.0).clamp(0.0, 1.0);
        let show = q.show.x.clamp(0.0, 1.0);
        let full = if span.small { 0.072 } else { 0.16 };
        let right = span.end > 0.0;
        // Only as far as the room allows: up to what stands at the right end, or to the wall.
        let (room, wide) = if right { (span.end - 5.0, span.stop - span.from + span.end - span.next) } else { (goal[0] + goal[2] - 10.0, span.stop - span.from) };
        let fits = (room - span.from) / wide.max(1.0) - 1.0;
        let away = (x + w / 2.0 - goal[0] - goal[2] / 2.0).hypot(y + h / 2.0 - goal[1] - goal[3] / 2.0);
        let zoom = 1.0 + fits.clamp(0.0, full) * show * (1.0 - 0.5 * (away / 34.0).min(1.0));
        let gone = x - goal[0];
        let gap = if right { (span.from + (span.stop - span.from) * zoom + span.end - (span.end - span.next) * zoom) / 2.0 } else { 1e5 };
        let deep = q.press.x.clamp(0.0, 1.0);
        let tap = q.tap.map_or([0.0; 4], |[tx, ty, t]| {
            let strong = (-t / 0.5).exp() * (t / 0.07).min(1.0) * ((1.2 - t) / 0.3).clamp(0.0, 1.0);
            [x + tx, y + ty, 8.0 + 210.0 * t * (1.0 - 0.36 * t), strong]
        });
        let at = [x, y + 1.2 * q.press.x, w, h];
        let cast = [2.0 - 1.5 * deep, 6.0 * (1.0 - 0.85 * deep), 7.0 * (1.0 - 0.6 * deep), 0.11 * (1.0 - 0.75 * deep)];
        Shape {
            glow: v4(c, 0.74),
            cast: [0, 1, 2, 3].map(|i| mix(cast[i], [2.0, 13.0, 13.0, 0.30][i], q.lift.x.clamp(0.0, 1.0))),
            more: [q.light, show, 2.0, deep],
            lens: [span.from + gone, gap + gone, span.end + gone, zoom],
            oil,
            tap,
            ..shape(at, form(self.open.as_ref().map_or(1.0, |o| o.state.px), h / 2.0, at, 28.0, 26.0, 1.4), calm, 1.0)
        }
    }

    // One frame.

    fn draw(&mut self) -> Result<()> {
        let Some(o) = &self.open else { return Ok(()) };
        let (g, s, c) = (&self.g, &o.state, &o.canvas);
        let (above, below, fall) = self.tone.water();
        let panel = self.panel(s);
        let sheets: Vec<Shape> = s.sheets.iter().enumerate().map(|(i, q)| self.sheet(s, q, i < LIVES - 1 && !self.tone.solid)).collect();
        let cap = s.cap.as_ref().map(|q| (self.capsule(q), q.on));

        let (w, h) = size(c.at);
        let z = ink::fine(s.scene.scale);
        let mut f = Frame {
            size: [w as f32, h as f32],
            px: s.px,
            origin: [c.at.left as f32, c.at.top as f32],
            light: s.lamp(),
            dim: 1.0,
            ink: [z / c.ink.w as f32, z / c.ink.h as f32],
            mean: v4(self.tone.mean, 1.0),
            span: [panel.at[1], panel.at[3], fall, 0.0],
            above: v4(above, 1.0),
            below: v4(below, 1.0),
            cap: v4(self.tone.room(), 1.0),
            ..Frame::default()
        };
        let live = if self.tone.solid { vec![] } else { [panel].iter().chain(sheets.iter().zip(&s.sheets).take(LIVES - 1).filter(|(_, q)| q.drop.still).map(|(l, _)| l)).map(|l| l.at).collect() };
        f.lives = live.len() as i32;
        f.live[..live.len()].copy_from_slice(&live);

        let inked: Vec<u64> = s.sheets.iter().map(|q| q.list.id).collect();
        let at_rest = s.sheets.iter().all(|q| q.drop.still);
        if !at_rest || o.inked.as_ref() != Some(&inked) {
            self.ink(o, &sheets, f)?;
        }

        // The capsule lies on one of the sheets; what is above that one covers it.
        let floor = cap.and_then(|(_, on)| on).and_then(|id| inked.iter().position(|i| *i == id)).map_or(0, |i| i + 1);
        let over = cap.and_then(|(q, _)| sheets.iter().skip(floor).position(|l| meet(l.at, q.at))).map_or(sheets.len(), |i| i + floor);
        let resting = s.sheets.iter().take(over).take_while(|q| q.drop.still && (q.clear >= 1.0 || self.tone.solid)).count();

        let plates: Vec<Shape> = s.scene.plates.iter().take(SHAPES / 2).map(|p| self.plate(s, p)).collect();
        let mut layers = vec![vec![panel], plates];
        layers.extend(sheets[..resting].iter().map(|l| vec![*l]));
        let have = if layers.starts_with(&o.layers) { o.layers.len() } else { 0 };
        if have == 0 {
            g.copy(&c.back, &c.kept);
        }
        for (i, l) in layers.iter().enumerate().skip(have) {
            self.layer(&mut f, c, Pass::Glass, l, (i == 1).then_some(panel), &c.kept)?;
        }
        let all = RECT { left: 0, top: 0, right: w as i32, bottom: h as i32 };
        if have < layers.len() || o.lamp != f.light {
            let flat: Vec<Shape> = layers.iter().flatten().copied().take(SHAPES).collect();
            fill(&mut f, &flat, None);
            g.frame(&f)?;
            g.pass(Pass::Rims, &[&c.kept], &c.lamps.target, (w, h), all);
        }
        f.dim = 0.0;
        let mut from = &c.lamps;
        if resting < sheets.len() || cap.is_some() {
            g.copy(&c.lamps, &c.top);
            from = &c.top;
        }
        for l in &sheets[resting..over] {
            self.layer(&mut f, c, Pass::Glass, &[*l], None, &c.top)?;
        }
        let mut last = vec![Shape::default()];
        if let Some((q, _)) = cap {
            let within = |b: &Shape| q.at[0] >= b.at[0] && q.at[1] >= b.at[1] && q.at[0] + q.at[2] <= b.at[0] + b.at[2] && q.at[1] + q.at[3] <= b.at[1] + b.at[3];
            let on = sheets[..over].iter().rev().chain([&panel]).find(|b| within(b)).copied();
            self.layer(&mut f, c, Pass::Aqua, &[q], on, &c.top)?;
            last = vec![q];
        }
        for l in &sheets[over..] {
            self.layer(&mut f, c, Pass::Glass, &[*l], None, &c.top)?;
            last.push(*l);
        }
        last.truncate(SHAPES);
        fill(&mut f, &last, None);
        g.frame(&f)?;
        let show = |to: &ID3D11RenderTargetView| g.pass(Pass::Last, &[from, &c.small[0], &c.small[1], &c.small[2], &c.small[3], &c.small[4], &c.small[5], &c.back, &c.ink], to, (w, h), all);
        if let Some(chain) = &c.chain {
            show(&target(g, &chain.chain)?);
            // SAFETY: hands over the frame just drawn. 1: for the next refresh; with 0 it would only replace the last one, 2500 times a second.
            unsafe { chain.chain.Present(1, DXGI_PRESENT(0)).ok()? };
        } else if let Some(p) = &c.shown {
            show(&p.target);
        }
        let light = f.light;
        if let Some(o) = &mut self.open {
            (o.layers, o.lamp, o.inked) = (layers, light, at_rest.then_some(inked));
        }
        Ok(())
    }

    /// One layer of glass over `onto`: its shadow, the blur, the glass. Everything else stays.
    fn layer(&self, f: &mut Frame, c: &Canvas, pass: Pass, shapes: &[Shape], on: Option<Shape>, onto: &Pic) -> Result<()> {
        let g = &self.g;
        let cut = c.cut(reach(shapes, f.px));
        if shapes.is_empty() || cut.left >= cut.right || cut.top >= cut.bottom {
            return Ok(());
        }
        fill(f, shapes, on);
        g.frame(f)?;
        let full = size(c.at);
        g.pass(Pass::Ground, &[onto], &c.ground.target, full, cut);
        let mut from = &c.ground;
        // Glass that has set shows the screen behind and nothing of ours, as the live picture does that takes its place. A drop, a plate and the
        // capsule bend what is drawn. `ground` in the shader takes its shadow away by the same measure.
        let mut dry = ((shapes[0].dyed[0] - 0.4) / 0.6).clamp(0.0, 1.0);
        for to in &c.small {
            g.page(&super::gpu::Page { text: [std::mem::take(&mut dry), 0.0, 1.0 / to.w as f32, 1.0 / to.h as f32], ..Default::default() })?;
            let (x, y) = (to.w as f32 / full.0 as f32, to.h as f32 / full.1 as f32);
            let part = RECT {
                left: (cut.left as f32 * x) as i32,
                top: (cut.top as f32 * y) as i32,
                right: ((cut.right as f32 * x).ceil() as i32).min(to.w as i32),
                bottom: ((cut.bottom as f32 * y).ceil() as i32).min(to.h as i32),
            };
            g.pass(Pass::Down, &[from, &c.back], &to.target, (to.w, to.h), part);
            from = to;
        }
        let s = &c.small;
        g.pass(pass, &[&c.ground, &s[0], &s[1], &s[2], &s[3], &s[4], &s[5], &c.back, &c.ink], &onto.target, full, cut);
        Ok(())
    }

    /// The picture of all words: those of the panel, and for each list the words under it taken away and its own put there.
    fn ink(&self, o: &Open, sheets: &[Shape], mut f: Frame) -> Result<()> {
        let (g, c, s) = (&self.g, &o.canvas, &o.state);
        let z = ink::fine(s.scene.scale);
        let full = (c.ink.w, c.ink.h);
        let texels = |b: Box4| {
            let at = |v: f32, from: i32, most: u32| ((v * s.px - from as f32) * z).clamp(0.0, most as f32);
            let (l, t) = (c.at.left, c.at.top);
            RECT {
                left: at(b[0], l, full.0).floor() as i32,
                top: at(b[1], t, full.1).floor() as i32,
                right: at(b[0] + b[2], l, full.0).ceil() as i32,
                bottom: at(b[1] + b[3], t, full.1).ceil() as i32,
            }
        };
        let put = |p: &Page, part: Box4, [seen, low]: [f32; 2], cut: bool| -> Result<()> {
            let place = [p.at[0], p.at[1], low * s.px * z, seen];
            g.page(&super::gpu::Page { place, text: [z, if cut { 1.0 } else { 0.0 }, 1.0 / p.pic.w as f32, 1.0 / p.pic.h as f32] })?;
            g.pass(Pass::Word, &[&p.pic], &c.ink.target, full, texels([part[0], part[1] + low, part[2], part[3]]));
            Ok(())
        };
        g.clear(&c.ink, [0.0; 4]);
        g.frame(&f)?;
        if let Some(p) = &o.panel {
            put(p, s.units(s.scene.place), [1.0, 0.0], false)?;
        }
        for (q, l) in s.sheets.iter().zip(sheets) {
            fill(&mut f, &[*l], None);
            g.frame(&f)?;
            g.page(&super::gpu::Page { text: [z, 1.0, 0.0, 0.0], ..Default::default() })?;
            let [a, b, r, d] = reach(&[*l], 1.0);
            g.pass(Pass::Wipe, &[], &c.ink.target, full, texels([a, b, r - a, d - b]));
            let Some((_, page)) = o.pages.iter().find(|p| p.0 == q.list.id) else { continue };
            match s.lines(q) {
                None => put(page, q.drop.goal, [1.0, 0.0], true)?,
                Some(lines) => {
                    for (row, line) in q.list.rows.iter().zip(lines).filter(|(_, line)| line[0] > 0.0) {
                        put(page, s.units(row.place), line, true)?;
                    }
                }
            }
        }
        Ok(())
    }
}

/// How much of its veil the glass has.
const VEIL: f32 = 0.1;

fn fill(f: &mut Frame, shapes: &[Shape], on: Option<Shape>) {
    let n = shapes.len().min(SHAPES);
    f.shapes[..n].copy_from_slice(&shapes[..n]);
    f.count = n as i32;
    (f.on, f.on_corner) = on.map_or(([0.0; 4], 0.0), |o| (o.at, o.form[0]));
}

/// Left, top, right, bottom of everything these shapes touch, blur and shadow included.
fn reach(shapes: &[Shape], px: f32) -> Box4 {
    let mut r = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
    for s in shapes {
        let drop = if s.root[2] > 0.0 { 40.0 } else { 0.0 };
        let glass = 48.0 + s.form[3].exp2() * 0.84 / px * 6.0 + s.form[2] * 0.6;
        let m = drop + glass.max(s.cast[0].max(s.cast[1]) * 2.0 + s.cast[2] * 4.0);
        let mut take = |x0: f32, y0: f32, x1: f32, y1: f32| r = [r[0].min(x0 - m), r[1].min(y0 - m), r[2].max(x1 + m), r[3].max(y1 + m)];
        take(s.at[0], s.at[1], s.at[0] + s.at[2], s.at[1] + s.at[3]);
        if s.bead[2] > 0.0 {
            take(s.bead[0], s.bead[1], s.bead[0], s.bead[1]);
        }
    }
    r.map(|v| v * px)
}

/// The mean colours of the cells behind the panel. `px`: pixels in rows of `w`.
fn cells(px: &[u32], w: usize, panel: RECT, cell: f32) -> Vec<[f32; 3]> {
    const FINE: usize = 8;
    let count = |from: i32, to: i32| (((to - from) as f32 / cell) as usize).max(1);
    let (nx, ny) = (count(panel.left, panel.right), count(panel.top, panel.bottom));
    let one = |i: usize, j: usize| {
        let mut c = [0.0; 3];
        for n in 0..FINE * FINE {
            let at = |from: i32, cells: usize, k: usize| from as usize + ((cells as f32 + (k as f32 + 0.5) / FINE as f32) * cell) as usize;
            let (x, y) = (at(panel.left, i, n % FINE).min(w - 1), at(panel.top, j, n / FINE));
            let p = px.get(y * w + x).copied().unwrap_or(0);
            for (c, s) in c.iter_mut().zip([16, 8, 0]) {
                *c += (p >> s & 0xFF) as f32 / 255.0 / (FINE * FINE) as f32;
            }
        }
        c
    };
    (0..ny).flat_map(|j| (0..nx).map(move |i| (i, j))).map(|(i, j)| one(i, j)).collect()
}

impl Open {
    /// The top left corner of the canvas on the screen.
    fn corner(&self) -> POINT {
        POINT { x: self.area.left + self.canvas.at.left, y: self.area.top + self.canvas.at.top }
    }

    /// Everything has to be drawn anew.
    fn forget(&mut self) {
        (self.panel, self.inked, self.lamp) = (None, None, f32::NAN);
        self.pages.clear();
        self.layers.clear();
    }
}
