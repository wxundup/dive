//! The pretend PC under all the worlds: hands that press nothing and eyes that look at made-up windows.
//! Stopping, holding and waiting are the real code of dive_desk::hands on a mouse that never moves.
use std::borrow::Cow;
use std::sync::Arc;
use std::time::Duration;

use dive_desk::hands;
use dive_types::{Area, Check, Element, Eyes, Hands, Picture, Result, View, failed};

/// The pretend apps know the keys of Windows, and a Mac has cmd where that has ctrl.
pub fn keys(combo: &str) -> Result<Vec<u16>> {
    Ok(hands::parse_keys(combo)?.into_iter().map(|k| if dive_types::MAC && k == 0x5B { 0x11 } else { k }).collect())
}

/// A log entry of a world, written the way Python wrote the tuple.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub what: &'static str,
    pub arg: String,
    pub count: Option<i64>,
}
impl Entry {
    pub fn new(what: &'static str, arg: impl Into<String>) -> Self {
        Self { what, arg: arg.into(), count: None }
    }
    pub fn is(&self, what: &str, arg: &str) -> bool {
        self.what == what && self.arg == arg
    }
    pub fn repr(&self) -> String {
        let arg = match self.what {
            "scroll" => self.arg.clone(),
            _ => dive_types::py::repr(&self.arg),
        };
        match self.count {
            Some(n) => format!("('{}', {arg}, {n})", self.what),
            None => format!("('{}', {arg})", self.what),
        }
    }
}
pub fn reprs(log: &[Entry]) -> String {
    format!("[{}]", log.iter().map(Entry::repr).collect::<Vec<_>>().join(", "))
}

/// What one world does when the hands act on it.
pub trait Pretend: Send + Sync + 'static {
    /// name and name of the installed apps
    fn apps(&self) -> Vec<String>;
    fn click(&self, x: f64, y: f64, button: &str, count: u32) -> Result;
    fn keys(&self, combo: &str) -> Result;
    fn press(&self, combo: &str, times: u32) -> Result {
        for _ in 0..times {
            self.keys(combo)?;
        }
        Ok(())
    }
    /// A key that goes down or comes up, as a reflex holds it.
    fn raw_key(&self, combo: &str, down: bool) {
        if down {
            let _ = self.keys(combo);
        }
    }
    fn type_text(&self, text: &str) -> Result;
    fn scroll(&self, _amount: i32) {}
    /// `app` is what find_app made of the name they said.
    fn open_app(&self, said: &str, app: Option<String>) -> Result<bool>;
    fn open_file(&self, name: &str) -> Result<bool> { failed(format!("no document called {name} was opened lately")) }
    fn open_url(&self, url: &str) -> Result;
    fn windows(&self) -> Vec<(isize, String)>;
    fn focus(&self, hwnd: isize);
    fn look(&self) -> View;
    fn grab(&self, a: Area) -> Picture {
        Picture::new((a.2 - a.0).max(1) as usize, (a.3 - a.1).max(1) as usize)
    }
    fn paste_picture(&self, _: &Picture) -> Result { failed("nothing takes a picture here") }
    fn copy_all(&self) -> Result<String> { failed("nothing can be copied here") }
    fn select_text(&self, _: &str) -> Result { failed("nothing can be selected here") }
    fn front(&self) -> isize;
    fn title(&self, hwnd: isize) -> String;
    fn process(&self, _hwnd: isize) -> String {
        String::new()
    }
    fn size(&self) -> (i32, i32);
    fn name_at(&self, x: i32, y: i32) -> Option<String>;
    fn settle(&self, check: Check, _longest: f64) -> Result {
        check()
    }
    fn wait_ready(&self, check: Check, _longest: f64) -> Result {
        check()
    }
}

/// The name of the control at a point, the first that holds it.
pub fn hit(items: &[Element], x: f64, y: f64) -> Option<(usize, &Element)> {
    items.iter().enumerate().find(|(_, e)| e.l as f64 <= x && x <= e.r as f64 && e.t as f64 <= y && y <= e.b as f64)
}

/// A combo of a Mac the way Windows writes it, because the worlds and their judges know only those. The meanings are the ones of dive_desk's mac/keys.rs, turned round.
/// What has no key of its own on a Mac (Windows writes "ctrl+l" there too) stays as it is.
pub fn as_windows(combo: &str) -> Cow<'_, str> {
    // with Shift the first ones mean the same and select on the way
    const MOVES: [(&str, &str); 14] = [("control+tab", "ctrl+tab"), ("cmd+tab", "alt+tab"), ("cmd+up", "ctrl+home"), ("cmd+down", "ctrl+end"), ("cmd+left", "home"), ("cmd+right", "end"), ("option+left", "ctrl+left"), ("option+right", "ctrl+right"),
        ("option+up", "ctrl+up"), ("option+down", "ctrl+down"), ("option+backspace", "ctrl+backspace"), ("option+delete", "ctrl+backspace"), ("cmd+backspace", "delete"), ("cmd+delete", "delete")];
    const OTHERS: [(&str, &str); 6] = [("cmd+shift+z", "ctrl+y"), ("cmd+q", "alt+f4"), ("cmd+[", "alt+left"), ("cmd+]", "alt+right"), ("cmd+option+f", "ctrl+h"), ("cmd+space", "win")];
    let small = combo.to_lowercase().replace(' ', "");
    let (front, last) = match small.strip_suffix("++") { Some(front) => (front, "+"), None => small.rsplit_once('+').unwrap_or(("", &small)) };
    let mut held: Vec<&str> = front.split('+').chain([last]).filter_map(|k| Some(match k { "cmd" | "command" | "⌘" => "cmd", "control" | "⌃" => "control", "option" | "opt" | "⌥" => "option", "shift" | "ctrl" | "alt" | "win" => k, _ => return None })).collect();
    if !held.iter().any(|k| ["cmd", "control", "option"].contains(k)) { return combo.into() }
    held.sort_unstable(); // cmd, control, option, shift
    let key = if held.contains(&last) || ["command", "opt", "⌘", "⌃", "⌥"].contains(&last) { None } else { Some(last) };
    let all = |held: &[&str]| held.iter().copied().chain(key).collect::<Vec<_>>().join("+");
    let whole = all(&held);
    if let Some((_, there)) = MOVES.iter().chain(&OTHERS).find(|(mac, _)| *mac == whole) { return (*there).into() }
    if held.last() == Some(&"shift") {
        let without = all(&held[..held.len() - 1]);
        if let Some((_, there)) = MOVES.iter().find(|(mac, _)| *mac == without) {
            let (first, key) = there.rsplit_once('+').unwrap_or(("", there));
            return if first.is_empty() { format!("shift+{key}") } else { format!("{first}+shift+{key}") }.into();
        }
    }
    let mut there: Vec<&str> = held.iter().map(|k| match *k { "cmd" | "control" => "ctrl", "option" => "alt", k => k }).collect();
    there.dedup();
    all(&there).into()
}
/// What the hands were asked to press, for a world.
fn known(combo: &str) -> Cow<'_, str> { if dive_types::here::MAC { as_windows(combo) } else { combo.into() } }

/// A mouse that never moves and keys that are never down, so nobody ever takes over.
pub struct Still;
impl hands::Device for Still {
    fn cursor(&self) -> (i32, i32) { (0, 0) }
    fn set_cursor(&self, _: i32, _: i32) {}
    fn down(&self, _: i32) -> bool { false }
    fn send(&self, _: &[hands::Input]) -> bool { panic!("real input") }
    fn desktop(&self) -> (i32, i32, i32, i32) { (0, 0, 1568, 882) }
}

pub struct FakeHands {
    inner: hands::Hands,
    world: Arc<dyn Pretend>,
}
impl FakeHands {
    pub fn new(world: Arc<dyn Pretend>) -> Self {
        let apps = world.apps().into_iter().map(|a| (a.clone(), a)).collect();
        Self { inner: hands::Hands::with(Box::new(Still), apps), world }
    }
}
pub fn nap(seconds: f64) {
    std::thread::sleep(Duration::from_secs_f64(seconds.max(0.0)));
}

impl Hands for FakeHands {
    fn paste_picture(&self, p: &Picture) -> Result { self.world.paste_picture(p) }
    fn copy_all(&self) -> Result<String> { self.world.copy_all() }
    fn select_text(&self, words: &str) -> Result { self.world.select_text(words) }
    fn begin(&self) { self.inner.begin() }
    fn check(&self) -> Result { self.inner.check() }
    fn stop(&self) { self.inner.stop() }
    fn stopped(&self) -> bool { self.inner.stopped() }
    fn hold_until(&self, at: f64) { self.inner.hold_until(at) }
    fn held_until(&self) -> f64 { self.inner.held_until() }
    fn pause(&self, seconds: f64) -> Result { self.inner.pause(seconds) }
    fn keys(&self, combo: &str) -> Result { self.world.keys(&known(combo)) }
    fn press(&self, combo: &str, times: u32, _ms: u32) -> Result { self.world.press(&known(combo), times) }
    fn type_text(&self, text: &str) -> Result { self.world.type_text(text) }
    fn click(&self, x: f64, y: f64, button: &str, count: u32, _hold: Option<&str>) -> Result { self.world.click(x, y, button, count) }
    fn glide(&self, _: f64, _: f64) -> Result { self.check() }
    fn drag(&self, _: &[(f64, f64)], _: &str, _: Option<&str>) -> Result { self.check() }
    fn scroll(&self, _: f64, _: f64, amount: i32) -> Result {
        self.check()?;
        self.world.scroll(amount);
        Ok(())
    }
    fn find_app(&self, name: &str, strict: bool) -> Option<String> { self.inner.find_app(name, strict) }
    fn near(&self, name: &str) -> Vec<String> { self.inner.near(name) }
    fn open_app(&self, name: &str) -> Result<bool> { self.world.open_app(name, self.find_app(name, false)) }
    fn open_file(&self, name: &str) -> Result<bool> { self.world.open_file(name) }
    fn open_url(&self, url: &str) -> Result { self.world.open_url(url) }
    fn show_file(&self, _: &str) -> Result { failed("no files here") }
    fn windows(&self) -> Vec<(isize, String)> { self.world.windows() }
    fn find_window(&self, title: &str) -> Option<(isize, String)> {
        let title = title.to_lowercase();
        self.windows().into_iter().find(|w| w.1.to_lowercase().contains(&title))
    }
    fn focus(&self, hwnd: isize) -> Result {
        self.world.focus(hwnd);
        Ok(())
    }
    fn to_screen(&self, _: isize, _: Area) -> Result { Ok(()) }
    fn raw_key(&self, name: &str, down: bool) { self.world.raw_key(&known(name), down) }
    fn raw_click(&self, x: i32, y: i32) { let _ = self.world.click(x as f64, y as f64, "left", 1); }
    fn raw_move(&self, _: i32, _: i32) {}
    fn cursor(&self) -> (i32, i32) { (0, 0) }
}

pub struct FakeEyes(pub Arc<dyn Pretend>);
impl Eyes for FakeEyes {
    fn look(&self, _: f64, _: Option<usize>, _: &[(isize, String)]) -> View { self.0.look() }
    fn settle(&self, check: Check, longest: f64) -> Result { self.0.settle(check, longest) }
    fn wait_ready(&self, check: Check, longest: f64) -> Result { self.0.wait_ready(check, longest) }
    fn name_at(&self, x: i32, y: i32) -> Option<String> { self.0.name_at(x, y) }
    fn set_value(&self, _: i32, _: i32, _: &str) -> Result<String> { failed("this control does not take a value directly. Drag it, or click it and use the arrow keys") }
    fn grab(&self, a: Area) -> Picture { self.0.grab(a) }
    fn screens(&self) -> Vec<Area> { vec![(0, 0, self.0.size().0, self.0.size().1)] }
    fn screen_of(&self, _: isize) -> usize { 1 }
    fn front(&self) -> isize { self.0.front() }
    fn title(&self, hwnd: isize) -> String { self.0.title(hwnd) }
    fn frame(&self, _: isize) -> Option<Area> { Some((0, 0, self.0.size().0, self.0.size().1)) }
    fn process(&self, hwnd: isize) -> String { self.0.process(hwnd) }
    fn is_elevated(&self, _: isize) -> bool { false }
    fn dpi(&self, _: isize) -> f64 { 1.0 }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn combos_of_a_mac_are_known_to_the_worlds() {
        for (mac, there) in [
            ("cmd+l", "ctrl+l"), ("Cmd+S", "ctrl+s"), ("command + a", "ctrl+a"), ("cmd+shift+t", "ctrl+shift+t"), ("shift+cmd+t", "ctrl+shift+t"), ("cmd+option+1", "ctrl+alt+1"), ("control+c", "ctrl+c"), ("cmd++", "ctrl++"), ("cmd", "ctrl"),
            ("option+shift+left", "ctrl+shift+left"), ("cmd+shift+up", "ctrl+shift+home"), ("shift+cmd+left", "shift+home"), ("cmd+left", "home"), ("option+delete", "ctrl+backspace"), ("cmd+backspace", "delete"), ("cmd+q", "alt+f4"),
            // the same on both, and what a model writes the Windows way all the same
            ("ctrl+l", "ctrl+l"), ("Enter", "Enter"), ("shift+8", "shift+8"), ("+", "+"), ("left", "left"), ("alt+left", "alt+left"),
        ] { assert_eq!(as_windows(mac), there, "{mac}") }
    }
    #[test]
    fn what_dive_writes_for_a_mac_comes_back_as_it_was() {
        for combo in ["ctrl+a", "ctrl+z", "ctrl+y", "ctrl+tab", "ctrl+shift+tab", "ctrl+home", "ctrl+end", "ctrl+left", "ctrl+shift+right", "ctrl+backspace", "alt+left", "alt+right", "alt+f4", "ctrl+shift+n", "alt+d"] { assert_eq!(as_windows(&dive_types::here::mac(combo)), combo) }
    }
}
