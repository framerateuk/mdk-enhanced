//! `glide2x.dll` for MDK (Shiny, 1997): the 3dfx picture drawn with Direct3D 11, at any size and shape, with the
//! game's full-size textures. F10 or Select: our menu; Start or Esc in play: the pause menu. Ctrl+F6: the 3dfx card's picture / the Modern
//! Renderer; Ctrl+F7: the next controller layout; Ctrl+F8: this picture as a file.
#![allow(unsafe_op_in_unsafe_fn, static_mut_refs, non_snake_case, clippy::missing_safety_doc, clippy::too_many_arguments)]

mod between;
mod glide;
mod crt_menu;
mod gpu;
mod menu;
mod overlay;
mod pad;
mod pixel_font;
mod settings;
mod still;

use overlay::pause::{self, Do, Page, Pause};
use gpu::{Draw, Gpu, Look, Over, Vertex};
use std::collections::HashMap;
use std::ffi::c_void;
use std::io::Write;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Media::timeBeginPeriod;
use windows::Win32::System::Diagnostics::Debug::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Memory::*;
use windows::Win32::System::Threading::{GetCurrentProcess, TerminateProcess};
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

pub fn log(text: &str) {
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open("mdk.log") {
        let _ = writeln!(f, "{text}");
    }
}
unsafe fn get<T: Copy>(at: usize) -> T {
    (at as *const T).read_unaligned()
}
unsafe fn put<T>(at: usize, v: T) {
    (at as *mut T).write_unaligned(v)
}

/// What a dot of the hand-written picture holds until the game writes it (565; a colour no picture is likely to have).
pub const UNTOUCHED: u16 = 0xf83e;
/// The box of the 640x480 screen every picture of the game is in: x, y, width, height.
const BOX: [f32; 4] = [20.0, 60.0, 600.0, 360.0];
/// Half the view's width and height against the zoom, a pair for each kind of stage (each used in one place).
const VIEWS: [(usize, usize); 4] = [(0x48bf3c, 0x48bf4c), (0x48dc54, 0x48dc64), (0x48dfe0, 0x48dff0), (0x48e098, 0x48e0a8)];

struct Step {
    frame: u32,
    what: String,
    arg: [String; 2],
}
struct Texture {
    id: i32,
    from: *const glide::Tex,
    colours: u64,
}

pub struct State {
    hwnd: HWND,
    gpu: Option<Gpu>,
    draw: Draw,
    gamma: f32,
    modern: bool,
    window: (u32, u32),
    refresh: u32,
    hand: Vec<u16>,
    pub clip: [u32; 4],
    /// By their place in the card's memory.
    textures: HashMap<u32, Texture>,
    colours: ([u32; 256], u64),
    now: (u32, *const glide::Tex),
    /// From the card's texture places to 0-1.
    uv: [f32; 2],
    /// The sky's texture, and what it was made from.
    sky: (i32, u64),
    /// The same for the ground below a fall, and the 16 pictures of the haze over it.
    ground: (i32, u64),
    haze: [(i32, u64); 16],
    frame: u32,
    /// Written by hand, read, clears, textures made.
    count: [u32; 4],
    second: (Instant, u32),
    steps: Vec<Step>,
    /// Tests: a picture of the next one in between; what so many steps consist of.
    mid: Option<String>,
    tell: u32,
    dump: bool,
    /// Something of this frame was drawn over the whole width.
    wide: bool,
    saved: u32,
    smooth: i32,
    between: between::Between,
    /// We wait between the game's steps, not the game.
    pub steady: bool,
    /// When the next picture is due.
    due: Instant,
    set: settings::Settings,
    menu: overlay::Menu,
    crt: crt_menu::Crt,
    /// The pause menu (the settings may be open over it), and a word about what was done, for a while.
    pause: Option<Pause>,
    word: Option<(String, Instant)>,
    /// The scheme whose buttons the menu shows; what is asked for; a level is behind it.
    shown: usize,
    ask: Option<menu::Ask>,
    playing: bool,
    /// Our pointer in the menu, once the mouse was moved.
    mouse: Option<(i32, i32)>,
    /// Since when counted, how many, the last result.
    fps: (Instant, u32, u32),
    /// For the log: the last picture, how many, the longest between two, how many of those too long.
    shows: (Instant, u32, f32, u32),
}
static mut STATE: Option<State> = None;
pub fn state() -> &'static mut State {
    unsafe { STATE.as_mut().unwrap() }
}

unsafe fn client(hwnd: HWND) -> (u32, u32) {
    let mut r = RECT::default();
    let _ = GetClientRect(hwnd, &mut r);
    (r.right.max(1) as u32, r.bottom.max(1) as u32)
}

impl State {
    unsafe fn open(&mut self, hwnd: HWND) -> i32 {
        let mut mi = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let _ = GetMonitorInfoW(MonitorFromWindow(hwnd, MONITOR_DEFAULTTOPRIMARY), &mut mi);
        let mut r = mi.rcMonitor;
        // (tests: another screen's size)
        if let Some((w, h)) = std::env::var("MDK_SIZE").ok().and_then(|s| s.split_once('x').and_then(|(w, h)| Some((w.parse::<i32>().ok()?, h.parse::<i32>().ok()?)))) {
            (r.right, r.bottom) = (r.left + w, r.top + h);
        }
        if GAME_PROC == 0 {
            GAME_PROC = SetWindowLongA(hwnd, GWL_WNDPROC, window_proc as *const () as i32);
        }
        SetWindowLongW(hwnd, GWL_STYLE, (WS_POPUP | WS_VISIBLE).0 as i32);
        let _ = SetWindowPos(hwnd, Some(HWND_TOP), r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_FRAMECHANGED | SWP_SHOWWINDOW);
        let mut dm = DEVMODEW { dmSize: size_of::<DEVMODEW>() as u16, ..Default::default() };
        let _ = EnumDisplaySettingsW(None, ENUM_CURRENT_SETTINGS, &mut dm);
        self.refresh = dm.dmDisplayFrequency;
        (self.hwnd, self.window) = (hwnd, client(hwnd));
        timeBeginPeriod(1);
        if self.gpu.is_none() {
            let (size, samples) = self.size();
            match Gpu::new(hwnd, self.window, size, samples, self.crt.live.clone()) {
                Ok(g) => self.gpu = Some(g),
                Err(e) => {
                    log(&format!("Direct3D 11: {e}"));
                    return 0;
                }
            }
        }
        log(&format!("window {}x{}, {} Hz", self.window.0, self.window.1, self.refresh));
        self.views();
        pad::start(hwnd);
        1
    }
    fn size(&self) -> ((u32, u32), u32) {
        let (w, h) = self.window;
        let lines = if self.set.lines <= 0 { h } else { h.min(self.set.lines as u32) };
        // (a CRT filter's lines)
        let lines = self.crt.lines((w, h)).map_or(lines, |s| s.1);
        if self.modern { (((w as f32 * lines as f32 / h as f32).round() as u32, lines), self.set.samples.clamp(1, 8) as u32) } else { ((640, 480), 1) }
    }
    /// How much more than the game's 5:3 box the screen shows: across, down.
    fn extra(&self) -> [f32; 2] {
        let k = self.window.0 as f32 / self.window.1 as f32 / (BOX[2] / BOX[3]);
        if self.modern { [k.max(1.0), (1.0 / k).max(1.0)] } else { [1.0; 2] }
    }
    /// The game's cameras see that much.
    unsafe fn views(&self) {
        let e = self.extra();
        // (so far only the main view is drawn that wide)
        put(0x48bf3c, 0.5f32 * e[0]);
        put(0x48bf40, 360.0f32 * e[1]);
        for (across, down) in &VIEWS[2..3] {
            let (across, down) = (*across, *down);
            put(across, 0.5f32 * e[0]);
            put(down, 0.5f64 * e[1] as f64);
        }
    }
    /// The world is being drawn, not a picture laid over it.
    fn world(&self) -> bool {
        unsafe { WORLD }
    }
    /// How far the game has moved its box for this picture (explosions). All of ours is drawn as if it had not, and
    /// the finished picture is moved.
    fn shake(&self) -> [f32; 2] {
        if !self.modern || !unsafe { SHAKEN } {
            return [0.0; 2];
        }
        [unsafe { get::<i32>(0x492be0) } as f32 - BOX[0], unsafe { get::<i32>(0x492be4) } as f32 - BOX[1]]
    }
    /// A point of the game's 640x480 screen; from -1 to 1, y upwards.
    fn place(&self, x: f32, y: f32) -> [f32; 2] {
        if !self.modern {
            return [x / 320.0 - 1.0, 1.0 - y / 240.0];
        }
        let s = self.shake();
        let (x, y) = (x - s[0], y - s[1]);
        let e = if self.world() { [unsafe { 1.0 / MARGIN }; 2] } else { self.extra() };
        [((x - BOX[0]) / BOX[2] * 2.0 - 1.0) / e[0], (1.0 - (y - BOX[1]) / BOX[3] * 2.0) / e[1]]
    }
    fn textured(&self) -> bool {
        self.draw.shade.colour_mode[3] == 1
    }
    fn dot(&self) -> [f32; 2] {
        let (a, b) = (self.place(0.0, 0.0), self.place(1.0, 1.0));
        [b[0] - a[0], b[1] - a[1]]
    }
    /// All of the picture, or what the clip window leaves of it (the game fills rectangles that way, 471d28).
    fn clear(&mut self, colour: [f32; 4]) {
        self.count[2] += 1;
        let [x, y, r, b] = self.clip.map(|v| v as f32);
        if [x, y, r, b] == [0.0, 0.0, 640.0, 480.0] {
            if let Some(g) = &mut self.gpu {
                g.clear(colour, 1.0, true, false);
            }
        } else if r > x && b > y {
            let (p, q) = (self.place(x, y), self.place(r, b));
            self.fill([p[0], p[1], q[0], q[1]], [colour[0], colour[1], colour[2], 1.0], -1, [0.0; 4]);
        }
    }
    /// A rectangle (-1 to 1: left, top, right, bottom) in one colour, or of a texture.
    fn fill(&mut self, at: [f32; 4], colour: [f32; 4], texture: i32, uv: [f32; 4]) {
        let mut d = Draw::default();
        d.shade.constant = colour;
        d.shade.colour_mode = [3, 8, 1, if texture >= 0 { 1 } else { 2 }];
        d.shade.alpha_mode = [3, 8, 1, 2];
        // (-2: as clear as the texture says)
        d.shade.more[0] = if colour[3] == -2.0 { 2 } else { (colour[3] < 1.0) as u32 };
        d.texture = texture;
        let c = |i: usize, j: usize| Vertex { pos: [at[i], at[j], 0.0, 1.0], colour: [1.0; 4], uv: [uv[i], uv[j], 1.0] };
        let v = [c(0, 1), c(2, 1), c(2, 3), c(0, 1), c(2, 3), c(0, 3)];
        if let Some(g) = &mut self.gpu {
            g.add(&d, &v);
        }
        if self.between.on {
            self.between.fill(&d, &v, (texture >= 0 && texture == self.ground.0).then_some(uv));
        }
    }

    /// The ground below a fall (46f6a0): a map of 1024x1024 seen straight from above, mixed towards the haze by
    /// 16 pictures in turn, each a dither pattern of nine strengths, which we smooth out.
    unsafe fn ground(&mut self, s: usize) -> bool {
        let map = get::<usize>(0x4e5de8);
        if !self.modern || map == 0 || get::<u32>(0x53970c) != 0 {
            return false;
        }
        let rgb = |c: u16| [(c >> 11) as f32 * 255.0 / 31.0, (c >> 5 & 63) as f32 * 255.0 / 63.0, (c & 31) as f32 * 255.0 / 31.0];
        let colours: [[f32; 3]; 256] = std::array::from_fn(|i| rgb(get::<u16>(get::<usize>(s + 0x30) + i * 2)));
        let solid = |i: u8| { let c = colours[i as usize]; [c[0] as u8, c[1] as u8, c[2] as u8, 255] };
        let mix = |a: u64, v: u64| (a ^ v).wrapping_mul(0x100000001b3).rotate_left(5);
        let mark = colours.iter().fold(map as u64, |a, c| mix(a, (c[0] * 65536.0 + c[1] * 256.0 + c[2]) as u64));
        let wide = self.extra();
        let Some(g) = &mut self.gpu else { return false };
        if self.ground.0 < 0 {
            self.ground.0 = g.new_texture(100_000);
        }
        let pixels = std::slice::from_raw_parts(map as *const u8, 1 << 20);
        if self.ground.1 != mark {
            self.ground.1 = mark;
            g.load_texture(self.ground.0 as usize, (1024, 1024), &pixels.iter().map(|p| solid(*p)).collect::<Vec<_>>());
        } else {
            // the trail of the minecrawler grows
            let row = get::<i32>(0x4e5df4).clamp(0, 1000) as usize;
            let part: Vec<[u8; 4]> = (row..row + 24).flat_map(|y| (480..544).map(move |x| y * 1024 + x)).map(|i| solid(pixels[i])).collect();
            g.change_texture(self.ground.0 as usize, [480, row as u32, 64, 24], &part);
        }
        // how strong each of the nine is, and its colour
        let table = s + 0x34;
        let turn = get::<u32>(0x4e5db4) as usize & 15;
        let mark = (0..2304).step_by(7).fold(wide[0].to_bits() as u64 ^ (wide[1].to_bits() as u64) << 32, |a, i| mix(a, get::<u16>(table + i * 2) as u64));
        if self.haze[turn].1 != mark {
            self.haze[turn].1 = mark;
            let mean = |c: &[[f32; 3]; 256], k: usize| c.iter().map(|c| c[k]).sum::<f32>() / 256.0;
            let mut strengths = [[0.0f32; 4]; 10];
            for level in 0..9 {
                let there: [[f32; 3]; 256] = std::array::from_fn(|i| rgb(get::<u16>(table + (level * 256 + i) * 2)));
                let (mut both, mut own) = (0.0, 0.001);
                for k in 0..3 {
                    let (a, b) = (mean(&colours, k), mean(&there, k));
                    for i in 0..256 {
                        both += (colours[i][k] - a) * (there[i][k] - b);
                        own += (colours[i][k] - a).powi(2);
                    }
                }
                let left = (both / own).clamp(0.0, 1.0);
                for k in 0..3 {
                    strengths[level][k] = mean(&there, k) - left * mean(&colours, k);
                }
                strengths[level][3] = 1.0 - left;
            }
            // (9: clear)
            let mut box_ = vec![9u8; 600 * 360];
            let mut at = get::<usize>(s + 0x20);
            // (each row twice)
            for y in 0..180 {
                let mut x = y * 1200;
                for part in 0..3 {
                    let n = get::<u32>(at) as usize * 4;
                    at += 4;
                    if n > y * 1200 + 600 - x {
                        self.haze[turn].1 = 0;
                        return false;
                    }
                    if part != 1 {
                        for i in 0..n {
                            box_[x + i] = get::<u8>(at + i).min(8);
                        }
                        at += n;
                    }
                    x += n;
                }
                box_.copy_within(y * 1200..y * 1200 + 600, y * 1200 + 600);
            }
            // a point for each 4 of the game's; its rays go on outwards beyond the box
            let (w, h) = ((150.0 * wide[0]) as usize, (90.0 * wide[1]) as usize);
            let mut all = Vec::with_capacity(w * h);
            for j in 0..h {
                for i in 0..w {
                    let (x, y) = ((i as f32 + 0.5 - w as f32 / 2.0) * 4.0, (j as f32 + 0.5 - h as f32 / 2.0) * 4.0);
                    let k = (296.0 / x.abs()).min(176.0 / y.abs()).min(1.0);
                    let (x, y) = ((x * k + 300.0) as usize, (y * k + 180.0) as usize);
                    let mut sum = [0.0f32; 4];
                    for b in y - 4..y + 4 {
                        for a in x - 4..x + 4 {
                            let s = strengths[box_[b * 600 + a] as usize];
                            (0..4).for_each(|k| sum[k] += s[k] / 64.0);
                        }
                    }
                    let of = |k: usize| (sum[k] / sum[3].max(0.004)).clamp(0.0, 255.0) as u8;
                    all.push([of(0), of(1), of(2), (sum[3] * 255.0).round() as u8]);
                }
            }
            if self.haze[turn].0 < 0 {
                self.haze[turn].0 = g.new_texture(100_000);
            }
            g.load_texture(self.haze[turn].0 as usize, (w, h), &all);
        }
        let start = get::<usize>(s + 0x18) as i32 - map as i32;
        let part = |i: usize| get::<u32>(s + i) as f32 / 4294967296.0;
        let step = [get::<i32>(s + 0x10) as f32 + part(8), (get::<i32>(s + 0x14) >> 10) as f32 + part(0xc)];
        let middle = [(start & 1023) as f32 + part(0) + 300.0 * step[0], (start >> 10) as f32 + part(4) + 180.0 * step[1]];
        let half = [300.0 * step[0] * wide[0], 180.0 * step[1] * wide[1]];
        let edge = |i: usize, side: f32| (middle[i] + side * half[i]) / 1024.0;
        self.wide = true;
        self.fill([-1.0, 1.0, 1.0, -1.0], [1.0; 4], self.ground.0, [edge(0, -1.0), edge(1, -1.0), edge(0, 1.0), edge(1, 1.0)]);
        self.fill([-1.0, 1.0, 1.0, -1.0], [1.0, 1.0, 1.0, -2.0], self.haze[turn].0, [0.003, 0.005, 0.997, 0.995]);
        true
    }

    /// The sky (471e80): a wide picture round the horizon, one of its dots for each of the 600x360 view, one colour above and one below.
    unsafe fn sky(&mut self) -> bool {
        let (w, h, px) = (get::<i32>(0x552d90), get::<i32>(0x552d94), get::<usize>(0x492ca8));
        if !WORLD || !self.modern || get::<u32>(0x5396f8) != 0 || px == 0 || !(1..=8192).contains(&w) || !(1..=8192).contains(&h) {
            return false;
        }
        let px = std::slice::from_raw_parts(px as *const u16, (w * h) as usize);
        let mark = px.iter().step_by(61).fold((w as u64) << 32 | h as u64, |a, p| (a ^ *p as u64).wrapping_mul(0x100000001b3));
        let Some(g) = &mut self.gpu else { return false };
        if self.sky.0 < 0 {
            self.sky.0 = g.new_texture(100_000);
        }
        if self.sky.1 != mark {
            self.sky.1 = mark;
            let five = |v: u16| ((v & 31) as u32 * 255 / 31) as u8;
            let all: Vec<[u8; 4]> = px.iter().map(|c| [five(c >> 11), ((c >> 5 & 63) as u32 * 255 / 63) as u8, five(*c), 255]).collect();
            g.load_texture(self.sky.0 as usize, (w as usize, h as usize), &all);
            log(&format!("sky {w}x{h}"));
        }
        let h = h as f32;
        self.wide = true;
        let turn = get::<f32>(0x538d14);
        let turn = if turn < 0.0 { turn + get::<f64>(0x49003c) as f32 } else { turn };
        let across = turn * get::<f32>(0x490044) + get::<i32>(0x552dc0) as f32;
        let down = h * get::<f32>(0x538da8) + get::<i32>(0x552dbc) as f32;
        // (kept as one thing: a picture in between draws it anew)
        let on = std::mem::take(&mut self.between.on);
        if on {
            self.between.sky(across, down);
        }
        self.draw_sky(across, down);
        self.between.on = on;
        true
    }
    unsafe fn draw_sky(&mut self, across: f32, down: f32) {
        let (w, h) = (get::<i32>(0x552d90) as f32, get::<i32>(0x552d94) as f32);
        let e = self.extra();
        let (half_w, half_h) = (BOX[2] / 2.0 * e[0], BOX[3] / 2.0 * e[1]);
        let (u, v) = ([(across - half_w) / w, (across + half_w) / w], |y: f32| (y / h).clamp(0.5 / h, 1.0 - 0.5 / h));
        // where the picture's first and last row are in the view, -1 to 1
        let row = |y: f32| ((down - y) / half_h).clamp(-1.0, 1.0);
        let (first, last) = (row(0.0), row(h));
        let plain = |i: usize| {
            let c = get::<u32>(0x552808 + (get::<u32>(i) as usize & 255) * 4);
            [(c >> 16 & 255) as f32 / 255.0, (c >> 8 & 255) as f32 / 255.0, (c & 255) as f32 / 255.0, 1.0]
        };
        if first < 1.0 {
            self.fill([-1.0, 1.0, 1.0, first], plain(0x552da0), -1, [0.0; 4]);
        }
        if last > -1.0 {
            self.fill([-1.0, last, 1.0, -1.0], plain(0x552db0), -1, [0.0; 4]);
        }
        if first > last {
            self.fill([-1.0, first, 1.0, last], [1.0; 4], self.sky.0, [u[0], v(down - first * half_h), u[1], v(down - last * half_h)]);
        }
        // a colour over all of it
        let c = get::<u32>(0x492c08);
        if c >> 24 != 0 {
            self.fill([-1.0, 1.0, 1.0, -1.0], [(c >> 16 & 255) as f32 / 255.0, (c >> 8 & 255) as f32 / 255.0, (c & 255) as f32 / 255.0, (c >> 24) as f32 / 255.0], -1, [0.0; 4]);
        }
    }

    fn downloaded(&mut self, at: u32) {
        if let Some(t) = self.textures.get_mut(&at) {
            t.from = std::ptr::null();
        }
    }
    fn palette(&mut self, colours: &[u32]) {
        if self.colours.0 != colours {
            self.colours.0.copy_from_slice(colours);
            self.colours.1 = colours.iter().fold(0xcbf29ce484222325, |h, c| (h ^ *c as u64).wrapping_mul(0x100000001b3));
        }
    }
    unsafe fn source(&mut self, at: u32, from: *const glide::Tex) {
        self.now = (at, from);
        let r = &*from;
        let most = r.card_w.max(r.card_h) as f32;
        self.uv = [most / r.card_w as f32 / 256.0, most / r.card_h as f32 / 256.0];
    }
    /// The texture asked for last, in the colours set since.
    unsafe fn texture(&mut self) -> i32 {
        let (at, from) = self.now;
        if from.is_null() {
            return -1;
        }
        let Some(g) = &mut self.gpu else { return -1 };
        let t = self.textures.entry(at).or_insert_with(|| {
            Texture { id: g.new_texture(100_000), from: std::ptr::null(), colours: 0 }
        });
        if t.from != from || t.colours != self.colours.1 {
            (t.from, t.colours) = (from, self.colours.1);
            self.count[3] += 1;
            let r = &*from;
            let holes = r.flags & 1 != 0;
            let of = |i: u8| {
                let c = self.colours.0[i as usize];
                if holes && i == 0 { [0; 4] } else { [(c >> 16) as u8, (c >> 8) as u8, c as u8, 255] }
            };
            let (w, h) = (r.w.max(1) as usize, r.h.max(1) as usize);
            let (w, h, px): (usize, usize, Vec<[u8; 4]>) = if self.modern {
                (w, h, std::slice::from_raw_parts(r.pixels, w * h).iter().map(|i| of(*i)).collect())
            } else {
                // (as the game cuts it down for the card, 471c68)
                let (cw, ch) = (r.card_w as usize, r.card_h as usize);
                (cw, ch, (0..cw * ch).map(|i| of(*r.pixels.add(i / cw * h / ch * w + i % cw * w / cw))).collect())
            };
            g.load_texture(t.id as usize, (w, h), &px);
        }
        t.id
    }

    fn triangles(&mut self, v: &[Vertex], ahead: &[f32]) {
        self.draw.texture = if self.textured() { unsafe { self.texture() } } else { -1 };
        if self.dump {
            let mut calls = String::new();
            let here = 0usize;
            for i in 0..900 {
                let a = unsafe { get::<usize>(&here as *const usize as usize + i * 4) };
                if (0x401005..0x48a000).contains(&a) && calls.len() < 70 && unsafe { get::<u8>(a - 5) == 0xe8 } {
                    calls += &format!(" {a:x}");
                }
            }
            let p: Vec<String> = v.iter().take(3).map(|v| format!("({:.3} {:.3} w{:.2} uv {:.3} {:.3})", v.pos[0] / v.pos[3], v.pos[1] / v.pos[3], v.pos[3], v.uv[0], v.uv[1])).collect();
            let s = &self.draw.shade;
            log(&format!("tri {} world {} colour {:?} alpha {:?} more {:?} tex {} {}{calls}", v.len() / 3, self.world() as u8, s.colour_mode, s.alpha_mode, s.more, self.draw.texture, p.join(" ")));
        }
        // (the game makes flat pictures as large as its own view needs them)
        let small: Vec<Vertex>;
        let mut v = v;
        if let (Some(c), k) = (self.between.middle(), wider()) {
            let c = self.place(c[0] + unsafe { get::<i32>(0x492be0) } as f32, c[1] + unsafe { get::<i32>(0x492be4) } as f32);
            small = v.iter().map(|v| { let mut v = *v; (0..2).for_each(|i| v.pos[i] = (c[i] + (v.pos[i] / v.pos[3] - c[i]) / k[i]) * v.pos[3]); v }).collect();
            v = &small;
        }
        self.draw.shade.size[3] = (self.modern && self.set.smooth == 0) as u32 as f32;
        let d = self.draw;
        self.wide |= self.world();
        // one colour over the whole box (fades, flashes): over the whole screen
        let e = self.extra();
        if d.texture < 0 && !self.world() && e != [1.0; 2] && (0..2).all(|i| [-1.0, 1.0].iter().all(|side| v.iter().any(|p| p.pos[i] / p.pos[3] * e[i] * side > 0.99))) {
            let mut all = v.to_vec();
            all.iter_mut().for_each(|p| (p.pos[0], p.pos[1]) = (p.pos[0] * e[0], p.pos[1] * e[1]));
            if let Some(g) = &mut self.gpu {
                g.add(&d, &all);
            }
            if self.between.on {
                self.between.fill(&d, &all, None);
            }
        } else if let Some(g) = &mut self.gpu {
            g.add(&d, v);
            if self.between.on {
                self.between.triangles(&d, v, ahead);
            }
        }
    }

    /// The game writes its picture by hand (what it leaves alone stays as it was), or reads it.
    unsafe fn lock(&mut self, write: bool, buffer: u32) -> *mut u16 {
        if write {
            self.count[0] += 1;
            self.hand.fill(UNTOUCHED);
        } else {
            self.count[1] += 1;
            let e = self.extra();
            // (where the 640x480 screen lies in ours; beyond its box: nothing)
            let part = if self.modern {
                let (x, y) = (0.5 / e[0], 0.5 / e[1]);
                let (px, py) = (2.0 * x / BOX[2], 2.0 * y / BOX[3]);
                [0.5 - x - 20.0 * px, 0.5 - y - 60.0 * py, 0.5 + x + 20.0 * px, 0.5 + y + 60.0 * py]
            } else {
                [0.0, 0.0, 1.0, 1.0]
            };
            if let Some(g) = &mut self.gpu {
                if let Err(e) = g.read(buffer, &mut self.hand, part) {
                    log(&format!("reading the picture: {e}"));
                }
            }
        }
        if self.dump {
            log(&format!("lock write {write} buffer {buffer}"));
        }
        self.hand.as_mut_ptr()
    }
    unsafe fn unlock(&mut self, write: bool, _buffer: u32) {
        if !write {
            return;
        }
        let row = |y: usize| &self.hand[y * 640..(y + 1) * 640];
        let used = |y: &usize| row(*y).iter().any(|p| *p != UNTOUCHED);
        let Some(first) = (0..480).find(used) else { return };
        let end = (0..480).rev().find(used).unwrap() + 1;
        let (mut left, mut right) = (640, 0);
        for y in first..end {
            left = row(y)[..left].iter().position(|p| *p != UNTOUCHED).unwrap_or(left);
            right += row(y)[right..].iter().rposition(|p| *p != UNTOUCHED).map_or(0, |i| i + 1);
        }
        if self.dump {
            let pink: Vec<String> = (0..self.hand.len()).filter(|i| { let c = self.hand[*i]; c != UNTOUCHED && c >> 11 > 24 && c >> 5 & 63 < 30 && c & 31 > 24 }).take(12).map(|i| format!("{},{}={:x}", i % 640, i / 640, self.hand[i])).collect();
            log(&format!("pink: {}", pink.join(" ")));
            log(&format!("by hand: {left}-{right}, {first}-{end}"));
        }
        let mut d = Draw::default();
        d.shade.colour_mode = [3, 8, 1, 1];
        d.shade.size = [640.0, 480.0, 1.0, 0.0];
        let world = std::mem::replace(&mut WORLD, false);
        let corners = [self.place(left as f32, first as f32), self.place(right as f32, end as f32)];
        WORLD = world;
        if let Some(g) = &mut self.gpu {
            let made = g.picture(&self.hand, (left, right), (first, end), d, corners);
            if let (Some((v, seen)), true) = (made, self.between.on) {
                self.between.picture(&d, &v, seen);
            }
        }
    }

    unsafe fn swap(&mut self) {
        // beside a picture of the game's size (menus, the sniper's helmet): nothing left over from the world
        let [x, y] = self.extra().map(|e| 1.0 / e);
        if (!std::mem::take(&mut self.wide) | std::mem::take(&mut FRAMED)) && self.modern {
            for at in [[-1.0, 1.0, -x, -1.0], [x, 1.0, 1.0, -1.0], [-1.0, 1.0, 1.0, y], [-1.0, -y, 1.0, -1.0]] {
                if at[2] > at[0] && at[1] > at[3] {
                    self.fill(at, [0.0, 0.0, 0.0, 1.0], -1, [0.0; 4]);
                }
            }
        }
        self.frame += 1;
        self.dump = false;
        let mut shot = self.test();
        for key in std::mem::take(&mut KEYS) {
            if key == VK_F6.0 {
                self.set.modern = 1 - self.set.modern;
                self.set.save();
                self.use_settings();
            } else if key == VK_F7.0 {
                self.set.scheme = (self.set.scheme + 1).rem_euclid(pad::LAYOUTS.len() as i32);
                self.set.save();
                self.use_settings();
            } else {
                self.saved += 1;
                shot = Some(format!("picture{:02}.bmp", self.saved));
            }
        }
        let window = client(self.hwnd);
        if window != self.window {
            self.window = window;
            self.set_modern(self.modern);
        }
        let (w, h) = (self.window.0 as f32, self.window.1 as f32);
        let (mw, mh) = (w.min(h * 4.0 / 3.0).round(), h.min(w * 0.75).round());
        let at = if self.modern { [0.0, 0.0, w, h] } else { [((w - mw) / 2.0).floor(), ((h - mh) / 2.0).floor(), mw, mh] };
        let (s, e) = (self.shake(), self.extra());
        let (x, y) = (s[0] / BOX[2] / e[0], s[1] / BOX[3] / e[1]);
        let look = Look { window: self.window, part: [-x, -y, 1.0 - x, 1.0 - y], at, near: !self.modern, gamma: self.gamma };
        let over = self.over();
        // the pictures between the last step and this one
        let paced = still::paced() && self.rate() > 30;
        let all = if paced { (self.rate() / 30) as u32 } else { 1 };
        // (the display's own beat is the best one, where it fits)
        let beat = (self.refresh as i32 - all as i32 * 30).abs() <= 2;
        let mut left = all;
        if all > 1 && self.between.any() {
            for i in 1..all {
                self.between(i as f32 / all as f32, &look, &over, !beat);
                left -= 1;
            }
        }
        if paced && !beat {
            self.wait(left);
        }
        if let Some(g) = &mut self.gpu {
            if let Err(e) = g.show(&look, &over, if paced && beat { left } else { 1 }, shot.as_deref()) {
                log(&format!("showing the picture: {e}"));
            }
        }
        self.gap();
        self.fps.1 += all - left;
        if self.tell > 0 {
            self.tell -= 1;
            log(&format!("{} {}", self.between.any(), self.between.text()));
        }
        self.between.done();
        MARGIN = 1.0;
        self.between.on = self.rate() > 30;
        self.steady = self.rate() > 30;
        self.our_menu(&look);
        self.fps.1 += 1;
        let t = self.fps.0.elapsed().as_secs_f32();
        if t >= 0.5 {
            self.fps = (Instant::now(), 0, (self.fps.1 as f32 / t).round() as u32);
        }
        self.second.1 += 1;
        let t = self.second.0.elapsed().as_secs_f32();
        if t >= 5.0 {
            let n = self.second.1 as f32;
            let draws = self.gpu.as_mut().map_or(0, |g| std::mem::take(&mut g.draws));
            let c = std::mem::take(&mut self.count).map(|c| c as f32 / n);
            log(&format!("frame {}: {:.1} a second; a frame: {:.0} draws, {:.2} written, {:.2} read, {:.2} clears, {:.2} textures made; {:.1} shown, longest {:.0} ms, {} late", self.frame, n / t, draws as f32 / n, c[0], c[1], c[2], c[3], self.shows.1 as f32 / t, self.shows.2, self.shows.3));
            self.shows = (self.shows.0, 0, 0.0, 0);
            self.second = (Instant::now(), 0);
        }
    }
    /// Pictures a second: no more than the display shows.
    fn rate(&self) -> i32 {
        (self.set.rate.min(self.refresh as i32 + 2) / 30 * 30).max(30)
    }
    /// How long the last one stayed.
    fn gap(&mut self) {
        let t = self.shows.0.elapsed().as_secs_f32() * 1000.0;
        self.shows = (Instant::now(), self.shows.1 + 1, self.shows.2.max(t), self.shows.3 + (t > 1500.0 / self.rate() as f32) as u32);
    }
    /// Until the picture after `n` more of them is due.
    fn wait(&mut self, n: u32) {
        let (step, now) = (Duration::from_secs_f64(n as f64 / self.rate() as f64), Instant::now());
        self.due += step;
        // (late, or after a pause: from now on)
        if self.due < now || self.due > now + step * 2 {
            self.due = now;
        }
        let left = self.due - now;
        if left > Duration::from_micros(1500) {
            std::thread::sleep(left - Duration::from_micros(1500));
        }
        while Instant::now() < self.due {
            std::hint::spin_loop();
        }
    }
    /// One picture `t` of the way from the last step to this one.
    unsafe fn between(&mut self, t: f32, look: &Look, over: &[Over], wait: bool) {
        let world = WORLD;
        let moved = self.between.moved(t, |x, y, w| {
            WORLD = w;
            self.place(x + get::<i32>(0x492be0) as f32, y + get::<i32>(0x492be4) as f32)
        });
        WORLD = world;
        if !self.gpu.as_mut().is_some_and(|g| g.begin_between()) {
            return;
        }
        self.between.on = false;
        let parts = std::mem::take(&mut self.between.parts);
        for part in &parts {
            match part {
                between::Part::Sky => {
                    let round = get::<f64>(0x49003c) as f32 * get::<f32>(0x490044).abs();
                    let [across, down] = self.between.sky_at(t, round.max(1.0));
                    self.draw_sky(across, down);
                }
                between::Part::Draw { draw, picture, verts, .. } => {
                    let Some(g) = &mut self.gpu else { continue };
                    let v = &moved[verts.clone()];
                    match picture {
                        Some(p) => g.add_picture(draw, p.clone(), v),
                        None => g.add(draw, v),
                    }
                }
            }
        }
        self.between.parts = parts;
        if wait {
            self.wait(1);
        }
        let shot = self.mid.take();
        if let Some(g) = &mut self.gpu {
            if let Err(e) = g.end_between(look, over, 1, shot.as_deref()) {
                log(&format!("showing a picture between: {e}"));
            }
        }
        self.gap();
    }
    /// What of ours lies over the picture.
    fn over(&self) -> Vec<Over> {
        let (w, h) = self.window;
        // (and with this key down no CRT filter does)
        if let Some(key) = self.crt.hold_key() {
            let held = unsafe { GetForegroundWindow() == self.hwnd && GetAsyncKeyState(MapVirtualKeyW(key, MAPVK_VSC_TO_VK_EX) as i32) < 0 };
            self.crt.live.hold.store(held, std::sync::atomic::Ordering::Relaxed);
        }
        let mut all = Vec::new();
        let mut lay = |c: overlay::Canvas, scale: u32, corner: bool| {
            let (cw, ch) = (c.w as u32 * scale, c.h as u32 * scale);
            let at = if corner { [6 * scale, h.saturating_sub(ch + 6 * scale)] } else { [w.saturating_sub(cw) / 2, h.saturating_sub(ch) / 2] };
            all.push(Over { size: (c.w as u32, c.h as u32), pixels: c.px, at: [at[0] as f32, at[1] as f32, cw as f32, ch as f32] });
        };
        if self.set.show_fps != 0 {
            lay(overlay::label(&format!("{} FPS", self.fps.2)), overlay::ui_scale(h), true);
        }
        if let Some((text, _)) = self.word.as_ref().filter(|w| w.1.elapsed() < Duration::from_secs(2)) {
            lay(overlay::label(text), overlay::ui_scale(h), true);
            // (above the frame rate)
            if self.set.show_fps != 0 {
                let up = all[1].at[3] + 2.0;
                all[1].at[1] -= up;
            }
        }
        let mut lay = |c: overlay::Canvas, scale: u32, _| {
            let (cw, ch) = (c.w as u32 * scale, c.h as u32 * scale);
            all.push(Over { size: (c.w as u32, c.h as u32), pixels: c.px, at: [(w.saturating_sub(cw) / 2) as f32, (h.saturating_sub(ch) / 2) as f32, cw as f32, ch as f32] });
        };
        if self.menu.open || self.pause.is_some() {
            let (c, scale) = match &self.pause {
                Some(p) if !self.menu.open => p.paint((w, h)),
                _ => overlay::paint(&self.menu, w, h),
            };
            lay(c, scale, false);
            // (the game behind it darker)
            all.insert(0, Over { size: (1, 1), pixels: vec![[0, 0, 0, 115]], at: [0.0, 0.0, w as f32, h as f32] });
            if let Some((x, y)) = self.mouse {
                let c = overlay::pointer();
                all.push(Over { size: (c.w as u32, c.h as u32), at: [x as f32, y as f32, (c.w as u32 * scale) as f32, (c.h as u32 * scale) as f32], pixels: c.px });
            }
        }
        all
    }
    /// The settings take effect. True: the game has to draw its picture anew.
    fn use_settings(&mut self) -> bool {
        let part = |v: i32, least: i32, most: i32| v.clamp(least, most) as f32 / 100.0;
        let s = &self.set;
        pad::pad().setup = pad::Setup {
            layout: s.layout(), dead: part(s.rest_zone, 0, 90), speed: part(s.turn_speed, 10, 400), aim_speed: part(s.aim_speed, 10, 400), invert: s.invert_look != 0,
            always_run: s.always_run != 0, free_look: s.free_look != 0, mouse_look: s.mouse_look != 0, mouse_speed: part(s.mouse_speed, 10, 400),
        };
        let was = (self.modern, self.size());
        self.modern = self.set.modern != 0;
        let new = was != (self.modern, self.size()) || self.set.smooth != self.smooth;
        if new {
            self.smooth = self.set.smooth;
            self.set_modern(self.modern);
        }
        new
    }
    /// The game reads its settings after our DLL is loaded: what of ours is in its places, once it asks for the keys.
    unsafe fn use_mouse(&self) {
        // (Z: nothing)
        put(menu::MOUSE_WAYS + 1, if self.set.mouse_look != 0 { b'Z' } else { b'B' });
        for scheme in 0..2 {
            for (i, counts) in [16.0f32, 16.0].into_iter().enumerate() {
                put(menu::MOUSE_COUNTS + scheme * 12 + i * 4, counts * 100.0 / self.set.mouse_speed.clamp(10, 400) as f32);
            }
        }
    }

    /// Our menu. While it is open the game stays in here; only to have a new picture drawn it goes on for one frame.
    unsafe fn our_menu(&mut self, look: &Look) {
        if !self.menu.open && self.pause.is_none() {
            let keys = std::mem::take(&mut MENU_KEYS);
            let mut p = pad::pad();
            let tab = WANT_TAB.take();
            let page = WANT_PAUSE.take().or(std::mem::take(&mut p.pause).then_some(Page::Main));
            let playing = p.playing();
            // (not over films and the like: page, state)
            let may = playing || page.is_some() || get::<u8>(0x539657) != 0 || get::<u8>(0x539656) == 0;
            if !(std::mem::take(&mut p.open) || keys.contains(&0x44) || tab.is_some() || page.is_some()) || !may {
                return;
            }
            p.set_menu(true);
            drop(p);
            (self.ask, self.playing, self.mouse) = (None, playing, None);
            if let Some(page) = page {
                let folder = saved_path("");
                let _ = std::fs::create_dir_all(&folder);
                self.pause = Some(Pause::new(page, folder.as_ref(), refused()));
            } else {
                self.settings(tab.unwrap_or(0));
            }
            self.word = None;
            MENU_OPEN = true;
            still::stop_sounds();
        }
        still::stop_clock();
        let mut act = None;
        let mut does = None;
        // (the mouse is the game's alone: Windows sends us nothing of it)
        let [mut buttons, _, _, _] = mouse();
        let mut point = self.mouse.unwrap_or((self.window.0 as i32 / 2, self.window.1 as i32 / 2));
        let mut quit = false;
        while (self.menu.open || self.pause.is_some()) && !quit {
            let mut m = MSG::default();
            while PeekMessageA(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                if m.message == WM_QUIT {
                    PostQuitMessage(m.wParam.0 as i32);
                    quit = true;
                    break;
                }
                let _ = DispatchMessageA(&m);
            }
            // (so that nothing pressed here is left for the game)
            still::call(0x46d358);
            let mut codes = std::mem::take(&mut MENU_KEYS);
            let [now, dx, dy, wheel] = std::mem::take(&mut TEST_MOUSE).unwrap_or_else(|| mouse());
            let new = now & !buttons;
            buttons = now;
            if dx != 0 || dy != 0 {
                point = ((point.0 + dx).clamp(0, self.window.0 as i32 - 1), (point.1 + dy).clamp(0, self.window.1 as i32 - 1));
                self.mouse = Some(point);
                match &mut self.pause {
                    Some(p) if !self.menu.open => p.point(self.window, point),
                    _ => self.menu.point(self.window, point),
                }
            }
            let small = !self.menu.open;
            if new & 3 != 0 {
                if self.ask.is_some() {
                    codes.push(1);
                } else {
                    self.mouse = Some(point);
                    if let Some(p) = self.pause.as_mut().filter(|_| small) {
                        does = if new & 1 != 0 { p.click(self.window, point) } else { p.key(1) };
                    } else {
                        self.menu.click(self.window, point, new & 1 == 0);
                    }
                }
            }
            if wheel != 0 && self.ask.is_none() {
                codes.push(if wheel > 0 { 0x148 } else { 0x150 });
            }
            if let Some(p) = self.pause.as_mut().filter(|_| small) {
                let b = pad::pad().for_menu();
                codes.extend(PAD_KEYS.iter().chain(&[(0x4000, 0x153)]).filter(|k| b & k.0 != 0).map(|k| k.1));
                for c in codes {
                    does = does.or_else(|| p.key(c));
                }
                match does.take() {
                    Some(Do::Settings) => self.settings(0),
                    Some(d) => {
                        self.pause = None;
                        does = Some(d);
                    }
                    None => {}
                }
            } else if let Some(ask) = self.ask {
                let cancel = codes.iter().any(|c| *c == 1 || *c == 0x44);
                let done = match ask {
                    menu::Ask::Button(scheme, i) => pad::pad().asked_button().filter(|_| !cancel).inspect(|b| {
                        if *b != 0 {
                            let mut l = self.set.layout();
                            pad::assign(&mut l.buttons[scheme], i, *b);
                            self.set.set_layout(l);
                            self.menu.status = if self.set.save() { "Saved".into() } else { "Could not be saved".into() };
                        }
                    }).is_some(),
                    menu::Ask::Key(i) => {
                        let key = codes.iter().find_map(|c| menu::key_code(*c)).filter(|_| !cancel);
                        if let Some(key) = key {
                            put(menu::KEYS[i].0, key);
                            put(CHANGED, 1u32);
                            self.menu.status = "Saved".into();
                        }
                        key.is_some() || pad::pad().asked_button() == Some(0)
                    }
                };
                if done || cancel {
                    self.ask = None;
                    self.use_settings();
                    self.rebuild();
                }
            } else {
                let b = pad::pad().for_menu();
                codes.extend(PAD_KEYS.iter().filter(|k| b & k.0 != 0).map(|k| k.1));
                for c in codes {
                    if c & 0x100 != 0 {
                        self.menu.key(0xe0);
                    }
                    self.menu.key(c as u8);
                }
                let (old, shown) = (self.set.clone(), self.shown);
                let sized = self.size();
                let chosen = menu::apply(&mut self.menu, &mut self.set, &mut self.crt, &mut self.shown);
                (act, self.ask) = (chosen.act, chosen.ask);
                if let Some(told) = self.crt.live.status.lock().unwrap().take() {
                    self.menu.status = told;
                }
                // (a filter with other lines: the game draws anew, the menu stays as it is)
                if self.size() != sized && self.use_settings() && self.menu.open {
                    still::start_clock();
                    return;
                }
                if act.is_some() {
                    self.pause = None;
                }
                if chosen.game {
                    put(CHANGED, 1u32);
                    self.gamma = get(0x492c10 + get::<usize>(menu::BRIGHTNESS).min(7) * 4);
                }
                if self.set != old || self.ask.is_some() || chosen.game || shown != self.shown {
                    let draw = self.use_settings();
                    if self.menu.open {
                        self.rebuild();
                        if draw {
                            still::start_clock();
                            return;
                        }
                    }
                }
            }
            self.frame += 1;
            let shot = self.test();
            let over = self.over();
            let look = Look { gamma: self.gamma, ..*look };
            if let Some(g) = &mut self.gpu {
                if let Err(e) = g.again(&look, &over, 1, shot.as_deref()) {
                    log(&format!("showing the menu: {e}"));
                    std::thread::sleep(Duration::from_millis(16));
                }
            }
        }
        self.menu.open = false;
        self.crt.closed();
        // (a click that closed the menu is not a shot)
        for _ in 0..100 {
            if mouse()[0] == 0 {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        MENU_OPEN = false;
        // no key is down for the game, and none was before
        still::call(0x46d358);
        std::ptr::write_bytes(get::<usize>(0x492b3c) as *mut u8, 0, 32);
        std::ptr::write_bytes(0x491898 as *mut u8, 0, 32);
        // (over a level: else its own pages do it when they are left)
        if self.playing && get::<u32>(CHANGED) != 0 {
            put(CHANGED, 0u32);
            still::call(0x425d1c);
        }
        {
            let mut p = pad::pad();
            p.set_menu(false);
            if self.playing {
                p.still_playing();
            }
        }
        if act == Some(menu::Act::Leave) {
            does = Some(Do::Leave);
        }
        still::start_clock();
        if matches!(does, Some(Do::Load(_) | Do::Leave)) { still::drop_sounds() } else { still::start_sounds() }
        TO_DO = does.filter(|d| *d != Do::Resume);
        (self.second, self.fps) = ((Instant::now(), 0), (Instant::now(), 0, self.fps.2));
        if act == Some(menu::Act::Quit) {
            log("quit from the menu");
            put(CLOSE, 1u32);
        }
    }
    fn settings(&mut self, tab: usize) {
        self.menu = menu::build(&self.set, &mut self.crt, (self.window.1, self.refresh), self.playing, self.shown, None);
        self.menu.show_tab(tab);
    }
    /// The menu's texts anew, at the same place.
    fn rebuild(&mut self) {
        let mut m = menu::build(&self.set, &mut self.crt, (self.window.1, self.refresh), self.playing, self.shown, self.ask);
        (m.tab, m.row, m.status) = (self.menu.tab, self.menu.row, std::mem::take(&mut self.menu.status));
        self.menu = m;
    }

    fn set_modern(&mut self, on: bool) {
        self.modern = on;
        unsafe { self.views() };
        for t in self.textures.values_mut() {
            t.from = std::ptr::null();
        }
        let (size, samples) = self.size();
        if let Some(g) = &mut self.gpu {
            g.resize(size, samples);
        }
    }

    unsafe fn test(&mut self) -> Option<String> {
        let mut shot = None;
        let now: Vec<Step> = self.steps.extract_if(.., |s| s.frame <= self.frame).collect();
        for s in now {
            let [a, b] = &s.arg;
            log(&format!("frame {}: {} {a} {b}", self.frame, s.what));
            match s.what.as_str() {
                "shot" => shot = Some(a.clone()),
                "dump" => self.dump = true,
                "crt" => {
                    self.crt.test(a);
                    self.use_settings();
                }
                "mid" => self.mid = Some(a.clone()),
                "tell" => self.tell = a.parse().unwrap_or(1),
                "hz" => self.refresh = a.parse().unwrap_or(60),
                "rate" => self.set.rate = a.parse().unwrap_or(60),
                "modern" => self.set_modern(a == "1"),
                "poke" => put(usize::from_str_radix(a, 16).unwrap_or(0), u32::from_str_radix(b, 16).unwrap_or(0)),
                "save" => {
                    // memory to a file: pointer address (hex), bytes (hex)
                    let (at, n) = (get::<usize>(usize::from_str_radix(a, 16).unwrap_or(0x401000)), usize::from_str_radix(b, 16).unwrap_or(0));
                    let _ = std::fs::write(format!("mem_{a}.bin"), std::slice::from_raw_parts(at as *const u8, n));
                }
                // pad:buttons (hex):lx/ly/rx/ry in tenths, or pad:off
                "pad" => {
                    let v: Vec<f32> = b.split('/').filter_map(|v| v.parse::<f32>().ok()).map(|v| v / 10.0).collect();
                    pad::pad().test = u16::from_str_radix(a, 16).ok().map(|held| (held, std::array::from_fn(|i| v.get(i).copied().unwrap_or(0.0))));
                }
                "layout" => {
                    self.set.scheme = a.parse().unwrap_or(0);
                    self.use_settings();
                }
                // the mouse in our menu: moved by x/y, buttons
                "mouse" => {
                    let v: Vec<i32> = a.split('/').filter_map(|v| v.parse().ok()).collect();
                    TEST_MOUSE = Some([b.parse().unwrap_or(0), v[0], v[1], 0]);
                }
                "peek" => log(&format!("{:x?}", get::<[u32; 8]>(usize::from_str_radix(a, 16).unwrap_or(0x401000)))),
                "key" | "up" => {
                    let scan = isize::from_str_radix(a, 16).unwrap_or(0);
                    let l = (scan & 0xff) << 16 | (scan >> 8 & 1) << 24;
                    let vk = MapVirtualKeyW(scan as u32 & 0xff, MAPVK_VSC_TO_VK) as usize;
                    let up = if s.what == "key" { 0 } else { 0xc000_0000u32 as i32 as isize };
                    let _ = PostMessageA(Some(self.hwnd), if s.what == "key" { WM_KEYDOWN } else { WM_KEYUP }, WPARAM(vk), LPARAM(l | 1 | up));
                    if s.what == "key" {
                        self.steps.push(Step { frame: self.frame + b.parse().unwrap_or(4), what: "up".into(), arg: [a.clone(), String::new()] });
                    }
                }
                "end" => {
                    log("test: end");
                    let _ = TerminateProcess(GetCurrentProcess(), 0);
                }
                _ => {}
            }
        }
        shot
    }
}

static mut WORLD: bool = false;
/// A call of the game's with `WORLD` set (or not) while it runs; all registers as they were.
macro_rules! within { ($name:ident, $to:literal, $on:literal) => {
    #[unsafe(naked)]
    unsafe extern "C" fn $name() {
        core::arch::naked_asm!(concat!("mov byte ptr [{w}], ", $on), concat!("push ", $to), "call [esp]", "lea esp, [esp + 4]", "mov byte ptr [{w}], 0", "ret", w = sym WORLD);
    }
} }
within!(stream_view, "0x42de88", "1");
within!(play_hud, "0x4387f0", "0");
within!(play_item, "0x46bcc4", "0");
/// 43861c: the world in normal play. Sniping has a smaller view of its own in the middle of a picture.
#[unsafe(naked)]
unsafe extern "C" fn play_world() {
    core::arch::naked_asm!("cmp dword ptr [0x539680], 0", "sete byte ptr [{w}]", "push 0x43861c", "call [esp]", "lea esp, [esp + 4]", "mov byte ptr [{w}], 0", "ret", w = sym WORLD);
}
/// 4319d0: the camera of normal play and of sniping.
#[unsafe(naked)]
unsafe extern "C" fn play_view() {
    core::arch::naked_asm!("pushad", "call {f}", "popad", "push 0x4319d0", "ret", f = sym play_views);
}
/// The world is drawn that much larger than the screen: a picture in between looks a little beside it.
static mut MARGIN: f32 = 1.0;
/// How much wider than the game knows the view is that is being drawn.
pub fn wider() -> [f32; 2] {
    unsafe { if WORLD { state().extra().map(|e| e * MARGIN) } else { [1.0; 2] } }
}
unsafe extern "C" fn play_views() {
    let s = state();
    MARGIN = if get::<u32>(SNIPING) == 0 && s.modern && s.rate() > 30 { 1.2 } else { 1.0 };
    let e = if get::<u32>(SNIPING) == 0 { s.extra().map(|e| e * MARGIN) } else { [1.0; 2] };
    for across in [0x48e180, 0x48e1b8] {
        put(across, 0.5f32 * e[0]);
    }
    for down in [0x48e184, 0x48e1bc] {
        put(down, 360.0f32 * e[1]);
    }
}
/// 41283c (eax: where the camera is) in the fall: its view, with the margin.
#[unsafe(naked)]
unsafe extern "C" fn fall_view() {
    core::arch::naked_asm!("pushad", "push 1", "call {f}", "add esp, 4", "popad", "push 0x41283c", "call [esp]", "lea esp, [esp + 4]", "pushad", "push 0", "call {f}", "add esp, 4", "popad", "ret", f = sym fall_views);
}
unsafe extern "C" fn fall_views(on: u32) {
    let s = state();
    if on != 0 {
        MARGIN = if s.modern && s.rate() > 30 { 1.2 } else { 1.0 };
    }
    let e = s.extra().map(|e| if on != 0 { e * MARGIN } else { e });
    put(0x48bf3c, 0.5f32 * e[0]);
    put(0x48bf40, 360.0f32 * e[1]);
}
/// 471e80 in normal play (eax: place or 0, edx: size): the sky, ours over the whole width where we can.
#[unsafe(naked)]
unsafe extern "C" fn play_sky() {
    core::arch::naked_asm!("pushad", "call {f}", "test al, al", "popad", "jnz 2f", "jmp {s}", "2:", "ret", f = sym own_sky, s = sym small_sky);
}
unsafe extern "C" fn own_sky() -> bool {
    state().sky()
}
/// The same just before the fall: over a picture of the box's size, so nothing beside it.
#[unsafe(naked)]
unsafe extern "C" fn space_things() {
    core::arch::naked_asm!("mov byte ptr [{f}], 1", "jmp {g}", f = sym FRAMED, g = sym fall_things);
}
/// 471e80 for the small view of sniping: far away.
#[unsafe(naked)]
unsafe extern "C" fn small_sky() {
    core::arch::naked_asm!("pushad", "push 1", "call {f}", "add esp, 4", "popad", "push 0x471e80", "call [esp]", "lea esp, [esp + 4]", "pushad", "push 0", "call {f}", "add esp, 4", "popad", "ret", f = sym far);
}
unsafe extern "C" fn far(on: u32) {
    let b = &mut state().between;
    if on != 0 {
        b.enter();
    }
    b.far = on != 0;
}
/// 40b9f8 (two more values on the stack, which it takes): a room and all in it.
static mut BACK: usize = 0;
#[unsafe(naked)]
unsafe extern "C" fn room() {
    core::arch::naked_asm!("pushad", "push 1", "call {f}", "add esp, 4", "popad", "pop dword ptr [{b}]", "call 2f", "pushad", "push 0", "call {f}", "add esp, 4", "popad", "push dword ptr [{b}]", "ret", "2:", "push 0x40b9f8", "ret", f = sym in_room, b = sym BACK);
}
unsafe extern "C" fn in_room(on: u32) {
    let b = &mut state().between;
    if on != 0 { b.enter() } else { b.leave() }
}
/// In 40ad70 (ecx, eax: its record): one of the room's things draws itself.
#[unsafe(naked)]
unsafe extern "C" fn each_thing() {
    core::arch::naked_asm!("pushad", "push ecx", "call {f}", "add esp, 4", "popad", "mov eax, ecx", "call [ecx + 4]", "pushad", "push 0", "call {f}", "add esp, 4", "popad", "ret", f = sym one_thing);
}
unsafe extern "C" fn one_thing(record: usize) {
    let b = &mut state().between;
    if record != 0 { b.thing(record) } else { b.listed() }
}
/// 401b14: the sorted list is drawn; and in it (esi: where the next entry's address is), before each.
#[unsafe(naked)]
unsafe extern "C" fn list() {
    core::arch::naked_asm!("push 0x401b14", "call [esp]", "lea esp, [esp + 4]", "pushad", "push 0", "call {f}", "add esp, 4", "popad", "ret", f = sym one_sorted);
}
#[unsafe(naked)]
unsafe extern "C" fn each_sorted() {
    core::arch::naked_asm!("pushad", "push dword ptr [esi]", "call {f}", "add esp, 4", "popad", "mov edx, [esi]", "mov eax, [edx + 4]", "ret", f = sym one_sorted);
}
unsafe extern "C" fn one_sorted(entry: usize) {
    let b = &mut state().between;
    if entry != 0 { b.sorted(entry) } else { b.no_thing() }
}
/// 46d1c8 in 410eb8 (ecx: a thing in the fall), before each is drawn.
#[unsafe(naked)]
unsafe extern "C" fn each_falling() {
    core::arch::naked_asm!("pushad", "push ecx", "call {f}", "add esp, 4", "popad", "push 0x46d1c8", "ret", f = sym one_falling);
}
unsafe extern "C" fn one_falling(what: usize) {
    let b = &mut state().between;
    b.enter();
    b.falling(what);
}
/// 470074 and its like (ebx, ecx, [esp + 4]: corners) begins here.
#[unsafe(naked)]
unsafe extern "C" fn triangle() {
    core::arch::naked_asm!("mov [{c}], ebx", "mov [{c} + 4], ecx", "mov eax, [esp + 4]", "mov [{c} + 8], eax", "push ebp", "mov ebp, esp", "push esi", "push edi", "push 0x470079", "ret", c = sym glide::CORNERS);
}
static mut FRAMED: bool = false;
static mut SHAKEN: bool = false;
/// 46e340 (eax, edx: where the box goes, ebx, ecx: where it was): with its last place already that, no black strips.
#[unsafe(naked)]
unsafe extern "C" fn move_box() {
    core::arch::naked_asm!(
        "mov byte ptr [{s}], 1", "push eax",
        "mov eax, [0x492be0]", "mov [0x492be8], eax", "mov eax, [0x492be4]", "mov [0x492bec], eax",
        "pop eax", "push 0x46e340", "ret", s = sym SHAKEN);
}
#[unsafe(naked)]
unsafe extern "C" fn fall_things() {
    core::arch::naked_asm!("mov byte ptr [{w}], 1", "push 0x410eb8", "call [esp]", "lea esp, [esp + 4]", "mov byte ptr [{w}], 0", "pushad", "push 0", "call {f}", "add esp, 4", "popad", "ret", w = sym WORLD, f = sym in_room);
}
/// 46f6a0 (eax: what to draw): the ground below a fall.
#[unsafe(naked)]
unsafe extern "C" fn fall_ground() {
    core::arch::naked_asm!("pushad", "push eax", "call {f}", "add esp, 4", "test al, al", "popad", "jnz 2f", "push 0x46f6a0", "ret", "2:", "ret", f = sym own_ground);
}
unsafe extern "C" fn own_ground(s: usize) -> bool {
    state().ground(s)
}
/// 4045f0 (eax: place, size...) for a flat picture somewhere in the world: the wide view squeezes only where it is.
#[unsafe(naked)]
unsafe extern "C" fn world_sprite() {
    core::arch::naked_asm!("pushad", "push eax", "call {f}", "add esp, 4", "popad", "push 0x4045f0", "ret", f = sym sprite_place);
}
unsafe extern "C" fn sprite_place(s: usize) {
    let e = state().extra().map(|e| e * MARGIN);
    put(s, 300 + ((get::<i32>(s) - 300) as f32 * e[0]).round() as i32);
    put(s + 4, 180 + ((get::<i32>(s + 4) - 180) as f32 * e[1]).round() as i32);
}
const SNIPING: usize = 0x539680;
static mut GAME_PROC: i32 = 0;
static mut KEYS: Vec<u16> = Vec::new();
static mut CTRL: bool = false;
/// The game: its options are to be written; its main loop is to end.
const CHANGED: usize = 0x53964a;
const CLOSE: usize = 0x539652;
static mut MENU_OPEN: bool = false;
/// Scancodes for our menu (100h: extended).
static mut MENU_KEYS: Vec<u16> = Vec::new();
static mut TEST_MOUSE: Option<[i32; 4]> = None;
/// One of the game's pages was to open: this tab of ours instead.
static mut WANT_TAB: Option<usize> = None;
const PAD_KEYS: [(u16, u16); 10] = [(1, 0x148), (2, 0x150), (4, 0x14b), (8, 0x14d), (0x1000, 0x1c), (0x2000, 1), (0x10, 1), (0x20, 1), (0x100, 0x149), (0x200, 0x151)];
macro_rules! instead { ($name:ident, $tab:ident) => {
    unsafe extern "C" fn $name() {
        WANT_TAB = Some(menu::$tab);
    }
} }
/// The pause menu is to open at this page; what was chosen in it.
static mut WANT_PAUSE: Option<Page> = None;
static mut TO_DO: Option<Do> = None;
/// The stage there is: 0 the main menu, 2 a fall, 3 a level, 5 a tunnel.
const STAGE: usize = 0x539656;
/// The game's own pages over a level: ours instead. Over its main menu: as they were (all registers kept).
macro_rules! page_instead { ($name:ident, $f:ident, $old:literal, $page:ident) => {
    #[unsafe(naked)]
    unsafe extern "C" fn $name() {
        core::arch::naked_asm!("pushad", "call {f}", "test al, al", "popad", "jnz 2f", concat!("push ", $old), "ret", "2:", "ret", f = sym $f);
    }
    unsafe extern "C" fn $f() -> bool {
        let ours = get::<u8>(STAGE) != 0;
        if ours {
            WANT_PAUSE = Some(Page::$page);
        }
        ours
    }
} }
page_instead!(esc_page, want_main, "0x403c58", Main);
page_instead!(save_page, want_save, "0x422940", Save);
page_instead!(load_page, want_load, "0x42056c", Load);
/// 408274, called once each time round the main loop before anything is made of the keys: what F2, F3 and the game's own
/// "really quit" do, they do from here on.
#[unsafe(naked)]
unsafe extern "C" fn safe_point() {
    core::arch::naked_asm!("pushad", "call {f}", "popad", "push 0x408274", "ret", f = sym do_chosen);
}
/// 41b9b0: where the game keeps this one.
unsafe fn saved_path(name: &str) -> String {
    let name = std::ffi::CString::new(name).unwrap_or_default();
    let mut path = [0u8; 512];
    still::game(0x41b9b0, name.as_ptr() as usize, path.as_mut_ptr() as usize, 0, 0);
    std::ffi::CStr::from_bytes_until_nul(&path).map_or(String::new(), |p| p.to_string_lossy().into_owned())
}
/// Why the game would not save now, as in 422940.
unsafe fn refused() -> Option<&'static str> {
    if get::<u8>(STAGE) != 3 {
        return Some("Only inside a level");
    }
    if get::<u8>(0x539657) != 0 || get::<u32>(0x539060) != 0 || get::<u32>(0x538f60) != 0 {
        return Some("Not at this moment");
    }
    // an air strike in the room, or in the one next to it
    let strike = still::game(0x456280, 0x48ce40, 0, 0, 0);
    let next = if get::<u32>(0x538f00) == 0 { get::<usize>(0x538e68) } else { 0 };
    for room in [get::<usize>(0x538e0c), next] {
        let mut one = if room != 0 { get::<usize>(room + 0x68) } else { 0 };
        while one != 0 {
            if get::<u16>(one + 4) as usize == strike {
                return Some("Not during an air strike");
            }
            one = get(one);
        }
    }
    None
}
/// The stage's own end (0: none has begun).
unsafe fn end_stage() {
    let end = match get::<u8>(STAGE) {
        1 => 0x419bf4,
        2 => 0x40ff50,
        3 => 0x438a80,
        5 => 0x42c57c,
        6 => 0x429280,
        8 => 0x472658,
        _ => return,
    };
    still::call(end);
}
unsafe extern "C" fn do_chosen() {
    /// A picture of the game goes here, which it saves with the rest.
    const PICTURE: usize = 0x4c2060;
    let Some(what) = TO_DO.take() else { return };
    log(&format!("{what:?} in stage {}", get::<u8>(STAGE)));
    let say = |text: String| state().word = Some((text, Instant::now()));
    match what {
        Do::Save(file) => {
            // (what is over and done with is taken out first)
            if get::<u8>(STAGE) == 3 {
                still::call(0x4345b8);
            }
            if let Some(why) = refused() {
                return say(why.into());
            }
            still::game(0x427b0c, PICTURE, 0x100, 0, 0);
            let path = std::ffi::CString::new(saved_path(&format!("{file}.SAV"))).unwrap_or_default();
            // (0: all of it as it is now, not only that this level was reached)
            let done = still::game(0x427c20, path.as_ptr() as usize, PICTURE, 0, 0) != 0;
            say(if done { format!("Saved: {}", pause::title(&file)) } else { "Could not be saved".into() });
        }
        Do::Load(file) => {
            end_stage();
            still::call(0x46e6e8);
            still::call(0x42080c);
            let path = std::ffi::CString::new(saved_path(&format!("{file}.SAV"))).unwrap_or_default();
            if still::game(0x427ce0, path.as_ptr() as usize, 0, 0, 0) == 0 {
                still::call(0x41d9fc);
                say("Could not be loaded".into());
            }
            still::call(0x4032a8);
            // (the volumes, had they been changed)
            still::call(0x403140);
        }
        Do::Leave => {
            still::call(0x403180);
            put(0x539657, 0u8);
            still::call(0x46e6e8);
            still::call(0x46e468);
            end_stage();
            still::call(0x41d9fc);
            still::call(0x46e6e8);
        }
        Do::Resume | Do::Settings => {}
    }
}
instead!(open_sound, AUDIO);
instead!(open_joystick, CONTROLLER);
instead!(open_mouse, MOUSE);
instead!(open_keys, KEYBOARD);
instead!(open_display, GRAPHICS);
/// 46d8e8 (eax, edx, ebx, ecx: where to): the mouse's buttons, and how far it and its wheel went since last asked.
unsafe fn mouse() -> [i32; 4] {
    let mut v = [0i32; 4];
    let p = v.as_mut_ptr();
    still::game(0x46d8e8, p as usize, p.add(1) as usize, p.add(2) as usize, p.add(3) as usize);
    v
}
/// The window's messages, before the game's own: takes our keys out.
unsafe extern "system" fn window_proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let key = VIRTUAL_KEY(w.0 as u16);
    let down = msg == WM_KEYDOWN || msg == WM_SYSKEYDOWN;
    if msg == WM_KILLFOCUS {
        CTRL = false;
    } else if down || msg == WM_KEYUP || msg == WM_SYSKEYUP {
        if key == VK_CONTROL {
            CTRL = down;
        }
        let first = l.0 & 1 << 30 == 0;
        if key == VK_F10 || MENU_OPEN && down && key != VK_F4 {
            let code = (l.0 >> 16 & 0xff) as u16 | (l.0 >> 24 & 1) as u16 * 0x100;
            // (held: only the arrows repeat)
            if down && (first || [0x148, 0x150, 0x14b, 0x14d].contains(&code)) {
                MENU_KEYS.push(code);
            }
            return LRESULT(0);
        }
        if CTRL && [VK_F6, VK_F7, VK_F8].contains(&key) {
            if down && l.0 & 1 << 30 == 0 {
                KEYS.push(key.0);
            }
            return LRESULT(0);
        }
    }
    CallWindowProcA(std::mem::transmute::<i32, WNDPROC>(GAME_PROC), hwnd, msg, w, l)
}

/// A crash leaves its place in the log.
unsafe extern "system" fn crashed(info: *const EXCEPTION_POINTERS) -> i32 {
    let (r, c) = (&*(*info).ExceptionRecord, &*(*info).ContextRecord);
    let mut calls = String::new();
    for i in 0..400usize {
        let v = get::<usize>(c.Esp as usize + i * 4);
        if (0x401000..0x48a000).contains(&v) && calls.len() < 200 {
            calls += &format!(" {v:x}");
        }
    }
    log(&format!("crash {:x} at {:x} (our DLL at {:x}), address {:x}; eax {:x} ebx {:x} ecx {:x} edx {:x} esi {:x} edi {:x}; stack{calls}", r.ExceptionCode.0, r.ExceptionAddress as usize, SELF, r.ExceptionInformation[1], c.Eax, c.Ebx, c.Ecx, c.Edx, c.Esi, c.Edi));
    0
}
static mut SELF: usize = 0;

unsafe fn start() {
    SetUnhandledExceptionFilter(Some(crashed));
    let _ = std::fs::remove_file("mdk.log");
    std::panic::set_hook(Box::new(|i| log(&format!("{i}"))));
    let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    let test = std::env::var("MDK_TEST").unwrap_or_default();
    let steps = test.split(',').filter_map(|s| {
        let p: Vec<&str> = s.split(':').collect();
        let arg = |i: usize| p.get(i).unwrap_or(&"").to_string();
        Some(Step { frame: p[0].parse().ok()?, what: arg(1), arg: [arg(2), arg(3)] })
    });
    STATE = Some(State {
        hwnd: HWND::default(),
        gpu: None,
        draw: Draw::default(),
        gamma: 1.0,
        modern: true,
        window: (640, 480),
        refresh: 60,
        hand: vec![UNTOUCHED; 640 * 480],
        clip: [0, 0, 640, 480],
        textures: HashMap::new(),
        colours: ([0; 256], 0),
        now: (0, std::ptr::null()),
        uv: [1.0 / 256.0; 2],
        sky: (-1, 0),
        ground: (-1, 0),
        haze: [(-1, 0); 16],
        frame: 0,
        count: [0; 4],
        second: (Instant::now(), 0),
        steps: steps.collect(),
        mid: None,
        tell: 0,
        dump: false,
        wide: false,
        saved: 0,
        smooth: 1,
        between: Default::default(),
        steady: false,
        due: Instant::now(),
        set: settings::Settings::load(),
        crt: crt_menu::Crt::load(),
        menu: overlay::Menu::default(),
        pause: None,
        word: None,
        shown: 0,
        ask: None,
        playing: false,
        mouse: None,
        fps: (Instant::now(), 0, 0),
        shows: (Instant::now(), 0, 0.0, 0),
    });
    let base = GetModuleHandleW(None).map_or(0, |m| m.0 as usize);
    if base != 0x400000 || VIEWS.iter().any(|(a, b)| get::<f32>(*a) != 0.5 || get::<f64>(*b) != 0.5) {
        log("not the MDK3DFX.EXE this is made for");
        std::process::abort();
    }
    let mut was = PAGE_PROTECTION_FLAGS(0);
    let _ = VirtualProtect(0x401000 as *const c_void, 0x95000, PAGE_EXECUTE_READWRITE, &mut was);
    let calls: [(usize, usize, usize); 39] = [
        (0x401ee6, 0x408274, safe_point as *const () as usize),
        (0x401ebb, 0x403c58, esc_page as *const () as usize),
        (0x401fb4, 0x422940, save_page as *const () as usize),
        (0x401fbe, 0x42056c, load_page as *const () as usize),
        (0x410aa4, 0x41283c, fall_view as *const () as usize),
        (0x40adb1, 0x401b14, list as *const () as usize),
        (0x42ccd9, 0x42de88, stream_view as *const () as usize),
        (0x437c7c, 0x4319d0, play_view as *const () as usize),
        (0x437d84, 0x43861c, play_world as *const () as usize),
        (0x437d92, 0x43861c, play_world as *const () as usize),
        (0x43870e, 0x4387f0, play_hud as *const () as usize),
        (0x43875c, 0x4387f0, play_hud as *const () as usize),
        (0x412d21, 0x46f6a0, fall_ground as *const () as usize),
        (0x4106b2, 0x410eb8, space_things as *const () as usize),
        (0x410e11, 0x410eb8, fall_things as *const () as usize),
        (0x411169, 0x4045f0, world_sprite as *const () as usize),
        (0x42e633, 0x4045f0, world_sprite as *const () as usize),
        (0x4385ad, 0x46e340, move_box as *const () as usize),
        (0x4385c9, 0x46e340, move_box as *const () as usize),
        (0x473f64, 0x46e340, move_box as *const () as usize),
        (0x473f80, 0x46e340, move_box as *const () as usize),
        (0x4386da, 0x46bcc4, play_item as *const () as usize),
        (0x438671, 0x471e80, play_sky as *const () as usize),
        (0x432e98, 0x40b9f8, room as *const () as usize),
        (0x474232, 0x40b9f8, room as *const () as usize),
        (0x4110bf, 0x46d1c8, each_falling as *const () as usize),
        (0x431442, 0x46e320, still::time as *const () as usize),
        (0x431479, 0x46e320, still::time as *const () as usize),
        (0x42127d, 0x422f8c, open_sound as *const () as usize),
        (0x42136e, 0x41d1c0, open_display as *const () as usize),
        (0x4212d3, 0x41fcc4, open_joystick as *const () as usize),
        (0x42138a, 0x41fcc4, open_joystick as *const () as usize),
        (0x421424, 0x41fcc4, open_joystick as *const () as usize),
        (0x4212eb, 0x421904, open_mouse as *const () as usize),
        (0x4213a6, 0x421904, open_mouse as *const () as usize),
        (0x421440, 0x421904, open_mouse as *const () as usize),
        (0x421307, 0x41f2d0, open_keys as *const () as usize),
        (0x4213c2, 0x41f2d0, open_keys as *const () as usize),
        (0x42145c, 0x41f2d0, open_keys as *const () as usize),
    ];
    for (at, old, new) in calls.into_iter().chain(pad::calls()) {
        if get::<u8>(at) == 0xe8 && get::<usize>(at + 1) == old.wrapping_sub(at + 5) {
            put(at + 1, new.wrapping_sub(at + 5));
        } else {
            log(&format!("{at:x}: other code there"));
        }
    }
    // (not calls, but five bytes of their own)
    for (at, old, op, new) in [
        (0x40adc2, [0x89u8, 0xc8, 0xff, 0x51, 0x04], 0xe8u8, each_thing as *const () as usize),
        (0x40adc9, [0x89, 0xc8, 0xff, 0x51, 0x04], 0xe8, each_thing as *const () as usize),
        (0x401b5a, [0x8b, 0x16, 0x8b, 0x42, 0x04], 0xe8, each_sorted as *const () as usize),
        (0x470074, [0x55, 0x89, 0xe5, 0x56, 0x57], 0xe9, triangle as *const () as usize),
    ] {
        if get::<[u8; 5]>(at) == old {
            put(at, op);
            put(at + 1, new.wrapping_sub(at + 5));
        } else {
            log(&format!("{at:x}: other code there"));
        }
    }
    still::install();
    state().use_settings();
}

#[unsafe(no_mangle)]
unsafe extern "system" fn DllMain(me: HINSTANCE, why: u32, _: *mut c_void) -> i32 {
    if why == 1 {
        SELF = me.0 as usize;
        start();
    }
    1
}
