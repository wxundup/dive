//! What a reflex sees: colors by name, blobs of one color, how fast they move, and the ways through what comes.
use std::collections::VecDeque;

use dive_types::{Picture, py};

use crate::format::{round_even, round_to};
use crate::ops;
use crate::value::{Kind, Result, Value, raise};
use crate::{NAMES, Reflex};

/// the middle, the width and the height
pub type Blob = [f64; 4];
/// Where to look, in the places the code uses. None: everywhere
pub type Where = Option<[f64; 4]>;
/// A number that is only worked out when it is needed, since it can be wrong
pub type Later<'a> = &'a dyn Fn() -> Result<f64>;

/// The color name of a pixel, as a place in NAMES.
pub fn name([r, g, b]: [u8; 3]) -> u8 {
    let (hi, lo) = (r.max(g).max(b) as i32, r.min(g).min(b) as i32);
    if hi < 45 {
        return 0;
    }
    let d = hi - lo;
    if d * 100 < hi * 16 {
        return if hi > 205 { 2 } else { 1 };
    }
    let (ri, gi, bi) = (r as i32, g as i32, b as i32);
    let part = |a: i32, b: i32| (a - b) as f32 / d as f32;
    let hue = if hi == ri { part(gi, bi).rem_euclid(6.0) } else if hi == gi { part(bi, ri) + 2.0 } else { part(ri, gi) + 4.0 } * 60.0;
    let to = [(16.0, 3), (42.0, 4), (65.0, 6), (165.0, 7), (197.0, 8), (255.0, 9), (290.0, 10), (345.0, 11)];
    match to.iter().find(|t| hue < t.0).map_or(3, |t| t.1) {
        4 if hi < 150 => 5,
        3 if hi > 200 && lo > 140 => 11,
        n => n,
    }
}
/// Which color names belong to that one. Orange and brown are the same color in light and shadow, so either name finds both.
fn of(color: &Value) -> Result<(usize, impl Fn([u8; 3]) -> bool + use<>)> {
    let Some(i) = NAMES.iter().position(|n| matches!(color, Value::Str(s) if s.as_str() == *n)) else {
        return raise(Kind::ValueError, format!("there is no color {}. The names are {}", ops::repr(color)?, NAMES.join(", ")));
    };
    Ok((i, move |px| { let n = name(px) as usize; if matches!(i, 4 | 5) { matches!(n, 4 | 5) } else { n == i } }))
}
/// int(round(x))
fn whole(x: f64) -> Result<i64> {
    round_even(x).map(|v| if let Value::Int(n) = v { n } else if x < 0.0 { i64::MIN / 4 } else { i64::MAX / 4 })
}
fn tenth(x: f64) -> f64 {
    round_to(x, 1).unwrap_or(x)
}

#[derive(Clone, Copy)]
struct Part {
    l: usize,
    t: usize,
    r: usize,
    b: usize,
}
impl Reflex<'_> {
    fn area(&self, [x0, y0, x1, y1]: [f64; 4]) -> Result<Part> {
        let ((l, t), (r, b)) = ((self.to_screen)(x0, y0), (self.to_screen)(x1, y1));
        let (w, h) = (self.now.w as i64, self.now.h as i64);
        let (l, t) = (whole(l - self.box_.0 as f64)?, whole(t - self.box_.1 as f64)?);
        let (r, b) = (whole(r - self.box_.0 as f64)?, whole(b - self.box_.1 as f64)?);
        Ok(Part { l: l.min(w - 1).max(0) as usize, t: t.min(h - 1).max(0) as usize, r: r.min(w).max(1) as usize, b: b.min(h).max(1) as usize })
    }
    /// The board as shares of colors for each square, 0 where there is next to nothing.
    pub fn cells(&self, [x0, y0, x1, y1]: [f64; 4], cols: usize, rows: usize) -> Vec<Vec<[f64; 12]>> {
        const N: usize = 7;
        let ((l, t), (r, b)) = ((self.to_screen)(x0, y0), (self.to_screen)(x1, y1));
        let line = |count: usize, from: f64, to: f64, start: i32, most: usize| -> Vec<usize> {
            (0..count * N).map(|i| (from - start as f64 + (i as f64 + 0.5) * (to - from) / (count * N) as f64).clamp(0.0, most as f64 - 1.0) as usize).collect()
        };
        let (xs, ys) = (line(cols, l, r, self.box_.0, self.now.w), line(rows, t, b, self.box_.1, self.now.h));
        let mut counts = vec![vec![[0u32; 12]; cols]; rows];
        for (i, &y) in ys.iter().enumerate() {
            for (j, &x) in xs.iter().enumerate() {
                counts[i / N][j / N][name(self.now.at(x, y)) as usize] += 1;
            }
        }
        let share = |n: u32| { let v = n as f64 / (N * N) as f64; if v >= 0.04 { round_to(v, 2).unwrap_or(v) } else { 0.0 } };
        counts.into_iter().map(|row| row.into_iter().map(|c| c.map(share)).collect()).collect()
    }
    pub fn share(&self, at: [f64; 4], color: &Value) -> Result<f64> {
        let p = self.area(at)?;
        let (_, is) = of(color)?;
        let (mut all, mut hits) = (0, 0);
        for y in (p.t..p.b.max(p.t + 1)).step_by(2) {
            for x in (p.l..p.r.max(p.l + 1)).step_by(2) {
                all += 1;
                hits += is(self.now.at(x, y)) as u32;
            }
        }
        Ok(hits as f64 / all as f64)
    }
    pub fn color(&self, x: f64, y: f64) -> Result<&'static str> {
        let p = self.area([x, y, x + 1.0, y + 1.0])?;
        Ok(NAMES[name(self.now.at(p.l, p.t)) as usize])
    }
    pub fn find(&mut self, color: &Value, at: Where, least: Later) -> Result<Vec<Blob>> {
        let p = match at { Some(at) => self.area(at)?, None => Part { l: 0, t: 0, r: self.now.w, b: self.now.h } };
        let k = if (p.r as i64 - p.l as i64) * (p.b as i64 - p.t as i64) < 700_000 { 2 } else { 3 };
        let (i, is) = of(color)?;
        self.sought.insert(NAMES[i]);
        let (w, h) = (p.r.saturating_sub(p.l).div_ceil(k), p.b.saturating_sub(p.t).div_ceil(k));
        let mut spots = vec![false; w * h];
        let mut count = 0;
        let mut before = ([0; 3], is([0; 3]));
        for y in 0..h {
            let row = ((p.t + y * k) * self.now.w + p.l) * 3;
            for x in 0..w {
                let i = row + x * k * 3;
                let px = [self.now.rgb[i], self.now.rgb[i + 1], self.now.rgb[i + 2]];
                if px != before.0 { // most pixels are like the one before
                    before = (px, is(px));
                }
                spots[y * w + x] = before.1;
                count += before.1 as usize;
            }
        }
        if count == 0 || count > 120_000 {
            return Ok(vec![]);
        }
        self.found.insert(NAMES[i]);
        let (mut out, mut stack) = (vec![], vec![]);
        for start in 0..spots.len() {
            if !std::mem::take(&mut spots[start]) {
                continue;
            }
            stack.push(start);
            let (mut n, mut l, mut r, mut t, mut b) = (0usize, w, 0, h, 0);
            while let Some(i) = stack.pop() {
                let (x, y) = (i % w, i / w);
                (n, l, r, t, b) = (n + 1, l.min(x), r.max(x), t.min(y), b.max(y));
                for (ok, o) in [(x + 1 < w, i + 1), (x > 0, i.wrapping_sub(1)), (y + 1 < h, i + w), (y > 0, i.wrapping_sub(w))] {
                    if ok && std::mem::take(&mut spots[o]) {
                        stack.push(o);
                    }
                }
            }
            if (n * k * k) as f64 >= least()? * (self.scale * self.scale) {
                let middle = |from: i32, part: usize, a: usize, b: usize, zero: f64| tenth((from as f64 + part as f64 + (a + b + 1) as f64 / 2.0 * k as f64 - zero) / self.scale);
                let size = |a: usize, b: usize| tenth(((b - a + 1) * k) as f64 / self.scale);
                out.push((n, [middle(self.box_.0, p.l, l, r, self.zero.0), middle(self.box_.1, p.t, t, b, self.zero.1), size(l, r), size(t, b)]));
            }
        }
        out.sort_by(|a, b| b.partial_cmp(a).unwrap_or(std::cmp::Ordering::Equal));
        out.truncate(40);
        Ok(out.into_iter().map(|o| o.1).collect())
    }
    /// find(), with the speed of each blob: how far it came from the nearest one of about the same size a moment ago.
    pub fn moving(&mut self, color: &Value, at: Where, least: Later) -> Result<Vec<(Blob, i64, i64)>> {
        let now = self.at;
        let blobs = self.find(color, at, least)?;
        let key = (ops::str(color)?, at.map(|a| a.map(|x| (x + 0.0).to_bits())), least()?.to_bits());
        let past: &mut VecDeque<(f64, Vec<Blob>)> = self.seen.entry(key).or_default();
        while past.len() > 1 && now - past[1].0 >= 0.06 {
            past.pop_front();
        }
        let mut out = vec![];
        for b in &blobs {
            let mut v = [0.0, 0.0];
            if let Some((then, old)) = past.front() && now - then > 0.012 {
                let gone = now - then;
                let far = |o: &Blob| (o[0] - b[0]).powi(2) + (o[1] - b[1]).powi(2);
                let alike = |o: &&Blob| (o[2] - b[2]).abs() <= 6.0 + 0.35 * o[2].max(b[2]) && (o[3] - b[3]).abs() <= 6.0 + 0.35 * o[3].max(b[3]);
                let near = old.iter().filter(alike).fold(None, |best: Option<&Blob>, o| if best.is_some_and(|b| far(b) <= far(o)) { best } else { Some(o) });
                if let Some(o) = near && (o[0] - b[0]).hypot(o[1] - b[1]) < 20.0 + 2500.0 * gone {
                    // the edges: something that is still coming into the area grows, and its middle moves at half the speed
                    v = [0, 1].map(|i| {
                        let (p, q) = ((b[i] - b[i + 2] / 2.0) - (o[i] - o[i + 2] / 2.0), (b[i] + b[i + 2] / 2.0) - (o[i] + o[i + 2] / 2.0));
                        (if q.abs() > p.abs() { q } else { p }) / gone
                    });
                }
            }
            out.push((*b, py::round(v[0]), py::round(v[1])));
        }
        if past.len() == 60 {
            past.pop_front();
        }
        past.push_back((now, blobs));
        Ok(out)
    }
    /// Seconds until the nearest blob that moves that way has its middle at that place.
    pub fn coming(&mut self, color: &Value, area: [f64; 4], to: Later, way: &str) -> Result<Option<f64>> {
        let (i, sign) = match way { "right" => (0, 1.0), "up" => (1, -1.0), "down" => (1, 1.0), _ => (0, -1.0) };
        let mut best: Option<f64> = None;
        for (b, x, y) in self.moving(color, Some(area), &|| Ok(30.0))? {
            let v = [x, y][i] as f64;
            if v * sign > 15.0 {
                let left = to()? - b[i];
                if left * sign > 0.0 && best.is_none_or(|b| left / v < b) {
                    best = Some(left / v);
                }
            }
        }
        best.map(|b| round_to(b, 3)).transpose()
    }
    /// For each of n columns, how much room there is above the bottom edge.
    pub fn lanes(&mut self, color: &Value, [x0, y0, x1, y1]: [f64; 4], n: i64) -> Result<Vec<i64>> {
        let mut out = vec![];
        for i in 0..n {
            let (w, i) = ((x1 - x0) / n as f64, i as f64);
            let p = self.area([x0 + w * (i + 0.15), y0, x0 + w * (i + 0.85), y1])?;
            let (_, is) = of(color)?;
            let wide = p.r.saturating_sub(p.l).div_ceil(2);
            let last = (p.t..p.b).step_by(2).enumerate().rfind(|(_, y)| (p.l..p.r).step_by(2).filter(|&x| is(self.now.at(x, *y))).count() as f64 / wide as f64 > 0.12);
            let room = p.b as i64 - p.t as i64 - last.map_or(0, |(i, _)| i as i64 * 2 + 2);
            out.push(whole(room as f64 / self.scale)?);
        }
        Ok(out)
    }
    /// Goes from left to right to the first obstacle, and gives its opening: the longest part of that column without the color.
    pub fn gap(&mut self, color: &Value, mut at: [f64; 4]) -> Result<Option<[f64; 3]>> {
        if let Some(me) = self.me && at[0] < me[2] + 25.0 && me[0] < at[2] { // what the player has passed does not matter, what it is still in does
            at[0] = me[0] - 4.0;
        }
        let p = self.area(at)?;
        let (_, is) = of(color)?;
        let (wide, high) = (p.r.saturating_sub(p.l).div_ceil(2), p.b.saturating_sub(p.t).div_ceil(2));
        let hit = |x: usize, y: usize| is(self.now.at(p.l + x * 2, p.t + y * 2));
        let Some(c) = (0..wide).find(|&x| (0..high).filter(|&y| hit(x, y)).count() as f64 / high as f64 > 0.2) else { return Ok(None) };
        let x = (c + 2).min(wide - 1);
        let edges: Vec<usize> = std::iter::once(0).chain((0..high).filter(|&y| hit(x, y)).map(|y| y + 1)).chain([high + 1]).collect();
        let k = (0..edges.len() - 1).fold(0, |k, i| if edges[i + 1] - edges[i] > edges[k + 1] - edges[k] { i } else { k });
        let (top, bottom) = (edges[k] as f64 * 2.0, (edges[k + 1] - 1) as f64 * 2.0);
        Ok(Some([
            tenth((self.box_.1 as f64 + p.t as f64 + (top + bottom) / 2.0 - self.zero.1) / self.scale),
            tenth((bottom - top) / self.scale),
            tenth((self.box_.0 as f64 + p.l as f64 + c as f64 * 2.0 - self.zero.0) / self.scale),
        ]))
    }
}

/// The colored things in a picture with their edges, measured, so that nobody has to guess a color or a place.
pub fn things(px: &Picture, most: usize) -> String {
    let mut look = Reflex::new(Box::new(|_| Picture::new(1, 1)), Box::new(crate::Nobody), Box::new(|x, y| (x, y)), vec![]);
    look.box_ = (0, 0, px.w as i32, px.h as i32);
    look.now = px.clone();
    let mut out = vec![];
    for name in NAMES.iter().filter(|n| **n != "brown") {
        let least = if matches!(*name, "black" | "gray" | "white") { 400.0 } else { 90.0 };
        for [x, y, w, h] in look.find(&(*name).into(), None, &|| Ok(least)).unwrap_or_default() {
            if w.min(h) > 5.0 && w * h < 0.8 * px.h as f64 * px.w as f64 {
                out.push((w * h, *name, x, y, w, h));
            }
        }
    }
    out.sort_by(|a, b| b.partial_cmp(a).unwrap_or(std::cmp::Ordering::Equal));
    out.truncate(most);
    out.sort_by_key(|o| o.1);
    let row = |(_, name, x, y, w, h): &(f64, &str, f64, f64, f64, f64)| format!("{name} [{},{},{},{}]", py::fixed0(x - w / 2.0), py::fixed0(y - h / 2.0), py::fixed0(x + w / 2.0), py::fixed0(y + h / 2.0));
    out.iter().map(row).collect::<Vec<_>>().join(", ")
}
