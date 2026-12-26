//! Dive-Setup.exe: the same program under another name. It puts itself where install.ps1 puts it, shows how that goes in Dive's own window,
//! and starts the Dive that is there then. Nothing has to be unpacked, and no console shows.
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use dive_types::json;
use dive_ui::{Options, Ui};

const FILES: [(&str, &str); 4] = [
    ("install.ps1", include_str!("../../../install.ps1")),
    ("Uninstall.cmd", include_str!("../../../Uninstall.cmd")),
    ("LICENSE", include_str!("../../../LICENSE")),
    ("LICENSES.txt", include_str!(concat!(env!("OUT_DIR"), "/LICENSES.txt"))),
];
const NO_WINDOW: u32 = 0x0800_0000;
/// So long it can be read that something goes on, however quick it is.
const SHOWS: Duration = Duration::from_millis(1800);
/// The window stays until the one of the installed Dive has come.
const OVERLAPS: Duration = Duration::from_millis(1500);

/// Whether this was started as the installer. A browser may have called it "Dive-Setup (1).exe".
pub fn is_one() -> bool { std::env::current_exe().is_ok_and(|e| named_so(&e)) }
fn named_so(exe: &Path) -> bool { exe.file_stem().is_some_and(|n| n.to_string_lossy().to_lowercase().contains("setup")) }

pub fn run() {
    if !crate::sys::only_installer() { return }
    let (tell, told) = mpsc::channel::<String>();
    let ui = Ui::start(std::sync::Arc::new(move |name, _| { let _ = tell.send(name.into()); }), std::sync::Arc::new(|_, _| ()), Options { bare: true, ..Default::default() });
    let says = |phase: &str, more: &str| ui.send(json!({"type": "install", "phase": phase, "more": more}));
    says("runs", "");
    ui.open();
    let (begun, folder) = (Instant::now(), std::env::var_os("DIVE_INSTALL_TO").map(PathBuf::from));
    loop {
        match put(folder.as_deref()) {
            Ok(exe) => {
                std::thread::sleep(SHOWS.saturating_sub(begun.elapsed()));
                says("done", "");
                std::thread::sleep(Duration::from_millis(700));
                if folder.is_none() { let _ = Command::new(&exe).current_dir(exe.parent().unwrap_or(Path::new("."))).spawn(); }
                std::thread::sleep(OVERLAPS);
                break;
            }
            Err(why) => {
                says("failed", &why);
                // until they try again, or close the window
                loop {
                    match told.recv() {
                        Ok(n) if n == "install" => break,
                        Ok(n) if n != "panel" || ui.seen().open => {}
                        _ => std::process::exit(1),
                    }
                }
                says("runs", "");
            }
        }
    }
    std::process::exit(0)
}
/// Installs this program, for a test into a folder of its own, from where it does not start by itself. Gives back where it is then, or why not, in words.
fn put(folder: Option<&Path>) -> Result<PathBuf, String> {
    let from = std::env::temp_dir().join(format!("dive_setup_{}", std::process::id()));
    let done = (|| {
        std::fs::create_dir_all(&from)?;
        for (name, text) in FILES { std::fs::write(from.join(name), text)? }
        // read and written, not copied: a copy keeps the mark of a download, and Windows would ask about it at every start
        std::fs::write(from.join("dive.exe"), std::fs::read(std::env::current_exe()?)?)?;
        let mut c = Command::new("powershell.exe");
        c.args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-File"]).arg(from.join("install.ps1")).args(["-NoModels", "-NoStart"]);
        if let Some(f) = folder { c.arg("-Folder").arg(f).arg("-NoStartup"); }
        c.creation_flags(NO_WINDOW).stdin(std::process::Stdio::null()).output()
    })();
    let _ = std::fs::remove_dir_all(&from);
    let out = done.map_err(|e| e.to_string())?;
    let there = folder.map(Path::to_path_buf).or_else(|| Some(PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("Programs").join("Dive"))).unwrap_or_default().join("dive.exe");
    if out.status.success() && there.exists() { Ok(there) } else { Err(why(&String::from_utf8_lossy(&out.stdout), &String::from_utf8_lossy(&out.stderr))) }
}
/// The last thing the script said.
fn why(said: &str, errors: &str) -> String {
    let last = |s: &str| s.lines().rev().map(str::trim).find(|l| !l.is_empty()).map(str::to_string);
    last(said).or_else(|| last(errors)).unwrap_or_else(|| "PowerShell could not run the installer.".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn it_is_the_installer_by_its_name() {
        for yes in ["Dive-Setup.exe", "dive-setup (1).exe", "Dive Setup.exe"] { assert!(named_so(Path::new(yes)), "{yes}") }
        for no in ["dive.exe", "Dive.exe"] { assert!(!named_so(Path::new(no)), "{no}") }
    }
    #[test]
    fn the_reason_is_the_last_line() {
        assert_eq!(why("\r\nDive\r\n  Updating C:\\x\r\n\r\n  Dive needs 0.3 GB of free disk space there.\r\n", ""), "Dive needs 0.3 GB of free disk space there.");
        assert_eq!(why("", "blocked by policy\r\n"), "blocked by policy");
        assert!(!why("", "").is_empty());
    }
    /// What install.ps1 copies is what the installer carries.
    #[test]
    fn it_carries_all_that_the_script_copies() {
        let script = FILES[0].1;
        let line = script.lines().find(|l| l.contains("ForEach-Object { Copy-Item -LiteralPath (Join-Path $Here")).unwrap();
        for name in line.split('\'').skip(1).step_by(2).filter(|n| *n != "dive.exe") { assert!(FILES.iter().any(|f| f.0 == name), "{name}") }
    }
}
