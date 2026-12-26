//! The base everything of Dive that is seen is drawn with: text in General Sans, icons, curves of movement. How it gets drawn is in a file for each system.
//! The same scene can be drawn into a window or into a picture in memory.
use crate::icons::ICONS;
use std::cell::RefCell;
use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::rc::Rc;

#[cfg(target_os = "macos")]
mod mac;
#[cfg(windows)]
mod win;
#[cfg(target_os = "macos")]
use mac::Layout;
#[cfg(target_os = "macos")]
pub use mac::{Canvas, Matrix3x2, Paint, Path, Result, Shape, Vector2};
#[cfg(windows)]
use win::Layout;
#[cfg(windows)]
pub use win::{Canvas, Matrix3x2, Paint, Path, Result, Shape, Vector2};

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Color {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}
/// rgb(0xf7b27f)
pub const fn rgb(v: u32) -> Color {
    Color { r: ((v >> 16) & 255) as f32 / 255.0, g: ((v >> 8) & 255) as f32 / 255.0, b: (v & 255) as f32 / 255.0, a: 1.0 }
}
impl Color {
    pub const NONE: Color = Color { r: 0.0, g: 0.0, b: 0.0, a: 0.0 };
    pub const fn alpha(self, a: f32) -> Color {
        Color { a, ..self }
    }
    /// From this color to another, 0 to 1.
    pub fn mix(self, to: Color, k: f32) -> Color {
        let f = |a: f32, b: f32| a + (b - a) * k;
        Color { r: f(self.r, to.r), g: f(self.g, to.g), b: f(self.b, to.b), a: f(self.a, to.a) }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}
impl Rect {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect { x, y, w, h }
    }
    pub fn right(&self) -> f32 {
        self.x + self.w
    }
    pub fn bottom(&self) -> f32 {
        self.y + self.h
    }
    pub fn grow(&self, by: f32) -> Rect {
        Rect::new(self.x - by, self.y - by, self.w + by * 2.0, self.h + by * 2.0)
    }
    pub fn has(&self, x: f32, y: f32) -> bool {
        x >= self.x && x < self.right() && y >= self.y && y < self.bottom()
    }
    pub fn empty(&self) -> bool {
        self.w <= 0.0 || self.h <= 0.0
    }
    pub fn both(&self, o: &Rect) -> Rect {
        let (x, y) = (self.x.max(o.x), self.y.max(o.y));
        Rect::new(x, y, (self.right().min(o.right()) - x).max(0.0), (self.bottom().min(o.bottom()) - y).max(0.0))
    }
    pub fn around(&self, o: &Rect) -> Rect {
        if self.empty() {
            return *o;
        }
        if o.empty() {
            return *self;
        }
        let (x, y) = (self.x.min(o.x), self.y.min(o.y));
        Rect::new(x, y, self.right().max(o.right()) - x, self.bottom().max(o.bottom()) - y)
    }
}

// ---- movement ----

/// cubic-bezier(x1, y1, x2, y2) as in CSS: how far along a movement is at a share of its time.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ease(pub f32, pub f32, pub f32, pub f32);
/// The one most of Dive moves with: starts fast, settles long.
pub const SETTLE: Ease = Ease(0.2, 0.0, 0.0, 1.0);
pub const EASE_OUT: Ease = Ease(0.0, 0.0, 0.58, 1.0);
impl Ease {
    pub fn at(self, x: f32) -> f32 {
        if x <= 0.0 || x >= 1.0 {
            return x.clamp(0.0, 1.0);
        }
        let f = |a: f32, b: f32, t: f32| ((1.0 - 3.0 * b + 3.0 * a) * t + (3.0 * b - 6.0 * a)) * t * t + 3.0 * a * t;
        let (mut lo, mut hi) = (0.0, 1.0);
        for _ in 0..22 {
            let t = (lo + hi) / 2.0;
            if f(self.0, self.2, t) < x { lo = t } else { hi = t }
        }
        f(self.1, self.3, (lo + hi) / 2.0)
    }
}

// ---- text ----

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Face {
    /// General Sans 500
    Text,
    /// General Sans 600
    Strong,
    /// Consolas, or Menlo on a Mac
    Mono,
}
/// How a text is set.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Type {
    pub face: Face,
    pub size: f32,
    /// height of a line, in sizes
    pub line: f32,
    /// every digit as wide as the others
    pub tabular: bool,
}
impl Type {
    pub const fn new(face: Face, size: f32) -> Type {
        Type { face, size, line: 1.35, tabular: false }
    }
    pub const fn line(self, line: f32) -> Type {
        Type { line, ..self }
    }
    pub const fn tabular(self) -> Type {
        Type { tabular: true, ..self }
    }
}
/// Where lines end when a text is wider than its room.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Wrap {
    /// 0: as many as it takes. After the last one comes an ellipsis.
    pub lines: u16,
    /// No short last line, as text-wrap: pretty.
    pub pretty: bool,
}
pub const ONE: Wrap = Wrap { lines: 1, pretty: false };
pub const ALL: Wrap = Wrap { lines: 0, pretty: false };
pub const PRETTY: Wrap = Wrap { lines: 0, pretty: true };

/// A text with its lines broken, ready to be drawn.
pub struct Laid {
    layout: Layout,
    /// width of the widest line, height of all of them
    pub w: f32,
    pub h: f32,
    pub lines: Vec<Line>,
    pub line: f32,
    /// first baseline, from the top
    pub base: f32,
    pub clipped: bool,
    /// how far the letters reach above and below the line they stand on
    pub tall: (f32, f32),
    source: Vec<u16>,
}
/// One line: what part of the text is on it (UTF-16), and where that starts in the layout.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Line {
    pub from: usize,
    pub to: usize,
    pub at: usize,
    pub w: f32,
}
impl Laid {
    /// The character of the text (UTF-16) a point is nearest to.
    pub fn index(&self, x: f32, y: f32) -> usize {
        let n = ((y / self.line).floor().max(0.0) as usize).min(self.lines.len().saturating_sub(1));
        let Some(l) = self.lines.get(n) else { return 0 };
        (l.from + self.layout.at(x, (n as f32 + 0.5) * self.line).saturating_sub(l.at)).clamp(l.from, l.to)
    }
    /// Where the edge before a character is, from the left of its line, and that line.
    pub fn caret(&self, index: usize) -> (f32, usize) {
        let n = self.lines.iter().rposition(|l| l.from <= index).unwrap_or(0);
        let Some(l) = self.lines.get(n) else { return (0.0, 0) };
        (self.layout.edge(l.at + index.min(l.to) - l.from), n)
    }
    /// The areas a selection covers, one for each line.
    pub fn marked(&self, a: usize, b: usize) -> Vec<Rect> {
        let (a, b) = (a.min(b), a.max(b));
        let on = self.lines.iter().enumerate().filter(|(_, l)| a < l.to && b > l.from);
        on.map(|(n, l)| {
            let (x0, x1) = (self.caret_on(n, a.max(l.from)), self.caret_on(n, b.min(l.to)));
            Rect::new(x0, n as f32 * self.line, x1 - x0, self.line)
        }).collect()
    }
    fn caret_on(&self, n: usize, index: usize) -> f32 {
        let l = self.lines[n];
        self.layout.edge(l.at + index - l.from)
    }
    pub fn part(&self, a: usize, b: usize) -> String {
        let n = self.source.len();
        String::from_utf16_lossy(&self.source[a.min(b).min(n)..a.max(b).min(n)])
    }
    pub fn len(&self) -> usize {
        self.source.len()
    }
    pub fn is_empty(&self) -> bool {
        self.source.is_empty()
    }
}

/// One piece that is never broken: its width, and whether a line may end after it.
#[derive(Clone, Copy, Debug)]
pub struct Piece {
    pub w: f32,
    pub len: usize,
    pub ends: bool,
    pub space: bool,
    pub newline: bool,
}
/// Whether a line may end between two letters of plain English, as a browser has it. Windows would break an address or yes/no after each slash.
fn ends_between(before: u16, a: u8, b: u8) -> bool {
    match a {
        b'-' if b.is_ascii_digit() => u8::try_from(before).is_ok_and(|c| c.is_ascii_alphanumeric()), // not after a minus
        b'-' => !b"!$),./:;?]}".contains(&b),
        b'?' => !b"!\"'),./:;?]}".contains(&b),
        b'$' | b'\'' | b'(' | b'/' | b'<' | b'@' | b'[' | b'^' | b'_' | b'`' | b'{' => false,
        a => !a.is_ascii_alphanumeric() && b"(<[{".contains(&b),
    }
}
/// Where lines end, as ranges of pieces without the spaces at their ends. Words too long for a line are cut, as with overflow-wrap: anywhere.
pub fn break_lines(all: &[Piece], room: f32, pretty: bool) -> Vec<(usize, usize)> {
    let mut out = vec![];
    let mut from = 0;
    loop {
        let to = (from..all.len()).find(|&i| all[i].newline).unwrap_or(all.len());
        paragraph(&all[from..to], from, room, pretty, &mut out);
        if to >= all.len() {
            return out;
        }
        from = to + 1;
        if from == all.len() {
            out.push((from, from));
            return out;
        }
    }
}
fn paragraph(all: &[Piece], base: usize, room: f32, pretty: bool, out: &mut Vec<(usize, usize)>) {
    let wide = |a: usize, b: usize| {
        let b = (a..b).rev().find(|&i| !all[i].space).map_or(a, |i| i + 1);
        (all[a..b].iter().map(|p| p.w).sum::<f32>(), b)
    };
    let mut lines: Vec<(usize, usize)> = vec![]; // from, and where the next one starts
    let mut a = 0;
    while a < all.len() {
        let (mut w, mut end, mut i) = (0.0, None, a);
        while i < all.len() {
            w += all[i].w;
            if w > room + 0.01 && !all[i].space {
                break;
            }
            i += 1;
            if all[i - 1].ends {
                end = Some(i);
            }
        }
        let next = if i == all.len() { i } else { end.unwrap_or(i.max(a + 1)) };
        lines.push((a, next));
        a = next;
    }
    if pretty && lines.len() > 1 && wide(lines[lines.len() - 1].0, all.len()).0 < room / 3.0 {
        // the last four lines once more, so that the last one is not left with a single short word
        let head = lines.len().saturating_sub(4);
        let (from, count) = (lines[head].0, lines.len() - head);
        let mut cuts = vec![from];
        cuts.extend((from + 1..all.len()).filter(|&i| all[i - 1].ends));
        cuts.push(all.len());
        let n = cuts.len();
        let mut best = vec![vec![(f32::INFINITY, 0usize); count + 1]; n];
        best[0][0] = (0.0, 0);
        for j in 1..n {
            for i in (0..j).rev() {
                let w = wide(cuts[i], cuts[j]).0;
                if w > room + 0.01 {
                    break;
                }
                let short = (room / 3.0 - w).max(0.0);
                let cost = if j == n - 1 { short * short } else { (room - w) * (room - w) };
                for k in 0..count {
                    let sum = best[i][k].0 + cost;
                    if sum < best[j][k + 1].0 {
                        best[j][k + 1] = (sum, i);
                    }
                }
            }
        }
        if best[n - 1][count].0.is_finite() {
            let (mut j, mut k, mut tail) = (n - 1, count, vec![]);
            while k > 0 {
                let i = best[j][k].1;
                tail.push((cuts[i], cuts[j]));
                (j, k) = (i, k - 1);
            }
            lines.truncate(head);
            lines.extend(tail.into_iter().rev());
        }
    }
    if lines.is_empty() {
        lines.push((0, 0));
    }
    out.extend(lines.iter().map(|&(a, b)| (base + a, base + wide(a, b).1)));
}

// ---- what is kept ----

/// What was laid out and measured before.
#[derive(Default)]
struct Kept {
    heights: RefCell<HashMap<Face, (f32, f32)>>,
    laid: RefCell<HashMap<u64, Rc<Laid>>>,
    icons: RefCell<HashMap<&'static str, Shape>>,
}
impl Paint {
    /// How far letters reach above and below the line they stand on, in whole pixels, as a browser counts it.
    pub fn reach(&self, face: Face, size: f32) -> (f32, f32) {
        let (up, down) = *self.kept.heights.borrow_mut().entry(face).or_insert_with(|| self.measure(face).unwrap_or((0.96, 0.24)));
        ((up * size).round(), (down * size).round())
    }
    /// A text with its lines broken for this much room. Kept, because the same words are drawn again and again.
    pub fn text(&self, text: &str, t: Type, room: f32, wrap: Wrap) -> Rc<Laid> {
        let mut h = DefaultHasher::new();
        (text, t.face, t.size.to_bits(), t.line.to_bits(), t.tabular, room.to_bits(), wrap).hash(&mut h);
        let key = h.finish();
        if let Some(l) = self.kept.laid.borrow().get(&key) {
            return l.clone();
        }
        let l = Rc::new(self.lay(text, t, room, wrap).or_else(|_| self.lay("?", t, room, wrap)).expect("a letter is set"));
        let mut all = self.kept.laid.borrow_mut();
        if all.len() > 800 {
            all.clear();
        }
        all.insert(key, l.clone());
        l
    }
    /// Its letters, with their widths and where a line may end.
    pub fn pieces(&self, text: &[u16], t: Type) -> Result<Vec<Piece>> {
        let mut out = self.letters(text, t)?;
        let (mut at, mut before) = (0, 0);
        for p in &mut out {
            if let (Some(a), Some(b)) = (text.get(at), text.get(at + p.len)) {
                if p.len == 1 && [a, b].iter().all(|c| (33..127).contains(*c)) {
                    p.ends = ends_between(before, *a as u8, *b as u8);
                }
                before = *a;
            }
            at += p.len;
        }
        Ok(out)
    }
    fn lay(&self, text: &str, t: Type, room: f32, wrap: Wrap) -> Result<Laid> {
        let source: Vec<u16> = if wrap.lines == 1 { text.replace(['\n', '\r'], " ") } else { text.replace("\r\n", "\n") }.encode_utf16().collect();
        let all = self.pieces(&source, t)?;
        let at: Vec<usize> = std::iter::once(0).chain(all.iter().scan(0, |n, p| { *n += p.len; Some(*n) })).collect();
        let width = |a: usize, b: usize| all[a..b].iter().map(|p| p.w).sum::<f32>();
        let mut lines = if wrap.lines == 1 { vec![(0, all.iter().rposition(|p| !p.space).map_or(0, |i| i + 1))] } else { break_lines(&all, room, wrap.pretty) };
        let mut dots = false;
        if wrap.lines > 0 && (lines.len() > wrap.lines as usize || wrap.lines == 1 && width(0, lines[0].1) > room + 0.01) {
            lines.truncate(wrap.lines as usize);
            dots = true;
            let more = self.pieces(&[0x2026], t)?.iter().map(|p| p.w).sum::<f32>();
            let l = lines.last_mut().expect("a line");
            while l.1 > l.0 && width(l.0, l.1) + more > room {
                l.1 -= 1;
            }
        }
        let (mut shown, mut out) = (Vec::with_capacity(source.len() + lines.len() + 1), vec![]);
        for (n, &(a, b)) in lines.iter().enumerate() {
            if n > 0 {
                shown.push(10);
            }
            out.push(Line { from: at[a], to: at[b], at: shown.len(), w: width(a, b) });
            shown.extend_from_slice(&source[at[a]..at[b]]);
        }
        if dots {
            shown.push(0x2026);
        }
        let ((up, down), line) = (self.reach(t.face, t.size), (t.size * t.line * 64.0).floor() / 64.0); // a browser adds heights up in 64ths
        let base = ((line - up - down) / 2.0).floor() + up; // whole pixels, as a browser sets it
        let (layout, w) = self.set(&shown, t, &out, line, base)?;
        Ok(Laid { layout, w, h: line * out.len() as f32, lines: out, line, base, clipped: dots, tall: (up, down), source })
    }
    fn icon(&self, name: &str) -> Option<Shape> {
        let (key, d) = ICONS.iter().find(|i| i.0 == name)?;
        if let Some(g) = self.kept.icons.borrow().get(key) {
            return Some(g.clone());
        }
        let g = self.path(true, |p| svg(p, d)).ok()?;
        self.kept.icons.borrow_mut().insert(key, g.clone());
        Some(g)
    }
}

/// A picture in memory: blue, green, red, alpha, with the colors already multiplied by alpha.
#[derive(Clone, PartialEq)]
pub struct Shot {
    pub w: u32,
    pub h: u32,
    pub bgra: Vec<u8>,
}
impl Shot {
    pub fn at(&self, x: u32, y: u32) -> [u8; 4] {
        let i = ((y * self.w + x) * 4) as usize;
        [self.bgra[i + 2], self.bgra[i + 1], self.bgra[i], self.bgra[i + 3]]
    }
    /// With the colors as they are, not multiplied by alpha.
    pub fn straight(&self) -> Vec<u8> {
        let plain = |c: &[u8]| {
            let f = |v: u8| if c[3] == 0 { 0 } else { ((v as u32 * 255 + c[3] as u32 / 2) / c[3] as u32).min(255) as u8 };
            [f(c[0]), f(c[1]), f(c[2]), c[3]]
        };
        self.bgra.chunks_exact(4).flat_map(plain).collect()
    }
    pub fn png(&self) -> Vec<u8> {
        let (mut rgba, mut out) = (self.straight(), std::io::Cursor::new(vec![]));
        rgba.chunks_exact_mut(4).for_each(|c| c.swap(0, 2));
        if let Some(i) = image::RgbaImage::from_raw(self.w, self.h, rgba) {
            let _ = i.write_to(&mut out, image::ImageFormat::Png);
        }
        out.into_inner()
    }
}

/// The outline of an icon, from the d of an SVG path.
pub fn svg(p: &Path, d: &str) {
    for s in svg_steps(d) {
        match s {
            Step::Start(x, y) => p.start(x, y),
            Step::Line(x, y) => p.line(x, y),
            Step::Curve(a, b, c, d, x, y) => p.curve(a, b, c, d, x, y),
            Step::Arc(rx, ry, turn, large, sweep, x, y) => p.arc(rx, ry, turn, large, sweep, x, y),
            Step::Close => p.close(),
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    Start(f32, f32),
    Line(f32, f32),
    Curve(f32, f32, f32, f32, f32, f32),
    Arc(f32, f32, f32, bool, bool, f32, f32),
    Close,
}
pub fn svg_steps(d: &str) -> Vec<Step> {
    let (b, mut i, mut out) = (d.as_bytes(), 0, vec![]);
    let gap = |i: &mut usize| while *i < b.len() && (b[*i] == b' ' || b[*i] == b',') { *i += 1 };
    let number = |i: &mut usize| {
        gap(i);
        let (from, mut dot) = (*i, false);
        if *i < b.len() && (b[*i] == b'-' || b[*i] == b'+') {
            *i += 1;
        }
        while *i < b.len() && (b[*i].is_ascii_digit() || b[*i] == b'.' && !dot) {
            dot |= b[*i] == b'.';
            *i += 1;
        }
        d[from..*i].parse::<f32>().unwrap_or(0.0)
    };
    let flag = |i: &mut usize| {
        gap(i);
        *i += 1;
        b.get(*i - 1) == Some(&b'1')
    };
    let (mut x, mut y, mut sx, mut sy, mut cx, mut cy, mut what, mut open) = (0.0, 0.0, 0.0, 0.0, 0.0, 0.0, b'M', false);
    loop {
        gap(&mut i);
        let Some(&c) = b.get(i) else { return out };
        if c.is_ascii_alphabetic() {
            what = c;
            i += 1;
        } else if what.eq_ignore_ascii_case(&b'z') {
            return out;
        }
        let (ox, oy) = if what.is_ascii_lowercase() { (x, y) } else { (0.0, 0.0) };
        let kind = what.to_ascii_lowercase();
        if !open && !matches!(kind, b'm' | b'z') {
            out.push(Step::Start(x, y));
            open = true;
        }
        let turned;
        match kind {
            b'm' => {
                (x, y) = (ox + number(&mut i), oy + number(&mut i));
                (sx, sy, open) = (x, y, true);
                out.push(Step::Start(x, y));
                what = if what == b'm' { b'l' } else { b'L' };
                turned = (x, y);
            }
            b'l' | b'h' | b'v' => {
                if kind != b'v' {
                    x = ox + number(&mut i);
                }
                if kind != b'h' {
                    y = oy + number(&mut i);
                }
                out.push(Step::Line(x, y));
                turned = (x, y);
            }
            b'c' | b's' => {
                let (x1, y1) = if kind == b'c' { (ox + number(&mut i), oy + number(&mut i)) } else { (2.0 * x - cx, 2.0 * y - cy) };
                let (x2, y2) = (ox + number(&mut i), oy + number(&mut i));
                (x, y) = (ox + number(&mut i), oy + number(&mut i));
                out.push(Step::Curve(x1, y1, x2, y2, x, y));
                turned = (x2, y2);
            }
            b'a' => {
                let (rx, ry, turn, large, sweep) = (number(&mut i), number(&mut i), number(&mut i), flag(&mut i), flag(&mut i));
                (x, y) = (ox + number(&mut i), oy + number(&mut i));
                out.push(Step::Arc(rx, ry, turn, large, sweep, x, y));
                turned = (x, y);
            }
            b'z' => {
                out.push(Step::Close);
                (x, y, open) = (sx, sy, false);
                turned = (x, y);
            }
            _ => return out,
        }
        (cx, cy) = turned;
    }
}

impl Canvas<'_> {
    /// Everything in here is this much there, each piece for itself.
    pub fn faint(&self, alpha: f32, draw: impl FnOnce(&Self)) {
        let was = self.alpha.replace(self.alpha.get() * alpha);
        draw(self);
        self.alpha.set(was);
    }
    pub fn clip(&self, r: Rect, draw: impl FnOnce(&Self)) {
        self.cut(self.snap(r), draw);
    }
    /// With its edges on whole pixels of the screen, so that they are sharp.
    pub fn snap(&self, r: Rect) -> Rect {
        let m = self.base.get();
        if m.m12 != 0.0 || m.m21 != 0.0 {
            return r;
        }
        let (l, t) = ((r.x * m.m11 + m.m31).round(), (r.y * m.m22 + m.m32).round());
        let (right, bottom) = ((r.right() * m.m11 + m.m31).round(), (r.bottom() * m.m22 + m.m32).round());
        Rect::new((l - m.m31) / m.m11, (t - m.m32) / m.m22, (right - l) / m.m11, (bottom - t) / m.m22)
    }
    /// An icon, turned by this many degrees around its middle.
    pub fn icon(&self, name: &str, x: f32, y: f32, size: f32, turn: f32, c: Color) {
        if let Some(g) = self.p.icon(name) {
            let mut m = Matrix3x2::scale(size / 256.0, size / 256.0) * Matrix3x2::translation(x, y);
            if turn != 0.0 {
                m = Matrix3x2::scale(size / 256.0, size / 256.0) * spin(turn, size / 2.0, size / 2.0) * Matrix3x2::translation(x, y);
            }
            self.with(m, |k| k.shape(&g, c));
        }
    }
}
/// Turned by this many degrees around a point.
pub fn spin(degrees: f32, x: f32, y: f32) -> Matrix3x2 {
    Matrix3x2::rotation_around(degrees, Vector2::new(x, y))
}
/// The part of a window that has to be drawn again, on whole screen pixels: left, top, right, bottom.
pub fn pixels(r: Rect, scale: f32, w: i32, h: i32) -> [i32; 4] {
    [((r.x * scale).floor() as i32).clamp(0, w), ((r.y * scale).floor() as i32).clamp(0, h), ((r.right() * scale).ceil() as i32).clamp(0, w), ((r.bottom() * scale).ceil() as i32).clamp(0, h)]
}
