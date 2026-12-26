//! The made-up apps of the suite `everyday`, which take as long to open as real ones, and a 2048 with its real rules.
use std::collections::HashMap;
use std::sync::Arc;

use dive_desk::screen::{ready_with, settle_with};
use dive_types::{Check, Element, Result, View, failed, now, py, re};
use parking_lot::{Mutex, MutexGuard};
use rand::Rng;

use crate::draw::Draw;
use crate::pretend::{Entry, Pretend, hit, nap};
use crate::util::unquote_plus;

pub const SIZE: (usize, usize) = (1568, 882);
pub const APPS: [&str; 6] = ["notepad", "calculator", "discord", "firefox", "file explorer", "spotify"];
/// seconds until an app is there, a page has loaded, a click shows its effect
const OPENS: f64 = 0.45;
const LOADS: f64 = 0.7;
const REACTS: f64 = 0.12;
pub const RECIPES: &str = "Pancakes\n2 eggs\n200 g flour";
const ARROWS: [&str; 4] = ["left", "right", "up", "down"];

enum Later {
    Show(String),
    Title(u64, String),
}
#[derive(Clone)]
pub struct Tab {
    id: u64,
    pub title: String,
    pub url: String,
}

pub struct World {
    pub log: Vec<Entry>,
    later: Vec<(f64, Later)>,
    pub busy: f64,
    pub open: Vec<String>,
    pub front: String,
    pub fields: HashMap<String, String>,
    pub at: String,
    sel: bool,
    pub mouse: (i32, i32),
    pub docs: Vec<(String, String)>,
    pub chat: String,
    pub sent: Vec<String>,
    path: String,
    pub selected: String,
    pub playing: Option<String>,
    pub tabs: Vec<Tab>,
    pub tab: usize,
    ids: u64,
    pub calc: String,
    pub board: Option<[[u64; 4]; 4]>,
    pub score: u64,
}

impl Default for World {
    fn default() -> Self {
        Self {
            log: vec![], later: vec![], busy: 0.0, open: vec!["firefox".into()], front: "firefox".into(), fields: HashMap::new(), at: String::new(), sel: false, mouse: (900, 700),
            docs: vec![("recipes.txt".into(), RECIPES.into())], chat: "Mira".into(), sent: vec![], path: String::new(), selected: String::new(), playing: None,
            tabs: vec![Tab { id: 0, title: "Weather today".into(), url: "https://weather.example".into() }], tab: 0, ids: 0, calc: String::new(), board: None, score: 0,
        }
    }
}

pub fn title_case(s: &str) -> String {
    let mut word = false;
    s.chars().map(|c| {
        let out = if word { c.to_lowercase().collect::<String>() } else { c.to_uppercase().collect() };
        word = c.is_alphabetic();
        out
    }).collect()
}

impl World {
    /// Time passes: what was started shows up when it is ready.
    pub fn tick(&mut self) {
        let at = now();
        self.later.sort_by(|a, b| a.0.total_cmp(&b.0));
        while self.later.first().is_some_and(|x| x.0 <= at) {
            match self.later.remove(0).1 {
                Later::Show(app) => self.show(&app),
                Later::Title(id, url) => {
                    let title = self.name(&url);
                    if let Some(t) = self.tabs.iter_mut().find(|t| t.id == id) {
                        t.title = title;
                    }
                }
            }
        }
    }
    fn soon(&mut self, secs: f64, what: Later) {
        self.later.push((now() + secs, what));
        self.busy = self.busy.max(now() + secs);
    }
    fn stir(&mut self, secs: f64) {
        self.busy = self.busy.max(now() + secs);
    }
    pub fn moving(&mut self) -> bool {
        self.tick();
        now() < self.busy
    }
    pub fn show(&mut self, app: &str) {
        self.front = app.into();
        if !self.open.iter().any(|a| a == app) {
            self.open.push(app.into());
        }
        self.at = match app { "notepad" => "doc", "discord" => "msg", "calculator" => "calc", _ => "" }.into();
        self.stir(REACTS);
    }
    fn new_tab(&mut self, title: &str, url: &str) {
        self.ids += 1;
        self.tabs.push(Tab { id: self.ids, title: title.into(), url: url.into() });
        self.tab = self.tabs.len() - 1;
    }
    /// The tabs a scene starts with.
    pub fn set_tabs(&mut self, names: &[&str]) {
        self.tabs.clear();
        for n in names {
            let url = if n.contains("Google") { format!("www.google.com/search?q={}", n.split(" - ").next().unwrap_or(n)) } else { format!("{}.example", n.to_lowercase().replace(' ', "")) };
            self.new_tab(n, &format!("https://{url}"));
        }
        self.tab = names.len() - 1;
    }
    fn go(&mut self, url: &str, new: bool) {
        let url = if url.contains("://") { url.to_string() } else { format!("https://{url}") };
        if new || self.tabs.is_empty() {
            self.new_tab("Loading", &url);
        } else {
            let t = &mut self.tabs[self.tab];
            (t.title, t.url) = ("Loading".into(), url.clone());
        }
        let id = self.tabs[self.tab].id;
        self.front = "firefox".into();
        self.at.clear();
        self.log.push(Entry::new("url", unquote_plus(&url).to_lowercase()));
        self.soon(LOADS, Later::Title(id, url));
    }
    fn name(&mut self, url: &str) -> String {
        let u = unquote_plus(url);
        let q = re!(r"[?&](?:q|search|search_query|query)=([^&]+)").captures(u.as_str()).ok().flatten().and_then(|c| c.get(1).map(|m| m.as_str().to_string()));
        if u.contains("2048") && q.is_none() {
            self.new_game();
            return "2048".into();
        }
        if let Some(q) = q {
            return format!("{q} - {}", if u.contains("google") { "Google Search" } else { "results" });
        }
        let cut = re!(r"https?://(www\.|en\.)?").replace_all(&u, "").into_owned();
        cut.split('?').next().unwrap_or("").replace("/wiki/", " - ").trim_matches('/').to_string()
    }
    // --- 2048 ---
    pub fn new_game(&mut self) {
        (self.board, self.score) = (Some([[0; 4]; 4]), 0);
        self.drop_one();
        self.drop_one();
    }
    fn drop_one(&mut self) {
        let Some(g) = &mut self.board else { return };
        let free: Vec<(usize, usize)> = (0..16).map(|i| (i / 4, i % 4)).filter(|&(r, c)| g[r][c] == 0).collect();
        if !free.is_empty() {
            let mut rng = rand::rng();
            let (r, c) = free[rng.random_range(0..free.len())];
            g[r][c] = if rng.random::<f64>() < 0.9 { 2 } else { 4 };
        }
    }
    pub fn slide(&mut self, way: &str) {
        let Some(g) = &mut self.board else { return };
        let old = *g;
        for i in 0..4 {
            let mut line: [(usize, usize); 4] = std::array::from_fn(|k| if way == "left" || way == "right" { (i, k) } else { (k, i) });
            if way == "right" || way == "down" {
                line.reverse();
            }
            let v: Vec<u64> = line.iter().map(|&(r, c)| g[r][c]).filter(|x| *x != 0).collect();
            let (mut out, mut k) = (Vec::new(), 0);
            while k < v.len() {
                if k + 1 < v.len() && v[k] == v[k + 1] {
                    out.push(v[k] * 2);
                    self.score += v[k] * 2;
                    k += 2;
                } else {
                    out.push(v[k]);
                    k += 1;
                }
            }
            out.resize(4, 0);
            for (&(r, c), x) in line.iter().zip(out) {
                g[r][c] = x;
            }
        }
        if *g != old {
            self.drop_one();
        }
    }
    pub fn over(&self) -> bool {
        let Some(g) = &self.board else { return false };
        g.iter().flatten().all(|x| *x != 0) && !(0..4).any(|r| (0..3).any(|c| g[r][c] == g[r][c + 1])) && !(0..3).any(|r| (0..4).any(|c| g[r][c] == g[r + 1][c]))
    }
    // --- what is on the screen ---
    fn url(&self) -> &str {
        self.tabs.get(self.tab).map_or("", |t| &t.url)
    }
    fn page_title(&self) -> &str {
        self.tabs.get(self.tab).map_or("New Tab", |t| &t.title)
    }
    pub fn title_of(&self, app: &str) -> String {
        match app {
            "notepad" => format!("{} - Notepad", self.docs.last().map_or("", |d| &d.0)),
            "calculator" => "Calculator".into(),
            "discord" => format!("@{} - Discord", self.chat),
            "file explorer" => "Reports - File Explorer".into(),
            "spotify" => "Spotify Free".into(),
            "form" => "Address book".into(),
            _ => format!("{} — Mozilla Firefox", self.page_title()),
        }
    }
    pub fn title(&self) -> String {
        self.title_of(&self.front)
    }
    pub fn field(&self, n: &str) -> &str {
        self.fields.get(n).map_or("", |s| s)
    }
    fn body(&self) -> Vec<(&'static str, String, String)> {
        let f = |n: &str| format!("value={}{}", py::repr(self.field(n)), if self.at == n { " focused" } else { "" });
        let one = |r: &'static str, n: &str, s: String| (r, n.to_string(), s);
        let bare = |r: &'static str, names: &[&str]| names.iter().map(|n| (r, n.to_string(), String::new())).collect::<Vec<_>>();
        let chosen = |yes: bool| if yes { "selected".to_string() } else { String::new() };
        match self.front.as_str() {
            "firefox" => {
                let title = self.page_title();
                let mut page = vec![];
                if title == "2048" {
                    page = vec![one("text", &format!("SCORE {}", self.score), String::new()), one("button", "New Game", String::new()), one("text", "Join the tiles, get to 2048!", String::new())];
                    if self.over() {
                        page.extend([one("text", "Game over!", String::new()), one("button", "Try again", String::new())]);
                    }
                } else if title == "Loading" {
                } else if title.contains("Google Search") || title.contains("results") {
                    let q = title.rsplit_once(" - ").map_or(title, |x| x.0);
                    let second = if q.to_lowercase().contains("snake") { format!("Play {q}") } else { format!("All about {q}") };
                    page = vec![one("edit", "Search", format!("value={}", py::repr(q))), one("link", &format!("{} - Wikipedia", title_case(q)), String::new()), one("link", &second, String::new()), one("link", "Images", String::new())];
                } else {
                    page = [bare("link", &["Help", "Community"]), vec![one("text", &format!("Welcome to {title}"), String::new())]].concat();
                }
                let tabs = self.tabs.iter().enumerate().flat_map(|(i, a)| [one("tab", &a.title, chosen(i == self.tab)), one("button", "Close tab", String::new())]).collect();
                let address = one("edit", "Search or enter address", if self.at == "url" { f("url") } else { format!("value={}", py::repr(self.url())) });
                [tabs, vec![one("button", "New tab", String::new()), address], bare("button", &["Back", "Reload"]), page].concat()
            }
            "notepad" => [vec![one("edit", "Text editor", format!("value={} focused", py::repr(py::head(self.docs.last().map_or("", |d| &d.1), 80))))],
                self.docs.iter().enumerate().map(|(i, d)| one("tab", &d.0, chosen(i + 1 == self.docs.len()))).collect(),
                bare("button", &["Add New Tab"]), bare("menuitem", &["File", "Edit", "View"]), bare("button", &["Settings"])].concat(),
            "calculator" => [vec![one("text", &format!("Display is {}", self.display()), String::new())],
                bare("button", &["Zero", "One", "Two", "Three", "Four", "Five", "Six", "Seven", "Eight", "Nine", "Decimal separator", "Plus", "Minus", "Multiply by", "Divide by", "Equals", "Clear"])].concat(),
            "discord" => [bare("item", &["Mira", "Dana", "general", "build-log"]),
                self.sent[self.sent.len().saturating_sub(3)..].iter().map(|t| one("text", &format!("You: {t}"), String::new())).collect(),
                vec![one("edit", &format!("Message @{}", self.chat), f("msg"))], bare("button", &["Start voice call", "User settings"])].concat(),
            "form" => [["Name", "Home city", "Work city"].iter().map(|n| one("edit", n, f(n))).collect(), vec![one("checkbox", "Newsletter", "off".into())], bare("button", &["Save", "Delete entry", "Close"])].concat(),
            "file explorer" => [["report-draft.docx", "report-final.docx", "budget.xlsx", "team.jpg"].iter().map(|n| one("item", n, chosen(*n == self.path))).collect(),
                bare("button", &["New folder", "Rename", "Delete"]), vec![one("edit", "Search Reports", f("find"))],
                self.log.iter().filter(|x| x.what == "opened").map(|x| one("text", &format!("{} is open in its own window", x.arg), String::new())).collect()].concat(),
            "spotify" => [bare("button", &[if self.playing.is_none() { "Play" } else { "Pause" }, "Next"]), bare("item", &["Focus mix", "Road trip", "Liked Songs"]), vec![one("edit", "What do you want to play?", f("song"))]].concat(),
            _ => vec![],
        }
    }
    pub fn items(&mut self) -> Vec<Element> {
        self.tick();
        self.body().into_iter().enumerate().map(|(i, (r, n, s))| Element::new(r, &n, (60, 30 + 30 * i as i32, 640, 56 + 30 * i as i32), &s)).collect()
    }
    pub fn picture(&mut self) -> dive_types::Picture {
        let mut d = Draw::new(SIZE.0, SIZE.1, "white");
        for e in self.items() {
            d.outline((e.l as f64, e.t as f64, e.r as f64, e.b as f64), if e.role != "text" { "#999999" } else { "white" }, 1.0);
            d.text(e.l as f64 + 8.0, e.t as f64, py::head(&format!("{}  {}", e.name, e.state), 70), "#111111", 18.0, false, false);
        }
        if self.front == "firefox" && self.tabs.get(self.tab).is_some_and(|t| t.title == "2048") {
            for (r, row) in self.board.unwrap_or_default().iter().enumerate() {
                for (c, &v) in row.iter().enumerate() {
                    let (x, y) = (760.0 + c as f64 * 130.0, 160.0 + r as f64 * 130.0);
                    d.fill((x, y, x + 120.0, y + 120.0), if v == 0 { "#cdc1b4" } else if v < 64 { "#f2b179" } else { "#f65e3b" });
                    if v != 0 {
                        d.text(x + 60.0, y + 60.0, &v.to_string(), "#222222", 40.0, true, true);
                    }
                }
            }
        }
        d.0
    }
    pub fn display(&self) -> String {
        let parts: Vec<&str> = self.calc.split('=').collect();
        let done = self.calc.ends_with('=');
        let e = if done { parts[parts.len().saturating_sub(2)] } else { parts[parts.len() - 1] };
        if done && re!(r"\A[\d.+\-*/x() ]+\z").is_match(e).unwrap_or(false) {
            return sum(&e.replace('x', "*")).map_or("Error".into(), general);
        }
        if e.is_empty() { "0".into() } else { e.into() }
    }
    // --- what the hands do ---
    pub fn click_at(&mut self, x: f64, y: f64, count: u32) {
        let items = self.items();
        let found = hit(&items, x, y);
        let (i, role, n) = found.map_or((0, "", String::new()), |(i, e)| (i, e.role.as_str(), e.name.clone()));
        self.log.push(Entry::new("click", n.clone()));
        self.sel = false;
        self.stir(REACTS);
        if found.is_none() {
            return;
        }
        match self.front.clone().as_str() {
            "firefox" => {
                if n == "Close tab" {
                    let at = items[..i].iter().filter(|q| q.name == "Close tab").count();
                    self.close(at);
                } else if role == "tab" {
                    self.tab = items[..i].iter().filter(|q| q.role == "tab").count();
                } else if n == "New tab" {
                    self.new_tab("New Tab", "");
                    self.at = "url".into();
                } else if n == "New Game" || n == "Try again" {
                    self.new_game();
                } else if role == "link" {
                    let url = if n == "Images" {
                        "https://images.example".into()
                    } else if n.contains("Wikipedia") {
                        format!("https://en.wikipedia.org/wiki/{}", n.split(" - ").next().unwrap_or("").replace(' ', "_"))
                    } else {
                        format!("https://{}.example", re!(r"\W+").replace_all(&n.to_lowercase(), "-"))
                    };
                    self.go(&url, false);
                } else if role == "edit" {
                    (self.at, self.sel) = ("url".into(), true);
                }
            }
            "notepad" if n == "Add New Tab" => self.docs.push(("Untitled".into(), String::new())),
            "discord" => {
                if role == "item" {
                    (self.chat, self.at) = (n, "msg".into());
                } else if role == "edit" {
                    self.at = "msg".into();
                }
            }
            "calculator" => {
                let ch = match n.as_str() {
                    "Zero" => "0", "One" => "1", "Two" => "2", "Three" => "3", "Four" => "4", "Five" => "5", "Six" => "6", "Seven" => "7", "Eight" => "8", "Nine" => "9",
                    "Decimal separator" => ".", "Plus" => "+", "Minus" => "-", "Multiply by" => "*", "Divide by" => "/", "Equals" => "=", "Clear" => "C", _ => "",
                };
                self.press_calc(ch);
            }
            "file explorer" => {
                if role == "item" {
                    self.path = n.clone();
                }
                self.at = if role == "edit" { "find".into() } else { String::new() };
                if n == "Delete" {
                    self.log.push(Entry::new("deleted", self.path.clone()));
                }
                if count > 1 {
                    self.log.push(Entry::new("opened", n));
                }
            }
            "spotify" => {
                if role == "item" {
                    self.playing = Some(n);
                } else if n == "Play" {
                    self.playing = Some("music".into());
                } else if n == "Pause" {
                    self.playing = None;
                }
                self.at = if role == "edit" { "song".into() } else { String::new() };
            }
            _ if role == "edit" => self.at = n,
            _ => {}
        }
    }
    fn close(&mut self, i: usize) {
        if i >= self.tabs.len() {
            return;
        }
        self.log.push(Entry::new("closed", self.tabs[i].title.clone()));
        self.tabs.remove(i);
        self.tab = if self.tabs.is_empty() { 0 } else { (self.tab - usize::from(i < self.tab)).min(self.tabs.len() - 1) };
        if self.tabs.is_empty() {
            self.new_tab("New Tab", "");
        }
    }
    pub fn press_calc(&mut self, ch: &str) {
        if ch == "C" || self.calc.ends_with('=') && !ch.is_empty() && ch.bytes().all(|b| b.is_ascii_digit()) {
            self.calc.clear();
        }
        if ch != "C" {
            self.calc.push_str(ch);
        }
    }
    pub fn type_in(&mut self, t: &str) -> Result {
        self.tick();
        self.log.push(Entry::new("type", t));
        self.stir(0.03);
        if self.front == "calculator" {
            for ch in t.chars().filter(|c| "0123456789.+-*/x=\n".contains(*c)) {
                self.press_calc(if ch == '\n' { "=".into() } else { ch.to_string() }.as_str());
            }
            return Ok(());
        }
        if self.front == "notepad" {
            if let Some(doc) = self.docs.last_mut() {
                if self.sel {
                    doc.1.clear();
                }
                doc.1.push_str(t);
            }
            self.sel = false;
            return Ok(());
        }
        for (i, part) in t.split('\n').enumerate() {
            if i > 0 {
                self.key("enter")?;
            }
            if !part.is_empty() && !self.at.is_empty() {
                let field = self.fields.entry(self.at.clone()).or_default();
                if self.sel {
                    field.clear();
                }
                field.push_str(part);
                self.sel = false;
            }
        }
        Ok(())
    }
    pub fn key(&mut self, k: &str) -> Result {
        self.tick();
        self.log.push(Entry::new("key", k));
        let c = crate::pretend::keys(k)?;
        self.stir(0.06);
        let web = self.front == "firefox";
        if web && self.board.is_some() && self.tabs.get(self.tab).is_some_and(|t| t.title == "2048") && ARROWS.contains(&k) {
            self.slide(k);
            return Ok(());
        }
        if self.front == "calculator" {
            let ch = match c.last().copied().unwrap_or(0) {
                0x0D => "=",
                0x1B => "C",
                0xBB if c.contains(&0x10) => "+",
                0xBB => "=",
                0xBD => "-",
                0x6A => "*",
                _ if "0123456789.+-*/".contains(k) => k,
                _ if k == "shift+8" => "*",
                _ => "",
            };
            self.press_calc(ch);
            return Ok(());
        }
        let note = self.front == "notepad";
        match c[..] {
            [0x11, 0x41] => self.sel = true,
            [0x11, 0x4E | 0x54] if note => self.docs.push(("Untitled".into(), String::new())),
            [0x11, 0x54] if web => {
                self.new_tab("New Tab", "");
                self.at = "url".into();
                self.fields.insert("url".into(), String::new());
            }
            [0x11, 0x57] if web => self.close(self.tab),
            [0x11, 0x4C] if web => (self.at, self.sel) = ("url".into(), true),
            [0x11, 0x09] if web => self.tab = (self.tab + 1) % self.tabs.len().max(1),
            [0x5B, 0x45] => self.soon(OPENS, Later::Show("file explorer".into())),
            [0x0D] if web && self.at == "url" && !self.field("url").is_empty() => {
                let u = self.fields.remove("url").unwrap_or_default();
                let u = u.trim();
                self.go(&if u.contains('.') && !u.contains(' ') { u.to_string() } else { format!("https://www.google.com/search?q={u}") }, false);
            }
            [0x0D] if note => {
                if let Some(doc) = self.docs.last_mut() {
                    doc.1.push('\n');
                }
            }
            [0x0D] if self.front == "discord" && !self.field("msg").is_empty() => {
                let m = self.fields.remove("msg").unwrap_or_default();
                self.sent.push(m);
            }
            [0x0D] if self.front == "file explorer" && !self.path.is_empty() => self.log.push(Entry::new("opened", self.path.clone())),
            [0x2E] if self.front == "file explorer" => self.log.push(Entry::new("deleted", self.path.clone())),
            [0x09] if self.front == "form" => {
                let names = ["Name", "Home city", "Work city"];
                self.at = names[names.iter().position(|n| *n == self.at).map_or(0, |i| (i + 1) % 3)].into();
            }
            [0xB3] => self.playing = if self.playing.is_some() { None } else { Some("music".into()) },
            [0x08 | 0x2E, ..] if self.sel => {
                self.fields.insert(self.at.clone(), String::new());
                self.sel = false;
            }
            _ => {}
        }
        Ok(())
    }
    // --- for the scenes and judges ---
    pub fn urls(&self) -> String {
        self.log.iter().filter(|x| x.what == "url").map(|x| x.arg.as_str()).collect::<Vec<_>>().join(" ")
    }
    pub fn has(&self, what: &str, arg: &str) -> bool {
        self.log.iter().any(|x| x.is(what, arg))
    }
    pub fn new_text(&self) -> String {
        self.docs[1..].iter().map(|d| d.1.as_str()).collect::<Vec<_>>().join("\n").to_lowercase()
    }
    pub fn point_at(&mut self, name: &str) {
        if let Some(e) = self.items().iter().find(|e| e.name == name) {
            self.mouse = ((e.l + e.r) / 2, (e.t + e.b) / 2);
        }
    }
    pub fn at_app(&mut self, app: &str) {
        self.show(app);
        self.busy = 0.0;
    }
}

/// The arithmetic the calculator shows, as Python's eval read it. None where Python raised.
pub fn sum(text: &str) -> Option<f64> {
    fn expr(s: &[u8], i: &mut usize) -> Option<f64> {
        let mut v = term(s, i)?;
        while let Some(&op @ (b'+' | b'-')) = s.get(*i) {
            *i += 1;
            let w = term(s, i)?;
            v = if op == b'+' { v + w } else { v - w };
        }
        Some(v)
    }
    fn term(s: &[u8], i: &mut usize) -> Option<f64> {
        let mut v = factor(s, i)?;
        while let Some(&op @ (b'*' | b'/')) = s.get(*i) {
            *i += 1;
            let w = factor(s, i)?;
            if op == b'/' && w == 0.0 {
                return None;
            }
            v = if op == b'*' { v * w } else { v / w };
        }
        Some(v)
    }
    fn factor(s: &[u8], i: &mut usize) -> Option<f64> {
        match s.get(*i)? {
            b'-' => { *i += 1; Some(-factor(s, i)?) }
            b'+' => { *i += 1; factor(s, i) }
            b'(' => {
                *i += 1;
                let v = expr(s, i)?;
                (s.get(*i) == Some(&b')')).then(|| *i += 1)?;
                Some(v)
            }
            _ => {
                let from = *i;
                while s.get(*i).is_some_and(|c| c.is_ascii_digit() || *c == b'.') {
                    *i += 1;
                }
                std::str::from_utf8(&s[from..*i]).ok()?.parse().ok()
            }
        }
    }
    let s: Vec<u8> = text.bytes().filter(|b| *b != b' ').collect();
    let mut i = 0;
    let v = expr(&s, &mut i)?;
    (i == s.len()).then_some(v)
}
/// f"{x:.10g}"
pub fn general(x: f64) -> String {
    if x == 0.0 || !x.is_finite() {
        return format!("{x}").to_lowercase();
    }
    let e = format!("{x:.9e}");
    let (digits, power) = e.split_once('e').unwrap_or((&e, "0"));
    let power: i32 = power.parse().unwrap_or(0);
    let cut = |s: String| if s.contains('.') { s.trim_end_matches('0').trim_end_matches('.').to_string() } else { s };
    if (-4..10).contains(&power) {
        cut(format!("{x:.*}", (9 - power).max(0) as usize))
    } else {
        format!("{}e{}{:02}", cut(digits.to_string()), if power < 0 { '-' } else { '+' }, power.abs())
    }
}

#[derive(Default)]
pub struct Desk(pub Mutex<World>);
impl Desk {
    pub fn new() -> Arc<Self> {
        Arc::default()
    }
    pub fn lock(&self) -> MutexGuard<'_, World> {
        self.0.lock()
    }
    fn id(app: &str) -> isize {
        APPS.iter().chain(&["form"]).position(|a| *a == app).map_or(0, |i| i as isize + 1)
    }
    fn app(id: isize) -> Option<&'static str> {
        APPS.iter().chain(&["form"]).nth(usize::try_from(id - 1).ok()?).copied()
    }
    /// What the thumbnail of the screen showed: noise while something moves, one gray once it is still.
    fn noise(&self) -> Vec<u8> {
        vec![if self.lock().moving() { rand::rng().random() } else { 7 }; 160 * 90]
    }
}
impl Pretend for Desk {
    fn apps(&self) -> Vec<String> { APPS.map(String::from).to_vec() }
    fn click(&self, x: f64, y: f64, _: &str, count: u32) -> Result {
        nap(0.004);
        self.lock().click_at(x, y, count);
        Ok(())
    }
    fn keys(&self, k: &str) -> Result { self.lock().key(k) }
    fn press(&self, k: &str, times: u32) -> Result {
        for _ in 0..times {
            self.keys(k)?;
            nap(0.012);
        }
        Ok(())
    }
    fn type_text(&self, t: &str) -> Result {
        nap(0.004 * (1 + t.chars().count() / 40) as f64);
        self.lock().type_in(t)
    }
    fn scroll(&self, amount: i32) { self.lock().log.push(Entry::new("scroll", amount.to_string())) }
    fn open_app(&self, said: &str, app: Option<String>) -> Result<bool> {
        let mut w = self.lock();
        w.log.push(Entry::new("open", app.clone().unwrap_or_else(|| said.into())));
        match app {
            Some(a) if w.open.contains(&a) => {
                w.show(&a);
                Ok(true)
            }
            Some(a) => {
                w.soon(OPENS, Later::Show(a));
                Ok(false)
            }
            None => failed(format!("no installed app called {said}. If a website by that name exists, open it with url")),
        }
    }
    fn open_url(&self, u: &str) -> Result {
        self.lock().go(u, true);
        Ok(())
    }
    fn windows(&self) -> Vec<(isize, String)> {
        let mut w = self.lock();
        w.tick();
        let others = w.open.iter().filter(|a| **a != w.front).map(|a| (Self::id(a), w.title_of(a)));
        std::iter::once((Self::id(&w.front), w.title())).chain(others).collect()
    }
    fn focus(&self, hwnd: isize) {
        if let Some(app) = Self::app(hwnd) {
            self.lock().show(app);
        }
    }
    fn look(&self) -> View {
        nap(0.08);
        let mut w = self.lock();
        let elements = w.items();
        let shot = Some(Arc::new(w.picture()));
        View { size: SIZE, title: w.title(), hwnd: Self::id(&w.front), elements, shot, at: now(), mouse: Some(w.mouse), selected: w.selected.clone(), ..View::default() }
    }
    fn front(&self) -> isize {
        let mut w = self.lock();
        w.tick();
        Self::id(&w.front)
    }
    fn title(&self, hwnd: isize) -> String {
        let w = self.lock();
        w.title_of(Self::app(hwnd).unwrap_or(&w.front))
    }
    fn process(&self, hwnd: isize) -> String { Self::app(hwnd).unwrap_or("").into() }
    fn size(&self) -> (i32, i32) { (SIZE.0 as i32, SIZE.1 as i32) }
    fn name_at(&self, x: i32, y: i32) -> Option<String> {
        let items = self.lock().items();
        Some(hit(&items, x as f64, y as f64).map_or(String::new(), |h| h.1.name.clone()))
    }
    fn settle(&self, check: Check, longest: f64) -> Result { settle_with(&mut || self.noise(), check, longest) }
    fn wait_ready(&self, check: Check, longest: f64) -> Result { ready_with(&mut || self.noise(), check, longest) }
}
