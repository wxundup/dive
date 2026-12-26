//! Whether Dive starts together with the Mac. For that macOS reads a small file in the Library of the user. They can switch it off in System Settings, General, Login Items, as well.
use dive_types::{Fault, Result};
use std::path::{Path, PathBuf};

/// As in the Info.plist of Dive.app.
const NAME: &str = "com.wxundup.dive";

fn place() -> PathBuf { PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join("Library/LaunchAgents") }
pub fn starts() -> bool { starts_in(&place()) }
/// Has this program started when they log in from now on, out of the way, or no longer.
pub fn start(on: bool) -> Result {
    let exe = std::env::current_exe().map_err(|e| Fault::Failed(e.to_string()))?;
    start_in(&place(), on, &exe)
}
fn file(folder: &Path) -> PathBuf { folder.join(format!("{NAME}.plist")) }
fn starts_in(folder: &Path) -> bool { file(folder).is_file() }
fn start_in(folder: &Path, on: bool, exe: &Path) -> Result {
    let fault = |e: std::io::Error| Fault::Failed(format!("macOS did not let Dive change what starts with the Mac: {e}"));
    let to = file(folder);
    if !on { return match std::fs::remove_file(&to) { Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(fault(e)), _ => Ok(()) } }
    let safe = |s: &str| s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
    // not kept alive: who closes Dive wants it closed
    let text = format!(r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>Label</key><string>{NAME}</string>
    <key>AssociatedBundleIdentifiers</key><string>{NAME}</string>
    <key>ProgramArguments</key><array><string>{}</string><string>--hidden</string></array>
    <key>RunAtLoad</key><true/>
    <key>LimitLoadToSessionType</key><string>Aqua</string>
    <key>ProcessType</key><string>Interactive</string>
</dict>
</plist>
"#, safe(&exe.to_string_lossy()));
    std::fs::create_dir_all(folder).map_err(fault)?;
    let new = to.with_extension("new");
    std::fs::write(&new, text).and_then(|_| std::fs::rename(&new, &to)).map_err(fault)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_is_switched_on_and_off() {
        let folder = std::env::temp_dir().join(format!("dive_logon_{}", std::process::id())); // never where macOS looks
        assert!(!starts_in(&folder));
        start_in(&folder, false, Path::new("/x")).unwrap();
        start_in(&folder, true, Path::new("/Applications/Dive & <Co>.app/Contents/MacOS/dive")).unwrap();
        assert!(starts_in(&folder));
        let said = std::process::Command::new("/usr/bin/plutil").args(["-extract", "ProgramArguments", "json", "-o", "-"]).arg(file(&folder)).output().unwrap();
        assert_eq!(String::from_utf8_lossy(&said.stdout).replace("\\/", "/").trim(), r#"["/Applications/Dive & <Co>.app/Contents/MacOS/dive","--hidden"]"#);
        start_in(&folder, false, Path::new("/x")).unwrap();
        assert!(!starts_in(&folder));
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
