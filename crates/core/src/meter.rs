//! A number in a window that has to pass a limit, such as a price that goes over £150: found once, then followed there, several times a second and
//! without a model. When it is not certain which number is meant there is no meter, and a model judges.
use std::collections::HashSet;
use std::sync::LazyLock;

use dive_words::pat::Pat;

const NUMBER: &str = r"(?:\d{1,3}(?:[,\u{a0}\u{202f} ]\d{3})+(?:\.\d+)?|\d{1,3}(?:\.\d{3})+,\d{1,2}|\d+(?:[.,]\d+)?)";
static UP: LazyLock<Pat> = LazyLock::new(|| Pat::new(format!(r"(?i)\b(over|above|past|beyond|more than|greater than|higher than|exceeds?|at least|or more|reach(?:es|ed)?|hits?|gets? to|goes? to|climbs? to|rises? to|is at|pass(?:es|ed)?|crosse[sd]|cross)\s+(?:the )?({LIMIT})")));
static DOWN: LazyLock<Pat> = LazyLock::new(|| Pat::new(format!(r"(?i)\b(under|below|beneath|less than|lower than|fewer than|at most|(?:drops?|falls?|goes|gets|is|comes|sinks?) (?:down )?to|down to)\s+(?:the )?({LIMIT})")));
const LIMIT: &str = r"[-−]?\s?[$£€¥₹]?\s?\d[\d.,]*(?:\s?[k%](?!\w)|\s?(?:percent|per cent|pounds?|quid|dollars?|bucks|euros?)\b|\s?[£€])?";
static ANY: LazyLock<Pat> = LazyLock::new(|| Pat::new(format!(r"(?<![\w.,:/#])([-−]?)([$£€¥₹]?)\s?({NUMBER})\s?(k\b|%|€|£)?(?![\w:/]|[.,]\d)")));
static JOINED: LazyLock<Pat> = LazyLock::new(|| Pat::new(r"(?i)\b(?:and|or|but|if|while|unless|except|either|both|neither|not|never|without|between|twice|again|stays?|remains?|keeps?)\b|n(?:'|’)t\b"));
static AFTER: LazyLock<Pat> = LazyLock::new(|| Pat::new(r"(?i)\A[\W_]*(?:(?:percent|per cent|pounds?|quid|dollars?|bucks|euros?|points?|each|per|an?|share|item|piece|ticket|unit|degrees?|now|today|or more|or less|or higher|or lower|or above|or below)\b[\W_]*)*\z"));
/// what a condition says about any number
const COMMON: [&str; 39] = ["the", "goes", "over", "above", "under", "below", "when", "once", "than", "more", "less", "reaches", "reached", "hits", "price", "value", "number", "gets", "drops", "falls", "rises", "climbs", "shows", "says", "past", "passes", "least", "most", "down", "percent", "pounds", "dollars", "euros", "and", "are", "has", "have", "had", "been"];

#[derive(Clone, Debug, PartialEq)]
pub struct Limit {
    pub value: f64,
    pub up: bool,
    /// being there is enough
    pub there: bool,
    unit: char,
}
impl Limit {
    /// The one limit that a condition names.
    pub fn of(condition: &str) -> Option<Limit> {
        if JOINED.is_match(condition) { return None } // more than one thing has to be so
        let hits: Vec<(bool, String, String)> = [(true, &*UP), (false, &*DOWN)].into_iter()
            .flat_map(|(up, p)| p.captures(condition).map(|m| (up, m[1].to_lowercase(), m[2].to_string()))).collect();
        let [(up, word, limit)] = &hits[..] else { return None };
        // "for ten minutes", "twice", "since noon": what comes after the number is part of the condition
        let after = condition.rfind(limit.as_str()).map_or("", |i| &condition[i + limit.len()..]);
        if !AFTER.is_match(after) { return None }
        let lower = limit.to_lowercase();
        let unit = [("pound", '£'), ("quid", '£'), ("dollar", '$'), ("buck", '$'), ("euro", '€'), ("percent", '%'), ("per cent", '%')].iter().find(|u| lower.contains(u.0)).map(|u| u.1);
        let first = numbers(&lower.trim_end_matches(['.', ',']).replace(char::is_alphabetic, " ")).into_iter().next()?;
        let thousand = lower.trim_end().ends_with('k');
        Some(Limit {
            value: if thousand { first.value * 1000.0 } else { first.value }, up: *up, unit: unit.unwrap_or(first.unit),
            there: !["over", "above", "past", "beyond", "more than", "greater than", "higher than", "exceed", "exceeds", "pass", "passes", "passed", "cross", "crosses", "crossed", "under", "below", "beneath", "less than", "lower than", "fewer than"].contains(&word.as_str()),
        })
    }
    pub fn passed(&self, value: f64) -> bool {
        self.there && (value - self.value).abs() < 1e-9 || if self.up { value > self.value } else { value < self.value }
    }
}

#[derive(Clone, Debug)]
struct Number {
    value: f64,
    unit: char,
    at: usize,
}
fn numbers(line: &str) -> Vec<Number> {
    ANY.captures_iter(line).collect::<Vec<_>>().into_iter().filter_map(|m| {
        let raw = m.get(3)?.as_str();
        // 1.234,50 and 0,5 have the comma where others have the point
        let tail = raw.rsplit_once(',').map_or("", |x| x.1);
        let plain = if raw.contains(',') && !tail.contains('.') && (tail.len() != 3 || raw.starts_with("0,")) { raw.replace('.', "").replace(',', ".") } else { raw.replace(',', "") };
        let value: f64 = plain.chars().filter(|c| c.is_ascii_digit() || *c == '.').collect::<String>().parse().ok()?;
        let after = m.get(4).map_or("", |a| a.as_str());
        let unit = m.get(2).and_then(|u| u.as_str().chars().next()).or(after.chars().next().filter(|c| "%€£".contains(*c))).unwrap_or(' ');
        let value = if after.eq_ignore_ascii_case("k") { value * 1000.0 } else { value };
        Some(Number { value: if m.get(1).is_some_and(|s| !s.as_str().is_empty()) { -value } else { value }, unit, at: m.get(3)?.start() })
    }).collect()
}

/// Everything in a text but its numbers, which is what stays the same while they change.
pub fn form(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars() {
        if c.is_ascii_digit() && out.ends_with(['-', '−']) { out.pop(); } // below nought it is still the same number
        let c = if c.is_ascii_digit() { '#' } else { c };
        if c == '#' && out.trim_end_matches([',', '.']).ends_with('#') { out.truncate(out.trim_end_matches([',', '.']).len()) } else { out.push(c) }
    }
    out
}
/// The last words before a place.
fn before(text: &str, n: usize) -> String {
    let words: Vec<&str> = text.split_whitespace().collect();
    words[words.len().saturating_sub(n)..].join(" ")
}

/// Where the number stands: the words around it, and the how manieth of all places like it.
#[derive(Clone, Debug, PartialEq)]
struct Place {
    line: String,
    words: String,
    nth: usize,
}
#[derive(Clone, Debug)]
pub struct Meter {
    limit: Limit,
    place: Place,
}

fn all(shown: &str) -> Vec<(Place, Number, String)> {
    let mut out: Vec<(Place, Number, String)> = vec![];
    let mut last = "";
    for line in shown.lines() {
        // a page as one long text: only the words right before tell where in it a number is
        let long = line.chars().count() > 200;
        for n in numbers(line) {
            let ahead = line[..n.at].trim_end_matches(['-', '−']);
            let words = form(&before(ahead, 4));
            let kind = if long { "long".to_string() } else { format!("{}\n{}", form(last), form(line)) };
            let nth = out.iter().filter(|o| o.0.line == kind && o.0.words == words).count();
            let near = if long { before(ahead, 7) } else { format!("{last} {line}") };
            out.push((Place { line: kind, words, nth }, n, near));
        }
        last = line;
    }
    out
}

impl Meter {
    /// now: what the number is, as the one who asked for this read it off the screen, or nothing.
    pub fn find(condition: &str, now: &str, shown: &str) -> Option<Meter> {
        let limit = Limit::of(condition)?;
        let fits = |n: &Number| limit.unit == ' ' || n.unit == limit.unit;
        let words = |text: &str| text.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| w.len() > 2 && !w.chars().all(|c| c.is_ascii_digit()) && !COMMON.contains(w)).map(|w| w.trim_end_matches('s').to_string()).collect::<HashSet<_>>();
        let about = words(condition);
        let told = |near: &str| words(near).intersection(&about).count();
        let mut found: Vec<(Place, Number, usize)> = all(shown).into_iter().filter(|x| fits(&x.1)).map(|(p, n, near)| { let t = told(&near); (p, n, t) }).collect();
        if let Some(seen) = numbers(now).into_iter().next() {
            // it may have moved on since the picture was taken
            let off = |n: &Number| (n.value - seen.value).abs() / seen.value.abs().max(1.0);
            found.retain(|x| off(&x.1) <= 0.1 && (seen.unit == ' ' || x.1.unit == seen.unit));
            let best = found.iter().map(|x| x.2).max()?;
            found.retain(|x| x.2 == best);
            let nearest = found.iter().map(|x| off(&x.1)).fold(f64::MAX, f64::min);
            found.retain(|x| off(&x.1) <= nearest + 1e-9);
        } else {
            let best = found.iter().map(|x| x.2).max().filter(|b| *b > 0)?;
            found.retain(|x| x.2 == best);
        }
        // the same number as a label and in the text of the page is one, two numbers are a guess
        let value = found.first()?.1.value;
        if found.iter().any(|x| (x.1.value - value).abs() > 1e-9) { return None }
        let one = found.iter().find(|x| x.0.line != "long").or(found.first())?;
        if found.iter().filter(|x| (x.0.line == "long") == (one.0.line == "long")).count() > 1 { return None }
        // already past it: they mean another number, or a model has to say what they mean
        (!limit.passed(value)).then(|| Meter { limit: limit.clone(), place: one.0.clone() })
    }
    /// What it is now. None: it is not to be found.
    pub fn read(&self, shown: &str) -> Option<f64> {
        all(shown).into_iter().find(|x| x.0 == self.place && (self.limit.unit == ' ' || x.1.unit == self.limit.unit)).map(|x| x.1.value)
    }
    pub fn passed(&self, value: f64) -> bool {
        self.limit.passed(value)
    }
}
