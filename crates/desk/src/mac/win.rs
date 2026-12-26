//! Small calls to macOS that several parts need. A window goes by the number the window server gives it.
use crate::os::ax::{self, Fail};
use dive_mac::windows;
use objc2_app_kit::NSRunningApplication;
use objc2_core_graphics::CGEvent;
use parking_lot::Mutex;
use std::path::{Path, PathBuf};

/// What the title bar says and the name of the app, as on Windows: "Plan.txt - TextEdit". An app that leaves out its own name still has to be told by it.
pub fn title(hwnd: isize) -> String {
    let Some(w) = windows::one(hwnd) else { return String::new() };
    titled(&w)
}
pub(crate) fn titled(w: &windows::Win) -> String {
    let said = if w.title.is_empty() { ax::window(w.id).map(|w| w.text("AXTitle")).unwrap_or_default() } else { w.title.clone() };
    with_app(&said, &w.app)
}
pub(crate) fn with_app(title: &str, app: &str) -> String {
    let title = title.trim().trim_end_matches(" — Edited").trim();
    if title.is_empty() { return app.into() }
    if title.to_lowercase().contains(&app.to_lowercase()) { title.into() } else { format!("{title} - {app}") }
}
pub fn pid(hwnd: isize) -> u32 { windows::one(hwnd).map_or(0, |w| w.pid as u32) }
/// All windows people work in, front first, and after those the ones that are hidden, minimised or on another space.
pub fn all() -> Vec<isize> {
    let mut out: Vec<isize> = windows::shown().iter().filter(|w| w.layer == 0).map(|w| w.id).collect();
    let more: Vec<isize> = windows::all().iter().filter(|w| w.layer == 0 && !out.contains(&w.id)).map(|w| w.id).collect();
    out.extend(more);
    out
}
pub fn cursor() -> (i32, i32) {
    let at = CGEvent::location(CGEvent::new(None).as_deref());
    (at.x as i32, at.y as i32)
}
/// The file a program was started from.
pub fn exe(pid: u32) -> Option<PathBuf> {
    let mut buf = [0u8; 4096];
    let n = unsafe { libc::proc_pidpath(pid as i32, buf.as_mut_ptr().cast(), buf.len() as u32) };
    (n > 0).then(|| PathBuf::from(String::from_utf8_lossy(&buf[..n as usize]).into_owned()))
}
/// The app a file belongs to, the outermost one: what helps Chrome is Chrome.
pub fn bundle(path: &Path) -> Option<&Path> { path.ancestors().filter(|p| p.extension().is_some_and(|e| e == "app")).last() }
/// "google chrome" for Google Chrome.app, as the Finder shows it, in small letters. Empty when it is gone.
pub fn program(pid: u32) -> String {
    static MET: Mutex<Vec<(u32, u64, String)>> = Mutex::new(vec![]);
    if pid == 0 { return String::new() }
    let begun = begun(pid);
    if let Some(m) = MET.lock().iter().find(|m| m.0 == pid && m.1 == begun) { return m.2.clone() }
    let name = exe(pid).map(|p| stem(&p.to_string_lossy())).unwrap_or_default();
    let mut met = MET.lock();
    met.retain(|m| m.0 != pid);
    if met.len() > 200 { met.remove(0); }
    met.push((pid, begun, name.clone()));
    name
}
/// When a program started. Together with its number it is that one and no later one.
fn begun(pid: u32) -> u64 {
    // SAFETY: the structure is as large as said.
    unsafe {
        let mut info: libc::proc_bsdinfo = std::mem::zeroed();
        let n = libc::proc_pidinfo(pid as i32, libc::PROC_PIDTBSDINFO, 0, (&raw mut info).cast(), size_of::<libc::proc_bsdinfo>() as i32);
        if n > 0 { info.pbi_start_tvsec * 1_000_000 + info.pbi_start_tvusec } else { 0 }
    }
}
/// The name of a program without its folder and ending, in small letters, from the path of its app or of any file in that.
pub fn stem(path: &str) -> String {
    let p = Path::new(path);
    bundle(p).unwrap_or(p).file_stem().map(|s| s.to_string_lossy().to_lowercase()).unwrap_or_default()
}
/// The app a window belongs to, as macOS runs it.
pub fn app(pid: u32) -> Option<objc2::rc::Retained<NSRunningApplication>> { NSRunningApplication::runningApplicationWithProcessIdentifier(pid as i32) }
/// Whether the Mac plays something now that is not from Dive.
pub fn sounds() -> bool { dive_mac::sound::playing() }
/// Windows has a list of kinds of files that it warns of. On a Mac Dive's own list in papers.rs stands for that.
pub fn is_dangerous(_kind: &str) -> bool { false }
/// Whatever lies in the folder of the apps is found by itself, so there is nothing to do.
pub fn in_start_menu() -> dive_types::Result { Ok(()) }
/// What a double click on it would do.
pub fn start(what: &str) -> Result<(), Fail> { crate::os::hands::start(what, false).map_err(|_| Fail::REFUSED) }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_program_goes_by_the_name_of_its_app() {
        for (path, name) in [("/Applications/Google Chrome.app/Contents/Frameworks/Google Chrome Framework.framework/Versions/1/Helpers/Google Chrome Helper.app/Contents/MacOS/Google Chrome Helper", "google chrome"),
            ("/System/Library/CoreServices/Finder.app/Contents/MacOS/Finder", "finder"), ("/Applications/Discord.app", "discord"), ("/usr/bin/some.tool", "some"), ("/Applications/iTerm.app/Contents/MacOS/iTerm2", "iterm"), ("", "")] {
            assert_eq!(stem(path), name, "{path}");
        }
        assert_eq!(program(std::process::id()), stem(&std::env::current_exe().unwrap().to_string_lossy()));
        assert_eq!(program(0), "");
    }
    #[test]
    fn a_title_says_which_app_it_is() {
        for (title, app, said) in [("Plan.txt", "TextEdit", "Plan.txt - TextEdit"), ("Plan.txt — Edited", "TextEdit", "Plan.txt - TextEdit"), ("Inbox - Google Chrome", "Google Chrome", "Inbox - Google Chrome"), ("", "Notes", "Notes"), ("Discord | #general", "Discord", "Discord | #general")] {
            assert_eq!(with_app(title, app), said);
        }
    }
}
