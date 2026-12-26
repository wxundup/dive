//! What a waiting Claude costs, and how long its first word takes after a rest. Asks Claude Haiku eight short questions.
//! cargo run --release -p dive-models --example rest
use std::time::{Duration, Instant};

use dive_models::claude::Claude;
use dive_types::Brain;

/// (seconds of work, MB of its own)
#[cfg(target_os = "macos")]
fn cost(pid: u32) -> (f64, usize) {
    let c = dive_mac::cost::of(pid);
    (c.work, c.own as usize >> 20)
}
#[cfg(windows)]
fn cost(pid: u32) -> (f64, usize) {
    use windows::Win32::Foundation::FILETIME;
    use windows::Win32::System::{ProcessStatus::*, Threading::*};
    let secs = |t: FILETIME| ((t.dwHighDateTime as u64) << 32 | t.dwLowDateTime as u64) as f64 / 1e7;
    let (mut a, mut b, mut kernel, mut user) = Default::default();
    let mut m = PROCESS_MEMORY_COUNTERS_EX2 { cb: size_of::<PROCESS_MEMORY_COUNTERS_EX2>() as u32, ..Default::default() };
    unsafe {
        let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_VM_READ, false, pid).expect("the program");
        GetProcessTimes(p, &mut a, &mut b, &mut kernel, &mut user).expect("its times");
        GetProcessMemoryInfo(p, (&raw mut m).cast(), m.cb).expect("its memory");
    }
    (secs(kernel) + secs(user), m.PrivateWorkingSetSize as usize >> 20)
}
fn main() {
    let c = Claude::new("haiku", |_| (), "Answer with one word.", false).expect("Claude Code");
    assert!(c.warm(30.0), "{:?}", c.error());
    let first = |what: &str| {
        let t = Instant::now();
        c.ask("Say yes.", &[], false, &|| Ok(())).expect("asked");
        c.next(&|| Ok(())).expect("an answer");
        let ms = t.elapsed().as_millis();
        while let Ok(Some(_)) = c.next(&|| Ok(())) {}
        println!("{what:22} first word after {ms} ms, {} MB", cost(c.pid()).1);
    };
    for rest in [false, true, false, true] {
        first("awake");
        first("awake");
        c.rest(rest);
        std::thread::sleep(Duration::from_secs(1));
        let before = cost(c.pid());
        std::thread::sleep(Duration::from_secs(8));
        let after = cost(c.pid());
        println!("{:22} {:.2} % of one core, {} MB", if rest { "waits, resting" } else { "waits" }, (after.0 - before.0) / 8.0 * 100.0, after.1);
        c.rest(false);
        first("after waiting");
    }
}
