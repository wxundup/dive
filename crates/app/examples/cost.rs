//! What the whole of Dive costs: start-up, processor and memory, in a throwaway folder. Takes two and a half minutes. The dot is on a desktop nobody sees, on a Mac on a screen that
//! is only made up, or with `here` as the last word on the real one. It opens no microphone and calls no model: a recording is played into it instead.
//! cargo run --release -p dive --example cost [-- key or wake [quiet, talk, "at work" or "not in use"]]
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use dive_app::App;
use dive_types::json;

#[cfg(target_os = "macos")]
#[path = "alone/mac.rs"]
#[allow(dead_code)]
mod alone;

#[cfg(windows)]
mod os {
    use super::*;
    use windows::Win32::Foundation::FILETIME;
    use windows::Win32::System::ProcessStatus::*;
    use windows::Win32::System::SystemInformation::GetSystemTimePreciseAsFileTime;
    use windows::Win32::System::Threading::*;

    fn secs(t: FILETIME) -> f64 { ((t.dwHighDateTime as u64) << 32 | t.dwLowDateTime as u64) as f64 / 1e7 }
    /// Seconds since this program was started, and seconds of one core it has used.
    pub fn so_far() -> (f64, f64) {
        let (mut start, mut end, mut kernel, mut user) = Default::default();
        unsafe {
            GetProcessTimes(GetCurrentProcess(), &mut start, &mut end, &mut kernel, &mut user).expect("the times of this program");
            (secs(GetSystemTimePreciseAsFileTime()) - secs(start), secs(kernel) + secs(user))
        }
    }
    /// Megabytes that are only this program's own.
    pub fn memory() -> usize {
        let mut m = PROCESS_MEMORY_COUNTERS_EX2 { cb: size_of::<PROCESS_MEMORY_COUNTERS_EX2>() as u32, ..Default::default() };
        unsafe { GetProcessMemoryInfo(GetCurrentProcess(), (&raw mut m).cast(), m.cb) }.expect("the memory of this program");
        m.PrivateWorkingSetSize as usize >> 20
    }
    pub fn run(here: bool, work: fn(PathBuf, bool)) {
        use dive_desk::apart;
        dive_desk::dpi_aware();
        if !apart::here() && !here {
            std::process::exit(apart::run_on(&format!("{}-cost-{}", apart::NAME, std::process::id()), 0)); // once more, over there
        }
        let folder = std::env::temp_dir().join(format!("dive_cost_{}", std::process::id()));
        std::fs::create_dir_all(&folder).expect("a folder to work in");
        work(folder.clone(), here);
        let _ = std::fs::remove_dir_all(folder);
        std::process::exit(0);
    }
    pub fn start(folder: PathBuf, _here: bool) -> Arc<App> { App::start(folder, Default::default(), true, |_| std::process::exit(1)) }
}
#[cfg(target_os = "macos")]
mod os {
    use super::*;
    use crate::alone::{self, Alone};

    /// Seconds since this program was started, and seconds of one core it has used.
    pub fn so_far() -> (f64, f64) {
        let mut about: libc::proc_bsdinfo = unsafe { std::mem::zeroed() };
        let size = size_of_val(&about) as i32;
        // SAFETY: the buffer is as large as it says
        unsafe { libc::proc_pidinfo(std::process::id() as i32, libc::PROC_PIDTBSDINFO, 0, (&raw mut about).cast(), size) };
        (dive_types::now() - (about.pbi_start_tvsec as f64 + about.pbi_start_tvusec as f64 / 1e6), dive_mac::cost::mine().work)
    }
    /// Megabytes that are only this program's own.
    pub fn memory() -> usize { dive_mac::cost::mine().own as usize >> 20 }
    pub fn run(here: bool, work: fn(PathBuf, bool)) { alone::run("cost", move |folder| work(folder, here)) }
    /// It looks after the real Mac as it always does, except for the keys and the sound of other apps, for which macOS would ask. No program of a model is started.
    pub fn start(folder: PathBuf, here: bool) -> Arc<App> {
        let mac = Alone::new(&folder, None, true);
        let (made_up, window) = (mac.clone(), if here { Default::default() } else { alone::window() });
        App::start_with(folder, window, |_| std::process::exit(1), move |w| if here { w } else { made_up.world(w) }, move |folder| {
            let pc = dive_core::Pc { keys: false, others: None, ..dive_core::Pc::real(Arc::new(dive_desk::hands::Hands::new())) };
            dive_core::Options { folder, listen: true, linger: 165.0, hands: Some(mac.clone()), eyes: Some(mac.clone()), agent_pc: Some(mac.agent_pc()), pc: Some(pc), brains: Some(Arc::new(|_, _, _| dive_types::failed("no model here"))), ..Default::default() }
        })
    }
}
use os::{memory, so_far};

fn main() {
    os::run(std::env::args().next_back().is_some_and(|a| a == "here"), work)
}
fn work(folder: PathBuf, here: bool) {
    let sound = include_bytes!("../../../tests/sounds/say-story.wav");
    let at = sound.windows(4).position(|w| w == b"data").expect("a wav file") + 8;
    let talk: Vec<f32> = sound[at..].as_chunks::<2>().0.iter().map(|b| i16::from_le_bytes(*b) as f32 / 32768.0).collect();
    let mut n = 1u32;
    let noise: Vec<f32> = (0..64000).map(|_| { n ^= n << 13; n ^= n >> 17; n ^= n << 5; (n as f32 / u32::MAX as f32 - 0.5) * 0.0028 }).collect();

    // with push to talk the microphone stays closed, and there is none called like this
    let mode = std::env::args().nth(1).unwrap_or("key".into());
    std::fs::write(folder.join("config.json"), json!({"model": "haiku", "decider": "off", "mode": mode, "microphone": "none"}).to_string()).expect("the settings");

    let app = os::start(folder, here);
    while app.cues().one.seen().dot.is_none() { std::thread::sleep(Duration::from_millis(2)) }
    println!("the dot    after {:.2} s", so_far().0);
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
    println!("listening  after {:.2} s", so_far().0);
    std::thread::sleep(Duration::from_secs(1));
    let only = std::env::args().nth(2);
    for (name, secs) in [("quiet", 8.0), ("talk", 10.0), ("at work", 8.0), ("not in use", 60.0)] {
        if only.as_ref().is_some_and(|o| o != name) { continue }
        if name == "not in use" { // as after the last command
            app.send(json!({"type": "state", "phase": "idle", "text": ""}));
            play(&noise, dive_core::core::RESTS + 20.0);
        }
        let before = so_far();
        if name == "at work" {
            for i in 0..16 {
                app.send(json!({"type": "state", "phase": "working", "text": format!("Step {i}"), "hint": "", "running": true, "kind": "click"}));
                app.send(json!({"type": "step", "step": {"text": format!("Step {i}"), "kind": "click", "t": 1.0}}));
                std::thread::sleep(Duration::from_millis(500));
            }
        } else {
            play(if name == "talk" { &talk } else { &noise }, secs);
        }
        let after = so_far();
        println!("{name:10} {:.1} % of one core, {} MB, {}", 100.0 * (after.1 - before.1) / (after.0 - before.0), memory(), app.cues().one.seen().what);
        if std::env::var("DIVE_COST_TELL").is_ok() { println!("{:?}", app.cues().one.seen()) }
    }
    drop(ears);
    app.close(); // a model that is still listening when the program ends would crash it
}
