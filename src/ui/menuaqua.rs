//! The lists in the look "Aquarium": the menus of Windows stay empty and do the work, the glass above them shows what they hold.

use std::time::Duration;

use windows::Win32::System::SystemInformation::GetTickCount;
use windows::Win32::UI::Input::KeyboardAndMouse::GetDoubleClickTime;

use super::*;
use crate::input::hooks;
use crate::ui::aqua::{Drawn, End, From, Kind, List, Lit, Plate, Row as Line, Scene, Side, Sign};
use crate::ui::panel::rgb;
use crate::ui::water;

/// Room around the rows, and between a list and the glass it grows from: the panel or another list, or one of the panel's plates.
pub(super) const RING: f32 = 6.0;
const GAP: f32 = 9.0;
const PLATE_GAP: f32 = 8.0;
/// The most there is between a row and the edge of its glass before other rows begin.
const PAD: f32 = 16.0;
/// Until all lines of a list in motion can be read.
const READABLE: Duration = Duration::from_millis(380);

/// The signs of the lines that have one in the drawings, and their colours. All others are pale.
fn sign(glyph: &str) -> (Sign, [f32; 3]) {
    let (drawn, c) = match glyph {
        "\u{E78B}" => (Drawn::NewWindow, [0.298, 0.765, 0.933]),
        "\u{E838}" => (Drawn::Location, [0.922, 0.651, 0.235]),
        "\u{E7EF}" => (Drawn::Admin, [0.647, 0.588, 0.949]),
        "\u{E718}" => (Drawn::Pin, [0.247, 0.749, 0.471]),
        "\u{E77A}" => (Drawn::Unpin, [0.957, 0.439, 0.361]),
        "\u{E74A}" => (Drawn::Up, [0.561, 0.769, 0.933]),
        "\u{E74B}" => (Drawn::Down, [0.561, 0.769, 0.933]),
        "\u{E7E8}" => (Drawn::Power, [0.957, 0.439, 0.361]),
        "\u{E72C}" => (Drawn::Restart, [0.247, 0.749, 0.471]),
        "\u{F3B1}" => (Drawn::SignOut, [0.922, 0.651, 0.235]),
        _ => {
            let c = [0.561, 0.769, 0.933];
            return (glyph.chars().next().map_or(Sign::None, |g| Sign::Glyph(g, c)), c);
        }
    };
    (Sign::Drawn(drawn, c), c)
}

/// Where a list of `size` hangs beside `edge` (its left and right), whose row is `row`: its first line level with the row, or its lower
/// edge at `bottom`, but always on the screen. The second value: it stands on the left. Without room on either side it covers the row.
pub(super) fn hang(row: RECT, edge: (i32, i32), bottom: Option<i32>, size: (i32, i32), work: RECT, left_first: bool, (gap, ring): (i32, i32)) -> (RECT, bool) {
    let x = |left: bool| if left { edge.0 - gap - size.0 } else { edge.1 + gap };
    let fits = |&left: &bool| x(left) >= work.left && x(left) + size.0 <= work.right;
    let left = [left_first, !left_first].into_iter().find(fits).unwrap_or(left_first);
    let left_x = x(left).min(work.right - size.0).max(work.left);
    let y = bottom.map_or(row.top - ring, |b| b - size.1).min(work.bottom - size.1).max(work.top);
    (RECT { left: left_x, top: y, right: left_x + size.0, bottom: y + size.1 }, left)
}

pub(super) fn work_at(r: &RECT) -> RECT {
    let mut mi = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    // SAFETY: plain queries into a valid struct.
    let _ = unsafe { GetMonitorInfoW(MonitorFromRect(r, MONITOR_DEFAULTTONEAREST), &mut mi) };
    mi.rcWork
}

impl Look {
    pub(super) fn ring(&self) -> i32 {
        (RING * self.scale).round() as i32
    }

    /// The place of a list of `at`'s size, which Windows wants at `at`; and what it hangs from.
    pub(super) fn moor(&self, at: RECT, from: Option<(Option<usize>, RECT, bool)>) -> (RECT, Option<Joint>, Option<From>) {
        let size = (at.right - at.left, at.bottom - at.top);
        let px = |v: f32| (v * self.scale).round() as i32;
        if let Some(button) = self.above
            && let Some(plate) = water::from()
        {
            let work = work_at(&button);
            let (right, bottom) = (plate.place.right, plate.place.top - px(PLATE_GAP));
            let r = RECT { left: (right - size.0).max(work.left), top: (bottom - size.1).max(work.top), right, bottom };
            let point = POINT { x: (button.left + button.right) / 2, y: plate.place.top };
            return (r, None, Some(From { point, side: Side::Up, plate }));
        }
        let Some((from, row, left_first)) = from else {
            // The rows stay where Windows wants them, unless the room around them is missing.
            let work = work_at(&at);
            let (x, y) = (at.left.min(work.right - size.0).max(work.left), at.top.min(work.bottom - size.1).max(work.top));
            return (RECT { left: x, top: y, right: x + size.0, bottom: y + size.1 }, None, None);
        };
        let parent = from.and_then(|f| self.wins.iter().find(|w| w.menu == self.rows[f].menu));
        let Some(plate) = parent.map(|w| Plate { place: w.at, corner: Plate::LIST, field: false, focus: false }).or_else(water::from) else {
            return (at, None, None);
        };
        let on_plate = parent.is_none() && plate.corner == Plate::LARGE;
        // A row of an inner column has the next one beside it: its list lies over that.
        let ring = self.ring();
        let edge = if parent.is_some() { (row.left - ring, row.right + ring) } else { (plate.place.left, plate.place.right) };
        let (r, left) = hang(row, edge, on_plate.then_some(plate.place.bottom), size, work_at(&row), left_first, (px(if on_plate { PLATE_GAP } else { GAP }), ring));
        let point = POINT { x: if left { edge.0 } else { edge.1 }, y: (row.top + row.bottom) / 2 };
        // The menu of the tray icon is there at once, and so is what belongs to it.
        let hangs = (!water::alone()).then_some(From { point, side: if left { Side::Left } else { Side::Right }, plate });
        (r, Some(Joint { left, row, from, edge: point.x }), hangs)
    }

    fn filled(&self, w: &Win) -> Vec<Line> {
        let px = |v: f32| (v * self.scale).round() as i32;
        let open = |k: usize| self.wins.iter().any(|w| w.joint.as_ref().is_some_and(|j| j.from == Some(k)));
        let line = |(k, r): (usize, &Row)| {
            let it = &r.item;
            let mut place = RECT::default();
            // SAFETY: a query on an open menu of ours.
            let _ = unsafe { GetMenuItemRect(Some(w.hwnd), w.menu, r.pos, &mut place) };
            let (sign, hue) = match (&it.icon, it.power, it.glyph) {
                (Some(key), ..) => (icons::picture(key).map_or(Sign::None, Sign::Icon), icons::hue(key).map(rgb)),
                (_, Some(PowerRow::Action(g, _)), _) | (.., Some(g)) if !g.is_empty() => {
                    let (sign, c) = sign(g);
                    (sign, Some(c))
                }
                _ => (Sign::None, None),
            };
            Line {
                place,
                kind: match (it.separator, it.grayed, it.glyph) {
                    (true, ..) => Kind::Separator,
                    // "(empty)" is there to be read.
                    (_, true, None) => Kind::Words,
                    (_, true, _) => Kind::Off,
                    _ => Kind::Ready,
                },
                sign,
                // Texts stand below each other, with a sign or without.
                sign_size: if it.bare || it.glyph == Some("") { 0 } else { px(16.0) },
                pad: px(10.0),
                gap: px(if it.power.is_some() { 8.0 } else { 12.0 }),
                text: it.label.clone(),
                second: String::new(),
                note: it.note.clone(),
                end: if r.popup.is_some() { End::Right } else if it.checked { End::Check } else { End::None },
                open: open(k),
                hue,
            }
        };
        self.rows.iter().enumerate().filter(|(_, r)| r.menu == w.menu).map(line).collect()
    }

    /// The first list of a menu without a panel is the sheet of glass itself.
    fn is_sheet(&self, w: &Win) -> bool {
        water::alone() && self.wins.first().is_some_and(|f| f.menu == w.menu)
    }

    /// Shows what a menu holds now. False: the glass cannot be drawn.
    fn pour(&mut self, h: HWND) -> bool {
        let Some(i) = self.wins.iter().position(|w| w.hwnd == h) else { return true };
        let w = &self.wins[i];
        let rows = self.filled(w);
        if !self.is_sheet(w) {
            water::list(List { id: w.menu.0 as u64, place: w.at, text: self.text_scale, rows, from: w.hangs.clone() });
            return true;
        }
        let scene = Scene {
            place: w.at,
            scale: self.scale,
            text: self.text_scale,
            title: Default::default(),
            avatar: None,
            plates: Vec::new(),
            rows,
            captions: Vec::new(),
            rules: Vec::new(),
            search: None,
            held: false,
            zone: None,
        };
        if self.poured {
            water::update(scene);
            return true;
        }
        self.poured = true;
        let seen = water::open(scene, work_at(&w.at), || {});
        // SAFETY: a plain call.
        self.seen = seen.then(|| unsafe { GetTickCount() });
        seen
    }

    /// The capsule goes to the line under the pointer or, after a key and between two lists, to the one Windows has chosen.
    fn choose(&self) {
        // SAFETY: queries on open menus of ours.
        let chosen = unsafe {
            match self.pointer.filter(|_| !self.way) {
                Some(p) => self.under(p).and_then(|w| Some((w, usize::try_from(MenuItemFromPoint(Some(w.hwnd), w.menu, p)).ok()?))),
                None => self.wins.iter().rev().find_map(|w| Some((w, self.rows.iter().filter(|r| r.menu == w.menu).position(|r| GetMenuState(w.menu, r.pos, MF_BYPOSITION) & MF_HILITE.0 != 0)?))),
            }
        };
        let line = chosen.map(|(w, n)| if self.is_sheet(w) { Lit::Row(n) } else { Lit::Line(w.menu.0 as u64, n) });
        if line != water::chosen_line() {
            water::line(line);
        }
    }

    /// On the way between a list and what it hangs from: the nearest place on the row, where the pointer counts as being.
    fn on_way(&self, pt: POINT) -> Option<POINT> {
        // SAFETY: a plain call.
        let over = |r: &RECT, p: POINT| unsafe { PtInRect(r, p) }.as_bool();
        let on = |r: &RECT| POINT { x: pt.x.clamp(r.left, r.right - 1), y: pt.y.clamp(r.top, r.bottom - 1) };
        // Under a small menu of the right button there is no way: a click only closes that one.
        if !self.wet || self.wins.iter().skip(1).any(|w| w.joint.is_none()) {
            return None;
        }
        for (i, w) in self.wins.iter().enumerate().rev() {
            if over(&w.at, pt) {
                return None;
            }
            // Above its button a list closes only by a click.
            if let (Some(button), Some(From { side: Side::Up, plate, .. })) = (&self.above, &w.hangs) {
                let gap = RECT { left: w.at.left.max(plate.place.left), top: w.at.bottom, right: w.at.right.min(plate.place.right), bottom: button.top };
                return over(&gap, pt).then_some(pt);
            }
            let Some(j) = &w.joint else { continue };
            let pad = (PAD * self.scale).ceil() as i32;
            let (gap, beside) = if j.left {
                (RECT { left: w.at.right, right: j.edge, ..w.at }, RECT { left: j.edge.max(j.row.left - pad), right: j.row.left, ..j.row })
            } else {
                (RECT { left: j.edge, right: w.at.left, ..w.at }, RECT { left: j.row.right, right: j.edge.min(j.row.right + pad), ..j.row })
            };
            if over(&gap, pt) || over(&beside, pt) {
                // Where a later list covers the row, that one's own row is the nearest thing to be on.
                return Some(self.wins[i + 1..].iter().fold(on(&j.row), |to, c| c.joint.as_ref().filter(|_| over(&c.at, to)).map_or(to, |j| on(&j.row))));
            }
        }
        None
    }

    /// The pointer goes out of the last list while a line of it is chosen. Never twice in a row, as the same move comes again.
    /// Windows looks at a message before it takes it (`taken`), and must see the same both times.
    pub(super) fn leaves(&mut self, pt: POINT, taken: bool) -> bool {
        // SAFETY: plain calls, queries on an open menu of ours.
        let leaves = !self.left
            && self.wins.len() > 1
            && self.wins.last().is_some_and(|w| unsafe {
                let inside = |p| PtInRect(&w.at, p).as_bool();
                self.raw.is_some_and(inside) && !inside(pt) && self.rows.iter().any(|r| r.menu == w.menu && GetMenuState(w.menu, r.pos, MF_BYPOSITION) & MF_HILITE.0 != 0)
            });
        if taken {
            self.left = leaves;
        }
        leaves
    }

    /// Where the pointer counts as being when it is at `pt`.
    pub(super) fn settle(&mut self, pt: POINT) -> POINT {
        hooks::set_way(self.on_way(pt).is_some());
        // Windows reports a pointer that rests whenever a list opens or closes. After a key that must not look like a move.
        if self.pointer.is_none() && self.raw == Some(pt) {
            return self.rested.unwrap_or(pt);
        }
        self.raw = Some(pt);
        let to = self.on_way(pt);
        if self.way != to.is_some() {
            self.way = to.is_some();
            // The capsule may have to go, although the place stays the same.
            self.rested = None;
        }
        to.unwrap_or(pt)
    }

    /// `to`: where the pointer has moved; None after a key.
    pub(super) fn swim(&mut self, to: Option<POINT>) {
        // Windows also reports a pointer that rests: after a key that is no choice.
        if to.is_some() && to == self.rested {
            return;
        }
        self.rested = to.or(self.rested);
        self.pointer = to;
        water::pointer(to);
        self.choose();
    }

    /// A click that must not count: on lines nobody could see or read yet, on the button whose list is open, or between that list and its row.
    fn mute(&mut self, m: &MSG) -> bool {
        // SAFETY: plain calls.
        let over = |r: &RECT| unsafe { PtInRect(r, m.pt) }.as_bool();
        let way = self.on_way(m.pt).is_some();
        let unseen = water::alone() && self.seen.is_none_or(|t| (m.time.wrapping_sub(t) as i32) < 0);
        let early = way || unseen || water::moving() && self.under(m.pt).is_some_and(|w| w.guarded && w.born.elapsed() < READABLE);
        match m.message {
            WM_LBUTTONDOWN | WM_LBUTTONDBLCLK | WM_RBUTTONDOWN | WM_RBUTTONDBLCLK => {
                let button = self.above.as_ref().is_some_and(over) && self.under(m.pt).is_none();
                // The second click of a double-click leaves the list open, a later one only closes it.
                // SAFETY: plain calls.
                if button && self.wins.first().is_none_or(|w| w.born.elapsed().as_millis() >= unsafe { GetDoubleClickTime() } as u128) {
                    let _ = unsafe { EndMenu() };
                }
                self.muted = early || button;
                self.muted
            }
            WM_LBUTTONUP | WM_RBUTTONUP => std::mem::take(&mut self.muted) || early,
            WM_MOUSEMOVE => false,
            _ => way && (WM_MOUSEFIRST..=WM_MOUSELAST).contains(&m.message),
        }
    }
}

/// Do the menus belong to the glass? The simple ones do not.
pub fn wet() -> bool {
    water::on() && !simple()
}

/// The next menu stands above this button of the panel, screen px, and grows from its plate.
pub fn above(button: RECT) {
    with(|l| {
        l.above = Some(button);
        Some(())
    });
}

/// Is this click to be dropped? Asked once for each message of an open menu.
pub fn mute(m: &MSG) -> bool {
    with(|l| l.wet.then(|| l.mute(m))).unwrap_or_default()
}

/// See `Look::on_way`.
pub fn on_way(pt: POINT) -> Option<POINT> {
    with(|l| l.on_way(pt))
}

/// The menu closed because the glass could not be drawn: it is to be opened again without.
pub fn dried() -> bool {
    with(|l| Some(l.dried)).unwrap_or_default()
}

/// After a menu window has painted.
pub(super) fn painted(h: HWND) {
    with(|l| {
        if !l.pour(h) {
            l.dried = true;
            // SAFETY: closes the menu being tracked.
            let _ = unsafe { EndMenu() };
        }
        l.choose();
        Some(())
    });
}

/// One line painted alone: Windows has chosen another one.
pub(super) fn redrawn() {
    with(|l| {
        if l.pointer.is_none() || l.way {
            l.choose();
        }
        Some(())
    });
}

/// A menu window goes away.
pub(super) fn parted(l: &Look, gone: &Win) {
    water::unlist(gone.menu.0 as u64);
    if gone.hangs.is_some() && water::moving() {
        // While it runs back it is still seen there.
        let r = gone.at;
        hooks::shield(Some(crate::taskbar::placement::Rect { left: r.left, top: r.top, right: r.right, bottom: r.bottom }));
    }
    l.choose();
}

/// The menus as in "Aquarium", without a glass.
#[cfg(test)]
pub fn pretend_glass(scale: f32) {
    with(|l| {
        (l.wet, l.scale) = (true, scale);
        Some(())
    });
}

/// The sheet of a menu without a panel was seen first at `time`.
#[cfg(test)]
pub fn pretend_seen(time: u32) {
    with(|l| l.seen.replace(time));
}

/// The topmost list goes.
#[cfg(test)]
pub fn pretend_closed() {
    with(|l| l.wins.pop());
}

/// The list `menu` of `size` as if it had opened from `row`, on the left of it only where the right has no room. `at`: it is forced there.
#[cfg(test)]
pub fn pretend_hung(menu: HMENU, size: (i32, i32), row: RECT, at: Option<RECT>) -> RECT {
    with(|l| {
        let from = l.rows.iter().position(|r| r.popup == Some(menu));
        let left = l.wins.last().and_then(|w| Some(w.joint.as_ref()?.left)).unwrap_or(false);
        let (mut place, mut joint, hangs) = l.moor(RECT { left: 0, top: 0, right: size.0, bottom: size.1 }, Some((from, row, left)));
        if let (Some(at), Some(j)) = (at, &mut joint) {
            (place, j.left) = (at, at.left < row.left);
            j.edge = if j.left { row.left - l.ring() } else { row.right + l.ring() };
        }
        l.wins.push(Win { hwnd: HWND::default(), menu, at: place, joint, sheet: None, hangs, born: Instant::now(), guarded: false });
        Some(place)
    })
    .unwrap()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_list_hangs_beside_its_glass_and_stays_on_the_screen() {
        let work = RECT { left: 0, top: 0, right: 1920, bottom: 1032 };
        let row = RECT { left: 700, top: 500, right: 918, bottom: 532 };
        let at = |edge, bottom, size, left| hang(row, edge, bottom, size, work, left, (9, 6));
        let is = |r: RECT| (r.left, r.top, r.right, r.bottom);
        // The first line is level with the row.
        let (r, left) = at((400, 935), None, (300, 200), false);
        assert_eq!((is(r), left), ((944, 494, 1244, 694), false));
        assert_eq!(is(at((400, 935), Some(700), (300, 200), false).0), (944, 500, 1244, 700));
        // No room on the right, then on neither side.
        let (r, left) = at((1300, 1835), None, (300, 200), false);
        assert_eq!((r.right, left), (1291, true));
        for h in [40, 700, 1032] {
            for w in [100, 900, 1920] {
                for left in [false, true] {
                    let (r, _) = at((500, 1400), None, (w, h), left);
                    assert!(r.left >= 0 && r.top >= 0 && r.right <= work.right && r.bottom <= work.bottom, "{r:?}");
                    assert_eq!((r.right - r.left, r.bottom - r.top), (w, h));
                }
            }
        }
    }
}
