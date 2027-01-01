//! What Dive listens for in commands, in answers and on the screen, and a few fixed sentences to the model.
use std::sync::LazyLock;

use dive_words::pat::Pat;

macro_rules! pats {
    ($($(#[$m:meta])* $v:vis $name:ident = $p:expr;)*) => {$($(#[$m])* $v static $name: LazyLock<Pat> = LazyLock::new(|| Pat::new($p));)*};
}
pats! {
    /// One yes to these counts for the rest of the same kind in a command: forty mails go to the trash with one question.
    pub ONE_YES = r#"(?i)\b(?:trash|(?:recycle )?bin|deletes?|removes?|archives?)\b"#;
    pub EACH_YES = r#"(?i)\b(?:for good|permanent\w*|forever|undone|empt(?:y|ies)|sends?|pays?|buys?|orders?|purchases?|transfers?|posts?|publish\w*|accounts?)\b"#;
    pub RISKY = r#"(?i)\b(send|delete|remove|erase|discard|pay|buy|purchase|checkout|place order|order now|submit|post|publish|tweet|transfer|withdraw|uninstall|install|format|empty recycle bin|unsubscribe|deactivate|confirm|authorize|sign out|log out)\b"#;
    /// "Social post" is what a thing is called, and no button that posts
    pub NAMED = r#"(?i)^(?!(?:create|submit|publish|make|add|send|share|save|yes|ok|now|confirm|quick|and)\b)(?:[\w’'-]+\s+){1,3}(?:posts?|format|transfer)$"#;
    /// Harmless most of the time. A decision model looks at these again, see set_harmful. It can only add a question, never take one away
    pub MAY_COST = r#"(?i)\b(?:continue|proceed|next|accept|agree|yes|upgrade|subscribe|join|book|reserve|order|start (?:free )?trial|share|invite|archive|reset|clear|replace|overwrite|grant|allow|apply|update|merge|transfer|donate|activate|disable|turn off|finish|complete|end|leave|move to|restore|revoke|connect|link|empty|reply all|don.?t save|disarm|save changes|play for|turn on|switch off|allow all)\b"#;
    pub COSTLY_PLACE = r#"(?i)\b(?:permanently|erase|delete|cannot be undone|can.?t be undone|checkout|payment|billing|basket|cart|your order|subscription|account settings|security settings|bank\w*|paypal)\b"#;
    /// A button that sends what was written, and a field whose words go to people
    pub SENDS = r#"(?i)\A(?:send|reply|post|comment)(?: (?:message|now|reply|comment))?(?: \(.*\))?\z"#;
    pub TO_PEOPLE = r#"(?i)\b(?:message|reply|comment|chat|write (?:to|something|a)|say something)\b"#;
    /// They want to hear of it when something has happened, and nothing else
    pub ONLY_TELL = r#"(?i)\b(?:tell|let|notify|alert|warn|remind|inform|ping|say|shout|call|know|heads up)\b"#;
    /// It says that it keeps watching. Only a "when" does that
    pub PROMISES = r#"(?i)\bi(?:(?:'|’)?(?:ll|m)| will| am)(?: now| still| also)* (?:keep (?:\w+ing|an eye)|(?:be )?watch(?:ing)?|(?:be )?wait(?:ing)? for|(?:let you know|tell you) (?:when|once|as soon))\b|(?:^|[.!;,] )(?:(?:still|now) )?(?:watching|waiting) for\b(?! you)"#;
    /// One wait for two things of which the second comes and goes: "the export has finished and a slot appears"
    pub FIRST_THEN = r#"(?i)\b(?:finish\w*|done|complete[ds]?|ready|over|through|ends?|ended|closed?|loaded|arrived|100 ?%)\b.*\b(?:and|then)\b.*\b(?:appears?|appeared|shows?|shown|showing|comes? up|pops? up|visible|available|opens?|there)\b"#;
    /// The tool that was picked just before
    pub SHAPE_TOOL = r#"(?i)^click (ellipse|oval|circle|rectangle|square|diamond|triangle|star|polygon|frame)\b"#;
    /// Buttons that take back what they did when they are pressed again
    pub FLIPS = r#"(?i)^(?:un)?(?:star(?:red)?|pin(?:ned)?|like|favou?rite|bookmark|follow|mute|bold|italic|underline|strikethrough|upvote|downvote|heart|flag)\b(?:\W+\w+){0,2}\W*$"#;
    pub HANDS_IN = r"(?i)^(?:place|submit|complete|confirm|send|finish)(?: (?:and|the|my|your|&))* (?:order|request|booking|application|form|claim|invoice|payment|reservation|return)\b|^(?:check ?out|book now|order now|pay now|buy now)\b";
    pub ONLY_TELLS = r"(?i)^\W*(?:tell|let|notify|inform|say|show)\b";
    pub TELL_ME = r"(?i)\b(?:tell|let me|say|notify|warn|remind|alert|ping|shout|show|know|inform|heads.?up|give me a)\b";
    pub SAVES = r#"(?i)^(?:save|apply|ok|okay|finish|done|submit)\b"#;
    pub NOT_YET = r#"(?i)(?:^\W*(?:but|and)|(?<=\w)(?:[,.;!]+\s*(?:(?:but|and)\s+)?|\s+(?:but|and)\s+)|(?<=\w)[,.;!]+)\s*(?:please\s+)?(?:don't|do not|don’t|dont)\s+(?:send|post|submit)\s+(?:it|this|that)(?:\s+(?:yet|now|for now|just yet|off))?\W*$|(?<=\w)(?:[,.;]+\s*|\s+)(?:but|and)\s+hold off(?:\s+(?:on\s+)?sending(?:\s+it)?)?\W*$"#;
    pub REFUSES = r#"(?i)\b(?:can't|cannot|can’t|couldn't|couldn’t|unable|only control|only this pc|not able|don't have|not sure what|what do you mean|didn't catch)\b"#;
    pub GLOBAL_KEY = r#"(?i)win|play|track|volume|mute"#;
    /// somebody named in a message, as in "@sam"
    pub AT_NAME = r"(?:^|(?<=\s))@([\p{L}\d_][\p{L}\d_.\-]*)";
    /// they told it to say something to somebody, or to send what is written
    pub TELLS = r"(?i)\b(?:say|says|saying|tell|text|send|write|type|reply|respond|answer|message|dm|ping|tag|mention|ask|post)\b";
    /// Any word by which somebody may be told something, also without naming it: "offer to take that off him", "count me in", "I'm running late"
    pub TO_SOMEBODY = concat!(r"(?i)\b(?:say|says|saying|said|tell|text|send|sent|write|type|repl(?:y|ies)|respond|answer|messages?|dm|ping|poke|tag|mention|ask|post|know|invite|offer|remind|warn|apolog\w+|sorry|thank\w*|congrat\w*|wish|forward|share|e-?mail|mail|react|thumbs?|emojis?|heart|like|agree|accept|",
        r"decline|refuse|confirm|suggest|propose|promise|call|chase|nudge|check with|back to|explain|inform|notify|pass|shout|introduce|welcome|cheer|vote|poll|chats?|channel|thread|group|drop (?:him|her|them)|announce|quote|count (?:me|us)|sign (?:me|us)|i(?:'|’)?(?:m|ll| am| will| can| can't)|we(?:'|’)?(?:re|ll| are| will| can)|late|yes|no|okay to|hi|hello|bye)\b");
    pub SENDS_IT = r"(?i)\b(?:send|post|submit) (?:it|that|this|them|the message|my message)\b|\b(?:and|then|just) send\b|\b(?:hit|press) (?:send|enter)\b|^send\b";
    /// "say that in the chat": the words themselves came before
    pub SAYS_THAT = r"(?i)\b(?:say|write|type|put|post|text|tell|reply|answer|message)\b(?: \w+){0,2} (?:that|this|it|those words)(?=\s*(?:$|[.,!?]|(?:in|to|into|on|there|here|now|then|please|again|and|for me|exactly)\b))";
    /// Dive wanted to know what to write, in the line kept of its last answer
    pub WHAT_TO_SAY = r"(?is)\. You answered .*(?:\b(?:what|which words|how)\b[^.?!]*\b(?:say|write|send|type|reply|answer|post|tell|ask|message|text|put|ping)\b[^.?!]*\?|\b(?:tell|give) me (?:what|the (?:\w+ )?(?:words|text|message))\b[^?!]*)\W*$";
    /// "fix it and then send": the sending itself was ordered, whoever chose the words
    pub SEND_ORDER = r#"(?i)\b(?:send|post|submit) (?:it|that|this|them|the message|my message)\b|\b(?:and|then|just) send\b|\b(?:hit|press|click)(?: on)?(?: the)? (?:send|enter)\b|^\W*send(?: now)?\W*$"#;
    /// Programs and pages where they talk to a machine of their own, and where nobody else reads it
    /// programs that play with the space bar what is open in them, and do not know the play key of the keyboard: that one would start some other player
    pub EDITOR = r#"(?i)^(?:adobe (?:premiere|audition|after)|afterfx|resolve|davinci|vegas|capcut|audacity|reaper|ableton|fl64|shotcut|kdenlive|filmora|bandlab|cubase|studio one|logic)"#;
    pub ASSISTANT = r#"(?i)^(?:t3.?code\b.*|claude|chatgpt|codex|cursor|copilot|windsurf|lm.?studio)$"#;
    pub ASSISTANT_PAGE = r#"(?i)\b(?:t3 ?code|chatgpt|claude|codex|gemini|perplexity|grok|copilot|deepseek)\s*(?:[-—|][^-—|]{2,40}){0,2}$"#;
    pub WITH_PEOPLE = r#"(?i)discord|legcord|slack|whatsapp|telegram|signal|messenger|teams|outlook|mail|inbox|thunderbird|instagram|reddit|twitter|facebook|linkedin|github|forum"#;
    /// A second press of these would do it twice when the first one was only slow
    pub TWICE_IS_TWO = r#"(?i)\b(?:add|create|new|next|continue|submit|duplicate|copy|paste|book|start|stop|run|play|pause|resume|toggle|mute|unmute|deafen|undeafen|undo|redo|call|join|leave|disconnect|skip|previous|back|forward|record|like|vote|record|insert|increase|decrease|plus|minus|up|down|on|off|close|refresh|reload)\b|[+−]"#;
    pub PINGS = r"(?i)\b(?:ping|tag|mention|@)\b";
    pub MESSAGING = r#"(?i)discord|legcord|slack|whatsapp|telegram|signal|messenger|teams|outlook|gmail|inbox|messages|thunderbird|instagram|chatgpt|claude|t3code"#;
    pub BROWSERS = r#"(?i)^(?:chrome|msedge|firefox|brave|opera|vivaldi|zen|librewolf|waterfox|arc|thorium|chromium|safari|google chrome|microsoft edge|orion|duckduckgo)(?:\.exe)?\b"#;
    /// They mean a text from before, without its name perhaps.
    pub REOPENS = r#"(?i)\b(?:re-?open|open|pull up|bring (?:up|back)|get back to|go back to|back to|find|show me|continue|keep going (?:on|with)|where(?:'s| is))\b.*\b(?:doc|docs|document|file|note|notes|text|draft|list|ideas?|plan|paper|script|story|essay|(?:we|i) (?:were|was|had|did|wrote|made|worked))\b"#;
    pub TERMINALS = r#"(?i)^(windowsterminal|cmd|powershell|pwsh|conhost|openconsole|wezterm-gui|alacritty|mintty|wsl|ubuntu|terminal|iterm2?|warp|kitty|ghostty|wezterm|hyper|tabby)$"#;
    pub PRESS = r#"^(?:click|press|hit|tap|select|choose)(?: on)?(?: the)? (.+?)(?: (?:button|link|tab|checkbox|box|option|menu))?$"#;
    pub LOOKS = r#"(?i)\b(?:this|that|these|those|here|looking|screen|monitor|what|what's|which|who|why|how|where|read|see|look|watch|picture|image|photo|video|icon|colou?r|summari[sz]e|explain|describe|draw|drag|chart|map|game|left|right|top|bottom|corner|says?|(?:first|second|third|last) (?:one|result|video|image|picture))\b"#;
    /// What they ask for can be words alone
    pub WANTS_WORDS = r"(?i)\b(?:tell|say|read|explain|describe|summar\w+|check|look|find|search|show|ask|answer|see|hear|why|what|which|how|who|when|where|whether|if|help|give|translate|think|guess|name|list|count|remember|remind|compare|suggest|recommend|draw|circle|mark|point|highlight)\b";
    /// It says that it is not able to, and not that it did not understand
    pub UNTRIED = r#"(?i)\bI(?:'m| am)? (?:can't|cannot|can’t|can not|couldn't|couldn’t|unable|not able)\b(?! (?:tell|hear|make out|understand))"#;
    pub CANNOT_SEE = r#"(?i)\b(?:can't|cannot|can not|couldn't|don't|do not|unable to|not able to)\b.{0,30}\b(?:see|read|view|find|tell what)\b|\bnot visible\b|\bshould I look\b"#;
    /// "I'd open Pipeline first": what is in the way is something it can do itself
    /// What somebody wrote, as they retell it: "someone's looking for the drill, tell them it's in the blue cabinet".
    pub SOMEBODY = r#"(?i)(?<!\badd )(?<!\binvite )(?<!\bcreate )(?<!\bfind )\b(?:some(?:body|one)|any(?:body|one)|whoever|the (?:person|one|guy|girl|woman|man|lady) who|a (?:guy|girl|woman|man|client|customer))\b(?:(?:'|’)?s| is| are| was| has| over there)*\b[^.?!]*?\b(?:ask\w*|look(?:s|ing|ed)? for|want\w*|need\w*|giv\w*|offer\w*|sell\w*|stuck|post\w*|wonder\w*|said|says|wrote|complain\w*)\b"#;
    /// They ask why two totals are not the same.
    pub WHY_OUT = r#"(?i)\bwhy\b.*\b(?:out|off|wrong|short|over|under|differ\w*|not (?:match|balance|agree|add up)\w*|n(?:'|’)t (?:match|balance|add up|tally|agree)|unbalanced)\b|\b(?:won|does|do|is|did|are)n(?:'|’)?t (?:match|balance|add up|tally|agree)\b|\b(?:where|what)(?:'|’)?s? (?:is |are |does |did )?the (?:difference|gap)\b"#;
    pub DEFERS = r#"(?i)\bI(?:'|’)?(?:d| would| need to| have to|(?:'|’)?ll need to)\s+(?:first\s+|have to\s+|need to\s+)?(?:open|click|right-click|go to|look|scroll|search|switch|check|choose|select|start|use|try|press|find|read|see|know|pull up)\b|\bplease (?:open|click|go to|scroll|search|switch|choose|select|pick|set|press|find|drag)\b|\b(?:open|show me|bring up|go to|switch to|pull up|scroll to|select)\b[^.?!]{1,60}\bso (?:that )?I can\b|(?:^|[.;:]\s+)(?:now |then |please )?(?:check|verify|double-check|compare|look at) (?:the |your |that |if )?\w+(?: \w+){0,5}\.?$|^(?!.*\balready\b).*\b(?:(?:so |and )nothing (?:has |was )?(?:changed|happened|moved|done)|(?:click|drag|key|step|press)(?: \w+){0,3} (?:missed|hit|landed (?:on|in|outside)|did nothing|had no effect|(?:didn|hasn)(?:'|’)?t (?:work\w*|land\w*|take\w*)))\b|\bI(?:'|’)?(?:m| am) (?:stopping (?:here|there|now)|giving up)\b|\bI(?:'|’)?(?:ll| will) (?:stop here|leave it (?:there|at that))\b"#;
    /// "The menu isn't open", "I can't find it"
    /// It hands an instruction back with a question, or says that something lacks what they ask for.
    pub ASKS_BACK = r#"(?i)\?\W*$|\b(?:which|do you mean|want me to|should I|shall I|can you)\b[^?]*\?|\bsay (?:“|”|"|')(?:send|yes|go|do|submit|confirm|ok)\b|\b(?:confirm and I|I still need|tell me (?:which|what|where)|let me know (?:which|what|where))\b"#;
    pub LACKS = r#"(?i)\b(?:do(?:es)?(?:n(?:'|’)t| not) (?:split|show|have|list|say|break|include|contain|offer|support)|ha(?:s|ve) no|there(?:'|’)?(?:s| is| are) no (?:way|field|option|button|place|breakdown|column)|won(?:'|’)t (?:switch|take|open|change|let)|can(?:'|’)?t (?:edit|change|set|open|tell))\b"#;
    pub OPENS_NEW = r#"(?i)^(?:\W*)(?:new|create|compose|open|start)\b"#;
    pub FELL_SHORT = r#"(?i)\b(?:did|does|has|have|would)(?:n(?:'|’)t| not) (?:actually )?(?:open|work|change|do anything|go through|respond|react|appear|show up|load|take)(?:ed)?\b"#;
    pub NOT_THERE = r#"(?i)\b(?:is|are)(?:n(?:'|’)t| not)\s+(?:currently |yet )?(?:open|shown|showing|visible|on (?:the|this) screen|in view)\b|\bcan(?:'|’)?t (?:see|find)\b"#;
    pub ELSEWHERE = r#"(?i)\b(?:stream\w*|cent(?:er|re)|middle|monitors?|screens?|popp\w*|other window)\b"#;
    pub CLEAR = r#"^(?:(?:clear|close|remove|erase|hide|delete|wipe|dismiss|get rid of|take away|take off|move away|put away)(?: all| everything)?(?: of)?(?: the| those| these| your| my| that| this)* (?:drawings?|sketch|diagrams?|charts?|graphs?|cards?|answer|picture|visuals?|circles?|marks?|markings?|annotations?|arrows?|highlights?|ink|labels?|lines?|screen|everything you drew)(?: (?:on|from|off) (?:the|my) screen)?|(?:move|take|put|get|clear|wipe) (?:(?:it|that|this|them|those|these|everything|it all|that thing)|(?:the|that|this|those|your) (?:drawings?|sketch|diagrams?|charts?|graphs?|cards?|answer|picture|visuals?|circles?|marks?|markings?|annotations?|arrows?|highlights?|ink|labels?|lines?|screen|everything you drew)) (?:away|off|down|out of (?:the|my) way)(?: (?:of )?(?:the|my) screen)?|(?:close|hide|clear|dismiss|wipe|get rid of) (?:it|that|this|them|those|these|everything|it all|that thing)|(?:i'm|i am|we're) (?:done|finished)(?: (?:with|looking at) (?:(?:it|that|this|them|those|these|everything|it all|that thing)|(?:the|that|this|those|your) (?:drawings?|sketch|diagrams?|charts?|graphs?|cards?|answer|picture|visuals?|circles?|marks?|markings?|annotations?|arrows?|highlights?|ink|labels?|lines?|screen|everything you drew)))?|i (?:don't|do not) need (?:(?:it|that|this|them|those|these|everything|it all|that thing)|(?:the|that|this|those) (?:drawings?|sketch|diagrams?|charts?|graphs?|cards?|answer|picture|visuals?|circles?|marks?|markings?|annotations?|arrows?|highlights?|ink|labels?|lines?|screen|everything you drew)) any ?more)$"#;
    /// Said plainly enough to start at once. "Research this" needs the model, which knows what "this" is.
    pub RESEARCH = r#"(?is)^(?:(?:okay|ok|so|now|please|can you|could you|would you|will you|i want you to|i need you to|i'd like you to|go|and)[, ]+)*(?:do (?:some |a bit of |more |deep |proper )*research (?:on|about|into)|research)\s+(?P<q>(?!(?:this|that|it|these|those|them|him|her|more|again|the (?:same|first|second|third|last|other|next)|folder|file|paper|tab|doc\w*)\b).+)$"#;
    pub ALSO_RESEARCH = r#"(?i)\b(?:compile|findings?|diagram|charts?|visual\w*|report|sources?|summar\w+|compare|include|focus|cover|explain|studies|everything (?:in|into) one)\b"#;
    pub DRAW_THERE = r#"(?i)\b(?:excali ?\w*|excalidraw|tl ?draw|whiteboard)\b|\b(?:draw|put|show)\b[^.?!]{0,40}\bon (?:my|the) screen\b"#;
    /// an action that points into the latest picture or list
    pub PLACED = r#""(?:id|x|y|id2|x2|y2|path|points|at|items)":"#;
    /// "Starting a new game to reach 256": what it is about to do, which is no answer and does not end a task
    pub ANNOUNCES = r#"(?i)^(?:(?:ok(?:ay)?|sure|alright|all right|got it|on it|now)[,.! ]+)*(?:(?:i(?:'|’)ll|i will)(?! (?:leave|keep|wait|not|stay|skip|drop))|let me|i(?:'|’)m (?:going|about|now|starting|trying|working|playing)|(?:starting|attempting|trying|working on|playing|opening|searching|looking|loading|creating|checking|finding|getting|moving|writing|setting|switching|closing|going|clicking|continuing|beginning|launching)\b(?!(?: \w+){0,3} (?:is|was|works?|takes?|needs?|costs?)\b))"#;
    /// "Done.", "Opened Mira's chat.": they saw that, or it is not true because nothing ran
    pub CLAIMS = r#"(?i)^(?:(?:ok(?:ay)?|sure|all)[,.! ]+)*(?:done|finished|got it|(?:i(?:'|’)?(?:ve)? )?(?:opened|clicked|typed|closed|sent|saved|switched|moved|deleted|set|turned|pressed|wrote|added|selected|cleared|scrolled|played|started)\b)(?!.*\b(?:but|not|except|however|couldn|didn|can)\b)(?:\W+[\w'’-]+){0,9}\W*$"#;
    pub GOAL = r#"(?i)\b(?:try (?:to|and) (?:get|reach|win|beat|score|make|finish|eat|clear)|(?:get|reach|score|make|beat|collect|eat)\b[^.?!]{0,40}\b(?:\d+|ten|twelve|twenty|thirty|forty|fifty|hundred|thousand|points?|score|level|round|high ?score|wins?)|until|keep (?:going|playing|trying)|win\b|play (?:the |this |a |one |it|against )?(?:game|round|level|match|snake|chess|\d+))\b"#;
    /// It asks whether to do what it was asked to do. What reaches others or costs something is a real question
    pub MAY_I_GO_ON = r#"(?i)^(?!.*\b(?:send|post|publish|submit|buy|pay|order|delete|remove|install|sign|password|which|what|who|instead)\b).*\b(?:keep (?:going|at it)|go on|carry on|continue|do the (?:rest|others?|next)|finish (?:it|them|the (?:rest|others?))|move on to the next|start (?:on )?the next)\b[^?]*\?\W*$"#;
    /// It stops to report although something is left
    pub SOME_LEFT = r#"(?i)\b(?:next,? i(?:'|’)?(?:ll| will)|(?:then|now) i(?:'|’)?(?:ll| will)|i(?:'|’)?(?:ll| will) (?:now|then|next)|still (?:needs?|left|open|to (?:do|go)|ha(?:s|ve) to)|(?:is|are) (?:still )?left|left to do|remain(?:s|ing)?|not (?:yet )?(?:done|finished|started|complete)(?: yet)?|say (?:“|")?(?:continue|go on|keep going))\b"#;
    /// Only they can go on from here
    /// A stronger model could not do it either
    pub ONLY_THEY = r#"(?i)\b(?:passwords?|sign(?:ed)?[- ]?in|log(?:ged)?[- ]?in|captcha|verif\w+|codes?|locked|not allowed|permission|administrator|your (?:yes|okay|ok)|without asking|offline|internet)\b"#;
    pub MAY_I = r#"(?i)^(?!.*\b(?:which|what|who|whom|whose|where|when|instead|passwords?|sign[- ]?in)\b).*(?:\b(?:shall|should|may|can|could) i\b|\bwant me to\b|\b(?:ready|ok(?:ay)?|good|fine|all ?right) to\b|\b(?:is|are) (?:this|that|it|these|the \w+(?: \w+)?) (?:ok(?:ay)?|good|fine|all ?right|right)\b|\b(?:does|do) (?:this|that|it|these) (?:look|sound|work)\b|\bgo ahead\b|\b(?:send|delete|remove|post) (?:it|this|that|them)\b)[^?]*\?\W*$"#;
    pub NEEDS_THEM = r#"(?i)\b(?:passwords?|sign(?:ed)?[- ]?in|log(?:ged)?[- ]?in|captcha|verif\w+|codes?|you (?:need|have) to|you(?:'|’)?ll need|your turn|can(?:'|’)?t|cannot|couldn(?:'|’)?t|won(?:'|’)?t|blocked|locked|not allowed|no way)\b"#;
    /// said in the middle of a request
    pub TURNS = r#"(?i)\w+(?:\W+\w+){3,}?\W+(?:and |and then |then )?((?:yeah|yeah no|no yeah|hi|hello|hey|sorry|babe|mom|dad|dude|bro|guys|oh(?!\W+(?:oh|zero|one|two|three|four|five|six|seven|eight|nine|\d))|anyway)\b(?:\W+\w+){2,})"#;
    /// "tell Sam on Relay" and then "yeah I've got five minutes": the words belong to the message
    pub BEGINS_A_MESSAGE = r#"(?i)\b(?:tell|reply|respond|answer|message|text|write|say|saying|ask|post|comment)\b(?:\W+[\w'’-]+){0,5}\W*$"#;
    pub VISUAL = r#"(?i)\b(?:visuali[sz]\w*|draw|diagram|chart|graph|sketch|picture|illustrat\w*|show me how|map out)\b"#;
    /// The page itself is wanted, and not only what it says.
    pub WANTS_PAGE = r"(?i)\b(?:open|google|bing|browser|search (?:for|the web|google|online)|go to|pull up|bring up|(?:web ?)?(?:site|page)|tab|results?)\b";
    pub ONE_FACT = r#"(?i)\b(?:how (?:many|much|long|far|old|tall|big|high|hot|cold|fast)|what(?:'|’)?s|what (?:is|are|was|were|does)|who|when|where)\b"#;
    pub IN_DEPTH = r#"(?i)\b(?:research\w*|look(?:ing)? into|reports?|compil\w+|compar\w+|sources?|stud(?:y|ies)|evidence|thorough\w*|properly|in[- ]depth|deep\w*|everything|find out|investigat\w+|pros and cons|best|reviews?|articles?|papers?|effects?|risks?|safe)\b"#;
    pub POINTS = r#"(?i)\b(?:this|that|these|those|here|it|one|selected|highlighted)\b"#;
    /// Once more, and not because it went wrong: that is "try again".
    pub ONCE_MORE = r"(?i)^(?:(?:okay|ok|um|uh|hey|dive|and|so|now|please|can you|could you)[, ]+)*(?:do (?:it |that |this |the same )?)?(?:again|once more|one more time)(?:[, ]+please)?\W*$";
    // "in the same thread" says where, and "the same size" how: neither asks for the last thing once more
    pub AGAIN = r#"(?i)\b(?:again|once more|(?<!in the )(?<!on the )(?<!at the )(?<!from the )(?<!into the )same(?!\s+(?:thread|chat|channel|conversation|message|group|folder|place|spot|page|tab|window|app|file|document|doc|note|list|row|column|line|sheet|size|colou?r|font|style|time|day|date|week|month|person|people)\b))\b"#;
    /// "ugh, this form again" asks for nothing to be done once more
    pub TAKES_BACK = r#"(?i)^(?:(?:oh|no|nope|okay|ok|um|uh|hey|dive|well|and|so|now|please|actually|wait|sorry|can you|could you|just)[, ]+)*(clear|delete|remove|erase|wipe|empty|undo|close|hide|minimi[sz]e|reset|take|put|turn|switch|get rid of|bring)\b.*\b(?:again|back)\b"#;
    pub COMPLAINS = r#"(?i)^(?:(?:oh|ugh|argh|urgh|god|man|damn|great|wow|okay|so|and|well|not|no)[, ]+)*(?:(?:not )?(?:this|that|these|those)\b(?: \w+){0,3} again\W*$|(?:it|he|she|they|i|we|this|that|there)(?:'s|'re|'m| is| are| was| did| has| keeps?| crashed| broke| forgot| went)\b.* again\W*$|(?:ugh|argh|urgh|damn|oh no)\b)"#;
    /// What was done last did not do what they wanted, and they want that still
    pub FAILED = r#"(?i)^(?:(?:oh|ugh|no|nope|nah|okay|ok|but|um|uh|hey|dive|well|still|and|so)[, ]+)*(?:(?:please )?(?:try|do) (?:it |that |this )?(?:again|once more|another way|differently)\b|(?:it|that|this) (?:still )?(?:did ?n[o'’]?t|does ?n[o'’]?t|did not|does not|is ?n[o'’]?t) (?:work|do (?:it|anything|that)|click|open|go|happen|change|send|move|right|it)|(?:nothing|not a thing) (?:happened|changed|happens)|you (?:still )?(?:did ?n[o'’]?t|did not|missed|clicked the wrong|got the wrong|have ?n[o'’]?t)\b|(?:that'?s |that’s |that is |it's |it is )?(?:not (?:that|it|the one|right|what i (?:meant|said|asked|wanted))|wrong(?: one| person| button| window| screen| place)?)\b|i (?:did ?n[o'’]?t|did not) mean (?:that|this|it)\b|not working\b)"#;
    /// they are in a call, and mean what is in it
    pub CALL = r#"(?i)\b(?:(?:voice|video|group|phone)[ -]?(?:call|chat|channel)s?|calls?|v\.? ?c\.?|webcams?|cameras?|grid|tiles?|meeting|huddle)\b"#;
    /// the title of a window in which people call each other
    pub CALLS_IN = r#"(?i)\b(?:discord|zoom|teams|google meet|meet -|slack|skype|webex|whatsapp|telegram|signal|messenger|facetime)\b"#;
    /// an order to go to one thing: the thing is in the group
    pub GO_AT = r#"(?i)\b(?:click|press|tap|hit|select|choose|pick|open|join|watch|show|find|hover|circle|mark|point|mute|unmute|check)\b(?: (?:on|at|to|me|into|in))*\s+(?P<what>.+)$"#;
    /// titles from before a page has its own
    pub LOADING = r#"(?i)^(?:loading|new tab|untitled|about:blank|connecting|https?:|[\w-]+(?:\.[\w-]+)+(?:/\S*)?(?: [-—]|$))"#;
    pub PUTS_IN = r#"(?i)\b(?:implement|incorporate|include|drop|put|write|jot|note|get|work|fit)\b.{0,80}?\b(?:in|into|inside|onto|down|to (?:the|my|that|this))\b"#;
    pub REWRITES = r#"(?i)(?<!not )(?<!n't )(?<!n’t )(?<!don’t )\b(?:replace|rewrite|rephrase|reword|instead|start over|from scratch|overwrite|shorten|shorter|translate|clean up|tidy|sort|reorder|clear|delete|remove|correct|fix|change)\b"#;
    pub ADDING = r#"(?i)\b(?:add|append|also|too|more|after|before|end|behind|next to|continue|insert|and then)\b"#;
}
/// The same for the words they have selected.
pub(crate) static SELECTED: LazyLock<Vec<(Pat, &'static str)>> = LazyLock::new(|| vec![
    (Pat::new(r#"^(?:make (?:this|that|it) )?bold(?: this| that| it)?$"#), "ctrl+b"),
    (Pat::new(r#"^(?:make (?:this|that|it) italics?|italic|italici[sz]e (?:this|that|it))$"#), "ctrl+i"),
    (Pat::new(r#"^underline(?: this| that| it)?$"#), "ctrl+u"),
]);
/// The same for the page of a browser. Elsewhere these keys may mean something else: in Excel they put in cells.
pub(crate) static ON_A_PAGE: LazyLock<Vec<(Pat, &'static str, usize)>> = LazyLock::new(|| vec![
    (Pat::new(r#"^(?:zoom in|make (?:the )?(?:text|page|everything) (?:bigger|larger))$"#), "ctrl+plus", 2),
    (Pat::new(r#"^(?:zoom out|make (?:the )?(?:text|page|everything) smaller)$"#), "ctrl+minus", 2),
    (Pat::new(r#"^(?:reset (?:the )?zoom|(?:normal|actual) size)$"#), "ctrl+0", 1),
]);
/// Pages with a drawing board or a map of their own, which zoom by themselves.
pub(crate) static ZOOMS_ITSELF: LazyLock<Pat> = LazyLock::new(|| Pat::new(r#"(?i)\b(?:maps?|earth|figma|figjam|miro|canva|excalidraw|tldraw|lucid\w*|photopea|sheets?|excel|docs|word|slides|powerpoint|onshape|tinkercad)\b"#));
/// What is said, and the keys for it.
pub(crate) static FAST: LazyLock<Vec<(Pat, &'static [&'static str])>> = LazyLock::new(|| vec![
    (Pat::new(r#"^(?:(?:open |go to |make )?(?:a )?new tab)$"#), &["ctrl+t"]),
    (Pat::new(r#"^(?:close (?:this |the )?tab)$"#), &["ctrl+w"]),
    (Pat::new(r#"^(?:(?:reopen|restore) (?:the )?(?:last |closed )*tab)$"#), &["ctrl+shift+t"]),
    (Pat::new(r#"^(?:next tab)$"#), &["ctrl+tab"]),
    (Pat::new(r#"^(?:(?:previous|last) tab)$"#), &["ctrl+shift+tab"]),
    (Pat::new(r#"^(?:go back|back)$"#), &["alt+left"]),
    (Pat::new(r#"^(?:go forward)$"#), &["alt+right"]),
    (Pat::new(r#"^(?:refresh|reload(?: the page)?)$"#), &["f5"]),
    (Pat::new(r#"^(?:undo(?: that)?)$"#), &["ctrl+z"]),
    (Pat::new(r#"^(?:redo(?: that)?)$"#), &["ctrl+y"]),
    (Pat::new(r#"^(?:copy(?: that| this)?)$"#), &["ctrl+c"]),
    (Pat::new(r#"^(?:paste(?: that| this| it)?)$"#), &["ctrl+v"]),
    (Pat::new(r#"^(?:select (?:all|everything))$"#), &["ctrl+a"]),
    (Pat::new(r#"^(?:save(?: this| it| that)?)$"#), &["ctrl+s"]),
    (Pat::new(r#"^(?:(?:play|pause|resume)(?: the)?(?: music| song| video)?)$"#), &["playpause"]),
    (Pat::new(r#"^(?:(?:next|skip)(?: this| the)? (?:song|track)|skip)$"#), &["nexttrack"]),
    (Pat::new(r#"^(?:(?:previous|last) (?:song|track))$"#), &["prevtrack"]),
    (Pat::new(r#"^(?:(?:turn (?:the )?)?volume up|turn it up|louder)$"#), &["volumeup", "volumeup", "volumeup", "volumeup", "volumeup"]),
    (Pat::new(r#"^(?:(?:turn (?:the )?)?volume down|turn it down|quieter)$"#), &["volumedown", "volumedown", "volumedown", "volumedown", "volumedown"]),
    (Pat::new(r#"^(?:(?:un)?mute(?: it)?)$"#), &["mute"]),
    (Pat::new(r#"^(?:minimi[sz]e(?: this| the)?(?: window)?)$"#), &["win+down"]),
    (Pat::new(r#"^(?:maximi[sz]e(?: this| the)?(?: window)?)$"#), &["win+up"]),
    (Pat::new(r#"^(?:(?:show (?:me )?the )?desktop)$"#), &["win+d"]),
]);

pub const CHECK: &str = "Look at the screen as it is now, before they hear that it is done. They asked: {asked}. These steps ran: {ran}. Check every part of what they asked against what the screen shows, read off, not remembered: which app, chat, person, row or layer, and which value. If a part is somewhere else now, open it and look. When every part is there and nothing is left half open, reply done. Otherwise put just the missing or wrong part right, then look again. What already went out or was added stays: never send, add or switch the same thing twice.";
/// The same for a small model, whose message begins with the command and the steps anyway. With the long one it did everything once more
pub const CHECK_SHORT: &str = "These steps are meant to be all of it. Compare the screen with what they asked for, part by part: is each thing there, in the right place, with the right value, and saved? Clicking something only selects it. If a part is missing or wrong, take only the steps for that part. If all of it is there, reply done.";
pub const NOBODY_ASKED: &str = "Nothing was sent, because they did not ask to tell anybody anything. Take what you wrote out of the message field again, and do only what they did ask for. If their words do mean that somebody is to be told this, press it again";
pub const AMISS: &str = "What you did last did not do what they wanted, so it was the wrong thing or the wrong place. Their request still stands: {wanted}. You did: {ran}. Do not take those steps again, and do not only undo them. Find what they really mean: look at every screen, take the words as they may have been misheard, and think of where that person or thing is right now, such as in the call they are in. Then do it another way, now";
pub const NOT_OPENED: &str = "After the last click the same controls are there as before, so what it was to open may not be open. Look whether it is before you write anything. If it is not, click it once more. ";
pub const NOTHING_CAME: &str = "The last click changed nothing on the screen, so it missed or was not enough. Find the right place, or another way: a double click, a right click, the name in a list, the other screen. ";
pub const STILL_THERE: &str = "The message is still in its field, so it has not gone out, also after another try. Press the button that sends it, where it is now, or look for what is in the way. ";
pub const OTHER_WAY: &str = "You are going round in circles, so stop doing what you did. These steps did not get there: {ran}. Take a completely different way now: a shortcut key, the menu of the app, a right click, its search, the address of the page, the other screen, or closing and opening it again. Do not tell them that it does not work before two such ways have failed";
pub const YOURS: &str = "That is yours to do: you have the whole PC. Open it, scroll, search, right-click or hover until you have it, and then do what they asked. Say something only when it is done, or when you have tried and there is truly no way";
pub const ASK_LESS: &str = "Do not hand it back yet. What you ask is usually on this PC: open each person, chat, row or layer that fits and see which one their words are about, look in the other tabs, filters and menus, and take what fits best. For the last step that sends, buys or deletes, write that action with its risk, and Dive asks them itself. Ask only if a wrong guess would do harm and nothing here tells you";
pub const DO_IT: &str = "You know what is most likely meant, so do that now instead of asking. If it was not, they say so, and it is put back in a moment. For the last step that sends, buys or deletes, write that action with its risk, and Dive asks them itself";
pub const HARD_TO_HEAR: &str = "It was hard to hear, so each hearing is wrong in places. Find the one request that sounds like all of them and that somebody would make with what is on this screen, and carry that out. A number they do not agree on is the one that makes sense next to what is there now. Is there no such request, do nothing, and say in one short line which part you did not catch";
pub const ACT_THEN: &str = "They did not ask to be told about it, but to get it. Send the same when again, with what they want done in \"then\", in their own words";
pub const COMPARE: &str = "Not sent yet, because it cannot be taken back. They said: {asked}. Go through it word by word and compare it with what is filled in now, also on the steps before this one: who, what, how many, which day, which number, and how it is delivered or paid. Whatever is missing or different, put right first, with Back if it is on an earlier step. Is all of it there, send the same click again";
pub const WAIT_TWICE: &str = "Those are two waits, one after the other, and the second thing may be gone again before both are seen together. Send when for the first alone, and put the rest into then in their words, starting with \"as soon as\"";
pub const WAITS: &str = "You are waiting for something. In between two looks you miss what shows for a moment, so do not go on like this: send when, with the thing you wait for in \"if\", a word of it in \"shows\", and in \"then\" what they want done with it, in their words. Dive looks several times a second and does it at once";
pub const GO_NOW: &str = "You have waited: the screen has changed or is ready. Look at it and do what they asked now. They have not heard your last line";
pub const NOBODY_WATCHES: &str = "Nothing is watching yet, so that would not come true. Send when for what you are waiting for, with what to do then in their words";
pub const LOOK_FURTHER: &str = "Before you tell them that, make sure: a filter or dropdown, another tab, the menu of a right click, a hover over the row or message, or opening the item often has it. Try the likeliest ones now and finish what they asked. If it truly is not there, say so";
pub const CHECK_SUMS: &str = "Check it before they hear it. Add up the amounts of all the causes you named, each with its sign. If they do not give the whole difference to the cent, something is missing: a line that only one side has, a line that is in there twice, an amount with swapped digits. Look for it in the list, then give the whole answer, with every cause and its amount. They have not heard the first one, so do not mention it";
pub const TRIED_NOTHING: &str = "You have hardly tried. Open the thing or the person they are talking about, with a click on the name or a right-click for its menu, and look at what is in it. Things about people, such as calls and notes, are often on the page of that person or company. Then do what they asked";
pub const STILL: &str = "\nStill talking.";
/// Working without the mouse, see beside.rs of the desk.
pub const ASIDE: &str = "\nThey have the mouse and the keyboard themselves now. You go on without them in your own window, also while another one lies over it: every action works as before and disturbs nobody. Choose from a dropdown with set. If dragging something on a web page changes nothing, use its menu or its keys instead.";
/// Their window shows the screen of another computer, see beside.rs of the desk.
pub const DISTANT: &str = "\nThis window shows another computer, and what they ask for here is about that one. Only click, drag, scroll, key and type reach it, by x and y in the screenshot. open, url, focus, set, run, paste and find work on their own computer and not on that one, so to start something there, click its Start button or its icon in the picture and type the name. Keys with Windows and alt+tab stay on their own computer. It takes the real mouse and keyboard, so they have to keep their hands off while you work.";
pub const TAKEN: &str = "They are working in that window themselves right now, and did not ask for anything in it. Leave it alone and go on in the others. If it cannot be done without it, say in one short line what you need from it";
/// A password manager is in front.
pub const GUARDED: &str = "\nThis window holds passwords, so Dive shows you none of what is written in it: it is gray in the screenshot. That is on purpose, so look for no way around it. Press what they name in it, and leave reading and typing passwords to them";
/// Keys that work on a locked screen too.
pub const SOUND: [&str; 6] = ["playpause", "nexttrack", "prevtrack", "mute", "volumedown", "volumeup"];
/// What is said to an order while the screen is locked, without asking a model.
pub const LOCKED: &str = "The screen is locked. Unlock it and ask me again";
pub const BEHIND_LOCK: &str = "The screen is locked, so you see nothing of what they work with, and cannot press, type or open anything. Answer what can be answered without that. For the rest say in one short line that they have to unlock it first. Do not wait for it with when.";
pub const NOT_NAMED: &str = "They did not say your name.";
/// Between two ways the same words were heard.
pub const OR: &str = " / ";
pub const SAID_NOTHING: &str = "You did nothing and said nothing. If they turned something down or are closing the talk, reply ignore. If they are talking with you, answer with one say and no other action. Carry something out only if these very words tell you to.";
pub const NOTHING_RAN: &str = "Nothing ran for this command, and it was very likely meant for you. If they are only talking with you, answer with one say. Otherwise carry it out now. \"Again\" and \"that\" mean what was done last, so do those steps again. If it is already the way they want it, or cannot be done, tell them so in one short say. Only if they were clearly talking to someone else, reply ignore.";
pub const OPEN_ALREADY: &str = "That app was already open, so you switched to its window. Look at what is in it, then continue. Never type into existing work: new writing goes in a new tab or document, usually ctrl+n or ctrl+t.";
pub const ORDERED_IT: &str = "Do not ask that. They have ordered it, and their order is the yes. Do it now, with the words you find best where they gave none, and add its risk to the step that sends or deletes: Dive asks them itself when that is needed";
pub const GO_ON: &str = "Yes, go on. They asked for all of it, so do not ask that again and do not stop to report. Work until every part is done, then say it in one short line. Stop earlier only for something that only they can give, such as a password";
pub const FLIPPED: &str = "Look for its effect, also in the list or on the thing itself. If it really changed nothing, press it once more";
pub const SENT_ALREADY: &str = "exactly this went out in this conversation a moment ago. The field is empty because it was sent, so it is not written again. Look for it at the end of the conversation, and scroll down if it is not there";
pub const SAME_AGAIN: &str = "You have done exactly this from exactly this screen before, and it changed nothing. Do it another way: another control, a key, scrolling, or going back a step. To wait for something, use when. If there is no way, say in one short line what is in the way.";
pub const ONLY_NUMBERS: &str = "You have done this many times, and only numbers on the screen changed. If that is what they want, go on, with repeat for many at once. If not, do it another way.";
