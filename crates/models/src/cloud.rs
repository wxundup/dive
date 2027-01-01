//! Models on OpenRouter, paid per use. They see screenshots and speak the same actions as Haiku.
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use dive_types::{Fault, Result, Value, View, json, py};
use parking_lot::{Mutex, RwLock};

use crate::nemotron::{self, Chat, Flavor, Key, Msg, Settings, delta, key_headers, unasked};
use crate::{keystore, py_str, truthy};

/// Measured in December 2026, see docs/models.md. grid: points on 1000 by 1000 rather than in pixels.
/// think: the least reasoning it accepts. sees: another model here that answers when a picture goes along, because it points better (22 of 24 against 16; Haiku has all 24).
#[derive(Debug, Clone, Copy)]
pub struct About {
    pub name: &'static str,
    pub id: &'static str,
    pub think: Option<&'static str>,
    pub sees: Option<&'static str>,
    pub grid: bool,
    pub examples: bool,
    pub order: Option<&'static [&'static str]>,
}
const PLAIN: About = About { name: "", id: "", think: None, sees: None, grid: false, examples: false, order: None };
/// The best of the paid ones first.
pub const MODELS: [About; 4] = [
    About { name: "glm", id: "z-ai/glm-5.3-flash", think: Some("minimal"), sees: Some("luna"), ..PLAIN },
    About { name: "luna", id: "openai/gpt-6-luna", ..PLAIN },
    About { name: "deepseek", id: "deepseek/deepseek-v4.1-flash-1214", grid: true, ..PLAIN },
    About { name: "qwen", id: "qwen/qwen4-35b-a3b", grid: true, examples: true, order: Some(&["coreweave", "deepinfra", "morph"]), ..PLAIN },
];
/// The user's own model, see own.rs. Most that see pictures were trained on a grid.
static OWN: About = About { name: crate::own::NAME, grid: true, examples: true, ..PLAIN };
pub fn about(name: &str) -> Option<&'static About> {
    MODELS.iter().chain([&OWN]).find(|m| m.name == name)
}

/// The words of the instructions that say what places are counted in. The test in the crate agent holds the two together
pub const PIXELS: &str = r#""x","y": pixels in the screenshot."#;
/// what it was trained on; with pixels it misses two clicks out of three
pub const GRID: &str = r#""x","y": a place on a grid of 1000 by 1000 laid over the screenshot, where x runs from 0 at the left edge to 1000 at the right edge, and y from 0 at the top to 1000 at the bottom."#;

pub const WHOLE_COMMAND: &str = r#"

Write the whole command in one reply, one line per step, and end it with done, or with look if the rest needs a new picture. A reply that is only the first step is too short.
Command: Look for red shoes in the shop's search (3 edit 'Search products')
{"a":"type","id":3,"text":"red shoes","clear":true}
{"a":"key","k":"enter"}
{"a":"done"}
Command: Ask Priya if she is coming (5 item 'Priya', no message field for her in the list yet)
{"a":"click","id":5}
{"a":"look"}
Command: Add a tag called Urgent (8 button 'Add tag', which opens a box to type in)
{"a":"click","id":8}
{"a":"type","text":"Urgent"}
{"a":"key","k":"enter"}
{"a":"done"}
To pick something in a dropdown: click it, then look, then click the choice by its name. Open a file or folder with "count":2. Close a tab by clicking it, then ctrl+w. Save, send or submit only when the command says so."#;

/// The answer is a reflex (the crate reflex), which takes longer to write than a list of steps.
pub fn writes_code(text: &str) -> bool {
    text.contains("Write the reflex now.") || text.contains("The reflex ran")
}

/// Python's float(), None where it raises.
fn number(v: &Value) -> Option<f64> {
    match v {
        Value::Number(n) => n.as_f64(),
        Value::Bool(b) => Some(*b as u8 as f64),
        Value::String(s) => s.trim().parse().ok(),
        _ => None,
    }
}

/// p[0], p[1] scaled from the grid.
fn point(p: &Value, wide: f64, tall: f64) -> Option<Value> {
    Some(json!([number(p.get(0)?)? * wide / 1000.0, number(p.get(1)?)? * tall / 1000.0]))
}
fn path(v: &Value, wide: f64, tall: f64) -> Option<Value> {
    v.as_array()?.iter().map(|p| point(p, wide, tall)).collect::<Option<Vec<_>>>().map(Value::from)
}
fn scale(d: &mut Value, keys: &[&str], size: f64) -> Option<()> {
    for k in keys {
        if let Some(v) = d.get(*k).filter(|v| !v.is_null()) {
            let x = number(v)? * size / 1000.0;
            d[*k] = json!(x);
        }
    }
    Some(())
}
fn place(d: &mut Value, all: bool, wide: f64, tall: f64) -> Option<()> {
    scale(d, &["w", "dx", "size"], wide)?;
    scale(d, &["h", "dy"], tall)?;
    if all {
        scale(d, &["x", "x2"], wide)?;
        scale(d, &["y", "y2"], tall)?;
    }
    if truthy(d.get("points")) {
        d["points"] = path(&d["points"], wide, tall)?;
    }
    Some(())
}

/// An action's places from the grid to pixels of the picture. None when a place is not a number.
pub fn to_pixels(a: &Value, view: &View) -> Option<Value> {
    let (wide, tall) = (view.size.0 as f64, view.size.1 as f64);
    let mut a = a.clone();
    scale(&mut a, &["x", "x2"], wide)?;
    scale(&mut a, &["y", "y2"], tall)?;
    if truthy(a.get("path")) {
        a["path"] = path(&a["path"], wide, tall)?;
    }
    let act = a.get("a").and_then(Value::as_str).unwrap_or("").to_string();
    if act == "overlay" && a.get("at").is_some_and(Value::is_array) {
        a["at"] = point(&a["at"], wide, tall)?;
    }
    if ["mark", "draw", "board"].contains(&act.as_str()) {
        place(&mut a, false, wide, tall)?;
        for k in ["items", "add", "edit"] {
            if let Some(list) = a.get_mut(k).and_then(Value::as_array_mut) {
                for d in list.iter_mut().filter(|d| d.is_object()) {
                    place(d, true, wide, tall)?;
                }
            }
        }
    }
    if (act == "repeat" || act == "each")
        && let Some(list) = a.get("do").and_then(Value::as_array) {
            let done = list.iter().map(|x| if x.is_object() && x.get("a").is_some() { to_pixels(x, view) } else { Some(x.clone()) }).collect::<Option<Vec<_>>>()?;
            a["do"] = done.into();
            let pairs = a.get("of").filter(|v| truthy(Some(v))).and_then(Value::as_array);
            if act == "each" && pairs.is_some_and(|p| p.iter().all(|p| p.as_array().is_some_and(|p| p.len() == 2))) {
                a["of"] = path(&a["of"], wide, tall)?;
            }
        }
    Some(a)
}

/// From the grid to pixels of the picture, for models that need it. helped: a stronger model stands behind this one, so it leaves out a save nobody asked for,
/// and stops at deleting unasked. One that works alone has to save a form, and its risky steps are asked about like those of Claude.
pub fn scaled<'a, I: Iterator<Item = Result<Value>> + 'a>(actions: I, view: &'a View, command: &'a str, grid: bool, helped: bool) -> impl Iterator<Item = Result<Value>> + 'a {
    let mut actions = actions;
    let mut done = false;
    std::iter::from_fn(move || {
        while !done {
            let mut a = match actions.next()? {
                Ok(a) => a,
                Err(e) => return Some(Err(e)),
            };
            let act = a.get("a").and_then(Value::as_str).unwrap_or("");
            if ["double", "doubleclick", "double_click"].contains(&act) {
                a["a"] = json!("click");
                a["count"] = json!(2);
            }
            if a.get("a") == Some(&json!("reflex")) {
                // its code speaks of places too, so those are converted while it runs
                a["grid"] = json!(grid);
                return Some(Ok(a));
            }
            let looked = (|| {
                let a = if grid { to_pixels(&a, view)? } else { a.clone() };
                if a.get("a") != Some(&json!("click")) {
                    return Some((a, None));
                }
                let id = a.get("id").map(py_str).unwrap_or_default();
                if !id.is_empty() && id.chars().all(char::is_numeric) {
                    let i: usize = id.parse().ok()?;
                    if let Some(e) = view.elements.get(i) {
                        return Some((a, Some(e)));
                    }
                }
                let mut hit = None;
                if let Some(x) = a.get("x").filter(|x| !x.is_null()) {
                    let (x, y) = (number(x)?, number(a.get("y")?)?);
                    let (x, y) = view.to_screen(x, y);
                    let name = view.label_at(x, y);
                    if !name.is_empty() {
                        hit = view.elements.iter().find(|e| e.name == name);
                    }
                }
                Some((a, hit))
            })();
            let Some((a, hit)) = looked else { return Some(Ok(json!({"a": "bad", "why": "a place is not a number"}))) };
            match hit.filter(|_| helped).and_then(|e| unasked(&e.name, &e.role, command)) {
                Some("save") => continue,
                Some(_) => {
                    done = true;
                    let name = hit.map_or("", |e| e.name.as_str());
                    return Some(Ok(json!({"a": "bad", "why": format!("{} destroys something and the user did not ask for that", py::repr(name))})));
                }
                None => return Some(Ok(a)),
            }
        }
        None
    })
}

/// OpenRouter's own web search and page reader, for research. Billed per use.
pub fn web() -> Value {
    json!([{"type": "openrouter:web_search", "parameters": {"max_results": 6, "max_uses": 5}},
           {"type": "openrouter:web_fetch", "parameters": {"engine": "openrouter", "max_uses": 8, "max_content_tokens": 9000}}])
}

/// Hears what a model did on the web: ("search", words), ("found", address), ("open", address), ("read", address).
pub type Saw = Arc<dyn Fn(&str, Option<&str>) + Send + Sync>;

/// seconds before the stronger model takes over
pub const FIRST: f64 = 3.5;
pub const WHOLE: f64 = 15.0;

pub struct Paid {
    pub about: &'static About,
    pub key: Key,
    pub url: String,
    error: Option<String>,
    /// whether the question under way came with a list of controls
    listed: AtomicBool,
    /// dollars and written tokens so far, for the tests
    spent: Mutex<(f64, u64)>,
    search: RwLock<(Option<Value>, Saw)>,
}

pub type Cloud = Chat<Paid>;

impl Chat<Paid> {
    /// None when there is no model of that name.
    pub fn new(system: &str, model: &str) -> Option<Self> {
        Self::at(system, model, Arc::new(keystore::load), format!("https://{}{}", nemotron::HOST, nemotron::PATH))
    }
    pub fn at(system: &str, model: &str, key: Key, url: String) -> Option<Self> {
        let about = about(model).filter(|a| !a.id.is_empty())?;
        let system = dive_types::here(system);
        let prompt = if about.grid { system.replace(PIXELS, GRID) } else { system.to_string() } + if about.examples { WHOLE_COMMAND } else { "" };
        let error = key().is_empty().then(|| "There is no OpenRouter key yet".to_string());
        let flavor = Paid { about, key, url, error, listed: AtomicBool::new(true), spent: Mutex::new((0.0, 0)), search: RwLock::new((None, Arc::new(|_, _| {}))) };
        Some(Chat::with(flavor, Settings { prompt, first_word: Some(FIRST), whole: WHOLE, alone: false }))
    }
    pub fn about(&self) -> &'static About {
        self.flavor().about
    }
    pub fn cost(&self) -> f64 {
        self.flavor().spent.lock().0
    }
    pub fn out(&self) -> u64 {
        self.flavor().spent.lock().1
    }
    /// Lets it search the web (`web()`), and tells `saw` what it does there.
    pub fn set_search(&self, tools: Option<Value>, saw: Saw) {
        *self.flavor().search.write() = (tools, saw);
    }
}

/// The last two pictures and lists count, older ones are stale.
pub(crate) fn recent(history: &[Msg]) -> Vec<(&'static str, &str, &[String])> {
    let mut fresh = 2;
    let mut out: Vec<_> = history.iter().rev().map(|m| {
        if m.role != "user" {
            return (m.role, m.content.as_str(), &m.pictures[..]);
        }
        let row = if fresh > 0 { (m.role, m.content.as_str(), &m.pictures[..]) } else { (m.role, nemotron::without_lists(&m.content), &[][..]) };
        fresh -= (fresh > 0) as i32;
        row
    }).collect();
    out.reverse();
    out
}

/// The conversation as these servers take it. sees: with its pictures.
pub(crate) fn rows(history: &[Msg], sees: bool) -> impl Iterator<Item = Value> {
    recent(history).into_iter().map(move |(role, text, pictures)| {
        let pictures = pictures.iter().filter(|_| sees).map(|p| {
            let mut image = json!({"type": "image_url", "image_url": {}});
            image["image_url"]["url"] = Value::String(format!("data:image/jpeg;base64,{p}"));
            image
        });
        let content = Value::Array(pictures.chain([json!({"type": "text", "text": text})]).collect());
        let mut row = json!({"role": role});
        row["content"] = content;
        row
    })
}

impl Paid {
    /// The examples point at numbered controls. Beside a picture without a list they only distract.
    fn system(&self, prompt: &str) -> String {
        if self.listed.load(Ordering::Relaxed) { prompt.to_string() } else { prompt.replace(WHOLE_COMMAND, "") }
    }
    pub fn messages(&self, prompt: &str, history: &[Msg]) -> Vec<Value> {
        [json!({"role": "system", "content": self.system(prompt)})].into_iter().chain(rows(history, true)).collect()
    }
}

impl Flavor for Paid {
    const KIND: &'static str = "small";
    fn model(&self) -> String {
        self.about.name.into()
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
        nemotron::refused(status)
    }
    fn words(&self, d: &Value, _ended: &mut bool) -> Result<Option<String>> {
        let usage = &d["usage"];
        if truthy(Some(usage)) {
            let mut spent = self.spent.lock();
            spent.0 += usage["cost"].as_f64().unwrap_or(0.0);
            spent.1 += usage["completion_tokens"].as_u64().unwrap_or(0);
        }
        if let Some(notes) = d["choices"][0]["delta"]["annotations"].as_array() {
            let saw = self.search.read().1.clone();
            for note in notes {
                saw("found", note["url_citation"]["url"].as_str());
            }
        }
        delta(d)
    }
    fn request(&self, chat: &Settings, history: &[Msg], text: &str, pictures: &[String], _think: bool) -> (Value, f64, f64) {
        self.listed.store(!text.contains("(none readable"), Ordering::Relaxed);
        let looks = !pictures.is_empty();
        let now = self.about.sees.filter(|_| looks).and_then(about).unwrap_or(self.about);
        let codes = writes_code(text);
        let mut whole = if codes { 45.0 } else { WHOLE };
        let mut body = json!({"stream": true, "max_tokens": if codes { 3500 } else { 1200 }, "temperature": 0, "usage": {"include": true}});
        body["messages"] = Value::Array(self.messages(&chat.prompt, history)); // moved in: json!() would copy the pictures
        // OpenRouter goes to the second when the first is down
        match now.sees.filter(|_| !looks).and_then(about) {
            Some(second) => body["models"] = json!([now.id, second.id]),
            None => body["model"] = json!(now.id),
        }
        body["reasoning"] = match now.think { Some(e) => json!({"effort": e}), None => json!({"enabled": false}) };
        body["provider"] = json!({"data_collection": "deny", "max_price": {"prompt": 0.5, "completion": 2.5}});
        match now.order {
            Some(o) => body["provider"]["order"] = json!(o),
            None => body["provider"]["sort"] = json!("latency"),
        }
        let (tools, saw) = self.search.read().clone();
        let patience = if let Some(tools) = tools {
            saw("search", Some(""));
            whole = 240.0;
            body["tools"] = tools;
            body["max_tool_calls"] = json!(14);
            body["max_tokens"] = json!(5000);
            150.0
        } else if codes {
            12.0
        } else {
            chat.first_word.unwrap_or(FIRST)
        };
        (body, patience, whole)
    }
}
