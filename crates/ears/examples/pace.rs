use dive_ears::{nano::Nano, speech};
use std::time::Instant;
fn main() {
    let models = dive_types::home().join("models");
    let threads: usize = std::env::args().nth(1).and_then(|t| t.parse().ok()).unwrap_or(2);
    let b = std::fs::read("tests/sounds/say-story.wav").unwrap();
    let at = b.windows(4).position(|w| w == b"data").unwrap() + 8;
    let all: Vec<f32> = b[at..].as_chunks::<2>().0.iter().map(|c| i16::from_le_bytes(*c) as f32 / 32768.0).collect();
    let small = speech::small(&models).unwrap();
    println!("small pace {:.3}", speech::pace(&small));
    let from = Instant::now();
    let nano = Nano::new(&models.join("cohere-transcribe-2.0-nano"), threads).unwrap();
    println!("nano opens in {:.2} s", from.elapsed().as_secs_f64());
    for secs in [2, 4, 8] {
        let sound = &all[..(secs * 16000).min(all.len())];
        let mut best = (9e9f64, 9e9f64, 9e9f64);
        for _ in 0..4 {
            let t = Instant::now(); let s = small.create_stream(); s.accept_waveform(16000, sound); small.decode(&s); let a = t.elapsed().as_secs_f64();
            let t = Instant::now(); let h = nano.listen(sound).unwrap(); let l = t.elapsed().as_secs_f64();
            let t = Instant::now(); let w = nano.write(&h, "", "").unwrap(); let d = t.elapsed().as_secs_f64();
            best = (best.0.min(a), best.1.min(l), best.2.min(d));
            if secs == 8 && best.0 == a { println!("{w}") }
        }
        println!("{secs} s: small {:.3}, nano listen {:.3} write {:.3}", best.0, best.1, best.2);
    }
}
