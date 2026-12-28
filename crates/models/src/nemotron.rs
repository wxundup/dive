//! NVIDIA Nemotron 3 Nano Omni through OpenRouter's free endpoint, and what every model reached over HTTP has in common.
//!
//! Nemotron is a small model, so it gets its own prompt and a short, clean history. No screenshots are sent: NVIDIA may keep what it receives.
use std::collections::{HashSet, VecDeque};
use std::io::{self, BufRead, Read};
use std::net::{Shutdown, TcpStream};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use dive_types::{Brain, Check, Element, Fault, Result, Value, View, json, py, re};
use parking_lot::Mutex;
use unicode_normalization::UnicodeNormalization;

use crate::{Queue, TICK, http, keystore, py_dumps, py_repr, py_str, truthy};

pub const MODEL: &str = "nvidia/nemotron-3-nano-omni-30b-a3b-reasoning:free";
pub const HOST: &str = "openrouter.ai";
pub const PATH: &str = "/api/v1/chat/completions";
/// seconds before Haiku takes over; THINKING is for hard commands
pub const FIRST_WORD: f64 = 2.0;
pub const THINKING: f64 = 4.0;
pub const WHOLE: f64 = 10.0;
/// OpenRouter's limit for free models
pub const PER_MINUTE: usize = 20;
/// earlier messages that are sent along
pub const RECENT: usize = 8;

pub fn prompt() -> String {
    dive_types::here(&include_str!("prompt_nemotron.txt").replace("\r\n", "\n")).into_owned()
}

/// Where the OpenRouter key comes from. Tests bring their own.
pub type Key = Arc<dyn Fn() -> String + Send + Sync>;

fn role(r: &str) -> &str {
    match r { "edit" => "field", "combobox" => "dropdown", "item" | "listitem" => "item", "tabitem" => "tab", r => r }
}
pub const SITES: [(&str, &str); 8] = [
    ("youtube", "https://www.youtube.com/results?search_query="), ("wikipedia", "https://en.wikipedia.org/w/index.php?search="),
    ("google", "https://www.google.com/search?q="), ("amazon", "https://www.amazon.com/s?k="), ("github", "https://github.com/search?q="),
    ("reddit", "https://www.reddit.com/search/?q="), ("maps", "https://www.google.com/maps/search/"), ("spotify", "https://open.spotify.com/search/"),
];
fn address(name: &str) -> Option<&'static str> {
    SITES.iter().find(|s| s.0 == name).map(|s| s.1)
}

/// The controls by name, without numbers or places. A small model mixes those up.
pub fn listing(view: &View) -> String {
    let rows: Vec<String> = view.elements.iter().filter(|e| !e.name.is_empty()).map(|e| {
        let state = e.state.replace("value=", "now ");
        format!("- {} ({}{}{state})", e.name, role(&e.role), if state.is_empty() { "" } else { ", " })
    }).collect();
    let mut seen = HashSet::new();
    rows.iter().map(String::as_str).filter(|r| seen.insert(*r)).take(160).collect::<Vec<_>>().join("\n")
}

/// Why a step cannot be done. `missing`: there is no such control, which is Python's Missing.
#[derive(Debug, Clone, PartialEq)]
pub struct Refusal {
    pub missing: bool,
    pub why: String,
}

pub fn plain(text: &str) -> String {
    // the words of the ASCII that is left, without a pattern: this runs over every name on the screen
    let mut out = String::with_capacity(text.len());
    let mut gap = false;
    let mut add = |c: char| {
        if c.is_ascii_alphanumeric() {
            if gap && !out.is_empty() {
                out.push(' ');
            }
            gap = false;
            out.push(c.to_ascii_lowercase());
        } else if c.is_ascii() {
            gap = true;
        }
    };
    if text.is_ascii() { text.chars().for_each(&mut add) } else { text.nfkd().for_each(&mut add) }
    out
}

/// The number of the control the model means. Refuses when that is not certain enough to act on.
pub fn find(name: &str, view: &View, roles: &[&str]) -> std::result::Result<usize, Refusal> {
    let whole = name.trim().to_lowercase();
    let exact = |e: &Element| e.name.trim().to_lowercase() == whole && !whole.is_empty();
    for cells in [false, true] { // "Catalogue (Search)" and "Catalogue (Social)" are two things
        let mut same = view.elements.iter().enumerate().filter(|(_, e)| exact(e) && e.role != "text" && (cells || !["cell", "column", "document"].contains(&e.role.as_str())));
        if let Some((i, _)) = same.clone().find(|(_, e)| roles.contains(&e.role.as_str())).or_else(|| same.next()) { return Ok(i) }
    }
    let name = plain(&re!(r" \((?:[^()]*)\)(?=\n?\z)").replace_all(name, ""));
    let named: Vec<(usize, String)> = view.elements.iter().enumerate().filter(|(_, e)| !e.name.is_empty()).map(|(i, e)| (i, plain(&e.name))).collect();
    let is = |i: usize, roles: &[&str]| roles.contains(&view.elements[i].role.as_str());
    let tries: [&dyn Fn(usize) -> bool; 3] = [&|i| is(i, roles), &|i| !is(i, &["text"]), &|_| true];
    for fits in tries {
        if let Some((i, _)) = named.iter().find(|(i, n)| fits(*i) && *n == name) {
            return Ok(*i);
        }
    }
    let part = format!(" {name} ");
    let near: Vec<&(usize, String)> = named.iter().filter(|(_, n)| !name.is_empty() && format!(" {n} ").contains(&part)).collect();
    if !near.is_empty() && near.iter().all(|x| x.1 == near[0].1) {
        return Ok(near[0].0);
    }
    let mut close: Vec<(f64, usize)> = named.iter().map(|(i, n)| (dive_types::difflib::ratio(&name, n), *i)).collect();
    close.sort_by(|a, b| b.0.total_cmp(&a.0).then(b.1.cmp(&a.1)));
    if close.first().is_some_and(|c| c.0 > 0.8 && (close.len() == 1 || c.0 - close[1].0 > 0.1)) {
        return Ok(close[0].1);
    }
    Err(Refusal { missing: true, why: format!("there is no control called {} in the list", py::repr(&name)) })
}

/// Python's $ also matches before a last line break, and \b is the same.
pub fn saves() -> &'static dive_types::Re {
    re!(r"(?i)^(?:save|apply|submit|publish|post|finish|ok|okay)\b")
}
pub fn asked() -> &'static dive_types::Re {
    re!(r"(?i)\b(?:sav|appl|submit|publish|post|finish|ok|okay|store|keep|confirm|done|upload|draft)")
}
pub fn unsure() -> &'static dive_types::Re {
    re!(r"(?i)^(?:and |but |so |well |oh )*(?:if|when|whenever|unless|once|maybe|suppose)\b")
}
pub fn destroys() -> &'static dive_types::Re {
    re!(r"(?i)\b(?:delete|remove|erase|discard|empty|uninstall|format|clear|wipe)\b")
}
pub fn destroy_asked() -> &'static dive_types::Re {
    re!(r"(?i)delet|remov|eras|discard|empty|uninstall|format|clear|wip(?:e|ing)|get rid|trash|\bbin\b|throw|\brid\b")
}
pub fn question() -> &'static dive_types::Re {
    re!(r"(?i)^(?:(?:hey|ok|okay|so|and)[, ]+)*(?:what|what's|whats|who|who's|how many|how much|is|are|does|did|do i|am i|which|where|when|why)\b")
}
pub fn writes() -> &'static dive_types::Re {
    re!(r"(?i)\b(?:write|compose|poem|draft|reply|answer|story|note|list)\b")
}
pub fn hard_words() -> &'static dive_types::Re {
    re!(r"(?i)\b(?:actually|no wait|wait|never ?mind|forget|instead|rather|don't|do not|not|without|except|but|only|all|every|everything|both|each|then|and|after|before|if|unless|until|to|from|rename|make|archive|move|get rid)\b|,")
}
pub fn taken_back() -> &'static dive_types::Re {
    re!(r"(?i)\b(?:never ?mind|forget (?:it|that|about)|scratch that|cancel that|leave (?:it|that))\b")
}
pub fn sees() -> &'static dive_types::Re {
    re!(r"(?i)\b(?:looking at|look like|looks like|see|picture|image|photo|video|icon|colou?r|draw|drag|drop|script|rename .*files|repeat|times|each|batch|command (?:called|named|for|that)|chart|graph|map|game|screenshot|(?:top|bottom) (?:left|right)|on the (?:left|right)|other (?:screen|monitor))\b")
}

fn found(r: &dive_types::Re, s: &str) -> bool {
    r.is_match(s).unwrap_or(false)
}

/// Needs eyes, or untangling, that this model does not have. Straight to Haiku.
pub fn beyond(command: &str) -> bool {
    found(taken_back(), command) || found(sees(), command)
}

/// More than one plain step, or words that are easy to misread. Worth a moment of thought.
pub fn hard(command: &str, talking: bool) -> bool {
    talking || found(hard_words(), command) || found(question(), command) || command.split_whitespace().count() > 8
}

/// Several steps that hang together. It does the first and forgets the rest, so a Claude does them when there is one.
pub fn long(command: &str) -> bool {
    command.split_whitespace().count() > 14 || re!(r"(?i)\b(?:and then|and|then|but|except|so|because|whichever|whoever|each|every|until|unless|minus|plus|based on)\b|,").find_iter(command).filter(|m| m.is_ok()).count() > 1
}
/// It points back to what was done or said before.
pub fn points_back(command: &str) -> bool {
    found(re!(r"(?i)\b(?:her|him|his|them|their|it|that|those|these|this|one|ones|same|again|also|too|now|then|next|other)\b"), command)
}

/// Why a press on this control goes beyond the command: "save", "destroy", or None.
pub fn unasked(name: &str, role: &str, command: &str) -> Option<&'static str> {
    if found(saves(), name) && !found(asked(), command) && !plain(command).contains(&plain(name)) {
        return Some("save");
    }
    (role == "button" && !command.is_empty() && found(destroys(), name) && !found(destroy_asked(), command)).then_some("destroy")
}

pub fn site(name: &str) -> String {
    re!(r"^(https?://)?(www\.)?|\.(com|org)/?(?=\n?\z)").replace_all(name.to_lowercase().trim(), "").into_owned()
}

/// What goes wrong inside one step: a sentence for the model, or a step that lacks something.
enum Bad {
    No(Refusal),
    Incomplete,
}
impl From<Refusal> for Bad {
    fn from(r: Refusal) -> Bad {
        Bad::No(r)
    }
}
fn no<T>(why: String) -> std::result::Result<T, Bad> {
    Err(Bad::No(Refusal { missing: false, why }))
}
fn need<'a>(s: &'a Value, key: &str) -> std::result::Result<&'a Value, Bad> {
    s.get(key).ok_or(Bad::Incomplete)
}
fn field(s: &Value, key: &str) -> std::result::Result<String, Bad> {
    need(s, key).map(py_str)
}

/// Turns the model's few broad steps into Dive's own actions, one at a time as they arrive. Details and safety are decided here, not by the model.
pub struct Steps<'a, I> {
    src: I,
    view: &'a View,
    command: &'a str,
    talking: bool,
    out: VecDeque<Value>,
    /// a "go" to a known website, waiting to see whether a "search" follows
    held: Option<Value>,
    next: Option<Value>,
    last: Option<usize>,
    flipped: HashSet<usize>,
    /// a press can bring up new controls
    pressed: bool,
    /// another window or page is coming up, so the list of controls no longer counts
    moved: bool,
    done: bool,
    started: bool,
}

pub fn steps<'a, I: Iterator<Item = Result<Value>>>(actions: I, view: &'a View, command: &'a str, talking: bool) -> Steps<'a, I> {
    Steps { src: actions, view, command, talking, out: VecDeque::new(), held: None, next: None, last: None, flipped: HashSet::new(), pressed: false, moved: false, done: false, started: false }
}

impl<I: Iterator<Item = Result<Value>>> Iterator for Steps<'_, I> {
    type Item = Result<Value>;
    fn next(&mut self) -> Option<Result<Value>> {
        if !self.started {
            self.started = true;
            if self.talking && found(unsure(), self.command) {
                // half a condition is never something to act on
                self.done = true;
                return Some(Ok(json!({"a": "hold"})));
            }
        }
        loop {
            if let Some(a) = self.out.pop_front() {
                return Some(Ok(a));
            }
            if self.done {
                return None;
            }
            match self.joined() {
                Ok(Some(s)) => self.step(s),
                Ok(None) => self.done = true,
                Err(e) => {
                    self.done = true;
                    return Some(Err(e));
                }
            }
        }
    }
}

impl<I: Iterator<Item = Result<Value>>> Steps<'_, I> {
    /// "Go to wikipedia.org" and then "search" is one step: the search page has an address of its own.
    fn joined(&mut self) -> Result<Option<Value>> {
        if let Some(s) = self.next.take() {
            return Ok(Some(s));
        }
        loop {
            let Some(mut s) = self.src.next().transpose()? else { return Ok(self.held.take()) };
            let mut before = None;
            match self.held.take() {
                Some(h) if s.get("do") == Some(&json!("search")) => {
                    s = json!({"do": "web", "site": h.get("to"), "text": s.get("text").cloned().unwrap_or(json!(""))});
                }
                held => before = held,
            }
            let holds = s.get("do") == Some(&json!("go")) && address(&site(&s.get("to").map_or("None".into(), py_str))).is_some();
            if holds {
                self.held = Some(s);
                if before.is_some() {
                    return Ok(before);
                }
            } else if before.is_some() {
                self.next = Some(s);
                return Ok(before);
            } else {
                return Ok(Some(s));
            }
        }
    }

    fn step(&mut self, s: Value) {
        if let Err(bad) = self.try_step(&s) {
            self.done = true;
            let a = match bad {
                Bad::No(r) if r.missing && self.pressed => json!({"a": "look"}),
                Bad::No(r) => json!({"a": "bad", "why": r.why}),
                Bad::Incomplete => json!({"a": "bad", "why": format!("the step {} is incomplete", py::head(&py_dumps(&s), 80))}),
            };
            self.out.push_back(a);
        }
    }

    fn try_step(&mut self, s: &Value) -> std::result::Result<(), Bad> {
        let view = self.view;
        if !s.is_object() {
            return Err(Bad::Incomplete);
        }
        if s.get("on").is_some_and(|v| !v.is_null()) && self.moved {
            self.done = true;
            self.out.push_back(json!({"a": "look"}));
            return Ok(());
        }
        let mut s = s.clone();
        if s.get("do") == Some(&json!("window")) {
            let title = plain(&field(&s, "title")?);
            if !title.is_empty() && plain(&view.title).contains(&title) {
                return Ok(()); // it is already in front
            }
            let tab = view.elements.iter().find(|e| (e.role == "tab" || e.role == "tabitem") && !title.is_empty() && plain(&e.name).contains(&title));
            if let Some(tab) = tab {
                s = json!({"do": "press", "on": tab.name});
            }
        }
        let named = re!(r"(?i)\b(youtube|wikipedia|google|amazon|github|reddit|maps|spotify)\b").captures(self.command).ok().flatten().map(|c| c[1].to_string());
        if let Some(named) = named
            && s.get("do") == Some(&json!("search")) && !plain(&view.title).contains(&named.to_lowercase()) {
                s = json!({"do": "web", "site": named, "text": need(&s, "text")?}); // they named a website, not this window's own search
            }
        if s.get("do") == Some(&json!("fill")) && self.last.is_some() && Some(find(&field(&s, "on")?, view, &[])?) == self.last
            && self.last.and_then(|i| view.elements.get(i)).is_some_and(|e| !["edit", "document", "combobox"].contains(&e.role.as_str())) {
            s = json!({"do": "type", "text": need(&s, "text")?}); // it opened a box to type in, such as the name of a new folder
        }
        for a in one_step(&s, view)? {
            let id = a.get("id").and_then(Value::as_u64).map(|i| i as usize);
            let e: Option<&Element> = id.and_then(|i| view.elements.get(i));
            let (name, kind) = e.map_or(("", ""), |e| (e.name.as_str(), e.role.as_str()));
            let act = a.get("a").and_then(Value::as_str).unwrap_or("").to_string();
            if act == "click" && ["checkbox", "switch", "radio", "combobox"].contains(&kind)
                && !self.flipped.insert(id.unwrap_or(0)) {
                    continue; // twice is the same as not at all
                }
            if found(question(), self.command) && !["say", "look", "done", "hold"].contains(&act.as_str()) {
                continue; // a question changes nothing
            }
            let extra = if act == "click" { unasked(name, kind, self.command) } else { None };
            if extra == Some("destroy") {
                return no(format!("{} destroys something and the user did not ask for that", py::repr(name)));
            }
            if self.talking && act == "type" && truthy(a.get("text")) && !found(writes(), self.command) {
                let said: HashSet<String> = plain(self.command).split_whitespace().map(Into::into).collect();
                if !plain(&py_str(&a["text"])).split_whitespace().any(|w| said.contains(w)) {
                    self.done = true;
                    self.out.push_back(json!({"a": "done"})); // it made up words the user has not said yet
                    return Ok(());
                }
            }
            if extra == Some("save") {
                continue; // nobody asked for that
            }
            self.moved = self.moved || ["open", "url", "focus"].contains(&act.as_str());
            self.pressed = self.pressed || act == "click";
            self.last = if act == "click" { id } else { None };
            self.out.push_back(a);
        }
        Ok(())
    }
}

fn one_step(s: &Value, view: &View) -> std::result::Result<Vec<Value>, Bad> {
    let raw = s.get("do").cloned().unwrap_or(Value::Null);
    let act = match raw.as_str() { Some("click") => "press", Some("switch") => "set", Some("select") => "press", Some(x) => x, None => "" };
    let text = s.get("text").map_or(String::new(), py_str);
    let on = |roles: &[&str]| -> std::result::Result<usize, Bad> { Ok(find(&field(s, "on")?, view, roles)?) };
    Ok(match act {
        "done" | "look" | "hold" => vec![json!({"a": act})],
        "say" => vec![json!({"a": "say", "text": text})],
        "press" => {
            let mut a = json!({"a": "click", "id": on(&[])?});
            if truthy(s.get("double")) { a["count"] = json!(2) }
            if truthy(s.get("right")) { a["button"] = json!("right") }
            vec![a]
        }
        "fill" | "search" | "message" => {
            let i = on(&["edit", "document", "combobox"])?;
            if ["button", "checkbox", "link", "tab", "tabitem"].contains(&view.elements[i].role.as_str()) {
                return no(format!("{} is not a field", py_repr(need(s, "on")?)));
            }
            let mut out = vec![json!({"a": "type", "id": i, "text": text, "clear": true})];
            if act == "search" {
                out.push(json!({"a": "key", "k": "enter"}));
            }
            if act == "message" && s.get("send") != Some(&Value::Bool(false)) {
                out.push(json!({"a": "key", "k": "enter", "risk": format!("Send “{}”", py::head(&text, 80))}));
            }
            out
        }
        "set" => {
            let i = on(&["checkbox", "switch", "radio"])?;
            let want = ["on", "true"].contains(&field(s, "to")?.to_lowercase().as_str());
            let state = view.elements[i].state.as_str();
            if (state == "on" || state == "off") && (state == "on") == want { vec![] } else { vec![json!({"a": "click", "id": i})] }
        }
        "choose" => {
            let i = on(&["combobox"])?;
            vec![json!({"a": "click", "id": i}), json!({"a": "type", "text": field(s, "option")?}), json!({"a": "key", "k": "enter"})]
        }
        "web" => {
            let name = field(s, "site")?.to_lowercase().trim().to_string();
            let base = address(&site(&name)).map(String::from).unwrap_or_else(|| {
                format!("{}{}", SITES[2].1, http::quote_plus(&if name.contains('.') { format!("site:{name} ") } else { format!("{name} ") }))
            });
            vec![json!({"a": "url", "u": base + &http::quote_plus(&text)})]
        }
        "go" => vec![json!({"a": "url", "u": field(s, "to")?})],
        "open" => vec![json!({"a": "open", "app": field(s, "app")?})],
        "window" => vec![json!({"a": "focus", "title": field(s, "title")?})],
        "move" => {
            let title = field(s, "title")?;
            let screen = need(s, "screen")?;
            let n = match screen {
                Value::Number(n) => n.as_i64().or_else(|| n.as_f64().map(|x| x as i64)).ok_or(Bad::Incomplete)?,
                Value::Bool(b) => *b as i64,
                Value::String(t) => match t.trim().parse() {
                    Ok(n) => n,
                    Err(_) => return no(format!("invalid literal for int() with base 10: {}", py::repr(t))),
                },
                _ => return Err(Bad::Incomplete),
            };
            vec![json!({"a": "move", "title": title, "screen": n})]
        }
        "type" => vec![json!({"a": "type", "text": text})],
        "key" => vec![json!({"a": "key", "k": field(s, "keys")?.to_lowercase()})],
        "scroll" => vec![json!({"a": "scroll", "dy": if s.get("to") == Some(&json!("up")) { 7 } else { -7 }})],
        _ => return no(format!("there is no step called {}", py_repr(&raw))),
    })
}

// --- the conversation --------------------------------------------------------

/// One message of the talk so far.
#[derive(Clone, Debug, PartialEq)]
pub struct Msg {
    /// "user" or "assistant"
    pub role: &'static str,
    pub content: String,
    pub pictures: Vec<String>,
}

pub(crate) fn without_lists(content: &str) -> &str {
    content.split("\nActive window:").next().unwrap_or(content)
}

/// What differs between the models behind HTTP.
pub trait Flavor: Send + Sync + Sized + 'static {
    const BROAD: bool = false;
    const NEEDS_END: bool = false;
    const KIND: &'static str;
    fn model(&self) -> String;
    /// Whether it is still the one that is chosen.
    fn current(&self) -> bool {
        true
    }
    /// Why nobody can be asked at all.
    fn error(&self) -> Option<String>;
    /// How this model's trouble is reported: Down lets another one take over.
    fn fault(why: String) -> Fault;
    fn url(&self) -> String;
    fn headers(&self) -> Result<Vec<(&'static str, String)>>;
    /// New headers after a 401, where signing in can go stale.
    fn renewed(&self, _sent: &[(&'static str, String)]) -> Result<Option<Vec<(&'static str, String)>>> {
        Ok(None)
    }
    fn refused(&self, status: u16, raw: &[u8]) -> Fault;
    /// The text in one piece of the stream. `ended`: the model said it is done.
    fn words(&self, d: &Value, ended: &mut bool) -> Result<Option<String>>;
    /// Whether a request may go out now, and the note that it did.
    fn count(&self) -> Result {
        Ok(())
    }
    /// The request, and how long to wait for the first word and for all of it. The history ends with the question.
    fn request(&self, chat: &Settings, history: &[Msg], text: &str, pictures: &[String], think: bool) -> (Value, f64, f64);
}

/// What a conversation was set up with.
#[derive(Clone)]
pub struct Settings {
    pub prompt: String,
    pub first_word: Option<f64>,
    pub whole: f64,
    /// every question stands alone, for the small ones beside the talk
    pub alone: bool,
}

/// One request on its way.
struct Turn {
    over: AtomicBool,
    socket: Mutex<Option<TcpStream>>,
    queue: Queue<Piece>,
}
#[derive(Clone)]
enum Piece {
    Words(String),
    End,
    Broke(Fault),
}

struct Reading {
    turn: Arc<Turn>,
    patience: f64,
    whole: f64,
    /// set with the first call for words
    start: Option<Instant>,
    failed: bool,
}

#[derive(Default)]
struct State {
    history: Vec<Msg>,
    turns: usize,
    used: f64,
    /// what has been handed out of the reply under way
    read: String,
    reading: Option<Reading>,
}

struct Inner<F> {
    flavor: F,
    settings: Mutex<Settings>,
    state: Mutex<State>,
    /// the connection that stays open for the next question
    link: Mutex<Option<http::Conn>>,
}

/// A conversation with a model behind HTTP.
pub struct Chat<F: Flavor> {
    inner: Arc<Inner<F>>,
}

impl<F: Flavor> Chat<F> {
    pub(crate) fn with(flavor: F, settings: Settings) -> Self {
        let state = State { used: dive_types::now(), ..Default::default() };
        Chat { inner: Arc::new(Inner { flavor, settings: Mutex::new(settings), state: Mutex::new(state), link: Mutex::new(None) }) }
    }
    pub fn flavor(&self) -> &F {
        &self.inner.flavor
    }
    pub(crate) fn settings(&self) -> Settings { self.inner.settings.lock().clone() }
    /// What is sent along: `messages()` in Python.
    pub fn history(&self) -> Vec<Msg> {
        self.inner.state.lock().history.clone()
    }
    pub fn set_history(&self, history: Vec<Msg>) {
        self.inner.state.lock().history = history;
    }
    /// For long answers such as research: seconds to the first word and for the whole.
    pub fn set_patience(&self, first_word: f64, whole: f64) {
        let mut s = self.inner.settings.lock();
        (s.first_word, s.whole) = (Some(first_word), whole);
    }
    /// Every question stands alone from now on.
    pub fn alone(self) -> Self {
        self.inner.settings.lock().alone = true;
        self
    }
    /// Why nobody can be asked, such as a missing key.
    pub fn error(&self) -> Option<String> {
        self.inner.flavor.error()
    }
}

impl<F: Flavor> Inner<F> {
    /// Runs in a thread. Puts text on the queue, then the end or an error.
    fn fetch(&self, body: String, turn: &Turn, first_word: Option<f64>) {
        match self.answer(&body, turn, first_word) {
            Ok(()) => turn.queue.put(Piece::End),
            Err(e) => turn.queue.put(Piece::Broke(e)),
        }
    }

    fn answer(&self, body: &str, turn: &Turn, first_word: Option<f64>) -> Result {
        let unreachable = |e: io::Error| F::fault(format!("The model could not be reached ({})", http::kind_of(&e)));
        let url = http::Url::parse(&self.flavor.url()).map_err(unreachable)?;
        let timeout = Duration::from_secs_f64(first_word.unwrap_or(THINKING) + 1.0);
        let mut headers = self.flavor.headers()?;
        let mut attempt = 0;
        let (mut conn, head) = loop {
            let kept = self.link.lock().take();
            let mut conn = match kept {
                Some(c) => c,
                None => http::Conn::open(&url, timeout).map_err(unreachable)?,
            };
            {
                let mut socket = turn.socket.lock();
                *socket = conn.socket().ok();
                if turn.over.load(Ordering::SeqCst) {
                    return Ok(()); // nobody needs it any more
                }
            }
            match conn.request("POST", &url.path, &headers, body.as_bytes()) {
                Ok(head) => {
                    if head.status == 401 && attempt == 0
                        && let Some(renewed) = self.flavor.renewed(&headers)? {
                            headers = renewed;
                            attempt = 1;
                            continue;
                        }
                    break (conn, head);
                }
                // an idle connection that was closed meanwhile
                Err(e) => {
                    if attempt > 0 || http::timed_out(&e) || turn.over.load(Ordering::SeqCst) {
                        return Err(unreachable(e));
                    }
                    attempt = 1;
                }
            }
        };
        if head.status != 200 {
            let mut raw = Vec::new();
            conn.body(&head).take(20_000).read_to_end(&mut raw).map_err(unreachable)?;
            return Err(self.flavor.refused(head.status, &raw));
        }
        let mut ended = false;
        {
            let mut lines = conn.body(&head);
            let mut line = Vec::new();
            loop {
                line.clear();
                if lines.read_until(b'\n', &mut line).map_err(unreachable)? == 0 {
                    break;
                }
                if line.starts_with(b"data: {") {
                    let d: Value = serde_json::from_slice(&line[6..]).map_err(|_| F::fault("The model could not be reached (JSONDecodeError)".into()))?;
                    if let Some(text) = self.flavor.words(&d, &mut ended)?.filter(|t| !t.is_empty()) {
                        turn.queue.put(Piece::Words(text));
                    }
                }
            }
        }
        if F::NEEDS_END && !ended {
            return Err(F::fault("The answer broke off".into()));
        }
        let mut socket = turn.socket.lock();
        *socket = None;
        if !turn.over.load(Ordering::SeqCst) && conn.reusable() {
            *self.link.lock() = Some(conn);
        }
        Ok(())
    }

    /// Closes the last exchange. Words nobody read never happened, as far as the model is told.
    fn cancel(&self, state: &mut State) {
        let Some(reading) = state.reading.take() else { return };
        {
            let socket = reading.turn.socket.lock();
            reading.turn.over.store(true, Ordering::SeqCst);
            if let Some(s) = socket.as_ref() {
                let _ = s.shutdown(Shutdown::Both);
            }
        }
        let read = state.read.trim();
        if !read.is_empty() {
            let content = read.to_string();
            state.history.push(Msg { role: "assistant", content, pictures: vec![] });
        } else {
            state.history.pop();
        }
    }
}

impl<F: Flavor> Brain for Chat<F> {
    fn kind(&self) -> &str {
        F::KIND
    }
    fn label(&self) -> String {
        self.inner.flavor.model()
    }
    fn model(&self) -> String {
        self.inner.flavor.model()
    }
    fn broad(&self) -> bool {
        F::BROAD
    }
    fn needs_end(&self) -> bool {
        F::NEEDS_END
    }
    fn alive(&self) -> bool {
        self.inner.flavor.current()
    }
    fn turns(&self) -> usize {
        self.inner.state.lock().turns
    }
    fn used(&self) -> f64 {
        self.inner.state.lock().used
    }
    fn warm(&self, _seconds: f64) -> bool {
        self.inner.flavor.error().is_none()
    }

    fn ask(&self, text: &str, pictures: &[String], think: bool, _check: Check) -> Result {
        let inner = &self.inner;
        if let Some(why) = inner.flavor.error() {
            return Err(F::fault(why));
        }
        let settings = inner.settings.lock().clone();
        let mut state = inner.state.lock();
        inner.cancel(&mut state);
        inner.flavor.count()?;
        if settings.alone {
            state.history.clear();
        }
        state.turns += 1;
        state.used = dive_types::now();
        state.read.clear();
        let keeps = if F::BROAD { vec![] } else { pictures.to_vec() };
        state.history.push(Msg { role: "user", content: text.to_string(), pictures: keeps });
        let (body, patience, whole) = inner.flavor.request(&settings, &state.history, text, pictures, think);
        let turn = Arc::new(Turn { over: AtomicBool::new(false), socket: Mutex::new(None), queue: Queue::default() });
        state.reading = Some(Reading { turn: turn.clone(), patience, whole, start: None, failed: false });
        let (inner, body, first_word) = (inner.clone(), body.to_string(), settings.first_word);
        std::thread::spawn(move || inner.fetch(body, &turn, first_word));
        Ok(())
    }

    fn next(&self, check: Check) -> Result<Option<String>> {
        let (turn, patience, whole, start) = {
            let mut state = self.inner.state.lock();
            let Some(r) = state.reading.as_mut().filter(|r| !r.failed) else { return Ok(None) };
            let start = *r.start.get_or_insert_with(Instant::now);
            (r.turn.clone(), r.patience, r.whole, start)
        };
        let dead = |state: &mut State| {
            if let Some(r) = state.reading.as_mut().filter(|r| Arc::ptr_eq(&r.turn, &turn)) {
                r.failed = true;
            }
        };
        loop {
            if let Err(e) = check() {
                dead(&mut self.inner.state.lock());
                return Err(e);
            }
            let piece = turn.queue.get(TICK, |_| false);
            if turn.over.load(Ordering::SeqCst) {
                return Ok(None); // dropped while we waited
            }
            let mut state = self.inner.state.lock();
            let fail = |state: &mut State, e: Fault| {
                dead(state);
                Err(e)
            };
            match piece {
                None => {
                    if start.elapsed().as_secs_f64() > if state.read.is_empty() { patience } else { whole } {
                        return fail(&mut state, F::fault("The model did not answer in time".into()));
                    }
                }
                Some(Piece::Words(x)) => {
                    state.read.push_str(&x);
                    return Ok(Some(x));
                }
                Some(Piece::Broke(e)) => return fail(&mut state, e),
                Some(Piece::End) => {
                    if state.read.trim().is_empty() {
                        return fail(&mut state, F::fault("The model gave an empty answer".into()));
                    }
                    self.inner.cancel(&mut state);
                    return Ok(None);
                }
            }
        }
    }

    fn cancel(&self) -> Result {
        self.inner.cancel(&mut self.inner.state.lock());
        Ok(())
    }

    fn close(&self) {
        self.inner.cancel(&mut self.inner.state.lock());
        *self.inner.link.lock() = None;
    }
}

impl<F: Flavor> Drop for Chat<F> {
    fn drop(&mut self) {
        self.close();
    }
}

// --- Nemotron ------------------------------------------------------------------

/// when each request of the last minute went out, for all conversations
static SENT: Mutex<Vec<Instant>> = Mutex::new(Vec::new());

/// Whether another request fits in this minute, with some kept free.
pub fn room(keep: usize) -> bool {
    let mut sent = SENT.lock();
    sent.retain(|t| t.elapsed() < Duration::from_secs(60));
    sent.len() + keep < PER_MINUTE
}

pub struct Small {
    pub key: Key,
    pub url: String,
    /// more fields for the request
    pub options: dive_types::Map<String, Value>,
    error: Option<String>,
}

pub type Nemotron = Chat<Small>;

/// What a Nemotron conversation can be given. Default: the real one.
pub struct Options {
    pub prompt: Option<String>,
    pub first_word: Option<f64>,
    pub whole: f64,
    pub options: dive_types::Map<String, Value>,
    pub key: Key,
    pub url: String,
}
impl Default for Options {
    fn default() -> Self {
        Self { prompt: None, first_word: None, whole: WHOLE, options: Default::default(), key: Arc::new(keystore::load), url: format!("https://{HOST}{PATH}") }
    }
}

impl Chat<Small> {
    pub fn new(o: Options) -> Self {
        let error = (o.key)().is_empty().then(|| "There is no OpenRouter key yet".to_string());
        let flavor = Small { key: o.key, url: o.url, options: o.options, error };
        Chat::with(flavor, Settings { prompt: o.prompt.unwrap_or_else(prompt), first_word: o.first_word, whole: o.whole, alone: false })
    }
    /// Old lists of controls are stale and would only confuse it, so earlier messages keep just their words.
    pub fn messages(&self) -> Vec<Value> {
        messages(&self.inner.settings.lock().prompt, &self.inner.state.lock().history)
    }
}

pub fn messages(prompt: &str, history: &[Msg]) -> Vec<Value> {
    let (old, last) = history.split_at(history.len().saturating_sub(1));
    let old = &old[old.len().saturating_sub(RECENT)..];
    let skip = old.iter().position(|m| m.role == "user").unwrap_or(old.len());
    let row = |m: &Msg, short: bool| json!({"role": m.role, "content": if short && m.role == "user" { without_lists(&m.content) } else { &m.content }});
    [json!({"role": "system", "content": prompt})].into_iter().chain(old[skip..].iter().map(|m| row(m, true))).chain(last.iter().map(|m| row(m, false))).collect()
}

/// The text in one piece of a chat completions stream.
pub(crate) fn delta(d: &Value) -> Result<Option<String>> {
    if truthy(d.get("error")) {
        return Err(Fault::Down("The model stopped answering".into()));
    }
    Ok(d["choices"][0]["delta"]["content"].as_str().map(Into::into))
}

pub(crate) fn refused(status: u16) -> Fault {
    Fault::Down(match status {
        401 => "The OpenRouter key was not accepted".into(),
        402 => "The OpenRouter key has no credit left".into(),
        429 => "The model is over its limit".into(),
        s => format!("The model is unavailable ({s})"),
    })
}

pub(crate) fn key_headers(key: &Key) -> Vec<(&'static str, String)> {
    vec![("Authorization", format!("Bearer {}", key())), ("Content-Type", "application/json".into())]
}

impl Flavor for Small {
    const BROAD: bool = true;
    const KIND: &'static str = "small";
    fn model(&self) -> String {
        "nemotron".into()
    }
    fn error(&self) -> Option<String> {
        self.error.clone()
    }
    fn fault(why: String) -> Fault {
        Fault::Down(why)
    }
    fn url(&self) -> String {
        self.url.clone()
    }
    fn headers(&self) -> Result<Vec<(&'static str, String)>> {
        Ok(key_headers(&self.key))
    }
    fn refused(&self, status: u16, _raw: &[u8]) -> Fault {
        refused(status)
    }
    fn words(&self, d: &Value, _ended: &mut bool) -> Result<Option<String>> {
        delta(d)
    }
    fn count(&self) -> Result {
        if !room(0) {
            return Err(Fault::Down("Nemotron's free limit for this minute is reached".into()));
        }
        SENT.lock().push(Instant::now());
        Ok(())
    }
    fn request(&self, chat: &Settings, history: &[Msg], _text: &str, _pictures: &[String], think: bool) -> (Value, f64, f64) {
        let reasoning = if think { json!({"max_tokens": 250}) } else { json!({"enabled": false}) };
        let mut body = json!({"model": MODEL, "stream": true, "max_tokens": 1000, "temperature": 0, "reasoning": reasoning});
        body["messages"] = Value::Array(messages(&chat.prompt, history)); // moved in: json!() would copy it all
        if let Some(b) = body.as_object_mut() {
            b.extend(self.options.clone());
        }
        (body, chat.first_word.unwrap_or(if think { THINKING } else { FIRST_WORD }), chat.whole)
    }
}
