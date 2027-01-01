//! Turns a spoken command into actions. Simple commands run at once; the rest go to a model.
//!
//! The models in cloud.rs are paid per use through OpenRouter, with Claude Haiku or a ChatGPT plan as backup. Those two can also do everything alone.
//!
//! Claude (Haiku, Sonnet or Opus, see claude.rs) runs through the installed, unmodified Claude Code program with the user's own sign-in. It gets no tools:
//! it writes one JSON action per line, and each line runs as soon as it arrives. With "auto", each command goes to the size that fits it, in one conversation.
mod act;
pub mod comes;
mod draw;
pub mod lines;
#[macro_use]
pub mod patterns;
pub mod cards;
mod pc;
pub mod pure;
pub mod py;
mod run;
mod talks;
mod tools;
#[cfg_attr(windows, path = "watch_win.rs")]
#[cfg_attr(target_os = "macos", path = "watch_mac.rs")]
mod watch;
pub mod ways;
pub mod web;

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Weak};
use std::time::Duration;

use dive_desk::commands::Commands;
use dive_desk::papers::Papers;
use dive_glass::cues::Cue;
use dive_glass::notes::Place;
use dive_models::signin::Account;
use dive_types::{Area, Brain, Eyes, Hands, Map, Result, Value, View};
use parking_lot::{Condvar, Mutex};

pub use act::messaging;
pub use lines::lines_to_actions;
pub use pc::{Brains, Clock, Confirm, OnCue, OnLimits, OnStep, Pc, Reader, Setup, Watch, has_claude};
pub use cards::SYSTEM;
pub use pure::{describe, fast_actions, only_message, persona, same, wants_picture};
use talks::Talk;

type Board = dive_desk::canvas::Board<draw::Lent, draw::Ours>;
type Brief = Arc<dyn Fn() -> String + Send + Sync>;
type OnFind = Arc<dyn Fn(&Map<String, Value>) -> String + Send + Sync>;
type Harmful = Arc<dyn Fn(&Value, &View, &str) -> bool + Send + Sync>;
type Ordered = Arc<dyn Fn(&str) -> Option<dive_words::judge::Ruling> + Send + Sync>;
/// How to tell without a model that a condition has come true. Either may be empty.
#[derive(Clone, Copy, Debug, Default)]
pub struct Sign<'a> {
    /// words that show up in the window then
    pub shows: &'a str,
    /// what the number is now that has to pass a limit, as the screen says it
    pub now: &'a str,
}
/// The condition, what to do then, the window and its title, and the sign of it.
type OnWhen = Arc<dyn Fn(&str, &str, isize, &str, Sign) -> Result + Send + Sync>;
/// How they want their messages looked after.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Inbox {
    /// only from these people or in these conversations, "" for all
    pub who: String,
    /// "you": Dive answers. "them": they are asked every time. "": they are asked, and Dive answers while they are away
    pub answers: String,
    /// what they said about how to answer, in their words
    pub say: String,
    /// it is to read as if they wrote it
    pub as_me: bool,
    /// they are leaving now
    pub away: bool,
    /// what is unread already is meant too
    pub unread: bool,
    pub off: bool,
}
/// How, the window of the app and its title. What there is to say about it.
type OnInbox = Arc<dyn Fn(Inbox, isize, &str) -> Result<String> + Send + Sync>;
type OnResearch = Arc<dyn Fn(&str, &str, bool) + Send + Sync>;
type OnWake = Arc<dyn Fn(&str, bool) -> Option<String> + Send + Sync>;
/// Words that Dive writes on the screen for them, and what about them changes. What is None stays as it is.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Writing {
    /// the one that changes, None for new words
    pub n: Option<u64>,
    pub text: Option<String>,
    /// "" is as Dive writes by itself, for all of these three
    pub color: Option<String>,
    pub paper: Option<String>,
    pub font: Option<String>,
    pub size: Option<f64>,
    pub bold: Option<bool>,
    pub italic: Option<bool>,
    pub underline: Option<bool>,
    pub place: Option<Place>,
    /// the points of the list that are done, counted from 0 without a headline
    pub done: Option<Vec<usize>>,
    /// it goes away
    pub off: bool,
    /// Dive writes like this from now on
    pub always: bool,
}
type OnWrite = Arc<dyn Fn(Writing) -> Result + Send + Sync>;
type Written = Arc<dyn Fn() -> Vec<String> + Send + Sync>;

/// Everything that changes. Behind one lock, which nobody keeps while a model, a window or the user is waited for.
#[derive(Default)]
struct State {
    // --- what they said that nobody has taken up yet ---
    steers: Vec<String>,
    parts: Vec<String>,
    /// steps for a model that thinks more, after the ones under way. An empty first entry opens it
    later: Vec<String>,
    tentative: String,
    spoke_at: f64,

    // --- who answers ---
    model: String,
    gpt: String,
    fast: bool,
    account: Option<Arc<Account>>,
    /// how much thought the command needs, a key of LEVELS. Core sets it before guess() and run()
    level: String,
    brain: Option<Arc<Talk>>,
    /// the conversation with a model from OpenRouter
    small: Option<Arc<Talk>>,
    active: Option<Arc<Talk>>,
    /// the Claude that answers the task under way. It keeps the task to its end, whatever the level becomes
    on: Option<Arc<Talk>>,
    /// by size: conversations that wait while another one answers
    parked: Vec<(String, Arc<Talk>)>,
    /// by size: new ones for later
    spares: Vec<(String, Arc<Talk>)>,
    /// until when a size is left out because it failed
    out: HashMap<String, f64>,
    /// idle conversations for who_for()
    judges: Vec<Arc<Talk>>,
    /// all there are. One that answers a question is in none of the others meanwhile
    made: Vec<Weak<Talk>>,
    closed: bool,
    latest: String,

    // --- what was said and done ---
    recent: Vec<String>,
    aside: Vec<String>,
    /// what was said and done without the small model
    missed: Vec<String>,
    /// how many things went into recent so far
    heard: usize,
    /// the steps of the last command, and of the last one that did something
    trail: Vec<String>,
    last: Vec<String>,
    halted: Option<String>,
    who: Vec<String>,
    /// what research found since the last message
    news: Vec<String>,
    /// they said "Dive", or held the talk key. Otherwise it was judged to be for Dive, see judge.rs
    by_name: bool,
    /// whether these words were certainly for Dive, and a second hearing of them
    named: bool,
    again: String,
    /// a line about words they took back in this sentence, see repair.rs
    mended: String,

    // --- what is on show ---
    ink: Vec<String>,
    /// some of it was drawn by another conversation
    theirs: bool,
    /// whether this command drew
    drew: bool,
    /// what is to be done once something has come true, and the words of the user it comes from
    waits: Vec<(String, String)>,
    /// what was clicked and then deleted with the key: its role, its name, and how many there were
    removed: Option<(String, String, usize)>,
    /// the answer that is still open in Dive's bar, and the words that made what is on show
    kept: String,
    kept_for: String,
    /// the picture to answer with
    card: Option<Value>,
    /// the whiteboard last read, and its window
    board: Option<(isize, Board)>,
    /// the model points on a grid of 1000 by 1000
    grid: bool,

    // --- the command under way ---
    view: Option<Arc<View>>,
    /// the last picture of each screen
    seen: HashMap<usize, Arc<View>>,
    extra: Option<Arc<View>>,
    /// the last moments of a reflex that did not finish, for the next question
    film: Option<String>,
    asked: String,
    /// the last thing they wanted. "Try again" is about that
    wanted: String,
    /// the window in front when the view was taken, which can be of another screen
    fronted: isize,
    /// what they said last, in their own words: only these can stand in for a yes to send something
    own: Vec<String>,
    /// what they said last that was not meant for Dive, and when
    overheard: Option<(f64, String)>,
    /// the window that they last had brought to the front, by which name, and when
    brought: Option<(isize, String, f64)>,
    /// the view in which the last step of the command was taken
    struck: Option<(Arc<View>, Option<(f64, f64)>)>,
    /// and that step changed nothing there
    nothing: bool,
    /// the look that was the latest one when the last step was taken, and whether `struck` was the first step after its look: only then is it plain what brought the change. See ways.rs
    touched: Option<Arc<View>>,
    first: bool,
    /// what the last seek has found, for the next message
    sought: Option<String>,
    /// what the last step brought, and when that was looked at
    ahead: Option<(f64, Arc<View>)>,
    did: Vec<String>,
    /// what the model noted about how far a long task is
    progress: String,
    told: String,
    hint: String,
    said: String,
    /// an answer they had hardly read when they asked the next thing: the next answer comes after it, not in its place
    first_answer: String,
    log: Vec<(f64, Value)>,
    t0: f64,
    fixing: bool,
    /// a risk the model gave with a step that does nothing risky yet
    warned: String,
    /// what goes on beside these words, for the one that answers while another task runs. "" for everybody else
    brief: String,
    /// it said that the words belong to that task after all, and whether at once
    passed: Option<bool>,
    /// the risky step they did not allow
    refused: String,
    sent: bool,
    /// the last steps ran without a look at what came of them
    unseen: bool,
    reused: bool,
    /// the last window switch has not been matched to a picture yet
    went: bool,
    /// the windows this command has worked in, and the one it was said in
    been: HashSet<isize>,
    /// a page was opened, but this other window is still in front
    adrift: Option<isize>,
    /// an app that has just come up and may not take keys yet
    opening: Option<isize>,
    /// a page that was asked for: the window titles from before, and when
    loading: Option<(HashSet<String>, f64)>,
    /// a window that was already open when they asked for that app: what is in it is theirs
    careful: Option<isize>,
    /// the name of the next control is a guess of the model, who can look again when there is none. Those in saved commands are known to come
    hasty: bool,
    /// one of the plain commands runs, for which no model reads the screen
    plain: bool,
    /// whether the window that a plain command brought to the front has work in it, which is looked up while they go on, and how that command was noted
    peek: Option<(isize, String, std::sync::mpsc::Receiver<bool>)>,
    /// what a script printed, and what the last reflex or board tells the model
    output: Option<String>,
    report: Option<String>,
    /// cards it asked for, or whose action it got wrong: they go with the next message
    how: Vec<&'static str>,
    /// that report came from the web, and the screen has nothing to do with it
    fetched: bool,
    /// how often this command has looked something up
    lookups: usize,
    /// what the model was told lately, in small letters: an address it makes up may take nothing of that along
    read: String,
    /// the weather that was fetched last, and what of it they asked about
    weather: Option<(dive_memory::facts::Weather, dive_memory::facts::When)>,
    reflexed: Option<draw::Reflexed>,
    /// where the step before this one clicked
    clicked: Option<(f64, f64)>,
    /// the same when it may have opened a field there that closes as soon as it loses the keyboard: where, how often it was clicked, and when
    opened: Option<((f64, f64), u32, f64)>,
    last_box: Option<Area>,
    /// what Dive typed last, and in which command
    typed: (String, f64),
    /// what was in front when they had it open an app that has not come yet
    starting: Option<(isize, String)>,
    /// t0 of the command that made a picture
    pictured: f64,
    /// the field that went into, by its name
    typed_in: String,
    /// a message that went out in this command, and the field it was written in, as long as nothing else was opened since
    posted: Option<(String, String)>,
    /// a switch such as Star that was pressed last in this command, and where it is
    flipped: Option<(String, i64, i64)>,
    /// it may not all be on the screen yet
    arriving: bool,
    /// what they added while a step waited, and the model was told at once
    heeded: String,
    /// a message that has just been sent off, until it is seen that it left its field
    going: Option<String>,
    /// how often this command has waited for an app to come up
    waited: usize,
    /// told once in this command that a text may be there which cannot be read
    held_back: bool,
    /// apps in which something may go on that Dive began for them. Core knows them
    used: Vec<dive_words::halts::Used>,
    /// buttons they said yes to, with the text that was written then. The yes stays until a press has done something
    allowed: Vec<(String, String)>,
    /// the one of these that was pressed last
    spent: Option<(String, String)>,
    /// buttons they said yes to in this command
    sure: Vec<String>,
    budget: i64,

    // --- set by Core ---
    memory: Option<Brief>,
    harmful: Option<Harmful>,
    ordered: Option<Ordered>,
    on_when: Option<OnWhen>,
    on_inbox: Option<OnInbox>,
    on_research: Option<OnResearch>,
    on_find: Option<OnFind>,
    on_wake: Option<OnWake>,
    on_write: Option<OnWrite>,
    written: Option<Written>,
}

/// Rings when something was said, so that whoever waits for more words hears them at once.
#[derive(Default)]
struct Bell {
    rung: Mutex<u64>,
    heard: Condvar,
}

/// One conversation runs across commands, so a correction or follow-up is understood in context.
pub struct Agent {
    pub hands: Arc<dyn Hands>,
    pub eyes: Arc<dyn Eyes>,
    pub commands: Arc<Commands>,
    folder: std::path::PathBuf,
    papers: Papers,
    ways: ways::Ways,
    /// what was asked and answered, and when. Only for whoever makes this file to look for a fault: data/trace.jsonl
    trace: Option<std::path::PathBuf>,
    me: Weak<Agent>,
    st: Mutex<State>,
    /// for everything that starts, parks or ends a conversation
    refilling: Mutex<()>,
    /// see WARM
    warm: std::sync::atomic::AtomicUsize,
    guessing: Mutex<Option<talks::Guess>>,
    bell: Bell,
    on_step: OnStep,
    confirm: Confirm,
    on_cue: OnCue,
    on_limits: OnLimits,
    brains: Option<Brains>,
    pc: Pc,
    /// keeps one conversation and no others ready
    single: bool,
}

impl Agent {
    pub fn new(setup: Setup) -> Arc<Agent> {
        let Setup { on_step, confirm, on_cue, on_limits, folder, model, account, fast, hands, eyes, brains, pc, single, first, commands } = setup;
        let spares = first.into_iter().map(|b| (b.kind().to_string(), Talk::new(b, ""))).collect();
        let st = State { spares, model, account, fast, gpt: "gpt-6-luna".into(), level: "quick".into(), by_name: true, named: true, ..Default::default() };
        let (papers, ways) = (Papers::new(&folder), ways::Ways::new(&folder));
        let agent = Arc::new_cyclic(|me| Agent {
            papers, ways, folder: folder.clone(),
            trace: std::env::var_os("DIVE_TRACE").map(Into::into).or_else(|| Some(folder.join("data").join("trace.jsonl"))).filter(|f: &std::path::PathBuf| f.is_file()),
            commands: commands.unwrap_or_else(|| Arc::new(Commands::new(&folder))), hands, eyes, me: me.clone(), st: Mutex::new(st), refilling: Mutex::default(), warm: pure::WARM.into(), guessing: Mutex::default(), bell: Bell::default(),
            on_step, confirm, on_cue, on_limits, brains, pc, single,
        });
        agent.refill(false);
        agent
    }

    /// The state for one moment. Nothing that waits belongs inside.
    fn st<T>(&self, f: impl FnOnce(&mut State) -> T) -> T {
        f(&mut self.st.lock())
    }
    pub fn trace(&self, what: &str, text: &str) {
        let Some(file) = &self.trace else { return };
        if file.metadata().is_ok_and(|m| m.len() > 20_000_000) { let _ = std::fs::write(file, ""); }
        let line = dive_types::json!({"at": self.now(), "what": what, "text": dive_types::py::head(text, 6000)});
        if let Ok(mut f) = std::fs::File::options().append(true).open(file) { let _ = std::io::Write::write_all(&mut f, format!("{line}\n").as_bytes()); }
    }
    fn now(&self) -> f64 {
        self.pc.clock.as_ref().map_or_else(dive_types::now, |c| (c.now)())
    }
    /// Runs beside everything else.
    fn beside(&self, work: impl FnOnce(&Agent) + Send + 'static) {
        if self.pc.clock.is_some() { return work(self) }
        if let Some(me) = self.me.upgrade() { std::thread::spawn(move || work(&me)); }
    }
    fn cue(&self, k: &str) {
        (self.on_cue)(Cue { k: k.into(), ..Default::default() });
    }

    // --- the bell ---
    fn ring(&self) {
        *self.bell.rung.lock() += 1;
        self.bell.heard.notify_all();
    }
    fn rung(&self) -> u64 {
        *self.bell.rung.lock()
    }
    /// Until something is said after `rung`, or this many seconds.
    fn rest(&self, rung: u64, seconds: f64) {
        if let Some(c) = &self.pc.clock { return (c.nap)(seconds) }
        let mut now = self.bell.rung.lock();
        if *now == rung { self.bell.heard.wait_for(&mut now, Duration::from_secs_f64(seconds)); }
    }

    // --- talking to it while it works --------------------------------------
    /// Something new in the middle of a task. The task changes course instead of ending.
    pub fn steer(&self, text: &str) {
        self.st(|s| {
            let parts = std::mem::take(&mut s.parts); // in the order it was said: a correction comes after what it corrects
            s.steers.extend(parts);
            s.steers.push(text.into());
        });
        self.hands.stop();
        self.ring();
    }
    pub fn speaking(&self, on: bool) {
        let now = self.now();
        self.st(|s| {
            s.spoke_at = if on { now } else { 0.0 };
            if !on { s.tentative.clear() }
        });
        self.ring();
    }
    /// A dead microphone must not leave a task waiting forever.
    pub fn talking(&self) -> bool {
        self.now() - self.st(|s| s.spoke_at) < 5.0
    }
    /// The next step of what the user is asking for. It waits until the current one is done.
    pub fn hear(&self, text: &str, last: bool) {
        self.st(|s| {
            if s.later.is_empty() { &mut s.parts } else { &mut s.later }.push(text.into());
            s.tentative.clear();
            if last { s.spoke_at = 0.0 }
        });
        self.ring();
    }
    pub fn stop(&self) {
        self.st(|s| {
            s.steers.clear();
            s.parts.clear();
            s.later.clear();
        });
        self.hands.stop();
        self.ring();
    }
    pub fn take_steers(&self) -> Vec<String> {
        self.st(|s| {
            let mut out = std::mem::take(&mut s.steers);
            out.append(&mut s.parts);
            out.extend(s.later.drain(..).filter(|x| !x.is_empty()));
            out
        })
    }

    // --- set by Core ---
    /// What Dive knows about them: Memory::brief.
    pub fn set_memory(&self, brief: impl Fn() -> String + Send + Sync + 'static) {
        self.st(|s| s.memory = Some(Arc::new(brief)));
    }
    /// A second look at a step (action, view, title of the window). It can only add a question.
    pub fn set_harmful(&self, f: impl Fn(&Value, &View, &str) -> bool + Send + Sync + 'static) {
        self.st(|s| s.harmful = Some(Arc::new(f)));
    }
    /// Whether they have ordered a step already (see judge::ORDERED), so that nobody is asked for it. Without an answer they are asked.
    pub fn set_ordered(&self, f: impl Fn(&str) -> Option<dive_words::judge::Ruling> + Send + Sync + 'static) {
        self.st(|s| s.ordered = Some(Arc::new(f)));
    }
    /// (condition, then, window, its title, the sign of it)
    pub fn set_on_when(&self, f: impl Fn(&str, &str, isize, &str, Sign) -> Result + Send + Sync + 'static) {
        self.st(|s| s.on_when = Some(Arc::new(f)));
    }
    /// Looks after their messages from then on.
    pub fn set_on_inbox(&self, f: impl Fn(Inbox, isize, &str) -> Result<String> + Send + Sync + 'static) {
        self.st(|s| s.on_inbox = Some(Arc::new(f)));
    }
    /// (question, then, instead)
    /// Finds files anywhere on the PC by name, kind, age or size, and says in words what is there.
    pub fn set_on_find(&self, f: impl Fn(&Map<String, Value>) -> String + Send + Sync + 'static) {
        self.st(|s| s.on_find = Some(Arc::new(f)));
    }
    pub fn set_on_research(&self, f: impl Fn(&str, &str, bool) + Send + Sync + 'static) {
        self.st(|s| s.on_research = Some(Arc::new(f)));
    }
    /// (phrase, add) -> what is wrong with it
    pub fn set_on_wake(&self, f: impl Fn(&str, bool) -> Option<String> + Send + Sync + 'static) {
        self.st(|s| s.on_wake = Some(Arc::new(f)));
    }
    /// Writes on the screen for them, or changes what is written there.
    pub fn set_on_write(&self, f: impl Fn(Writing) -> Result + Send + Sync + 'static) {
        self.st(|s| s.on_write = Some(Arc::new(f)));
    }
    /// What Dive has written on the screen now, a line for each.
    pub fn set_written(&self, f: impl Fn() -> Vec<String> + Send + Sync + 'static) {
        self.st(|s| s.written = Some(Arc::new(f)));
    }

    // --- what Core and quiet read and set ---
    pub fn level(&self) -> String { self.st(|s| s.level.clone()) }
    pub fn set_level(&self, level: &str) { self.st(|s| s.level = level.into()) }
    pub fn model(&self) -> String { self.st(|s| s.model.clone()) }
    pub fn gpt(&self) -> String { self.st(|s| s.gpt.clone()) }
    pub fn set_gpt(&self, gpt: &str) { self.st(|s| s.gpt = gpt.into()) }
    pub fn account(&self) -> Option<Arc<Account>> { self.st(|s| s.account.clone()) }
    pub fn set_account(&self, account: Option<Arc<Account>>) { self.st(|s| s.account = account) }
    pub fn named(&self) -> bool { self.st(|s| s.named) }
    pub fn set_named(&self, on: bool) { self.st(|s| s.named = on) }
    pub fn by_name(&self) -> bool { self.st(|s| s.by_name) }
    pub fn set_by_name(&self, on: bool) { self.st(|s| s.by_name = on) }
    pub fn again(&self) -> String { self.st(|s| s.again.clone()) }
    pub fn set_again(&self, text: &str) { self.st(|s| s.again = text.into()) }
    pub fn mended(&self) -> String { self.st(|s| s.mended.clone()) }
    pub fn set_mended(&self, line: &str) { self.st(|s| s.mended = line.into()) }
    pub fn tentative(&self) -> String { self.st(|s| s.tentative.clone()) }
    pub fn set_tentative(&self, text: &str) {
        self.st(|s| s.tentative = text.into());
        self.ring();
    }
    pub fn aside(&self) -> Vec<String> { self.st(|s| s.aside.clone()) }
    /// The last words that were not meant for Dive. Only "say that in the chat" looks at them.
    pub fn overhear(&self, words: &str) {
        let now = self.now();
        self.st(|s| s.overheard = Some((now, words.into())));
    }
    pub fn set_used(&self, used: &[dive_words::halts::Used]) { self.st(|s| s.used = used.to_vec()) }
    pub fn push_aside(&self, line: &str) { self.st(|s| s.aside.push(line.into())) }
    pub fn later(&self) -> Vec<String> { self.st(|s| s.later.clone()) }
    /// "" opens it: from here on a model that thinks more does it.
    pub fn push_later(&self, text: &str) { self.st(|s| s.later.push(text.into())) }
    pub fn news(&self) -> Vec<String> { self.st(|s| s.news.clone()) }
    pub fn push_news(&self, text: &str) { self.st(|s| s.news.push(text.into())) }
    pub fn recent(&self) -> Vec<String> { self.st(|s| s.recent.clone()) }
    pub fn set_recent(&self, lines: Vec<String>) { self.st(|s| s.recent = lines) }
    pub fn ink(&self) -> Vec<String> { self.st(|s| s.ink.clone()) }
    pub fn set_ink(&self, lines: Vec<String>) { self.st(|s| if s.ink != lines { (s.theirs, s.ink) = (!lines.is_empty(), lines) }) }
    /// How far a long task is, as the model noted it last.
    pub fn progress(&self) -> String { self.st(|s| s.progress.clone()) }
    /// These words come while another task runs: what that is.
    pub fn set_brief(&self, line: &str) { self.st(|s| s.brief = line.into()) }
    /// The last words belong to the task that runs beside: Some(whether it has to change course at once).
    pub fn passed(&self) -> Option<bool> { self.st(|s| s.passed) }
    pub fn kept(&self) -> String { self.st(|s| s.kept.clone()) }
    pub fn set_kept(&self, line: &str) { self.st(|s| s.kept = line.into()) }
    pub fn card(&self) -> Option<Value> { self.st(|s| s.card.clone()) }
    /// Whether this command started research, which goes on after it.
    pub fn sent(&self) -> bool { self.st(|s| s.sent) }
    /// The risky step they did not allow, or "".
    pub fn refused(&self) -> String { self.st(|s| s.refused.clone()) }
    /// Who answered the last command: "haiku", "nemotron" and so on.
    pub fn who(&self) -> Vec<String> { self.st(|s| s.who.clone()) }
    /// (seconds since the command, action) of the last run
    pub fn log(&self) -> Vec<(f64, Value)> { self.st(|s| s.log.clone()) }
    pub fn brain(&self) -> Option<Arc<dyn Brain>> { self.st(|s| s.brain.clone()).map(|t| t.brain.clone()) }
    pub fn small(&self) -> Option<Arc<dyn Brain>> { self.st(|s| s.small.clone()).map(|t| t.brain.clone()) }
    pub fn set_small(&self, b: Option<Arc<dyn Brain>>) { self.st(|s| s.small = b.map(|b| Talk::new(b, ""))) }
}
