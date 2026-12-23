//! What Dive costs. tests/cost.py starts it and measures the process; this side says when it is ready and plays a sound file instead of the microphone.
//! cost --cost FOLDER SOUND.wav
use std::time::{Duration, Instant};
use dive_types::json;

/// The settings in FOLDER say "mode": "key", so the microphone stays closed.
fn main() {
    let args: Vec<String> = std::env::args().collect();
    let (folder, sound) = (&args[2], std::fs::read(&args[3]).expect("the sound file"));
    let at = sound.windows(4).position(|w| w == b"data").expect("a wav file") + 8;
    let talk: Vec<f32> = sound[at..].as_chunks::<2>().0.iter().map(|b| i16::from_le_bytes(*b) as f32 / 32768.0).collect();
    let mut n = 1u32;
    let noise: Vec<f32> = (0..64000).map(|_| { n ^= n << 13; n ^= n >> 17; n ^= n << 5; (n as f32 / u32::MAX as f32 - 0.5) * 0.0028 }).collect();
    dive_desk::dpi_aware();
    let app = dive_app::App::start(folder.into(), Default::default(), true, |_| std::process::exit(1));
    while app.seen().first.is_none() { std::thread::sleep(Duration::from_millis(2)) }
    println!("window");
    let ears = loop {
        if let Some(e) = app.core().and_then(|c| c.ears()) { break e }
        std::thread::sleep(Duration::from_millis(10));
    };
    let play = |sound: &[f32], secs: f64| {
        let (start, blocks) = (Instant::now(), sound.len() / 512);
        for i in 0.. {
            if start.elapsed().as_secs_f64() >= secs { break }
            ears.play(sound[i % blocks * 512..][..512].to_vec());
            std::thread::sleep((start + Duration::from_micros(32_000 * (i as u64 + 1))).saturating_duration_since(Instant::now()));
        }
    };
    play(&noise, 0.2);
    println!("ears");
    std::thread::sleep(Duration::from_secs(3));
    for (name, secs) in [("quiet", 12.0), ("speech", 12.0), ("working", 8.0)] {
        println!("phase {name}");
        if name != "working" { play(if name == "quiet" { &noise } else { &talk }, secs); continue }
        for i in 0..16 {
            app.send(json!({"type": "state", "phase": "working", "text": format!("Step {i}"), "hint": "", "running": true, "kind": "click"}));
            app.send(json!({"type": "step", "step": {"text": format!("Step {i}"), "kind": "click", "t": 1.0}}));
            std::thread::sleep(Duration::from_millis(500));
        }
    }
    println!("end");
    std::thread::sleep(Duration::from_secs(5));
}
