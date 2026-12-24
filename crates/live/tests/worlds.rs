//! The pretend desktops driven by a scripted brain: a real Core, no model.
use std::sync::Arc;

use dive_live::co::Desk;
use dive_live::pretend::Pretend;
use dive_live::session::{Scene, Setting};
use dive_types::{Brain, Check, Result};
use parking_lot::Mutex;

/// Answers every question of the main conversation with the same action lines, the last look at the result with "done", and everything else with "no".
struct Scripted {
    kind: String,
    lines: Vec<String>,
    left: Mutex<Vec<String>>,
}
impl Brain for Scripted {
    fn kind(&self) -> &str { &self.kind }
    fn label(&self) -> String { "scripted".into() }
    fn model(&self) -> String { String::new() }
    fn needs_end(&self) -> bool { false }
    fn alive(&self) -> bool { true }
    fn turns(&self) -> usize { 0 }
    fn used(&self) -> f64 { 0.0 }
    fn warm(&self, _: f64) -> bool { true }
    fn ask(&self, text: &str, _: &[String], _: bool, _: Check) -> Result {
        *self.left.lock() = if !text.contains("already went out") { self.lines.iter().rev().cloned().collect() } else { vec!["{\"a\":\"done\"}\n".into()] };
        Ok(())
    }
    fn next(&self, _: Check) -> Result<Option<String>> { Ok(self.left.lock().pop()) }
    fn cancel(&self) -> Result { Ok(()) }
    fn close(&self) {}
}

fn scripted(lines: &'static [&'static str]) -> Setting {
    let mut set = Setting::new("haiku");
    set.brains = Some(Arc::new(move |kind: &str, system: &str, _| {
        let lines = if system.starts_with("You are Dive.") { lines.iter().map(|l| format!("{l}\n")).collect() } else { vec!["no".into()] };
        Ok(Arc::new(Scripted { kind: kind.into(), lines, left: Mutex::default() }) as Arc<dyn Brain>)
    }));
    set
}

fn run(world: Arc<dyn Pretend>, command: &str, lines: &'static [&'static str]) -> String {
    let scene = Scene::new(world, "dive_test_", scripted(lines));
    scene.core.submit(command);
    scene.rest(20.0);
    let result = scene.newest().map_or(String::new(), |h| h["result"].as_str().unwrap_or("").to_string());
    scene.close();
    result
}

#[test]
fn coherence_desktop_opens_and_types() {
    let desk = Desk::new();
    desk.0.lock().open.retain(|a| a != "notepad"); // so that opening it brings a new document
    let result = run(desk.clone(), "open notepad and write the cat sat", &[r#"{"a":"open","app":"notepad"}"#, r#"{"a":"type","text":"the cat sat"}"#, r#"{"a":"done"}"#]);
    assert_eq!(result, "Done");
    let w = desk.0.lock();
    assert_eq!(w.front, "notepad");
    assert_eq!(w.typed(), "the cat sat");
    assert!(w.recipes());
}

#[test]
fn coherence_desktop_clicks_a_field() {
    let desk = Desk::new();
    desk.0.lock().show("form");
    run(desk.clone(), "put Porto in the home city", &[r#"{"a":"click","id":1}"#, r#"{"a":"type","text":"Porto"}"#, r#"{"a":"done"}"#]);
    let w = desk.0.lock();
    assert_eq!(w.field("Home city"), "Porto");
    assert_eq!(w.clicked(), ["Home city"]);
}

#[test]
fn a_risky_step_is_asked_and_answered_no() {
    let desk = Desk::new();
    desk.0.lock().show("form");
    let scene = Scene::new(desk.clone(), "dive_test_", scripted(&[r#"{"a":"click","id":6,"risk":"Deletes the entry"}"#, r#"{"a":"done"}"#]));
    scene.core.submit("delete the entry");
    let asked = scene.rest(20.0);
    scene.close();
    assert_eq!(asked, ["Deletes the entry"]);
    assert!(desk.0.lock().clicked().is_empty());
}

#[test]
fn everyday_desktop_runs_an_action() {
    let desk = dive_live::ev::Desk::new();
    let result = run(desk.clone(), "go to wikipedia", &[r#"{"a":"url","url":"https://wikipedia.org"}"#, r#"{"a":"done"}"#]);
    assert_eq!(result, "Done");
    assert!(desk.lock().urls().contains("wikipedia"));
}

#[test]
fn talking_code_checks() {
    assert!(dive_live::talking::check());
}
