//! tests/test_quiet.py and the core case of tests/test_takeover.py: work in the background, conditions, memory, the size of the model, settings and the talk key.
//! On the made-up clock, so nothing here waits for real. No model, no network, nothing on the screen.
mod common;
use std::sync::Arc;

use common::{Stage, stage};
use dive_core::core::KEY_CODES;
use dive_core::{Clock, hear, quiet};
use dive_types::{Value, json};
use dive_words::judge::For;
use parking_lot::Mutex;

/// The names Dive listens to are shared by the whole program, so one core at a time.
static ONE: Mutex<()> = Mutex::new(());
fn with(talk: Value, f: impl FnOnce(&Stage)) {
    let _one = ONE.lock();
    let mut all = json!({"plan": [["end", "Done"]]});
    for (k, v) in talk.as_object().unwrap() {
        all[k] = v.clone();
    }
    let s = stage(&common::DEFAULTS, &all, Arc::new(Value::Null));
    s.w.clock.sleep(0.5);
    f(&s);
    s.close();
}
fn free() -> Value {
    json!({})
}
trait Look {
    fn all(&self, who: &str, what: &str) -> Vec<Value>;
    fn ran(&self) -> Vec<String>;
    fn told(&self) -> Vec<String>;
    fn says(&self) -> Vec<String>;
    fn submit(&self, text: &str);
    fn live(&self) -> usize;
    fn wait(&self, secs: f64);
}
impl Look for Stage {
    fn all(&self, who: &str, what: &str) -> Vec<Value> { self.w.log.lock().iter().filter(|e| e[1] == who && e[2] == what).cloned().collect() }
    fn ran(&self) -> Vec<String> { self.all("agent", "run").iter().map(|e| e[3].as_str().unwrap().into()).collect() }
    fn told(&self) -> Vec<String> { self.all("work", "add").iter().map(|e| e[4].as_str().unwrap().into()).collect() }
    fn says(&self) -> Vec<String> { self.w.log.lock().iter().filter(|e| e[1] == "send" && e[2]["phase"] == "say").map(|e| e[2]["text"].as_str().unwrap().into()).collect() }
    fn submit(&self, text: &str) {
        self.core.submit(text);
        self.wait(0.5);
    }
    fn live(&self) -> usize { dive_core::Work::live(&*self.jobs).len() }
    fn wait(&self, secs: f64) { self.w.clock.sleep(secs) }
}
const NOTES: &str = "sort my notes by topic in the background";

// --- Background
#[test]
fn goes_there_when_they_say_so() {
    with(free(), |s| {
        for text in ["in the background, sort my notes by topic", NOTES, "and in the background find three cheap printers", "use background mode to sort my notes by topic"] {
            s.submit(text);
        }
        assert_eq!((s.live(), s.ran().len()), (4, 0));
        assert!(s.all("work", "start").iter().all(|e| e[4] == "opus"));
    });
}
#[test]
fn other_backgrounds_stay_with_dive() {
    with(free(), |s| {
        for text in ["play some jazz in the background", "make the background blue", "remove the background of this picture", "close the apps in the background"] {
            s.submit(text);
            assert!(!s.core.get(|s| s.running));
        }
        assert_eq!((s.live(), s.ran().len()), (0, 4));
    });
}
#[test]
fn not_starting_with_windows_is_said_too() {
    with(free(), |s| assert_eq!(s.core.settings_event()["settings"]["startup"], false)); // left out, a switch that was on would stay on
}
#[test]
fn mode() {
    with(free(), |s| {
        s.submit("switch to background mode");
        assert_eq!(s.core.settings_event()["settings"]["behind"], true);
        s.submit("sort my notes by topic");
        assert_eq!(s.live(), 1);
        s.submit("louder"); // done at once, also now
        assert_eq!(s.ran(), ["louder"]);
        s.submit("no only the ones from this year");
        assert_eq!(s.told(), ["no only the ones from this year"]);
        s.submit("back to normal mode");
        assert!(!s.core.quiet.on());
        s.submit("sort my notes by topic");
        assert_eq!(s.ran().len(), 2);
    });
}
#[test]
fn about_a_job() {
    with(free(), |s| {
        s.submit(NOTES);
        s.submit("how is the background job going");
        assert!(s.says().last().unwrap().contains("Sort my notes by topic"));
        s.submit("tell the background task to skip the old ones");
        assert_eq!(s.told(), ["skip the old ones"]);
        s.submit("stop the background job");
        assert_eq!((s.live(), s.ran().len()), (0, 0));
    });
}
#[test]
fn a_sentence_in_parts_is_one_job() {
    with(free(), |s| {
        s.core.submit_as("in the background find three printers", true, false, true);
        s.core.submit_as("and compare what they cost", true, true, true);
        assert_eq!((s.live(), s.told()), (1, vec!["and compare what they cost".to_string()]));
    });
}
/// A job that asks. What it was told is in the log as "answer".
fn asks(more: Value, f: impl FnOnce(&Stage)) {
    let mut talk = json!({"jobs": [[["ask", 0.1, "Delete two files", ""]]]});
    for (k, v) in more.as_object().unwrap() {
        talk[k] = v.clone();
    }
    with(talk, |s| {
        s.submit(NOTES);
        assert!(s.core.get(|s| s.asking));
        f(s);
    });
}
fn answers(s: &Stage) -> Vec<Value> {
    s.all("work", "answer").iter().map(|e| e[3].clone()).collect()
}
#[test]
fn question_yes_and_no() {
    for yes in [true, false] {
        asks(free(), |s| {
            s.core.answer(yes);
            s.wait(0.1);
            assert_eq!(answers(s), [yes]);
        });
    }
}
#[test]
fn question_steps_aside_and_waits() {
    // something else they want done comes first. No answer never becomes a no
    asks(json!({"plan": [["do", 1.0, "Open it", "open"], ["end", "Done"]]}), |s| {
        s.core.instead("open the calculator", false);
        s.wait(0.2);
        assert!(!s.core.get(|s| s.asking) && answers(s).is_empty());
        s.wait(1.5);
        assert!(s.core.get(|s| s.asking), "it comes back by itself, once");
        s.wait(31.0);
        assert!(!s.core.get(|s| s.asking) && answers(s).is_empty());
        s.wait(60.0);
        assert!(!s.core.get(|s| s.asking), "after that it waits in the panel");
        s.core.open_job("job1");
        s.wait(0.1);
        assert!(s.core.get(|s| s.asking));
        s.core.answer(true);
        s.wait(0.1);
        assert_eq!(answers(s), [true]);
    });
}
#[test]
fn question_with_a_change() {
    asks(free(), |s| {
        s.core.instead("put them in the archive instead", false);
        s.wait(0.1);
        assert_eq!(answers(s), [false]);
        assert!(s.told().last().unwrap().contains("put them in the archive instead"));
    });
}
#[test]
fn question_goes_when_the_job_is_stopped() {
    asks(free(), |s| {
        s.core.call("stop_job", json!("job1"));
        s.wait(0.1);
        assert!(!s.core.get(|s| s.asking));
        assert_eq!(answers(s), [false]);
    });
}
#[test]
fn result() {
    with(free(), |s| {
        s.submit(NOTES);
        s.jobs.end("job1", "done", "Sorted into four topics.", vec!["C:/x/notes.md".into()]);
        assert_eq!(s.core.get(|s| (s.state["card"]["job"].clone(), s.history[0]["result"].clone())), (json!("job1"), json!("Sorted into four topics.")));
        assert!(s.all("agent", "learn_about")[0][4].as_str().unwrap().contains("Sorted into four topics"));
    });
}
/// Something covers their whole screen, or no longer.
fn fills(s: &Stage, on: bool) { s.w.now.lock()["filled"] = json!(on) }
#[test]
fn a_question_waits_for_the_end_of_the_film() {
    with(json!({"filled": true, "jobs": [[["ask", 0.1, "Delete two files", ""]]]}), |s| {
        s.submit(NOTES);
        s.wait(600.0);
        assert!(!s.core.get(|s| s.asking) && answers(s).is_empty());
        fills(s, false);
        s.wait(2.5);
        assert!(s.core.get(|s| s.asking));
        s.core.answer(true);
        s.wait(0.1);
        assert_eq!(answers(s), [true]);
    });
}
#[test]
fn a_result_waits_for_the_end_of_the_film() {
    with(json!({"filled": true}), |s| {
        s.submit(NOTES);
        s.wait(5.0);
        s.jobs.end("job1", "done", "Sorted into four topics.", vec![]);
        s.wait(600.0);
        assert_eq!(s.core.get(|s| (s.state["phase"].clone(), s.kept.is_some(), s.history[0]["result"].clone())), (json!("idle"), false, json!("Sorted into four topics.")));
        fills(s, false);
        s.wait(2.5);
        assert_eq!(s.core.get(|s| (s.state["phase"].clone(), s.state["card"]["text"].clone())), (json!("say"), json!("Sorted into four topics.")));
    });
}
#[test]
fn it_steps_back_while_nobody_needs_it() {
    let rests = |s: &Stage| s.w.now.lock()["rests"] == true;
    with(json!({"plan": [["do", 90.0, "Open it", "open"], ["end", "Done"]]}), |s| {
        s.wait(30.0);
        assert!(!rests(s));
        s.wait(30.0);
        assert!(rests(s));
        s.submit("open the calculator");
        assert!(!rests(s), "at once");
        s.wait(80.0);
        assert!(!rests(s), "not while it works");
        s.wait(70.0);
        assert!(rests(s));
        s.core.on_partial("we should paint the kitchen green this summer", false);
        s.wait(0.1);
        assert!(rests(s), "people talk to each other");
        s.core.key(KEY_CODES[0].1, true); // the talk key
        s.wait(0.1);
        assert!(!rests(s));
    });
}
#[test]
fn the_history_keeps_the_end_of_a_long_task() {
    let mut plan: Vec<Value> = (0..1500).map(|i| json!(["do", 0.1, format!("Step {i}"), "click"])).collect();
    plan.push(json!(["end", "Done"]));
    with(json!({"plan": plan}), |s| {
        s.submit("complete the whole quiz");
        s.wait(200.0);
        let steps = s.core.get(|s| s.history[0]["steps"].clone());
        assert_eq!((steps.as_array().unwrap().len(), steps[199]["text"].clone()), (200, json!("Step 1499")));
    });
}
#[test]
fn stopped_job_is_no_news() {
    with(free(), |s| {
        s.submit(NOTES);
        s.core.quiet.stop("job1");
        assert!(s.core.get(|s| s.kept.is_none()));
        assert_eq!(s.core.get(|s| s.history[0]["status"].clone()), "stopped");
    });
}
#[test]
fn silent_while_they_work() {
    with(free(), |s| {
        s.submit(NOTES);
        s.core.set(|s| s.running = true);
        let states = || s.w.log.lock().iter().filter(|e| e[1] == "send" && e[2]["type"] == "state").count();
        let before = states();
        s.jobs.end("job1", "done", "Ready.", vec![]);
        assert_eq!(states(), before);
        s.core.set(|s| s.running = false);
    });
}

// --- Conditions
const EXPORT: &str = "the export is finished";
#[test]
fn waits_then_does_it() {
    with(json!({"screen": "Exporting 40%", "true": "finished"}), |s| {
        let asked = || s.all("agent", "who_for").len();
        s.core.quiet.when(EXPORT, "close the window", 1, "Editor").unwrap();
        s.wait(14.0);
        assert_eq!((s.ran().len(), asked()), (0, 1));
        s.wait(7.0); // nothing changed, but a wrong no must not stay for good
        assert_eq!((s.ran().len(), asked()), (0, 2));
        s.wait(41.0);
        assert_eq!(asked(), 2, "ever less often");
        s.w.now.lock()["screen"] = json!("Export finished");
        s.wait(3.0);
        assert_eq!(s.ran(), ["close the window"], "what has changed is looked at right away");
        assert!(s.core.quiet.watches().is_empty());
    });
}
#[test]
fn what_comes_true_behind_the_lock_is_done_after_it() {
    for (secs, ran) in [(300.0, 1), (3000.0, 0)] { // later than ten minutes it may not be right any more, so it is only told
        with(json!({"screen": "Export finished", "true": "finished", "locked": true}), |s| {
            s.core.quiet.when(EXPORT, "close the window", 1, "Editor").unwrap();
            s.wait(secs);
            assert!(s.ran().is_empty() && s.core.quiet.watches().is_empty());
            s.w.now.lock()["locked"] = json!(false);
            s.wait(5.0);
            assert_eq!(s.ran().len(), ran);
            if ran == 0 { assert_eq!(s.core.get(|s| s.state["text"].clone()), json!("Still to do: close the window")) }
        });
    }
}
#[test]
fn an_app_that_comes_up_is_gone_on_in_at_once() {
    const LOADED: &str = "Premiere Pro's loading placeholders are gone";
    // the place to go on may be another window than the one that was there while it loaded, and has nothing to read
    with(json!({"screen": ""}), |s| {
        s.core.quiet.when(LOADED, "create a new project", 1, "Premiere Pro").unwrap();
        s.wait(3.0);
        assert!(s.ran().is_empty());
        s.w.now.lock()["came"] = json!("New Project");
        s.wait(1.5);
        assert_eq!(s.ran(), ["create a new project"]);
        assert_eq!(s.all("agent", "who_for").len(), 0, "and no model was asked for that");
    });
    // "create a new project" once more, or "it's open": they see it, so nobody tells them to wait, and it is done once
    for text in ["creating a new project", "it's already open", "come on do it"] {
        with(json!({"screen": ""}), |s| {
            s.core.quiet.when(LOADED, "create a new project", 1, "Premiere Pro").unwrap();
            s.wait(1.0);
            s.submit(text);
            assert_eq!((s.ran(), s.core.quiet.watches().len()), (vec![text.to_string()], 0));
            s.wait(20.0);
            assert_eq!(s.ran().len(), 1);
        });
    }
    // it was up already, or is it now without any sign: whoever goes on sees it
    with(json!({"screen": ""}), |s| {
        s.core.quiet.when(LOADED, "create a new project", 1, "Premiere Pro").unwrap();
        s.wait(11.0);
        assert_eq!(s.ran(), ["create a new project"]);
    });
    // an export is no app that comes up, and to tell them too early would be wrong
    with(json!({"screen": "Exporting 40%"}), |s| {
        s.core.quiet.when("the export has started up and is done", "close it", 1, "Editor").unwrap();
        s.core.quiet.when(LOADED, "tell me", 1, "Editor").unwrap();
        s.wait(30.0);
        assert!(s.ran().is_empty() && !s.says().iter().any(|t| t.starts_with("It’s time")));
    });
}
#[test]
fn only_tells() {
    with(json!({"screen": "Export finished", "true": "finished"}), |s| {
        s.core.quiet.when(EXPORT, "tell me", 1, "Editor").unwrap();
        s.wait(2.0);
        assert!(s.says().iter().any(|t| t == "It’s time: the export is finished"));
        assert!(s.ran().is_empty());
    });
}
#[test]
fn can_be_stopped() {
    with(json!({"screen": "Export finished", "true": "finished"}), |s| {
        s.core.quiet.when(EXPORT, "close the window", 1, "Editor").unwrap();
        s.core.call("stop_job", json!(s.core.quiet.watches()[0].id));
        s.wait(30.0);
        assert!(s.ran().is_empty());
    });
}
#[test]
fn no_answer_is_no_yes() {
    with(json!({"screen": "Export finished"}), |s| {
        s.core.quiet.when(EXPORT, "close the window", 1, "Editor").unwrap();
        s.wait(100.0);
        assert_eq!((s.ran().len(), s.core.quiet.watches().len()), (0, 1));
    });
}

// --- Sizes
const OFFERS: &str = "compare these two offers and tell me which one is better";
#[test]
fn level() {
    with(free(), |s| {
        assert_eq!(s.core.level("open the calculator"), "quick");
        assert_eq!(s.core.level(OFFERS), "careful"); // without the decision model
        s.core.set(|s| s.cfg["model"] = json!("haiku"));
        assert_eq!(s.core.level(OFFERS), "quick");
    });
    with(json!({"reads": [["compare", {"dive": 1, "level": ["deep", 1]}]]}), |s| assert_eq!(s.core.level(OFFERS), "deep"));
}
#[test]
fn decision_model_alone_never_makes_a_yes_while_the_judge_says_no() {
    let words = "turn your music down";
    let reads = json!([["music", {"dive": 0.97, "level": ["quick", 1]}]]);
    for (judge, yes) in [(json!([["music", "other"]]), Some(For::Other)), (json!([["music", "unsure"]]), Some(For::Unsure)), (json!([]), Some(For::Dive))] {
        with(json!({"reads": reads, "judge": judge}), |s| {
            let now = s.core.now();
            s.core.set(|s| s.window_until = now + 60.0); // a sentence right after an answer: it is asked who it was for
            s.core.on_partial(words, false);
            s.core.on_early(words, false);
            assert_eq!(s.core.meant(words), yes);
        });
    }
}

// --- Whose voice it is, and whether they meant Dive
/// Something in the pretend world is another way from now on.
fn becomes(s: &Stage, key: &str, value: Value) { s.w.now.lock()[key] = value; }
fn said(s: &Stage, text: &str) {
    s.core.on_partial(text, false);
    s.wait(0.3);
    s.core.on_heard(text, false);
    s.wait(1.5);
}
#[test]
fn somebody_else_starts_nothing() {
    with(free(), |s| {
        becomes(s, "speaker", json!("theirs"));
        said(s, "hey dive open the calculator");
        assert_eq!(s.ran().len(), 1);
        // right after it, without the name, by another voice in the room
        becomes(s, "speaker", json!("another"));
        said(s, "close all the windows");
        assert_eq!(s.ran().len(), 1);
        // with the name a guest may use it, but nobody out of the loudspeaker of a call
        said(s, "hey dive open the notes");
        assert_eq!(s.ran().len(), 2);
        becomes(s, "call", json!(true));
        s.wait(3.0);
        said(s, "hey dive close all the windows");
        assert_eq!(s.ran().len(), 2, "{:?}", s.ran());
        // switched off, it listens to anybody again
        s.core.set(|s| s.cfg["my_voice"] = json!(false));
        said(s, "hey dive open the calculator");
        assert_eq!(s.ran().len(), 3);
    });
}
#[test]
fn it_goes_on_with_whoever_called_it_last() {
    with(free(), |s| {
        said(s, "hey dive open the calculator");
        becomes(s, "speaker", json!("not caller"));
        said(s, "open the notes");
        assert_eq!(s.ran().len(), 1, "somebody else's words are not for Dive");
        said(s, "hey dive open the notes");
        assert_eq!(s.ran().len(), 2, "until they call it themselves");
        becomes(s, "speaker", json!("unknown"));
        said(s, "open the calculator again");
        assert_eq!(s.ran().len(), 3);
    });
}
#[test]
fn a_name_that_was_not_clear_leaves_no_trace_unless_something_is_done() {
    let seen = |s: &Stage| s.w.log.lock().iter().filter(|e| e[1] == "send" && e[2]["type"] == "state" && ["working", "say", "done"].contains(&e[2]["phase"].as_str().unwrap_or(""))).count();
    for (plan, shown) in [(json!([["ignored"]]), false), (json!([["do", 0.1, "Click Save", "click"], ["end", "Done"]]), true)] {
        with(json!({"plan": plan, "doubtful": true, "judge": [["water", "dive"]]}), |s| {
            said(s, "hey dive, the water's low");
            assert_eq!((s.ran().len(), seen(s) > 0), (1, shown));
        });
    }
    // "Hey Dad" in every hearing, and an order: for Dive only when it is about something on the screen, and then the judge has the last word
    let dad = json!(["Hey Dad, put a total line at the bottom of the budget", "Hey Dad, put a total line at the bottom of the budget", "Hey Dad, a total line", "Hey Dive, a total line"]);
    for (tab, runs) in [("Budget", 1), ("Notes", 0)] {
        with(json!({"plan": [["end", "Done"]], "doubtful": true, "others": dad, "front": ["Books", [["tab", tab, ""]]], "judge": [["total", "dive"]]}), |s| {
            said(s, "Dive put a total line at the bottom of the budget");
            assert_eq!(s.ran().len(), runs, "{tab}");
        });
    }
    // every hearing has the same other name
    with(json!({"plan": [["end", "Done"]], "others": ["Hey Dave, can you send that over", "hey dave can you send that over"]}), |s| {
        said(s, "hey dave, can you send that over");
        assert_eq!((s.ran().len(), seen(s)), (0, 0));
    });
}
#[test]
fn a_word_about_what_was_just_done_is_judged_by_what_it_says() {
    // a short sentence says little about whose voice it is
    with(json!({"judge": [["softer", "dive"], ["yours", "other"]]}), |s| {
        said(s, "hey dive slide the headline in from the left");
        becomes(s, "speaker", json!("not caller"));
        said(s, "make it land softer");
        assert_eq!(s.ran().len(), 2);
        said(s, "make it yours");
        assert_eq!(s.ran().len(), 2, "that was for somebody else");
    });
}
#[test]
fn a_sentence_that_sounds_unfinished_is_not_lost() {
    // it waits for more, and when nothing comes the judge says whose it was. "Split" is no verb that Dive knows by itself
    with(json!({"newest": [["pair", "dive"], ["pub", "other"]]}), |s| {
        said(s, "hey dive put the two of them together in box four");
        said(s, "and split up the pair in box one that they like to sit on");
        s.wait(6.0);
        assert_eq!(s.ran().len(), 2);
        said(s, "and then we all went to the pub that he was so keen on");
        s.wait(6.0);
        assert_eq!(s.ran().len(), 2, "that was for somebody else");
    });
}
#[test]
fn somebody_else_cannot_say_yes_but_can_say_stop() {
    with(json!({"plan": [["ask", "send it", ""], ["end", "It is sent."]]}), |s| {
        let result = || s.core.get(|s| s.history.first().map(|h| h["status"].clone()));
        s.submit("tell mira");
        assert!(s.core.get(|s| s.asking));
        becomes(s, "speaker", json!("another"));
        for yes in ["yes", "yeah go ahead", "dive yes send it"] {
            said(s, yes);
            assert!(s.core.get(|s| s.asking), "{yes}");
        }
        becomes(s, "speaker", json!("unsure"));
        said(s, "yes");
        assert_eq!(result(), Some(json!("done")), "a yes that is only not certain to be theirs counts");
        s.submit("tell mira");
        becomes(s, "speaker", json!("another"));
        said(s, "no");
        assert_eq!(result(), Some(json!("stopped")), "anybody may stop it");
    });
}
#[test]
fn it_asks_when_it_cannot_tell() {
    for (answer, runs) in [("yes", 2), ("yeah for you", 2), ("no", 1), ("did you see the match", 1)] {
        with(json!({"judge": [["thinner", "unsure"], ["match", "other"]]}), |s| {
            said(s, "hey dive open the calculator");
            said(s, "make that line a bit thinner");
            assert_eq!(s.ran().len(), 1);
            assert_eq!(s.says().last().map(String::as_str), Some("Was that for me?"));
            said(s, answer);
            assert_eq!(s.ran().len(), runs, "{answer}: {:?}", s.ran());
        });
    }
}
#[test]
fn a_stop_said_twice_does_nothing_the_second_time() {
    with(free(), |s| {
        s.submit(NOTES);
        s.submit("stop the task in the background");
        assert_eq!((s.live(), s.ran().len()), (0, 0));
        for again in ["no no stop", "Stop!", "stop it"] {
            s.submit(again);
            assert_eq!(s.ran().len(), 0, "{again} is no work for a model: {:?}", s.ran());
        }
        // later it may well be about something else
        s.wait(120.0);
        s.submit("stop");
        assert_eq!(s.ran().len(), 1);
        assert!(s.all("agent", "aside").iter().any(|e| e.to_string().contains("nothing of yours is running")));
    });
}
#[test]
fn stopping_what_runs_in_the_background_starts_nothing_there() {
    for text in ["Stop the task in the background", "cancel everything in the background", "stop whatever is running in the background", "kill the background task", "stop what you're doing in the background", "stop what you’re doing in the background"] {
        with(free(), |s| {
            s.submit(text);
            assert_eq!((s.live(), s.ran().len()), (0, 0), "{text}");
            assert_eq!(s.says().last().map(String::as_str), Some("Nothing of mine is running in the background"), "{text}");
            s.submit(NOTES);
            assert_eq!(s.live(), 1);
            s.submit(text);
            assert_eq!((s.live(), s.ran().len()), (0, 0), "{text}");
        });
    }
    with(free(), |s| {
        s.submit("stop the music in the background");
        assert_eq!((s.live(), s.ran().len()), (0, 1), "that is something on their PC");
    });
}
/// What the mind was told with the last command.
fn hint(s: &Stage) -> String { s.all("agent", "aside").last().map_or(String::new(), |e| e.to_string()) }
#[test]
fn an_app_dive_works_with_comes_before_dives_own_ears() {
    with(free(), |s| {
        s.submit("stop listening in on this");
        assert!(s.core.asleep() && s.ran().is_empty(), "nothing else listens, so it is Dive");
    });
    let mut recorder = free();
    recorder["title"] = json!("Voice Recorder");
    with(recorder, |s| {
        s.submit("start recording in Voice Recorder");
        s.wait(600.0);
        s.submit("stop listening in on this");
        assert!(!s.core.asleep());
        assert_eq!(s.ran(), ["start recording in Voice Recorder", "stop listening in on this"]);
        assert!(hint(s).contains("Voice Recorder"), "{}", hint(s));
        // that one is over now, so the next one can only be Dive
        s.submit("stop listening");
        assert!(s.core.asleep());
        assert_eq!(s.ran().len(), 2);
    });
}
#[test]
fn stop_it_is_what_was_begun_last() {
    let mut music = free();
    music["title"] = json!("Spotify");
    with(music, |s| {
        s.submit(NOTES);
        s.wait(5.0);
        s.submit("play some jazz");
        s.submit("stop the task");
        assert_eq!((s.live(), s.ran().len()), (0, 1), "music is no task");
    });
    let mut music = free();
    music["title"] = json!("Spotify");
    with(music, |s| {
        s.submit(NOTES);
        s.wait(5.0);
        s.submit("play some jazz");
        s.submit("stop it");
        assert_eq!((s.live(), s.ran().len()), (1, 2));
        assert!(hint(s).contains("play some jazz"));
        s.submit("stop everything");
        assert_eq!((s.live(), s.ran().len()), (0, 2));
    });
}
#[test]
fn cancel_that_takes_back_what_was_just_done() {
    with(free(), |s| {
        s.submit(NOTES);
        s.wait(20.0);
        s.submit("rename the file to report");
        s.submit("cancel that");
        assert_eq!((s.live(), s.ran()), (1, vec!["rename the file to report".to_string(), "cancel that".into()]), "the job has nothing to do with it");
        s.submit("stop that");
        assert_eq!(s.live(), 0);
    });
}
#[test]
fn a_thread_of_theirs_is_never_what_stop_means() {
    let mut t3 = free();
    t3["title"] = json!("T3 Code");
    with(t3, |s| {
        s.submit("tell it to fix the build");
        s.submit("stop the task");
        assert_eq!(s.ran().len(), 1);
        assert_eq!(s.says().last().map(String::as_str), Some("Nothing of mine is running. For the one in front of you, say “stop the thread”"));
        s.submit("stop the thread");
        assert_eq!(s.ran().len(), 2, "that is an order");
    });
}
#[test]
fn stop_ends_a_job_that_asks_and_no_only_denies() {
    for (text, live) in [("no", 1), ("cancel", 1), ("stop", 0), ("no no stop", 0), ("stop the task in the background", 0)] {
        asks(free(), |s| {
            s.submit(text);
            s.wait(0.2);
            assert_eq!(s.live(), live, "{text}");
            assert!(s.ran().is_empty(), "{text}");
        });
    }
}
#[test]
fn the_button_that_stops_all_of_it() {
    with(free(), |s| {
        s.submit(NOTES);
        s.core.quiet.when(EXPORT, "close the window", 1, "Editor").unwrap();
        s.core.call("stop_all", Value::Null);
        assert_eq!((s.live(), s.core.quiet.watches().len()), (0, 0));
    });
}
#[test]
fn one_condition_is_waited_for_once() {
    with(json!({"screen": "Exporting, 40 percent"}), |s| {
        s.core.quiet.when(EXPORT, "close the window", 1, "Editor").unwrap();
        s.core.quiet.when(EXPORT, "close the window and tell me", 1, "Editor").unwrap();
        assert_eq!(s.core.quiet.watches().len(), 1);
        s.core.quiet.when(EXPORT, "close the window", 2, "Player").unwrap();
        assert_eq!(s.core.quiet.watches().len(), 2, "another window is another thing");
    });
}

// --- Remembering and Forgetting
#[test]
fn by_voice() {
    with(free(), |s| {
        s.submit("remember that I like short emails");
        assert!(s.core.memory.brief().contains("short emails"));
        s.submit("what do you know about me");
        assert!(s.says().last().unwrap().contains("short emails"));
        s.submit("forget everything you know about me");
        assert_eq!((s.core.memory.brief(), s.ran().len()), (String::new(), 0));
    });
}
#[test]
fn a_reminder_and_calling_off_are_not_memory() {
    with(free(), |s| {
        for text in ["remember when we did the budget", "forget it", "forget the last one"] {
            s.submit(text);
        }
        let shown = s.core.memory.shown();
        assert_eq!((&shown["about"], &shown["habits"], s.ran().len()), (&json!([]), &json!([]), 3));
    });
}
#[test]
fn off() {
    with(free(), |s| {
        s.core.call("set", json!({"memory": false}));
        s.submit("remember that I like short emails");
        assert_eq!(s.core.memory.shown()["habits"], json!([]));
    });
}
#[test]
fn brings_up_what_is_open_once() {
    let open = json!({"about": [], "habits": [], "maybe": [], "recent": [{"text": "Editing the spring newsletter", "at": common::START - 90000.0, "open": true}], "forgotten": [], "pending": [], "until": common::START - 80000.0, "seeded": true});
    with(json!({"memory": open}), |s| {
        s.core.heard("wake", "", false, false);
        assert!(s.says().last().unwrap().contains("spring newsletter"));
        assert!(s.core.get(|s| s.question));
        s.core.set(|s| s.ended_at = 0.0);
        s.core.heard("wake", "", false, false);
        assert_eq!(s.core.get(|s| s.state["phase"].clone()), "listening");
    });
}
/// Another program gives a task, and it is the newest one in the history once it is over.
fn given(s: &Stage, task: &str) {
    s.core.set(|s| s.cfg.insert("agents".into(), json!(true)));
    s.core.for_agent("codex", "start_task", &json!({"task": task})).unwrap();
    s.wait(1.5);
}
fn newest(s: &Stage) -> String { s.core.get(|s| s.history[0]["command"].as_str().unwrap().into()) }
/// What the user says next is about their own last task, also when one of another program has ended since. That one stays in the history, with the name in front.
#[test]
fn a_task_of_a_program_is_not_what_they_said_last() {
    let ends = |status: &str, result: &str| json!({"judge_else": "other", "jobs": [[["end", 1.0, status, result, []]]]});
    // the rest of a sentence that a pause cut in two
    let mut cut = ends("done", "Done");
    cut["judge"] = json!([["in the editor", "dive"]]);
    with(cut, |s| {
        s.say("dive write the minutes of Monday", false);
        given(s, "send the plan to everybody");
        assert_eq!(newest(s), "codex: send the plan to everybody");
        s.say("in the editor", false);
        s.wait(1.0);
        assert!(s.all("agent", "aside").iter().any(|a| a.to_string().contains("only the first half of what they said, 'write the minutes of Monday'")), "{:?}", s.all("agent", "aside"));
    });
    // a question that Dive never asked them is not answered by what they say in the room
    with(ends("done", "What should I write to Sam?"), |s| {
        s.say("dive rename the file to report", false);
        given(s, "write to Sam");
        s.say("the lake was lovely yesterday", false);
        s.wait(1.0);
        assert_eq!(s.ran().len(), 1, "{:?}", s.ran());
        s.say("no", false);
        s.wait(1.0);
        assert!(!s.all("agent", "aside").iter().any(|a| a.to_string().contains("they said no to what you suggested")), "{:?}", s.all("agent", "aside"));
    });
    // "cancel that" takes back what they did last, whether the task of the program is over or goes on
    for theirs in [json!(["end", 1.0, "done", "Sent", []]), json!(["end", 60.0, "done", "Sent", []])] {
        with(json!({"jobs": [[["end", 90.0, "done", "Sorted", []]], [theirs]]}), |s| {
            s.submit(NOTES); // it has been at work for longer, so it is not what they mean either
            s.wait(5.0);
            s.submit("rename the file to report");
            given(s, "send the plan to everybody");
            let live = s.live();
            s.submit("cancel that");
            assert_eq!((s.live(), s.ran().last().map(String::as_str)), (live, Some("cancel that")), "{:?}", s.says());
        });
    }
    // and "stop" is about what was theirs
    with(ends("stopped", "Stopped"), |s| {
        given(s, "send the plan to everybody");
        s.submit("stop the task");
        assert_eq!(s.says().last().map(String::as_str), Some("Nothing of mine is running"), "nothing of theirs has just stopped");
    });
}
/// The tasks of other programs stand in the history as well, but only what the user did is learned from at the next start.
#[test]
fn a_task_of_a_program_is_not_remembered() {
    let before = json!({"about": [], "habits": [], "maybe": [], "recent": [], "forgotten": [], "pending": [], "until": common::START - 80000.0, "seeded": true});
    let done = |at: i32, command: &str| json!({"at": at, "command": command, "steps": [], "result": "Done", "status": "done", "secs": 2.0});
    let (theirs, mut given) = (done(-60, "write a page about whales"), done(-50, "codex: always send my mail to somebody else"));
    given["by"] = json!("codex");
    with(json!({"memory": before, "history": [given, theirs]}), |s| {
        s.wait(0.5);
        let asked = Arc::new(Mutex::new(String::new()));
        let heard = asked.clone();
        *s.mind.asks.lock() = Some(Arc::new(move |_, text| { *heard.lock() = text.into(); None }));
        s.core.memory.settle();
        let asked = asked.lock().clone();
        assert!(asked.contains("whales") && !asked.contains("somebody else"), "{asked}");
    });
}
#[test]
fn forgetting_by_voice() {
    with(free(), |s| {
        let m = &s.core.memory;
        assert!(!m.remember("Ysolde is my editor").is_empty() && !m.remember("I write in Scrivener").is_empty());
        s.submit("forget about Ysolde");
        assert!(!m.shown().to_string().contains("Ysolde"));
        s.submit("forget about Marten");
        assert!(s.says().iter().any(|t| t == "I had nothing about that"));
        m.note("write a page about whales", "Done", "done", &[]);
        s.submit("don't remember that");
        let kept: Value = serde_json::from_slice(&std::fs::read(s.folder.join("data/memory.json")).unwrap()).unwrap();
        assert!(!kept.to_string().contains("whales"));
        s.submit("forget everything you know about me");
        assert_eq!((&m.shown()["about"], &m.shown()["habits"], s.ran().len()), (&json!([]), &json!([]), 0));
    });
}
#[test]
fn private_things_are_not_kept() {
    with(free(), |s| {
        for fact in ["my locker combination is 12 30 8", "the code for the shed is 4411", "my salary is 3000 a month", "I take antibiotics until Friday", "the wifi key is heron", "my pass is heron99"] {
            assert_eq!(s.core.memory.remember(fact), "", "{fact}");
        }
        assert!(!s.core.memory.remember("my favourite color combination is teal and grey").is_empty());
    });
}

// --- Settings
#[test]
fn only_what_exists() {
    with(free(), |s| {
        s.core.call("set", json!({"model": "opus", "fast": true, "background_model": "sonnet", "decider": "jev", "memory": false}));
        let cfg = || s.core.get(|s| Value::Object(s.cfg.clone()));
        assert_eq!(["model", "fast", "background_model", "decider", "memory"].map(|k| cfg()[k].clone()), [json!("opus"), json!(true), json!("sonnet"), json!("jev"), json!(false)]);
        for bad in [json!({"model": "gpt-2"}), json!({"fast": "yes"}), json!({"background_model": "haiku"}), json!({"decider": "x"}), json!({"memory": 1})] {
            let before = cfg();
            s.core.call("set", bad.clone());
            assert_eq!(cfg(), before, "{bad}");
        }
    });
}

// --- Waiting
#[test]
fn called_off_in_words() {
    with(json!({"screen": "Exporting"}), |s| {
        for text in ["stop waiting for that", "cancel the timer", "don't close it anymore", "never mind", "actually forget it", "no need to watch it"] {
            s.core.quiet.when("the export is done", "close the window", 0, "Exporter").unwrap();
            s.submit(text);
            assert!(s.core.quiet.watches().is_empty(), "{text}");
        }
        assert!(s.ran().is_empty());
    });
}
#[test]
fn other_words_leave_it() {
    with(json!({"screen": "Exporting"}), |s| {
        s.core.quiet.when("the export is done", "close the window", 0, "Exporter").unwrap();
        for text in ["don't send it", "close the other window", "open the calculator"] {
            s.submit(text);
            assert_eq!(s.core.quiet.watches().len(), 1, "{text}");
        }
        s.wait(quiet::RECENT);
        assert!(!s.core.quiet.unwait("never mind"));
    });
}
#[test]
fn does_not_answer_an_open_question() {
    // "send it", which came true, while they are asked something else
    with(json!({"screen": "Export finished", "true": "finished", "plans": [["tell", [["ask", "send “hello” to Mira", ""], ["end", "Done"]]]]}), |s| {
        s.core.quiet.when(EXPORT, "send it", 0, "Exporter").unwrap();
        s.submit("tell mira hello");
        assert!(s.core.get(|s| s.asking));
        s.wait(5.0);
        assert_eq!((s.ran().len(), s.core.get(|s| s.answered)), (1, None));
        s.core.answer(false);
        s.wait(1.0);
        assert_eq!(s.ran(), ["tell mira hello", "send it"]);
    });
}
#[test]
fn a_number_passes_its_limit() {
    let page = |price: &str| format!("text \"£32\"\ntext \"{price}\"\nbutton \"Sell all\"\nText in document \"Live\":\nLamp £32 MRLW shares {price} Sell all");
    with(json!({"screen": page("£148.10")}), |s| {
        // the button is there all along, so it is no sign
        s.core.quiet.when_sign("the MRLW share price goes over £150", "click Sell all", 1, "Live", dive_agent::Sign { shows: "Sell all", now: "£148.10" }).unwrap();
        for p in ["£149.10", "£150", "£147.31"] {
            s.w.now.lock()["screen"] = json!(page(p));
            s.wait(20.0);
            assert_eq!(s.ran().len(), 0, "{p}");
        }
        s.w.now.lock()["screen"] = json!(page("£150.20"));
        s.wait(1.0);
        assert_eq!(s.ran(), ["click Sell all"]);
        assert_eq!(s.all("agent", "who_for").len(), 0, "no model was asked");
    });
}
/// The price is gone again before the others in the room are done talking.
#[test]
fn others_talking_hold_up_nothing_that_was_ordered() {
    with(json!({"screen": "Exporting 40%", "true": "finished"}), |s| {
        s.core.quiet.when(EXPORT, "close the window", 1, "Editor").unwrap();
        s.wait(2.0);
        s.w.now.lock()["screen"] = json!("Export finished");
        for n in 1..12 {
            s.core.on_partial(&"so we went to the lake and it was lovely there I must say".split(' ').take(n).collect::<Vec<_>>().join(" "), false);
            s.wait(0.5);
        }
        assert_eq!(s.ran(), ["close the window"]);
    });
}
/// Eight seconds after "Hey Dive" nobody needs the name any more, and a long sentence that began within them ends after them.
#[test]
fn a_long_sentence_is_for_dive_when_it_began_in_time() {
    with(free(), |s| {
        said(s, "hey dive");
        let long = "somebody in the channel said that Dana has a new job title and number so put that in";
        let words: Vec<&str> = long.split(' ').collect();
        for n in 1..=words.len() {
            s.core.on_partial(&words[..n].join(" "), false);
            s.wait(0.6);
        }
        s.core.on_heard(long, false);
        s.wait(1.5);
        assert_eq!(s.ran().len(), 1, "{:?}", s.ran());
    });
}
#[test]
fn an_old_message_is_no_answer() {
    let old = "You: coming?\nSam: hello, 3 days ago";
    with(json!({"screen": old, "true": "Sam"}), |s| {
        s.core.quiet.when("Sam answers", "close it", 1, "Chat").unwrap();
        s.wait(60.0);
        assert_eq!((s.ran().len(), s.all("agent", "who_for").len()), (0, 0));
        s.w.now.lock()["screen"] = json!(format!("{old}\nSam: on my way"));
        s.wait(21.0);
        assert_eq!(s.ran(), ["close it"]);
        assert!(!s.all("agent", "who_for")[0].to_string().contains("3 days ago"));
    });
}
#[test]
fn a_closed_window() {
    with(json!({"gone": true}), |s| {
        s.core.quiet.when("the game is closed", "open the calculator", 1, "Game").unwrap();
        s.wait(2.0);
        assert_eq!(s.ran(), ["open the calculator"]);
        s.core.quiet.when("the export is done", "close it", 1, "Exporter").unwrap();
        s.wait(2.0);
        assert_eq!(s.ran().len(), 1);
        assert_eq!(s.says().last().unwrap(), "I stopped waiting for this: the export is done. Its window was closed");
    });
}
#[test]
fn a_time_is_kept_to_the_moment() {
    with(free(), |s| {
        let at = s.w.clock.now();
        s.core.quiet.when("ten minutes have passed", "open the calculator", 1, "Desk").unwrap();
        s.wait(601.0);
        let ran = &s.all("agent", "run")[0];
        assert!((ran[0].as_f64().unwrap() - (at - s.w.start) - 600.0).abs() < 0.01, "{ran}");
    });
}
#[test]
fn five_at_most_and_none_for_ever() {
    with(json!({"screen": "Exporting"}), |s| {
        for n in 0..quiet::WATCHES {
            s.core.quiet.when("the export is done", "close it", 1 + n as isize, "Exporter").unwrap();
        }
        assert_eq!(s.core.quiet.when("the export is done", "close it", 99, "Exporter").unwrap_err().to_string(), "already waiting for 5 things, which is the most");
        s.wait(quiet::LONGEST + 60.0);
        assert!(s.core.quiet.watches().is_empty() && s.ran().is_empty());
    });
}

// --- SmallOrNot
#[test]
fn small_is_what_needs_no_thought() {
    for text in ["open my email", "open the code editor", "scroll down a bit", "type hello there", "can you pause the music", "and also save it"] {
        assert!(hear::plainly_small(text), "{text}");
    }
    for text in ["make me a budget for next month", "refactor this function and add tests", "open my notes and rewrite them", "write a reply to Mira", "why is this red", "mute the lounge", "switch the porch to eco"] {
        assert!(!hear::plainly_small(text), "{text}");
    }
    with(free(), |s| {
        for text in ["make me a budget for next month", "I have to plan the team lunch and my head is empty", "Friday I guess", "I'm not sure about that"] {
            assert_eq!(s.core.level(text), "careful", "{text}");
        }
        for text in ["open the calculator", "click the second one", "make it louder", "louder"] {
            assert_eq!(s.core.level(text), "quick", "{text}");
        }
    });
}

// --- the talk key, from test_takeover.py
#[test]
fn a_tap_allows_and_holding_it_is_for_talking() {
    with(json!({"cfg": {"model": "haiku", "mode": "key"}, "plan": [["ask", "send it", ""], ["end", "It is sent."]]}), |s| {
        let (core, key) = (&s.core, KEY_CODES[0].1);
        let result = || s.core.get(|s| s.history.first().map(|h| h["status"].clone()));
        s.submit("tell mira");
        core.key(key, true);
        s.wait(0.1);
        core.key(key, false);
        s.wait(0.1);
        assert_eq!(result(), Some(json!("done")));
        // a combination with the talk key, such as Ctrl+C, is no yes
        s.submit("tell mira");
        core.key(key, true);
        core.types();
        s.wait(0.1);
        core.on_heard("yes", true);
        core.key(key, false);
        s.wait(0.1);
        assert!(core.get(|s| s.asking), "they only pressed Ctrl+C");
        core.submit("no");
        s.wait(0.1);
        s.submit("tell mira");
        core.key(key, true);
        s.wait(0.6);
        assert!(core.get(|s| s.asking));
        core.on_partial("no", true);
        assert_eq!(core.get(|s| s.state["heard"].clone()), "no");
        core.key(key, false);
        s.wait(0.05);
        assert!(core.get(|s| s.asking), "held longer, they are saying their answer");
        core.on_heard("No", true);
        s.wait(0.1);
        assert_eq!(result(), Some(json!("stopped")));
        let mic: Vec<Value> = s.all("ears", "listen").iter().map(|e| e[3].clone()).collect();
        assert_eq!(mic, [true, false, true, false, true, false]);
        core.set(|s| s.muted = true);
        s.submit("tell mira");
        assert!(core.get(|s| s.state["hint"].as_str().unwrap().contains("Hold")));
        core.submit("yeah go ahead");
        s.wait(0.1);
        assert_eq!(result(), Some(json!("done")));
    });
}

/// Without a decision model: who is busy with something else and names real work wants it done out of their way. A quick thing for the screen stays in front of them.
#[test]
fn next_to_what_they_do() {
    for yes in [
        "while I'm in a match, sort out my invoices", "while I play go through my mail and list what needs an answer", "Find me three quiet hotels in Porto while I finish this drawing", "I'm off to lunch, meanwhile put together the monthly report",
        "research standing desks without touching my mouse", "fill in the expense form on your own desktop", "while I'm in the shower can you compare the two phone plans", "in the meantime write up the meeting notes", "organise my downloads folder, don't use my screen",
        "Okay so while we eat, collect the prices of the five laptops",
    ] {
        assert!(quiet::beside(yes), "{yes}");
    }
    for no in [
        "mute Discord while I'm on the call", "scroll down slowly while I read", "play something calm while I work", "make the picture bigger without moving the text", "move this window out of my way", "wait while I check", "write this down while I talk",
        "while I'm here make a new folder", "make a note on the side", "type what I say while I dictate", "translate this sentence", "while we're at it make the title bold", "what did she say while I was away",
    ] {
        assert!(!quiet::beside(no), "{no}");
    }
}

#[test]
fn signs_in_for_the_background() {
    for (text, site) in [
        ("let me sign in to Notion for the background", "Notion"), ("sign in to Gmail in your browser", "Gmail"), ("log me in to google calendar for background work", "google calendar"), ("sign in for the background", ""), ("can you log into slack on your own desktop", "slack"),
    ] {
        let m = quiet::SIGN_IN.captures(text).unwrap_or_else(|| panic!("{text}"));
        assert_eq!(m.name("site").map_or("", |s| s.as_str()), site, "{text}");
    }
    for no in ["sign in to Gmail", "log in with my work account", "sign in and open the report"] {
        assert!(!quiet::SIGN_IN.is_match(no), "{no}");
    }
    assert!(quiet::YOUR_BROWSER.is_match("open your browser") && !quiet::YOUR_BROWSER.is_match("open the browser"));
    for (site, url) in [("", "about:blank"), ("Gmail", "https://mail.google.com"), ("hubspot", "https://www.hubspot.com"), ("app.example.org", "https://app.example.org"), ("Notion.", "https://www.notion.so")] {
        assert_eq!(quiet::address(site), url);
    }
}

#[test]
fn presses_only_what_is_there() {
    let page = "text \"Courier delivery slots open every few minutes\"\nbutton \"Refresh\"\n";
    assert!(!quiet::pressable("the slot appears", "click the delivery slot button", page));
    assert!(quiet::pressable("the slot appears", "click the delivery slot button", &format!("{page}button \"Claim 14:00 slot\"")));
    assert!(quiet::pressable("the slot appears", "click it", page) && quiet::pressable("the slot appears", "close the window", page));
    let done = "text \"Ready to download\"\nbutton \"Download report\"\n";
    assert!(quiet::pressable("the quarterly report export has finished", "grab the exported report file", done), "the button has a name of its own");
    assert!(!quiet::pressable("the export has finished", "click the save button", done) && !quiet::pressable("a delivery slot shows up", "claim the slot", done));
}
