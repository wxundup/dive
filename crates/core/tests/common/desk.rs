//! A pretend PC to work by voice: a text field that takes keys as a real one does, a mouse, windows, and a page that scrolls. Also used by
//! crates/live, which speaks to it.
use std::sync::Arc;

use dive_core::field::Field;
use dive_core::pc::Input;
use dive_core::{Clock, Hearing, Options, Pc};
use dive_types::{Area, Check, Element, Eyes, Fault, Hands, Picture, Result, Value, View, failed, json};
use parking_lot::Mutex;

use super::{DEFAULTS, START, Stage, Virtual, stage_with};

pub struct Is {
    pub log: Vec<(f64, String)>,
    // the field
    pub text: Vec<char>,
    pub at: usize,
    pub from: usize,
    pub tells: bool,
    pub field: bool,
    pub theirs: u64,
    // the rest
    pub mouse: (i32, i32),
    pub all: Vec<Element>,
    pub bar: Vec<Element>,
    pub windows: Vec<(isize, String)>,
    pub front: isize,
    pub screens: Vec<Area>,
    pub page: i32,
    pub stopped: bool,
}
/// The pretend PC.
pub struct Desk {
    pub clock: Arc<Virtual>,
    pub is: Mutex<Is>,
}
impl Desk {
    pub fn new(clock: Arc<Virtual>) -> Arc<Self> {
        let button = |name: &str, x: i32, y: i32| Element::new("button", name, (x, y, x + 80, y + 24), "");
        let all = vec![
            button("Save", 100, 100), button("Cancel", 300, 100), button("Open", 100, 200), button("Open", 300, 200), Element::new("edit", "Name", (100, 300, 400, 324), "value=''"), Element::new("item", "Report", (100, 400, 400, 424), ""), button("Save as", 500, 100),
            Element::new("text", "Some words to read", (100, 500, 400, 520), ""), button("Next", 100, 600), button("Previous", 300, 600), button("Settings", 500, 600), button("Help", 700, 600), button("Print", 900, 600),
        ];
        Arc::new(Self {
            clock,
            is: Mutex::new(Is {
                log: vec![], text: vec![], at: 0, from: 0, tells: true, field: true, theirs: 0, mouse: (500, 500), all, bar: vec![Element::new("button", "Start", (0, 850, 40, 880), "")], windows: vec![(1, "Letter - Writer".into()), (2, "Inbox - Mail".into()), (3, "Holiday - Photos".into())],
                front: 1, screens: vec![(0, 0, 1568, 882), (1568, 0, 3136, 882)], page: 0, stopped: false,
            }),
        })
    }
    pub fn did(&self, what: String) {
        let now = self.clock.now() - START;
        self.is.lock().log.push((now, what));
    }
    /// What was done since this was asked last.
    pub fn done(&self) -> Vec<String> {
        std::mem::take(&mut self.is.lock().log).into_iter().map(|l| l.1).collect()
    }
    pub fn text(&self) -> String {
        self.is.lock().text.iter().collect()
    }
    /// The text with | where the cursor is, and [..] around what is selected.
    pub fn field(&self) -> String {
        let is = self.is.lock();
        let (a, b) = (is.at.min(is.from), is.at.max(is.from));
        let s = |from: usize, to: usize| is.text[from..to].iter().collect::<String>();
        if a == b { format!("{}|{}", s(0, a), s(a, is.text.len())) } else { format!("{}[{}]{}", s(0, a), s(a, b), s(b, is.text.len())) }
    }
    pub fn write(&self, s: &str) {
        let mut is = self.is.lock();
        let (a, b) = (is.at.min(is.from), is.at.max(is.from));
        is.text.splice(a..b, s.chars());
        (is.at, is.from) = (a + s.chars().count(), a + s.chars().count());
    }
    /// A key, as a plain text field takes it. False: it does nothing in one.
    pub fn takes(&self, k: &str) -> bool {
        let mut is = self.is.lock();
        if !is.field {
            return false;
        }
        let (a, b, len) = (is.at.min(is.from), is.at.max(is.from), is.text.len());
        let line = |is: &Is, from: usize| is.text[..from].iter().rposition(|c| *c == '\n').map_or(0, |i| i + 1);
        match k {
            "left" => (is.at, is.from) = if a < b { (a, a) } else { (a.saturating_sub(1), a.saturating_sub(1)) },
            "right" => (is.at, is.from) = if a < b { (b, b) } else { ((b + 1).min(len), (b + 1).min(len)) },
            "shift+left" => is.at = is.at.saturating_sub(1),
            "shift+right" => is.at = (is.at + 1).min(len),
            "backspace" if a < b || a > 0 => {
                let a = if a < b { a } else { a - 1 };
                is.text.drain(a..b);
                (is.at, is.from) = (a, a);
            }
            "backspace" => {}
            "ctrl+a" => (is.from, is.at) = (len, 0),
            "home" | "shift+home" => { is.at = line(&is, is.at); if k == "home" { is.from = is.at } }
            "ctrl+home" => (is.at, is.from) = (0, 0),
            "ctrl+end" => (is.at, is.from) = (len, len),
            "end" => { is.at += is.text[is.at..].iter().position(|c| *c == '\n').unwrap_or(len - is.at); is.from = is.at }
            "ctrl+shift+left" => {
                while is.at > 0 && is.text[is.at - 1] == ' ' { is.at -= 1 }
                while is.at > 0 && is.text[is.at - 1] != ' ' { is.at -= 1 }
            }
            "enter" | "shift+enter" => {
                drop(is);
                self.write("\n");
            }
            _ => return false,
        }
        true
    }
}
impl Hands for Desk {
    fn begin(&self) { self.is.lock().stopped = false }
    fn check(&self) -> Result { if self.stopped() { Err(Fault::Stopped) } else { Ok(()) } }
    fn stop(&self) { self.is.lock().stopped = true }
    fn stopped(&self) -> bool { self.is.lock().stopped }
    fn hold_until(&self, _: f64) {}
    fn held_until(&self) -> f64 { 0.0 }
    fn pause(&self, secs: f64) -> Result { self.clock.sleep(secs); self.check() }
    fn keys(&self, k: &str) -> Result {
        self.check()?;
        if !self.takes(k) { self.did(format!("key {k}")) }
        Ok(())
    }
    fn press(&self, k: &str, times: u32, _: u32) -> Result {
        if k == "☃" { return failed("unknown key") }
        self.did(if times == 1 { format!("press {k}") } else { format!("press {k} x{times}") });
        for _ in 0..times { self.takes(k); }
        Ok(())
    }
    fn type_text(&self, s: &str) -> Result { self.check()?; if !s.is_empty() { self.write(s) } Ok(()) }
    fn click(&self, x: f64, y: f64, button: &str, n: u32, hold: Option<&str>) -> Result {
        self.check()?;
        self.is.lock().mouse = (x as i32, y as i32);
        self.did(format!("{}{button} {n} at {x},{y}", hold.map_or(String::new(), |h| format!("{h}+"))));
        Ok(())
    }
    fn glide(&self, x: f64, y: f64) -> Result { self.check()?; self.is.lock().mouse = (x as i32, y as i32); Ok(()) }
    fn drag(&self, p: &[(f64, f64)], _: &str, _: Option<&str>) -> Result { self.did(format!("drag {},{} to {},{}", p[0].0, p[0].1, p[1].0, p[1].1)); Ok(()) }
    fn scroll(&self, x: f64, y: f64, n: i32) -> Result {
        self.check()?;
        self.is.lock().mouse = (x as i32, y as i32);
        self.did(format!("scroll {n} at {x},{y}"));
        let mut is = self.is.lock();
        is.page = (is.page - n).clamp(0, 100);
        Ok(())
    }
    fn find_app(&self, name: &str, _: bool) -> Option<String> { ["firefox", "writer"].contains(&name.to_lowercase().as_str()).then(|| name.to_lowercase()) }
    fn near(&self, _: &str) -> Vec<String> { vec![] }
    fn open_app(&self, _: &str) -> Result<bool> { Ok(false) }
    fn open_url(&self, _: &str) -> Result { Ok(()) }
    fn show_file(&self, _: &str) -> Result { Ok(()) }
    fn windows(&self) -> Vec<(isize, String)> { self.is.lock().windows.clone() }
    fn find_window(&self, _: &str) -> Option<(isize, String)> { None }
    fn focus(&self, hwnd: isize) -> Result {
        self.did(format!("focus {hwnd}"));
        self.is.lock().front = hwnd;
        Ok(())
    }
    fn to_screen(&self, _: isize, _: Area) -> Result { Ok(()) }
    fn raw_key(&self, k: &str, down: bool) { self.did(format!("{k} {}", if down { "down" } else { "up" })) }
    fn raw_click(&self, _: i32, _: i32) {}
    fn raw_move(&self, _: i32, _: i32) {}
    fn cursor(&self) -> (i32, i32) { self.is.lock().mouse }
}
pub struct Sees(Arc<Desk>);
impl Eyes for Sees {
    fn look(&self, _: f64, _: Option<usize>, _: &[(isize, String)]) -> View {
        self.0.clock.sleep(0.021);
        let is = self.0.is.lock();
        View { hwnd: is.front, title: is.windows.iter().find(|w| w.0 == is.front).map_or(String::new(), |w| w.1.clone()), elements: is.all.clone(), at: self.0.clock.now(), ..Default::default() }
    }
    fn settle(&self, check: Check, _: f64) -> Result { self.0.clock.sleep(0.1); check() }
    fn wait_ready(&self, _: Check, _: f64) -> Result { Ok(()) }
    fn name_at(&self, _: i32, _: i32) -> Option<String> { None }
    fn set_value(&self, x: i32, y: i32, v: &str) -> Result<String> { self.0.did(format!("set {x},{y} to {v}")); Ok(v.into()) }
    /// one gray, another one for each place of the page
    fn grab(&self, _: Area) -> Picture { Picture { w: 1, h: 1, rgb: vec![self.0.is.lock().page as u8; 3] } }
    fn screens(&self) -> Vec<Area> { self.0.is.lock().screens.clone() }
    fn screen_of(&self, _: isize) -> usize { 1 }
    fn front(&self) -> isize { self.0.is.lock().front }
    fn title(&self, hwnd: isize) -> String { self.0.is.lock().windows.iter().find(|w| w.0 == hwnd).map_or(String::new(), |w| w.1.clone()) }
    fn frame(&self, _: isize) -> Option<Area> { Some((0, 0, 1000, 840)) }
    fn process(&self, _: isize) -> String { String::new() }
    fn is_elevated(&self, _: isize) -> bool { false }
    fn dpi(&self, _: isize) -> f64 { 1.0 }
}

pub struct Room {
    pub s: Stage,
    pub pc: Arc<Desk>,
}
impl Room {
    /// cfg: settings that differ from the defaults. ears: others than the pretend ones.
    pub fn new(cfg: Value, ears: Option<Arc<dyn Hearing>>) -> Self {
        Self::with(cfg, ears, |_, _| ())
    }
    pub fn with(cfg: Value, ears: Option<Arc<dyn Hearing>>, more: impl FnOnce(&Arc<super::World>, &mut Options)) -> Self {
        let clock = Virtual::new(START);
        let pc = Desk::new(clock.clone());
        let (a, b) = (pc.clone(), pc.clone());
        let s = stage_with(clock, &DEFAULTS, &json!({"cfg": cfg, "judge_else": "no"}), Arc::new(Value::Null), Arc::new(|_, _| ()), move |w, o| {
            more(w, o);
            let p = o.pc.take().unwrap();
            let (c, d, e, g, h) = (a.clone(), a.clone(), a.clone(), a.clone(), a.clone());
            o.pc = Some(Pc {
                input: Arc::new(move |i| match i {
                    Input::Button(b, down) => c.did(format!("{b} button {}", if down { "down" } else { "up" })),
                    Input::Across(n) => c.did(format!("across {n}")),
                    Input::Tap(k) => c.did(format!("tap {k:#x}")),
                }),
                frame: Arc::new(move |hwnd, how| d.did(format!("{how:?} {hwnd}"))),
                bar: Arc::new(move || e.is.lock().bar.clone()),
                field: Arc::new(move || {
                    let is = g.is.lock();
                    let (from, to) = (is.at.min(is.from), is.at.max(is.from));
                    let s = |a: usize, b: usize| is.text[a..b].iter().collect::<String>();
                    if !is.field { Field::No } else if is.tells { Field::Text { before: s(0, from), chosen: s(from, to), after: s(to, is.text.len()) } } else { Field::Unknown }
                }),
                touched: Arc::new(move || h.is.lock().theirs),
                ..p
            });
            o.hands = Some(a.clone());
            o.eyes = Some(Arc::new(Sees(a)));
            if ears.is_some() {
                o.ears = ears;
            }
        });
        s.w.clock.sleep(0.5);
        Self { s, pc: b }
    }
    /// Says it word by word, with a pause of some seconds for |0.7.
    pub fn say(&self, text: &str) {
        self.s.say(text, false);
        self.wait(0.6);
    }
    pub fn wait(&self, secs: f64) {
        self.s.w.clock.sleep(secs);
    }
    /// Says it and tells what was done.
    pub fn does(&self, text: &str) -> Vec<String> {
        self.pc.done();
        self.say(text);
        self.pc.done()
    }
    /// What stands on the screen.
    pub fn bar(&self) -> String {
        let s = self.s.core.get(|s| s.state.clone());
        format!("{}: {}", s["phase"].as_str().unwrap(), s["text"].as_str().unwrap())
    }
    /// The last thing it said, even if it is gone from the screen.
    pub fn told(&self) -> String {
        self.s.w.log.lock().iter().rev().find(|e| e[1] == "send" && e[2]["type"] == "state" && ["say", "done", "stopped"].contains(&e[2]["phase"].as_str().unwrap())).map(|e| e[2]["text"].as_str().unwrap().to_string()).unwrap_or_default()
    }
    pub fn cues(&self) -> Vec<String> {
        self.s.w.log.lock().iter().filter(|e| e[1] == "cue").map(|e| e[2].as_str().unwrap().to_string()).collect()
    }
    /// What the agent was asked to do.
    pub fn asked(&self) -> Vec<String> {
        self.s.w.log.lock().iter().filter(|e| e[1] == "agent" && e[2] == "run").map(|e| e[3].as_str().unwrap().to_string()).collect()
    }
    pub fn numbers(&self) -> Vec<String> {
        self.s.core.numbers().into_iter().map(|n| format!("{} {}", n.0, n.1)).collect()
    }
}
