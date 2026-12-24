//! What the line can become besides the forms of the film: the drawings of Lucide (assets/lucide.txt), found by name or by what they stand for,
//! and any lines a model describes itself in the same way, as SVG paths on a square of 24.
use std::f64::consts::{PI, TAU};
use std::sync::LazyLock;

use crate::sketch::Spot;

struct Icon { name: &'static str, tags: Vec<&'static str>, paths: &'static str }
static ALL: LazyLock<Vec<Icon>> = LazyLock::new(|| {
    include_str!("../assets/lucide.txt").lines().filter_map(|l| {
        let mut p = l.split('\t');
        Some(Icon { name: p.next()?, tags: p.next()?.split(',').collect(), paths: p.next()? })
    }).collect()
});
/// Words for which another drawing says it better than the one that has them in its name.
const RATHER: [(&str, &str); 46] = [
    ("music", "eighth-notes"), ("song", "eighth-notes"),
    ("rain", "cloud-rain"), ("rainy", "cloud-rain"), ("rain cloud", "cloud-rain"), ("shower", "cloud-rain"), ("sunny", "sun"), ("sunshine", "sun"), ("snow", "snowflake"), ("storm", "cloud-lightning"), ("thunder", "cloud-lightning"), ("windy", "wind"),
    ("done", "check"), ("tick", "check"), ("check mark", "check"), ("checkmark", "check"), ("yes", "check"), ("no", "x"), ("wrong", "x"), ("error", "x"), ("time", "clock"), ("car", "car"), ("train", "train-front"), ("flight", "plane"), ("airplane", "plane"),
    ("money", "banknote"), ("email", "mail"), ("message", "message-circle"), ("chat", "message-circle"), ("location", "map-pin"), ("place", "map-pin"), ("person", "user"), ("people", "users"), ("home", "house"), ("tree", "tree-deciduous"), ("picture", "image"),
    ("photo", "image"), ("food", "utensils"), ("dinner", "utensils"), ("idea", "lightbulb"), ("love", "heart"), ("game", "gamepad-2"), ("birthday", "cake"), ("lock", "lock"), ("search", "search"), ("alarm", "alarm-clock"),
];
fn words(s: &str) -> Vec<String> {
    s.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| !matches!(*w, "" | "a" | "an" | "the" | "of")).map(|w| w.strip_suffix('s').filter(|s| s.len() > 2).unwrap_or(w).to_string()).collect()
}
/// The name of the drawing that fits these words best, or None when none does. A "leather boot" is a boot.
pub fn find(what: &str) -> Option<&'static str> {
    best(what).or_else(|| what.trim().rsplit_once([' ', '-', '_']).and_then(|(_, last)| best(last)))
}
fn best(what: &str) -> Option<&'static str> {
    let plain = what.trim().to_lowercase().replace(['_', '-'], " ");
    let plain = RATHER.iter().find(|r| r.0 == plain).map_or(plain, |r| r.1.replace('-', " "));
    let want = words(&plain);
    if want.is_empty() { return None }
    let score = |i: &Icon| -> f64 {
        if i.name.replace('-', " ") == plain { return 2000.0 }
        let name = words(i.name);
        if name == want { return 1000.0 }
        let (hits, extra) = (want.iter().filter(|w| name.contains(w)).count(), name.len() as f64);
        // a tag that is exactly this, the earlier the better, or one that has it among others
        let tag = i.tags.iter().position(|t| words(t) == want).map_or(0.0, |n| 90.0 - n.min(30) as f64);
        let near = want.iter().filter(|w| i.tags.iter().any(|t| words(t).contains(w))).count() as f64 / want.len() as f64;
        let named = if hits == want.len() { 100.0 - extra * 3.0 } else { hits as f64 / want.len() as f64 * 50.0 - extra };
        // "beach umbrella": both stand for it, each by itself
        let both = if want.len() > 1 && near > 0.99 { 40.0 } else { 0.0 };
        named.max(tag).max(both) + near * 20.0
    };
    ALL.iter().map(|i| (score(i), i.name)).max_by(|a, b| a.0.total_cmp(&b.0).then(b.1.len().cmp(&a.1.len()))).filter(|b| b.0 >= 38.0).map(|b| b.1)
}
/// Its lines around 0, 0, in units of the film: as large as the sun there.
pub fn lines(name: &str) -> Option<Vec<Vec<Spot>>> {
    let i = ALL.iter().find(|i| i.name == name)?;
    Some(centered(i.paths.split(';').flat_map(path).collect()))
}
/// Lines of a model's own.
pub fn own(paths: &[&str]) -> Vec<Vec<Spot>> { centered(paths.iter().flat_map(|p| path(p)).collect()) }
/// The middle of what is drawn at 0, 0, and its longer side as long as in the film.
fn centered(lines: Vec<Vec<Spot>>) -> Vec<Vec<Spot>> {
    let b = lines.iter().flatten().fold((f64::MAX, f64::MAX, f64::MIN, f64::MIN), |b, p| (b.0.min(p.0), b.1.min(p.1), b.2.max(p.0), b.3.max(p.1)));
    if b.0 > b.2 { return vec![] }
    let k = 270.0 / (b.2 - b.0).max(b.3 - b.1).max(6.0);
    lines.into_iter().map(|l| l.into_iter().map(|(x, y)| ((x - (b.0 + b.2) / 2.0) * k, (y - (b.1 + b.3) / 2.0) * k)).collect()).collect()
}

/// An SVG path as lines through points. What cannot be read ends it.
pub fn path(d: &str) -> Vec<Vec<Spot>> {
    let mut out: Vec<Vec<Spot>> = vec![];
    let (s, mut i) = (d.as_bytes(), 0);
    // the last handle of a curve, and whether that was a C or a Q
    let (mut at, mut begin, mut last): (Spot, Spot, Option<(u8, Spot)>) = ((0.0, 0.0), (0.0, 0.0), None);
    let mut c = b' ';
    let skip = |i: &mut usize| while *i < s.len() && (s[*i].is_ascii_whitespace() || s[*i] == b',') { *i += 1 };
    let number = |i: &mut usize| -> Option<f64> {
        skip(i);
        let from = *i;
        if *i < s.len() && matches!(s[*i], b'-' | b'+') { *i += 1 }
        let (mut dot, mut any) = (false, false);
        while *i < s.len() {
            match s[*i] {
                b'0'..=b'9' => any = true,
                b'.' if !dot => dot = true,
                b'e' | b'E' if any => { *i += 1; if *i < s.len() && matches!(s[*i], b'-' | b'+') { *i += 1 } continue }
                _ => break,
            }
            *i += 1;
        }
        d[from..*i].parse().ok()
    };
    // the flags of an arc may stand without anything between them
    let flag = |i: &mut usize| -> Option<bool> { skip(i); let f = match s.get(*i)? { b'0' => false, b'1' => true, _ => return None }; *i += 1; Some(f) };
    loop {
        skip(&mut i);
        if i >= s.len() { break }
        if s[i].is_ascii_alphabetic() { c = s[i]; i += 1 } else if c == b' ' { break }
        let rel = c.is_ascii_lowercase();
        let from = at;
        let to = |x: f64, y: f64| if rel { (x + from.0, y + from.1) } else { (x, y) };
        let mut handle = None;
        let done = (|| -> Option<()> {
            let pair = |i: &mut usize| Some(to(number(i)?, number(i)?));
            match c.to_ascii_uppercase() {
                b'M' => { at = pair(&mut i)?; begin = at; out.push(vec![at]); c = if rel { b'l' } else { b'L' }; }
                b'L' => { at = pair(&mut i)?; line(&mut out, from, at) }
                b'H' => { let x = number(&mut i)?; at.0 = if rel { x + from.0 } else { x }; line(&mut out, from, at) }
                b'V' => { let y = number(&mut i)?; at.1 = if rel { y + from.1 } else { y }; line(&mut out, from, at) }
                b'C' => { let (a, b, e) = (pair(&mut i)?, pair(&mut i)?, pair(&mut i)?); curve(&mut out, from, a, b, e); (at, handle) = (e, Some((b'C', b))) }
                b'S' => {
                    let (b, e) = (pair(&mut i)?, pair(&mut i)?);
                    let a = last.filter(|l| l.0 == b'C').map_or(from, |(_, l)| (2.0 * from.0 - l.0, 2.0 * from.1 - l.1));
                    curve(&mut out, from, a, b, e);
                    (at, handle) = (e, Some((b'C', b)));
                }
                b'Q' => { let (q, e) = (pair(&mut i)?, pair(&mut i)?); quad(&mut out, from, q, e); (at, handle) = (e, Some((b'Q', q))) }
                b'T' => {
                    let e = pair(&mut i)?;
                    let q = last.filter(|l| l.0 == b'Q').map_or(from, |(_, l)| (2.0 * from.0 - l.0, 2.0 * from.1 - l.1));
                    quad(&mut out, from, q, e);
                    (at, handle) = (e, Some((b'Q', q)));
                }
                b'A' => {
                    let (rx, ry, turn) = (number(&mut i)?, number(&mut i)?, number(&mut i)?);
                    let (large, sweep) = (flag(&mut i)?, flag(&mut i)?);
                    at = pair(&mut i)?;
                    arc(&mut out, from, (rx.abs(), ry.abs()), turn.to_radians(), large, sweep, at);
                }
                b'Z' => { line(&mut out, from, begin); at = begin; c = b' ' }
                _ => return None,
            }
            Some(())
        })();
        if done.is_none() { break }
        last = handle;
    }
    out.retain(|l| !l.is_empty());
    // a point is a short line, so that it has a length
    for l in &mut out { if l.len() == 1 { let p = l[0]; l.push((p.0 + 0.01, p.1)) } }
    out
}
fn line(out: &mut Vec<Vec<Spot>>, from: Spot, to: Spot) {
    match out.last_mut() { Some(l) if l.last() == Some(&from) => l.push(to), _ => out.push(vec![from, to]) }
}
fn curve(out: &mut Vec<Vec<Spot>>, a: Spot, b: Spot, c: Spot, d: Spot) {
    let mut from = a;
    for i in 1..=24 {
        let (t, u) = (i as f64 / 24.0, 1.0 - i as f64 / 24.0);
        let f = |a: f64, b: f64, c: f64, d: f64| u * u * u * a + 3.0 * u * u * t * b + 3.0 * u * t * t * c + t * t * t * d;
        let p = (f(a.0, b.0, c.0, d.0), f(a.1, b.1, c.1, d.1));
        line(out, from, p);
        from = p;
    }
}
fn quad(out: &mut Vec<Vec<Spot>>, a: Spot, q: Spot, d: Spot) {
    let f = |p: Spot| (p.0 + (q.0 - p.0) * 2.0 / 3.0, p.1 + (q.1 - p.1) * 2.0 / 3.0);
    curve(out, a, f(a), f(d), d);
}
fn arc(out: &mut Vec<Vec<Spot>>, a: Spot, (mut rx, mut ry): Spot, turn: f64, large: bool, sweep: bool, b: Spot) {
    if rx == 0.0 || ry == 0.0 || a == b { return line(out, a, b) }
    let (sin, cos) = turn.sin_cos();
    let (dx, dy) = ((a.0 - b.0) / 2.0, (a.1 - b.1) / 2.0);
    let (x, y) = (cos * dx + sin * dy, cos * dy - sin * dx);
    let over = (x / rx).powi(2) + (y / ry).powi(2);
    if over > 1.0 { rx *= over.sqrt(); ry *= over.sqrt() }
    let q = ((rx * ry).powi(2) - (rx * y).powi(2) - (ry * x).powi(2)) / ((rx * y).powi(2) + (ry * x).powi(2));
    let q = q.max(0.0).sqrt() * if large == sweep { -1.0 } else { 1.0 };
    let (cx, cy) = (q * rx * y / ry, -q * ry * x / rx);
    let (mx, my) = (cos * cx - sin * cy + (a.0 + b.0) / 2.0, sin * cx + cos * cy + (a.1 + b.1) / 2.0);
    let (from, to) = (((y - cy) / ry).atan2((x - cx) / rx), ((-y - cy) / ry).atan2((-x - cx) / rx));
    let mut far = to - from;
    if sweep && far < 0.0 { far += TAU } else if !sweep && far > 0.0 { far -= TAU }
    let n = ((far.abs() / (PI / 14.0)).ceil() as usize).max(2);
    let mut last = a;
    for i in 1..=n {
        let g = from + far * i as f64 / n as f64;
        let p = if i == n { b } else { (mx + rx * g.cos() * cos - ry * g.sin() * sin, my + rx * g.cos() * sin + ry * g.sin() * cos) };
        line(out, last, p);
        last = p;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_drawing_can_be_read() {
        for i in ALL.iter() {
            let n = i.paths.split(';').count();
            let l: Vec<_> = i.paths.split(';').flat_map(path).collect();
            assert!(l.len() >= n, "{}: {} lines of {n}", i.name, l.len());
            for p in l.iter().flatten() { assert!((-1.5..=25.5).contains(&p.0) && (-1.5..=25.5).contains(&p.1), "{} leaves its square at {p:?}", i.name) }
        }
    }
    #[test]
    fn it_finds_what_is_meant() {
        for (what, name) in [("umbrella", "umbrella"), ("rain", "cloud-rain"), ("sun", "sun"), ("plane", "plane"), ("Pizza", "pizza"), ("cats", "cat"), ("tree", "tree-deciduous"), ("money", "banknote"), ("a coffee", "coffee"), ("football", ""), ("shopping cart", "shopping-cart"), ("battery low", "battery-low"), ("rocket", "rocket"), ("music", "eighth-notes"), ("mountain", "mountain"), ("guitar", "guitar"), ("fish", "fish"), ("calendar", "calendar"), ("beach umbrella", "parasol"), ("sunscreen", "tube-lotion"), ("wooden sailboat", "sailboat"), ("zxqv", "")] {
            let got = find(what).unwrap_or("");
            if name.is_empty() { println!("{what}: {got:?}") } else { assert_eq!(got, name, "for {what}") }
        }
    }
}
