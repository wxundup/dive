//! What the line becomes when Dive shows something: a drawing, a chart, a clock, a map, a table, steps or a flowchart, with the words that belong to it.
//! Everything is laid out in units of the film around 0, 0 and gets its place and size afterwards.
use std::sync::Arc;

use dive_types::{Fault, Result, Value};

use crate::form::{Along, Bars, Look, Sky};
use crate::icons;
use crate::sketch::{self, Area, Item, Spot};
use crate::surface::{Photo, REGULAR, SEMIBOLD, Tools};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side { Left, Middle, Right }
/// A word beside the shape. Dive writes only sentences with the dot: these come up by themselves, as those of the film.
#[derive(Clone, Debug, PartialEq)]
pub struct Word {
    pub text: String,
    pub px: f64,
    pub at: Spot,
    pub side: Side,
    pub weight: u32,
    pub pale: bool,
    /// seconds after the shape has begun to become the picture
    pub when: f64,
    /// what it belongs to: when another one is meant, it steps back
    pub of: Option<usize>,
    /// it has to stand out from the line behind it
    pub cut: bool,
    /// it is a number that runs up to what it says
    pub count: Option<Count>,
}
/// A number on its way: to where, in what, and with how many decimals.
#[derive(Clone, Debug, PartialEq)]
pub struct Count { pub to: f64, pub unit: String, pub places: usize }
impl Count {
    /// k: how far it has come, 0 to 1
    pub fn says(&self, k: f64) -> String { written(self.to * k, &self.unit, self.places, self.to) }
}
/// A small drawing in ink beside the shape, such as the sky over a day.
#[derive(Clone, Debug, PartialEq)]
pub struct Sign { pub lines: Vec<Vec<Spot>>, pub at: Spot, pub k: f64, pub when: f64, pub of: Option<usize> }
/// A white stop on a line.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stop { pub at: Spot, pub r: f64, pub when: f64 }
enum What { Sun, Rain, Sky(Sky), Check, Cross, Clock(f64, f64), Bars { x: Vec<f64>, top: Vec<f64>, foot: Vec<f64>, base: f64, wide: f64, marked: Option<usize> }, Lines { of: Vec<Vec<Spot>>, w: f64, lives: bool } }
pub struct Picture {
    what: What,
    pub words: Vec<Word>,
    pub stops: Vec<Stop>,
    pub signs: Vec<Sign>,
    /// what is inside of its frame, and where
    pub photo: Option<(Arc<Photo>, Area)>,
    /// all the room it takes
    pub area: Area,
    /// the line it grows out of: its middle, and half its length
    pub line: (Spot, f64),
    /// how long the line takes to become it
    pub takes: f64,
    /// how much closer the camera of the film is to it than to a page
    pub zoom: f64,
    /// what a screen reader says
    pub says: String,
}
const WHITE_AT: f64 = 0.45;

fn text(v: &Value, k: &str) -> String { match &v[k] { Value::String(s) => s.clone(), Value::Number(n) => n.to_string(), _ => String::new() } }
fn list<'a>(v: &'a Value, k: &str) -> &'a [Value] { v[k].as_array().map_or(&[], Vec::as_slice) }
fn word(v: &Value) -> String { match v { Value::String(s) => s.clone(), Value::Null => String::new(), v => v.to_string() } }

/// A number as people read it: 1,234.5 with at most that many decimals.
fn grouped(v: f64, places: usize) -> String {
    let s = format!("{:.places$}", v.abs());
    let (whole, part) = s.split_once('.').unwrap_or((&s, ""));
    let mut out = String::from(if v < 0.0 && s.bytes().any(|b| (b'1'..=b'9').contains(&b)) { "-" } else { "" });
    for (i, c) in whole.chars().enumerate() {
        if i > 0 && (whole.len() - i) % 3 == 0 { out.push(',') }
        out.push(c);
    }
    let part = part.trim_end_matches('0');
    if !part.is_empty() { out.push('.'); out.push_str(part) }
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
/// The same with a fixed number of decimals, so that it does not jump while it runs up. A year has no comma.
fn written(v: f64, unit: &str, places: usize, whole: f64) -> String {
    let mut n = grouped(v, places);
    if places > 0 { let (a, b) = n.split_once('.').map_or((n.clone(), String::new()), |(a, b)| (a.into(), b.to_string())); n = format!("{a}.{b:0<places$}") }
    if unit.is_empty() && whole.fract() == 0.0 && (1000.0..2101.0).contains(&whole) { n = n.replace(',', "") }
    match unit {
        "" => n,
        "$" | "€" | "£" | "¥" => format!("{}{unit}{}", if n.starts_with('-') { "-" } else { "" }, n.trim_start_matches('-')),
        _ => format!("{n}{}{unit}", if unit.starts_with(['%', '°']) { "" } else { " " }),
    }
}
/// "07:50", "7.50 am" or 470 as minutes since midnight.
pub fn minutes(v: &Value) -> Option<f64> {
    if let Some(n) = v.as_f64() { return Some(n) }
    let s = v.as_str()?.trim().to_lowercase();
    let digits: Vec<f64> = s.split(|c: char| !c.is_ascii_digit()).filter(|p| !p.is_empty()).filter_map(|p| p.parse().ok()).collect();
    let (h, m) = (*digits.first()?, digits.get(1).copied().unwrap_or(0.0));
    if h > 24.0 || m > 59.0 { return None }
    let h = if s.contains('p') && h < 12.0 { h + 12.0 } else if s.contains('a') && h == 12.0 { 0.0 } else { h };
    Some(h * 60.0 + m)
}
fn join(a: Area, b: Area) -> Area { (a.0.min(b.0), a.1.min(b.1), a.2.max(b.2), a.3.max(b.3)) }

struct Pen<'a> { tools: &'a Tools }
impl Pen<'_> {
    fn wide(&self, text: &str, px: f64, weight: u32) -> f64 { self.tools.face(100.0, weight, false).map_or(0.0, |f| self.tools.wide(&f, text) * px / 100.0) }
    fn room(&self, w: &Word) -> Area {
        let long = self.wide(&w.text, w.px, w.weight);
        let l = match w.side { Side::Left => w.at.0, Side::Middle => w.at.0 - long / 2.0, Side::Right => w.at.0 - long };
        (l, w.at.1 - w.px * 0.78, l + long, w.at.1 + w.px * 0.24)
    }
    /// The same text in lines no wider than this.
    fn broken(&self, text: &str, px: f64, weight: u32, most: f64) -> Vec<String> {
        let mut out = vec![String::new()];
        for w in text.split_whitespace() {
            let last = out.last_mut().expect("one at least");
            let longer = if last.is_empty() { w.to_string() } else { format!("{last} {w}") };
            if last.is_empty() || self.wide(&longer, px, weight) <= most { *last = longer } else { out.push(w.into()) }
        }
        out
    }
}
fn plain(text: impl Into<String>, px: f64, at: Spot, side: Side, when: f64) -> Word { Word { text: text.into(), px, at, side, weight: SEMIBOLD, pale: false, when, of: None, cut: false, count: None } }

impl Picture {
    /// title: what it is about. now: the time of day in minutes, for a clock.
    pub fn new(tools: &Tools, view: &Value, title: &str, now: f64) -> Result<Self> {
        let pen = Pen { tools };
        let none = || Fault::Failed("there is nothing to show".into());
        let mut me = match text(view, "kind").as_str() {
            "icon" => icon(&pen, view, now)?,
            "clock" => { let to = minutes(&view["to"]).or(minutes(&view["at"])).unwrap_or(now); let from = minutes(&view["from"]).unwrap_or(to - 45.0); bare(What::Clock(from, to), 140.0, format!("a clock at {:02}:{:02}", (to / 60.0) as i64 % 24, to as i64 % 60)) }
            "bars" => bars(&pen, view)?,
            "line" => curve(&pen, view)?,
            "days" => days(&pen, view)?,
            "number" => figure(&pen, view)?,
            "score" => score(&pen, view)?,
            "map" => map(&pen, view)?,
            "part" => part(view),
            "photo" => photo(view)?,
            "table" => table(&pen, view)?,
            "steps" => steps(&pen, view)?,
            "flow" => flow(&pen, view)?,
            _ => return Err(none()),
        };
        if !title.is_empty() {
            // over the chart, from its left edge on, as the title in the film
            let (px, l, t) = (30.0, me.area.0, me.area.1 - 34.0);
            let left = !matches!(me.what, What::Sun | What::Rain | What::Sky(_) | What::Check | What::Cross | What::Clock(..)) && !matches!(me.what, What::Lines { lives: true, .. }) && !["part", "number", "score", "photo"].contains(&text(view, "kind").as_str());
            let rows = pen.broken(title, px, SEMIBOLD, (me.area.2 - me.area.0).max(420.0));
            let n = rows.len();
            for (i, r) in rows.into_iter().enumerate() {
                let y = t - (n - 1 - i) as f64 * px * 1.3;
                me.words.push(if left { plain(r, px, (l, y), Side::Left, WHITE_AT) } else { plain(r, px, ((me.area.0 + me.area.2) / 2.0, y), Side::Middle, WHITE_AT) });
            }
            me.says = format!("{title}. {}", me.says);
        }
        for w in &me.words { me.area = join(me.area, pen.room(w)) }
        Ok(me)
    }
    /// The same, k times as large around that place. since: from when on it moves.
    pub fn look(&self, at: Spot, k: f64, since: f64) -> Look {
        let f = |p: &Spot| (at.0 + p.0 * k, at.1 + p.1 * k);
        match &self.what {
            What::Sun => Look::Sun { at, k },
            What::Rain => Look::Rain { at, k },
            What::Sky(of) => Look::Sky { at, k, of: *of },
            What::Check => Look::Check { at, k },
            What::Cross => Look::Cross { at, k, since: f64::MIN / 4.0 },
            What::Clock(from, to) => Look::Clock { at, k, from: *from, to: *to, since: since + 0.7 },
            What::Bars { x, top, foot, base, wide, marked } => Look::Bars(Arc::new(Bars { foot: foot.iter().map(|y| at.1 + y * k).collect(), x: x.iter().map(|x| at.0 + x * k).collect(), top: top.iter().map(|y| at.1 + y * k).collect(), base: at.1 + base * k, wide: wide * k, marked: marked.map(|m| (m, since + 2.0)) })),
            What::Lines { of, w, lives } => Look::Lines { of: Arc::new(of.iter().map(|l| Along::new(&l.iter().map(f).collect::<Vec<_>>(), false)).collect()), w: w * k, at, lives: *lives },
        }
    }
    /// Whether some of it is above the lines.
    pub fn over(&self) -> bool { !self.stops.is_empty() || self.words.iter().any(|w| w.cut) }
    pub fn marked(&self) -> Option<usize> { if let What::Bars { marked, .. } = &self.what { *marked } else { None } }
    /// Seconds until the last word has come.
    pub fn done(&self) -> f64 { let own = if let What::Clock(..) = self.what { 2.2 } else { self.takes }; self.words.iter().map(|w| w.when + if w.count.is_some() { 1.0 } else { 0.5 }).chain(self.stops.iter().map(|s| s.when + 0.4)).fold(own, f64::max) }
}
fn made(what: What, words: Vec<Word>, area: Area, line: (Spot, f64), takes: f64, says: String) -> Picture {
    let zoom = match &what { What::Bars { .. } => 0.93, What::Lines { lives: false, .. } => 1.0, _ => 1.05 };
    Picture { what, words, stops: vec![], signs: vec![], photo: None, area, line, takes, zoom, says }
}
fn bare(what: What, half: f64, says: String) -> Picture { made(what, vec![], (-half, -half, half, half), ((0.0, 0.0), 170.0), 0.8, says) }

fn icon(_: &Pen, v: &Value, now: f64) -> Result<Picture> {
    let own: Vec<&str> = list(v, "paths").iter().filter_map(Value::as_str).take(24).collect();
    let name = text(v, "name");
    let found = if own.is_empty() { icons::find(&name) } else { None };
    Ok(match found {
        Some("sun") => bare(What::Sun, 170.0, "a sun".into()),
        Some(name) if sky(name).is_some() => bare(What::Sky(sky(name).expect("it has just been one")), 158.0, format!("the sky: {}", name.replace('-', " "))),
        Some("cloud-rain" | "cloud-drizzle" | "cloud-rain-wind" | "cloud-hail" | "cloud-sun-rain" | "cloud-moon-rain") => Picture { takes: 0.65, ..bare(What::Rain, 150.0, "a rain cloud".into()) },
        Some("check") => bare(What::Check, 120.0, "a check mark".into()),
        Some("x") => bare(What::Cross, 90.0, "a cross".into()),
        Some("clock") => bare(What::Clock(now - 45.0, now), 140.0, "a clock".into()),
        other => {
            let of = match other { Some(n) => icons::lines(n).unwrap_or_default(), None => icons::own(&own) };
            if of.iter().all(|l| l.len() < 2) { return Err(Fault::Failed(format!("there is no drawing of {name:?}. Take a simpler word, or give the lines yourself in paths"))) }
            let b = of.iter().flatten().fold((f64::MAX, f64::MAX, f64::MIN, f64::MIN), |b, p| (b.0.min(p.0), b.1.min(p.1), b.2.max(p.0), b.3.max(p.1)));
            made(What::Lines { of, w: 15.0, lives: true }, vec![], (b.0 - 8.0, b.1 - 8.0, b.2 + 8.0, b.3 + 8.0), ((0.0, 0.0), 170.0), 0.8, format!("a drawing: {}", if name.is_empty() { other.unwrap_or("") } else { &name }))
        }
    })
}
fn sky(name: &str) -> Option<Sky> {
    Some(match name { "cloud" | "cloudy" => Sky::Cloud, "cloud-sun" => Sky::Part, "cloud-moon" => Sky::Night, "moon" | "moon-star" => Sky::Moon, "cloud-fog" => Sky::Fog, "cloud-snow" => Sky::Snow, "cloud-lightning" => Sky::Storm, "wind" => Sky::Wind, _ => return None })
}
/// The drawing of that name, small and in ink.
fn sign(name: &str, high: f64, at: Spot, when: f64, of: Option<usize>) -> Option<Sign> { Some(Sign { lines: icons::lines(icons::find(name)?)?, at, k: high / 270.0, when, of }) }
fn places(v: f64) -> usize { if (v - v.round()).abs() < 0.005 { 0 } else if v.abs() < 1000.0 && ((v * 10.0) - (v * 10.0).round()).abs() > 0.05 { 2 } else { 1 } }
/// Days beside each other, each from its lowest to its highest value, with its sky below.
fn days(pen: &Pen, v: &Value) -> Result<Picture> {
    let unit = text(v, "unit");
    let items: Vec<(String, f64, f64, String)> = list(v, "items").iter().filter_map(|i| Some((word(i.get(0)?), i.get(1)?.as_f64()?, i.get(2)?.as_f64()?, i.get(3).map(word).unwrap_or_default()))).map(|(n, a, b, s)| (n, a.min(b), a.max(b), s)).collect();
    let n = items.len();
    if n == 0 { return Err(Fault::Failed("days needs items as [name, lowest, highest, sky]".into())) }
    let (low, high) = (items.iter().map(|i| i.1).fold(f64::MAX, f64::min), items.iter().map(|i| i.2).fold(f64::MIN, f64::max));
    let (tall, wide, step) = (270.0, 46.0, 118f64.max(items.iter().map(|i| pen.wide(&i.0, 26.0, REGULAR)).fold(0.0, f64::max) + 26.0).min(170.0));
    let y = |v: f64| 90.0 - (v - low) / (high - low).max(4.0) * tall;
    let x: Vec<f64> = (0..n).map(|i| (i as f64 - (n as f64 - 1.0) / 2.0) * step).collect();
    let says = |v: f64| say(v, if unit.chars().count() <= 2 { &unit } else { "" });
    let pairs: Vec<(String, f64)> = items.iter().map(|i| (i.0.clone(), i.2)).collect();
    // even a day that stays the same has a bar
    let (top, foot): (Vec<f64>, Vec<f64>) = items.iter().map(|i| { let (t, f) = (y(i.2), y(i.1)); let mid = (t + f) / 2.0; if f - t < wide { (mid - wide / 2.0, mid + wide / 2.0) } else { (t, f) } }).unzip();
    let (skies, mut words, mut signs) = (items.iter().any(|i| !i.3.is_empty()), vec![], vec![]);
    let under = 90.0 + wide / 2.0 + 26.0;
    let name_at = if skies { under + 108.0 } else { under + 44.0 };
    for (i, (name, l, h, sky)) in items.iter().enumerate() {
        let when = 0.45 + i as f64 * 0.07;
        words.push(Word { of: Some(i), ..plain(says(*h), 32.0, (x[i], top[i] - 16.0), Side::Middle, when) });
        words.push(Word { of: Some(i), weight: REGULAR, pale: true, ..plain(says(*l), 26.0, (x[i], foot[i] + 36.0), Side::Middle, when + 0.05) });
        words.push(Word { of: Some(i), ..plain(name.clone(), 26.0, (x[i], name_at), Side::Middle, when) });
        signs.extend(sign(sky, 50.0, (x[i], under + 46.0), when + 0.12, Some(i)));
    }
    let line = ((0.0, 90.0), (n as f64 - 1.0) / 2.0 * step + 60.0);
    let area = (x[0] - wide / 2.0, 90.0 - tall - 40.0, x[n - 1] + wide / 2.0, name_at + 10.0);
    let all = items.iter().map(|(n, l, h, s)| format!("{n}: {} to {}{}", say(*l, &unit), say(*h, &unit), if s.is_empty() { String::new() } else { format!(", {}", s.replace('-', " ")) })).collect::<Vec<_>>().join("; ");
    Ok(Picture { signs, ..made(What::Bars { x, top, foot, base: 90.0, wide, marked: marked(v, &pairs) }, words, area, line, 0.8, all) })
}
/// One number, large. The line under it goes up or down with it.
fn figure(pen: &Pen, v: &Value) -> Result<Picture> {
    let value = v["value"].as_f64();
    if value.is_none() && text(v, "value").is_empty() { return Err(Fault::Failed("number needs a value".into())) }
    let unit = text(v, "unit");
    // money has cents or none, and nobody reads the cents of a house
    let money = ["$", "€", "£", "¥"].contains(&unit.as_str());
    let count = value.map(|value| Count { to: value, places: if !money { places(value) } else if value.fract() == 0.0 || value.abs() >= 10000.0 { 0 } else if value.abs() < 0.1 { 4 } else { 2 }, unit: unit.clone() });
    let whole = count.as_ref().map_or_else(|| format!("{} {unit}", text(v, "value")).trim().to_string(), |c| c.says(1.0));
    let px = (170.0 * (820.0 / pen.wide(&whole, 170.0, SEMIBOLD)).min(1.0)).max(80.0);
    let half = (pen.wide(&whole, px, SEMIBOLD) / 2.0).max(90.0);
    let (change, note) = (v["change"].as_f64().filter(|c| *c != 0.0), text(v, "note"));
    let mut words = vec![Word { count, ..plain(whole.clone(), px, (0.0, 20.0), Side::Middle, 0.25) }];
    // as somebody would draw it by hand: a little bent, and with a point when it goes somewhere
    let (mut of, tilt) = (vec![], change.map_or(0.0, |c| -c.signum() * 30.0));
    let line: Vec<Spot> = (0..=16).map(|i| { let u = i as f64 / 16.0; ((u - 0.5) * 2.0 * half, 84.0 - tilt * (u - 0.5) * -2.0 + (u * std::f64::consts::PI).sin() * if change.is_some() { 0.0 } else { -7.0 }) }).collect();
    if change.is_some() {
        let (z, y) = (line[16], line[0]);
        let (a, s) = ((z.1 - y.1).atan2(z.0 - y.0), 34.0);
        of.push(vec![(z.0 - (a - 0.7).cos() * s, z.1 - (a - 0.7).sin() * s), z, (z.0 - (a + 0.7).cos() * s, z.1 - (a + 0.7).sin() * s)]);
    }
    of.insert(0, line);
    let beside = change.map(|c| { let unit = v["change_unit"].as_str().unwrap_or("%"); format!("{}{}", if c > 0.0 { "+" } else { "" }, written(c, unit, places(c), c)) });
    let under = [beside.clone(), Some(note.clone())].into_iter().flatten().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" ");
    let mut foot = 104.0;
    for (i, row) in pen.broken(&under, 34.0, REGULAR, 760.0).into_iter().filter(|r| !r.is_empty()).take(2).enumerate() { foot = 164.0 + i as f64 * 44.0; words.push(Word { weight: REGULAR, ..plain(row, 34.0, (0.0, foot), Side::Middle, 0.7) }) }
    Ok(made(What::Lines { of, w: 13.0, lives: false }, words, (-half - 10.0, 20.0 - px * 0.8, half + 10.0, foot + 10.0), ((0.0, 84.0), half), 0.6, format!("{whole}{}{under}", if under.is_empty() { "" } else { ", " })))
}
/// Two sides and how many each has. The line goes under the one that is ahead.
fn score(pen: &Pen, v: &Value) -> Result<Picture> {
    let sides: Vec<(String, f64)> = list(v, "sides").iter().filter_map(|i| Some((word(i.get(0)?), i.get(1)?.as_f64()?))).take(2).collect();
    let [a, b] = &sides[..] else { return Err(Fault::Failed("score needs two sides as [name, number]".into())) };
    let (px, unit) = (170.0, text(v, "unit"));
    let counts = [a, b].map(|s| Count { to: s.1, unit: unit.clone(), places: places(s.1) });
    let wide = [0, 1].map(|i| pen.wide(&counts[i].says(1.0), px, SEMIBOLD).max(pen.wide(&[a, b][i].0, 36.0, SEMIBOLD)).max(130.0));
    let far = 110.0;
    let x = [-(far / 2.0 + wide[0] / 2.0), far / 2.0 + wide[1] / 2.0];
    let ahead = if a.1 == b.1 { None } else { Some(usize::from(b.1 > a.1)) };
    let mut words = vec![];
    for (i, c) in counts.iter().enumerate() {
        let behind = ahead.is_some_and(|w| w != i);
        words.push(Word { pale: behind, count: Some(c.clone()), ..plain(c.says(1.0), px, (x[i], 20.0), Side::Middle, 0.25 + i as f64 * 0.12) });
        words.push(Word { pale: behind, ..plain([a, b][i].0.clone(), 36.0, (x[i], 128.0), Side::Middle, 0.45 + i as f64 * 0.12) });
    }
    let (mid, half) = match ahead { Some(i) => ((x[i], 66.0), wide[i] / 2.0), None => ((0.0, -36.0), 26.0) };
    let line: Vec<Spot> = (0..=16).map(|i| { let u = i as f64 / 16.0; (mid.0 + (u - 0.5) * 2.0 * half, mid.1 - (u * std::f64::consts::PI).sin() * if ahead.is_some() { 6.0 } else { 0.0 }) }).collect();
    let (note, mut foot) = (text(v, "note"), 138.0);
    if !note.is_empty() { foot = 196.0; words.push(Word { weight: REGULAR, ..plain(note.clone(), 30.0, ((x[0] - wide[0] / 2.0 + x[1] + wide[1] / 2.0) / 2.0, foot), Side::Middle, 0.8) }) }
    let says = format!("{} {}, {} {}{}{note}", a.0, counts[0].says(1.0), b.0, counts[1].says(1.0), if note.is_empty() { "" } else { ". " });
    Ok(made(What::Lines { of: vec![line], w: 13.0, lives: false }, words, (x[0] - wide[0] / 2.0, 20.0 - px * 0.8, x[1] + wide[1] / 2.0, foot + 10.0), ((0.0, 66.0), 200.0), 0.7, says))
}
fn values(v: &Value) -> Vec<(String, f64)> { list(v, "items").iter().filter_map(|i| Some((word(i.get(0)?), i.get(1)?.as_f64()?))).collect() }
/// The chart of the film: bars of 52 every 118, the longest 365 high, the value above each and the name below.
fn bars(pen: &Pen, v: &Value) -> Result<Picture> {
    let (items, unit) = (values(v), text(v, "unit"));
    let n = items.len();
    if n == 0 { return Err(Fault::Failed("bars needs items".into())) }
    let (high, low) = (items.iter().map(|i| i.1).fold(0.0, f64::max), items.iter().map(|i| i.1).fold(0.0, f64::min));
    let scale = 364.5 / (high - low).max(1e-9);
    // one unit for all: beside the title it is said once, at the values only when it is short
    let titled = v["titled"] == true;
    let says = |v: f64| say(v, if !titled && unit.chars().count() <= 2 { &unit } else { "" });
    let named: f64 = items.iter().map(|(name, _)| name.split_whitespace().map(|w| pen.wide(w, 26.0, REGULAR)).fold(0.0, f64::max).max(pen.wide(name, 26.0, REGULAR).min(150.0))).chain(items.iter().map(|i| pen.wide(&says(i.1), 30.0, SEMIBOLD))).fold(0.0, f64::max);
    let step = 118f64.max(named + 22.0).min(if n > 7 { 150.0 } else { 190.0 });
    let (wide, base) = (52.0, 175.0 - (-low * scale).min(120.0));
    let x: Vec<f64> = (0..n).map(|i| (i as f64 - (n as f64 - 1.0) / 2.0) * step).collect();
    let marked = marked(v, &items);
    let (mut words, mut foot) = (vec![], 0.0f64);
    let top: Vec<f64> = items.iter().map(|i| base - i.1 * scale).collect();
    for (i, (name, value)) in items.iter().enumerate() {
        let when = 0.5 + i as f64 * 0.05;
        words.push(Word { of: Some(i), ..plain(says(*value), 30.0, (x[i], top[i].min(base) - 16.0), Side::Middle, when) });
        for (j, row) in pen.broken(name, 26.0, REGULAR, step - 14.0).into_iter().take(3).enumerate() {
            let y = base.max(top[i]) + 40.0 + j as f64 * 32.0;
            foot = foot.max(y);
            words.push(Word { of: Some(i), weight: REGULAR, ..plain(row, 26.0, (x[i], y), Side::Middle, when) });
        }
    }
    if !titled && unit.chars().count() > 2 { words.push(Word { weight: REGULAR, pale: true, ..plain(unit.clone(), 26.0, (x[0] - wide / 2.0, foot + 44.0), Side::Left, 0.6) }) }
    let line = ((0.0, base - wide / 2.0), (n as f64 - 1.0) / 2.0 * step + 60.0);
    let area = (x[0] - wide / 2.0, base - 364.5 - 30.0, x[n - 1] + wide / 2.0, foot + 10.0);
    let all = items.iter().map(|(n, v)| format!("{n}: {}", say(*v, &unit))).collect::<Vec<_>>().join(", ");
    Ok(made(What::Bars { x, top, foot: vec![], base, wide, marked }, words, area, line, 0.75, format!("Bar chart. {all}")))
}
/// Which of them is meant: by its name or its number.
fn marked(v: &Value, items: &[(String, f64)]) -> Option<usize> {
    let m = &v["mark"];
    if let Some(n) = m.as_u64() { return Some(n as usize).filter(|n| *n < items.len()) }
    let m = m.as_str()?.trim().to_lowercase();
    items.iter().position(|i| i.0.to_lowercase() == m).or_else(|| items.iter().position(|i| !m.is_empty() && i.0.to_lowercase().starts_with(&m)))
}
fn curve(pen: &Pen, v: &Value) -> Result<Picture> {
    let (items, unit) = (values(v), text(v, "unit"));
    let n = items.len();
    if n < 2 { return Err(Fault::Failed("line needs two items at least".into())) }
    let (high, low) = (items.iter().map(|i| i.1).fold(f64::MIN, f64::max), items.iter().map(|i| i.1).fold(f64::MAX, f64::min));
    let (long, tall) = (760.0, 300.0);
    let y = |v: f64| if high > low { 150.0 - (v - low) / (high - low) * tall } else { 0.0 };
    let at: Vec<Spot> = items.iter().enumerate().map(|(i, v)| (-long / 2.0 + long * i as f64 / (n - 1) as f64, y(v.1))).collect();
    let most = items.iter().enumerate().max_by(|a, b| a.1.1.total_cmp(&b.1.1)).map_or(0, |i| i.0);
    let least = items.iter().enumerate().min_by(|a, b| a.1.1.total_cmp(&b.1.1)).map_or(0, |i| i.0);
    let mut words = vec![];
    // both ends, the highest and the lowest have their value, as far as there is room between them
    let mut said: Vec<usize> = vec![];
    for i in [n - 1, 0, most, least] {
        if said.iter().any(|j| (at[*j].0 - at[i].0).abs() < 110.0) { continue }
        said.push(i);
        // on the side where the line is not
        let below = i != most && [i.checked_sub(1), Some(i + 1)].into_iter().flatten().filter_map(|j| items.get(j)).map(|o| o.1 - items[i].1).sum::<f64>() > 0.0;
        words.push(plain(say(items[i].1, &unit), 30.0, (at[i].0, at[i].1 + if below { 46.0 } else { -24.0 }), Side::Middle, 0.5 + 0.3 * i as f64 / n as f64));
    }
    let every = (0..n).step_by(((n as f64 * items.iter().map(|i| pen.wide(&i.0, 26.0, REGULAR)).fold(0.0, f64::max).min(150.0) * 1.25 / long).ceil() as usize).max(1));
    let skies: Vec<Option<Sign>> = list(v, "items").iter().filter(|i| i.get(1).is_some_and(Value::is_number)).enumerate().map(|(i, v)| v.get(2)?.as_str().and_then(|s| sign(s, 46.0, (at.get(i)?.0, 244.0), 0.6 + 0.3 * i as f64 / n as f64, None))).collect();
    let foot = if skies.iter().any(Option::is_some) { 310.0 } else { 240.0 };
    let every: Vec<usize> = every.collect();
    for i in &every { words.push(Word { weight: REGULAR, ..plain(items[*i].0.clone(), 26.0, (at[*i].0, foot), Side::Middle, 0.5 + 0.3 * *i as f64 / n as f64) }) }
    let signs = skies.into_iter().enumerate().filter(|(i, _)| every.contains(i)).filter_map(|s| s.1).collect();
    let all = items.iter().map(|(n, v)| format!("{n}: {}", say(*v, &unit))).collect::<Vec<_>>().join(", ");
    Ok(Picture { signs, ..made(What::Lines { of: vec![at], w: 11.0, lives: false }, words, (-long / 2.0 - 10.0, -212.0, long / 2.0 + 10.0, foot + 10.0), ((0.0, 150.0), long / 2.0), 0.8, format!("Line chart. {all}")) })
}
/// A way from place to place, by their real latitudes and longitudes. The stops come up one after the other.
fn map(pen: &Pen, v: &Value) -> Result<Picture> {
    let geo = |p: &Value| Some((p.get(0)?.as_f64()?, p.get(1)?.as_f64()?));
    let stops: Vec<(String, f64, f64, String)> = list(v, "stops").iter().filter_map(|s| Some((word(s.get(0)?), s.get(1)?.as_f64()?, s.get(2)?.as_f64()?, s.get(3).map(word).unwrap_or_default()))).collect();
    if stops.is_empty() { return Err(Fault::Failed("map needs stops as [name, latitude, longitude]".into())) }
    let mut way: Vec<(f64, f64)> = list(v, "way").iter().filter_map(geo).collect();
    let given = way.len() > 1;
    if !given { way = stops.iter().map(|s| (s.1, s.2)).collect() }
    let every: Vec<(f64, f64)> = way.iter().copied().chain(stops.iter().map(|s| (s.1, s.2))).collect();
    let (mut a, mut o) = ((f64::MAX, f64::MIN), (f64::MAX, f64::MIN));
    for p in &every { a = (a.0.min(p.0), a.1.max(p.0)); o = (o.0.min(p.1), o.1.max(p.1)) }
    let (lat, lon) = ((a.0 + a.1) / 2.0, (o.0 + o.1) / 2.0);
    let round = lat.to_radians().cos().max(0.2);
    let k = (500.0 / (a.1 - a.0).max(0.01)).min(620.0 / ((o.1 - o.0) * round).max(0.01));
    let to = |(a, o): (f64, f64)| ((o - lon) * round * k, (lat - a) * k);
    let line: Vec<Spot> = way.iter().map(|p| to(*p)).collect();
    // from stop to stop it gets soft corners, a way that is known is drawn as it is
    let line = if line.len() > 2 && !given { crate::glass::smooth(&line, 8) } else if line.len() == 1 { vec![(line[0].0 - 6.0, line[0].1), (line[0].0 + 6.0, line[0].1)] } else { line };
    let (mut words, mut white, n) = (vec![], vec![], stops.len());
    let mut rooms: Vec<Area> = vec![];
    for (i, (name, a, o, note)) in stops.iter().enumerate() {
        let (at, when, px) = (to((*a, *o)), 0.75 + i as f64 * 0.28f64.min(2.0 / n as f64), if i == 0 || i + 1 == n { 38.0 } else { 28.0 });
        white.push(Stop { at, r: 11.0, when });
        let (long, more) = (pen.wide(name, px, SEMIBOLD), if note.is_empty() { 0.0 } else { pen.wide(note, px, REGULAR) + 16.0 });
        // right of its stop as in the film, or left of it, whichever is free
        let side = |right: bool| if right { (at.0 + 34.0, at.1 - px * 0.6, at.0 + 34.0 + long + more, at.1 + px * 0.5) } else { (at.0 - 34.0 - long - more, at.1 - px * 0.6, at.0 - 34.0, at.1 + px * 0.5) };
        let crowded = |r: &Area| rooms.iter().filter(|b| r.0 < b.2 && r.2 > b.0 && r.1 < b.3 && r.3 > b.1).count() * 10 + line.windows(2).filter(|w| { let m = ((w[0].0 + w[1].0) / 2.0, (w[0].1 + w[1].1) / 2.0); r.0 < m.0 && m.0 < r.2 && r.1 < m.1 && m.1 < r.3 }).count();
        let room = if crowded(&side(true)) <= crowded(&side(false)) { side(true) } else { side(false) };
        rooms.push(room);
        words.push(plain(name.clone(), px, (room.0, at.1 + 11.0), Side::Left, when));
        if !note.is_empty() { words.push(Word { weight: REGULAR, pale: true, ..plain(note.clone(), px, (room.0 + long + 16.0, at.1 + 11.0), Side::Left, when) }) }
    }
    let b = line.iter().fold((f64::MAX, f64::MAX, f64::MIN, f64::MIN), |b, p| (b.0.min(p.0), b.1.min(p.1), b.2.max(p.0), b.3.max(p.1)));
    let says = format!("A map: {}", stops.iter().map(|s| if s.3.is_empty() { s.0.clone() } else { format!("{} {}", s.0, s.3) }).collect::<Vec<_>>().join(", then "));
    Ok(Picture { stops: white, ..made(What::Lines { of: vec![line], w: 13.0, lives: false }, words, (b.0 - 12.0, b.1 - 12.0, b.2 + 12.0, b.3 + 12.0), ((0.0, 0.0), 170.0), 0.9, says) })
}
/// How much of a whole: a ring that is as far closed, with the number in it.
fn part(v: &Value) -> Picture {
    let (value, of) = (v["value"].as_f64().unwrap_or(0.0), v["of"].as_f64().filter(|o| *o > 0.0).unwrap_or(100.0));
    let unit = v["unit"].as_str().unwrap_or(if v["of"].is_null() { "%" } else { "" });
    let far = (value / of).clamp(0.004, 1.0);
    let ring: Vec<Spot> = (0..=96).map(|i| { let a = (i as f64 / 96.0 * far - 0.25) * std::f64::consts::TAU; (a.cos() * 140.0, a.sin() * 140.0) }).collect();
    let says = if v["of"].is_null() { say(value, unit) } else { format!("{} of {}", say(value, unit), say(of, unit)) };
    let mut words = vec![plain(say(value, unit), 80.0, (0.0, if v["of"].is_null() { 28.0 } else { 14.0 }), Side::Middle, 0.5)];
    if !v["of"].is_null() { words.push(Word { weight: REGULAR, ..plain(format!("of {}", say(of, unit)), 26.0, (0.0, 54.0), Side::Middle, 0.6) }) }
    made(What::Lines { of: vec![ring], w: 26.0, lives: false }, words, (-155.0, -155.0, 155.0, 155.0), ((0.0, 0.0), 170.0), 0.8, says)
}
/// The line stays as the line under the names of the columns.
fn table(pen: &Pen, v: &Value) -> Result<Picture> {
    let rows: Vec<Vec<String>> = list(v, "rows").iter().map(|r| r.as_array().map_or(vec![], |r| r.iter().map(word).collect())).collect();
    let head: Vec<String> = list(v, "columns").iter().map(word).collect();
    let cols = rows.iter().map(Vec::len).max().unwrap_or(0).max(head.len());
    if rows.is_empty() || cols == 0 { return Err(Fault::Failed("a table needs rows".into())) }
    let (px, small, gap) = (28.0, 24.0, 44.0);
    let cells: Vec<Vec<Vec<String>>> = rows.iter().map(|r| (0..cols).map(|c| pen.broken(r.get(c).map_or("", |s| s), px, SEMIBOLD, 340.0)).collect()).collect();
    let wide: Vec<f64> = (0..cols).map(|c| cells.iter().flat_map(|r| &r[c]).map(|s| pen.wide(s, px, SEMIBOLD)).chain(head.get(c).map(|h| pen.wide(h, small, REGULAR))).fold(0.0, f64::max)).collect();
    // numbers stand under each other from the right
    let right: Vec<bool> = (0..cols).map(|c| c > 0 && rows.iter().filter_map(|r| r.get(c)).filter(|s| !s.is_empty()).all(|s| s.chars().filter(char::is_ascii_digit).count() * 2 >= s.chars().filter(|c| !c.is_whitespace()).count())).collect();
    let all = wide.iter().sum::<f64>() + gap * (cols as f64 - 1.0);
    let high: f64 = cells.iter().map(|r| r.iter().map(Vec::len).max().unwrap_or(1) as f64 * 36.0 + 18.0).sum();
    let (left, mut y, mut words) = (-all / 2.0, -(high + 50.0) / 2.0 + 24.0, vec![]);
    let x = |c: usize| left + wide[..c].iter().sum::<f64>() + gap * c as f64;
    let mut put = |text: &str, px: f64, c: usize, y: f64, weight: u32, pale: bool, when: f64| words.push(Word { weight, pale, ..plain(text, px, (x(c) + if right[c] { wide[c] } else { 0.0 }, y), if right[c] { Side::Right } else { Side::Left }, when) });
    for (c, h) in head.iter().enumerate() { put(h, small, c, y, REGULAR, true, 0.4) }
    y += 20.0;
    let line = y;
    y += 46.0;
    for (i, r) in cells.iter().enumerate() {
        for (c, rows) in r.iter().enumerate() { for (j, s) in rows.iter().enumerate() { put(s, px, c, y + j as f64 * 36.0, if c == 0 { SEMIBOLD } else { REGULAR }, false, 0.5 + i as f64 * 0.09) } }
        y += r.iter().map(Vec::len).max().unwrap_or(1) as f64 * 36.0 + 18.0;
    }
    let says = format!("Table. {}", rows.iter().map(|r| r.iter().enumerate().map(|(c, s)| head.get(c).filter(|h| !h.is_empty()).map_or(s.clone(), |h| format!("{h}: {s}"))).collect::<Vec<_>>().join(", ")).collect::<Vec<_>>().join("; "));
    Ok(made(What::Lines { of: vec![vec![(left, line), (left + all, line)]], w: 7.0, lives: false }, words, (left, line - 44.0, left + all, y - 40.0), ((0.0, line), all / 2.0), 0.5, says))
}
/// A photo from this PC. The line opens up and down into its frame, and the photo is inside.
fn photo(v: &Value) -> Result<Picture> {
    let photo = Photo::open(&text(v, "path")).ok_or_else(|| Fault::Failed("that photo could not be opened".into()))?;
    let k = (680.0 / photo.w as f64).min(440.0 / photo.h as f64);
    let (x, y, r) = (photo.w as f64 * k / 2.0, photo.h as f64 * k / 2.0, 12.0);
    // from the middle of the left side over the top to the middle of the right side
    let round = |mid: Spot, from: f64| (0..=6).map(move |i| { let a = (from + i as f64 * 15.0).to_radians(); (mid.0 + r * a.cos(), mid.1 + r * a.sin()) });
    let half: Vec<Spot> = std::iter::once((-x, 0.0)).chain(round((-x + r, -y + r), 180.0)).chain(round((x - r, -y + r), 270.0)).chain([(x, 0.0)]).collect();
    let (way, n) = (Along::new(&half, false), 30);
    // piece by piece above and below, so that every part of the line goes to both
    let piece = |i: usize, s: f64| (0..=4).map(|j| { let p = way.at((i as f64 + j as f64 / 4.0) / n as f64); (p.0, p.1 * s) }).collect::<Vec<Spot>>();
    let of = (0..n).flat_map(|i| [piece(i, 1.0), piece(i, -1.0)]).collect();
    let says = Some(text(v, "says")).filter(|s| !s.is_empty()).unwrap_or("a picture".into());
    Ok(Picture { photo: Some((Arc::new(photo), (-x, -y, x, y))), ..made(What::Lines { of, w: 9.0, lives: false }, vec![], (-x - 5.0, -y - 5.0, x + 5.0, y + 5.0), ((0.0, 0.0), x), 0.7, says) })
}
/// The line stands upright and has a stop for every step.
fn steps(pen: &Pen, v: &Value) -> Result<Picture> {
    let items: Vec<String> = list(v, "items").iter().map(word).collect();
    if items.is_empty() { return Err(Fault::Failed("steps needs items".into())) }
    let (px, most) = (32.0, 620.0);
    let rows: Vec<Vec<String>> = items.iter().map(|i| pen.broken(i, px, SEMIBOLD, most)).collect();
    let wide = rows.iter().flatten().map(|r| pen.wide(r, px, SEMIBOLD)).fold(0.0, f64::max);
    let high = |r: &Vec<String>| r.len() as f64 * 41.0 + 27.0;
    let all: f64 = rows.iter().map(high).sum();
    let (x, mut y, mut words, mut white) = (-(wide + 40.0) / 2.0, -all / 2.0 + 24.0, vec![], vec![]);
    let begin = y;
    let mut end = y;
    for (i, r) in rows.iter().enumerate() {
        let when = 0.6 + i as f64 * 0.2f64.min(1.4 / rows.len() as f64);
        white.push(Stop { at: (x, y), r: 11.0, when });
        for (j, s) in r.iter().enumerate() { words.push(plain(s.clone(), px, (x + 38.0, y + 11.0 + j as f64 * 41.0), Side::Left, when)) }
        end = y;
        y += high(r);
    }
    let line = if items.len() > 1 { vec![(x, begin), (x, end)] } else { vec![(x, begin - 5.0), (x, begin + 5.0)] };
    let says = items.iter().enumerate().map(|(i, s)| format!("{}. {s}", i + 1)).collect::<Vec<_>>().join(" ");
    Ok(Picture { stops: white, ..made(What::Lines { of: vec![line], w: 13.0, lives: false }, words, (x - 12.0, begin - 24.0, x + 38.0 + wide, y - 40.0), ((0.0, 0.0), 170.0), 0.8, says) })
}
/// The line becomes all boxes and arrows at once.
fn flow(pen: &Pen, v: &Value) -> Result<Picture> {
    // laid out already by sketch::card, or as the model gave it
    let items: Vec<Item> = if list(v, "items").is_empty() { sketch::flow(v, 1.0, 1.0, true)? } else {
        list(v, "items").iter().map(|e| Item {
            t: match text(e, "t").as_str() { "rect" => "rect", "ellipse" => "ellipse", "diamond" => "diamond", "triangle" => "triangle", "line" => "line", "text" => "text", _ => "arrow" },
            text: e["text"].as_str().map(Into::into), seg: e["seg"].as_u64().unwrap_or(0) as usize,
            area: e["box"].as_array().map(|b| { let n = |i: usize| b.get(i).and_then(Value::as_f64).unwrap_or(0.0); (n(0), n(1), n(2), n(3)) }),
            points: list(e, "points").iter().filter_map(|p| Some((p.get(0)?.as_f64()?, p.get(1)?.as_f64()?))).collect(), ..Default::default()
        }).collect()
    };
    let k = 1.5;
    let b = sketch::bounds(&items);
    let items = sketch::resize(&items, k, -(b.0 + b.2) / 2.0 * k, -(b.1 + b.3) / 2.0 * k);
    let (mut of, mut words) = (vec![], vec![]);
    for o in &items {
        let line = match (o.t, o.area) {
            ("rect", Some((l, t, r, b))) => crate::glass::rounded(l, t, r, b, 14f64.min((b - t) / 3.0)),
            ("text", _) => vec![],
            _ => sketch::corners(o),
        };
        if o.t == "arrow" && line.len() > 1 {
            let (z, y) = (line[line.len() - 1], line[line.len() - 2]);
            let (a, s) = ((z.1 - y.1).atan2(z.0 - y.0), 15.0);
            of.push(vec![(z.0 - (a - 0.55).cos() * s, z.1 - (a - 0.55).sin() * s), z, (z.0 - (a + 0.55).cos() * s, z.1 - (a + 0.55).sin() * s)]);
        }
        if line.len() > 1 { of.push(line) }
        let Some(says) = o.text.as_ref().filter(|t| !t.is_empty()) else { continue };
        let when = 0.5 + words.len() as f64 * 0.04;
        let (px, at) = match o.area {
            Some(a) => (24.0, ((a.0 + a.2) / 2.0, (a.1 + a.3) / 2.0)),
            None => { let p = &o.points; let i = if o.bent { o.seg.min(p.len().saturating_sub(2)) } else { (p.len() / 2).max(1) - 1 }; (21.0, ((p[i].0 + p[i + 1].0) / 2.0, (p[i].1 + p[i + 1].1) / 2.0)) }
        };
        let rows: Vec<&str> = says.split('\n').collect();
        let n = rows.len() as f64;
        for (i, r) in rows.iter().enumerate() { words.push(Word { cut: o.area.is_none(), ..plain(*r, px, (at.0, at.1 + px * 0.35 + (i as f64 - (n - 1.0) / 2.0) * px * 1.25), Side::Middle, when) }) }
    }
    // no more lines than can be told apart while they move
    of.truncate(64);
    let _ = pen;
    let area = ((b.0 - b.2) / 2.0 * k - 6.0, (b.1 - b.3) / 2.0 * k - 6.0, (b.2 - b.0) / 2.0 * k + 6.0, (b.3 - b.1) / 2.0 * k + 6.0);
    let says = format!("Flowchart. {}", items.iter().filter(|o| o.area.is_some()).filter_map(|o| o.text.as_ref()).map(|t| t.replace('\n', " ")).collect::<Vec<_>>().join(", "));
    Ok(made(What::Lines { of, w: 6.0, lives: false }, words, area, ((0.0, 0.0), 170.0), 0.9, says))
}
