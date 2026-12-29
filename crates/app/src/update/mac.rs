//! On a Mac Dive is one app, which comes in a disk image.
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

use dive_types::{Result, failed};

pub const FILE: &str = "Dive.dmg";

fn works(c: &mut Command) -> bool { c.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok_and(|s| s.success()) }
/// Only with a certificate of Apple's. macOS holds what they allowed to it then. Without one it forgets that with every new version, so they choose when.
pub fn by_itself() -> bool {
    let signed = || Some(Command::new("/usr/bin/codesign").args(["-d", "--verbose=2"]).arg(place()?).output().ok()?.stderr);
    signed().is_some_and(|s| String::from_utf8_lossy(&s).lines().any(|l| l.strip_prefix("TeamIdentifier=").is_some_and(|t| t != "not set")))
}
/// Dive.app, unless it is still in its disk image or was built here.
pub fn place() -> Option<PathBuf> {
    let app = std::env::current_exe().ok()?.ancestors().find(|p| p.file_name().is_some_and(|n| n == "Dive.app"))?.to_path_buf();
    (app.parent().is_some_and(|p| p.ends_with("Applications")) && !app.starts_with("/Volumes")).then_some(app)
}
pub fn folder_of(_: &Path) -> Option<PathBuf> { folder() }
pub fn folder() -> Option<PathBuf> { Some(dive_types::home().join("update")) }
pub fn moved(_: &Path) -> Option<PathBuf> {
    // the running app may be told its old place or the one it was moved to
    let app = std::env::current_exe().ok()?.ancestors().find(|p| p.extension().is_some_and(|x| x == "app"))?.to_path_buf();
    Some(app.with_file_name("Dive.app"))
}
/// In the same folder, so that it moves in one step. The dot hides it.
pub fn aside(place: &Path, _: &Path) -> PathBuf { place.with_file_name(".Dive-before.app") }
pub fn unpack(got: &Path, folder: &Path, place: &Path) -> Result<PathBuf> {
    let (image, fresh) = (folder.join("image"), place.with_file_name(".Dive-new.app"));
    remove(&fresh);
    let _ = std::fs::create_dir_all(&image);
    if !works(Command::new("/usr/bin/hdiutil").args(["attach", "-nobrowse", "-readonly", "-noautoopen", "-mountpoint"]).arg(&image).arg(got)) { return failed("macOS could not open the new version") }
    let copied = works(Command::new("/usr/bin/ditto").arg(image.join("Dive.app")).arg(&fresh));
    works(Command::new("/usr/bin/hdiutil").args(["detach", "-force"]).arg(&image));
    if copied && works(Command::new("/usr/bin/codesign").args(["--verify", "--deep", "--strict"]).arg(&fresh)) { return Ok(fresh) }
    remove(&fresh);
    failed(format!("The new version could not be copied to {}", place.parent().unwrap_or(place).display()))
}
pub fn program(app: &Path) -> PathBuf { app.join("Contents/MacOS/dive") }
pub fn remove(app: &Path) { let _ = std::fs::remove_dir_all(app); }
pub fn apart(c: &mut Command) -> &mut Command { c }
/// Through the Finder's way, because macOS holds what is allowed to an app against whoever started it.
pub fn start(place: &Path, how: &[String]) -> Option<Child> {
    let mut c = Command::new("/usr/bin/open");
    // the Finder starts it with nothing of ours. A Dive with a folder of its own, for a test, keeps that
    for k in ["DIVE_HOME", "DIVE_UPDATES"] { if let Ok(v) = std::env::var(k) { c.arg("--env").arg(format!("{k}={v}")); } }
    works(c.arg("-n").arg(place).arg("--args").args(how));
    None
}
/// By its path, because the Finder started it and not this program.
pub fn stop(place: &Path, _: Option<Child>) { works(Command::new("/usr/bin/pkill").args(["-KILL", "-f"]).arg(format!("^{}", program(place).display()))); }
/// Takes away the version before.
pub fn tidy(place: &Path, folder: &Path) -> bool {
    remove(&aside(place, folder));
    !aside(place, folder).exists()
}
pub fn settle(_: &Path) {}
