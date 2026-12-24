//! Small things the suites share: the command line, and Python's way of writing lists and medians.
use dive_types::py;

pub struct Args(pub Vec<String>);
impl Args {
    pub fn has(&self, flag: &str) -> bool {
        self.0.iter().any(|a| a == flag)
    }
    /// The first argument that is a number.
    pub fn number(&self) -> Option<usize> {
        self.0.iter().find(|a| !a.is_empty() && a.bytes().all(|b| b.is_ascii_digit())).and_then(|a| a.parse().ok())
    }
    /// What follows "name=".
    pub fn value(&self, name: &str) -> String {
        self.0.iter().find_map(|a| a.strip_prefix(name)?.strip_prefix('=')).unwrap_or("").to_string()
    }
    /// "part=2/4"
    pub fn part(&self) -> Option<(usize, usize)> {
        let v = self.value("part");
        let (i, of) = v.split_once('/')?;
        Some((i.parse().ok()?, of.parse().ok()?)).filter(|p: &(usize, usize)| p.0 >= 1 && p.1 >= 1)
    }
    /// How many scenes run at once: 4 at most, since each has its own claude.exe.
    pub fn side_by_side(&self) -> usize {
        self.value("jobs").parse().unwrap_or(4).clamp(1, 4)
    }
}

pub fn unquote_plus(s: &str) -> String {
    let (b, mut out, mut i) = (s.as_bytes(), Vec::with_capacity(s.len()), 0);
    while i < b.len() {
        let hex = (b[i] == b'%').then(|| b.get(i + 1..i + 3)).flatten().and_then(|h| std::str::from_utf8(h).ok()).filter(|h| h.bytes().all(|c| c.is_ascii_hexdigit()));
        match hex.and_then(|h| u8::from_str_radix(h, 16).ok()) {
            Some(x) => {
                out.push(x);
                i += 3;
            }
            None => {
                out.push(if b[i] == b'+' { b' ' } else { b[i] });
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// ['a', 'b']
pub fn list<S: AsRef<str>>(all: &[S]) -> String {
    format!("[{}]", all.iter().map(|s| py::repr(s.as_ref())).collect::<Vec<_>>().join(", "))
}
/// sorted(v)[len(v) // 2], 0 for nothing
pub fn median(v: &[f64]) -> f64 {
    let mut v = v.to_vec();
    v.sort_by(f64::total_cmp);
    v.get(v.len() / 2).copied().unwrap_or(0.0)
}
pub fn temp(prefix: &str) -> std::path::PathBuf {
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
    let folder = std::env::temp_dir().join(format!("{prefix}{}_{stamp:x}", std::process::id()));
    let _ = std::fs::create_dir_all(&folder);
    folder
}

/// Takes such a folder away. A browser that was just closed writes to its profile for a moment longer.
pub fn untemp(folder: &std::path::Path) {
    for _ in 0..50 {
        if std::fs::remove_dir_all(folder).is_ok() || !folder.exists() { return }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
}

/// Runs the jobs, at most `at_once` side by side, each worker with a state of its own, and hands every result over in the order of the jobs as soon as it can.
pub fn side_by_side<S, J: Sync, R: Send>(jobs: &[J], at_once: usize, make: impl Fn() -> S + Sync, run: impl Fn(&mut S, &J) -> R + Sync, mut told: impl FnMut(&J, &R), close: impl Fn(S) + Sync) -> Vec<R> {
    let next = std::sync::atomic::AtomicUsize::new(0);
    let (send, got) = std::sync::mpsc::channel::<(usize, R)>();
    let mut done: Vec<Option<R>> = jobs.iter().map(|_| None).collect();
    std::thread::scope(|s| {
        for _ in 0..at_once.min(jobs.len()) {
            let (send, next, make, run, close) = (send.clone(), &next, &make, &run, &close);
            s.spawn(move || {
                let mut state = make();
                loop {
                    let i = next.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                    let Some(job) = jobs.get(i) else { break };
                    if send.send((i, run(&mut state, job))).is_err() {
                        break;
                    }
                }
                close(state);
            });
        }
        drop(send);
        let mut shown = 0;
        for (i, r) in got {
            done[i] = Some(r);
            while let Some(Some(r)) = done.get(shown) {
                told(&jobs[shown], r);
                shown += 1;
            }
        }
    });
    done.into_iter().flatten().collect()
}
