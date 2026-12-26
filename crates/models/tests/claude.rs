//! claude.rs against a pretend Claude Code that speaks stream-json: this very test program, started with Claude's arguments.
//! The cases of tests/test_models.py that are about one conversation. Which model the agent picks is tested with the agent.
use std::io::{BufRead, Write};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use dive_models::claude::{self, Claude, TIERS};
use dive_types::{Brain, Fault, Result, Value, json};

// --- the pretend program -----------------------------------------------------
// The system prompt says how to behave: "SYS|state=off|reason=free|slow=100|boot=fail".

fn say(v: Value) {
    let mut out = std::io::stdout().lock();
    writeln!(out, "{v}").and_then(|()| out.flush()).ok();
}
fn delta(text: &str) {
    say(json!({"type": "stream_event", "event": {"type": "content_block_delta", "delta": {"type": "text_delta", "text": text}}}));
}

fn pretend(args: &[String]) {
    let flag = |name: &str| args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned();
    let system = flag("--system-prompt").or_else(|| flag("--system-prompt-file").map(|f| std::fs::read_to_string(f).expect("the instruction"))).unwrap_or_default();
    let spec = |name: &str| system.split('|').find_map(|p| p.strip_prefix(name)?.strip_prefix('=')).map(String::from);
    let fast = flag("--settings").and_then(|s| serde_json::from_str::<Value>(&s).ok()).is_some_and(|s| s["fastMode"] == true);
    if let Some(ms) = spec("slow") {
        std::thread::sleep(Duration::from_millis(ms.parse().unwrap()));
    }
    if spec("boot").as_deref() == Some("fail") {
        eprintln!("Invalid API key: please sign in");
        return;
    }
    // as the real one: without the opt-in it names that, with it whatever stands in the way
    let state = if fast { spec("state").unwrap_or("off".into()) } else { "off".into() };
    let reason = if fast { spec("reason") } else { Some("sdk_opt_in_required".into()) };
    let speed = if state == "on" { "fast" } else { "standard" };
    let done = |is_error: bool, result: &str| {
        let mut r = json!({"type": "result", "subtype": if is_error { "error_during_execution" } else { "success" }, "is_error": is_error, "result": result, "usage": {"speed": speed}, "fast_mode_state": state});
        if let Some(reason) = reason.as_ref().filter(|_| state == "off") {
            r["fast_mode_disabled_reason"] = json!(reason);
        }
        say(r);
    };
    let mut turns = 0;
    for line in std::io::stdin().lock().lines() {
        let Ok(line) = line else { break };
        let d: Value = serde_json::from_str(&line).expect("json on stdin");
        if d["type"] == "control_request" {
            assert_eq!(d["request"]["subtype"], "interrupt");
            done(true, "interrupted");
            continue;
        }
        let content = &d["message"]["content"];
        let text = match content.as_str() {
            Some(s) => s.to_string(),
            None => content.as_array().unwrap().iter().filter(|p| p["type"] == "text").map(|p| p["text"].as_str().unwrap()).collect::<Vec<_>>().join("\n"),
        };
        if text.starts_with("Connection check") {
            say(json!({"type": "system", "subtype": "init", "fast_mode_state": state}));
            delta("done");
            done(false, "done");
            continue;
        }
        turns += 1;
        match text.as_str() {
            "argv" => {
                let claude: Vec<String> = std::env::vars().map(|v| v.0).filter(|k| k.to_uppercase().starts_with("CLAUDE")).collect();
                let out = json!({"args": args, "claude_env": claude, "thinking": std::env::var("MAX_THINKING_TOKENS").ok()}).to_string();
                delta(&out);
                done(false, &out);
            }
            "content" => {
                delta(&content.to_string());
                done(false, "ok");
            }
            "long" => delta("start "), // the rest comes only when it is interrupted
            "hang" => {}
            "die" => {
                eprintln!("segmentation trouble\nboom: the program fell over");
                return;
            }
            "fail" => done(true, "Claude usage limit reached"),
            "signed out" => done(true, "Not logged in · Please run /login"),
            "limits" => {
                say(json!({"type": "rate_limit_event", "rate_limit_info": {"unifiedWindows": {"five_hour": {"utilization": 0.5}}}}));
                delta("ok");
                done(false, "ok");
            }
            "child" => {
                // something it started itself, which must not stay behind either
                #[allow(clippy::zombie_processes)] // on purpose: the test looks whether it is ended
                let child = Command::new(std::env::current_exe().unwrap()).arg("sleep").stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().unwrap();
                delta(&child.id().to_string());
                done(false, "ok");
            }
            _ => {
                let reply = format!("{{\"a\":\"say\",\"text\":\"zq{}n{turns}\"}}\n{{\"a\":\"done\"}}\n", std::process::id());
                delta(&reply);
                done(false, &reply);
            }
        }
    }
}

// --- the tests -----------------------------------------------------------------

fn me() -> std::path::PathBuf {
    std::env::current_exe().unwrap()
}
fn brain(tier: &str, system: &str, fast: bool) -> Claude {
    let b = Claude::with(&me(), tier, |_| {}, system, fast).unwrap();
    assert!(b.warm(10.0), "never became ready: {:?}", b.error());
    b
}
fn fine() -> Result {
    Ok(())
}
fn rest(b: &Claude) -> Result<String> {
    let mut out = String::new();
    while let Some(x) = b.next(&fine)? {
        out += &x;
    }
    Ok(out)
}
fn ask(b: &Claude, text: &str) -> Result<String> {
    b.ask(text, &[], false, &fine)?;
    rest(b)
}
#[cfg(target_os = "macos")]
fn running(pid: u32) -> bool {
    let out = Command::new("/bin/ps").args(["-o", "pid=", "-p", &pid.to_string()]).output().unwrap(); // also one that has ended and that nobody has asked about
    String::from_utf8_lossy(&out.stdout).trim() == pid.to_string()
}
#[cfg(windows)]
fn running(pid: u32) -> bool {
    let out = Command::new("tasklist").args(["/FI", &format!("PID eq {pid}"), "/NH", "/FO", "CSV"]).output().unwrap();
    String::from_utf8_lossy(&out.stdout).contains(&format!("\"{pid}\""))
}
/// The pipe can end a moment before the program has.
fn dead(b: &Claude) -> bool {
    let end = Instant::now() + Duration::from_secs(3);
    while b.alive() && Instant::now() < end {
        std::thread::sleep(Duration::from_millis(10));
    }
    !b.alive()
}
fn gone(pid: u32) -> bool {
    let end = Instant::now() + Duration::from_secs(3);
    while running(pid) && Instant::now() < end {
        std::thread::sleep(Duration::from_millis(50));
    }
    !running(pid)
}

fn each_tier_asks_for_its_own_model_and_effort() {
    for (tier, id) in [("haiku", "claude-haiku-5-5"), ("sonnet", "claude-sonnet-5-6"), ("opus", "claude-opus-5-6")] {
        let b = brain(tier, "SYS\nsecond line, \"quoted\"", false);
        let v: Value = serde_json::from_str(&ask(&b, "argv").unwrap()).unwrap();
        let args: Vec<&str> = v["args"].as_array().unwrap().iter().map(|a| a.as_str().unwrap()).collect();
        let flag = |n: &str| args[args.iter().position(|a| *a == n).unwrap() + 1];
        assert_eq!((b.kind(), flag("--model"), flag("--effort"), b.fast(), b.id()), (tier, id, "low", false, id));
        assert_eq!((flag("--tools"), flag("--setting-sources"), flag("--system-prompt")), ("", "", "SYS\nsecond line, \"quoted\""), "no tools and no settings of the user");
        assert_eq!(args[..1], ["-p"]);
        assert_eq!((flag("--input-format"), flag("--output-format")), ("stream-json", "stream-json"));
        for a in ["--include-partial-messages", "--verbose", "--strict-mcp-config", "--no-session-persistence"] {
            assert!(args.contains(&a), "{a}");
        }
        assert!(!args.contains(&"--settings"));
        assert_eq!((v["claude_env"].clone(), v["thinking"].clone()), (json!([]), json!("0")), "nothing inherited from a parent Claude Code");
    }
    assert!(Claude::with(&me(), "banana", |_| {}, "SYS", false).is_err());
}

fn fast_is_asked_for_on_sonnet_and_opus_and_never_on_haiku() {
    for (tier, fast) in [("haiku", false), ("sonnet", true), ("opus", true)] {
        let b = brain(tier, "SYS", true);
        assert_eq!(ask(&b, "argv").unwrap().contains("--settings"), fast, "{tier}");
        assert_eq!(b.fast(), fast);
    }
    assert_eq!(TIERS.map(|t| t.fast), [false, true, true]);
}

fn every_reason_is_said_in_plain_words() {
    let mut said = std::collections::HashMap::new();
    for reason in ["free", "preference", "extra_usage_disabled", "network_error", "unknown", "not_first_party", "disabled_by_env", "model_not_allowed", "sdk_opt_in_required", "pending", "a_reason_added_next_year"] {
        brain("opus", &format!("SYS|state=off|reason={reason}"), true);
        let text = claude::fast_problem().unwrap();
        assert!(text.len() > 8 && text.len() <= 160 && !text.contains('\u{2014}') && !text.contains('_'), "{text:?}");
        said.insert(reason, text.to_lowercase());
    }
    for (reason, words) in [("extra_usage_disabled", &["usage credit", "extra usage"][..]), ("free", &["subscription", "credit", "plan"]), ("preference", &["organi", "admin"]),
        ("network_error", &["network", "connect"]), ("model_not_allowed", &["model", "opus", "allow"])] {
        assert!(words.iter().any(|w| said[reason].contains(w)), "{reason}: {}", said[reason]);
    }
}

fn a_pause_after_the_rate_limit_is_said_and_nothing_when_it_is_on() {
    let changes = Arc::new(Mutex::new(0));
    let c = changes.clone();
    claude::set_on_fast(move || *c.lock().unwrap() += 1);
    brain("opus", "SYS|state=cooldown", true);
    assert!(claude::fast_problem().unwrap().contains("comes back by itself"));
    brain("sonnet", "SYS|state=off|reason=extra_usage_disabled", true);
    brain("opus", "SYS|state=on", true);
    assert_eq!(claude::fast_problem(), None);
    let told = *changes.lock().unwrap();
    brain("opus", "SYS|state=on", true);
    assert_eq!((told >= 2, *changes.lock().unwrap()), (true, told), "told only when it changes");
    claude::set_on_fast(|| {});
}

fn a_refusal_never_breaks_a_reply() {
    for reason in ["free", "extra_usage_disabled", "pending"] {
        let b = brain("sonnet", &format!("SYS|reason={reason}"), true);
        for n in [1, 2] {
            assert!(ask(&b, "hello").unwrap().contains(&format!("n{n}\"")));
        }
        assert!(b.alive() && b.error().is_none());
        assert_eq!(b.turns(), 2);
    }
}

fn an_instruction_of_any_length_arrives() {
    let mine = || std::fs::read_dir(std::env::temp_dir()).unwrap().flatten().filter(|f| f.file_name().to_string_lossy().starts_with(&format!("dive-{}-", std::process::id()))).count();
    // longer than a command line may be, with what has to be escaped there. Whether it came whole shows in what stands at its end
    let long = "{\"a\":\"click\"} – ".repeat(4000);
    let before = mine();
    drop(brain("haiku", &long, false));
    let b = Claude::with(&me(), "haiku", |_| {}, &format!("{long}|boot=fail"), false).unwrap();
    b.warm(10.0);
    assert!(b.error().is_some_and(|e| e.contains("Invalid API key")), "{:?}", b.error());
    drop(b);
    assert!(mine() <= before, "the file is gone once it was read");
}
fn what_goes_to_the_program_and_what_comes_back() {
    let heard = Arc::new(Mutex::new(Value::Null));
    let h = heard.clone();
    let b = Claude::with(&me(), "haiku", move |w| *h.lock().unwrap() = w, "SYS", false).unwrap();
    // ask() waits for the start by itself
    b.ask("content", &["AAA".into(), "BBB".into()], false, &fine).unwrap();
    let got: Value = serde_json::from_str(&rest(&b).unwrap()).unwrap();
    assert_eq!(got[0], json!({"type": "image", "source": {"type": "base64", "media_type": "image/jpeg", "data": "AAA"}}));
    assert_eq!((got[1]["source"]["data"].clone(), got[2].clone()), (json!("BBB"), json!({"type": "text", "text": "content"})));
    assert_eq!(ask(&b, "limits").unwrap(), "ok");
    assert_eq!(heard.lock().unwrap()["five_hour"]["utilization"], 0.5);
    assert_eq!(ask(&b, "fail"), Err(Fault::Failed("Claude usage limit reached".into())));
    assert!(ask(&b, "signed out").is_err_and(|e| matches!(e, Fault::Failed(why) if why.contains("sign in") && !why.contains("/login"))), "there is no place in Dive to type /login");
    assert!(ask(&b, "hello").is_ok(), "the next one still works");
    assert_eq!(b.next(&fine), Ok(None));
}

fn the_rest_of_a_reply_is_dropped_in_milliseconds() {
    let b = brain("haiku", "SYS", false);
    b.ask("long", &[], false, &fine).unwrap();
    assert_eq!(b.next(&fine).unwrap().as_deref(), Some("start "));
    let began = Instant::now();
    b.cancel().unwrap();
    assert!(began.elapsed() < Duration::from_millis(500), "{:?}", began.elapsed());
    assert_eq!(b.next(&fine), Ok(None));
    assert!(ask(&b, "hello").unwrap().contains("n2\""), "none of the old reply is left");
    // a new question drops the old reply by itself
    b.ask("long", &[], false, &fine).unwrap();
    assert!(ask(&b, "hello").unwrap().contains("n4\""));
    b.cancel().unwrap();
}

fn cancel_from_another_thread_ends_the_wait() {
    let b = Arc::new(brain("haiku", "SYS", false));
    b.ask("long", &[], false, &fine).unwrap();
    assert_eq!(b.next(&fine).unwrap().as_deref(), Some("start "));
    let other = b.clone();
    let t = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(100));
        other.cancel()
    });
    let began = Instant::now();
    assert_eq!(b.next(&fine), Ok(None));
    assert!(began.elapsed() < Duration::from_secs(1));
    t.join().unwrap().unwrap();
    assert!(ask(&b, "hello").is_ok());
}

fn a_stop_ends_the_wait_and_so_does_a_program_that_ends() {
    let b = brain("haiku", "SYS", false);
    b.ask("hang", &[], false, &fine).unwrap();
    assert_eq!(b.next(&|| Err(Fault::Stopped)), Err(Fault::Stopped));
    match ask(&b, "die") {
        Err(Fault::Failed(why)) => assert_eq!(why, "Claude Code stopped. boom: the program fell over"),
        other => panic!("{other:?}"),
    }
    assert!(matches!(ask(&b, "x"), Err(Fault::Failed(why)) if why.starts_with("Claude Code stopped.")), "whoever asks next hears it too");
    assert!(dead(&b));

    let b = Claude::with(&me(), "haiku", |_| {}, "SYS|boot=fail", false).unwrap();
    assert!(!b.warm(10.0));
    assert_eq!(b.ask("x", &[], false, &fine), Err(Fault::Failed("Claude Code stopped. Invalid API key: please sign in".into())));
    assert!(dead(&b));
}

fn starting_takes_a_moment_and_can_be_stopped() {
    let b = Claude::with(&me(), "haiku", |_| {}, "SYS|slow=1500", false).unwrap();
    assert!(!b.warm(0.05) && b.alive());
    assert_eq!(b.ask("x", &[], false, &|| Err(Fault::Stopped)), Err(Fault::Stopped));
    b.cancel().unwrap();
    assert!(b.warm(10.0));
}

fn closing_leaves_no_program_behind() {
    let b = brain("haiku", "SYS", false);
    let grandchild: u32 = ask(&b, "child").unwrap().parse().unwrap();
    let pid = b.pid();
    assert!(running(pid) && running(grandchild));
    b.close();
    assert!(gone(pid) && gone(grandchild));
    assert!(!b.alive());
    // and one that is still starting
    let b = Claude::with(&me(), "haiku", |_| {}, "SYS|slow=5000", false).unwrap();
    let pid = b.pid();
    drop(b);
    assert!(gone(pid));
}

fn it_never_outlives_dive() {
    let mut host = Command::new(me()).arg("host").stdout(Stdio::piped()).spawn().unwrap();
    let mut line = String::new();
    std::io::BufReader::new(host.stdout.take().unwrap()).read_line(&mut line).unwrap();
    let pids: Vec<u32> = line.split_whitespace().map(|p| p.parse().unwrap()).collect();
    assert!(running(pids[0]) && running(pids[1]));
    host.kill().unwrap(); // our own, started above
    host.wait().unwrap();
    assert!(gone(pids[0]), "left running after Dive was killed");
    // Windows ends everything the program started with it. A Mac has nothing like that: the program ends because its input closes, and has to see to its own. Claude Code gets no tools here, so it starts nothing
    if cfg!(windows) { assert!(gone(pids[1]), "left running after Dive was killed") } else { Command::new("/bin/kill").arg(pids[1].to_string()).status().unwrap(); }
}

#[cfg(target_os = "macos")]
fn the_program_is_found() {
    let dir = std::env::temp_dir().join(format!("dive-models-claude-{}", std::process::id()));
    let (one, two) = (dir.join("one"), dir.join("two"));
    std::fs::create_dir_all(one.join("claude")).unwrap(); // a folder of that name is no program
    std::fs::create_dir_all(&two).unwrap();
    let path = std::env::join_paths(["".into(), one, two.clone()]).unwrap();
    assert_eq!(claude::find_exe(&path), Err(Fault::Failed("Claude Code is not installed".into())));
    std::fs::write(dir.join("program"), "").unwrap();
    std::os::unix::fs::symlink(dir.join("program"), two.join("claude")).unwrap(); // as its installer and Homebrew leave it
    assert_eq!(claude::find_exe(&path), Ok(two.join("claude")));
    std::fs::remove_dir_all(&dir).unwrap();
}
#[cfg(windows)]
fn the_program_is_found() {
    let dir = std::env::temp_dir().join(format!("dive-models-claude-{}", std::process::id()));
    let bin = dir.join("node_modules/@anthropic-ai/claude-code/bin");
    std::fs::create_dir_all(&bin).unwrap();
    std::fs::write(dir.join("claude.cmd"), "").unwrap();
    let path = dir.clone().into_os_string();
    assert_eq!(claude::find_exe(&path), Err(Fault::Failed("Claude Code is not installed".into())));
    std::fs::write(bin.join("claude.exe"), "").unwrap();
    assert_eq!(claude::find_exe(&path), Ok(bin.join("claude.exe")));
    std::fs::write(dir.join("claude.exe"), "").unwrap();
    assert_eq!(claude::find_exe(&path), Ok(dir.join("claude.exe")));
    std::fs::remove_dir_all(&dir).unwrap();
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("-p") => return pretend(&args),
        Some("sleep") => return std::thread::sleep(Duration::from_secs(60)),
        Some("host") => {
            let b = brain("haiku", "SYS", false);
            let child = ask(&b, "child").unwrap();
            println!("{} {child}", b.pid());
            std::thread::sleep(Duration::from_secs(60));
            return;
        }
        _ => {}
    }
    macro_rules! tests {
        ($($name:ident),*) => { [$((stringify!($name), $name as fn())),*] };
    }
    // one after the other: what fast mode says is one thing for the whole program
    let tests = tests![each_tier_asks_for_its_own_model_and_effort, fast_is_asked_for_on_sonnet_and_opus_and_never_on_haiku, every_reason_is_said_in_plain_words,
        a_pause_after_the_rate_limit_is_said_and_nothing_when_it_is_on, a_refusal_never_breaks_a_reply, an_instruction_of_any_length_arrives, what_goes_to_the_program_and_what_comes_back,
        the_rest_of_a_reply_is_dropped_in_milliseconds, cancel_from_another_thread_ends_the_wait, a_stop_ends_the_wait_and_so_does_a_program_that_ends,
        starting_takes_a_moment_and_can_be_stopped, closing_leaves_no_program_behind, it_never_outlives_dive, the_program_is_found];
    let (mut passed, mut failed) = (0, 0);
    for (name, test) in tests.iter().filter(|t| args.iter().filter(|a| !a.starts_with('-')).all(|a| t.0.contains(a.as_str()))) {
        match std::panic::catch_unwind(test) {
            Ok(()) => { passed += 1; println!("test {name} ... ok") }
            Err(_) => { failed += 1; println!("test {name} ... FAILED") }
        }
    }
    println!("\ntest result: {}. {passed} passed; {failed} failed", if failed == 0 { "ok" } else { "FAILED" });
    std::process::exit(failed.min(1));
}
