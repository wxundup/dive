//! The programs of a background job on a Mac: which are closed to it, how one starts, and which of its windows is what.
//! They run hidden and are worked through accessibility, so what draws everything itself, such as a game, is nothing for a job here.
use crate::apart::{self, Posted};
use crate::bench::Files;
use crate::hands::{Device, key, parse_keys};
use crate::os::ax::{self, Part};
use crate::os::{beside, controls, hands, keys, screen};
use crate::text::one_line;
use crate::win;
use dive_mac::windows;
use objc2_app_kit::{NSRunningApplication, NSWorkspace};
use objc2_foundation::{NSBundle, NSString, NSURL};
use parking_lot::Mutex;
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

pub const BLIND: &str = ". The picture of it is the same too. Some programs, mostly for drawing and 3D, take no mouse and no keys while they are hidden: use their named menus and buttons then, a website that does the same, or a script";
/// Why an app without a program of its own is not opened.
pub fn only_there(app: &str) -> String { format!("{app} is not an app that can be started here. Use its website with the web tools, or another program") }

/// Browsers, chat, music and games, tools of macOS itself, and editors that bring back the user's own open files. Why they are not started here, and what to do instead.
pub fn closed(program: &str) -> Option<&'static str> {
    let is = |all: &[&str]| all.iter().any(|a| program == *a || program.strip_prefix(a).is_some_and(|r| r.starts_with(' ')));
    if is(&["safari", "google chrome", "microsoft edge", "firefox", "brave browser", "vivaldi", "chromium", "opera", "arc", "dia", "zen", "zen browser", "librewolf", "waterfox", "orion", "thorium", "helium", "duckduckgo", "tor browser", "ego lite"]) { return Some("Pages are for the web tools: web go") }
    if is(&["terminal", "iterm", "iterm2", "ghostty", "kitty", "warp", "alacritty", "wezterm", "hyper", "rio", "tabby", "script editor", "automator", "shortcuts", "keyboard maestro", "hammerspoon", "raycast", "alfred"]) { return Some("Commands are for the Bash tool") }
    if is(&["finder", "system settings", "system preferences", "activity monitor", "disk utility", "console", "migration assistant", "directory utility", "boot camp assistant", "system information", "audio midi setup", "colorsync utility", "bluetooth file exchange", "airport utility", "screen sharing", "remote desktop", "anydesk", "teamviewer", "parsec", "sunshine", "tailscale", "virtualbox", "vmware fusion", "parallels desktop", "utm", "cleanmymac", "app store", "software update", "time machine", "installer"]) { return Some("Tools that change macOS stay closed to you. For files use the file tools") }
    if is(&["textedit", "visual studio code", "vscodium", "code", "cursor", "windsurf", "sublime text", "zed", "xcode", "bbedit", "nova", "coteditor", "obsidian", "notion", "notes", "stickies", "microsoft onenote", "bear", "pages", "numbers", "keynote", "preview"]) { return Some("It would bring back what the user has open in it. Read and write the files themselves with the file tools") }
    if is(&["discord", "slack", "telegram", "whatsapp", "signal", "microsoft teams", "messages", "facetime", "mail", "calendar", "reminders", "contacts", "photos", "music", "tv", "podcasts", "books", "find my", "home", "maps", "phone", "spotify", "steam", "epic games launcher", "microsoft outlook", "thunderbird", "zoom", "zoom.us", "battle.net", "claude", "chatgpt"]) { return Some("It belongs to the user as it is, with their accounts in it, and runs only once. Use its website with the web tools") }
    if program.starts_with("blender") { return Some("It takes no mouse and no keys while it is hidden. Write a Python script for it and run that in the Bash tool: /Applications/Blender.app/Contents/MacOS/Blender --background --python script.py") }
    (program.starts_with("dive") || program.contains("uninst") || program.contains("setup") || program.contains("installer")).then_some("That stays closed to you")
}

// --- the window for files ------------------------------------------------------------------

/// The panel in which macOS asks for files, in or on this window, and whether it saves. It is the same one in every app, and has the same names for its parts in every language.
fn panel(hwnd: isize) -> Option<(bool, Part)> {
    let w = ax::window(hwnd)?.waits(1.0);
    let sheets = w.parts("AXSheets");
    std::iter::once(w).chain(sheets).find_map(|p| match p.text("AXIdentifier").as_str() { i if i.starts_with("save-panel") => Some((true, p)), i if i.starts_with("open-panel") => Some((false, p)), _ => None })
}
/// One part of a panel, by the name macOS has for it.
fn inside(of: &Part, id: &str) -> Option<Part> { ax::tree(of, 1.0, 3000, 12, &|n| !matches!(n.role.as_str(), "AXOutline" | "AXBrowser" | "AXTable")).into_iter().find(|n| n.text(ax::CALLED) == id).map(|n| n.part) }
const NAME: &str = "saveAsNameTextField";
const WHERE: &str = "where popup button";
/// Which folder a panel was taken to here: its window, the whole path of the folder, and what the panel called it then.
static TAKEN: Mutex<Vec<(isize, String, String)>> = Mutex::new(vec![]);
fn place(panel: &Part) -> String { inside(panel, WHERE).map(|p| p.text("AXValue")).unwrap_or_default() }

/// Which window for files this is, if it is one.
pub fn files_of(hwnd: isize, _title: &str) -> Option<Files> {
    let (saves, p) = panel(hwnd)?;
    if !saves { return Some(Files::Open) }
    let name = inside(&p, NAME).map(|f| f.text("AXValue")).unwrap_or_default();
    // the whole path is only known for a folder that this program went to itself, and only while the panel still shows that
    let now = place(&p);
    Some(Files::Save(Some(TAKEN.lock().iter().find(|t| t.0 == hwnd && t.2 == now).map_or(name.clone(), |t| Path::new(&t.1).join(&name).to_string_lossy().into_owned()))))
}
/// In a panel that saves, a whole path is no name: macOS wants the folder in a field of its own. So it goes there, and the name into the field for that. None: this window is none.
pub fn types_path(hwnd: isize, text: &str) -> Option<Result<String, String>> {
    let (true, p) = panel(hwnd)? else { return None };
    let path = Path::new(text.trim().trim_matches('"'));
    let (Some(folder), Some(name), true) = (path.parent(), path.file_name(), path.is_absolute()) else { return None };
    Some(go_to(hwnd, &p, folder).and_then(|_| {
        let field = inside(&p, NAME).ok_or("The panel has no field for the name")?;
        field.write("AXValue", &name.to_string_lossy()).map_err(|e| e.message())?;
        let mut taken = TAKEN.lock();
        taken.retain(|t| t.0 != hwnd);
        taken.push((hwnd, folder.to_string_lossy().into_owned(), place(&p)));
        Ok("typed the path".into())
    }))
}
fn go_to(hwnd: isize, p: &Part, folder: &Path) -> Result<(), String> {
    if !folder.is_dir() { return Err(format!("There is no folder {}", folder.display())) }
    let hands = Posted::default();
    let press = |codes: &[u16]| { apart::activate(hwnd); hands.send(&codes.iter().map(|c| key(*c, false)).chain(codes.iter().rev().map(|c| key(*c, true))).collect::<Vec<_>>()) };
    let field = || p.parts("AXSheets").into_iter().chain(ax::window(hwnd).map(|w| w.parts("AXSheets")).unwrap_or_default()).find_map(|s| inside(&s, "PathTextField"));
    let until = |done: &dyn Fn() -> bool| { let begun = Instant::now(); while begun.elapsed() < Duration::from_secs(3) { if done() { return true } std::thread::sleep(Duration::from_millis(50)) } false };
    press(&[0x5B, 0x10, 0x47]); // cmd+shift+g
    if !until(&|| field().is_some()) { return Err("The panel did not ask for a folder".into()) }
    let at = field().ok_or("The panel did not ask for a folder")?;
    at.write("AXValue", &format!("{}/", folder.to_string_lossy().trim_end_matches('/'))).map_err(|e| e.message())?;
    std::thread::sleep(Duration::from_millis(200)); // it looks the folder up while it is written
    if at.act("AXConfirm").is_err() || !until(&|| field().is_none()) {
        press(&[0x0D]);
        if !until(&|| field().is_none()) { return Err("The panel did not go to that folder".into()) }
    }
    Ok(())
}

// --- the keyboard of a hidden program ----------------------------------------------------------

/// macOS gives keys to a window that has the keyboard, and one that is hidden never has it. So what they would do is done through accessibility, as far as that goes.
fn hidden(hwnd: isize) -> bool { Part::app(win::pid(hwnd) as i32).waits(1.0).yes("AXHidden") }
/// Where a job writes in each window: the field, the place in it and how much is selected, in units of UTF-16. A hidden program has no cursor of its own.
#[derive(Clone)]
struct Cursor { hwnd: isize, field: Part, at: usize, long: usize }
static CURSORS: Mutex<Vec<Cursor>> = Mutex::new(vec![]);
fn keep(c: Cursor) {
    let mut all = CURSORS.lock();
    all.retain(|l| l.hwnd != c.hwnd && beside::alive(l.hwnd));
    all.push(c);
}
/// The cursor goes to the end of this field.
pub(crate) fn worked_in(hwnd: isize, field: &Part) { keep(Cursor { hwnd, field: field.clone(), at: field.text("AXValue").encode_utf16().count(), long: 0 }) }
fn cursor(hwnd: isize) -> Option<Cursor> { CURSORS.lock().iter().find(|l| l.hwnd == hwnd).cloned().filter(|c| c.field.ask("AXRole").is_ok()) }
/// Puts text in place of what is selected.
fn puts(c: Cursor, text: &str) -> Result<(), String> {
    let e = &c.field;
    let was = e.text("AXValue");
    let all: Vec<u16> = was.encode_utf16().collect();
    let (from, to) = (c.at.min(all.len()), (c.at + c.long).min(all.len()));
    let want = String::from_utf16_lossy(&all[..from]) + text + &String::from_utf16_lossy(&all[to..]);
    let there = || { let begun = Instant::now(); while begun.elapsed() < Duration::from_millis(300) { if e.text("AXValue") != was { return true } std::thread::sleep(Duration::from_millis(10)) } false };
    // in a document only what is new is written, so that the rest keeps its looks
    let new = || e.role() == "AXTextArea" && ax::a_range(from, to - from).is_some_and(|r| e.set("AXSelectedTextRange", r.as_ref()).is_ok()) && e.ask("AXSelectedTextRange").ok().and_then(|r| ax::range(&r)) == Some((from, to - from))
        && e.write("AXSelectedText", text).is_ok() && there();
    if want != was && !new() {
        e.write("AXValue", &want).map_err(|e| e.message())?;
        if !there() { return Err("This field takes no text while the program is hidden".into()) }
    }
    keep(Cursor { at: from + text.encode_utf16().count(), long: 0, ..c });
    Ok(())
}
/// Types where the cursor is. None: the program takes real keys.
pub fn types(hwnd: isize, text: &str) -> Option<Result<(), String>> {
    if !hidden(hwnd) { return None }
    let Some(c) = cursor(hwnd) else { return Some(Err("This program is hidden, so it has no cursor yet. Say which field is meant with \"on\"".into())) };
    if screen::secret(&c.field) { return Some(Err("Passwords are never typed. The user has to do that part".into())) }
    Some(puts(c, text))
}
/// Does what a combo would do. None: the program takes real keys.
pub fn presses(hwnd: isize, combo: &str) -> Option<Result<(), String>> {
    if !hidden(hwnd) { return None }
    Some(parse_keys(combo).map_err(|e| e.to_string()).and_then(|k| does(hwnd, combo, &hands::meant(k, hwnd))))
}
fn does(hwnd: isize, combo: &str, codes: &[u16]) -> Result<(), String> {
    let no = || Err(format!("{combo} does nothing in this program while it is hidden. Use its menus, buttons and fields by their names"));
    let Some(c) = cursor(hwnd) else { return if unless_stuck(hwnd, || shortcut(hwnd, codes))? || codes == [0x1B] && cancels(hwnd) { Ok(()) } else { no() } };
    let all: Vec<u16> = c.field.text("AXValue").encode_utf16().collect();
    let (at, long) = (c.at.min(all.len()), c.long.min(all.len() - c.at.min(all.len())));
    // one sign can be several units, such as 😀
    let before = String::from_utf16_lossy(&all[..at]).chars().next_back().map_or(0, char::len_utf16);
    let after = String::from_utf16_lossy(&all[at..]).chars().next().map_or(0, char::len_utf16);
    let goes = |at: usize, long: usize| { keep(Cursor { at, long, ..c.clone() }); Ok(()) };
    match codes {
        [keys::COMMAND, 0x41] => goes(0, all.len()),
        [0x08 | 0x2E] if long > 0 => puts(c, ""),
        [0x08] => puts(Cursor { at: at - before, long: before, ..c }, ""),
        [0x2E] => puts(Cursor { at, long: after, ..c }, ""),
        [0x25] => goes(if long > 0 { at } else { at - before }, 0),
        [0x27] => goes(if long > 0 { at + long } else { at + after }, 0),
        [keys::COMMAND, 0x26] => goes(0, 0),
        [keys::COMMAND, 0x28] => goes(all.len(), 0),
        [0x0D] if c.field.role() == "AXTextArea" => puts(c, "\n"),
        [0x0D] => c.field.act("AXConfirm").or_else(|_| no()),
        [0x1B] if cancels(hwnd) => Ok(()),
        _ if unless_stuck(hwnd, || shortcut(hwnd, codes))? => Ok(()),
        _ => no(),
    }
}
/// Whether a window waits for a dialog that hangs on it, but cannot be seen. macOS does not bring such a dialog up while the program is hidden, and the window can only be closed again after it.
pub(crate) fn stuck(hwnd: isize) -> bool { apart::here() && ax::window(hwnd).is_some_and(|w| { let w = w.waits(1.0); w.parts("AXSheets").is_empty() && w.part("AXCloseButton").is_some_and(|b| b.ask("AXEnabled").is_ok_and(|v| !ax::yes(&v))) }) }
pub(crate) const STUCK: &str = "The program wants to show a dialog on this window, and macOS does not do that while the program is hidden. The window waits for it now, so nothing more can be done in it. Open the program again and do it without this step: files are made and saved with a script or the file tools";
/// Does this, and says so when the window is stuck after it.
pub(crate) fn unless_stuck<T>(hwnd: isize, press: impl FnOnce() -> T) -> Result<T, String> {
    let was = stuck(hwnd);
    let done = press();
    if was || !apart::here() { return Ok(done) }
    std::thread::sleep(Duration::from_millis(120));
    if stuck(hwnd) { Err(STUCK.into()) } else { Ok(done) }
}
/// Escape presses the button of a dialog that ends it.
fn cancels(hwnd: isize) -> bool {
    ax::window(hwnd).is_some_and(|w| { let w = w.waits(1.0); w.parts("AXSheets").into_iter().chain([w]).find_map(|w| w.part("AXCancelButton")).and_then(|b| screen::press(&b)).is_some_and(|d| d.is_ok()) })
}
/// Uses the entry in the menus of the program that has these keys.
fn shortcut(hwnd: isize, codes: &[u16]) -> bool {
    let Some((sign, held)) = codes.split_last() else { return false };
    let Some(sign) = keys::sign(*sign) else { return false };
    // Shift, option and control are counted, and that cmd is not there
    let kind = held.iter().fold(8, |n, c| match *c { keys::SHIFT => n | 1, keys::OPTION => n | 2, keys::CONTROL => n | 4, keys::COMMAND => n & !8, _ => n });
    if kind & 8 != 0 { return false }
    controls::menus(win::pid(hwnd) as i32).into_iter().find(|(_, n)| one_line(&n.part.text("AXMenuItemCmdChar")).eq_ignore_ascii_case(&sign.to_string()) && n.part.number("AXMenuItemCmdModifiers").unwrap_or(0.0) as i32 == kind)
        .and_then(|(_, n)| screen::press(&n.part)).is_some_and(|d| d.is_ok())
}

// --- programs --------------------------------------------------------------------------------

/// A program that was started.
pub struct Started(objc2::rc::Retained<NSRunningApplication>);
impl Started {
    pub fn ended(&mut self) -> bool { self.0.isTerminated() }
}
/// Starts one with this file, hidden and behind everything. office: where LibreOffice keeps a profile of its own, or it would join the one that the user has open.
pub fn starts(exe: &str, _args: &str, office: Option<&str>, file: &str) -> std::io::Result<Started> {
    let no = |why: String| std::io::Error::other(why);
    let app = win::bundle(Path::new(exe)).ok_or_else(|| no("it is not an app".into()))?;
    let own = NSBundle::bundleWithPath(&NSString::from_str(&app.to_string_lossy()));
    let id = own.as_ref().and_then(|b| b.bundleIdentifier());
    // an app of a Mac goes on without any window, and what is opened would go to that one
    if office.is_none() && NSWorkspace::sharedWorkspace().runningApplications().iter().any(|a| a.bundleIdentifier().is_some() && a.bundleIdentifier() == id && !apart::is_ours(a.processIdentifier())) {
        return Err(no("the user has it running, and on a Mac an app runs only once. Do it without: use the file tools, a website or another program".into()));
    }
    let mut more: Vec<String> = vec![];
    if let Some(scratch) = office { more.extend([format!("-env:UserInstallation=file://{}/office", crate::text::quote(scratch)), "--norestore".into(), "--nologo".into(), "--nofirststartwizard".into()]) }
    // the windows from the last time belong to the user. Only what is made with the tools of Apple understands this
    let apple = |b: &NSBundle| ["NSMainNibFile", "NSMainStoryboardFile"].iter().any(|k| b.objectForInfoDictionaryKey(&NSString::from_str(k)).is_some()) || id.as_ref().is_some_and(|i| i.to_string().starts_with("com.apple."));
    if own.as_deref().is_some_and(apple) { more.extend(["-ApplePersistenceIgnoreState".into(), "YES".into()]) }
    let files: Vec<_> = if file.is_empty() { vec![] } else { vec![NSURL::fileURLWithPath(&NSString::from_str(file))] };
    let at = NSURL::fileURLWithPath(&NSString::from_str(&app.to_string_lossy()));
    let started = hands::open(&files, Some(&at), true, true, Some(&more)).map_err(|e| no(e.to_string()))?.ok_or_else(|| no("macOS did not start it in time".into()))?;
    let pid = started.processIdentifier();
    apart::ours(pid);
    // some programs show themselves as they come up, however they were started
    std::thread::spawn(move || { let (app, begun) = (Part::app(pid).waits(1.0), Instant::now()); while begun.elapsed() < Duration::from_secs(15) { if app.ask("AXHidden").is_ok_and(|h| !ax::yes(&h)) { let _ = app.switch("AXHidden", true); } std::thread::sleep(Duration::from_millis(30)) } });
    // it ends with the job, also when that is ended by force. The number of a program can belong to another one later, so the time it began is looked at too
    let _ = Command::new("/bin/sh").args(["-c", "b=$(ps -o lstart= -p $2); while kill -0 $1 2>/dev/null; do sleep 1; done; [ \"$b\" = \"$(ps -o lstart= -p $2)\" ] && kill $2 && sleep 4 && [ \"$b\" = \"$(ps -o lstart= -p $2)\" ] && kill -9 $2", "sh"])
        .args([std::process::id().to_string(), pid.to_string()]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).process_group(0).spawn();
    Ok(Started(started))
}
/// An app that is hidden draws when it is asked for a picture.
pub fn repaint(_hwnd: isize) {}
/// The window a dialog belongs to.
pub fn owner(hwnd: isize) -> Option<isize> { Some(beside::root(hwnd)).filter(|w| *w != hwnd) }
pub fn alive(hwnd: isize) -> bool { beside::alive(hwnd) }
/// A menu or an opened list has a small window of its own.
pub fn is_menu(hwnd: isize) -> bool { windows::one(hwnd).is_some_and(|w| w.layer > 0) }
/// Whether Enter presses the main button of this window.
pub fn main_button(hwnd: isize) -> bool {
    ax::window(hwnd).is_some_and(|w| { let w = w.waits(0.5); w.part("AXDefaultButton").is_some() || w.parts("AXSheets").iter().any(|s| s.part("AXDefaultButton").is_some()) })
}
