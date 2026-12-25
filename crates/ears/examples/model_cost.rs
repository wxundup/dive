//! How long each speech model takes on this PC for a sentence of 3 s and one of 8 s, alone and side by side.
//! DIVE_HOME=<folder with models> cargo run --release -p dive-ears --example model_cost
use std::time::Instant;

use dive_ears::{ears::{HINT, RATE, folders}, speech};

fn main() {
    let read = |n: &str| {
        let b = std::fs::read(format!("tests/sounds/say-{n}.wav")).expect("run it from the folder of the project");
        let at = b.windows(4).position(|w| w == b"data").unwrap() + 8;
        b[at..].as_chunks::<2>().0.iter().map(|c| i16::from_le_bytes([c[0], c[1]]) as f32 / 32768.0).collect::<Vec<_>>()
    };
    let sound: Vec<f32> = ["story", "list", "chat"].into_iter().flat_map(read).collect();
    let [stream, v3, v2] = folders();
    if let Some(small) = std::env::args().nth(1) { // the folder of a smaller model, by itself
        for threads in [2, 1] {
            let t = Instant::now();
            let m = speech::careful(std::path::Path::new(&small), threads, HINT).unwrap();
            println!("opens in {:.1} s, {threads} threads", t.elapsed().as_secs_f64());
            for secs in [1, 1, 3, 8] {
                let (s, t) = (m.create_stream(), Instant::now());
                s.accept_waveform(RATE as i32, &sound[..secs * RATE]);
                m.decode(&s);
                println!("{secs} s: {:.2} s  {}", t.elapsed().as_secs_f64(), s.get_result().map(|r| r.text).unwrap_or_default());
            }
        }
        return;
    }
    println!("{} cores", std::thread::available_parallelism().map_or(0, |n| n.get()));
    let t = Instant::now();
    let rec = speech::streaming(&stream, 4).unwrap();
    println!("streaming opens in {:.1} s", t.elapsed().as_secs_f64());
    for _ in 0..2 {
        let (s, t) = (rec.create_stream(), Instant::now());
        for block in sound[..8 * RATE].chunks(512) {
            s.accept_waveform(RATE as i32, block);
            while rec.is_ready(&s) { rec.decode(&s) }
        }
        println!("streaming 8 s: {:.2} s", t.elapsed().as_secs_f64());
    }
    for threads in [2, 1] {
        let t = Instant::now();
        let (a, b) = (speech::careful(&v3, threads, HINT).unwrap(), speech::careful(&v2, threads, HINT).unwrap());
        println!("two careful ones open in {:.1} s, {threads} threads each", t.elapsed().as_secs_f64());
        let hear = |m: &sherpa_onnx::OfflineRecognizer, secs: usize| {
            let (s, t) = (m.create_stream(), Instant::now());
            s.accept_waveform(RATE as i32, &sound[..secs * RATE]);
            m.decode(&s);
            t.elapsed().as_secs_f64()
        };
        hear(&a, 3); hear(&b, 3);
        println!("one alone, 1 s: {:.2} s, 3 s: {:.2} s, 8 s: {:.2} s", hear(&a, 1), hear(&a, 3), hear(&a, 8));
        for secs in [3, 8] {
            let t = Instant::now();
            std::thread::scope(|s| { s.spawn(|| hear(&b, secs)); hear(&a, secs); });
            println!("both, {secs} s: {:.2} s", t.elapsed().as_secs_f64());
        }
    }
}
