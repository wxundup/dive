//! What can be decided from words alone: the instructions, simple commands, and how a step is called.
use std::sync::LazyLock;

use dive_types::{Hands, Value, View, json, py, re};
use dive_words::pat::Pat;
use dive_words::{persona::PERSONA, plain, wake};

use crate::patterns::*;
use crate::py::{full, int, num, some, str_, strip};

/// The instructions of a model that does everything alone.
pub static SYSTEM: LazyLock<String> = LazyLock::new(|| format!("{}\n\n{PERSONA}", include_str!("system.txt").replace("\r\n", "\n")));
/// Which size of Claude a command needs, with "auto".
pub const LEVELS: [(&str, &str); 3] = [("quick", "haiku"), ("careful", "sonnet"), ("deep", "opus")];
/// Programs of Claude Code at most, about 200 MB each.
pub const WARM: usize = 3;
/// Looks and failed tries in a row, without anything done, until a task is given up. A task that gets somewhere has no limit.
pub const FRUITLESS: usize = 10;
/// The same steps from the same screen: how often until the model hears about it, and until the task is given up. First when nothing at all changed, then when only numbers did.
pub const SAME: [(usize, usize); 2] = [(3, 6), (40, 200)];
/// With at least this many named controls, the list alone is enough to act on.
pub const RICH: usize = 6;

pub fn is_claude(model: &str) -> bool {
    model == "auto" || is_tier(model)
}
pub fn is_tier(kind: &str) -> bool {
    dive_models::claude::tier(kind).is_some()
}
pub fn is_small(model: &str) -> bool {
    model == "nemotron" || dive_models::cloud::about(model).is_some()
}

/// The instructions, with the name the user picked.
pub fn persona(prompt: &str) -> String {
    let Some(name) = wake::called() else { return prompt.into() };
    prompt.replacen("You are Dive.", &format!("You are Dive. The user calls you {}.", py::repr(&title(&name))), 1)
}
/// str.title()
fn title(s: &str) -> String {
    let mut inside = false;
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        if inside { out.extend(c.to_lowercase()) } else { out.extend(c.to_uppercase()) }
        inside = c.is_lowercase() || c.is_uppercase();
    }
    out
}

/// What belongs in a message. "but don't send it yet" is said to Dive, and "to Mira" at the end only names who gets it when the field is the one for Mira.
pub fn only_message(text: &str, fields: &[String]) -> String {
    static TO: LazyLock<Pat> = LazyLock::new(|| Pat::new(r"\s+to\s+@?([\w'-]+)\W*$"));
    let kept = NOT_YET.replace(text, "").into_owned();
    if let Some(m) = TO.captures(&kept) {
        let theirs = Pat::new(format!(r"(?i)\b(?:message|chat|reply|write|to)\b.*\b{}\b", escape(&m[1])));
        let before = &kept[..m.get(0).map_or(0, |m| m.start())];
        if fields.iter().any(|f| theirs.is_match(f)) && crate::py::split(before).nth(1).is_some() { return before.into() }
    }
    kept
}
/// re.escape(s)
fn escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        if c.is_ascii_punctuation() && !"_!\"%',/:;<=>@`".contains(c) || c.is_ascii_whitespace() { out.push('\\') }
        out.push(c);
    }
    out
}

pub fn wants_picture(command: &str, view: &View) -> bool {
    view.controls() < RICH || LOOKS.is_match(command)
}
pub fn same(a: &str, b: &str) -> bool {
    static GAPS: LazyLock<Pat> = LazyLock::new(|| Pat::new(r"[\W_]+"));
    let bare = |s: &str| GAPS.replace(s, " ").trim_matches(' ').to_lowercase();
    bare(a) == bare(b)
}

macro_rules! pat {
    ($p:expr) => {{
        static P: std::sync::LazyLock<dive_words::pat::Pat> = std::sync::LazyLock::new(|| dive_words::pat::Pat::new($p));
        &*P
    }};
}
pub(crate) use pat;

/// Commands with only one sensible meaning, matched without a model. None means ask a model.
pub fn fast_actions(command: &str, hands: &dyn Hands, view: Option<&View>) -> Option<Vec<Value>> {
    let c = pat!(r"(?i)^(?:please|can you|could you|hey|okay|ok)[, ]+").replace(strip(command), "").trim_end_matches(['.', '!', '?', ' ']).to_string();
    let low = pat!(r",? please$").replace(&c.to_lowercase(), "").into_owned();
    if let Some((_, keys)) = FAST.iter().find(|(p, _)| p.is_match(&low)) {
        return Some(keys.iter().map(|k| json!({"a": "key", "k": k})).collect());
    }
    if let Some(m) = pat!(r"^scroll (up|down)(?: (a little|a bit|a lot))?$").captures(&low) {
        let size = match m.get(2).map(|m| m.as_str()) { Some("a lot") => 20, Some(_) => 3, None => 7 };
        return Some(vec![json!({"a": "scroll", "dy": if &m[1] == "up" { size } else { -size }})]);
    }
    if let Some(m) = pat!(r"^(?:press|hit) ([\w+ ]+)$").captures(&low) {
        let named = m[1].replace("page ", "page").replace("control", "ctrl");
        let combo = pat!(r"\s*\+\s*|\s+(?:and |plus )?").replace(&named, "+").into_owned();
        if dive_desk::hands::parse_keys(&combo).is_ok() { return Some(vec![json!({"a": "key", "k": combo})]) }
    }
    if let (Some(view), Some(m)) = (view, PRESS.captures(&low)) { // a control named exactly that, and only one of them
        let after = low.split_once(' ').map_or("", |s| s.1);
        let mut hits = view.elements.iter().enumerate().filter(|(_, e)| e.role != "text" && e.role != "document" && (same(&e.name, &m[1]) || same(&e.name, after)));
        return match (hits.next(), hits.next()) { (Some((i, _)), None) => Some(vec![json!({"a": "click", "id": i})]), _ => None };
    }
    if let Some(m) = pat!(r"^(?:go to|open) ((?:[\w-]+\.)+(?:com|org|net|io|dev|gg|tv|ai|app|co|edu|gov)(?:/\S*)?)$").captures(&low) {
        return Some(vec![json!({"a": "url", "u": &m[1]})]);
    }
    if let Some(m) = pat!(r"^(?:open|launch|start|switch to)(?: up)? ([\w .+'-]+)$").captures(&low)
        && hands.find_app(&m[1], true).is_some()
    {
        return Some(vec![json!({"a": "open", "app": &m[1]})]);
    }
    plain::steps(command, hands, view)
}

/// A name as it fits into Dive's own bar
fn short(name: &str) -> String {
    if name.chars().count() > 60 { format!("{}…", py::head(name, 59).trim_end()) } else { name.into() }
}
/// view.elements[int(a["id"])] as Python finds it: from the end when the number is negative.
pub fn element<'a>(view: &'a View, id: &Value) -> crate::py::R<&'a dive_types::Element> {
    let (i, n) = (int(id)?, view.elements.len() as i64);
    view.elements.get(if i < 0 { i + n } else { i } as usize).map_or_else(|| crate::py::val("list index out of range"), Ok)
}

/// An action in words, as the steps show it.
pub fn describe(a: &Value, view: Option<&View>) -> String {
    let kind = a.get("a").map(str_).unwrap_or_default();
    let dot = |k: &str| a.get(k).map(str_).unwrap_or_default();
    let has = |k: &str| full(a, k).is_some();
    let named = || view.zip(a.get("id")).and_then(|(v, id)| element(v, id).ok()).map(|e| short(&e.name)).unwrap_or_default();
    if let Some(on) = some(a, "on")
        && let Some(does) = match kind.as_str() { "click" => Some("Click"), "hover" => Some("Point at"), "set" => Some("Set"), "drag" => Some("Drag"), _ => None }
    {
        return format!("{does} {}", str_(on)) + &if kind == "set" { format!(" to {}", dot("value")) } else { String::new() };
    }
    match kind.as_str() {
        "click" => {
            let at = || { let v = view?; let (x, y) = v.to_screen(num(a.get("x")?).ok()?, num(a.get("y")?).ok()?); Some(short(v.label_at(x, y))) };
            let name = if some(a, "id").is_some() { named() } else { at().unwrap_or_default() };
            if name.is_empty() { "Click".into() } else { format!("Click {name}") }
        }
        "type" => format!("Type “{}”", dot("text")),
        "key" => format!("Press {}", dot("k")),
        "scroll" => "Scroll".into(),
        "drag" => if has("path") { "Draw" } else { "Drag" }.into(),
        "hover" => "Point".into(),
        "set" => format!("Set to {}", dot("value")),
        "run" => format!("Run {}", full(a, "name").map_or("a script".into(), str_)),
        "reflex" => if has("code") || has("again") { format!("Play: {}", dot("goal")) } else { "Work out how to play".into() },
        "learn" => format!("Save the command {}", dot("name")),
        "use" => format!("Run {}", dot("name")),
        "repeat" => format!("Repeat {} times", dot("times")),
        "each" => "Go through a list".into(),
        "open" => format!("Open {}", dot("app")),
        "url" => format!("Go to {}", dot("u")),
        "focus" => format!("Switch to {}", dot("title")),
        "move" => format!("Move {} to screen {}", dot("title"), dot("screen")),
        "mark" => {
            let does = match a.get("shape").and_then(Value::as_str) { Some("arrow") => "Point at", Some("highlight") => "Highlight", Some("underline") => "Underline", Some("text") => "Write", _ => "Mark" };
            let what = ["find", "label", "text"].iter().find_map(|k| full(a, k)).map(str_).unwrap_or_else(|| Some(named()).filter(|n| !n.is_empty()).unwrap_or("it".into()));
            format!("{does} {what}")
        }
        "unmark" => "Clear the drawings".into(),
        "draw" => if has("flow") { "Draw a diagram" } else { "Draw" }.into(),
        "board" => if has("edit") || has("add") { "Change the board" } else { "Read the board" }.into(),
        "show" => format!("Show {}", full(a, "title").map_or("the answer".into(), str_)),
        "research" => "Research it".into(),
        "wake" => format!("Listen for “{}”", dot("phrase")),
        "wait" => "Wait".into(),
        "when" => format!("Wait until {}", dot("if")),
        "say" => dot("text"),
        _ => kind,
    }
}

/// The step with $ replaced by the thing it is about.
pub fn with(value: &Value, thing: &Value) -> Value {
    match value {
        Value::String(s) if s == "$" => thing.clone(),
        Value::String(s) if !thing.is_array() && !thing.is_object() => s.replace('$', &str_(thing)).into(),
        Value::Array(a) => a.iter().map(|v| with(v, thing)).collect(),
        Value::Object(o) => Value::Object(o.iter().map(|(k, v)| (k.clone(), with(v, thing))).collect()),
        v => v.clone(),
    }
}

/// Whether what they said without a model clears what is on show.
pub fn clears(text: &str) -> bool {
    let low = strip(text).to_lowercase().replace('’', "'");
    let low = pat!(r"^(?:(?:please|can you|could you|now|okay|ok|alright|you can)[, ]+)+").replace(&low, "");
    let low = low.trim_end_matches(['.', '!', '?', ' ']);
    let low = low.strip_suffix(" please").unwrap_or(low);
    CLEAR.is_match(low.strip_suffix(" now").unwrap_or(low))
}

/// Words a model sends when it means a name on the other screen: long enough and no everyday ones.
pub fn telling(command: &str) -> Vec<String> {
    const EVERYDAY: [&str; 9] = ["write", "click", "close", "about", "there", "which", "where", "chrome", ""];
    let low = command.to_lowercase();
    re!(r"[a-z]{5,}").find_iter(&low).filter_map(|m| m.ok()).map(|m| m.as_str().to_string()).filter(|w| !EVERYDAY.contains(&w.as_str())).collect()
}
