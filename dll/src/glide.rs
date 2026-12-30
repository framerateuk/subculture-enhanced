//! The part of 3dfx Glide 2 the game uses. What it sets is kept in `Draw`; the triangles go to `gpu`.

use crate::gpu::{Draw, Vertex};
use crate::{log, state};
use windows::Win32::Foundation::HWND;

#[repr(C)]
pub struct GrVertex {
    x: f32,
    y: f32,
    _z: f32,
    r: f32,
    g: f32,
    b: f32,
    ooz: f32,
    a: f32,
    oow: f32,
    sow: f32,
    tow: f32,
    tmu_oow: f32,
}

#[repr(C)]
pub struct LfbInfo {
    size: u32,
    ptr: *mut u16,
    stride: u32,
    write_mode: u32,
    origin: u32,
}

fn argb(c: u32) -> [f32; 4] {
    [(c >> 16 & 255) as f32 / 255.0, (c >> 8 & 255) as f32 / 255.0, (c & 255) as f32 / 255.0, (c >> 24) as f32 / 255.0]
}

fn draw() -> &'static mut Draw {
    &mut state().draw
}

unsafe fn vertex(v: *const GrVertex) -> Vertex {
    let v = &*v;
    // (some drivers add this to make the card round)
    let near = |p: f32| if p > 200000.0 { p - 786432.0 } else { p };
    let w = if v.oow.is_finite() && v.oow > 0.0 { 1.0 / v.oow } else { 1.0 };
    let [x, y] = state().place(near(v.x), near(v.y));
    let z = (v.ooz / 65536.0).clamp(0.0, 1.0);
    // (the texture has its own depth: flat pictures in the world have 1 there)
    let t = if v.tmu_oow.is_finite() && v.tmu_oow > 0.0 { 1.0 / v.tmu_oow } else { 1.0 };
    Vertex { pos: [x * w, y * w, z * w, w], colour: [v.r / 255.0, v.g / 255.0, v.b / 255.0, v.a / 255.0], uv: [v.sow * t / 256.0, v.tow * t / 256.0, w] }
}

#[unsafe(no_mangle)]
unsafe extern "system" fn grGlideInit() {}
#[unsafe(no_mangle)]
unsafe extern "system" fn grGlideShutdown() {}
#[unsafe(no_mangle)]
unsafe extern "system" fn grSstQueryHardware(hw: *mut u32) -> i32 {
    // one Voodoo Graphics: 4 MB for the picture, revision 2, one texture chip with 4 MB
    for (i, v) in [1u32, 0, 4, 2, 1, 0, 1, 4].into_iter().enumerate() {
        *hw.add(i) = v;
    }
    1
}
#[unsafe(no_mangle)]
unsafe extern "system" fn grSstSelect(_which: i32) {}
#[unsafe(no_mangle)]
unsafe extern "system" fn grSstWinOpen(hwnd: u32, res: i32, _refresh: i32, format: i32, origin: i32, colours: i32, aux: i32) -> i32 {
    log(&format!("open: window {hwnd:x}, resolution {res}, format {format}, origin {origin}, buffers {colours}+{aux}"));
    state().open(HWND(hwnd as usize as *mut _))
}
#[unsafe(no_mangle)]
unsafe extern "system" fn grSstWinClose() {
    log("close");
}
#[unsafe(no_mangle)]
unsafe extern "system" fn grSstControl(_code: i32) -> i32 {
    1
}
#[unsafe(no_mangle)]
unsafe extern "system" fn grErrorSetCallback(_f: usize) {}
#[unsafe(no_mangle)]
unsafe extern "system" fn grHints(_kind: i32, _mask: u32) {}
#[unsafe(no_mangle)]
unsafe extern "system" fn grGammaCorrectionValue(v: f32) {
    log(&format!("gamma {v}"));
    state().gamma = v;
}
#[unsafe(no_mangle)]
unsafe extern "system" fn grBufferNumPending() -> i32 {
    0
}
#[unsafe(no_mangle)]
unsafe extern "system" fn grBufferSwap(every: i32) {
    state().swap(every);
}
#[unsafe(no_mangle)]
unsafe extern "system" fn grBufferClear(colour: u32, _alpha: u32, depth: u32) {
    let s = state();
    s.count[2] += 1;
    if let Some(g) = &mut s.gpu {
        g.clear(argb(colour), (depth & 0xffff) as f32 / 65536.0, s.draw.colour_mask, s.draw.depth_mask);
    }
}

#[unsafe(no_mangle)]
unsafe extern "system" fn grConstantColorValue(c: u32) {
    draw().shade.constant = argb(c);
}
#[unsafe(no_mangle)]
unsafe extern "system" fn grColorCombine(f: u32, factor: u32, local: u32, other: u32, _invert: i32) {
    draw().shade.colour_mode = [f, factor, local, other];
}
#[unsafe(no_mangle)]
unsafe extern "system" fn grAlphaCombine(f: u32, factor: u32, local: u32, other: u32, _invert: i32) {
    draw().shade.alpha_mode = [f, factor, local, other];
}
#[unsafe(no_mangle)]
unsafe extern "system" fn grAlphaBlendFunction(src: u32, dst: u32, _asrc: u32, _adst: u32) {
    if (src, dst) != (1, 5) {
        log(&format!("blending {src} {dst}: not made"));
    }
}
#[unsafe(no_mangle)]
unsafe extern "system" fn grAlphaTestFunction(f: u32) {
    draw().shade.more[0] = f;
}
#[unsafe(no_mangle)]
unsafe extern "system" fn grAlphaTestReferenceValue(v: u32) {
    draw().shade.more[1] = v & 255;
}
#[unsafe(no_mangle)]
unsafe extern "system" fn grColorMask(rgb: i32, _a: i32) {
    draw().colour_mask = rgb != 0;
}
#[unsafe(no_mangle)]
unsafe extern "system" fn grChromakeyMode(on: i32) {
    if on != 0 {
        log("chroma key: not made");
    }
}
#[unsafe(no_mangle)]
unsafe extern "system" fn grDepthBufferMode(_mode: i32) {}
#[unsafe(no_mangle)]
unsafe extern "system" fn grDepthBufferFunction(f: u32) {
    draw().depth_func = f & 7;
}
#[unsafe(no_mangle)]
unsafe extern "system" fn grDepthMask(on: i32) {
    draw().depth_mask = on != 0;
}

#[unsafe(no_mangle)]
unsafe extern "system" fn grFogMode(mode: u32) {
    draw().shade.more[2] = (mode & 0xff == 2) as u32;
}
#[unsafe(no_mangle)]
unsafe extern "system" fn grFogColorValue(c: u32) {
    draw().shade.fog_colour = argb(c);
}
#[unsafe(no_mangle)]
unsafe extern "system" fn grFogTable(t: *const u8) {
    for i in 0..64 {
        draw().shade.fog[i] = *t.add(i) as f32 / 255.0;
    }
}
#[unsafe(no_mangle)]
unsafe extern "system" fn guFogTableIndexToW(i: i32) -> f32 {
    2f32.powi(3 + (i >> 2)) / (8 - (i & 3)) as f32
}

#[unsafe(no_mangle)]
unsafe extern "system" fn grTexCombineFunction(_tmu: i32, _f: i32) {}
#[unsafe(no_mangle)]
unsafe extern "system" fn grTexClampMode(_tmu: i32, _s: i32, _t: i32) {}
#[unsafe(no_mangle)]
unsafe extern "system" fn grTexFilterMode(_tmu: i32, _min: i32, mag: i32) {
    draw().shade.size[3] = (mag == 0) as u32 as f32;
}
#[unsafe(no_mangle)]
unsafe extern "system" fn guTexMemReset() {
    let s = state();
    if let Some(g) = &mut s.gpu {
        g.drop_textures();
    }
}
#[unsafe(no_mangle)]
unsafe extern "system" fn guTexAllocateMemory(_tmu: i32, _mask: i32, w: i32, h: i32, format: i32, _mip: i32, _small: i32, _large: i32, _aspect: i32, _sc: i32, _tc: i32, _min: i32, _mag: i32, _bias: f32, _tri: i32) -> i32 {
    let s = state();
    if (w, h, format) != (128, 128, 11) {
        log(&format!("texture {w}x{h}, format {format}: not made"));
    }
    // (more than the card's 4 MB would hold: nothing is loaded twice)
    s.gpu.as_mut().map_or(-1, |g| g.new_texture(1000))
}
#[unsafe(no_mangle)]
unsafe extern "system" fn guTexDownloadMipMap(id: i32, pixels: *const u16, _table: usize) {
    let s = state();
    s.count[3] += 1;
    if let Some(g) = &mut s.gpu {
        g.load_texture(id as usize, std::slice::from_raw_parts(pixels, 128 * 128));
    }
}
#[unsafe(no_mangle)]
unsafe extern "system" fn guTexSource(id: i32) {
    draw().texture = id;
}

#[unsafe(no_mangle)]
unsafe extern "system" fn grDrawTriangle(a: *const GrVertex, b: *const GrVertex, c: *const GrVertex) {
    let v = [vertex(a), vertex(b), vertex(c)];
    state().triangles(&v);
}
#[unsafe(no_mangle)]
unsafe extern "system" fn grDrawPoint(a: *const GrVertex) {
    let (a, step) = (vertex(a), state().dot());
    quad([(a, [0.0, 0.0]), (a, [step[0], 0.0]), (a, [step[0], step[1]]), (a, [0.0, step[1]])]);
}
#[unsafe(no_mangle)]
unsafe extern "system" fn grDrawLine(a: *const GrVertex, b: *const GrVertex) {
    let ((a, b), step) = ((vertex(a), vertex(b)), state().dot());
    // across the line, one dot of the 640x480 picture wide
    let (dx, dy) = ((b.pos[0] / b.pos[3] - a.pos[0] / a.pos[3]) / step[0], (b.pos[1] / b.pos[3] - a.pos[1] / a.pos[3]) / step[1]);
    let l = (dx * dx + dy * dy).sqrt().max(1e-6);
    let (nx, ny) = (-dy / l * step[0] / 2.0, dx / l * step[1] / 2.0);
    quad([(a, [nx, ny]), (b, [nx, ny]), (b, [-nx, -ny]), (a, [-nx, -ny])]);
}
fn quad(c: [(Vertex, [f32; 2]); 4]) {
    let v = c.map(|(mut v, d)| {
        v.pos[0] += d[0] * v.pos[3];
        v.pos[1] += d[1] * v.pos[3];
        v
    });
    state().triangles(&[v[0], v[1], v[2], v[0], v[2], v[3]]);
}

#[unsafe(no_mangle)]
unsafe extern "system" fn grLfbConstantAlpha(_a: u32) {}
#[unsafe(no_mangle)]
unsafe extern "system" fn grLfbConstantDepth(_d: u32) {}
#[unsafe(no_mangle)]
unsafe extern "system" fn grLfbLock(kind: u32, buffer: u32, mode: u32, _origin: i32, _pipeline: i32, info: *mut LfbInfo) -> i32 {
    let Some(ptr) = state().lock(kind & 1 != 0, buffer, mode) else { return 0 };
    (*info).ptr = ptr;
    (*info).stride = 1280;
    (*info).write_mode = mode;
    1
}
#[unsafe(no_mangle)]
unsafe extern "system" fn grLfbUnlock(kind: u32, buffer: u32) -> i32 {
    state().unlock(kind & 1 != 0, buffer);
    1
}
