//! Claude through the installed, unmodified Claude Code program, with the user's own sign-in. It gets no tools and writes text.
//!
//! Three sizes: Haiku for quick things, Sonnet for what needs care, Opus for what needs thought. Each conversation is a program of its own that stays warm.
use std::io::{BufRead, BufReader, Write};
use std::os::windows::io::AsRawHandle;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use dive_types::{Brain, Check, Fault, Result, Value, json, now, py};
use parking_lot::{Condvar, Mutex};
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::System::JobObjects::{AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation, SetInformationJobObject, TerminateJobObject};
use windows::Win32::System::Threading::CREATE_NO_WINDOW;
use windows::core::PCWSTR;

use crate::cloud::writes_code;
use crate::{Queue, TICK, py_str, truthy};

/// fast: may be asked for fast mode. Haiku has none.
#[derive(Debug, Clone, Copy)]
pub struct Tier {
    pub name: &'static str,
    pub label: &'static str,
    pub id: &'static str,
    pub effort: &'static str,
    pub fast: bool,
}
pub const TIERS: [Tier; 3] = [
    Tier { name: "haiku", label: "Claude Haiku 5.5", id: "claude-haiku-5-5", effort: "low", fast: false },
    Tier { name: "sonnet", label: "Claude Sonnet 5.6", id: "claude-sonnet-5-6", effort: "low", fast: true },
    Tier { name: "opus", label: "Claude Opus 5.6", id: "claude-opus-5-6", effort: "low", fast: true },
];
pub fn tier(name: &str) -> Option<&'static Tier> {
    TIERS.iter().find(|t| t.name == name)
}
pub const REPLY_TIMEOUT: f64 = 25.0;

/// The real program. npm's claude.cmd wrapper cuts arguments at the first line break, which loses the instructions.
pub fn claude_exe() -> Result<PathBuf> {
    find_exe(&std::env::var_os("PATH").unwrap_or_default())
}

pub fn find_exe(path: &std::ffi::OsStr) -> Result<PathBuf> {
    let which = |name: &str| std::env::split_paths(path).filter(|d| !d.as_os_str().is_empty()).map(|d| d.join(name)).find(|p| p.is_file());
    which("claude.exe")
        .or_else(|| which("claude.cmd").and_then(|shim| Some(shim.parent()?.join("node_modules/@anthropic-ai/claude-code/bin/claude.exe"))))
        .filter(|exe| exe.is_file())
        .ok_or_else(|| Fault::Failed("Claude Code is not installed".into()))
}

// --- fast mode ---------------------------------------------------------------
// It is billed to usage credits, not to the plan. When it cannot start, Claude Code answers at normal speed, so no task ever depends on it.

/// the reason codes are not documented, so these go by the words in them. The first that fits counts
fn why_not(reason: &str) -> Option<&'static str> {
    use dive_types::re;
    let table: [(&dive_types::Re, &str); 9] = [
        (re!(r"extra_usage|usage_credits_(?:off|disabled)|overage_disabled"), "Usage credits are turned off in your Claude account, so fast mode can't start"),
        (re!(r"out_of|credits?|limit(?!ed)"), "Your Claude usage credits are used up, so fast mode can't start"),
        (re!(r"free|paid|subscription|evaluation|plan"), "Your Claude plan doesn't include fast mode"),
        (re!(r"network|connect"), "Claude Code couldn't check fast mode, because it had no connection"),
        (re!(r"model"), "{} can't be used in fast mode here, so it runs at normal speed"),
        (re!(r"first_party|provider"), "Fast mode only works when Claude Code is signed in to Anthropic"),
        (re!(r"org|preference|admin|managed"), "Your organization has switched fast mode off"),
        (re!(r"env"), "Fast mode is switched off in this PC's environment variables"),
        (re!(r"pending"), "Claude Code is still checking whether you can use fast mode"),
    ];
    table.iter().find(|(r, _)| r.is_match(reason).unwrap_or(false)).map(|x| x.1)
}

/// why it is not fast, as the last answer in fast mode told
static SLOW: Mutex<Option<String>> = Mutex::new(None);
static ON_FAST: Mutex<Option<Arc<dyn Fn() + Send + Sync>>> = Mutex::new(None);

/// Called when what is wrong with fast mode changes, so that Settings can show it. Set by Core.
pub fn set_on_fast(f: impl Fn() + Send + Sync + 'static) {
    *ON_FAST.lock() = Some(Arc::new(f));
}

/// Why fast mode is off, in a short sentence for Settings. None when it works, or when no program was asked for it yet.
pub fn fast_problem() -> Option<String> {
    SLOW.lock().clone()
}

/// What an answer says about fast mode: None when it says nothing, Some(None) when all is well.
pub fn fast_said(tier_name: &str, state: Option<&str>, reason: Option<&str>, speed: Option<&str>) -> Option<Option<String>> {
    let label = tier(tier_name)?.label;
    Some(if speed == Some("fast") {
        None
    } else if let Some(reason) = reason.filter(|r| !r.is_empty()) {
        Some(why_not(reason).map(|t| t.replace("{}", label))
            .unwrap_or_else(|| format!("Claude Code can't start fast mode ({})", py::head(&reason.replace('_', " "), 40))))
    } else if state == Some("cooldown") {
        Some("Fast mode has reached its limit for now and comes back by itself".into())
    } else if speed == Some("standard") {
        Some(if state == Some("on") { format!("{label} doesn't have fast mode yet, so it runs at normal speed") } else { "Claude Code didn't turn fast mode on".into() })
    } else {
        return None;
    })
}

/// What a program said about fast mode with an answer. Before the first one it does not know yet.
fn fast_news(tier_name: &str, d: &Value) {
    let Some(why) = fast_said(tier_name, d["fast_mode_state"].as_str(), d["fast_mode_disabled_reason"].as_str(), d["usage"]["speed"].as_str()) else { return };
    let changed = {
        let mut slow = SLOW.lock();
        let changed = *slow != why;
        *slow = why;
        changed
    };
    if changed {
        let f = ON_FAST.lock().clone();
        if let Some(f) = f {
            f();
        }
    }
}

/// Everything the program started ends with this, also when Dive itself is killed.
struct Job(HANDLE);
unsafe impl Send for Job {}
unsafe impl Sync for Job {}
impl Job {
    fn holding(child: &Child) -> Option<Job> {
        unsafe {
            let job = Job(CreateJobObjectW(None, PCWSTR::null()).ok()?);
            let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
            limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            SetInformationJobObject(job.0, JobObjectExtendedLimitInformation, &limits as *const _ as *const _, size_of_val(&limits) as u32).ok()?;
            AssignProcessToJobObject(job.0, HANDLE(child.as_raw_handle() as _)).ok()?;
            Some(job)
        }
    }
    fn kill(&self) {
        let _ = unsafe { TerminateJobObject(self.0, 1) };
    }
}
impl Drop for Job {
    fn drop(&mut self) {
        let _ = unsafe { CloseHandle(self.0) };
    }
}

#[derive(Clone)]
enum Line {
    Text(String),
    /// the end of a reply, with what went wrong
    Result(Option<String>),
    /// something that is not a message, kept to say why the program stopped
    Noise(String),
    Other,
    Gone,
}

struct Shared {
    label: &'static str,
    queue: Queue<Line>,
    /// a reply has not been read to its end
    open: AtomicBool,
    /// that reply has fully arrived
    over: AtomicBool,
    warm: Mutex<bool>,
    warmed: Condvar,
    error: Mutex<Option<String>>,
}

struct Reply {
    patience: f64,
    end: Option<Instant>,
    last: String,
}

impl Shared {
    /// The next piece of text, or None at the end of the reply. `live` says whether anybody still wants it.
    fn step(&self, reply: &mut Reply, live: &dyn Fn() -> bool, check: Check) -> Result<Option<String>> {
        let end = *reply.end.get_or_insert_with(|| Instant::now() + Duration::from_secs_f64(reply.patience));
        loop {
            check()?;
            if !live() {
                return Ok(None);
            }
            // the end stays in the queue, so whoever asks next hears it too
            match self.queue.get(TICK, |l| matches!(l, Line::Gone)) {
                None => {
                    if Instant::now() > end {
                        return Err(Fault::Failed(format!("{} did not answer in time", self.label)));
                    }
                }
                Some(Line::Gone) => return Err(Fault::Failed(format!("Claude Code stopped. {}", py::head(&reply.last, 200)))),
                Some(Line::Noise(n)) => reply.last = n,
                Some(Line::Text(t)) => {
                    reply.end = Some(Instant::now() + Duration::from_secs_f64(reply.patience)); // it writes, so it is not stuck, however long the answer gets
                    return Ok(Some(t));
                }
                Some(Line::Other) => {}
                Some(Line::Result(wrong)) => {
                    let mine = live();
                    self.open.store(false, Ordering::SeqCst);
                    if !mine {
                        return Ok(None); // dropped meanwhile, so how it ended is nobody's business
                    }
                    return match wrong {
                        Some(why) => Err(Fault::Failed(why)),
                        None => Ok(None),
                    };
                }
            }
        }
    }
}

fn read(program: std::io::PipeReader, shared: &Shared, tier_name: &str, fast: bool, on_limits: &(dyn Fn(Value) + Send)) {
    let mut lines = BufReader::new(program);
    let mut raw = Vec::new();
    loop {
        raw.clear();
        match lines.read_until(b'\n', &mut raw) {
            Ok(0) | Err(_) => break,
            Ok(_) => {}
        }
        let line = String::from_utf8_lossy(&raw);
        let d: Option<Value> = serde_json::from_str(&line).ok().filter(Value::is_object);
        let Some(d) = d else {
            shared.queue.put(Line::Noise(line.trim().to_string()));
            continue;
        };
        let parsed = match d["type"].as_str() {
            Some("stream_event") if d["event"]["delta"]["type"] == "text_delta" => Line::Text(d["event"]["delta"]["text"].as_str().unwrap_or("").to_string()),
            Some("result") => {
                if fast && !truthy(d.get("is_error")) {
                    fast_news(tier_name, &d);
                }
                let wrong = truthy(d.get("is_error")).then(|| {
                    let why = if truthy(d.get("result")) { &d["result"] } else { &d["subtype"] };
                    py::head(&py_str(why), 200).to_string()
                });
                Line::Result(wrong)
            }
            Some("rate_limit_event") => {
                let windows = d["rate_limit_info"]["unifiedWindows"].clone();
                on_limits(if truthy(Some(&windows)) { windows } else { json!({}) });
                Line::Other
            }
            _ => Line::Other,
        };
        let ends = matches!(parsed, Line::Result(_));
        shared.queue.put(parsed);
        if ends {
            shared.over.store(true, Ordering::SeqCst);
        }
    }
    shared.over.store(true, Ordering::SeqCst);
    shared.queue.put(Line::Gone);
}

/// characters of an instruction that still go into the command line
const LONG: usize = 8000;
/// A file with these words that only this start uses.
fn handed_over(system: &str) -> std::io::Result<std::path::PathBuf> {
    let path = std::env::temp_dir().join(format!("dive-{}-{:016x}.txt", std::process::id(), rand::random::<u64>()));
    std::fs::File::create_new(&path)?.write_all(system.as_bytes())?;
    Ok(path)
}

/// One warm conversation. Started ahead of time so a command never waits for start-up.
pub struct Claude {
    tier: &'static Tier,
    fast: bool,
    shared: Arc<Shared>,
    child: Mutex<Child>,
    job: Option<Job>,
    stdin: Arc<Mutex<Option<ChildStdin>>>,
    /// the reply that was asked for and is not dropped, with its number
    reply: Mutex<(u64, Option<Reply>)>,
    wanted: std::sync::atomic::AtomicU64,
    turns: std::sync::atomic::AtomicUsize,
    used: Mutex<f64>,
}

fn send(stdin: &Mutex<Option<ChildStdin>>, message: &Value) {
    if let Some(pipe) = stdin.lock().as_mut() {
        // the program may have ended, or was closed. Reading tells why
        let _ = writeln!(pipe, "{message}").and_then(|()| pipe.flush());
    }
}
fn ask_for(shared: &Shared, stdin: &Mutex<Option<ChildStdin>>, content: Value) {
    shared.open.store(true, Ordering::SeqCst);
    shared.over.store(false, Ordering::SeqCst);
    let mut message = json!({"type": "user", "message": {"role": "user"}});
    message["message"]["content"] = content; // moved in, pictures are large
    send(stdin, &message);
}

impl Claude {
    /// `on_limits` hears how much of the plan is used. `system` is the whole instruction.
    pub fn new(tier_name: &str, on_limits: impl Fn(Value) + Send + 'static, system: &str, fast: bool) -> Result<Claude> {
        Self::with(&claude_exe()?, tier_name, on_limits, system, fast)
    }

    /// The same with another program, for tests.
    pub fn with(exe: &Path, tier_name: &str, on_limits: impl Fn(Value) + Send + 'static, system: &str, fast: bool) -> Result<Claude> {
        let about = tier(tier_name).ok_or_else(|| Fault::Failed(format!("there is no Claude called {tier_name:?}")))?;
        let fast = fast && about.fast;
        let cannot = |e: std::io::Error| Fault::Failed(format!("Claude Code could not be started ({})", e.kind()));
        let (output, writer) = std::io::pipe().map_err(cannot)?;
        let mut command = Command::new(exe);
        command.args(["-p", "--model", about.id, "--effort", about.effort, "--input-format", "stream-json", "--output-format", "stream-json",
            "--include-partial-messages", "--verbose", "--tools", "", "--setting-sources", "", "--strict-mcp-config",
            "--no-session-persistence"]);
        // Windows takes no more than 32767 characters for a whole command line, and starts nothing when there are more
        let file = (system.len() > LONG).then(|| handed_over(system)).transpose().map_err(cannot)?;
        match &file {
            Some(path) => command.arg("--system-prompt-file").arg(path),
            None => command.args(["--system-prompt", system]),
        };
        if fast {
            command.args(["--settings", r#"{"fastMode": true}"#]);
        }
        // Drop settings inherited from a parent Claude Code session; keep the user's own API settings.
        for (name, _) in std::env::vars_os() {
            if name.to_string_lossy().to_ascii_uppercase().starts_with("CLAUDE") {
                command.env_remove(name);
            }
        }
        command.env("MAX_THINKING_TOKENS", "0").creation_flags(CREATE_NO_WINDOW.0);
        let home = dive_types::home();
        if home.is_dir() {
            command.current_dir(home);
        }
        command.stdin(Stdio::piped()).stdout(writer.try_clone().map_err(cannot)?).stderr(writer);
        let mut child = command.spawn().map_err(cannot).inspect_err(|_| if let Some(f) = &file { let _ = std::fs::remove_file(f); })?;
        drop(command); // it holds the writing end of the pipe, which would keep the end from ever arriving
        let job = Job::holding(&child);
        let stdin = Arc::new(Mutex::new(child.stdin.take()));
        let shared = Arc::new(Shared { label: about.label, queue: Queue::default(), open: false.into(), over: false.into(), warm: Mutex::new(false), warmed: Condvar::new(), error: Mutex::new(None) });
        let s = shared.clone();
        std::thread::spawn(move || read(output, &s, about.name, fast, &on_limits));
        ask_for(&shared, &stdin, json!("Connection check. Reply with done."));
        let s = shared.clone();
        std::thread::spawn(move || {
            let mut reply = Reply { patience: REPLY_TIMEOUT, end: None, last: String::new() };
            loop {
                match s.step(&mut reply, &|| true, &|| Ok(())) {
                    Ok(Some(_)) => {}
                    Ok(None) => break,
                    Err(e) => {
                        *s.error.lock() = Some(e.to_string());
                        break;
                    }
                }
            }
            if let Some(f) = file { let _ = std::fs::remove_file(f); } // it has been read by now
            *s.warm.lock() = true;
            s.warmed.notify_all();
        });
        Ok(Claude { tier: about, fast, shared, child: Mutex::new(child), job, stdin, reply: Mutex::new((0, None)), wanted: 0.into(), turns: 0.into(), used: Mutex::new(now()) })
    }

    pub fn id(&self) -> &'static str {
        self.tier.id
    }
    pub fn pid(&self) -> u32 {
        self.child.lock().id()
    }
    /// Why it cannot answer, once it is warm.
    pub fn error(&self) -> Option<String> {
        self.shared.error.lock().clone()
    }

    fn is_warm(&self, wait: Duration) -> bool {
        let mut warm = self.shared.warm.lock();
        if !*warm && !wait.is_zero() {
            self.shared.warmed.wait_for(&mut warm, wait);
        }
        *warm
    }

    /// Drops the reply under way and reads what is left of it.
    fn drop_reply(&self) -> Result {
        let number = self.wanted.fetch_add(1, Ordering::SeqCst) + 1;
        if !self.shared.open.load(Ordering::SeqCst) || !self.is_warm(Duration::ZERO) {
            return Ok(());
        }
        if !self.shared.over.load(Ordering::SeqCst) {
            send(&self.stdin, &json!({"type": "control_request", "request_id": now().to_string(), "request": {"subtype": "interrupt"}}));
        }
        let patience = self.reply.lock().1.as_ref().map_or(REPLY_TIMEOUT, |r| r.patience);
        let mut reply = Reply { patience, end: None, last: String::new() };
        let live = || self.shared.open.load(Ordering::SeqCst) && self.wanted.load(Ordering::SeqCst) == number;
        loop {
            match self.shared.step(&mut reply, &live, &|| Ok(())) {
                Ok(Some(_)) => {}
                Ok(None) => return Ok(()),
                // not the expected "interrupted" result: the program is gone or stuck
                Err(e) => return if self.shared.open.load(Ordering::SeqCst) { Err(e) } else { Ok(()) },
            }
        }
    }
}

impl Brain for Claude {
    fn kind(&self) -> &str {
        self.tier.name
    }
    fn label(&self) -> String {
        self.tier.label.into()
    }
    /// A size of Claude has only one model, so it says nothing here.
    fn model(&self) -> String {
        String::new()
    }
    fn fast(&self) -> bool {
        self.fast
    }
    fn alive(&self) -> bool {
        matches!(self.child.lock().try_wait(), Ok(None)) && !(self.is_warm(Duration::ZERO) && self.shared.error.lock().is_some())
    }
    fn turns(&self) -> usize {
        self.turns.load(Ordering::SeqCst)
    }
    fn used(&self) -> f64 {
        *self.used.lock()
    }
    /// Ready for a question: started, and the connection check came back well.
    fn warm(&self, seconds: f64) -> bool {
        self.is_warm(Duration::from_secs_f64(seconds.max(0.0))) && self.shared.error.lock().is_none()
    }

    fn ask(&self, text: &str, pictures: &[String], _think: bool, check: Check) -> Result {
        while !self.is_warm(TICK) {
            check()?;
        }
        if let Some(why) = self.error() {
            return Err(Fault::Failed(why));
        }
        self.drop_reply()?;
        self.turns.fetch_add(1, Ordering::SeqCst);
        *self.used.lock() = now();
        let image = pictures.iter().map(|p| json!({"type": "image", "source": {"type": "base64", "media_type": "image/jpeg", "data": p}}));
        let content: Vec<Value> = image.chain([json!({"type": "text", "text": text})]).collect();
        let mut reply = self.reply.lock();
        ask_for(&self.shared, &self.stdin, Value::Array(content));
        let patience = if writes_code(text) { 60.0 } else { REPLY_TIMEOUT };
        *reply = (self.wanted.load(Ordering::SeqCst), Some(Reply { patience, end: None, last: String::new() }));
        Ok(())
    }

    fn next(&self, check: Check) -> Result<Option<String>> {
        let (number, mut reply) = {
            let mut slot = self.reply.lock();
            let Some(reply) = slot.1.take() else { return Ok(None) };
            (slot.0, reply)
        };
        let live = || self.wanted.load(Ordering::SeqCst) == number;
        let got = self.shared.step(&mut reply, &live, check);
        if matches!(got, Ok(Some(_))) && live() {
            self.reply.lock().1 = Some(reply);
        }
        got
    }

    /// Drop the rest of a reply nobody needs. Takes a few milliseconds.
    fn cancel(&self) -> Result {
        self.drop_reply()
    }

    fn rest(&self, on: bool) {
        crate::ease::helper(HANDLE(self.child.lock().as_raw_handle() as _), on);
    }

    fn close(&self) {
        self.wanted.fetch_add(1, Ordering::SeqCst);
        if let Some(job) = &self.job {
            job.kill();
        }
        self.stdin.lock().take();
        let mut child = self.child.lock();
        let _ = child.kill();
        let _ = child.wait();
    }
}

impl Drop for Claude {
    fn drop(&mut self) {
        self.close();
    }
}
