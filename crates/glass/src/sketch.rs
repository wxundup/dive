//! Turns what a model describes into a drawing: shapes at places on the screen, or a flowchart that Dive lays out itself.
//! The same drawing becomes ink on the glass (glass) or real shapes on a whiteboard (dive_desk::canvas).
use std::collections::{HashMap, HashSet};
use std::f64::consts::TAU;

use dive_types::{Result, Value, failed, json, py};

use crate::dice::Random;
use crate::glass::Mark;
use crate::icons;

/// A place, and left, top, right, bottom. In screen pixels, with fractions.
pub type Spot = (f64, f64);
pub type Area = (f64, f64, f64, f64);

pub const SHAPES: [(&str, &str); 17] = [("rect", "rect"), ("rectangle", "rect"), ("box", "rect"), ("square", "rect"), ("ellipse", "ellipse"), ("circle", "ellipse"), ("oval", "ellipse"), ("diamond", "diamond"), ("triangle", "triangle"),
    ("arrow", "arrow"), ("line", "line"), ("path", "path"), ("pen", "path"), ("freedraw", "path"), ("curve", "path"), ("text", "text"), ("label", "text")];
/// height of a line of text
pub const LINE: f64 = 1.25;

fn shape(name: &str) -> Option<&'static str> {
    SHAPES.iter().find(|s| s.0 == name).map(|s| s.1)
}

/// One part of a drawing: a box or points, with its words and colors.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Item {
    pub t: &'static str,
    /// as the model wrote them: a name, "#rrggbb" or nothing. fill can also be true.
    pub color: Value,
    pub fill: Value,
    /// height of the letters
    pub size: f64,
    pub text: Option<String>,
    pub area: Option<Area>,
    pub points: Vec<Spot>,
    /// which node of a flow it is, or which two nodes it links
    pub node: Option<usize>,
    pub link: Option<(usize, usize)>,
    /// a line with corners, and which part of it carries the words
    pub bent: bool,
    pub seg: usize,
}

// --- Python's view of what a model wrote ---------------------------------------
static NONE: Value = Value::Null;
fn get<'a>(v: &'a Value, key: &str) -> &'a Value {
    v.get(key).unwrap_or(&NONE)
}
fn truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64() != Some(0.0),
        Value::String(s) => !s.is_empty(),
        Value::Array(a) => !a.is_empty(),
        Value::Object(o) => !o.is_empty(),
    }
}
/// a or b
fn or<'a>(a: &'a Value, b: &'a Value) -> &'a Value {
    if truthy(a) { a } else { b }
}
fn list(v: &Value) -> &[Value] {
    v.as_array().map_or(&[], |a| a)
}
fn first(v: &[Value], n: usize) -> &[Value] {
    &v[..v.len().min(n)]
}
/// str(v)
fn say(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        v => repr(v),
    }
}
/// repr(v)
fn repr(v: &Value) -> String {
    match v {
        Value::Null => "None".into(),
        Value::Bool(b) => if *b { "True" } else { "False" }.into(),
        Value::Number(n) if n.is_f64() => {
            let x = n.as_f64().unwrap_or(0.0);
            if x != 0.0 && (x.abs() < 1e-4 || x.abs() >= 1e16) {
                let s = format!("{x:e}");
                let (m, e) = s.split_once('e').unwrap_or((&s, "0"));
                let e: i32 = e.parse().unwrap_or(0);
                format!("{m}e{}{:02}", if e < 0 { '-' } else { '+' }, e.abs())
            } else {
                py::float(x)
            }
        }
        Value::Number(n) => n.to_string(),
        Value::String(s) => py::repr(s),
        Value::Array(a) => format!("[{}]", a.iter().map(repr).collect::<Vec<_>>().join(", ")),
        Value::Object(o) => format!("{{{}}}", o.iter().map(|(k, v)| format!("{}: {}", py::repr(k), repr(v))).collect::<Vec<_>>().join(", ")),
    }
}
/// s.split()
fn split(s: &str) -> impl Iterator<Item = &str> {
    s.split(|c: char| c.is_whitespace() || ('\x1c'..='\x1f').contains(&c)).filter(|w| !w.is_empty())
}
/// Python reads "1_000" as a number, but not "_1" or "1__0".
fn plain(s: &str) -> Option<String> {
    let s = s.trim_matches(|c: char| c.is_whitespace() || ('\x1c'..='\x1f').contains(&c));
    let c: Vec<char> = s.chars().map(|c| if ('０'..='９').contains(&c) { (b'0' + (c as u32 - '０' as u32) as u8) as char } else { c }).collect(); // wide digits come with Japanese and Chinese
    let digit = |i: Option<usize>| i.and_then(|i| c.get(i)).is_some_and(|c| c.is_ascii_digit());
    (0..c.len()).all(|i| c[i] != '_' || digit(i.checked_sub(1)) && digit(Some(i + 1))).then(|| c.iter().filter(|c| **c != '_').collect())
}
fn int(v: &Value) -> Result<i64> {
    match v {
        Value::Bool(b) => Ok(*b as i64),
        Value::Number(n) => Ok(n.as_i64().unwrap_or(n.as_f64().unwrap_or(0.0) as i64)),
        Value::String(s) => plain(s).and_then(|s| s.parse().ok()).map_or_else(|| failed(format!("invalid literal for int() with base 10: {}", py::repr(s))), Ok),
        v => failed(format!("{} is not a node", repr(v))),
    }
}
/// round(x, 1)
fn round1(x: f64) -> f64 {
    format!("{x:.1}").parse().unwrap_or(x)
}
/// sum() of floats: since Python 3.12 it carries the lost digits along, and the order of a flowchart can hang on them.
fn sum(of: impl IntoIterator<Item = f64>) -> f64 {
    let (mut s, mut c) = (0.0f64, 0.0f64);
    for x in of {
        let t = s + x;
        c += if s.abs() >= x.abs() { (s - t) + x } else { (x - t) + s };
        s = t;
    }
    if c != 0.0 && c.is_finite() { s + c } else { s }
}
fn most(of: impl IntoIterator<Item = f64>) -> f64 {
    of.into_iter().fold(f64::NEG_INFINITY, |a, b| if b > a { b } else { a })
}
fn least(of: impl IntoIterator<Item = f64>) -> f64 {
    of.into_iter().fold(f64::INFINITY, |a, b| if b < a { b } else { a })
}

pub fn number(v: &Value, name: &str) -> Result<f64> {
    let v = match v {
        Value::Bool(b) => Some(*b as u8 as f64),
        Value::Number(n) => n.as_f64(),
        Value::String(s) => plain(s).and_then(|s| s.parse().ok()),
        _ => None,
    };
    match v {
        None => failed(format!("{name} is not a number")),
        Some(v) if !v.is_finite() || v.abs() > 1e5 => failed(format!("{name} is out of range")),
        Some(v) => Ok(v),
    }
}

/// The text in lines of at most that many letters.
pub fn lines(text: &str, wide: usize) -> Vec<String> {
    let mut out = vec![];
    for part in text.split('\n') {
        let (mut row, mut n) = (String::new(), 0);
        for w in split(part) {
            let many = w.chars().count();
            if n > 0 && n + many + 1 > wide {
                out.push(std::mem::take(&mut row));
                n = 0;
            }
            if n > 0 {
                row.push(' ');
                n += 1;
            }
            row.push_str(w);
            n += many;
        }
        out.push(row);
    }
    out
}

thread_local! {
    /// How words are measured. Tests that compare with the Python version put a simple rule here, because Qt and DirectWrite differ by fractions of a pixel.
    pub static RULER: std::cell::Cell<fn(&str, f64) -> f64> = const { std::cell::Cell::new(crate::surface::width) };
}
/// How wide the text is, in the font the layouts are made for: Segoe UI Variable Text.
pub fn width(text: &str, size: f64) -> f64 {
    RULER.get()(text, size)
}

/// What the model wrote, checked and completed. k: screen pixels for each point of text size.
pub fn clean(items: &[Value], k: f64) -> Result<Vec<Item>> {
    let mut out = vec![];
    for it in first(items, 200) {
        let name = or(or(get(it, "t"), get(it, "shape")), get(it, "type"));
        let Some(t) = truthy(name).then(|| say(name).to_lowercase()).and_then(|n| shape(&n)) else {
            return failed(format!("unknown shape {}. Use rect, ellipse, diamond, triangle, arrow, line, path or text", repr(get(it, "t"))));
        };
        let size = number(or(get(it, "size"), &json!(18)), "size")?.clamp(8.0, 200.0) * k;
        let mut o = Item { t, color: get(it, "color").clone(), fill: get(it, "fill").clone(), size, ..Default::default() };
        if o.fill.as_str().is_some_and(|f| matches!(&*f.to_lowercase(), "solid" | "filled" | "full" | "true" | "yes")) { o.fill = json!(true) } // in its own color
        let (text, label) = (get(it, "text"), get(it, "label"));
        if !text.is_null() && text != "" || truthy(label) {
            o.text = Some(py::head(&say(or(text, label)), 400).into());
        }
        let at = |n: &str| number(get(it, n), n);
        if matches!(t, "arrow" | "line" | "path") {
            let ends = json!([[get(it, "x"), get(it, "y")], [get(it, "x2"), get(it, "y2")]]);
            let p = or(or(get(it, "points"), get(it, "path")), &ends);
            for q in first(list(p), 400) {
                o.points.push((number(q.get(0).unwrap_or(&NONE), "x")?, number(q.get(1).unwrap_or(&NONE), "y")?));
            }
            if o.points.len() < 2 {
                return failed(format!("{t} needs two points"));
            }
        } else if t == "text" {
            let Some(text) = o.text.as_ref().filter(|s| !s.is_empty()) else { return failed("text needs its words") };
            let (w, h) = (most(text.split('\n').map(|r| width(r, size))), size * LINE * text.split('\n').count() as f64);
            let (x, y) = (at("x")?, at("y")?);
            o.area = Some((x, y, x + w.max(number(or(get(it, "w"), &json!(0)), "w")?), y + h));
        } else {
            let (x, y, w, h) = (at("x")?, at("y")?, at("w")?, at("h")?);
            if w <= 0.0 || h <= 0.0 {
                return failed("w and h must be more than 0");
            }
            o.area = Some((x, y, x + w, y + h));
        }
        out.push(o);
    }
    if out.is_empty() { failed("there is nothing in items to draw") } else { Ok(out) }
}

/// One of the two numbers of a place, and of the four of a box: 0 left, 1 top, 2 right, 3 bottom.
fn of(p: Spot, i: usize) -> f64 {
    if i == 0 { p.0 } else { p.1 }
}
fn side(a: Area, i: usize) -> f64 {
    [a.0, a.1, a.2, a.3][i]
}
fn middle(a: Area) -> Spot {
    ((a.0 + a.2) / 2.0, (a.1 + a.3) / 2.0)
}

/// A flowchart, laid out in rows so that lines run one way. roomy: more space around the words, for wider letters. {"nodes": ["Start", {"text": "New?", "shape": "diamond"}], "links": [[0, 1], [1, 2, "yes"]], "way": "down" or "right"}.
pub fn flow(chart: &Value, k: f64, roomy: f64, tight: bool) -> Result<Vec<Item>> {
    let mut nodes: Vec<Value> = first(list(get(chart, "nodes")), 40).iter().map(|n| if n.is_object() { n.clone() } else { json!({ "text": say(n) }) }).collect();
    let mut many = nodes.len();
    if many == 0 {
        return failed("a flow needs nodes");
    }
    let mut links: Vec<(usize, usize, String)> = vec![];
    for e in list(get(chart, "links")) {
        let (Some(a), Some(b)) = (e.get(0), e.get(1)) else { return failed(format!("the link {} needs two nodes", repr(e))) };
        let (a, b) = (int(a)?, int(b)?);
        if a < 0 || b < 0 || a >= many as i64 || b >= many as i64 {
            return failed(format!("the link {} points to a node that is not there. Nodes count from 0", repr(e)));
        }
        links.push((a as usize, b as usize, e.get(2).filter(|t| truthy(t)).map(say).unwrap_or_default()));
    }
    if !links.is_empty() {
        // models lose count: a box without any line follows the one before it
        let alone: Vec<_> = (1..many).filter(|i| !links.iter().any(|e| e.0 == *i || e.1 == *i)).map(|i| (i - 1, i, String::new())).collect();
        links.extend(alone);
    }
    ask_once(&mut nodes, &mut links);
    many = nodes.len();
    let named = links.iter().any(|e| !e.2.is_empty());
    let (right, size) = (say(chart.get("way").unwrap_or(&json!("down"))).starts_with('r'), 16.0);
    let kind = |n: &Value| n.get("shape").and_then(|s| shape(&say(s).to_lowercase()));
    let mut boxes = vec![]; // (width, height), rows, is it a diamond
    for n in &nodes {
        let diamond = kind(n) == Some("diamond");
        let rows = lines(&n.get("text").map(say).unwrap_or_default(), if diamond { 13 } else { 20 });
        let (w, h) = (most(rows.iter().map(|r| width(r, size))) * roomy, rows.len() as f64 * size * LINE * roomy);
        // a diamond holds words of half its size
        boxes.push((if diamond { ((w * 2.0 + 30.0).max(130.0), (h * 2.0 + 28.0).max(74.0)) } else { ((w + 36.0).max(96.0), (h + 26.0).max(50.0)) }, rows, diamond));
    }
    if let Some(order) = ring(many, &links) { return Ok(resize(&round(&order, &nodes, &boxes, &links), k, 0.0, 0.0)) }
    // rows: as far from the start as the longest way there, leaving out links that go back
    let (mut level, mut state, mut back) = (vec![0usize; many], vec![0u8; many], HashSet::new());
    fn visit(i: usize, links: &[(usize, usize, String)], state: &mut [u8], back: &mut HashSet<usize>) {
        state[i] = 1;
        for (n, (a, b, _)) in links.iter().enumerate() {
            if *a == i {
                if state[*b] == 1 {
                    back.insert(n);
                } else if state[*b] == 0 {
                    visit(*b, links, state, back);
                }
            }
        }
        state[i] = 2;
    }
    for i in 0..many {
        if state[i] == 0 {
            visit(i, &links, &mut state, &mut back);
        }
    }
    for _ in 0..many {
        for (n, (a, b, _)) in links.iter().enumerate() {
            if !back.contains(&n) {
                level[*b] = level[*b].max(level[*a] + 1);
            }
        }
    }
    let mut rank: Vec<Vec<usize>> = (0..=level.iter().copied().max().unwrap_or(0)).map(|n| (0..many).filter(|i| level[*i] == n).collect()).collect();
    for _ in 0..4 {
        // beside what they are linked to, so that lines cross less
        for n in 1..rank.len() {
            let mut spot = vec![0.0; many];
            for r in &rank {
                for (p, i) in r.iter().enumerate() {
                    spot[*i] = if r.len() > 1 { p as f64 / (r.len() - 1) as f64 } else { 0.5 };
                }
            }
            let near = |i: &usize| {
                let v: Vec<f64> = links.iter().filter(|(a, b, _)| b == i && level[*a] < n).map(|e| spot[e.0]).collect();
                if v.is_empty() { spot[*i] } else { sum(v.iter().copied()) / v.len() as f64 }
            };
            rank[n].sort_by(|a, b| near(a).total_cmp(&near(b)));
        }
    }
    let (along, across) = if right { (0, 1) } else { (1, 0) };
    let mut gap = if named { 74.0 } else { 54.0 } * if tight { 0.72 } else { 1.0 };
    if right && named {
        gap = f64::max(gap, most(links.iter().map(|e| width(&e.2, 13.0))) + 44.0);
    }
    let beside = if named && !right { 62.0 } else { 40.0 };
    let (mut at, mut pos) = (0.0, vec![None::<Spot>; many]);
    for row in &rank {
        let deep = most(row.iter().map(|i| of(boxes[*i].0, along)));
        let whole = sum(row.iter().map(|i| of(boxes[*i].0, across))) + beside * (row.len() as f64 - 1.0);
        let mut above = vec![];
        for i in row {
            for (n, (a, b, _)) in links.iter().enumerate() {
                if let (true, Some(p)) = (b == i && !back.contains(&n), pos[*a]) {
                    above.push(of(p, across) + of(boxes[*a].0, across) / 2.0);
                }
            }
        }
        let mut c = if above.is_empty() { 0.0 } else { sum(above.iter().copied()) / above.len() as f64 } - whole / 2.0; // under what leads to them
        for i in row {
            let a = at + (deep - of(boxes[*i].0, along)) / 2.0;
            pos[*i] = Some(if right { (a, c) } else { (c, a) });
            c += of(boxes[*i].0, across) + beside;
        }
        at += deep + gap;
    }
    let mut out: Vec<Item> = boxes.iter().enumerate().map(|(i, ((w, h), rows, d))| {
        let (x, y) = pos[i].unwrap_or_default();
        Item { t: if *d { "diamond" } else { kind(&nodes[i]).unwrap_or("rect") }, area: Some((x, y, x + w, y + h)), text: Some(rows.join("\n")), color: get(&nodes[i], "color").clone(), fill: get(&nodes[i], "fill").clone(), size, node: Some(i), ..Default::default() }
    }).collect();
    let places: Vec<Area> = out.iter().filter_map(|o| o.area).collect();
    let mut sides = [least(places.iter().map(|b| side(*b, across))), most(places.iter().map(|b| side(*b, 2 + across)))];
    for (n, (a, b, text)) in links.iter().enumerate() {
        let (a, b) = (*a, *b);
        if a == b {
            continue;
        }
        let (p, q) = (places[a], places[b]);
        let (u, v) = (of(middle(p), across), of(middle(q), across));
        let in_the_way = |i: usize| i != a && i != b && side(places[i], across) < u.max(v) + 10.0 && side(places[i], 2 + across) > u.min(v) - 10.0;
        let (pts, seg): (Vec<Spot>, usize) = if back.contains(&n) || level[b] > level[a] + 1 && rank[level[a] + 1..level[b]].iter().flatten().any(|i| in_the_way(*i)) {
            // around the outside, on the side where both boxes are the last of their row; otherwise through the gap between the rows
            let ends = [a, b].map(|i| { let r = &rank[level[i]]; [r[0] == i, r[r.len() - 1] == i] });
            let many = |s: usize| ends.iter().filter(|e| e[s]).count();
            let s = (many(1) >= many(0)) as usize;
            sides[s] += if s == 1 { 34.0 } else { -34.0 };
            let (far, w, edge, lane) = (sides[s], if s == 1 { 1.0 } else { -1.0 }, if s == 1 { 2 + across } else { across }, gap * 0.3);
            let mut pts = if ends[0][s] { vec![(side(p, edge), of(middle(p), along)), (far, of(middle(p), along))] } else { vec![(u, side(p, 2 + along) + 3.0), (u, side(p, 2 + along) + lane), (far, side(p, 2 + along) + lane)] };
            let seg = pts.len() - 1;
            if ends[1][s] {
                pts.extend([(far, of(middle(q), along)), (side(q, edge) + 5.0 * w, of(middle(q), along))]);
            } else {
                pts.extend([(far, side(q, along) - lane), (v, side(q, along) - lane), (v, side(q, along) - 5.0)]);
            }
            (pts, seg)
        } else if level[b] == level[a] {
            let s = v > u;
            (vec![(if s { side(p, 2 + across) + 3.0 } else { side(p, across) - 3.0 }, of(middle(p), along)), (if s { side(q, across) - 5.0 } else { side(q, 2 + across) + 5.0 }, of(middle(q), along))], 0)
        } else if level[b] > level[a] {
            (vec![(u, side(p, 2 + along) + 3.0), (v, side(q, along) - 5.0)], 0)
        } else {
            (vec![(u, side(p, along) - 3.0), (v, side(q, 2 + along) + 5.0)], 0)
        };
        let points: Vec<Spot> = if right { pts.iter().map(|p| (p.1, p.0)).collect() } else { pts };
        out.push(Item { t: "arrow", bent: points.len() > 2, points, text: Some(text.clone()).filter(|t| !t.is_empty()), size: 13.0, link: Some((a, b)), seg, ..Default::default() });
    }
    Ok(resize(&out, k, 0.0, 0.0))
}

/// The nodes in their order when the links lead once around through all of them, as in plan, build, test and back to plan.
fn ring(many: usize, links: &[(usize, usize, String)]) -> Option<Vec<usize>> {
    if many < 3 || links.len() != many { return None }
    let mut out = vec![0];
    while out.len() < many {
        let mut next = links.iter().filter(|e| e.0 == out[out.len() - 1]);
        let (Some(e), None) = (next.next(), next.next()) else { return None };
        if out.contains(&e.1) { return None }
        out.push(e.1);
    }
    links.iter().any(|e| (e.0, e.1) == (out[many - 1], 0)).then_some(out)
}
/// A question is one diamond. Models like to write it in a box first and then once more, shorter, in the diamond after it.
fn ask_once(nodes: &mut Vec<Value>, links: &mut Vec<(usize, usize, String)>) {
    let text = |n: &Value| n.get("text").map(say).unwrap_or_default();
    let words = |n: &Value| text(n).to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(str::to_string).collect::<Vec<_>>();
    let diamond = |n: &Value| n.get("shape").is_some_and(|s| shape(&say(s).to_lowercase()) == Some("diamond"));
    for a in (0..nodes.len()).rev() {
        let mut from = links.iter().filter(|l| l.0 == a);
        let (Some(only), None) = (from.next(), from.next()) else { continue };
        let b = only.1;
        let short = words(&nodes[b]);
        if a == b || diamond(&nodes[a]) || !diamond(&nodes[b]) || !text(&nodes[a]).trim().ends_with('?') || links.iter().any(|l| l.1 == b && l.0 != a) || !short.iter().all(|w| words(&nodes[a]).contains(w)) { continue }
        nodes[b]["text"] = json!(text(&nodes[a]));
        links.retain(|l| l.0 != a);
        for l in links.iter_mut() {
            if l.1 == a { l.1 = b }
            for i in [&mut l.0, &mut l.1] { if *i > a { *i -= 1 } }
        }
        nodes.remove(a);
    }
    for (i, n) in nodes.iter_mut().enumerate() {
        let plain = n.get("shape").is_none_or(|s| !truthy(s));
        if plain && text(n).trim().ends_with('?') && links.iter().filter(|l| l.0 == i).count() > 1 { n["shape"] = json!("diamond") }
    }
}
/// Boxes on a circle, the first at the top, and arrows from each to the next.
fn round(order: &[usize], nodes: &[Value], boxes: &[(Spot, Vec<String>, bool)], links: &[(usize, usize, String)]) -> Vec<Item> {
    let half = (std::f64::consts::PI / order.len() as f64).sin() * 2.0;
    let (wide, high) = (most(boxes.iter().map(|b| b.0.0)), most(boxes.iter().map(|b| b.0.1)));
    let rx = (wide + 70.0) / half;
    let ry = ((high + 70.0) / half).max(rx * 0.7);
    let place = |i: usize| { let a = order.iter().position(|n| *n == i).unwrap_or(0) as f64 / order.len() as f64 * TAU; (rx * a.sin(), -ry * a.cos()) };
    let mut out: Vec<Item> = boxes.iter().enumerate().map(|(i, ((w, h), rows, d))| {
        let (x, y) = place(i);
        let kind = nodes[i].get("shape").and_then(|s| shape(&say(s).to_lowercase()));
        Item { t: if *d { "diamond" } else { kind.unwrap_or("rect") }, area: Some((x - w / 2.0, y - h / 2.0, x + w / 2.0, y + h / 2.0)), text: Some(rows.join("\n")), color: get(&nodes[i], "color").clone(), fill: get(&nodes[i], "fill").clone(), size: 16.0, node: Some(i), ..Default::default() }
    }).collect();
    for (a, b, text) in links {
        let (p, q) = (place(*a), place(*b));
        // where the line between the two middles leaves the first box and enters the second
        let edge = |i: usize, (dx, dy): Spot, gap: f64| { let (w, h) = boxes[i].0; (w / 2.0 / dx.abs().max(1e-9)).min(h / 2.0 / dy.abs().max(1e-9)) + gap / dx.hypot(dy) };
        let d = (q.0 - p.0, q.1 - p.1);
        let (s, e) = (edge(*a, d, 3.0), 1.0 - edge(*b, d, 5.0));
        out.push(Item { t: "arrow", points: vec![(p.0 + d.0 * s, p.1 + d.1 * s), (p.0 + d.0 * e, p.1 + d.1 * e)], text: Some(text.clone()).filter(|t| !t.is_empty()), size: 13.0, link: Some((*a, *b)), ..Default::default() });
    }
    out
}

/// The area all of it takes.
pub fn bounds(items: &[Item]) -> Area {
    let (mut l, mut t, mut r, mut b) = (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
    for (x, y) in items.iter().flat_map(|o| o.area.map_or_else(|| o.points.clone(), |a| vec![(a.0, a.1), (a.2, a.3)])) {
        (l, t, r, b) = (l.min(x), t.min(y), r.max(x), b.max(y));
    }
    (l, t, r, b)
}

/// Every place times k, then moved.
pub fn resize(items: &[Item], k: f64, dx: f64, dy: f64) -> Vec<Item> {
    let f = |x: f64, y: f64| (x * k + dx, y * k + dy);
    items.iter().map(|o| {
        let area = o.area.map(|a| { let (p, q) = (f(a.0, a.1), f(a.2, a.3)); (p.0, p.1, q.0, q.1) });
        Item { size: o.size * k, area, points: o.points.iter().map(|p| f(p.0, p.1)).collect(), ..o.clone() }
    }).collect()
}

/// In the middle of an area, smaller if it has to be.
pub fn fit(items: &[Item], area: Area, most: f64) -> Vec<Item> {
    let (l, t, r, b) = bounds(items);
    let k = most.min((area.2 - area.0) / (r - l).max(1.0)).min((area.3 - area.1) / (b - t).max(1.0));
    resize(items, k, (area.0 + area.2) / 2.0 - (l + r) / 2.0 * k, (area.1 + area.3) / 2.0 - (t + b) / 2.0 * k)
}

/// The outline of a shape as points.
pub fn corners(o: &Item) -> Vec<Spot> {
    let Some((l, t, r, b)) = o.area else { return o.points.clone() };
    let (x, y) = ((l + r) / 2.0, (t + b) / 2.0);
    match o.t {
        "diamond" => vec![(x, t), (r, y), (x, b), (l, y), (x, t)],
        "triangle" => vec![(x, t), (r, b), (l, b), (x, t)],
        "ellipse" => (0..41).map(|a| { let a = a as f64 / 40.0 * TAU; (x + a.cos() * (r - l) / 2.0, y + a.sin() * (b - t) / 2.0) }).collect(),
        _ => vec![(l, t), (r, t), (r, b), (l, b), (l, t)],
    }
}

/// The drawing as ink for the glass. card: boxes are filled dark, so a flowchart can be read over anything.
pub fn marks(items: &[Item], k: f64, card: bool) -> Vec<Mark> {
    let mut out = vec![];
    let name = |v: &Value| truthy(v).then(|| say(v));
    for o in items {
        let solid = card && matches!(o.t, "rect" | "ellipse" | "diamond" | "triangle");
        let filled = !solid && truthy(&o.fill);
        let style = Mark { color: name(&o.color), wide: Some(2.6), paper: solid, fill: filled.then_some(0.3), within: o.fill.as_str().filter(|_| filled).map(Into::into), ..Default::default() };
        match o.t {
            "rect" | "ellipse" => out.push(Mark { shape: o.t.into(), area: o.area, ..style }),
            "diamond" | "triangle" => { let mut points = corners(o); points.pop(); out.push(Mark { shape: "polygon".into(), points, ..style }) }
            "text" => {}
            t => out.push(Mark { shape: t.into(), points: corners(o), corners: o.bent, wide: Some(if t != "path" { 2.6 } else { 3.2 }), ..style }),
        }
        let Some(text) = o.text.clone().filter(|t| !t.is_empty()) else { continue };
        let says = Mark { shape: "text".into(), text: Some(text), size: Some(o.size / k), ..Default::default() };
        if o.area.is_some() {
            out.push(Mark { plain: true, area: o.area, color: if solid { Some("#f8f2ec".into()) } else { name(&o.color) }, halo: !solid, left: o.t == "text", ..says });
        } else {
            let (p, n) = (&o.points, o.points.len());
            let (a, b) = if o.bent { (p[o.seg], p[o.seg + 1]) } else if n > 2 { (p[n / 2 - 1], p[n / 2]) } else { (p[0], p[n - 1]) };
            let (x, y) = ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0);
            out.push(Mark { area: Some((x - 1.0, y - 1.0, x + 1.0, y + 1.0)), ..says });
        }
    }
    out
}

// --- whiteboards ----------------------------------------------------------------
pub type Table = [(&'static str, &'static str); 10];
pub const INK: Table = [("red", "#e03131"), ("orange", "#e8590c"), ("yellow", "#f08c00"), ("green", "#2f9e44"), ("blue", "#1971c2"), ("purple", "#6741d9"), ("pink", "#c2255c"), ("white", "#ffffff"), ("black", "#1e1e1e"), ("gray", "#868e96")];
pub const WASH: Table = [("red", "#ffc9c9"), ("orange", "#ffd8a8"), ("yellow", "#ffec99"), ("green", "#b2f2bb"), ("blue", "#a5d8ff"), ("purple", "#d0bfff"), ("pink", "#fcc2d7"), ("white", "#ffffff"), ("black", "#ced4da"), ("gray", "#e9ecef")];
/// The table's color for a name, in any case of letters.
pub fn color(table: &Table, name: &str) -> Option<&'static str> {
    table.iter().find(|c| c.0 == name.to_lowercase()).map(|c| c.1)
}

/// The drawing as Excalidraw's own elements, which tldraw reads too. k: units on the whiteboard for each screen pixel.
/// tldraw knows four sizes of text, and arrows without corners.
pub fn excalidraw(items: &[Item], k: f64, dice: Option<&mut Random>, tldraw: bool) -> Vec<Value> {
    let mut plain = vec![];
    for o in items {
        if !tldraw {
            plain.push(o.clone());
            continue;
        }
        let near = |a: &f64, b: &f64| (a - o.size * k).abs().total_cmp(&(b - o.size * k).abs());
        let o = Item { size: [16.0, 20.0, 28.0, 36.0].into_iter().min_by(near).unwrap_or(20.0) / k, ..o.clone() };
        if !o.bent {
            plain.push(o);
            continue;
        }
        let n = o.points.len();
        for i in 0..n - 2 {
            plain.push(Item { t: "line", points: o.points[i..i + 2].to_vec(), text: o.text.clone().filter(|_| i == o.seg), link: None, bent: false, ..o.clone() });
        }
        plain.push(Item { points: o.points[n - 2..].to_vec(), text: None, link: None, bent: false, ..o });
    }
    let mut own = dice.is_none().then(Random::any);
    let dice = dice.or(own.as_mut()).expect("one of the two");
    let paint = |c: &Value, table, other: &str| if truthy(c) { let c = say(c); color(table, &c).map(String::from).unwrap_or_else(|| if c.starts_with('#') { c } else { other.into() }) } else { other.into() };
    let mut base = |t: &str, (x, y, w, h): Area, o: &Item, fill: &Value| {
        let id: String = (0..18).map(|_| b"abcdefghijklmnopqrstuvwxyz0123456789"[dice.below(36) as usize] as char).collect();
        let behind = if fill.is_string() { fill } else if truthy(fill) { &o.color } else { &NONE };
        let (seed, nonce) = (1 + dice.below((1 << 31) - 1), 1 + dice.below((1 << 31) - 1));
        json!({"id": id, "type": t, "x": x, "y": y, "width": w, "height": h, "angle": 0, "strokeColor": paint(&o.color, &INK, "#1e1e1e"), "backgroundColor": paint(behind, &WASH, "transparent"),
            "fillStyle": "solid", "strokeWidth": 2, "strokeStyle": "solid", "roughness": 1, "opacity": 100, "groupIds": [], "frameId": null, "roundness": null, "seed": seed, "version": 1, "versionNonce": nonce, "isDeleted": false, "boundElements": [], "updated": 1, "link": null, "locked": false})
    };
    let words = |base: &mut dyn FnMut(&str, Area, &Item, &Value) -> Value, o: &Item, text: &str, (x, y): Spot, inside: Option<&Value>| {
        let size = if tldraw { json!(py::round(o.size * k).max(6)) } else { let s = round1(o.size * k); if s > 6.0 { json!(s) } else { json!(6) } };
        let high = size.as_f64().unwrap_or(6.0);
        let (w, h) = (most(text.split('\n').map(|r| width(r, high))) * 1.06, high * LINE * text.split('\n').count() as f64);
        let mid = inside.is_some();
        let mut e = base("text", (x - if mid { w / 2.0 } else { 0.0 }, y - if mid { h / 2.0 } else { 0.0 }, w, h), o, &NONE);
        extend(&mut e, json!({"text": text, "originalText": text, "fontSize": size, "fontFamily": 5, "textAlign": if mid { "center" } else { "left" }, "verticalAlign": if mid { "middle" } else { "top" }, "containerId": inside, "lineHeight": LINE, "autoResize": true}));
        e
    };
    let mut out: Vec<Value> = vec![];
    let mut ids = HashMap::new(); // node: where its element is in out
    for o in &plain {
        let area = o.area.unwrap_or_default();
        let text = o.text.as_deref().unwrap_or("");
        if o.t == "text" {
            let e = words(&mut base, o, text, (area.0 * k, area.1 * k), None);
            out.push(e);
            continue;
        }
        let (mut e, mid);
        if o.area.is_some() && o.t != "triangle" {
            let (l, t, r, b) = (area.0 * k, area.1 * k, area.2 * k, area.3 * k);
            e = base(if o.t == "rect" { "rectangle" } else { o.t }, (l, t, r - l, b - t), o, &o.fill);
            e["roundness"] = match o.t { "rect" => json!({"type": 3}), "diamond" => json!({"type": 2}), _ => Value::Null };
            if let Some(n) = o.node {
                ids.insert(n, out.len());
            }
            mid = ((l + r) / 2.0, (t + b) / 2.0);
        } else {
            let pts: Vec<Spot> = corners(o).iter().map(|p| (p.0 * k, p.1 * k)).collect();
            let (a, z) = (pts[0], pts[pts.len() - 1]);
            let (xs, ys) = (|| pts.iter().map(|p| p.0), || pts.iter().map(|p| p.1));
            e = base(match o.t { "path" => "freedraw", "arrow" => "arrow", _ => "line" }, (a.0, a.1, most(xs()) - least(xs()), most(ys()) - least(ys())), o, &o.fill);
            e["points"] = pts.iter().map(|p| json!([p.0 - a.0, p.1 - a.1])).collect();
            if o.t == "path" {
                extend(&mut e, json!({"pressures": [], "simulatePressure": true, "lastCommittedPoint": null}));
            } else {
                extend(&mut e, json!({"startBinding": null, "endBinding": null, "startArrowhead": null, "endArrowhead": if o.t == "arrow" { Some("arrow") } else { None }, "lastCommittedPoint": null}));
                if o.t == "arrow" && !o.bent && pts.len() > 2 {
                    e["roundness"] = json!({"type": 2});
                }
            }
            if let Some((a, b)) = o.link.and_then(|(a, b)| Some((*ids.get(&a)?, *ids.get(&b)?))) {
                for (end, n) in [("startBinding", a), ("endBinding", b)] {
                    e[end] = json!({"elementId": out[n]["id"], "focus": 0, "gap": 4});
                    push(&mut out[n]["boundElements"], json!({"id": e["id"], "type": "arrow"}));
                }
            }
            mid = ((a.0 + z.0) / 2.0, (a.1 + z.1) / 2.0);
        }
        if text.is_empty() {
            out.push(e);
            continue;
        }
        let s = words(&mut base, o, text, mid, Some(&e["id"]));
        push(&mut e["boundElements"], json!({"id": s["id"], "type": "text"}));
        out.extend([e, s]);
    }
    out
}
fn extend(e: &mut Value, more: Value) {
    if let (Some(e), Value::Object(more)) = (e.as_object_mut(), more) {
        e.extend(more);
    }
}
fn push(to: &mut Value, v: Value) {
    if let Some(a) = to.as_array_mut() {
        a.push(v);
    }
}

// --- answers with a picture -----------------------------------------------------
/// What the model wants to show, checked and shortened: {"title", "text", "view"}, and "views" when several pictures follow each other.
pub fn card(a: &Value) -> Result<Value> {
    let blank = json!("");
    let (title, text) = (short(or(get(a, "title"), &blank), 80), short(or(get(a, "text"), &blank), 400));
    // models also put the list where the one picture belongs
    let many = [get(a, "views"), get(a, "view")].into_iter().find(|v| v.is_array());
    let views: Vec<Value> = match many {
        Some(v) => {
            // one of several without a drawing is left out, because the words say it too
            let all: Vec<Result<Value>> = first(list(v), 6).iter().map(view).collect();
            let some = all.iter().any(|v| v.as_ref().is_ok_and(|v| !v.is_null()));
            let icon = |i: usize| list(v).get(i).is_some_and(|v| v["kind"] == "icon");
            all.into_iter().enumerate().filter(|(i, v)| !(some && v.is_err() && icon(*i))).map(|(_, v)| v).collect::<Result<Vec<_>>>()?.into_iter().filter(|v| !v.is_null()).collect()
        }
        None => vec![view(get(a, "view"))?],
    };
    let one = views.iter().rev().find(|v| v["kind"] != "icon").or(views.last()).cloned().unwrap_or(Value::Null);
    if one.is_null() && text.is_empty() {
        return failed("show needs a text or a view");
    }
    let mut out = json!({"title": title, "text": text, "view": one});
    if views.len() > 1 { out["views"] = json!(views) }
    Ok(out)
}
/// A table of names and one number each says more as bars. Anything else stays the table it is.
fn counted(v: &Value) -> Option<Value> {
    if get(v, "keep") == &json!(true) { return None }
    let rows = list(get(v, "rows"));
    if !(2..=8).contains(&rows.len()) || rows.iter().any(|r| list(r).len() != 2) { return None }
    let mut unit: Option<String> = None;
    let mut items = vec![];
    for r in rows {
        let said = say(r.get(1)?);
        let from = said.find(|c: char| c.is_ascii_digit())?;
        let to = said.rfind(|c: char| c.is_ascii_digit())? + 1;
        // "9:00" and "3 to 5" are no single number, and "1.250,50" can be read two ways
        let digits = said[from..to].replace(',', "");
        if said[from..to].contains(',') && !said[from..to].split(',').skip(1).all(|p| p.split('.').next().is_some_and(|p| p.len() == 3)) { return None }
        let n: f64 = digits.parse().ok()?;
        let (before, after) = (said[..from].trim(), said[to..].trim());
        let less = before.starts_with(['-', '\u{2212}']);
        let before = before.trim_start_matches(['-', '+', '\u{2212}']).trim();
        let of = match (before.is_empty(), after.is_empty()) { (true, _) => after, (false, true) if ["$", "€", "£", "¥"].contains(&before) => before, _ => return None };
        if of.chars().count() > 8 || unit.as_deref().is_some_and(|u| u != of) { return None }
        unit = Some(of.into());
        items.push(json!([r.get(0)?, if less { -n } else { n }]));
    }
    Some(json!({"kind": "bars", "items": items, "unit": unit?}))
}
fn short(s: &Value, n: usize) -> String { py::head(&split(&say(s)).collect::<Vec<_>>().join(" "), n).to_string() }
/// What kind of picture is asked for, however it is written.
pub fn kind_of(v: &Value) -> String { say(or(get(v, "kind"), &json!(""))).trim().to_lowercase() }
/// The same for what a model sent as it stands: a file on this PC is never shown because a model named it.
pub fn asked_card(a: &Value) -> Result<Value> {
    let mut a = a.clone();
    for k in ["view", "views"] {
        match a.get_mut(k) { Some(Value::Array(all)) => all.iter_mut().for_each(no_file), Some(one) => no_file(one), None => {} }
    }
    card(&a)
}
fn no_file(v: &mut Value) { if let Some(o) = v.as_object_mut() { o.remove("path"); } }
/// One picture. Each kind keeps only what it is drawn from.
fn view(v: &Value) -> Result<Value> {
    let blank = json!("");
    let mut kind = kind_of(v);
    // "pie", "column" and the like, with numbers in them
    if !["bars", "line", "days", "number", "score", "photo", "steps", "table", "clock", "part", "map", "flow", "icon", ""].contains(&&*kind) && get(v, "items").is_array() { kind = "bars".into() }
    if kind == "table" && let Some(bars) = counted(v) { return view(&bars) }
    Ok(match kind.as_str() {
        "" => Value::Null,
        "bars" | "line" => {
            let mut items = vec![];
            for i in first(list(or(get(v, "items"), get(v, "points"))), if kind == "line" { 24 } else { 8 }) {
                let mut one = json!([short(i.get(0).unwrap_or(&NONE), 40), number(i.get(1).unwrap_or(&NONE), "a value")?]);
                // the sky over that hour
                if kind == "line" && let Some(sky) = i.get(2).and_then(Value::as_str).filter(|s| icons::find(s).is_some()) { push(&mut one, json!(short(&json!(sky), 40))) }
                items.push(one);
            }
            if items.len() < if kind == "line" { 2 } else { 1 } {
                return failed(format!("{kind} needs items as [name, number]"));
            }
            let mut out = json!({"kind": kind, "items": items, "unit": short(or(get(v, "unit"), &blank), 12)});
            if kind == "bars" && !get(v, "mark").is_null() { out["mark"] = get(v, "mark").clone() }
            out
        }
        "days" => {
            let mut items = vec![];
            for i in first(list(get(v, "items")), 10) {
                let mut one = json!([short(i.get(0).unwrap_or(&NONE), 20), number(i.get(1).unwrap_or(&NONE), "a lowest value")?, number(i.get(2).unwrap_or(&NONE), "a highest value")?]);
                if let Some(sky) = i.get(3).and_then(Value::as_str).filter(|s| icons::find(s).is_some()) { push(&mut one, json!(short(&json!(sky), 40))) }
                items.push(one);
            }
            if items.is_empty() { return failed("days needs items as [name, lowest, highest, sky]") }
            let mut out = json!({"kind": kind, "items": items, "unit": short(or(get(v, "unit"), &blank), 12)});
            if !get(v, "mark").is_null() { out["mark"] = get(v, "mark").clone() }
            out
        }
        "number" => {
            // "1.101.0" and "3 days" are written as large, and only do not run up
            let value = number(get(v, "value"), "value").map(|n| json!(n)).or_else(|e| { let s = short(get(v, "value"), 14); if s.is_empty() || !s.contains(|c: char| c.is_ascii_digit()) { Err(e) } else { Ok(json!(s)) } })?;
            // "people" belongs in the line below the number, not cut off beside it
            let (mut unit, mut note) = (short(or(get(v, "unit"), &blank), 40), short(or(get(v, "note"), &blank), 90));
            if unit.chars().count() > 6 { if !note.to_lowercase().contains(&unit.to_lowercase()) { note = short(&json!(format!("{unit}, {note}").trim_end_matches([',', ' '])), 90) } unit.clear() }
            let mut out = json!({"kind": kind, "value": value, "unit": unit, "note": note});
            if !get(v, "change").is_null() { out["change"] = json!(number(get(v, "change"), "change")?) }
            if !get(v, "change_unit").is_null() { out["change_unit"] = json!(short(get(v, "change_unit"), 12)) }
            out
        }
        "score" => {
            let mut sides = vec![];
            for i in first(list(or(get(v, "sides"), get(v, "items"))), 2) { sides.push(json!([short(i.get(0).unwrap_or(&NONE), 24), number(i.get(1).unwrap_or(&NONE), "a score")?])) }
            if sides.len() < 2 { return failed("score needs sides as [[name, number], [name, number]]") }
            json!({"kind": kind, "sides": sides, "unit": short(or(get(v, "unit"), &blank), 12), "note": short(or(get(v, "note"), &blank), 90)})
        }
        // the picture itself was fetched before: only a file of Dive's own gets here
        "photo" => {
            let path = say(or(get(v, "path"), &blank));
            if path.is_empty() { return failed("a photo needs a url") }
            json!({"kind": kind, "path": path, "name": short(or(get(v, "name"), &blank), 60)})
        }
        "table" => {
            let rows: Vec<Vec<String>> = first(list(get(v, "rows")), 8).iter().map(|r| first(list(r), 4).iter().map(|c| short(c, 60)).collect()).collect();
            if rows.is_empty() {
                return failed("a table needs rows");
            }
            json!({"kind": kind, "columns": first(list(get(v, "columns")), 4).iter().map(|c| short(c, 30)).collect::<Vec<_>>(), "rows": rows})
        }
        "steps" => {
            let items: Vec<String> = first(list(get(v, "items")), 8).iter().map(|i| short(i, 160)).collect();
            if items.is_empty() {
                return failed("steps needs items");
            }
            json!({"kind": kind, "items": items})
        }
        "clock" => {
            let at = |k: &str| crate::picture::minutes(get(v, k)).filter(|m| (0.0..=2880.0).contains(m));
            let Some(to) = at("to").or(at("at")).or(at("time")) else { return failed("a clock needs a time in to, such as \"14:45\"") };
            let mut out = json!({"kind": kind, "to": to});
            if let Some(from) = at("from") { out["from"] = json!(from) }
            out
        }
        "part" => {
            let mut out = json!({"kind": kind, "value": number(get(v, "value"), "value")?});
            if !get(v, "of").is_null() { out["of"] = json!(number(get(v, "of"), "of")?) }
            if !get(v, "unit").is_null() { out["unit"] = json!(short(get(v, "unit"), 12)) }
            out
        }
        "map" => {
            let mut stops = vec![];
            for s in first(list(get(v, "stops")), 12) {
                let at = |i: usize, most: f64| number(s.get(i).unwrap_or(&NONE), "a place").and_then(|n| if n.abs() <= most { Ok(n) } else { failed("a stop is [name, latitude, longitude]") });
                stops.push(json!([short(s.get(0).unwrap_or(&NONE), 40), at(1, 90.0)?, at(2, 180.0)?, short(s.get(3).filter(|n| !n.is_null()).unwrap_or(&blank), 24)]));
            }
            if stops.is_empty() { return failed("map needs stops as [name, latitude, longitude]") }
            let way: Vec<&Value> = first(list(get(v, "way")), 200).iter().filter(|p| p.get(0).is_some_and(Value::is_number) && p.get(1).is_some_and(Value::is_number)).collect();
            json!({"kind": kind, "stops": stops, "way": way})
        }
        "flow" => {
            let items = flow(v, 1.0, 1.0, true)?;
            let (l, t, r, b) = bounds(&items);
            // the words beside a line that goes around the outside need room too
            let beside: Vec<(f64, f64)> = items.iter().filter(|o| o.bent).filter_map(|o| Some(((o.points[o.seg].0 + o.points[o.seg + 1].0) / 2.0, o.text.as_ref()?.chars().count() as f64 * 3.6))).collect();
            let (l, r) = (l.min(least(beside.iter().map(|(x, w)| x - w - 4.0))), r.max(most(beside.iter().map(|(x, w)| x + w + 4.0))));
            let items: Vec<Value> = resize(&items, 1.0, 8.0 - l, 8.0 - t).iter().map(|o| {
                let mut e = json!({"t": o.t, "text": o.text, "seg": o.seg});
                match o.area {
                    Some(a) => e["box"] = json!([a.0, a.1, a.2, a.3].map(round1)),
                    None => e["points"] = o.points.iter().map(|p| json!([round1(p.0), round1(p.1)])).collect(),
                }
                e
            }).collect();
            json!({"kind": kind, "w": py::round(r - l + 16.0), "h": py::round(b - t + 16.0), "items": items})
        }
        // "sun" is as clear as an icon with that name
        _ => {
            let name = if kind == "icon" { short(or(get(v, "name"), &blank), 40) } else { kind.clone() };
            let paths: Vec<String> = first(list(get(v, "paths")), 24).iter().map(|p| py::head(&say(p), 600).to_string()).collect();
            if paths.is_empty() && icons::find(&name).is_none() {
                return failed(if kind == "icon" { format!("there is no icon for {}. Take a plainer word, or give its lines in paths", py::repr(&name)) } else { "kind is icon, number, score, days, bars, line, part, clock, map, photo, steps, flow or table".into() });
            }
            if !paths.is_empty() && icons::own(&paths.iter().map(String::as_str).collect::<Vec<_>>()).iter().all(|l| l.len() < 2) {
                return failed("paths needs SVG paths such as \"M4 20 L12 4 L20 20 Z\", on a square of 24");
            }
            let mut out = json!({"kind": "icon", "name": name});
            if !paths.is_empty() { out["paths"] = json!(paths) }
            out
        }
    })
}
