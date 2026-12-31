//! The layers of the window: the live picture, blurred and coloured by Windows, under the panel and under each list at rest; our own
//! drawing above. Changes are handed to Windows together, when the thread next looks at its messages.

use windows::Foundation::Numerics::{Vector2, Vector3};
use windows::Foundation::{IPropertyValue, PropertyValue};
use windows::Graphics::Effects::{IGraphicsEffect, IGraphicsEffect_Impl, IGraphicsEffectSource, IGraphicsEffectSource_Impl};
use windows::System::DispatcherQueueController;
use windows::UI::Composition::Desktop::DesktopWindowTarget;
use windows::UI::Composition::{CompositionBrush, CompositionEffectSourceParameter, CompositionStretch, Compositor, ContainerVisual, RectangleClip, SpriteVisual};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct2D::CLSID_D2D1ColorMatrix;
use windows::Win32::Graphics::Direct2D::Common::D2D1_ALPHA_MODE_PREMULTIPLIED;
use windows::Win32::Graphics::Dwm::DWMWA_USE_HOSTBACKDROPBRUSH;
use windows::Win32::Graphics::Dxgi::IDXGISwapChain2;
use windows::Win32::System::WinRT::Composition::{ICompositorDesktopInterop, ICompositorInterop};
use windows::Win32::System::WinRT::Graphics::Direct2D::{GRAPHICS_EFFECT_PROPERTY_MAPPING, IGraphicsEffectD2D1Interop, IGraphicsEffectD2D1Interop_Impl};
use windows::Win32::System::WinRT::{CreateDispatcherQueueController, DQTAT_COM_NONE, DQTYPE_THREAD_CURRENT, DispatcherQueueOptions};
use windows::core::*;

use super::attempt;
use super::motion::Box4;
use super::tone::Tone;
use crate::ui::panel::dwm_set;

const BEHIND: &HSTRING = h!("behind");

/// Colour matrix effects of Direct2D, one after the other, each result cut to 0..1. The first gets the picture behind the window.
#[implement(IGraphicsEffect, IGraphicsEffectSource, IGraphicsEffectD2D1Interop)]
struct Matrices(Vec<[f32; 20]>);

/// Each channel by itself: times `gain` and plus `add`.
fn matrix((gain, add): ([f32; 3], [f32; 3])) -> [f32; 20] {
    let mut m = [0.0; 20];
    for i in 0..3 {
        (m[i * 5], m[16 + i]) = (gain[i], add[i]);
    }
    m[15] = 1.0;
    m
}

impl IGraphicsEffectSource_Impl for Matrices_Impl {}

impl IGraphicsEffect_Impl for Matrices_Impl {
    fn Name(&self) -> Result<HSTRING> {
        Ok(HSTRING::new())
    }
    fn SetName(&self, _: &HSTRING) -> Result<()> {
        Ok(())
    }
}

impl IGraphicsEffectD2D1Interop_Impl for Matrices_Impl {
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
            0 => PropertyValue::CreateSingleArray(self.0.last().map_or(&[], |m| &m[..])),
            1 => PropertyValue::CreateUInt32(D2D1_ALPHA_MODE_PREMULTIPLIED.0 as u32),
            _ => PropertyValue::CreateBoolean(true),
        }?
        .cast()
    }
    fn GetSource(&self, _: u32) -> Result<IGraphicsEffectSource> {
        match self.0.split_last() {
            Some((_, before)) if !before.is_empty() => {
                let before: IGraphicsEffect = Matrices(before.to_vec()).into();
                before.cast()
            }
            _ => CompositionEffectSourceParameter::Create(BEHIND)?.cast(),
        }
    }
    fn GetSourceCount(&self) -> Result<u32> {
        Ok(1)
    }
}

/// The live picture under one sheet.
struct Under {
    visual: SpriteVisual,
    clip: RectangleClip,
}

pub struct Stage {
    compositor: Compositor,
    _target: DesktopWindowTarget,
    root: ContainerVisual,
    panel: Under,
    lists: Vec<(u64, Under)>,
    /// None: transparency is off, there is no live picture.
    brush: Option<CompositionBrush>,
    top: Option<SpriteVisual>,
}

/// What the layers of a thread need, once for its whole life.
pub fn queue() -> Result<DispatcherQueueController> {
    let options = DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_NONE };
    // SAFETY: a creation call; the queue lives on this thread, which looks at its messages.
    attempt(|| unsafe { CreateDispatcherQueueController(options) })
}

impl Stage {
    pub fn new(hwnd: HWND) -> Result<Stage> {
        let compositor = attempt(Compositor::new)?;
        attempt(|| dwm_set(hwnd, DWMWA_USE_HOSTBACKDROPBRUSH, 1))?;
        let interop: ICompositorDesktopInterop = compositor.cast()?;
        // SAFETY: our own window.
        let _target = attempt(|| unsafe { interop.CreateDesktopWindowTarget(hwnd, false) })?;
        let root = attempt(|| compositor.CreateContainerVisual())?;
        let panel = under(&compositor)?;
        root.Children()?.InsertAtBottom(&panel.visual)?;
        _target.SetRoot(&root)?;
        Ok(Stage { compositor, _target, root, panel, lists: vec![], brush: None, top: None })
    }

    /// The colours of one opening.
    pub fn colour(&mut self, tone: &Tone) -> Result<()> {
        self.brush = None;
        if !tone.solid {
            let effect: IGraphicsEffect = Matrices(tone.steps().map(matrix).to_vec()).into();
            let brush = attempt(|| self.compositor.CreateEffectFactory(&effect))?;
            let brush = attempt(|| brush.CreateBrush())?;
            let behind = attempt(|| self.compositor.CreateHostBackdropBrush())?;
            brush.SetSourceParameter(BEHIND, &behind)?;
            self.brush = Some(brush.cast()?);
        }
        Ok(())
    }

    /// Where the live picture lies, in px of the window, with its corner: under the panel, and under each of these lists.
    pub fn show(&mut self, panel: (Box4, f32), lists: &[(u64, Box4, f32)]) -> Result<()> {
        let lists = if self.brush.is_some() { lists } else { &[] };
        match &self.brush {
            Some(b) => put(&self.panel, b, panel.0, panel.1)?,
            None => self.panel.visual.SetIsVisible(false)?,
        }
        let all = self.root.Children()?;
        for (_, gone) in self.lists.extract_if(.., |(id, _)| !lists.iter().any(|l| l.0 == *id)) {
            all.Remove(&gone.visual)?;
        }
        for &(id, at, corner) in lists {
            if !self.lists.iter().any(|l| l.0 == id) {
                let new = under(&self.compositor)?;
                all.InsertAbove(&new.visual, &self.panel.visual)?;
                self.lists.push((id, new));
            }
            if let (Some((_, u)), Some(b)) = (self.lists.iter().find(|l| l.0 == id), &self.brush) {
                put(u, b, at, corner)?;
            }
        }
        Ok(())
    }

    /// Our own drawing, at `at` in the window, takes the place of the one before in one step.
    pub fn picture(&mut self, chain: &IDXGISwapChain2, at: RECT) -> Result<()> {
        let interop: ICompositorInterop = self.compositor.cast()?;
        // SAFETY: a live swap chain.
        let surface = attempt(|| unsafe { interop.CreateCompositionSurfaceForSwapChain(chain) })?;
        let brush = attempt(|| self.compositor.CreateSurfaceBrushWithSurface(&surface))?;
        brush.SetStretch(CompositionStretch::None)?;
        brush.SetHorizontalAlignmentRatio(0.0)?;
        brush.SetVerticalAlignmentRatio(0.0)?;
        let new = attempt(|| self.compositor.CreateSpriteVisual())?;
        new.SetOffset(Vector3 { x: at.left as f32, y: at.top as f32, z: 0.0 })?;
        new.SetSize(Vector2 { x: (at.right - at.left) as f32, y: (at.bottom - at.top) as f32 })?;
        new.SetBrush(&brush)?;
        let all = self.root.Children()?;
        all.InsertAtTop(&new)?;
        if let Some(old) = self.top.replace(new) {
            all.Remove(&old)?;
        }
        Ok(())
    }
}

fn under(c: &Compositor) -> Result<Under> {
    let visual = attempt(|| c.CreateSpriteVisual())?;
    let clip = attempt(|| c.CreateRectangleClip())?;
    visual.SetClip(&clip)?;
    Ok(Under { visual, clip })
}

fn put(u: &Under, brush: &CompositionBrush, [x, y, w, h]: Box4, corner: f32) -> Result<()> {
    u.visual.SetBrush(brush)?;
    u.visual.SetOffset(Vector3 { x, y, z: 0.0 })?;
    u.visual.SetSize(Vector2 { x: w, y: h })?;
    u.clip.SetRight(w)?;
    u.clip.SetBottom(h)?;
    let r = Vector2 { x: corner, y: corner };
    u.clip.SetTopLeftRadius(r)?;
    u.clip.SetTopRightRadius(r)?;
    u.clip.SetBottomLeftRadius(r)?;
    u.clip.SetBottomRightRadius(r)?;
    u.visual.SetIsVisible(true)
}
