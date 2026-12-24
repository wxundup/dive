//! Draws on the screen itself, over any window: circles, arrows, labels, highlights and sketches. The mouse goes through, and it can be recorded and shared.
//!
//! Marks belong to what they are drawn on. The follower watches the picture under them and moves them along when a page scrolls or a window moves,
//! hides them when something else is in front, and finds new places when they were made for words, such as "everything that says gold".
use std::collections::HashMap;
use std::f64::consts::TAU;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use dive_types::{Area as Pixels, Picture};
use parking_lot::Mutex;
use windows::Win32::Foundation::{HWND, POINT, RECT};
use windows::Win32::UI::WindowsAndMessaging::{GA_ROOT, GetAncestor, GetWindowRect, IsWindow, WindowFromPoint};
use windows::core::Result;

use crate::dice::{Random, random};
use crate::notes::{INK, WHITE, contrast};
use crate::follow::Follower;
use crate::sketch::{Area, Spot};
use crate::surface::{self, Act, BOLD, Bell, Canvas, Color, FRAME, Layer, Line, Next, Paint, Plate, SEMIBOLD, Sheet, Tools, clock};

pub const COLORS: [(&str, &str); 10] = [("red", "#ff5a4d"), ("orange", "#ff9a3d"), ("yellow", "#ffd23f"), ("green", "#4fcf7f"), ("blue", "#4da3ff"), ("purple", "#b07cff"), ("pink", "#ff7fb4"), ("white", "#ffffff"), ("black", "#1b1816"), ("gray", "#9aa3ad")];
pub const MOST: usize = 80;
const PAPER: Color = INK;
/// The orange of the shape.
pub const ORANGE: Color = Color(255, 84, 38, 255);

pub fn ease(k: f64) -> f64 {
    1.0 - (1.0 - k.clamp(0.0, 1.0)).powi(3)
}

/// A color by our names, by those of the web or by #rrggbb. Without one, orange.
pub fn ink(name: Option<&str>) -> Color {
    let name = name.unwrap_or("");
    let ours = COLORS.iter().find(|c| c.0 == name.to_lowercase()).map(|c| c.1);
    Color::parse(ours.unwrap_or(name)).unwrap_or(ORANGE)
}

/// One mark, as it is asked for. What is left out is chosen.
#[derive(Clone, Debug, PartialEq)]
pub struct Mark {
    /// circle, ellipse, box, rect, polygon, underline, strike, highlight, arrow, line, path, check, cross, number, text
    pub shape: String,
    /// what it is about, in screen pixels: an area, or points
    pub area: Option<Area>,
    pub points: Vec<Spot>,
    pub color: Option<String>,
    pub label: Option<String>,
    /// for "number"
    pub n: Option<String>,
    pub text: Option<String>,
    pub wide: Option<f64>,
    /// how solid the filling is, and its color if it is another one
    pub fill: Option<f64>,
    pub within: Option<String>,
    /// filled dark, so that words on it can be read over anything
    pub paper: bool,
    /// without the dark edge
    pub bare: bool,
    /// the points are joined by straight lines
    pub corners: bool,
    /// text: only the letters, without the dark label behind them
    pub plain: bool,
    pub size: Option<f64>,
    pub halo: bool,
    pub left: bool,
    /// decides how the hand trembles. None: another way every time
    pub seed: Option<f64>,
    /// the top of its screen, so that a label finds room
    pub roof: Option<f64>,
}
impl Default for Mark {
    fn default() -> Self {
        Self { shape: String::new(), area: None, points: vec![], color: None, label: None, n: None, text: None, wide: None, fill: None, within: None, paper: false, bare: false, corners: false, plain: false, size: None, halo: true, left: false, seed: None, roof: None }
    }
}

/// How far a circle around this reaches from its middle, across and up.
fn radii((l, t, r, b): Area, k: f64) -> Spot {
    let (w, h) = (r - l, b - t);
    // around a price of 95 by 30 it is as large as there, and around larger letters it keeps as much more room
    let room = (h * 0.57).clamp(13.0 * k, 34.0 * k);
    (w / 2.0 + room.max(w * 0.07) + if w > 2.5 * h { h * 0.35 } else { 0.0 }, h / 2.0 + room.max(h * 0.09))
}
/// A circle as a hand draws it, the one of the film: once round and a little further, never quite closed. k: pixels for each point of size.
pub fn r#loop(area: Area, k: f64) -> Vec<Spot> {
    let (l, t, r, b) = area;
    let (rx, ry) = radii(area, k);
    let n = (((rx + ry) / 5.0) as usize).clamp(48, 120);
    (0..=n).map(|i| {
        let u = i as f64 / n as f64;
        let (a, s) = (-2.1 + u * 6.75, 1.0 + 0.1 * (u - 0.5));
        ((l + r) / 2.0 + a.cos() * rx * s, (t + b) / 2.0 + a.sin() * ry * s)
    }).collect()
}

pub fn rounded(l: f64, t: f64, r: f64, b: f64, q: f64) -> Vec<Spot> {
    let mut out = vec![];
    for (x, y, a) in [(r - q, t + q, -90.0f64), (r - q, b - q, 0.0), (l + q, b - q, 90.0), (l + q, t + q, 180.0)] {
        out.extend((0..7).map(|i| { let a = (a + i as f64 * 15.0).to_radians(); (x + a.cos() * q, y + a.sin() * q) }));
    }
    out.push(out[0]);
    out
}

/// A soft line through the points.
pub fn smooth(points: &[Spot], n: usize) -> Vec<Spot> {
    if points.len() < 3 {
        return points.to_vec();
    }
    let p: Vec<Spot> = [&points[..1], points, &points[points.len() - 1..]].concat();
    let mut out = vec![];
    for w in p.windows(4) {
        for j in 0..n {
            let f = j as f64 / n as f64;
            let at = |a: f64, b: f64, c: f64, d: f64| 0.5 * (2.0 * b + (c - a) * f + (2.0 * a - 5.0 * b + 4.0 * c - d) * f * f + (3.0 * b - a - 3.0 * c + d) * f.powf(3.0));
            out.push((at(w[0].0, w[1].0, w[2].0, w[3].0), at(w[0].1, w[1].1, w[2].1, w[3].1)));
        }
    }
    out.push(points[points.len() - 1]);
    out
}

/// The area a mark is about, in screen pixels.
pub fn bounds(m: &Mark) -> Area {
    m.area.unwrap_or_else(|| {
        let at = m.points.first().copied().unwrap_or_default();
        m.points.iter().fold((at.0, at.1, at.0, at.1), |a, p| (a.0.min(p.0), a.1.min(p.1), a.2.max(p.0), a.3.max(p.1)))
    })
}

/// What its lines need around the place they mark.
fn margin(m: &Mark, k: f64) -> f64 {
    let a = bounds(m);
    let (w, h) = (a.2 - a.0, a.3 - a.1);
    let room = 26.0 * k + w.max(h) * 0.12;
    if m.shape != "circle" { return room }
    let (rx, ry) = radii(a, k);
    room.max((rx * 1.05 - w / 2.0).max(ry * 1.05 - h / 2.0) + 10.0 * k) // with half a line and what sets it off
}
/// The most room a mark can take, without measuring its words: enough to keep out of what the follower compares.
pub fn reach(m: &Mark, k: f64) -> Area {
    let (l, t, r, b) = bounds(m);
    let room = margin(m, k);
    let words = m.label.as_ref().or(m.text.as_ref().filter(|_| m.shape == "text")).map_or(0, |s| s.chars().count());
    let (wide, high) = if words > 0 { ((words as f64 * 9.0 + 40.0) * k * (m.size.unwrap_or(14.0) / 14.0).max(1.0), 46.0 * k) } else { (0.0, 0.0) };
    (l - room - wide, t - room - high, r + room + wide, b + room + high)
}

pub fn wrap(text: &str, wide: usize) -> Vec<String> {
    let mut out: Vec<String> = crate::sketch::lines(text, wide).into_iter().filter(|s| !s.is_empty()).collect();
    out.truncate(6);
    if out.is_empty() { vec![" ".into()] } else { out }
}

// --- one mark ---------------------------------------------------------------------
/// How a mark draws its lines.
struct Pen<'a> {
    p: &'a Paint,
    k: f64,
    halo: bool,
    paper: bool,
    fill: Option<f64>,
    within: Option<Color>,
}
impl Pen<'_> {
    fn stroke(&self, points: &[Spot], color: Color, wide: f64, part: f64, close: bool) -> Result<()> {
        if points.len() < 2 {
            return Ok(());
        }
        let n = ((points.len() as f64 * part).ceil() as usize).clamp(2, points.len());
        let line = self.p.path(&points[..n], close && part >= 1.0)?;
        if let Some(fill) = self.fill.filter(|f| *f > 0.0 && part > 0.5) {
            self.p.fill(&line, self.within.unwrap_or(color).solid(fill * ((part - 0.5) * 2.0).min(1.0)))?;
        }
        if self.paper && part > 0.3 {
            self.p.fill(&line, PAPER.solid(0.95 * ((part - 0.3) * 2.0).min(1.0)))?;
        }
        if self.halo {
            self.p.stroke(&line, other(color).solid(0.5), wide + 2.8 * self.k)?;
        }
        self.p.stroke(&line, color, wide)
    }
}

/// Every line with the place where it begins, and how wide it is.
type Rows = Vec<(String, f64, f64, f64)>;
/// The label beside a mark, where there is room.
fn label(tools: &Tools, m: &Mark, k: f64) -> Result<Option<(Arc<surface::Face>, Rows)>> {
    let Some(text) = m.label.as_ref().filter(|s| !s.is_empty()) else { return Ok(None) };
    let (face, rows) = (tools.face((17.0 * k).floor().max(8.0), SEMIBOLD, false)?, wrap(text, 34));
    let wide: Vec<f64> = rows.iter().map(|s| tools.wide(&face, s)).collect();
    let (w, h) = (wide.iter().copied().fold(0.0, f64::max), face.height() * rows.len() as f64);
    let (l, t, r, b) = bounds(m);
    let ring = if m.shape == "circle" { 20.0 * k } else { 8.0 * k };
    let (mut x, mut y) = ((l + r) / 2.0, t - ring - h / 2.0 - 4.0 * k);
    if let ("arrow" | "line", Some((a, z))) = (m.shape.as_str(), m.points.first().zip(m.points.last())) {
        (x, y) = *a;
        if (z.1 - y).abs() > (z.0 - x).abs() * 0.6 { y += (h / 2.0 + 8.0 * k) * if z.1 > y { -1.0 } else { 1.0 } } else { x += (w / 2.0 + 10.0 * k) * if x > z.0 { 1.0 } else { -1.0 } }
    } else if m.roof.is_some_and(|roof| roof > y - h / 2.0) {
        y = b + ring + h / 2.0 + 4.0 * k; // no room above it
    }
    let top = y - h / 2.0 + face.ascent;
    let out = rows.into_iter().zip(wide).enumerate().map(|(i, (s, w))| (s, x - w / 2.0, top + i as f64 * face.height(), w)).collect();
    Ok(Some((face, out)))
}
/// The room of words with their edge.
fn around(face: &surface::Face, rows: &Rows, k: f64) -> Option<Area> {
    rows.iter().map(|(_, x, y, w)| (x - 6.0 * k, y - face.ascent - 4.0 * k, x + w + 6.0 * k, y + face.descent + 4.0 * k)).reduce(|a, b| (a.0.min(b.0), a.1.min(b.1), a.2.max(b.2), a.3.max(b.3)))
}
/// Writing in a sketch: its font, and every line with the place where it begins.
fn writing(tools: &Tools, m: &Mark, k: f64) -> Result<(Arc<surface::Face>, Rows)> {
    let (l, t, r, b) = bounds(m);
    let face = tools.face((m.size.unwrap_or(18.0) * k).floor().max(8.0), SEMIBOLD, false)?;
    let rows: Vec<&str> = m.text.as_deref().unwrap_or("").split('\n').collect();
    let out = rows.iter().enumerate().map(|(i, s)| {
        let w = tools.wide(&face, s);
        (s.to_string(), if m.left { l } else { (l + r) / 2.0 - w / 2.0 }, (t + b) / 2.0 + face.ascent / 2.0 - face.descent / 2.0 + (i as f64 - (rows.len() as f64 - 1.0) / 2.0) * face.height(), w)
    }).collect();
    Ok((face, out))
}

/// The lines of a mark that consists of nothing else, in the order in which a hand draws them. Empty for words, numbers and highlights.
pub fn lines(m: &Mark, k: f64) -> Vec<Vec<Spot>> {
    let (l, t, r, b) = bounds(m);
    let (w, h, seed) = (r - l, b - t, m.seed.unwrap_or(0.5));
    match m.shape.as_str() {
        "circle" => vec![r#loop((l, t, r, b), k)],
        "ellipse" => vec![(0..49).map(|a| { let a = a as f64 / 48.0 * TAU - 1.6; ((l + r) / 2.0 + a.cos() * w / 2.0, (t + b) / 2.0 + a.sin() * h / 2.0) }).collect()],
        "box" | "rect" => { let g = if m.shape == "box" { 8.0 * k } else { 0.0 }; vec![rounded(l - g, t - g, r + g, b + g, (9.0 * k).min(h / 3.0))] }
        "polygon" => vec![m.points.iter().chain(m.points.first()).copied().collect()],
        "underline" | "strike" => {
            let (y, mut dice) = (if m.shape == "underline" { b + 4.0 * k } else { (t + b) / 2.0 }, Random::new(seed));
            vec![smooth(&[(l - 2.0 * k, y + dice.uniform(-1.0, 1.0) * k), ((l + r) / 2.0, y + dice.uniform(-1.6, 1.6) * k), (r + 2.0 * k, y + dice.uniform(-1.0, 1.0) * k)], 10)]
        }
        "arrow" | "line" | "path" if m.points.len() > 1 => {
            let mut points = if m.shape != "line" && m.points.len() > 2 && !m.corners { smooth(&m.points, 10) } else { m.points.clone() };
            if let [a, z] = points[..] { points = (0..25).map(|i| { let i = i as f64; (a.0 + (z.0 - a.0) * i / 24.0, a.1 + (z.1 - a.1) * i / 24.0) }).collect() }
            if m.shape != "arrow" { return vec![points] }
            let n = points.len();
            let ((x, y), (u, v)) = (points[n - 1], points[if m.corners { n - 2 } else { n - n.min(5) }]);
            let (a, s) = ((y - v).atan2(x - u), (17.0 * k).min((points[0].0 - x).hypot(points[0].1 - y) * 0.4));
            vec![points, vec![(x - (a - 0.5).cos() * s, y - (a - 0.5).sin() * s), (x, y), (x - (a + 0.5).cos() * s, y - (a + 0.5).sin() * s)]]
        }
        "check" => vec![vec![(l + w * 0.1, t + h * 0.55), (l + w * 0.4, t + h * 0.88), (l + w * 0.95, t + h * 0.1)]],
        "cross" => vec![vec![(l, t), (r, b)], vec![(r, t), (l, b)]],
        _ => vec![],
    }
}
/// Whether the shape itself can become it: lines only, without a color of its own.
pub fn plain(m: &Mark) -> bool {
    matches!(m.shape.as_str(), "circle" | "ellipse" | "box" | "rect" | "polygon" | "underline" | "strike" | "arrow" | "line" | "path" | "check" | "cross") && m.color.as_ref().is_none_or(|c| c.is_empty()) && m.fill.is_none() && !m.paper
}
/// The way of a pen: from when to when it draws each line. Between them it goes on to the next one.
pub type PenWay = Vec<(f64, f64, crate::form::Along)>;
pub fn along(way: &PenWay, t: f64) -> Spot {
    let Some(i) = way.iter().rposition(|w| t >= w.0) else { return way.first().map_or((0.0, 0.0), |w| w.2.at(0.0)) };
    let (a, b, line) = &way[i];
    if t < *b { return line.at(ease((t - a) / (b - a).max(1e-6))) }
    let Some(next) = way.get(i + 1) else { return line.at(1.0) };
    let (p, q, k) = (line.at(1.0), next.2.at(0.0), crate::form::io(((t - b) / (next.0 - b).max(1e-6)).clamp(0.0, 1.0)));
    (p.0 + (q.0 - p.0) * k, p.1 + (q.1 - p.1) * k)
}

/// Exactly the room a mark takes when it is complete, words included.
pub fn extent(tools: &Tools, m: &Mark, k: f64) -> Result<Area> {
    let (l, t, r, b) = bounds(m);
    let room = margin(m, k);
    let join = |a: Area, b: Area| (a.0.min(b.0), a.1.min(b.1), a.2.max(b.2), a.3.max(b.3));
    let mut out = if m.shape == "text" {
        let (face, rows) = writing(tools, m, k)?;
        around(&face, &rows, k).unwrap_or((l, t, r, b))
    } else {
        (l - room, t - room, r + room, b + room)
    };
    if let Some(a) = label(tools, m, k)?.and_then(|(face, rows)| around(&face, &rows, k)) { out = join(out, a) }
    Ok(out)
}

/// One mark, f of the way through being drawn. Everything in screen pixels.
pub fn draw(p: &Paint, m: &Mark, f: f64, k: f64) -> Result<()> {
    let (c, own, wide) = (ink(m.color.as_deref()), m.color.as_ref().is_some_and(|c| !c.is_empty()), m.wide.unwrap_or(3.6) * k);
    let pen = Pen { p, k, halo: !m.bare && !m.paper, paper: m.paper, fill: None, within: m.within.as_deref().filter(|w| !w.is_empty()).map(|w| ink(Some(w))) };
    let filled = Pen { fill: m.fill, ..pen };
    let (l, t, r, b) = bounds(m);
    match m.shape.as_str() {
        "highlight" => p.rect((l - 3.0 * k, t - 2.0 * k, l - 3.0 * k + (r - l + 6.0 * k) * f, b + 2.0 * k), if own { c } else { ink(Some("yellow")) }.solid(0.38))?,
        "number" => {
            let (s, x, y) = (12.0 * k * f, l - 15.0 * k, (t + b) / 2.0);
            p.circle((x, y), s, Some(c), Some((other(c).solid(0.6), 1.6 * k)))?;
            if f > 0.25 {
                let face = p.tools.face((14.0 * k * f.max(0.4)).floor().max(6.0), BOLD, false)?;
                p.say(&face, m.n.as_deref().unwrap_or(""), x, y - face.height() / 2.0 + face.ascent, other(c))?;
            }
        }
        "text" => {
            let (face, rows) = writing(&p.tools, m, k)?;
            p.within(0.0, 0.0, 1.0, f, |p| says(p, &face, &rows, c, m.halo, k))?;
        }
        shape => {
            let c = match shape { "check" if !own => ink(Some("green")), "cross" if !own => ink(Some("red")), _ => c };
            let wide = if matches!(shape, "check" | "cross") { wide * 1.3 } else { wide };
            let all = lines(m, k);
            let n = all.len() as f64;
            // the head of an arrow is short, the two lines of a cross are not
            let parts: Vec<(f64, f64)> = if shape == "arrow" { vec![(0.0, 0.82), (0.82, 1.0)] } else { (0..all.len()).map(|i| (i as f64 / n, (i + 1) as f64 / n)).collect() };
            for (line, (a, b)) in all.iter().zip(parts) {
                let part = ((f - a) / (b - a)).clamp(0.0, 1.0);
                if part > 0.0 { if matches!(shape, "circle" | "ellipse" | "box" | "rect" | "polygon") { &filled } else { &pen }.stroke(line, c, wide, part, shape == "polygon")? }
            }
        }
    }
    named(p, m, f, k)
}
/// The label of a mark alone.
pub fn named(p: &Paint, m: &Mark, f: f64, k: f64) -> Result<()> {
    if f > 0.5 && let Some((face, rows)) = label(&p.tools, m, k)? {
        p.within(0.0, 0.0, 1.0, (f - 0.5) * 2.0, |p| says(p, &face, &rows, ink(m.color.as_deref()), true, k))?;
    }
    Ok(())
}
/// White on something dark, and the other way round.
pub fn other(c: Color) -> Color { if contrast(c, WHITE) > contrast(c, INK) { WHITE } else { INK } }
/// Words with a soft edge, so that they can be read over anything.
fn says(p: &Paint, face: &surface::Face, rows: &Rows, c: Color, halo: bool, k: f64) -> Result<()> {
    let mut lines: Vec<Line> = vec![];
    for (s, x, y, _) in rows { lines.extend(p.outline(face, s, *x, *y)?) }
    if halo {
        for (wide, solid) in [(7.0, 0.28), (3.6, 0.72)] { for line in &lines { p.stroke(line, other(c).solid(solid), wide * k)? } }
    }
    lines.iter().try_for_each(|line| p.fill(line, c))
}

/// The picture with Dive's own lines painted over in the color behind them, so words can be read through them.
pub fn without(picture: &Picture, area: Pixels, marks: &[Live]) -> Result<Picture> {
    let plate = Plate::new(picture)?;
    plate.draw(area.0 as f64, area.1 as f64, |p| {
        for m in marks.iter().filter(|m| m.seen > 0.0 && matches!(m.look.shape.as_str(), "circle" | "ellipse" | "box" | "rect" | "underline")) {
            let (l, t, r, b) = bounds(&m.look);
            let (x, y) = ((l + m.dx - area.0 as f64) as i64, (t + m.dy - area.1 as f64) as i64);
            let clip = |v: i64, most: usize| v.clamp(0, most as i64) as usize;
            let (x0, x1, y0, y1) = (clip(x, picture.w), clip(x + (r - l) as i64, picture.w), clip(y, picture.h), clip(y + (b - t) as i64, picture.h));
            // the most common color there, with the last three bits left out of the count
            let mut kinds: HashMap<[u8; 3], (usize, [u8; 3])> = HashMap::new();
            for y in y0..y1 {
                for x in x0..x1 {
                    let c = picture.at(x, y);
                    kinds.entry(c.map(|v| v >> 3)).or_insert((0, c)).0 += 1;
                }
            }
            let Some((_, (_, c))) = kinds.into_iter().max_by_key(|(kind, (n, _))| (*n, std::cmp::Reverse(*kind))) else { continue };
            let over = Mark { color: Some(format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2])), wide: Some(m.look.wide.unwrap_or(3.6).max(6.0 * m.k) + 4.0), bare: true, label: None, fill: None, ..Mark::clone(&m.look) };
            p.within(m.dx, m.dy, 1.0, 1.0, |p| draw(p, &over, 1.0, 1.0))?;
        }
        Ok(())
    })?;
    Ok(plate.picture())
}

/// The window at a place on the screen. The glass itself lets everything through, so it does not count.
pub fn owner(x: f64, y: f64) -> isize {
    unsafe { GetAncestor(WindowFromPoint(POINT { x: x as i32, y: y as i32 }), GA_ROOT).0 as isize }
}

pub fn frame(hwnd: isize) -> Option<Pixels> {
    let (h, mut r) = (HWND(hwnd as _), RECT::default());
    unsafe { (IsWindow(Some(h)).as_bool() && GetWindowRect(h, &mut r).is_ok()).then_some((r.left, r.top, r.right, r.bottom)) }
}

// --- all marks --------------------------------------------------------------------
/// A mark on the glass.
#[derive(Clone, Debug)]
pub struct Live {
    pub id: u64,
    pub look: Arc<Mark>,
    /// pixels for each point of size on its screen
    pub k: f64,
    /// how far it has moved with what it belongs to
    pub dx: f64,
    pub dy: f64,
    /// 0 invisible to 1
    pub seen: f64,
    pub on: bool,
    pub gone: bool,
    /// when drawing it begins, by surface::clock(), and how long that takes
    pub born: f64,
    pub takes: f64,
    /// one drawing: the space between its parts belongs to it too
    pub zone: Option<Area>,
    /// the shape itself is this mark at the moment, so it is not drawn
    pub held: bool,
    pub(crate) away: f64,
    pub(crate) missed: u32,
}

/// What the glass needs from the rest of Dive. Tests bring their own screens.
pub struct World {
    pub screens: Box<dyn Fn() -> Vec<Pixels> + Send + Sync>,
    pub scale: Box<dyn Fn(Pixels) -> f64 + Send + Sync>,
    /// a picture of a part of the screen, with the glass on it. Python: screen.grab
    pub grab: Box<dyn Fn(Pixels) -> Picture + Send + Sync>,
    /// where these words are in a picture. Python: sight.find(sight.read(picture), words)
    pub find: Box<dyn Fn(&Picture, &str) -> dive_types::Result<Vec<Area>> + Send + Sync>,
    /// remembers under a name what Dive shows itself, so that it does not wait for its own animations. Python: screen.own
    pub own: Box<dyn Fn(&str, Option<Pixels>) + Send + Sync>,
    /// the last drawing has left the screen
    pub emptied: Box<dyn Fn() + Send + Sync>,
    pub owner: Box<dyn Fn(f64, f64) -> isize + Send + Sync>,
    pub frame: Box<dyn Fn(isize) -> Option<Pixels> + Send + Sync>,
    /// where the mouse is, and whether a button is down
    pub mouse: Box<dyn Fn() -> (i32, i32, bool) + Send + Sync>,
    /// changes whenever a key or the mouse was used
    pub touched: Box<dyn Fn() -> u32 + Send + Sync>,
    /// the part of a screen that windows may take, without the taskbar
    pub work: Box<dyn Fn(Pixels) -> Pixels + Send + Sync>,
    /// whether a game or a film fills a screen
    pub filled: Box<dyn Fn() -> bool + Send + Sync>,
    /// minutes since midnight
    pub time: Box<dyn Fn() -> f64 + Send + Sync>,
    /// the note with this number became so large, in points
    pub sized: Box<dyn Fn(u64, f64) + Send + Sync>,
    /// the shape rests somewhere else, or does something else: One::seen tells
    pub rests: Box<dyn Fn() + Send + Sync>,
    /// whether this place is on words that Dive has written there itself
    pub ours: Box<dyn Fn(Area) -> bool + Send + Sync>,
    /// they closed the note with this number
    pub closed: Box<dyn Fn(u64) + Send + Sync>,
    /// they clicked on what is below that note
    pub clicked: Box<dyn Fn(u64) + Send + Sync>,
}
impl World {
    pub fn new(grab: impl Fn(Pixels) -> Picture + Send + Sync + 'static, find: impl Fn(&Picture, &str) -> dive_types::Result<Vec<Area>> + Send + Sync + 'static) -> Self {
        Self {
            screens: Box::new(surface::screens), scale: Box::new(surface::scale), grab: Box::new(grab), find: Box::new(find), own: Box::new(|_, _| {}), emptied: Box::new(|| {}),
            owner: Box::new(owner), frame: Box::new(frame), mouse: Box::new(surface::mouse), touched: Box::new(surface::touched), work: Box::new(|a| (a.0, a.1, a.2, a.3 - 48)), filled: Box::new(|| false), time: Box::new(surface::minutes), sized: Box::new(|_, _| {}), rests: Box::new(|| {}), ours: Box::new(|_| false), closed: Box::new(|_| {}), clicked: Box::new(|_| {}),
        }
    }
}

#[derive(Default)]
pub(crate) struct State {
    pub marks: Vec<Live>,
    /// something is to be drawn anew
    pub changed: bool,
    /// tell when nothing is left
    pub due: bool,
    /// counts how often everything was wiped
    pub wiped: u64,
    /// marks whose time is over: nobody looks for their words again
    pub over: Vec<u64>,
}
pub(crate) struct Shared {
    pub world: Arc<World>,
    pub state: Mutex<State>,
    pub bell: Bell,
    count: AtomicU64,
}
impl Shared {
    pub fn remove(&self, ids: &[u64]) {
        let mut s = self.state.lock();
        for m in s.marks.iter_mut().filter(|m| ids.contains(&m.id)) {
            (m.on, m.gone) = (false, true);
        }
        s.changed = true;
        self.bell.ring();
    }
    /// They have turned into something else.
    pub fn finish(&self, ids: &[u64]) {
        self.state.lock().over.extend(ids);
        self.remove(ids);
    }
    /// The shape has become these marks, or has gone on and leaves them behind as ink.
    pub fn hold(&self, ids: &[u64], on: bool) {
        let mut s = self.state.lock();
        for m in s.marks.iter_mut().filter(|m| ids.contains(&m.id)) {
            m.held = on;
            if !on && m.on { m.seen = 1.0 }
        }
        s.changed = true;
        self.bell.ring();
    }
    /// The lines of these marks where they are now, without those that cannot be seen.
    pub fn lines(&self, ids: &[u64]) -> Vec<Vec<Spot>> {
        let s = self.state.lock();
        s.marks.iter().filter(|m| ids.contains(&m.id) && m.on && !m.gone).flat_map(|m| lines(&m.look, m.k).into_iter().map(|l| l.into_iter().map(|p| (p.0 + m.dx, p.1 + m.dy)).collect())).collect()
    }
    /// One mark after the other, as a single pen draws them: the way of that pen, and when it is done.
    pub fn schedule(&self, ids: &[u64], start: f64) -> (PenWay, f64) {
        let mut s = self.state.lock();
        let (mut way, mut t): (PenWay, f64) = (vec![], start);
        let pieces: Vec<(usize, Vec<Vec<Spot>>)> = s.marks.iter().enumerate().filter(|(_, m)| ids.contains(&m.id)).map(|(i, m)| {
            let (l, top, r, b) = bounds(&m.look);
            let mut all = lines(&m.look, m.k);
            if all.is_empty() { all.push(vec![(l, (top + b) / 2.0), (r + 0.1, (top + b) / 2.0)]) }
            (i, all)
        }).collect();
        let long: f64 = pieces.iter().flat_map(|p| &p.1).map(|l| crate::form::Along::new(l, false).length()).sum();
        // 1,400 pixels a second, and never longer than three seconds for all of it
        let speed = 1400f64.max(long / 2.4);
        let gap = 0.07f64.min(0.7 / pieces.len().max(1) as f64);
        for (i, all) in pieces {
            let begun = t;
            for l in all {
                let line = crate::form::Along::new(&l, false);
                let takes = (line.length() / speed).max(0.03);
                way.push((t, t + takes, line));
                t += takes;
            }
            (s.marks[i].born, s.marks[i].takes) = (begun, t - begun);
            t += gap;
        }
        s.changed = true;
        self.bell.ring();
        (way, t)
    }
    /// A mark that begins to be drawn in so many seconds.
    pub fn mark(&self, look: Mark, born: f64) -> Live {
        let (l, t, r, b) = bounds(&look);
        let size = look.area.map_or(1.0, |_| (r - l).max(b - t) / 400.0);
        let mid = ((l + r) / 2.0, (t + b) / 2.0);
        let screens = (self.world.screens)();
        let on = screens.iter().find(|s| s.0 as f64 <= mid.0 && mid.0 < s.2 as f64 && s.1 as f64 <= mid.1 && mid.1 < s.3 as f64).or(screens.first());
        let k = on.map_or(1.0, |s| (self.world.scale)(*s));
        let look = Arc::new(Mark { seed: look.seed.or_else(|| Some(random())), ..look });
        Live { id: self.count.fetch_add(1, Ordering::Relaxed), look, k, dx: 0.0, dy: 0.0, seen: 0.0, on: true, gone: false, born: clock() + born, takes: 0.26 + (size * 0.12).min(0.3), zone: None, held: false, away: 0.0, missed: 0 }
    }
    pub fn add(s: &mut State, marks: Vec<Live>) {
        s.marks.extend(marks);
        let over = s.marks.len().saturating_sub(200);
        s.marks.drain(..over);
        (s.changed, s.due) = (true, true);
    }
}

/// What to draw: marks, the window they belong to, and the words they were found by.
#[derive(Clone, Debug, Default)]
pub struct Show {
    pub marks: Vec<Mark>,
    pub hwnd: Option<isize>,
    pub words: Option<String>,
}

/// Everything may be called from any thread. Drawing happens on a thread of its own, only while something changes.
pub struct Glass {
    pub(crate) shared: Arc<Shared>,
    follower: Option<Follower>,
}
impl Glass {
    /// The glass with a thread of its own. follow: marks stay with what they were drawn on.
    pub fn new(world: Arc<World>, follow: bool) -> Self {
        let bell = Bell::new();
        let (me, act) = Self::parts(world, bell.clone(), follow);
        surface::stage(bell, vec![act]);
        me
    }
    #[allow(clippy::type_complexity)]
    pub(crate) fn parts(world: Arc<World>, bell: Bell, follow: bool) -> (Self, Box<dyn FnOnce() -> Box<dyn Act> + Send>) {
        let shared = Arc::new(Shared { world, state: Default::default(), bell, count: AtomicU64::new(1) });
        let act = shared.clone();
        (Self { follower: follow.then(|| Follower::new(shared.clone())), shared }, Box::new(move || Box::new(Panes::new(act))))
    }
    /// Without a window and without drawing: whoever holds it calls advance() and paints the marks. For tests.
    pub fn unseen(world: Arc<World>, follow: bool) -> Self {
        Self::parts(world, Bell::new(), follow).0
    }

    /// Puts them on the glass. Their numbers, for the shape that becomes them or draws them.
    pub fn show(&self, m: Show) -> Vec<u64> { self.shows(m, false) }
    /// held: the shape is going to be them, so they are not seen until it goes on.
    pub fn shows(&self, mut m: Show, held: bool) -> Vec<u64> {
        // ink that can be seen where it is: white or dark, by what is behind it
        if m.marks.iter().any(|o| o.color.as_ref().is_none_or(|c| c.is_empty()) && !matches!(o.shape.as_str(), "highlight" | "check" | "cross")) {
            for o in m.marks.iter_mut().filter(|o| o.color.as_ref().is_none_or(|c| c.is_empty()) && !matches!(o.shape.as_str(), "highlight" | "check" | "cross")).collect::<Vec<_>>() { o.color = Some(self.ink_at(bounds(o))) }
        }
        let gap = (0.8 / m.marks.len().max(1) as f64).min(0.09);
        let roof = m.marks.first().map_or(0.0, |o| { let x = bounds(o).0; (self.shared.world.screens)().iter().find(|s| s.0 as f64 <= x && x < s.2 as f64).map_or(0.0, |s| s.1 as f64) });
        let mut made: Vec<Live> = m.marks.iter().enumerate().map(|(i, one)| self.shared.mark(Mark { roof: Some(roof), ..one.clone() }, i as f64 * gap)).collect();
        made.iter_mut().for_each(|o| o.held = held);
        if made.len() > 1 && m.words.is_none() {
            let zone = made.iter().map(|o| bounds(&o.look)).reduce(|a, b| (a.0.min(b.0), a.1.min(b.1), a.2.max(b.2), a.3.max(b.3)));
            made.iter_mut().for_each(|o| o.zone = zone);
        }
        let ids: Vec<u64> = made.iter().map(|o| o.id).collect();
        self.put(made);
        let all = ids.clone();
        if let (Some(hwnd), Some(f)) = (m.hwnd.filter(|h| *h != 0), &self.follower) {
            let style = Mark { area: None, points: vec![], seed: None, roof: Some(roof), ..m.marks.first().cloned().unwrap_or_default() };
            f.add(ids, hwnd, m.words.filter(|w| !w.is_empty()).map(|w| (w, style)));
        }
        all
    }
    fn ink_at(&self, a: Area) -> String {
        let s = (self.shared.world.screens)().into_iter().find(|s| s.0 as f64 <= a.0 && a.0 < s.2 as f64 && s.1 as f64 <= a.1 && a.1 < s.3 as f64);
        let Some(s) = s else { return "#ffffff".into() };
        let e = 10.0;
        let r = ((a.0 - e).max(s.0 as f64) as i32, (a.1 - e).max(s.1 as f64) as i32, (a.2 + e).min(s.2 as f64) as i32, (a.3 + e).min(s.3 as f64) as i32);
        if r.2 - r.0 < 2 || r.3 - r.1 < 2 { return "#ffffff".into() }
        let p = (self.shared.world.grab)(r);
        let g = crate::ground::Map::new(&p, (0.0, 0.0, p.w as f64, p.h as f64), (p.w.min(p.h) as f64 / 3.0).max(1.0)).ground((0.0, 0.0, p.w as f64, p.h as f64)).1.color;
        if contrast(g, WHITE) >= contrast(g, INK) { "#ffffff".into() } else { "#0b2630".into() }
    }
    pub fn put(&self, marks: Vec<Live>) {
        Shared::add(&mut self.shared.state.lock(), marks);
        self.shared.bell.ring();
    }
    /// A mark ready for put().
    pub fn mark(&self, look: Mark, born: f64) -> Live {
        self.shared.mark(look, born)
    }
    pub fn remove(&self, ids: &[u64]) {
        self.shared.remove(ids);
    }
    pub fn marks(&self) -> Vec<Live> {
        self.shared.state.lock().marks.clone()
    }
    /// Whether there are drawings to be seen on that screen and this place is on none of them.
    pub fn beside(&self, x: f64, y: f64, area: Pixels) -> bool {
        let area = (area.0 as f64, area.1 as f64, area.2 as f64, area.3 as f64);
        let s = self.shared.state.lock();
        let here: Vec<Area> = s.marks.iter().filter(|m| m.on && !m.gone).map(|m| { let (l, t, r, b) = m.zone.unwrap_or_else(|| bounds(&m.look)); (l + m.dx, t + m.dy, r + m.dx, b + m.dy) })
            .filter(|b| b.0 < area.2 && b.2 > area.0 && b.1 < area.3 && b.3 > area.1).collect();
        !here.is_empty() && !here.iter().any(|(l, t, r, b)| l - 8.0 <= x && x <= r + 8.0 && t - 8.0 <= y && y <= b + 8.0)
    }
    pub fn wipe(&self) {
        let mut s = self.shared.state.lock();
        s.wiped += 1;
        for m in &mut s.marks {
            (m.on, m.gone) = (false, true);
        }
        s.changed = true;
        drop(s);
        if let Some(f) = &self.follower {
            f.clear();
        }
        self.shared.bell.ring();
    }
    /// How many groups of marks are being followed.
    pub fn following(&self) -> usize {
        self.follower.as_ref().map_or(0, Follower::many)
    }
    /// Lets that many seconds pass for marks that appear and leave.
    pub fn advance(&self, gone: f64) {
        advance(&mut self.shared.state.lock(), gone);
    }
}
impl Drop for Glass {
    fn drop(&mut self) {
        self.follower.take();
        self.shared.bell.end();
    }
}

/// Whether some mark is appearing or leaving.
fn advance(s: &mut State, gone: f64) -> bool {
    let mut busy = false;
    for m in &mut s.marks {
        let want = if m.on && !m.gone { 1.0 } else { 0.0 };
        if m.seen != want {
            m.seen = if want > 0.0 { (m.seen + gone / 0.07).min(1.0) } else { (m.seen - gone / 0.12).max(0.0) };
            busy = true;
        }
    }
    s.marks.retain(|m| !m.gone || m.seen > 0.0);
    busy
}

/// The see-through windows, one for each screen that has marks, with a layer for each mark. A mark that is complete is never drawn again: following only moves its layer.
struct Panes {
    shared: Arc<Shared>,
    open: HashMap<Pixels, Pane>,
    last: f64,
    resting: bool,
    /// the places of its ink, which Dive looks past in its own pictures of the screen
    told: Vec<Pixels>,
}
struct Pane {
    sheet: Sheet,
    k: f64,
    layers: HashMap<u64, Drawn>,
}
struct Drawn {
    layer: Layer,
    /// all the room it takes, and how much of it was drawn at the last time
    extent: Area,
    done: f64,
    held: bool,
}
impl Panes {
    fn new(shared: Arc<Shared>) -> Self {
        Self { shared, open: HashMap::new(), last: 0.0, resting: true, told: vec![] }
    }
}
/// Sides of a layer that is made larger than its screen are cut there.
const LARGE: f64 = 1024.0;

impl Act for Panes {
    fn step(&mut self, on: &mut Canvas, now: f64) -> Result<Next> {
        let gone = if self.resting { FRAME } else { now - self.last };
        self.last = now;
        let (marks, busy, tell) = {
            let mut s = self.shared.state.lock();
            if s.marks.is_empty() && !s.due && self.open.is_empty() {
                (s.changed, self.resting) = (false, true);
                return Ok(Next::Nothing);
            }
            let mut busy = std::mem::take(&mut s.changed);
            busy |= advance(&mut s, gone);
            busy |= s.marks.iter().any(|m| now - m.born < m.takes + 0.05);
            let tell = s.marks.is_empty() && std::mem::take(&mut s.due);
            (if busy || s.marks.is_empty() { s.marks.clone() } else { vec![] }, busy, tell)
        };
        if tell {
            self.tell(&[]);
            self.open.clear();
            (self.shared.world.emptied)();
        }
        if marks.is_empty() {
            // nothing changed, or nothing is left
            self.resting = true;
            if !busy && !self.open.is_empty() {
                return Ok(Next::Told);
            }
            self.open.clear();
            return Ok(Next::Nothing);
        }
        for area in (self.shared.world.screens)() {
            self.pane(on, area, &marks, now)?;
        }
        self.open.retain(|_, p| !p.layers.is_empty());
        self.tell(&marks);
        self.resting = !marks.iter().any(|m| m.seen != if m.on && !m.gone { 1.0 } else { 0.0 } || now - m.born < m.takes + 0.05);
        Ok(if !self.resting { Next::Frame } else { Next::Told })
    }
    fn forget(&mut self) {
        self.open.clear();
        self.shared.state.lock().changed = true;
    }
}
impl Panes {
    /// Says where ink is. Many marks count as one place.
    fn tell(&mut self, marks: &[Live]) {
        let mut all: Vec<Pixels> = marks.iter().filter(|m| m.on && !m.gone && !m.held).map(|m| { let a = reach(&m.look, m.k); ((a.0 + m.dx).floor() as i32, (a.1 + m.dy).floor() as i32, (a.2 + m.dx).ceil() as i32, (a.3 + m.dy).ceil() as i32) }).collect();
        if all.len() > 8 { all = all.into_iter().reduce(|a, b| (a.0.min(b.0), a.1.min(b.1), a.2.max(b.2), a.3.max(b.3))).into_iter().collect() }
        if all == self.told { return }
        for i in 0..all.len().max(self.told.len()) { (self.shared.world.own)(&format!("ink{i}"), all.get(i).copied()) }
        self.told = all;
    }
    fn pane(&mut self, on: &mut Canvas, area: Pixels, marks: &[Live], now: f64) -> Result<()> {
        let screen = (area.0 as f64, area.1 as f64, area.2 as f64, area.3 as f64);
        let meets = |a: &Area, m: &Live| a.0 + m.dx < screen.2 && a.2 + m.dx > screen.0 && a.1 + m.dy < screen.3 && a.3 + m.dy > screen.1;
        let k = self.open.get(&area).map_or_else(|| (self.shared.world.scale)(area), |p| p.k);
        // what the shape is itself needs only its words
        let here = |m: &&Live| m.seen > 0.0 && (!m.held || m.look.label.is_some()) && meets(&reach(&m.look, k), m);
        // highlights lie under everything else
        let order: Vec<&Live> = marks.iter().filter(|m| m.look.shape == "highlight").chain(marks.iter().filter(|m| m.look.shape != "highlight")).filter(here).collect();
        if order.is_empty() && !self.open.contains_key(&area) {
            return Ok(());
        }
        let (dev, tools) = (on.device()?, surface::tools()?);
        let pane = match self.open.entry(area) {
            std::collections::hash_map::Entry::Occupied(e) => e.into_mut(),
            std::collections::hash_map::Entry::Vacant(e) => e.insert(Pane { sheet: Sheet::new(&dev, area)?, k, layers: HashMap::new() }),
        };
        let keep: std::collections::HashSet<u64> = order.iter().map(|m| m.id).collect();
        let old: Vec<u64> = pane.layers.keys().copied().filter(|id| !keep.contains(id)).collect();
        for id in old {
            if let Some(d) = pane.layers.remove(&id) {
                d.layer.remove(&pane.sheet);
            }
        }
        let mut below: Option<u64> = None;
        for m in order {
            let f = ease((now - m.born) / m.takes);
            let extent = match pane.layers.get(&m.id) { Some(d) => d.extent, None => extent(&tools, &m.look, k)? };
            // the part of it that can be seen, and whether the layer has it
            let cut = |a: Area, more: f64| (a.0.max(screen.0 - m.dx - more), a.1.max(screen.1 - m.dy - more), a.2.min(screen.2 - m.dx + more), a.3.min(screen.3 - m.dy + more));
            let need = cut(extent, 0.0);
            if need.0 >= need.2 || need.1 >= need.3 {
                if let Some(d) = pane.layers.remove(&m.id) {
                    d.layer.remove(&pane.sheet);
                }
                continue;
            }
            let has = |d: &Drawn| { let a = d.layer.area; a.0 as f64 <= need.0.ceil() && a.1 as f64 <= need.1.ceil() && a.2 as f64 >= need.2.floor() && a.3 as f64 >= need.3.floor() };
            if !pane.layers.get(&m.id).is_some_and(has) {
                if let Some(d) = pane.layers.remove(&m.id) {
                    d.layer.remove(&pane.sheet);
                }
                let all = extent.2 - extent.0 <= LARGE && extent.3 - extent.1 <= LARGE;
                let a = if all { extent } else { cut(extent, 256.0) };
                let layer = Layer::new(&dev, &pane.sheet, (a.0.floor() as i32, a.1.floor() as i32, a.2.ceil() as i32, a.3.ceil() as i32), below.and_then(|id| pane.layers.get(&id)).map(|d| &d.layer))?;
                pane.layers.insert(m.id, Drawn { layer, extent, done: -1.0, held: false });
            }
            let Some(d) = pane.layers.get_mut(&m.id) else { continue };
            if d.done != f || d.held != m.held {
                d.layer.draw(|p| if m.held { named(p, &m.look, f, k) } else { draw(p, &m.look, f, k) })?;
                (d.done, d.held) = (f, m.held);
            }
            d.layer.place(&pane.sheet, m.dx, m.dy, m.seen)?;
            below = Some(m.id);
        }
        Ok(())
    }
}
