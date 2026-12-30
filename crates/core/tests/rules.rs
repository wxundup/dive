//! Rules that breaking the core on purpose showed to be untested by the talks and by quiet.rs. On the made-up clock.
mod common;
use std::sync::Arc;

use common::{DEFAULTS, START, Stage, stage, stage_with};
use dive_core::core::KEY_CODES;
use dive_core::{Clock, quiet};
use dive_types::{Value, json};
use parking_lot::Mutex;

/// The names Dive listens to are shared by the whole program, so one core at a time.
static ONE: Mutex<()> = Mutex::new(());
fn with(talk: Value, f: impl FnOnce(&Stage)) {
    let _one = ONE.lock();
    let s = stage(&DEFAULTS, &talk, Arc::new(Value::Null));
    s.w.clock.sleep(0.5);
    f(&s);
    s.close();
}
fn wait(s: &Stage, secs: f64) {
    s.w.clock.sleep(secs)
}
/// Every state sent so far, as (seconds since the start, the state).
fn states(s: &Stage, phase: &str) -> Vec<(f64, Value)> {
    s.w.log.lock().iter().filter(|e| e[1] == "send" && e[2]["type"] == "state" && e[2]["phase"] == phase).map(|e| (e[0].as_f64().unwrap(), e[2].clone())).collect()
}
fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 0.02
}

#[test]
fn one_question_at_a_time() {
    let ask = |what: &str| json!([["ask", 0.1, what, ""]]);
    with(json!({"jobs": [ask("Delete two files"), ask("Buy a stamp")], "plan": [["ask", "send the letter", ""], ["end", "Sent"]]}), |s| {
        s.core.submit("sort my notes by topic in the background");
        s.core.submit("find three cheap printers in the background");
        wait(s, 1.0);
        let about = || s.core.get(|s| s.about.0.clone());
        assert!(about().starts_with("Delete two files"), "{}", about());
        s.core.answer(true);
        wait(s, 0.2);
        assert!(about().starts_with("Buy a stamp") && s.core.get(|s| s.asking), "the second one waited: {}", about());
        s.core.answer(false);
        wait(s, 0.2);
        let answers: Vec<Value> = s.w.log.lock().iter().filter(|e| e[1] == "work" && e[2] == "answer").map(|e| e[3].clone()).collect();
        assert_eq!(answers, [true, false]);
    });
}
#[test]
fn a_task_holds_still_for_a_moment_when_a_correction_may_be_coming() {
    with(json!({"plan": [["do", 9.0, "Write", "type"], ["end", "Done"]]}), |s| {
        s.core.submit("write a letter");
        wait(s, 0.3);
        s.core.on_partial("no I meant the other one", false);
        let left = s.core.hands.held_until() - s.w.clock.now();
        assert!((2.4..=2.5).contains(&left), "{left}");
    });
}
#[test]
fn a_talk_key_that_does_not_exist_becomes_the_usual_one() {
    for (saved, want) in [("a potato", KEY_CODES[0].0), (KEY_CODES[4].0, KEY_CODES[4].0)] {
        with(json!({"cfg": {"talk_key": saved}}), |s| assert_eq!(s.core.get(|s| s.cfg["talk_key"].clone()), want));
    }
}
#[test]
fn a_long_answer_stays_as_long_as_it_takes_to_read() {
    for (letters, secs) in [(10, 4.0), (100, 7.0), (900, 15.0)] {
        with(json!({"plan": [["end", "a".repeat(letters)]]}), |s| {
            s.core.submit("what is this");
            wait(s, 30.0);
            let (said, idle) = (states(s, "say")[0].0, states(s, "idle").last().unwrap().0);
            assert!(near(idle - said, secs), "{letters}: {}", idle - said);
        });
    }
}
#[test]
fn a_look_older_than_a_second_is_not_used() {
    for (age, seen) in [(0.8, json!("Editor")), (1.3, Value::Null)] {
        with(json!({"front": ["Editor", []]}), |s| {
            let now = s.w.clock.now();
            let view = Arc::new(s.w.view());
            s.core.set(|s| (s.view, s.view_at) = (Some(view), now - age));
            s.core.submit("make it blue");
            wait(s, 0.1);
            let ran = s.w.log.lock().iter().find(|e| e[1] == "agent" && e[2] == "run").cloned().unwrap();
            assert_eq!(ran[4], seen, "{age}");
        });
    }
}
#[test]
fn a_voice_that_goes_on_is_not_cut_short() {
    for (done, need) in [(0.4, None), (0.6, Some(0.2))] {
        with(json!({"ears": true, "done": done}), |s| {
            s.core.on_partial("Hey Dive scroll down", false);
            assert_eq!(s.core.on_pause("Hey Dive scroll down", false), need, "{done}");
        });
    }
}
#[test]
fn what_comes_after_an_app_was_brought_up_may_take_it_back() {
    let count = |s: &Stage, what: &str| s.w.log.lock().iter().filter(|e| e[1] == "agent" && e[2] == what).count();
    for (then, back, ran) in [("No wait, don't", 1, 1), ("Not now", 1, 1), ("Undo that", 1, 1), ("undo the last step", 0, 2), ("is what I told him yesterday", 1, 1), ("and then scroll down", 0, 2)] {
        with(json!({"plan": [["end", "Done"]], "brings": "open discord"}), |s| {
            s.core.on_heard("Hey Dive, open Discord", false);
            wait(s, 0.7);
            s.core.on_partial(then, false);
            if back > 0 { assert_eq!(s.core.on_pause(then, false), Some(0.3), "{then}: nothing more has to come"); }
            s.core.on_heard(then, false);
            wait(s, 1.0);
            assert_eq!((count(s, "switch back"), count(s, "run")), (back, ran), "{then}");
        });
    }
    with(json!({"plan": [["end", "Done"]], "brings": "open discord"}), |s| {
        s.core.on_heard("Hey Dive, open Discord later,", false);
        wait(s, 0.7);
        s.core.on_heard("Not now", false);
        wait(s, 1.0);
        assert_eq!(count(s, "run"), 0, "neither half does anything");
    });
    with(json!({"plan": [["end", "Done"]], "brings": "open discord"}), |s| {
        for (said, secs) in [("Hey Dive, open Discord", 0.7), ("No wait", 0.6), ("Don't", 1.0)] {
            s.core.on_heard(said, false);
            wait(s, secs);
        }
        assert_eq!((count(s, "switch back"), count(s, "run")), (1, 1), "a pause in the middle of it changes nothing");
    });
}
#[test]
fn early_words_are_not_mixed_with_the_sentence_before() {
    use dive_core::mind::Mind as _;
    with(json!({"ears": true, "others": [], "front": ["Editor", []]}), |s| {
        s.mind.set_again("open Discord"); // so the last one was heard too
        let (now, view) = (s.w.clock.now(), Arc::new(s.w.view()));
        s.core.set(|s| (s.view, s.view_at) = (Some(view), now));
        s.core.on_early("Hey Dive, scroll down", false);
        assert_eq!(s.mind.again(), "");
    });
}
#[test]
fn how_loud_it_is_and_not_too_often() {
    with(json!({}), |s| {
        for level in [0.256, 0.9, 0.0] {
            s.core.on_level(level);
        }
        wait(s, 0.06);
        s.core.on_level(1.0);
        let levels: Vec<Value> = s.w.log.lock().iter().filter(|e| e[2]["type"] == "level").map(|e| e[2]["value"].clone()).collect();
        assert_eq!(levels, [0.26, 0.0, 1.0]); // the end always arrives
    });
}
#[test]
fn what_the_panel_says_about_a_job() {
    with(json!({"jobs": [[["do", 2.0, "Read a page", "read"]]]}), |s| {
        s.core.submit("sort my notes by topic in the background");
        wait(s, 3.0);
        let row = s.core.quiet.event()["jobs"][0].clone();
        assert_eq!((&row["id"], &row["status"], &row["step"], &row["steps"], &row["secs"]), (&json!("job1"), &json!("working"), &json!("Read a page"), &json!(1), &json!(3.0)));
        assert!((0.5..0.55).contains(&(row["began"].as_f64().unwrap() - START)), "{row}"); // a look at the screen came before it
    });
}
#[test]
fn opening_what_a_job_made() {
    let folder = std::env::temp_dir().join(format!("dive_made_{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let file = |name: &str| {
        std::fs::write(folder.join(name), "x").unwrap();
        folder.join(name).to_string_lossy().into_owned()
    };
    let (page, notes, script, gone, all) = (file("a.html"), file("b.md"), file("c.bat"), folder.join("gone.md").to_string_lossy().into_owned(), folder.to_string_lossy().into_owned());
    let opened = |files: &[&String], folder: &str| {
        let did = Mutex::new(vec![]);
        let files: Vec<String> = files.iter().map(|f| f.to_string()).collect();
        let ok = quiet::open_made(&files, folder, &|f| did.lock().push(format!("show {f}")), &|f| did.lock().push(format!("open {f}")));
        (ok, did.into_inner())
    };
    assert_eq!(opened(&[&page], &all), (true, vec![format!("show {page}")]));
    assert_eq!(opened(&[&notes, &gone], &all), (true, vec![format!("open {notes}")]));
    assert_eq!(opened(&[&script], &all), (true, vec![format!("open {all}")]), "a program is shown in its folder, never started");
    assert_eq!(opened(&[&page, &notes], &all), (true, vec![format!("open {all}")]));
    assert_eq!(opened(&[&script], ""), (true, vec![format!("open {all}")]));
    assert_eq!(opened(&[&gone], ""), (false, vec![]));
    std::fs::remove_dir_all(folder).unwrap();
}
#[test]
fn calling_it_off_also_ends_what_nobody_has_judged_yet() {
    for (then, runs) in [("", 1), ("Hey Dive forget it", 0)] {
        with(json!({"judge_takes": 1.0, "judge_else": "me"}), |s| {
            let now = s.core.now();
            s.core.set(|s| s.window_until = now + 60.0);
            s.core.on_heard("make the title bigger", false);
            wait(s, 0.2);
            assert_eq!(s.core.get(|s| s.deciding), 1);
            if !then.is_empty() {
                s.core.on_heard(then, false);
            }
            wait(s, 5.0);
            assert_eq!(s.w.log.lock().iter().filter(|e| e[1] == "agent" && e[2] == "run").count(), runs, "{then}");
        });
    }
}
#[test]
fn a_job_in_the_history_opens_its_own_files() {
    let file = std::env::temp_dir().join(format!("dive_rules_{}.md", std::process::id()));
    std::fs::write(&file, "x").unwrap();
    with(json!({"history": [{"at": -5, "command": "a", "job": "one", "files": [], "folder": ""}, {"at": -9, "command": "b", "job": "two", "files": [file.to_string_lossy()], "folder": ""}]}), |s| {
        s.core.call("open_job", json!("one"));
        s.core.call("open_job", json!("none"));
        s.core.call("open_job", json!("two"));
        let opened: Vec<Value> = s.w.log.lock().iter().filter(|e| e[1] == "pc").map(|e| e[3].clone()).collect();
        assert_eq!(opened, [json!(file.file_name().unwrap().to_string_lossy())]);
    });
    std::fs::remove_file(file).unwrap();
}
#[test]
fn the_name_said_a_moment_after_a_request_still_belongs_to_it() {
    for (later, runs) in [(2.0, 1), (3.0, 0)] {
        with(json!({}), |s| {
            s.core.on_heard("can you make the title bigger", false);
            wait(s, later);
            s.core.on_heard("Hey Dive", false);
            wait(s, 3.0);
            assert_eq!(s.w.log.lock().iter().filter(|e| e[1] == "agent" && e[2] == "run").count(), runs, "{later}");
        });
    }
}
/// The list of times says how Dive was called, also when the name came just before the request. Without all of that nothing is done.
#[test]
fn it_is_noted_how_dive_was_called() {
    let calc = "open the calculator";
    // (what is said, whether the key is held, the quiet after it), and then for each task: named, with the key
    for (said, noted) in [
        (vec![("Hey Dive open the calculator", false, 0.0)], vec![(true, false)]),
        (vec![("Hey Dive", false, 3.0), (calc, false, 0.0)], vec![(true, false)]),
        (vec![("Hey Dive open the", false, 1.0), ("calculator", false, 0.0)], vec![(true, false)]),
        (vec![(calc, true, 0.0)], vec![(false, true)]),
        (vec![("Hey Dive open the calculator", false, 5.0), (calc, false, 0.0)], vec![(true, false), (false, false)]), // it listens on after a task
        (vec![("Hey Dive", false, 9.0), (calc, false, 0.0)], vec![]),
        (vec![(calc, false, 0.0)], vec![]),
    ] {
        with(json!({}), |s| {
            for (text, key, quiet) in &said {
                s.say(text, *key);
                wait(s, *quiet);
            }
            wait(s, 15.0);
            let rows: Vec<Value> = std::fs::read(s.folder.join("data/times.json")).map_or(vec![], |b| serde_json::from_slice(&b).unwrap());
            assert_eq!(rows.iter().map(|r| (r["named"] == true, r["key"] == true)).collect::<Vec<_>>(), noted, "{said:?}");
        });
    }
}
/// The first start: the core is there long before the speech models are, and everything but hearing works.
#[test]
fn it_can_be_typed_to_before_it_can_hear() {
    let _one = ONE.lock();
    let s = stage_with(common::Virtual::new(START), &DEFAULTS, &json!({"ears": false, "plan": [["do", 0.5, "Open it", "open"], ["end", "It is open."]]}), Arc::new(Value::Null), Arc::new(|_, _| ()), |_, o| o.listen = true);
    let now = || s.core.get(|s| s.state.clone());
    let hears = || s.core.snapshot().into_iter().find(|m| m["type"] == "listening").unwrap();
    assert_eq!((&now()["phase"], &now()["text"], &hears()["on"], &hears()["loads"]), (&json!("starting"), &json!("Starting"), &json!(false), &json!("Starting")));
    s.core.loads(Some(("Getting the speech model: 1 %", "It is large")));
    assert_eq!((&now()["text"], &now()["hint"]), (&json!("Getting the speech model: 1 %"), &json!("It is large")));
    s.core.submit("open the calculator");
    wait(&s, 0.4);
    s.core.loads(Some(("Getting the speech model: 2 %", "It is large")));
    assert_eq!(now()["phase"], "working", "it does not get in the way of a task");
    wait(&s, 30.0);
    assert_eq!((&now()["phase"], &now()["text"]), (&json!("starting"), &json!("Getting the speech model: 2 %")), "and comes back after it");
    s.core.loads(None);
    assert_eq!((&now()["phase"], &hears()["on"], &hears()["loads"]), (&json!("idle"), &json!(true), &Value::Null));
    s.close();
}
/// Somebody who starts without any model installs Claude Code, as the window tells them.
#[test]
fn claude_code_is_noticed_once_it_is_there() {
    let model = |s: &Stage| s.core.get(|s| s.cfg["model"].clone());
    for (saved, then) in [("chatgpt", "auto"), ("haiku", "haiku")] {
        with(json!({"claude": false, "cfg": {"model": saved}}), |s| {
            wait(s, 5.0);
            assert_eq!(model(s), saved);
            s.w.log.lock().clear();
            s.w.now.lock()["claude"] = json!(true);
            wait(s, 2.0);
            assert_eq!(model(s), then);
            assert!(s.w.log.lock().iter().any(|e| e[2]["type"] == "settings" && e[2]["claude"] == true), "the window hears of it, {saved}");
        });
    }
}
/// They press Connect while Dive still looks whether Claude is there, and Cancel before it has begun.
#[test]
fn connecting_waits_for_the_look_and_cancel_keeps_the_model() {
    let phases = |s: &Stage| s.w.log.lock().iter().filter(|e| e[1] == "send" && e[2]["type"] == "claude").map(|e| e[2]["phase"].as_str().unwrap_or("").to_string()).collect::<Vec<_>>();
    with(json!({"claude": false, "cfg": {"model": "haiku"}}), |s| {
        s.core.call("claude_check", Value::Null);
        s.core.call("claude_connect", Value::Null);
        s.core.call("claude_cancel", Value::Null);
        wait(s, 1.0);
        assert_eq!((phases(s), s.core.get(|s| s.cfg["model"].clone())), (vec!["checking".into(), "out".into()], json!("haiku")));
    });
    // the look is followed by the connecting, which is stopped here before it installs anything
    let (core, log): (Arc<std::sync::OnceLock<std::sync::Weak<dive_core::Core>>>, Arc<std::sync::OnceLock<_>>) = Default::default();
    let (to, of) = (core.clone(), log.clone());
    let s = stage_with(common::Virtual::new(START), &DEFAULTS, &json!({}), Arc::new(Value::Null), Arc::new(|_, _| ()), |w, o| {
        let _ = of.set(w.clone());
        o.pc.as_mut().unwrap().has_claude = Arc::new(move || {
            let looks = of.get().map_or(0, |w: &Arc<common::World>| w.log.lock().iter().filter(|e| e[2]["phase"] == "checking").count());
            if looks > 1 && let Some(c) = to.get().and_then(|c| c.upgrade()) { c.call("claude_cancel", Value::Null); }
            false
        });
    });
    let _ = core.set(Arc::downgrade(&s.core));
    s.core.call("claude_check", Value::Null);
    s.core.call("claude_connect", Value::Null);
    wait(&s, 1.0);
    assert_eq!(phases(&s), ["checking", "checking", "out"]);
    s.close();
}
/// "Open Discord" brought it to the front at the pause, and then they put it off in the same sentence.
#[test]
fn what_is_put_off_goes_back_behind_the_window_from_before() {
    for (said, back) in [("hey dive open discord later, not now", 1), ("hey dive open discord", 0)] {
        with(json!({"brings": "open discord"}), |s| {
            wait(s, 0.5);
            s.core.on_partial("hey dive open discord", true);
            wait(s, 0.2);
            s.core.on_early("hey dive open discord", true);
            assert!(s.core.get(|s| s.ahead.is_some()), "it came to the front at the pause");
            s.core.on_heard(said, true);
            wait(s, 1.0);
            assert_eq!(s.w.log.lock().iter().filter(|e| e[1] == "agent" && e[2] == "back_now").count(), back, "{said}");
        });
    }
}
#[test]
#[cfg(target_os = "macos")]
fn fn_is_written_as_on_the_key() {
    with(json!({"ears": false, "cfg": {"mode": "key", "talk_key": "fn"}, "plan": [["ask", "Send it", ""], ["end", "Sent"]]}), |s| {
        s.core.submit("send the letter");
        wait(s, 1.0);
        assert_eq!(s.core.get(|s| s.state["hint"].clone()), "Hold fn and say yes or no");
    });
}
/// What they say to "the background task" goes to the one they gave themselves, also when a program has given one since: their words are a yes to what they name.
#[test]
fn their_words_go_to_their_own_task() {
    with(json!({"jobs": [[["do", 60.0, "Reads", "read"]]]}), |s| {
        s.core.set(|s| s.cfg.insert("agents".into(), json!(true)));
        s.core.submit("find three cheap printers in the background");
        wait(s, 0.3);
        s.core.for_agent("codex", "start_task", &json!({"task": "sort my notes by topic"})).unwrap();
        s.core.submit("tell the background task to skip the old ones");
        wait(s, 0.3);
        let theirs = s.core.quiet.work.all().into_iter().find(|j| j.by.is_empty()).unwrap();
        let told: Vec<Value> = s.w.log.lock().iter().filter(|e| e[1] == "work" && e[2] == "add").map(|e| e[3].clone()).collect();
        assert_eq!(told, [json!(theirs.id)]);
    });
}
/// Other programs may give tasks only once the user allows it, and each sees its own alone.
#[test]
fn tasks_from_other_programs() {
    with(json!({"jobs": [[["ask", 0.1, "Delete two files", ""]], [["ask", 0.1, "Buy a stamp", ""]]]}), |s| {
        let call = |who: &str, tool: &str, args: Value| s.core.for_agent(who, tool, &args);
        for (tool, args) in [("start_task", json!({"task": "sort my notes"})), ("look_at_task", json!({"id": "x"})), ("add_to_task", json!({"id": "x", "text": "y"})), ("stop_task", json!({"id": "x"}))] {
            assert!(call("codex", tool, args).unwrap_err().contains("not allowed"), "{tool}");
        }
        assert!(s.core.quiet.work.all().is_empty());
        s.core.set(|s| s.cfg.insert("agents".into(), json!(true)));
        let said = call("codex", "start_task", json!({"task": "sort my notes by topic"})).unwrap();
        let job = s.core.quiet.work.all().pop().unwrap();
        assert!(said.contains(&job.id) && job.by == "codex", "{said}");
        wait(s, 0.5);
        assert!(call("codex", "look_at_task", json!({"id": job.id})).unwrap().contains("waiting for the user"));
        for tool in ["look_at_task", "add_to_task", "stop_task"] {
            assert!(call("cursor", tool, json!({"id": job.id, "text": "go on"})).unwrap_err().contains("no task"), "{tool}");
        }
        let count = || s.core.quiet.work.all().len();
        let before = s.core.set(|s| s.cfg.insert("model".into(), json!("own")));
        assert!(call("codex", "start_task", json!({"task": "sort my mail"})).unwrap_err().contains("goes to Claude"), "with a model of their own nothing goes to another one");
        s.core.submit("find three cheap printers in the background");
        wait(s, 0.3);
        assert_eq!(count(), 1);
        s.core.set(|s| s.cfg.insert("model".into(), before.unwrap()));
        s.core.submit("find three cheap printers in the background");
        wait(s, 0.3);
        let theirs = s.core.quiet.work.all().into_iter().find(|j| j.by.is_empty()).unwrap();
        assert!(call("codex", "look_at_task", json!({"id": theirs.id})).is_err(), "what the user gave is not for programs");
        s.core.set(|s| s.cfg.insert("agents".into(), json!(false)));
        assert!(call("codex", "look_at_task", json!({"id": job.id})).is_err());
    });
}

/// Says it word by word, a quarter of a second each, and ends the sentence.
fn says(s: &Stage, text: &str) {
    let words: Vec<&str> = text.split(' ').collect();
    for n in 1..=words.len() {
        s.core.on_partial(&words[..n].join(" "), false);
        wait(s, 0.25);
    }
    s.core.on_heard(text, false);
    wait(s, 3.0);
}
/// What the agent got of it, in the order it came, as (when, words).
fn got(s: &Stage) -> Vec<(f64, String)> {
    s.w.log.lock().iter().filter(|e| e[1] == "agent" && ["run", "hear", "steer"].contains(&e[2].as_str().unwrap_or(""))).map(|e| (e[0].as_f64().unwrap(), e[3].as_str().unwrap().to_string())).collect()
}
const LIST: &str = "Hey Dive, Juniper Hall want two signs, one for the gate, and Ollie has moved to three o'clock, oh and we are nearly out of the blue vinyl";
#[test]
fn a_list_without_verbs_is_begun_while_they_still_say_it() {
    for takes in [0.3, 0.7, 1.4] {
        with(json!({"plan": [["do", 0.5, "Write", "type"], ["end", "Done"]], "listens": true, "judge_else": "dive", "listener_takes": takes, "finished": ["one for the gate", "three o'clock"]}), |s| {
            says(s, LIST);
            let got = got(s);
            let words: Vec<&str> = got.iter().map(|g| g.1.as_str()).collect();
            assert_eq!(words, ["Juniper Hall want two signs, one for the gate", "and Ollie has moved to three o'clock", "oh and we are nearly out of the blue vinyl"], "{takes}");
            assert!(got[0].0 < 11.0 * 0.25 + 0.5 + 2.0 * takes + 0.6, "{takes}: the first one came at {}", got[0].0);
        });
    }
}
#[test]
fn nobody_listens_for_lists_when_that_cannot_be_asked() {
    with(json!({"plan": [["do", 0.5, "Write", "type"], ["end", "Done"]], "finished": ["one for the gate"]}), |s| {
        says(s, LIST);
        assert_eq!(got(s).len(), 1);
    });
}
#[test]
fn what_they_put_right_meanwhile_is_not_begun() {
    // the answer is on its way while they say the no
    with(json!({"plan": [["end", "Done"]], "listens": true, "listener_takes": 1.0, "finished": ["one for the gate"]}), |s| {
        says(s, "Hey Dive, Juniper Hall want two signs, one for the gate, I mean three signs, all for the gate");
        assert!(!got(s).iter().any(|g| g.1.contains("two signs") && !g.1.contains("three")), "{:?}", got(s));
    });
}
#[test]
fn what_they_have_put_right_is_begun_once_they_go_on() {
    with(json!({"plan": [["do", 0.5, "Write", "type"], ["end", "Done"]], "listens": true, "judge_else": "dive", "listener_takes": 0.4, "finished": ["for the gate"]}), |s| {
        says(s, "Hey Dive, Juniper Hall want two signs, no sorry, three, for the gate, and Ollie has moved to three o'clock");
        let got = got(s);
        assert!(got.len() == 2 && got[0].1.contains("three, for the gate") && got[1].1.contains("Ollie"), "{got:?}");
    });
}
#[test]
fn where_the_sentence_before_was_to_be_cut_says_nothing_about_the_next() {
    with(json!({"plan": [["end", "Done"]], "listens": true, "judge_else": "dive", "listener_takes": 0.3, "finished": ["one for the gate"]}), |s| {
        // they take it back, so the first piece was still waiting when the sentence was over
        says(s, "Hey Dive, Juniper Hall want two signs, one for the gate, and more no wait");
        s.w.now.lock()["finished"] = json!([]);
        says(s, "Hey Dive, Juniper Hall want two signs, one for the gate, and the other one for the barn");
        let got: Vec<String> = got(s).into_iter().map(|g| g.1).collect();
        assert_eq!(got, ["Juniper Hall want two signs, one for the gate, and the other one for the barn"]);
    });
}
#[test]
fn an_answer_for_the_sentence_before_does_nothing() {
    with(json!({"plan": [["end", "Done"]], "listens": true, "listener_takes": 2.5, "finished": ["one for the gate"]}), |s| {
        says(s, "Hey Dive, Juniper Hall want two signs, one for the gate, and more");
        assert_eq!(got(s).len(), 1, "{:?}", got(s));
    });
}
