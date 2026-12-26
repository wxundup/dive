//! Films the whole of Dive doing what docs/look/dive-loop.mp4 shows, on a desktop nobody sees: the real core, agent, hands and eyes on a real page in a real
//! browser (docs/look/trains.html), in a throwaway folder. Only the model is scripted, and the words come as text instead of sound.
//! cargo run --release -p dive --example film -- <film.mp4> [film, writes, marks, things or messages] [frames a second]
use std::collections::VecDeque;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use dive_core::Options;
use dive_core::post::{chat::Chat, make::Outside, minds};
use dive_desk::{apart, screen, win};
use dive_glass::{ground::Ground, notes::{Style, WHITE}, surface::Color};
use dive_types::{Area, Brain, Check, Element, Result, View, json};
use windows::Win32::Foundation::{HWND, LPARAM, RECT};
use windows::Win32::Graphics::Gdi::{COLOR_WINDOW, HBRUSH};
use windows::Win32::Storage::Xps::{PRINT_WINDOW_FLAGS, PrintWindow};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, w};

/// What they say: from when to when, in seconds.
type Said = (f64, f64, &'static str);
struct Scene {
    said: &'static [Said],
    /// one reply for each question the model gets. A line with ~ is a pause in milliseconds
    replies: &'static [&'static str],
    /// the page in docs/look
    page: &'static str,
    /// that page is there from the start on, and the dot rests in its corner
    open: bool,
    /// the color the words get
    tint: Option<&'static str>,
    secs: f64,
}
const FILM: Scene = Scene {
    said: &[(1.0, 3.3, "Hey Dive, what’s the weather in Porto this week?"), (13.1, 14.95, "Thursday looks good. Find me a train."), (24.5, 25.5, "Yes, that one."), (30.3, 31.0, "Go ahead.")],
    replies: &[
        r#"~100
{"a":"show","title":"High each day in Porto","text":"Sunny until Friday","views":[{"kind":"icon","name":"sun"},{"kind":"icon","name":"cloud rain"},{"kind":"bars","items":[["Mon",24],["Tue",25],["Wed",26],["Thu",27],["Fri",25],["Sat",17],["Sun",16]],"unit":"°C","mark":"Thu"}]}
{"a":"done"}"#,
        r#"~400
{"a":"focus","title":"Trains"}
{"a":"wait","ms":700}
{"a":"look"}"#,
        r#"~870
{"a":"type","id":"To","text":"Porto"}
~1500
{"a":"click","id":"Thu"}
~870
{"a":"click","id":"Search"}
{"a":"wait","ms":700}
{"a":"look"}"#,
        r#"~50
{"a":"mark","find":"€24.50"}
{"a":"done"}"#,
        r#"~950
{"a":"click","on":"09:10 to 12:10"}
~150
{"a":"look"}"#,
        r#"~50
{"a":"click","on":"Buy ticket","risk":"Buy it for €24.50"}
~1150
{"a":"show","text":"","views":[{"kind":"icon","name":"check"},{"kind":"clock","from":"7:50","to":"9:10"},{"kind":"map","stops":[["Lisbon",38.71,-9.14,"09:10"],["Coimbra",40.21,-8.43,"10:50"],["Aveiro",40.64,-8.65,"11:20"],["Porto",41.15,-8.61,"12:10"]],"way":[[38.71,-9.14],[38.95,-8.99],[39.24,-8.69],[39.46,-8.47],[39.69,-8.5],[39.92,-8.63],[40.21,-8.43],[40.45,-8.47],[40.64,-8.65],[40.86,-8.63],[41.15,-8.61]]}]}
{"a":"say","text":"You leave Thursday at 09:10"}
{"a":"done"}"#,
    ],
    page: "trains",
    open: false,
    tint: None,
    secs: 46.0,
};
/// An answer that is changed by voice.
const WRITES: Scene = Scene {
    said: &[(0.8, 3.0, "Hey Dive, what’s left to bake for Saturday?"), (6.6, 7.4, "Make it bigger."), (9.6, 10.9, "Green, and in handwriting."), (13.2, 14.1, "The rye is done."), (16.4, 17.2, "Get rid of it.")],
    replies: &[
        r#"~250
{"a":"overlay","text":"Still to bake\n- 12 rye loaves\n- 30 almond rolls\n- 2 lemon cakes"}
{"a":"done"}"#,
        r#"~150
{"a":"overlay","n":1,"done":[1]}
{"a":"done"}"#,
    ],
    page: "orders",
    open: true,
    tint: Some("green"),
    secs: 19.5,
};
/// Rings on what is on the screen.
const MARKS: Scene = Scene {
    said: &[(0.8, 2.8, "Hey Dive, which of these still have to be baked?"), (8.6, 9.6, "And the biggest one?")],
    replies: &[
        r#"~250
{"a":"mark","find":"No"}
{"a":"say","text":"Three of them"}
{"a":"done"}"#,
        r#"~250
{"a":"mark","find":"30 almond rolls"}
{"a":"say","text":"Café Lund, 30 almond rolls"}
{"a":"done"}"#,
    ],
    page: "orders",
    open: true,
    tint: None,
    secs: 15.0,
};
/// Pictures of things nobody prepared.
const THINGS: Scene = Scene {
    said: &[(0.8, 2.8, "Hey Dive, what do I pack for the beach?"), (12.6, 13.9, "And when is high tide?")],
    replies: &[
        r#"~250
{"a":"show","text":"Sunscreen, a parasol, a book and something to drink","views":[{"kind":"icon","name":"sunscreen"},{"kind":"icon","name":"beach umbrella"},{"kind":"icon","name":"open book"},{"kind":"icon","name":"soda"}]}
{"a":"done"}"#,
        r#"~250
{"a":"show","title":"Water level today","text":"High tide is at 3 in the afternoon","view":{"kind":"line","unit":"m","items":[["9",0.6],["11",1.3],["13",2.2],["15",2.7],["17",2.1],["19",1.2],["21",0.5]]}}
{"a":"done"}"#,
    ],
    page: "orders",
    open: true,
    tint: None,
    secs: 24.0,
};

/// Somebody writes, they say what to answer, and somebody else gets a page made. The chat is only a list here, and T3 Code and GitHub are stand-ins.
const MESSAGES: Scene = Scene {
    said: &[(5.2, 6.9, "Tell him I’m in, around nine."), (13.6, 14.7, "Yes, make it for her.")],
    replies: &[],
    page: "orders",
    open: true,
    tint: None,
    secs: 46.0,
};
/// (seconds, conversation, words)
const WRITTEN: [(f64, usize, &str); 3] = [(0.8, 0, "Quiz night on Thursday, are you in?"), (9.6, 1, "Could you make me a page that splits a bill?"), (17.5, 1, "Dollars, and it should be simple. No GitHub.")];
type Talks = Arc<Mutex<Vec<(&'static str, Vec<(bool, String)>, usize)>>>;
struct Listed(Talks, usize);
impl Chat for Listed {
    fn glance(&mut self) -> Option<String> { Some(format!("{:?}", self.0.lock().unwrap())) }
    fn look(&mut self) -> Option<View> {
        let all = self.0.lock().unwrap();
        let mut e: Vec<Element> = all.iter().enumerate().map(|(i, c)| Element::new("item", &if c.2 > 0 { format!("{} {} unread", c.0, c.2) } else { c.0.into() }, (0, 40 * i as i32, 200, 40 * i as i32 + 30), "")).collect();
        e.extend(all[self.1].1.iter().enumerate().map(|(i, m)| Element::new("text", &m.1, (300, 30 * i as i32, 800, 30 * i as i32 + 20), "")));
        e.push(Element::new("edit", "Message", (300, 900, 800, 940), ""));
        Some(View { title: format!("Nib | {}", all[self.1].0), elements: e, ..View::default() })
    }
    fn open(&mut self, row: &str) -> Result {
        let mut all = self.0.lock().unwrap();
        self.1 = all.iter().position(|c| row.starts_with(c.0)).unwrap_or(0);
        all[self.1].2 = 0;
        Ok(())
    }
    fn send(&mut self, _: &str, text: &str) -> Result { self.0.lock().unwrap()[self.1].1.push((true, text.into())); Ok(()) }
}
struct Shows;
impl Outside for Shows {
    fn builds(&self) -> bool { true }
    fn build(&self, _: &str, folder: &Path, _: &str, _: &dyn Fn() -> bool) -> Result<String> {
        let _ = std::fs::write(folder.join("index.html"), "<!doctype html><meta charset=utf-8><title>Split it</title><style>body{margin:0;background:#fff;color:#0b2630;font:600 34px Segoe UI}main{width:760px;margin:70px auto}h1{font-size:74px;margin:0 0 40px}div{display:flex;justify-content:space-between;padding:18px 0;border-bottom:3px solid #0b2630}i{display:block;height:14px;border-radius:7px;background:#ff5426;width:60%;margin:34px 0}b{font-size:104px}</style><main><h1>Split it</h1><div>Total<span>$84.60</span></div><div>People<span>4</span></div><div>Tip<span>18 %</span></div><i></i>Each pays<br><b>$24.96</b></main>");
        Ok("A page that splits a bill.".into())
    }
    fn keep(&self, _: &Path, name: &str, _: &str) -> Result<String> { Ok(format!("you/{name}")) }
    fn picture(&self, folder: &Path, to: &Path) -> Result { dive_desk::made::picture(folder, to) }
}
/// What the model would say to each kind of question about messages.
fn about_messages(system: &str, text: &str) -> Option<String> {
    Some(match system {
        // the window of Listed: the names of the list, the messages, the box
        s if s == minds::READS => {
            let rows: Vec<&str> = text.lines().collect();
            let chat = rows.iter().find_map(|r| r.split_once("Nib | ")).map_or("", |r| r.1);
            let words = |r: &str| r.split_once(" text ").map(|r| r.1.to_string());
            let mine = |t: &str| WRITTEN.iter().all(|w| w.2 != t) && !t.contains("day");
            json!({"chat": chat, "group": false, "messages": rows.iter().filter_map(|r| words(r)).map(|t| json!({"from": chat, "me": mine(&t), "text": t, "to_me": false})).collect::<Vec<_>>(), "unread": []}).to_string()
        }
        s if s == minds::ANSWERS => if text.contains("around nine") { json!({"do": "send", "text": "I’m in, around nine"}) } else { json!({"do": "make"}) }.to_string(),
        s if s == minds::DRAFTS => json!({"reply": "", "ask": "", "make": {"name": "bill splitter", "what": "a page that splits a bill", "hello": "Sure! Three questions first:", "questions": ["Which currency?", "How should it look?", "Are you on GitHub?"]}}).to_string(),
        s if s == minds::TRACKS => json!({"answers": {"1": "dollars", "2": "simple", "3": "none"}, "more": [], "reply": "", "github": "", "hello": "", "stop": false}).to_string(),
        s if s == minds::CHECKS || s == minds::BRIEFS => json!({"ok": true, "steers": false, "why": ""}).to_string(),
        _ => return None,
    })
}
struct Scripted { system: String, replies: Arc<Mutex<VecDeque<&'static str>>>, now: Mutex<VecDeque<String>>, turns: AtomicUsize }
impl Brain for Scripted {
    fn kind(&self) -> &str { "haiku" }
    fn label(&self) -> String { "Haiku".into() }
    fn model(&self) -> String { "haiku".into() }
    fn alive(&self) -> bool { true }
    fn turns(&self) -> usize { self.turns.load(SeqCst) }
    fn used(&self) -> f64 { dive_types::now() }
    fn warm(&self, _: f64) -> bool { true }
    fn ask(&self, text: &str, _: &[String], _: bool, _: Check) -> Result {
        self.turns.fetch_add(1, SeqCst);
        if std::env::var_os("DIVE_FILM_TELL").is_some() { println!("--- asked\n{text}\n") }
        if let Some(said) = about_messages(&self.system, text) {
            *self.now.lock().unwrap() = ["~500".to_string(), said].into();
            return Ok(());
        }
        let next = self.replies.lock().unwrap().pop_front().unwrap_or(r#"{"a":"done"}"#);
        *self.now.lock().unwrap() = next.lines().map(|l| format!("{l}\n")).collect();
        Ok(())
    }
    fn next(&self, check: Check) -> Result<Option<String>> {
        loop {
            let Some(line) = self.now.lock().unwrap().pop_front() else { return Ok(None) };
            let Some(ms) = line.trim().strip_prefix('~').and_then(|n| n.parse::<u64>().ok()) else { return Ok(Some(line)) };
            let begun = Instant::now();
            while begun.elapsed() < Duration::from_millis(ms) {
                check()?;
                std::thread::sleep(Duration::from_millis(5));
            }
        }
    }
    fn cancel(&self) -> Result { self.now.lock().unwrap().clear(); Ok(()) }
    fn close(&self) {}
}

/// The dark ground of the film, over the whole screen.
fn ground(s: Area) {
    let (tell, told) = std::sync::mpsc::channel();
    std::thread::spawn(move || unsafe {
        let _ = COLOR_WINDOW;
        let brush = windows::Win32::Graphics::Gdi::CreateSolidBrush(windows::Win32::Foundation::COLORREF(0x0040340c));
        let class = WNDCLASSW { lpfnWndProc: Some(plain), hbrBackground: HBRUSH(brush.0), lpszClassName: w!("DiveFilmGround"), ..Default::default() };
        RegisterClassW(&class);
        let h = CreateWindowExW(Default::default(), w!("DiveFilmGround"), w!("Desk"), WS_POPUP | WS_VISIBLE, s.0, s.1, s.2 - s.0, s.3 - s.1, None, None, None, None).expect("a window");
        apart::activate(h.0 as isize);
        let _ = tell.send(());
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).as_bool() { DispatchMessageW(&m); }
    });
    let _ = told.recv();
}
unsafe extern "system" fn plain(h: HWND, m: u32, a: windows::Win32::Foundation::WPARAM, b: LPARAM) -> windows::Win32::Foundation::LRESULT { unsafe { DefWindowProcW(h, m, a, b) } }

/// The windows with the shape on them.
fn glass() -> Vec<HWND> {
    unsafe extern "system" fn one(h: HWND, to: LPARAM) -> BOOL {
        unsafe { (*(to.0 as *mut Vec<HWND>)).push(h) };
        true.into()
    }
    let mut all: Vec<HWND> = vec![];
    unsafe { let _ = EnumWindows(Some(one), LPARAM(&raw mut all as isize)); }
    all.into_iter().filter(|h| win::class(h.0 as isize) == "DiveGlass" && unsafe { IsWindowVisible(*h) }.as_bool()).collect()
}
/// What is on them at this moment, cut to the part with something on it: its left and top corner, width, and blue, green, red and how much it covers.
struct Ink { at: (i32, i32), w: usize, px: Vec<[u8; 4]> }
/// The picture of a see-through window is what it shows on black. Its few colors tell how much of what is below still comes through.
fn covers(p: [u8; 4], tint: Option<Color>) -> u8 {
    let (b, g, r) = (p[0] as f32, p[1] as f32, p[2] as f32);
    let most = r.max(g).max(b);
    if most == 0.0 { return 0 }
    if let Some(Color(tr, tg, tb, _)) = tint {
        let k = most / tr.max(tg).max(tb) as f32;
        if k <= 1.02 && [(r, tr), (g, tg), (b, tb)].iter().all(|(v, t)| (v - *t as f32 * k).abs() < 3.0) { return (k * 255.0).min(255.0) as u8 }
    }
    // the dark ink of the film is 0b2630. Everything else has one channel that is full, or nearly
    if b >= g && g >= r && b <= 50.0 && r < b * 0.42 { return (b / 48.0 * 255.0).min(255.0) as u8 }
    // that ink on its light edge: how much there is of each
    let (ink, edge) = ((b - r) / 37.0, (r - (b - r) / 37.0 * 11.0) / 255.0);
    if b > r && edge > 0.0 && ink + edge <= 1.02 && (g - ink * 38.0 - edge * 255.0).abs() < 5.0 { return ((ink + edge) * 255.0).min(255.0) as u8 }
    most as u8
}
/// What belongs to the picture of a page in a row: from its white on the left to its white on the right. Nothing shows through there.
fn page(row: &[[u8; 4]]) -> std::ops::Range<usize> {
    let (mut out, mut from) = (0..0, None);
    for x in 0..=row.len() {
        if row.get(x).is_some_and(|p| p[0] & p[1] & p[2] == 255) { from.get_or_insert(x); continue }
        if let Some(a) = from.take() && x - a >= 120 { out = if out.is_empty() { a } else { out.start }..x }
    }
    out
}
fn shape(tint: Option<Color>) -> Vec<Ink> {
    glass().into_iter().filter_map(|h| {
        let mut r = RECT::default();
        unsafe { GetWindowRect(h, &mut r).ok()? };
        let (w, t) = (r.right - r.left, r.bottom - r.top);
        if w < 2 || t < 2 { return None }
        let c = screen::Canvas::new(w, t)?;
        if !unsafe { PrintWindow(h, c.dc(), PRINT_WINDOW_FLAGS(2)) }.as_bool() { return None }
        let px = c.pixels().as_chunks::<4>().0;
        let filled = |p: &[u8; 4]| p[0] | p[1] | p[2] != 0;
        let rows: Vec<usize> = (0..t as usize).filter(|y| px[y * w as usize..(y + 1) * w as usize].iter().any(filled)).collect();
        let (top, end) = (*rows.first()?, rows.last()? + 1);
        let (mut left, mut right) = (w as usize, 0);
        for y in top..end {
            let row = &px[y * w as usize..(y + 1) * w as usize];
            if let Some(x) = row.iter().position(filled) { left = left.min(x) }
            if let Some(x) = row.iter().rposition(filled) { right = right.max(x + 1) }
        }
        let mut out = Vec::with_capacity((right - left) * (end - top));
        for y in top..end {
            let row = &px[y * w as usize + left..y * w as usize + right];
            let page = page(row);
            out.extend(row.iter().enumerate().map(|(x, p)| [p[0], p[1], p[2], if page.contains(&x) { 255 } else { covers(*p, tint) }]));
        }
        Some(Ink { at: (r.left + left as i32, r.top + top as i32), w: right - left, px: out })
    }).collect()
}

fn voice(said: &[Said], t: f64) -> f64 {
    said.iter().map(|(a, b, _)| ((t - a) / 0.15).clamp(0.0, 1.0) * ((b - t) / 0.2).clamp(0.0, 1.0) * (0.5 + 0.3 * (t * 21.0).sin() + 0.2 * (t * 34.0 + 1.0).sin())).sum()
}

pub fn main() {
    dive_desk::dpi_aware();
    if !apart::here() {
        std::process::exit(apart::run_on(&format!("{}-film-{}", apart::NAME, std::process::id()), 0)); // once more, over there
    }
    let args: Vec<String> = std::env::args().skip(1).collect();
    let to = PathBuf::from(args.first().expect("a file for the film"));
    let scene = match args.get(1).map_or("film", String::as_str) { "writes" => WRITES, "marks" => MARKS, "things" => THINGS, "messages" => MESSAGES, _ => FILM };
    let fps: f64 = args.get(2).and_then(|f| f.parse().ok()).unwrap_or(30.0);
    let whole = screen::screens()[0];

    // the page, in a browser with a profile of its own
    let folder = std::env::temp_dir().join(format!("dive_film_{}", std::process::id()));
    std::fs::create_dir_all(folder.join("browser")).expect("a folder to work in");
    let page = std::fs::canonicalize(Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../docs/look")).join(scene.page).with_extension("html")).expect("the page");
    let page = format!("file:///{}", page.to_string_lossy().trim_start_matches(r"\\?\").replace('\\', "/"));
    let mut browser = Command::new(dive_desk::browser::program().expect("a browser"));
    browser.arg(format!("--app={page}")).arg(format!("--user-data-dir={}", folder.join("browser").display()))
        .args(["--no-first-run", "--no-default-browser-check", "--mute-audio", "--disable-sync", "--allow-browser-signin=false", "--disable-gpu", "--force-device-scale-factor=1", "--force-renderer-accessibility", "--disable-backgrounding-occluded-windows",
            "--disable-renderer-backgrounding", "--disable-features=CalculateNativeWinOcclusion,Translate", "--window-position=0,-31"]).arg(format!("--window-size={},{}", whole.2 - whole.0, whole.3 - whole.1 + 31)); // its title bar is above the screen
    if scene.open { browser.arg("--start-fullscreen"); }
    let mut browser = browser.stdout(Stdio::null()).stderr(Stdio::null()).spawn().expect("the browser starts");
    let begun = Instant::now();
    let there = loop {
        if let Some(w) = apart::shown().into_iter().find(|w| ["Trains", "Harbor Bakery"].iter().any(|t| win::title(*w).contains(t))) { break w }
        assert!(begun.elapsed() < Duration::from_secs(40), "the page did not come up");
        std::thread::sleep(Duration::from_millis(100));
    };
    if scene.open { apart::activate(there) } else { ground(whole) }

    std::fs::write(folder.join("config.json"), json!({"model": "haiku", "decider": "off", "mode": "wake", "microphone": "none", "memory": false, "spot": if scene.open { json!(null) } else { json!([0.5, 0.5375]) }}).to_string()).expect("the settings");
    let replies = Arc::new(Mutex::new(scene.replies.iter().copied().collect::<VecDeque<_>>()));
    let before = |t: &str| vec![(false, t.to_string()), (true, "See you there".to_string())];
    let talks: Talks = Arc::new(Mutex::new(vec![("Sam", before("Then on Friday"), 0), ("Mei", before("Is it Monday or Tuesday?"), 0)]));
    let listed = talks.clone();
    let app = dive_app::App::start_with(folder.clone(), Default::default(), |why| { eprintln!("ended: {why:?}"); std::process::exit(1) }, move |_, folder| {
        let brains: dive_core::Brains = Arc::new(move |_, system, _| Ok(Arc::new(Scripted { system: system.into(), replies: replies.clone(), now: Default::default(), turns: AtomicUsize::new(0) })));
        // no real key or mouse reaches this desktop, so both are messages to the windows, as they are for a task in the background
        let real = Arc::new(dive_desk::hands::Hands::with(Box::new(apart::Posted::default()), vec![]));
        let (hands, eyes, _) = dive_desk::beside::with(false, Box::new(apart::Posted::default()));
        let agent_pc = dive_agent::Pc::real(hands.clone());
        (Options { folder, listen: false, brains: Some(brains), linger: 30.0, hands: Some(real.clone()), eyes: Some(Arc::new(screen::Eyes::new())), own: Some((hands, eyes)), pc: Some(dive_core::Pc { chat: Arc::new(move |_| Box::new(Listed(listed.clone(), 0))), outside: Arc::new(Shows), idle: Arc::new(|| 1.0), ..dive_core::Pc::real(real) }), agent_pc: Some(agent_pc), ..Default::default() }, None)
    });
    let core = loop {
        if let Some(c) = app.core() { break c.clone() }
        std::thread::sleep(Duration::from_millis(10));
    };
    std::thread::sleep(Duration::from_secs(2));

    if args.get(1).is_some_and(|s| s == "messages") {
        core.post.begins(dive_agent::Inbox { say: "watch my messages".into(), ..Default::default() }, 1, "Nib | Sam").expect("it begins");
        std::thread::sleep(Duration::from_secs(3));
        let begun = Instant::now();
        std::thread::spawn(move || for (at, chat, text) in WRITTEN {
            std::thread::sleep(Duration::from_secs_f64(at).saturating_sub(begun.elapsed()));
            let mut all = talks.lock().unwrap();
            all[chat].1.push((false, text.into()));
            all[chat].2 += 1;
        });
    }
    // the pictures: the shape as often as asked, the windows below it whenever they changed
    let (start, over) = (Instant::now(), Arc::new(AtomicBool::new(false)));
    let secs = scene.secs;
    let tint = scene.tint.map(|c| dive_glass::words::colors(&Style { color: Some(c.into()), ..Default::default() }, Ground { calm: true, color: WHITE }).0);
    let below = { let over = over.clone(); std::thread::spawn(move || {
        let mut out: Vec<(f64, Vec<u8>)> = vec![];
        while !over.load(SeqCst) {
            let t = start.elapsed().as_secs_f64();
            let p = apart::grab(whole);
            let packed = small(&p.rgb, p.w, p.h);
            if out.last().is_none_or(|l| l.1 != packed) { out.push((t, packed)) }
            std::thread::sleep(Duration::from_millis(50));
        }
        out
    }) };
    let above = { let over = over.clone(); std::thread::spawn(move || {
        let mut out: Vec<(f64, Vec<Ink>)> = vec![];
        let mut n = 0;
        while !over.load(SeqCst) {
            let t = start.elapsed().as_secs_f64();
            out.push((t, shape(tint)));
            n = (n + 1).max((start.elapsed().as_secs_f64() * fps) as u64);
            std::thread::sleep(Duration::from_secs_f64(n as f64 / fps).saturating_sub(start.elapsed()));
        }
        out
    }) };
    let speaker = { let core = core.clone(); std::thread::spawn(move || {
        let mut told: Vec<usize> = vec![0; scene.said.len()];
        let mut quiet = true;
        loop {
            let t = start.elapsed().as_secs_f64();
            if t > secs { return }
            let v = voice(scene.said, t);
            if v > 0.0 || !quiet { core.on_level(v as f32) }
            quiet = v == 0.0;
            for (i, (a, b, s)) in scene.said.iter().enumerate() {
                let words: Vec<&str> = s.split(' ').collect();
                let n = if t < *a { 0 } else { (((t - a) / (b - a - 0.25) * words.len() as f64) as usize + 1).min(words.len()) };
                if n > told[i] && told[i] < words.len() { told[i] = n; core.on_partial(&words[..n].join(" "), true) }
                if t >= *b && told[i] == words.len() { told[i] += 1; println!("{t:6.2} said: {s}"); core.on_heard(s, true) }
            }
            std::thread::sleep(Duration::from_millis(15));
        }
    }) };
    let (mut was, mut up) = (String::new(), scene.open);
    while start.elapsed().as_secs_f64() < secs {
        let s = core.get(|s| format!("{} | {}", s.state["phase"].as_str().unwrap_or(""), s.state["text"].as_str().unwrap_or("")));
        if s != was { println!("{:6.2} {s}", start.elapsed().as_secs_f64()); was = s }
        if !up && apart::front() == there {
            // the page slides in as soon as Dive has brought it to the front
            up = true;
            unsafe { let _ = PostMessageW(Some(HWND(apart::focus_of(there) as _)), WM_KEYDOWN, windows::Win32::Foundation::WPARAM(0x77), LPARAM(1)); }
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    let _ = speaker.join();
    over.store(true, SeqCst);
    let (below, above) = (below.join().expect("the page"), above.join().expect("the shape"));
    core.get(|s| println!("{}", serde_like(&s.history)));
    app.close();
    let _ = browser.kill();
    println!("{} pictures of the shape, {} of what is below", above.len(), below.len());

    // both together, half as large as the film's 1920 by 1080 when the screen is larger than that
    let size = (1920usize, 1080usize);
    let mut film = Command::new("ffmpeg").args(["-y", "-loglevel", "error", "-f", "rawvideo", "-pix_fmt", "rgb24", "-s", &format!("{}x{}", size.0, size.1), "-r", &fps.to_string(), "-i", "-", "-threads", "2", "-vf", "scale=out_color_matrix=bt709:out_range=tv", "-colorspace", "bt709", "-color_primaries", "bt709", "-color_trc", "bt709", "-c:v", "libx264", "-preset", "veryfast", "-crf", "14", "-pix_fmt", "yuv420p"])
        .arg(&to).stdin(Stdio::piped()).spawn().expect("ffmpeg");
    let mut pipe = film.stdin.take().expect("a pipe");
    let full = ((whole.2 - whole.0) as usize, (whole.3 - whole.1) as usize);
    for i in 0..(secs * fps) as usize {
        let t = i as f64 / fps;
        let Some((_, page)) = below.iter().rev().find(|b| b.0 <= t).or(below.first()) else { break };
        let mut out = page.clone();
        if let Some((_, inks)) = above.iter().rev().find(|a| a.0 <= t + 0.5 / fps) {
            for ink in inks { lay(&mut out, size, ink, (whole.0, whole.1), full) }
        }
        if pipe.write_all(&out).is_err() { break }
    }
    drop(pipe);
    let _ = film.wait();
    let _ = std::fs::remove_dir_all(folder);
    std::process::exit(0);
}
fn serde_like(all: &[dive_types::Value]) -> String { all.iter().map(|t| format!("{} -> {}", t["command"], t["result"])).collect::<Vec<_>>().join("\n") }
/// To 1920 by 1080, by the mean of the pixels that fall on each.
fn small(rgb: &[u8], w: usize, h: usize) -> Vec<u8> {
    let (ow, oh) = (1920, 1080);
    if (w, h) == (ow, oh) { return rgb.to_vec() }
    let mut out = vec![0u8; ow * oh * 3];
    let (kx, ky) = (w as f32 / ow as f32, h as f32 / oh as f32);
    for y in 0..oh {
        let (y0, fy) = { let v = (y as f32 + 0.5) * ky - 0.5; (v.max(0.0) as usize, v.fract().max(0.0)) };
        let y1 = (y0 + 1).min(h - 1);
        for x in 0..ow {
            let (x0, fx) = { let v = (x as f32 + 0.5) * kx - 0.5; (v.max(0.0) as usize, v.fract().max(0.0)) };
            let x1 = (x0 + 1).min(w - 1);
            for c in 0..3 {
                let at = |x: usize, y: usize| rgb[(y * w + x) * 3 + c] as f32;
                let v = (at(x0, y0) * (1.0 - fx) + at(x1, y0) * fx) * (1.0 - fy) + (at(x0, y1) * (1.0 - fx) + at(x1, y1) * fx) * fy;
                out[(y * ow + x) * 3 + c] = v.round() as u8;
            }
        }
    }
    out
}
/// Lays the shape over the page, at the smaller size.
fn lay(out: &mut [u8], (w, h): (usize, usize), ink: &Ink, corner: (i32, i32), full: (usize, usize)) {
    let (kx, ky) = (full.0 as f32 / w as f32, full.1 as f32 / h as f32);
    let (l, t) = ((ink.at.0 - corner.0) as f32, (ink.at.1 - corner.1) as f32);
    let high = ink.px.len() / ink.w.max(1);
    let (x0, x1) = ((l / kx).floor().max(0.0) as usize, (((l + ink.w as f32) / kx).ceil() as usize + 1).min(w));
    let (y0, y1) = ((t / ky).floor().max(0.0) as usize, (((t + high as f32) / ky).ceil() as usize + 1).min(h));
    let at = |x: i64, y: i64| if x < 0 || y < 0 || x >= ink.w as i64 || y >= high as i64 { [0.0; 4] } else { ink.px[y as usize * ink.w + x as usize].map(f32::from) };
    for y in y0..y1 {
        for x in x0..x1 {
            let (fx, fy) = ((x as f32 + 0.5) * kx - 0.5 - l, (y as f32 + 0.5) * ky - 0.5 - t);
            let (ix, iy, ax, ay) = (fx.floor() as i64, fy.floor() as i64, fx - fx.floor(), fy - fy.floor());
            let (a, b, c, d) = (at(ix, iy), at(ix + 1, iy), at(ix, iy + 1), at(ix + 1, iy + 1));
            let p: [f32; 4] = std::array::from_fn(|i| (a[i] * (1.0 - ax) + b[i] * ax) * (1.0 - ay) + (c[i] * (1.0 - ax) + d[i] * ax) * ay);
            if p[3] == 0.0 { continue }
            let to = (y * w + x) * 3;
            for i in 0..3 { out[to + i] = (p[2 - i] + out[to + i] as f32 * (1.0 - p[3] / 255.0)).min(255.0) as u8 }
        }
    }
}
