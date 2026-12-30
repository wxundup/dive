//! What is finished in a sentence that is still being said. The rules in step_end() know it when the next instruction begins with a verb: "put Anna in the name field, then turn on ...".
//! People also say "Juniper Hall want two signs, one for the gate, oh and we're out of blue vinyl", and there a model has to tell where one thing ends.
//!
//! It gets the words cut into numbered pieces and answers with one number, so the answer is there about half a second later.
use crate::intent::{LEAD, TAKING_BACK, instructs, step_end};
use crate::pat::{repr, strip};
use crate::repair;
use dive_types::py;

pub const PROMPT: &str = r#"Somebody is talking to Dive, the assistant on their PC, and is not finished. Dive wants to begin with what is finished already. You get their words so far, cut into numbered pieces. The last piece is still being said.

Reply with one number and nothing else: the last piece of the last thing that is finished. Everything up to and with that piece must be things Dive can do now, exactly as they stand, whatever follows. 0 when nothing is finished yet.

A thing is one piece of work: an instruction, a wish, or a fact that has to be entered, changed or dealt with in the window ("Ollie has moved to three", "we're out of blue vinyl").

A thing is finished only once they have plainly begun the next one, which is about something else or is another step. It is not finished, so go back to the piece before it, when the next piece
- still belongs to it: how, where, which, how many, how much, when, for whom, a name, a price, a reason, another entry of the same list ("a lamp, a chair and two tables", "one for the gate and one for the car park")
- corrects or takes back something: "no", "wait", "I mean", "actually", "make that", "sorry"
- is only a filler or a new start whose sense is still open: "and", "and then", "oh and the", "so what I want is"
Background they give before they say what they want is no thing yet: it belongs to what comes after it. So does a condition: "if", "when", "once", "unless", "as soon as", "before you". It holds for every step that comes after it, "when it's full turn it off and then open the lid", so none of them is finished until they speak of something else.
A question to Dive is a thing too. Words to somebody else in the room are none, nor is anything before them unless it is finished by itself.

Examples:
1: take the blue vase off the list, / 2 (still being said): the lamp needs => 1
1: the shed is empty again, / 2: the big one, / 3 (still being said): order two more => 2
1: Nina has paid, / 2 (still being said): and we want the => 1
1: book the hall for Friday, / 2: from six, / 3 (still being said): and Omar can't => 2
1: we're eight on Friday, / 2: one of them is vegan, / 3 (still being said): so plan => 0
1: send it to Omar / 2 (still being said): and ask whether => 0
1: put Ana / 2 (still being said): and Omar at => 0
1: the printer jams again, / 2 (still being said): tell the => 0

When you are not sure, reply with the smaller number. A thing begun too early goes wrong, a thing begun a second later does not. But do not wait for more words when the next thing has plainly begun."#;

/// Seconds between two questions about the same sentence.
pub const APART: f64 = 0.45;
/// so many words of the next thing have to be there
const NEXT: usize = 2;
/// so many more words are worth another question
const MORE: usize = 3;
/// the longest list of pieces
const MOST: usize = 14;

fn bare(w: &str) -> String { w.to_lowercase().trim_matches(|c: char| ",.;:!?".contains(c)).to_string() }

/// Where the sentence could be cut, as numbers of words from the beginning. Only where more has been said since.
pub fn cuts<S: AsRef<str>>(words: &[S], start: usize, pause: usize) -> Vec<usize> {
    let words: Vec<&str> = words.iter().map(AsRef::as_ref).collect();
    let mut out: Vec<usize> = (start + 2..words.len()).filter(|&i| {
        if i != pause && words.len() - i < NEXT { return false } // where they paused, one word tells enough

        let (before, next) = (bare(words[i - 1]), bare(words[i]));
        let joins = |w: &str| LEAD.contains(&w) || ["oh", "plus"].contains(&w);
        !joins(&before) && !(["the", "a", "an", "my", "your", "our", "their", "his", "her", "to", "of", "is", "are"].contains(&before.as_str()) && !words[i - 1].ends_with([',', '.', ';', ':', '?', '!'])) && !TAKING_BACK.contains(&before.as_str()) && (words[i - 1].ends_with([',', '.', ';', ':', '?', '!']) || i == pause || joins(&next))
    }).collect();
    if out.len() >= MOST { out.drain(..out.len() + 1 - MOST); }
    out
}

/// Where the rules are certain that a step ends, or 0. A verb after a comma can belong to what came before, "Marie wants to know when we start, say ten" or "the picture Theo posted, save that",
/// so when a model listens too, the rules only cut after what is an instruction itself.
pub fn by_rules<S: AsRef<str>>(words: &[S], start: usize, pause: usize, listens: bool) -> usize {
    let end = step_end(words, start, pause);
    let text = |r: std::ops::Range<usize>| words[r].iter().map(AsRef::as_ref).collect::<Vec<_>>().join(" ");
    if !listens || end > 0 && instructs(&text(start..end)) { return end }
    // "I want it mirrored, and make it stop at ...". Without the "and", what follows is often still about the same thing
    let of = text(start..words.len());
    if !p!(r"(?i)^(?:(?:and|then|oh|also|so)[, ]+)*(?:(?:i|we)(?: want| need|'d like| would like| don't want)|(?:can|could) you)\b").is_match(&of) || repair::mend(&of).how != "none" { return 0 }
    cuts(words, start, pause).into_iter().rev().find(|&i| ["and", "then"].contains(&bare(words[i].as_ref()).as_str()) && words.len() - i > 2 && does(&text(i..words.len())) && !p!(r"(?i)\b(?:if|when|once|unless|until|before|after)\b").is_match(&text(start..i))).unwrap_or(0)
}
/// Begins with what is to be done. More words than in instructs(), which also decides about sentences nobody has listened to.
fn does(piece: &str) -> bool {
    let asked = p!(r"(?i)^(?:(?:and|then|oh|also|so|please|just|now|well|(?:can|could|would|will) you|you can|let's|i want you to|i need you to)[, ]+)+").find(piece).map_or(piece, |m| &piece[m.end()..]);
    instructs(piece) || instructs(asked) || p!(r"(?i)^(?:take|get|give|bring|stick|mark|keep|leave|let|stop|change|swap|loosen|tighten|cancel|book|pay|log|note|strike|knock|cut|fix|drop|clear|pick|hold|order|charge|split|merge|lower|raise|pull|push|shift|lose|kill|bin|chuck|pop|throw)\b").is_match(asked)
}

/// "thirty four point six kilos": what was measured or counted, never something of its own. "Three's got mites" is.
fn value(piece: &str) -> bool { p!(r"(?i)^\W*(?:\d|(?:one|two|three|four|five|six|seven|eight|nine|ten|eleven|twelve|\w+teen|twenty|thirty|forty|fifty|sixty|seventy|eighty|ninety|half|a hundred)\b(?:\W*$|[ ,.;:]))").is_match(piece) }

/// Where to cut after all, when the listener called everything up to `end` finished. It decides about the sense, but sometimes stops a piece short:
/// - "the picture the other way, | like in a mirror": that still belongs to it
/// - "Slate Queen never came home, | gone, | take them off the books": what happened and what to do about it are one thing
///
/// None: that is still being said, so wait for it.
pub fn whole<S: AsRef<str>>(words: &[S], start: usize, cuts: &[usize], end: usize) -> Option<usize> {
    let text = |r: std::ops::Range<usize>| words[r].iter().map(AsRef::as_ref).collect::<Vec<_>>().join(" ");
    let ends = cuts.iter().copied().chain([words.len()]).filter(|&c| c > end);
    let (mut end, mut from) = (end, end);
    let mut told = !cuts.iter().chain([&start]).any(|&c| c < end && does(&text(c..end)));
    for to in ends {
        let piece = text(from..to);
        let open = to == words.len();
        let belongs = p!(r"(?i)^(?:so|like|which|who|because|cause|since|so that|until|till|with|without|for|by|instead|as|just|but|nor|neither|no \w+)\b").is_match(&piece) || value(&piece);
        let answers = told && does(&piece);
        // "..., can you": what they want done about it is about to come
        let begins = told && open && p!(r"(?i)^(?:(?:and|then|oh|also|just|now|well)\W+)*(?:(?:so|please|can|could|would|will|let's)(?: you)?(?: please| just)?|i (?:want|need)(?: you(?: to)?)?)\W*$").is_match(&piece);
        // "put Ana, and Omar at table four": it has not said where yet
        let last = cuts.iter().copied().filter(|&c| c < end).max().unwrap_or(start).max(start);
        let lacks = end > last && p!(r"(?i)^(?:(?:and|then|oh|also|so|please|just|now|well|(?:can|could) you)\W+)*(?:put|set|move|place|pair|match|stick|drag|seat)(?:\W+[\w'-]+){1,4}\W*$").is_match(&text(last..end))
            && !p!(r"(?i)\b(?:in|on|to|into|onto|at|off|down|up|back|away|out|under|over|by|next|for|with|together|as|it|them|here|there)\b").is_match(&text(last..end));
        // "two coats, the red": one or two words may still be a part of it. "Write to Nora that they are here, and she can come any day": all of that goes into the message
        // the comma behind it may be too fresh for a cut: "eight frames of brood, calm, no queen"
        let first = piece.split(',').next().unwrap_or("");
        let bit = first.split_whitespace().count() <= 2 && (to - from <= 2 || first.len() < piece.len()) && !does(&piece);
        let message = p!(r"(?i)^\W*(?:(?:and|or|but)\W+)+(?:(?:could|would|can|will|should|do|does|is|are) (?:he|she|they|it|we|i)|he|she|they|it|we|i|you|that|if|whether|to|ask|tell)\b").is_match(&piece)
            && p!(r"(?i)\b(?:write|tell|ask|say|message|text|mail|email|remind|answer|reply|explain|let \w+ know)\b").is_match(&text(start..end));
        if belongs || answers || begins || lacks || bit || message {
            if open { return None }
            (end, told) = (to, told && !answers);
        } else { break }
        from = to;
    }
    Some(end)
}

/// The same once more words are there: they may belong to it, or put it right.
pub fn settled<S: AsRef<str>>(words: &[S], start: usize, pause: usize, end: usize) -> Option<usize> {
    if end <= start || words.len() < end || corrects(&words[end..]) { return None }
    whole(words, start, &cuts(words, start, pause), end)
}

/// Whether to ask now, given what was asked last as (cuts, number of words). The same place is asked about again when more has been said since: that may have made it clear.
pub fn news(last: &(Vec<usize>, usize), cuts: &[usize], words: usize) -> bool {
    last.0 != cuts || words >= last.1 + MORE
}

/// Whether it is worth asking: something may be finished, and they are not correcting themselves just now.
pub fn asks<S: AsRef<str>>(words: &[S], start: usize, cuts: &[usize]) -> bool {
    let Some(&last) = cuts.last() else { return false };
    let tail: Vec<String> = words[last..].iter().map(|w| bare(w.as_ref())).collect();
    // "and then" alone says nothing about what comes
    let says = tail.iter().filter(|w| !LEAD.contains(&w.as_str()) && !["oh", "plus", "um", "uh", "that", "the", "a"].contains(&w.as_str())).count();
    // what they corrected before the last cut is settled, they have gone on since
    last - start > 2 && says > 0 && !corrects(&words[last..])
}
/// Whether this puts right what was said before it, or may be about to: "no, make that eight", "I".
pub fn corrects<S: AsRef<str>>(tail: &[S]) -> bool {
    let text = tail.iter().map(AsRef::as_ref).collect::<Vec<_>>().join(" ");
    p!(r"(?i)^\W*(?:(?:and|or|but|oh|so|well|um|uh)\W+)*(?:(?:no|nope|nah|wait|actually|sorry|rather|instead|correction|not|scratch|hold on|hang on|never ?mind|make that|i mean|i meant|um|uh)\b|i\W*$)").is_match(&text) || repair::mend(&text).how != "none"
}

/// Whether they may be putting right what runs already, so that it should hold still. "Actually" and "I mean" say so anywhere. "Stop", "don't" and "no" do only where a thought begins:
/// "make it stop at ten" and "nobody is here, so I don't want it buzzing" are the next things of a list.
pub fn puts_right<S: AsRef<str>>(words: &[S], start: usize, pause: usize) -> bool {
    let text = |from: usize| words[from.min(words.len())..].iter().map(AsRef::as_ref).collect::<Vec<_>>().join(" ");
    p!(r"(?i)\b(?:nope|no,? wait|actually|instead(?! of)|i mean|i meant|sorry|scratch that|strike that|never ?mind|forget (?:it|that|what|i)|take (?:that|it) back|hold on|hang on|on second thought|oops)\b|\bno\W*$").is_match(&text(start)) ||
    (start..words.len()).filter(|&i| i == start || i == pause || words[i - 1].as_ref().ends_with([',', '.', ';', ':', '?', '!']))
        .any(|i| p!(r"(?i)^\W*(?:(?:and|but|or|oh|well|um|uh|please|just|okay|now)\W+)*(?:i )?(?:no|not|wait|stop|cancel|don't|do not)\b").is_match(&text(i)))
}

/// They paused, and an answer to the words until then is on its way already. Now they have paused again. Whether they are at the next thing by now: then that answer will be needed as it is.
pub fn goes_on(before: &str, now: &str) -> bool {
    let split = |t: &str| t.split_whitespace().map(bare).filter(|w| !w.is_empty()).collect::<Vec<_>>();
    let (before, now) = (split(before), split(now));
    if before.len() < 3 || now.len() < before.len() + 2 || now[..before.len()] != before[..] { return false }
    let next = &now[before.len()..];
    let text = next.join(" ");
    if repair::mend(&text).how != "none" || next.iter().any(|w| ["no", "nope", "wait", "sorry"].contains(&w.as_str())) { return false }
    if does(&text) { return true }
    // "they've been on the scales, thirty three"
    if value(&text) { return false }
    next.len() > 2 && !LEAD.contains(&next[0].as_str()) && !p!(r"^(?:to|at|in|on|of|off|from|into|until|till|through|by|about|after|before|between|under|over|for|with|without|like|which|who|whose|because|since|so|as|than|or|but|not|no|nope|wait|actually|sorry|i mean|instead|called|named|if|when|once|unless)\b").is_match(&text)
}

/// The question. doing: what Dive has from this sentence already.
pub fn question<S: AsRef<str>>(words: &[S], start: usize, cuts: &[usize], window: &str, doing: &str) -> String {
    let mut out = vec![];
    if !window.is_empty() { out.push(format!("Window in front: {}", repr(py::head(window, 80)))) }
    if !doing.is_empty() { out.push(format!("Dive has begun with this already, it needs no number: {}", repr(py::tail(doing, 200)))) }
    let mut from = start;
    for (n, to) in cuts.iter().copied().chain([words.len()]).enumerate() {
        let piece = words[from..to].iter().map(AsRef::as_ref).collect::<Vec<_>>().join(" ");
        out.push(format!("{}{}: {piece}", n + 1, if to == words.len() { " (still being said)" } else { "" }));
        from = to;
    }
    out.join("\n")
}

/// Where to cut, from the reply. None: nothing is finished.
pub fn finished(reply: &str, cuts: &[usize]) -> Option<usize> {
    let n: usize = p!(r"\d+").find(strip(reply))?.as_str().parse().ok()?;
    cuts.get(n.checked_sub(1)?).copied()
}

/// Whether these are still the words that were asked about. They are heard again and again while somebody talks, and a comma may come or go.
pub fn holds<A: AsRef<str>, B: AsRef<str>>(now: &[A], then: &[B], end: usize) -> bool {
    now.len() >= end && then.len() >= end && now[..end].iter().zip(&then[..end]).all(|(a, b)| bare(a.as_ref()) == bare(b.as_ref()))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn split(t: &str) -> Vec<String> { t.split_whitespace().map(String::from).collect() }

    #[test]
    fn it_is_only_cut_where_something_may_end() {
        let w = split("Juniper Hall want two signs, one for the gate and we're out of blue vinyl");
        let c = cuts(&w, 0, 0);
        assert_eq!(c, [5, 9]);
        assert!(asks(&w, 0, &c));
        assert_eq!(question(&w, 0, &c, "", ""), "1: Juniper Hall want two signs,\n2: one for the gate\n3 (still being said): and we're out of blue vinyl");
        assert_eq!((finished("2", &c), finished("0", &c), finished("3", &c), finished("none", &c)), (Some(9), None, None, None));
    }
    #[test]
    fn nothing_is_asked_while_they_correct_themselves_or_have_only_said_and_then() {
        for t in ["put Rex down for two and then", "put Rex down for two, no wait, for three", "put Rex down for two, no", "put Rex down for two, wait what"] { let w = split(t); assert!(!asks(&w, 0, &cuts(&w, 0, 0)), "{t}") }
        // once they have gone on, it is settled
        let w = split("loosen it off to about seven, no, make that eight, and I want the picture mirrored");
        assert!(asks(&w, 0, &cuts(&w, 0, 0)));
    }
    #[test]
    fn the_rules_leave_to_the_listener_what_is_no_instruction() {
        for (t, end) in [("Marie wants to know when we start, say ten", 0), ("the picture Theo posted, save that one", 0), ("put Anna in the name field, then turn on the light", 6)] {
            assert_eq!(by_rules(&split(t), 0, 0, true), end, "{t}");
        }
        let w = split("I want the picture facing the other way, like you'd see it in a mirror, and make it stop");
        assert_eq!(by_rules(&w, 0, 0, true), 15);
        assert!(news(&(vec![4], 8), &[4], 11) && !news(&(vec![4], 8), &[4], 10) && news(&(vec![4], 8), &[4, 9], 9));
    }
    #[test]
    fn only_a_correction_holds_up_what_runs() {
        for t in ["no", "no the other one", "the red one, no", "the red one, actually", "don't save it", "I don't want that", "and don't send it", "stop", "I mean the blue one", "blue one no wait the red one", "use the other one instead"] { assert!(puts_right(&split(t), 0, 0), "{t}") }
        for t in ["nobody's going to be here when it finishes, so I don't want it buzzing", "and make it stop at row ten", "so stop those", "there's no milk left", "the cloth should be blue instead of pink", "tell them it can wait"] { assert!(!puts_right(&split(t), 0, 0), "{t}") }
    }
    #[test]
    fn an_answer_is_kept_when_they_go_on_with_the_next_thing() {
        for (now, kept) in [("take Slate Queen off the books, Harbour Jack is fit again", true), ("take Slate Queen off the books, and mark Jack as fit", true), ("take Slate Queen off the books for this season", false),
            ("take Slate Queen off the books, no, wait, Harbour Jack", false), ("take Slate Queen off the books and the other one", false), ("take Slate Queen off the shelf, Harbour Jack is fit", false), ("take Slate Queen off the books", false),
            ("take Slate Queen off the books, thirty three, no sorry", false), ("take Slate Queen off the books, twelve of them all", false), ("take Slate Queen off the books, Harbour Jack, no, Copper Duke is fit", false)] {
            assert_eq!(goes_on("take Slate Queen off the books", now), kept, "{now}");
        }
    }
    #[test]
    fn what_belongs_together_stays_together() {
        let at = |t: &str, piece: usize| { let w = split(t); let c = cuts(&w, 0, 0); whole(&w, 0, &c, c[piece - 1]).map(|e| w[..e].join(" ")) };
        assert_eq!(at("I want the picture facing the other way, like you'd see it", 1), None);
        assert_eq!(at("I want the picture facing the other way, like in a mirror, it should stop", 1).as_deref(), Some("I want the picture facing the other way, like in a mirror,"));
        assert_eq!(at("Slate Queen never made it home, she's gone, take them", 1), None);
        assert_eq!(at("Slate Queen never made it home, she's gone, take them off the books, Harbour Jack is", 1).as_deref(), Some("Slate Queen never made it home, she's gone, take them off the books,"));
        assert_eq!(at("the Dunmores are sick of getting texts from us about jabs, can you stop those", 1), None);
        assert_eq!(at("the Dunmores are sick of getting texts from us about jabs, can you stop those, and book Rex in for Monday", 1).as_deref(), Some("the Dunmores are sick of getting texts from us about jabs, can you stop those,"));
        for open in ["can you", "so please", "I want you to"] { assert_eq!(at(&format!("the Dunmores are sick of getting texts from us about jabs, {open}"), 1), None, "{open}") }
        assert_eq!(at("Duke's just been on the scales, thirty three", 1), None);
        assert_eq!(at("Duke's just been on the scales, thirty four point six kilos, put that on their record, Mrs Porter is here", 1).as_deref(), Some("Duke's just been on the scales, thirty four point six kilos, put that on their record,"));
        assert_eq!(at("mark them as fit again, and put Copper Duke, and Miss Ashby together", 2), None);
        assert_eq!(at("put Copper Duke, and Miss Ashby together in box four, Harbour Jack is", 1).as_deref(), Some("put Copper Duke, and Miss Ashby together in box four,"));
        assert_eq!(at("the Kittiwake needs antifouling, two coats, the red", 2), None);
        assert_eq!(at("the Kittiwake needs antifouling, two coats, the red, and someone's parked a trailer", 2).as_deref(), Some("the Kittiwake needs antifouling, two coats, the red,"));
        assert_eq!(at("write to Nora that the parts are here, and she can come any day", 1), None);
        assert_eq!(at("answer Dana, thirty days is fine with us, and could they send", 2), None);
        assert_eq!(at("write to Nora that the parts are here, and book the van in", 1).as_deref(), Some("write to Nora that the parts are here,"));
        for more in ["calm, no", "calm, no queen seen", "calm, no queen seen, but there"] { assert_eq!(at(&format!("hive one, eight frames of brood, {more}"), 2), None, "{more}") }
        assert_eq!(at("close the old window, but leave the tab with the map, Mrs Porter is here", 1).as_deref(), Some("close the old window, but leave the tab with the map,"));
        assert_eq!(settled(&split("I want it mirrored, no wait the other"), 0, 0, 4), None);
        // two things that have nothing to do with each other
        assert_eq!(at("Mrs Porter's just walked in, the Dunmores are sick of texts, so stop", 1).as_deref(), Some("Mrs Porter's just walked in,"));
        assert_eq!(at("open the vent right up, make it", 1).as_deref(), Some("open the vent right up,"));
    }
    #[test]
    fn a_comma_that_comes_or_goes_changes_nothing() {
        assert!(holds(&split("Two signs for the gate and more"), &split("two signs, for the gate"), 5));
        assert!(!holds(&split("ten signs for the gate"), &split("two signs, for the gate"), 5));
    }
}
