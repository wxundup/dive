//! What a request already allows. "Finish this form" is the yes to its Submit button, so nobody is asked about it again.
//! Only the user's own words count here, never what a page or a file says. Money, rights, accounts and what is gone for good always need a yes of their own.
pats! {
    /// They want to see it first, or not have it happen at all
    pub(crate) HOLDS_BACK = concat!(r"(?i)\b(?:(?:write|make|prepare|create|only|just|as|save|leave)\b[^.?!]{0,24}\bdrafts?|draft (?:a|an|the|it|me|up|my|some)|ask me|check with me|show me (?:it |them )?(?:first|before)|wait for me|before (?:you|i) (?:submit|send|post|save|delete|press|click|hand|turn)\w*|let me (?:check|see|look|review|read|approve|know before)|",
        r"i(?:'|’)?(?:ll| will| want to) (?:submit|send|post|check|review|look|approve|do) (?:it|that|them|this|the)|(?:don(?:'|’)?t|do not|never|without|not)(?: \w+){0,2} (?:submit|send|post|publish|sav|delet|remov|press|click|buy|chang|touch|hand|turn|finish)\w*|only (?:look|read|check|fill)|just (?:look|read|check|fill))\b");
    /// Filling something in is not yet handing it in
    pub(crate) ONLY_FILLS = r"(?i)\bfill\b";
    pub(crate) HANDS_IN = r"(?i)\b(?:submit|complete|finish|do|send|save|hand|turn|apply|register|sign (?:me )?up|book|create|add|solve|answer|until|till)\b";
    pub(crate) MONEY = r"(?i)\b(?:pay|payments?|buy|purchase|check ?out|(?:place|submit|confirm|complete|review) (?:your |my |the )?order|order now|donat\w+|bid|subscri\w+|upgrade|free trial|trial|transfer|withdraw|deposit|book|reserve|rent|tip|bezahlen|kaufen|bestellen)\b|[$€£]\s?\d";
    pub(crate) MONEY_PLACE = r"(?i)\b(?:check ?out|payments?|billing|shopping (?:cart|bag|basket)|your (?:cart|basket|bag|order)|bank(?:ing)?|paypal|wallet|invoice|purchase)\b";
    /// Rights, accounts and what cannot be taken back
    pub(crate) LASTING = concat!(r"(?i)\b(?:permanent\w*|forever|for good|format|erase|factory|deactivat\w+|(?:delete|close|remove) (?:my |your |this )?account|recycle bin|authori[sz]e|grant|allow|unblock|block|sign (?:in|out|up)|log (?:in|out)|password|(?:un)?install|update|restart|shut ?down|firewall|run|execute|deploy|enable|disable|",
        r"unsubscribe|call|quit|exit)\b");
    /// What moves a task along. Nothing of the kinds below may stand beside it
    pub(crate) ORDINARY = concat!(r"(?i)^\W*(?:(?:and|now|&) )?(?:submit|turn in|hand in|mark as (?:done|complete)|check|continue|next|proceed|go|ok|okay|yes|confirm|finish(?:ed)?|done|complete|start|begin|resume|stop|end|close|save|apply|try again|retry|got it|back|skip|play|new game|new round|weiter|fertig|continuer|continuar|continua|suivant|siguiente|terminer)",
        r"(?:\W+(?:it|and|the|to|my|your|this|for|answers?|quiz|test|response|form|assignment|work|exercise|lesson|practice|practicing|question|page|step|section|changes|draft|as|on|with|again|now|continue|close|finish|next|review|all|done|new|game|level|round)\b)*\W*$");
    /// Boxes that agree to something
    pub(crate) CONSENT = r"(?i)\b(?:agree|accept|terms|consent|subscribe|newsletter|marketing|share|allow|auto.?renew\w*|my card|payment)\b";
    /// What it does to other people or to their things (what the button says), and the words that ask for it
    pub(crate) SENDS = r"(?i)\b(?:send|(?<!post )(?<!post a )(?<!post your )reply|forward|respond)\b";
    pub(crate) ASKS_SENDS = r"(?i)\b(?:send|reply|respond|forward)\b|(?:^|\b(?:and|then|to|please|also)\s+|,\s*)(?:text|message|dm|e-?mail)\s+(?!from\b|about\b|for\b)\w";
    pub(crate) POSTS = r"(?i)\b(?:post|publish|tweet|comment|upload|attach)\b";
    pub(crate) ASKS_POSTS = r"(?i)\b(?:post|reply|publish|tweet|comment|upload|attach)\b";
    pub(crate) SHARES = r"(?i)\b(?:share|invite)\b";
    pub(crate) REMOVES = r"(?i)\b(?:delete|remove|discard|trash|clear|empty|reset|cancel)\b";
    pub(crate) ASKS_REMOVES = r"(?i)\b(?:delete|remove|discard|trash|clear|empty|reset|cancel|get rid)\b";
    pub(crate) MOVES = r"(?i)\b(?:move|rename|archive|replace|overwrite|merge)\b";
    pub(crate) ASKS_MOVES = r"(?i)\b(?:move|rename|archive|replace|overwrite|merge|organi[sz]e|sort|tidy|clean)\b";
    pub(crate) JOINS = r"(?i)\b(?:like|follow|vote|join|leave|accept|agree)\b";
    /// The kinds above that reach others or remove something, in any form: "Deletes the entry"
    pub(crate) HEAVY = r"(?i)\b(?:delet|remov|eras|discard|trash|clear|empt|reset|cancel|wip|send|sent|shar|invit|post(?:s|ed|ing)?\b|publish|tweet|upload|forward|buy|purchas|pay|charg|spend|cost|order(?:s|ed|ing)?\b|replac|overwrit)\w*";
    /// What the buttons above are called, and small words that say nothing about what it is done to
    pub(crate) DOES = r"^(?:send|reply|respond|forward|post|publish|tweet|comment|upload|attach|share|invite|delete|remove|discard|trash|clear|empty|reset|cancel|move|rename|archive|replace|overwrite|merge|like|follow|vote|join|leave|accept|agree|a|an|the|it|thi|that|to|and|now|ye|ok|me|message|email|mail|item|selected)$";
    /// The browser says whose title this is: the page's, so words such as "Properties" in it mean nothing
    pub(crate) BROWSER = r"(?i)[-—]\s*(?:google chrome|chromium|thorium|mozilla firefox|(?:microsoft\W{0,3})?edge|brave|opera\w*|vivaldi|arc|zen browser|librewolf|waterfox)\s*$";
    pub(crate) BROWSER_SETTINGS = r"(?i)^\W*(?:settings|extensions|passwords?|preferences|einstellungen)\b|\b(?:account|security|privacy) settings\b";
}
/// More words than this are an answer or a headline that can be clicked, not the name of what a button does.
const A_NAME: usize = 6;

/// Whether the task under way is itself the yes to pressing this. `words`: all the user said for it. `label`: what the button says. `place`: the title of its window.
pub fn press(words: &str, label: &str, place: &str) -> bool {
    if HOLDS_BACK.is_match(words) || MONEY_PLACE.is_match(place) { return false }
    let label = label.trim();
    if label.is_empty() { return false }
    if label.split_whitespace().count() > A_NAME { return !MONEY.is_match(label) }
    if MONEY.is_match(label) || LASTING.is_match(label) { return false }
    if ORDINARY.is_match(label) && page(place).is_none() && !names_only(words, place) && heavy(place) { return false } // "OK" in a window called "Delete file"
    if ORDINARY.is_match(label) { return !ONLY_FILLS.is_match(words) || HANDS_IN.is_match(words) }
    let kinds = [(&SENDS, &ASKS_SENDS), (&POSTS, &ASKS_POSTS), (&SHARES, &SHARES), (&REMOVES, &ASKS_REMOVES), (&MOVES, &ASKS_MOVES), (&JOINS, &JOINS)];
    let mut any = false;
    kinds.iter().filter(|k| k.0.is_match(label)).all(|k| {
        any = true;
        k.1.is_match(words)
    }) && any && names_only(words, label)
}
/// Whether the button speaks of nothing they did not speak of: "delete the old attempts" is no yes to "Delete course".
fn names_only(words: &str, label: &str) -> bool {
    let split = |s: &str| s.to_lowercase().split(|c: char| !c.is_alphanumeric()).map(|w| w.trim_end_matches('s').to_string()).filter(|w| !w.is_empty()).collect::<Vec<_>>();
    let theirs = split(words);
    split(label).iter().all(|w| theirs.contains(w) || DOES.is_match(w))
}
/// Whether this speaks of money, of rights and accounts, of other people, or of something that will be gone. An "OK" to that is not just the next step.
pub fn heavy(text: &str) -> bool {
    MONEY.is_match(text) || LASTING.is_match(text) || HEAVY.is_match(text)
}
/// Whether this speaks of money.
pub fn costs(text: &str) -> bool {
    MONEY.is_match(text)
}
/// Whether they want to see it before it happens, or not have it happen.
pub fn holds_back(words: &str) -> bool {
    HOLDS_BACK.is_match(words)
}
/// Whether they asked to hand something over to others: send, post, upload, attach.
pub fn gives(words: &str) -> bool {
    ASKS_POSTS.is_match(words) || ASKS_SENDS.is_match(words)
}
/// The same for only moving a task along, without what reaches other people or removes something.
pub fn moves_along(words: &str, label: &str, place: &str) -> bool {
    ORDINARY.is_match(label.trim()) && press(words, label, place)
}
/// The same for a box, a choice from a list or text in a field.
pub fn sets(words: &str, label: &str, place: &str) -> bool {
    !HOLDS_BACK.is_match(words) && !MONEY_PLACE.is_match(place) && (label.split_whitespace().count() > A_NAME && !dive_types::re!(r"(?i)^\W*(?:i|yes)\b").is_match(label).unwrap_or(true) || !CONSENT.is_match(label))
}
/// Whether the title is that of a page in a browser. None: another program. Some(true): the settings of the browser or of an account.
pub fn page(title: &str) -> Option<bool> {
    BROWSER.is_match(title).then(|| BROWSER_SETTINGS.is_match(title))
}

#[cfg(test)]
mod tests {
    use super::*;
    const PAGE: &str = "Practice | Identify the main idea - Thorium";

    #[test]
    fn the_task_is_the_yes() {
        for (words, label) in [("complete these two exercises for me", "Submit"), ("do the quiz", "Submit answer"), ("finish my form", "Save and continue"), ("fill in the form and submit it", "Submit"), ("keep going until it says 100", "Next"), ("play it", "New game"),
            ("reply to Dana that friday works", "Send"), ("text Mira that I'm late", "Send message"), ("delete the old drafts folder", "Delete"), ("delete the old attempts", "Delete old attempts"), ("remove the attempt from May", "Delete attempts"), ("clean up my inbox", "Archive"), ("post this on the forum", "Post reply"), ("do the quiz", "The team should delete the old rule and start over"),
            ("do the exercise, don't stop until it's done", "Submit"), ("do the exercise", "Yes")]
        {
            assert!(press(words, label, PAGE), "{words} / {label}");
        }
    }
    #[test]
    fn what_was_not_asked_for_is_asked_about() {
        for (words, label) in [("fill in the form", "Submit"), ("do the quiz but don't submit it", "Submit"), ("finish it and let me check before", "Submit"), ("write a draft reply to Dana", "Send"), ("summarize the emails from Bob", "Send"), ("summarize my inbox", "Delete"), ("do the quiz", "Share"),
            ("order more paper", "Place order"), ("buy the cheapest one", "Buy now"), ("do the form", "Pay $12.00"), ("delete everything in there", "Delete permanently"), ("finish the setup", "Install"), ("do the quiz", "Sign in"), ("do the quiz", "Allow"), ("mach das", "Löschen"), ("do the quiz", ""),
            ("reply to Dana", "Send and delete"), ("delete the old attempts", "Delete course"), ("clean up my inbox", "Delete"), ("send Dana the list", "Send invoice"), ("clear the cart notes", "Reset progress")]
        {
            assert!(!press(words, label, PAGE), "{words} / {label}");
        }
        assert!(!press("finish it", "Continue", "Checkout - Thorium") && !press("finish it", "Confirm", "PayPal: payment - Mozilla Firefox"));
    }
    #[test]
    fn an_ok_to_something_heavy_is_no_next_step() {
        assert!(press("finish it", "OK", "Installer notes") && !press("finish it", "OK", "Delete file") && !press("finish it", "Yes", "Confirm removal"));
        assert!(press("delete the file", "OK", "Delete file"));
        for t in ["Deletes the entry", "This sends it to 40 people", "Removes all rows", "Charges the card", "Overwrites the old file"] { assert!(heavy(t), "{t}") }
        for t in ["Submits the answer", "Hands in this question", "Moves on to the next one", "Completes the quiz"] { assert!(!heavy(t), "{t}") }
    }
    #[test]
    fn live_work_only_moves_along() {
        assert!(moves_along("complete the exercise", "Submit", PAGE));
        assert!(!moves_along("send it to Dana", "Send", PAGE) && !moves_along("delete the file", "Delete", PAGE));
    }
    #[test]
    fn boxes_and_titles() {
        assert!(sets("do the quiz", "Blue whales", PAGE) && sets("do the quiz", "People should share what they know with the whole class", PAGE));
        assert!(!sets("fill it in", "I agree to the terms", PAGE) && !sets("fill it in", "I agree to the terms and to get your newsletter", PAGE) && !sets("draft it", "Blue", PAGE));
        assert_eq!((page("Properties of equality | 8th grade - Thorium"), page("Settings - Google Chrome"), page("Services")), (Some(false), Some(true), None));
    }
}
