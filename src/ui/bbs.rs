//! The look "BBS 90s", a bulletin board of the 1990s: its colours, the pixel font of DOS, line icons and program icons in dots.

use std::cell::OnceCell;
use std::collections::BTreeMap;
use std::mem::ManuallyDrop;
use std::path::Path;

use windows::Win32::Globalization::{MULTI_BYTE_TO_WIDE_CHAR_FLAGS, MultiByteToWideChar};
use windows::Win32::Graphics::Direct2D::Common::{D2D_RECT_F, D2D1_COLOR_F};
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::UI::Shell::FOLDERID_Fonts;
use windows::core::{Interface, PCWSTR, Result, w};

use super::light;
use crate::config::Look;
use crate::win::known_folder;

/// Is it this look? As `light::on`, as of the last `light::refresh`: never in a contrast theme.
pub fn on() -> bool {
    light::look() == Look::Bbs
}

/// The 16 colours of DOS.
const PALETTE: [u32; 16] = [
    0x000000, 0x0000AA, 0x00AA00, 0x00AAAA, 0xAA0000, 0xAA00AA, 0xAA5500, 0xAAAAAA, 0x555555, 0x5555FF, 0x55FF55, 0x55FFFF, 0xFF5555, 0xFF55FF, 0xFFFF55, 0xFFFFFF,
];

const fn rgb(c: u32) -> D2D1_COLOR_F {
    D2D1_COLOR_F { r: (c >> 16 & 0xFF) as f32 / 255.0, g: (c >> 8 & 0xFF) as f32 / 255.0, b: (c & 0xFF) as f32 / 255.0, a: 1.0 }
}

pub const BACK: D2D1_COLOR_F = rgb(0x000000);
pub const TEXT: D2D1_COLOR_F = rgb(0xAAAAAA);
/// Captions and the arrows of rows that are not lit.
pub const CAPTION: D2D1_COLOR_F = rgb(0x55FFFF);
/// Second lines and notes at the end of a row.
pub const SUB: D2D1_COLOR_F = rgb(0x00AAAA);
/// Unavailable. Not one of the 16: their grey has a contrast of 2.8.
pub const OFF: D2D1_COLOR_F = rgb(0x8A8A8A);
/// The row under the pointer, and selected text.
pub const LIT: D2D1_COLOR_F = rgb(0x0000AA);
pub const LIT_TEXT: D2D1_COLOR_F = rgb(0xFFFF55);
/// The double frame of the menu. The inner colour is also that of the dots behind a caption.
pub const FRAME: D2D1_COLOR_F = rgb(0x0000AA);
pub const FRAME_INNER: D2D1_COLOR_F = rgb(0x5555FF);
/// Lines of the right column, the buttons and the lists.
pub const LINE: D2D1_COLOR_F = rgb(0x00AAAA);
/// Lines of the field, the drop zone, a dragged row and the tooltip.
pub const FIELD: D2D1_COLOR_F = rgb(0x55FFFF);
/// The ">" of the field.
pub const PROMPT: D2D1_COLOR_F = rgb(0xFFFF55);
/// Typed text and the cursor, the user's name, the texts and pictures of buttons.
pub const WHITE: D2D1_COLOR_F = rgb(0xFFFFFF);
/// Shut down, restart, sign out under the pointer: the row and its text.
pub const POWER: [(D2D1_COLOR_F, D2D1_COLOR_F); 3] = [(rgb(0xAA0000), rgb(0xFFFFFF)), (rgb(0x00AA00), rgb(0x000000)), (rgb(0xAA5500), rgb(0xFFFFFF))];
/// The frame of an error.
pub const ERROR: D2D1_COLOR_F = rgb(0xFF5555);

/// The two fonts of DOS in use: how their files begin, width and height of a letter.
const DOS: [(&str, usize, usize); 2] = [("vga", 8, 12), ("app", 10, 18)];

/// Which font of `DOS` stands for the text at a scale, its height and the width of a letter, px.
#[derive(Debug, PartialEq)]
pub struct Size {
    font: usize,
    pub px: f32,
    pub cell: f32,
}

/// The nearest to 12 px at 100% that makes no fraction of a pixel of the font; a tie goes up. In the lists `scale` includes
/// the text size of Windows.
pub fn size(scale: f32) -> Size {
    let off = |px: &f32| (px - 12.0 * scale).abs();
    // Of two that are equally near `min_by` takes the first.
    let px = [54.0f32, 48.0, 36.0, 24.0, 18.0, 12.0].into_iter().min_by(|a, b| off(a).total_cmp(&off(b))).unwrap_or(12.0);
    let font = (px % 18.0 == 0.0) as usize;
    let (_, w, h) = DOS[font];
    Size { font, px, cell: px * w as f32 / h as f32 }
}

/// The dots of icons and line icons, px.
fn dot(scale: f32) -> f32 {
    (2.0 * scale).floor().max(1.0)
}

/// The dots of the account picture and of arrows, px.
pub fn fine_dot(scale: f32) -> f32 {
    scale.round().max(1.0)
}

/// Where the text of the power button begins, for the panel and its list alike: at `text`, or further left if its `width` would not
/// leave `gap` before the arrow at `tip`. Letters have few sizes: at 175% on a small screen "Выключение" is as wide as the room.
pub fn button_text(text: f32, tip: f32, width: f32, gap: f32) -> f32 {
    text.min(tip - gap - width).max(text - 3.0 * gap)
}

/// Rows of pixels, the leftmost in the highest bit.
type Rows = Vec<u32>;

/// From where to where the pixels of a row are set.
fn runs(mut row: u32) -> Vec<(u32, u32)> {
    let (mut out, mut x) = (Vec::new(), 0);
    while row != 0 {
        let from = x + row.leading_zeros();
        row <<= row.leading_zeros();
        x = from + row.leading_ones();
        out.push((from, x));
        row = row.checked_shl(row.leading_ones()).unwrap_or(0);
    }
    out
}

fn u16_at(d: &[u8], at: usize) -> Option<usize> {
    Some(u16::from_le_bytes(d.get(at..at + 2)?.try_into().ok()?) as usize)
}

/// The ascent and the characters of the font of `w` x `h` in a .fon file: an old Windows program whose resources of type 8 are
/// fonts in the format of Windows 2.0. `None`: no such font, or the file is broken.
fn read(d: &[u8], page: u32, w: usize, h: usize) -> Option<(usize, BTreeMap<u16, Rows>)> {
    let ne = u16_at(d, 0x3C)?;
    let table = ne + u16_at(d, ne + 0x24)?;
    let shift = u16_at(d, table).filter(|&s| s < 16)?;
    let mut p = table + 2;
    loop {
        let (kind, n) = (u16_at(d, p)?, u16_at(d, p + 2)?);
        if kind == 0 {
            return None;
        }
        p += 8;
        for _ in 0..n {
            let at = u16_at(d, p)? << shift;
            p += 12;
            if kind != 0x8008 || [(0, 0x200), (86, w), (88, h)].iter().any(|&(o, v)| u16_at(d, at + o) != Some(v)) {
                continue;
            }
            let f = d.get(at..)?;
            let ascent = u16_at(f, 74).filter(|&a| a <= h)?;
            let (first, last) = (*f.get(95)?, *f.get(96)?);
            let mut out = BTreeMap::new();
            for c in first.max(32)..=last {
                let pixels = u16_at(f, 118 + 4 * (c - first) as usize + 2)?;
                // In strips 8 pixels wide, each from top to bottom.
                let row = |y| (0..w.div_ceil(8)).try_fold(0, |r, k| Some(r | (*f.get(pixels + k * h + y)? as u32) << (24 - 8 * k)));
                let rows = (0..h).map(|y| Some(row(y)? & !0 << (32 - w))).collect::<Option<Rows>>()?;
                let mut u = [0u16; 2];
                // SAFETY: buffers whose lengths the call gets.
                if unsafe { MultiByteToWideChar(page, MULTI_BYTE_TO_WIDE_CHAR_FLAGS(0), &[c], Some(&mut u)) } == 1 {
                    out.insert(u[0], rows);
                }
            }
            return Some((ascent, out));
        }
    }
}

/// The ascent and all characters of the font: Cyrillic from page 866, Western European from 850.
fn glyphs(dir: &Path, (stem, w, h): (&str, usize, usize)) -> Option<(usize, BTreeMap<u16, Rows>)> {
    let page = |page: u32| read(&std::fs::read(dir.join(format!("{stem}{page}.fon"))).ok()?, page, w, h);
    let mut all = page(850)?.1;
    let (ascent, cyrillic) = page(866)?;
    all.extend(cyrillic);
    // Neither page has these. From another font they would move the rest of the line off the grid of pixels.
    for (new, old) in [('–', '-'), ('—', '-'), ('“', '"'), ('”', '"'), ('„', '"'), ('‘', '\''), ('’', '\''), ('\u{A0}', ' ')] {
        all.insert(new as u16, all.get(&(old as u16))?.clone());
    }
    let dots = all.get(&('.' as u16))?.iter().map(|r| r | r >> w | r >> (2 * w)).collect();
    all.insert('…' as u16, dots);
    Some((ascent, all))
}

const FAMILY: PCWSTR = w!("TrueStart DOS");

/// The characters as a TrueType font with a box for every run of pixels: DirectWrite draws outlines only.
fn ttf(w: usize, h: usize, ascent: usize, glyphs: &BTreeMap<u16, Rows>) -> Vec<u8> {
    /// Units of the font in one pixel.
    const U: i32 = 64;
    let be = |v: &mut Vec<u8>, xs: &[i32]| v.extend(xs.iter().flat_map(|&x| (x as i16).to_be_bytes()));
    let be4 = |v: &mut Vec<u8>, xs: &[usize]| v.extend(xs.iter().flat_map(|&x| (x as u32).to_be_bytes()));
    let (em, wide, up, down) = (h as i32 * U, w as i32 * U, ascent as i32 * U, (h - ascent) as i32 * U);
    let n = glyphs.len() + 1;

    // Glyph 0 stands for a missing character and is empty: `loca` holds its start and its end.
    let (mut glyf, mut loca, mut hmtx, mut cmap, mut most) = (Vec::new(), vec![0; 8], Vec::new(), Vec::new(), 0);
    be(&mut hmtx, &[wide, 0]);
    be(&mut cmap, &[0, 1, 3, 10]);
    be4(&mut cmap, &[12]);
    be(&mut cmap, &[12, 0]);
    be4(&mut cmap, &[16 + 12 * glyphs.len(), 0, glyphs.len()]);
    for (i, (&c, rows)) in glyphs.iter().enumerate() {
        be4(&mut cmap, &[c as usize, c as usize, i + 1]);
        // Left, right and top.
        let boxes: Vec<[i32; 3]> = rows.iter().zip(0..).flat_map(|(&r, y)| runs(r).into_iter().map(move |(a, b)| [a as i32 * U, b as i32 * U, (ascent as i32 - y) * U])).collect();
        let edge = |k: usize| boxes.iter().map(move |b| b[k]);
        // The second number is the free room on the left: with another one the letter would be moved there.
        be(&mut hmtx, &[if c == '…' as u16 { 3 * wide } else { wide }, edge(0).min().unwrap_or(0)]);
        if let (Some(left), Some(right), Some(top), Some(low)) = (edge(0).min(), edge(1).max(), edge(2).max(), edge(2).min()) {
            be(&mut glyf, &[boxes.len() as i32, left, low - U, right, top]);
            be(&mut glyf, &(0..boxes.len() as i32).map(|k| 4 * k + 3).collect::<Vec<_>>());
            be(&mut glyf, &[0]);
            glyf.extend(vec![1; 4 * boxes.len()]);
            let xs = boxes.iter().flat_map(|&[l, r, _]| [l, r, r, l]);
            let ys = boxes.iter().flat_map(|&[_, _, t]| [t, t, t - U, t - U]);
            // Each point as its distance from the one before.
            let steps = |to: &mut i32, x: i32| Some(x - std::mem::replace(to, x));
            be(&mut glyf, &xs.scan(0, steps).chain(ys.scan(0, steps)).collect::<Vec<_>>());
            glyf.resize(glyf.len().next_multiple_of(4), 0);
            most = most.max(boxes.len() as i32);
        }
        be4(&mut loca, &[glyf.len()]);
    }

    let mut head = Vec::new();
    be4(&mut head, &[0x10000, 0x10000, 0, 0x5F0F3CF5]);
    be(&mut head, &[0, em]);
    head.extend([0; 16]);
    be(&mut head, &[0, -down, 3 * wide, up, 0, h as i32, 2, 1, 0]);
    let mut hhea = Vec::new();
    be4(&mut hhea, &[0x10000]);
    be(&mut hhea, &[up, -down, 0, 3 * wide, 0, 0, 3 * wide, 1, 0, 0, 0, 0, 0, 0, 0, n as i32]);
    let mut maxp = Vec::new();
    be4(&mut maxp, &[0x10000]);
    be(&mut maxp, &[n as i32, 4 * most, most, 0, 0, 2, 0, 0, 0, 0, 0, 0, 0, 0]);
    let mut os2 = Vec::new();
    // Near the end: a line that crosses out is one pixel of the font high and stands in the middle.
    be(&mut os2, &[0, wide, 400, 5, 0, em / 2, em / 2, 0, 0, em / 2, em / 2, 0, 0, U, up - h as i32 / 2 * U, 0]);
    os2.extend([0; 26]);
    os2.extend(b"TRUE");
    be(&mut os2, &[0x40, 32, -1, up, -down, 0, up, down]);
    let mut post = Vec::new();
    be4(&mut post, &[0x30000, 0]);
    be(&mut post, &[-U, U]);
    post.extend([0; 20]);
    let (mut name, mut text) = (Vec::new(), Vec::new());
    let ids = [(1, "TrueStart DOS"), (2, "Regular"), (4, "TrueStart DOS"), (6, "TrueStartDOS")];
    be(&mut name, &[0, ids.len() as i32, 6 + 12 * ids.len() as i32]);
    for (id, s) in ids {
        be(&mut name, &[3, 1, 0x409, id, 2 * s.len() as i32, text.len() as i32]);
        text.extend(s.encode_utf16().flat_map(u16::to_be_bytes));
    }
    name.extend(text);

    // DirectWrite does not look at the checksums: they stay 0.
    let tables = [(b"OS/2", os2), (b"cmap", cmap), (b"glyf", glyf), (b"head", head), (b"hhea", hhea), (b"hmtx", hmtx), (b"loca", loca), (b"maxp", maxp), (b"name", name), (b"post", post)];
    let (mut out, mut at) = (Vec::new(), 12 + 16 * tables.len());
    be4(&mut out, &[0x10000]);
    be(&mut out, &[tables.len() as i32, 128, 3, 32]);
    for (tag, t) in &tables {
        out.extend(*tag);
        be4(&mut out, &[0, at, t.len()]);
        at += t.len().next_multiple_of(4);
    }
    for (_, t) in tables {
        out.extend(t);
        out.resize(out.len().next_multiple_of(4), 0);
    }
    out
}

struct Font {
    fonts: IDWriteFontCollection,
    /// In parts of the height.
    ascent: f32,
}

/// `None` where the files are missing or broken.
fn load(dw: &IDWriteFactory, dir: &Path, font: usize) -> Option<Font> {
    let (_, w, h) = DOS[font];
    let (ascent, glyphs) = glyphs(dir, DOS[font])?;
    let data = ttf(w, h, ascent, &glyphs);
    let make = || -> Result<IDWriteFontCollection> {
        let dw: IDWriteFactory5 = dw.cast()?;
        // SAFETY: creation calls. Without an owner DirectWrite copies the data; the loader stays registered as long as the process.
        unsafe {
            let loader = dw.CreateInMemoryFontFileLoader()?;
            dw.RegisterFontFileLoader(&loader)?;
            let file = loader.CreateInMemoryFontFileReference(&dw, data.as_ptr().cast(), data.len() as u32, None)?;
            let set = dw.CreateFontSetBuilder()?;
            set.AddFontFile(&file)?;
            dw.CreateFontCollectionFromFontSet(&set.CreateFontSet()?)?.cast()
        }
    };
    Some(Font { fonts: make().ok()?, ascent: ascent as f32 / h as f32 })
}

thread_local! {
    /// Read at the first text in this look, about 1 ms each. Never released: at the end of the process DirectWrite may be gone already.
    static FONTS: [OnceCell<Option<ManuallyDrop<Font>>>; 2] = const { [OnceCell::new(), OnceCell::new()] };
}

/// The text of this look at `scale` (see `size`): one line in the middle of its height, cut with an ellipsis. The letters keep
/// whole pixels where the box begins (at the right: ends) on one; centred text needs an even width as well.
/// Where Windows has no fonts of DOS it is Consolas, whose letters are a little narrower than `Size::cell`.
pub fn font(dw: &IDWriteFactory, scale: f32, align: DWRITE_TEXT_ALIGNMENT) -> Result<IDWriteTextFormat> {
    let n = size(scale).font;
    FONTS.with(|f| format(dw, f[n].get_or_init(|| load(dw, &known_folder(&FOLDERID_Fonts)?, n).map(ManuallyDrop::new)).as_deref(), scale, align))
}

fn format(dw: &IDWriteFactory, own: Option<&Font>, scale: f32, align: DWRITE_TEXT_ALIGNMENT) -> Result<IDWriteTextFormat> {
    let (family, px) = if own.is_some() { (FAMILY, size(scale).px) } else { (w!("Consolas"), 14.0 * scale) };
    // SAFETY: creation calls.
    unsafe {
        let f = dw.CreateTextFormat(family, own.map(|o| &o.fonts), DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, px, w!(""))?;
        if let Some(o) = own {
            // A letter from another font, a Chinese one, must not move the line up or down.
            f.SetLineSpacing(DWRITE_LINE_SPACING_METHOD_UNIFORM, px, (px * o.ascent).round())?;
        }
        f.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
        f.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
        f.SetTextAlignment(align)?;
        let trim = DWRITE_TRIMMING { granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER, ..Default::default() };
        f.SetTrimming(&trim, &dw.CreateEllipsisTrimmingSign(&f)?)?;
        Ok(f)
    }
}

/// The line icons of the other looks, by their place in the icon font of Windows.
const PICTURES: [(&str, &str); 28] = [
    ("\u{E72E}", "..####.. .#....#. .#....#. ######## ######## ###..### ###..### ######## ########"), // lock
    ("\u{E708}", "...###.. ..##.... .##..... .##..... .##....# ..##..## ..#####. ...###.."), // moon
    ("\u{E7E8}", "...##... .#.##.#. ##.##.## #..##..# #......# ##....## .######. ..####.."), // power
    ("\u{E72C}", "..####.# .##..### ##...### #....... #......# ##....## .##..##. ..####.."), // restart
    ("\u{F3B1}", "#####... #...#.#. #...#..# #.#.#### #.#.#### #...#..# #...#.#. #####..."), // sign out
    ("\u{E70B}", "######## #......# #.####.# #......# #.##...# #....### #....##. ######.."), // note
    ("\u{E8A7}", "..###### .....### ....#### ...##.## #.##...# ###..... #....#.. ######.."), // open in the editor
    ("\u{E8E5}", "..###### .....### ....#### ...##.## #.##...# ###..... #....#.. ######.."), // open
    ("\u{E838}", ".###.... ######## #......# #......# #......# #......# ######## ........"), // folder
    ("\u{E9D5}", "##...... ##.##### ........ ##...... ##.##### ........ ##...... ##.#####"), // list of to-dos
    ("\u{E8A5}", "#####... #...##.. #...###. #.....#. #.###.#. #.....#. #.###.#. #######."), // page
    ("\u{E70F}", ".....##. ....#### ...##.## ..##.##. .##.##.. #..##... #.##.... ###....."), // pen
    ("\u{E710}", "...##... ...##... ...##... ######## ######## ...##... ...##... ...##..."), // plus
    ("\u{E74D}", "..####.. ######## ........ .######. .#.##.#. .#.##.#. .#.##.#. .######."), // bin
    ("\u{E8AB}", ".....#.. .####### .....#.. ........ ..#..... #######. ..#..... ........"), // switch
    ("\u{E790}", "..####.. .#.##.#. ######## #.####.# ######.. ####.... .##.##.. ..###..."), // palette
    ("\u{E7F4}", "######## #......# #......# #......# ######## ...##... ..####.. ........"), // monitor
    ("\u{F2B7}", "..#..... #####... ..#.#... .#.#.... #...#.#. ....###. ...#...# ...#...#"), // language
    ("\u{E8FD}", "#.###### ........ #.###### ........ #.###### ........ #.###### ........"), // list
    ("\u{F196}", "..####.. ...##... ...##... ..#..#.. .#....#. .######. ######## .######."), // flask
    ("\u{E711}", "#......# ##....## .##..##. ..####.. ..####.. .##..##. ##....## #......#"), // cross
    ("\u{E73E}", "........ .......# ......## #....##. ##..##.. .####... ..##.... ........"), // tick
    ("\u{E78B}", "######## ######## #......# #......# #......# #......# ######## ........"), // window
    ("\u{E7EF}", "######## ####...# ####...# ####...# #...#### .#..###. ..#.##.. ...##..."), // shield
    ("\u{E77A}", "..####.. ..#..#.. ..#..#.. .#....#. ######## ...##... ...##... ...##..."), // unpin
    ("\u{E718}", "..####.. ..####.. ..####.. .######. ######## ...##... ...##... ...##..."), // pin
    ("\u{E74A}", "...##... ..####.. .######. ##.##.## ...##... ...##... ...##... ...##..."), // up
    ("\u{E74B}", "...##... ...##... ...##... ...##... ##.##.## .######. ..####.. ...##..."), // down
];
/// The arrows of lists, in finer dots.
const ARROWS: [(&str, &str); 3] = [
    ("\u{E76C}", "#.... ##... ###.. ####. ##### ####. ###.. ##... #...."),
    ("\u{E70D}", "######### .#######. ..#####.. ...###... ....#...."),
    ("\u{E70E}", "....#.... ...###... ..#####.. .#######. #########"),
];

/// The picture for a glyph of the icon font, in the middle of `r`, as boxes on whole pixels to be filled. Empty for any other text.
pub fn picture(glyph: &str, r: D2D_RECT_F, scale: f32) -> Vec<D2D_RECT_F> {
    let all = PICTURES.iter().map(|p| (p, dot(scale))).chain(ARROWS.iter().map(|p| (p, fine_dot(scale))));
    let Some((&(_, rows), d)) = all.into_iter().find(|(p, _)| p.0 == glyph) else { return Vec::new() };
    let rows: Vec<&str> = rows.split(' ').collect();
    let middle = |from: f32, to: f32, dots: usize| ((from + to - d * dots as f32) / 2.0).floor();
    let (x, y) = (middle(r.left, r.right, rows[0].len()), middle(r.top, r.bottom, rows.len()));
    let bits = |row: &str| row.bytes().zip(0..).fold(0, |bits, (b, i)| bits | ((b == b'#') as u32) << (31 - i));
    let boxes = |(row, j): (&str, i32)| {
        let top = y + j as f32 * d;
        runs(bits(row)).into_iter().map(move |(a, b)| D2D_RECT_F { left: x + a as f32 * d, top, right: x + b as f32 * d, bottom: top + d })
    };
    rows.into_iter().zip(0..).flat_map(boxes).collect()
}

/// An icon in dots of the 16 colours. `px`: its pixels, premultiplied BGRA, in rows of `w`; the result has the same size.
/// What is left over beside the last whole dot stays empty, half of it on each side.
pub fn dotted(px: &[u32], w: usize, scale: f32) -> Vec<u32> {
    let channels = |p: u32| [24, 16, 8, 0].map(|s| (p >> s & 0xFF) as i32);
    let (h, d) = (px.len() / w.max(1), dot(scale) as usize);
    let mut out = vec![0; px.len()];
    for (j, i) in (0..h / d).flat_map(|j| (0..w / d).map(move |i| (j, i))) {
        let spots = (0..d * d).map(|n| (h % d / 2 + j * d + n / d) * w + w % d / 2 + i * d + n % d);
        let [a, r, g, b] = spots.clone().map(|n| channels(px[n])).fold([0; 4], |s, c| [0, 1, 2, 3].map(|k| s[k] + c[k]));
        if a < 110 * (d * d) as i32 {
            continue;
        }
        let far = |p: &u32| {
            let [_, pr, pg, pb] = channels(*p);
            // Dividing by the alpha undoes the premultiplication.
            let part = |sum: i32, p: i32| (sum * 255 / a - p).pow(2);
            30 * part(r, pr) + 59 * part(g, pg) + 11 * part(b, pb)
        };
        let colour = PALETTE.into_iter().min_by_key(far).unwrap_or(0) | 0xFF00_0000;
        spots.for_each(|n| out[n] = colour);
    }
    out
}

/// A text in `f`, in a box of `width` x `height`, to be drawn without antialiasing. Every letter begins on a whole pixel, also behind
/// one from another font of Windows, whose own width has a fraction.
pub fn layout(dw: &IDWriteFactory, f: &IDWriteTextFormat, text: &str, width: f32, height: f32) -> Result<IDWriteTextLayout> {
    // SAFETY: a creation call.
    unsafe { dw.CreateGdiCompatibleTextLayout(&text.encode_utf16().collect::<Vec<_>>(), f, width, height, 1.0, None, false) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use windows::Win32::Graphics::Direct2D::Common::*;
    use windows::Win32::Graphics::Direct2D::*;
    use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
    use windows::Win32::Graphics::Imaging::*;
    use windows::Win32::System::Com::*;

    #[test]
    fn the_look_is_on_only_when_chosen_and_never_in_a_contrast_theme() {
        let plain = !light::contrast_theme();
        for (look, want) in [(Look::Bbs, (false, plain)), (Look::Light, (plain, false)), (Look::Frosted, (false, false))] {
            light::choose(look);
            assert_eq!((light::on(), on()), want, "{look:?}");
        }
    }

    #[test]
    fn every_text_is_readable_on_its_ground() {
        let light = |c: D2D1_COLOR_F| light::luminance([c.r, c.g, c.b]) + 0.05;
        // Worked out from the colours by hand.
        let pairs = [(TEXT, BACK, 9.0), (CAPTION, BACK, 17.1), (SUB, BACK, 7.3), (OFF, BACK, 6.1), (LIT_TEXT, LIT, 12.5), (PROMPT, BACK, 19.6), (WHITE, BACK, 21.0), (WHITE, LIT, 13.3)];
        for (text, ground, want) in pairs.into_iter().chain([7.8, 6.7, 5.2].into_iter().zip(POWER).map(|(want, (ground, text))| (text, ground, want))) {
            let (a, b) = (light(text), light(ground));
            let contrast = a.max(b) / a.min(b);
            assert!(contrast >= 4.5 && (contrast - want).abs() < 0.1, "{contrast}, not {want}: {text:?} on {ground:?}");
        }
    }

    #[test]
    fn sizes_are_whole_multiples_of_the_two_fonts() {
        for (percent, font, px, cell) in [
            (100, "vga", 12.0, 8.0),
            (110, "vga", 12.0, 8.0),
            (125, "app", 18.0, 10.0),
            (150, "app", 18.0, 10.0),
            (175, "vga", 24.0, 16.0),
            (200, "vga", 24.0, 16.0),
            (225, "vga", 24.0, 16.0),
            (250, "app", 36.0, 20.0),
            (300, "app", 36.0, 20.0),
            (350, "vga", 48.0, 32.0),
            (450, "app", 54.0, 30.0),
            // 350% with the largest text of Windows.
            (787, "app", 54.0, 30.0),
        ] {
            let s = size(percent as f32 / 100.0);
            assert_eq!((DOS[s.font].0, s.px, s.cell), (font, px, cell), "{percent}%");
        }
    }

    /// A letter with something in its corners: its rows of `w` pixels, the last column and row empty.
    fn letter(c: u8, w: usize, y: usize, h: usize) -> u16 {
        let line = 0xFFFFu16 << (17 - w);
        match c {
            b' ' => 0,
            b'.' => if y == h - 3 { 0x3000 } else { 0 },
            b'L' => if y == h - 3 { line } else { 0x8000 },
            _ => if y.is_multiple_of(2) { line } else { 0x8000 | 0x8000 >> (w - 2) },
        }
    }

    /// A .fon file with one font of the characters from the space on, as Windows lays it out.
    fn fon(w: usize, h: usize) -> Vec<u8> {
        let mut d = vec![0u8; 0xA0 + 118 + 4 * 225];
        let mut put = |at: usize, v: usize| d[at..at + 2].copy_from_slice(&(v as u16).to_le_bytes());
        // The header of the program, its table of resources (one of type 8, places in units of 16 bytes), the font.
        for (at, v) in [(0x3C, 0x40), (0x64, 0x40), (0x80, 4), (0x82, 0x8008), (0x84, 1), (0x8A, 0xA), (0xA0, 0x200), (0xA0 + 74, h - 2), (0xA0 + 86, w), (0xA0 + 88, h), (0xA0 + 95, 0xFF20)] {
            put(at, v);
        }
        let size = w.div_ceil(8) * h;
        (0..224).for_each(|k| put(0xA0 + 118 + 4 * k + 2, 118 + 4 * 225 + k * size));
        for c in 32..=255 {
            for shift in (0..w.div_ceil(8)).map(|k| 8 - 8 * k) {
                d.extend((0..h).map(|y| (letter(c, w, y, h) >> shift) as u8));
            }
        }
        d
    }

    #[test]
    fn a_font_file_is_read_and_a_broken_one_is_refused() {
        for (w, h) in [(8, 12), (10, 18)] {
            let good = fon(w, h);
            let (ascent, all) = read(&good, 866, w, h).unwrap();
            assert_eq!((ascent, all.len()), (h - 2, 224));
            let l = |last| [vec![0x8000_0000; h - 3], vec![last], vec![0x8000_0000; 2]].concat();
            assert_eq!(all[&('L' as u16)], l(if w == 8 { 0xFE00_0000 } else { 0xFF80_0000 }));
            assert!(all.contains_key(&('Ё' as u16)));
            assert!(read(&good, 866, w + 1, h).is_none());
            for len in 0..good.len() {
                assert!(read(&good[..len], 866, w, h).is_none(), "cut at {len}");
            }
            // Whatever stands in the tables, nothing may panic, also in what is made of it.
            for at in 0..0xA0 + 118 + 8 {
                for v in [0, 1, 0x7F, 0x80, 0xFF] {
                    let mut bad = good.clone();
                    bad[at] = v;
                    bad[at + 1] = v;
                    if let Some((a, g)) = read(&bad, 866, w, h).filter(|r| *r != (ascent, all.clone())) {
                        ttf(w, h, a, &g);
                    }
                }
            }
            let mut seed = 1u32;
            let noise: Vec<u8> = (0..0x10000).map(|_| { seed = seed.wrapping_mul(0x41C6_4E6D).wrapping_add(12345); (seed >> 16) as u8 }).collect();
            (0..noise.len()).step_by(97).for_each(|from| assert!(read(&noise[from..], 866, w, h).is_none()));
        }
    }

    fn dwrite() -> IDWriteFactory {
        // SAFETY: a creation call.
        unsafe { DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED) }.unwrap()
    }

    /// One channel of white text on black in a box of `w` x `h`.
    fn drawn(f: &IDWriteTextFormat, text: &str, w: usize, h: usize) -> Vec<u8> {
        // SAFETY: COM of this thread, a target of our own, a buffer of its size.
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let wic: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).unwrap();
            let bmp = wic.CreateBitmap(w as u32, h as u32, &GUID_WICPixelFormat32bppPBGRA, WICBitmapCacheOnLoad).unwrap();
            let format = D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED };
            let props = D2D1_RENDER_TARGET_PROPERTIES { r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE, pixelFormat: format, dpiX: 96.0, dpiY: 96.0, ..Default::default() };
            let d2d: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None).unwrap();
            let t = d2d.CreateWicBitmapRenderTarget(&bmp, &props).unwrap();
            t.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            t.BeginDraw();
            t.Clear(Some(&BACK));
            let white = t.CreateSolidColorBrush(&WHITE, None).unwrap();
            let all = D2D_RECT_F { left: 0.0, top: 0.0, right: w as f32, bottom: h as f32 };
            t.DrawText(&text.encode_utf16().collect::<Vec<_>>(), f, &all, &white, D2D1_DRAW_TEXT_OPTIONS_CLIP, DWRITE_MEASURING_MODE_NATURAL);
            t.EndDraw(None, None).unwrap();
            let mut px = vec![0u8; w * h * 4];
            bmp.CopyPixels(std::ptr::null(), w as u32 * 4, &mut px).unwrap();
            px.into_iter().step_by(4).collect()
        }
    }

    fn width(dw: &IDWriteFactory, f: &IDWriteTextFormat, text: &str) -> f32 {
        let mut m = DWRITE_TEXT_METRICS::default();
        // SAFETY: a creation call and a valid out pointer.
        unsafe { dw.CreateTextLayout(&text.encode_utf16().collect::<Vec<_>>(), f, 1.0e4, 100.0).unwrap().GetMetrics(&mut m) }.unwrap();
        m.widthIncludingTrailingWhitespace
    }

    /// A folder with font files that is deleted when the test ends.
    struct Files(PathBuf);

    impl Files {
        fn new(name: &str) -> Files {
            let dir = std::env::temp_dir().join(format!("truestart-{name}-{}", std::process::id()));
            std::fs::create_dir_all(&dir).unwrap();
            for (stem, w, h) in DOS {
                for page in [866, 850] {
                    std::fs::write(dir.join(format!("{stem}{page}.fon")), fon(w, h)).unwrap();
                }
            }
            Files(dir)
        }
    }

    impl Drop for Files {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn every_letter_stands_on_whole_pixels_in_one_cell() {
        let (dw, files) = (dwrite(), Files::new("cells"));
        // Those of this Windows as well, where it has them.
        let windows = known_folder(&FOLDERID_Fonts).filter(|d| d.join("vga866.fon").exists());
        for dir in [Some(files.0.clone()), windows].into_iter().flatten() {
            let fonts = [0, 1].map(|n| load(&dw, &dir, n).unwrap());
            for scale in [1.0, 1.25, 1.5, 1.75, 2.0, 2.25, 2.5, 3.0, 3.5, 4.5] {
                let s = size(scale);
                let make = |align| format(&dw, Some(&fonts[s.font]), scale, align).unwrap();
                let left = make(DWRITE_TEXT_ALIGNMENT_LEADING);
                // 27 characters, one of them three cells wide.
                let text = "Ёж – «Größe» — “q” „w” ‘’\u{A0}…";
                let cells = text.chars().count() + 2;
                assert!((width(&dw, &left, text) - cells as f32 * s.cell).abs() < 0.01, "{scale}");
                // Rows of an even and of an odd height; the last box is too narrow and gets the ellipsis.
                for (align, cells) in [(DWRITE_TEXT_ALIGNMENT_LEADING, cells + 1), (DWRITE_TEXT_ALIGNMENT_TRAILING, cells + 1), (DWRITE_TEXT_ALIGNMENT_CENTER, cells + 1), (DWRITE_TEXT_ALIGNMENT_LEADING, 10)] {
                    for h in [s.px as usize + 8, s.px as usize + 13] {
                        let px = drawn(&make(align), text, cells * s.cell as usize, h);
                        assert!(px.contains(&255) && px.iter().all(|p| [0, 255].contains(p)), "{scale} {align:?} {h}");
                    }
                }
            }
        }
    }

    #[test]
    fn a_letter_is_drawn_as_in_the_file_and_a_foreign_one_does_not_move_it() {
        let (dw, files) = (dwrite(), Files::new("letter"));
        let own = load(&dw, &files.0, 0).unwrap();
        let f = format(&dw, Some(&own), 1.0, DWRITE_TEXT_ALIGNMENT_LEADING).unwrap();
        let rows = |text: &str| drawn(&f, text, 48, 16).chunks(48).map(|r| r[..32].iter().map(|&p| if p == 255 { '#' } else { '.' }).collect::<String>()).collect::<Vec<_>>();
        // 12 pixels high in a box of 16, from the third line on.
        let (empty, stem) = (".".repeat(32), format!("#{}", ".".repeat(31)));
        let want = [vec![empty.clone(); 2], vec![stem.clone(); 9], vec!["#######.".to_string() + "..##....".repeat(3).as_str()], vec![stem; 2], vec![empty; 2]].concat();
        assert_eq!(rows("L…"), want);
        let l = |rows: Vec<String>| rows.into_iter().map(|r| r[..8].to_string()).collect::<Vec<_>>();
        assert_eq!(l(rows("L微信")), l(want));
    }

    #[test]
    fn without_the_fonts_of_dos_it_is_consolas() {
        let dw = dwrite();
        let dir = std::env::temp_dir().join("truestart no such folder");
        assert!(load(&dw, &dir, 0).is_none() && load(&dw, &dir, 1).is_none());
        let f = format(&dw, None, 1.5, DWRITE_TEXT_ALIGNMENT_LEADING).unwrap();
        let mut name = [0u16; 32];
        // SAFETY: a buffer whose length the call gets.
        unsafe { f.GetFontFamilyName(&mut name) }.unwrap();
        // SAFETY: a plain query.
        assert_eq!((crate::win::from_utf16z(&name).as_str(), unsafe { f.GetFontSize() }), ("Consolas", 21.0));
        // Whatever this PC has, there is a font for the menu.
        assert!(font(&dw, 1.0, DWRITE_TEXT_ALIGNMENT_LEADING).is_ok());
    }

    #[test]
    fn every_glyph_of_the_menu_has_a_picture() {
        let files = [include_str!("tray.rs"), include_str!("menus.rs"), include_str!("menulook.rs"), include_str!("menubbs.rs"), include_str!("panel/activate.rs"), include_str!("panel/bbs.rs"), include_str!("panel/draw.rs"), include_str!("panel/notes.rs")];
        let r = D2D_RECT_F { left: 0.0, top: 0.0, right: 16.0, bottom: 16.0 };
        let mut n = 0;
        for code in files.iter().flat_map(|f| f.split("\\u{").skip(1)).filter_map(|rest| rest.split_once('}')) {
            let c = char::from_u32(u32::from_str_radix(code.0, 16).unwrap()).unwrap();
            assert!(!picture(&c.to_string(), r, 1.0).is_empty(), "{}", code.0);
            n += 1;
        }
        assert!(n > 30, "{n}");
        assert!(picture("Power", r, 1.0).is_empty() && picture("", r, 1.0).is_empty());
    }

    #[test]
    fn a_word_as_wide_as_the_power_button_is_not_cut() {
        // "Выключение", ten letters of 16 px at 175%, between an icon that ends at 40 and an arrow at 214.
        assert_eq!(button_text(63.0, 214.0, 160.0, 7.0), 47.0);
        // Where there is room it stays in its column, and nothing reaches the icon.
        assert_eq!(button_text(63.0, 243.0, 160.0, 7.0), 63.0);
        assert_eq!(button_text(63.0, 214.0, 400.0, 7.0), 42.0);
    }

    #[test]
    fn a_picture_has_whole_dots_in_the_middle_of_its_box() {
        for (glyph, rows) in PICTURES.iter().chain(&ARROWS) {
            let w = rows.split(' ').next().unwrap().len();
            assert!(rows.split(' ').all(|r| r.len() == w && r.bytes().all(|b| b"#.".contains(&b))), "{glyph:?}");
        }
        let at = |x: f32, y: f32, px: f32| D2D_RECT_F { left: x, top: y, right: x + px, bottom: y + px };
        let edges = |b: &D2D_RECT_F| [b.left, b.top, b.right, b.bottom];
        // The monitor: its first row is one box, the second one two.
        let boxes = |scale: f32| picture("\u{E7F4}", at(10.0, 20.0, 16.0 * scale), scale)[..3].iter().map(edges).collect::<Vec<_>>();
        assert_eq!(boxes(1.0), [[10.0, 20.0, 26.0, 22.0], [10.0, 22.0, 12.0, 24.0], [24.0, 22.0, 26.0, 24.0]]);
        // Dots of 2 px, not 2.5: 2 px stay free on each side.
        assert_eq!(boxes(1.25), [[12.0, 22.0, 28.0, 24.0], [12.0, 24.0, 14.0, 26.0], [26.0, 24.0, 28.0, 26.0]]);
        assert_eq!(boxes(1.75)[0], [12.0, 22.0, 36.0, 25.0]);
        // The lock has nine rows and begins above the box.
        assert_eq!(edges(&picture("\u{E72E}", at(8.0, 8.0, 16.0), 1.0)[0]), [12.0, 7.0, 20.0, 9.0]);
        // An arrow has dots half as large: 9 px high at 100%.
        assert_eq!(picture("\u{E76C}", at(0.0, 0.0, 9.0), 1.0).iter().map(edges).collect::<Vec<_>>()[4], [2.0, 4.0, 7.0, 5.0]);
    }

    #[test]
    fn an_icon_becomes_dots_of_the_16_colours() {
        // Half-transparent white is premultiplied: 0x80808080. It is white and not grey.
        let (red, blue, white, thin) = (0xFFC01010, 0xFF1010B0, 0x8080_8080, 0x6D6D_6D6D);
        let icon = [
            red, red, thin, thin, //
            red, blue, thin, thin, //
            white, white, 0, 0xFFF0_F040, //
            white, white, 0xFFF0_F040, 0xFFF0_F040, //
        ];
        // Three red and one blue are a dark red on average; an alpha of 109 is nothing; three quarters of yellow are yellow.
        let (r, w, y) = (0xFFAA_0000, 0xFFFF_FFFF, 0xFFFF_FF55);
        assert_eq!(dotted(&icon, 4, 1.0), [r, r, 0, 0, r, r, 0, 0, w, w, y, y, w, w, y, y]);
        // Dots of 4 px in 6 x 5: one, with one column free on each side and the odd row below.
        let (o, x) = (0, 0xFF00_00AA);
        let row = [o, x, x, x, x, o];
        assert_eq!(dotted(&[0xFF00_00A0; 30], 6, 2.0), [row, row, row, row, [o; 6]].concat());
        assert!(dotted(&[], 0, 1.0).is_empty());
    }

    #[test]
    fn behind_a_letter_of_another_font_the_next_one_begins_on_a_whole_pixel() {
        let (dw, files) = (dwrite(), Files::new("foreign"));
        let own = load(&dw, &files.0, 0).unwrap();
        let f = format(&dw, Some(&own), 1.0, DWRITE_TEXT_ALIGNMENT_LEADING).unwrap();
        for text in ["łódź", "ł ź ł", "微信", "a😀b", "łódź 微信 😀 test"] {
            let l = layout(&dw, &f, text, 1.0e4, 24.0).unwrap();
            let (mut letters, mut n) = ([DWRITE_CLUSTER_METRICS::default(); 32], 0);
            // SAFETY: a buffer whose length goes along.
            unsafe { l.GetClusterMetrics(Some(&mut letters), &mut n) }.unwrap();
            let widths: Vec<f32> = letters[..n as usize].iter().map(|c| c.width).collect();
            assert!(!widths.is_empty() && widths.iter().all(|w| w.fract() == 0.0), "{text}: {widths:?}");
        }
    }
}
