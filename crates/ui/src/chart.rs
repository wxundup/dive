//! The pictures of an answer: bars, a line, a table, steps, a flowchart. Everything is laid out once, for one width, into a Scene:
//! a list of marks at fixed places. A frame then only draws them, and what grows or is under the mouse comes as Play.
//! The places are the ones of card.jsx and ui/charts.css.
use crate::app::{DEEP, SOFT, TEXT, WELL_2};
use crate::paint::{ALL, Canvas, Color, Face, Laid, Matrix3x2, ONE, Paint, Rect, Type, Wrap, break_lines, rgb};
use crate::state::text;
use accesskit::Role;
use dive_types::{Value, re};
use std::rc::Rc;
use windows::Win32::Graphics::Direct2D::ID2D1PathGeometry1;

const NODE: Color = rgb(0x2b2521);
/// Size of the words in a picture.
const PLAIN: Type = Type::new(Face::Text, 13.5);
const SMALL: Type = Type::new(Face::Text, 13.0);
const BOLD: Type = Type::new(Face::Strong, 13.0);
/// Room beside a line chart, and its height.
const PAD: f32 = 8.0;
const HIGH: f32 = 116.0;

/// One thing in a picture, from its left top corner.
pub enum Mark {
    /// A text: the lines it has, each with its place, and how much it is scaled.
    Words { text: String, rows: Vec<(Rc<Laid>, f32, f32)>, k: f32, c: Color },
    /// A thin line on whole pixels.
    Rule(Rect, Color),
    /// A bar that grows from its straight side. back: to the left.
    Bar { r: Rect, back: bool, row: usize, c: Color },
    /// Covers the line under a label.
    Gap(Rect),
    /// A box with round corners and an edge in the middle of its outline.
    Box { r: Rect, radius: f32, wide: f32, c: Color },
    /// Any other outline, filled like a box.
    Shape { g: ID2D1PathGeometry1, r: Rect, wide: f32, c: Color },
    Path { g: ID2D1PathGeometry1, wide: f32, c: Color },
}
/// What a screen reader is told about a part of a picture.
pub struct Part {
    pub role: Role,
    pub name: String,
    pub r: Rect,
    pub kids: Vec<Part>,
}
/// Where the values of a line chart are, and what shows while the mouse is on one of them.
pub struct Line {
    pub at: Vec<(f32, f32)>,
    pub says: Vec<Rc<Laid>>,
    /// name and value of both ends, and the name of each value alone
    pub ends: Block,
    pub names: Vec<Block>,
    run: Option<ID2D1PathGeometry1>,
    c: Color,
}
/// A few words with their height.
pub struct Block {
    pub marks: Vec<Mark>,
    pub h: f32,
}
pub struct Scene {
    pub w: f32,
    pub h: f32,
    pub marks: Vec<Mark>,
    /// nothing outside of this shows
    pub clip: Option<Rect>,
    pub line: Option<Line>,
    pub part: Part,
    /// what shows when the mouse rests somewhere
    pub tips: Vec<(Rect, String)>,
    /// how many bars grow
    pub bars: usize,
}
/// What is different from frame to frame.
#[derive(Clone, Default, PartialEq, Debug)]
pub struct Play {
    /// how far each bar has grown, 0 to 1
    pub bars: Vec<f32>,
    /// how much of the line is there
    pub run: f32,
    /// the value under the mouse
    pub pick: Option<usize>,
}

/// A number as the page showed it: 1,234.5, at most `places` decimals, halves away from zero.
fn grouped(v: f64, places: usize) -> String {
    let s = format!("{}", v.abs());
    let (whole, part) = s.split_once('.').unwrap_or((&s, ""));
    let mut digits: Vec<u8> = whole.bytes().chain(part.bytes().chain(std::iter::repeat(b'0')).take(places)).map(|b| b - b'0').collect();
    if part.as_bytes().get(places).is_some_and(|&d| d >= b'5') {
        match digits.iter().rposition(|d| *d < 9) {
            Some(i) => {
                digits[i] += 1;
                digits[i + 1..].fill(0);
            }
            None => {
                digits.fill(0);
                digits.insert(0, 1);
            }
        }
    }
    let (whole, part) = digits.split_at(digits.len() - places);
    let mut out = String::from(if v.is_sign_negative() { "-" } else { "" });
    for (i, d) in whole.iter().enumerate() {
        if i > 0 && (whole.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push((b'0' + d) as char);
    }
    let part: String = part.iter().map(|d| (b'0' + d) as char).collect();
    if !part.trim_end_matches('0').is_empty() {
        out.push('.');
        out.push_str(part.trim_end_matches('0'));
    }
    out
}
/// A value with its unit: $12, 25 Hz, 40%.
pub fn say(v: f64, unit: &str) -> String {
    let n = grouped(v, if v.abs() < 10.0 { 2 } else { 1 });
    match unit {
        "" => n,
        "$" | "€" | "£" | "¥" => format!("{}{unit}{}", if v < 0.0 { "-" } else { "" }, n.replacen('-', "", 1)),
        _ => format!("{n}{}{unit}", if unit.starts_with(['%', '°']) { "" } else { " " }),
    }
}
fn word(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Null => String::new(),
        v => v.to_string(),
    }
}
fn list(v: Option<&Value>) -> &[Value] {
    v.and_then(Value::as_array).map_or(&[], Vec::as_slice)
}
/// [["Monday", 6], ...]
fn pairs(v: &Value) -> Vec<(String, f64)> {
    list(v.get("items")).iter().filter_map(|i| Some((word(i.get(0)?), i.get(1)?.as_f64()?))).collect()
}
/// A text at a place, with every line at the right edge if asked.
fn words(p: &Paint, s: &str, t: Type, room: f32, wrap: Wrap, right: bool, x: f32, y: f32, c: Color) -> (Mark, f32) {
    let l = p.text(s, t, room, wrap);
    let h = l.h;
    let rows = if right && l.lines.len() > 1 {
        l.lines.iter().enumerate().map(|(n, line)| {
            let one = p.text(&l.part(line.from, line.to), t, f32::INFINITY, ONE);
            (one.clone(), x + room - one.w, y + n as f32 * l.line)
        }).collect()
    } else {
        let x = if right { x + room - l.w } else { x };
        vec![(l, x, y)]
    };
    (Mark::Words { text: s.to_string(), rows, k: 1.0, c }, h)
}
fn image(name: String, w: f32, h: f32) -> Part {
    Part { role: Role::Image, name, r: Rect::new(0.0, 0.0, w, h), kids: vec![] }
}
fn spoken(items: &[(String, f64)], unit: &str) -> String {
    items.iter().map(|(n, v)| format!("{n} {}", say(*v, unit))).collect::<Vec<_>>().join(", ")
}

/// The picture for what sketch checked: {"kind": "bars" | "line" | "table" | "flow" | "steps", ...}. room: exactly how wide it is, tall: how high a flowchart may get.
/// None: there is nothing to draw in it, and only title and text show.
pub fn scene(p: &Paint, view: &Value, room: f32, tall: f32, accent: Color) -> Option<Scene> {
    match text(view, "kind").as_str() {
        "bars" => bars(p, &pairs(view), &text(view, "unit"), room, accent),
        "line" => line(p, &pairs(view), &text(view, "unit"), room, accent),
        "table" => table(p, view, room),
        "steps" => steps(p, view, room, accent),
        "flow" => Flow::read(p, view).map(|f| f.scene(p, room, tall, accent)),
        _ => None,
    }
}

fn bars(p: &Paint, items: &[(String, f64)], unit: &str, room: f32, accent: Color) -> Option<Scene> {
    if items.is_empty() {
        return None;
    }
    let (top, low) = items.iter().fold((0.0f64, 0.0f64), |a, i| (a.0.max(i.1), a.1.min(i.1)));
    let all = if top - low == 0.0 { 1.0 } else { top - low };
    let zero = -low / all;
    let value = Type::new(Face::Strong, 13.5).tabular();
    let (mut marks, mut tips, mut y) = (vec![], vec![], 0.0);
    for (n, (name, v)) in items.iter().enumerate() {
        let said = say(*v, unit);
        // three columns: the name up to 96 wide, the bar, the value at least 40. The name and the value grow at the same pace while there is room
        let (free, most) = (room - 18.0, p.text(&said, value, f32::INFINITY, ONE).w.max(40.0));
        let right = most.min((free - 96.0).max(40.0 + (free - 40.0) / 2.0)).min(free);
        let left = (free - right).min(96.0);
        let (name_mark, a) = words(p, name, PLAIN.line(1.2), left, Wrap { lines: 2, pretty: false }, false, 0.0, 0.0, TEXT);
        let (value_mark, b) = words(p, &said, value, right, ALL, true, room - right, 0.0, TEXT);
        let a = if name.is_empty() { 0.0 } else { a };
        let h = a.max(b).max(14.0);
        for (mut m, own) in [(name_mark, a), (value_mark, b)] {
            if let Mark::Words { rows, .. } = &mut m {
                rows.iter_mut().for_each(|r| r.2 += y + (h - own) / 2.0);
            }
            marks.push(m);
        }
        let track = (free - left - right).max(0.0);
        let from = if *v < 0.0 { zero + v / all } else { zero };
        let r = Rect::new(left + 9.0 + (from * track as f64) as f32, y + (h - 14.0) / 2.0, ((v.abs() / all).max(0.008) * track as f64) as f32, 14.0);
        marks.push(Mark::Bar { r, back: *v < 0.0, row: n, c: accent });
        tips.push((Rect::new(0.0, y, room, h), format!("{name}: {said}")));
        y += h + 7.0;
    }
    let h = y - 7.0;
    Some(Scene { w: room, h, marks, clip: None, line: None, part: image(spoken(items, unit), room, h), tips, bars: items.len() })
}

/// A name with its value behind it, wrapped as one text. Gives back how wide it gets, too.
fn named(p: &Paint, name: &str, value: Option<&str>, room: f32) -> (Vec<Mark>, f32, f32) {
    let codes = |s: &str| s.encode_utf16().collect::<Vec<u16>>();
    let (name, value) = (codes(name), codes(value.unwrap_or("")));
    let mut all = p.pieces(&name, SMALL).unwrap_or_default();
    let split = all.len();
    if let Some(l) = all.last_mut() {
        l.ends = false; // the value stays with the last word
    }
    all.extend(p.pieces(&value, BOLD).unwrap_or_default());
    if let Some(v) = all.get_mut(split) {
        v.w += 6.0;
    }
    let (rows, mut marks, mut widest) = (break_lines(&all, room, false), vec![], 0.0f32);
    let part = |from: usize, a: usize, b: usize, s: &[u16]| {
        let at = |n: usize| all[from..n].iter().map(|q| q.len).sum::<usize>();
        String::from_utf16_lossy(&s[at(a).min(s.len())..at(b).min(s.len())])
    };
    let wide = |a: usize, b: usize| all[a..b.max(a)].iter().map(|q| q.w).sum::<f32>();
    let line = p.text("0", SMALL, f32::INFINITY, ONE).line;
    for (n, &(a, b)) in rows.iter().enumerate() {
        let (cut, y) = (b.min(split).max(a), n as f32 * line);
        if cut > a {
            marks.push(words(p, &part(0, a, cut, &name), SMALL, f32::INFINITY, ONE, false, 0.0, y, SOFT).0);
        }
        if b > split {
            let from = a.max(split);
            let x = wide(a, from) + if from == split { 6.0 } else { 0.0 };
            marks.push(words(p, &part(split, from, b, &value), BOLD, f32::INFINITY, ONE, false, x, y, TEXT).0);
        }
        widest = widest.max(wide(a, b));
    }
    (marks, widest, rows.len() as f32 * line)
}
/// The longest part of it that is not broken.
fn least(p: &Paint, name: &str, value: &str) -> f32 {
    let all: Vec<&str> = name.split(' ').collect();
    let (last, rest) = all.split_last().map_or(("", &[][..]), |(l, r)| (*l, r));
    let mut tail = value.split(' ');
    let w = |s: &str, t: Type| p.text(s, t, f32::INFINITY, ONE).w;
    let glued = w(last, SMALL) + 6.0 + w(tail.next().unwrap_or(""), BOLD);
    rest.iter().map(|s| w(s, SMALL)).chain(tail.map(|s| w(s, BOLD))).fold(glued, f32::max)
}
fn shift(marks: &mut [Mark], dx: f32, dy: f32) {
    for m in marks {
        if let Mark::Words { rows, .. } = m {
            rows.iter_mut().for_each(|r| (r.1, r.2) = (r.1 + dx, r.2 + dy));
        }
    }
}
fn line(p: &Paint, items: &[(String, f64)], unit: &str, w: f32, accent: Color) -> Option<Scene> {
    let last = items.len().checked_sub(1)?;
    let (mut lo, mut hi) = items.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |a, i| (a.0.min(i.1), a.1.max(i.1)));
    if lo > 0.0 && lo < hi * 0.5 {
        lo = 0.0;
    }
    if hi == lo {
        hi += 1.0;
        lo -= 1.0;
    }
    let y = |v: f64| 22.0 + (1.0 - (v - lo) / (hi - lo)) as f32 * (HIGH - 32.0);
    let at: Vec<(f32, f32)> = items.iter().enumerate().map(|(i, v)| (PAD + i as f32 / last.max(1) as f32 * (w - PAD * 2.0), y(v.1))).collect();
    let says: Vec<String> = items.iter().map(|i| say(i.1, unit)).collect();
    // the names of both ends share the width: a long one gives up more of it, but not more than its longest word needs
    let ends = {
        let one = |i: usize, room| named(p, &items[i].0, Some(&says[i]), room);
        let (a, b) = (one(0, f32::INFINITY).1, one(last, f32::INFINITY).1);
        let over = a + b - w;
        let (mut a, mut b) = if over <= 0.0 { (a, b) } else {
            let (la, lb) = (least(p, &items[0].0, &says[0]), least(p, &items[last].0, &says[last]));
            let (na, nb) = (a - over * a / (a + b), b - over * b / (a + b));
            if na < la { (la, w - la) } else if nb < lb { (w - lb, lb) } else { (na, nb) }
        };
        if a.min(b) < w / 8.0 && over > 0.0 {
            (a, b) = (w / 2.0, w / 2.0); // words that are longer than the card
        }
        let ((mut marks, _, ha), (mut other, _, hb)) = (one(0, a), one(last, b));
        shift(&mut other, w - b, 0.0);
        marks.append(&mut other);
        shift(&mut marks, 0.0, HIGH);
        Block { marks, h: ha.max(hb) }
    };
    let names = items.iter().map(|i| {
        let (mut marks, _, h) = named(p, &i.0, None, w);
        shift(&mut marks, 0.0, HIGH);
        Block { marks, h }
    }).collect();
    let run = p.path(false, |g| for (n, q) in at.iter().enumerate() { if n == 0 { g.start(q.0, q.1) } else { g.line(q.0, q.1) } }).ok();
    let (says, h) = (says.iter().map(|s| p.text(s, BOLD, f32::INFINITY, ONE)).collect(), HIGH + ends.h);
    Some(Scene { w, h, marks: vec![], clip: None, line: Some(Line { at, says, ends, names, run, c: accent }), part: image(spoken(items, unit), w, h), tips: vec![], bars: 0 })
}

/// A cell that is only a number, with its unit.
fn numeric(s: &str) -> bool {
    re!(r"^[-+$€£¥]?[0-9.,]+\s?\S{0,4}\z").is_match(s).unwrap_or(false)
}
fn table(p: &Paint, view: &Value, room: f32) -> Option<Scene> {
    let heads: Vec<String> = list(view.get("columns")).iter().map(word).collect();
    let rows: Vec<Vec<String>> = list(view.get("rows")).iter().map(|r| list(Some(r)).iter().map(word).collect()).collect();
    let count = rows.iter().map(Vec::len).chain([heads.len()]).max().filter(|n| *n > 0)?;
    // a column of numbers stands at the right
    let right: Vec<bool> = (0..count).map(|n| n > 0 && rows.iter().all(|r| r.get(n).is_none_or(|c| c.is_empty() || numeric(c)))).collect();
    let set = |t: Type, n: usize| if right[n] { t.tabular() } else { t };
    // each column gets what its longest cell needs, and its share of what is left or missing. Words may be broken anywhere
    let mut wide: Vec<(f32, f32)> = vec![(10.0, 10.0); count];
    let every = heads.iter().enumerate().map(|(n, c)| (n, c, SMALL)).chain(rows.iter().flat_map(|r| r.iter().enumerate().map(|(n, c)| (n, c, PLAIN))));
    for (n, cell, t) in every {
        let all = p.pieces(&cell.encode_utf16().collect::<Vec<u16>>(), set(t, n)).unwrap_or_default();
        let least = all.iter().filter(|q| !q.space).map(|q| q.w).fold(0.0, f32::max);
        let most = p.text(cell, set(t, n), f32::INFINITY, ONE).w;
        wide[n] = (wide[n].0.max(least + 10.0), wide[n].1.max(most + 10.0));
    }
    let (least, most) = wide.iter().fold((0.0, 0.0), |a, w| (a.0 + w.0, a.1 + w.1));
    let cols: Vec<f32> = if most <= room {
        wide.iter().map(|w| w.1 / most * room).collect()
    } else if least < room {
        wide.iter().map(|w| w.0 + (w.1 - w.0) * (room - least) / (most - least)).collect()
    } else {
        wide.iter().map(|w| w.0 / least * room).collect()
    };
    let left: Vec<f32> = cols.iter().scan(0.0, |x, w| { let at = *x; *x += w; Some(at) }).collect();
    let mut marks = vec![];
    let mut row = |cells: &[String], t: Type, c: Color, edge: f32, below: usize, y: f32| {
        // the lines between rows are shared: half of one belongs to each
        let (mut h, mut parts) = (0.0f32, vec![]);
        for (n, cell) in cells.iter().enumerate() {
            let inside = (cols[n] - 10.0).max(1.0);
            let own = if cell.is_empty() { 0.0 } else {
                let (m, own) = words(p, cell, set(t, n), inside, ALL, right[n], left[n] + if right[n] { 10.0 } else { 0.0 }, y + edge + 5.0, c);
                marks.push(m);
                own
            };
            h = h.max(own + 10.0 + edge + if n < below { 0.5 } else { 0.0 });
        }
        for (n, cell) in cells.iter().enumerate() {
            parts.push(Part { role: if t == SMALL { Role::ColumnHeader } else { Role::Cell }, name: cell.clone(), r: Rect::new(left[n], y, cols[n], h), kids: vec![] });
        }
        if edge > 0.0 && !cells.is_empty() {
            let end = cells.len() - 1;
            marks.push(Mark::Rule(Rect::new(0.0, y - 0.5, left[end] + cols[end], 1.0), WELL_2));
        }
        (h, Part { role: Role::Row, name: String::new(), r: Rect::new(0.0, y, room, h), kids: parts })
    };
    let (mut y, mut kids) = (0.0, vec![]);
    if heads.is_empty() {
        y = 0.5;
    } else {
        let (h, part) = row(&heads, SMALL, SOFT, 0.0, rows.first().map_or(0, Vec::len), 0.0);
        y += h;
        kids.push(part);
    }
    for (n, r) in rows.iter().enumerate() {
        let (h, part) = row(r, PLAIN, TEXT, 0.5, rows.get(n + 1).map_or(0, Vec::len), y);
        y += h;
        kids.push(part);
    }
    Some(Scene { w: room, h: y, marks, clip: None, line: None, part: Part { role: Role::Table, name: String::new(), r: Rect::new(0.0, 0.0, room, y), kids }, tips: vec![], bars: 0 })
}

fn steps(p: &Paint, view: &Value, room: f32, accent: Color) -> Option<Scene> {
    let items: Vec<String> = list(view.get("items")).iter().map(word).collect();
    let (mut marks, mut kids, mut y) = (vec![], vec![], 0.0);
    let number = Type::new(Face::Strong, 13.5).tabular();
    // a number ends with a space, which keeps it off its words
    let space = p.text("0 0", number, f32::INFINITY, ONE).w - 2.0 * p.text("0", number, f32::INFINITY, ONE).w;
    for (n, s) in items.iter().enumerate() {
        let (m, h) = words(p, s, PLAIN, room - 23.0, ALL, false, 23.0, y, TEXT);
        let count = p.text(&format!("{}.", n + 1), number, f32::INFINITY, ONE);
        let x = 20.0 - space - count.w;
        marks.push(Mark::Words { text: format!("{}.", n + 1), rows: vec![(count, x, y)], k: 1.0, c: accent });
        marks.push(m);
        kids.push(Part { role: Role::ListItem, name: format!("{}. {s}", n + 1), r: Rect::new(0.0, y, room, h), kids: vec![] });
        y += h + 6.0;
    }
    let h = y - 6.0;
    (!items.is_empty()).then(|| Scene { w: room, h, marks, clip: None, line: None, part: Part { role: Role::List, name: String::new(), r: Rect::new(0.0, 0.0, room, h), kids }, tips: vec![], bars: 0 })
}

/// A flowchart as sketch laid it out, in a room of its own size.
pub struct Flow {
    w: f32,
    h: f32,
    /// what everything moves to the right, for a label that is wider than the boxes
    dx: f32,
    links: Vec<(Vec<(f32, f32)>, usize, String)>,
    boxes: Vec<(String, Rect, String)>,
    name: String,
}
const LABEL: Type = Type::new(Face::Text, 13.0);
const INSIDE: Type = Type::new(Face::Strong, 15.0);
impl Flow {
    pub fn read(p: &Paint, view: &Value) -> Option<Flow> {
        let number = |k: &str| view.get(k).and_then(Value::as_f64).map(|v| v as f32).filter(|v| *v > 0.0);
        let (w, h) = (number("w")?, number("h")?);
        let (mut links, mut boxes, mut names) = (vec![], vec![], vec![]);
        for o in list(view.get("items")) {
            let words = text(o, "text");
            if !words.is_empty() {
                names.push(words.replace('\n', " "));
            }
            let numbers = |v: &Value| list(Some(v)).iter().filter_map(Value::as_f64).map(|v| v as f32).collect::<Vec<f32>>();
            if let Some(q) = o.get("points") {
                let q: Vec<(f32, f32)> = list(Some(q)).iter().filter_map(|q| Some((q.get(0)?.as_f64()? as f32, q.get(1)?.as_f64()? as f32))).collect();
                if q.len() > 1 {
                    let seg = o.get("seg").and_then(Value::as_u64).unwrap_or(0) as usize;
                    links.push((q, seg, words));
                }
            } else if let Some([l, t, r, b]) = o.get("box").map(numbers).as_deref() {
                boxes.push((text(o, "t"), Rect::new(*l, *t, r - l, b - t), words));
            }
        }
        let (mut l, mut r) = (0.0f32, w);
        for (q, seg, words) in links.iter().filter(|l| !l.2.is_empty()) {
            if let Some((x, _)) = middle(q, *seg) {
                let half = p.text(words, LABEL, f32::INFINITY, ONE).w / 2.0 + 2.0;
                (l, r) = (l.min(x - half), r.max(x + half));
            }
        }
        Some(Flow { w: r - l, h, dx: -l, links, boxes, name: names.join(", ") })
    }
    /// How wide it gets at most: a little larger than sketch made it, as long as it is not too high.
    pub fn wide(&self, most: f32, tall: f32) -> f32 {
        (self.w * 1.15).min(most).min(self.w * tall / self.h)
    }
    pub fn scene(&self, p: &Paint, room: f32, tall: f32, accent: Color) -> Scene {
        let wide = self.wide(408.0, tall).min(room);
        let (k, left, mut marks) = (wide / self.w, (room - wide) / 2.0, vec![]);
        let (x, y) = (|v: f32| left + (v + self.dx) * k, |v: f32| 2.0 + v * k);
        let centred = |s: &str, t: Type, cx: f32, cy: f32| {
            let l = p.text(s, t, f32::INFINITY, ONE);
            // the letters stand so that the middle between their highest and lowest point is there
            let (up, down) = p.reach(t.face, t.size * k);
            let top = y(cy) + (up - down) / 2.0 - l.base * k;
            let x = x(cx) - l.w * k / 2.0;
            Mark::Words { text: s.to_string(), rows: vec![(l, x, top)], k, c: TEXT }
        };
        for (q, seg, words) in &self.links {
            let at: Vec<(f32, f32)> = q.iter().map(|q| (x(q.0), y(q.1))).collect();
            let run = p.path(false, |g| for (n, q) in at.iter().enumerate() { if n == 0 { g.start(q.0, q.1) } else { g.line(q.0, q.1) } });
            marks.extend(run.ok().map(|g| Mark::Path { g, wide: 1.6 * k, c: SOFT }));
            let (a, b) = (at[at.len() - 2], at[at.len() - 1]);
            let far = (b.0 - a.0).hypot(b.1 - a.1);
            if far > 0.0 {
                // the tip: two short lines back from the end, 0.8 of the size they were drawn in
                let (dx, dy, s) = ((b.0 - a.0) / far, (b.1 - a.1) / far, 0.8 * k);
                let from = |u: f32, v: f32| (b.0 + ((u - 8.0) * dx - v * dy) * s, b.1 + ((u - 8.0) * dy + v * dx) * s);
                let (a, c) = (from(1.0, -4.0), from(1.0, 4.0));
                let tip = p.path(false, |g| {
                    g.start(a.0, a.1);
                    g.line(b.0, b.1);
                    g.line(c.0, c.1);
                });
                marks.extend(tip.ok().map(|g| Mark::Path { g, wide: 1.6 * s, c: SOFT }));
            }
            if let (false, Some((cx, cy))) = (words.is_empty(), middle(q, *seg)) {
                let half = words.encode_utf16().count() as f32 * 3.6 + 4.0;
                marks.push(Mark::Gap(Rect::new(x(cx - half), y(cy - 10.0), half * 2.0 * k, 20.0 * k)));
                marks.push(centred(words, LABEL, cx, cy));
            }
        }
        for (kind, r, words) in &self.boxes {
            let at = Rect::new(x(r.x), y(r.y), r.w * k, r.h * k);
            let (cx, cy, wide) = (at.x + at.w / 2.0, at.y + at.h / 2.0, 1.6 * k);
            let shape = match kind.as_str() {
                "diamond" => p.path(false, |g| {
                    g.start(cx, at.y);
                    g.line(at.right(), cy);
                    g.line(cx, at.bottom());
                    g.line(at.x, cy);
                    g.close();
                }).ok(),
                "ellipse" => p.path(false, |g| {
                    g.start(at.x, cy);
                    g.arc(at.w / 2.0, at.h / 2.0, 0.0, false, true, at.right(), cy);
                    g.arc(at.w / 2.0, at.h / 2.0, 0.0, false, true, at.x, cy);
                    g.close();
                }).ok(),
                _ => None,
            };
            marks.push(match shape {
                Some(g) => Mark::Shape { g, r: at, wide, c: accent },
                None => Mark::Box { r: at, radius: 10.0 * k, wide, c: accent },
            });
            let rows: Vec<&str> = words.split('\n').collect();
            for (n, s) in rows.iter().enumerate().filter(|r| !r.1.is_empty()) {
                marks.push(centred(s, INSIDE, r.x + r.w / 2.0, r.y + r.h / 2.0 + (n as f32 - (rows.len() as f32 - 1.0) / 2.0) * 20.0));
            }
        }
        let svg = Rect::new(left, 2.0, wide, self.h * k);
        Scene { w: room, h: 2.0 + self.h * k, marks, clip: Some(svg), line: None, part: image(self.name.clone(), room, 2.0 + self.h * k), tips: vec![], bars: 0 }
    }
}
/// Where the label of a link is: in the middle of one of its parts.
fn middle(q: &[(f32, f32)], seg: usize) -> Option<(f32, f32)> {
    let (a, b) = (q.get(seg)?, q.get(seg + 1)?);
    Some(((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0))
}

impl Scene {
    /// How high it is now: under the mouse a line chart has other words below it.
    pub fn high(&self, play: &Play) -> f32 {
        match (&self.line, play.pick) {
            (Some(l), Some(n)) => l.names.get(n).map_or(self.h, |b| HIGH + b.h),
            _ => self.h,
        }
    }
    /// The value of a line chart that is nearest to this place, while the mouse is on the chart.
    pub fn pick(&self, x: f32, y: f32) -> Option<usize> {
        let last = self.line.as_ref()?.at.len() - 1;
        let on = (0.0..self.w).contains(&x) && (0.0..HIGH).contains(&y);
        on.then(|| (((x - PAD) / (self.w - PAD * 2.0) * last as f32 + 0.5).floor().max(0.0) as usize).min(last))
    }
    /// All that is drawn now, for looking at it: in tests, and for what is read out.
    pub fn shown(&self, play: &Play) -> impl Iterator<Item = &Mark> {
        let block = self.line.as_ref().map(|l| play.pick.and_then(|n| l.names.get(n)).unwrap_or(&l.ends));
        self.marks.iter().chain(block.into_iter().flat_map(|b| &b.marks))
    }
    /// The place of the value that shows over a line chart.
    pub fn over(&self, n: usize) -> Option<(&Rc<Laid>, f32, f32)> {
        let l = self.line.as_ref()?;
        let (t, x) = (l.says.get(n)?, l.at.get(n)?.0);
        let left = if x < 50.0 { x } else if x > self.w - 50.0 { x - t.w } else { x - t.w / 2.0 };
        Some((t, left.min(self.w - PAD - t.w).max(PAD), 12.0 - t.base))
    }
    pub fn draw(&self, c: &Canvas, x: f32, y: f32, play: &Play) {
        c.moved(x, y, |c| {
            let all = |c: &Canvas| self.marks.iter().for_each(|m| m.draw(c, play));
            match self.clip {
                Some(r) => c.clip(r, all),
                None => all(c),
            }
            if let Some(l) = &self.line {
                l.draw(c, self, play);
            }
        });
    }
}
impl Mark {
    fn draw(&self, c: &Canvas, play: &Play) {
        match self {
            Mark::Words { rows, k, c: color, .. } => for (t, x, y) in rows {
                if *k == 1.0 {
                    c.text(t, *x, *y, *color);
                } else {
                    c.with(Matrix3x2::scale(*k, *k) * Matrix3x2::translation(*x, *y), |c| c.text(t, 0.0, 0.0, *color));
                }
            },
            Mark::Rule(r, color) => c.fill(c.snap(*r), 0.0, *color),
            Mark::Bar { r, back, row, c: color } => {
                let (r, k) = (c.snap(*r), play.bars.get(*row).copied().unwrap_or(1.0));
                let still = if *back { r.right() } else { r.x };
                // round only at its far end: the other one is cut off
                let whole = Rect::new(if *back { r.x } else { r.x - 8.0 }, r.y, r.w + 8.0, r.h);
                let draw = |c: &Canvas| c.cut(r, |c| c.fill(whole, r.w.min(4.0), *color));
                if k >= 1.0 { draw(c) } else if k > 0.0 { c.with(Matrix3x2 { m11: k, m12: 0.0, m21: 0.0, m22: 1.0, m31: still * (1.0 - k), m32: 0.0 }, draw) }
            }
            Mark::Gap(r) => c.fill(*r, 0.0, DEEP),
            Mark::Box { r, radius, wide, c: color } => {
                c.fill(*r, *radius, NODE);
                c.ring(r.grow(wide / 2.0), radius + wide / 2.0, *wide, *color);
            }
            Mark::Shape { g, wide, c: color, .. } => {
                c.shape(g, NODE);
                c.stroke(g, *wide, true, *color);
            }
            Mark::Path { g, wide, c: color } => c.stroke(g, *wide, true, *color),
        }
    }
}
impl Line {
    fn draw(&self, c: &Canvas, s: &Scene, play: &Play) {
        for y in [HIGH - 10.0, 22.0] {
            c.line((PAD, y), (s.w - PAD, y), 1.0, WELL_2);
        }
        let last = self.at.len() - 1;
        let (x, y) = self.at[play.pick.unwrap_or(last).min(last)];
        if play.pick.is_some() {
            c.line((x, 20.0), (x, HIGH - 8.0), 1.0, SOFT);
        }
        if play.run >= 1.0 {
            if let Some(g) = &self.run {
                c.stroke(g, 2.0, true, self.c);
            }
        } else if let Some(g) = self.part(c.p, play.run) {
            c.stroke(&g, 2.0, true, self.c);
        }
        // the edge around the point covers the line under it
        c.oval(x, y, 5.5, 5.5, DEEP);
        c.oval(x, y, 3.5, 3.5, self.c);
        if let Some((t, x, y)) = play.pick.and_then(|n| s.over(n)) {
            c.text(t, x, y, TEXT);
        }
        let block = play.pick.and_then(|n| self.names.get(n)).unwrap_or(&self.ends);
        block.marks.iter().for_each(|m| m.draw(c, play));
    }
    /// The start of the line, while it is on its way.
    fn part(&self, p: &Paint, k: f32) -> Option<ID2D1PathGeometry1> {
        let far = |a: &(f32, f32), b: &(f32, f32)| (b.0 - a.0).hypot(b.1 - a.1);
        let mut left = self.at.windows(2).map(|w| far(&w[0], &w[1])).sum::<f32>() * k;
        if left <= 0.0 {
            return None;
        }
        p.path(false, |g| {
            g.start(self.at[0].0, self.at[0].1);
            for w in self.at.windows(2) {
                let long = far(&w[0], &w[1]);
                let k = if long > 0.0 { (left / long).min(1.0) } else { 1.0 };
                g.line(w[0].0 + (w[1].0 - w[0].0) * k, w[0].1 + (w[1].1 - w[0].1) * k);
                left -= long;
                if left <= 0.0 {
                    return;
                }
            }
        }).ok()
    }
}
