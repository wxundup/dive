//! New versions of Dive. A small signed text beside the newest release says which one that is. Dive gets it, checks it, and puts it in its own place, and the one before stays
//! beside it until the new one has started. If that does not happen, the one before comes back, see `guard`.
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use dive_ears::get_models::{self, Step};
use dive_types::{Fault, Result, Value, failed};
use ed25519_dalek::{Signature, VerifyingKey};

#[cfg_attr(windows, path = "update/win.rs")]
#[cfg_attr(target_os = "macos", path = "update/mac.rs")]
mod sys;
pub use sys::by_itself;
#[cfg(windows)]
pub use sys::FILES;

/// This one.
pub const NOW: &str = env!("CARGO_PKG_VERSION");
/// Only what was signed with the other half of this key is ever installed. That half is not in the repository, see docs/development.md.
pub const KEY: [u8; 32] = [8, 181, 155, 165, 100, 44, 180, 136, 72, 249, 100, 89, 171, 189, 199, 197, 22, 251, 239, 32, 169, 129, 239, 21, 225, 126, 95, 89, 120, 134, 234, 193];
/// The releases. DIVE_UPDATES names another place for a test, which changes nothing about the signature.
const FROM: &str = "https://github.com/wxundup/dive/releases";
/// How long a new version may take until it runs, and until it has said that it works.
const STARTS: Duration = Duration::from_secs(30);
const WORKS: Duration = Duration::from_secs(300);

fn fault(e: impl std::fmt::Display) -> Fault { Fault::Failed(e.to_string()) }

/// A version in the order they came: 1.0.0-rc.4 is before 1.0.0. None for anything else, because it goes into paths and addresses.
fn order(version: &str) -> Option<[u64; 4]> {
    let number = |s: &str| s.parse::<u64>().ok().filter(|n| n.to_string() == s);
    let (plain, try_) = match version.split_once("-rc.") { Some((p, n)) => (p, number(n)?), None => (version, u64::MAX) };
    let mut parts = plain.split('.').map(number);
    let all = [parts.next()??, parts.next()??, parts.next()??, try_];
    parts.next().is_none().then_some(all)
}

/// What the newest release has for this system.
#[derive(Debug, Clone, PartialEq)]
pub struct New { pub version: String, pub sha256: String, pub bytes: u64 }

/// The first line is the signature of everything after it. None: it is not ours, or has nothing for this system.
pub fn read(signed: &str, key: &[u8; 32]) -> Option<New> {
    let (signature, text) = signed.split_once('\n')?;
    let signature = Signature::from_bytes(&bytes(signature.trim())?);
    VerifyingKey::from_bytes(key).ok()?.verify_strict(text.as_bytes(), &signature).ok()?;
    let v: Value = text.parse().ok()?;
    let (version, file) = (v["version"].as_str()?, &v["files"][sys::FILE]);
    order(version)?;
    Some(New { version: version.into(), sha256: file["sha256"].as_str()?.into(), bytes: file["bytes"].as_u64()? })
}
/// Hexadecimal, exactly this long.
pub fn bytes<const N: usize>(hex: &str) -> Option<[u8; N]> {
    if hex.len() != N * 2 || !hex.is_ascii() { return None }
    let mut out = [0; N];
    for (n, b) in out.iter_mut().enumerate() { *b = u8::from_str_radix(&hex[n * 2..n * 2 + 2], 16).ok()? }
    Some(out)
}

/// Where new versions come from and go to. `folder` holds, as long as they are needed: `news`, the signed text; the file itself; `trying`, the version that has not started yet;
/// `bad`, one that did not; and on Windows `old.exe`.
pub struct Updates { folder: PathBuf, from: String, key: [u8; 32], now: String }
impl Updates {
    /// None for a Dive that was built here or runs from an unpacked zip: only an installed one is replaced.
    pub fn here() -> Option<Updates> {
        sys::place()?;
        Some(Updates { folder: sys::folder()?, from: std::env::var("DIVE_UPDATES").unwrap_or_else(|_| FROM.into()), key: KEY, now: NOW.into() })
    }
    fn file(&self) -> PathBuf { self.folder.join(sys::FILE) }
    fn note(&self, name: &str) -> Option<String> { std::fs::read_to_string(self.folder.join(name)).ok() }
    /// Newer than this one, and not one that did not start here.
    fn fits(&self, new: &New) -> bool { order(&new.version) > order(&self.now) && self.note("bad").as_deref() != Some(&new.version) }

    /// Asks which version is the newest. None: this one.
    pub fn look(&self) -> Result<Option<New>> {
        let signed = get_models::text(&format!("{}/latest/download/update.json", self.from), 16_384)?;
        let Some(new) = read(&signed, &self.key) else { return failed("What came about the newest version is not signed by the maker of Dive") };
        if !self.fits(&new) { return Ok(None) }
        std::fs::create_dir_all(&self.folder).map_err(fault)?;
        if self.note("news").as_deref() != Some(&signed) {
            for old in [self.file(), self.file().with_added_extension("part")] { let _ = std::fs::remove_file(old); }
            std::fs::write(self.folder.join("news"), &signed).map_err(fault)?;
        }
        Ok(Some(new))
    }
    /// Gets it, and goes on where that was cut off. say: how many percent are here.
    pub fn get(&self, new: &New, say: &(dyn Fn(u64) + Sync)) -> Result {
        if self.waits().as_ref() == Some(new) { return Ok(()) }
        let _ = std::fs::remove_file(self.file()); // there, but not the one
        let address = format!("{}/download/v{}/{}", self.from, new.version, sys::FILE);
        get_models::fetch((sys::FILE, &address, &new.sha256, new.bytes), &self.file(), (0, new.bytes), &|step| {
            if let Step::Getting { done, size } = step { say(done * 100 / size.max(1)) }
            Ok(())
        })
    }
    /// The one that is here, whole, signed, and only has to be put in its place.
    pub fn waits(&self) -> Option<New> {
        let new = read(&self.note("news")?, &self.key).filter(|n| self.fits(n))?;
        (get_models::sum(&self.file()).ok()? == new.sha256).then_some(new)
    }
    /// Puts it in the place of this one, which goes on running from beside it. Then `goes` has to be called, and this program has to end.
    pub fn put(&self, new: &New) -> Result {
        if self.waits().as_ref() != Some(new) { return failed("The new version is no longer whole. Dive gets it again") }
        let Some(place) = sys::place() else { return failed("This Dive was not installed") };
        let fresh = sys::unpack(&self.file(), &self.folder, &place)?;
        // it has to run on this computer before anything is changed
        let says = says(&sys::program(&fresh));
        if says.as_deref() != Some(&format!("Dive {}", new.version)) {
            sys::remove(&fresh);
            return failed(format!("Dive {} does not start on this computer{}", new.version, says.filter(|s| !s.is_empty()).map(|s| format!(": {s}")).unwrap_or_default()));
        }
        std::fs::write(self.folder.join("trying"), &new.version).map_err(fault)?;
        swap(&place, &sys::aside(&place, &self.folder), &fresh).inspect_err(|_| { let _ = std::fs::remove_file(self.folder.join("trying")); sys::remove(&fresh) })
    }
    /// Starts what watches over the first start of the new one. It waits for the end of this program.
    pub fn goes(&self, open: bool) -> Result {
        let Some(place) = sys::moved(&self.folder) else { return failed("This Dive was not installed") };
        let mut c = Command::new(sys::program(&sys::aside(&place, &self.folder)));
        c.arg("--guard").arg(std::process::id().to_string()).arg(&place);
        if !open { c.arg("--hidden"); }
        sys::apart(&mut c).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().map(drop).map_err(fault)
    }
}
/// The old one goes aside, and the new one takes its place. If that fails, everything is as it was.
fn swap(place: &Path, aside: &Path, fresh: &Path) -> Result {
    sys::remove(aside);
    renames(place, aside)?;
    renames(fresh, place).inspect_err(|_| { let _ = renames(aside, place); })
}
/// A virus scanner may hold a new file for a moment.
fn renames(from: &Path, to: &Path) -> Result {
    for _ in 0..30 {
        if std::fs::rename(from, to).is_ok() { return Ok(()) }
        std::thread::sleep(Duration::from_millis(100));
    }
    std::fs::rename(from, to).map_err(|e| Fault::Failed(format!("Dive could not be replaced: {e}")))
}
/// What it says when it is asked for its version.
fn says(program: &Path) -> Option<String> {
    let mut child = sys::apart(Command::new(program).arg("--version")).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().ok()?;
    let begun = Instant::now();
    while child.try_wait().ok()?.is_none() {
        if begun.elapsed() > STARTS { let _ = child.kill(); }
        std::thread::sleep(Duration::from_millis(20));
    }
    let mut said = String::new();
    std::io::Read::read_to_string(&mut child.stdout.take()?, &mut said).ok()?;
    Some(said.trim().into())
}

/// Whether it is this version that has to say that it works. The one before also ends while that is open, and must not say it.
fn tried(folder: &Path, now: &str) -> bool { std::fs::read_to_string(folder.join("trying")).is_ok_and(|v| v == now) && std::fs::remove_file(folder.join("trying")).is_ok() }
/// This version runs: it need not be taken back any more, and what the update left goes away.
pub fn works() {
    let (Some(folder), Some(place)) = (sys::folder(), sys::place()) else { return };
    if !tried(&folder, NOW) { return }
    sys::settle(&place);
    for old in ["news", "bad", sys::FILE] { let _ = std::fs::remove_file(folder.join(old)); }
    std::thread::spawn(move || {
        // the one before still watches for a moment
        for _ in 0..60 {
            std::thread::sleep(Duration::from_secs(1));
            if sys::tidy(&place, &folder) { break }
        }
    });
}

/// `--guard before place [--hidden]`, run by the version before: starts the new one, and takes its place again if that one does not come up.
/// after: waits for the end of a program. runs: whether a Dive runs.
pub fn guard(args: &[String], after: fn(u32), runs: fn() -> bool) {
    let [before, place, how @ ..] = args else { return };
    let (Ok(before), place, Some(folder)) = (before.parse(), PathBuf::from(place), sys::folder_of(Path::new(place))) else { return };
    after(before);
    let started = std::cell::Cell::new(None);
    if watch(&place, &folder, &|| started.set(sys::start(&place, how)), &runs, &|| sys::stop(&place, started.take()), (STARTS, WORKS)) { sys::start(&place, how); }
}
/// Whether the old one is back.
fn watch(place: &Path, folder: &Path, start: &dyn Fn(), runs: &dyn Fn() -> bool, stop: &dyn Fn(), (starts, works): (Duration, Duration)) -> bool {
    let trying = folder.join("trying");
    start();
    let (begun, mut ran) = (Instant::now(), false);
    loop {
        std::thread::sleep(Duration::from_millis(200));
        if !trying.exists() { return false }
        // it hangs
        if begun.elapsed() > works {
            stop();
            std::thread::sleep(Duration::from_millis(500));
            break;
        }
        let now = runs();
        // it ended before it worked, or never came
        if !now && (ran || begun.elapsed() > starts) {
            std::thread::sleep(Duration::from_millis(500)); // its last word may be that it works
            if trying.exists() { break }
            return false;
        }
        ran |= now;
    }
    let version = std::fs::read_to_string(&trying).unwrap_or_default();
    let broken = sys::aside(place, folder).with_added_extension("broken");
    let back = swap(place, &broken, &sys::aside(place, folder)).is_ok();
    sys::remove(&broken);
    let _ = std::fs::write(folder.join("bad"), version);
    let _ = std::fs::remove_file(&trying);
    back
}

#[cfg(test)]
mod tests {
    use super::*;
    use dive_types::json;
    use ed25519_dalek::{Signer, SigningKey};
    use std::cell::Cell;

    fn signed(key: &SigningKey, version: &str, sha256: &str, bytes: usize) -> String {
        let text = json!({"version": version, "files": {sys::FILE: {"sha256": sha256, "bytes": bytes}}}).to_string();
        format!("{}\n{text}", key.sign(text.as_bytes()).to_bytes().iter().map(|b| format!("{b:02x}")).collect::<String>())
    }
    fn folder(name: &str) -> PathBuf {
        let f = std::env::temp_dir().join(format!("dive_update_{name}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&f);
        std::fs::create_dir_all(&f).unwrap();
        f
    }
    #[test]
    fn versions_in_the_order_they_came() {
        let all = ["0.9.10", "1.0.0-rc.3", "1.0.0-rc.4", "1.0.0-rc.10", "1.0.0", "1.0.1-rc.1", "1.0.1", "1.1.0", "2.0.0"];
        assert!(all.windows(2).all(|w| order(w[0]).unwrap() < order(w[1]).unwrap()));
        for odd in ["", "1", "1.0", "1.0.0.0", "1.0.0-beta", "1.0.0-rc.", "v1.0.0", "1.0.0/../x", "01.0.0", "1.0.0 ", "+1.0.0"] { assert_eq!(order(odd), None, "{odd}") }
        assert!(order(NOW).is_some());
    }
    #[test]
    fn only_what_we_signed_counts() {
        let (ours, theirs) = (SigningKey::from_bytes(&[7; 32]), SigningKey::from_bytes(&[8; 32]));
        let key = ours.verifying_key().to_bytes();
        let good = signed(&ours, "1.0.1", "ab", 5);
        assert_eq!(read(&good, &key), Some(New { version: "1.0.1".into(), sha256: "ab".into(), bytes: 5 }));
        assert_eq!(read(&signed(&theirs, "1.0.1", "ab", 5), &key), None, "somebody else signed it");
        assert_eq!(read(&good.replace("1.0.1", "9.0.1"), &key), None, "changed afterwards");
        assert_eq!(read(&signed(&ours, "../../x", "ab", 5), &key), None, "no version");
        for odd in ["", "\n", "<html>\n<body>Not Found</body></html>", &good[1..], &good.replacen('\n', "", 1)] { assert_eq!(read(odd, &key), None, "{odd}") }
    }
    /// A server that has the releases: the news, the file, and nothing else.
    fn server(news: String, file: Vec<u8>) -> String {
        use std::io::{BufRead, BufReader, Write};
        let door = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let at = format!("http://{}", door.local_addr().unwrap());
        std::thread::spawn(move || for mut s in door.incoming().flatten() {
            let mut lines = BufReader::new(s.try_clone().unwrap()).lines().map_while(std::result::Result::ok);
            let ask = lines.next().unwrap_or_default();
            lines.by_ref().take_while(|l| !l.is_empty()).for_each(drop);
            let (code, body) = if ask.contains("/latest/download/update.json ") { (200, news.clone().into_bytes()) } else if ask.contains(&format!("/download/v1.0.1/{} ", sys::FILE)) { (200, file.clone()) } else { (404, vec![]) };
            let _ = s.write_all(format!("HTTP/1.1 {code} X\r\ncontent-length: {}\r\nconnection: close\r\n\r\n", body.len()).as_bytes()).and_then(|()| s.write_all(&body));
        });
        at
    }
    #[test]
    fn it_finds_and_gets_what_is_newer() {
        let (key, file, at) = (SigningKey::from_bytes(&[7; 32]), vec![5u8; 3_000_000], folder("gets"));
        std::fs::write(at.join("x"), &file).unwrap();
        let sum = get_models::sum(&at.join("x")).unwrap();
        let from = server(signed(&key, "1.0.1", &sum, file.len()), file);
        let updates = |now: &str, from: &str| Updates { folder: at.join("update"), from: from.into(), key: key.verifying_key().to_bytes(), now: now.into() };
        for same in ["1.0.1", "1.0.2", "2.0.0-rc.1"] { assert_eq!(updates(same, &from).look().unwrap(), None, "{same}") }
        let u = updates("1.0.0", &from);
        let new = u.look().unwrap().unwrap();
        assert_eq!(u.waits(), None, "known, not here");
        u.get(&new, &|p| assert!(p <= 100)).unwrap();
        assert_eq!(u.waits(), Some(new.clone()));
        assert_eq!(updates("1.0.1", &from).waits(), None, "it is installed by now");
        // damaged on the disk: it is not used, and comes again
        std::fs::write(u.file(), "half").unwrap();
        assert_eq!(u.waits(), None);
        assert!(u.put(&new).is_err());
        assert_eq!(u.look().unwrap().as_ref(), Some(&new));
        u.get(&new, &|_| ()).unwrap();
        assert_eq!(u.waits().as_ref(), Some(&new));
        // it did not start here before
        std::fs::write(at.join("update/bad"), "1.0.1").unwrap();
        assert_eq!((u.look().unwrap(), u.waits()), (None, None));
        assert!(updates("1.0.0", &server("<html>".into(), vec![])).look().is_err());
        assert!(updates("1.0.0", "http://127.0.0.1:9").look().is_err());
        std::fs::remove_dir_all(at).unwrap();
    }
    /// The one before comes back when the new one ends before it works or never comes, and only then.
    #[test]
    fn a_version_that_does_not_start_is_taken_back() {
        let quick = (Duration::from_millis(900), Duration::from_secs(3));
        let read = |p: &Path| std::fs::read_to_string(p).unwrap_or_default();
        // what the new one does, by how often it was looked at: runs, and has said that it works
        type Goes = fn(u32) -> (bool, bool);
        for (name, goes, back) in [("works", (|n| (true, n > 2)) as Goes, false), ("crashes", |n| (n < 3, false), true), ("never", |_| (false, false), true), ("slow", |n| (true, n > 8), false), ("hangs", |_| (true, false), true), ("quit", |n| (n < 2, n >= 2), false)] {
            let at = folder(name);
            let (place, up) = (at.join("dive.exe"), at.join("update"));
            std::fs::create_dir_all(&up).unwrap();
            std::fs::write(&place, "new").unwrap();
            std::fs::write(sys::aside(&place, &up), "old").unwrap();
            std::fs::write(up.join("trying"), "1.0.1").unwrap();
            let (looked, stopped) = (Cell::new(0), Cell::new(false));
            let runs = || {
                looked.set(looked.get() + 1);
                let (on, fine) = goes(looked.get());
                if fine { let _ = std::fs::remove_file(up.join("trying")); }
                on
            };
            assert_eq!(watch(&place, &up, &|| (), &runs, &|| stopped.set(true), quick), back, "{name}");
            assert_eq!(stopped.get(), name == "hangs");
            assert_eq!(read(&place), if back { "old" } else { "new" }, "{name}");
            assert_eq!(read(&up.join("bad")), if back { "1.0.1" } else { "" }, "{name}");
            std::fs::remove_dir_all(at).unwrap();
        }
    }
    /// The one before ends right after it has put the new one there. Only the new one may say that it works.
    #[test]
    fn only_the_new_one_says_that_it_works() {
        let at = folder("tried");
        std::fs::write(at.join("trying"), "1.0.1").unwrap();
        assert!(!tried(&at, "1.0.0") && at.join("trying").exists());
        assert!(tried(&at, "1.0.1") && !at.join("trying").exists());
        assert!(!tried(&at, "1.0.1"), "said once");
        std::fs::remove_dir_all(at).unwrap();
    }
    /// A `dive --mcp` that a coding agent started goes on running from the old file, and must not hold up the next update.
    #[cfg(windows)]
    #[test]
    fn an_old_one_that_still_runs_is_no_obstacle() {
        let at = folder("held");
        let (place, up) = (at.join("dive.exe"), at.join("update"));
        std::fs::create_dir_all(&up).unwrap();
        std::fs::copy(Path::new(&std::env::var("SystemRoot").unwrap()).join("System32/ping.exe"), up.join("old.exe")).unwrap();
        let mut held = sys::apart(Command::new(up.join("old.exe")).args(["-n", "30", "127.0.0.1"])).stdout(Stdio::null()).spawn().unwrap();
        std::fs::write(&place, "now").unwrap();
        std::fs::write(up.join("new"), "new").unwrap();
        swap(&place, &up.join("old.exe"), &up.join("new")).unwrap();
        let read = |p: &Path| std::fs::read_to_string(p).unwrap();
        assert_eq!((read(&place), read(&up.join("old.exe"))), ("new".into(), "now".into()));
        assert!(!sys::tidy(&place, &up), "that one is still there");
        held.kill().unwrap();
        held.wait().unwrap();
        for _ in 0..50 { if sys::tidy(&place, &up) { break } std::thread::sleep(Duration::from_millis(100)) }
        assert!(std::fs::read_dir(&up).unwrap().next().is_none());
        std::fs::remove_dir_all(at).unwrap();
    }
    #[test]
    fn nothing_changes_when_the_new_one_cannot_be_put_there() {
        let at = folder("swap");
        std::fs::write(at.join("a"), "old").unwrap();
        assert!(swap(&at.join("a"), &at.join("aside"), &at.join("missing")).is_err());
        assert_eq!(std::fs::read_to_string(at.join("a")).unwrap(), "old");
        std::fs::remove_dir_all(at).unwrap();
    }
}
