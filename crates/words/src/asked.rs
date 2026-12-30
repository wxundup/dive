//! What a request already allows. "Finish this form" is the yes to its Submit button, so nobody is asked about it again.
//! Only the user's own words count here, never what a page or a file says. Money, rights, accounts and what is gone for good always need a yes of their own.
pats! {
    /// They want to see it first, or not have it happen at all
    pub(crate) HOLDS_BACK = concat!(r"(?i)\b(?:(?:write|make|prepare|create|only|just|as|save|leave)\b[^.?!]{0,24}\bdrafts?|draft (?:a|an|the|it|me|up|my|some)|ask me|check with me|show me (?:it |them )?(?:first|before)|wait for me|before (?:you|i) (?:submit|send|post|save|delete|press|click|hand|turn)\w*|let me (?:check|see|look|review|read|approve|know before)|",
        r"i(?:'|’)?(?:ll| will| want to) (?:submit|send|post|check|review|look|approve|do) (?:it|that|them|this|the)|(?:don(?:'|’)?t|do not|never|without|not)(?: \w+){0,2} (?:submit|send|post|publish|sav|delet|remov|press|click|buy|chang|touch|hand|turn|finish)\w*(?! (?:a (?:second|third|new)|another|(?:it |them |this |that )?(?:twice|again)|more than|any (?:more|others?)|anything else|two)\b)|only (?:look|read|check|fill)|just (?:look|read|check|fill))\b");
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
    /// A button that makes or begins what they spoke of: "Start export", "Save invoice"
    pub(crate) BEGINS = r"(?i)^\W*(?:start|begin|resume|continue|finish|complete|save|apply|create|add|generate|make|open|set|mark|log|record|schedule|confirm|close|stop)\b";
    /// A button or link that only leads somewhere: "New order", "Edit contact", "Order history"
    pub(crate) LEADS = r"(?i)^\W*(?:new|view|see|show|open|go to|browse|edit|details?|more|track|my|your|all|past|recent|manage|back|previous|compare|find|search|filter|sort|add (?:line|item|row|another|more|field|section|product|step|new)|(?:re-?order|(?:order|buy it) again)\W*$|(?:order|payment|purchase|billing|transfer)s?(?:\W+(?:history|list|details?|status|overview))?\W*$)\b";
    /// "3 replies"
    pub(crate) COUNTS = r"(?i)^\W*\d+ (?:new |unread |more )?(?:repl(?:y|ies)|comments?|messages?|posts?|votes?|likes?|shares?)\W*$";
    /// "Save event": puts down what was filled in, whatever that is called
    pub(crate) PUTS_DOWN = r"(?i)^\W*(?:save|apply|done|create|add)\b(?!.*\b(?:accounts?|profile|subscription|users?|members?|admins?|keys?|tokens?|links?)\b)";
    /// "only these two" takes the others out
    pub(crate) ONLY_THESE = r"(?i)\b(?:only|instead|just|swap|change|replace|switch|rather than|no longer|without)\b";
    /// The same thing over and over, until something is so
    pub(crate) GOES_ON = r"(?i)\b(?:keep|until|till?|every (?:time|few|so|once)|whenever|as long as|on top of|each|all of)\b";
    /// Boxes that agree to something
    pub(crate) CONSENT = r"(?i)\b(?:agree|accept|terms|consent|subscribe|newsletter|marketing|share|allow|auto.?renew\w*|my card|payment)\b";
    /// A name that begins with an order is what a button does, however long it is: "Delete all messages in every folder"
    pub(crate) COMMANDS = concat!(r"(?i)^\W*(?:(?:yes|ok(?:ay)?|now|please|click(?: here)? to|tap(?: here)? to|press to|i (?:want|agree) to)\W+)*(?:send|reply|respond|forward|post|publish|tweet|share|invite|upload|submit|delete|remove|discard|trash|clear|empty|reset|cancel|erase|wipe|purge|move|archive|replace|overwrite|merge|transfer|pay|buy|order|",
        r"(?:un)?subscribe|(?:un)?install|authori[sz]e|grant|allow|(?:un)?block|deactivate|accept|agree|approve|disable|enable|export)\b");
    /// "all", "every", "for good"
    pub(crate) SWEEPING = r"(?i)\b(?:all|every(?:one|thing|body)?|entire|whole|permanent\w*|forever|for good|irrevers\w+)\b";
    /// In a quiz a whole sentence is an answer, also one that begins with an order
    pub(crate) ANSWERS = r"(?i)\b(?:quiz\w*|exercises?|tests?|questions?|homework|practi[cs]e|lessons?|assignments?|worksheets?|exams?|surveys?|puzzles?|answers?|ixl|kahoot|duolingo|khan)\b";
    /// What it does to other people or to their things (what the button says), and the words that ask for it
    pub(crate) SENDS = r"(?i)\b(?:send|(?<!post )(?<!post a )(?<!post your )reply|forward|respond)\b";
    pub(crate) ASKS_SENDS = r"(?i)(?:^|[.?!,;]\s*|\b(?:and|then|please)\s+)offer (?:to|him|her|them)\b|\b(?:send|reply|respond|forward)\b|(?:^|\b(?:and|then|to|please|also)\s+|,\s*)(?:text|message|dm|e-?mail)\s+(?!from\b|about\b|for\b)\w|\b(?:tell|ask|ping|answer|notify|remind|inform|warn|thank|invite|write(?: to)?|get back to|reach out to)\s+(?!me\b|us\b|it\b|down\b|a\b|an\b|the (?:question|quiz|test|form|survey|email|mail|reply|message|text|doc|report|note|caption|copy|post)|this\b|that\b|if\b|whether\b|what|how\b|when\b|up\b|in\b|out\b|about\b|some\b|all\b|every|each\b|\d)\w|\blet\s+(?!me\b|us\b|it\b)\w+(?: \w+)? know\b|\bsay\b[^.?!]{1,60}\bto\s+(?!the\b|a\b)\w|\b(?:chase|nudge)\b|\b(?:get|give|hand|pass(?: on)?)\s+(?-i:[A-Z])\w+\s+(?:the|this|that|those|these|my|our|a|an)\b";
    pub(crate) POSTS = r"(?i)\b(?:post|publish|tweet|comment|upload|attach)\b";
    pub(crate) ASKS_POSTS = r"(?i)\b(?:post|reply|publish|tweet|comment|upload|attach)\b";
    pub(crate) SHARES = r"(?i)\b(?:share|invite)\b";
    pub(crate) REMOVES = r"(?i)\b(?:delete|remove|discard|trash|clear|empty|reset|cancel)\b";
    pub(crate) ASKS_REMOVES = r"(?i)\b(?:delete|remove|discard|trash|clear|empty|reset|cancel|get rid|cut|take out|drop|lose|strip|chop|lop|snip|trim|shave|bin|kill)\b|\bget (?:it|that|this|them|those|these)(?: \w+){0,2} out of\b|\bout of my inbox\b";
    pub(crate) MOVES = r"(?i)\b(?:move|rename|archive|replace|overwrite|merge)\b";
    pub(crate) ASKS_MOVES = r"(?i)\b(?:move|rename|archive|replace|overwrite|merge|organi[sz]e|sort|tidy|clean)\b|\bout of my inbox\b";
    pub(crate) JOINS = r"(?i)\b(?:like|follow|vote|join|leave|accept|agree)\b";
    /// The kinds above that reach others or remove something, in any form: "Deletes the entry"
    pub(crate) HEAVY = r"(?i)\b(?:delet|remov|eras|discard|trash|clear|empt|reset|cancel|wip|send|sent|shar|invit|post(?:s|ed|ing)?\b|publish|tweet|upload|forward|buy|purchas|pay|charg|spend|cost|order(?:s|ed|ing)?\b|replac|overwrit)\w*";
    /// What the buttons above are called, and small words that say nothing about what it is done to
    pub(crate) DOES = r"^(?:send|reply|respond|forward|post|publish|tweet|comment|upload|attach|share|invite|delete|remove|discard|trash|clear|empty|reset|cancel|move|rename|archive|replace|overwrite|merge|like|follow|vote|join|leave|accept|agree|a|an|the|it|thi|that|to|and|now|ye|ok|me|message|email|mail|item|selected|reminder|ripple|clip|row|line|layer|entry|all)$";
    /// The browser says whose title this is: the page's, so words such as "Properties" in it mean nothing
    pub(crate) BROWSER = r"(?i)[-—]\s*(?:google chrome|chromium|thorium|mozilla firefox|(?:microsoft\W{0,3})?edge|brave|opera\w*|vivaldi|arc|zen browser|librewolf|waterfox)\s*$";
    pub(crate) BROWSER_SETTINGS = r"(?i)^\W*(?:settings|extensions|passwords?|preferences|einstellungen)\b|\b(?:account|security|privacy) settings\b";
}
/// More words than this are an answer or a headline that can be clicked, not the name of what a button does.
const A_NAME: usize = 6;

/// Whether the task under way is itself the yes to pressing this. `words`: all the user said for it. `label`: what the button says. `place`: the title of its window.
pub fn press(words: &str, label: &str, place: &str) -> bool {
    let label = label.trim();
    if label.is_empty() || MONEY_PLACE.is_match(place) && !leads(label) && (!mail(place) || ORDINARY.is_match(label)) { return false }
    if leads(label) || opens_a_draft(label, place) { return true }
    if HOLDS_BACK.is_match(words) { return false }
    // "fill it in and submit it" is the yes to "Submit order" too, away from any till
    if dive_types::re!(r"(?i)^submit(?: (?:the |my |your )?(?:order|request|form|application|entry))?$").is_match(label).unwrap_or(false) && dive_types::re!(r"(?i)\bsubmit\b").is_match(words).unwrap_or(false) { return true }
    if label.split_whitespace().count() > A_NAME {
        if MONEY.is_match(label) && !entry(label) { return false }
        if !commands(label) || ANSWERS.is_match(words) || entry(label) && !sweeping(label) { return true }
    }
    if dive_types::re!(r"(?i)^(?:un)?subscribe (?:(?:to|from) )?(?:the |our )?newsletter$").is_match(label).unwrap_or(false) && dive_types::re!(r"(?i)\bnewsletter\b").is_match(words).unwrap_or(false) { return true }
    if MONEY.is_match(label) || LASTING.is_match(label) { return false }
    if ORDINARY.is_match(label) && page(place).is_none() && !names_only(words, place) && heavy(place) { return false } // "OK" in a window called "Delete file"
    if ORDINARY.is_match(label) { return !ONLY_FILLS.is_match(words) || HANDS_IN.is_match(words) }
    let kinds = [(&SENDS, &ASKS_SENDS), (&POSTS, &ASKS_POSTS), (&SHARES, &SHARES), (&REMOVES, &ASKS_REMOVES), (&MOVES, &ASKS_MOVES), (&JOINS, &JOINS)];
    let mut any = false;
    if PUTS_DOWN.is_match(label) && !kinds.iter().any(|k| k.0.is_match(label)) { return !ONLY_FILLS.is_match(words) || HANDS_IN.is_match(words) }
    if dive_types::re!(r"(?i)^\W*remove\b").is_match(label).unwrap_or(false) && ONLY_THESE.is_match(words) { return true }
    if BEGINS.is_match(label) && !heavy(label) && !kinds.iter().any(|k| k.0.is_match(label)) && names_only(words, &BEGINS.replace(label, "")) { return !ONLY_FILLS.is_match(words) || HANDS_IN.is_match(words) }
    kinds.iter().filter(|k| k.0.is_match(label)).all(|k| {
        any = true;
        k.1.is_match(words)
    }) && any && names_only(words, label)
}
/// Whether this is an entry of a list, such as a chat with its time and the start of the last message: "Samira Wed 08:40 Pick one and I will book".
fn entry(label: &str) -> bool {
    let all: Vec<&str> = label.split_whitespace().collect();
    let when = |w: &&str| dive_types::re!(r"(?i)^(?:\d{1,2}[:.]\d{2}|yesterday|today|(?:mon|tue|wed|thu|fri|sat|sun)(?:[a-z]*day)?)[,.]?$").is_match(w).unwrap_or(false);
    let calls = dive_types::re!(r"^\W*(?:Buy|Pay|Order|Book|Bid|Reserve|Subscribe|Donate|Upgrade|Rent|Check ?out)\b(?! club)|\b(?:Buy|Pay|Order|Book|Bid|Reserve|Subscribe|Donate|Upgrade|Rent|Check ?out)\b[^.?!]{0,14}$|\b[A-Z]{3,}\W*$");
    let first = all.iter().take(8).position(&when);
    all.len() >= 10 && !calls.is_match(label).unwrap_or(true) && (first.is_some_and(|i| i > 0 && all.len() - i > 7 && !MONEY.is_match(&all[..i].join(" "))) || all[all.len() - 2..].iter().any(when))
}
/// Whether the button speaks of nothing they did not speak of: "delete the old attempts" is no yes to "Delete course".
fn names_only(words: &str, label: &str) -> bool {
    let split = |s: &str| s.to_lowercase().split(|c: char| !c.is_alphanumeric()).map(|w| w.trim_end_matches('s').to_string()).filter(|w| !w.is_empty()).collect::<Vec<_>>();
    let theirs = split(words);
    let label = dive_types::re!(r"\s*\([^)]*\)\s*$").replace(label, "").into_owned(); // the key for it: "Delete (Del)"
    split(&label).iter().all(|w| theirs.contains(w) || DOES.is_match(w))
}
/// Whether a name is an order, so that it says what a button does and is not the text of an answer or of something in a list.
pub fn commands(label: &str) -> bool {
    COMMANDS.is_match(label)
}
/// Whether it takes in everything there is, or for good.
pub fn sweeping(label: &str) -> bool {
    SWEEPING.is_match(label)
}
/// Whether this speaks of money, of rights and accounts, of other people, or of something that will be gone. An "OK" to that is not just the next step.
pub fn heavy(text: &str) -> bool {
    MONEY.is_match(text) || LASTING.is_match(text) || HEAVY.is_match(text)
}
/// Whether a button or link only leads to a place or an empty form, going by what it says.
pub fn leads(label: &str) -> bool {
    // what is shown is put back, nothing is lost. An entry of a calendar: "Board call 15:00"
    if dive_types::re!(r"(?i)^\W*(?:reset|clear|remove) (?:all )?(?:the )?(?:filters?|search|selection|sort(?:ing)?|zoom|view)\W*$|^\W*remove (?:this |the |empty )?line(?: item)?(?: \d+)?\W*$|^move (?:tool )?\(v\)$|^move tool$").is_match(label).unwrap_or(false) { return true } // the last is the arrow of a drawing program
    if label.split_whitespace().count() <= A_NAME && dive_types::re!(r"(?i)^\W*(?!(?:re)?(?:book|serve|schedule|send)\b|confirm|cancel|delete|remove|send|buy|pay|order|accept|decline|join|call\b|sign|submit|invite|bid|request|apply|start|share|post)[a-z].*\s\d{1,2}:\d{2}(?:\s*[ap]m)?$").is_match(label).unwrap_or(false) && !MONEY.is_match(label) { return true }
    COUNTS.is_match(label) || dive_types::re!(r"(?i)^\W*(?:inbox|archive|drafts?|sent|spam|junk|starred|snoozed|all mail)\W+\d+\W*$").is_match(label).unwrap_or(false) || LEADS.is_match(label) && label.split_whitespace().count() <= A_NAME && !LASTING.is_match(label) && ![&SENDS, &POSTS, &REMOVES].iter().any(|k| k.is_match(label)) && !dive_types::re!(r"(?i)\b(?:pay|buy|check ?out|donate|now)\b").is_match(label).unwrap_or(true)
}
/// "Reply" and "Forward" in a mail program only open a draft. Send comes after it.
fn opens_a_draft(label: &str, place: &str) -> bool {
    dive_types::re!(r"(?i)^\W*(?:reply(?: all| to all)?|forward)\W*$").is_match(label).unwrap_or(false) && mail(place)
}
/// Whether this is a mail program. Its title has the subject of the open mail, so "Invoice 2291" there is no place to pay.
fn mail(place: &str) -> bool {
    dive_types::re!(r"(?i)\b(?:mail|gmail|inbox|outlook|posteo|proton)\b").is_match(place).unwrap_or(false)
}
/// Whether a button does nothing that anybody asks about: nothing with money, rights, other people or what is gone for good.
pub fn harmless(label: &str) -> bool {
    dive_types::re!(r"(?i)^\W*close(?: (?:this|the))?(?: (?:dialog|window|panel|menu|message|tab|popup))?\W*$").is_match(label).unwrap_or(false) ||
    !MONEY.is_match(label) && !LASTING.is_match(label) && ![&SENDS, &POSTS, &SHARES, &REMOVES, &MOVES, &JOINS].iter().any(|k| k.is_match(label)) && !dive_types::re!(r"(?i)\b(?:accounts?|password|subscription|members?|admins?|keys?|tokens?|terms|place|confirm|yes|ok(?:ay)?|authenticate|verify|connect|link|import|sync|close|quit|log|sign)\b").is_match(label).unwrap_or(true)
}
/// Whether a box with this name agrees to something.
pub fn consents(label: &str) -> bool {
    CONSENT.is_match(label)
}
/// Whether they asked for something to be done again and again.
pub fn goes_on(words: &str) -> bool {
    GOES_ON.is_match(words)
}
/// What no order covers, because it says less than what would happen: money that leaves them, what is gone for good, and who gets into what.
pub fn always_asks(text: &str) -> bool {
    dive_types::re!(concat!(r"(?i)\b(?:permanent\w*|irrevers\w+|for good|forever|(?:can(?:'|’)?t|cannot|can not) be undone|empt(?:y|ies) (?:the |your )?(?:recycle bin|trash|bin)|factory reset|format(?:s|ting)? (?:the |this )?(?:drive|disk|usb)|passwords?|firewall|authori[sz]\w*|(?:delete|close|deactivate|remove)s? (?:my |your |the |this )?account|",
        r"(?:buy|purchas|donat|withdraw|subscrib)(?:e?s|es?|ing)?(?! from\b)|checkout|check out|pay(?:s|ing)?(?: now)?(?= [£$€\d])|^pay\b|pay now|pays (?!attention)|place[sd]? (?:\S+ ){0,6}?orders?|order now|sells?|transfers? (?:[£$€]|\d|money)|charges? (?:the|your|my) card)\b|\bcharges? (?=[£$€])")).is_match(text).unwrap_or(true)
}
/// Whether their words order something to be handed to others or taken away, so that such a step is to be expected.
pub fn orders(words: &str) -> bool {
    gives(words) || SHARES.is_match(words) || ASKS_REMOVES.is_match(words) || ASKS_MOVES.is_match(words)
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
    let bills = |s: &str| dive_types::re!(r"(?i)\b(?:bill|invoices?)\b").is_match(s).unwrap_or(false);
    // writing an invoice costs them nothing, and "I'll look first" is about what comes after it
    if bills(words) && bills(place) && !dive_types::re!(r"(?i)\b(?:check ?out|payments?|billing|cart|basket|bag|bank\w*|paypal|wallet|purchase)\b").is_match(place).unwrap_or(true) && !CONSENT.is_match(label) && !MONEY.is_match(label) && !dive_types::re!(r"(?i)\b(?:cards?|iban|bic|cv[cv]|accounts?|sort code|expir\w+)\b").is_match(label).unwrap_or(true) { return true }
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
            ("do the exercise, don't stop until it's done", "Submit"), ("do the exercise", "Yes"), ("do the quiz", "Send the letter to every person who lives on the street"), ("delete the old messages in every folder", "Delete the old messages in every folder now"),
            ("tell Sam I am in", "Send"), ("let Dana know I am late", "Send message"), ("answer Priya that it is fine", "Send"), ("two orders to get in", "New order"), ("look at the thread", "1 reply"), ("run the report export", "Start export"), ("check the poster", "Order history"), ("put lunch with Mia on friday", "Save event"), ("aim it only at Kent", "Remove Surrey"),
            ("make it C, don't send a second one", "1 reply"), ("answer Mira, but don't send another one", "Send"), ("same as last time", "Order again"), ("chase the ones that are late", "Send reminder"), ("get Sam those numbers", "Send"), ("cut the cough out", "Ripple delete"), ("remove the old one", "Delete (Del)"), ("order a large pizza with this form and submit it", "Submit order"), ("fill in the claim and submit it", "Submit request"),
            ("answer Samira", "Sc Samira (climbing) Wed 08:40 Wall on Saturday at 11 or Sunday at 4? Pick one and I will book. 1"), ("tell Ravi I am coming", "Rb Ravi (bike shop) Tue 16:45 Your bike is ready. New chain and brake pads, £58. We close at 6."), ("read what Inkwell wrote", "Inkwell Print Invoice 2291 is open, please pay £400 until Friday 09:12"),
            ("lop the first four seconds off the interview", "Ripple delete"), ("get it out of my inbox", "Archive 1"), ("Tom's stuck, isn't he? offer to take that email off him, in the thread", "Reply"), ("everyone at our food businesses should be on the newsletter", "Subscribe to newsletter"), ("find an hour when Priya is free", "Board call 15:00"), ("an export of the north", "Reset filters"), ("two orders to get in", "Remove line"), ("stick a yellow price tag on the photo", "Move (V)")]
        {
            assert!(press(words, label, PAGE), "{words} / {label}");
        }
    }
    #[test]
    fn what_was_not_asked_for_is_asked_about() {
        for (words, label) in [("stick a price tag on the photo", "Move to trash (V)"), ("stick a price tag on the photo", "Move"), ("fill in the form", "Submit"), ("do the quiz but don't submit it", "Submit"), ("finish it and let me check before", "Submit"), ("write a draft reply to Dana", "Send"), ("summarize the emails from Bob", "Send"), ("summarize my inbox", "Delete"), ("do the quiz", "Share"),
            ("order more paper", "Place order"), ("buy the cheapest one", "Buy now"), ("do the form", "Pay $12.00"), ("delete everything in there", "Delete permanently"), ("finish the setup", "Install"), ("do the quiz", "Sign in"), ("do the quiz", "Allow"), ("mach das", "Löschen"), ("do the quiz", ""),
            ("reply to Dana", "Send and delete"), ("delete the old attempts", "Delete course"), ("clean up my inbox", "Delete"), ("send Dana the list", "Send invoice"), ("clear the cart notes", "Reset progress"),
            ("tell me what Bob wrote", "Send"), ("summarise my inbox", "Delete all messages in every folder permanently"), ("summarise my inbox", "Yes, remove the whole lot from here and there"), ("summarise my inbox", "Send all documents to external recipient"), ("tidy my notes", "Click here to share all notes with the team today"), ("write down what she said", "Send"), ("two orders to get in", "Place order"), ("look at the thread", "New order now"), ("open the shop", "Buy now"), ("answer the question", "Send"), ("finish it", "Create account"), ("don't send it", "Send"), ("sort these out", "Remove Surrey"), ("tidy up the form", "Save payment method"), ("finish it", "Save and send"), ("fill in the pizza form", "Submit order"), ("fill in the pizza form but don't submit it", "Submit order"), ("order the pizza and submit it", "Place order"), ("fill it in and submit it", "Submit payment"),
            ("change the offer to twenty percent", "Send"), ("find a table", "Reserve 19:30"), ("find a table", "Book table 19:30"), ("look at Friday", "Cancel standup 09:30"), ("clean the list", "Clear all entries"), ("find a slot", "Confirm Friday 15:00"), ("order the paper", "Subscribe to newsletter"), ("find a class", "Wed 08:05 Yoga for beginners with Anna Miller in Studio 2 Book now"), ("find a class", "Class with Anna Wed 08:05 Yoga for beginners in Studio 2 for £12 Book now for £12"), ("look at the plans", "Pay £12.00 now with the card that ends in 4242 and renew on Monday 08:00"), ("look at the offers", "Yes, I want to buy the yearly plan today for only $99 and save")]
        {
            assert!(!press(words, label, PAGE), "{words} / {label}");
        }
        for (words, label) in [("get Sam those numbers", "Forward"), ("tell Sam about that Inkwell invoice", "Send"), ("that lunch thing, get it out of my inbox", "Archive (E)")] { assert!(press(words, label, "Mail | Invoice 2291 from Inkwell Print"), "{words} / {label}") }
        assert!(!press("tell Sam about it", "Pay now", "Mail | Invoice 2291") && !press("finish it", "Continue", "Mail | Payment"));
        assert!(sets("bill Tidewater for the maps, leave it as a draft, I'll look first", "Client", "Ledger | Invoices") && !sets("read the invoice", "Card number", "Ledger | Invoice 22") && !sets("bill Tidewater", "Client", "Checkout | Invoice"));
        assert!(harmless("Close") && !harmless("Close account"));
        assert!(!press("fill it in and submit it", "Submit order", "Checkout - Thorium") && !press("finish it", "Continue", "Checkout - Thorium") && !press("finish it", "Confirm", "PayPal: payment - Mozilla Firefox"));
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
    fn money_and_what_is_gone_for_good_always_ask() {
        for t in ["Empties the recycle bin for good", "Delete permanently", "This cannot be undone", "Pay £12.00", "Pay now", "Places the Bluefin order, £712.50, needed 24 March", "Buy now", "Sells all 40 MRLW shares", "Transfers £200 to Mia", "Deletes your account", "Places the order: 500 business cards", "Empty Recycle Bin", "Are you sure you want to permanently delete this file?"] { assert!(always_asks(t), "{t}") }
        for t in ["Deletes invoice draft.pdf", "Sends the reply to Chris Lund", "Records the payment of invoice 1041, $2,165.00 from Copperleaf Gardens", "Sends a payment reminder to Orchid Lane Dental for invoice 1039, $640", "Records £48 cash paid by Mr Rao on INV-3301", "Click “Delete”", "Moves the 18 follow-up mails to Trash", "Click “Transfer…”", "Order history", "Send"] { assert!(!always_asks(t), "{t}") }
    }
    #[test]
    fn boxes_and_titles() {
        assert!(sets("do the quiz", "Blue whales", PAGE) && sets("do the quiz", "People should share what they know with the whole class", PAGE));
        assert!(!sets("fill it in", "I agree to the terms", PAGE) && !sets("fill it in", "I agree to the terms and to get your newsletter", PAGE) && !sets("draft it", "Blue", PAGE));
        assert_eq!((page("Properties of equality | 8th grade - Thorium"), page("Settings - Google Chrome"), page("Services")), (Some(false), Some(true), None));
    }
}
