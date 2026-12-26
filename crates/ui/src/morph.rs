//! The shape of the setup: a few outlines that lie on each other as one dot, and part to become anything else. Every point of them hangs on a spring,
//! so a new form can begin at any moment, the mouse draws them, a click makes them tremble, and nothing ever jumps.
use crate::paint::{Canvas, Color};
use std::f32::consts::{PI, TAU};

pub type Spot = (f32, f32);
pub const PARTS: usize = 5;
const POINTS: usize = 192;
/// A closed outline, always from its top and clockwise, so that each point has its counterpart in every other form.
pub type Outline = Vec<Spot>;
pub type Form = [Outline; PARTS];

// ---- outlines ----

pub fn even(raw: &[Spot]) -> Outline {
    let area: f32 = raw.iter().zip(raw.iter().cycle().skip(1)).map(|(a, b)| a.0 * b.1 - b.0 * a.1).sum();
    let mut raw = raw.to_vec();
    if area < 0.0 { raw.reverse() }
    let middle = (raw.iter().map(|p| p.0).fold(f32::MAX, f32::min) + raw.iter().map(|p| p.0).fold(f32::MIN, f32::max)) / 2.0;
    let top = raw.iter().map(|p| p.1).fold(f32::MAX, f32::min);
    let from = (0..raw.len()).min_by(|a, b| { let far = |i: usize| (raw[i].1 - top) * 3.0 + (raw[i].0 - middle).abs(); far(*a).total_cmp(&far(*b)) }).unwrap_or(0);
    raw.rotate_left(from);
    raw.push(raw[0]);
    let long: Vec<f32> = raw.windows(2).map(|w| (w[1].0 - w[0].0).hypot(w[1].1 - w[0].1)).collect();
    let (all, mut out, mut i, mut gone) = (long.iter().sum::<f32>().max(1e-6), Vec::with_capacity(POINTS), 0, 0.0);
    for n in 0..POINTS {
        let at = all * n as f32 / POINTS as f32;
        while i + 1 < long.len() && gone + long[i] < at { gone += long[i]; i += 1 }
        let k = if long[i] > 0.0 { ((at - gone) / long[i]).clamp(0.0, 1.0) } else { 0.0 };
        out.push((raw[i].0 + (raw[i + 1].0 - raw[i].0) * k, raw[i].1 + (raw[i + 1].1 - raw[i].1) * k));
    }
    out
}
fn arc(x: f32, y: f32, r: f32, from: f32, to: f32, n: usize) -> impl Iterator<Item = Spot> {
    (0..=n).map(move |i| { let a = from + (to - from) * i as f32 / n as f32; (x + r * a.cos(), y + r * a.sin()) })
}
pub fn circle(x: f32, y: f32, r: f32) -> Outline {
    even(&arc(x, y, r, -PI / 2.0, PI * 1.5 - 0.02, 120).collect::<Vec<_>>())
}
pub fn block(x: f32, y: f32, w: f32, h: f32, r: f32) -> Outline {
    let r = r.min(w / 2.0).min(h / 2.0).max(0.01);
    let corners = [(x + w - r, y + r, -PI / 2.0), (x + w - r, y + h - r, 0.0), (x + r, y + h - r, PI / 2.0), (x + r, y + r, PI)];
    // most of the points go to the corners: the straight parts need none
    const ROUND: usize = POINTS / 4 - 2;
    let mut out: Outline = vec![(x + w / 2.0, y)];
    for (i, (cx, cy, a)) in corners.into_iter().enumerate() {
        out.extend(arc(cx, cy, r, a, a + PI / 2.0, ROUND));
        if i < 3 { out.push([(x + w, y + h / 2.0), (x + w / 2.0, y + h), (x, y + h / 2.0)][i]) }
    }
    out
}
/// A line as thick as this, round at its ends.
pub fn line(p: &[Spot], thick: f32) -> Outline {
    let r = thick / 2.0;
    let turn = |a: Spot, b: Spot| (b.1 - a.1).atan2(b.0 - a.0);
    let mut raw = vec![];
    let back: Vec<Spot> = p.iter().rev().copied().collect();
    for way in [p, &back] {
        for (i, w) in way.windows(2).enumerate() {
            let a = turn(w[0], w[1]) - PI / 2.0;
            if i > 0 {
                // around the outside of a corner, or straight across its inside
                let before = turn(way[i - 1], way[i]) - PI / 2.0;
                let by = (a - before + PI).rem_euclid(TAU) - PI;
                if by > 0.0 { raw.extend(arc(w[0].0, w[0].1, r, before, before + by, 8)) }
            }
            raw.push((w[0].0 + r * a.cos(), w[0].1 + r * a.sin()));
            raw.push((w[1].0 + r * a.cos(), w[1].1 + r * a.sin()));
        }
        let (a, b) = (way[way.len() - 2], way[way.len() - 1]);
        let a = turn(a, b) - PI / 2.0;
        raw.extend(arc(b.0, b.1, r, a, a + PI, 14));
    }
    even(&raw)
}
/// With round corners.
pub fn corners(p: &[Spot], r: f32) -> Outline {
    let n = p.len();
    let toward = |a: Spot, b: Spot| { let d = (b.0 - a.0).hypot(b.1 - a.1); let k = (r / d).min(0.5); (a.0 + (b.0 - a.0) * k, a.1 + (b.1 - a.1) * k) };
    let raw = (0..n).flat_map(|i| {
        let (at, a, b) = (p[i], toward(p[i], p[(i + n - 1) % n]), toward(p[i], p[(i + 1) % n]));
        (0..=10).map(move |t| { let t = t as f32 / 10.0; let u = 1.0 - t; (u * u * a.0 + 2.0 * u * t * at.0 + t * t * b.0, u * u * a.1 + 2.0 * u * t * at.1 + t * t * b.1) })
    }).collect::<Vec<_>>();
    even(&raw)
}

// ---- forms, from -1 to 1 ----

fn all(o: Outline) -> Form { std::array::from_fn(|_| o.clone()) }
pub fn dot() -> Form { all(circle(0.0, 0.0, 1.0)) }
pub fn microphone() -> Form {
    let bow: Vec<Spot> = arc(0.0, -0.12, 0.66, PI, 0.0, 28).collect();
    [block(-0.36, -1.0, 0.72, 1.26, 0.36), line(&bow, 0.17), line(&[(0.0, 0.5), (0.0, 0.88)], 0.17), line(&[(-0.36, 0.9), (0.36, 0.9)], 0.17), block(-0.36, -1.0, 0.72, 1.26, 0.36)]
}
/// What Dive clicks with.
pub fn pointer() -> Form { all(corners(&[(-0.72, -0.82), (0.9, -0.16), (0.12, 0.2), (-0.2, 0.96)], 0.24)) }
/// lid: 0 is closed. The ring and the pupil in it are drawn over it.
pub fn eye(lid: f32) -> Form {
    let h = 0.68 * lid.max(0.09);
    let half = |from: f32, up: f32| (0..=30).map(move |i| { let t = i as f32 / 30.0; (from * (1.0 - 2.0 * t), up * h * (PI * t).sin().max(0.0).powf(0.8)) });
    all(even(&half(-1.1, -1.0).chain(half(1.1, 1.0)).collect::<Vec<_>>()))
}
pub fn check() -> Form { all(line(&[(-0.78, 0.08), (-0.24, 0.6), (0.8, -0.56)], 0.36)) }
pub fn cross() -> Form {
    let (a, b) = (line(&[(-0.52, -0.52), (0.52, 0.52)], 0.34), line(&[(0.52, -0.52), (-0.52, 0.52)], 0.34));
    [a.clone(), b.clone(), a.clone(), b, a]
}
/// Something comes down into a tray. fall: 0 to 1, again and again.
pub fn arrives(fall: f32) -> Form {
    let y = 0.16 * (fall * TAU).sin();
    let (shaft, tray) = (line(&[(0.0, -0.92 + y), (0.0, 0.2 + y)], 0.24), line(&[(-0.82, 0.5), (-0.82, 0.86), (0.82, 0.86), (0.82, 0.5)], 0.22));
    [shaft.clone(), line(&[(-0.44, -0.18 + y), (0.0, 0.26 + y)], 0.24), line(&[(0.44, -0.18 + y), (0.0, 0.26 + y)], 0.24), tray, shaft]
}
/// Dots that go around while somebody is waited for.
pub fn around(turn: f32) -> Form {
    std::array::from_fn(|i| {
        let a = turn + i as f32 * TAU / PARTS as f32;
        circle(0.72 * a.cos(), 0.72 * a.sin(), 0.2 + 0.07 * (turn * 1.7 + i as f32 * 1.3).sin())
    })
}
/// Five bars that go with the voice. level: 0 to 1.
pub fn voice(level: f32, t: f32) -> Form {
    std::array::from_fn(|i| {
        let own = [0.55, 0.85, 1.0, 0.8, 0.5][i];
        let rests = 0.2 + 0.05 * (t * 2.2 + i as f32 * 0.9).sin();
        let h = (rests + level * own * (0.85 + 0.25 * (t * 17.0 + i as f32 * 2.1).sin())).min(1.0);
        block(-1.0 + i as f32 * 0.44, -h, 0.24, h * 2.0, 0.12)
    })
}
/// Leans over by this much, around its middle.
pub fn leaning(f: Form, a: f32) -> Form { let (s, c) = a.sin_cos(); f.map(|o| o.into_iter().map(|p| (p.0 * c - p.1 * s, p.0 * s + p.1 * c)).collect()) }
pub fn placed(f: Form, x: f32, y: f32, size: f32) -> Form { f.map(|o| o.into_iter().map(|p| (x + p.0 * size, y + p.1 * size)).collect()) }

// ---- the springs ----

#[derive(Clone, Copy, Default)]
struct Point { at: Spot, v: Spot }
pub struct Body { parts: [Vec<Point>; PARTS], pub middle: Spot, pub half: f32, time: f64 }
impl Body {
    pub fn new(f: &Form, now: f64) -> Body {
        let mut b = Body { parts: std::array::from_fn(|i| f[i].iter().map(|p| Point { at: *p, v: (0.0, 0.0) }).collect()), middle: (0.0, 0.0), half: 0.0, time: now };
        b.look();
        b
    }
    /// Lies there at once, for whoever wants no movement.
    pub fn jump(&mut self, f: &Form, now: f64) { *self = Body::new(f, now) }
    /// On to this moment. mouse: where it draws the shape to. wobble: how much it breathes, in pixels.
    pub fn go(&mut self, f: &Form, now: f64, mouse: Option<Spot>, wobble: f32) {
        let mut left = ((now - self.time) / 1000.0).clamp(0.0, 0.1) as f32;
        self.time = now;
        let (t, (mx, my), reach) = ((now / 1000.0) as f32, self.middle, self.half.max(40.0) * 1.9);
        // from its inside nothing is drawn, or it would shrink under the mouse
        let pull = mouse.map_or(0.0, |(x, y)| ((x - mx).hypot(y - my) / self.half.max(1.0) - 0.7).clamp(0.0, 1.0)) * 0.26;
        let aims: Vec<Vec<Spot>> = f.iter().map(|o| o.iter().map(|&(x, y)| {
            let a = (y - my).atan2(x - mx);
            let swell = wobble * ((a * 3.0 + t * 1.3).sin() * 0.55 + (a * 2.0 - t * 0.9).sin() * 0.45);
            let (mut x, mut y) = (x + a.cos() * swell, y + a.sin() * swell);
            if let Some((cx, cy)) = mouse {
                // the side toward the mouse leans out to it
                let (dx, dy) = (cx - x, cy - y);
                let k = (1.0 - dx.hypot(dy) / reach).max(0.0);
                (x, y) = (x + dx * k * k * pull, y + dy * k * k * pull);
            }
            (x, y)
        }).collect()).collect();
        while left > 0.0 {
            let dt = left.min(0.004);
            left -= dt;
            for (n, (part, aim)) in self.parts.iter_mut().zip(&aims).enumerate() {
                for (i, (p, a)) in part.iter_mut().zip(aim).enumerate() {
                    // no two parts, and no two sides of one, are equally quick: that is what makes it look soft
                    let stiff = 190.0 - n as f32 * 16.0 + 34.0 * (i as f32 * TAU / POINTS as f32 + n as f32).cos();
                    let damp = stiff.sqrt() * 1.42;
                    p.v.0 += ((a.0 - p.at.0) * stiff - p.v.0 * damp) * dt;
                    p.v.1 += ((a.1 - p.at.1) * stiff - p.v.1 * damp) * dt;
                    p.at = (p.at.0 + p.v.0 * dt, p.at.1 + p.v.1 * dt);
                }
            }
        }
        self.look();
    }
    fn look(&mut self) {
        let all = || self.parts.iter().flatten().map(|p| p.at);
        let (l, r) = all().fold((f32::MAX, f32::MIN), |m, p| (m.0.min(p.0), m.1.max(p.0)));
        let (t, b) = all().fold((f32::MAX, f32::MIN), |m, p| (m.0.min(p.1), m.1.max(p.1)));
        (self.middle, self.half) = (((l + r) / 2.0, (t + b) / 2.0), ((r - l).max(b - t)) / 2.0);
    }
    /// How far it reaches up and down from its middle.
    pub fn high(&self) -> f32 {
        let y = || self.parts.iter().flatten().map(|p| p.at.1);
        (y().fold(f32::MIN, f32::max) - y().fold(f32::MAX, f32::min)) / 2.0
    }
    /// Whether it moves quicker than what only breathes: the bars that rest reach 18 pixels a second.
    pub fn restless(&self) -> bool { self.parts.iter().flatten().any(|p| p.v.0.abs().max(p.v.1.abs()) > 26.0) }
    /// A finger pokes it.
    pub fn poke(&mut self, x: f32, y: f32) {
        for p in self.parts.iter_mut().flatten() {
            let (dx, dy) = (p.at.0 - x, p.at.1 - y);
            let d = dx.hypot(dy).max(12.0);
            let k = 1500.0 * (-d / 90.0).exp() / d * 12.0;
            (p.v.0, p.v.1) = (p.v.0 + dx / 12.0 * k, p.v.1 + dy / 12.0 * k);
        }
    }
    pub fn has(&self, x: f32, y: f32) -> bool { (x - self.middle.0).hypot(y - self.middle.1) < self.half }
    pub fn draw(&self, c: &Canvas, color: Color) {
        for part in &self.parts {
            let made = c.p.path(true, |p| {
                p.start(part[0].at.0, part[0].at.1);
                part[1..].iter().for_each(|q| p.line(q.at.0, q.at.1));
                p.close();
            });
            if let Ok(g) = made { c.shape(&g, color) }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn every() -> Vec<(&'static str, Form)> {
        vec![("dot", dot()), ("microphone", microphone()), ("pointer", pointer()), ("eye", eye(1.0)), ("closed eye", eye(0.0)), ("check", check()), ("cross", cross()), ("arrives", arrives(0.3)), ("around", around(1.0)), ("voice", voice(0.6, 1.0))]
    }
    /// Otherwise a form would turn inside out on its way to the next one.
    #[test]
    fn every_outline_starts_at_its_top_and_runs_clockwise() {
        for (name, f) in every() {
            for o in f {
                assert_eq!(o.len(), POINTS, "{name}");
                assert!(o.iter().all(|p| p.0.abs() < 1.4 && p.1.abs() < 1.4), "{name} {o:?}");
                let top = o.iter().map(|p| p.1).fold(f32::MAX, f32::min);
                assert!(o[0].1 < top + 0.12, "{name} starts at {:?}, its top is {top}", o[0]);
                assert!(o.iter().zip(o.iter().cycle().skip(1)).map(|(a, b)| a.0 * b.1 - b.0 * a.1).sum::<f32>() > 0.0, "{name}");
            }
        }
    }
    /// From any form to any other within a second, whatever the mouse did to it on the way, and at any rate of pictures.
    #[test]
    fn it_arrives_and_stays_whole() {
        for (from, a) in every() {
            for (to, b) in every() {
                for step in [7.0, 33.0, 400.0] {
                    let (a, b) = (placed(a.clone(), 200.0, 200.0, 100.0), placed(b.clone(), 260.0, 180.0, 90.0));
                    let mut body = Body::new(&a, 0.0);
                    body.poke(210.0, 190.0);
                    let mut t = 0.0;
                    while t < 1300.0 || step == 400.0 && t < 6000.0 { t += step; body.go(&b, t, None, 0.0) }
                    let far = body.parts.iter().zip(&b).flat_map(|(p, a)| p.iter().zip(a)).map(|(p, a)| (p.at.0 - a.0).hypot(p.at.1 - a.1)).fold(0.0, f32::max);
                    assert!(far < 1.5 && body.half.is_finite() && body.parts.iter().flatten().all(|p| p.at.0.is_finite() && p.at.1.is_finite()), "{from} to {to} every {step} ms: {far} away");
                }
            }
        }
    }
}
