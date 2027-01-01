//! The lists in the look "BBS 90s": black, square and opaque, of whole pixels in the colours of `bbs.rs`.

use super::*;

/// Fills a box on the canvas.
fn fill(cv: &Canvas, r: D2D_RECT_F, c: &D2D1_COLOR_F) {
    // SAFETY: drawing calls between BeginDraw and EndDraw.
    unsafe {
        cv.brush.SetColor(c);
        cv.target.FillRectangle(&r, &cv.brush);
    }
}

impl Look {
    /// The lines around a list; `part` of its window is on the canvas. The blue of the panel's row goes on through them. A list at the
    /// edge of another one has none there: the line of that one is enough.
    pub(super) fn lines(&self, cv: &Canvas, win: &Win, part: RECT) {
        let (at, p) = (win.at, self.pen());
        let (w, h) = (at.right - at.left, at.bottom - at.top);
        let put = |x: i32, from: i32, to: i32, wide: i32, c| {
            let (left, top) = ((x - part.left) as f32, (from - part.top) as f32);
            fill(cv, D2D_RECT_F { left, top, right: left + wide as f32, bottom: top + (to - from) as f32 }, c);
        };
        put(0, 0, p, w, &bbs::LINE);
        put(0, h - p, h, w, &bbs::LINE);
        for (x, left) in [(0, false), (w - p, true)] {
            let joint = win.joint.as_ref().filter(|j| j.left == left).map(|j| (j.row.top - at.top, j.row.bottom - at.top));
            let parent = joint.and_then(|_| self.wins.iter().find(|o| self.children(o).any(|(list, _)| list == at)));
            // Where it is higher than the other list its line reaches that one's upper and lower line.
            let beside = parent.map(|o| (o.at.top - at.top + p, o.at.bottom - at.top - p));
            for (from, to) in pieces(0, h, &[joint, beside].into_iter().flatten().collect::<Vec<_>>()) {
                put(x, from, to, p, &bbs::LINE);
            }
            if let (Some((from, to)), None) = (joint, parent) {
                put(x, from, to, p, &bbs::LIT);
            }
        }
    }

    pub(super) fn draw_bbs(&self, dis: &DRAWITEMSTRUCT, row: &Row, cv: &Canvas) -> Result<()> {
        let (r, it, sc) = (dis.rcItem, &row.item, self.scale);
        let px = |v: f32| (v * sc).round();
        // The rest of a power row lies outside its window, see `on_menu_window`.
        let fw = self.power.as_ref().map_or(r.right - r.left, |p| p.at.right - p.at.left) as f32;
        let fh = (r.bottom - r.top) as f32;
        let across = |left: f32, right: f32| D2D_RECT_F { left, top: 0.0, right, bottom: fh };
        let open = self.wins.iter().filter_map(|w| w.joint.as_ref()?.from).any(|n| n == dis.itemData - 1);
        let lit = open || dis.itemState.0 & ODS_SELECTED.0 != 0;
        let (ground, on) = match it.power {
            // Its rows stand in the order of these colours.
            Some(PowerRow::Action(..)) => bbs::POWER.get(row.pos as usize).copied(),
            // The grey of an unavailable row has 3.8:1 on blue.
            _ => it.grayed.then_some((bbs::LIT, bbs::TEXT)),
        }
        .unwrap_or((bbs::LIT, bbs::LIT_TEXT));
        let colour = |rest: D2D1_COLOR_F| if lit { on } else if it.grayed { bbs::OFF } else { rest };
        // In a box from `left` to `right`, its lower edge moved by `down`.
        let picture = |glyph: &str, (left, right): (f32, f32), down: f32, scale: f32, rest: D2D1_COLOR_F| {
            bbs::picture(glyph, D2D_RECT_F { bottom: fh + down, ..across(left, right) }, scale).into_iter().for_each(|b| fill(cv, b, &colour(rest)));
        };
        let sign = |glyph: &str, left: f32| picture(glyph, (left, left + px(16.0)), 0.0, sc, bbs::WHITE);
        // As in the panel: it is an odd number of dots high, and the half pixel over goes to the top.
        let arrow = |glyph: &str, left: f32, right: f32, scale: f32, rest: D2D1_COLOR_F| picture(glyph, (left, right), 1.0, scale, rest);
        // SAFETY: the DC and rectangle the menu gave us for this item; our own canvas.
        unsafe {
            let t = &cv.target;
            t.BeginDraw();
            t.Clear(Some(&bbs::BACK));
            if let Some(win) = self.wins.iter().find(|w| w.menu == row.menu) {
                self.lines(cv, win, r);
            }
            if it.separator {
                let p = self.pen() as f32;
                let top = ((fh - p) / 2.0).floor();
                fill(cv, D2D_RECT_F { left: 0.0, top, right: fw, bottom: top + p }, &bbs::LINE);
            }
            if lit {
                // Over the lines too.
                fill(cv, across(0.0, fw), &ground);
            }
            if let (Some(PowerRow::Button), Some(p)) = (it.power, &self.power) {
                // Where the panel draws them, in a wider list as well.
                let (x, end) = (fw - p.button_w as f32 + px(8.0), fw - px(8.0));
                let (letter, tip) = (bbs::size(sc).px, end - 9.0 * bbs::fine_dot(sc));
                let text = bbs::button_text(x + px(28.0), tip, self.layout(s::POWER.get(), &p.font).map_or(0.0, |l| l.1), px(4.0));
                sign("\u{E7E8}", x);
                arrow("\u{E70E}", tip, end, sc, bbs::WHITE);
                let label = bbs::layout(&self.dw, &p.font, s::POWER.get(), (tip - text).max(0.0), 2.0 * letter)?;
                cv.brush.SetColor(&colour(bbs::WHITE));
                t.DrawTextLayout(Vector2 { x: text, y: (fh / 2.0 - letter).round() }, &label, &cv.brush, D2D1_DRAW_TEXT_OPTIONS_NONE);
            } else {
                let (left, around) = self.insets(it);
                let note = row.note.as_ref().map_or(0.0, |n| n.1);
                row.text.SetMaxWidth((fw - around - note).floor().max(1.0))?;
                row.text.SetMaxHeight(fh)?;
                cv.brush.SetColor(&colour(bbs::TEXT));
                t.DrawTextLayout(Vector2 { x: left.round(), y: 0.0 }, &row.text, &cv.brush, D2D1_DRAW_TEXT_OPTIONS_CLIP);
            }
            if let Some((text, room)) = &row.note {
                text.SetMaxHeight(fh)?;
                cv.brush.SetColor(&colour(bbs::SUB));
                t.DrawTextLayout(Vector2 { x: fw - px(12.0) - (room - NOTE_GAP * sc).round(), y: 0.0 }, text, &cv.brush, D2D1_DRAW_TEXT_OPTIONS_CLIP);
            }
            match (it.power, it.glyph) {
                (Some(PowerRow::Action(glyph, _)), _) => sign(glyph, px(8.0)),
                (_, Some(glyph)) => sign(glyph, px(12.0)),
                _ => {}
            }
            // Arrows and marks grow with the text.
            let end = fw - px(12.0);
            if row.popup.is_some() {
                let dot = bbs::fine_dot(self.text_scale);
                arrow("\u{E76C}", end - 6.0 * dot, end - dot, self.text_scale, bbs::CAPTION);
            }
            if dis.itemState.0 & ODS_CHECKED.0 != 0 {
                picture("\u{E73E}", (end - 16.0 * self.text_scale, end), 0.0, self.text_scale, bbs::WHITE);
            }
            cv.finish()?;
            if let Some(icon) = it.icon.as_ref().and_then(icons::cached) {
                let (icon, w) = light::pixels(icon);
                let top = (fh as usize).saturating_sub(icon.len() / w.max(1)) / 2;
                let canvas = std::slice::from_raw_parts_mut(cv.bits, (cv.w * cv.h) as usize);
                for (n, dot) in bbs::dotted(&icon, w, sc).into_iter().enumerate().filter(|d| d.1 != 0) {
                    if let Some(to) = canvas.get_mut((top + n / w) * cv.w as usize + px(12.0) as usize + n % w) {
                        *to = dot;
                    }
                }
            }
            Self::put(cv, dis.hDC, r)?;
            // The menu draws its own submenu arrow after us; keep it off this item.
            let _ = ExcludeClipRect(dis.hDC, r.left, r.top, r.right, r.bottom);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Look as Choice;
    use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
    use windows::Win32::UI::Controls::ODS_FLAGS;

    /// Runs a test with the menus in this look, at a scaling and a text size of Windows.
    fn dressed(scale: f32, text: f32, test: impl FnOnce()) {
        // SAFETY: COM for this thread only.
        let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        light::choose(Choice::Bbs);
        // In a contrast theme there is no such look.
        if in_bbs() {
            let _dressed = dress(POINT::default()).unwrap();
            with(|l| {
                (l.scale, l.text_scale) = (scale, scale * text);
                l.font = font(&l.dw, l.text_scale).ok()?;
                l.small = l.font.clone();
                Some(())
            })
            .unwrap();
            test();
        }
        light::choose(Choice::Light);
    }

    fn list(items: Vec<Item>) -> HMENU {
        // SAFETY: a creation call; the menu goes with the process.
        let menu = unsafe { CreatePopupMenu() }.unwrap();
        for item in items {
            assert!(add(menu, 1, None, item));
        }
        menu
    }

    fn place(menu: HMENU, at: RECT, joint: Option<Joint>) {
        with(|l| {
            l.wins.push(Win { hwnd: HWND::default(), menu, at, joint, sheet: None, hangs: None, born: Instant::now(), guarded: false });
            Some(())
        });
    }

    /// The lines of a list, its rows drawn one after the other as Windows asks for them.
    fn painted(menu: HMENU, hot: Option<usize>) -> Vec<Vec<u32>> {
        let (at, rows) = with(|l| {
            let rows: Vec<(usize, bool)> = l.rows.iter().enumerate().filter(|(_, r)| r.menu == menu).map(|(n, r)| (n + 1, r.item.checked)).collect();
            Some((l.wins.iter().find(|w| w.menu == menu)?.at, rows))
        })
        .unwrap();
        let (w, h) = (at.right - at.left, at.bottom - at.top);
        let (dib, bits) = bitmap(w, h).unwrap();
        // SAFETY: GDI objects of this test, and the pixels of its bitmap.
        unsafe {
            let dc = CreateCompatibleDC(None);
            SelectObject(dc, dib.into());
            let mut top = 0;
            for (n, (id, checked)) in rows.into_iter().enumerate() {
                let mut m = MEASUREITEMSTRUCT { itemData: id, ..Default::default() };
                measure(&mut m).unwrap();
                let bottom = top + m.itemHeight as i32;
                let state = if hot == Some(n) { ODS_SELECTED.0 } else { 0 } | if checked { ODS_CHECKED.0 } else { 0 };
                let dis = DRAWITEMSTRUCT { itemData: id, itemState: ODS_FLAGS(state), hDC: dc, rcItem: RECT { left: 0, top, right: w, bottom }, ..Default::default() };
                with(|l| l.draw(&dis).ok()).unwrap();
                top = bottom;
            }
            assert_eq!(top, h);
            let _ = GdiFlush();
            let px = std::slice::from_raw_parts(bits, (w * h) as usize).chunks(w as usize).map(|l| l.iter().map(|p| p & 0xFF_FFFF).collect()).collect();
            let _ = DeleteDC(dc);
            let _ = DeleteObject(dib.into());
            px
        }
    }

    const BLACK: u32 = 0;
    const BLUE: u32 = 0x0000AA;
    const LINE: u32 = 0x00AAAA;

    #[test]
    fn a_row_and_its_list_are_one_shape_and_two_lists_have_one_line() {
        for (scale, on_left) in [(1, false), (1, true), (2, false), (2, true)] {
            dressed(scale as f32, 1.0, || {
                // Written for 100%, and for lists on the right.
                let at = |left: i32, top: i32, right: i32, bottom: i32| {
                    let (left, right) = if on_left { (1000 - right, 1000 - left) } else { (left, right) };
                    RECT { left: left * scale, top: top * scale, right: right * scale, bottom: bottom * scale }
                };
                let empty = |n: usize| list((0..n).map(|_| Item::default()).collect());
                let (first, second, inner) = (empty(4), empty(5), empty(2));
                place(first, at(100, 16, 300, 144), Some(Joint { edge: 0, left: on_left, row: at(0, 104, 100, 144), from: None }));
                // From the second row of the first one, and lower than that one.
                place(second, at(300, 48, 500, 208), Some(Joint { edge: 0, left: on_left, row: at(100, 48, 300, 80), from: Some(1) }));
                // From a column in the middle: it lies over the next one.
                place(inner, at(200, 16, 260, 80), Some(Joint { edge: 0, left: on_left, row: at(100, 16, 200, 48), from: Some(0) }));
                // The colours at the side of the row, or at the other one, from the top down.
                let side = |px: &[Vec<u32>], near: bool| -> Vec<(u32, i32)> {
                    let x = if near == on_left { px[0].len() - 1 } else { 0 };
                    px.chunk_by(|a, b| a[x] == b[x]).map(|l| (l[0][x], l.len() as i32)).collect()
                };
                let s = |runs: &[(u32, i32)]| runs.iter().map(|&(c, n)| (c, n * scale)).collect::<Vec<_>>();
                let a = painted(first, None);
                assert_eq!(side(&a, true), s(&[(BLUE, 64), (LINE, 24), (BLUE, 40)]));
                assert_eq!(side(&a, false), s(&[(BLUE, 64), (LINE, 64)]));
                // No line beside that of the first list, which ends 96 px down.
                let b = painted(second, None);
                assert_eq!(side(&b, true), s(&[(LINE, 1), (BLACK, 94), (LINE, 65)]));
                assert_eq!(side(&b, false), s(&[(LINE, 160)]));
                assert_eq!(side(&painted(inner, None), true), s(&[(BLUE, 32), (LINE, 32)]));
                // A lit row reaches the last pixel on all sides.
                let lit = painted(second, Some(0));
                assert!(lit[..32 * scale as usize].iter().flatten().all(|&p| p == BLUE) && lit[32 * scale as usize][100] == BLACK);
            });
        }
    }

    #[test]
    fn the_power_list_gets_wider_and_its_button_does_not_move() {
        dressed(1.75, 1.0, || {
            let action = |label: &str| Item { label: label.into(), power: Some(PowerRow::Action("\u{E7E8}", bbs::POWER[0].0)), ..Default::default() };
            let items = || vec![action("Выключить"), action("Перезагрузить"), action("Выйти"), Item { power: Some(PowerRow::Button), ..Default::default() }];
            // SAFETY: a plain query.
            let size = || with(|l| Some(unsafe { l.font.GetFontSize() })).unwrap();
            // Else it is Consolas, which is narrower.
            let dos = size() == 24.0;
            // 147 x 32 at 100%.
            on_button(D2D_RECT_F { left: 700.0, top: 900.0, right: 957.0, bottom: 956.0 }, &items());
            let menu = list(items());
            let at = with(|l| Some(l.power.as_ref()?.at)).unwrap();
            assert_eq!((at.right, at.bottom, at.top), (957, 956, 900 - 3 * 63));
            // 13 letters of 16 px, 63 before and 12.25 after them.
            assert!(!dos || (at.right - at.left, size()) == (284, 24.0), "{at:?}");
            place(menu, at, None);
            for (n, (ground, text)) in [(0xAA0000, 0xFFFFFF), (0x00AA00, 0x000000), (0xAA5500, 0xFFFFFF)].into_iter().enumerate() {
                let px = painted(menu, Some(n));
                let row = &px[n * 63..(n + 1) * 63];
                assert!(row.iter().flatten().all(|p| [ground, text].contains(p)) && row.iter().flatten().any(|&p| p == text), "{n}");
                // The picture of the button: 14 px from its edge, and 2 more to the middle of 28 px; dots of 3 px.
                let button = &px[3 * 63..];
                let first = (3..at.right - at.left).find(|&x| button[2..54].iter().any(|l| l[x as usize] == 0xFFFFFF));
                assert_eq!(first.map(|x| at.left + x), Some(700 + 16));
                // No line above it.
                assert_eq!(px[3 * 63][100], BLACK);
            }
        });
    }

    #[test]
    fn every_pixel_has_a_colour_of_the_look_at_every_scaling() {
        const COLOURS: [u32; 17] = [
            0x000000, 0x0000AA, 0x00AA00, 0x00AAAA, 0xAA0000, 0xAA00AA, 0xAA5500, 0xAAAAAA, 0x555555, 0x5555FF, 0x55FF55, 0x55FFFF, 0xFF5555, 0xFF55FF, 0xFFFF55, 0xFFFFFF, 0x8A8A8A,
        ];
        for (percent, text) in [(100, 1.0), (110, 1.0), (125, 1.0), (150, 1.0), (175, 1.0), (200, 1.0), (225, 1.0), (250, 1.0), (100, 1.5), (100, 2.25)] {
            let scale = percent as f32 / 100.0;
            dressed(scale, text, || {
                let side = (20.0 * scale) as i32;
                let key = (format!("test {percent} {text}"), side as u32);
                let (icon, bits) = bitmap(side, side).unwrap();
                // SAFETY: the pixels of the bitmap, which the cache takes over in the form the worker sends it.
                unsafe {
                    let px = std::slice::from_raw_parts_mut(bits, (side * side) as usize);
                    px.iter_mut().zip(0..).for_each(|(p, n)| *p = 0xFF00_0000 | (n * 0x01_0305));
                    icons::on_result(LPARAM(Box::into_raw(Box::new((key.clone(), icon.0 as isize))) as isize));
                }
                let label = "Очень длинное имя – “ł” 微信 😀.txt".to_string();
                let menu = list(vec![
                    Item { label: label.clone(), icon: Some(key.clone()), ..Default::default() },
                    Item { label: label.clone(), icon: Some(key), note: "Документы".into(), ..Default::default() },
                    Item { separator: true, ..Default::default() },
                    Item { label: label.clone(), glyph: Some("\u{E790}"), checked: true, ..Default::default() },
                    Item { label, glyph: Some("\u{E74A}"), grayed: true, ..Default::default() },
                ]);
                with(|l| {
                    // The first one opens a list.
                    l.rows[0].popup = Some(menu);
                    Some(())
                });
                let high = |px: f32| (px * scale * text).round() as i32;
                let h = 2 * high(32.0) + (9.0 * scale).round() as i32 + 2 * high(36.0);
                // Too narrow for the text.
                place(menu, RECT { left: 0, top: 0, right: (260.0 * scale) as i32, bottom: h }, None);
                for hot in [None, Some(0), Some(1), Some(3), Some(4)] {
                    let other = painted(menu, hot).into_iter().flatten().find(|p| !COLOURS.contains(p));
                    assert_eq!(other, None, "{percent}% {text} {hot:?}");
                }
            });
        }
    }

    #[test]
    fn what_follows_a_letter_of_another_font_stays_on_whole_pixels() {
        dressed(1.0, 1.0, || {
            let menu = list(vec![Item { label: "Lł微😀L".into(), ..Default::default() }]);
            place(menu, RECT { left: 0, top: 0, right: 200, bottom: 32 }, None);
            let w = with(|l| Some(l.rows[0].width)).unwrap();
            assert_eq!(w.fract(), 0.0, "{w}");
            let px = painted(menu, None);
            // A letter is 8 px wide, the text begins at 12.
            let letter = |x: usize| px[2..30].iter().map(|l| l[x..x + 8].to_vec()).collect::<Vec<_>>();
            let first = letter(12);
            assert!(first.iter().flatten().any(|&p| p == 0xAAAAAA));
            assert_eq!(letter(12 + w as usize - 8), first);
        });
    }

    #[test]
    fn large_text_takes_a_whole_size_at_which_every_column_is_on_the_screen() {
        dressed(1.0, 1.0, || {
            let fits = |names: usize| fitting(&vec![160.0; names], 1.5, 1.0, (1920.0, 1030.0));
            // 16 letters of 10 px. 150 names in rows of 48 px need eight columns of 250 px, in rows of 46 px seven.
            assert!((fits(150) - 1.45).abs() < 0.01, "{}", fits(150));
            // 218 need nine columns down to 115%. With letters of 8 px, which begin below 125%, these take 1962 px, eight 1744 px.
            assert!((fits(218) - 1.1).abs() < 0.01, "{}", fits(218));
        });
    }

    #[test]
    fn simple_menus_and_the_other_looks_have_nothing_of_it() {
        // SAFETY: a creation call.
        let dw: IDWriteFactory = unsafe { DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED) }.unwrap();
        let family = || {
            let mut name = [0u16; 64];
            // SAFETY: a buffer whose length the call gets.
            unsafe { font(&dw, 1.0).unwrap().GetFontFamilyName(&mut name) }.unwrap();
            crate::win::from_utf16z(&name)
        };
        dressed(1.0, 1.0, || {
            assert!(!family().starts_with("Segoe") && icon_px(192) == 40);
            set_simple(true);
            assert_eq!((family().as_str(), icon_px(192)), ("Segoe UI Variable Small", 32));
            set_simple(false);
            light::choose(Choice::Frosted);
            assert_eq!((family().as_str(), icon_px(192)), ("Segoe UI Variable Text", 32));
        });
    }
}
