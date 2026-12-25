//! Who was that for? People turn to someone else in the middle of using Dive, without telling it. This asks a model that one small question.
//!
//! It only runs for words that could be for Dive but do not carry its name: during a task and for a few seconds after one. Everything else
//! is decided on this PC, see intent.rs. Nothing that depends on the answer runs before it is there. The asking itself is handed in as a closure.
use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use dive_types::{Result, py};
use parking_lot::{Condvar, Mutex};

use crate::pat::{repr, strip};

pub const PROMPT: &str = r#"You overhear one person at their Windows PC. They have a voice assistant called Dive, and they also talk to people: in the room, on a call, on a stream, on the phone. They do not say when they switch. Decide who their newest words are for.

Dive works on this PC, in every app and site: it opens, clicks, types, fills in, writes and sends messages, reacts, mutes, accepts and declines, logs calls, edits, draws, plays media, changes settings, searches, and answers questions about what is on the screen.

Reply "dive" if the words tell Dive to do something on this PC, change, repeat, correct or add to what it was just asked, answer its question, give a day, number, name or choice that fits what the two were just working out, argue with what it just said, tell it how to behave, or ask it something about the screen or the PC. Also reply "dive" if they go on with a talk that Dive and they are in.
Reply "other" if they are for a person, or only a remark, a reaction, a laugh, thanks, or thinking out loud. In particular:
- requests only a person can carry out: doors, food, driving, calling back, coming over, bringing or passing things, "send me that later"
- talk about people, plans, feelings, games, or what somebody said, and questions about those
- names, "bro", "dude", "babe", "mom", "guys", "you" as a person with a life
- comments about Dive to others, which call it "it", "he" or "this thing": "it just opened by itself", "it takes your commands and does them"
- answers to somebody else's question, such as "maybe around seven"

When you are told what Dive just said, first read that and the newest words as two lines of one talk. If the second is what somebody would say back to the first, it is for Dive, also when it is short and no instruction: an opinion, a doubt, a reason, a detail, a memory that belongs to it, "that makes sense", "why though", "a friend of mine said that too". A word that both share, such as "the letters" after Dive spoke of letters, or "is that a lot" after a number, settles it. Complaints that say "you" and are about a task, "you didn't do it", "that's not what I asked", "it didn't work", are for Dive too.
After a task, words that name a thing in the window or in an app and leave out the verb go on with it: "the second page", "his picture", "the one from Tuesday", "I need to see the other one".
People also tell Dive a fact and leave it to Dive what to do about it. When the window in front is where such a thing is kept, set, noted or put right, the fact is for Dive, though it asks for nothing and names people: who came, left, paid, rang, is ill, brought or forgot something, how they do it these days, when somebody is there, a new day or time, what is too bright, too loud, too dry, empty or broken. In a shop's till "she paid with the blue card" and in a calendar "we never meet before ten now" are for Dive. The same goes for "sorry, ...", "actually ..." and "oh and ..." with a fact. A fact that nothing in that window has to do with, such as what is for dinner, stays with the people around them, and so does one told to somebody by name or as "dad" or "mate", or about what a person on the call does just now, or what they say they are doing themselves: "I'm fixing it for him".
Otherwise picture the scene and ask one thing: could this be done in the window in front, or in another app? An instruction that fits there is for Dive. Names in it are usually things in that window: "the kitchen" can be a channel in a chat app, "Friday's one" a message or a file, "the double booking" an entry in a calendar, "the wide shot" a clip in a video editor. Straight after a task, "and ...", "oh and ...", "now ..." and "no wait, ..." followed by such an instruction go on with it, also with "would you", a reason or a complaint around it: "hang on, I'm away then, write Monday", "and hide that panel would you, it's always in the way". Passing on a message, as in "tell him I'm running late", is for Dive when a chat or mail is open. Keeping a record, as in "note that she rang", "log it" or "put down that we met", is for Dive too: only the first words count then, whatever people or plans the rest is about.
If instead it is about a body, a room, the weather, an object or a person's life, a verb like open, close, play, turn, move or save means the real thing, as in "open the door", "shut the window I'm cold", "play nice", "check this out", "tell me about it" or "go on then".
Short words that only make sense as a change to Dive's last task are for Dive: "the other one", "a bit lower", "no, Friday", "again", "now the second one".
The words come from a speech recogniser and may be slightly wrong.
Every message is a question of its own. The same sentence often comes again, or with more words, only because it was still being spoken: that says nothing about your last answer.
Reply with exactly one word: dive or other. Only when both are just as likely, such as an instruction that fits this PC and a person on their call equally well, reply unsure."#;

/// Their answer to "may I do this?", when it is not a plain yes or no. Those are understood on this PC, see approval() in intent.rs
pub const ALLOWED: &str = r#"A voice assistant on a PC has stopped before a risky step and asks its user to allow it. You get the question and what a microphone heard next. Decide what they meant. Reply with one line:
yes   they clearly allow exactly this step, in whatever words
no   they do not want it, or not now
change   they want something else or something different first: another text, person, item or time, or an extra step. Also "yes, but ..." when the step has to be different
answer: ...   they ask something about the step. Answer in at most 14 words, only from what you are given. If you cannot know it, say so
apart   a question or an order that has nothing to do with this step, which the assistant can deal with while the step waits: "what's the capital of Peru", "what model are you", "circle the total", "click the second link", "turn the music down", "open the calculator"
other   it is not for the assistant: talk with somebody else, a remark, a video playing nearby
Nothing may happen that they did not clearly allow: when you are between yes and anything else, do not reply yes. The words come from a speech recogniser and may be slightly wrong."#;

/// seconds; after that the local rules may say yes
pub const LONGEST: f64 = 1.6;
/// seconds; what they say no to waits this long for the answer. On a busy PC it comes late, and dropping what somebody asked for is worse than a moment more
pub const PATIENCE: f64 = 5.0;

/// Whether Dive waits for the text of a message: "What should I write?", "Tell me what to post".
pub fn wants_words(asked: &str) -> bool {
    dive_types::re!(r"(?i)\b(?:what|which words)\b[^.?!]*\b(?:say|write|send|type|reply|answer|post|tell|ask|text|put)\b[^.?!]*\?\W*$|\b(?:tell|give) me (?:what|the (?:\w+ )?(?:words|text|message))\b[^?!]*$").is_match(asked).unwrap_or(false)
}

/// Everything question() may say besides the words. told: the last things they said to Dive, oldest first.
#[derive(Debug, Clone, Default)]
pub struct Context<'a> {
    pub told: &'a [String],
    pub running: bool,
    pub asked: &'a str,
    pub window: &'a str,
    pub names: &'a [String],
    pub aside: bool,
    pub call: bool,
    pub since: Option<f64>,
    pub called: Option<&'a str>,
    pub everyday: bool,
    /// what Dive has written on the screen because they wanted it there
    pub notes: &'a [String],
    /// on a call: seconds between the last sound from the others and the newest words, 0 while they spoke, none when that is not known
    pub others: Option<f64>,
    /// it may be somebody else's voice
    pub strange: bool,
    /// other ways the newest words were heard
    pub heard: &'a [String],
}

/// str() of a list of strings
fn list(items: &[String]) -> String {
    format!("[{}]", items.iter().map(|s| repr(s)).collect::<Vec<_>>().join(", "))
}

/// The names on the screen worth telling it about: those that share a word with what was said come first, because they show that it was meant for this window.
pub fn telling<'a>(words: &str, names: impl Iterator<Item = &'a str>) -> Vec<String> {
    let of = |text: &str| text.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| w.chars().count() > 3).map(String::from).collect::<Vec<_>>();
    let said = of(words);
    let (mut named, others): (Vec<&str>, Vec<&str>) = names.filter(|n| !n.is_empty()).partition(|n| of(n).iter().any(|w| said.contains(w)));
    named.extend(others);
    named.into_iter().take(24).map(String::from).collect()
}

/// Whether an order is about something that is in the window: "put a total line at the bottom of the budget", with a sheet called Budget there.
pub fn is_there(words: &str, names: &[String]) -> bool {
    let of = |text: &str| text.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| w.chars().count() > 3 && !crate::alike::common(w)).map(String::from).collect::<Vec<_>>();
    let said = of(crate::intent::COMMAND.find(words).map_or(words, |m| &words[m.end()..]));
    names.iter().any(|n| of(n).iter().any(|w| said.contains(w)))
}

/// Everything that helps to tell, as text.
pub fn question(words: &str, c: Context) -> String {
    let mut out = vec![if c.told.is_empty() { "Nothing was told to Dive yet.".to_string() } else { format!("Last told to Dive: {}", list(&c.told[c.told.len().saturating_sub(3)..])) }];
    if c.running {
        out.push("Dive is still working on the last of those.".into());
    } else if let Some(since) = c.since {
        out.push(format!("Dive finished it {} s ago.", py::fixed0(if since > 0.0 { since } else { 0.0 })));
    }
    if !c.asked.is_empty() {
        out.push(format!("{}: {}", if c.asked.trim_end().ends_with('?') { "Dive then asked them" } else { "Dive then said to them" }, repr(c.asked)));
        if wants_words(c.asked) { out.push("So Dive waits for the text of a message. Whatever could be that text is for Dive, also a remark about themselves or somebody else, and with false starts in it.".into()) }
    }
    if !c.window.is_empty() {
        out.push(format!("Window in front: {}", repr(py::head(c.window, 80))));
    }
    if !c.names.is_empty() {
        out.push(format!("Some things in it: {}", list(&c.names[..c.names.len().min(24)])));
    }
    if !c.notes.is_empty() {
        out.push(format!("Dive keeps this written on their screen for them: {}. Words that tell it something about that are for Dive: a point that is done, got or booked, one more, or that it is no longer true.", list(c.notes)));
    }
    if c.call {
        out.push("Another app is using the microphone now, so they are probably on a call with someone.".into());
        match c.others {
            Some(s) if s < 2.0 => out.push("Somebody else on that call was speaking until just before the newest words, so an answer to them is likely.".into()),
            Some(s) if s > 15.0 => out.push(format!("Nobody else on that call has said anything for {} s, so there is nobody they would be answering.", py::fixed0(s))),
            _ => (),
        }
    }
    if c.strange {
        out.push("The voice sounds a little unlike theirs, so it may be somebody else near the microphone.".into());
    }
    if c.aside {
        out.push("Since then they were talking to somebody else.".into());
    }
    if let Some(name) = c.called.filter(|n| !n.is_empty()) {
        let also = if c.everyday { " The newest words begin with that, but it is an ordinary word too: they may just be talking about one." } else { "" };
        out.push(format!("They call Dive {}.{also}", repr(name)));
    } else if let Some(who) = c.heard.iter().filter(|h| calls_another(h)).nth(1).filter(|_| c.everyday) {
        out.push(format!("They began with a call that sounds like \"Hey Dive\", but it was heard as {} too, so it may as well have been a person. For Dive is what an assistant on this PC does and nobody would ask of a person in the room: a chart, a sum, a setting, something in the window in front. For others is what one asks or tells a person: to come along, to pick somebody up, to pass or send or close something, whether they saw or got something.", repr(&who.split_whitespace().take(2).collect::<Vec<_>>().join(" "))));
    } else if c.everyday {
        out.push("Something like \"Hey Dive\" was heard at the beginning of the newest words, but not clearly. Ask yourself what Dive could do about them in the window in front or another app. Is there something, then they are for Dive, also when they only complain or state a fact that belongs there: what is cold or dark or broken, who came, what runs out. Is there nothing, as with an opinion, a story, small talk or \"dive\" as an ordinary word, then they are for others.".into());
    }
    out.push(format!("Newest words: {}", repr(words)));
    let mut heard: Vec<&String> = vec![];
    // the same with what they took back is no other hearing, the same with the name is
    let new = |h: &str| !plain(h).contains(&plain(words)) || plain(h) != plain(words) && c.called.is_some_and(|n| !n.is_empty() && plain(h).contains(&plain(n)));
    for h in c.heard { if !h.is_empty() && new(h) && !heard.iter().any(|x| plain(x) == plain(h)) { heard.push(h) } }
    if !heard.is_empty() { out.push(format!("In the noise they were also heard as: {}. One of them may have it right, also whether it began by calling Dive.", heard.iter().map(|h| repr(h)).collect::<Vec<_>>().join(" or "))) }
    // measured: on such sentences the short answer comes out wrong half as often with this
    if c.since.is_some() && p!(r"(?i)^(?:oh|and|now|also|then)\b").is_match(words) {
        out.push("Look at the newest words only: is it a step for the window in front or another app, or a fact that belongs in there, going on from the last task, or something that takes a body, a room or another person?".into());
    }
    out.join("\n")
}

/// "Hey Dad" and "Hey Diane", which is also how some models write "Hey Dive".
pub fn calls_another(heard: &str) -> bool {
    p!(r"(?i)^\W*(?:hey|hi|ok|okay|yo|hello)\W+(?:dad|daddy|dan|danny|dana|dave|davey|dean|di|dee|diana|diane|dianne|dylan|david|daisy|ty|guy|guys|babe|man|mom|mum|mate|there|everyone|all)\b").is_match(heard)
}

/// So many of these hearings begin with a call of the same person, and none of another. "Dan" and "Diane" count as one, and two of those are enough when nobody
/// else was heard: "Hey Dive" comes out as "Hey Dave" or "Hey guys" twice, and as "Hey Dan" twice only next to a "Hey Dad" or a "He died".
pub fn somebody_else(heard: &[String], least: usize) -> bool {
    let one = |w: &str| if ["dan", "danny", "dana", "diane", "dianne", "diana"].contains(&w) { "dan".to_string() } else { w.to_string() };
    let who: Vec<String> = heard.iter().filter(|h| calls_another(h)).filter_map(|h| plain(h).split(' ').nth(1).map(one)).collect();
    let first = who.first().map_or("", |w| w.as_str());
    // whoever says "Hey guys" is never heard as "Hey Dive" by the model that listens for it, and "Hey Dive" is what the others often take for "Hey guys"
    if first.starts_with("guy") && heard.iter().any(|h| crate::intent::hailed(h).0 == 2) { return false }
    let least = if first == "dan" { least.min(2) } else { least };
    who.len() >= least && who.iter().all(|w| *w == who[0])
}

/// The question for ALLOWED.
pub fn asked(reason: &str, code: &str, command: &str, words: &str, call: bool) -> String {
    let mut out = vec![format!("They had told the assistant: {}", repr(command)), format!("The assistant asks to allow: {}", repr(reason))];
    if !code.is_empty() {
        out.push(format!("It is this script:\n{}", py::head(code, 2500)));
    }
    if call {
        out.push("They are on a call with someone, so words may be for that person.".into());
    }
    out.push(format!("Heard next: {}", repr(words)));
    out.join("\n")
}

/// ("yes" | "no" | "change" | "answer" | "apart" | "other", what to tell them), or None when it makes no sense.
pub fn reply(text: &str) -> Option<(String, String)> {
    let line = strip(strip(text).split('\n').next().unwrap_or(""));
    let m = p!(r"(?i)\A\W*(yes|no|change|answer|apart|other)\b\W*(.*)$").captures(line)?;
    Some((m[1].to_lowercase(), py::head(strip(&m[2]), 160).to_string()))
}

pub fn plain(words: &str) -> String {
    strip(&p!(r"\W+").replace(&words.to_lowercase(), " ")).to_string()
}

/// Who the words were for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum For { Dive, Other, Unsure }
pub fn meant_for(reply: &str) -> Option<For> {
    if p!(r"\bunsure\b").is_match(&reply.to_lowercase()) { return Some(For::Unsure) }
    verdict(reply).map(|dive| if dive { For::Dive } else { For::Other })
}
pub fn verdict(reply: &str) -> Option<bool> {
    p!(r"\b(dive|other)\b").captures(&reply.to_lowercase()).map(|m| &m[1] == "dive")
}

/// (answered, the answer)
struct Asked<T> {
    got: Mutex<(bool, Option<T>)>,
    came: Condvar,
    at: Instant,
}

type Ask<T, Q> = Box<dyn Fn(Q) -> Option<T> + Send + Sync>;
type Told<T> = Box<dyn Fn(&str, Option<T>) + Send + Sync>;

struct Inner<T, Q> {
    make: Ask<T, Q>,
    told: Told<T>,
    asked: Mutex<HashMap<String, Arc<Asked<T>>>>,
}

/// ask(words, question) starts one; answer(words) waits for it. make gets the model's reply, see Agent.who_for. read makes the answer of it.
/// told(words, answer) hears every answer. Q is what make takes: the text, or whatever the decision model needs.
pub struct Judge<T = bool, Q = String>(Arc<Inner<T, Q>>);
impl<T, Q> Clone for Judge<T, Q> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

impl<T: Clone + Send + 'static, Q: Send + 'static> Judge<T, Q> {
    /// read is verdict, reply or the like. Python's default for told is to do nothing.
    pub fn new<R>(make: impl Fn(Q) -> Result<R> + Send + Sync + 'static, told: impl Fn(&str, Option<T>) + Send + Sync + 'static, read: impl Fn(&R) -> Option<T> + Send + Sync + 'static) -> Self {
        // no key, no network, too slow: the local rules decide
        let make: Ask<T, Q> = Box::new(move |q| make(q).ok().and_then(|r| read(&r)));
        Self(Arc::new(Inner { make, told: Box::new(told), asked: Mutex::new(HashMap::new()) }))
    }

    pub fn ask(&self, words: &str, question: Q) {
        let entry = {
            let mut asked = self.0.asked.lock();
            let key = plain(words);
            if asked.contains_key(&key) {
                return;
            }
            asked.retain(|_, v| v.at.elapsed() <= Duration::from_secs(30));
            let entry = Arc::new(Asked { got: Mutex::new((false, None)), came: Condvar::new(), at: Instant::now() });
            asked.insert(key, entry.clone());
            entry
        };
        let (inner, words) = (self.0.clone(), words.to_string());
        std::thread::spawn(move || {
            let answer = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| (inner.make)(question))).unwrap_or(None);
            *entry.got.lock() = (true, answer.clone());
            entry.came.notify_all();
            (inner.told)(&words, answer);
        });
    }

    fn entry(&self, words: &str) -> Option<Arc<Asked<T>>> {
        self.0.asked.lock().get(&plain(words)).cloned()
    }

    /// The answer (for verdict: true for Dive, false for someone else), None when there is none in time.
    pub fn answer(&self, words: &str, wait: f64) -> Option<T> {
        let entry = self.entry(words)?;
        let end = entry.at + Duration::from_secs_f64(wait.clamp(0.0, 1e9));
        let mut got = entry.got.lock();
        while !got.0 {
            if entry.came.wait_until(&mut got, end).timed_out() {
                break;
            }
        }
        got.1.clone()
    }

    /// Asked, and not answered yet.
    pub fn busy(&self, words: &str) -> bool {
        self.entry(words).is_some_and(|e| !e.got.lock().0)
    }

    /// Puts an answer there as if it had come. For tests.
    pub fn set(&self, words: &str, answer: Option<T>) {
        let entry = Asked { got: Mutex::new((true, answer)), came: Condvar::new(), at: Instant::now() };
        self.0.asked.lock().insert(plain(words), Arc::new(entry));
    }

    pub fn forget(&self) {
        self.0.asked.lock().clear();
    }
}

const MICROPHONE: &str = r"Software\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\microphone";

/// Whether another app is recording right now.
pub fn on_a_call() -> bool {
    callers().next().is_some()
}
/// The apps that are recording right now, as Windows itself keeps track of it for the microphone sign in the taskbar.
pub fn callers() -> impl Iterator<Item = String> {
    let apps = |path: String| consent::keys(&path).into_iter().map(move |name| (path.clone(), name));
    apps(MICROPHONE.to_string()).chain(apps(format!(r"{MICROPHONE}\NonPackaged"))).filter_map(|(path, name)| {
        if name == "NonPackaged" || p!(r"(?i)python(w)?\.exe$|dive").is_match(&name) {
            return None;
        }
        let key = format!(r"{path}\{name}");
        (consent::number(&key, "LastUsedTimeStart").is_some_and(|t| t != 0) && consent::number(&key, "LastUsedTimeStop") == Some(0)).then_some(name)
    })
}

#[cfg(windows)]
mod consent {
    use windows::Win32::System::Registry::{HKEY, HKEY_CURRENT_USER, KEY_READ, RRF_RT_REG_DWORD, RRF_RT_REG_QWORD, RegCloseKey, RegEnumKeyExW, RegGetValueW, RegOpenKeyExW};
    use windows::core::{HSTRING, PWSTR};

    /// The names of the keys below this one. Nothing when it cannot be read.
    pub fn keys(path: &str) -> Vec<String> {
        let mut out = vec![];
        let mut key = HKEY::default();
        // SAFETY: the handle is used only while it is open, and the buffer is as long as said.
        unsafe {
            if RegOpenKeyExW(HKEY_CURRENT_USER, &HSTRING::from(path), None, KEY_READ, &mut key).is_err() {
                return out;
            }
            for i in 0.. {
                let mut name = [0u16; 512];
                let mut len = name.len() as u32;
                if RegEnumKeyExW(key, i, Some(PWSTR(name.as_mut_ptr())), &mut len, None, None, None, None).is_err() {
                    break;
                }
                out.push(String::from_utf16_lossy(&name[..len as usize]));
            }
            let _ = RegCloseKey(key);
        }
        out
    }

    pub fn number(path: &str, value: &str) -> Option<u64> {
        let (mut data, mut len) = (0u64, 8u32);
        // SAFETY: eight bytes are there to write into, and len says so.
        let got = unsafe { RegGetValueW(HKEY_CURRENT_USER, &HSTRING::from(path), &HSTRING::from(value), RRF_RT_REG_QWORD | RRF_RT_REG_DWORD, None, Some((&raw mut data).cast()), Some(&mut len)) };
        got.is_ok().then_some(data)
    }
}
#[cfg(not(windows))]
mod consent {
    pub fn keys(_: &str) -> Vec<String> {
        vec![]
    }
    pub fn number(_: &str, _: &str) -> Option<u64> {
        None
    }
}
