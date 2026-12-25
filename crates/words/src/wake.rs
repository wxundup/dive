//! What the user says to call Dive: "Hey Dive" at first, and any words they pick after that.
//!
//! A speech model writes an unusual word a little differently each time, so words are compared by how they sound. Spellings it was
//! taught (see Core.teach) always count.
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::sync::{Arc, LazyLock};

use dive_types::{Result, Value, difflib, failed, json};
use parking_lot::RwLock;

use crate::pat::{Pat, space, split_space};

pub static DEFAULT: LazyLock<Vec<Value>> = LazyLock::new(|| vec![json!({"say": "Hey Dive", "heard": []})]);
pub const MOST: usize = 5; // phrases
pub const GREET: &str = r"(?:hey|hay|hi|ok|okay|yo|hello|a)";
pats! {
    GREETED = format!(r"(?i)^{GREET}[,.!]?\s+(?=\w)");
    WORDS = r"[^\W_]+(?:['’][^\W_]+)*";
    GREETS = format!(r"(?i)\A(?:{GREET})\z");
    STOPPED = r"[.?!]";
    OPENS = r"[.?!]\s*$";
    // "learn to dive"
    PART = r"(?i)\b(?:a|an|the|to|of|for|my|your|our|his|her|this|that|first|next|last|best|deep|high|scuba|free|night|cave|sky|and|or|can|could|we|i|you|they|who|called|named|open|close|about)$";
}

// Dive's own name, tuned by hand on many recordings: "Hi Dive" is nearly always written "High dive". Each spelling with what it takes to count:
// always, unless diving is meant; a request has to follow; or it may be a person, so the words after it tell.
static CALLS: LazyLock<Vec<(Pat, Option<bool>)>> = LazyLock::new(|| {
    let not_dive = r"(?!\W+(?:in|into|bars?|deep|deeper|down|under|below|right|head|headfirst|shops?|sites?|spots?|boats?|teams?|suits?|gear|trips?|instructors?|schools?|computers?|masters?|tours?|watch|watches|resorts?|lights?|times?|was|is|are|were|has|had|for|off|from|with|through|and|or|than|at|after|every|bomb|bombs|competition)\b)";
    // Straight after a greeting it is the name, unless only diving can be meant: "hey, dive in", "hi dive instructors". "Hey Dive watch those shares" is no wristwatch
    let diving = r"(?!\W+(?:(?:right )?in\W*$|(?:in|into)\s+(?:(?:the|that|this|our|my|a)\s+)?(?:water|pool|sea|ocean|lake|river|deep|reef|cave|wreck)\b|into it\b|(?:suits?|boats?|gear|masters?|instructors?|resorts?|competition|bombs?)\b))";
    let name = r"(?:sky[ -]?)?(?:dive|dyve|dives|diver|dive's|dives')";
    let dave = "(?:dave|five|die|drive|thive|di|dai|daive|dove|diva)";
    [
        (format!(r"(?i)\b(?:hey|hay|heya|hi|hiya|ok|okay|yo|hello)[\s,.!-]*{name}\b{diving}"), Some(true)),
        (format!(r"(?i)(?<!the )(?<!a )(?<!first )(?<!her )(?<!his )(?<!my )(?<!that )\b(?:high|hide)[\s,.!-]*{name}\b(?=\W*$)"), Some(true)),
        (format!(r"(?i)(?<!the )(?<!a )\b(?:high|hide)[\s,.!-]*{name}\b"), None),
        (format!(r"(?i)^\W*(?:a|ay|eh|day|he|they|the|yeah|hate|had|her)[\s,.!-]+{name}\b"), None),
        (format!(r"(?i)^\W*dive\b{not_dive}(?=\W*(?:$|[,.!?:]))"), Some(true)),
        (format!(r"(?i)^\W*dive\b{not_dive}"), Some(false)),
        (format!(r"(?i)^\W*{name}\b"), None),
        (format!(r"(?i)\b(?:hey|hay)[\s,]+{dave}\b(?=\W*$)"), Some(true)),
        (format!(r"(?i)\b(?:hey|hay)[\s,]+{dave}\b"), Some(false)),
        (format!(r"(?i)^\W*(?:ok|okay|hi|yo)[\s,]+{dave}\b"), None),
    ]
    .map(|(p, sure)| (Pat::new(p), sure))
    .into()
});

/// Words that already mean something here, or turn up in every sentence.
pub static TAKEN: LazyLock<HashSet<&str>> = LazyLock::new(|| {
    "stop cancel wait pause no nope yes yeah yep sure okay ok please hey hi hello yo open close click type scroll search find go play send delete undo redo copy paste save
again continue next back the a an and or but so then it is that this these those what when where who why how you me my your i we they he she him her there here now just like not
do did does have has had was were are be been can could will would should of in on at to for with from by about out up down off all some one two three good really think know want get got"
        .split_whitespace()
        .collect()
});

pub fn words(text: &str) -> Vec<String> {
    WORDS.find_iter(&text.to_lowercase()).map(|m| m.as_str().to_string()).collect()
}

/// Roughly how it sounds: the consonants, with the ones that get mixed up counted as one.
pub fn sound(text: &str) -> String {
    let mut t: String = text.to_lowercase().chars().filter(char::is_ascii_lowercase).collect();
    for (a, b) in [("tch", "j"), ("sch", "sk"), ("ph", "f"), ("ck", "k"), ("ch", "j"), ("sh", "j"), ("th", "t"), ("wh", "w"), ("gh", "g"), ("kn", "n"), ("wr", "r"), ("qu", "kw"), ("x", "ks"), ("dg", "j")] {
        if t.contains(a) {
            t = t.replace(a, b);
        }
    }
    let b = t.as_bytes();
    let mut out = String::with_capacity(b.len());
    for (i, &c) in b.iter().enumerate() {
        let c = match c {
            b'c' if matches!(b.get(i + 1), Some(b'e' | b'i' | b'y')) => b's',
            b'c' => b'k',
            b'z' => b's',
            b'v' => b'f',
            b'b' => b'p',
            b'd' => b't',
            b'g' | b'q' => b'k',
            c => c,
        } as char;
        let c = if i == 0 {
            if "aeiouy".contains(c) { 'a' } else { c }
        } else if "aeiouyhw".contains(c) {
            continue;
        } else {
            c
        };
        if !out.ends_with(c) {
            out.push(c);
        }
    }
    out
}

/// 0 to 1: how much what was heard is like the name.
pub fn like(said: &str, name: &str) -> f64 {
    let bare = |s: &str| p!(r"\W").replace(&s.to_lowercase(), "").into_owned();
    let (a, b) = (bare(said), bare(name));
    if a == b {
        return 1.0;
    }
    let (x, y) = (sound(&a), sound(&b));
    let by_sound = if x.is_empty() || y.is_empty() { 0.0 } else { difflib::ratio(&x, &y) };
    (0.55 * by_sound + 0.45 * difflib::ratio(&a, &b)).min(0.99)
}

/// A word where it stands: lowercased, its first byte and the byte after it.
pub type Token = (String, usize, usize);

#[derive(Debug, Clone)]
pub struct Phrase {
    pub say: String,
    pub greeted: bool,
    pub name: String,
    pub dive: bool,
    pub many: bool, // several words in a row are hardly ever said by accident
    pub heard: BTreeSet<String>,
}

fn name_of(say: &str) -> String {
    let rest = GREETED.find(say).map_or(say, |m| &say[m.end()..]);
    words(rest).join(" ")
}

impl Phrase {
    pub fn new<S: AsRef<str>>(say: &str, heard: &[S]) -> Self {
        let name = name_of(say);
        Self {
            say: say.to_string(),
            greeted: GREETED.is_match(say),
            dive: name == "dive",
            many: split_space(&name).count() > 1,
            heard: heard.iter().map(|h| name_of(h.as_ref())).filter(|h| !h.is_empty()).collect(),
            name,
        }
    }

    /// Whether these words are the name. After "hey" a rougher likeness is enough.
    pub fn fits(&self, said: &str, greeted: bool) -> bool {
        if said == self.name || self.heard.contains(said) {
            return true;
        }
        let short = self.name.chars().filter(|&c| c != ' ').count() < 5;
        like(said, &self.name) >= if short { 0.9 } else if greeted || self.many { 0.8 } else { 0.86 }
    }

    /// How many words from i on are the name, or 0. The model may split one word in two, or join two.
    pub fn at(&self, tokens: &[Token], i: usize, greeted: bool) -> usize {
        let n = split_space(&self.name).count();
        let mut sizes: Vec<usize> = [n, n + 1, n.saturating_sub(1).max(1)].into_iter().chain(self.heard.iter().map(|h| split_space(h).count())).collect();
        sizes.sort_by_key(|&s| (s != n, s));
        sizes.dedup();
        for size in sizes {
            let part = &tokens[i.min(tokens.len())..(i + size).min(tokens.len())];
            let said = || part.iter().map(|t| t.0.as_str()).collect::<Vec<_>>().join(" ");
            if size > n && part.iter().any(|t| split_space(&self.name).any(|w| w == t.0)) && !self.heard.contains(&said()) {
                continue; // "my computer" is not a mishearing of "computer"
            }
            if size > 0 && i + size <= tokens.len() && self.fits(&said(), greeted) {
                return size;
            }
        }
        0
    }
}

struct State {
    phrases: Arc<Vec<Phrase>>,
    /// the name at the end, and between commas
    aside: Arc<(Pat, Pat)>,
}

fn state(phrases: Vec<Phrase>) -> State {
    let names = phrases
        .iter()
        .map(|p| if p.dive { r"(?:sky ?)?dive".to_string() } else { std::iter::once(&p.name).chain(&p.heard).map(|n| fancy_regex::escape(n).into_owned()).collect::<Vec<_>>().join("|") })
        .collect::<Vec<_>>()
        .join("|");
    let end = Pat::new(format!(r"(?is)^(.+?)([,.!?]?)\s+(?:{names})[\s,.!?]*$"));
    let mid = Pat::new(format!(r"(?is)^(.+?),\s*(?:{names})\s*,\s*(.+)$"));
    State { phrases: Arc::new(phrases), aside: Arc::new((end, mid)) }
}

static STATE: LazyLock<RwLock<State>> = LazyLock::new(|| RwLock::new(state(vec![Phrase::new::<&str>("Hey Dive", &[])])));

/// The chosen phrases, as config.json holds them: [{"say": ..., "heard": [...]}]. An empty list means the default.
pub fn r#use(phrases: &[Value]) -> Result {
    let mut out = vec![];
    for p in if phrases.is_empty() { &DEFAULT[..] } else { phrases } {
        let Some(say) = p.get("say").and_then(Value::as_str) else { return failed("a wake phrase without words") };
        let heard: Vec<&str> = match p.get("heard") {
            None | Some(Value::Null) => vec![],
            Some(Value::Array(h)) => match h.iter().map(Value::as_str).collect() {
                Some(h) => h,
                None => return failed("a spelling that is no text"),
            },
            Some(_) => return failed("spellings that are no list"),
        };
        out.push(Phrase::new(say, &heard));
    }
    let new = state(out);
    *STATE.write() = new;
    Ok(())
}

pub fn phrases() -> Arc<Vec<Phrase>> {
    STATE.read().phrases.clone()
}

/// What the user calls Dive, or None when it is just Dive.
pub fn called() -> Option<String> {
    let p = phrases();
    if p.iter().any(|p| p.dive) { None } else { p.first().map(|p| p.name.clone()) }
}

/// str.capitalize() and str.title(), for names of one or a few words.
fn capitalize(s: &str) -> String {
    let mut c = s.chars();
    c.next().map_or(String::new(), |f| f.to_uppercase().chain(c.as_str().to_lowercase().chars()).collect())
}
fn title(s: &str) -> String {
    let mut inside = false;
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        if inside { out.extend(c.to_lowercase()) } else { out.extend(c.to_uppercase()) }
        inside = c.is_lowercase() || c.is_uppercase();
    }
    out
}
/// str.isdigit(): also the raised and ringed ones.
fn digit(c: char) -> bool {
    p!(r"\d").is_match(c.encode_utf8(&mut [0; 4])) || matches!(c, '²' | '³' | '¹' | '⁰' | '⁴'..='⁹' | '₀'..='₉' | '①'..='⑨' | '⑴'..='⑼' | '⒈'..='⒐' | '⓪' | '⓵'..='⓽' | '❶'..='❾' | '➀'..='➈' | '➊'..='➒')
}

/// Why this cannot be a wake phrase, or None.
pub fn problem<S: AsRef<str>>(say: &str, others: &[S]) -> Option<String> {
    let say = split_space(say).collect::<Vec<_>>().join(" ");
    let p = Phrase::new::<&str>(&say, &[]);
    Some(if say.is_empty() || p.name.is_empty() {
        "Type the words you want to say".into()
    } else if say.chars().count() > 40 || split_space(&p.name).count() > 4 {
        "Use at most four words".into()
    } else if say.chars().any(digit) {
        "Write numbers as words".into()
    } else if p.name.chars().filter(|&c| c != ' ').count() < 3 {
        "That is too short to hear reliably".into()
    } else if split_space(&p.name).all(|w| TAKEN.contains(w)) {
        format!("“{}” comes up too often in normal talk. Pick a rarer word", capitalize(&p.name))
    } else if others.iter().any(|o| o.as_ref().to_lowercase() == say.to_lowercase()) {
        "That phrase is already in the list".into()
    } else {
        return None;
    })
}

/// Every time the name was said, in order: (where it begins, where the words after it begin, what that is worth).
///
/// Some(true): the name alone is proof. Some(false): an everyday word such as "computer" also begins ordinary sentences, so the words after it
/// have to fit, see intent::hailed. None: it only counts before a request.
pub fn calls(text: &str) -> Vec<(usize, usize, Option<bool>)> {
    let phrases = phrases();
    let mut out = BTreeMap::new();
    let after = |end: usize, also: &str| {
        let rest = &text[end..];
        rest.len() - rest.trim_start_matches(|c| space(c) || also.contains(c)).len()
    };
    if phrases.iter().any(|p| p.dive) {
        for (pattern, sure) in CALLS.iter() {
            for m in pattern.find_iter(text) {
                let end = m.end() + after(m.end(), ",.!?:;-");
                out.entry(end).or_insert((m.start(), end, *sure));
            }
        }
    }
    let tokens: Vec<Token> = WORDS.find_iter(text).map(|m| (m.as_str().to_lowercase(), m.start(), m.end())).collect();
    for p in phrases.iter() {
        if p.dive && p.heard.is_empty() {
            continue;
        }
        for i in 0..tokens.len() {
            let greeted = i > 0 && GREETS.is_match(&tokens[i - 1].0) && !STOPPED.is_match(&text[tokens[i - 1].2..tokens[i].1]);
            let from = if greeted { i - 1 } else { i };
            let opens = i == 0 || (i == 1 && greeted) || OPENS.is_match(&text[..tokens[from].1]);
            if !(opens || greeted && tokens[i - 1].0 != "a" || p.many) {
                continue;
            }
            let size = p.at(&tokens, i, greeted);
            if size == 0 {
                continue;
            }
            let end = tokens[i + size - 1].2;
            let len = after(end, ",.!?:;");
            let sure = greeted || p.many || text[end..end + len].contains([',', '.', '!', '?', ':', ';']) || end + len >= text.len();
            out.entry(end + len).or_insert((tokens[from].1, end + len, Some(sure)));
        }
    }
    out.into_values().collect()
}

/// The name at the end or in the middle, as in "open Notepad, Dive": (the words without it, whether a pause set it apart), or None.
pub fn aside(text: &str) -> Option<(String, bool)> {
    let pats = STATE.read().aside.clone();
    if let Some(m) = pats.0.captures(text) {
        let (words, pause) = (&m[1], &m[2]);
        return if !pause.is_empty() { Some((words.to_string(), true)) } else if PART.is_match(words) { None } else { Some((words.to_string(), false)) };
    }
    pats.1.captures(text).map(|m| (format!("{} {}", &m[1], &m[2]), true))
}

/// Does it sound somewhat like the name? Then it is worth hearing a second time, with the name as a hint.
pub fn maybe(text: &str) -> bool {
    let phrases = phrases();
    if p!(r"(?i)^\W*(?:hey|hay|hi|high|ok|okay|yo|hello|a|day)\b").is_match(text) || phrases.iter().any(|p| p.dive) && p!(r"(?i)dive\b").is_match(text) {
        return true;
    }
    let mut start = words(text);
    start.truncate(5);
    phrases.iter().any(|p| {
        if p.dive {
            start.join(" ").starts_with("dive")
        } else {
            (1..split_space(&p.name).count() + 2).any(|n| like(&start[..n.min(start.len())].join(" "), &p.name) >= 0.5)
        }
    })
}

/// What the user says to call Dive, as the speech models would write it.
pub fn says() -> Vec<String> {
    phrases().iter().map(|p| title(&words(&p.say).join(" "))).collect()
}

/// Names for the speech model to listen for. "Dive" needs none.
pub fn hints() -> Vec<String> {
    phrases().iter().filter(|p| !p.dive).map(|p| title(&p.name)).collect()
}
