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

#[test]
fn reading_a_call_does_not_fail() {
    let _ = judge::on_a_call();
}
