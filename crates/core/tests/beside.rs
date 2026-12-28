//! They talk to Dive while it works: questions, drawings and small things are dealt with at once, and the task neither notices nor ends. On the made-up clock.
mod common;
use std::sync::Arc;

use common::{DEFAULTS, FakeHands, FakeMind, START, Stage, Virtual, stage_with};
use dive_core::{Clock, Sides};
use dive_types::{Value, json};
use parking_lot::Mutex;

/// The names Dive listens to are shared by the whole program, so one core at a time.
static ONE: Mutex<()> = Mutex::new(());
type Minds = Arc<Mutex<Vec<Arc<FakeMind>>>>;
fn with(talk: Value, f: impl FnOnce(&Stage, &Minds)) {
    let _one = ONE.lock();
    let minds = Minds::default();
    let made = minds.clone();
    let s = stage_with(Virtual::new(START), &DEFAULTS, &talk, Arc::new(Value::Null), Arc::new(|_, _| ()), |w, o| {
        let w = w.clone();
        o.sides = Some(Sides::Minds(Arc::new(move |id| {
            let mind = FakeMind::new(id, w.clone(), FakeHands::new(w.clone()));
            made.lock().push(mind.clone());
            mind
        })));
    });
    s.w.clock.sleep(0.5);
    f(&s, &minds);
    s.close();
}
fn wait(s: &Stage, secs: f64) {
    s.w.clock.sleep(secs)
}
fn all(s: &Stage, who: &str) -> Vec<Value> {
    s.w.log.lock().iter().filter(|e| e[1] == who).cloned().collect()
}
/// What this one was told, by its name: "run", "steer", "hear", ...
fn told(s: &Stage, who: &str, what: &str) -> Vec<String> {
    all(s, who).iter().filter(|e| e[2] == what).map(|e| e[3].as_str().unwrap_or("").to_string()).collect()
}
/// Every state sent so far, as (seconds since the start, the state).
fn states(s: &Stage) -> Vec<(f64, Value)> {
    s.w.log.lock().iter().filter(|e| e[1] == "send" && e[2]["type"] == "state").map(|e| (e[0].as_f64().unwrap(), e[2].clone())).collect()
}
fn shown(s: &Stage, phase: &str, text: &str) -> Vec<(f64, Value)> {
    states(s).into_iter().filter(|(_, m)| m["phase"] == phase && m["text"] == text).collect()
}
/// The steps of the task and when they came.
fn steps(s: &Stage) -> Vec<(f64, String)> {
    s.w.log.lock().iter().filter(|e| e[1] == "send" && e[2]["type"] == "step").map(|e| (e[0].as_f64().unwrap(), e[2]["step"]["text"].as_str().unwrap().to_string())).collect()
}
fn now(s: &Stage) -> f64 {
    s.w.clock.now() - START
}
/// Eight steps in twelve seconds, and the other things they say meanwhile.
fn talk() -> Value {
    let task: Vec<Value> = (1..=8).map(|n| json!(["do", 1.5, format!("Type line {n}"), "type"])).chain([json!(["end", "All eight lines are in."])]).collect();
    json!({"cfg": {"mode": "open"}, "judge": [["", "yes"]], "plans": [
        ["fill in", task],
        ["capital of peru", [["do", 0.6, "Lima", "say"], ["end", "Lima"]]],
        ["circle", [["mark"], ["do", 0.5, "Circle the total", "mark"], ["end", "Done"]]],
        ["open the calculator", [["do", 0.7, "Open calculator", "open"], ["do", 0.4, "Type 12", "type"], ["end", "Done"]]],
        ["empty the bin", [["ask", "empty the bin", ""], ["do", 0.2, "Empty it", "click"], ["end", "Done"]]],
        ["rename", [["pass", false]]], ["is a number", [["pass", true]]],
        ["bake", [["do", 9.0, "Look it up", "search"], ["end", "At 180 degrees."]]], ["boil", [["do", 9.0, "Look it up", "search"], ["end", "Eight minutes."]]],
    ], "plan": [["do", 0.4, "Do it", "click"], ["end", "Done"]]})
}
const TASK: &str = "dive fill in the order form with the addresses from my list";
/// The same task without a word said to it.
fn undisturbed() -> Vec<(f64, String)> {
    let mut out = vec![];
    with(talk(), |s, _| {
        s.core.submit(TASK);
        wait(s, 16.0);
        out = steps(s);
        assert_eq!(shown(s, "say", "All eight lines are in.").len(), 1);
    });
    assert_eq!(out.len(), 8);
    out
}

#[test]
fn a_question_is_answered_while_the_task_goes_on() {
    let alone = undisturbed();
    with(talk(), |s, minds| {
        s.core.submit(TASK);
        wait(s, 2.0);
        s.say("dive what's the capital of Peru", false);
        wait(s, 0.8);
        let answer = shown(s, "say", "Lima");
        assert!(!answer.is_empty(), "no answer: {:#?}", states(s));
        assert_eq!(told(s, "side1", "run"), ["what's the capital of Peru"]);
        assert!(minds.lock()[0].s.lock().brief.contains("fill in the order form"), "it knows what goes on");
        wait(s, 14.0);
        assert_eq!(steps(s), alone, "the task was held up");
        for what in ["steer", "hear", "tentative", "stop"] { assert!(told(s, "agent", what).is_empty(), "{what}: {:?}", told(s, "agent", what)) }
        assert!(!all(s, "agent").iter().any(|e| e[2] == "speaking" && e[3] == true), "the task was told to wait for more words");
        // the answer stays long enough to be read, with the task below it, and then the task is back
        let answer = shown(s, "say", "Lima");
        let (first, last) = (answer[0].0, shown(s, "say", "Lima").last().unwrap().0);
        let after = states(s).into_iter().find(|(t, m)| *t > last && m["phase"] != "say").unwrap();
        assert!((3.9..4.2).contains(&(after.0 - first)), "{first} to {}", after.0);
        assert_eq!((&after.1["phase"], after.1["running"] == true), (&json!("working"), true));
        assert!(answer.iter().all(|(_, m)| m["under"]["text"].as_str().is_some_and(|t| t.starts_with("Type line"))));
        assert!(answer.len() > 1 && answer.first().unwrap().1["under"] != answer.last().unwrap().1["under"], "the line below does not move on");
        // and the end of the task is told as always
        assert_eq!(shown(s, "say", "All eight lines are in.").len(), 1);
        assert!(told(s, "agent", "heard beside")[0].contains("Lima"), "the task's own conversation knows of it afterwards");
        let history: Vec<Value> = s.core.get(|s| s.history.iter().map(|h| h["result"].clone()).collect());
        assert_eq!(history, ["All eight lines are in.", "Lima"]);
    });
}
#[test]
fn which_model_is_said_at_once_and_by_nobody_else() {
    with(talk(), |s, _| {
        s.core.submit("what model are you");
        assert_eq!(shown(s, "say", &s.core.which_model()).len(), 1);
        assert!(s.core.which_model().contains("Haiku 5.5"));
        wait(s, 9.0);
        s.core.submit(TASK);
        wait(s, 1.0);
        let before = now(s);
        s.say("dive what model are you", false);
        let told_at = shown(s, "say", &s.core.which_model()).into_iter().find(|x| x.0 > before).expect("an answer").0;
        assert!(told_at - before < 5.0 * 0.27 + 0.5, "{}", told_at - before);
        assert!(all(s, "side1").iter().all(|e| e[2] != "run") && all(s, "agent").iter().filter(|e| e[2] == "run").count() == 1);
        assert!(s.core.get(|s| s.running));
    });
}
/// Which model it is needs nobody, so that line may come in the same moment as another answer. Neither takes the other's place for good.
#[test]
fn two_answers_at_the_same_moment_are_both_read() {
    let alone = undisturbed();
    with(talk(), |s, _| {
        s.core.submit(TASK);
        wait(s, 3.0);
        s.core.submit("what's the capital of Peru");
        while shown(s, "say", "Lima").is_empty() { wait(s, 0.02) }
        s.core.submit("what model are you");
        wait(s, 8.0);
        let mut said: Vec<(f64, String)> = states(s).into_iter().filter(|(_, m)| m["phase"] == "say").map(|(at, m)| (at, m["text"].as_str().unwrap().to_string())).collect();
        said.dedup_by(|a, b| a.1 == b.1);
        assert_eq!(said.iter().map(|x| x.1.as_str()).collect::<Vec<_>>(), ["Lima", &s.core.which_model(), "Lima"]);
        assert!(said[2].0 - said[1].0 > 1.4, "{said:?}");
        wait(s, 8.0);
        assert_eq!(steps(s), alone, "the task noticed nothing");
    });
}
#[test]
fn a_drawing_comes_while_the_task_goes_on() {
    let alone = undisturbed();
    with(talk(), |s, minds| {
        s.core.submit(TASK);
        wait(s, 2.0);
        s.say("dive circle the total for me", false);
        wait(s, 0.3);
        assert!(s.w.log.lock().iter().any(|e| e[1] == "cue" && e[2] == "mark"), "nothing was drawn");
        wait(s, 14.0);
        assert_eq!(steps(s), alone);
        assert_eq!(minds.lock().len(), 1);
        let done = shown(s, "done", "Done");
        assert!(!done.is_empty() && done.last().unwrap().0 - done[0].0 < 1.5, "{done:?}");
        assert!(all(s, "agent").iter().any(|e| e[2] == "ink"), "the task's conversation does not know of the drawing");
    });
}
#[test]
fn another_thing_is_done_beside_it() {
    let alone = undisturbed();
    with(talk(), |s, _| {
        s.core.submit(TASK);
        wait(s, 2.0);
        s.say("dive open the calculator and type twelve", false);
        wait(s, 0.3);
        assert_eq!(told(s, "side1", "run").len(), 1);
        wait(s, 14.0);
        assert_eq!(steps(s), alone, "steps of the one were counted to the other");
        let shown = shown(s, "working", "Open calculator");
        assert!(shown.iter().any(|x| x.1["kind"] == "open" && !x.1["under"].is_null()));
    });
}
#[test]
fn what_is_about_the_task_goes_to_the_task() {
    with(talk(), |s, minds| {
        s.core.submit(TASK);
        wait(s, 2.0);
        s.say("no use the work address", false);
        wait(s, 0.5);
        assert_eq!(told(s, "agent", "steer").len(), 1);
        s.say("dive and then send it", false);
        wait(s, 0.5);
        assert_eq!(told(s, "agent", "hear").len(), 1);
        assert!(minds.lock().iter().all(|m| told(s, &format!("side{}", m.id), "run").is_empty()));
    });
}
#[test]
fn words_put_beside_by_mistake_come_back_to_the_task() {
    for (text, how) in [("dive rename the last field", "hear"), ("dive check the last field is a number", "steer")] {
        with(talk(), |s, _| {
            s.core.submit(TASK);
            wait(s, 2.0);
            s.say(text, false);
            wait(s, 1.0);
            assert_eq!(told(s, "agent", how), [text.strip_prefix("dive ").unwrap()], "{:?}", all(s, "agent"));
            assert_eq!(s.core.get(|s| s.history.len()), 0);
        });
    }
}
#[test]
fn no_the_other_one_is_about_the_last_thing() {
    with(talk(), |s, minds| {
        s.core.submit(TASK);
        wait(s, 1.0);
        s.say("dive circle the total for me", false);
        s.say("no the other one", false);
        wait(s, 0.5);
        assert_eq!((told(s, "side1", "run").len(), minds.lock().len()), (2, 1), "the same conversation, which knows what \"other\" means");
        assert!(told(s, "agent", "steer").is_empty());
    });
}
#[test]
fn a_question_beside_the_task_is_answered_there() {
    let alone = undisturbed();
    with(talk(), |s, _| {
        s.core.submit(TASK);
        wait(s, 1.0);
        s.core.submit("dive can you empty the bin");
        wait(s, 0.6);
        assert!(s.core.get(|s| s.asking), "{:#?}", states(s));
        assert_eq!(states(s).last().unwrap().1["phase"], "asking");
        wait(s, 3.0);
        assert_eq!(states(s).last().unwrap().1["phase"], "asking", "a step of the task came in front of the question");
        s.say("yes", false);
        wait(s, 0.1);
        assert!(!s.core.get(|s| s.asking));
        wait(s, 14.0);
        assert!(s.core.get(|s| s.history.iter().any(|h| h["command"].as_str().unwrap().contains("bin") && h["status"] == "done")));
        assert_eq!(steps(s), alone);
    });
}
/// "May I ...?" is open, and they say something else: that is dealt with, and the question is still there for their answer.
#[test]
fn an_open_question_does_not_keep_them_from_asking() {
    let mut talk = talk();
    let task = json!(["send the invoice", [["do", 0.5, "Open the invoice", "click"], ["ask", "send it to Tidewater", ""], ["do", 0.3, "Click Send", "click"], ["end", "It is sent."]]]);
    talk["plans"].as_array_mut().unwrap().insert(0, task);
    talk["replies"] = json!([["capital of peru", "apart"], ["how much is it", "answer: 225 pounds"], ["brother", "other"], ["to the other address", "change"]]);
    let line = |s: &Stage| states(s).last().map(|x| (x.1["phase"].as_str().unwrap().to_string(), x.1["hint"].as_str().unwrap().to_string())).unwrap();
    let hint = "Say yes or no, or what to change";
    with(talk.clone(), |s, minds| {
        s.core.submit("dive send the invoice");
        wait(s, 1.5);
        assert_eq!(line(s), ("asking".into(), hint.into()));
        s.say("dive what model are you", false);
        assert_eq!(line(s), ("asking".into(), s.core.which_model()));
        wait(s, 9.0);
        assert_eq!(line(s), ("asking".into(), hint.into()), "the answer goes away again");
        s.say("dive what's the capital of Peru", false);
        wait(s, 1.6);
        assert_eq!(line(s), ("asking".into(), "Lima".into()));
        assert_eq!(told(s, "side1", "run"), ["what's the capital of Peru"]);
        s.say("dive circle the total for me", false);
        wait(s, 0.6);
        assert!(s.w.log.lock().iter().any(|e| e[1] == "cue" && e[2] == "mark"), "nothing was drawn");
        s.say("dive how much is it", false);
        wait(s, 0.5);
        assert_eq!(line(s), ("asking".into(), "225 pounds".into()), "that was about the step");
        s.say("my brother is coming over", false);
        wait(s, 0.5);
        assert_eq!((minds.lock().len(), told(s, "side1", "run").len()), (1, 2));
        assert!(s.core.get(|s| s.asking && s.running), "it was open for {} s", now(s));
        assert!(told(s, "agent", "steer").is_empty());
        s.say("yes", false);
        wait(s, 2.0);
        assert_eq!(shown(s, "say", "It is sent.").len(), 1);
    });
    // typed words are understood like spoken ones, and a change is still one
    with(talk, |s, _| {
        s.core.submit("dive send the invoice");
        wait(s, 1.5);
        s.core.submit("what's the capital of Peru");
        wait(s, 1.6);
        assert_eq!(line(s), ("asking".into(), "Lima".into()));
        s.core.submit("send it to the other address");
        wait(s, 1.2);
        assert_eq!(told(s, "agent", "steer"), ["send it to the other address"]);
    });
}
#[test]
fn stop_stops_everything() {
    with(talk(), |s, _| {
        s.core.submit(TASK);
        wait(s, 1.0);
        s.core.submit("how long do I bake bread");
        wait(s, 1.0);
        s.say("stop", false);
        wait(s, 0.1);
        assert!(!s.core.get(|s| s.at_work()));
    });
}
#[test]
fn one_after_the_other_when_there_are_many() {
    with(talk(), |s, minds| {
        s.core.submit(TASK);
        wait(s, 1.0);
        s.core.submit("how long do I bake bread");
        wait(s, 0.2);
        s.core.submit("how long do I boil an egg");
        wait(s, 0.2);
        s.core.submit("what's the capital of Peru");
        wait(s, 30.0);
        assert_eq!(minds.lock().len(), 2);
        assert_eq!(told(s, "side2", "run"), ["how long do I boil an egg", "what's the capital of Peru"], "one after the other");
        let phases: Vec<Value> = states(s).into_iter().filter(|x| x.1["phase"] == "say").map(|x| x.1["text"].clone()).collect();
        assert!(["At 180 degrees.", "Eight minutes.", "Lima", "All eight lines are in."].iter().all(|t| phases.contains(&json!(t))), "{phases:?}");
        // each was there long enough to be read
        for text in ["At 180 degrees.", "Eight minutes.", "Lima", "All eight lines are in."] {
            let at = shown(s, "say", text)[0].0;
            let next = states(s).into_iter().find(|x| x.0 > at && x.1["text"] != text).unwrap();
            assert!(next.0 - at >= 1.45, "{text}: {}", next.0 - at);
        }
    });
}
#[test]
fn it_answers_after_the_task_has_ended_too() {
    with(talk(), |s, _| {
        s.core.submit(TASK);
        wait(s, 8.0);
        s.core.submit("how long do I bake bread");
        wait(s, 25.0);
        let (end, answer) = (shown(s, "say", "All eight lines are in."), shown(s, "say", "At 180 degrees."));
        assert!(!end.is_empty() && !answer.is_empty() && answer[0].0 - end[0].0 >= 1.45, "{end:?} {answer:?}");
        assert_eq!(states(s).last().unwrap().1["phase"], "idle");
    });
}
#[test]
fn conversations_beside_it_do_not_stay_for_ever() {
    with(talk(), |s, minds| {
        s.core.submit(TASK);
        wait(s, 1.0);
        s.core.submit("what's the capital of Peru");
        wait(s, 60.0);
        assert_eq!(s.core.get(|s| s.lanes.len()), 1);
        wait(s, 80.0);
        assert_eq!((s.core.get(|s| s.lanes.len()), told(s, "side1", "close").len()), (0, 1));
        s.core.submit(TASK);
        wait(s, 1.0);
        s.core.submit("what's the capital of Peru");
        wait(s, 2.0);
        s.core.change(json!({"model": "sonnet"}).as_object().unwrap().clone());
        assert_eq!((s.core.get(|s| s.lanes.len()), minds.lock().len()), (0, 2), "it would answer with the old model");
    });
}
#[test]
fn the_mouse_is_theirs_when_they_ask_for_it() {
    with(talk(), |s, _| {
        s.w.now.lock()["hwnd"] = json!(7);
        s.core.submit(TASK);
        wait(s, 1.0);
        s.say("dive give me my mouse back", false);
        assert_eq!(s.core.theirs.aside(), 7);
        assert!(all(s, "side1").iter().all(|e| e[2] != "run"));
        assert!(states(s).iter().any(|x| x.1["phase"] == "say" && x.1["text"].as_str().unwrap().contains("the mouse is yours")));
        assert!(s.core.get(|s| s.running) && told(s, "agent", "stop").is_empty());
    });
}
/// Another program has something done in the background, and it is over when this returns.
fn gives(s: &Stage) {
    s.core.set(|s| s.cfg.insert("agents".into(), json!(true)));
    s.w.now.lock()["jobs"] = json!([[["end", 0.3, "done", "Sent to all", []]]]);
    s.core.for_agent("codex", "start_task", &json!({"task": "send the plan to everybody"})).unwrap();
    wait(s, 1.0);
    assert_eq!(s.core.get(|s| s.history[0]["by"].clone()), "codex");
}
/// The one beside the task hears which task is over, and that is theirs.
#[test]
fn the_task_of_a_program_is_not_the_one_before() {
    with(talk(), |s, minds| {
        s.core.submit("open the calculator");
        wait(s, 0.3);
        s.core.submit("empty the bin");
        wait(s, 2.0);
        assert!(s.core.get(|s| s.asking && !s.running), "the one beside it asks, and the task is over");
        gives(s);
        s.say("dive what's the capital of Peru", false);
        wait(s, 1.0);
        let briefs: Vec<String> = minds.lock().iter().map(|m| m.s.lock().brief.clone()).collect();
        assert!(briefs.last().unwrap().starts_with("The task before this is over: \"open the calculator\""), "{briefs:?}");
    });
}
/// "Don't save the headline" is about the task in which something was to be saved, whatever another program had done since.
#[test]
fn a_correction_goes_past_the_task_of_a_program() {
    with(talk(), |s, _| {
        s.core.submit("make the headline red and save it");
        wait(s, 2.0);
        gives(s);
        s.w.now.lock()["front"] = json!(["Letter", []]);
        s.w.now.lock()["left"] = json!(9);
        s.say("dive don't save the headline", false);
        wait(s, 2.0);
        assert!(all(s, "hands").iter().any(|e| e[2] == "begin in" && e[3] == 9), "{:?}", all(s, "hands"));
    });
}
/// They write a letter by now, and "no, put it back" is not about that.
#[test]
fn a_correction_goes_back_to_where_the_task_was() {
    let begun = |s: &Stage| all(s, "hands").into_iter().filter(|e| e[2] == "begin in").map(|e| e[3].clone()).collect::<Vec<_>>();
    let mut talk = talk();
    talk["judge"] = json!([["put it back", "dive"]]);
    with(talk, |s, _| {
        s.core.submit("make the headline red");
        wait(s, 2.0);
        s.w.now.lock()["front"] = json!(["Letter", []]);
        s.w.now.lock()["left"] = json!(9);
        s.say("dive write a poem about the sea", false);
        wait(s, 2.0);
        assert!(begun(s).is_empty(), "that is for the window in front");
        s.say("hm no, put it back how it was", false);
        wait(s, 2.0);
        assert_eq!(begun(s), [9]);
        let runs: Vec<Value> = all(s, "agent").into_iter().filter(|e| e[2] == "run").collect();
        assert_eq!((runs.len(), &runs[2][4]), (3, &Value::Null), "it had a look at the letter: {runs:?}");
        assert!(told(s, "agent", "guess").iter().all(|g| !g.contains("put it back")), "{:?}", told(s, "agent", "guess"));
    });
}
#[test]
fn escape_is_for_their_own_window_too() {
    // in a game it is a key like any other, however often they press it
    for (aside, times, game, stops) in [(0, 1, false, true), (7, 1, false, false), (7, 2, false, true), (7, 2, true, false), (0, 1, true, true)] {
        with(talk(), |s, _| {
            s.core.submit(TASK);
            wait(s, 1.0);
            s.w.now.lock()["aside"] = json!(aside);
            s.w.now.lock()["filled"] = json!(game);
            for _ in 0..times {
                s.core.key(0x1B, true);
                wait(s, 0.1);
                s.core.key(0x1B, false);
                wait(s, 0.1);
            }
            assert_eq!(s.core.get(|s| s.running), !stops, "aside {aside}, {times} times, game {game}");
        });
    }
}
