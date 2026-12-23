//! Pip, the character: a round head, two big ears that show what it thinks it hears, and a small body it tucks away when the bar opens.
//! Everything is drawn in a box of 100 by 100, with the ears free to stand out of it. A pose is plain numbers, so any two can be mixed.
use crate::paint::{Canvas, Color, Matrix3x2, Path, Rect, Shot, rgb, spin};
use dive_types::Value;
use std::f32::consts::PI;
use std::hash::{DefaultHasher, Hash, Hasher};

/// Name, fur, its shade, muzzle and belly, inner ear, and the color the controls take from it.
pub const COATS: [(&str, [u32; 5]); 7] = [
    ("apricot", [0xf3a268, 0xd97f46, 0xfff0de, 0xa94a33, 0xf7b27f]),
    ("oat", [0xf3e6d3, 0xdcc6a8, 0xfffaf2, 0xe9a38f, 0xecd9bd]),
    ("butter", [0xf8cf5f, 0xe3ab35, 0xfff3cf, 0xe98a5b, 0xf8cf5f]),
    ("rose", [0xf5a7b4, 0xdf7f92, 0xffe6e6, 0xc95b74, 0xf7b0bc]),
    ("moss", [0xa5cc84, 0x7eab5f, 0xeef7dc, 0x5f8c4a, 0xb2d694]),
    ("sky", [0x86c5ee, 0x579fd0, 0xe6f5ff, 0x3f7fb0, 0x8fcbf2]),
    ("slate", [0x8d9aab, 0x69778a, 0xdfe5ec, 0x4c586a, 0xb3bfce]),
];
pub const EARS: [&str; 4] = ["paddle", "round", "pointed", "floppy"];
pub const WEARS: [&str; 4] = ["none", "headphones", "beanie", "bow"];
const INK: Color = rgb(0x2a1f1c);
/// How big Pip is, how far below the top edge, and how much of it shows above the bar.
pub const SIZE: f32 = 48.0;
pub const TOP: f32 = 11.0;
pub const EDGE: f32 = 0.83;
/// Room around it for ears and shadow.
pub const PAD: f32 = 22.0;

/// What it looks like.
#[derive(Clone, Debug, PartialEq)]
pub struct Look {
    pub coat: String,
    pub ears: String,
    pub wear: String,
}
impl Default for Look {
    fn default() -> Look {
        Look { coat: "apricot".into(), ears: "paddle".into(), wear: "none".into() }
    }
}
impl Look {
    /// From {"coat": ..., "ears": ..., "wear": ...}. What is missing stays as it comes.
    pub fn from(v: &Value) -> Look {
        let (get, d) = (|k: &str| v.get(k).and_then(Value::as_str).map(str::to_string), Look::default());
        Look { coat: get("coat").unwrap_or(d.coat), ears: get("ears").unwrap_or(d.ears), wear: get("wear").unwrap_or(d.wear) }
    }
    fn colors(&self) -> [u32; 5] {
        COATS.iter().find(|c| c.0 == self.coat).unwrap_or(&COATS[0]).1
    }
    /// The color the controls take from the fur.
    pub fn accent(&self) -> u32 {
        self.colors()[4]
    }
}

/// ear: how far each one is raised (1 up, 0 at rest, -1 down). bend: the tip folding over. look: where the eyes go.
/// lid: 1 open, 0 shut. glad: eyes as arcs.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    pub ear_l: f32,
    pub ear_r: f32,
    pub bend_l: f32,
    pub bend_r: f32,
    pub look_x: f32,
    pub look_y: f32,
    pub lid: f32,
    pub glad: f32,
    pub tilt: f32,
    pub lift: f32,
    pub squash: f32,
    pub body: f32,
    pub gray: f32,
    pub paws: f32,
}
impl Pose {
    /// The same for the same picture.
    pub fn key(&self, look: &Look) -> u64 {
        let mut h = DefaultHasher::new();
        format!("{self:?}{look:?}").hash(&mut h);
        h.finish()
    }
}
pub const REST: Pose = Pose { ear_l: 0.1, ear_r: 0.35, bend_l: 1.0, bend_r: 0.15, look_x: 0.0, look_y: 0.0, lid: 1.0, glad: 0.0, tilt: 0.0, lift: 0.0, squash: 0.0, body: 1.0, gray: 0.0, paws: 0.0 };

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mood {
    Idle,
    /// both ears up: this is for me
    Hear,
    /// one ear up, eyes elsewhere: someone is talking, not to me
    Overhear,
    Think,
    Work,
    Overwork,
    Ask,
    Done,
    Tell,
    Sorry,
    Sleep,
    /// looks up at what it is working on in the background. It holds still, so it costs nothing
    Busy,
}
impl Mood {
    pub fn pose(self) -> Pose {
        let ears = |ear_l, ear_r, bend_l, bend_r| Pose { ear_l, ear_r, bend_l, bend_r, ..REST };
        match self {
            Mood::Idle => REST,
            Mood::Hear => Pose { look_y: 0.1, ..ears(1.0, 1.0, 0.0, 0.0) },
            Mood::Overhear => Pose { look_x: -0.9, look_y: -0.1, ..ears(-0.15, 0.8, 1.0, 0.0) },
            Mood::Think => Pose { look_x: 0.5, look_y: -0.75, tilt: -3.0, ..ears(0.55, 0.75, 0.35, 0.1) },
            Mood::Work => Pose { look_x: 0.9, look_y: 0.25, lid: 0.86, ..ears(0.35, 0.5, 0.5, 0.1) },
            Mood::Overwork => Pose { look_x: 0.9, look_y: 0.25, lid: 0.86, ..ears(-0.1, 0.95, 1.0, 0.0) },
            Mood::Ask => Pose { tilt: 7.0, ..ears(0.95, 0.55, 0.0, 0.55) },
            Mood::Done => Pose { glad: 1.0, ..ears(0.75, 0.85, 0.1, 0.0) },
            Mood::Tell => Pose { look_x: 0.8, ..ears(0.6, 0.7, 0.3, 0.1) },
            Mood::Sorry => Pose { look_x: 0.3, look_y: 0.7, lid: 0.8, tilt: -3.0, ..ears(-0.75, -0.65, 0.5, 0.6) },
            Mood::Sleep => Pose { lid: 0.0, gray: 0.55, ..ears(-0.55, -0.4, 0.8, 0.7) },
            Mood::Busy => Pose { look_x: 0.4, look_y: -0.85, ..ears(0.3, 0.55, 0.6, 0.1) },
        }
    }
}

fn mix(a: u32, b: u32, k: f32) -> u32 {
    [16, 8, 0].iter().fold(0, |out, s| {
        let (x, y) = (((a >> s) & 255) as f32, ((b >> s) & 255) as f32);
        out << 8 | (x + (y - x) * k + 0.5).floor() as u32
    })
}
fn dull(c: u32, k: f32) -> u32 {
    if k == 0.0 {
        return c;
    }
    let gray = (((c >> 16) & 255) as f32 * 0.3 + ((c >> 8) & 255) as f32 * 0.59 + (c & 255) as f32 * 0.11).round() as u32;
    mix(c, gray << 16 | gray << 8 | gray, k)
}

/// Length, width at the root and at the tip, where it sits, and the angles at rest and raised.
fn shape(kind: &str) -> [f32; 7] {
    match kind {
        "round" => [15.0, 25.0, 29.0, 21.0, 39.0, 0.66, 0.5],
        "pointed" => [30.0, 28.0, 5.0, 20.0, 42.0, 0.66, 0.3],
        "floppy" => [33.0, 15.0, 24.0, 25.0, 43.0, 2.35, 1.35],
        _ => [36.0, 12.0, 25.0, 15.0, 42.0, 0.74, 0.24],
    }
}

fn ear(x: &Canvas, side: f32, up: f32, bend: f32, kind: &str, fur: u32, inner: u32) {
    let [long, root, tip, dx, ry, rest, high] = shape(kind);
    let a0 = if up > 0.0 { rest + (high - rest) * up } else { rest - up * if kind == "floppy" { 0.45 } else { 1.1 } };
    let fold = if kind == "round" { 0.0 } else { bend * if kind == "floppy" { 0.25 } else { 1.9 } };
    const N: usize = 16;
    let (mut px, mut py, mut pts) = (50.0 + side * dx, ry, [(0.0f32, 0.0f32, 0.0f32, 0.0f32); N + 1]);
    for (i, p) in pts.iter_mut().enumerate() {
        let t = i as f32 / N as f32;
        let a = a0 + fold * ((t - 0.3) / 0.45).clamp(0.0, 1.0);
        if i > 0 {
            px += a.sin() * side * long / N as f32;
            py -= a.cos() * long / N as f32;
        }
        let wide = if kind == "pointed" { t } else { ((t * 1.25).min(1.0) * PI / 2.0).sin() };
        *p = (px, py, a, (root + (tip - root) * wide) / 2.0);
    }
    // the outline of a shape that gets wider or narrower along the way
    let run = |k: f32, from: f32, to: f32, color: u32| {
        let part = &pts[(from * N as f32).round() as usize..=(to * N as f32).round() as usize];
        let edge = |s: f32| move |&(cx, cy, a, w): &(f32, f32, f32, f32)| (cx + s * a.cos() * side * w * k, cy + s * a.sin() * w * k);
        let c = rgb(color);
        for &(cx, cy, _, w) in part {
            x.oval(cx, cy, w * k * 0.97, w * k * 0.97, c); // no gaps where it folds
        }
        let outline = x.p.path(true, |p| {
            for (i, (u, v)) in part.iter().map(edge(-1.0)).chain(part.iter().rev().map(edge(1.0))).enumerate() {
                if i == 0 { p.start(u, v) } else { p.line(u, v) }
            }
            p.close();
        });
        if let Ok(g) = outline {
            x.shape(&g, c);
        }
        let (e, b) = (part[part.len() - 1], part[0]);
        let r = (e.3 * k).max(if kind == "pointed" { 2.6 * k } else { 0.0 });
        x.oval(e.0, e.1, r, r, c);
        if from > 0.0 {
            x.oval(b.0, b.1, b.3 * k, b.3 * k, c);
        }
    };
    run(1.0, 0.0, 1.0, fur);
    let (from, to) = if kind == "pointed" { (0.18, 0.74) } else { (0.32, 0.94) };
    run(if kind == "round" { 0.52 } else { 0.5 }, from, to, if bend > 0.6 && kind != "round" { mix(inner, fur, 0.28) } else { inner });
}

/// Wider at the cheeks than at the crown.
fn head(p: &Path) {
    p.start(50.0, 33.0);
    p.curve(70.0, 33.0, 84.0, 46.0, 84.0, 64.0);
    p.curve(84.0, 82.0, 69.0, 89.0, 50.0, 89.0);
    p.curve(31.0, 89.0, 16.0, 82.0, 16.0, 64.0);
    p.curve(16.0, 46.0, 30.0, 33.0, 50.0, 33.0);
    p.close();
}

/// Part of a circle, angles as shares of half a turn, clockwise from the right.
fn bow(x: &Canvas, cx: f32, cy: f32, r: f32, a: f32, b: f32, wide: f32, c: Color) {
    let at = |v: f32| (cx + r * (v * PI).cos(), cy + r * (v * PI).sin());
    let g = x.p.path(false, |p| {
        p.start(at(a).0, at(a).1);
        p.arc(r, r, 0.0, b - a > 1.0, true, at(b).0, at(b).1);
    });
    if let Ok(g) = g {
        x.stroke(&g, wide, true, c);
    }
}

/// The paws on the edge of the bar. They are drawn in front of it, the rest behind it.
pub fn draw_paws(x: &Canvas, size: f32, p: &Pose, look: &Look, edge: f32) {
    if p.paws <= 0.02 {
        return;
    }
    let [fur, shade, ..] = look.colors().map(|c| rgb(dull(c, p.gray)));
    x.with(Matrix3x2::scale(size / 100.0, size / 100.0), |x| x.faint((p.paws * 1.4).min(1.0), |x| {
        for s in [-1.0, 1.0] {
            x.oval(50.0 + s * 27.0, edge + 9.0 - p.paws * 7.4, 8.6, 6.6, shade);
            x.oval(50.0 + s * 27.0, edge + 8.0 - p.paws * 7.8, 8.2, 5.8, fur);
        }
    }));
}

pub fn draw_pip(x: &Canvas, size: f32, p: &Pose, look: &Look) {
    let [fur, shade, belly, inner, _] = look.colors().map(|c| dull(c, p.gray));
    let k = size / 100.0;
    let stand = Matrix3x2::translation(-50.0, -92.0) * Matrix3x2::scale(1.0 + p.squash * 0.5, 1.0 - p.squash) * spin(p.tilt, 0.0, 0.0)
        * Matrix3x2::translation(50.0, 92.0 - p.lift) * Matrix3x2::scale(k, k);
    x.with(stand, |x| {
        if p.body > 0.02 {
            // the body, tucked behind the head while the bar is open
            x.with(Matrix3x2::translation(-50.0, -84.0) * Matrix3x2::scale(p.body, p.body) * Matrix3x2::translation(50.0, 84.0), |x| {
                x.oval(50.0, 93.0, 21.0, 13.0, rgb(shade));
                for s in [-1.0, 1.0] {
                    x.oval(50.0 + s * 12.0, 103.0, 8.5, 5.5, rgb(fur));
                }
            });
        }
        ear(x, -1.0, p.ear_l, p.bend_l, &look.ears, fur, inner);
        ear(x, 1.0, p.ear_r, p.bend_r, &look.ears, fur, inner);
        if look.wear == "headphones" {
            bow(x, 50.0, 62.0, 34.5, 1.06, 1.94, 6.0, rgb(0x38414f));
        }
        let (lx, ly) = (p.look_x * 4.2, p.look_y * 3.0);
        if let Ok(face) = x.p.path(true, head) {
            x.shape_down(&face, &[(34.0, rgb(fur)), (68.72, rgb(fur)), (90.0, rgb(shade))]);
            x.clip_path(&face, |x| x.oval(50.0 + lx * 0.7, 80.0 + ly * 0.5, 17.0, 13.0, rgb(belly)));
        }
        for s in [-1.0, 1.0] {
            // small eyes, far apart, low on the face
            let (ex, ey) = (50.0 + s * 16.5 + lx, 63.0 + ly);
            if p.glad > 0.5 {
                bow(x, ex, ey + 2.5, 4.6, 1.12, 1.88, 3.6, INK);
            } else if p.lid < 0.16 {
                bow(x, ex, ey - 2.0, 4.8, 0.16, 0.84, 3.6, INK);
            } else {
                x.oval(ex, ey, 4.5, 5.9 * p.lid, INK);
                if p.lid > 0.5 {
                    x.oval(ex + 1.5, ey - 2.2 * p.lid, 1.5, 1.5, rgb(0xffffff));
                }
            }
        }
        let (nx, ny) = (50.0 + lx * 1.15, 72.5 + ly);
        x.oval(nx, ny, 3.4, 2.5, INK);
        // leans to one side, so it looks alive
        let mouth = x.p.path(false, |p| {
            p.start(nx - 3.4, ny + 5.6);
            p.quad(nx + 0.8, ny + 8.6, nx + 4.4, ny + 5.0);
        });
        if let Ok(g) = mouth {
            x.stroke(&g, 2.2, true, INK);
        }
        match look.wear.as_str() {
            "headphones" => for s in [-1.0, 1.0] {
                x.fill(Rect::new(50.0 + s * 34.0 - 6.5, 54.0, 13.0, 22.0), 6.0, rgb(0x38414f));
                x.fill(Rect::new(50.0 + s * 38.0 - 2.5, 58.0, 5.0, 14.0), 2.5, rgb(0xef7d5a));
            },
            "beanie" => {
                let cap = x.p.path(true, |p| {
                    p.start(24.0, 49.0);
                    p.curve(24.0, 20.0, 76.0, 20.0, 76.0, 49.0);
                    p.close();
                });
                if let Ok(g) = cap {
                    x.shape(&g, rgb(0xc8503a));
                }
                x.fill(Rect::new(20.0, 43.0, 60.0, 10.0), 5.0, rgb(0xa33b29));
            }
            "bow" => {
                for s in [-1.0, 1.0] {
                    let side = x.p.path(true, |p| {
                        p.start(50.0, 93.0);
                        p.quad(50.0 + s * 9.0, 84.0, 50.0 + s * 15.0, 87.0);
                        p.quad(50.0 + s * 18.0, 93.0, 50.0 + s * 15.0, 99.0);
                        p.quad(50.0 + s * 9.0, 102.0, 50.0, 93.0);
                        p.close();
                    });
                    if let Ok(g) = side {
                        x.shape(&g, rgb(0xd9583f));
                    }
                }
                x.oval(50.0, 93.0, 3.6, 3.6, rgb(0xa83c28));
            }
            _ => {}
        }
    });
}

/// A still one: for the choices in the settings, and whole for the tray.
pub fn still(x: &Canvas, size: f32, look: &Look, mood: Mood, whole: bool) {
    let s = size * if whole { 0.8 } else { 0.74 };
    x.moved((size - s) / 2.0, (size - s) * if whole { 0.62 } else { 0.9 }, |x| draw_pip(x, s, &Pose { body: if whole { 1.0 } else { 0.0 }, ..mood.pose() }, look));
}
/// The icon for the tray, awake or with its eyes shut.
pub fn icon(p: &crate::paint::Paint, size: u32, look: &Look, awake: bool) -> windows::core::Result<Shot> {
    p.picture(size, size, 1.0, |x| still(x, size as f32, look, if awake { Mood::Hear } else { Mood::Sleep }, true))
}

/// What moves it, and how it stands now. It only moves while something about it changes, and blinks now and then.
pub struct Pip {
    pub pose: Pose,
    speed: [f32; 13],
    last: f64,
    voice: f32,
    shut: f64,
    nod: f64,
    flick: f64,
    blink_at: f64,
    flick_at: f64,
    was: Option<(Mood, Look, bool)>,
    dice: u64,
    resting: bool,
}
/// What it is to look like now.
pub struct Want<'a> {
    pub mood: Mood,
    pub look: &'a Look,
    /// holds on to the bar
    pub held: bool,
    /// how loud the voice is, 0 to 1
    pub level: f32,
    /// no movement at all: Windows is set to show none
    pub calm: bool,
}
impl Pip {
    pub fn new(now: f64) -> Pip {
        let dice = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(7, |d| d.as_nanos() as u64) | 1;
        Pip { pose: REST, speed: [0.0; 13], last: now, voice: 0.0, shut: -1e6, nod: -1e6, flick: -1e6, blink_at: now + 2500.0, flick_at: now + 11500.0, was: None, dice, resting: false }
    }
    fn chance(&mut self) -> f64 {
        self.dice ^= self.dice << 13;
        self.dice ^= self.dice >> 7;
        self.dice ^= self.dice << 17;
        (self.dice >> 11) as f64 / (1u64 << 53) as f64
    }
    pub fn nod(&mut self, now: f64) {
        self.nod = now;
    }
    /// Moves it on to this moment (milliseconds). None while it moves, else when it wants to move again by itself.
    pub fn step(&mut self, now: f64, w: &Want) -> Option<f64> {
        let mut to = Pose { paws: if w.held { 1.0 } else { 0.0 }, ..w.mood.pose() };
        if w.calm {
            self.pose = to;
            self.was = Some((w.mood, w.look.clone(), w.held));
            return Some(f64::INFINITY);
        }
        if std::mem::take(&mut self.resting) {
            self.last = now - 8.0;
        }
        let dt = ((now - self.last) / 1000.0).clamp(0.0, 0.032) as f32;
        self.last = now;
        let loud = if w.mood == Mood::Hear { w.level } else { 0.0 };
        self.voice += (loud - self.voice) * (1.0 - (-dt * if loud > self.voice { 20.0 } else { 7.0 }).exp());
        let voice = self.voice;
        if w.mood == Mood::Hear {
            (to.ear_l, to.ear_r) = (0.72 + voice * 0.45, 0.82 + voice * 0.4);
            (to.bend_l, to.lift) = (0.16 * (1.0 - voice), voice * 1.6);
        }
        if w.mood == Mood::Think {
            to.ear_l += (now / 260.0).sin() as f32 * 0.13;
            to.ear_r += (now / 260.0 + 1.4).sin() as f32 * 0.1;
        }
        if now > self.blink_at && w.mood != Mood::Sleep {
            self.shut = now;
            self.blink_at = now + 3500.0 + self.chance() * 4500.0;
        }
        if now > self.flick_at && w.mood == Mood::Idle {
            self.flick = now;
            self.flick_at = now + 16000.0 + self.chance() * 16000.0;
        }
        if now - self.shut < 110.0 && to.glad == 0.0 {
            to.lid = 0.0;
        }
        if now - self.flick < 130.0 {
            to.ear_r += 0.4;
        }
        if now - self.nod < 120.0 {
            to.lift = -2.2;
        }
        self.pose.glad = to.glad;
        let mut still = true;
        let steps = (dt / 0.008).ceil().max(1.0);
        let p = &mut self.pose;
        // the ears swing a little past, the rest does not
        let (ears, rest, lid) = ((300.0, 25.0), (340.0, 35.0), (2400.0, 95.0));
        let parts: [(&mut f32, f32, (f32, f32)); 13] = [
            (&mut p.ear_l, to.ear_l, ears), (&mut p.ear_r, to.ear_r, ears), (&mut p.bend_l, to.bend_l, ears), (&mut p.bend_r, to.bend_r, ears),
            (&mut p.look_x, to.look_x, rest), (&mut p.look_y, to.look_y, rest), (&mut p.lid, to.lid, lid), (&mut p.tilt, to.tilt, rest), (&mut p.lift, to.lift, rest),
            (&mut p.squash, to.squash, rest), (&mut p.body, to.body, rest), (&mut p.gray, to.gray, rest), (&mut p.paws, to.paws, rest),
        ];
        for ((v, to, (stiff, damp)), speed) in parts.into_iter().zip(&mut self.speed) {
            for _ in 0..steps as usize {
                *speed += (stiff * (to - *v) - damp * *speed) * dt / steps;
                *v += *speed * dt / steps;
            }
            if (to - *v).abs() < 0.004 && speed.abs() < 0.02 {
                (*v, *speed) = (to, 0.0);
            } else {
                still = false;
            }
        }
        self.pose.lid = self.pose.lid.clamp(0.0, 1.0);
        let same = self.was.as_ref().is_some_and(|(m, l, h)| *m == w.mood && l == w.look && *h == w.held);
        if !same {
            self.was = Some((w.mood, w.look.clone(), w.held));
        }
        let hears = w.mood == Mood::Hear && (loud > 0.0 || voice > 0.004); // in silence it can stand still
        if !still || !same || hears || w.mood == Mood::Think || now - self.shut < 200.0 || now - self.flick < 200.0 || now - self.nod < 200.0 {
            return None;
        }
        self.resting = true;
        Some(match w.mood {
            Mood::Sleep => f64::INFINITY,
            Mood::Idle => self.blink_at.min(self.flick_at).max(now + 60.0),
            _ => self.blink_at.max(now + 60.0),
        })
    }
}
