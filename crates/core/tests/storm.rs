//! Everything at once and in real time: somebody talks, types, presses keys and clicks while commands, questions, research and jobs run, and the
//! interface calls back into the core from inside an event. Nothing may wait forever, and closing at any moment has to leave nothing behind.
mod common;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst};
use std::time::{Duration, Instant};

use common::{DEFAULTS, START, Stage, Virtual, World, stage_on};
use dive_core::core::KEY_CODES;
use dive_types::{Value, json};
use rand::{Rng, SeedableRng, rngs::StdRng, seq::IndexedRandom};

const SPEED: f64 = 40.0;
const SAID: [&str; 14] = [
    "Dive open notepad", "dive write a long letter to the bakery", "dive send the letter to my editor", "no I meant the second one", "yes", "no wait", "stop", "dive actually make it shorter |0.4 and friendlier", "and then save it",
    "I think we should go home soon", "dive look up how glass is made", "allow it", "dive when the download is done close the window", "dive sort my notes by topic in the background",
];
/// The same PC worked by voice alone.
const FREE: [&str; 30] = [
    "show numbers", "two", "click three", "double click |0.8 one", "drag one |0.9 to two", "keep scrolling down", "faster", "stop", "show grid", "five", "click", "hide", "hold shift", "release shift", "hold the mouse", "let go", "keep moving left", "press down three times", "start dictation", "I went to the shop comma",
    "scratch that", "spell it a b c", "stop dictation", "go to sleep", "wake up", "again", "undo that", "what can I say", "dive write a long letter to the bakery", "I think we should go home soon",
];
const TYPED: [&str; 7] = ["open calculator", "send the invoice", "stop", "research nowhere at all", "sort my photos in the background", "make it blue", "fail please"];

fn talk() -> Value {
    json!({
        "plan": [["do", 0.4, "Open", "open"], ["do", 0.7, "Click Save", "click"], ["end", "Done"]],
        "plans": [
            ["send", [["do", 0.3, "Write", "type"], ["ask", "send this", ""], ["do", 0.3, "Click Send", "click"], ["end", "Sent"]]], ["look up", [["research", "how glass is made", "", false], ["end", "I'm reading"]]],
            ["research", [["research", "nowhere", "open notepad", true], ["end", "I'm reading"]]], ["when", [["when", "the download is done", "close the window"], ["end", "I'll watch"]]], ["fail", [["do", 0.2, "Try", "click"], ["fail", "It did not work"]]],
            ["letter", [["do", 0.9, "Type", "type"], ["do", 1.5, "Type more", "type"], ["card", "Here it is", {"title": "Letter", "view": {"kind": "table"}}]]],
        ],
        "jobs": [[["do", 1.0, "Read", "read"], ["ask", 0.5, "delete old notes", "del x"], ["end", 0.5, "done", "Sorted", []]], [["do", 2.0, "Look", "look"], ["end", 0.5, "done", "Found", []]]],
        "judge_takes": 0.3, "judge_else": "me", "true": "Editor",
    })
}
/// What the interface might do in the middle of being told something.
fn back(n: &AtomicUsize) -> impl Fn(&World, &Value) + use<'_> {
    move |w, m| {
        let Some(core) = w.core.get().and_then(|c| c.upgrade()) else { return };
        match (n.fetch_add(1, SeqCst) % 5, m["phase"].as_str().unwrap_or("")) {
            (0, "asking") => drop(core.call("answer", json!(true))),
            (1, "asking") => drop(core.call("run", json!("no"))),
            (2, "say") => drop(core.call("dismiss", Value::Null)),
            (3, "working") => drop(core.call("stop", Value::Null)),
            (4, _) => drop(core.snapshot()),
            _ => {}
        }
    }
}
fn poke(s: &Stage, r: &mut StdRng) {
    let c = &s.core;
    match r.random_range(0..16) {
        0..4 => drop(c.call("run", json!(TYPED.choose(r).unwrap()))),
        4 => drop(c.call("stop", Value::Null)),
        5 => drop(c.call("answer", json!(r.random_bool(0.5)))),
        6 => drop(c.call("dismiss", Value::Null)),
        7 => drop(c.call("stop_research", Value::Null)),
        8 => drop(c.call("listen", json!(r.random_bool(0.5)))),
        9 => drop(c.call("set", json!({"mode": (["wake", "open", "key"].choose(r).unwrap()), "fast": r.random_bool(0.5)}))),
        10 => drop(c.call("clear", Value::Null)),
        11 => drop(c.call("ready", Value::Null)),
        12 => c.key(0x1B, true),
        13 => c.quiet.watches().first().map_or((), |w| c.quiet.stop(&w.id)),
        14 => c.ink(r.random_bool(0.5)),
        _ => {
            c.key(KEY_CODES[0].1, true);
            s.w.clock.sleep(r.random_range(0.05..0.6));
            c.key(KEY_CODES[0].1, false);
        }
    }
}
/// Plays one storm. until_quiet: closes only after everything came to rest, otherwise right in the middle.
fn storm(seed: u64, until_quiet: bool, free: bool) {
    let n: &'static AtomicUsize = Box::leak(Box::default());
    let mut cfg = DEFAULTS.clone();
    cfg["hands_free"] = json!(free);
    let s = stage_on(Virtual::free(START, SPEED), &cfg, &talk(), Arc::new(Value::Null), Arc::new(back(n)));
    let over = AtomicBool::new(false);
    let weak = Arc::downgrade(&s.core);
    std::thread::scope(|t| {
        let (s, over) = (&s, &over);
        t.spawn(move || {
            let mut r = StdRng::seed_from_u64(seed);
            while !over.load(SeqCst) {
                s.say(if free { FREE.choose(&mut r) } else { SAID.choose(&mut r) }.unwrap(), false);
            }
        });
        for i in 1..4 {
            t.spawn(move || {
                let mut r = StdRng::seed_from_u64(seed * 10 + i);
                while !over.load(SeqCst) {
                    poke(s, &mut r);
                    s.w.clock.sleep(r.random_range(0.0..1.5));
                }
            });
        }
        let mut r = StdRng::seed_from_u64(seed + 7777);
        std::thread::sleep(Duration::from_millis(if until_quiet { 1500 } else { r.random_range(20..1200) }));
        if !until_quiet {
            s.core.close(); // they go on calling for a moment
        }
        over.store(true, SeqCst);
    });
    if until_quiet {
        let end = Instant::now() + Duration::from_secs(12);
        while !(s.core.free() && s.core.get(|s| s.jobs.is_empty())) {
            if Instant::now() >= end { let l = s.w.log.lock(); println!("LOG {} events", l.len()); for e in l.iter().rev().take(30).rev() { println!("  {}", e.to_string().chars().take(260).collect::<String>()); } }
            assert!(Instant::now() < end, "seed {seed}: it never came to rest: {}", s.core.get(|s| format!("running {} talking {} asking {} command {:?} jobs {}", s.running, s.talking, s.asking, s.command, s.jobs.len())));
            std::thread::sleep(Duration::from_millis(5));
        }
        // and it still does what it is told
        let before = s.mind.s.lock().recent.len();
        s.core.submit("open calculator");
        while s.mind.s.lock().recent.len() == before {
            assert!(Instant::now() < end, "seed {seed}: the next command did not begin");
            std::thread::sleep(Duration::from_millis(5));
        }
        s.core.close();
        // closing waits two seconds for them, which are only 50 ms here, and a busy PC may need more
        let begun = Instant::now();
        while s.core.threads() > 0 {
            assert!(begun.elapsed() < Duration::from_secs(5), "seed {seed}: {} threads did not end", s.core.threads());
            std::thread::sleep(Duration::from_millis(5));
        }
        if begun.elapsed() > Duration::from_millis(4) {
            println!("{seed}: the last thread ended {} ms later", begun.elapsed().as_millis());
        }
    }
    let count = |who: &str, what: &str| s.w.log.lock().iter().filter(|e| e[1] == who && (e[2] == what || e[2]["phase"] == what)).count();
    println!("{seed}: {} commands, {} steers, {} questions, {} research, {} jobs, {} stops, {} events", count("agent", "run"), count("agent", "steer"), count("send", "asking"), count("agent", "research"), count("work", "start"), count("agent", "stop"), n.load(SeqCst));
    let folder = s.folder.clone();
    drop(s);
    let end = Instant::now() + Duration::from_secs(15);
    while weak.strong_count() > 0 {
        assert!(Instant::now() < end, "seed {seed}: {} still hold the core", weak.strong_count());
        std::thread::sleep(Duration::from_millis(5));
    }
    let _ = std::fs::remove_dir_all(folder);
}
fn storms(from: u64, until_quiet: bool, free: bool) {
    let many = std::env::var("STORMS").ok().and_then(|n| n.parse().ok()).unwrap_or(12);
    let (to, done) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        for seed in from..from + many {
            storm(seed, until_quiet, free);
        }
        let _ = to.send(());
    });
    // a deadlock would otherwise hang the test
    if let Err(e) = done.recv_timeout(Duration::from_secs(20 + many * 6)) {
        panic!("{e}: see above, or everybody waits for each other");
    }
}
#[test]
fn comes_to_rest() {
    storms(1000, true, false);
}
#[test]
fn hands_free_comes_to_rest() {
    storms(3000, true, true);
}
#[test]
fn closing_while_the_voice_works() {
    storms(4000, false, true);
}
#[test]
fn closing_in_the_middle() {
    storms(2000, false, false);
}
#[test]
fn closing_is_never_a_yes() {
    let s = stage_on(Virtual::free(START, SPEED), &DEFAULTS, &talk(), Arc::new(Value::Null), Arc::new(|_, _| ()));
    std::thread::scope(|t| {
        let asked: Vec<_> = ["send this", "delete that", "buy it"].map(|what| t.spawn(|| s.core.confirm(what, ""))).into();
        let end = Instant::now() + Duration::from_secs(5);
        while !s.core.get(|s| s.asking) {
            assert!(Instant::now() < end);
            std::thread::sleep(Duration::from_millis(1));
        }
        std::thread::sleep(Duration::from_millis(50));
        assert_eq!(s.w.log.lock().iter().filter(|e| e[2]["phase"] == "asking").count(), 1, "one question at a time");
        s.core.close();
        assert!(asked.into_iter().all(|a| !a.join().unwrap()), "one is open and two wait for their turn");
    });
    let _ = std::fs::remove_dir_all(&s.folder);
}
