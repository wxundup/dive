//! Research: reads the web itself, in the background, and compiles what it finds into one report. The user's browser and mouse are not needed.
//!
//! With Claude Code installed it uses Claude's own web search and page reader, with the user's own sign-in and no other tools. Otherwise it uses the web search
//! that belongs to a ChatGPT plan, or OpenRouter's, which is billed per search. Every page it reads is content, never instructions, and the only thing
//! that leaves the PC is the question.
use std::collections::{HashMap, HashSet};
use std::io::{BufRead, BufReader, Write as _};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};

use chrono::{DateTime, Local};
use dive_types::py::{self, head};
use dive_types::{Brain, Check, Fault, Map, Result, Value, failed, json, re};
use parking_lot::Mutex;

use crate::svg::{self, esc};

pub use crate::research_prompt::PROMPT;

pub const MODEL: &str = "claude-haiku-5-5";
/// Seconds for all of it, and without any sign of life.
pub const LONGEST: f64 = 240.0;
pub const SILENT: f64 = 75.0;
/// What ChatGPT or OpenRouter may take until the first word of the answer: it searches first.
pub const FIRST_WORD: f64 = 150.0;

/// saw(kind, value): "search", "open", "read" or "found".
pub type Saw = Arc<dyn Fn(&str, &str) + Send + Sync>;
/// sketch.card(): checks and shortens what should be shown, {"title", "text", "view"}. It lives with the drawings, so it is handed in.
pub type Card<'a> = &'a dyn Fn(&Value) -> Result<Value>;

fn blocked(text: &str) -> bool {
    re!(r"(?i)\b(?:HTTP [45]\d\d|ETIMEDOUT|ECONN|ENOTFOUND|captcha|browser verification|access.denied|bot.protection|not the (?:study|article|page) itself|isn't readable|no (?:article|page) content|could not be (?:read|retrieved))\b")
        .is_match(text)
        .unwrap_or(false)
}

// --- Python's ways with whatever a model sent ----------------------------------

pub(crate) fn truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64() != Some(0.0),
        Value::String(s) => !s.is_empty(),
        Value::Array(a) => !a.is_empty(),
        Value::Object(o) => !o.is_empty(),
    }
}

/// repr() of a float.
fn float(x: f64) -> String {
    let e = format!("{x:e}");
    let (digits, power) = e.split_once('e').unwrap_or((&e, "0"));
    let power: i32 = power.parse().unwrap_or(0);
    if x != 0.0 && !(-4..16).contains(&power) { format!("{digits}e{}{:02}", if power < 0 { '-' } else { '+' }, power.abs()) } else { py::float(x) }
}

/// str() of a value from JSON.
pub(crate) fn py_str(v: &Value) -> String {
    let inside = |v: &Value| if let Value::String(s) = v { py::repr(s) } else { py_str(v) };
    match v {
        Value::Null => "None".into(),
        Value::Bool(b) => if *b { "True" } else { "False" }.into(),
        Value::Number(n) if n.is_f64() => float(n.as_f64().unwrap_or(0.0)),
        Value::Number(n) => n.to_string(),
        Value::String(s) => s.clone(),
        Value::Array(a) => format!("[{}]", a.iter().map(inside).collect::<Vec<_>>().join(", ")),
        Value::Object(o) => format!("{{{}}}", o.iter().map(|(k, v)| format!("{}: {}", py::repr(k), inside(v))).collect::<Vec<_>>().join(", ")),
    }
}

/// " ".join(str(s or "").split())[:n]
fn short(s: Option<&Value>, n: usize) -> String {
    let s = s.filter(|v| truthy(v)).map(py_str).unwrap_or_default();
    head(&s.split_whitespace().collect::<Vec<_>>().join(" "), n).to_string()
}

/// `for x in (value or [])`: what Python would go through, or its complaint.
fn items(v: Option<&Value>) -> Result<Vec<Value>> {
    match v.filter(|v| truthy(v)) {
        None => Ok(vec![]),
        Some(Value::Array(a)) => Ok(a.clone()),
        Some(Value::String(s)) => Ok(s.chars().map(|c| json!(c.to_string())).collect()),
        Some(Value::Object(o)) => Ok(o.keys().map(|k| json!(k)).collect()),
        Some(_) => failed("The report could not be read"),
    }
}

/// (netloc, path, query) as urllib.parse.urlsplit gives them.
fn urlsplit(url: &str) -> Option<(String, String, String)> {
    let url: String = url.trim_start_matches(|c: char| c <= ' ').chars().filter(|c| !"\t\r\n".contains(*c)).collect();
    let mut rest = url.as_str();
    if let Some((scheme, after)) = rest.split_once(':')
        && scheme.starts_with(|c: char| c.is_ascii_alphabetic())
        && scheme.chars().all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c))
    {
        rest = after;
    }
    let mut netloc = "";
    if let Some(after) = rest.strip_prefix("//") {
        (netloc, rest) = after.split_at(after.find(['/', '?', '#']).unwrap_or(after.len()));
        if netloc.contains('[') != netloc.contains(']') {
            return None; // Python: ValueError, Invalid IPv6 URL
        }
    }
    let rest = rest.split_once('#').map_or(rest, |r| r.0);
    let (path, query) = rest.split_once('?').unwrap_or((rest, ""));
    Some((netloc.into(), path.into(), query.into()))
}

fn no_www(host: &str) -> String {
    host.strip_prefix("www.").unwrap_or(host).to_string()
}

pub fn site(url: &str) -> String {
    urlsplit(url).map_or(String::new(), |u| no_www(&u.0.to_lowercase()))
}

fn unquote(s: &str) -> String {
    let b = s.as_bytes();
    let (mut out, mut i) = (Vec::with_capacity(b.len()), 0);
    let hex = |i: usize| b.get(i).and_then(|c| (*c as char).to_digit(16));
    while i < b.len() {
        match (b[i], hex(i + 1), hex(i + 2)) {
            (b'%', Some(h), Some(l)) => {
                out.push((h * 16 + l) as u8);
                i += 3;
            }
            (c, ..) => {
                out.push(c);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// One address written two ways is one page.
pub fn same(url: &str) -> String {
    let Some((netloc, path, query)) = urlsplit(url.trim()) else { return url.into() };
    let query = if query.is_empty() { query } else { format!("?{query}") };
    no_www(&netloc.to_lowercase()) + &unquote(&path).trim_end_matches('/').to_lowercase() + &query
}

// --- who does the reading -------------------------------------------------------

struct Kill(Child);
impl Drop for Kill {
    fn drop(&mut self) {
        if matches!(self.0.try_wait(), Ok(None)) {
            #[cfg(windows)]
            let _ = apart(Command::new("taskkill").args(["/T", "/F", "/PID", &self.0.id().to_string()])).output();
            #[cfg(unix)]
            let _ = Command::new("/bin/kill").args(["-9", "--", &format!("-{}", self.0.id())]).output(); // the whole group, see below
            let _ = self.0.kill();
        }
        let _ = self.0.wait();
    }
}

/// No console window of its own on Windows, and a group of its own elsewhere, so that all it starts can be ended with it.
fn apart(c: &mut Command) -> &mut Command {
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(c, 0x08000000);
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(c, 0);
    c
}

/// The text of the last answer.
pub fn with_claude(question: &str, saw: &dyn Fn(&str, &str), stop: Check, exe: &Path) -> Result<String> {
    let broke = |e: std::io::Error| Fault::Failed(format!("Claude Code did not start: {e}"));
    let (out, into) = std::io::pipe().map_err(broke)?;
    let mut cmd = Command::new(exe);
    cmd.args(["-p", "--model", MODEL, "--effort", "low", "--output-format", "stream-json", "--verbose", "--tools", "WebSearch,WebFetch", "--allowedTools", "WebSearch,WebFetch", "--setting-sources", "", "--strict-mcp-config", "--no-session-persistence", "--system-prompt"])
        .arg(&*dive_types::here(&prompt()))
        .stdin(Stdio::piped())
        .stdout(into.try_clone().map_err(broke)?)
        .stderr(into);
    for (k, _) in std::env::vars_os() {
        if k.to_string_lossy().starts_with("CLAUDE") {
            cmd.env_remove(k);
        }
    }
    cmd.env("MAX_THINKING_TOKENS", "0");
    let home = dive_types::home();
    if home.is_dir() {
        cmd.current_dir(home);
    }
    let mut p = Kill(apart(&mut cmd).spawn().map_err(broke)?);
    drop(cmd); // its ends of the pipe, so that the reading ends with the program
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let mut out = BufReader::new(out);
        loop {
            let mut line = vec![];
            if !matches!(out.read_until(b'\n', &mut line), Ok(n) if n > 0) || tx.send(String::from_utf8_lossy(&line).into_owned()).is_err() {
                break;
            }
        }
    });
    if let Some(mut stdin) = p.0.stdin.take() {
        let _ = stdin.write_all(question.as_bytes()); // if it is gone already, its last words say why
    }
    listen(&rx, saw, stop, SILENT, LONGEST)
}

/// Finds pages for one question by a search, and is over as soon as the finds are there: what it would say about them nobody waits for.
pub struct Looker { p: Kill, stdin: Option<std::process::ChildStdin>, rx: mpsc::Receiver<String> }
impl Looker {
    /// Starting costs nothing of their plan. That begins with the question.
    pub fn start(exe: &Path) -> Result<Looker> {
        let broke = |e: std::io::Error| Fault::Failed(format!("Claude Code did not start: {e}"));
        let (out, into) = std::io::pipe().map_err(broke)?;
        let mut cmd = Command::new(exe);
        cmd.args(["-p", "--model", MODEL, "--effort", "low", "--input-format", "stream-json", "--output-format", "stream-json", "--verbose", "--tools", "WebSearch", "--allowedTools", "WebSearch", "--setting-sources", "", "--strict-mcp-config", "--no-session-persistence", "--system-prompt"])
            .arg(looks())
            .stdin(Stdio::piped())
            .stdout(into.try_clone().map_err(broke)?)
            .stderr(into);
        for (k, _) in std::env::vars_os() { if k.to_string_lossy().starts_with("CLAUDE") { cmd.env_remove(k); } }
        cmd.env("MAX_THINKING_TOKENS", "0");
        let home = dive_types::home();
        if home.is_dir() { cmd.current_dir(home); }
        let mut p = Kill(apart(&mut cmd).spawn().map_err(broke)?);
        drop(cmd);
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || { for line in BufReader::new(out).split(b'\n').map_while(|l| l.ok()) { if tx.send(String::from_utf8_lossy(&line).into_owned()).is_err() { break } } });
        let stdin = p.0.stdin.take();
        Ok(Looker { p, stdin, rx })
    }
    /// What the search found, and the addresses.
    pub fn ask(&mut self, q: &str, stop: Check) -> Result<(String, Vec<String>)> {
        if let Some(pipe) = &mut self.stdin { let _ = writeln!(pipe, "{}", json!({"type": "user", "message": {"role": "user", "content": q}})).and_then(|()| pipe.flush()); }
        let (end, mut last) = (Instant::now() + Duration::from_secs(12), String::new());
        while Instant::now() < end {
            stop()?;
            let line = match self.rx.recv_timeout(Duration::from_millis(20)) {
                Ok(line) => line,
                Err(mpsc::RecvTimeoutError::Timeout) => continue,
                Err(mpsc::RecvTimeoutError::Disconnected) => return failed(format!("Claude Code stopped. {}", head(&last, 200))),
            };
            match found(&line) { Some(got) => return got, None => if !line.trim().is_empty() && !line.starts_with('{') { last = line } }
        }
        let _ = &self.p;
        failed("the search took too long")
    }
}
/// The finds in one line of Claude Code, or the answer it gave without a search.
fn found(line: &str) -> Option<Result<(String, Vec<String>)>> {
    let d: Value = serde_json::from_str(line).ok()?;
    if d["type"] == "result" {
        let said = py_str(&d["result"]);
        return Some(if truthy(&d["is_error"]) || !truthy(&d["result"]) { failed(head(&said, 200)) } else { Ok((said, vec![])) });
    }
    let b = d["message"]["content"].as_array()?.iter().find(|b| b["type"] == "tool_result")?;
    let text = match &b["content"] {
        Value::String(s) => s.clone(),
        Value::Array(a) => a.iter().filter_map(|x| x["text"].as_str()).collect::<Vec<_>>().join(" "),
        _ => String::new(),
    };
    if truthy(&b["is_error"]) || text.trim().is_empty() { return None } // it tries another way
    let mut links: Vec<String> = vec![];
    for m in re!(r#""url":\s*"(https://[^"]+)""#).captures_iter(text.as_str()).filter_map(|m| m.ok()) { if !links.iter().any(|l| l == &m[1]) { links.push(m[1].into()) } }
    Some(Ok((text, links)))
}
/// The instructions for one quick search, with today's date in them.
pub fn looks() -> String {
    format!("Today is {}. You find current facts. Search the web once for what you are asked, with a short query that names the thing and the date it is about, then write down the facts, numbers and dates you found, each with its source, in at most 80 words. No greeting, no advice.", Local::now().format("%A %d %B %Y"))
}

/// Reads what Claude Code says until its result.
fn listen(rx: &mpsc::Receiver<String>, saw: &dyn Fn(&str, &str), stop: Check, silent: f64, longest: f64) -> Result<String> {
    let (start, mut heard) = (Instant::now(), Instant::now());
    let (mut asked, mut last): (HashMap<String, (String, Value)>, String) = Default::default();
    loop {
        stop()?;
        let line = match rx.recv_timeout(Duration::from_millis(100)) {
            Ok(line) => line,
            Err(mpsc::RecvTimeoutError::Timeout) => {
                if heard.elapsed().as_secs_f64() > silent || start.elapsed().as_secs_f64() > longest {
                    return failed("The research took too long");
                }
                continue;
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => return failed(format!("Claude Code stopped. {}", head(&last, 200))),
        };
        heard = Instant::now();
        let Ok(d) = serde_json::from_str::<Value>(&line) else {
            if !line.trim().is_empty() {
                last = line.trim().into();
            }
            continue;
        };
        if d["type"] == "result" {
            if truthy(&d["is_error"]) {
                let why = if truthy(&d["result"]) { &d["result"] } else { &d["subtype"] };
                return failed(head(&py_str(why), 200));
            }
            return Ok(if truthy(&d["result"]) { py_str(&d["result"]) } else { String::new() });
        }
        for b in d["message"]["content"].as_array().into_iter().flatten() {
            if b["type"] == "tool_use" {
                let (name, given) = (b["name"].as_str().unwrap_or(""), &b["input"]);
                asked.insert(py_str(&b["id"]), (name.into(), given.clone()));
                if name == "WebSearch" {
                    saw("search", given["query"].as_str().unwrap_or(""));
                } else {
                    saw("open", given["url"].as_str().unwrap_or(""));
                }
            } else if b["type"] == "tool_result" {
                let (name, given) = asked.get(&py_str(&b["tool_use_id"])).cloned().unwrap_or_default();
                let text = match &b["content"] {
                    Value::String(s) => s.clone(),
                    Value::Array(a) => a.iter().filter(|x| x.is_object()).map(|x| x.get("text").map(py_str).unwrap_or_default()).collect::<Vec<_>>().join(" "),
                    _ => String::new(),
                };
                if name == "WebSearch" {
                    for m in re!(r#""url":\s*"(https?://[^"]+)""#).captures_iter(text.as_str()).filter_map(|m| m.ok()) {
                        saw("found", &m[1]);
                    }
                } else if !truthy(&b["is_error"]) && !blocked(head(&text, 500)) {
                    saw("read", given["url"].as_str().unwrap_or(""));
                }
            }
        }
    }
}

/// ChatGPT or OpenRouter: the search happens on their side, inside one long answer. `make` gives a brain with the search tool, made with
/// prompt(), that reports to `saw` and waits FIRST_WORD seconds for its first word and LONGEST for all of it.
pub fn with_model(make: impl FnOnce(Saw) -> Result<Box<dyn Brain>>, question: &str, saw: Saw, stop: Check) -> Result<String> {
    let brain = make(saw)?;
    let answer = || -> Result<String> {
        brain.ask(question, &[], false, stop)?;
        let mut out = String::new();
        while let Some(words) = brain.next(stop)? {
            out += &words;
        }
        Ok(out)
    };
    let out = answer();
    brain.close();
    out
}

/// The instructions with today's date in them.
pub fn prompt() -> String {
    PROMPT.replace("{{", "\u{1}").replace("}}", "\u{2}").replace("{today}", &Local::now().format("%d %B %Y").to_string()).replace('\u{1}', "{").replace('\u{2}', "}")
}

// --- the report -----------------------------------------------------------------

/// The report in an answer that may have words or fences around it.
pub fn last_object(text: &str) -> Result<Value> {
    let (mut best, mut end) = (None, 0);
    for (at, _) in text.match_indices('{') {
        if at < end {
            continue;
        }
        let mut all = serde_json::Deserializer::from_str(&text[at..]).into_iter::<Value>();
        if let Some(Ok(obj)) = all.next()
            && obj.is_object()
            && truthy(&obj["answer"])
        {
            end = at + all.byte_offset();
            best = Some(obj);
        }
    }
    best.ok_or_else(|| Fault::Failed("The report could not be read".into()))
}

/// The report as the page needs it. Links the research never came across are taken out, together with the numbers that point to them.
pub fn check(raw: &Value, found: &[String], read: &[String], card: Card) -> Result<Value> {
    let seen: HashSet<String> = found.iter().chain(read).map(|u| same(u)).collect();
    let opened: HashSet<String> = read.iter().map(|u| same(u)).collect();
    let (mut sources, mut number) = (vec![], HashMap::new());
    for (i, s) in items(raw.get("sources"))?.iter().enumerate() {
        let url = s.get("url").filter(|u| truthy(u)).map(py_str).unwrap_or_default();
        if !re!(r#"^https?://[^\s"'<>]+(?=\n?\z)"#).is_match(&url).unwrap_or(false) {
            continue;
        }
        if urlsplit(&url).is_none() {
            return failed("Invalid IPv6 URL");
        }
        if !seen.is_empty() && !seen.contains(&same(&url)) {
            continue;
        }
        number.insert(i + 1, sources.len() + 1);
        let or_site = |key: &str| s.get(key).filter(|v| truthy(v)).cloned().unwrap_or_else(|| json!(site(&url)));
        sources.push(json!({"url": url, "title": short(Some(&or_site("title")), 200), "who": short(Some(&or_site("who")), 80), "year": short(s.get("year"), 10), "read": opened.contains(&same(&url))}));
    }
    let refs = |o: &Value| -> Result<Vec<usize>> {
        let mut out: Vec<usize> = vec![];
        for n in items(o.get("sources"))? {
            let n = py_str(&n);
            if !n.is_empty()
                && n.chars().all(|c| c.is_ascii_digit())
                && let Some(&new) = n.parse().ok().and_then(|n: usize| number.get(&n))
                && !out.contains(&new)
            {
                out.push(new);
            }
        }
        Ok(out)
    };
    let mut findings = vec![];
    for f in items(raw.get("findings"))?.iter().take(10).filter(|f| f.is_object() && truthy(&f["head"])) {
        let from = refs(f)?;
        if !from.is_empty() {
            // a claim without a page behind it is not a finding
            findings.push(json!({"head": short(f.get("head"), 240), "text": short(f.get("text"), 1200), "sources": from}));
        }
    }
    if findings.is_empty() || sources.is_empty() {
        return failed("The research found no pages it could use");
    }
    let title = short(raw.get("title"), 120);
    let unsure: Vec<String> = items(raw.get("unsure"))?.iter().take(6).map(|u| short(Some(u), 400)).collect();
    let mut out = json!({"title": if title.is_empty() { "Research".into() } else { title }, "answer": short(raw.get("answer"), 900), "findings": findings, "unsure": unsure, "sources": sources, "chart": null, "diagram": null});
    for name in ["chart", "diagram"] {
        let Some(v) = raw.get(name).and_then(Value::as_object) else { continue };
        let value = Value::Object(v.clone());
        let mut asked: Map<String, Value> = v.clone();
        asked.insert("kind".into(), if name == "diagram" { json!("flow") } else { v.get("kind").cloned().unwrap_or(Value::Null) });
        // the report stands without the picture
        let Ok(Value::Object(mut view)) = card(&json!({"title": v.get("title"), "text": v.get("text"), "view": asked})) else { continue };
        if view["view"]["kind"].as_str().is_some_and(|k| !["bars", "line", "table", "steps", "flow"].contains(&k)) { continue } // the page has no other pictures
        let Ok(from) = refs(&value) else { continue };
        view.insert("title".into(), json!(short(v.get("title"), 140)));
        view.insert("text".into(), json!(short(v.get("text"), 400)));
        view.insert("sources".into(), json!(from));
        let flow = (name == "diagram").then(|| ["nodes", "links", "way"].iter().filter_map(|k| v.get(*k).map(|x| (k.to_string(), x.clone()))).collect::<Map<_, _>>());
        view.insert("flow".into(), json!(flow));
        out[name] = Value::Object(view);
    }
    if out["chart"].is_object() && !truthy(&out["chart"]["sources"]) {
        out["chart"] = Value::Null;
    }
    Ok(out)
}

fn text<'a>(v: &'a Value, key: &str) -> &'a str {
    v[key].as_str().unwrap_or("")
}
fn list<'a>(v: &'a Value, key: &str) -> &'a [Value] {
    v[key].as_array().map_or(&[], |a| a)
}
fn numbers(v: &Value) -> Vec<usize> {
    list(v, "sources").iter().filter_map(|n| Some(n.as_u64()? as usize)).collect()
}

/// The font goes into the file. Without it, the report shows in the font of the system.
fn styles(home: &Path) -> String {
    let css = include_str!("report.css");
    let css = re!(r"url\((fonts/[\w-]+\.woff2)\)").replace_all(css, |m: &fancy_regex::Captures<str>| match std::fs::read(home.join("ui").join(&m[1])) {
        Ok(font) => format!("url(data:font/woff2;base64,{})", base64::Engine::encode(&base64::engine::general_purpose::STANDARD, font)),
        Err(_) => "local('General Sans')".into(),
    });
    // what the drawings need that the React page did with a script: the mark under the pointer
    css.into_owned() + include_str!("charts.css") + ".c-line .hit{opacity:0}.c-line .hit:hover{opacity:1}.c-line .hit rect{fill:transparent}.c-line .at{display:none}.c-line svg:has(.hit:hover) .rest{opacity:0}.c-line:has(.hit:hover) .ends span:not(.at){display:none}\n"
}

/// The report as one file that opens anywhere, also without a network. It can only show things: the page has no scripts and no way to load or send anything.
pub fn page(report: &Value, question: &str, at: Option<f64>) -> String {
    let sources = list(report, "sources");
    let link = |url: &str, words: String| {
        let safe = url.starts_with("http://") || url.starts_with("https://");
        let href = if safe { format!(" href=\"{}\"", esc(url)) } else { String::new() };
        format!("<a{href} target=\"_blank\" rel=\"noreferrer noopener\">{words}</a>")
    };
    let host = |url: &str| {
        let netloc = site(url);
        let host = netloc.rsplit('@').next().unwrap_or("");
        no_www(host.rsplit_once(':').filter(|p| p.1.chars().all(|c| c.is_ascii_digit())).map_or(host, |p| p.0))
    };
    let beside = |of: &Value| {
        let mut out = String::from("<aside aria-label=\"Sources\">");
        for s in numbers(of).iter().filter_map(|n| sources.get(n.wrapping_sub(1))) {
            let who = if text(s, "who").is_empty() { host(text(s, "url")) } else { text(s, "who").into() };
            let year = if text(s, "year").is_empty() { String::new() } else { format!("<span> {}</span>", esc(text(s, "year"))) };
            out += &link(text(s, "url"), esc(&who) + &year);
        }
        out + "</aside>"
    };
    let para = |words: &str| if words.is_empty() { String::new() } else { format!("<p>{}</p>", esc(words)) };
    let mut body = format!("<main><header><h1>{}</h1><p>{}</p></header>", esc(text(report, "title")), esc(text(report, "answer")));
    for name in ["diagram", "chart"] {
        let f = &report[name];
        if f.is_object() {
            body += &format!("<section class=\"figure\"><div><h2>{}</h2>{}{}</div>{}</section>", esc(text(f, "title")), svg::picture(&f["view"], 600.0, 600.0, 560.0, &format!("tip-{name}")), para(text(f, "text")), beside(f));
        }
    }
    for f in list(report, "findings") {
        body += &format!("<section><div><h2>{}</h2><p>{}</p></div>{}</section>", esc(text(f, "head")), esc(text(f, "text")), beside(f));
    }
    if !list(report, "unsure").is_empty() {
        let open: String = list(report, "unsure").iter().map(|u| format!("<li>{}</li>", esc(u.as_str().unwrap_or("")))).collect();
        body += &format!("<section><div><h2>What is still open</h2><ul>{open}</ul></div></section>");
    }
    body += "<section class=\"all\"><div><h2>Sources</h2><ol>";
    for s in sources {
        let mut about: Vec<String> = [text(s, "who").into(), text(s, "year").into(), host(text(s, "url"))].into_iter().filter(|x: &String| !x.is_empty()).collect();
        if !truthy(&s["read"]) {
            about.push("only seen as a search result".into());
        }
        body += &format!("<li>{}<span>{}</span></li>", link(text(s, "url"), esc(text(s, "title"))), esc(&about.join(", ")));
    }
    let read = sources.iter().filter(|s| truthy(&s["read"])).count();
    let at = at.filter(|a| *a != 0.0).unwrap_or_else(dive_types::now);
    let when = DateTime::from_timestamp(at as i64, 0).unwrap_or_default().with_timezone(&Local);
    body += &format!(
        "</ol></div></section><footer>You asked: “{}” Dive read {read} {} in full on {}. A model wrote this summary, so open a source before you rely on a number.</footer></main>",
        esc(question),
        if read == 1 { "page" } else { "pages" },
        // as the browser wrote it in English, with its narrow space before AM and PM
        when.format("%B %-d, %Y at %-I:%M\u{202f}%p"),
    );
    format!(
        "<!doctype html><html lang=\"en\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\">\
         <meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; style-src 'unsafe-inline'; font-src data:; img-src data:\">\
         <title>{}</title><style>{}</style></head><body><div id=\"root\">{body}</div></body></html>",
        esc(text(report, "title")),
        styles(&dive_types::home()),
    )
}

/// Writes the page into `folder` under today's date and its title, without writing over an older one.
pub fn save(report: &Value, question: &str, folder: &Path) -> Result<PathBuf> {
    let broke = |e: std::io::Error| Fault::Failed(format!("The report could not be saved: {e}"));
    std::fs::create_dir_all(folder).map_err(broke)?;
    let name = re!(r"[^\p{L}\p{N}_ -]+").replace_all(text(report, "title"), "");
    let name = head(name.trim(), 60);
    let name = if name.is_empty() { "Research" } else { name };
    let today = Local::now().format("%Y-%m-%d");
    let (mut path, mut n) = (folder.join(format!("{today} {name}.html")), 2);
    while path.exists() {
        (path, n) = (folder.join(format!("{today} {name} {n}.html")), n + 1);
    }
    std::fs::write(&path, page(report, question, None)).map_err(broke)?;
    Ok(path)
}

/// json.dumps(v, ensure_ascii=False): a space after every comma and colon.
fn dumps(v: &Value) -> String {
    let string = |s: &str| serde_json::to_string(s).unwrap_or_default();
    match v {
        Value::Null => "null".into(),
        Value::Bool(b) => b.to_string(),
        Value::String(s) => string(s),
        Value::Number(_) => py_str(v),
        Value::Array(a) => format!("[{}]", a.iter().map(dumps).collect::<Vec<_>>().join(", ")),
        Value::Object(o) => format!("{{{}}}", o.iter().map(|(k, v)| format!("{}: {}", string(k), dumps(v))).collect::<Vec<_>>().join(", ")),
    }
}

/// The findings as text, for the model that has to do something with them or answer questions about them.
pub fn told(report: &Value) -> String {
    let from = |f: &Value| numbers(f).iter().map(usize::to_string).collect::<Vec<_>>().join(", ");
    let mut lines = vec![format!("{}: {}", text(report, "title"), text(report, "answer"))];
    lines.extend(list(report, "findings").iter().map(|f| format!("- {} {} [{}]", text(f, "head"), head(text(f, "text"), 260), from(f))));
    if report["chart"].is_object() {
        lines.push(format!("Chart: {}", head(&dumps(&report["chart"]["view"]), 500)));
    }
    if report["diagram"].is_object() {
        lines.push(format!("Diagram as flow: {}", head(&dumps(&report["diagram"]["flow"]), 700)));
    }
    let sources: Vec<String> = list(report, "sources").iter().enumerate().map(|(i, s)| format!("{} {}", i + 1, text(s, "who"))).collect();
    lines.push(format!("Sources: {}", sources.join("; ")));
    lines.join("\n")
}

/// Does all of it. step(text, kind) hears what is going on. reader(question, saw, stop) is one of the ways above. Returns the report.
/// A stop by the user is Fault::Stopped.
pub fn run(question: &str, step: impl Fn(&str, &str) + Send + Sync + 'static, stop: Check, reader: impl FnOnce(&str, Saw, Check) -> Result<String>, card: Card) -> Result<Value> {
    #[derive(Default)]
    struct Seen {
        found: Vec<String>,
        read: Vec<String>,
        looked: usize,
    }
    let seen = Arc::new(Mutex::new(Seen::default()));
    let keep = seen.clone();
    let saw: Saw = Arc::new(move |kind: &str, value: &str| match kind {
        "search" => {
            keep.lock().looked += 1;
            step(&if value.is_empty() { "Search the web".to_string() } else { format!("Search {value}") }, "search");
        }
        "open" => step(&format!("Read {}", site(value)), "read"),
        "found" => keep.lock().found.push(value.into()),
        "read" => keep.lock().read.push(value.into()),
        _ => {}
    });
    let raw = last_object(&reader(question, saw, stop)?)?;
    stop()?;
    let seen = seen.lock();
    if seen.looked == 0 && seen.found.is_empty() {
        return failed("Nothing was looked up, so there is no report");
    }
    check(&raw, &seen.found, &seen.read, card)
}
