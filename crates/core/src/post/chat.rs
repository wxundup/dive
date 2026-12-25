//! The window of a messaging app, as far as the watcher uses it: what it shows, going to another conversation in it, and sending an answer.
//! It is worked without their mouse and keyboard, and nothing comes to the front.
use std::sync::Arc;
use std::time::{Duration, Instant};

use dive_types::{Element, Eyes, Hands, Result, Together, View, failed, re};

use crate::pc::Read;
use crate::post::minds::{is_app, plain, words};

pub trait Chat {
    /// They have minimised the window again after it was opened for this once, so it stays that way for now.
    fn rests(&mut self, _away: bool) -> bool { false }
    /// All it says in a few words, to see whether anything has changed. None: the window is gone.
    fn glance(&mut self) -> Option<String>;
    /// What it shows, with places.
    fn look(&mut self) -> Option<View>;
    /// Goes to the conversation in this row of the list.
    fn open(&mut self, row: &str) -> Result;
    /// In a narrow window the list of conversations is a page of its own. Goes back to that, true: it did.
    fn list(&mut self) -> Result<bool> { Ok(false) }
    /// Writes into the open conversation, which has to be the one with this name, and sees it go out.
    fn send(&mut self, to: &str, text: &str) -> Result;
}

/// How long a window stays minimised when they want it to. News in its title ends that at once.
const AGAIN: Duration = Duration::from_secs(600);
pub struct Window {
    hwnd: isize,
    /// when it was opened because it was minimised, and its title when it was last seen open
    opened: Option<(Instant, String)>,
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
/// Whether a title, a box or a heading names exactly this conversation. "Sam" is not "Sam Okafor", and "Ana" is not "Ana, Bob".
fn names(text: &str, name: &str) -> bool {
    let want = plain(name);
    if want.is_empty() { return false }
    let fits = |p: &str| {
        let after = re!(r"(?i)^\s*(?:(?:send|write|type)\s+(?:an?\s+)?(?:new\s+)?(?:message\s+)?(?:to\s+)?|(?:direct\s+)?messages?\s+(?:to\s+|with\s+|from\s+)?|reply\s+(?:to\s+)?|dm\s+|(?:chat|conversation)\s+with\s+)(?=\S)").replace(p, "").into_owned();
        [p, after.as_str()].iter().any(|p| plain(p) == want || plain(&re!(r"(?i)\W+(?:(?:online|offline|away|busy|idle|typing|\d+ (?:members?|participants?|people|online|unread))\W*)+$").replace(p, "")) == want)
    };
    fits(text) || text.split(['|', '•', '·', '(', ')', '…']).any(fits)
}
/// Whether this conversation is the open one, by its name on the box, in the title or in the row above the messages. What people wrote does not count.
pub fn is_open(view: &View, name: &str) -> bool {
    let Some(field) = message_box(view) else { return false };
    if names(&field.name, name) { return true }
    // the box says that it is for somebody else
    if re!(r"(?i)^\s*(?:(?:send (?:a )?|write (?:a )?)?message (?:to )?[@#]|(?:(?:send|write) (?:a )?)?message to \S|(?:reply|write) to \S)").is_match(&field.name).unwrap_or(false) { return false }
    let mut title = view.title.as_str();
    while let Some((head, end)) = [" - ", " – ", " — "].iter().filter_map(|s| title.rsplit_once(s)).min_by_key(|p| p.1.len()) && is_app(end.trim()) { title = head }
    if names(title, name) { return true }
    let room = room(view);
    let Some(first) = room.first().map(|i| &view.elements[*i]) else { return false };
    room.iter().map(|i| &view.elements[*i]).any(|e| e.t < first.b + 10 && names(&e.name, name))
}
/// Whether what stands in a box is only its own name, as some say it while they are empty.
fn is_blank(field: &str, there: &str) -> bool {
    let (field, there) = (plain(field), plain(there));
    there.is_empty() || field == there || field.contains(&there) && ["typeamessage", "writeamessage", "sendamessage", "typeyourmessage"].contains(&there.as_str())
}
/// The row to click for a conversation: one that can be clicked before a mere text, and the shortest that holds the words.
pub fn row_of<'a>(view: &'a View, row: &str) -> Option<&'a Element> {
    let want = plain(row);
    if want.is_empty() { return None }
    let near = |e: &&Element| { let n = plain(&e.name); n == want || n.len() > 2 && (n.contains(&want) || want.starts_with(&n)) };
    view.elements.iter().filter(|e| e.role != "edit" && e.role != "document").filter(near).min_by_key(|e| (!clicks(e), plain(&e.name).len().abs_diff(want.len())))
}

/// All words of a row as they stand in the window, with the number beside the name, so that the same row can be known again. How long ago something was does not count.
pub fn band(view: &View, row: &str) -> String {
    row_of(view, row).map_or_else(|| plain(row), |e| band_of(view, e))
}
/// Whether a row with these words still stands in the list, or the list cannot be seen.
pub fn stands(view: &View, band: &str) -> bool {
    way_back(view).is_some() || view.elements.iter().any(|e| e.role != "edit" && e.role != "document" && band.contains(&lasting(&e.name)) && band_of(view, e) == band)
}
fn band_of(view: &View, e: &Element) -> String {
    if news(&e.name) { return lasting(&e.name) }
    let until = list_until(view);
    let mut all: Vec<&Element> = view.elements.iter().filter(|o| o.role != "document" && o.role != "edit" && (e.t..=e.b).contains(&((o.t + o.b) / 2)) && o.r > e.l && (o.r <= e.r + 8 || digits(&o.name) && o.l < e.r + 60 && o.r <= until) && o.b - o.t <= e.b - e.t).collect();
    all.sort_by_key(|o| (o.t, o.l));
    lasting(&all.iter().map(|o| o.name.as_str()).collect::<Vec<_>>().join(" "))
}
/// The open conversation as it stands above the box for a new message, from top to bottom: where each row is in the view. Empty without such a box.
pub fn room(view: &View) -> Vec<usize> {
    let Some(f) = message_box(view) else { return vec![] };
    let mut all: Vec<usize> = view.elements.iter().enumerate().filter(|(_, e)| !matches!(e.role.as_str(), "edit" | "document") && !e.name.trim().is_empty() && e.r > f.l && e.l < f.r && e.b <= f.t + 6).map(|(i, _)| i).collect();
    all.sort_by_key(|i| view.elements[*i].t);
    all
}
/// Where the open conversation begins, to the right of the list.
fn list_until(view: &View) -> i32 { message_box(view).map_or(i32::MAX, |f| f.l + 20) }
/// Without how long ago it was.
fn lasting(text: &str) -> String {
    plain(&re!(r"(?i)\b(?:\d+ ?(?:s|secs?|seconds?|m|mins?|minutes?|h|hrs?|hours?|d|days?|w|weeks?|mo|months?)(?: ago)?|(?:an?|a few) (?:seconds?|minutes?|hours?|days?|weeks?|months?) ago|(?:just )?now|is typing|typing)\b").replace_all(text, ""))
}
/// Rows of the list with a number of new messages, or the word for it: how each can be known again, and what to click.
pub fn marked(view: &View) -> Vec<(String, String)> {
    let until = list_until(view);
    let row = |e: &&Element| e.r <= until && e.r - e.l > 60 && e.b - e.t < 160 && clicks(e);
    let mut all: Vec<(String, String)> = view.elements.iter().filter(row).filter(|e| news(&e.name) || news(&number_beside(view, e, until))).map(|e| (band_of(view, e), e.name.clone())).collect();
    all.dedup_by(|a, b| a.0 == b.0);
    all
}
/// Whether the words of a row say that there is something new in it.
fn news(name: &str) -> bool {
    re!(r"(?i)\p{L}.*\s\d{1,3}\+?$|\b(?:unread|\d+ (?:new|mentions?|notifications?)|ungelesene?|non lus?|no leídos?|sin leer)\b").is_match(name).unwrap_or(false)
}
/// The name of a row together with a number that stands at its end as a text of its own.
fn number_beside(view: &View, e: &Element, until: i32) -> String {
    view.elements.iter().find(|o| o.role == "text" && digits(&o.name) && (e.t..=e.b).contains(&((o.t + o.b) / 2)) && o.l > e.l && o.l < e.r + 60 && o.r <= until).map_or(String::new(), |o| format!("{} {}", e.name, o.name.trim()))
}
fn digits(t: &str) -> bool { re!(r"^\d{1,3}\+?$").is_match(t.trim()).unwrap_or(false) }
fn clicks(e: &Element) -> bool { matches!(e.role.as_str(), "item" | "treeitem" | "link" | "button" | "tab" | "cell" | "menuitem" | "radio") }
/// The button that leads back to the list, where the conversation has the whole window for itself.
pub fn way_back(view: &View) -> Option<&Element> {
    let field = message_box(view)?;
    let (l, t) = view.elements.iter().filter(|e| e.role != "document").fold((i32::MAX, i32::MAX), |b, e| (b.0.min(e.l), b.1.min(e.t)));
    // with a list beside it, the box for a new message begins far to the right
    view.elements.iter().find(|e| field.l - l < 100 && e.role == "button" && e.t < t + 150 && e.l < l + 150 && is_back(e))
}
fn is_back(e: &Element) -> bool { re!(r"(?i)^(?:go )?(?:back|zurück|chats)\b").is_match(&e.name).unwrap_or(false) }

/// Without what belongs to the browser around the page: its tabs are nobody's business here, and its Back button leaves the app.
fn page_of(mut view: View) -> View {
    let size = |e: &Element| (e.r - e.l) as i64 * (e.b - e.t) as i64;
    if let Some(p) = view.elements.iter().filter(|e| e.role == "document").max_by_key(|e| size(e)).cloned().filter(|p| size(p) > 40_000) {
        view.elements.retain(|e| { let (x, y) = e.center(); p.l as f64 <= x && x <= p.r as f64 && p.t as f64 <= y && y <= p.b as f64 });
    }
    view
}

impl Window {
    pub fn new(hwnd: isize, hands: Arc<dyn Hands>, eyes: Arc<dyn Eyes>, read: Read, lit: bool) -> Self {
        eyes.whole(true);
        Self { hwnd, opened: None, hands, eyes, read, _lit: lit.then(dive_desk::light::Keep::on) }
    }
    /// On this PC.
    pub fn real(hwnd: isize, read: Read) -> Self {
        dive_desk::light::wake();
        let (hands, eyes, _) = dive_desk::beside::always();
        Self::new(hwnd, hands, eyes, read, true)
    }
    /// The title as it is now is no news. It changes when Dive goes to another conversation, too.
    fn known(&mut self) {
        if let Some(o) = &mut self.opened { o.1 = dive_desk::win::title(self.hwnd) }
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
        page_of(view)
    }
}
impl Chat for Window {
    fn rests(&mut self, away: bool) -> bool {
        if !dive_desk::beside::put_away(self.hwnd) {
            self.known();
            return false;
        }
        let title = dive_desk::win::title(self.hwnd);
        let rests = !away && self.opened.as_ref().is_some_and(|(at, was)| at.elapsed() < AGAIN && *was == title);
        if !rests { self.opened = Some((Instant::now(), title)) }
        rests
    }
    fn glance(&mut self) -> Option<String> {
        if !dive_desk::beside::shows(self.hwnd) { return None }
        Some((self.read)(self.hwnd, ""))
    }
    fn look(&mut self) -> Option<View> {
        if !dive_desk::beside::shows(self.hwnd) { return None }
        self.within(|_, eyes| Ok(Self::sees(eyes))).ok()
    }
    fn open(&mut self, row: &str) -> Result {
        let done = self.within(|h, eyes| {
            for back in [false, true] {
                let view = Self::sees(eyes);
                if let Some(e) = row_of(&view, row) {
                    let (x, y) = e.center();
                    h.click(x, y, "left", 1, None)?;
                    h.pause(0.3)?;
                    return eyes.settle(&|| h.check(), 2.0);
                }
                // on a narrow window the list is a page of its own
                let Some(b) = view.elements.iter().find(|e| e.role == "button" && is_back(e)).filter(|_| !back) else { break };
                let (x, y) = b.center();
                h.click(x, y, "left", 1, None)?;
                h.pause(0.4)?;
            }
            failed("that conversation is not in the list now")
        });
        self.known();
        done
    }
    fn list(&mut self) -> Result<bool> {
        let done = self.within(|h, eyes| {
            let view = Self::sees(eyes);
            let Some(b) = way_back(&view) else { return Ok(false) };
            let (x, y) = b.center();
            h.click(x, y, "left", 1, None)?;
            h.pause(0.3)?;
            Ok(true)
        });
        self.known();
        done
    }
    fn send(&mut self, to: &str, text: &str) -> Result {
        self.within(|h, eyes| {
            let view = Self::sees(eyes);
            if !is_open(&view, to) { return failed("another conversation is open now") }
            let Some(field) = message_box(&view) else { return failed("there is no box to write in") };
            let (x, y) = field.center();
            let at = Some((x as i32, y as i32));
            let empty = |t: &str| is_blank(&field.name, t);
            let before = eyes.text_in(at);
            if before.as_ref().is_some_and(|t| !empty(t)) { return failed("they have begun to write something there") }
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
                if before.is_some() {
                    h.keys("ctrl+a")?;
                    h.keys("delete")?;
                } else if plain(&there).ends_with(&plain(text)) {
                    // it could not be seen before that they had begun to write, so only what is Dive's goes again
                    for _ in text.trim_end().chars() { h.keys("backspace")? }
                }
                return failed("the box took something else than what was written");
            }
            h.keys("enter")?;
            // Some(true): it stands among the messages, or the box is empty again. Some(false): it is still in the box. None: neither can be seen
            let gone = || -> Result<Option<bool>> {
                for _ in 0..12 {
                    h.pause(0.2)?;
                    if words(&Self::sees(eyes)).matches(&plain(text)).count() > had { return Ok(Some(true)) }
                }
                Ok(eyes.text_in(at).map(|t| empty(&t) || !plain(&t).contains(&plain(text))))
            };
            let first = gone()?;
            if first == Some(true) { return Ok(()) }
            // where enter only makes a new line there is a button for it
            let view = Self::sees(eyes);
            let Some(b) = view.elements.iter().find(|e| e.role == "button" && re!(r"(?i)^(?:send|senden|enviar|envoyer)\b").is_match(&e.name).unwrap_or(false)) else {
                // enter was pressed and nothing says that it stayed: taken for sent, because a second try would be a second message
                return if first.is_none() { Ok(()) } else { failed("it did not go out") };
            };
            let (x, y) = b.center();
            h.click(x, y, "left", 1, None)?;
            if gone()? == Some(false) { failed("it did not go out") } else { Ok(()) }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn view(title: &str, all: &[(&str, &str, i32, i32)]) -> View {
        let wide = |r: &str, n: &str| if r == "text" { 8 * n.chars().count() as i32 } else { 300 };
        View { title: title.into(), elements: all.iter().map(|(r, n, x, y)| Element::new(r, n, (*x, *y, x + wide(r, n), y + 30), "")).collect(), ..View::default() }
    }
    #[test]
    fn finds_its_way() {
        let v = view("Den", &[("edit", "Search", 0, 0), ("item", "Ana 2 unread", 0, 40), ("item", "Sam", 0, 80), ("text", "Sam", 400, 0), ("text", "hey", 400, 300), ("edit", "Message @Sam", 400, 600), ("edit", "Address and search bar", 0, 700)]);
        assert_eq!(message_box(&v).unwrap().name, "Message @Sam");
        assert!(is_open(&v, "Sam") && !is_open(&v, "Ana"), "a name in the list does not make it the open one");
        // (title, what the box says, what stands above the messages, whose it is, whose it is not)
        for (title, field, head, yes, no) in [
            ("Den", "Message @Anabel", "Anabel", "Anabel", "Ana"), ("Nib | Sam Okafor - Thorium", "Message", "Sam Okafor", "Sam Okafor", "Sam"), ("(2) WhatsApp", "Type a message", "Sam", "Sam", "Sam Okafor"),
            ("(1) Discord | #general | Garden", "Message #general", "general", "#general", "Sam"), ("WhatsApp", "Type a message", "Ana, Bob", "Ana, Bob", "Ana"), ("Anna - Work - Discord", "Message", "Anna - Work", "Anna - Work", "Anna"),
            ("Sam Okafor (DM) - Acme - Slack", "Message to Sam Okafor", "Sam Okafor", "Sam Okafor", "Acme"), ("Telegram", "Message", "Five-a-side, 5 members", "Five-a-side", "Five"), ("Chat | Mei Lin | Microsoft Teams", "Type a message", "Mei Lin online", "Mei Lin", "Mei"),
        ] {
            // somebody called like the wrong one has written here, or a message is nothing but that name
            let v = view(title, &[("item", no, 0, 40), ("item", yes, 0, 80), ("text", head, 400, 0), ("button", no, 400, 60), ("text", no, 400, 300), ("edit", field, 400, 600)]);
            assert!(is_open(&v, yes), "{yes} is open in {title}");
            assert!(!is_open(&v, no), "{no} is not open in {title}");
        }
        assert!(is_blank("Message @Sam", "") && is_blank("Message @Sam", "Message @Sam\n") && is_blank("Type a message to Sam", "Type a message"));
        assert!(!is_blank("Message @Sam", "Sam") && !is_blank("Message @Sam", "message"), "that is what they have begun to write");
        assert_eq!(row_of(&v, "Ana").unwrap().t, 40);
        assert_eq!(row_of(&v, "Sam").unwrap().l, 0);
        assert!(row_of(&v, "Bob").is_none());
    }
    #[test]
    fn a_row_is_known_again() {
        let list = |n: &str, ago: &str| view("Den", &[("item", "Ana", 0, 40), ("text", n, 280, 42), ("text", ago, 0, 42), ("text", if n == "3" { "hey" } else { "hey, what a day" }, 340, 42), ("item", "Sam", 0, 80), ("text", "9", 280, 82), ("edit", "Message @Sam", 400, 600)]);
        assert_eq!(band(&list("2", "5 min ago"), "Ana 2"), band(&list("2", "an hour ago"), "Ana"));
        assert_ne!(band(&list("2", "now"), "Ana"), band(&list("3", "now"), "Ana"));
    }
    #[test]
    fn a_number_beside_a_name_is_news() {
        let v = view("Den", &[("link", "general", 0, 0), ("link", "help 4", 0, 40), ("item", "Ana", 0, 80), ("text", "2", 280, 82), ("item", "unread, Sam (direct message)", 0, 120), ("button", "12", 0, 160), ("edit", "Message #general", 400, 600), ("link", "Meet at 8", 500, 300)]);
        assert_eq!(marked(&v).into_iter().map(|m| m.1).collect::<Vec<_>>(), ["help 4", "Ana", "unread, Sam (direct message)"]);
    }
    #[test]
    fn only_how_long_ago_it_was_is_left_out() {
        for (a, b) in [("Ana 5 min ago hey", "Ana hey"), ("Ana 3d hey", "Ana hey"), ("Ana an hour ago hey", "Ana hey"), ("Sam is typing", "Sam")] { assert_eq!(lasting(a), plain(b), "{a}") }
        for t in ["Mum And can you bring the dish back? 2", "Sam a day at the sea", "Ana a minute please", "Bob us and them"] { assert_eq!(lasting(t), plain(t)) }
        // rows whose words hold all of that are still known as standing there
        let v = view("Nib", &[("button", "Mum Wed 08:15 And can you bring the dish back? 2", 0, 40), ("button", "Sam 5 min ago Are you in? 1", 0, 120), ("edit", "Message", 400, 600)]);
        let all = marked(&v);
        assert!(all.len() == 2 && all.iter().all(|m| stands(&v, &m.0)), "{all:?}");
    }
    #[test]
    fn the_way_back_to_the_list() {
        let phone = [("button", "Back to chats", 0, 10), ("text", "hey", 0, 300), ("edit", "Message", 40, 600)];
        assert_eq!(way_back(&view("Nib", &phone)).unwrap().name, "Back to chats");
        let mut wide = vec![("button", "Back in history", 0, 10), ("edit", "Message Sam", 400, 600)];
        wide.extend((4..12).map(|i| ("item", "Ana", 0, 40 * i)));
        assert!(way_back(&view("Slack", &wide)).is_none(), "the list stands beside it");
    }
    #[test]
    fn the_browser_around_it_is_not_the_app() {
        let mut v = view("Nib | Sam", &[("button", "Back", 0, 0), ("tab", "Bank", 300, 0), ("button", "Back to chats", 0, 60), ("text", "hey", 400, 300)]);
        assert_eq!(page_of(v.clone()).elements.len(), 4, "an app without a page is left as it is");
        v.elements.push(Element::new("document", "Nib | Sam", (0, 50, 1000, 900), ""));
        assert_eq!(page_of(v).elements.iter().map(|e| e.name.as_str()).collect::<Vec<_>>(), ["Back to chats", "hey", "Nib | Sam"]);
    }
}
