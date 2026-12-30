//! A made-up clock and stand-ins for everything around the core, the same as in tests/golden/core.py and core_clock.py.
#![allow(dead_code)]
pub mod desk;

use std::cell::Cell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::SeqCst};
use std::sync::{Arc, OnceLock, Weak};

use dive_background::{Job, Setup, Step, name_of};
use dive_core::clock::Guest;
use dive_core::{Clock, Core, Hearing, Mind, Options, Pc, Work};
use dive_core::Cue;
use dive_ears::voice::Speaker;
use dive_types::{Area, Check, Element, Eyes, Fault, Hands, Map, Picture, Result, Value, View, failed, json};
use parking_lot::{Condvar, Mutex};

// --- the clock -------------------------------------------------------------------
#[derive(PartialEq)]
enum Is {
    Ready(u64),
    Waiting { at: f64, seen: u64, n: u64 },
}
struct Sched {
    now: f64,
    rings: u64,
    n: u64,
    me: u64,
    all: HashMap<u64, Is>,
}
/// Time only passes when every thread waits, and one thread runs at a time, in a fixed order.
pub struct Virtual {
    s: Mutex<Sched>,
    turn: Condvar,
    ids: AtomicU64,
    pub waits: AtomicU64,
    free: Option<(std::time::Instant, f64)>,
}
thread_local!(static ME: Cell<u64> = const { Cell::new(0) });
impl Virtual {
    /// The calling thread is the first one.
    pub fn new(start: f64) -> Arc<Self> {
        ME.set(1);
        Arc::new(Self { s: Mutex::new(Sched { now: start, rings: 0, n: 0, me: 1, all: HashMap::from([(1, Is::Ready(0))]) }), turn: Condvar::new(), ids: 2.into(), waits: 0.into(), free: None })
    }
    /// Real time, only so many times faster, and threads that run side by side as they like.
    pub fn free(start: f64, speed: f64) -> Arc<Self> {
        let mut c = Arc::into_inner(Self::new(start)).unwrap();
        c.free = Some((std::time::Instant::now(), speed));
        Arc::new(c)
    }
    fn next(&self, s: &mut Sched) {
        let ready = |s: &Sched| s.all.iter().filter_map(|(id, is)| if let Is::Ready(n) = is { Some((*n, *id)) } else { None }).min();
        if ready(s).is_none() {
            let first = s.all.iter().filter_map(|(id, is)| if let Is::Waiting { at, n, .. } = is { Some((*at, *n, *id)) } else { None }).min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
            if let Some((at, n, id)) = first.filter(|f| f.0.is_finite()) {
                s.now = s.now.max(at);
                s.all.insert(id, Is::Ready(n));
            }
        }
        s.me = ready(s).map_or(0, |r| r.1);
        self.turn.notify_all();
    }
    fn mine(&self, s: &mut parking_lot::MutexGuard<Sched>, id: u64) {
        while s.me != id {
            assert!(!self.turn.wait_for(s, std::time::Duration::from_secs(20)).timed_out(), "everybody waits for something that never comes: {} is on", s.me);
        }
    }
    pub fn sleep(&self, secs: f64) {
        self.wait(self.now() + secs.max(0.0), u64::MAX);
    }
}
impl Clock for Virtual {
    fn now(&self) -> f64 {
        let now = self.s.lock().now;
        self.free.map_or(now, |(began, speed)| now + began.elapsed().as_secs_f64() * speed)
    }
    fn rings(&self) -> u64 {
        self.s.lock().rings
    }
    fn ring(&self) {
        let mut s = self.s.lock();
        s.rings += 1;
        let rings = s.rings;
        for is in s.all.values_mut() {
            if let Is::Waiting { seen, n, .. } = is && *seen < rings {
                *is = Is::Ready(*n);
            }
        }
        if self.free.is_some() {
            self.turn.notify_all();
        }
    }
    fn wait(&self, at: f64, seen: u64) {
        if let Some((_, speed)) = self.free {
            self.waits.fetch_add(1, SeqCst);
            if seen == u64::MAX {
                return std::thread::sleep(std::time::Duration::from_secs_f64((at - self.now()).max(0.0) / speed));
            }
            loop {
                let left = at - self.now();
                let mut s = self.s.lock();
                if s.rings > seen || left <= 0.0 {
                    return;
                }
                self.turn.wait_for(&mut s, std::time::Duration::from_secs_f64((left / speed).min(3600.0)));
            }
        }
        let mut s = self.s.lock();
        if s.rings > seen || s.now >= at {
            return;
        }
        self.waits.fetch_add(1, SeqCst);
        let id = ME.get();
        s.n += 1;
        let n = s.n;
        s.all.insert(id, Is::Waiting { at, seen, n });
        self.next(&mut s);
        self.mine(&mut s, id);
    }
    fn guest(&self) -> Option<Box<dyn Guest>> {
        if self.free.is_some() {
            return None;
        }
        let id = self.ids.fetch_add(1, SeqCst);
        let mut s = self.s.lock();
        s.n += 1;
        let n = s.n;
        s.all.insert(id, Is::Ready(n));
        Some(Box::new(Ticket(clock_of(self), id)))
    }
}
struct Ticket(*const Virtual, u64);
// the tests keep the clock until every thread has ended
unsafe impl Send for Ticket {}
fn clock_of(c: &Virtual) -> *const Virtual {
    c
}
impl Guest for Ticket {
    fn enter(&self) {
        ME.set(self.1);
        let clock = unsafe { &*self.0 };
        clock.mine(&mut clock.s.lock(), self.1);
    }
}
impl Drop for Ticket {
    fn drop(&mut self) {
        let clock = unsafe { &*self.0 };
        let mut s = clock.s.lock();
        s.all.remove(&self.1);
        if s.me == self.1 {
            clock.next(&mut s);
        }
    }
}

// --- the world of a talk -------------------------------------------------------------
pub struct World {
    pub clock: Arc<Virtual>,
    pub start: f64,
    pub now: Mutex<Value>,
    pub log: Mutex<Vec<Value>>,
    pub fast: Arc<Value>,
    pub missing: Mutex<Vec<String>>,
    pub core: OnceLock<Weak<Core>>,
    pub off: AtomicBool,
    pub ran: Mutex<Option<std::time::Instant>>,
}
impl World {
    pub fn note(&self, who: &str, what: &[Value]) {
        if !self.off.load(SeqCst) {
            let mut e = vec![json!(((self.clock.now() - self.start) * 1000.0).round() / 1000.0), json!(who)];
            e.extend_from_slice(what);
            self.log.lock().push(Value::Array(e));
        }
    }
    pub fn at(&self, k: &str) -> Value {
        self.now.lock()[k].clone()
    }
    fn num(&self, k: &str) -> f64 {
        self.at(k).as_f64().unwrap_or(0.0)
    }
    fn is(&self, k: &str) -> bool {
        self.at(k) == true
    }
    pub fn core(&self) -> Arc<Core> {
        self.core.get().unwrap().upgrade().unwrap()
    }
    /// The first of [part, answer] whose part is in the text.
    fn first(&self, k: &str, text: &str) -> Option<Value> {
        self.at(k).as_array()?.iter().find(|p| text.contains(p[0].as_str().unwrap())).map(|p| p[1].clone())
    }
    pub fn view(&self) -> View {
        let front = self.at("front");
        let s = |v: &Value| v.as_str().unwrap().to_string();
        View {
            title: s(&front[0]), hwnd: self.num("hwnd") as isize, at: self.clock.now(), selected: s(&self.at("selected")),
            elements: front[1].as_array().unwrap().iter().enumerate().map(|(i, e)| Element::new(&s(&e[0]), &s(&e[1]), (10, 30 * i as i32, 300, 30 * i as i32 + 20), &s(&e[2]))).collect(),
            ..Default::default()
        }
    }
}

pub struct FakeHands {
    pub w: Arc<World>,
    stopped: AtomicBool,
    held: Mutex<f64>,
}
impl FakeHands {
    pub fn new(w: Arc<World>) -> Arc<Self> {
        Arc::new(Self { w, stopped: false.into(), held: Mutex::new(0.0) })
    }
}
impl World {
    pub fn new(clock: Arc<Virtual>, now: Value, fast: Arc<Value>) -> Arc<Self> {
        Arc::new(World { clock, start: START, now: Mutex::new(now), log: Mutex::default(), fast, missing: Mutex::default(), core: OnceLock::new(), off: false.into(), ran: Mutex::default() })
    }
}
impl Hands for FakeHands {
    fn begin(&self) { self.stopped.store(false, SeqCst) }
    fn check(&self) -> Result { if self.stopped() { Err(Fault::Stopped) } else { Ok(()) } }
    fn stop(&self) { self.stopped.store(true, SeqCst) }
    fn stopped(&self) -> bool { self.stopped.load(SeqCst) }
    fn hold_until(&self, at: f64) {
        if (at != 0.0) != (std::mem::replace(&mut *self.held.lock(), at) != 0.0) {
            self.w.note("hands", &[json!(if at != 0.0 { "hold" } else { "release" })]);
        }
    }
    fn held_until(&self) -> f64 { *self.held.lock() }
    fn aside(&self) -> isize { self.w.num("aside") as isize }
    fn locked(&self) -> bool { self.w.now.lock().get("locked") == Some(&json!(true)) }
    fn left(&self) -> isize { self.w.num("left") as isize }
    fn begin_in(&self, hwnd: isize) -> bool {
        if self.w.at("front")[0] == "Letter" { self.w.note("hands", &[json!("begin in"), json!(hwnd)]); }
        self.w.at("front")[0] == "Letter"
    }
    fn step_aside(&self) -> bool {
        let at = self.w.num("hwnd");
        self.w.now.lock()["aside"] = json!(at);
        self.w.core().stepped_aside(at as isize);
        true
    }
    fn pause(&self, _: f64) -> Result { Ok(()) }
    fn keys(&self, _: &str) -> Result { Ok(()) }
    fn press(&self, _: &str, _: u32, _: u32) -> Result { Ok(()) }
    fn type_text(&self, _: &str) -> Result { Ok(()) }
    fn click(&self, x: f64, y: f64, _: &str, _: u32, _: Option<&str>) -> Result {
        self.check()?;
        self.w.note("hands", &[json!("click"), json!(x), json!(y)]);
        Ok(())
    }
    fn glide(&self, _: f64, _: f64) -> Result { Ok(()) }
    fn drag(&self, _: &[(f64, f64)], _: &str, _: Option<&str>) -> Result { Ok(()) }
    fn scroll(&self, _: f64, _: f64, _: i32) -> Result { Ok(()) }
    fn find_app(&self, name: &str, _: bool) -> Option<String> { APPS.contains(&name.to_lowercase().as_str()).then(|| name.to_lowercase()) }
    fn near(&self, _: &str) -> Vec<String> { vec![] }
    fn open_app(&self, _: &str) -> Result<bool> { Ok(false) }
    fn open_url(&self, _: &str) -> Result { Ok(()) }
    fn show_file(&self, path: &str) -> Result {
        self.w.note("hands", &[json!("show_file"), json!(dated(&Path::new(path).file_name().unwrap().to_string_lossy()))]);
        Ok(())
    }
    fn windows(&self) -> Vec<(isize, String)> {
        let came = self.w.at("came").as_str().map(|t| (9, t.to_string()));
        came.into_iter().chain([(1, self.w.at("front")[0].as_str().unwrap().into()), (2, "Inbox - Mail".into())]).collect()
    }
    fn find_window(&self, _: &str) -> Option<(isize, String)> { None }
    fn focus(&self, hwnd: isize) -> Result {
        self.w.note("hands", &[json!("focus"), json!(hwnd)]);
        if self.w.is("gone") { failed("no") } else { Ok(()) }
    }
    fn to_screen(&self, _: isize, _: Area) -> Result { Ok(()) }
    fn raw_key(&self, _: &str, _: bool) {}
    fn raw_click(&self, _: i32, _: i32) {}
    fn raw_move(&self, _: i32, _: i32) {}
    fn cursor(&self) -> (i32, i32) {
        let c = self.w.at("cursor");
        (c[0].as_i64().unwrap() as i32, c[1].as_i64().unwrap() as i32)
    }
}
pub const APPS: [&str; 5] = ["notepad", "calculator", "discord", "firefox", "spotify"];

pub struct FakeEyes(pub Arc<World>);
impl Eyes for FakeEyes {
    fn look(&self, _: f64, _: Option<usize>, _: &[(isize, String)]) -> View {
        self.0.clock.sleep(0.021);
        self.0.view()
    }
    fn settle(&self, _: Check, _: f64) -> Result { Ok(()) }
    fn wait_ready(&self, _: Check, _: f64) -> Result { Ok(()) }
    fn name_at(&self, _: i32, _: i32) -> Option<String> { None }
    fn set_value(&self, _: i32, _: i32, _: &str) -> Result<String> { Ok(String::new()) }
    fn grab(&self, _: Area) -> Picture { Picture::new(1, 1) }
    fn screens(&self) -> Vec<Area> { vec![(0, 0, 1568, 882)] }
    fn screen_of(&self, _: isize) -> usize { 1 }
    fn front(&self) -> isize { self.0.num("hwnd") as isize }
    fn title(&self, _: isize) -> String { self.0.at("title").as_str().unwrap_or("").into() }
    fn frame(&self, _: isize) -> Option<Area> { None }
    fn process(&self, _: isize) -> String { String::new() }
    fn is_elevated(&self, _: isize) -> bool { false }
    fn dpi(&self, _: isize) -> f64 { 1.0 }
}

#[derive(Default)]
pub struct Thinks {
    level: String,
    gpt: String,
    named: bool,
    by_name: bool,
    again: String,
    mended: String,
    talking: bool,
    stopped: bool,
    pub steers: Vec<String>,
    pub aside: Vec<String>,
    pub recent: Vec<String>,
    log: Vec<(f64, Value)>,
    card: Option<Value>,
    sent: bool,
    refused: bool,
    pub brief: String,
    pub ink: Vec<String>,
    passed: Option<bool>,
}
/// Stands in for the agent. What it does with a command is in the talk.
pub struct FakeMind {
    /// 0: the task. Others work beside it, see side.rs
    pub id: u64,
    pub w: Arc<World>,
    pub hands: Arc<FakeHands>,
    pub s: Mutex<Thinks>,
    /// answers a question with these instructions, None leaves it to the rest
    pub asks: Mutex<Option<Asks>>,
}
pub type Asks = Arc<dyn Fn(&str, &str) -> Option<String> + Send + Sync>;
enum End {
    Says(String),
    Card(String, Value),
    Fails(String),
    Ignored,
    GoesOn,
}
impl FakeMind {
    pub fn new(id: u64, w: Arc<World>, hands: Arc<FakeHands>) -> Arc<Self> {
        Arc::new(Self { id, w, hands, s: Mutex::new(Thinks { level: "quick".into(), named: true, by_name: true, ..Default::default() }), asks: Mutex::default() })
    }
    fn how(&self) -> Vec<Value> {
        let s = self.s.lock();
        vec![json!(s.level), json!(s.named), json!(s.by_name), json!(s.again), json!(s.mended)]
    }
    fn note(&self, what: &str, more: Vec<Value>) {
        let who = if self.id == 0 { "agent".to_string() } else { format!("side{}", self.id) };
        self.w.note(&who, &[vec![json!(what)], more].concat());
    }
    fn pause(&self, secs: f64) -> Result {
        let end = self.w.clock.now() + secs;
        loop {
            if self.s.lock().stopped {
                return Err(Fault::Stopped);
            }
            let left = end - self.w.clock.now();
            if left <= 1e-6 {
                return Ok(());
            }
            self.w.clock.sleep(left.min(0.01));
        }
    }
    fn play(&self, text: &str) -> Result<End> {
        let core = self.w.core();
        let plan = self.w.first("plans", &text.to_lowercase()).unwrap_or_else(|| self.w.at("plan"));
        let s = |v: &Value| v.as_str().unwrap_or("").to_string();
        for op in plan.as_array().unwrap() {
            match op[0].as_str().unwrap() {
                "do" => {
                    self.pause(op[1].as_f64().unwrap())?;
                    if let Some(a) = op.get(4) {
                        self.s.lock().log.push((self.w.clock.now(), a.clone()));
                    }
                    if self.id == 0 { core.on_step(&s(&op[2]), &s(&op[3])) } else { core.side_step(self.id, &s(&op[2]), &s(&op[3])) }
                }
                "ask" => {
                    self.pause(0.1)?;
                    if core.confirm_by(self.id, &s(&op[1]), &s(&op[2]), None, &|| false) != Some(true) {
                        if !self.s.lock().steers.is_empty() {
                            return Ok(End::GoesOn);
                        }
                        self.s.lock().refused = true;
                        return Err(Fault::Stopped);
                    }
                    self.pause(0.0)?;
                }
                "when" => core.quiet.when(&s(&op[1]), &s(&op[2]), 7, &s(&self.w.at("front")[0]))?,
                "research" => {
                    self.s.lock().sent = true;
                    core.research(&s(&op[1]), &s(&op[2]), op[3] == true);
                }
                "wake" => {
                    core.call_me(&s(&op[1]), op[2] == true);
                }
                "mark" => {
                    if self.id != 0 {
                        self.s.lock().ink.push("circle".into());
                    }
                    core.cue(Cue { k: "mark".into(), ..Default::default() });
                }
                "pass" => {
                    self.s.lock().passed = Some(op[1] == true);
                    return Ok(End::Ignored);
                }
                "limits" => core.on_limits(op[1].clone()),
                "fail" => return Ok(End::Fails(s(&op[1]))),
                "ignored" => return Ok(End::Ignored),
                "card" => return Ok(End::Card(s(&op[1]), op[2].clone())),
                "end" => return Ok(End::Says(s(&op[1]))),
                x => panic!("{x}"),
            }
        }
        Ok(End::Says("Done".into()))
    }
}
impl Mind for FakeMind {
    fn run(&self, command: &str, view: Option<View>) -> Result<Option<String>> {
        self.w.ran.lock().get_or_insert_with(std::time::Instant::now);
        let mut what = vec![json!(command), json!(view.map(|v| v.title))];
        what.extend(self.how());
        let aside = std::mem::take(&mut self.s.lock().aside);
        what.push(json!(aside));
        self.note("run", what);
        {
            let mut s = self.s.lock();
            (s.stopped, s.refused, s.card, s.sent, s.passed) = (false, false, None, false, None);
            s.log.clear();
            s.recent.push(command.into());
        }
        self.hands.stopped.store(false, SeqCst);
        let mut text = command.to_string();
        let end = loop {
            let end = self.play(&text)?;
            while self.talking() {
                self.pause(0.01)?;
            }
            if self.w.is("deaf") && !matches!(end, End::GoesOn) || self.s.lock().steers.is_empty() {
                break end;
            }
            text = self.take_steers().join(" ");
            self.note("goes on", vec![json!(text)]);
        };
        match end {
            End::Says(t) => Ok(Some(t)),
            End::Card(t, card) => {
                self.s.lock().card = Some(card);
                Ok(Some(t))
            }
            End::Fails(t) => Err(Fault::Failed(t)),
            End::Ignored => Ok(None),
            End::GoesOn => Ok(Some("Done".into())),
        }
    }
    fn guess(&self, command: &str, view: &View, early: bool) {
        self.note("guess", [vec![json!(command), json!(view.title), json!(early)], self.how()].concat());
    }
    fn steer(&self, text: &str) {
        self.note("steer", [vec![json!(text)], self.how()].concat());
        self.s.lock().steers.push(text.into());
    }
    fn hear(&self, text: &str, last: bool) {
        self.note("hear", [vec![json!(text), json!(last)], self.how()].concat());
        self.s.lock().steers.push(text.into());
    }
    fn speaking(&self, on: bool) {
        if std::mem::replace(&mut self.s.lock().talking, on) != on {
            self.note("speaking", vec![json!(on)]);
        }
    }
    fn talking(&self) -> bool { self.s.lock().talking }
    fn stop(&self) {
        self.note("stop", vec![]);
        self.s.lock().stopped = true;
        self.hands.stop();
    }
    fn take_steers(&self) -> Vec<String> { std::mem::take(&mut self.s.lock().steers) }
    fn close(&self) {
        self.s.lock().stopped = true;
        if self.id != 0 {
            self.note("close", vec![]);
        }
    }
    fn hands(&self) -> Arc<dyn Hands> { self.hands.clone() }
    fn set_brief(&self, line: &str) { self.s.lock().brief = line.into() }
    fn passed(&self) -> Option<bool> { self.s.lock().passed }
    fn heard_beside(&self, line: &str) { self.note("heard beside", vec![json!(line)]) }
    fn ink(&self) -> Vec<String> { self.s.lock().ink.clone() }
    fn named(&self) -> bool { self.s.lock().named }
    fn by_name(&self) -> bool { self.s.lock().by_name }
    fn use_model(&self, model: &str, _: &str, fast: bool) { self.note("use", vec![json!(model), json!(fast)]) }
    fn forget_small(&self) {}
    fn has_brain(&self) -> bool { true }
    fn who_for(&self, text: &str, prompt: &str) -> Result<String> {
        let asks = self.asks.lock().clone();
        if let Some(a) = asks.and_then(|f| f(prompt, text)) {
            self.w.clock.sleep(0.8);
            return Ok(a);
        }
        if prompt == dive_words::list::PROMPT {
            self.w.clock.sleep(self.w.num("listener_takes"));
            // the last piece that ends with one of the things the test calls finished
            let done = |l: &&str| self.w.at("finished").as_array().is_some_and(|all| all.iter().any(|f| l.trim_end_matches([',', '.']).ends_with(f.as_str().unwrap())));
            return Ok(text.lines().filter(|l| l.starts_with(|c: char| c.is_ascii_digit()) && !l.contains("(still being said)")).rfind(done).map_or("0", |l| l.split(':').next().unwrap()).into());
        }
        let judge = prompt == dive_words::judge::PROMPT;
        self.note("who_for", vec![json!(text), json!(if judge { "judge" } else { "holds" })]);
        self.w.clock.sleep(self.w.num("judge_takes"));
        if judge {
            let words = text.split('\n').next_back().unwrap().to_lowercase();
            let newest = text.split('\n').rfind(|l| l.starts_with("Newest words")).unwrap_or("").to_lowercase(); // right after a task they are not the last line
            let said = self.w.first("newest", &newest).or_else(|| self.w.first("judge", &words)).unwrap_or_else(|| self.w.at("judge_else"));
            return said.as_str().filter(|s| !s.is_empty()).map(Into::into).ok_or(Fault::Failed("no model".into()));
        }
        match self.w.at("true").as_str() {
            Some(t) => Ok(if text.split_once('\n').unwrap().1.contains(t) { "yes" } else { "no" }.into()),
            None => failed("no model"),
        }
    }
    fn listens(&self) -> bool { self.w.is("listens") }
    fn answer_to(&self, text: &str) -> Result<String> {
        self.note("answer_to", vec![json!(text)]);
        self.w.clock.sleep(self.w.num("reply_takes"));
        let words = text.split('\n').next_back().unwrap().to_lowercase();
        self.w.first("replies", &words).and_then(|v| v.as_str().map(Into::into)).ok_or(Fault::Failed("no model".into()))
    }
    fn ready_to_ask(&self) { self.note("ready_to_ask", vec![]) }
    fn ask_once(&self, system: &str, text: &str) -> Result<String> {
        self.note("ask_once", vec![]);
        self.w.clock.sleep(1.13);
        let asks = self.asks.lock().clone();
        Ok(asks.and_then(|f| f(system, text)).unwrap_or_default())
    }
    fn research(&self, question: &str, step: Box<dyn Fn(&str, &str) + Send + Sync>, stop: Check) -> Result<Value> {
        self.note("research", vec![json!(question)]);
        for (secs, text, kind) in [(0.52, format!("Search {question}"), "search"), (0.93, "Read example.org".into(), "read")] {
            self.w.clock.sleep(secs);
            stop()?;
            step(&text, kind);
        }
        self.w.clock.sleep(1.07);
        stop()?;
        if question.contains("nowhere") {
            return failed("The research found no pages it could use");
        }
        Ok(json!({"title": format!("About {question}"), "answer": format!("It is {question}, mostly."), "findings": [{"head": "First", "text": "One thing.", "sources": [1]}], "unsure": [], "sources": [{"url": "https://example.org/a", "title": "A", "who": "Example", "year": "2025", "read": true}], "chart": null, "diagram": null}))
    }
    fn renamed(&self) { self.note("renamed", vec![]) }
    fn learn_about(&self, question: &str, found: &str, asked: &str) { self.note("learn_about", vec![json!(question), json!(found), json!(asked)]) }
    fn say_first(&self, line: &str, why: &str, yes: &str) { self.note("say_first", vec![json!(line), json!(why), json!(yes)]) }
    fn messaging(&self) -> bool { self.w.is("chat") }
    fn fast_actions(&self, command: &str, view: Option<&View>) -> Option<Vec<Value>> {
        if self.w.fast.is_null() {
            return dive_agent::fast_actions(command, &*self.hands, view); // a test without data from Python
        }
        let key = format!("{command}|{}", view.map_or("-", |v| &v.title));
        match self.w.fast.get(&key) {
            Some(got) => got.as_array().cloned(),
            None => {
                self.w.missing.lock().push(key);
                None
            }
        }
    }
    fn only_brings_up(&self, command: &str) -> bool { self.w.at("brings").as_str() == Some(command.to_lowercase().as_str()) }
    fn open_now(&self, app: &str) -> Option<(isize, isize)> { self.only_brings_up(&format!("open {app}")).then_some((2, 1)) }
    fn back_now(&self, _was: (isize, isize)) { self.note("back_now", vec![]) }
    fn switch_back(&self, command: &str) -> bool {
        let there = self.only_brings_up(command);
        if there { self.note("switch back", vec![]) }
        there
    }
    fn level(&self) -> String { self.s.lock().level.clone() }
    fn set_level(&self, level: &str) { self.s.lock().level = level.into() }
    fn gpt(&self) -> String { self.s.lock().gpt.clone() }
    fn set_gpt(&self, gpt: &str) { self.s.lock().gpt = gpt.into() }
    fn set_named(&self, on: bool) { self.s.lock().named = on }
    fn set_by_name(&self, on: bool) { self.s.lock().by_name = on }
    fn again(&self) -> String { self.s.lock().again.clone() }
    fn set_again(&self, text: &str) { self.s.lock().again = text.into() }
    fn mended(&self) -> String { self.s.lock().mended.clone() }
    fn set_mended(&self, line: &str) { self.s.lock().mended = line.into() }
    fn set_tentative(&self, text: &str) { self.note("tentative", vec![json!(text)]) }
    fn push_aside(&self, line: &str) {
        self.note("aside", vec![json!(line)]);
        self.s.lock().aside.push(line.into());
    }
    fn push_later(&self, text: &str) { self.note("later", vec![json!(text)]) }
    fn recent(&self) -> Vec<String> { self.s.lock().recent.clone() }
    fn set_ink(&self, _: Vec<String>) { self.note("ink", vec![json!([])]) }
    fn set_kept(&self, line: &str) { self.note("kept", vec![json!(line)]) }
    fn card(&self) -> Option<Value> { self.s.lock().card.clone() }
    fn sent(&self) -> bool { self.s.lock().sent }
    fn refused(&self) -> bool { self.s.lock().refused }
    fn log(&self) -> Vec<(f64, Value)> { self.s.lock().log.clone() }
    fn commands(&self) -> Map<String, Value> { Map::new() }
    fn forget_command(&self, name: &str) -> Result {
        self.note("forget", vec![json!(name)]);
        Ok(())
    }
}

pub struct FakeEars {
    pub w: Arc<World>,
    pub other: Mutex<String>,
}
impl Hearing for FakeEars {
    fn listen(&self, on: bool) { self.w.note("ears", &[json!("listen"), json!(on)]) }
    fn hold(&self, down: bool) { self.w.note("ears", &[json!("hold"), json!(down)]) }
    fn set_mic(&self, mic: Option<String>) { self.w.note("ears", &[json!("mic"), json!(mic)]) }
    fn set_expecting(&self, on: bool) { self.w.note("ears", &[json!("expecting"), json!(on)]) }
    fn other(&self) -> String { self.other.lock().clone() }
    fn speaker(&self) -> Speaker { match self.w.at("speaker").as_str() { Some("another") => Speaker::Another, Some("theirs") => Speaker::Theirs, Some("unsure") => Speaker::Unsure, Some("not caller") => Speaker::NotCaller, _ => Speaker::Unknown } }
    fn done(&self) -> f64 { self.w.num("done") }
    fn doubtful(&self) -> bool { self.w.at("doubtful") == true }
    fn others(&self) -> Vec<String> { let one = self.other.lock().clone(); self.w.at("others").as_array().map_or(vec![one], |a| a.iter().filter_map(|o| o.as_str().map(String::from)).collect()) }
    fn knows(&self, word: &str) -> bool { ["dive", "computer", "hello", "friday"].contains(&word) }
}

/// Stands in for the jobs in the background. What a job does is in the talk.
pub struct FakeJobs {
    pub w: Arc<World>,
    set: Setup,
    all: Mutex<Vec<Job>>,
    closed: AtomicBool,
    me: OnceLock<Weak<FakeJobs>>,
}
impl FakeJobs {
    fn change(&self, id: &str, f: impl FnOnce(&mut Job)) -> Option<Job> {
        let mut all = self.all.lock();
        let j = all.iter_mut().find(|j| j.id == id && !j.over())?;
        f(j);
        Some(j.clone())
    }
    pub fn end(&self, id: &str, status: &'static str, result: &str, files: Vec<String>) {
        let now = self.w.clock.now();
        if let Some(j) = self.change(id, |j| (j.status, j.result, j.files, j.ended) = (status, result.into(), files, now)) {
            (self.set.on_done)(&j);
        }
    }
    pub fn ask(&self, id: &str, what: &str, code: &str) -> Option<bool> {
        let j = self.change(id, |j| j.status = "asking")?;
        (self.set.on_change)(&j);
        let yes = (self.set.confirm)(&format!("{what} (for “{}”)", j.title), code);
        self.w.note("work", &[json!("answer"), json!(yes)]);
        let j = self.change(id, |j| j.status = "working")?;
        (self.set.on_change)(&j);
        Some(yes)
    }
    fn play(&self, id: &str, plan: &Value) {
        let s = |v: &Value| v.as_str().unwrap_or("").to_string();
        for op in plan.as_array().into_iter().flatten() {
            self.w.clock.sleep(op[1].as_f64().unwrap());
            if self.w.off.load(SeqCst) {
                return;
            }
            let now = self.w.clock.now();
            match op[0].as_str().unwrap() {
                "do" => {
                    let Some(j) = self.change(id, |j| j.steps.push(Step { text: s(&op[2]), kind: s(&op[3]).leak(), t: now })) else { return };
                    (self.set.on_change)(&j);
                }
                "ask" => if self.ask(id, &s(&op[2]), &s(&op[3])).is_none() { return },
                _ => self.end(id, s(&op[2]).leak(), &s(&op[3]), op[4].as_array().unwrap().iter().map(s).collect()),
            }
        }
    }
    fn begin(&self, task: &str, tier: &str, context: &str, by: &str) -> Result<Job> {
        let title = name_of(task);
        let (job, n) = {
            let mut all = self.all.lock();
            let job = Job {
                task: task.into(), tier: tier.into(), context: context.into(), effort: "high".into(), id: format!("job{}", all.len() + 1), folder: format!("C:/made/{title}"), title, status: "working", steps: vec![], result: String::new(), files: vec![],
                began: self.w.clock.now(), ended: 0.0, model: tier.into(), by: by.into(),
            };
            all.push(job.clone());
            (job, all.len())
        };
        let plans = self.w.at("jobs");
        let plan = plans.as_array().unwrap();
        let plan = if plan.is_empty() { json!([]) } else { plan[n.min(plan.len()) - 1].clone() };
        let (me, id, guest) = (self.me.get().unwrap().upgrade().unwrap(), job.id.clone(), self.w.clock.guest());
        std::thread::spawn(move || {
            if let Some(g) = &guest {
                g.enter();
            }
            me.play(&id, &plan);
            drop(guest);
        });
        Ok(job)
    }
}
impl Work for FakeJobs {
    fn all(&self) -> Vec<Job> { self.all.lock().clone() }
    fn live(&self) -> Vec<Job> { self.all.lock().iter().filter(|j| !j.over()).cloned().collect() }
    fn start(&self, task: &str, tier: &str, context: &str) -> Result<Job> {
        self.w.note("work", &[json!("start"), json!(task), json!(tier), json!(context)]);
        self.begin(task, tier, context, "")
    }
    fn start_for(&self, task: &str, tier: &str, by: &str) -> Result<Job> {
        self.w.note("work", &[json!("start for"), json!(by), json!(task), json!(tier)]);
        self.begin(task, tier, "", by)
    }
    fn add(&self, id: &str, text: &str, theirs: Option<&str>) -> bool {
        self.w.note("work", &[json!("add"), json!(id), json!(text), json!(theirs)]);
        self.live().iter().any(|j| j.id == id)
    }
    fn add_for(&self, id: &str, text: &str) -> bool {
        self.w.note("work", &[json!("add for"), json!(id), json!(text)]);
        self.live().iter().any(|j| j.id == id)
    }
    fn stop(&self, id: &str) -> bool {
        self.w.note("work", &[json!("stop"), json!(id)]);
        self.end(id, "stopped", "Stopped", vec![]);
        true
    }
    fn set_fast(&self, on: bool) { self.w.note("work", &[json!("fast"), json!(on)]) }
    fn closed(&self) -> bool { self.closed.load(SeqCst) }
    fn close(&self) { self.closed.store(true, SeqCst) }
}

pub fn dated(s: &str) -> String {
    dive_types::re!(r"\d{4}-\d\d-\d\d").replace_all(s, "DATE").into_owned()
}
/// The talks were recorded with the talk keys of Windows. On a Mac others stand in for them: (as recorded, here, its number).
pub const TALK_KEYS: [(&str, &str, u16); 3] = if dive_types::MAC { [("right ctrl", "right option", 0xA5), ("f8", "f13", 0x7C), ("f9", "right shift", 0xA1)] } else { [("right ctrl", "right ctrl", 0xA3), ("f8", "f8", 0x77), ("f9", "f9", 0x78)] };
/// The one that is chosen unless they pick another.
pub const TALK: u16 = TALK_KEYS[0].2;
/// What of an event is written down.
pub fn event(m: Value) -> Value { plain(recorded(m)) }
/// Without what belongs to how Dive looks: that is another thing than Python showed.
pub fn plain(mut m: Value) -> Value {
    let look: &[&str] = match m["type"].as_str() { Some("state") => &["idleMark", "small", "mode", "kept", "raw"], Some("settings") => &["look", "idle_mark", "captions"], _ => return m };
    let of = if m["type"] == "settings" { &mut m["settings"] } else { &mut m };
    if let Some(o) = of.as_object_mut() { o.retain(|k, _| !look.contains(&k.as_str())) }
    m
}
fn recorded(m: Value) -> Value {
    match m["type"].as_str() {
        Some("settings") => {
            let mut out = json!({"type": "settings"});
            for k in ["settings", "memory", "notes", "claude", "cloud", "fast_problem", "decider_problem"] {
                out[k] = m[k].clone();
            }
            if let Some(k) = TALK_KEYS.iter().find(|k| k.1 == out["settings"]["talk_key"]) { out["settings"]["talk_key"] = json!(k.0) }
            if let Some(s) = out["settings"].as_object_mut() {
                s.retain(|k, v| !((k == "hands_free" || k == "startup" || k == "agents") && *v == false || (k == "my_voice" || k == "updates") && *v == true || k == "patience" && *v == "normal" || (k == "spot" || k == "writing" || k == "own") && v.is_null())); // Python never had these
            }
            out
        }
        Some("history") => {
            let tasks = m["tasks"].as_array().unwrap();
            json!({"type": "history", "of": tasks.len(), "tasks": tasks[..tasks.len().min(1)]})
        }
        Some("state") => {
            // what it says is typed on the screen, and how long it goes on listening without the name: Python never had these
            let mut out = m;
            if let Some(o) = out.as_object_mut() {
                o.retain(|k, _| k != "written" && k != "with");
            }
            out
        }
        _ => m,
    }
}

pub static DEFAULTS: std::sync::LazyLock<Value> = std::sync::LazyLock::new(|| {
    let all: Value = serde_json::from_slice(&std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/../core/tests/golden/talks.json")).unwrap()).unwrap();
    all["defaults"].clone()
});
pub struct Stage {
    pub w: Arc<World>,
    pub core: Arc<Core>,
    pub mind: Arc<FakeMind>,
    pub jobs: Arc<FakeJobs>,
    pub ears: Option<Arc<FakeEars>>,
    pub folder: PathBuf,
}
static N: AtomicU64 = AtomicU64::new(0);
pub const START: f64 = 1798020000.0;

/// A core with everything around it made up. talk: what differs from the defaults in core.py.
pub fn stage(defaults: &Value, talk: &Value, fast: Arc<Value>) -> Stage {
    stage_on(Virtual::new(START), defaults, talk, fast, Arc::new(|_, _| ()))
}
/// also: hears every event after it was written down.
pub fn stage_on(clock: Arc<Virtual>, defaults: &Value, talk: &Value, fast: Arc<Value>, also: Arc<dyn Fn(&World, &Value) + Send + Sync>) -> Stage {
    stage_with(clock, defaults, talk, fast, also, |_, _| ())
}
/// change: puts other stand-ins in place.
pub fn stage_with(clock: Arc<Virtual>, defaults: &Value, talk: &Value, fast: Arc<Value>, also: Arc<dyn Fn(&World, &Value) + Send + Sync>, change: impl FnOnce(&Arc<World>, &mut Options)) -> Stage {
    let mut now = defaults.clone();
    for (k, v) in talk.as_object().unwrap() {
        if k != "name" && k != "steps" {
            now[k] = v.clone();
        }
    }
    let folder = std::env::temp_dir().join(format!("dive_core_{}_{}", std::process::id(), N.fetch_add(1, SeqCst)));
    std::fs::create_dir_all(folder.join("data")).unwrap();
    let mut cfg = json!({"model": "auto", "decider": if now["reads"] == json!([]) { "off" } else { "free" }});
    for (k, v) in now["cfg"].as_object().unwrap() {
        cfg[k] = v.clone();
    }
    if let Some(k) = TALK_KEYS.iter().find(|k| k.0 == cfg["talk_key"]) { cfg["talk_key"] = json!(k.1) }
    std::fs::write(folder.join("config.json"), cfg.to_string()).unwrap();
    let history: Vec<Value> = now["history"].as_array().unwrap().iter().map(|h| {
        let mut h = h.clone();
        h["at"] = json!(START + h["at"].as_f64().unwrap());
        h
    }).collect();
    if !history.is_empty() {
        std::fs::write(folder.join("data/history.json"), json!(history).to_string()).unwrap();
    }
    if !now["memory"].is_null() {
        std::fs::write(folder.join("data/memory.json"), now["memory"].to_string()).unwrap();
    }
    let has_ears = now["ears"] == true;
    let w = World::new(clock.clone(), now, fast);
    let hands = FakeHands::new(w.clone());
    let mind = FakeMind::new(0, w.clone(), hands.clone());
    let made = Arc::new(OnceLock::<Arc<FakeJobs>>::new());
    let ears = has_ears.then(|| Arc::new(FakeEars { w: w.clone(), other: Mutex::default() }));
    let (a, b, c, d, e, f, g, h, i, j, k) = (w.clone(), w.clone(), w.clone(), w.clone(), w.clone(), w.clone(), w.clone(), w.clone(), w.clone(), w.clone(), made.clone());
    let mut options = Options {
        send: Arc::new(move |m| {
            if m["type"] != "heard" { a.note("send", &[event(m.clone())]) }
            also(&a, &m);
        }),
        on_cue: Arc::new(move |m: Cue| if m.k != "note" { b.note("cue", &[json!(m.k), json!(m.x), json!(m.y)]) }),
        folder: folder.clone(),
        hands: Some(hands),
        eyes: Some(Arc::new(FakeEyes(w.clone()))),
        clock: Some(clock),
        mind: Some(mind.clone()),
        ears: ears.clone().map(|e| e as Arc<dyn Hearing>),
        pc: Some(Pc {
            has_claude: Arc::new(move || c.is("claude")),
            on_a_call: Arc::new(move || d.is("call")),
            is_window: Arc::new(move |_| !e.is("gone")),
            reader: Arc::new(move || {
                let f = f.clone();
                Box::new(move |_, _| f.at("screen").as_str().unwrap().to_string())
            }),
            open_page: Arc::new(move |url| g.note("pc", &[json!("open_page"), json!(url)])),
            open_file: Arc::new(move |path| h.note("pc", &[json!("open_file"), json!(Path::new(path).file_name().unwrap().to_string_lossy())])),
            button: Arc::new(move || (i.is("button"), false)),
            busy: { let w = w.clone(); Arc::new(move || w.is("filled")) },
            rest: { let w = w.clone(); Arc::new(move |on| w.now.lock()["rests"] = json!(on)) },
            apps: Arc::new(|| APPS.map(String::from).to_vec()),
            ..Default::default()
        }),
        work: Some(Box::new(move |set| {
            let jobs = Arc::new(FakeJobs { w: j, set, all: Mutex::default(), closed: false.into(), me: OnceLock::new() });
            jobs.me.set(Arc::downgrade(&jobs)).unwrap();
            let _ = k.set(jobs.clone());
            jobs
        })),
        decide: Some(Arc::new({
            let w = w.clone();
            move |state, _, wait| {
                let words = ["newest_words", "on_the_screen"].iter().find_map(|k| state[*k].as_str()).unwrap_or("").to_lowercase();
                let got = w.first("reads", &words);
                let takes = w.num("reads_take");
                w.clock.sleep(wait.min(takes));
                got.filter(|_| takes <= wait).and_then(|g| g.as_object().cloned())
            }
        })),
        ..Default::default()
    };
    change(&w, &mut options);
    let core = Core::new(options);
    w.core.set(Arc::downgrade(&core)).unwrap();
    let jobs = made.get().unwrap().clone();
    Stage { w, core, mind, jobs, ears, folder }
}

const WORD: f64 = 0.27;
const EARLY: f64 = 0.163;
const PAUSE: f64 = 0.312;
const SURE: f64 = 0.9;
impl Stage {
    pub fn hear(&self, words: &str) {
        if let Some(e) = &self.ears {
            *e.other.lock() = self.w.at("other")[words].as_str().unwrap_or(words).into();
        }
    }
    pub fn say(&self, text: &str, forced: bool) {
        let (c, sleep) = (&self.core, |s: f64| self.w.clock.sleep(s));
        let mut said: Vec<&str> = vec![];
        for w in text.split_whitespace().chain(["|9"]) {
            let Some(quiet) = w.strip_prefix('|') else {
                sleep(WORD);
                said.push(w);
                c.on_partial(&said.join(" "), forced);
                continue;
            };
            let (quiet, words): (f64, _) = (quiet.parse().unwrap(), said.join(" "));
            if quiet <= EARLY || said.is_empty() {
                sleep(quiet);
                continue;
            }
            sleep(EARLY);
            self.hear(&words);
            c.on_early(&words, forced);
            if quiet <= PAUSE {
                sleep(quiet - EARLY);
                continue;
            }
            sleep(PAUSE - EARLY);
            self.hear(&words);
            let need = c.on_pause(&words, forced);
            self.w.note("pause", &[json!(need)]);
            let need = need.unwrap_or(SURE).max(PAUSE);
            if quiet < need {
                sleep(quiet - PAUSE);
                continue;
            }
            sleep(need - PAUSE);
            self.hear(&words);
            c.on_heard(&words, forced);
            said.clear();
            if quiet < 9.0 {
                sleep(quiet - need);
            }
        }
    }
    pub fn play(&self, steps: &Value) {
        let (c, mut forced) = (&self.core, false);
        let code = |k: &Value| match k.as_str().unwrap() { "escape" => 0x1B, name => TALK_KEYS.iter().find(|t| t.0 == name).map_or(TALK, |t| t.2) };
        for step in steps.as_array().unwrap() {
            if let Some(text) = step.as_str() {
                self.say(text, forced);
                continue;
            }
            if let Some(secs) = step.as_f64() {
                self.w.clock.sleep(secs);
                continue;
            }
            let (what, mut a) = (step[0].as_str().unwrap(), step.get(1).cloned().unwrap_or(Value::Null));
            if let Some(k) = TALK_KEYS.iter().find(|k| what == "set" && k.0 == a["talk_key"]) { a["talk_key"] = json!(k.1) }
            match what {
                "key" => {
                    let down = step[2] == true;
                    if a != "escape" {
                        forced = down;
                    }
                    c.key(code(&a), down);
                }
                "tap" => {
                    c.key(code(&a), true);
                    self.w.clock.sleep(step[2].as_f64().unwrap());
                    c.key(code(&a), false);
                }
                "now" => self.w.now.lock()[a.as_str().unwrap()] = step[2].clone(),
                "click" => {
                    let (from, to) = (json!([step[1], step[2]]), if step.get(3).is_some() { json!([step[3], step[4]]) } else { json!([step[1], step[2]]) });
                    let put = |at: Value, down: bool| {
                        let mut now = self.w.now.lock();
                        (now["cursor"], now["button"]) = (at, json!(down));
                    };
                    put(from, true);
                    self.w.clock.sleep(0.09);
                    put(to, false);
                }
                "stop_watch" => c.quiet.stop(&c.quiet.watches()[a.as_u64().unwrap() as usize].id),
                "mic" => c.on_mic(a.as_str()),
                "heard" => c.on_heard(a.as_str().unwrap(), forced),
                "worth" => self.w.note("worth", &[json!(c.worth(a.as_str().unwrap(), forced))]),
                "ink" => c.ink(a == true),
                name => assert!(c.call(if name == "clear_history" { "clear" } else { name }, a), "{name}"),
            }
        }
    }
    /// Closes it and makes sure that nothing is left.
    pub fn close(self) {
        self.w.off.store(true, SeqCst);
        self.core.close();
        assert_eq!(self.core.threads(), 0, "threads of the core are left");
        self.w.clock.sleep(400.0); // the threads of the stand-ins and questions to models end
        assert_eq!(self.w.clock.s.lock().all.len(), 1, "threads are left");
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}
