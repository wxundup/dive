//! How Pip is drawn. The outlines were drawn once by hand, as curves, and every point of the face is then slid over a ball,
//! so that the head turns instead of sliding. Everything is in a box of 100 by 100; the ears stand out of it above and the feet below.
use crate::paint::{Canvas, Color, Matrix3x2, Path, Rect, Step, rgb, spin, svg_steps};
use crate::pip::{Look, Pose};
use std::sync::LazyLock;
use windows::Win32::Graphics::Direct2D::ID2D1PathGeometry1;

pub const INK: Color = rgb(0x2a1a14);
/// Where the feet stand, and where the chin is when only the head shows.
pub const GROUND: f32 = 112.0;
const CHIN: f32 = 90.0;
/// The middle of the head, and the tuft it is carried by.
const HEAD: (f32, f32) = (50.0, 62.0);
pub const GRIP: f32 = 30.0;

type Outline = LazyLock<Vec<Step>>;
macro_rules! drawn {
    ($($name:ident = $d:expr;)*) => { $(static $name: Outline = LazyLock::new(|| svg_steps($d));)* };
}
// around the middle of the head
drawn! {
    SKULL = "M0 -27 C10.5 -27 19.4 -23.6 23.8 -15.6 C26.2 -10.6 28.6 -5.4 30.2 .6 C31.6 5.8 31.6 10 30.4 13.6 C31.2 15.4 32.6 16.9 34.4 17.7 C32 19 29.6 19.2 27.9 18.7 C28.6 20.4 29.6 21.8 31 22.8 C27.8 23.6 24.6 23.4 22 22.3 C16 26.8 8 28.6 0 28.6 C-8 28.6 -16 26.8 -22 22.3 C-24.4 23.2 -27 23.5 -29.8 23 C-28.6 21.8 -27.8 20.4 -27.3 18.9 C-29.2 19.3 -31.4 19 -33.4 17.9 C-32 17 -31 15.5 -30.4 13.6 C-31.6 10 -31.6 5.8 -30.2 .6 C-28.6 -5.4 -26.2 -10.6 -23.8 -15.6 C-19.4 -23.6 -10.5 -27 0 -27Z";
    MUZZLE = "M0 5.8 C2.6 3.4 7.4 3 11 5.8 C15.2 9 18.2 13.2 18.6 17.4 C17.4 17.6 16.4 17.5 15.5 17.1 C16.2 19.2 16.2 21.2 15.4 23.4 C10.4 28 5.4 30 0 30 C-5.4 30 -10.4 28 -15 23.6 C-15.8 21.4 -15.9 19.2 -15.4 17.2 C-16.3 17.6 -17.4 17.7 -18.4 17.4 C-18 13.2 -15.2 9 -11 5.8 C-7.4 3 -2.6 3.4 0 5.8Z";
    TUFT = "M-7 -23.5 C-8 -28 -6.6 -31.4 -3.8 -33.2 C-4 -30.8 -3 -29.2 -1.4 -28.6 C-1.4 -32.2 .6 -35.6 4.4 -37 C3.4 -34 3.8 -31.8 5.2 -30.2 C6 -31.2 7.2 -31.9 8.8 -32 C7.6 -29.4 7.4 -26.6 8 -23.6 C3 -21.4 -3 -21.4 -7 -23.5Z";
    NOSE = "M-3.3 -1.7 C-3.1 -3 3.1 -3 3.3 -1.7 C3.4 .2 1.2 2.2 0 2.3 C-1.2 2.2 -3.4 .2 -3.3 -1.7Z";
    BIB = "M-11 83 C-10 89 -8 92 -7.4 96 C-5.6 94.8 -4.2 93.6 -3 93.2 C-2.6 96 -1 98.8 .8 100.4 C1 97.4 2 95.2 3.4 93.8 C4.6 94.6 6 95.8 7.4 96.4 C7.6 92.4 9.8 89 11 83Z";
}

pub fn mix(a: u32, b: u32, k: f32) -> u32 {
    [16, 8, 0].iter().fold(0, |out, s| {
        let (x, y) = (((a >> s) & 255) as f32, ((b >> s) & 255) as f32);
        out << 8 | (x + (y - x) * k + 0.5).floor() as u32
    })
}
fn dull(c: u32, k: f32) -> u32 {
    if k <= 0.0 {
        return c;
    }
    let gray = (((c >> 16) & 255) as f32 * 0.3 + ((c >> 8) & 255) as f32 * 0.59 + (c & 255) as f32 * 0.11).round() as u32;
    mix(c, gray << 16 | gray << 8 | gray, k)
}
fn lerp(a: f32, b: f32, k: f32) -> f32 {
    a + (b - a) * k
}
fn between(a: (f32, f32), b: (f32, f32), k: f32) -> (f32, f32) {
    (lerp(a.0, b.0, k), lerp(a.1, b.1, k))
}

struct Coat {
    fur: u32,
    shade: u32,
    light: u32,
    inner: u32,
    /// the same as the shade where one part lies on another
    deep: u32,
}
impl Coat {
    fn of(look: &Look, gray: f32) -> Coat {
        let [fur, shade, light, inner, _] = look.colors().map(|c| dull(c, gray));
        Coat { fur, shade, light, inner, deep: mix(shade, 0x3a1d18, 0.34) }
    }
}
/// An outline with every point put elsewhere.
fn bent(x: &Canvas, steps: &[Step], to: impl Fn(f32, f32) -> (f32, f32)) -> Option<ID2D1PathGeometry1> {
    x.p.path(true, |p| for s in steps {
        match *s {
            Step::Start(a, b) => { let a = to(a, b); p.start(a.0, a.1) }
            Step::Line(a, b) => { let a = to(a, b); p.line(a.0, a.1) }
            Step::Curve(a, b, c, d, e, f) => { let (a, b, c) = (to(a, b), to(c, d), to(e, f)); p.curve(a.0, a.1, b.0, b.1, c.0, c.1) }
            Step::Close => p.close(),
            Step::Arc(..) => {}
        }
    }).ok()
}
fn line(x: &Canvas, wide: f32, c: Color, draw: impl FnOnce(&Path)) {
    if let Ok(g) = x.p.path(false, draw) {
        x.stroke(&g, wide, true, c);
    }
}
fn filled(x: &Canvas, c: Color, draw: impl FnOnce(&Path)) {
    if let Ok(g) = x.p.path(true, draw) {
        x.shape(&g, c);
    }
}
/// A smooth line through all of these.
fn through(p: &Path, all: &[(f32, f32)]) {
    for i in 0..all.len() - 1 {
        let (a, b, c, d) = (all[i.saturating_sub(1)], all[i], all[i + 1], all[(i + 2).min(all.len() - 1)]);
        p.curve(b.0 + (c.0 - a.0) / 6.0, b.1 + (c.1 - a.1) / 6.0, c.0 - (d.0 - b.0) / 6.0, c.1 - (d.1 - b.1) / 6.0, c.0, c.1);
    }
}

// ---- the ears ----

/// Half as wide as it is there: at the root, in the middle, and where that is. How long, where the root sits beside the middle of the head
/// and above it, the angle at rest, raised and laid back, and how far it bows outward by itself.
struct Ear {
    root: f32,
    wide: f32,
    at: f32,
    long: f32,
    dx: f32,
    dy: f32,
    rest: f32,
    high: f32,
    low: f32,
    bow: f32,
    /// 2 is round, less is pointed
    tip: f32,
}
fn ear_of(kind: &str) -> Ear {
    match kind {
        "round" => Ear { root: 9.5, wide: 12.6, at: 0.5, long: 23.0, dx: 19.0, dy: -17.0, rest: 0.62, high: 0.42, low: 1.15, bow: 0.0, tip: 2.0 },
        "pointed" => Ear { root: 12.6, wide: 11.4, at: 0.16, long: 34.0, dx: 16.0, dy: -14.5, rest: 0.42, high: 0.16, low: 1.3, bow: 0.12, tip: 1.12 },
        "floppy" => Ear { root: 6.0, wide: 10.4, at: 0.68, long: 45.0, dx: 16.5, dy: -20.0, rest: 1.35, high: 0.55, low: 1.6, bow: 1.62, tip: 2.0 },
        _ => Ear { root: 5.6, wide: 8.8, at: 0.56, long: 44.0, dx: 10.0, dy: -20.0, rest: 0.3, high: 0.1, low: 1.62, bow: 0.12, tip: 1.8 },
    }
}
impl Ear {
    fn half(&self, t: f32) -> f32 {
        if t < self.at {
            return lerp(self.root, self.wide, (t / self.at * std::f32::consts::FRAC_PI_2).sin());
        }
        let k = (t - self.at) / (1.0 - self.at);
        self.wide * (1.0 - k.powf(self.tip)).max(0.0).powf(1.0 / self.tip.min(1.8))
    }
}
/// side: -1 or 1. up: raised, bend: the tip folded over, lag: how far the tip trails behind.
#[allow(clippy::too_many_arguments)]
fn ear(x: &Canvas, side: f32, up: f32, bend: f32, lag: f32, face: &Face, kind: &str, c: &Coat) {
    const N: usize = 18;
    /// where it folds: the step, and how far along that is
    const FOLD: usize = 5;
    let along = |i: usize| 1.0 - (1.0 - i as f32 / N as f32).powi(2);
    let hinge = along(FOLD);
    let e = ear_of(kind);
    let (lop, stiff) = (kind == "floppy", kind == "round");
    let a0 = if up > 0.0 { lerp(e.rest, e.high, up) } else { lerp(e.rest, e.low, -up) };
    let bow = e.bow * if lop { 1.0 - 0.25 * up.max(0.0) } else { 1.0 + 3.0 * (-up).max(0.0) };
    // folded: the upper half comes over to the front, gets shorter to the eye, and then hangs down with its back to us
    // one that is laid back is not folded as well
    let fold = if lop || stiff { 0.0 } else { bend.clamp(0.0, 1.15) * (1.0 + up.min(0.0) * 3.0).max(0.0) * 2.55 };
    let over = fold.cos();
    let (rx, ry) = face.at(side * e.dx, e.dy, -0.75);
    let (mut px, mut py, mut spine) = (rx, ry, vec![]);
    for i in 0..=N {
        let t = along(i);
        let mut a = side * (a0 + bow * if lop { (t * 1.5).min(1.0).powf(1.2) } else { t * t }) + lag * t.powf(1.4) + if stiff { bend * side * 0.12 } else { 0.0 };
        if i > 0 {
            let k = if i > FOLD { over } else { 1.0 };
            if k < 0.0 {
                a += side * 0.95 * k * (t - hinge) / (1.0 - hinge); // what hangs down hangs more to the side
            }
            let long = e.long * (t - along(i - 1)) * k;
            px += a.sin() * long;
            py -= a.cos() * long;
        }
        spine.push((px, py, a, e.half(t)));
    }
    let edge = |s: f32, k: f32, off: f32| move |&(cx, cy, a, w): &(f32, f32, f32, f32)| (cx + (s * k + off) * a.cos() * w, cy + (s * k + off) * a.sin() * w);
    // round: how far the end it begins with bulges out, as the crease of a fold does
    let outline = |part: &[(f32, f32, f32, f32)], k: f32, off: f32, round: f32| x.p.path(true, |p| {
        let (l, r): (Vec<_>, Vec<_>) = (part.iter().map(edge(-1.0, k, off)).collect(), part.iter().rev().map(edge(1.0, k, off)).collect());
        p.start(l[0].0, l[0].1);
        through(p, &l);
        p.line(r[0].0, r[0].1);
        through(p, &r);
        if round > 0.0 {
            let (a, (b0, b1), end) = (part[0].2, r[r.len() - 1], l[0]);
            let up = |v: (f32, f32), k: f32| (v.0 + a.sin() * round * k, v.1 - a.cos() * round * k);
            let (u, v) = (up((b0, b1), 1.25), up(end, 1.25));
            p.curve(u.0, u.1, v.0, v.1, end.0, end.1);
        }
        p.close();
    }).ok();
    let flipped = over < 0.0;
    let last = if flipped { FOLD } else { N };
    let whole = &spine[..=last];
    let (from, to) = ((rx, ry), (spine[last].0, spine[last].1));
    let dark = mix(c.fur, c.shade, 0.75);
    let tip = mix(c.fur, c.shade, if flipped { 0.35 } else { 0.9 });
    if let Some(g) = outline(whole, 1.0, 0.0, 0.0) {
        x.shape_along(&g, from, to, &[(0.0, rgb(mix(dark, c.deep, 0.3))), (0.4, rgb(dark)), (1.0, rgb(mix(dark, c.deep, 0.2)))]);
    }
    if let Some(g) = outline(whole, 0.87, -0.13, 0.0) {
        x.shape_along(&g, from, to, &[(0.0, rgb(mix(c.fur, c.deep, 0.22))), (0.25, rgb(c.fur)), (0.76, rgb(c.fur)), (0.86, rgb(tip)), (1.0, rgb(tip))]);
    }
    // the inside, nearer to the middle, so that the outer rim shows its thickness
    let inside = |part: &[(f32, f32, f32, f32)]| {
        if let Some(g) = outline(part, 0.55, -0.12 * side, 0.0) {
            let (a, b) = (part[0], part[part.len() - 1]);
            x.shape_along(&g, (a.0, a.1), (b.0, b.1), &[(0.0, rgb(mix(c.inner, c.deep, 0.6))), (0.34, rgb(mix(c.inner, c.deep, 0.12))), (0.6, rgb(c.inner)), (1.0, rgb(mix(c.inner, c.light, 0.2)))]);
        }
    };
    if lop {
        if up > 0.35 {
            x.faint(((up - 0.35) * 3.0).min(1.0), |_| inside(&spine[2..=N - 4]));
        }
    } else {
        inside(&spine[1..=if flipped { FOLD } else { N - 4 }]);
    }
    if flipped {
        let flap = &spine[FOLD..];
        let (a, b) = (flap[0], flap[flap.len() - 1]);
        x.soft(a.0, a.1 + 5.0, e.wide * 0.9, 6.5, rgb(c.deep).alpha(0.5));
        if let Some(g) = outline(flap, 1.03, 0.0, 4.2) {
            x.shape_along(&g, (a.0, a.1), (b.0, b.1), &[(0.0, rgb(mix(c.fur, c.light, 0.3))), (0.22, rgb(c.fur)), (0.7, rgb(c.fur)), (0.82, rgb(tip)), (1.0, rgb(mix(c.fur, c.shade, 0.9)))]);
        }
    }
}

// ---- the head ----

/// The head as a ball that turns: what is nearer to us moves further.
struct Face {
    x: f32,
    y: f32,
    puff: f32,
}
impl Face {
    /// out: how far it stands off the ball. The nose does, the ears sit behind its middle.
    fn at(&self, x: f32, y: f32, out: f32) -> (f32, f32) {
        let z = (1.0 - (x / 34.0).powi(2) - (y / 31.0).powi(2)).max(0.0).sqrt() + out;
        let low = ((y + 2.0) / 14.0).clamp(0.0, 1.0);
        (HEAD.0 + x * (1.0 + self.puff * 0.09 * low) + self.x * 8.0 * z, HEAD.1 + y + self.y * 5.5 * z)
    }
}
fn eye(x: &Canvas, side: f32, p: &Pose, face: &Face, c: &Coat) {
    // narrower on the side that turns away
    let away = (side * p.turn_x).max(0.0);
    let (rx, ry) = (5.3 * (1.0 - 0.26 * away) * (1.0 + 0.12 * p.wide), 6.7 * (1.0 + 0.14 * p.wide));
    let at = face.at(side * 15.6, -0.5, 0.0);
    let (ex, ey) = (at.0 + p.look_x * 1.7, at.1 + p.look_y * 1.4);
    let lid = p.lid.clamp(0.0, 1.0) * (1.0 - (p.wink * side).clamp(0.0, 1.0));
    let ring = 0.45 + 0.55 * lid.min(1.0 - 0.5 * p.glad.clamp(0.0, 1.0));
    x.oval(at.0 + side * 0.5, at.1 - 0.3 + (1.0 - ring) * 4.0, rx + 2.2, (ry + 2.0) * ring, rgb(mix(c.fur, c.light, 0.42)));
    let (up, down) = (lerp(-0.9, 1.0, lid), 1.0 - 1.72 * p.glad.clamp(0.0, 1.0));
    let sad = p.brow * 0.42; // above 0 the inner corner comes down, below 0 the outer one
    let (inner, outer) = (up - sad.max(0.0), up - (-sad).max(0.0));
    let (left, right) = if side < 0.0 { (outer, inner) } else { (inner, outer) };
    let h = ry * 1.333;
    let top = |p: &Path| {
        p.start(ex - rx, ey);
        p.curve(ex - rx, ey - h * left, ex + rx, ey - h * right, ex + rx, ey);
    };
    let open = lid > 0.12 && p.glad < 0.75;
    if open {
        let whole = x.p.path(true, |p| {
            top(p);
            p.curve(ex + rx, ey + h * down, ex - rx, ey + h * down, ex - rx, ey);
            p.close();
        });
        if let Ok(g) = whole {
            x.shape(&g, INK);
            x.clip_path(&g, |x| {
                x.soft(ex - p.look_x, ey + ry * 0.62, rx * 1.05, ry * 0.62, rgb(0x8a4c2a).alpha(0.6));
                let (gx, gy) = (ex - 1.5 - p.look_x * 0.5, ey - ry * 0.36 - p.look_y * 0.4);
                x.oval(gx, gy, 1.95, 2.25, rgb(0xffffff));
                x.oval(ex + rx * 0.42, ey + ry * 0.42, 0.95, 0.95, rgb(0xffffff).alpha(0.75));
            });
        }
    }
    line(x, if open { 1.5 } else { 2.5 }, INK, top);
    if p.brow.abs() > 0.06 {
        let b = face.at(side * 14.6, -12.6 - p.wide * 1.6, 0.05);
        x.faint((p.brow.abs() * 1.6).min(1.0), |x| line(x, 2.0, rgb(c.deep), |k| {
            k.start(b.0 - side * 3.6, b.1 + p.brow * 1.9);
            k.quad(b.0, b.1 - 1.4, b.0 + side * 3.6, b.1 - p.brow * 1.5);
        }));
    }
}
fn dizzy(x: &Canvas, side: f32, p: &Pose, face: &Face) {
    let (at, turn) = (face.at(side * 15.6, -0.5, 0.0), p.spin * side);
    line(x, 1.5, INK, |k| {
        let on = |i: f32| { let a = turn + i * 0.75; (at.0 + a.cos() * (0.6 + i * 0.36), at.1 + a.sin() * (0.6 + i * 0.4)) };
        let all: Vec<_> = (0..16).map(|i| on(i as f32)).collect();
        k.start(all[0].0, all[0].1);
        through(k, &all);
    });
}
fn mouth(x: &Canvas, p: &Pose, face: &Face, c: &Coat) {
    let (nx, ny) = face.at(0.0, 7.4, 0.28);
    let ny = ny - p.nose * 0.9;
    let (sx, turn) = (1.0 - 0.1 * p.turn_x.abs(), p.turn_x * 0.7);
    let (my, corner) = (ny + 5.2 + p.open * 0.5, p.smile * 1.5);
    if p.open > 0.05 {
        let (w, deep) = (3.3 + 1.1 * p.open.min(1.0), 7.6 * p.open);
        let hole = x.p.path(true, |k| {
            k.start(nx - w, my + 0.9);
            k.quad(nx, my - 0.6, nx + w, my + 0.9);
            k.curve(nx + w * 0.95, my + 1.0 + deep * 1.25, nx - w * 0.95, my + 1.0 + deep * 1.25, nx - w, my + 0.9);
            k.close();
        });
        if let Ok(g) = hole {
            x.shape(&g, rgb(0x6b2024));
            x.clip_path(&g, |x| {
                x.oval(nx + turn, my + 1.6 + deep, w * 0.8, deep * 0.5, rgb(0xe98078));
                x.fill(Rect::new(nx - 1.7, my - 1.0, 3.4, 3.3), 0.8, rgb(0xfffaf0)); // the two teeth
            });
            line(x, 0.5, rgb(0xd9c3ae), |k| { k.start(nx, my); k.line(nx, my + 2.2) });
        }
    }
    line(x, 1.5, INK, |k| {
        k.start(nx + turn * 0.3, ny + 1.8);
        k.line(nx + turn * 0.4, my);
    });
    line(x, 1.7, INK, |k| {
        k.start(nx - 5.4 * sx + turn, my + 0.5 - corner);
        k.curve(nx - 4.2 * sx, my + 2.9 - corner * 0.2, nx - 1.0, my + 2.5, nx + turn * 0.4, my);
        k.curve(nx + 1.0, my + 2.5, nx + 4.2 * sx, my + 2.9 - corner * 0.2, nx + 5.4 * sx + turn, my + 0.3 - corner);
    });
    let wide = 1.0 + p.nose * 0.12;
    if let Some(g) = bent(x, &NOSE, |a, b| (nx + a * sx * wide, ny + b * (1.0 - p.nose * 0.1))) {
        x.shape(&g, rgb(mix(c.inner, 0x3a1410, 0.42)));
        x.soft(nx - 0.7, ny - 1.4, 1.9, 1.0, rgb(0xffffff).alpha(0.55));
    }
}

// ---- the body ----

fn body(x: &Canvas, p: &Pose, look: &Look, c: &Coat) {
    let h = p.hang.clamp(0.0, 1.0);
    let q = |a: (f32, f32), b: (f32, f32)| between(a, b, h);
    let sway = p.legs; // the legs trail a little more than the rest
    // the tail peeks out on one side only
    let t = q((69.5, 103.0), (63.0, 117.0));
    x.oval(t.0, t.1, 6.8, 6.4, rgb(mix(c.light, c.shade, 0.42)));
    x.oval(t.0 + 0.8, t.1 - 1.0, 5.0, 4.6, rgb(c.light));
    let foot = |x: &Canvas, s: f32| {
        let kick = p.kick * s;
        let hip = q((50.0 + s * 12.0, 106.0), (50.0 + s * 7.5, 117.0));
        let stamp = p.stamp * if s > 0.0 { 1.0 } else { 0.0 };
        let f = q((50.0 + s * 12.6, 109.3 - stamp * 2.6), (50.0 + s * 8.6 - sway * 7.0 + kick * 1.5, 132.0 - kick.abs() * 1.5 - s * kick * 2.0));
        if h > 0.02 {
            line(x, 8.6, rgb(mix(c.fur, c.shade, 0.55)), |k| { k.start(hip.0, hip.1); k.quad(lerp(hip.0, f.0, 0.4) + s * 1.6, lerp(hip.1, f.1, 0.6), f.0, f.1) });
        }
        let turn = lerp(s * 4.0 - stamp * 24.0, s * 62.0 + sway * 26.0 + kick * 20.0, h);
        x.with(spin(turn, 0.0, 0.0) * Matrix3x2::translation(f.0, f.1), |x| {
            x.oval(0.0, 0.6, 9.4, 4.7, rgb(c.shade));
            x.oval(0.0, 0.0, 9.2, 4.3, rgb(mix(c.fur, c.light, 0.16)));
            for i in [0.0, 1.0] {
                let tx = s * (4.4 + i * 2.3);
                line(x, 0.95, rgb(c.deep).alpha(0.75), |k| { k.start(tx, -0.6 + i * 0.2); k.quad(tx + s * 0.7, 0.9, tx + s * 0.3, 2.4) });
            }
        });
    };
    let trunk = x.p.path(true, |k| {
        let m = |a: (f32, f32), b: (f32, f32), s: f32| { let v = q(a, b); (50.0 + s * v.0, v.1) };
        k.start(50.0, 78.0);
        let side = [((12.0, 80.0), (10.0, 80.0)), ((16.0, 89.0), (13.0, 89.0)), ((22.0, 96.0), (13.6, 104.0)), ((22.0, 104.0), (14.8, 113.0)), ((22.0, 110.5), (15.6, 121.0)), ((15.0, 111.8), (9.0, 125.0)), ((0.0, 111.8), (0.0, 125.0))];
        let r: Vec<_> = side.iter().map(|s| m(s.0, s.1, 1.0)).collect();
        let l: Vec<_> = side.iter().map(|s| m(s.0, s.1, -1.0)).collect();
        k.line(r[0].0, r[0].1);
        k.curve(r[1].0, r[1].1, r[2].0, r[2].1, r[3].0, r[3].1);
        k.curve(r[4].0, r[4].1, r[5].0, r[5].1, r[6].0, r[6].1);
        k.curve(l[5].0, l[5].1, l[4].0, l[4].1, l[3].0, l[3].1);
        k.curve(l[2].0, l[2].1, l[1].0, l[1].1, l[0].0, l[0].1);
        k.close();
    });
    if h > 0.4 {
        foot(x, -1.0);
        foot(x, 1.0);
    }
    if let Ok(g) = trunk {
        let low = lerp(112.0, 125.0, h);
        x.shape_down(&g, &[(82.0, rgb(mix(c.fur, c.deep, 0.42))), (92.0, rgb(c.fur)), (low - 6.0, rgb(c.fur)), (low, rgb(c.shade))]);
        x.clip_path(&g, |x| {
            let b = q((50.0, 101.0), (50.0, 109.0));
            x.soft(b.0, b.1, 13.0, lerp(13.0, 19.0, h), rgb(c.light).alpha(0.95));
        });
        // the thighs of one that sits
        x.faint(1.0 - h, |x| for s in [-1.0, 1.0] {
            line(x, 1.3, rgb(c.deep).alpha(0.5), |k| { k.start(50.0 + s * 13.0, 99.0); k.curve(50.0 + s * 8.5, 100.5, 50.0 + s * 7.6, 105.0, 50.0 + s * 9.6, 108.0) });
        });
    }
    if let Some(g) = bent(x, &BIB, |a, b| (50.0 + a, b)) {
        x.shape(&g, rgb(c.light));
    }
    if h <= 0.4 {
        foot(x, -1.0);
        foot(x, 1.0);
    }
    for (s, up) in [(-1.0, p.arm_l), (1.0, p.arm_r)] {
        if up < 0.5 {
            let from = q((50.0 + s * 8.6, 91.0), (50.0 + s * 10.0, 89.0));
            let tap = if s < 0.0 { p.tap_l } else { p.tap_r };
            let to = q((50.0 + s * 5.4, 106.4 - tap * 5.0), (50.0 + s * 16.5 - sway * 5.0 - p.kick * s * 2.0, 104.5 + p.kick * 2.5));
            x.faint(1.0 - up.max(0.0) * 2.0, |x| arm(x, from, to, s, c));
        }
    }
    if look.wear == "bow" {
        ribbon(x);
    }
}
fn arms(p: &Pose) -> [(f32, f32, (f32, f32)); 2] {
    [(-1.0, p.arm_l, (p.arm_lx, p.arm_ly)), (1.0, p.arm_r, (p.arm_rx, p.arm_ry))]
}
/// A paw beside the head: its arm goes behind it.
fn beside(to: (f32, f32)) -> bool {
    to.0.abs() > 24.0
}
fn reach(face: &Face, side: f32, up: f32, to: (f32, f32)) -> ((f32, f32), (f32, f32)) {
    ((50.0 + side * 15.0, 92.0), between((50.0 + side * 13.0, 98.0), face.at(to.0, to.1, 0.1), up.clamp(0.0, 1.1)))
}
fn arm(x: &Canvas, from: (f32, f32), to: (f32, f32), side: f32, c: &Coat) {
    let mid = ((from.0 + to.0) / 2.0 + side * 1.8, (from.1 + to.1) / 2.0);
    let draw = |k: &Path| { k.start(from.0, from.1); k.quad(mid.0, mid.1, to.0, to.1) };
    line(x, 8.2, rgb(c.shade), draw);
    line(x, 6.8, rgb(mix(c.fur, c.light, 0.1)), draw);
    paw(x, to, c);
}
fn paw(x: &Canvas, to: (f32, f32), c: &Coat) {
    x.oval(to.0 + 0.4, to.1 + 0.6, 4.9, 4.6, rgb(mix(c.fur, c.shade, 0.8)));
    x.oval(to.0, to.1, 4.5, 4.2, rgb(mix(c.fur, c.light, 0.36)));
    for i in [-1.0, 1.0] {
        line(x, 0.85, rgb(c.deep).alpha(0.7), |k| { k.start(to.0 + i * 1.4, to.1 + 0.8); k.line(to.0 + i * 1.5, to.1 + 3.0) });
    }
}
fn ribbon(x: &Canvas) {
    for s in [-1.0, 1.0] {
        filled(x, rgb(0xb8402d), |p| {
            p.start(50.0 + s * 1.0, 90.0);
            p.curve(50.0 + s * 4.0, 94.0, 50.0 + s * 6.0, 98.0, 50.0 + s * 9.6, 100.4);
            p.curve(50.0 + s * 7.4, 100.6, 50.0 + s * 4.6, 100.8, 50.0 + s * 3.4, 101.8);
            p.curve(50.0 + s * 2.4, 98.0, 50.0 + s * 1.0, 94.0, 50.0, 91.0);
            p.close();
        });
        let side = x.p.path(true, |p| {
            p.start(50.0, 89.6);
            p.curve(50.0 + s * 5.0, 83.0, 50.0 + s * 12.0, 80.6, 50.0 + s * 15.4, 83.4);
            p.curve(50.0 + s * 17.0, 87.0, 50.0 + s * 17.0, 92.6, 50.0 + s * 15.0, 96.2);
            p.curve(50.0 + s * 10.8, 97.6, 50.0 + s * 4.6, 94.8, 50.0, 90.4);
            p.close();
        });
        if let Ok(g) = side {
            x.shape_down(&g, &[(82.0, rgb(0xe9705a)), (90.0, rgb(0xd9543d)), (97.0, rgb(0xb8402d))]);
        }
        line(x, 1.0, rgb(0x9c3323).alpha(0.8), |k| { k.start(50.0 + s * 3.6, 89.6); k.quad(50.0 + s * 7.0, 87.4, 50.0 + s * 10.0, 87.6) });
    }
    x.fill(Rect::new(46.4, 86.4, 7.2, 7.6), 3.0, rgb(0xc94a35));
    x.soft(49.2, 88.4, 2.6, 1.8, rgb(0xffc9b8).alpha(0.7));
}
fn wear(x: &Canvas, kind: &str, face: &Face) {
    match kind {
        "headphones" => {
            for s in [-1.0, 1.0] {
                let (cx, cy) = face.at(s * 31.0, 1.5, 0.0);
                x.fill(Rect::new(cx - 5.4 + s * 1.2, cy - 10.6, 10.8, 21.8), 5.2, rgb(0x2b323d));
                x.fill(Rect::new(cx - 3.4 + s * 3.4, cy - 8.6, 7.4, 17.8), 3.7, rgb(0x465062));
                x.fill(Rect::new(cx - 1.3 + s * 5.0, cy - 5.4, 2.6, 11.0), 1.3, rgb(0xef7d5a));
                x.soft(cx + s * 3.0, cy - 6.0, 3.0, 3.2, rgb(0xffffff).alpha(0.28));
            }
        }
        "beanie" => {
            let at = |a: f32, b: f32| face.at(a, b, 0.0);
            let cap = x.p.path(true, |p| {
                let (a, b, c, d) = (at(-24.0, -9.0), at(-24.0, -38.0), at(20.0, -42.0), at(24.0, -9.0));
                p.start(a.0, a.1);
                p.curve(b.0, b.1, c.0, c.1, d.0, d.1);
                p.close();
            });
            if let Ok(g) = cap {
                x.shape_down(&g, &[(28.0, rgb(0xe0694f)), (42.0, rgb(0xc8503a)), (54.0, rgb(0xa93d2a))]);
                x.clip_path(&g, |x| for i in -3..=3 {
                    let (a, b) = (at(i as f32 * 7.0, -9.0), at(i as f32 * 3.6, -34.0));
                    line(x, 1.1, rgb(0x8f3020).alpha(0.38), |k| { k.start(a.0, a.1); k.quad(a.0 + i as f32 * 0.5, (a.1 + b.1) / 2.0, b.0, b.1) });
                });
            }
            let (a, m, d) = (at(-24.5, -11.4), at(0.0, -13.4), at(24.5, -11.4));
            let band = |k: &Path| { k.start(a.0, a.1); k.quad(m.0, m.1 - 0.6, d.0, d.1) };
            line(x, 9.0, rgb(0x8f3020), |k| { k.start(a.0, a.1 + 0.8); k.quad(m.0, m.1 + 0.2, d.0, d.1 + 0.8) });
            line(x, 8.0, rgb(0xb5432f), band);
            for i in -4..=4 {
                let v = at(i as f32 * 5.6, -12.6 + (i * i) as f32 * 0.07);
                line(x, 1.0, rgb(0x8f3020).alpha(0.6), |k| { k.start(v.0, v.1 - 2.6); k.line(v.0, v.1 + 2.8) });
            }
            let top = at(-1.0, -33.5);
            x.oval(top.0, top.1, 5.2, 4.8, rgb(0xe9d9c6));
            x.soft(top.0 - 1.0, top.1 - 1.4, 3.6, 3.0, rgb(0xffffff).alpha(0.8));
        }
        _ => {}
    }
}

// ---- all of it ----

fn head(x: &Canvas, p: &Pose, look: &Look, c: &Coat) {
    let face = Face { x: p.turn_x, y: p.turn_y, puff: p.puff };
    let lop = look.ears == "floppy";
    let ears = |x: &Canvas| {
        ear(x, -1.0, p.ear_l, p.bend_l, p.lag, &face, &look.ears, c);
        ear(x, 1.0, p.ear_r, p.bend_r, p.lag, &face, &look.ears, c);
    };
    if !lop {
        ears(x);
    }
    for (s, up, to) in arms(p) {
        if up > 0.02 && beside(to) {
            let (from, at) = reach(&face, s, up, to);
            arm(x, (from.0 + s * 4.0, from.1 - 6.0), at, s, c);
        }
    }
    if look.wear == "headphones" {
        let (a, b) = (face.at(-31.0, 0.0, 0.0), face.at(31.0, 0.0, 0.0));
        for (wide, color) in [(5.6, 0x2b323d), (2.6, 0x4a5568)] {
            line(x, wide, rgb(color), |k| { k.start(a.0, a.1); k.curve(a.0 - 1.0, a.1 - 42.0, b.0 + 1.0, b.1 - 42.0, b.0, b.1) });
        }
    }
    let tuft = |x: &Canvas| if look.wear != "beanie" {
        // the tuft is what it is carried by
        let g = bent(x, &TUFT, |a, b| { let v = face.at(a, b.max(-29.0), 0.0); let up = ((-24.0 - b) / 13.0).clamp(0.0, 1.0); (v.0 + p.lag * 5.0 * up * (1.0 - p.hang), v.1 + (b + 29.0).min(0.0) - p.hang.max(0.0) * 5.0 * up) });
        if let Some(g) = g {
            x.shape_down(&g, &[(24.0, rgb(mix(c.fur, c.light, 0.3))), (38.0, rgb(mix(c.fur, c.light, 0.14)))]);
        }
    };
    if let Some(skull) = bent(x, &SKULL, |a, b| face.at(a, b, 0.0)) {
        x.shape(&skull, rgb(mix(c.fur, c.shade, 0.75)));
        x.clip_path(&skull, |x| {
            // the light comes from the upper left
            if let Some(lit) = bent(x, &SKULL, |a, b| { let v = face.at(a * 0.985, b * 0.965, 0.0); (v.0 - 1.9, v.1 - 2.3) }) {
                x.shape_down(&lit, &[(33.0, rgb(mix(c.fur, c.light, 0.2))), (50.0, rgb(c.fur)), (90.0, rgb(c.fur))]);
            }
            if let Some(g) = bent(x, &MUZZLE, |a, b| face.at(a, b - p.nose * 0.3, 0.14)) {
                x.shape_down(&g, &[(66.0, rgb(c.light)), (80.0, rgb(c.light)), (92.0, rgb(mix(c.light, c.shade, 0.34)))]);
            }
            for s in [-1.0, 1.0] {
                let b = face.at(s * 22.0, 9.6, 0.0);
                x.oval(b.0, b.1, 4.8, 3.0, rgb(mix(c.inner, 0xff6a50, 0.35)).alpha(0.42 + 0.25 * p.glad.clamp(0.0, 1.0)));
                if !lop && look.wear != "beanie" {
                    let e = ear_of(&look.ears);
                    let r = face.at(s * e.dx, e.dy - 3.0, 0.0);
                    x.soft(r.0, r.1, e.root.min(8.0) * 1.4, 4.6, rgb(c.deep).alpha(0.42));
                }
            }
        });
    }
    tuft(x);
    for s in [-1.0, 1.0] {
        if p.dizzy > 0.5 { dizzy(x, s, p, &face) } else { eye(x, s, p, &face, c) }
    }
    if p.specs > 0.03 {
        glasses(x, p, &face);
    }
    mouth(x, p, &face, c);
    if lop {
        ears(x);
    }
    wear(x, &look.wear, &face);
    if p.carrot > 0.03 {
        carrot(x, face.at(1.0, 17.0, 0.3), p.carrot.min(1.0));
    }
    for (s, up, to) in arms(p) {
        if up > 0.02 {
            let (from, at) = reach(&face, s, up, to);
            if beside(to) { paw(x, at, c) } else { arm(x, from, at, s, c) }
        }
    }
    if p.fly > 0.03 {
        butterfly(x, face.at(p.fly_x, p.fly_y, 0.2), p.flap, p.fly.min(1.0));
    }
}
/// long: how much of it is left.
fn carrot(x: &Canvas, at: (f32, f32), long: f32) {
    x.with(Matrix3x2::scale(1.0, 1.0) * spin(-34.0, 0.0, 0.0) * Matrix3x2::translation(at.0, at.1), |x| {
        let end = 4.0 + 13.0 * long;
        for (i, turn) in [-0.5f32, 0.0, 0.5].into_iter().enumerate() {
            line(x, 2.4, rgb([0x5f9a4c, 0x7ab85f, 0x6aa854][i]), |k| { k.start(end - 1.0, 0.0); k.quad(end + 3.0, turn * 2.0, end + 6.6 - turn.abs() * 2.0, turn * 9.0) });
        }
        let g = x.p.path(true, |k| {
            k.start(-1.0, -2.0);
            k.curve(3.0, -3.6, end - 2.0, -4.6, end, -2.6);
            k.curve(end + 1.6, -1.0, end + 1.6, 1.4, end, 2.8);
            k.curve(end - 2.0, 4.4, 3.0, 3.2, -1.0, 1.8);
            k.quad(-2.0, 0.0, -1.0, -2.0);
            k.close();
        });
        if let Ok(g) = g {
            x.shape_down(&g, &[(-4.0, rgb(0xff9a4a)), (0.5, rgb(0xf5822f)), (4.0, rgb(0xcf5f1d))]);
            for i in 0..(long * 3.0).ceil() as i32 {
                let cx = 4.0 + i as f32 * 3.8;
                line(x, 0.8, rgb(0xb9501a).alpha(0.7), |k| { k.start(cx, -2.8); k.quad(cx + 0.8, -1.6, cx + 0.4, -0.4) });
            }
        }
    });
}
fn butterfly(x: &Canvas, at: (f32, f32), flap: f32, there: f32) {
    let open = 0.25 + 0.75 * flap.abs();
    x.faint(there, |x| x.with(spin(-14.0, 0.0, 0.0) * Matrix3x2::translation(at.0, at.1), |x| {
        for s in [-1.0, 1.0] {
            let w = |v: f32| s * v * open;
            filled(x, rgb(0x5a7fd6), |k| { k.start(0.0, 0.0); k.curve(w(1.0), -4.0, w(6.0), -7.4, w(7.0), -4.2); k.curve(w(7.4), -1.6, w(4.0), 0.4, 0.0, 0.6); k.close() });
            filled(x, rgb(0x84a5ee), |k| { k.start(0.0, 0.2); k.curve(w(3.0), 0.2, w(5.4), 1.6, w(4.8), 3.8); k.curve(w(3.8), 5.4, w(1.2), 3.8, 0.0, 1.0); k.close() });
        }
        line(x, 1.2, INK, |k| { k.start(0.0, -2.0); k.line(0.0, 2.6) });
    }));
}
/// Glasses for reading, which slide down from the forehead.
fn glasses(x: &Canvas, p: &Pose, face: &Face) {
    let up = (1.0 - p.specs.min(1.0)) * -13.0;
    let at = [-1.0, 1.0].map(|s: f32| (face.at(s * 15.2, 0.6 + up, 0.12), 8.6 * (1.0 - 0.2 * (s * p.turn_x).max(0.0))));
    x.faint((p.specs * 1.5).min(1.0), |x| {
        for ((cx, cy), rx) in at {
            x.oval(cx, cy, rx, 8.4, rgb(0xffffff).alpha(0.14));
            line(x, 1.7, rgb(0x3b2c4a), |k| { k.start(cx - rx, cy); k.arc(rx, 8.4, 0.0, false, true, cx + rx, cy); k.arc(rx, 8.4, 0.0, false, true, cx - rx, cy) });
            line(x, 1.1, rgb(0xffffff).alpha(0.75), |k| { k.start(cx - rx * 0.55, cy - 3.6); k.quad(cx - rx * 0.35, cy - 5.4, cx - rx * 0.02, cy - 5.9) });
        }
        let (a, b) = (at[0], at[1]);
        line(x, 1.6, rgb(0x3b2c4a), |k| { k.start(a.0.0 + a.1, a.0.1 - 0.6); k.quad((a.0.0 + b.0.0) / 2.0, a.0.1 - 2.8, b.0.0 - b.1, b.0.1 - 0.6) });
    });
}

/// The hole it hops into: the dark of it, and its rim. open: 0 to 1.
fn hole(x: &Canvas, open: f32) -> (f32, f32) {
    let (rx, ry) = (29.0 * open, 8.2 * open);
    x.soft(50.0, GROUND + 0.6, rx * 1.3, ry * 1.6, rgb(0x0e0905).alpha(0.4));
    x.oval(50.0, GROUND, rx + 1.3, ry + 1.1, rgb(0x6d4c39));
    let dark = x.p.path(true, |p| {
        p.start(50.0 - rx, GROUND);
        p.arc(rx, ry, 0.0, false, true, 50.0 + rx, GROUND);
        p.arc(rx, ry, 0.0, false, true, 50.0 - rx, GROUND);
        p.close();
    });
    if let Ok(g) = dark {
        x.shape_down(&g, &[(GROUND - ry, rgb(0x3b271c)), (GROUND, rgb(0x1a100b)), (GROUND + ry, rgb(0x120a07))]);
    }
    (rx, ry)
}

/// The paws on the edge of the bar. They are drawn in front of it, the rest behind it.
pub fn draw_paws(x: &Canvas, size: f32, p: &Pose, look: &Look, edge: f32) {
    let all = p.paws * (1.0 - p.sink * 1.4).max(0.0);
    let c = Coat::of(look, p.gray);
    x.with(Matrix3x2::scale(size / 100.0, size / 100.0), |x| for (s, arm, tap) in [(-1.0, p.arm_l, p.tap_l), (1.0, p.arm_r, p.tap_r)] {
        let on = all * (1.0 - arm).max(0.0);
        if on <= 0.02 {
            continue;
        }
        let (cx, cy) = (50.0 + s * 20.5 + p.turn_x * 1.4, edge + 8.0 - on * 7.6 - p.lift.max(0.0) * 0.4 - tap * 5.5);
        x.faint((on * 1.4).min(1.0), |x| x.with(spin(s * 6.0 - tap * s * 12.0, 0.0, 0.0) * Matrix3x2::translation(cx, cy), |x| {
            x.oval(0.0, 1.5 + tap * 4.0, 7.3, 5.4, rgb(0x0e0905).alpha(0.35));
            x.oval(0.0, 0.7, 7.0, 5.3, rgb(c.shade));
            x.oval(0.0, 0.0, 6.8, 4.9, rgb(mix(c.fur, c.light, 0.24)));
            for i in [-1.0, 1.0] {
                line(x, 1.0, rgb(c.deep).alpha(0.8), |k| { k.start(i * 2.1, 0.6); k.quad(i * 2.5, 2.4, i * 2.2, 4.0) });
            }
        }));
    });
}

/// edge: where the bar begins, for one that comes up from behind it.
pub fn draw_pip(x: &Canvas, size: f32, p: &Pose, look: &Look, edge: f32) {
    let c = Coat::of(look, p.gray);
    let (k, hang) = (size / 100.0, p.hang.clamp(0.0, 1.0));
    // it is squeezed towards the feet, or towards the hand that holds it
    let foot = lerp(lerp(CHIN, GROUND, p.body.clamp(0.0, 1.0)), GRIP, hang);
    let whole = Matrix3x2::translation(-50.0, -foot) * Matrix3x2::scale(1.0 + p.squash * 0.55, 1.0 - p.squash) * spin(p.sway, 0.0, 0.0) * Matrix3x2::translation(50.0, foot - p.lift + p.sink * 118.0);
    let draw = |x: &Canvas| x.with(whole, |x| {
        if p.body > 0.02 {
            // folded away behind the head while the bar is open
            x.with(Matrix3x2::translation(-50.0, -84.0) * Matrix3x2::scale(p.body, p.body) * Matrix3x2::translation(50.0, 84.0), |x| body(x, p, look, &c));
        }
        x.with(spin(p.tilt, 50.0, 84.0), |x| head(x, p, look, &c));
    });
    x.with(Matrix3x2::scale(k, k), |x| {
        if p.hole > 0.01 {
            let (rx, ry) = hole(x, p.hole);
            let clip = x.p.path(true, |k| {
                k.start(-100.0, -100.0);
                k.line(200.0, -100.0);
                k.line(200.0, GROUND);
                k.line(50.0 + rx, GROUND);
                k.arc(rx, ry, 0.0, false, true, 50.0 - rx, GROUND);
                k.line(-100.0, GROUND);
                k.close();
            });
            // on its feet beside the hole nothing of it is hidden
            match clip {
                Ok(g) if p.sink > 0.02 => x.clip_path(&g, draw),
                _ => draw(x),
            }
        } else if p.sink > 0.01 {
            // behind the bar, or below a hole that has just closed
            x.cut(Rect::new(-100.0, -100.0, 300.0, 100.0 + if p.body < 0.5 { edge + 2.0 } else { GROUND }), draw);
        } else {
            draw(x);
        }
    });
}
