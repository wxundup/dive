//! What Dive says is typed on the screen, stays as long as somebody reads it, and changes when they say how. On the made-up clock.
mod common;
use std::sync::Arc;

use common::{DEFAULTS, START, Stage, Virtual, stage_with};
use dive_agent::Writing;
use dive_core::Clock;
use dive_core::fonts::Came;
use dive_glass::notes::{Do, Note, Place, Style, has_font};
use dive_types::{Value, json};
use parking_lot::Mutex;

/// The names Dive listens to are shared by the whole program, so one core at a time.
static ONE: Mutex<()> = Mutex::new(());
type Screen = Mutex<Vec<Note>>;
fn with(talk: Value, linger: f64, f: impl FnOnce(&Stage, &Screen)) { with_fonts(talk, linger, |n| if has_font(n) { Came::There } else { Came::No }, f) }
fn with_fonts(talk: Value, linger: f64, fonts: fn(&str) -> Came, f: impl FnOnce(&Stage, &Screen)) {
    let _one = ONE.lock();
    let screen = Arc::new(Screen::default());
    let pen = screen.clone();
    let s = stage_with(Virtual::new(START), &DEFAULTS, &talk, Arc::new(Value::Null), Arc::new(|_, _| ()), |_, o| {
        let was = o.on_cue.clone();
        o.linger = linger;
        o.pc.as_mut().expect("a made-up PC").fonts = Arc::new(move |all| all.iter().map(|n| fonts(n)).collect());
        o.on_cue = Arc::new(move |m| {
            let mut all = pen.lock();
            match &m.note {
                Some(Do::Write(n)) => if let Some(old) = all.iter_mut().find(|o| o.id == n.id) { *old = n.clone() } else { all.push(n.clone()) },
                Some(Do::Off(id)) => all.retain(|n| n.id != *id),
                Some(Do::Clear) => all.clear(),
                None => {}
            }
            drop(all);
            was(m)
        });
    });
    s.w.clock.sleep(0.5);
    f(&s, &screen);
    s.close();
}
fn wait(s: &Stage, secs: f64) {
    s.w.clock.sleep(secs)
}
fn texts(screen: &Screen) -> Vec<String> {
    screen.lock().iter().map(|n| n.text.clone()).collect()
}
fn only(screen: &Screen) -> Note {
    let all = screen.lock();
    assert_eq!(all.len(), 1, "{all:?}");
    all[0].clone()
}
/// How often the model was asked.
fn runs(s: &Stage) -> usize {
    s.w.log.lock().iter().filter(|e| e[1] == "agent" && e[2] == "run").count()
}
fn last_state(s: &Stage) -> Value {
    s.core.get(|s| s.state.clone())
}
/// Peru, then Chile, then a question, a thing done in an app, and something small.
fn talk() -> Value {
    json!({"ears": true, "plans": [["hours", [["card", "Tuesday was the longest.", {"title": "Hours", "text": "Tuesday was the longest.", "view": {"kind": "bars"}}]]], ["report", [["card", "a ".repeat(300), {"title": "Long"}]]], ["peru", [["end", "Lima"]]], ["chile", [["end", "Santiago"]]], ["mail", [["end", "Send it to Ann?"]]], ["title", [["do", 0.3, "Type “Plan”", "type"], ["end", "The title is in."]]], ["scroll", [["do", 0.2, "Scroll", "scroll"], ["end", "Done"]]], ["open", [["do", 0.2, "Open Notepad", "open"], ["end", "Done"]]], ["fancier", [["do", 0.5, "Change the words", "overlay"], ["do", 3.0, "Click Save", "click"], ["end", "Done"]]]],
        "plan": [["end", "Done"]], "judge": [["", "dive"]]})
}

#[test]
fn an_answer_is_typed_and_goes_when_the_next_one_comes() {
    with(talk(), 0.0, |s, screen| {
        s.core.submit("what is the capital of peru");
        wait(s, 0.5);
        assert_eq!(only(screen).text, "Lima");
        assert_eq!(last_state(s)["written"], true);
        wait(s, 6.0);
        assert_eq!(last_state(s)["phase"], "idle", "nothing else is said about it");
        assert_eq!(texts(screen), ["Lima"], "and it stands there");
        s.core.submit("and of chile");
        wait(s, 0.5);
        assert_eq!(texts(screen), ["Santiago"]);
        wait(s, 13.0);
        assert!(screen.lock().is_empty(), "read long ago");
    });
}
#[test]
fn what_has_not_been_read_stays_a_moment_longer() {
    with(talk(), 0.0, |s, screen| {
        s.core.submit("what is the capital of peru");
        wait(s, 0.4);
        s.core.submit("and of chile");
        wait(s, 0.4);
        assert_eq!(texts(screen), ["Lima", "Santiago"]);
        wait(s, 3.0);
        assert_eq!(texts(screen), ["Santiago"]);
    });
}
#[test]
fn the_words_of_a_picture_stand_below_it_as_long_as_it_is_on_show() {
    with(talk(), 0.0, |s, screen| {
        s.core.submit("show my hours");
        wait(s, 0.5);
        let n = only(screen);
        assert_eq!((n.text.as_str(), n.place, &last_state(s)["written"]), ("Tuesday was the longest.", Place::Under, &json!(true)));
        s.say("make it bigger", false);
        wait(s, 120.0);
        assert!(only(screen).style.points() > 25.0, "{:?}", last_state(s));
        assert_eq!(last_state(s)["card"]["title"], "Hours");
        s.core.dismiss();
        assert!(screen.lock().is_empty());
        s.core.submit("show my hours");
        wait(s, 5.0);
        s.core.submit("open notepad");
        wait(s, 1.0);
        assert!(screen.lock().is_empty(), "they have moved on");
        s.core.submit("give me the report");
        wait(s, 1.0);
        let n = only(screen);
        assert!(n.text.ends_with("Click me to read all of it") && n.text.len() < 400, "half a page is read in the window: {}", n.text);
    });
}
#[test]
fn a_question_goes_with_its_answer_and_scrolling_leaves_an_answer_alone() {
    with(talk(), 0.0, |s, screen| {
        s.core.submit("answer that mail");
        wait(s, 5.0);
        assert_eq!(texts(screen), ["Send it to Ann?"]);
        s.core.submit("open notepad instead");
        wait(s, 0.4);
        assert!(screen.lock().is_empty());
        s.core.submit("what is the capital of peru");
        wait(s, 5.0);
        s.core.submit("scroll down");
        wait(s, 1.0);
        assert_eq!(texts(screen), ["Lima"], "they are still reading");
        s.core.submit("open notepad");
        wait(s, 1.0);
        assert!(screen.lock().is_empty(), "they have moved on");
        s.core.submit("what is the capital of peru");
        wait(s, 5.0);
        s.core.submit("make that look fancier and save the page");
        wait(s, 1.5);
        assert_eq!(texts(screen), ["Lima"], "the model is changing it");
        wait(s, 3.0);
        assert!(screen.lock().is_empty(), "now it is doing something else");
    });
}
#[test]
fn it_changes_as_they_say_without_a_model() {
    with(talk(), 0.0, |s, screen| {
        s.core.submit("what is the capital of peru");
        wait(s, 1.0);
        let (asked, id) = (runs(s), only(screen).id);
        let say = |text: &str| { s.say(text, false); wait(s, 0.2); };
        say("make it red");
        assert_eq!(only(screen).style.color.as_deref(), Some("red"));
        say("way bigger");
        let big = only(screen).style.points();
        assert!(big >= 40.0, "{big}");
        say("and in handwriting on a white background");
        let n = only(screen);
        assert_eq!((n.style.font.as_deref(), n.style.paper.as_deref(), n.style.color.as_deref(), n.id), (Some("handwriting"), Some("white"), Some("red"), id), "one thing after the other");
        say("make the background black");
        assert_eq!(only(screen).style.paper.as_deref(), Some("black"), "after all that it can only mean these words");
        say("put it at the top left");
        assert_eq!(only(screen).place, Place::Side("top left".into()));
        say("move it down a bit");
        assert!(matches!(only(screen).place, Place::By(x, y) if x == 0.0 && y > 0.0));
        say("make it bold");
        assert!(only(screen).place == Place::Free && only(screen).style.bold, "it stays where it was moved to: {:?}", only(screen));
        assert_eq!(runs(s), asked, "nobody had to be asked");
        // the next answer looks the same, until they want it as it was
        wait(s, 5.0);
        s.core.submit("and of chile");
        wait(s, 0.5);
        assert_eq!(only(screen).style.color.as_deref(), Some("red"));
        say("back to normal");
        assert_eq!(only(screen).style, Style::default());
        assert!(s.w.log.lock().iter().any(|e| e[1] == "agent" && e[2] == "aside" && e[3].as_str().is_some_and(|t| t.contains("make it red"))), "the model is told of it");
    });
}
#[test]
fn away_and_back() {
    with(talk(), 0.0, |s, screen| {
        s.core.submit("what is the capital of peru");
        wait(s, 1.0);
        s.say("get rid of that", false);
        wait(s, 0.2);
        assert!(screen.lock().is_empty());
        s.say("bring it back", false);
        wait(s, 0.2);
        assert_eq!(texts(screen), ["Lima"]);
        s.core.unwrite(only(screen).id);
        assert!(screen.lock().is_empty(), "closed with the button");
        s.say("make that bigger", true); // also while a talk is open, when the window could be meant
        wait(s, 0.2);
        assert!(only(screen).style.points() > 25.0, "it had only just gone");
        s.core.clicked_through(only(screen).id);
        assert!(screen.lock().is_empty(), "they wanted to see what is below it");
    });
}
#[test]
fn it_may_mean_something_else() {
    with(talk(), 0.0, |s, screen| {
        s.core.submit("write the title");
        wait(s, 1.5);
        assert_eq!(texts(screen), ["The title is in."]);
        let asked = runs(s);
        // the title in the document, most likely. The model finds out
        s.say("make it bigger", false);
        wait(s, 0.5);
        assert_eq!(runs(s), asked + 1);
        for (first, then) in [("answer that mail", "move it to the left"), ("what is the capital of peru", "make the background blue")] {
            s.core.submit(first);
            wait(s, 1.0);
            let asked = runs(s);
            s.say(then, false);
            wait(s, 0.5);
            assert_eq!(runs(s), asked + 1, "{then}");
        }
        s.core.submit("what is the capital of peru");
        wait(s, 1.0);
        let asked = runs(s);
        s.say("white background", false);
        wait(s, 0.3);
        assert_eq!((runs(s), only(screen).style.paper.as_deref()), (asked, Some("white")), "nothing else has just been put there");
        s.say("make your text bigger", false);
        wait(s, 0.3);
        assert_eq!(runs(s), asked, "that can only mean Dive's");
        assert!(only(screen).style.points() > 25.0);
    });
}
#[test]
fn from_now_on_is_kept() {
    with(talk(), 0.0, |s, screen| {
        s.core.submit("always write your answers in blue and bigger");
        wait(s, 0.3);
        assert_eq!(texts(screen), ["Like this from now on"]);
        let saved: Value = serde_json::from_slice(&std::fs::read(s.folder.join("config.json")).unwrap()).unwrap();
        assert_eq!((&saved["writing"]["color"], saved["writing"]["size"].as_f64().unwrap() > 25.0), (&json!("blue"), true), "{saved}");
        wait(s, 900.0);
        s.core.submit("what is the capital of peru");
        wait(s, 0.4);
        assert_eq!(only(screen).style.color.as_deref(), Some("blue"));
        s.core.submit("write your text normal again");
        wait(s, 0.3);
        assert_eq!(only(screen).style, Style::default());
        assert!(s.core.get(|s| s.cfg["writing"].is_null()));
    });
}
#[test]
fn a_font_that_is_not_there() {
    with(talk(), 0.0, |s, screen| {
        s.core.submit("what is the capital of peru");
        wait(s, 1.0);
        s.say("put it in the wobbly bobbly font", false);
        wait(s, 0.3);
        assert_eq!(texts(screen), ["Lima", "I can’t find a font called Wobbly Bobbly"]);
        assert_eq!(runs(s), 1);
    });
}
#[test]
fn each_font_in_its_own_letters() {
    let fonts = |n: &str| match n { "Futura" => Came::Like("Jost".into()), "Wobbly" => Came::No, _ => Came::There };
    with_fonts(talk(), 0.0, fonts, |s, screen| {
        let told = s.core.write(Writing { text: Some("Caption fonts\n- Futura\n- Ubuntu\n- Wobbly".into()), font: Some("each".into()), ..Default::default() }).unwrap_err().to_string();
        assert!(told.contains("no font called Wobbly") && !told.contains("Caption") && !told.contains("Ubuntu"), "{told}");
        let n = only(screen);
        assert_eq!((n.text.as_str(), n.style.font.as_deref()), ("Caption fonts\n- Futura (Jost, a look-alike)\n- Ubuntu\n- Wobbly", Some("each")));
        // one more, and what was explained is not explained twice
        s.core.write(Writing { n: Some(n.id), text: Some("- Futura (Jost, a look-alike)\n- Lobster".into()), ..Default::default() }).unwrap();
        assert_eq!(only(screen).text, "- Futura (Jost, a look-alike)\n- Lobster");
    });
}
#[test]
fn a_list_stays_and_is_ticked_off() {
    with(talk(), 0.0, |s, screen| {
        s.core.write(Writing { text: Some("Before Friday:\n- Book the room\n- Mail Ann".into()), ..Default::default() }).unwrap();
        let id = only(screen).id;
        assert_eq!(s.core.get(|s| s.written.all.len()), 1);
        for what in ["what is the capital of peru", "open notepad"] {
            s.core.submit(what);
            wait(s, 70.0);
        }
        assert_eq!(only(screen).id, id, "it stays as long as they need it");
        s.core.clicked_through(id);
        s.core.write(Writing { n: Some(id), done: Some(vec![0]), ..Default::default() }).unwrap();
        assert_eq!(only(screen).ticks, [1], "the headline is no point of the list");
        wait(s, 60.0);
        s.core.write(Writing { n: Some(id), done: Some(vec![0, 1]), ..Default::default() }).unwrap();
        wait(s, 5.0);
        assert_eq!(only(screen).ticks, [1, 2], "they see that all of it is done");
        wait(s, 15.0);
        assert!(screen.lock().is_empty(), "and then it goes");
        assert!(s.core.write(Writing { n: Some(id), color: Some("red".into()), ..Default::default() }).unwrap_err().to_string().contains("nothing with n"));
        let told = s.core.write(Writing { text: Some("x".into()), font: Some("wobbly bobbly".into()), color: Some("hot pink".into()), paper: Some("plaid".into()), ..Default::default() }).unwrap_err().to_string();
        assert!(told.contains("no font called wobbly bobbly is to be had") && told.contains("plaid is no color"), "{told}");
        assert_eq!(only(screen).style, Style { color: Some("#ff2c84".into()), ..Default::default() }, "the rest of it is there");
    });
}
#[test]
fn it_goes_on_listening_without_the_name() {
    let heard_after = |linger: f64, secs: f64| {
        let mut out = 0;
        with(talk(), linger, |s, _| {
            s.say("hey dive what is the capital of peru", false);
            wait(s, secs);
            let before = runs(s);
            s.say("and what is the capital of chile", false);
            wait(s, 1.0);
            out = runs(s) - before;
        });
        out
    };
    assert_eq!((heard_after(0.0, 10.0), heard_after(0.0, 25.0), heard_after(30.0, 25.0), heard_after(30.0, 60.0)), (1, 0, 1, 0));
    with(talk(), 30.0, |s, _| {
        s.say("hey dive what is the capital of peru", false);
        wait(s, 1.0);
        let left = last_state(s)["with"].as_f64().unwrap();
        assert!((40.0..=45.0).contains(&left), "{left}");
        // a yes to somebody else, long after the question, sends nothing
        s.core.submit("answer that mail");
        wait(s, 30.0);
        let now = s.w.clock.now();
        assert!(s.core.get(|s| s.question && s.window_until > now), "it still listens");
        let asked = |s: &Stage| s.w.log.lock().iter().filter(|e| e[2] == "who_for").count();
        let before = asked(s);
        s.say("yes", false);
        wait(s, 1.0);
        assert_eq!(asked(s), before + 1, "but finds out first who that was for");
    });
}
#[test]
fn it_listens_for_minutes_and_less_on_a_call() {
    let heard = |call: bool, secs: f64| {
        let mut out = false;
        with(talk(), 165.0, |s, _| {
            s.say("hey dive what is the capital of peru", false);
            wait(s, 1.0);
            s.core.set(|s| s.call = call);
            wait(s, secs);
            let now = s.w.clock.now();
            out = s.core.get(|s| s.open(now));
        });
        out
    };
    assert_eq!((heard(false, 30.0), heard(false, 150.0), heard(false, 200.0), heard(true, 30.0), heard(true, 60.0)), (true, true, false, true, false));
}
