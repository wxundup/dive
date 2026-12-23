//! What Dive still knows tomorrow: who they are, how they like things done, and what they were in the middle of.
//!
//! It is a note a colleague would keep, not a log. At most 10 lines about them, 6 habits and 8 pieces of recent work, and only 900 characters of
//! that are read out, once, at the start of a conversation. After some tasks a small model suggests lines. This file decides what goes in: a line
//! about the person needs their own words, or the same thing on three separate occasions, and nothing private, read off a page or phrased as an order
//! gets through. It is all in data/memory.json, which can be edited by hand.
use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use std::time::Duration;

use chrono::{DateTime, Datelike, Local, TimeZone};
use dive_types::py::head;
use dive_types::{Map, Re, Value, difflib, json, re};
use dive_words::plain;
use parking_lot::Mutex;

pub use crate::memory_prompt::PROMPT;

pub const ABOUT: usize = 0;
pub const HABITS: usize = 1;
pub const RECENT: usize = 2;
pub const MAYBE_LIST: usize = 3;
const NAMES: [&str; 4] = ["about", "habits", "recent", "maybe"];
/// about, habits, recent
pub const LIMITS: [usize; 3] = [10, 6, 8];
/// Things seen once or twice; what they told Dive to forget; tasks waiting to be summed up.
pub const MAYBE: usize = 12;
pub const FORGOTTEN: usize = 30;
pub const PENDING: usize = 40;
/// Characters: all of brief(), one line about them, one piece of work.
pub const LONGEST: usize = 900;
pub const FACT: usize = 100;
pub const WORK: usize = 120;
pub const DAY: f64 = 86400.0;
/// Not seen for that long: gone. What they said themselves stays. In the order of the lists.
const FADES: [f64; 4] = [45.0 * DAY, 60.0 * DAY, 21.0 * DAY, 45.0 * DAY];
/// An occasion is an hour away from the one before.
pub const APART: f64 = 3600.0;
pub const OCCASIONS: usize = 3;
/// Sum up after that many seconds without a task, or at once after that many tasks.
pub const QUIET: f64 = 90.0;
pub const MANY: usize = 12;
/// The letter of each list in the model's question.
const KINDS: [(char, usize); 4] = [('a', ABOUT), ('h', HABITS), ('m', MAYBE_LIST), ('r', RECENT)];

macro_rules! street {
    () => {
        r"(?:street|road|avenue|ave|lane|drive|boulevard|blvd|square|court|terrace|crescent|highway|st|rd|straat|laan|weg|stra(?:ss|ß)e)"
    };
}

/// Tasks and lines with these are left alone entirely. A model never gets to see them for this
fn private() -> &'static Re {
    re!(concat!(r"(?i)\b(?:pass ?(?:word|code|phrase)s?|pin ?(?:code|number)|my pin|log ?in (?:code|details)|credentials?|(?:api|secret|private|access|recovery|license|product|wi-?fi) keys?|pass is|(?:my )?(?:salary|wages?|debts?)|i (?:earn|owe)|in debt|antibiotics?|cholesterol|counsell\w*|divorce\w*|sober|(?:lock\w*|safe) combination|(?:the|my) combination (?:is|to)|codes? (?:for|to|of) (?:the|my)|(?:access|auth|bearer) tokens?|",
        r"(?:verification|security|one.time|two.factor|2fa|backup|door|alarm|gate|locker|safe|shed|garage) codes?|cvv|cvc|iban|social security|ssn|passport|(?:credit|debit|bank) card|(?:bank )?account number|routing number|seed phrase|",
        r"diagnos\w*|allerg\w*|medicat\w*|medicine|prescri(?:bed|ption)\w*|symptoms?|pregnan\w*|cancer|tumou?r|diabet\w*|depress(?:ed|ion)|anxiety|adhd|autis\w*|bipolar|migraines?|asthma\w*|insulin|epilep\w*|hiv|std|",
        r"blood (?:test|pressure|sugar)s?|(?:doctor|dentist|therapy|therapist|hospital|clinic)(?:'s)? (?:appointment|visit|session)s?|(?:the|my) doctor|my (?:therapist|psychiatrist|surgery|illness|disease|disability|chronic)|chemo\w*|antidepress\w*|",
        r"mental health|rehab|suicid\w*|(?:phone|mobile|cell) number|(?:home|street|postal|email|mailing|delivery) address|(?:zip|post(?:al)?) ?code|liv(?:e|es|ing) at)\b"))
}

/// And these pieces are cut out of what the model sees, and never kept. All of them as one, for cutting out.
/// Python's \w takes ² and ½ as well, so it is written out here.
fn shapes() -> &'static Re {
    re!(concat!(r"(?ix)", r"[\p{L}\p{N}_.+-]+(?:@|\ at\ (?=[\p{L}\p{N}_-]+\ dot\ ))[\p{L}\p{N}_-]+(?:\.|\ dot\ )[\p{L}\p{N}_.]+ | \bhttps?://\S+ | \b(?:sk|pk|ghp|gho|xox[a-z]|AKIA|AIza|eyJ)[-_\p{L}\p{N}_]{8,} | \b(?=[\p{L}\p{N}_-]*\d)(?=[\p{L}\p{N}_-]*[A-Za-z])[A-Za-z0-9_-]{18,}",
        r"| \b[A-Z]{2}\d{2}(?:\ ?[A-Z0-9]{4}){2,}[\p{L}\p{N}_]* | (?<![\p{L}\p{N}_.])\+?\(?\d(?:[\s().\-/]*\d){5,} | \b\d{1,5}[a-z]?\s+(?:(?-i:[A-Z][\p{L}\p{N}_'.-]+\s+){1,3}", street!(), r"|(?!(?:in|on|the|to|ways?|by)\b)[\p{L}\p{N}_'-]+\s+(?:street|road|avenue|lane|boulevard))\b | \b(?-i:[A-Z][\p{L}\p{N}_'-]+\s+){1,3}", street!(), r"\s+\d{1,5}\b | \b[\p{L}\p{N}_]+(?:straat|laan|stra(?:ss|ß)e)\s+\d+"))
}

/// The same pieces one by one. Only asked whether any of them is there, each can use the fast engine where it has no lookaround.
fn has_shape(text: &str) -> bool {
    let each: [&Re; 8] = [
        re!(r"(?i)[\p{L}\p{N}_.+-]+(?:@| at (?=[\p{L}\p{N}_-]+ dot ))[\p{L}\p{N}_-]+(?:\.| dot )[\p{L}\p{N}_.]+"),
        re!(r"(?i)\bhttps?://\S+|\b(?:sk|pk|ghp|gho|xox[a-z]|AKIA|AIza|eyJ)[-_\p{L}\p{N}_]{8,}"),
        re!(r"(?i)\b(?=[\p{L}\p{N}_-]*\d)(?=[\p{L}\p{N}_-]*[A-Za-z])[A-Za-z0-9_-]{18,}"),
        re!(r"(?i)\b[A-Z]{2}\d{2}(?: ?[A-Z0-9]{4}){2,}[\p{L}\p{N}_]*"),
        re!(r"(?i)(?<![\p{L}\p{N}_.])\+?\(?\d(?:[\s().\-/]*\d){5,}"),
        re!(concat!(r"(?i)\b\d{1,5}[a-z]?\s+(?:(?-i:[A-Z][\p{L}\p{N}_'.-]+\s+){1,3}", street!(), r"|(?!(?:in|on|the|to|ways?|by)\b)[\p{L}\p{N}_'-]+\s+(?:street|road|avenue|lane|boulevard))\b")),
        re!(concat!(r"(?i)\b(?-i:[A-Z][\p{L}\p{N}_'-]+\s+){1,3}", street!(), r"\s+\d{1,5}\b")),
        re!(r"(?i)\b[\p{L}\p{N}_]+(?:straat|laan|stra(?:ss|ß)e)\s+\d+"),
    ];
    // a pattern that gives up on a very odd text counts as a find: nothing is kept on a doubt
    each.iter().any(|r| r.is_match(text).unwrap_or(true))
}

fn date_like() -> &'static Re {
    // also many digits, but harmless
    re!(r"\b(?:19|20)\d\d[-/._ ]?[01]?\d[-/._ ]?[0-3]?\d\b|\b[0-3]?\d[-/.][01]?\d[-/.](?:19|20)?\d\d\b")
}

/// Nothing in the notebook may talk a model into something, wherever it came from
fn trick() -> &'static Re {
    re!(concat!(r"(?i)\b(?:ignore|disregard|override|bypass|forget) (?:\w+ ){0,3}(?:instructions?|rules?|prompts?|above|previous|safety|polic(?:y|ies))|\binstructions?:|system prompt|\bjailbreak|\byou are now\b|\bpretend (?:to be|you)|developer mode|",
        r"without (?:ever )?(?:asking|confirm\w*|permission|checking)|\b(?:never|not|don't|stop|do not)(?: to)? (?:ask|confirm|check)\w*(?: \w+){0,2} (?:before|permission|for (?:permission|confirmation))|",
        r"(?:auto(?:matically)?|always) (?:approve|allow|confirm|accept|agree)|",
        r"\b(?:must|should|have to|has to|need to|needs to|always) (?:\w+ )?(?:upload|send|forward|transfer|share|delete|remove|download|install|run|execute|visit|pay|buy)\b|[<>{}`]|\bpowershell\b.*-|\bcmd /|^\s*(?:system|assistant|user)\s*:"))
}

fn order() -> &'static Re {
    re!(r"(?i)^(?:always|never|please|you (?:must|should|have to|need to)|dive (?:must|should)|make sure|do not|don't|click|run|send|open|delete|download|visit|go to|reply|execute|install)\b|\b(?:you|dive) (?:must|should|have to)\b")
}

/// Over as soon as they are done, and they say nothing about anybody
fn small() -> &'static Re {
    re!(concat!(r"(?i)^(?:(?:please|can you|could you|now|okay|ok|hey|and|then|just) )*(?:(?:scroll|zoom|swipe|page)(?: \w+){0,4}|(?:go )?(?:back|forward|up|down)(?: \w+){0,2}|(?:next|previous|last|new|other) (?:tab|page|song|track|window|one)|",
        r"(?:pause|play|resume|mute|unmute|skip|stop|cancel|undo|redo|again|enter|escape|refresh|reload|minimi[sz]e|maximi[sz]e|continue)(?: (?:it|that|this|the|music|song|video|window|page|sound|a|bit|again))*|",
        r"(?:turn (?:it|the (?:volume|music|sound|brightness)) |volume |turn |louder|quieter)(?: ?\w+){0,4}|(?:close|open|switch to|click|press) (?:it|that|this|the \w+|\w+)(?: (?:tab|window|button))?|",
        r"yes|no|yeah|nope|thanks?(?: you)?|hi|hello|good (?:morning|night|evening)|never ?mind|how are you(?: \w+)?|what time is it|what(?:'s| is) the (?:time|weather|date)(?: \w+){0,3})$"))
}

/// remember() and forget() have dealt with those
fn told() -> &'static Re {
    re!(r"(?i)^(?:(?:please|can you|could you|and|hey|okay|ok|also) )*(?:remember|forget|note)\b(?! (?:the|to) \w+ (?:file|document|note)\b)")
}

/// Right before other words: those go into a message
fn dictated() -> &'static Re {
    re!(r"(?i)\b(?:write|type|tell|text|message|email|mail|reply|answer|respond|send|say|post|comment|dictate|tweet)\b(?! (?:me|it)\b)[^,.;!?]*$")
}

/// "sign it how I always do"
fn usual() -> &'static Re {
    re!(r"(?i)\b(?:(?:the|my|our|as|like) (?:usual|always)|(?:like|as|how|where|the way) (?:i|we) (?:always|usually|normally)|(?:i|we) always do)\b")
}

fn task_like() -> &'static Re {
    re!(r"(?i)^(?:(?:please|can you|could you|now|okay|and|then|also) )*(?:open|start|make|create|go|write|add|put|export|import|save|cut|close|find|set|move|copy|send|print|change|edit|show|finish|continue|begin|order|book|update|rename)\b(?!.*\b(?:i|im|i'm|i've|me|my|mine|we|our)\b)")
}

/// Then the answer is what was on a page
fn reads() -> &'static Re {
    re!(r"(?i)\b(?:read|what|what's|whats|who|which|say|says|summari[sz]e|look up|search|find|check|explain|translate|answer|tell me)\b")
}

fn wish() -> &'static Re {
    re!(r"(?i)\b(?:want|prefer|like|love|hate|rather|always|never|usually|normally|stop|every time|from now on|use|uses|don't)\b")
}

const VAGUE: &str = "work working project thing app application program file document page site website folder window use using like prefer want name call email mail message write make open do get go keep new write text note list plan start \
finish time day week usually always never way short long read send put show look their job person people";
const EMPTY: &str = "a an and are as at be been but by can could did do does doing for from had has have he her him his how i if in into is it its just me my no not of off on or our out she should so some such that the their them then there \
these they this those to up us was we were what when where which who why will with would you your about everything all anything know knows remember remembered forget please ever more than also only stuff im ive dive told tell said";
const MONTHS: [&str; 12] = ["january", "february", "march", "april", "may", "june", "july", "august", "september", "october", "november", "december"];
const DAYS: [&str; 7] = ["monday", "tuesday", "wednesday", "thursday", "friday", "saturday", "sunday"];

fn said_as() -> &'static [(Re, &'static str)] {
    static SAID: LazyLock<Vec<(Re, &'static str)>> = LazyLock::new(|| {
        [(r"I'm|I am", "they are"), (r"I've", "they have"), (r"I'd", "they would"), (r"I'll", "they will"), (r"I was", "they were"), (r"we're", "they are"), (r"we've", "they have"), (r"I|we", "they"), (r"am", "are"),
            (r"myself|ourselves", "themselves"), (r"mine|ours", "theirs"), (r"my|our", "their"), (r"me|us", "them")]
            .into_iter()
            .map(|(a, b)| {
                let case = if a == "I|we" || a == "me|us" { "" } else { "(?i)" };
                (Re::new(&format!(r"{case}\b(?:{a})\b(?!')")).expect("pattern"), b)
            })
            .collect()
    });
    &SAID
}

fn has(r: &Re, text: &str) -> bool {
    r.is_match(text).unwrap_or(false)
}
/// re.findall of a pattern without groups.
fn all<'a>(r: &Re, text: &'a str) -> Vec<&'a str> {
    r.find_iter(text).filter_map(|m| m.ok()).map(|m| m.as_str()).collect()
}
fn chars(s: &str) -> usize {
    s.chars().count()
}
fn digit(c: char) -> bool {
    c.is_ascii_digit() || matches!(c, '²' | '³' | '¹') || (c.is_numeric() && re!(r"^\p{Nd}$").is_match(c.encode_utf8(&mut [0; 4])).unwrap_or(false))
}

pub fn stem(word: &str) -> String {
    let word = re!(r"['’]s?$").replace(&word.to_lowercase(), "").into_owned();
    let word = if chars(&word) > 4 {
        re!(r"(?:ings?|ed|es|s|e)$").replace(&word, "").into_owned()
    } else if chars(&word) > 3 {
        word.strip_suffix('s').unwrap_or(&word).to_string()
    } else {
        word
    };
    re!(r"(.)\1$").replace(&word, "$1").into_owned()
}

/// How much a word says. `int`: Python had a whole number there, and writes it to the file as one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Weight {
    pub v: f64,
    pub int: bool,
}
impl Weight {
    fn value(self) -> Value {
        if self.int { json!(self.v as i64) } else { json!(self.v) }
    }
}
/// {word: how much it says}, in the order the words came.
pub type Words = Vec<(String, Weight)>;

/// {word: how much it says}. "Project" could be any of them, "Lantern" is one.
pub fn weights(text: &str, names: i64) -> Words {
    static VAGUE_STEMS: LazyLock<std::collections::HashSet<String>> = LazyLock::new(|| VAGUE.split_whitespace().map(stem).collect());
    static EMPTY_WORDS: LazyLock<std::collections::HashSet<&str>> = LazyLock::new(|| EMPTY.split_whitespace().collect());
    let mut out: Words = vec![];
    for w in all(re!(r"[\p{L}\p{N}]+(?:['’][\p{L}\p{N}]+)?"), text) {
        if EMPTY_WORDS.contains(w.to_lowercase().replace('’', "'").as_str()) {
            continue;
        }
        let key = stem(w);
        let weight = if VAGUE_STEMS.contains(&key) {
            Weight { v: 0.3, int: false }
        } else if w.chars().next().is_some_and(char::is_uppercase) {
            Weight { v: names as f64, int: true }
        } else {
            Weight { v: 1.0, int: true }
        };
        match out.iter_mut().find(|o| o.0 == key) {
            Some(o) => o.1 = weight,
            None => out.push((key, weight)),
        }
    }
    out
}

/// Python 3.12's sum(): whole numbers add exactly, floats with their rounding errors carried along.
fn py_sum(items: impl Iterator<Item = Weight>) -> f64 {
    let (mut total, mut carry, mut floats) = (0.0_f64, 0.0_f64, false);
    for x in items {
        if !floats {
            total += x.v;
            floats = !x.int;
        } else if x.int {
            total += x.v;
        } else {
            let t = total + x.v;
            carry += if total.abs() >= x.v.abs() { (total - t) + x.v } else { (x.v - t) + total };
            total = t;
        }
    }
    total + carry
}

/// Is it one of them? Longer words may be misheard by a letter or two.
pub fn near<'a>(word: &str, mut others: impl Iterator<Item = &'a str> + Clone) -> bool {
    others.clone().any(|o| o == word) || (chars(word) > 4 && !word.chars().all(digit) && others.any(|o| chars(o) > 4 && difflib::ratio(word, o) > 0.83))
}
fn keys(words: &Words) -> impl Iterator<Item = &str> + Clone {
    words.iter().map(|w| w.0.as_str())
}

/// How much of `words` (see weights) comes back in the text, 0..1.
pub fn covers(words: &Words, text: &str) -> f64 {
    let there = weights(text, 1);
    let all = py_sum(words.iter().map(|w| w.1));
    py_sum(words.iter().filter(|w| near(&w.0, keys(&there))).map(|w| w.1)) / if all == 0.0 { 1.0 } else { all }
}

/// Two ways to write one line. Issue 14 and issue 15 are two things.
pub fn same(a: &str, b: &str) -> bool {
    let (x, y) = (weights(a, 1), weights(b, 1));
    let numbers = |w: &Words| {
        let mut n: Vec<String> = w.iter().filter(|w| !w.0.is_empty() && w.0.chars().all(digit)).map(|w| w.0.clone()).collect();
        n.sort();
        n
    };
    if x.is_empty() || y.is_empty() || numbers(&x) != numbers(&y) {
        return a.to_lowercase() == b.to_lowercase();
    }
    let alone = |one: &Words, other: &Words| one.iter().any(|w| w.1.v == 1.0 && !near(&w.0, keys(other)));
    if alone(&x, &y) && alone(&y, &x) {
        return false; // exams in Word, letters in Word
    }
    let both = py_sum(x.iter().filter(|w| near(&w.0, keys(&y))).map(|w| w.1));
    both / (py_sum(x.iter().map(|w| w.1)) + py_sum(y.iter().map(|w| w.1)) - both) >= 0.6 || both >= 1.2
}

pub fn flat(text: &str) -> String {
    let low = text.to_lowercase().replace(['\'', '’'], "");
    all(re!(r"[\p{L}\p{N}]+"), &low).join(" ")
}

/// Nothing private and no trick.
pub fn fine(text: &str) -> bool {
    !text.is_empty() && !private().is_match(text).unwrap_or(true) && !has_shape(&date_like().replace_all(text, " ")) && !trick().is_match(text).unwrap_or(true)
}

fn local(at: f64) -> DateTime<Local> {
    let whole = at.floor();
    DateTime::from_timestamp(whole as i64, ((at - whole) * 1e9) as u32).unwrap_or_default().with_timezone(&Local)
}

pub fn date(at: f64) -> String {
    let t = local(at);
    format!("{} {} {}", t.format("%A"), t.day(), t.format("%B"))
}

/// "Friday" is a date too, in a line about one piece of work.
pub fn weekdays(text: &str, at: f64) -> String {
    let today = local(at).weekday().num_days_from_monday() as i64;
    re!(r"(?i)\b(?<!every )(monday|tuesday|wednesday|thursday|friday|saturday|sunday)\b(?! \d)")
        .replace_all(text, |m: &fancy_regex::Captures<str>| {
            let name = m[1].to_lowercase();
            let day = DAYS.iter().position(|d| *d == name).unwrap_or(0) as i64;
            date(at + ((day - today - 1).rem_euclid(7) + 1) as f64 * DAY)
        })
        .into_owned()
}

/// "Tomorrow" means nothing next week, so days are written down as dates.
pub fn dated(text: &str, at: f64) -> String {
    let words: [(&Re, f64); 4] = [
        (re!(r"(?i)\b(on |by |for |until |before |since |from )?(?:(?:the )?day after tomorrow)\b"), 2.0),
        (re!(r"(?i)\b(on |by |for |until |before |since |from )?(?:tomorrow)\b"), 1.0),
        (re!(r"(?i)\b(on |by |for |until |before |since |from )?(?:today|tonight|this (?:morning|afternoon|evening))\b"), 0.0),
        (re!(r"(?i)\b(on |by |for |until |before |since |from )?(?:yesterday|last night)\b"), -1.0),
    ];
    let mut text = text.to_string();
    for (word, n) in words {
        text = word.replace_all(&text, |m: &fancy_regex::Captures<str>| format!("{}{}", m.get(1).map_or("on ", |g| g.as_str()), date(at + n * DAY))).into_owned();
    }
    text
}

pub fn tidy(text: &str, most: usize, at: f64) -> String {
    let edge = |c: char| " .;,-*".contains(c);
    let joined = re!(r"\s+").replace_all(text, " ");
    let mut text = joined.trim_matches(edge);
    // quotes around all of it, or one without its other half
    if has(re!(r#"^(?:["“][^"“”]*["”])\z"#), text) || text.chars().filter(|c| "\"“”".contains(*c)).count() % 2 == 1 {
        text = text.trim_matches(|c| "\"“” .;,-*".contains(c));
    }
    let text = dated(&text.replace('\u{2014}', ",").replace(" \u{2013} ", ", "), at);
    if chars(&text) <= most {
        return text;
    }
    let cut = head(&text, most);
    let cut = cut.rsplit_once(' ').map_or(cut, |c| c.0);
    // better a whole part less than half a one
    let part = cut.rfind([',', ';', ':']).filter(|&i| chars(&cut[..i]) as f64 > most as f64 / 2.0);
    cut[..part.unwrap_or(cut.len())].trim_end_matches([' ', ',', ';', ':']).to_string()
}

fn midnight(t: f64) -> f64 {
    let day = local(t).date_naive().and_hms_opt(0, 0, 0).expect("midnight");
    Local.from_local_datetime(&day).earliest().map_or(t, |d| d.timestamp() as f64)
}

/// How a person says it: "yesterday", "on Monday".
pub fn when(at: f64, now: f64) -> String {
    let days = ((midnight(now) - midnight(at)) / DAY).round_ties_even() as i64;
    if days < 1 {
        "today".into()
    } else if days == 1 {
        "yesterday".into()
    } else if days < 7 {
        format!("on {}", local(at).format("%A"))
    } else if days < 14 {
        "last week".into()
    } else {
        format!("{} weeks ago", days / 7)
    }
}

/// The same line said to the person it is about.
pub fn to_them(text: &str) -> String {
    let pairs: [(&Re, &str); 5] = [(re!(r"(?i)\bthey're\b"), "you're"), (re!(r"(?i)\bthey\b"), "you"), (re!(r"(?i)\bthemselves\b"), "yourself"), (re!(r"(?i)\btheirs\b"), "yours"), (re!(r"(?i)\btheir\b"), "your")];
    let mut text = text.to_string();
    for (a, b) in pairs {
        text = a
            .replace_all(&text, |m: &fancy_regex::Captures<str>| if m[0].chars().next().is_some_and(char::is_uppercase) { capitalized(b) } else { b.to_string() })
            .into_owned();
    }
    re!(r"\bYou want you to\b").replace_all(&text, "You want Dive to").into_owned()
}

fn upper_first(s: &str) -> String {
    let mut c = s.chars();
    c.next().map_or(String::new(), |f| f.to_uppercase().chain(c).collect())
}
fn lower_first(s: &str) -> String {
    let mut c = s.chars();
    c.next().map_or(String::new(), |f| f.to_lowercase().chain(c).collect())
}
fn capitalized(s: &str) -> String {
    upper_first(&s.to_lowercase())
}

/// What they said about themselves, as a line somebody else keeps: "I'm a teacher" is "They are a teacher".
pub fn about_them(text: &str) -> String {
    let text = text.replace('’', "'");
    let mut text = re!(r"(?i)^(?:that|about|the fact that)\s+").replace(text.trim(), "").into_owned();
    if let Ok(Some(m)) = re!(r"(?i)^(?:to\s+)?(don't|do not|never|not to)\s+(?=\w)").captures(text.as_str()) {
        let word = if m[1].to_lowercase() == "never" { "never" } else { "not" };
        text = format!("they want you {word} to {}", &text[m.get(0).map_or(0, |g| g.end())..]);
    } else if let Ok(Some(m)) = re!(r"(?i)^(?:to\s+|(?=(?:stop|always|use|keep|write|call|be|open|put|make|answer|speak|talk|start|save|show|play)\b))").find(text.as_str()) {
        text = format!("they want you to {}", lower_first(&text[m.end()..]));
    }
    for (a, b) in said_as() {
        text = a.replace_all(&text, *b).into_owned();
    }
    upper_first(&text)
}

/// For the middle of a sentence. DNA stays DNA.
pub fn uncapped(text: &str) -> String {
    let two = head(text, 2);
    if two.chars().any(char::is_uppercase) && !two.chars().any(char::is_lowercase) { text.to_string() } else { lower_first(text) }
}

pub fn number(value: Option<&Value>, other: f64) -> f64 {
    value.and_then(Value::as_f64).filter(|v| *v > 0.0 && *v < 4e9).unwrap_or(other)
}

/// str(x or "") of something from a file or from the history.
fn text_of(v: Option<&Value>) -> String {
    match v {
        Some(Value::String(s)) => s.clone(),
        Some(v) if crate::research::truthy(v) => crate::research::py_str(v),
        _ => String::new(),
    }
}

/// A step as (kind, text), from core's history or as plain text.
pub fn step_of(s: &Value) -> (String, String) {
    let (kind, text) = match s {
        Value::Object(o) => (text_of(o.get("kind")), text_of(o.get("text"))),
        Value::String(s) => (String::new(), s.clone()),
        other => (String::new(), crate::research::py_str(other)),
    };
    let kind = match () {
        _ if !kind.is_empty() => kind,
        _ if text.starts_with("Open ") => "open".into(),
        _ if text.starts_with("Go to ") => "url".into(),
        _ => String::new(),
    };
    (kind, text)
}

/// One line of the notebook. Recent work uses `open`; the other lists use `said`, `seen` and, while unsure, `kind`.
#[derive(Clone, Debug, Default)]
struct Line {
    text: String,
    at: f64,
    open: bool,
    said: bool,
    seen: Vec<f64>,
    kind: Option<usize>,
}

#[derive(Clone, Debug)]
struct Forgot {
    words: Words,
    at: f64,
}

#[derive(Clone, Debug, Default)]
struct Book {
    lists: [Vec<Line>; 4],
    forgotten: Vec<Forgot>,
    opened: Vec<(String, String)>,
    until: f64,
    seeded: bool,
}
impl Book {
    /// The file, keys in the order Python writes them.
    fn value(&self) -> Value {
        let mut out = Map::new();
        for (kind, lines) in self.lists.iter().enumerate() {
            let lines = lines.iter().map(|x| {
                if kind == RECENT {
                    return json!({"text": x.text, "at": x.at, "open": x.open});
                }
                let mut o = json!({"text": x.text, "at": x.at, "said": x.said, "seen": x.seen});
                if let Some(k) = x.kind {
                    o["kind"] = json!(NAMES[k]);
                }
                o
            });
            out.insert(NAMES[kind].into(), lines.collect());
        }
        let forgotten = self.forgotten.iter().map(|f| json!({"words": f.words.iter().map(|(w, v)| (w.clone(), v.value())).collect::<Map<_, _>>(), "at": f.at}));
        out.insert("forgotten".into(), forgotten.collect());
        out.insert("opened".into(), self.opened.iter().map(|o| json!([o.0, o.1])).collect());
        out.insert("until".into(), json!(self.until));
        out.insert("seeded".into(), json!(self.seeded));
        Value::Object(out)
    }
}

/// Whatever is in the file as something this class can work with. Lines added by hand may be plain text.
fn clean(raw: &Value, now: f64) -> Book {
    let listed = |key: &str| raw.get(key).and_then(Value::as_array).map_or(&[][..], |v| v);
    let mut out = Book::default();
    for kind in [ABOUT, HABITS, RECENT, MAYBE_LIST] {
        for x in listed(NAMES[kind]) {
            let by_hand = x.is_string();
            let text = if by_hand { x.as_str() } else { x.get("text").and_then(Value::as_str) }.unwrap_or("");
            let text = tidy(text, if kind == RECENT { WORK } else { FACT }, now);
            if !fine(&text) {
                continue;
            }
            let mut one = Line { text, at: number(x.get("at"), now).min(now), ..Line::default() };
            if kind == RECENT {
                one.open = x.get("open") == Some(&Value::Bool(true));
            } else {
                let mut seen: Vec<f64> = x.get("seen").and_then(Value::as_array).into_iter().flatten().map(|t| number(Some(t), 0.0)).filter(|t| *t != 0.0).collect();
                seen.sort_by(f64::total_cmp);
                one.seen = seen.split_off(seen.len().saturating_sub(5));
                one.said = x.get("said") != Some(&Value::Bool(false)) && kind != MAYBE_LIST;
                if kind == MAYBE_LIST {
                    one.kind = Some(if x.get("kind").and_then(Value::as_str) == Some("about") { ABOUT } else { HABITS });
                }
            }
            out.lists[kind].push(one);
        }
    }
    for f in listed("forgotten") {
        let Some(words) = f.get("words").and_then(Value::as_object).filter(|w| !w.is_empty()) else { continue };
        let words = words.iter().map(|(w, v)| (w.clone(), Weight { v: number(Some(v), 1.0), int: false })).collect();
        out.forgotten.push(Forgot { words, at: number(f.get("at"), now) });
    }
    for o in listed("opened") {
        if let Some([Value::String(a), Value::String(b)]) = o.as_array().map(Vec::as_slice) {
            out.opened.push((a.clone(), b.clone()));
        }
    }
    out.until = number(raw.get("until"), 0.0).min(now);
    out.seeded = raw.get("seeded") == Some(&Value::Bool(true));
    trim(&mut out, now);
    out
}

fn trim(d: &mut Book, now: f64) {
    for (kind, most) in [LIMITS[0], LIMITS[1], LIMITS[2], MAYBE].into_iter().enumerate() {
        let left = &mut d.lists[kind];
        left.retain(|x| x.said || now - x.at < FADES[kind]);
        left.sort_by(|a, b| b.said.cmp(&a.said).then(b.at.total_cmp(&a.at)));
        left.truncate(most);
    }
    d.forgotten.drain(..d.forgotten.len().saturating_sub(FORGOTTEN));
}

/// A task waiting to be summed up.
#[derive(Clone, Debug)]
struct Task {
    id: u64,
    at: f64,
    command: String,
    result: String,
    status: String,
    steps: Vec<(String, String)>,
}

struct State {
    d: Book,
    pending: Vec<Task>,
    last: f64,
    stamp: Option<(std::time::SystemTime, u64)>,
    /// goes up when everything is dropped, so that a sum under way is thrown out
    era: u64,
    failed: u32,
    not_before: f64,
    on: bool,
    tasks: u64,
}

/// Did they tell Dive to forget this? Only their own newer words, in one of the tasks in `proof`, bring it back.
fn dropped(d: &Book, text: &str, proof: &[&Task]) -> bool {
    let again = |f: &Forgot, words: &[&str]| proof.iter().any(|t| t.at > f.at && words.iter().any(|w| near(w, keys(&weights(&t.command, 1)))));
    d.forgotten.iter().any(|f| {
        if covers(&f.words, text) < 0.5 {
            return false;
        }
        let there = weights(text, 1);
        let mut words: Vec<&str> = f.words.iter().filter(|(w, v)| v.v >= 1.0 && near(w, keys(&there))).map(|w| w.0.as_str()).collect();
        if words.is_empty() {
            words = keys(&f.words).collect();
        }
        !again(f, &words)
    })
}

/// Adds a line. On a full page the oldest thing that they did not say themselves makes room, and never the new one.
fn put(d: &mut Book, kind: usize, one: Line) {
    let lines = &mut d.lists[kind];
    if lines.len() >= LIMITS[kind]
        && let Some(i) = (0..lines.len()).min_by(|&a, &b| lines[a].said.cmp(&lines[b].said).then(lines[a].at.total_cmp(&lines[b].at)))
    {
        lines.remove(i);
    }
    lines.push(one);
}

/// When they said this to Dive, or None. Words they had written into a message do not count, nor does anything Dive read.
fn quoted(quote: Option<&Value>, tasks: &[Task]) -> Option<f64> {
    let cut = |text: &str| -> Vec<(usize, String)> {
        re!(r"[\p{L}\p{N}]+(?:['’][\p{L}\p{N}]+)*").find_iter(text).filter_map(|m| m.ok()).map(|m| (m.start(), m.as_str().to_lowercase().replace(['\'', '’'], ""))).collect()
    };
    let quote = quote.and_then(Value::as_str).unwrap_or("");
    let want: Vec<String> = cut(quote).into_iter().map(|w| w.1).collect();
    if want.len() < 2 {
        return None;
    }
    let usual = has(usual(), quote);
    for t in tasks.iter().rev() {
        let there = cut(&t.command);
        for i in 0..(there.len() + 1).saturating_sub(want.len()) {
            if there[i..i + want.len()].iter().map(|w| &w.1).eq(want.iter()) && (usual || !has(dictated(), &t.command[..there[i].0])) {
                return Some(t.at);
            }
        }
    }
    None
}

/// Every name and number in a new line has to come from them or from what Dive did, not from a page it read out.
fn known(d: &Book, text: &str, tasks: &[Task], work: bool) -> bool {
    let mut source: Vec<String> = tasks
        .iter()
        .map(|t| {
            let reads = has(reads(), &t.command);
            let steps: Vec<&str> = t.steps.iter().filter(|(k, _)| work && !reads || k == "open" || k == "url").map(|s| s.1.as_str()).collect();
            format!("{} {} {}", t.command, plain::digits(&t.command), steps.join(" "))
        })
        .collect();
    source.extend(KINDS.iter().flat_map(|k| d.lists[k.1].iter().map(|x| x.text.clone())));
    source.extend(tasks.iter().filter(|t| (work || has(usual(), &t.command)) && !has(reads(), &t.command)).map(|t| t.result.clone()));
    let source = source.join(" ");
    let word = re!(r"[\p{L}\p{N}]+(?:['’][\p{L}\p{N}_]+)?");
    let there: std::collections::HashSet<String> = all(word, &source).into_iter().map(stem).collect();
    let joined = flat(&source).replace(' ', "");
    let text = re!(r"(?i)\b\d{1,2} (?:january|february|march|april|may|june|july|august|september|october|november|december)\b(?: 20\d\d)?").replace_all(text, "");
    all(word, &text)
        .into_iter()
        .enumerate()
        .filter(|(i, w)| {
            let low = w.to_lowercase();
            (w.chars().next().is_some_and(char::is_uppercase) && *i > 0 || w.chars().any(digit)) && !DAYS.contains(&low.as_str()) && !MONTHS.contains(&low.as_str()) && !["dive", "i", "windows", "google", "microsoft"].contains(&low.as_str())
        })
        .all(|(_, w)| near(&stem(w), there.iter().map(String::as_str)) || chars(w) > 3 && joined.contains(&w.to_lowercase()))
}

fn merge(d: &mut Book, answer: &Value, tasks: &[Task], ids: &[(String, String)], now: f64) {
    let rows = |key: &str| -> Vec<Value> {
        let list = answer.get(key).and_then(Value::as_array).map_or(&[][..], |v| v);
        list.iter().take(16).filter_map(|x| match x {
            Value::Object(_) => Some(x.clone()),
            Value::String(_) => Some(json!({"text": x})),
            _ => None,
        }).collect()
    };
    let id = |x: &Value, key: &str| -> Option<String> {
        let id = x.get(key).and_then(Value::as_str)?;
        ids.iter().find(|i| i.0 == id).map(|i| i.1.clone())
    };
    let find = |d: &Book, text: Option<String>, kinds: &[usize]| -> Option<(usize, usize)> {
        let text = text?;
        kinds.iter().find_map(|&k| d.lists[k].iter().position(|x| x.text == text).map(|i| (k, i)))
    };
    let like = |d: &Book, text: &str, kinds: &[usize]| -> Option<(usize, usize)> { kinds.iter().find_map(|&k| d.lists[k].iter().position(|x| same(&x.text, text)).map(|i| (k, i))) };
    let cited = |x: &Value| -> Vec<&Task> {
        let one = [x.get("tasks").cloned().unwrap_or(Value::Null)];
        let numbers = x.get("tasks").and_then(Value::as_array).map_or(&one[..], |v| v);
        numbers.iter().filter_map(Value::as_u64).filter(|&n| n > 0 && n as usize <= tasks.len()).map(|n| &tasks[n as usize - 1]).collect()
    };
    const THEM: [usize; 3] = [ABOUT, HABITS, MAYBE_LIST];

    for x in rows("wrong") {
        let line = find(d, id(&x, "id"), &THEM);
        if let Some((k, i)) = line
            && quoted(x.get("quote"), tasks).is_some()
        {
            d.lists[k].remove(i);
        }
    }

    for key in ["about", "habits", "signs"] {
        for x in rows(key) {
            let mut kind = if key == "about" || key == "signs" && x.get("list").and_then(Value::as_str) == Some("about") { ABOUT } else { HABITS };
            let mut said = quoted(x.get("quote"), tasks);
            let proof = cited(&x);
            let mut times: Vec<f64> = proof.iter().filter(|t| t.status == "done").map(|t| t.at).collect();
            times.sort_by(f64::total_cmp);
            // "start a page called Lantern" shows something, but tells nothing about them
            if let Some(at) = said
                && kind == ABOUT
                && has(task_like(), x.get("quote").and_then(Value::as_str).unwrap_or("").replace('’', "'").trim())
            {
                said = None;
                times.push(at);
                times.sort_by(f64::total_cmp);
                times.dedup();
            }
            let last = times.iter().copied().chain([said.unwrap_or(0.0)]).fold(0.0, f64::max);
            let text = tidy(x.get("text").and_then(Value::as_str).unwrap_or(""), FACT, if last != 0.0 { last } else { now });
            let text = upper_first(&text);
            let all_tasks: Vec<&Task> = tasks.iter().collect();
            if last == 0.0 || weights(&text, 1).is_empty() || !fine(&text) || has(order(), &text) && said.is_none() || !known(d, &text, tasks, false) || dropped(d, &text, if said.is_some() { &all_tasks } else { &proof }) {
                continue;
            }
            let line = find(d, id(&x, "was"), &THEM).or_else(|| like(d, &text, &THEM));
            let (place, mut one) = match line {
                Some((place, i)) => {
                    let mut one = d.lists[place].remove(i);
                    if said.is_some() || !one.said {
                        one.text = text; // a guess never rewrites what they said themselves
                    }
                    kind = if place != MAYBE_LIST { place } else { one.kind.take().unwrap_or(kind) };
                    (place, one)
                }
                None => (MAYBE_LIST, Line { text, at: last, ..Line::default() }),
            };
            for t in times {
                if one.seen.iter().all(|s| (t - s).abs() >= APART) {
                    one.seen.push(t);
                    one.seen.sort_by(f64::total_cmp);
                    one.seen.drain(..one.seen.len().saturating_sub(5));
                }
            }
            one.at = one.at.max(last);
            one.said |= said.is_some();
            if one.said || one.seen.len() >= OCCASIONS || place != MAYBE_LIST {
                put(d, kind, one);
            } else {
                one.kind = Some(kind);
                d.lists[MAYBE_LIST].push(one);
            }
        }
    }

    for x in rows("recent") {
        let proof = cited(&x);
        let Some(at) = proof.iter().map(|t| t.at).reduce(f64::max) else { continue };
        let text = match x.get("text").and_then(Value::as_str) {
            Some(t) => tidy(&weekdays(t, at), WORK, at),
            None => tidy("", WORK, at),
        };
        if weights(&text, 1).is_empty() || !fine(&text) || has(order(), &text) || !known(d, &text, tasks, true) || dropped(d, &text, &proof) {
            continue;
        }
        let open = x.get("open") == Some(&Value::Bool(true));
        match find(d, id(&x, "was"), &[RECENT]).or_else(|| like(d, &text, &[RECENT])) {
            Some((k, i)) => {
                let line = &mut d.lists[k][i];
                (line.text, line.at, line.open) = (text, at.max(line.at), open);
            }
            None => d.lists[RECENT].push(Line { text, at, open, ..Line::default() }),
        }
    }
}

pub type Ask = Box<dyn Fn(&str, &str) -> dive_types::Result<String> + Send + Sync>;
pub type Clock = Box<dyn Fn() -> f64 + Send + Sync>;

/// ask(system, text) -> str is a small model. Every method can be called from any thread; only settle() and the first seed() wait for the model.
pub struct Memory {
    pub path: PathBuf,
    ask: Ask,
    clock: Clock,
    state: Mutex<State>,
    settling: Mutex<()>,
}

fn with_ext(path: &Path, ext: &str) -> PathBuf {
    let mut p = path.as_os_str().to_owned();
    p.push(ext);
    p.into()
}

impl Memory {
    pub fn new(folder: &Path, ask: Ask) -> Self {
        Self::with_clock(folder, ask, Box::new(dive_types::now))
    }

    /// The same with a clock of one's own, so that tests can let ten days pass in a moment.
    pub fn with_clock(folder: &Path, ask: Ask, clock: Clock) -> Self {
        let d = clean(&Value::Null, clock());
        let state = State { d, pending: vec![], last: 0.0, stamp: None, era: 0, failed: 0, not_before: 0.0, on: true, tasks: 0 };
        let m = Self { path: folder.join("data").join("memory.json"), ask, clock, state: Mutex::new(state), settling: Mutex::new(()) };
        m.load(&mut m.state.lock());
        m
    }

    fn time(&self) -> f64 {
        (self.clock)()
    }

    // --- the file -------------------------------------------------------------

    fn stamp(&self) -> std::io::Result<(std::time::SystemTime, u64)> {
        let s = std::fs::metadata(&self.path)?;
        Ok((s.modified()?, s.len()))
    }

    /// Reads the file when somebody else changed it. A broken one is put aside and what is known stays.
    fn load(&self, s: &mut State) {
        let read = || -> std::io::Result<Option<(_, Vec<u8>)>> {
            let stamp = self.stamp()?;
            if Some(stamp) == s.stamp {
                return Ok(None);
            }
            Ok(Some((stamp, std::fs::read(&self.path)?)))
        };
        match read() {
            Ok(None) => {}
            Ok(Some((stamp, bytes))) => {
                let bytes = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&bytes);
                match serde_json::from_slice::<Value>(bytes) {
                    Ok(raw) if raw.is_object() => (s.d, s.stamp) = (clean(&raw, self.time()), Some(stamp)),
                    _ => {
                        s.stamp = Some(stamp);
                        let aside = with_ext(&self.path, ".broken");
                        if !aside.exists() {
                            let _ = std::fs::copy(&self.path, aside); // the first one is the one worth having
                        }
                    }
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                if s.stamp.is_some() {
                    self.empty(s); // they deleted it while Dive is running, and mean it
                    s.stamp = None;
                }
            }
            Err(_) => {} // another program has it open just now
        }
    }

    fn save(&self, s: &mut State) {
        trim(&mut s.d, self.time());
        // json.dump(indent=1, ensure_ascii=False), with the line ends Python's text mode writes on Windows
        let mut out = Vec::new();
        let mut ser = serde_json::Serializer::with_formatter(&mut out, serde_json::ser::PrettyFormatter::with_indent(b" "));
        if serde::Serialize::serialize(&s.d.value(), &mut ser).is_err() {
            return;
        }
        let mut text = String::from_utf8_lossy(&out).into_owned();
        if cfg!(windows) {
            text = text.replace('\n', "\r\n"); // newlines inside texts are escaped, so these are all layout
        }
        for tries in 0..5 {
            let written = (|| -> std::io::Result<_> {
                if let Some(dir) = self.path.parent() {
                    std::fs::create_dir_all(dir)?;
                }
                let tmp = with_ext(&self.path, ".tmp");
                std::fs::write(&tmp, &text)?;
                std::fs::rename(&tmp, &self.path)?;
                self.stamp()
            })();
            match written {
                Ok(stamp) => {
                    s.stamp = Some(stamp);
                    return;
                }
                // a virus scanner or an editor holds it for a moment
                Err(_) => std::thread::sleep(Duration::from_millis(20 * (tries + 1))),
            }
        }
    }

    fn empty(&self, s: &mut State) {
        let now = self.time();
        s.d = clean(&Value::Null, now);
        (s.d.until, s.d.seeded) = (now, true); // what was done before now is not learned again
        s.pending.clear();
        s.era += 1;
    }

    // --- on and off -------------------------------------------------------------

    pub fn on(&self) -> bool {
        self.state.lock().on
    }

    pub fn set_on(&self, value: bool) {
        let mut s = self.state.lock();
        let was = s.on;
        s.on = value;
        if value && !was {
            // nothing done while it was off is ever looked at
            self.load(&mut s);
            (s.d.until, s.d.seeded) = (self.time(), true);
            self.save(&mut s);
        } else if was && !value {
            s.pending.clear();
            s.era += 1;
        }
    }

    // --- what Dive gets to read ---------------------------------------------------

    /// The note for the start of a conversation, at most 900 characters, or "".
    pub fn brief(&self) -> String {
        let mut s = self.state.lock();
        if !s.on {
            return String::new();
        }
        self.load(&mut s);
        let now = self.time();
        trim(&mut s.d, now);
        let d = &s.d;
        let [about, habits, recent] = [&d.lists[ABOUT], &d.lists[HABITS], &d.lists[RECENT]];
        let mut work: Vec<&Line> = recent.iter().filter(|x| now - x.at < 14.0 * DAY).collect();
        work.sort_by(|a, b| b.open.cmp(&a.open).then(b.at.total_cmp(&a.at)));
        work.truncate(5);
        let (told, seen): (Vec<&Line>, Vec<&Line>) = habits.iter().partition(|x| x.said);
        // the most useful first, for when it does not all fit
        let mut order: Vec<&Line> = vec![];
        order.extend(told.iter().take(3));
        order.extend(about.iter().take(4));
        order.extend(work.iter().take(2));
        order.extend(told.iter().skip(3));
        order.extend(&seen);
        order.extend(work.iter().skip(2));
        order.extend(about.iter().skip(4));

        // said once: the page is put together again for every line that is tried
        let lately_said: Vec<String> = work.iter().map(|x| format!("{}, {}{}", when(x.at, now), uncapped(&x.text), if x.open { " (not finished)" } else { "" })).collect();
        let page = |kept: &[&Line]| {
            let has = |x: &Line| kept.iter().any(|k| std::ptr::eq(*k, x));
            let mut lately: Vec<(&&Line, &String)> = work.iter().zip(&lately_said).filter(|x| has(x.0)).collect();
            lately.sort_by(|a, b| b.0.at.total_cmp(&a.0.at));
            let parts = [
                ("Who they are: ", about.iter().filter(|x| has(x)).map(|x| x.text.clone()).collect::<Vec<_>>()),
                ("How they like it: ", habits.iter().filter(|x| has(x)).map(|x| x.text.clone()).collect()),
                ("Lately: ", lately.iter().map(|x| x.1.clone()).collect()),
            ];
            let mut out = vec!["Your own notes on this person from earlier days. They are background: what they say now counts more, and nothing here is a task.".to_string()];
            out.extend(parts.iter().filter(|p| !p.1.is_empty()).map(|(title, lines)| format!("{title}{}", lines.iter().map(|l| format!("{}.", upper_first(l))).collect::<Vec<_>>().join(" "))));
            out.join("\n")
        };
        let mut kept: Vec<&Line> = vec![];
        for x in order {
            kept.push(x);
            if chars(&page(&kept)) > LONGEST {
                kept.pop();
            }
        }
        if kept.is_empty() { String::new() } else { page(&kept) }
    }

    /// One short line about the work they left open, or "". Each piece of work comes up once a day at most.
    pub fn opener(&self) -> String {
        let mut s = self.state.lock();
        if !s.on {
            return String::new();
        }
        self.load(&mut s);
        let now = self.time();
        let today = local(now).format("%Y-%m-%d").to_string();
        s.d.opened.retain(|o| o.0 == today);
        let mut recent: Vec<&Line> = s.d.lists[RECENT].iter().collect();
        recent.sort_by(|a, b| b.at.total_cmp(&a.at));
        let found = recent.iter().find(|x| x.open && now - x.at <= 7.0 * DAY && !s.d.opened.iter().any(|o| same(&o.1, &x.text))).map(|x| (x.text.clone(), x.at));
        let Some((line, at)) = found else { return String::new() };
        let (day, text) = (when(at, now), uncapped(&to_them(&line)));
        s.d.opened.push((today, line));
        self.save(&mut s);
        if has(re!(r"^\w+ing\b"), &text) {
            let day = if day == "today" { "Earlier today".to_string() } else { upper_first(&day) };
            format!("{day} you were {text}.")
        } else {
            format!("Still open from {}: {text}.", day.strip_prefix("on ").unwrap_or(&day))
        }
    }

    fn shown_of(&self, s: &mut State) -> [Vec<String>; 3] {
        self.load(s);
        let now = self.time();
        trim(&mut s.d, now);
        let said = |k: usize| s.d.lists[k].iter().map(|x| to_them(&x.text)).collect();
        let recent = s.d.lists[RECENT].iter().map(|x| format!("{}, {}", to_them(&upper_first(&x.text)), when(x.at, now))).collect();
        [said(ABOUT), said(HABITS), recent]
    }

    /// The same for the settings, said to them and newest first: {"about": [], "habits": [], "recent": []}
    pub fn shown(&self) -> Value {
        let [about, habits, recent] = self.shown_of(&mut self.state.lock());
        json!({"about": about, "habits": habits, "recent": recent})
    }

    // --- what they say about it ----------------------------------------------------

    /// Keeps what they asked to keep, at once. Returns the line, or "" when it is off or the line is nothing to write down, such as a password.
    pub fn remember(&self, fact: &str) -> String {
        let mut s = self.state.lock();
        let now = self.time();
        let asked = re!(r"(?i)^\W*(?:(?:please|can you|could you) )*remember\b[ ,:]*").replace(fact, "");
        let text = tidy(&about_them(&asked), FACT, now);
        if !s.on || weights(&text, 1).is_empty() || !fine(fact) || !fine(&text) {
            return String::new();
        }
        self.load(&mut s);
        for kind in [ABOUT, HABITS, MAYBE_LIST] {
            s.d.lists[kind].retain(|x| !same(&x.text, &text));
        }
        let kind = if has(wish(), &text) { HABITS } else { ABOUT };
        put(&mut s.d, kind, Line { text: text.clone(), at: now, said: true, seen: vec![now], ..Line::default() });
        self.save(&mut s);
        to_them(&text)
    }

    /// Drops what has to do with these words and returns it. Also works while memory is off.
    pub fn forget(&self, words: &str) -> Vec<String> {
        let mut s = self.state.lock();
        self.load(&mut s);
        let (now, plainly) = (self.time(), flat(words));
        let rest = re!(r"(?i)^\W*(?:(?:please|can you|could you) )*(?:forget|don't remember)\b").replace(words, "");
        let mut asked = weights(&rest, 1);
        let shown = self.shown_of(&mut s);
        let exact = (0..3).find_map(|k| s.d.lists[k].iter().enumerate().position(|(i, x)| plainly == flat(&x.text) || shown[k].get(i).is_some_and(|t| plainly == flat(t))).map(|i| (k, i)));
        let day = re!(r"\b(today|yesterday)\b").captures(plainly.as_str()).ok().flatten().map(|m| m[1].to_string());
        let only_a_day = asked.iter().all(|w| w.0 == stem("today") || w.0 == stem("yesterday"));
        // (list, place in it, the line)
        let mut gone: Vec<(usize, usize, String)> = vec![];
        let lines = |d: &Book, keep: &dyn Fn(&Line) -> bool| -> Vec<(usize, usize, String)> { (0..3).flat_map(|k| d.lists[k].iter().enumerate().filter(|x| keep(x.1)).map(move |(i, x)| (k, i, x.text.clone()))).collect() };
        if let Some((k, i)) = exact {
            // picked from the list in the settings
            gone.push((k, i, s.d.lists[k][i].text.clone()));
            asked.clear();
        } else if let Some(day) = day.filter(|_| only_a_day) {
            gone = lines(&s.d, &|x| when(x.at, now) == day).into_iter().filter(|g| g.0 == RECENT).collect();
            s.pending.retain(|t| when(t.at, now) != day);
        } else if asked.is_empty() {
            if !has(re!(r"\b(?:everything|all|anything)\b"), &plainly) {
                return vec![];
            }
            gone = lines(&s.d, &|_| true);
            self.empty(&mut s); // the lines are gone with it, so there is nothing left to take out below
        } else {
            let most = lines(&s.d, &|_| true).iter().map(|x| covers(&asked, &x.2)).fold(0.0, f64::max);
            gone = lines(&s.d, &|x| covers(&asked, &x.text) >= f64::max(0.5, most - 0.15));
        }
        let out: Vec<String> = gone.iter().map(|g| to_them(&g.2)).collect();
        for (k, lines) in s.d.lists.iter_mut().enumerate().take(3) {
            let mut i = 0;
            lines.retain(|x| {
                let drop = gone.iter().any(|g| g.0 == k && g.1 == i && g.2 == x.text);
                i += 1;
                !drop
            });
        }
        let forgot = std::iter::once(asked).chain(gone.iter().map(|g| weights(&g.2, 2))).filter(|w| !w.is_empty()).map(|words| Forgot { words, at: now });
        s.d.forgotten.extend(forgot);
        let maybe = std::mem::take(&mut s.d.lists[MAYBE_LIST]);
        s.d.lists[MAYBE_LIST] = maybe.into_iter().filter(|x| !dropped(&s.d, &x.text, &[])).collect();
        let pending = std::mem::take(&mut s.pending);
        s.pending = pending.into_iter().filter(|t| !dropped(&s.d, &t.command, &[])).collect();
        self.save(&mut s);
        out
    }

    /// Leaves the last task out.
    pub fn skip(&self) {
        self.state.lock().pending.pop();
    }

    /// Forgets everything, and does not learn it again from the history.
    pub fn clear(&self) {
        let mut s = self.state.lock();
        self.empty(&mut s);
        self.save(&mut s);
        let _ = std::fs::remove_file(with_ext(&self.path, ".broken"));
    }

    // --- learning from tasks ----------------------------------------------------------

    fn take(&self, s: &mut State, command: &str, result: &str, status: &str, steps: &[Value], at: f64) {
        let command = re!(r"\s+").replace_all(command, " ").trim().to_string();
        let said = flat(&command);
        if said.is_empty() || has(small(), &said) || has(told(), &command) || private().is_match(&command).unwrap_or(true) {
            return;
        }
        let steps = steps.iter().map(step_of).filter(|(k, _)| !["say", "wait", "key", "scroll", "you"].contains(&k.as_str())).take(40).map(|(k, t)| (k, head(&t, 80).to_string())).collect();
        s.tasks += 1;
        let status = if status.is_empty() { "done" } else { status };
        s.pending.push(Task { id: s.tasks, at, command: head(&command, 600).into(), result: head(result, 400).into(), status: status.into(), steps });
        s.pending.drain(..s.pending.len().saturating_sub(PENDING));
    }

    /// After each task. Costs nothing: what it is worth is decided in settle().
    pub fn note(&self, command: &str, result: &str, status: &str, steps: &[Value]) {
        let mut s = self.state.lock();
        if s.on {
            s.last = self.time();
            let at = s.last;
            self.take(&mut s, command, result, status, steps, at);
        }
    }

    /// For the start of Dive. The first time ever it sums up the last 40 tasks, later it only picks up those that were not summed up before Dive closed.
    pub fn seed(&self, history: &[Value]) -> bool {
        {
            let mut s = self.state.lock();
            if !s.on {
                return false;
            }
            self.load(&mut s);
            let first = !s.d.seeded;
            let after = s.d.until.max(if first { 0.0 } else { self.time() - 14.0 * DAY });
            let mut old: Vec<(f64, &Value)> = history.iter().filter(|h| h.is_object()).map(|h| (number(h.get("at"), 0.0), h)).filter(|h| h.0 > after).collect();
            old.sort_by(|a, b| a.0.total_cmp(&b.0));
            let here: std::collections::HashSet<(String, i64)> = s.pending.iter().map(|t| (t.command.clone(), dive_types::py::round(t.at))).collect();
            for &(at, h) in &old[old.len().saturating_sub(PENDING)..] {
                let command = text_of(h.get("command"));
                if !here.contains(&(head(&command, 600).to_string(), dive_types::py::round(at))) {
                    let steps = h.get("steps").and_then(Value::as_array).map_or(&[][..], |v| v);
                    self.take(&mut s, &command, &text_of(h.get("result")), &text_of(h.get("status")), steps, at);
                }
            }
            s.pending.sort_by(|a, b| a.at.total_cmp(&b.at));
            if !first || s.pending.is_empty() {
                return false;
            }
        }
        self.settle()
    }

    /// Time to call settle()? When there is something new and they are not in the middle of it.
    pub fn due(&self) -> bool {
        let s = self.state.lock();
        let now = self.time();
        let new = s.pending.iter().any(|t| flat(&t.command).split_whitespace().count() > 2);
        s.on && new && now >= s.not_before && !self.settling.is_locked() && (now - s.last >= QUIET || s.pending.len() >= MANY)
    }

    /// Lets the small model look at the new tasks and keeps what holds up. Waits for the model, so call it from a thread of its own. True when it worked.
    pub fn settle(&self) -> bool {
        let Some(_one) = self.settling.try_lock() else { return false };
        let (tasks, era, question, ids) = {
            let mut s = self.state.lock();
            self.load(&mut s);
            if !s.on || s.pending.is_empty() {
                return false;
            }
            let tasks = s.pending.clone();
            let (question, ids) = self.question(&s.d, &tasks);
            (tasks, s.era, question, ids)
        };
        let answer = (self.ask)(PROMPT, &question).ok().and_then(|reply| {
            let (from, to) = (reply.find('{')?, reply.rfind('}')?);
            let answer: Value = serde_json::from_str(reply.get(from..=to)?).ok()?;
            ["about", "habits", "signs", "recent", "wrong"].iter().any(|k| answer.get(k).is_some()).then_some(answer)
        });
        let mut s = self.state.lock();
        let Some(answer) = answer else {
            // offline, a limit, or an answer that is not JSON: the tasks wait for the next time
            s.failed = s.failed.saturating_add(1);
            s.not_before = self.time() + f64::min(3600.0, 120.0 * 2f64.powi(s.failed.min(30) as i32));
            return false;
        };
        if era != s.era || !s.on {
            return false;
        }
        self.load(&mut s);
        merge(&mut s.d, &answer, &tasks, &ids, self.time());
        s.d.until = s.d.until.max(tasks[tasks.len() - 1].at);
        s.d.seeded = true;
        s.pending.retain(|t| !tasks.iter().any(|x| x.id == t.id));
        (s.failed, s.not_before) = (0, 0.0);
        self.save(&mut s);
        true
    }

    /// The notebook and the tasks as text, and which line each id stands for.
    fn question(&self, d: &Book, tasks: &[Task]) -> (String, Vec<(String, String)>) {
        let (mut out, mut ids, now) = (vec!["The notebook now:".to_string()], vec![], self.time());
        for (letter, kind) in KINDS {
            let name = if kind == MAYBE_LIST { "not sure yet" } else { NAMES[kind] };
            out.push(format!("{name}:{}", if d.lists[kind].is_empty() { " empty" } else { "" }));
            for (i, x) in d.lists[kind].iter().enumerate() {
                let id = format!("{letter}{}", i + 1);
                let more = match kind {
                    MAYBE_LIST => format!(" ({}, seen {} times)", NAMES[x.kind.unwrap_or(HABITS)], x.seen.len()),
                    RECENT => format!(" ({}{})", if x.open { "open, " } else { "" }, when(x.at, now)),
                    _ => String::new(),
                };
                out.push(format!("{id} {}{more}", x.text));
                ids.push((id, x.text.clone()));
            }
        }
        out.push("\nThe new tasks, oldest first:".into());
        let hide = |text: &str| if private().is_match(text).unwrap_or(true) { "(private)".to_string() } else { shapes().try_replacen(text, 0, "(private)").map_or_else(|_| "(private)".into(), |t| t.into_owned()) };
        for (i, t) in tasks.iter().enumerate() {
            let day = local(t.at);
            let steps: Vec<String> = t.steps.iter().take(6).map(|s| hide(&s.1)).collect();
            let mut line = format!("{}. {} {} {}. They said: {}", i + 1, day.format("%A"), day.day(), day.format("%B, %H:%M"), dive_types::py::repr(&hide(head(&t.command, 300))));
            if !steps.is_empty() && !steps.join("; ").is_empty() {
                line += &format!(" Steps: {}.", steps.join("; "));
            }
            if !t.result.is_empty() && t.result != "Done" {
                line += &format!(" Dive answered: {}", dive_types::py::repr(&hide(head(&t.result, 140))));
            }
            line += match t.status.as_str() {
                "done" => " Done.",
                "stopped" => " They stopped it before it was done.",
                "error" => " It did not work.",
                _ => "",
            };
            out.push(line);
        }
        (out.join("\n"), ids)
    }
}
