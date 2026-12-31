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
    _ooz: f32,
    a: f32,
    oow: f32,
    sow: f32,
    tow: f32,
    _tmu_oow: f32,
    _second: [f32; 3],
}
#[repr(C)]
pub struct LfbInfo {
    size: u32,
    ptr: *mut u16,
    stride: u32,
    write_mode: u32,
    origin: u32,
}
/// The game's own record of a texture (471a14): the picture as it is in the files, and the size it was cut to for the card.
#[repr(C)]
pub struct Tex {
    _list: [u32; 2],
    pub w: i32,
    pub h: i32,
    pub flags: u32,
    pub pixels: *const u8,
    pub palette: u32,
    _scale: [f32; 2],
    pub card_w: i32,
    pub card_h: i32,
}
/// From the GrTexInfo in it (+2Ch).
fn record(info: usize) -> *const Tex {
    (info - 0x2c) as *const Tex
}

fn argb(c: u32) -> [f32; 4] {
    [(c >> 16 & 255) as f32 / 255.0, (c >> 8 & 255) as f32 / 255.0, (c & 255) as f32 / 255.0, (c >> 24) as f32 / 255.0]
}
/// Where 470074 has its corners from: ahead at +8. (It puts that, times 20, in `_z`; but 1 where the texture is the screen's.)
pub static mut CORNERS: [usize; 3] = [0; 3];
unsafe fn ahead(v: *const GrVertex, i: usize) -> f32 {
    let z = (*v)._z;
    if z == 1.0 { CORNERS.get(i).filter(|c| **c != 0).map_or(0.0, |c| crate::get(*c + 8)) } else { z / 20.0 }
}
fn draw() -> &'static mut Draw {
    &mut state().draw
}
unsafe fn vertex(v: *const GrVertex) -> Vertex {
    let v = &*v;
    let s = state();
    // The game sets the depth only where there is a texture (else rubbish is there), and never the texture's own one.
    let w = if s.textured() && v.oow.is_finite() && v.oow > 0.0 { 1.0 / v.oow } else { 1.0 };
    let [x, y] = s.place(v.x, v.y);
    Vertex { pos: [x * w, y * w, 0.0, w], colour: [v.r / 255.0, v.g / 255.0, v.b / 255.0, v.a / 255.0], uv: [v.sow * w * s.uv[0], v.tow * w * s.uv[1], w] }
}

#[unsafe(no_mangle)]
unsafe extern "system" fn grGlideInit() {}
#[unsafe(no_mangle)]
unsafe extern "system" fn grGlideShutdown() {}
#[unsafe(no_mangle)]
unsafe extern "system" fn grSstSelect(_which: i32) {}
#[unsafe(no_mangle)]
unsafe extern "system" fn grSstWinClose() { log("close"); }
#[unsafe(no_mangle)]
unsafe extern "system" fn grSstQueryHardware(hw: *mut u32) -> i32 { // one Voodoo Graphics: 4 MB for the picture, revision 2, one texture chip with 4 MB
    for (i, v) in [1u32, 0, 4, 2, 1, 0, 1, 4].into_iter().enumerate() { *hw.add(i) = v; } 1 }
#[unsafe(no_mangle)]
unsafe extern "system" fn grSstWinOpen(hwnd: u32, res: i32, _refresh: i32, format: i32, origin: i32, colours: i32, aux: i32) -> i32 {
    log(&format!("open: window {hwnd:x}, resolution {res}, format {format}, origin {origin}, buffers {colours}+{aux}"));
    state().open(HWND(hwnd as usize as *mut _)) }
#[unsafe(no_mangle)]
unsafe extern "system" fn grGammaCorrectionValue(v: f32) { state().gamma = v; }
#[unsafe(no_mangle)]
unsafe extern "system" fn grBufferSwap(_every: i32) { state().swap(); }
#[unsafe(no_mangle)]
unsafe extern "system" fn grBufferClear(colour: u32, _alpha: u32, _depth: u32) { state().clear(argb(colour)); }
#[unsafe(no_mangle)]
unsafe extern "system" fn grRenderBuffer(b: i32) { if b != 1 { log(&format!("render buffer {b}: not made")); } }
#[unsafe(no_mangle)]
unsafe extern "system" fn grClipWindow(x: u32, y: u32, r: u32, b: u32) { state().clip = [x, y, r, b]; }
#[unsafe(no_mangle)]
unsafe extern "system" fn grConstantColorValue(c: u32) { draw().shade.constant = argb(c); }
#[unsafe(no_mangle)]
unsafe extern "system" fn grColorCombine(f: u32, factor: u32, local: u32, other: u32, _invert: i32) { draw().shade.colour_mode = [f, factor, local, other]; }
#[unsafe(no_mangle)]
unsafe extern "system" fn grAlphaCombine(f: u32, factor: u32, local: u32, other: u32, _invert: i32) { draw().shade.alpha_mode = [f, factor, local, other]; }
#[unsafe(no_mangle)]
unsafe extern "system" fn grAlphaBlendFunction(src: u32, dst: u32, _asrc: u32, _adst: u32) { seen(src, dst); draw().shade.more[0] = ((src, dst) == (1, 5)) as u32;
    if (src, dst) != (1, 5) && (src, dst) != (4, 0) { log(&format!("blending {src} {dst}: not made")); } }
#[unsafe(no_mangle)]
unsafe extern "system" fn grColorMask(rgb: i32, _a: i32) { draw().colour_mask = rgb != 0; }
#[unsafe(no_mangle)]
unsafe extern "system" fn grChromakeyMode(on: i32) { draw().shade.more[2] = (on != 0) as u32; }
#[unsafe(no_mangle)]
unsafe extern "system" fn grChromakeyValue(_c: u32) {}
#[unsafe(no_mangle)]
unsafe extern "system" fn grDepthMask(_on: i32) {}
#[unsafe(no_mangle)]
unsafe extern "system" fn grTexCombine(_tmu: i32, _f: i32, _g: i32, _h: i32, _i: i32, _j: i32, _k: i32) {}
#[unsafe(no_mangle)]
unsafe extern "system" fn grTexClampMode(_tmu: i32, _s: i32, _t: i32) {}
#[unsafe(no_mangle)]
unsafe extern "system" fn grTexMipMapMode(_tmu: i32, _m: i32, _b: i32) {}
#[unsafe(no_mangle)]
unsafe extern "system" fn grTexFilterMode(_tmu: i32, _min: i32, _mag: i32) {}
#[unsafe(no_mangle)]
unsafe extern "system" fn grTexMinAddress(_tmu: i32) -> u32 { 0 }
#[unsafe(no_mangle)]
unsafe extern "system" fn grTexMaxAddress(_tmu: i32) -> u32 { 4 << 20 }
#[unsafe(no_mangle)]
unsafe extern "system" fn grTexTextureMemRequired(_evenodd: u32, info: usize) -> u32 { let r = &*record(info); ((r.card_w * r.card_h) as u32 + 7) & !7 }
#[unsafe(no_mangle)]
unsafe extern "system" fn grTexDownloadMipMap(_tmu: i32, at: u32, _evenodd: u32, _info: usize) { state().downloaded(at); }
#[unsafe(no_mangle)]
unsafe extern "system" fn grTexDownloadTable(_tmu: i32, _kind: i32, table: *const u32) { state().palette(std::slice::from_raw_parts(table, 256)); }
#[unsafe(no_mangle)]
unsafe extern "system" fn grTexSource(_tmu: i32, at: u32, _evenodd: u32, info: usize) { state().source(at, record(info)); }
#[unsafe(no_mangle)]
unsafe extern "system" fn grDrawTriangle(a: *const GrVertex, b: *const GrVertex, c: *const GrVertex) {
    let v = [vertex(a), vertex(b), vertex(c)]; state().triangles(&v, &[ahead(a, 0), ahead(b, 1), ahead(c, 2)]); CORNERS = [0; 3]; }
#[unsafe(no_mangle)]
unsafe extern "system" fn grDrawPolygonVertexList(n: i32, v: *const GrVertex) {
    let z: Vec<f32> = (0..n.max(0) as usize).map(|i| ahead(v.add(i), 9)).collect();
    let z: Vec<f32> = (2..z.len()).flat_map(|i| [z[0], z[i - 1], z[i]]).collect();
    let v: Vec<Vertex> = (0..n.max(0) as usize).map(|i| vertex(v.add(i))).collect();
    let t: Vec<Vertex> = (2..v.len()).flat_map(|i| [v[0], v[i - 1], v[i]]).collect(); state().triangles(&t, &z); }
#[unsafe(no_mangle)]
unsafe extern "system" fn grDrawLine(a: *const GrVertex, b: *const GrVertex) {
    let (p, q) = (ahead(a, 9), ahead(b, 9));
    let ((a, b), step) = ((vertex(a), vertex(b)), state().dot());
    let (dx, dy) = ((b.pos[0] / b.pos[3] - a.pos[0] / a.pos[3]) / step[0], (b.pos[1] / b.pos[3] - a.pos[1] / a.pos[3]) / step[1]);
    let l = (dx * dx + dy * dy).sqrt().max(1e-6);
    let (nx, ny) = (-dy / l * step[0] / 2.0, dx / l * step[1] / 2.0);
    let v = [(a, 1.0), (b, 1.0), (b, -1.0), (a, -1.0)].map(|(mut v, d)| { v.pos[0] += nx * d * v.pos[3]; v.pos[1] += ny * d * v.pos[3]; v });
    state().triangles(&[v[0], v[1], v[2], v[0], v[2], v[3]], &[p, q, q, p, q, p]); }
#[unsafe(no_mangle)]
unsafe extern "system" fn grLfbLock(kind: u32, buffer: u32, mode: u32, _origin: i32, _pipeline: i32, info: *mut LfbInfo) -> i32 {
    (*info).ptr = state().lock(kind & 1 != 0, buffer); (*info).stride = 1280; (*info).write_mode = mode; 1 }
#[unsafe(no_mangle)]
unsafe extern "system" fn grLfbUnlock(kind: u32, buffer: u32) -> i32 { state().unlock(kind & 1 != 0, buffer); 1 }

/// Notes each pair of blend factors once.
unsafe fn seen(src: u32, dst: u32) {
    static mut SEEN: u64 = 0;
    let bit = 1u64 << ((src & 7) * 8 + (dst & 7));
    if SEEN & bit == 0 {
        SEEN |= bit;
        crate::log(&format!("blend {src} {dst}"));
    }
}
