//! How long the core itself takes, without the models and the windows, and what it costs while nothing happens. The same as tests/golden/core_speed.py.
//! cargo test --release -p dive-core --test speed -- --ignored --nocapture
mod common;
use std::sync::Arc;
use std::time::{Duration, Instant};

use common::{DEFAULTS, FakeEars, FakeEyes, FakeHands, FakeMind, START, Virtual, World};
use dive_core::{Core, Options, Pc};
use dive_types::{Value, json};
use parking_lot::Mutex;

const IDLE: u64 = 20;
/// Seconds of the processor that this program took so far.
#[cfg(target_os = "macos")]
fn busy() -> f64 { dive_mac::cost::mine().work }
#[cfg(windows)]
fn busy() -> f64 {
    use windows::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};
    let mut t = [windows::Win32::Foundation::FILETIME::default(); 4];
    let [a, b, kernel, user] = &mut t;
    unsafe { GetProcessTimes(GetCurrentProcess(), a, b, kernel, user) }.unwrap();
    [t[2], t[3]].iter().map(|t| ((t.dwHighDateTime as u64) << 32 | t.dwLowDateTime as u64) as f64 / 1e7).sum()
}
fn middle(what: &str, mut all: Vec<Duration>) {
    all.sort();
    let ms = |i: usize| all[i].as_secs_f64() * 1000.0;
    println!("{what}: {:.3} ms, 95% under {:.3} ms", ms(all.len() / 2), ms(all.len() * 95 / 100));
}
#[test]
#[ignore = "a measurement"]
fn speed() {
    let folder = std::env::temp_dir().join(format!("dive_core_speed_{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("config.json"), json!({"model": "haiku", "decider": "off"}).to_string()).unwrap();
    let mut now = DEFAULTS.clone();
    now["plan"] = json!([["end", "Done"]]);
    now["judge_takes"] = json!(0.005);
    now["judge_else"] = json!("me");
    now["front"] = json!(["Editor", (0..60).map(|i| json!(["button", format!("Control number {i}"), ""])).collect::<Vec<_>>()]);
    let w = World::new(Virtual::free(START, 1.0), now, Arc::new(Value::Null));
    let hands = FakeHands::new(w.clone());
    let mind = Arc::new(FakeMind { id: 0, w: w.clone(), hands: hands.clone(), s: Mutex::default(), asks: Mutex::default() });
    let c = Core::new(Options {
        send: Arc::new(|m| drop(m.to_string())),
        folder: folder.clone(),
        hands: Some(hands),
        eyes: Some(Arc::new(FakeEyes(w.clone()))),
        mind: Some(mind),
        ears: Some(Arc::new(FakeEars { w: w.clone(), other: Mutex::default() })),
        // hears the keyboard as the finished program does. Nothing is pressed here
        pc: Some(Pc { has_claude: Arc::new(|| true), down: Arc::new(dive_core::keys::down), keys: true, ..Default::default() }),
        ..Default::default()
    });
    w.core.set(Arc::downgrade(&c)).unwrap();
    let nap = |ms: f64| std::thread::sleep(Duration::from_secs_f64(ms / 1000.0));
    nap(3000.0);
    let (cpu, at) = (busy(), Instant::now());
    std::thread::sleep(Duration::from_secs(IDLE));
    println!("idle: {:.3} % of one processor core", (busy() - cpu) / at.elapsed().as_secs_f64() * 100.0);

    let spoken = |what: &str, text: &str, before: &dyn Fn()| {
        let mut all = vec![];
        for i in 0..100 {
            before();
            let text = &text.replace('#', &i.to_string()); // an answer about the same words would be remembered
            let words: Vec<&str> = text.split(' ').collect();
            (1..=words.len()).for_each(|n| c.on_partial(&words[..n].join(" "), false));
            w.ran.lock().take();
            let at = Instant::now();
            c.on_heard(text, false);
            while w.ran.lock().is_none() { nap(0.2) }
            all.push(w.ran.lock().unwrap() - at);
            while !c.free() { nap(1.0) }
            nap(20.0);
        }
        middle(what, all);
    };
    spoken("by name, from on_heard to run", "Hey Dive open the blue notebook", &|| ());
    spoken("right after an answer, a judge that takes 5 ms", "make line # a bit shorter", &|| {
        let now = c.now();
        c.set(|s| (s.window_until, s.named, s.question) = (now + 60.0, false, false));
    });
    let mut all = vec![];
    for i in 0..40 {
        c.set(|s| s.running = true);
        let d = c.clone();
        let t = std::thread::spawn(move || { d.confirm("send it", ""); Instant::now() });
        nap(300.0 + (i % 7) as f64); // sooner, it would count as something they were saying already
        let at = Instant::now();
        c.on_heard("yes", false);
        all.push(t.join().unwrap() - at);
        c.set(|s| s.running = false);
    }
    middle("a yes, from on_heard to the step going on", all);
    let at = Instant::now();
    c.close();
    println!("closing: {:.1} ms, {} threads left", at.elapsed().as_secs_f64() * 1000.0, c.threads());
    let _ = std::fs::remove_dir_all(folder);
}
