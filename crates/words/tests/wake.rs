//! tests/test_wake.py. The phrase is shared by the whole process, so the tests take turns and put the default back.
use dive_types::{Value, json};
use dive_words::intent::{State, decide, hailed};
use dive_words::wake;

static TURN: std::sync::Mutex<()> = std::sync::Mutex::new(());

struct Named<'a>(#[allow(dead_code)] std::sync::MutexGuard<'a, ()>);
impl Drop for Named<'_> {
    fn drop(&mut self) {
        wake::r#use(&wake::DEFAULT).unwrap();
    }
}
fn chosen(phrases: &[Value]) -> Named<'static> {
    let turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
    wake::r#use(phrases).unwrap();
    Named(turn)
}
fn named(say: &str) -> Named<'static> {
    chosen(&[json!({"say": say, "heard": []})])
}

#[test]
fn another_phrase() {
    let _n = named("Hey Jarvis");
    for t in ["Hey Jarvis, open Notepad.", "Jarvis, open Notepad", "Hey Jervis open Notepad", "Hey Jar vis, open Notepad", "So anyway. Hey Jarvis, open Notepad", "OK Jarvis open Notepad"] {
        assert_eq!(hailed(t), (2, "open Notepad".to_string()), "{t}");
    }
    for t in ["Hey Dive, open Notepad", "Hey Travis, open the door", "I told Jarvis to open it", "The service was good", "Open Notepad"] {
        assert_eq!(hailed(t).0, 0, "{t}");
    }
    assert_eq!(decide("Hey Jarvis.", State::default()).0, "wake");
}

#[test]
fn one_everyday_word() {
    let _n = named("Assistant");
    for (t, rest) in [("Assistant, open Notepad.", "open Notepad"), ("assistant what does this say", "what does this say"), ("Assistant.", ""), ("Assistant stop", "stop"), ("Assistant, my screen is too dark", "my screen is too dark")] {
        assert_eq!(hailed(t), (2, rest.to_string()), "{t}");
    }
    assert_eq!(hailed("Assistant coaches get paid less").0, 1);
    for t in ["The assistant manager called", "I need an assistant to open the door", "assist me"] {
        assert_eq!(hailed(t).0, 0, "{t}");
    }
}

#[test]
fn two_words_count_anywhere() {
    let _n = named("Invoking Computer");
    assert_eq!(hailed("okay so invoking computer, open Notepad"), (2, "open Notepad".to_string()));
    assert_eq!(hailed("Computer, open Notepad").0, 0);
}

#[test]
fn several_phrases_and_learned_spellings() {
    let _n = chosen(&[json!({"say": "Hey Dive", "heard": []}), json!({"say": "Zorblax", "heard": ["zor blacks", "so black"]})]);
    for t in ["Hey Dive, open Notepad", "Zorblax, open Notepad", "Zor blacks open Notepad", "So black, open Notepad"] {
        assert_eq!(hailed(t), (2, "open Notepad".to_string()), "{t}");
    }
}

#[test]
fn what_cannot_be_a_phrase() {
    let others: [&str; 0] = [];
    for p in ["", "  ", "stop", "Hey", "ok", "up", "yes", "one two three four five", "R2D2", "Hey go"] {
        assert!(wake::problem(p, &others).is_some(), "{p}");
    }
    for p in ["Hey Jarvis", "Computer", "assistant", "Zorblax", "Invoking Computer", "Oi Max"] {
        assert_eq!(wake::problem(p, &others), None, "{p}");
    }
    assert!(wake::problem("hey jarvis", &["Hey Jarvis"]).is_some());
    assert!(wake::r#use(&[json!({"heard": []})]).is_err()); // a config.json that is not as written
}
