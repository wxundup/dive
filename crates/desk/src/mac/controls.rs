//! The controls of a window for the background worker, through the accessibility of macOS.
use crate::apart;
use crate::controls::{Labels, Said, no};
use crate::os::ax::{self, Fail, Node, Part};
use crate::os::beside;
use crate::os::screen::{Open, Reader, Shown, Told, listed, pressed, secret, slide, whole};
use crate::text::{one_line, quoted, strip};
use crate::win;
use dive_mac::windows;
use dive_types::{Area, Fault, Re, Result, py};
use objc2_app_kit::{NSApplicationActivationPolicy, NSWorkspace};
use parking_lot::Mutex;
use std::sync::LazyLock;
use std::time::{Duration, Instant};

/// Password stores, and the windows in which macOS itself asks for a yes or a password. The privacy settings are where programs get their rights.
pub static CLOSED: LazyLock<Re> = LazyLock::new(|| Re::new(concat!(r"(?i)\b(?:keepass\w*|macpass|strongbox|1password|bitwarden|lastpass|dashlane|enpass|nordpass|proton ?pass|roboform|keeper|authy|authenticator|password manager|passwords|keychain access|keychain circle notification|",
    r"securityagent|authorizationhost|loginwindow|coreauth[a-z]*|localauthentication\w*|usernotificationcenter|coreservicesuiagent|universalaccessauthwarn|ssmenuagent|",
    r"privacy & security|datenschutz & sicherheit|confidentialité et sécurité|privacidad y seguridad|privacy e sicurezza|privacidade e segurança|privacy en beveiliging|prywatność i ochrona|integritet och säkerhet)\b")).expect("pattern"));
/// What is said when an app does not answer.
pub const SILENT: &str = "The window did not answer. It may be busy or closed, or macOS does not let Dive use other apps yet: that is allowed in System Settings, Privacy & Security, Accessibility";
/// Seconds an app has for one answer, and how many controls of a window are looked at.
const ANSWERS: f32 = 4.0;
const MOST: usize = 12_000;

/// The windows that can be seen, front first, without what macOS itself shows.
pub fn shown() -> Vec<isize> {
    if apart::here() { return apart::shown().into_iter().filter(|w| windows::one(*w).is_some_and(|w| w.layer == 0)).collect() }
    windows::shown().into_iter().filter(|w| w.layer == 0 && w.alpha > 0.0 && w.area.2 - w.area.0 > 60 && w.area.3 - w.area.1 > 40 && !beside::is_system(w.pid as u32)).map(|w| w.id).collect()
}

pub struct Control {
    pub label: String,
    pub role: &'static str,
    node: Node,
}
impl Control {
    pub(crate) fn told(&self) -> Told<'_> { Told(&self.node) }
    pub fn enabled(&self) -> std::result::Result<bool, Fail> {
        match self.node.part.ask("AXEnabled") { Ok(v) => Ok(ax::yes(&v)), Err(e @ (Fail::GONE | Fail::LATE)) => Err(e), Err(_) => Ok(true) }
    }
    /// All the text in it, up to so many characters.
    pub fn text(&self, most: usize) -> Option<String> { whole(&self.node.part).ok().map(|t| py::head(&t, most).to_string()) }
}
/// The kinds of controls the worker knows, by the names the rules are written with.
fn kind(role: &'static str) -> Option<&'static str> {
    Some(match role { "number" => "spinner", "column" => "button", "dialog" => return None, r => r })
}
/// What Dive calls it, short enough for a label.
fn short(name: &str) -> String { py::head(&one_line(name).replace('"', "'"), 80).to_string() }

/// The menus of an app as their names stand in them: "File > Save As…". They do not have to be open for that, and only what can be used now is listed.
/// What is in the Apple menu and in Services works other programs, so it is left out.
pub(crate) fn menus(pid: i32) -> Vec<(String, Node)> {
    let Some(bar) = Part::app(pid).waits(1.0).part("AXMenuBar") else { return vec![] };
    let all = ax::tree(&bar, 1.0, 3000, 5, &|n| n.role != "AXMenuItem" || n.text(ax::TITLE) != "Services");
    let (mut out, mut path, mut first) = (vec![], Vec::<(usize, String)>::new(), None);
    let holds: Vec<bool> = all.iter().enumerate().map(|(i, n)| all.get(i + 1).is_some_and(|k| k.deep > n.deep)).collect();
    for (n, holds) in all.into_iter().zip(holds) {
        if !matches!(n.role.as_str(), "AXMenuBarItem" | "AXMenuItem") { continue }
        path.retain(|p| p.0 < n.deep);
        if n.role == "AXMenuBarItem" && first.is_none() { first = Some(n.deep); path.push((n.deep, String::new())); continue } // the apple
        let name = one_line(&n.text(ax::TITLE));
        if name.is_empty() || path.iter().any(|p| p.1.is_empty()) || n.get(ax::ENABLED).is_some_and(|v| !ax::yes(v)) { continue }
        if holds { path.push((n.deep, name)); continue }
        if n.role == "AXMenuItem" { out.push((path.iter().map(|p| p.1.as_str()).chain([name.as_str()]).collect::<Vec<_>>().join(" > "), n)) }
    }
    out
}
/// What stands in the menu bar on the right, from every program that has something there, and the name of that program.
pub(crate) fn extras() -> Vec<(Node, String)> {
    // sixty programs run, eight of them have something there, and all of them take most of a second to say so
    static OWNERS: Mutex<Option<(Instant, Vec<i32>)>> = Mutex::new(None);
    fn items(pids: &[i32], seconds: f32) -> Vec<(i32, Vec<Node>)> {
        let found = Mutex::new(vec![]);
        std::thread::scope(|s| for some in pids.chunks(pids.len().div_ceil(24).max(1)) {
            let found = &found;
            s.spawn(move || for pid in some {
                let Some(bar) = Part::app(*pid).waits(seconds).part("AXExtrasMenuBar") else { continue };
                // macOS has its own in one more box each
                let all: Vec<Node> = ax::tree(&bar, seconds, 80, 3, &|n| n.role != "AXMenuBarItem").into_iter().filter(|n| n.role == "AXMenuBarItem").collect();
                found.lock().push((*pid, all));
            });
        });
        let mut found = found.into_inner();
        found.sort_by_key(|f| f.0);
        found
    }
    let all = || -> Vec<i32> { NSWorkspace::sharedWorkspace().runningApplications().iter().filter(|a| a.activationPolicy() != NSApplicationActivationPolicy::Prohibited).map(|a| a.processIdentifier()).filter(|p| *p > 0 && *p != std::process::id() as i32).collect() };
    let known = OWNERS.lock().clone();
    let found = match known {
        Some((at, pids)) => {
            if at.elapsed() > Duration::from_secs(10) {
                if let Some(o) = &mut *OWNERS.lock() { o.0 = Instant::now() }
                std::thread::spawn(move || { let now = items(&all(), 0.3).into_iter().map(|f| f.0).collect(); *OWNERS.lock() = Some((Instant::now(), now)); });
            }
            items(&pids, 0.3)
        }
        None => { let found = items(&all(), 0.15); *OWNERS.lock() = Some((Instant::now(), found.iter().map(|f| f.0).collect())); found }
    };
    found.into_iter().flat_map(|(pid, all)| { let app = win::app(pid as u32).and_then(|a| a.localizedName()).map(|n| n.to_string()).unwrap_or_default(); all.into_iter().map(move |n| (n, app.clone())) }).collect()
}
/// Works what stands in the menu bar on the right, such as the Control Centre, by the name macOS has for it.
pub fn press_extra(id: &str) -> Result {
    match extras().iter().find(|e| e.0.text(ax::CALLED) == id).and_then(|e| pressed(&e.0.part)) { Some(Ok(()) | Err(Fail::LATE)) => Ok(()), _ => dive_types::failed("this is not in the menu bar") }
}

/// Reads and works the controls of windows. Nothing of this moves the focus.
pub struct Controls;
impl Controls {
    pub fn new() -> std::result::Result<Self, Fail> { Ok(Self) }
    /// Everything in the window, in its order, and after that the menus of its app.
    pub fn all(&self, hwnd: isize) -> std::result::Result<Vec<Control>, Fail> {
        let w = windows::one(hwnd).ok_or(Fail::GONE)?;
        let (mut out, mut labels) = (vec![], Labels::default());
        let mut add = |role: &'static str, name: &str, node: Node| if let Some(label) = labels.label(role, name) { out.push(Control { label, role, node }) };
        let Some(top) = ax::window(hwnd) else { // an open menu is a window for macOS, but none for its app
            let menu = crate::os::screen::menu_at(w.pid, w.area).ok_or(Fail::NOTHING)?;
            for n in ax::tree(&menu, ANSWERS, 1000, 1, &|n| n.deep == 0).into_iter().filter(|n| n.role == "AXMenuItem") { add("menuitem", &n.text(ax::TITLE), n) }
            return Ok(out);
        };
        if beside::draws_itself(hwnd) { ax::wake(w.pid) }
        let all = ax::tree(&top, ANSWERS, MOST, 70, &|n| !matches!(n.role.as_str(), "AXScrollBar" | "AXSplitter" | "AXRuler" | "AXStaticText"));
        if all.is_empty() { return Err(Fail::LATE) }
        let mut shown = listed(&all).into_iter().peekable();
        for (i, n) in all.into_iter().enumerate() {
            match shown.next_if(|s| s.i == i) {
                Some(Shown { role, name, .. }) => if let Some(role) = kind(role) { add(role, &name, n) },
                None => {
                    let role = match n.role.as_str() { "AXList" | "AXTable" | "AXOutline" | "AXBrowser" => "list", "AXTabGroup" => "tabs", _ => continue };
                    let name = [ax::TITLE, ax::ABOUT].iter().map(|w| n.text(*w)).find(|t| !t.trim().is_empty()).unwrap_or_default();
                    add(role, &name, n);
                }
            }
        }
        for (name, n) in menus(w.pid) { add("menuitem", &name, n) }
        Ok(out)
    }

    /// Where a control is on the screen. It is brought into view first.
    pub(crate) fn area(&self, hwnd: isize, label: &str) -> Said<Area> {
        let c = self.find(hwnd, label)?;
        if c.node.part.actions().iter().any(|a| a == "AXScrollToVisible") && c.node.part.act("AXScrollToVisible").is_ok() { std::thread::sleep(Duration::from_millis(80)) }
        match c.node.part.area() { Some(r) if r.2 > r.0 && r.3 > r.1 => Ok(r), _ => no(format!("{label} is not to be seen now")) }
    }
    fn named(&self, part: &Part) -> Option<(&'static str, String)> {
        let first = listed(&ax::tree(part, 0.5, 40, 4, &|_| true)).into_iter().next().filter(|s| s.i == 0)?;
        Some((kind(first.role)?, short(&first.name)))
    }
    /// The control at a place that does something and has a name.
    pub(crate) fn at(&self, x: i32, y: i32) -> Option<(&'static str, String)> {
        let mut e = Reader.part(Some((x, y)), &if apart::here() { apart::shown() } else { vec![] }).ok()?;
        for _ in 0..3 {
            if let Some(n) = self.named(&e).filter(|n| matches!(n.0, "button" | "link" | "menuitem" | "checkbox" | "radio" | "splitbutton") && !n.1.is_empty()) { return Some(n) }
            e = e.up()?;
        }
        None
    }
    /// What has the keyboard.
    pub(crate) fn focused(&self) -> Option<(&'static str, String)> { self.named(&Reader.part(None, &[]).ok()?) }
    pub(crate) fn secret_here(&self) -> bool { Reader.part(None, &[]).is_ok_and(|p| secret(&p)) }

    pub fn press_in(&self, hwnd: isize, name: &str, control: &str) -> Said {
        let Control { role, node, .. } = self.find(hwnd, control)?;
        let mut e = node.part.waits(ANSWERS);
        if apart::here() && matches!(role, "edit" | "document") { // to click a field is to write in it next
            let _ = e.switch("AXFocused", true);
            crate::os::bench::worked_in(hwnd, &e);
            return Ok(format!("The cursor is in {control} of {name}"));
        }
        if role == "combobox" { return no(format!("{control} opens a list. Use choose with the entry instead")) }
        if role == "menuitem" && let Some(w) = ax::window(hwnd) && !w.yes("AXMain") { // a menu is for the main window of its app, and that has to be this one
            let _ = w.switch("AXMain", true);
            std::thread::sleep(Duration::from_millis(60));
            // while an app is hidden it has no main window at all
            let other = Part::app(w.pid()).part("AXMainWindow").map(|m| m.window()).is_some_and(|m| m != 0 && beside::root(m) != beside::root(hwnd));
            if other { return no("Another window of this app is in the way of its menus. Use the buttons in the window, or tell the user what is left to do") }
        }
        for _ in 0..if role == "cell" { 2 } else { 1 } { // a cell is chosen with its row
            match crate::os::bench::unless_stuck(hwnd, || pressed(&e)).map_err(crate::controls::No::Say)? {
                Some(Ok(())) => return Ok(format!("Pressed {control} in {name}. Read the window to see what changed")),
                // it took too long, which a button that opens a dialog does. It may well have worked
                Some(Err(Fail::LATE)) => return Ok(format!("Pressed {control} in {name}, but the app has not answered yet. Look at the windows to see what happened. Do not press it again before that")),
                Some(Err(why)) => return Err(why.into()),
                None => match e.up() { Some(up) => e = up, None => break },
            }
        }
        no(format!("{control} cannot be pressed without the mouse. Tell the user what is left to do"))
    }
    pub fn fill_in(&self, hwnd: isize, name: &str, control: &str, text: &str, replace: bool) -> Said {
        let Control { role, node, .. } = self.find(hwnd, control)?;
        let e = node.part.waits(ANSWERS);
        if secret(&e) { return no("Passwords are never filled in. The user has to do that part") }
        if matches!(role, "slider" | "spinner") {
            if crate::text::float(text).is_none() { return no(format!("could not convert string to float: {}", quoted(text))) }
            return match slide(&e, text) { Ok(now) => Ok(format!("{control} is now {now}")), Err(why) => no(why.to_string()) };
        }
        if !e.can_set("AXValue") || !matches!(role, "edit" | "combobox" | "text" | "cell" | "document") { return no(format!("{control} takes no text without the keyboard. Tell the user what is left to do")) }
        let was = e.text("AXValue");
        if !strip(&was).is_empty() && !replace { return no(format!("There is text in it already: {}. To write over it, call fill again with replace true", quoted(py::head(&was, 200)))) }
        e.write("AXValue", text)?;
        let bare = |s: &str| strip(&s.replace('\r', "")).to_string();
        let (begun, mut now) = (Instant::now(), e.text("AXValue"));
        while bare(&now) != bare(text) && begun.elapsed() < Duration::from_millis(400) { std::thread::sleep(Duration::from_millis(20)); now = e.text("AXValue") } // a page takes it a moment later
        if apart::here() { crate::os::bench::worked_in(hwnd, &e) }
        Ok(if bare(&now) == bare(text) { format!("{control} in {name} now has the text") } else { format!("The app changed the text. {control} now has: {}", quoted(py::head(&now, 400))) })
    }
    pub fn choose_in(&self, hwnd: isize, name: &str, control: &str, option: &str) -> Said {
        let Control { role, node, .. } = self.find(hwnd, control)?;
        let want = one_line(option).to_lowercase();
        let has_none = |all: Vec<String>| no(format!("{control} has no {}. It has: {}", quoted(option), all.iter().take(40).map(|i| quoted(i)).collect::<Vec<_>>().join(", ")));
        let e = node.part.clone().waits(ANSWERS);
        if role != "combobox" { // its entries lie in it
            let all = ax::tree(&e, ANSWERS, MOST, 12, &|_| true);
            let entries: Vec<(String, usize)> = listed(&all).into_iter().filter(|s| s.i > 0 && matches!(s.role, "item" | "treeitem" | "cell" | "tab" | "radio" | "text" | "menuitem")).map(|s| (one_line(&s.name), s.i)).filter(|s| !s.0.is_empty()).collect();
            let Some((_, i)) = entries.iter().find(|s| s.0.to_lowercase() == want) else { return has_none(entries.into_iter().map(|e| e.0).collect()) };
            let mut hit = all[*i].part.clone();
            for _ in 0..3 {
                if let Some(done) = pressed(&hit) { return match done { Ok(()) | Err(Fail::LATE) => Ok(format!("Chose {option} in {control} of {name}")), Err(why) => Err(why.into()) } }
                match hit.up() { Some(up) if up != e => hit = up, _ => break }
            }
            return no(format!("{control} cannot be used without the mouse. Tell the user what is left to do"));
        }
        let shows = || one_line(&crate::screen::Told::value(&Told(&ax::one(e.clone(), 0)?)).to_string()).into();
        if e.can_set("AXValue") && e.role() == "AXComboBox" { e.write("AXValue", option)? } else {
            let list = Open::list(&e);
            let Some(i) = list.items.iter().position(|i| i.0.to_lowercase() == want) else { return has_none(list.items.iter().map(|i| i.0.clone()).collect()) };
            list.pick(i)?;
        }
        let (begun, mut now): (_, Option<String>) = (Instant::now(), shows());
        while now.as_ref().is_some_and(|n| n.to_lowercase() != want) && begun.elapsed() < Duration::from_millis(400) { std::thread::sleep(Duration::from_millis(20)); now = shows() }
        match now { Some(now) if !now.is_empty() && now.to_lowercase() != want => no(format!("The app did not take it. {control} shows {}", quoted(&now))), _ => Ok(format!("Chose {option} in {control} of {name}")) }
    }
}
impl From<Fault> for crate::controls::No {
    fn from(e: Fault) -> Self { crate::controls::No::Say(e.to_string()) }
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_holds_secrets_stays_closed() {
        for (title, program) in [("Vault", "1password"), ("All items", "keychain access"), ("Passwords", "passwords"), ("", "securityagent"), ("Privacy & Security", "system settings"), ("Datenschutz & Sicherheit", "system settings"), ("Alert", "usernotificationcenter")] { assert!(CLOSED.is_match(&format!("{title} {program}")).unwrap(), "{title} {program}") }
        for (title, program) in [("Displays", "system settings"), ("Security report.pdf", "preview"), ("Inbox", "mail")] { assert!(!CLOSED.is_match(&format!("{title} {program}")).unwrap(), "{title} {program}") }
    }
}
