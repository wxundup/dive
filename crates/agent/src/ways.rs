//! Finding the way in a program nobody has described. A page costs a model a second or two each time it has to look, and most of these looks only open one page after the other.
//!
//! `seek` goes through them here: it opens what the model names, reads the names there and stops where one fits. What lies behind a control is remembered, so the next time all of it is planned at once.
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use dive_models::nemotron;
use dive_types::{Element, Value, View, json, py};
use parking_lot::Mutex;

use crate::patterns::*;
use crate::pure::*;
use crate::Agent;
use crate::py::*;

/// programs, controls of one program, and names behind one control that are remembered
const APPS: usize = 40;
const DOORS: usize = 40;
const NAMES: usize = 24;
/// controls that one seek opens at most
const MOST: usize = 10;
/// characters of what is known that a message may carry
const TOLD: usize = 1600;
/// what a door is called when it is one of many: whose name it is, is nobody's business, and the next one has the same behind it
pub const ENTRY: &str = "an entry of the list";
const ROWS: [&str; 6] = ["listitem", "item", "cell", "row", "option", "treeitem"];
/// what is worth remembering. Texts, rows and cells are what somebody keeps in there, not how the program is made
const PARTS: [&str; 11] = ["tab", "button", "menuitem", "checkbox", "radio", "switch", "combobox", "edit", "number", "slider", "splitbutton"];

type Doors = Vec<(String, Vec<String>)>;
/// What lies behind the controls of the programs Dive has been in: data/ways.json, on this PC only.
pub struct Ways(PathBuf, Mutex<Option<BTreeMap<String, (f64, Doors)>>>);

fn worth(e: &Element) -> bool {
    let name = e.name.trim();
    PARTS.contains(&e.role.as_str()) && (2..=40).contains(&name.chars().count()) && !name.contains('@') && name.chars().filter(char::is_ascii_digit).count() < 3
}
fn called(e: &Element) -> String { format!("{} ({})", e.name.trim(), e.role) }
fn bare(called: &str) -> &str { called.rsplit_once(" (").map_or(called, |c| c.0) }

/// Which program this is: a page by its address, or by its name where a window shows none.
pub fn program(view: &View, process: &str) -> String {
    if !view.browser { return process.to_lowercase() }
    let host = view.elements.iter().filter(|e| e.role == "edit" && pat!(r"(?i)^address\b|^search or enter|^(?:smart )?search field").is_match(&e.name)).find_map(|e| {
        let at = e.state.split_once("value=")?.1.trim_matches(['\'', '"']).trim_start_matches("https://").trim_start_matches("http://").trim_start_matches("www.");
        Some(at.split(['/', ' ', '?', '\'']).next()?.to_lowercase()).filter(|h| h.contains('.') && !h.starts_with("127.0.0.1")) // on this PC itself, many programs share one address
    });
    host.unwrap_or_else(|| {
        let title = view.title.rsplit_once(" - ").map_or(view.title.as_str(), |t| t.0); // without the name of the browser
        title.rsplit([" - ", " | ", " · "].iter().find(|s| title.contains(**s)).copied().unwrap_or(" - ")).next().unwrap_or(title).trim().to_lowercase()
    })
}
/// What is there now and was not before.
pub fn fresh<'a>(before: &View, now: &'a View) -> Vec<&'a Element> {
    let had: std::collections::HashSet<(&str, &str)> = before.elements.iter().map(|e| (e.role.as_str(), e.name.trim())).collect();
    now.elements.iter().filter(|e| !e.name.trim().is_empty() && !had.contains(&(e.role.as_str(), e.name.trim()))).collect()
}

impl Ways {
    pub fn new(folder: &Path) -> Self { Self(folder.join("data").join("ways.json"), Mutex::new(None)) }
    fn with<T>(&self, f: impl FnOnce(&mut BTreeMap<String, (f64, Doors)>) -> T) -> T {
        let mut all = self.1.lock();
        f(all.get_or_insert_with(|| std::fs::read(&self.0).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()))
    }
    /// This control led from the one view to the other.
    pub fn learn(&self, program: &str, door: &Element, before: &View, now: &View, at: f64) {
        if program.is_empty() || before.hwnd != now.hwnd || !worth(door) && !ROWS.contains(&door.role.as_str()) { return }
        let asks = |v: &View| v.elements.iter().any(|e| e.role == "dialog");
        if asks(before) && !asks(now) { return } // that closed a dialog, and what lay behind it is no news
        let mut names: Vec<String> = vec![];
        for e in fresh(before, now) { let n = called(e); if worth(e) && !names.contains(&n) { names.push(n) } }
        if names.is_empty() { return }
        let door = if worth(door) { called(door) } else { ENTRY.into() };
        let saved = self.with(|all| {
            let (used, doors) = all.entry(program.into()).or_default();
            *used = at;
            // seen while the page was still building up, it is only a part of what is known
            if doors.iter().any(|d| d.0 == door && names.iter().all(|n| d.1.contains(n))) { return None }
            // the page looks different with a holiday set, and both ways are worth knowing
            if let Some(old) = doors.iter().position(|d| d.0 == door).map(|i| doors.remove(i)) { for n in old.1 { if !names.contains(&n) { names.push(n) } } }
            names.truncate(NAMES);
            doors.push((door, names));
            let over = doors.len().saturating_sub(DOORS);
            doors.drain(..over);
            while all.len() > APPS { let Some(oldest) = all.iter().min_by(|a, b| a.1.0.total_cmp(&b.1.0)).map(|a| a.0.clone()) else { break }; all.remove(&oldest); }
            serde_json::to_vec(all).ok()
        });
        if let Some(saved) = saved {
            if let Some(d) = self.0.parent() { let _ = std::fs::create_dir_all(d); }
            let _ = std::fs::write(&self.0, saved); // only a help: without it, it looks again
        }
    }
    /// What is known to lie behind the controls of this view and is not to be seen now. What shares a word with the command comes first. "" when nothing is.
    pub fn known(&self, program: &str, view: &View, command: &str) -> String {
        let doors = self.with(|all| all.get(program).map(|a| a.1.clone())).unwrap_or_default();
        if doors.is_empty() { return String::new() }
        let here: Vec<String> = view.elements.iter().map(called).collect();
        let rows = view.elements.iter().any(|e| ROWS.contains(&e.role.as_str()));
        // a control on a page that is known itself can be reached as well
        let (mut open, mut left): (Doors, Doors) = (vec![], doors);
        loop {
            let (now, later): (Doors, Doors) = left.into_iter().partition(|d| here.contains(&d.0) || d.0 == ENTRY && (rows || !open.is_empty()) || open.iter().any(|o| o.1.contains(&d.0)));
            left = later;
            if now.is_empty() { break }
            open.extend(now);
        }
        for d in &mut open { d.1.retain(|n| !here.contains(n)) }
        open.retain(|d| !d.1.is_empty());
        let said: Vec<String> = nemotron::plain(command).split(' ').filter(|w| w.len() > 3).map(|w| w.trim_end_matches('s').to_string()).collect();
        open.sort_by_key(|d| !said.iter().any(|w| nemotron::plain(&format!("{} {}", d.0, d.1.join(" "))).contains(w.as_str())));
        let mut out = String::new();
        for (door, names) in open {
            let line = format!("\nBehind {}: {}", if door == ENTRY { ENTRY.into() } else { py::repr(bare(&door)) }, names.join(", "));
            if out.len() + line.len() > TOLD { continue }
            out.push_str(&line);
        }
        if out.is_empty() { out } else { format!("You have been in this program before. What was behind its controls then:{out}\nSo plan the steps on those pages in this reply already, each with \"on\" and the name from here.") }
    }
}

/// Whether this name is what is sought: one of the words stands in it, in whatever ending.
pub fn fits(name: &str, wanted: &[String]) -> bool {
    let name = format!(" {}", nemotron::plain(name));
    wanted.iter().any(|w| { let w = nemotron::plain(w); let w = w.strip_suffix('s').filter(|w| w.len() > 3).unwrap_or(&w); !w.is_empty() && name.contains(&format!(" {w}")) })
}
/// Whether opening it only shows something. Whatever could do more is left to the model.
fn harmless(name: &str) -> bool {
    let name = name.trim();
    !(RISKY.is_match(name) && !NAMED.is_match(name) || MAY_COST.is_match(name) || FLIPS.is_match(name) || HANDS_IN.is_match(name) || dive_words::asked::heavy(name) || dive_words::halts::halts(name)
        || nemotron::saves().is_match(name).unwrap_or(true) || nemotron::destroys().is_match(name).unwrap_or(true) || pat!(r"(?i)\b(?:start|stop|run|play|record|print|new|add|create|call|dial|next|undo|redo|on|off|quit|exit|close|log ?out|sign ?out)\b").is_match(name))
}
/// The words of an action, given as a list or as one text.
fn words(a: &Value) -> Vec<String> {
    match a { Value::Array(all) => all.iter().filter_map(|v| v.as_str()).map(String::from).collect(), Value::String(s) => s.split([',', '|']).map(|w| w.trim().to_string()).filter(|w| !w.is_empty()).collect(), _ => vec![] }
}

impl Agent {
    /// Opens one page after the other until something with one of these names shows up. That page stays open.
    pub(crate) fn seek(&self, a: &Value) -> R {
        let wanted = words(&a["for"]);
        if wanted.is_empty() { return val("seek needs \"for\": a few words that the name of what you look for may have") }
        let view = self.view()?;
        let mut doors: Vec<Element> = vec![];
        for d in match &a["in"] { Value::Array(all) => all.clone(), Value::Null => vec![], one => vec![one.clone()] } {
            let i = match &d { Value::String(name) if name.trim().parse::<i64>().is_err() => nemotron::find(name, &view, &[]).ok(), id => view.elements.iter().position(|e| element(&view, id).is_ok_and(|x| std::ptr::eq(x, e))) };
            if let Some(i) = i { doors.push(view.elements[i].clone()) }
        }
        if doors.is_empty() { doors = view.elements.iter().filter(|e| ["tab", "menuitem"].contains(&e.role.as_str()) && !e.state.contains("selected")).cloned().collect() }
        let is_door = |e: &Element| doors.iter().any(|d| d.role == e.role && d.name == e.name);
        let here = |v: &View, all: &[&Element]| {
            let mut found: Vec<&Element> = all.iter().filter(|e| fits(&e.name, &wanted) && !is_door(e)).copied().collect();
            found.sort_by_key(|e| e.role == "text"); // what can be used comes before what can only be read
            found.first().map(|e| { let i = v.elements.iter().position(|x| std::ptr::eq(x, *e)).unwrap_or(0); format!("{i} {} {}", e.role, py::repr(e.name.trim())) })
        };
        if let Some(there) = here(&view, &view.elements.iter().filter(|e| e.role != "text").collect::<Vec<_>>()) {
            self.st(|s| s.sought = Some(format!("What you sought was on this page already: {there}.")));
            return Ok(());
        }
        let (mut passed, mut left) = (vec![], vec![]);
        for door in doors.iter().filter(|d| !d.name.trim().is_empty()).take(MOST) {
            let name = door.name.trim();
            if !harmless(name) { left.push(py::repr(name)); continue }
            self.hands.check()?;
            let before = self.look();
            let Some(id) = before.elements.iter().position(|e| e.role == door.role && e.name == door.name) else { continue };
            self.act(&mut json!({"a": "click", "id": id}), 1)?;
            self.settle()?;
            let now = self.look();
            self.ways.learn(&program(&now, &self.eyes.process(now.hwnd)), door, &before, &now, self.now());
            let new = fresh(&before, &now);
            if let Some(there) = here(&now, &new) {
                self.st(|s| s.sought = Some(format!("What you sought is behind {}, which is open now: {there}.{}", py::repr(name), on_the_way(&passed))));
                return Ok(());
            }
            if new.iter().any(|e| e.role == "dialog") { return val(format!("{} opened a question or a window of its own. Look at it", py::repr(name))) }
            passed.push(format!("{}: {}", py::repr(name), new.iter().filter(|e| e.role != "text").take(12).map(|e| e.name.trim()).collect::<Vec<_>>().join(", ")));
            if !new.is_empty() && new.iter().all(|e| e.role == "menuitem") { self.hands.keys("escape")?; }
        }
        let skipped = if left.is_empty() { String::new() } else { format!(". Not opened, because it may do more than show something: {}", left.join(", ")) };
        Err(E::Val(format!("nothing with a name like {} came up{}{skipped}. It may have another name, or be behind an entry of a list, a button or a right click", wanted.join(" or "), on_the_way(&passed))))
    }
    /// Remembers what the last click has opened, now that it is on the screen.
    pub(crate) fn finds_way(&self, struck: Option<(Arc<View>, Option<(f64, f64)>)>, now: &View) {
        let Some((before, Some(at))) = struck.filter(|_| self.st(|s| s.first)) else { return };
        if let Some(door) = crate::act::target(&before, at) { self.ways.learn(&program(now, &self.eyes.process(now.hwnd)), door, &before, now, self.now()) }
    }
}
fn on_the_way(passed: &[String]) -> String {
    if passed.is_empty() { String::new() } else { format!(". On the way, by the control that opens it: {}", passed.join("; ")) }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn view(title: &str, all: &[(&str, &str)]) -> View {
        View { title: title.into(), hwnd: 5, elements: all.iter().enumerate().map(|(i, (role, name))| Element::new(role, name, (0, 30 * i as i32, 100, 30 * i as i32 + 20), "")).collect(), ..Default::default() }
    }
    fn folder(name: &str) -> PathBuf {
        let f = std::env::temp_dir().join(format!("dive_ways_{name}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&f);
        f
    }

    #[test]
    fn the_second_time_it_knows_what_is_behind_a_page_and_behind_that() {
        let f = folder("known");
        let ways = Ways::new(&f);
        let start = view("Vet", &[("button", "Patients"), ("button", "Diary")]);
        let list = view("Vet", &[("button", "Patients"), ("button", "Diary"), ("edit", "Search"), ("listitem", "Rexi, owner Dunmore 0412 55 91")]);
        let card = view("Vet", &[("button", "Patients"), ("button", "Diary"), ("tab", "Reminders"), ("text", "Rexi was ill")]);
        let page = view("Vet", &[("button", "Patients"), ("button", "Diary"), ("tab", "Reminders"), ("checkbox", "Text messages")]);
        ways.learn("vet", &start.elements[0], &start, &list, 1.0);
        ways.learn("vet", &list.elements[3], &list, &card, 2.0);
        ways.learn("vet", &card.elements[2], &card, &page, 3.0);
        for ways in [&ways, &Ways::new(&f)] { // also after Dive has been started anew
            let known = ways.known("vet", &start, "stop the texts to the Dunmores");
            assert!(known.contains("Behind 'Patients': Search (edit)") && known.contains("Behind an entry of the list: Reminders (tab)") && known.contains("Behind 'Reminders': Text messages (checkbox)"), "{known}");
            assert_eq!(ways.known("other", &start, "x"), "");
        }
        // the same page in another state adds to what is known
        let other = view("Vet", &[("button", "Patients"), ("button", "Diary"), ("button", "New patient")]);
        ways.learn("vet", &start.elements[0], &start, &other, 3.5);
        let known = ways.known("vet", &start, "");
        assert!(known.contains("New patient (button), Search (edit)"), "{known}");
        // what comes back when a dialog closes lies behind nothing
        let asked = view("Vet", &[("dialog", "Order"), ("button", "Cancel")]);
        ways.learn("vet", &asked.elements[1], &asked, &start, 4.0);
        assert!(!ways.known("vet", &asked, "").contains("Behind 'Cancel'"));
        // nothing of what they keep in there
        let file = std::fs::read_to_string(f.join("data").join("ways.json")).unwrap();
        assert!(!file.contains("Rexi") && !file.contains("0412"), "{file}");
        let _ = std::fs::remove_dir_all(&f);
    }
    #[test]
    fn what_is_on_the_screen_is_not_told_again() {
        let f = folder("shown");
        let ways = Ways::new(&f);
        let (a, b) = (view("Vet", &[("tab", "Notes")]), view("Vet", &[("tab", "Notes"), ("button", "Attach file")]));
        ways.learn("vet", &a.elements[0], &a, &b, 1.0);
        assert!(ways.known("vet", &a, "").contains("Attach file"));
        assert_eq!(ways.known("vet", &b, ""), "");
        let _ = std::fs::remove_dir_all(&f);
    }
    #[test]
    fn a_page_is_known_by_its_address_and_a_program_by_its_name() {
        let mut v = view("Rexi | Practice Manager - Google Chrome", &[]);
        assert_eq!(program(&v, "Vet.exe"), "vet.exe");
        v.browser = true;
        assert_eq!(program(&v, "chrome"), "practice manager");
        v.elements = vec![Element::new("edit", "Address and search bar", (0, 0, 9, 9), "value='https://www.vets.example/patients/4?x=1'")];
        assert_eq!(program(&v, "chrome"), "vets.example");
    }
    #[test]
    fn it_only_opens_what_shows_something() {
        for n in ["Reminders", "F2 Patients", "Billing", "Channel 6", "Advanced"] { assert!(harmless(n), "{n}") }
        for n in ["Delete", "Save record", "Start firing", "Send", "Discharge all and close", "Submit claim", "Pay now", "Reset", "Turn off", "Print"] { assert!(!harmless(n), "{n}") }
        assert!(fits("Text reminders", &["reminder".into()]) && fits("SMS reminder", &["texts".into(), "reminders".into()]) && !fits("Context", &["text".into()]));
    }
}
