//! Draws with the tools of a drawing app: a shape is a click on its tool and a drag, as a person would do it.
//! Excalidraw and tldraw take whole drawings at once, see sketch.rs. This is for all the others, on the screen and in the browser of the jobs.
use std::collections::HashMap;

use dive_types::{Element, Result, failed};

use crate::sketch::{self, Item};

type Spot = (f64, f64);
type Box4 = (f64, f64, f64, f64);
/// Side of the squares in which free room is looked for, in pixels at 100 %.
const CELL: f64 = 20.0;

/// Where each tool is on the screen.
#[derive(Default)]
pub struct Tools {
    of: HashMap<&'static str, Spot>,
    colors: HashMap<String, Spot>,
    /// its button, and whether shapes are filled already
    fill: Option<(Spot, bool)>,
}
/// What a button is for, by its name: "Rectangle (R)", "Rectangle — R or 2" and "Rectangle tool" are the same.
fn tool(name: &str) -> Option<&'static str> {
    let low = name.to_lowercase();
    let bare = dive_types::re!(r"\s*(?:\(.*|[—–:|].*|- .*)$").replace(low.as_str(), "").into_owned();
    let bare = dive_types::re!(r"^(?:(?:draw|add|insert|new|a|an)\s+)+|\s+(?:tool|shape)$").replace(bare.as_str(), "").trim().to_string();
    Some(match bare.as_str() {
        "rectangle" | "square" | "box" | "rect" => "rect",
        "ellipse" | "oval" | "circle" => "ellipse",
        "diamond" | "rhombus" | "decision" => "diamond",
        "triangle" => "triangle",
        "arrow" | "connector" | "connection line" | "connector line" => "arrow",
        "line" | "straight line" => "line",
        "text" | "text box" | "textbox" => "text",
        "pen" | "pencil" | "brush" | "marker" | "freehand" | "free draw" | "freedraw" => "path",
        "select" | "selection" | "pointer" | "cursor" | "move" => "select",
        "fill" | "filled" | "solid fill" => "fill",
        _ => return None,
    })
}
fn color(name: &str) -> Option<String> {
    let low = name.trim().to_lowercase();
    let bare = dive_types::re!(r"^(?:stroke|line|colou?r|pen)[: ]+").replace(low.as_str(), "").into_owned();
    ["black", "red", "orange", "yellow", "green", "blue", "purple", "violet", "pink", "gray", "grey", "brown", "white", "teal"].contains(&bare.as_str()).then_some(bare)
}
impl Tools {
    /// The tools of the app in front, or None when it is no drawing app.
    pub fn of(all: &[Element]) -> Option<Tools> {
        let mut t = Tools::default();
        for e in all.iter().filter(|e| ["button", "radio", "checkbox", "tab", "item", "menuitem"].contains(&e.role.as_str()) && !e.state.contains("disabled")) {
            match tool(&e.name) {
                Some("fill") => t.fill = t.fill.or(Some((e.center(), e.state.contains("on")))),
                Some(kind) => { t.of.entry(kind).or_insert(e.center()); }
                None => if let Some(c) = color(&e.name) { t.colors.entry(c).or_insert(e.center()); },
            }
        }
        let has = |k: &str| t.of.contains_key(k);
        ((has("rect") || has("ellipse")) && (has("arrow") || has("line") || has("text") || has("path"))).then_some(t)
    }
}

/// The largest part of the page where nothing is yet, neither a control nor something drawn. `at`: the color of a pixel.
pub fn room(all: &[Element], at: impl Fn(f64, f64) -> Option<[u8; 3]>, page: Box4, k: f64) -> Box4 {
    let cell = CELL * k;
    let (cols, rows) = (((page.2 - page.0) / cell) as usize, ((page.3 - page.1) / cell) as usize);
    if cols < 4 || rows < 4 { return page }
    let whole = (page.2 - page.0) * (page.3 - page.1);
    let over: Vec<Box4> = all.iter().filter(|e| e.role != "document" && ((e.r - e.l) as f64 * (e.b - e.t) as f64) < whole * 0.5).map(|e: &Element| (e.l as f64, e.t as f64, e.r as f64, e.b as f64)).collect();
    // the color of the paper is the one that is there most
    let mut seen: HashMap<[u8; 3], usize> = HashMap::new();
    for row in 0..rows { for col in 0..cols { if let Some(c) = at(page.0 + (col as f64 + 0.5) * cell, page.1 + (row as f64 + 0.5) * cell) { *seen.entry(c).or_default() += 1 } } }
    let paper = seen.into_iter().max_by_key(|c| c.1).map(|c| c.0);
    let drawn = |l: f64, t: f64| {
        let Some(paper) = paper else { return false };
        let n = 10;
        let other = (0..n * n).filter(|i| at(l + ((i % n) as f64 + 0.5) * cell / n as f64, t + ((i / n) as f64 + 0.5) * cell / n as f64).is_some_and(|c| c.iter().zip(paper).any(|(a, b)| a.abs_diff(b) > 20))).count();
        other * 100 > 6 * n * n // the dots or lines of squared paper are fewer
    };
    let mut high = vec![0usize; cols];
    let (mut best, mut out) = (0, page);
    for row in 0..rows {
        for (col, h) in high.iter_mut().enumerate() {
            let (l, t) = (page.0 + col as f64 * cell, page.1 + row as f64 * cell);
            let taken = over.iter().any(|b| b.0 < l + cell && b.2 > l && b.1 < t + cell && b.3 > t) || drawn(l, t);
            *h = if taken { 0 } else { *h + 1 };
        }
        for col in 0..cols {
            let mut low = usize::MAX;
            for (end, h) in high.iter().enumerate().skip(col) {
                low = low.min(*h);
                if low == 0 { break }
                let size = low * (end + 1 - col);
                if size > best {
                    best = size;
                    out = (page.0 + col as f64 * cell, page.1 + (row + 1 - low) as f64 * cell, page.0 + (end + 1) as f64 * cell, page.1 + (row + 1) as f64 * cell);
                }
            }
        }
    }
    out
}

fn middle(b: Box4) -> Spot { ((b.0 + b.2) / 2.0, (b.1 + b.3) / 2.0) }
/// An end of a connection just inside the shape it belongs to, so that the app ties them together.
fn into_shape(p: Spot, shapes: &[Box4], k: f64) -> Spot {
    let far = 16.0 * k;
    let Some(b) = shapes.iter().filter(|b| b.0 - far < p.0 && p.0 < b.2 + far && b.1 - far < p.1 && p.1 < b.3 + far).min_by(|a, b| ((a.2 - a.0) * (a.3 - a.1)).total_cmp(&((b.2 - b.0) * (b.3 - b.1)))) else { return p };
    let inside = |v: f64, lo: f64, hi: f64| { let edge = (5.0 * k).min((hi - lo) / 3.0); v.clamp(lo + edge, hi - edge) };
    (inside(p.0, b.0, b.2), inside(p.1, b.1, b.3))
}

/// One thing the mouse or the keyboard does.
#[derive(Clone, Debug, PartialEq)]
pub enum Move {
    Click(Spot, u32),
    Drag(Vec<Spot>),
    Type(String),
    Pause(f64),
    /// A shape is done, a good place to stop
    Next,
}
/// How all of it is drawn with these tools, shapes before what joins them. An error names what there is no tool for.
pub fn plan(tools: &Tools, items: &[Item], free: Box4, k: f64) -> Result<Vec<Move>> {
    let mut out = vec![];
    let press = |out: &mut Vec<Move>, at: Spot| out.extend([Move::Click(at, 1), Move::Pause(0.03)]);
    let pick = |out: &mut Vec<Move>, kind: &str| tools.of.get(kind).map(|at| press(out, *at)).is_some();
    // three points instead of two: this is no dragging of a thing that has to be picked up first
    let pull = |a: Spot, b: Spot| Move::Drag(vec![a, ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0), b]);
    // a click beside everything ends the writing, in every app. Escape would do in most, and in some it throws the words away
    let all = sketch::bounds(items);
    let beside = [(free.0, free.1), (free.2, free.1), (free.0, free.3), (free.2, free.3)].map(|(x, y)| (x.clamp(free.0 + 9.0 * k, free.2 - 9.0 * k), y.clamp(free.1 + 9.0 * k, free.3 - 9.0 * k)))
        .into_iter().max_by(|a, b| { let far = |p: &Spot| (all.0 - p.0).max(p.0 - all.2).max(all.1 - p.1).max(p.1 - all.3); far(a).total_cmp(&far(b)) }).unwrap_or((free.0, free.1));
    let write = |out: &mut Vec<Move>, text: &str| { out.extend([Move::Pause(0.05), Move::Type(text.into()), Move::Pause(0.02)]); press(out, beside) };
    let shapes: Vec<Box4> = items.iter().filter(|o| o.t != "text").filter_map(|o| o.area).collect();
    let (mut now, mut filled) = (String::new(), tools.fill.is_some_and(|f| f.1));
    let first = filled;
    // most of these programs have one color for the outline and the inside. The inside is what one sees, so it counts when it is filled
    let paint = |o: &Item| [&o.fill, &o.color].iter().find_map(|w| w.as_str().map(str::to_lowercase).filter(|c| tools.colors.contains_key(c)));
    // words beside a line, clear of it, whether the program puts them around the place or after it
    let beside_line = |a: Spot, b: Spot, text: &str| {
        let m = ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0);
        if (a.0 - b.0).abs() > (a.1 - b.1).abs() { (m.0, m.1 - 14.0 * k) } else { (m.0 + (12.0 + text.chars().count() as f64 * 4.2) * k, m.1) }
    };
    let mut order: Vec<&Item> = items.iter().collect();
    order.sort_by_key(|o| o.link.is_some()); // the links of a diagram last. A picture keeps its order: what comes later lies on top
    for o in order {
        out.push(Move::Next);
        let want = paint(o).unwrap_or_else(|| if now.is_empty() || !tools.colors.contains_key("black") { now.clone() } else { "black".into() });
        let text = o.text.as_deref().map(|t| t.replace('\n', " ")).unwrap_or_default();
        // the shape just drawn is still selected, so its color goes to it and to all that follow
        let tint = |out: &mut Vec<Move>, now: &mut String| if want != *now && let Some(at) = tools.colors.get(&want) { press(out, *at); now.clone_from(&want) };
        let solid = o.area.is_some() && (o.fill == true || o.fill.as_str().is_some_and(|f| !f.is_empty() && f != "none" && f != "transparent"));
        match (o.t, o.area) {
            ("text", Some(b)) => {
                if !pick(&mut out, "text") { continue }
                press(&mut out, (b.0 + 4.0 * k, (b.1 + b.3) / 2.0));
                write(&mut out, &text);
                tint(&mut out, &mut now);
            }
            (kind, Some(b)) if tools.of.contains_key(kind) => {
                pick(&mut out, kind);
                out.extend([pull((b.0, b.1), (b.2, b.3)), Move::Pause(0.03)]);
                tint(&mut out, &mut now);
                if let Some((at, _)) = tools.fill && solid != filled { press(&mut out, at); filled = solid }
                if !text.is_empty() {
                    pick(&mut out, "select");
                    out.push(Move::Click(middle(b), 2));
                    write(&mut out, &text);
                }
            }
            // the way back between two shapes goes around, else it lies on the way there. No app has a tool for corners, so it is lines and an arrow
            (_, None) if o.bent && o.link.is_some_and(|(a, b)| items.iter().any(|i| i.link == Some((b, a)))) && tools.of.contains_key("arrow") && (tools.of.contains_key("line") || tools.of.contains_key("path")) => {
                let n = o.points.len();
                if tools.of.contains_key("line") {
                    for w in o.points[..n - 1].windows(2) { pick(&mut out, "line"); out.extend([pull(w[0], w[1]), Move::Pause(0.03)]); tint(&mut out, &mut now) }
                } else {
                    pick(&mut out, "path");
                    out.extend([Move::Drag(o.points[..n - 1].to_vec()), Move::Pause(0.03)]);
                    tint(&mut out, &mut now);
                }
                pick(&mut out, "arrow");
                out.extend([pull(o.points[n - 2], into_shape(o.points[n - 1], &shapes, k)), Move::Pause(0.03)]);
                tint(&mut out, &mut now);
                if !text.is_empty() && pick(&mut out, "text") {
                    let (a, b) = (o.points[o.seg], o.points[o.seg + 1]);
                    press(&mut out, beside_line(a, b, &text));
                    write(&mut out, &text);
                }
            }
            (_, None) if o.points.len() > 1 && o.t != "path" && (tools.of.contains_key("arrow") || tools.of.contains_key("line")) => {
                let kind = if tools.of.contains_key(o.t) { o.t } else if tools.of.contains_key("arrow") { "arrow" } else { "line" };
                let (a, b) = (into_shape(o.points[0], &shapes, k), into_shape(o.points[o.points.len() - 1], &shapes, k));
                pick(&mut out, kind);
                out.extend([pull(a, b), Move::Pause(0.03)]);
                tint(&mut out, &mut now);
                if !text.is_empty() && pick(&mut out, "text") {
                    press(&mut out, beside_line(a, b, &text));
                    write(&mut out, &text);
                }
            }
            _ => { // no tool for it: with the pencil
                if !pick(&mut out, "path") { return failed(format!("this app has no tool for a {}", o.t)) }
                out.extend([Move::Drag(sketch::corners(o)), Move::Pause(0.03)]);
                tint(&mut out, &mut now);
            }
        }
    }
    pick(&mut out, "select");
    if let Some((at, _)) = tools.fill && filled != first {
        press(&mut out, beside); // with the last shape still selected, it would be emptied again
        press(&mut out, at);
    }
    Ok(out)
}
