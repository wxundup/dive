//! The instructions, whole and in parts. Claude and the large models on the web get all of them: they hold them without trouble, and shorter ones made Haiku worse
//! without making it faster (28 of 46 tasks in place of 35). A small model on the user's own computer loses the thread in so much text and needs seconds to read it.
//! It begins with a short core, small.txt, and the words they said and the app in front decide before every message which cards go with it.
//! One that did not come can be asked for with {"a":"how","to":"..."}.
//!
//! The cards are the lines of system.txt that begin with their name, as in "[chat] ", so every rule is written down once.
//! The idea of offering a few tools at each step comes from Odysseus, the harness of Ajax 9B. There a tiny model chooses them, here it is rules, which cost no time.
use std::sync::LazyLock;

use dive_types::View;
use dive_words::{pat::Pat, persona::PERSONA};

use crate::patterns::{EDITOR, GOAL, PINGS, RESEARCH};
use crate::pure::native;

/// The order in which they come along: what to do with an app before what Dive has of its own.
const NAMES: [&str; 21] = ["sheet", "table", "chat", "text", "editor", "calendar", "wait", "inbox", "mark", "draw", "board", "picture", "words", "show", "facts", "research", "files", "script", "game", "long", "name"];
struct Text {
    whole: String,
    core: String,
    cards: Vec<(&'static str, String)>,
}
static TEXT: LazyLock<Text> = LazyLock::new(|| {
    const BETWEEN: &str = "\n=====\n";
    let both = native(&format!("{}{BETWEEN}{}", include_str!("system.txt"), include_str!("small.txt")).replace("\r\n", "\n"));
    let (system, small) = both.split_once(BETWEEN).expect("two parts");
    let mut cards: Vec<(&str, String)> = NAMES.iter().map(|n| (*n, String::new())).collect();
    let mut whole = String::new();
    for line in system.lines() {
        let card = line.strip_prefix('[').and_then(|l| l.split_once("] ")).and_then(|(n, text)| Some((cards.iter_mut().find(|c| c.0 == n)?, text)));
        let text = match card {
            Some((card, text)) => {
                // "See Drawing" is a heading of the whole text
                let alone = text.rsplit_once(". See ").map_or(text, |t| t.0);
                card.1 += alone;
                card.1.push('\n');
                text
            }
            None => line,
        };
        whole += text;
        whole.push('\n');
    }
    // how to talk comes before how to work: at the very end it makes a small model announce what it would do in place of doing it
    let core = small.trim_end().replacen("# How a command goes", &format!("{PERSONA}\n\n# How a command goes"), 1);
    Text { whole: format!("{whole}\n{PERSONA}"), core, cards }
});

/// The instructions of a model that does everything alone.
pub static SYSTEM: LazyLock<String> = LazyLock::new(|| TEXT.whole.clone());
/// What a conversation with a small model begins with.
pub fn core() -> &'static str {
    &TEXT.core
}
pub fn names() -> impl Iterator<Item = &'static str> {
    NAMES.into_iter()
}
pub fn card(name: &str) -> Option<&'static str> {
    let name = name.trim().to_lowercase();
    TEXT.cards.iter().find(|c| c.0 == name).map(|c| c.1.trim_end())
}

pats! {
    COUNTS = r"(?i)\b(?:tables?|rows?|columns?|cells?|(?:spread)?sheets?|totals?|sums?|add (?:it |them |that )?up|averages?|count|how (?:many|much)|compar\w+|most|least|fewest|(?:big|larg|high|low|small|old|new|cheap)est|best|worst|top|every|each|all|any(?:thing|one|body)?|whichever|both|twice|duplicates?|double|overdue|unpaid|sort|order by|filter|balance|reconcil\w+|match(?:es)?|budget|figures?|numbers|formulas?|work(?:ed)? out|calculat\w+|percent\w*|per|left over|over(?:spent)?|under|spen[dt]|last (?:week|month|quarter|year)|this (?:week|month|quarter|year))\b";
    ADDS = r"(?i)\b(?:tables?|rows?|columns?|cells?|(?:spread)?sheets?|excel|(?:sub)?totals?|sums?|add\w* (?:\w+ ){0,4}up|averages?|count\w*|how many|duplicates?|balance|reconcil\w+|formulas?|work(?:ed)? out|calculat\w+|overdue|unpaid)\b";
    MOVES = r"(?i)\b(?:put|get|copy|move|enter|fill|add|log|transfer|bring|take|write|apply)\b.{0,60}\b(?:in|into|to|onto|over)\b";
    WRITES = r"(?i)\b(?:writ(?:e|es|ing|ten)|types?|typing|dictat\w+|draft\w*|letters?|essay|paragraphs?|sentences?|wording|notes?|notepad|documents?|docs?|titles?|headlines?|captions?|re(?:write|word|phrase)|shorten|shorter|translat\w+|summar\w+|typos?|spell\w*|grammar|replace|blog|story|poem|recipe)\b";
    PAPERS = r"(?i)\b(?:notepad|word|docs?|document|writer|pages|notes?|obsidian|notion|onenote|evernote|typora|editor|textedit|\.(?:txt|md|docx?|rtf))\b";
    LAYERS = r"(?i)\b(?:layers?|clips?|keyframes?|timeline|canvas|artboards?|frames?|fade\w*|opacity|see[- ]through|transparent|animat\w+|ease|easing|slide|drift|spin|rotate|align|cent(?:er|re)d?|overlap\w*|crop|trim|cut|track|b-roll|transition|corners?|round(?:ed)?|badge|logo|flyer|poster|banner)\b";
    STAGE = r"(?i)\b(?:layers?|keyframes?|timeline|artboards?|fad(?:e[sd]?|ing)|opacity|see[- ]through|transparent|animat\w+|ease|easing|b-roll|crossfade|playhead|trim)\b";
    TOOLS_OF_EDITORS = r"(?i)^(?:layers?|timeline|keyframes?|opacity|artboards?|align (?:left|right|top|bottom)|distribute\b.*|rectangle\b.*|ellipse\b.*|frame \(.*|razor\b.*|split clip|add track|blend mode|easing|ungroup|group \(.*)$";
    DATES = r"(?i)\b(?:calendars?|meetings?|appointments?|events?|diary|schedul\w+|reschedul\w+|invites?|slots?|free|busy|booked?|book|clash\w*|overlap\w*|monday|tuesday|wednesday|thursday|friday|saturday|sunday|tomorrow|tonight|noon|o'?clock|half past|quarter (?:past|to)|next week)\b";
    LATER = r"(?i)\b(?:when(?:ever)?(?!(?:'|’)?s\b| (?:is|are|did|do|does|was|were|will|should|can|am)\b)|once|as soon as|the (?:moment|minute|second) (?:it|that|the|they|he|she)|until|till|wait\w*|watch (?:it|this|that|the|for)|keep (?:an eye|checking|watching|track|on top)|let me know|tell me (?:if|when)|notify|alert|pops? up|goes (?:over|above|below|under)|comes? (?:up|in|back|free))\b";
    SPEAKS = r"(?i)\b(?:(?:tell|ask|message|text|dm|mail|email|answer|remind|invite|warn|thank)(?! me\b| us\b)|reply|respond|say (?:to|that|hi|hello|yes|no)|send|let \w+(?: \w+)? know|in (?:the )?(?:chat|group|channel|thread|dms?))\b";
    POST = r"(?i)\b(?:look(?:ing)? after|handle|take care of|deal with|watch|monitor|keep an eye|reply|answer|respond|tell me)\b.{0,60}\b(?:messages?|dms?|inbox|discord|slack|whatsapp|telegram|chats?|mails?|emails?|anyone|anybody|someone|somebody|everyone|people|them|writes?)\b|\b(?:while|when) i(?:'|’)?(?:m| am) (?:away|gone|out|afk|asleep|busy|not here)\b|\bstop (?:watching|answering|looking after|replying)\b";
    POINTS_OUT = r"(?i)\b(?:circle[sd]?|highlight\w*|underlin\w+|cross (?:it |that |them )?out|point\w* (?:at|to|out)|arrows? (?:at|to|on)|annotat\w*|mark (?:it|that|them|every|all|each|where)|draw (?:around|round|a (?:circle|box|ring|line) (?:around|round|under|on))|where(?:'|’)?(?:s| is| are| do| can)|show me (?:where|which|how)|how do i|scribbl\w+)\b";
    DRAWS = r"(?i)\b(?:draw\w*|sketch\w*|doodle\w*|diagrams?|flow ?charts?|org(?:ani[sz]ation)? ?charts?|mind ?maps?|white ?board|excali\w*|tl ?draw|visuali[sz]\w*|illustrat\w*|blueprint|wireframe)\b";
    BOARD = r"(?i)\b(?:excalidraw|whiteboard|tldraw|miro|figjam|paint|board|draw(?:ing|\.io)?|canvas|sketch)\b";
    EXCALIDRAW = r"(?i)\bexcalidraw\b";
    PICTURES = r"(?i)\b(?:make|take|send|paste|post|create|generate|get|share|give|drop)\b.{0,40}\b(?:images?|pictures?|pics?|screen ?shots?|memes?|gifs?|stickers?|selfies?)\b|\bscreen ?shots?\b|\b(?:image|picture|drawing|pic|cartoon) of (?:you|yourself)\b";
    OWN_WORDS = r"(?i)\bon (?:my|the|this) (?:screen|monitor|display|desktop)\b|\boverlay\w*|\b(?:big|large|huge|giant) (?:letters|text|words|writing)\b|\bfonts?\b|\b(?:put|keep|make|start|pin|stick|leave|write) .{0,30}\b(?:list|reminder|check ?list|to-?dos?)\b|\b(?:keep|leave|pin|put) (?:that|this|it) (?:there|up)\b|\b(?:check ?list|to-?dos?|shopping list|packing list|countdown|(?:write|note|jot) (?:that|this|it) down)\b";
    LOOKS_OF_WORDS = r"(?i)\b(?:bigger|smaller|larger|higher|lower|(?:in|make it|to) (?:red|blue|green|yellow|white|black|orange|pink|purple)|bold|italic|font|hide (?:it|that)|(?:take|get) (?:it|that) (?:away|off|down)|go away|clear (?:it|that))\b";
    TICKS = r"(?i)\b(?:bigger|smaller|larger|higher|lower|left|right|colou?r\w*|red|blue|green|yellow|white|black|orange|pink|purple|bold|italic|font|tick\w*|done|packed|got (?:the|it|them)|cross(?:ed)? off|check(?:ed)? off|add|remove|take (?:it|that|them)|go away|hide|clear|off|list|words|text|that|it)\b";
    SHOWN = r"(?i)\b(?:show me|charts?|graphs?|plot|explain\w*|summar\w+|overview|break (?:it|that|this) down|compare|comparison|versus|vs|how (?:many|much|long|far)|picture of)\b";
    TODAY = r"(?i)\b(?:weather|forecast|rain(?:s|ing|y)?|snowing (?:in|today|tomorrow|outside)|sunny|umbrella|(?:a|my) (?:coat|jacket)|degrees (?:in|outside)|temperature (?:in|outside|today|tomorrow)|(?:hot|cold|warm) (?:is it|outside|today|tomorrow)|price of|worth|bitcoin|btc|eth(?:ereum)?|crypto|stocks?|nasdaq|exchange rate|(?:in|to|into) (?:dollars|euros?|yen|usd|eur|gbp)|who won|(?:did|do|does|have|has) .{2,30}\b(?:win|won|lose|lost|beat)\b|fixtures?|next (?:game|match|race|launch|episode)|world cup|premier league|nba|nfl|nhl|mlb|f1|formula one|(?:the|any|latest|world) news|headlines (?:today|now|in)|happening in|going on in|opening hours|(?:open|close[sd]?|shut) (?:today|tomorrow|now|until)|what time (?:does|do)|president|prime minister|ceo|king|queen|pope|mayor|chancellor|(?:latest|newest) version|came? out|coming out|how (?:old|tall|high|deep) (?:is|was|are)|population|capital of|who (?:is|was|are|were|made|wrote|invented|founded|directed|sings?|sang)|tell me about|look(?:ing)? up)\b";
    FILED = r"(?i)\b(?:files?|folders?|director(?:y|ies)|pdfs?|downloads?|downloaded|documents?|docs|drive|where(?:'|’)?s? (?:is |did |are )?my|open (?:my|up)|presentations?|(?:my|the) (?:slides|recordings?|cv|contract|invoice|spreadsheet))\b|\.\w{2,4}\b";
    SCRIPTED = r"(?i)\b(?:scripts?|powershell|terminal|shortcuts?|routines?|macros?|automat(?:e|ion)\w*|convert\w*|unzip|zip|compress\w*|merge|batch|rename (?:all|every|each|the files|these|those)|(?:all|every|each) (?:of )?(?:the |my |these |those )?(?:files?|folders?|photos?|pictures?|images?|pdfs?|videos?|documents?)|(?:disk|storage|hard drive)|space (?:left|is left|do i|on my)|ram|cpu|processor|gpu|graphics card|battery (?:level|left|life|percent\w*)|my battery|ip(?: address)?|wi-?fi|network|bluetooth|drivers?|processes|startup|registry|environment variable|uptime|specs|recycle bin|clean(?:ing)? up (?:my|the)|big(?:gest)? files?|dark mode|wallpaper|resolution|brightness|whenever i say|when i say|teach you|remember how|learn (?:this|how|to)|set me up)\b";
    PLAYS = r"(?i)\b(?:games?|snake|tetris|pong|2048|twenty forty[- ]eight|flappy|dino|chess|sudoku|minesweeper|high ?score|balloons?|dodge|whack|aim trainer|reflex test|play (?:it|this|that|a round|until|against|as)|beat (?:it|this level|my (?:score|record))|twenty points|\w+ points)\b";
    GAME = r"(?i)\b(?:game|snake|tetris|pong|2048|flappy|dino|arcade|balloons?|play)\b";
    GOES_ON = r"(?i)\b(?:all (?:the|of|my|these|those|them)|every(?:thing|one)?|entire|until|till|quiz|questions|exam|course|lesson|assignment|homework|auction|bid\w*|queue|one by one|the (?:full|whole) (?:lot|thing|list))\b";
    NAMED = r#"(?:\b(?:[Ss]end|[Ww]ith|[Uu]se|[Oo]r|[Oo]ne) |"a":")(show|draw|lookup|weather|when|research|overlay|inbox|reflex|mark|board|find|run|read|swap|picture|unmark|use)\b"#;
    STUDIES = r"(?i)\b(?:research\w*|look(?:ing)? into|stud(?:y|ies)|find out (?:about|how|why|which|what)|sources|evidence|pros and cons|reviews? of|which .{2,40} is (?:the )?(?:best|better))\b";
    CALLED = r"(?i)\b(?:call (?:you|yourself)|your name|name (?:is|you)|wake (?:word|phrase)|respond to|listen (?:to|for)|answer to|when i say)\b";
}

/// Which cards these words and this screen ask for, the most particular first. process: the program in front. messaging: messages are written there.
/// written, ink: words or drawings of Dive are on the screen. steps: how many this task has taken so far.
pub struct Scene<'a> {
    pub command: &'a str,
    pub view: &'a View,
    pub process: &'a str,
    pub messaging: bool,
    pub written: &'a str,
    pub ink: bool,
    pub steps: usize,
}
pub fn needed(s: &Scene) -> Vec<&'static str> {
    let (c, view) = (s.command, s.view);
    let cells = view.elements.iter().filter(|e| e.role == "cell" || e.role == "column").take(6).count() == 6;
    let sheet = || view.elements.iter().any(|e| ["edit", "combobox"].contains(&e.role.as_str()) && e.name.to_lowercase().starts_with("name box") || e.name.to_lowercase().starts_with("cell address"));
    let editor = || EDITOR.is_match(s.process) || view.elements.iter().filter(|e| TOOLS_OF_EDITORS.is_match(e.name.trim())).take(2).count() == 2;
    let writing = || view.elements.iter().any(|e| e.state.contains("focused") && (e.role == "document" || e.role == "edit" && e.b - e.t > 120));
    let calendar = || view.title.to_lowercase().contains("calendar");
    let research = RESEARCH.is_match(c) || STUDIES.is_match(c);
    let plays = PLAYS.is_match(c) || GAME.is_match(&view.title) && GOAL.is_match(c);
    let of = |name: &str| match name {
        "sheet" => sheet(),
        "board" => EXCALIDRAW.is_match(&view.title),
        "table" => cells && (COUNTS.is_match(c) || crate::run::asks(c)) || ADDS.is_match(c) || COUNTS.is_match(c) && MOVES.is_match(c) || MOVES.is_match(c) && c.contains("from"),
        "chat" => s.messaging || SPEAKS.is_match(c) || PINGS.is_match(c),
        "text" => WRITES.is_match(c) || writing() || PAPERS.is_match(&view.title),
        "editor" => editor() || STAGE.is_match(c) || LAYERS.is_match(c) && BOARD.is_match(&view.title),
        "calendar" => calendar() || DATES.is_match(c),
        "wait" => LATER.is_match(c),
        "inbox" => POST.is_match(c),
        "mark" => POINTS_OUT.is_match(c) || s.ink,
        "draw" => DRAWS.is_match(c) || BOARD.is_match(&view.title),
        "picture" => PICTURES.is_match(c),
        "words" => OWN_WORDS.is_match(c) || !s.written.is_empty() && if s.written.contains("- ") { &TICKS } else { &LOOKS_OF_WORDS }.is_match(c),
        "show" => SHOWN.is_match(c) || crate::run::asks(c),
        "facts" => TODAY.is_match(c),
        "research" => research,
        "files" => FILED.is_match(c),
        "script" => SCRIPTED.is_match(c),
        "game" => plays || GAME.is_match(&view.title),
        "long" => GOES_ON.is_match(c) || plays || s.steps > 11 || c.lines().any(|l| l.split_whitespace().count() > 40),
        "name" => CALLED.is_match(c),
        _ => false,
    };
    names().filter(|n| of(n)).collect()
}
/// The card that explains this action, unless the core does.
pub fn of(action: &str) -> Option<&'static str> {
    let shape = format!("{{\"a\":\"{action}\"");
    if action.is_empty() || TEXT.core.contains(&shape) { return None }
    TEXT.cards.iter().find(|c| c.1.starts_with(&shape) || c.1.contains(&format!("\n{shape}"))).map(|c| c.0)
}
/// The cards of the actions that a message of Dive itself tells it to take: "Send lookup, or weather".
pub fn named(note: &str) -> Vec<&'static str> {
    NAMED.captures_iter(note).filter_map(|c| c.get(1).and_then(|w| of(w.as_str()))).collect()
}
/// These cards as they stand in a message.
pub fn told(names: &[&str]) -> String {
    NAMES.iter().filter(|n| names.contains(n)).filter_map(|n| card(n).map(|text| format!("How to, {n}:\n{text}\n\n"))).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn for_words(command: &str) -> Vec<&'static str> {
        needed(&Scene { command, view: &View::default(), process: "", messaging: false, written: "", ink: false, steps: 0 })
    }
    #[test]
    fn every_card_is_listed_in_the_core_and_every_listed_one_is_there() {
        let listed = core().split("# More you can do").nth(1).and_then(|s| s.split("\n# ").next()).unwrap();
        let listed: Vec<&str> = listed.lines().filter_map(|l| l.split_once(": ")).map(|l| l.0).filter(|n| !n.contains(' ') && *n != "Talking").collect();
        assert_eq!(listed, names().collect::<Vec<_>>());
        assert!(core().contains("You are Dive.") && core().contains(PERSONA) && names().all(|n| card(n).is_some_and(|c| !c.is_empty())));
    }
    #[test]
    fn the_whole_text_has_no_names_of_cards_in_it() {
        assert!(names().all(|n| !SYSTEM.contains(&format!("[{n}] "))) && SYSTEM.ends_with(PERSONA));
        assert!(names().all(|n| card(n).is_some_and(|c| c.lines().all(|l| SYSTEM.contains(l)))));
    }
    #[test]
    fn a_model_on_a_grid_is_told_so() {
        assert!(core().contains(dive_models::cloud::PIXELS) && SYSTEM.contains(dive_models::cloud::PIXELS));
    }
    #[test]
    fn the_words_bring_what_they_need() {
        for (words, card) in [
            ("add up the unpaid invoices", "table"), ("copy the three orders from this mail into the sheet", "table"), ("tell Kim I'm running late", "chat"), ("write a short note about the roof", "text"),
            ("make this paragraph shorter", "text"), ("fade the title in over a second", "editor"), ("move my dentist appointment to Thursday at four", "calendar"), ("when the export is done, close it", "wait"),
            ("look after my messages while I'm away", "inbox"), ("circle the export button", "mark"), ("where do I change my password", "mark"), ("draw how a heat pump works", "draw"), ("send him a meme about mondays", "picture"),
            ("keep a packing list on my screen", "words"), ("how much did we spend on paint", "show"), ("do I need an umbrella tomorrow", "facts"), ("what's bitcoin at", "facts"), ("who won the Arsenal game", "facts"),
            ("research which laptop is best for editing", "research"), ("open the lease pdf", "files"), ("rename all the photos in downloads by date", "script"), ("how much space is left on my disk", "script"), ("turn on dark mode", "script"),
            ("play this until you have twenty points", "game"), ("answer all the questions of this quiz", "long"), ("from now on your name is Jarvis", "name"),
        ] {
            assert!(for_words(words).contains(&card), "{words}: {card} is missing from {:?}", for_words(words));
        }
    }
    #[test]
    fn a_simple_command_brings_little() {
        for words in ["go to settings", "open Spotify", "click the second one", "scroll down", "close this", "press save"] {
            assert!(for_words(words).len() < 2, "{words}: {:?}", for_words(words));
        }
    }
    #[test]
    fn what_a_message_of_dive_names_comes_along() {
        assert_eq!(named("They want the answer and not a page to read. Send lookup, or weather, which stay out of their sight"), ["facts", "facts"]);
        assert_eq!(of("overlay"), Some("words"));
        assert_eq!(of("click"), None);
        assert_eq!(of(""), None);
    }
    #[test]
    #[ignore = "prints which cards the tasks of the benchmark bring"]
    fn tasks() {
        let all: Vec<dive_types::Value> = serde_json::from_str(&std::fs::read_to_string("../../bench/work/tasks.json").unwrap()).unwrap();
        for t in &all {
            let say = t["say"].as_str().unwrap_or("");
            let got = for_words(say);
            println!("TASK {} {} {} | {} | {say}", told(&got).len(), t["kind"].as_str().unwrap_or(""), t["id"].as_str().unwrap_or(""), got.join(" "));
        }
    }
}
