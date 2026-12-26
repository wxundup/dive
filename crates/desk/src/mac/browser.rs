//! Which browsers there are on a Mac, and how Dive's own one is started without a window.
use crate::{hands, win};
use std::fs::File;
use std::os::fd::{AsRawFd, OwnedFd};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

/// Programs that speak the protocol, those that most have first.
const KNOWN: [&str; 8] = ["Google Chrome", "Microsoft Edge", "Brave Browser", "Vivaldi", "Chromium", "Thorium", "Helium", "Opera"];
/// The browser to use: theirs when it can be worked this way, so that pages look as they know them. Otherwise the first of the others that is there.
pub fn program() -> Option<PathBuf> {
    // one that is not among the apps, such as that of a test
    if let Some(app) = std::env::var_os("DIVE_BROWSER") { return crate::os::hands::executable(Path::new(&app)) }
    let theirs = hands::browser().map(PathBuf::from).filter(|p| { let name = win::stem(&p.to_string_lossy()); KNOWN.iter().any(|k| name.starts_with(&k.to_lowercase())) });
    let home = PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
    let app = theirs.or_else(|| KNOWN.iter().flat_map(|k| [Path::new("/Applications").join(format!("{k}.app")), home.join("Applications").join(format!("{k}.app"))]).find(|p| p.is_dir()))?;
    crate::os::hands::executable(&app)
}
/// Where its profile lies: sign-ins, history, settings.
pub fn profile() -> PathBuf { std::env::var_os("HOME").map_or_else(std::env::temp_dir, PathBuf::from).join("Library/Application Support/Dive/browser") }

/// All that ends together: a program and what it starts have one number as a group. When Dive itself dies, the pipe to the browser closes, and it ends by itself.
pub struct Cage(i32);
impl Cage {
    /// On a Mac nothing makes it slower than what they work with, so it is so already.
    pub fn as_usual(&self) -> std::io::Result<()> { Ok(()) }
}
/// The browser that runs.
pub struct Running {
    pub cage: Cage,
    process: parking_lot::Mutex<Child>,
}
impl Running {
    /// Whether it has ended, or does so within that many milliseconds.
    pub fn ended(&self, ms: u32) -> bool {
        let begun = Instant::now();
        loop {
            if !matches!(self.process.lock().try_wait(), Ok(None)) { return true }
            if begun.elapsed() >= Duration::from_millis(ms.into()) { return false }
            std::thread::sleep(Duration::from_millis(5));
        }
    }
}
impl Drop for Running {
    fn drop(&mut self) {
        let over = self.ended(0);
        // what it started may still be there
        unsafe { libc::kill(-self.cage.0, libc::SIGKILL) };
        if !over { let _ = self.process.lock().wait(); }
    }
}
/// What it calls itself. Without a window it would say so, and then some pages give it nothing.
fn named(exe: &Path) -> Option<String> {
    let about = objc2_foundation::NSBundle::bundleWithPath(&objc2_foundation::NSString::from_str(&win::bundle(exe)?.to_string_lossy()))?;
    let version = about.objectForInfoDictionaryKey(&objc2_foundation::NSString::from_str("CFBundleShortVersionString"))?.downcast::<objc2_foundation::NSString>().ok()?.to_string();
    let name = win::stem(&exe.to_string_lossy());
    // the others have a count of their own there, and say what they are anyway
    let main = version.split('.').next().filter(|v| v.parse::<u32>().is_ok_and(|v| v > 100) && (name.starts_with("google chrome") || name.starts_with("chromium") || name.starts_with("microsoft edge")))?;
    Some(format!("--user-agent=Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/{main}.0.0.0 Safari/537.36{}", if name.starts_with("microsoft edge") { format!(" Edg/{main}.0.0.0") } else { String::new() }))
}
/// Starts it. Returns what is written to it, what it writes, and the program itself. No desktop is needed, because it has no window at all.
pub fn start(_desk: &str, exe: &Path, profile: &Path, switches: &[&str], more: &[&str]) -> Result<(File, File, Running), String> {
    let said = |e: std::io::Error| e.to_string();
    let (theirs_in, write) = std::io::pipe().map_err(said)?;
    let (read, theirs_out) = std::io::pipe().map_err(said)?;
    let (three, four) = (theirs_in.as_raw_fd(), theirs_out.as_raw_fd());
    let mut c = Command::new(exe);
    c.args(["--headless=new", "--remote-debugging-pipe"]).arg(format!("--user-data-dir={}", profile.display())).args(switches).args(named(exe));
    // the marks around a switch are for the one line that Windows makes of all of them
    c.args(more.iter().map(|m| m.trim_matches('"'))).arg("about:blank").stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).process_group(0);
    // SAFETY: only calls that are allowed between the start of a program and its own first line. Chromium reads from number 3 and writes to 4. The pipes may have these
    // numbers here already, so they go out of the way first.
    unsafe {
        c.pre_exec(move || {
            let (a, b) = (libc::fcntl(three, libc::F_DUPFD_CLOEXEC, 10), libc::fcntl(four, libc::F_DUPFD_CLOEXEC, 10));
            if a < 0 || b < 0 || libc::dup2(a, 3) < 0 || libc::dup2(b, 4) < 0 { return Err(std::io::Error::last_os_error()) }
            Ok(())
        });
    }
    let process = c.spawn().map_err(said)?;
    drop((theirs_in, theirs_out));
    let running = Running { cage: Cage(process.id() as i32), process: process.into() };
    Ok((File::from(OwnedFd::from(write)), File::from(OwnedFd::from(read)), running))
}
/// Brings a program that was just started to the front, because they are to use it.
pub fn comes(child: &Child) {
    let pid = child.id() as i32;
    let _ = std::thread::Builder::new().name("browser".into()).spawn(move || {
        let begun = Instant::now();
        while begun.elapsed() < Duration::from_secs(10) {
            std::thread::sleep(Duration::from_millis(100));
            if let Some(w) = dive_mac::windows::shown().into_iter().find(|w| w.pid == pid && w.layer == 0 && w.area.2 - w.area.0 > 200) { return hands::to_front(w.id) }
        }
    });
}
