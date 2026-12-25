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
    if !models.join("parakeet-tdt-0.6b-v2").is_dir() { return println!("no models here") }
    let to = Gone(home().join("target").join("tmp").join(format!("Zoë 田中 işçi {}", std::process::id())));
    for m in ["parakeet-tdt-0.6b-v2", "nemotron-speech-streaming-en-0.6b"] {
        linked(&models.join(m), &to.0.join(m));
        // these two Dive writes itself
        for own in ["bpe.vocab", "dive.cfg"] { let _ = std::fs::remove_file(to.0.join(m).join(own)); }
    }
    let careful = speech::careful(&to.0.join("parakeet-tdt-0.6b-v2"), 2, 1.5).unwrap();
    speech::streaming(&to.0.join("nemotron-speech-streaming-en-0.6b"), 1).unwrap();
    let b = std::fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/sounds/say-fix.wav")).unwrap();
    let at = b.windows(4).position(|w| w == b"data").unwrap() + 8;
    let sound: Vec<f32> = b[at..].as_chunks::<2>().0.iter().map(|c| i16::from_le_bytes(*c) as f32 / 32768.0).collect();
    let s = careful.create_stream();
    s.accept_waveform(16000, &sound);
    careful.decode(&s);
    let text = s.get_result().unwrap().text;
    assert!(text.split(' ').count() > 3, "{text}");
}
