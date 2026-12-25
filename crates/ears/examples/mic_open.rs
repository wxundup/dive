//! Opens the microphone every two seconds for a while and says what came of it, to see how a PC with blocked or missing microphones behaves.
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::time::{Duration, Instant};

fn main() {
    let (from, long) = (Instant::now(), std::env::args().nth(1).and_then(|n| n.parse().ok()).unwrap_or(30));
    while from.elapsed() < Duration::from_secs(long) {
        let (blocks, loud) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)));
        let (b, l) = (blocks.clone(), loud.clone());
        let stream = dive_ears::mic::open(None, move |x| { b.fetch_add(1, Relaxed); l.fetch_max(x.iter().fold(0f32, |m, v| m.max(v.abs())).mul_add(1000.0, 0.0) as usize, Relaxed); }, |e| println!("lost: {e}"));
        std::thread::sleep(Duration::from_secs(2));
        println!("{:4.0} s {} blocks {} loudest {}", from.elapsed().as_secs_f32(), stream.map_or_else(|e| e.to_string(), |_| "open".into()), blocks.load(Relaxed), loud.load(Relaxed));
    }
}
