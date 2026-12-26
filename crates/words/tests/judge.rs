//! judge.py's asking and waiting, as the tests of the other modules lean on it.
use std::sync::mpsc;
use std::time::{Duration, Instant};

use dive_types::{Fault, failed};
use dive_words::judge::{self, Judge, LONGEST};

#[test]
fn asks_once_and_answers() {
    let (tx, rx) = mpsc::channel();
    let j: Judge = Judge::new(
        |q: String| {
            std::thread::sleep(Duration::from_millis(30));
            Ok(q)
        },
        move |words, verdict| tx.send((words.to_string(), verdict)).unwrap(),
        |r: &String| judge::verdict(r),
    );
    j.ask("Turn it down.", "dive".into());
    j.ask("turn it down", "other".into()); // the same words: already asked
    assert!(j.busy("Turn it down"));
    assert_eq!(j.answer("turn it down!", LONGEST), Some(true));
    assert!(!j.busy("turn it down"));
    assert_eq!(rx.recv().unwrap(), ("Turn it down.".to_string(), Some(true)));
    assert!(rx.recv_timeout(Duration::from_millis(100)).is_err());
    assert_eq!(j.answer("never asked", LONGEST), None);
    j.set("turn it down", Some(false));
    assert_eq!(j.answer("turn it down", 0.0), Some(false));
    j.forget();
    assert_eq!(j.answer("turn it down", 0.0), None);
}

#[test]
fn without_an_answer_the_local_rules_decide() {
    let j: Judge<bool, u64> = Judge::new(|q: u64| if q == 0 { failed::<String>("no network") } else { std::thread::sleep(Duration::from_millis(q)); Err(Fault::Stopped) }, |_, _| {}, |r: &String| judge::verdict(r));
    j.ask("a", 0);
    assert_eq!(j.answer("a", LONGEST), None);
    j.ask("b", 500);
    let before = Instant::now();
    assert_eq!(j.answer("b", 0.05), None);
    assert!(before.elapsed() < Duration::from_millis(400) && j.busy("b"));
}

/// "Hey Dive" comes out as "Hey Dave" and "Hey guys" now and then, but not with an n at the end twice.
#[test]
fn who_was_called_shows_in_how_many_heard_it() {
    let of = |h: &[&str], least| judge::somebody_else(&h.iter().map(|t| t.to_string()).collect::<Vec<_>>(), least);
    assert!(of(&["Hey Dive, could you close the window?", "Hey Diane, could you close the window?", "Hey, Dan, could you close the window?", "Could you close the window"], 3));
    assert!(of(&["Hey Dave, did you get it?", "Hey, Dave, did you get it?", "hey dave did you get it"], 3));
    assert!(!of(&["Hey Dave, did you get it?", "Hey, Dave, did you get it?", "Hey Dive, did you get it?"], 3));
    assert!(!of(&["Hey Dad, draw a chart", "Hey Dan, draw a chart", "Hey Dan, your chart", "He died, your chart"], 3));
    assert!(of(&["Um, hey Dave, can you send that over?", "Hey Dave, can you send that over?", "Hey Dave, can you send that over?"], 3));
    assert!(of(&["Hey guys, sorry I'm late", "Hey, guys, sorry I'm late", "hey guys sorry I'm late"], 3));
    assert!(!of(&["Hey guys, can you see it", "Hey, guys, can you see it", "hey guys can you see it", "Hey Dive, can you see"], 3));
    assert!(!of(&["Hey Dan, next slide", "Hey Dave, next slide", "Hey guys, next slide"], 3));
}

#[test]
fn reading_a_call_does_not_fail() {
    let _ = judge::on_a_call();
}
