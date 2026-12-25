//! The rim of the panel as a lens: a copy of what is on the screen behind it, bent at the edge, and its light at the bottom.

use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Direct2D::Common::D2D_RECT_F;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::WindowsAndMessaging::GetWindowRect;

/// A picture and where it goes; premultiplied BGRA.
pub(super) struct Part {
    pub at: D2D_RECT_F,
    pub w: u32,
    pub px: Vec<u32>,
}

/// The rim over the screen as it is now; the window must not be seen yet.
pub(super) fn take(hwnd: HWND, scale: f32) -> Option<Vec<Part>> {
    let mut r = RECT::default();
    // SAFETY: GDI objects of ours, released below; the slice covers the whole bitmap.
    unsafe {
        GetWindowRect(hwnd, &mut r).ok()?;
        let (w, h) = (r.right - r.left, r.bottom - r.top);
        let header = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() };
        let mut bits = std::ptr::null_mut();
        let dib = CreateDIBSection(None, &BITMAPINFO { bmiHeader: header, ..Default::default() }, DIB_RGB_COLORS, &mut bits, None, 0).ok()?;
        let (screen, mem) = (GetDC(None), CreateCompatibleDC(None));
        let old = SelectObject(mem, dib.into());
        let copied = BitBlt(mem, 0, 0, w, h, Some(screen), r.left, r.top, SRCCOPY).is_ok();
        let _ = GdiFlush();
        let parts = copied.then(|| rim(std::slice::from_raw_parts(bits as *const u32, (w * h) as usize), w as usize, h as usize, scale));
        SelectObject(mem, old);
        let _ = DeleteDC(mem);
        ReleaseDC(None, screen);
        let _ = DeleteObject(dib.into());
        parts
    }
}

/// How far inside a rounded rectangle a point lies, and the way inwards. The point: px from the two nearest sides.
fn inside(x: f32, y: f32, radius: f32) -> (f32, f32, f32) {
    let (qx, qy) = (radius - x, radius - y);
    if qx > 0.0 && qy > 0.0 {
        let l = qx.hypot(qy).max(1e-3);
        return (radius - l, qx / l, qy / l);
    }
    if x < y { (x, 1.0, 0.0) } else { (y, 0.0, 1.0) }
}

/// One pixel of the rim: how much of the lens and of the line of light it has, and from how far inside its picture comes.
#[derive(Clone, Copy)]
struct Bend {
    lens: f32,
    line: f32,
    dx: f32,
    dy: f32,
}

/// `s`: the scaling. `x` and `y`: the middle of a pixel, from the nearest sides. `lit`: in the corners the light comes from.
fn bend(x: f32, y: f32, lit: bool, s: f32) -> Bend {
    let (d, nx, ny) = inside(x, y, 8.0 * s);
    let q = ((3.0 * s / 2.0 - inside(x - 7.0 * s, y - 7.0 * s, 6.0 * s).0) / (6.0 * s)).clamp(0.0, 1.0);
    let facing = (nx * 0.6 + if lit { ny } else { -ny } * 0.8).abs();
    let t = (1.0 - d / (10.0 * s)).clamp(0.0, 1.0);
    let from = (1.0 - (1.0 - t * t).sqrt()) * 43.0 * s;
    Bend {
        lens: q * q * (3.0 - 2.0 * q),
        line: (-((d - 0.8 * s) / (0.65 * s)).powi(2)).exp() * (0.25 + 0.75 * facing.powf(1.5)) * 0.95,
        dx: nx * from,
        dy: ny * from,
    }
}

fn rim(src: &[u32], w: usize, h: usize, s: f32) -> Vec<Part> {
    // Beyond this from a corner the rim is the same all along a side.
    let band = (14.0 * s).ceil() as usize;
    if w <= 2 * band || h <= 2 * band {
        return Vec::new();
    }
    let side = band + 1;
    let table = [true, false].map(|lit| (0..side * side).map(|n| bend((n % side) as f32 + 0.5, (n / side) as f32 + 0.5, lit, s)).collect::<Vec<_>>());
    let channel = |x: f32, y: f32, shift: u32| {
        let (x, y) = (x.clamp(0.0, w as f32 - 1.01), y.clamp(0.0, h as f32 - 1.01));
        let (i, j) = (x as usize, y as usize);
        let (u, v, n) = (x - i as f32, y - j as f32, j * w + i);
        let c = |n: usize| (src[n] >> shift & 0xFF) as f32;
        (c(n) * (1.0 - u) + c(n + 1) * u) * (1.0 - v) + (c(n + w) * (1.0 - u) + c(n + w + 1) * u) * v
    };
    let part = |x0: usize, y0: usize, pw: usize, ph: usize| {
        let mut px = Vec::with_capacity(pw * ph);
        for y in y0..y0 + ph {
            for x in x0..x0 + pw {
                let (right, low) = (x >= w / 2, y >= h / 2);
                let (ex, ey) = (if right { w - 1 - x } else { x }.min(band), if low { h - 1 - y } else { y }.min(band));
                let b = table[(right != low) as usize][ey * side + ex];
                let mut out = (255.0 * (1.0 - (1.0 - b.lens) * (1.0 - b.line))) as u32;
                for (shift, spread) in [(16, 0.93), (8, 1.0), (0, 1.07)] {
                    let dx = b.dx * if right { -spread } else { spread };
                    let dy = b.dy * if low { -spread } else { spread };
                    let v = if b.lens > 0.0 { channel(x as f32 + dx, y as f32 + dy, shift) * 0.84 + 5.0 } else { 0.0 };
                    out = out << 8 | (v * b.lens * (1.0 - b.line) + 255.0 * b.line) as u32;
                }
                px.push(out);
            }
        }
        Part { at: D2D_RECT_F { left: x0 as f32, top: y0 as f32, right: (x0 + pw) as f32, bottom: (y0 + ph) as f32 }, w: pw as u32, px }
    };
    let mut parts = light(src, w, h, s);
    parts.extend([part(0, 0, w, band), part(0, h - band, w, band), part(0, band, band, h - 2 * band), part(w - band, band, band, h - 2 * band)]);
    parts
}

/// The colour of what is behind gathers at the lower edge, and less at the right one. Without alpha, so it adds to what is under it.
fn light(src: &[u32], w: usize, h: usize, s: f32) -> Vec<Part> {
    const ALONG: usize = 16;
    const DEEP: usize = 24;
    let one = |low: bool| {
        let (length, across) = if low { (w, h) } else { (h, w) };
        let (fade, most) = if low { (23.0 * s, 0.118) } else { (20.0 * s, 0.062) };
        let depth = ((3.5 * fade) as usize).min(across);
        let colours: Vec<[f32; 3]> = (0..ALONG)
            .map(|n| {
                let (mut sum, mut count) = ([0.0f32; 3], 0.0f32);
                for a in (n * length / ALONG..(n + 1) * length / ALONG).step_by(8) {
                    for d in (across - depth..across).step_by(8) {
                        let p = if low { src[d * w + a] } else { src[a * w + d] };
                        for (s, shift) in sum.iter_mut().zip([16, 8, 0]) {
                            *s += (p >> shift & 0xFF) as f32;
                        }
                        count += 1.0;
                    }
                }
                let max = sum[0].max(sum[1]).max(sum[2]).max(1.0);
                // What is nearly black gives hardly any light.
                let power = (max / count.max(1.0) / 64.0).min(1.0);
                sum.map(|v| (v / max).powi(2) * power)
            })
            .collect();
        let (pw, ph) = if low { (ALONG, DEEP) } else { (DEEP, ALONG) };
        let mut px = Vec::with_capacity(pw * ph);
        for y in 0..ph {
            for x in 0..pw {
                let (a, d) = if low { (x, y) } else { (y, x) };
                let away = (1.0 - (d as f32 + 0.5) / DEEP as f32) * depth as f32;
                let v = 255.0 * most * (-away / fade).exp();
                px.push(colours[a].iter().fold(0, |p, c| p << 8 | (c * v) as u32));
            }
        }
        let at = D2D_RECT_F { left: if low { 0.0 } else { (w - depth) as f32 }, top: if low { (h - depth) as f32 } else { 0.0 }, right: w as f32, bottom: h as f32 };
        Part { at, w: pw as u32, px }
    };
    vec![one(true), one(false)]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_rim_bends_the_picture_and_leaves_the_inside_alone() {
        for s in [1.0, 1.25, 1.5, 2.0] {
            // Black, and white from 12 px (at 100%) inside the left side on.
            let (w, h) = ((200.0 * s) as usize, (160.0 * s) as usize);
            let src: Vec<u32> = (0..w * h).map(|n| if (n % w) as f32 >= 12.0 * s { 0xFFFFFF } else { 0 }).collect();
            let parts = rim(&src, w, h, s);
            let left = &parts[4];
            let row = &left.px[(20.0 * s) as usize * left.w as usize..][..left.w as usize];
            // The white from inside shows near the edge, where the screen itself is black.
            assert!(row[(3.0 * s) as usize] & 0xFF > 150, "{s} {:X?}", row);
            assert_eq!(row[left.w as usize - 1], 0, "{s}");
            // Turned upside down it is the same: no side is a pixel wider than another.
            assert!(parts[2].px.iter().zip(parts[3].px.iter().rev()).all(|(a, b)| a >> 24 == b >> 24), "{s}");
            assert!(parts.iter().all(|p| p.at.right <= w as f32 && p.at.bottom <= h as f32 && p.px.len() % p.w as usize == 0));
        }
    }

    #[test]
    fn the_line_of_light_goes_round_the_corners_unbroken() {
        for s in [1.0, 1.25, 1.5, 2.0] {
            // Every way round a corner, as far inside as the line is brightest.
            let at = |deg: f32, lit| {
                let (r, a) = (8.0 * s, deg.to_radians());
                bend(r - (r - 0.8 * s) * a.cos(), r - (r - 0.8 * s) * a.sin(), lit, s)
            };
            for deg in 1..90 {
                assert!([true, false].iter().all(|&lit| at(deg as f32, lit).line > 0.23 && at(deg as f32, lit).lens > 0.99), "{s} {deg}");
            }
            assert!(at(45.0, true).line > 0.9 && at(45.0, false).line < 0.35, "{s}");
        }
    }
}
