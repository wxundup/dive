//! The core with the real agent in it. The models, the hands and the screen are made up, the time is real.
mod common;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
use std::time::{Duration, Instant};

use common::{DEFAULTS, FakeEyes, FakeHands, START, Virtual, World, event};
use dive_core::{Core, Options, keys, pc};
use dive_types::{Brain, Check, Result, Value, json};
use parking_lot::Mutex;

/// Says what it is given, one line for each question. "wait" as a line: nothing comes until it is stopped.
struct Scripted {
    lines: Arc<Mutex<Vec<&'static str>>>,
    now: Mutex<Vec<String>>,
    turns: AtomicUsize,
}
impl Brain for Scripted {
    fn kind(&self) -> &str { "haiku" }
    fn label(&self) -> String { "Haiku".into() }
    fn model(&self) -> String { "haiku".into() }
    fn alive(&self) -> bool { true }
    fn turns(&self) -> usize { self.turns.load(SeqCst) }
    fn used(&self) -> f64 { dive_types::now() }
    fn warm(&self, _: f64) -> bool { true }
    fn ask(&self, _: &str, _: &[String], _: bool, _: Check) -> Result {
        self.turns.fetch_add(1, SeqCst);
        let mut lines = self.lines.lock();
        let next = if lines.is_empty() { r#"{"a":"done"}"# } else { lines.remove(0) };
        *self.now.lock() = next.lines().map(|l| format!("{l}\n")).collect();
        Ok(())
    }
    fn next(&self, check: Check) -> Result<Option<String>> {
        let line = { let mut now = self.now.lock(); if now.is_empty() { return Ok(None) } else { now.remove(0) } };
        if line == "wait\n" {
            loop {
                check()?;
                std::thread::sleep(Duration::from_millis(5));
            }
        }
        Ok(Some(line))
    }
    fn cancel(&self) -> Result { self.now.lock().clear(); Ok(()) }
    fn close(&self) {}
}
struct Real {
    w: Arc<World>,
    core: Arc<Core>,
    folder: std::path::PathBuf,
}
/// front: the window as [title, [[role, name, value], ..]]. harm: what the decision model says about a step.
fn real(front: Value, lines: &[&'static str], harm: f64) -> Real {
    static N: AtomicUsize = AtomicUsize::new(0);
    let folder = std::env::temp_dir().join(format!("dive_core_real_{}_{}", std::process::id(), N.fetch_add(1, SeqCst)));
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("config.json"), json!({"model": "haiku", "decider": "free"}).to_string()).unwrap();
    let mut now = DEFAULTS.clone();
    now["front"] = front;
    let w = World::new(Virtual::free(START, 1.0), now, Arc::new(Value::Null));
    let lines = Arc::new(Mutex::new(lines.to_vec()));
    let (a, b) = (w.clone(), w.clone());
    let core = Core::new(Options {
        send: Arc::new(move |m| a.note("send", &[event(m)])),
        folder: folder.clone(),
        hands: Some(FakeHands::new(w.clone())),
        eyes: Some(Arc::new(FakeEyes(w.clone()))),
        brains: Some(Arc::new(move |_, system, _| {
            // only the agent itself follows the script, not the models that judge
            let lines = if system.starts_with("You are Dive") { lines.clone() } else { Arc::default() };
            Ok(Arc::new(Scripted { lines, now: Mutex::default(), turns: AtomicUsize::new(0) }) as Arc<dyn Brain>)
        })),
        decide: Some(Arc::new(move |state, questions, _| {
            questions.get("harm")?;
            b.note("harm", &[state["next_step"].clone(), state["window_in_front"].clone()]);
            json!({"harm": harm}).as_object().cloned()
        })),
        ..Default::default()
    });
    Real { w, core, folder }
}
impl Real {
    fn all(&self, who: &str, what: &str) -> Vec<Value> {
        self.w.log.lock().iter().filter(|e| e[1] == who && (e[2] == what || e[2]["phase"] == what || e[2]["type"] == what)).cloned().collect()
    }
    fn wait(&self, what: &str, f: impl Fn() -> bool) {
        let end = Instant::now() + Duration::from_secs(10);
        while !f() {
            assert!(Instant::now() < end, "{what}: {:#?}", self.w.log.lock());
            std::thread::sleep(Duration::from_millis(2));
        }
    }
    fn close(self) {
        let began = Instant::now();
        self.core.close();
        assert!(began.elapsed() < Duration::from_millis(500), "closing took {:?}", began.elapsed());
        assert_eq!(self.core.threads(), 0);
        let (weak, folder) = (Arc::downgrade(&self.core), self.folder.clone());
        drop(self);
        let end = Instant::now() + Duration::from_secs(10);
        while weak.strong_count() > 0 {
            assert!(Instant::now() < end, "somebody still holds the core");
            std::thread::sleep(Duration::from_millis(5));
        }
        let _ = std::fs::remove_dir_all(folder);
    }
}
fn shop() -> Value {
    json!(["Checkout - Garden shop", [["button", "Back", ""], ["button", "Continue", ""]]])
}
const CLICKS: &str = "{\"a\":\"click\",\"id\":1}\n{\"a\":\"done\",\"say\":\"Done\"}";

#[test]
fn a_command_from_the_words_to_the_click_and_the_history() {
    let r = real(json!(["Notes", [["button", "Back", ""], ["button", "Bold", ""]]]), &[CLICKS], 0.0);
    r.core.submit("make the marked words stand out");
    r.wait("it ends", || !r.all("send", "history").is_empty() && r.core.free());
    assert_eq!(r.all("hands", "click").len(), 1);
    let last = r.core.get(|s| s.history[0].clone());
    assert_eq!((&last["command"], &last["status"]), (&json!("make the marked words stand out"), &json!("done")));
    assert!(r.folder.join("data/history.json").exists());
    r.close();
}
#[test]
fn the_decision_model_adds_a_question_before_a_step_that_may_cost_them() {
    for (harm, yes, clicks) in [(0.9, true, 1), (0.9, false, 0), (0.2, false, 1)] {
        let r = real(shop(), &[CLICKS, r#"{"a":"done"}"#], harm);
        r.core.submit("go on with the thing in front of me");
        if harm > 0.75 {
            r.wait("it asks", || !r.all("send", "asking").is_empty());
            assert_eq!(r.all("hands", "click").len(), 0);
            r.core.answer(yes);
        }
        r.wait("it ends", || !r.all("send", "history").is_empty() && r.core.free());
        assert_eq!(r.all("hands", "click").len(), clicks, "{harm} {yes}");
        let asked = r.w.log.lock().iter().find(|e| e[1] == "harm").cloned().unwrap();
        assert_eq!((&asked[2], &asked[3]), (&json!("Click Continue"), &json!("Checkout - Garden shop")));
        r.close();
    }
}
#[test]
fn closing_while_a_model_is_still_thinking_and_while_a_question_is_open() {
    let r = real(shop(), &["wait"], 0.0);
    r.core.submit("go on with the thing in front of me");
    r.wait("it works", || !r.all("send", "working").is_empty());
    std::thread::sleep(Duration::from_millis(150));
    assert!(r.core.get(|s| s.running));
    r.close();
    let r = real(shop(), &[CLICKS], 0.9);
    r.core.submit("go on with the thing in front of me");
    r.wait("it asks", || !r.all("send", "asking").is_empty());
    r.close();
}

#[test]
fn a_harder_part_gets_a_better_model() {
    let r = real(shop(), &[], 0.0);
    let a = &r.core.agent;
    a.push_later("");
    a.hear("then rewrite them as a report", true);
    assert_eq!(a.take_steers(), ["then rewrite them as a report"]);
    assert!(a.take_steers().is_empty());
    r.close();
}

// --- the keyboard and what windows say, as far as they can be tried without touching either
#[cfg(windows)]
#[test]
fn left_and_right_keys() {
    for (vk, scan, second, want) in [(0x11, 0x1D, true, 0xA3), (0x11, 0x1D, false, 0xA2), (0x12, 0x38, true, 0xA5), (0x12, 0x38, false, 0xA4), (0x10, 0x36, false, 0xA1), (0x10, 0x2A, false, 0xA0), (0x77, 0x42, false, 0x77), (0x1B, 1, false, 0x1B)] {
        assert_eq!(keys::side(vk, scan, second), want);
    }
}
#[test]
fn listening_to_the_keyboard_ends_at_once() {
    for _ in 0..3 {
        let began = Instant::now();
        drop(keys::Keys::listen(Box::new(|_, _, _| ())).expect("the system allows it"));
        assert!(began.elapsed() < Duration::from_secs(1));
    }
}
#[test]
fn what_stands_in_fields_does_not_go_to_a_model() {
    let all = "What the window shows\nWindow:  ()\nbutton \"Save\"\nedit \"Name\" #2 = Ysolde\ncheckbox \"Keep\" (on)\ncombobox \"Size\" = Large\n\nText in edit \"Name\":\nmy private words";
    assert_eq!(pc::only_labels(all), "button \"Save\"\nedit \"Name\" #2\ncheckbox \"Keep\" (on)\ncombobox \"Size\"");
    // the way it comes from a page, and from a terminal, where the text is all there is
    assert_eq!(pc::only_labels("Window:  ()\ndocument \"Mail\"\ntext \"Inbox\"\nedit \"Message\"\nText in document \"Mail\":\nInbox my private words"), "document \"Mail\"\ntext \"Inbox\"\nedit \"Message\"");
    assert_eq!(pc::only_labels("Window:  ()\ndocument \"PowerShell\"\nText in document \"PowerShell\":\nBuild succeeded in 12 s\n(cut off here)"), "document \"PowerShell\"\nBuild succeeded in 12 s");
    assert_eq!(pc::only_labels("Window:  ()\nThis window does not describe what is in it"), "");
    assert_eq!(pc::only_labels("Window:  ()\nbutton \"A\"\n(cut off here)"), "button \"A\"");
}
