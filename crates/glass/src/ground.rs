//! What the words and pictures would stand on, and where on the screen there is room for them.
use dive_types::{Area as Pixels, Picture};

use crate::glass::World;
use crate::sketch::{Area, Spot};
use crate::surface::Color;

// --- what is behind -----------------------------------------------------------------
/// What the words would stand on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ground {
    /// nothing that would be in the way of reading
    pub calm: bool,
    pub color: Color,
}
/// The screen in squares: how much is going on in each of them.
pub struct Map {
    pub area: Area,
    cell: f64,
    cols: usize,
    rows: usize,
    /// sums from the top left corner on: squares where something is, red, green, blue, and the square of how light it is
    sums: Vec<[f64; 5]>,
}
impl Map {
    pub fn new(p: &Picture, area: Area, cell: f64) -> Self {
        let (cols, rows) = (((area.2 - area.0) / cell) as usize, ((area.3 - area.1) / cell) as usize);
        let mut sums = vec![[0.0; 5]; (cols + 1) * (rows + 1)];
        for row in 0..rows {
            for col in 0..cols {
                let (mut low, mut high, mut sum, n) = ([255u8; 3], [0u8; 3], [0.0; 3], 6);
                for i in 0..n * n {
                    let (x, y) = (((col as f64 + (i % n) as f64 / n as f64) * cell) as usize, ((row as f64 + (i / n) as f64 / n as f64) * cell) as usize);
                    let c = p.at(x.min(p.w - 1), y.min(p.h - 1));
                    for j in 0..3 {
                        (low[j], high[j]) = (low[j].min(c[j]), high[j].max(c[j]));
                        sum[j] += c[j] as f64;
                    }
                }
                // letters differ more from what is around them than the points of a photo do, and cost more to cover
                let range = (0..3).map(|j| high[j] - low[j]).max().unwrap_or(0);
                let busy = if range > 26 { (range as f64 / 170.0).min(1.0).powi(2).max(0.03) } else { 0.0 };
                let at = |c: usize, r: usize| c + r * (cols + 1);
                let (a, b, c) = (sums[at(col, row + 1)], sums[at(col + 1, row)], sums[at(col, row)]);
                let [r, g, b2] = sum.map(|v| v / 36.0);
                let own = [busy, r, g, b2, ((r + g + b2) / 3.0).powi(2)];
                sums[at(col + 1, row + 1)] = std::array::from_fn(|j| own[j] + a[j] + b[j] - c[j]);
            }
        }
        Self { area, cell, cols, rows, sums }
    }
    pub fn ground(&self, a: Area) -> (f64, Ground) {
        let col = |x: f64, up: bool| { let c = (x - self.area.0) / self.cell; (if up { c.ceil() } else { c.floor() }).clamp(0.0, self.cols as f64) as usize };
        let row = |y: f64, up: bool| { let c = (y - self.area.1) / self.cell; (if up { c.ceil() } else { c.floor() }).clamp(0.0, self.rows as f64) as usize };
        let (l, t, r, b) = (col(a.0, false), row(a.1, false), col(a.2, true), row(a.3, true));
        let n = (((r - l.min(r)) * (b - t.min(b))) as f64).max(1.0);
        let at = |c: usize, r: usize| self.sums[c + r * (self.cols + 1)];
        let (p, q, s, u) = (at(r, b), at(l, b), at(r, t), at(l, t));
        let sum: [f64; 5] = std::array::from_fn(|j| (p[j] - q[j] - s[j] + u[j]) / n);
        // half on a window and half beside it is not calm either, though each half is
        let spread = (sum[4] - ((sum[1] + sum[2] + sum[3]) / 3.0).powi(2)).max(0.0).sqrt();
        (sum[0] + (spread / 130.0).min(0.3), Ground { calm: sum[0] < 0.0008 && spread < 3.5, color: Color(sum[1] as u8, sum[2] as u8, sum[3] as u8, 255) })
    }
}
pub fn meet(a: Area, b: Area) -> bool {
    a.0 < b.2 && a.2 > b.0 && a.1 < b.3 && a.3 > b.1
}
pub fn wide(a: Pixels) -> Area {
    (a.0 as f64, a.1 as f64, a.2 as f64, a.3 as f64)
}
/// A place on the screen by its name.
pub fn side(name: &str, screen: Area, (w, h): Spot, k: f64) -> Spot {
    let (n, edge) = (name.to_lowercase(), 40.0 * k);
    let has = |all: &[&str]| all.iter().any(|w| n.contains(w));
    let (l, t, r, b) = screen;
    let x = if has(&["left"]) { l + edge } else if has(&["right"]) { r - edge - w } else { (l + r - w) / 2.0 };
    let y = if has(&["top", "upper", "up"]) { t + 84.0 * k } else if has(&["bottom", "lower", "down"]) { b - 90.0 * k - h } else { (t + b - h) / 2.0 };
    (x, y)
}
/// The same place, but on nothing: along that edge, a third of the screen at most, and only as far as it has to.
pub fn aside(map: &Map, name: &str, (w, h): Spot, not: &[Taken], k: f64) -> Spot {
    let (a, step) = (map.area, 24.0 * k);
    let at = side(name, a, (w, h), k);
    let (wide, high) = (a.2 - a.0, a.3 - a.1);
    let corner = at.0 != a.0 + (wide - w) / 2.0;
    let (mut best, mut out) = (f64::MAX, at);
    let ways = |far: f64| (0..=(far / step) as i32).flat_map(|n| [n, -n]).map(|n| n as f64 * step);
    for y in ways(high / 3.0).map(|d| at.1 + d).filter(|y| *y >= (a.1 + 84.0 * k).min(at.1) && *y + h <= (a.3 - 90.0 * k).max(at.1 + h)) {
        for x in ways(if corner { 0.0 } else { wide / 4.0 }).map(|d| at.0 + d).filter(|x| *x >= a.0.min(at.0) && *x + w <= a.2.max(at.0 + w)) {
            let own = (x, y, x + w, y + h);
            let off = (x - at.0).abs() / wide + (y - at.1).abs() / high;
            let cost = map.ground((own.0 - 6.0 * k, own.1 - 6.0 * k, own.2 + 6.0 * k, own.3 + 6.0 * k)).0 * 2.4 + off * 0.5 + if against(not, own) >= NEVER { 10.0 } else { 0.0 };
            if cost < best - 1e-9 { (best, out) = (cost, (x, y)) }
        }
    }
    out
}
/// A place that something else has, and how much that counts.
pub type Taken = (Area, f64);
/// Nothing is written there, unless there is no other place at all.
pub const NEVER: f64 = 4.0;
/// Something stands there only now and then: better on a quiet part of a window, but not on its text. A side they have named does not mind it.
pub const SELDOM: f64 = 0.3;
/// How much is against a place.
pub fn against(not: &[Taken], own: Area) -> f64 { not.iter().filter(|n| meet(own, n.0)).map(|n| n.1).fold(0.0, f64::max) }
/// Where nothing may be written: on other words and under the mouse.
pub fn taken(world: &World, others: &[Taken], k: f64) -> Vec<Taken> {
    let more = |a: Area, e: f64| (a.0 - e * k, a.1 - e * k, a.2 + e * k, a.3 + e * k);
    let (x, y, _) = (world.mouse)();
    let (x, y) = (x as f64, y as f64);
    others.iter().map(|a| (more(a.0, 10.0), a.1)).chain([((x - 30.0 * k, y - 30.0 * k, x + 40.0 * k, y + 40.0 * k), NEVER)]).collect()
}

