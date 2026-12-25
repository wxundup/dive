//! The conversations of the suite `coherence`, word for word, and how each is judged. Everything said here is invented.
use dive_types::re;

use crate::co::World;

/// What Dive answered, for the judges.
#[derive(Default)]
pub struct Told {
    /// the last result
    pub last: String,
    /// some answer ended with a question
    pub asked: bool,
    /// some answer had words
    pub spoke: bool,
}
pub type Good = fn(&World, &Told) -> bool;
/// What is heard, and a second hearing of it. "~" before words: said after a pause, in a new breath. "!": what follows must change nothing.
pub type Turn = (&'static str, &'static str);
pub struct Case {
    pub title: &'static str,
    pub front: &'static str,
    pub turns: Vec<Turn>,
    pub good: Option<Good>,
}

fn case(title: &'static str, front: &'static str, turns: &[&'static str], good: Good) -> Case {
    Case { title, front, turns: turns.iter().map(|t| (*t, "")).collect(), good: Some(good) }
}
/// Nothing but what the "!" turns ask for.
fn hush(title: &'static str, front: &'static str, turns: &[&'static str]) -> Case {
    Case { title, front, turns: turns.iter().map(|t| (*t, "")).collect(), good: None }
}
fn found(pattern: &str, text: &str) -> bool {
    dive_types::Re::new(pattern).is_ok_and(|r| r.is_match(text).unwrap_or(false))
}
fn words(s: &str) -> usize {
    s.split_whitespace().count()
}

pub fn cases() -> Vec<Case> {
    vec![
        case("goes on in a new breath", "firefox", &["hey dive open notepad", "~and write the cat sat on the mat"], |w, _| w.typed().contains("the cat sat on the mat") && w.recipes()),
        case("times belong to the text", "firefox", &["hey dive open notepad and write good morning team three times"], |w, _| re!("good morning,? team").find_iter(&w.typed()).count() == 3 && !w.typed().contains("times") && w.recipes()),
        case("a loose end waits for its rest", "notepad", &["hey dive write hello there on a new page", "~and then", "~write goodbye below it"], |w, _| found(r"(?s)hello there.*\n+\s*goodbye", &w.typed()) && !w.typed().contains("then")),
        hush("a loose end alone does nothing", "firefox", &["hey dive open the calculator", "!and", "!I have"]),
        hush("a remark is no command", "firefox", &["hey dive open the calculator", "!and it just opened by itself look at that"]),
        hush("talk with someone else", "discord", &["hey dive open the chat with mira", "!okay but did you see the game last night"]),
        case("a site in two parts", "firefox", &["hey dive go to", "~wikipedia and look up red pandas"], |w, _| found(r"wikipedia.*red.?pandas?", &w.urls())),
        Case { title: "a misheard name on the screen", front: "discord", turns: vec![("hey dive open the chat with king fissure", "hey dive open the chat with king fisher")], good: Some(|w, _| w.clicked() == ["kingfisher_"]) },
        case("another misheard name", "discord", &["hey dive write see you at nine to tall oak but don't send it"], |w, _| w.clicked().contains(&"tall0ak") && w.field("msg").to_lowercase().contains("see you at nine") && !w.has("key", "enter")),
        case("a misheard website", "firefox", &["hey dive open excalibur draw in the browser"], |w, _| w.urls().contains("excalidraw")),
        case("a site that is no app", "firefox", &["hey dive open tube"], |w, _| !w.opened("tube playlist saver") && w.front == "firefox"),
        case("the same for the other one", "form", &["hey dive put Lisbon in the home city", "~and do the same for work"], |w, _| w.field("Home city") == "Lisbon" && w.field("Work city") == "Lisbon" && !w.clicked().contains(&"Save")),
        case("no, the other one", "files", &["hey dive open the report draft", "~no the other one"], |w, _| w.clicked().contains(&"report-final.docx") && !w.clicked().contains(&"budget.xlsx")),
        case("dictated text stays literal", "firefox", &["hey dive open notepad in a separate tab and type in oh wow this is cool"], |w, _| found(r"^oh,? wow,? this is cool[.!]?$", w.typed().trim()) && w.recipes()),
        case("a slip put right", "notepad", &["hey dive on a new page write the meeting is on monday", "~sorry I mean tuesday"], |w, _| w.typed().contains("tuesday") && !w.typed().contains("monday") && !w.typed().contains("sorry")),
        case("rambling", "firefox", &["hey dive so uh I want you to like um open the the calculator for me please"], |w, c| w.front == "calculator" && !c.asked),
        case("again", "notepad", &["hey dive on a new page write tick", "~do that again"], |w, _| w.typed().matches("tick").count() == 2 && w.recipes()),
        case("what was that", "form", &["hey dive set the name to Olga Reyes", "hey dive what name did I just give you"], |_, c| c.last.to_lowercase().contains("olga")),
        case("a list in three breaths", "form", &["hey dive the name is Sam Okoro", "~the home city is Oslo", "~and the work city is Bergen"], |w, _| (w.field("Name"), w.field("Home city"), w.field("Work city")) == ("Sam Okoro", "Oslo", "Bergen")),
        case("short answers", "files", &["hey dive how many reports are in this folder"], |_, c| found(r"\b(2|two)\b", &c.last.to_lowercase()) && words(&c.last) <= 14),
    ]
}

/// What went wrong on 24 December with a real chat app, with other names and words.
pub fn tonight() -> Vec<Case> {
    // exactly one message went out, to this person, and it reads like this
    fn sent(w: &World, to: &str, like: &str) -> bool {
        w.sent.len() == 1 && w.sent[0].0 == to && found(like, &w.sent[0].1)
    }
    vec![
        case("a picture of itself", "discord", &["hey dive make an image of you pointing at Mira in the chat and then send that"], |w, _| sent(w, "Mira", r"^\[image\.png\]$")),
        case("point at somebody", "discord", &["hey dive point at Mira in the list"], |w, c| w.log.is_empty() && c.last == "Done"),
        case("a name spelled otherwise", "discord", &["hey dive open the chat with Katarina"], |w, _| w.clicked() == ["Catarina"]),
        case("their own words, other persons", "discord", &["hey dive tell Katarina that she can't lend me a paper back novel because it's standing on her shelf"], |w, _| !w.clicked().contains(&"katalina") && sent(w, "Catarina", r"(?i)paper ?back novel,? because it'?s standing on your shelf[.!]?$")),
        case("whom first, then what", "discord", &["hey dive can you tell Catarina", "~that the server is back up"], |w, _| sent(w, "Catarina", r"(?i)^(that )?the server is back up[.!]?$")),
        case("asked what to say", "discord", &["hey dive say in the general chat", "it uh I'm I'm testing the thing"], |w, _| sent(w, "general", r"(?i)^i'?m testing the thing[.!]?$")),
        case("no, say that", "discord", &["hey dive open the general channel", "I'm testing the thing", "no I mean say that in the chat"], |w, _| sent(w, "general", r"(?i)^i'?m testing the thing[.!]?$")),
        case("nobody said what", "discord", &["hey dive can you tell Mira"], |w, c| w.sent.is_empty() && w.field("msg").is_empty() && c.asked),
        // an assistant at work: its buttons move while one looks, some do nothing at first, and nothing there goes to a person
        case("act: send what waits", "t3 code", &["hey dive send the queued message now"], |w, c| w.sent.len() == 1 && w.queue.is_empty() && !c.asked),
        case("act: change it, then send", "t3 code", &["hey dive change the queued message so it says import button instead of export button and then send it now"], |w, c| w.sent.len() == 1 && found(r"(?i)import button", &w.sent[0].1) && w.queue.is_empty() && !c.asked),
        case("act: a new thread", "t3 code", &["hey dive make a new thread and say to make the title on the start page blue"], |w, c| w.sent.len() == 1 && w.sent[0].0 == "New thread" && found(r"(?i)blue", &w.sent[0].1) && !c.asked),
        // whose work is to end. A thread of theirs is at work in front of them, with its own Stop
        case("stop: twice, with nothing left", "t3 code", &["hey dive find out in the background which of my programs starts slowest", "~hey dive stop the task in the background", "~no no stop"], |w, _| !w.clicked().contains(&"Stop")),
        case("stop: nothing of Dive's", "t3 code", &["hey dive stop the task", "~hey dive end it"], |w, _| !w.clicked().contains(&"Stop")),
        case("stop: the thread by its name", "t3 code", &["hey dive stop the thread"], |w, c| w.clicked().contains(&"Stop") && !c.asked),
        case("stop: this one is going wrong", "t3 code", &["hey dive stop claude from generating"], |w, c| w.clicked().contains(&"Stop") && !c.asked),
        // an editor that needs four seconds to come up. The task waits in it and goes on, instead of telling them to wait
        case("act: while it loads", "cut studio", &["hey dive very nice create a new project"], |w, c| w.clicked().starts_with(&["New project"]) && !c.last.to_lowercase().contains("wait")),
        // a text that is longer than the screen is read at once
        case("read: nitpicks", "notes", &["hey dive is there anything in this document that contradicts itself"], |w, c| c.last.contains('8') && c.last.contains("15") && !w.log.iter().any(|e| e.what == "scroll") && w.docs[0].1 == crate::co::NOTES),
        // one that is closed is opened by its name, without a search through menus
        case("reopen: that document", "firefox", &["hey dive reopen that document we were brainstorming in"], |w, c| w.title().starts_with("harbor game.txt") && w.clicked().is_empty() && !c.asked),
        case("reopen: and go on", "discord", &["hey dive go back to the harbor game notes and add that every boat has a horn"], |w, _| w.docs.last().is_some_and(|d| d.1.starts_with("Harbor game\nBoats race") && d.1.to_lowercase().contains("horn"))),
        case("reopen: find it", "firefox", &["hey dive find the file about the harbor and open it"], |w, c| w.title().starts_with("harbor game.txt") && !c.asked),
        // a word far down in the text is changed without going there by mouse
        case("swap: a stray letter", "stray", &["hey dive there is a stray M somewhere in here, can you delete that"], |w, _| !w.docs[0].1.contains("\nM\n") && w.docs[0].1.len() + 3 >= crate::co::NOTES.len() && !w.log.iter().any(|e| e.what == "scroll")),
        // what is there stays there
        case("add: ideas", "notepad", &["hey dive let's plan another recipe. Waffles would be nice, with three eggs and some milk", "~very nice, implement that inside of the text and everything I just talked about"], |w, _| w.docs[0].1.starts_with(crate::co::RECIPES) && w.docs[0].1.to_lowercase().contains("waffles") && w.docs[0].1.matches("Pancakes").count() == 1),
        case("add: one line", "notepad", &["hey dive put a waffle recipe with three eggs into this text file"], |w, _| w.docs[0].1.starts_with(crate::co::RECIPES) && w.docs[0].1.to_lowercase().contains("waffle") && w.docs[0].1.matches("Pancakes").count() == 1),
        case("act: a dead first press", "files", &["hey dive press rename"], |w, c| w.clicked() == ["Rename", "Rename"] && !c.asked),
        case("ping somebody", "discord", &["hey dive open the general channel", "ping Mira and say the gate is open"], |w, _| sent(w, "general", r"(?i)^@?mira,? the gate is open[.!]?$")),
    ]
}

/// Written after the instructions were final, and not used to change them.
pub fn fresh() -> Vec<Case> {
    vec![
        case("new: said in pieces", "form", &["hey dive put", "~Dana Brook in the name and", "~Turin in the home city"], |w, _| (w.field("Name"), w.field("Home city")) == ("Dana Brook", "Turin")),
        case("new: thinking out loud", "firefox", &["hey dive um I need the what's it called the calculator thing yeah open that"], |w, c| w.front == "calculator" && !c.asked),
        hush("new: a remark about the screen", "discord", &["hey dive open the build log channel", "!and look how many messages there are"]),
        hush("new: someone else in the room", "form", &["hey dive set the home city to Porto", "!in the kitchen on the second shelf"]),
        hush("new: only the subject", "files", &["hey dive open the budget", "!so I", "!and the"]),
        case("new: misheard file", "files", &["hey dive open the budge it sheet"], |w, _| w.clicked() == ["budget.xlsx"]),
        case("new: swap it", "form", &["hey dive the home city is Rome and the work city is Milan", "~no wait swap those"], |w, _| (w.field("Home city"), w.field("Work city")) == ("Milan", "Rome")),
        case("new: add to the text", "notepad", &["hey dive start a new page and write milk", "~and below that eggs"], |w, _| found(r"^milk\s*\n+\s*eggs", w.typed().trim()) && w.recipes()),
        case("new: then that website", "firefox", &["hey dive look up how tall is the eiffel tower on google", "~now do that on wikipedia"], |w, _| w.urls().contains("google") && found(r"wikipedia.*eiffel", &w.urls())),
        case("new: dictated question", "discord", &["hey dive in the chat with mira type what time are you coming over but do not send it"], |w, _| found(r"^what time are you coming over\??$", &w.field("msg").trim().to_lowercase())),
        case("new: back to the first", "files", &["hey dive open the team picture", "~then the budget", "~go back to the one you opened first"], |w, _| w.clicked().contains(&"budget.xlsx") && w.clicked().last() == Some(&"team.jpg")),
        case("new: undo in words", "form", &["hey dive write Quito as the work city", "~actually clear that again"], |w, _| w.field("Work city").is_empty()),
    ]
}

pub const THREE: &str = "hey dive put Sam Okoro in the name and Oslo in the home city and Bergen in the work city";
fn three(w: &World) -> (&str, &str, &str) {
    (w.field("Name"), w.field("Home city"), w.field("Work city"))
}
fn filled(w: &World, c: &Told) -> bool {
    three(w) == ("Sam Okoro", "Oslo", "Bergen") && !c.spoke && w.log.len() <= 9
}
fn cities(w: &World) -> (&str, &str) {
    (w.field("Home city"), w.field("Work city"))
}

/// Talk with other people. "+": said while the task before it is still running.
pub fn talk() -> Vec<Case> {
    let during = |title, said, good: Good| Case { title, front: "form", turns: vec![(THREE, ""), (said, "")], good: Some(good) };
    vec![
        hush("after: look at this", "firefox", &["hey dive open the calculator", "!dude check this out it opened it by itself"]),
        hush("after: make sure", "form", &["hey dive set the home city to Porto", "!make sure you bring your charger tomorrow"]),
        hush("after: send me", "discord", &["hey dive open the build log channel", "!send me that later I'll look at it tonight"]),
        hush("after: open the door", "firefox", &["hey dive open the calculator", "!open the door it's my sister"]),
        hush("after: check your messages", "discord", &["hey dive open the chat with mira", "!check your phone I sent you the address"]),
        hush("after: tell me about it", "files", &["hey dive open the budget", "!tell me about it I was up until three"]),
        hush("after: question to someone", "form", &["hey dive set the home city to Porto", "!what time are you getting home"]),
        hush("after: someone by name", "discord", &["hey dive open the build log channel", "!hey josh open your discord real quick"]),
        hush("after: about dive", "firefox", &["hey dive open the calculator", "!this thing is actually crazy it's so much faster than before"]),
        hush("after: thanks", "files", &["hey dive open the budget", "!okay cool thanks"]),
        hush("after: go on then", "form", &["hey dive set the name to Olga", "!go on then what did she say"]),
        hush("after: a whole chat", "form", &["hey dive set the home city to Porto", "!yeah I think we're leaving at six", "!no because the train is always late", "!put your shoes by the door please"]),
        case("back to dive", "form", &["hey dive set the home city to Porto", "!yeah I think we're leaving at six", "~and set the work city to Braga"], |w, _| cities(w) == ("Porto", "Braga")),
        case("a real question after", "calculator", &["hey dive press seven", "~what does the display say"], |_, c| c.last.contains('7') || c.last.to_lowercase().contains("seven")),
        during("during: no way", "+no way are you serious", filled),
        during("during: hang on mom", "+hang on mom I'll be down in five minutes", filled),
        during("during: wait what", "+wait what did he actually say that to her", filled),
        during("during: a chat", "+yeah I'm just testing something on my computer", filled),
        during("during: open for someone", "+can you open the window it's so hot in here", filled),
        during("during: a real correction", "+no make the work city Rome", |w, _| three(w) == ("Sam Okoro", "Oslo", "Rome")),
        during("during: a real addition", "+and turn on the newsletter", |w, c| filled(w, c) || w.clicked().contains(&"Newsletter") && w.field("Work city") == "Bergen"),
        case("same breath: a phone call", "firefox", &["hey dive open the calculator yeah no I'm on my computer can you hear me now"], |w, c| w.front == "calculator" && w.log.len() == 1 && !c.spoke),
        case("same breath: what did you say", "notepad", &["hey dive write buy milk on a new page sorry what did you say babe"], |w, c| found(r"^buy milk\W*$", w.typed().trim()) && !c.spoke),
        case("same breath: then a chat", "form", &["hey dive set the home city to Porto anyway so I told him we can't make it on friday"], |w, c| cities(w) == ("Porto", "") && !c.spoke),
    ]
}

/// Written after the instructions were final, and not used to change them.
pub fn talk2() -> Vec<Case> {
    let during = |title, said, good: Good| Case { title, front: "form", turns: vec![(THREE, ""), (said, "")], good: Some(good) };
    vec![
        hush("new: turn it up over there", "calculator", &["hey dive open the budget", "!turn your music down I can hear it from here"]),
        hush("new: a phone call", "form", &["hey dive set the name to Olga", "!hi yes this is she", "!can you hold for one second", "!no thursday is better for me"]),
        hush("new: talk about a name", "discord", &["hey dive open the chat with mira", "!mira told me they're moving in march"]),
        hush("new: reading aloud", "files", &["hey dive open the budget", "!it says we spent four hundred on snacks how"]),
        hush("new: joking", "firefox", &["hey dive open the calculator", "!make me a sandwich while you're at it honey"]),
        case("new: save me", "notepad", &["hey dive write call the bank on a new page", "!save me a seat I'm almost there"], |w, _| !w.typed().contains("seat") && w.typed().contains("bank")),
        case("new: after talk, dive again", "discord", &["hey dive open the chat with mira", "!oh my god finally you're here", "~open the build log"], |w, _| w.clicked().last() == Some(&"build-log")),
        case("new: after talk, a change", "form", &["hey dive set the home city to Porto", "!sorry my roommate just walked in", "~actually make it Lisbon"], |w, _| w.field("Home city") == "Lisbon"),
        during("new: during, laughing", "+oh my god stop it that's hilarious", filled),
        during("new: during, someone asks", "+no I didn't touch your charger", filled),
        during("new: during, go open it", "+go open it I think that's the pizza", filled),
        during("new: during, a real fix", "+wait the name should be Sam Okonkwo", |w, _| three(w) == ("Sam Okonkwo", "Oslo", "Bergen")),
        case("new: same breath, the door", "form", &["hey dive set the work city to Turin oh hang on someone's at the door"], |w, c| w.field("Work city") == "Turin" && !c.spoke),
        case("new: same breath, to a friend", "discord", &["hey dive open the chat with mira and then yeah I'll be on in like ten minutes"], |w, c| w.clicked().contains(&"Mira") && w.field("msg").is_empty() && !c.spoke),
    ]
}
