//! Dive: say what you want done on this PC, and it is done.
#![windows_subsystem = "windows"]
use std::io::{BufRead, Write};
use std::sync::{Arc, OnceLock, mpsc};

use dive_core::{Core, Options};
use dive_types::{Value, home};
use windows::Win32::Foundation::{ERROR_ALREADY_EXISTS, GetLastError};
use windows::Win32::System::Console::{ATTACH_PARENT_PROCESS, AttachConsole};
use windows::Win32::System::Threading::{CreateEventW, CreateMutexW, INFINITE, SetEvent, WaitForSingleObject};
use windows::Win32::UI::Shell::SetCurrentProcessExplicitAppUserModelID;
use windows::Win32::UI::WindowsAndMessaging::{ASFW_ANY, AllowSetForegroundWindow, MB_ICONERROR, MessageBoxW};
use windows::core::{HSTRING, w};

const HELP: &str = "Dive, voice control for Windows

dive                  start it, or open the window of the one that runs
dive --hidden         start without opening the window
dive --do \"COMMAND\"   run one typed command and exit
dive --get-models     download what is missing of the speech models and the font
dive --forget-key     remove the stored OpenRouter key
dive --version";

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().is_some_and(|a| a == "--controls") {
        dive_desk::dpi_aware();
        return dive_desk::controls::serve(&args[1..]);
    }
    if let [on, desk, _, ..] = &args[..] && on == "--on-desk" {
        std::process::exit(dive_desk::apart::run_on(desk, 3)); // a background job, on a desktop of its own
    }
    if !args.is_empty() {
        unsafe { let _ = AttachConsole(ATTACH_PARENT_PROCESS); } // a program with windows has no console of its own to print to
    }
    dive_desk::dpi_aware();
    match args.first().map(String::as_str) {
        None | Some("--hidden") => run(args.is_empty()),
        Some("--do") if args.len() == 2 => one(&args[1]),
        Some("--get-models") => std::process::exit(dive_ears::get_models::main(&args[1..])),
        Some("--forget-key") => dive_models::keystore::remove(),
        Some("--version") => println!("Dive {}", env!("CARGO_PKG_VERSION")),
        Some(a) => {
            println!("{HELP}");
            std::process::exit(if matches!(a, "-h" | "--help") { 0 } else { 2 });
        }
    }
}

fn run(open: bool) {
    let show = unsafe {
        let _running = CreateMutexW(None, false, w!("DiveVoiceControl"));
        let first = GetLastError() != ERROR_ALREADY_EXISTS;
        let show = CreateEventW(None, false, false, w!("DiveShowWindow"));
        if !first { // a second start just opens the window of the first, and lets it come to the front
            let _ = AllowSetForegroundWindow(ASFW_ANY);
            if let Ok(show) = show { let _ = SetEvent(show); }
            return;
        }
        let _ = SetCurrentProcessExplicitAppUserModelID(w!("Dive.VoiceControl"));
        show
    };
    let (done, over) = mpsc::channel::<Option<String>>();
    let app = dive_app::App::start(home(), Default::default(), true, move |why| { let _ = done.send(why.map(String::from)); });
    if open { app.open() }
    if let Ok(show) = show {
        let (mine, show) = (app.clone(), show.0 as isize);
        std::thread::spawn(move || while unsafe { WaitForSingleObject(windows::Win32::Foundation::HANDLE(show as _), INFINITE) }.0 == 0 { mine.open() });
    }
    if let Ok(Some(why)) = over.recv() {
        unsafe { MessageBoxW(None, &HSTRING::from(format!("Dive could not show its window: {why}")), w!("Dive"), MB_ICONERROR); }
    }
    std::process::exit(0); // without waiting for a model that is still answering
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
    std::process::exit(0);
}
