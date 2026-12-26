//! `endings`: recorded Windows voices through the real speech models, no microphone, so only on Windows. `talk`: whole conversations
//! with the real Core and Haiku on the desktop of `coherence`. Held out: every sentence and name here is invented.
use crate::util::Args;

/// The samples of a 16 bit wave file, as -1 to 1.
pub fn wave(path: &std::path::Path) -> Vec<f32> {
    let b = std::fs::read(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let mut at = 12;
    while at + 8 <= b.len() {
        let size = u32::from_le_bytes([b[at + 4], b[at + 5], b[at + 6], b[at + 7]]) as usize;
        if &b[at..at + 4] == b"data" {
            return b[at + 8..(at + 8 + size).min(b.len())].as_chunks::<2>().0.iter().map(|s| i16::from_le_bytes(*s) as f32 / 32768.0).collect();
        }
        at += 8 + size + (size & 1);
    }
    vec![]
}

pub fn words(text: &str) -> Vec<String> {
    let mut text = text.to_lowercase().replace('’', "'");
    for (digits, word) in [(r"\b12\b", "twelve"), (r"\b9\b", "nine"), (r"\b1\b", "one")] {
        text = dive_types::Re::new(digits).map(|r| r.replace_all(&text, word).into_owned()).unwrap_or(text);
    }
    dive_types::re!(r"[a-z0-9']+").find_iter(&text).filter_map(|m| m.ok()).map(|m| m.as_str()).filter(|w| !["um", "uh", "hmm", "mm"].contains(w)).map(|w| w.replace('\'', "")).collect()
}

pub fn run(args: &Args) -> bool {
    let half = args.0.iter().find(|a| *a == "endings" || *a == "talk").map(String::as_str);
    if half != Some("talk") {
        #[cfg(windows)]
        {
            println!("== endings, .");
            crate::endings::run(args);
        }
        #[cfg(not(windows))]
        println!("the endings need the voices of Windows");
    }
    let mut ok = true;
    if half != Some("endings") {
        ok = crate::listening_talk::run(args);
    }
    ok
}
