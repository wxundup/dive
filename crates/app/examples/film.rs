//! Films the whole of Dive doing what docs/look/dive-loop.mp4 shows, on a desktop nobody sees: the real core, agent, hands and eyes on a real page in a real
//! browser (docs/look/trains.html), in a throwaway folder. Only the model is scripted, and the words come as text instead of sound. On a Mac it takes pictures of the same, on a screen
//! that is only made up, where the hands and eyes reach nothing but that page.
//! cargo run --release -p dive --example film -- <film.mp4, on a Mac a folder> [film, writes, marks, facts, things or messages] [frames a second]
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use dive_app::App;
use dive_core::Options;
use dive_core::post::{chat::Chat, make::Outside, minds};
use dive_types::{Brain, Check, Element, Result, View, json};

#[cfg(target_os = "macos")]
#[path = "alone/mac.rs"]
#[allow(dead_code)]
mod alone;
#[cfg_attr(windows, path = "film/win.rs")]
#[cfg_attr(target_os = "macos", path = "film/mac.rs")]
mod os;

/// What they say: from when to when, in seconds.
type Said = (f64, f64, &'static str);
struct Scene {
    said: &'static [Said],
    /// one reply for each question the model gets. A line with ~ is a pause in milliseconds
    replies: &'static [&'static str],
    /// the page in docs/look, and what it is called
    page: &'static str,
    title: &'static str,
    /// that page is there from the start on, and the dot rests in its corner
    open: bool,
    /// the color the words get
    #[cfg_attr(not(windows), allow(dead_code))]
    tint: Option<&'static str>,
    secs: f64,
}
impl Scene {
    fn file(&self) -> PathBuf { std::fs::canonicalize(Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../docs/look")).join(self.page).with_extension("html")).expect("the page") }
}
/// Questions about today. The weather is the real one, fetched as Dive always does it, and so are the pages. What the model makes of them is written down before.
const FACTS: Scene = Scene {
    said: &[(1.0, 3.0, "Hey Dive, what’s the weather in Porto this week?"), (13.0, 14.4, "Hey Dive, how much is bitcoin?"), (21.0, 22.6, "Hey Dive, did Arsenal win last week?")],
    replies: &[
        r#"~600
{"a":"lookup","q":"price of bitcoin","pages":["https://api.coinbase.com/v2/prices/BTC-USD/spot"]}"#,
        r#"~600
{"a":"show","text":"Bitcoin is at $87,432.","views":[{"kind":"icon","name":"bitcoin"},{"kind":"number","value":87432,"unit":"$","change":2.4,"note":"since yesterday"}]}
{"a":"done"}"#,
        r#"~600
{"a":"lookup","q":"last game of Arsenal","pages":["https://site.api.espn.com/apis/site/v2/sports/soccer/eng.1/teams/arsenal/schedule"]}"#,
        r#"~600
{"a":"show","text":"They won 3-2 on Sunday.","view":{"kind":"score","sides":[["Arsenal",3],["Man United",2]],"note":"20 Dec, Premier League"}}
{"a":"done"}"#,
    ],
    page: "trains", title: "Trains", open: false, tint: None, secs: 29.0,
};
/// The weather of the film: sun until Friday and rain after it.
fn mild() -> dive_agent::web::Web {
    let days: Vec<String> = (1..9).map(|d| format!("2026-06-0{d}")).collect(); // the first is a Monday
    let hours: Vec<String> = days.iter().take(2).flat_map(|d| (0..24).map(move |h| format!("{d}T{h:02}:00"))).collect();
    let n = hours.len();
    let all = json!({"current": {"time": "2026-06-01T10:00", "temperature_2m": 21, "apparent_temperature": 21, "weather_code": 0, "is_day": 1, "wind_speed_10m": 9},
        "daily": {"time": days, "weather_code": [0, 0, 1, 0, 1, 61, 61, 3], "temperature_2m_max": [24, 25, 26, 27, 25, 17, 18, 20], "temperature_2m_min": [14, 15, 15, 16, 16, 12, 11, 12], "precipitation_probability_max": [0, 0, 0, 0, 5, 90, 80, 20]},
        "hourly": {"time": hours, "temperature_2m": vec![20; n], "weather_code": vec![0; n], "precipitation_probability": vec![0; n], "is_day": vec![1; n]}});
    dive_agent::web::Web { weather: Arc::new(move |_, _| dive_memory::facts::weather_of(&all, "Porto", false).ok_or(dive_types::Fault::Failed("no weather".into()))), ..Default::default() }
}
const FILM: Scene = Scene {
    said: &[(1.0, 3.3, "Hey Dive, what’s the weather in Porto this week?"), (13.1, 14.95, "Thursday looks good. Find me a train."), (24.5, 25.5, "Yes, that one."), (30.3, 31.0, "Go ahead.")],
    replies: &[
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
    title: "Trains",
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
    title: "Harbor Bakery",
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
    title: "Harbor Bakery",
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
    title: "Harbor Bakery",
    open: true,
    tint: None,
    secs: 24.0,
};

/// Somebody writes, they say what to answer, and somebody else gets a page made. The chat is only a list here, and T3 Code and GitHub are stand-ins.
const MESSAGES: Scene = Scene {
    said: &[(5.2, 6.9, "Tell him I’m in, around nine."), (13.6, 14.7, "Yes, make it for her.")],
    replies: &[],
    page: "orders",
    title: "Harbor Bakery",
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
        let _ = std::fs::write(folder.join("index.html"), "<!doctype html><meta charset=utf-8><title>Split it</title><style>body{margin:0;background:#fff;color:#0b2630;font:600 34px 'Segoe UI',system-ui}main{width:760px;margin:70px auto}h1{font-size:74px;margin:0 0 40px}div{display:flex;justify-content:space-between;padding:18px 0;border-bottom:3px solid #0b2630}i{display:block;height:14px;border-radius:7px;background:#ff5426;width:60%;margin:34px 0}b{font-size:104px}</style><main><h1>Split it</h1><div>Total<span>$84.60</span></div><div>People<span>4</span></div><div>Tip<span>18 %</span></div><i></i>Each pays<br><b>$24.96</b></main>");
        Ok("A page that splits a bill.".into())
    }
    fn keep(&self, _: &Path, name: &str, _: &str) -> Result<String> { Ok(format!("you/{name}")) }
    fn picture(&self, folder: &Path, to: &Path) -> Result { dive_desk::made::picture(folder, to) }
}
/// What the model would say to each kind of question about messages.
fn about_messages(system: &str, text: &str) -> Option<String> {
    if text.contains("(still being said)") { return Some("0".into()) } // nothing is done before the sentence is over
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

fn voice(said: &[Said], t: f64) -> f64 {
    said.iter().map(|(a, b, _)| ((t - a) / 0.15).clamp(0.0, 1.0) * ((b - t) / 0.2).clamp(0.0, 1.0) * (0.5 + 0.3 * (t * 21.0).sin() + 0.2 * (t * 34.0 + 1.0).sin())).sum()
}

fn ended(why: Option<&str>) { eprintln!("ended: {why:?}"); std::process::exit(1) }

fn main() { os::run(work) }
fn work(folder: PathBuf) {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let to = PathBuf::from(args.first().expect("where the film goes"));
    let scene = match args.get(1).map_or("film", String::as_str) { "writes" => WRITES, "marks" => MARKS, "facts" => FACTS, "things" => THINGS, "messages" => MESSAGES, _ => FILM };
    let fps: f64 = args.get(2).and_then(|f| f.parse().ok()).unwrap_or(30.0);
    let mut stage = os::Stage::new(&folder, &scene);

    std::fs::write(folder.join("config.json"), json!({"model": "haiku", "decider": "off", "mode": "wake", "microphone": "none", "memory": false, "spot": if scene.open { json!(null) } else { json!([0.5, 0.5375]) }}).to_string()).expect("the settings");
    let replies = Arc::new(Mutex::new(scene.replies.iter().copied().collect::<VecDeque<_>>()));
    let before = |t: &str| vec![(false, t.to_string()), (true, "See you there".to_string())];
    let talks: Talks = Arc::new(Mutex::new(vec![("Sam", before("Then on Friday"), 0), ("Mei", before("Is it Monday or Tuesday?"), 0)]));
    let listed = talks.clone();
    let brains: dive_core::Brains = Arc::new(move |_, system, _| Ok(Arc::new(Scripted { system: system.into(), replies: replies.clone(), now: Default::default(), turns: AtomicUsize::new(0) })));
    let web = if args.get(1).is_some_and(|s| s == "facts") { dive_agent::web::Web::real() } else { mild() };
    let app = stage.app(folder, brains, web, move |pc| dive_core::Pc { chat: Arc::new(move |_| Box::new(Listed(listed.clone(), 0))), outside: Arc::new(Shows), idle: Arc::new(|| 1.0), ..pc });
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
    let (start, secs) = (Instant::now(), scene.secs);
    let film = stage.films(&to, start, fps);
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
    let mut was = String::new();
    while start.elapsed().as_secs_f64() < secs {
        let s = core.get(|s| format!("{} | {}", s.state["phase"].as_str().unwrap_or(""), s.state["text"].as_str().unwrap_or("")));
        if s != was { println!("{:6.2} {s}", start.elapsed().as_secs_f64()); was = s }
        stage.turn();
        std::thread::sleep(Duration::from_millis(10));
    }
    let _ = speaker.join();
    core.get(|s| println!("{}", serde_like(&s.history)));
    app.close();
    stage.ends(film, secs);
}
fn serde_like(all: &[dive_types::Value]) -> String { all.iter().map(|t| format!("{} -> {}", t["command"], t["result"])).collect::<Vec<_>>().join("\n") }
