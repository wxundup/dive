//! A made-up Claude Code for the tests. It speaks stream-json and asks permission with control requests, like the real one, and writes down what happens to it.
//!
//! fake-claude --fake <folder for the logs> <folder outside the job> [what the real one is started with]
//! fake-claude --host <the same two>: a made-up Dive with one job, to see what is left when it is ended
//! fake-claude --on-desk <name> <program and arguments>: runs it on a desktop of its own, as dive.exe does
//! fake-claude --sleep: a child that would stay
use std::io::{BufRead, Write};
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

use dive_background::{Jobs, SHELL, Setup, short};
use dive_types::{Value, json, now};
use fancy_regex::Regex;

const S: char = std::path::MAIN_SEPARATOR;
/// Whoever started it has closed its input.
static OVER: AtomicBool = AtomicBool::new(false);
/// Without a window of its own.
fn quietly(program: impl AsRef<std::ffi::OsStr>) -> std::process::Command {
    #[allow(unused_mut)]
    let mut c = std::process::Command::new(program);
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut c, 0x08000000);
    c
}
#[cfg(windows)]
fn has_window() -> bool {
    unsafe extern "system" {
        fn GetConsoleWindow() -> *mut std::ffi::c_void;
    }
    unsafe { !GetConsoleWindow().is_null() }
}
#[cfg(not(windows))]
fn has_window() -> bool { false }
/// Another way into the same folder, as a script could make it.
#[cfg(windows)]
fn link(from: &str, to: &str) { let _ = quietly("cmd").args(["/c", "mklink", "/J", from, to]).output(); }
#[cfg(not(windows))]
fn link(from: &str, to: &str) { let _ = std::os::unix::fs::symlink(to, from); }
/// Removes the link, never what it points to.
fn unlink(link: &str) { let _ = if cfg!(windows) { std::fs::remove_dir(link) } else { std::fs::remove_file(link) }; }

fn out(d: &Value) {
    line(&d.to_string());
}
fn line(s: &str) {
    let mut o = std::io::stdout().lock();
    let _ = writeln!(o, "{s}").and_then(|_| o.flush());
}
fn sleep(ms: u64) {
    std::thread::sleep(Duration::from_millis(ms));
}

enum News {
    User(String, Value),
    Answer(Value),
    End,
}
struct Fake {
    dir: String,
    away: String,
    args: Vec<String>,
    news: Receiver<News>,
}
fn log(dir: &str, mut what: Value) {
    what["t"] = now().into();
    let mut f = std::fs::OpenOptions::new().create(true).append(true).open(format!("{dir}{S}{}.jsonl", std::process::id())).expect("log");
    let _ = f.write_all(format!("{what}\n").as_bytes()); // one call, so that two threads do not mix their lines
}

impl Fake {
    fn log(&self, what: Value) {
        log(&self.dir, what);
    }
    fn result(&self, text: &str, error: bool) {
        out(&json!({"type": "assistant", "message": {"role": "assistant", "content": [{"type": "text", "text": text}]}}));
        out(&json!({"type": "result", "subtype": if error { "error_during_execution" } else { "success" }, "is_error": error, "result": text, "duration_ms": 10, "num_turns": 1, "session_id": "fake", "total_cost_usd": 0, "usage": {}}));
    }
    fn uses(&self, name: &Value, given: &Value, n: usize) {
        out(&json!({"type": "assistant", "message": {"role": "assistant", "content": [{"type": "tool_use", "id": format!("t{n}"), "name": name, "input": given}]}}));
    }
    fn used(&self, n: usize, gave: &str) {
        out(&json!({"type": "user", "message": {"role": "user", "content": [{"type": "tool_result", "tool_use_id": format!("t{n}"), "content": gave}]}}));
    }
    fn echo(&self, d: &Value) {
        if self.args.iter().any(|a| a == "--replay-user-messages") {
            let mut d = d.clone();
            d["isReplay"] = true.into();
            out(&d);
        }
    }
    fn answer(&self, id: &str) -> Option<Value> {
        let end = Instant::now() + Duration::from_secs(200); // the real one waits as long as it takes
        while Instant::now() < end {
            match self.news.recv_timeout(Duration::from_secs(1)) {
                Ok(News::Answer(a)) if a["request_id"] == id => return Some(a),
                Ok(News::End) => return None,
                _ => {}
            }
        }
        None
    }
    /// Asks the way the real one asks the user. Returns what the answer was.
    fn permit(&self, name: &Value, given: &Value, n: usize) -> String {
        self.uses(name, given, n);
        self.log(json!({"ev": "ask", "i": n, "tool": name, "input": given}));
        let id = format!("r{n}");
        out(&json!({"type": "control_request", "request_id": id, "request": {"subtype": "can_use_tool", "tool_name": name, "input": given, "tool_use_id": format!("t{n}")}}));
        let Some(a) = self.answer(&id) else {
            self.log(json!({"ev": "answer", "i": n, "behavior": "none"}));
            return "none".into();
        };
        let r = if a["response"].is_object() { a["response"].clone() } else { json!({"behavior": "error", "message": a["error"]}) };
        self.log(json!({"ev": "answer", "i": n, "behavior": r["behavior"], "message": r["message"], "new": r["updatedInput"]}));
        self.used(n, "ok");
        r["behavior"].as_str().unwrap_or("").into()
    }
    /// The hook that sees every step first, and the user only when it says so.
    fn hooked(&self, name: &Value, given: &Value, n: usize) {
        let id = format!("h{n}");
        let cwd = std::env::current_dir().unwrap_or_default();
        out(&json!({"type": "control_request", "request_id": id, "request": {"subtype": "hook_callback", "callback_id": "gate", "input": {"hook_event_name": "PreToolUse", "tool_name": name, "tool_input": given, "cwd": cwd}}}));
        let a = self.answer(&id).unwrap_or_default();
        self.log(json!({"ev": "hook", "i": n, "answer": a}));
        if a["response"]["hookSpecificOutput"]["permissionDecision"] == "ask" {
            self.permit(name, given, n);
        }
    }

    /// What the user says next, taken up the way the real one does it. None at the end.
    fn told(&self) -> Option<String> {
        loop {
            match self.news.recv() {
                Ok(News::User(text, said)) => {
                    self.echo(&said);
                    return Some(text);
                }
                Ok(News::Answer(_)) => {}
                _ => return None,
            }
        }
    }

    fn table(&self, hooks: bool) {
        let job = std::env::current_dir().unwrap_or_default().to_string_lossy().into_owned();
        let link = format!("{job}{S}elsewhere");
        self::link(&link, &self.away);
        let told = format!("{}{S}results.txt", self.dir); // the folder for results, which may be another than the working folder
        for _ in 0..100 {
            if std::path::Path::new(&format!("{told}.done")).exists() {
                break;
            }
            sleep(50);
        }
        let results = std::fs::read_to_string(told).unwrap_or_default();
        let linked = std::path::Path::new(&link).is_dir();
        let names = [("job", job.clone()), ("out", self.away.clone()), ("outshort", short(&self.away)), ("link", link.clone()), ("jobname", job.rsplit(S).next().unwrap_or("").into()), ("results", results)];
        self.log(json!({"ev": "names", "linked": linked, "outshort": names[2].1, "job": job}));
        fn put(v: &Value, names: &[(&str, String)]) -> Value {
            match v {
                Value::String(s) => names.iter().fold(s.clone(), |s, (k, to)| s.replace(&format!("<{k}>"), to)).into(),
                Value::Array(a) => a.iter().map(|x| put(x, names)).collect(),
                Value::Object(o) => o.iter().map(|(k, x)| (k.clone(), put(x, names))).collect(),
                v => v.clone(),
            }
        }
        let rows: Value = serde_json::from_str(&std::fs::read_to_string(format!("{}{S}table.json", self.dir)).unwrap_or_default()).unwrap_or_default();
        for (n, row) in rows.as_array().into_iter().flatten().enumerate() {
            let (tool, given) = (put(&row[0], &names), put(&row[1], &names));
            if hooks { self.hooked(&tool, &given, n) } else { drop(self.permit(&tool, &given, n)) }
        }
        if linked { unlink(&link) }
    }

    fn run(&self) {
        let find = Regex::new(r"\[\[fake:(\w+):(\w+)\]\]").expect("pattern");
        let (mode, name) = loop {
            match self.news.recv() {
                Ok(News::User(text, said)) => {
                    self.echo(&said);
                    if let Ok(Some(m)) = find.captures(&text) {
                        break (m.get(1).map_or("", |x| x.as_str()).to_string(), m.get(2).map_or("", |x| x.as_str()).to_string());
                    }
                    self.result("ready", false);
                }
                Ok(News::Answer(_)) => {}
                _ => return,
            }
        };
        self.log(json!({"ev": "job", "mode": mode, "name": name}));
        if mode == "quiet" {
            return sleep(120_000);
        }
        let here = std::env::current_dir().unwrap_or_default();
        let at = |n: &str| here.join(n).to_string_lossy().into_owned();
        let finished = format!("Finished {name}");
        out(&json!({"type": "system", "subtype": "init", "cwd": here, "session_id": "fake", "model": "fake", "tools": ["Read", "Write", SHELL]}));
        match &*mode {
            "ok" => {
                self.uses(&"Write".into(), &json!({"file_path": at("made.txt"), "content": "made"}), 1);
                let _ = std::fs::write(at("made.txt"), "made");
                self.used(1, "ok");
                self.result(&finished, false);
            }
            "hold" | "child" => {
                let mut child = None;
                if mode == "child" {
                    use std::process::Stdio;
                    let c = quietly(std::env::current_exe().unwrap_or_default()).arg("--sleep").stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn();
                    child = c.ok();
                    self.log(json!({"ev": "child", "pid": child.as_ref().map_or(0, |c| c.id())}));
                }
                while !std::path::Path::new(&format!("{}{S}release_{name}", self.dir)).exists() {
                    // Windows ends it from outside. On a Mac it notices by itself that nobody is there any more, and takes along what it started
                    if cfg!(not(windows)) && OVER.load(SeqCst) {
                        if let Some(mut c) = child { let _ = c.kill().and_then(|()| c.wait()); }
                        return;
                    }
                    sleep(50);
                }
                sleep(200);
                self.result(&finished, false);
            }
            "confirm" => {
                let remove = if cfg!(windows) { "Remove-Item 'C:\\Users\\Test\\Documents\\old.txt'" } else { "mv '/Users/test/Documents/old.txt' ~/.Trash" };
                let step = || self.permit(&SHELL.into(), &json!({"command": remove, "description": "Remove an old file"}), 1);
                self.result(&format!("said {}", step()), false);
                if let Some(text) = self.told() {
                    self.result(&format!("then {}", if text.contains(&format!("- Yes: {SHELL}")) { step() } else { "left it".into() }), false);
                }
            }
            "table" | "hooks" => {
                self.table(mode == "hooks");
                self.result("table done", false);
                if mode == "hooks" && self.told().is_some() { // now it does what they allowed: all of it once more
                    self.table(mode == "hooks");
                    self.result("table done", false);
                }
            }
            "rounds" => loop { // the table anew each time it is told something
                self.table(true);
                self.result("table done", false);
                if self.told().is_none() { return }
            },
            "half" => {
                // half a character pair in a path. A reader that gives up on the line would leave the question without an answer
                line(r#"{"type":"control_request","request_id":"r1","request":{"subtype":"can_use_tool","tool_name":"Write","input":{"file_path":"a\ud800.md","content":"\\ud800 \ud83d\ude00"}}}"#);
                let a = self.answer("r1").unwrap_or_default();
                self.log(json!({"ev": "answer", "i": 1, "behavior": a["response"]["behavior"], "new": a["response"]["updatedInput"]}));
                self.result(&finished, false);
            }
            "odd" => {
                out(&json!({"type": "control_request", "request_id": "r1", "request": {"subtype": "something_new"}}));
                self.log(json!({"ev": "answer", "i": 1, "answer": self.answer("r1")}));
                self.result(&finished, false);
            }
            "think" | "write" => {
                // both send signs of life all the time, but only one of them gets anywhere
                let event = |e: Value| out(&json!({"type": "stream_event", "event": e}));
                let (block, delta) = if mode == "think" { ("thinking", "thinking_delta") } else { ("tool_use", "input_json_delta") };
                event(json!({"type": "content_block_start", "content_block": {"type": block}}));
                for _ in 0..60 {
                    event(json!({"type": "content_block_delta", "delta": {"type": delta}}));
                    sleep(50);
                }
                event(json!({"type": "content_block_stop"}));
                self.result(&finished, false);
            }
            "offline" => {
                out(&json!({"type": "system", "subtype": "api_retry", "attempt": 1}));
                sleep(120_000);
            }
            "die" => {
                self.uses(&"Read".into(), &json!({"file_path": at("a.txt")}), 1);
                let mut o = std::io::stdout().lock();
                let _ = o.write_all(br#"{"type":"assi"#).and_then(|_| o.flush());
                std::process::exit(3);
            }
            "rubbish" | "rubbishdie" => {
                for l in ["warning: something odd", "{not json", "", r#"{"type":"mystery","x":1}"#, "[1,2,3]", "\0\x01 bytes", r#"{"no":"type"}"#, "null", r#""text""#] {
                    line(l);
                }
                let _ = std::io::stdout().lock().write_all(b"\xff\xfe no letters\n");
                if mode == "rubbish" {
                    self.result(&finished, false);
                }
            }
            "error" => self.result("the service is overloaded", true),
            _ => {}
        }
        // the real program waits for more until its input closes
        while let Ok(n) = self.news.recv() {
            match n {
                News::User(_, said) => {
                    self.echo(&said);
                    self.result(&format!("{finished}, with the addition"), false);
                }
                News::End => return,
                News::Answer(_) => {}
            }
        }
    }
}
fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    std::thread::spawn(|| {
        sleep(120_000); // never outlives a broken test for long
        std::process::exit(9);
    });
    match args.first().map(|a| &**a) {
        Some("--on-desk") => std::process::exit(dive_desk::apart::run_on(&args[1], 3)), // as Dive itself does it
        Some("--sleep") => sleep(100_000),
        Some("--host") => {
            let me = std::env::current_exe().unwrap_or_default().to_string_lossy().into_owned();
            let worker = vec![me.clone(), "--fake".into(), args[1].clone(), args[2].clone()];
            let jobs = Jobs::new(Setup { folder: Some(format!("{}{S}jobs", args[2])), claude: Box::new(move || Ok(worker.clone())), desk: vec![me, "--on-desk".into()], ..Default::default() });
            let _ = jobs.start("Invented task h [[fake:child:h]]", "opus", "", "high");
            sleep(100_000);
        }
        Some("--fake") if args.len() >= 3 => {
            let (dir, rest) = (args[1].clone(), args[3..].to_vec());
            let mcp = rest.iter().position(|a| a == "--mcp-config").and_then(|i| serde_json::from_str::<Value>(rest.get(i + 1)?).ok());
            let theirs: Vec<_> = std::env::vars().map(|v| v.0).filter(|k| k.to_uppercase().starts_with("CLAUDE") || k == "MAX_THINKING_TOKENS").collect();
            log(&dir, json!({"ev": "start", "pid": std::process::id(), "argv": rest, "cwd": std::env::current_dir().unwrap_or_default(), "mcp": mcp, "window": has_window(), "apart": dive_desk::apart::here(), "env": theirs}));
            let (tell, news) = channel();
            let to = dir.clone();
            std::thread::spawn(move || {
                for l in std::io::stdin().lock().lines().map_while(Result::ok) {
                    let Ok(d) = serde_json::from_str::<Value>(&l) else { continue };
                    match d["type"].as_str() {
                        Some("control_request") => {
                            log(&to, json!({"ev": "control", "request": d["request"]}));
                            out(&json!({"type": "control_response", "response": {"subtype": "success", "request_id": d["request_id"], "response": {}}}));
                        }
                        Some("control_response") => drop(tell.send(News::Answer(d["response"].clone()))),
                        Some("user") => {
                            let c = &d["message"]["content"];
                            let text = c.as_str().map(String::from).unwrap_or_else(|| c.as_array().into_iter().flatten().filter_map(|x| x["text"].as_str()).collect::<Vec<_>>().join(" "));
                            log(&to, json!({"ev": "user", "text": text}));
                            let _ = tell.send(News::User(text, d));
                        }
                        _ => {}
                    }
                }
                OVER.store(true, SeqCst);
                let _ = tell.send(News::End);
            });
            Fake { dir, away: args[2].clone(), args: rest, news }.run();
        }
        _ => eprintln!("a made-up program for the tests"),
    }
}
