//! Which look the menu has, and the parts of "living light": the light under the pointer and the lit edges.

use std::cell::Cell;
use std::ffi::c_void;
use std::mem::ManuallyDrop;

use windows::Foundation::Numerics::{Matrix3x2, Vector2};
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW};
use windows::Win32::UI::WindowsAndMessaging::{SPI_GETHIGHCONTRAST, SystemParametersInfoW};
use windows::core::{Interface, Result};

use crate::config::{Animation, Look};

thread_local! {
    /// The choice in the tray menu.
    static CHOSEN: Cell<Look> = const { Cell::new(Look::Light) };
    static ANIMATION: Cell<Animation> = const { Cell::new(Animation::On) };
    /// The look in use, as of the last `refresh`.
    static LOOK: Cell<Look> = const { Cell::new(Look::Light) };
}

pub fn chosen() -> Look {
    CHOSEN.get()
}

/// The open menu does not change; the next one asks when it opens (`refresh`).
pub fn choose(look: Look) {
    CHOSEN.set(look);
    refresh();
}

pub fn animation() -> Animation {
    ANIMATION.get()
}

pub fn animate(on: Animation) {
    ANIMATION.set(on);
}

pub fn look() -> Look {
    LOOK.get()
}

/// Is it living light?
pub fn on() -> bool {
    look() == Look::Light
}

/// Before a menu opens: in a contrast theme it is the plain look, which brings no colours of its own.
pub fn refresh() {
    LOOK.set(match chosen() {
        _ if contrast_theme() => Look::Frosted,
        // Where "Aquarium" cannot be drawn this is what is seen.
        Look::Aquarium => Look::Light,
        look => look,
    });
}

pub fn contrast_theme() -> bool {
    let mut hc = HIGHCONTRASTW { cbSize: size_of::<HIGHCONTRASTW>() as u32, ..Default::default() };
    // SAFETY: a valid struct of the size it names.
    let asked = unsafe { SystemParametersInfoW(SPI_GETHIGHCONTRAST, hc.cbSize, Some(&mut hc as *mut _ as *mut c_void), Default::default()) };
    asked.is_ok() && hc.dwFlags.contains(HCF_HIGHCONTRASTON)
}

/// Width of the edges, px.
pub fn pen(scale: f32) -> f32 {
    if look() == Look::Frosted { 1.0 } else { scale.floor().max(1.0) }
}

pub(super) fn luminance(c: [f32; 3]) -> f32 {
    let f = |v: f32| if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) };
    0.2126 * f(c[0]) + 0.7152 * f(c[1]) + 0.0722 * f(c[2])
}

/// The colour as light: as bright as it may be with white text on it, which then has 4.9:1.
pub fn lamp(c: [f32; 3]) -> D2D1_COLOR_F {
    let at = |k: f32| c.map(|v| (v * k).min(1.0));
    let mut k = 2.0;
    while k > 0.05 && luminance(at(k)) > 0.165 {
        k -= 0.02;
    }
    let [r, g, b] = at(k);
    D2D1_COLOR_F { r, g, b, a: 1.0 }
}

/// The main colour of an icon: the strongest of twelve hues, without the grey in it. `None`: it has no colour. Pixels are BGRA.
fn hue(pixels: &[u32]) -> Option<D2D1_COLOR_F> {
    let mut hues = [[0.0f32; 4]; 12];
    for p in pixels.iter().filter(|&&p| p >> 24 >= 128) {
        let c = [16, 8, 0].map(|s| (p >> s & 0xFF) as f32);
        let (max, min) = (c[0].max(c[1]).max(c[2]), c[0].min(c[1]).min(c[2]));
        let k = max - min;
        if k < 30.0 {
            continue;
        }
        let h = if max == c[0] { (c[1] - c[2]) / k + 6.0 } else if max == c[1] { (c[2] - c[0]) / k + 2.0 } else { (c[0] - c[1]) / k + 4.0 };
        let sum = &mut hues[(h * 2.0) as usize % 12];
        for (s, v) in sum.iter_mut().zip(c.map(|v| v * k).into_iter().chain([k])) {
            *s += v;
        }
    }
    let best = hues.into_iter().max_by(|a, b| a[3].total_cmp(&b[3])).filter(|h| h[3] > 0.0)?;
    let c = [0, 1, 2].map(|i| best[i] / best[3] / 255.0);
    let grey = c[0].min(c[1]).min(c[2]) * 0.6;
    Some(lamp(c.map(|v| v - grey)))
}

/// `hue` of an icon.
pub fn of(icon: HBITMAP) -> Option<D2D1_COLOR_F> {
    hue(&pixels(icon).0)
}

/// The pixels of an icon, BGRA from the top row down, and its width.
pub fn pixels(icon: HBITMAP) -> (Vec<u32>, usize) {
    let mut b = BITMAP::default();
    // SAFETY: a live bitmap, a valid header and a buffer of the size it names.
    unsafe {
        GetObjectW(icon.into(), size_of::<BITMAP>() as i32, Some(&mut b as *mut _ as *mut c_void));
        let mut px = vec![0u32; (b.bmWidth * b.bmHeight) as usize];
        let header = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: b.bmWidth, biHeight: -b.bmHeight, biPlanes: 1, biBitCount: 32, ..Default::default() };
        let dc = GetDC(None);
        GetDIBits(dc, icon, 0, b.bmHeight as u32, Some(px.as_mut_ptr().cast()), &mut BITMAPINFO { bmiHeader: header, ..Default::default() }, DIB_RGB_COLORS);
        ReleaseDC(None, dc);
        (px, b.bmWidth as usize)
    }
}

pub fn white(a: f32) -> D2D1_COLOR_F {
    D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a }
}

fn stops(t: &ID2D1RenderTarget, s: &[(f32, D2D1_COLOR_F)]) -> Result<ID2D1GradientStopCollection> {
    let s: Vec<_> = s.iter().map(|&(position, color)| D2D1_GRADIENT_STOP { position, color }).collect();
    // SAFETY: a creation call.
    unsafe { t.CreateGradientStopCollection(&s, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP) }
}

/// A grey (1 is white) from `from` to `to`, with its alphas on the way.
pub fn line(t: &ID2D1RenderTarget, grey: f32, from: (f32, f32), to: (f32, f32), a: &[(f32, f32)]) -> Result<ID2D1LinearGradientBrush> {
    let s = stops(t, &a.iter().map(|&(p, a)| (p, D2D1_COLOR_F { r: grey, g: grey, b: grey, a })).collect::<Vec<_>>())?;
    let p = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES { startPoint: Vector2 { x: from.0, y: from.1 }, endPoint: Vector2 { x: to.0, y: to.1 } };
    // SAFETY: a creation call.
    unsafe { t.CreateLinearGradientBrush(&p, None, &s) }
}

/// How bright the edge is where a row and its list meet: both end there with the same.
pub const JOINT: f32 = 0.36;

/// On how many px at 100% the light fades towards a joint: in the row whose list is open, and in the row of that list beside it.
pub const FADE: (f32, f32) = (64.0, 32.0);

/// The shading of a control from top to bottom, at rest and under the pointer, where nothing of it gets darker.
pub const SHADE: [[(f32, f32); 4]; 2] = [[(0.0, 0.105), (0.5, 0.06), (0.6, 0.05), (1.0, 0.12)], [(0.0, 0.105), (0.5, 0.09), (0.75, 0.084), (1.0, 0.12)]];

/// A list lies over the panel, or over another list, and its glass is darker for that. Towards it the open row takes on its
/// tone: black of 0.25 at the joint. Measured over stripes, a gradient and white: 0.23 to 0.29.
pub fn dusk(t: &ID2D1RenderTarget, joint: f32, left: bool, sc: f32) -> Result<ID2D1LinearGradientBrush> {
    line(t, 0.0, (joint, 0.0), (joint + if left { FADE.0 } else { -FADE.0 } * sc, 0.0), &EIGHTHS.map(|p| (p, 0.25 * (1.0 - eased(p)))))
}

/// Where a fade takes its stops, and its curve: without a bend at either end, which one would see as a line.
const EIGHTHS: [f32; 9] = [0.0, 0.125, 0.25, 0.375, 0.5, 0.625, 0.75, 0.875, 1.0];
fn eased(p: f32) -> f32 {
    p * p * (3.0 - 2.0 * p)
}

/// How much of the light is left at `x`. `ends`: on how many px it fades at the left and the right side, 0 where nothing joins.
fn left_of(r: D2D_RECT_F, ends: [f32; 2], x: f32) -> f32 {
    let one = |d: f32, end: f32| if end > 0.0 { eased((d / end).clamp(0.0, 1.0)) } else { 1.0 };
    one(x - r.left, ends[0]).min(one(r.right - x, ends[1]))
}

/// Draws, fading towards the joints.
pub fn faded(t: &ID2D1RenderTarget, r: D2D_RECT_F, ends: [f32; 2], draw: impl FnOnce()) -> Result<()> {
    if ends == [0.0; 2] {
        draw();
        return Ok(());
    }
    let w = r.right - r.left;
    let mut at: Vec<f32> = EIGHTHS.iter().flat_map(|p| [p * ends[0] / w, 1.0 - p * ends[1] / w]).map(|p| p.clamp(0.0, 1.0)).collect();
    at.sort_by(f32::total_cmp);
    let mask = line(t, 1.0, (r.left, 0.0), (r.right, 0.0), &at.iter().map(|&p| (p, left_of(r, ends, r.left + p * w))).collect::<Vec<_>>())?;
    let mut p = D2D1_LAYER_PARAMETERS { contentBounds: r, maskTransform: Matrix3x2::identity(), opacity: 1.0, opacityBrush: ManuallyDrop::new(Some(mask.cast()?)), ..Default::default() };
    // SAFETY: drawing calls between BeginDraw and EndDraw; the brush is released once.
    unsafe {
        t.PushLayer(&p, None);
        draw();
        t.PopLayer();
        ManuallyDrop::drop(&mut p.opacityBrush);
    }
    Ok(())
}

/// The light in a row, to be drawn with `faded`, and on its edge, from `x` on; without a `hue` white. `control`: over its shading.
pub fn glow(t: &ID2D1RenderTarget, r: D2D_RECT_F, hue: Option<D2D1_COLOR_F>, x: f32, ends: [f32; 2], control: bool) -> Result<(ID2D1RadialGradientBrush, ID2D1Brush)> {
    let (w, h) = (r.right - r.left, r.bottom - r.top);
    let radial = |rx: f32, ry: f32, s: &[(f32, D2D1_COLOR_F)]| {
        let p = D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES { center: Vector2 { x, y: r.top + h / 2.0 }, gradientOriginOffset: Vector2::default(), radiusX: rx, radiusY: ry };
        // SAFETY: a creation call.
        unsafe { t.CreateRadialGradientBrush(&p, None, &stops(t, s)?) }
    };
    // A little white under the colour, or the far end of a dark row would not be seen.
    let over = |c: D2D1_COLOR_F, a: f32| {
        let (veil, whole) = (0.05 * (1.0 - a), a + 0.05 * (1.0 - a));
        let mix = |v: f32| (v * a + veil) / whole;
        D2D1_COLOR_F { r: mix(c.r), g: mix(c.g), b: mix(c.b), a: whole }
    };
    let (near, far) = if control { (0.035, 0.02) } else { (0.11, 0.06) };
    let fill = match hue {
        Some(c) => radial(3.9 * h, 1.5 * h, &[(0.0, over(c, 0.95)), (0.4, over(c, 0.62)), (1.0, over(c, 0.22))]),
        None => radial(0.7 * w, 0.7 * w, &[(0.0, white(near)), (1.0, white(far))]),
    }?;
    let k = hue.unwrap_or(white(1.0));
    let pale = |by: f32, a: f32| D2D1_COLOR_F { r: k.r + (1.0 - k.r) * by, g: k.g + (1.0 - k.g) * by, b: k.b + (1.0 - k.b) * by, a };
    let mix = |a: D2D1_COLOR_F, b: D2D1_COLOR_F, m: f32| D2D1_COLOR_F { r: a.r + (b.r - a.r) * m, g: a.g + (b.g - a.g) * m, b: a.b + (b.b - a.b) * m, a: a.a + (b.a - a.a) * m };
    let (near, mid) = if hue.is_some() { (0.95, 0.5) } else { (0.55, 0.35) };
    let parts = [(0.0, pale(0.65, near)), (0.5, pale(0.4, mid)), (1.0, white(0.22))];
    let edge = if ends == [0.0; 2] {
        radial(0.7 * w, 0.7 * w, &parts)?.cast()?
    } else {
        // The same along the row, on its way to `JOINT`.
        const STEPS: usize = 32;
        let at = |n: usize| {
            let p = n as f32 / STEPS as f32;
            let d = ((p * w + r.left - x).abs() / (0.7 * w)).min(1.0) * 2.0;
            let c = if d < 1.0 { mix(parts[0].1, parts[1].1, d) } else { mix(parts[1].1, parts[2].1, d - 1.0) };
            (p, mix(white(JOINT), c, left_of(r, ends, r.left + p * w)))
        };
        let s = stops(t, &(0..=STEPS).map(at).collect::<Vec<_>>())?;
        let p = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES { startPoint: Vector2 { x: r.left, y: 0.0 }, endPoint: Vector2 { x: r.right, y: 0.0 } };
        // SAFETY: a creation call.
        unsafe { t.CreateLinearGradientBrush(&p, None, &s)?.cast()? }
    };
    Ok((fill, edge))
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
    use windows::Win32::Graphics::Imaging::*;
    use windows::Win32::System::Com::*;

    #[test]
    fn the_light_near_a_joint_keeps_its_size_and_ends_softly() {
        let (w, h) = (324u32, 32u32);
        // The colours of the middle line, with the pointer at `x`.
        let line = |x: f32, ends: [f32; 2]| -> Vec<u8> {
            // SAFETY: COM of this thread, a target of our own, a buffer of its size.
            unsafe {
                let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
                let wic: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).unwrap();
                let bmp = wic.CreateBitmap(w, h, &GUID_WICPixelFormat32bppPBGRA, WICBitmapCacheOnLoad).unwrap();
                let format = D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED };
                let props = D2D1_RENDER_TARGET_PROPERTIES { r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE, pixelFormat: format, dpiX: 96.0, dpiY: 96.0, ..Default::default() };
                let d2d: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None).unwrap();
                let t = d2d.CreateWicBitmapRenderTarget(&bmp, &props).unwrap();
                let r = D2D_RECT_F { left: 0.0, top: 0.0, right: w as f32, bottom: h as f32 };
                t.BeginDraw();
                let (fill, _) = glow(&t, r, Some(lamp([1.0, 0.8, 0.2])), x, ends, false).unwrap();
                faded(&t, r, ends, || t.FillRectangle(&r, &fill)).unwrap();
                t.EndDraw(None, None).unwrap();
                let mut px = vec![0u8; (w * h * 4) as usize];
                bmp.CopyPixels(std::ptr::null(), w * 4, &mut px).unwrap();
                (0..w).map(|x| px[((h / 2 * w + x) * 4 + 2) as usize]).collect()
            }
        };
        for x in [20.0, 240.0, 318.0] {
            let (free, joined) = (line(x, [0.0; 2]), line(x, [0.0, 64.0]));
            assert!(free[..260] == joined[..260], "{x}: the light beyond the fade is the same");
            assert!(joined[323] <= 3 && joined.windows(2).all(|p| p[0].abs_diff(p[1]) <= 5), "{x}: {joined:?}");
        }
    }

    #[test]
    fn no_part_of_a_control_gets_darker_under_the_pointer() {
        let at = |s: &[(f32, f32); 4], p: f32| s.windows(2).find(|s| p <= s[1].0).map(|s| s[0].1 + (s[1].1 - s[0].1) * (p - s[0].0) / (s[1].0 - s[0].0)).unwrap();
        assert!((0..=100).map(|p| p as f32 / 100.0).all(|p| at(&SHADE[1], p) >= at(&SHADE[0], p)));
    }

    #[test]
    fn white_text_stays_readable_on_the_light_of_any_icon() {
        let contrast = |c: D2D1_COLOR_F| 1.05 / (luminance([c.r, c.g, c.b]) + 0.05);
        for c in [0xFFFFC83Du32, 0xFFFFFF40, 0xFFE81123, 0xFF0078D4, 0xFF00FF00, 0xFF00FFFF, 0xFF201040] {
            let l = hue(&[c; 16]).unwrap();
            assert!(contrast(l) >= 4.8, "{c:X} {l:?}");
        }
        // Mostly grey with a red mark: red. Without any colour, or see-through: none.
        let l = hue(&[[0xFF808080; 90], [0xFFD03020; 90]].concat()).unwrap();
        assert!(l.r > 2.0 * l.g && l.r > 2.0 * l.b, "{l:?}");
        assert!(hue(&[0xFFF0F0F0, 0xFF101010, 0x10FF0000]).is_none());
    }
}
