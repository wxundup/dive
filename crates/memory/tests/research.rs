//! The cases of tests/test_research.py with a scripted brain, and with_claude() against a small program that stands in for Claude Code.
mod common;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use common::*;
use dive_memory::research::{self, Saw};
use dive_types::{Brain, Check, Fault, Result, Value, json};
use parking_lot::Mutex;

fn report() -> String {
    json!({"title": "T", "answer": "A.", "findings": [{"head": "H", "text": "t", "sources": [1, 2]}], "diagram": {"title": "D", "nodes": ["a", "b"], "links": [[0, 1]]},
        "sources": [{"url": "https://www.a.org/x/", "title": "A"}, {"url": "https://never.org/", "title": "N"}, {"url": "javascript:alert(1)", "title": "J"}]})
    .to_string()
}
fn card(a: &Value) -> Result<Value> {
    Ok(json!({"title": a["title"], "text": "", "view": {"kind": "flow", "w": 10, "h": 10, "items": []}}))
}
fn fine() -> Result {
    Ok(())
}

/// Stands in for ChatGPT or OpenRouter: reports what it did, then answers in two pieces.
struct Scripted {
    saw: Saw,
    events: Vec<(&'static str, &'static str)>,
    left: Mutex<Vec<String>>,
    closed: Arc<AtomicUsize>,
}
impl Brain for Scripted {
    fn kind(&self) -> &str { "chatgpt" }
    fn label(&self) -> String { "scripted".into() }
    fn model(&self) -> String { "m".into() }
    fn alive(&self) -> bool { true }
    fn turns(&self) -> usize { 1 }
    fn used(&self) -> f64 { 0.0 }
    fn warm(&self, _: f64) -> bool { true }
    fn ask(&self, text: &str, pictures: &[String], think: bool, check: Check) -> Result {
        assert!(text == "why" && pictures.is_empty() && !think);
        check()?;
        for (k, v) in &self.events {
            (self.saw)(k, v);
        }
        Ok(())
    }
    fn next(&self, check: Check) -> Result<Option<String>> {
        check()?;
        Ok(self.left.lock().pop())
    }
    fn cancel(&self) -> Result { Ok(()) }
    fn close(&self) {
        self.closed.fetch_add(1, Ordering::Relaxed);
    }
}

fn go(events: Vec<(&'static str, &'static str)>) -> (Value, Vec<String>, usize) {
    let steps: Arc<Mutex<Vec<String>>> = Default::default();
    let closed = Arc::new(AtomicUsize::new(0));
    let (said, done) = (steps.clone(), closed.clone());
    let text = report();
    let reader = move |q: &str, saw: Saw, stop: Check| {
        let (a, b) = text.split_at(20);
        let make = |saw| Ok(Box::new(Scripted { saw, events, left: Mutex::new(vec![b.into(), a.into()]), closed: done }) as Box<dyn Brain>);
        research::with_model(make, q, saw, stop)
    };
    let r = research::run("why", move |t, _| said.lock().push(t.to_string()), &fine, reader, &card).unwrap();
    let steps = steps.lock().clone();
    (r, steps, closed.load(Ordering::Relaxed))
}

#[test]
fn a_chatgpt_like_search() {
    let (r, steps, closed) = go(vec![("search", "why x"), ("found", "https://a.org/x"), ("open", "https://a.org/x"), ("read", "https://a.org/x")]);
    assert_eq!(r["sources"].as_array().unwrap().iter().map(|s| s["url"].as_str().unwrap()).collect::<Vec<_>>(), ["https://www.a.org/x/"]);
    assert_eq!(r["sources"][0]["read"], json!(true));
    assert_eq!(r["findings"][0]["sources"], json!([1]));
    assert_eq!(steps, ["Search why x", "Read a.org"]);
    assert_eq!(closed, 1);
}

#[test]
fn an_openrouter_like_search() {
    let (r, steps, _) = go(vec![("search", ""), ("found", "https://a.org/x")]);
    assert_eq!(r["sources"].as_array().unwrap().len(), 1);
    assert_eq!(steps, ["Search the web"]);
}

#[test]
fn nothing_was_looked_up() {
    let r = research::run("why", |_, _| {}, &fine, |_, _, _| Ok(report()), &card);
    assert!(matches!(r, Err(Fault::Failed(e)) if e.contains("Nothing was looked up")));
}

#[test]
fn a_report_without_pages_is_refused() {
    assert!(research::check(&serde_json::from_str(&report()).unwrap(), &["https://other.org/".into()], &[], &card).is_err());
}

#[test]
fn stopping() {
    let stopped = || Err(Fault::Stopped);
    assert_eq!(research::run("why", |_, _| {}, &stopped, |_, _, _| Ok(report()), &card), Err(Fault::Stopped));
}

#[test]
fn saved_under_the_date_and_title() {
    let folder = Folder::new();
    let r = research::check(&serde_json::from_str(&report()).unwrap(), &["https://a.org/x".into()], &[], &card).unwrap();
    let mut r = r;
    r["title"] = json!("Cats: why/do they?  ");
    let first = research::save(&r, "why", &folder.0.join("reports")).unwrap();
    let second = research::save(&r, "why", &folder.0.join("reports")).unwrap();
    let today = chrono::Local::now().format("%Y-%m-%d").to_string();
    assert_eq!(first.file_name().unwrap().to_str().unwrap(), format!("{today} Cats whydo they.html"));
    assert_eq!(second.file_name().unwrap().to_str().unwrap(), format!("{today} Cats whydo they 2.html"));
}

#[test]
fn words_from_pages_stay_words() {
    let bad = "</style><script>alert(1)</script>\"'&";
    let view = |v: Value| json!({"title": bad, "text": bad, "view": v, "sources": [1]});
    let report = json!({"title": bad, "answer": bad, "findings": [{"head": bad, "text": bad, "sources": [1]}], "unsure": [bad], "sources": [{"url": "https://a.org/\"><script>", "title": bad, "who": bad, "year": bad, "read": false}],
        "chart": view(json!({"kind": "table", "columns": [bad], "rows": [[bad, bad]]})),
        "diagram": view(json!({"kind": "flow", "w": 100, "h": 100, "items": [{"t": "rect", "text": bad, "box": [1, 2, 3, 4]}, {"t": "arrow", "text": bad, "seg": 0, "points": [[0, 0], [1, 1]]}]}))});
    let mut pages = vec![research::page(&report, bad, None)];
    for v in [json!({"kind": "bars", "items": [[bad, -3.0]], "unit": bad}), json!({"kind": "line", "items": [[bad, 1.0], [bad, 2.0]], "unit": bad}), json!({"kind": "steps", "items": [bad]})] {
        let mut r = report.clone();
        r["chart"]["view"] = v;
        pages.push(research::page(&r, bad, None));
    }
    for page in pages {
        assert!(!page.contains("<script") && page.matches("</style>").count() == page.matches("<style>").count(), "{page}");
        assert!(page.contains("&lt;script&gt;"));
        assert!(!page.contains("src=") && !page.contains("url(http"));
    }
}

/// Reads its script from the file beside itself, and notes what it was given.
const STAND_IN: &str = r#"
use std::io::{Read, Write};
fn main() {
    let me = std::env::current_exe().unwrap();
    let mut question = String::new();
    std::io::stdin().read_to_string(&mut question).unwrap();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let claude: Vec<String> = std::env::vars().filter(|v| v.0.starts_with("CLAUDE")).map(|v| v.0).collect();
    std::fs::write(me.with_extension("got"), format!("{question}\n{}\n{:?}\n{}", args.join("\u{1}"), claude, std::env::var("MAX_THINKING_TOKENS").unwrap_or_default())).unwrap();
    for line in std::fs::read_to_string(me.with_extension("txt")).unwrap().lines() {
        if let Some(ms) = line.strip_prefix("sleep ") {
            std::thread::sleep(std::time::Duration::from_millis(ms.parse().unwrap()));
        }
        println!("{line}");
        std::io::stdout().flush().unwrap();
    }
}
"#;

fn stand_in(folder: &Path) -> std::path::PathBuf {
    let (source, exe) = (folder.join("stand_in.rs"), folder.join("stand_in.exe"));
    std::fs::write(&source, STAND_IN).unwrap();
    assert!(std::process::Command::new("rustc").args(["--edition", "2024", "-o"]).arg(&exe).arg(&source).status().unwrap().success());
    exe
}

#[test]
fn claude_code_as_scripted() {
    let folder = Folder::new();
    let exe = stand_in(&folder.0);
    let golden: Value = serde_json::from_str(include_str!("golden/research.json")).unwrap();
    for (name, case) in golden["claude"].as_object().unwrap() {
        let lines: Vec<&str> = case["lines"].as_array().unwrap().iter().map(|l| l.as_str().unwrap()).collect();
        std::fs::write(exe.with_extension("txt"), lines.join("\n") + "\n").unwrap();
        let saw: Mutex<Vec<Value>> = Default::default();
        let got = research::with_claude("why", &|k, v| saw.lock().push(json!([k, v])), &fine, &exe);
        assert_eq!(json!(*saw.lock()), case["saw"], "{name}");
        match got {
            Ok(text) => assert_eq!(json!(text), case["got"], "{name}"),
            Err(e) => assert_eq!(json!(e.to_string()), case["why"], "{name}"),
        }
    }
    let got = std::fs::read_to_string(exe.with_extension("got")).unwrap();
    assert!(got.starts_with("why\n-p\u{1}--model\u{1}claude-haiku-5-5\u{1}--effort\u{1}low\u{1}--output-format\u{1}stream-json\u{1}--verbose\u{1}--tools\u{1}WebSearch,WebFetch\u{1}--allowedTools\u{1}WebSearch,WebFetch\u{1}--setting-sources\u{1}\u{1}--strict-mcp-config\u{1}--no-session-persistence\u{1}--system-prompt\u{1}You research a question"), "{got}");
    assert!(got.ends_with("\n[]\n0"), "{got}");

    // a stop ends it at once, although the program is still running
    std::fs::write(exe.with_extension("txt"), "sleep 30000\n").unwrap();
    let start = std::time::Instant::now();
    let stop = || if start.elapsed().as_millis() > 500 { Err(Fault::Stopped) } else { Ok(()) };
    assert_eq!(research::with_claude("why", &|_, _| {}, &stop, &exe), Err(Fault::Stopped));
    assert!(start.elapsed().as_secs() < 10);
}
