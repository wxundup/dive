//! Working the PC by voice alone, on the made-up clock and a pretend PC: a text field that takes keys as a real one does, a mouse, windows, a page.
mod common;
use std::sync::Arc;

use common::START;
use common::desk::{Desk, Room};
use dive_core::core::KEY_CODES;
use dive_core::{Clock, HOLDS};
use dive_types::{Element, Hands, Value, here, json};
use parking_lot::Mutex;

/// The names Dive listens to are shared by the whole program, so one core at a time.
static ONE: Mutex<()> = Mutex::new(());
fn room(cfg: Value, f: impl FnOnce(&Room)) {
    let _one = ONE.lock();
    let r = Room::new(cfg, None);
    f(&r);
    r.s.close();
}
fn free(f: impl FnOnce(&Room)) {
    room(json!({"hands_free": true}), f);
}

// --- 1. hands-free mode -----------------------------------------------------------------------------------------------------------------
#[test]
fn hands_free_is_a_choice() {
    room(json!({}), |r| {
        assert!(r.does("scroll down").is_empty(), "no name, no command");
        assert!(r.does("click save").is_empty());
        assert_eq!(r.does("hey dive hold shift"), ["shift down"], "with the name it works");
        r.say("hey dive release shift");
        r.say("hey dive hands free on");
        assert_eq!(r.s.core.get(|s| s.cfg["hands_free"].clone()), true);
        assert!(std::fs::read_to_string(r.s.folder.join("config.json")).unwrap().contains("\"hands_free\": true"), "kept");
        assert_eq!(r.does("press enter"), ["press enter"]);
        r.say("hands free off");
        r.wait(20.0);
        assert!(r.does("press enter").is_empty());
    });
}
#[test]
fn with_the_talk_key_held() {
    room(json!({}), |r| {
        r.s.core.key(KEY_CODES[0].1, true);
        r.s.say("hold shift", true);
        r.s.core.key(KEY_CODES[0].1, false);
        r.wait(0.5);
        assert_eq!(r.pc.done(), ["shift down"]);
    });
}
#[test]
fn asleep_it_hears_only_wake_up_and_its_name() {
    free(|r| {
        r.say("go to sleep");
        assert!(r.s.core.asleep() && r.bar().contains("Sleeping"));
        let on = |r: &Room| r.s.core.snapshot().iter().find(|e| e["type"] == "listening").unwrap()["on"].clone();
        assert_eq!(on(r), false, "it shows that it sleeps");
        r.wait(6.0);
        assert_eq!(r.s.core.get(|s| s.state["phase"].clone()), "idle");
        for s in ["press enter", "scroll down", "twelve", "please open the window"] {
            assert!(r.does(s).is_empty(), "{s}");
        }
        assert!(r.asked().is_empty());
        r.say("wake up");
        assert!(!r.s.core.asleep());
        assert_eq!(on(r), true);
        assert_eq!(r.does("press enter"), ["press enter"]);
        r.say("stop listening");
        assert!(r.s.core.asleep());
        assert_eq!(r.does("hey dive press tab"), ["press tab"], "its name wakes it");
        assert!(!r.s.core.asleep());
    });
}
#[test]
fn other_sentences_go_the_normal_way() {
    free(|r| {
        assert!(r.does("I pressed enter and nothing happened").is_empty());
        assert!(r.does("so then she told me to scroll down and read it").is_empty());
        assert!(r.asked().is_empty(), "the judge says no");
        r.say("hey dive write a letter to my sister");
        assert_eq!(r.asked().len(), 1, "with the name the model does it");
        r.wait(3.0);
        r.say("open firefox");
        assert_eq!(r.asked().len(), 2, "what the agent understands by itself needs no name in this mode");
    });
}

/// A task holds still while they speak. When what they say turns out to be a command from here, the next task must not wait for the end of it.
#[test]
fn a_task_does_not_wait_for_a_command_that_is_over() {
    free(|r| {
        r.s.w.now.lock()["plan"] = json!([["do", 3.0, "Write", "type"], ["end", "Done"]]);
        r.say("hey dive write a letter to my sister");
        r.s.core.on_partial("hey dive show the grid", false);
        r.s.core.call("stop", json!(null));
        r.wait(0.2);
        r.s.core.on_heard("hey dive show the grid", false);
        r.wait(0.3);
        assert!(r.s.core.grid().is_some());
        r.s.core.submit("write another letter");
        r.wait(8.0);
        assert!(!r.s.core.get(|s| s.running));
    });
}

// --- 2. numbers -------------------------------------------------------------------------------------------------------------------------
#[test]
fn numbers_on_everything() {
    free(|r| {
        r.say("show numbers");
        assert_eq!(r.numbers(), ["1 Save", "2 Cancel", "3 Save as", "4 Open", "5 Open", "6 Name", "7 Report", "8 Next", "9 Previous", "10 Settings", "11 Help", "12 Print", "13 Start"], "in reading order, the taskbar too, and no plain text");
        assert_eq!(r.does("two"), ["left 1 at 340,112"]);
        assert_eq!(r.numbers().len(), 13, "they are back after the click");
        assert_eq!(r.does("double click seven"), ["left 2 at 250,412"]);
        assert_eq!(r.does("open seven"), ["left 2 at 250,412"], "a list wants two clicks");
        assert_eq!(r.does("right click number four"), ["right 1 at 140,212"]);
        r.say("hover 12");
        assert_eq!(r.pc.cursor(), (940, 612));
        assert_eq!(r.does("drag three to nine"), ["drag 540,112 to 340,612"]);
        assert_eq!(r.does("shift click four"), ["shift+left 1 at 140,212"]);
        r.say("fifty");
        assert_eq!(r.told(), "There is no 50 here");
        // another window: its things get the numbers
        {
            let mut is = r.pc.is.lock();
            is.front = 2;
            is.all.truncate(2);
        }
        r.wait(1.0);
        assert_eq!(r.numbers(), ["1 Save", "2 Cancel", "3 Start"], "they follow the window by themselves");
        r.say("hide numbers");
        assert!(r.numbers().is_empty());
        assert_eq!(r.cues().last().unwrap(), "hide");
        assert!(r.does("two").is_empty());
    });
}
#[test]
fn numbers_need_no_name_while_they_are_shown() {
    room(json!({}), |r| {
        r.say("hey dive show numbers");
        r.wait(20.0);
        assert_eq!(r.does("two"), ["left 1 at 340,112"]);
        assert!(r.does("press enter").is_empty(), "this does not belong to the numbers");
        r.say("hide");
        assert!(r.numbers().is_empty());
        r.wait(20.0);
        assert!(r.does("two").is_empty());
    });
}
#[test]
fn a_number_that_can_go_on_waits_a_moment() {
    free(|r| {
        r.say("show numbers");
        r.pc.done();
        let at = |r: &Room| r.pc.is.lock().log.first().map(|l| l.0);
        let begun = r.s.w.clock.now() - START;
        r.say("seven");
        // one word takes 0.27 s here, and the ears notice a pause 0.312 s later
        assert!(at(r).unwrap() - begun < 0.59, "at the first pause: {}", at(r).unwrap() - begun);
        {
            let mut is = r.pc.is.lock();
            is.all = (0..25).map(|i| Element::new("button", &format!("b{i}"), (100, 30 * i, 180, 30 * i + 24), "")).collect();
        }
        r.say("show numbers");
        r.pc.done();
        let begun = r.s.w.clock.now() - START;
        r.say("twenty");
        assert!(at(r).unwrap() - begun > 0.59 && at(r).unwrap() - begun < 1.2, "it may become 21, so this waits a little longer: {}", at(r).unwrap() - begun);
        assert!(r.does("Twelve people came to the party").is_empty());
    });
}
#[test]
fn click_by_name() {
    free(|r| {
        assert_eq!(r.does("click save"), ["left 1 at 140,112"], "exactly this name, though another begins with it");
        assert_eq!(r.does("click save as"), ["left 1 at 540,112"]);
        assert_eq!(r.does("right click report"), ["right 1 at 250,412"]);
        assert!(r.does("click open").is_empty(), "two have this name");
        assert_eq!(r.numbers(), ["1 Open", "2 Open"]);
        assert!(r.bar().contains("Say the number"), "{}", r.bar());
        assert_eq!(r.does("two"), ["left 1 at 340,212"]);
        assert!(r.numbers().is_empty(), "these were only for this question");
        assert!(r.does("double click open").is_empty());
        assert_eq!(r.does("one"), ["left 2 at 140,212"], "what was asked for is done with the one they chose");
        assert!(r.does("click banana").is_empty());
        assert!(r.told().contains("can’t see “banana”"), "{}", r.told());
        assert_eq!(r.does("click start"), ["left 1 at 20,865"], "the taskbar, when the window has no such thing");
        assert_eq!(r.does("drag report to cancel"), ["drag 250,412 to 340,112"]);
    });
}
#[test]
fn more_than_fits() {
    free(|r| {
        r.pc.is.lock().all = (0..300).map(|i| Element::new("button", &format!("b{i}"), (i % 60 * 12, i / 60 * 12, i % 60 * 12 + 11, i / 60 * 12 + 11), "")).collect();
        r.say("show numbers");
        let first = r.numbers();
        assert!((60..250).contains(&first.len()) && r.told().contains("more numbers"), "{} {}", first.len(), r.told());
        r.say("more numbers");
        assert!(!r.numbers().is_empty() && !r.numbers().iter().any(|n| first.contains(n)), "the others");
    });
}
#[test]
fn the_agent_never_sees_the_labels() {
    free(|r| {
        r.say("show numbers");
        r.say("hey dive write a letter to my sister");
        r.wait(2.0);
        let log = r.s.w.log.lock().clone();
        let at = |f: &dyn Fn(&Value) -> bool| log.iter().position(f).unwrap();
        let run = at(&|e| e[1] == "agent" && e[2] == "run");
        assert!(log[..run].iter().rev().find(|e| e[1] == "cue").unwrap()[2] == "hide");
        assert_eq!(r.cues().last().unwrap(), "numbers", "and they come back");
    });
}

// --- 3. the grid ------------------------------------------------------------------------------------------------------------------------
#[test]
fn the_grid() {
    free(|r| {
        r.say("show grid");
        r.say("five");
        assert_eq!(r.does("click"), ["left 1 at 784,441"], "the middle of the middle");
        assert!(r.does("five").is_empty(), "a click ends it");
        r.say("show grid");
        r.say("one five nine");
        let (x, y) = (1568.0 / 3.0, 882.0 / 3.0);
        let want = (x / 3.0 + x / 9.0 * 2.0 + x / 18.0, y / 3.0 + y / 9.0 * 2.0 + y / 18.0);
        r.say("double click");
        assert_eq!(r.pc.cursor(), (want.0 as i32, want.1 as i32), "one after the other, in one breath");
        assert!(r.pc.done().iter().any(|d| d.starts_with("left 2")));
        r.say("show grid");
        r.say("nine");
        r.say("one");
        r.say("back");
        assert_eq!(r.does("right click"), [format!("right 1 at {},{}", 1568.0 / 6.0 * 5.0, 882.0 / 6.0 * 5.0)]);
        r.say("grid on screen two");
        assert_eq!(r.does("click"), ["left 1 at 2352,441"]);
        r.say("show grid on the other screen");
        assert_eq!(r.does("click"), ["left 1 at 2352,441"]);
        r.say("grid on screen five");
        assert_eq!(r.told(), "There is no screen 5");
        r.say("show grid");
        r.say("hide grid");
        assert_eq!(r.cues().last().unwrap(), "hide");
    });
}
#[test]
fn drag_with_the_grid() {
    free(|r| {
        r.say("show grid");
        r.say("one");
        r.say("mark");
        assert!(r.told().contains("drag here"));
        r.say("nine");
        let done = r.does("drag here");
        assert_eq!(done.len(), 1);
        assert!(done[0].starts_with("drag 261.") && done[0].contains(" to 1306."), "{done:?}");
        r.say("drag here");
        assert!(r.told().contains("mark"), "nothing was marked: {}", r.told());
    });
}
#[test]
fn the_grid_never_gets_too_small() {
    free(|r| {
        r.say("show grid");
        for _ in 0..9 {
            r.say("five");
        }
        r.say("click");
        assert_eq!(r.pc.cursor(), (783, 441));
    });
}

// --- 4. the mouse -----------------------------------------------------------------------------------------------------------------------
#[test]
fn the_mouse() {
    free(|r| {
        for (say, want) in [("click", "left 1"), ("double click", "left 2"), ("triple click", "left 3"), ("right click", "right 1"), ("middle click", "middle 1"), ("control click", "ctrl+left 1")] {
            assert_eq!(r.does(say), [format!("{want} at 500,500")], "{say}");
        }
        r.say("move the mouse left");
        assert_eq!(r.pc.cursor(), (440, 500));
        r.say("a bit more");
        assert_eq!(r.pc.cursor(), (428, 500));
        r.say("move the mouse down a lot");
        assert_eq!(r.pc.cursor(), (428, 800));
        r.say("move the mouse up 100 pixels");
        assert_eq!(r.pc.cursor(), (428, 700));
        r.say("move the mouse left 5000 pixels");
        assert_eq!(r.pc.cursor(), (0, 700), "no further than the screen");
        r.say("move the mouse to the middle of the screen");
        assert_eq!(r.pc.cursor(), (784, 441));
    });
}
#[test]
fn the_mouse_moves_until_stop() {
    free(|r| {
        r.say("keep moving right");
        let a = r.pc.cursor().0;
        r.wait(1.0);
        let b = r.pc.cursor().0;
        assert!((120..160).contains(&(b - a)), "{a} {b}");
        r.say("faster");
        let a = r.pc.cursor().0;
        r.wait(1.0);
        let faster = r.pc.cursor().0 - a;
        assert!(faster > 200, "{faster}");
        r.say("slower");
        r.say("down");
        let (x, y) = r.pc.cursor();
        r.wait(0.5);
        assert!(r.pc.cursor().0 == x && r.pc.cursor().1 > y, "another direction");
        r.say("stop");
        let at = r.pc.cursor();
        r.wait(1.0);
        assert_eq!(r.pc.cursor(), at);
        assert_eq!(r.told(), "Stopped");
        r.say("keep moving left");
        r.wait(20.0);
        assert_eq!(r.pc.cursor().0, 0, "it ends at the edge");
    });
}
#[test]
fn hold_and_let_go() {
    free(|r| {
        assert_eq!(r.does("hold the mouse"), ["left button down"]);
        r.say("move the mouse right");
        assert_eq!(r.does("let go"), ["left button up"]);
        r.say("show numbers");
        assert_eq!(r.does("hold seven"), ["left button down"]);
        assert_eq!(r.does("drop it on two"), ["left button up"]);
        assert_eq!(r.pc.cursor(), (340, 112));
        r.say("hide numbers");
        assert_eq!(r.does("hold the mouse"), ["left button down"]);
        r.wait(HOLDS + 1.0);
        assert_eq!(r.pc.done(), ["left button up"], "by itself after a while");
        r.say("let go");
        assert_eq!(r.told(), "Nothing is held");
    });
}

// --- 5. scrolling -----------------------------------------------------------------------------------------------------------------------
#[test]
fn scrolling() {
    free(|r| {
        assert_eq!(r.does("scroll down"), ["scroll -3 at 500,500"]);
        assert_eq!(r.does("a bit more"), ["scroll -1 at 500,500"]);
        assert_eq!(r.does("scroll up a lot"), ["scroll 10 at 500,500"]);
        assert_eq!(r.does("scroll down five times"), ["scroll -15 at 500,500"]);
        assert_eq!(r.does("scroll right"), ["across 3"]);
        assert_eq!(r.does("page down"), ["press pagedown"]);
        r.pc.is.lock().mouse = (1500, 860);
        assert_eq!(r.does("scroll down"), ["scroll -3 at 500,420"], "the mouse is beside the window");
        r.say("show numbers");
        assert_eq!(r.does("scroll seven down"), ["scroll -3 at 250,412"], "inside that area");
        r.say("hide numbers");
        r.say("scroll to the bottom");
        assert_eq!(r.pc.is.lock().page, 100);
        r.say("go to the top of the page");
        assert_eq!(r.pc.is.lock().page, 0);
    });
}
#[test]
fn scrolling_goes_on_until_stop() {
    free(|r| {
        r.say("keep scrolling down");
        r.wait(2.0);
        let n = r.pc.done().len();
        assert!((6..=9).contains(&n), "{n}");
        r.say("faster");
        r.pc.done();
        r.wait(2.0);
        assert!(r.pc.done().len() > 9);
        // "stop" acts on the word itself, before any silence
        let begun = r.s.w.clock.now() - START;
        r.say("stop");
        let last = r.pc.is.lock().log.last().map_or(0.0, |l| l.0);
        assert!(last - begun < 0.28, "{}", last - begun);
        r.pc.done();
        r.wait(2.0);
        assert!(r.pc.done().is_empty());
        assert!(!r.does("keep going").is_empty(), "and on again");
        r.say("stop");
    });
}

// --- 6. keys ----------------------------------------------------------------------------------------------------------------------------
#[test]
fn keys() {
    free(|r| {
        for (say, want) in [
            ("press enter", "press enter"), ("press control shift t", "press ctrl+shift+t"), ("press down three times", "press down x3"), ("press f5", "press f5"), ("press alt tab", "press alt+tab"), ("press windows d", "press win+d"), ("press delete", "press delete"),
            ("backspace", "press backspace"), ("press question mark", "press ?"), ("press page up", "press pageup"), ("press caps lock", "tap 0x14"), ("press control a", "press ctrl+a"), ("copy that", "press ctrl+c"), ("paste", "press ctrl+v"),
        ] {
            assert_eq!(r.does(say), [want], "{say}");
        }
        assert_eq!(r.does("hold shift"), ["shift down"]);
        assert_eq!(r.does("press right twice"), ["press right x2"]);
        assert_eq!(r.does("release shift"), ["shift up"]);
        assert_eq!(r.does("hold control"), ["ctrl down"]);
        assert_eq!(r.does("stop"), ["ctrl up"]);
        assert_eq!(r.does("hold down shift"), ["shift down"]);
        r.wait(HOLDS + 1.0);
        assert_eq!(r.pc.done(), ["shift up"], "nobody is left with a key that hangs");
        assert!(r.does("press control alt delete").is_empty());
        assert!(r.told().contains(&*here("Windows keeps")));
    });
}
#[test]
fn what_is_held_comes_up_when_dive_ends() {
    let kept: Arc<Mutex<Option<Arc<Desk>>>> = Arc::default();
    let k = kept.clone();
    free(move |r| {
        r.say("hold shift");
        r.s.core.close();
        *k.lock() = Some(r.pc.clone());
        assert_eq!(r.pc.done(), ["shift down", "shift up"]);
    });
    assert!(kept.lock().is_some());
}

// --- 7. windows -------------------------------------------------------------------------------------------------------------------------
#[test]
fn windows() {
    free(|r| {
        assert_eq!(r.does("switch to mail"), ["focus 2"]);
        assert_eq!(r.told(), "Inbox - Mail");
        assert_eq!(r.does("switch to photos"), ["focus 3"]);
        assert_eq!(r.does("next window"), ["focus 2"]);
        r.pc.is.lock().front = 1;
        assert_eq!(r.does("minimise"), ["Minimise 1"]);
        assert_eq!(r.does("maximise the window"), ["Maximise 1"]);
        assert_eq!(r.does("restore the window"), ["Restore 1"]);
        assert_eq!(r.does("close the window"), ["Close 1"]);
        assert_eq!(r.does("close mail"), ["Close 2"]);
        assert_eq!(r.does("snap left"), ["key win+left"]);
        assert_eq!(r.does("show the desktop"), ["press win+d"]);
        assert_eq!(r.does("task view"), ["press win+tab"]);
        assert_eq!(r.does("volume up"), ["press volumeup x5"]);
        assert_eq!(r.does("volume 40"), ["press volumedown x50", "press volumeup x20"]);
        assert_eq!(r.does("pause the music"), ["press playpause"]);
        assert_eq!(r.does("mute"), ["press mute"]);
    });
}

/// "Hey Diane, could you close the window" sounds much like it.
#[test]
fn a_name_that_was_not_clear_works_nothing_at_once() {
    room(json!({}), |r| {
        assert_eq!(r.does("hey dive hold shift"), ["shift down"]);
        r.say("hey dive release shift");
        r.wait(30.0); // for a while after a command no name is needed
        r.s.w.now.lock()["doubtful"] = json!(true);
        assert!(r.does("hey dive hold shift").is_empty());
    });
}

// --- 8. again, undo, help ---------------------------------------------------------------------------------------------------------------
#[test]
fn again_and_undo() {
    free(|r| {
        r.say("again");
        assert!(r.told().contains("nothing to do again"));
        r.say("press down");
        assert_eq!(r.does("again"), ["press down"]);
        assert_eq!(r.does("do that three times"), ["press down"; 3]);
        r.say("click save");
        assert_eq!(r.does("again"), ["left 1 at 140,112"]);
        assert_eq!(r.does("undo that"), ["press ctrl+z"]);
        assert_eq!(r.does("click cancel and then press enter"), ["left 1 at 340,112", "press enter"]);
        assert_eq!(r.does("again"), ["left 1 at 340,112", "press enter"], "both of them");
    });
}
#[test]
fn again_after_the_agent_is_for_the_agent() {
    room(json!({}), |r| {
        r.say("hey dive write a letter to my sister");
        r.wait(3.0);
        r.say("hey dive undo that");
        assert_eq!(r.asked().len(), 2, "{:?}", r.asked());
        assert!(r.pc.done().is_empty());
    });
}
#[test]
fn help_fits_what_is_on_show() {
    free(|r| {
        r.say("what can I say");
        let rows = r.s.core.get(|s| s.state["card"]["view"]["rows"].to_string());
        assert!(rows.contains("show numbers") && rows.contains("start dictation") && rows.contains("scroll down"), "all of it, as a list: {rows}");
        r.say("show grid");
        r.say("what can I say");
        assert!(r.told().contains("mark") && !r.told().contains("scroll down"), "{}", r.told());
        r.say("hide grid");
        r.say("start dictation");
        r.say("what can I say");
        assert!(r.told().contains("scratch that"), "{}", r.told());
    });
}

// --- 9. dictation -----------------------------------------------------------------------------------------------------------------------
#[test]
fn dictation() {
    free(|r| {
        r.say("start dictation");
        assert_eq!(r.bar(), "say: Dictation is on. Say “stop dictation” to end");
        r.wait(4.0);
        assert_eq!(r.bar(), "listening: Dictation");
        r.say("Dear Anna.");
        assert_eq!(r.pc.text(), "Dear Anna.");
        r.say("Thank you for the photos.");
        assert_eq!(r.pc.text(), "Dear Anna. Thank you for the photos.");
        r.say("New paragraph.");
        r.say("We come on Friday at three thirty p m question mark");
        assert_eq!(r.pc.text(), "Dear Anna. Thank you for the photos.\n\nWe come on Friday at 3:30 pm?");
        r.say("scratch that");
        r.say("scratch that");
        r.say("scratch that");
        assert_eq!(r.pc.text(), "Dear Anna.");
        r.say("stop dictation");
        assert!(r.does("This is not typed.").is_empty());
        assert_eq!(r.pc.text(), "Dear Anna.");
    });
}
#[test]
fn a_cough_is_not_typed() {
    free(|r| {
        r.say("start dictation");
        r.say("I know weather it rains.");
        r.say("Mm-hmm.");
        assert_eq!(r.pc.text(), "I know weather it rains.");
        // the careful model has a word where the streaming one had nothing
        r.s.hear("");
        r.s.core.on_pause("Yeah.", false);
        r.s.core.on_heard("Yeah.", false);
        r.wait(1.0);
        assert_eq!(r.pc.text(), "I know weather it rains.");
        r.say("correct weather");
        r.say("Uh.");
        r.say("one");
        assert_eq!(r.pc.text(), "I know whether it rains.", "and the question stays open");
    });
}
#[test]
fn a_sentence_goes_on_after_a_pause() {
    free(|r| {
        r.say("start dictation");
        r.say("I went to the shop.");
        r.say("and bought some bread.");
        assert_eq!(r.pc.text(), "I went to the shop and bought some bread.", "the full stop was only a guess");
    });
}
#[test]
fn it_fits_what_stands_there() {
    free(|r| {
        r.pc.write("The weather is");
        r.say("start dictation");
        r.say("Very nice today.");
        assert_eq!(r.pc.text(), "The weather is very nice today.");
        // they put the cursor elsewhere with a click
        {
            let mut is = r.pc.is.lock();
            (is.at, is.from) = (3, 3);
            is.theirs += 1;
        }
        r.say("Lovely.");
        assert_eq!(r.pc.text(), "The lovely weather is very nice today.", "in the middle: no capital, no full stop, one space");
    });
}
#[test]
fn editing_by_voice() {
    free(|r| {
        r.say("start dictation");
        r.say("The quick brown fox jumps over the lazy dog.");
        r.say("delete the last three words");
        assert_eq!(r.pc.text(), "The quick brown fox jumps over");
        r.say("undo that");
        assert_eq!(r.pc.text(), "The quick brown fox jumps over the lazy dog.");
        r.say("replace brown with red");
        assert_eq!(r.pc.field(), "The quick red fox jumps over the lazy dog.|", "and the cursor is back at the end");
        r.say("select quick");
        assert_eq!(r.pc.field(), "The [quick] red fox jumps over the lazy dog.");
        r.say("slow");
        assert_eq!(r.pc.text(), "The slow red fox jumps over the lazy dog.", "what is said takes the place of what is selected");
        r.say("capitalise fox");
        assert_eq!(r.pc.text(), "The slow red Fox jumps over the lazy dog.");
        r.say("all caps lazy dog");
        assert_eq!(r.pc.text(), "The slow red Fox jumps over the LAZY DOG.");
        r.say("insert after red");
        r.say("and white");
        assert_eq!(r.pc.text(), "The slow red and white Fox jumps over the LAZY DOG.");
        r.say("go before slow");
        assert_eq!(r.pc.field(), "The |slow red and white Fox jumps over the LAZY DOG.");
        r.say("go to the end");
        assert_eq!(r.pc.field(), "The slow red and white Fox jumps over the LAZY DOG.|");
        r.say("delete jumps");
        assert_eq!(r.pc.text(), "The slow red and white Fox over the LAZY DOG.");
        r.say("It sleeps.");
        r.say("delete that sentence");
        assert_eq!(r.pc.text(), "The slow red and white Fox over the LAZY DOG.");
        r.say("select from red to white");
        assert_eq!(r.pc.field(), "The slow [red and white] Fox over the LAZY DOG.");
        r.say("scratch that");
        assert_eq!(r.pc.text(), "The slow  Fox over the LAZY DOG.");
        r.say("delete everything");
        assert_eq!(r.pc.text(), "");
        r.say("undo that");
        assert_eq!(r.pc.text(), "The slow  Fox over the LAZY DOG.");
    });
}
#[test]
fn correct_offers_other_ways() {
    free(|r| {
        r.say("start dictation");
        r.say("I know weather it rains.");
        r.say("correct weather");
        assert_eq!(r.pc.field(), "I know [weather] it rains.");
        let line = r.bar();
        assert!(line.contains("1  whether"), "{line}");
        r.say("one");
        assert_eq!(r.pc.text(), "I know whether it rains.");
        r.say("correct rains");
        r.say("snows");
        assert_eq!(r.pc.text(), "I know whether it snows.", "saying it again works, too");
        r.say("correct snows");
        r.say("spell that");
        r.say("p o u r s");
        assert_eq!(r.pc.text(), "I know whether it pours.");
    });
}
#[test]
fn it_stops_trusting_its_own_text() {
    free(|r| {
        r.pc.is.lock().tells = false; // an app that does not say what is in its field
        r.say("start dictation");
        r.say("Hello there.");
        r.say("How are you?");
        r.say("scratch that");
        assert_eq!(r.pc.text(), "Hello there.");
        // now they type something themselves
        r.pc.write(" abc");
        r.pc.is.lock().theirs += 4;
        r.say("scratch that");
        assert_eq!(r.pc.text(), "Hello there. abc", "it does not delete what it did not write");
        r.say("delete the last word");
        assert_eq!(r.pc.text(), "Hello there. ", "by the keys every app knows");
        // another window
        r.say("Good.");
        r.pc.is.lock().front = 3;
        r.pc.done();
        r.say("scratch that");
        assert!(r.pc.text().ends_with("Good."));
    });
}
#[test]
fn it_believes_the_app() {
    free(|r| {
        r.say("start dictation");
        r.say("One two three.");
        // the app changed it by itself, as a spelling checker does
        {
            let mut is = r.pc.is.lock();
            is.text = "One, two, three.".chars().collect();
            (is.at, is.from) = (16, 16);
        }
        r.wait(2.0);
        r.say("delete the last word");
        assert_eq!(r.pc.text(), "One, two,");
    });
}
#[test]
fn no_text_field() {
    free(|r| {
        r.pc.is.lock().field = false;
        r.say("start dictation");
        assert!(r.told().contains("Click into a text field"), "{}", r.told());
        r.say("Hello there.");
        assert!(r.pc.text().is_empty(), "letters are not thrown at a button");
    });
}
#[test]
fn type_without_the_mode() {
    room(json!({}), |r| {
        r.say("hey dive type hello comma this is a test");
        assert_eq!(r.pc.text(), "Hello, this is a test");
    });
}

// --- 10. spelling -----------------------------------------------------------------------------------------------------------------------
#[test]
fn spelling() {
    free(|r| {
        r.say("start dictation");
        r.say("My name is");
        r.say("spell it capital k o v a c");
        assert_eq!(r.pc.text(), "My name is Kovac");
        r.say("start spelling");
        r.wait(4.0);
        assert_eq!(r.bar(), "listening: Spelling");
        r.say("alpha bravo");
        r.say("double t dot com");
        assert_eq!(r.pc.text(), "My name is Kovac abtt.com");
        r.say("what a lovely day");
        assert_eq!(r.pc.text(), "My name is Kovac abtt.com", "no letters, so nothing is typed");
        r.say("stop spelling");
        assert_eq!(r.bar(), "listening: Dictation");
        r.say("spell that");
        r.say("x y z");
        assert_eq!(r.pc.text(), "My name is Kovac xyz");
    });
}

// --- 11. patience ----------------------------------------------------------------------------------------------------------------------
#[test]
fn patience() {
    // (setting, how long a pause in "drag 3 ... to 9" may be)
    for (step, long) in [("quick", 1.1), ("normal", 1.4), ("more", 3.8)] {
        room(json!({"hands_free": true, "patience": step}), |r| {
            r.say("show numbers");
            assert_eq!(r.does(&format!("drag three |{long} to nine")), ["drag 540,112 to 340,612"], "{step}");
        });
    }
    // even when the sentence was over, what comes soon belongs to it
    free(|r| {
        r.say("show numbers");
        assert_eq!(r.does("drag three |3.5 to nine"), ["drag 540,112 to 340,612"]);
    });
    let wait = |step: &str, text: &str| {
        let mut out = None;
        room(json!({"hands_free": true, "patience": step}), |r| out = r.s.core.on_pause(text, false));
        out
    };
    for text in ["scroll down", "press down", "I would like to know something about"] {
        let all = ["quick", "normal", "more"].map(|s| wait(s, text));
        assert!(all[2] > all[0], "{text}: {all:?}");
        assert!(all[2].unwrap() >= 0.9, "{text}: {all:?}");
    }
}

/// A command that is whole can still go on after a pause, and then it is one command and not two.
#[test]
fn a_command_goes_on_after_a_pause() {
    free(|r| {
        r.say("show numbers");
        assert_eq!(r.does("double click |0.9 seven"), ["left 2 at 250,412"]);
        assert_eq!(r.does("right click |2.0 number four").last().unwrap(), "right 1 at 140,212", "even when it was done already");
        assert_eq!(r.does("press down |1.0 three times"), ["press down", "press down x2"], "three in all");
        assert_eq!(r.does("again"), ["press down x3"]);
        assert_eq!(r.does("scroll down |1.0 in seven"), ["scroll -3 at 140,212", "scroll -3 at 250,412"]);
        assert_eq!(r.does("scroll down |1.0 And seven."), ["scroll -3 at 250,412", "scroll -3 at 250,412"], "that is how it gets written, and it is no click");
        assert_eq!(r.does("Fold. |1.0 Shift."), ["shift down"], "the first word only sounds right");
        r.say("release shift");
        assert_eq!(r.does("Shrag. |1.0 Three. |1.0 to seven").len(), 1, "one drag, and no click on three");
        r.say("move the mouse to the middle of the screen");
        r.say("move the mouse left |0.8 fifty pixels");
        assert_eq!(r.pc.cursor(), (734, 441), "fifty from where it was, and not on top of the first step");
        assert_eq!(r.does("press enter |1.0 what a day"), ["press enter"], "what does not belong to it does nothing");
        r.say("hide numbers");
        r.wait(21.0); // the mouse was moved long ago now
        assert_eq!(r.does("click |0.8 save"), ["left 1 at 140,112"]);
        r.say("keep scrolling |1.0 down");
        assert!(!r.does("faster").is_empty());
        r.say("stop");
        r.say("show grid |0.8 on screen two");
        assert_eq!(r.does("click"), ["left 1 at 2352,441"]);
    });
}
#[test]
fn whoever_points_does_not_wait() {
    free(|r| {
        let took = |r: &Room| {
            r.pc.done();
            let begun = r.s.w.clock.now() - START;
            r.say("click");
            let at = r.pc.is.lock().log.first().unwrap().0;
            at - begun - 0.27
        };
        r.say("press enter");
        assert!(took(r) > 0.9, "a name may follow");
        r.pc.is.lock().mouse = (300, 300); // they moved it, with their eyes or a head mouse
        assert!(took(r) < 0.5);
    });
}
#[test]
fn spelling_with_pauses() {
    free(|r| {
        r.say("start dictation");
        r.say("I met");
        r.say("spell it |0.8 capital k |1.5 o |1.5 v a |1.5 c");
        assert_eq!(r.pc.text(), "I met Kovac");
        r.say("and his wife");
        assert_eq!(r.pc.text(), "I met Kovac and his wife", "words end it");
        r.say("spell it s m |2.8 i t h i s |2.8 r e a l l y");
        assert_eq!(r.pc.text(), "I met Kovac and his wife smithisreally", "slow, and each part began in time");
        r.say("scratch that");
        r.say("scratch that");
        r.say("scratch that");
        r.say("spell it x y");
        r.wait(6.0);
        r.say("See.");
        assert_eq!(r.pc.text(), "I met Kovac and his wife xy see.", "after a while it is a word again");
        r.say("Replace wife |1.0 with sister");
        assert_eq!(r.pc.text(), "I met Kovac and his sister xy see.");
        // even when the pause was so long that the first half was typed
        r.say("Delete the last |2.6 two words.");
        assert_eq!(r.pc.text(), "I met Kovac and his sister");
        r.say("Insert after |2.6 the word met.");
        r.say("Anna");
        assert_eq!(r.pc.text(), "I met Anna Kovac and his sister");
    });
    free(|r| {
        r.say("spell it k o");
        r.say("open the door");
        assert_eq!(r.pc.text(), "ko", "without dictation nothing else is typed");
    });
}

// --- 12. phrases that only sound right ---------------------------------------------------------------------------------------------------
#[test]
fn sound_alikes() {
    free(|r| {
        r.say("show numb hers");
        assert_eq!(r.numbers().len(), 13);
        assert_eq!(r.does("clique eight"), ["left 1 at 140,612"]);
        assert_eq!(r.does("click ate"), ["left 1 at 140,612"]);
        assert_eq!(r.does("to"), ["left 1 at 340,112"]);
        assert_eq!(r.does("drag tree to for"), ["drag 540,112 to 140,212"]);
        r.say("hide numbers");
        assert_eq!(r.does("scroll dawn"), ["scroll -3 at 340,112"]);
        // the first model made "okay" of it, the other one heard the number
        r.say("show numbers");
        r.pc.done();
        r.s.w.now.lock()["other"] = json!({"Okay.": "Eight.", "Yeah.": "Hey.", "I'm used.": "Mute."});
        assert_eq!(r.does("Okay."), ["left 1 at 140,612"]);
        assert_eq!(r.does("Yeah."), ["left 1 at 140,612"], "nobody agrees on it, and it sounds like eight");
        assert_eq!(r.does("I'm used."), ["press mute"]);
        r.s.w.now.lock()["other"] = json!({});
        assert!(r.does("Okay.").is_empty() && r.does("Hey.").is_empty(), "both models heard the same");
    });
}
#[test]
fn the_streamed_words_can_be_the_better_ones() {
    let heard = |r: &Room, streamed: &str, careful: &str| {
        r.s.core.on_partial(streamed, false);
        r.s.core.on_early(streamed, false);
        r.s.core.on_pause(careful, false);
        r.s.core.on_heard(careful, false);
        r.wait(1.0);
    };
    room(json!({}), |r| {
        heard(r, "Hey dive start dictation", "He died of stark dictation.");
        assert_eq!(r.s.core.mode().as_deref(), Some("Dictation"));
    });
    free(|r| {
        r.s.hear("");
        assert_eq!(r.does("click save"), ["left 1 at 140,112"]);
        r.wait(5.0);
        r.s.hear("");
        r.s.core.on_pause("Click save.", false);
        r.s.core.on_heard("Click save.", false);
        r.wait(1.0);
        assert!(r.pc.done().is_empty(), "one model of three heard it");
        heard(r, "Close the window", "So he closed the window.");
        heard(r, "Show the numbers", "So the numbers look great.");
        assert!(r.pc.done().is_empty() && r.numbers().is_empty(), "these are other sentences");
    });
}
#[test]
fn ordinary_sentences_do_nothing() {
    free(|r| {
        let all = include_str!("../../words/tests/ordinary.txt");
        let all: Vec<&str> = all.lines().filter(|l| !l.trim().is_empty() && !l.starts_with('#')).collect();
        assert!(all.len() >= 150);
        r.pc.done();
        for (i, s) in all.iter().enumerate() {
            if i % 40 == 0 {
                r.say("show numbers");
                r.pc.done();
            }
            r.s.say(s, false);
            let done = r.pc.done();
            assert!(done.is_empty(), "{s}: {done:?}");
        }
    });
}

// --- 13. speed --------------------------------------------------------------------------------------------------------------------------
#[test]
fn quick_enough() {
    free(|r| {
        // a full screen: 160 things and 40 windows
        {
            let mut is = r.pc.is.lock();
            is.all = (0..160).map(|i| Element::new("button", &format!("Button number {i} with a long name"), (i % 16 * 90, i / 16 * 60, i % 16 * 90 + 70, i / 16 * 60 + 24), "")).collect();
            is.windows = (1..40).map(|i| (i, format!("Document {i} - Writer"))).collect();
        }
        r.say("show numbers");
        let mut slow = (0.0f64, "");
        for text in ["scroll down", "press control shift t", "double click forty five", "switch to document twelve", "drag three to nine", "I told her that we would come on Friday"] {
            // the best of three, because the PC may be busy with something else
            let mine = (0..3).map(|_| {
                let t = std::time::Instant::now();
                r.s.core.on_pause(text, false);
                r.s.core.on_heard(text, false);
                let took = t.elapsed().as_secs_f64();
                r.wait(4.0);
                took
            }).fold(f64::INFINITY, f64::min);
            if mine > slow.0 {
                slow = (mine, text);
            }
        }
        println!("the slowest took {:.1} ms: {}", slow.0 * 1000.0, slow.1);
        assert!(slow.0 < 0.05, "{slow:?}");
    });
}

// --- while a task runs --------------------------------------------------------------------------------------------------------------------
/// The task works in window 7 and they are in window 1: everything said to the PC still works there, and the task goes on.
#[test]
fn the_pc_is_theirs_while_a_task_works_in_another_window() {
    let _one = ONE.lock();
    let r = Room::with(json!({"hands_free": true}), None, |_, o| o.sides = Some(dive_core::Sides::Minds(Arc::new(|_| unreachable!("nothing here is for a model")))));
    r.s.w.now.lock()["plan"] = json!([["do", 1.0, "Read", "click"], ["do", 30.0, "Write", "type"], ["end", "All written."]]);
    r.s.w.now.lock()["aside"] = json!(7);
    r.say("hey dive write a letter to my sister");
    assert_eq!(r.asked().len(), 1);
    assert_eq!(r.does("press enter"), ["press enter"]);
    let state = r.s.core.get(|s| s.state.clone());
    assert_eq!((state["phase"].as_str(), state["under"]["text"].as_str()), (Some("done"), Some("Read")), "both are seen: {state}");
    r.wait(2.0);
    assert_eq!(r.bar(), "working: Read", "then the task is back");
    assert_eq!(r.does("click cancel"), ["left 1 at 340,112"]);
    r.say("show numbers");
    assert_eq!(r.numbers().len(), 13);
    assert_eq!(r.does("two"), ["left 1 at 340,112"]);
    r.say("hide numbers");
    r.pc.write("");
    r.say("start dictation");
    r.say("the weather is nice");
    assert_eq!(r.pc.text().to_lowercase().trim(), "the weather is nice");
    r.say("stop dictation");
    assert!(r.s.core.get(|s| s.running), "the task has gone on");
    assert!(!r.s.w.log.lock().iter().any(|e| e[1] == "agent" && ["steer", "hear", "stop"].contains(&e[2].as_str().unwrap())));
    // in the window they have in front, the mouse is the task's
    r.s.w.now.lock()["aside"] = json!(0);
    assert!(r.does("click cancel").is_empty());
    r.s.w.now.lock()["aside"] = json!(7);
    r.say("stop");
    r.wait(0.5);
    assert!(!r.s.core.get(|s| s.running), "and it can be stopped");
    r.s.close();
}
#[test]
fn stop_is_for_the_task_too() {
    free(|r| {
        r.s.w.now.lock()["plan"] = json!([["do", 30.0, "Write", "type"], ["end", "Done"]]);
        r.say("hey dive write a letter to my sister");
        r.say("stop");
        r.wait(0.5);
        assert!(!r.s.core.get(|s| s.running));
    });
}

// --- the setup --------------------------------------------------------------------------------------------------------------------------
/// Looking for Claude Code tells what there is, and installs nothing.
#[test]
fn a_look_for_claude_code_changes_nothing() {
    let _one = ONE.lock();
    let r = Room::with(json!({}), None, |_, o| if let Some(pc) = &mut o.pc { pc.has_claude = Arc::new(|| false) });
    {
        let told = || r.s.w.log.lock().iter().filter(|e| e[2]["type"] == "claude").map(|e| (e[2]["phase"].clone(), e[2]["more"].clone())).collect::<Vec<_>>();
        for _ in 0..2 {
            let before = told().len();
            r.s.core.call("claude_check", Value::Null);
            r.wait(0.5);
            assert_eq!(told()[before..], [(json!("checking"), Value::Null), (json!("out"), json!(false))]);
        }
        r.s.core.call("claude_cancel", Value::Null);
        r.s.core.call("claude_page", Value::Null);
        r.wait(0.5);
        assert_eq!(told().len(), 4, "nothing to stop, and no page to open");
    }
    r.s.close();
}
