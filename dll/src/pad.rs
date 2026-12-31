//! The controller (XInput), read by a thread of its own. The game says which of three kinds of play it is in, and each
//! layout has a scheme for each: on foot, steering (the falls and everything ridden) and sniping.
//! 408294 (called at 46552c) makes 4c68a4-4c6970 out of keys, mouse and joypad: we answer as its joypad.
use crate::{get, log, put};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::*;
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow;
use windows::core::{s, w};

const UP: u16 = 1;
const DOWN: u16 = 2;
const LEFT: u16 = 4;
const RIGHT: u16 = 8;
const START: u16 = 0x10;
const BACK: u16 = 0x20;
const L3: u16 = 0x40;
const R3: u16 = 0x80;
const LB: u16 = 0x100;
const RB: u16 = 0x200;
// Not buttons of XInput's: the triggers.
const LT: u16 = 0x400;
const RT: u16 = 0x800;
const A: u16 = 0x1000;
const B: u16 = 0x2000;
const X: u16 = 0x4000;
const Y: u16 = 0x8000;

type Buttons = [u16; 9];
const FIRE: usize = 0;
const JUMP: usize = 1;
/// The sniper view on and off.
const SNIPE: usize = 2;
const USE: usize = 3;
const NEXT: usize = 4;
const LAST: usize = 5;
const IN: usize = 6;
const OUT: usize = 7;
const RUN: usize = 8;

/// The three schemes of every layout, and the actions each has.
pub const SCHEMES: [(&str, &[(usize, &str)]); 3] = [
    ("On foot", &[(FIRE, "Fire"), (JUMP, "Jump, parachute"), (SNIPE, "Sniper view"), (USE, "Use item"), (NEXT, "Next item"), (LAST, "Previous item"), (RUN, "Run")]),
    ("Diving and vehicles", &[(FIRE, "Fire"), (JUMP, "Jump"), (USE, "Use item"), (NEXT, "Next item"), (LAST, "Previous item"), (RUN, "Run")]),
    ("Sniping", &[(FIRE, "Fire"), (SNIPE, "Leave the sniper view"), (NEXT, "Next bullet"), (LAST, "Previous bullet"), (IN, "Zoom in"), (OUT, "Zoom out")]),
];
/// On foot: which of left x, left y, right x, right y does turning, walking, stepping aside, looking.
const FOOT_STICKS: [[usize; 4]; 4] = [[2, 1, 0, 3], [0, 3, 2, 1], [0, 1, 2, 3], [2, 3, 0, 1]];
#[derive(Clone, Copy, PartialEq)]
pub struct Layout {
    /// One of `FOOT_STICKS`.
    pub foot: usize,
    /// 0 left, 1 right, 2 either.
    pub steer: i32,
    /// Stick that aims when sniping (0 left, 1 right); the other one steps aside and zooms.
    pub aim: usize,
    /// For each of `SCHEMES`.
    pub buttons: [Buttons; 3],
}
const FOOT: Buttons = [RT, A, LT, X, Y | RIGHT, B | LEFT, 0, 0, LB];
const STEER: Buttons = [RT, A, 0, X, Y | RIGHT, B | LEFT, 0, 0, LB];
const SNIPER: Buttons = [RT, 0, LT | B, 0, RB | Y | RIGHT, LB | LEFT, UP, DOWN, 0];
const fn left(mut b: Buttons, view: u16) -> Buttons {
    b[FIRE] = LT;
    b[SNIPE] = view;
    b
}
pub const LAYOUTS: [(&str, Layout, &str); 3] = [
    ("Twin stick", Layout { foot: 0, steer: 2, aim: 1, buttons: [FOOT, STEER, SNIPER] }, "Left stick walks, right stick turns, looks and aims, RT fires, LT is the sniper view."),
    ("Twin stick, left-handed", Layout { foot: 1, steer: 2, aim: 0, buttons: [left(FOOT, RT), left(STEER, 0), left(SNIPER, RT | B)] }, "Right stick walks, left stick turns, looks and aims, LT fires, RT is the sniper view."),
    ("Classic", Layout { foot: 2, steer: 0, aim: 0, buttons: [FOOT, STEER, SNIPER] }, "Left stick walks, turns, steers and aims; right stick steps aside and looks."),
];

const NAMES: [(u16, &str); 14] =
    [(A, "A"), (B, "B"), (X, "X"), (Y, "Y"), (LB, "LB"), (RB, "RB"), (LT, "LT"), (RT, "RT"), (UP, "D-pad up"), (DOWN, "D-pad down"), (LEFT, "D-pad left"), (RIGHT, "D-pad right"), (L3, "Left stick press"), (R3, "Right stick press")];
pub fn names(buttons: u16) -> String {
    let all: Vec<&str> = NAMES.iter().filter(|n| buttons & n.0 != 0).map(|n| n.1).collect();
    if all.is_empty() { "None".into() } else { all.join(", ") }
}
/// `button` now does `action`; what it did before gets the old buttons, if it has no other.
pub fn assign(l: &mut Buttons, action: usize, button: u16) {
    let old = l[action] & !button;
    l[action] = button;
    for (i, b) in l.iter_mut().enumerate() {
        if i != action && *b & button != 0 {
            *b &= !button;
            if *b == 0 {
                *b = old;
            }
        }
    }
}

/// What the player chose.
#[derive(Clone, Copy)]
pub struct Setup {
    pub layout: Layout,
    pub dead: f32,
    pub speed: f32,
    pub aim_speed: f32,
    pub invert: bool,
    /// Running whenever the stick is pushed; the button then walks.
    pub always_run: bool,
    /// On foot the look stick also looks up and down; else it only turns and the view stays level.
    pub free_look: bool,
    pub mouse_look: bool,
    pub mouse_speed: f32,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Mode {
    Menu,
    Foot,
    Steer,
    Snipe,
}
pub struct Pad {
    hwnd: isize,
    held: u16,
    pressed: u16,
    stick: [f32; 4],
    mode: Mode,
    /// Held since before the mode changed: not seen until let go.
    block: u16,
    /// When the game last asked for play controls.
    asked: Option<Instant>,
    /// The view was last tilted with the stick: it stays where it is.
    tilt: bool,
    /// The moving stick was clicked: running until it is let go.
    run: bool,
    pub setup: Setup,
    /// Our menu is open: nothing is for the game. It takes the buttons with `for_menu`.
    menu: bool,
    /// Our menu is wanted (Select); the pause menu (Start in play).
    pub open: bool,
    pub pause: bool,
    repeat: Option<Instant>,
    jump: u16,
    pub test: Option<(u16, [f32; 4])>,
}
pub static PAD: Mutex<Pad> = Mutex::new(Pad {
    hwnd: 0, held: 0, pressed: 0, stick: [0.0; 4], mode: Mode::Menu, block: 0, asked: None, tilt: false, run: false,
    setup: Setup { layout: LAYOUTS[0].1, dead: 0.18, speed: 1.0, aim_speed: 1.0, invert: false, always_run: false, free_look: true, mouse_look: false, mouse_speed: 1.0 },
    menu: false, open: false, pause: false, repeat: None, jump: 0, test: None,
});
pub fn pad() -> std::sync::MutexGuard<'static, Pad> {
    PAD.lock().unwrap_or_else(|e| e.into_inner())
}

impl Pad {
    /// The game asked for play controls a moment ago.
    pub fn playing(&self) -> bool {
        self.asked.is_some_and(|t| t.elapsed() < Duration::from_millis(250))
    }
    pub fn set_menu(&mut self, open: bool) {
        (self.menu, self.open, self.pause) = (open, false, false);
        (self.block, self.pressed, self.jump) = (self.held, 0, 0);
    }
    /// The menu was open: play goes on as if it had not been.
    pub fn still_playing(&mut self) {
        self.asked = Some(Instant::now());
    }
    /// Buttons for our menu: pressed, or a direction (the sticks too) held for a while.
    pub fn for_menu(&mut self) -> u16 {
        let pressed = std::mem::take(&mut self.pressed) & !self.block;
        let far = |v: f32| v.abs() > 0.5;
        let s = self.stick;
        let (x, y) = (if far(s[0]) { s[0] } else { s[2] }, if far(s[1]) { s[1] } else { s[3] });
        let mut way = self.held & !self.block & (UP | DOWN | LEFT | RIGHT);
        if way == 0 {
            way = if far(y) { if y > 0.0 { UP } else { DOWN } } else if far(x) { if x > 0.0 { RIGHT } else { LEFT } } else { 0 };
        }
        let now = Instant::now();
        if way != self.jump {
            self.jump = way;
            self.repeat = Some(now + Duration::from_millis(400));
            return pressed | way;
        }
        if way != 0 && self.repeat.is_some_and(|t| now > t) {
            self.repeat = Some(now + Duration::from_millis(90));
            return pressed | way;
        }
        pressed & !(UP | DOWN | LEFT | RIGHT)
    }
    /// For assigning: the button just pressed. Some(0): never mind.
    pub fn asked_button(&mut self) -> Option<u16> {
        let pressed = std::mem::take(&mut self.pressed) & !self.block;
        if pressed & (START | BACK) != 0 { Some(0) } else { NAMES.iter().map(|n| n.0).find(|b| pressed & b != 0) }
    }
    fn enter(&mut self, mode: Mode) {
        if self.mode != mode {
            log(&format!("controls: {mode:?}"));
            (self.mode, self.block, self.pressed) = (mode, self.held, 0);
        }
    }
    fn held(&self, b: u16) -> bool {
        self.held & !self.block & b != 0
    }
    /// Both sticks, rest taken out, finer near the middle; up is less than 0 as in the game.
    fn sticks(&self) -> [f32; 4] {
        let one = |x: f32, y: f32| {
            let far = x.hypot(y);
            let k = if far > self.setup.dead.max(0.01) { ((far.min(1.0) - self.setup.dead) / (1.0 - self.setup.dead)).powf(1.4) / far } else { 0.0 };
            [x * k, -y * k]
        };
        let (l, r) = (one(self.stick[0], self.stick[1]), one(self.stick[2], self.stick[3]));
        [l[0], l[1], r[0], r[1]]
    }
}

type GetState = unsafe extern "system" fn(u32, *mut [u8; 16]) -> u32;
pub fn start(hwnd: HWND) {
    let first = {
        let mut p = pad();
        std::mem::replace(&mut p.hwnd, hwnd.0 as isize) == 0
    };
    if first {
        std::thread::spawn(|| unsafe { run() });
    }
}
unsafe fn run() {
    let module = LoadLibraryW(w!("xinput1_4.dll")).or_else(|_| LoadLibraryW(w!("xinput9_1_0.dll")));
    let state: Option<GetState> = module.ok().and_then(|m| GetProcAddress(m, s!("XInputGetState"))).map(|f| std::mem::transmute(f));
    let mut slot = None;
    let mut look = Instant::now();
    loop {
        std::thread::sleep(Duration::from_millis(4));
        let mut b = [0u8; 16];
        if let Some(f) = state {
            if slot.is_some_and(|i| f(i, &mut b) != 0) {
                slot = None;
                b = [0; 16];
            }
            // Empty places are slow to ask.
            if slot.is_none() && Instant::now() >= look {
                look = Instant::now() + Duration::from_secs(1);
                slot = (0..4).find(|i| f(*i, &mut b) == 0);
                if let Some(i) = slot {
                    log(&format!("pad {i}"));
                }
            }
        }
        let axis = |i: usize| i16::from_le_bytes([b[i], b[i + 1]]) as f32 / 32767.0;
        let mut held = u16::from_le_bytes([b[4], b[5]]) & !(LT | RT);
        held |= if b[6] > 60 { LT } else { 0 } | if b[7] > 60 { RT } else { 0 };
        let mut stick = [axis(8), axis(10), axis(12), axis(14)];
        let mut p = pad();
        if GetForegroundWindow().0 as isize != p.hwnd {
            (held, stick) = (0, [0.0; 4]);
        }
        if let Some(t) = p.test {
            (held, stick) = t;
        }
        let new = held & !p.held & !p.block;
        if !p.menu {
            p.open |= new & BACK != 0;
            p.pause |= new & START != 0 && p.playing();
        }
        p.pressed |= held & !p.held;
        p.held = held;
        p.block &= held;
        p.stick = stick;
    }
}

const AXES: usize = 0x543768;
/// 46d358: the keyboard, a bit for each key at [492b3c]. Outside play the pad presses keys.
unsafe extern "C" fn menu_keys() {
    // (the old joystick reading: never, it would steer as well)
    put(0x5394d4, 0u32);
    crate::state().use_mouse();
    let mut p = pad();
    let playing = p.playing();
    if !playing {
        p.enter(Mode::Menu);
    }
    let keys = get::<usize>(0x492b3c);
    let press = |scan: usize, extended: bool| {
        let code = if extended { get::<u8>(0x492b40 + scan) as usize } else { scan };
        put(keys + code / 8, get::<u8>(keys + code / 8) | 1 << (code & 7));
    };
    if keys == 0 {
        return;
    }
    // (in play Start opens our pause menu)
    if p.menu || playing {
        return;
    }
    let held = (p.held | std::mem::take(&mut p.pressed)) & !p.block;
    let s = p.sticks();
    let far = |way: u16, v: f32| held & way != 0 || v > 0.5;
    for (on, scan, extended) in [
        (far(UP, -s[1]), 0x48, true),
        (far(DOWN, s[1]), 0x50, true),
        (far(LEFT, -s[0]), 0x4b, true),
        (far(RIGHT, s[0]), 0x4d, true),
        (held & A != 0, 0x1c, false),
        (held & (B | START) != 0, 1, false),
        (held & X != 0, 0x39, false),
    ] {
        if on {
            press(scan, extended);
        }
    }
}

/// What 408294 reads that is ours for a moment: joypad there, its axes' meaning, running, the axes, keys as they were.
static mut SAVED: (u32, u32, u32, [f32; 6], [u32; 32]) = (0, 0, 0, [0.0; 6], [0; 32]);
const KEYS: usize = 0x543880;
unsafe extern "C" fn before() {
    let mut p = pad();
    let ridden = get::<u32>(0x539030) != 0;
    let mode = if ridden || get::<u32>(0x538f64) != 0 {
        Mode::Steer
    } else if get::<u32>(0x538e60) != 0 {
        Mode::Snipe
    } else {
        Mode::Foot
    };
    p.enter(mode);
    p.asked = Some(Instant::now());
    let l = p.setup.layout;
    let [turn, forward, aside, _] = FOOT_STICKS[l.foot];
    let s = if p.menu { [0.0; 4] } else { p.sticks() };
    let up = if p.setup.invert { -1.0 } else { 1.0 };
    // turn, forward (up: less than 0), aside
    let (axes, b) = match mode {
        Mode::Foot => ([s[turn], s[forward], s[aside]], l.buttons[0]),
        Mode::Snipe => {
            let (a, o) = (l.aim * 2, 2 - l.aim * 2);
            ([s[a], s[a + 1] * up, s[o]], l.buttons[2])
        }
        _ => {
            let [x, y] = if p.menu { [0.0; 2] } else { steering(&p) };
            ([x, y, 0.0], l.buttons[1])
        }
    };
    // running (the game's turbo) only by button: B held, or a click of the moving stick until it is let go
    let click = match mode {
        Mode::Foot => (forward / 2, [axes[1], axes[2]]),
        _ => ((l.steer == 1) as usize, [axes[0], axes[1]]),
    };
    p.run = mode != Mode::Snipe && click.1 != [0.0; 2] && (p.run || p.held([L3, R3][click.0] & !b.iter().fold(0, |all, b| all | b)));
    let run = mode != Mode::Snipe && p.setup.always_run != (p.run || p.held(b[RUN]));
    SAVED = (get(0x5394d4), get(0x539500), get(0x5394fc), get(AXES), get(KEYS));
    if axes != [0.0; 3] {
        put(0x5394d4, 1u32);
        put(0x5394fc, run as u32);
        put(0x539500, *b"ABC\0");
        put(AXES, [axes[0], axes[1], axes[2], 0.0, 0.0, 0.0]);
    }
    let pressed = if p.menu { 0 } else { std::mem::take(&mut p.pressed) & !p.block };
    if p.menu {
        return;
    }
    let on = |at: usize, yes: bool| {
        if yes {
            put(at, 1u32);
        }
    };
    let hit = |i: usize| pressed & b[i] != 0;
    on(0x543890, p.held(b[JUMP]) || hit(JUMP));
    on(0x543898, p.held(b[FIRE]) || hit(FIRE));
    on(0x54389c, hit(SNIPE));
    on(0x5438f0, hit(USE));
    on(0x5438e8, hit(NEXT));
    on(0x5438ec, hit(LAST));
    on(0x5438b0, p.held(b[IN]));
    on(0x5438b4, p.held(b[OUT]));
}
unsafe extern "C" fn after() {
    let (there, map, run, axes, keys) = SAVED;
    let way = get::<[f32; 2]>(AXES);
    let used = get::<u32>(0x5394d4) != there || get::<u32>(0x539500) != map;
    put(0x5394d4, there);
    put(0x539500, map);
    put(0x5394fc, run);
    put(AXES, axes);
    put(KEYS, keys);
    let p = pad();
    if p.mode == Mode::Snipe && !p.menu {
        // the other stick zooms, by how far it is pushed
        let zoom = p.sticks()[3 - p.setup.layout.aim * 2];
        if zoom.abs() > 0.25 {
            put(0x4c68b4, 0.04 * zoom);
            put(0x4c68b8, 0.15 * zoom);
        }
    }
    if used {
        // a stick is where it is: at its speed at once, where a key builds up to the limit; the same running or not
        let speed = if p.mode == Mode::Snipe { p.setup.aim_speed } else { p.setup.speed };
        let fast = |step: usize, axis: f32| {
            if axis != 0.0 {
                put(step, [6.0 * axis * speed; 2]);
            }
        };
        match p.mode {
            Mode::Foot => fast(0x4c68c4, way[0]),
            Mode::Snipe => {
                fast(0x4c68a4, way[0]);
                fast(0x4c68ac, way[1]);
            }
            _ => (),
        }
    }
}
fn steering(p: &Pad) -> [f32; 2] {
    let s = p.sticks();
    let (stick, both) = ((p.setup.layout.steer == 1) as usize * 2, p.setup.layout.steer == 2);
    let (a, o) = (stick, 2 - stick);
    let more = |i: usize| if both && s[o + i].abs() > s[a + i].abs() { s[o + i] } else { s[a + i] };
    [more(0), more(1)]
}
/// The three stages that read two axes themselves (4091d0 falling, 40915c, 4092ac).
unsafe extern "C" fn steer() {
    let mut p = pad();
    p.enter(Mode::Steer);
    p.asked = Some(Instant::now());
    let way = if p.menu { [0.0; 2] } else { steering(&p) };
    if way != [0.0; 2] || get::<u32>(0x5394d4) == 0 {
        put(AXES, way);
    }
}
/// 4679a8: looking up and down on foot, by keys only while standing, and back to level by itself. With the stick at any time.
unsafe extern "C" fn look() -> bool {
    let mut p = pad();
    if get::<u32>(0x4c6944) | get::<u32>(0x4c6948) != 0 {
        p.tilt = false;
        return false;
    }
    let way = match p.mode {
        Mode::Foot if p.setup.free_look && !p.menu => p.sticks()[FOOT_STICKS[p.setup.layout.foot][3]],
        _ => 0.0,
    };
    // the mouse: degrees at once
    let mouse = if p.mode == Mode::Foot && p.setup.mouse_look && get::<u32>(0x539636) != 0 && !p.menu {
        get::<i32>(0x543878) as f32 * 0.2 * p.setup.mouse_speed * if get::<u32>(0x53963a) != 0 { -1.0 } else { 1.0 }
    } else {
        0.0
    };
    if !p.setup.free_look && !p.setup.mouse_look {
        p.tilt = false;
    }
    p.tilt |= way != 0.0 || mouse != 0.0;
    if !p.tilt {
        return false;
    }
    let level = get::<f32>(get::<usize>(0x538e0c) + 0x462);
    let tilt = get::<f32>(0x538f1c) + way * p.setup.speed * if p.setup.invert { -90.0 } else { 90.0 } * get::<f32>(0x492668) + mouse;
    put(0x538f1c, tilt.clamp(-60.0 - level, 90.0 - level));
    true
}

macro_rules! first { ($name:ident, $f:ident, $to:literal) => {
    #[unsafe(naked)]
    unsafe extern "C" fn $name() {
        core::arch::naked_asm!("pushad", "call {f}", "popad", concat!("push ", $to), "ret", f = sym $f);
    }
} }
first!(steer_fall, steer, "0x4091d0");
first!(steer_one, steer, "0x40915c");
first!(steer_two, steer, "0x4092ac");
#[unsafe(naked)]
unsafe extern "C" fn keyboard() {
    core::arch::naked_asm!("push 0x46d358", "call [esp]", "lea esp, [esp + 4]", "pushad", "call {f}", "popad", "ret", f = sym menu_keys);
}
#[unsafe(naked)]
unsafe extern "C" fn play() {
    core::arch::naked_asm!("pushad", "call {a}", "popad", "push 0x408294", "call [esp]", "lea esp, [esp + 4]", "pushad", "call {b}", "popad", "ret", a = sym before, b = sym after);
}
#[unsafe(naked)]
unsafe extern "C" fn tilt() {
    core::arch::naked_asm!("pushad", "call {f}", "test al, al", "popad", "jnz 2f", "push 0x4679a8", "ret", "2:", "ret", f = sym look);
}
/// Where in the game, what was called there, what is now.
pub fn calls() -> Vec<(usize, usize, usize)> {
    let t = tilt as *const () as usize;
    vec![
        (0x41a18e, 0x46d358, keyboard as *const () as usize),
        (0x46552c, 0x408294, play as *const () as usize),
        (0x412560, 0x4091d0, steer_fall as *const () as usize),
        (0x40da53, 0x40915c, steer_one as *const () as usize),
        (0x42cfe2, 0x4092ac, steer_two as *const () as usize),
        (0x465915, 0x4679a8, t),
        (0x46737a, 0x4679a8, t),
        (0x469a86, 0x4679a8, t),
    ]
}
