//! Everything here is drawn on the processor into a picture; no window is seen. What Windows adds below, the live picture, is worked out with
//! the same two steps it is given.

use super::*;
use crate::ui::aqua::motion::{Drop as Water, Root, Side};
use crate::ui::aqua::{AGAIN, Command, Drawn, End, From, Glass, Icon, Kind, Lit, Row, Sign, Words, Zone, fault};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

type Rgb = [f32; 3];

/// xorshift: the same inputs in every run.
struct Dice(u32);

impl Dice {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0 as usize % n
    }
}

/// A place given at 100 %, in whole px of the screen.
fn at(s: f32, x: f32, y: f32, w: f32, h: f32) -> RECT {
    let v = |v: f32| (v * s).round() as i32;
    RECT { left: v(x), top: v(y), right: v(x + w), bottom: v(y + h) }
}

const RED: Rgb = [0.957, 0.439, 0.361];

fn row(place: RECT, s: f32, text: &str) -> Row {
    let sign = Sign::Glyph('\u{E8B7}', [0.937, 0.710, 0.235]);
    let v = |v: f32| (v * s).round() as i32;
    Row { place, kind: Kind::Ready, sign, sign_size: v(20.0), pad: v(9.0), gap: v(12.0), text: text.into(), second: String::new(), note: String::new(), end: End::None, open: false, hue: Some([0.937, 0.710, 0.235]) }
}

const LEFT: [&str; 10] = ["Photos", "Calculator", "Terminal", "Paint", "Media Player", "Microsoft Store", "Quick Assist", "Magnifier", "Resource Monitor", "System Information"];
const RIGHT: [&str; 12] = ["Recent files", "Documents", "Downloads", "Pictures", "Videos", "Music", "File Explorer", "Recycle Bin", "Browser", "Editor", "Settings", "Run…"];

/// The menu of the drawings, 535 x 669 at 12, 12. Rows: 0-9 left, 10-21 right, 22 "All apps", 23 lock, 24 power.
fn menu(s: f32) -> Scene {
    let p = |x: f32, y: f32, w: f32, h: f32| at(s, x + 12.0, y + 12.0, w, h);
    let mut rows: Vec<Row> = LEFT.iter().enumerate().map(|(i, t)| row(p(16.0, if i < 3 { 128.0 } else { 152.0 } + 40.0 * i as f32, 269.0, 40.0), s, t)).collect();
    let mut y = 108.0;
    for (i, t) in RIGHT.iter().enumerate() {
        let two = i == 8 || i == 9;
        y += if i == 8 || i == 10 { 9.0 } else { 0.0 };
        let mut r = row(p(301.0, y, 218.0, if two { 44.0 } else { 32.0 }), s, t);
        r.end = if i < 6 { End::Right } else { End::None };
        r.second = if two { "Microsoft Edge".into() } else { String::new() };
        r.hue = Some([[0.29, 0.64, 0.94], [0.65, 0.41, 0.91], [0.16, 0.72, 0.58]][i % 3]);
        y += if two { 44.0 } else { 32.0 };
        rows.push(r);
    }
    rows.push(Row { end: End::Right, sign: Sign::Drawn(Drawn::All, rgb(0x4cc3ee)), ..row(p(16.0, 569.0, 269.0, 40.0), s, "All apps") });
    rows.push(Row { sign: Sign::Drawn(Drawn::Lock, rgb(0x46b8f0)), ..row(p(301.0, 625.0, 32.0, 32.0), s, "") });
    rows.push(Row { end: End::Up, sign: Sign::Drawn(Drawn::Power, RED), hue: Some(RED), ..row(p(373.0, 625.0, 146.0, 32.0), s, "Power") });
    let plate = |x, y, w, h, corner, field| Plate { place: p(x, y, w, h), corner, field, focus: false };
    let words = |x, y, w, h, text: &str| Words { place: p(x, y, w, h), text: text.into() };
    Scene {
        place: p(0.0, 0.0, 535.0, 669.0),
        scale: s,
        text: s,
        title: words(66.0, 12.0, 300.0, 40.0, "TrueStart"),
        avatar: Some((p(12.0, 12.0, 40.0, 40.0), Arc::new(Icon { size: 8, px: vec![0xFF30_A0D0; 64] }))),
        plates: vec![
            plate(12.0, 60.0, 511.0, 36.0, Plate::SMALL, true),
            plate(297.0, 104.0, 226.0, 509.0, Plate::LARGE, false),
            plate(12.0, 565.0, 277.0, 48.0, Plate::LARGE, false),
            plate(297.0, 621.0, 226.0, 40.0, Plate::LARGE, false),
        ],
        rows,
        captions: vec![words(25.0, 104.0, 200.0, 24.0, "Pinned"), words(25.0, 248.0, 200.0, 24.0, "Recent")],
        rules: vec![p(309.0, 367.0, 202.0, 1.0)],
        search: Some(crate::ui::aqua::Search { place: p(26.0, 60.0, 480.0, 36.0), text: "Search apps and settings".into(), hint: true, caret: false, selected: false }),
        held: false,
        zone: None,
    }
}

/// A list of `n` lines with its top left corner at `x`, `y` (px at 100 %), `columns` side by side.
fn list(s: f32, id: u64, (x, y): (f32, f32), n: usize, columns: usize, from: Option<From>) -> List {
    let (wide, each) = (221.0, 32.0);
    let high = n.div_ceil(columns);
    let rows = (0..n).map(|i| row(at(s, x + 6.0 + (i / high) as f32 * wide, y + 6.0 + (i % high) as f32 * each, wide, each), s, "Golden fish.png")).collect();
    List { id, place: at(s, x, y, 12.0 + wide * columns as f32, 12.0 + each * high as f32), text: s, rows, from }
}

fn from(point: (i32, i32), side: Side, place: RECT, corner: f32) -> Option<From> {
    Some(From { point: POINT { x: point.0, y: point.1 }, side, plate: Plate { place, corner, field: false, focus: false } })
}

/// A folder beside the panel, at the row "Pictures".
fn folder(s: f32, m: &Scene) -> List {
    let r = m.rows[13].place;
    list(s, 7, (556.0, 210.0), 3, 1, from((m.place.right, (r.top + r.bottom) / 2), Side::Right, m.place, Plate::PANEL))
}

fn work(s: f32) -> RECT {
    at(s, 0.0, 0.0, 1200.0, 720.0)
}

/// Without room for a list: the canvas is as small as the panel lets it be.
fn narrow(s: f32) -> RECT {
    at(s, 0.0, 0.0, 580.0, 710.0)
}

fn show(scenery: fn(i32, i32) -> u32, scene: Scene, area: RECT, solid: bool) -> View {
    let mut v = View::new(None, HANDLE::default()).unwrap();
    v.scenery = scenery;
    v.open(scene, area, true, solid).unwrap();
    v
}

/// Until nothing moves.
fn rest(v: &mut View) {
    // Where the words begin and end is known once they are drawn.
    v.pages().unwrap();
    let steps = (0..400).take_while(|_| v.state().unwrap().step(1.0 / 60.0)).count();
    assert!(steps < 180, "still moving after 3 s");
    v.frame(0.001).unwrap();
}

/// The canvas on the screen, and what the window shows: premultiplied BGRA.
struct Shot {
    at: RECT,
    px: Vec<[u8; 4]>,
}

impl Shot {
    fn get(&self, x: i32, y: i32) -> [f32; 4] {
        assert!(x >= self.at.left && x < self.at.right && y >= self.at.top && y < self.at.bottom, "{x} {y} is not in the picture");
        let p = self.px[((y - self.at.top) * (self.at.right - self.at.left) + x - self.at.left) as usize];
        [2, 1, 0, 3].map(|i| p[i] as f32 / 255.0)
    }

    /// The mean colour of `n` x `n` px over `under`: grain is not seen as a colour.
    fn over(&self, x: i32, y: i32, n: i32, under: Rgb) -> Rgb {
        let mut c = [0.0; 3];
        for (x, y) in (x..x + n).flat_map(|x| (y..y + n).map(move |y| (x, y))) {
            let p = self.get(x, y);
            for i in 0..3 {
                c[i] += (p[i] + under[i] * (1.0 - p[3])) / (n * n) as f32;
            }
        }
        c
    }
}

fn read(v: &View, p: &Pic) -> Vec<[u8; 4]> {
    let d = D3D11_TEXTURE2D_DESC {
        Width: p.w,
        Height: p.h,
        MipLevels: 1,
        ArraySize: 1,
        Format: FORMAT,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        Usage: D3D11_USAGE_STAGING,
        CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
        ..Default::default()
    };
    let mut t = None;
    let mut m = D3D11_MAPPED_SUBRESOURCE::default();
    // SAFETY: a copy of the picture, read row by row while it is mapped.
    unsafe {
        v.g.dev.CreateTexture2D(&d, None, Some(&mut t)).unwrap();
        let t = t.unwrap();
        v.g.ctx.CopyResource(&t, &p.tex);
        v.g.ctx.Map(&t, 0, D3D11_MAP_READ, 0, Some(&mut m)).unwrap();
        let line = |y: u32| std::slice::from_raw_parts(m.pData.cast::<u8>().add((y * m.RowPitch) as usize).cast::<[u8; 4]>(), p.w as usize);
        let px = (0..p.h).map(line).collect::<Vec<_>>().concat();
        v.g.ctx.Unmap(&t, 0);
        px
    }
}

fn shot(v: &View) -> Shot {
    let o = v.open.as_ref().unwrap();
    let c = o.corner();
    let (w, h) = size(o.canvas.at);
    Shot { at: RECT { left: c.x, top: c.y, right: c.x + w as i32, bottom: c.y + h as i32 }, px: read(v, o.canvas.shown.as_ref().unwrap()) }
}

/// What Windows makes of the colour behind.
fn live(t: &Tone, c: Rgb) -> Rgb {
    if t.solid {
        return [0.0; 3];
    }
    t.steps().iter().fold(c, |c, (gain, add)| [0, 1, 2].map(|i| (c[i] * gain[i] + add[i]).clamp(0.0, 1.0)))
}

fn contrast(a: Rgb, b: Rgb) -> f32 {
    let (a, b) = (luminance(a) + 0.05, luminance(b) + 0.05);
    a.max(b) / a.min(b)
}

fn rgb(c: u32) -> Rgb {
    [16, 8, 0].map(|s| (c >> s & 0xFF) as f32 / 255.0)
}

fn noise(x: i32, y: i32) -> u32 {
    let mut d = Dice(((x / 60) as u32).wrapping_mul(7919) ^ ((y / 45) as u32).wrapping_mul(104_729) | 1);
    (0..4).for_each(|_| _ = d.below(2));
    d.0 | 0xFF00_0000
}

// Motion.

#[test]
fn rules_hold_after_any_order_of_commands() {
    // Half as large: the rules are the same, and drawing takes long here.
    let (s, mut d) = (0.5, Dice(20261231));
    let m = menu(s);
    let mut v = show(noise, m.clone(), work(s), false);
    let sides = [Side::Right, Side::Left, Side::Up, Side::Down];
    let mut lit = None;
    for step in 0..500 {
        let id = d.below(5) as u64;
        match d.below(12) {
            0 | 1 => {
                lit = Some(Lit::Row(d.below(30)));
                v.state().unwrap().lit(lit);
            }
            2 | 3 => {
                lit = Some(Lit::Line(id, d.below(14)));
                v.state().unwrap().lit(lit);
            }
            4 => {
                lit = None;
                v.state().unwrap().lit(None);
            }
            5 => v.state().unwrap().pointer(Some(POINT { x: d.below(600) as i32, y: d.below(360) as i32 })),
            6 => v.state().unwrap().pointer(None),
            7 => v.state().unwrap().press(d.below(2) == 0),
            8 | 9 => {
                let columns = 1 + d.below(3);
                let place = (d.below(1200 - 12 - 221 * columns) as f32, d.below(300) as f32);
                let root = from((d.below(600) as i32, d.below(360) as i32), sides[d.below(4)], m.place, Plate::PANEL).filter(|_| d.below(4) > 0);
                v.list(list(s, id, place, 1 + d.below(12), columns, root));
            }
            10 => v.state().unwrap().unlist(id),
            _ => v.update(Scene { rows: m.rows[..d.below(m.rows.len())].to_vec(), ..m.clone() }),
        }
        // Drawing takes long here.
        if step % 40 == 0 {
            v.frame(0.016).unwrap();
        }
        for _ in 0..d.below(12) {
            v.state().unwrap().step([0.001, 0.007, 0.034][d.below(3)]);
        }
        let st = v.state().unwrap();
        let skins = st.sheets.iter().map(|q| q.drop.skin()).flat_map(|k| [k.at, k.wave, k.bead, [k.corner, 0.0, 0.0, 0.0]]);
        let caps = st.cap.iter().flat_map(|c| [c.place(), c.oil.line(100.0, 30.0), [c.hue[0], c.light, c.show.x, c.press.x]]);
        assert!(skins.chain(caps).flatten().all(f32::is_finite), "step {step}");
        if step % 25 == 24 {
            rest(&mut v);
            let st = v.state().unwrap();
            // Written out by hand: what Enter would start.
            let rows = |l: Lit| match l {
                Lit::Row(i) => st.scene.rows.get(i),
                Lit::Line(id, i) => st.sheets.iter().find(|q| q.list.id == id).and_then(|q| q.list.rows.get(i)),
            };
            let want = lit.and_then(rows).map(|r| st.units(r.place));
            assert_eq!(st.cap.as_ref().map(|c| c.place()), want, "step {step}: {lit:?}");
            for q in &st.sheets {
                assert_eq!(q.drop.skin().at, st.units(q.list.place), "step {step}: list {}", q.list.id);
            }
        }
    }
}

const FRAME: f32 = 1.0 / 144.0;

/// Seconds until `f`, stepping frame by frame.
fn until(st: &mut State, mut f: impl FnMut(&State) -> bool) -> f32 {
    for n in 0..1000 {
        if f(st) {
            return n as f32 * FRAME;
        }
        st.step(FRAME);
    }
    panic!("never");
}

fn state(moving: bool) -> State {
    State::new(menu(1.0), POINT::default(), moving)
}

#[test]
fn the_capsule_glides_as_planned() {
    // S13: 90 % after 0.34 s to the next row, 0.40 s over eight rows, and never past the goal.
    for (to, want) in [(1, 0.34), (8, 0.40)] {
        let mut st = state(true);
        st.lit(Some(Lit::Row(0)));
        st.step(FRAME);
        st.lit(Some(Lit::Row(to)));
        let (y0, y1) = (st.units(st.scene.rows[0].place)[1], st.units(st.scene.rows[to].place)[1]);
        let mut furthest = 0.0f32;
        let t = until(&mut st, |st| st.cap.as_ref().is_some_and(|c| (c.place()[1] - y0) / (y1 - y0) >= 0.9));
        assert!((t - want).abs() < 0.03, "{t} s to row {to}");
        until(&mut st, |st| {
            furthest = furthest.max(st.cap.as_ref().unwrap().place()[1]);
            st.cap.as_ref().unwrap().at.iter().all(|g| g.still())
        });
        assert!(furthest <= y1 + 0.03, "{furthest} past {y1}");
    }
    // S14: the oil is at rest 1.5 s after the capsule was pulled there; the light needs about 0.9 s.
    let mut st = state(true);
    st.lit(Some(Lit::Row(0)));
    st.pointer(Some(POINT { x: 30, y: 160 }));
    until(&mut st, |st| st.cap.as_ref().is_some_and(|c| c.oil.still() && c.show.still()));
    (0..400).for_each(|_| _ = st.step(FRAME));
    st.lit(Some(Lit::Row(6)));
    let mut waves = false;
    let [from, to] = [0, 6].map(|i| st.units(st.scene.rows[i].place)[1]);
    let pulled = until(&mut st, |st| {
        let c = st.cap.as_ref().unwrap();
        waves |= !c.oil.still();
        (c.place()[1] - from) / (to - from) >= 0.9
    });
    let t = until(&mut st, |st| {
        let c = st.cap.as_ref().unwrap();
        waves |= !c.oil.still();
        waves && c.oil.still() && c.at.iter().all(|g| g.still())
    });
    println!("pulled in {pulled:.3} s, the oil rests {t:.3} s later");
    assert!(waves && t <= 1.5, "the oil rests after {t} s");
    st.pointer(Some(POINT { x: 290, y: 440 }));
    let (a, b) = (st.cap.as_ref().unwrap().light, (290.0 - 28.0) / 269.0);
    let t = until(&mut st, |st| (st.cap.as_ref().unwrap().light - a) / (b - a) >= 0.9);
    assert!((0.7..1.1).contains(&t), "the light needs {t} s");
    // S54: nothing is lit, the capsule fades within 0.15 s.
    st.lit(None);
    let t = until(&mut st, |st| st.cap.is_none());
    assert!(t <= 0.15, "gone after {t} s");
}

/// S41: screen readers pass over the big window and read the windows under it.
#[test]
fn the_big_window_is_nothing_to_read() {
    use windows::Win32::UI::Accessibility::*;
    let it = IRawElementProviderSimple::from(super::super::Unread(0));
    for id in [UIA_IsControlElementPropertyId, UIA_IsContentElementPropertyId] {
        // SAFETY: a call on an object of ours.
        let v = unsafe { it.GetPropertyValue(id) }.unwrap();
        assert!(!v.is_empty() && !bool::try_from(&v).unwrap());
    }
}

/// S7: 2 s after the last movement nothing is drawn any more, however far the pointer went.
#[test]
fn all_is_at_rest_two_seconds_after_the_last_movement() {
    for (from, to) in [((30, 160), (2400, 160)), ((2400, 440), (30, 440)), ((30, 160), (560, 440)), ((290, 160), (300, 160))] {
        let mut st = state(true);
        st.lit(Some(Lit::Row(0)));
        st.pointer(Some(POINT { x: from.0, y: from.1 }));
        (0..600).for_each(|_| _ = st.step(FRAME));
        st.lit(Some(Lit::Row(6)));
        st.pointer(Some(POINT { x: to.0, y: to.1 }));
        let mut n = 1;
        while st.step(FRAME) {
            n += 1;
        }
        let t = n as f32 * FRAME;
        println!("{from:?} to {to:?}: at rest after {t:.2} s");
        assert!(t <= 2.0, "{from:?} to {to:?}: still drawn after {t} s");
    }
}

#[test]
fn a_dragged_row_is_where_the_hand_is_and_glides_home() {
    let mut st = state(true);
    st.lit(Some(Lit::Row(1)));
    until(&mut st, |st| st.cap.as_ref().is_some_and(|c| c.show.still() && c.at.iter().all(|g| g.still())));
    let home = st.scene.rows[1].place;
    st.scene.held = true;
    for y in [3, 40, 41, 160, 90] {
        st.scene.rows[1].place = RECT { top: home.top + y, bottom: home.bottom + y, ..home };
        st.step(FRAME);
        assert_eq!(st.cap.as_ref().unwrap().place(), st.units(st.scene.rows[1].place), "{y} px");
    }
    until(&mut st, |st| st.cap.as_ref().unwrap().lift.x > 0.99);
    (st.scene.held, st.scene.rows[1].place) = (false, home);
    st.step(FRAME);
    let (y, goal) = (st.cap.as_ref().unwrap().place()[1], st.units(home)[1]);
    assert!(y > goal + 50.0, "it jumps home: {y} {goal}");
    // S13: 90 % of the way in 0.4 s at most, and not past the row.
    let t = until(&mut st, |st| (y - st.cap.as_ref().unwrap().place()[1]) / (y - goal) >= 0.9);
    assert!(t <= 0.43, "{t} s home");
    until(&mut st, |st| {
        let c = st.cap.as_ref().unwrap();
        assert!(c.place()[1] >= goal - 0.03);
        c.at.iter().all(|g| g.still()) && c.lift.still()
    });
}

#[test]
fn lists_come_as_planned() {
    let m = menu(1.0);
    // S16: the first line after 0.29 s, all after 0.38 s, at rest after 0.95 s; the worst 0.05 s later. Also where the row lies far below
    // the end of the list.
    for (n, columns, row) in [(3, 1, 40), (12, 1, 250), (30, 2, 250), (97, 5, 250), (3, 1, 250)] {
        let mut st = state(true);
        st.step(FRAME);
        st.list(list(1.0, 1, (556.0, 20.0), n, columns, from((547, row), Side::Right, m.place, Plate::PANEL)));
        let seen = |st: &State, all: bool| {
            let Some(lines) = st.lines(&st.sheets[0]) else { return true };
            let mut l = lines.iter().map(|l| l[0] >= 0.9);
            if all { l.all(|x| x) } else { l.any(|x| x) }
        };
        let first = until(&mut st, |st| seen(st, false));
        let all = first + until(&mut st, |st| seen(st, true));
        let rest = all + until(&mut st, |st| st.sheets[0].drop.still);
        println!("{n} lines: first {first:.3} s, all {all:.3} s, at rest {rest:.3} s");
        assert!(first <= 0.29 + 0.05 && first > 0.15 && all <= 0.38 + 0.05 && rest <= 0.95 + 0.05, "{n} lines: {first} {all} {rest}");
        // S19: left, it runs back within 0.25 s.
        st.unlist(1);
        let gone = until(&mut st, |st| st.sheets.is_empty());
        assert!(gone <= 0.25 + 0.01, "{n} lines run back in {gone} s");
    }
}

#[test]
fn water_turns_round_and_flows_over_without_a_jump() {
    let m = menu(1.0);
    let open = |id, y: f32| list(1.0, id, (556.0, y), 5, 1, from((547, y as i32 + 20), Side::Right, m.place, Plate::PANEL));
    let mut st = state(true);
    st.list(open(1, 100.0));
    (0..40).for_each(|_| _ = st.step(FRAME));
    let mut last = st.sheets[0].drop.skin().at;
    for n in 0..120 {
        match n {
            0 => st.unlist(1),
            10 => st.list(open(1, 100.0)),
            40 => {
                st.unlist(1);
                st.list(open(2, 300.0));
            }
            _ => {}
        }
        st.step(FRAME);
        assert_eq!(st.sheets.len(), 1, "frame {n}: the same water");
        let now = st.sheets[0].drop.skin().at;
        // The list moves by 200 px in about 0.2 s: no more than 20 px in one frame.
        assert!((0..4).all(|i| (now[i] - last[i]).abs() < 20.0), "frame {n}: {last:?} {now:?}");
        last = now;
    }
    assert_eq!(st.sheets[0].list.id, 2);
}

#[test]
fn without_motion_everything_is_there_at_once() {
    let m = menu(1.0);
    let mut st = state(false);
    st.lit(Some(Lit::Row(13)));
    st.list(folder(1.0, &m));
    st.step(FRAME);
    assert!(st.lines(&st.sheets[0]).is_none() && st.sheets[0].drop.still);
    assert_eq!(st.cap.as_ref().unwrap().place(), st.units(m.rows[13].place));
    st.lit(Some(Lit::Line(7, 2)));
    st.pointer(Some(POINT { x: 700, y: 300 }));
    st.press(true);
    st.step(FRAME);
    let want = st.units(st.sheets[0].list.rows[2].place);
    assert_eq!(st.cap.as_ref().unwrap().place(), want);
    st.unlist(7);
    st.lit(None);
    st.step(FRAME);
    assert!(st.sheets.is_empty() && st.cap.is_none());
}

#[test]
fn three_slow_frames_in_a_row_end_the_motion() {
    let mut v = show(|_, _| 0xFF20_3040, menu(1.0), work(1.0), false);
    for (ms, moves) in [(40.0, true), (40.0, true), (10.0, true), (40.0, true), (40.0, true), (33.0, true), (34.0, true), (34.0, true), (34.0, false), (1.0, false)] {
        v.pace(ms);
        assert_eq!(v.state().unwrap().moving, moves);
    }
}

#[test]
fn a_list_grows_from_any_side_and_ends_in_its_place() {
    let goal = [400.0, 300.0, 250.0, 120.0];
    let plate = [500.0, 340.0, 10.0, 10.0];
    for (side, x, y) in [(Side::Right, 390.0, 350.0), (Side::Left, 660.0, 350.0), (Side::Up, 500.0, 430.0), (Side::Down, 500.0, 290.0)] {
        let mut d = Water::new(goal, Root { x, y, side, plate, corner: 10.0 });
        d.step(0.02);
        let [l, t, w, h] = d.skin().at;
        // It begins at its root, on the right side of it.
        let (dx, dy) = (l + w / 2.0 - x, t + h / 2.0 - y);
        let ahead = match side {
            Side::Right => dx,
            Side::Left => -dx,
            Side::Up => -dy,
            Side::Down => dy,
        };
        assert!(ahead > 0.0 && ahead < 80.0, "{side:?}: {dx} {dy}");
        (0..600).for_each(|_| d.step(0.01));
        assert!(d.still && d.skin().at == goal, "{side:?}");
    }
}

// Places.

#[test]
fn the_canvas_holds_every_list_and_stays_in_the_work_area() {
    let mut d = Dice(7);
    let within = |a: RECT, b: RECT| a.left >= b.left && a.top >= b.top && a.right <= b.right && a.bottom <= b.bottom;
    for _ in 0..2000 {
        let s = [1.0, 1.25, 1.5, 1.75, 2.0, 3.0][d.below(6)];
        let (x, y) = (d.below(4000) as i32 - 2000, d.below(2000) as i32 - 1000);
        let area = RECT { left: x, top: y, right: x + (900.0 * s) as i32 + d.below(2000) as i32, bottom: y + (700.0 * s) as i32 + d.below(900) as i32 };
        let (w, h) = ((535.0 * s) as i32, (669.0 * s) as i32);
        let (l, t) = (x + d.below((area.right - x - w) as usize) as i32, y + d.below((area.bottom - y - h) as usize) as i32);
        let panel = RECT { left: l, top: t, right: l + w, bottom: t + h };
        let r = home(panel, area, s);
        assert!(within(r, area) && within(panel, r), "{panel:?} {area:?} {r:?}");
        // A canvas that is there is taken if it is large enough, and lies then inside too.
        let there = (d.below(2600) as u32, d.below(2300) as u32);
        let fits = there.0 >= size(r).0 && there.1 >= size(r).1 && there.0 <= size(area).0 && there.1 <= size(area).1;
        let taken = stretched(r, there, area);
        assert_eq!(taken.is_some(), fits);
        assert!(taken.is_none_or(|t| within(t, area) && within(r, t) && size(t) == there), "{r:?} {there:?} {taken:?}");
        // Lists anywhere in it, up to all of it.
        let lists: Vec<_> = (0..1 + d.below(4))
            .map(|_| {
                let (w, h) = (1 + d.below((area.right - x) as usize) as i32, 1 + d.below((area.bottom - y) as usize) as i32);
                let (l, t) = (x + d.below((area.right - x - w + 1) as usize) as i32, y + d.below((area.bottom - y - h + 1) as usize) as i32);
                RECT { left: l, top: t, right: l + w, bottom: t + h }
            })
            .collect();
        let all = room(r, lists.iter().copied(), area, s);
        assert!(within(all, area) && within(r, all) && lists.iter().all(|l| within(*l, all)), "{lists:?} {area:?} {all:?}");
    }
}

#[test]
fn a_wide_list_makes_the_canvas_grow_and_nothing_moves() {
    let (s, m) = (1.0, menu(1.0));
    let mut v = show(noise, m.clone(), work(s), false);
    v.state().unwrap().lit(Some(Lit::Row(2)));
    rest(&mut v);
    let before = shot(&v);
    let first = v.open.as_ref().unwrap().canvas.at;
    let l = list(s, 1, (300.0, 100.0), 34, 4, from((547, 250), Side::Right, m.place, Plate::PANEL));
    assert_eq!(l.place, RECT { left: 300, top: 100, right: 1196, bottom: 400 });
    v.list(l.clone());
    v.frame(0.001).unwrap();
    let after = shot(&v);
    // What lies behind is whole: the part from before, and the new strips.
    let back = Shot { at: after.at, px: read(&v, &v.open.as_ref().unwrap().canvas.back) };
    for (x, y) in (after.at.left..after.at.right).step_by(3).flat_map(|x| (after.at.top..after.at.bottom).step_by(3).map(move |y| (x, y))) {
        assert_eq!(back.get(x, y)[..3], rgb(noise(x, y)), "behind {x} {y}");
    }
    assert!(after.at.right == 1200 && after.at.left == first.left && after.at.bottom <= 720);
    for (x, y) in (12..280).flat_map(|x| (300..680).map(move |y| (x, y))) {
        let (a, b) = (before.get(x, y), after.get(x, y));
        assert!((0..4).all(|i| (a[i] - b[i]).abs() < 0.02), "{x} {y}: {a:?} {b:?}");
    }
    rest(&mut v);
    let st = v.state().unwrap();
    assert_eq!(st.sheets[0].drop.skin().at, st.units(l.place));
    v.close().unwrap();
    // Hidden, it is as small as before, and the copy of the screen is gone.
    let (spare, _) = v.spare.as_ref().unwrap();
    assert_eq!(spare.at, first);
    v.open(m, work(s), true, false).unwrap();
    v.close().unwrap();
    let (spare, _) = v.spare.as_ref().unwrap();
    assert!([&spare.back, &spare.kept, &spare.top, &spare.ink].iter().all(|p| read(&v, p).iter().flatten().all(|c| *c == 0)));
}

/// The first frame does without what is behind the room for lists. It is there before a list is drawn.
#[test]
fn the_screen_behind_a_list_is_copied_late_and_whole() {
    let m = menu(1.0);
    let mut v = show(noise, m.clone(), work(1.0), false);
    let first = shot(&v);
    let back = |v: &View| Shot { at: first.at, px: read(v, &v.open.as_ref().unwrap().canvas.back) };
    let early = back(&v);
    // The panel ends at 547, its shadow and what the glass needs 36 px later.
    assert!(early.get(582, 300)[..3] == rgb(noise(582, 300)) && early.get(583, 300)[..3] == [0.0; 3], "copied too early or too little");
    // Until then nothing of ours is seen there: at the first opening it was black.
    assert_eq!([first.get(583, 300), first.get(first.at.right - 1, first.at.top)], [[0.0; 4]; 2]);
    v.list(List { from: None, ..folder(1.0, &m) });
    rest(&mut v);
    let (late, after) = (back(&v), shot(&v));
    // The same as if the whole copy had been there from the start.
    let mut whole = show(noise, m.clone(), work(1.0), false);
    whole.complete().unwrap();
    whole.open.as_mut().unwrap().forget();
    whole.list(List { from: None, ..folder(1.0, &m) });
    rest(&mut whole);
    assert!(shot(&whole).px == after.px, "the list looks different");
    for (x, y) in (first.at.left..first.at.right).flat_map(|x| (first.at.top..first.at.bottom).map(move |y| (x, y))) {
        assert_eq!(late.get(x, y)[..3], rgb(noise(x, y)), "behind {x} {y}");
        // Nothing of the panel changes by it.
        let (a, b) = (first.get(x, y), after.get(x, y));
        assert!(x >= 540 || (0..4).all(|i| (a[i] - b[i]).abs() < 0.01), "{x} {y}: {a:?} {b:?}");
    }
}

/// S23: a frame handed over without waiting leaves a signal behind, and each one makes the queue longer.
#[test]
fn left_over_signals_do_not_lengthen_the_queue() {
    use windows::Win32::System::Threading::{CreateSemaphoreW, ReleaseSemaphore};
    // SAFETY: a semaphore of ours, as the one of a swap chain is.
    unsafe {
        let wait = CreateSemaphoreW(None, 5, 9, None).unwrap();
        next_refresh(wait);
        assert_eq!(WaitForSingleObject(wait, 0), WAIT_TIMEOUT);
        // One frame shown: the next one goes through, without the 100 ms.
        ReleaseSemaphore(wait, 1, None).unwrap();
        let began = Instant::now();
        next_refresh(wait);
        assert!(began.elapsed() < Duration::from_millis(90));
        let _ = CloseHandle(wait);
    }
}

#[test]
fn an_ordinary_menu_takes_about_100_mb_of_the_card() {
    let panel = at(2.0, 30.0, 30.0, 535.0, 669.0);
    let (w, h) = size(home(panel, at(2.0, 0.0, 0.0, 1920.0, 1032.0), 2.0));
    let (canvas, z) = ((w * h * 4) as f32, ink::fine(2.0));
    // Five pictures, their small ones, two of the swap chain, all words, the words of the panel.
    let all = canvas * (5.0 + 0.34 + 2.0 + z * z) + 1070.0 * 1338.0 * 4.0 * z * z;
    println!("{w} x {h}: {:.0} MB", all / 1e6);
    assert!(all < 110e6);
}

/// Edges on the pixel: without shadow and glow, a shape changes its own px and no other.
#[test]
fn glass_and_capsule_end_on_the_pixel() {
    // The row "Paint" at 16, 272 and the plate at 12, 565 in the panel at 12, 12, worked out by hand.
    let places = [
        (1.0, [28, 284, 297, 324], [24, 577, 301, 625]),
        (1.25, [35, 355, 371, 405], [30, 721, 376, 781]),
        (1.5, [42, 426, 446, 486], [36, 866, 452, 938]),
        (1.75, [49, 497, 520, 567], [42, 1010, 527, 1094]),
        (2.0, [56, 568, 594, 648], [48, 1154, 602, 1250]),
    ];
    for (s, row, plate) in places {
        let mut v = show(|x, y| if (x / 9 + y / 9) % 2 == 0 { 0xFF60_7080 } else { 0xFF20_3040 }, menu(s), narrow(s), false);
        v.state().unwrap().lit(Some(Lit::Row(3)));
        rest(&mut v);
        let o = v.open.as_ref().unwrap();
        let bare = |q: Shape| Shape { cast: [0.0; 4], glow: [0.0; 4], ..q };
        let cap = bare(v.capsule(o.state.cap.as_ref().unwrap()));
        let sheet = bare(v.plate(&o.state, &o.state.scene.plates[2]));
        for (what, pass, shape, want) in [("capsule", Pass::Aqua, cap, row), ("plate", Pass::Glass, sheet, plate)] {
            let c = &o.canvas;
            let (w, h) = size(c.at);
            let mut f = Frame { size: [w as f32, h as f32], px: o.state.px, origin: [c.at.left as f32, c.at.top as f32], ..Frame::default() };
            v.g.clear(&c.kept, [0.5, 0.5, 0.5, 1.0]);
            v.layer(&mut f, c, pass, &[shape], None, &c.kept).unwrap();
            let px = read(&v, &c.kept);
            let changed = |x: i32, y: i32| px[(y * w as i32 + x) as usize][..3].iter().any(|c| c.abs_diff(128) > 3);
            let all: Vec<_> = (0..h as i32).flat_map(|y| (0..w as i32).map(move |x| (x, y))).filter(|&(x, y)| changed(x, y)).collect();
            let ends = |f: fn(&(i32, i32)) -> i32| (all.iter().map(f).min().unwrap(), all.iter().map(f).max().unwrap() + 1);
            let ((l, r), (t, b)) = (ends(|p| p.0), ends(|p| p.1));
            assert_eq!([l + c.at.left, t + c.at.top, r + c.at.left, b + c.at.top], want, "{what} at {s}");
        }
    }
}

// Colours.

/// A filled square of the icon font.
const SQUARE: char = '\u{E73B}';

/// Every word and sign as a solid block, so that its colour can be measured.
fn blocks(mut m: Scene, solid: bool) -> Scene {
    let t = |t: &mut String| {
        if !t.is_empty() {
            *t = if solid { "█".repeat(12) } else { " ".into() }
        }
    };
    for r in &mut m.rows {
        t(&mut r.text);
        if !r.second.is_empty() {
            t(&mut r.second);
        }
        r.end = End::None;
        if !solid {
            r.sign = Sign::None;
        } else if let Sign::Glyph(c, _) = &mut r.sign {
            *c = SQUARE;
        }
    }
    m.captions.iter_mut().chain([&mut m.title]).for_each(|w| t(&mut w.text));
    // The band behind selected text is part of its ground, and as wide as the text: here only its middle is empty.
    m.search.iter_mut().for_each(|q| q.text = if solid { "█".repeat(12) } else { format!("█{}█", " ".repeat(10)) });
    m.zone.iter_mut().for_each(|z| t(&mut z.text));
    m
}

/// The lowest contrast of letters and of signs with the ground right behind them, over each of these colours behind the menu.
fn lowest(v: &mut View, m: &Scene, lit: Option<usize>, behind: &[Rgb]) -> (f32, f32, String) {
    let mut both = vec![];
    for solid in [true, false] {
        v.update(blocks(m.clone(), solid));
        v.state().unwrap().lit(lit.map(Lit::Row));
        rest(v);
        both.push(shot(v));
    }
    let (s, tone) = (m.scale, v.tone);
    let unit = |v: f32| (v * s).round() as i32;
    let mut worst = (99.0f32, 99.0f32, String::new());
    // `x`, `y`: the middle of a line of letters or of a sign.
    let mut look = |x: i32, y: i32, sign: bool, name: &str| {
        for under in behind {
            let (a, b) = (both[0].over(x - 1, y - 1, 3, live(&tone, *under)), both[1].over(x - 1, y - 1, 3, live(&tone, *under)));
            let k = contrast(a, b);
            if k < if sign { worst.1 } else { worst.0 } {
                worst.2 += &format!("{name} {k:.2}; ");
                if sign { worst.1 = k } else { worst.0 = k }
            }
        }
    };
    let mid = |r: RECT| (r.top + r.bottom) / 2;
    for (i, r) in m.rows.iter().enumerate().filter(|(i, _)| lit.is_none_or(|l| l == *i)) {
        let words = r.place.left + r.pad + r.sign_size + r.gap;
        if r.text.is_empty() {
            look((r.place.left + r.place.right) / 2, mid(r.place), true, &format!("sign {i}"));
            continue;
        }
        look(r.place.left + r.pad + r.sign_size / 2, mid(r.place), true, &format!("sign {i}"));
        for x in [14, 30, 44] {
            let lines = if r.second.is_empty() { vec![-3.0, 0.0, 3.0] } else { vec![-9.0, 9.0] };
            for y in lines {
                look(words + unit(x as f32), mid(r.place) + unit(y), false, &format!("row {i} at {x} {y}"));
            }
        }
    }
    if lit.is_none() {
        for w in m.captions.iter().chain([&m.title, &Words { place: m.search.as_ref().unwrap().place, text: String::new() }, &Words { place: m.zone.as_ref().unwrap().place, text: String::new() }]) {
            look(w.place.left + unit(20.0), mid(w.place), false, "words");
        }
    }
    worst
}

/// The arrow of an open row is thin, so it is its strongest pixel that counts.
#[test]
fn the_arrow_of_an_open_row_can_be_seen() {
    for (back, bright) in [(0xFF00_0000, false), (0xFFFF_FFFF, true)] {
        for (i, hue) in [0x4cc3ee, 0xa596f2, 0xf4705c, 0x3fbf78, 0xeba63c].map(rgb).into_iter().enumerate() {
            let mut m = menu(1.0);
            (m.rows[13].open, m.rows[13].hue, m.rows[13].end) = (true, Some(hue), End::Right);
            let r = m.rows[13].place;
            let mut v = show(if bright { |_, _| 0xFFFF_FFFF } else { |_, _| 0xFF00_0000 }, m.clone(), narrow(1.0), false);
            rest(&mut v);
            let with = shot(&v);
            m.rows[13].end = End::None;
            v.update(m);
            rest(&mut v);
            let (without, under) = (shot(&v), live(&v.tone, rgb(back)));
            let best = (r.right - 30..r.right).flat_map(|x| (r.top..r.bottom).map(move |y| (x, y))).map(|(x, y)| contrast(with.over(x, y, 1, under), without.over(x, y, 1, under))).fold(0.0, f32::max);
            println!("bright {bright}, colour {i}: {best:.2}");
            assert!(best >= 3.0, "bright {bright}, colour {i}: {best}");
        }
    }
}

/// S12: the capsule enlarges its words, but never into its own wall.
#[test]
fn long_words_stay_inside_the_capsule() {
    for (text, ends) in [("Golden fish swims through the very blue water of the aquarium.docx", true), ("Fish", false)] {
        let mut m = menu(1.0);
        for i in [3, 13] {
            (m.rows[i].text, m.rows[i].end) = (text.into(), End::None);
        }
        let mut v = show(|_, _| 0xFF00_0000, m, narrow(1.0), false);
        for i in [3, 13] {
            v.state().unwrap().lit(Some(Lit::Row(i)));
            rest(&mut v);
            let o = v.open.as_ref().unwrap();
            let (cap, span) = (v.capsule(o.state.cap.as_ref().unwrap()), o.state.spans[i]);
            let [from, _, _, zoom] = cap.lens;
            let (right, wall) = (from + (span.stop - span.from) * zoom, cap.at[0] + cap.at[2]);
            assert!(right <= wall - 8.0 && zoom >= 1.0, "row {i}: words to {right}, the wall at {wall}, enlarged {zoom}");
            assert!(ends || zoom > 1.1, "a short word is no longer enlarged");
        }
    }
}

/// A list looks the same before and after the live picture takes the place of the still one.
#[test]
fn a_list_keeps_its_colour_when_its_glass_comes_alive() {
    let backs: [fn(i32, i32) -> u32; 4] = [|_, _| 0xFF00_0000, |_, _| 0xFF80_8080, |_, _| 0xFF90_9090, |_, _| 0xFFFF_FFFF];
    for back in backs {
        let m = menu(1.0);
        let mut v = show(back, m.clone(), work(1.0), false);
        let l = folder(1.0, &m);
        let (x, y) = ((l.place.left + l.place.right) / 2 + 40, (l.place.top + l.place.bottom) / 2);
        v.list(l);
        v.pages().unwrap();
        until(v.state().unwrap(), |s| s.sheets[0].drop.still);
        v.frame(0.001).unwrap();
        assert!(v.state().unwrap().sheets[0].clear == 0.0);
        let still = shot(&v).over(x, y, 9, rgb(back(0, 0)));
        rest(&mut v);
        let alive = shot(&v).over(x, y, 9, live(&v.tone, rgb(back(0, 0))));
        println!("{:?}: {still:?} {alive:?}", rgb(back(0, 0)));
        assert!((0..3).all(|i| (still[i] - alive[i]).abs() < 0.02), "{still:?} becomes {alive:?}");
    }
}

/// From the moment every line can be read until it rests, wherever it lies: the same colours, nothing of ours under it, and its words can be
/// read, also after the window behind the menu has gone.
#[test]
fn a_list_is_as_clear_from_the_first_readable_frame_as_at_rest() {
    type Back = fn(i32, i32) -> u32;
    fn stripes<const WIDE: i32>(x: i32, _: i32) -> u32 {
        if x.div_euclid(WIDE) % 2 == 0 { 0xFF20_2020 } else { 0xFFB0_B0B0 }
    }
    // Behind the list, as Windows blurs it.
    let soft = |v: &View, back: Back, s: f32, x: i32, y: i32| {
        let r = (28.0 * s) as i32;
        let sum = (-r..=r).map(|i| rgb(back(x + i, y))).fold([0.0; 3], |a, p| [0, 1, 2].map(|k| a[k] + p[k]));
        live(&v.tone, sum.map(|c| c / (2 * r + 1) as f32))
    };
    let places = ["beside", "over the panel", "over its edge", "over a list", "over both"];
    let ways = ["moving", "still", "three slow frames", "solid", "solid meanwhile"];
    // Each pair of place, background and size once; the other ways over stripes.
    let runs = (0..15).map(|n| (n / 3, n % 3, (n / 3 + n % 3) % 3, 0)).chain([1, 4].into_iter().flat_map(|p| (1..5).map(move |w| (p, 0, 0, w))));
    let run = |(place, back, size, way): (usize, usize, usize, usize)| {
        let mut fails = vec![];
        let (s, back) = [
            (1.0, [stripes::<60>, |_, _| 0xFFFF_FFFF, |_, _| 0xFF00_0000]),
            (1.5, [stripes::<90>, |_, _| 0xFFFF_FFFF, |_, _| 0xFF00_0000]),
            (2.0, [stripes::<120>, |_, _| 0xFFFF_FFFF, |_, _| 0xFF00_0000] as [Back; 3]),
        ].map(|(s, b)| (s, b[back]))[size];
        // A small panel: drawing takes long here.
        let m = Scene {
            place: at(s, 12.0, 12.0, 260.0, 270.0),
            scale: s,
            text: s,
            plates: vec![Plate { place: at(s, 24.0, 60.0, 236.0, 180.0), corner: Plate::LARGE, field: false, focus: false }],
            rows: (0..5).map(|i| row(at(s, 28.0, 66.0 + 34.0 * i as f32, 228.0, 34.0), s, "Golden fish.png")).collect(),
            ..alone(1.0)
        };
        let bare = Scene { plates: vec![], rows: vec![], ..m.clone() };
        let root = |x: f32, y: f32, r: RECT, corner| from(((x * s) as i32, (y * s) as i32), Side::Right, r, corner);
        let below = [281.0, 150.0].get(place.wrapping_sub(3)).map(|&x| list(s, 7, (x, 20.0), 7, 1, root(x - 9.0, 100.0, m.place, Plate::PANEL)));
        let x = [281.0, 30.0, 150.0, 330.0, 100.0][place];
        let hangs = root(x - 9.0, 120.0, below.as_ref().map_or(m.place, |b| b.place), if below.is_some() { Plate::LIST } else { Plate::PANEL });
        let lit = if below.is_some() { Lit::Line(7, 3) } else { Lit::Row(2) };
        let words = |l: List, solid| List { rows: blocks(Scene { rows: l.rows.clone(), ..bare.clone() }, solid).rows, ..l };
        // With its words, without, and with nothing of ours beneath.
        let mut views = [(true, false), (false, false), (false, true)].map(|(solid, alone)| {
            let mut v = show(back, if alone { bare.clone() } else { m.clone() }, at(s, 0.0, 0.0, 640.0, 300.0), way == 3);
            v.state().unwrap().moving = way != 1;
            if let Some(b) = &below {
                v.list(if alone { words(b.clone(), false) } else { b.clone() });
            }
            if !alone {
                v.state().unwrap().lit(Some(lit));
            }
            rest(&mut v);
            (v, solid)
        });
        // Then on to another folder.
        for (turn, y) in [30.0, 60.0].into_iter().enumerate() {
            let l = list(s, 8 + turn as u64, (x, y), 6, 1, hangs.clone());
            for (v, solid) in &mut views {
                v.state().unwrap().unlist(7 + turn as u64 + u64::from(turn == 0) * 100);
                v.list(words(l.clone(), *solid));
                v.pages().unwrap();
            }
            let mut seen = vec![];
            for t in 0..80 {
                let still = |v: &View| v.open.as_ref().unwrap().state.sheets.last().map(|q| (q.drop.still, q.clear)).unwrap();
                let was = still(&views[0].0);
                let whole = way == 1 || t >= 22 || way == 2 && (t >= 12 || turn == 1);
                for (v, _) in &mut views {
                    if t == 12 && way == 2 {
                        (0..3).for_each(|_| v.pace(40.0));
                    }
                    if t == 26 && way == 4 {
                        v.harden().unwrap();
                    }
                    v.state().unwrap().step(1.0 / 60.0);
                }
                let now = still(&views[0].0);
                // Drawing takes long here.
                if !([0, 22, 26].contains(&t) && whole || t == 17 && !whole || now.0 != was.0 || now.1 >= 1.0) {
                    continue;
                }
                views.iter_mut().for_each(|(v, _)| _ = v.frame(0.001).unwrap());
                let shots = views.each_ref().map(|(v, _)| shot(v));
                let tone = views[1].0.tone;
                let px = |v: f32| (v * s) as i32;
                let ys = [l.place.top + px(70.0), l.place.bottom - px(40.0)];
                let at: Vec<_> = ys.into_iter().flat_map(|y| (l.place.left + px(24.0)..l.place.right - px(24.0)).step_by(px(6.0) as usize).map(move |x| (x, y))).collect();
                let grey = |p: &Shot| at.iter().map(|&(x, y)| p.over(x, y, 5, soft(&views[1].0, back, s, x, y)).iter().sum::<f32>() / 3.0).collect::<Vec<_>>();
                let (ours, none) = (grey(&shots[1]), grey(&shots[2]));
                let stain = ours.iter().zip(&none).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max);
                // Along a line: the water itself is darker below.
                let ends = |l: &[f32], f: fn(f32, f32) -> f32| l.iter().copied().reduce(f).unwrap();
                let (spread, mean) = (ours.chunks(at.len() / 2).map(|l| ends(l, f32::max) - ends(l, f32::min)).fold(0.0, f32::max), ours.iter().sum::<f32>() / ours.len() as f32);
                let mut read = 99.0f32;
                let st = &views[0].0.open.as_ref().unwrap().state;
                let lines = st.lines(st.sheets.last().unwrap()).unwrap_or_else(|| vec![[1.0, 0.0]; 6]);
                for (r, _) in l.rows.iter().zip(&lines).filter(|(_, line)| line[0] >= 0.9) {
                    let y = (r.place.top + r.place.bottom) / 2;
                    for x in [60.0, 100.0].map(px) {
                        for under in [back(r.place.left + x, y), 0xFFFF_FFFF, 0xFF00_0000].map(rgb) {
                            let [a, b] = [0, 1].map(|i| shots[i].over(r.place.left + x, y - 1, 3, live(&tone, under)));
                            read = read.min(contrast(a, b));
                        }
                    }
                }
                seen.push((t, spread, mean, stain, read, tone.solid, whole));
                if now.1 >= 1.0 {
                    break;
                }
            }
            let what = format!("{} x{s} background {:X} {} list {turn}", places[place], back(0, 0), ways[way]);
            let last = *seen.last().unwrap();
            assert!(seen.len() >= 2, "{what}: {} moments", seen.len());
            // Turned off meanwhile, it is another picture from then on.
            for &(t, spread, mean, stain, read, solid, whole) in seen.iter().filter(|q| q.5 == last.5) {
                let same = (spread - last.1).abs() <= 0.02 && (mean - last.2).abs() <= 0.02 && stain <= 0.02 && (!solid || spread <= 0.02);
                let ok = read >= 4.5 && (same || !whole);
                let line = format!("{what}, {:.2} s: spread {spread:.3} of {:.3}, mean {mean:.3} of {:.3}, ours seen {stain:.3}, words {read:.2}", (t + 1) as f32 / 60.0, last.1, last.2);
                println!("{line}");
                if !ok {
                    fails.push(line);
                }
            }
        }
        fails
    };
    let runs: Vec<_> = runs.collect();
    let next = std::sync::atomic::AtomicUsize::new(0);
    let some = || std::iter::from_fn(|| runs.get(next.fetch_add(1, Ordering::SeqCst))).flat_map(|r| run(*r)).collect::<Vec<_>>();
    let fails = std::thread::scope(|s| (0..6).map(|_| s.spawn(some)).collect::<Vec<_>>().into_iter().flat_map(|t| t.join().unwrap()).collect::<Vec<_>>());
    assert!(fails.is_empty(), "{fails:#?}");
}

#[test]
fn everything_can_be_read_over_any_background() {
    // The lighter grey has the bright water, which may still become much brighter.
    let backs: [fn(i32, i32) -> u32; 5] = [|_, _| 0xFF00_0000, |_, _| 0xFFFF_FFFF, |_, _| 0xFF80_8080, |_, _| 0xFF90_9090, noise];
    let mut m = menu(1.0);
    m.plates[0].focus = true;
    // On the empty end of the right plate.
    m.zone = Some(Zone { place: at(1.0, 313.0, 555.0, 218.0, 38.0), text: "Drag here to pin".into(), bright: false });
    // All the colours signs have, one after the other.
    let signs = [0x4cc3ee, 0x46b8f0, 0xa596f2, 0xf4705c, 0x3fbf78, 0xeba63c, 0x8fc4ee].map(rgb);
    for (r, c) in m.rows.iter_mut().zip(signs.iter().cycle()) {
        (r.sign, r.hue) = (Sign::Glyph(SQUARE, *c), Some(*c));
    }
    let mut fails = vec![];
    for (n, back) in backs.into_iter().enumerate() {
        // The water of its own is the same over each of them.
        for solid in if n == 1 { vec![false, true] } else { vec![false] } {
            // The same, and its opposite, which has come while the menu was open.
            let seen = [back(60, 200), back(400, 500), 0xFFFF_FFFF, 0xFF00_0000, !back(60, 200)].map(rgb);
            let mut v = show(back, blocks(m.clone(), true), narrow(1.0), solid);
            // Row 11 also in the hand, half over the one above.
            for (lit, held) in [None, Some(3), Some(5), Some(10), Some(13), Some(18), Some(19), Some(22), Some(24)].map(|l| (l, false)).into_iter().chain([(Some(11), true)]) {
                let mut m = m.clone();
                m.held = held;
                if held {
                    (m.rows[11].place.top, m.rows[11].place.bottom) = (m.rows[11].place.top - 15, m.rows[11].place.bottom - 15);
                }
                if let Some(q) = &mut m.search {
                    // The typed text is selected, over the lit field.
                    (q.hint, q.selected) = (false, n % 2 == 1);
                }
                let (letters, signs, what) = lowest(&mut v, &m, lit, &seen);
                println!("background {n}, solid {solid}, bright {}, lit {lit:?}: letters {letters:.2}, signs {signs:.2}", v.tone.bright);
                if letters < 4.5 || signs < 3.0 {
                    fails.push(format!("background {n}, solid {solid}, lit {lit:?}: {what}"));
                }
            }
        }
    }
    assert!(fails.is_empty(), "{fails:#?}");
}

/// At every moment, from the first line on: over white, over black, and half over each.
#[test]
fn a_list_can_be_read_while_it_comes() {
    let backs: [fn(i32, i32) -> u32; 4] = [|_, _| 0xFFFF_FFFF, |_, _| 0xFF00_0000, |x, _| if x > 300 { 0xFFFF_FFFF } else { 0xFF10_1820 }, noise];
    for (n, back) in backs.into_iter().enumerate() {
        // A small sheet with nothing on it: only the list counts.
        let m = Scene { place: at(1.0, 12.0, 12.0, 200.0, 220.0), plates: vec![], ..alone(1.0) };
        let l = list(1.0, 7, (221.0, 60.0), 3, 1, from((m.place.right, 99), Side::Right, m.place, Plate::PANEL));
        let mut both = [true, false].map(|solid| {
            let mut v = show(back, m.clone(), at(1.0, 0.0, 0.0, 500.0, 270.0), false);
            v.list(List { rows: blocks(Scene { rows: l.rows.clone(), ..m.clone() }, solid).rows, ..l.clone() });
            v
        });
        let (mut worst, mut moments) = (99.0f32, 0);
        for _ in 0..14 {
            // Drawing takes long here: every fifth frame.
            for v in &mut both {
                (0..4).for_each(|_| _ = v.state().unwrap().step(1.0 / 60.0));
                v.frame(1.0 / 60.0).unwrap();
            }
            let st = &both[0].open.as_ref().unwrap().state;
            let lines = st.lines(&st.sheets[0]).unwrap_or_else(|| vec![[1.0, 0.0]; 3]);
            if lines.iter().all(|l| l[0] < 0.9) {
                continue;
            }
            moments += 1;
            let [a, b] = [&both[0], &both[1]].map(shot);
            for (r, _) in l.rows.iter().zip(&lines).filter(|(_, line)| line[0] >= 0.9) {
                let y = (r.place.top + r.place.bottom) / 2;
                for x in [60, 80, 100] {
                    for under in [back(360, 110), 0xFFFF_FFFF, 0xFF00_0000].map(rgb) {
                        let [a, b] = [&a, &b].map(|p| p.over(r.place.left + x, y - 1, 3, live(&both[0].tone, under)));
                        worst = worst.min(contrast(a, b));
                    }
                }
            }
        }
        println!("background {n}: {worst:.2} at {moments} moments");
        assert!(moments >= 9 && worst >= 4.5, "background {n}: {worst} at {moments} moments");
    }
}

/// A row that is dragged over others has only its own words in its capsule.
#[test]
fn words_under_a_dragged_row_do_not_mix_with_its_own() {
    let mut m = Scene { held: true, ..menu(1.0) };
    m.rows.truncate(6);
    let p = m.rows[2].place;
    m.rows[2].place = RECT { top: p.top - 57, bottom: p.bottom - 57, ..p };
    m.zone = Some(Zone { place: RECT { top: p.top - 80, bottom: p.top - 40, ..p }, text: "Drag here to pin".into(), bright: true });
    let mut bare = Scene { zone: None, ..m.clone() };
    for r in [0, 1, 3, 4, 5] {
        (bare.rows[r].text, bare.rows[r].sign) = (" ".into(), Sign::None);
    }
    let [a, b] = [m.clone(), bare].map(|m| {
        let mut v = show(|_, _| 0xFF20_3040, m, narrow(1.0), false);
        v.state().unwrap().lit(Some(Lit::Row(2)));
        rest(&mut v);
        // The lifted capsule has the large shadow of the drawings.
        assert_eq!(v.capsule(v.open.as_ref().unwrap().state.cap.as_ref().unwrap()).cast, [2.0, 13.0, 13.0, 0.30]);
        shot(&v)
    });
    let c = m.rows[2].place;
    for (x, y) in (c.left..c.right).flat_map(|x| (c.top..c.bottom).map(move |y| (x, y))) {
        let (p, q) = (a.get(x, y), b.get(x, y));
        let differs = (0..4).any(|i| (p[i] - q[i]).abs() > 0.02);
        // The round ends: beyond them the others are seen.
        let inside = x >= c.left + 20 && x < c.right - 20 && y > c.top && y < c.bottom - 1;
        assert!(!differs || !inside, "{x} {y}: {p:?} {q:?}");
    }
    let beside = (c.left..c.right).flat_map(|x| (140..340).map(move |y| (x, y))).filter(|(x, y)| a.get(*x, *y) != b.get(*x, *y)).count();
    assert!(beside > 1000, "the others are gone everywhere: {beside}");
}

/// Every sign of the menu itself is drawn, no two alike, in the same colour as a sign of the font.
#[test]
fn the_menus_own_signs_are_drawn_and_as_light_as_the_others() {
    use Drawn::*;
    let v = View::new(None, HANDLE::default()).unwrap();
    let picture = |sign: Sign, bright: bool| {
        let r = Row { sign_size: 40, text: String::new(), ..row(at(2.0, 0.0, 0.0, 32.0, 32.0), 2.0, "") };
        let (page, _) = ink::page(&v.g, Says::List(&[Row { sign, ..r.clone() }], 2.0), r.place, (0, 0), (0, 0), 2.0, bright).unwrap();
        read(&v, &page.pic)
    };
    let full = |px: &[[u8; 4]]| px.iter().filter(|p| p[3] == 255).copied().collect::<Vec<_>>();
    for (bright, color) in [(false, 0x46b8f0), (true, 0xf4705c)] {
        let color = rgb(color);
        let like = full(&picture(Sign::Glyph(SQUARE, color), bright))[0];
        let mut seen = vec![];
        for sign in [All, Lock, Sleep, Power, Restart, SignOut, NewWindow, Location, Admin, Pin, Unpin, Up, Down] {
            let px = picture(Sign::Drawn(sign, color), bright);
            let lines = full(&px);
            assert!(lines.len() > 60, "{sign:?}: {} px", lines.len());
            assert!(lines.iter().all(|p| (0..3).all(|i| p[i].abs_diff(like[i]) <= 2)), "{sign:?}: {:?} {like:?}", lines[0]);
            assert!(!seen.contains(&px), "{sign:?} looks like another");
            seen.push(px);
        }
    }
}

/// The menu of the tray icon: rows on a sheet and nothing else, with words of any size.
fn alone(text: f32) -> Scene {
    let rows = (0..4).map(|i| row(at(1.0, 306.0, 366.0 + 32.0 * i as f32, 228.0, 32.0), 1.0, "Settings")).collect();
    let none = Words::default();
    Scene { place: at(1.0, 300.0, 360.0, 240.0, 140.0), scale: 1.0, text, title: none, avatar: None, plates: vec![], rows, captions: vec![], rules: vec![], search: None, held: false, zone: None }
}

#[test]
fn a_menu_can_stand_alone() {
    let ends = [1.0, 1.5].map(|text| {
        let mut v = show(|_, _| 0xFF20_3040, alone(text), narrow(1.0), false);
        v.state().unwrap().lit(Some(Lit::Row(1)));
        rest(&mut v);
        let s = shot(&v);
        // Glass on the sheet, words in the row, nothing of a panel above it.
        let (on, off) = (s.get(520, 480), s.get(420, 345));
        assert!(on[2] > off[2] + 0.02 && off[3] < 0.1, "{on:?} {off:?}");
        let row = v.state().unwrap().spans[1];
        (row.stop - row.from) / UNIT
    });
    // "Settings" is 51 px wide at 14 px, and begins 24 px after the point it grows from.
    assert!((ends[0] - 75.0).abs() < 4.0 && (ends[1] - 100.5).abs() < 5.0, "{ends:?}");
}

// Failures.

/// What the drawing thread ended up with, once it has.
fn settled(glass: &Glass) -> HRESULT {
    loop {
        match HRESULT(glass.ready.load(Ordering::SeqCst)) {
            S_FALSE | AGAIN => std::thread::sleep(Duration::from_millis(1)),
            r => return r,
        }
    }
}

/// Tests draw on the processor, many at a time.
fn patient() -> Glass {
    let glass = Glass::new(HWND::default(), 0).unwrap();
    glass.patience.set(Duration::from_secs(60));
    glass
}

#[test]
fn whichever_call_fails_there_is_an_error_and_no_picture() {
    use windows::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute};
    use windows::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_CXSCREEN, SM_CYSCREEN};
    fault::set(0);
    assert_eq!(Glass::new(HWND::default(), 0).err().unwrap().code(), fault::BROKEN);
    // SAFETY: the size of the screen.
    let area = unsafe { RECT { left: 0, top: 0, right: GetSystemMetrics(SM_CXSCREEN), bottom: GetSystemMetrics(SM_CYSCREEN) } };
    // Its first call is `new`, the rest is the drawing thread's.
    fault::set(1);
    let glass = patient();
    let mut made = 0;
    loop {
        // After a failure nobody waits; the next opening lets it try again.
        if settled(&glass) == S_OK {
            break;
        }
        assert_eq!(settled(&glass), fault::BROKEN, "call {made}");
        assert!(glass.hwnd.load(Ordering::SeqCst) == 0, "call {made}: a window is left");
        made += 1;
        assert!(made < 1000, "it does not try again");
        fault::set(made);
        let began = Instant::now();
        assert_eq!(glass.open(menu(0.5), area, true, || panic!("not ready")).unwrap_err().code(), ERROR_NOT_READY.to_hresult(), "call {made}");
        assert!(began.elapsed() < Duration::from_millis(50), "call {made}");
    }
    assert!(fault::left() >= 0, "error {made} was swallowed");
    assert!(made > 100 && glass.ready(), "{made} calls");
    // It is made. Now an opening.
    let cloaked = || {
        let mut c = 0u32;
        // SAFETY: an attribute of a window of ours.
        unsafe { DwmGetWindowAttribute(glass.window(), DWMWA_CLOAKED, (&raw mut c).cast(), 4).unwrap() };
        c != 0
    };
    let mut opened = 0;
    loop {
        // An opening that cannot be, so that all before it is done.
        fault::set(-1);
        assert!(cloaked() && glass.open(Scene { scale: f32::NAN, ..menu(0.5) }, area, true, || ()).is_err());
        assert_eq!(settled(&glass), S_OK);
        fault::set(opened);
        let e = glass.open(menu(0.5), area, true, || ()).unwrap_err().code();
        assert!(cloaked(), "call {opened}");
        if e != fault::BROKEN {
            // Every call has had its turn: what is left is that no test shows a window.
            assert_eq!(e, E_ACCESSDENIED);
            break;
        }
        opened += 1;
    }
    println!("{made} calls to make it, {opened} to open it");
    assert!(opened > 5, "{opened} calls");
    fault::set(-1);
}

#[test]
fn the_glass_is_made_beside_the_menu_and_can_go_at_any_time() {
    let began = Instant::now();
    let glass = patient();
    assert!(glass.ready.load(Ordering::SeqCst) == S_FALSE.0 && began.elapsed() < Duration::from_millis(50), "nobody has waited for it");
    // S11: who opens now gets it as soon as it is made. What ends it is that no test shows a window.
    let mut asked = false;
    assert_eq!(glass.open(menu(0.5), work(0.5), true, || asked = true).unwrap_err().code(), E_UNEXPECTED);
    assert!(asked && settled(&glass) == S_OK);
    // S9, S20: an opening that was given up is answered and not drawn. Before it one that cannot be, so that all before that is done.
    assert!(glass.open(Scene { scale: f32::NAN, ..menu(0.5) }, work(0.5), true, || ()).is_err());
    fault::set(0);
    let (reply, answer) = std::sync::mpsc::sync_channel(1);
    glass.send(Command::Open { scene: menu(0.5), area: work(0.5), moving: true, turn: glass.turn.load(Ordering::SeqCst) - 1, reply });
    assert_eq!((answer.recv_timeout(Duration::from_secs(60)).unwrap().unwrap_err().code(), fault::left()), (E_ABORT, 0));
    // S9: it cannot be made after all. Who waits already hears it at once.
    fault::set(20);
    let broken = patient();
    let began = Instant::now();
    assert!(broken.open(menu(0.5), work(0.5), true, || ()).is_err() && began.elapsed() < Duration::from_secs(20), "{:?}", began.elapsed());
    assert_eq!(settled(&broken), fault::BROKEN);
    fault::set(-1);
    glass.lit(Some(Lit::Row(0)));
    glass.close();
    drop(glass);
}

/// A glass whose drawing thread is the test, and what ends `drop`.
fn puppet(ready: HRESULT) -> (Glass, std::sync::mpsc::Receiver<Command>, std::sync::mpsc::Sender<()>) {
    use crate::ui::aqua::{PATIENCE, channel};
    use windows::Win32::System::Threading::CreateEventW;
    let ((to, commands), (end, ended)) = (channel(), channel());
    // SAFETY: an event of ours, closed by `drop`.
    let wake = unsafe { CreateEventW(None, false, false, None).unwrap() };
    let glass = Glass { to, wake, turn: Arc::default(), ready: Arc::new(ready.0.into()), patience: PATIENCE.into(), hwnd: Arc::default(), ended };
    (glass, commands, end)
}

/// S8, S9, S11, S19, S29: what is only late is waited for, once for a second in vain and then briefly; an error is not waited for at all.
#[test]
fn a_late_glass_is_waited_for_and_a_failed_one_is_not() {
    use crate::ui::aqua::{HURRY, PATIENCE, claim};
    use std::sync::atomic::{AtomicU32, AtomicU64};
    let ms = Duration::from_millis;
    // How long an opening takes, how it ends (0: shown, 1: an error, 2: no answer at all), how many were shown.
    let (takes, ends, shown) = (Arc::new(AtomicU64::new(200)), Arc::new(AtomicU32::new(0)), Arc::new(AtomicU32::new(0)));
    let (glass, commands, end) = puppet(S_FALSE);
    let (turn, ready, seen) = (glass.turn.clone(), glass.ready.clone(), [takes.clone(), Arc::new(AtomicU64::new(0))]);
    let (how, count) = (ends.clone(), shown.clone());
    std::thread::spawn(move || {
        let _end = end;
        // It is still being made.
        std::thread::sleep(ms(300));
        ready.store(S_OK.0, Ordering::SeqCst);
        for c in commands {
            match c {
                Command::Open { turn: opening, reply, .. } => {
                    std::thread::sleep(ms(seen[0].load(Ordering::SeqCst)));
                    let r = match how.load(Ordering::SeqCst) {
                        0 if claim(&turn, opening) => {
                            count.fetch_add(1, Ordering::SeqCst);
                            // Until Windows has shown it.
                            std::thread::sleep(ms(5));
                            Ok(())
                        }
                        2 => continue,
                        _ => Err(fault::BROKEN.into()),
                    };
                    let _ = reply.send(r);
                }
                Command::Retry => ready.store(S_OK.0, Ordering::SeqCst),
                Command::Quit => return,
                _ => {}
            }
        }
    });
    // Whether it was shown, and after how many ms.
    let open = || {
        let (began, before) = (Instant::now(), shown.load(Ordering::SeqCst));
        let done = glass.open(menu(0.5), work(0.5), true, || ()).is_ok();
        let t = began.elapsed().as_millis();
        assert_eq!(shown.load(Ordering::SeqCst) - before, done as u32, "one look, never both");
        (done, t)
    };
    let within = |what: &str, (done, t): (bool, u128), want: bool, from: u128, to: u128| assert!(done == want && (from..to).contains(&t), "{what}: shown {done} after {t} ms");
    within("made and opened late", open(), true, 450, 900);
    // S9: it hangs for 3 s.
    takes.store(3000, Ordering::SeqCst);
    within("hangs", open(), false, 1000, 1300);
    within("hangs still", open(), false, 0, 100);
    // S19: slow again and again.
    takes.store(1200, Ordering::SeqCst);
    for n in 0..3 {
        assert_eq!(settled(&glass), S_OK);
        within(&format!("slow, opening {n}"), open(), false, 100, 300);
    }
    assert_eq!(settled(&glass), S_OK);
    takes.store(10, Ordering::SeqCst);
    within("quick again", open(), true, 10, 100);
    takes.store(500, Ordering::SeqCst);
    within("and late once more", open(), true, 500, 900);
    // S9: an error, and a thread that throws the opening away. The next one is tried and waited for as ever.
    takes.store(0, Ordering::SeqCst);
    for how in [1, 2] {
        ends.store(how, Ordering::SeqCst);
        within("an error", open(), false, 0, 100);
        assert_eq!((settled(&glass), glass.patience.get()), (S_OK, PATIENCE));
    }
    ends.store(0, Ordering::SeqCst);
    // S29: ready at the very moment the time is up.
    let mut both = [0; 2];
    for n in 0..60 {
        glass.patience.set(ms(40));
        takes.store(25 + n % 30, Ordering::SeqCst);
        both[open().0 as usize] += 1;
        assert_eq!(settled(&glass), S_OK);
    }
    println!("given up and shown: {both:?}");
    assert!(both.iter().all(|n| *n > 0) && HURRY < PATIENCE);
    // It could not be made: nobody waits, neither now nor for the next attempt.
    let (broken, asked, _end) = puppet(fault::BROKEN);
    for _ in 0..3 {
        let began = Instant::now();
        assert_eq!(broken.open(menu(0.5), work(0.5), true, || panic!("waits")).unwrap_err().code(), ERROR_NOT_READY.to_hresult());
        assert!(began.elapsed() < ms(100));
    }
    assert!(matches!(asked.try_iter().collect::<Vec<_>>()[..], [Command::Retry]), "one attempt at a time");
}

/// S32: a driver that hangs. The menu does not wait longer than it may, and not at all the next time; when the thread goes on, it is back.
#[test]
fn a_glass_that_hangs_holds_nobody() {
    let (glass, commands, end) = puppet(S_OK);
    glass.patience.set(Duration::from_millis(50));
    let began = Instant::now();
    let r = glass.open(menu(0.5), work(0.5), true, || {});
    assert!(r.is_err() && (50..500).contains(&began.elapsed().as_millis()), "{:?}", began.elapsed());
    assert_eq!(glass.open(menu(0.5), work(0.5), true, || panic!("waits again")).unwrap_err().code(), ERROR_NOT_READY.to_hresult());
    // The answer nobody waits for is closed, and the thread is asked to say when it goes on.
    let sent: Vec<_> = commands.try_iter().collect();
    assert!(matches!(sent[..], [Command::Open { .. }, Command::Retry, Command::Close]));
    drop(end);
}

// For the eyes.

/// Bright rays, dark water and an orange fish: something to look through the glass at.
fn ocean(x: i32, y: i32) -> u32 {
    let (x, y) = (x as f32, y as f32);
    let ray = ((x - y * 0.35) / 95.0).sin().max(0.0) * (1.0 - y / 800.0).max(0.0);
    let fish = ((x - 560.0) / 50.0).hypot((y - 600.0) / 34.0) < 1.0;
    let c = if fish { [0.98, 0.5, 0.1] } else { [0.02 + 0.2 * ray, 0.25 + 0.4 * ray, 0.45 + 0.35 * ray] };
    c.iter().fold(0xFF, |p, c| p << 8 | (c * 255.0) as u32)
}

fn page_of_text(x: i32, y: i32) -> u32 {
    if y % 20 < 7 && (x / 7 * 7919 + y / 20 * 31) % 11 != 0 { 0xFF5B_616B } else { 0xFFFF_FFFF }
}

/// Every state is drawn, and differs from the one before it. With AQUA_PICTURES set to a folder the pictures are left there, over what lies
/// behind them: raw BGRA, the size in the name.
#[test]
fn every_state_has_a_picture() {
    let (s, m) = (1.0, menu(1.0));
    let nested = |l: &List| {
        let r = l.rows[0].place;
        list(s, 8, (l.place.right as f32 + 8.0, 178.0), 4, 1, from((l.place.right, (r.top + r.bottom) / 2), Side::Right, l.place, Plate::LIST))
    };
    let over = List { from: None, ..list(s, 9, (640.0, 250.0), 5, 1, None) };
    for (name, back) in [("dark", ocean as fn(i32, i32) -> u32), ("bright", page_of_text)] {
        let mut v = show(back, m.clone(), work(s), false);
        assert_eq!(v.tone.bright, name == "bright");
        let folder = folder(s, &m);
        let mut last: Vec<[u8; 4]> = vec![];
        for state in ["rest", "row", "two-lines", "drop-1", "drop-2", "drop-3", "drop-4", "list", "nested", "over", "press", "selected", "drag", "zone", "tray"] {
            let mut steps = 0;
            match state {
                "row" => _ = v.state().unwrap().lit(Some(Lit::Row(4))),
                "two-lines" => _ = v.state().unwrap().lit(Some(Lit::Row(18))),
                "drop-1" => {
                    v.state().unwrap().lit(Some(Lit::Row(13)));
                    v.list(folder.clone());
                    steps = 4;
                }
                "drop-2" => steps = 5,
                "drop-3" => steps = 7,
                "drop-4" => steps = 12,
                "nested" => {
                    v.state().unwrap().lit(Some(Lit::Line(8, 1)));
                    v.list(nested(&folder));
                }
                "over" => {
                    v.state().unwrap().lit(Some(Lit::Line(9, 3)));
                    v.list(over.clone());
                }
                "press" => {
                    v.state().unwrap().press(true);
                    steps = 12;
                }
                "selected" => {
                    v = show(back, m.clone(), narrow(s), false);
                    for selected in [false, true] {
                        let search = m.search.clone().map(|q| crate::ui::aqua::Search { text: "Calculator".into(), hint: false, selected, ..q });
                        v.update(Scene { search, ..m.clone() });
                        if !selected {
                            rest(&mut v);
                            last = shot(&v).px;
                        }
                    }
                }
                "drag" | "zone" => {
                    let mut m = Scene { held: true, ..m.clone() };
                    let p = m.rows[3].place;
                    let up = if state == "drag" { 71 } else { 85 };
                    m.rows[3].place = RECT { top: p.top - up, bottom: p.bottom - up, ..p };
                    if state == "zone" {
                        m.rows.drain(..3);
                        m.zone = Some(Zone { place: at(s, 28.0, 140.0, 269.0, 40.0), text: "Drag here to pin".into(), bright: true });
                    }
                    v.update(m);
                    v.state().unwrap().lit(Some(Lit::Row(if state == "drag" { 3 } else { 0 })));
                }
                "tray" => v = show(back, alone(1.0), narrow(s), false),
                _ => {}
            }
            if steps == 0 {
                rest(&mut v)
            } else {
                (1..steps).for_each(|_| _ = v.state().unwrap().step(1.0 / 60.0));
                v.frame(1.0 / 60.0).unwrap();
            }
            let p = shot(&v);
            let other = p.px.iter().zip(&last).filter(|(a, b)| (0..4).any(|i| a[i].abs_diff(b[i]) > 8)).count();
            assert!(last.is_empty() || p.px.len() != last.len() || other > 100, "{name} {state}: {other} px differ");
            if let Some(dir) = std::env::var_os("AQUA_PICTURES") {
                let o = v.open.as_ref().unwrap();
                let sheets = o.state.sheets.iter().filter(|q| q.drop.still).map(|q| q.list.place).chain([o.state.scene.place]).collect::<Vec<_>>();
                let soft = |x: i32, y: i32| {
                    let mut c = [0.0; 3];
                    for (i, j) in (-4..=4).flat_map(|i| (-4..=4).map(move |j| (i, j))) {
                        let p = rgb(back(x + i * 7, y + j * 7));
                        (0..3).for_each(|k| c[k] += p[k] / 81.0);
                    }
                    live(&v.tone, c)
                };
                let (w, h) = (p.at.right - p.at.left, p.at.bottom - p.at.top);
                let mut out = Vec::new();
                for (x, y) in (p.at.top..p.at.bottom).flat_map(|y| (p.at.left..p.at.right).map(move |x| (x, y))) {
                    let inside = sheets.iter().any(|r| {
                        let corner = if *r == o.state.scene.place { 22.0 } else { 19.0 };
                        let (cx, cy) = ((x as f32 + 0.5).clamp(r.left as f32 + corner, r.right as f32 - corner), (y as f32 + 0.5).clamp(r.top as f32 + corner, r.bottom as f32 - corner));
                        (x as f32 + 0.5 - cx).hypot(y as f32 + 0.5 - cy) <= corner
                    });
                    let c = p.over(x, y, 1, if inside { soft(x, y) } else { rgb(back(x, y)) });
                    out.extend([c[2], c[1], c[0], 1.0].map(|v| (v * 255.0).round() as u8));
                }
                std::fs::write(std::path::Path::new(&dir).join(format!("{name}-{state}.{w}x{h}.raw")), out).unwrap();
            }
            last = p.px;
        }
    }
}
