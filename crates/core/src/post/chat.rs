//! The window of a messaging app, as far as the watcher uses it: what it shows, going to another conversation in it, and sending an answer.
//! It is worked without their mouse and keyboard, and nothing comes to the front.
use std::sync::Arc;

use dive_types::{Element, Eyes, Hands, Result, Together, View, failed, re};

use crate::pc::Read;
use crate::post::minds::{plain, words};

pub trait Chat {
    /// All it says in a few words, to see whether anything has changed. None: the window is gone.
    fn glance(&mut self) -> Option<String>;
    /// What it shows, with places.
    fn look(&mut self) -> Option<View>;
    /// Goes to the conversation in this row of the list.
    fn open(&mut self, row: &str) -> Result;
    /// Writes into the open conversation, which has to be the one with this name, and sees it go out.
    fn send(&mut self, to: &str, text: &str) -> Result;
}

pub struct Window {
    hwnd: isize,
    hands: Arc<dyn Hands>,
    eyes: Arc<dyn Eyes>,
    read: Read,
    /// Keeps the screen on, because these apps show nothing without it.
    _lit: Option<dive_desk::light::Keep>,
}
/// what the box for a new message is called
fn is_box(e: &Element) -> bool {
    e.role == "edit" && re!(r"(?i)^(?:message|reply|write|type|send|chat|text|compose|say|add a (?:message|reply)|enter|aa\b|new message|nachricht|schreib|nov[ao]|escrib|écri)").is_match(e.name.trim()).unwrap_or(false)
}
/// where names, addresses and searches go
fn is_other(e: &Element) -> bool {
    re!(r"(?i)\b(?:search|find|filter|look up|jump|go to|to:|cc|bcc|recipients?|subject|title|name|address|url|suche|buscar)\b").is_match(&e.name).unwrap_or(true)
}
/// The box for a new message: the one that says so, or else the lowest one that is not for something else.
pub fn message_box(view: &View) -> Option<&Element> {
    let all = || view.elements.iter().filter(|e| e.role == "edit" && !e.state.contains("disabled") && e.r - e.l > 60);
    all().filter(|e| is_box(e) && !is_other(e)).max_by_key(|e| e.t).or_else(|| all().filter(|e| !is_other(e)).max_by_key(|e| e.t))
}
/// Whether this conversation is the open one, by its name in the title, over the messages or on the box.
pub fn is_open(view: &View, name: &str) -> bool {
    let name = plain(name);
    if name.is_empty() { return false }
    let Some(field) = message_box(view) else { return false };
    plain(&view.title).contains(&name) || plain(&field.name).contains(&name)
        || view.elements.iter().any(|e| e.role != "edit" && e.t < field.t && e.r > field.l && e.l < field.r && plain(&e.name) == name)
}
/// The row to click for a conversation: one that can be clicked before a mere text, and the shortest that holds the words.
pub fn row_of<'a>(view: &'a View, row: &str) -> Option<&'a Element> {
    let want = plain(row);
    if want.is_empty() { return None }
    let clicks = |e: &Element| matches!(e.role.as_str(), "item" | "treeitem" | "link" | "button" | "tab" | "cell" | "menuitem" | "radio");
    let near = |e: &&Element| { let n = plain(&e.name); n == want || n.len() > 2 && (n.contains(&want) || want.starts_with(&n)) };
    view.elements.iter().filter(|e| e.role != "edit" && e.role != "document").filter(near).min_by_key(|e| (!clicks(e), plain(&e.name).len().abs_diff(want.len())))
}

impl Window {
    pub fn new(hwnd: isize, hands: Arc<dyn Hands>, eyes: Arc<dyn Eyes>, read: Read, lit: bool) -> Self {
        eyes.whole(true);
        Self { hwnd, hands, eyes, read, _lit: lit.then(dive_desk::light::Keep::on) }
    }
    /// On this PC.
    pub fn real(hwnd: isize, read: Read) -> Self {
        dive_desk::light::wake();
        let (hands, eyes, _) = dive_desk::beside::always();
        Self::new(hwnd, hands, eyes, read, true)
    }
    /// Does something in this window, without the mouse and with theirs in front.
    fn within<T>(&self, f: impl FnOnce(&dyn Hands, &dyn Eyes) -> Result<T>) -> Result<T> {
        struct Ends<'a>(&'a dyn Hands);
        impl Drop for Ends<'_> {
            fn drop(&mut self) { self.0.ends() }
        }
        self.hands.begin_in(self.hwnd); // it is in front already when that says no
        self.hands.starts();
        self.hands.begin();
        let _ends = Ends(&*self.hands);
        f(&*self.hands, &*self.eyes)
    }
    fn sees(eyes: &dyn Eyes) -> View {
        let mut view = eyes.look(1.0, None, &[]);
        if view.controls() == 0 { view = eyes.look(2.0, None, &[]) } // it was still asleep
        view
    }
}
impl Chat for Window {
    fn glance(&mut self) -> Option<String> {
        if !dive_desk::beside::shows(self.hwnd) { return None }
        Some((self.read)(self.hwnd, ""))
    }
    fn look(&mut self) -> Option<View> {
        if !dive_desk::beside::shows(self.hwnd) { return None }
        self.within(|_, eyes| Ok(Self::sees(eyes))).ok()
    }
    fn open(&mut self, row: &str) -> Result {
        self.within(|h, eyes| {
            for back in [false, true] {
                let view = Self::sees(eyes);
                if let Some(e) = row_of(&view, row) {
                    let (x, y) = e.center();
                    h.click(x, y, "left", 1, None)?;
                    h.pause(0.3)?;
                    return eyes.settle(&|| h.check(), 2.0);
                }
                // on a narrow window the list is a page of its own
                let Some(b) = view.elements.iter().find(|e| e.role == "button" && re!(r"(?i)^(?:go )?(?:back|zurück|chats)\b").is_match(&e.name).unwrap_or(false)).filter(|_| !back) else { break };
                let (x, y) = b.center();
                h.click(x, y, "left", 1, None)?;
                h.pause(0.4)?;
            }
            failed("that conversation is not in the list now")
        })
    }
    fn send(&mut self, to: &str, text: &str) -> Result {
        self.within(|h, eyes| {
            let view = Self::sees(eyes);
            if !is_open(&view, to) { return failed("another conversation is open now") }
            let Some(field) = message_box(&view) else { return failed("there is no box to write in") };
            let (x, y) = field.center();
            let at = Some((x as i32, y as i32));
            let empty = |t: &str| { let t = plain(t); t.is_empty() || plain(&field.name).contains(&t) }; // some boxes say their own name while they are empty
            if eyes.text_in(at).is_some_and(|t| !empty(&t)) { return failed("they have begun to write something there") }
            let had = words(&view).matches(&plain(text)).count();
            let _together = Together::new(h);
            h.click(x, y, "left", 1, None)?;
            for _ in 0..8 {
                h.pause(0.05)?;
                if eyes.cursor_at(x as i32, y as i32) != Some(false) { break }
            }
            for (i, line) in text.lines().enumerate() {
                if i > 0 { h.keys("shift+enter")? }
                if !line.is_empty() { h.type_text(line)? }
            }
            h.pause(0.15)?;
            if let Some(there) = eyes.text_in(at) && !empty(&there) && plain(&there) != plain(text) {
                h.keys("ctrl+a")?;
                h.keys("delete")?;
                return failed("the box took something else than what was written");
            }
            h.keys("enter")?;
            let gone = || -> Result<bool> {
                for _ in 0..12 {
                    h.pause(0.2)?;
                    // it is out when it stands among the messages, or at least no longer in the box
                    if words(&Self::sees(eyes)).matches(&plain(text)).count() > had { return Ok(true) }
                }
                Ok(eyes.text_in(at).is_some_and(|t| empty(&t)))
            };
            if gone()? { return Ok(()) }
            // where enter only makes a new line there is a button for it
            let view = Self::sees(eyes);
            let Some(b) = view.elements.iter().find(|e| e.role == "button" && re!(r"(?i)^(?:send|senden|enviar|envoyer)\b").is_match(&e.name).unwrap_or(false)) else { return failed("it did not go out") };
            let (x, y) = b.center();
            h.click(x, y, "left", 1, None)?;
            if gone()? { Ok(()) } else { failed("it did not go out") }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn view(title: &str, all: &[(&str, &str, i32, i32)]) -> View {
        View { title: title.into(), elements: all.iter().map(|(r, n, x, y)| Element::new(r, n, (*x, *y, x + 300, y + 30), "")).collect(), ..View::default() }
    }
    #[test]
    fn finds_its_way() {
        let v = view("Den", &[("edit", "Search", 0, 0), ("item", "Ana 2 unread", 0, 40), ("item", "Sam", 0, 80), ("text", "Sam", 400, 0), ("text", "hey", 400, 300), ("edit", "Message @Sam", 400, 600), ("edit", "Address and search bar", 0, 700)]);
        assert_eq!(message_box(&v).unwrap().name, "Message @Sam");
        assert!(is_open(&v, "Sam") && !is_open(&v, "Ana"), "a name in the list does not make it the open one");
        assert_eq!(row_of(&v, "Ana").unwrap().t, 40);
        assert_eq!(row_of(&v, "Sam").unwrap().l, 0);
        assert!(row_of(&v, "Bob").is_none());
    }
}
