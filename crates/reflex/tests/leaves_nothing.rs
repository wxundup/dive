//! In a program of its own, because it measures memory.
mod common;

use std::sync::{Arc, Mutex};

use common::{Hands, Shared, fill};
use dive_reflex::Reflex;
use dive_types::{Area, Picture, Result};

const SIZE: Area = (0, 0, 200, 100);

fn picture() -> Picture {
    let mut p = Picture { w: 200, h: 100, rgb: vec![255; 60_000] };
    fill(&mut p, (100, 40, 120, 60), [230, 30, 30]);
    p
}
/// On the real clock, like the tests in Python.
fn run_with(code: &str, avoid: Vec<Area>, there: bool) -> (Result<String>, Vec<String>) {
    let did: Shared<Vec<String>> = Arc::new(Mutex::new(vec![]));
    let hands = Hands { did: did.clone(), clock: None, there };
    let told = Reflex::new(Box::new(|_| picture()), Box::new(hands), Box::new(|x, y| (x, y)), avoid).run(code, SIZE, 0.3, SIZE, None);
    let did = did.lock().unwrap().clone();
    (told, did)
}
fn run(code: &str) -> (Result<String>, Vec<String>) {
    run_with(code, vec![], true)
}
/// What holds itself goes with the reflex: a list in itself, functions that call themselves, a dict, something written onto a function.
#[test]
fn leaves_nothing() {
    #[cfg(target_os = "macos")]
    let mine = || dive_mac::cost::mine().own as i64;
    #[cfg(windows)]
    let mine = || {
        use windows::Win32::System::{ProcessStatus::*, Threading::GetCurrentProcess};
        let mut m = PROCESS_MEMORY_COUNTERS_EX::default();
        unsafe { GetProcessMemoryInfo(GetCurrentProcess(), (&raw mut m).cast(), size_of_val(&m) as u32) }.unwrap();
        m.PrivateUsage as i64
    };
    for code in [
        "def step(s):\n    a = [0]*50000\n    a.append(a)\n    return 'ok'", "def step(s):\n    a = [0]*50000\n    def f(n): return f(n-1) if n else len(a)\n    return str(f(3))",
        "def step(s):\n    d = {'a': [0]*50000}\n    d['d'] = [(d, 1)]\n    return 'ok'", "def step(s):\n    a = [0]*50000\n    def f(): return a\n    f.count = [f]\n    return 'ok'",
    ] {
        assert!(run(code).0.unwrap().contains("finished"), "{code}");
        let before = mine();
        (0..60).for_each(|_| drop(run(code)));
        let more = (mine() - before) >> 20;
        assert!(more < 20, "{more} MB stay behind after {code}"); // one run holds 1 MB
    }
}
