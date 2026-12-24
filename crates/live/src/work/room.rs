//! One lane of the test: Dive with its real eyes, mouse and keyboard on a desktop of its own that nobody sees, a browser with the made-up apps in front of it, and the words as they come from the ears.
use std::path::PathBuf;
use std::sync::Arc;

use dive_desk::browser::Browser;
use dive_desk::hands::Hands as Mouse;
use dive_desk::page::{self, Copied};
use dive_desk::{apart, screen};
use dive_glass::cues::Cue;
use dive_types::{Area, Brain, Check, Eyes, Hands, Picture, Result, Value, View, failed, json, now};
use parking_lot::Mutex;

use super::site::Site;
use crate::pretend::nap;
use crate::session::{Body, FakeEars, Scene, Setting};
use crate::util::temp;

/// Says what a file says, one reply after the other with an empty line between them, and then only done. So that a tool can be tried without a model: DIVE_SCRIPT names the file. All it is told goes to standard error.
struct Script {
    left: Mutex<std::collections::VecDeque<String>>,
    now: Mutex<Option<String>>,
}
impl Script {
    fn from(path: &str) -> Script {
        let text = std::fs::read_to_string(path).unwrap_or_default().replace("\r\n", "\n");
        Script { left: Mutex::new(text.split("\n\n").map(|r| r.trim().to_string()).filter(|r| !r.is_empty()).collect()), now: Mutex::default() }
    }
}
impl Brain for Script {
    fn kind(&self) -> &str { "haiku" }
    fn label(&self) -> String { "a file".into() }
    fn model(&self) -> String { "a file".into() }
    fn alive(&self) -> bool { true }
    fn turns(&self) -> usize { 0 }
    fn used(&self) -> f64 { now() }
    fn warm(&self, _: f64) -> bool { true }
    fn ask(&self, text: &str, pictures: &[String], _: bool, _: Check) -> Result {
        eprintln!("--- {:.1} {} picture(s)\n{text}", now() % 1000.0, pictures.len());
        *self.now.lock() = Some(self.left.lock().pop_front().unwrap_or("{\"a\":\"done\"}".into()) + "\n");
        Ok(())
    }
    fn next(&self, _: Check) -> Result<Option<String>> { Ok(self.now.lock().take()) }
    fn cancel(&self) -> Result { Ok(()) }
    fn close(&self) {}
}

/// Installed here, for commands that open something.
const APPS: [&str; 8] = ["Calculator", "File Explorer", "Notepad", "Paint", "Settings", "Spotify", "Windows Terminal", "Browser"];

/// The browser in this room: one window for each app of the task.
struct Rack {
    browser: Browser,
    /// target, session
    open: Mutex<Vec<(String, String)>>,
    copied: Mutex<Copied>,
}
impl Rack {
    fn window(&self, url: &str) -> Result<()> {
        let b = &self.browser;
        let target = b.ask("", "Target.createTarget", json!({"url": "about:blank", "newWindow": true}))?["targetId"].as_str().unwrap_or("").to_string();
        let session = b.ask("", "Target.attachToTarget", json!({"targetId": target, "flatten": true}))?["sessionId"].as_str().unwrap_or("").to_string();
        b.ask(&session, "Page.enable", json!({}))?;
        page::private(b, &session);
        let w = b.ask("", "Browser.getWindowForTarget", json!({"targetId": target}))?["windowId"].clone();
        b.ask("", "Browser.setWindowBounds", json!({"windowId": w, "bounds": {"windowState": "maximized"}}))?;
        b.ask(&session, "Page.navigate", json!({"url": url}))?;
        self.open.lock().push((target, session));
        Ok(())
    }
    fn clear(&self) {
        for (target, _) in self.open.lock().drain(..) { let _ = self.browser.ask_for("", "Target.closeTarget", json!({"targetId": target}), 3.0); }
    }
    /// The page in the window in front.
    fn front(&self) -> Option<String> {
        let title = dive_desk::win::title(apart::front());
        let all = self.browser.ask("", "Target.getTargets", json!({})).ok()?;
        let open = self.open.lock();
        all["targetInfos"].as_array()?.iter().filter(|i| i["title"].as_str().is_some_and(|t| !t.is_empty() && title.starts_with(t))).find_map(|i| open.iter().find(|o| i["targetId"] == o.0.as_str()).map(|o| o.1.clone()))
    }
}

struct Fingers {
    mouse: Mouse,
    rack: Arc<Rack>,
}
impl Fingers {
    /// Copying and pasting without the clipboard of Windows, which belongs to whoever sits at this PC.
    fn clip(&self, combo: &str, send: impl Fn() -> Result) -> Result {
        let keys: Vec<String> = combo.to_lowercase().split('+').map(|k| k.trim().to_string()).collect();
        let what = match (keys.iter().any(|k| k == "ctrl"), keys.last().map(String::as_str)) { (true, Some("c")) => "copy", (true, Some("x")) => "cut", (true, Some("v")) => "paste", _ => return send() };
        let Some(session) = self.rack.front() else { return failed("nothing here takes that key") };
        page::hush(&self.rack.browser, &[&session])?;
        send()?;
        nap(0.04);
        page::clipboard(&self.rack.browser, &[&session], what, &mut self.rack.copied.lock())
    }
}
/// A place in the page in front.
struct Spot<'a> { browser: &'a Browser, page: String, x: f64, y: f64 }
impl Spot<'_> {
    fn send(&self, mut event: Value) -> Result {
        (event["x"], event["y"]) = (json!(self.x), json!(self.y));
        self.browser.ask(&self.page, "Input.dispatchMouseEvent", event).map(|_| ())
    }
}
/// A real mouse stays where it is. Windows knows of no mouse on this desktop and tells a page at once that it left, so within a page the browser itself plays the mouse.
impl Fingers {
    fn in_page(&self, x: f64, y: f64) -> Option<Spot<'_>> {
        if apart::root_at(x as i32, y as i32) != apart::front() { return None } // an open list lies over the page
        let (page, b) = (self.rack.front()?, &self.rack.browser);
        let at = b.ask(&page, "Runtime.evaluate", json!({"expression": "[screenX + (outerWidth - innerWidth) / 2, screenY + outerHeight - innerHeight - Math.max(0, (outerWidth - innerWidth) / 2)]", "returnByValue": true})).ok()?;
        let [left, top] = [0, 1].map(|i| at["result"]["value"][i].as_f64());
        let (x, y) = (x - left?, y - top?);
        (x >= 0.0 && y >= 0.0).then_some(Spot { browser: b, page, x, y })
    }
    fn rest(&self, p: &Spot) -> Result { p.send(json!({"type": "mouseMoved"})) }
}
impl Hands for Fingers {
    fn begin(&self) { self.mouse.begin() }
    fn check(&self) -> Result { self.mouse.check() }
    fn stop(&self) { self.mouse.stop() }
    fn stopped(&self) -> bool { self.mouse.stopped() }
    fn hold_until(&self, at: f64) { self.mouse.hold_until(at) }
    fn held_until(&self) -> f64 { self.mouse.held_until() }
    fn pause(&self, seconds: f64) -> Result { self.mouse.pause(seconds) }
    fn keys(&self, combo: &str) -> Result { self.clip(combo, || self.mouse.keys(combo)) }
    fn press(&self, combo: &str, times: u32, ms: u32) -> Result { self.clip(combo, || self.mouse.press(combo, times, ms)) }
    fn type_text(&self, text: &str) -> Result { self.mouse.type_text(text) }
    fn click(&self, x: f64, y: f64, button: &str, count: u32, hold: Option<&str>) -> Result {
        self.check()?;
        let Some(p) = self.in_page(x, y) else { return self.mouse.click(x, y, button, count, hold) };
        self.rest(&p)?;
        nap(0.02); // a frame, in which the page shows what belongs under the mouse
        let keys = hold.unwrap_or("").to_lowercase().split('+').map(|k| match k.trim() { "alt" => 1, "ctrl" => 2, "win" => 4, "shift" => 8, _ => 0 }).sum::<i32>();
        for n in 1..=count.clamp(1, 3) {
            for kind in ["mousePressed", "mouseReleased"] { p.send(json!({"type": kind, "button": button, "buttons": if kind == "mousePressed" { match button { "right" => 2, "middle" => 4, _ => 1 } } else { 0 }, "clickCount": n, "modifiers": keys}))? }
        }
        Ok(())
    }
    fn glide(&self, x: f64, y: f64) -> Result { self.mouse.glide(x, y) }
    fn move_to(&self, x: f64, y: f64) -> Result {
        self.check()?;
        match self.in_page(x, y) { Some(p) => self.rest(&p), None => self.mouse.move_to(x, y) }
    }
    fn own_escape(&self) -> f64 { self.mouse.own_escape() }
    fn drag(&self, points: &[(f64, f64)], button: &str, hold: Option<&str>) -> Result { self.mouse.drag(points, button, hold) }
    fn scroll(&self, x: f64, y: f64, amount: i32) -> Result { self.mouse.scroll(x, y, amount) }
    fn find_app(&self, name: &str, strict: bool) -> Option<String> { self.mouse.find_app(name, strict) }
    fn near(&self, name: &str) -> Vec<String> { self.mouse.near(name) }
    fn open_app(&self, name: &str) -> Result<bool> {
        self.check()?;
        if let Some((hwnd, _)) = self.find_window(name) { return self.focus(hwnd).map(|_| true) }
        self.mouse.app_to_open(name)?; // the usual words when there is no such app
        failed(format!("{name} does not start on this PC right now"))
    }
    fn open_url(&self, url: &str) -> Result {
        self.check()?;
        if url.contains("127.0.0.1") { return self.rack.window(url) }
        failed("this PC has no connection to the internet right now")
    }
    fn show_file(&self, _: &str) -> Result { failed("no files here") }
    fn windows(&self) -> Vec<(isize, String)> { self.mouse.windows().into_iter().filter(|w| !w.1.starts_with("about:blank") && !w.1.starts_with("New Tab") && !w.1.starts_with("Untitled")).collect() }
    fn find_window(&self, title: &str) -> Option<(isize, String)> {
        let t = title.trim().to_lowercase();
        self.windows().into_iter().find(|w| { let n = w.1.to_lowercase(); n == t || n.starts_with(&t) || n.contains(&format!("| {t}")) })
    }
    fn focus(&self, hwnd: isize) -> Result {
        self.check()?;
        apart::activate(hwnd);
        Ok(())
    }
    fn to_screen(&self, hwnd: isize, area: Area) -> Result { self.mouse.to_screen(hwnd, area) }
    fn raw_key(&self, name: &str, down: bool) { self.mouse.raw_key(name, down) }
    fn raw_click(&self, x: i32, y: i32) { self.mouse.raw_click(x, y) }
    fn raw_move(&self, x: i32, y: i32) { self.mouse.raw_move(x, y) }
    fn cursor(&self) -> (i32, i32) { self.mouse.cursor() }
}
/// The real eyes. Only the place of the mouse is that of the mouse in this room.
struct Sight(screen::Eyes, Arc<Fingers>);
impl Eyes for Sight {
    fn look(&self, wait: f64, on: Option<usize>, windows: &[(isize, String)]) -> View { View { mouse: Some(self.1.cursor()), ..Eyes::look(&self.0, wait, on, windows) } }
    fn settle(&self, check: Check, longest: f64) -> Result { Eyes::settle(&self.0, check, longest) }
    fn wait_ready(&self, check: Check, longest: f64) -> Result { Eyes::wait_ready(&self.0, check, longest) }
    fn name_at(&self, x: i32, y: i32) -> Option<String> { Eyes::name_at(&self.0, x, y) }
    fn set_value(&self, x: i32, y: i32, value: &str) -> Result<String> { Eyes::set_value(&self.0, x, y, value) }
    fn text_in(&self, at: Option<(i32, i32)>) -> Option<String> { Eyes::text_in(&self.0, at) }
    fn cursor_at(&self, x: i32, y: i32) -> Option<bool> { Eyes::cursor_at(&self.0, x, y) }
    fn grab(&self, area: Area) -> Picture { Eyes::grab(&self.0, area) }
    fn screens(&self) -> Vec<Area> { Eyes::screens(&self.0) }
    fn screen_of(&self, hwnd: isize) -> usize { Eyes::screen_of(&self.0, hwnd) }
    fn front(&self) -> isize { Eyes::front(&self.0) }
    fn title(&self, hwnd: isize) -> String { Eyes::title(&self.0, hwnd) }
    fn frame(&self, hwnd: isize) -> Option<Area> { Eyes::frame(&self.0, hwnd) }
    fn process(&self, hwnd: isize) -> String { Eyes::process(&self.0, hwnd) }
    fn is_elevated(&self, hwnd: isize) -> bool { Eyes::is_elevated(&self.0, hwnd) }
    fn dpi(&self, hwnd: isize) -> f64 { Eyes::dpi(&self.0, hwnd) }
}

/// Where a mark is on the screen. Of an arrow only its tip counts.
fn boxed(m: &dive_glass::glass::Mark) -> Option<[f64; 4]> {
    if let Some(a) = m.area { return Some([a.0, a.1, a.2, a.3]) }
    let last = m.points.last()?;
    if m.shape == "arrow" { return Some([last.0 - 20.0, last.1 - 20.0, last.0 + 20.0, last.1 + 20.0]) }
    Some(m.points.iter().fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |b, p| [b[0].min(p.0), b[1].min(p.1), b[2].max(p.0), b[3].max(p.1)]))
}

/// Answers a line with the name of a task by a line with what came of it, until there are no more.
pub fn serve(site: Arc<Site>, tasks: &[Value], model: &str, out: PathBuf) -> bool {
    dive_desk::dpi_aware();
    if !apart::here() {
        eprintln!("a room only opens on a desktop of its own");
        return false;
    }
    let folder = temp("dive_room_");
    let browser = match Browser::start(&apart::name(), &folder.join("profile"), &[]) { Ok(b) => b, Err(e) => { eprintln!("{e}"); return false } };
    let _ = browser.as_usual(); // it stands for the user's own
    let rack = Arc::new(Rack { browser, open: Mutex::default(), copied: Mutex::default() });
    let _ = rack.browser.ask("", "Browser.setDownloadBehavior", json!({"behavior": "allow", "downloadPath": folder.join("got")}));
    // the window it starts with is not part of the scene
    if let Ok(all) = rack.browser.ask("", "Target.getTargets", json!({})) {
        for i in all["targetInfos"].as_array().into_iter().flatten().filter(|i| i["type"] == "page") {
            if let Ok(w) = rack.browser.ask("", "Browser.getWindowForTarget", json!({"targetId": i["targetId"]})) { let _ = rack.browser.ask("", "Browser.setWindowBounds", json!({"windowId": w["windowId"], "bounds": {"windowState": "minimized"}})); }
        }
    }
    for line in std::io::stdin().lines().map_while(std::result::Result::ok) {
        let Some(task) = tasks.iter().find(|t| t["id"] == line.trim()) else { continue };
        let got = play(&site, &rack, task, model, &out);
        println!("RESULT {got}");
        rack.clear();
    }
    rack.browser.close();
    let _ = std::fs::remove_dir_all(&folder);
    true
}

fn play(site: &Site, rack: &Arc<Rack>, task: &Value, model: &str, out: &std::path::Path) -> Value {
    let id = task["id"].as_str().unwrap_or("").to_string();
    site.visit(&id, task);
    *rack.copied.lock() = Copied::default();
    let list: Vec<(String, String)> = APPS.iter().map(|a| (a.to_lowercase(), a.to_lowercase())).collect();
    let fingers = Arc::new(Fingers { mouse: Mouse::with(Box::new(apart::Posted::default()), list), rack: rack.clone() });
    let ears = Arc::new(FakeEars::default());
    let mut set = Setting::new(model);
    set.ears = Some(ears.clone());
    set.any_size = true;
    if let Ok(path) = std::env::var("DIVE_SCRIPT") {
        let script = Arc::new(Script::from(&path));
        set.brains = Some(Arc::new(move |_: &str, system: &str, _| Ok(if system.starts_with("You are Dive") { script.clone() as Arc<dyn Brain> } else { Arc::new(Script::from("")) })));
    }
    let real = dive_core::Pc::real(Arc::new(Mouse::with(Box::new(apart::Posted::default()), vec![])));
    (set.pc.reader, set.pc.is_window) = (real.reader, real.is_window);
    let drawn: Arc<Mutex<Vec<Cue>>> = Arc::default();
    let into = drawn.clone();
    let agent_pc = dive_agent::Pc {
        inside: Arc::new(screen::inside), work_area: Arc::new(screen::work_area), owner: Arc::new(dive_glass::glass::owner), read_words: Arc::new(dive_desk::sight::read), browser: set.browser.clone(),
        date: Arc::new(|| "Wednesday 11 March 2026, 10:05".into()),
        ..dive_agent::Pc::default()
    };
    // Core starts its conversations while the pages load
    let scene = Scene::over(Body { hands: fingers.clone(), eyes: Arc::new(Sight(screen::Eyes::new(), fingers.clone())), agent_pc, on_cue: Arc::new(move |c| {
        let mut all = into.lock();
        match c.k.as_str() { "mark" => all.push(c), "unmark" | "clear" => all.clear(), _ => {} }
    }) }, "dive_work_", set);
    for app in task["apps"].as_array().into_iter().flatten().rev() {
        if let Err(e) = rack.window(&site.address(&id, app.as_str().unwrap_or(""))) { return json!({"id": id, "error": e.to_string()}) }
    }
    let begun = now();
    while task["apps"].as_array().into_iter().flatten().any(|a| !site.told(&id).contains_key(a.as_str().unwrap_or(""))) && now() - begun < 15.0 { nap(0.05) }
    let first = dive_desk::win::title(apart::front());
    // the page says where it is on the screen as soon as the mouse passes over it
    for p in [(900.0, 700.0), (905.0, 705.0)] { let _ = fingers.mouse.move_to(p.0, p.1); nap(0.03); }
    scene.warm_to_listen(30.0);
    // their browser runs all day and has described itself to Dive before. Only the first answer after its start is slow
    let eyes = screen::Eyes::new();
    for _ in 0..5 { if !eyes.look(2.0, None, &[]).elements.is_empty() { break } }

    let words: Vec<&str> = std::iter::once(&task["say"]).chain(task["then"].as_array().into_iter().flatten()).filter_map(Value::as_str).collect();
    let limit = if task["kind"] == "realtime" { 170.0 } else { 120.0 };
    let (start, mut took, mut asked) = (now(), vec![], vec![]);
    let said = |scene: &Scene| scene.core.get(|s| s.history.iter().rev().filter_map(|h| h["result"].as_str().map(str::to_string)).chain(scene.agent.card().map(|c| c.to_string())).collect::<Vec<_>>().join("\n"));
    let boxes = || drawn.lock().iter().flat_map(|c| c.marks.iter().filter_map(boxed).collect::<Vec<_>>()).collect::<Vec<_>>();
    let mut done = super::site::check(task, &site.told(&id), "", &[]);
    for (i, text) in words.iter().enumerate() {
        let at = crate::everyday::hear(&scene, &ears, &if i == 0 { format!("hey dive {text}") } else { text.to_string() });
        let left = |t: f64| (t - (now() - at)).max(1.0);
        asked.extend(settle(&scene, left(limit)));
        took.push(now() - at);
        if i + 1 < words.len() { continue }
        // a page tells what it has a moment later, on a busy PC much later, and some things are only done when their time has come
        let mut rested = 0.0;
        loop {
            // the browser's own mouse tells the page nothing about where it is on the screen, a real one does
            if !boxes().is_empty() { for p in [(900.0, 700.0), (905.0, 705.0)] { let _ = fingers.mouse.move_to(p.0, p.1); nap(0.03); } }
            nap(0.4);
            done = super::site::check(task, &site.told(&id), &said(&scene), &boxes());
            let waits = !scene.core.quiet.watches().is_empty() || !scene.core.quiet.work.live().is_empty() || scene.busy();
            if waits { rested = 0.0 } else if rested == 0.0 { rested = now() }
            if done.wrong.is_empty() || !waits && now() - rested > 4.0 || now() - at > limit { break }
            if !waits { continue }
            asked.extend(settle(&scene, left(limit)));
            took[i] = now() - at;
        }
    }
    if let Some(b) = scene.agent.brain() { let _ = b.cancel(); } // so that its last words are in the notes too
    let (steps, trace) = (scene.events.lock().iter().filter(|e| e.1["type"] == "step").map(|e| format!("{:6.1} {} {}", e.0 - start, e.1["step"]["kind"].as_str().unwrap_or(""), e.1["step"]["text"].as_str().unwrap_or(""))).collect::<Vec<_>>(), scene.trace.lock());
    let shown: Vec<String> = scene.events.lock().iter().filter(|e| e.1["type"] == "state").map(|e| format!("{:6.1} {}: {}", e.0 - start, e.1["phase"].as_str().unwrap_or(""), e.1["text"].as_str().unwrap_or(""))).collect();
    let lines: Vec<String> = trace.lines.iter().map(|l| format!("{:6.1} {}", l.0 - start, l.1)).collect();
    let ok = done.wrong.is_empty();
    let _ = std::fs::write(out.join(format!("{id}.txt")), format!("{}\n{id} [{} {}] in front: {first}\n{}\n\nanswers:\n{}\n\nasked: {asked:?}\nwrong: {:#?}\n\nsteps:\n{}\n\nshown:\n{}\n\ntalk:\n{}\n",
        if ok { "ok" } else { "FAILED" }, task["kind"].as_str().unwrap_or(""), task["level"], words.join("\n"), said(&scene), done.wrong, steps.join("\n"), shown.join("\n"), lines.join("\n")));
    if !ok {
        let _ = std::fs::write(out.join(format!("{id}.json")), json!(site.told(&id)).to_string()); // what the pages said they have
        let mut last = View { shot: Some(Arc::new(screen::grab(screen::screens()[0]))), ..View::default() };
        if let Ok(jpeg) = base64::Engine::decode(&base64::engine::general_purpose::STANDARD, last.picture(1568)) { let _ = std::fs::write(out.join(format!("{id}.jpg")), jpeg); }
    }
    let turns = trace.turns;
    drop(trace);
    let (answer, by) = (said(&scene), scene.agent.who());
    scene.close();
    json!({"id": id, "kind": task["kind"], "level": task["level"], "ok": ok, "good": done.good, "of": done.of, "wrong": done.wrong, "secs": took, "turns": turns, "asked": asked, "said": answer, "by": by})
}
/// Until it rests. Whoever asked for something says yes when Dive wants to be sure. The questions are returned.
fn settle(scene: &Scene, limit: f64) -> Vec<String> {
    let (end, mut asked) = (now() + limit, vec![]);
    nap(0.02);
    while scene.busy() && now() < end {
        if let Some(reason) = scene.core.get(|s| (s.asking && s.answered.is_none()).then(|| s.about.0.clone())) {
            asked.push(reason);
            nap(0.6);
            scene.core.answer(true);
        }
        nap(0.01);
    }
    if scene.busy() { scene.core.stop() }
    nap(0.03);
    asked
}
