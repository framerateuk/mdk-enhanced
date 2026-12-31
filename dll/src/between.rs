//! Pictures between two of the game's steps. It makes 30 a second and counts many things by them, so that stays; what it draws
//! is kept here, and drawn again from a camera part of the way between the last step's and this one's, each thing in it
//! part of its own way.
use crate::gpu::{Draw, Vertex};
use crate::get;
use std::collections::HashMap;
use windows::Win32::Graphics::Direct3D11::ID3D11ShaderResourceView;

/// Three rows of a matrix: a turn (and size) and a place.
pub type M = [f32; 12];
const STILL: M = [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0];
/// The game's camera: from the world to across, up, ahead (all within +-ahead when seen).
const VIEW: usize = 0x538d44;
/// How many are on its sorted list.
const SORTED: usize = 0x4c2050;

pub fn mul(a: &M, b: &M) -> M {
    std::array::from_fn(|i| {
        let (r, c) = (i / 4 * 4, i % 4);
        a[r] * b[c] + a[r + 1] * b[c + 4] + a[r + 2] * b[c + 8] + if c == 3 { a[r + 3] } else { 0.0 }
    })
}
fn on(m: &M, p: [f32; 3]) -> [f32; 3] {
    std::array::from_fn(|i| m[i * 4] * p[0] + m[i * 4 + 1] * p[1] + m[i * 4 + 2] * p[2] + m[i * 4 + 3])
}
fn inverse(m: &M) -> Option<M> {
    let c = |a: usize, b: usize, x: usize, y: usize| m[a * 4 + x] * m[b * 4 + y] - m[a * 4 + y] * m[b * 4 + x];
    let first = [c(1, 2, 1, 2), c(1, 2, 2, 0), c(1, 2, 0, 1)];
    let det = m[0] * first[0] + m[1] * first[1] + m[2] * first[2];
    if !det.is_finite() || det.abs() < 1e-12 {
        return None;
    }
    let d = 1.0 / det;
    let mut o = [first[0] * d, c(2, 0, 1, 2) * d, c(0, 1, 1, 2) * d, 0.0, first[1] * d, c(2, 0, 2, 0) * d, c(0, 1, 2, 0) * d, 0.0, first[2] * d, c(2, 0, 0, 1) * d, c(0, 1, 0, 1) * d, 0.0];
    let t = on(&o, [m[3], m[7], m[11]]);
    (0..3).for_each(|i| o[i * 4 + 3] = -t[i]);
    Some(o)
}
fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}
/// A camera between two: its place, its axes, how much it sees.
fn camera(a: &M, b: &M, t: f32) -> M {
    let parts = |m: &M| {
        let l: [f32; 3] = std::array::from_fn(|i| (m[i * 4].powi(2) + m[i * 4 + 1].powi(2) + m[i * 4 + 2].powi(2)).sqrt());
        (l, place(m))
    };
    let ((la, pa), (lb, pb)) = (parts(a), parts(b));
    let p: [f32; 3] = std::array::from_fn(|i| lerp(pa[i], pb[i], t));
    let mut o = [0.0; 12];
    for i in 0..3 {
        let r: [f32; 3] = std::array::from_fn(|k| lerp(a[i * 4 + k] / la[i], b[i * 4 + k] / lb[i], t));
        let l = lerp(la[i], lb[i], t) / (r[0] * r[0] + r[1] * r[1] + r[2] * r[2]).sqrt();
        (0..3).for_each(|k| o[i * 4 + k] = r[k] * l);
        o[i * 4 + 3] = -(o[i * 4] * p[0] + o[i * 4 + 1] * p[1] + o[i * 4 + 2] * p[2]);
    }
    o
}
/// Where the camera is.
fn place(m: &M) -> [f32; 3] {
    inverse(m).map_or([f32::NAN; 3], |i| [i[3], i[7], i[11]])
}

/// What moves a part of the picture.
#[derive(Clone, Copy, PartialEq)]
pub enum By {
    /// Laid over it: stays.
    Nothing,
    /// The camera only.
    Camera,
    /// The camera, but too far away for anything but its turning.
    Turn,
    /// Also itself: one of `things`. A flat picture: only as far as its middle moves.
    Thing(usize),
    /// Kurt, a flat picture.
    Kurt,
    /// The map below a fall.
    Ground,
}
pub enum Part {
    Draw { draw: Box<Draw>, picture: Option<ID3D11ShaderResourceView>, verts: std::ops::Range<usize>, by: By },
    /// Our own sky.
    Sky,
}
struct Thing {
    key: (usize, usize),
    at: M,
}
/// What the game draws in one step.
#[derive(Default)]
struct Step {
    view: Option<M>,
    /// The view's middle and half its size, in the game's box of 600x360.
    seen: [i32; 4],
    things: Vec<Thing>,
    kurt: [f32; 2],
    ground: Option<[f32; 4]>,
    sky: Option<[f32; 2]>,
}
#[derive(Default)]
pub struct Between {
    /// Pictures are wanted.
    pub on: bool,
    now: Step,
    last: Step,
    known: HashMap<(usize, usize), M>,
    pub parts: Vec<Part>,
    pub verts: Vec<Vertex>,
    /// The game is drawing its world: the main camera's, this thing of it.
    world: bool,
    thing: Option<By>,
    /// The one now drawn is a flat picture facing the camera.
    flat: bool,
    /// The game sorts its things' triangles before it draws them (from 496010, 10h each): whose they are, and where one's begin.
    whose: Vec<Option<By>>,
    first: usize,
    pub far: bool,
}

impl Between {
    /// The game begins to draw a room, or the things in a fall.
    pub unsafe fn enter(&mut self) {
        let v: M = get(VIEW);
        let seen = [get(0x538d34), get(0x538d38), get::<i32>(0x538d2c) / 2, get::<i32>(0x538d30) / 2];
        if self.now.view.is_none() {
            (self.now.view, self.now.seen) = (Some(v), seen);
        }
        (self.world, self.thing) = (self.now.view == Some(v) && self.now.seen == seen, None);
    }
    pub fn leave(&mut self) {
        (self.world, self.thing) = (false, None);
    }
    /// One of a room's things (a record of 432af0): what it is, where it is.
    pub unsafe fn thing(&mut self, record: usize) {
        self.first = get(SORTED);
        self.no_thing();
        let (what, by) = (get::<usize>(record + 0x28), get::<usize>(record + 4));
        let only = |p: [f32; 3]| { let mut m = STILL; (0..3).for_each(|i| m[i * 4 + 3] = p[i]); m };
        let at: M = match by {
            0x463694 => {
                // (his feet, taken from a view that is wider than his picture knows)
                let k = crate::wider();
                if get::<u32>(0x538f64) == 0 && self.now.kurt == [0.0; 2] {
                    crate::put(0x538e10, 300 + ((get::<i32>(0x538e10) - 300) as f32 * k[0]).round() as i32);
                    crate::put(0x538e14, 180 + ((get::<i32>(0x538e14) - 180) as f32 * k[1]).round() as i32);
                    crate::put(0x538f80, (get::<i32>(0x538f80) as f32 * k[1]).round() as i32);
                }
                self.now.kurt = [get::<i32>(0x538e10) as f32, get::<i32>(0x538e14) as f32];
                self.thing = Some(By::Kurt);
                return;
            }
            0x457914 => get(what + 0xac),
            0x457ac0 => only(get(what + 0x10)),
            0x406d84 | 0x4072f4 => get(what + 0x14),
            0x406fa8 | 0x407d6c => only([get(what + 0x20), get(what + 0x30), get(what + 0x40)]),
            0x4615f8 if what < 3 => get(0x539098 + what * 0xfc + 0x74),
            _ => return,
        };
        self.add(what, by, at);
        self.flat = matches!(by, 0x406fa8 | 0x457ac0);
    }
    /// It is done: what it put on the list is its own.
    pub unsafe fn listed(&mut self) {
        let to = get::<usize>(SORTED).min(0x1000);
        if self.whose.len() < to {
            self.whose.resize(0x1000, None);
        }
        if self.first < to {
            self.whose[self.first..to].fill(self.thing);
        }
        self.no_thing();
    }
    /// One of the list is drawn: a triangle, or a whole thing.
    pub unsafe fn sorted(&mut self, entry: usize) {
        if get::<usize>(entry + 4) == 0 {
            self.thing(get(entry + 8));
        } else {
            self.no_thing();
            self.thing = self.whose.get((entry - 0x496010) / 16).copied().flatten();
        }
    }
    /// Where the middle of a flat picture is in the game's box.
    pub fn middle(&self) -> Option<[f32; 2]> {
        let (true, true, Some(By::Thing(i)), Some(v)) = (self.flat, self.world, self.thing, &self.now.view) else { return None };
        let m = &self.now.things[i].at;
        let (p, s) = (on(v, [m[3], m[7], m[11]]), self.now.seen.map(|v| v as f32));
        (p[2] > 0.0).then(|| [s[0] + s[2] * p[0] / p[2], s[1] + s[3] * p[1] / p[2]])
    }
    /// One of those in a fall.
    pub unsafe fn falling(&mut self, what: usize) {
        self.add(what, 0, get(what + 0xac));
    }
    fn add(&mut self, what: usize, by: usize, at: M) {
        self.thing = Some(By::Thing(self.now.things.len()));
        self.now.things.push(Thing { key: (what, by), at });
    }
    pub fn no_thing(&mut self) {
        (self.thing, self.flat) = (None, false);
    }
    fn by(&self) -> By {
        if self.far { By::Turn } else if self.world { self.thing.unwrap_or(By::Camera) } else { By::Nothing }
    }

    /// `ahead`: how far each corner is from the camera (0: not known).
    pub fn triangles(&mut self, draw: &Draw, v: &[Vertex], ahead: &[f32]) {
        let mut by = self.by();
        if by != By::Nothing && by != By::Turn && (ahead.len() != v.len() || ahead.iter().any(|a| !(*a > 0.0))) {
            by = By::Nothing;
        }
        let from = self.verts.len();
        self.verts.extend_from_slice(v);
        if by != By::Nothing {
            for (i, v) in self.verts[from..].iter_mut().enumerate() {
                let z = if by == By::Turn { 1e6 } else { ahead[i] };
                v.pos = [v.pos[0] / v.pos[3] * z, v.pos[1] / v.pos[3] * z, 0.0, z];
            }
        }
        self.push(draw, None, from, by);
    }
    pub fn fill(&mut self, draw: &Draw, v: &[Vertex], ground: Option<[f32; 4]>) {
        let from = self.verts.len();
        self.verts.extend_from_slice(v);
        if ground.is_some() {
            self.now.ground = ground;
        }
        self.push(draw, None, from, if ground.is_some() { By::Ground } else { By::Nothing });
    }
    pub fn picture(&mut self, draw: &Draw, v: &[Vertex], picture: ID3D11ShaderResourceView) {
        let from = self.verts.len();
        self.verts.extend_from_slice(v);
        let by = self.by();
        if by == By::Turn {
            self.verts[from..].iter_mut().for_each(|v| v.pos = [v.pos[0] * 1e6, v.pos[1] * 1e6, 0.0, 1e6]);
        }
        self.push(draw, Some(picture), from, if by == By::Camera { By::Nothing } else { by });
    }
    pub fn sky(&mut self, across: f32, down: f32) {
        self.now.sky = Some([across, down]);
        self.parts.push(Part::Sky);
    }
    fn push(&mut self, draw: &Draw, picture: Option<ID3D11ShaderResourceView>, from: usize, by: By) {
        let to = self.verts.len();
        if let (Some(Part::Draw { draw: d, picture: None, verts, by: b }), None) = (self.parts.last_mut(), &picture) {
            if *b == by && verts.end == from && d.same(draw) {
                verts.end = to;
                return;
            }
        }
        self.parts.push(Part::Draw { draw: Box::new(*draw), picture, verts: from..to, by });
    }

    /// Whether there is something between the last step and this one.
    pub fn any(&self) -> bool {
        let (Some(a), Some(b)) = (&self.last.view, &self.now.view) else { return false };
        let (p, q) = (place(a), place(b));
        let far = (0..3).map(|i| (p[i] - q[i]).powi(2)).sum::<f32>().sqrt();
        let l = |m: &M| (m[8].powi(2) + m[9].powi(2) + m[10].powi(2)).sqrt();
        let turned = (a[8] * b[8] + a[9] * b[9] + a[10] * b[10]) / (l(a) * l(b));
        // (a cut to another camera)
        self.on && self.last.seen == self.now.seen && far < 60.0 && turned > 0.75
    }
    /// Our sky's place at `t`; `round`: one turn of it.
    pub fn sky_at(&self, t: f32, round: f32) -> [f32; 2] {
        let b = self.now.sky.unwrap_or_default();
        let a = self.last.sky.unwrap_or(b);
        let step = (b[0] - a[0] + round * 1.5).rem_euclid(round) - round * 0.5;
        [b[0] - step * (1.0 - t), lerp(a[1], b[1], t)]
    }
    /// The corners of all parts as they are at `t` (0: the last step, 1: this one). `place`: from the game's box to -1..1, for the world or for a flat picture.
    pub fn moved(&self, t: f32, place: impl Fn(f32, f32, bool) -> [f32; 2]) -> Vec<Vertex> {
        let mut out = self.verts.clone();
        let (Some(a), Some(b)) = (&self.last.view, &self.now.view) else { return out };
        let view = camera(a, b, t);
        let back = inverse(b).unwrap_or(STILL);
        let [cx, cy, hw, hh] = self.now.seen.map(|v| v as f32);
        // (y goes down)
        let (middle, corner) = (place(cx, cy, hw >= 300.0), place(cx + hw, cy + hh, hw >= 300.0));
        let half = [corner[0] - middle[0], corner[1] - middle[1]];
        let plain = mul(&view, &back);
        let far = { let mut m = plain; (0..3).for_each(|i| m[i * 4 + 3] = 0.0); m };
        // how each thing goes, and how far its middle does on the screen
        let things: Vec<(M, [f32; 2])> = self.now.things.iter().map(|o| {
            let was = self.known.get(&o.key).filter(|w| (0..3).map(|i| (w[i * 4 + 3] - o.at[i * 4 + 3]).powi(2)).sum::<f32>() < 150.0 * 150.0);
            let at: M = was.map_or(o.at, |w| std::array::from_fn(|i| lerp(w[i], o.at[i], t)));
            let m = inverse(&o.at).map_or(plain, |i| mul(&view, &mul(&mul(&at, &i), &back)));
            let middle = |v: &M, m: &M| { let p = on(v, [m[3], m[7], m[11]]); (p[2] > 0.1).then(|| [p[0] / p[2] * half[0], p[1] / p[2] * half[1]]) };
            let gone = match (middle(&view, &at), middle(b, &o.at)) { (Some(p), Some(q)) => [p[0] - q[0], p[1] - q[1]], _ => [0.0; 2] };
            (m, gone)
        }).collect();
        for part in &self.parts {
            let Part::Draw { verts, by, picture, .. } = part else { continue };
            let verts = &mut out[verts.clone()];
            let m = match by {
                By::Nothing => continue,
                By::Camera => &plain,
                By::Turn => &far,
                By::Thing(i) if picture.is_none() => &things[*i].0,
                By::Thing(_) | By::Kurt => {
                    let gone = if let By::Thing(i) = by { things[*i].1 } else {
                        let (p, q) = (self.last.kurt, self.now.kurt);
                        if p == [0.0; 2] || (p[0] - q[0]).abs() + (p[1] - q[1]).abs() > 80.0 { continue }
                        let (n, z) = (place((p[0] - q[0]) * (1.0 - t), (p[1] - q[1]) * (1.0 - t), false), place(0.0, 0.0, false));
                        [n[0] - z[0], n[1] - z[1]]
                    };
                    verts.iter_mut().for_each(|v| (v.pos[0], v.pos[1]) = (v.pos[0] + gone[0] * v.pos[3], v.pos[1] + gone[1] * v.pos[3]));
                    continue;
                }
                By::Ground => {
                    if let (Some(a), Some(b)) = (self.last.ground, self.now.ground) {
                        // (the map goes round; which corner is which is told by its place)
                        let gone: [f32; 4] = std::array::from_fn(|i| { let d = a[i] - b[i]; (d - d.round()) * (1.0 - t) });
                        for v in verts {
                            v.uv[0] += gone[if v.pos[0] < 0.0 { 0 } else { 2 }];
                            v.uv[1] += gone[if v.pos[1] > 0.0 { 1 } else { 3 }];
                        }
                    }
                    continue;
                }
            };
            for v in verts {
                let z = v.pos[3];
                let p = on(m, [(v.pos[0] - middle[0] * z) / half[0], (v.pos[1] - middle[1] * z) / half[1], z]);
                v.pos = [p[0] * half[0] + middle[0] * p[2], p[1] * half[1] + middle[1] * p[2], 0.0, p[2]];
            }
        }
        out
    }
    /// This step is shown.
    pub fn done(&mut self) {
        self.last = std::mem::take(&mut self.now);
        self.known = self.last.things.drain(..).map(|t| (t.key, t.at)).collect();
        self.parts.clear();
        self.verts.clear();
        (self.world, self.thing, self.far) = (false, None, false);
    }
    /// For the log: parts by what moves them, and how the camera went.
    pub fn text(&self) -> String {
        let mut n = [0; 6];
        for p in &self.parts {
            if let Part::Draw { verts, by, .. } = p {
                n[match by { By::Nothing => 0, By::Camera => 1, By::Turn => 2, By::Thing(_) => 3, By::Kurt => 4, By::Ground => 5 }] += verts.len() / 3;
            }
        }
        let known = self.now.things.iter().filter(|t| self.known.contains_key(&t.key)).count();
        format!("on {} seen {:?} {:?} view {:?} {:?}; triangles: fixed {}, camera {}, far {}, things {} ({} of {} known), Kurt {}, ground {}; camera {:?} -> {:?}", self.on, self.last.seen, self.now.seen, self.last.view, self.now.view, n[0], n[1], n[2], n[3], known, self.now.things.len(), n[4], n[5], self.last.view.map(|v| place(&v)), self.now.view.map(|v| place(&v)))
    }
}
