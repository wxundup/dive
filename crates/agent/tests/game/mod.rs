//! The pretend PC, models and clock for golden.rs, the same as in tests/golden/agent.py. Everything they are asked for is written down in order.
#![allow(dead_code)] // each test file uses its own part
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::{Arc, OnceLock, Weak};

use dive_agent::{Agent, Clock, Pc, Setup};
use dive_desk::{canvas, hands};
use dive_glass::cues::Cue;
use dive_glass::glass::Mark;
use dive_types::{Area, Brain, Check, Element, Eyes, Fault, Hands, Picture, Result, Value, View, failed, json};
use parking_lot::Mutex;

#[derive(Default)]
pub struct Game {
    world: Mutex<Value>,
    trace: Mutex<Vec<Value>>,
    /// when each thing happened, for speed.rs
    pub times: Mutex<Vec<(String, std::time::Instant)>>,
    minds: Mutex<Vec<Arc<Mind>>>,
    now: Mutex<f64>,
    plan: Mutex<Vec<(f64, Value)>>,
    replies: Mutex<Value>,
    yes: Mutex<Vec<Value>>,
    stop: AtomicBool,
    pub agent: OnceLock<Weak<Agent>>,
}
fn texts(v: &Value) -> String { v.as_str().unwrap_or("").into() }
fn n(v: &Value) -> f64 { v.as_f64().unwrap_or(0.0) }
fn array(v: &Value) -> &[Value] { v.as_array().map_or(&[], |a| a) }
fn area(v: &Value) -> Area { (n(&v[0]) as i32, n(&v[1]) as i32, n(&v[2]) as i32, n(&v[3]) as i32) }
fn spots(p: &[(f64, f64)]) -> Value { json!(p.iter().map(|p| [p.0, p.1]).collect::<Vec<_>>()) }

impl Game {
    pub fn note(&self, what: Value) {
        self.stamp(what[0].as_str().unwrap_or(""));
        self.trace.lock().push(what);
    }
    fn stamp(&self, what: &str) { self.times.lock().push((what.into(), std::time::Instant::now())) }
    fn agent(&self) -> Option<Arc<Agent>> { self.agent.get()?.upgrade() }
    fn get(&self, key: &str) -> Value { self.world.lock()[key].clone() }
    fn window(&self, h: isize) -> Option<Value> { array(&self.world.lock()["windows"]).iter().find(|w| w["h"] == h).cloned() }
    fn front(&self) -> isize { n(&self.get("front")) as isize }
    fn rect(&self, h: isize) -> Area { self.window(h).filter(|w| w["rect"].is_array()).map_or((0, 0, 400, 300), |w| area(&w["rect"])) }
    fn under(&self, x: f64, y: f64) -> Option<String> {
        let w = self.window(self.front())?;
        let hits = array(&w["elements"]).iter().filter(|e| n(&e[2]) <= x && x <= n(&e[4]) && n(&e[3]) <= y && y <= n(&e[5]));
        hits.min_by_key(|e| ((n(&e[4]) - n(&e[2])) * (n(&e[5]) - n(&e[3]))) as i64).map(|e| texts(&e[1]))
    }
    fn to_front(&self, h: isize) {
        let mut w = self.world.lock();
        w["front"] = json!(h);
        if let Some(all) = w["windows"].as_array_mut()
            && let Some(i) = all.iter().position(|w| w["h"] == h)
        {
            let it = all.remove(i);
            all.insert(0, it);
        }
    }
    fn nap(&self, s: f64) {
        *self.now.lock() += s;
        loop {
            let due = {
                let (now, mut plan) = (*self.now.lock(), self.plan.lock());
                if plan.first().is_some_and(|p| p.0 <= now) { plan.remove(0).1 } else { return }
            };
            let _ = self.act(&due);
        }
    }
    fn effect(&self, what: &str) -> Result {
        let ops = {
            let mut w = self.world.lock();
            match &mut w["on"][what] {
                Value::Array(all) if all.first().is_some_and(Value::is_array) => if all.len() > 1 { all.remove(0) } else { all[0].clone() }, // another one each time
                ops => ops.clone(),
            }
        };
        if ops.is_object() { return self.act(&ops) }
        array(&ops).iter().try_for_each(|op| self.act(op))
    }
    /// One thing that happens in this world.
    pub fn act(&self, op: &Value) -> Result {
        let set = |key: &str, v: &Value| {
            let (front, mut w) = (self.front(), self.world.lock());
            if let Some(it) = w["windows"].as_array_mut().and_then(|all| all.iter_mut().find(|w| w["h"] == front)) { it[key] = v.clone() }
        };
        for (k, v) in op.as_object().into_iter().flatten() {
            let agent = self.agent();
            let agent = || agent.clone().expect("an agent");
            match k.as_str() {
                "front" => self.to_front(n(v) as isize),
                "title" | "elements" => set(k, v),
                "field" => self.world.lock()["field"] = v.clone(),
                "add" => {
                    if let Some(all) = self.world.lock()["windows"].as_array_mut() { all.push(v.clone()) }
                    self.to_front(n(&v["h"]) as isize);
                }
                "remove" => if let Some(all) = self.world.lock()["windows"].as_array_mut() { all.retain(|w| w["h"] != *v) },
                "world" => for (k, v) in v.as_object().into_iter().flatten() { self.world.lock()[k] = v.clone() },
                "later" => {
                    let (now, mut plan) = (*self.now.lock(), self.plan.lock());
                    plan.extend(array(v).iter().map(|x| (now + n(&x[0]), x[1].clone())));
                    plan.sort_by(|a, b| a.0.total_cmp(&b.0));
                }
                "nap" => self.nap(n(v)),
                "fail" => return failed(texts(v)),
                "down" => return Err(Fault::Down(texts(v))),
                "steer" => agent().steer(&texts(v)),
                "stop" => agent().stop(),
                "hear" => agent().hear(&texts(v), op["last"] == true),
                "speaking" => agent().speaking(*v == true),
                "tentative" => agent().set_tentative(&texts(v)),
                "level" => agent().set_level(&texts(v)),
                "later_open" => agent().push_later(""),
                "kill" => self.minds.lock().iter().filter(|m| m.line == *v).for_each(|m| m.dead.store(true, SeqCst)),
                "broken" => self.minds.lock().iter().filter(|m| m.line == *v).for_each(|m| m.broken.store(true, SeqCst)),
                "called" => dive_words::wake::r#use(&[json!({"say": v, "heard": []})])?,
                _ => {}
            }
        }
        Ok(())
    }
}

/// A model that says what the situation has for it, piece by piece.
pub struct Mind {
    game: Weak<Game>,
    line: String,
    kind: String,
    model: String,
    system: usize,
    fast: bool,
    dead: AtomicBool,
    broken: AtomicBool,
    turns: Mutex<usize>,
    used: Mutex<f64>,
    says: Mutex<Vec<Value>>,
}
/// How large a picture is, from its own header.
fn size_of(p: &str) -> String {
    let raw = base64::Engine::decode(&base64::engine::general_purpose::STANDARD, p).unwrap_or_default();
    let mut i = 2;
    while i + 9 < raw.len() {
        if (0xC0..=0xC2).contains(&raw[i + 1]) { return format!("{}x{}", u16::from_be_bytes([raw[i + 7], raw[i + 8]]), u16::from_be_bytes([raw[i + 5], raw[i + 6]])) }
        i += 2 + u16::from_be_bytes([raw[i + 2], raw[i + 3]]) as usize;
    }
    String::new()
}
impl Brain for Mind {
    fn kind(&self) -> &str { &self.kind }
    fn label(&self) -> String { self.line.clone() }
    fn model(&self) -> String { self.model.clone() }
    fn fast(&self) -> bool { self.fast }
    fn broad(&self) -> bool { self.model == "nemotron" }
    fn alive(&self) -> bool { !self.dead.load(SeqCst) }
    fn turns(&self) -> usize { *self.turns.lock() }
    fn used(&self) -> f64 { *self.used.lock() }
    fn warm(&self, _: f64) -> bool { !self.broken.load(SeqCst) }
    fn ask(&self, text: &str, pictures: &[String], think: bool, _: Check) -> Result {
        let Some(g) = self.game.upgrade() else { return failed("over") };
        *self.turns.lock() += 1;
        *self.used.lock() = *g.now.lock();
        g.note(json!(["ask", self.line, self.system, text, pictures.iter().map(|p| size_of(p)).collect::<Vec<_>>(), think]));
        let reply = g.replies.lock()[&self.line].as_array_mut().filter(|q| !q.is_empty()).map_or(json!("{\"a\":\"done\"}"), |q| q.remove(0));
        let reply = if let Value::Array(all) = reply { all } else { vec![reply] };
        if let Some(why) = reply.first().and_then(|r| r["refuses"].as_str()) { return failed(why) }
        *self.says.lock() = reply;
        Ok(())
    }
    fn next(&self, check: Check) -> Result<Option<String>> {
        let Some(g) = self.game.upgrade() else { return Ok(None) };
        loop {
            let x = { let mut says = self.says.lock(); if says.is_empty() { return Ok(None) } else { says.remove(0) } };
            check()?;
            match x {
                Value::String(s) => {
                    g.stamp("line");
                    return Ok(Some(s));
                }
                op => g.act(&op)?,
            }
        }
    }
    fn cancel(&self) -> Result { self.says.lock().clear(); Ok(()) }
    fn close(&self) {}
}

struct Still;
impl hands::Device for Still {
    fn cursor(&self) -> (i32, i32) { (0, 0) }
    fn set_cursor(&self, _: i32, _: i32) {}
    fn down(&self, _: i32) -> bool { false }
    fn send(&self, _: &[hands::Input]) -> bool { panic!("real input") }
    fn desktop(&self) -> (i32, i32, i32, i32) { (0, 0, 400, 300) }
}
struct FakeHands {
    g: Arc<Game>,
    apps: hands::Hands,
}
impl FakeHands {
    fn act(&self, what: Value, effect: &str) -> Result {
        self.check()?;
        self.g.note(what);
        self.g.effect(effect)
    }
}
impl Hands for FakeHands {
    fn locked(&self) -> bool { self.g.get("locked") == true }
    fn copy_all(&self) -> Result<String> { self.act(json!(["copy all"]), "copy")?; Ok(self.g.get("copied").as_str().unwrap_or("").into()) }
    fn select_text(&self, words: &str) -> Result {
        self.act(json!(["select", words]), "select")?;
        if self.g.get("copied").as_str().is_some_and(|t| t.contains(words)) { Ok(()) } else { failed("those words are not in the text like that") }
    }
    fn paste_picture(&self, p: &dive_types::Picture) -> Result {
        let orange = p.rgb.as_chunks::<3>().0.iter().filter(|c| **c == [255, 84, 38]).count();
        // LOOK=folder keeps it, to look at
        if let Some(to) = std::env::var_os("LOOK") { std::fs::write(std::path::Path::new(&to).join(if orange > 0 { "pasted_me.ppm" } else { "pasted.ppm" }), [format!("P6 {} {} 255\n", p.w, p.h).into_bytes(), p.rgb.clone()].concat()).unwrap() }
        self.act(json!(["paste picture", p.w, p.h, orange]), "paste")
    }
    fn aside(&self) -> isize { self.g.get("aside").as_i64().unwrap_or(0) as isize }
    fn taken(&self) -> isize { self.g.get("taken").as_i64().unwrap_or(0) as isize }
    fn distant(&self, h: isize) -> bool { h != 0 && self.g.get("distant").as_i64() == Some(h as i64) }
    fn meddled(&self, _: f64) -> Result<Option<bool>> { // once: after that it has looked again
        let sure = self.g.get("meddled").as_bool();
        if sure.is_some() { self.g.world.lock()["meddled"] = Value::Null }
        Ok(sure)
    }
    fn begin(&self) {
        self.g.stop.store(false, SeqCst);
        self.g.note(json!(["begin"]));
    }
    fn check(&self) -> Result { if self.stopped() { Err(Fault::Stopped) } else { Ok(()) } }
    fn stop(&self) { self.g.stop.store(true, SeqCst) }
    fn stopped(&self) -> bool { self.g.stop.load(SeqCst) }
    fn hold_until(&self, _: f64) {}
    fn held_until(&self) -> f64 { 0.0 }
    fn pause(&self, seconds: f64) -> Result {
        self.check()?;
        self.g.nap(seconds);
        self.check()
    }
    fn keys(&self, combo: &str) -> Result { self.act(json!(["keys", combo]), &format!("key:{}", combo.to_lowercase())) }
    fn press(&self, combo: &str, times: u32, ms: u32) -> Result { self.act(json!(["press", combo, times, ms]), &format!("key:{}", combo.to_lowercase())) }
    fn type_text(&self, text: &str) -> Result { self.act(json!(["type", text]), "type") }
    fn click(&self, x: f64, y: f64, button: &str, count: u32, hold: Option<&str>) -> Result {
        // something on a screen always looks different after a click, but for the first few when the world says "dead"
        let dead = n(&self.g.get("dead"));
        if dead > 0.0 { self.g.world.lock()["dead"] = json!(dead - 1.0) } else { let done = n(&self.g.get("pressed")); self.g.world.lock()["pressed"] = json!(done + 1.0) }
        if dead > 0.0 { self.g.note(json!(["click", x, y, button, count, hold])); return Ok(()) }
        self.act(json!(["click", x, y, button, count, hold]), &format!("click:{}", self.g.under(x, y).unwrap_or_default()))
    }
    fn glide(&self, x: f64, y: f64) -> Result { self.act(json!(["move", x, y]), &format!("hover:{}", self.g.under(x, y).unwrap_or_default())) }
    fn drag(&self, points: &[(f64, f64)], button: &str, hold: Option<&str>) -> Result { self.act(json!(["drag", spots(points), button, hold]), "drag") }
    fn scroll(&self, x: f64, y: f64, amount: i32) -> Result { self.act(json!(["scroll", x, y, amount]), "scroll") }
    fn find_app(&self, name: &str, strict: bool) -> Option<String> { self.apps.find_app(name, strict) }
    fn near(&self, name: &str) -> Vec<String> { self.apps.near(name) }
    fn open_app(&self, name: &str) -> Result<bool> {
        self.check()?;
        self.g.note(json!(["open", name]));
        if let Some((h, _)) = self.windows().into_iter().find(|w| w.1.to_lowercase().contains(&name.to_lowercase())) {
            self.g.to_front(h);
            return Ok(true);
        }
        let Some(app) = self.find_app(name, false) else { return failed(format!("no installed app called {name}")) };
        self.g.effect(&format!("open:{app}"))?;
        Ok(false)
    }
    fn open_url(&self, url: &str) -> Result { self.act(json!(["url", url]), "url") }
    fn open_file(&self, name: &str) -> Result<bool> {
        self.act(json!(["open file", name]), "open file")?;
        if texts(&self.g.get("closed")) == name { Ok(false) } else { failed(format!("no document called {name} was opened lately")) }
    }
    fn show_file(&self, _: &str) -> Result { Ok(()) }
    fn windows(&self) -> Vec<(isize, String)> { array(&self.g.get("windows")).iter().map(|w| (n(&w["h"]) as isize, texts(&w["title"]))).collect() }
    fn find_window(&self, title: &str) -> Option<(isize, String)> { self.windows().into_iter().find(|w| w.1.to_lowercase().starts_with(&title.to_lowercase())) }
    fn focus(&self, h: isize) -> Result {
        self.act(json!(["focus", h]), &format!("focus:{h}"))?;
        if self.g.get("stuck") != true { self.g.to_front(h) }
        Ok(())
    }
    fn to_screen(&self, h: isize, a: Area) -> Result { self.act(json!(["to_screen", h, [a.0, a.1, a.2, a.3]]), "to_screen") }
    fn raw_key(&self, name: &str, down: bool) {
        self.g.note(json!(["raw_key", name, down]));
        let _ = self.g.effect("raw");
    }
    fn raw_click(&self, x: i32, y: i32) { self.g.note(json!(["raw_click", x, y])) }
    fn raw_move(&self, x: i32, y: i32) { self.g.note(json!(["raw_move", x, y])) }
    fn cursor(&self) -> (i32, i32) { let m = self.g.get("mouse"); (n(&m[0]) as i32, n(&m[1]) as i32) }
}

struct FakeEyes(Arc<Game>);
impl Eyes for FakeEyes {
    fn look(&self, _: f64, screen: Option<usize>, windows: &[(isize, String)]) -> View {
        let (g, screens) = (&self.0, self.screens());
        g.stamp("look");
        let mut hwnd = g.front();
        let mine = self.screen_of(hwnd);
        let at = screen.filter(|n| (1..=screens.len()).contains(n)).unwrap_or(mine);
        if at != mine { hwnd = windows.iter().map(|w| w.0).find(|h| self.screen_of(*h) == at).unwrap_or(0) }
        let (w, mon) = (g.window(hwnd).unwrap_or(json!({})), screens[at - 1]);
        let shot = match w.get("shot") { None => Some((400, 300)), Some(Value::Null) => None, Some(s) => Some((n(&s[0]) as usize, n(&s[1]) as usize)) };
        let shown = shot.map(|(w, h)| { let mut p = Picture::new(w, h); p.rgb.as_chunks_mut::<3>().0.fill([90 + 40 * (n(&g.get("pressed")) as i64 % 3) as u8, 120, 200]); Arc::new(p) });
        let mouse = g.get("mouse");
        let view = View {
            jpeg: String::new(), size: shot.unwrap_or(((mon.2 - mon.0) as usize, (mon.3 - mon.1) as usize)), origin: (mon.0, mon.1), scale: 1.0, title: texts(&w["title"]), browser: dive_desk::screen::is_browser(&texts(&w["process"])), hwnd, shot: shown, at: *g.now.lock(), screen: at,
            elements: array(&w["elements"]).iter().map(element).collect(),
            mouse: mouse.is_array().then(|| (n(&mouse[0]) as i32, n(&mouse[1]) as i32)), selected: texts(&w["selected"]),
        };
        g.stamp("looked");
        view
    }
    fn settle(&self, check: Check, _: f64) -> Result { self.0.note(json!(["settle"])); self.0.effect("settle")?; check() }
    fn wait_ready(&self, check: Check, longest: f64) -> Result { self.0.note(json!(["wait_ready", longest])); check() }
    fn name_at(&self, x: i32, y: i32) -> Option<String> {
        let name = self.0.under(x as f64, y as f64);
        if name.as_ref().is_some_and(|n| array(&self.0.get("unreadable")).iter().any(|u| u == n)) { None } else { Some(name.unwrap_or_default()) }
    }
    fn text_in(&self, _: Option<(i32, i32)>) -> Option<String> { self.0.get("field").as_str().map(Into::into) }
    fn set_value(&self, x: i32, y: i32, value: &str) -> Result<String> {
        self.0.note(json!(["set_value", x, y, value]));
        self.0.effect("set")?;
        Ok(value.into())
    }
    fn grab(&self, a: Area) -> Picture {
        let mut p = Picture::new((a.2 - a.0) as usize, (a.3 - a.1) as usize);
        let looks = [90 + 40 * (n(&self.0.get("pressed")) as i64 % 3) as u8, 120, 200];
        p.rgb.as_chunks_mut::<3>().0.fill(if self.0.get("shot").is_null() && !self.0.get("windows").is_null() && self.0.get("still") == true { looks } else { [200, 30, 30] });
        p
    }
    fn screens(&self) -> Vec<Area> { let s = self.0.get("screens"); if s.is_array() { array(&s).iter().map(area).collect() } else { vec![(0, 0, 400, 300)] } }
    fn screen_of(&self, h: isize) -> usize { self.0.window(h).and_then(|w| w["screen"].as_u64()).unwrap_or(1) as usize }
    fn front(&self) -> isize { self.0.front() }
    fn title(&self, h: isize) -> String { self.0.window(h).map_or(String::new(), |w| texts(&w["title"])) }
    fn frame(&self, h: isize) -> Option<Area> { Some(self.0.rect(h)) }
    fn process(&self, h: isize) -> String { self.0.window(h).map_or(String::new(), |w| texts(&w["process"])) }
    fn is_elevated(&self, h: isize) -> bool { self.0.window(h).is_some_and(|w| w["elevated"] == true) }
    fn dpi(&self, _: isize) -> f64 { self.0.get("dpi").as_f64().unwrap_or(1.0) }
}
pub fn element(e: &Value) -> Element {
    let a = area(&json!([e[2], e[3], e[4], e[5]]));
    Element { role: texts(&e[0]), name: texts(&e[1]), l: a.0, t: a.1, r: a.2, b: a.3, state: texts(&e[6]) }
}

/// A whiteboard: white, with a dark box where something was pasted.
struct FakeDesk {
    g: Arc<Game>,
    hands: Arc<FakeHands>,
    at: (f64, f64),
    drawn: Option<Area>,
}
impl canvas::Desk for FakeDesk {
    fn open(&mut self) -> Result { self.g.note(json!(["desk", "open"])); Ok(()) }
    fn close(&mut self, well: bool) -> Result { self.g.note(json!(["desk", "close", well])); Ok(()) }
    fn grab(&mut self, a: Area) -> Picture {
        let mut p = Picture::new((a.2 - a.0) as usize, (a.3 - a.1) as usize);
        p.rgb.fill(255);
        if let Some(d) = self.drawn {
            for y in d.1.max(a.1)..d.3.min(a.3) {
                for x in d.0.max(a.0)..d.2.min(a.2) {
                    let i = ((y - a.1) as usize * p.w + (x - a.0) as usize) * 3;
                    p.rgb[i..i + 3].fill(20);
                }
            }
        }
        p
    }
    fn key(&mut self, combo: &str) -> Result {
        self.hands.check()?;
        self.g.note(json!(["desk", "key", combo]));
        self.hands.pause(0.02)
    }
    fn move_to(&mut self, x: f64, y: f64) -> Result {
        self.at = (x, y);
        self.g.note(json!(["desk", "move", x, y]));
        self.hands.pause(0.03)
    }
    fn click(&mut self, x: f64, y: f64) -> Result {
        self.g.note(json!(["desk", "click", x, y]));
        self.hands.pause(0.03)
    }
    fn press(&mut self, combo: &str, times: i64) -> Result { self.g.note(json!(["desk", "press", combo, times])); Ok(()) }
    fn pause(&mut self, seconds: f64) -> Result { self.hands.pause(seconds) }
    fn paste(&mut self, text: &str) -> Result {
        let all: Value = serde_json::from_str(text).expect("what is pasted is JSON");
        let all = array(&all["elements"]);
        let mut kinds: Vec<_> = all.iter().map(|e| texts(&e["type"])).collect();
        kinds.sort();
        let (mut l, mut t, mut r, mut b) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
        for e in all {
            let points = array(&e["points"]);
            let ends: Vec<(f64, f64)> = if points.is_empty() { vec![(0.0, 0.0), (n(&e["width"]), n(&e["height"]))] } else { points.iter().map(|p| (n(&p[0]), n(&p[1]))).collect() };
            for (x, y) in ends { (l, t, r, b) = (l.min(n(&e["x"]) + x), t.min(n(&e["y"]) + y), r.max(n(&e["x"]) + x), b.max(n(&e["y"]) + y)) }
        }
        let ((x, y), w, h) = (self.at, r - l, b - t);
        self.g.note(json!(["desk", "paste", kinds, w.round_ties_even(), h.round_ties_even()]));
        if self.g.get("deaf") != true { self.drawn = Some(((x - w / 2.0) as i32, (y - h / 2.0) as i32, (x + w / 2.0) as i32, (y + h / 2.0) as i32)) }
        Ok(())
    }
    fn copy(&mut self) -> Result<String> {
        self.g.note(json!(["desk", "copy"]));
        let all = self.g.get("board");
        Ok(json!({"type": "excalidraw/clipboard", "elements": if all.is_array() { all } else { json!([]) }}).to_string())
    }
}

/// Without what is empty, off or 0, as in Python.
fn full(all: Value) -> Value {
    let Value::Object(all) = all else { return all };
    all.into_iter().filter(|(_, v)| !(v.is_null() || *v == false || v.as_f64() == Some(0.0) || v.as_array().is_some_and(|a| a.is_empty()))).collect::<serde_json::Map<_, _>>().into()
}
fn mark(m: &Mark) -> Value {
    full(json!({"shape": m.shape, "box": m.area.map(|a| [a.0, a.1, a.2, a.3]), "points": spots(&m.points), "color": m.color.as_ref().filter(|c| !c.is_empty()), "label": m.label, "n": m.n, "text": m.text, "wide": m.wide, "fill": m.fill, "within": m.within, "paper": m.paper,
        "corners": m.corners, "plain": m.plain, "size": m.size, "halo": if m.halo { None } else { Some("no") }, "left": m.left}))
}
fn cue(m: &Cue) -> Value {
    full(json!({"k": m.k, "x": m.x, "y": m.y, "box": m.area.map(|a| [a.0, a.1, a.2, a.3]), "came": m.came.map(|c| [c.0, c.1]), "dy": m.dy, "points": spots(&m.points), "marks": m.marks.iter().map(mark).collect::<Vec<_>>(), "hwnd": m.hwnd, "words": m.words, "ink": m.ink}))
}

/// Makes the pretend models of this world.
pub fn brains(g: &Arc<Game>) -> dive_agent::Brains {
    let g = g.clone();
    Arc::new(move |kind, system, fast| {
        let ours = system.starts_with("You are Dive");
        let line = if ours || kind == "nemotron" { kind } else { "judge" };
        let tier = dive_models::claude::tier(kind);
        let gpt = g.agent().map_or("gpt-6-luna".into(), |a| a.gpt());
        let m = Arc::new(Mind {
            game: Arc::downgrade(&g), line: line.into(), kind: if tier.is_some() || kind == "chatgpt" { kind } else { "small" }.into(), model: if kind == "chatgpt" { gpt } else { kind.into() }, system: system.chars().count(),
            fast: fast && tier.is_some_and(|t| t.fast), dead: AtomicBool::new(false), broken: AtomicBool::new(false), turns: Mutex::new(0), used: Mutex::new(*g.now.lock()), says: Mutex::default(),
        });
        g.minds.lock().push(m.clone());
        Ok(m as Arc<dyn Brain>)
    })
}
/// Plays one situation and returns everything that happened.
pub fn play(case: &Value, folder: &std::path::Path) -> Vec<Value> {
    let g = played(case, folder);
    
    std::mem::take(&mut *g.trace.lock())
}
pub fn played(case: &Value, folder: &std::path::Path) -> Arc<Game> {
    dive_words::wake::r#use(&[json!({"say": "Hey Dive", "heard": []})]).expect("a name");
    let g = Arc::new(Game::default());
    *g.world.lock() = case["world"].clone();
    if !g.get("on").is_object() { g.world.lock()["on"] = json!({}) }
    (*g.now.lock(), *g.replies.lock(), *g.yes.lock()) = (1000000.0, case["replies"].clone(), array(&case["yes"]).to_vec());
    let o = &case["set"];
    let (claude, key) = (o["claude"] != false, o["key"] != false);
    let _ = std::fs::remove_dir_all(folder);
    if case["saved"].is_object() {
        std::fs::create_dir_all(folder.join("data")).expect("a folder");
        std::fs::write(folder.join("data/commands.json"), case["saved"].to_string()).expect("the saved commands");
    }
    let apps = array(&g.get("apps")).iter().map(|a| (texts(a), texts(a))).collect();
    let hands = Arc::new(FakeHands { g: g.clone(), apps: hands::Hands::with(Box::new(Still), apps) });
    let account = dive_models::signin::Account::at(Some(folder.join("account")), "http://127.0.0.1:9", "http://127.0.0.1:9");
    if o["chatgpt"] == true { account.set("refresh_token", json!("x")) }
    let mut setup = Setup::with(folder, hands.clone(), Arc::new(FakeEyes(g.clone())));
    macro_rules! with { (|$g:ident, $($a:pat_param),*| $body:expr) => {{ let $g = g.clone(); Arc::new(move |$($a),*| $body) }} }
    setup.model = o["model"].as_str().unwrap_or("haiku").into();
    setup.fast = o["fast"] == true;
    setup.account = Some(Arc::new(account));
    setup.on_step = with!(|g, text, kind| g.note(json!(["step", text, kind])));
    setup.on_cue = with!(|g, m| g.note(json!(["cue", cue(&m)])));
    setup.confirm = with!(|g, reason, code| {
        g.note(json!(["confirm", reason, code]));
        let _ = g.effect("confirm");
        let yes = { let mut all = g.yes.lock(); if all.is_empty() { json!(true) } else { all.remove(0) } };
        if yes.is_object() { let _ = g.act(&yes); }
        yes == true || yes["yes"] == true
    });
    setup.brains = Some(brains(&g));
    let desk = hands.clone();
    setup.pc = Pc {
        has_claude: Arc::new(move || claude),
        has_key: Arc::new(move || key),
        browser: with!(|g,| g.get("browser").as_str().map(Into::into)),
        work_area: Arc::new(|a: Area| (a.0, a.1, a.2, a.3 - 40)),
        inside: with!(|g, h| Some(g.rect(h))),
        owner: with!(|g, _, _| n(&g.get("owner")) as isize),
        read_words: with!(|g, _| Ok(array(&g.get("words")).iter().map(|l| array(l).iter().map(|w| (texts(&w[0]), n(&w[1]), n(&w[2]), n(&w[3]), n(&w[4]))).collect()).collect())),
        board: Some(with!(|g,| Box::new(FakeDesk { g: g.clone(), hands: desk.clone(), at: (0.0, 0.0), drawn: Some(g.get("drawn")).filter(Value::is_array).map(|d| area(&d)) }) as Box<dyn canvas::Desk + Send>)),
        run_script: with!(|g, script, given, _| {
            g.note(json!(["script", script, given]));
            let got = g.get("script");
            if got.is_object() { g.act(&got)? }
            Ok(texts(&got))
        }),
        date: Arc::new(|| "Wednesday 23 December 2026, 14:05".into()),
        watch: None,
        reader: Some(with!(|g, question, saw, _| {
            g.note(json!(["web", question]));
            saw("search", "tea sleep");
            for kind in ["found", "open", "read"] { saw(kind, "https://example.org/a") }
            Ok(g.get("report").to_string())
        })),
        web: dive_agent::web::Web {
            weather: with!(|g, place, at| { g.note(json!(["weather", place, at.map(|a| [a.0, a.1])])); let w = g.get("weather"); if w.is_object() { dive_memory::facts::weather_of(&w, if place.is_empty() { "Home" } else { place }, false).ok_or(Fault::Failed("no weather".into())) } else { Err(Fault::Failed("there is no web here".into())) } }),
            read: with!(|g, urls, q, _| { g.note(json!(["pages", urls, q])); let all = g.get("pages"); Ok(urls.iter().filter_map(|u| Some((u.clone(), all[u.as_str()].as_str()?.to_string()))).collect()) }),
            picture: with!(|g, url, _| { g.note(json!(["picture", url])); if url.starts_with("https://") { Ok("made/shown.jpg".into()) } else { Err(Fault::Failed("only public https pages can be read".into())) } }),
            search: Some(with!(|g, q, _| { g.note(json!(["search", q])); match g.get("search").as_str() { Some(s) => Ok(s.into()), None => Err(Fault::Failed("nothing".into())) } })),
        },
        clock: Some(Clock { now: with!(|g,| *g.now.lock()), nap: with!(|g, s| g.nap(s)) }),
    };
    let a = Agent::new(setup);
    let _ = g.agent.set(Arc::downgrade(&a));
    if o["core"] != false {
        let (g1, g2, g3) = (g.clone(), g.clone(), g.clone());
        let g6 = g.clone();
        a.set_on_find(move |m| { g6.note(json!(["find", m])); r"1 found, newest first:\nD:\Notes\plan.txt  2 KB  2026-12-20 10:00".replace("\\n", "\n") });
        a.set_on_research(move |q, then, instead| g1.note(json!(["research", q, then, instead])));
        a.set_on_when(move |what, then, h, title, _sign| { g2.note(json!(["when", what, then, h, title])); Ok(()) });
        let g5 = g.clone();
        a.set_on_inbox(move |i, h, title| { g5.note(json!(["inbox", i.who, i.answers, i.say, i.as_me, i.away, i.off, h, title])); Ok(if i.off { "I’ve stopped" } else { "I’m watching" }.into()) });
        let (g4, there) = (g.clone(), array(&case["world"]["written"]).iter().filter_map(|l| l.as_str().map(String::from)).collect::<Vec<_>>());
        a.set_written(move || there.clone());
        a.set_on_write(move |w| {
            g4.note(json!(["write", w.n, w.text, w.color, w.size, w.done, format!("{:?}", w.place), w.off]));
            if w.n == Some(9) { Err(Fault::Failed("nothing with n 9 is written on the screen now".into())) } else { Ok(()) }
        });
        a.set_on_wake(move |phrase, add| { g3.note(json!(["wake", phrase, add])); (phrase == "Hey Siri").then(|| "That name is taken".into()) });
    }
    if o["harm"].is_array() {
        let (g, harm) = (g.clone(), o["harm"].clone());
        a.set_harmful(move |act, _, title| { g.note(json!(["harmful", act, title])); array(&harm).contains(&act["on"]) });
    }
    if let Some(reply) = case["ordered"].as_str() {
        let (g, reply) = (g.clone(), reply.to_string());
        a.set_ordered(move |step| { g.note(json!(["ordered", step])); dive_words::judge::ruling(&reply) });
    }
    if let Some(m) = o["memory"].as_str() { let m = m.to_string(); a.set_memory(move || m.clone()) }
    for c in array(&case["say"]) { one(&g, &a, c) }
    let _ = std::fs::remove_dir_all(folder);
    g
}
/// One thing that Core asks of the agent.
fn one(g: &Game, a: &Agent, c: &Value) {
    let c = if c.is_string() { json!({"run": c}) } else { c.clone() };
    g.note(json!(["---"]));
    g.nap(1.0);
    for (k, v) in c.as_object().into_iter().flatten() {
        match k.as_str() {
            "named" => a.set_named(*v == true),
            "by_name" => a.set_by_name(*v == true),
            "again" => a.set_again(&texts(v)),
            "mended" => a.set_mended(&texts(v)),
            "level" => a.set_level(&texts(v)),
            "kept" => a.set_kept(&texts(v)),
            "gpt" => a.set_gpt(&texts(v)),
            _ => {}
        }
    }
    for op in array(&c["before"]) { let _ = g.act(op); }
    let work = || -> Result {
        let look = || a.eyes.look(0.35, None, &[]);
        if let Some(text) = c["guess"].as_str() { a.guess(text, &look(), c["early"] == true) }
        for op in array(&c["after"]) { g.act(op)? }
        if let Some(call) = c["call"].as_str() {
            let arg = |i: usize| texts(&c["args"][i]);
            let or = |i: usize, other: &str| c["args"][i].as_str().unwrap_or(other).to_string();
            let mut got = Value::Null;
            match call {
                "who_for" => got = json!(a.who_for(&arg(0), dive_words::judge::PROMPT)?),
                "answer_to" => got = json!(a.answer_to(&arg(0))?),
                "ask_once" => got = json!(a.ask_once(&arg(0), &arg(1))?),
                "say_first" => a.say_first(&arg(0), &or(1, "They called you by name and said nothing else"), &arg(2)),
                "learn_about" => a.learn_about(&arg(0), &arg(1), &or(2, "research")),
                "renamed" => a.renamed(),
                "ready_to_ask" => a.ready_to_ask(),
                "use" => a.use_model(&arg(0), &arg(1), c["args"][2] == true),
                "close" => a.close(),
                "spare" => got = json!(a.spare().is_some()),
                "messaging" => got = json!(a.messaging()),
                "talking" => got = json!(a.talking()),
                "take_steers" => got = json!(!a.take_steers().is_empty()),
                other => panic!("no call {other}"),
            }
            g.note(json!(["got", got]));
        }
        if let Some(text) = c["run"].as_str() {
            let view = (c["view"] == true).then(look);
            g.nap(n(&c["old"]));
            let got = a.run(text, view)?;
            g.note(json!(["result", got]));
        }
        Ok(())
    };
    match work() {
        Ok(()) => {}
        Err(Fault::Stopped) => g.note(json!(["stopped"])),
        Err(e) => g.note(json!(["failed", e.to_string()])),
    }
    g.note(json!(["state", {"who": a.who(), "recent": a.recent(), "aside": a.aside(), "later": a.later(), "news": a.news(), "ink": a.ink(), "kept": a.kept(), "card": a.card(), "sent": a.sent(), "refused": a.refused(),
        "log": a.log().iter().map(|(t, x)| json!([t, x])).collect::<Vec<_>>(), "now": *g.now.lock()}]));
}
/// Hands that only know these apps and windows.
pub fn plain_hands(apps: &[Value], windows: &[Value]) -> Arc<dyn Hands> {
    let g = Arc::new(Game::default());
    *g.world.lock() = json!({"on": {}, "windows": windows.iter().enumerate().map(|(i, t)| json!({"h": i + 1, "title": t})).collect::<Vec<_>>()});
    Arc::new(FakeHands { g, apps: hands::Hands::with(Box::new(Still), apps.iter().map(|a| (texts(a), texts(a))).collect()) })
}
/// Hands and eyes for this world, on their own.
pub fn pc(world: Value) -> (Arc<Game>, Arc<dyn Hands>, Arc<dyn Eyes>) {
    let g = Arc::new(Game::default());
    *g.world.lock() = world;
    *g.now.lock() = dive_types::now();
    (g.clone(), Arc::new(FakeHands { g: g.clone(), apps: hands::Hands::with(Box::new(Still), vec![]) }), Arc::new(FakeEyes(g)))
}
impl Game {
    /// What happened since the last time.
    pub fn take(&self) -> Vec<Value> { std::mem::take(&mut *self.trace.lock()) }
}
