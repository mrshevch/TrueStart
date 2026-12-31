//! What is in the menu and where everything that moves is right now: one capsule at most, any number of lists. Pure.

use windows::Win32::Foundation::{POINT, RECT};

use super::motion::*;
use super::{From, Kind, List, Lit, Row, Scene, UNIT};

/// Lists come twice as fast as in the first drawings.
const HASTE: f32 = 2.0;
/// Where the words of a row lie, for the capsule: they grow from `from` and end at `stop`; what stands at the right end begins at
/// `next` and grows from `end` (both 0: nothing there).
#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct Span {
    pub from: f32,
    pub stop: f32,
    pub next: f32,
    pub end: f32,
    /// A second line or a note: they grow less.
    pub small: bool,
}

#[derive(Clone)]
pub struct Sheet {
    pub list: List,
    pub drop: Drop,
    pub spans: Vec<Span>,
    /// How far the live picture has taken the place of the still one. It is under us a moment before we let it through.
    pub clear: f32,
    wait: f32,
}

impl Sheet {
    fn new(list: List, drop: Drop) -> Sheet {
        Sheet { list, drop, spans: vec![], clear: 0.0, wait: WAIT }
    }
}

/// How long the live picture under a list at rest gets before it is seen, and then to come up. Together with the list at rest within 1 s.
const WAIT: f32 = 0.04;
const CLEAR: f32 = 0.02;

/// The capsule.
#[derive(Clone)]
pub struct Cap {
    /// Left, top, width, height.
    pub at: [Glide; 4],
    pub goal: Box4,
    pub span: Span,
    pub hue: [f32; 3],
    pub show: Spring,
    pub oil: Oil,
    pub press: Spring,
    /// 1: it carries a row that is being dragged.
    pub lift: Spring,
    carried: [f32; 2],
    /// Where the light in the liquid stands, 0 to 1 over the width.
    pub light: f32,
    drift: f32,
    /// The swell of a press: its place in the capsule and its age.
    pub tap: Option<[f32; 3]>,
    /// The list it lies on, None: the panel. It stays there until it has left it.
    pub on: Option<u64>,
}

impl Cap {
    pub fn place(&self) -> Box4 {
        self.at.map(|g| g.x)
    }
}

struct Goal {
    at: Box4,
    span: Span,
    hue: [f32; 3],
    /// The first and the last row of its column: the hand may lead the capsule that far.
    column: [f32; 2],
    /// Where the light stands if there is no pointer: at the icon.
    sign: f32,
    on: Option<u64>,
}

pub struct State {
    /// The top left corner of the window on the screen, and px in a drawing unit.
    corner: POINT,
    pub px: f32,
    pub scene: Scene,
    pub spans: Vec<Span>,
    /// The topmost last.
    pub sheets: Vec<Sheet>,
    lit: Option<Lit>,
    pub cap: Option<Cap>,
    pub moving: bool,
    pointer: Option<(f32, f32)>,
    /// What the pointer has gone since the last step, its speed, and how much of it went to the side.
    went: f32,
    hand: f32,
    aside: f32,
    /// The lamp in the rims turns a little with the pointer: twice softened.
    lamp: [f32; 2],
    /// Nothing has been drawn yet: what is there at once does not fade in.
    first: bool,
}

/// The colour of the liquid under an icon that has none.
const PALE: [f32; 3] = [0.561, 0.706, 0.839];

pub fn meet(a: Box4, b: Box4) -> bool {
    a[0] < b[0] + b[2] && b[0] < a[0] + a[2] && a[1] < b[1] + b[3] && b[1] < a[1] + a[3]
}

impl State {
    pub fn new(scene: Scene, corner: POINT, moving: bool) -> State {
        let px = if scene.scale.is_finite() { scene.scale.clamp(0.5, 8.0) } else { 1.0 } / UNIT;
        State {
            corner,
            px,
            scene,
            spans: vec![],
            sheets: vec![],
            lit: None,
            cap: None,
            moving,
            pointer: None,
            went: 0.0,
            hand: 0.0,
            aside: 0.0,
            lamp: [0.0; 2],
            first: true,
        }
    }

    /// From px of the screen to drawing units in the window.
    pub fn units(&self, r: RECT) -> Box4 {
        [r.left - self.corner.x, r.top - self.corner.y, r.right - r.left, r.bottom - r.top].map(|v| v as f32 / self.px)
    }

    fn root(&self, f: &From) -> Root {
        let [x, y, ..] = self.units(RECT { left: f.point.x, top: f.point.y, ..RECT::default() });
        Root { x, y, side: f.side, plate: self.units(f.plate.place), corner: f.plate.corner * UNIT }
    }

    pub fn list(&mut self, list: List) {
        let goal = self.units(list.place);
        let Some(root) = list.from.as_ref().map(|f| self.root(f)) else {
            // There at once, without a drop.
            self.sheets.retain(|s| s.list.id != list.id);
            let mut drop = Drop::new(goal, Root { x: 0.0, y: 0.0, side: Side::Down, plate: [0.0; 4], corner: 0.0 });
            drop.arrive();
            self.sheets.push(Sheet::new(list, drop));
            return;
        };
        // The same list again; or the water that is running back into the same plate flows over into the new one.
        let old = self.sheets.iter().position(|s| s.list.id == list.id);
        let old = old.or_else(|| self.sheets.iter().position(|s| s.drop.leaving && s.drop.root.side == root.side && s.drop.root.plate == root.plate));
        let mut sheet = match old {
            Some(i) if self.sheets[i].drop.leaving => self.sheets.remove(i),
            Some(i) => {
                let s = &mut self.sheets[i];
                if s.drop.goal != goal {
                    s.drop.come(goal, root);
                }
                (s.list, s.spans) = (list, vec![]);
                return;
            }
            None => Sheet::new(list.clone(), Drop::new(goal, root)),
        };
        sheet.drop.come(goal, root);
        (sheet.list, sheet.spans) = (list, vec![]);
        self.sheets.push(sheet);
    }

    pub fn unlist(&mut self, id: u64) {
        self.sheets.retain(|s| s.list.id != id || s.list.from.is_some());
        for s in self.sheets.iter_mut().filter(|s| s.list.id == id) {
            s.drop.leave();
        }
    }

    pub fn lit(&mut self, to: Option<Lit>) -> bool {
        std::mem::replace(&mut self.lit, to) != to
    }

    /// The row of the panel that is being dragged.
    pub fn held(&self) -> Option<usize> {
        match self.lit {
            Some(Lit::Row(i)) if self.scene.held => Some(i),
            _ => None,
        }
    }

    pub fn pointer(&mut self, to: Option<POINT>) {
        // Without motion the light stands at the icon.
        let to = to.filter(|_| self.moving).map(|p| ((p.x - self.corner.x) as f32 / self.px, (p.y - self.corner.y) as f32 / self.px));
        if let (Some((x, y)), Some((a, b))) = (to, self.pointer) {
            self.aside = (self.aside + x - a).clamp(-90.0, 90.0);
            self.went += (x - a).hypot(y - b);
        }
        self.pointer = to;
    }

    pub fn press(&mut self, down: bool) {
        let (hold, at) = (self.pointer, self.light());
        let Some(c) = &mut self.cap else { return };
        c.press.to = if down { 1.0 } else { 0.0 };
        if down && self.moving {
            let [x, y, w, h] = c.place();
            let (px, py) = hold.unwrap_or((x + w * at, y + h / 2.0));
            c.tap = Some([px - x, py - y, 0.0]);
            c.oil.jerk(20.0, 0.0, at);
        }
    }

    fn goal(&self) -> Option<Goal> {
        let (rows, spans, i, on) = match self.lit? {
            Lit::Row(i) => (&self.scene.rows, &self.spans, i, None),
            Lit::Line(id, i) => {
                let s = self.sheets.iter().find(|s| s.list.id == id && !s.drop.leaving)?;
                (&s.list.rows, &s.spans, i, Some(id))
            }
        };
        let row = rows.get(i).filter(|r| r.kind == Kind::Ready)?;
        let at = self.units(row.place);
        if at[2] < 1.0 || at[3] < 1.0 {
            return None;
        }
        let beside = |r: &&Row| r.kind == Kind::Ready && (r.place.left, r.place.right) == (row.place.left, row.place.right);
        let tops = || rows.iter().filter(beside).map(|r| self.units(r.place)[1]);
        let span = spans.get(i).copied().unwrap_or_default();
        let sign = if span.from > 0.0 { ((span.from - at[0]) / at[2]).clamp(0.0, 1.0) } else { 0.5 };
        Some(Goal { at, span, hue: row.hue.unwrap_or(PALE), column: [tops().fold(at[1], f32::min), tops().fold(at[1], f32::max)], sign, on })
    }

    /// Where the light wants to be in the lit row, 0 to 1.
    fn light(&self) -> f32 {
        self.goal().map_or(0.5, |g| self.pointer.map_or(g.sign, |(x, _)| ((x - g.at[0]) / g.at[2]).clamp(0.0, 1.0)))
    }

    /// `dt` seconds later. False: everything is at rest and looks as before.
    pub fn step(&mut self, dt: f32) -> bool {
        let busy = self.water(dt) | self.capsule(dt) | self.lamps(dt);
        self.first = false;
        busy
    }

    fn water(&mut self, dt: f32) -> bool {
        let mut busy = false;
        for s in &mut self.sheets {
            if !s.drop.still {
                (s.clear, s.wait) = (0.0, WAIT);
                s.drop.step(dt * HASTE);
                if !self.moving && s.drop.leaving {
                    s.drop.gone = true;
                } else if !self.moving {
                    s.drop.arrive();
                }
                busy = true;
            } else if s.wait > 0.0 {
                s.wait -= dt;
                busy = true;
            } else if s.clear < 1.0 {
                s.clear = if self.moving { (s.clear + dt / CLEAR).min(1.0) } else { 1.0 };
                busy = true;
            }
        }
        self.sheets.retain(|s| !s.drop.gone);
        busy
    }

    fn capsule(&mut self, dt: f32) -> bool {
        let mut busy = false;
        let speed = std::mem::take(&mut self.went) / dt;
        self.hand += (speed - self.hand) * (1.0 - (-dt / if speed > self.hand { 0.04 } else { 0.13 }).exp());
        if self.hand < 1.0 {
            self.hand = 0.0;
        } else {
            busy = true;
        }
        let aside = std::mem::take(&mut self.aside);
        let (light, goal, held) = (self.light(), self.goal(), self.held().is_some());
        let Some(g) = goal else {
            let Some(c) = &mut self.cap else { return busy };
            c.show.to = 0.0;
            // Twice as fast as it comes: gone within 0.15 s.
            c.show.step(dt * 2.0);
            if !self.moving || c.show.x < 0.02 {
                self.cap = None;
            }
            // Even the frame without it has to be drawn.
            return true;
        };
        let at_once = self.first || !self.moving;
        let c = self.cap.get_or_insert_with(|| {
            busy = true;
            let mut show = Spring::new(if at_once { 1.0 } else { 0.0 }, 24.0, 1.0);
            show.to = 1.0;
            Cap { at: g.at.map(Glide::new), goal: g.at, span: g.span, hue: g.hue, show, oil: Oil::default(), press: Spring::new(0.0, 34.0, 0.85), lift: Spring::new(0.0, 34.0, 1.0), carried: [0.0; 2], light, drift: light, tap: None, on: g.on }
        });
        busy |= c.goal != g.at || c.span != g.span;
        (c.goal, c.span, c.show.to) = (g.at, g.span, 1.0);
        for (glide, to) in c.at.iter_mut().zip(g.at) {
            glide.to = to;
        }
        // A quick hand carries the capsule itself, within its column.
        let led = if held { 0.0 } else if self.pointer.is_some() { soft(25.0, 240.0, self.hand) } else { 0.0 };
        if led > 0.0 && let Some((_, y)) = self.pointer {
            let off = (y - g.at[1] - g.at[3] / 2.0).clamp(-g.at[3], g.at[3]);
            c.at[1].to = (g.at[1] + off * led).min(g.column[1]).max(g.column[0]);
        }
        let far = (c.at[0].to - c.at[0].x).hypot(c.at[1].to - c.at[1].x);
        let pace = (13.0 + 8.0 * led) / (1.0 + far / 1100.0);
        let t = 1.0 - (-3.0 * dt).exp();
        for (hue, to) in c.hue.iter_mut().zip(g.hue) {
            if (to - *hue).abs() < 0.004 {
                *hue = to;
            } else {
                *hue += (to - *hue) * t;
                busy = true;
            }
        }
        let t = 1.0 - (-4.4 * dt).exp();
        c.drift += (light - c.drift) * t;
        c.light += (c.drift - c.light) * t;
        if (light - c.light).abs() > 0.004 {
            busy = true;
        }
        let before = [0, 1].map(|i| c.at[i].v + c.carried[i]);
        // A row that is dragged is where the hand is.
        c.carried = [0, 1].map(|i| if held { (c.at[i].to - c.at[i].x) / dt.max(0.008) } else { 0.0 });
        busy |= c.carried != [0.0; 2];
        for glide in &mut c.at {
            busy |= !glide.still();
            if held { glide.arrive() } else { glide.step(dt, pace) }
        }
        c.lift.to = if held { 1.0 } else { 0.0 };
        if held {
            c.press.to = 0.0;
        }
        for s in [&mut c.press, &mut c.show, &mut c.lift] {
            if s.still() {
                s.arrive();
            } else {
                s.step(dt);
                busy = true;
            }
        }
        if let Some(tap) = &mut c.tap {
            tap[2] += dt;
            busy = true;
            if tap[2] > 1.2 {
                c.tap = None;
            }
        }
        let now = [0, 1].map(|i| c.at[i].v + c.carried[i]);
        let hard = 1.9 / (1.0 + now[0].hypot(now[1]) / 700.0);
        c.oil.jerk((now[1] - before[1]) * hard, aside * 0.5 + (now[0] - before[0]) * hard * 0.16, light);
        c.oil.step(dt);
        if c.oil.still() {
            c.oil = Oil::default();
        } else {
            busy = true;
        }
        if at_once {
            c.at.iter_mut().for_each(Glide::arrive);
            c.show.arrive();
        }
        if !self.moving {
            c.press.arrive();
            c.lift.arrive();
            (c.hue, c.light, c.drift, c.oil, c.tap) = (g.hue, light, light, Oil::default(), None);
        }
        let (place, home) = (c.place(), c.at.iter().all(Glide::still));
        let left = c.on.is_some() && (home || !self.sheets.iter().any(|s| Some(s.list.id) == c.on && meet(place, s.drop.skin().at)));
        if c.on.is_none() || g.on.is_some() || left {
            busy |= c.on != g.on;
            c.on = g.on;
        }
        busy
    }

    fn lamps(&mut self, dt: f32) -> bool {
        let panel = self.units(self.scene.place);
        let aim = self.pointer.map_or(0.0, |(x, _)| (((x - panel[0] + 48.0) / 1060.0 - 0.45) * 0.5).clamp(-0.3, 0.3));
        if (aim - self.lamp[1]).abs() <= 0.0006 || !self.moving {
            return std::mem::replace(&mut self.lamp, [aim; 2]) != [aim; 2];
        }
        let t = 1.0 - (-2.9 * dt).exp();
        self.lamp[0] += (aim - self.lamp[0]) * t;
        self.lamp[1] += (self.lamp[0] - self.lamp[1]) * t;
        // The last trace, which nobody sees, goes at an even pace, or the lamp would still be drawn after 3 s.
        if (aim - self.lamp[1]).abs() < 0.05 {
            self.lamp[1] += (aim - self.lamp[1]).clamp(-0.12 * dt, 0.12 * dt);
        }
        true
    }

    pub fn lamp(&self) -> f32 {
        self.lamp[1]
    }

    /// How far each line of a list has come: opacity, and how far below its place it still is. None: all are there.
    pub fn lines(&self, s: &Sheet) -> Option<Vec<[f32; 2]>> {
        let come = s.drop.lines;
        if come >= 1.0 {
            return None;
        }
        let mids: Vec<_> = s.list.rows.iter().map(|r| self.units(r.place)).map(|[x, y, w, h]| (x + w / 2.0, y + h / 2.0, h.max(1.0))).collect();
        let ends = |f: fn(&(f32, f32, f32)) -> f32| (mids.iter().map(f).fold(f32::MAX, f32::min), mids.iter().map(f).fold(f32::MIN, f32::max));
        let ((x0, x1), (y0, y1)) = (ends(|m| m.0), ends(|m| m.1));
        let near = (s.drop.root.x.min(x1).max(x0), s.drop.root.y.min(y1).max(y0));
        let t = come * 0.5;
        let line = |&(x, y, h): &(f32, f32, f32)| {
            // The nearest to the row comes first.
            let away = ((x - near.0).abs() / (x1 - x0).max(1.0)).max((y - near.1).abs() / (y1 - y0).max(1.0));
            let u = (come * 1.55 - 0.55 * away).clamp(0.0, 1.0);
            [soft(0.0, 1.0, u), if come == 0.0 { 0.0 } else { 7.0 * (-7.0 * t).exp() * (15.0 * t - 0.7 * (y - y0) / h).cos() }]
        };
        Some(mids.iter().map(line).collect())
    }
}
