//! D2 panel row geometry, height formula and keyboard navigation.

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Place {
    Explorer,
    RecycleBin,
    /// The user's default browser / text editor, shown only when resolved.
    Browser,
    Editor,
    Terminal,
    /// Snipping Tool, shown only when installed.
    Screenshot,
    Settings,
    Run,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum RowKind {
    Search,
    PinnedProgram(usize),
    Frequent(usize),
    AllPrograms,
    /// The recent files, above the folders.
    Recent,
    PinnedFolder(usize),
    Place(Place),
    /// Footer buttons; Power opens the shutdown menu.
    Lock,
    Sleep,
    Power,
    /// Search mode: the n-th result, and the trailing "search in Explorer" row.
    Result(usize),
    Explorer,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Row {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub kind: RowKind,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Counts {
    pub pinned_programs: usize,
    pub frequent: usize,
    pub pinned_folders: usize,
    pub browser: bool,
    pub editor: bool,
    pub screenshot: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Nav {
    Up,
    Down,
    Left,
    Right,
}

/// XP proportions: the menu is 0.8 as wide as it is tall; the left column takes 55% of the width.
const ASPECT: f32 = 0.8;
const LEFT_SHARE: f32 = 0.55;
/// One metric grid (design review 2026-12-21): outer margin, gap between blocks, row inset in the right block.
const M: f32 = 12.0;
const G: f32 = 8.0;
pub const I: f32 = 4.0;
/// Search field top: under the 40 px avatar at the margin, plus a gap.
const SEARCH_Y: f32 = M + 40.0 + G;
const SEARCH_H: f32 = 36.0;
/// Columns start one gap under the search field.
const TOP: f32 = SEARCH_Y + SEARCH_H + G;
const LEFT_ROW: f32 = 40.0;
const RIGHT_ROW: f32 = 32.0;
/// Two-line right rows (Browser, Editor): role and program name.
const RIGHT_ROW2: f32 = 44.0;
/// The power button's height; the footer is a gap, the button and the margin.
const POWER_H: f32 = 32.0;
const FOOTER: f32 = G + POWER_H + M;
const SEP: f32 = 9.0;
/// Section caption band above the pinned and the recent programs.
pub const CAPTION: f32 = 24.0;
const RESULT_ROW: f32 = 36.0;
/// The lowest menu (px at 96 DPI) that still shows the five standard folders and every right-column row.
pub const MIN_H: f32 = 654.0;

/// In the look "Aquarium" the rows lie in raised plates, with this much room on every side.
pub const TANK: f32 = 4.0;

/// From px at 96 DPI to whole pixels: icons and rims are sharp there only, and a list has to meet its row exactly.
fn row(s: f32, x: f32, y: f32, w: f32, h: f32, kind: RowKind) -> Row {
    let (left, top) = ((x * s).round(), (y * s).round());
    Row { x: left, y: top, w: ((x + w) * s).round() - left, h: ((y + h) * s).round() - top, kind }
}

/// The D2 menu at a fixed height `h` (window px; the caller picks it from the screen, as XP did).
/// The left column has a fixed number of cells: pinned programs take them from the top and
/// frequent programs fill what is left above "All programs". Row rects are the drawn rects.
pub fn layout(c: &Counts, scale: f32, h: f32) -> (f32, f32, Vec<Row>) {
    build(c, scale, h, 0.0)
}

/// The same for the look "Aquarium", which needs `TANK` more above and below its lowest rows.
pub fn aquarium(c: &Counts, scale: f32, h: f32) -> (f32, f32, Vec<Row>) {
    build(c, scale, h, TANK)
}

/// `t`: the room between the rows and their plates.
fn build(c: &Counts, scale: f32, h: f32, t: f32) -> (f32, f32, Vec<Row>) {
    let s = scale;
    let w = (h / s * ASPECT).round();
    let left_w = ((w - 2.0 * M - G) * LEFT_SHARE).round();
    let right_x = M + left_w + G;
    let right_w = w - M - right_x;
    let bottom = h / s - FOOTER - t;
    let all_programs = bottom - t - LEFT_ROW;
    let n_p = c.pinned_programs as f32;
    let fits = |n_f: usize| {
        let captions = (c.pinned_programs > 0) as u8 + (n_f > 0) as u8;
        TOP + captions as f32 * CAPTION + (n_p + n_f as f32) * LEFT_ROW <= all_programs - t
    };
    let n_f = (0..=c.frequent).rev().find(|&n| fits(n)).unwrap_or(0);
    let row = |x, y, w, rh, kind| row(s, x, y, w, rh, kind);
    let mut rows = Vec::with_capacity(c.pinned_programs + n_f + c.pinned_folders + 12);
    rows.push(row(M, SEARCH_Y, w - 2.0 * M, SEARCH_H, RowKind::Search));
    // shortcut: more pins than cells overflow under "All programs" (hit-testing prefers it); fine for a handful of pins.
    let mut y = if c.pinned_programs > 0 { TOP + CAPTION } else { TOP };
    for i in 0..c.pinned_programs {
        rows.push(row(M + t, y, left_w - 2.0 * t, LEFT_ROW, RowKind::PinnedProgram(i)));
        y += LEFT_ROW;
    }
    y += CAPTION;
    for i in 0..n_f {
        rows.push(row(M + t, y, left_w - 2.0 * t, LEFT_ROW, RowKind::Frequent(i)));
        y += LEFT_ROW;
    }
    rows.push(row(M + t, all_programs, left_w - 2.0 * t, LEFT_ROW, RowKind::AllPrograms));
    // Right rows sit inside the right block (right_x..w-M, TOP..bottom), inset I.
    let (rx, rw) = (right_x + I, right_w - 2.0 * I);
    // Places first, then the user's default programs, then system items (XP order).
    let right = [
        (Place::Explorer, true, RIGHT_ROW, false),
        (Place::RecycleBin, true, RIGHT_ROW, true),
        (Place::Browser, c.browser, RIGHT_ROW2, !c.editor),
        (Place::Editor, c.editor, RIGHT_ROW2, true),
        (Place::Settings, true, RIGHT_ROW, false),
        (Place::Terminal, true, RIGHT_ROW, false),
        (Place::Screenshot, c.screenshot, RIGHT_ROW, false),
        (Place::Run, true, RIGHT_ROW, false),
    ];
    // shortcut: on a low screen the last pinned folders are left out, never a system row; scroll if it matters.
    let places: f32 = right.iter().filter(|r| r.1).map(|r| r.2 + if r.3 { SEP } else { 0.0 }).sum();
    let room = bottom - TOP - 2.0 * I - places;
    let mut y = TOP + I;
    // On the very lowest screens it gives way too; alone it may use up the inset at the bottom.
    if room + I >= RIGHT_ROW {
        rows.push(row(rx, y, rw, RIGHT_ROW, RowKind::Recent));
        y += RIGHT_ROW;
    }
    for i in 0..c.pinned_folders.min(((room / RIGHT_ROW).max(0.0) as usize).saturating_sub(1)) {
        rows.push(row(rx, y, rw, RIGHT_ROW, RowKind::PinnedFolder(i)));
        y += RIGHT_ROW;
    }
    for (p, shown, rh, sep_after) in right {
        if !shown {
            continue;
        }
        rows.push(row(rx, y, rw, rh, RowKind::Place(p)));
        y += rh;
        if sep_after {
            y += SEP;
        }
    }
    // Two square buttons, then the shutdown button takes the rest.
    let fy = h / s - M - POWER_H;
    let (left, step) = (right_x + t, POWER_H + G - t);
    rows.push(row(left, fy, POWER_H, POWER_H, RowKind::Lock));
    rows.push(row(left + step, fy, POWER_H, POWER_H, RowKind::Sleep));
    rows.push(row(left + 2.0 * step, fy, right_w - 2.0 * t - 2.0 * step, POWER_H, RowKind::Power));
    (w * s, h, rows)
}

/// From where to where a row reaches while its list is open. In the right column it goes on to the rim of the right block: the list
/// covers that line, `pen` px wide, with its own.
pub fn opened(r: &Row, scale: f32, pen: f32) -> (f32, f32) {
    let i = if matches!(r.kind, RowKind::Recent | RowKind::PinnedFolder(_)) { (I * scale).round() - pen } else { 0.0 };
    (r.x - i, r.x + r.w + i)
}

/// Search mode: the search box, `n` result rows (`t` px at 96 DPI inside their plate) and the Explorer row, between the margins, at the menu's own size.
pub fn search_layout(n: usize, scale: f32, w: f32, h: f32, t: f32) -> (f32, f32, Vec<Row>) {
    let s = scale;
    let row = |t, y, rh, kind| row(s, M + t, y, w / s - 2.0 * (M + t), rh, kind);
    let mut rows = vec![row(0.0, SEARCH_Y, SEARCH_H, RowKind::Search)];
    rows.extend((0..n).map(|i| row(t, TOP + t + i as f32 * RESULT_ROW, RESULT_ROW, RowKind::Result(i))));
    rows.push(row(t, TOP + t + n as f32 * RESULT_ROW, RESULT_ROW, RowKind::Explorer));
    (w, h, rows)
}

/// The row under (x, y) in window pixels. Searched from the end, so the fixed rows
/// (All programs, Power) win over middle-band rows that overflow beneath them.
pub fn hit(rows: &[Row], x: f32, y: f32) -> Option<usize> {
    rows.iter()
        .rposition(|r| x >= r.x && x < r.x + r.w && y >= r.y && y < r.y + r.h)
}

#[derive(PartialEq)]
enum Col {
    Left,
    Right,
    Full,
}

fn col(k: RowKind) -> Col {
    match k {
        RowKind::PinnedProgram(_) | RowKind::Frequent(_) | RowKind::AllPrograms => Col::Left,
        RowKind::Recent | RowKind::PinnedFolder(_) | RowKind::Place(_) => Col::Right,
        RowKind::Search | RowKind::Lock | RowKind::Sleep | RowKind::Power | RowKind::Result(_) | RowKind::Explorer => Col::Full,
    }
}

fn footer(k: RowKind) -> bool {
    matches!(k, RowKind::Lock | RowKind::Sleep | RowKind::Power)
}

/// Panics if `current` is out of range.
pub fn navigate(rows: &[Row], current: usize, nav: Nav) -> usize {
    let cur = &rows[current];
    let cc = col(cur.kind);
    let cy = cur.y + cur.h / 2.0;
    let pick = |it: &mut dyn Iterator<Item = usize>, key: &dyn Fn(&Row) -> f32| {
        // strict `<` keeps the first (upper) row on ties
        let mut best: Option<(usize, f32)> = None;
        for i in it {
            let k = key(&rows[i]);
            if best.is_none_or(|(_, bk)| k < bk) {
                best = Some((i, k));
            }
        }
        best.map_or(current, |(i, _)| i)
    };
    match nav {
        // The footer buttons are neighbours in `rows`.
        Nav::Left | Nav::Right if footer(cur.kind) => {
            let next = if nav == Nav::Left { current.wrapping_sub(1) } else { current + 1 };
            if rows.get(next).is_some_and(|r| footer(r.kind)) { next } else { current }
        }
        Nav::Left | Nav::Right => {
            let want = match cc {
                Col::Left => Col::Right,
                Col::Right => Col::Left,
                Col::Full => return current,
            };
            // Left from the left column / Right from the right column: no target.
            if (nav == Nav::Left) != (want == Col::Left) {
                return current;
            }
            pick(
                &mut (0..rows.len()).filter(|&i| col(rows[i].kind) == want),
                &|r| (r.y + r.h / 2.0 - cy).abs(),
            )
        }
        Nav::Down => match cc {
            // Search sits above both columns: the first left row (stored before the right ones).
            Col::Full if cur.kind == RowKind::Search => {
                rows.iter().position(|r| col(r.kind) != Col::Full).unwrap_or(current)
            }
            Col::Full => current,
            _ => {
                // Rows are stored in visual order per column, even when clamped rows overflow.
                let near = (current + 1..rows.len())
                    .find(|&i| col(rows[i].kind) == cc)
                    .unwrap_or(current);
                if near != current {
                    near
                } else {
                    rows.iter()
                        .position(|r| r.kind == RowKind::Power)
                        .unwrap_or(current)
                }
            }
        },
        Nav::Up => match cc {
            Col::Full if footer(cur.kind) => pick(
                &mut (0..rows.len()).filter(|&i| col(rows[i].kind) != Col::Full),
                &|r| -r.y,
            ),
            Col::Full => current,
            _ => {
                let near = (0..current)
                    .rev()
                    .find(|&i| col(rows[i].kind) == cc)
                    .unwrap_or(current);
                if near != current {
                    near
                } else {
                    rows.iter()
                        .position(|r| r.kind == RowKind::Search)
                        .unwrap_or(current)
                }
            }
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn c(p: usize, f: usize, d: usize) -> Counts {
        Counts {
            pinned_programs: p,
            frequent: f,
            pinned_folders: d,
            browser: false,
            editor: false,
            screenshot: false,
        }
    }
    fn idx(rows: &[Row], k: RowKind) -> usize {
        rows.iter().position(|r| r.kind == k).unwrap()
    }

    #[test]
    fn xp_size_and_fixed_height() {
        let (w, h, rows) = layout(&c(2, 8, 2), 1.0, 670.0);
        assert_eq!((w, h), (536.0, 670.0));
        let r = |k| { let r = rows[idx(&rows, k)]; (r.x, r.y, r.w, r.h) };
        // Search spans both columns: margin 12 on each side.
        assert_eq!(r(RowKind::Search), (12.0, 60.0, 512.0, 36.0));
        assert_eq!(r(RowKind::PinnedProgram(0)), (12.0, 128.0, 277.0, 40.0));
        assert_eq!(r(RowKind::AllPrograms), (12.0, 670.0 - 92.0, 277.0, 40.0));
        // Right block 297..524, its rows inset 4; the footer buttons sit under it.
        assert_eq!(r(RowKind::Recent), (301.0, 108.0, 219.0, 32.0));
        assert_eq!(r(RowKind::PinnedFolder(0)), (301.0, 140.0, 219.0, 32.0));
        assert_eq!(r(RowKind::Lock), (297.0, 670.0 - 44.0, 32.0, 32.0));
        assert_eq!(r(RowKind::Power), (377.0, 670.0 - 44.0, 147.0, 32.0));
        // each section starts with its 24 px caption
        assert_eq!(r(RowKind::Frequent(0)).1, 128.0 + 80.0 + 24.0);
    }

    /// The sizes of the drawings of the look "Aquarium", as many rows as in the other looks at the lowest height.
    #[test]
    fn rows_of_the_aquarium_lie_in_their_plates() {
        let (w, h, rows) = aquarium(&c(3, 8, 6), 1.0, 669.0);
        assert_eq!((w, h), (535.0, 669.0));
        let r = |k| { let r = rows[idx(&rows, k)]; (r.x, r.y, r.w, r.h) };
        assert_eq!(r(RowKind::PinnedProgram(0)), (16.0, 128.0, 269.0, 40.0));
        assert_eq!(r(RowKind::AllPrograms), (16.0, 569.0, 269.0, 40.0));
        assert_eq!(r(RowKind::Recent), (301.0, 108.0, 218.0, 32.0));
        assert_eq!((r(RowKind::Lock), r(RowKind::Sleep), r(RowKind::Power)), ((301.0, 625.0, 32.0, 32.0), (337.0, 625.0, 32.0, 32.0), (373.0, 625.0, 146.0, 32.0)));
        assert_eq!(search_layout(3, 1.0, 535.0, 669.0, TANK).2[1], Row { x: 16.0, y: 108.0, w: 503.0, h: 36.0, kind: RowKind::Result(0) });
        let full = Counts { browser: true, editor: true, screenshot: true, ..c(3, 20, 5) };
        for s in [1.0, 1.25, 1.5, 1.75, 2.0] {
            let count = |rows: &[Row]| (n_frequent(rows), rows.iter().filter(|r| matches!(r.kind, RowKind::PinnedFolder(_))).count());
            let new = aquarium(&full, s, (MIN_H + TANK) * s).2;
            assert_eq!(count(&new), count(&layout(&full, s, MIN_H * s).2), "{s}");
            assert_eq!(count(&new), (7, 5));
        }
    }

    #[test]
    fn scale_150_percent() {
        let (w, h, rows) = layout(&c(2, 8, 2), 1.5, 1005.0);
        assert_eq!((w, h), (804.0, 1005.0));
        assert_eq!((rows[0].x, rows[0].y, rows[0].h, rows[1].h), (18.0, 90.0, 54.0, 60.0));
    }

    #[test]
    fn rows_lie_on_whole_pixels() {
        for (scale, h) in [(1.0, 671.0), (1.25, 836.0), (1.5, 1005.0), (1.75, 1171.0), (2.0, 1341.0)] {
            for r in layout(&c(2, 8, 5), scale, h).2 {
                assert!([r.x, r.y, r.w, r.h].iter().all(|v| v.fract() == 0.0), "{scale} {r:?}");
            }
        }
    }

    #[test]
    fn an_open_folder_reaches_the_rim_of_its_block() {
        for (scale, h) in [(1.0, 671.0), (1.25, 836.0), (1.5, 1005.0), (1.75, 1171.0), (2.0, 1341.0)] {
            let rows = layout(&c(2, 8, 5), scale, h).2;
            // The buttons under the block are as wide as the block; its rim is the outermost pixel.
            let (lock, power) = (rows[idx(&rows, RowKind::Lock)], rows[idx(&rows, RowKind::Power)]);
            let [recent, folder] = [RowKind::Recent, RowKind::PinnedFolder(0)].map(|k| rows[idx(&rows, k)]);
            for pen in [1.0, 2.0] {
                assert_eq!(opened(&recent, scale, pen), opened(&folder, scale, pen));
                assert_eq!(opened(&folder, scale, pen), (lock.x + pen, power.x + power.w - pen), "{scale}");
                assert_eq!(opened(&power, scale, pen), (power.x, power.x + power.w));
            }
        }
    }

    fn n_frequent(rows: &[Row]) -> usize {
        rows.iter().filter(|r| matches!(r.kind, RowKind::Frequent(_))).count()
    }

    #[test]
    fn pinning_takes_a_frequent_cell() {
        let nf = |p| n_frequent(&layout(&c(p, 20, 2), 1.0, 670.0).2);
        assert_eq!(nf(3), nf(4) + 1);
        assert_eq!(nf(4), nf(5) + 1);
        // never more than the model offers
        assert_eq!(n_frequent(&layout(&c(0, 3, 0), 1.0, 670.0).2), 3);
    }

    #[test]
    fn no_pinned_caption_when_pinned_empty() {
        let (_, _, rows) = layout(&c(0, 3, 0), 1.0, 670.0);
        assert_eq!(rows[idx(&rows, RowKind::Frequent(0))].y, 128.0);
        assert_eq!(rows[idx(&rows, RowKind::Place(Place::Explorer))].y, 140.0);
    }

    #[test]
    fn search_layout_keeps_menu_size() {
        let (w, h, rows) = search_layout(3, 1.0, 536.0, 670.0, 0.0);
        assert_eq!((w, h), (536.0, 670.0));
        assert_eq!(rows.len(), 5); // search, 3 results, Explorer
        assert_eq!(rows[4].kind, RowKind::Explorer);
        assert_eq!((rows[1].x, rows[1].y, rows[1].w), (12.0, 104.0, 512.0));
    }

    #[test]
    fn hit_returns_row_under_point() {
        let (_, _, rows) = layout(&c(2, 0, 1), 1.0, 2000.0);
        let p1 = idx(&rows, RowKind::PinnedProgram(1));
        let r = rows[p1];
        assert_eq!(hit(&rows, r.x + 10.0, r.y + r.h / 2.0), Some(p1));
        assert_eq!(hit(&rows, 100.0, 30.0), None); // header
    }

    #[test]
    fn nav_down_stops_at_last_left_row() {
        let (_, _, rows) = layout(&c(2, 2, 2), 1.0, 670.0);
        let ap = idx(&rows, RowKind::AllPrograms);
        // All programs is the last left row; Power is below both columns
        assert_eq!(rows[navigate(&rows, ap, Nav::Down)].kind, RowKind::Power);
        let pw = idx(&rows, RowKind::Power);
        assert_eq!(navigate(&rows, pw, Nav::Down), pw);
        let pl = idx(&rows, RowKind::Place(Place::Run));
        assert_eq!(rows[navigate(&rows, pl, Nav::Down)].kind, RowKind::Power);
        assert_eq!(
            rows[navigate(&rows, 0, Nav::Down)].kind,
            RowKind::PinnedProgram(0)
        );
        assert_eq!(navigate(&rows, 0, Nav::Up), 0);
    }

    #[test]
    fn low_screen_drops_folders_not_system_rows() {
        let folders = |h| layout(&Counts { browser: true, editor: true, screenshot: true, ..c(0, 0, 5) }, 1.0, h).2.iter().filter(|r| matches!(r.kind, RowKind::PinnedFolder(_))).count();
        assert_eq!((folders(MIN_H), folders(MIN_H - 1.0)), (5, 4));
        let (_, h, rows) = layout(&Counts { browser: true, editor: true, screenshot: true, ..c(0, 0, 5) }, 1.0, 468.0);
        let run = rows[idx(&rows, RowKind::Place(Place::Run))];
        assert!(run.y + run.h <= h - FOOTER);
        assert!(rows.iter().filter(|r| matches!(r.kind, RowKind::PinnedFolder(_))).count() < 5);
        // The recent files outlast the folders, but not the system rows.
        let shown = |h| layout(&Counts { browser: true, editor: true, screenshot: true, ..c(0, 0, 5) }, 1.0, h).2.iter().any(|r| r.kind == RowKind::Recent);
        assert_eq!((shown(490.0), shown(489.0)), (true, false));
    }

    #[test]
    fn footer_buttons_are_walked_sideways() {
        let (_, _, rows) = layout(&c(1, 1, 1), 1.0, 670.0);
        let [l, z, p] = [RowKind::Lock, RowKind::Sleep, RowKind::Power].map(|k| idx(&rows, k));
        assert_eq!(navigate(&rows, p, Nav::Left), z);
        assert_eq!(navigate(&rows, z, Nav::Left), l);
        assert_eq!(navigate(&rows, l, Nav::Left), l);
        assert_eq!(navigate(&rows, l, Nav::Right), z);
        assert_eq!(navigate(&rows, p, Nav::Right), p);
        assert_eq!(rows[navigate(&rows, l, Nav::Up)].kind, RowKind::AllPrograms);
    }

    #[test]
    fn nav_right_goes_to_nearest_row_in_right_column() {
        let (_, _, rows) = layout(&c(2, 2, 2), 1.0, 670.0);
        let f1 = idx(&rows, RowKind::Frequent(1));
        let to = navigate(&rows, f1, Nav::Right);
        let cy = rows[f1].y + rows[f1].h / 2.0;
        let best = rows
            .iter()
            .filter(|r| matches!(r.kind, RowKind::Recent | RowKind::PinnedFolder(_) | RowKind::Place(_)))
            .map(|r| (r.y + r.h / 2.0 - cy).abs())
            .fold(f32::MAX, f32::min);
        assert_eq!((rows[to].y + rows[to].h / 2.0 - cy).abs(), best);
        assert!(rows[to].x > 0.0);
        let back = navigate(&rows, to, Nav::Left);
        assert!(matches!(
            rows[back].kind,
            RowKind::PinnedProgram(_) | RowKind::Frequent(_) | RowKind::AllPrograms
        ));
        // Search has no sideways target
        assert_eq!(navigate(&rows, 0, Nav::Right), 0);
    }

    #[test]
    fn nav_walk_round_trip() {
        for (scale, max_h) in [(1.5, 1005.0), (1.0, 670.0)] {
            let (_, _, rows) = layout(&c(2, 8, 2), scale, max_h);
            let left = |k: RowKind| {
                matches!(
                    k,
                    RowKind::PinnedProgram(_) | RowKind::Frequent(_) | RowKind::AllPrograms
                )
            };
            let mut cur = 0;
            let mut visited = vec![];
            for _ in 0..rows.len() {
                if rows[cur].kind == RowKind::Power {
                    break;
                }
                cur = navigate(&rows, cur, Nav::Down);
                if left(rows[cur].kind) {
                    visited.push(rows[cur].kind);
                }
            }
            assert_eq!(rows[cur].kind, RowKind::Power);
            let mut want = vec![RowKind::PinnedProgram(0), RowKind::PinnedProgram(1)];
            want.extend(visited.iter().filter(|k| matches!(k, RowKind::Frequent(_))));
            want.push(RowKind::AllPrograms);
            assert_eq!(visited, want);
            assert_eq!(visited.len(), 2 + 8 + 1);
            for _ in 0..rows.len() {
                if cur == 0 {
                    break;
                }
                cur = navigate(&rows, cur, Nav::Up);
            }
            assert_eq!(rows[cur].kind, RowKind::Search);
            for i in 0..rows.len() {
                let k = rows[i].kind;
                if left(k) {
                    let t = rows[navigate(&rows, i, Nav::Right)].kind;
                    assert!(
                        matches!(t, RowKind::Recent | RowKind::PinnedFolder(_) | RowKind::Place(_)),
                        "{k:?} -> {t:?}"
                    );
                } else if matches!(k, RowKind::Recent | RowKind::PinnedFolder(_) | RowKind::Place(_)) {
                    assert!(left(rows[navigate(&rows, i, Nav::Left)].kind));
                }
            }
        }
    }

    fn right_kinds(rows: &[Row]) -> Vec<RowKind> {
        rows.iter().filter(|r| col(r.kind) == Col::Right).map(|r| r.kind).collect()
    }

    #[test]
    fn right_column_order_with_defaults() {
        let (_, _, rows) = layout(&Counts { browser: true, editor: true, screenshot: true, ..c(0, 0, 2) }, 1.0, 670.0);
        use Place::*;
        assert_eq!(
            right_kinds(&rows),
            [RowKind::Recent, RowKind::PinnedFolder(0), RowKind::PinnedFolder(1), RowKind::Place(Explorer), RowKind::Place(RecycleBin), RowKind::Place(Browser), RowKind::Place(Editor), RowKind::Place(Settings), RowKind::Place(Terminal), RowKind::Place(Screenshot), RowKind::Place(Run)]
        );
        let r = |p| rows[idx(&rows, RowKind::Place(p))];
        assert_eq!(r(Browser).y, r(RecycleBin).y + r(RecycleBin).h + SEP);
        assert_eq!(r(Settings).y, r(Editor).y + r(Editor).h + SEP);
        assert_eq!(r(Browser).h, 44.0);
    }

    #[test]
    fn right_column_without_defaults_has_one_separator() {
        let (_, _, rows) = layout(&c(0, 0, 2), 1.0, 670.0);
        let r = |p| rows[idx(&rows, RowKind::Place(p))];
        assert_eq!(r(Place::Settings).y, r(Place::RecycleBin).y + r(Place::RecycleBin).h + SEP);
        assert!(!rows.iter().any(|x| matches!(x.kind, RowKind::Place(Place::Browser | Place::Editor | Place::Screenshot))));
    }

    #[test]
    fn nav_crosses_two_line_rows() {
        let (_, _, rows) = layout(&Counts { browser: true, editor: true, ..c(2, 4, 2) }, 1.0, 670.0);
        let ex = idx(&rows, RowKind::Place(Place::RecycleBin));
        let br = navigate(&rows, ex, Nav::Down);
        assert_eq!(rows[br].kind, RowKind::Place(Place::Browser));
        assert!(col(rows[navigate(&rows, br, Nav::Left)].kind) == Col::Left);
    }
}
