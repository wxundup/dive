//! "Stop", "end the task", "stop listening in on this": they want something to be over. Whose it is gets worked out here, from what is going on and without a model,
//! so that it happens at once, and so that a wish to end something can neither become a new task nor end the wrong work.
//!
//! What Dive does itself comes first. An app that Dive has worked with for them comes before that when it does just what they name, such as a recorder
//! while they say "stop listening in on this", or when it is what Dive began last.
use std::collections::HashSet;
use std::sync::LazyLock;

/// What can go on for a while, in Dive or in an app.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind { Listen, Watch, Search, Record, Play, Call, Write, Load }
use Kind::*;

/// What is to end.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ends {
    /// It is only pointed at.
    It {
        /// they said that it is in the background
        behind: bool,
        /// all of it, and not only the newest
        all: bool,
        /// "the task", "the job": a piece of work, while "it" may be anything
        work: bool,
        /// "the agent", "the script": other programs have these too
        loose: bool,
    },
    /// They say what it does: "stop listening", "stop the music". `me`: to them, and only Dive listens to them.
    Doing { kind: Kind, me: bool },
    /// Some other words for it.
    Named(Vec<String>),
}

/// Something of Dive's own that goes on.
#[derive(Debug, Clone, PartialEq)]
pub struct Own {
    pub id: String,
    pub title: String,
    /// None: a task
    pub kind: Option<Kind>,
    pub began: f64,
    /// it works in front of them now
    pub front: bool,
}
/// An app that Dive has worked with for them.
#[derive(Debug, Clone, PartialEq)]
pub struct Used {
    pub hwnd: isize,
    pub app: String,
    pub kind: Kind,
    /// what they had said
    pub said: String,
    pub at: f64,
}
#[derive(Debug, Default)]
pub struct Scene {
    pub now: f64,
    pub own: Vec<Own>,
    /// the oldest first
    pub used: Vec<Used>,
    /// something of Dive's was stopped a moment ago
    pub stopped: bool,
}
#[derive(Debug, Clone, PartialEq)]
pub enum Pick {
    /// these of Dive's own, by their ids
    Own(Vec<String>),
    /// Dive's own ears
    Ears,
    /// what this app does
    App(Used),
    /// Dive does nothing of the kind, and says so
    Nothing,
    /// They repeat it, and it has stopped
    Quiet,
    /// It is about something else on the PC, or cannot be told from here
    Else,
}

/// seconds in which "stop it" still means what Dive has just begun in an app
const JUST: f64 = 600.0;
/// and in which an app counts as one that Dive works with
const LATELY: f64 = 3.0 * 3600.0;

const VERBS: &str = "stop cancel abort end kill quit halt terminate";
/// Before the verb, or after all of it
const AROUND: &str = "no nope nah okay ok hey hi yo please dive now and so but can could would will you just actually wait um uh oh god dude bro man i said told to want need go ahead already immediately right away for me us thanks alright then well seriously omg";
/// They point at it without saying what it is
const POINTS: &str = "it that this them doing the what whats you youre your yourself are re is s a all of everything going on at with these those both every any my there here current last latest first other one from in into whatever which started start running working runs still be being having been ever again ing about anymore more";
const WORK: &str = "task tasks job jobs work thing things stuff assignment";
const LOOSE: &str = "agent agents worker workers process processes script scripts";
const MANY: &str = "all everything both every whatever these those them tasks jobs things agents workers processes scripts";
const DOES: [(Kind, &str); 8] = [
    (Listen, "listen listening hearing eavesdropping dictating dictation transcribing transcription"),
    (Watch, "watch watching waiting monitor monitoring checking tracking looking eye keeping"),
    (Search, "search searching research researching"),
    (Record, "record recording recordings capturing capture"),
    (Play, "play playing playback music song songs video audio podcast radio playlist"),
    (Call, "call calling stream streaming sharing screenshare meeting"),
    (Write, "generating generation responding response answering thread writing"),
    (Load, "download downloading downloads upload uploading export exporting render rendering install installing installation"),
];

static SETS: LazyLock<[HashSet<&str>; 6]> = LazyLock::new(|| [VERBS, AROUND, POINTS, WORK, LOOSE, MANY].map(|s| s.split(' ').collect()));

fn tokens(text: &str) -> Vec<String> {
    text.to_lowercase().replace(['’', '\''], "").split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(Into::into).collect()
}
fn does(word: &str) -> Option<Kind> { DOES.iter().find(|d| d.1.split(' ').any(|w| w == word)).map(|d| d.0) }

/// None: this is no wish to end something.
pub fn read(text: &str) -> Option<Ends> {
    let [verbs, around, points, work, loose, many] = &*SETS;
    let words = tokens(text);
    let first = words.iter().position(|w| !around.contains(w.as_str()))?;
    if !verbs.contains(words[first].as_str()) { return None } // so neither "don't stop" nor "why did you stop"
    // "stop, stop, no, stop"
    let last = words[first..].iter().take_while(|w| verbs.contains(w.as_str()) || around.contains(w.as_str())).collect::<Vec<_>>().iter().rposition(|w| verbs.contains(w.as_str())).unwrap_or(0) + first;
    let rest: Vec<&str> = words[last + 1..].iter().map(String::as_str).collect();
    // "stop by the shop", "stop and think", "stop when it is done"
    if rest.first().is_some_and(|w| ["by", "and", "then", "when", "if", "until", "before", "after", "at"].contains(w)) { return None }
    let has = |set: &HashSet<&str>| rest.iter().any(|w| set.contains(w));
    let behind = rest.contains(&"background");
    let named: Vec<&str> = rest.iter().copied().filter(|w| *w != "background" && ![verbs, around, points, work, loose].iter().any(|s| s.contains(w))).collect();
    if let Some(kind) = named.first().and_then(|w| does(w)) && named.iter().all(|w| does(w).is_some()) {
        return Some(Ends::Doing { kind, me: rest.iter().any(|w| *w == "me" || *w == "us") });
    }
    if !named.is_empty() { return Some(Ends::Named(named.into_iter().map(Into::into).collect())) }
    Some(Ends::It { behind, all: has(many), work: has(work) || behind, loose: has(loose) && !behind })
}
/// Whether this ends what Dive does right now, in front of them.
pub fn stops(text: &str) -> bool { matches!(read(text), Some(Ends::It { behind: false, loose: false, .. })) }

/// Whose it is.
pub fn pick(ends: &Ends, scene: &Scene) -> Pick {
    let now = scene.now;
    let newest = |of: &dyn Fn(&Own) -> bool| scene.own.iter().filter(|o| of(o)).max_by(|a, b| a.began.total_cmp(&b.began));
    let one = |o: &Own| Pick::Own(vec![o.id.clone()]);
    let app = |of: &dyn Fn(&Used) -> bool, within: f64| scene.used.iter().rev().find(|u| now - u.at < within && of(u)).cloned();
    match ends {
        Ends::It { behind, all, work, loose } => {
            if *all && !loose && !scene.own.is_empty() {
                return Pick::Own(scene.own.iter().filter(|o| !behind || !o.front).map(|o| o.id.clone()).collect::<Vec<_>>()).some_or(Pick::Nothing);
            }
            if !behind && let Some(o) = newest(&|o| o.front) { return one(o) }
            // a watch is not what somebody means by "stop", unless they have only just asked for it
            let own = newest(&|o| !o.front && o.kind != Some(Watch)).or_else(|| newest(&|o| !o.front && (*work || now - o.began < 60.0)));
            // what Dive began last is what they see and hear. A thread of theirs in an assistant is never "it"
            if !work && !loose && let Some(u) = app(&|u| u.kind != Write, JUST).filter(|u| own.is_none_or(|o| o.began < u.at)) { return Pick::App(u) }
            match own {
                Some(o) => one(o),
                None if *loose => Pick::Else,
                None if scene.stopped && !behind => Pick::Quiet,
                None if *work || *all => Pick::Nothing,
                None => Pick::Else,
            }
        }
        Ends::Doing { kind, me } => {
            let own = newest(&|o| o.kind == Some(*kind));
            let serves = |u: &Used| u.kind == *kind || matches!((kind, u.kind), (Listen, Record) | (Record, Listen));
            // what Dive only waits for or reads up on is its own, unless the app was the later of the two
            let app = app(&serves, LATELY).filter(|u| !me && own.is_none_or(|o| o.began < u.at));
            match (app, own) {
                (Some(u), _) => Pick::App(u),
                (None, Some(o)) => one(o),
                (None, None) if *kind == Listen => Pick::Ears,
                (None, None) => Pick::Else,
            }
        }
        Ends::Named(words) => {
            // the thread of an assistant is not the task that opened it
            let theirs = words.iter().any(|w| ASSISTANTS.contains(&w.as_str()) || does(w) == Some(Write));
            if !theirs && let Some(o) = newest(&|o| calls(words, &o.title)) { return one(o) }
            app(&|u| calls(words, &u.app) || calls(words, &u.said), LATELY).map_or(Pick::Else, Pick::App)
        }
    }
}
impl Pick {
    fn some_or(self, other: Pick) -> Pick { if self == Pick::Own(vec![]) { other } else { self } }
}

/// Whether what is called so has all these words in its name: "stop the printer search" is about "Find three cheap printers".
fn calls(words: &[String], title: &str) -> bool {
    let stem = |w: &str| w.trim_end_matches('s').trim_end_matches("ing").trim_end_matches("er").chars().take(6).collect::<String>();
    let there: HashSet<String> = tokens(title).iter().map(|w| stem(w)).collect();
    let words: Vec<&String> = words.iter().filter(|w| does(w).is_none()).collect();
    !words.is_empty() && words.iter().all(|w| there.contains(&stem(w)))
}

const ASSISTANTS: [&str; 10] = ["t3", "chatgpt", "claude", "codex", "cursor", "copilot", "gemini", "grok", "perplexity", "windsurf"];
/// What an app is for, by its program and its title. None: many things.
pub fn app_does(process: &str, title: &str) -> Option<Kind> {
    let (p, t) = (process.trim_end_matches(".exe").to_lowercase(), title.to_lowercase());
    let all = format!("{p} {t}");
    let is = |re: &dive_types::Re| re.is_match(&all).unwrap_or(false);
    if ASSISTANTS.iter().any(|a| tokens(&p).iter().any(|w| w.starts_with(a)) || t.rsplit([' ', '-', '|', '—']).next() == Some(a)) || t.ends_with("t3 code") { return Some(Write) }
    if is(dive_types::re!(r"recorder|audacity|\bobs(?:64|32)?\b|bandicam|sound ?forge|\breaper\b|camtasia|sharex|snipping")) { return Some(Record) }
    if is(dive_types::re!(r"dictat|transcri|whisper|microphone|voice (?:typing|access|meeter)|live captions|otter\.ai")) { return Some(Listen) }
    if is(dive_types::re!(r"spotify|\bvlc\b|youtube|soundcloud|netflix|twitch|media player|itunes|apple music|\bmpv\b|foobar|winamp|plex\b")) { return Some(Play) }
    if is(dive_types::re!(r"\bzoom\b|google meet|\bmeet\b.*\bchrome|webex|skype|facetime")) { return Some(Call) }
    None
}
/// What these words have an app begin, that then goes on: "start recording", "play some jazz".
pub fn begins(said: &str) -> Option<Kind> {
    let hit = |re: &dive_types::Re| re.is_match(said).unwrap_or(false);
    if read(said).is_some() || hit(dive_types::re!(r"(?i)\b(?:don't|do not|never|how|what|why)\b")) { return None }
    if hit(dive_types::re!(r"(?i)\b(?:start|begin|resume|hit|press|click|do|make|take) (?:\w+ ){0,3}record(?:ing)?\b|^(?:\w+ ){0,3}record\b|\bstart capturing\b")) { return Some(Record) }
    if hit(dive_types::re!(r"(?i)\b(?:start|begin|turn on|open) (?:\w+ ){0,3}(?:listening|dictat\w+|transcri\w+|microphone|mic|live captions)\b|\btranscribe\b")) { return Some(Listen) }
    if hit(dive_types::re!(r"(?i)\b(?:join|start|make|call|enter) (?:\w+ ){0,4}(?:call|channel|vc|meeting|stream|huddle)\b|\bgo live\b|\bshare (?:my|the|this) screen\b|\bscreen ?share\b|^(?:\w+ ){0,3}call \w+")) { return Some(Call) }
    if hit(dive_types::re!(r"(?i)\b(?:play|resume|put on)\b(?! (?:a|the) (?:game|round))")) { return Some(Play) }
    if hit(dive_types::re!(r"(?i)\b(?:download|export|render|upload|install)\b")) { return Some(Load) }
    // a machine, a timer, a print: "set it going", "fire up the pump"
    if hit(dive_types::re!(r"(?i)\b(?:start|run|begin|launch|kick off|fire up) (?:it|this|that|them)\b(?! by\b)|\b(?:set|get|kick|fire) (?:it|this|that|them|the \w+(?: \w+)?) (?:going|off|up|running|rolling)\b|\b(?:start|run|kick off|fire up) (?:the|my|a|another|this|that) (?:\w+ ){0,3}(?:timer|stopwatch|print|printer|machine|pump|job|wash|cycle|scan|backup|sync|mixer|fan|heater|oven|motor|engine|simulation|tests?|build|server|test run|programme?|sequence|batch)\b")) { return Some(Load) }
    None
}
/// How the model gets to know it.
pub fn tells(u: &Used) -> String {
    format!("these words are about {}, where you did this for them: “{}”. End that there, at once and without asking, and nothing else. If it has ended already, say so", u.app, u.said)
}

/// A button that ends work which is going on: "Stop", "Stop generating", "Interrupt". "Cancel" alone closes a dialog.
pub fn halts(label: &str) -> bool {
    let words = tokens(label);
    let Some(first) = words.first() else { return false };
    let of = |w: &str| "generating generation response responding reply answer run running task job turn thread agent session streaming stream working work process build all request command execution".split(' ').any(|x| x == w);
    match first.as_str() {
        "stop" | "interrupt" | "abort" | "terminate" | "halt" | "kill" => words.len() == 1 || words[1..].iter().take(4).any(|w| of(w)) || words.len() < 4 && words[1..].iter().any(|w| w == "esc" || w == "escape"),
        "cancel" | "end" | "pause" => words.len() < 5 && words[1..].iter().any(|w| of(w)),
        _ => false,
    }
}
/// Whether their words are the order to end what a program works on. "Stop" alone never is: that is about Dive.
/// `title`: the window it is in. `assistant`: they talk to a machine there, or run commands, and lose its work when it is stopped by mistake.
pub fn orders(words: &str, title: &str, assistant: bool) -> bool {
    let named = dive_types::re!(r"(?i)\b(?:stop|interrupt|cancel|abort|pause|halt|end|kill|terminate)\b[^.?!]{0,40}\b(?:t3|chat ?gpt|claude|codex|cursor|copilot|gemini|grok|threads?|generat\w+|respon(?:se|ding)|agents?|sessions?|process|script|server|build|command)\b|\bstop (?:it|him|them) from\b|\b(?:click|press|hit) (?:\w+ ){0,3}(?:stop|interrupt|abort|cancel)\b").is_match(words).unwrap_or(false);
    if named { return true }
    let parts = || dive_types::re!(r"[.,;!?]+\s|\s(?:and|then|so)\s").split(words).filter_map(|p| p.ok()).filter_map(read);
    if assistant { return parts().any(|e| matches!(e, Ends::Named(w) if calls(&w, title)) ) }
    let mut only = false;
    for e in parts() { if matches!(e, Ends::It { loose: false, .. }) { only = true } else { return true } }
    !only
}

#[cfg(test)]
mod tests {
    use super::*;

    fn it(text: &str) -> Option<(bool, bool)> { match read(text) { Some(Ends::It { behind, all, .. }) => Some((behind, all)), _ => None } }
    #[test]
    fn what_is_only_pointed_at() {
        for text in ["stop", "No no stop", "Stop!", "stop it", "stop that please", "okay stop", "cancel", "cancel the task", "end it", "kill it", "Dive stop", "stop what you're doing", "stop doing that", "can you stop", "no stop the task", "I said stop", "quit it", "end the current task", "abort the job", "stop working on that", "stop, stop, stop", "bro stop", "stop no stop"] {
            assert_eq!(it(text), Some((false, false)), "{text}");
        }
        for text in ["Stop the task in the background", "stop the background task", "end the job in the background", "stop what's running in the background", "stop what you're doing in the background", "please kill the background job"] {
            assert_eq!(it(text), Some((true, false)), "{text}");
        }
        for text in ["stop everything", "cancel all tasks", "stop all of that", "kill everything you're doing", "stop both"] { assert_eq!(it(text), Some((false, true)), "{text}") }
        for text in ["stop everything in the background", "cancel the background tasks", "stop whatever is running in the background"] { assert_eq!(it(text), Some((true, true)), "{text}") }
        for text in ["don't stop", "why did you stop", "open the stop list", "stop by the shop later", "it stopped", "keep going", "the task is done", "no", "never mind", "", "what is running in the background", "stop and think about it"] { assert_eq!(read(text), None, "{text}") }
    }
    #[test]
    fn what_has_a_name() {
        for (text, kind, me) in [("stop listening in on this", Listen, false), ("stop listening to me", Listen, true), ("stop recording", Record, false), ("stop the music", Play, false), ("end the call", Call, false), ("stop generating", Write, false), ("stop the thread", Write, false), ("stop watching this", Watch, false), ("cancel the download", Load, false)] {
            assert_eq!(read(text), Some(Ends::Doing { kind, me }), "{text}");
        }
        for (text, name) in [("stop the T3 thread", "t3 thread"), ("stop the printer search", "printer search"), ("kill the dev server in the background", "dev server"), ("cancel my order", "order")] {
            assert_eq!(read(text), Some(Ends::Named(name.split(' ').map(Into::into).collect())), "{text}");
        }
    }

    fn own(id: &str, title: &str, kind: Option<Kind>, began: f64) -> Own { Own { id: id.into(), title: title.into(), kind, began, front: id == "front" } }
    fn used(app: &str, kind: Kind, said: &str, at: f64) -> Used { Used { hwnd: 5, app: app.into(), kind, said: said.into(), at } }
    fn choose(text: &str, own: &[Own], used: &[Used]) -> Pick { pick(&read(text).unwrap(), &Scene { now: 1000.0, own: own.to_vec(), used: used.to_vec(), stopped: false }) }
    fn ids(ids: &[&str]) -> Pick { Pick::Own(ids.iter().map(|s| s.to_string()).collect()) }
    #[test]
    fn whose_it_is() {
        let recorder = used("Voice Recorder", Record, "start recording in Voice Recorder", 200.0);
        let music = used("Spotify", Play, "play some jazz", 950.0);
        let thread = used("T3 Code", Write, "tell T3 to fix the build", 990.0);
        let (task, job, watch) = (own("front", "Fill in the form", None, 900.0), own("job1", "Find three cheap printers", None, 700.0), own("w1", "Mail from the bank", Some(Watch), 500.0));
        // Dive's own ears, unless it has been at work with something that listens
        assert_eq!(choose("stop listening in on this", &[], &[]), Pick::Ears);
        assert_eq!(choose("stop listening in on this", &[], std::slice::from_ref(&music)), Pick::Ears);
        assert_eq!(choose("stop listening in on this", &[], &[recorder.clone(), music.clone()]), Pick::App(recorder.clone()));
        assert_eq!(choose("stop listening to me", &[], std::slice::from_ref(&recorder)), Pick::Ears, "only Dive listens to them");
        assert_eq!(choose("stop recording", std::slice::from_ref(&job), std::slice::from_ref(&recorder)), Pick::App(recorder.clone()));
        // "stop" is what is in front of them, then what was begun last
        assert_eq!(choose("stop", &[job.clone(), task.clone()], std::slice::from_ref(&music)), ids(&["front"]));
        assert_eq!(choose("stop it", std::slice::from_ref(&job), std::slice::from_ref(&music)), Pick::App(music.clone()));
        assert_eq!(choose("stop the task", std::slice::from_ref(&job), std::slice::from_ref(&music)), ids(&["job1"]), "music is no task");
        assert_eq!(choose("stop", &[job.clone(), watch.clone()], std::slice::from_ref(&recorder)), ids(&["job1"]), "that recording is older");
        // a thread in an assistant is only stopped by its name
        for text in ["stop", "stop it", "no no stop"] { assert_eq!(choose(text, &[], std::slice::from_ref(&thread)), Pick::Else, "{text}") }
        assert_eq!(choose("stop the task in the background", &[], &[thread.clone(), music.clone()]), Pick::Nothing);
        assert_eq!(choose("stop generating", std::slice::from_ref(&job), std::slice::from_ref(&thread)), Pick::App(thread.clone()));
        assert_eq!(choose("stop the T3 thread", &[own("job2", "Open a T3 thread about the build", None, 990.0)], &[]), Pick::Else);
        // by name, by kind, and all of it
        assert_eq!(choose("stop the printer search", &[job.clone(), own("job3", "Sort the photos", None, 990.0)], &[]), ids(&["job1"]));
        assert_eq!(choose("stop watching for that", &[job.clone(), watch.clone()], &[]), ids(&["w1"]));
        assert_eq!(choose("stop the task in the background", &[watch.clone(), job.clone(), task.clone()], &[]), ids(&["job1"]));
        assert_eq!(choose("stop everything in the background", &[watch.clone(), job.clone(), task.clone()], &[]), ids(&["w1", "job1"]));
        assert_eq!(choose("stop everything", &[watch.clone(), task.clone()], &[music]), ids(&["w1", "front"]));
        assert_eq!(pick(&read("no no stop").unwrap(), &Scene { now: 9.0, stopped: true, ..Default::default() }), Pick::Quiet);
    }
    #[test]
    fn apps_and_what_they_begin() {
        for (process, title, kind) in [("VoiceRecorder.exe", "Voice Recorder", Some(Record)), ("obs64", "OBS 31", Some(Record)), ("Spotify", "Band - Song", Some(Play)), ("chrome", "Lofi beats - YouTube - Google Chrome", Some(Play)), ("T3 Code (Alpha)", "Mouse jitter", Some(Write)), ("claude", "Claude", Some(Write)), ("notepad", "Notes about claude - Notepad", None), ("explorer", "Downloads", None)] {
            assert_eq!(app_does(process, title), kind, "{process} {title}");
        }
        for (said, kind) in [("start recording in audacity", Some(Record)), ("open Voice Recorder and hit record", Some(Record)), ("play some jazz", Some(Play)), ("join the voice channel", Some(Call)), ("start live captions", Some(Listen)), ("export it as mp4", Some(Load)), ("right, set it going", Some(Load)), ("start the timer", Some(Load)), ("kick off the backup", Some(Load)), ("start Notepad", None), ("start a new page", None), ("set it to 40", None), ("stop recording", None), ("open the records folder", None), ("how do I record this", None), ("write a letter", None)] {
            assert_eq!(begins(said), kind, "{said}");
        }
    }
    #[test]
    fn buttons_that_end_the_work_of_others() {
        for label in ["Stop", "Stop generation", "Stop generating", "Stop response", "Interrupt", "Stop (Esc)", "Cancel run", "Abort", "Terminate process", "Stop all", "Pause thread", "End session"] { assert!(halts(label), "{label}") }
        for label in ["Cancel", "Close", "Stop sharing my location", "End date", "Stops", "Bus stop Main Street", "Pause", "End", "Cancel subscription", ""] { assert!(!halts(label), "{label}") }
        for words in ["stop the T3 thread", "stop generating", "fix the typo and then stop the build", "interrupt claude and tell it to use Rust", "stop it from writing more", "okay stop that thread", "press the stop button", "stop the task in T3 Code"] { assert!(orders(words, "T3 Code", true), "{words}") }
        for words in ["no no stop", "stop the task in the background", "stop", "end the task", "make a new thread", "stop what you're doing", "what is it doing", "cancel everything", "stop the music", "cancel my order"] { assert!(!orders(words, "T3 Code", true), "{words}") }
        assert!(orders("stop the timer", "Clock", false) && orders("run the test for a minute", "Bench", false) && !orders("no no stop", "Bench", false) && !orders("stop the task", "Bench", false));
    }
}
