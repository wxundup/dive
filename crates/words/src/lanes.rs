//! What they say while a task runs: does it belong to that task, or is it something of its own that is done beside it?
//!
//! Decided here at once and without a model. Where the words leave it open, they go beside: the conversation there knows about the task and can hand
//! them on to it, and a question that is put into the task by mistake would be lost.
use crate::intent::{ASKS, QUESTION, STOP, interrupts};

pats! {
    /// said before the thing itself, and says nothing about whose it is
    LEAD = concat!(r"(?i)^(?:(?:oh|uh|um|h+m+|mm+|ah|er|erm|hey|okay|ok|so|well|and|also|but|wait|hold on|actually|sorry|please|now|real quick|quick(?:ly)?|quick question|one (?:quick )?(?:question|thing|more thing)|by the way|btw|",
        r"(?:while|when) (?:you're|you are|it's|it is|that's|that is) (?:at it|doing (?:that|this|it)|working(?: on (?:that|this|it))?|running)|in the mean ?time|meanwhile|on the side|at the same time|dive)\b[,.:!]*\s+)+");
    /// "and then tell me the total", "after that close it": the next step, whatever it is
    AFTER = r"(?i)^(?:(?:and|so|but|okay|ok|oh)[, ]+)*(?:then|after (?:that|this|it)|afterwards|next|finally|lastly|(?:when|once|as soon as) (?:you(?:'re| are|'ve| have)?|it(?:'s| is)?|that(?:'s| is)?|this(?: is)?) (?:done|finished|ready|there|through|over)|at the end|in the end|before (?:you|that))\b";
    ADDS_ON = r"(?i)^(?:(?:oh|uh|um|okay|ok|so|well|please)[, ]+)*(?:and|also|plus|but|or|with|without|instead|except|on (?:the|a)|in (?:the|a)|to (?:the|a)|for (?:the|a)|under|below|above|next to)\b";
    /// a thing to look at on their screen
    SHOWS = concat!(r"(?i)^(?:(?:can|could|would|will) you |please |just |go ahead and )*(?:draw|circle|highlight|underline|annotate|sketch|outline|mark(?! (?:it|this|that|them|all|everything) (?:as|done|read|unread|complete))|point (?:to|at|out)|show me|",
        r"put (?:a|an|some) (?:circles?|arrows?|box|boxes|frame|marks?)\b)");
    /// "can you", "could you": asked like a question and meant as an order
    ORDERS = r"(?i)^(?:(?:can|could|would|will) you(?: (?:please|also|just|quickly))*|i (?:want|need|would like|'d like) you to|i'd like you to|please|just|go ahead and|let's) (?=\w)";
    TELLS = r"(?i)^(?:tell me|explain|describe|summari[sz]e|define|translate|calculate|work out|do you|are you|have you|were you|can you (?:see|hear|tell)|how|what|who|why|when|where|which|whose|is|are|was|were|does|do (?:i|we|they|these|those|the|my|people)|did|has|have|should|would it|could it|any idea)\b";
    /// they carry their own subject, and have nothing to do with the window the task works in
    APART = concat!(r"(?i)^(?:open|launch|start|play|pause|resume|skip|mute|unmute|next (?:song|track)|previous (?:song|track)|turn (?:it |the |my |that )?(?:\w+ )?(?:up|down|on|off)|(?:volume|sound|music|brightness)|louder|quieter|search|google|look up|look (?:at|for|into)|research|find out|",
        r"remind|set (?:a|an|the|my) (?:timer|alarm|reminder|volume|brightness)|wake me|time|check|read|clear (?:the |your |my |that |those |these )?(?:drawings?|marks?|circles?|arrows?|screen)|take (?:the |your |that |those |these )?(?:drawings?|marks?|circles?|arrows?) (?:away|off|down)|erase|wipe|remember|forget|switch to|go to|bring up|text|message|email|call)\b");
    /// "make it blue", "the second one", "in red": says nothing without the task
    LEANS = concat!(r"(?i)^(?:make (?:it|them|that|this|the)\b|use\b|try\b|call it\b|name it\b|(?:the|that|this) (?:other|first|second|third|last|next|left|right|top|bottom|one|\w+ one)\b|(?:a (?:bit|little) )?(?:bigger|smaller|larger|more|less|higher|lower|longer|shorter|faster|slower)\b|",
        r"(?:do|put|add|move|remove|leave|keep|change|replace|rename|include|skip|swap) (?:it|them|that|this|those|these|all|one|another|two|three|the|a|an|some|my)\b|again\b|once more\b|same\b|the same\b|continue\b|carry on\b|keep going\b|go on\b|go ahead\b|yes\b|yeah\b|yep\b|no\b|only\b|just the\b|both\b|all of (?:them|it)\b)(?!.*\b(?:songs?|tracks?|music|ads?|volume)\b)");
    /// done in the window in front, so while the task has that one it is about the task
    IN_FRONT = r"(?i)^(?:click|double click|right click|tap|type|write|enter|fill|scroll|press|hit|select|copy|cut|paste|undo|redo|save|submit|send|close|go (?:back|forward|up|down)|delete|zoom|drag|hover|refresh|reload|tick|untick|check the|uncheck|sort|filter|pick|choose|set (?:it|the))\b";
    /// about what they are looking at or writing themselves
    HERE = r"(?i)\b(?:this|these|here|i(?:'m| am) (?:looking|writing|reading|typing|in)|i (?:just )?(?:wrote|typed|selected))\b|^(?:scroll|zoom|copy|cut|paste|select|undo|redo|page|go (?:back|forward|up|down)|type|write|dictate)\b";
    DRAWS = r"(?i)\b(?:draw|sketch|diagram|flow ?chart|paint|whiteboard|excalidraw|tldraw|canvas)\b";
    /// how it is going, not how the thing they ask about is
    THE_TASK = r"(?i)\b(?:what are you doing|how(?:'s| is) (?:it|that) going|how far|are you (?:still|done|finished|stuck|there)|still (?:doing|working|on)|how (?:long|much longer)|what(?:'s| is) (?:taking|left)|did (?:it|that) work)\b";
}

pats! {
    WHICH_MODEL = concat!(r"(?i)^(?:(?:oh|uh|um|hey|okay|ok|so|well|and|also|but|wait|actually|sorry|please|now|real quick|quick question|by the way|btw|can you tell me|tell me|do you know)\b[,.:!]*\s+)*(?:",
        r"(?:what|which)(?:'s| is)? (?:(?:ai|a\.i\.|language|the|your|kind of|sort of|type of|version of|exact) )*(?:model|llm|ai|a\.i\.|gpt|claude)(?: (?:model|version))?(?: (?:are you|is this|is that|is it|am i (?:talking|speaking) to|do you (?:use|run on|have)|are you (?:using|running)(?: on)?|(?:you )?(?:use|run on)|powers you|runs? you))?(?: (?:right )?now| (?:on|with|exactly|again|currently|at the moment))*",
        r"|are you (?:using |running (?:on )?|an? |the )?(?:claude|chat ?gpt|gpt|open ?ai|gemini|haiku|sonnet|opus|anthropic|nemotron|llama|deepseek|qwen)\b.{0,30}",
        r"|(?:who|what) (?:made|built|powers|runs) you)\W*$");
    MOUSE_BACK = concat!(r"(?i)^(?:(?:oh|uh|um|hey|okay|ok|so|well|and|but|wait|actually|sorry|please|now|no|stop|can you|could you)\b[,.:!]*\s+)*(?:(?:give|let) me (?:(?:have|use) )?(?:(?:my|the) )?(?:mouse|cursor|keyboard)(?: and (?:the |my )?(?:mouse|cursor|keyboard))?(?: back)?|(?:i (?:need|want)|i'd like) (?:my|the) (?:mouse|cursor|keyboard)\b.{0,20}|",
        r"(?:leave|don't (?:use|touch|move|take)|do not (?:use|touch|move|take)|(?:stop|quit) (?:using|moving|taking|touching|hogging)|let go of|get off|using) (?:my|the) (?:mouse|cursor|keyboard)(?: and (?:the |my )?(?:mouse|cursor|keyboard))?(?: alone| back)?|(?:do|finish|work on|keep doing|carry on with) (?:it|that|this) without (?:my|the) (?:mouse|cursor|keyboard)\b.{0,15})\W*$");
}
/// They ask which model answers them.
pub fn asks_model(text: &str) -> bool {
    WHICH_MODEL.is_match(text.trim())
}
/// They want to use the mouse and the keyboard themselves while the task goes on.
pub fn wants_mouse(text: &str) -> bool {
    MOUSE_BACK.is_match(text.trim())
}
fn corrects(text: &str, command: &str) -> bool {
    interrupts(text, command) || interrupts(p!(r"(?i)^(?:(?:h+m+|mm+|ah|er|erm|oh|well|so)\b[,.\s]*)+").replace(text, "").trim(), command)
}
/// Goes on with the last thing they asked for, whatever that was: "no, the other one", "make it red", "and the date too".
pub fn follows(text: &str, command: &str) -> bool {
    let text = text.trim();
    if STOP.is_match(text) || AFTER.is_match(text) { return false }
    if corrects(text, command) { return true }
    let bare = LEAD.replace(text, "").into_owned();
    let bare = bare.trim_matches(|c: char| c.is_whitespace() || ",.!".contains(c));
    let order = ORDERS.replace(bare, "").into_owned();
    if LEANS.is_match(&order) { return true }
    let own = bare.ends_with('?') || TELLS.is_match(bare) || APART.is_match(&order) || SHOWS.is_match(bare);
    !own && ADDS_ON.is_match(text)
}

/// A question, or something to be shown: nothing that a running task could be told with it.
pub fn stands_alone(text: &str, command: &str) -> bool {
    let bare = LEAD.replace(text.trim(), "").into_owned();
    let bare = bare.trim_matches(|c: char| c.is_whitespace() || ",.!".contains(c));
    !bare.is_empty() && !belongs(text, command, true, false) && (asks(bare) || THE_TASK.is_match(bare) || shows(bare))
}
/// Said without the name right after something was done in a window behind theirs: about that, or about what is in front of them.
pub fn stays_there(text: &str) -> bool {
    let bare = LEAD.replace(text.trim(), "").trim().to_string();
    let order = ORDERS.replace(&bare, "").into_owned();
    !HERE.is_match(&order) && !asks(&bare) && !shows(&bare) && !p!(r"(?i)^(?:open|launch|start|play|pause|resume|skip|unmute|louder|quieter|search|google|look up|research|find out|remind|set (?:a|an) (?:timer|alarm|reminder)|wake me|remember|forget|switch to|go to|bring up|clear|erase|wipe)\b").is_match(&order)
}
/// Meant for the screen in front of them, or for no window at all: an app or a page to open, music, a reminder, something to be shown. Not "read me the total": that stands in the window it is about.
pub fn anywhere(text: &str) -> bool {
    let bare = LEAD.replace(text.trim(), "").trim().to_string();
    p!(r"(?i)^(?:open|launch|play|pause|resume|skip|mute|unmute|next (?:song|track)|previous (?:song|track)|(?:volume|sound|music|brightness)|turn (?:it |the |my )?(?:\w+ )?(?:up|down)|louder|quieter|search|google|look up|research|find out|remind|set (?:a|an) (?:timer|alarm|reminder)|wake me|switch to|go to|bring up)\b").is_match(&ORDERS.replace(&bare, "")) || shows(&bare)
}
/// To be drawn on their screen.
pub fn shows(text: &str) -> bool {
    SHOWS.is_match(LEAD.replace(text.trim(), "").trim())
}
/// A question, and no order that is put like one.
fn asks(bare: &str) -> bool {
    !ORDERS.is_match(bare) && !LEANS.is_match(bare) && (bare.ends_with('?') || TELLS.is_match(bare) || ASKS.is_match(bare) || QUESTION.is_match(bare))
}

/// While a task runs: whether these words are for it. command: all they asked it for so far. in_front: it works in the window in front of them.
/// straight_on: they were said right after the last ones, in the same breath.
pub fn belongs(text: &str, command: &str, in_front: bool, straight_on: bool) -> bool {
    let text = text.trim();
    if STOP.is_match(text) { return true }
    if AFTER.is_match(text) { return true }
    let bare = LEAD.replace(text, "").into_owned();
    let bare = bare.trim_matches(|c: char| c.is_whitespace() || ",.!".contains(c));
    if bare.is_empty() { return true }
    let order = ORDERS.replace(bare, "").into_owned();
    if asks(bare) || THE_TASK.is_match(bare) { return false } // also "wait, what does that button do"
    if !in_front && IN_FRONT.is_match(&order) { return false } // "undo", in the window they are in themselves
    if corrects(text, command) { return true }
    // a drawing it is making takes more of the same. A circle around something is for what they see, and that is another window when its own lies behind
    if SHOWS.is_match(bare) { return DRAWS.is_match(command) && (in_front || p!(r"(?i)^(?:draw|sketch)\b").is_match(&order)) }
    if TELLS.is_match(&order) { return false }
    if straight_on && ADDS_ON.is_match(text) { return true }
    if LEANS.is_match(&order) { return true }
    if APART.is_match(&order) { return false }
    IN_FRONT.is_match(&order) || ADDS_ON.is_match(text) || p!(r"(?i)\b(?:also|too|as well)\b").is_match(text)
}
