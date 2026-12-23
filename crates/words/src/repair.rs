//! People change their mind while they talk: "open Google, actually never mind, open Spotify". This finds what still counts, on this PC and without a model.
//!
//! Only what is certain is cut away. Where the words alone do not tell, the whole sentence stays and the model gets a note, see note().
//! Words that belong to a message or a title are left alone: "text Mira never mind about Friday".
use std::sync::LazyLock;

use dive_types::py;
use fancy_regex::Captures;

use crate::intent::{ASKS, COMMAND, STEP};
use crate::pat::{split_space, strip, strip_of};

#[derive(Debug, Clone, PartialEq)]
pub struct Mended {
    /// what still counts
    pub text: String,
    /// what they took back
    pub dropped: String,
    /// none, all, last (a part went) or fix (a detail was corrected, the model works out which)
    pub how: &'static str,
}
fn mended(text: impl Into<String>, dropped: impl Into<String>, how: &'static str) -> Mended {
    Mended { text: text.into(), dropped: dropped.into(), how }
}

const GAP: &str = r"[\s,.;:!?…-]+";
const REST: &str = r"(?=$|[,.;:!?…-]|\s)";
const LAST: &str = r"(?:(?:that|the|this) )?(?:very )?last (?:one|part|bit|thing|step|sentence|request|command|word)s?";
const IT: &str = r"(?:that|this|it|those|them|all that|all of (?:that|it|this)|everything|(?:that|the|this) whole thing)";
const SAID: &str = r"(?:what|everything|that|the thing|all)?\s?(?:that )?i (?:just |even |ever )?(?:said anything|said|asked|told you|mentioned)(?: (?:that|this|it|anything|before|earlier|just now|so far))?";
/// The whole request goes: said about everything so far
static WHOLE: LazyLock<String> = LazyLock::new(|| {
    format!(
        concat!(
            r"never ?mind(?: {it}(?! (?:one|\w+ing)\b))?|forget (?:about )?(?:{said}|{it})|(?:let me |let's |i'll |i want to )?(?:start (?:over|again)|try (?:that )?again)|i(?:'ve| have)? changed my mind|(?<!\bto )(?:just kidding|hold off(?: on (?:that|it))?|(?:i'd|i would) rather (?:not|you didn't))(?=\W*$)|(?:please )?(?:don't|do not|dont) (?:do (?:{it}|anything)|bother)|disregard (?:{said}|{it})",
            r"|ignore (?:{said})|scratch (?:{said}|all (?:of )?that|everything|(?:that|the|this) whole thing)"
        ),
        it = IT,
        said = SAID
    )
});
// What was just said goes: how much of it, the words around it tell
const JUST: &str = r"(?:(?:please )?disregard(?=\W*$))|(?:scratch|scrap|strike|cancel|ignore|delete what i said|undo what i said)(?: (?:that|this|it))|(?:i |i'll )?take (?:that|it) back";
static ONLY_LAST: LazyLock<String> = LazyLock::new(|| format!(r"(?:scratch|strike|cancel|ignore|forget(?: about)?|never ?mind|skip|drop|leave out|disregard|not|without|except(?: for)?|remove) {LAST}"));
const TURNS: &str = r"no|nope|nah|wait|actually|hold on|hang on|hold up|or|oh|oops|whoops|my bad|my mistake|sorry|well|uh|um|you know what|okay|ok|but|and|so|just|please|eh|er|erm|ah|on second thoughts?|hmm";
const ENDS: &str = r"(?:no|wait|actually|oh|nah|hold on|hang on)(?:[\s,.;:!?…-]+(?:no|wait|stop|actually|hold on|hang on|nah|oh|uh|um|sorry|please|nope))+|(?:(?:uh|um)[\s,]+)?(?:no|nope|nah)[\s,]+leave it|(?:(?:actually|no|nah|wait|oh|stop|hang on|hold on|you know what)[\s,]+)+(?:please )?(?:don't|do not|dont)(?: do (?:it|that|this)| \w+ anything(?: yet| at all| after all)?)?|on second thoughts?|oops|whoops|my bad|my mistake";
const FIXES: &str = r"(?:or |and )?(?:i mean|i meant)(?: to say)?|or (?:rather|actually|no|wait)|rather|actually|no|nope|nah|sorry|wait|hold on|hang on|make that|correction|not that|scratch";

pats! {
    pub CUE = {
        let (whole, last) = (&*WHOLE, &*ONLY_LAST);
        format!(r"(?i)(?:(?<=^)|(?<=[\s,.;:!?…-]))(?:(?P<lead>(?:(?:{TURNS}){GAP})*)(?:(?P<last>{last})|(?P<whole>{whole})|(?P<just>{JUST}))|(?P<turn>{ENDS})|(?P<before>(?:(?:{TURNS}){GAP})*?)(?:(?P<soft>{FIXES}))){REST}")
    };
    pub TAIL = format!(r"(?i)^(?:{GAP}(?:{TURNS}|instead|thanks|thank you|dive|{}|{JUST}|{ENDS}|not that|don't|do not|cancel|stop))*[\s,.;:!?…-]*$", *WHOLE);
    /// "never mind, I'll do it myself"
    pub REMARK = r"(?i)^\W*(?:leave (?:it|that)(?: (?:as it is|alone|there))?|(?:it|that)'s (?:fine|okay|ok|nothing|all right)|don't worry(?: about it)?|i(?:'ll| will| can|'ve|'m)? (?:just )?(?:do|did|got|have|found|fixed|done|doing) (?:it|that)(?: (?:myself|already|now))?|don't \w+ (?:it|that|them))\W*$";
    pub BACK = format!(r"(?i)^\W*(?:(?:{TURNS}|hey|dive){GAP})*(?:{}|{}|{JUST}|{ENDS}|(?:(?:no|actually|wait){GAP})+(?:not {IT}|cancel|stop {IT})|not that)", *ONLY_LAST, *WHOLE);
    /// says sorry, takes nothing back
    pub MERE = r"(?i)^\W*(?:oops|whoops|my bad|my mistake|on second thoughts?|sorry|oh|\W)+$";
    // "that" can also begin the next words: "cancel that order", "forget it ever happened", "never mind the gap"
    pub GOES_ON = r"(?i)^\s+(?!and\b|but\b|then\b|so\b|just\b|please\b|instead\b|actually\b|let's\b|let\b|i\b|can\b|could\b|no\b|wait\b|sorry\b|thanks\b)\w+";
    pub ABOUT = r"(?i)^\s+(?:about|the|what|if|how|when|my|your|his|her)\b";
    pub TEXT = {
        let who = r"(?:to )?(?:(?:my|the|our) )?[\w'-]+(?: (?:group )?(?:chat|team|channel))?(?: and [\w'-]+)?";
        format!(concat!(r"(?is)^(?:(?:please|now|okay|ok|and|then|can you|could you|will you|just|also){gap})*(?:",
            r"(?:text|message|tell|email|dm|whatsapp|ask|answer|remind) {who}|(?:reply|respond|write|text|send|say)(?: (?:back )?to {who})|send {who} (?:a|the|another) (?:message|text|email|note|mail|dm)",
            r"|(?:write|type|say|reply|post|comment|tweet|sing|search|google|look up|find|play|put on|translate|spell|call it|name it|rename it to|title it|send|add|note down|put)(?: down| in| for| the words?)?)",
            r"(?P<link>\s+(?:that|saying|which says|and say|to say|with|this))?(?P<said>.*)$"), gap = GAP, who = who)
    };
    /// "type the words forget it": all of it is theirs to dictate
    pub QUOTED = r"(?is)^\W*(?:dictate\b|.*\bthe (?:following )?(?:sentence|words?|phrase|line)s?\s+\w)";
    pub DIRECT = r"(?i)^\W*(?:(?:please|now|and|then|can you|could you)\W+)*(?:type|write|say|post|put|add|comment)\b";
    pub NAMING = r"(?i)\b(?:called|named|titled|says?|saying|for|of|about|quote|type|write|play|spell|word|words|phrase|song|songs|track|album|movie|film|book|show|band|lyrics|title|text|message|tell)$";
    pub POINTS_BACK = r"(?i)\b(?:(?<!time is )it|(?:that|this)(?=\W*$|\s+(?:one|to|in|on|into|instead|with)\b)|them|those|the other|the same|both|another one|the \w+ one)\b";
    pub NEW = r"(?i)^(?:(?:and|but|so|then|just|instead|please|now|okay|ok|let's|can you|could you|i want you to|i want to|i'd like you to|go ahead and|you can|dive|hey dive)[\s,]+)*";
    /// surely a new request, straight after "cancel that"
    CLEAR = r"(?i)\A(?:open|close|play|go|scroll|search|set|type|write)\b(?=.*\w)";
    pub SPLIT = format!(r"(?i)(?:\s*[,.;]\s*(?:and\s+then|and|then|after that)?|\s+(?:and\s+then|and|then|after that))\s*,?\s+(?={})", *STEP);
    STEPS = format!(r"(?i)\A(?:{})", *STEP);
    pub NAMED = format!(concat!(r"(?i)\A(?P<lead>(?:(?:{turns}){gap})*)(?P<how>(?:never ?mind|forget(?: about)?|scratch|strike|skip|drop|cancel|ignore|leave out|not|leave|keep) (?:the |that |my )?(?P<what>[\w']+(?: [\w']+){{0,3}}?)(?: (?P<unit>part|bit|half|step|one|alone))?",
        r"|(?:don't|do not|dont) (?P<verb>\w+) (?P<thing>[\w' ]+))\W*$"), turns = TURNS, gap = GAP);
    AND = r"(?i)\s*[,.;…]*\s+(?:and\s+then|and|then)\s+|\s*[,.;…]+\s+";
    DOUBT = r"(?i)\b(?:no|nah|wait|actually|hold on|hang on|oh|uh|um|hmm|sorry|second thoughts?|you know what|oops)\b";
    TURNED = format!(r"(?i)\A\W*(?:(?:{TURNS}|hey|dive)\W*)*\z");
    PUNCT = r"[\s,.;:!?…-]+";
}

const SMALL: [&str; 11] = ["the", "that", "a", "an", "my", "it", "one", "this", "them", "about", "of"];
const LOOSE: &str = " ,.;:!?…-";

fn asks_for(words: &str) -> bool {
    STEPS.is_match(words) || COMMAND.is_match(words) || ASKS.is_match(words) || p!(r"(?i)\A(?:what|who|how|where|when|why)(?:'s| )").is_match(words)
}

/// [(from, to)] of the separate requests in it.
fn steps(text: &str) -> Vec<(usize, usize)> {
    let (mut out, mut from) = (vec![], 0);
    for c in SPLIT.find_iter(text) {
        out.push((from, c.start()));
        from = c.end();
    }
    out.push((from, text.len()));
    out
}

fn tidy(text: &str) -> &str {
    strip_of(strip_of(text, " ,;:-…").trim_end_matches('.'), " ,")
}

fn join<S: AsRef<str>>(parts: &[S]) -> String {
    parts.iter().map(|p| tidy(p.as_ref())).filter(|p| !p.is_empty()).collect::<Vec<_>>().join(", ")
}

fn verb(words: &str) -> String {
    STEPS.find(words).map_or(String::new(), |m| m.as_str().to_lowercase())
}

fn group<'t>(c: &Captures<'t, str>, name: &str) -> &'t str {
    c.name(name).map_or("", |m| m.as_str())
}

/// sub("", count=1) of a pattern that begins with ^
fn after_new(text: &str) -> &str {
    NEW.find(text).map_or(text, |m| &text[m.end()..])
}

/// Do these words belong to what they dictate, search or play? Some(true), Some(false), or None when they may.
fn is_text(before: &str, cue: &Captures<str>, after: &str, stopped: bool) -> Option<bool> {
    let begin = steps(before).last().map_or(0, |s| s.0);
    let part = &before[begin..];
    let lead = match group(cue, "lead") {
        "" => group(cue, "before"),
        l => l,
    };
    let lead = p!(r"\b(?:please|and|so|just)\b|\W").replace(&lead.to_lowercase(), "").into_owned();
    let m = TEXT.captures(part);
    let (turn, just, soft) = (group(cue, "turn"), group(cue, "just"), group(cue, "soft"));
    let mut plain = lead.is_empty() && just.is_empty() && group(cue, "last").is_empty();
    if !turn.is_empty() && strip(turn).contains(' ') {
        plain = false;
    }
    if QUOTED.is_match(part) || NAMING.is_match(before.trim_end_matches(crate::pat::space)) && !stopped && lead.is_empty() {
        return Some(true);
    }
    let Some(m) = m else { return Some(false) };
    let said = strip_of(group(&m, "said"), " ,.;:").to_lowercase();
    if ["", "to", "that", "i"].contains(&said.as_str()) {
        let begun = !said.is_empty() || !group(&m, "link").is_empty() || plain || !turn.is_empty() || DIRECT.is_match(part);
        return Some(!stopped && begun || plain && !after.is_empty() && !(stopped && !soft.is_empty()));
    }
    if ABOUT.is_match(after) {
        return Some(true);
    }
    if stopped || !plain {
        return Some(false);
    }
    None
}

/// What still counts of one spoken sentence, once everything they took back is gone.
pub fn mend(text: &str) -> Mended {
    let whole = text;
    let (mut text, mut dropped, mut how, mut at) = (text.to_string(), Vec::<String>::new(), "none", 0);
    match named_part(&text) {
        Some(None) => how = "fix",
        Some(Some((kept, gone))) => {
            if kept.is_empty() {
                return mended("", gone, "all");
            }
            (text, how) = (kept, "last");
            dropped.push(gone);
        }
        None => {}
    }
    while let Some(m) = CUE.captures_at(&text, at) {
        let (start, end) = m.get(0).map_or((0, 0), |g| (g.start(), g.end()));
        let (before, after) = (&text[..start], &text[end..]);
        let stopped = p!(r"[,.;:!?…-]\s*$").is_match(before);
        let kind = ["last", "whole", "just", "turn", "soft"].into_iter().find(|k| !group(&m, k).is_empty()).unwrap_or("soft");
        let soft = group(&m, "soft").to_lowercase();
        let cut_in = p!(r"\A\s*[,.;:!?…-]").is_match(after); // a pause after it too
        at = end;
        let lead = match group(&m, "lead") {
            "" => group(&m, "before"),
            l => l,
        };
        let lead = p!(r"\W+").replace(&lead.to_lowercase(), " ").into_owned();
        let lead: Vec<&str> = split_space(&lead).collect();
        if tidy(before).is_empty() || TURNED.is_match(before) {
            if takes_back(&text) {
                let gone = join(&dropped);
                return mended("", if gone.is_empty() { tidy(whole).to_string() } else { gone }, "all");
            }
            continue; // it begins with this, so it is about something before this sentence
        }
        if (kind == "whole" || kind == "just") && GOES_ON.is_match(after) {
            let next = after_new(strip(after));
            let clearly = if p!(r"(?i)\A(?:cancel|ignore)").is_match(group(&m, "just")) { CLEAR.is_match(next) } else { asks_for(next) };
            if !clearly {
                if ABOUT.is_match(after) {
                    // "never mind the volume": which part is that?
                    if kind == "whole" && is_text(before, &m, after, stopped) != Some(true) {
                        how = "fix";
                    }
                    continue;
                }
                let struck = p!(r"(?i)\A(?:scratch|strike)").is_match(group(&m, "just"));
                if kind == "just" && !(struck && (stopped || p!(r"(?i)\A\s+(?:at|to|in|on|for|make)\b").is_match(after))) || p!(r"(?i)\A\s+(?:off|from)\b").is_match(after) {
                    continue; // "cancel that order", "scratch that off the list"
                }
            }
        }
        let ours = is_text(before, &m, after, stopped);
        if ours == Some(true) || kind == "soft" && !soft_fix(&soft, &lead, before, after, stopped, cut_in) {
            continue;
        }
        if ours.is_none() {
            how = "fix";
            continue;
        }
        let rest = after_new(strip_of(after, LOOSE));
        let parts = steps(before);
        let last = parts.len() - 1;
        let last_part = &before[parts[last].0..];
        if kind == "last" {
            dropped.push(tidy(last_part).to_string());
            let kept = if last > 0 { &before[..parts[last - 1].1] } else { "" };
            let new = join(&[kept, rest]);
            at = tidy(kept).len();
            how = "last";
            if new.is_empty() {
                return mended("", join(&dropped), "all");
            }
            text = new;
            continue;
        }
        let ending = TAIL.is_match(after) || kind != "soft" && parts.len() == 1 && REMARK.is_match(after);
        if ending {
            if kind == "soft" && !(soft == "not that" || soft == "scratch" || !lead.is_empty() && (soft == "no" || soft == "nope")) {
                continue;
            }
            dropped.push(before.to_string());
            return mended("", join(&dropped), "all");
        }
        if rest.is_empty() {
            continue;
        }
        let head = match CUE.find(after) {
            Some(n) if !tidy(&after[..n.start()]).is_empty() => &after[..n.start()],
            _ => after,
        };
        let new = after_new(strip_of(head, LOOSE));
        let verb_new = verb(new);
        let same = !verb_new.is_empty() && verb_new == verb(last_part);
        let back = p!(r"(?i)\A(?:make (?:it|that|this)|leave|keep)\b").is_match(new)
            || POINTS_BACK.is_match(new) && (same || kind == "soft" && lead.is_empty() || p!(r"(?i)\A(?:make|set|turn|change|use|try|call)\b").is_match(new)); // "make it five" needs what came before. "Rename it" gets a note
        let mut fresh = asks_for(new) && !back && !(["wait", "hold on", "hang on"].contains(&soft.as_str()) && lead.is_empty());
        if p!(r"(?i)start (?:over|again)|try").is_match(group(&m, "whole")) && asks_for(new) {
            fresh = true;
        }
        let everything = kind == "whole" || p!(r"(?i)\A\W*just\b").is_match(after) || group(&m, "turn").to_lowercase().contains("second thought");
        if fresh && (everything || parts.len() == 1) && (kind != "soft" || soft != "actually" || !lead.is_empty() || verb(new) == verb(last_part) || verb(before).is_empty()) {
            dropped.push(tidy(before).to_string());
            (text, how, at) = (rest.to_string(), "last", 0);
        } else if fresh && same && last > 0 {
            dropped.push(tidy(last_part).to_string());
            let kept = tidy(&before[..parts[last - 1].1]);
            (at, how) = (kept.len(), "last");
            text = join(&[kept, rest]);
        } else {
            how = "fix";
        }
    }
    if how == "none" {
        return mended(whole, "", "none");
    }
    let kept = if dropped.is_empty() { text } else { tidy(&text).to_string() };
    mended(kept, join(&dropped), how)
}

/// "Turn it down and pause the music, never mind the music": Some(Some((what stays, what went))) when they name exactly the last part,
/// Some(None) when they name an earlier one, None when this is something else.
fn named_part(text: &str) -> Option<Option<(String, String)>> {
    for i in PUNCT.find_iter(text).map(|m| m.end()) {
        let before = &text[..i];
        let Some(m) = NAMED.captures(&text[i..]) else { continue };
        let how = group(&m, "how");
        if !(DOUBT.is_match(group(&m, "lead")) || p!(r"[,.;…-]\s*$").is_match(before) && p!(r"(?i)\A(?:never|forget|scratch|strike)").is_match(how)) || QUOTED.is_match(before) {
            continue;
        }
        if !p!(r"\w").is_match(before) || TEXT.is_match(before) && p!(r"(?i)\A(?:not|keep|leave)").is_match(how) {
            continue;
        }
        let (mut cuts, mut from) = (vec![], 0);
        for a in AND.find_iter(before) {
            cuts.push((from, a.start()));
            from = a.end();
        }
        cuts.push((from, before.len()));
        cuts.retain(|&(a, b)| p!(r"\w").is_match(&p!(r"(?i)\b(?:and|then|um|uh|hmm)\b").replace(before.get(a..b).unwrap_or(""), "")));
        let four = |s: &str| -> Vec<String> { p!(r"\w+").find_iter(s).map(|w| py::head(w.as_str(), 4).to_lowercase()).collect() };
        let thing = match group(&m, "what") {
            "" => group(&m, "thing"),
            w => w,
        };
        let what: Vec<String> = p!(r"\w+").find_iter(thing).filter(|w| !SMALL.contains(&w.as_str().to_lowercase().as_str())).map(|w| py::head(w.as_str(), 4).to_lowercase()).collect();
        let said: Vec<Vec<String>> = cuts.iter().map(|&(a, b)| four(before.get(a..b).unwrap_or(""))).collect();
        let all = |s: &Vec<String>| what.iter().all(|w| s.contains(w));
        let ordinal = if !group(&m, "what").is_empty() && !group(&m, "unit").is_empty() && what.len() == 1 {
            match what[0].as_str() {
                "firs" => Some(0),
                "seco" => Some(1),
                "thir" => Some(2),
                "last" => Some(cuts.len() as isize - 1),
                _ => None,
            }
        } else {
            None
        };
        let hits: Vec<isize> = if let Some(k) = ordinal {
            vec![k]
        } else if !group(&m, "verb").is_empty() {
            let v = py::head(group(&m, "verb"), 4).to_lowercase();
            said.iter().enumerate().filter(|(_, s)| s.first() == Some(&v) && all(s)).map(|(k, _)| k as isize).collect()
        } else {
            said.iter().enumerate().filter(|(_, s)| !what.is_empty() && all(s)).map(|(k, _)| k as isize).collect()
        };
        let n = cuts.len() as isize;
        if hits == [n - 1] && n > 0 {
            let kept = if cuts.len() > 1 { tidy(&before[..cuts[cuts.len() - 2].1]) } else { "" };
            return Some(Some((kept.to_string(), tidy(&before[cuts[cuts.len() - 1].0..]).to_string())));
        }
        if hits.len() == 1 && hits[0] < n - 1 {
            return Some(None);
        }
    }
    None
}

/// Small words that are often only words: "wait", "no", "actually", "sorry". Do they correct something here?
fn soft_fix(word: &str, lead: &[&str], before: &str, after: &str, stopped: bool, cut_in: bool) -> bool {
    let trimmed = p!(r"\W+$").replace(before, "");
    let last = split_space(&trimmed).next_back().unwrap_or("").to_lowercase();
    let last = last.as_str();
    let follow = p!(r"\A\W*(\w+(?:'\w+)?)").captures(after).map_or(String::new(), |m| m[1].to_lowercase());
    let follow = follow.as_str();
    let some = !follow.is_empty();
    let is = |list: &[&str], w: &str| list.contains(&w);
    if ["i mean", "i meant", "to say"].iter().any(|e| word.ends_with(e)) {
        return some && !is(&["it", "that", "to", "well", "business", "by", "when", "is", "really", "seriously"], follow) && !is(&["what", "that", "do", "did", "does", "know", "if", "think", "how", "when", "say", "says"], last);
    }
    if word.starts_with("or ") || word == "make that" {
        return some;
    }
    if word == "rather" {
        return stopped && some && !is(&["than", "not"], follow);
    }
    if word == "actually" {
        return some && (stopped || !lead.is_empty() || !is(&["is", "are", "was", "were", "do", "does", "did", "i", "you", "it", "he", "she", "they", "we", "that", "to", "the", "a", "an", "and", "can", "could", "would", "will", "what", "not", "who", "which", "of", "has", "have"], last));
    }
    let doubt = lead.iter().any(|w| !is(&["and", "but", "so", "just", "please", "or", "okay", "ok"], w));
    let near = p!(r"(?i)\b(?:to|in|at|for|on|as|by|from|with|is) (?:\w+ )?\w+$").is_match(before.trim_end_matches(crate::pat::space)); // "in Bergen no Trondheim"
    if (word == "no" || word == "nope") && !stopped && lead.is_empty() && !is(&BEFORE_NO, last) && (near && !is(&["no", "the", "a"], last) || follow == "the") {
        let capital = strip(after).chars().next().is_some_and(char::is_uppercase);
        return some && !(follow.ends_with('s') && follow != "tuesdays" && !capital) && !is(&["more", "one", "matter", "longer", "less", "need", "idea", "problem"], follow);
    }
    if word == "sorry" && !stopped && some {
        return !is(&["so", "very", "really", "am", "i'm", "im", "be", "feel", "say", "was", "are", "saying"], last)
            && !is(&["for", "about", "to", "that", "i", "i'm", "but", "we", "if", "my", "it", "it's", "you", "and"], follow);
    }
    if is(&["no", "nope", "nah"], word) {
        return (stopped || doubt)
            && (cut_in || strip(after).is_empty() || doubt || is(&["not", "the", "make", "use", "it", "its", "it's", "that", "my", "i", "don't"], follow) || is(&STEP_WORDS, follow))
            && !is(&["say", "says", "press", "click", "answer", "yes"], last);
    }
    if is(&["wait", "hold on", "hang on", "sorry", "correction", "scratch"], word) {
        return stopped && cut_in && some;
    }
    stopped && (!some || cut_in || is(&["one", "the"], follow)) // not that
}

const BEFORE_NO: [&str; 28] = ["with", "and", "are", "is", "has", "have", "say", "says", "there", "got", "or", "to", "be", "see", "get", "of", "in", "for", "at", "the", "a", "means", "answer", "click", "press", "type", "write", "reply"];
pub const STEP_WORDS: [&str; 13] = ["open", "close", "play", "go", "click", "write", "type", "search", "put", "set", "send", "find", "show"];

/// Is the whole sentence only there to call off what was just done or said? "Actually never mind", "wait no don't do that".
pub fn takes_back(text: &str) -> bool {
    BACK.find(text).is_some_and(|m| TAIL.is_match(&text[m.end()..]) && !MERE.is_match(text))
}

/// A sentence said right after a request, "no wait, open Spotify" after "open Google": what is left of both together. None when it takes nothing back.
pub fn follows(before: &str, text: &str) -> Option<Mended> {
    let text = strip(text);
    if tidy(before).is_empty() || CUE.find(text).is_none_or(|m| m.start() != 0) {
        return None;
    }
    let together = mend(&format!("{}, {text}", tidy(before)));
    (together.how != "none").then_some(together)
}

/// For the model: when the rules cannot tell what a correction replaces, when "it" stands for something in the part that went, or when such words are only text.
pub fn note(m: &Mended) -> String {
    if m.how == "none" {
        let mut at = 0;
        while let Some(c) = CUE.captures_at(&m.text, at) {
            let Some(g) = c.get(0) else { break };
            at = g.end();
            let before = &m.text[..g.start()];
            if !strip(before).is_empty() && ["whole", "just", "turn"].iter().any(|k| !group(&c, k).is_empty()) && is_text(before, &c, &m.text[g.end()..], false) == Some(true) {
                return "Words such as “never mind” or “scratch that” are part of the text they dictate, search or play here. Use them as they were said.".into();
            }
        }
    }
    if m.how == "fix" {
        "They changed their mind while saying this. Later words win: a correction such as “no wait”, “I mean” or “scratch that” replaces the part before it that it fits, and the rest of the request stays. Do only what they want in the end. If those words are part of a text they dictate, they stay in the text.".into()
    } else if m.how == "last" && POINTS_BACK.is_match(&m.text) {
        format!("Just before, they said {} and took it back. Do not do that. It only tells what their words now point to.", crate::pat::repr(&m.dropped))
    } else {
        String::new()
    }
}
