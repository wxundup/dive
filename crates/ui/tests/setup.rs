//! The setup: a few clicks, nothing asked that is there already, and every way out of it.
mod common;
use common::*;
use dive_types::{MIC_BLOCKED, Value, json};
use dive_ui::app::{Held, Key};
use dive_ui::setup::{At, SIZE, Who};
use dive_ui::stage::Stage;

fn settings(s: &mut Stage, more: Value) {
    let mut m = json!({"type": "settings", "settings": {"mode": "wake", "wake": [{"say": "Hey Dive", "heard": []}]}, "cloud": false, "claude": false, "keys": ["f8"], "mics": []});
    for (k, v) in more.as_object().into_iter().flatten() { m[k] = v.clone() }
    s.send(m);
}
fn begins(more: Value) -> Stage {
    let mut s = Stage::new(true, SIZE, 1_797_000_000_000.0);
    s.app.set_open(false);
    s.go(500.0);
    settings(&mut s, more);
    s.send(json!({"type": "setup", "on": true}));
    s.send(json!({"type": "state", "phase": "idle", "text": "", "running": false}));
    s.app.set_open(true);
    s.go(1200.0);
    assert!(s.calls().iter().any(|c| c.0 == "claude_check"));
    s
}
fn claude(s: &mut Stage, phase: &str, more: Value) { s.send(json!({"type": "claude", "phase": phase, "more": more})); }
fn at(s: &Stage) -> Option<At> { s.app.setup.as_ref().map(|s| s.at) }
fn words(s: &Stage) -> String { s.app.root.as_ref().unwrap().words() }
fn press(s: &mut Stage, name: &str) {
    assert!(s.press(name), "{name} in {:?}", names(s));
    s.go(1200.0);
}

#[test]
fn a_new_pc_takes_three_clicks_and_claude_code_is_installed_on_the_way() {
    let mut s = begins(json!({}));
    claude(&mut s, "out", json!(false));
    press(&mut s, "Set up Dive");
    assert_eq!(at(&s), Some(At::Mind));
    assert!(words(&s).contains("Dive installs Claude Code"));
    s.calls();
    press(&mut s, "Claude");
    assert_eq!(s.calls(), [("claude_connect", Value::Null)]);
    claude(&mut s, "installing", json!(48_300_000));
    s.go(300.0);
    assert!(words(&s).contains("48 MB so far"), "{}", words(&s));
    claude(&mut s, "signing", Value::Null);
    s.go(300.0);
    assert!(words(&s).contains("Sign in to Claude in your browser"));
    claude(&mut s, "ready", Value::Null);
    s.go(300.0);
    assert!(words(&s).contains("Claude is connected"));
    s.go(2500.0);
    assert_eq!(at(&s), Some(At::Ready), "it goes on by itself");
    assert!(words(&s).contains("Say “Hey Dive, open"));
    s.calls();
    assert!(s.press("Done"));
    assert_eq!(s.calls(), [("set_up", Value::Null), ("panel", json!(false))]);
    s.go(700.0);
    s.app.set_open(true);
    s.go(700.0);
    assert!(s.app.setup.is_none() && names(&s).contains(&"History".into()), "it does not come again");
}
#[test]
fn what_is_there_is_not_asked_for() {
    let mut s = begins(json!({"claude": true, "allowed": {"microphone": true, "control": true, "screen": true}}));
    claude(&mut s, "ready", Value::Null);
    press(&mut s, "Set up Dive");
    assert_eq!(at(&s), Some(At::Link(Who::Claude)), "it says that Claude is there");
    s.go(1800.0);
    assert_eq!(at(&s), Some(At::Ready));
    // with a key, or ChatGPT, nobody has to think about that
    let mut s = begins(json!({"cloud": true}));
    claude(&mut s, "out", json!(false));
    press(&mut s, "Set up Dive");
    assert_eq!(at(&s), Some(At::Ready));
}
#[test]
fn a_mac_is_asked_for_its_three_rights_one_after_the_other() {
    let rights = |a: bool, b: bool, c: bool| json!({"cloud": true, "allowed": {"microphone": a, "control": b, "screen": c}});
    let mut s = begins(rights(false, false, false));
    press(&mut s, "Set up Dive");
    assert_eq!(at(&s), Some(At::Allow("microphone")));
    s.calls();
    press(&mut s, "Allow");
    assert_eq!(s.calls(), [("allow", json!("microphone"))]);
    settings(&mut s, rights(true, false, false));
    s.go(200.0);
    assert!(words(&s).contains("Dive can hear you"));
    s.go(2500.0);
    assert_eq!(at(&s), Some(At::Allow("control")));
    press(&mut s, "Not now");
    assert_eq!(at(&s), Some(At::Allow("screen")));
    press(&mut s, "Allow");
    s.calls();
    assert_eq!(words(&s).contains("remove it there with the minus button"), cfg!(target_os = "macos"), "a switch that is on and does not count");
    press(&mut s, "Restart Dive");
    assert_eq!(s.calls(), [("restart", Value::Null)]);
    press(&mut s, "Not now");
    assert_eq!(at(&s), Some(At::Ready), "nobody has to");
}
#[test]
fn windows_only_asks_for_a_microphone_that_is_blocked() {
    let mut s = begins(json!({"cloud": true}));
    s.send(json!({"type": "listening", "on": false, "problem": MIC_BLOCKED}));
    press(&mut s, "Set up Dive");
    assert_eq!(at(&s), Some(At::Allow("microphone")));
    s.send(json!({"type": "listening", "on": true, "problem": null}));
    s.go(2600.0);
    assert_eq!(at(&s), Some(At::Ready));
}
#[test]
fn the_speech_models_fill_the_window_and_nobody_has_to_wait() {
    let loads = |s: &mut Stage, what: &str| {
        s.send(json!({"type": "listening", "on": what.is_empty(), "problem": null, "loads": what}));
        s.send(json!({"type": "state", "phase": "starting", "text": what, "hint": "Dive hears you once they are here.", "running": false}));
        s.go(900.0);
    };
    let mut s = begins(json!({"cloud": true}));
    loads(&mut s, "Getting the speech models: 57 %");
    press(&mut s, "Set up Dive");
    assert_eq!(at(&s), Some(At::Ears));
    let shot = s.picture(1.0);
    let (w, h) = (SIZE.0 as u32, SIZE.1 as u32);
    let orange = |y: u32| { let c = shot.at(w - 8, y); c[1] < 0x70 && c[0].max(c[2]) > 0xf0 };
    assert!(!orange(h * 38 / 100) && orange(h * 48 / 100), "57 % of it is full");
    loads(&mut s, "The connection dropped");
    assert!(words(&s).contains("57 %"), "it stays where it was: {}", words(&s));
    loads(&mut s, "");
    s.go(900.0);
    assert_eq!(at(&s), Some(At::Ready), "it goes on once they are here");
    let mut s = begins(json!({"cloud": true}));
    loads(&mut s, "Getting the speech models: 3 %");
    press(&mut s, "Set up Dive");
    press(&mut s, "Type until then");
    assert!(s.app.open && s.app.setup.is_none() && s.calls().contains(&("set_up", Value::Null)));
    s.app.typed("open notepad");
    s.key(Key::Enter, Held::default());
    assert!(s.calls().contains(&("run", json!("open notepad"))), "the line has the keyboard at once");
}
#[test]
fn what_goes_wrong_is_said_and_can_be_tried_again() {
    let mut s = begins(json!({}));
    claude(&mut s, "out", json!(false));
    press(&mut s, "Set up Dive");
    press(&mut s, "Claude");
    claude(&mut s, "failed", json!("The connection dropped."));
    s.go(500.0);
    assert!(words(&s).contains("The connection dropped."));
    s.calls();
    press(&mut s, "Try again");
    assert_eq!(s.calls(), [("claude_connect", Value::Null)]);
    claude(&mut s, "signing", Value::Null);
    s.go(300.0);
    press(&mut s, "Open the page again");
    press(&mut s, "Back");
    assert_eq!(s.calls(), [("claude_page", Value::Null), ("claude_cancel", Value::Null)]);
    assert_eq!(at(&s), Some(At::Mind));
    press(&mut s, "ChatGPT");
    assert_eq!(s.calls(), [("sign_in", Value::Null)]);
    settings(&mut s, json!({"chatgpt": {"on": false, "busy": true}}));
    s.go(300.0);
    press(&mut s, "Back");
    assert_eq!(s.calls(), [("cancel_sign_in", Value::Null)]);
    settings(&mut s, json!({}));
    press(&mut s, "OpenRouter");
    s.app.typed("sk-or-made-up");
    s.key(Key::Enter, Held::default());
    assert_eq!(s.calls(), [("save_key", json!("sk-or-made-up"))]);
    settings(&mut s, json!({"notes": {"openrouter": "OpenRouter does not know this key"}}));
    s.go(500.0);
    assert!(words(&s).contains("OpenRouter does not know this key"));
    settings(&mut s, json!({"cloud": true}));
    s.go(3800.0);
    assert_eq!(at(&s), Some(At::Ready));
}
#[test]
fn the_keyboard_alone_is_enough() {
    let mut s = begins(json!({}));
    claude(&mut s, "out", json!(true));
    s.key(Key::Enter, Held::default());
    s.go(1200.0);
    assert_eq!(at(&s), Some(At::Mind));
    s.key(Key::Down, Held::default());
    s.go(600.0);
    s.calls();
    s.key(Key::Enter, Held::default());
    assert_eq!(s.calls(), [("sign_in", Value::Null)], "the second row");
    s.go(1200.0);
    s.key(Key::Esc, Held::default());
    s.go(700.0);
    assert!(!s.app.open);
    s.app.set_open(true);
    s.go(700.0);
    assert!(s.app.setup.is_some(), "closed is not done");
    press(&mut s, "Skip");
    assert!(s.app.setup.is_none() && s.calls().contains(&("set_up", Value::Null)));
}
#[test]
fn a_first_command_ends_it_and_a_question_goes_first() {
    let mut s = begins(json!({"cloud": true}));
    s.send(json!({"type": "state", "phase": "asking", "text": "Run this script?", "code": "print(1)", "running": false}));
    s.go(500.0);
    assert!(names(&s).contains(&"Allow".into()) && words(&s).contains("Run this script?"));
    s.send(json!({"type": "state", "phase": "idle", "text": "", "running": false}));
    s.go(500.0);
    press(&mut s, "Set up Dive");
    s.calls();
    s.send(json!({"type": "state", "phase": "working", "text": "Open Notepad", "running": true}));
    assert_eq!(s.calls(), [("set_up", Value::Null)]);
}
#[test]
fn everything_fits_at_every_size_and_stands_still_for_who_wants_that() {
    for size in [(400.0, 420.0), SIZE, (1100.0, 760.0)] {
        for calm in [false, true] {
            let mut s = begins(json!({"allowed": {"microphone": false, "control": false, "screen": false}}));
            (s.app.inner, s.app.calm) = (size, calm);
            s.app.change();
            s.go(100.0);
            claude(&mut s, "out", json!(false));
            let mut seen = vec![];
            for name in ["", "Set up Dive", "Decide later", "Not now", "Not now", "Not now"] {
                if !name.is_empty() { press(&mut s, name) }
                seen.push(at(&s).unwrap());
                for (n, r) in s.nodes(|n, _| n.run.is_some().then(|| (n.name.clone(), n.r))) {
                    assert!(r.x >= 0.0 && r.y >= 0.0 && r.right() <= size.0 && r.bottom() <= size.1, "{n} at {size:?} in {:?}: {r:?}", seen.last());
                }
            }
            assert_eq!(seen.len(), 6);
            assert_eq!(seen.last(), Some(&At::Ready));
            if calm {
                s.go(1000.0);
                let (before, a) = (s.drawn, s.picture(0.5).straight());
                s.go(3000.0);
                assert_eq!(s.drawn, before, "nothing is drawn again");
                assert_eq!(a, s.picture(0.5).straight());
            }
        }
    }
}
#[test]
fn a_screen_that_only_waits_costs_few_pictures() {
    let rate = |s: &mut Stage| { s.go(3000.0); let was = s.drawn; s.go(4000.0); (s.drawn - was) as f64 / 4.0 };
    let mut s = begins(json!({"allowed": {"microphone": false, "control": true, "screen": true}}));
    let hello = rate(&mut s);
    claude(&mut s, "ready", Value::Null);
    press(&mut s, "Set up Dive");
    s.go(1800.0);
    assert_eq!(at(&s), Some(At::Allow("microphone")));
    let asks = rate(&mut s);
    press(&mut s, "Not now");
    assert_eq!(at(&s), Some(At::Ready));
    let ready = rate(&mut s);
    println!("pictures a second: hello {hello}, a question {asks}, ready {ready}");
    assert!(asks < 40.0 && ready < 40.0, "a question {asks}, ready {ready}");
}
