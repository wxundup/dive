//! The pictures of an answer, drawn as plain HTML and SVG with the class names of ui/charts.css: bars, line, table, steps and flow.
//! `view` has the shape of sketch.card()'s "view". Every word in it may come from a web page, so all of it is escaped.
use std::fmt::Write;

use dive_types::{Value, re};

/// Text as content or inside a quoted attribute, never as markup.
pub fn esc(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            c => out.push(c),
        }
    }
    out
}

/// A number as the page showed it: 1,234.5, at most `places` decimals, halves away from zero.
fn grouped(v: f64, places: usize) -> String {
    let s = format!("{}", v.abs());
    let (whole, part) = s.split_once('.').unwrap_or((&s, ""));
    let mut digits: Vec<u8> = whole.bytes().chain(part.bytes().chain(std::iter::repeat(b'0')).take(places)).map(|b| b - b'0').collect();
    if part.as_bytes().get(places).is_some_and(|&d| d >= b'5') {
        let mut i = digits.len();
        loop {
            if i == 0 {
                digits.insert(0, 1);
                break;
            }
            i -= 1;
            if digits[i] == 9 {
                digits[i] = 0;
            } else {
                digits[i] += 1;
                break;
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
    if unit.is_empty() {
        n
    } else if ["$", "€", "£", "¥"].contains(&unit) {
        format!("{}{unit}{}", if v < 0.0 { "-" } else { "" }, n.replacen('-', "", 1))
    } else {
        format!("{n}{}{unit}", if unit.starts_with(['%', '°']) { "" } else { " " })
    }
}

/// A coordinate, short.
fn c(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

fn text(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Null => String::new(),
        other => crate::research::py_str(other),
    }
}

/// [[name, value], ...]
fn pairs(view: &Value) -> Vec<(String, f64)> {
    let items = view["items"].as_array().into_iter().flatten();
    items.filter_map(|i| Some((text(&i[0]), i[1].as_f64()?))).collect()
}

fn spoken(items: &[(String, f64)], unit: &str) -> String {
    items.iter().map(|(n, v)| format!("{n} {}", say(*v, unit))).collect::<Vec<_>>().join(", ")
}

pub fn bars(items: &[(String, f64)], unit: &str) -> String {
    let top = items.iter().map(|i| i.1).fold(0.0, f64::max);
    let low = items.iter().map(|i| i.1).fold(0.0, f64::min);
    let all = if top - low == 0.0 { 1.0 } else { top - low };
    let zero = -low / all;
    let mut out = format!("<div class=\"c-bars\" role=\"img\" aria-label=\"{}\">", esc(&spoken(items, unit)));
    for (i, (name, v)) in items.iter().enumerate() {
        let (left, neg) = (if *v < 0.0 { zero + v / all } else { zero }, *v < 0.0);
        let _ = write!(
            out,
            "<div title=\"{title}\"><span>{name}</span><i><b style=\"left:{left}%;width:{width}%;border-radius:{radius};transform-origin:{origin};animation-delay:{delay}ms\"></b></i><em>{value}</em></div>",
            title = esc(&format!("{name}: {}", say(*v, unit))),
            name = esc(name),
            left = c(left * 100.0),
            width = c(f64::max(0.8, v.abs() / all * 100.0)),
            radius = if neg { "4px 0 0 4px" } else { "0 4px 4px 0" },
            origin = if neg { "100% 50%" } else { "0 50%" },
            delay = i * 35,
            value = esc(&say(*v, unit)),
        );
    }
    out + "</div>"
}

/// The line chart, `w` wide in its own units. Without a script: each value has an unseen column that shows its mark and words under the pointer.
pub fn line(items: &[(String, f64)], unit: &str, w: f64) -> String {
    if items.is_empty() {
        return String::new();
    }
    let (h, pad) = (if w > 400.0 { 200.0 } else { 116.0 }, 8.0);
    let mut lo = items.iter().map(|i| i.1).fold(f64::INFINITY, f64::min);
    let mut hi = items.iter().map(|i| i.1).fold(f64::NEG_INFINITY, f64::max);
    if lo > 0.0 && lo < hi * 0.5 {
        lo = 0.0;
    }
    if hi == lo {
        hi += 1.0;
        lo -= 1.0;
    }
    let last = items.len() - 1;
    let x = |i: usize| c(pad + i as f64 / last.max(1) as f64 * (w - pad * 2.0));
    let y = |v: f64| c(22.0 + (1.0 - (v - lo) / (hi - lo)) * (h - 32.0));
    let mut out = format!("<div class=\"c-line\"><svg style=\"width:100%;max-width:{w}px\" viewBox=\"0 0 {w} {h}\" role=\"img\" aria-label=\"{}\">", esc(&spoken(items, unit)));
    for v in [lo, hi] {
        let _ = write!(out, "<line x1=\"{pad}\" x2=\"{}\" y1=\"{at}\" y2=\"{at}\" class=\"grid\"/>", w - pad, at = y(v));
    }
    let points: Vec<String> = items.iter().enumerate().map(|(i, p)| format!("{},{}", x(i), y(p.1))).collect();
    let _ = write!(out, "<polyline points=\"{}\" pathLength=\"1\" class=\"run\"/>", points.join(" "));
    let _ = write!(out, "<circle cx=\"{}\" cy=\"{}\" r=\"4.5\" class=\"dot rest\"/>", x(last), y(items[last].1));
    let step = if last == 0 { w } else { (w - pad * 2.0) / last as f64 };
    for (i, (_, v)) in items.iter().enumerate() {
        let at = x(i);
        let anchor = if at < 50.0 { "start" } else if at > w - 50.0 { "end" } else { "middle" };
        let _ = write!(
            out,
            "<g class=\"hit\"><rect x=\"{}\" y=\"0\" width=\"{}\" height=\"{h}\"/><line x1=\"{at}\" x2=\"{at}\" y1=\"20\" y2=\"{}\" class=\"cross\"/><circle cx=\"{at}\" cy=\"{}\" r=\"4.5\" class=\"dot\"/><text x=\"{}\" y=\"12\" text-anchor=\"{anchor}\">{}</text></g>",
            c(at - step / 2.0),
            c(step),
            h - 8.0,
            y(*v),
            at.clamp(pad, w - pad),
            esc(&say(*v, unit)),
        );
    }
    out.push_str("</svg><div class=\"ends\">");
    for i in [0, last] {
        let _ = write!(out, "<span>{}<b>{}</b></span>", esc(&items[i].0), esc(&say(items[i].1, unit)));
    }
    // under the pointer, the name of that one value takes the place of the two ends
    for (name, _) in items {
        let _ = write!(out, "<span class=\"at\">{}</span>", esc(name));
    }
    out.push_str("</div><style>");
    for i in 0..items.len() {
        let _ = write!(out, ".c-line:has(.hit:nth-of-type({}):hover) .at:nth-of-type({}){{display:inline}}", i + 1, i + 3);
    }
    out + "</style></div>"
}

fn numeric(cell: &str) -> bool {
    re!(r"^[-+$€£¥]?[0-9.,]+\s?\S{0,4}\z").is_match(cell).unwrap_or(false)
}

pub fn table(columns: &[String], rows: &[Vec<String>]) -> String {
    let right = |n: usize| if n > 0 && rows.iter().all(|r| r.get(n).is_none_or(|c| c.is_empty() || numeric(c))) { " class=\"r\"" } else { "" };
    let mut out = String::from("<table>");
    if !columns.is_empty() {
        out.push_str("<thead><tr>");
        for (n, col) in columns.iter().enumerate() {
            let _ = write!(out, "<th{}>{}</th>", right(n), esc(col));
        }
        out.push_str("</tr></thead>");
    }
    out.push_str("<tbody>");
    for row in rows {
        out.push_str("<tr>");
        for (n, cell) in row.iter().enumerate() {
            let _ = write!(out, "<td{}>{}</td>", right(n), esc(cell));
        }
        out.push_str("</tr>");
    }
    out + "</tbody></table>"
}

pub fn steps(items: &[String]) -> String {
    format!("<ol>{}</ol>", items.iter().map(|s| format!("<li>{}</li>", esc(s))).collect::<String>())
}

fn point(v: &Value) -> Option<(f64, f64)> {
    Some((v[0].as_f64()?, v[1].as_f64()?))
}

/// A flowchart laid out by sketch.py: boxes and arrows in a space `view.w` by `view.h`, shown at most `width` by `height`.
/// `tip` is the id of the arrowhead, different for each chart in one document.
pub fn flow(view: &Value, width: f64, height: f64, tip: &str) -> String {
    let (Some(w), Some(h)) = (view["w"].as_f64(), view["h"].as_f64()) else { return String::new() };
    let items = view["items"].as_array().map_or(&[][..], |v| v);
    let wide = (w * if width > 400.0 { 1.15 } else { 1.0 }).min(width).min(w * height / h);
    let names: Vec<String> = items.iter().map(|o| text(&o["text"])).filter(|t| !t.is_empty()).collect();
    let mut out = format!(
        "<svg class=\"c-flow\" style=\"width:100%;max-width:{}px\" viewBox=\"0 0 {w} {h}\" role=\"img\" aria-label=\"{}\"><defs><marker id=\"{tip}\" viewBox=\"0 0 10 10\" refX=\"8\" refY=\"5\" markerWidth=\"8\" markerHeight=\"8\" markerUnits=\"userSpaceOnUse\" orient=\"auto-start-reverse\"><path d=\"M1 1 8 5 1 9\"/></marker></defs>",
        c(wide),
        esc(&names.join(", ")),
    );
    for o in items {
        let Some(points) = o["points"].as_array().map(|p| p.iter().filter_map(point).collect::<Vec<_>>()) else { continue };
        let joined: Vec<String> = points.iter().map(|q| format!("{},{}", q.0, q.1)).collect();
        let _ = write!(out, "<g><polyline points=\"{}\" marker-end=\"url(#{tip})\"/>", joined.join(" "));
        let (seg, t) = (o["seg"].as_u64().unwrap_or(0) as usize, text(&o["text"]));
        if !t.is_empty()
            && let (Some(a), Some(b)) = (points.get(seg), points.get(seg + 1))
        {
            let (x, y, len) = ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0, t.encode_utf16().count() as f64);
            let _ = write!(out, "<rect class=\"gap\" x=\"{}\" y=\"{}\" width=\"{}\" height=\"20\"/><text class=\"on\" x=\"{}\" y=\"{}\">{}</text>", c(x - len * 3.6 - 4.0), c(y - 10.0), c(len * 7.2 + 8.0), c(x), c(y), esc(&t));
        }
        out.push_str("</g>");
    }
    for o in items {
        let b: Vec<f64> = o["box"].as_array().into_iter().flatten().filter_map(Value::as_f64).collect();
        let [l, t, r, bottom] = b[..] else { continue };
        let (x, y) = (c((l + r) / 2.0), c((t + bottom) / 2.0));
        out.push_str("<g>");
        let _ = match o["t"].as_str() {
            Some("diamond") => write!(out, "<polygon points=\"{x},{t} {r},{y} {x},{bottom} {l},{y}\"/>"),
            Some("ellipse") => write!(out, "<ellipse cx=\"{x}\" cy=\"{y}\" rx=\"{}\" ry=\"{}\"/>", c((r - l) / 2.0), c((bottom - t) / 2.0)),
            _ => write!(out, "<rect x=\"{l}\" y=\"{t}\" width=\"{}\" height=\"{}\" rx=\"10\"/>", c(r - l), c(bottom - t)),
        };
        let words = text(&o["text"]);
        let rows: Vec<&str> = words.split('\n').collect();
        for (n, row) in rows.iter().enumerate() {
            let _ = write!(out, "<text x=\"{x}\" y=\"{}\">{}</text>", c(y + (n as f64 - (rows.len() as f64 - 1.0) / 2.0) * 20.0), esc(row));
        }
        out.push_str("</g>");
    }
    out + "</svg>"
}

/// Any view in its frame. `w`: width of a line chart; `fw` and `fh`: the most room a flowchart gets. card.jsx's <Picture>.
pub fn picture(view: &Value, w: f64, fw: f64, fh: f64, tip: &str) -> String {
    let strings = |v: &Value| v.as_array().map(|a| a.iter().map(text).collect::<Vec<_>>()).unwrap_or_default();
    let unit = text(&view["unit"]);
    let inner = match view["kind"].as_str() {
        Some("bars") => bars(&pairs(view), &unit),
        Some("line") => line(&pairs(view), &unit, w),
        Some("table") => table(&strings(&view["columns"]), &view["rows"].as_array().map(|r| r.iter().map(strings).collect::<Vec<_>>()).unwrap_or_default()),
        Some("flow") => flow(view, fw, fh, tip),
        _ => steps(&strings(&view["items"])),
    };
    format!("<div class=\"view\">{inner}</div>")
}
