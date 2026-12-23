//! Reflexes: what has to happen faster than any model can answer, such as steering a game or clicking the moment something appears.
//!
//! The model writes one small function in Python. Dive runs it here for every new picture of the screen, dozens of times a second, without the model.
//! The function can look at colors, press single keys and click, inside the window it was written for. It cannot do anything else: no files,
//! no network, no imports. That is why it needs no permission first, unlike a script.
mod code;
mod format;
mod interp;
mod look;
mod natives;
mod ops;
mod set;
mod snake;
mod syntax;
mod value;

use std::collections::{HashMap, HashSet, VecDeque};
use std::time::{Duration, Instant};

use dive_types::{Area, Fault, Picture, Result, py};

use interp::Interp;
use value::{Kind, Map, Native, Stop, Ty, Value, refused};

/// Seconds: the most a reflex may run, and without any change after a key was pressed until it counts as over.
pub const LONGEST: f64 = 300.0;
pub const FROZEN: f64 = 2.5;
/// Seconds a tapped key stays down, so that games that look once per picture notice it.
const TAP: f64 = 0.03;
/// What the model reads before it writes a reflex.
pub const MANUAL: &str = include_str!("manual.txt");
pub const NAMES: [&str; 12] = ["black", "gray", "white", "red", "orange", "brown", "yellow", "green", "cyan", "blue", "purple", "pink"];
/// Room for code that calls itself a thousand times, and for text with a lot of brackets.
const STACK: usize = 256 << 20;

/// The keys and the mouse as a reflex uses them: at once, and only while its window is in front.
pub trait Body: Send {
    fn key(&self, name: &str, down: bool);
    fn click(&self, x: f64, y: f64);
    fn move_to(&self, x: f64, y: f64);
    /// An error once they stopped it.
    fn check(&self) -> Result;
    /// False once another window is in front.
    fn front(&self) -> bool;
}
struct Nobody;
impl Body for Nobody {
    fn key(&self, _: &str, _: bool) {}
    fn click(&self, _: f64, _: f64) {}
    fn move_to(&self, _: f64, _: f64) {}
    fn check(&self) -> Result {
        Ok(())
    }
    fn front(&self) -> bool {
        true
    }
}

/// Runs something with a deep stack, since the code of a model can be nested in any way.
fn deep<T: Send>(f: impl FnOnce() -> Result<T> + Send) -> Result<T> {
    std::thread::scope(|s| {
        let t = std::thread::Builder::new().name("reflex".into()).stack_size(STACK).spawn_scoped(s, f).map_err(|e| Fault::Failed(e.to_string()))?;
        t.join().unwrap_or_else(|_| dive_types::failed("the reflex could not be run"))
    })
}
/// The names a reflex can use besides its own.
const KNOWN: [&str; 42] = [
    "abs", "min", "max", "sum", "len", "round", "sorted", "reversed", "enumerate", "zip", "int", "float", "str", "bool", "list", "dict", "set", "tuple", "any", "all", "isinstance", "range", "path", "room", "me", "secs", "print", "cells", "snake", "moving",
    "coming", "gap", "lanes", "share", "find", "color", "press", "hold", "release", "click", "move", "log",
];
/// Checks every part of the code against a short list of what is allowed. The model gets the reason of an error and writes it again.
pub fn allow(text: &str) -> Result {
    deep(|| code::compile(text, &KNOWN).map(|_| ()))
}
/// The color name of a pixel.
pub fn name(rgb: [u8; 3]) -> &'static str {
    NAMES[look::name(rgb) as usize]
}
/// The colored things in a picture with their edges, measured, so that nobody has to guess a color or a place.
pub fn things(px: &Picture) -> String {
    look::things(px, 26)
}

/// Color, where, and the least size, for the speed of blobs
type Seen = (String, Option<[u64; 4]>, u64);

pub struct Reflex<'a> {
    grab: Box<dyn Fn(Area) -> Picture + Send + 'a>,
    body: Box<dyn Body + 'a>,
    to_screen: Box<dyn Fn(f64, f64) -> (f64, f64) + Send + 'a>,
    avoid: Vec<Area>,
    clock: Box<dyn Fn() -> f64 + Send + 'a>,
    sleep: Box<dyn Fn(f64) + Send + 'a>,

    down: Vec<String>,
    /// when to let go of a tapped key
    ups: Vec<(f64, String)>,
    logged: Vec<String>,
    pressed: Vec<(String, u32)>,
    taps: Vec<(f64, String)>,
    rounds: u32,
    /// how many pictures it has seen
    pub looks: u32,
    boards: HashMap<(usize, usize), (i64, i64)>,
    sought: HashSet<&'static str>,
    found: HashSet<&'static str>,
    seen: HashMap<Seen, VecDeque<(f64, Vec<look::Blob>)>>,
    snakes: Vec<((usize, usize), snake::Game)>,
    film: VecDeque<(f64, Picture)>,

    me: Option<[f64; 4]>,
    /// the watched area and the window, in screen pixels
    box_: Area,
    whole: Area,
    zero: (f64, f64),
    scale: f64,
    now: Picture,
    looking: bool,
    at: f64,
    start: f64,
    changed: f64,
    over: f64,
    done: bool,
    /// pictures a second in the last run
    pub rate: f64,
}

impl<'a> Reflex<'a> {
    /// `grab` gives the pixels of a part of the screen, areas and places in screen pixels. `avoid`: areas it must not click.
    pub fn new(grab: Box<dyn Fn(Area) -> Picture + Send + 'a>, body: Box<dyn Body + 'a>, to_screen: Box<dyn Fn(f64, f64) -> (f64, f64) + Send + 'a>, avoid: Vec<Area>) -> Self {
        let began = Instant::now();
        Self {
            grab,
            body,
            to_screen,
            avoid,
            clock: Box::new(move || began.elapsed().as_secs_f64()),
            sleep: Box::new(|s| std::thread::sleep(Duration::from_secs_f64(s))),
            down: vec![],
            ups: vec![],
            logged: vec![],
            pressed: vec![],
            taps: vec![],
            rounds: 0,
            looks: 0,
            boards: HashMap::new(),
            sought: HashSet::new(),
            found: HashSet::new(),
            seen: HashMap::new(),
            snakes: vec![],
            film: VecDeque::new(),
            me: None,
            box_: (0, 0, 0, 0),
            whole: (0, 0, 0, 0),
            zero: (0.0, 0.0),
            scale: 1.0,
            now: Picture::new(1, 1),
            looking: false,
            at: 0.0,
            start: 0.0,
            changed: 0.0,
            over: 0.0,
            done: false,
            rate: 0.0,
        }
    }
    /// Another clock, for tests that have to come out the same every time.
    pub fn with_clock(mut self, clock: Box<dyn Fn() -> f64 + Send + 'a>, sleep: Box<dyn Fn(f64) + Send + 'a>) -> Self {
        (self.clock, self.sleep) = (clock, sleep);
        self
    }
    fn now(&self) -> f64 {
        (self.clock)()
    }

    // --- keys and mouse ----------------------------------------------------------
    fn key_name(&self, key: &str) -> value::Result<String> {
        let key = key.to_lowercase();
        let key = match key.as_str() { "arrowup" => "up", "arrowdown" => "down", "arrowleft" => "left", "arrowright" => "right", " " => "space", k => k };
        let ok = matches!(key, "up" | "down" | "left" | "right" | "space" | "shift") || key.len() == 1 && key.as_bytes()[0].is_ascii_alphanumeric();
        if ok { Ok(key.into()) } else { refused(format!("a reflex cannot press {}", py::repr(key))) }
    }
    fn press(&mut self, key: &str) -> value::Result<()> {
        self.release(key)?;
        self.hold(key)?;
        self.ups.push((self.now() + TAP, self.key_name(key)?));
        Ok(())
    }
    fn hold(&mut self, key: &str) -> value::Result<()> {
        let key = self.key_name(key)?;
        self.ups.retain(|u| u.1 != key);
        if !self.down.contains(&key) {
            self.down.push(key.clone());
            self.count(&key);
            self.taps.push((self.now(), key.clone()));
            self.body.key(&key, true);
        }
        Ok(())
    }
    fn release(&mut self, key: &str) -> value::Result<()> {
        let key = self.key_name(key)?;
        self.let_go(&key);
        Ok(())
    }
    fn let_go(&mut self, key: &str) {
        self.ups.retain(|u| u.1 != key);
        if let Some(i) = self.down.iter().position(|k| k == key) {
            self.down.remove(i);
            self.body.key(key, false);
        }
    }
    fn count(&mut self, what: &str) {
        match self.pressed.iter_mut().find(|p| p.0 == what) {
            Some(p) => p.1 += 1,
            None => self.pressed.push((what.into(), 1)),
        }
    }
    fn spot(&self, x: f64, y: f64) -> value::Result<(f64, f64)> {
        let (x, y) = (self.to_screen)(x, y);
        let (l, t, r, b) = self.whole;
        if !(l as f64 <= x && x < r as f64 && t as f64 <= y && y < b as f64) {
            return refused("a reflex can only use the mouse inside its window");
        }
        Ok((x, y))
    }
    fn click(&mut self, x: f64, y: f64) -> value::Result<()> {
        let (x, y) = self.spot(x, y)?;
        if self.avoid.iter().any(|&(l, t, r, b)| l as f64 <= x && x <= r as f64 && t as f64 <= y && y <= b as f64) {
            return refused("that button sends, buys or deletes something, so a reflex cannot click it");
        }
        self.count("click");
        self.body.click(x, y);
        Ok(())
    }
    fn move_to(&mut self, x: f64, y: f64) -> value::Result<()> {
        let (x, y) = self.spot(x, y)?;
        self.body.move_to(x, y);
        Ok(())
    }

    // --- running -----------------------------------------------------------------
    /// `box_`, `whole`: the watched area and the window, in screen pixels. `secs`: 0 stands for a minute. Returns what happened, in words for the model.
    pub fn run(&mut self, code: &str, box_: Area, secs: f64, whole: Area, me: Option<&[f64]>) -> Result<String> {
        let told = deep(|| self.running(code, box_, secs, whole, me));
        // whatever happened, no key stays down
        for key in self.down.clone() {
            self.let_go(&key);
        }
        told
    }
    fn running(&mut self, code: &str, box_: Area, secs: f64, whole: Area, me: Option<&[f64]>) -> Result<String> {
        let program = code::compile(code, &KNOWN)?;
        self.me = me.and_then(|m| m.try_into().ok());
        self.zero = (self.to_screen)(0.0, 0.0);
        self.scale = ((self.to_screen)(100.0, 0.0).0 - self.zero.0) / 100.0;
        if self.scale == 0.0 {
            self.scale = 1.0;
        }
        self.whole = whole;
        self.box_ = (box_.0.max(whole.0), box_.1.max(whole.1), box_.2.min(whole.2), box_.3.min(whole.3));
        if self.box_.2 - self.box_.0 < 8 || self.box_.3 - self.box_.1 < 8 {
            return dive_types::failed("the box lies outside the window");
        }
        (self.start, self.at, self.looking) = (self.now(), self.now(), false);
        let start = self.start;
        let edges = Value::list(self.me.unwrap_or_default().map(Value::Float).to_vec());
        let known = KNOWN.iter().map(|n| Ty::named(n).map(Value::Type).or_else(|| Native::named(n).map(Value::Native)).unwrap_or_else(|| edges.clone())).collect();
        let words = |s: Box<Stop>| match *s { Stop::Raise(_, w, _) | Stop::Refused(w) | Stop::Over(w) => Fault::Failed(w) };
        let mut run = Interp::new(self, &program, known, edges);
        run.module(&program).map_err(words)?;

        let state = Value::dict(Map::default());
        let end = start + (if secs == 0.0 { 60.0 } else { secs }).min(LONGEST).max(1.0);
        let (mut before, mut changed, mut why) = (vec![], start, "the time was up".to_string());
        run.r.changed = start;
        loop {
            let now = run.r.now();
            if now >= end {
                break;
            }
            run.r.body.check()?;
            if !run.r.body.front() {
                why = "another window came to the front".into();
                break;
            }
            for due in run.r.ups.iter().filter(|u| u.0 <= now).map(|u| u.1.clone()).collect::<Vec<_>>() {
                run.r.let_go(&due);
            }
            run.r.at = now;
            run.r.now = (run.r.grab)(run.r.box_);
            if run.r.now.w == 0 || run.r.now.h == 0 || run.r.now.rgb.len() < run.r.now.w * run.r.now.h * 3 {
                return dive_types::failed("the picture of the screen is empty");
            }
            run.r.looking = true;
            let px = &run.r.now;
            if run.r.film.back().is_none_or(|f| now - f.0 >= 0.1) {
                let shot = thin(px, (py::round(px.w as f64 / 480.0)).max(1) as usize);
                if run.r.film.len() == 50 {
                    run.r.film.pop_front();
                }
                run.r.film.push_back((now, shot));
            }
            let small = thin(&run.r.now, 9).rgb;
            if small != before || run.r.pressed.is_empty() {
                (before, changed) = (small, now);
                run.r.changed = now;
            } else if now - changed > FROZEN {
                why = format!("the picture has not changed for {FROZEN} s, so it may be over");
                break;
            }
            run.r.rounds = 0;
            run.r.looks += 1;
            match run.step(&program, &state) {
                Ok(Value::None | Value::Bool(false)) => (),
                Ok(said) => match ops::str(&said) {
                    Ok(said) => {
                        why = format!("it finished: {}", py::head(&said, 200));
                        break;
                    }
                    Err(s) => { why = failed(*s, true)?; break }
                },
                Err(s) => {
                    if let Stop::Over(w) = *s {
                        why = format!("{w}. The snake helper counted {} eaten", run.r.snakes.iter().map(|s| s.1.ate).max().unwrap_or(0));
                    } else {
                        why = failed(*s, false)?;
                    }
                    break;
                }
            }
            (run.r.sleep)((0.008 - (run.r.now() - now)).max(0.0));
        }
        drop(run);
        for key in self.down.clone() {
            self.let_go(&key);
        }
        Ok(self.report(why, self.now() - start))
    }
    fn report(&mut self, why: String, took: f64) -> String {
        self.over = if why.starts_with("the picture has not") { self.changed } else { self.now() };
        self.done = why.starts_with("it finished");
        self.rate = self.looks as f64 / took.max(0.001);
        let mut most: Vec<&(String, u32)> = self.pressed.iter().collect();
        most.sort_by_key(|p| std::cmp::Reverse(p.1));
        let mut done = most.iter().take(8).map(|(k, n)| format!("{k} {n}")).collect::<Vec<_>>().join(", ");
        if done.is_empty() {
            done = "nothing".into();
        }
        if !self.done && !self.taps.is_empty() {
            let last = &self.taps[self.taps.len().saturating_sub(6)..];
            done += ". Last keys, in seconds before the end: ";
            done += &last.iter().filter(|t| t.0 <= self.over).map(|(t, k)| format!("{k} {:.2}", self.over - t)).collect::<Vec<_>>().join(", ");
        }
        let mut never: Vec<&str> = self.sought.difference(&self.found).copied().collect();
        never.sort_unstable();
        if !never.is_empty() {
            done += &format!(". It looked for {} and never found any", never.join(" and "));
        }
        let logged = if self.logged.is_empty() { String::new() } else { format!(" It logged: [{}]", self.logged.iter().map(|l| py::repr(l)).collect::<Vec<_>>().join(", ")) };
        format!("The reflex ran for {took:.1} s and ended because {why}. It looked {} times and pressed {done}.{logged}", self.looks)
    }

    /// The last moments as one picture, six in all, each with its time. None when there is nothing to learn from them.
    pub fn strip(&self) -> Option<Picture> {
        if self.done || self.film.len() < 3 {
            return None;
        }
        let near = |t: f64| self.film.iter().fold(&self.film[0], |a, f| if (self.over - t - f.0).abs() < (self.over - t - a.0).abs() { f } else { a });
        let shots = [1.5, 1.0, 0.6, 0.3, 0.15, 0.0].map(near);
        let (w, h) = (shots[0].1.w, shots[0].1.h);
        let mut sheet = Picture { w: w * 3 + 8, h: (h + 22) * 2, rgb: vec![255; (w * 3 + 8) * (h + 22) * 2 * 3] };
        for (i, (at, px)) in shots.into_iter().enumerate() {
            let (x, y) = (i % 3 * (w + 4), i / 3 * (h + 22));
            for row in 0..px.h.min(sheet.h - y - 20) {
                let (from, to, n) = (row * px.w * 3, ((y + 20 + row) * sheet.w + x) * 3, px.w.min(sheet.w - x) * 3);
                sheet.rgb[to..to + n].copy_from_slice(&px.rgb[from..from + n]);
            }
            caption(&mut sheet, x + 4, y + 5, &format!("{:.1}", (self.over - at).max(0.0)));
        }
        Some(sheet)
    }
}
/// Every k-th pixel.
fn thin(px: &Picture, k: usize) -> Picture {
    let mut rgb = Vec::with_capacity(px.w.div_ceil(k) * px.h.div_ceil(k) * 3);
    for y in (0..px.h).step_by(k) {
        let row = &px.rgb[y * px.w * 3..(y + 1) * px.w * 3];
        row.as_chunks::<3>().0.iter().step_by(k).for_each(|p| rgb.extend_from_slice(p));
    }
    Picture { w: px.w.div_ceil(k), h: px.h.div_ceil(k), rgb }
}
/// Writes "1.5 s before the end" into white.
fn caption(sheet: &mut Picture, mut x: usize, y: usize, number: &str) {
    const LETTERS: &[u8] = include_bytes!("caption.bin");
    let mut draw = |from: usize, wide: usize, x: usize| {
        for (i, dark) in LETTERS[from..from + wide * 9].iter().enumerate() {
            let (px, py) = (x + i % wide, y + i / wide);
            if px < sheet.w && py < sheet.h {
                let at = (py * sheet.w + px) * 3;
                sheet.rgb[at..at + 3].iter_mut().for_each(|c| *c = (*c).min(255 - dark));
            }
        }
    };
    for c in number.bytes() {
        let sign = if c == b'.' { 10 } else { (c - b'0') as usize };
        draw(sign * 72, 8, x);
        x += if c == b'.' { 2 } else { 6 };
    }
    draw(11 * 72, 80, x);
}
/// The words for an error in the code. What Python would not have caught there ends the run.
fn failed(s: Stop, outside: bool) -> Result<String> {
    match s {
        Stop::Raise(Kind::RuntimeError, w, _) | Stop::Refused(w) | Stop::Over(w) => dive_types::failed(w),
        Stop::Raise(kind, w, line) => Ok(format!("the code failed with {}: {}{}", kind.name(), py::head(&w, 150), if line > 0 && !outside { format!(" in line {line}") } else { String::new() })),
    }
}
