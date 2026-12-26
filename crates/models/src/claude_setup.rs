//! Gets Claude Code ready for somebody who does not have it yet: its own installer from Anthropic, then its own sign-in in the browser.
//! Dive starts both and waits. It never sees the password or what Claude Code keeps of the sign-in.
use std::cell::Cell;
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::time::{Duration, Instant, SystemTime};

use dive_types::{Fault, Result, Value, failed, py};

use crate::sys::{self, Job};

/// How long the installer may take, on a slow connection, and how long somebody may take to sign in.
const INSTALLS: Duration = Duration::from_secs(30 * 60);
const SIGNS_IN: Duration = Duration::from_secs(15 * 60);
const LOOKS: Duration = Duration::from_millis(250);

#[derive(Debug, Clone, PartialEq)]
pub enum Step {
    /// bytes that have arrived so far
    Installing(u64),
    /// the page to sign in on, which Claude Code has opened in the browser
    SigningIn(String),
}

/// Runs a program without a window. Its lines come through the channel, and it ends with this.
struct Running { child: Child, _job: Option<Job>, lines: Receiver<String>, _input: Option<ChildStdin> }
impl Running {
    fn start(mut c: Command) -> Result<Running> {
        sys::apart(&mut c);
        let mut child = c.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().map_err(|e| Fault::Failed(e.to_string()))?;
        let (job, (tell, lines)) = (Job::holding(&child), channel());
        let ways: [Option<Box<dyn Read + Send>>; 2] = [child.stdout.take().map(|o| Box::new(o) as _), child.stderr.take().map(|o| Box::new(o) as _)];
        for way in ways.into_iter().flatten() {
            let tell = tell.clone();
            std::thread::spawn(move || for l in BufReader::new(way).split(b'\n').map_while(std::result::Result::ok) {
                if tell.send(String::from_utf8_lossy(&l).trim().to_string()).is_err() { return }
            });
        }
        // the input stays open: Claude Code would take its end for an answer
        let input = child.stdin.take();
        Ok(Running { child, _job: job, lines, _input: input })
    }
    /// Until it ends: whether all went well, and what it said. each: every line, and None now and then.
    fn wait(mut self, most: Duration, stop: &dyn Fn() -> bool, each: &mut dyn FnMut(Option<&str>)) -> Result<(bool, Vec<String>)> {
        let (began, mut said) = (Instant::now(), vec![]);
        loop {
            if stop() { return Err(Fault::Stopped) }
            if began.elapsed() > most { return failed("It took too long") }
            match self.lines.recv_timeout(LOOKS) {
                Ok(l) if l.is_empty() => {}
                Ok(l) => { each(Some(&l)); said.push(l) }
                Err(RecvTimeoutError::Timeout) => each(None),
                Err(RecvTimeoutError::Disconnected) => std::thread::sleep(LOOKS),
            }
            // what it leaves behind may hold its output open, so its own end counts
            if let Ok(Some(status)) = self.child.try_wait() {
                while let Ok(l) = self.lines.recv_timeout(Duration::from_millis(50)) { each(Some(&l)); if !l.is_empty() { said.push(l) } }
                return Ok((status.success(), said));
            }
        }
    }
}
impl Drop for Running {
    fn drop(&mut self) {
        if let Some(job) = &self._job { job.kill() }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Whether this Claude Code is signed in.
pub fn signed_in(exe: &Path) -> bool {
    let mut c = Command::new(exe);
    c.args(["auth", "status"]);
    let Ok((_, said)) = Running::start(c).and_then(|r| r.wait(Duration::from_secs(20), &|| false, &mut |_| ())) else { return false };
    let all = said.join("\n");
    let json = all.find('{').zip(all.rfind('}')).and_then(|(a, b)| serde_json::from_str::<Value>(all.get(a..=b)?).ok());
    json.is_some_and(|v| v["loggedIn"] == true)
}

/// The line that https://code.claude.com/docs/en/setup tells people to run.
fn installer() -> Command {
    let (program, args): (&str, &[&str]) = if dive_types::MAC {
        ("/bin/bash", &["-c", "set -o pipefail; curl -fsSL https://claude.ai/install.sh | bash"])
    } else {
        ("powershell.exe", &["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-Command", "[Net.ServicePointManager]::SecurityProtocol = 'Tls12'; $ErrorActionPreference = 'Stop'; irm https://claude.ai/install.ps1 | iex"])
    };
    let mut c = Command::new(program);
    c.args(args);
    c
}
/// Where the installer puts what it downloads, before it is in its place.
fn downloads() -> PathBuf { std::env::home_dir().unwrap_or_default().join(".claude").join("downloads") }
/// How much of the newest download is there.
fn arrived(folder: &Path, since: SystemTime) -> u64 {
    let all = std::fs::read_dir(folder).into_iter().flatten().flatten().filter_map(|f| std::fs::metadata(f.path()).ok());
    all.filter(|m| m.is_file() && m.modified().is_ok_and(|t| t >= since)).map(|m| m.len()).max().unwrap_or(0)
}
pub fn install(stop: &dyn Fn() -> bool, tell: &dyn Fn(Step)) -> Result { install_with(installer(), &downloads(), stop, tell) }
pub fn install_with(installer: Command, folder: &Path, stop: &dyn Fn() -> bool, tell: &dyn Fn(Step)) -> Result {
    let (since, mut most) = (SystemTime::now(), 0);
    tell(Step::Installing(0));
    let (fine, said) = Running::start(installer)?.wait(INSTALLS, stop, &mut |_| {
        let now = arrived(folder, since);
        if now > most { most = now; tell(Step::Installing(now)) }
    })?;
    if fine { return Ok(()) }
    // PowerShell writes the script it ran in front of what went wrong
    let why = said.iter().find(|l| ["Failed", "Error:", "Claude Code does not", "Checksum", "curl:"].iter().any(|w| l.contains(w))).or(said.last()).map_or("", String::as_str);
    let why = why.split_once(" : ").map_or(why, |w| w.1);
    failed(format!("Claude Code could not be installed. {}", py::head(why, 160)))
}

/// Opens the page to sign in on in the browser, and comes back once they are in. again: whether they want that page once more. Claude Code opens it anew then,
/// because the address that it prints is of another page, which ends in a code to paste, and nobody could paste it here.
pub fn sign_in(exe: &Path, stop: &dyn Fn() -> bool, again: &dyn Fn() -> bool, tell: &dyn Fn(Step)) -> Result {
    let more = Cell::new(false);
    let (fine, said) = loop {
        let mut c = Command::new(exe);
        c.args(["auth", "login"]);
        tell(Step::SigningIn(String::new()));
        let got = Running::start(c)?.wait(SIGNS_IN, &|| { more.set(again()); more.get() || stop() }, &mut |l| if let Some(at) = l.and_then(|l| l.split_whitespace().find(|w| ours(w))) {
            tell(Step::SigningIn(at.into()));
        });
        if !more.get() || stop() { break got? }
    };
    if fine { return Ok(()) }
    failed(format!("Claude did not sign you in. {}", py::head(said.iter().rev().find(|l| !l.contains("https://")).map_or("", String::as_str), 160)))
}
/// Whether an address is a page of Anthropic.
pub fn ours(address: &str) -> bool {
    ["https://claude.ai/", "https://claude.com/", "https://platform.claude.com/", "https://console.anthropic.com/"].iter().any(|a| address.starts_with(a))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    fn shell(windows: &str, mac: &str) -> Command {
        let mut c = Command::new(if cfg!(windows) { "powershell.exe" } else { "/bin/bash" });
        if cfg!(windows) { c.args(["-NoProfile", "-Command", windows]) } else { c.args(["-c", mac]) };
        c
    }
    fn folder(name: &str) -> PathBuf {
        let f = std::env::temp_dir().join(format!("dive_claude_{name}_{}", std::process::id()));
        std::fs::create_dir_all(&f).unwrap();
        f
    }
    #[test]
    fn it_tells_how_much_has_arrived() {
        let (at, told) = (folder("grows"), RefCell::new(vec![]));
        let file = at.join("claude.exe");
        let f = file.display();
        let c = shell(&format!("[IO.File]::WriteAllBytes('{f}', (New-Object byte[] 3000)); Start-Sleep 1; [IO.File]::WriteAllBytes('{f}', (New-Object byte[] 9000)); Start-Sleep 1"), &format!("head -c 3000 /dev/zero > '{f}'; sleep 1; head -c 9000 /dev/zero > '{f}'; sleep 1"));
        install_with(c, &at, &|| false, &|s| told.borrow_mut().push(s)).unwrap();
        std::fs::remove_dir_all(&at).unwrap();
        assert_eq!(told.into_inner(), [Step::Installing(0), Step::Installing(3000), Step::Installing(9000)]);
    }
    #[test]
    fn it_says_why_it_failed() {
        let c = shell("Write-Output 'Setting up'; [Console]::Error.WriteLine('Write-Error: x : Failed to get latest version: no internet'); exit 1", "echo 'Setting up'; echo 'x : Failed to get latest version: no internet' >&2; exit 1");
        let why = install_with(c, Path::new("nowhere"), &|| false, &|_| ()).unwrap_err().to_string();
        assert_eq!(why, "Claude Code could not be installed. Failed to get latest version: no internet");
    }
    /// Cancel ends the installer, and at once.
    #[test]
    fn it_can_be_stopped() {
        let began = Instant::now();
        let got = install_with(shell("Start-Sleep 30", "sleep 30"), Path::new("nowhere"), &|| began.elapsed() > Duration::from_millis(600), &|_| ());
        assert_eq!(got, Err(Fault::Stopped));
        assert!(began.elapsed() < Duration::from_secs(5), "{:?}", began.elapsed());
    }
    /// Downloads 250 MB. To be run with USERPROFILE, or HOME on a Mac, naming an empty folder, and BROWSER a program that does nothing:
    /// it installs into that one, and goes as far as the page to sign in on.
    #[test]
    #[ignore]
    fn the_real_installer_ends_at_the_sign_in() {
        let home = std::env::home_dir().unwrap();
        assert!(std::fs::read_dir(&home).is_ok_and(|mut d| d.next().is_none()), "an empty folder for a home, not {}", home.display());
        let (began, most) = (Instant::now(), std::cell::Cell::new(0));
        install(&|| false, &|s| if let Step::Installing(n) = s { most.set(n) }).unwrap();
        println!("installed after {:.0} s, {} MB seen", began.elapsed().as_secs_f64(), most.get() / 1_000_000);
        assert!(most.get() > 50_000_000);
        let exe = home.join(".local/bin").join(if cfg!(windows) { "claude.exe" } else { "claude" });
        assert!(exe.exists() && !signed_in(&exe));
        let page = RefCell::new(String::new());
        assert_eq!(sign_in(&exe, &|| !page.borrow().is_empty(), &|| false, &|s| if let Step::SigningIn(p) = s { *page.borrow_mut() = p }), Err(Fault::Stopped));
        assert!(ours(&page.borrow()), "{}", page.borrow());
        println!("the page after {:.0} s", began.elapsed().as_secs_f64());
    }
    /// The second time it is opened they sign in.
    #[cfg(unix)]
    #[test]
    fn the_page_to_sign_in_on_comes_once_more() {
        use std::os::unix::fs::PermissionsExt;
        let at = folder("again");
        let (exe, opened, asked) = (at.join("claude"), at.join("opened"), Cell::new(false));
        std::fs::write(&exe, format!("#!/bin/sh\necho \"$*\" >> '{0}'\n[ $(wc -l < '{0}') -eq 2 ] || sleep 30\n", opened.display())).unwrap();
        std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755)).unwrap();
        let again = || opened.exists() && !asked.replace(true);
        assert_eq!(sign_in(&exe, &|| false, &again, &|_| ()), Ok(()));
        assert_eq!(std::fs::read_to_string(&opened).unwrap(), "auth login\nauth login\n");
        std::fs::remove_dir_all(&at).unwrap();
    }
    #[test]
    fn only_pages_of_anthropic_are_opened() {
        assert!(ours("https://claude.ai/oauth/authorize?x=1"));
        assert!(!ours("https://claude.ai.example.com/") && !ours("http://claude.ai/") && !ours("file:///c:/x"));
    }
}
