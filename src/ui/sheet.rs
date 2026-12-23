//! The glass of a popup menu: a window of ours under it. That of DWM rounds all corners of a window or none, and a list that
//! has grown out of its row needs both kinds.

use std::cell::OnceCell;
use std::mem::ManuallyDrop;

use windows::Foundation::Numerics::Vector2;
use windows::Foundation::{IPropertyValue, PropertyValue};
use windows::Graphics::Effects::{IGraphicsEffect, IGraphicsEffect_Impl, IGraphicsEffectSource, IGraphicsEffectSource_Impl};
use windows::System::DispatcherQueueController;
use windows::UI::Color;
use windows::UI::Composition::Desktop::DesktopWindowTarget;
use windows::UI::Composition::{CompositionBrush, CompositionEffectSourceParameter, Compositor, RectangleClip};
use windows::UI::ViewManagement::UISettings;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct2D::CLSID_D2D1ColorMatrix;
use windows::Win32::Graphics::Direct2D::Common::D2D1_ALPHA_MODE_PREMULTIPLIED;
use windows::Win32::Graphics::Dwm::DWMWA_USE_HOSTBACKDROPBRUSH;
use windows::Win32::System::WinRT::Composition::ICompositorDesktopInterop;
use windows::Win32::System::WinRT::Graphics::Direct2D::{GRAPHICS_EFFECT_PROPERTY_MAPPING, IGraphicsEffectD2D1Interop, IGraphicsEffectD2D1Interop_Impl};
use windows::Win32::System::WinRT::{CreateDispatcherQueueController, DQTAT_COM_NONE, DQTYPE_THREAD_CURRENT, DispatcherQueueOptions};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::*;

use super::panel::dwm_set;

/// How DWM's dark acrylic, that of the panel, colours the blurred picture behind a window: measured, with an error of at most
/// 0.5 of 255. The brightness moves by 64% towards a dark grey, the hue stays. A row for each of R, G, B, A and the constant.
const ACRYLIC: [f32; 20] = [
    0.808, -0.193, -0.193, 0.0, //
    -0.378, 0.621, -0.378, 0.0, //
    -0.070, -0.068, 0.931, 0.0, //
    0.0, 0.0, 0.0, 1.0, //
    0.2107, 0.2107, 0.2107, 0.0,
];

/// What the effect is applied to: the picture behind the window, blurred by DWM.
const BEHIND: &HSTRING = h!("behind");

/// The colour matrix effect of Direct2D, described for the compositor.
#[implement(IGraphicsEffect, IGraphicsEffectSource, IGraphicsEffectD2D1Interop)]
struct Matrix;

impl IGraphicsEffectSource_Impl for Matrix_Impl {}

impl IGraphicsEffect_Impl for Matrix_Impl {
    fn Name(&self) -> Result<HSTRING> {
        Ok(HSTRING::new())
    }
    fn SetName(&self, _: &HSTRING) -> Result<()> {
        Ok(())
    }
}

impl IGraphicsEffectD2D1Interop_Impl for Matrix_Impl {
    fn GetEffectId(&self) -> Result<GUID> {
        Ok(CLSID_D2D1ColorMatrix)
    }
    fn GetNamedPropertyMapping(&self, _: &PCWSTR, _: *mut u32, _: *mut GRAPHICS_EFFECT_PROPERTY_MAPPING) -> Result<()> {
        Err(E_NOTIMPL.into())
    }
    fn GetPropertyCount(&self) -> Result<u32> {
        Ok(3)
    }
    fn GetProperty(&self, index: u32) -> Result<IPropertyValue> {
        match index {
            0 => PropertyValue::CreateSingleArray(&ACRYLIC),
            1 => PropertyValue::CreateUInt32(D2D1_ALPHA_MODE_PREMULTIPLIED.0 as u32),
            _ => PropertyValue::CreateBoolean(true),
        }?
        .cast()
    }
    fn GetSource(&self, _: u32) -> Result<IGraphicsEffectSource> {
        CompositionEffectSourceParameter::Create(BEHIND)?.cast()
    }
    fn GetSourceCount(&self) -> Result<u32> {
        Ok(1)
    }
}

struct Glass {
    _queue: DispatcherQueueController,
    compositor: Compositor,
    interop: ICompositorDesktopInterop,
    acrylic: CompositionBrush,
    settings: UISettings,
}

impl Glass {
    fn new() -> Result<Glass> {
        let options = DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_NONE };
        // SAFETY: a creation call; the queue lives on this thread, which pumps messages.
        let _queue = unsafe { CreateDispatcherQueueController(options)? };
        let compositor = Compositor::new()?;
        let effect: IGraphicsEffect = Matrix.into();
        let acrylic = compositor.CreateEffectFactory(&effect)?.CreateBrush()?;
        acrylic.SetSourceParameter(BEHIND, &compositor.CreateHostBackdropBrush()?)?;
        Ok(Glass { _queue, interop: compositor.cast()?, acrylic: acrylic.cast()?, settings: UISettings::new()?, compositor })
    }

    fn brush(&self) -> Result<CompositionBrush> {
        // Settings > Accessibility > Transparency effects, or battery saver: the plain colour of acrylic.
        if !self.settings.AdvancedEffectsEnabled()? {
            return self.compositor.CreateColorBrushWithColor(Color { A: 255, R: 44, G: 44, B: 44 })?.cast();
        }
        Ok(self.acrylic.clone())
    }
}

thread_local! {
    /// Never dropped: at the end of the process its libraries may be gone before it.
    static GLASS: OnceCell<ManuallyDrop<Option<Glass>>> = const { OnceCell::new() };
}

fn with<R>(f: impl FnOnce(&Glass) -> Result<R>) -> Option<R> {
    GLASS.with(|g| f(g.get_or_init(|| ManuallyDrop::new(Glass::new().ok())).as_ref()?).ok())
}

/// Without it menus are opaque.
pub fn available() -> bool {
    with(|_| Ok(())).is_some()
}

/// The glass under one menu.
pub struct Sheet {
    hwnd: HWND,
    clip: RectangleClip,
    _target: DesktopWindowTarget,
    /// Its corners without a curve, from the top left, clockwise.
    pub square: [bool; 4],
}

impl Sheet {
    /// Hidden until `show`. `at` in screen px.
    pub fn new(at: RECT, radius: f32, square: [bool; 4]) -> Option<Sheet> {
        let (w, h) = (at.right - at.left, at.bottom - at.top);
        with(|g| {
            // SAFETY: a window class and a window of ours, destroyed in `drop`; registering the class again fails harmlessly.
            let hwnd = unsafe {
                let class = WNDCLASSW { lpfnWndProc: Some(on_sheet), lpszClassName: w!("TrueStart.Sheet"), ..Default::default() };
                RegisterClassW(&class);
                let ex = WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_NOREDIRECTIONBITMAP;
                CreateWindowExW(ex, class.lpszClassName, None, WS_POPUP, at.left, at.top, w, h, None, None, None, None)?
            };
            let build = || -> Result<_> {
                dwm_set(hwnd, DWMWA_USE_HOSTBACKDROPBRUSH, 1)?;
                let size = Vector2 { x: w as f32, y: h as f32 };
                let clip = g.compositor.CreateRectangleClipWithSides(0.0, 0.0, size.x, size.y)?;
                let visual = g.compositor.CreateSpriteVisual()?;
                visual.SetSize(size)?;
                visual.SetBrush(&g.brush()?)?;
                visual.SetClip(&clip)?;
                // SAFETY: our own window.
                let target = unsafe { g.interop.CreateDesktopWindowTarget(hwnd, false)? };
                target.SetRoot(&visual)?;
                Ok((clip, target))
            };
            let (clip, _target) = build().inspect_err(|_| {
                // SAFETY: the window created above.
                let _ = unsafe { DestroyWindow(hwnd) };
            })?;
            let mut sheet = Sheet { hwnd, clip, _target, square: [true; 4] };
            sheet.shape(radius, square);
            Ok(sheet)
        })
    }

    pub fn shape(&mut self, radius: f32, square: [bool; 4]) {
        let r = |i: usize| if square[i] { Vector2::default() } else { Vector2 { x: radius, y: radius } };
        let c = &self.clip;
        let _ = c.SetTopLeftRadius(r(0)).and_then(|_| c.SetTopRightRadius(r(1))).and_then(|_| c.SetBottomRightRadius(r(2))).and_then(|_| c.SetBottomLeftRadius(r(3)));
        self.square = square;
    }

    /// Right under `menu`.
    pub fn show(&self, menu: HWND) {
        // SAFETY: our own window and an open menu.
        unsafe {
            if !IsWindowVisible(self.hwnd).as_bool() {
                let _ = SetWindowPos(self.hwnd, Some(menu), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW);
            }
        }
    }
}

impl Drop for Sheet {
    fn drop(&mut self) {
        // SAFETY: our own window, on its thread.
        let _ = unsafe { DestroyWindow(self.hwnd) };
    }
}

unsafe extern "system" fn on_sheet(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        // The pointer and screen readers find the menu instead.
        WM_NCHITTEST => LRESULT(HTTRANSPARENT as isize),
        WM_GETOBJECT => LRESULT(0),
        // SAFETY: forwarding the message.
        _ => unsafe { DefWindowProcW(h, msg, wp, lp) },
    }
}
