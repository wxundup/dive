//! Understands plain requests on this PC, without a model: at once, and the same way every time.
//!
//! It only takes a sentence when every word of it is accounted for and every name in it is exactly one thing that is there: an installed app, an open window,
//! a control on the screen, a well-known site. Anything with a doubt in it goes to the model, which sees the screen.
use std::borrow::Cow;
use std::sync::LazyLock;

use dive_types::{Hands, Value, View, json};

use crate::called::called;
use crate::intent::STEP;
use crate::pat::{Pat, split_space, strip, strip_of};

const ONES: [&str; 20] = ["zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten", "eleven", "twelve", "thirteen", "fourteen", "fifteen", "sixteen", "seventeen", "eighteen", "nineteen"];
const TENS: [&str; 8] = ["twenty", "thirty", "forty", "fifty", "sixty", "seventy", "eighty", "ninety"];
const BIG: [(&str, i64); 3] = [("hundred", 100), ("thousand", 1000), ("million", 1000000)];

fn ones(w: &str) -> Option<i64> {
    ONES.iter().position(|o| *o == w).map(|i| i as i64)
}
fn tens(w: &str) -> Option<i64> {
    TENS.iter().position(|o| *o == w).map(|i| 10 * (i as i64 + 2))
}
fn big(w: &str) -> Option<i64> {
    BIG.iter().find(|b| b.0 == w).map(|b| b.1)
}

pub const SITES: [(&str, &str); 13] = [("wikipedia", "https://en.wikipedia.org"), ("google", "https://www.google.com"), ("github", "https://github.com"), ("reddit", "https://www.reddit.com"), ("gmail", "https://mail.google.com"),
    ("google maps", "https://www.google.com/maps"), ("google docs", "https://docs.google.com"), ("google drive", "https://drive.google.com"), ("excalidraw", "https://excalidraw.com"), ("tldraw", "https://www.tldraw.com"),
    ("stack overflow", "https://stackoverflow.com"), ("amazon", "https://www.amazon.com"), ("twitch", "https://www.twitch.tv")];
pub const SEARCH: [(&str, &str); 8] = [("google", "https://www.google.com/search?q="), ("the web", "https://www.google.com/search?q="), ("the internet", "https://www.google.com/search?q="), ("online", "https://www.google.com/search?q="),
    ("wikipedia", "https://en.wikipedia.org/w/index.php?search="), ("github", "https://github.com/search?q="), ("reddit", "https://www.reddit.com/search/?q="), ("amazon", "https://www.amazon.com/s?k=")];
static WHERE: LazyLock<String> = LazyLock::new(|| SEARCH.map(|s| s.0).join("|"));

static NUMBER: LazyLock<String> = LazyLock::new(|| format!("(?:{})", ONES.iter().chain(&TENS).copied().chain(BIG.map(|b| b.0)).collect::<Vec<_>>().join("|")));

const LATER: &str = r"(?:later(?: on)?|not (?:right )?now|not yet|some other time|another time)";

pats! {
    pub SPOKEN = format!(r"(?i)\b{n}(?:(?:[\s-]+(?:and[\s-]+)?|[\s-]+point[\s-]+|[\s-]+oh[\s-]+){n})*\b", n = *NUMBER);
    pub POLITE = r"(?i)^(?:(?:please|hey|okay|ok|alright|all right|well|yeah|cool|great|so|now|just|uh|um|and|then|also|can you|could you|would you|will you|can we|could we|i want you to|i need you to|i'd like you to|i want to|i wanna|i need to|i'd like to|go ahead and|let's|let me|quickly|real quick)[, ]+)+";
    pub ENDING = r"(?i)(?:,? (?:please|for me|real quick|quickly|now|right now|thanks|thank you))+$";
    pub DOUBT = r"(?i)\b(?:this|that|it|its|these|those|them|they|here|there|one|ones|same|other|another|not|don't|actually|wait|no|mean|meant|uh|um|if|when|because|my|your|his|her|instead|sorry|again|every|all|or)\b";
    pub SUM = r"\A(?:calculate|compute|work out|what's|what is|how much is|type in|type|enter)? ?((?:\d+(?:\.\d+)?)(?: [-+*/] \d+(?:\.\d+)?)+)$";
    SPLITS = format!(r"(?i)[,.;]?\s+(?:and then|and also|after that|then|and)\s+(?={step})|[,.;]\s+(?={step})", step = *STEP);
    ONE_WORD = format!(r"\b({})\b", ONES.join("|"));
    TIMES = r"\s+(?:multiplied by|times)\s+";
    OVER = r"\s+(?:divided by|over)\s+";
    PLUS = r"\s+(?:plus)\s+";
    MINUS = r"\s+(?:minus)\s+";
    ASKS_SEARCH = format!(r"\A(?:google (?!maps|docs|drive)(?P<a>.+)|(?:search|look) (?:on |up |in |through )?(?P<on>{w}) for (?P<b>.+)|(?:search(?: for)?|look up|find|look for) (?P<c>.+?) (?:on |in )?(?P<at>{w}))$", w = *WHERE);
    WEATHER = {
        let when = r"(?:(?:for |on |over )?(?:right now|now|currently|at the moment|outside|(?:around |over )?here|today|tonight|tomorrow|(?:the |this |the coming |the next few )?(?:week|weekend|days)|(?:this |coming )?(?:mon|tues|wednes|thurs|fri|satur|sun)day))";
        format!(r"(?i)\A(?:(?:what(?:['’]?s| is| will| was)?|how(?:['’]?s| is| will)?|show(?: me)?|tell me|check|get(?: me)?|give me) )?(?:the )?(?:(?P<w1>today|tonight|tomorrow|this week)(?:['’]s) )?(?:weather(?: forecast| report)?|forecast)(?: (?:looking|look|going to be|gonna be|be|like|is))*(?: (?P<w2>{when}))?(?: (?:in|for|at|over in) (?P<in>\p{{L}}[\p{{L}} .,'’-]{{1,48}}?))?(?: (?:be|look|like|looking))*(?: (?P<w3>{when}))?\z")
    };
    OPENS_IT = r"\A(?:open|launch|start|go to|pull up|bring up|take me to|switch to|go back to|show me)(?: up)?(?: the)? (.+?)(?: (?:website|site|app|page))?(?: in (?:a|the) (?:new tab|browser))?$";
    /// To an app that is open already, said in one of the many ways there are for it.
    TURNS_TO = r"\A(?:(?:(?:alt[ -]?)?tab|cmd[ -]?tab|command[ -]?tab|switch|change|jump|hop|flip|swap|move|go|get|take me|bring me|get me)(?: (?:over|back))* (?:in ?)?to|(?:tab|hop|jump|go) (?:back )?in|back to|return to|focus(?: on)?|show me)(?: the| my)? (.+?)(?: (?:app|window|again))*$";
    STARTS_IT = r"\A(?:open(?: up)?|launch|start(?: up)?|fire up|pop open|load up|boot up|bring up|pull up|switch (?:over )?to|(?:alt[ -]?)?tab (?:over )?(?:in ?)?to)(?: the| my)? (.+?)(?: (?:app|for me|again))*$";
    /// Only what runs can be switched to, so there a name may also merely sound like it. "Open Notion" with Motion open means another app.
    SWITCHES = r"\A(?:switch|(?:alt|cmd|command)?[ -]?tab|jump|hop|flip|back to)\b";
    BACK = r"\A(?:(?:(?:go|switch|tab|flip|jump|get|take me|change)(?: back)?(?: to)?|back to)(?: the| my)? (?:last|previous|other) (?:app|window)|(?:switch|tab|flip|jump) back|alt[ -]?tab|switch (?:apps|windows))$";
    /// Not for now, and without a time: "later", "not now". With a time it is something to wait for.
    PUT_OFF = format!(r"(?i)\A(.+?)[\s,.;]+(?:(?:but |just |maybe )?{LATER}[\s,.;!]*)+\z");
    NOT_NOW = format!(r"(?i)\A\W*(?:(?:but|or|no|just|actually|wait|well|uh|um|maybe|perhaps|please)\W+)*(?:{LATER}\W*)+\z");
    UNDO = r"(?i)\A\W*(?:(?:no|oh|wait|please|sorry|actually|can you|could you)\b\W*)*(?:undo(?:\s+(?:that|this|it))?|(?:take|put)\s+(?:that|this|it)\s+back)(?:\W+please)?\W*\z";
    ONLY_NO = r"(?i)\A\W*(?:(?:no|nope|nah|don't|do not|wait|please|sorry|actually)\b\W*)+\z";
    NO_ORDER = r"(?i)\A\W*(?:is|was|isn't|wasn't) (?:(?:not|exactly|just|basically) )?(?:what|how|where|why|something|all)\b[^?]*\z";
    PUTS = r"(?i)\A(?:put|type|write|enter) (.+) (?:in|into|as|for)(?: the)? (.+?)(?: (?:field|box))?$";
    TICKS = r"\A(?:(?:turn|switch) (on|off)(?: the)? (.+)$|(?:turn|switch)(?: the)? (.+) (on|off)$|(check|tick|enable|uncheck|untick|disable)(?: the)? (.+)$)";
}

/// (value, how many words) for "forty eight", "seven" or "twelve".
pub(crate) fn below_hundred(words: &[&str]) -> Option<(i64, usize)> {
    if let Some(t) = tens(words[0]) {
        return Some(match words.get(1).and_then(|w| ones(w)) {
            Some(o @ 1..10) => (t + o, 2),
            _ => (t, 1),
        });
    }
    ones(words[0]).map(|o| (o, 1))
}

/// The number these words make, or None when they are not one number.
pub(crate) fn whole(words: &[&str]) -> Option<i64> {
    if words.is_empty() {
        return None;
    }
    if let Some((first, n)) = below_hundred(words)
        && first >= 10
        && n < words.len()
    {
        // said like a year: "twenty forty eight" is 2048
        let rest = if words[n] == "oh" { &words[n + 1..] } else { &words[n..] };
        if !rest.is_empty()
            && let Some((second, m)) = below_hundred(rest)
            && m == rest.len()
            && (second >= 10 || words[n] == "oh")
        {
            return Some(first * 100 + second);
        }
    }
    let (mut total, mut part, mut low) = (0i64, 0i64, 1_000_000_000i64);
    let left: Vec<&str> = words.iter().copied().filter(|w| *w != "and").collect();
    let mut left = &left[..];
    while !left.is_empty() {
        if let Some((value, n)) = below_hundred(left) {
            if part % 100 != 0 {
                return None; // "three four" is two numbers
            }
            part += value;
            left = &left[n..];
        } else if left[0] == "hundred" && 0 < part && part < 100 {
            part *= 100;
            left = &left[1..];
        } else {
            match big(left[0]) {
                Some(b) if left[0] != "hundred" && part != 0 && b < low => {
                    low = b;
                    total += part * low;
                    part = 0;
                    left = &left[1..];
                }
                _ => return None,
            }
        }
    }
    Some(total + part)
}

/// A number that is read out digit by digit, such as a phone or an order number: "oh seven seven double oh, nine hundred six one five" is "07700900615".
fn read_out(text: &str) -> String {
    const ONE: &str = "zero|oh|one|two|three|four|five|six|seven|eight|nine";
    static RUN: LazyLock<Pat> = LazyLock::new(|| {
        let tens = "ten|eleven|twelve|thirteen|fourteen|fifteen|sixteen|seventeen|eighteen|nineteen|twenty|thirty|forty|fifty|sixty|seventy|eighty|ninety";
        let part = format!(r"(?:(?:double|triple) (?:{ONE})|(?:{ONE}) hundred|(?:{ONE})|(?:{tens})(?:[ -](?:{ONE}))?)");
        Pat::new(format!(r"(?i)\b{part}(?:[, -]+{part})+\b(?! (?:hundred|thousand|million))"))
    });
    RUN.replace_with(text, |said| {
        let low = said.to_lowercase();
        let words: Vec<&str> = low.split([' ', ',', '-']).filter(|w| !w.is_empty()).collect();
        let one = |w: &str| if w == "oh" { Some(0) } else { ones(w).filter(|n| *n < 10) };
        let single = words.iter().filter(|w| one(w).is_some()).count();
        if !words.iter().any(|w| ["double", "triple", "oh", "zero"].contains(w)) && single < 5 { return said.to_string() }
        // "oh thirty seven times", "minus nineteen eighty four oh look": those are no zeros
        if words[0] == "oh" && one(words[1]).is_none() && !["double", "triple"].contains(&words[1]) { return said.to_string() }
        if words.len() > 1 && words[words.len() - 1] == "oh" && one(words[words.len() - 2]).is_none_or(|_| words.len() > 2 && one(words[words.len() - 3]).is_none()) { return said.to_string() }
        let (mut out, mut i, mut parts) = (String::new(), 0, 0);
        while i < words.len() {
            let next = words.get(i + 1).copied().unwrap_or("");
            parts += 1;
            let (digits, used) = match (words[i], one(words[i])) {
                ("double", _) => (one(next).unwrap_or(0).to_string().repeat(2), 2),
                ("triple", _) => (one(next).unwrap_or(0).to_string().repeat(3), 2),
                (_, Some(n)) if next == "hundred" => (format!("{n}00"), 2),
                (_, Some(n)) => (n.to_string(), 1),
                (w, None) => match (whole(&[w]), one(next)) {
                    (Some(t), Some(n)) if t >= 20 && t % 10 == 0 && n > 0 => ((t + n).to_string(), 2),
                    (Some(t), _) => (t.to_string(), 1),
                    _ => return said.to_string(),
                },
            };
            out += &digits;
            i += used;
        }
        if parts > 2 || words.iter().any(|w| ["double", "triple"].contains(w)) { out } else { said.to_string() }
    }).into_owned()
}

/// The same words with the numbers as digits: "thirty seven times forty three point four" is "37 times 43.4". Small numbers on their own stay words.
pub fn digits(text: &str) -> String {
    let text = &read_out(text);
    SPOKEN
        .replace_with(text, |said| {
            let lower = said.to_lowercase();
            let words = p!(r"[\s-]+").split(&lower).join(" ");
            let (first, after) = words.split_once(" point ").unwrap_or((&words, ""));
            let after: Vec<Option<i64>> = split_space(after).map(|w| ones(w).filter(|&o| o < 10)).collect();
            let first: Vec<&str> = split_space(first).collect();
            match whole(&first) {
                Some(value) if after.iter().all(Option::is_some) && (value >= 10 || !after.is_empty()) => {
                    let tail: String = after.iter().flatten().map(i64::to_string).collect();
                    if after.is_empty() { value.to_string() } else { format!("{value}.{tail}") }
                }
                _ => said.to_string(),
            }
        })
        .into_owned()
}

/// What a number said in two halves is as an amount of money: "twenty three forty" is 23.40 on a bill and 2340 as an order number.
pub fn prices(text: &str) -> Vec<(String, String)> {
    SPOKEN.find_iter(text).filter_map(|said| {
        let lower = said.as_str().to_lowercase();
        let words: Vec<&str> = lower.split([' ', '-', '\t', '\n']).filter(|w| !w.is_empty()).collect();
        let (first, n) = below_hundred(&words)?;
        let oh = (words.get(n) == Some(&"oh")) as usize;
        let (cents, m) = words.get(n + oh..).filter(|w| !w.is_empty()).and_then(below_hundred)?;
        // "over one fifty" is mostly 150, so only a first half from ten up
        (first >= 10 && (cents >= 10) != (oh == 1) && n + oh + m == words.len()).then(|| (said.as_str().to_string(), format!("{first}.{cents:02}")))
    }).collect()
}

/// The parts of a request, cut before each new instruction: "open notepad and then open spotify".
pub fn split(text: &str) -> Vec<&str> {
    SPLITS.split(text).into_iter().filter(|p| !strip(p).is_empty()).collect()
}

pub fn plain(name: &str) -> String {
    strip(&p!(r"[\W_]+").replace(name, " ")).to_lowercase()
}

/// The number of the one control with exactly this name, or None.
pub fn only(name: &str, view: &View, roles: &[&str]) -> Option<usize> {
    let name = plain(name);
    let mut hits = view.elements.iter().enumerate().filter(|(_, e)| roles.contains(&e.role.as_str()) && plain(&e.name) == name).map(|(i, _)| i);
    hits.next().filter(|_| hits.next().is_none())
}

/// "37 times 43.4" as "37*43.4", or None.
pub fn sum_of(text: &str) -> Option<String> {
    let low = digits(text).to_lowercase().replace(',', "");
    let mut low = ONE_WORD.replace_with(&low, |w| ones(w).map_or_else(|| w.to_string(), |n| n.to_string())).into_owned();
    for (words, sign) in [(&TIMES, " * "), (&OVER, " / "), (&PLUS, " + "), (&MINUS, " - ")] {
        low = words.replace(&low, sign).into_owned();
    }
    SUM.captures(strip_of(&low, " ?.")).map(|m| m[1].replace(' ', ""))
}

/// Python's numbers, as far as a sum of this kind needs them: whole ones stay exact, a point or a division makes a float.
#[derive(Clone, Copy)]
enum Num {
    Int(i128),
    Float(f64),
}
impl Num {
    fn f(self) -> f64 {
        match self {
            Num::Int(i) => i as f64,
            Num::Float(f) => f,
        }
    }
    fn with(self, sign: u8, other: Num) -> Option<Num> {
        if sign == b'/' {
            return (other.f() != 0.0).then(|| Num::Float(self.f() / other.f()));
        }
        if let (Num::Int(a), Num::Int(b)) = (self, other)
            && let Some(n) = match sign { b'*' => a.checked_mul(b), b'+' => a.checked_add(b), _ => a.checked_sub(b) }
        {
            return Some(Num::Int(n));
        }
        let (a, b) = (self.f(), other.f());
        Some(Num::Float(match sign { b'*' => a * b, b'+' => a + b, _ => a - b }))
    }
}

/// Only digits and signs get here, see SUM. None where Python would not take it: digits of other scripts, or "007".
fn work_out(expression: &str) -> Option<f64> {
    let number = |s: &str| -> Option<Num> {
        if !s.is_ascii() {
            None
        } else if s.contains('.') {
            s.parse().ok().map(Num::Float)
        } else if s.starts_with('0') && s.bytes().any(|b| b != b'0') {
            None
        } else {
            s.parse().ok().map(Num::Int).or_else(|| s.parse().ok().map(Num::Float))
        }
    };
    let (mut sum, mut term, mut pending, mut from) = (Num::Int(0), None::<Num>, b'+', 0);
    let (mut times, b) = (b'*', expression.as_bytes());
    for i in 0..=b.len() {
        if i < b.len() && !matches!(b[i], b'+' | b'-' | b'*' | b'/') {
            continue;
        }
        let n = number(&expression[from..i])?;
        let product = match term {
            None => n,
            Some(t) => t.with(times, n)?,
        };
        match b.get(i) {
            Some(&s @ (b'*' | b'/')) => (term, times) = (Some(product), s),
            other => {
                sum = sum.with(pending, product)?;
                (term, pending) = (None, other.copied().unwrap_or(b'+'));
            }
        }
        from = i + 1;
    }
    Some(sum.f())
}

/// f"{value:,.10g}"
fn grouped(value: f64) -> String {
    if !value.is_finite() {
        return format!("{value}").to_lowercase();
    }
    let e = format!("{value:.9e}");
    let (mantissa, exp) = e.split_once('e').unwrap_or((&e, "0"));
    let exp: i32 = exp.parse().unwrap_or(0);
    let trim = |s: &str| if s.contains('.') { s.trim_end_matches('0').trim_end_matches('.').to_string() } else { s.to_string() };
    if !(-4..10).contains(&exp) {
        return format!("{}e{}{:02}", trim(mantissa), if exp < 0 { '-' } else { '+' }, exp.abs());
    }
    let s = trim(&format!("{value:.*}", (9 - exp) as usize));
    let (sign, s) = s.strip_prefix('-').map_or(("", &s[..]), |r| ("-", r));
    let (int, rest) = s.split_at(s.find('.').unwrap_or(s.len()));
    let mut out = String::from(sign);
    for (i, c) in int.chars().enumerate() {
        if i > 0 && (int.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    out + rest
}

/// urllib.parse.quote_plus
fn quote_plus(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        match b {
            b' ' => out.push('+'),
            b if b.is_ascii_alphanumeric() || b"_.-~".contains(&b) => out.push(b as char),
            b => out += &format!("%{b:02X}"),
        }
    }
    out
}

/// Python's $ takes a match up to a last newline and leaves that one in place.
fn without_ending(c: Cow<str>) -> String {
    let (body, newline) = c.strip_suffix('\n').map_or((&*c, ""), |b| (b, "\n"));
    ENDING.replace(body, "").into_owned() + newline
}

/// A request without what is only polite: "alright, can you open a new tab please?" is "open a new tab".
pub fn bare(text: &str) -> String { without_ending(POLITE.replace(strip_of(text, " ,.!;?"), "")).trim_end_matches([' ', ',']).into() }

/// "Open Discord later, not now": the part before it.
pub fn put_off(text: &str) -> Option<String> { PUT_OFF.captures(text).map(|m| m[1].to_string()) }
/// Said right after a request, this puts it off: "not now".
pub fn not_now(text: &str) -> bool { NOT_NOW.is_match(text) }
/// The rest of "no wait ... don't", cut in two by a pause.
pub fn only_no(text: &str) -> bool { ONLY_NO.is_match(text) }
/// "Undo that". Right after an app was brought up it means that and not what they last typed there.
pub fn undoes(text: &str) -> bool { UNDO.is_match(text) }
/// Said right after "open Discord", this shows that it was no request: "is what I told him yesterday".
pub fn no_order(text: &str) -> bool { NO_ORDER.is_match(text) }

/// "What's the weather like in Porto tomorrow?" when nothing else is asked: {"a":"weather","place","when"}. A question that wants a yes or advice is for the model.
pub fn weather(text: &str) -> Option<Value> {
    let c = bare(text);
    let m = WEATHER.captures(c.trim_matches([' ', '?', '.', '!', ',']))?;
    let g = |k: &str| m.name(k).map_or("", |g| g.as_str().trim());
    let mut place = g("in");
    if p!(r"(?i)\A(?:my (?:area|town|city|place)|here|town|the area|general)\z").is_match(place) { place = "" }
    if DOUBT.is_match(place) || p!(r"(?i)\b(?:next|weeks?|days?|hours?|month|weekend|morning|evening|afternoon|night|where|which|like|with|than|and|was|were|is|are|be|been|has|had|have|will|would|can|could|got|gets|looks?|looked|seems?|feels?|made|makes|ruined|sucks?|so|very|really|too|we|you|i|he|she|please)\b|\d").is_match(place) || split_space(place).count() > 4 { return None }
    let when = [g("w1"), g("w2"), g("w3")].into_iter().find(|w| !w.is_empty()).unwrap_or("").to_lowercase();
    let when = p!(r"\A(?:for |on |over )?(?:the |this |coming )?(?:next few )?").replace(&when, "").into_owned();
    let when = match when.as_str() { "right now" | "outside" | "here" | "around here" | "over here" | "now" | "currently" | "at the moment" => "", w => w };
    Some(json!({"a": "weather", "place": place, "when": when}))
}

/// The actions for one part, or None. before: what the parts before it came to.
fn one(part: &str, hands: &dyn Hands, view: Option<&View>, before: &[Value]) -> Option<Vec<Value>> {
    let c = bare(part);
    let c = c.as_str();
    let low = c.to_lowercase();
    if let Some(expression) = sum_of(c) {
        if before.last().is_some_and(|a| *a == json!({"a": "open", "app": "calculator"})) {
            return Some(vec![json!({"a": "type", "text": expression + "\n"})]);
        }
        if !before.is_empty() || p!(r"/0+(?:\.0*)?(?![\d.])").is_match(&expression) {
            return None;
        }
        let value = work_out(&expression)?;
        let spaced = p!(r"[-+*/]").replace_with(&expression, |s| format!(" {s} ")).replace('*', "×").replace('/', "÷");
        return Some(vec![json!({"a": "say", "text": format!("{spaced} = {}", grouped(value))})]);
    }
    if let Some(m) = ASKS_SEARCH.captures(&low) {
        // the words as they were said, so as not to lose their capitals
        let w = m.name("a").or_else(|| m.name("b")).or_else(|| m.name("c"))?;
        let what: String = c.chars().skip(low[..w.start()].chars().count()).take(w.as_str().chars().count()).collect();
        if DOUBT.is_match(&what) || split_space(&what).count() > 12 || !before.is_empty() {
            return None;
        }
        let at = m.name("on").or_else(|| m.name("at")).map_or("google", |g| g.as_str());
        let base = SEARCH.iter().find(|s| s.0 == at)?.1;
        return Some(vec![json!({"a": "url", "u": format!("{base}{}", quote_plus(&digits(&what)))})]);
    }
    if before.is_empty() && let Some(a) = weather(c) { return Some(vec![a]) }
    if before.is_empty() && let Some(a) = turns(&low, hands, view) { return Some(vec![a]) }
    if let Some(m) = OPENS_IT.captures(&low) {
        let name = digits(&m[1]);
        let opens = p!(r"\A(?:open|launch|start|pull up|bring up)").is_match(&low);
        if DOUBT.is_match(&name) {
            return None;
        }
        if opens && hands.find_app(&name, true).is_some_and(|a| !a.is_empty()) && !low.contains(" in a") {
            return Some(vec![json!({"a": "open", "app": name})]);
        }
        // "open a notepad"
        if opens && let Some(one) = name.strip_prefix("a ").or_else(|| name.strip_prefix("an ")) && hands.find_app(one, true).is_some_and(|a| !a.is_empty()) {
            return Some(vec![json!({"a": "open", "app": one})]);
        }
        let wanted = plain(&name);
        let windows = hands.windows();
        let there: Vec<isize> = windows.iter().filter(|(_, t)| p!(r"\s[-|–—:•·]\s").split(t).iter().any(|p| plain(p) == wanted)).map(|w| w.0).collect();
        if !opens && there.len() == 1 {
            let again = hands.windows();
            let title = again.iter().find(|w| w.0 == there[0])?.1.clone();
            return Some(vec![json!({"a": "focus", "title": title})]);
        }
        if let Some(site) = SITES.iter().find(|s| s.0 == name)
            && there.is_empty()
            && !["switch", "go back", "show"].iter().any(|s| low.starts_with(s))
        {
            return Some(vec![json!({"a": "url", "u": site.1})]);
        }
        return None;
    }
    let view = view.filter(|_| before.is_empty())?; // what comes after another step may be about a different screen
    if let Some(m) = PUTS.captures(c)
        && let Some(i) = only(&m[2], view, &["edit"])
        && !DOUBT.is_match(&m[1])
        && split_space(&m[1]).count() <= 5
        && !p!(r"(?i)\b(?:and|in|into)\b").is_match(&m[1])
    {
        return Some(vec![json!({"a": "type", "id": i, "text": &m[1], "clear": true})]);
    }
    if let Some(m) = TICKS.captures(&low) {
        let g = |i| m.get(i).map(|g| g.as_str());
        let on = match g(1).or(g(4)) {
            Some(w) => w == "on",
            None => matches!(g(5), Some("check" | "tick" | "enable")),
        };
        if let Some(i) = only(g(2).or(g(3)).or(g(6))?, view, &["checkbox"])
            && split_space(&view.elements[i].state).any(|s| s == if on { "off" } else { "on" })
        {
            return Some(vec![json!({"a": "click", "id": i})]);
        }
    }
    None
}

/// One of their apps, by whatever they call it. None: it may be something else, such as a page of the app in front.
fn turns(low: &str, hands: &dyn Hands, view: Option<&View>) -> Option<Value> {
    if BACK.is_match(low) { return hands.window_before().map(|title| json!({"a": "focus", "title": title})) }
    let starts = STARTS_IT.captures(low);
    let name = starts.as_ref().or(TURNS_TO.captures(low).as_ref())?[1].to_string();
    if DOUBT.is_match(&name) || split_space(&name).count() > 4 { return None }
    // "go to settings" is most likely the page in front of them that is called that
    if starts.is_none() && view.is_some_and(|v| v.elements.iter().any(|e| e.role != "text" && plain(&e.name) == plain(&name))) { return None }
    let (open, all) = hands.apps_there();
    if open.is_empty() && all.is_empty() { return None }
    let app = called(&name, &open, if starts.is_some() { &all } else { &[] }, hands.main_browser().as_deref(), SWITCHES.is_match(low))?;
    Some(json!({"a": "open", "app": app}))
}

/// All of the request as actions, or None when any part of it needs a closer look.
pub fn steps(text: &str, hands: &dyn Hands, view: Option<&View>) -> Option<Vec<Value>> {
    let mut out = vec![];
    for part in split(text) {
        out.extend(one(part, hands, view, &out)?);
    }
    (!out.is_empty()).then_some(out)
}

/// The words may go on, as in "google cheap flights ... to Lisbon", so a short pause is not the end yet.
pub fn open_ended(actions: &[Value]) -> bool {
    actions.iter().any(|a| a["a"] == "type" || a["a"] == "weather" && a["place"] == "" || a["a"] == "url" && a["u"].as_str().is_some_and(|u| u.contains('=')))
}
