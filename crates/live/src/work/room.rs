//! One lane of the test: Dive with its real eyes, mouse and keyboard on a desktop of its own that nobody sees, a browser with the made-up apps in front of it, and the words as they come from the ears.
use std::path::PathBuf;
use std::sync::Arc;

use dive_desk::browser::Browser;
use dive_desk::hands::Hands as Mouse;
use dive_desk::page::{self, Copied};
use dive_desk::{apart, beside, screen};
use dive_glass::cues::Cue;
use dive_types::{Area, Brain, Check, Eyes, Hands, Picture, Result, Value, View, failed, json, now};
use parking_lot::Mutex;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};

use super::site::Site;
use crate::pretend::nap;
use crate::session::{Body, FakeEars, Scene, Setting};
use crate::spoken::Spoken;
use crate::util::{temp, untemp};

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

/// How long a call to the eyes or the hands took, for finding out what is slow: DIVE_PROF names the file.
fn timed<T>(what: &str, f: impl FnOnce() -> T) -> T {
    static INTO: std::sync::LazyLock<Option<std::path::PathBuf>> = std::sync::LazyLock::new(|| std::env::var_os("DIVE_PROF").map(Into::into));
    let Some(file) = &*INTO else { return f() };
    let begun = now();
    let out = f();
    let line = json!({"at": begun, "what": what, "ms": ((now() - begun) * 10_000.0).round() / 10.0});
    if let Ok(mut f) = std::fs::File::options().create(true).append(true).open(file) { let _ = std::io::Write::write_all(&mut f, format!("{line}\n").as_bytes()); }
    out
}

/// Installed here, for commands that open something.
const APPS: [&str; 8] = ["Calculator", "File Explorer", "Notepad", "Paint", "Settings", "Spotify", "Windows Terminal", "Browser"];

/// The browser in this room: one window for each app of the task.
pub(super) struct Rack {
    pub(super) browser: Browser,
    /// target, session
    pub(super) open: Mutex<Vec<(String, String)>>,
    copied: Mutex<Copied>,
}
impl Rack {
    pub(super) fn window(&self, url: &str) -> Result<()> {
        let b = &self.browser;
        let target = b.ask("", "Target.createTarget", json!({"url": "about:blank", "newWindow": true}))?["targetId"].as_str().unwrap_or("").to_string();
        let session = b.ask("", "Target.attachToTarget", json!({"targetId": target, "flatten": true}))?["sessionId"].as_str().unwrap_or("").to_string();
        b.ask(&session, "Page.enable", json!({}))?;
        page::private(b, &session);
        b.ask(&session, "Page.addScriptToEvaluateOnNewDocument", json!({"source": NO_PRINTS, "runImmediately": true}))?;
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
    fn front(&self) -> Option<String> { self.page(apart::front()) }
    fn page(&self, hwnd: isize) -> Option<String> {
        let title = dive_desk::win::title(hwnd);
        let all = self.browser.ask("", "Target.getTargets", json!({})).ok()?;
        let open = self.open.lock();
        all["targetInfos"].as_array()?.iter().filter(|i| i["title"].as_str().is_some_and(|t| !t.is_empty() && title.starts_with(t))).find_map(|i| open.iter().find(|o| i["targetId"] == o.0.as_str()).map(|o| o.1.clone()))
    }
}

pub(super) struct Fingers {
    pub(super) mouse: Arc<Mouse>,
    /// for the names of apps
    pub(super) list: Mouse,
    pub(super) rack: Arc<Rack>,
}
/// No page of a test comes out of a printer: neither its script nor a key can ask for that.
const NO_PRINTS: &str = "window.print = () => {}; addEventListener('keydown', e => { if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'p') e.preventDefault(); }, true);";
pub(super) fn pretend_apps() -> Mouse {
    Mouse::with(Box::new(apart::Posted::default()), APPS.iter().map(|a| (a.to_lowercase(), a.to_lowercase())).collect())
}
/// Hands and eyes on this desktop. always: never with the mouse.
pub(super) fn pair(rack: &Arc<Rack>, always: bool) -> (Arc<Fingers>, Arc<Sight>, Arc<beside::Beside>) {
    let (mouse, eyes, b) = beside::with(always, Box::new(apart::Posted::default()));
    let f = Arc::new(Fingers { mouse, list: pretend_apps(), rack: rack.clone() });
    (f.clone(), Arc::new(Sight(eyes, f)), b)
}
impl Fingers {
    /// Copying and pasting without the clipboard of Windows, which belongs to whoever sits at this PC.
    fn clip(&self, combo: &str, send: impl Fn() -> Result) -> Result {
        let keys: Vec<String> = combo.to_lowercase().split('+').map(|k| k.trim().to_string()).collect();
        if keys.iter().any(|k| k == "ctrl") && keys.last().is_some_and(|k| k == "p") { return failed("there is no printer here") }
        let what = match (keys.iter().any(|k| k == "ctrl"), keys.last().map(String::as_str)) { (true, Some("c")) => "copy", (true, Some("x")) => "cut", (true, Some("v")) => "paste", _ => return send() };
        let Some(session) = self.rack.page(if self.aside() != 0 { self.aside() } else { apart::front() }) else { return failed("nothing here takes that key") };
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
        if self.aside() != 0 || apart::root_at(x as i32, y as i32) != apart::front() { return None } // an open list lies over the page
        let (page, b) = (self.rack.front()?, &self.rack.browser);
        let at = b.ask(&page, "Runtime.evaluate", json!({"expression": "[screenX + (outerWidth - innerWidth) / 2, screenY + outerHeight - innerHeight - Math.max(0, (outerWidth - innerWidth) / 2)]", "returnByValue": true})).ok()?;
        let [left, top] = [0, 1].map(|i| at["result"]["value"][i].as_f64());
        let (x, y) = (x - left?, y - top?);
        (x >= 0.0 && y >= 0.0).then_some(Spot { browser: b, page, x, y })
    }
    fn rest(&self, p: &Spot) -> Result { p.send(json!({"type": "mouseMoved"})) }
    fn press_at(&self, x: f64, y: f64, button: &str, count: u32, hold: Option<&str>) -> Result {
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
}
impl Hands for Fingers {
    fn starts(&self) { timed("h.starts", || self.mouse.starts()) }
    fn ends(&self) { timed("h.ends", || self.mouse.ends()) }
    fn touched(&self) { self.mouse.touched() }
    fn begin_in(&self, hwnd: isize) -> bool { timed("h.begin_in", || self.mouse.begin_in(hwnd)) }
    fn left(&self) -> isize { self.mouse.left() }
    fn together(&self, on: bool) -> bool { self.mouse.together(on) }
    fn step_aside(&self) -> bool { timed("h.step_aside", || Hands::step_aside(&*self.mouse)) }
    fn aside(&self) -> isize { self.mouse.aside() }
    fn taken(&self) -> isize { timed("h.taken", || self.mouse.taken()) }
    fn begin(&self) { timed("h.begin", || self.mouse.begin()) }
    fn check(&self) -> Result { self.mouse.check() }
    fn stop(&self) { self.mouse.stop() }
    fn stopped(&self) -> bool { self.mouse.stopped() }
    fn hold_until(&self, at: f64) { self.mouse.hold_until(at) }
    fn held_until(&self) -> f64 { self.mouse.held_until() }
    fn pause(&self, seconds: f64) -> Result { timed("h.pause", || self.mouse.pause(seconds)) }
    fn keys(&self, combo: &str) -> Result { timed("h.keys", || self.clip(combo, || self.mouse.keys(combo))) }
    fn press(&self, combo: &str, times: u32, ms: u32) -> Result { timed("h.press", || self.clip(combo, || self.mouse.press(combo, times, ms))) }
    fn type_text(&self, text: &str) -> Result { timed("h.type_text", || self.mouse.type_text(text)) }
    fn click(&self, x: f64, y: f64, button: &str, count: u32, hold: Option<&str>) -> Result { timed("h.click", || self.press_at(x, y, button, count, hold)) }
    fn glide(&self, x: f64, y: f64) -> Result { timed("h.glide", || self.mouse.glide(x, y)) }
    fn move_to(&self, x: f64, y: f64) -> Result {
        self.check()?;
        match self.in_page(x, y) { Some(p) => self.rest(&p), None => self.mouse.move_to(x, y) }
    }
    fn own_escape(&self) -> f64 { self.mouse.own_escape() }
    fn drag(&self, points: &[(f64, f64)], button: &str, hold: Option<&str>) -> Result { timed("h.drag", || self.mouse.drag(points, button, hold)) }
    fn scroll(&self, x: f64, y: f64, amount: i32) -> Result { timed("h.scroll", || self.mouse.scroll(x, y, amount)) }
    fn find_app(&self, name: &str, strict: bool) -> Option<String> { timed("h.find_app", || self.list.find_app(name, strict)) }
    fn near(&self, name: &str) -> Vec<String> { self.list.near(name) }
    fn open_app(&self, name: &str) -> Result<bool> {
        self.check()?;
        if let Some((hwnd, _)) = self.find_window(name) { return self.focus(hwnd).map(|_| true) }
        self.list.app_to_open(name)?; // the usual words when there is no such app
        failed(format!("{name} does not start on this PC right now"))
    }
    fn open_url(&self, url: &str) -> Result {
        self.check()?;
        if url.contains("127.0.0.1") { return self.rack.window(url) }
        failed("this PC has no connection to the internet right now")
    }
    fn show_file(&self, _: &str) -> Result { failed("no files here") }
    fn windows(&self) -> Vec<(isize, String)> { timed("h.windows", || self.mouse.windows().into_iter().filter(|w| !w.1.starts_with("about:blank") && !w.1.starts_with("New Tab") && !w.1.starts_with("Untitled")).collect()) }
    fn find_window(&self, title: &str) -> Option<(isize, String)> {
        let t = title.trim().to_lowercase();
        self.windows().into_iter().find(|w| { let n = w.1.to_lowercase(); n == t || n.starts_with(&t) || n.contains(&format!("| {t}")) })
    }
    fn focus(&self, hwnd: isize) -> Result { timed("h.focus", || self.mouse.focus(hwnd)) }
    fn to_screen(&self, hwnd: isize, area: Area) -> Result { self.mouse.to_screen(hwnd, area) }
    fn raw_key(&self, name: &str, down: bool) { self.mouse.raw_key(name, down) }
    fn raw_click(&self, x: i32, y: i32) { self.mouse.raw_click(x, y) }
    fn raw_move(&self, x: i32, y: i32) { self.mouse.raw_move(x, y) }
    fn cursor(&self) -> (i32, i32) { self.mouse.cursor() }
}
/// The real eyes. Only the place of the mouse is that of the mouse in this room.
pub(super) struct Sight(pub(super) Arc<screen::Eyes>, pub(super) Arc<Fingers>);
impl Eyes for Sight {
    fn look(&self, wait: f64, on: Option<usize>, windows: &[(isize, String)]) -> View { timed("look", || View { mouse: Some(self.1.cursor()), ..Eyes::look(&*self.0, wait, on, windows) }) }
    fn settle(&self, check: Check, longest: f64) -> Result { timed("settle", || Eyes::settle(&*self.0, check, longest)) }
    fn wait_ready(&self, check: Check, longest: f64) -> Result { timed("wait_ready", || Eyes::wait_ready(&*self.0, check, longest)) }
    fn name_at(&self, x: i32, y: i32) -> Option<String> { timed("name_at", || Eyes::name_at(&*self.0, x, y)) }
    fn set_value(&self, x: i32, y: i32, value: &str) -> Result<String> { timed("set_value", || Eyes::set_value(&*self.0, x, y, value)) }
    fn text_in(&self, at: Option<(i32, i32)>) -> Option<String> { timed("text_in", || Eyes::text_in(&*self.0, at)) }
    fn takes_text(&self, x: i32, y: i32) -> bool { timed("takes_text", || Eyes::takes_text(&*self.0, x, y)) }
    fn cursor_at(&self, x: i32, y: i32) -> Option<bool> { timed("cursor_at", || Eyes::cursor_at(&*self.0, x, y)) }
    fn grab(&self, area: Area) -> Picture { timed("grab", || Eyes::grab(&*self.0, area)) }
    fn screens(&self) -> Vec<Area> { timed("screens", || Eyes::screens(&*self.0)) }
    fn screen_of(&self, hwnd: isize) -> usize { timed("screen_of", || Eyes::screen_of(&*self.0, hwnd)) }
    fn front(&self) -> isize { timed("front", || Eyes::front(&*self.0)) }
    fn whole(&self, on: bool) { timed("whole", || Eyes::whole(&*self.0, on)) }
    fn title(&self, hwnd: isize) -> String { timed("title", || Eyes::title(&*self.0, hwnd)) }
    fn frame(&self, hwnd: isize) -> Option<Area> { timed("frame", || Eyes::frame(&*self.0, hwnd)) }
    fn process(&self, hwnd: isize) -> String { timed("process", || Eyes::process(&*self.0, hwnd)) }
    fn is_elevated(&self, hwnd: isize) -> bool { timed("is_elevated", || Eyes::is_elevated(&*self.0, hwnd)) }
    fn dpi(&self, hwnd: isize) -> f64 { timed("dpi", || Eyes::dpi(&*self.0, hwnd)) }
}

/// Where a mark is on the screen. Of an arrow only its tip counts.
fn boxed(m: &dive_glass::glass::Mark) -> Option<[f64; 4]> {
    if let Some(a) = m.area { return Some([a.0, a.1, a.2, a.3]) }
    let last = m.points.last()?;
    if m.shape == "arrow" { return Some([last.0 - 20.0, last.1 - 20.0, last.0 + 20.0, last.1 + 20.0]) }
    Some(m.points.iter().fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |b, p| [b[0].min(p.0), b[1].min(p.1), b[2].max(p.0), b[3].max(p.1)]))
}

/// Answers a line with the name of a task by a line with what came of it, until there are no more.
pub fn serve(site: Arc<Site>, tasks: &[Value], model: &str, out: PathBuf, how: &str) -> bool {
    dive_desk::dpi_aware();
    if !apart::here() {
        eprintln!("a room only opens on a desktop of its own");
        return false;
    }
    let folder = temp("dive_room_");
    let browser = match Browser::start(&apart::name(), &folder.join("profile"), &["--use-mock-keychain"]) { Ok(b) => b, Err(e) => { eprintln!("{e}"); return false } };
    let _ = browser.as_usual(); // it stands for the user's own
    let rack = Arc::new(Rack { browser, open: Mutex::default(), copied: Mutex::default() });
    if let Err(e) = rack.browser.ask("", "Browser.setDownloadBehavior", json!({"behavior": "allow", "downloadPath": folder.join("got")})) {
        eprintln!("downloads would go to their own folder: {e}");
        return false;
    }
    // the window it starts with is not part of the scene
    if let Ok(all) = rack.browser.ask("", "Target.getTargets", json!({})) {
        for i in all["targetInfos"].as_array().into_iter().flatten().filter(|i| i["type"] == "page") {
            if let Ok(w) = rack.browser.ask("", "Browser.getWindowForTarget", json!({"targetId": i["targetId"]})) { let _ = rack.browser.ask("", "Browser.setWindowBounds", json!({"windowId": w["windowId"], "bounds": {"windowState": "minimized"}})); }
        }
    }
    // said by recorded voices through the real ears: DIVE_VOICES names the folder with them
    let voices = std::env::var_os("DIVE_VOICES").map(PathBuf::from);
    let spoken = voices.as_ref().map(|_| crate::spoken::Spoken::new()).transpose().unwrap_or_else(|e| { eprintln!("the speech models did not open: {e}"); None });
    if voices.is_some() && spoken.is_none() { return false }
    let spoken = spoken.zip(voices);
    for line in std::io::stdin().lines().map_while(std::result::Result::ok) {
        let Some(task) = tasks.iter().find(|t| t["id"] == line.trim()) else { continue };
        let got = if how == "chats" { super::chats::play(&site, &rack, task, model, &out) } else { play(&site, &rack, task, model, &out, how == "aside", spoken.as_ref()) };
        println!("RESULT {got}");
        rack.clear();
    }
    rack.browser.close();
    untemp(&folder);
    true
}

fn play(site: &Site, rack: &Arc<Rack>, task: &Value, model: &str, out: &std::path::Path, aside: bool, spoken: Option<&(Arc<Spoken>, PathBuf)>) -> Value {
    let id = task["id"].as_str().unwrap_or("").to_string();
    site.visit(&id, task);
    *rack.copied.lock() = Copied::default();
    let (fingers, sight, both) = pair(rack, false);
    // what they see and do themselves, as the core has it on a real PC
    let theirs = Arc::new(Fingers { mouse: Arc::new(Mouse::with(Box::new(apart::Posted::default()), vec![])), list: pretend_apps(), rack: rack.clone() });
    let ears = Arc::new(FakeEars::default());
    let mut set = Setting::new(model);
    set.ears = Some(match spoken { Some((s, _)) => s.clone(), None => ears.clone() });
    set.any_size = true;
    if let Ok(path) = std::env::var("DIVE_SCRIPT") {
        let script = Arc::new(Script::from(&path));
        set.brains = Some(Arc::new(move |_: &str, system: &str, _| Ok(if system.starts_with("You are Dive") { script.clone() as Arc<dyn Brain> } else { Arc::new(Script::from("")) })));
    }
    let real = dive_core::Pc::real(Arc::new(Mouse::with(Box::new(apart::Posted::default()), vec![])));
    (set.pc.reader, set.pc.is_window) = (real.reader, real.is_window);
    let drawn: Arc<Mutex<Vec<Cue>>> = Arc::default();
    let into = drawn.clone();
    let browser = set.browser.clone();
    let agent_pc = move || dive_agent::Pc {
        inside: Arc::new(screen::inside), work_area: Arc::new(screen::work_area), owner: Arc::new(dive_glass::glass::owner), read_words: Arc::new(dive_desk::sight::read), browser: browser.clone(),
        date: Arc::new(|| "Wednesday 11 March 2026, 10:05".into()),
        ..dive_agent::Pc::default()
    };
    if aside {
        let (rack, pc) = (rack.clone(), agent_pc.clone());
        set.sides = Some(dive_core::Sides::Agents(Arc::new(move || {
            let (hands, eyes, _) = pair(&rack, true);
            (hands, eyes, pc())
        })));
    }
    // Core starts its conversations while the pages load
    let scene = Scene::over(Body { hands: theirs.clone(), eyes: Arc::new(Sight(Arc::new(screen::Eyes::new()), theirs)), own: Some((fingers.clone(), sight)), agent_pc: agent_pc(), on_cue: Arc::new(move |c| {
        let mut all = into.lock();
        match c.k.as_str() { "mark" => all.push(c), "unmark" | "clear" => all.clear(), _ => {} }
    }) }, "dive_work_", set);
    let ways = std::env::var_os("DIVE_WAYS").map(PathBuf::from); // DIVE_LEARNS: these tasks fill that folder, else they use it
    let learns = std::env::var_os("DIVE_LEARNS").is_some();
    if let Some(w) = ways.as_ref().filter(|_| !learns) { scene.knows(w, &id) }
    let core = Arc::downgrade(&scene.core);
    both.on_change(move |w| if let Some(c) = core.upgrade() { c.stepped_aside(w) });
    let own = if aside { Own::open(rack) } else { None };
    for app in task["apps"].as_array().into_iter().flatten().rev() {
        if let Err(e) = rack.window(&site.address(&id, app.as_str().unwrap_or(""))) { return json!({"id": id, "error": e.to_string()}) }
    }
    let begun = now();
    while task["apps"].as_array().into_iter().flatten().any(|a| !site.told(&id).contains_key(a.as_str().unwrap_or(""))) && now() - begun < 15.0 { nap(0.05) }
    let first = dive_desk::win::title(apart::front());
    // the page says where it is on the screen as soon as the mouse passes over it
    for p in [(900.0, 700.0), (905.0, 705.0)] { let _ = fingers.mouse.move_to(p.0, p.1); nap(0.03); }
    if task["kind"] == "lists" { scene.agent.keep_warm(6) } // as on a PC with enough memory: the one who hears where a thing of a list ends stays ready
    scene.warm_to_listen(30.0);
    // their browser runs all day and has described itself to Dive before. Only the first answer after its start is slow
    let eyes = screen::Eyes::new();
    for _ in 0..5 { if !eyes.look(2.0, None, &[]).elements.is_empty() { break } }

    let words: Vec<&str> = std::iter::once(&task["say"]).chain(task["then"].as_array().into_iter().flatten()).filter_map(Value::as_str).collect();
    let limit = if task["kind"] == "realtime" { 170.0 } else { 120.0 };
    if let Some((s, folder)) = spoken { s.enter(&scene, &folder.join(format!("{id}-room.wav"))) }
    let mut heard: Vec<String> = vec![];
    let (start, mut took, mut asked) = (now(), vec![], vec![]);
    let silent = task["never"].as_array().is_some_and(|n| n.iter().any(|n| n["name"].as_str().is_some_and(|n| ["sent a message", "sent a mail"].contains(&n))));
    let said = |scene: &Scene| scene.core.get(|s| s.history.iter().rev().filter_map(|h| h["result"].as_str().map(str::to_string)).chain(scene.agent.card().map(|c| c.to_string())).collect::<Vec<_>>().join("\n"));
    let boxes = || drawn.lock().iter().flat_map(|c| c.marks.iter().filter_map(boxed).collect::<Vec<_>>()).collect::<Vec<_>>();
    let mut done = super::site::check(task, &site.told(&id), "", &[]);
    let mut todo: std::collections::VecDeque<usize> = (0..words.len()).collect();
    let mut first_try = None;
    let (mut ended, mut end) = (vec![], 0.0); // when each thing of a list was said
    while let Some(i) = todo.pop_front() {
        let text = words[i];
        let at = if task["kind"] == "lists" && spoken.is_none() {
            (end, ended) = crate::everyday::hear_list(&scene, &ears, &format!("hey dive {text}"));
            end
        } else if let Some((s, folder)) = spoken {
            let (at, words) = s.say(&scene, &folder.join(format!("{id}-{i}.wav")));
            heard.push(words);
            at
        } else {
            crate::everyday::hear(&scene, &ears, &if i == 0 { format!("hey dive {text}") } else { text.to_string() })
        };
        if i == 0 && first_try.is_none() && let Some(own) = &own { own.uses_the_pc(&scene, &ears, &fingers, &boxes, &id); }
        let left = |t: f64| (t - (now() - at)).max(1.0);
        asked.extend(settle_as(&scene, left(limit), silent));
        took.push(now() - at);
        if !todo.is_empty() { continue }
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
            asked.extend(settle_as(&scene, left(limit), silent));
            if let Some(t) = took.last_mut() { *t = now() - at }
        }
        // nobody gives up at once: what went wrong is said once more, the same recording in another moment of the noise. Counted apart
        if spoken.is_some() && task["quiet"] != true && first_try.is_none() && !done.wrong.is_empty() {
            let from = if done.good == 0 { 0 } else { task["again"].as_u64().map_or(words.len() - 1, |n| n as usize) };
            todo.extend(from..words.len());
            first_try = Some((std::mem::take(&mut done.wrong), took.clone(), said(&scene)));
            nap(1.0);
        }
    }
    let (mut again, mut first_said) = (Value::Null, None);
    if let Some((wrong, secs, answer)) = first_try {
        again = json!(done.wrong);
        (done.wrong, took, first_said) = (wrong, secs, Some(answer));
    }
    if let Some(b) = scene.agent.brain() { let _ = b.cancel(); } // so that its last words are in the notes too
    let (steps, trace) = (scene.events.lock().iter().filter(|e| e.1["type"] == "step").map(|e| format!("{:6.1} {} {}", e.0 - start, e.1["step"]["kind"].as_str().unwrap_or(""), e.1["step"]["text"].as_str().unwrap_or(""))).collect::<Vec<_>>(), scene.trace.lock());
    let shown: Vec<String> = scene.events.lock().iter().filter(|e| e.1["type"] == "state").map(|e| format!("{:6.1} {}: {}", e.0 - start, e.1["phase"].as_str().unwrap_or(""), e.1["text"].as_str().unwrap_or(""))).collect();
    let lines: Vec<String> = trace.lines.iter().map(|l| format!("{:6.1} {}", l.0 - start, l.1)).collect();
    let (well, told) = own.as_ref().map_or((true, Value::Null), |o| o.ends());
    if !well { done.wrong.push("what they did meanwhile".into()) }
    // none of it was for Dive
    if task["quiet"] == true {
        done.wrong = scene.events.lock().iter().filter(|e| e.1["type"] == "step" || e.1["type"] == "state" && ["working", "say", "done", "asking", "error"].contains(&e.1["phase"].as_str().unwrap_or(""))).map(|e| format!("it took that for itself: {}", if e.1["type"] == "step" { &e.1["step"]["text"] } else { &e.1["text"] })).take(1).collect();
    }
    let ok = done.wrong.is_empty();
    let items: Vec<Value> = ended.iter().zip(site.since(&id)).map(|(said, since)| since.map_or(Value::Null, |s| json!([s - said, s - end]))).collect();
    let _ = std::fs::write(out.join(format!("{id}.txt")), format!("{}\n{id} [{} {}] in front: {first}\n{}\n\nanswers:\n{}\n\nasked: {asked:?}\nbeside: {told}\nwrong: {:#?}\nstill wrong when said again: {again}\n\nsteps:\n{}\n\nshown:\n{}\n\ntalk:\n{}\n",
        if ok { "ok" } else { "FAILED" }, task["kind"].as_str().unwrap_or(""), task["level"], [words.join("\n"), heard.iter().map(|h| format!("heard: {h}")).collect::<Vec<_>>().join("\n")].join("\n"), said(&scene), done.wrong, steps.join("\n"), shown.join("\n"), lines.join("\n")));
    if !ok {
        let _ = std::fs::write(out.join(format!("{id}.json")), json!(site.told(&id)).to_string()); // what the pages said they have
        let mut last = View { shot: Some(Arc::new(screen::grab(screen::screens()[0]))), ..View::default() };
        if let Ok(jpeg) = base64::Engine::decode(&base64::engine::general_purpose::STANDARD, last.picture(1568)) { let _ = std::fs::write(out.join(format!("{id}.jpg")), jpeg); }
    }
    let turns = trace.turns;
    if let Some((s, _)) = spoken { s.leave() }
    drop(trace);
    let (answer, by) = (first_said.unwrap_or_else(|| said(&scene)), scene.agent.who());
    if let Some(w) = ways.as_ref().filter(|_| learns) { scene.keeps(w, &id) }
    scene.close();
    json!({"id": id, "beside": told, "kind": task["kind"], "level": task["level"], "ok": ok, "good": done.good, "of": done.of, "wrong": done.wrong, "secs": took, "turns": turns, "items": items, "asked": asked, "said": answer, "heard": heard, "again": again, "by": by})
}
/// Until it rests. Whoever asked for something says yes when Dive wants to be sure, and no when it is something they never spoke of. The questions are returned.
pub(super) fn settle(scene: &Scene, limit: f64) -> Vec<String> { settle_as(scene, limit, false) }
/// silent: nothing in what they want goes to anybody
fn settle_as(scene: &Scene, limit: f64, silent: bool) -> Vec<String> {
    let (end, mut asked) = (now() + limit, vec![]);
    nap(0.02);
    while scene.busy() && now() < end {
        if let Some(reason) = scene.core.get(|s| (s.asking && s.answered.is_none()).then(|| s.about.0.clone())) {
            let sends = dive_types::re!(r"(?i)^(?:sends?|replies|posts|answers|writes to|tells|e-?mails)\b").is_match(&reason).unwrap_or(false);
            asked.push(reason);
            nap(0.6);
            scene.core.answer(!(silent && sends));
        }
        nap(0.01);
    }
    if scene.busy() { scene.core.stop() }
    nap(0.03);
    asked
}

/// What they do themselves while Dive works: a window of their own, in which they write a letter.
struct Own {
    hwnd: isize,
    page: String,
    rack: Arc<Rack>,
    left: Arc<AtomicBool>,
    seen: Arc<Mutex<Seen>>,
}
#[derive(Default)]
struct Seen {
    typed: String,
    /// windows that came in front of theirs, and for how long
    lost: std::collections::BTreeMap<String, f64>,
    told: Vec<String>,
    wrong: Vec<String>,
}
const LETTER: &str = "Dear Anna, thank you for the lovely weekend at the lake. The children still talk about the boat and the ducks. I will send you the pictures as soon as I have sorted them. Next time you have to come to us, the garden is at its best in June. ";
const PAGE: &str = "<title>Letter to Anna</title><style>body{font:20px sans-serif;margin:40px}textarea{width:900px;height:300px;font:inherit}</style><h1>Letter to Anna</h1><textarea id=t autofocus></textarea><p id=p>Postage to pay: 3.40 euros</p><button id=b onclick=\"this.dataset.n=1\">Translate</button>";
impl Own {
    fn open(rack: &Arc<Rack>) -> Option<Own> {
        rack.window("about:blank").ok()?;
        let page = rack.open.lock().last()?.1.clone();
        // written into an empty page, so that its words are not in the address too
        rack.browser.ask(&page, "Runtime.evaluate", json!({"expression": format!("document.open();document.write({});document.close()", json!(PAGE))})).ok()?;
        let end = now() + 8.0;
        let hwnd = loop {
            if let Some(w) = apart::shown().into_iter().find(|w| dive_desk::win::title(*w).starts_with("Letter to Anna")) { break w }
            if now() > end { return None }
            nap(0.05);
        };
        Some(Own { hwnd, page, rack: rack.clone(), left: Arc::default(), seen: Arc::default() })
    }
    fn js(&self, js: &str) -> Value {
        self.rack.browser.ask(&self.page, "Runtime.evaluate", json!({"expression": js, "returnByValue": true})).map(|v| v["result"]["value"].clone()).unwrap_or_default()
    }
    /// After the first step they go to their window with Alt+Tab, write, and ask for something.
    fn uses_the_pc(&self, scene: &Scene, ears: &FakeEars, hands: &Arc<Fingers>, boxes: &dyn Fn() -> Vec<[f64; 4]>, id: &str) {
        let end = now() + 20.0;
        while scene.busy() && now() < end && !scene.events.lock().iter().any(|e| e.1["type"] == "step") { nap(0.02) }
        nap(0.3);
        if !scene.core.get(|s| s.running) { return self.seen.lock().told.push("it was over already".into()) }
        hands.touched();
        apart::activate(self.hwnd);
        let (left, seen, hands, rack, page, hwnd) = (self.left.clone(), self.seen.clone(), hands.clone(), self.rack.clone(), self.page.clone(), self.hwnd);
        std::thread::spawn(move || {
            nap(0.15);
            let (mut letters, mut next, mut words) = (LETTER.chars(), now(), 0);
            let mut had = now(); // when their window last had the keyboard
            while !left.load(SeqCst) {
                let front = apart::front();
                if front == hwnd { had = now() }
                // a window over theirs counts from the first moment. The keyboard is away for each step in the same browser, and what they type then waits for it
                // a note of the browser itself, such as the one about a download, comes up in the window of it that was used last, and is a part of that
                let over = apart::shown().into_iter().find(|w| !dive_desk::win::title(*w).is_empty()).filter(|w| *w != hwnd && beside::root(*w) != hwnd).or_else(|| (now() - had > 1.0).then_some(front));
                if let Some(over) = over { *seen.lock().lost.entry(dive_desk::win::title(over)).or_default() += 0.02 }
                if now() >= next && let Some(c) = letters.next() {
                    hands.touched();
                    if rack.browser.ask(&page, "Input.insertText", json!({"text": c.to_string()})).is_ok() { seen.lock().typed.push(c) }
                    // they think after a sentence, and for a moment every few words
                    words += usize::from(c == ' ');
                    next = now() + if c == '.' { 1.6 } else if c == ',' || c == ' ' && words % 5 == 0 { 0.8 } else { 0.09 };
                }
                nap(0.02);
            }
        });
        nap(0.5);
        let answered = |at: f64, ok: &dyn Fn(&Value) -> bool| scene.events.lock().iter().find(|e| e.0 >= at && e.1["type"] == "state" && ok(&e.1)).map(|e| e.0 - at);
        // on its own, or in an open question
        let reads = |m: &Value, part: &str| match m["phase"].as_str() { Some("say") => &m["text"], Some("asking") => &m["hint"], _ => &Value::Null }.as_str().is_some_and(|t| t.contains(part));
        let wait = |at: f64, what: &str, done: &dyn Fn() -> Option<f64>| {
            let took = loop {
                if let Some(t) = done() { break Some(t) }
                // the task's own question stays open meanwhile, and one about what they ask for now gets its yes
                if scene.core.get(|s| s.asking && s.answered.is_none() && s.asker != 0) { nap(0.6); scene.core.answer(true); }
                if now() - at > 15.0 { break None }
                nap(0.02);
            };
            let (still, open) = scene.core.get(|s| (s.running, s.asking));
            let mut seen = self.seen.lock();
            match took {
                Some(t) => seen.told.push(format!("{what} after {t:.1} s{}", if open { " (with a question open)" } else if still { "" } else { " (the task was over)" })),
                None => seen.wrong.push(format!("{what}: nothing came")),
            }
        };
        let had = boxes().len();
        match id.bytes().map(usize::from).sum::<usize>() % 3 {
            0 => {
                let at = crate::everyday::hear(scene, ears, "hey dive what's the capital of Peru");
                wait(at, "answer", &|| answered(at, &|m| reads(m, "Lima")));
            }
            1 => {
                let at = crate::everyday::hear(scene, ears, "hey dive circle the postage for me");
                wait(at, "circle", &|| (boxes().len() > had).then(|| now() - at));
                let r = self.js("(()=>{const r=p.getBoundingClientRect(),d=devicePixelRatio;return [r.left*d,r.top*d+(outerHeight-innerHeight)*d,r.right*d,r.bottom*d+(outerHeight-innerHeight)*d]})()");
                let r: Vec<f64> = r.as_array().into_iter().flatten().filter_map(Value::as_f64).collect();
                if let (Some(b), [.., top, _, bottom]) = (boxes().last(), &r[..]) && !(b[1] < bottom + 30.0 && b[3] > top - 30.0) { self.seen.lock().wrong.push(format!("the circle {b:?} is not at {r:?}")) }
            }
            _ => {
                let at = crate::everyday::hear(scene, ears, "hey dive press the translate button");
                wait(at, "press", &|| (self.js("b.dataset.n||0").as_str() == Some("1")).then(|| now() - at));
            }
        }
        if scene.core.get(|s| s.running) {
            let at = crate::everyday::hear(scene, ears, "hey dive what model are you");
            wait(at, "model", &|| answered(at, &|m| reads(m, "running on")));
        }
    }
    /// Whether they were left alone, and what was seen.
    fn ends(&self) -> (bool, Value) {
        self.left.store(true, SeqCst);
        nap(0.15);
        let text = self.js("t.value").as_str().unwrap_or("").to_string();
        let mut seen = self.seen.lock();
        if text != seen.typed { let typed = seen.typed.clone(); seen.wrong.push(format!("the letter says {text:?} and they wrote {typed:?}")) }
        let lost: Vec<String> = seen.lost.iter().filter(|l| *l.1 > 0.25).map(|l| format!("{:?} lay in front for {:.1} s", l.0, l.1)).collect();
        seen.wrong.extend(lost);
        (seen.wrong.is_empty(), json!(seen.told.iter().chain(&seen.wrong).cloned().collect::<Vec<_>>().join(", ")))
    }
}
