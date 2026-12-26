//! What needs no window: the picture of the icon next to the clock, and what a screen reader is told.
use dive_types::{Value, json};
use dive_ui::tray;

#[test]
fn tray_icons() {
    for size in [16, 20, 32, 256] {
        let [a, b] = [true, false].map(|awake| tray::dot(size, awake));
        assert_eq!((a.w, a.h), (size, size));
        assert!(a.bgra != b.bgra, "awake and asleep differ");
        let full = a.bgra.iter().skip(3).step_by(4).filter(|v| **v > 200).count() as u32;
        assert!(full > size * size / 4, "it fills its place: {full}");
    }
}
/// What a screen reader is told at the dot and in the window.
#[test]
fn a_screen_reader_hears_the_same() {
    use dive_ui::{reader, state::State};
    let mut s = State::default();
    let mut said = |m: Value, shows: &str| {
        s.take(&m, 0.0, 0.0);
        (reader::says(&s, shows), format!("{:?}", reader::at_the_dot(&s, shows, false, (40.0, 40.0))))
    };
    let state = |phase: &str, text: &str, more: Value| {
        let mut m = json!({"type": "state", "phase": phase, "text": text, "hint": "", "running": true});
        for (k, v) in more.as_object().into_iter().flatten() {
            m[k] = v.clone();
        }
        m
    };
    assert_eq!(said(state("listening", "", json!({})), "").0, "Listening");
    assert_eq!(said(state("say", "It rains", json!({})), "Rain, 12 degrees").0, "It rains. Rain, 12 degrees");
    assert_eq!(said(state("idle", "", json!({})), "It rains").0, "It rains", "what stands on the screen can still be read");
    assert_eq!(said(state("error", "No answer", json!({"hint": "Try again"})), "").0, "No answer. Try again");
    let (words, tree) = said(state("asking", "Close 3 tabs?", json!({"hint": "In the browser"})), "");
    assert_eq!(words, "Close 3 tabs?. In the browser");
    assert!(tree.contains("AlertDialog") && tree.contains("Allow") && tree.contains("Cancel") && tree.contains("Assertive"), "{tree}");
    assert!(!said(state("idle", "", json!({})), "").1.contains("Allow"));
}
