//! A browser of Dive's own, on a desktop nobody sees. It has its own profile, so it is signed in where they signed it in, and nothing in it touches the browser they use.
//!
//! It is worked through the debugging protocol of Chromium, over two pipes that only this program holds. No port is opened that others on this PC could find.
use crate::apart::Desk;
use crate::win::Held;
use dive_types::{Fault, Result, Value, failed, json};
use parking_lot::Mutex;
use std::collections::{HashMap, VecDeque};
use std::fs::File;
use std::io::{Read, Write};
use std::os::windows::io::{AsRawHandle, FromRawHandle, IntoRawHandle, OwnedHandle};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::SeqCst};
use std::sync::mpsc::{RecvTimeoutError, Sender, channel};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::*;
use windows::Win32::System::JobObjects::*;
use windows::Win32::System::Threading::*;

/// Programs that speak the protocol. The first is what every Windows has.
const KNOWN: [&str; 8] = ["msedge", "chrome", "thorium", "brave", "vivaldi", "chromium", "helium", "opera"];
const EVENTS: usize = 400;

/// The browser to use: theirs when it can be worked this way, so that pages look as they know them. Otherwise Edge or Chrome.
pub fn program() -> Option<PathBuf> {
    let theirs = crate::hands::browser().map(PathBuf::from).filter(|p| KNOWN.contains(&crate::win::stem(&p.to_string_lossy()).as_str()));
    theirs.or_else(|| {
        ["ProgramFiles(x86)", "ProgramFiles", "LOCALAPPDATA"].iter().filter_map(std::env::var_os).flat_map(|r| {
            [r"Microsoft\Edge\Application\msedge.exe", r"Google\Chrome\Application\chrome.exe"].map(|p| Path::new(&r).join(p))
        }).find(|p| p.is_file())
    })
}
/// Where its profile lies: sign-ins, history, settings.
pub fn profile() -> PathBuf {
    std::env::var_os("LOCALAPPDATA").map_or_else(std::env::temp_dir, PathBuf::from).join("Dive").join("browser")
}

/// Opens it in front of the user with that profile, to sign in somewhere.
pub fn show(profile: &Path, url: &str) -> Result<std::process::Child> {
    let Some(exe) = program() else { return failed("There is no browser that Dive can work: Edge, Chrome, Brave, Vivaldi or another one built on Chromium") };
    std::fs::create_dir_all(profile).map_err(|e| Fault::Failed(e.to_string()))?;
    let mut c = std::process::Command::new(exe);
    c.arg(format!("--user-data-dir={}", profile.display())).args(["--no-first-run", "--no-default-browser-check", "--allow-browser-signin=false", "--disable-sync", "--new-window", url]);
    c.spawn().map_err(|e| Fault::Failed(format!("Dive's own browser did not start: {e}")))
}

/// All that ends together, also when Dive itself dies.
pub struct Cage(Held);
impl Cage {
    pub fn new() -> windows::core::Result<Self> {
        unsafe {
            let cage = Self(Held(CreateJobObjectW(None, windows::core::PCWSTR::null())?));
            cage.rank(BELOW_NORMAL_PRIORITY_CLASS)?; // what they do on the PC goes first
            Ok(cage)
        }
    }
    fn rank(&self, class: PROCESS_CREATION_FLAGS) -> windows::core::Result<()> {
        let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE | JOB_OBJECT_LIMIT_PRIORITY_CLASS;
        info.BasicLimitInformation.PriorityClass = class.0;
        unsafe { SetInformationJobObject(self.0.0, JobObjectExtendedLimitInformation, (&raw const info).cast(), size_of_val(&info) as u32) }
    }
    /// As fast as what they work with themselves, for tests where it stands for that.
    pub fn as_usual(&self) -> windows::core::Result<()> {
        self.rank(NORMAL_PRIORITY_CLASS)
    }
    pub fn take(&self, process: HANDLE) -> windows::core::Result<()> {
        unsafe { AssignProcessToJobObject(self.0.0, process) }
    }
}

/// What came from the browser by itself, for one page. session: "" is the browser.
#[derive(Clone, Debug)]
pub struct Event {
    pub session: String,
    pub method: String,
    pub params: Value,
}
#[derive(Default)]
struct Line {
    waiting: Mutex<HashMap<u64, Sender<Result<Value>>>>,
    events: Mutex<VecDeque<Event>>,
    gone: AtomicBool,
}
pub struct Browser {
    pen: Mutex<File>,
    line: Arc<Line>,
    next: AtomicU64,
    _cage: Cage,
    _desk: Desk,
    process: Held,
    pub exe: PathBuf,
}

/// Two ends of a pipe: ours, and the one the browser inherits.
fn pipe(they_read: bool) -> std::io::Result<(File, OwnedHandle)> {
    let (r, w) = std::io::pipe()?;
    let (r, w): (OwnedHandle, OwnedHandle) = (r.into(), w.into());
    let (ours, theirs) = if they_read { (w, r) } else { (r, w) };
    unsafe { SetHandleInformation(HANDLE(theirs.as_raw_handle()), HANDLE_FLAG_INHERIT.0, HANDLE_FLAG_INHERIT) }?;
    Ok((unsafe { File::from_raw_handle(ours.into_raw_handle()) }, theirs))
}
/// How a program learns of files that are open already: number 3 to read from and 4 to write to, as Chromium expects them.
fn table(three: HANDLE, four: HANDLE) -> Vec<u8> {
    const OPEN_PIPE: u8 = 0x01 | 0x08;
    let mut out = 5u32.to_ne_bytes().to_vec();
    out.extend([0, 0, 0, OPEN_PIPE, OPEN_PIPE]);
    for h in [INVALID_HANDLE_VALUE, INVALID_HANDLE_VALUE, INVALID_HANDLE_VALUE, three, four] { out.extend((h.0 as usize).to_ne_bytes()) }
    out
}

impl Browser {
    /// Starts it on the desktop of that name with that profile. more: switches of the caller, for tests.
    pub fn start(desk: &str, profile: &Path, more: &[&str]) -> Result<Self> {
        // while another one is still closing on that profile, a new one leaves again at once
        for _ in 0..2 {
            let begun = Instant::now();
            match Self::once(desk, profile, more) {
                Err(e) if e.to_string().contains(GONE) && begun.elapsed() < Duration::from_secs(5) => std::thread::sleep(Duration::from_millis(700)),
                done => return done,
            }
        }
        Self::once(desk, profile, more)
    }
    fn once(desk: &str, profile: &Path, more: &[&str]) -> Result<Self> {
        let say = |e: &dyn std::fmt::Display| Fault::Failed(format!("Dive's own browser did not start: {e}"));
        let Some(exe) = program() else { return failed("There is no browser that Dive can work: Edge, Chrome, Brave, Vivaldi or another one built on Chromium") };
        std::fs::create_dir_all(profile).map_err(|e| say(&e))?;
        let desk = Desk::open(desk).map_err(|e| say(&e.message()))?;
        let (write, theirs_in) = pipe(true).map_err(|e| say(&e))?;
        let (read, theirs_out) = pipe(false).map_err(|e| say(&e))?;
        let files = table(HANDLE(theirs_in.as_raw_handle()), HANDLE(theirs_out.as_raw_handle()));
        let line = format!("\"{}\" --remote-debugging-pipe \"--user-data-dir={}\" {}{} about:blank", exe.display(), profile.display(), SWITCHES.join(" "), more.iter().map(|m| format!(" {m}")).collect::<String>());
        let cage = Cage::new().map_err(|e| say(&e.message()))?;
        let (process, _) = desk.start(&line, None, |s| {
            s.cbReserved2 = files.len() as u16;
            s.lpReserved2 = files.as_ptr() as *mut u8;
        }, true).map_err(|e| say(&e.message()))?;
        drop((theirs_in, theirs_out));
        cage.take(process.0).map_err(|e| say(&e.message()))?;
        let shared = Arc::new(Line::default());
        let to = shared.clone();
        std::thread::Builder::new().name("browser".into()).spawn(move || to.read(read)).map_err(|e| say(&e))?;
        let me = Self { pen: Mutex::new(write), line: shared, next: 1.into(), _cage: cage, _desk: desk, process, exe };
        me.ask_for("", "Browser.getVersion", json!({}), 20.0).map_err(|e| say(&e))?;
        Ok(me)
    }
    /// See Cage::as_usual.
    pub fn as_usual(&self) -> Result {
        self._cage.as_usual().map_err(|e| Fault::Failed(e.message()))
    }
    pub fn alive(&self) -> bool {
        !self.line.gone.load(SeqCst) && unsafe { WaitForSingleObject(self.process.0, 0) } == WAIT_TIMEOUT
    }
    /// One question to the browser ("") or to a page, and its answer.
    pub fn ask(&self, session: &str, method: &str, params: Value) -> Result<Value> {
        self.ask_for(session, method, params, 15.0)
    }
    pub fn ask_for(&self, session: &str, method: &str, params: Value, seconds: f64) -> Result<Value> {
        self.ask_until(session, method, params, seconds, &|| false).unwrap_or_else(|| failed("The page did not answer"))
    }
    /// The same, but it gives up as soon as `enough` says so: a page that shows a question answers nothing until that is closed. None: given up.
    pub fn ask_until(&self, session: &str, method: &str, params: Value, seconds: f64, enough: &dyn Fn() -> bool) -> Option<Result<Value>> {
        let id = self.next.fetch_add(1, SeqCst);
        let (tx, rx) = channel();
        self.line.waiting.lock().insert(id, tx);
        let mut message = json!({"id": id, "method": method, "params": params});
        if !session.is_empty() { message["sessionId"] = session.into() }
        let mut bytes = message.to_string().into_bytes();
        bytes.push(0);
        let sent = { let mut pen = self.pen.lock(); pen.write_all(&bytes).and_then(|_| pen.flush()) };
        if sent.is_err() || self.line.gone.load(SeqCst) {
            self.line.waiting.lock().remove(&id);
            return Some(failed(GONE));
        }
        let begun = Instant::now();
        loop {
            match rx.recv_timeout(Duration::from_millis(30)) {
                Ok(answer) => return Some(answer),
                Err(RecvTimeoutError::Disconnected) => return Some(failed(GONE)),
                Err(RecvTimeoutError::Timeout) if enough() || begun.elapsed().as_secs_f64() > seconds => {
                    self.line.waiting.lock().remove(&id);
                    return None;
                }
                Err(_) => {}
            }
        }
    }
    /// Whether something like this has come and was not taken yet.
    pub fn waits(&self, wanted: impl Fn(&Event) -> bool) -> bool {
        self.line.events.lock().iter().any(wanted)
    }
    /// Takes what came by itself for these pages, oldest first.
    pub fn events(&self, wanted: impl Fn(&Event) -> bool) -> Vec<Event> {
        let mut all = self.line.events.lock();
        let (mine, rest): (Vec<_>, VecDeque<_>) = { let (a, b): (VecDeque<Event>, VecDeque<Event>) = std::mem::take(&mut *all).into_iter().partition(|e| wanted(e)); (a.into(), b) };
        *all = rest;
        mine
    }
    /// Closes it as they would, so that sign-ins are kept.
    pub fn close(&self) {
        let _ = self.ask_for("", "Browser.close", json!({}), 3.0);
        unsafe { WaitForSingleObject(self.process.0, 4000) }; // it writes to its profile after the pipe is cut
    }
}
const GONE: &str = "Dive's browser is gone";
const SWITCHES: [&str; 15] = ["--no-first-run", "--no-default-browser-check", "--mute-audio", "--hide-crash-restore-bubble", "--disable-session-crashed-bubble", "--disable-backgrounding-occluded-windows", "--disable-renderer-backgrounding",
    "--disable-background-timer-throttling", "--disable-features=CalculateNativeWinOcclusion,Translate,MediaRouter,HardwareMediaKeyHandling", "--disable-notifications", "--window-position=0,0", "--window-size=1300,950", "--force-device-scale-factor=1",
    "--allow-browser-signin=false", "--disable-sync"];

impl Line {
    fn read(&self, mut from: File) {
        let (mut open, mut buf) = (Vec::<u8>::new(), vec![0u8; 1 << 16]);
        while let Ok(n) = from.read(&mut buf) {
            if n == 0 { break }
            let mut part = &buf[..n];
            while let Some(end) = part.iter().position(|b| *b == 0) {
                open.extend(&part[..end]);
                part = &part[end + 1..];
                self.one(&open);
                open.clear();
            }
            open.extend(part);
        }
        self.gone.store(true, SeqCst);
        self.waiting.lock().clear(); // whoever waits hears at once
    }
    fn one(&self, message: &[u8]) {
        let Ok(mut m) = serde_json::from_slice::<Value>(message) else { return };
        if let Some(id) = m["id"].as_u64() {
            let Some(to) = self.waiting.lock().remove(&id) else { return };
            let _ = to.send(match m.get("error") {
                Some(e) => failed(e["message"].as_str().unwrap_or("The browser refused").to_string()),
                None => Ok(m["result"].take()),
            });
        } else if let Some(method) = m["method"].as_str().map(str::to_string) {
            let mut all = self.events.lock();
            if all.len() >= EVENTS { all.pop_front(); }
            all.push_back(Event { session: m["sessionId"].as_str().unwrap_or("").into(), method, params: m["params"].take() });
        }
    }
}
