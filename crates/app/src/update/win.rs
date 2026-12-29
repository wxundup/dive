//! An installed Dive on Windows is one folder. dive.exe is also what Dive-Setup.exe is, so that file is all that comes.
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use dive_types::Result;

pub const FILE: &str = "Dive-Setup.exe";
/// What lies beside dive.exe. The installer and every update write it.
pub const FILES: [(&str, &str); 4] = [
    ("install.ps1", include_str!("../../../../install.ps1")),
    ("Uninstall.cmd", include_str!("../../../../Uninstall.cmd")),
    ("LICENSE", include_str!("../../../../LICENSE")),
    ("LICENSES.txt", include_str!(concat!(env!("OUT_DIR"), "/LICENSES.txt"))),
];
const NO_WINDOW: u32 = 0x0800_0000;

/// A new version keeps all that Windows was told about this one.
pub fn by_itself() -> bool { true }
/// dive.exe, if install.ps1 put it there.
pub fn place() -> Option<PathBuf> { std::env::current_exe().ok().filter(|e| e.with_file_name(".tools").join("installed").is_file()) }
/// Beside it, so that a file moves into its place in one step.
pub fn folder_of(place: &Path) -> Option<PathBuf> { Some(place.with_file_name(".tools").join("update")) }
pub fn folder() -> Option<PathBuf> { folder_of(&place()?) }
/// Where dive.exe was before this program was moved into that folder.
pub fn moved(folder: &Path) -> Option<PathBuf> { Some(folder.parent()?.parent()?.join("dive.exe")) }
pub fn aside(_: &Path, folder: &Path) -> PathBuf { folder.join("old.exe") }
pub fn unpack(got: &Path, _: &Path, _: &Path) -> Result<PathBuf> { Ok(got.into()) }
pub fn program(thing: &Path) -> PathBuf { thing.into() }
pub fn remove(thing: &Path) { let _ = std::fs::remove_file(thing); }
pub fn apart(c: &mut Command) -> &mut Command { c.creation_flags(NO_WINDOW) }
pub fn start(place: &Path, how: &[String]) { let _ = Command::new(place).args(how).current_dir(place.parent().unwrap_or(Path::new("."))).spawn(); }
/// What lies beside dive.exe belongs to this version too.
pub fn settle(place: &Path) { for (name, text) in FILES { let _ = std::fs::write(place.with_file_name(name), text); } }
