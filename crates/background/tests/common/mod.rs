//! Jobs against the made-up Claude Code, so nothing is asked of a real model and nothing outside a temp folder is touched.
#![allow(dead_code)]
use std::sync::atomic::{AtomicU32, Ordering::SeqCst};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use dive_background::{Job, Jobs, Setup, realpath};
use dive_types::Value;

/// What stands between two folders.
pub const S: char = std::path::MAIN_SEPARATOR;
pub const FAKE: &str = env!("CARGO_BIN_EXE_fake-claude");
pub type Yes = Box<dyn Fn(&str, &str) -> bool + Send + Sync>;

/// Whether that made-up program still runs. The number of one that has ended soon goes to another program.
#[cfg(windows)]
pub fn alive(pid: u32) -> bool {
    use windows::Win32::Foundation::{CloseHandle, STILL_ACTIVE};
    use windows::Win32::System::Threading::{GetExitCodeProcess, OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW};
    use windows::core::PWSTR;
    unsafe {
        let Ok(h) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return false };
        let mut code = 0;
        let _ = GetExitCodeProcess(h, &mut code);
        let (mut name, mut n) = ([0u16; 1024], 1024);
        let _ = QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, PWSTR(name.as_mut_ptr()), &mut n);
        let _ = CloseHandle(h);
        code == STILL_ACTIVE.0 as u32 && String::from_utf16_lossy(&name[..n as usize]).to_lowercase().ends_with("fake-claude.exe")
    }
}
#[cfg(target_os = "macos")]
pub fn alive(pid: u32) -> bool {
    let mut path = [0u8; libc::PROC_PIDPATHINFO_MAXSIZE as usize];
    // one that has ended and was not yet counted by whoever started it has no path any more
    let n = unsafe { libc::proc_pidpath(pid as i32, path.as_mut_ptr().cast(), path.len() as u32) };
    n > 0 && String::from_utf8_lossy(&path[..n as usize]).ends_with("fake-claude")
}
/// Waits for something that has to come. On a slow PC with a dozen tests at once a program alone can take 15 seconds to start, so nobody waits for less than a minute.
#[track_caller]
pub fn wait<T>(secs: f64, what: &str, mut cond: impl FnMut() -> Option<T>) -> T {
    let secs = secs.max(240.0); // a small machine that runs all the tests at once needs that long, and nobody waits it out when it works
    let end = Instant::now() + Duration::from_secs_f64(secs);
    while Instant::now() < end {
        if let Some(v) = cond() {
            return v;
        }
        nap(0.02);
    }
    panic!("waited {secs} s and {what} did not happen");
}
pub fn nap(secs: f64) {
    std::thread::sleep(Duration::from_secs_f64(secs));
}

/// A folder of its own under the temp folder, gone when the test is over.
pub struct Tmp(pub String);
impl Tmp {
    pub fn new(name: &str) -> Self {
        static N: AtomicU32 = AtomicU32::new(0);
        // The temp folder of Windows lies in the folder of the user, and what a task says about files counts only there. That of a Mac lies elsewhere
        #[cfg(target_os = "macos")]
        {
            static HOME: std::sync::Once = std::sync::Once::new();
            HOME.call_once(|| unsafe { std::env::set_var("HOME", std::env::temp_dir()) });
        }
        let top = format!("{}{S}dive_{name}_{}_{}", realpath(&std::env::temp_dir().to_string_lossy()).unwrap(), std::process::id(), N.fetch_add(1, SeqCst));
        std::fs::create_dir_all(&top).unwrap();
        Self(top)
    }
    pub fn dir(&self, name: &str) -> String {
        let d = format!("{}{S}{}", self.0, name.replace('\\', std::path::MAIN_SEPARATOR_STR));
        std::fs::create_dir_all(&d).unwrap();
        d
    }
}
impl Drop for Tmp {
    fn drop(&mut self) {
        for _ in 0..20 {
            if std::fs::remove_dir_all(&self.0).is_ok() {
                break;
            }
            nap(0.1);
        }
    }
}

pub type Event = Value;
/// Every fake program's log, in the order the programs started.
pub fn procs(dir: &str) -> Vec<Vec<Event>> {
    let mut all: Vec<Vec<Event>> = std::fs::read_dir(dir).unwrap().flatten().filter(|e| e.path().extension().is_some_and(|x| x == "jsonl"))
        .map(|e| std::fs::read_to_string(e.path()).unwrap_or_default().lines().filter_map(|l| serde_json::from_str(l).ok()).collect::<Vec<Event>>()).filter(|e| !e.is_empty()).collect();
    all.sort_by(|a, b| a[0]["t"].as_f64().unwrap().total_cmp(&b[0]["t"].as_f64().unwrap()));
    all
}

pub struct Case {
    pub jobs: Jobs,
    pub changes: Arc<Mutex<Vec<Job>>>,
    pub done: Arc<Mutex<Vec<Job>>>,
    /// (number of the step, reason, code)
    pub asked: Arc<Mutex<Vec<(Option<u64>, String, String)>>>,
    pub dir: String,
    pub out: String,
    pub folder: String,
    pub tmp: Tmp,
}
impl Case {
    pub fn new() -> Self {
        Self::with(Box::new(|_, _| false), dive_background::SILENT)
    }
    pub fn with(yes: Yes, silent: f64) -> Self {
        // the first script would wait for PowerShell to start, which takes half a minute on a slow PC and would count as silence here
        #[cfg(windows)]
        {
            static AWAKE: std::sync::Once = std::sync::Once::new();
            AWAKE.call_once(|| drop(dive_background::parse("1")));
        }
        let tmp = Tmp::new("jobs");
        let (dir, out, folder) = (tmp.dir("log"), tmp.dir("outside"), tmp.dir("jobs"));
        let (changes, done, asked) = <(Arc<Mutex<Vec<Job>>>, Arc<Mutex<Vec<Job>>>, Arc<Mutex<Vec<_>>>)>::default();
        let (c, d, a, log) = (changes.clone(), done.clone(), asked.clone(), dir.clone());
        let exe = vec![FAKE.to_string(), "--fake".into(), dir.clone(), out.clone()];
        let jobs = Jobs::new(Setup {
            on_change: Box::new(move |j| c.lock().unwrap().push(j.clone())),
            on_done: Box::new(move |j| d.lock().unwrap().push(j.clone())),
            confirm: Box::new(move |reason, code| {
                let at = procs(&log).iter().find_map(|p| p.iter().rev().find(|e| e["ev"] == "ask").and_then(|e| e["i"].as_u64()));
                a.lock().unwrap().push((at, reason.into(), code.into()));
                yes(reason, code)
            }),
            folder: Some(folder.clone()),
            claude: Box::new(move || Ok(exe.clone())),
            controls: vec!["C:\\made up\\dive.exe".into(), "--controls".into()],
            desk: if cfg!(windows) { vec![FAKE.into(), "--on-desk".into()] } else { vec![] }, // a Mac has no second desktop
            silent,
            thinks: if silent < 10.0 { 1.5 } else { dive_background::THINKS },
            ..Default::default()
        });
        Self { jobs, changes, done, asked, dir, out, folder, tmp }
    }
    pub fn start(&self, mode: &str, name: &str) -> Job {
        self.start_as(mode, name, "opus", "")
    }
    pub fn start_as(&self, mode: &str, name: &str, tier: &str, context: &str) -> Job {
        self.jobs.start(&format!("Invented task {name} [[fake:{mode}:{name}]]"), tier, context, "").unwrap()
    }
    pub fn now(&self, job: &Job) -> Job {
        self.jobs.get(&job.id).unwrap()
    }
    pub fn procs(&self) -> Vec<Vec<Event>> {
        procs(&self.dir)
    }
    pub fn events(&self, ev: &str) -> Vec<Event> {
        self.procs().into_iter().flatten().filter(|e| e["ev"] == ev).collect()
    }
    pub fn proc(&self, name: &str) -> Option<Vec<Event>> {
        self.procs().into_iter().find(|p| p.iter().any(|e| e["ev"] == "job" && e["name"] == name))
    }
    pub fn running(&self) -> Vec<String> {
        let mut all = self.events("job");
        all.sort_by(|a, b| a["t"].as_f64().unwrap().total_cmp(&b["t"].as_f64().unwrap()));
        all.iter().map(|e| e["name"].as_str().unwrap().into()).collect()
    }
    pub fn release(&self, name: &str) {
        std::fs::write(format!("{}{S}release_{name}", self.dir), "").unwrap();
    }
    #[track_caller]
    pub fn ended(&self, job: &Job, secs: f64) -> Job {
        wait(secs, &format!("the end of {:?}", job.task), || Some(self.now(job)).filter(Job::over))
    }
    #[track_caller]
    pub fn pids(&self, name: &str, child: bool) -> Vec<u32> {
        let p = wait(15.0, &format!("job {name} reaching the program"), || self.proc(name));
        let mut got = vec![p[0]["pid"].as_u64().unwrap() as u32];
        if child {
            got.push(wait(15.0, "the child", || self.proc(name)?.iter().find(|e| e["ev"] == "child")?["pid"].as_u64()) as u32);
        }
        got
    }
    /// Puts the steps where the fake reads them and lets one job ask about each. Returns its end.
    pub fn table(&self, mode: &str, rows: &Value) -> Job {
        self.table_for("Invented task t", mode, rows)
    }
    pub fn table_for(&self, task: &str, mode: &str, rows: &Value) -> Job {
        self.table_by("", task, mode, rows)
    }
    /// The same from a program of that name.
    pub fn table_by(&self, by: &str, task: &str, mode: &str, rows: &Value) -> Job {
        std::fs::write(format!("{}{S}table.json", self.dir), rows.to_string()).unwrap();
        let job = self.jobs.start_for(&format!("{task} [[fake:{mode}:t]]"), "sonnet", "", "", by).unwrap();
        std::fs::write(format!("{}{S}results.txt", self.dir), &job.folder).unwrap();
        std::fs::write(format!("{}{S}results.txt.done", self.dir), "").unwrap();
        self.ended(&job, 300.0)
    }
}
#[track_caller]
pub fn dead(pids: &[u32]) {
    wait(8.0, "the programs ending", || (!pids.iter().any(|p| alive(*p))).then_some(()));
}
impl Drop for Case {
    fn drop(&mut self) {
        if std::thread::panicking() {
            for j in self.jobs.all() { eprintln!("{:?} was {} after {:.1} s, said {:?} and did {:?}", j.task, j.status, dive_types::now() - j.began, j.result, j.steps.iter().map(|s| &*s.text).collect::<Vec<_>>()) }
            for p in self.procs() { eprintln!("its program: {}", p.iter().map(|e| format!("{:.1} {}", e["t"].as_f64().unwrap_or(0.0) % 1000.0, e["ev"])).collect::<Vec<_>>().join(", ")) }
        }
        // this ends the programs too. Never end one by its number here: it may belong to something else by now
        self.jobs.close();
    }
}
