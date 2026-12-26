//! The speech models open and hear from a folder of somebody whose name is not written in plain English letters. With the real models.
use std::path::Path;

use dive_ears::speech;
use dive_types::home;

/// The same files under a second name: takes no room.
fn linked(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for f in std::fs::read_dir(from).unwrap().flatten() {
        let (from, to) = (f.path(), to.join(f.file_name()));
        if from.is_dir() { linked(&from, &to) } else { std::fs::hard_link(from, to).unwrap() }
    }
}
struct Gone(std::path::PathBuf);
impl Drop for Gone {
    fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.0); }
}

#[test]
fn a_user_name_may_have_any_letters() {
    let models = home().join("models");
    if !models.join("cohere-transcribe-2.0-nano").is_dir() { return println!("no models here") }
    let to = Gone(home().join("target").join("tmp").join(format!("Zoë 田中 işçi {}", std::process::id())));
    for m in ["parakeet-tdt-0.6b-v3", "nemotron-speech-streaming-en-0.6b", "cohere-transcribe-2.0-nano"] {
        linked(&models.join(m), &to.0.join(m));
        // these two Dive writes itself
        for own in ["bpe.vocab", "dive.cfg"] { let _ = std::fs::remove_file(to.0.join(m).join(own)); }
    }
    let careful = speech::careful(&to.0.join("parakeet-tdt-0.6b-v3"), 2, 1.5).unwrap();
    speech::streaming(&to.0.join("nemotron-speech-streaming-en-0.6b"), 1).unwrap();
    let b = std::fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/sounds/say-fix.wav")).unwrap();
    let at = b.windows(4).position(|w| w == b"data").unwrap() + 8;
    let sound: Vec<f32> = b[at..].as_chunks::<2>().0.iter().map(|c| i16::from_le_bytes(*c) as f32 / 32768.0).collect();
    let s = careful.create_stream();
    s.accept_waveform(16000, &sound);
    careful.decode(&s);
    let text = s.get_result().unwrap().text;
    assert!(text.split(' ').count() > 3, "{text}");
    let nano = dive_ears::nano::Nano::new(&to.0.join("cohere-transcribe-2.0-nano"), 2).unwrap();
    let text = nano.write(&nano.listen(&sound).unwrap(), "", "").unwrap();
    assert!(text.split(' ').count() > 3, "{text}");
}

/// The careful models may hear another word where the name was, after the one that was asked for it is sure.
#[test]
fn the_name_takes_the_place_of_what_was_misheard() {
    for (text, sure, want) in [
        ("He dies, draw a little flowchart", "Hey Dive, draw a little", "Hey Dive, draw a little flowchart"),
        ("Hey guys, the little one keeps going", "Hey Dive, the little one", "Hey Dive, the little one keeps going"),
        ("Hey guys, welcome to the back", "Hey Dive.", "Hey Dive, welcome to the back"),
        ("Head they were nearly out of milk", "Hey Dive, nearly out of", "Hey Dive, nearly out of milk"),
        ("Oh yeah, I remember it. He dive. Mrs Porter is here", "Yeah I remember it. Hey Dive.", "Hey Dive, Mrs Porter is here"),
        ("People at the back can't see", "Hey Dive, people at the", "Hey Dive, People at the back can't see"),
        ("He died.", "Hey Dive.", "Hey Dive"),
    ] {
        assert_eq!(dive_ears::ears::with_name(text, "Hey Dive", sure), want);
    }
}

/// A sentence that one model made up gives way to what the others heard. Otherwise the best model is right.
#[test]
fn the_others_win_when_they_agree() {
    let pick = |all: [&str; 4]| dive_ears::ears::agree(all[0].into(), all[1..].iter().map(|s| s.to_string()).collect()).0;
    assert_eq!(pick(["A couple of recordings at the same time.", "Ah hang on, they can do Friday same time", "Uh hang on, they can do Friday, same time.", "Uh hang on it can do Friday same time"]), "Ah hang on, they can do Friday same time", "the second best has it, and the rest have no vote");
    assert_eq!(pick(["Move it to won.", "Move it to one.", "Move it to one", "Move into one"]), "Move it to one.");
    assert_eq!(pick(["Open the garden order.", "Open the garden order", "Open a garden order", "Open garden order"]), "Open the garden order.");
    assert_eq!(pick(["Yes.", "", "Yes", ""]), "Yes.");
    let all = |all: [&str; 4]| dive_ears::ears::agree(all[0].into(), all[1..].iter().map(|s| s.to_string()).collect()).1;
    assert_eq!(all(["Add test Larry.", "Add tess Larry.", "", "Add Tess Lowry"]).len(), 2, "the model gets to see every other hearing");
    assert_eq!(pick(["", "Scroll down a bit", "Scroll down a bit.", ""]), "Scroll down a bit");
}
#[test]
fn an_ending_is_found_behind_its_sentence() {
    let before = "Crossfade into it from the interview, then export the whole thing as Bluefin Final.";
    assert_eq!(dive_ears::ears::goes_on(before, "then export the whole thing as bluefin final, ten eighty.", 5).as_deref(), Some("ten eighty."));
    assert_eq!(dive_ears::ears::goes_on(before, "Then export the whole thing as Blue Fin Final, ten eighty.", 5).as_deref(), Some("ten eighty."));
    assert_eq!(dive_ears::ears::goes_on("And Noor reports", "And Noor reports to Sam.", 2).as_deref(), Some("to Sam."));
    assert_eq!(dive_ears::ears::goes_on("Two for the 18th.", "Two for the 18th, P-O-K-E-8002", 1).as_deref(), Some("P-O-K-E-8002"));
    assert_eq!(dive_ears::ears::goes_on(before, "then export the whole thing as bluefin final.", 1), None, "nothing more was said");
    assert_eq!(dive_ears::ears::goes_on(before, "the weather is nice today and I like it", 2), None);
    assert_eq!(dive_ears::ears::goes_on("", "anything", 1), None);
    assert_eq!(dive_ears::ears::goes_on("I will approve the order.", "I will approve the order. Do not approve the order yet.", 6).as_deref(), Some("Do not approve the order yet."));
}
