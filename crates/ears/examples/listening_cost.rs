//! What listening costs: until it is ready, while it is quiet, while somebody talks on, and from the last word to the text. No microphone, no sound.
//! DIVE_HOME=<folder with models> cargo run --release -p dive-ears --example listening_cost
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use dive_ears::{Calls, Ears, ears::BLOCK};

#[cfg(target_os = "macos")]
fn cpu() -> f64 { dive_mac::cost::mine().work }
#[cfg(target_os = "macos")]
fn memory(when: &str) {
    let c = dive_mac::cost::mine();
    println!("  memory {when}: {} MB of its own, {} MB in use now", c.own >> 20, c.now >> 20);
}
#[cfg(windows)]
use windows::Win32::System::{ProcessStatus::*, Threading::*};
#[cfg(windows)]
fn cpu() -> f64 {
    let (mut a, mut b, mut k, mut u) = Default::default();
    let _ = unsafe { GetProcessTimes(GetCurrentProcess(), &mut a, &mut b, &mut k, &mut u) };
    [k, u].iter().map(|t| ((t.dwHighDateTime as u64) << 32 | t.dwLowDateTime as u64) as f64 / 1e7).sum()
}
#[cfg(windows)]
fn memory(when: &str) {
    let mut c = PROCESS_MEMORY_COUNTERS_EX::default();
    let _ = unsafe { GetProcessMemoryInfo(GetCurrentProcess(), &mut c as *mut _ as *mut _, size_of_val(&c) as u32) };
    println!("  memory {when}: {} MB of its own, {} MB in use now", c.PrivateUsage >> 20, c.WorkingSetSize >> 20);
}
fn wav(name: &str) -> Vec<f32> {
    let b = std::fs::read(format!("tests/sounds/say-{name}.wav")).expect("run it from the folder of the project");
    let at = b.windows(4).position(|w| w == b"data").unwrap() + 8;
    b[at..].as_chunks::<2>().0.iter().map(|c| i16::from_le_bytes([c[0], c[1]]) as f32 / 32768.0).collect()
}
/// As a microphone would: each block when its time has come.
fn play(ears: &Ears, sound: &[f32]) -> Instant {
    let start = Instant::now();
    for (i, b) in sound.as_chunks::<BLOCK>().0.iter().enumerate() {
        ears.play(b.to_vec());
        std::thread::sleep((start + Duration::from_millis(32) * (i as u32 + 1)).saturating_duration_since(Instant::now()));
    }
    start
}
fn main() {
    let (start, heard) = (Instant::now(), Arc::new(Mutex::new(vec![])));
    let into = heard.clone();
    let ears = Ears::new(None, Calls { on_heard: Box::new(move |t, _| into.lock().unwrap().push((Instant::now(), t.to_string()))), ..Default::default() }).unwrap();
    println!("ready after {:.2} s, {:.1} s of work", start.elapsed().as_secs_f64(), cpu());
    memory("when ready");
    let say = |n: &str| {
        let mut a = wav(n);
        a.truncate(a.iter().rposition(|v| v.abs() > 0.01).unwrap() + 800);
        let end = a.len() as f64 / 16000.0;
        a.resize(a.len() + 32000, 0.0);
        let before = heard.lock().unwrap().len();
        let start = play(&ears, &a);
        std::thread::sleep(Duration::from_millis(300));
        // a slow PC still works on it
        for _ in 0..300 { if heard.lock().unwrap().len() > before { break } std::thread::sleep(Duration::from_millis(100)); }
        let Some(last) = heard.lock().unwrap().get(before..).and_then(|h| h.last().cloned()) else { return println!("{n}: nothing was heard") };
        println!("{n}: last word to text {:.2} s  {}", (last.0 - start).as_secs_f64() - end, last.1);
    };
    ["fill", "long", "fix", "after"].into_iter().for_each(say);
    if std::env::args().any(|a| a == "rest") {
        println!("stepped back, as Dive is after a while without use:");
        dive_models::ease::me(true);
        play(&ears, &vec![0.0; 16000 * 5]);
        ["fill", "long", "fix", "after"].into_iter().for_each(say);
        return;
    }
    let talk: Vec<f32> = ["story", "list", "chat", "change", "long"].iter().flat_map(|n| wav(n)).collect();
    let (t, c) = (Instant::now(), cpu());
    play(&ears, &talk);
    println!("somebody talks on for {:.0} s: {:.0} % of a core", t.elapsed().as_secs_f64(), (cpu() - c) / t.elapsed().as_secs_f64() * 100.0);
    memory("after that");
    play(&ears, &vec![0.0; 16000 * 25]);
    let (t, c) = (Instant::now(), cpu());
    play(&ears, &vec![0.0; 16000 * 20]);
    println!("quiet for 20 s: {:.2} % of a core", (cpu() - c) / t.elapsed().as_secs_f64() * 100.0);
    memory("when quiet");
    if std::env::args().any(|a| a == "long") {
        play(&ears, &vec![0.0; 16000 * 30]);
        memory("a minute later");
        say("fill");
        memory("after that");
    }
}
