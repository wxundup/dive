//! Words, and the way the dot writes them: it runs through the line, the letters come up behind it, and it comes to rest as the period.
//! The times and distances are those of `script` in docs/look/dive-loop.html.
use std::cell::RefCell;
use std::collections::HashMap;
use std::f64::consts::PI;
use std::sync::Arc;

use windows::core::Result;

use crate::form::{mix, out, sine, span};
use crate::notes::{Style, items, line_face};
use crate::sketch::Spot;
use crate::surface::{Color, Face, Line, Paint, Tools};

/// What the dot is once everything is written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum End {
    /// the period
    Stop,
    /// the point of the question or exclamation mark
    Mark,
    /// it only stands behind the last letter, as in a field that is being filled in
    Open,
}
/// When it is written: from when on, for how long, and from which place of the way on. What lies before that place stands there already.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pace { pub a: f64, pub d: f64, pub from: f64 }
impl Pace {
    /// Long ago.
    pub const OVER: Pace = Pace { a: f64::MIN / 4.0, d: 1.0, from: 0.0 };
    pub fn end(&self) -> f64 { self.a + self.d }
}
/// Seconds for words that wide, in units of the film. Its four texts lie on this line, and long ones go faster, because nobody waits for a paragraph.
pub fn takes(wide: f64) -> f64 { (0.68 + 0.00118 * wide.min(1000.0) + 0.0004 * (wide - 1000.0).max(0.0)).min(3.0) }

/// A part of an item as it stands in one line, with the end of each letter as (letters up to there, x).
#[derive(Clone, Debug, Default)]
pub struct Row {
    pub item: usize,
    pub text: String,
    /// letters of the item before this row
    pub from: usize,
    pub steps: Vec<(usize, f64)>,
    pub wide: f64,
    pub x: f64,
    /// the line the letters stand on
    pub y: f64,
    /// letters that change their shape beside each other cannot appear one by one
    joined: bool,
    /// written from right to left
    back: bool,
    /// where on the way of the pen it begins
    s: f64,
    long: f64,
}
pub struct Script {
    /// of each item
    faces: Vec<Arc<Face>>,
    pub rows: Vec<Row>,
    /// letters of each item
    pub long: Vec<usize>,
    pub listed: Vec<bool>,
    pub w: f64,
    pub h: f64,
    pub px: f64,
    pub end: End,
    /// half the width of the period
    pub r: f64,
    /// the whole way of the pen
    pub total: f64,
    /// room before the words of a list for its marks
    gutter: f64,
    /// outlines of letters, by row and step
    edges: RefCell<HashMap<(usize, usize), Vec<Line>>>,
}
// the outlines are only ever used by the thread that draws
unsafe impl Send for Script {}
unsafe impl Sync for Script {}

/// Breaks an item into rows no wider than this, and so that the last one is not much shorter than the others.
fn broken(steps: &[(usize, f64)], text: &[char], most: f64) -> Vec<(usize, usize)> {
    let cut = |most: f64| {
        let (mut out, mut begin, mut space) = (vec![], 0usize, None::<usize>);
        let x = |n: usize| if n == 0 { 0.0 } else { steps[n - 1].1 };
        let mut i = 0;
        while i < steps.len() {
            if text[steps[i].0 - 1] == ' ' { space = Some(i) }
            if x(i + 1) - x(begin) > most && i > begin && text[steps[i].0 - 1] != ' ' {
                let end = space.filter(|s| *s > begin).unwrap_or(i);
                out.push((begin, end));
                begin = if space.is_some_and(|s| s > begin) { end + 1 } else { end };
                space = None;
                i = begin;
                continue;
            }
            i += 1;
        }
        out.push((begin, steps.len()));
        out
    };
    let first = cut(most);
    if first.len() < 2 { return first }
    let (mut low, mut high) = (most * 0.4, most);
    for _ in 0..7 {
        let mid = (low + high) / 2.0;
        if cut(mid).len() == first.len() { high = mid } else { low = mid }
    }
    cut(high)
}

impl Script {
    /// The words in this look, as large as px, and in rows no wider than `most`. The period at the end is left out, because the dot is it.
    pub fn new(tools: &Tools, text: &str, s: &Style, px: f64, most: f64, end: Option<End>) -> Result<Self> {
        let mut all = items(text);
        let faces = all.iter().map(|i| line_face(tools, s, &i.0, px)).collect::<Result<Vec<_>>>()?;
        let end = end.unwrap_or_else(|| match all.last_mut() {
            Some((t, _)) if t.ends_with(['?', '!']) => End::Mark,
            Some((t, _)) => { if t.ends_with('.') && !t.ends_with("..") && t.chars().count() > 1 { t.pop(); } End::Stop }
            None => End::Stop,
        });
        let listed: Vec<bool> = all.iter().map(|i| i.1).collect();
        let gutter = if listed.contains(&true) { px * 1.35 } else { 0.0 };
        let most = (most - gutter).max(px * 4.0);
        let (mut rows, mut long, mut y, high) = (vec![], vec![], 0.0, if px > 60.0 { 0.96 } else { 1.04 });
        for (item, (text, _)) in all.iter().enumerate() {
            let (letters, face): (Vec<char>, _) = (text.chars().collect(), &faces[item]);
            long.push(letters.len());
            if item > 0 { y += px * if gutter > 0.0 { 0.34 } else { 0.16 } }
            let steps = tools.steps(face, text)?;
            for (a, b) in broken(&steps, &letters, most) {
                let from = if a == 0 { 0 } else { steps[a - 1].0 };
                let to = if b == 0 { 0 } else { steps[b - 1].0 };
                let row: String = letters[from..to].iter().collect();
                let steps = tools.steps(face, &row)?;
                let (wide, back) = (steps.last().map_or(0.0, |s| s.1), row.chars().filter(|c| c.is_alphabetic()).take(1).any(|c| ('\u{590}'..'\u{900}').contains(&c)));
                let joined = row.chars().any(|c| ('\u{590}'..'\u{1100}').contains(&c));
                rows.push(Row { item, text: row, from, steps, wide, x: if listed[item] { gutter } else { 0.0 }, y: y + face.ascent, joined, back, ..Default::default() });
                y += face.height() * high;
            }
        }
        let mut me = Self::of(rows, px, end);
        me.h = me.rows.last().map_or(0.0, |r| r.y + faces[r.item].descent);
        (me.faces, me.long, me.listed, me.gutter) = (faces, long, listed, gutter);
        Ok(me)
    }
    /// Rows that are measured already.
    pub fn of(mut rows: Vec<Row>, px: f64, end: End) -> Self {
        let (r, n, mut s) = (px * 0.085, rows.len(), 0.0);
        for (i, row) in rows.iter_mut().enumerate() {
            row.s = s;
            row.long = px * 0.12 + if i + 1 < n { row.wide + px * 0.1 } else { match end {
                End::Stop => row.wide + px * 0.05 + r,
                // the middle of the last letter
                End::Mark => (row.steps.len().checked_sub(2).map_or(0.0, |j| row.steps[j].1) + row.wide) / 2.0 - px * 0.035,
                End::Open => row.wide,
            } };
            s += row.long + if i + 1 < n { px * 1.6 } else { 0.0 };
        }
        let w = rows.iter().map(|r| r.x + r.wide).fold(0.0, f64::max);
        Self { faces: vec![], w, h: rows.last().map_or(0.0, |r| r.y), long: vec![], listed: vec![], rows, px, end, r, total: s, gutter: 0.0, edges: Default::default() }
    }
    /// How far along the rows reach, for the time it takes.
    pub fn wide(&self) -> f64 { self.rows.iter().map(|r| r.wide).sum() }
    pub fn takes(&self, unit: f64, from: f64) -> f64 { takes((self.wide() - from).max(0.0) / unit) }
    /// Where it comes to rest.
    pub fn goal(&self) -> Spot { self.rows.last().map_or((0.0, 0.0), |r| (r.along(r.long, self.px), r.y - self.r)) }
    /// The place on the way that lies right before this letter of this item.
    pub fn before(&self, item: usize, letter: usize) -> f64 {
        let Some(r) = self.rows.iter().rev().find(|r| r.item == item && r.from <= letter).or(self.rows.iter().find(|r| r.item == item)) else { return self.total };
        r.s + r.steps.iter().take_while(|s| r.from + s.0 <= letter).last().map_or(0.0, |s| s.1 + self.px * 0.12)
    }
    /// Where the pen is at that time.
    pub fn at(&self, t: f64, p: &Pace) -> Spot {
        let k = ((t - p.a) / p.d.max(1e-6)).clamp(0.0, 1.0);
        let s = p.from + (self.total - p.from) * sine(k);
        let Some(i) = self.rows.iter().rposition(|r| s >= r.s) else { return (0.0, 0.0) };
        let (r, u) = (&self.rows[i], s - self.rows[i].s);
        let (mut x, mut y) = (r.along(u.min(r.long), self.px), r.y);
        if u > r.long && let Some(n) = self.rows.get(i + 1) {
            // on to the next line
            let k = sine((u - r.long) / (n.s - r.s - r.long));
            (x, y) = (mix(x, n.along(0.0, self.px), k), mix(y, n.y, k));
        }
        let hop = (u.min(r.long) / r.long * r.text.chars().count() as f64 * 1.1).sin().abs();
        (x, mix(y - self.px * 0.3 - hop * self.px * 0.1, y - self.r, span(k, 0.86, 0.14, sine)))
    }
    /// How far the letter with this end has come up, 0 to 1.
    fn came(&self, row: &Row, right: f64, t: f64, p: &Pace) -> f64 {
        let s = row.s + right + self.px * 0.12;
        if s <= p.from { return 1.0 }
        let u = ((s - p.from) / (self.total - p.from).max(1e-6)).clamp(0.0, 0.999);
        span(t, p.a + p.d * (1.0 - 2.0 * u).acos() / PI, 0.24, out)
    }
    /// How solid each letter is and how far below its place, for those that can be seen.
    pub fn letters(&self, t: f64, p: &Pace, gone: f64) -> Vec<(f64, f64)> {
        self.rows.iter().flat_map(|r| r.steps.iter().map(move |s| self.came(r, s.1, t, p))).filter(|k| *k > 0.0).map(|k| (k * (1.0 - gone), (1.0 - k) * self.px * 0.16 - gone * self.px * 0.5)).collect()
    }
    /// Whether anything of it still changes.
    pub fn moves(&self, t: f64, p: &Pace) -> bool { t < p.end() + 0.3 }

    /// Paints it with its top left corner at 0, 0. `alone`: the dot has gone on, so it has a period of its own.
    pub fn paint(&self, p: &Paint, t: f64, pace: &Pace, look: &Inks) -> Result<()> {
        if t < pace.a && pace.from <= 0.0 || look.gone >= 1.0 { return Ok(()) }
        if self.faces.is_empty() { return Ok(()) }
        let whole = !self.moves(t, pace);
        for pass in [false, true] {
            // the edge of all letters lies under all letters
            let Some(edge) = (if pass { Some(look.ink) } else { look.edge }) else { continue };
            let color = |item: usize| if pass && look.ticked.contains_key(&item) { edge.solid(edge.3 as f64 / 255.0 * 0.62) } else { edge };
            for (i, r) in self.rows.iter().enumerate() {
                let (last, face) = (i + 1 == self.rows.len(), &self.faces[r.item]);
                let letters = |p: &Paint, j: Option<usize>, x: f64, text: &str| -> Result<()> {
                    if pass { p.write(face, text, x, r.y, color(r.item))? }
                    if pass && !look.bold { return Ok(()) }
                    let mut all = self.edges.borrow_mut();
                    let lines = match all.entry((i, j.unwrap_or(usize::MAX))) { std::collections::hash_map::Entry::Occupied(e) => e.into_mut(), std::collections::hash_map::Entry::Vacant(e) => e.insert(p.outline(face, text, x, r.y)?) };
                    if pass { return lines.iter().try_for_each(|l| p.stroke(l, color(r.item), self.px * 0.045)) }
                    // a soft edge: wide and faint, then narrow and firm
                    for (wide, solid) in [(0.26, 0.16), (0.16, 0.24), (0.075, 0.6)] {
                        for l in lines.iter() { p.stroke(l, edge.solid(edge.3 as f64 / 255.0 * solid), (self.px * wide).max(1.5))? }
                    }
                    Ok(())
                };
                let cut = last && self.end == End::Mark && !look.alone;
                let top = r.y - self.px * 1.2;
                if r.joined {
                    let far = (((if whole { 1.0 } else { sine(((t - pace.a) / pace.d).clamp(0.0, 1.0)) }) * (self.total - pace.from) + pace.from - r.s) - self.px * 0.12).clamp(0.0, r.wide + self.px);
                    if far <= 0.0 { continue }
                    let a = if r.back { (r.x + r.wide - far, top, r.x + r.wide + self.px, r.y + self.px * 0.5) } else { (r.x - self.px, top, r.x + far, r.y + self.px * 0.5) };
                    p.clip(a, |p| p.within(0.0, -look.gone * self.px * 0.5, 1.0, 1.0 - look.gone, |p| letters(p, None, r.x, &r.text)))?;
                    continue;
                }
                if whole && look.gone <= 0.0 && !cut { letters(p, None, r.x, &r.text)?; continue }
                let (chars, mut before) = (r.text.chars().collect::<Vec<_>>(), (0usize, 0.0));
                for (j, s) in r.steps.iter().enumerate() {
                    let k = self.came(r, s.1, t, pace);
                    let (text, left) = (chars[before.0..s.0].iter().collect::<String>(), r.x + before.1);
                    before = *s;
                    if k <= 0.0 || text.trim().is_empty() { continue }
                    p.within(0.0, (1.0 - k) * self.px * 0.16 - look.gone * self.px * 0.5, 1.0, k * (1.0 - look.gone), |p| {
                        if !cut || j + 1 < r.steps.len() { return letters(p, Some(j), left, &text) }
                        p.clip((left - self.px, top, left + self.px * 2.0, r.y - self.px * 0.19), |p| letters(p, Some(j), left, &text))
                    })?;
                }
            }
            if look.alone && self.end == End::Stop && (whole || t >= pace.end()) {
                let (at, solid) = (self.goal(), 1.0 - look.gone);
                p.within(0.0, -look.gone * self.px * 0.5, 1.0, solid, |p| p.circle(at, self.r + if pass { 0.0 } else { self.px * 0.04 }, Some(if pass { edge } else { edge.solid(edge.3 as f64 / 255.0 * 0.7) }), None))?;
            }
        }
        if look.underline {
            for r in &self.rows {
                let far = if whole { r.wide } else { (sine(((t - pace.a) / pace.d).clamp(0.0, 1.0)) * (self.total - pace.from) + pace.from - r.s - self.px * 0.12).clamp(0.0, r.wide) };
                let (x, y) = (if r.back { r.x + r.wide - far } else { r.x }, r.y + self.px * 0.14);
                if far > 0.0 { p.within(0.0, 0.0, 1.0, 1.0 - look.gone, |p| p.stroke(&p.path(&[(x, y), (x + far, y)], false)?, look.ink, (self.px * 0.07).max(1.0)))? }
            }
        }
        self.marks(p, t, pace, look)
    }
    /// The rings and ticks before the points of a list.
    fn marks(&self, p: &Paint, t: f64, pace: &Pace, look: &Inks) -> Result<()> {
        for (i, _) in self.listed.iter().enumerate().filter(|l| *l.1) {
            let Some(row) = self.rows.iter().find(|r| r.item == i) else { continue };
            let k = if row.s < pace.from { 1.0 } else { self.came(row, 0.0, t, pace) };
            if k <= 0.0 { continue }
            let (at, px) = ((self.px * 0.42, row.y - self.faces[i].ascent * 0.36), self.px);
            p.within(0.0, -look.gone * px * 0.5, 1.0, k * (1.0 - look.gone), |p| match look.ticked.get(&i) {
                Some(since) => {
                    let f = if look.calm { 1.0 } else { span(t, *since, 0.28, out) };
                    let q: Vec<Spot> = [(-0.42, 0.04), (-0.12, 0.34), (0.46, -0.36)].iter().map(|(x, y)| (at.0 + x * px, at.1 + y * px)).collect();
                    let (turn, end) = (0.34, |a: Spot, b: Spot, f: f64| (mix(a.0, b.0, f), mix(a.1, b.1, f)));
                    let way = if f < turn { vec![q[0], end(q[0], q[1], f / turn)] } else { vec![q[0], q[1], end(q[1], q[2], (f - turn) / (1.0 - turn))] };
                    let line = p.path(&way, false)?;
                    if let Some(e) = look.edge { p.stroke(&line, e.solid(0.6), px * 0.24)? }
                    p.stroke(&line, look.ink, px * 0.15)
                }
                None => {
                    if let Some(e) = look.edge { p.circle(at, px * 0.27, None, Some((e.solid(0.6), px * 0.18)))? }
                    p.circle(at, px * 0.27, None, Some((look.ink.solid(0.62), px * 0.085)))
                }
            })?;
        }
        Ok(())
    }
}
impl Row {
    /// The place that far along it.
    fn along(&self, u: f64, px: f64) -> f64 { if self.back { self.x + self.wide + px * 0.12 - u } else { self.x - px * 0.12 + u } }
}
/// How it is painted this time.
#[derive(Clone, Debug)]
pub struct Inks {
    pub ink: Color,
    /// around the letters, over anything that is not calm
    pub edge: Option<Color>,
    /// 0 there to 1 gone
    pub gone: f64,
    pub alone: bool,
    pub underline: bool,
    /// thicker than the font has them
    pub bold: bool,
    /// the points of a list that are done, and since when
    pub ticked: HashMap<usize, f64>,
    pub calm: bool,
}
