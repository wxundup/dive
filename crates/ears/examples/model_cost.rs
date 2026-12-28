//! How long the speech model takes on this PC for a sentence of 1, 3 and 8 s, with how many threads.
//! DIVE_HOME=<folder with models> cargo run --release -p dive-ears --example model_cost
use std::time::Instant;

use dive_ears::{ears::{RATE, model}, nano::Nano};

fn main() {
    let read = |n: &str| {
        let b = std::fs::read(format!("tests/sounds/say-{n}.wav")).expect("run it from the folder of the project");
        let at = b.windows(4).position(|w| w == b"data").unwrap() + 8;
        b[at..].as_chunks::<2>().0.iter().map(|c| i16::from_le_bytes([c[0], c[1]]) as f32 / 32768.0).collect::<Vec<_>>()
    };
    let sound: Vec<f32> = ["story", "list", "chat"].into_iter().flat_map(read).collect();
    println!("{} cores", std::thread::available_parallelism().map_or(0, |n| n.get()));
    for threads in [1, 2, 4, 6, 8] {
        let t = Instant::now();
        let m = Nano::new(&model(), threads).unwrap();
        let opens = t.elapsed().as_secs_f64();
        // (the sound, the words)
        let hear = |secs: usize| {
            let t = Instant::now();
            let s = m.listen(&sound[..secs * RATE]).unwrap();
            let heard = t.elapsed().as_secs_f64();
            m.write(&s, "", "").unwrap();
            (heard, t.elapsed().as_secs_f64() - heard)
        };
        hear(3);
        print!("{threads} threads: opens in {opens:.2} s");
        for secs in [1, 3, 8] {
            let best = (0..3).map(|_| hear(secs)).min_by(|a, b| (a.0 + a.1).total_cmp(&(b.0 + b.1))).unwrap();
            print!(", {secs} s: {:.3} + {:.3}", best.0, best.1);
        }
        println!();
    }
}
