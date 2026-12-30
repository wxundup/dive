//! Connects listening, the agent and the interface. Knows nothing about how things look.
//!
//! What changes sits in one `State` behind one lock, which is never held while anything outside is called: `get` and `set` take a closure that only
//! touches the state. Whoever waits for something in it waits with `until`, and `set` rings the bell when one of those things changed.
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst};
use std::sync::{Arc, LazyLock, Weak};

use dive_agent::{Agent, Brains, OnCue};
use dive_background::Job;
use dive_glass::cues::Cue;
use dive_memory::memory::Memory;
use dive_memory::research;
use dive_models::decide::{self as deciding, Answers, Decider, Reading};
use dive_models::signin::{self, Account};
use dive_models::claude_setup::{self, Step};
use dive_models::{chatgpt, claude, cloud, keystore, own};
#[cfg(target_os = "macos")]
use dive_types::here::{FN, RIGHT_COMMAND};
use dive_types::{Eyes, Fault, Hands, MAC, Map, Re, Result, Send_, Value, View, json, py};
use dive_words::judge::{self, Judge};
use dive_words::lanes::anywhere;
use dive_words::wake;
use parking_lot::Mutex;

use crate::access::{Here, PATIENCE};
use crate::allowed::missing;
use crate::clock::{Clock, Guest, Real};
use crate::files::{read_json, write_json};
use crate::keys::Keys;
use crate::mind::{Hearing, Mind, Works};
use crate::pc::Pc;
use crate::post::Post;
use crate::quiet::Quiet;
use crate::side::{Lane, Over, Sides};
use crate::written::Written;

#[cfg(not(target_os = "macos"))]
pub const KEY_CODES: [(&str, u16); 7] = [("right ctrl", 0xA3), ("right alt", 0xA5), ("right shift", 0xA1), ("caps lock", 0x14), ("f8", 0x77), ("f9", 0x78), ("f10", 0x79)];
/// Keys a MacBook has too, but for the last two. Caps lock is missing, because macOS does not tell when it is let go, and so are F1 to F12, which set brightness and sound there.
#[cfg(target_os = "macos")]
pub const KEY_CODES: [(&str, u16); 6] = [("right option", 0xA5), ("right command", RIGHT_COMMAND), ("fn", FN), ("right shift", 0xA1), ("right control", 0xA3), ("f13", 0x7C)];
const ESCAPE: u16 = 0x1B;
pub static DEFAULTS: LazyLock<Map<String, Value>> = LazyLock::new(|| match json!({"mode": "wake", "wake": &*wake::DEFAULT, "talk_key": KEY_CODES[0].0, "microphone": null, "model": "haiku", "chatgpt_model": null, "fast": false,
    "background_model": "opus", "decider": "free", "memory": true, "captions": true, "hands_free": false, "my_voice": true, "patience": "normal", "spot": null, "writing": null, "own": null, "agents": false, "updates": true}) {
    Value::Object(o) => o,
    _ => Map::new(),
});
/// who works in the background
pub const BEHIND: [&str; 3] = ["opus", "sonnet", "auto"];
pub const DECIDERS: [(&str, Option<&str>); 3] = [("free", Some(deciding::FREE)), ("jev", Some(deciding::JEV)), ("off", None)];
/// the best of the paid ones
pub const CHEAP: &str = cloud::MODELS[0].name;
const CLAUDES: [&str; 4] = ["haiku", "sonnet", "opus", "auto"];
/// seconds; a shorter press of the talk key allows what Dive asks
pub const TAP: f64 = 0.35;
/// Another key so soon after the talk key makes a combination of the two: Right Option types signs on a Mac.
const CHORD: f64 = 1.0;
/// how often a new phrase is said to learn it, and how many seconds that may take
pub const TEACH: usize = 3;
pub const TEACH_FOR: f64 = 25.0;
/// seconds in which the name is not needed again
pub const AFTER_TASK: f64 = 15.0;
pub const AFTER_QUESTION: f64 = 25.0;
pub const AFTER_NAME: f64 = 8.0;
pub const KEEP: usize = 200;
/// How often it is looked whether they clicked beside something that is on show, and only then. Windows remembers a click between two looks.
const CLICKS: f64 = 0.02;
/// How often a talk key that is held is looked at, in case Windows kept its release to itself, as it does behind a password prompt.
const HELD: f64 = 0.05;
/// seconds without words, a command or a question until Dive and its programs step back, see Core::rests
pub const RESTS: f64 = 45.0;
/// what a history entry keeps of the steps of a long task: its last ones
pub const STEPS: usize = 200;
/// how often it is looked whether they are done with what fills their screen
const LOOKS: f64 = 2.0;
/// seconds between two looks whether there is something to sum up
const SWEEP: f64 = 5.0;
/// How often it is looked whether they have allowed what is missing.
const PERMITS: f64 = 1.0;
pub(crate) const EVER: f64 = f64::INFINITY;

/// What an untested action or a test needs instead of the real thing. `None`: the real one, on this PC.
pub struct Options {
    /// Delivers an event to the interface. Called from any thread.
    pub send: Send_,
    pub on_cue: OnCue,
    /// With config.json and data. Another one than dive_types::home() also keeps the ChatGPT sign-in and what jobs make, so tests bring their own.
    pub folder: PathBuf,
    /// It will hear them too: it goes on starting until `hear` has opened its ears.
    pub listen: bool,
    pub hands: Option<Arc<dyn Hands>>,
    pub eyes: Option<Arc<dyn Eyes>>,
    /// Hands and eyes of the agent alone, when they are not the same. On the real PC they always are its own.
    pub own: Option<(Arc<dyn Hands>, Arc<dyn Eyes>)>,
    pub brains: Option<Brains>,
    /// Without one it is the real PC if hands is None too, and otherwise a pretend one.
    pub pc: Option<Pc>,
    pub agent_pc: Option<dive_agent::Pc>,
    pub clock: Option<Arc<dyn Clock>>,
    /// These stand in for the agent, the ears, the jobs in the background and the decision model.
    pub mind: Option<Arc<dyn Mind>>,
    pub ears: Option<Arc<dyn Hearing>>,
    pub work: Option<Works>,
    pub decide: Option<Decide>,
    /// Who answers what is said beside a running task. On the real PC there is always one, and with pretend hands nobody unless it is given.
    pub sides: Option<Sides>,
    /// so many seconds longer than Python did it listens without the name. The judge finds out for every sentence whether it was for Dive
    pub linger: f64,
}
/// (state, questions, how long to wait) -> the answers
pub type Decide = Arc<dyn Fn(&Value, &Value, f64) -> Option<Answers> + Send + Sync>;
impl Default for Options {
    fn default() -> Self {
        Self {
            send: Arc::new(|_| ()), on_cue: Arc::new(|_| ()), folder: dive_types::home(), listen: false, hands: None, eyes: None, own: None, brains: None, pc: None, agent_pc: None, clock: None, mind: None, ears: None, work: None, decide: None, sides: None, linger: 0.0,
        }
    }
}

/// The decision model that is chosen now.
pub(crate) struct Decides {
    now: Mutex<Decider>,
    instead: Option<Decide>,
}
impl Decides {
    fn get(&self) -> Decider {
        self.now.lock().clone()
    }
    pub fn on(&self) -> bool {
        self.now.lock().model().is_some()
    }
    fn choose(&self, name: &str) {
        let model = decider(name);
        let mut now = self.now.lock();
        if now.model() != model {
            *now = Decider::new(model);
        }
    }
    pub fn ask(&self, (state, questions): (&Value, &Value), wait: f64) -> Option<Answers> {
        match &self.instead {
            Some(f) if self.on() => f(state, questions, wait),
            Some(_) => None,
            None => self.get().ask(state, questions, wait),
        }
    }
    pub fn warm(&self) {
        if self.instead.is_none() {
            self.get().warm();
        }
    }
}
/// With a model of their own, no sentence goes to another one.
fn decides<'a>(model: &str, chosen: &'a str) -> &'a str {
    if model == own::NAME { "off" } else { chosen }
}
fn decider(name: &str) -> Option<&'static str> {
    DECIDERS.iter().find(|d| d.0 == name).and_then(|d| d.1)
}

/// A question on its way to a thread of its own, see Clock::guest.
pub struct Asking<Q> {
    pub what: Q,
    guest: Option<Box<dyn Guest>>,
}
thread_local!(static GUEST: std::cell::RefCell<Option<Box<dyn Guest>>> = const { std::cell::RefCell::new(None) });
impl<Q> Asking<Q> {
    fn begin(self) -> Q {
        if let Some(g) = self.guest {
            g.enter();
            GUEST.set(Some(g));
        }
        self.what
    }
}

/// A question for the judge, written on the thread that asks it. close: they may have called Dive, or it has only just finished something for them.
pub struct ForWhom {
    pub text: String,
    pub close: bool,
    /// it is certain already that they were not for Dive
    pub no: bool,
}
pub type Later = Box<dyn FnOnce() -> ForWhom + Send>;
/// seconds the better one may take longer than the quick one, before the answer of that counts
const BETTER: std::time::Duration = std::time::Duration::from_millis(2500);
/// Who the words were for, as the model puts it. Close to Dive the better one decides: of 92 sentences to others that began with something like the name it left 80 alone, the quick
/// one 65, and of 200 said right after a task 178 and 169. What was for Dive both knew equally well.
pub fn for_whom(mind: &Arc<dyn Mind>, q: &ForWhom) -> Result<String> {
    if q.no { return Ok("other".into()) }
    if !q.close { return mind.who_for(&q.text, judge::PROMPT) }
    // both are asked at once, so there is an answer also when the better one is late or cannot be reached
    let (tx, better) = std::sync::mpsc::channel();
    let (well, text) = (mind.clone(), q.text.clone());
    std::thread::spawn(move || { let _ = tx.send(well.who_well(&text, judge::PROMPT)); });
    let first = mind.who_for(&q.text, judge::PROMPT);
    let well = if first.is_ok() { better.recv_timeout(BETTER).ok() } else { better.recv().ok() };
    well.and_then(|b| b.ok()).filter(|b| judge::meant_for(b).is_some()).map_or(first, Ok)
}

/// Research under way.
#[derive(Clone)]
pub struct Research {
    id: u64,
    pub question: String,
    then: String,
    pub(crate) at: f64,
    steps: Vec<Value>,
    stop: Arc<AtomicBool>,
    orders: u64,
    front: isize,
}
/// The phrase being learned.
#[derive(Clone)]
pub struct Teaching {
    pub say: String,
    pub heard: Vec<String>,
    pub until: f64,
}

pub struct State {
    pub cfg: Map<String, Value>,
    /// newest first
    pub history: Vec<Value>,
    pub muted: bool,
    pub mic_problem: Option<String>,
    /// what it still waits for before it can hear them, and what there is to know about that
    pub loads: Option<(String, String)>,
    /// their own server as it was asked last, see own.rs: {"url", "models", "locked", "busy", "loads"}
    pub(crate) own: Value,
    /// what the system keeps from Dive, as it was told last
    pub allowed: Value,
    pub limits: Value,
    pub notes: Map<String, Value>,
    pub gpts: Vec<(String, String)>,
    /// what the interface was told last
    pub state: Value,
    pub idle_at: Option<f64>,
    pub steps: Vec<Value>,
    pub closed: bool,

    /// research under way; the answer that stays open; how many commands so far
    pub jobs: Vec<Research>,
    /// apps in which something may go on that Dive began for them, the oldest first
    pub(crate) used: Vec<dive_words::halts::Used>,
    /// when something of Dive's was stopped by their words
    pub(crate) halted: f64,
    pub(crate) reading: bool,
    pub kept: Option<(String, Value)>,
    /// its words have been typed on the screen
    pub kept_told: bool,
    pub(crate) drawn: bool,
    pub teaching: Option<Teaching>,
    pub orders: u64,

    // --- hearing
    pub heard_at: f64,
    pub talking: bool,
    pub same_thought: bool,
    pub window_until: f64,
    /// sentences in a row that were for somebody else
    pub strikes: u32,
    /// this sentence began right after the last command
    pub cut: bool,
    pub linger: f64,
    pub question: bool,
    pub named: bool,
    /// a loose end as (words, sure), how long it waits, and the one this sentence completes
    pub carry: Option<(String, bool)>,
    pub carry_until: f64,
    pub before: (String, bool),
    /// this sentence is certainly for Dive: its name was said, the talk key held, or judge.rs said so
    pub sure: bool,
    /// the sentence, when it begins with the name but that may be just the ordinary word
    pub everyday: String,
    /// the words of the sentence being said now that judge.rs found to be for Dive
    pub vouched: String,
    /// talking with someone else; sentences waiting for an answer; one ear is up
    pub aside: bool,
    pub deciding: usize,
    pub pricked: bool,
    pub told: Vec<String>,
    pub ended_at: f64,
    pub call: bool,
    pub called_at: f64,
    pub said: Vec<String>,
    /// a request without the name, and when; when they last called everything off
    pub unnamed: (String, f64),
    /// a sentence that may have begun with the name and was not taken as theirs, and when it ended
    pub half: (String, f64),
    /// what is carried out without a word about it until something is done, because the name was not clear
    pub quietly: String,
    /// until when a yes, or the name alone, says that those words were for Dive after all
    pub unsure_until: f64,
    /// on a call: since when it is known whether the others speak, and when they last did
    pub others: (f64, f64),
    pub called_off: f64,
    /// words of this sentence already handed over, words at the last pause
    /// the listener is being asked, see list.rs. What it was asked last (where one could cut, how many words there were), and when
    pub attending: bool,
    pub attended: (Vec<usize>, usize),
    pub attended_at: f64,
    /// the words a model answers already although they are still talking
    pub guessed: String,
    /// where the listener said that something ends, asked at which `upto`. It is taken as soon as what comes after it is plainly something else
    pub awaited: (usize, usize),
    pub upto: usize,
    pub mark: usize,
    pub dropped: bool,
    pub speech: String,
    pub guesses: u32,
    /// the app that came to the front before the sentence was over, for which words, and the windows from before and after
    pub ahead: Option<(String, String, (isize, isize))>,
    pub early: u32,
    pub began: f64,
    pub view: Option<Arc<View>>,
    pub view_at: f64,
    pub scout_on: bool,
    /// sentences are dealt with in the order they were said: the next number to give out, and the one whose turn it is
    pub(crate) turn: (u64, u64),
    /// when to let the hands go on, see release()
    pub(crate) releases: Vec<f64>,

    // --- the keyboard
    pub(crate) keys: Vec<(u16, bool)>,
    pub(crate) held: bool,
    pub(crate) tapped: f64,
    /// when the talk key went down on the keyboard, INFINITY while it is up, and whether it was only the beginning of a combination such as Ctrl+C
    down_at: f64,
    pub(crate) chord: bool,
    pub(crate) pressed: Option<(i32, i32)>,

    // --- running
    pub running: bool,
    /// words on their way into the command that runs; it is looking for the last time whether there are any
    pub(crate) handing: usize,
    pub(crate) ending: bool,
    pub command: String,
    pub started: f64,
    pub was_open: (f64, bool),
    /// when words last went to the task; it goes on without the mouse
    pub(crate) task_at: f64,
    pub stepped_aside: bool,

    // --- beside a running task, see side.rs
    pub lanes: Vec<Lane>,
    pub(crate) lane_ids: u64,
    /// what stands in front of the task, and until when the last thing they were told is being read
    pub over: Option<Over>,
    pub(crate) read_until: f64,
    /// answers that another one took the place of before they could be read
    pub(crate) unread: Vec<Over>,
    /// results that wait to be shown, in this order
    pub(crate) turns: Vec<u64>,
    /// the words being said now are not for the task; who asks now, 0 for the task; when they last pressed Escape
    pub(crate) set_apart: bool,
    pub asker: u64,
    pub(crate) escaped: f64,

    /// the step Dive proposed last, and those they did not want
    pub lead: String,
    pub turned_down: HashSet<String>,

    // --- asking before a risky step
    pub asking: bool,
    pub answered: Option<bool>,
    pub(crate) one_question: bool,
    pub about: (String, String),
    pub(crate) about_id: u64,
    pub ask_until: f64,
    pub asked_at: f64,
    pub note: String,
    /// the note is about something else than the question
    pub(crate) noted: bool,
    pub weighing: usize,
    pub(crate) weighed: Map<String, Value>,
    /// the background job that asks, or None when it is the step under way
    pub job: Option<Job>,

    /// what it has written on the screen
    pub written: Written,
}
/// All that somebody waits for.
#[derive(PartialEq)]
struct Waited([bool; 11], [u64; 8], [usize; 7], Option<bool>);
impl State {
    fn waited(&self) -> Waited {
        let at = |t: Option<f64>| t.unwrap_or(-1.0).to_bits();
        Waited(
            [self.running, self.talking, self.asking, self.scout_on, self.closed, self.ending, self.one_question, self.held, self.kept.is_some() || self.drawn, self.carry.is_some(), self.idle_at.is_some()],
            [at(self.idle_at), at(self.carry.as_ref().map(|_| self.carry_until)), at(self.teaching.as_ref().map(|t| t.until)), at(self.asking.then_some(self.ask_until)), at(self.releases.first().copied()), self.turn.1, at(self.over.as_ref().map(|o| o.until)), at(self.written.ends())],
            [self.weighing, self.handing, self.keys.len(), self.releases.len(), self.jobs.len(), self.lanes.iter().map(|l| 1 + 16 * l.at_work()).sum(), self.turns.len()],
            self.answered,
        )
    }
    pub(crate) fn cfg(&self, name: &str) -> &str {
        self.cfg.get(name).and_then(Value::as_str).unwrap_or("")
    }
    pub(crate) fn on(&self, name: &str) -> bool {
        self.cfg.get(name).and_then(Value::as_bool).unwrap_or(false)
    }
    pub fn listening(&self) -> bool {
        (self.cfg("mode") != "key" || self.asking || self.on("hands_free")) && !self.muted // a question can always be answered out loud
    }
    pub(crate) fn talk_key(&self) -> String {
        key_title(self.cfg("talk_key"))
    }
    /// The last task that was theirs. What another program gave stands in the history too, but they never said it, and its result was no answer to them.
    pub(crate) fn last(&self) -> Option<&Value> { self.history.iter().find(|h| h["by"].is_null()) }
    pub(crate) fn result(&self) -> Option<&str> {
        self.last().and_then(|h| h["result"].as_str())
    }
    fn phase(&self) -> &str {
        self.state["phase"].as_str().unwrap_or("")
    }
    pub(crate) fn phase_is(&self, any: &[&str]) -> bool {
        any.contains(&self.phase())
    }
    /// Something goes on that Dive has to be quick for. What people say to each other is not: scout_on means the words may be for Dive.
    fn wakeful(&self) -> bool {
        self.at_work() || self.scout_on || self.asking || self.held || self.teaching.is_some() || !self.jobs.is_empty()
    }
    pub(crate) fn keep_entry(&mut self, entry: Value) {
        self.history.insert(0, entry);
        self.history.truncate(KEEP);
    }
}

/// Claude Code is being looked for, installed or signed in: whether that goes on, whether they stopped it, and whether they want the page to sign in on once more.
#[derive(Default)]
struct Connects { busy: bool, stop: bool, again: bool, checks: bool, then: bool }

pub struct Core {
    pub(crate) me: Weak<Core>,
    connects: Mutex<Connects>,
    pub clock: Arc<dyn Clock>,
    send: Send_,
    pub(crate) on_cue: OnCue,
    config_path: PathBuf,
    pub history_path: PathBuf,
    /// how long everything took, without a word of what it was
    pub(crate) times: crate::times::Times,
    reports: PathBuf,
    pub hands: Arc<dyn Hands>,
    pub eyes: Arc<dyn Eyes>,
    /// those of the agent. They work in the window of the task, which need not be the one in front
    pub theirs: Arc<dyn Hands>,
    pub(crate) sides: Option<Sides>,
    pub(crate) starting: Mutex<()>,
    /// what the conversations beside a task are made of
    pub(crate) made_of: (PathBuf, Option<Brains>),
    pub pc: Pc,
    /// what the core asks. It is `dive` unless a test brought another one
    pub agent: Arc<dyn Mind>,
    /// the real agent
    pub dive: Option<Arc<Agent>>,
    pub memory: Arc<Memory>,
    pub account: Arc<Account>,
    pub(crate) decider: Decides,
    /// words are taken in here one after the other, also when the listener has found the end of something in them
    pub(crate) hearing: parking_lot::ReentrantMutex<()>,
    pub judge: Judge<judge::For, Asking<Later>>,
    pub(crate) readings: Judge<Reading, Asking<(Value, &'static Value)>>,
    pub(crate) replies: Judge<(String, String), Asking<String>>,
    pub quiet: Quiet,
    pub post: Post,
    /// where goes what is made for other people
    pub(crate) made: PathBuf,
    /// what goes on when they work the PC by voice alone, see access.rs
    pub(crate) access: Mutex<Here>,
    ears: Mutex<Option<Arc<dyn Hearing>>>,
    s: Mutex<State>,
    pub(crate) level_at: Mutex<f64>,
    keys: Mutex<Option<Keys>>,
    threads: AtomicUsize,
}

/// str.title()
pub fn dive_title(s: &str) -> String {
    let mut inside = false;
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        if inside { out.extend(c.to_lowercase()) } else { out.extend(c.to_uppercase()) }
        inside = c.is_lowercase() || c.is_uppercase();
    }
    out
}
/// A key as it is written on it.
pub(crate) fn key_title(k: &str) -> String { if k == "fn" { k.into() } else { dive_title(k) } }
/// round(x, 1)
pub(crate) fn tenth(x: f64) -> f64 {
    format!("{x:.1}").parse().unwrap_or(x)
}
pub(crate) fn hit(re: &Re, text: &str) -> bool {
    re.is_match(text).unwrap_or(false)
}
/// str() of a list of texts
pub(crate) fn list<S: AsRef<str>>(all: &[S]) -> String {
    format!("[{}]", all.iter().map(|s| py::repr(s.as_ref())).collect::<Vec<_>>().join(", "))
}
/// What came from the interface, as text.
fn text(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Null => String::new(),
        v => v.to_string(),
    }
}
pub(crate) fn truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64() != Some(0.0),
        Value::String(s) => !s.is_empty(),
        Value::Array(a) => !a.is_empty(),
        Value::Object(o) => !o.is_empty(),
    }
}
pub(crate) type More<'a> = &'a [(&'a str, Value)];

/// What of half a page fits below a picture: its beginning, up to the end of a sentence. All of it is in the history.
pub(crate) fn in_short(text: &str) -> String {
    if text.chars().count() <= 420 && text.lines().count() <= 10 { return text.into() }
    let head = py::head(text.lines().find(|l| !l.trim().is_empty()).unwrap_or(text), 260);
    let end = head.rmatch_indices(['.', '!', '?']).map(|(i, _)| i + 1).find(|i| *i > 60 && head[*i..].starts_with([' ']) || *i == head.len());
    format!("{}\nClick me to read all of it", end.map_or_else(|| format!("{} …", head.rsplit_once(' ').map_or(head, |h| h.0)), |e| head[..e].to_string()))
}
impl Core {
    pub fn new(o: Options) -> Arc<Core> {
        let clock = o.clock.clone().unwrap_or_else(|| Arc::new(Real::default()));
        let ours = o.folder == dive_types::home();
        let saved = match read_json(&o.folder.join("config.json")) {
            Some(Value::Object(saved)) => saved,
            _ => Map::new(),
        };
        let mut cfg = DEFAULTS.clone();
        for (k, v) in &mut cfg {
            if let Some(s) = saved.get(k) {
                *v = s.clone();
            }
        }
        if !cfg["talk_key"].as_str().is_some_and(|k| KEY_CODES.iter().any(|x| x.0 == k)) {
            cfg["talk_key"] = DEFAULTS["talk_key"].clone();
        }
        // a config file somebody edited by hand
        if !(cfg["writing"].is_null() || cfg["writing"].is_object()) {
            cfg["writing"] = Value::Null;
        }
        let mine = own::Server::from(&cfg["own"]);
        if mine.is_none() {
            cfg["own"] = Value::Null;
            if cfg["model"] == own::NAME { cfg["model"] = DEFAULTS["model"].clone() }
        }
        own::set(mine);
        if !cfg["wake"].as_array().is_some_and(|w| wake::r#use(w).is_ok()) {
            cfg["wake"] = DEFAULTS["wake"].clone();
            let _ = wake::r#use(&wake::DEFAULT);
        }
        let mut sides = o.sides;
        let mut beside = None;
        // the agent works in the window of its task, and the core sees and does what they do themselves: so each has its own hands and eyes
        let (hands, eyes, pc, agents) = match (o.hands, o.eyes) {
            (None, None) => {
                let real = Arc::new(dive_desk::hands::Hands::new());
                let (hands, eyes, b) = dive_desk::beside::pair();
                beside = Some(b);
                sides = sides.or_else(|| o.mind.is_none().then(Sides::real));
                let agent_pc = o.agent_pc.unwrap_or_else(|| dive_agent::Pc::real(hands.clone()));
                (real.clone() as Arc<dyn Hands>, Arc::new(dive_desk::screen::Eyes::new()) as Arc<dyn Eyes>, o.pc.unwrap_or_else(|| Pc::real(real)), (hands as Arc<dyn Hands>, eyes as Arc<dyn Eyes>, agent_pc))
            }
            (None, Some(eyes)) => {
                let real = Arc::new(dive_desk::hands::Hands::new());
                let agent_pc = o.agent_pc.unwrap_or_else(|| dive_agent::Pc::real(real.clone()));
                (real.clone() as Arc<dyn Hands>, eyes.clone(), o.pc.unwrap_or_else(|| Pc::real(real.clone())), (real as Arc<dyn Hands>, eyes, agent_pc))
            }
            (Some(hands), eyes) => {
                let eyes = eyes.unwrap_or_else(|| Arc::new(dive_desk::screen::Eyes::new()));
                let own = o.own.unwrap_or_else(|| (hands.clone(), eyes.clone()));
                (hands, eyes, o.pc.unwrap_or_default(), (own.0, own.1, o.agent_pc.unwrap_or_default()))
            }
        };
        if !saved.contains_key("model") {
            // the first start: take what is there
            cfg["model"] = json!(if (pc.has_claude)() { "auto" } else if (pc.has_key)() { CHEAP } else { "chatgpt" });
        }
        let history = match read_json(&o.folder.join("data").join("history.json")) {
            Some(Value::Array(all)) => all,
            _ => vec![],
        };
        let chosen = |k: &str| cfg[k].as_str().unwrap_or("").to_string();
        let (model, gpt, fast) = (chosen("model"), chatgpt::choose(&[], cfg["chatgpt_model"].as_str()), cfg["fast"] == true);
        let account = Arc::new(Account::new((!ours).then(|| o.folder.join("data"))));
        let decides = Decides { now: Mutex::new(Decider::new(decider(decides(&model, &chosen("decider"))))), instead: o.decide };
        let state = State {
            history, muted: false, mic_problem: None, own: Value::Null, loads: o.listen.then(|| ("Starting".into(), String::new())), allowed: (pc.allowed)(), limits: Value::Null, notes: Map::new(), gpts: vec![], state: json!({"type": "state", "phase": "starting", "text": "Starting", "hint": "", "running": false}), idle_at: None, steps: vec![], closed: false,
            jobs: vec![], used: vec![], halted: f64::NEG_INFINITY, reading: false, kept: None, kept_told: false, drawn: false, teaching: None, orders: 0,
            heard_at: 0.0, talking: false, same_thought: false, window_until: 0.0, strikes: 0, cut: false, linger: o.linger, question: false, named: false, carry: None, carry_until: 0.0, before: Default::default(), sure: true, everyday: String::new(), vouched: String::new(),
            aside: false, attending: false, attended: Default::default(), attended_at: 0.0, guessed: String::new(), awaited: (0, 0), deciding: 0, pricked: false, told: vec![], ended_at: 0.0, call: false, called_at: 0.0, said: vec![], unnamed: Default::default(), half: Default::default(), quietly: String::new(), unsure_until: 0.0, others: (0.0, 0.0), called_off: 0.0, upto: 0, mark: 0, dropped: false, speech: String::new(), guesses: 0, early: 0, ahead: None,
            began: 0.0, view: None, view_at: 0.0, scout_on: false, turn: (0, 0), releases: vec![], keys: vec![], held: false, tapped: 0.0, down_at: f64::INFINITY, chord: false, pressed: None,
            running: false, handing: 0, ending: false, command: String::new(), started: 0.0, was_open: (0.0, false), task_at: 0.0, stepped_aside: false, lanes: vec![], lane_ids: 0, over: None, read_until: 0.0, unread: vec![], turns: vec![], set_apart: false, asker: 0, escaped: 0.0, lead: String::new(), turned_down: HashSet::new(),
            asking: false, answered: None, one_question: false, about: Default::default(), about_id: 0, ask_until: 0.0, asked_at: 0.0, note: String::new(), noted: false, weighing: 0, weighed: Map::new(), job: None, written: Written::default(), cfg,
        };
        let core = Arc::new_cyclic(|me: &Weak<Core>| {
            // whoever calls back holds no part of the core alive, and is not answered any more once it is gone
            macro_rules! back {
                (|$c:ident $(, $a:ident)*| $do:expr, $or:expr) => {{
                    let me = me.clone();
                    move |$($a),*| match me.upgrade() { Some($c) => $do, None => $or }
                }};
            }
            let (agent, dive): (Arc<dyn Mind>, Option<Arc<Agent>>) = match o.mind {
                Some(mind) => (mind, None),
                None => {
                    let agent = Agent::new(dive_agent::Setup {
                        on_step: Arc::new(back!(|c, text, kind| c.on_step(text, kind), ())),
                        confirm: Arc::new(back!(|c, reason, code| c.confirm(reason, code), false)),
                        on_cue: Arc::new(back!(|c, m| c.step_cue(&*c.theirs, m), ())),
                        on_limits: Arc::new(back!(|c, windows| c.on_limits(windows), ())),
                        folder: o.folder.clone(), model: model.clone(), account: Some(account.clone()), fast, hands: agents.0, eyes: agents.1, brains: o.brains.clone(), pc: agents.2, single: false, first: None, commands: None,
                    });
                    if let Some(b) = &beside {
                        b.on_change(back!(|c, hwnd| c.stepped_aside(hwnd), ()));
                    }
                    agent.commands.on_change(back!(|c| c.send(c.settings_event()), ()));
                    if dive_ears::speech::memory() > 11.0 { agent.keep_warm(6) }
                    (agent.clone(), Some(agent))
                }
            };
            agent.set_gpt(&gpt);
            let (once, time) = (agent.clone(), clock.clone());
            let memory = Arc::new(Memory::with_clock(&o.folder, Box::new(move |system, text| once.ask_once(system, text)), Box::new(move || time.now())));
            memory.set_on(state.on("memory"));
            // an answer came: whoever waits for it looks again
            let told = |me: Weak<Core>| move || if let Some(c) = me.upgrade() { c.clock.ring() };
            let (rang, asked) = (told(me.clone()), agent.clone());
            let judges = me.clone();
            let judge = Judge::new(move |q: Asking<Later>| for_whom(&asked, &(q.begin())()), move |words, verdict: Option<judge::For>| {
                if let Some(c) = judges.upgrade() {
                    c.judged(words, verdict);
                }
                rang();
                GUEST.take();
            }, |r: &String| judge::meant_for(r));
            let (rang, asked) = (told(me.clone()), agent.clone());
            let replies = Judge::new(move |q: Asking<String>| asked.answer_to(&q.begin()), move |_, _: Option<(String, String)>| { rang(); GUEST.take(); }, |r: &String| judge::reply(r));
            let rang = told(me.clone());
            let reads = me.clone();
            let read = move |q: (Value, &'static Value)| reads.upgrade().map(|c| c.decider.ask((&q.0, q.1), 1.2)).ok_or(Fault::Stopped);
            let readings = Judge::new(move |q: Asking<(Value, &'static Value)>| { let q = q.begin(); read(q) }, move |_, _: Option<Reading>| { rang(); GUEST.take(); }, |r: &Option<Answers>| deciding::read(r.as_ref()));
            let quiet = Quiet::new(me.clone(), (!ours).then(|| o.folder.join("made")), o.work);
            quiet.work.set_fast(fast);
            let folder = |name: &str| o.folder.join("data").join(name);
            Core {
                me: me.clone(), hearing: Default::default(), connects: Default::default(), clock: clock.clone(), send: o.send, on_cue: o.on_cue, config_path: o.folder.join("config.json"), history_path: folder("history.json"), times: crate::times::Times::new(folder("times.json")), reports: folder("research"), hands, eyes, theirs: agent.hands(), sides, starting: Mutex::new(()), made_of: (o.folder.clone(), o.brains.clone()), pc, agent, dive, memory, account,
                post: Post::new(me.clone()), made: if ours { PathBuf::from(dive_background::documents()).join("Dive") } else { o.folder.join("made") },
                decider: decides, judge, readings, replies, quiet, access: Mutex::default(), ears: Mutex::new(o.ears), s: Mutex::new(state), level_at: Mutex::new(0.0), keys: Mutex::new(None), threads: AtomicUsize::new(0),
            }
        });
        if let Some(dive) = &core.dive {
            core.fit_out(dive);
        }
        let me = core.me.clone();
        claude::set_on_fast(move || if let Some(c) = me.upgrade() { c.send(c.settings_event()) });
        core.go("models", |c| c.gpts());
        core.go("scout", |c| c.scout());
        if core.pc.others.is_some() { core.go("others", |c| c.hears_others()) }
        core.hears_keys();
        core.go("watch", |c| c.watch());
        core.go("recall", |c| c.recall());
        core.idle();
        core
    }
    /// Loads the speech models and opens the microphone. All but hearing works before that.
    pub fn hear(&self) {
        let wrong = self.open_ears().map(|ears| {
            ears.listen(self.get(State::listening));
            self.set_ears(Some(ears));
            self.expects();
        }).err();
        self.loads(None);
        if let Some(why) = wrong { self.show("error", py::head(&why.to_string(), 300), "", 0.0, &[]) } // typed commands still work
    }
    /// What it waits for before it can hear them. None: nothing any more.
    pub fn loads(&self, what: Option<(&str, &str)>) {
        self.set(|s| s.loads = what.map(|w| (w.0.into(), w.1.into())));
        self.send(self.listening_event());
        if self.get(|s| s.phase_is(&["starting", "idle"])) { self.idle() }
    }
    /// Without the permission for it nothing comes, see permits.
    fn hears_keys(&self) {
        if !self.pc.keys { return }
        let me = self.me.clone();
        *self.keys.lock() = Keys::listen(Box::new(move |vk, down, theirs| if let Some(c) = me.upgrade() {
            if theirs {
                c.types();
            }
            c.key(vk, down);
        }));
    }
    /// What an agent may ask of the core, whether it does the task or something beside it.
    pub(crate) fn fit_out(&self, agent: &Agent) {
        macro_rules! back {
            (|$c:ident $(, $a:ident)*| $do:expr, $or:expr) => {{
                let me = self.me.clone();
                move |$($a),*| match me.upgrade() { Some($c) => $do, None => $or }
            }};
        }
        agent.set_harmful(back!(|c, a, view, title| c.harmful(a, view, title), false));
        agent.set_ordered(back!(|c, step| c.ordered(step), None));
        agent.set_on_when(back!(|c, condition, then, hwnd, title, sign| c.quiet.when_sign(condition, then, hwnd, title, sign), Err(Fault::Stopped)));
        agent.set_on_inbox(back!(|c, wish, hwnd, title| c.post.begins(wish, hwnd, title), Err(Fault::Stopped)));
        agent.set_on_find(dive_background::finder::find);
        agent.set_on_research(back!(|c, question, then, instead| c.research(question, then, instead), ()));
        agent.set_on_wake(back!(|c, say, add| c.call_me(say, add), None));
        agent.set_on_write(back!(|c, w| c.write(w), Err(Fault::Stopped)));
        agent.set_written(back!(|c| c.written_lines(), vec![]));
        let memory = self.memory.clone();
        agent.set_memory(move || memory.brief());
    }
    fn open_ears(&self) -> Result<Arc<dyn Hearing>> {
        macro_rules! back {
            (|$c:ident $(, $a:ident)*| $do:expr, $or:expr) => {{
                let me = self.me.clone();
                Box::new(move |$($a),*| match me.upgrade() { Some($c) => $do, None => $or })
            }};
        }
        let calls = dive_ears::Calls {
            on_partial: back!(|c, text, forced| c.on_partial(text, forced), ()),
            on_heard: back!(|c, text, forced| c.on_heard(text, forced), ()),
            on_level: back!(|c, level| c.on_level(level), ()),
            on_mic: back!(|c, problem| c.on_mic(problem), ()),
            on_pause: back!(|c, text, forced| c.on_pause(text, forced), None),
            on_early: back!(|c, text, forced| c.on_early(text, forced), ()),
            name: Box::new(dive_words::wake::says),
            worth: back!(|c, text, forced| c.worth(text, forced), false),
        };
        let (mic, mine) = self.get(|s| (s.cfg["microphone"].as_str().map(Into::into), s.on("my_voice")));
        let ears = dive_ears::Ears::new(mic, calls)?;
        ears.keep_voice(mine.then(|| self.voice_file()));
        Ok(Arc::new(ears))
    }

    // --- the state, waiting and threads -------------------------------------
    pub fn get<T>(&self, f: impl FnOnce(&State) -> T) -> T {
        f(&self.s.lock())
    }
    /// Nothing but the state may be touched in f.
    pub fn set<T>(&self, f: impl FnOnce(&mut State) -> T) -> T {
        let (out, changed) = {
            let mut s = self.s.lock();
            let was = s.waited();
            let out = f(&mut s);
            (out, was != s.waited())
        };
        if changed {
            self.clock.ring();
        }
        out
    }
    pub fn now(&self) -> f64 {
        self.clock.now()
    }
    pub fn closed(&self) -> bool {
        self.get(|s| s.closed)
    }
    /// Waits until `what` is true, at most until that moment. False when it did not become true, or Dive is closing.
    pub(crate) fn until(&self, at: f64, mut what: impl FnMut() -> bool) -> bool {
        loop {
            let seen = self.clock.rings();
            if what() {
                return true;
            }
            if self.closed() || self.now() >= at {
                return false;
            }
            self.clock.wait(at, seen);
        }
    }
    pub(crate) fn go(&self, name: &str, f: impl FnOnce(&Arc<Core>) + Send + 'static) {
        let Some(core) = self.me.upgrade() else { return };
        let guest = self.clock.guest();
        self.threads.fetch_add(1, SeqCst);
        let inside = core.clone();
        let began = std::thread::Builder::new().name(name.into()).spawn(move || {
            if let Some(g) = &guest {
                g.enter();
            }
            let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| f(&inside)));
            inside.threads.fetch_sub(1, SeqCst);
            inside.clock.ring();
        });
        if began.is_err() {
            core.threads.fetch_sub(1, SeqCst);
        }
    }
    /// Threads of the core that are at work or wait.
    pub fn threads(&self) -> usize {
        self.threads.load(SeqCst)
    }
    pub(crate) fn asking<Q>(&self, what: Q) -> Asking<Q> {
        Asking { what, guest: self.clock.guest() }
    }
    pub fn ears(&self) -> Option<Arc<dyn Hearing>> {
        self.ears.lock().clone()
    }
    /// Hears through this from now on.
    pub fn set_ears(&self, ears: Option<Arc<dyn Hearing>>) {
        *self.ears.lock() = ears;
    }

    // --- what the interface shows -------------------------------------------
    pub(crate) fn send(&self, m: Value) {
        (self.send)(m);
    }
    /// hold: seconds until it goes away, 0 for as long as nothing else comes. What Dive says is written on the screen. With "small" in more it is no answer but a word on
    /// the side, with "mode" it stands there as long as that lasts.
    pub(crate) fn show(&self, phase: &str, text: &str, hint: &str, hold: f64, more: More) {
        let now = self.now();
        let has = |k: &str| more.iter().any(|m| m.0 == k);
        // an answer with a picture has its words below it
        let under = has("card") && self.get(|s| s.kept.as_ref().is_some_and(|k| k.0 == text));
        let written = phase == "say" && !text.is_empty() && (!has("card") || under) && !has("small");
        if written && !under && !has("written") {
            self.writes(&if hint.is_empty() { text.to_string() } else { format!("{text}\n{hint}") });
        }
        let state = self.set(|s| {
            s.idle_at = (hold > 0.0).then_some(now + hold);
            s.state = json!({"type": "state", "phase": phase, "text": text, "hint": hint, "running": s.running, "steps": s.steps.len(), "command": s.command});
            for (k, v) in more {
                s.state[*k] = v.clone();
            }
            if s.kept.is_some() {
                s.state["kept"] = json!(true); // the picture of an answer stays, whatever else goes on
            }
            if written {
                s.state["written"] = json!(true);
            }
            if s.window_until > now && !s.running && s.listening() {
                s.state["with"] = json!(tenth(s.window_until - now)); // so long they need no name
            }
            s.state.clone()
        });
        self.send(state);
        if written && under && !self.set(|s| std::mem::replace(&mut s.kept_told, true)) {
            // without words of its own the pictures come first, and what is said comes after them
            let after = more.iter().any(|(k, v)| *k == "card" && v["views"].is_array() && v["text"] == "");
            if !more.iter().any(|(k, v)| *k == "card" && says_it_all(v, text)) { self.writes_under(&in_short(text), after) }
        }
    }

    /// Nothing to do: what is still going on or still open comes back into view.
    pub(crate) fn idle(&self) {
        if self.sides.is_some() && self.get(|s| s.over.is_some() || s.at_work()) {
            return self.front();
        }
        if let Some((text, hint)) = self.mode_line() {
            return self.show("listening", &text, &hint, 0.0, &[("mode", json!(true))]);
        }
        enum Open { Reads(String, String, Value, f64), Answer(String, Value), Loads((String, String)), Nothing }
        match self.get(|s| match (s.jobs.first(), &s.kept) {
            (Some(j), _) => {
                let last = j.steps.last().map(|l| (l["text"].as_str().unwrap_or("").to_string(), l["kind"].clone()));
                let (text, kind) = last.unwrap_or_else(|| (j.question.clone(), json!("research")));
                Open::Reads(text, j.question.clone(), kind, j.at)
            }
            (_, Some(k)) => Open::Answer(k.0.clone(), k.1.clone()),
            _ => s.loads.clone().map_or(Open::Nothing, Open::Loads),
        }) {
            Open::Reads(text, question, kind, at) => self.show("research", &text, &question, 0.0, &[("kind", kind), ("began", json!(at))]),
            Open::Answer(text, card) => self.show("say", &text, "", 0.0, &[("card", card)]),
            Open::Loads((what, hint)) => self.show("starting", &what, &hint, 0.0, &[]),
            Open::Nothing => self.show("idle", "", "", 0.0, &[]),
        }
    }

    /// Everything the interface needs when it opens.
    pub fn snapshot(&self) -> Vec<Value> {
        let mut out = vec![self.settings_event(), self.listening_event(), self.history_event(), self.quiet.event(), self.get(|s| s.state.clone())];
        let limits = self.get(|s| s.limits.clone());
        if truthy(&limits) {
            out.push(json!({"type": "limits", "windows": limits}));
        }
        out
    }
    pub(crate) fn history_event(&self) -> Value {
        json!({"type": "history", "tasks": self.get(|s| s.history.clone())})
    }

    pub fn settings_event(&self) -> Value {
        let mics = (self.pc.microphones)();
        let (mut settings, notes, gpts) = self.get(|s| (s.cfg.clone(), s.notes.clone(), s.gpts.clone()));
        let fast = settings["fast"] == true;
        settings.insert("behind".into(), json!(self.quiet.on()));
        settings.insert("startup".into(), json!((self.pc.starts)()));
        let commands: Vec<Value> = self.agent.commands().values().map(|c| json!({"name": c["name"], "about": c["about"], "script": truthy(&c["ps"]), "inputs": c["inputs"]})).collect();
        let mut all = json!({
            "type": "settings", "settings": settings, "fast_problem": if fast { claude::fast_problem() } else { None }, "decider_problem": if self.decider.instead.is_some() { None } else { self.decider.get().problem() },
            "memory": self.memory.shown(), "keys": KEY_CODES.map(|k| k.0), "mics": mics, "cloud": (self.pc.has_key)(), "claude": (self.pc.has_claude)(), "notes": notes,
            "chatgpt": {"on": self.account.on(), "busy": self.account.busy(), "email": self.account.email(), "models": gpts, "model": self.agent.gpt()},
            "commands": commands,
        });
        let allowed = self.get(|s| s.allowed.clone());
        if !allowed.is_null() { all["allowed"] = allowed }
        all["own"] = self.get(|s| s.own.clone());
        all
    }

    pub(crate) fn listening_event(&self) -> Value {
        let asleep = self.asleep();
        self.get(|s| {
            let mut e = json!({"type": "listening", "on": s.listening() && !asleep && s.mic_problem.is_none() && s.loads.is_none(), "problem": s.mic_problem});
            if let Some((what, _)) = &s.loads { e["loads"] = json!(what) }
            if asleep {
                e["asleep"] = json!(true);
            }
            e
        })
    }

    pub fn on_limits(&self, windows: Value) {
        if truthy(&windows) && self.set(|s| std::mem::replace(&mut s.limits, windows.clone()) != windows) {
            self.send(json!({"type": "limits", "windows": windows}));
        }
    }

    pub fn on_step(&self, text: &str, kind: &str) {
        if kind == "wait" {
            return;
        }
        self.add_step(text, kind);
        // the first thing it does, unless that is to change the words that stand there
        if kind != "overlay" && self.get(|s| s.steps.iter().filter(|x| x["kind"] != "overlay").count() == 1) {
            self.moved_on();
        }
        let (over, waits) = self.get(|s| (s.over.is_some(), s.asking || s.talking && s.set_apart));
        if over {
            return self.put_over(); // it goes on below what is in front of it
        }
        if kind != "say" && !waits && !self.agent.talking() {
            // while they talk, their words stay on show and steps collect above
            self.show("working", text, &self.get(|s| s.command.clone()), 0.0, &[("kind", json!(kind))]);
        }
    }
    pub(crate) fn add_step(&self, text: &str, kind: &str) {
        let now = self.now();
        self.times.step(now);
        let step = self.set(|s| {
            let step = json!({"text": text, "kind": kind, "t": tenth(now - s.started)});
            s.steps.push(step.clone());
            step
        });
        self.send(json!({"type": "step", "step": step}));
    }

    // --- controls -----------------------------------------------------------
    /// What the interface may call, by the names it uses. False for what is not for the core, such as "panel".
    pub fn call(&self, name: &str, value: Value) -> bool {
        match name {
            "ready" => self.snapshot().into_iter().for_each(|e| self.send(e)),
            "run" => {
                dive_desk::hands::not_theirs(); // the keys were for this command
                self.submit(&text(&value));
            }
            "stop" => self.stop(),
            "clear" => self.clear_history(),
            "wipe" => self.wipe(),
            "dismiss" => self.dismiss(),
            "sign_in" => self.sign_in(),
            "cancel_sign_in" => self.account.cancel(),
            "sign_out" => self.sign_out(),
            "remove_key" => self.remove_key(),
            "stop_research" => self.stop_research(),
            "end_teaching" => self.end_teaching(),
            "answer" => self.answer(truthy(&value)),
            "listen" => self.listen(truthy(&value)),
            "spot" => self.stands(value),
            "set" => if let Value::Object(changes) = value { self.change(changes) },
            "forget" => { let _ = self.agent.forget_command(&text(&value)); }
            "save_key" => self.save_key(&text(&value)),
            "find_own" => self.find_own(&text(&value)),
            "own_key" => self.own_key(&text(&value)),
            "pick_own" => self.pick_own(&text(&value)),
            "drop_own" => self.drop_own(),
            "browse" => self.browse(&text(&value)),
            "claude_check" => self.claude_is(false),
            "claude_connect" => self.claude_is(true),
            "claude_cancel" => { let mut c = self.connects.lock(); (c.stop, c.then) = (true, false) }
            "claude_page" => self.connects.lock().again = true,
            "new_wake" => self.new_wake(&text(&value)),
            "drop_wake" => self.drop_wake(&text(&value)),
            "teach" => self.teach(&text(&value)),
            "allow_mic" => if MAC { (self.pc.allow)("microphone") } else { (self.pc.open_page)("ms-settings:privacy-microphone") },
            "allow" => (self.pc.allow)(&text(&value)),
            "open_report" => self.open_report(&text(&value)),
            "background" => self.background(&text(&value)),
            "stop_job" => self.quiet.stop(&text(&value)),
            "stop_all" => self.stop_all(),
            "browser_sign_in" => self.quiet.sign_in(&text(&value)),
            "open_job" => self.open_job(&text(&value)),
            "forget_fact" => self.forget_fact(&text(&value)),
            "forget_all" => self.forget_all(),
            _ => return false,
        }
        true
    }

    /// Python: set(). Settings by name. Something that does not exist changes nothing.
    pub fn change(&self, changes: Map<String, Value>) {
        if let Some(on) = changes.get("startup").and_then(Value::as_bool) { // Windows keeps this one
            (self.pc.start)(on);
            self.send(self.settings_event());
            if changes.len() == 1 { return }
        }
        // phrases and the place have their own checks, see add_wake and stands
        let changes: Map<String, Value> = changes.into_iter().filter(|(k, _)| k != "wake" && k != "spot" && k != "writing" && k != "own" && DEFAULTS.contains_key(k)).collect();
        let fits = |k: &str, fine: &dyn Fn(&Value) -> bool| changes.get(k).is_none_or(fine);
        let one_of = |v: &Value, all: &[&str]| v.as_str().is_some_and(|v| all.contains(&v));
        let model = |v: &Value| one_of(v, &CLAUDES) || one_of(v, &["chatgpt", "nemotron"]) || v.as_str().is_some_and(|v| if v == own::NAME { own::now().is_some() } else { cloud::about(v).is_some() });
        if !(fits("mode", &|v| one_of(v, &["wake", "open", "key"])) && fits("talk_key", &|v| one_of(v, &KEY_CODES.map(|k| k.0))) && fits("model", &model) && fits("background_model", &|v| one_of(v, &BEHIND))
            && fits("decider", &|v| one_of(v, &DECIDERS.map(|d| d.0))) && fits("patience", &|v| one_of(v, &PATIENCE)) && ["fast", "memory", "captions", "hands_free", "my_voice", "agents", "updates"].iter().all(|k| fits(k, &Value::is_boolean)) && fits("chatgpt_model", &|v| v.is_null() || v.is_string()))
        {
            return;
        }
        let (mode, voice) = (changes.contains_key("mode"), changes.contains_key("my_voice"));
        let (cfg, gpts) = self.set(|s| {
            for (k, v) in changes {
                s.cfg.insert(k, v);
            }
            s.muted &= !mode;
            (s.cfg.clone(), s.gpts.clone())
        });
        let (name, fast) = (|k: &str| cfg[k].as_str().unwrap_or(""), cfg["fast"] == true);
        self.agent.use_model(name("model"), &chatgpt::choose(&gpts, cfg["chatgpt_model"].as_str()), fast);
        self.end_sides();
        self.quiet.work.set_fast(fast);
        self.decider.choose(decides(name("model"), name("decider")));
        self.memory.set_on(cfg["memory"] == true);
        self.write_config();
        if let Some(ears) = self.ears() {
            ears.set_mic(cfg["microphone"].as_str().map(Into::into));
            if voice { ears.keep_voice((cfg["my_voice"] == true).then(|| self.voice_file())) }
        }
        self.listen(!self.get(|s| s.muted));
        self.expects();
        self.send(self.settings_event());
    }
    /// Where the dot rests, because they carried it there: how far from the left and from the top, as parts of the screen. Null: in the corner at the bottom right.
    fn stands(&self, at: Value) {
        let inside = |v: &Value| v.as_f64().is_some_and(|v| (0.0..=1.0).contains(&v));
        if at.is_null() || at.as_array().is_some_and(|a| a.len() == 2 && a.iter().all(inside)) {
            self.set(|s| s.cfg.insert("spot".into(), at));
            self.write_config();
        }
    }
    fn voice_file(&self) -> PathBuf { self.history_path.with_file_name("voice.json") }
    pub(crate) fn write_config(&self) {
        let cfg = self.get(|s| s.cfg.clone());
        if let Err(e) = write_json(&self.config_path, &Value::Object(cfg)) {
            eprintln!("the settings could not be saved: {e}");
        }
    }
    pub(crate) fn write_history(&self) {
        let history = self.get(|s| s.history.clone());
        if let Err(e) = write_json(&self.history_path, &Value::Array(history)) {
            eprintln!("the history could not be saved: {e}");
        }
    }

    // --- what they call Dive ------------------------------------------------
    fn phrases(&self) -> Vec<Value> {
        self.get(|s| s.cfg["wake"].as_array().cloned().unwrap_or_default())
    }
    fn wakes(&self, phrases: Vec<Value>) {
        let _ = wake::r#use(&phrases);
        self.set(|s| s.cfg["wake"] = Value::Array(phrases));
        self.write_config();
        self.agent.renamed();
        self.end_sides();
        self.send(self.settings_event());
    }

    /// A new phrase. Returns why it cannot be used, or None. An unusual word is learned by ear right after.
    pub fn add_wake(&self, say: &str, only: bool) -> Option<String> {
        let say = say.split_whitespace().collect::<Vec<_>>().join(" ");
        let say = say.trim_matches(|c| " ,.!?\"“”".contains(c));
        let mut others = if only { vec![] } else { self.phrases() };
        let names: Vec<&str> = others.iter().filter_map(|p| p["say"].as_str()).collect();
        let wrong = wake::problem(say, &names).or_else(|| (others.len() >= wake::MOST).then(|| format!("{} phrases is the most", wake::MOST)));
        self.add_note("wake", wrong.as_deref());
        if wrong.is_none() {
            let mut c = say.chars();
            let say: String = c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default();
            others.push(json!({"say": say, "heard": []}));
            self.wakes(others);
        }
        wrong
    }
    /// They asked for it by voice.
    pub fn call_me(&self, say: &str, add: bool) -> Option<String> {
        self.add_wake(say, !add)
    }
    /// Typed in Settings.
    pub fn new_wake(&self, say: &str) {
        if self.add_wake(say, false).is_none() && let Some(ears) = self.ears()
            && wake::phrases().last().is_some_and(|p| p.name.split_whitespace().any(|w| !ears.knows(w)))
            && let Some(say) = self.phrases().last().and_then(|p| p["say"].as_str())
        {
            self.teach(say);
        }
    }
    pub fn drop_wake(&self, say: &str) {
        let mut left = self.phrases();
        left.retain(|p| p["say"] != say);
        if !left.is_empty() {
            self.add_note("wake", None);
            self.wakes(left);
        }
    }

    /// Listens to the phrase a few times and keeps how the speech model writes it, in this voice.
    pub fn teach(&self, say: &str) {
        let Some(ears) = self.ears().filter(|_| self.phrases().iter().any(|p| p["say"] == say)) else { return };
        let until = self.now() + TEACH_FOR;
        self.set(|s| s.teaching = Some(Teaching { say: say.into(), heard: vec![], until }));
        ears.listen(true);
        self.teach_event();
    }
    fn teach_event(&self) {
        let t = self.get(|s| s.teaching.clone());
        self.send(json!({"type": "teach", "say": t.as_ref().map(|t| &t.say), "heard": t.as_ref().map_or(&[][..], |t| &t.heard), "of": TEACH}));
    }
    pub(crate) fn taught(&self, text: &str) {
        let (until, other) = (self.now() + TEACH_FOR, self.ears().map(|e| e.other()).unwrap_or_default());
        let Some((say, times)) = self.set(|s| {
            let t = s.teaching.as_mut()?;
            t.heard.push(text.trim_matches([' ', '.', ',', '!', '?']).into());
            t.until = until;
            Some((t.say.clone(), t.heard.len()))
        }) else { return };
        let name = wake::Phrase::new::<&str>(&say, &[]).name;
        for form in [text, &other] {
            let form = if form.is_empty() { String::new() } else { wake::words(&wake::Phrase::new::<&str>(form, &[]).name).join(" ") };
            let fits = form.chars().filter(|c| *c != ' ').count() > 3 && wake::like(&form, &name) > 0.3 && form.split(' ').count() <= name.split_whitespace().count() + 2 && !form.split(' ').all(|w| wake::TAKEN.contains(w));
            if fits && form != name {
                self.set(|s| {
                    let heard = s.cfg["wake"].as_array_mut().and_then(|w| w.iter_mut().find(|p| p["say"] == say.as_str())).map(|p| &mut p["heard"]);
                    if let Some(heard) = heard && !heard.as_array().is_some_and(|h| h.iter().any(|h| h == form.as_str())) {
                        let mut all = heard.as_array().cloned().unwrap_or_default();
                        all.push(json!(form));
                        *heard = Value::Array(all.split_off(all.len().saturating_sub(8)));
                    }
                });
            }
        }
        self.teach_event();
        if times >= TEACH {
            self.end_teaching();
            self.wakes(self.phrases());
        }
    }
    pub fn end_teaching(&self) {
        if self.set(|s| s.teaching.take()).is_none() {
            return;
        }
        if let Some(ears) = self.ears() {
            ears.listen(self.get(State::listening));
        }
        self.teach_event();
    }

    pub fn listen(&self, on: bool) {
        if on {
            self.wake_up();
        }
        self.set(|s| (s.muted, s.mic_problem) = (!on, None));
        if let Some(ears) = self.ears() {
            ears.listen(self.get(State::listening));
        }
        self.send(self.listening_event());
        if self.get(|s| !s.running && s.phase_is(&["idle", "listening", "error"])) {
            self.idle();
        }
    }

    // --- accounts -----------------------------------------------------------
    /// Which OpenAI models this ChatGPT account has. Asked at the start and after signing in.
    fn gpts(&self) {
        let found = if self.account.on() { self.account.models() } else { vec![] };
        if !found.is_empty() {
            let wanted = self.set(|s| {
                s.gpts = found.clone();
                s.cfg["chatgpt_model"].as_str().map(str::to_string)
            });
            self.agent.set_gpt(&chatgpt::choose(&found, wanted.as_deref()));
            self.send(self.settings_event());
        }
    }
    pub(crate) fn add_note(&self, about: &str, text: Option<&str>) {
        self.set(|s| {
            s.notes.shift_remove(about);
            if let Some(text) = text.filter(|t| !t.is_empty()) {
                s.notes.insert(about.into(), json!(text));
            }
        });
        self.send(self.settings_event());
    }
    fn tell(&self, phase: &str, text: &str, hint: &str) {
        if !self.get(|s| s.running) {
            self.show(phase, text, hint, 8.0, &[("small", json!(true))]);
        }
    }
    pub fn sign_in(&self) {
        if !self.account.busy() {
            self.go("sign in", |c| c.signs_in());
        }
    }
    fn signs_in(&self) {
        let done = Arc::new(AtomicBool::new(false));
        let there = done.clone();
        self.go("sign in shown", move |c| {
            // shows that it waits for the browser
            if !c.until(c.now() + 0.3, || there.load(SeqCst)) && !c.closed() {
                c.add_note("chatgpt", None);
            }
        });
        let got = self.account.sign_in(signin::open_browser);
        done.store(true, SeqCst);
        self.clock.ring();
        let wrong = got.as_ref().err().map(Fault::to_string);
        self.add_note("chatgpt", wrong.as_deref());
        if got == Ok(true) {
            self.gpts();
            self.change(Map::from_iter([("model".to_string(), json!("chatgpt"))]));
            self.tell("say", "You're using your ChatGPT plan", "Settings has a link to manage usage");
        } else if let Some(wrong) = wrong {
            self.tell("error", &wrong, "");
        }
    }
    pub fn sign_out(&self) {
        self.go("sign out", |c| {
            let ended = c.account.sign_out().unwrap_or(false);
            c.set(|s| s.gpts.clear());
            c.add_note("chatgpt", (!ended).then_some("Signed out here, but OpenAI did not confirm it. You can disconnect Dive in ChatGPT's settings"));
        });
    }
    pub fn save_key(&self, key: &str) {
        let key = key.trim().to_string();
        self.go("key", move |c| {
            let mut wrong = keystore::check(&key);
            if wrong.is_none() {
                wrong = keystore::save(&key).err().map(|e| e.to_string());
            }
            if wrong.is_none() {
                c.agent.forget_small(); // it may remember that there was no key
                let model = c.get(|s| s.cfg("model").to_string());
                if CLAUDES.contains(&model.as_str()) && !(c.pc.has_claude)() || model == "chatgpt" && !c.account.on() {
                    c.change(Map::from_iter([("model".to_string(), json!(CHEAP))]));
                }
            }
            c.add_note("openrouter", wrong.as_deref());
        });
    }
    pub fn remove_key(&self) {
        keystore::remove();
        self.agent.forget_small();
        self.add_note("openrouter", None);
    }
    /// Looks whether Claude Code is there and signed in. connect: and otherwise installs it and lets them sign in.
    fn claude_is(&self, connect: bool) {
        {
            let mut c = self.connects.lock();
            if c.busy {
                c.then |= connect && c.checks; // once the look that goes on is over
                return;
            }
            *c = Connects { busy: true, checks: !connect, ..Default::default() };
        }
        self.go("claude", move |c| {
            let tell = |phase: &str, more: Value| c.send(json!({"type": "claude", "phase": phase, "more": more}));
            let stop = || c.connects.lock().stop || c.closed();
            let again = || std::mem::take(&mut c.connects.lock().again);
            let step = |s: Step| match s {
                Step::Installing(bytes) => tell("installing", json!(bytes)),
                Step::SigningIn(_) => tell("signing", Value::Null),
            };
            tell("checking", Value::Null);
            let there = (c.pc.has_claude)();
            let run = || -> Result<bool> {
                if connect && stop() { return Err(Fault::Stopped) } // before it had begun
                if !there {
                    if !connect { return Ok(false) }
                    claude_setup::install(&stop, &step)?;
                }
                let exe = claude::claude_exe()?;
                if claude_setup::signed_in(&exe) { return if connect && stop() { Err(Fault::Stopped) } else { Ok(true) } }
                if !connect { return Ok(false) }
                claude_setup::sign_in(&exe, &stop, &again, &step)?;
                Ok(true)
            };
            let got = run();
            let then = { let mut n = c.connects.lock(); n.busy = false; std::mem::take(&mut n.then) };
            if then { return c.claude_is(true) }
            match got {
                Ok(true) => {
                    if connect { c.change(Map::from_iter([("model".to_string(), json!("auto"))])) } else { c.send(c.settings_event()) }
                    tell("ready", Value::Null);
                }
                Ok(false) => tell("out", json!(there)),
                Err(Fault::Stopped) => tell("out", json!((c.pc.has_claude)())),
                Err(e) => tell("failed", json!(e.to_string())),
            }
        });
    }
    pub fn browse(&self, page: &str) {
        match page {
            "usage" => (self.pc.open_page)(signin::USAGE),
            "key" => (self.pc.open_page)("https://openrouter.ai/settings/keys"),
            "claude" => (self.pc.open_page)("https://code.claude.com/docs/en/setup"),
            _ => {}
        }
    }

    /// Whether there are drawings on the screen, so that the window can offer to clear them.
    pub fn ink(&self, on: bool) {
        if !on {
            self.agent.set_ink(vec![]);
            self.get(|s| s.lanes.clone()).iter().for_each(|l| l.mind.set_ink(vec![]));
        }
        self.set(|s| s.drawn = on);
        self.send(json!({"type": "ink", "on": on}));
    }
    /// An answer that stays until they close it, click away from it or go on to something else.
    pub(crate) fn keep(&self, kept: Option<(&str, Value)>) {
        let line = kept.as_ref().map_or(String::new(), |(text, card)| {
            let title = card["title"].as_str().filter(|t| !t.is_empty()).unwrap_or(py::head(text, 80));
            format!("the answer {} with a {}", py::repr(title), card["view"]["kind"].as_str().filter(|k| !k.is_empty()).unwrap_or("text"))
        });
        let gone = self.set(|s| {
            s.kept_told = false;
            std::mem::replace(&mut s.kept, kept.map(|(text, card)| (text.into(), card))).is_some()
        });
        if gone { self.card_gone() }
        self.agent.set_kept(&line);
        self.get(|s| s.lanes.clone()).iter().for_each(|l| l.mind.set_kept(&line));
    }
    pub fn cue(&self, m: Cue) {
        if m.k == "unmark" && !m.ink {
            self.keep(None);
        }
        let mark = m.k == "mark";
        let spot = match m.k.as_str() {
            "mark" => m.marks.first().and_then(|k| k.area.or_else(|| k.points.last().map(|p| (p.0 - 20.0, p.1 - 20.0, p.0 + 20.0, p.1 + 20.0)))),
            "click" | "type" | "set" | "drag" | "hover" => m.area.or((m.x != 0.0 || m.y != 0.0).then_some((m.x - 20.0, m.y - 20.0, m.x + 20.0, m.y + 20.0))),
            _ => None,
        };
        if let Some(spot) = spot {
            let now = self.now();
            self.set(|s| s.written.spot = Some((spot, now)));
        }
        (self.on_cue)(m);
        if mark {
            self.ink(true);
        }
    }
    pub fn wipe(&self) {
        (self.on_cue)(Cue { k: "unmark".into(), ..Default::default() });
    }
    /// Closes an answer that stayed open.
    pub fn dismiss(&self) {
        self.keep(None);
        if self.set(|s| { s.unread.clear(); s.over.take_if(|o| o.until != EVER) }).is_some() {
            return self.front();
        }
        if self.get(|s| s.phase_is(&["say"]) && !s.running) {
            self.idle();
        }
    }

    // --- research -----------------------------------------------------------
    /// Starts reading in the background. Dive stays free for other commands.
    pub fn research(&self, question: &str, then: &str, instead: bool) {
        let (at, front) = (self.now(), self.eyes.front());
        if self.set(|s| {
            if instead && let Some(first) = s.jobs.first() {
                first.stop.store(true, SeqCst);
            }
            let id = rand::random();
            s.jobs.push(Research { id, question: question.into(), then: then.into(), at, steps: vec![], stop: Default::default(), orders: s.orders, front });
            !std::mem::replace(&mut s.reading, true)
        }) {
            self.go("research", |c| c.read_up());
        }
    }
    pub fn stop_research(&self) {
        self.get(|s| s.jobs.iter().for_each(|j| j.stop.store(true, SeqCst)));
    }
    fn read_up(&self) {
        loop {
            let at = self.now();
            let Some(job) = self.set(|s| {
                s.reading = !s.jobs.is_empty();
                let job = s.jobs.first_mut()?;
                job.at = at;
                Some(job.clone())
            }) else { return };
            let (me, id) = (self.me.clone(), job.id);
            let step = move |text: &str, kind: &str| {
                let Some(c) = me.upgrade() else { return };
                let now = c.now();
                if c.set(|s| {
                    if let Some(j) = s.jobs.iter_mut().find(|j| j.id == id) {
                        j.steps.push(json!({"text": text, "kind": kind, "t": tenth(now - j.at)}));
                    }
                    !s.running && s.phase_is(&["idle", "research"])
                }) {
                    c.idle();
                }
            };
            let stopped = || if job.stop.load(SeqCst) || self.closed() { Err(Fault::Stopped) } else { Ok(()) };
            let done = stopped().and_then(|_| self.agent.research(&job.question, Box::new(step), &stopped)).and_then(|report| Ok((research::save(&report, &job.question, &self.reports)?, report)));
            let (result, status) = match &done {
                Ok((_, report)) => (report["answer"].as_str().unwrap_or("").to_string(), "done"),
                Err(Fault::Stopped) => ("Stopped".into(), "stopped"),
                Err(e) => (format!("The research did not work: {}", py::head(&e.to_string(), 220)), "error"),
            };
            let name = done.as_ref().ok().map(|(path, _)| path.file_name().unwrap_or_default().to_string_lossy().into_owned());
            let now = self.now();
            self.set(|s| {
                let steps = if s.jobs.is_empty() { vec![] } else { s.jobs.remove(0).steps };
                let steps = &steps[steps.len().saturating_sub(STEPS)..];
                let mut entry = json!({"at": job.at, "command": job.question, "steps": steps, "result": result, "status": status, "secs": tenth(now - job.at)});
                if let Some(name) = &name {
                    entry["report"] = json!(name);
                }
                s.keep_entry(entry);
            });
            self.write_history();
            if let Ok((_, report)) = &done {
                self.agent.learn_about(&job.question, &research::told(report), "research");
                self.memory.note(&job.question, "Made a report", "done", &[]);
            }
            self.surface(move |c| c.show_report(&job, done.ok().map(|d| d.1), &result, status, name.as_deref()));
            self.send(self.history_event());
        }
    }
    /// The end of some research: the answer, or what went wrong.
    fn show_report(&self, job: &Research, report: Option<Value>, result: &str, status: &str, name: Option<&str>) {
        if let Some(report) = &report {
            let picture = if truthy(&report["diagram"]) { &report["diagram"] } else { &report["chart"] };
            self.keep(Some((result, json!({"title": report["title"], "text": result, "view": picture["view"], "report": name}))));
            let now = self.now();
            self.set(|s| {
                (s.window_until, s.question) = (now + AFTER_QUESTION + s.linger, false);
                s.told.push(job.question.clone());
                s.told.drain(..s.told.len().saturating_sub(3));
                s.ended_at = now;
            });
        }
        if self.get(|s| !s.running && s.phase_is(&["idle", "research", "say"])) {
            if status == "error" { self.show("error", result, "", 10.0, &[]) } else { self.idle() }
        }
        if report.is_some() {
            if !job.then.is_empty() {
                self.afterwards(&job.then, 0);
            } else if self.get(|s| s.orders == job.orders && !s.running) && self.eyes.front() == job.front {
                self.open_report(name.unwrap_or("")); // nobody has turned to something else meanwhile, so it cannot get in the way
            }
        }
    }
    /// Does it when nothing else is going on. hwnd: the window that "it" stands for, or 0.
    pub(crate) fn afterwards(&self, then: &str, hwnd: isize) {
        // with a question open, "send it" would count as the yes
        // what others say in the room holds up nothing: the price that was to be sold at is gone by then
        let late = self.now() + 600.0;
        self.unlocked(); // behind the lock nothing can be done, and nobody sees what is said there
        if !self.until(late, || self.now() < late && self.get(|s| !(s.at_work() || s.asking || s.talking && s.sure))) {
            return if self.closed() { } else { self.say(&format!("Still to do: {then}"), 20.0) };
        }
        let there = hit(dive_types::re!(r"(?i)\b(?:it|this|that|there|the (?:window|tab|app|program|page|game))\b"), then);
        // they are in another window by now, and nobody takes that from them
        let beside = hwnd != 0 && (there || !anywhere(then)) && (self.pc.is_window)(hwnd) && self.theirs.begin_in(hwnd);
        if beside {
            self.set(|s| s.view = None); // that was of their window
        } else if hwnd != 0 && there && (self.pc.is_window)(hwnd) && self.hands.focus(hwnd).is_err() {
            return self.say(&format!("Still to do: {then}"), 20.0); // Windows did not let it come to the front
        }
        self.submit(then);
    }
    /// Waits for the end of the lock, if the screen is locked.
    pub(crate) fn unlocked(&self) {
        while self.hands.locked() && !self.closed() { self.until(self.now() + LOOKS, || false); }
    }
    /// Nothing runs, nobody talks and no question is open.
    pub fn free(&self) -> bool {
        self.get(|s| !(s.at_work() || s.talking || s.asking))
    }
    /// Whether they are in the middle of something that fills the screen, such as a game, a film or a presentation, or have locked it.
    pub(crate) fn away(&self) -> bool {
        (self.pc.busy)() || self.hands.locked()
    }
    /// Shows something nobody waits for in front of the screen: now, or once they are back from what fills their screen.
    pub(crate) fn surface(&self, show: impl FnOnce(&Core) + Send + 'static) {
        if !self.away() {
            return show(self);
        }
        if self.get(|s| !s.running && s.phase_is(&["research"])) {
            self.idle();
        }
        self.go("surface", move |c| if c.back(&|| false) { show(c) });
    }
    /// Waits until nothing runs, nobody talks, no question is open and nothing fills the screen. False: it is over, or Dive ends.
    pub(crate) fn back(&self, over: &dyn Fn() -> bool) -> bool {
        while self.until(EVER, || over() || self.free()) && !over() {
            if !self.away() {
                return true;
            }
            self.until(self.now() + LOOKS, over);
        }
        false
    }
    pub fn open_report(&self, name: &str) {
        let path = self.reports.join(Path::new(name).file_name().unwrap_or_default());
        if path.extension().is_some_and(|e| e == "html") && path.exists() {
            let _ = self.hands.show_file(&path.to_string_lossy());
        }
    }
    pub fn clear_history(&self) {
        self.set(|s| s.history.clear());
        self.write_history();
        let _ = std::fs::remove_file(self.history_path.with_file_name("papers.json")); // the documents Dive wrote in are part of what happened
        self.send(json!({"type": "history", "tasks": []}));
    }

    pub fn answer(&self, yes: bool) {
        self.set(|s| if s.asking { s.answered = Some(yes) });
    }
    pub fn stop(&self) {
        if self.set(|s| {
            s.answered = Some(false);
            s.dropped = if s.running { s.talking } else { s.dropped }; // the rest of this sentence no longer counts
            s.running
        }) {
            self.agent.stop();
        }
        for l in self.get(|s| s.lanes.iter().filter(|l| l.busy).cloned().collect::<Vec<_>>()) {
            self.set(|s| if let Some(l) = s.lane(l.id) { l.next.clear() });
            l.mind.stop();
        }
    }
    /// Ends everything it started, and waits a moment for its threads. They wake at once, so that only takes longer while one of them waits for Windows or the network.
    pub fn close(&self) {
        self.account.cancel();
        self.stop_research();
        self.set(|s| s.closed = true);
        self.halt();
        *self.keys.lock() = None;
        let ears = self.ears.lock().take();
        if let Some(ears) = ears {
            ears.listen(false);
        }
        self.hands.stop();
        self.theirs.stop();
        for l in self.get(|s| s.lanes.clone()) {
            l.mind.stop();
            l.mind.close();
        }
        self.post.close();
        self.quiet.close();
        self.decider.get().close();
        self.agent.close();
        let end = self.now() + 2.0;
        loop {
            let seen = self.clock.rings();
            if self.threads() == 0 || self.now() >= end {
                return;
            }
            self.clock.wait(end, seen);
        }
    }

    // --- the keyboard and the clock -------------------------------------------
    /// They typed something themselves.
    pub fn types(&self) {
        self.theirs.touched();
        let now = self.now();
        if self.set(|s| {
            let chord = (0.0..CHORD).contains(&(now - s.down_at));
            s.chord |= chord;
            chord
        }) && let Some(ears) = self.ears() { ears.hold(false) }
        if self.get(State::at_work) {
            self.get(|s| s.lanes.clone()).iter().for_each(|l| l.mind.hands().touched());
        }
    }
    /// Escape ends what runs while Dive has the mouse and the keyboard. When it works beside them the key is mostly for their own things, so there it takes two, one after the other,
    /// and in what fills their screen, such as a game, it never means Dive.
    fn escape(&self) {
        let (now, alone) = (self.now(), self.theirs.aside() == 0);
        let own = self.hands.own_escape().max(self.theirs.own_escape());
        if now - own > 0.3 && self.set(|s| {
            let twice = now - std::mem::replace(&mut s.escaped, now) < 0.6;
            s.running && alone || s.at_work() && twice
        }) && (alone || !self.away()) {
            self.stop();
        }
    }
    /// A key went down or up somewhere. Only the talk key and Escape matter.
    pub fn key(&self, vk: u16, down: bool) {
        let talk = self.get(|s| KEY_CODES.iter().any(|k| k.1 == vk && k.0 == s.cfg("talk_key")));
        if talk {
            dive_desk::hands::not_theirs(); // to talk to Dive is not to be busy with something else
        }
        if (vk == ESCAPE && down) || talk {
            let now = self.now();
            self.set(|s| {
                if talk && !down { s.down_at = f64::INFINITY } else if talk && s.down_at == f64::INFINITY { (s.down_at, s.chord) = (now, false) }
                s.keys.push((vk, down));
            });
        }
    }
    fn talk_key(&self, down: bool) {
        let now = self.now();
        let Some(starts) = self.set(|s| {
            if s.held == down {
                return None; // a key that is held repeats
            }
            if down && s.chord { return None }
            s.held = down;
            if down {
                s.tapped = now;
            }
            if !down && s.asking && !s.chord && now - s.tapped < TAP {
                s.answered = Some(true); // held longer, they are saying their answer
            }
            Some(down && !s.asking)
        }) else { return };
        if let Some(ears) = self.ears() {
            if starts {
                self.set(|s| s.scout_on = true);
                self.show("listening", "", &self.get(|s| if s.running { s.command.clone() } else { String::new() }), 0.0, &[]);
            }
            ears.hold(down);
        }
    }
    /// Acts on keys, and on what was to happen at some moment. Between them it sleeps.
    fn watch(&self) {
        let (mut swept, mut woke, mut rests) = (0.0, self.now(), false);
        let (mut waits, mut alone, mut asked) = (missing(&self.get(|s| s.allowed.clone())), self.alone(), 0.0);
        loop {
            let seen = self.clock.rings();
            if self.closed() {
                return;
            }
            if self.get(State::wakeful) {
                woke = self.now();
            }
            if rests != (self.now() - woke >= RESTS) {
                rests = !rests;
                (self.pc.rest)(rests);
                self.agent.step_back(rests);
            }
            for (vk, down) in self.set(|s| std::mem::take(&mut s.keys)) {
                if vk != ESCAPE {
                    self.talk_key(down);
                } else {
                    self.escape();
                }
            }
            let (held, vk) = self.get(|s| (s.held, KEY_CODES.iter().find(|k| k.0 == s.cfg("talk_key")).map_or(0, |k| k.1)));
            let watched = held && self.keys.lock().is_some();
            if watched && !(self.pc.down)(vk) {
                self.talk_key(false);
            }
            let clicks = self.clicks();
            let now = self.now();
            if self.set(|s| {
                let due = s.releases.len();
                s.releases.retain(|at| *at > now);
                due != s.releases.len()
            }) {
                self.release();
            }
            if now - swept > SWEEP {
                swept = now;
                if self.get(|s| !s.at_work() && !s.talking) {
                    self.sweep_sides();
                }
                if self.get(|s| !s.running && !s.talking) && self.memory.due() {
                    self.go("memory", |c| if c.memory.settle() { c.send(c.settings_event()) });
                }
            }
            if (waits || alone) && now - asked >= PERMITS { (waits, alone, asked) = (waits && self.permits(), alone && self.looks_for_claude(), now) }
            self.over_ends();
            self.fades();
            if self.get(|s| s.teaching.as_ref().is_some_and(|t| now >= t.until)) {
                self.end_teaching();
            }
            if self.get(|s| s.carry.is_some() && now >= s.carry_until && !s.talking) {
                self.let_go();
            }
            if self.set(|s| {
                let over = s.idle_at.is_some_and(|at| now >= at) && !s.running;
                s.named &= !over;
                if over {
                    s.idle_at = None; // also when a question is in front and nothing new is shown
                }
                over
            }) {
                self.idle();
            }
            let next = self.get(|s| {
                [
                    s.idle_at.filter(|_| !s.running), s.carry.as_ref().filter(|_| !s.talking).map(|_| s.carry_until), s.teaching.as_ref().map(|t| t.until), s.releases.first().copied(), s.over.as_ref().map(|o| o.until), s.written.ends(), clicks.then_some(now + CLICKS), watched.then_some(now + HELD), (waits || alone).then_some(asked + PERMITS),
                ].into_iter().flatten().fold(swept + SWEEP + 0.001, f64::min)
            });
            self.clock.wait(next, seen);
        }
    }
    /// While something is not allowed yet: whether that has changed. True when there is still something to wait for.
    fn permits(&self) -> bool {
        let now = (self.pc.allowed)();
        let was = self.set(|s| std::mem::replace(&mut s.allowed, now.clone()));
        if was != now {
            if was["control"] == false && now["control"] == true { self.hears_keys() }
            self.send(self.settings_event());
        }
        missing(&now)
    }
    /// Whether nobody is there who could answer them. A cloud model is only chosen with a key.
    fn alone(&self) -> bool {
        let model = self.get(|s| s.cfg("model").to_string());
        !(self.pc.has_claude)() && (CLAUDES.contains(&model.as_str()) || model == "chatgpt" && !self.account.on())
    }
    /// While that is so: whether Claude Code has been installed meanwhile. True when there is still nobody.
    fn looks_for_claude(&self) -> bool {
        if self.alone() { return true }
        if self.get(|s| s.cfg("model") == "chatgpt") && !self.account.on() {
            self.change(Map::from_iter([("model".to_string(), json!("auto"))]));
        } else {
            self.send(self.settings_event());
        }
        false
    }
    /// The user clicked somewhere, themselves. If something is on show, the interface finds out whether that was beside it.
    fn clicks(&self) -> bool {
        if !self.get(|s| s.kept.is_some() || s.drawn) {
            self.set(|s| s.pressed = None);
            return false;
        }
        let ((down, since), at) = ((self.pc.button)(), self.hands.cursor());
        let was = self.set(|s| {
            let was = s.pressed;
            s.pressed = down.then_some(was.unwrap_or(at));
            was
        });
        if !down && (was.is_some() || since) {
            let from = was.unwrap_or(at);
            // not Dive's own clicks, and not a drag, such as selecting text or pulling a scroll bar
            let ours = self.theirs.aside() == 0; // while the task runs the mouse is Dive's, or theirs alone
            if self.get(|s| !(s.running && ours) && self.clock.now() - s.ended_at > 0.4) && (from.0 - at.0).abs() + (from.1 - at.1).abs() <= 8 {
                (self.on_cue)(Cue { k: "away".into(), x: from.0 as f64, y: from.1 as f64, ..Default::default() });
            }
        }
        true
    }
}

/// One large number or a result has the whole answer in it: the same number in a line below would say it twice.
fn says_it_all(card: &Value, text: &str) -> bool {
    let view = &card["view"];
    let digits = |s: &str| s.chars().filter(char::is_ascii_digit).collect::<String>();
    let named = |v: &Value| v.as_str().is_some_and(|s| !s.is_empty());
    let there = |v: &Value| match v { Value::Number(n) => n.as_f64().is_some_and(|n| digits(text).contains(&digits(&format!("{}", n.trunc())))), Value::String(s) => text.contains(s.as_str()), _ => false };
    if card["views"].is_array() || text.split_whitespace().count() > 14 { return false }
    match view["kind"].as_str() {
        Some("number") => there(&view["value"]) && (named(&view["note"]) || named(&card["title"])),
        Some("score") => view["sides"].as_array().is_some_and(|s| s.iter().all(|s| there(&s[1]))),
        _ => false,
    }
}
#[cfg(test)]
#[test]
fn a_number_is_not_said_twice() {
    let number = |note: &str| json!({"title": "", "view": {"kind": "number", "value": 48571.0, "unit": "$", "note": note}});
    assert!(says_it_all(&number("Bitcoin in US dollars"), "Bitcoin is about $48,571 right now."));
    assert!(!says_it_all(&number(""), "Bitcoin is about $48,571 right now."), "nothing else says what it is");
    assert!(!says_it_all(&number("Bitcoin"), "It has lost a tenth since Monday."));
    assert!(says_it_all(&json!({"view": {"kind": "score", "sides": [["Porto", 3.0], ["Nacional", 1.0]]}}), "Porto won 3-1."));
}
