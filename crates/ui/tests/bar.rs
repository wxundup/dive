//! What shows for which message, how large it is, what a click, a key and a screen reader do, and that nothing is drawn at rest.
mod common;
use accesskit::{Action, ActionRequest, NodeId, Role, TreeId};
use common::*;
use dive_types::{Value, json};
use dive_ui::app::{Held, Key, View};
use dive_ui::{reader, stage::Stage};

fn size(s: &Stage) -> (f32, f32) {
    let b = s.app.body();
    (b.w.round(), b.h.round())
}
#[test]
fn as_large_as_the_page_was() {
    // measured in the page of the Python version
    let mut s = stage();
    if !s.paint().has_fonts() {
        return eprintln!("no fonts of Dive here, the sizes were not checked");
    }
    let run = json!({"running": true});
    let step = |s: &mut Stage, text: &str, kind: &str| s.send(json!({"type": "step", "step": {"text": text, "kind": kind, "t": 1.2}}));
    assert_eq!(size(&s), (30.0, 12.0));
    st(&mut s, "listening", "Write a shopping", json!({}));
    s.go(900.0);
    assert_eq!(size(&s), (191.0, 46.0));
    st(&mut s, "working", "Open Notepad", run.clone());
    step(&mut s, "Open Notepad", "open");
    s.go(900.0);
    assert_eq!(size(&s), (168.0, 46.0));
    step(&mut s, "Press ctrl+n", "key");
    st(&mut s, "working", "Press ctrl+n", run.clone());
    s.go(900.0);
    assert_eq!(size(&s), (172.0, 46.0));
    st(&mut s, "asking", "Permanently deletes 14 files", run);
    s.go(900.0);
    assert_eq!(size(&s), (290.0, 94.0));
    st(&mut s, "done", "Done", json!({"hint": "2 steps in 1.1 s"}));
    s.go(900.0);
    assert_eq!(size(&s), (30.0, 12.0), "they saw it happen"); // the page said Done here
    st(&mut s, "error", "Haiku did not answer in time", json!({}));
    s.go(900.0);
    let long = size(&s);
    assert!(long.0 > 200.0 && long.1 >= 46.0, "{long:?}");
    st(&mut s, "idle", "", json!({}));
    s.go(900.0);
    assert_eq!(size(&s), (30.0, 12.0));
}
/// A task ends and the next one can come: nobody is told that something is done, and what Dive says is typed on the screen.
#[test]
fn after_a_task_it_goes_on_listening() {
    let mut s = stage();
    for (phase, text, more) in [("done", "Done", json!({"with": 40.0})), ("say", "Nine hours on Tuesday", json!({"with": 40.0, "written": true}))] {
        st(&mut s, "working", "Open Notepad", json!({"running": true}));
        s.go(600.0);
        st(&mut s, phase, text, more);
        s.go(700.0);
        assert_eq!(all_words(&s), "Listening", "{phase}");
        s.go(9000.0);
        assert_eq!((all_words(&s).as_str(), s.app.waits(), s.app.s.open(s.app.now)), ("", false, true), "only Pip, with its ears up");
        s.go(33000.0);
        assert!(!s.app.s.open(s.app.now), "it needs its name again");
        st(&mut s, "idle", "", json!({}));
        s.go(900.0);
    }
    // the words of a picture stand on the screen, and in the card once they are gone from there
    for (written, words) in [(true, false), (false, true)] {
        st(&mut s, "say", "Nine hours on Tuesday.", json!({"written": written, "card": {"title": "Hours", "text": "Nine hours on Tuesday."}}));
        s.go(900.0);
        assert_eq!((all_words(&s).contains("Hours"), all_words(&s).contains("Nine hours")), (true, words));
    }
}
#[test]
fn which_view() {
    let mut s = stage();
    for (phase, more, view) in [("listening", json!({}), View::Bar), ("asking", json!({}), View::Ask), ("say", json!({"card": {"title": "Hours", "text": "Nine."}}), View::Card), ("say", json!({}), View::Bar), ("research", json!({}), View::Bar), ("error", json!({}), View::Bar), ("idle", json!({}), View::Idle)] {
        st(&mut s, phase, "Hello", more);
        s.go(50.0);
        assert_eq!(s.app.view(), view, "{phase}");
    }
    s.send(json!({"type": "hover", "on": true}));
    s.go(400.0);
    assert_eq!((s.app.view(), all_words(&s).as_str()), (View::Peek, "Say “Hey Dive”"));
    s.send(json!({"type": "listening", "on": false, "problem": null}));
    s.go(50.0);
    assert_eq!(all_words(&s), "Not listening");
    s.send(json!({"type": "listening", "on": false, "problem": null, "asleep": true}));
    s.go(50.0);
    assert_eq!(all_words(&s), "Say “wake up”");
    s.send(json!({"type": "listening", "on": true, "problem": null}));
    s.send(settings(json!({"settings": {"hands_free": true}})));
    s.go(50.0);
    assert_eq!(all_words(&s), "Say “what can I say”");
    s.send(settings(json!({"settings": {"mode": "key", "hands_free": false}})));
    s.go(50.0);
    assert_eq!(all_words(&s), "Hold Right Ctrl and talk");
    // what they cannot see, it does not know
    s.send(json!({"type": "from another version"}));
    s.send(json!({}));
    s.send(json!([1]));
    s.send(json!({"type": "state"}));
    s.send(json!({"type": "history", "tasks": 5}));
    s.send(json!({"type": "jobs", "jobs": [null, 3, {}]}));
    s.send(json!({"type": "settings", "settings": [], "keys": 1, "mics": [[]], "memory": 2}));
    s.go(100.0);
}
#[test]
fn answers_with_the_mouse_and_with_keys() {
    let mut s = stage();
    let ask = |s: &mut Stage| {
        st(s, "asking", "Runs a script", json!({"running": true, "code": "line\n".repeat(60), "hint": "Lists files"}));
        s.go(900.0);
        s.calls();
    };
    ask(&mut s);
    let r = s.named("Allow").unwrap();
    s.click(r.x + 5.0, r.y + 5.0);
    assert_eq!(s.calls(), [("answer", json!(true))]);
    ask(&mut s);
    // pressed there, let go elsewhere: no
    s.app.mouse_down(r.x + 5.0, r.y + 5.0, 1, Held::default());
    s.app.mouse_up(r.x - 60.0, r.y + 5.0);
    assert_eq!(s.calls(), []);
    // Tab goes to the script, to yes, to no, and around
    let mut seen = vec![];
    for _ in 0..5 {
        s.key(Key::Tab, Held::default());
        s.go(20.0);
        let id = s.app.focus;
        seen.push(s.app.find(id).unwrap().0.name.clone());
    }
    assert_eq!(seen, ["Cancel", "The script", "Allow", "Cancel", "The script"], "on from the one that was clicked");
    s.key(Key::Down, Held::default());
    s.go(400.0);
    let id = s.app.focus;
    assert_eq!(s.app.scrolls.get(&id), Some(&40.0), "arrows move the script");
    s.key(Key::Tab, Held { shift: true, ctrl: false });
    s.go(20.0);
    s.key(Key::Space, Held::default());
    assert_eq!(s.calls(), [("answer", json!(false))]);
    // the wheel stops at the end
    let r = s.app.find(id).unwrap().0.r;
    s.app.wheel(r.x + 5.0, r.y + 5.0, 1e6);
    let n = s.app.find(id).unwrap().0;
    assert!((s.app.scrolls[&id] - (n.full - n.r.h)).abs() < 0.6);
}
#[test]
fn other_calls_of_the_bar() {
    let mut s = stage();
    let b = s.app.pip_box();
    let (x, y) = (b.x + b.w / 2.0, b.y + b.h / 2.0);
    s.click(x, y);
    assert_eq!(s.calls(), [("open", Value::Null)]);
    s.go(100.0);
    s.click(x, y);
    assert_eq!(s.calls(), [], "a double click counts once");
    st(&mut s, "research", "Reading page 3", json!({"running": true}));
    s.go(600.0);
    assert!(s.press("Stop the research"));
    assert_eq!(s.calls(), [("stop_research", Value::Null)]);
    s.send(json!({"type": "ink", "on": true}));
    st(&mut s, "idle", "", json!({}));
    s.send(json!({"type": "hover", "on": true}));
    s.go(600.0);
    assert!(s.press("Clear drawing"));
    assert_eq!(s.calls(), [("wipe", Value::Null)]);
    st(&mut s, "say", "", json!({"card": {"title": "Two lamps", "text": "The small one.", "report": {"id": 4}, "job": 9, "files": 2}}));
    s.go(600.0);
    for (name, call) in [("Open the report", ("open_report", json!({"id": 4}))), ("Open the folder", ("open_job", json!(9))), ("Close", ("dismiss", Value::Null))] {
        assert!(s.press(name), "{name}");
        assert_eq!(s.calls(), [call]);
    }
}
#[test]
fn only_the_shape_takes_the_mouse() {
    let mut s = stage();
    let mid = s.app.inner.0 / 2.0;
    assert_eq!(s.app.boxes().len(), 1, "at rest only the character");
    assert!(s.app.at(mid, 30.0).is_some() && s.app.at(mid - 120.0, 60.0).is_none() && s.app.at(mid, 300.0).is_none());
    opened(&mut s);
    let all = s.app.boxes();
    assert_eq!(all.len(), 2);
    let b = s.app.body();
    assert!((all[1].w - b.w).abs() < 1.0 && (all[1].h - b.h).abs() < 1.0);
    // what is cut off below a list does not take a click
    for (r, clip) in s.nodes(|n, clip| n.run.is_some().then_some((n.r, clip))) {
        let (x, y) = (r.x + r.w / 2.0, r.y + r.h / 2.0);
        assert_eq!(s.app.at(x, y).is_some(), clip.has(x, y));
    }
}
#[test]
fn at_rest_nothing_is_drawn() {
    let mut s = stage();
    // it has a life of its own, which gets quieter the longer nothing happens, and does nothing in between
    let was = s.drawn;
    s.go(20_000.0);
    assert!(s.drawn - was < 20 * 25, "{} pictures in 20 s", s.drawn - was);
    s.go(300_000.0);
    let was = s.drawn;
    s.go(300_000.0);
    assert!(s.drawn - was < 300 * 12, "{} pictures in 5 minutes", s.drawn - was);
    s.send(json!({"type": "listening", "on": false, "problem": null}));
    s.go(3000.0);
    let was = s.drawn;
    s.go(60_000.0);
    assert_eq!(s.drawn, was, "asleep it holds still");
    s.send(json!({"type": "listening", "on": true, "problem": null}));
    opened(&mut s);
    s.app.blink = 0.0;
    s.go(1000.0);
    let was = s.drawn;
    s.go(5000.0);
    assert!(s.drawn - was < 5 * 35, "{} pictures in 5 s with the panel open", s.drawn - was);
    // what turns only draws itself
    s.send(json!({"type": "close"}));
    st(&mut s, "listening", "Write", json!({}));
    s.go(2000.0);
    // one of these pictures may have a blink in it, which comes at random
    let least = (0..3).map(|_| {
        s.go(500.0);
        let f = s.app.frame(s.now + 8.0);
        f.damage.w * f.damage.h
    }).fold(f32::MAX, f32::min);
    assert!(least < 6000.0, "{least}");
}
#[test]
fn without_movement() {
    let p = dive_ui::paint::Paint::new(true).unwrap();
    let mut a = dive_ui::app::App::new(p, (760.0, 1100.0), 0.0, 0.0, true);
    a.message(&settings(json!({})));
    a.message(&json!({"type": "listening", "on": true}));
    a.message(&json!({"type": "state", "phase": "idle", "text": ""}));
    a.frame(0.0);
    a.frame(10.0);
    a.message(&json!({"type": "state", "phase": "working", "text": "Open Notepad", "running": true}));
    a.frame(20.0);
    let one = a.p.picture(760, 200, 1.0, |c| a.draw(c)).unwrap().png();
    let f = a.frame(30.0);
    assert!(one == a.p.picture(760, 200, 1.0, |c| a.draw(c)).unwrap().png(), "it is there at once");
    assert!(f.next >= 1000.0, "and then nothing moves: {}", f.next);
}
#[test]
fn a_screen_reader_hears_the_same() {
    let mut s = stage();
    st(&mut s, "asking", "Deletes 14 files", json!({"running": true}));
    s.go(600.0);
    let t = reader::tree(&mut s.app, 1.5);
    let find = |role| t.nodes.iter().filter(|n| n.1.role() == role).collect::<Vec<_>>();
    assert_eq!(find(Role::AlertDialog)[0].1.label(), Some("Deletes 14 files"));
    let yes = find(Role::Button).into_iter().find(|n| n.1.label() == Some("Allow")).unwrap();
    assert!(yes.1.supports_action(Action::Click));
    let (r, b) = (s.named("Allow").unwrap(), yes.1.bounds().unwrap());
    assert!((b.x0 - r.x as f64 * 1.5).abs() < 0.01 && (b.y1 - r.bottom() as f64 * 1.5).abs() < 0.01);
    let id = yes.0;
    reader::act(&mut s.app, ActionRequest { action: Action::Click, target_tree: TreeId::ROOT, target_node: id, data: None });
    assert_eq!(s.calls(), [("answer", json!(true))]);
    // every child that is named is there, and nothing twice
    let check = |s: &mut Stage| {
        let t = reader::tree(&mut s.app, 1.0);
        let mut ids: Vec<NodeId> = t.nodes.iter().map(|n| n.0).collect();
        ids.sort();
        let n = ids.len();
        ids.dedup();
        assert_eq!(ids.len(), n);
        assert!(t.nodes.iter().flat_map(|n| n.1.children()).all(|c| ids.binary_search(c).is_ok()) && ids.binary_search(&t.focus).is_ok());
        t
    };
    check(&mut s);
    st(&mut s, "idle", "", json!({}));
    opened(&mut s);
    s.app.typed("write a list");
    s.go(400.0);
    let t = check(&mut s);
    let field = t.nodes.iter().find(|n| n.0 == t.focus).unwrap();
    assert_eq!((field.1.role(), field.1.label(), field.1.value()), (Role::TextInput, Some("Command"), Some("write a list")));
    s.press("Settings");
    s.go(600.0);
    for name in names(&s) {
        if name.starts_with("OpenRouter") || name.starts_with("Memory") || name.starts_with("Character") {
            s.press(&name);
            s.go(600.0);
            check(&mut s);
        }
    }
}

/// While a task runs, an answer or something else in front of it does not hide that it goes on.
#[test]
fn the_task_stays_in_sight_below_an_answer() {
    let mut s = stage();
    let under = |text: &str| json!({"running": true, "under": {"text": text, "kind": "type"}});
    st(&mut s, "working", "Type “Anna”", json!({"running": true, "kind": "type"}));
    s.go(400.0);
    st(&mut s, "say", "I’m running on Haiku 5.5", under("Type “Anna”"));
    s.go(900.0);
    assert_eq!((s.app.view(), all_words(&s).as_str()), (View::Bar, "I’m running on Haiku 5.5 Type “Anna”"));
    let was = size(&s);
    s.send(json!({"type": "step", "step": {"text": "Type “Lee”", "kind": "type", "t": 2.0}}));
    st(&mut s, "say", "I’m running on Haiku 5.5", under("Type “Lee”"));
    s.go(16.0);
    assert!(s.app.views.last().unwrap().node.kids[0].alpha == 1.0, "the answer stays still");
    s.go(900.0);
    assert_eq!((size(&s), all_words(&s).as_str()), (was, "I’m running on Haiku 5.5 Type “Lee”"));
    st(&mut s, "say", "Here", json!({"running": true, "card": {"title": "Hours", "text": "Nine."}, "under": {"text": "Press tab", "kind": "key"}}));
    s.go(900.0);
    assert!(s.app.view() == View::Card && all_words(&s).ends_with("Press tab"), "{}", all_words(&s));
    st(&mut s, "working", "Press tab", json!({"running": true, "kind": "key"}));
    s.go(900.0);
    assert!(!all_words(&s).contains("Haiku"));
}
