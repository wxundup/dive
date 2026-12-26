//! Draws the setup into pictures, without a window: every step at two sizes, and the ways between them: setup_shots <folder>
use dive_types::{Value, json};
use dive_ui::setup::SIZE;
use dive_ui::stage::Stage;
use std::path::PathBuf;

fn settings(more: Value) -> Value {
    let mut m = json!({"type": "settings", "settings": {"mode": "wake", "wake": [{"say": "Hey Dive", "heard": []}], "talk_key": "right ctrl", "model": "haiku"}, "cloud": false, "claude": false, "keys": ["right ctrl"], "mics": []});
    for (k, v) in more.as_object().into_iter().flatten() { m[k] = v.clone() }
    m
}
fn claude(phase: &str, more: Value) -> Value { json!({"type": "claude", "phase": phase, "more": more}) }
fn loads(what: &str, hint: &str) -> [Value; 2] {
    [json!({"type": "listening", "on": what.is_empty(), "problem": null, "loads": what}), json!({"type": "state", "phase": if what.is_empty() { "idle" } else { "starting" }, "text": what, "hint": hint, "running": false})]
}
fn begins(size: (f32, f32), more: Value) -> Stage {
    let mut s = Stage::new(true, size, 1_797_000_000_000.0);
    s.app.set_open(false);
    s.go(500.0);
    s.send(settings(more));
    s.send(json!({"type": "setup", "on": true}));
    s.app.dot = (size.0 + 200.0, size.1 + 60.0, 9.0);
    s.app.set_open(true);
    s
}
fn main() {
    let to = PathBuf::from(std::env::args().nth(1).expect("a folder"));
    std::fs::create_dir_all(&to).expect("the folder");
    let save = |s: &Stage, name: String, scale: f32| std::fs::write(to.join(name).with_extension("png"), s.picture(scale).png()).expect("a file");
    let film = |s: &mut Stage, name: &str, n: usize| for i in 0..n { save(s, format!("film-{name}-{i:02}"), 0.5); s.go(66.0) };
    let rights = |a: bool, b: bool, c: bool| json!({"allowed": {"microphone": a, "control": b, "screen": c}});
    for (size, tone) in [(SIZE, "large"), ((400.0, 420.0), "small")] {
        let mut s = begins(size, rights(false, false, false));
        loads("Getting the speech models: 8 %", "Dive hears you once they are here. They are 2.3 GB in all.").into_iter().for_each(|m| s.send(m));
        let large = tone == "large";
        if large { film(&mut s, "0-opens", 16) }
        s.go(1200.0);
        save(&s, format!("{tone}-00-hello"), 1.5);
        for (i, what) in ["voice", "pointer", "eye", "check"].iter().enumerate() { s.go(if i == 0 { 1300.0 } else { 1900.0 }); if large { save(&s, format!("{tone}-01-{what}"), 1.0) } }
        s.send(claude("out", json!(false)));
        s.press("Set up Dive");
        if large { film(&mut s, "1-mind", 20) }
        s.go(900.0);
        save(&s, format!("{tone}-02-mind"), 1.5);
        let r = s.named("OpenRouter").expect("the row");
        s.mouse(r.x + 200.0, r.y + 30.0);
        if large { film(&mut s, "2-row", 8) }
        s.go(500.0);
        save(&s, format!("{tone}-03-router"), 1.5);
        s.press("OpenRouter");
        s.go(1200.0);
        save(&s, format!("{tone}-04-key"), 1.5);
        s.press("Back");
        s.go(1200.0);
        s.mouse(r.x + 100.0, r.y - 140.0);
        s.press("Claude");
        s.send(claude("installing", json!(48_300_000)));
        if large { film(&mut s, "3-link", 20) }
        s.go(1200.0);
        save(&s, format!("{tone}-05-installing"), 1.5);
        s.send(claude("signing", Value::Null));
        s.go(1200.0);
        save(&s, format!("{tone}-06-signing"), 1.5);
        s.send(claude("failed", json!("Could not download the installer of Claude Code: the connection dropped.")));
        s.go(1200.0);
        save(&s, format!("{tone}-07-failed"), 1.5);
        s.press("Try again");
        s.send(claude("signing", Value::Null));
        s.go(900.0);
        s.send(claude("ready", Value::Null));
        if large { film(&mut s, "4-ready", 14) }
        s.go(300.0);
        save(&s, format!("{tone}-08-ready"), 1.5);
        s.go(2500.0);
        save(&s, format!("{tone}-09-microphone"), 1.5);
        s.press("Allow");
        s.send(settings(rights(true, false, false)));
        s.go(1000.0);
        save(&s, format!("{tone}-10-heard"), 1.0);
        if large { film(&mut s, "5-control", 12) }
        s.go(1700.0);
        save(&s, format!("{tone}-11-control"), 1.5);
        s.press("Allow");
        s.go(500.0);
        save(&s, format!("{tone}-11-control-asked"), 1.5);
        s.send(settings(rights(true, true, false)));
        s.go(2700.0);
        s.mouse(size.0 * 0.9, 80.0);
        s.go(300.0);
        save(&s, format!("{tone}-12-screen"), 1.5);
        s.press("Allow");
        s.go(500.0);
        save(&s, format!("{tone}-13-restart"), 1.5);
        s.press("Not now");
        if large { film(&mut s, "6-ears", 20) }
        s.go(900.0);
        save(&s, format!("{tone}-14-ears-8"), 1.5);
        loads("Getting the speech models: 57 %", "Dive hears you once they are here. They are 2.3 GB in all.").into_iter().for_each(|m| s.send(m));
        s.go(900.0);
        s.app.mouse_down(size.0 * 0.6, 200.0, 1, Default::default());
        s.go(140.0);
        save(&s, format!("{tone}-15-ears-57"), 1.5);
        loads("No internet for the speech models", "Dive goes on where it was once the internet is back.").into_iter().for_each(|m| s.send(m));
        s.go(1200.0);
        save(&s, format!("{tone}-16-offline"), 1.5);
        loads("", "").into_iter().for_each(|m| s.send(m));
        if large { film(&mut s, "7-ready", 20) }
        s.go(900.0);
        for _ in 0..4 { s.send(json!({"type": "level", "value": 0.7})); s.go(40.0) }
        s.send(json!({"type": "state", "phase": "listening", "text": "open Notepad", "hint": "", "running": false}));
        for _ in 0..4 { s.send(json!({"type": "level", "value": 0.8})); s.go(50.0) }
        save(&s, format!("{tone}-17-ready"), 1.5);
        s.press("Done");
        if large { film(&mut s, "8-closes", 7) }
        let mut s = begins(size, json!({}));
        s.go(1500.0);
        s.press("Skip");
        if large { film(&mut s, "9-over", 16) }
        s.go(900.0);
        save(&s, format!("{tone}-18-over"), 1.0);
    }
}
