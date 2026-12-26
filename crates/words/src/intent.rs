//! Decides, on this PC and without a model, whether something heard was meant for Dive.
//!
//! This is what makes constant listening free: speech that is not for Dive is dropped here and never reaches a model.
use std::sync::LazyLock;

use crate::pat::{space, split_space, strip, strip_of};
use crate::{repair, wake};

const THING: &str = r"(?: (?:it|that|this|them|those|all of (?:it|them)|the (?:message|script|file|files|email|mail|order|command|thing)))?";
const DO: &str = r"(?:do|send|run|delete|remove|submit|post|publish|buy|order|install|uninstall|pay|press|click|open|save|execute|launch|start|erase|empty|allow|approve|accept|confirm|authori[sz]e|permit|grant)";
pub const VERB: &str = concat!(
    r"(?:open|close|play|pause|skip|say(?![,-]| (?:hi|hello|goodbye|good ?night) to)|ping|post|react|tag|mention|point (?:at|to|out)|(?:leave|join|accept|decline) (?:the|this|that|my|his|her|their) (?:call|channel|server|voice|group|meeting|request|invite|stream)|search|find|look up|google|go to|go back|click|double click|right click|type|write|scroll|press|hit|",
    r"select|copy|paste|undo|redo|save|switch|show|hide|minimi[sz]e|maximi[sz]e|mute|unmute|turn|start|launch|stop|send|reply|tell(?! me)|delete|",
    r"move|drag|rename|create|make|add|set|check|read|tell me|what's on|what is on|next|previous|refresh|reload|new tab|zoom|",
    r"fill|put|enter|clear|download|answer|summari[sz]e|explain this|draw|sketch|circle|highlight|underline|annotate|calculate|compute|work out|translate|visuali[sz]e|research|look into|investigate|compare|compile|text|message|email|remind me|schedule|resize|rewrite|install|uninstall|lock|restart|take a screenshot)\b"
);
pub static STEP: LazyLock<String> = LazyLock::new(|| format!("(?:leave|keep|change|remove|replace|choose|pick|use|let's|ask|call|{}", &VERB[3..]));

pats! {
    pub STOP = r"(?i)^(?:(?:no|okay|ok|hey|please)[, ]+)*(?:stop|cancel|abort|quit it|halt|never ?mind|forget it|hold on|hang on|wait|pause)(?:[, ]+(?:stop|cancel|it|that|this|wait|please|now|a (?:second|sec|minute|moment)))*$";
    pub CHANGE = concat!(r"(?i)^(?:(?:and|oh|so|but|then|now|okay|ok|uh|um|also)[, ]+)*(?:no\b|nope|not (?:that|this|the|like|there|now|yet)|wait\b|stop\b|actually|instead|rather|i mean|i meant|i said|",
        r"i want|i wanted|that's not|that's wrong|wrong|don't|do not|after that|when you're done|use\b|sorry|the other|try\b|make it|scratch (?:that|this|the)\b|strike that|forget (?:that|it|about|what|the)\b|cancel (?:that|it|the last)\b|ignore (?:that|what)\b|i take (?:that|it) back|on second thought|",
        r"continue|carry on|never ?mind|disregard|keep going|go on|resume|do (?:it|that|the|this)|once more|again\b|same\b|the same|swap|call it|bigger|smaller|louder|higher|lower|(?:a bit|a little|much|one) more|more\b|less\b|",
        r"(?:a bit|a little) (?:more|less|lower|higher|up|down|bigger|smaller|to the))");
    /// an instruction, whoever says it
    pub PLAINLY = r"(?i)^(?:(?:and|now|oh|okay|ok|also|then|please|no)[, ]+)*(?:do (?:it|that|the same|this)|again|once more|(?:do )?(?:the )?same|the other|make it|use|undo|swap)\b";
    /// may well go on with the last request, or be plain talk
    pub ADDS = r"(?i)^(?:and|also|then|on the|in the|to the|with\b)\b(?:\W+\w+){2}";
    pub COMMAND = format!(r"(?i)^(?:(?:please|now|okay|ok|so|and|then|can you|could you|would you|will you)[, ]+)*{VERB}");
    // Questions a PC can answer. Not "how are you" or "what did she say": those are for people
    pub QUESTION = r"(?i)^(?:(?:please|now|okay|ok|so|and|then|also|wait)[, ]+)*(?:(?:what|who|when|where|why|how|which)(?:'s| is|'re)?\b(?:\W+\w+)|(?:is|are|does|do|did|will|has|can|was) (?:it|there|this|the|my|any|i)\b(?:\W+\w+))";
    pub PEOPLE = r"(?i)\b(?:you(?! (?:open|close|find|show|play|search|write|type|scroll|read|turn|make|set|tell me|look|check|send|move|click|switch|start|stop|put))|your|yours|he|she|we|us|our|bro|dude|babe|honey|mom|dad|guys|man|sweetie|buddy)\b";
    // A verb Dive knows, but a thing only a person can handle: "open the door"
    pub BY_HAND = r"(?i)\b(?:door|fridge|oven|stove|kettle|dishes|dishwasher|laundry|trash|garbage|dinner|lunch|breakfast|coffee|tea|sandwich|bed|car|bike|keys|dog|cat|baby|curtains?|blinds?|shoes|jacket|to sleep|to school|to work|to hell|shopping with|nice|sure|fun of|sense|over here|a seat|a break|care|attention|a deep breath)\W*$|^(?:please )?(?:go (?:away|on|home|ahead)|come|look at|give me|hand me|pass|bring|send (?:him|her|them) (?:in|over|away)|tell me (?:about (?:it|that|your)|more)|move over|turn around|put (?:it|that) (?:down|away|back)|make (?:sure|up)|play with|start (?:over|again)|check (?:it|this|that) out|open up|stop (?:it|that))\b";
    // Answers to "may I do this?". Whole sentences made of these count, in any order: "yeah sure go ahead", "nah don't send it".
    pub AGREES = format!(concat!(r"(?i)\A(?:(?:(?:yes|yeah|yep|yup|yea|ya|yah|aye|uh[- ]?huh|mm[- ]?hmm|mhm)(?: (?:you (?:can|may)|i (?:do|am)|please|sir|do))?|sure(?: thing)?|okay|ok|k|alright|all right|fine|absolutely|definitely|certainly|of course|totally|affirmative|correct|exactly|perfect|great|good|cool",
        r"|go(?: right)? ahead(?: and {do_}{thing})?|go for it|go on(?: then)?|be my guest|proceed|continue|please do|please|why not|let's (?:do it|go)|make it (?:so|happen)|(?:you )?(?:can|may) {do_}{thing}|(?:you have|you've got) my (?:permission|approval|okay|ok)|permission granted",
        r"|(?:i|i'll|i will|i'd) {do_}{thing}|(?:please |just |then )*{do_}{thing}(?: (?:once|anyway|then))?|allowed|approved|accepted|confirmed|granted|(?:(?:that's|that is|it's|that|it|this|this is|all|everything|sounds|looks|i'm|that sounds|that looks|it looks|it sounds|looks like it's) (?:is )?(?:fine|okay|ok|good|great|right|correct|perfect|alright|all right|cool|works)|works)(?: (?:with|by|for|to) me)?|i'm (?:sure|okay with (?:it|that)|fine with (?:it|that)))$)"),
        do_ = DO, thing = THING);
    /// said all the time, also to other people
    pub WEAK = r"(?i)^(?:yes|yeah|yep|yup|yea|ya|sure|okay|ok|alright|all right|fine|right|good|great|perfect|exactly|uh[- ]?huh|mm[- ]?hmm|mhm|please|k|cool|correct|continue|go on)(?: (?:yes|yeah|sure|okay|ok|please))*$";
    pub REFUSAL = format!(concat!(r"(?i)\A(?:(?:no+|nope|nah|naw|na|negative|never|(?:please )?(?:don't|do not|dont)(?: (?:you )?(?:dare|even|ever|please))?(?: {do_}{thing})?|cancel{thing}|stop{thing}|abort{thing}|den(?:y|ied){thing}|declined?{thing}|reject(?:ed)?{thing}|refused?{thing}|block{thing}|disallow{thing}|dismiss{thing}|skip{thing}|drop{thing}|leave (?:it|that|them)(?: (?:alone|be))?|forget(?: about)? (?:it|that)|never ?mind",
        r"|not (?:now|yet|this|that|today|really|okay|ok|allowed|approved|this time|that one|right now)|absolutely not|definitely not|certainly not|of course not|hell no|no way|no thanks|no thank you|i'd rather not|i don't want (?:to|that|it|this)|i don't think so|i do not want (?:to|that|it)|that's (?:wrong|not right|not okay|not it|not what i (?:want|wanted|meant|said))|wrong|bad idea|i changed my mind|changed my mind|keep (?:it|them))$)"),
        do_ = DO, thing = THING);
    pub PADDING = r"(?i)^(?:oh|uh|um|hmm|hm|well|so|and|then|now|just|hey|man|bro|dude|buddy|thanks|thank you|please|really|actually|you know|i mean|i think|i guess|dive|again|right now|this time|for now|for me|like|once|anyway|totally|very|do)$";
    pub THINKING = r"(?i)^(?:(?:uh|um|oh|okay|ok|just|please)[, ]+)*(?:wait|hold on|hang on|hold up|one (?:sec|second|moment|minute)|give me a (?:sec|second|moment|minute)|let me (?:think|see|check|read|look)(?: (?:it|this|that))?)(?:[, ]+(?:wait|please|a (?:sec|second|moment|minute)|let me (?:think|see|check|read|look)(?: (?:it|this|that))?))*$";
    pub YES = r"(?i)^(?:yes|yeah|yep|sure|okay|ok)?[, ]*(?:allow(?: it| that)?|do it|go ahead|approve(?: it)?|yes please)$";
    pub SHORT_YES = r"(?i)^(?:yes|yeah|yep|sure|okay|ok|please)$";
    pub NO = r"(?i)^(?:no|nope|don't|do not|cancel|stop|deny|never ?mind|no thanks|don't do (?:it|that))$";
    pub DANGLING = r"(?i)(?:\b(?:and|then|to|the|thee|a|an|on|in|for|with|of|my|called|named|or|but|from|into|about|says?|saying|(?<!it )(?<!that )is|also|my|your|some|titled|at|by|than|between|because|if|every|they|we)|,)$";
    // Changes what is already under way, so it interrupts. Anything else said during a task is the next step and waits its turn.
    pub FIX = concat!(r"(?i)^(?:(?:oh|uh|um|and|but|okay|hey)[, ]+)*(?:no|nope|not|wait|stop|actually|instead|rather|i mean|i meant|sorry|scratch that|strike that|forget (?:it|that|what)|on second thought|never ?mind|cancel|don't|do not|",
        r"wrong|that's (?:not|wrong)|undo)\b");
    pub FIX_COMING = r"(?i)\b(?:no|nope|wait|stop|actually|instead|i mean|i meant|sorry|scratch that|strike that|never ?mind|forget (?:it|that|what|i)|take (?:that|it) back|hold on|on second thought|oops|cancel|don't|do not)\b";
    pub WAITS = r"(?i)^(?:(?:and|then|but|so)\s+)*(?:if|when|once|before|after|unless|until|while|as soon as|don't|do not|never)\b";
    /// a question, to Dive or to someone in the room
    pub ASKS = r"(?i)^(?:(?:and|so|okay|ok|now|wait)[, ]+)*(?:(?:what|which|where|when|who|how|does|do|did|can|could|has|have)\b(?:\W+\w+){2}|(?:is|are) (?:it|this|that|the|there|my|any)\b)";
    pub TOOK_BACK = r"(?i)\b(?:hold on|hang on|hold up|second thoughts?|oops|whoops|my bad|my mistake|(?:scratch|strike|cancel|forget|ignore|not) (?:that|it|this)|(?:never|scratch|strike|forget|i take|take that|change[d]? my))$";
    pub CALLS_OFF = r"(?i)never ?mind|forget|chang\w+ my mind|start (?:over|again)|^(?:\W|no|wait|actually|oh|hold on|hang on)+$";
    pub NAMED_OTHER = r"(?is)^(?:hey|yo|hi|oi)[, ]+(\w+)[, ]+(.+)$";
    pub FREE = r"(?i)^(?:please |can you |could you )*(?:search|find|look up|google|play|write|type|send|reply|text|message|email|tell|say|research|translate)\b";
    pub OPENER = r"(?i)^(?:no|nope|not that|actually|wait|instead|sorry|oh|okay|ok|so|well|um|uh|please|i mean|i meant|hey|heads? up|guess what|by the way|fyi|just so you know|you know what|here'?s the thing|(?:just )?(?:a |one |another )?(?:(?:quick|small|little|last|more|other) )?(?:question|thing|favou?r)|a quick one)$";
    pub LONE_VERB = concat!(r"(?i)^(?:please )?(?:put|open|close|search|find|look up|go|click|type|write|press|hit|select|switch|show|turn|start|launch|send|reply|delete|move|",
        r"rename|create|make|add|set|check|read|tell me|fill|put|enter|download|answer)$");
    /// "open Notepad and write"
    pub AND_VERB = r"(?i)\b(?:and|then) (?:put|open|search|find|look up|go to|type|write|select|switch|set|send|move|rename|create|make|add|enter|draw|tell|text|see|check|look|look at|look for|ask|say|click|click on|press|get|use|start|remove|delete)$";
    /// "can you tell Catarina", "say in the group chat": whom or where, and not yet what
    pub NO_WORDS_YET = concat!(r"(?i)^(?:(?:please|now|okay|ok|so|and|then|just|also|um|uh|(?:can|could|would|will) you)[, ]+)*(?:(?:tell|ask|let|say to|reply to|write to|respond to)(?: (?:my|the|our))? (?!me\b|us\b|it\b|this\b|that\b)\w+(?: (?:that|to|if|about|know))?",
        r"|(?:say|write|type|post|send)(?: a message)? (?:in|to|into)(?: (?:the|my|our|this|that))?(?: \w+)? (?:chat|group|channel|dms?|server|call)(?: chat)?)$");
    /// "send one mail to Lena, Marco and Dana, our clients": it could be all, but most people take a breath here and then say what to write
    pub WRITES_TO = concat!(r"(?i)^(?:(?:please|now|okay|ok|so|and|then|just|also|um|uh|(?:can|could|would|will) you)[, ]+)*(?:(?:send|write|shoot|drop|fire off|draft)(?: (?:my|the|our))?(?: (?!me\b|us\b|an?\b|one\b|another\b)\w+)? (?:an?|one|another)(?: (?:new|quick|short|little|nice|group|private|direct))? (?:e-?mail|mail|message|text|note|dm|reply)",
        r"(?: (?:to|for) (?:(?!\b(?:say|saying|says|ask|asking|tell|telling|let|that|about|with|if|whether|when|because)\b)[^.?!:;])+)?",
        r"|(?:e-?mail|text|message|dm|reply to|respond to) (?!it\b|this\b|that\b|me\b)(?:(?:my|the|our) )?\w+(?: and \w+)?)$");
    /// "add someone", "set a timer": what it is about is still to come
    pub BARE = r"(?i)^(?:(?:please|now|okay|ok|so|and|then|just|also|um|uh|(?:can|could|would|will) you)[, ]+)*(?:add|create|book|schedule|set|set up|log|put in|start|make|register|invite)(?: (?:me|us))? (?:(?:an?|some|another|one)(?: new)? (?!bit\b|little\b|copy\b|screenshot\b)\w+|someone|somebody|something|a new one)$";
    pub PHRASAL = r"(?i)\b(?:turn|switch|log|sign|zoom|carry|keep|move|put|hold|hang|get|come|bring|hop|plug)\b.*\b(?:on|in)$";
    /// "and the other one ... the one with my drill, say I'll grab it": it names something, and what is to be done with it comes next
    pub ONE_MORE = r"(?i)^(?:(?:oh|um|uh|okay|ok|so)[, ]+)*(?:and|then|also|plus)(?:[, ]+(?:then|also))?(?: (?:for|to|with|about|on|in))? (?:the|that|this|my|his|her|their|our|your) (?:\w+ ){0,2}(?:one|ones|two|others?)\W*$";
    pub SUBJECT = r"(?i)^(?:(?:and|so|but|then|oh|okay|well)[, ]+)*(?:i|you|he|she|it|we|they|there|this|that)(?:'\w+| have| am| is| was| want| need| will| can| think| just)?$";
    /// the right words come next
    pub CORRECTING = r"(?i)\w\W+(?:actually|no|wait|hold on|hang on|i mean|i meant|(?:or|but) rather|or actually|on second thoughts?|oops|whoops|my bad|let me start (?:over|again)|make that)[\s,.…]*$";
    pub OVER = r"[.?!]\W*$";
    /// looking for the next word
    /// a laugh or a "nice" alone, which asks for nothing
    pub REACTS = r"(?i)^(?:(?:ha(?:ha)*h?|he(?:he)+|lol|lmao|oh|ooh|ah|aw+|wow|whoa|damn|nice|cool|great|sweet|perfect|awesome|yay|yeah|yep|yup|okay|ok|right|sure|thanks|thank you|(?:oh )?my (?:god|gosh)|bro|dude|man|very|so|that is|that's|it's)[\s,.!]*)+$";
    pub HUMMING = r"(?i)(?:^|[\s,])(?:um+|uh+|uhm|er+|erm|hmm*|mm+|like|you know)[\s,.]*$";
    STARTS = format!(r"\A(?:{})", *STEP);
    HAS_STEP = format!(r"(?i)\b{}", *STEP);
}

/// what a short answer is sometimes heard as
fn sounds(w: &str) -> &str {
    match w {
        "except" => "accept",
        "excepted" => "accepted",
        "aloud" => "allowed",
        "know" => "no",
        "yest" | "yess" => "yes",
        "denny" | "denied" => "deny",
        "prove" | "improve" => "approve",
        w => w,
    }
}

/// "yes" or "no" when the whole sentence says nothing else, "weak" for a yes that people say all the time, None when it needs a closer look.
pub fn approval(text: &str) -> Option<&'static str> {
    let text = p!(r"[^\w' -]+").replace(&text.replace('’', "'"), " ").to_lowercase();
    let mut words: Vec<&str> = split_space(&text).collect();
    if words.len() < 4 {
        words = words.into_iter().map(sounds).collect();
    }
    if words.is_empty() || words.len() > 14 {
        return None;
    }
    let (mut yes, mut no, mut weak, mut i) = (false, false, false, 0);
    while i < words.len() {
        let mut took = 0;
        for n in (1..=8.min(words.len() - i)).rev() {
            let part = words[i..i + n].join(" ");
            if REFUSAL.is_match(&part) {
                no = true;
            } else if WEAK.is_match(&part) {
                weak = true;
            } else if AGREES.is_match(&part) {
                yes = true;
            } else if !PADDING.is_match(&part) {
                continue;
            }
            took = n;
            break;
        }
        if took == 0 {
            return None;
        }
        i += took;
    }
    match (yes, no, weak) {
        (true, false, _) => Some("yes"),
        (false, true, false) => Some("no"),
        (false, false, true) => Some("weak"),
        _ => None,
    }
}

pub const LEAD: [&str; 13] = ["and", "so", "but", "then", "also", "next", "finally", "lastly", "first", "second", "third", "afterwards", "please"];
fn lead(w: &str) -> bool {
    LEAD.contains(&w)
}
pub const TAKING_BACK: [&str; 14] = ["um", "uh", "no", "nope", "wait", "actually", "sorry", "mean", "meant", "mind", "instead", "just", "don't", "not"];

/// While someone is still talking: where the last finished step ends, or 0.
///
/// A step is finished once the next one has begun: "put Anna in the name field | then turn on the ...".
/// pause is the number of words there were at the last short pause.
pub fn step_end<S: AsRef<str>>(words: &[S], start: usize, pause: usize) -> usize {
    let words: Vec<&str> = words.iter().map(AsRef::as_ref).collect();
    let low: Vec<String> = words.iter().map(|w| strip_of(&w.to_lowercase(), ",.;:!?").to_string()).collect();
    let (n, mut end) = (low.len(), 0);
    let after_that = |from: usize| from + 2 <= n && low[from] == "after" && low[from + 1] == "that";
    for i in start + 2..words.len() {
        let mut j = i;
        while j < n && (lead(&low[j]) || after_that(j) || (j > i && after_that(j - 1))) {
            j += 1;
        }
        if j + 1 >= n || lead(&low[i - 1]) || TAKING_BACK.contains(&low[i - 1].as_str()) || !(j > i || i == pause || words[i - 1].ends_with([',', '.', ';', ':'])) {
            continue;
        }
        let part = words[start..i].join(" ");
        let part = strip_of(&part, " ,.;:");
        if TOOK_BACK.is_match(part) {
            continue;
        }
        if STARTS.is_match(&low[j..].join(" ")) && HAS_STEP.is_match(part) && !DANGLING.is_match(part) && !WAITS.is_match(part) {
            end = i;
        }
    }
    if end > 0 && repair::mend(&words[start..].join(" ")).how != "none" {
        return 0; // they are correcting themselves: nothing starts before the sentence is over
    }
    end
}

/// Starts with an instruction, rather than background such as "I'm filling in a form".
pub fn instructs(text: &str) -> bool {
    let low = text.to_lowercase().replace(',', " ");
    let rest: Vec<&str> = split_space(&low).skip_while(|w| lead(w)).collect();
    STARTS.is_match(&rest.join(" "))
}

/// Does this change what is under way? "But don't save it" does not, when saving was never mentioned: that can wait its turn.
pub fn interrupts(text: &str, command: &str) -> bool {
    if !FIX.is_match(text) {
        return false;
    }
    match p!(r"(?i)\A(?:(?:and|but|oh)[, ]+)*(?:don't|do not) (\w+)").captures(text) {
        None => true,
        Some(ban) => {
            let word = ban[1].to_lowercase();
            command.to_lowercase().contains(&word) || ["do", "touch", "bother"].contains(&word.as_str())
        }
    }
}

pub fn clean(text: &str) -> String {
    strip_of(&p!(r"\s+").replace(text, " "), " ,.!?").to_string()
}

/// (how sure it is that Dive was called: 0, 1 or 2, the rest). 1 is an everyday word used as a name, followed by words that do not sound like a request.
pub fn hailed(text: &str) -> (u8, String) {
    let text = strip(text);
    let hits: Vec<_> = wake::calls(text)
        .into_iter()
        .filter(|&(_, b, sure)| sure.is_some() || requests(&text[b..]) && !p!(r"(?i)\A\W*(?:when|where|who|why)\b").is_match(&text[b..]))
        .collect();
    let Some(&(a, b, mut sure)) = hits.last() else {
        if let Some((words, paused)) = wake::aside(text)
            && (if paused { fits(&words) } else { requests(&words) && !FREE.is_match(&words) && !loose(&clean(&words)) })
        {
            return (2, clean(&words));
        }
        return (0, clean(text));
    };
    let (mut rest, first) = (clean(&text[b..]), hits[0]);
    let many = hits.len() > 1;
    if !many && !rest.is_empty() && !requests(&rest) && FREE.is_match(&clean(&text[..a])) {
        return (0, clean(text)); // "write hey Dive in the box" are words to write
    }
    let slice = |from: usize, to: usize| text.get(from..to).unwrap_or("");
    if rest.is_empty() || many && !fits(&rest) {
        // "open Notepad, hey Dive", or "write hey Dive in the box"
        let before = clean(if many { slice(first.1, a) } else { &text[..a] });
        if many && !rest.is_empty() {
            (sure, rest) = (first.2, clean(&text[first.1..]));
        } else if many || requests(&before) {
            rest = before;
        }
    } else if many {
        // they called twice. Mostly that is a new start: "hey Dive open, hey Dive open Notepad"
        let before = clean(slice(hits[hits.len() - 2].1, a));
        let lower = |s: &str| split_space(s).next().unwrap_or("").to_lowercase();
        if requests(&before) && !loose(&before) && lower(&before) != lower(&rest) {
            rest = format!("{before}, {rest}");
        }
    }
    (if sure == Some(true) || rest.is_empty() || fits(&rest) { 2 } else { 1 }, rest)
}

/// Do these words sound as if they were said to Dive?
pub fn fits(rest: &str) -> bool {
    [&COMMAND, &ASKS, &PLAINLY, &STOP, &CHANGE, &SHORT_YES, &YES, &NO].iter().any(|p| p.is_match(rest))
}

/// Starts like a request or a question to an assistant on a PC, whoever is meant.
pub fn requests(rest: &str) -> bool {
    let rest = strip_of(rest, " ,.!?");
    split_space(rest).count() >= 2 && (COMMAND.is_match(rest) || QUESTION.is_match(rest)) && !PEOPLE.is_match(rest) && !BY_HAND.is_match(rest)
}

/// Returns (was Dive named, the rest).
pub fn strip_wake(text: &str) -> (bool, String) {
    let (sure, rest) = hailed(text);
    (sure > 0, rest)
}

pub const NOT_A_NAME: [&str; 25] = ["there", "um", "uh", "so", "now", "please", "also", "actually", "just", "and", "then", "ok", "okay", "wait", "no", "can", "could", "would", "will", "you", "it", "that", "this", "the", "i"];

/// "Hey Josh, open your Discord real quick": a request, with the name of somebody who is not Dive.
pub fn someone_else(text: &str) -> bool {
    let Some(m) = NAMED_OTHER.captures(text) else { return false };
    let name = m[1].to_lowercase();
    !NOT_A_NAME.contains(&name.as_str())
        && !COMMAND.is_match(text.split_once(' ').map_or("", |s| s.1))
        && COMMAND.is_match(&m[2])
        && !wake::phrases().iter().any(|p| wake::like(&m[1], &p.name) >= 0.6)
}

#[derive(Debug, Clone, Copy)]
pub struct State<'a> {
    /// wake: needs the name. open: anything that starts like a command counts. key: only while the key is held.
    pub mode: &'a str,
    /// the talk key was held, so it was certainly meant for Dive
    pub forced: bool,
    /// a task is in progress
    pub running: bool,
    /// Dive is waiting for a yes
    pub asking: bool,
    /// Dive finished a moment ago
    pub window: bool,
    /// Dive's last message asked something
    pub question: bool,
}

/// Whether this waits for an app or a window to come up, which is over in seconds, and not for work that it does, such as an export.
pub fn comes_up(condition: &str) -> bool {
    p!(r"(?i)\b(?:load(?:s|ed|ing)?|start(?:s|ed|ing)?(?: up)?|splash|placeholders?|initiali[sz]\w*|boot(?:s|ed|ing)?|launch(?:es|ed|ing)?|responsive|responds?|spinner)\b|\b(?:is|are|has|have) (?:\w+ )?(?:ready|open(?:ed)?|come up|up|there|appeared|visible)\b|\b(?:opens?|comes? up|appears?|shows? up|is up)\b").is_match(condition)
        && !works_on(condition)
}
/// Whether this waits for work that takes its time, or for somebody. "Finished loading" is no such work.
pub fn works_on(condition: &str) -> bool {
    let plain = p!(r"(?i)\b(?:finish\w*|done|complet\w*|fully) (?:loading|starting|opening|launching|booting|initiali[sz]ing)(?: (?:up|(?:its|the|all) \w+))?").replace(condition, "loaded");
    p!(r"(?i)\b(?:export\w*|download\w*|render\w*|upload\w*|build\w*|install\w*|cop(?:y|ied|ying)|scan\w*|test\w*|messages?|mails?|emails?|repl\w+|answers?|call\w*|time|minutes?|hours?|percent|sale|stock|tickets?|results?|queue|turn|match|game|round|stream|live|finish\w*|done|complet\w*|error\w*|somebody|someone|he|she|they)\b").is_match(&plain)
}
/// Whether they themselves spoke of waiting for something. Otherwise what is asked is wanted now.
pub fn waits_for(command: &str) -> bool {
    p!(r"(?i)\b(?:when(?:ever)?|once|after(?:wards)?|as soon as|until|till|wait(?:s|ing)?|if|while|every|watch|monitor|keep (?:an eye|track|checking)|tell me|let me know|notify|remind|later|then)\b").is_match(command)
}

impl Default for State<'_> {
    fn default() -> Self {
        Self { mode: "wake", forced: false, running: false, asking: false, window: false, question: false }
    }
}

/// What to do with something heard: (kind, command).
///
/// kind is wake, command, stop, no or ignore. While Dive asks to allow something: yes, weak (a yes that may be for someone else), no, later (they want time) or reply (anything else).
pub fn decide(text: &str, state: State) -> (&'static str, String) {
    let State { mode, forced, running, asking, window, question } = state;
    let (named, rest) = strip_wake(text);
    let sure = named || forced;
    if rest.is_empty() {
        return (if named { "wake" } else { "ignore" }, rest);
    }
    // "Hey Dive, right." and then a breath: the request is still to come
    if named && !asking && !running && !question && p!(r"(?i)^\W*(?:right|okay|ok|so|um+|uh+m?|well|now|alright|all right|listen|look|could you|can you|I need you to|I want you to)(?:\W+(?:so|then|um+|uh+m?|now|okay|ok))*\W*$").is_match(&rest) {
        return ("wake", String::new());
    }
    if asking {
        if let Some(said) = approval(&rest) {
            return (said, rest);
        }
        if THINKING.is_match(&rest) {
            return ("later", rest);
        }
        // reply: a change, a question, or not for Dive at all. See judge::ALLOWED
        return (if STOP.is_match(&rest) { "no" } else { "reply" }, rest);
    }
    if running && (STOP.is_match(&rest) || crate::halts::stops(&rest) || repair::takes_back(&rest) && !p!(r"(?i)\blast\b").is_match(&rest)) {
        return ("stop", rest);
    }
    if !sure && someone_else(&rest) {
        return ("ignore", rest); // "Hey Josh, open your Discord real quick"
    }
    if window && question && approval(&rest) == Some("no") {
        return ("no", rest); // "Want me to try again?" "Nah."
    }
    if sure && !running && !window && CALLS_OFF.is_match(&rest) && repair::takes_back(&rest) {
        return ("no", rest); // nothing is under way or just done that "never mind" could mean
    }
    if sure {
        return ("command", rest);
    }
    if mode == "key" {
        return ("ignore", rest);
    }
    if running || asking || window {
        let one = |s: &str| CHANGE.is_match(s) || COMMAND.is_match(s) || ADDS.is_match(s) || ASKS.is_match(s) || instructs(s);
        if !question && REACTS.is_match(&rest) {
            return ("ignore", rest);
        }
        // "hmm, no, make it C" and "oh, and the launch one a thumbs up" go on from what was just done. Who they are for is decided after this
        if p!(r"(?i)^(?:(?:okay|ok|well)\b[,. ]*)?(?:(?:h+m+|no|nope|oh|ah|uh|um|wait|hold on|actually|sorry|and|also|but)\b[,. ]*)+\w+\W+\w").is_match(&rest) {
            return ("command", rest);
        }
        // the reason often comes first: "ah no wait, I'm away on Sunday. Tell her Saturday instead"
        if one(&rest) || rest.split(['.', '?', '!', ';']).skip(1).any(|s| split_space(s).count() > 1 && one(s.trim())) {
            return ("command", rest);
        }
        if window && question && split_space(&rest).count() <= 25 {
            return ("command", rest);
        }
        // they are in the middle of using it. Whether it goes on or is for somebody else is asked after this, and not settled by how it is put
        // a number or a code is often said after a breath, and is written as one word: "P-O-K-E-8002", "19.95"
        if window && (split_space(&rest).count() > 1 || rest.contains(|c: char| c.is_ascii_digit())) && !HUMMING.is_match(&rest) && !loose(&rest) {
            return ("command", rest);
        }
    }
    if mode == "open" && requests(&rest) {
        return ("command", rest); // only a candidate: core asks the judge who it is for
    }
    ("ignore", rest)
}

/// Ends on a word that needs another one. Questions may end that way: "what does it say", "what is this for".
pub fn dangles(rest: &str) -> bool {
    // "that document we were working on" is whole
    let whole = p!(r"(?i)\b(?:that|the|those|these|this|my|our|a|an|what|which|who|everything|anything)\b.*\b(?:i|we|you|they|he|she)(?:'m|'re|'s|\s+(?:am|are|is|was|were|have been|had been|just|both|last|not|never|still|always|really|all)\b)*\s+(?:\w+ing|work(?:ed)?|talk(?:ed)?|asked|look(?:ed)?|told (?:you|me)|heard|play(?:ed)?)\s+(?:in|on|with|about|at|for|from|to)$");
    // "they're not getting on" says all there is to it
    let goes_on = p!(r"(?i)(?:'m|'re|'s|\b(?:am|are|is|was|were|been|be|keeps?|isn't|aren't|wasn't|weren't|not|never))(?:\s+(?:not|never|still|always|really|all|just|already|even))*\s+(?:getting|going|coming|moving|carrying|holding|hanging|kicking|settling|joining|logging|signing|logged|signed|plugged)\s+(?:on|in)$");
    // "put it in" is whole, "put the notes I wrote in" goes on
    let phrasal = PHRASAL.is_match(rest) && !p!(r"(?i)\b(?:i|we|you|they|he|she)\s+\w+\s+(?:on|in)$").is_match(rest);
    spelling(rest) || DANGLING.is_match(rest) && !phrasal && !whole.is_match(rest) && !goes_on.is_match(rest) && !(ASKS.is_match(rest) && !p!(r"(?i)\b(?:and then|and|the|a|an|or|but|my|your|some)$|,$").is_match(rest))
}

/// In the middle of a code that is spelled out: "for the twentieth, P O J", where "U 8001" is still to come. Those come with long gaps.
/// "Plan B" and "column C" are whole.
fn spelling(rest: &str) -> bool {
    p!(r"\b(?:P\.? ?O\.?|(?i:order number|reference|ref|serial(?: number)?|postcode|post code|zip code|part number|sku|code(?: is)?))(?:(?i:\W+(?:number|is|it's)))?(?:\W+[A-Z]\w{0,8}){0,2}?\W+[A-Z]{1,3}\W*$").is_match(rest)
        || p!(r"\b(?:[A-Z]\W+){2,}[A-Z]\W*$").is_match(rest) && !p!(r"(?i)\b(?:letters?|spells?|type|write|press|keys?)\b").is_match(rest)
}

/// In the middle of a phone number or another long one: "it's oh one six three two", where two more groups follow after a breath each.
fn reads_out(rest: &str) -> bool {
    const ONES: [&str; 13] = ["zero", "oh", "o", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "double"];
    let (mut digits, mut spoken, mut first) = (0, 0, "");
    for w in rest.split(|c: char| c.is_whitespace() || ",-;".contains(c)).map(|w| w.trim_end_matches(['.', '?', '!'])).filter(|w| !w.is_empty()).rev() {
        if ONES.contains(&w.to_lowercase().as_str()) { (digits, spoken) = (digits + 1, spoken + 1) } else if w.trim_start_matches('+').chars().all(|c| c.is_ascii_digit()) { digits += w.len() } else { break }
        first = w;
    }
    let nought = ["zero", "oh", "o"].contains(&first.to_lowercase().as_str()) || first.starts_with(['0', '+']);
    (2..10).contains(&digits) && (spoken > 1 || nought && digits > 1 || digits > 4 && p!(r"(?i)\b(?:phone|mobile|cell|landline|office|home|work|his|her|their|my|'s) number\b").is_match(rest))
}

/// A loose end: words that say nothing without the ones that follow, such as "and", "open the" or "I have".
pub fn unfinished(text: &str) -> bool {
    loose(&strip_wake(text).1)
}

pub fn loose(rest: &str) -> bool {
    OPENER.is_match(rest) || LONE_VERB.is_match(rest) || AND_VERB.is_match(rest) || SUBJECT.is_match(rest) || lead(&rest.to_lowercase()) || dangles(rest) || NO_WORDS_YET.is_match(rest)
}

/// Seconds of quiet that end a sentence. Longer when it clearly is not finished, as in "No, ... the other one".
///
/// done: how finished the voice sounded, 0 to 1, see turn.rs. Words that need another one count more than the voice.
pub fn silence_needed(text: &str, done: Option<f64>) -> f64 {
    let rest = strip_wake(text).1;
    if text.is_empty() || rest.is_empty() {
        return 1.2;
    }
    if CORRECTING.is_match(&rest) && !QUESTION.is_match(&rest) || HUMMING.is_match(&rest) || loose(&rest) {
        return if done.is_some_and(|d| d < 0.5 || HUMMING.is_match(&rest) || dangles(&rest)) { 1.8 } else { 1.2 };
    }
    if WRITES_TO.is_match(&rest) || reads_out(&rest) { return 1.4 }
    if BARE.is_match(&rest) || ONE_MORE.is_match(&rest) { return 1.2 }
    let Some(done) = done.filter(|d| !(0.15..0.85).contains(d)) else { return 0.65 };
    if done < 0.15 {
        1.4
    } else if text.trim_end_matches(space).ends_with(',') {
        0.9
    } else if OVER.is_match(text) {
        0.35 // the careful models set a full stop where a sentence sounds over
    } else {
        0.65
    }
}
