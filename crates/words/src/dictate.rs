//! The text of dictation: what was said as one writes it, without a model. Signs that are said aloud, numbers, times, dates, money and addresses,
//! spacing and capitals for what stands before it, and finding words again to change them.
//!
//! The speech models set signs themselves and begin every sentence with a capital, also when somebody only stopped to think. So what is typed next may
//! take back a full stop that nobody said.
use std::collections::HashSet;
use std::sync::LazyLock;

use crate::access::{Case, Part, Unit, letter, words};
use crate::pat::{Captures, Pat};
use crate::plain::{digits, whole};
use crate::wake::{like, sound};

/// Stands in the text where they paused.
const PAUSE: char = '\u{1}';

/// What comes before, and how they dictate.
#[derive(Clone, Debug, Default)]
pub struct Before {
    /// the text left of the cursor
    pub text: String,
    /// its last sign was set by the speech model, not said
    pub guessed: bool,
    /// they say their commas and full stops, so the ones of the speech model are left out
    pub signs: bool,
    pub caps: bool,
    /// no space before the next words
    pub glued: bool,
}
/// First so many characters go, then this is typed.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Typing {
    pub back: usize,
    pub text: String,
    pub guessed: bool,
    pub signs: bool,
}

#[derive(Clone, Copy, PartialEq)]
enum Glue {
    /// like a comma: to the word before it
    Left,
    /// like an opening bracket: to the word after it
    Right,
    Both,
    None,
}
use Glue::{Both, Left, Right};
/// How a sign is said, what it is, how it stands between words, and whether the name is also an everyday word.
const SIGNS: &[(&str, &str, Glue, bool)] = &[
    ("comma", ",", Left, true), ("coma", ",", Left, true), ("full stop", ".", Left, true), ("fullstop", ".", Left, false), ("period", ".", Left, true), ("question mark", "?", Left, true), ("exclamation mark", "!", Left, true), ("exclamation point", "!", Left, true),
    ("semicolon", ";", Left, true), ("semi colon", ";", Left, true), ("colon", ":", Left, true), ("ellipsis", "...", Left, true), ("dot dot dot", "...", Left, false), ("em dash", "\u{2014}", Glue::None, true), ("en dash", "\u{2013}", Glue::None, true), ("dash", "-", Glue::None, true),
    ("hyphen", "-", Both, true), ("open quotes", "\"", Right, false), ("open quote", "\"", Right, false), ("begin quote", "\"", Right, false), ("close quotes", "\"", Left, false), ("close quote", "\"", Left, false), ("closed quote", "\"", Left, false), ("end quote", "\"", Left, false),
    ("unquote", "\"", Left, false), ("quote", "\"", Right, true), ("open single quote", "'", Right, false), ("close single quote", "'", Left, false), ("apostrophe", "'", Both, true), ("open parenthesis", "(", Right, false), ("open parentheses", "(", Right, false), ("open paren", "(", Right, false),
    ("open round bracket", "(", Right, false), ("close parenthesis", ")", Left, false), ("close parentheses", ")", Left, false), ("close paren", ")", Left, false), ("close round bracket", ")", Left, false), ("open bracket", "[", Right, false), ("open square bracket", "[", Right, false),
    ("close bracket", "]", Left, false), ("close square bracket", "]", Left, false), ("open brace", "{", Right, false), ("open curly bracket", "{", Right, false), ("close brace", "}", Left, false), ("close curly bracket", "}", Left, false),
    ("new line", "\n", Both, true), ("newline", "\n", Both, true), ("next line", "\n", Both, true), ("new paragraph", "\n\n", Both, true), ("next paragraph", "\n\n", Both, true), ("bullet point", "\u{2022}", Right, true), ("new bullet", "\u{2022}", Right, true), ("next bullet", "\u{2022}", Right, true),
    ("at sign", "@", Both, true), ("ampersand", "&", Glue::None, true), ("and sign", "&", Glue::None, false), ("percent sign", "%", Left, true), ("dollar sign", "$", Right, true), ("euro sign", "\u{20ac}", Right, true), ("pound sterling sign", "\u{a3}", Right, false), ("pound sign", "#", Right, true),
    ("hash sign", "#", Right, true), ("number sign", "#", Right, true), ("hashtag", "#", Right, true), ("asterisk", "*", Both, true), ("forward slash", "/", Both, true), ("slash", "/", Both, true), ("backslash", "\\", Both, true), ("back slash", "\\", Both, true), ("underscore", "_", Both, true),
    ("plus sign", "+", Glue::None, true), ("minus sign", "-", Glue::None, true), ("equals sign", "=", Glue::None, true), ("equal sign", "=", Glue::None, true), ("less than sign", "<", Glue::None, false), ("greater than sign", ">", Glue::None, false), ("vertical bar", "|", Glue::None, true),
    ("degree sign", "\u{b0}", Left, true), ("copyright sign", "\u{a9}", Glue::None, true), ("registered sign", "\u{ae}", Left, true), ("trademark sign", "\u{2122}", Left, true), ("smiley face", ":)", Glue::None, true), ("frowny face", ":(", Glue::None, true), ("winky face", ";)", Glue::None, true),
];
/// After one of these the name of a sign is a word: "that period", "a question mark", "the new line".
const NAMING: &[&str] = &[
    "a", "an", "the", "this", "that", "these", "those", "each", "every", "any", "another", "no", "some", "my", "your", "his", "her", "its", "our", "their", "one", "first", "second", "third", "fourth", "fifth", "last", "whole", "same", "single", "missing", "extra", "big", "of", "with", "without", "word", "called", "whose", "which",
    "what", "oxford", "entire", "final",
];
/// These also stand for something, so at the end of what was said the sign was meant: "do you want this question mark".
const ALONE: &[&str] = &["that", "this", "these", "those", "one", "some", "any", "what", "which", "whose", "no", "each", "same", "last", "first"];
/// "a trial period", "the ice age period".
const PERIODS: &[&str] = &[
    "time", "trial", "long", "short", "brief", "certain", "grace", "notice", "waiting", "cooling", "quiet", "dry", "busy", "difficult", "free", "month", "week", "year", "day", "hour", "minute", "class", "lunch", "free", "probation", "probationary", "transition", "transitional", "recovery", "incubation", "gestation", "historical",
    "medieval", "victorian", "roman", "colonial", "jurassic", "classical", "baroque", "modern", "renaissance", "edwardian", "georgian", "extended", "longer", "shorter", "limited", "fixed", "reporting", "accounting", "billing", "growth", "test", "testing", "training", "holiday", "interwar", "early", "late", "later", "earlier",
    "important", "interesting", "strange", "dark", "golden", "blue", "romantic", "tudor", "bronze", "warranty", "payment", "rest", "settling", "study", "exam", "menstrual", "heavy", "current", "previous", "next", "initial", "formative", "two-week", "in", "on", "during", "per",
];
/// Words that go on with "period" or "dash" and make a word of it: "a period of rain", "dash to the shop".
fn part_of(name: &str, next: &str) -> bool {
    match name {
        "period" => ["of", "when", "where", "between", "during", "from", "drama", "dramas", "costume", "costumes", "piece", "pains", "pain", "features", "that", "which", "since", "before", "after", "is", "was", "ended", "began", "lasted", "will", "has"].contains(&next),
        "colon" => ["cancer", "cleanse", "infection", "surgery", "polyps", "screening", "problems", "is"].contains(&next),
        "comma" | "coma" => ["splice", "separated", "is", "was", "for", "goes", "after", "key", "patient", "patients"].contains(&next),
        "dash" => ["of", "to", "through", "across", "out", "off", "for", "into", "around", "home", "cam", "back", "over", "between", "board"].contains(&next),
        "slash" | "forward slash" => ["the", "prices", "costs", "budget", "your", "our", "their", "spending", "jobs", "and"].contains(&next),
        "quote" => ["from", "for", "the", "me", "him", "her", "them", "of", "by", "is", "was", "said"].contains(&next),
        "new line" | "newline" | "next line" => ["of", "is", "was", "manager", "to", "from", "in", "for", "and"].contains(&next),
        "new paragraph" | "next paragraph" | "bullet point" | "question mark" | "exclamation mark" | "exclamation point" | "full stop" => ["of", "is", "was", "about", "over", "should", "in", "says", "at", "key"].contains(&next),
        _ => ["is", "was", "key", "keys"].contains(&next),
    }
}

/// A word as the speech model wrote it, with the signs around it.
#[derive(Clone, Debug)]
struct Raw {
    lead: String,
    core: String,
    trail: String,
    /// a pause came after it
    pause: bool,
}
fn split(text: &str) -> Vec<Raw> {
    // "Dear anacoma": the sign became a part of the name
    let glued = |w: &str| {
        let low = w.to_lowercase();
        let name = low.strip_suffix("comma").or_else(|| low.strip_suffix("coma")).filter(|n| n.len() > 2 && !["glau", "sar", "ta", "leu"].iter().any(|g| n.ends_with(g)));
        name.map_or(w.to_string(), |n| format!("{} comma", &w[..n.len()]))
    };
    let text = text.split_whitespace().map(glued).collect::<Vec<_>>().join(" ");
    text.split_whitespace().filter_map(|t| {
        let pause = t.contains(PAUSE);
        let t = t.replace(PAUSE, "");
        let inner = |c: char| c.is_alphanumeric() || "$€£@#%&+/°_".contains(c);
        let (Some(a), Some(b)) = (t.find(inner), t.rfind(inner)) else { return (!t.is_empty()).then(|| Raw { lead: String::new(), core: t.clone(), trail: String::new(), pause }) };
        let b = b + t[b..].chars().next().map_or(1, char::len_utf8);
        // "p.m." and "U.S." keep their last dot
        let b = if t[a..b].contains('.') && t[a..b].split('.').all(|p| p.chars().count() == 1) && t[b..].starts_with('.') { b + 1 } else { b };
        Some(Raw { lead: t[..a].into(), core: t[a..b].into(), trail: t[b..].into(), pause })
    }).collect()
}

/// Which sign is said here, and in how many words. "that period of history" says none.
fn sign(w: &[Raw], i: usize) -> Option<(&'static (&'static str, &'static str, Glue, bool), usize)> {
    let low = |k: usize| w.get(k).map_or(String::new(), |r| r.core.to_lowercase());
    let found = SIGNS.iter().filter(|s| s.0.split(' ').enumerate().all(|(k, p)| low(i + k) == p)).max_by_key(|s| s.0.len())?;
    let n = found.0.split(' ').count();
    // signs or pauses inside the name: "open, quote"
    if !found.3 {
        return Some((found, n));
    }
    let end = i + n - 1;
    let (before, next) = (if i > 0 { low(i - 1) } else { String::new() }, low(end + 1));
    let cut = |r: Option<&Raw>| r.is_none_or(|r| r.pause || !r.trail.is_empty());
    let (apart, ends) = (i == 0 || cut(w.get(i - 1)), end + 1 >= w.len() || cut(w.get(end)));
    if apart && ends {
        return Some((found, n));
    }
    let name = found.0;
    if name == "comma" && before == "no" && (i == 1 || sign(w, i - 2).is_some_and(|s| i - 2 + s.1 == i - 1) || i > 2 && sign(w, i - 3).is_some_and(|s| s.1 == 2)) {
        return Some((found, n)); // "No, please sit down", where "there is no comma" has words before it
    }
    if !apart && NAMING.contains(&before.as_str()) && !(ends && ALONE.contains(&before.as_str()) && ["period", "full stop", "question mark", "exclamation mark", "exclamation point", "comma"].contains(&name)) || !ends && part_of(name, &next) && (apart || ["dash", "slash", "quote", "colon", "comma", "new line", "newline"].contains(&name) || i > 1 && NAMING.contains(&low(i - 2).as_str())) {
        return None;
    }
    if name == "period" && !apart && PERIODS.contains(&before.as_str()) {
        return None;
    }
    if name == "quote" {
        // "he said quote I am not going unquote"
        let closes = (end + 1..w.len()).any(|k| ["unquote"].contains(&low(k).as_str()) || ["end", "close", "closed"].contains(&low(k).as_str()) && low(k + 1).starts_with("quote"));
        return closes.then_some((found, n));
    }
    if ["dash", "asterisk", "slash", "apostrophe", "ampersand"].contains(&name) && (i == 0 || ends && !apart && name == "dash") {
        return None;
    }
    if name == "hashtag" && ends {
        return None;
    }
    Some((found, n))
}

struct Piece {
    text: String,
    glue: Glue,
    /// they said it, or the speech model set it
    said: bool,
}

/// What they said, as pieces: runs of words, and the signs between them.
fn pieces(text: &str, signs: bool) -> Vec<Piece> {
    let w = split(text);
    let (mut out, mut run): (Vec<Piece>, Vec<String>) = (vec![], vec![]);
    let flush = |run: &mut Vec<String>, out: &mut Vec<Piece>| if !run.is_empty() {
        out.push(Piece { text: tidy(&run.join(" ")), glue: Glue::None, said: false });
        run.clear();
    };
    let low = |k: usize| w.get(k).map_or(String::new(), |r| r.core.to_lowercase());
    let mut i = 0;
    while i < w.len() {
        // "literally comma", and "the word comma" at the beginning
        let skip = if low(i) == "literally" || low(i) == "literal" { 1 } else if run.is_empty() && low(i) == "the" && low(i + 1) == "word" { 2 } else { 0 };
        let named = |k: usize| SIGNS.iter().filter(|s| s.0.split(' ').enumerate().all(|(j, p)| low(k + j) == p)).map(|s| s.0.split(' ').count()).max();
        if skip > 0 && let Some(n) = named(i + skip) {
            for r in &w[i + skip..i + skip + n] {
                run.push(format!("{}{}", if n == 1 || r.core.chars().all(char::is_lowercase) { r.core.to_lowercase() } else { r.core.clone() }, if signs { "" } else { &r.trail }));
            }
            i += skip + n;
            continue;
        }
        if let Some((s, n)) = sign(&w, i) {
            // the sign that the speech model set before it goes, and so does the one after it
            let greets = run.first().is_some_and(|w| ["dear", "hi", "hello", "hey"].contains(&w.to_lowercase().trim_end_matches(',')));
            if greets && run.len() == 2 && s.1 == "," && !["all", "both", "there", "everyone", "everybody", "friends", "sir", "madam", "again", "you"].contains(&run[1].as_str()) {
                run[1] = capital(&run[1]);
            }
            if let Some(last) = run.last_mut() {
                // a new line ends no sentence, so what the model put before it stays
                let gone: &[char] = if !s.1.starts_with('\n') { &[',', '.', ';', ':', '?', '!', '-'] } else if greets { &[] } else { &[',', ';', '-'] };
                *last = last.trim_end_matches(gone).to_string();
            }
            flush(&mut run, &mut out);
            let again = out.last().is_some_and(|p| p.said && p.text == s.1 && [",", "."].contains(&s.1));
            if !again {
                out.push(Piece { text: s.1.into(), glue: s.2, said: true });
            }
            // "question mark?" said once and written twice is one, and a quote can follow at once
            i += n;
            continue;
        }
        let r = &w[i];
        let trail = if signs { r.trail.replace([',', '.', ';'], "") } else { r.trail.clone() };
        run.push(format!("{}{}{trail}", r.lead, r.core));
        i += 1;
    }
    flush(&mut run, &mut out);
    out
}

// --- numbers, times, money and addresses -------------------------------------------------------------------------------------------

const ONES: &str = "zero|one|two|three|four|five|six|seven|eight|nine|ten|eleven|twelve|thirteen|fourteen|fifteen|sixteen|seventeen|eighteen|nineteen";
const TENS: &str = "twenty|thirty|forty|fifty|sixty|seventy|eighty|ninety";
const MONTHS: &str = "January|February|March|April|May|June|July|August|September|October|November|December";
const ORDINALS: [&str; 31] = ["first", "second", "third", "fourth", "fifth", "sixth", "seventh", "eighth", "ninth", "tenth", "eleventh", "twelfth", "thirteenth", "fourteenth", "fifteenth", "sixteenth", "seventeenth", "eighteenth", "nineteenth", "twentieth", "twenty first", "twenty second", "twenty third", "twenty fourth", "twenty fifth",
    "twenty sixth", "twenty seventh", "twenty eighth", "twenty ninth", "thirtieth", "thirty first"];
const ENDS: &str = "com|org|net|edu|gov|io|co|uk|de|eu|info|app|dev|ai|tv|me|ca|au|nz|ie|fr|nl|es|it|ch|at|se|no|dk|us";

pats! {
    ADDRESS = format!(r"(?i)\b((?:[a-z0-9._-]+{S}(?:dot|underscore|hyphen|dash|period|point){S})*[a-z0-9._-]+){S}(?:at|@){S}((?:[a-z0-9-]+(?:{S}(?:dot|hyphen|dash|point){S}|\.))+(?:{ENDS})(?:(?:{S}dot{S}|\.)(?:{ENDS}))?)\b");
    SITE = format!(r"(?i)\b(?:(https?){S}colon{S}(?:forward )?slash{S}(?:forward )?slash{S})?((?:(?:www|w{S}w{S}w)(?:{S}dot{S}|\.))?(?:[a-z0-9-]+{S}dot{S})+(?:{ENDS})(?:{S}dot{S}(?:{ENDS}))?|(?:www|w{S}w{S}w){S}dot{S}[a-z0-9-]+\.(?:{ENDS})|[a-z0-9-]+\.(?:{ENDS})(?={S}(?:forward{S})?slash\b))((?:{S}(?:forward{S})?slash{S}[a-z0-9-]+)*)(?=\W|$)");
    MONTH_DAY = format!(r"(?i)\b({MONTHS}) (?:the )?({o}|\d{{1,2}}(?:st|nd|rd|th)?)(?:,? ((?:(?:nineteen|twenty|two thousand)(?: and)?)(?: (?:oh )?(?:{ONES}|{TENS})){{1,2}}|two thousand|\d{{4}}))?\b", o = days());
    DAY_MONTH = format!(r"(?i)\b({o}|\d{{1,2}}(?:st|nd|rd|th)?) of ({MONTHS})\b", o = days());
    THE_DAY = format!(r"\bthe (\d{{1,2}}) ({MONTHS})\b");
    CLOCK = format!(r"(?i)\b({ONES}|\d{{1,2}})(?:[ :.]((?:oh )?(?:{ONES}|(?:{TENS})(?:[ -](?:{ONES}))?)|\d{{2}}))? ?([ap])\.? ?m\b(\.(?= [a-z0-9]))?");
    AT_TIME = format!(r"(?i)\b(at|by|until|till|around|before|after|from) (one|two|three|four|five|six|seven|eight|nine|ten|eleven|twelve) (oh (?:{ONES})|ten|fifteen|(?:twenty|thirty|forty|fifty)(?:[ -](?:one|two|three|four|five|six|seven|eight|nine))?)(?= (?:and|on|in|at|to|tomorrow|today|tonight|this|next|for|with|sharp|or|every)\b|[.,?!]|$)");
    OCLOCK = format!(r"(?i)\b({ONES}) (o'?clock)\b");
    NTH = format!(r"(?i)\b({TENS})[ -](first|second|third|fourth|fifth|sixth|seventh|eighth|ninth)\b");
    RUN = r"(?i)\b(?:zero|oh|one|two|three|four|five|six|seven|eight|nine)(?: (?:zero|oh|one|two|three|four|five|six|seven|eight|nine)){2,}\b";
    PERCENT = format!(r"(?i)\b(\d[\d.,]*|{ONES}) per ?cent\b");
    CENTS = format!(r"(?i)\b(\d[\d,]*|{ONES}) (dollars?|euros?|pounds?) (?:and )?(\d{{1,2}}|{ONES})(?: (?:cents?|pence|p))?\b");
    MONEY = format!(r"(?i)\b(\d[\d.,]*|{ONES})( hundred| thousand| million| billion)? (dollars?|euros?)\b");
    MILLION = r"(?i)\b(\d+(?:\.\d+)?)000000\b";
    THOUSANDS = r"\b\d{5,}\b";
}
/// Between two words, with or without a pause.
const S: &str = r"[,.]?\x01?\s+";

fn days() -> String {
    let mut all: Vec<String> = ORDINALS.iter().map(|o| o.replace(' ', "[ -]")).collect();
    all.sort_by_key(|o| std::cmp::Reverse(o.len()));
    all.join("|")
}
fn swap(p: &Pat, text: &str, with: impl Fn(&Captures<'_, str>) -> Option<String>) -> String {
    let (mut out, mut last, mut at) = (String::new(), 0, 0);
    while let Some(c) = p.captures_at(text, at) {
        let m = c.get(0).expect("the whole match");
        if let Some(new) = with(&c) {
            out += &text[last..m.start()];
            out += &new;
            last = m.end();
        }
        at = m.end().max(at + 1);
        while !text.is_char_boundary(at.min(text.len())) {
            at += 1;
        }
    }
    out + &text[last..]
}
fn number(said: &str) -> Option<i64> {
    let low = said.to_lowercase().replace('-', " ");
    low.replace(',', "").parse().ok().or_else(|| whole(&low.split_whitespace().filter(|w| *w != "oh").collect::<Vec<_>>()))
}
fn nth(n: i64) -> String {
    format!("{n}{}", match (n % 100, n % 10) { (11..=13, _) => "th", (_, 1) => "st", (_, 2) => "nd", (_, 3) => "rd", _ => "th" })
}
fn day(said: &str) -> Option<i64> {
    let low = said.to_lowercase().replace('-', " ");
    ORDINALS.iter().position(|o| *o == low).map(|i| i as i64 + 1).or_else(|| low.trim_end_matches(|c: char| c.is_ascii_alphabetic()).parse().ok()).filter(|d| (1..=31).contains(d))
}
fn capital(s: &str) -> String {
    let mut c = s.chars();
    c.next().map_or(String::new(), |f| f.to_uppercase().collect::<String>() + c.as_str())
}

/// Addresses first, because "dot", "at" and "slash" mean something else there.
fn addresses(text: &str) -> String {
    let joined = |s: &str| {
        let mut s = format!(" {} ", s.replace(PAUSE, "").to_lowercase());
        for (word, sign) in [("dot", "."), ("period", "."), ("point", "."), ("underscore", "_"), ("hyphen", "-"), ("dash", "-"), ("forward slash", "/"), ("slash", "/")] {
            s = s.replace(&format!(" {word} "), sign);
        }
        s.replace([' ', ','], "")
    };
    let mail = swap(&ADDRESS, text, |c| Some(format!("{}@{}", joined(&c[1]), joined(&c[2]))));
    swap(&SITE, &mail, |c| Some(format!("{}{}{}", c.get(1).map_or(String::new(), |h| format!("{}://", h.as_str().to_lowercase())), joined(&c[2]), c.get(3).map_or(String::new(), |p| joined(p.as_str())))))
}

/// Words without signs between them: numbers, times, dates and money as they are written.
/// Words somebody dictated, without the sounds, the false starts and the word said twice that speaking brings along.
pub fn fluent(text: &str) -> String {
    static STEPS: LazyLock<[Pat; 5]> = LazyLock::new(|| [
        r"(?i)^(?:(?:it|it's|the|a|that|so|and|i|i'm|we|like)[, ]+){0,2}(?:uh|uhm|um|er|erm)\b[,. ]*",
        r"(?i),? *\b(?:uh|uhm|um|er|erm)\b,?",
        r"(?i)\b(i|i'm|it|it's|the|a|an|we|you|he|she|they|to|and|is|my|your|in|on|of)[, ]+(?=\1\b(?!'))",
        r"(?i)\b([\w']+ [\w']+(?: [\w']+)?)[, ]+(?=\1\b)",
        r"(?i)^that (?=(?:the|my|our|his|her|their|i|i'm|we|we're|he|he's|she|she's|they|they're|you|you're|it's)\b)",
    ].map(Pat::new));
    let said = STEPS.iter().fold(text.trim().to_string(), |t, p| p.replace(&t, "").trim().to_string());
    let mut letters = said.chars();
    letters.next().map_or(String::new(), |c| c.to_uppercase().chain(letters).collect())
}

fn tidy(text: &str) -> String {
    // "may first" can be the verb. A month is written with a capital
    let small = |m: &str| matches!(m, "march" | "may");
    let t = swap(&MONTH_DAY, text, |c| {
        let d = day(&c[2]).filter(|_| !small(&c[1]))?;
        Some(match c.get(3).and_then(|y| number(y.as_str())) {
            Some(y) => format!("{} {d}, {y}", capital(&c[1])),
            None if c[2].bytes().all(|b| b.is_ascii_digit()) => return None,
            None => format!("{} {}", capital(&c[1]), nth(d)),
        })
    });
    let t = swap(&DAY_MONTH, &t, |c| day(&c[1]).map(|d| format!("{} of {}", nth(d), capital(&c[2]))));
    let t = swap(&THE_DAY, &t, |c| day(&c[1]).map(|d| format!("the {} of {}", nth(d), &c[2])));
    let minutes = |m: &str| number(m).filter(|m| (0..60).contains(m));
    let t = swap(&CLOCK, &t, |c| {
        let h = number(&c[1]).filter(|h| (1..=12).contains(h))?;
        let half = c[3].to_lowercase();
        Some(match c.get(2) {
            Some(m) => format!("{h}:{:02} {half}m", minutes(m.as_str())?),
            None => format!("{h} {half}m"),
        })
    });
    let t = swap(&AT_TIME, &t, |c| Some(format!("{} {}:{:02}", &c[1], number(&c[2])?, minutes(&c[3])?)));
    let t = swap(&OCLOCK, &t, |c| Some(format!("{} o'clock", number(&c[1])?)));
    let t = swap(&NTH, &t, |c| Some(nth(number(&c[1])? + day(&c[2])?)));
    let t = RUN.replace_with(&t, |r| r.split(' ').filter_map(|w| if w.eq_ignore_ascii_case("oh") { Some(0) } else { number(w) }).map(|d| d.to_string()).collect()).into_owned();
    let t = digits(&t);
    let t = swap(&PERCENT, &t, |c| Some(format!("{}%", amount(&c[1])?)));
    let sign = |s: &str| if s.to_lowercase().starts_with('d') { "$" } else if s.to_lowercase().starts_with('e') { "\u{20ac}" } else { "\u{a3}" };
    let t = swap(&CENTS, &t, |c| Some(format!("{}{}.{:02}", sign(&c[2]), amount(&c[1])?, number(&c[3])?)));
    let t = swap(&MILLION, &t, |c| Some(format!("{} million", &c[1])));
    let t = swap(&MONEY, &t, |c| Some(format!("{}{}{}", sign(&c[3]), amount(&c[1])?, c.get(2).map_or("", |m| m.as_str()))));
    THOUSANDS.replace_with(&t, |n| {
        // 50000 is easier to read as 50,000. A long run of digits is a phone number or a code
        if n.len() > 9 || n.starts_with('0') || !n.ends_with("00") { return n.into() }
        n.bytes().enumerate().fold(String::new(), |mut s, (i, b)| {
            if i > 0 && (n.len() - i).is_multiple_of(3) { s.push(',') }
            s.push(b as char);
            s
        })
    }).into_owned()
}
fn amount(said: &str) -> Option<String> {
    if said.starts_with(|c: char| c.is_ascii_digit()) { Some(said.into()) } else { number(said).map(|n| n.to_string()) }
}

// --- as it is typed ----------------------------------------------------------------------------------------------------------------

/// Words that are no names, so a capital they got at the beginning of a sentence can go when the sentence goes on.
static COMMON: LazyLock<HashSet<&str>> = LazyLock::new(|| {
    "a an the this that these those my your his her its our their me you he she it we they them him us who whom whose which what when where why how if because although though while until unless since as than
and or but nor so yet for of in on at to from by with without about above below over under between among through during before after into onto off out up down near across along around behind beside beyond inside outside against toward towards
is am are was were be been being have has had having do does did doing done will would shall should can could may might must not no yes none never always often sometimes usually maybe perhaps also too very really quite just only even still already again
all any both each every few many more most much other another some such same own one two three four five six seven eight nine ten first second third last next then now here there today tomorrow yesterday tonight soon later early late once twice
go goes going went gone get gets got getting make makes made making take takes took taken give gives gave given come comes came see sees saw seen know knows knew think thinks thought say says said tell tells told ask asks asked want wants wanted need needs needed
like likes liked look looks looked find found use uses used work works worked call calls called try tries tried leave left put keep kept let begin began start started help helped show showed hear heard play run move live believe hold bring brought write wrote written
sit stand lose pay meet include continue set learn change lead understand watch follow stop create speak read spend grow open walk win offer remember love consider appear buy bought wait serve die send sent expect build stay fall cut reach kill remain
good new old great high small large big long little young important different able bad right wrong best better free full sure clear easy hard possible whole real strong true happy nice fine ready sorry thanks thank please hello hi dear okay
people time times year years way ways day days man men woman women child children world life hand part place week weeks case point government company number group problem fact house home water room mother father area money story month lot book eye job word words business side kind head
friend friends power hour hours game line end member law car city name team minute minutes idea body information back parent face level office door health person art war history party result morning evening afternoon night reason research girl guy moment air teacher force education
apples milk bread eggs tea coffee lunch dinner breakfast food shop garden kitchen window table chair letter letters message email phone picture pictures photo photos file files page pages list computer screen meeting plan plans report train bus road street weather rain snow sun"
        .split_whitespace()
        .collect()
});
fn ordinary(word: &str) -> bool {
    let w = word.trim_matches(|c: char| !c.is_alphanumeric());
    let low = w.to_lowercase();
    let first_only = w.chars().skip(1).all(|c| !c.is_uppercase());
    let stem = low.split(['\'', '\u{2019}']).next().unwrap_or("");
    first_only && stem != "i" && (COMMON.contains(stem) || stem.len() > 5 && ["ing", "ed", "ly", "tion", "ness", "ment", "able", "ful", "less", "ous", "ity"].iter().any(|e| stem.ends_with(e)))
}
fn lowered(s: &str) -> String {
    let word = s.split_whitespace().next().unwrap_or("");
    if ordinary(word) {
        let mut c = s.chars();
        c.next().map_or(String::new(), |f| f.to_lowercase().collect::<String>() + c.as_str())
    } else {
        s.into()
    }
}
/// Whether the next word begins a sentence.
fn fresh(before: &str) -> bool {
    let t = before.trim_end_matches([' ', '"', '(', '[', '\'', '\u{2022}']);
    t.is_empty() || t.ends_with(['.', '?', '!', '\n']) && !t.ends_with("...")
}
/// Words with which somebody goes on after a pause.
fn goes_on_with(first: &str) -> bool {
    ["and", "or", "but", "because", "which", "who", "that", "than", "to", "of", "with", "for", "from", "in", "on", "at", "by", "as", "until", "while", "though", "although", "so", "into", "about", "without", "is", "are", "was", "were", "nor", "if", "when", "where", "whose", "like"].contains(&first)
}
/// "Before you leave the house." goes on with what was said before the pause. "Before you leave, lock the door." is a sentence of its own.
fn goes_on(first: &str, said: &str) -> bool {
    let own = ["if", "when", "because", "although", "though", "while", "as", "until", "since", "before", "after"].contains(&first);
    if own { !said.contains(',') || said.starts_with(char::is_lowercase) } else { goes_on_with(first) }
}
/// Words after which a sentence cannot be over.
fn hangs(last: &str) -> bool {
    ["a", "an", "the", "and", "or", "but", "of", "to", "with", "for", "from", "in", "on", "at", "by", "my", "your", "his", "her", "our", "their", "is", "are", "was", "were", "be", "very", "because", "if", "that", "which", "as", "than", "into", "about", "would", "will", "could", "should", "can", "i", "we", "they", "he", "she"]
        .contains(&last)
}

/// Only sounds that are no words: a breath, a cough and a fan are easily written as "Mm-hmm."
pub fn sounds(said: &str) -> bool {
    let w = words(said);
    !w.is_empty() && w.iter().all(|w| ["mm", "mmm", "hmm", "hm", "mhm", "uh", "um", "uhm", "erm", "er", "huh", "ah", "mm-hmm", "uh-huh"].contains(&w.low.as_str()))
}
/// What to type for what was said. pauses: how many words came before each pause.
pub fn write(said: &str, pauses: &[usize], before: &Before) -> Typing {
    let marked: Vec<String> = said.split_whitespace().enumerate().map(|(i, w)| if pauses.contains(&(i + 1)) { format!("{w}{PAUSE}") } else { w.into() }).collect();
    let marked = addresses(&marked.join(" "));
    let own = |all: &[Piece]| all.iter().any(|p| p.said && [",", "."].contains(&p.text.as_str()));
    let mut all = pieces(&marked, before.signs);
    let signs = before.signs || own(&all);
    if signs && !before.signs {
        all = pieces(&marked, true);
    }
    let (mut out, mut back, mut glued) = (String::new(), 0, before.glued);
    let mut left = before.text.clone(); // of the cursor, as it grows
    let mut guessed = before.guessed;
    for (n, p) in all.iter().enumerate() {
        let quote_opens = p.text == "\"" && p.glue == Right;
        let bullet = p.text == "\u{2022}";
        let mut text = p.text.clone();
        let mut close = p.said && matches!(p.glue, Left | Both);
        if n == 0 && guessed && left.ends_with('.') {
            // they only stopped to think, or say the sign themselves
            let first = words(&text).first().map_or(String::new(), |w| w.low.clone());
            let last = words(&left).last().map_or(String::new(), |w| w.low.clone());
            if p.said && matches!(p.glue, Left) && !["\"", ")", "]"].contains(&text.as_str()) || !p.said && (goes_on(&first, &text) || hangs(&last)) {
                left.pop();
                back = 1;
                if !p.said && ["but", "which", "so", "although", "though"].contains(&first.as_str()) && !hangs(&last) {
                    left.push(',');
                    out.push(',');
                }
            }
        }
        if p.said && p.text == "." && out.is_empty() && left.ends_with('.') && !guessed {
            continue; // it is there
        }
        if !p.said && n + 1 == all.len() {
            // a list has no full stops
            if left.rsplit('\n').next().is_some_and(|l| l.starts_with('\u{2022}')) && text.split_whitespace().count() < 7 {
                text = text.trim_end_matches('.').into();
            }
        }
        guessed = !p.said && text.ends_with(['.', '?', '!']);
        if !p.said {
            text = if fresh(&left) { capital_first(&text) } else { lowered(&text) };
            if before.caps {
                text = text.to_uppercase();
            }
        }
        if bullet && !left.is_empty() && !left.ends_with('\n') {
            text = format!("\n{text}");
            close = true;
        }
        let opens = left.ends_with(['(', '[', '{', '\n', ' ']) || left.ends_with('"') && left.matches('"').count() % 2 == 1 || left.ends_with('\'') && left.trim_end_matches('\'').ends_with([' ', '(']);
        if !left.is_empty() && !close && !opens && !glued {
            out.push(' ');
            left.push(' ');
        }
        if left.ends_with(' ') && p.said && matches!(p.text.as_str(), "\n" | "\n\n") {
            // no space at the end of a line
            if out.ends_with(' ') { out.pop(); } else { back += 1; }
            left.pop();
        }
        out += &text;
        left += &text;
        if bullet {
            out.push(' ');
            left.push(' ');
        }
        glued = p.said && !quote_opens && !bullet && (p.glue == Both || p.glue == Right);
    }
    Typing { back, text: out, guessed, signs }
}
/// "iPhone" stays, "hello" gets its capital.
fn capital_first(s: &str) -> String {
    let word = s.split_whitespace().next().unwrap_or("");
    if word.chars().skip(1).any(char::is_uppercase) || word.contains('@') || word.contains("://") || word.starts_with("www.") { s.into() } else { capital(s) }
}

// --- spelling ----------------------------------------------------------------------------------------------------------------------

/// What nobody spells in an address: "dot com", "at gmail".
fn in_address(before: &str, word: &str) -> bool {
    word == "www" || before.ends_with('.') && ["com", "net", "org", "edu", "gov", "info", "co"].contains(&word) || before.ends_with('@') && ["gmail", "outlook", "hotmail", "yahoo", "icloud", "proton"].contains(&word)
}
/// "Capital a, double t, e" as "Atte": letters as they sound, the words of the alphabet, digits and signs. None when a word is none of these.
pub fn letters(said: &str) -> Option<String> {
    let w = words(said);
    let raw = |i: usize| said.get(w.get(i).map_or(0..0, |w| w.from..w.to)).unwrap_or("");
    let low = |i: usize| w.get(i).map_or("", |w| w.low.as_str());
    let (mut out, mut i, mut upper, mut times) = (String::new(), 0, false, 1);
    while i < w.len() {
        let two = format!("{} {}", low(i), low(i + 1));
        if two == "x ray" {
            out.push_str(&(if upper { "X" } else { "x" }).repeat(times));
            (i, upper, times) = (i + 2, false, 1);
            continue;
        }
        // "double u" is a letter, "double t" is two
        if ["double u", "double you"].contains(&two.as_str()) {
            out.push_str(&(if upper { "W" } else { "w" }).repeat(times));
            (i, upper, times) = (i + 2, false, 1);
            continue;
        }
        match low(i) {
            "capital" | "cap" | "uppercase" | "big" | "capitals" => { (upper, i) = (true, i + 1); continue }
            "upper" if low(i + 1) == "case" => { (upper, i) = (true, i + 2); continue }
            "double" => { (times, i) = (2, i + 1); continue }
            "triple" => { (times, i) = (3, i + 1); continue }
            "and" | "then" | "um" | "uh" | "small" | "letter" | "lowercase" if i + 1 < w.len() => { i += 1; continue }
            _ => {}
        }
        let sign = [("at sign", "@"), ("full stop", "."), ("space bar", " "), ("back slash", "\\"), ("forward slash", "/"), ("question mark", "?"), ("exclamation mark", "!"), ("exclamation point", "!"), ("dollar sign", "$"), ("percent sign", "%"), ("plus sign", "+"), ("equals sign", "="), ("hash sign", "#")].iter().find(|s| s.0 == two).map(|s| (s.1, 2))
            .or_else(|| Some((match low(i) { "at" => "@", "dot" | "period" | "point" => ".", "underscore" => "_", "hyphen" | "dash" | "minus" => "-", "space" => " ", "slash" => "/", "backslash" => "\\", "plus" => "+", "hash" | "hashtag" => "#", "percent" => "%", "star" | "asterisk" => "*", "comma" | "coma" => ",",
                "colon" => ":", "semicolon" => ";", "apostrophe" => "'", "equals" => "=", "ampersand" => "&", _ => return None }, 1)));
        let (mut one, mut used) = if let Some((s, n)) = sign {
            (s.to_string(), n)
        } else if low(i).bytes().all(|b| b.is_ascii_digit()) {
            (low(i).to_string(), 1)
        } else if let Some((c, _)) = letter(low(i)) {
            // "b as in bravo", "b for boy"
            let more = if ["as", "is", "like"].contains(&low(i + 1)) && low(i + 2) == "in" && i + 3 < w.len() { 4 } else if low(i + 1) == "for" && low(i + 2).starts_with(c) && low(i + 2).len() > 1 { 3 } else { 1 };
            (c.to_string(), more)
        } else if let Some(n) = (1..=3).rev().find_map(|n| (i + n <= w.len()).then(|| whole(&(i..i + n).map(low).collect::<Vec<_>>()).map(|v| (v, n)))?) {
            (n.0.to_string(), n.1)
        } else if raw(i).len() <= 12 && raw(i).chars().all(|c| c.is_ascii_uppercase()) || in_address(&out, low(i)) {
            (low(i).to_string(), 1) // "ABC" in one piece
        } else {
            return None;
        };
        one = one.repeat(times);
        out += &if upper { one.to_uppercase() } else { one };
        used = used.max(1);
        (i, upper, times) = (i + used, false, 1);
    }
    (!out.is_empty()).then_some(out)
}

// --- finding and changing what was typed -------------------------------------------------------------------------------------------

/// Where these words stand, from their first byte to the one after them. The last place counts, and exact words before ones that sound alike.
pub fn find(text: &str, said: &str) -> Option<(usize, usize)> {
    let (t, s) = (words(text), words(said));
    if s.is_empty() || t.len() < s.len() {
        return None;
    }
    let number = |w: &str| whole(&[w]).map(|n| n.to_string());
    let same = |a: &str, b: &str| a == b || number(a).is_some_and(|n| n == b) || number(b).is_some_and(|n| n == a);
    let alike = |a: &str, b: &str| same(a, b) || a.len() > 3 && b.len() > 3 && (sound(a) == sound(b) || like(a, b) >= 0.8);
    let at = |fits: &dyn Fn(&str, &str) -> bool| (0..=t.len() - s.len()).rev().find(|i| s.iter().zip(&t[*i..]).all(|(a, b)| fits(&a.low, &b.low)));
    at(&same).or_else(|| at(&alike)).map(|i| (t[i].from, t[i + s.len() - 1].to))
}
/// The beginnings of all sentences, lines or paragraphs up to there, the last one last.
fn starts(text: &str, unit: Unit) -> Vec<usize> {
    let mut out = vec![0];
    for (i, c) in text.char_indices() {
        let next = i + c.len_utf8();
        let ends = match unit {
            Unit::Line => c == '\n',
            Unit::Paragraph => c == '\n' && !text[next..].starts_with('\n'),
            _ => c == '\n' || ".?!".contains(c) && text[next..].starts_with([' ', '\n']),
        };
        if ends {
            let skip = if matches!(unit, Unit::Sentence) { text[next..].len() - text[next..].trim_start_matches([' ', '\n']).len() } else { 0 };
            if next + skip < text.len() && out.last() != Some(&(next + skip)) {
                out.push(next + skip);
            }
        }
    }
    out
}
/// The bytes that a part of the text covers. at: where the cursor is, last: what was typed last.
pub fn range(text: &str, at: usize, last: (usize, usize), part: &Part) -> Option<(usize, usize)> {
    let before = &text[..at];
    let r = match part {
        Part::That => last,
        Part::Words(w) => find(before, w).or_else(|| find(text, w))?,
        Part::Between(a, b) => {
            let to = find(text, b)?;
            let from = find(&text[..to.0], a).or_else(|| find(text, a))?;
            (from.0, to.1)
        }
        Part::This(Unit::All) | Part::Last(_, Unit::All) | Part::Next(_, Unit::All) => (0, text.len()),
        Part::Last(n, Unit::Letter) => (before.char_indices().rev().nth(*n as usize - 1).map_or(0, |c| c.0), at),
        Part::Next(n, Unit::Letter) => (at, text[at..].char_indices().nth(*n as usize).map_or(text.len(), |c| at + c.0)),
        Part::This(Unit::Letter) => return None,
        Part::Last(n, Unit::Word) => {
            let mut w = words(before);
            // "anna@example.com" and "3:30" are one word
            w.dedup_by(|b, a| !text[a.to..b.from].contains(char::is_whitespace) && { a.to = b.to; true });
            (w.get(w.len().saturating_sub(*n as usize))?.from, at)
        }
        Part::This(Unit::Word) => {
            let w = words(text);
            w.iter().rfind(|w| w.from <= at).map(|w| (w.from, w.to))?
        }
        Part::Next(n, Unit::Word) => {
            let w = words(&text[at..]);
            (at, at + w.get((*n as usize - 1).min(w.len().checked_sub(1)?))?.to)
        }
        Part::Last(n, unit) => {
            let s = starts(before.trim_end(), *unit);
            (s[s.len().saturating_sub(*n as usize)], at)
        }
        Part::This(unit) => {
            let s = starts(text, *unit);
            let i = s.iter().rposition(|s| *s <= at && (*s < at || at == 0 || at < text.len())).unwrap_or(0);
            (s[i], s.get(i + 1).copied().unwrap_or(text.len()))
        }
        Part::Next(n, unit) => {
            let s = starts(text, *unit);
            let i = s.iter().position(|s| *s >= at)?;
            (at, s.get(i + *n as usize).copied().unwrap_or(text.len()))
        }
    };
    (r.0 < r.1).then_some(r)
}
/// Where the cursor goes for "the end of the line", "the start of the sentence".
pub fn edge(text: &str, at: usize, unit: Unit, end: bool) -> usize {
    let (from, to) = match unit {
        Unit::All => (0, text.len()),
        _ => range(text, at, (0, 0), &Part::This(unit)).unwrap_or((at, at)),
    };
    if end { from + text[from..to].trim_end_matches(['\n', ' ']).len() } else { from }
}
/// A deleted word takes one of the two spaces around it along.
pub fn widen(text: &str, (from, to): (usize, usize)) -> (usize, usize) {
    let (left, right) = (text[..from].ends_with(' '), text[to..].starts_with([' ', ',', '.', '?', '!', ';', ':']) || to == text.len());
    if left && right { (from - 1, to) } else if text[to..].starts_with(' ') && from == 0 { (from, to + 1) } else { (from, to) }
}
pub fn cased(text: &str, case: Case) -> String {
    match case {
        Case::Upper => text.to_uppercase(),
        Case::Lower => text.to_lowercase(),
        // every word but the little ones, the way titles are written, and always the first
        Case::Capital => {
            let mut first = true;
            text.split_inclusive(' ').map(|w| {
                let little = !first && ["a", "an", "the", "and", "or", "of", "in", "on", "at", "to", "for", "by", "with"].contains(&w.trim());
                first = false;
                if little { w.into() } else { capital(w) }
            }).collect()
        }
    }
}

/// Words that sound the same. The speech models take the one that fits the sentence, and are sometimes wrong.
const SAME: &[&str] = &[
    "to too two", "there their they're", "your you're", "its it's", "weather whether", "then than", "hear here", "for four", "by buy bye", "no know", "right write", "one won", "son sun", "sea see", "meet meat", "week weak", "peace piece", "wait weight", "would wood", "which witch", "wear where", "new knew", "our hour are",
    "pair pear", "plain plane", "break brake", "male mail", "sale sail", "tail tale", "road rode", "role roll", "scene seen", "steal steel", "through threw", "way weigh", "whose who's", "allowed aloud", "bare bear", "be bee", "blue blew", "cell sell", "cent sent scent", "dear deer", "fair fare", "flour flower", "great grate",
    "heal heel", "hole whole", "loose lose", "made maid", "passed past", "principal principle", "quite quiet", "stationary stationery", "affect effect", "accept except", "advice advise", "desert dessert", "site sight cite", "waste waist", "week weak", "not knot", "of off", "were we're where", "were where", "marry merry Mary", "bored board",
    "course coarse", "die dye", "eight ate", "fourth forth", "hi high", "I eye", "knight night", "lead led", "morning mourning", "red read", "root route", "sun son", "rain reign", "write right", "aunt ant", "caught court", "a uh", "and end", "an and", "in and", "this these", "live leave", "want won't", "can can't",
];
/// Other ways these words may have been meant, the likely ones first. other: what the second speech model heard.
pub fn alternatives(words_: &str, other: &str) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    let shape = |s: &str| if words_.starts_with(char::is_uppercase) && !words_.chars().all(char::is_uppercase) { capital(s) } else { s.into() };
    let mut add = |s: String| if s != words_ && !s.is_empty() && !out.contains(&s) { out.push(s) };
    // the words of the other hearing that sound most like these
    let (n, o) = (words(words_).len().max(1), words(other));
    let runs = (0..o.len()).flat_map(|i| (n.saturating_sub(1).max(1)..=n + 1).map(move |k| (i, i + k))).filter(|r| r.1 <= o.len());
    let near = runs.map(|(i, k)| &other[o[i].from..o[k - 1].to]).map(|s| (like(s, words_), s)).filter(|x| x.0 > 0.6 && !x.1.eq_ignore_ascii_case(words_)).max_by(|a, b| a.0.total_cmp(&b.0));
    // when it has these very words, too, the ones beside them are no other hearing
    let same = format!(" {} ", other.to_lowercase()).contains(&format!(" {} ", words_.to_lowercase()));
    if let Some((_, s)) = near.filter(|_| !same) {
        add(shape(s));
    }
    let low = words_.to_lowercase();
    for set in SAME.iter().filter(|s| s.split(' ').any(|w| w.eq_ignore_ascii_case(&low))) {
        set.split(' ').filter(|w| !w.eq_ignore_ascii_case(&low)).for_each(|w| add(shape(w)));
    }
    if let Some(n) = number(&low).filter(|_| !low.is_empty()) {
        add(n.to_string());
    }
    add(capital(words_));
    add(low.clone());
    if n == 1 {
        for (end, with) in [("s", ""), ("", "s"), ("ed", ""), ("", "ed"), ("ing", "")] {
            if with.is_empty() && low.len() > end.len() + 2 && low.ends_with(end) { add(shape(&low[..low.len() - end.len()])) } else if !with.is_empty() && low.chars().all(char::is_alphabetic) && !low.ends_with('s') && !low.ends_with("ed") { add(shape(&format!("{low}{with}"))) }
        }
    }
    out.truncate(7);
    out
}
