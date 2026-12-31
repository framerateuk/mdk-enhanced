//! The pause menu (Start, or Esc, in play): a small panel, as the RAC Rally recomp's. It goes on, saves, loads, opens the
//! settings and leaves for the game's main menu. What it chooses is done by the game's own routines, at the place in its
//! main loop where it does the same for F2 and F3 (`lib.rs`, `safe_point`).
use super::*;
use std::os::windows::fs::MetadataExt;
use windows::Win32::Foundation::{FILETIME, SYSTEMTIME};
use windows::Win32::System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime};

/// Files of ours among the game's own, which it lists too (at most eight letters).
const QUICK: &str = "QUICK";
const SLOTS: usize = 8;

/// One saved game.
#[derive(Clone)]
pub struct Saved {
    pub file: String,
    /// Counted from 0.
    level: u32,
    /// Somewhere in the level, not the beginning of it.
    within: bool,
    when: u64,
    /// 64 x 45, as the rows of a canvas.
    picture: Vec<[u8; 4]>,
}
const PICTURE: (i32, i32) = (64, 45);

/// The game's file: its length, a sum, then packets (name, length, what is in it), from the second on scrambled with
/// two numbers the first one holds.
fn parse(d: &[u8]) -> Option<(u32, bool, Vec<[u8; 4]>)> {
    let long = |d: &[u8], at: usize| Some(u32::from_le_bytes(d.get(at..at + 4)?.try_into().ok()?));
    if long(d, 0)? as usize != d.len() || d.get(8..12)? != b"SAVE" {
        return None;
    }
    let start = 16 + long(d, 12)? as usize;
    let (mut key, more) = (*d.get(16)?, *d.get(17)?);
    let plain: Vec<u8> = d.get(start..)?.iter().map(|c| { let p = c ^ key; key = key.wrapping_add(more); p }).collect();
    let (mut at, mut picture) = (0, Vec::new());
    loop {
        let (name, n) = (plain.get(at..at + 4)?, long(&plain, at + 4)? as usize);
        let body = plain.get(at + 8..at + 8 + n)?;
        // (their letters are stored from the last to the first, or not: "THMB", "GAME")
        if name == b"THMB" && n == 768 + (PICTURE.0 * PICTURE.1) as usize {
            picture = body[768..].iter().map(|i| { let c = &body[*i as usize * 3..]; [c[2], c[1], c[0], 255] }).collect();
        } else if name == b"GAME" {
            return Some((long(body, 4)?, long(body, 0)? >= 1000, picture));
        }
        at += 8 + n;
    }
}
/// Every saved game in the folder, the newest first.
pub fn saves(folder: &std::path::Path) -> Vec<Saved> {
    let mut all: Vec<Saved> = std::fs::read_dir(folder).into_iter().flatten().flatten().filter_map(|e| {
        let name = e.file_name().into_string().ok()?.to_uppercase();
        // (LASTGAME: the game's own, for "Continue" after Kurt died)
        let file = name.strip_suffix(".SAV").filter(|n| *n != "LASTGAME")?.to_string();
        let (level, within, picture) = parse(&std::fs::read(e.path()).ok()?)?;
        Some(Saved { file, level, within, when: e.metadata().ok()?.last_write_time(), picture })
    }).collect();
    all.sort_by_key(|s| std::cmp::Reverse(s.when));
    all
}
fn day(when: u64) -> String {
    let (mut utc, mut t) = (SYSTEMTIME::default(), SYSTEMTIME::default());
    let f = FILETIME { dwLowDateTime: when as u32, dwHighDateTime: (when >> 32) as u32 };
    unsafe {
        let _ = FileTimeToSystemTime(&f, &mut utc);
        let _ = SystemTimeToTzSpecificLocalTime(None, &utc, &mut t);
    }
    let month = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"][(t.wMonth.clamp(1, 12) - 1) as usize];
    format!("{} {month} {:02}:{:02}", t.wDay, t.wHour, t.wMinute)
}
/// What the player calls it.
pub fn title(file: &str) -> String {
    match file.strip_prefix("SLOT").and_then(|n| n.parse::<u32>().ok()) {
        Some(n) => format!("Slot {n}"),
        None if file == QUICK => "Quicksave".into(),
        // (the name the game proposes)
        None if file.bytes().all(|b| b.is_ascii_digit()) => format!("Save {file}"),
        None => file.into(),
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Page {
    Main,
    Save,
    Load,
    /// Whether to save over this slot.
    Over(usize),
    /// Whether to delete this one of `saves`; asked on the page Save, else on Load.
    Delete(bool, usize),
    /// Whether to leave.
    Quit,
}
#[derive(Clone, PartialEq, Debug)]
pub enum Do {
    Resume,
    Settings,
    Save(String),
    Load(String),
    Leave,
}
struct Line {
    left: String,
    right: String,
    /// What it does; else a page it leads to; else nothing (dim).
    does: Option<Do>,
    page: Option<Page>,
}

pub struct Pause {
    page: Page,
    /// Where it was opened: back from there goes on with the game.
    first: Page,
    row: usize,
    /// The row chosen on the page before.
    was: usize,
    saves: Vec<Saved>,
    folder: std::path::PathBuf,
    /// Why nothing can be saved now.
    refused: Option<&'static str>,
    /// A file could not be deleted.
    failed: bool,
}

/// Rows shown at once.
const MOST: usize = 9;
const LINE: i32 = 14;
const TOP: i32 = 24;

impl Pause {
    pub fn new(page: Page, folder: &std::path::Path, refused: Option<&'static str>) -> Pause {
        let mut p = Pause { page, first: page, row: 0, was: 0, saves: saves(folder), folder: folder.into(), refused, failed: false };
        p.go(page);
        p
    }
    fn go(&mut self, page: Page) {
        (self.was, self.page, self.row) = (self.row, page, 0);
        if page == Page::Save {
            // the first empty slot, else the oldest
            self.row = (0..SLOTS).min_by_key(|i| self.saves.iter().find(|s| s.file == format!("SLOT{}", i + 1)).map_or(0, |s| s.when)).unwrap_or(0);
        }
        if let Page::Delete(..) = page {
            // ("No": it cannot be undone)
            self.row = 1;
        }
    }
    /// The saved game on this row, as an index of `saves`.
    fn chosen(&self) -> Option<usize> {
        match self.page {
            Page::Save => self.saves.iter().position(|s| s.file == format!("SLOT{}", self.row + 1)),
            Page::Load => (self.row < self.saves.len()).then_some(self.row),
            _ => None,
        }
    }
    fn delete(&mut self, i: usize) {
        if let Some(s) = self.saves.get(i) {
            let gone = std::fs::remove_file(self.folder.join(format!("{}.SAV", s.file)));
            crate::log(&format!("deleted {}: {gone:?}", s.file));
            self.failed = gone.is_err();
        }
        self.saves = saves(&self.folder);
    }
    fn slot(&self, i: usize) -> Option<&Saved> {
        self.saves.iter().find(|s| s.file == format!("SLOT{}", i + 1))
    }
    fn lines(&self) -> Vec<Line> {
        let line = |left: &str, does: Option<Do>, page: Option<Page>| Line { left: left.into(), right: String::new(), does, page };
        let about = |s: &Saved| format!("Level {}  {:>12}", s.level + 1, day(s.when));
        match self.page {
            Page::Main => {
                let may = self.refused.is_none();
                vec![
                    line("Resume", Some(Do::Resume), None),
                    line("Quicksave", may.then(|| Do::Save(QUICK.into())), None),
                    line("Save", None, may.then_some(Page::Save)),
                    line("Load", None, (!self.saves.is_empty()).then_some(Page::Load)),
                    line("Settings", Some(Do::Settings), None),
                    line("Quit to menu", None, Some(Page::Quit)),
                ]
            }
            Page::Save => (0..SLOTS).map(|i| match (self.refused.is_none(), self.slot(i)) {
                (may, Some(s)) => Line { right: about(s), ..line(&title(&s.file), None, may.then_some(Page::Over(i))) },
                (may, None) => Line { right: "Empty".into(), ..line(&format!("Slot {}", i + 1), may.then(|| Do::Save(format!("SLOT{}", i + 1))), None) },
            }).collect(),
            Page::Load => self.saves.iter().map(|s| {
                let name = if s.within { title(&s.file) } else { format!("{} (start)", title(&s.file)) };
                Line { right: about(s), ..line(&name, Some(Do::Load(s.file.clone())), None) }
            }).collect(),
            Page::Over(i) => vec![line("Yes, save over it", Some(Do::Save(format!("SLOT{}", i + 1))), None), line("No", None, Some(Page::Save))],
            Page::Delete(save, _) => vec![line("Yes, delete it", None, Some(self.page)), line("No", None, Some(if save { Page::Save } else { Page::Load }))],
            Page::Quit => vec![line("Yes, quit to menu", Some(Do::Leave), None), line("No", None, Some(Page::Main))],
        }
    }
    fn heading(&self) -> String {
        match self.page {
            Page::Main => "PAUSED".into(),
            Page::Save => "SAVE".into(),
            Page::Load => "LOAD".into(),
            Page::Over(i) => format!("SAVE OVER SLOT {}?", i + 1),
            Page::Delete(_, i) => format!("DELETE {}?", self.saves.get(i).map_or(String::new(), |s| title(&s.file).to_uppercase())),
            Page::Quit => "QUIT TO MENU?".into(),
        }
    }
    fn foot(&self, dim: bool) -> &str {
        match self.page {
            _ if self.failed => "Could not be deleted",
            _ if self.saves.is_empty() && self.page == Page::Load => "Nothing saved yet",
            Page::Main if dim && self.row == 3 => "Nothing saved yet",
            Page::Main | Page::Save if dim => self.refused.unwrap_or(""),
            Page::Quit => "What was not saved is lost",
            Page::Delete(..) => "This cannot be undone",
            Page::Main => "A SELECT    B RESUME",
            Page::Save | Page::Load if self.chosen().is_some() => "A SELECT    X / DEL DELETE    B BACK",
            _ => "A SELECT    B BACK",
        }
    }
    fn back(&mut self) -> Option<Do> {
        if self.page == self.first {
            return Some(Do::Resume);
        }
        let row = self.was;
        self.go(match self.page {
            Page::Over(_) | Page::Delete(true, _) => Page::Save,
            Page::Delete(..) => Page::Load,
            _ => Page::Main,
        });
        // (from a slot's question to the slot, from a page to its line)
        self.row = row.min(self.lines().len().saturating_sub(1));
        self.was = match self.page {
            Page::Save => 2,
            Page::Load => 3,
            _ => 0,
        };
        None
    }
    fn choose(&mut self) -> Option<Do> {
        let l = self.lines().into_iter().nth(self.row)?;
        match l.page {
            // ("Yes")
            Some(Page::Delete(_, i)) => {
                self.delete(i);
                self.back()
            }
            // ("No")
            Some(_) if matches!(self.page, Page::Over(_) | Page::Delete(..) | Page::Quit) => self.back(),
            Some(p) => {
                self.go(p);
                None
            }
            None => l.does,
        }
    }
    /// A scancode (100h: extended).
    pub fn key(&mut self, code: u16) -> Option<Do> {
        let n = self.lines().len().max(1);
        self.failed = false;
        match code {
            0x148 => self.row = (self.row + n - 1) % n,
            0x150 => self.row = (self.row + 1) % n,
            1 => return self.back(),
            0x1c | 0x11c => return self.choose(),
            0x44 => return Some(Do::Settings),
            // (Delete; X)
            0x153 => if let Some(i) = self.chosen() {
                self.go(Page::Delete(self.page == Page::Save, i));
            },
            _ => {}
        }
        None
    }
    fn wide(&self) -> bool {
        matches!(self.page, Page::Save | Page::Load)
    }
    /// The first row shown.
    fn top(&self) -> usize {
        (self.row + 1).saturating_sub(MOST)
    }
    /// Its size in dots, without the shadow.
    fn size(&self) -> (i32, i32) {
        let cols = if self.wide() { 36 } else { 28 };
        let rows = (self.lines().len().clamp(1, MOST) as i32).max(if self.wide() { 4 } else { 0 });
        (cols * ADVANCE - 1 + 2 * PAD + if self.wide() { PICTURE.0 + 10 } else { 0 }, TOP + rows * LINE + 24)
    }
    fn scale(&self, (w, h): (u32, u32)) -> u32 {
        let size = self.size();
        (1..=ui_scale(h)).rev().find(|s| (size.0 + SHADOW) as u32 * s <= w && (size.1 + SHADOW) as u32 * s <= h).unwrap_or(1)
    }
    /// The row at this pixel of the window; None: beside the panel.
    fn at(&self, window: (u32, u32), (x, y): (i32, i32)) -> Option<Option<usize>> {
        let (s, (w, h)) = (self.scale(window), self.size());
        let dots = |p: i32, whole: u32, size: i32| (p - (whole.saturating_sub((size + SHADOW) as u32 * s) / 2) as i32).div_euclid(s as i32);
        let (x, y) = (dots(x, window.0, w), dots(y, window.1, h));
        if x < 0 || y < 0 || x >= w || y >= h {
            return None;
        }
        let i = (y - TOP).div_euclid(LINE);
        Some((i >= 0 && i < MOST as i32).then(|| i as usize + self.top()).filter(|i| *i < self.lines().len()))
    }
    pub fn point(&mut self, window: (u32, u32), at: (i32, i32)) {
        if let Some(Some(i)) = self.at(window, at) {
            self.row = i;
        }
    }
    pub fn click(&mut self, window: (u32, u32), at: (i32, i32)) -> Option<Do> {
        match self.at(window, at) {
            None => self.back(),
            Some(None) => None,
            Some(Some(i)) => {
                self.row = i;
                self.choose()
            }
        }
    }
    pub fn paint(&self, window: (u32, u32)) -> (Canvas, u32) {
        let (w, h) = self.size();
        let mut c = Canvas::new(w + SHADOW, h + SHADOW);
        c.fill(w, SHADOW, SHADOW, h, SHADE);
        c.fill(SHADOW, h, w - SHADOW, SHADOW, SHADE);
        c.fill(0, 0, w, h, PANEL);
        c.fill(0, 0, w, 1, BORDER);
        c.fill(0, h - 1, w, 1, BORDER);
        c.fill(0, 1, 1, h - 2, BORDER);
        c.fill(w - 1, 1, 1, h - 2, BORDER);
        let inner = w - 2 * PAD;
        let centred = |c: &mut Canvas, y: i32, s: &str, colour: Rgba| c.text((w - font::width(s)) / 2, y, s, colour);
        centred(&mut c, TITLE_Y, &self.heading(), WHITE);
        c.fill(PAD, 19, inner, 1, SEPARATOR);
        let lines = self.lines();
        let list = if self.wide() { inner - PICTURE.0 - 10 } else { inner };
        let (top, mut dim) = (self.top(), false);
        for (k, (i, l)) in lines.iter().enumerate().skip(top).take(MOST).enumerate() {
            let (y, on) = (TOP + k as i32 * LINE, i == self.row);
            let off = l.does.is_none() && l.page.is_none();
            if on {
                dim = off;
                c.fill(PAD - 4, y, list + 8, LINE, BAR);
            }
            let ty = y + (LINE - CAP) / 2;
            let colour = if off { LABEL_OFF } else if on { WHITE } else { LABEL };
            if self.wide() {
                c.text(PAD, ty, &l.left, colour);
                c.text_right(PAD + list, ty, &l.right, if off || l.right == "Empty" { MUTED } else if on { VALUE_SEL } else { VALUE });
            } else {
                centred(&mut c, ty, &l.left, colour);
            }
        }
        if self.wide() {
            let shown = match self.page {
                Page::Save => self.slot(self.row),
                _ => self.saves.get(self.row),
            };
            let (x, y) = (PAD + list + 9, TOP + 1);
            c.fill(x, y, PICTURE.0 + 2, PICTURE.1 + 2, SEPARATOR);
            c.fill(x + 1, y + 1, PICTURE.0, PICTURE.1, Rgba(0, 0, 0, 255));
            for (i, p) in shown.iter().flat_map(|s| s.picture.iter().enumerate()) {
                let (i, w) = (i as i32, c.w);
                c.px[((y + 1 + i / PICTURE.0) * w + x + 1 + i % PICTURE.0) as usize] = *p;
            }
        }
        c.fill(PAD, h - 20, inner, 1, SEPARATOR);
        centred(&mut c, h - 14, self.foot(dim), if dim || self.failed || matches!(self.page, Page::Quit | Page::Delete(..)) { HINT } else { MUTED });
        (c, self.scale(window))
    }
}
