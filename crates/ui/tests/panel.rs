//! What is in the window: every row and button does what it says, text is written with keys, and all of it can be reached when the window is small.
mod common;
use common::*;
use dive_types::{MAC, Value, json};
use dive_ui::app::{Held, Key};
use dive_ui::stage::Stage;

const CTRL: Held = Held { shift: false, ctrl: true };
fn panel() -> Stage {
    let mut s = stage();
    opened(&mut s);
    s
}
fn in_settings(row: &str) -> Stage {
    let mut s = stage_high(1500.0); // all rows are in sight
    opened(&mut s);
    assert!(s.press("Settings"));
    s.go(600.0);
    open_row(&mut s, row);
    s.calls();
    s
}
fn open_row(s: &mut Stage, row: &str) {
    if !row.is_empty() {
        assert!(s.press(row), "{row} in {:?}", names(s));
        s.go(600.0);
    }
}
fn presses(s: &mut Stage, name: &str) -> Vec<(&'static str, Value)> {
    assert!(s.press(name), "{name} in {:?}", names(s));
    s.go(400.0);
    s.calls()
}
#[test]
fn a_command_is_typed_and_runs() {
    let mut s = panel();
    s.app.typed("open notepad ");
    s.go(300.0);
    assert!(names(&s).contains(&"Do this in the background".to_string()));
    s.key(Key::Enter, Held::default());
    // it closes first, so that the window behind has the keyboard again
    assert_eq!(s.calls(), [("panel", json!(false)), ("run", json!("open notepad"))]);
    assert!(!s.app.open);
    opened(&mut s);
    assert_eq!(s.app.field().unwrap().text, "", "a new window is empty");
    s.app.typed("compare two lamps");
    s.key(Key::Enter, Held { shift: true, ctrl: false });
    assert_eq!(s.calls(), [("background", json!("compare two lamps"))]);
    assert!(s.app.open);
    s.app.typed("   ");
    s.key(Key::Enter, Held::default());
    assert_eq!(s.calls(), []);
    s.key(Key::Esc, Held::default());
    assert_eq!(s.calls(), [("panel", json!(false))]);
}
#[test]
fn a_task_can_be_stopped_here() {
    let mut s = panel();
    st(&mut s, "working", "Open Notepad", json!({"running": true}));
    s.go(300.0);
    assert!(s.app.open, "a task leaves it as it is");
    assert_eq!(presses(&mut s, "Stop"), [("stop", Value::Null)]);
}
/// The question stands above everything else, on both pages, with the script to read when there is one.
#[test]
fn a_question() {
    for page in ["History", "Settings"] {
        let mut s = panel();
        s.press(page);
        st(&mut s, "asking", "Close 3 tabs?", json!({"heard": "close everything", "running": true}));
        s.go(300.0);
        let words = all_words(&s);
        assert!(words.contains("Close 3 tabs?") && words.contains("“close everything”"), "{words}");
        assert_eq!(presses(&mut s, "Allow"), [("answer", json!(true))]);
        assert_eq!(presses(&mut s, "Cancel"), [("answer", json!(false))]);
        st(&mut s, "asking", "Run this script?", json!({"code": "print(1)\n".repeat(90), "running": true}));
        s.go(300.0);
        let all = s.named("Allow").unwrap();
        assert!(all.bottom() < 900.0, "the answers stay in sight below a long script: {all:?}");
        st(&mut s, "working", "Runs it", json!({"running": true}));
        s.go(300.0);
        assert!(s.named("Allow").is_none());
    }
}
/// What macOS keeps from Dive stands above the page until it is allowed. Dive sees the screen only after a new start, so that is offered then.
#[test]
fn what_is_not_allowed_yet() {
    let allowed = |control: bool, screen: bool, microphone: bool| settings(json!({"allowed": {"control": control, "screen": screen, "microphone": microphone}}));
    let offers = |s: &Stage| names(s).into_iter().filter(|n| n.starts_with("Allow") || n == "Restart").collect::<Vec<_>>();
    for page in ["History", "Settings"] {
        let mut s = panel();
        s.press(page);
        s.go(300.0);
        assert!(offers(&s).is_empty(), "Windows says nothing about it");
        s.send(json!({"type": "listening", "on": false, "problem": dive_types::MIC_BLOCKED}));
        s.send(allowed(false, false, false));
        s.go(300.0);
        assert_eq!(offers(&s), ["Allow Accessibility", "Allow Screen Recording", "Allow Microphone"], "the microphone only once");
        assert!(all_words(&s).contains("to work your apps"));
        assert_eq!(presses(&mut s, "Allow Accessibility"), [("allow", json!("control"))]);
        assert_eq!(presses(&mut s, "Allow Microphone"), [("allow", json!("microphone"))]);
        assert_eq!(presses(&mut s, "Allow Screen Recording"), [("allow", json!("screen"))]);
        // macOS may never tell this program that it was allowed
        assert_eq!(offers(&s), ["Allow Accessibility", "Allow Screen Recording", "Restart", "Allow Microphone"]);
        s.send(allowed(true, false, true));
        s.go(300.0);
        assert_eq!(offers(&s), ["Allow Screen Recording", "Restart"]);
        assert_eq!(presses(&mut s, "Restart"), [("restart", Value::Null)]);
        s.send(allowed(true, true, true));
        s.go(300.0);
        assert_eq!(offers(&s), ["Restart"]);
    }
    // allowed since the start: nothing to say
    let mut s = panel();
    s.send(allowed(false, true, true));
    s.send(allowed(true, true, true));
    s.go(300.0);
    assert!(offers(&s).is_empty() && !all_words(&s).contains("Allow Dive"));
}
#[test]
fn the_first_start_leads_to_a_model_and_to_hearing() {
    let mut s = Stage::new(true, (480.0, 640.0), START * 1000.0);
    opened(&mut s);
    assert!(!all_words(&s).contains("Pick a model") && !all_words(&s).contains("Nothing done"), "before the settings have come it does not guess");
    let waits = |s: &mut Stage, what: &str, hint: &str| {
        s.send(json!({"type": "listening", "on": what.is_empty(), "problem": null, "loads": what}));
        st(s, if what.is_empty() { "idle" } else { "starting" }, what, json!({"hint": hint}));
        s.go(300.0);
    };
    s.send(settings(json!({"cloud": false, "claude": false})));
    waits(&mut s, "Getting the speech model: 12 %", "It is 1.1 GB.");
    let words = all_words(&s);
    assert!(words.contains("speech model: 12 %") && words.contains("1.1 GB") && !words.contains("Say “"), "{words}");
    assert!(!names(&s).iter().any(|n| n.ends_with(" listening")), "nothing to switch before it can hear");
    assert_eq!(presses(&mut s, "Get Claude Code"), [("claude_connect", Value::Null)], "it is installed for them");
    s.send(json!({"type": "claude", "phase": "installing", "more": 48_300_000}));
    s.go(600.0);
    assert!(all_words(&s).contains("Installing Claude Code"));
    s.app.set_open(false);
    s.go(600.0);
    s.calls();
    opened(&mut s);
    assert_eq!(presses(&mut s, "Sign in"), [("sign_in", Value::Null)]);
    s.send(settings(json!({"cloud": false, "claude": false, "chatgpt": {"on": false, "busy": true}, "notes": {"chatgpt": "OpenAI did not answer"}})));
    s.go(300.0);
    assert!(all_words(&s).contains("OpenAI did not answer"));
    assert_eq!(presses(&mut s, "Cancel"), [("cancel_sign_in", Value::Null)]);
    // the place for the key is in view and has the keyboard
    presses(&mut s, "Add a key");
    s.go(600.0);
    let field = s.nodes(|n, _| (n.name == "OpenRouter API key").then_some(n.r))[0];
    assert!(field.y > 200.0 && field.bottom() < 640.0, "{field:?}");
    s.app.typed("a-key");
    assert_eq!(s.app.panel.key.text, "a-key");
    s.press("History");
    s.send(settings(json!({"cloud": false})));
    // something was typed meanwhile, and its answer stands there
    st(&mut s, "say", "Done", json!({}));
    s.go(300.0);
    assert!(all_words(&s).contains("speech model: 12 %") && !all_words(&s).contains("Pick a model"));
    waits(&mut s, "", "");
    let words = all_words(&s);
    assert!(words.contains("Nothing done yet. Say “Hey Dive, ") && !words.contains("speech model"), "{words}");
    s.send(settings(json!({"settings": {"mode": "key", "talk_key": "fn"}})));
    s.go(300.0);
    assert!(all_words(&s).contains("Nothing done yet. Hold fn and say “"), "{}", all_words(&s));
}
#[test]
fn a_mac_has_a_close_button() {
    let mut s = panel();
    let r = s.named("Close");
    assert_eq!(r.is_some(), MAC);
    let Some(r) = r else { return };
    assert!(r.x < 30.0 && r.y < 30.0, "{r:?}");
    s.click(r.x + 7.0, r.y + r.h / 2.0);
    assert_eq!(s.calls(), [("panel", json!(false))]);
}
#[test]
fn writing_with_mouse_and_clipboard() {
    let mut s = panel();
    s.app.typed("buy milk and eggs");
    s.go(300.0);
    let r = s.app.find(s.app.focus).unwrap().0.r;
    s.app.mouse_down(r.x + 60.0, r.y + 18.0, 2, Held::default());
    s.app.mouse_up(r.x + 60.0, r.y + 18.0);
    let word = s.app.copied(false).unwrap();
    assert!(["buy", "milk"].contains(&word.as_str()), "{word}");
    assert_eq!(s.app.copied(true).as_deref(), Some(word.as_str()));
    assert!(!s.app.field().unwrap().text.contains(&word));
    s.key(Key::Letter('z'), CTRL);
    assert_eq!(s.app.field().unwrap().text, "buy milk and eggs");
    // dragging from the start to far right takes everything
    s.go(50.0);
    s.app.mouse_down(r.x + 1.0, r.y + 18.0, 1, Held::default());
    s.app.mouse_moved(r.x + 700.0, r.y + 90.0);
    s.app.mouse_up(r.x + 700.0, r.y + 90.0);
    assert_eq!(s.app.copied(false).as_deref(), Some("buy milk and eggs"));
    // a long line slides so that the caret stays in sight
    s.app.typed(&"long words ".repeat(20));
    s.go(50.0);
    assert!(s.app.caret_at.x > r.x && s.app.caret_at.x < r.right());
    s.key(Key::Home, Held::default());
    s.go(50.0);
    assert!((s.app.caret_at.x - r.x).abs() < 20.0);
    // an input method has the keys until it is done
    s.app.composing(Some(("ni".into(), 2)));
    assert!(!s.key(Key::Enter, Held::default()));
    s.app.composing(None);
    s.app.typed("你");
    assert!(s.app.field().unwrap().text.starts_with('你'));
}
#[test]
fn history() {
    let mut s = panel();
    open_row(&mut s, "Compare two lamps");
    assert!(all_words(&s).contains("The small one."));
    assert_eq!(presses(&mut s, "Open the report"), [("open_report", json!({"id": 3}))]);
    opened(&mut s);
    open_row(&mut s, "Write a shopping list");
    assert!(all_words(&s).contains("Open Notepad"));
    assert_eq!(presses(&mut s, "Run again"), [("panel", json!(false)), ("run", json!("Write a shopping list in Notepad"))]);
}
/// It is only shown. Done again from here it would be a command of the user, and their words are a yes.
#[test]
fn a_task_of_a_program_cannot_be_run_again() {
    let mut s = panel();
    let mut all = tasks();
    all.as_array_mut().unwrap().insert(0, json!({"at": START - 100.0, "command": "codex: send the plan to everybody", "steps": [], "result": "Sent to all", "status": "done", "secs": 2.0, "job": 8, "files": ["plan.pdf"], "by": "codex"}));
    s.send(json!({"type": "history", "tasks": all}));
    s.go(300.0);
    for (row, again) in [("codex: send the plan", false), ("Write a shopping list", true)] {
        let r = s.nodes(|n, r| (n.run.is_some() && n.name.starts_with(row)).then_some(r))[0];
        s.mouse(r.x + 60.0, r.y + r.h / 2.0);
        s.go(300.0);
        assert_eq!(names(&s).iter().any(|n| n.starts_with(&format!("Again: {row}"))), again, "{:?}", names(&s));
        open_row(&mut s, row);
        assert_eq!(names(&s).iter().any(|n| n == "Run again"), again, "{row}");
        if !again {
            assert!(all_words(&s).contains("Sent to all"));
            assert_eq!(presses(&mut s, "Open the file"), [("open_job", json!(8))], "what it made can be looked at");
            opened(&mut s);
        }
    }
}
#[test]
fn background_jobs() {
    let mut s = panel();
    s.send(json!({"type": "jobs", "jobs": [{"id": 1, "title": "Find a lamp", "status": "running", "step": "Reading", "began": START - 125.0}, {"id": "b", "title": "Sort mail", "status": "asking"}, {"id": 3, "title": "Old", "status": "done"}]}));
    s.go(300.0);
    let words = all_words(&s);
    assert!(words.contains("2 min") && words.contains("Reading") && !words.contains("Old"), "{words}");
    assert_eq!(presses(&mut s, "Stop: Find a lamp"), [("stop_job", json!(1))]);
    assert_eq!(presses(&mut s, "Waiting for your answer"), [("open_job", json!("b"))]);
    s.send(json!({"type": "jobs", "jobs": (0..6).map(|n| json!({"id": n, "title": format!("Job {n}"), "status": "running", "began": START})).collect::<Vec<_>>()}));
    s.go(300.0);
    let words = all_words(&s);
    assert!((0..6).all(|n| words.contains(&format!("Job {n}"))), "all of them: {words}");
}
#[test]
fn everything_that_goes_on_has_its_own_stop() {
    let mut s = panel();
    s.send(json!({"type": "state", "phase": "working", "text": "Clicking", "running": true, "command": "Fill in the form"}));
    s.send(json!({"type": "jobs", "jobs": [{"id": 1, "title": "Find a lamp", "status": "running", "began": START}, {"id": "w", "title": "When the export is done", "status": "working", "waits": true, "began": START}]}));
    s.go(300.0);
    assert_eq!(presses(&mut s, "Stop: Fill in the form"), [("stop", Value::Null)]);
    assert_eq!(presses(&mut s, "Stop: When the export is done"), [("stop_job", json!("w"))]);
    assert_eq!(presses(&mut s, "Stop all 3"), [("stop_all", Value::Null)]);
    // one alone needs no button for all of them
    s.send(json!({"type": "state", "phase": "idle", "text": "", "running": false, "command": ""}));
    s.send(json!({"type": "jobs", "jobs": [{"id": 1, "title": "Find a lamp", "status": "running", "began": START}]}));
    s.go(300.0);
    assert!(!names(&s).iter().any(|n| n.starts_with("Stop all")));
}
#[test]
fn choices() {
    for (row, pick, set) in [("Listen ", "To any command", json!({"mode": "open"})), ("Talk key", "F8", json!({"talk_key": "f8"})), ("Microphone", "Mic B", json!({"microphone": "Mic B, MME"})), ("Microphone", if MAC { "System default" } else { "Windows default" }, json!({"microphone": null})), ("Decisions", "Off", json!({"decider": "off"})), ("When I pause", "Give me more time", json!({"patience": "more"}))] {
        let mut s = in_settings(row);
        assert_eq!(presses(&mut s, pick), [("set", set)], "{row}");
        assert!(!names(&s).contains(&pick.to_string()), "it folds away");
    }
    let mut s = in_settings("");
    assert_eq!(presses(&mut s, "Fast mode"), [("set", json!({"fast": true}))]);
    assert_eq!(presses(&mut s, "Hands-free"), [("set", json!({"hands_free": true}))]);
    assert!(!all_words(&s).contains("what can I say"));
    s.send(settings(json!({"settings": {"hands_free": true}})));
    s.go(100.0);
    assert!(all_words(&s).contains("Say “what can I say”"));
    assert_eq!(presses(&mut s, "Hands-free"), [("set", json!({"hands_free": false}))]);
    assert_eq!(presses(&mut s, "Stop listening"), [("listen", json!(false))]);
    // one that is not plugged in is still named
    s.send(settings(json!({"settings": {"microphone": "Gone, MME"}})));
    s.go(100.0);
    assert!(all_words(&s).contains("Gone, MME (not connected)"));
}
#[test]
fn accounts_and_the_key() {
    let mut s = in_settings("ChatGPT");
    assert_eq!(presses(&mut s, "Continue with ChatGPT"), [("sign_in", Value::Null)]);
    s.send(settings(json!({"chatgpt": {"on": false, "busy": true}})));
    s.go(100.0);
    assert_eq!(presses(&mut s, "Cancel"), [("cancel_sign_in", Value::Null)]);
    s.send(settings(json!({"chatgpt": {"on": true, "email": "someone@example.com", "models": [["a", "A"], ["b", "B"]], "model": "a"}})));
    s.go(100.0);
    assert_eq!(presses(&mut s, "Manage usage"), [("browse", json!("usage"))]);
    assert_eq!(presses(&mut s, "Sign out"), [("sign_out", Value::Null)]);

    let mut s = in_settings("OpenRouter");
    assert_eq!(presses(&mut s, "Get a key"), [("browse", json!("key"))]);
    assert_eq!(presses(&mut s, "Remove the key"), [("remove_key", Value::Null)]);
    let r = s.nodes(|n, _| (n.name == "OpenRouter API key").then_some(n.r))[0];
    s.click(r.x + 30.0, r.y + 18.0);
    s.app.typed(" made-up-key ");
    s.go(50.0);
    s.app.field().unwrap().all();
    assert_eq!(s.app.copied(false), None, "a key cannot be copied out");
    assert!(!all_words(&s).contains("made-up"));
    let t = dive_ui::reader::tree(&mut s.app, 1.0);
    assert!(!format!("{t:?}").contains("made-up"), "and no screen reader says it");
    s.key(Key::Enter, Held::default());
    s.key(Key::Enter, Held::default());
    assert_eq!(s.calls(), [("save_key", json!("made-up-key"))], "sent once");
    s.send(settings(json!({"notes": {"openrouter": "That key was refused"}})));
    s.go(50.0);
    assert!(all_words(&s).contains("That key was refused"));
    assert_eq!(s.app.panel.key.text, " made-up-key ");
    s.send(settings(json!({})));
    assert_eq!(s.app.panel.key.text, "", "gone once it is saved");
}
/// What a row at the foot of the window holds comes into sight when it opens.
#[test]
fn a_row_that_opens_is_seen() {
    let mut s = stage_high(640.0);
    opened(&mut s);
    assert!(s.press("Settings"));
    s.go(600.0);
    open_row(&mut s, "Model");
    open_row(&mut s, "Your own model");
    s.go(600.0);
    let (r, clip) = s.nodes(|n, clip| (n.name == "Address of your server").then_some((n.r, clip)))[0];
    assert!(r.y >= clip.y && r.bottom() <= clip.bottom(), "{r:?} in {clip:?}");
}
/// A model of their own: found or asked for by its address, with a key when the server wants one.
#[test]
fn a_model_of_their_own() {
    let mut s = in_settings("Your own model");
    assert_eq!(presses(&mut s, &dive_types::here("Look on this PC")), [("find_own", json!(""))]);
    let r = s.nodes(|n, _| (n.name == "Address of your server").then_some(n.r))[0];
    s.click(r.x + 30.0, r.y + 18.0);
    s.app.typed("localhost:1234");
    s.key(Key::Enter, Held::default());
    assert_eq!(s.calls(), [("find_own", json!("localhost:1234"))]);
    s.send(settings(json!({"own": {"url": "http://localhost:1234/v1", "models": [], "locked": true}, "notes": {"own": "That server wants a key, or another one"}})));
    s.go(100.0);
    assert!(all_words(&s).contains("wants a key"));
    let r = s.nodes(|n, _| (n.name == "Key of your server").then_some(n.r))[0];
    s.click(r.x + 30.0, r.y + 18.0);
    s.app.typed("made-up-key");
    s.go(50.0);
    assert!(!all_words(&s).contains("made-up"));
    s.key(Key::Enter, Held::default());
    assert_eq!(s.calls(), [("own_key", json!("made-up-key"))]);
    s.send(settings(json!({"own": {"url": "http://localhost:1234/v1", "models": ["small-model", "large-model"]}})));
    s.go(100.0);
    assert_eq!(presses(&mut s, "large-model"), [("pick_own", json!("large-model"))]);
    s.send(settings(json!({"own": {"url": "http://localhost:1234/v1", "models": ["small-model"]}, "settings": {"model": "own", "own": {"url": "http://localhost:1234/v1", "model": "small-model", "sees": true}}})));
    s.go(100.0);
    assert_eq!(presses(&mut s, "Stop using it"), [("drop_own", Value::Null)]);
}
#[test]
fn wake_phrases() {
    let mut s = in_settings("Wake phrase");
    let two = settings(json!({"settings": {"wake": [{"say": "Hey Dive", "heard": ["hey five"]}, {"say": "Computer", "heard": []}]}}));
    let r = s.nodes(|n, _| (n.name == "New wake phrase").then_some(n.r))[0];
    s.click(r.x + 30.0, r.y + 18.0);
    s.app.typed("Computer");
    s.key(Key::Enter, Held::default());
    assert_eq!(s.calls(), [("new_wake", json!("Computer"))]);
    s.send(two.clone());
    s.go(100.0);
    assert_eq!(s.app.panel.phrase.text, "");
    assert!(all_words(&s).contains("Also hears “hey five”"));
    assert_eq!(presses(&mut s, "Remove Computer"), [("drop_wake", json!("Computer"))]);
    assert_eq!(presses(&mut s, "Teach Dive how you say Computer"), [("teach", json!("Computer"))]);
    for (heard, says) in [(vec![], "Say it 3 times"), (vec!["compute"], "Heard “compute”. Say it 2 more times"), (vec!["compute", "computa"], "Heard “computa”. Say it once more")] {
        s.send(json!({"type": "teach", "say": "Computer", "heard": heard, "of": 3}));
        s.go(100.0);
        assert!(all_words(&s).contains(says), "{}", all_words(&s));
    }
    // leaving the settings ends it
    s.key(Key::Esc, Held::default());
    assert_eq!(s.calls(), [("end_teaching", Value::Null), ("panel", json!(false))]);
}
#[test]
fn memory_and_commands() {
    let mut s = in_settings("Memory");
    assert_eq!(presses(&mut s, "Forget: Likes tea"), [("forget_fact", json!("Likes tea"))]);
    presses(&mut s, "Habits");
    assert!(all_words(&s).contains("Starts with mail"));
    assert_eq!(presses(&mut s, "Forget everything"), [], "it asks once more");
    assert_eq!(presses(&mut s, "Click again to forget everything"), [("forget_all", Value::Null)]);
    presses(&mut s, "Forget everything");
    s.go(3500.0);
    assert!(names(&s).contains(&"Forget everything".to_string()), "too late");
    assert_eq!(presses(&mut s, "Remember things about me"), [("set", json!({"memory": false}))]);

    let mut s = in_settings("Saved commands");
    assert_eq!(presses(&mut s, "Delete tidy"), [("forget", json!("tidy"))]);
    assert_eq!(presses(&mut s, "tidy"), [], "it needs more than its name");
    assert_eq!(presses(&mut s, "morning setup"), [("end_teaching", Value::Null), ("panel", json!(false)), ("run", json!("morning setup"))]);

    let mut s = in_settings("Clear history");
    assert_eq!(presses(&mut s, "Click again to clear"), [("clear", Value::Null)]);
}
/// The part that scrolls.
fn body(s: &Stage) -> dive_ui::paint::Rect {
    s.app.find(dive_ui::app::BODY).expect("the page").0.r
}
#[test]
fn fits_in_every_window() {
    for high in [420.0, 520.0, 720.0, 1100.0] {
        let mut s = stage_high(high);
        s.send(json!({"type": "limits", "windows": {"five_hour": {"utilization": 0.03, "resetsAt": START + 7000.0}, "seven_day": {"utilization": 0.63, "resetsAt": START + 180000.0}}}));
        opened(&mut s);
        s.press("Settings");
        s.go(700.0);
        let rows: Vec<String> = s.nodes(|n, _| n.expanded.is_some().then(|| n.name.clone()));
        assert!(rows.len() > 8);
        for row in rows {
            open_row(&mut s, &row);
            s.go(300.0);
            let b = body(&s);
            assert!(b.bottom() <= high, "{row} at {high}: {b:?}");
            // everything in the open row can be reached
            let first = s.app.focus;
            for _ in 0..80 {
                s.key(Key::Tab, Held::default());
                s.go(160.0);
                let id = s.app.focus;
                if let Some((n, clip)) = s.app.find(id) {
                    let seen = n.r.both(&clip);
                    assert!(seen.h > n.r.h - 1.5, "{} at {high} in {row}: {:?} {clip:?}", n.name, n.r);
                }
                if id == first {
                    break;
                }
            }
            open_row(&mut s, &row);
        }
    }
}
#[test]
fn keys_go_everywhere() {
    let mut s = panel();
    let all = s.app.stops();
    let mut seen = vec![s.app.focus];
    for _ in 1..all.len() {
        s.key(Key::Tab, Held::default());
        s.go(10.0);
        seen.push(s.app.focus);
    }
    seen.sort();
    let mut all2 = all.clone();
    all2.sort();
    assert_eq!(seen, all2, "each once");
    // arrows stop at the end, Enter opens the row that has the ring
    for _ in 0..30 {
        s.key(Key::Down, Held::default());
        s.go(10.0);
    }
    assert_eq!(s.app.focus, *all.last().unwrap());
    s.key(Key::Enter, Held::default());
    s.go(400.0);
    assert!(all_words(&s).contains("The small one."));
    assert!(s.app.focus_seen);
}

/// The dot becomes the window and the window the dot, also when that is turned around half way.
#[test]
fn it_grows_out_of_the_dot_and_goes_back() {
    let mut s = stage();
    s.app.dot = (590.0, 1070.0, 8.0);
    s.app.set_open(false);
    s.go(500.0);
    assert!(s.app.gone());
    let (r, round) = s.app.shape();
    assert_eq!((r.x, r.y, r.w, r.h, round), (582.0, 1062.0, 16.0, 16.0, 8.0));
    s.app.set_open(true);
    s.go(100.0);
    let half = s.app.shape().0;
    assert!(half.w > 100.0 && half.w < 600.0 && half.x > 0.0, "{half:?}");
    s.app.set_open(false);
    let turned = s.app.shape().0;
    assert!((turned.w - half.w).abs() < 1.0, "it turns around where it is");
    s.go(500.0);
    assert!(s.app.gone());
    opened(&mut s);
    assert_eq!(s.app.shape().0, s.app.everything());
    // the small circle
    let c = s.named("Back to the dot").unwrap();
    assert!(c.x > 540.0 && c.y < 30.0, "{c:?}");
    s.click(c.x + c.w / 2.0, c.y + c.h / 2.0);
    assert_eq!(s.calls(), [("panel", json!(false))]);
    s.go(500.0);
    assert!(s.app.gone());
    // with no movement wanted it is there and away at once
    s.app.calm = true;
    s.app.set_open(true);
    assert_eq!(s.app.unfolded(), 1.0);
    s.app.begins(25.0); // as the real window does after its first picture
    assert_eq!(s.app.unfolded(), 1.0, "it is there and stays there");
    s.app.set_open(false);
    assert!(s.app.gone());
}
#[test]
fn another_model_is_one_click_away() {
    let mut s = panel();
    assert!(s.press("Model: "), "{:?}", names(&s));
    s.go(600.0);
    assert!(s.app.page == dive_ui::app::Page::Settings && names(&s).iter().any(|n| n.starts_with("Claude Opus")), "{:?}", names(&s));
}
/// The row of the updates says how far that is, and offers what can be done then. A Dive that was not installed has none.
#[test]
fn new_versions() {
    let update = |phase: &str, more: &str, alone: bool| json!({"type": "update", "phase": phase, "now": "1.0.0", "version": "1.0.1", "more": more, "alone": alone});
    let mut s = in_settings("");
    assert!(!all_words(&s).contains("Updates"));
    s.send(update("fine", "", true));
    s.go(300.0);
    open_row(&mut s, "Updates 1.0.0");
    assert_eq!(presses(&mut s, "Look for a new version"), [("look_for_new", Value::Null)]);
    assert_eq!(presses(&mut s, "Update by itself"), [("set", json!({"updates": false}))]);
    for (phase, more, says) in [("looks", "", "Looking"), ("gets", "40", "Getting 1.0.1: 40 %"), ("puts", "", "Installing 1.0.1"), ("failed", "The disk is full", "The disk is full")] {
        s.send(update(phase, more, true));
        s.go(300.0);
        assert!(all_words(&s).contains(says), "{phase}: {}", all_words(&s));
        assert!(!names(&s).contains(&"Restart and update".to_string()));
    }
    s.send(update("ready", "", true));
    s.go(300.0);
    assert_eq!(presses(&mut s, "Restart and update"), [("become_new", Value::Null)]);
    // where it does not go by itself, the first page says that one waits
    for alone in [true, false] {
        let mut s = panel();
        s.send(update("ready", "", alone));
        s.go(300.0);
        assert_eq!(all_words(&s).contains("Dive 1.0.1 is ready"), !alone);
        if !alone { assert_eq!(presses(&mut s, "Update"), [("become_new", Value::Null)]) }
    }
}
/// Where a button opens something, Windows does not ask for a click but for that.
#[test]
fn a_screen_reader_opens_a_row() {
    use accesskit::{Action, ActionRequest, TreeId};
    let mut s = stage();
    opened(&mut s);
    s.press("Settings");
    s.go(600.0);
    let row = |s: &dive_ui::stage::Stage| s.nodes(|n, _| (n.name.starts_with("Listen ") && n.expanded.is_some()).then_some((n.id, n.expanded)))[0];
    for (action, open) in [(Action::Expand, true), (Action::Collapse, false)] {
        let (id, _) = row(&s);
        dive_ui::reader::act(&mut s.app, ActionRequest { action, target_tree: TreeId::ROOT, target_node: id.into(), data: None });
        s.go(600.0);
        assert_eq!(row(&s).1, Some(open));
    }
}
