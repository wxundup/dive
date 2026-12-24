//! Working the PC by voice alone, on the made-up clock and a pretend PC: a text field that takes keys as a real one does, a mouse, windows, a page.
mod common;
use std::sync::Arc;

use common::{DEFAULTS, START, Stage, Virtual, stage_with};
use dive_core::field::Field;
use dive_core::pc::Input;
use dive_core::{Clock, HOLDS, Pc};
use dive_types::{Area, Check, Element, Eyes, Fault, Hands, Picture, Result, Value, View, failed, json};
use parking_lot::Mutex;

/// The names Dive listens to are shared by the whole program, so one core at a time.
static ONE: Mutex<()> = Mutex::new(());

struct Is {
    log: Vec<(f64, String)>,
    // the field
    text: Vec<char>,
    at: usize,
    from: usize,
    tells: bool,
    field: bool,
    theirs: u64,
    // the rest
    mouse: (i32, i32),
    all: Vec<Element>,
    bar: Vec<Element>,
    windows: Vec<(isize, String)>,
    front: isize,
    screens: Vec<Area>,
    page: i32,
    stopped: bool,
}
/// The pretend PC.
struct Desk {
    clock: Arc<Virtual>,
    is: Mutex<Is>,
}
impl Desk {
    fn new(clock: Arc<Virtual>) -> Arc<Self> {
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
    fn did(&self, what: String) {
        let now = self.clock.now() - START;
        self.is.lock().log.push((now, what));
    }
    /// What was done since this was asked last.
    fn done(&self) -> Vec<String> {
        std::mem::take(&mut self.is.lock().log).into_iter().map(|l| l.1).collect()
    }
    fn text(&self) -> String {
        self.is.lock().text.iter().collect()
    }
    /// The text with | where the cursor is, and [..] around what is selected.
    fn field(&self) -> String {
        let is = self.is.lock();
        let (a, b) = (is.at.min(is.from), is.at.max(is.from));
        let s = |from: usize, to: usize| is.text[from..to].iter().collect::<String>();
        if a == b { format!("{}|{}", s(0, a), s(a, is.text.len())) } else { format!("{}[{}]{}", s(0, a), s(a, b), s(b, is.text.len())) }
    }
    fn write(&self, s: &str) {
        let mut is = self.is.lock();
        let (a, b) = (is.at.min(is.from), is.at.max(is.from));
        is.text.splice(a..b, s.chars());
        (is.at, is.from) = (a + s.chars().count(), a + s.chars().count());
    }
    /// A key, as a plain text field takes it. False: it does nothing in one.
    fn takes(&self, k: &str) -> bool {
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
struct Sees(Arc<Desk>);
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

struct Room {
    s: Stage,
    pc: Arc<Desk>,
}
impl Room {
    /// Says it word by word, with a pause of some seconds for |0.7.
    fn say(&self, text: &str) {
        self.s.say(text, false);
        self.wait(0.6);
    }
    fn wait(&self, secs: f64) {
        self.s.w.clock.sleep(secs);
    }
    /// Says it and tells what was done.
    fn does(&self, text: &str) -> Vec<String> {
        self.pc.done();
        self.say(text);
        self.pc.done()
    }
    /// What stands on the bar.
    fn bar(&self) -> String {
        let s = self.s.core.get(|s| s.state.clone());
        format!("{}: {}", s["phase"].as_str().unwrap(), s["text"].as_str().unwrap())
    }
    /// The last thing it said, even if it is gone from the bar.
    fn told(&self) -> String {
        self.s.w.log.lock().iter().rev().find(|e| e[1] == "send" && e[2]["type"] == "state" && ["say", "done", "stopped"].contains(&e[2]["phase"].as_str().unwrap())).map(|e| e[2]["text"].as_str().unwrap().to_string()).unwrap_or_default()
    }
    fn cues(&self) -> Vec<String> {
        self.s.w.log.lock().iter().filter(|e| e[1] == "cue").map(|e| e[2].as_str().unwrap().to_string()).collect()
    }
    /// What the agent was asked to do.
    fn asked(&self) -> Vec<String> {
        self.s.w.log.lock().iter().filter(|e| e[1] == "agent" && e[2] == "run").map(|e| e[3].as_str().unwrap().to_string()).collect()
    }
    fn numbers(&self) -> Vec<String> {
        self.s.core.numbers().into_iter().map(|n| format!("{} {}", n.0, n.1)).collect()
    }
}
fn room(cfg: Value, f: impl FnOnce(&Room)) {
    let _one = ONE.lock();
    let clock = Virtual::new(START);
    let pc = Desk::new(clock.clone());
    let (a, b) = (pc.clone(), pc.clone());
    let s = stage_with(clock, &DEFAULTS, &json!({"cfg": cfg, "judge_else": "no"}), Arc::new(Value::Null), Arc::new(|_, _| ()), move |_, o| {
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
    });
    s.w.clock.sleep(0.5);
    let r = Room { s, pc: b };
    f(&r);
    let log = std::mem::take(&mut r.pc.is.lock().log);
    drop(log);
    r.s.close();
}
fn free(f: impl FnOnce(&Room)) {
    room(json!({"hands_free": true}), f);
}


// --- 1. hands-free mode -----------------------------------------------------------------------------------------------------------------
#[test]
fn hands_free_is_a_choice() {
    room(json!({}), |r| {
        assert!(r.does("scroll down").is_empty(), "no name, no command");
        assert!(r.does("click save").is_empty());
        assert_eq!(r.does("hey dive hold shift"), ["shift down"], "with the name it works");
        r.say("hey dive release shift");
        r.say("hey dive hands free on");
        assert_eq!(r.s.core.get(|s| s.cfg["hands_free"].clone()), true);
        assert!(std::fs::read_to_string(r.s.folder.join("config.json")).unwrap().contains("\"hands_free\": true"), "kept");
        assert_eq!(r.does("press enter"), ["press enter"]);
        r.say("hands free off");
        r.wait(20.0);
        assert!(r.does("press enter").is_empty());
    });
}
#[test]
fn with_the_talk_key_held() {
    room(json!({}), |r| {
        r.s.core.key(0xA3, true);
        r.s.say("hold shift", true);
        r.s.core.key(0xA3, false);
        r.wait(0.5);
        assert_eq!(r.pc.done(), ["shift down"]);
    });
}
#[test]
fn asleep_it_hears_only_wake_up_and_its_name() {
    free(|r| {
        r.say("go to sleep");
        assert!(r.s.core.asleep() && r.bar().contains("Sleeping"));
        let on = |r: &Room| r.s.core.snapshot().iter().find(|e| e["type"] == "listening").unwrap()["on"].clone();
        assert_eq!(on(r), false, "it shows that it sleeps");
        r.wait(6.0);
        let state = r.s.core.get(|s| s.state.clone());
        assert_eq!((state["phase"].as_str(), state["idleMark"].as_bool()), (Some("idle"), Some(true)), "and stays in sight");
        for s in ["press enter", "scroll down", "twelve", "please open the window"] {
            assert!(r.does(s).is_empty(), "{s}");
        }
        assert!(r.asked().is_empty());
        r.say("wake up");
        assert!(!r.s.core.asleep());
        assert_eq!(on(r), true);
        assert_eq!(r.does("press enter"), ["press enter"]);
        r.say("stop listening");
        assert!(r.s.core.asleep());
        assert_eq!(r.does("hey dive press tab"), ["press tab"], "its name wakes it");
        assert!(!r.s.core.asleep());
    });
}
#[test]
fn other_sentences_go_the_normal_way() {
    free(|r| {
        assert!(r.does("I pressed enter and nothing happened").is_empty());
        assert!(r.does("so then she told me to scroll down and read it").is_empty());
        assert!(r.asked().is_empty(), "the judge says no");
        r.say("hey dive write a letter to my sister");
        assert_eq!(r.asked().len(), 1, "with the name the model does it");
        r.wait(3.0);
        r.say("open firefox");
        assert_eq!(r.asked().len(), 2, "what the agent understands by itself needs no name in this mode");
    });
}

// --- 2. numbers -------------------------------------------------------------------------------------------------------------------------
#[test]
fn numbers_on_everything() {
    free(|r| {
        r.say("show numbers");
        assert_eq!(r.numbers(), ["1 Save", "2 Cancel", "3 Save as", "4 Open", "5 Open", "6 Name", "7 Report", "8 Next", "9 Previous", "10 Settings", "11 Help", "12 Print", "13 Start"], "in reading order, the taskbar too, and no plain text");
        assert_eq!(r.does("two"), ["left 1 at 340,112"]);
        assert_eq!(r.numbers().len(), 13, "they are back after the click");
        assert_eq!(r.does("double click seven"), ["left 2 at 250,412"]);
        assert_eq!(r.does("open seven"), ["left 2 at 250,412"], "a list wants two clicks");
        assert_eq!(r.does("right click number four"), ["right 1 at 140,212"]);
        r.say("hover 12");
        assert_eq!(r.pc.cursor(), (940, 612));
        assert_eq!(r.does("drag three to nine"), ["drag 540,112 to 340,612"]);
        assert_eq!(r.does("shift click four"), ["shift+left 1 at 140,212"]);
        r.say("fifty");
        assert_eq!(r.told(), "There is no 50 here");
        // another window: its things get the numbers
        {
            let mut is = r.pc.is.lock();
            is.front = 2;
            is.all.truncate(2);
        }
        r.wait(1.0);
        assert_eq!(r.numbers(), ["1 Save", "2 Cancel", "3 Start"], "they follow the window by themselves");
        r.say("hide numbers");
        assert!(r.numbers().is_empty());
        assert_eq!(r.cues().last().unwrap(), "hide");
        assert!(r.does("two").is_empty());
    });
}
#[test]
fn numbers_need_no_name_while_they_are_shown() {
    room(json!({}), |r| {
        r.say("hey dive show numbers");
        r.wait(20.0);
        assert_eq!(r.does("two"), ["left 1 at 340,112"]);
        assert!(r.does("press enter").is_empty(), "this does not belong to the numbers");
        r.say("hide");
        assert!(r.numbers().is_empty());
        r.wait(20.0);
        assert!(r.does("two").is_empty());
    });
}
#[test]
fn a_number_that_can_go_on_waits_a_moment() {
    free(|r| {
        r.say("show numbers");
        r.pc.done();
        let at = |r: &Room| r.pc.is.lock().log.first().map(|l| l.0);
        let begun = r.s.w.clock.now() - START;
        r.say("seven");
        // one word takes 0.27 s here, and the ears notice a pause 0.312 s later
        assert!(at(r).unwrap() - begun < 0.59, "at the first pause: {}", at(r).unwrap() - begun);
        {
            let mut is = r.pc.is.lock();
            is.all = (0..25).map(|i| Element::new("button", &format!("b{i}"), (100, 30 * i, 180, 30 * i + 24), "")).collect();
        }
        r.say("show numbers");
        r.pc.done();
        let begun = r.s.w.clock.now() - START;
        r.say("twenty");
        assert!(at(r).unwrap() - begun > 0.59 && at(r).unwrap() - begun < 1.2, "it may become 21, so this waits a little longer: {}", at(r).unwrap() - begun);
        assert!(r.does("Twelve people came to the party").is_empty());
    });
}
#[test]
fn click_by_name() {
    free(|r| {
        assert_eq!(r.does("click save"), ["left 1 at 140,112"], "exactly this name, though another begins with it");
        assert_eq!(r.does("click save as"), ["left 1 at 540,112"]);
        assert_eq!(r.does("right click report"), ["right 1 at 250,412"]);
        assert!(r.does("click open").is_empty(), "two have this name");
        assert_eq!(r.numbers(), ["1 Open", "2 Open"]);
        assert!(r.bar().contains("Say the number"), "{}", r.bar());
        assert_eq!(r.does("two"), ["left 1 at 340,212"]);
        assert!(r.numbers().is_empty(), "these were only for this question");
        assert!(r.does("double click open").is_empty());
        assert_eq!(r.does("one"), ["left 2 at 140,212"], "what was asked for is done with the one they chose");
        assert!(r.does("click banana").is_empty());
        assert!(r.told().contains("can’t see “banana”"), "{}", r.told());
        assert_eq!(r.does("click start"), ["left 1 at 20,865"], "the taskbar, when the window has no such thing");
        assert_eq!(r.does("drag report to cancel"), ["drag 250,412 to 340,112"]);
    });
}
#[test]
fn more_than_fits() {
    free(|r| {
        r.pc.is.lock().all = (0..300).map(|i| Element::new("button", &format!("b{i}"), (i % 60 * 12, i / 60 * 12, i % 60 * 12 + 11, i / 60 * 12 + 11), "")).collect();
        r.say("show numbers");
        let first = r.numbers();
        assert!((60..250).contains(&first.len()) && r.told().contains("more numbers"), "{} {}", first.len(), r.told());
        r.say("more numbers");
        assert!(!r.numbers().is_empty() && !r.numbers().iter().any(|n| first.contains(n)), "the others");
    });
}
#[test]
fn the_agent_never_sees_the_labels() {
    free(|r| {
        r.say("show numbers");
        r.say("hey dive write a letter to my sister");
        r.wait(2.0);
        let log = r.s.w.log.lock().clone();
        let at = |f: &dyn Fn(&Value) -> bool| log.iter().position(f).unwrap();
        let run = at(&|e| e[1] == "agent" && e[2] == "run");
        assert!(log[..run].iter().rev().find(|e| e[1] == "cue").unwrap()[2] == "hide");
        assert_eq!(r.cues().last().unwrap(), "numbers", "and they come back");
    });
}

// --- 3. the grid ------------------------------------------------------------------------------------------------------------------------
#[test]
fn the_grid() {
    free(|r| {
        r.say("show grid");
        r.say("five");
        assert_eq!(r.does("click"), ["left 1 at 784,441"], "the middle of the middle");
        assert!(r.does("five").is_empty(), "a click ends it");
        r.say("show grid");
        r.say("one five nine");
        let (x, y) = (1568.0 / 3.0, 882.0 / 3.0);
        let want = (x / 3.0 + x / 9.0 * 2.0 + x / 18.0, y / 3.0 + y / 9.0 * 2.0 + y / 18.0);
        r.say("double click");
        assert_eq!(r.pc.cursor(), (want.0 as i32, want.1 as i32), "one after the other, in one breath");
        assert!(r.pc.done().iter().any(|d| d.starts_with("left 2")));
        r.say("show grid");
        r.say("nine");
        r.say("one");
        r.say("back");
        assert_eq!(r.does("right click"), [format!("right 1 at {},{}", 1568.0 / 6.0 * 5.0, 882.0 / 6.0 * 5.0)]);
        r.say("grid on screen two");
        assert_eq!(r.does("click"), ["left 1 at 2352,441"]);
        r.say("show grid on the other screen");
        assert_eq!(r.does("click"), ["left 1 at 2352,441"]);
        r.say("grid on screen five");
        assert_eq!(r.told(), "There is no screen 5");
        r.say("show grid");
        r.say("hide grid");
        assert_eq!(r.cues().last().unwrap(), "hide");
    });
}
#[test]
fn drag_with_the_grid() {
    free(|r| {
        r.say("show grid");
        r.say("one");
        r.say("mark");
        assert!(r.told().contains("drag here"));
        r.say("nine");
        let done = r.does("drag here");
        assert_eq!(done.len(), 1);
        assert!(done[0].starts_with("drag 261.") && done[0].contains(" to 1306."), "{done:?}");
        r.say("drag here");
        assert!(r.told().contains("mark"), "nothing was marked: {}", r.told());
    });
}
#[test]
fn the_grid_never_gets_too_small() {
    free(|r| {
        r.say("show grid");
        for _ in 0..9 {
            r.say("five");
        }
        r.say("click");
        assert_eq!(r.pc.cursor(), (783, 441));
    });
}

// --- 4. the mouse -----------------------------------------------------------------------------------------------------------------------
#[test]
fn the_mouse() {
    free(|r| {
        for (say, want) in [("click", "left 1"), ("double click", "left 2"), ("triple click", "left 3"), ("right click", "right 1"), ("middle click", "middle 1"), ("control click", "ctrl+left 1")] {
            assert_eq!(r.does(say), [format!("{want} at 500,500")], "{say}");
        }
        r.say("move the mouse left");
        assert_eq!(r.pc.cursor(), (440, 500));
        r.say("a bit more");
        assert_eq!(r.pc.cursor(), (428, 500));
        r.say("move the mouse down a lot");
        assert_eq!(r.pc.cursor(), (428, 800));
        r.say("move the mouse up 100 pixels");
        assert_eq!(r.pc.cursor(), (428, 700));
        r.say("move the mouse left 5000 pixels");
        assert_eq!(r.pc.cursor(), (0, 700), "no further than the screen");
        r.say("move the mouse to the middle of the screen");
        assert_eq!(r.pc.cursor(), (784, 441));
    });
}
#[test]
fn the_mouse_moves_until_stop() {
    free(|r| {
        r.say("keep moving right");
        let a = r.pc.cursor().0;
        r.wait(1.0);
        let b = r.pc.cursor().0;
        assert!((120..160).contains(&(b - a)), "{a} {b}");
        r.say("faster");
        let a = r.pc.cursor().0;
        r.wait(1.0);
        let faster = r.pc.cursor().0 - a;
        assert!(faster > 200, "{faster}");
        r.say("slower");
        r.say("down");
        let (x, y) = r.pc.cursor();
        r.wait(0.5);
        assert!(r.pc.cursor().0 == x && r.pc.cursor().1 > y, "another direction");
        r.say("stop");
        let at = r.pc.cursor();
        r.wait(1.0);
        assert_eq!(r.pc.cursor(), at);
        assert_eq!(r.told(), "Stopped");
        r.say("keep moving left");
        r.wait(20.0);
        assert_eq!(r.pc.cursor().0, 0, "it ends at the edge");
    });
}
#[test]
fn hold_and_let_go() {
    free(|r| {
        assert_eq!(r.does("hold the mouse"), ["left button down"]);
        r.say("move the mouse right");
        assert_eq!(r.does("let go"), ["left button up"]);
        r.say("show numbers");
        assert_eq!(r.does("hold seven"), ["left button down"]);
        assert_eq!(r.does("drop it on two"), ["left button up"]);
        assert_eq!(r.pc.cursor(), (340, 112));
        r.say("hide numbers");
        assert_eq!(r.does("hold the mouse"), ["left button down"]);
        r.wait(HOLDS + 1.0);
        assert_eq!(r.pc.done(), ["left button up"], "by itself after a while");
        r.say("let go");
        assert_eq!(r.told(), "Nothing is held");
    });
}

// --- 5. scrolling -----------------------------------------------------------------------------------------------------------------------
#[test]
fn scrolling() {
    free(|r| {
        assert_eq!(r.does("scroll down"), ["scroll -3 at 500,500"]);
        assert_eq!(r.does("a bit more"), ["scroll -1 at 500,500"]);
        assert_eq!(r.does("scroll up a lot"), ["scroll 10 at 500,500"]);
        assert_eq!(r.does("scroll down five times"), ["scroll -5 at 500,500"]);
        assert_eq!(r.does("scroll right"), ["across 3"]);
        assert_eq!(r.does("page down"), ["press pagedown"]);
        r.pc.is.lock().mouse = (1500, 860);
        assert_eq!(r.does("scroll down"), ["scroll -3 at 500,420"], "the mouse is beside the window");
        r.say("show numbers");
        assert_eq!(r.does("scroll seven down"), ["scroll -3 at 250,412"], "inside that area");
        r.say("hide numbers");
        r.say("scroll to the bottom");
        assert_eq!(r.pc.is.lock().page, 100);
        r.say("go to the top of the page");
        assert_eq!(r.pc.is.lock().page, 0);
    });
}
#[test]
fn scrolling_goes_on_until_stop() {
    free(|r| {
        r.say("keep scrolling down");
        r.wait(2.0);
        let n = r.pc.done().len();
        assert!((6..=9).contains(&n), "{n}");
        r.say("faster");
        r.pc.done();
        r.wait(2.0);
        assert!(r.pc.done().len() > 9);
        // "stop" acts on the word itself, before any silence
        let begun = r.s.w.clock.now() - START;
        r.say("stop");
        let last = r.pc.is.lock().log.last().map_or(0.0, |l| l.0);
        assert!(last - begun < 0.28, "{}", last - begun);
        r.pc.done();
        r.wait(2.0);
        assert!(r.pc.done().is_empty());
        assert!(!r.does("keep going").is_empty(), "and on again");
        r.say("stop");
    });
}

// --- 6. keys ----------------------------------------------------------------------------------------------------------------------------
#[test]
fn keys() {
    free(|r| {
        for (say, want) in [
            ("press enter", "press enter"), ("press control shift t", "press ctrl+shift+t"), ("press down three times", "press down x3"), ("press f5", "press f5"), ("press alt tab", "press alt+tab"), ("press windows d", "press win+d"), ("press delete", "press delete"),
            ("backspace", "press backspace"), ("press question mark", "press ?"), ("press page up", "press pageup"), ("press caps lock", "tap 0x14"), ("press control a", "press ctrl+a"), ("copy that", "press ctrl+c"), ("paste", "press ctrl+v"),
        ] {
            assert_eq!(r.does(say), [want], "{say}");
        }
        assert_eq!(r.does("hold shift"), ["shift down"]);
        assert_eq!(r.does("press right twice"), ["press right x2"]);
        assert_eq!(r.does("release shift"), ["shift up"]);
        assert_eq!(r.does("hold control"), ["ctrl down"]);
        assert_eq!(r.does("stop"), ["ctrl up"]);
        assert_eq!(r.does("hold down shift"), ["shift down"]);
        r.wait(HOLDS + 1.0);
        assert_eq!(r.pc.done(), ["shift up"], "nobody is left with a key that hangs");
        assert!(r.does("press control alt delete").is_empty());
        assert!(r.told().contains("Windows keeps"));
    });
}
#[test]
fn what_is_held_comes_up_when_dive_ends() {
    let kept: Arc<Mutex<Option<Arc<Desk>>>> = Arc::default();
    let k = kept.clone();
    free(move |r| {
        r.say("hold shift");
        r.s.core.close();
        *k.lock() = Some(r.pc.clone());
        assert_eq!(r.pc.done(), ["shift down", "shift up"]);
    });
    assert!(kept.lock().is_some());
}

// --- 7. windows -------------------------------------------------------------------------------------------------------------------------
#[test]
fn windows() {
    free(|r| {
        assert_eq!(r.does("switch to mail"), ["focus 2"]);
        assert_eq!(r.told(), "Inbox - Mail");
        assert_eq!(r.does("switch to photos"), ["focus 3"]);
        assert_eq!(r.does("next window"), ["focus 2"]);
        r.pc.is.lock().front = 1;
        assert_eq!(r.does("minimise"), ["Minimise 1"]);
        assert_eq!(r.does("maximise the window"), ["Maximise 1"]);
        assert_eq!(r.does("restore the window"), ["Restore 1"]);
        assert_eq!(r.does("close the window"), ["Close 1"]);
        assert_eq!(r.does("close mail"), ["Close 2"]);
        assert_eq!(r.does("snap left"), ["key win+left"]);
        assert_eq!(r.does("show the desktop"), ["press win+d"]);
        assert_eq!(r.does("task view"), ["press win+tab"]);
        assert_eq!(r.does("volume up"), ["press volumeup x5"]);
        assert_eq!(r.does("volume 40"), ["press volumedown x50", "press volumeup x20"]);
        assert_eq!(r.does("pause the music"), ["press playpause"]);
        assert_eq!(r.does("mute"), ["press mute"]);
    });
}

// --- 8. again, undo, help ---------------------------------------------------------------------------------------------------------------
#[test]
fn again_and_undo() {
    free(|r| {
        r.say("again");
        assert!(r.told().contains("nothing to do again"));
        r.say("press down");
        assert_eq!(r.does("again"), ["press down"]);
        assert_eq!(r.does("do that three times"), ["press down"; 3]);
        r.say("click save");
        assert_eq!(r.does("again"), ["left 1 at 140,112"]);
        assert_eq!(r.does("undo that"), ["press ctrl+z"]);
        assert_eq!(r.does("click cancel and then press enter"), ["left 1 at 340,112", "press enter"]);
        assert_eq!(r.does("again"), ["left 1 at 340,112", "press enter"], "both of them");
    });
}
#[test]
fn again_after_the_agent_is_for_the_agent() {
    room(json!({}), |r| {
        r.say("hey dive write a letter to my sister");
        r.wait(3.0);
        r.say("hey dive undo that");
        assert_eq!(r.asked().len(), 2, "{:?}", r.asked());
        assert!(r.pc.done().is_empty());
    });
}
#[test]
fn help_fits_what_is_on_show() {
    free(|r| {
        r.say("what can I say");
        assert!(r.told().contains("show numbers"), "{}", r.told());
        r.say("show grid");
        r.say("what can I say");
        assert!(r.told().contains("mark") && !r.told().contains("scroll down"), "{}", r.told());
        r.say("hide grid");
        r.say("start dictation");
        r.say("what can I say");
        assert!(r.told().contains("scratch that"), "{}", r.told());
    });
}

// --- 9. dictation -----------------------------------------------------------------------------------------------------------------------
#[test]
fn dictation() {
    free(|r| {
        r.say("start dictation");
        assert_eq!(r.bar(), "say: Dictation is on. Say “stop dictation” to end");
        r.wait(4.0);
        assert_eq!(r.bar(), "listening: Dictation");
        r.say("Dear Anna.");
        assert_eq!(r.pc.text(), "Dear Anna.");
        r.say("Thank you for the photos.");
        assert_eq!(r.pc.text(), "Dear Anna. Thank you for the photos.");
        r.say("New paragraph.");
        r.say("We come on Friday at three thirty p m question mark");
        assert_eq!(r.pc.text(), "Dear Anna. Thank you for the photos.\n\nWe come on Friday at 3:30 pm?");
        r.say("scratch that");
        r.say("scratch that");
        r.say("scratch that");
        assert_eq!(r.pc.text(), "Dear Anna.");
        r.say("stop dictation");
        assert!(r.does("This is not typed.").is_empty());
        assert_eq!(r.pc.text(), "Dear Anna.");
    });
}
#[test]
fn a_sentence_goes_on_after_a_pause() {
    free(|r| {
        r.say("start dictation");
        r.say("I went to the shop.");
        r.say("and bought some bread.");
        assert_eq!(r.pc.text(), "I went to the shop and bought some bread.", "the full stop was only a guess");
    });
}
#[test]
fn it_fits_what_stands_there() {
    free(|r| {
        r.pc.write("The weather is");
        r.say("start dictation");
        r.say("Very nice today.");
        assert_eq!(r.pc.text(), "The weather is very nice today.");
        // they put the cursor elsewhere with a click
        {
            let mut is = r.pc.is.lock();
            (is.at, is.from) = (3, 3);
            is.theirs += 1;
        }
        r.say("Lovely.");
        assert_eq!(r.pc.text(), "The lovely weather is very nice today.", "in the middle: no capital, no full stop, one space");
    });
}
#[test]
fn editing_by_voice() {
    free(|r| {
        r.say("start dictation");
        r.say("The quick brown fox jumps over the lazy dog.");
        r.say("delete the last three words");
        assert_eq!(r.pc.text(), "The quick brown fox jumps over");
        r.say("undo that");
        assert_eq!(r.pc.text(), "The quick brown fox jumps over the lazy dog.");
        r.say("replace brown with red");
        assert_eq!(r.pc.field(), "The quick red fox jumps over the lazy dog.|", "and the cursor is back at the end");
        r.say("select quick");
        assert_eq!(r.pc.field(), "The [quick] red fox jumps over the lazy dog.");
        r.say("slow");
        assert_eq!(r.pc.text(), "The slow red fox jumps over the lazy dog.", "what is said takes the place of what is selected");
        r.say("capitalise fox");
        assert_eq!(r.pc.text(), "The slow red Fox jumps over the lazy dog.");
        r.say("all caps lazy dog");
        assert_eq!(r.pc.text(), "The slow red Fox jumps over the LAZY DOG.");
        r.say("insert after red");
        r.say("and white");
        assert_eq!(r.pc.text(), "The slow red and white Fox jumps over the LAZY DOG.");
        r.say("go before slow");
        assert_eq!(r.pc.field(), "The |slow red and white Fox jumps over the LAZY DOG.");
        r.say("go to the end");
        assert_eq!(r.pc.field(), "The slow red and white Fox jumps over the LAZY DOG.|");
        r.say("delete jumps");
        assert_eq!(r.pc.text(), "The slow red and white Fox over the LAZY DOG.");
        r.say("It sleeps.");
        r.say("delete that sentence");
        assert_eq!(r.pc.text(), "The slow red and white Fox over the LAZY DOG.");
        r.say("select from red to white");
        assert_eq!(r.pc.field(), "The slow [red and white] Fox over the LAZY DOG.");
        r.say("scratch that");
        assert_eq!(r.pc.text(), "The slow  Fox over the LAZY DOG.");
        r.say("delete everything");
        assert_eq!(r.pc.text(), "");
        r.say("undo that");
        assert_eq!(r.pc.text(), "The slow  Fox over the LAZY DOG.");
    });
}
#[test]
fn correct_offers_other_ways() {
    free(|r| {
        r.say("start dictation");
        r.say("I know weather it rains.");
        r.say("correct weather");
        assert_eq!(r.pc.field(), "I know [weather] it rains.");
        let line = r.bar();
        assert!(line.contains("1  whether"), "{line}");
        r.say("one");
        assert_eq!(r.pc.text(), "I know whether it rains.");
        r.say("correct rains");
        r.say("snows");
        assert_eq!(r.pc.text(), "I know whether it snows.", "saying it again works, too");
        r.say("correct snows");
        r.say("spell that");
        r.say("p o u r s");
        assert_eq!(r.pc.text(), "I know whether it pours.");
    });
}
#[test]
fn it_stops_trusting_its_own_text() {
    free(|r| {
        r.pc.is.lock().tells = false; // an app that does not say what is in its field
        r.say("start dictation");
        r.say("Hello there.");
        r.say("How are you?");
        r.say("scratch that");
        assert_eq!(r.pc.text(), "Hello there.");
        // now they type something themselves
        r.pc.write(" abc");
        r.pc.is.lock().theirs += 4;
        r.say("scratch that");
        assert_eq!(r.pc.text(), "Hello there. abc", "it does not delete what it did not write");
        r.say("delete the last word");
        assert_eq!(r.pc.text(), "Hello there. ", "by the keys every app knows");
        // another window
        r.say("Good.");
        r.pc.is.lock().front = 3;
        r.pc.done();
        r.say("scratch that");
        assert!(r.pc.text().ends_with("Good."));
    });
}
#[test]
fn it_believes_the_app() {
    free(|r| {
        r.say("start dictation");
        r.say("One two three.");
        // the app changed it by itself, as a spelling checker does
        {
            let mut is = r.pc.is.lock();
            is.text = "One, two, three.".chars().collect();
            (is.at, is.from) = (16, 16);
        }
        r.wait(2.0);
        r.say("delete the last word");
        assert_eq!(r.pc.text(), "One, two,");
    });
}
#[test]
fn no_text_field() {
    free(|r| {
        r.pc.is.lock().field = false;
        r.say("start dictation");
        assert!(r.told().contains("Click into a text field"), "{}", r.told());
        r.say("Hello there.");
        assert!(r.pc.text().is_empty(), "letters are not thrown at a button");
    });
}
#[test]
fn type_without_the_mode() {
    room(json!({}), |r| {
        r.say("hey dive type hello comma this is a test");
        assert_eq!(r.pc.text(), "Hello, this is a test");
    });
}

// --- 10. spelling -----------------------------------------------------------------------------------------------------------------------
#[test]
fn spelling() {
    free(|r| {
        r.say("start dictation");
        r.say("My name is");
        r.say("spell it capital k o v a c");
        assert_eq!(r.pc.text(), "My name is Kovac");
        r.say("start spelling");
        r.wait(4.0);
        assert_eq!(r.bar(), "listening: Spelling");
        r.say("alpha bravo");
        r.say("double t dot com");
        assert_eq!(r.pc.text(), "My name is Kovac abtt.com");
        r.say("what a lovely day");
        assert_eq!(r.pc.text(), "My name is Kovac abtt.com", "no letters, so nothing is typed");
        r.say("stop spelling");
        assert_eq!(r.bar(), "listening: Dictation");
        r.say("spell that");
        r.say("x y z");
        assert_eq!(r.pc.text(), "My name is Kovac xyz");
    });
}

// --- 11. patience ----------------------------------------------------------------------------------------------------------------------
#[test]
fn patience() {
    // (setting, how long a pause in "drag 3 ... to 9" may be)
    for (step, long) in [("quick", 1.1), ("normal", 1.4), ("more", 3.8)] {
        room(json!({"hands_free": true, "patience": step}), |r| {
            r.say("show numbers");
            assert_eq!(r.does(&format!("drag three |{long} to nine")), ["drag 540,112 to 340,612"], "{step}");
        });
    }
    // even when the sentence was over, what comes soon belongs to it
    free(|r| {
        r.say("show numbers");
        assert_eq!(r.does("drag three |3.5 to nine"), ["drag 540,112 to 340,612"]);
    });
    let wait = |step: &str, text: &str| {
        let mut out = None;
        room(json!({"hands_free": true, "patience": step}), |r| out = r.s.core.on_pause(text, false));
        out
    };
    for text in ["scroll down", "press down", "I would like to know something about"] {
        let all = ["quick", "normal", "more"].map(|s| wait(s, text));
        assert!(all[2] > all[0], "{text}: {all:?}");
        assert!(all[2].unwrap() >= 0.9, "{text}: {all:?}");
    }
}

// --- 12. phrases that only sound right ---------------------------------------------------------------------------------------------------
#[test]
fn sound_alikes() {
    free(|r| {
        r.say("show numb hers");
        assert_eq!(r.numbers().len(), 13);
        assert_eq!(r.does("clique eight"), ["left 1 at 140,612"]);
        assert_eq!(r.does("click ate"), ["left 1 at 140,612"]);
        assert_eq!(r.does("to"), ["left 1 at 340,112"]);
        assert_eq!(r.does("drag tree to for"), ["drag 540,112 to 140,212"]);
        r.say("hide numbers");
        assert_eq!(r.does("scroll dawn"), ["scroll -3 at 340,112"]);
        // the first model made "okay" of it, the other one heard the number
        r.say("show numbers");
        r.pc.done();
        r.s.w.now.lock()["other"] = json!({"Okay.": "Eight."});
        assert_eq!(r.does("Okay."), ["left 1 at 140,612"]);
    });
}
#[test]
fn ordinary_sentences_do_nothing() {
    free(|r| {
        let all = include_str!("../../words/tests/ordinary.txt");
        let all: Vec<&str> = all.lines().filter(|l| !l.trim().is_empty() && !l.starts_with('#')).collect();
        assert!(all.len() >= 150);
        r.pc.done();
        for (i, s) in all.iter().enumerate() {
            if i % 40 == 0 {
                r.say("show numbers");
                r.pc.done();
            }
            r.s.say(s, false);
            let done = r.pc.done();
            assert!(done.is_empty(), "{s}: {done:?}");
        }
    });
}

// --- 13. speed --------------------------------------------------------------------------------------------------------------------------
#[test]
fn quick_enough() {
    free(|r| {
        // a full screen: 160 things and 40 windows
        {
            let mut is = r.pc.is.lock();
            is.all = (0..160).map(|i| Element::new("button", &format!("Button number {i} with a long name"), (i % 16 * 90, i / 16 * 60, i % 16 * 90 + 70, i / 16 * 60 + 24), "")).collect();
            is.windows = (1..40).map(|i| (i, format!("Document {i} - Writer"))).collect();
        }
        r.say("show numbers");
        let mut slow = (0.0f64, "");
        for text in ["scroll down", "press control shift t", "double click forty five", "switch to document twelve", "drag three to nine", "I told her that we would come on Friday"] {
            r.pc.done();
            let t = std::time::Instant::now();
            r.s.core.on_pause(text, false);
            r.s.core.on_heard(text, false);
            let mine = t.elapsed().as_secs_f64();
            r.wait(1.2);
            if mine > slow.0 {
                slow = (mine, text);
            }
        }
        println!("the slowest took {:.1} ms: {}", slow.0 * 1000.0, slow.1);
        assert!(slow.0 < 0.05, "{slow:?}");
    });
}
