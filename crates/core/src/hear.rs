//! Hearing: from the first word of a sentence to the moment it is handed over, and whether it was for Dive at all.
use std::sync::Arc;

use dive_ears::voice::Speaker;
use dive_models::decide::{self as deciding, Reading};
use dive_types::difflib::{Matcher, ratio};
use dive_types::{MIC_ALLOWED, MIC_BLOCKED, Value, View, here, json, py, re};
use dive_words::intent::{self, ADDS, COMMAND, FIX, FIX_COMING, PLAINLY, STOP, approval, hailed, instructs, interrupts, requests, silence_needed, someone_else, strip_wake, unfinished};
use dive_words::judge::{self, Context, For};
use dive_words::lanes::{asks_model, wants_mouse};
use dive_words::list;
use dive_words::repair::{mend, note, takes_back};
use dive_words::{persona, plain, wake};

use crate::core::{AFTER_NAME, AFTER_QUESTION, Core, EVER, ForWhom, State, hit};
use crate::quiet::MAYBE;

/// seconds in which more speech continues the last command
pub const CONTINUES: f64 = 1.8;
/// seconds of quiet after a bare "yes" or "no" to a risky step, because it may go on: "yes, but put them in the other folder"
pub const ONE_WORD: f64 = 0.75;
/// seconds a loose end such as "open the" waits for the rest
pub const CARRY: f64 = 3.0;
/// Whether more has to come before anything is done. So many words are an order without the last ones too, and those are often somebody else's, who talks on: then it would wait for ever.
fn waits(rest: &str) -> bool { rest.split_whitespace().count() < 16 && unfinished(rest) }
/// seconds without a task after which being called by name may bring up what was left open
pub const NEW_TALK: f64 = 1800.0;
/// how sure the decision model has to be about who the words were for. Its no counts at once, its yes only when the judge says nothing: "turn your music down" sounds like Dive's to it
pub const CERTAIN: f64 = 0.88;
/// from here on a step that the rules let pass is asked about after all
pub const HARMFUL: f64 = 0.75;
/// seconds after a request in which the name alone still belongs to it: "open Notepad ... Dive"
pub const LATE_NAME: f64 = 2.5;
/// seconds a task holds still while it may be corrected
const HOLDS: f64 = 2.5;
/// seconds in which they can say what to answer to a message without the name
const ASKED: f64 = 45.0;
/// seconds after the last task in which Dive listens without its name while they are on a call. Most of what is said there is for the others
const ON_CALL: f64 = 45.0;
/// so many sentences in a row for somebody else, and they have moved on: from then on it takes the name again
const MOVED_ON: u32 = 3;
/// seconds between two sentences that may be one, cut in two by a pause: "open a new thread in" ... "the garden app"
const CUT: f64 = 4.0;
/// seconds in which "no wait, don't" takes back that an app came to the front
const TAKES_BACK: f64 = 10.0;
/// seconds in which a yes, or the name alone, answers "Was that for me?"
const UNSURE: f64 = 8.0;
/// seconds after a task in which words without the name are looked at twice before they are dropped
const CLOSE: f64 = 30.0;
/// seconds from the end of a sentence that may have begun with the name to the end of the one that belongs to it
const SECOND: f64 = 7.0;
/// how loud the others on a call have to be to count as somebody speaking
const SPEAKS: f32 = 0.004;
const UNDO: &str = "They take back what they asked just before. If it is already done, undo exactly that: empty the field, close what you opened, switch it back or press ctrl+z. Do nothing else.";
const EASY: [&str; 11] = ["ctrl+tab", "ctrl+shift+tab", "ctrl+t", "playpause", "nexttrack", "prevtrack", "volumeup", "volumedown", "mute", "win+d", "ctrl+c"];

/// straight after a command, this goes on with it
fn then(text: &str) -> bool {
    hit(re!(r"(?i)^(?:and )?(?:then|after that|also)\b"), text)
}
/// also the steps that began while they talked
fn all_off(text: &str) -> bool {
    hit(re!(r"(?i)(?:never ?mind|forget (?:about )?(?:it|that|everything|what i said)|changed my mind)\W*$"), text)
}
/// may need more than the quickest model
fn hard(text: &str) -> bool {
    hit(re!(r"(?i)\b(?:plan|compare|analy[sz]e|summari[sz]e|rewrite|improve|explain|why|figure|decide|choose|best|organi[sz]e|sort|clean up|draft|essay|email|letter|report|code|script|debug|fix|research|go through|all (?:of )?(?:the|my)|every|each|should i|help me|come up|think|review|proofread|translate|calculate|work out|if|depending|refactor|budget|presentation|outline|brainstorm|suggest|recommend|spreadsheet|itinerary|pros and cons)\b"), text)
}
pub fn needs_thought(text: &str) -> bool {
    hit(re!(r"(?i)\b(?:plan|compare|analy[sz]e|summari[sz]e|rewrite|improve|explain|why|figure|decide|choose|organi[sz]e|clean up|draft|fix|research|go through|every|each|come up|think|review|proofread|translate|calculate|work out|depending|refactor|brainstorm|suggest|recommend|debug)\b"), text)
}
/// Done with one step or two, whatever it is called: "open my email" needs no thought, "answer my email" does.
pub fn plainly_small(rest: &str) -> bool {
    let small = re!(concat!(r"(?i)^(?:(?:please|now|okay|ok|so|and|then|also|can you|could you|would you|will you|go ahead and)[, ]+)*(?:open|close|play|pause|skip|go (?:to|back)|scroll|click|double click|right click|press|hit|copy|paste|undo|redo|save|switch (?:to|back)|show(?! me how)|hide|minimi[sz]e|maximi[sz]e|",
        r"(?:mute|unmute|turn(?: (?:up|down|off|on))?|send|select)(?: (?:the|my|all|this|that))?(?: (?:it|that|this|all|everything|sound|audio|volume|music|song|video|speakers?|pc|computer|mic|microphone|again|on|off|up|down))+(?=\W*$)|start|launch|stop|next|previous|refresh|reload|new tab|zoom|type|search|google|louder|quieter|volume|yes|no|do (?:it|that)|again|make (?:it|that|this) (?:a (?:bit|little) )?(?:louder|quieter|softer|bigger|smaller|brighter|darker)(?=\W*$)|write (?!(?:a|an|the|me|my|up|some|to|back|down|it|that)\b))\b"));
    rest.split_whitespace().count() <= 8 && (hit(small, rest) || !hit(re!(r"(?i)^\W*hey\b"), rest) && hit(small, &plain::bare(rest))) && !needs_thought(rest)
}

/// Where position `at` between the old words lies between the new ones.
pub fn moved<A: AsRef<str>, B: AsRef<str>>(old: &[A], new: &[B], at: usize) -> usize {
    fn low<S: AsRef<str>>(words: &[S]) -> Vec<String> {
        words.iter().map(|w| w.as_ref().to_lowercase().trim_matches(|c| ",.;:!?".contains(c)).to_string()).collect()
    }
    let (a, b) = (low(old), low(new));
    let (mut i, mut j) = (0, 0);
    for (i2, j2, size) in Matcher::new(&a, &b).blocks() {
        if (i < i2 || j < j2) && at <= i2 {
            // between two parts that are the same
            return if at == i2 { j2 } else { (j as i64 + py::round((at - i) as f64 * (j2 - j) as f64 / (i2 - i) as f64)) as usize };
        }
        if size > 0 && at <= i2 + size {
            return j2 + at - i2;
        }
        (i, j) = (i2 + size, j2 + size);
    }
    new.len()
}

fn join<S: AsRef<str>>(words: &[S]) -> String {
    words.iter().map(AsRef::as_ref).collect::<Vec<&str>>().join(" ")
}
fn split(text: &str) -> Vec<String> {
    text.split_whitespace().map(Into::into).collect()
}

impl State {
    /// They may go on without saying the name.
    pub fn open(&self, now: f64) -> bool {
        now < self.window_until && !(self.call && self.linger > 0.0 && now > self.ended_at + ON_CALL && !self.named)
    }
    /// The command, while one runs.
    fn under_way(&self) -> String {
        if self.running { self.command.clone() } else { String::new() }
    }
    /// The last thing Dive did was to say something. What comes next may well be the answer, also when it was no question. The judge decides.
    fn just_spoke(&self) -> bool {
        self.last().is_some_and(|h| h["status"] == "done" && !matches!(h["result"].as_str(), Some("" | "Done")))
    }
    /// This sentence is over.
    pub(crate) fn begin_anew(&mut self) {
        (self.talking, self.dropped, self.upto, self.mark, self.guesses, self.early) = (false, false, 0, 0, 0, 0);
        self.set_apart = false;
        self.attended = Default::default();
        self.awaited = (0, 0); // else the next sentence would be cut where this one was
        self.guessed.clear();
    }
    /// What Dive said last, when these words may be the answer to it.
    fn asked(&self, now: f64) -> String {
        if now - self.ended_at > 60.0 && !(self.linger > 0.0 && self.open(now)) {
            String::new()
        } else if !self.lead.is_empty() && self.question {
            self.lead.clone()
        } else {
            self.result().filter(|r| *r != "Done").unwrap_or("").into()
        }
    }
    fn fresh_view(&self, now: f64) -> Option<Arc<View>> {
        self.view.clone().filter(|_| now - self.view_at < 1.0)
    }
}
/// "Yes, that was for you", after Dive asked.
fn for_dive(text: &str) -> bool {
    hit(re!(r"(?i)^\W*(?:(?:yes|yeah|yep|yup|sure)\W+)?(?:(?:it|that|this)(?:'s| was| is) )?(?:for )?(?:you|dive)\W*$|^\W*i (?:meant|mean|was talking to|am talking to|'m talking to) you\b"), text)
}
/// What the judge and the decision model hear besides the words.
struct Around {
    told: Vec<String>,
    running: bool,
    asked: String,
    view: Option<Arc<View>>,
    aside: bool,
    call: bool,
    since: Option<f64>,
    everyday: String,
    others: Option<f64>,
}

/// A loose end and the words that complete it. With the name it is a sentence of its own.
fn joined(before: &str, text: &str) -> String { if before.is_empty() || strip_wake(text).0 { text.into() } else { format!("{before} {text}") } }

impl Core {
    /// The words of this sentence, after the loose end they complete.
    fn whole(&self, text: &str) -> String {
        let now = self.now();
        let before = self.set(|s| {
            if !s.talking {
                // first words of a new sentence: straight after a command, they may belong to it
                s.began = now;
                (s.talking, s.same_thought, s.cut) = (true, now - s.heard_at < CONTINUES, now - s.heard_at < CUT);
                s.before = s.carry.take().unwrap_or_default();
            }
            s.before.0.clone()
        });
        joined(&before, text)
    }

    fn decide(&self, text: &str, forced: bool) -> (&'static str, String) {
        let now = self.now();
        let (mut named, rest) = hailed(text);
        if named == 2 && self.doubtful() { named = 1 }
        // "Hey Dave" in every hearing is Dave, unless it goes on with an order. Whether that is about something on the screen is looked up in asks_whose()
        if (named == 1 || named == 2 && judge::calls_another(text)) && let Some(ears) = self.ears() && judge::somebody_else(&[vec![text.to_string()], ears.others()].concat(), 3) && !(self.doubtful() && requests(&rest)) {
            self.set(|s| (s.everyday, s.sure) = (String::new(), false));
            return ("ignore", rest);
        }
        // a long sentence that began while they had its ear is for Dive at its end too
        let at = self.get(|s| if s.talking { s.began.min(now) } else { now });
        struct Known { invited: bool, window: bool, same: bool, before: bool, sure: bool, running: bool, asking: bool, question: bool, mode: String }
        let k = self.get(|s| Known {
            invited: forced || s.named && at < s.window_until, window: s.open(at) || s.deciding > 0 || at - s.heard_at < CUT, same: s.same_thought, before: !s.before.0.is_empty(), sure: s.before.1 || s.upto > 0 || !s.vouched.is_empty(),
            running: s.at_work(), asking: s.asking, question: s.question || s.just_spoke(), mode: s.cfg("mode").into(),
        });
        let writing = self.about_writing(&rest).is_some();
        // "What should I write?" What comes right after that is the text. On a call it may be for the others, so there the judge is asked
        let dictates = k.window && !k.running && rest.split_whitespace().nth(1).is_some() && !someone_else(text) && self.get(|s| at - s.ended_at < AFTER_QUESTION && judge::wants_words(&s.asked(at))) && !self.calls();
        let sure = writing || dictates || self.answers(&rest) || k.invited || k.same && then(&rest) && instructs(&rest) || k.sure || named == 2 || (k.running || k.window) && self.names_a_thing(&rest) || k.window && !k.running && !someone_else(text) && self.get(|s| !s.call) && self.agent.only_brings_up(&rest) || self.sides.is_some() && (k.running && wants_mouse(&rest) || named > 0 && asks_model(&rest));
        self.set(|s| {
            s.everyday = if named == 1 { text.into() } else { String::new() }; // begins with the name, but it may be just the ordinary word
            s.sure = sure;
        });
        let forced = writing || dictates || k.invited || (k.same || k.before) && !someone_else(text);
        let (kind, rest) = intent::decide(text, intent::State { mode: &k.mode, forced, running: k.running, asking: k.asking, window: k.window, question: k.question });
        // long after the question, a "no" may be for anybody
        if kind == "no" && !sure && !k.asking && self.get(|s| s.linger > 0.0 && at >= s.window_until - s.linger) { ("command", rest) } else { (kind, rest) }
    }

    pub(crate) fn doubtful(&self) -> bool { self.ears().is_some_and(|e| e.doubtful()) }

    /// A plain yes or no to the question Dive ended with, such as "Want me to try again?", when one is open.
    pub(crate) fn answers(&self, rest: &str) -> bool {
        let now = self.now();
        self.get(|s| s.question && now < s.window_until - s.linger && !s.running) && approval(rest).is_some()
    }

    pub fn on_level(&self, level: f32) {
        let now = self.now();
        {
            let mut at = self.level_at.lock();
            if now - *at <= 0.05 && level != 0.0 {
                return;
            }
            *at = now;
        }
        self.send(json!({"type": "level", "value": (level as f64 * 100.0).round() / 100.0}));
    }

    pub fn on_mic(&self, problem: Option<&str>) {
        // it starts anew once nothing is under way. Until then the microphone counts as blocked, and the ears ask again in three seconds
        let allowed = problem == Some(MIC_ALLOWED);
        if allowed && !self.get(|s| s.running) && self.quiet.work.live().is_empty() {
            return self.send(json!({"type": "again"}));
        }
        let problem = if allowed { Some(MIC_BLOCKED) } else { problem }.filter(|p| !p.is_empty()).map(str::to_string);
        if self.set(|s| std::mem::replace(&mut s.mic_problem, problem.clone()) != problem) {
            self.send(self.listening_event());
            if problem.is_some() {
                let (text, hint) = if problem.as_deref() == Some(MIC_BLOCKED) { (MIC_BLOCKED, "Click me to allow it") } else { ("Can't open the microphone", "Pick another one in Settings, or check that it is plugged in") };
                self.show("error", text, hint, 8.0, &[]);
            }
        }
    }

    /// (kind, words) for the sentence being spoken. Once part of it is under way, the rest belongs to Dive too.
    fn words(&self, text: &str, forced: bool) -> (&'static str, Vec<String>) {
        let text = self.whole(text);
        let (kind, rest) = if self.get(|s| s.upto > 0) { ("command", strip_wake(&text).1) } else { self.decide(&text, forced) };
        let words = split(&rest);
        self.set(|s| {
            if s.upto > 0 {
                // a second hearing can change how many words there are before the point already handed over
                (s.upto, s.mark) = (moved(&s.said, &words, s.upto), moved(&s.said, &words, s.mark));
            }
            s.said.clone_from(&words);
            (if s.dropped { "ignore" } else { kind }, words)
        })
    }

    // --- was that for Dive? ----------------------------------------------------
    /// "Open the build log", with a build-log on the screen: nothing to ask. "Open the door" has no such thing.
    fn names_a_thing(&self, rest: &str) -> bool {
        let (Some(m), now) = (COMMAND.find(rest), self.now()) else { return false };
        let Some(view) = self.get(|s| s.view.clone()).filter(|v| now - v.at <= 5.0) else { return false };
        let said = judge::plain(&rest[m.end()..]);
        let said = re!(r"^(?:the|to|on|my|this|that) ").replace(&said, "");
        said.chars().count() > 3 && view.elements.iter().any(|e| e.role != "text" && judge::plain(&e.name) == said)
    }

    fn around(&self, now: f64) -> Around {
        self.get(|s| Around {
            told: s.told.clone(), running: s.running, asked: s.asked(now), view: s.view.clone(), aside: s.aside, call: s.call, since: (s.ended_at != 0.0).then_some(now - s.ended_at), everyday: s.everyday.clone(),
            others: (s.call && s.others.0 > 0.0).then(|| (s.began - s.others.1.max(s.others.0)).max(0.0)),
        })
    }

    /// Whether they are on a call, as it was at most two seconds ago.
    pub(crate) fn calls(&self) -> bool {
        let now = self.now();
        if self.get(|s| now - s.called_at > 2.0) {
            let call = (self.pc.on_a_call)();
            self.set(|s| (s.call, s.called_at) = (call, now));
        }
        self.get(|s| s.call)
    }

    /// Notices when somebody else on a call speaks, for as long as Dive may be spoken to without its name.
    pub(crate) fn hears_others(&self) {
        let (mut level, mut row) = (None, 0);
        while !self.closed() {
            let now = self.now();
            if !self.get(|s| s.open(now) || s.asking || s.running) || !self.calls() {
                (level, row) = (None, 0);
                self.set(|s| s.others = (0.0, 0.0));
                self.until(now + 1.0, || false);
                continue;
            }
            let Some(make) = &self.pc.others else { return };
            if level.is_none() { self.set(|s| s.others = (now, 0.0)) }
            row = if level.get_or_insert_with(|| make())() > SPEAKS { row + 1 } else { 0 };
            if row > 1 { self.set(|s| s.others.1 = now) }
            self.until(now + 0.12, || false);
        }
    }
    /// Whose voice the sentence is that was just heard. With the key held it is theirs.
    pub(crate) fn speaker(&self, forced: bool) -> Speaker {
        if forced { Speaker::Theirs } else if self.get(|s| s.on("my_voice")) { self.ears().map_or(Speaker::Unknown, |e| e.speaker()) } else { Speaker::Unknown }
    }

    /// Whether those are somebody else's words, going by the voice. A short sentence says little about that: "actually make it one fifty" right after a task got 0.12 where 0.45 is
    /// certain. So what comes soon after one and goes on from it or puts it right is left to the judge, who is told of the voice.
    fn elses(&self, speaker: Speaker, kind: &str, words: &str) -> bool {
        let soon = || { let now = self.now(); kind == "command" && { let words = re!(r"(?i)^(?:(?:ok|okay|right|alright|so|oh|uh|um|now|well)[, ]+)+").replace(words, ""); FIX.is_match(&words) || ADDS.is_match(&words) || then(&words) || self.get(|s| s.told.last().is_some_and(|t| dive_words::lanes::follows(&words, t))) } && !self.calls() && self.get(|s| !s.asking && (s.running || s.ended_at != 0.0 && now - s.ended_at < CLOSE)) };
        speaker == Speaker::Another || speaker == Speaker::NotCaller && !soon()
    }

    /// Ask, once for the same words. Nothing waits here.
    fn who_for(&self, rest: &str) {
        self.calls();
        let (words, rest, strange) = (rest, rest.to_string(), matches!(self.speaker(false), Speaker::Unsure | Speaker::NotCaller));
        let (whole, before) = self.get(|s| (s.upto == 0, s.before.0.clone()));
        let heard: Vec<String> = if whole { self.ears().map(|e| e.others().iter().filter(|o| !o.is_empty()).map(|o| joined(&before, o)).collect()).unwrap_or_default() } else { vec![] };
        let Some(me) = self.me.upgrade() else { return };
        let around = self.around(self.now());
        self.judge.ask(words, self.asking(Box::new(move || me.asks_whose(&rest, &heard, strange, around))));
        self.consider(words);
    }
    /// The question whose words these are, with the window they are looking at.
    /// a: how things were when they said it. By now the next sentence may have begun.
    fn asks_whose(&self, rest: &str, heard: &[String], strange: bool, mut a: Around) -> ForWhom {
        let now = self.now();
        if self.get(|s| s.view.is_none() || now - s.view_at > 5.0) && let Ok(view) = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| self.eyes.look(0.35, None, &[]))) {
            let now = self.now();
            self.set(|s| (s.view, s.view_at) = (Some(Arc::new(view)), now));
            a.view = self.get(|s| s.view.clone());
        }
        let names = judge::telling(rest, a.view.iter().flat_map(|v| &v.elements).map(|e| e.name.as_str()));
        let (called, notes) = (wake::called(), self.kept_there());
        let context = Context {
            heard, told: &a.told, running: a.running, asked: &a.asked, window: a.view.as_ref().map_or("", |v| &v.title), names: &names, aside: a.aside, call: a.call, since: a.since, called: called.as_deref(), everyday: !a.everyday.is_empty(), others: a.others, strange, notes: &notes,
        };
        let person = !a.everyday.is_empty() && judge::somebody_else(heard, 3);
        let question = judge::question(if a.everyday.is_empty() { rest } else { &a.everyday }, context);
        ForWhom { text: question, close: !a.everyday.is_empty() && called.is_none() || a.running || a.since.is_some_and(|s| s < CLOSE), no: person && !judge::is_there(rest, &names) }
    }

    // --- the decision model: who, how hard, and whether out of their way -----------
    /// Has the decision model read this sentence. Once for the same words, and nothing waits here.
    pub(crate) fn consider(&self, rest: &str) {
        if self.decider.on() {
            let a = self.around(self.now());
            let known = deciding::Known {
                told: a.told, running: a.running, asked: a.asked, window: a.view.map_or(String::new(), |v| v.title.clone()), call: a.call, called: wake::called(), everyday: !a.everyday.is_empty(), since: a.since, aside: a.aside,
            };
            self.readings.ask(rest, self.asking(deciding::reading(rest, &known)));
        }
    }

    /// What it said about these words, or None. It may be asked only now.
    pub(crate) fn reading(&self, rest: &str) -> Option<Reading> {
        self.consider(rest);
        self.until(self.now() + 0.6, || !self.readings.busy(rest));
        self.readings.answer(rest, 0.0)
    }

    /// How much thought it needs, which decides between Haiku, Sonnet and Opus. Haiku only gets what is plainly small: on 180 spoken tasks Sonnet answered as fast, 1.9 s, and
    /// did 94 of 100 right where what began with Haiku got 62. The decision model is only waited for when it may be one for Opus.
    pub fn level(&self, rest: &str) -> String {
        let small = plainly_small(rest);
        if self.get(|s| s.cfg("model") != "auto") || small && !self.unclear(rest) {
            return "quick".into();
        }
        if small { return "careful".into() }
        if !instructs(rest) && rest.split_whitespace().count() > 2 {
            // talk, not an order. Sonnet is the better colleague and answers almost as fast
            let got = if self.decider.on() { self.readings.answer(rest, 0.0) } else { None };
            return if got.is_some_and(|g| g.level == "deep") { "deep" } else { "careful" }.into();
        }
        let got = if hard(rest) { self.reading(rest) } else if self.decider.on() { self.readings.answer(rest, 0.0) } else { None };
        if got.is_some_and(|g| g.level == "deep") { "deep" } else { "careful" }.into()
    }

    /// The models heard it quite differently, or were not even sure of the name. Then it takes more thought to know what they said than to do it.
    fn unclear(&self, rest: &str) -> bool {
        let Some(ears) = self.ears() else { return false };
        let others: Vec<f64> = ears.others().iter().map(|o| judge::plain(&strip_wake(o).1)).filter(|o| !o.is_empty()).map(|o| ratio(&o, &judge::plain(rest))).collect();
        ears.doubtful() || !others.is_empty() && others.iter().sum::<f64>() / (others.len() as f64) < 0.8
    }

    /// Whether it is put like something for Dive, for when no model answers.
    fn by_rules(&self, rest: &str) -> bool {
        COMMAND.is_match(rest) || PLAINLY.is_match(rest) || self.get(|s| s.running) && interrupts(rest, &self.get(|s| s.command.clone()))
    }

    /// Was that for Dive? The judge decides, unless the decision model is sure sooner that it was not. None without an answer.
    pub fn meant(&self, rest: &str) -> Option<For> {
        let mut said = None;
        let (began, by_rules) = (self.now(), self.by_rules(rest) && !self.doubtful());
        self.until(began + judge::PATIENCE, || {
            if by_rules && self.now() - began > judge::LONGEST { return true }
            said = self.judge.answer(rest, 0.0);
            if said.is_none() && self.readings.answer(rest, 0.0).is_some_and(|g| g.dive < 1.0 - CERTAIN) {
                said = Some(For::Other);
            }
            said.is_some() || !self.judge.busy(rest) && !self.readings.busy(rest)
        });
        said.or_else(|| self.readings.answer(rest, 0.0).filter(|g| g.dive > CERTAIN).map(|_| For::Dive))
    }

    /// A step that no rule stops, at a place where it may still cost them something. True when they should be asked.
    pub fn harmful(&self, a: &Value, view: &View, title: &str) -> bool {
        let command = self.get(|s| s.command.clone());
        let (state, questions) = deciding::gate(&command, &dive_agent::describe(a, Some(view)), title);
        deciding::harm(self.decider.ask((&state, questions), 0.6).as_ref()) >= HARMFUL
    }

    /// Whether a step is what they ordered. None: nobody could tell in time, so they are asked.
    pub fn ordered(&self, step: &str) -> Option<judge::Ruling> {
        // Haiku is 0.3 s quicker and once took Ivan for Ivy, see `ordered` in dive-live
        let reply = self.agent.who_well(step, judge::ORDERED).or_else(|_| self.agent.who_for(step, judge::ORDERED));
        self.agent.trace("ordered", &format!("{step}\n=> {reply:?}"));
        judge::ruling(&reply.ok()?)
    }

    /// An answer came in while they may still be talking. A yes shows their words from here on.
    pub(crate) fn judged(&self, words: &str, verdict: Option<For>) {
        if verdict == Some(For::Dive) && self.set(|s| {
            let theirs = s.talking && !s.sure && judge::plain(&join(&s.said)).starts_with(&judge::plain(words));
            if theirs {
                s.vouched = words.into();
            }
            theirs
        }) {
            self.prick(false);
        }
    }

    /// One ear up: it hears someone, and does not take it as meant for it.
    pub(crate) fn prick(&self, on: bool) {
        if self.set(|s| std::mem::replace(&mut s.pricked, on) != on) {
            self.send(json!({"type": "overhear", "on": on}));
        }
    }

    /// The sentence is over and did not carry Dive's name. Finds out on a thread of its own whether it was for Dive, and only then carries it out.
    pub(crate) fn settle(&self, mut rest: String, then: String, along: bool) {
        self.who_for(&rest);
        let doubtful = !along && self.get(|s| !s.everyday.is_empty());
        let (began, mended) = (self.now(), self.agent.mended());
        let turn = self.set(|s| {
            s.deciding += 1;
            s.turn.0 += 1;
            s.turn.0 - 1
        });
        self.go("settle", move |c| {
            struct Done<'a>(&'a Core, bool);
            impl Drop for Done<'_> {
                fn drop(&mut self) {
                    let c = self.0;
                    c.set(|s| {
                        s.deciding -= 1;
                        s.turn.1 += 1;
                    });
                    if c.set(|s| { if !s.running { s.quietly.clear() } s.quietly.is_empty() }) { c.prick(false) }
                    c.release();
                    if self.1 {
                        c.agent.speaking(false);
                    }
                }
            }
            c.until(EVER, || c.get(|s| s.turn.1 == turn));
            let _done = Done(c, along);
            // the name was not clear and the first sentence alone was for nobody: "we're nearly out of the flea stuff. Get another twenty in"
            let half = c.set(|s| std::mem::take(&mut s.half));
            if !along && !doubtful && !half.0.is_empty() && began - half.1 < SECOND {
                rest = format!("{}. {rest}", half.0.trim_end_matches(['.', ' ']));
                c.set(|s| s.everyday.clone_from(&rest));
                c.who_for(&rest);
                c.set(|s| s.everyday.clear());
            }
            let said = c.meant(&rest);
            let (yes, by_model) = match said {
                Some(who) => (who == For::Dive, true),
                // no answer: go by how it was put, and let the model look again
                None => (c.by_rules(&rest), false),
            };
            if c.closed() || c.get(|s| s.called_off > began) {
                return;
            }
            c.set(|s| {
                s.aside = !yes;
                s.strikes = if yes { 0 } else { s.strikes + 1 };
                if s.strikes >= MOVED_ON && s.linger > 0.0 && !s.running {
                    (s.strikes, s.window_until, s.question) = (0, 0.0, false);
                }
            });
            if !yes {
                c.agent.overhear(&rest);
                if doubtful { c.set(|s| s.half = (rest.clone(), began)) }
            }
            if said == Some(For::Unsure) && !along && c.free() {
                let now = c.now();
                c.set(|s| (s.unnamed, s.unsure_until) = ((rest.clone(), now), now + UNSURE));
                c.show("say", "Was that for me?", "", 5.0, &[("small", json!(true))]);
            }
            if yes {
                if doubtful {
                    if let Some(ears) = c.ears() { ears.did_call() }
                    c.set(|s| if !s.running { s.quietly.clone_from(&rest) });
                }
                c.agent.set_named(by_model);
                c.agent.set_by_name(false);
                c.agent.set_again(&then);
                c.agent.set_mended(&mended);
                let now = c.now();
                if !c.set(|s| {
                    s.heard_at = now;
                    s.running
                }) {
                    c.agent.speaking(false);
                }
                c.submit_as(&rest, along, true, true);
            }
        });
    }

    /// Is this worth hearing twice? Anything for Dive, or that starts like its name.
    pub fn worth(&self, text: &str, forced: bool) -> bool {
        forced || self.access_worth(text, forced) || self.get(|s| s.asking || s.teaching.is_some() || s.upto > 0) || self.decide(&self.whole(text), forced).0 != "ignore" || wake::maybe(text)
    }

    fn hold_still(&self) {
        self.theirs.hold_until(self.now() + HOLDS);
    }

    pub fn on_partial(&self, text: &str, forced: bool) {
        let _one = self.hearing();
        if self.get(|s| s.teaching.is_some() || forced && s.chord) || self.access_partial(text, forced) {
            return;
        }
        let (kind, words) = self.words(text, forced);
        if self.get(|s| s.asking && s.upto == 0) {
            return self.ask_view(&join(&words), None);
        }
        // "computer" so far, perhaps on its way to "computer science"
        if !matches!(kind, "command" | "wake") || kind == "wake" && wake::called().is_some() && text.split_whitespace().count() == 1 && !forced {
            return;
        }
        let (sure, running, upto, mark) = self.set(|s| {
            s.scout_on = true;
            (s.sure, s.running, s.upto, s.mark)
        });
        self.decider.warm();
        if !sure {
            // not shown and not acted on, until it is clear who it is for. A task only holds still if this may be a correction
            self.prick(true);
            if running && FIX_COMING.is_match(&join(&words[..words.len().min(4)])) {
                self.hold_still();
            }
            return;
        }
        let apart = kind == "command" && upto == 0 && self.apart(&join(&words));
        if self.set(|s| std::mem::replace(&mut s.set_apart, apart)) != apart && apart {
            // the task has nothing to wait for. The first words may have sounded as if it had
            if self.agent.talking() {
                self.agent.speaking(false);
            }
            self.release();
            self.side_ready();
        }
        if kind == "command" && !apart {
            self.agent.speaking(true);
            // work for the background goes there in one piece
            if !self.quiet.on() && !MAYBE.is_match(&join(from(&words, upto))) {
                let listens = self.agent.listens();
                match list::by_rules(&words, upto, mark, listens) {
                    0 => if listens { self.attend(&words, upto, mark) },
                    end => if !self.ours(&join(words.get(upto..end).unwrap_or(&[]))) { self.take(&words, end) },
                }
            }
        }
        let (running, upto) = self.get(|s| (s.running, s.upto));
        let speech = join(from(&words, upto));
        if running && !apart && list::puts_right(&words, upto, self.get(|s| s.mark)) {
            self.hold_still(); // while being corrected
        }
        // the step being said now; finished ones are in the list of steps
        let speech = if speech.chars().count() > 150 { format!("… {}", after_space(py::tail(&speech, 150))) } else { speech };
        self.set(|s| s.speech.clone_from(&speech));
        if apart && let Some(below) = self.get(State::below) {
            return self.show("listening", &speech, "", 0.0, &[("under", below), ("raw", json!(text))]); // these words are not for the task, which goes on
        }
        self.show("listening", &speech, &if upto == 0 { self.get(State::under_way) } else { String::new() }, 0.0, &[("raw", json!(text))]);
    }

    /// One at a time: the listener answers on a thread of its own, and what it found may not be taken twice.
    fn hearing(&self) -> parking_lot::ReentrantMutexGuard<'_, ()> {
        let mut got = None;
        self.until(EVER, || { got = self.hearing.try_lock(); got.is_some() });
        got.unwrap_or_else(|| self.hearing.lock())
    }
    /// Asks the listener what is finished in the words so far, when something may be.
    fn attend(&self, words: &[String], upto: usize, mark: usize) {
        let awaited = self.get(|s| s.awaited);
        if awaited.1 > 0 && awaited.0 == upto {
            self.finished(words, upto, awaited.1);
            if self.get(|s| s.upto != upto) { return }
        }
        let (now, cuts) = (self.now(), list::cuts(words, upto, mark));
        if !list::asks(words, upto, &cuts) || !self.set(|s| {
            let asks = !s.attending && now - s.attended_at >= list::APART && list::news(&s.attended, &cuts, words.len());
            if asks { (s.attending, s.attended_at, s.attended) = (true, now, (cuts.clone(), words.len())) }
            asks
        }) { return }
        let window = self.get(|s| s.view.as_ref().map(|v| v.title.clone())).unwrap_or_default();
        let question = list::question(words, upto, &cuts, &window, &join(&words[..upto]));
        let words = words.to_vec();
        self.go("attend", move |c| {
            let reply = c.agent.who_for(&question, list::PROMPT);
            c.agent.trace("listened", &format!("{question}\n=> {reply:?}"));
            let end = reply.ok().and_then(|r| list::finished(&r, &cuts));
            c.set(|s| s.attending = false);
            if let Some(end) = end { c.finished(&words, upto, end) }
        });
    }
    /// The listener found that everything up to here is finished. They have talked on since, so it has to hold still.
    fn finished(&self, words: &[String], upto: usize, end: usize) {
        let _one = self.hearing();
        // after a pause the whole of it is with the model already, and a piece of it would only be asked again
        let said = self.get(|s| (s.talking && s.sure && !s.dropped && !s.set_apart && !s.asking && s.upto == upto && s.mark < s.said.len() && list::holds(&s.said, words, end)).then(|| s.said.clone()));
        let Some(said) = said else { return self.agent.trace("not taken", &self.get(|s| format!("talking {} sure {} mark {} of {}", s.talking, s.sure, s.mark, s.said.len()))) };
        let rest = join(from(&said, upto));
        if self.closed() || self.quiet.on() || MAYBE.is_match(&rest) || self.ours(&join(&said[upto..end])) { return }
        // more has been said since the question, and it may belong to it. Then it waits for what comes next
        let cut = list::settled(&said, upto, self.get(|s| s.mark), end);
        self.set(|s| s.awaited = if cut.is_none() { (upto, end) } else { (0, 0) });
        let Some(end) = cut else { return };
        self.take(&said, end);
    }

    /// Everything up to here is certain, so it can start while the user talks on.
    fn take(&self, words: &[String], end: usize) {
        let upto = self.set(|s| { s.guessed.clear(); std::mem::replace(&mut s.upto, end) });
        let part = join(words.get(upto..end).unwrap_or(&[]));
        let part = part.trim_matches(|c| " ,.;:".contains(c));
        self.agent.trace("taken", part);
        self.agent.set_mended("");
        self.tell_agent();
        self.submit_as(part, true, false, true);
    }

    /// Haiku can start on the words as they were first heard. If the last ones differ, on_pause asks again; if not, that time is won.
    pub fn on_early(&self, text: &str, forced: bool) {
        let _one = self.hearing();
        if self.get(|s| s.teaching.is_some() || forced && s.chord) || self.access_early(text, forced) {
            return;
        }
        let (kind, words) = self.words(text, forced);
        if self.get(|s| s.upto == 0 && !s.asking) && self.unsays(&join(&words)).is_some() { return } // no model is needed for that
        let now = self.now();
        let (upto, view) = self.get(|s| (s.upto, s.fresh_view(now)));
        let mut rest = join(from(&words, upto));
        if kind == "reply" {
            return self.weigh(&rest);
        }
        if kind != "command" {
            return;
        }
        rest = self.mended(&rest);
        if rest.is_empty() {
            return;
        }
        let (sure, running) = self.get(|s| (s.sure, s.running));
        if !sure && words.len() > 1 {
            self.who_for(&rest);
        }
        if silence_needed(&rest, None) > 1.0 || self.about_writing(&rest).is_some() {
            return;
        }
        self.times.early(self.now(), self.spoke());
        if upto == 0 && self.apart(&rest) {
            if sure && let Some(view) = view && self.get(|s| s.early < 3) {
                self.set(|s| s.early += 1);
                self.tell_agent();
                self.guess_beside(&rest, &view, true);
            }
        } else if running {
            if sure && !FIX.is_match(&rest) && !STOP.is_match(&rest) && !self.needs_more(&rest) {
                if !self.answers_already(&rest) { self.agent.set_tentative(&rest) } // the next step of what is under way
            }
        } else if let Some(view) = view && self.get(|s| s.early < 3) {
            self.tell_agent(); // how the sentence before this one was heard says nothing about these words
            let quick = self.agent.fast_actions(&rest, Some(&view));
            if does(&quick) {
                // whose voice it is shows only at the pause. Until then the name has to say that it is for Dive
                if forced || strip_wake(text).0 || self.get(|s| s.named) { self.ahead(&rest, &quick.unwrap_or_default()) }
                return;
            }
            self.set(|s| s.early += 1);
            self.guess(&rest, view, true);
        }
    }

    /// "Go to Chrome" is as good as certain at the first pause, and to bring a window to the front harms nothing. So it is there while the sentence is still looked at for the name.
    fn ahead(&self, rest: &str, quick: &[Value]) {
        let [one] = quick else { return };
        let Some(app) = one["app"].as_str().filter(|_| one["a"] == "open") else { return };
        if self.get(|s| !s.sure || s.running || s.asking || s.call || s.upto > 0 || s.ahead.is_some() || s.deciding > 0) { return }
        if let Some(was) = self.agent.open_now(app) {
            self.times.ahead(self.now());
            self.set(|s| (s.ahead, s.view) = (Some((app.into(), judge::plain(rest), was)), None)); // what was seen is of the other window
        }
    }
    /// The whole sentence is there. When it was about something else, the window from before comes back.
    fn was_ahead(&self, kind: &str, rest: &str) {
        let Some((app, early, was)) = self.set(|s| s.ahead.take()) else { return };
        if kind == "command" && plain::put_off(rest).is_none() && (judge::plain(rest).starts_with(&early) || self.agent.fast_actions(rest, None).is_some_and(|q| matches!(&q[..], [one] if one["app"] == app.as_str()))) { return }
        self.agent.back_now(was);
    }

    /// Whether these words take back what was asked just before: the command, if it did no more than bring up an app, and whether they put off something that has only begun.
    fn unsays(&self, words: &str) -> Option<(Option<String>, bool)> {
        let now = self.now();
        let (soon, recent, off, begins, last) = self.get(|s| (s.same_thought && !s.question, now - s.heard_at < TAKES_BACK, !s.running && now - s.called_off < CUT, s.running || s.deciding > 0, s.told.last().cloned()));
        if off && (plain::not_now(words) || plain::only_no(words)) { return Some((None, true)) } // the rest of the words that called it off
        let later = soon && plain::not_now(words);
        if !(later || recent && (takes_back(words) || plain::undoes(words)) || soon && plain::no_order(words)) { return None }
        let (brought, later) = (last.filter(|l| self.agent.only_brings_up(l)), later && begins);
        (brought.is_some() || later).then_some((brought, later))
    }
    /// What comes right after a command may take it back: "no wait, don't", "not now", or "is what I told him yesterday" after "open Discord". Bringing an app to the front is taken back here, at once and without a model.
    fn unsaid(&self, words: &str) -> bool {
        let Some((brought, later)) = self.unsays(words) else { return false };
        let (now, running) = (self.now(), self.get(|s| s.running));
        let back = brought.is_some_and(|last| self.agent.switch_back(&last));
        if !back && !later { return false }
        if back { self.agent.push_aside("they took back what they asked last, so the window from before is in front again") }
        self.set(|s| {
            s.begin_anew();
            s.vouched.clear();
            s.called_off = now;
        });
        self.agent.speaking(false);
        self.prick(false);
        self.release();
        if running { self.stop() } else { self.show("listening", "", "Dropped", AFTER_NAME, &[]) }
        true
    }

    /// The words without what they took back. "" when nothing is left.
    fn mended(&self, rest: &str) -> String {
        if takes_back(rest) {
            // about what was asked before this sentence
            self.agent.set_mended(&here(UNDO));
            return rest.into();
        }
        let m = mend(rest);
        self.agent.set_mended(&note(&m));
        m.text
    }

    /// When they last spoke, and how far the ears are behind.
    fn spoke(&self) -> (f64, f64) { self.ears().map_or((0.0, 0.0), |e| e.spoke()) }

    /// How sure it is that these words are for Dive, and what they sounded like the other time.
    fn tell_agent(&self) {
        let other = match self.ears() {
            Some(ears) if self.get(|s| s.upto == 0) => ears.others().iter().map(|o| strip_wake(&self.whole(o)).1).filter(|o| !o.is_empty()).collect::<Vec<_>>().join(dive_agent::patterns::OR),
            _ => String::new(),
        };
        let (sure, by_name) = self.get(|s| (s.sure, s.sure && s.vouched.is_empty()));
        self.agent.set_named(sure);
        self.agent.set_by_name(by_name);
        self.agent.set_again(&other);
    }

    /// A short pause. The sentence may be over, so get ahead: Haiku starts now, and its actions wait until it is certain.
    /// Returns the seconds of quiet that end the sentence, or None to leave that to the ears.
    pub(crate) fn paused(&self, text: &str, forced: bool) -> Option<f64> {
        let _one = self.hearing();
        if self.get(|s| s.teaching.is_some()) {
            return Some(0.5);
        }
        let (kind, words) = self.words(text, forced);
        // somebody else's words begin nothing
        if self.elses(self.speaker(forced), kind, &join(&words)) && !matches!(kind, "stop" | "no") && self.get(|s| s.upto == 0) && !strip_wake(text).0 {
            return None;
        }
        let (upto, asking, running, sure, listens) = self.set(|s| {
            s.mark = words.len();
            (s.upto, s.asking, s.running, s.sure, s.phase_is(&["listening"]))
        });
        let rest = join(from(&words, upto));
        if kind == "wake" && !listens {
            self.show("listening", "", &self.get(State::under_way), 0.0, &[]);
        }
        if asking && upto == 0 {
            if kind == "reply" && self.sides.is_some() && asks_model(&rest) {
                return Some(0.3);
            }
            if kind == "reply" {
                self.weigh(&rest);
            }
            return match kind {
                "yes" => Some(0.35),
                "weak" => Some(ONE_WORD),
                "no" => Some(if words.len() < 2 { ONE_WORD } else { 0.35 }),
                _ => None,
            };
        }
        if kind != "stop" && upto == 0 && self.unsays(&join(&words)).is_some() { return Some(0.3) }
        if kind == "no" {
            return Some(0.5);
        }
        if kind == "stop" || kind == "command" && running && STOP.is_match(&rest) {
            return Some(0.0);
        }
        if kind != "command" || rest.is_empty() || silence_needed(&rest, None) > 1.0 {
            return None;
        }
        let rest = self.mended(&rest);
        if rest.is_empty() {
            return None;
        }
        if !sure {
            self.who_for(&rest);
        }
        if sure && (asks_model(&rest) || running && wants_mouse(&rest) || self.about_writing(&rest).is_some()) {
            return Some(0.3); // nobody has to be asked for that
        }
        let apart = upto == 0 && self.apart(&rest);
        if running && !apart {
            if !sure {
            } else if FIX.is_match(&rest) {
                self.take(&words, words.len());
                self.release();
            } else if !self.needs_more(&rest) {
                if !self.answers_already(&rest) { self.agent.set_tentative(&rest) }
            }
            return None;
        }
        let now = self.now();
        let view = self.get(|s| s.fresh_view(now));
        self.times.pause(now, self.spoke());
        if !running { self.tell_agent() } // with the other ways it was heard, one of which may name an app that is there
        if let Some(quick) = self.agent.fast_actions(&rest, view.as_deref()).filter(|q| !q.is_empty()) {
            self.ahead(&rest, &quick);
            let harmless = quick.iter().all(|a| matches!(a["a"].as_str(), Some("scroll" | "open")) || a["k"].as_str().is_some_and(|k| EASY.iter().any(|e| here(e) == k)));
            if self.ears().is_some_and(|e| e.done() < 0.5) {
                return None; // the voice says there is more to come
            }
            // "close the tab ... about cats" must not close this one
            return if harmless { Some(0.2) } else if plain::open_ended(&quick) { None } else { Some(0.3) };
        }
        if let Some(view) = view && self.get(|s| s.guesses < 4) {
            self.set(|s| s.guesses += 1);
            self.tell_agent();
            if apart { self.guess_beside(&rest, &view, false) } else { self.guess(&rest, view, false) }
        }
        None
    }

    /// Whether the answer that is on its way is still the right one: they have gone on with the next thing, and the listener is about to find that this one is finished.
    /// A new question would throw that answer away, and the first thing would begin two seconds later.
    fn answers_already(&self, rest: &str) -> bool {
        let listens = self.agent.listens();
        self.set(|s| {
            let kept = listens && list::goes_on(&s.guessed, rest);
            if !kept { s.guessed = rest.into() }
            kept
        })
    }

    /// A head start, by the model that will carry it out. Nobody starts early on what may go to the background.
    fn guess(&self, rest: &str, view: Arc<View>, early: bool) {
        if self.answers_already(rest) { return }
        if self.goes_back(rest) != 0 {
            return; // it is about another window than this look
        }
        if self.quiet.on() || MAYBE.is_match(rest) {
            return self.consider(rest);
        }
        if self.get(|s| s.cfg("model") != "auto") || plainly_small(rest) {
            self.agent.set_level("quick");
            return self.agent.guess(rest, &view, early);
        }
        let rest = rest.to_string();
        self.go("sized", move |c| {
            let level = c.level(&rest);
            if c.get(|s| !s.running && s.talking) {
                c.agent.set_level(&level);
                c.agent.guess(&rest, &view, early);
            }
        });
    }

    pub fn on_heard(&self, text: &str, forced: bool) {
        let _one = self.hearing();
        let text = if forced && self.get(|s| s.chord) { "" } else { text }; // they pressed a combination, and somebody happened to talk
        // the sentence on show gets its last form
        if self.get(|s| s.state["raw"].is_string() || s.asking && s.state["heard"].as_str().is_some_and(|h| !h.is_empty())) { self.send(json!({"type": "heard", "text": text})) }
        if self.get(|s| s.teaching.is_some()) {
            return if text.trim().is_empty() { } else { self.taught(text) };
        }
        if self.access_heard(text, forced) {
            return;
        }
        self.set(|s| {
            s.scout_on = false;
            s.cut &= !strip_wake(text).0; // with the name it is a sentence of its own
        });
        let (mut kind, words) = self.words(text, forced);
        self.times.heard(self.now(), self.spoke(), self.get(|s| s.began), strip_wake(text).0 && kind != "ignore", forced);
        self.was_ahead(kind, &join(&words));
        let (named, speaker) = (strip_wake(text).0, self.speaker(forced));
        let ends = matches!(kind, "stop" | "no") || STOP.is_match(&join(&words)); // anybody may stop it
        if named && kind != "ignore" && !(speaker == Speaker::Another && self.calls()) && let Some(ears) = self.ears() { if self.get(|s| s.everyday.is_empty()) { ears.called() } else { ears.perhaps_called() } }
        if (speaker == Speaker::Another || !named && self.elses(speaker, kind, &join(&words))) && !ends && self.get(|s| s.upto == 0) {
            if self.get(|s| s.asking) {
                self.set(State::begin_anew);
                return self.ask_view("", Some("That didn’t sound like you"));
            }
            // somebody else in the room may use it by its name, but nobody out of a loudspeaker
            if !named || self.calls() {
                if named { self.on_the_side("That didn’t sound like you") }
                kind = "ignore";
            }
        } else if (forced || named && !self.doubtful()) && kind != "ignore" && let Some(ears) = self.ears().filter(|_| self.get(|s| s.on("my_voice"))) {
            ears.learn();
        }
        if self.set(|s| {
            let answers = s.asking && s.upto == 0;
            if answers {
                (s.talking, s.dropped, s.mark, s.guesses, s.early) = (false, false, 0, 0, 0);
                s.vouched.clear();
            }
            answers
        }) {
            // the task asked in the middle of this sentence, and would go on waiting for its end after the answer
            self.agent.speaking(false);
            return self.answered(kind, &join(&words), forced);
        }
        if self.for_a_message(text, kind, &join(&words), forced) { return }
        if speaker != Speaker::Another && self.get(|s| s.upto == 0) && self.unsaid(&join(&words)) { return }
        let upto = self.get(|s| s.upto);
        let (along, mut rest, now) = (upto > 0, join(from(&words, upto)), self.now());
        if kind == "ignore" && !rest.is_empty() { self.agent.overhear(&rest) }
        // "Was that for me?" "Yes." On a call a mere yes is for the others there
        if self.get(|s| now < s.unsure_until) {
            let yes = kind == "wake" || !matches!(speaker, Speaker::Another | Speaker::NotCaller) && (for_dive(text) || matches!(approval(&strip_wake(text).1), Some("yes" | "weak")) && (named || !self.calls()));
            let no = !yes && approval(&strip_wake(text).1) == Some("no");
            let meant = self.set(|s| { if yes || no || kind == "command" { s.unsure_until = 0.0 } s.sure |= yes; std::mem::take(&mut s.unnamed.0) });
            if yes && !meant.is_empty() { (kind, rest) = ("command", meant) } else if no { kind = "ignore" } else { self.set(|s| s.unnamed.0 = meant) }
        }
        // it goes on from a sentence that may have begun with the name
        if kind == "ignore" && !named && !rest.is_empty() && !along && speaker != Speaker::Another && self.get(|s| !s.half.0.is_empty() && now - s.half.1 < SECOND) { kind = "command" }
        if kind == "ignore" && requests(&rest) {
            self.set(|s| s.unnamed = (rest.clone(), now));
        } else if kind == "wake" && let Some(late) = self.set(|s| {
            let late = (now - s.unnamed.1 < LATE_NAME).then(|| s.unnamed.0.clone());
            s.sure |= late.is_some();
            late
        }) {
            (kind, rest) = ("command", late);
        }
        if kind == "command" && !rest.is_empty() {
            let mut left = self.mended(&rest);
            if left.is_empty() {
                // all of it called off
                let everything = along && all_off(&rest);
                let waited = !self.get(|s| s.running) && self.quiet.unwait(&rest);
                self.set(|s| {
                    s.begin_anew();
                    s.vouched.clear();
                });
                self.agent.speaking(false);
                self.prick(false);
                self.release();
                let running = self.set(|s| {
                    (s.named, s.window_until, s.heard_at) = (true, now + AFTER_NAME, 0.0); // "actually never mind ... open Spotify" needs no name
                    s.running
                });
                return if everything && running {
                    self.stop()
                } else if !running && !waited {
                    self.show("listening", "", "Dropped", AFTER_NAME, &[])
                };
            }
            if takes_back(&rest)
                && self.set(|s| {
                    s.called_off = now;
                    s.deciding > 0 && !s.running
                }) {
                    (kind, left) = ("no", String::new()); // what they mean has not even begun
                }
            rest = left;
            self.tell_agent();
        }
        // after the last step they may have turned to someone else
        let sure = self.set(|s| {
            s.vouched.clear();
            s.sure
        }) && !(along && !rest.is_empty() && !(instructs(&rest) || FIX.is_match(&rest) || ADDS.is_match(&rest)));
        if kind == "command" && !rest.is_empty() && !sure && !forced && !STOP.is_match(&rest) && (along || !waits(&rest)) && !self.answers(&rest) {
            self.set(State::begin_anew);
            return self.settle(rest, self.agent.again(), along);
        }
        self.set(State::begin_anew);
        self.heard(kind, &rest, forced, along);
        self.prick(false);
        self.agent.speaking(false); // after the last words are handed over
    }

    /// They were just asked what to say to somebody, so what comes next is most likely that. Taken as words for Dive, "ignore it" would be dropped, "no" would turn down
    /// something else, and "yes, they are" would be for somebody in the room.
    fn for_a_message(&self, text: &str, kind: &str, words: &str, forced: bool) -> bool {
        let (now, sure) = (self.now(), forced || strip_wake(text).0);
        if words.is_empty() || matches!(kind, "wake" | "stop") || !self.get(|s| s.question && if s.talking { s.began.min(now) } else { now } < s.window_until && s.upto == 0 && !s.dropped && !s.running) { return false }
        let (by_key, orders) = (self.get(|s| s.cfg("mode") == "key"), instructs(words));
        // on a call, a mere "yes, that's fine" is for the others there
        if !sure && (by_key || intent::someone_else(words) || !orders && (self.pc.on_a_call)()) || !self.post.hears(words, sure, kind == "command") { return false }
        let listened = self.set(|s| {
            s.begin_anew();
            s.vouched.clear();
            s.scout_on = false;
            s.releases.push(now + 0.05);
            if sure { s.heard_at = now }
            s.phase_is(&["listening"])
        });
        self.prick(false);
        self.agent.speaking(false);
        if listened && !sure { self.idle() }
        true
    }

    pub fn heard(&self, kind: &str, rest: &str, forced: bool, along: bool) {
        let now = self.now();
        let (kind, listened, running) = self.set(|s| {
            let stops = kind == "command" && s.at_work() && STOP.is_match(rest);
            if kind == "command" {
                s.heard_at = now;
            }
            if kind != "wake" {
                s.releases.push(now + 0.05);
            }
            (if stops { "stop" } else { kind }, s.phase_is(&["listening"]), s.running)
        });
        match kind {
            "wake" => {
                let ended = self.set(|s| {
                    (s.named, s.question, s.window_until) = (true, false, now + AFTER_NAME);
                    s.ended_at
                });
                let left = if !running && now - ended > NEW_TALK { self.memory.opener() } else { String::new() };
                if !left.is_empty() {
                    let hour = chrono::TimeZone::timestamp_opt(&chrono::Local, now as i64, 0).earliest().map_or(12, |t| chrono::Timelike::hour(&t));
                    return self.open_with(&persona::opener(&left, hour), &left);
                }
                self.show("listening", "", &self.get(State::under_way), if running { 0.0 } else { AFTER_NAME }, &[]);
            }
            "stop" => if !self.ends(rest) { self.stop() },
            "yes" | "no" => {
                self.set(|s| (s.window_until, s.question) = (0.0, false)); // "Want me to try again?" "No."
                if kind == "no" {
                    if self.quiet.unwait(rest) {
                        return;
                    }
                    self.agent.push_aside("they said no to what you suggested last, so that is off the table");
                    self.set(|s| s.turned_down.insert(s.lead.clone()));
                }
                self.idle();
            }
            "command" if !rest.is_empty() && !forced && !along && waits(rest) && !self.answers(rest) => {
                if self.set(|s| {
                    (s.carry, s.carry_until) = (Some((rest.into(), s.sure)), now + CARRY);
                    s.sure
                }) {
                    self.show("listening", &format!("{rest} …"), &self.get(State::under_way), 0.0, &[]);
                }
            }
            "command" if !rest.is_empty() => {
                self.set(|s| s.strikes = 0);
                if !running {
                    self.agent.speaking(false);
                }
                self.submit_as(rest, along, true, true);
            }
            _ if (listened || forced) && self.get(|s| s.over.is_some() || s.beside()) => self.front(),
            _ if listened || forced => {
                if running {
                    let (text, command) = self.get(|s| (s.steps.last().and_then(|l| l["text"].as_str()).unwrap_or(&s.command).to_string(), s.command.clone()));
                    self.show("working", &text, &command, 0.0, &[]);
                } else if forced && !along && self.get(|s| now - s.tapped > 1.0) {
                    self.show("stopped", "Didn't catch that", &format!("Hold {} while you talk", self.get(State::talk_key)), 1.8, &[]);
                } else {
                    self.idle();
                }
            }
            _ => {}
        }
    }

    /// They only called. Dive brings up what they left open, and "yes" or "no" may follow without the name.
    fn open_with(&self, line: &str, left: &str) {
        self.agent.say_first(line, "They called you by name and said nothing else", &format!("open what that was about and go on with it ({left})"));
        let now = self.now();
        self.set(|s| {
            s.lead = line.into();
            (s.ended_at, s.question, s.window_until) = (now, true, now + AFTER_QUESTION + s.linger);
        });
        self.show("say", line, "", AFTER_QUESTION, &[]);
    }

    /// Something short that no model was needed for. hold: seconds, 0 for as long as it takes to read.
    pub(crate) fn say(&self, text: &str, hold: f64) {
        self.agent.speaking(false);
        let now = self.now();
        if self.set(|s| {
            (s.ended_at, s.question, s.window_until) = (now, false, now + crate::core::AFTER_TASK + s.linger);
            if !s.running {
                s.command.clear();
            }
            !s.running && !s.asking
        }) && !self.get(State::beside) {
            self.show("say", text, "", if hold > 0.0 { hold } else { (text.chars().count() as f64 * 0.07).clamp(3.0, 12.0) }, &[]);
        } else if self.sides.is_some() && !self.get(|s| s.asking && s.job.is_some()) {
            self.show_over(0, "say", text, "", if hold > 0.0 { hold } else { (text.chars().count() as f64 * 0.07).clamp(3.0, 12.0) }, &[]);
        }
    }

    /// A question that no task asked, such as what to say to somebody. They answer it without the name.
    pub(crate) fn asks_them(&self, text: &str) {
        self.agent.speaking(false);
        let now = self.now();
        self.set(|s| (s.ended_at, s.question, s.window_until) = (now, true, now + ASKED + s.linger));
        self.note("say", text, "", ASKED, &[]);
    }
    /// Something was finished for them: what it is, and how it looks.
    pub(crate) fn presents(&self, text: &str, picture: Option<std::path::PathBuf>) {
        let text = text.to_string();
        self.surface(move |c| {
            let hold = (text.chars().count() as f64 * 0.07).clamp(10.0, 40.0);
            // a long text is read best by itself
            let Some(path) = picture.filter(|p| p.is_file() && crate::core::in_short(&text) == text) else { return c.say(&text, hold) };
            let card = json!({"title": "", "text": text, "views": [{"kind": "photo", "path": path, "says": "what was made"}]});
            c.agent.speaking(false);
            let now = c.now();
            c.set(|s| (s.ended_at, s.question, s.window_until) = (now, false, now + crate::core::AFTER_TASK + s.linger));
            c.keep(Some((&text, card)));
            if c.free() { c.idle() } // otherwise it comes as soon as the rest is done
        });
    }
    /// What goes on beside everything else, in small.
    pub(crate) fn on_the_side(&self, text: &str) {
        if self.free() { self.show("say", text, "", 3.0, &[("small", json!(true))]) }
    }

    /// Nothing followed a loose end. Enough of a command is carried out as it is, once it is known to be for Dive; the rest is dropped.
    pub(crate) fn let_go(&self) {
        let Some((rest, sure)) = self.set(|s| s.carry.take()) else { return };
        if rest.split_whitespace().count() > 5 || rest.split_whitespace().count() > 2 && instructs(&rest) || intent::NO_WORDS_YET.is_match(&rest) {
            if !sure {
                return self.settle(rest, String::new(), false);
            }
            self.agent.set_named(true);
            self.agent.set_by_name(true);
            self.agent.set_again("");
            self.submit_as(&rest, false, true, true);
        } else if !self.get(|s| s.running) {
            self.idle();
        }
    }

    pub(crate) fn release(&self) {
        self.theirs.hold_until(0.0);
    }

    /// While a command is being spoken, keep a fresh look at the screen ready so nothing waits for it.
    pub(crate) fn scout(&self) {
        while self.until(EVER, || self.get(|s| s.scout_on)) && !self.closed() {
            if let Ok(view) = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| self.eyes.look(0.35, None, &[]))) {
                let now = self.now();
                self.set(|s| (s.view, s.view_at) = (Some(Arc::new(view)), now));
            }
            self.until(self.now() + 0.06, || false);
        }
    }
}

fn from(words: &[String], at: usize) -> &[String] {
    words.get(at..).unwrap_or(&[])
}
/// Without the first word, which may be only the end of one.
pub(crate) fn after_space(s: &str) -> &str {
    s.split_once(' ').map_or(s, |x| x.1)
}
fn does(actions: &Option<Vec<Value>>) -> bool {
    actions.as_ref().is_some_and(|a| !a.is_empty())
}
