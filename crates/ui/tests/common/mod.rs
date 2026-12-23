//! Dive without a window, with made-up settings and tasks.
#![allow(dead_code)]
use dive_types::{Value, json};
use dive_ui::stage::Stage;
use std::sync::Once;

pub const START: f64 = 1.7e9;
/// The fonts lie next to Dive. Where they do not, Segoe is used and the sizes of the page cannot be checked.
pub fn fonts() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        let there = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../dive");
        if std::env::var_os("DIVE_HOME").is_none() && there.join("ui/fonts").is_dir() {
            // on Windows this is safe with other threads around
            unsafe { std::env::set_var("DIVE_HOME", there) }
        }
    });
}
pub fn tasks() -> Value {
    json!([
        {"at": START - 300.0, "command": "Write a shopping list in Notepad", "steps": [{"text": "Open Notepad", "kind": "open", "t": 0.7}], "result": "Done", "status": "done", "secs": 3.1},
        {"at": START - 4000.0, "command": "What does the second email say", "steps": [], "result": "Lunch on Friday.", "status": "done", "secs": 2.2},
        {"at": START - 90000.0, "command": "Compare two lamps", "steps": [], "result": "The small one.", "status": "stopped", "secs": 4.0, "report": {"id": 3}, "job": 7},
    ])
}
pub fn settings(more: Value) -> Value {
    let mut m = json!({"type": "settings", "settings": {"mode": "wake", "wake": [{"say": "Hey Dive", "heard": []}], "talk_key": "right ctrl", "microphone": "Mic A, MME", "idle_mark": true, "model": "glm", "memory": true}, "cloud": true, "claude": true,
        "commands": [{"name": "morning setup", "about": "Opens mail", "inputs": [], "script": false}, {"name": "tidy", "about": "Sorts files", "inputs": ["folder"], "script": true}],
        "keys": ["right ctrl", "f8"], "mics": [["Mic A, MME", "Mic A"], ["Mic B, MME", "Mic B"]], "memory": {"about": ["Likes tea"], "habits": ["Starts with mail"], "recent": []}});
    for (k, v) in more.as_object().into_iter().flatten() {
        if k == "settings" {
            for (k, v) in v.as_object().into_iter().flatten() {
                m["settings"][k] = v.clone();
            }
        } else {
            m[k] = v.clone();
        }
    }
    m
}
pub fn stage_high(high: f32) -> Stage {
    fonts();
    let mut s = Stage::new(true, (760.0, high), START * 1000.0);
    s.send(settings(json!({})));
    s.send(json!({"type": "listening", "on": true, "problem": null}));
    s.send(json!({"type": "history", "tasks": tasks()}));
    st(&mut s, "idle", "", json!({}));
    s.go(1000.0);
    s.calls();
    s
}
pub fn stage() -> Stage {
    stage_high(1100.0)
}
pub fn st(s: &mut Stage, phase: &str, text: &str, more: Value) {
    let mut m = json!({"type": "state", "phase": phase, "text": text, "hint": "", "running": false});
    for (k, v) in more.as_object().into_iter().flatten() {
        m[k] = v.clone();
    }
    s.send(m);
}
/// Its panel, open and with the keyboard.
pub fn opened(s: &mut Stage) {
    s.send(json!({"type": "open"}));
    s.app.activate(true);
    s.go(900.0);
    s.calls();
}
pub fn names(s: &Stage) -> Vec<String> {
    s.nodes(|n, _| (n.run.is_some()).then(|| n.name.clone()))
}
pub fn all_words(s: &Stage) -> String {
    s.app.views.last().map(|v| v.node.words()).unwrap_or_default()
}
