//! What they say about the words Dive has written on the screen: "make it red", "way bigger", "white background", "put it on the left", "get rid of that".
//!
//! A sentence counts only when every word of it is understood. Anything else is for the model, which can do all of this too.
use dive_types::{Re, re};

#[derive(Clone, Debug, PartialEq)]
pub enum Change {
    /// that many times as large
    Times(f64),
    Points(f64),
    /// a name or #rrggbb
    Color(String),
    /// behind the words: a color, "none", or "plate" for whatever can be read best
    Paper(String),
    /// "another": one they have not had
    Font(String),
    Bold(bool),
    Italic(bool),
    Underline(bool),
    /// "top left", "right", "middle"
    Side(String),
    /// that way, in parts of the screen
    Nudge(f64, f64),
    /// where their mouse is
    Here,
    /// anywhere else
    Elsewhere,
    Off,
    /// the words that were there before
    Back,
    /// as Dive writes by itself
    Normal,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Asked {
    pub changes: Vec<Change>,
    /// they named Dive's own words: "your text", "what you wrote". Without it "it" may also be something else
    pub named: bool,
    /// it is about how Dive writes from now on, and not only about these words
    pub always: bool,
}

const COLORS: [(&str, &str); 34] = [
    ("red", "#ff5a4d"), ("orange", "#ff9a3d"), ("yellow", "#ffd23f"), ("green", "#4fcf7f"), ("blue", "#4da3ff"), ("purple", "#b07cff"), ("pink", "#ff7fb4"), ("white", "#ffffff"), ("black", "#1b1816"), ("gray", "#9aa3ad"), ("grey", "#9aa3ad"), ("brown", "#a5693f"), ("gold", "#ffd700"),
    ("golden", "#ffd700"), ("silver", "#c0c0c0"), ("teal", "#14a3a3"), ("cyan", "#3fdcf0"), ("turquoise", "#40e0d0"), ("magenta", "#ff3fd0"), ("violet", "#a56bff"), ("navy", "#1c2f6b"), ("lime", "#a8f03c"), ("maroon", "#8a2335"), ("beige", "#efe3c8"), ("coral", "#ff7f50"),
    ("salmon", "#fa8072"), ("indigo", "#5a4fd6"), ("lavender", "#cdb8ff"), ("mint", "#9cf0c8"), ("olive", "#8a8f3a"), ("crimson", "#dc143c"), ("peach", "#ffbf99"), ("cream", "#fff3d6"), ("rose", "#ff6f91"),
];
/// The name when the glass knows it, else its hex. "dark" and "light" move it toward black or white.
fn color(shade: Option<&str>, name: &str) -> Option<String> {
    let (n, hex) = COLORS.iter().find(|c| c.0 == name)?;
    let (toward, k) = match shade {
        None => return Some(if COLORS.iter().position(|c| c.0 == *n).is_some_and(|i| i < 10) { (*n).into() } else { (*hex).into() }),
        Some("dark" | "deep") => (0.0, 0.45),
        Some("light" | "pale" | "soft") => (255.0, 0.5),
        Some(_) => (0.0, 0.0),
    };
    let all = [1, 3, 5].map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap_or(0) as f64);
    let (low, high) = (all.iter().copied().fold(255.0, f64::min), all.iter().copied().fold(0.0, f64::max));
    let [r, g, b] = all.map(|v| {
        // bright, hot, neon: as far from gray as it goes
        let v = if k == 0.0 && high - low > 20.0 { low * 0.35 + (v - low) / (high - low) * (255.0 - low * 0.35) } else { v + (toward - v) * k };
        v.round().clamp(0.0, 255.0) as u8
    });
    Some(format!("#{r:02x}{g:02x}{b:02x}"))
}

/// A color by the words people use for it, or as #rrggbb: "red", "dark green", "hot pink". None: that is no color.
pub fn color_of(text: &str) -> Option<String> {
    let low = text.trim().to_lowercase().replace(['-', '_'], " ");
    if low.strip_prefix('#').is_some_and(|h| [3, 6, 8].contains(&h.len()) && h.bytes().all(|c| c.is_ascii_hexdigit())) { return Some(low) }
    let m = re!(r"^(?P<shade>dark|deep|light|pale|soft|bright|hot|neon|vivid)? ?(?P<name>[a-z]+)$").captures(low.as_str()).ok()??;
    color(m.name("shade").map(|s| s.as_str()), &m["name"])
}

/// Nothing is lost when these words are left out at the beginning or the end.
fn bare(text: &str) -> String {
    let low: String = text.to_lowercase().replace('’', "'").chars().map(|c| if c.is_alphanumeric() || "'#%.-".contains(c) { c } else { ' ' }).collect();
    let low = low.split_whitespace().map(|w| w.trim_matches(|c| ".-".contains(c))).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ");
    let first = re!(r"^(?:(?:okay|ok|nice|great|cool|perfect|good|yeah|yes|yep|now|and|also|hey|so|well|oh|hmm|um|uh|no(?! (?:back|plate|box|bubble|paper|bold|ital|underl))|wait|actually|alright|right|then|but|(?:can|could|would|will) you|you (?:can|could|may)|please|just|maybe|try to|try|i(?:'d| would) (?:like|prefer|want)(?: you)?(?: to)?|i (?:want|need)(?: you)?(?: to)?|let's|go ahead and|how about|what about|what if|actually|quickly|quick)\b ?)+");
    let last = re!(r"(?: (?:please|for me|now|then|thanks|thank you|instead|actually|too|as well|okay|ok|if you can|real quick|again please))+$");
    last.replace(&first.replace(&low, ""), "").trim().to_string()
}
const NAMED: &str = r"(?:your (?:own )?(?:text|words?|writing|handwriting|answers?|repl(?:y|ies)|messages?|responses?|notes?|letters|lettering|font)|the (?:answer|note|reply|response|text you (?:wrote|typed)|words you (?:wrote|typed)|text on (?:the|my) screen|words on (?:the|my) screen)|what you(?:'ve)? (?:just )?(?:wrote|write|written|said|say|typed))";
const IT: &str = r"(?:(?:the|that|this) (?:whole )?(?:list|checklist|sign|note)|it(?:'s)?|this(?: one)?|that(?: one)?|these|those|them|the (?:text|words|writing|letters|lettering|message|font)|text|letters|that text|this text|those words)";
const NAME: &str = r"(?:red|orange|yellow|green|blue|purple|pink|white|black|gray|grey|brown|gold|golden|silver|teal|cyan|turquoise|magenta|violet|navy|lime|maroon|beige|coral|salmon|indigo|lavender|mint|olive|crimson|peach|cream|rose)";
const SHADE: &str = r"(?:(?P<shade>dark|deep|light|pale|soft|bright|hot|neon|vivid)(?:er)? )?";
const MOOD: &str = r"(?:playful|goofy|silly|childish|cute|cheerful|whimsical|friendly|casual|relaxed|personal|informal|technical|techy|nerdy|geeky|robotic|retro|elegant|classy|classic|formal|serious|traditional|old[ -]fashioned|sophisticated|literary)";
const FOR: &str = r"(?: for (?:it|that|this|them|these|those))?";
const BEHIND: &str = r"(?:background|backdrop|back|plate|box|bubble|paper)";

type Found<'a> = fancy_regex::Captures<'a, str>;

macro_rules! built {
    ($($part:expr),+) => {{
        static RE: std::sync::LazyLock<Re> = std::sync::LazyLock::new(|| Re::new(&format!("^(?:{})(?= |$)", [$($part),+].concat())).expect("pattern"));
        &*RE
    }};
}

pub fn read(text: &str) -> Option<Asked> {
    understood(text).or_else(|| {
        // "I'm back, so that can go": why it goes is nothing to do
        let why = re!(r"(?i)^(?:(?:okay|ok|alright|right|well|so|yeah)[, ]+)*(?:i(?:'|’)?m|i(?:'|’)?ve|i (?:am|have|got|did)|we(?:'|’)?(?:re|ve)|we (?:are|have|got|did)|that(?:'|’)?s|all|everything)\b[^.!?]{2,60}?(?:[.,!] *(?:so |and )?| so | and )(?=\S+ \S)");
        let rest = &text[why.find(text).ok()??.end()..];
        understood(rest).filter(|a| a.changes == [Change::Off])
    })
}
fn understood(text: &str) -> Option<Asked> {
    let whole = bare(text);
    if whole.is_empty() || whole.split(' ').count() > 24 { return None }
    let mut out = Asked::default();
    let always = re!(r"\b(?:from now on|from here on|always|every ?time|all the time|by default|as (?:the|a|my) default|in (?:the )?future|going forward|for everything(?: you (?:write|say))?|keep (?:it|that|writing) (?:like|that way|this way)(?: that| this)?|(?:like|that) (?:that )?every time)\b");
    let mut rest = always.replace_all(&whole, " ").split_whitespace().collect::<Vec<_>>().join(" ");
    out.always = rest != whole;
    // "write bigger" and "write your answers in red" are about how it writes, "write that in red" is about these words
    if hit(re!(r"^(?:write|type|answer|reply|talk)(?: to me)?(?: your (?:answers|replies|responses|messages|text)| everything)? (?!it|this|that|these|those|them|the)"), &format!("{rest} ")) && !hit(re!(r"^(?:write|type)(?: \S+)* (?:it|that|this)\b"), &rest) { out.always = true }
    if hit(re!(r"\b(?:all )?your (?:answers|replies|responses|messages)\b"), &rest) { out.always = true }
    if rest.is_empty() { return None }
    let mut said_off = false;
    while !rest.is_empty() {
        let before = rest.len();
        let mut take = |re: &Re, act: &mut dyn FnMut(&Found) -> bool| -> bool {
            let Ok(Some(m)) = re.captures(rest.as_str()) else { return false };
            if m[0].is_empty() || !act(&m) { return false }
            let end = m[0].len();
            rest = rest[end..].trim_start().to_string();
            true
        };
        let group = |m: &Found, n: &str| m.name(n).map(|x| x.as_str().to_string());
        let mut add = |c: Change| { out.changes.push(c); true };
        // --- away and back
        let _ = take(built!(r"(?:(?:clear|wipe|empty)(?: (?:the|my))? screen|(?:clear|wipe|hide|dismiss|put away|get rid of|remove|delete|erase|close)(?: all(?: of)?)? ", NAMED, r"|(?:clear|wipe|hide|dismiss) ", IT, r"|take ", IT, r" (?:away|off|down)(?: (?:the|my) screen)?|take (?:away|off|down) ", IT, r"|get rid of (?:the (?:text|words|writing|message)|that text|this text)|(?:clear|get|take) ", IT, r" off (?:the|my) screen)(?: (?:from|off) (?:the|my) screen| away)?"), &mut |m| { said_off = m[0].contains("screen") || hit(re!(r"\byour\b|\bwritten?\b|\bwrote\b|answer|note|reply"), &m[0]); add(Change::Off) })
            || take(built!(r"(?:get rid of|lose|drop) ", IT, "|", IT, " can (?:go|come (?:down|off))(?: away)?"), &mut |_| add(Change::Off))
            || take(built!(r"(?:bring|put|get) (?:", IT, "|", NAMED, r") back(?: (?:up|on (?:the|my) screen))?|(?:show|write|type)(?: me)? (?:", IT, "|", NAMED, r") again|what did you (?:just )?(?:say|write)"), &mut |_| add(Change::Back))
            || take(built!(r"(?:(?:back|go back|change back|switch back|return) )?(?:to )?(?:(?:the|your) )?(?:normal|usual|default|regular|standard)(?: (?:text|writing|style|look|size|font|way))?(?: again)?|(?:back )?(?:to )?(?:how|the way) (?:it|you) (?:was|were|wrote)(?: before)?|reset(?: (?:", IT, "|", NAMED, r"))?(?: style)?"), &mut |m| add(if m[0].contains("size") { Change::Points(20.0) } else { Change::Normal }))
        // --- what is behind the words
            || take(built!(r"(?:(?:with )?no|without(?: a| the| any)?|(?:remove|lose|drop|delete|hide|take away|take off|get rid of|clear) (?:the|that|its|your)(?: ", NAME, r")?) ", BEHIND, r"(?: (?:color|colour))?(?: (?:behind|from) (?:it|that|the text|your text))?|(?:make )?(?:the )?background (?:transparent|see[- ]through|clear|invisible)|transparent(?: background)?"), &mut |_| add(Change::Paper("none".into())))
            || take(built!(r"(?:on |over |with |put |give (?:it|that|them|the text|your text) |add |use )*(?:a |an |the |some )?", SHADE, "(?P<name>", NAME, ") ", BEHIND, r"(?: (?:color|colour))?(?: behind (?:it|that|them|the text|your text))?"), &mut |m| color(group(m, "shade").as_deref(), &m["name"]).is_some_and(|c| add(Change::Paper(c))))
            || take(built!(r"(?:(?:change|make|turn|set|color|colour|paint|switch) )?(?:the |your |its )?", BEHIND, r"(?: (?:color|colour))?(?: (?:to|in|into|be|is|should be))?(?: a)? ", SHADE, "(?P<name>", NAME, ")"), &mut |m| color(group(m, "shade").as_deref(), &m["name"]).is_some_and(|c| add(Change::Paper(c))))
            || take(built!(r"on (?:a )?", SHADE, "(?P<name>", NAME, ")"), &mut |m| color(group(m, "shade").as_deref(), &m["name"]).is_some_and(|c| add(Change::Paper(c))))
            || take(built!(r"(?:put |with |add |give (?:it|that|them) )(?:a |the )?", BEHIND, r"(?: behind (?:it|that|them|the text|your text))?"), &mut |_| add(Change::Paper("plate".into())))
        // --- how large
            || take(built!(r"(?:is |are |it's |that's )?(?:way |much |a bit |a little )?too (?:small|tiny|little)(?: (?:to|for me to) (?:read|see))?|(?:i )?can(?:'t|not) (?:read|see) (?:", IT, "|", NAMED, r")"), &mut |_| add(Change::Times(1.6)))
            || take(built!(r"(?:is |are |it's |that's )?(?:way |much |a bit |a little )?too (?:big|large|huge)"), &mut |_| add(Change::Times(0.65)))
            || take(built!(r"(?P<n>\d+(?:\.\d+)?|two|three|four|five|ten) times (?:as |the )?(?P<which>big|large|bigger|larger|size|small|smaller)(?: as (?:it is|it was|that|now|before))?"), &mut |m| {
                let n = match &m["n"] { "two" => 2.0, "three" => 3.0, "four" => 4.0, "five" => 5.0, "ten" => 10.0, n => n.parse().unwrap_or(1.0) };
                n > 0.0 && add(Change::Times(if m["which"].starts_with("small") { 1.0 / n } else { n }))
            })
            || take(built!(r"(?P<n>\d+)(?: ?%| percent) (?P<which>bigger|larger|smaller)"), &mut |m| { let n: f64 = m["n"].parse().unwrap_or(0.0); add(Change::Times(if &m["which"] == "smaller" { (1.0 - n / 100.0).max(0.1) } else { 1.0 + n / 100.0 })) })
            || take(built!(r"(?:(?:in|at|to|the|a) )*(?:(?:font|text|letter) )?size (?:to |of |at )?(?P<n>\d+)(?: ?(?:pt|px|points?|pixels?))?|(?:(?:in|at|to) )?(?P<m>\d+) ?(?:pt|px|points?|pixels?)(?: (?:font|text|letters|size))?"), &mut |m| group(m, "n").or(group(m, "m")).and_then(|n| n.parse::<f64>().ok()).filter(|n| (6.0..=400.0).contains(n)).is_some_and(|n| add(Change::Points(n))))
            || take(built!(r"(?:in )?(?P<much>way way |way |much much |much |a lot |lots |so much |even |a (?:little )?bit |a little |a tad |slightly |somewhat |twice as |double |really |very |super |some )?(?P<way>bigger|larger|big|large|huge|giant|enormous|massive|gigantic|smaller|small|tiny|double (?:the )?size|twice (?:the size|as (?:big|large))|half (?:the size|as (?:big|large)))(?: (?:letters|text|font|writing|words|size|lettering|print))?"), &mut |m| {
                let much = group(m, "much").unwrap_or_default();
                let k = match much.trim() { "" | "even" | "some" => 1.0, "a bit" | "a little bit" | "a little" | "a tad" | "slightly" | "somewhat" => 0.5, "way way" | "much much" => 2.6, _ => 2.0 };
                let to = |f: f64| f.powf(k);
                let f = match &m["way"] {
                    "bigger" | "larger" => to(1.55),
                    "smaller" => 1.0 / to(1.5),
                    "big" | "large" if much.trim() == "twice as" => 2.0,
                    "big" | "large" => if k > 1.0 { 3.0 } else { 2.0 },
                    "huge" | "giant" | "enormous" | "massive" | "gigantic" => 3.6,
                    "small" => 0.7,
                    "tiny" => 0.55,
                    w if w.starts_with("half") => 0.5,
                    _ => 2.0,
                };
                add(Change::Times(f))
            })
            || take(built!(r"(?P<way>increase|enlarge|raise|blow up|scale up|zoom in on|decrease|reduce|shrink|scale down|lower)(?: the size of)?(?: (?:", NAMED, "|", IT, r"|the))?(?: (?:font|text|letter))?(?: size)?(?: (?P<much>a bit|a little|a lot|slightly))?"), &mut |m| {
                let k = match group(m, "much").as_deref() { None => 1.0, Some("a lot") => 2.0, _ => 0.5 };
                add(Change::Times(if ["decrease", "reduce", "shrink", "scale down", "lower"].contains(&&m["way"]) { 1.0 / 1.5f64.powf(k) } else { 1.55f64.powf(k) }))
            })
        // --- the letters
            || take(built!(r"(?:(?:in|to|use|with|into|as) )*(?:a |an |the |your |my )?(?P<font>handwriting|handwritten|cursive|script|serif|typewriter|monospaced?|comic sans(?: ms)?|georgia|times(?: new roman)?|arial|helvetica|calibri|cambria|verdana|impact|courier(?: new)?|consolas|segoe(?: ui| print| script)?|papyrus|tahoma|garamond|century gothic|bahnschrift|ink free|cascadia(?: mono| code)?|lucida(?: \w+)?|trebuchet(?: ms)?|palatino(?: linotype)?|sylfaen|candara|corbel|constantia|franklin gothic|gabriola)(?: (?:font|style|letters|lettering|writing|text|typeface))?"), &mut |m| {
                add(Change::Font(match &m["font"] { "handwritten" | "cursive" | "script" => "handwriting", "monospaced" | "monospace" => "typewriter", f => f }.into()))
            })
            || take(built!(r"(?:(?:in|to|use|with|try|pick|choose|give (?:it|that|them)|make (?:it|that)) )*(?:a |an |the |some )?(?:(?:bit|little|lot|much|slightly) )*(?:more )?(?P<mood>", MOOD, r") (?:font|typeface|lettering|handwriting)", FOR), &mut |m| {
                add(Change::Font(match &m["mood"] {
                    "playful" | "goofy" | "silly" | "childish" | "cute" | "cheerful" | "whimsical" => "comic sans",
                    "friendly" | "casual" | "relaxed" | "personal" | "informal" => "handwriting",
                    "technical" | "techy" | "nerdy" | "geeky" | "robotic" | "retro" => "typewriter",
                    _ => "serif",
                }.into()))
            })
            || take(built!(r"(?:(?:in|to|use|with|try|pick|choose) )*(?:a |an |the |some )?(?:another|different|other|new|nicer|cooler|funny|fun|fancy|cool|nice) (?:font|typeface|lettering|handwriting)", FOR, r"|(?:change|switch) (?:the|your) (?:font|typeface)$"), &mut |_| add(Change::Font("another".into())))
            || take(built!(r"(?:in |use |to )*(?:the |a )?(?P<font>(?!(?:more|less|better|that|this|it|your|big|small|red|change|switch|set|make|use|the|put|write|type|show|give|turn|have|with|and|but|in|to|a|an|my|its|me|do|try|text|words?)\b)[a-z][a-z ]{2,28}?) (?:font|typeface)"), &mut |m| add(Change::Font(m["font"].into())))
            || take(built!(r"(?:in |to )?(?P<off>not |no longer |un|less |remove the |no |without )?(?P<how>bold(?:er|ed)?|thick(?:er)?|heavier|italics?|slanted|underlined?|underlining|thinner|lighter)(?: (?:letters|text|font|type|print))?"), &mut |m| {
                let on = m.name("off").is_none();
                add(match &m["how"] { "thinner" | "lighter" => Change::Bold(false), h if h.starts_with("ital") || h == "slanted" => Change::Italic(on), h if h.starts_with("underl") => Change::Underline(on), _ => Change::Bold(on) })
            })
        // --- the place
            || take(built!(r"(?:move |shift |push |bring |slide |scoot |nudge |put |go )(?:(?:", NAMED, "|", IT, r") )?(?:over |a bit |a little |a little bit |further |more |to the |way )*(?P<way>up|down|left|right|higher|lower)(?: (?:a bit|a little|a little bit|more|further|a lot))?$"), &mut |m| {
                let far = if m[0].contains("way") || m[0].contains("a lot") { 0.3 } else if m[0].contains("bit") || m[0].contains("little") { 0.06 } else { 0.14 };
                let (x, y) = match &m["way"] { "up" | "higher" => (0.0, -1.0), "down" | "lower" => (0.0, 1.0), "left" => (-1.0, 0.0), _ => (1.0, 0.0) };
                add(Change::Nudge(x * far, y * far))
            })
            || take(built!(r"(?:(?:over|up|down|all the way|to|on|in|at|into|toward|towards|next to|by|onto) )*(?:the |my )?(?P<a>top|upper|bottom|lower|left|right|middle|center|centre)(?:(?: |-)(?P<b>left|right|middle|center|centre))?(?: hand)?(?: (?:side|corner|edge|half|part))?(?: of (?:the|my) (?:screen|monitor|page|window|display))?"), &mut |m| {
                let plain = |s: &str| match s { "upper" => "top", "lower" => "bottom", "center" | "centre" => "middle", s => s }.to_string();
                let (a, b) = (plain(&m["a"]), group(m, "b").map(|b| plain(&b)).filter(|b| b != "middle"));
                add(Change::Side(b.map_or(a.clone(), |b| format!("{a} {b}"))))
            })
            || take(built!(r"(?:over |right )?(?:here|there|to my (?:mouse|cursor|pointer)|(?:next to|at|where|by) my (?:mouse|cursor|pointer)(?: is)?|where i(?:'m| am) pointing)"), &mut |_| add(Change::Here))
            || take(built!(r"(?:out of the way|somewhere else|elsewhere|to another (?:place|spot)|to a different (?:place|spot)|off (?:of )?(?:that|this|there))"), &mut |_| add(Change::Elsewhere))
        // --- a color alone comes after everything that may begin with one
            || take(built!(r"(?:(?:in|to|into|be) )*(?:a |the )?(?:(?:color|colour) )?", SHADE, "(?P<name>", NAME, r")(?: (?:color|colour|text|letters|font|ink|words|writing|lettering))?"), &mut |m| color(group(m, "shade").as_deref(), &m["name"]).is_some_and(|c| add(Change::Color(c))))
        // --- words that only hold it together
            || take(built!(NAMED), &mut |_| { said_off = true; true })
            || take(built!(r"(?:make|write|turn|have|put|set|change|show|type|do|give|use|want|color|colour|paint|switch|move|let|add|be|try|keep|get|is|are|should be|needs? to be|answer|reply|talk|display)(?: to me)?"), &mut |_| true)
            || take(built!(IT, r"(?:'s)?(?: (?:color|colour|size|style))?(?: to)?|everything|the (?:text |font )?(?:color|colour|size|style|font)(?: of)?(?: to)?|(?:text|font) (?:color|colour|size)(?: to)?"), &mut |_| true)
            || take(built!(r"(?:and|with|but|then|in|a|an|the|also|to|of|a bit|please|just|now|some|so|for me|on (?:the|my) screen|letters)"), &mut |_| true);
        if rest.len() == before { return None }
    }
    out.named = said_off;
    let does = out.changes.contains(&Change::Off);
    (!out.changes.is_empty() && !(does && out.changes.len() > 1)).then_some(out)
}
fn hit(re: &Re, text: &str) -> bool {
    re.is_match(text).unwrap_or(false)
}
