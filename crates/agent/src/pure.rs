//! What can be decided from words alone: the instructions, simple commands, and how a step is called.
use std::sync::LazyLock;

use dive_types::{Hands, MAC, Value, View, here, json, py, re};
use dive_words::pat::Pat;
use dive_words::{persona::PERSONA, plain, wake};

use crate::patterns::*;
use crate::py::{full, int, num, some, str_, strip};

/// The instructions of a model that does everything alone.
pub static SYSTEM: LazyLock<String> = LazyLock::new(|| {
    let text = format!("{}\n\n{PERSONA}", include_str!("system.txt").replace("\r\n", "\n"));
    if MAC { on_a_mac(&text) } else { text }
});
/// What a model writes a script into.
pub const SCRIPT: &str = if MAC { "sh" } else { "ps" };
/// The instructions where the Mac has more than other words for the same thing.
fn on_a_mac(text: &str) -> String {
    const OTHER: [(&str, &str); 5] = [
        (r#""ps":"PowerShell script""#, r#""sh":"zsh script""#),
        (r#"Windows PowerShell 5.1. Put \n between statements inside the "ps" text, so the user can read it. $a.folder is the input called folder. $Desktop, $Documents, $Downloads, $Pictures, $Videos and $Music are full paths. Delete only with ToBin $path, which uses the recycle bin."#,
            r#"zsh with the tools that come with macOS, whose sed, date and find are not the GNU ones. Put \n between statements inside the "sh" text, so the user can read it. "$a[folder]" is the input called folder. $Desktop, $Documents, $Downloads, $Pictures, $Movies and $Music are full paths. Put every path in double quotes. Delete only with tobin "$path", which uses the Trash."#),
        ("Print a short result with Write-Output.", "Print a short result with print."),
        (r#""hold":"ctrl" to keep a key down, which selects several items"#, r#""hold":"cmd" to keep a key down, which selects several items"#),
        (r#"{"a":"key","k":"ctrl+l"}   any key or combination;"#, r#"{"a":"key","k":"cmd+l"}   any key or combination, the way a Mac has it: cmd, option, shift and control (which is another key than cmd, for terminals and few else);"#),
    ];
    OTHER.iter().fold(text.to_string(), |t, (from, to)| {
        debug_assert!(t.contains(from), "{from}");
        t.replacen(from, to, 1)
    })
}
/// A combination of keys as the rules here write them, which is the way of Windows, also when a model on a Mac writes cmd.
pub fn combo(k: &str) -> String {
    let k = k.trim().to_lowercase();
    if MAC { k.replace("command+", "cmd+").replace("cmd+", "ctrl+").replace("option+", "alt+") } else { k }
}
/// Which size of Claude a command needs, with "auto".
pub const LEVELS: [(&str, &str); 3] = [("quick", "haiku"), ("careful", "sonnet"), ("deep", "opus")];
/// Programs of Claude Code at most, about 200 MB each. More where there is room for them, see Agent::keep_warm().
pub const WARM: usize = 3;
/// Looks and failed tries in a row, without anything done, until a task is given up. A task that gets somewhere has no limit.
pub const FRUITLESS: usize = 10;
/// The same steps from the same screen: how often until the model hears about it, and until the task is given up. First when nothing at all changed, then when only numbers did.
pub const SAME: [(usize, usize); 2] = [(3, 6), (40, 200)];
/// With at least this many named controls, the list alone is enough to act on.
pub const RICH: usize = 6;
/// with so many a page is made of controls, and the list alone tells what came of a step
pub const LISTED: usize = 12;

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
/// Whether these words speak of the window with this title, in which they are now: "my letter" is "Letter to Anna", "the mail" is "Inbox - Gmail", and "put it here" is any.
pub fn names(words: &str, title: &str) -> bool {
    const ANY: [&str; 18] = ["this", "that", "these", "with", "from", "into", "then", "them", "they", "have", "your", "what", "when", "where", "there", "here", "open", "window"];
    let title = title.to_lowercase();
    pat!(r"(?i)\bhere\b|\bwhere i am\b|\bi(?:'m| am) (?:in|writing|typing|reading|looking)\b").is_match(words) || words.to_lowercase().split(|c: char| !c.is_alphanumeric()).any(|w| w.chars().count() > 3 && !ANY.contains(&w) && title.contains(w))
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

/// Whether it depends on what is selected or in front what these words do.
pub(crate) fn needs_a_look(text: &str) -> bool {
    let low = plain::bare(text).to_lowercase();
    SELECTED.iter().any(|(p, _)| p.is_match(&low)) || ON_A_PAGE.iter().any(|(p, ..)| p.is_match(&low))
}
/// Commands with only one sensible meaning, matched without a model. None means ask a model.
pub fn fast_actions(command: &str, hands: &dyn Hands, view: Option<&View>) -> Option<Vec<Value>> {
    let c = plain::bare(command);
    let low = c.to_lowercase();
    if let Some((_, keys)) = FAST.iter().find(|(p, _)| p.is_match(&low)) {
        return Some(keys.iter().map(|k| json!({"a": "key", "k": here(k)})).collect());
    }
    if let Some(view) = view {
        let key = |k: &str| json!({"a": "key", "k": here(k)});
        if !view.selected.is_empty() && let Some((_, k)) = SELECTED.iter().find(|(p, _)| p.is_match(&low)) { return Some(vec![key(k)]) }
        if view.browser && view.elements.iter().any(|e| e.role == "document") && !ZOOMS_ITSELF.is_match(&view.title)
            && let Some((_, k, n)) = ON_A_PAGE.iter().find(|(p, ..)| p.is_match(&low)) { return Some(vec![key(k); *n]) }
    }
    if dive_words::intent::NO_WORDS_YET.is_match(&c) { // whom or where, and not what
        let whom = pat!(r"(?i)\b(tell|ask) ((?:(?:my|the|our) )?\w+)").captures(&c).map(|m| format!("What should I {} {}?", m[1].to_lowercase(), &m[2]));
        return Some(vec![json!({"a": "say", "text": whom.unwrap_or("What should I write?".into())})]);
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

/// A name as it fits into a line of the history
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
        "key" => match dot("k").as_str() {
            // a Mac has no such keys, desk does it for them
            "win+down" if MAC => "Minimize the window".into(),
            "win+up" if MAC => "Make the window as large as the screen".into(),
            "win+d" if MAC => "Show the desktop".into(),
            k => format!("Press {k}"),
        },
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
        "open" => format!("Open {}", dot(if has("file") { "file" } else { "app" })),
        "url" => format!("Go to {}", dot("u")),
        "focus" => format!("Switch to {}", dot("title")),
        "move" => format!("Move {} to screen {}", dot("title"), dot("screen")),
        "mark" => {
            let does = match a.get("shape").and_then(Value::as_str) { Some("arrow") => "Point at", Some("highlight") => "Highlight", Some("underline") => "Underline", Some("text") => "Write", _ => "Mark" };
            let what = ["find", "label", "text"].iter().find_map(|k| full(a, k)).map(str_).unwrap_or_else(|| Some(named()).filter(|n| !n.is_empty()).unwrap_or("it".into()));
            format!("{does} {what}")
        }
        "unmark" => "Clear the drawings".into(),
        "overlay" => if has("off") { "Take the words away" } else if has("n") && has("done") { "Tick it off" } else if has("n") { "Change the words" } else { "Write it down" }.into(),
        "draw" => if has("flow") { "Draw a diagram" } else { "Draw" }.into(),
        "read" => "Read the text".into(),
        "seek" => format!("Look for {}", match a.get("for") { Some(Value::Array(all)) => all.first().map(str_).unwrap_or_default(), Some(v) => str_(v), None => "it".into() }),
        "swap" => if has("new") { format!("Change “{}” to “{}”", dot("old"), dot("new")) } else { format!("Take out “{}”", dot("old")) },
        "find" => format!("Look for {}", if has("name") { dot("name") } else if has("kind") { dot("kind") } else { "files".into() }),
        "picture" => "Put a picture in".into(),
        "board" => if has("edit") || has("add") { "Change the board" } else { "Read the board" }.into(),
        "show" => format!("Show {}", full(a, "title").map_or("the answer".into(), str_)),
        "research" => "Research it".into(),
        "wake" => format!("Listen for “{}”", dot("phrase")),
        "wait" => "Wait".into(),
        "when" => format!("Wait until {}", dot("if")),
        "inbox" => if a["off"] == true { "Stop looking after your messages" } else { "Look after your messages" }.into(),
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

/// Whether the hearings of these words differ so much that most of them are wrong somewhere: measured, two thirds of the requests below this went wrong, and one in twenty above.
pub fn hard_to_hear(command: &str, again: &str) -> bool {
    let bare = |t: &str| dive_words::judge::plain(&dive_words::intent::strip_wake(t).1);
    let like: Vec<f64> = again.split(OR).map(bare).filter(|o| !o.is_empty()).map(|o| dive_types::difflib::ratio(&o, &bare(command))).collect();
    // two words are often a scrap of a sentence, and then the hearings have next to nothing in common
    let least = if command.split_whitespace().nth(2).is_some() { 0.77 } else { 0.5 };
    !like.is_empty() && like.iter().sum::<f64>() / (like.len() as f64) < least
}

/// Is a part of this an instruction? "February won't match the bank. Work out why and sort it" is, and so is "the line should drift up, make that happen".
pub fn told(command: &str) -> bool {
    let work = |p: &str| dive_words::intent::instructs(p) || pat!(concat!(r"(?i)^(?:(?:please|now|just|also|can you|could you|would you|i want you to)\s+)*(?:accept|aim|align|archive|arrange|bill|bin|book|boost|bring|cancel|chase|crop|cut|decline|duplicate|ease|export|fade|flag|flip|get|give|group|increase|invite|label|line up|log|lower|",
        r"mark|mask|match|merge|mirror|nudge|order|pay|pin|post|push|raise|react|reconcile|record|reject|remind|render|rotate|shift|shorten|sign|slide|sort|split|star|swap|tag|target|tidy|trim|vote|work out)\b|\b(?:should (?:be|have|go|come|drift|move|start|end|say|get|look)|needs? to|i (?:want|need)|i'd like)\b")).is_match(p);
    re!(r"[.,;:!?]+\s|\s(?:and|so|then)\s").split(command).filter_map(|p| p.ok()).any(|p| work(strip(p)))
}

/// Where an app keeps what they are talking about, when the app has a page for it and they called it something else.
pub fn place(command: &str, view: &View) -> String {
    const KEPT: [(&str, &str); 7] = [
        (r"(?i)\b(?:reconcil\w*|bank statement|(?:match|agree|balance|tally|line up) with (?:the |our |my )?(?:bank|statement)|(?:match|balance)(?:es|s)? (?:the |our |my )?(?:bank|statement))\b", r"(?i)\A(?:bank )?reconcil\w*(?:…|\.\.\.)?\z"),
        (r"(?i)\b(?:bill(?:ed|ing|s)?|invoic\w*|ow(?:e|es|ed|ing)|overdue|unpaid|late (?:paying|payers?|payments?)|has(?:n(?:'|’)t| not) paid|paid (?:us|me|invoice)|chase)\b", r"(?i)\A(?:sales )?(?:invoices|receivables|billing)\z"),
        (r"(?i)\b(?:aim|target\w*|year olds|people (?:into|who (?:like|love)))\b", r"(?i)\A(?:audiences?|targeting)(?:…|\.\.\.)?\z"),
        (r"(?i)\b(?:appointments?|meetings?|free (?:on|at|slot)|double[- ]booked)\b", r"(?i)\Acalendar\z"),
        (r"(?i)\b(?:phone number|contact details|address book|birthday)\b", r"(?i)\A(?:contacts|people|customers|clients)\z"),
        (r"(?i)\b(?:(?:had|have|made) a (?:call|chat|meeting)|spoke|talked|rang|log (?:a|the|this|that) (?:call|meeting|note))\b", r"(?i)\A(?:contacts|people)\z"),
        (r"(?i)\b(?:refunds?|returns?|deliver(?:y|ies)|shipped|parcels?)\b", r"(?i)\Aorders\z"),
    ];
    let found = |name: &str| view.elements.iter().enumerate().find(|(_, e)| ["button", "link", "tab", "listitem", "menuitem", "treeitem"].contains(&e.role.as_str()) && dive_types::Re::new(name).is_ok_and(|r| r.is_match(e.name.trim()).unwrap_or(false)));
    let title = view.title.to_lowercase();
    KEPT.iter().filter(|k| dive_types::Re::new(k.0).is_ok_and(|r| r.is_match(command).unwrap_or(false))).filter_map(|k| found(k.1)).filter(|(_, e)| !title.contains(&e.name.trim().to_lowercase()) && !e.state.contains("selected"))
        .map(|(i, e)| format!("\nThis app has a page of its own for that: {i} {}. Go there first", py::repr(e.name.trim()))).chain(line_below(command, view)).collect()
}
/// What people call "the little line under the headline" is a layer with a name of its own, and often one that is not in the picture at this moment.
fn line_below(command: &str, view: &View) -> Option<String> {
    let said = pat!(r"(?i)\b(?:the|that|this) (?:(?:little|small|smaller|tiny|thin|short|second|first|grey|gray|white|other) )*(?:line|text|words?|bit|sentence|writing)(?: of text)? (?:that(?:'|’)?s |which is |just |right )*(?:under|below|beneath|underneath) (?:the |that |it\b)(?:\w+\b)?").find(command)?;
    let (i, e) = view.elements.iter().enumerate().find(|(_, e)| ["button", "link", "listitem", "treeitem", "text"].contains(&e.role.as_str()) && pat!(r"(?i)\A(?:sub ?-?(?:headings?|titles?|headlines?|heads?|lines?|text)|tag ?lines?|strap ?lines?)\z").is_match(e.name.trim()))?;
    Some(format!("\n\"{}\" is most likely {i} {}, even when it is not in the picture at this moment", said.as_str(), py::repr(e.name.trim())))
}

/// "It names Omar, not Oscar. Update Omar?": a question with one thing in it that Dive could just do, and that is easily put back.
pub fn offers(said: &str) -> bool {
    let Some(asks) = strip(said).strip_suffix('?') else { return false };
    let last = asks.rsplit(['.', '!', '?', ':']).next().unwrap_or(asks);
    !pat!(r"(?i)\b(?:or|which|what|who|whom|whose|where|when|why|how)\b|\b(?:else|more|again|anything|something)\s*$").is_match(last) && !dive_words::asked::heavy(&last.to_lowercase().replacen("update", "change", 1)) && pat!(r"(?i)\b(?:i|me)\b|^\W*(?:update|change|set|move|open|put|add|make|use|mark|rename|turn|switch|play|fix|take|go|book|edit|fill)\b").is_match(last)
}

/// "Sends the invoice to Tom Becker", when nobody by that name was in what was heard.
pub fn unheard(risk: &str, heard: &str) -> bool {
    let Some(who) = pat!(r"\bto ((?:\p{Lu}[\w'’-]+\s?)+)").captures(risk).map(|c| c[1].to_string()) else { return false };
    let said: Vec<String> = dive_words::wake::words(heard);
    !who.split_whitespace().any(|n| { let n = n.trim_end_matches("'s").trim_end_matches("’s"); said.iter().any(|w| w.eq_ignore_ascii_case(n) || n.chars().count() > 3 && dive_words::wake::like(w, n) >= 0.8 || ["mum", "mom", "mam"].contains(&w.as_str()) && ["Mum", "Mom", "Mam"].contains(&n)) })
}

/// The little cross on a filter, a tag or a field, called "Remove Kent": what it takes away is put back the way it came. A bin at the other end of the line of what it
/// belongs to is something else.
pub fn a_chip(label: &str, view: &View) -> bool {
    let Some(what) = label.trim().strip_prefix("Remove ").map(str::trim) else { return false };
    let Some(cross) = view.elements.iter().find(|e| e.role == "button" && e.name.trim() == label.trim()) else { return false };
    let (l, t, r, b) = cross.area();
    r - l <= 40 && b - t <= 40 && !view.elements.iter().any(|e| e.name.trim() == what && { let o = e.area(); o.1 < b && o.3 > t && (o.2 < l - 60 || o.0 > r + 60) })
}

/// Whether the new answer says what the one before it said as well, so that both together would say it twice.
pub fn repeats(new: &str, before: &str) -> bool {
    let new = new.to_lowercase();
    let of: Vec<String> = before.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| w.chars().count() > 3 || w.contains(|c: char| c.is_ascii_digit())).map(String::from).collect();
    of.is_empty() || of.iter().filter(|w| new.contains(*w)).count() * 5 >= of.len() * 2 || of.iter().any(|w| w.contains(|c: char| c.is_ascii_digit()) && new.contains(w))
}

/// Whether a click by number goes to one of several controls that are called the same, such as the Accept of one of three invitations.
pub fn several(action: &Value, view: &View) -> bool {
    let Some(e) = action["id"].as_u64().and_then(|i| view.elements.get(i as usize)) else { return false };
    let name = e.name.trim();
    !name.is_empty() && ["button", "link", "checkbox", "menuitem"].contains(&e.role.as_str()) && view.elements.iter().filter(|o| o.role == e.role && o.name.trim().eq_ignore_ascii_case(name) && !o.state.contains("disabled")).count() > 1
}

/// The button in the title bar that a click by number would press though nothing asks for it: the model took the wrong number, and their window would be gone.
pub fn slipped<'a>(command: &str, action: &Value, view: &'a View) -> Option<&'a str> {
    let bar = ["Minimize", "Maximize", "Restore", "Close"];
    let at = action["id"].as_u64().filter(|_| action["a"] == "click")? as usize;
    let of = |i: Option<usize>| i.and_then(|i| view.elements.get(i)).filter(|e| e.role == "button").and_then(|e| bar.iter().position(|b| *b == e.name));
    let which = of(Some(at))?;
    let beside = if which == 0 { of(at.checked_add(1)).is_some_and(|n| n > 0) } else { of(at.checked_sub(1)).is_some_and(|n| n < which) };
    let meant = pat!(r"(?i)\b(?:minimi[sz]\w*|maximi[sz]\w*|restor\w*|clos\w*|exit|quit|hid\w*|shrink|full ?screen|windows?|apps?|small\w*|big\w*|away|down|desktop|rid|leave|done|finished|shut|kill|end|out|behind|clear|tidy)\b").is_match(command);
    (beside && !meant).then(|| view.elements[at].name.as_str())
}

/// A long number in an answer, such as a phone or an account number, that is not on the screen like that while others of its length are: a digit was misread.
pub fn misread(command: &str, answer: &str, view: &View) -> Option<String> {
    numbers(command, answer, view, false)
}
/// The same, but every long number that stands nowhere counts. For the smallest model, which makes one up when the right page is not open.
pub fn made_up(command: &str, answer: &str, view: &View) -> bool {
    numbers(command, answer, view, true).is_some()
}
fn numbers(command: &str, answer: &str, view: &View, any: bool) -> Option<String> {
    let long = |text: &str| re!(r"(?<![\w.])\+?\d(?:[ \-]?\d){6,}(?![\w])").find_iter(text).filter_map(|m| m.ok()).map(|m| m.as_str().to_string()).collect::<Vec<_>>();
    let digits = |text: &str| text.chars().filter(char::is_ascii_digit).collect::<String>();
    let there: Vec<String> = view.elements.iter().flat_map(|e| long(&format!("{} {}", e.name, e.state))).map(|n| digits(&n)).collect();
    long(answer).into_iter().find(|n| { let n = digits(n); !digits(command).contains(&n) && !there.iter().any(|t| t.contains(&n) || n.contains(t.as_str())) && (any || there.iter().any(|t| t.len() == n.len())) })
}

/// They asked about one thing by its name, and the answer was only guessed from the picture: it has numbers that stand nowhere on the screen, or tells how the thing moves. (its place in the list, its name)
pub fn unread(command: &str, answer: &str, view: &View) -> Option<(usize, String)> {
    let said = command.to_lowercase();
    let has = |word: &str| said.split(|c: char| !c.is_alphanumeric()).any(|w| w == word);
    let (i, e) = view.elements.iter().enumerate().find(|(_, e)| {
        let name = e.name.trim();
        ["listitem", "treeitem", "text"].contains(&e.role.as_str()) && name.len() > 3 && name.chars().all(char::is_alphabetic) && has(&name.to_lowercase()) && !e.state.contains("selected")
    })?;
    let numbers = |text: &str| re!(r"\d+(?:\.\d+)?").find_iter(text).filter_map(|m| m.ok()).filter_map(|m| m.as_str().parse::<f64>().ok()).collect::<Vec<_>>();
    let known: Vec<f64> = numbers(command).into_iter().chain(view.elements.iter().flat_map(|e| numbers(&format!("{} {}", e.name, e.state)))).collect();
    let moves = pat!(r"(?i)\b(?:what|how)\b.*\b(?:doing|animat\w*|mov(?:e|es|ing)|com(?:e|es|ing) in|go(?:es|ing) out)\b").is_match(command);
    (moves || numbers(answer).iter().any(|n| !known.contains(n))).then(|| (i, e.name.trim().to_string()))
}

/// The first name of somebody that fits several, or that is only the start of another one: Sam is Sam Ortiz or Sam Okafor, and not Samira. "The Nimbus charges" are no person.
pub fn who(command: &str, view: &View) -> String {
    const NOT_A_NAME: [&str; 22] = ["Dive", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday", "January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December", "Google", "Excel"];
    let mut out = String::new();
    let mut seen: Vec<&str> = vec![];
    for m in re!(r"(?<=[a-z,;:] )(?<!\b[Tt]he )[A-Z][a-z]{2,}\b").find_iter(command).filter_map(|m| m.ok()) {
        let said = m.as_str();
        if NOT_A_NAME.contains(&said) || seen.contains(&said) { continue }
        seen.push(said);
        let (mut fits, mut others): (Vec<(usize, &str)>, Vec<&str>) = (vec![], vec![]);
        for (i, e) in view.elements.iter().enumerate().filter(|(_, e)| e.role != "document" && e.role != "text") {
            let name = e.name.as_str();
            let mut words = name.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty());
            let first = words.next().unwrap_or("");
            if first == said && words.next().is_none_or(|w| w.starts_with(char::is_uppercase)) { if !fits.iter().any(|f| f.1 == name) { fits.push((i, name)) } }
            else if first.len() > said.len() && first.starts_with(said) && first != format!("{said}s") && !others.contains(&name) { others.push(name) }
        }
        if fits.is_empty() || fits.len() > 6 || fits.len() < 2 && others.is_empty() { continue }
        let list = |names: Vec<String>| names.join(", ");
        out += &format!("\n\"{said}\" on this screen: {}", list(fits.iter().map(|(i, n)| format!("{i} {}", py::repr(py::head(n, 60)))).collect()));
        if fits.len() > 1 { out += ". If what they said does not show which one, open each and see" }
        if !others.is_empty() { out += &format!(". Somebody else: {}", list(others.iter().take(4).map(|n| py::repr(py::head(n, 60))).collect())) }
    }
    out
}
