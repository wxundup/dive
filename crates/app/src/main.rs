//! Dive: say what you want done on this computer, and it is done.
#![windows_subsystem = "windows"]
use std::io::{BufRead, Write};
use std::sync::{Arc, OnceLock, mpsc};

use dive_core::{Core, Options};
use dive_types::{Value, home};

#[cfg(windows)]
mod install;
mod proxy;
mod agents;
#[cfg_attr(windows, path = "win.rs")]
#[cfg_attr(target_os = "macos", path = "mac.rs")]
mod sys;

fn main() {
    sys::main(begin);
}
fn begin() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().is_some_and(|a| a == "--controls") {
        dive_desk::dpi_aware();
        return dive_desk::controls::serve(&args[1..]);
    }
    if let [on, desk, _, ..] = &args[..] && on == "--on-desk" {
        std::process::exit(dive_desk::apart::run_on(desk, 3)); // a background job, on a desktop of its own
    }
    #[cfg(windows)]
    if args.is_empty() && install::is_one() { return install::run() }
    if args.first().is_some_and(|a| a == "--mcp") { return agents::serve() }
    if !args.is_empty() {
        sys::console();
    }
    dive_desk::dpi_aware();
    if args.first().is_none_or(|a| matches!(&**a, "--hidden" | "--after" | "--do" | "--get-models")) { proxy::use_that_of_the_system() }
    match args.first().map(String::as_str) {
        None | Some("--hidden" | "--after") => {
            if let [.., how, before] = &args[..] && how == "--after" && let Ok(before) = before.parse() { sys::after(before) }
            run(args.first().is_none_or(|a| a != "--hidden"))
        }
        Some("--do") if args.len() == 2 => one(&args[1]),
        Some("--guard") => dive_app::update::guard(&args[1..], sys::after, sys::runs),
        Some("--quit") => std::process::exit(sys::quit()),
        Some("--get-models") => std::process::exit(dive_ears::get_models::main(&args[1..])),
        #[cfg(target_os = "macos")]
        Some("--uninstall") => std::process::exit(sys::uninstall()),
        #[cfg(windows)]
        Some("--start-menu") => if let Err(e) = dive_desk::win::in_start_menu() {
            eprintln!("{e}");
            std::process::exit(1);
        },
        Some("--forget-key") => {
            dive_models::keystore::remove();
            dive_models::keystore::remove_as(dive_models::own::KEY);
        }
        Some("--version") => println!("Dive {}", env!("CARGO_PKG_VERSION")),
        Some(a) => {
            println!("{}", sys::HELP);
            std::process::exit(if matches!(a, "-h" | "--help") { 0 } else { 2 });
        }
    }
}

fn run(open: bool) {
    // on a Mac the first thread would go on without this one
    let Some(door) = sys::first() else { sys::end(0) };
    // one that came while Dive ran takes its place first
    if dive_app::update_at_start(open) { sys::end(0) }
    let (done, over) = mpsc::channel::<Option<String>>();
    let app = dive_app::App::start(home(), Default::default(), true, move |why| { let _ = done.send(why.map(String::from)); });
    if open { app.open() }
    let gives = app.clone();
    std::thread::spawn(move || sys::agents(move |line| gives.for_agent(line)));
    let (mine, last) = (app.clone(), app);
    door.answer(move || mine.open(), move || last.quit());
    if let Ok(Some(why)) = over.recv() { sys::warn(&format!("Dive could not show its window: {why}")) }
    sys::end(0); // without waiting for a model that is still answering
}

/// Runs one typed command, prints its steps and answers, and asks here before anything risky.
fn one(command: &str) {
    let (to, events) = mpsc::channel::<Value>();
    let core: Arc<Core> = Core::new(Options { send: Arc::new(move |m| { let _ = to.send(m); }), ..Default::default() });
    static CORE: OnceLock<Arc<Core>> = OnceLock::new();
    let _ = CORE.set(core.clone());
    core.submit(command);
    let mut asked = false;
    for m in events {
        match (m["type"].as_str().unwrap_or(""), m["phase"].as_str().unwrap_or("")) {
            ("step", _) => println!("{} {}", m["step"]["t"], m["step"]["text"].as_str().unwrap_or("")),
            ("state", "asking") if !asked => {
                asked = true;
                print!("{}\n{}\nAllow? [y/N] ", m["text"].as_str().unwrap_or(""), m["code"].as_str().unwrap_or(""));
                let _ = std::io::stdout().flush();
                let mut line = String::new();
                let yes = std::io::stdin().lock().read_line(&mut line).is_ok() && line.trim().eq_ignore_ascii_case("y");
                core.answer(yes);
            }
            ("state", phase) => {
                asked &= phase == "asking";
                if phase == "say" && m["running"] != true {
                    println!("{}", m["text"].as_str().unwrap_or(""));
                    if core.quiet.work.live().is_empty() && core.quiet.watches().is_empty() { break }
                }
            }
            ("history", _) if m["tasks"][0].is_object() => { println!("{}", m["tasks"][0]["result"].as_str().unwrap_or("")); break }
            _ => {}
        }
    }
    core.close();
    sys::end(0);
}
