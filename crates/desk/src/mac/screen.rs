//! The screens, windows and controls of macOS, and pictures of them.
use crate::apart;
use crate::os::ax::{self, Fail, Node, Part};
use crate::os::pictures::{self, Of};
use crate::os::beside;
use crate::win;
use crate::screen::{Listed, choice, patient, state, taken, wanted};
use crate::text::{one_line, quoted};
use dive_mac::{on_main, screens, windows};
use dive_types::{Area, Element, Fault, Picture, Result, failed};
use objc2::MainThreadMarker;
use objc2_app_kit::NSScreen;
use objc2_core_foundation::{CFArray, CFDate, CFNumber, CFType};
use parking_lot::Mutex;
use std::time::{Duration, Instant};

/// The areas of all screens, in any order.
pub fn areas() -> Vec<Area> { screens::all().into_iter().map(|s| s.area).collect() }
/// The window of the menu bar, on each screen that shows one.
const MENU_BAR: i32 = 24;
/// Menus that are open.
const MENU: i32 = 101;

/// Whether another program covers the whole screen it is on, such as a game, a film or a presentation. The menu bar goes away then.
pub fn filled() -> bool {
    let all = windows::shown();
    let front = in_front();
    let (Some(w), Some(full)) = (all.iter().find(|w| w.id == front), monitor(front)) else { return false };
    let bar = all.iter().any(|b| b.layer == MENU_BAR && b.app == "Window Server" && b.area.0 < full.2 && b.area.2 > full.0 && b.area.1 >= full.1 && b.area.1 < full.1 + 10);
    // beside the camera of a MacBook there is a strip that a full window leaves free
    !bar && w.area.0 <= full.0 && w.area.2 >= full.2 && w.area.3 >= full.3 && w.area.1 <= full.1 + 40
}
/// The whole screen a window is on: the one with most of it.
pub fn monitor(hwnd: isize) -> Option<Area> {
    let a = windows::one(hwnd)?.area;
    let shared = |s: &Area| i64::from((a.2.min(s.2) - a.0.max(s.0)).max(0)) * i64::from((a.3.min(s.3) - a.1.max(s.1)).max(0));
    let all = areas();
    let best = all.iter().copied().max_by_key(shared).filter(|s| shared(s) > 0);
    best.or_else(|| screens::at((a.0 + a.2) / 2, (a.1 + a.3) / 2).map(|s| s.area))
}
/// The part of a screen that windows may take, without the menu bar and the Dock.
pub fn work_area(screen: Area) -> Area {
    let ask = |m: MainThreadMarker| {
        let all: Vec<_> = NSScreen::screens(m).iter().map(|s| (s.frame(), s.visibleFrame())).collect();
        let tall = all.first()?.0.size.height; // AppKit counts from the bottom of the main screen
        let top = |r: objc2_core_foundation::CGRect| screens::area(objc2_core_foundation::CGRect { origin: objc2_core_foundation::CGPoint { x: r.origin.x, y: tall - r.origin.y - r.size.height }, size: r.size });
        all.into_iter().map(|(f, v)| (top(f), top(v))).find(|(f, _)| *f == screen).map(|s| s.1)
    };
    // SAFETY: only reached where nobody runs AppKit, so there is no other thread that could change the list of screens.
    on_main(ask).unwrap_or_else(|| ask(unsafe { MainThreadMarker::new_unchecked() })).unwrap_or(screen)
}
/// The outside of a window, or None when it is gone.
pub fn frame(hwnd: isize) -> Option<Area> { windows::one(hwnd).map(|w| w.area) }
/// The windows to be seen on this part of the screen, front first, and whether each hides what is behind it.
pub fn stack(mon: Area) -> Vec<crate::screen::Seen> {
    let me = std::process::id() as i32;
    windows::shown().into_iter().filter(|w| w.pid != me && w.alpha > 0.0 && w.area.0 < mon.2 && w.area.2 > mon.0 && w.area.1 < mon.3 && w.area.3 > mon.1)
        .map(|w| crate::screen::Seen { program: win::program(w.pid as u32), title: w.title, at: w.area, solid: w.layer == 0 && w.alpha >= 1.0 }).collect()
}
/// The inside of a window, without its title bar. A browser draws that itself.
pub fn inside(hwnd: isize) -> Option<Area> {
    let a = frame(hwnd)?;
    let bar = if beside::draws_itself(hwnd) { 0 } else { 28.min(a.3 - a.1) };
    Some((a.0, a.1 + bar, a.2, a.3))
}
/// Places are counted in points, so there is one for each, whatever the screen has.
pub fn screen_scale(_hwnd: isize) -> f64 { 1.0 }

/// The window they have in front: the first one of the program that has the keyboard. 0 when that has none, as the Finder with all its windows closed.
/// A sheet belongs to the window it hangs on.
pub fn in_front() -> isize {
    let pid = windows::active();
    windows::shown().iter().find(|w| w.pid == pid && w.layer == 0 && w.alpha > 0.0 && w.area.2 - w.area.0 > 1).map_or(0, |w| beside::root(w.id))
}

// --- controls -------------------------------------------------------------------------

/// How long an app may take for all that is in a window, and how many controls are looked at. Of those a page has scrolled away none are listed.
const ANSWERS: f32 = 1.5;
const MOST: usize = 12_000;

/// What Dive calls a control, by the names Windows has for them. up: what it lies in.
pub fn role(n: &Node, up: &str) -> Option<&'static str> {
    let sub = n.text(ax::SUBROLE);
    Some(match n.role.as_str() {
        _ if matches!(sub.as_str(), "AXApplicationDialog" | "AXApplicationAlertDialog") => "dialog",
        "AXSheet" | "AXPopover" | "AXDrawer" => "dialog",
        "AXButton" if sub == "AXSortButton" => "column",
        "AXCheckBox" if sub == "AXToggle" => "button",
        "AXButton" | "AXMenuButton" | "AXColorWell" | "AXDockItem" => "button",
        "AXCheckBox" => "checkbox",
        "AXRadioButton" if sub == "AXTabButton" || up == "AXTabGroup" => "tab",
        "AXRadioButton" => "radio",
        "AXPopUpButton" | "AXComboBox" => "combobox",
        "AXTextField" | "AXTextArea" | "AXDateTimeArea" | "AXDateField" | "AXTimeField" => "edit",
        "AXLink" => "link",
        "AXSlider" => "slider",
        "AXIncrementor" | "AXStepper" => "number",
        "AXMenuItem" | "AXMenuBarItem" => "menuitem",
        "AXRow" => if up == "AXOutline" || up == "AXBrowser" || sub == "AXOutlineRow" { "treeitem" } else { "item" },
        "AXCell" => "cell",
        "AXStaticText" if up == "AXList" && n.get(ax::SELECTED).is_some() => "item",
        "AXStaticText" => "text",
        "AXImage" if up == "AXList" => "item", // the files in the icon view of the Finder
        "AXWebArea" => "document",
        _ => return None,
    })
}
/// The words an app gives a control itself.
fn own_name(n: &Node, role: &str) -> String {
    match n.text(ax::SUBROLE).as_str() { "AXCloseButton" => return "Close".into(), "AXMinimizeButton" => return "Minimize".into(), "AXFullScreenButton" => return "Full screen".into(), "AXZoomButton" => return "Zoom".into(), _ => {} }
    let first = |all: &[usize]| all.iter().map(|w| n.text(*w)).find(|t| !t.trim().is_empty()).unwrap_or_default();
    match role {
        "text" => first(&[ax::VALUE, ax::TITLE, ax::ABOUT]),
        "edit" => first(&[ax::TITLE, ax::ABOUT, ax::HINT, ax::HELP]),
        "item" => first(&[ax::TITLE, ax::ABOUT, ax::VALUE, ax::HELP]),
        _ => first(&[ax::TITLE, ax::ABOUT, ax::HINT, ax::HELP]),
    }
}
/// The words that lie in a control, such as the three texts of a row.
fn words(all: &[Node], i: usize) -> String {
    let (mut out, mut long): (Vec<String>, usize) = (vec![], 0);
    for n in all[i + 1..].iter().take_while(|n| n.deep > all[i].deep).take(60) {
        let t = match n.role.as_str() { "AXStaticText" | "AXTextField" => n.text(ax::VALUE), "AXImage" | "AXButton" | "AXCheckBox" | "AXLink" => own_name(n, ""), _ => continue };
        let t = one_line(&t);
        if t.is_empty() || out.iter().any(|o| o.contains(&t)) { continue }
        long += t.len();
        out.push(t);
        if long > 300 { break }
    }
    out.join(" ")
}
/// The label that stands beside a field, for one that has no name of its own.
fn label(n: &Node) -> String {
    n.part.part("AXTitleUIElement").map(|l| { let v = l.text("AXValue"); if v.is_empty() { l.text("AXTitle") } else { v } }).unwrap_or_default()
}

/// What an app tells about one control.
pub(crate) struct Told<'a>(pub &'a Node);
impl crate::screen::Told for Told<'_> {
    fn value(&self) -> String { let v = self.0.text(ax::VALUE); if v.is_empty() && self.0.role == "AXPopUpButton" { self.0.text(ax::TITLE) } else { v } }
    fn pressed(&self) -> Option<bool> {
        if self.0.role != "AXCheckBox" { return None }
        match self.0.text(ax::VALUE).as_str() { "0" => Some(false), "1" => Some(true), _ => None }
    }
    fn selected(&self) -> bool { self.0.yes(ax::SELECTED) || self.0.role == "AXRadioButton" && self.0.yes(ax::VALUE) }
    fn focused(&self) -> bool { self.0.yes(ax::FOCUSED) }
    fn enabled(&self) -> bool { self.0.get(ax::ENABLED).is_none_or(ax::yes) }
    fn secret(&self) -> bool { self.0.text(ax::SUBROLE) == "AXSecureTextField" }
}

/// One control of a window as it is shown: which of its parts it is, its name, and more words about its state.
pub(crate) struct Shown {
    pub i: usize,
    pub role: &'static str,
    pub name: String,
    pub more: &'static str,
}
/// What there is to show of all that lies in a window, in its order. A row with one cell is one entry, one with several is its cells, and words are left out that the control around them says.
pub(crate) fn listed(all: &[Node]) -> Vec<Shown> {
    let mut out: Vec<Shown> = vec![];
    let mut above: Vec<usize> = vec![]; // the parts this one lies in
    let mut said: Vec<(usize, String)> = vec![]; // how deep a control lies that has these words
    let mut asked = 0;
    for (i, n) in all.iter().enumerate() {
        above.truncate(n.deep.min(above.len()));
        said.retain(|s| s.0 < n.deep);
        let up = above.last().map_or("", |u| all[*u].role.as_str());
        let kind = role(n, up);
        let row = above.iter().rev().find(|u| all[**u].role == "AXRow").copied();
        let web = above.iter().any(|u| all[*u].role == "AXWebArea");
        above.push(i);
        let Some(mut kind) = kind else { continue };
        let cells = |r: usize| all[r + 1..].iter().take_while(|c| c.deep > all[r].deep).filter(|c| c.deep == all[r].deep + 1 && c.role == "AXCell").count();
        let mut more = "";
        match n.role.as_str() {
            "AXRow" if cells(i) > 1 => continue,
            "AXCell" if row.is_some_and(|r| cells(r) == 1) => continue,
            // which row is chosen is told by its first cell
            "AXCell" => if let Some(r) = row && all[r].yes(ax::SELECTED) && all[r + 1..i].iter().all(|c| c.role != "AXCell") { more = "selected" },
            // the name of a file in a list is a field that can be written in, but until somebody does it is only its name
            "AXTextField" if row.is_some() && !web && !n.yes(ax::FOCUSED) => kind = "text",
            _ => {}
        }
        let mut name = one_line(&own_name(n, kind));
        if name.is_empty() {
            name = match kind {
                "button" | "link" | "tab" | "item" | "treeitem" | "cell" | "column" | "checkbox" | "radio" | "menuitem" => words(all, i),
                "text" => n.text(ax::VALUE),
                "edit" | "combobox" | "slider" | "number" if asked < 12 => { asked += 1; one_line(&label(n)) }
                _ => name,
            };
            if name.is_empty() && kind == "combobox" { name = crate::screen::Told::value(&Told(n)) } // "Arial" says what it is for
            if name.is_empty() && kind == "button" { name = n.text(ax::CALLED) }
            if kind == "button" && dive_types::re!(r"\A(?:_NS:|_SC)|\d{4}|\A[^\s]{40}").is_match(&name).unwrap_or(true) { name.clear() }
        }
        if kind == "text" && said.iter().any(|s| s.1.contains(&one_line(&name))) { continue }
        if !name.is_empty() && !matches!(kind, "text" | "edit" | "document" | "dialog") { said.push((n.deep, one_line(&name))) }
        out.push(Shown { i, role: kind, name, more });
    }
    out
}
/// What is inside of these is of no use to anybody.
fn into(n: &Node) -> bool { !matches!(n.role.as_str(), "AXScrollBar" | "AXSplitter" | "AXRuler" | "AXStaticText") }

/// Asks apps about their controls, through the accessibility of macOS.
pub struct Reader;
impl Reader {
    /// Called once in each thread that asks.
    pub fn thread() {}
    pub fn new() -> std::result::Result<Self, Fail> { Ok(Self) }

    /// behind: other windows lie over this one.
    /// most: characters of a text.
    pub fn controls(&self, hwnd: isize, on: Area, behind: bool, most: usize) -> Vec<Element> {
        let draws = beside::draws_itself(hwnd);
        if draws { ax::wake(win::pid(hwnd) as i32) }
        patient(hwnd, draws, &|| self.once(hwnd, on, behind, most))
    }
    fn once(&self, hwnd: isize, on: Area, behind: bool, most: usize) -> (Vec<Element>, bool) {
        let Some(w) = ax::window(hwnd) else { return (vec![], false) }; // no readable controls: the screenshot still works
        let all = ax::tree(&w, ANSWERS, MOST, 70, &into);
        let Some(whole) = all.first().and_then(Node::area) else { return (vec![], false) };
        let cut = |a: Area, b: Area| (a.0.max(b.0), a.1.max(b.1), a.2.min(b.2), a.3.min(b.3));
        // what has scrolled out of its frame is told with a place that is outside of it
        let mut frames: Vec<(usize, Area)> = vec![(0, cut(whole, on))];
        let mut out = Listed::new(on, most);
        for (name, at, off) in if behind { vec![] } else { bar(&w) } { if out.seen(at) { out.add("menuitem", &name, at, || if off { "disabled".into() } else { String::new() }); } }
        let mut shown = listed(&all).into_iter().peekable();
        for (i, n) in all.iter().enumerate() {
            out.rises(n.deep);
            frames.retain(|f| f.0 < n.deep || f.0 == 0 && n.deep == 0);
            let s = shown.next_if(|s| s.i == i);
            let Some(at) = n.area() else { continue };
            let frame = frames.last().map_or(on, |f| f.1);
            if matches!(n.role.as_str(), "AXScrollArea" | "AXWebArea" | "AXSheet" | "AXPopover") { frames.push((n.deep, if n.role == "AXScrollArea" || n.role == "AXWebArea" { cut(at, frame) } else { cut(at, on) })) }
            let Some(s) = s else { continue };
            // a page is taller than what shows of it, so of that and of a long text only the part in view counts
            let seen = if matches!(s.role, "document" | "edit") { cut(at, frame) } else { at };
            let (x, y) = ((seen.0 + seen.2) / 2, (seen.1 + seen.3) / 2);
            if !out.seen(seen) || x < frame.0 || x >= frame.2 || y < frame.1 || y >= frame.3 { continue }
            if s.role == "dialog" && n.deep > 0 { out.dialog(n.deep, n.role == "AXSheet" || n.yes(ax::MODAL)) }
            let more = || { let is = state(&Told(n), s.role); if s.more.is_empty() || is.contains(s.more) { is } else if is.is_empty() { s.more.into() } else { format!("{is} {}", s.more) } };
            if !out.add(s.role, &s.name, seen, more) { break }
        }
        let page = out.page();
        let mut found = out.done(behind, &|x, y| self.name_at(x, y, &[]).ok());
        let open = open_menus(&w, on, most);
        if !open.is_empty() { found.splice(0..0, open); }
        (found, page)
    }

    /// The words they selected. Most controls have none.
    pub fn selected(&self) -> std::result::Result<String, Fail> {
        let part = self.part(None, &[])?;
        if secret(&part) { return Ok(String::new()) }
        let said = part.text("AXSelectedText");
        let said = if said.is_empty() { part.ask("AXSelectedTextMarkerRange").and_then(|r| part.with("AXStringForTextMarkerRange", &r)).map(|t| ax::text(&t)).unwrap_or_default() } else { said };
        Ok(dive_types::py::head(&said, 400).into())
    }

    /// What is at a point, or with the keyboard. of: the windows to look in, front first, where others lie over them.
    pub(crate) fn part(&self, at: Option<(i32, i32)>, of: &[isize]) -> std::result::Result<Part, Fail> {
        let Some((x, y)) = at else {
            let pid = match of.first() { Some(w) => win::pid(*w) as i32, None => match apart::here() { true => win::pid(apart::front()) as i32, false => windows::active() } };
            let part = Part::app(pid).part("AXFocusedUIElement").ok_or(Fail::NOTHING)?;
            return if of.is_empty() || of.iter().any(|w| within(&part, *w)) { Ok(part) } else { Err(Fail::NOTHING) };
        };
        let on = |a: Area| a.0 <= x && x < a.2 && a.1 <= y && y < a.3;
        let me = std::process::id() as i32;
        if of.is_empty() {
            let w = windows::shown().into_iter().find(|w| w.pid != me && w.alpha > 0.0 && w.app != "Window Server" && on(w.area) && !(w.app == "Dock" && w.layer > 0 && !dock_at(x, y))).ok_or(Fail::NOTHING)?;
            return Part::app(w.pid).at(x, y);
        }
        for w in of {
            let Some(there) = windows::one(*w).filter(|w| on(w.area)) else { continue };
            // the app names what is on top there. When that is in another window of its own, this one is searched
            if let Ok(p) = Part::app(there.pid).at(x, y) && within(&p, *w) { return Ok(p) }
            let Some(top) = ax::window(*w) else { continue };
            let (mut best, mut size) = (None, i64::MAX);
            for n in ax::tree(&top, ANSWERS, MOST, 70, &into) {
                let Some(a) = n.area().filter(|a| on(*a)) else { continue };
                let area = i64::from(a.2 - a.0) * i64::from(a.3 - a.1);
                if area <= size { (best, size) = (Some(n.part), area) } // the innermost, and of two that lie on each other the later one
            }
            if let Some(p) = best { return Ok(p) }
        }
        Err(Fail::NOTHING)
    }
    /// The name of what is at a point.
    pub fn name_at(&self, x: i32, y: i32, of: &[isize]) -> std::result::Result<String, Fail> {
        let part = self.part(Some((x, y)), of)?;
        let all = ax::tree(&part, 0.2, 40, 4, &into);
        let first = all.first().ok_or(Fail::NOTHING)?;
        let name = own_name(first, role(first, "").unwrap_or(""));
        Ok(if name.is_empty() { words(&all, 0) } else { name })
    }
    /// Presses a control by asking its app for it.
    pub fn press(&self, x: i32, y: i32, of: &[isize]) -> std::result::Result<(), Fail> {
        let mut e = self.part(Some((x, y)), of)?;
        for _ in 0..4 { // the point may be on the words of a button
            if let Some(done) = press(&e) { return done }
            if e.can_set("AXFocused") { return e.switch("AXFocused", true) }
            e = e.up().ok_or(Fail::NOTHING)?;
        }
        Err(Fail::REFUSED)
    }
    /// Adds words to the field that has the keyboard.
    pub fn fill(&self, words: &str, of: &[isize]) -> std::result::Result<(), Fail> {
        let e = self.part(None, of)?;
        if secret(&e) { return Err(Fail::REFUSED) }
        if e.can_set("AXSelectedText") && e.write("AXSelectedText", words).is_ok() { return Ok(()) } // where the cursor is
        e.write("AXValue", &format!("{}{words}", e.text("AXValue")))
    }

    pub fn text_in(&self, at: Option<(i32, i32)>, of: &[isize]) -> std::result::Result<String, Fail> {
        let e = self.part(at, of)?;
        if secret(&e) { return Err(Fail::REFUSED) }
        // an app that leaves out the value of an empty field still says that it is one
        match e.ask("AXValue") { Ok(v) => Ok(ax::text(&v)), Err(_) if is_field(&e.role()) => Ok(String::new()), Err(e) => Err(e) }
    }
    pub fn takes_text(&self, x: i32, y: i32, of: &[isize]) -> std::result::Result<bool, Fail> {
        let e = self.part(Some((x, y)), of)?;
        Ok(is_field(&e.role()) || e.can_set("AXSelectedTextRange") || e.can_set("AXSelectedText"))
    }
    /// All the text in the field or document with the cursor. A page gives it for a stretch between two marks and not as a value.
    pub fn written(&self, of: &[isize]) -> std::result::Result<String, Fail> {
        Ok(dive_types::py::head(&whole(&self.part(None, of)?)?, 100_000).into())
    }
    /// Whether the cursor is in the field at this place. An error where no field can be read.
    pub fn cursor_at(&self, x: i32, y: i32, of: &[isize]) -> std::result::Result<bool, Fail> {
        let field = self.part(Some((x, y)), of)?;
        if !is_field(&field.role()) { return Err(Fail::NOTHING) }
        if field.yes("AXFocused") { return Ok(true) }
        let Ok(focus) = self.part(None, of) else { return Ok(false) };
        for (from, to) in [(&field, &focus), (&focus, &field)] {
            let mut e = from.clone();
            for _ in 0..4 {
                if e == *to { return Ok(true) }
                let Some(p) = e.up() else { break };
                if matches!(p.role().as_str(), "AXWebArea" | "AXWindow" | "AXScrollArea" | "AXSplitGroup") { break }
                e = p;
            }
        }
        Ok(false)
    }

    pub fn put_value(&self, x: i32, y: i32, value: &str, of: &[isize]) -> Result<String> {
        const NO: &str = "this control does not take a value directly";
        let no = |_| Fault::Failed(NO.into());
        let mut e = self.part(Some((x, y)), of).map_err(no)?;
        if dive_types::re!(r"\A\d{4}-\d\d-\d\d\z").is_match(value).unwrap_or(false) { // the date a field holds, whichever of its parts the point is on
            for _ in 0..5 {
                if !matches!(e.role().as_str(), "AXWebArea" | "AXWindow" | "AXIncrementor") && let Ok(held) = e.ask("AXValue") && e.can_set("AXValue") {
                    let done = if held.downcast_ref::<CFDate>().is_some() { moment(value).and_then(|m| CFDate::new(None, m)).is_some_and(|d| e.set("AXValue", &d).is_ok()) } else { e.write("AXValue", value).is_ok() };
                    std::thread::sleep(Duration::from_millis(60));
                    let now = e.text("AXValue");
                    if done && value.split('-').all(|part| now.contains(part.trim_start_matches('0'))) { return Ok(now) }
                }
                match e.up() { Some(p) => e = p, None => break }
            }
            return failed("this date field takes its parts one by one");
        }
        for _ in 0..4 { // the point may be on a part of it, such as the knob
            match e.role().as_str() {
                "AXPopUpButton" | "AXMenuButton" => return self.choose(&e, value),
                "AXComboBox" if e.can_set("AXValue") => {
                    e.write("AXValue", value).map_err(no)?;
                    return Ok(e.text("AXValue"));
                }
                "AXSlider" | "AXIncrementor" | "AXStepper" => return slide(&e, value),
                _ => {}
            }
            match e.up() { Some(p) => e = p, None => break }
        }
        failed(format!("{NO}. Drag it, or click it and use the arrow keys"))
    }
    /// Picks from a dropdown. macOS tells what is in it only while it is open, so it opens for a moment. An error names what there is to pick.
    pub(crate) fn choose(&self, list: &Part, value: &str) -> Result<String> {
        const NO: &str = "this dropdown does not tell what is in it. Click it, type the first words of the choice, then look";
        let found = Open::list(list);
        let names: Vec<&str> = found.items.iter().map(|f| f.0.as_str()).collect();
        if names.is_empty() { return failed(NO) }
        let Some(i) = choice(value, &names) else {
            return failed(format!("{} is not in this dropdown. Its choices: {}", quoted(value), names.iter().take(40).map(|n| quoted(n)).collect::<Vec<_>>().join(", ")));
        };
        found.pick(i).map_err(|_| Fault::Failed(NO.into()))
    }
}

/// A dropdown while it is open. It shuts again with this, unless something in it was chosen.
pub(crate) struct Open { menu: Option<Part>, pub items: Vec<(String, Part)>, _quiet: Option<beside::Quiet> }
impl Open {
    pub fn list(list: &Part) -> Self {
        let read = || -> Option<(Part, Vec<(String, Part)>)> {
            let menu = list.parts("AXChildren").into_iter().find(|c| c.role() == "AXMenu")?;
            let items: Vec<_> = ax::tree(&menu, 1.0, 2000, 2, &|n| n.deep == 0).into_iter().filter(|n| n.role == "AXMenuItem" && n.get(ax::ENABLED).is_none_or(ax::yes))
                .map(|n| (one_line(&own_name(&n, "menuitem")), n.part)).filter(|i| !i.0.is_empty()).collect();
            (!items.is_empty()).then_some((menu, items))
        };
        // an app that keeps the menu open while it answers only says so once somebody chose, so the question waits on a thread of its own
        let w = list.window();
        let quiet = beside::Quiet::of(w, !apart::here() && beside::root(w) != beside::root(in_front()));
        let asked = list.clone().waits(3.0);
        std::thread::spawn(move || if asked.act("AXPress").is_err() { let _ = asked.act("AXShowMenu"); });
        let begun = Instant::now();
        while begun.elapsed() < Duration::from_millis(1200) {
            std::thread::sleep(Duration::from_millis(20));
            if let Some((menu, items)) = read() { return Self { menu: Some(menu), items, _quiet: quiet } }
        }
        Self { menu: None, items: vec![], _quiet: quiet }
    }
    pub fn pick(mut self, i: usize) -> std::result::Result<String, Fail> {
        let (name, part) = self.items[i].clone();
        match part.act("AXPress").or_else(|_| part.act("AXPick")) { Ok(()) | Err(Fail::LATE) => {} Err(e) => return Err(e) }
        self.menu = None;
        std::thread::sleep(Duration::from_millis(80));
        Ok(name)
    }
}
impl Drop for Open {
    fn drop(&mut self) { if let Some(m) = &self.menu { let _ = m.act("AXCancel"); } }
}

/// The text before the cursor, what is selected, and the text after it, in the field that has the keyboard: at most so many letters before and after.
/// None: the app does not say. Some(None): what they are in takes no text, as a button or a page to read.
pub fn around(before: usize, after: usize) -> Option<Option<[String; 3]>> {
    let e = Reader.part(None, &[]).ok()?;
    let role = e.role();
    if secret(&e) { return None }
    if matches!(role.as_str(), "AXButton" | "AXCheckBox" | "AXLink" | "AXList" | "AXOutline" | "AXMenuItem" | "AXMenuButton" | "AXPopUpButton" | "AXRadioButton" | "AXTabButton" | "AXDisclosureTriangle" | "AXSlider" | "AXImage") { return Some(None) }
    if !e.can_set("AXValue") && !e.can_set("AXSelectedText") { return if role == "AXWebArea" { Some(None) } else { None } } // a terminal says that it cannot be written in, and still takes keys
    let part = |from: usize, long: usize| if long == 0 { Some(String::new()) } else { e.with("AXStringForRange", ax::a_range(from, long)?.as_ref()).ok().map(|t| ax::text(&t)) };
    if let Some((at, long)) = e.ask("AXSelectedTextRange").ok().and_then(|r| ax::range(&r)) {
        let all = e.number("AXNumberOfCharacters").map(|n| n as usize);
        if let Some(all) = all && at + long <= all && let (Some(b), Some(c), Some(a)) = (part(at.saturating_sub(before), at.min(before)), part(at, long.min(before)), part(at + long, (all - at - long).min(after))) { return Some(Some([b, c, a])) }
        // some only give all of it. Places are counted as UTF-16 does
        if let Ok(v) = e.ask("AXValue") {
            let v: Vec<u16> = ax::text(&v).encode_utf16().collect();
            if at + long <= v.len() {
                let cut = |from: usize, to: usize| String::from_utf16_lossy(&v[from..to]);
                return Some(Some([cut(at.saturating_sub(before), at), cut(at, at + long.min(before)), cut(at + long, v.len().min(at + long + after))]));
            }
        }
    }
    // what is written on a page itself is only known between two marks
    let ends = |r: &CFType| Some((e.with("AXStartTextMarkerForTextMarkerRange", r).ok()?, e.with("AXEndTextMarkerForTextMarkerRange", r).ok()?));
    let words = |r: &CFType| e.with("AXStringForTextMarkerRange", r).ok().map(|t| ax::text(&t));
    let between = |a: &CFType, z: &CFType| words(&*e.with("AXTextMarkerRangeForUnorderedTextMarkers", CFArray::from_objects(&[a, z]).as_ref()).ok()?);
    let chosen = e.ask("AXSelectedTextMarkerRange").ok()?;
    let ((from, to), (first, last)) = (ends(&chosen)?, ends(&*e.with("AXTextMarkerRangeForUIElement", e.0.as_ref()).ok()?)?);
    Some(Some([between(&first, &from)?, words(&chosen)?, between(&to, &last)?]))
}

/// Whether a part lies in this window, or in something that hangs on it.
fn within(part: &Part, hwnd: isize) -> bool { let w = part.window(); w != 0 && (w == hwnd || beside::root(w) == beside::root(hwnd)) }
pub(crate) fn secret(e: &Part) -> bool { e.text("AXSubrole") == "AXSecureTextField" }
fn is_field(role: &str) -> bool { matches!(role, "AXTextField" | "AXTextArea" | "AXComboBox" | "AXSearchField" | "AXDateTimeArea") }
/// All the text in a field or a document.
pub(crate) fn whole(e: &Part) -> std::result::Result<String, Fail> {
    if secret(e) { return Err(Fail::REFUSED) }
    match e.ask("AXValue") {
        Ok(v) if !ax::text(&v).is_empty() => Ok(ax::text(&v)),
        // to ask for itself, a part hands itself over
        _ => e.with("AXTextMarkerRangeForUIElement", e.0.as_ref()).and_then(|r| e.with("AXStringForTextMarkerRange", &r)).map(|t| ax::text(&t)).or_else(|no| if is_field(&e.role()) { Ok(String::new()) } else { Err(no) }),
    }
}
/// Presses it, when its app says that this can be done. None: it cannot. A button that opens a dialog only answers once that is closed, and that is no failure.
pub(crate) fn press(e: &Part) -> Option<std::result::Result<(), Fail>> { pressed(e).map(|d| d.or_else(|e| if e == Fail::LATE { Ok(()) } else { Err(e) })) }
pub(crate) fn pressed(e: &Part) -> Option<std::result::Result<(), Fail>> {
    let can = e.actions();
    if is_field(&e.role()) { return None } // to confirm a field is Enter, and not a click in it
    for what in ["AXPress", "AXPick", "AXConfirm"] {
        if !can.iter().any(|a| a == what) { continue }
        return Some(e.act(what));
    }
    (e.role() == "AXRow" && e.can_set("AXSelected")).then(|| e.switch("AXSelected", true))
}
/// The day as macOS counts it, in seconds since 2001, at noon so that no time zone makes it another one.
fn moment(day: &str) -> Option<f64> {
    let part: Vec<i32> = day.split('-').filter_map(|p| p.parse().ok()).collect();
    let [y, m, d] = part[..] else { return None };
    // SAFETY: the structure belongs to this call.
    let at = unsafe {
        let mut t: libc::tm = std::mem::zeroed();
        (t.tm_year, t.tm_mon, t.tm_mday, t.tm_hour, t.tm_isdst) = (y - 1900, m - 1, d, 12, -1);
        libc::mktime(&mut t)
    };
    (at != -1).then_some(at as f64 - 978_307_200.0)
}
/// Moves a slider or a number to a value, at once or, where the app only knows a little more and a little less, step by step.
pub(crate) fn slide(e: &Part, value: &str) -> Result<String> {
    let no = || Fault::Failed("this control does not take a value directly".into());
    let now = || e.number("AXValue").or_else(|| crate::text::float(&e.text("AXValue"))).ok_or_else(no);
    let (low, high) = (e.number("AXMinValue").unwrap_or(f64::MIN), e.number("AXMaxValue").unwrap_or(f64::MAX));
    let want = if low == f64::MIN && value.ends_with('%') { return Err(no()) } else { wanted(value, low, high)? };
    let near = |v: f64| (v - want).abs() <= if high - low < 1e9 { (high - low) / 50.0 } else { 0.0 };
    let was = now()?;
    if e.can_set("AXValue") {
        let to = CFNumber::new_f64(want);
        let done = if e.get::<CFNumber>("AXValue").is_some() { e.set("AXValue", AsRef::<CFType>::as_ref(&*to)) } else { e.write("AXValue", value) };
        std::thread::sleep(Duration::from_millis(60));
        if done.is_ok() && near(now()?) { return taken(want, now()?, low, high, 0.0) }
    }
    let begun = Instant::now();
    let (mut at, mut step) = (now().unwrap_or(was), 0.0f64);
    while at != want && begun.elapsed() < Duration::from_millis(1500) {
        if e.act(if at < want { "AXIncrement" } else { "AXDecrement" }).is_err() { return Err(no()) }
        let next = now()?;
        if next == at { break }
        step = (next - at).abs();
        if (next - want).abs() > (at - want).abs() { break } // it went past it
        at = next;
    }
    taken(want, now()?, low, high, step)
}
/// The menus an app has in the menu bar, with their places, and whether one is switched off. Closed ones are not opened to look into them.
fn bar(window: &Part) -> Vec<(String, Area, bool)> {
    let pid = window.pid();
    if pid != windows::active() { return vec![] }
    let Some(bar) = Part::app(pid).part("AXMenuBar") else { return vec![] };
    ax::tree(&bar, 0.3, 60, 1, &|n| n.deep == 0).iter().filter(|n| n.role == "AXMenuBarItem").filter_map(|n| Some((one_line(&n.text(ax::TITLE)), n.area()?, n.get(ax::ENABLED).is_some_and(|v| !ax::yes(v))))).filter(|n| !n.0.is_empty()).collect()
}
/// What there is to click in the Dock, and on the right of the menu bar.
pub fn taskbar() -> Vec<Element> {
    let button = |name: String, at: Area, state: &str| (!name.is_empty()).then(|| Element::new("button", &name, at, state));
    let extras = std::thread::spawn(crate::os::controls::extras);
    let dock = beside::dock().map(|d| ax::tree(&d, 0.3, 200, 1, &|n| n.deep == 0)).unwrap_or_default();
    let mut all: Vec<Element> = dock.iter().filter(|n| n.role == "AXDockItem").filter_map(|n| button(one_line(&n.text(ax::TITLE)), n.area()?, "")).collect();
    all.extend(extras.join().unwrap_or_default().into_iter().filter_map(|(n, app)| {
        let name = own_name(&n, "button");
        button(one_line(if name.is_empty() { &app } else { &name }), n.area()?, "")
    }));
    all
}
/// The menus and opened lists of an app: they lie over everything, in windows of their own.
fn open_menus(window: &Part, on: Area, most: usize) -> Vec<Element> {
    let pid = window.pid();
    let mut out = Listed::new(on, most);
    let areas: Vec<Area> = windows::shown().into_iter().filter(|w| w.pid == pid && w.layer == MENU && w.alpha > 0.0).map(|w| w.area).collect();
    let mut met: Vec<Part> = vec![];
    for a in areas.iter().rev() { // the one that opened last lies in front
        let Some(at) = menu_at(pid, *a).filter(|m| !met.contains(m)) else { continue };
        for n in ax::tree(&at, 0.5, 400, 1, &|n| n.deep == 0) {
            let Some(r) = n.area().filter(|r| n.role == "AXMenuItem" && out.seen(*r) && (r.1 + r.3) / 2 >= a.1 && (r.1 + r.3) / 2 < a.3) else { continue };
            out.add("menuitem", &own_name(&n, "menuitem"), r, || state(&Told(&n), "menuitem"));
        }
        met.push(at);
    }
    out.done(true, &|_, _| None)
}
/// The menu whose window lies there.
pub(crate) fn menu_at(pid: i32, a: Area) -> Option<Part> {
    let mut at = Part::app(pid).at((a.0 + a.2) / 2, (a.1 + 14).min((a.1 + a.3) / 2)).ok()?;
    for _ in 0..3 { if at.role() == "AXMenu" { break } at = at.up()? }
    (at.role() == "AXMenu").then_some(at)
}
/// The Dock has a window over the whole screen, and only a part of it is there to click.
fn dock_at(x: i32, y: i32) -> bool {
    static DOCK: Mutex<Option<(Instant, Option<Area>)>> = Mutex::new(None);
    let mut dock = DOCK.lock();
    if dock.as_ref().is_none_or(|d| d.0.elapsed() > Duration::from_secs(5)) { *dock = Some((Instant::now(), beside::dock().and_then(|d| d.area()))) }
    dock.and_then(|d| d.1).is_some_and(|a| a.0 <= x && x < a.2 && a.1 <= y && y < a.3)
}

// --- pictures ------------------------------------------------------------------------------

/// Tiny gray copies of the screen, 160 by 90.
pub struct Small;
impl Small {
    pub fn new() -> Self { Self }
    pub fn take(&mut self, mon: Area) -> Vec<u8> {
        if apart::here() { return crate::screen::small(&apart::grab(mon), 160, 90) }
        pictures::small(mon, 160, 90).unwrap_or_else(|| vec![128; 160 * 90])
    }
}
/// A part of the screen as it would be without Dive. macOS leaves its windows out by itself.
pub fn without_dive(mon: Area) -> Picture { pictures::grab(mon, Of::Others) }
pub fn with_dive(mon: Area) -> Picture { pictures::grab(mon, Of::All) }
