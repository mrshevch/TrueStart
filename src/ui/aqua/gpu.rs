//! The graphics card: the device, pictures, and one pass of a shader. Knows nothing of menus.

use std::cell::RefCell;

use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::Direct3D::*;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::*;
use windows::core::*;

use super::motion::Box4;
use super::{attempt, made};

/// One sheet, drop or capsule: `Shape` in `water.hlsl`, field for field.
#[repr(C)]
#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct Shape {
    pub at: Box4,
    pub form: Box4,
    pub tint: Box4,
    pub glow: Box4,
    pub cast: Box4,
    pub more: Box4,
    pub root: Box4,
    pub wave: Box4,
    pub bead: Box4,
    pub off: Box4,
    pub dyed: Box4,
    pub lens: Box4,
    pub oil: Box4,
    pub tap: Box4,
}

/// How many shapes one pass can take, and how many places of the live picture.
pub const SHAPES: usize = 24;
pub const LIVES: usize = 12;

/// `Frame` in `water.hlsl`.
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Frame {
    pub size: [f32; 2],
    pub px: f32,
    pub count: i32,
    pub origin: [f32; 2],
    pub light: f32,
    pub dim: f32,
    pub on: Box4,
    pub on_corner: f32,
    pub lives: i32,
    pub ink: [f32; 2],
    pub mean: Box4,
    pub span: Box4,
    pub above: Box4,
    pub below: Box4,
    pub cap: Box4,
    pub live: [Box4; LIVES],
    pub shapes: [Shape; SHAPES],
}

/// `Words` in `water.hlsl`.
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Page {
    pub place: Box4,
    pub text: Box4,
}

#[derive(Clone, Copy)]
pub enum Pass {
    Down,
    Ground,
    Glass,
    Rims,
    Aqua,
    Last,
    Wipe,
    Word,
}

/// In the order of `Pass`. Made from `water.hlsl`: see AGENT.md.
const SHADERS: [&[u8]; 8] = [
    include_bytes!("down.cso"),
    include_bytes!("ground.cso"),
    include_bytes!("glass.cso"),
    include_bytes!("rims.cso"),
    include_bytes!("aqua.cso"),
    include_bytes!("last.cso"),
    include_bytes!("wipe.cso"),
    include_bytes!("word.cso"),
];

pub const FORMAT: DXGI_FORMAT = DXGI_FORMAT_B8G8R8A8_UNORM;

/// A picture on the card that can be drawn on and read.
#[derive(Clone)]
pub struct Pic {
    pub tex: ID3D11Texture2D,
    pub seen: ID3D11ShaderResourceView,
    pub target: ID3D11RenderTargetView,
    pub w: u32,
    pub h: u32,
}

/// The timer of one frame.
struct Watch {
    whole: ID3D11Query,
    ends: [ID3D11Query; 2],
}

pub struct Gpu {
    pub dev: ID3D11Device,
    pub ctx: ID3D11DeviceContext,
    pub factory: IDXGIFactory2,
    pub d2: ID2D1DeviceContext,
    pub dw: IDWriteFactory,
    vs: ID3D11VertexShader,
    ps: Vec<ID3D11PixelShader>,
    frame: ID3D11Buffer,
    page: ID3D11Buffer,
    linear: ID3D11SamplerState,
    cut: ID3D11RasterizerState,
    /// Put over, take away.
    blend: [ID3D11BlendState; 2],
    watches: Vec<Watch>,
    turn: RefCell<usize>,
}

/// Windows draws on the processor there: no look for it.
fn software(d: &DXGI_ADAPTER_DESC1) -> bool {
    d.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 != 0 || (d.VendorId, d.DeviceId) == (0x1414, 0x8C)
}

impl Gpu {
    /// Fails where only the processor draws, except in tests, which all run there.
    pub fn new(wake: HANDLE) -> Result<Gpu> {
        let kind = if cfg!(test) { D3D_DRIVER_TYPE_WARP } else { D3D_DRIVER_TYPE_HARDWARE };
        // One thread of the driver less: half of the processor time.
        let flags = D3D11_CREATE_DEVICE_BGRA_SUPPORT | D3D11_CREATE_DEVICE_PREVENT_INTERNAL_THREADING_OPTIMIZATIONS;
        let (mut dev, mut ctx) = (None, None);
        // SAFETY: creation calls with descriptions and out pointers that outlive them.
        unsafe {
            attempt(|| D3D11CreateDevice(None, kind, HMODULE::default(), flags, Some(&[D3D_FEATURE_LEVEL_11_0]), D3D11_SDK_VERSION, Some(&mut dev), None, Some(&mut ctx)))?;
            let (dev, ctx) = (dev.ok_or(E_POINTER)?, ctx.ok_or(E_POINTER)?);
            let dxgi: IDXGIDevice = dev.cast()?;
            let adapter: IDXGIAdapter1 = attempt(|| dxgi.GetAdapter())?.cast()?;
            if !cfg!(test) && software(&adapter.GetDesc1()?) {
                return Err(DXGI_ERROR_UNSUPPORTED.into());
            }
            if !wake.is_invalid() {
                attempt(|| dev.cast::<ID3D11Device4>()?.RegisterDeviceRemovedEvent(wake))?;
            }
            let factory = attempt(|| adapter.GetParent())?;
            let vs = made(|v| dev.CreateVertexShader(include_bytes!("vs.cso"), None, Some(v)))?;
            let ps = SHADERS.iter().map(|code| made(|p| dev.CreatePixelShader(code, None, Some(p)))).collect::<Result<_>>()?;
            let buffer = |size: usize| {
                let d = D3D11_BUFFER_DESC {
                    ByteWidth: size as u32,
                    Usage: D3D11_USAGE_DYNAMIC,
                    BindFlags: D3D11_BIND_CONSTANT_BUFFER.0 as u32,
                    CPUAccessFlags: D3D11_CPU_ACCESS_WRITE.0 as u32,
                    ..Default::default()
                };
                made(|b| dev.CreateBuffer(&d, None, Some(b)))
            };
            let (frame, page) = (buffer(size_of::<Frame>())?, buffer(size_of::<Page>())?);
            let clamp = D3D11_TEXTURE_ADDRESS_CLAMP;
            let d = D3D11_SAMPLER_DESC { Filter: D3D11_FILTER_MIN_MAG_MIP_LINEAR, AddressU: clamp, AddressV: clamp, AddressW: clamp, MaxLOD: f32::MAX, ..Default::default() };
            let linear = made(|s| dev.CreateSamplerState(&d, Some(s)))?;
            let d = D3D11_RASTERIZER_DESC { FillMode: D3D11_FILL_SOLID, CullMode: D3D11_CULL_NONE, ScissorEnable: true.into(), DepthClipEnable: true.into(), ..Default::default() };
            let cut = made(|r| dev.CreateRasterizerState(&d, Some(r)))?;
            let blend = |src| {
                let mut d = D3D11_BLEND_DESC::default();
                d.RenderTarget[0] = D3D11_RENDER_TARGET_BLEND_DESC {
                    BlendEnable: true.into(),
                    SrcBlend: src,
                    DestBlend: D3D11_BLEND_INV_SRC_ALPHA,
                    BlendOp: D3D11_BLEND_OP_ADD,
                    SrcBlendAlpha: src,
                    DestBlendAlpha: D3D11_BLEND_INV_SRC_ALPHA,
                    BlendOpAlpha: D3D11_BLEND_OP_ADD,
                    RenderTargetWriteMask: D3D11_COLOR_WRITE_ENABLE_ALL.0 as u8,
                };
                made(|b| dev.CreateBlendState(&d, Some(b)))
            };
            let blend = [blend(D3D11_BLEND_ONE)?, blend(D3D11_BLEND_ZERO)?];
            let query = |q| made(|v| dev.CreateQuery(&D3D11_QUERY_DESC { Query: q, MiscFlags: 0 }, Some(v)));
            let watch = || Ok(Watch { whole: query(D3D11_QUERY_TIMESTAMP_DISJOINT)?, ends: [query(D3D11_QUERY_TIMESTAMP)?, query(D3D11_QUERY_TIMESTAMP)?] });
            let watches = (0..4).map(|_| watch()).collect::<Result<_>>()?;
            let d2f: ID2D1Factory1 = attempt(|| D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None))?;
            let d2 = attempt(|| d2f.CreateDevice(&dxgi))?;
            let d2 = attempt(|| d2.CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE))?;
            d2.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            let dw = attempt(|| DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED))?;
            Ok(Gpu { dev, ctx, factory, d2, dw, vs, ps, frame, page, linear, cut, blend, watches, turn: RefCell::new(0) })
        }
    }

    /// The driver has started again or the card is gone.
    pub fn lost(&self) -> bool {
        // SAFETY: a query.
        unsafe { self.dev.GetDeviceRemovedReason() }.is_err()
    }

    pub fn pic(&self, w: u32, h: u32) -> Result<Pic> {
        let d = D3D11_TEXTURE2D_DESC {
            Width: w.max(1),
            Height: h.max(1),
            MipLevels: 1,
            ArraySize: 1,
            Format: FORMAT,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Usage: D3D11_USAGE_DEFAULT,
            BindFlags: (D3D11_BIND_SHADER_RESOURCE.0 | D3D11_BIND_RENDER_TARGET.0) as u32,
            ..Default::default()
        };
        // SAFETY: a creation call.
        let tex = made(|t| unsafe { self.dev.CreateTexture2D(&d, None, Some(t)) })?;
        self.view(tex, d.Width, d.Height)
    }

    fn view(&self, tex: ID3D11Texture2D, w: u32, h: u32) -> Result<Pic> {
        // SAFETY: creation calls on a live texture.
        unsafe {
            let seen = made(|s| self.dev.CreateShaderResourceView(&tex, None, Some(s)))?;
            let target = made(|r| self.dev.CreateRenderTargetView(&tex, None, Some(r)))?;
            Ok(Pic { tex, seen, target, w, h })
        }
    }

    fn fill<T: Copy>(&self, buffer: &ID3D11Buffer, v: &T) -> Result<()> {
        let mut m = D3D11_MAPPED_SUBRESOURCE::default();
        // SAFETY: the buffer was made with the size of `T`; it is unmapped right after the copy.
        unsafe {
            self.ctx.Map(buffer, 0, D3D11_MAP_WRITE_DISCARD, 0, Some(&mut m))?;
            std::ptr::copy_nonoverlapping(v, m.pData.cast(), 1);
            self.ctx.Unmap(buffer, 0);
        }
        Ok(())
    }

    pub fn frame(&self, f: &Frame) -> Result<()> {
        self.fill(&self.frame, f)
    }

    pub fn page(&self, p: &Page) -> Result<()> {
        self.fill(&self.page, p)
    }

    /// Draws `to`, only within `cut`, from the pictures `from`.
    pub fn pass(&self, pass: Pass, from: &[&Pic], to: &ID3D11RenderTargetView, size: (u32, u32), cut: RECT) {
        let none: [Option<ID3D11ShaderResourceView>; 9] = Default::default();
        let from: Vec<_> = from.iter().map(|p| Some(p.seen.clone())).collect();
        let blend = match pass {
            Pass::Word => Some(&self.blend[0]),
            Pass::Wipe => Some(&self.blend[1]),
            _ => None,
        };
        let port = D3D11_VIEWPORT { TopLeftX: 0.0, TopLeftY: 0.0, Width: size.0 as f32, Height: size.1 as f32, MinDepth: 0.0, MaxDepth: 1.0 };
        // SAFETY: state and one triangle over the whole target; everything bound is kept alive by the context.
        unsafe {
            let c = &self.ctx;
            c.PSSetShaderResources(0, Some(&none));
            c.OMSetRenderTargets(Some(&[Some(to.clone())]), None);
            c.OMSetBlendState(blend, None, u32::MAX);
            c.PSSetShaderResources(0, Some(&from));
            c.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            c.VSSetShader(&self.vs, None);
            c.PSSetShader(&self.ps[pass as usize], None);
            c.PSSetSamplers(0, Some(&[Some(self.linear.clone())]));
            c.PSSetConstantBuffers(0, Some(&[Some(self.frame.clone()), Some(self.page.clone())]));
            c.RSSetViewports(Some(&[port]));
            c.RSSetState(&self.cut);
            c.RSSetScissorRects(Some(&[cut]));
            c.Draw(3, 0);
        }
    }

    pub fn copy(&self, from: &Pic, to: &Pic) {
        // SAFETY: two pictures of one size, not bound for writing at the same time.
        unsafe { self.ctx.CopyResource(&to.tex, &from.tex) };
    }

    pub fn clear(&self, p: &Pic, c: [f32; 4]) {
        // SAFETY: a live target.
        unsafe { self.ctx.ClearRenderTargetView(&p.target, &c) };
    }

    pub fn clock_in(&self) {
        let w = &self.watches[*self.turn.borrow() % self.watches.len()];
        // SAFETY: queries of this context; `clock_out` ends them.
        unsafe {
            self.ctx.Begin(&w.whole);
            self.ctx.End(&w.ends[0]);
        }
    }

    /// Ends the timer of this frame. Milliseconds the card needed for the one three frames ago, if it says so without waiting.
    pub fn clock_out(&self) -> Option<f32> {
        let mut turn = self.turn.borrow_mut();
        let n = self.watches.len();
        let w = &self.watches[*turn % n];
        // SAFETY: as above.
        unsafe {
            self.ctx.End(&w.ends[1]);
            self.ctx.End(&w.whole);
        }
        *turn += 1;
        if *turn < n {
            return None;
        }
        let w = &self.watches[*turn % n];
        let (mut whole, mut ends) = (D3D11_QUERY_DATA_TIMESTAMP_DISJOINT::default(), [0u64; 2]);
        let no_flush = D3D11_ASYNC_GETDATA_DONOTFLUSH.0 as u32;
        // SAFETY: buffers of the sizes these queries write. Not ready is a success that writes nothing: then the frequency stays 0.
        unsafe {
            self.ctx.GetData(&w.whole, Some((&raw mut whole).cast()), size_of_val(&whole) as u32, no_flush).ok()?;
            for (q, v) in w.ends.iter().zip(&mut ends) {
                self.ctx.GetData(q, Some((v as *mut u64).cast()), 8, no_flush).ok()?;
            }
        }
        (whole.Frequency > 0 && !whole.Disjoint.as_bool() && ends[1] > ends[0] && ends[0] > 0).then(|| (ends[1] - ends[0]) as f32 * 1000.0 / whole.Frequency as f32)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_card_that_is_the_processor_is_refused() {
        let card = |flags, vendor, device| software(&DXGI_ADAPTER_DESC1 { Flags: flags, VendorId: vendor, DeviceId: device, ..Default::default() });
        assert!(card(2, 0x10DE, 1) && card(0, 0x1414, 0x8C));
        assert!(!card(0, 0x10DE, 0x2684) && !card(0, 0x1414, 0x8D));
    }
}
