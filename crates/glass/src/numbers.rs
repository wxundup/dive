//! Numbers on everything that can be used, and the grid of nine for places without a name: what they say to click by voice.
//!
//! No label may cover another one, and each should leave its control readable. So every number has a dozen places around its control to choose from.
use std::sync::Arc;

use parking_lot::Mutex;
use windows::core::Result;

use crate::cues::{Cue, Spread};
use crate::glass::World;
use crate::notes::{INK, WHITE};
use crate::sketch::{Area, Spot};
use crate::surface::{Act, Canvas, Color, Next, Paint, SEMIBOLD};
use crate::words::whole;

const PAPER: Color = Color(INK.0, INK.1, INK.2, 245);
const LIGHT: Color = WHITE;
const EDGE: Color = Color(255, 255, 255, 170);
/// size of the digits, in points
const SIZE: f64 = 12.5;
const HIGH: f64 = 17.0;

/// A label: what is on it, and where.
#[derive(Clone, Debug, PartialEq)]
pub struct Tag {
    pub n: u32,
    pub area: Area,
}

/// The order in which people read: rows from the top, each from the left. What shares a row overlaps by half its height.
pub fn order(areas: &[Area]) -> Vec<usize> {
    let mut left: Vec<usize> = (0..areas.len()).collect();
    left.sort_by(|a, b| areas[*a].1.total_cmp(&areas[*b].1).then(areas[*a].0.total_cmp(&areas[*b].0)));
    let mut out = Vec::with_capacity(left.len());
    while let Some(&first) = left.first() {
        // a tall panel does not pull everything beside it into its row
        let (top, bottom) = (areas[first].1, areas[first].3.min(areas[first].1 + 48.0));
        let (mut row, rest): (Vec<usize>, Vec<usize>) = left.iter().partition(|i| {
            let (a, high) = (areas[**i], (areas[**i].3 - areas[**i].1).min(48.0));
            (bottom.min(a.1 + high) - top.max(a.1)) > 0.5 * high.min(bottom - top)
        });
        row.sort_by(|a, b| areas[*a].0.total_cmp(&areas[*b].0).then(areas[*a].1.total_cmp(&areas[*b].1)));
        out.extend(row);
        left = rest;
    }
    out
}

fn shared(a: Area, b: Area) -> f64 {
    (a.2.min(b.2) - a.0.max(b.0)).max(0.0) * (a.3.min(b.3) - a.1.max(b.1)).max(0.0)
}
/// Where the numbers go: one for each control in this order, counted up from 1. Those without room for a label of their own get none and are left for
/// the next turn. s: pixels for each point.
pub fn place(areas: &[Area], within: Area, s: f64) -> Vec<Option<Tag>> {
    let (mut out, mut taken, mut n): (Vec<Option<Tag>>, Vec<Area>, u32) = (vec![], vec![], 1);
    for a in areas {
        let (w, h) = ((n.to_string().len() as f64 * 7.6 + 8.0) * s, HIGH * s);
        let (cx, cy, wide, high) = ((a.0 + a.2) / 2.0, (a.1 + a.3) / 2.0, a.2 - a.0, a.3 - a.1);
        let row = cy - h / 2.0;
        // before it, on its corner, under it, over it, behind it, and inside when it is large
        let spots = [
            (a.0 - w + 3.0 * s, row, 0.0), (a.0 - w * 0.5, a.1 - h * 0.55, 0.5), (cx - w / 2.0, a.3 - 3.0 * s, 1.0), (cx - w / 2.0, a.1 - h + 3.0 * s, 1.2), (a.2 - 3.0 * s, row, 1.5), (a.2 - w * 0.5, a.1 - h * 0.55, 1.6),
            (a.2 - w * 0.5, a.3 - h * 0.45, 1.7), (a.0 - w * 0.5, a.3 - h * 0.45, 1.7), (a.0 + 2.0 * s, a.1 + 2.0 * s, 1.8), (a.2 - w - 2.0 * s, row, 1.9), (a.0 + 1.0 * s, row, 2.4), (cx - w / 2.0, row, 3.0), (a.2 - w - 2.0 * s, a.1 + 2.0 * s, 2.0),
        ];
        let best = spots.iter().filter_map(|&(x, y, worse)| {
            // back into the picture when it would stick out
            let (x, y) = (x.max(within.0 + 1.0).min(within.2 - w - 1.0), y.max(within.1 + 1.0).min(within.3 - h - 1.0));
            let me = (x.round(), y.round(), (x + w).round(), (y + h).round());
            if taken.iter().any(|t| shared((me.0 - 1.0, me.1 - 1.0, me.2 + 1.0, me.3 + 1.0), *t) > 0.0) {
                return None;
            }
            // what it covers of other controls counts more than of its own, and most of all the first letters of a name. A large area is mostly empty
            let mine = shared(me, *a) / (w * h).min(wide * high);
            let begins = if wide > 2.0 * w { shared(me, (a.0 + 5.0 * s, a.1 + 2.0 * s, a.0 + (wide * 0.45).min(70.0 * s), a.3 - 2.0 * s)) / (w * h) } else { 0.0 };
            let others: f64 = areas.iter().filter(|b| *b != a && (b.2 - b.0) * (b.3 - b.1) < 60_000.0 * s * s).map(|b| shared(me, *b) / (w * h)).sum();
            Some((worse + begins * 6.0 + mine * if wide > 4.0 * w { 0.5 } else { 3.0 } + others * 5.0, me))
        }).min_by(|a, b| a.0.total_cmp(&b.0));
        out.push(best.map(|(_, area)| {
            taken.push(area);
            n += 1;
            Tag { n: n - 1, area }
        }));
    }
    out
}

pub fn draw_tags(p: &Paint, tags: &[Tag], s: f64) -> Result<()> {
    let face = p.tools.face(SIZE * s, SEMIBOLD, false)?;
    for t in tags {
        let a = t.area;
        p.rounded((a.0 + 0.5, a.1 + 0.5, a.2 - 0.5, a.3 - 0.5), 4.5 * s, Some(PAPER), Some((EDGE, 1.0)))?;
        p.say(&face, &t.n.to_string(), (a.0 + a.2) / 2.0, (a.1 + a.3) / 2.0 - face.height() / 2.0 + face.ascent, LIGHT)?;
    }
    Ok(())
}

/// One of the nine parts, counted like the keys of a telephone.
pub fn ninth(a: Area, n: u32) -> Area {
    let (w, h, n) = ((a.2 - a.0) / 3.0, (a.3 - a.1) / 3.0, n.clamp(1, 9) - 1);
    let (l, t) = (a.0 + w * f64::from(n % 3), a.1 + h * f64::from(n / 3));
    (l, t, l + w, t + h)
}
fn digits(a: Area, s: f64) -> f64 {
    ((a.3 - a.1) * 0.14).min((a.2 - a.0) / 6.0).min(26.0 * s)
}
fn tiny(a: Area, s: f64) -> bool {
    digits(a, s) < 9.0 * s
}
/// Where the digits of a tiny grid stand: beside it, on the side that surely is on the screen.
fn key_of(a: Area, s: f64) -> Area {
    let (w, h, y) = (66.0 * s, 57.0 * s, (a.1 + a.3) / 2.0);
    let x = if a.0 > w + 12.0 * s { a.0 - w - 10.0 * s } else { a.2 + 10.0 * s };
    (x, (y - h / 2.0).max(0.0), x + w, (y - h / 2.0).max(0.0) + h)
}
/// The grid over a place. mark: where a drag begins.
pub fn draw_grid(p: &Paint, a: Area, mark: Option<Spot>, s: f64) -> Result<()> {
    let (w, h) = ((a.2 - a.0) / 3.0, (a.3 - a.1) / 3.0);
    let small = h.min(w) < 60.0 * s;
    // two colors, so it is seen on light and on dark
    for (c, wide) in [(Color(INK.0, INK.1, INK.2, 190), if small { 2.4 } else { 4.0 }), (WHITE, if small { 1.0 } else { 1.8 })] {
        for i in 0..4 {
            let (x, y, i) = (a.0 + w * f64::from(i), a.1 + h * f64::from(i), i);
            let outer = if i == 0 || i == 3 { 1.25 } else { 1.0 };
            p.stroke(&p.path(&[(x, a.1), (x, a.3)], false)?, c, wide * outer * s)?;
            p.stroke(&p.path(&[(a.0, y), (a.2, y)], false)?, c, wide * outer * s)?;
        }
    }
    if !tiny(a, s) {
        let size = digits(a, s);
        let face = p.tools.face(size, SEMIBOLD, false)?;
        for n in 1..=9 {
            let c = ninth(a, n);
            let (x, y) = ((c.0 + c.2) / 2.0, (c.1 + c.3) / 2.0);
            let line = y - face.height() / 2.0 + face.ascent;
            let (r, high, round) = if small { (p.tools.wide(&face, "0") / 2.0 + 3.0 * s, size * 0.62, 3.5) } else { (size * 0.72, size * 0.72, 8.0) };
            p.rounded((x - r, y - high, x + r, y + high), round * s, Some(PAPER.solid(0.88)), Some((EDGE, 1.0)))?;
            p.say(&face, &n.to_string(), x, line, LIGHT)?;
        }
    } else {
        // too small for digits: they stand beside it, laid out the same way
        let (key, face) = (key_of(a, s), p.tools.face(13.0 * s, SEMIBOLD, false)?);
        p.rounded(key, 7.0 * s, Some(PAPER), Some((EDGE, 1.0)))?;
        for n in 1..=9 {
            let c = ninth(key, n);
            p.say(&face, &n.to_string(), (c.0 + c.2) / 2.0, (c.1 + c.3) / 2.0 - face.height() / 2.0 + face.ascent, LIGHT)?;
        }
    }
    if let Some(m) = mark {
        p.circle(m, 8.0 * s, None, Some((Color(INK.0, INK.1, INK.2, 200), 5.0 * s)))?;
        p.circle(m, 8.0 * s, None, Some((WHITE, 2.6 * s)))?;
        p.circle(m, 2.4 * s, Some(WHITE), Some((Color(INK.0, INK.1, INK.2, 200), 1.0)))?;
    }
    Ok(())
}

/// The numbers and the grid on the screen, until they are taken away.
pub(crate) struct Labels {
    pub world: Arc<World>,
    pub inbox: Arc<Mutex<Option<Cue>>>,
    pub now: Option<Cue>,
    pub on: Vec<Spread>,
    pub drawn: bool,
}
impl Labels {
    fn draw(&mut self, on: &mut Canvas) -> Result<()> {
        // the old ones stay until the new ones are there, so nothing flickers
        let mut new = vec![];
        let Some(m) = &self.now else { self.on.clear(); (self.world.own)("ink of numbers", None); return Ok(()) };
        for screen in (self.world.screens)() {
            let (s, there) = ((self.world.scale)(screen), |a: &Area| { let (x, y) = ((a.0 + a.2) / 2.0, (a.1 + a.3) / 2.0); screen.0 as f64 <= x && x < screen.2 as f64 && screen.1 as f64 <= y && y < screen.3 as f64 });
            let tags: Vec<Tag> = m.tags.iter().filter(|t| there(&t.area)).cloned().collect();
            let grid = m.area.filter(there);
            let spot = m.came.filter(|p| there(&(p.0, p.1, p.0, p.1)));
            let all: Vec<Area> = tags.iter().map(|t| t.area).chain(grid).chain(grid.filter(|g| tiny(*g, s)).map(|g| key_of(g, s))).chain(spot.map(|p| (p.0 - 14.0 * s, p.1 - 14.0 * s, p.0 + 14.0 * s, p.1 + 14.0 * s))).collect();
            let Some(first) = all.first() else { continue };
            let a = all.iter().fold(*first, |a, b| (a.0.min(b.0), a.1.min(b.1), a.2.max(b.2), a.3.max(b.3)));
            let area = whole((a.0 - 4.0 * s, a.1 - 4.0 * s, a.2 + 4.0 * s, a.3 + 4.0 * s));
            (self.world.own)("ink of numbers", Some(area));
            let sheet = Spread::new(on, area, &[area])?;
            sheet.draw(|p| {
                if let Some(g) = grid {
                    draw_grid(p, g, spot, s)?;
                }
                draw_tags(p, &tags, s)
            })?;
            new.push(sheet);
        }
        self.on = new;
        Ok(())
    }
}
impl Act for Labels {
    fn step(&mut self, on: &mut Canvas, _: f64) -> Result<Next> {
        if let Some(new) = self.inbox.lock().take() {
            (self.now, self.drawn) = (Some(new).filter(|m| m.k != "hide"), false);
        }
        if !self.drawn {
            self.draw(on)?;
            self.drawn = true;
        }
        Ok(if self.now.is_some() { Next::Told } else { Next::Nothing })
    }
    fn forget(&mut self) {
        self.on.clear();
        self.drawn = false;
    }
}
