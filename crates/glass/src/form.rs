//! The one shape: every form it takes, and how one turns into another. The numbers, easings and colors are those of docs/look/dive-loop.html,
//! and tests/form.rs compares them with that page point by point.
//!
//! A form is made of strokes with the same number of points each, so that any form can turn into any other. Lengths are in units of that page;
//! `k` says how many pixels one of them is.
use std::f64::consts::{PI, TAU};
use std::sync::Arc;

use crate::sketch::Spot;

/// strokes of a form, unless it needs more, and points of a stroke
pub const K: usize = 9;
pub const P: usize = 28;
pub const ORANGE: [f64; 3] = [255.0, 84.0, 38.0];
pub const YELLOW: [f64; 3] = [255.0, 206.0, 46.0];

pub fn mix(a: f64, b: f64, k: f64) -> f64 { a + (b - a) * k }
pub fn io(x: f64) -> f64 { if x < 0.5 { 4.0 * x * x * x } else { 1.0 - (2.0 - 2.0 * x).powi(3) / 2.0 } }
pub fn out(x: f64) -> f64 { 1.0 - (1.0 - x).powi(4) }
pub fn sine(x: f64) -> f64 { (1.0 - (PI * x).cos()) / 2.0 }
/// How far along something is that begins at `a` and takes `d` seconds.
pub fn span(t: f64, a: f64, d: f64, ease: fn(f64) -> f64) -> f64 {
    ease(if d <= 0.0 { (t >= a) as u8 as f64 } else { ((t - a) / d).clamp(0.0, 1.0) })
}
/// From one direction to another, the short way round.
fn turn(a: f64, b: f64, k: f64) -> f64 { a + (b - a).sin().atan2((b - a).cos()) * k }

pub type Stroke = [Spot; P];
#[derive(Clone, Debug, PartialEq)]
pub struct Form {
    pub s: Vec<Stroke>,
    pub w: f64,
    /// 1: the strokes are the edge of something solid
    pub fill: f64,
    pub c: [f64; 3],
    /// how solid each stroke is
    pub a: Vec<f64>,
}
impl Form {
    fn new(s: Vec<Stroke>, w: f64) -> Self {
        let a = vec![1.0; s.len()];
        Self { s, w, fill: 0.0, c: ORANGE, a }
    }
    /// The room it takes: left, top, right, bottom.
    pub fn bounds(&self) -> (f64, f64, f64, f64) {
        let e = self.w / 2.0;
        let b = self.s.iter().flatten().fold((f64::MAX, f64::MAX, f64::MIN, f64::MIN), |b, p| (b.0.min(p.0), b.1.min(p.1), b.2.max(p.0), b.3.max(p.1)));
        (b.0 - e, b.1 - e, b.2 + e, b.3 + e)
    }
    /// What is within it wherever one looks, for a line that runs around something. Its rounded corners do not count.
    pub fn inside(&self) -> (f64, f64, f64, f64) {
        let (b, e) = (self.bounds(), self.w / 2.0);
        let wide = (b.2 - b.0) / 8.0;
        let (mut top, mut foot) = (b.1, b.3);
        for i in 1..=7 {
            let x = b.0 + wide * i as f64;
            let (t, f) = self.s.iter().flatten().filter(|p| (p.0 - x).abs() < wide / 2.0).fold((f64::MAX, f64::MIN), |y, p| (y.0.min(p.1), y.1.max(p.1)));
            if t < f { (top, foot) = (top.max(t + e), foot.min(f - e)) } else { return (x, b.1, x, b.1) }
        }
        (b.0 + e, top, b.2 - e, foot)
    }
}

/// A line through points, walked at an even pace.
pub struct Along { points: Vec<Spot>, long: Vec<f64> }
impl Along {
    pub fn new(points: &[Spot], closed: bool) -> Self {
        let mut points = points.to_vec();
        if closed && let Some(p) = points.first().copied() { points.push(p) }
        if points.is_empty() { points.push((0.0, 0.0)) }
        let mut long = vec![0.0];
        for w in points.windows(2) { long.push(long[long.len() - 1] + (w[1].0 - w[0].0).hypot(w[1].1 - w[0].1)) }
        Self { points, long }
    }
    /// How many strokes it takes to draw all its corners.
    fn wants(&self) -> usize { (self.points.len() / 10).clamp(1, 3) }
    pub fn length(&self) -> f64 { self.long[self.long.len() - 1] }
    pub fn at(&self, u: f64) -> Spot {
        if self.points.len() < 2 { return self.points[0] }
        let d = u.clamp(0.0, 1.0) * self.length();
        let mut i = 1;
        while i < self.points.len() - 1 && self.long[i] < d { i += 1 }
        let far = self.long[i] - self.long[i - 1];
        let k = (d - self.long[i - 1]) / if far == 0.0 { 1.0 } else { far };
        (mix(self.points[i - 1].0, self.points[i].0, k), mix(self.points[i - 1].1, self.points[i].1, k))
    }
}
pub fn stroke(f: impl Fn(f64) -> Spot, a: f64, b: f64) -> Stroke { std::array::from_fn(|i| f(mix(a, b, i as f64 / (P - 1) as f64))) }
/// One line in n strokes that touch.
pub fn cut(f: impl Fn(f64) -> Spot, n: usize) -> Vec<Stroke> { (0..n).map(|i| stroke(&f, i as f64 / n as f64, (i + 1) as f64 / n as f64)).collect() }
pub fn seg(a: Spot, b: Spot) -> Stroke { stroke(|u| (mix(a.0, b.0, u), mix(a.1, b.1, u)), 0.0, 1.0) }
/// Any lines in exactly n strokes. The longest ones are cut into more pieces.
pub fn shared(lines: &[Along], n: usize) -> Vec<Stroke> {
    if lines.is_empty() { return vec![[(0.0, 0.0); P]; n] }
    let mut parts: Vec<usize> = lines.iter().map(Along::wants).collect();
    if parts.iter().sum::<usize>() > n { parts.fill(1) }
    for _ in parts.iter().sum()..n {
        let i = (0..lines.len()).max_by(|a, b| (lines[*a].length() / parts[*a] as f64).total_cmp(&(lines[*b].length() / parts[*b] as f64))).unwrap_or(0);
        parts[i] += 1;
    }
    lines.iter().zip(parts).flat_map(|(l, n)| cut(|u| l.at(u), n)).collect()
}

// --- the ways it moves -------------------------------------------------------------
/// One leg of the way of the triangle: when it begins, how long it takes, where to, and where the tip points once it is there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Leg { pub s: f64, pub d: f64, pub x: f64, pub y: f64, pub aim: f64 }
#[derive(Clone, Copy, Debug)]
pub struct Place { pub x: f64, pub y: f64, pub k: f64, was: f64, aim: f64, go: f64, fast: f64 }
/// Through places one after the other, each time in a slight bow.
pub fn trip(way: &[Leg], t: f64, k: f64) -> Place {
    let i = way.iter().rposition(|l| t >= l.s).unwrap_or(0);
    let (to, from) = (way[i], way[i.saturating_sub(1)]);
    let far = if to.d > 0.0 { ((t - to.s) / to.d).clamp(0.0, 1.0) } else { 1.0 };
    let (e, long) = (io(far), (to.x - from.x).hypot(to.y - from.y));
    let (bend, nx, ny) = ((long * 0.1).min(46.0 * k), if long > 0.0 { (to.y - from.y) / long } else { 0.0 }, if long > 0.0 { (from.x - to.x) / long } else { 0.0 });
    let b = (e * PI).sin() * bend;
    Place { x: mix(from.x, to.x, e) + nx * b, y: mix(from.y, to.y, e) + ny * b, k: far, was: from.aim, aim: to.aim, go: (to.y - from.y).atan2(to.x - from.x),
        fast: if long > 30.0 * k && to.d > 0.0 { (far * PI).sin().powi(2) } else { 0.0 } }
}

/// The tip points like the arrow of a mouse, or straight down.
pub const POINTER: f64 = -2.05;
pub const DOWN: f64 = PI / 2.0;
/// The triangle: its way, when it presses and when it nudges.
#[derive(Clone, Debug, PartialEq)]
pub struct Tri { pub way: Vec<Leg>, pub press: Vec<f64>, pub nudge: Vec<f64>, pub k: f64, pub c: Hue, /** nothing to point at, but at work: a quarter turn at a time, since then */ pub turns: Option<f64> }
impl Tri {
    pub fn at(&self, t: f64) -> Place { trip(&self.way, t, self.k) }
    /// From here on somewhere else: what is behind it is forgotten.
    pub fn go(&mut self, now: f64, s: f64, d: f64, to: Spot, aim: f64) {
        let (p, a) = (self.at(now), self.aims(now));
        self.way = vec![Leg { s: f64::MIN / 4.0, d: 0.0, x: p.x, y: p.y, aim: a }, Leg { s, d, x: to.0, y: to.1, aim }];
        self.press.retain(|b| *b > now - 0.2);
        self.nudge.retain(|b| *b > now - 0.4);
    }
    /// Where the tip points.
    pub fn aims(&self, t: f64) -> f64 {
        let p = self.at(t);
        let g = turn(turn(p.was, p.go, if p.k < 1.0 { span(p.k, 0.0, 0.22, sine) } else { 1.0 }), p.aim, if p.k < 1.0 { span(p.k, 0.72, 0.28, sine) } else { 1.0 });
        if p.fast != 0.0 || p.k < 1.0 { g } else { p.aim }
    }
    fn form(&self, t: f64, n: usize) -> Form {
        let p = self.at(t);
        let g = turn(turn(p.was, p.go, if p.k < 1.0 { span(p.k, 0.0, 0.22, sine) } else { 1.0 }), p.aim, if p.k < 1.0 { span(p.k, 0.72, 0.28, sine) } else { 1.0 });
        let mut a = if p.fast != 0.0 || p.k < 1.0 { g } else { p.aim };
        if let Some(since) = self.turns.filter(|s| t > *s) {
            // a quarter turn, a moment of rest, and again
            let u = (t - since) / 0.62;
            a += (u.floor() + io((u.fract() / 0.62).min(1.0))) * PI / 2.0;
        }
        let (mut push, mut sx, mut sy) = (0.0, 1.0 + 0.4 * p.fast, 1.0 - 0.25 * p.fast);
        for b in &self.press { let h = (1.0 - (t - b).abs() / 0.13).clamp(0.0, 1.0); sx -= 0.3 * h; sy += 0.16 * h }
        for b in &self.nudge { push += (((t - b) / 0.3).clamp(0.0, 1.0) * PI).sin() * 13.0 }
        let idle = if p.k >= 1.0 { (t * 2.6).sin() * 1.6 } else { 0.0 };
        let (cos, sin, k) = (a.cos(), a.sin(), self.k);
        let tip: Vec<Spot> = [(0.0, 0.0), (-42.0, 16.0), (-42.0, -16.0)].iter().map(|(x, y)| { let (x, y) = ((x * sx - 5.0 + push + idle) * k, y * sy * k); (p.x + x * cos - y * sin, p.y + x * sin + y * cos) }).collect();
        let f = Along::new(&tip, true);
        Form { fill: 1.0, c: self.c.at(t), ..Form::new(cut(|u| f.at(u), n), 9.0 * k) }
    }
}

/// Where the dot is, at any time. Parts of it can follow each other without a jump.
#[derive(Clone)]
pub enum At {
    Still(Spot),
    /// bobs a little around its place
    Rest(Spot, f64),
    /// in circles around a place, from this moment on until that one
    Orbit(Arc<At>, f64, f64, f64),
    /// from one to the other: when, and how long it takes
    Blend(Arc<At>, Arc<At>, f64, f64),
    /// shakes its head, from this moment on
    Shake(Arc<At>, f64, f64),
    /// hops twice now and then, to be noticed
    Hops(Arc<At>, f64, f64),
    /// wherever something else says, such as the pen of a text
    Way(Arc<dyn Fn(f64) -> Spot + Send + Sync>),
}
impl At {
    /// The place around which it moves.
    pub fn base(&self, t: f64) -> Spot {
        match self {
            At::Still(p) | At::Rest(p, _) => *p,
            At::Orbit(p, ..) | At::Shake(p, ..) | At::Hops(p, ..) => p.base(t),
            At::Blend(_, b, s, d) if t >= s + d => b.base(t),
            _ => self.at(t),
        }
    }
    /// Without what is over at that time.
    pub fn settled(self, t: f64) -> At {
        match self {
            At::Blend(_, b, s, d) if t >= s + d => Arc::unwrap_or_clone(b).settled(t),
            At::Orbit(p, _, to, _) if t >= to + 0.2 => Arc::unwrap_or_clone(p).settled(t),
            At::Shake(p, s, _) if t >= s + 0.8 => Arc::unwrap_or_clone(p).settled(t),
            a => a,
        }
    }
}
/// one breath, in seconds: 14 of them in the 46 of the film
pub const BREATH: f64 = 46.0 / 14.0;
impl At {
    pub fn at(&self, t: f64) -> Spot {
        match self {
            At::Still(p) => *p,
            At::Rest(p, k) => (p.0, p.1 + 5.0 * k * (t / BREATH * TAU).sin()),
            At::Orbit(p, from, to, k) => {
                let (g, p) = (span(t, *from, 0.3, sine) * (1.0 - span(t, *to, 0.2, sine)), p.at(t));
                (p.0 + (t * 9.0).cos() * 24.0 * k * g, p.1 + (t * 9.0).sin() * 24.0 * k * g)
            }
            At::Blend(a, b, s, d) => {
                let k = span(t, *s, *d, io);
                if k <= 0.0 { return a.at(t) }
                if k >= 1.0 { return b.at(t) }
                let (a, b) = (a.at(t), b.at(t));
                (mix(a.0, b.0, k), mix(a.1, b.1, k))
            }
            At::Shake(p, from, k) => {
                let (u, p) = (t - from, p.at(t));
                let far = if (0.0..0.8).contains(&u) { (u / 0.8 * TAU * 3.0).sin() * (1.0 - u / 0.8) * 16.0 * k } else { 0.0 };
                (p.0 + far, p.1)
            }
            At::Hops(p, from, k) => {
                let (u, p) = ((t - from).max(0.0) % 2.6, p.at(t));
                let hop = |a: f64, high: f64| { let f = (u - a) / 0.26; if (0.0..1.0).contains(&f) { (f * PI).sin() * high } else { 0.0 } };
                (p.0, p.1 - (hop(1.9, 9.0) + hop(2.18, 5.0)) * k)
            }
            At::Way(f) => f(t),
        }
    }
}
/// A size that changes: when, how long that takes, and to what.
#[derive(Clone, Debug, PartialEq)]
pub struct Size { pub first: f64, pub then: Vec<(f64, f64, f64)>, pub breath: f64 }
impl Size {
    pub fn still(r: f64) -> Self { Self { first: r, then: vec![], breath: 0.0 } }
    pub fn at(&self, t: f64) -> f64 {
        self.then.iter().fold(self.first, |r, (s, d, to)| mix(r, *to, span(t, *s, *d, io))) + self.breath * (t / BREATH * TAU + 1.0).sin()
    }
}
/// A color that changes: when, how long that takes, and to which.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hue { pub first: [f64; 3], pub then: Option<(f64, f64, [f64; 3])> }
impl Hue {
    pub fn still(c: [f64; 3]) -> Self { Self { first: c, then: None } }
    pub fn at(&self, t: f64) -> [f64; 3] { self.then.map_or(self.first, |(s, d, to)| { let k = span(t, s, d, sine); std::array::from_fn(|i| mix(self.first[i], to[i], k)) }) }
}
#[derive(Clone)]
pub struct Dot { pub at: At, pub r: Size, pub c: Hue, /// how much of the voice shows in it
    pub hears: f64 }
impl Dot {
    fn form(&self, t: f64, n: usize, voice: f64) -> Form {
        // a short streak while it is fast
        Form { c: self.c.at(t), ..Form::new(cut(|u| self.at.at(t - u * 0.016), n), 2.0 * self.r.at(t) * (1.0 + 0.55 * voice * self.hears)) }
    }
}

// --- the things it becomes ----------------------------------------------------------
/// The outer edge of three circles and a flat base.
fn cloud() -> Along {
    const O: [(f64, f64, f64); 3] = [(-80.0, 5.0, 55.0), (-8.0, -32.0, 76.0), (84.0, 0.0, 60.0)];
    let points: Vec<Spot> = (0..160).map(|i| {
        let a = i as f64 / 160.0 * TAU + PI / 2.0;
        let (dx, dy) = (a.cos(), a.sin());
        let mut far = 0.0f64;
        for (cx, cy, r) in O { let b = dx * cx + dy * cy; let d = b * b - cx * cx - cy * cy + r * r; if d > 0.0 { far = far.max(b + d.sqrt()) } }
        if dy > 0.0 { let base = 60.0 / dy; if (dx * base).abs() < 84.0 { far = far.max(base) } }
        (dx * far, dy * far)
    }).collect();
    Along::new(&points, true)
}
/// Whether the cloud covers that place, with a little room around it.
fn covers((x, y): Spot, more: f64) -> bool { [(-80.0, 5.0, 55.0), (-8.0, -32.0, 76.0), (84.0, 0.0, 60.0)].iter().any(|(cx, cy, r): &(f64, f64, f64)| (x - cx).hypot(y - cy) < r + more) || x.abs() < 84.0 + more && (0.0..60.0 + more).contains(&y) }
/// The longest piece of a closed line that is not hidden, in n strokes.
fn seen(line: impl Fn(f64) -> Spot, hidden: impl Fn(Spot) -> bool, n: usize) -> Vec<Stroke> {
    const N: usize = 96;
    let free: Vec<bool> = (0..N).map(|i| !hidden(line(i as f64 / N as f64))).collect();
    let Some(begin) = (0..N).find(|i| !free[*i]) else { return cut(line, n) };
    let (mut best, mut run) = ((0, 0), 0);
    for j in 1..=N { if free[(begin + j) % N] { run += 1; if run > best.1 { best = (begin + j + 1 - run, run) } } else { run = 0 } }
    if best.1 == 0 { let p = line(0.0); return vec![[p; P]; n] }
    // the exact place where it comes out, or it would twitch as things move
    let edge = |mut free: f64, mut not: f64| { for _ in 0..8 { let m = (free + not) / 2.0; if hidden(line(m.rem_euclid(1.0))) { not = m } else { free = m } } free };
    let (a, b) = (best.0 as f64 / N as f64, (best.0 + best.1 - 1) as f64 / N as f64);
    let (a, b) = (edge(a, a - 1.0 / N as f64), edge(b, b + 1.0 / N as f64));
    cut(|u| line((a + (b - a) * u).rem_euclid(1.0)), n)
}
/// The edge of a crescent, u from 0 to 1 all the way round.
fn crescent(u: f64, r: f64) -> Spot {
    let (d, q, to): (f64, f64, f64) = (r * 0.59, r * 0.76, -0.7);
    let (a, b) = (((r * r + d * d - q * q) / (2.0 * r * d)).acos(), ((q * q + d * d - r * r) / (2.0 * q * d)).acos());
    let (long, short) = ((TAU - 2.0 * a) * r, 2.0 * b * q);
    let s = u * (long + short);
    if s < long { let g = to + a + s / r; (g.cos() * r, g.sin() * r) } else { let g = to + PI + b - (s - long) / q; (to.cos() * d + g.cos() * q, to.sin() * d + g.sin() * q) }
}
/// What the sky does, each with a movement of its own. A sun and a rain cloud are those of the film.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sky { Cloud, Part, Night, Moon, Fog, Snow, Storm, Wind }
/// strokes of each of them
const SKY: usize = 18;
fn sky(of: Sky, (x, y): Spot, k: f64, t: f64, n: usize) -> Form {
    static CLOUD: std::sync::LazyLock<Along> = std::sync::LazyLock::new(cloud);
    static WIND: std::sync::LazyLock<Vec<Along>> = std::sync::LazyLock::new(|| crate::icons::lines("wind").unwrap_or_default().iter().map(|l| Along::new(l, false)).collect());
    let n = n.max(SKY);
    // a cloud of that size there, in m strokes
    let puff = |dx: f64, dy: f64, s: f64, m: usize| cut(move |u| { let (a, b) = CLOUD.at(u); (dx + a * s, dy + b * s) }, m);
    let round = |c: Spot, r: f64| move |u: f64| (c.0 + (u * TAU).cos() * r, c.1 + (u * TAU).sin() * r);
    let mut a = vec![];
    let mut s: Vec<Stroke> = match of {
        Sky::Cloud => {
            // a second one goes by behind it
            let (dx, far) = (6.0 * (t * 0.7).sin(), 18.0 * (t * 0.45).sin());
            let mut s = puff(-18.0 + dx, 26.0, 0.94, n - 5);
            s.extend(seen(|u| { let (a, b) = CLOUD.at(u); (62.0 + far + a * 0.62, -52.0 + b * 0.62) }, |p| covers(((p.0 + 18.0 - dx) / 0.94, (p.1 - 26.0) / 0.94), 22.0), 5));
            s
        }
        Sky::Part | Sky::Night => {
            let (dx, at) = (5.0 * (t * 0.7).sin(), (58.0, -58.0));
            let hid = |p: Spot| covers(((p.0 + 24.0 - dx) / 0.88, (p.1 - 40.0) / 0.88), 22.0);
            let mut s = puff(-24.0 + dx, 40.0, 0.88, n - 12);
            if of == Sky::Part {
                s.extend(seen(round(at, 54.0), hid, 4));
                for i in 0..8 {
                    let (g, r) = (i as f64 * TAU / 8.0 + t * 0.5, 84.0 + 4.0 * (t * 3.0 + i as f64 * 2.4).sin());
                    let (p, q) = ((at.0 + g.cos() * r, at.1 + g.sin() * r), (at.0 + g.cos() * (r + 26.0), at.1 + g.sin() * (r + 26.0)));
                    s.push(seg(p, q));
                    // a ray goes out where the cloud begins, and comes back on the other side
                    a.push(if hid(p) || hid(q) { 0.0 } else { let near = covers(((p.0 + 24.0 - dx) / 0.88, (p.1 - 40.0) / 0.88), 40.0); if near { 0.5 } else { 1.0 } });
                }
            } else {
                s.extend(seen(|u| { let p = crescent(u, 74.0); (at.0 + p.0, at.1 + p.1) }, hid, 8));
                for (i, p) in [(-62.0, -96.0), (-112.0, -40.0)].iter().enumerate() { s.extend(star(*p, 11.0)); let g = 0.55 + 0.45 * (t * 1.7 + i as f64 * 2.6).sin(); a.extend([g; 2]) }
            }
            s
        }
        Sky::Moon => {
            let (g, m) = (0.05 * (t * 0.8).sin(), n - 6);
            let mut s = cut(|u| { let p = crescent(u, 112.0); (p.0 * g.cos() - p.1 * g.sin() - 14.0, p.0 * g.sin() + p.1 * g.cos() + 6.0) }, m);
            for (i, (p, r)) in [((62.0, -78.0), 16.0), ((104.0, -18.0), 10.0), ((26.0, -30.0), 9.0)].iter().enumerate() { s.extend(star(*p, *r)); let g = 0.55 + 0.45 * (t * 1.6 + i as f64 * 2.1).sin(); a.extend([g; 2]) }
            s
        }
        Sky::Fog => {
            let mut s = puff(0.0, -44.0, 0.92, n - 4);
            for i in 0..4 { let i = i as f64; let (g, y) = (22.0 * (t * 0.9 + i * 1.9).sin(), 42.0 + (i / 2.0).floor() * 40.0); let (l, r) = if i % 2.0 == 0.0 { (-118.0, 28.0) } else { (74.0, 118.0) }; s.push(seg((l + g, y), (r + g, y))) }
            s
        }
        Sky::Snow => {
            let mut s = puff(0.0, -40.0, 1.0, n - 6);
            for i in 0..6 { let i = i as f64; let f = (t * 0.42 + i * 0.37).rem_euclid(1.0); let p = (-90.0 + i * 36.0 + 9.0 * (t * 1.6 + i * 1.7).sin(), 54.0 + f * 84.0); s.push(seg((p.0 - 0.5, p.1), (p.0 + 0.5, p.1))); a.push((f * PI).sin()) }
            s
        }
        Sky::Storm => {
            let mut s = puff(0.0, -46.0, 1.0, n - 7);
            // two flashes shortly after each other, and then it glows a while
            let u = (t * 0.55).rem_euclid(1.0);
            let lit = if u < 0.05 { 1.0 } else if u < 0.09 { 0.2 } else { (1.0 - (u - 0.09) * 1.1).clamp(0.25, 1.0) };
            let bolt = Along::new(&[(16.0, 34.0), (-18.0, 84.0), (18.0, 84.0), (-12.0, 136.0)], false);
            s.extend(cut(|u| bolt.at(u), 3));
            a.extend([lit; 3]);
            for i in 0..4 { let i = i as f64; let f = (t * 1.3 + i * 0.41).rem_euclid(1.0); let p = ([-92.0, -56.0, 54.0, 92.0][i as usize] - f * 16.0, 50.0 + f * 62.0); s.push(seg(p, (p.0 - 8.0, p.1 + 26.0))); a.push((f * PI).sin()) }
            s
        }
        Sky::Wind => {
            // each gust comes in, runs along its line and is gone
            let (lines, mut s) = (&*WIND, vec![]);
            for i in 0..n {
                let l = i % lines.len().max(1);
                let (each, j) = (n.div_ceil(lines.len().max(1)) as f64, (i / lines.len().max(1)) as f64);
                let h = (t * 0.5 + l as f64 * 0.31).rem_euclid(1.7);
                let (from, to) = ((h - 0.85).clamp(0.0, 1.0), h.clamp(0.0, 1.0));
                let Some(line) = lines.get(l) else { s.push([(0.0, 0.0); P]); a.push(0.0); continue };
                s.push(stroke(|u| line.at(mix(from, to, u)), j / each, (j + 1.0) / each));
                a.push(((to - from) * 4.0).clamp(0.0, 1.0));
            }
            s
        }
    };
    for p in s.iter_mut().flatten() { *p = (x + p.0 * k, y + p.1 * k) }
    let full = s.len() - a.len();
    Form { a: (0..full).map(|_| 1.0).chain(a).collect(), ..Form::new(s, 15.0 * k) }
}
fn star((x, y): Spot, r: f64) -> [Stroke; 2] { [seg((x - r, y), (x + r, y)), seg((x, y - r), (x, y + r))] }
/// Bars side by side: the middle of each, its top, and how solid it is. All of them stand on `base`.
#[derive(Clone, Debug, PartialEq)]
pub struct Bars { pub x: Vec<f64>, pub top: Vec<f64>, pub base: f64, /// where each of them ends when they hang free, such as from the coldest to the warmest hour
    pub foot: Vec<f64>, pub wide: f64, /// this one is meant, since then: the others step back
    pub marked: Option<(usize, f64)> }
#[derive(Clone)]
pub enum Look {
    Dot(Dot),
    Tri(Tri),
    Line { at: Spot, half: f64, k: f64 },
    Sun { at: Spot, k: f64 },
    Rain { at: Spot, k: f64 },
    Sky { at: Spot, k: f64, of: Sky },
    Check { at: Spot, k: f64 },
    /// two strokes crossing: that did not work
    Cross { at: Spot, k: f64, since: f64 },
    /// the times it shows in minutes since midnight, and when it begins to go from one to the other
    Clock { at: Spot, k: f64, from: f64, to: f64, since: f64 },
    /// a hand-drawn ring: its middle, and how wide and high it is from there
    Ring { at: Spot, rx: f64, ry: f64, w: f64 },
    Bars(Arc<Bars>),
    /// any lines, breathing a little around a place while `lives`
    Lines { of: Arc<Vec<Along>>, w: f64, at: Spot, lives: bool },
    /// lines that move by themselves, such as marks that follow a page. Each has its own color when it was asked for
    Marks { of: Arc<dyn Fn(f64) -> Vec<Vec<Spot>> + Send + Sync>, w: f64, c: [f64; 3] },
    /// lying down
    Dash { at: Spot, k: f64, since: f64 },
    /// a moment of something that was on its way
    Still(Arc<Form>),
    /// something that is still on its way from one to another
    Mid(Arc<Morph>),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind { Dot, Tri, Line, Picture, Ring }
impl Look {
    pub fn kind(&self) -> Kind {
        match self { Look::Mid(m) => m.to.kind(), Look::Dot(_) | Look::Dash { .. } => Kind::Dot, Look::Tri(_) => Kind::Tri, Look::Line { .. } => Kind::Line, Look::Ring { .. } | Look::Marks { .. } => Kind::Ring, _ => Kind::Picture }
    }
    /// How many strokes it needs.
    pub fn needs(&self, t: f64) -> usize {
        match self { Look::Bars(b) => b.x.len().max(K), Look::Lines { of, .. } => of.iter().map(Along::wants).sum::<usize>().clamp(K, 96.max(of.len())), Look::Marks { of, .. } => of(t).len().max(K), Look::Still(f) => f.s.len(), Look::Mid(m) => m.from.needs(t).max(m.to.needs(t)), Look::Sky { .. } => SKY, _ => K }
    }
    /// Whether it moves by itself, so that it has to be drawn again and again.
    pub fn lives(&self, t: f64) -> bool {
        match self {
            Look::Dot(d) => !matches!(d.at, At::Still(_)) || d.r.breath != 0.0 || d.r.then.iter().any(|s| t < s.0 + s.1),
            Look::Line { .. } | Look::Still(_) => false,
            Look::Bars(b) => b.marked.is_some_and(|m| t < m.1 + 0.6),
            Look::Lines { lives, .. } => *lives,
            Look::Mid(m) => !m.over(t) || m.to.lives(t),
            _ => true,
        }
    }
    pub fn form(&self, t: f64, n: usize, voice: f64) -> Form {
        match self {
            Look::Dot(d) => d.form(t, n, voice),
            Look::Tri(tri) => tri.form(t, n),
            Look::Line { at, half, k } => Form::new(cut(|u| (mix(at.0 - half, at.0 + half, u), at.1), n), 11.0 * k),
            Look::Sun { at: (x, y), k } => {
                let ray = |i: usize| { let i = i as f64; let (a, r) = (i * TAU / 8.0 + t * 0.5, 122.0 + 5.0 * (t * 3.0 + i * 2.4).sin()); seg((x + a.cos() * r * k, y + a.sin() * r * k), (x + a.cos() * (r + 40.0) * k, y + a.sin() * (r + 40.0) * k)) };
                let round = cut(|u| (x + (u * TAU).cos() * 78.0 * k, y + (u * TAU).sin() * 78.0 * k), n - 8);
                Form::new(round.into_iter().chain((0..8).map(ray)).collect(), 15.0 * k)
            }
            Look::Rain { at: (x, y), k } => {
                static CLOUD: std::sync::LazyLock<Along> = std::sync::LazyLock::new(cloud);
                let drops: Vec<f64> = (0..5).map(|i| (t * 1.1 + i as f64 * 0.37).rem_euclid(1.0)).collect();
                let mut s = cut(|u| { let (a, b) = CLOUD.at(u); (x + a * k, y + (b - 40.0) * k) }, n - 5);
                s.extend(drops.iter().enumerate().map(|(i, f)| { let (dx, dy) = (-88.0 + i as f64 * 44.0 - f * 16.0, 56.0 + f * 62.0); seg((x + dx * k, y + dy * k), (x + (dx - 8.0) * k, y + (dy + 26.0) * k)) }));
                Form { a: (0..n - 5).map(|_| 1.0).chain(drops.iter().map(|f| (f * PI).sin())).collect(), ..Form::new(s, 15.0 * k) }
            }
            Look::Sky { at, k, of } => sky(*of, *at, *k, t, n),
            Look::Check { at: (x, y), k } => {
                let (f, g) = (Along::new(&[(-100.0, 0.0), (-32.0, 68.0), (108.0, -78.0)], false), (1.0 + 0.02 * (t * 3.0).sin()) * k);
                Form::new(cut(|u| { let (a, b) = f.at(u); (x + a * g, y + b * g) }, n), 30.0 * k)
            }
            Look::Cross { at: (x, y), k, since } => {
                let u = t - since;
                let far = if (0.0..0.8).contains(&u) { (u / 0.8 * TAU * 3.0).sin() * (1.0 - u / 0.8) * 18.0 } else { 0.0 };
                let end = |a: f64, b: f64| (x + (a * 62.0 + far) * k, y + b * 62.0 * k);
                let (one, two) = ((end(-1.0, -1.0), end(1.0, 1.0)), (end(1.0, -1.0), end(-1.0, 1.0)));
                let half = n / 2;
                let line = |(a, b): (Spot, Spot), n: usize| cut(move |u| (mix(a.0, b.0, u), mix(a.1, b.1, u)), n);
                Form::new(line(one, half).into_iter().chain(line(two, n - half)).collect(), 28.0 * k)
            }
            Look::Clock { at: (x, y), k, from, to, since } => {
                let m = from + (to - from) * span(t, *since, 1.5, sine);
                let (a, h) = (m / 60.0 * TAU - TAU / 4.0, m / 720.0 * TAU - TAU / 4.0);
                let hand = |g: f64, r1: f64, r2: f64| seg((x + g.cos() * r1 * k, y + g.sin() * r1 * k), (x + g.cos() * r2 * k, y + g.sin() * r2 * k));
                let mut s = cut(|u| (x + (u * TAU - TAU / 4.0).cos() * 132.0 * k, y + (u * TAU - TAU / 4.0).sin() * 132.0 * k), n - 3);
                s.extend([hand(a, 92.0, 46.0), hand(a, 46.0, 0.0), hand(h, 0.0, 58.0)]);
                Form::new(s, 15.0 * k)
            }
            Look::Ring { at: (x, y), rx, ry, w } => Form::new(cut(|u| {
                let (a, s) = (-2.1 + u * 6.75, 1.0 + 0.1 * (u - 0.5));
                (x + a.cos() * rx * s, y + a.sin() * ry * s + (t * 2.0).sin() * 0.8 * w / 6.0)
            }, n), *w),
            Look::Bars(b) => {
                let (last, r) = (b.x.len().saturating_sub(1), b.wide / 2.0);
                let s = (0..n).map(|i| { let j = i.min(last); let x = b.x.get(j).copied().unwrap_or(0.0); let (top, foot) = (b.top.get(j).copied().unwrap_or(b.base), b.foot.get(j).copied().unwrap_or(b.base)); if b.foot.is_empty() { seg((x, foot - r), (x, top + r)) } else { let mid = (top + foot) / 2.0; seg((x, (foot - r).max(mid)), (x, (top + r).min(mid))) } }).collect();
                let k = b.marked.map_or(0.0, |m| span(t, m.1, 0.5, sine));
                Form { a: (0..n).map(|i| if b.marked.is_some_and(|m| m.0 == i) { 1.0 } else { mix(1.0, if i > last { 0.0 } else { 0.3 }, k) }).collect(), ..Form::new(s, b.wide) }
            }
            Look::Lines { of, w, at, lives } => {
                let g = if *lives { 1.0 + 0.02 * (t * 3.0).sin() } else { 1.0 };
                let mut s = shared(of, n);
                if g != 1.0 { for p in s.iter_mut().flatten() { *p = (at.0 + (p.0 - at.0) * g, at.1 + (p.1 - at.1) * g) } }
                Form::new(s, *w)
            }
            Look::Marks { of, w, c } => { let l: Vec<Along> = of(t).iter().map(|l| Along::new(l, false)).collect(); Form { c: *c, ..Form::new(shared(&l, n), *w) } }
            Look::Dash { at: (x, y), k, since } => {
                // asleep: a slow breath, and nothing else
                let u = ((t - since) / (BREATH * 2.0) * TAU).sin();
                Form::new(cut(|v| (x + (v - 0.5) * (30.0 + 3.0 * u) * k, *y), n), (11.0 + 1.2 * u) * k)
            }
            Look::Still(f) => more((**f).clone(), n),
            Look::Mid(m) => more(m.of(t, voice, n), n),
        }
    }
    /// The middle of it.
    pub fn middle(&self, t: f64) -> Spot {
        match self {
            Look::Dot(d) => d.at.at(t),
            Look::Tri(tri) => { let p = tri.at(t); (p.x, p.y) }
            Look::Dash { at, .. } | Look::Line { at, .. } | Look::Sun { at, .. } | Look::Rain { at, .. } | Look::Sky { at, .. } | Look::Check { at, .. } | Look::Cross { at, .. } | Look::Clock { at, .. } | Look::Ring { at, .. } => *at,
            _ => { let b = self.form(t, self.needs(t), 0.0).bounds(); ((b.0 + b.2) / 2.0, (b.1 + b.3) / 2.0) }
        }
    }
}

/// The same form in more strokes: the last one is there more than once.
fn more(mut f: Form, n: usize) -> Form {
    while f.s.len() < n { let (s, a) = (f.s[f.s.len() - 1], f.a[f.a.len() - 1]); f.s.push(s); f.a.push(a) }
    f
}
/// On its way from one look to another. Its points do not all leave at once.
#[derive(Clone)]
pub struct Morph { pub from: Look, pub to: Look, pub s: f64, pub d: f64 }
impl Morph {
    pub fn over(&self, t: f64) -> bool { t >= self.s + self.d }
    pub fn form(&self, t: f64, voice: f64) -> Form { self.of(t, voice, 0) }
    /// In that many strokes at least.
    fn of(&self, t: f64, voice: f64, least: usize) -> Form {
        if self.over(t) { let n = self.to.needs(t).max(least); return self.to.form(t, n, voice) }
        let n = self.from.needs(t).max(self.to.needs(t)).max(least);
        let (a, b, e) = (self.from.form(t, n, voice), self.to.form(t, n, voice), io(((t - self.s) / self.d).clamp(0.0, 1.0)));
        let s = b.s.iter().enumerate().map(|(k, q)| std::array::from_fn(|j| {
            let late = (k * (P - 1) + j) as f64 / (n * (P - 1)) as f64 * self.d * 0.15;
            let e = io(((t - self.s - late) / (self.d * 0.85)).clamp(0.0, 1.0));
            (mix(a.s[k][j].0, q[j].0, e), mix(a.s[k][j].1, q[j].1, e))
        })).collect();
        let fill = if a.fill > 0.0 && b.fill > 0.0 { 1.0 } else if a.fill > 0.0 { 1.0 - (e * 2.5).clamp(0.0, 1.0) } else if b.fill > 0.0 { (e * 2.5 - 1.5).clamp(0.0, 1.0) } else { 0.0 };
        Form { s, w: mix(a.w, b.w, e), fill, c: std::array::from_fn(|i| mix(a.c[i], b.c[i], e)), a: a.a.iter().zip(&b.a).map(|(a, b)| mix(*a, *b, e)).collect() }
    }
}
/// How long it takes to become something else, as in the film.
pub fn takes(from: Kind, to: Kind) -> f64 {
    match (from, to) {
        (Kind::Dot, Kind::Dot) => 0.45,
        (Kind::Dot, Kind::Line) => 0.6,
        (_, Kind::Line) => 0.5,
        (Kind::Line, _) => 0.8,
        (Kind::Dot, Kind::Tri) | (Kind::Tri, Kind::Dot) | (Kind::Tri, Kind::Tri) => 0.3,
        (Kind::Tri, Kind::Ring) => 0.65,
        (Kind::Ring, Kind::Tri) => 0.45,
        (_, Kind::Dot) => 0.75,
        _ => 0.8,
    }
}
