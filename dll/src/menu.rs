//! What the menu holds, and what its options do.
use crate::crt_menu::Crt;
use crate::overlay::{Item, Menu, Row, Tab, Value};
use crate::pad;
use crate::settings::Settings;
use crate::{get, put};
use windows::Win32::UI::Input::KeyboardAndMouse::GetKeyNameTextA;

const LINES: &[i32] = &[0, 480, 720, 1080, 1440, 2160];
const RATES: &[i32] = &[30, 60, 120];
const SAMPLES: &[i32] = &[1, 2, 4, 8];

/// The tabs the game's own pages lead to.
pub const GRAPHICS: usize = 1;
pub const AUDIO: usize = 3;
pub const CONTROLLER: usize = 4;
pub const KEYBOARD: usize = 5;
pub const MOUSE: usize = 6;

/// The game's own options, kept in `MDK.CFG`: percent; 0 to 7; on or off.
const EFFECTS: usize = 0x5394cc;
const MUSIC: usize = 0x5394d0;
pub const BRIGHTNESS: usize = 0x539642;
const DETAIL: usize = 0x539646;
const MOUSE_ON: usize = 0x539636;
const MOUSE_TURNED: usize = 0x53963a;
/// What the four mouse buttons do on foot (and when falling, 10h further): bits as for a joypad's.
const MOUSE_BUTTONS: usize = 0x539582;
/// A letter for each way of the mouse: turns, walks, looks.
pub const MOUSE_WAYS: usize = 0x5395a2;
/// How many counts are a full push: across, down, wheel; the same for falling.
pub const MOUSE_COUNTS: usize = 0x5395aa;
const DOES: [(u32, &str); 9] = [(0, "Nothing"), (1, "Fire"), (4, "Jump"), (2, "Sniper view"), (0x20, "Use item"), (0x40, "Next item"), (0x80, "Previous item"), (0x8000, "Run"), (0x400, "Step aside")];
/// Its keys: place, name, the one it came with.
pub const KEYS: [(usize, &str, u32); 19] = [
    (0x5395ca, "Forward", 0x67), (0x5395ce, "Backward", 0x6c), (0x5395c2, "Turn left", 0x69), (0x5395c6, "Turn right", 0x6a),
    (0x53962e, "Step left", 0x33), (0x539632, "Step right", 0x34), (0x5395d6, "Step aside with the turn keys", 0x2d), (0x5395d2, "Jump, parachute", 0x38),
    (0x5395da, "Fire", 0x1d), (0x5395de, "Sniper view", 0x39), (0x5395e2, "Run", 0x2a), (0x5395e6, "Always run, on and off", 0x3a),
    (0x5395ea, "Look up", 0x1e), (0x5395ee, "Look down", 0x2c), (0x5395f2, "Zoom in", 0x1e), (0x5395f6, "Zoom out", 0x2c),
    (0x539622, "Next item", 0x1b), (0x539626, "Previous item", 0x1a), (0x53962a, "Use item", 0x1c),
];
/// The game's number for a key from its scancode (100h: extended). None: it knows no such key.
pub fn key_code(scan: u16) -> Option<u32> {
    let c = match scan {
        0x36 => 0x2a,
        0x11d => 0x1d,
        0x138 => 0x38,
        s if s & 0x100 != 0 => unsafe { get::<u8>(0x492b40 + (s & 0x7f) as usize) as u32 },
        s => s as u32,
    };
    (c != 0x7f && c > 1).then_some(c)
}
fn key_name(code: u32) -> String {
    let scan = if code < 0x60 { code } else { (0..0x80).find(|s| unsafe { get::<u8>(0x492b40 + *s as usize) as u32 == code }).map_or(0, |s| s | 0x100) };
    let mut t = [0u8; 32];
    // (left or right: the same to the game)
    let n = unsafe { GetKeyNameTextA((scan << 16 | 1 << 25) as i32, &mut t) }.max(0) as usize;
    if n == 0 { format!("Key {code}") } else { t[..n].iter().map(|c| *c as char).collect() }
}

/// Something to do once the menu is closed.
#[derive(Clone, Copy, PartialEq)]
pub enum Act {
    Resume,
    Leave,
    Quit,
}
/// What is waited for: a button for an action of a scheme, a key.
#[derive(Clone, Copy, PartialEq)]
pub enum Ask {
    Button(usize, usize),
    Key(usize),
}

fn item(id: &str, label: &str, value: Value, hint: &str) -> Row {
    Row::Item { item: Item { id: id.into(), label: label.into(), value, hint: hint.into(), inactive: false }, depth: 0 }
}
fn choice(id: &str, label: &str, options: &[&str], index: i32, hint: &str) -> Row {
    item(id, label, Value::Choice { options: options.iter().map(|s| s.to_string()).collect(), index: (index.max(0) as usize).min(options.len() - 1) }, hint)
}
fn action(id: &str, label: &str, text: &str, hint: &str) -> Row {
    item(id, label, Value::Action(text.into()), hint)
}
fn percent(id: &str, label: &str, value: i32, (min, max, step): (i32, i32, i32), hint: &str) -> Row {
    item(id, label, Value::Number { value, min, max, step, suffix: "%".into() }, hint)
}
fn section(t: &str) -> Row {
    Row::Section(t.into())
}
fn at(list: &[i32], v: i32) -> i32 {
    list.iter().position(|l| *l == v).unwrap_or(list.len() - 1) as i32
}

/// `playing`: a level is behind the menu. `scheme`: the one whose buttons are shown.
pub fn build(s: &Settings, crt: &mut Crt, (display, refresh): (u32, u32), playing: bool, scheme: usize, ask: Option<Ask>) -> Menu {
    let value = |at: usize| unsafe { get::<i32>(at) };
    let flag = |at: usize| (value(at) != 0) as i32;
    const ON_OFF: &[&str] = &["Off", "On"];
    const PRESS: (&str, &str) = ("Press a button...", "Select, Start or Esc: leave it as it was.");
    let lines: Vec<String> = LINES.iter().map(|l| if *l == 0 { format!("Display ({display} lines)") } else { format!("{l} lines") }).collect();
    let lines: Vec<&str> = lines.iter().enumerate().filter(|(i, _)| LINES[*i] < display as i32).map(|(_, l)| l.as_str()).collect();

    let rates: Vec<String> = RATES.iter().filter(|r| **r <= 60 || **r <= refresh as i32 + 1).map(|r| if *r == 30 { "30 (original)".into() } else { r.to_string() }).collect();
    let rates: Vec<&str> = rates.iter().map(|r| r.as_str()).collect();
    let mut game = vec![section("Game"), action("resume", "Back to the game", "Resume", "The game waits while this menu is open.")];
    game.push(section("Leave"));
    if playing {
        game.push(action("leave", "Leave this level", "Leave", "To the main menu. What happened since you last saved is lost."));
    }
    game.push(action("quit", "Quit MDK", "Quit", "What happened since you last saved is lost."));

    let layout = s.layout();
    let mut names: Vec<&str> = pad::LAYOUTS.iter().map(|p| p.0).collect();
    names.push("Your own");
    let about = pad::LAYOUTS.get(s.scheme.max(0) as usize).map_or("Your own sticks and buttons, as set below.", |p| p.2);
    let schemes: Vec<&str> = pad::SCHEMES.iter().map(|p| p.0).collect();
    let mut controller = vec![
        section("Layout"),
        choice("scheme", "Layout", &names, s.scheme, about),
        section("Sticks"),
        choice("foot", "On foot", &["Left walks, right looks", "Right walks, left looks", "Left walks and turns", "Right walks and turns"], layout.foot as i32, "The last two: the other stick steps aside and looks."),
        choice("steer", "Diving and vehicles", &["Left stick", "Right stick", "Either stick"], layout.steer, ""),
        choice("aim", "Sniping", &["Left stick aims", "Right stick aims"], layout.aim as i32, "The other stick steps aside and zooms."),
        section("Buttons"),
        choice("shown", "Buttons for", &schemes, scheme as i32, "Each layout has three sets; the game's state decides which one counts."),
    ];
    for (i, name) in pad::SCHEMES[scheme].1 {
        let asked = ask == Some(Ask::Button(scheme, *i));
        let text = if asked { PRESS.0.into() } else { pad::names(layout.buttons[scheme][*i]) };
        controller.push(action(&format!("button:{i}"), name, &text, if asked { PRESS.1 } else { "Enter / A, then press the new button. What it did before gets the old one." }));
    }
    controller.extend([
        section("On foot"),
        choice("always_run", "Always run", ON_OFF, s.always_run, "On: the stick runs, and the run button walks. Off: hold the run button, or click the walking stick once."),
        choice("free_look", "Free look", ON_OFF, s.free_look, "Off: the right stick only turns, as in the old days. Sniping always aims both ways."),
        section("Feel"),
        percent("turn_speed", "Turning speed", s.turn_speed, (30, 200, 10), "On foot."),
        percent("aim_speed", "Aiming speed", s.aim_speed, (30, 200, 10), "When sniping. Zoomed in it is finer by itself."),
        percent("rest_zone", "Dead zone", s.rest_zone, (0, 60, 2), "How far a stick has to move before anything happens."),
        choice("invert_look", "Look up and down", &["Normal", "Inverted"], s.invert_look, ""),
    ]);

    let mut keyboard = vec![section("Keys")];
    for (i, (at, name, _)) in KEYS.iter().enumerate() {
        let asked = ask == Some(Ask::Key(i));
        let text = if asked { "Press a key...".into() } else { key_name(value(*at) as u32) };
        keyboard.push(action(&format!("key:{i}"), name, &text, if asked { "Esc: leave it as it was." } else { "Enter, then press the new key." }));
    }
    keyboard.push(action("keys", "All keys", "Reset", "Back to the keys the game came with."));

    let does: Vec<&str> = DOES.iter().map(|d| d.1).collect();
    let mut mouse = vec![
        section("Mouse"),
        choice("mouse", "Mouse in play", ON_OFF, flag(MOUSE_ON), ""),
        choice("mouse_look", "Up and down, on foot", &["Walks (original)", "Looks"], s.mouse_look, "When sniping the mouse always aims."),
        choice("mouse_turned", "Look up and down", &["Normal", "Inverted"], flag(MOUSE_TURNED), ""),
        percent("mouse_speed", "Speed", s.mouse_speed, (30, 300, 10), "On foot and diving."),
        section("Buttons"),
    ];
    for (i, name) in ["Left button", "Right button", "Middle button", "Fourth button"].iter().enumerate() {
        let bits = value(MOUSE_BUTTONS + i * 4) as u32;
        mouse.push(choice(&format!("mouse:{i}"), name, &does, DOES.iter().position(|d| d.0 == bits).unwrap_or(0) as i32, ""));
    }

    let mut m = Menu::new(vec![
        Tab { title: "Game".into(), page: 0, rows: game },
        Tab {
            title: "Graphics".into(),
            page: 0,
            rows: vec![
                section("Picture"),
                choice("modern", "Renderer", &["Original (3dfx)", "Modern Renderer"], s.modern, "Original: 640 x 480, 4:3, with the card's small textures."),
                choice("lines", "Resolution", &lines, at(LINES, s.lines), "Modern Renderer: how finely it is drawn; then scaled to the display."),
                choice("samples", "Anti-aliasing", &["Off", "2x", "4x", "8x"], at(SAMPLES, s.samples), "Modern Renderer: smooth edges."),
                choice("smooth", "Textures", &["Sharp", "Smooth"], s.smooth, "Modern Renderer."),
                section("The game's own"),
                item("brightness", "Brightness", Value::Number { value: value(BRIGHTNESS), min: 0, max: 7, step: 1, suffix: String::new() }, ""),
                choice("detail", "Detail", &["Low", "High"], flag(DETAIL), ""),
                section("Frame rate"),
                choice("rate", "Pictures a second", &rates, at(RATES, s.rate), "The game itself makes 30. Above that we draw the movement in between."),
                choice("show_fps", "Show frame rate", ON_OFF, s.show_fps, "Pictures a second, in the bottom-left corner."),
            ],
        },
        crt.tab(),
        Tab {
            title: "Audio".into(),
            page: 0,
            rows: vec![
                section("Volume"),
                percent("music", "Music", value(MUSIC), (0, 100, 5), "Heard once the game goes on."),
                percent("effects", "Sound effects", value(EFFECTS), (0, 100, 5), "Heard once the game goes on."),
            ],
        },
        Tab { title: "Controller".into(), page: 0, rows: controller },
        Tab { title: "Keyboard".into(), page: 0, rows: keyboard },
        Tab { title: "Mouse".into(), page: 0, rows: mouse },
    ]);
    m.heading = "MDK ENHANCED".into();
    m.open = true;
    m
}

/// What was chosen besides the settings.
#[derive(Default)]
pub struct Chosen {
    pub act: Option<Act>,
    pub ask: Option<Ask>,
    /// One of the game's own options.
    pub game: bool,
}

/// Do what was changed.
pub fn apply(m: &mut Menu, s: &mut Settings, crt: &mut Crt, scheme: &mut usize) -> Chosen {
    const SURE: &str = "Sure? Again";
    let mut out = Chosen::default();
    let old = s.clone();
    let mut set = |at: usize, v: u32| {
        unsafe { put(at, v) };
        out.game = true;
    };
    for id in std::mem::take(&mut m.changed) {
        if id.starts_with("crt_") {
            if let Some(told) = crt.apply(m, &id) {
                m.status = told;
            }
            continue;
        }
        let Some(item) = m.item_mut(&id) else { continue };
        let mut layout = s.layout();
        let after = |head: &str| id.strip_prefix(head).and_then(|n| n.parse::<usize>().ok());
        match (&mut item.value, id.as_str()) {
            (Value::Action(_), "resume") => out.act = Some(Act::Resume),
            // (asked once more)
            (Value::Action(t), "leave" | "quit") if t != SURE => *t = SURE.into(),
            (Value::Action(_), "leave") => out.act = Some(Act::Leave),
            (Value::Action(_), "quit") => out.act = Some(Act::Quit),
            (Value::Action(_), "keys") => KEYS.iter().for_each(|k| set(k.0, k.2)),
            (Value::Action(_), _) => out.ask = after("button:").map(|i| Ask::Button(*scheme, i)).or(after("key:").map(Ask::Key)),
            (Value::Choice { index, .. }, "shown") => *scheme = *index,
            (Value::Choice { index, .. }, "lines") => s.lines = LINES[*index],
            (Value::Choice { index, .. }, "rate") => s.rate = RATES[*index],
            (Value::Choice { index, .. }, "samples") => s.samples = SAMPLES[*index],
            (Value::Choice { index, .. }, "scheme") => {
                // (the first time, one's own are the ones shown until now)
                if *index == pad::LAYOUTS.len() && s.own == [[0; 9]; 3] {
                    s.set_layout(layout);
                }
                s.scheme = *index as i32;
            }
            (Value::Choice { index, .. }, name @ ("foot" | "steer" | "aim")) => {
                match name {
                    "foot" => layout.foot = *index,
                    "steer" => layout.steer = *index as i32,
                    _ => layout.aim = *index,
                }
                s.set_layout(layout);
            }
            (Value::Choice { index, .. }, "mouse") => set(MOUSE_ON, *index as u32),
            (Value::Choice { index, .. }, "mouse_turned") => set(MOUSE_TURNED, *index as u32),
            (Value::Choice { index, .. }, "detail") => set(DETAIL, *index as u32),
            (Value::Choice { index, .. }, name) => match after("mouse:") {
                Some(i) => set(MOUSE_BUTTONS + i * 4, DOES[*index].0),
                None => drop(s.set(name, *index as i32)),
            },
            (Value::Number { value, .. }, "music") => set(MUSIC, *value as u32),
            (Value::Number { value, .. }, "effects") => set(EFFECTS, *value as u32),
            (Value::Number { value, .. }, "brightness") => set(BRIGHTNESS, *value as u32),
            (Value::Number { value, .. }, name) => drop(s.set(name, *value)),
            _ => {}
        }
    }
    if *s != old || out.game {
        m.status = if *s == old || s.save() { "Saved".into() } else { "Could not be saved".into() };
    }
    if out.act.is_some() {
        m.open = false;
    }
    out
}
