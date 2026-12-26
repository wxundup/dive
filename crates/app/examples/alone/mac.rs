//! A Mac that nobody sits at: one screen far away from the real one, and on it a page in Dive's own browser, which has no window. The hands and eyes of Dive reach that page and
//! nothing else, so whoever works at this Mac meanwhile notices nothing. Without a browser among the apps, DIVE_BROWSER=<.../Chromium.app> names one. The pictures are the page with the windows of Dive over it, as macOS draws them, two pixels for each point.
use std::path::{Path, PathBuf};
use std::ptr::NonNull;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::SeqCst};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use base64::{Engine, engine::general_purpose::STANDARD};
use dive_desk::browser::Browser;
use dive_glass::glass::World;
use dive_types::{Area, Check, Element, Eyes, Fault, Hands, Picture, Result, Value, View, failed, json};
use objc2_core_foundation::{CFRetained, CGPoint, CGRect, CGSize};
use objc2_core_graphics::{CGBitmapContextCreate, CGColorSpace, CGContext, CGImage, CGImageAlphaInfo, kCGColorSpaceSRGB};

/// As large as that of a MacBook Pro of 14 inches.
pub const SCREEN: Area = (-30000, 3000, -28488, 3982);
const SIZE: (usize, usize) = ((SCREEN.2 - SCREEN.0) as usize, (SCREEN.3 - SCREEN.1) as usize);
/// Its only window. No real one has this number.
const PAGE: isize = -7;

pub struct Alone {
    page: Option<(Browser, String)>,
    /// one question at a time: a click that comes while a picture is taken goes nowhere
    turn: Mutex<()>,
    title: String,
    front: AtomicBool,
    mouse: Mutex<(i32, i32)>,
    touched: AtomicU32,
    stopped: AtomicBool,
    held: Mutex<f64>,
    /// how the page looked last, for what asks often
    seen: Mutex<Option<(Instant, Arc<Picture>)>>,
}

/// Does this beside AppKit, which has the first thread. Secrets are kept in memory, not in the Keychain, and everything Dive keeps lies in the folder, with the fonts and the speech
/// models of the one it would have had.
pub fn run(name: &str, work: impl FnOnce(PathBuf) + Send + 'static) -> ! {
    let folder = std::env::temp_dir().join(format!("dive_{name}_{}", std::process::id()));
    std::fs::create_dir_all(&folder).expect("a folder to work in");
    for part in ["ui", "models"] {
        let there = dive_types::home().join(part);
        if there.is_dir() { std::os::unix::fs::symlink(there, folder.join(part)).expect("a link") }
    }
    // SAFETY: no other thread is there yet
    unsafe { std::env::set_var("DIVE_HOME", &folder) };
    dive_models::keystore::pretend();
    dive_mac::main_thread::run(move || {
        let went = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| work(folder.clone()))); // AppKit would run on without it
        let _ = std::fs::remove_dir_all(folder);
        std::process::exit(went.is_err().into())
    })
}
/// Where the window of Dive opens: on that screen, without the keyboard, the icon in the menu bar and the clipboard.
pub fn window() -> dive_ui::Options {
    dive_ui::Options { corner: Some((SCREEN.2 - 480, SCREEN.1 + 60)), dpi: Some(192), ..Default::default() }
}

impl Alone {
    /// open: the page is in front from the start on. Otherwise it only comes when Dive brings it to the front.
    pub fn new(folder: &Path, page: Option<(&Path, &str)>, open: bool) -> Arc<Self> {
        let title = page.map_or("", |p| p.1).to_string();
        let page = page.map(|(file, title)| {
            let b = Browser::start("", &folder.join("browser"), &["--use-mock-keychain"]).expect("the browser starts");
            let word = |v: &Value| v.as_str().unwrap_or("").to_string();
            let made = b.ask("", "Target.createTarget", json!({"url": "about:blank", "newWindow": true, "width": SIZE.0, "height": SIZE.1})).expect("a tab");
            let tab = word(&b.ask("", "Target.attachToTarget", json!({"targetId": made["targetId"], "flatten": true})).expect("the tab answers")["sessionId"]);
            b.ask(&tab, "Emulation.setDeviceMetricsOverride", json!({"width": SIZE.0, "height": SIZE.1, "deviceScaleFactor": 2, "mobile": false})).expect("its size");
            b.ask(&tab, "Emulation.setFocusEmulationEnabled", json!({"enabled": true})).expect("it believes that it is in front");
            b.ask(&tab, "Page.navigate", json!({"url": format!("file://{}", file.display())})).expect("the page");
            let begun = Instant::now();
            while b.ask(&tab, "Runtime.evaluate", json!({"expression": "document.readyState + document.title", "returnByValue": true})).is_ok_and(|v| v["result"]["value"] != format!("complete{title}")) {
                assert!(begun.elapsed() < Duration::from_secs(20), "the page did not come up");
                std::thread::sleep(Duration::from_millis(20));
            }
            (b, tab)
        });
        Arc::new(Self { page, turn: Mutex::new(()), title, front: open.into(), mouse: Mutex::new((SCREEN.0 + 40, SCREEN.3 - 40)), touched: 0.into(), stopped: false.into(), held: Mutex::new(0.0), seen: Mutex::default() })
    }
    pub fn close(&self) { if let Some((b, _)) = &self.page { b.close() } }
    /// What the shape on the screen knows of this one.
    pub fn world(self: &Arc<Self>, w: World) -> World {
        let (a, b, c, d) = (self.clone(), self.clone(), self.clone(), self.clone());
        World {
            screens: Box::new(|| vec![SCREEN]), scale: Box::new(|_| 1.0), work: Box::new(|s| s), filled: Box::new(|| false), frame: Box::new(|h| (h == PAGE).then_some(SCREEN)),
            grab: Box::new(move |at| a.part(at)), owner: Box::new(move |_, _| b.front()),
            mouse: Box::new(move || { let (x, y) = *c.mouse.lock().unwrap(); (x, y, false) }), touched: Box::new(move || d.touched.load(SeqCst)), ..w
        }
    }
    pub fn agent_pc(self: &Arc<Self>) -> dive_agent::Pc {
        let me = self.clone();
        dive_agent::Pc { read_words: Arc::new(dive_desk::sight::read), inside: Arc::new(|h| (h == PAGE).then_some(SCREEN)), owner: Arc::new(move |_, _| me.front()), ..Default::default() }
    }

    fn page(&self, method: &str, params: Value) -> Result<Value> {
        let Some((b, tab)) = &self.page else { return failed("there is no page") };
        let _turn = self.turn.lock().unwrap();
        b.ask(tab, method, params)
    }
    fn eval(&self, js: &str) -> Value { self.page("Runtime.evaluate", json!({"expression": js, "returnByValue": true})).map_or(Value::Null, |v| v["result"]["value"].clone()) }
    /// The page with two pixels for each point. Without one the screen is white.
    fn sharp(&self) -> Picture {
        let shot = self.page("Page.captureScreenshot", json!({"format": "png", "optimizeForSpeed": true})).ok().and_then(|v| STANDARD.decode(v["data"].as_str()?).ok()).and_then(|b| Some(image::load_from_memory(&b).ok()?.into_rgb8()));
        shot.map_or_else(|| Picture { w: SIZE.0 * 2, h: SIZE.1 * 2, rgb: vec![255; SIZE.0 * SIZE.1 * 12] }, |i| Picture { w: i.width() as usize, h: i.height() as usize, rgb: i.into_raw() })
    }
    /// The page with one pixel for each point, as the eyes of Dive have it. new: as it is now, not as it was a moment ago.
    fn plain(&self, new: bool) -> Arc<Picture> {
        let mut seen = self.seen.lock().unwrap();
        if let Some((at, p)) = &*seen && !new && at.elapsed() < Duration::from_millis(300) { return p.clone() }
        let p = self.sharp();
        let at = |x: usize, y: usize, c: usize| p.rgb[(y * p.w + x) * 3 + c] as u16;
        let rgb = (0..SIZE.1 * SIZE.0 * 3).map(|i| { let (x, y, c) = (i / 3 % SIZE.0 * 2, i / 3 / SIZE.0 * 2, i % 3); ((at(x, y, c) + at(x + 1, y, c) + at(x, y + 1, c) + at(x + 1, y + 1, c)) / 4) as u8 }).collect();
        let small = Arc::new(Picture { w: SIZE.0, h: SIZE.1, rgb });
        *seen = Some((Instant::now(), small.clone()));
        small
    }
    fn part(&self, (l, t, r, b): Area) -> Picture {
        let p = self.plain(false);
        let inside = |v: i32, from: i32, size: usize| (v - from).clamp(0, size as i32 - 1) as usize;
        let rgb = (t..b).flat_map(|y| (l..r).map(move |x| (x, y))).flat_map(|(x, y)| { let i = (inside(y, SCREEN.1, SIZE.1) * SIZE.0 + inside(x, SCREEN.0, SIZE.0)) * 3; [p.rgb[i], p.rgb[i + 1], p.rgb[i + 2]] }).collect();
        Picture { w: (r - l).max(0) as usize, h: (b - t).max(0) as usize, rgb }
    }
    /// The screen as somebody in front of it would see it.
    pub fn photo(&self) -> Picture {
        let mut out = self.sharp();
        let mine = std::process::id() as i32;
        let on = |a: Area| a.0 < SCREEN.2 && a.2 > SCREEN.0 && a.1 < SCREEN.3 && a.3 > SCREEN.1;
        for w in dive_mac::windows::shown().iter().rev().filter(|w| w.pid == mine && on(w.area)) {
            let Some((wide, tall, px)) = photo(w.id) else { continue };
            let (left, top) = ((w.area.0 - SCREEN.0) * 2, (w.area.1 - SCREEN.1) * 2);
            for y in 0.max(-top)..(tall as i32).min(out.h as i32 - top) {
                for x in 0.max(-left)..(wide as i32).min(out.w as i32 - left) {
                    let p = &px[(y as usize * wide + x as usize) * 4..][..4];
                    if p[3] == 0 { continue }
                    let to = &mut out.rgb[((y + top) as usize * out.w + (x + left) as usize) * 3..][..3];
                    for (a, b) in to.iter_mut().zip(p) { *a = (*b as u16 + (*a as u16 * (255 - p[3] as u16) + 127) / 255).min(255) as u8 }
                }
            }
        }
        out
    }
}
#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" { fn CGWindowListCreateImage(at: CGRect, list: u32, window: u32, how: u32) -> *mut CGImage; }
/// One window of this program, also off the screen: its width and height, and red, green, blue and how much it covers. That needs no permission.
fn photo(window: isize) -> Option<(usize, usize, Vec<u8>)> {
    let everything = CGRect { origin: CGPoint { x: f64::INFINITY, y: f64::INFINITY }, size: CGSize::default() };
    // SAFETY: the window by itself, without its shadow, and nobody else holds the picture
    let image = unsafe { CFRetained::from_raw(NonNull::new(CGWindowListCreateImage(everything, 1 << 3, window as u32, 1))?) };
    let (wide, tall) = (CGImage::width(Some(&image)), CGImage::height(Some(&image)));
    let mut raw = vec![0u8; wide * tall * 4];
    let colors = unsafe { CGColorSpace::with_name(Some(kCGColorSpaceSRGB)) };
    let to = unsafe { CGBitmapContextCreate(raw.as_mut_ptr().cast(), wide, tall, 8, wide * 4, colors.as_deref(), CGImageAlphaInfo::PremultipliedLast.0) };
    CGContext::draw_image(to.as_deref(), CGRect { origin: CGPoint::default(), size: CGSize { width: wide as f64, height: tall as f64 } }, Some(&image));
    drop(to);
    Some((wide, tall, raw))
}

impl Hands for Alone {
    fn begin(&self) { self.stopped.store(false, SeqCst) }
    fn check(&self) -> Result {
        while !self.stopped() && dive_types::now() < self.held_until() { std::thread::sleep(Duration::from_millis(10)) }
        if self.stopped() { Err(Fault::Stopped) } else { Ok(()) }
    }
    fn stop(&self) { self.stopped.store(true, SeqCst) }
    fn stopped(&self) -> bool { self.stopped.load(SeqCst) }
    fn hold_until(&self, at: f64) { *self.held.lock().unwrap() = at }
    fn held_until(&self) -> f64 { *self.held.lock().unwrap() }
    fn pause(&self, seconds: f64) -> Result {
        let begun = Instant::now();
        while begun.elapsed().as_secs_f64() < seconds { self.check()?; std::thread::sleep(Duration::from_millis(5)) }
        self.check()
    }
    fn keys(&self, _: &str) -> Result { self.check() }
    fn press(&self, _: &str, _: u32, _: u32) -> Result { self.check() }
    fn type_text(&self, text: &str) -> Result { self.check()?; self.page("Input.insertText", json!({"text": text})).map(drop) }
    fn click(&self, x: f64, y: f64, button: &str, count: u32, _: Option<&str>) -> Result {
        self.glide(x, y)?;
        for kind in ["mousePressed", "mouseReleased"] {
            self.page("Input.dispatchMouseEvent", json!({"type": kind, "x": x - SCREEN.0 as f64, "y": y - SCREEN.1 as f64, "button": button, "clickCount": count}))?;
            self.pause(0.05)?;
        }
        Ok(())
    }
    fn glide(&self, x: f64, y: f64) -> Result {
        self.check()?;
        *self.mouse.lock().unwrap() = (x as i32, y as i32);
        self.touched.fetch_add(1, SeqCst);
        self.page("Input.dispatchMouseEvent", json!({"type": "mouseMoved", "x": x - SCREEN.0 as f64, "y": y - SCREEN.1 as f64})).map(drop)
    }
    fn drag(&self, _: &[(f64, f64)], _: &str, _: Option<&str>) -> Result { self.check() }
    fn scroll(&self, _: f64, _: f64, _: i32) -> Result { self.check() }
    fn find_app(&self, _: &str, _: bool) -> Option<String> { None }
    fn near(&self, _: &str) -> Vec<String> { vec![] }
    fn open_app(&self, name: &str) -> Result<bool> { failed(format!("there is no app called {name}")) }
    fn open_url(&self, _: &str) -> Result { failed("no page can be opened here") }
    fn show_file(&self, _: &str) -> Result { Ok(()) }
    fn windows(&self) -> Vec<(isize, String)> { self.page.iter().map(|_| (PAGE, self.title.clone())).collect() }
    fn find_window(&self, title: &str) -> Option<(isize, String)> { self.windows().into_iter().find(|w| w.1.to_lowercase().contains(&title.to_lowercase())) }
    fn focus(&self, hwnd: isize) -> Result {
        if hwnd != PAGE { return failed("that window is gone") }
        // the page of the film slides in on this key
        if !self.front.swap(true, SeqCst) { self.page("Input.dispatchKeyEvent", json!({"type": "keyDown", "key": "F8", "code": "F8", "windowsVirtualKeyCode": 119}))?; }
        Ok(())
    }
    fn to_screen(&self, _: isize, _: Area) -> Result { Ok(()) }
    fn raw_key(&self, _: &str, _: bool) {}
    fn raw_click(&self, _: i32, _: i32) {}
    fn raw_move(&self, _: i32, _: i32) {}
    fn cursor(&self) -> (i32, i32) { *self.mouse.lock().unwrap() }
}
impl Eyes for Alone {
    fn look(&self, _: f64, _: Option<usize>, _: &[(isize, String)]) -> View {
        if self.front() == 0 { return View { size: SIZE, origin: (SCREEN.0, SCREEN.1), shot: Some(self.plain(true)), ..View::default() } }
        let all = self.eval("[...document.querySelectorAll('input,button,h1,p,li,td,th')].flatMap(e => { const r = e.getBoundingClientRect(), s = getComputedStyle(e); return e.hidden || s.visibility == 'hidden' || !r.width || r.top >= innerHeight ? [] : [[{INPUT: 'edit', BUTTON: 'button', TD: 'cell', TH: 'column'}[e.tagName] || 'text', e.ariaLabel || e.innerText.replace(/\\s+/g, ' ').trim(), e.value || '', r.left, r.top, r.right, r.bottom]] })");
        let text = |v: &Value| v.as_str().unwrap_or("").to_string();
        let place = |v: &Value, from: i32| v.as_f64().unwrap_or(0.0).round() as i32 + from;
        let elements = all.as_array().into_iter().flatten().map(|e| Element::new(&text(&e[0]), &text(&e[1]), (place(&e[3], SCREEN.0), place(&e[4], SCREEN.1), place(&e[5], SCREEN.0), place(&e[6], SCREEN.1)), &text(&e[2]))).collect();
        View { title: self.title.clone(), hwnd: PAGE, elements, shot: Some(self.plain(true)), size: SIZE, origin: (SCREEN.0, SCREEN.1), mouse: Some(self.cursor()), ..View::default() }
    }
    fn settle(&self, check: Check, longest: f64) -> Result { self.wait_ready(check, longest) }
    fn wait_ready(&self, check: Check, longest: f64) -> Result {
        std::thread::sleep(Duration::from_secs_f64(longest.clamp(0.0, 0.3)));
        check()
    }
    fn name_at(&self, x: i32, y: i32) -> Option<String> { self.look(0.0, None, &[]).elements.into_iter().rfind(|e| e.l <= x && x <= e.r && e.t <= y && y <= e.b).map(|e| e.name) }
    fn set_value(&self, _: i32, _: i32, _: &str) -> Result<String> { failed("this one has to be typed into") }
    fn text_in(&self, at: Option<(i32, i32)>) -> Option<String> {
        let field = at.map_or("document.activeElement".into(), |(x, y)| format!("document.elementFromPoint({}, {})", x - SCREEN.0, y - SCREEN.1));
        self.eval(&format!("{field}?.value")).as_str().map(String::from)
    }
    fn takes_text(&self, x: i32, y: i32) -> bool { self.text_in(Some((x, y))).is_some() }
    fn cursor_at(&self, x: i32, y: i32) -> Option<bool> { self.eval(&format!("document.elementFromPoint({}, {}) == document.activeElement", x - SCREEN.0, y - SCREEN.1)).as_bool() }
    fn grab(&self, area: Area) -> Picture { self.part(area) }
    fn screens(&self) -> Vec<Area> { vec![SCREEN] }
    fn screen_of(&self, _: isize) -> usize { 1 }
    fn front(&self) -> isize { if self.front.load(SeqCst) { PAGE } else { 0 } }
    fn title(&self, hwnd: isize) -> String { if hwnd == PAGE { self.title.clone() } else { String::new() } }
    fn frame(&self, hwnd: isize) -> Option<Area> { (hwnd == PAGE).then_some(SCREEN) }
    fn process(&self, _: isize) -> String { "Google Chrome".into() }
    fn is_elevated(&self, _: isize) -> bool { false }
    fn dpi(&self, _: isize) -> f64 { 1.0 }
}
