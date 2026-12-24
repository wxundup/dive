//! Words that Dive writes on the screen: a pen types them letter by letter in a free place, and they can be changed while they stand there.
//!
//! A dot appears first, a plate opens around it and grows with the words, and the dot runs ahead of the last letter. Over something calm there is no plate.
//! Another color is typed again, another size grows, another line is corrected where it differs, and what is over is wiped away.
use std::collections::{HashMap, hash_map::Entry};
use std::sync::Arc;

use dive_types::{Area as Pixels, Picture};
use parking_lot::Mutex;
use windows::core::Result;

use crate::cues::whole;
use crate::glass::{World, ease, ink};
use crate::sketch::{Area, Spot};
use crate::surface::{self, Act, BOLD, Bell, Button, Canvas, Color, Face, Layer, Next, Paint, REGULAR, SEMIBOLD, Sheet, Tools};

/// How large the letters are when nobody asks for another size, in points.
pub const SIZE: f64 = 20.0;
pub const SMALLEST: f64 = 10.0;
pub const LARGEST: f64 = 200.0;
/// letters each second, on a plate and without one. A long text goes faster, so that none takes longer than LONGEST.
const RATE: (f64, f64) = (75.0, 150.0);
const LONGEST: f64 = 1.6;
/// seconds
const DOT: f64 = 0.17;
const RESTS: f64 = 0.7;
const GROWS: f64 = 0.42;
const WIPES: f64 = 0.23;
const TICKS: f64 = 0.28;
/// How often it is looked where the mouse is, and whether what is behind bare words is still calm.
const LOOKS: f64 = 0.1;
const GROUND: f64 = 0.7;
const DARK: Color = Color(0x12, 0x10, 0x0f, 255);
const WHITE: Color = Color(0xff, 0xff, 0xff, 255);
const TICKED: Color = Color(0x3f, 0xc9, 0x74, 255);

/// How words look. What is None is chosen so that they can be read where they stand.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Style {
    /// in points, 20 without one
    pub size: Option<f64>,
    /// a name or #rrggbb
    pub color: Option<String>,
    /// behind the words: a color, or "none"
    pub paper: Option<String>,
    /// "handwriting", "serif", "typewriter" or the name of a font on this PC
    pub font: Option<String>,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
}
impl Style {
    pub fn points(&self) -> f64 {
        self.size.unwrap_or(SIZE).clamp(SMALLEST, LARGEST)
    }
}
/// Where words go.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Place {
    /// free room near the character, or near this place
    #[default]
    Free,
    Near(Area),
    /// free room near the character, once the card that it opens has its size
    Under,
    /// "top left", "right", "middle" and so on, on the screen they are on or would be on
    Side(String),
    /// their top left corner
    At(f64, f64),
    /// that far from where they are, in parts of the screen
    By(f64, f64),
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Note {
    pub id: u64,
    /// a line that begins with "- " is part of a list and can be ticked
    pub text: String,
    /// the lines that are done, counted from 0
    pub ticks: Vec<usize>,
    pub style: Style,
    pub place: Place,
}

/// What to write or take away.
#[derive(Clone, Debug)]
pub enum Do {
    /// writes it, or changes the one with this number
    Write(Note),
    Off(u64),
    Clear,
}

/// Font names behind the words people use for them, the first one that the PC has.
fn family(name: &str) -> Vec<&str> {
    match name.trim().to_lowercase().as_str() {
        "handwriting" | "handwritten" | "hand" | "cursive" | "script" => vec!["Ink Free", "Segoe Print", "Segoe Script"],
        "serif" | "book" | "newspaper" | "times" => vec!["Georgia", "Times New Roman"],
        "typewriter" | "monospace" | "mono" | "code" => vec!["Cascadia Mono", "Consolas", "Courier New"],
        "comic" | "comic sans" | "comic sans ms" => vec!["Comic Sans MS"],
        _ => vec![name.trim()],
    }
}
/// Whether there is a font of that name.
pub fn has_font(name: &str) -> bool {
    let known = || -> Result<bool> { let t = surface::tools()?; for n in family(name) { if t.font(n, 20.0, REGULAR, false)?.is_some() { return Ok(true) } } Ok(false) };
    known().unwrap_or(false)
}
fn face(tools: &Tools, s: &Style, px: f64) -> Result<Arc<Face>> {
    for name in s.font.iter().flat_map(|f| family(f)) {
        let weight = if s.bold || name == "Ink Free" { BOLD } else { REGULAR }; // it is thin as a hair otherwise
        if let Some(f) = tools.font(name, px, weight, s.italic)? {
            return Ok(f);
        }
    }
    let weight = if s.bold { SEMIBOLD } else { REGULAR };
    if s.italic { tools.slanted(px, weight) } else { tools.face(px, weight, false) }
}

/// 1 the same to 21 black on white.
pub fn contrast(a: Color, b: Color) -> f64 {
    let light = |c: Color| { let f = |v: u8| { let v = v as f64 / 255.0; if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) } }; 0.2126 * f(c.0) + 0.7152 * f(c.1) + 0.0722 * f(c.2) };
    let (a, b) = (light(a), light(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// The same color, darker or lighter so that it can be read on this ground. None when it would no longer be that color.
fn readable(c: Color, ground: Color) -> Option<Color> {
    let to = if contrast(ground, WHITE) > contrast(ground, DARK) { 255.0 } else { 0.0 };
    (0..6).map(|i| {
        let k = 1.0 - 0.05 * i as f64;
        let f = |v: u8| (to + (v as f64 - to) * k).round() as u8;
        Color(f(c.0), f(c.1), f(c.2), c.3)
    }).find(|c| contrast(*c, ground) >= 3.0)
}

// --- the words in rows ------------------------------------------------------------
/// One line as it stands on the screen: a part of an item, with the end of each letter as (letters up to there, x).
#[derive(Debug)]
struct Row {
    item: usize,
    text: String,
    /// letters of the item before this row
    from: usize,
    steps: Vec<(usize, f64)>,
    wide: f64,
    /// the line the letters stand on
    y: f64,
}
struct Lines {
    face: Arc<Face>,
    rows: Vec<Row>,
    /// letters of each item
    long: Vec<usize>,
    listed: Vec<bool>,
    w: f64,
    h: f64,
    /// room before the words of a list for its marks
    gutter: f64,
    pad: Spot,
    px: f64,
}
/// The items of a text, and which of them belong to a list.
fn items(text: &str) -> Vec<(String, bool)> {
    let all: Vec<(String, bool)> = text.lines().map(|l| {
        let l = l.trim();
        ["- ", "• ", "* "].iter().find_map(|m| l.strip_prefix(m)).map_or_else(|| (l.to_string(), false), |rest| (rest.trim().to_string(), true))
    }).filter(|l| !l.0.is_empty()).take(24).collect();
    if all.is_empty() { vec![(" ".into(), false)] } else { all }
}
/// Which lines are points of a list, counted as `ticks` are.
pub fn points(text: &str) -> Vec<usize> {
    items(text).iter().enumerate().filter(|(_, i)| i.1).map(|(n, _)| n).collect()
}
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
impl Lines {
    /// wide: the screen, which no text gets wider than.
    fn new(tools: &Tools, text: &str, s: &Style, k: f64, points: f64, wide: f64) -> Result<Self> {
        let px = points * k;
        let face = face(tools, s, px)?;
        let all = items(text);
        let listed: Vec<bool> = all.iter().map(|i| i.1).collect();
        let gutter = if listed.contains(&true) { px * 1.35 } else { 0.0 };
        let pad = (px * 0.8, px * 0.46);
        let most = (px * 24.0).min(wide * 0.84 - pad.0 * 2.0 - gutter).max(px * 4.0);
        let (mut rows, mut long, mut y, high) = (vec![], vec![], pad.1, face.height() * 1.04);
        for (item, (text, _)) in all.iter().enumerate() {
            let letters: Vec<char> = text.chars().collect();
            long.push(letters.len());
            if item > 0 { y += px * if gutter > 0.0 { 0.34 } else { 0.16 } }
            let steps = tools.steps(&face, text)?;
            for (a, b) in broken(&steps, &letters, most) {
                let from = if a == 0 { 0 } else { steps[a - 1].0 };
                let to = if b == 0 { 0 } else { steps[b - 1].0 };
                let row: String = letters[from..to].iter().collect();
                let steps = tools.steps(&face, &row)?;
                let wide = steps.last().map_or(0.0, |s| s.1);
                rows.push(Row { item, text: row, from, steps, wide, y: y + face.ascent });
                y += high;
            }
        }
        let w = rows.iter().map(|r| r.wide + if listed[r.item] { gutter } else { 0.0 }).fold(0.0, f64::max) + pad.0 * 2.0;
        Ok(Self { face, rows, long, listed, w: w.max(px * 2.2), h: y + pad.1, gutter, pad, px })
    }
    fn left(&self, item: usize) -> f64 {
        self.pad.0 + if self.listed[item] { self.gutter } else { 0.0 }
    }
    fn letters(&self) -> usize {
        self.long.iter().sum()
    }
    /// Where the pen is when that many letters of this item are written: behind the last one, in the middle of the row.
    fn pen(&self, item: usize, typed: f64) -> Spot {
        let rows: Vec<&Row> = self.rows.iter().filter(|r| r.item == item).collect();
        let row = rows.iter().rev().find(|r| r.from as f64 <= typed).or(rows.first());
        row.map_or((self.pad.0, self.h / 2.0), |r| (self.left(item) + r.reached(typed), r.y - self.face.ascent * 0.36))
    }
}
impl Row {
    /// How far along this row the pen is.
    fn reached(&self, typed: f64) -> f64 {
        let n = typed - self.from as f64;
        if n <= 0.0 { return 0.0 }
        let mut before = (0usize, 0.0);
        for s in &self.steps {
            if s.0 as f64 >= n {
                return before.1 + (s.1 - before.1) * ((n - before.0 as f64) / (s.0 - before.0).max(1) as f64).clamp(0.0, 1.0);
            }
            before = *s;
        }
        self.wide
    }
    /// The end of the last letter that is complete.
    fn whole(&self, typed: f64) -> f64 {
        let n = typed - self.from as f64;
        self.steps.iter().take_while(|s| s.0 as f64 <= n + 1e-6).last().map_or(0.0, |s| s.1)
    }
}

// --- what is behind -----------------------------------------------------------------
/// What the words would stand on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ground {
    /// nothing that would be in the way of reading
    pub calm: bool,
    pub color: Color,
}
/// The screen in squares: how much is going on in each of them.
struct Map {
    area: Area,
    cell: f64,
    cols: usize,
    rows: usize,
    /// sums from the top left corner on: squares where something is, red, green, blue, and the square of how light it is
    sums: Vec<[f64; 5]>,
}
impl Map {
    fn new(p: &Picture, area: Area, cell: f64) -> Self {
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
    fn ground(&self, a: Area) -> (f64, Ground) {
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
fn meet(a: Area, b: Area) -> bool {
    a.0 < b.2 && a.2 > b.0 && a.1 < b.3 && a.3 > b.1
}
fn wide(a: Pixels) -> Area {
    (a.0 as f64, a.1 as f64, a.2 as f64, a.3 as f64)
}
/// Free room for something of this size: near the place, on nothing, and never on what is in `not`.
fn room(map: &Map, (w, h): Spot, near: Area, not: &[Area], k: f64) -> Spot {
    let (edge, step) = (18.0 * k, 24.0 * k);
    let a = map.area;
    let (most_x, most_y) = ((a.2 - edge - w).max(a.0 + edge), (a.3 - 56.0 * k - h).max(a.1 + edge)); // the taskbar is at the bottom
    let far = (a.2 - a.0).hypot(a.3 - a.1);
    let (mut best, mut out) = (f64::MAX, (a.0 + edge, a.1 + edge));
    let mut y = a.1 + edge;
    while y <= most_y {
        let mut x = a.0 + edge;
        while x <= most_x {
            let own = (x, y, x + w, y + h);
            let gap = |lo: f64, hi: f64, a: f64, b: f64| (a - hi).max(lo - b).max(0.0);
            let off = gap(near.0, near.2, own.0, own.2).hypot(gap(near.1, near.3, own.1, own.3));
            // in line with it reads better than somewhere askew
            let askew = ((own.0 + own.2) / 2.0 - (near.0 + near.2) / 2.0).abs().min((own.0 - near.0).abs()) * 0.25;
            let cost = map.ground((own.0 - 6.0 * k, own.1 - 6.0 * k, own.2 + 6.0 * k, own.3 + 6.0 * k)).0 * 2.4 + (off + askew) / far * 1.5 + if not.iter().any(|n| meet(own, *n)) { 10.0 } else { 0.0 };
            if cost < best - 1e-9 {
                (best, out) = (cost, (x, y));
            }
            x += step;
        }
        y += step;
    }
    out
}
/// A place on the screen by its name.
fn side(name: &str, screen: Area, (w, h): Spot, k: f64) -> Spot {
    let (n, edge) = (name.to_lowercase(), 40.0 * k);
    let has = |all: &[&str]| all.iter().any(|w| n.contains(w));
    let (l, t, r, b) = screen;
    let x = if has(&["left"]) { l + edge } else if has(&["right"]) { r - edge - w } else { (l + r - w) / 2.0 };
    let y = if has(&["top", "upper", "up"]) { t + 84.0 * k } else if has(&["bottom", "lower", "down"]) { b - 90.0 * k - h } else { (t + b - h) / 2.0 };
    (x, y)
}
/// The same place, but on nothing: along that edge, a third of the screen at most, and only as far as it has to.
fn aside(map: &Map, name: &str, (w, h): Spot, not: &[Area], k: f64) -> Spot {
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
            let cost = map.ground((own.0 - 6.0 * k, own.1 - 6.0 * k, own.2 + 6.0 * k, own.3 + 6.0 * k)).0 * 2.4 + off * 0.5 + if not.iter().any(|n| meet(own, *n)) { 10.0 } else { 0.0 };
            if cost < best - 1e-9 { (best, out) = (cost, (x, y)) }
        }
    }
    out
}
/// Where nothing may be written: on other words, on the character and under the mouse.
fn taken(world: &World, others: &[Area], k: f64) -> Vec<Area> {
    let more = |a: Area, e: f64| (a.0 - e * k, a.1 - e * k, a.2 + e * k, a.3 + e * k);
    let (x, y, _) = (world.mouse)();
    let (x, y) = (x as f64, y as f64);
    others.iter().copied().chain((world.pip)().map(wide)).map(|a| more(a, 10.0)).chain([(x - 30.0 * k, y - 30.0 * k, x + 40.0 * k, y + 40.0 * k)]).collect()
}

// --- one note ------------------------------------------------------------------------
/// Something on its way from one value to another.
#[derive(Clone, Copy, Debug)]
struct Way {
    from: f64,
    to: f64,
    began: f64,
    takes: f64,
}
impl Way {
    fn still(v: f64) -> Self {
        Self { from: v, to: v, began: 0.0, takes: 0.0 }
    }
    fn at(&self, now: f64) -> f64 {
        if now >= self.began + self.takes { self.to } else { let k = ((now - self.began) / self.takes).clamp(0.0, 1.0); self.from + (self.to - self.from) * (k * k * (3.0 - 2.0 * k)) }
    }
    fn go(&mut self, to: f64, now: f64, takes: f64) {
        if to != self.to {
            *self = Self { from: self.at(now), to, began: now, takes };
        }
    }
    fn moves(&self, now: f64) -> bool {
        now < self.began + self.takes
    }
}
struct Shown {
    note: Note,
    screen: Area,
    k: f64,
    ground: Ground,
    /// chosen or asked for
    ink: Color,
    paper: Option<Color>,
    old_paper: Color,
    lines: Lines,
    /// letters of each item that are written
    typed: Vec<f64>,
    ticked: HashMap<usize, f64>,
    /// when the pen begins, and when it had nothing more to write
    begins: f64,
    rested: Option<f64>,
    /// the item it wrote last
    last: usize,
    born: f64,
    /// the plate follows the pen
    open: Spot,
    size: Way,
    x: Way,
    y: Way,
    plate: Way,
    /// the frame around it while its size changes: until when
    framed: Option<f64>,
    gone: Option<f64>,
    /// the mouse is on it since; the close button shows
    over: Option<f64>,
    /// a mouse button is down, so that one click counts once
    pressed: bool,
    cross: Way,
    looked: f64,
    drawn: bool,
    calm: bool,
}
impl Shown {
    fn new(world: &World, tools: &Tools, note: Note, others: &[Area], now: f64, calm: bool) -> Result<Self> {
        let screens = (world.screens)();
        let pip = (world.pip)();
        let near = match &note.place {
            Place::Near(a) => *a,
            Place::At(x, y) => (*x, *y, *x, *y),
            _ => pip.map(wide).or_else(|| screens.first().map(|s| { let s = wide(*s); ((s.0 + s.2) / 2.0, s.1, (s.0 + s.2) / 2.0, s.1 + 40.0) })).unwrap_or_default(),
        };
        let mid = ((near.0 + near.2) / 2.0, (near.1 + near.3) / 2.0);
        let on = screens.iter().find(|s| { let s = wide(**s); s.0 <= mid.0 && mid.0 < s.2 && s.1 <= mid.1 && mid.1 < s.3 }).or(screens.first()).copied().unwrap_or((0, 0, 1920, 1080));
        let (screen, k) = (wide(on), (world.scale)(on));
        let lines = Lines::new(tools, &note.text, &note.style, k, note.style.points(), screen.2 - screen.0)?;
        let picture = (world.grab)(on);
        let map = Map::new(&picture, screen, 12.0 * k);
        let mut not = taken(world, others, k);
        if let Place::Near(a) = &note.place { not.push((a.0 - 8.0 * k, a.1 - 8.0 * k, a.2 + 8.0 * k, a.3 + 8.0 * k)) }
        let size = (lines.w, lines.h);
        let at = match &note.place {
            Place::Side(name) => aside(&map, name, size, &not, k),
            Place::At(x, y) => (*x, *y),
            _ => room(&map, size, near, &not, k),
        };
        let at = inside(at, size, screen, k);
        let ground = map.ground((at.0, at.1, at.0 + size.0, at.1 + size.1)).1;
        let items = lines.long.len();
        let points = note.style.points();
        let mut me = Self {
            screen, k, ground, ink: WHITE, paper: None, old_paper: DARK, typed: vec![0.0; items], ticked: note.ticks.iter().map(|i| (*i, now)).collect(), begins: now + DOT, rested: None, last: items - 1, born: now, open: (0.0, 0.0),
            size: Way::still(points), x: Way::still(at.0), y: Way::still(at.1), plate: Way::still(0.0), framed: None, gone: None, over: None, pressed: false, cross: Way::still(0.0), looked: now, drawn: false, calm, lines, note,
        };
        me.colors(now);
        me.plate = Way::still(me.paper.is_some() as u8 as f64);
        if calm { me.all_there() }
        Ok(me)
    }
    fn all_there(&mut self) {
        self.typed = self.lines.long.iter().map(|n| *n as f64).collect();
        self.open = (self.lines.w, self.lines.h);
        (self.begins, self.rested) = (self.born, Some(self.born - RESTS));
    }
    /// Ink and paper that can be read, whatever was asked for.
    fn colors(&mut self, now: f64) {
        let s = &self.note.style;
        let wanted = s.color.as_deref().filter(|c| Color::parse(c).is_some() || crate::glass::COLORS.iter().any(|n| n.0 == c.to_lowercase())).map(|c| ink(Some(c)));
        let given = s.paper.as_deref().map(|p| if p == "none" { None } else { Some(ink(Some(p))) });
        let bare_ink = if contrast(self.ground.color, WHITE) > contrast(self.ground.color, DARK) { WHITE } else { DARK };
        let on = |paper: Color| if contrast(paper, WHITE) >= 3.0 { WHITE } else { DARK };
        let (ink, paper) = match (wanted, given) {
            (Some(c), Some(Some(p))) => (if contrast(c, p) < 1.3 { on(p) } else { c }, Some(p)),
            (None, Some(Some(p))) => (on(p), Some(p)),
            (c, Some(None)) => (c.unwrap_or(bare_ink), None),
            (Some(c), None) => if let Some(c) = readable(c, self.ground.color).filter(|_| self.ground.calm) { (c, None) } else { (c, Some(if contrast(c, DARK) >= 3.0 { DARK } else { WHITE })) },
            (None, None) if self.ground.calm => (bare_ink, None),
            (None, None) => (WHITE, Some(DARK)),
        };
        if let Some(p) = self.paper.or(paper) { self.old_paper = p }
        self.plate.go(paper.is_some() as u8 as f64, now, 0.18);
        if paper.is_some() { self.old_paper = paper.unwrap_or(DARK) }
        (self.ink, self.paper) = (ink, paper);
    }
    fn change(&mut self, world: &World, tools: &Tools, note: Note, others: &[Area], now: f64) -> Result<()> {
        let old = std::mem::replace(&mut self.note, note);
        let (a, b) = (&old.style, &self.note.style);
        let again = a.color != b.color || a.font != b.font || a.bold != b.bold || a.italic != b.italic;
        let (points, was) = (b.points(), a.points());
        let texts = (items(&old.text), items(&self.note.text));
        self.gone = None;
        if points != was {
            let far = if self.calm { 0.0 } else { GROWS };
            self.size.go(points, now, far);
            // the frame is there a moment before anything moves
            if !self.calm { (self.size.began, self.framed) = (now + 0.12, Some(now + 0.12 + GROWS + 0.12)) }
        }
        self.lines = Lines::new(tools, &self.note.text, &self.note.style, self.k, points, self.screen.2 - self.screen.0)?;
        let size = (self.lines.w, self.lines.h);
        let begun = if points != was && !self.calm { now + 0.12 } else { now };
        let to = match (&self.note.place, old.place == self.note.place) {
            (Place::Side(name), false) => aside(&Map::new(&(world.grab)(whole(self.screen)), self.screen, 12.0 * self.k), name, size, &taken(world, others, self.k), self.k),
            (Place::At(x, y), false) => (*x, *y),
            (Place::By(x, y), _) => (self.x.to + x * (self.screen.2 - self.screen.0), self.y.to + y * (self.screen.3 - self.screen.1)),
            _ => {
                // it grows from its middle when there is room, and from its left edge as long as it is small
                let (x, y) = (self.x.to, self.y.to);
                if points != was { let f = points / was; (x - (size.0 - size.0 / f) * 0.12, y - (size.1 - size.1 / f) * 0.12) } else { (x, y) }
            }
        };
        let to = inside(to, size, self.screen, self.k);
        for (way, to) in [(&mut self.x, to.0), (&mut self.y, to.1)] {
            way.go(to, now, if self.calm { 0.0 } else { GROWS });
            if way.moves(now) { way.began = begun }
        }
        self.colors(now);
        let typed = std::mem::take(&mut self.typed);
        self.typed = (0..self.lines.long.len()).map(|i| {
            if again { return 0.0 }
            let Some((was, _)) = texts.0.get(i) else { return 0.0 };
            let same = was.chars().zip(texts.1[i].0.chars()).take_while(|(a, b)| a == b).count();
            typed.get(i).copied().unwrap_or(0.0).min(same as f64)
        }).collect();
        self.ticked.retain(|i, _| self.note.ticks.contains(i));
        for i in &self.note.ticks { self.ticked.entry(*i).or_insert(now); }
        let left = self.typed.iter().zip(&self.lines.long).any(|(a, b)| *a < *b as f64);
        if self.calm && (left || points != was) {
            self.all_there();
        } else if left {
            (self.begins, self.rested) = (now + 0.09, None);
            if again { self.open.0 = self.open.0.min(self.lines.h * 1.2) }
        } else {
            self.open = size;
        }
        self.drawn = false;
        Ok(())
    }
    /// The area it takes, now.
    fn area(&self, now: f64) -> Area {
        let (x, y) = (self.x.at(now), self.y.at(now));
        (x, y, x + self.lines.w * self.grown(now), y + self.lines.h * self.grown(now))
    }
    /// How large it is, compared with what it is going to be.
    fn grown(&self, now: f64) -> f64 {
        self.size.at(now) / self.size.to
    }
    /// The item that is being written.
    fn writes(&self) -> Option<usize> {
        self.typed.iter().zip(&self.lines.long).position(|(a, b)| *a < *b as f64)
    }
    /// Lets the time pass. Whether it has to be drawn again.
    fn step(&mut self, now: f64, passed: f64) -> bool {
        let before = self.writes().is_some();
        if now >= self.begins && self.gone.is_none() {
            let rate = if self.paper.is_some() { RATE.0 } else { RATE.1 }.max(self.lines.letters() as f64 / LONGEST);
            let mut left = rate * passed.min(now - self.begins);
            while left > 0.0 && let Some(i) = self.writes() {
                let step = (self.lines.long[i] as f64 - self.typed[i]).min(left);
                self.last = i;
                self.typed[i] += step;
                left -= step;
            }
            if self.writes().is_none() && self.rested.is_none() { self.rested = Some(now) }
        }
        let want = self.wanted(now);
        let k = if self.calm { 1.0 } else { 1.0 - (-passed * 26.0).exp() };
        let was = self.open;
        self.open.0 += (want.0 - self.open.0) * k;
        self.open.1 += (want.1 - self.open.1) * k;
        if (want.0 - self.open.0).abs() < 0.3 && (want.1 - self.open.1).abs() < 0.3 { self.open = want }
        let ticking = self.ticked.values().any(|t| now < t + TICKS + 0.1);
        let resting = self.rested.is_some_and(|t| now < t + RESTS + 0.25);
        let first = !std::mem::replace(&mut self.drawn, true);
        first || before || resting || was != self.open || now < self.begins || ticking || self.gone.is_some() || self.framed.is_some_and(|t| now < t + 0.15) || [self.size, self.plate, self.cross].iter().any(|w| w.moves(now - 0.03))
    }
    fn moves(&self, now: f64) -> bool {
        self.x.moves(now - 0.03) || self.y.moves(now - 0.03)
    }
    /// The size of the plate that goes with what is written.
    fn wanted(&self, now: f64) -> Spot {
        let Some(item) = self.writes() else {
            let room = if self.rested.is_some_and(|t| now < t + RESTS) && self.lines.rows.len() == 1 { self.dot() * 2.0 } else { 0.0 };
            return (self.lines.w + room, self.lines.h);
        };
        let pen = self.lines.pen(item, self.typed[item]);
        let done = self.lines.rows.iter().filter(|r| r.item < item || r.item == item && (r.from as f64) < self.typed[item]).map(|r| self.lines.left(r.item) + r.wide.min(if r.item < item { r.wide } else { r.reached(self.typed[item]) })).fold(0.0, f64::max);
        let row = self.lines.rows.iter().filter(|r| r.item == item).rev().find(|r| r.from as f64 <= self.typed[item]).map_or(self.lines.h, |r| r.y + self.lines.face.descent + self.lines.pad.1);
        ((done.max(pen.0 + self.dot() * 2.4) + self.lines.pad.0).max(self.lines.px * 2.2), row.min(self.lines.h))
    }
    /// Half the width of the pen.
    fn dot(&self) -> f64 {
        self.lines.px * 0.4
    }
    /// Paints it with its top left corner at 0, 0.
    fn paint(&self, p: &Paint, now: f64) -> Result<()> {
        let k = self.k;
        let Some(gone) = self.gone else { return self.all(p, now) };
        if self.calm { return p.within(0.0, 0.0, 1.0, 1.0 - ((now - gone) / WIPES).clamp(0.0, 1.0), |p| self.all(p, now)) }
        let (w, h, f) = (self.lines.w, self.lines.h, ((now - gone) / WIPES).clamp(0.0, 1.0));
        p.clip((-8.0 * k + (w + 16.0 * k) * f, -40.0 * k, w + 60.0 * k, h + 40.0 * k), |p| self.all(p, now))
    }
    fn all(&self, p: &Paint, now: f64) -> Result<()> {
        let (k, g) = (self.k, self.grown(now));
        p.within(0.0, 0.0, g, 1.0, |p| self.words(p, now))?;
        let area = (0.0, 0.0, self.lines.w * g, self.lines.h * g);
        if let Some(until) = self.framed {
            let a = ((until - GROWS - 0.24 - now).abs() / 0.1).min(1.0).min(((until + 0.12 - now) / 0.12).clamp(0.0, 1.0));
            let e = 7.0 * k;
            let c = if self.ground.color.lightness() > 140 && self.paper.is_none() { DARK } else { crate::cues::accent() };
            p.within(0.0, 0.0, 1.0, a, |p| p.dashes((area.0 - e, area.1 - e, area.2 + e, area.3 + e), 8.0 * k, c, 1.8 * k))?;
        }
        let a = self.cross.at(now);
        if a > 0.0 {
            let (at, r) = (cross(k), 11.0 * k);
            p.within(0.0, 0.0, 1.0, a, |p| {
                p.circle(at, r, Some(Color(0x3a, 0x35, 0x31, 255)), Some((Color(255, 240, 225, 90), k)))?;
                for (a, b) in [(-1.0, 1.0), (1.0, -1.0)] {
                    let e = 3.6 * k;
                    p.stroke(&p.path(&[(at.0 - e * a, at.1 - e * b * a), (at.0 + e * a, at.1 + e * b * a)], false)?, WHITE, 1.8 * k)?;
                }
                Ok(())
            })?;
        }
        Ok(())
    }
    fn words(&self, p: &Paint, now: f64) -> Result<()> {
        let (l, k) = (&self.lines, self.k);
        let seen = if self.calm { 1.0 } else { ((now - self.born) / DOT).clamp(0.0, 1.0) };
        let plate = self.plate.at(now);
        let begun = now >= self.begins || self.typed.iter().any(|t| *t > 0.0);
        if plate > 0.0 {
            // a ring around the dot first, then the plate
            let first = l.rows.first().map_or(l.h / 2.0, |r| r.y - l.face.ascent * 0.36);
            let (w, h) = if begun { self.open } else { (0.0, 0.0) };
            let r = self.dot() * 1.55 * ease(seen);
            let at = (l.pad.0 + self.dot(), first);
            let box_ = if h < r * 2.0 || w < r * 2.0 { (at.0 - r, at.1 - r, at.0 + r, at.1 + r) } else { (0.0, 0.0, w, h) };
            let high = box_.3 - box_.1;
            let round = if l.rows.len() == 1 { high / 2.0 } else { (l.px * 0.85).min(high / 2.0) };
            p.within(0.0, 0.0, 1.0, plate, |p| p.rounded(box_, round, Some(self.old_paper), Some((Color(250, 225, 200, 46), k))))?;
        }
        for row in &l.rows {
            let typed = self.typed[row.item];
            let to = if typed >= l.long[row.item] as f64 { row.wide + l.px } else { row.whole(typed) };
            if to <= 0.0 { continue }
            let x = l.left(row.item);
            let c = if self.ticked.contains_key(&row.item) { self.ink.solid(0.62) } else { self.ink };
            let clip = (x - l.px, row.y - l.face.ascent - l.px * 0.3, x + to + 0.5, row.y + l.face.descent + l.px * 0.3);
            p.clip(clip, |p| p.write(&l.face, &row.text, x, row.y, c))?;
            if self.note.style.underline {
                let y = row.y + l.px * 0.14;
                p.stroke(&p.path(&[(x, y), (x + to.min(row.wide), y)], false)?, c, (l.px * 0.07).max(1.0))?;
            }
        }
        for (i, listed) in l.listed.iter().enumerate() {
            if !listed || self.typed[i] <= 0.0 { continue }
            let Some(row) = l.rows.iter().find(|r| r.item == i) else { continue };
            let (at, r) = ((l.pad.0 + l.px * 0.42, row.y - l.face.ascent * 0.36), l.px * 0.3);
            match self.ticked.get(&i) {
                Some(since) => {
                    let f = if self.calm { 1.0 } else { ease(((now - since) / TICKS).clamp(0.0, 1.0)) };
                    let points: Vec<Spot> = [(-0.42, 0.04), (-0.12, 0.34), (0.46, -0.36)].iter().map(|(x, y)| (at.0 + x * l.px, at.1 + y * l.px)).collect();
                    let turn = 0.34;
                    let end = |a: Spot, b: Spot, f: f64| (a.0 + (b.0 - a.0) * f, a.1 + (b.1 - a.1) * f);
                    let way = if f < turn { vec![points[0], end(points[0], points[1], f / turn)] } else { vec![points[0], points[1], end(points[1], points[2], (f - turn) / (1.0 - turn))] };
                    p.stroke(&p.path(&way, false)?, TICKED, l.px * 0.15)?;
                }
                None => p.circle(at, r, None, Some((self.ink.solid(0.55), l.px * 0.085)))?,
            }
        }
        // the pen
        let (at, a) = match (self.writes(), self.rested) {
            _ if self.calm => ((0.0, 0.0), 0.0),
            (Some(i), _) => { let at = l.pen(i, self.typed[i]); ((at.0 + self.dot() * 1.25, at.1), 1.0) }
            (None, Some(t)) => { let i = self.last.min(l.long.len() - 1); let at = l.pen(i, l.long[i] as f64); ((at.0 + self.dot() * 1.25, at.1), 1.0 - ((now - t - RESTS) / 0.16).clamp(0.0, 1.0)) }
            _ => ((0.0, 0.0), 0.0),
        };
        if a > 0.0 {
            let c = if self.note.style.color.is_some() { self.ink } else { self.pen() };
            p.circle(at, self.dot() * ease(((seen - 0.25) / 0.75).max(0.0)) * (0.4 + 0.6 * a), Some(c.solid(a)), None)?;
        }
        Ok(())
    }
    /// The pen has the color of the character where that can be seen.
    fn pen(&self) -> Color {
        let c = crate::cues::accent();
        if contrast(c, self.paper.unwrap_or(self.ground.color)) >= 1.5 { c } else { self.ink }
    }
}
/// Where the close button is, from the corner of the note.
fn cross(k: f64) -> Spot {
    (-3.0 * k, -3.0 * k)
}
fn inside(at: Spot, (w, h): Spot, screen: Area, k: f64) -> Spot {
    let e = 12.0 * k;
    (at.0.min(screen.2 - e - w).max(screen.0 + e), at.1.min(screen.3 - e - h).max(screen.1 + e))
}

// --- all of them ----------------------------------------------------------------------
/// What stands on the screen.
#[derive(Clone, Debug, PartialEq)]
pub struct Stands {
    pub id: u64,
    pub area: Area,
}
struct Inner {
    world: Arc<World>,
    inbox: Mutex<Vec<Do>>,
    seen: Mutex<Vec<Stands>>,
    bell: Bell,
}
/// Everything may be called from any thread.
#[derive(Clone)]
pub struct Notes(Arc<Inner>);
impl Notes {
    #[allow(clippy::type_complexity)]
    pub(crate) fn parts(world: Arc<World>, bell: Bell) -> (Self, Box<dyn FnOnce() -> Box<dyn Act> + Send>) {
        let me = Self(Arc::new(Inner { world, inbox: Default::default(), seen: Default::default(), bell }));
        let inner = me.0.clone();
        (me, Box::new(move || Box::new(Panes { board: Board::new(inner), panes: HashMap::new(), button: None })))
    }
    /// With a thread of its own.
    pub fn new(world: Arc<World>) -> Self {
        let bell = Bell::new();
        let (me, act) = Self::parts(world, bell.clone());
        surface::stage(bell, vec![act]);
        me
    }
    pub fn tell(&self, what: Do) {
        self.0.inbox.lock().push(what);
        self.0.bell.ring();
    }
    /// Where the notes are that stand there now.
    pub fn stand(&self) -> Vec<Stands> {
        self.0.seen.lock().clone()
    }
}

/// The notes without any window: they live and can be painted on anything.
pub struct Board {
    inner: Arc<Inner>,
    all: Vec<Shown>,
    /// those that wait for a card to open: since when, where the character was, and since when it holds still
    later: Vec<(Note, f64, Option<Pixels>, f64)>,
    /// where the character was at the last look
    pip: Option<Pixels>,
    last: f64,
    resting: bool,
}
impl Board {
    fn new(inner: Arc<Inner>) -> Self {
        Self { inner, all: vec![], later: vec![], pip: None, last: 0.0, resting: true }
    }
    /// For tests: whoever holds it lets the time pass.
    pub fn unseen(world: World) -> (Notes, Self) {
        let me = Notes(Arc::new(Inner { world: Arc::new(world), inbox: Default::default(), seen: Default::default(), bell: Bell::new() }));
        let inner = me.0.clone();
        (me, Self::new(inner))
    }
    /// Takes what came and lets the time pass. The numbers of those that have to be drawn again.
    pub fn step(&mut self, now: f64) -> Result<Vec<u64>> {
        let todo = std::mem::take(&mut *self.inner.inbox.lock());
        if self.all.is_empty() && self.later.is_empty() && todo.is_empty() { return Ok(vec![]) }
        let (passed, tools) = (if self.resting { surface::FRAME } else { (now - self.last).clamp(0.0, 0.1) }, surface::tools()?);
        self.last = now;
        let still = surface::calm();
        for d in todo {
            match d {
                Do::Write(note) => {
                    if let Some(i) = self.all.iter().position(|s| s.note.id == note.id) {
                        let others = self.others(note.id);
                        self.all[i].change(&self.inner.world, &tools, note, &others, now)?;
                    } else if let Some(l) = self.later.iter_mut().find(|l| l.0.id == note.id) {
                        l.0 = note;
                    } else if note.place == Place::Under {
                        self.later.push((note, now, (self.inner.world.pip)(), now));
                    } else {
                        self.puts(&tools, note, now, still)?;
                    }
                }
                Do::Off(id) => {
                    self.later.retain(|l| l.0.id != id);
                    self.all.iter_mut().filter(|s| s.note.id == id).for_each(|s| { s.gone.get_or_insert(now); });
                }
                Do::Clear => {
                    self.later.clear();
                    self.all.iter_mut().for_each(|s| { s.gone.get_or_insert(now); });
                }
            }
        }
        if !self.later.is_empty() {
            let pip = (self.inner.world.pip)();
            for l in self.later.iter_mut().filter(|l| l.2 != pip) { (l.2, l.3) = (pip, now) }
            for l in self.later.extract_if(.., |l| now - l.1 > 0.2 && now - l.3 > 0.1 || now - l.1 > 1.2).collect::<Vec<_>>() { self.puts(&tools, l.0, now, still)? }
        }
        self.all.retain(|s| s.gone.is_none_or(|t| now - t < WIPES));
        let mut out = vec![];
        for s in &mut self.all {
            if s.step(now, passed) { out.push(s.note.id) }
        }
        let stand: Vec<Stands> = self.all.iter().filter(|s| s.gone.is_none()).map(|s| Stands { id: s.note.id, area: s.area(now) }).collect();
        if *self.inner.seen.lock() != stand {
            for i in 0..6 {
                (self.inner.world.own)(&format!("note{i}"), stand.get(i).map(|s| { let (e, a) = (14.0, s.area); whole((a.0 - e, a.1 - e, a.2 + e, a.3 + e)) }));
            }
            *self.inner.seen.lock() = stand;
        }
        self.resting = out.is_empty() && self.later.is_empty() && !self.all.iter().any(|s| s.moves(now));
        Ok(out)
    }
    /// Where the other words are, or are going.
    fn others(&self, id: u64) -> Vec<Area> {
        self.all.iter().filter(|s| s.note.id != id && s.gone.is_none()).map(|s| s.area(f64::MAX)).collect()
    }
    /// The character has opened a card over them, or was put down there: they move out from under it.
    fn makes_room(&mut self, now: f64) {
        let pip = (self.inner.world.pip)();
        if std::mem::replace(&mut self.pip, pip) != pip { return } // it is still moving
        let Some(over) = pip.map(wide) else { return };
        for i in 0..self.all.len() {
            let s = &self.all[i];
            let a = s.area(f64::MAX);
            if s.gone.is_some() || !meet(a, over) || !meet(over, s.screen) { continue }
            let (size, k, not) = ((a.2 - a.0, a.3 - a.1), s.k, taken(&self.inner.world, &self.others(s.note.id), s.k));
            let map = Map::new(&(self.inner.world.grab)(whole(s.screen)), s.screen, 12.0 * k);
            let to = match &s.note.place { Place::Side(name) => aside(&map, name, size, &not, k), _ => room(&map, size, over, &not, k) };
            let to = inside(to, size, s.screen, k);
            if meet((to.0, to.1, to.0 + size.0, to.1 + size.1), over) { continue } // there is no room, so they stay
            let (s, takes) = (&mut self.all[i], if surface::calm() { 0.0 } else { GROWS });
            s.x.go(to.0, now, takes);
            s.y.go(to.1, now, takes);
            s.looked = now;
            self.resting = false;
        }
    }
    fn puts(&mut self, tools: &Tools, note: Note, now: f64, still: bool) -> Result<()> {
        let others = self.others(note.id);
        self.all.push(Shown::new(&self.inner.world, tools, note, &others, now, still)?);
        Ok(())
    }
    /// The one the mouse has been on for a moment gets a close button. Its place, when it has one.
    fn hover(&mut self, now: f64) -> Option<(u64, Pixels)> {
        let (x, y, down) = (self.inner.world.mouse)();
        let (x, y, mut out) = (x as f64, y as f64, None);
        for s in &mut self.all {
            let (a, e) = (s.area(now), 14.0 * s.k);
            let on = !down && s.gone.is_none() && a.0 - e <= x && x <= a.2 + e && a.1 - e <= y && y <= a.3 + e;
            // Dive's own mouse passes over it and clicks at once: that is no wish to close it
            s.over = if on { Some(s.over.unwrap_or(now)) } else if down { s.over } else { None };
            // a click goes through to what is below, so they want to see that
            if down && s.gone.is_none() && !s.pressed && s.over.is_some_and(|t| now - t > 0.15) { (self.inner.world.clicked)(s.note.id) }
            s.pressed = down;
            let shows = s.over.is_some_and(|t| now - t > 0.3);
            s.cross.go(shows as u8 as f64, now, 0.12);
            if shows {
                let (c, r) = (cross(s.k), 13.0 * s.k);
                out = Some((s.note.id, whole((a.0 + c.0 - r, a.1 + c.1 - r, a.0 + c.0 + r, a.1 + c.1 + r))));
            }
        }
        out
    }
    /// Bare words on something that is no longer calm get a plate.
    fn grounds(&mut self, now: f64) {
        for s in self.all.iter_mut().filter(|s| s.gone.is_none() && s.note.style.paper.is_none() && s.writes().is_none() && now - s.looked > GROUND) {
            s.looked = now;
            // only a narrow edge around the words, where nothing of ours is
            let (a, e) = (s.area(now), 9.0 * s.k);
            let edges = [(a.0 - e, a.1 - e, a.2 + e, a.1 - 1.0), (a.0 - e, a.3 + 1.0, a.2 + e, a.3 + e)];
            let mut all: Vec<Ground> = vec![];
            for edge in edges {
                let area = (edge.0.max(s.screen.0), edge.1.max(s.screen.1), edge.2.min(s.screen.2), edge.3.min(s.screen.3));
                if area.2 - area.0 < 8.0 || area.3 - area.1 < 3.0 { continue }
                let p = (self.inner.world.grab)(whole(area));
                all.push(Map::new(&p, (0.0, 0.0, p.w as f64, p.h as f64), (p.h as f64).max(2.0)).ground((0.0, 0.0, p.w as f64, p.h as f64)).1);
            }
            let Some(first) = all.first().copied() else { continue };
            let color = all.iter().max_by(|a, b| contrast(a.color, s.ink).total_cmp(&contrast(b.color, s.ink)).reverse()).map_or(first.color, |g| g.color);
            let ground = Ground { calm: all.iter().all(|g| g.calm) && all.iter().all(|g| contrast(g.color, first.color) < 1.6), color };
            let worse = s.paper.is_none() && (!ground.calm || contrast(ground.color, s.ink) < 3.0);
            // it gets a plate and keeps it: words that change their look back and forth cannot be read
            if worse {
                s.ground = Ground { calm: false, color };
                s.colors(now);
                s.drawn = false;
            }
        }
    }
    pub fn paint(&self, p: &Paint, now: f64) -> Result<()> {
        self.all.iter().try_for_each(|s| p.within(s.x.at(now), s.y.at(now), 1.0, 1.0, |p| s.paint(p, now)))
    }
    pub fn at_rest(&self) -> bool {
        self.resting
    }
    /// What it does between two moments of rest. Next::Told when nothing is on the screen that could change by itself.
    pub fn idles(&mut self, now: f64) {
        self.makes_room(now);
        self.grounds(now);
    }
}

struct Pane {
    sheet: Sheet,
    layers: HashMap<u64, Layer>,
}
struct Panes {
    board: Board,
    panes: HashMap<Pixels, Pane>,
    button: Option<(u64, Pixels, Button)>,
}
impl Act for Panes {
    fn step(&mut self, on: &mut Canvas, now: f64) -> Result<Next> {
        if Button::pressed() && let Some((id, ..)) = self.button.take() {
            self.board.inner.inbox.lock().push(Do::Off(id));
            (self.board.inner.world.closed)(id);
        }
        let place = self.board.hover(now);
        if self.button.as_ref().map(|b| (b.0, b.1)) != place {
            self.button = None;
            if let Some((id, a)) = place { self.button = Some((id, a, Button::new(a)?)) }
        }
        if self.board.at_rest() { self.board.idles(now) }
        let again = self.board.step(now)?;
        if self.board.all.is_empty() {
            (self.button, _) = (None, self.panes.clear());
            return Ok(if self.board.later.is_empty() { Next::Nothing } else { Next::Frame });
        }
        let dev = on.device()?;
        for s in &self.board.all {
            let screen = whole(s.screen);
            if let Entry::Vacant(e) = self.panes.entry(screen) { e.insert(Pane { sheet: Sheet::new(&dev, screen)?, layers: HashMap::new() }); }
            let Some(pane) = self.panes.get_mut(&screen) else { continue };
            // room for the frame, the pen behind the last letter and the close button, at the largest it is on its way
            let (g, e) = (s.grown(now).max(1.0).max(s.size.from / s.size.to), 26.0 * s.k + s.dot() * 3.0);
            let need = whole((-e, -e, (s.lines.w * g + e).ceil(), (s.lines.h * g + e).ceil()));
            let id = s.note.id;
            let fits = pane.layers.get(&id).is_some_and(|l| l.area.0 <= need.0 && l.area.2 >= need.2 && l.area.3 >= need.3);
            if !fits {
                if let Some(old) = pane.layers.remove(&id) { old.remove(&pane.sheet) }
                pane.layers.insert(id, Layer::new(&dev, &pane.sheet, need, None)?);
            }
            let Some(layer) = pane.layers.get_mut(&id) else { continue };
            if !fits || again.contains(&id) { layer.draw(|p| s.paint(p, now))? }
            layer.place(&pane.sheet, s.x.at(now), s.y.at(now), 1.0)?;
        }
        let ids: Vec<(Pixels, u64)> = self.board.all.iter().map(|s| (whole(s.screen), s.note.id)).collect();
        for (screen, pane) in &mut self.panes {
            let old: Vec<u64> = pane.layers.keys().copied().filter(|id| !ids.contains(&(*screen, *id))).collect();
            for id in old { if let Some(l) = pane.layers.remove(&id) { l.remove(&pane.sheet) } }
        }
        self.panes.retain(|_, p| !p.layers.is_empty());
        // a click lasts a moment, and is only looked for where it matters
        let soon = if self.board.all.iter().any(|s| s.over.is_some()) { LOOKS / 5.0 } else { LOOKS };
        Ok(if self.board.at_rest() { Next::At(now + soon) } else { Next::Frame })
    }
    fn forget(&mut self) {
        self.panes.clear();
        self.board.all.iter_mut().for_each(|s| s.drawn = false);
    }
}
