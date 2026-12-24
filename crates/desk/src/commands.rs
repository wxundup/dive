//! Commands Dive makes for itself: saved steps, and small PowerShell scripts for what a mouse cannot do.
//!
//! A script runs as the user, not in a sandbox. So the user sees the exact text and says yes before it first runs. After any change to the text it asks again.
use crate::text::{dumps, is_space, one_line, quoted, str_, strip, truthy};
use crate::win::Held;
use dive_types::{Check, Fault, Map, Re, Result, Value, failed, json, py, re};
use parking_lot::Mutex;
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::os::windows::io::AsRawHandle;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, LazyLock};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::HANDLE;
use windows::Win32::System::JobObjects::*;
use windows::Win32::System::Threading::WaitForSingleObject;

pub const LIMIT: u64 = 120; // seconds a script may run
pub const SHOWN: usize = 1500; // characters of its output the model gets back
const NO_WINDOW: u32 = 0x08000000;

/// Hides what it does, fetches code to run, gets more rights, weakens protection, reads secrets, or stays behind. Never offered to the user at all.
/// This catches honest mistakes and clumsy tricks. The user's yes to the visible text is the real safeguard.
pub static REFUSED: LazyLock<Re> = LazyLock::new(|| Re::new(concat!(
    r"(?i)\biex\b|invoke-expression|encodedcommand|\s-e(?:nc|c)?\s|frombase64|downloadstring|downloadfile|\brunas\b|mppreference|set-executionpolicy|\bnetsh\b|bcdedit|vssadmin|",
    r"diskpart|format-volume|clear-disk|initialize-disk|login data|\.ssh\b|cmdkey|get-credential|credentialmanager|passwordvault|scheduledtask|schtasks|currentversion\\run|",
    r"new-service|set-service|\bmshta\b|rundll32|regsvr32|certutil|bitsadmin|\b(?:powershell|pwsh|cmd|wscript|cscript)(?:\.exe)?\b|scriptblock\]?::create|invoke-command")).expect("pattern"));
/// Hard to take back: asked every time, also when the same script was allowed before.
pub static ALWAYS_ASK: LazyLock<Re> = LazyLock::new(|| Re::new(concat!(
    r"(?i)remove-item|\b(?:ri|rm|del|erase|rd|rmdir)\b|::delete|\.delete\(|tobin|stop-process|\bkill\b|taskkill|stop-computer|restart-computer|shutdown|logoff|registry|hk(?:cu|lm):|",
    r"set-itemproperty|invoke-webrequest|invoke-restmethod|\b(?:iwr|irm|curl|wget)\b|webclient|httpclient|send-mailmessage|clear-content|clear-recyclebin|uninstall")).expect("pattern"));

pub const PRELUDE: &str = r#"$ErrorActionPreference='Stop'; $ProgressPreference='SilentlyContinue'; [Console]::OutputEncoding=[Text.Encoding]::UTF8
$a = $env:DIVE_INPUT | ConvertFrom-Json
$Desktop=[Environment]::GetFolderPath('Desktop'); $Documents=[Environment]::GetFolderPath('MyDocuments'); $Pictures=[Environment]::GetFolderPath('MyPictures'); $Videos=[Environment]::GetFolderPath('MyVideos'); $Music=[Environment]::GetFolderPath('MyMusic')
$Downloads=(New-Object -ComObject Shell.Application).NameSpace('shell:Downloads').Self.Path
function ToBin($path) { Add-Type -AssemblyName Microsoft.VisualBasic; foreach ($p in $path) { $f = (Get-Item -LiteralPath $p); if ($f.PSIsContainer) { [Microsoft.VisualBasic.FileIO.FileSystem]::DeleteDirectory($f.FullName,'OnlyErrorDialogs','SendToRecycleBin') } else { [Microsoft.VisualBasic.FileIO.FileSystem]::DeleteFile($f.FullName,'OnlyErrorDialogs','SendToRecycleBin') } } }
foreach ($DiveIn in $a.PSObject.Properties) { if (-not (Test-Path -LiteralPath "variable:$($DiveIn.Name)")) { Set-Variable -Name $DiveIn.Name -Value $DiveIn.Value } }  # a model may write $folder for $a.folder
"#;

pub fn words(text: &str) -> String {
    one_line(&re!(r"[^\p{L}\p{N}_\s\x1c-\x1f{}]+").replace_all(text, " ").to_lowercase())
}
pub fn mark(script: &str) -> String {
    Sha256::digest(script.as_bytes()).iter().map(|b| format!("{b:02x}")).collect()
}
/// Puts the inputs where {name} stands, in every text of a saved step.
pub fn fill(value: &Value, given: &Map<String, Value>) -> Value {
    match value {
        Value::String(s) => Value::String(re!(r"\{([\p{L}\p{N}_]+)\}").replace_all(s, |m: &fancy_regex::Captures<str>| given.get(&m[1]).map_or(m[0].to_string(), str_)).into_owned()),
        Value::Array(a) => a.iter().map(|v| fill(v, given)).collect(),
        Value::Object(o) => Value::Object(o.iter().map(|(k, v)| (k.clone(), fill(v, given))).collect()),
        v => v.clone(),
    }
}
/// The inputs that name a place on this PC or on the web. Another folder is another question.
fn places(given: &Map<String, Value>) -> Vec<String> {
    let mut out: Vec<String> = given.values().map(str_).filter(|v| v.contains(['\\', '/', ':'])).collect();
    out.sort();
    out
}
fn texts(v: Option<&Value>) -> Vec<String> {
    match v { Some(Value::Array(a)) => a.iter().map(str_).collect(), _ => vec![] }
}

/// What save() takes besides the name. Either do or ps.
#[derive(Default, Clone)]
pub struct Save<'a> {
    pub about: &'a str,
    /// one phrase or a list of them
    pub say: Option<&'a Value>,
    pub inputs: &'a [String],
    pub do_: Option<&'a Value>,
    pub ps: Option<&'a str>,
}

pub struct Commands {
    path: PathBuf,
    all: Mutex<Map<String, Value>>,
    on_change: Mutex<Arc<dyn Fn() + Send + Sync>>,
}
impl Commands {
    pub fn new(folder: &Path) -> Self {
        let path = folder.join("data").join("commands.json");
        let all = std::fs::read(&path).ok().and_then(|b| serde_json::from_slice::<Map<String, Value>>(&b).ok()).unwrap_or_default();
        Self { path, all: Mutex::new(all), on_change: Mutex::new(Arc::new(|| {})) }
    }
    /// Called after each change, from the thread that made it.
    pub fn on_change(&self, f: impl Fn() + Send + Sync + 'static) {
        *self.on_change.lock() = Arc::new(f);
    }
    /// Everything saved, oldest first: name -> {"name", "about", "say", "inputs", "do" or "ps", "allowed"}
    pub fn all(&self) -> Map<String, Value> {
        self.all.lock().clone()
    }
    fn write(&self, all: &Map<String, Value>) -> Result {
        let new = self.path.with_extension("json.new");
        let done = || -> std::io::Result<()> {
            if let Some(d) = self.path.parent() { std::fs::create_dir_all(d)? }
            let mut out = vec![];
            all.serialize(&mut serde_json::Serializer::with_formatter(&mut out, serde_json::ser::PrettyFormatter::with_indent(b" ")))?;
            // the line ends of a text file on Windows, as Python wrote them. Those inside of texts are written as \n
            std::fs::write(&new, String::from_utf8_lossy(&out).replace('\n', "\r\n"))?;
            std::fs::rename(&new, &self.path)
        };
        done().map_err(|e| Fault::Failed(format!("the command could not be saved: {e}")))
    }
    fn changed(&self) {
        let f = self.on_change.lock().clone();
        f();
    }
    pub fn get(&self, name: &str) -> Result<Value> {
        let name = words(name);
        match self.all.lock().iter().find(|(n, _)| words(n) == name) { Some((_, c)) => Ok(c.clone()), None => failed(format!("there is no saved command called {}", quoted(&name))) }
    }
    pub fn save(&self, name: &str, s: Save) -> Result {
        let line = one_line(name);
        let name = py::head(&line, 40);
        let (steps, ps) = (s.do_.filter(|d| truthy(Some(d))), s.ps.filter(|p| !p.is_empty()));
        if words(name).is_empty() || steps.is_some() == ps.is_some() { return failed("a command needs a name, and either steps in do or a script in ps") }
        {
            let mut all = self.all.lock();
            let old = all.keys().find(|n| words(n) == words(name)).cloned();
            let was = old.and_then(|o| all.shift_remove(&o)).unwrap_or_default();
            let say = match s.say { Some(Value::String(one)) => vec![one.clone()], v => texts(v) };
            let mut c = Map::new();
            c.insert("name".into(), json!(name));
            c.insert("about".into(), json!(py::head(s.about, 160)));
            c.insert("say".into(), say.iter().take(5).map(|s| py::head(s, 80)).collect());
            c.insert("inputs".into(), s.inputs.iter().take(6).cloned().collect());
            match steps { Some(d) => c.insert("do".into(), d.clone()), None => c.insert("ps".into(), json!(ps)) };
            let same = was.get("ps").and_then(Value::as_str) == ps;
            c.insert("allowed".into(), was.get("allowed").filter(|_| same).cloned().unwrap_or_else(|| json!([])));
            all.insert(name.into(), Value::Object(c));
            self.write(&all)?;
        }
        self.changed();
        Ok(())
    }
    pub fn forget(&self, name: &str) -> Result {
        {
            let mut all = self.all.lock();
            if !truthy(all.shift_remove(name).as_ref()) { return Ok(()) }
            self.write(&all)?;
        }
        self.changed();
        Ok(())
    }
    pub fn listing(&self) -> String {
        let all = self.all.lock();
        let field = |c: &Value, k: &str| c.get(k).map(str_).unwrap_or_default();
        all.values().skip(all.len().saturating_sub(30)).map(|c| format!("{}({}): {}", field(c, "name"), texts(c.get("inputs")).join(", "), field(c, "about"))).collect::<Vec<_>>().join("; ")
    }
    /// A saved command whose name or phrase is exactly what was said, as (name, inputs).
    pub fn matching(&self, text: &str) -> Option<(String, Map<String, Value>)> {
        let said = words(&re!(r"(?i)^(?:please|can you|could you|run|do|start)[\s\x1c-\x1f]+(?:the |my )?").replace(strip(text), ""));
        let whole = words(text);
        for c in self.all.lock().values() {
            let (name, needs) = (c.get("name").map(str_).unwrap_or_default(), texts(c.get("inputs")));
            for phrase in std::iter::once(name.clone()).chain(texts(c.get("say"))) {
                let p = Phrase::new(&words(&phrase));
                let hit = p.and_then(|p| p.hear(&said).or_else(|| p.hear(&whole)));
                if let Some(got) = hit.filter(|g| needs.iter().all(|n| g.contains_key(n))) { return Some((name, got)) }
            }
        }
        None
    }

    // --- scripts -----------------------------------------------------------
    /// An error when it may never run. Otherwise whether the user has to allow it now.
    pub fn needs_yes(&self, script: &str, given: &Map<String, Value>, name: Option<&str>) -> Result<bool> {
        match REFUSED.find(script) {
            Ok(None) => {}
            Ok(Some(bad)) => return failed(format!("Dive does not run scripts with {}. Find a plain way without it", quoted(strip(bad.as_str())))),
            Err(_) => return failed("Dive cannot tell what this script does. Find a plain way without it"),
        }
        let all = self.all.lock();
        let Some(c) = name.filter(|n| !n.is_empty()).and_then(|n| all.get(n)).filter(|c| truthy(Some(c))) else { return Ok(true) };
        let this = json!([mark(script), places(given)]);
        Ok(ALWAYS_ASK.is_match(script).unwrap_or(true) || !c.get("allowed").and_then(Value::as_array).is_some_and(|a| a.contains(&this)))
    }
    pub fn allow(&self, name: &str, script: &str, given: &Map<String, Value>) -> Result {
        {
            let mut all = self.all.lock();
            let Some(c) = all.get_mut(name).and_then(Value::as_object_mut) else { return Ok(()) };
            let mut allowed = c.get("allowed").and_then(Value::as_array).cloned().unwrap_or_default();
            allowed.push(json!([mark(script), places(given)]));
            allowed.drain(..allowed.len().saturating_sub(20));
            c.insert("allowed".into(), Value::Array(allowed));
            self.write(&all)?;
        }
        self.changed();
        Ok(())
    }
}

/// "take {what} please" as a pattern: every place takes at least one letter, the first ones as many as they can.
struct Phrase {
    pattern: Re,
    names: Vec<String>,
}
impl Phrase {
    /// None when the same place stands there twice, or its name cannot be one.
    fn new(p: &str) -> Option<Self> {
        let place = re!(r"\{([\p{L}\p{N}_]+)\}");
        let (mut names, mut pattern, mut at) = (vec![], String::from(r"\A"), 0);
        for m in place.captures_iter(p) {
            let m = m.ok()?;
            let (all, name) = (m.get(0)?, m[1].to_string());
            if names.contains(&name) || name.starts_with(char::is_numeric) { return None }
            pattern.push_str(&fancy_regex::escape(&p[at..all.start()]));
            pattern.push_str("([^\n]+)");
            names.push(name);
            at = all.end();
        }
        pattern.push_str(&fancy_regex::escape(&p[at..]));
        Some(Self { pattern: Re::new(&(pattern + r"\z")).ok()?, names })
    }
    fn hear(&self, said: &str) -> Option<Map<String, Value>> {
        let m = self.pattern.captures(said).ok()??;
        Some(self.names.iter().enumerate().filter_map(|(i, n)| Some((n.clone(), json!(m.get(i + 1)?.as_str())))).collect())
    }
}

/// A file that goes away with whoever made it.
struct Script(PathBuf);
impl Script {
    fn new(text: &str) -> std::io::Result<Self> {
        static N: AtomicU32 = AtomicU32::new(0);
        loop {
            let id = mark(&format!("{} {} {:?}", std::process::id(), N.fetch_add(1, Ordering::Relaxed), std::time::SystemTime::now()));
            let path = std::env::temp_dir().join(format!("dive_{}.ps1", &id[..12]));
            match std::fs::File::create_new(&path) {
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(e),
                Ok(mut f) => {
                    let me = Self(path);
                    f.write_all("\u{feff}".as_bytes())?;
                    f.write_all(text.replace('\n', "\r\n").as_bytes())?;
                    return Ok(me);
                }
            }
        }
    }
}
impl Drop for Script {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// Runs it without a window. Inputs travel as data, never as part of the script. Returns what it printed.
pub fn run_script(script: &str, given: &Map<String, Value>, check: Check) -> Result<String> {
    run_for(script, given, check, LIMIT)
}
pub fn run_for(script: &str, given: &Map<String, Value>, check: Check, limit: u64) -> Result<String> {
    let broken = |e: std::io::Error| Fault::Failed(format!("the script could not start: {e}"));
    let file = Script::new(&format!("{PRELUDE}{script}")).map_err(broken)?;
    let (mut output, into) = std::io::pipe().map_err(broken)?;
    let mut child = {
        let mut c = Command::new("powershell.exe");
        c.args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "RemoteSigned", "-File"]).arg(&file.0)
            .stdin(Stdio::null()).stdout(into.try_clone().map_err(broken)?).stderr(into)
            .env("DIVE_INPUT", dumps(&Value::Object(given.clone()))).creation_flags(NO_WINDOW);
        if let Some(home) = std::env::home_dir() { c.current_dir(home); }
        c.spawn().map_err(broken)?
    }; // our own ends of the pipe close here, so the reader sees the end
    let family = Family::of(&child);
    let kept = Arc::new(Mutex::new(Vec::new()));
    let (done, ended) = std::sync::mpsc::channel::<()>();
    let to = kept.clone();
    std::thread::spawn(move || { // to the end, or a script that prints much would wait for a reader forever. Only the start is kept
        let mut part = [0u8; 8192];
        while let Ok(n) = output.read(&mut part) {
            if n == 0 { break }
            let mut to = to.lock();
            if to.len() < 200_000 { to.extend_from_slice(&part[..n]) }
        }
        drop(done);
    });
    let begun = Instant::now();
    let waited = loop {
        match child.try_wait() { Ok(Some(status)) => break Ok(status), Ok(None) => {} Err(e) => break Err(broken(e)) }
        if let Err(e) = check() { break Err(e) }
        if begun.elapsed().as_secs() >= limit { break failed(format!("the script was stopped after {limit} seconds")) }
        unsafe { WaitForSingleObject(HANDLE(child.as_raw_handle()), 20); } // wakes up at once when it ends
    };
    let status = match waited {
        Ok(s) => s,
        Err(e) => {
            family.end(&mut child);
            return Err(e);
        }
    };
    let _ = ended.recv_timeout(Duration::from_secs(2));
    let all = String::from_utf8_lossy(&kept.lock()).replace("\r\n", "\n").replace('\r', "\n");
    let text = strip(&all);
    if !status.success() {
        // PowerShell breaks its lines at spaces, also within a path, and tells the long name of a folder that may be known by its short one, such as RUNNER~1
        let mut line = spaces(text);
        for path in [Some(file.0.clone()), file.0.canonicalize().ok()].into_iter().flatten() {
            line = line.replace(&spaces(path.to_string_lossy().trim_start_matches(r"\\?\")), "script");
        }
        return failed(format!("the script failed: {}", py::head(&line, 600)));
    }
    Ok(py::head(text, SHOWN).to_string())
}
/// Every run of spaces and line ends as one space.
fn spaces(s: &str) -> String {
    let (mut out, mut gap) = (String::with_capacity(s.len()), false);
    for c in s.chars() {
        if is_space(c) { gap = true; continue }
        if std::mem::take(&mut gap) { out.push(' ') }
        out.push(c);
    }
    if gap { out.push(' ') }
    out
}
/// The script and everything it started, to end them together. What it started may outlive it when it ends by itself.
struct Family(Option<Held>);
impl Family {
    fn of(child: &std::process::Child) -> Self {
        unsafe {
            let Ok(job) = CreateJobObjectW(None, None).map(Held) else { return Self(None) };
            Self(AssignProcessToJobObject(job.0, HANDLE(child.as_raw_handle())).is_ok().then_some(job))
        }
    }
    fn end(&self, child: &mut std::process::Child) {
        let gone = self.0.as_ref().is_some_and(|job| unsafe { TerminateJobObject(job.0, 1) }.is_ok());
        if !gone {
            let _ = Command::new("taskkill").args(["/T", "/F", "/PID", &child.id().to_string()]).stdout(Stdio::null()).stderr(Stdio::null()).creation_flags(NO_WINDOW).status();
        }
        let _ = child.wait();
    }
}
