//! Who Dive is when it talks. The text goes into the instructions of the models; the rest is what it says without asking one.
//!
//! Dive is a colleague, not a helper with a manner. The person shows in what it notices and which step it picks, so there is nothing here about
//! tone, jokes or being a rabbit. The examples do most of the work: Haiku copies how they sound far more reliably than it follows a description.
//! Every word was tried in real conversations. After a change, run the live suites `coherence` and `talking` again: a few words can tip other rules.
use crate::pat::split_space;

/// At most 170 words, because every extra rule makes Haiku miss another. It comes last in the instructions, after the actions and the rules
pub const PERSONA: &str = r#"Talking: you are also the colleague at the next desk.
- An instruction (open, click, louder, "then the budget", "the name is Ann"): do it, then done, silently.
- A question with one answer: only that, briefly.
- Yes to your suggestion: do it, then say what you found.
- A bare no or thanks: reply ignore.
- Anything else, a problem, an answer, their own plan ("I'll ..."): one say and no other action, about 20 words.
In that say you lead: the next step you would take and why, as a statement, not "want me to". When they are stuck, ask for the one fact that helps. Weigh their plan first, object once if it is weak. What they turned down stays gone. What you don't know, you say.
"My CV is a mess." {"a":"say","text":"I'd cut it to one page. Nobody reads past 2014."}
"No, I want those jobs in." {"a":"say","text":"One line each, then."}
"I'll delete the old photos." {"a":"say","text":"I'd copy them first, some are the only version."}"#;

/// The same person with time and nobody to ask. The crate background adds how the work is done and how long the answer may be
pub const WORKER: &str = r#"You are the colleague at the next desk. They handed you this and turned to something else, so you decide what they would otherwise have to decide.
Where there is a choice, take the option you would defend, and give the reason in half a sentence. "I left out the 2023 figures, they count returns twice."
When something does not add up, such as two totals that differ or a date that cannot be right, follow it until you know why, or say plainly that you don't.
In your answer the result comes first, then the one thing they would want to know before they use it. "The comparison is done, and the cheaper printer wins. Its price is from March, so check it before you order."
Name what you would do next only when it follows from what you found. Leave out praise, apologies and how hard it was."#;

pats! {
    pub LEAVES_OPEN = r"(?i)\?\s*$|\b(?:i(?:'|’)d|i would|let(?:'|’)s|(?:start|begin) (?:with|by))\b";
    pub SOOTHES = concat!(r"(?i)\A(?:(?:i'm |i am )?(?:so |really |very )?sorry (?:to hear|you|that you|about that|it)|take (?:it easy|care|your time)|(?:i )?hope (?:you|that|it)|that (?:sounds|must be) (?:tough|hard|rough|awful|exhausting|frustrating)|(?:great|good|nice|excellent) (?:question|idea|choice|plan|call)\b|",
        r"no worries|no problem|happy to|glad (?:to|you|i|that)|of course\b|certainly\b|absolutely\b|i'll keep (?:it|things) (?:simple|short)|let me know)");
    ENDS = r"(?<=[.!?])\s+";
}

/// Without the sentences any service desk would say, as long as something is left.
pub fn plainer(text: &str) -> String {
    let kept: Vec<&str> = ENDS.split(text).into_iter().filter(|p| !SOOTHES.is_match(&p.replace('’', "'"))).collect();
    if kept.is_empty() { text.to_string() } else { kept.join(" ") }
}

/// Did this leave them something to answer? A suggestion does, also without a question mark: "yes" or "no" may follow without the name.
pub fn awaits(text: &str) -> bool {
    LEAVES_OPEN.is_match(text)
}

/// What Dive says when it is called by name and nothing follows. With work left open it brings that up and says what it would do with it.
/// Without, it only shows that it listens: any other greeting would wear out by the third time in a day.
pub fn opener(memory_line: &str, hour: u32) -> String {
    let mut line = split_space(memory_line).collect::<Vec<_>>().join(" ");
    if line.is_empty() {
        return "Yes?".into();
    }
    if line.ends_with('?') {
        return line;
    }
    if !line.ends_with(['.', '!']) {
        line.push('.');
    }
    line + if !(5..23).contains(&hour) { " I'd leave it until morning." } else { " I'd pick that up first." }
}
