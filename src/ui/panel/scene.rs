//! The panel in the look "Aquarium": what the glass over it shows. The window itself is empty and only takes the input.

use std::sync::Arc;

use windows::Win32::Foundation::{POINT, RECT};
use windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F;
use windows::Win32::Graphics::Gdi::{BLACKNESS, ClientToScreen, GetDC, PatBlt, ReleaseDC};
use windows::Win32::UI::Input::KeyboardAndMouse::SetFocus;
use windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow;

use super::{Panel, to_front};
use crate::search::EntryKind;
use crate::ui::aqua::{Drawn, End, Icon, Kind, Plate, Row, Scene, Search, Sign, Words, Zone};
use crate::ui::icons;
use crate::ui::layout::{self, Place, RowKind, TANK};
use crate::ui::strings as s;
use crate::ui::water;

/// The colours of the menu's own signs.
const ALL: [f32; 3] = [0.298, 0.765, 0.933];
const LOCK: [f32; 3] = [0.275, 0.722, 0.941];
const SLEEP: [f32; 3] = [0.647, 0.588, 0.949];
const POWER: [f32; 3] = [0.957, 0.439, 0.361];

pub(in crate::ui) fn rgb(c: D2D1_COLOR_F) -> [f32; 3] {
    [c.r, c.g, c.b]
}

impl Panel {
    /// Nothing is left of an earlier look in the window: black without alpha, which DWM shows as nothing.
    pub(super) fn clear(&self) {
        // SAFETY: our own window and its DC.
        unsafe {
            let dc = GetDC(Some(self.hwnd));
            let _ = PatBlt(dc, 0, 0, self.size.0, self.size.1, BLACKNESS);
            ReleaseDC(Some(self.hwnd), dc);
        }
    }

    /// The first frame of the glass; the panel takes the keyboard meanwhile. Err: it cannot be drawn now. `true` with it: the panel had the
    /// keyboard, and the user has gone to another window while it waited.
    pub(super) fn dive(&mut self) -> Result<(), bool> {
        self.clear();
        let Some(work) = self.at.map(|at| at.work) else { return Err(false) };
        let area = RECT { left: work.left, top: work.top, right: work.right, bottom: work.bottom };
        let hwnd = self.hwnd;
        // SAFETY: plain query.
        let in_front = || unsafe { GetForegroundWindow() } == hwnd;
        let mut had = false;
        let done = water::open(self.scene(), area, || {
            to_front(hwnd);
            // SAFETY: our own window; see `show`.
            let _ = unsafe { SetFocus(Some(hwnd)) };
            had = in_front();
        });
        if done { Ok(()) } else { Err(had && !in_front()) }
    }

    /// Hands the glass what has changed, and what Enter would start.
    pub(super) fn flow(&mut self) {
        water::update(self.scene());
        water::row(self.ahead.map_or(self.hot, |a| a.0));
    }

    /// The row's plate: that of its button, or the panel as a whole.
    pub(super) fn plate_of(&self, i: usize) -> Plate {
        let r = self.rows[i];
        match r.kind {
            RowKind::AllPrograms => self.plate((r.x, r.y, r.x + r.w, r.y + r.h), Plate::LARGE),
            RowKind::Power => {
                let left = self.rows.iter().find(|r| r.kind == RowKind::Lock).map_or(r.x, |l| l.x);
                self.plate((left, r.y, r.x + r.w, r.y + r.h), Plate::LARGE)
            }
            _ => Plate { place: self.on_screen(0.0, 0.0, self.size.0 as f32, self.size.1 as f32), corner: Plate::PANEL, field: false, focus: false },
        }
    }

    /// A plate around rows, whose left, top, right and bottom are given.
    fn plate(&self, (left, top, right, bottom): (f32, f32, f32, f32), corner: f32) -> Plate {
        let t = (TANK * self.scale()).round();
        Plate { place: self.on_screen(left - t, top - t, right - left + 2.0 * t, bottom - top + 2.0 * t), corner, field: false, focus: false }
    }

    pub(super) fn on_screen(&self, x: f32, y: f32, w: f32, h: f32) -> RECT {
        let mut o = POINT::default();
        // SAFETY: valid point, our own window.
        let _ = unsafe { ClientToScreen(self.hwnd, &mut o) };
        let (x, y) = (x.round() as i32 + o.x, y.round() as i32 + o.y);
        RECT { left: x, top: y, right: x + w.round() as i32, bottom: y + h.round() as i32 }
    }

    fn sign(&self, k: RowKind) -> (Sign, Option<[f32; 3]>) {
        let own = |d, c| (Sign::Drawn(d, c), Some(c));
        match k {
            RowKind::AllPrograms => own(Drawn::All, ALL),
            RowKind::Lock => own(Drawn::Lock, LOCK),
            RowKind::Sleep => own(Drawn::Sleep, SLEEP),
            RowKind::Power => own(Drawn::Power, POWER),
            _ => {
                let Some(key) = self.icon_key(k) else { return (Sign::None, None) };
                let Some(icon) = icons::picture(&key) else {
                    // A missing folder asks for none: a dead share would hold up the worker for 20 s.
                    if !matches!(k, RowKind::PinnedFolder(f) if !self.model.folder_info[f].1) {
                        icons::request(self.hwnd, key, false);
                    }
                    return (Sign::None, None);
                };
                (Sign::Icon(icon), icons::hue(&key).map(rgb))
            }
        }
    }

    fn row(&self, i: usize) -> Row {
        let r = self.rows[i];
        let px = |v: f32| (v * self.scale()).round() as i32;
        let lit = self.ahead.map_or(self.hot, |a| a.0) == Some(i);
        let y = self.drag.and_then(|d| d.top).filter(|_| self.hot == Some(i)).unwrap_or(r.y);
        let (sign, hue) = self.sign(r.kind);
        let missing = matches!(r.kind, RowKind::PinnedFolder(f) if !self.model.folder_info[f].1);
        // Sign, room at the ends, room between sign and words.
        let (size, pad, gap) = match r.kind {
            RowKind::Search => (0.0, 0.0, 0.0),
            RowKind::PinnedProgram(_) | RowKind::Frequent(_) | RowKind::AllPrograms => (24.0, 8.0, 12.0),
            RowKind::Lock | RowKind::Sleep => (20.0, 6.0, 0.0),
            RowKind::Power => (20.0, 6.0, 5.0),
            RowKind::Result(_) | RowKind::Explorer => (20.0, 10.0, 14.0),
            // The words of all rows begin at one line.
            RowKind::Place(Place::Browser | Place::Editor) => (24.0, 9.0, 8.0),
            _ => (20.0, 9.0, 12.0),
        };
        Row {
            place: self.on_screen(r.x, y, r.w, r.h),
            // The field has its own words, and Enter starts nothing there.
            kind: if r.kind == RowKind::Search { Kind::Words } else { Kind::Ready },
            sign,
            sign_size: px(size),
            pad: px(pad),
            gap: px(gap),
            text: match r.kind {
                RowKind::Search | RowKind::Lock | RowKind::Sleep => String::new(),
                k if missing => format!("{} {}", self.label(k), s::NOT_FOUND.get()),
                k => self.label(k).into(),
            },
            second: self.sub_label(r.kind).unwrap_or_default().into(),
            note: if matches!(r.kind, RowKind::Result(k) if self.results[k].kind == EntryKind::Setting) { s::SETTING_TAG.get().into() } else { String::new() },
            end: match r.kind {
                RowKind::Power => End::Up,
                RowKind::AllPrograms | RowKind::Recent | RowKind::PinnedFolder(_) if !missing => End::Right,
                _ => End::None,
            },
            open: self.open.is_some_and(|(o, _)| o == i) && (self.ahead.is_none() || lit),
            hue,
        }
    }

    fn scene(&self) -> Scene {
        let sc = self.scale();
        let at = |x: f32, y: f32, w: f32, h: f32| self.on_screen(x * sc, y * sc, w * sc, h * sc);
        let field = self.rows[0];
        let mut plates = vec![Plate { place: self.on_screen(field.x, field.y, field.w, field.h), corner: Plate::SMALL, field: true, focus: self.caret.is_some() }];
        if self.searching() {
            let (first, last) = (self.rows[1], self.rows[self.rows.len() - 1]);
            plates.push(self.plate((first.x, first.y, first.x + first.w, last.y + last.h), Plate::LARGE));
        } else {
            if let Some(b) = self.block() {
                let t = (TANK * sc).round();
                plates.push(self.plate((b.left + t, b.top + t, b.right - t, b.bottom), Plate::LARGE));
            }
            plates.extend((0..self.rows.len()).filter(|&i| matches!(self.rows[i].kind, RowKind::AllPrograms | RowKind::Power)).map(|i| self.plate_of(i)));
        }
        let caption = |(kind, text): (RowKind, &str)| {
            let r = self.rows.iter().find(|r| r.kind == kind)?;
            let h = layout::CAPTION * sc;
            Some(Words { place: self.on_screen(r.x + 9.0 * sc, r.y - h, r.w - 18.0 * sc, h), text: text.into() })
        };
        let q = self.search.text();
        Scene {
            place: self.on_screen(0.0, 0.0, self.size.0 as f32, self.size.1 as f32),
            scale: sc,
            text: sc,
            title: Words { place: self.on_screen(66.0 * sc, 12.0 * sc, self.size.0 as f32 - 78.0 * sc, 40.0 * sc), text: self.name.clone() },
            avatar: Some((at(12.0, 12.0, 40.0, 40.0), self.portrait.clone())),
            plates,
            rows: (0..self.rows.len()).map(|i| self.row(i)).collect(),
            captions: [(RowKind::PinnedProgram(0), s::PINNED.get()), (RowKind::Frequent(0), s::RECENT.get())].into_iter().filter_map(caption).collect(),
            rules: self.gaps().map(|(r, y)| self.on_screen(r.x + 8.0 * sc, y.floor(), r.w - 16.0 * sc, sc.floor())).collect(),
            search: Some(Search {
                place: self.on_screen(field.x + 14.0 * sc, field.y, field.w - 28.0 * sc, field.h),
                text: if q.is_empty() { s::SEARCH_PLACEHOLDER.get() } else { q }.into(),
                hint: q.is_empty(),
                caret: self.caret == Some(true),
                selected: self.search.selected(),
            }),
            held: self.moving(),
            zone: self.zone().map(|(r, bright)| Zone { place: self.on_screen(r.x, r.y, r.w, r.h), text: s::PIN_ZONE.get().into(), bright }),
        }
    }

    /// The picture of the user, or a square in the colour of Windows.
    pub(super) fn portrait(avatar: Option<&windows::Win32::Graphics::Imaging::IWICBitmap>, accent: D2D1_COLOR_F) -> Arc<Icon> {
        let picture = || {
            let b = avatar?;
            let (mut w, mut h) = (0, 0);
            // SAFETY: valid out pointers, and a buffer of the size of the picture.
            unsafe {
                b.GetSize(&mut w, &mut h).ok()?;
                let size = w.min(h);
                let mut px = vec![0u8; (size * size * 4) as usize];
                let part = windows::Win32::Graphics::Imaging::WICRect { X: ((w - size) / 2) as i32, Y: ((h - size) / 2) as i32, Width: size as i32, Height: size as i32 };
                b.CopyPixels(&part, size * 4, &mut px).ok()?;
                Some(Icon { size, px: px.as_chunks().0.iter().map(|&p| u32::from_le_bytes(p)).collect() })
            }
        };
        let ch = |v: f32| (v * 255.0).round() as u32;
        Arc::new(picture().unwrap_or(Icon { size: 1, px: vec![0xFF00_0000 | ch(accent.r) << 16 | ch(accent.g) << 8 | ch(accent.b)] }))
    }
}
