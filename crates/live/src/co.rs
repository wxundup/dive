//! the pretend desktop of the suite `coherence`: a browser, Notepad, a calculator, a chat, a form and a folder.
use std::sync::Arc;

use dive_desk::hands::parse_keys;
use dive_types::{Element, Picture, Result, View, failed, now, py, re};
use parking_lot::Mutex;

use crate::pretend::{Entry, Pretend, hit, nap};
use crate::util::unquote_plus;

pub const SIZE: (usize, usize) = (1568, 882);
pub const INSTALLED: [&str; 5] = ["notepad", "calculator", "discord", "tube playlist saver", "firefox"];
/// Longer than what the list of controls shows of it, with two lines at odds with each other
pub const NOTES: &str = "Rowing club game\n\nGoal\nTwo crews race on a river, and every rower is a player.\nThe cox steers and sets the rhythm.\n\nControls\nEach stroke is a slow pull and a quick return. Pulling early makes the boat check.\nThe start signal comes 8 seconds after both crews are ready.\n\nStamina\nLong hard pulls tire a rower out, and a tired rower catches crabs more often.\nA crew can agree on a push, which costs everybody.\n\nLook\nMorning fog, low sun, wooden boats and simple water with large waves.\n\nRaces\nThe course is 500 metres, with a bend after the bridge.\nThe start signal comes 15 seconds after both crews are ready.\nThe crew that touches the buoys twice is out.";
pub const RECIPES: &str = "Pancakes\n2 eggs\n200 g flour";

#[derive(Clone)]
pub struct World {
    pub log: Vec<Entry>,
    pub docs: Vec<(String, String)>,
    /// documents that are closed now
    pub closed: Vec<(String, String)>,
    pub fields: std::collections::HashMap<String, String>,
    sel: bool,
    /// the part of the document that is selected
    part: Option<(usize, usize)>,
    pub open: Vec<String>,
    pub front: String,
    pub doc: usize,
    pub at: String,
    pub url: String,
    pub chat: String,
    /// messages that went out: to whom, and what
    pub sent: Vec<(String, String)>,
    /// pictures waiting in the message field
    pub pasted: usize,
    undo: Vec<(usize, String)>,
    /// seconds each action takes, so that something can be said while a task runs
    pub slow: f64,
    /// messages to the assistant that wait, how many lines it has written since, and how often it was looked at
    pub queue: Vec<String>,
    lines: usize,
    /// when the editor has come up, which takes a few seconds from the first look at it
    up_at: Option<f64>,
    /// its Stop was pressed
    halted: bool,
    /// what does nothing at the first press
    pub deaf: Vec<String>,
}
impl Default for World {
    fn default() -> Self {
        Self {
            log: vec![], docs: vec![("recipes.txt".into(), RECIPES.into())], closed: vec![("harbor game.txt".into(), "Harbor game\nBoats race around the pier\n".into()), ("rent 2025.txt".into(), "Rent\n".into())], fields: Default::default(), sel: false, part: None,
            open: vec!["firefox".into(), "notepad".into()], front: "firefox".into(), doc: 0, at: String::new(), url: "about:home".into(), chat: String::new(), sent: vec![], pasted: 0, undo: vec![], slow: 0.0,
            queue: vec!["The export button does nothing on the second page. Please fix it.".into()], lines: 0, halted: false, up_at: None, deaf: ["Rename", "New thread"].map(String::from).to_vec(),
        }
    }
}

impl World {
    pub fn show(&mut self, app: &str) {
        if !self.open.iter().any(|a| a == app) {
            self.open.push(app.into());
            if app == "notepad" {
                self.docs.push(("Untitled".into(), String::new()));
            }
        }
        self.front = app.into();
        if app == "notepad" {
            self.doc = self.docs.len() - 1;
        }
        self.at = if app == "notepad" { "doc".into() } else { String::new() };
    }
    pub fn title_of(&self, app: &str) -> String {
        match app {
            "notepad" => format!("{} - Notepad", self.docs[self.doc].0),
            "calculator" => "Calculator".into(),
            "discord" => format!("{} - Discord", if self.chat.is_empty() { "Friends" } else { &self.chat }),
            "form" => "Address book".into(),
            "t3 code" => format!("{} - T3 Code", if self.chat.is_empty() { "Fix the export" } else { &self.chat }),
            "files" => "Reports - File Explorer".into(),
            "captions" => "Caption style - Clip Desk".into(),
            "cut studio" => "Cut Studio 2026".into(),
            "sheet" => "budget.xlsx - Sheets".into(),
            _ => format!("{} - Firefox", self.page()),
        }
    }
    /// What the editor shows: 0 still loads, 1 its first page, 2 the window for a new project, 3 that project
    fn stage(&self) -> u8 {
        if self.front != "cut studio" { return 9 }
        if self.up_at.is_none_or(|t| now() < t) { 0 } else { match self.at.as_str() { "name" => 2, "cut" => 3, _ => 1 } }
    }
    /// A picture that differs from stage to stage, as a real one would.
    fn drawn(&self, w: usize, h: usize) -> Picture {
        let mut p = Picture::new(w, h);
        p.rgb.fill([20, 90, 160, 220].get(self.stage() as usize).copied().unwrap_or(255));
        p
    }
    pub fn title(&self) -> String {
        self.title_of(&self.front)
    }
    /// The people a list offers while a name is being written after an @
    fn mentions(&self) -> Vec<String> {
        let Some((_, name)) = self.field("msg").rsplit_once('@') else { return vec![] };
        if name.contains(' ') || self.at != "msg" { return vec![] }
        ["kingfisher_", "tall0ak", "Mira", "katalina", "Catarina"].iter().filter(|p| p.to_lowercase().starts_with(&name.to_lowercase())).map(|p| format!("{p}, member")).collect()
    }
    fn with(&self) -> &str { if self.chat.is_empty() { "Mira" } else { &self.chat } }
    pub fn page(&self) -> String {
        let u = unquote_plus(&self.url);
        let out = match re!(r"[?&](?:q|search|search_query)=([^&]+)").captures(u.as_str()).ok().flatten().and_then(|c| c.get(1).map(|m| m.as_str().to_string())) {
            Some(q) => format!("{q} - results"),
            None => re!(r"https?://(www\.)?").replace_all(&u, "").into_owned(),
        };
        if out.is_empty() { "New Tab".into() } else { out }
    }
    pub fn field(&self, n: &str) -> &str {
        self.fields.get(n).map_or("", |s| s)
    }
    pub fn items(&self) -> Vec<Element> {
        let f = |n: &str| format!("value={}{}", py::repr(self.field(n)), if self.at == n { " focused" } else { "" });
        let one = |r: &str, n: &str, s: String| (r.to_string(), n.to_string(), s);
        let bare = |r: &str, names: &[&str]| names.iter().map(|n| one(r, n, String::new())).collect::<Vec<_>>();
        let list: Vec<(String, String, String)> = match self.front.as_str() {
            "notepad" => [vec![one("edit", "Text editor", { let t = &self.docs[self.doc].1; let more = t.chars().count().saturating_sub(80); format!("value={}{} focused", py::repr(py::head(t, 80)), if more > 0 { format!(" and {more} more characters") } else { String::new() }) })],
                self.docs.iter().enumerate().map(|(i, d)| one("tab", &d.0, if i == self.doc { "selected".into() } else { String::new() })).collect(),
                bare("button", &["Add New Tab"]), bare("menuitem", &["File", "Edit", "View"]), bare("button", &["Settings"])].concat(),
            "calculator" => [bare("text", &[&format!("Display is {}", self.fields.get("display").map_or("0", |d| d))]), bare("button", &["One", "Two", "Three", "Four", "Five", "Six", "Seven", "Eight", "Nine", "Zero", "Plus", "Minus", "Equals", "Clear"])].concat(),
            "discord" => [bare("item", &["kingfisher_", "tall0ak", "Mira", "katalina", "Catarina", "general", "build-log"]),
                self.sent.iter().map(|m| one("text", &format!("You: {}", m.1), String::new())).collect(), (0..self.pasted).map(|_| one("button", "Remove attachment image.png", String::new())).collect(),
                self.mentions().iter().map(|m| one("listitem", m, String::new())).collect(),
                vec![one("edit", &format!("Message {}", self.with()), f("msg"))], bare("button", &["Start voice call", "User settings"])].concat(),
            // it writes while one looks, so everything below moves all the time
            "t3 code" => [bare("button", &["New thread", "Search"]), bare("listitem", &["Fix the export", "Tidy the menu"]),
                (0..if self.chat.is_empty() { self.lines.min(9) } else { 0 }).map(|i| one("text", &format!("Reading file {} of 40", i + 1), String::new())).collect(),
                if self.chat.is_empty() { self.queue.iter().flat_map(|q| [one("text", &format!("Queued: {q}"), String::new()), one("button", "Edit", String::new()), one("button", "Send now", String::new()), one("button", "Remove", String::new())]).collect() } else { vec![] },
                self.sent.iter().map(|m| one("text", &format!("You: {}", m.1), String::new())).collect(),
                vec![one("edit", "Message the agent", f("msg"))], bare("button", &[if self.halted { "Send" } else { "Stop" }])].concat(),
            "form" => [["Name", "Home city", "Home street", "Work city", "Work street"].iter().map(|n| one("edit", n, f(n))).collect(),
                vec![one("checkbox", "Newsletter", "off".into())], bare("button", &["Save", "Delete entry"])].concat(),
            "sheet" => bare("item", &["A1 Rent", "B1 900", "A2 Food", "B2 320"]),
            "cut studio" => match self.stage() {
                0 => bare("text", &["Loading the importers"]),
                2 => [vec![one("edit", "Project name", if self.field("name").is_empty() { "value='Untitled' focused".into() } else { f("name") })], bare("button", &["Create", "Cancel"])].concat(),
                3 => [bare("text", &["Timeline: no clips"]), bare("button", &["Import media", "Export"])].concat(),
                _ => bare("button", &["New project", "Open project", "Learn"]),
            },
            "files" => [bare("item", &["report-draft.docx", "report-final.docx", "budget.xlsx", "team.jpg"]), bare("button", &["New folder", "Rename", "Delete"]), vec![one("edit", "Search Reports", f("find"))], if self.at == "rename" { vec![one("edit", "New name", f("rename"))] } else { vec![] }].concat(),
            "captions" => [vec![one("edit", "Font", "value='futura'".into())], bare("option", &["futura", "inter", "ubuntu", "komika axis", "lobster", "bebas neue", "impact", "oswald", "georgia"]), bare("button", &["Export", "Undo"]), vec![one("edit", "Caption", "value='see you at the harbor'".into())]].concat(),
            _ => [vec![one("edit", "Search or enter address", if self.at == "url" { f("url") } else { format!("value={}", py::repr(&self.url)) }), one("tab", &self.page(), "selected".into())],
                bare("button", &["New tab", "Back", "Reload"]), bare("link", &["Help", "Community"]), bare("text", &["An invented page"])].concat(),
        };
        list.into_iter().enumerate().map(|(i, (r, n, s))| Element::new(&r, &n, (60, 40 + 34 * i as i32, 700, 70 + 34 * i as i32), &s)).collect()
    }
    pub fn click_at(&mut self, x: f64, y: f64, count: u32) {
        let items = self.items();
        let e = hit(&items, x, y).map(|h| h.1.clone());
        let n = e.as_ref().map_or("", |e| &e.name).to_string();
        let role = e.as_ref().map_or("", |e| &e.role).to_string();
        self.log.push(Entry { what: "click", arg: n.clone(), count: Some(count as i64) });
        self.sel = false;
        if let Some(i) = self.deaf.iter().position(|d| *d == n) {
            self.deaf.remove(i);
        } else if self.front == "t3 code" && n == "New thread" {
            (self.chat, self.at) = ("New thread".into(), "msg".into());
        } else if self.front == "cut studio" && role == "button" {
            match n.as_str() { "New project" => self.at = "name".into(), "Create" => self.at = "cut".into(), "Cancel" => self.at.clear(), _ => {} }
        } else if self.front == "t3 code" && n == "Stop" {
            self.halted = true;
        } else if self.front == "t3 code" && role == "listitem" {
            self.chat = if n == "Fix the export" { String::new() } else { n };
        } else if self.front == "t3 code" && role == "button" && ["Edit", "Send now", "Remove"].contains(&n.as_str()) && !self.queue.is_empty() {
            let q = self.queue.remove(0);
            match n.as_str() {
                "Edit" => { self.fields.insert("msg".into(), q); self.at = "msg".into() }
                "Send now" => self.sent.push(("Fix the export".into(), q)),
                _ => {}
            }
        } else if self.front == "calculator" && let Some(i) = ["Zero", "One", "Two", "Three", "Four", "Five", "Six", "Seven", "Eight", "Nine"].iter().position(|d| *d == n) {
            self.fields.entry("display".into()).or_default().push_str(&i.to_string());
        } else if self.front == "calculator" && n == "Clear" {
            self.fields.remove("display");
        } else if self.front == "files" && count > 1 && n.ends_with(".xlsx") {
            self.show("sheet");
        } else if self.front == "files" && n == "Rename" {
            self.at = "rename".into();
        } else if self.front == "notepad" && n == "Add New Tab" {
            self.new_doc();
        } else if self.front == "notepad" && role == "tab" {
            self.doc = self.docs.iter().position(|d| d.0 == n).unwrap_or(self.doc);
        } else if self.front == "discord" && role == "item" {
            self.chat = n;
        } else if role == "edit" && self.front != "notepad" {
            self.at = if n == "Project name" { "name".into() } else if n.starts_with("Message") { "msg".into() } else if n.starts_with("Search R") { "find".into() } else if n.starts_with("Search or") { "url".into() } else { n };
            self.sel = self.at == "url";
        } else if n == "New tab" {
            (self.url, self.at) = (String::new(), "url".into());
        }
    }
    fn new_doc(&mut self) {
        self.docs.push(("Untitled".into(), String::new()));
        self.doc = self.docs.len() - 1;
    }
    pub fn type_in(&mut self, t: &str) -> Result {
        self.log.push(Entry::new("type", t));
        if self.front == "notepad" {
            self.undo.push((self.doc, self.docs[self.doc].1.clone()));
            let text = &mut self.docs[self.doc].1;
            if self.sel {
                text.clear();
            }
            match self.part.take() { Some((from, to)) => text.replace_range(from..to, t), None => text.push_str(t) }
            self.sel = false;
        } else if !self.at.is_empty() {
            let field = self.fields.entry(self.at.clone()).or_default();
            if self.sel {
                field.clear();
            }
            field.push_str(t);
            self.sel = false;
        }
        if t.ends_with('\n') && ["url", "msg"].contains(&self.at.as_str()) {
            self.key("enter")?;
        }
        Ok(())
    }
    pub fn key(&mut self, k: &str) -> Result {
        self.log.push(Entry::new("key", k));
        let c = parse_keys(k)?;
        let note = self.front == "notepad";
        match c[..] {
            [0x11, 0x41] => self.sel = true,
            [0x11, 0x23] => self.sel = false,
            [0x11, 0x4E | 0x54] if note => self.new_doc(),
            [0x11, 0x54 | 0x4C] if !note => {
                (self.at, self.sel) = ("url".into(), true);
                self.fields.insert("url".into(), String::new());
            }
            [0x11, 0x5A] if !self.undo.is_empty() => {
                if let Some((doc, text)) = self.undo.pop() {
                    self.doc = doc;
                    self.docs[doc].1 = text;
                }
            }
            [0x0D] if note => self.docs[self.doc].1.push('\n'),
            [0x09] if !self.mentions().is_empty() => {
                let who = self.mentions()[0].trim_end_matches(", member").to_string();
                let text = self.fields.entry("msg".into()).or_default();
                text.truncate(text.rfind('@').unwrap_or(0));
                text.push_str(&format!("@{who} "));
            }
            [0x0D] if self.front == "discord" && self.at == "msg" => {
                let text = self.fields.remove("msg").unwrap_or_default();
                let text = [text.trim(), if self.pasted > 0 { "[image.png]" } else { "" }].join(" ").trim().to_string();
                self.pasted = 0;
                if !text.is_empty() { self.sent.push((self.with().to_string(), text)) }
            }
            // it is at work in this thread, so what is written there waits
            [0x0D] if self.front == "t3 code" && self.at == "msg" => {
                let text = self.fields.remove("msg").unwrap_or_default().trim().to_string();
                if !text.is_empty() { if self.chat.is_empty() { self.queue.push(text) } else { self.sent.push((self.chat.clone(), text)) } }
            }
            [0x0D] if self.at == "url" && !self.field("url").is_empty() => {
                let u = self.fields.remove("url").unwrap_or_default();
                let u = u.trim();
                self.url = if u.contains('.') && !u.contains(' ') { u.into() } else { format!("https://www.google.com/search?q={u}") };
                self.log.push(Entry::new("url", self.url.clone()));
            }
            [0x08 | 0x2E, ..] if note && self.part.is_some() => if let Some((from, to)) = self.part.take() { self.docs[self.doc].1.replace_range(from..to, "") },
            [0x08 | 0x2E, ..] => {
                if note && self.sel {
                    self.docs[self.doc].1.clear();
                }
                if !note && self.sel {
                    self.fields.insert(self.at.clone(), String::new());
                } else if !note && let Some(text) = self.fields.get_mut(&self.at) {
                    text.pop();
                }
                self.sel = false;
            }
            _ => {}
        }
        Ok(())
    }
    pub fn windows(&self) -> Vec<(isize, String)> {
        let others = self.open.iter().filter(|a| **a != self.front).enumerate().map(|(i, a)| (i as isize + 2, self.title_of(a)));
        std::iter::once((1, self.title())).chain(others).collect()
    }
    // --- what the judges ask ---
    pub fn typed(&self) -> String {
        self.docs[1..].iter().map(|d| d.1.as_str()).collect::<Vec<_>>().join("\n").to_lowercase()
    }
    pub fn recipes(&self) -> bool {
        self.docs[0].1 == RECIPES
    }
    pub fn urls(&self) -> String {
        self.log.iter().filter(|x| x.what == "url").map(|x| unquote_plus(&x.arg)).collect::<Vec<_>>().join(" ").to_lowercase()
    }
    pub fn clicked(&self) -> Vec<&str> {
        self.log.iter().filter(|x| x.what == "click").map(|x| x.arg.as_str()).collect()
    }
    pub fn has(&self, what: &str, arg: &str) -> bool {
        self.log.iter().any(|x| x.is(what, arg))
    }
    pub fn opened(&self, app: &str) -> bool {
        self.has("open", app)
    }
}

/// The world behind a lock, as the hands and eyes share it.
/// `coherence` made Dive's wait for a new window do nothing. Here the window in front looks different once after an app was started, which ends that wait at once.
#[derive(Default)]
pub struct Desk(pub Mutex<World>, Mutex<Option<std::thread::ThreadId>>);
impl Desk {
    pub fn new() -> Arc<Self> {
        Arc::default()
    }
    fn pace(&self) {
        let slow = self.0.lock().slow;
        if slow > 0.0 {
            nap(slow);
        }
    }
}
/// Python paced, then looked whether to stop. The hands themselves do not look here, so each action does.
impl Pretend for Desk {
    fn copy_all(&self) -> Result<String> {
        let mut w = self.0.lock();
        w.log.push(Entry::new("read", ""));
        Ok(if w.front == "notepad" { w.docs[w.doc].1.clone() } else { String::new() })
    }
    fn select_text(&self, words: &str) -> Result {
        let mut w = self.0.lock();
        w.log.push(Entry::new("select", words));
        if w.front != "notepad" { return failed("no text came from there. Click into the text first") }
        let at: Vec<usize> = w.docs[w.doc].1.match_indices(words).map(|m| m.0).collect();
        match at[..] {
            [at] => { w.part = Some((at, at + words.len())); Ok(()) }
            [] => failed("those words are not in the text like that, so nothing was changed. Read it and take them letter for letter"),
            _ => failed(format!("those words are there {} times, so nothing was changed. Give more of what stands around the ones you mean", at.len())),
        }
    }
    fn paste_picture(&self, p: &Picture) -> Result {
        let mut w = self.0.lock();
        w.log.push(Entry::new("picture", format!("{}x{}", p.w, p.h)));
        w.pasted += usize::from(w.front == "discord");
        Ok(())
    }
    fn apps(&self) -> Vec<String> { INSTALLED.map(String::from).to_vec() }
    fn click(&self, x: f64, y: f64, _: &str, count: u32) -> Result {
        self.pace();
        self.0.lock().click_at(x, y, count);
        Ok(())
    }
    fn keys(&self, k: &str) -> Result {
        self.pace();
        self.0.lock().key(k)
    }
    fn type_text(&self, t: &str) -> Result {
        self.pace();
        self.0.lock().type_in(t)
    }
    fn scroll(&self, amount: i32) { self.0.lock().log.push(Entry::new("scroll", amount.to_string())) }
    fn open_app(&self, said: &str, app: Option<String>) -> Result<bool> {
        let mut w = self.0.lock();
        w.log.push(Entry::new("open", said));
        match app {
            Some(a) if w.open.contains(&a) => {
                w.show(&a);
                Ok(true)
            }
            Some(a) => {
                w.show(&a);
                *self.1.lock() = Some(std::thread::current().id());
                Ok(false)
            }
            None => failed(format!("no installed app called {said}. If a website by that name exists, open it with url")),
        }
    }
    fn open_file(&self, name: &str) -> Result<bool> {
        let mut w = self.0.lock();
        w.log.push(Entry::new("open file", name));
        let names: Vec<String> = w.closed.iter().map(|d| d.0.clone()).collect();
        let Some(i) = dive_desk::papers::meant(name, &names).first().copied() else { return failed(format!("no document called {name} was opened lately")) };
        let doc = w.closed.remove(i);
        w.show("notepad");
        w.docs.push(doc);
        w.doc = w.docs.len() - 1;
        *self.1.lock() = Some(std::thread::current().id());
        Ok(false)
    }
    fn open_url(&self, u: &str) -> Result {
        let mut w = self.0.lock();
        w.show("firefox");
        w.url = if u.contains("://") { u.into() } else { format!("https://{u}") };
        let url = w.url.clone();
        w.log.push(Entry::new("url", url));
        Ok(())
    }
    fn windows(&self) -> Vec<(isize, String)> { self.0.lock().windows() }
    fn focus(&self, hwnd: isize) {
        let mut w = self.0.lock();
        let Some(title) = w.windows().into_iter().find(|x| x.0 == hwnd).map(|x| x.1) else { return };
        if let Some(app) = w.open.iter().find(|a| w.title_of(a) == title).cloned() {
            w.show(&app);
        }
    }
    fn look(&self) -> View {
        let mut w = self.0.lock();
        w.lines += usize::from(w.front == "t3 code" && !w.halted);
        if w.front == "cut studio" { w.up_at.get_or_insert(now() + 4.0); }
        let white = w.drawn(SIZE.0, SIZE.1);
        View { size: SIZE, title: w.title(), hwnd: 1, elements: w.items(), shot: Some(Arc::new(white)), at: now(), ..View::default() }
    }
    fn grab(&self, a: (i32, i32, i32, i32)) -> Picture { self.0.lock().drawn((a.2 - a.0).max(1) as usize, (a.3 - a.1).max(1) as usize) }
    fn front(&self) -> isize {
        let mut new = self.1.lock();
        if *new == Some(std::thread::current().id()) {
            *new = None;
            return 2;
        }
        1
    }
    fn title(&self, _: isize) -> String { self.0.lock().title() }
    fn process(&self, _: isize) -> String { self.0.lock().front.clone() }
    fn size(&self) -> (i32, i32) { (SIZE.0 as i32, SIZE.1 as i32) }
    fn name_at(&self, x: i32, y: i32) -> Option<String> {
        Some(hit(&self.0.lock().items(), x as f64, y as f64).map_or(String::new(), |h| h.1.name.clone()))
    }
}
