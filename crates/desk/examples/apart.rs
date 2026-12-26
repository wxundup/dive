//! Works programs on a desktop nobody sees, with the tools of a background job. Every argument is one step:
//! open:APP|FILE  windows  read:TITLE  look:FILE.jpg|TITLE  act:[STEPS]  act:TITLE|[STEPS]  wait:SECONDS
use dive_desk::{apart, bench::Bench};
use dive_types::{Value, json};
use std::time::{Duration, Instant};

fn main() {
    dive_desk::dpi_aware();
    let args: Vec<String> = std::env::args().skip(1).collect();
    if !apart::here() {
        let before = apart::theirs();
        let line: Vec<String> = std::env::args().map(|a| format!("\"{}\"", a.replace('"', "\\\""))).collect();
        let exe = std::env::current_exe().unwrap();
        let mut c = std::process::Command::new(&exe); // once more, on the desktop, through the same door as a job
        c.arg("--on").args(&args);
        if std::env::args().nth(1).as_deref() != Some("--on") {
            let _ = (c.status(), line);
            println!("new on their desktop: {:?}", apart::theirs().into_iter().filter(|w| !before.contains(w)).collect::<Vec<_>>());
            return;
        }
        // --on: this process becomes the one that starts the rest there
        std::process::exit(apart::run_on(&format!("{}-{}", apart::NAME, std::process::id()), 0));
    }
    #[cfg(windows)] // all that is started from here ends with this program. On a Mac it does so anyway
    let cage = dive_desk::browser::Cage::new().unwrap();
    #[cfg(windows)]
    cage.take(unsafe { windows::Win32::System::Threading::GetCurrentProcess() }).unwrap();
    let mut bench = Bench::new().unwrap();
    for a in args.iter().filter(|a| *a != "--on") {
        let (what, rest) = a.split_once(':').unwrap_or((a, ""));
        let t = Instant::now();
        let given = match what {
            "wait" => { std::thread::sleep(Duration::from_secs_f64(rest.parse().unwrap())); continue }
            "open" => { let (app, file) = rest.split_once('|').unwrap_or((rest, "")); json!({"app": app, "file": file}) }
            "act" => { let (title, steps) = if rest.starts_with('[') { ("", rest) } else { rest.split_once('|').unwrap() }; json!({"window": title, "steps": serde_json::from_str::<Value>(steps).unwrap()}) }
            "look" => json!({"window": rest.split_once('|').map_or("", |r| r.1)}),
            _ => json!({"window": rest}),
        };
        println!("\n> {a}");
        match bench.run(what, given.as_object().unwrap()) {
            Ok(all) => for c in all {
                if let Some(t) = c["text"].as_str() { println!("{t}") }
                if let Some(d) = c["data"].as_str() { use base64::Engine; std::fs::write(rest.split('|').next().unwrap(), base64::engine::general_purpose::STANDARD.decode(d).unwrap()).unwrap() }
            },
            Err(e) => println!("ERROR {e}"),
        }
        println!("[{:?}]", t.elapsed());
    }
    std::process::exit(0);
}
