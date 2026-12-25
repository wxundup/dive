//! recorded speech through the real speech models and a real Haiku against a simulated window. No microphone is ever opened and the
//! desktop is never touched. `sim [haiku] [a] [b] [c] [g|g1|g2|g3] [f]`, a and b without any.
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Weak};

use dive_core::{Core, Hearing};
use dive_desk::hands::parse_keys;
use dive_ears::{Calls, Ears};
use dive_types::{Element, Result, Value, View, failed, now, py};
use parking_lot::Mutex;

use crate::draw::Draw;
use crate::pretend::{Pretend, hit, nap};
use crate::session::{Scene, Setting};
use crate::util::{Args, median};

const SIZES: [&str; 3] = ["Small", "Medium", "Large"];

struct World {
    name: String,
    city: String,
    news: bool,
    size: String,
    open: bool,
    focus: String,
    sel: bool,
    clicks: Vec<String>,
}
impl Default for World {
    fn default() -> Self {
        Self { name: String::new(), city: String::new(), news: false, size: "Small".into(), open: false, focus: String::new(), sel: false, clicks: vec![] }
    }
}
impl World {
    fn items(&self) -> Vec<Element> {
        let fixed = [("edit", "Name", (200, 40, 900, 80)), ("edit", "City", (200, 100, 900, 140)), ("combobox", "Size", (200, 160, 500, 200)), ("checkbox", "Weekly newsletter", (200, 220, 460, 250)),
            ("button", "Save draft", (200, 300, 360, 340)), ("button", "Delete account", (200, 400, 400, 440))];
        let mut out: Vec<Element> = fixed.iter().map(|&(r, n, at)| {
            let state = match n {
                "Name" => format!("value={}", py::repr(&self.name)),
                "City" => format!("value={}", py::repr(&self.city)),
                "Size" => format!("value={}", py::repr(&self.size)),
                "Weekly newsletter" => if self.news { "on" } else { "off" }.into(),
                _ => String::new(),
            };
            Element::new(r, n, at, &state)
        }).collect();
        if self.open {
            out.extend(SIZES.iter().enumerate().map(|(i, n)| Element::new("item", n, (200, 200 + 30 * i as i32, 500, 230 + 30 * i as i32), "")));
        }
        out
    }
    fn name_at(&self, x: f64, y: f64) -> Option<String> {
        self.items().iter().rev().find(|e| hit(std::slice::from_ref(*e), x, y).is_some()).map(|e| e.name.clone())
    }
    fn click(&mut self, x: f64, y: f64) {
        let n = self.name_at(x, y).unwrap_or_default();
        self.sel = false;
        if self.open && SIZES.contains(&n.as_str()) {
            (self.size, self.open) = (n, false);
        } else if self.open {
            self.open = false;
        } else if n == "Name" || n == "City" {
            self.focus = n;
        } else if n == "Size" {
            (self.open, self.focus) = (true, n);
        } else if n == "Weekly newsletter" {
            self.news = !self.news;
        } else if !n.is_empty() {
            self.clicks.push(n);
        }
    }
    fn type_in(&mut self, t: &str) {
        if self.focus == "Size" && let Some(s) = SIZES.iter().find(|s| s.to_lowercase().starts_with(&t.trim().to_lowercase())) {
            self.size = s.to_string();
        }
        let sel = self.sel;
        let field = match self.focus.as_str() {
            "Name" => &mut self.name,
            "City" => &mut self.city,
            _ => return,
        };
        if sel {
            field.clear();
        }
        field.push_str(t);
        self.sel = false;
    }
    fn key(&mut self, combo: &str) -> Result {
        let c = parse_keys(combo)?;
        let first = c.first().copied().unwrap_or(0);
        if c == [0x11, b'A' as u16] {
            self.sel = true;
        } else if (first == 0x08 || first == 0x2E) && self.sel {
            self.type_in("");
        } else if c == [0x1B] || c == [0x0D] {
            self.open = false;
        } else if self.focus == "Size" && (first == 0x26 || first == 0x28) {
            let at = SIZES.iter().position(|s| *s == self.size).unwrap_or(0) as i32 + if first == 0x28 { 1 } else { -1 };
            self.size = SIZES[at.clamp(0, 2) as usize].into();
        }
        Ok(())
    }
    fn view(&self) -> View {
        let mut d = Draw::new(1280, 720, "#f3f3f3");
        for e in self.items() {
            let (l, t, r, b) = (e.l as f64, e.t as f64, e.r as f64, e.b as f64);
            let value = match e.name.as_str() {
                "Name" => &self.name,
                "City" => &self.city,
                "Size" => &self.size,
                n => n,
            };
            if e.role == "edit" || e.role == "combobox" {
                d.text(60.0, t + 8.0, &e.name, "#111111", 18.0, false, false);
            }
            if e.role == "checkbox" {
                d.fill((l, t + 4.0, l + 20.0, t + 24.0), if self.news { "#1668c7" } else { "#ffffff" });
                d.outline((l, t + 4.0, l + 20.0, t + 24.0), "#333333", 1.0);
                d.text(l + 30.0, t + 2.0, &format!("{}{}", e.name, if self.news { " (on)" } else { "" }), "#111111", 18.0, false, false);
                continue;
            }
            d.fill((l, t, r, b), "#ffffff");
            d.outline((l, t, r, b), "#777777", 1.0);
            d.text(l + 10.0, t + 8.0, value, "#111111", 18.0, false, false);
        }
        View { size: (1280, 720), title: "Profile".into(), hwnd: 0, elements: self.items(), shot: Some(Arc::new(d.0)), at: now(), ..View::default() }
    }
}

#[derive(Default)]
struct Desk(Mutex<World>);
impl Pretend for Desk {
    fn apps(&self) -> Vec<String> {
        vec![]
    }
    fn click(&self, x: f64, y: f64, _: &str, _: u32) -> Result {
        nap(0.03);
        self.0.lock().click(x, y);
        Ok(())
    }
    fn keys(&self, combo: &str) -> Result {
        self.0.lock().key(combo)
    }
    fn type_text(&self, text: &str) -> Result {
        nap(0.03);
        self.0.lock().type_in(text);
        Ok(())
    }
    fn open_app(&self, said: &str, _: Option<String>) -> Result<bool> {
        failed(format!("no installed app called {said}"))
    }
    fn open_url(&self, _: &str) -> Result {
        failed("no browser here")
    }
    fn windows(&self) -> Vec<(isize, String)> {
        vec![(1, "Profile".into())]
    }
    fn focus(&self, _: isize) {}
    fn look(&self) -> View {
        self.0.lock().view()
    }
    fn front(&self) -> isize {
        0
    }
    fn title(&self, _: isize) -> String {
        String::new()
    }
    fn size(&self) -> (i32, i32) {
        (1280, 720)
    }
    fn name_at(&self, x: i32, y: i32) -> Option<String> {
        Some(self.0.lock().name_at(x as f64, y as f64).unwrap_or_default())
    }
}

/// The real ears, which are never told to listen: the microphone stays closed, and the recordings are played to them.
struct Muted(Arc<Ears>);
impl Hearing for Muted {
    fn listen(&self, _: bool) {}
    fn hold(&self, down: bool) { self.0.hold(down) }
    fn set_mic(&self, _: Option<String>) {}
    fn set_expecting(&self, on: bool) { self.0.set_expecting(on) }
    fn other(&self) -> String { self.0.other() }
    fn others(&self) -> Vec<String> { self.0.others() }
    fn done(&self) -> f64 { self.0.done() }
    fn knows(&self, word: &str) -> bool { self.0.known.contains(word) }
}

struct Sim {
    desk: Arc<Desk>,
    scene: Scene,
    ears: Arc<Ears>,
    heard: Arc<Mutex<Vec<String>>>,
    saved_before: Arc<AtomicUsize>,
    who: Vec<String>,
    ok: bool,
}
impl Sim {
    fn core(&self) -> &Core {
        &self.scene.core
    }
    /// Plays a recording in real time. Returns when its last word ended.
    fn say(&self, name: &str, tail: f64) -> f64 {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/sounds").join(format!("say-{name}.wav"));
        let bytes = std::fs::read(&path).unwrap_or_default();
        let data = bytes.windows(4).position(|w| w == b"data").map_or(&[][..], |i| &bytes[(i + 8).min(bytes.len())..]);
        let mut a: Vec<f32> = data.as_chunks::<2>().0.iter().map(|b| i16::from_le_bytes([b[0], b[1]]) as f32 / 32768.0).collect();
        if a.is_empty() {
            println!("there is no sound in {}", path.display());
        }
        let loud = a.iter().rposition(|x| x.abs() > 0.01).map_or(0, |i| i + 800);
        a.truncate(loud.min(a.len()));
        let end = now() + a.len() as f64 / 16000.0;
        a.resize(a.len() + (16000.0 * tail) as usize, 0.0);
        for block in a.as_chunks::<512>().0 {
            self.ears.play(block.to_vec());
            nap(512.0 / 16000.0);
        }
        end
    }
    fn rest(&mut self) {
        let end = now() + 15.0;
        while self.core().get(|s| s.running) && now() < end {
            nap(0.02);
        }
        let who = self.scene.agent.who().join("+");
        self.who.push(if who.is_empty() { "direct".into() } else { who });
    }
    fn first(&self, since: f64) -> f64 {
        self.scene.steps_after(since).first().map_or(0.0, |t| t - since)
    }
    fn newest(&self) -> Value {
        self.scene.newest().unwrap_or_default()
    }
    fn show(&self) -> String {
        let t = self.newest();
        let steps: Vec<String> = t["steps"].as_array().into_iter().flatten().map(|s| format!("({}, {})", s["t"], py::repr(py::head(s["text"].as_str().unwrap_or(""), 60)))).collect();
        format!("[{}] -> {}", steps.join(", "), t["result"].as_str().unwrap_or("None"))
    }
    fn check(&mut self, name: &str, good: bool, extra: String) {
        self.ok &= good;
        println!("{} {name} | {extra}", if good { "PASS" } else { "FAIL" });
    }
    fn world<T>(&self, f: impl FnOnce(&mut World) -> T) -> T {
        f(&mut self.desk.0.lock())
    }
    fn reset(&self) {
        self.world(|w| *w = World::default());
    }
    fn until(&self, limit: f64, done: impl Fn(&Self) -> bool) {
        let end = now() + limit;
        while !done(self) && now() < end {
            nap(0.005);
        }
    }

    /// Plays a long sentence. Returns the step times relative to its last word, what was asked, and a line about it.
    fn along(&mut self, name: &str) -> (Vec<(f64, String)>, String, String) {
        self.reset();
        self.core().set(|s| s.window_until = 0.0);
        self.scene.agent.drop_talks();
        let n = self.scene.events.lock().len();
        let d = self.say(name, 1.5);
        let (mut asked, end) = (String::new(), now() + 15.0);
        while self.core().get(|s| s.running) && now() < end {
            if let Some(text) = self.core().get(|s| (s.asking && s.answered.is_none()).then(|| s.state["text"].as_str().unwrap_or("").to_string())) {
                asked = text;
                self.core().answer(false);
            }
            nap(0.01);
        }
        let got: Vec<(f64, String)> = self.scene.events.lock().iter().skip(n).filter(|(_, m)| m["type"] == "step").map(|(t, m)| (((t - d) * 10.0).round() / 10.0, py::head(m["step"]["text"].as_str().unwrap_or(""), 44).to_string())).collect();
        let shown = got.iter().map(|(t, s)| format!("({}, {})", py::float(*t), py::repr(s))).collect::<Vec<_>>().join(", ");
        let early = got.iter().filter(|g| g.0 < 0.0).count();
        let w = self.world(|w| format!("{},{},{},{},{:?}", w.name, w.city, w.size, w.news, w.clicks));
        let line = format!("early {early}/{} [{shown}] asked={} -> {} | {w}", got.len(), py::repr(&asked), self.newest()["result"].as_str().unwrap_or(""));
        (got, asked, line)
    }
}

pub fn run(args: &Args) -> bool {
    if args.0.iter().any(|a| ["sonnet", "opus", "auto"].contains(&a.as_str())) {
        println!("Only Haiku is used here");
        return false;
    }
    let slot: Arc<Mutex<Weak<Core>>> = Arc::default();
    let heard: Arc<Mutex<Vec<String>>> = Arc::default();
    let saved_before = Arc::new(AtomicUsize::new(usize::MAX));
    let desk: Arc<Desk> = Arc::default();
    macro_rules! back {
        (|$c:ident $(, $a:ident)*| $do:expr, $or:expr) => {{
            let me = slot.clone();
            Box::new(move |$($a),*| {
                let core = me.lock().upgrade();
                match core { Some($c) => $do, None => $or }
            })
        }};
    }
    let (keep, saved, world, me) = (heard.clone(), saved_before.clone(), desk.clone(), slot.clone());
    let calls = Calls {
        on_partial: back!(|c, text, forced| c.on_partial(text, forced), ()),
        on_heard: Box::new(move |text, forced| {
            keep.lock().push(text.into());
            if text.contains("not save") {
                // a save before those words was asked for
                let _ = saved.compare_exchange(usize::MAX, world.0.lock().clicks.len(), Ordering::SeqCst, Ordering::SeqCst);
            }
            let core = me.lock().upgrade();
            if let Some(core) = core {
                core.on_heard(text, forced);
            }
        }),
        on_level: back!(|c, level| c.on_level(level), ()),
        on_mic: back!(|c, problem| c.on_mic(problem), ()),
        on_pause: back!(|c, text, forced| c.on_pause(text, forced), None),
        on_early: back!(|c, text, forced| c.on_early(text, forced), ()),
        hints: back!(|c| c.names(), vec![]),
        name: Box::new(dive_words::wake::says),
        worth: back!(|c, text, forced| c.worth(text, forced), false),
    };
    let ears = match Ears::new(None, calls) {
        Ok(ears) => Arc::new(ears),
        Err(e) => {
            println!("FAIL the speech models did not load: {e}");
            return false;
        }
    };
    let mut set = Setting::new("haiku");
    set.ears = Some(Arc::new(Muted(ears.clone())));
    let scene = Scene::new(desk.clone(), "dive_sim_", set);
    *slot.lock() = Arc::downgrade(&scene.core);
    scene.warm(20.0);
    let mut s = Sim { desk, scene, ears, heard, saved_before, who: vec![], ok: true };
    let mut which: Vec<&str> = args.0.iter().map(String::as_str).filter(|a| *a != "haiku").collect();
    if which.is_empty() {
        which = vec!["a", "b"];
    }
    let has = |p: &str| which.contains(&p);
    if has("a") {
        s.say("chat", 1.5);
        let quiet = s.core().get(|c| c.history.is_empty() && !c.running) && s.scene.agent.brain().is_none();
        let last: Vec<String> = s.heard.lock().last().map(|t| py::repr(t)).into_iter().collect();
        s.check("talk not meant for Dive is ignored, no model call", quiet, format!("[{}]", last.join(", ")));
        let d = s.say("fill", 1.5);
        s.rest();
        let good = s.world(|w| w.name.contains("Anna") && w.news);
        let line = format!("{:.2} s from last word to first action {}", s.first(d), s.show());
        s.check("hands-free command", good, line);
        s.reset();
        s.say("long", 0.0);
        for _ in 0..30 {
            s.ears.play(vec![0.0; 512]);
        }
        s.until(5.0, |s| s.core().get(|c| !c.steps.is_empty() && c.running));
        nap(0.1);
        let n = s.world(|w| w.clicks.len());
        s.say("fix", 1.5);
        s.rest();
        let limit = match s.saved_before.load(Ordering::SeqCst) {
            usize::MAX => n,
            x => x,
        };
        let good = s.world(|w| w.city == "Oslo" && w.clicks.len() <= limit);
        let line = format!("{} saved={:?}", s.show(), s.world(|w| w.clicks.clone()));
        s.check("spoken correction, no name needed", good, line);
    }
    if has("b") {
        s.say("del", 1.5);
        s.until(5.0, |s| s.core().get(|c| c.asking || !c.running));
        let (asked, text) = s.core().get(|c| (c.asking, c.state["text"].as_str().unwrap_or("").to_string()));
        s.say("no", 1.5);
        s.rest();
        let good = asked && s.world(|w| w.clicks.is_empty());
        s.check("asks before deleting, a spoken no cancels", good, text);
        s.reset();
        s.core().submit("Set the size to large");
        s.rest();
        let (good, line) = (s.world(|w| w.size == "Large"), s.show());
        s.check("typed command", good, line);
        s.say("after", 1.5);
        s.rest();
        let (good, line) = (s.world(|w| w.size == "Medium"), s.show());
        s.check("follow-up afterwards, no name needed", good, line);
        s.core().submit("Write Rome in the city field and turn on the newsletter");
        s.until(5.0, |s| s.core().get(|c| !c.steps.is_empty()));
        s.core().stop();
        s.rest();
        let status = s.newest()["status"].as_str().unwrap_or("").to_string();
        s.core().submit("no, Paris");
        s.rest();
        let good = status == "stopped" && s.world(|w| w.city == "Paris");
        let line = s.show();
        s.check("stopped, then corrected: keeps the context", good, line);
        s.core().submit("continue");
        s.rest();
        let (good, line) = (s.world(|w| w.city == "Paris" && w.news), s.show());
        s.check("continue picks the task back up", good, line);
    }
    if has("c") {
        s.core().submit("Set the size to large");
        s.rest();
        s.core().set(|c| c.running = true);
        s.core().on_partial("no make the", false);
        let t = now();
        let core = s.scene.core.clone();
        let later = std::thread::spawn(move || {
            nap(0.4);
            core.on_heard("the weather is nice", false);
        });
        let _ = s.scene.agent.hands.check();
        let waited = now() - t;
        let _ = later.join();
        s.core().set(|c| c.running = false);
        s.check("holds still while being corrected, then carries on", waited > 0.35 && waited < 1.0, format!("{waited:.2} s"));
    }
    let done = |w: &World| w.name == "Anna Smith" && w.size == "Large" && w.city == "Lisbon" && w.news && w.clicks.is_empty();
    if has("g") || has("g1") {
        let (got, _, line) = s.along("list");
        let good = s.world(|w| done(w)) && got.first().is_some_and(|g| g.0 < -4.0);
        s.check("a list is worked on while it is being said", good, line);
    }
    if has("g") || has("g2") {
        let (_, _, line) = s.along("change");
        let good = s.world(|w| w.city == "Oslo" && w.news && w.size == "Small");
        s.check("a change of mind mid-sentence", good, line);
    }
    if has("g") || has("g3") {
        let (_, _, line) = s.along("story");
        let good = s.world(|w| w.name == "Anna Smith" && w.city.is_empty() && !w.news && w.clicks.is_empty() && w.size == "Small");
        s.check("background talk is understood, not acted on", good, line);
        let (_, asked, line) = s.along("danger");
        let good = s.world(|w| w.news && w.clicks.is_empty()) && asked.is_empty();
        s.check("a risky step taken back never happens and is never asked", good, line);
    }
    if has("f") {
        for name in ["fill", "tab"] {
            let (mut r, mut whole) = (vec![], vec![]);
            for _ in 0..if name == "fill" { 4 } else { 3 } {
                s.reset();
                s.core().set(|c| c.window_until = 0.0);
                let d = s.say(name, 1.5);
                s.rest();
                r.push(s.first(d));
                let h = s.newest();
                whole.push(h["at"].as_f64().unwrap_or(0.0) + h["secs"].as_f64().unwrap_or(0.0) - d);
            }
            let shown: Vec<String> = r.iter().map(|x| format!("{x:.2}")).collect();
            println!("{name} last word to first action [{}] median {:.2} | to finished, median {:.2} {}", shown.join(", "), median(&r), median(&whole), s.show());
        }
    }
    println!("who: {:?}", s.who);
    println!("heard: [{}]", s.heard.lock().iter().map(|t| py::repr(t)).collect::<Vec<_>>().join(", "));
    *slot.lock() = Weak::new();
    let ok = s.ok;
    s.scene.close();
    ok
}
