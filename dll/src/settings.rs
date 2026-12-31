//! `MDKEnhanced.ini` beside the game: `name = number` lines. (Keys, mouse, volumes and brightness are the game's own, in `MDK.CFG`.)

const FILE: &str = "MDKEnhanced.ini";

macro_rules! settings {
    ($($(#[$doc:meta])* $name:ident = $default:expr;)*) => {
        #[derive(Clone, PartialEq)]
        pub struct Settings {
            $($(#[$doc])* pub $name: i32,)*
            /// The player's own buttons, a row for each of `pad::SCHEMES` (all 0: never made).
            pub own: [[u16; 9]; 3],
        }
        impl Settings {
            pub fn load() -> Settings {
                let mut s = Settings { $($name: $default,)* own: [[0; 9]; 3] };
                for line in std::fs::read_to_string(FILE).unwrap_or_default().lines() {
                    let Some((k, v)) = line.split_once('=') else { continue };
                    let (k, v) = (k.trim(), v.trim());
                    if let Some(i) = k.strip_prefix("buttons").and_then(|n| n.parse::<usize>().ok()).filter(|i| *i < 3) {
                        for (to, v) in s.own[i].iter_mut().zip(v.split(' ')) {
                            *to = v.parse().unwrap_or(0);
                        }
                    }
                    let Ok(v) = v.parse() else { continue };
                    match k { $(stringify!($name) => s.$name = v,)* _ => {} }
                }
                s
            }
            pub fn save(&self) -> bool {
                let mut t = String::new();
                $(t += &format!("{} = {}\r\n", stringify!($name), self.$name);)*
                for (i, b) in self.own.iter().enumerate() {
                    t += &format!("buttons{i} = {}\r\n", b.map(|b| b.to_string()).join(" "));
                }
                std::fs::write(FILE, t).is_ok()
            }
            /// The menu's options have these names.
            pub fn set(&mut self, name: &str, v: i32) -> bool {
                match name { $(stringify!($name) => self.$name = v,)* _ => return false }
                true
            }
        }
    };
}

settings! {
    /// 1: the Modern Renderer, 0: as on the 3dfx card.
    modern = 1;
    /// Lines drawn (0: as many as the display has).
    lines = 0;
    /// Samples per pixel: 1, 2, 4, 8.
    samples = 4;
    smooth = 1;
    /// Pictures a second: 30 (one for each of the game's steps), 60, 120.
    rate = 60;
    show_fps = 0;
    /// Which of `pad::LAYOUTS`; one more: the player's own (below).
    scheme = 0;
    /// `pad::FOOT_STICKS`; steering with left, right, either; aiming with left, right.
    foot = 0;
    steer = 2;
    aim = 1;
    always_run = 0;
    free_look = 1;
    invert_look = 0;
    /// Percent.
    turn_speed = 100;
    aim_speed = 100;
    rest_zone = 18;
    /// On foot the mouse looks up and down, instead of walking.
    mouse_look = 0;
    mouse_speed = 100;
}

impl Settings {
    pub fn layout(&self) -> crate::pad::Layout {
        let all = &crate::pad::LAYOUTS;
        match all.get(self.scheme.max(0) as usize) {
            Some(p) => p.1,
            None if self.own == [[0; 9]; 3] => all[0].1,
            None => crate::pad::Layout { foot: self.foot.clamp(0, 3) as usize, steer: self.steer, aim: self.aim.clamp(0, 1) as usize, buttons: self.own },
        }
    }
    /// This layout becomes the player's own.
    pub fn set_layout(&mut self, l: crate::pad::Layout) {
        (self.foot, self.steer, self.aim, self.own) = (l.foot as i32, l.steer, l.aim as i32, l.buttons);
        self.scheme = crate::pad::LAYOUTS.len() as i32;
    }
}
