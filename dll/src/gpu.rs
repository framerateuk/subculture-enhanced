//! Direct3D 11 behind the Glide calls: two buffers that keep their contents, one depth buffer, textures of 128x128.

use std::mem::size_of;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct3D::Fxc::D3DCompile;
use windows::Win32::Graphics::Direct3D::*;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::*;
use windows::core::{Interface, PCSTR, Result, s};

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Vertex {
    pub pos: [f32; 4],
    pub colour: [f32; 4],
    pub uv: [f32; 3],
}

/// `cbuffer Draw` of the shader.
#[repr(C)]
#[derive(Clone, Copy, PartialEq)]
pub struct Shade {
    pub constant: [f32; 4],
    pub fog_colour: [f32; 4],
    pub colour_mode: [u32; 4],
    pub alpha_mode: [u32; 4],
    pub more: [u32; 4],
    pub size: [f32; 4],
    pub fog: [f32; 64],
}

#[derive(Clone, Copy, PartialEq)]
pub struct Draw {
    pub shade: Shade,
    /// 0-7: never, less, equal, less or equal, greater, not equal, greater or equal, always
    pub depth_func: u32,
    pub depth_mask: bool,
    pub colour_mask: bool,
    pub texture: i32,
}

impl Draw {
    fn same(&self, o: &Draw) -> bool {
        // (asked for every triangle: byte by byte is much quicker)
        let raw = |s: &Shade| unsafe { std::slice::from_raw_parts((s as *const Shade).cast::<u8>(), size_of::<Shade>()) }.as_ptr_range();
        let (a, b) = (raw(&self.shade), raw(&o.shade));
        (self.texture, self.depth_func, self.depth_mask, self.colour_mask) == (o.texture, o.depth_func, o.depth_mask, o.colour_mask)
            && unsafe { std::slice::from_raw_parts(a.start, size_of::<Shade>()) == std::slice::from_raw_parts(b.start, size_of::<Shade>()) }
    }
    /// Drawn with a texture without holes every pixel is there, and covers what is behind it.
    fn covers(&self) -> bool {
        let s = &self.shade;
        let whole = s.alpha_mode[1] == 8 || s.alpha_mode[1] == 3 && s.alpha_mode[2] == 1 && s.constant[3] > 0.998;
        let shown = match s.more[0] {
            2 | 3 => s.more[1] == 255,
            4 | 5 => s.more[1] != 255,
            6 | 7 => true,
            _ => false,
        };
        self.colour_mask && s.size[2] == 0.0 && s.alpha_mode[0] == 3 && s.alpha_mode[3] == 1 && whole && shown
    }
}

impl Default for Draw {
    fn default() -> Draw {
        let shade = Shade { constant: [1.0; 4], fog_colour: [0.0; 4], colour_mode: [1, 0, 0, 2], alpha_mode: [1, 0, 0, 2], more: [7, 0, 0, 0], size: [128.0, 128.0, 0.0, 0.0], fog: [0.0; 64] };
        Draw { shade, depth_func: 7, depth_mask: false, colour_mask: true, texture: -1 }
    }
}

type Seen = (ID3D11Texture2D, ID3D11ShaderResourceView);
struct Buffer {
    tex: ID3D11Texture2D,
    to: ID3D11RenderTargetView,
}
struct Targets {
    colour: [Buffer; 2],
    depth: ID3D11DepthStencilView,
    flat: Seen,
}

/// What stays the same while triangles are collected.
struct Batch {
    draw: Draw,
    picture: Option<ID3D11ShaderResourceView>,
}

/// How the picture is shown. `at`: where in the window; `part`: what of the picture; `near`: square pixels.
#[derive(Clone, Copy)]
pub struct Look {
    pub window: (u32, u32),
    pub part: [f32; 4],
    pub at: [f32; 4],
    pub near: bool,
    pub gamma: f32,
}
/// A picture of ours (premultiplied BGRA) and its place in the window.
pub struct Over {
    pub size: (u32, u32),
    pub pixels: Vec<[u8; 4]>,
    pub at: [f32; 4],
}

pub struct Gpu {
    dev: ID3D11Device,
    ctx: ID3D11DeviceContext,
    swap: IDXGISwapChain1,
    window: (u32, u32),
    size: (u32, u32),
    samples: u32,
    targets: Option<Targets>,
    back: usize,
    ps: ID3D11PixelShader,
    /// For surfaces without holes: nothing is left out, so the card can skip what is hidden.
    ps_solid: ID3D11PixelShader,
    copy: ID3D11PixelShader,
    vb: ID3D11Buffer,
    cb: ID3D11Buffer,
    depth_states: Vec<ID3D11DepthStencilState>,
    /// Colours off, on, on with cut-outs smoothed by the samples, and on without mixing.
    blends: [ID3D11BlendState; 4],
    /// For our own pictures: colours already multiplied by their cover.
    over_blend: ID3D11BlendState,
    over: ID3D11PixelShader,
    textures: Vec<Option<Seen>>,
    /// Those without holes.
    solid: Vec<bool>,
    /// The 640x480 pictures the game writes by hand (in turn: none is written again while it is still drawn), and the one it reads.
    hands: Vec<Seen>,
    hand: usize,
    small: Option<(ID3D11Texture2D, ID3D11RenderTargetView, ID3D11Texture2D)>,
    verts: Vec<Vertex>,
    batch: Option<Batch>,
    /// The next free place in `vb`; what `cb` holds; what is set for the world: buffer, depth, blending, shader.
    at: usize,
    sent: Option<Shade>,
    bound: Option<(usize, u32, usize, bool)>,
    pub draws: u32,
    pub clock: Clock,
    pub crt: crt::Stage,
    /// The picture for a CRT filter, at the size of its lines.
    for_crt: Option<((u32, u32), ID3D11RenderTargetView, ID3D11ShaderResourceView)>,
    start: std::time::Instant,
    /// Set again after a filter.
    vs: Option<ID3D11VertexShader>,
    samplers: [Option<ID3D11SamplerState>; 3],
    layout: Option<ID3D11InputLayout>,
    raster: Option<ID3D11RasterizerState>,
}

/// How long the pictures take, in milliseconds: the processor's part (until handed over) and the card's; sum, longest, number.
#[derive(Default)]
pub struct Clock {
    from: Option<std::time::Instant>,
    pub cpu: [f32; 3],
    pub card: [f32; 3],
    /// Whole span, first and last moment; asked for in turn, read when ready.
    asks: Vec<[ID3D11Query; 3]>,
    turn: usize,
    open: bool,
}
fn note(to: &mut [f32; 3], ms: f32) {
    *to = [to[0] + ms, to[1].max(ms), to[2] + 1.0];
}
impl Clock {
    unsafe fn begin(&mut self, dev: &ID3D11Device, ctx: &ID3D11DeviceContext) {
        unsafe {
            self.from = Some(std::time::Instant::now());
            if self.asks.is_empty() {
                let ask = |q| {
                    let mut o = None;
                    dev.CreateQuery(&D3D11_QUERY_DESC { Query: q, MiscFlags: 0 }, Some(&mut o)).ok().and(o)
                };
                self.asks = (0..6).filter_map(|_| Some([ask(D3D11_QUERY_TIMESTAMP_DISJOINT)?, ask(D3D11_QUERY_TIMESTAMP)?, ask(D3D11_QUERY_TIMESTAMP)?])).collect();
            }
            if self.asks.len() < 6 {
                return;
            }
            let [span, first, last] = &self.asks[self.turn % 6];
            if self.turn >= 6 {
                let (mut s, mut a, mut b) = (D3D11_QUERY_DATA_TIMESTAMP_DISJOINT::default(), 0u64, 0u64);
                let ready = |q: &ID3D11Query, to: *mut std::ffi::c_void, n: usize| ctx.GetData(q, Some(to), n as u32, D3D11_ASYNC_GETDATA_DONOTFLUSH.0 as u32).is_ok();
                if ready(span, (&raw mut s).cast(), size_of_val(&s)) && ready(first, (&raw mut a).cast(), 8) && ready(last, (&raw mut b).cast(), 8) && !s.Disjoint.as_bool() && s.Frequency > 0 && b > a {
                    note(&mut self.card, (b - a) as f32 * 1000.0 / s.Frequency as f32);
                }
            }
            ctx.Begin(span);
            ctx.End(first);
            self.open = true;
        }
    }
    unsafe fn end(&mut self, ctx: &ID3D11DeviceContext) {
        if let Some(t) = self.from.take() {
            note(&mut self.cpu, t.elapsed().as_secs_f32() * 1000.0);
        }
        if std::mem::take(&mut self.open) {
            let [span, _, last] = &self.asks[self.turn % 6];
            unsafe {
                ctx.End(last);
                ctx.End(span);
            }
            self.turn += 1;
        }
    }
}

const FORMAT: DXGI_FORMAT = DXGI_FORMAT_R8G8B8A8_UNORM;
const MOST: usize = 65536 * 3;

fn compile(entry: PCSTR, model: PCSTR) -> Result<ID3DBlob> {
    let src = include_str!("shader.hlsl");
    let (mut code, mut errors) = (None, None);
    unsafe {
        let r = D3DCompile(src.as_ptr().cast(), src.len(), None, None, None, entry, model, 0, 0, &mut code, Some(&mut errors));
        if let (Err(_), Some(e)) = (&r, &errors) {
            let text = std::slice::from_raw_parts(e.GetBufferPointer() as *const u8, e.GetBufferSize());
            crate::log(&format!("shader: {}", String::from_utf8_lossy(text)));
        }
        r?;
    }
    Ok(code.unwrap())
}
fn bytes(b: &ID3DBlob) -> &[u8] {
    unsafe { std::slice::from_raw_parts(b.GetBufferPointer() as *const u8, b.GetBufferSize()) }
}
fn port(x: f32, y: f32, w: f32, h: f32) -> [D3D11_VIEWPORT; 1] {
    [D3D11_VIEWPORT { TopLeftX: x, TopLeftY: y, Width: w, Height: h, MinDepth: 0.0, MaxDepth: 1.0 }]
}

impl Gpu {
    pub fn new(hwnd: HWND, window: (u32, u32), size: (u32, u32), samples: u32, crt: crt::SharedCrt) -> Result<Gpu> {
        unsafe {
            let (mut dev, mut ctx) = (None, None);
            D3D11CreateDevice(None, D3D_DRIVER_TYPE_HARDWARE, HMODULE::default(), D3D11_CREATE_DEVICE_FLAG(0), Some(&[D3D_FEATURE_LEVEL_11_0]), D3D11_SDK_VERSION, Some(&mut dev), None, Some(&mut ctx))?;
            let (dev, ctx) = (dev.unwrap(), ctx.unwrap());
            dev.cast::<IDXGIDevice1>()?.SetMaximumFrameLatency(1)?;
            let factory: IDXGIFactory2 = dev.cast::<IDXGIDevice>()?.GetAdapter()?.GetParent()?;
            let desc = DXGI_SWAP_CHAIN_DESC1 {
                Width: window.0,
                Height: window.1,
                Format: FORMAT,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
                BufferCount: 2,
                SwapEffect: DXGI_SWAP_EFFECT_FLIP_DISCARD,
                ..Default::default()
            };
            let swap = factory.CreateSwapChainForHwnd(&dev, hwnd, &desc, None, None)?;
            factory.MakeWindowAssociation(hwnd, DXGI_MWA_NO_ALT_ENTER | DXGI_MWA_NO_WINDOW_CHANGES)?;

            let vsc = compile(s!("vs_main"), s!("vs_5_0"))?;
            let (mut vs, mut ps, mut ps_solid, mut copy, mut layout) = (None, None, None, None, None);
            dev.CreateVertexShader(bytes(&vsc), None, Some(&mut vs))?;
            dev.CreatePixelShader(bytes(&compile(s!("ps_main"), s!("ps_5_0"))?), None, Some(&mut ps))?;
            dev.CreatePixelShader(bytes(&compile(s!("ps_solid"), s!("ps_5_0"))?), None, Some(&mut ps_solid))?;
            dev.CreatePixelShader(bytes(&compile(s!("ps_copy"), s!("ps_5_0"))?), None, Some(&mut copy))?;
            let el = |name, format, at| D3D11_INPUT_ELEMENT_DESC { SemanticName: name, Format: format, AlignedByteOffset: at, ..Default::default() };
            dev.CreateInputLayout(
                &[el(s!("POSITION"), DXGI_FORMAT_R32G32B32A32_FLOAT, 0), el(s!("COLOR"), DXGI_FORMAT_R32G32B32A32_FLOAT, 16), el(s!("TEXCOORD"), DXGI_FORMAT_R32G32B32_FLOAT, 32)],
                bytes(&vsc),
                Some(&mut layout),
            )?;
            let mut raster = None;
            dev.CreateRasterizerState(&D3D11_RASTERIZER_DESC { FillMode: D3D11_FILL_SOLID, CullMode: D3D11_CULL_NONE, DepthClipEnable: false.into(), MultisampleEnable: true.into(), ..Default::default() }, Some(&mut raster))?;
            let blend = |mask: u8, cut: bool| -> Result<ID3D11BlendState> {
                let mut bd = D3D11_BLEND_DESC { AlphaToCoverageEnable: cut.into(), ..Default::default() };
                bd.RenderTarget[0] = D3D11_RENDER_TARGET_BLEND_DESC {
                    BlendEnable: (!cut).into(),
                    SrcBlend: D3D11_BLEND_SRC_ALPHA,
                    DestBlend: D3D11_BLEND_INV_SRC_ALPHA,
                    BlendOp: D3D11_BLEND_OP_ADD,
                    SrcBlendAlpha: D3D11_BLEND_ONE,
                    DestBlendAlpha: D3D11_BLEND_ZERO,
                    BlendOpAlpha: D3D11_BLEND_OP_ADD,
                    RenderTargetWriteMask: mask,
                };
                let mut b = None;
                dev.CreateBlendState(&bd, Some(&mut b))?;
                Ok(b.unwrap())
            };
            let mut bd = D3D11_BLEND_DESC::default();
            bd.RenderTarget[0] = D3D11_RENDER_TARGET_BLEND_DESC {
                BlendEnable: true.into(),
                SrcBlend: D3D11_BLEND_ONE,
                DestBlend: D3D11_BLEND_INV_SRC_ALPHA,
                BlendOp: D3D11_BLEND_OP_ADD,
                SrcBlendAlpha: D3D11_BLEND_ONE,
                DestBlendAlpha: D3D11_BLEND_ZERO,
                BlendOpAlpha: D3D11_BLEND_OP_ADD,
                RenderTargetWriteMask: 15,
            };
            let (mut over_blend, mut over) = (None, None);
            dev.CreateBlendState(&bd, Some(&mut over_blend))?;
            dev.CreatePixelShader(bytes(&compile(s!("ps_over"), s!("ps_5_0"))?), None, Some(&mut over))?;
            let mut bd = D3D11_BLEND_DESC::default();
            bd.RenderTarget[0].RenderTargetWriteMask = 15;
            let mut plain = None;
            dev.CreateBlendState(&bd, Some(&mut plain))?;
            let blends = [blend(0, false)?, blend(15, false)?, blend(15, true)?, plain.unwrap()];
            let mut depth_states = Vec::new();
            for i in 0..16 {
                let d = D3D11_DEPTH_STENCIL_DESC { DepthEnable: true.into(), DepthWriteMask: if i & 8 != 0 { D3D11_DEPTH_WRITE_MASK_ALL } else { D3D11_DEPTH_WRITE_MASK_ZERO }, DepthFunc: D3D11_COMPARISON_FUNC((i & 7) + 1), ..Default::default() };
                let mut s = None;
                dev.CreateDepthStencilState(&d, Some(&mut s))?;
                depth_states.push(s.unwrap());
            }
            let sampler = |filter, to| -> Result<Option<ID3D11SamplerState>> {
                let mut s = None;
                dev.CreateSamplerState(&D3D11_SAMPLER_DESC { Filter: filter, AddressU: to, AddressV: to, AddressW: to, MaxAnisotropy: 16, MaxLOD: f32::MAX, ..Default::default() }, Some(&mut s))?;
                Ok(s)
            };
            let samplers = [sampler(D3D11_FILTER_ANISOTROPIC, D3D11_TEXTURE_ADDRESS_WRAP)?, sampler(D3D11_FILTER_MIN_MAG_MIP_LINEAR, D3D11_TEXTURE_ADDRESS_CLAMP)?, sampler(D3D11_FILTER_MIN_MAG_MIP_POINT, D3D11_TEXTURE_ADDRESS_WRAP)?];
            let dynamic = |len: usize, bind: D3D11_BIND_FLAG| -> Result<ID3D11Buffer> {
                let mut b = None;
                dev.CreateBuffer(&D3D11_BUFFER_DESC { ByteWidth: len as u32, Usage: D3D11_USAGE_DYNAMIC, BindFlags: bind.0 as u32, CPUAccessFlags: D3D11_CPU_ACCESS_WRITE.0 as u32, ..Default::default() }, None, Some(&mut b))?;
                Ok(b.unwrap())
            };
            let vb = dynamic(MOST * size_of::<Vertex>(), D3D11_BIND_VERTEX_BUFFER)?;
            let cb = dynamic(size_of::<Shade>(), D3D11_BIND_CONSTANT_BUFFER)?;
            let g = Gpu { dev, ctx, swap, window, size, samples, targets: None, back: 0, ps: ps.unwrap(), ps_solid: ps_solid.unwrap(), copy: copy.unwrap(), vb, cb, depth_states, blends, over_blend: over_blend.unwrap(), over: over.unwrap(), textures: Vec::new(), solid: Vec::new(), hands: Vec::new(), hand: 0, small: None, verts: Vec::new(), batch: None, at: 0, sent: None, bound: None, draws: 0, clock: Clock::default(), crt: crt::Stage::new(Some(crt)), for_crt: None, start: std::time::Instant::now(), vs, samplers, layout, raster };
            g.set_up();
            Ok(g)
        }
    }

    unsafe fn set_up(&self) {
        unsafe {
            self.ctx.IASetVertexBuffers(0, 1, Some(&Some(self.vb.clone())), Some(&(size_of::<Vertex>() as u32)), Some(&0));
            self.ctx.PSSetConstantBuffers(0, Some(&[Some(self.cb.clone())]));
            self.ctx.IASetInputLayout(self.layout.as_ref());
            self.ctx.IASetPrimitiveTopology(D3D11_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            self.ctx.RSSetState(self.raster.as_ref());
            self.ctx.VSSetShader(self.vs.as_ref(), None);
            self.ctx.PSSetSamplers(0, Some(&self.samplers));
        }
    }

    fn texture(&self, (w, h): (u32, u32), mips: u32, samples: u32, bind: u32, format: DXGI_FORMAT, staging: bool) -> Result<ID3D11Texture2D> {
        let mut desc = D3D11_TEXTURE2D_DESC { Width: w, Height: h, MipLevels: mips, ArraySize: 1, Format: format, SampleDesc: DXGI_SAMPLE_DESC { Count: samples, Quality: 0 }, Usage: D3D11_USAGE_DEFAULT, BindFlags: bind, ..Default::default() };
        if staging {
            desc.Usage = D3D11_USAGE_STAGING;
            desc.CPUAccessFlags = D3D11_CPU_ACCESS_READ.0 as u32;
        }
        let mut t = None;
        unsafe { self.dev.CreateTexture2D(&desc, None, Some(&mut t))? };
        Ok(t.unwrap())
    }
    fn seen(&self, t: ID3D11Texture2D) -> Result<Seen> {
        let mut v = None;
        unsafe { self.dev.CreateShaderResourceView(&t, None, Some(&mut v))? };
        Ok((t, v.unwrap()))
    }

    fn make_targets(&mut self) -> Result<()> {
        if self.targets.is_some() {
            return Ok(());
        }
        unsafe {
            let samples = (0..4).map(|i| self.samples >> i).find(|n| *n <= 1 || self.dev.CheckMultisampleQualityLevels(FORMAT, *n).is_ok_and(|q| q > 0)).unwrap_or(1).max(1);
            let one = || -> Result<Buffer> {
                let tex = self.texture(self.size, 1, samples, D3D11_BIND_RENDER_TARGET.0 as u32, FORMAT, false)?;
                let mut to = None;
                self.dev.CreateRenderTargetView(&tex, None, Some(&mut to))?;
                self.ctx.ClearRenderTargetView(to.as_ref().unwrap(), &[0.0, 0.0, 0.0, 1.0]);
                Ok(Buffer { tex, to: to.unwrap() })
            };
            let colour = [one()?, one()?];
            let d = self.texture(self.size, 1, samples, D3D11_BIND_DEPTH_STENCIL.0 as u32, DXGI_FORMAT_D32_FLOAT, false)?;
            let mut depth = None;
            self.dev.CreateDepthStencilView(&d, None, Some(&mut depth))?;
            let flat = self.seen(self.texture(self.size, 1, 1, D3D11_BIND_SHADER_RESOURCE.0 as u32, FORMAT, false)?)?;
            self.targets = Some(Targets { colour, depth: depth.unwrap(), flat });
            crate::log(&format!("drawn at {}x{}, {samples} samples", self.size.0, self.size.1));
        }
        Ok(())
    }

    /// Another size to draw at.
    pub fn resize(&mut self, size: (u32, u32), samples: u32) {
        self.flush();
        (self.size, self.samples, self.targets, self.bound) = (size, samples, None, None);
    }

    pub fn drop_textures(&mut self) {
        self.flush();
        self.textures.clear();
        self.solid.clear();
    }
    pub fn new_texture(&mut self, most: usize) -> i32 {
        if self.textures.len() >= most {
            return -1;
        }
        self.textures.push(None);
        self.solid.push(false);
        self.textures.len() as i32 - 1
    }

    /// 1555 pixels, alpha first; smaller sizes are made here (colours weighted by cover, so holes leave no dark edge).
    pub fn load_texture(&mut self, id: usize, from: &[u16]) {
        if id >= self.textures.len() {
            return;
        }
        if self.batch.as_ref().is_some_and(|b| b.draw.texture == id as i32) {
            self.flush();
        }
        self.solid[id] = from.iter().all(|c| c & 0x8000 != 0);
        let five = |v: u32| (v & 31) * 255 / 31;
        let mut level: Vec<[u32; 4]> = from
            .iter()
            .map(|c| {
                let (c, a) = (*c as u32, if c & 0x8000 != 0 { 255 } else { 0 });
                if a == 0 { [0; 4] } else { [five(c >> 10), five(c >> 5), five(c), a] }
            })
            .collect();
        if self.textures[id].is_none() {
            self.textures[id] = self.texture((128, 128), 8, 1, D3D11_BIND_SHADER_RESOURCE.0 as u32, FORMAT, false).and_then(|t| self.seen(t)).ok();
        }
        let Some((t, _)) = &self.textures[id] else { return };
        let mut n = 128usize;
        for mip in 0..8 {
            let raw: Vec<[u8; 4]> = level.iter().map(|p| p.map(|v| v as u8)).collect();
            unsafe { self.ctx.UpdateSubresource(t, mip, None, raw.as_ptr().cast(), n as u32 * 4, 0) };
            if n > 1 {
                n /= 2;
                level = (0..n * n)
                    .map(|i| {
                        let at = i / n * 2 * n * 2 + i % n * 2;
                        std::array::from_fn(|c| (level[at][c] + level[at + 1][c] + level[at + 2 * n][c] + level[at + 2 * n + 1][c] + 2) / 4)
                    })
                    .collect();
            }
        }
    }

    /// Tests: a texture as raw 128x128 RGBA.
    pub fn save_texture(&self, id: usize, path: &str) {
        let Some(Some((t, _))) = self.textures.get(id) else { return };
        unsafe {
            let Ok(s) = self.texture((128, 128), 8, 1, 0, FORMAT, true) else { return };
            self.ctx.CopyResource(&s, t);
            let mut m = D3D11_MAPPED_SUBRESOURCE::default();
            if self.ctx.Map(&s, 0, D3D11_MAP_READ, 0, Some(&mut m)).is_ok() {
                let out: Vec<u8> = (0..128).flat_map(|y| std::slice::from_raw_parts((m.pData as *const u8).add(y * m.RowPitch as usize), 512).to_vec()).collect();
                self.ctx.Unmap(&s, 0);
                let _ = std::fs::write(path, out);
            }
        }
    }

    pub fn add(&mut self, draw: &Draw, verts: &[Vertex]) {
        if self.verts.len() + verts.len() > MOST || self.batch.as_ref().is_none_or(|b| b.picture.is_some() || !b.draw.same(draw)) {
            self.flush();
            self.batch = Some(Batch { draw: *draw, picture: None });
        }
        self.verts.extend_from_slice(verts);
    }

    pub fn flush(&mut self) {
        let Some(mut b) = self.batch.take() else { return };
        if self.verts.is_empty() || self.make_targets().is_err() {
            self.verts.clear();
            return;
        }
        let texture = b.picture.clone().or_else(|| self.textures.get(b.draw.texture.max(0) as usize).and_then(|t| t.as_ref()).map(|t| t.1.clone()));
        b.draw.shade.more[3] = texture.is_some() as u32;
        unsafe {
            let s = &b.draw.shade;
            let cut = s.size[2] == 0.0 && s.more[3] != 0 && s.constant[3] > 0.99 && s.alpha_mode[0] == 3;
            let solid = b.picture.is_none() && s.more[3] != 0 && self.solid[b.draw.texture.max(0) as usize] && b.draw.covers();
            let new = (self.back, b.draw.depth_func | (b.draw.depth_mask as u32) << 3, if solid { 3 } else if b.draw.colour_mask { 1 + cut as usize } else { 0 }, solid);
            let old = self.bound.replace(new);
            if old.is_none_or(|o| o.0 != new.0) {
                let t = self.targets.as_ref().unwrap();
                self.ctx.OMSetRenderTargets(Some(&[Some(t.colour[self.back].to.clone())]), &t.depth);
                self.ctx.RSSetViewports(Some(&port(0.0, 0.0, self.size.0 as f32, self.size.1 as f32)));
            }
            if old.is_none_or(|o| o.1 != new.1) {
                self.ctx.OMSetDepthStencilState(&self.depth_states[new.1 as usize], 0);
            }
            if old.is_none_or(|o| o.2 != new.2) {
                self.ctx.OMSetBlendState(&self.blends[new.2], None, u32::MAX);
            }
            if old.is_none_or(|o| o.3 != solid) {
                self.ctx.PSSetShader(if solid { &self.ps_solid } else { &self.ps }, None);
            }
            self.ctx.PSSetShaderResources(0, Some(&[texture]));
            let _ = self.send(&b.draw.shade);
        }
        self.verts.clear();
        self.draws += 1;
    }
    /// Draws `verts` with what is set.
    unsafe fn send(&mut self, shade: &Shade) -> Result<()> {
        unsafe {
            let mut m = D3D11_MAPPED_SUBRESOURCE::default();
            if self.sent.as_ref() != Some(shade) {
                self.ctx.Map(&self.cb, 0, D3D11_MAP_WRITE_DISCARD, 0, Some(&mut m))?;
                *(m.pData as *mut Shade) = *shade;
                self.ctx.Unmap(&self.cb, 0);
                self.sent = Some(*shade);
            }
            // One after the other in the same memory; new memory (all of it, megabytes) only when it is full.
            let n = self.verts.len();
            let how = if self.at + n > MOST || self.at == 0 {
                self.at = 0;
                D3D11_MAP_WRITE_DISCARD
            } else {
                D3D11_MAP_WRITE_NO_OVERWRITE
            };
            self.ctx.Map(&self.vb, 0, how, 0, Some(&mut m))?;
            std::ptr::copy_nonoverlapping(self.verts.as_ptr(), (m.pData as *mut Vertex).add(self.at), n);
            self.ctx.Unmap(&self.vb, 0);
            self.ctx.Draw(n as u32, self.at as u32);
            self.at += n;
        }
        Ok(())
    }

    pub fn clear(&mut self, colour: [f32; 4], depth: f32, rgb: bool, z: bool) {
        self.flush();
        if self.make_targets().is_ok() {
            let t = self.targets.as_ref().unwrap();
            unsafe {
                if rgb {
                    self.ctx.ClearRenderTargetView(&t.colour[self.back].to, &[colour[0], colour[1], colour[2], 1.0]);
                }
                if z {
                    self.ctx.ClearDepthStencilView(&t.depth, D3D11_CLEAR_DEPTH.0 as u32, depth, 0);
                }
            }
        }
    }

    /// Part of a 640x480 picture (1555, only pixels with the top bit) over the buffer. `across`, `full`: columns and rows, first and end.
    pub fn picture(&mut self, from: &[u16], across: (usize, usize), full: (usize, usize), draw: Draw, corners: [[f32; 2]; 2]) {
        self.flush();
        self.hand = (self.hand + 1) % 16;
        if self.hands.len() <= self.hand {
            let Ok(h) = self.texture((640, 480), 1, 1, D3D11_BIND_SHADER_RESOURCE.0 as u32, FORMAT, false).and_then(|t| self.seen(t)) else { return };
            self.hands.push(h);
            self.hand = self.hands.len() - 1;
        }
        let (t, v) = self.hands[self.hand].clone();
        let rows = full;
        // (one empty row and column more on each side for the smooth edge, and one that it can touch)
        let more = |(a, b): (usize, usize), most: usize| (a.saturating_sub(1), (b + 1).min(most));
        let (rows, columns) = (more(rows, 480), more(across, 640));
        let corners = {
            let step = (corners[1][1] - corners[0][1]) / (full.1 - full.0) as f32;
            let wide = (corners[1][0] - corners[0][0]) / (across.1 - across.0) as f32;
            [
                [corners[0][0] - (across.0 - columns.0) as f32 * wide, corners[0][1] - (full.0 - rows.0) as f32 * step],
                [corners[1][0] + (columns.1 - across.1) as f32 * wide, corners[1][1] + (rows.1 - full.1) as f32 * step],
            ]
        };
        let five = |v: u32| ((v & 31) * 255 / 31) as u8;
        let (sent, side) = (more(rows, 480), more(columns, 640));
        let raw: Vec<[u8; 4]> = (sent.0..sent.1)
            .flat_map(|y| &from[y * 640 + side.0..y * 640 + side.1])
            .map(|c| {
                let c = *c as u32;
                if c & 0x8000 == 0 { [0; 4] } else { [five(c >> 10), five(c >> 5), five(c), 255] }
            })
            .collect();
        let part = D3D11_BOX { left: side.0 as u32, top: sent.0 as u32, front: 0, right: side.1 as u32, bottom: sent.1 as u32, back: 1 };
        unsafe { self.ctx.UpdateSubresource(&t, 0, Some(&part), raw.as_ptr().cast(), (side.1 - side.0) as u32 * 4, 0) };
        let ([l, top], [r, bottom], a, b) = (corners[0], corners[1], rows.0 as f32 / 480.0, rows.1 as f32 / 480.0);
        let (c, d) = (columns.0 as f32 / 640.0, columns.1 as f32 / 640.0);
        let v4 = |x, y, u, v| Vertex { pos: [x, y, 0.0, 1.0], colour: [1.0; 4], uv: [u, v, 1.0] };
        let (p, q, s, w) = (v4(l, top, c, a), v4(r, top, d, a), v4(r, bottom, d, b), v4(l, bottom, c, b));
        self.batch = Some(Batch { draw, picture: Some(v) });
        self.verts.extend_from_slice(&[p, q, s, p, s, w]);
        self.flush();
    }

    fn whole(&mut self, part: [f32; 4], near: bool) {
        let [l, t, r, b] = part;
        let v4 = |x, y, u, v| Vertex { pos: [x, y, 0.0, 1.0], colour: [1.0; 4], uv: [u, v, near as u32 as f32] };
        let (p, q, s, w) = (v4(-1.0, 1.0, l, t), v4(1.0, 1.0, r, t), v4(1.0, -1.0, r, b), v4(-1.0, -1.0, l, b));
        self.verts.clear();
        self.verts.extend_from_slice(&[p, q, s, p, s, w]);
    }
    /// `flat` = this buffer with one sample a pixel.
    fn resolve(&mut self, which: usize) {
        self.bound = None;
        let t = self.targets.as_ref().unwrap();
        let mut desc = D3D11_TEXTURE2D_DESC::default();
        unsafe {
            self.ctx.OMSetRenderTargets(None, None);
            t.colour[which].tex.GetDesc(&mut desc);
            if desc.SampleDesc.Count > 1 {
                self.ctx.ResolveSubresource(&t.flat.0, 0, &t.colour[which].tex, 0, FORMAT);
            } else {
                self.ctx.CopyResource(&t.flat.0, &t.colour[which].tex);
            }
        }
    }

    /// The buffer (0 front, 1 back) as 640x480 pixels, 565. `part`: the middle that is the game's screen.
    pub fn read(&mut self, buffer: u32, to: &mut [u16], part: [f32; 4]) -> Result<()> {
        self.flush();
        self.make_targets()?;
        self.resolve(if buffer == 0 { 1 - self.back } else { self.back });
        if self.small.is_none() {
            let t = self.texture((640, 480), 1, 1, D3D11_BIND_RENDER_TARGET.0 as u32, FORMAT, false)?;
            let mut v = None;
            unsafe { self.dev.CreateRenderTargetView(&t, None, Some(&mut v))? };
            self.small = Some((t, v.unwrap(), self.texture((640, 480), 1, 1, 0, FORMAT, true)?));
        }
        let (small, view, staging) = self.small.clone().unwrap();
        self.whole(part, false);
        unsafe {
            self.blit(&view, 1.0, [0.0, 0.0, 640.0, 480.0]);
            self.ctx.CopyResource(&staging, &small);
            let mut m = D3D11_MAPPED_SUBRESOURCE::default();
            self.ctx.Map(&staging, 0, D3D11_MAP_READ, 0, Some(&mut m))?;
            for y in 0..480 {
                let row = std::slice::from_raw_parts((m.pData as *const u8).add(y * m.RowPitch as usize) as *const [u8; 4], 640);
                for (d, p) in to[y * 640..].iter_mut().zip(row) {
                    *d = (p[0] as u16 >> 3) << 11 | (p[1] as u16 >> 2) << 5 | p[2] as u16 >> 3;
                }
            }
            self.ctx.Unmap(&staging, 0);
        }
        Ok(())
    }
    /// `flat` onto `to`, `verts` made by `whole`.
    unsafe fn blit(&mut self, to: &ID3D11RenderTargetView, gamma: f32, at: [f32; 4]) {
        self.bound = None;
        unsafe {
            self.ctx.OMSetRenderTargets(Some(&[Some(to.clone())]), None);
            self.ctx.OMSetDepthStencilState(&self.depth_states[7], 0);
            self.ctx.OMSetBlendState(&self.blends[1], None, u32::MAX);
            self.ctx.RSSetViewports(Some(&port(at[0], at[1], at[2], at[3])));
            self.ctx.PSSetShader(&self.copy, None);
            self.ctx.PSSetShaderResources(0, Some(&[Some(self.targets.as_ref().unwrap().flat.1.clone())]));
            let mut s = Draw::default().shade;
            s.constant[0] = gamma;
            let _ = self.send(&s);
            self.ctx.PSSetShaderResources(0, Some(&[None]));
        }
        self.verts.clear();
    }

    /// The back buffer becomes the front one and is shown.
    pub fn show(&mut self, look: &Look, over: &[Over], wait: bool, shot: Option<&str>) -> Result<()> {
        self.flush();
        self.back = 1 - self.back;
        self.again(look, over, wait, shot)
    }
    /// The front buffer is shown (once more).
    pub fn again(&mut self, look: &Look, over: &[Over], wait: bool, shot: Option<&str>) -> Result<()> {
        let Look { window, part, at, near, gamma } = *look;
        self.make_targets()?;
        unsafe {
            if window != self.window {
                self.ctx.OMSetRenderTargets(None, None);
                self.swap.ResizeBuffers(0, window.0, window.1, DXGI_FORMAT_UNKNOWN, DXGI_SWAP_CHAIN_FLAG(0))?;
                self.window = window;
            }
            self.resolve(1 - self.back);
            let back: ID3D11Texture2D = self.swap.GetBuffer(0)?;
            let mut view = None;
            self.dev.CreateRenderTargetView(&back, None, Some(&mut view))?;
            let view = view.unwrap();
            self.ctx.ClearRenderTargetView(&view, &[0.0, 0.0, 0.0, 1.0]);
            let mut filtered = false;
            if let Some(size) = self.crt.input_size((at[2] as u32, at[3] as u32)) {
                if self.for_crt.as_ref().is_none_or(|f| f.0 != size) {
                    let (t, seen) = self.seen(self.texture(size, 1, 1, (D3D11_BIND_SHADER_RESOURCE.0 | D3D11_BIND_RENDER_TARGET.0) as u32, FORMAT, false)?)?;
                    let mut to = None;
                    self.dev.CreateRenderTargetView(&t, None, Some(&mut to))?;
                    self.for_crt = Some((size, to.unwrap(), seen));
                }
                let (_, to, seen) = self.for_crt.clone().unwrap();
                self.whole(part, near && size == self.size);
                self.blit(&to, gamma, [0.0, 0.0, size.0 as f32, size.1 as f32]);
                self.ctx.OMSetRenderTargets(None, None);
                let [x, y, w, h] = at.map(|v| v as u32);
                filtered = self.crt.draw(&self.dev, &self.ctx, &seen, size, &view, &back, window, (x, y, w, h), 1.0, self.start.elapsed().as_secs_f64());
                // (the stage leaves the context set up for itself)
                self.set_up();
                self.bound = None;
            }
            for line in self.crt.take_log() {
                crate::log(&line);
            }
            if !filtered {
                self.whole(part, near);
                self.blit(&view, gamma, at);
            }
            for o in over {
                self.lay_over(&view, o)?;
            }
            if let Some(path) = shot {
                self.shot(&back, path)?;
            }
            self.clock.end(&self.ctx);
            let shown = self.swap.Present(wait as u32, DXGI_PRESENT(0)).ok();
            self.clock.begin(&self.dev, &self.ctx);
            shown
        }
    }

    /// A picture of ours over the finished one, still set to `to`.
    unsafe fn lay_over(&mut self, to: &ID3D11RenderTargetView, o: &Over) -> Result<()> {
        self.bound = None;
        unsafe {
            let (t, seen) = self.seen(self.texture(o.size, 1, 1, D3D11_BIND_SHADER_RESOURCE.0 as u32, DXGI_FORMAT_B8G8R8A8_UNORM, false)?)?;
            self.ctx.UpdateSubresource(&t, 0, None, o.pixels.as_ptr().cast(), o.size.0 * 4, 0);
            self.whole([0.0, 0.0, 1.0, 1.0], true);
            self.ctx.OMSetRenderTargets(Some(&[Some(to.clone())]), None);
            self.ctx.OMSetBlendState(&self.over_blend, None, u32::MAX);
            self.ctx.RSSetViewports(Some(&port(o.at[0], o.at[1], o.at[2], o.at[3])));
            self.ctx.PSSetShader(&self.over, None);
            self.ctx.PSSetShaderResources(0, Some(&[Some(seen)]));
            let r = self.send(&Draw::default().shade);
            self.ctx.PSSetShaderResources(0, Some(&[None]));
            self.verts.clear();
            r
        }
    }

    fn shot(&self, back: &ID3D11Texture2D, path: &str) -> Result<()> {
        unsafe {
            let t = self.texture(self.window, 1, 1, 0, FORMAT, true)?;
            self.ctx.CopyResource(&t, back);
            let mut m = D3D11_MAPPED_SUBRESOURCE::default();
            self.ctx.Map(&t, 0, D3D11_MAP_READ, 0, Some(&mut m))?;
            let (w, h) = (self.window.0 as usize, self.window.1 as usize);
            let mut out = Vec::with_capacity(54 + w * h * 4);
            out.extend_from_slice(b"BM");
            for v in [(54 + w * h * 4) as u32, 0, 54, 40, w as u32, (h as u32).wrapping_neg(), 1 | 32 << 16, 0, 0, 0, 0, 0, 0] {
                out.extend_from_slice(&v.to_le_bytes());
            }
            for y in 0..h {
                for p in std::slice::from_raw_parts((m.pData as *const u8).add(y * m.RowPitch as usize), w * 4).chunks_exact(4) {
                    out.extend_from_slice(&[p[2], p[1], p[0], 255]);
                }
            }
            self.ctx.Unmap(&t, 0);
            let _ = std::fs::write(path, out);
        }
        Ok(())
    }
}
