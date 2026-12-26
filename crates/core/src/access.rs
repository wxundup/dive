//! Working the PC by voice alone, carried out: numbers, the grid, the mouse, keys, windows, and the modes for dictation and spelling. What the words
//! mean is in dive_words::access. Nothing here asks a model.
//!
//! The callbacks of the ears come in first (`access_partial` and so on) and say whether the words belong here. What is to be done waits in a line and is
//! done on a thread of its own, so listening never waits for a click. "Stop" does not wait in that line. Whatever goes on by itself, such as a pointer
//! that moves until "stop" and a key that is held, is kept going by a second thread, which ends when there is nothing to keep.
use std::collections::VecDeque;

use dive_glass::cues::Cue;
use dive_glass::numbers::{ninth, order, place};
use dive_types::{Element, Fault, Result, Value, View, failed, json};
use dive_words::access::{Around, At, By, Do, Edit, Frame, Part, Reading, Way, Where, at_once, begins, completed, quiet, titled, understand};
use dive_words::halts::Pick;
use dive_words::intent::{STOP, hailed, silence_needed};
use dive_words::plain::plain;
use dive_words::wake::like;

use crate::core::{AFTER_TASK, Core, State, dive_title, hit};
use crate::hear::CARRY;
use crate::pc::Input;
use crate::typing::{Text, writes};

/// Left, top, right, bottom, and a point, in screen pixels.
type Spot4 = (f64, f64, f64, f64);
type Spot = (f64, f64);

/// seconds a key or a mouse button stays down when nobody says anything more
pub const HOLDS: f64 = 30.0;
/// seconds something moves by itself at most
const GOES: f64 = 90.0;
/// seconds of quiet that end a part of a dictation
const SPOKEN: f64 = 0.55;
/// and between letters, because several of them together are heard much better than one
const LETTERS: f64 = 0.9;
/// seconds in which "a bit more" still means the last move
const MOVED: f64 = 20.0;
/// how often it is looked whether another window came to the front while numbers are on show
const LOOKS: f64 = 0.4;
/// the smallest part of the grid, in pixels
const SMALLEST: f64 = 9.0;
/// after so many seconds without a new word the next one begins a new sentence
const STILL: f64 = 3.0;
/// How patient Dive is with pauses.
pub const PATIENCE: [&str; 3] = ["quick", "normal", "more"];

/// The first words of commands that only this part knows.
static BEGINS: std::sync::LazyLock<dive_types::Re> = std::sync::LazyLock::new(|| dive_types::Re::new(r"(?i)^\W*(?:please )?(?:drag|click|(?:left|right|middle|double|triple)[ -]click|hover|hold|release|let go|press|spell|mark|snap)\b").expect("pattern"));

/// What came of an action.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Said {
    Done,
    /// something to read, and nothing is left to do
    Tells(String),
    /// the same with a card that stays for a while
    Shows(&'static str, Value),
    /// waits for an answer: what is asked, and a hint
    Asks(String, String),
}

/// The answer to "what can I say", in the order in which they are needed.
const HELP: [(&str, &str); 12] = [
    ("Click", "click save\nshow numbers, then 12"),
    ("Place", "show grid, then 1 to 9, then click"),
    ("Drag", "drag 3 to 9\ndrag invoice to archive"),
    ("Scroll", "scroll down\nkeep scrolling down, then stop"),
    ("Keys", "press enter\npress control s"),
    ("Write", "start dictation, then stop dictation"),
    ("Correct", "scratch that\nreplace cat with dog"),
    ("Apps", "switch to mail\nclose the window"),
    ("Sound", "volume 40\npause the music"),
    ("Answer", "make it bigger\nget rid of it"),
    ("Repeat", "again\nundo that"),
    ("Me", "open your settings\ngo to sleep, then wake up"),
];

#[derive(Clone, Debug)]
enum Job {
    Acts(Vec<Do>),
    Words { said: String, pauses: Vec<usize>, other: String },
    /// what is left of a command that they completed after it was begun: where the mouse was before, and all they meant
    Rest { left: Vec<Do>, from: (i32, i32), whole: Vec<Do> },
    /// the numbers do not fit what is in front any more
    Renew,
}
#[derive(Clone, Copy, Debug)]
struct Going {
    scroll: bool,
    way: Way,
    at: Spot,
    /// pixels or turns of the wheel in a second
    speed: f64,
    next: f64,
    last: f64,
    until: f64,
}

#[derive(Default)]
pub(crate) struct Here {
    pub asleep: bool,
    pub dictating: bool,
    /// letter by letter. true: only until they say something else
    pub spelling: Option<bool>,
    pub spelled: bool,
    /// after "spell it: k o" more letters may come until then, without the mode being on
    pub letters_until: Option<f64>,
    /// what the numbers on show stand for, and what found no room
    tags: Vec<(u32, Element)>,
    rest: Vec<Element>,
    on: Option<Where>,
    /// what was in front when they were given out
    front: (isize, String),
    /// several things had the name they said, and this waits for the number of one
    waiting: Option<Do>,
    /// other ways to write the words they want corrected
    pub choices: Vec<String>,
    /// the whole screen, and each part they went into. Empty: no grid
    grid: Vec<Spot4>,
    mark: Option<Spot>,
    going: Option<Going>,
    /// something longer is being done that "stop" ends
    busy: bool,
    button: Option<&'static str>,
    keys: Vec<String>,
    until: f64,
    moved: Option<(Do, f64)>,
    last: Vec<Do>,
    /// until then the name is not needed
    open_until: f64,
    /// the beginning of a command, and how long it waits for the rest
    carry: Option<(String, f64)>,
    /// a command that was done and can still go on, where the mouse was before it, and how long it can
    tail: Option<(String, Vec<Do>, (i32, i32), f64)>,
    /// words that were typed and may turn out to be the beginning of a command: "insert after", and a long pause
    written: Option<(String, f64)>,
    /// where the mouse was after the last thing done here
    pointer: Option<(i32, i32)>,
    /// done before the sentence was over, and what was on show then
    early: Option<(Vec<Do>, Around)>,
    pauses: Vec<usize>,
    windows: (f64, Vec<String>),
    line: VecDeque<Job>,
    working: bool,
    keeping: bool,
    stops: u64,
    /// when something was done here last
    done_at: f64,
    off: bool,
    expecting: bool,
    /// the streamed words before the careful models hear them again
    streamed: String,
    /// when the first and the last words of the sentence came that is being said
    began: Option<(f64, f64)>,
    pub text: Text,
}
impl Here {
    fn shown(&self) -> bool {
        !self.tags.is_empty() || !self.grid.is_empty() || !self.choices.is_empty()
    }
    fn goes(&self) -> bool {
        self.going.is_some() || self.busy
    }
    fn holds(&self) -> bool {
        self.button.is_some() || !self.keys.is_empty()
    }
    fn mode(&self) -> bool {
        self.dictating || self.spelling.is_some()
    }
}
/// A sentence that belongs here.
struct Heard {
    /// without Dive's name, after the beginning it completes
    rest: String,
    r: Reading,
    a: Around,
    mode: bool,
    /// it completes what was done a moment ago: what is left to do, and where the mouse was before
    left: Option<(Vec<Do>, (i32, i32))>,
}

/// One or two words are easily misheard. What the other model heard may be the command, and "eight" becomes "okay" for one of them and "hey" for the
/// other, while both agree when somebody says "okay".
fn second(text: &str, other: &str, a: &Around) -> Option<Vec<Do>> {
    if text.split_whitespace().count() > 3 {
        return None;
    }
    let like_eight = |s: &str| ["okay", "yeah", "hey", "a", "ay", "eh", "aye", "yay", "ate", "eighth", "day"].contains(&plain(s).as_str());
    if (a.numbers > 7 || a.grid) && like_eight(text) && like_eight(other) && plain(text) != plain(other) {
        return Some(vec![Do::Pick(8)]);
    }
    let r = understand(other, a);
    (!r.acts.is_empty() && !r.acts.iter().any(has_name)).then_some(r.acts)
}
/// Only what is on show or goes on, so it needs no name.
fn belongs(d: &Do, a: &Around) -> bool {
    let shown = a.numbers > 0 || a.grid;
    let number = |at: &At| matches!(at, At::Number(_)) || a.grid && *at == At::Here;
    match d {
        Do::Pick(_) | Do::Hide | Do::Open(_) => shown,
        Do::More => a.numbers > 0,
        Do::Click { at, .. } | Do::Hover(at) | Do::Mark(at) | Do::Set(at, _) | Do::Scroll { at, .. } | Do::ScrollTo(_, at) => shown && number(at),
        Do::Hold(_, at) | Do::Scrolling { at, .. } => shown && matches!(at, At::Number(_)),
        Do::Drag { from, to } => shown && (number(from) || *from == At::Here) && number(to),
        Do::DragHere | Do::Back => a.grid,
        Do::Stop => a.going || a.held,
        Do::Faster | Do::Slower | Do::KeepGoing => a.going,
        Do::LetGo(_) | Do::LetGoKeys(_) => a.held,
        _ => false,
    }
}
fn has_name(d: &Do) -> bool {
    let named = |a: &At| matches!(a, At::Named(_));
    match d {
        Do::Click { at, .. } | Do::Hover(at) => named(at),
        Do::Drag { from, to } => named(from) || named(to),
        _ => false,
    }
}
/// The name they said becomes the number they chose.
fn chosen(d: Do, name: &str, n: u32) -> Do {
    let put = |a: At| if a == At::Named(name.into()) { At::Number(n) } else { a };
    match d {
        Do::Click { at, button, times, with } => Do::Click { at: put(at), button, times, with },
        Do::Hover(at) => Do::Hover(put(at)),
        Do::Drag { from, to } => {
            let first = from == At::Named(name.into());
            Do::Drag { from: put(from), to: if first { to } else { put(to) } }
        }
        d => d,
    }
}
fn wide(a: &Element) -> Spot4 {
    (f64::from(a.l), f64::from(a.t), f64::from(a.r), f64::from(a.b))
}
fn middle(a: Spot4) -> Spot {
    ((a.0 + a.2) / 2.0, (a.1 + a.3) / 2.0)
}
fn within(a: Spot4, p: Spot) -> bool {
    a.0 <= p.0 && p.0 < a.2 && a.1 <= p.1 && p.1 < a.3
}
fn area(a: dive_types::Area) -> Spot4 {
    (f64::from(a.0), f64::from(a.1), f64::from(a.2), f64::from(a.3))
}
/// Two entries for one thing: a link around its picture, a list row around its only cell.
fn same_thing(a: &Element, b: &Element) -> bool {
    let share = f64::from((a.r.min(b.r) - a.l.max(b.l)).max(0)) * f64::from((a.b.min(b.b) - a.t.max(b.t)).max(0));
    let size = |e: &Element| f64::from(e.r - e.l) * f64::from(e.b - e.t);
    let (a_size, b_size) = (size(a), size(b));
    share > 0.85 * a_size.max(b_size) || share > 0.95 * a_size.min(b_size) && !a.name.is_empty() && plain(&a.name) == plain(&b.name)
}
/// What can be used, once each.
fn usable(all: &[Element], screen: Spot4) -> Vec<Element> {
    let mut out: Vec<Element> = vec![];
    for e in all.iter().filter(|e| e.role != "text" && e.role != "document" && within(screen, middle(wide(e)))) {
        if !out.iter().any(|o| same_thing(o, e)) {
            out.push(e.clone());
        }
    }
    out
}
/// The things with this name: exactly it, or else beginning with it, or having its words, or sounding like it.
fn named<'a>(all: &'a [Element], said: &str) -> Vec<&'a Element> {
    let said = plain(said);
    let names: Vec<(String, &Element)> = all.iter().filter(|e| e.role != "document").map(|e| (plain(&e.name), e)).filter(|n| !n.0.is_empty()).collect();
    let tight = said.replace(' ', "");
    let ways: [&dyn Fn(&str) -> bool; 4] = [&|n| n == said || n.replace(' ', "") == tight, &|n| n.starts_with(&format!("{said} ")), &|n| format!(" {n} ").contains(&format!(" {said} ")), &|n| tight.len() > 3 && like(n, &said) >= 0.8];
    // words that are only there to be read come last: a label can stand beside its field
    for texts in [false, true] {
        for way in ways {
            let mut out: Vec<&Element> = vec![];
            for (_, e) in names.iter().filter(|(n, e)| (e.role == "text") == texts && way(n)) {
                if !out.iter().any(|o| same_thing(o, e)) {
                    out.push(e);
                }
            }
            if !out.is_empty() {
                return out;
            }
        }
    }
    vec![]
}
fn direction(way: Way) -> String {
    let (down, across) = (match way.1 { 1 => "down", -1 => "up", _ => "" }, match way.0 { 1 => "right", -1 => "left", _ => "" });
    format!("{down} {across}").trim().into()
}
/// What is shown for a moment after an action, so that they see what was understood.
fn told(d: &Do) -> String {
    let keys = |k: &str| k.split('+').map(dive_title).collect::<Vec<_>>().join(" + ");
    match d {
        Do::Click { button, times, .. } => match (*button, times) { ("right", _) => "Right click".into(), ("middle", _) => "Middle click".into(), (_, 1) => "Click".into(), (_, 2) => "Double click".into(), (_, 3) => "Triple click".into(), (_, n) => format!("Click, {n} times") },
        Do::Pick(_) => "Click".into(),
        Do::Open(_) => "Open".into(),
        Do::Drag { .. } | Do::DragHere => "Drag".into(),
        Do::Scroll { way, .. } | Do::Scrolling { way, .. } => format!("Scroll {}", direction(*way)),
        Do::ScrollTo(way, _) => format!("Scroll all the way {}", direction(*way)),
        Do::Move(way, _) | Do::Moving(way) => format!("Move {}", direction(*way)),
        Do::Press(k, 1) => format!("Press {}", keys(k)),
        Do::Press(k, n) => format!("Press {}, {n} times", keys(k)),
        Do::Window(f, _) => match f { Frame::Minimise => "Minimise", Frame::Maximise => "Maximise", Frame::Restore => "Restore", Frame::Close => "Close" }.into(),
        Do::Snap(way) => format!("Snap {}", direction(*way)),
        Do::Volume(n) => format!("Volume {n}"),
        Do::Again(_) => "Again".into(),
        Do::Undo(_) => "Undo".into(),
        Do::Stop => "Stopped".into(),
        Do::LetGo(_) | Do::LetGoKeys(_) => "Let go".into(),
        _ => "Done".into(),
    }
}
/// Longer waits for people who need more time, shorter ones for those who do not. words: they dictate.
pub fn patient(patience: &str, wait: f64, words: bool) -> f64 {
    match patience {
        "quick" => wait * 0.8,
        "more" if words => (wait * 2.5).max(1.4),
        // nothing can follow, so there is nothing to wait for
        "more" if wait <= 0.0 => 0.0,
        "more" if wait <= 0.4 => 0.9,
        "more" => wait * 2.5,
        _ => wait,
    }
}

impl Core {
    pub(crate) fn here<T>(&self, f: impl FnOnce(&mut Here) -> T) -> T {
        f(&mut self.access.lock())
    }
    fn hands_free(&self) -> bool {
        self.get(|s| s.on("hands_free"))
    }
    fn patience(&self) -> String {
        self.get(|s| s.cfg("patience").into())
    }
    pub fn asleep(&self) -> bool {
        self.here(|h| h.asleep)
    }
    /// "Dictation" or "Spelling", for tests.
    pub fn mode(&self) -> Option<String> {
        self.mode_line().map(|m| m.0)
    }
    /// What the numbers on show stand for, for tests.
    pub fn numbers(&self) -> Vec<(u32, String)> {
        self.here(|h| h.tags.iter().map(|t| (t.0, t.1.name.clone())).collect())
    }
    /// For tests: every sentence goes the way it went before there were these commands.
    pub fn without_access(&self) {
        self.here(|h| h.off = true);
    }
    /// The part of the screen the grid is on, for tests.
    pub fn grid(&self) -> Option<(f64, f64, f64, f64)> {
        self.here(|h| h.grid.last().copied())
    }
    /// What Dive takes to stand in the field, for tests: the text, and how many bytes are before the cursor.
    pub fn typed(&self) -> (String, usize) {
        self.here(|h| (h.text.all.clone(), h.text.at))
    }

    // --- what the interface shows meanwhile -------------------------------------------------------------------------------------------
    /// What stands on the screen as long as a mode is on, or None.
    pub(crate) fn mode_line(&self) -> Option<(String, String)> {
        self.here(|h| if h.asleep {
            None
        } else if let Some(once) = h.spelling.filter(|_| h.letters_until.is_none()) {
            Some(("Spelling".into(), if once { "Say the letters" } else { "Say the letters, or “stop spelling”" }.into()))
        } else if h.dictating {
            Some(("Dictation".into(), "Say “stop dictation” to end".into()))
        } else {
            None
        })
    }
    /// Whether a one-word answer may come at any time. The streaming model misses some of those, so the careful ones have to listen more closely.
    pub(crate) fn expecting(&self) -> bool {
        let free = self.hands_free();
        self.here(|h| {
            h.expecting = free || h.mode() || h.shown() || h.goes() || h.holds();
            h.expecting
        })
    }
    pub(crate) fn expects(&self) {
        let (was, asking) = (self.here(|h| h.expecting), self.get(|s| s.asking));
        let now = self.expecting();
        if was != now && !asking && let Some(ears) = self.ears() {
            ears.set_expecting(now);
        }
    }

    // --- what was heard ---------------------------------------------------------------------------------------------------------------
    fn around_now(&self) -> Around {
        let now = self.now();
        let view = self.get(|s| s.view.clone()).filter(|v| now - v.at < 5.0);
        if self.here(|h| now - h.windows.0 > 1.0) {
            let titles = self.hands.windows().iter().map(|w| plain(&w.1)).filter(|t| !t.is_empty()).collect();
            self.here(|h| h.windows = (now, titles));
        }
        let names = view.iter().flat_map(|v| &v.elements).filter(|e| e.role != "document").map(|e| plain(&e.name)).filter(|n| !n.is_empty()).collect();
        let mouse = self.hands.cursor();
        self.here(|h| Around {
            pointing: h.pointer.is_some_and(|p| p != mouse) || h.moved.as_ref().is_some_and(|m| now - m.1 < MOVED && matches!(m.0, Do::Move(..) | Do::Moving(_))),
            numbers: if h.choices.is_empty() { h.tags.last().map_or(0, |t| t.0) } else { h.choices.len() as u32 },
            grid: !h.grid.is_empty(), going: h.goes(), held: h.holds(), moved: h.moved.as_ref().is_some_and(|m| now - m.1 < MOVED), dictating: h.dictating, spelling: h.spelling.is_some(), asleep: h.asleep, typed: h.text.all.clone(), names, windows: h.windows.1.clone(),
        })
    }
    /// Whether these words call Dive. Not for certain when it may have been "Hey Diane": nothing closes at once on that.
    fn called(&self, text: &str) -> (u8, String) {
        let (named, rest) = hailed(text);
        (if self.doubtful() { named.min(1) } else { named }, rest)
    }
    /// Deaf to this.
    fn deaf(&self, text: &str, forced: bool) -> bool {
        !forced && self.asleep() && self.called(text).0 < 2
    }
    /// The sentence, if it belongs here. None: it goes the way of any other. so_far: they are still talking.
    fn hears(&self, text: &str, forced: bool, so_far: bool) -> Option<Heard> {
        // who began in time may speak as slowly as they like
        let now = self.now();
        let (now, hands_free) = (self.here(|h| h.began.filter(|b| now - b.1 < STILL).map_or(now, |b| b.0)), self.hands_free());
        if self.here(|h| h.letters_until.is_some_and(|t| now > t || !so_far && dive_words::dictate::letters(text).is_none())) {
            self.here(|h| (h.spelling, h.spelled, h.letters_until) = (None, false, None));
        }
        let free = forced || hands_free;
        let (mode, shown, open, carry) = self.here(|h| (h.mode(), h.shown() || h.goes() || h.holds(), now < h.open_until, h.carry.clone().filter(|c| now < c.1)));
        let (running, (asking, begun)) = (self.occupied(), self.get(|s| (s.asking, s.upto > 0)));
        if asking || begun || self.here(|h| h.asleep || h.off) {
            return None;
        }
        let (named, called) = self.called(text);
        let invited = free || mode || open || named == 2;
        if !invited && !shown && carry.is_none() {
            return None;
        }
        let a = self.around_now();
        // a question mark tells "save?" from "save"
        let mut rest = if named == 0 { text.trim().to_string() } else { called };
        let mut r = understand(&rest, &a);
        if let Some((before, _)) = carry {
            let whole = format!("{} {rest}", before.trim_end_matches(['.', ',', ' ', '…']));
            let joined = understand(&whole, &a);
            if !joined.acts.is_empty() || joined.more {
                (rest, r) = (whole, joined);
            }
        }
        let ours = r.acts.iter().all(|d| belongs(d, &a));
        if running && !r.acts.iter().all(|d| matches!(d, Do::Stop | Do::Hide | Do::Sleep | Do::HandsFree(_) | Do::Menu(_))) || running && r.acts.is_empty() {
            return None; // the agent has the mouse now
        }
        if (r.acts == [Do::Stop] || r.acts.is_empty() && !mode && STOP.is_match(&rest)) && self.get(State::at_work) && !self.here(|h| h.goes() || h.holds()) {
            return None; // it is the task that has to stop
        }
        // a recorder that Dive runs for them, or the microphone of the call they are in
        if r.acts == [Do::Sleep] && (matches!(self.to_end(&rest), Some((_, Pick::App(_)))) || hit(dive_types::re!(r"(?i)\bmi(?:c|crophone)\b"), &rest) && self.calls()) {
            return None;
        }
        // "double click", and now "seven"
        if let Some((before, done, from, _)) = self.here(|h| h.tail.clone().filter(|t| now < t.3))
            && let Some((whole, left)) = completed(&before, &done, &rest, &a)
            // "save" alone would be ctrl+s, but after "click" it is the button
            && match &whole.acts[..] {
                [Do::Click { at: At::Number(_), .. }] => true,
                // "scroll down", and then "in twelve", heard as "and twelve"
                [Do::Scroll { at: At::Number(_), .. } | Do::Scrolling { at: At::Number(_), .. }] if matches!(r.acts[..], [Do::Pick(_)]) => true,
                [Do::Click { at: At::Named(n), .. }] => a.names.contains(&plain(n)) || a.names.is_empty() && r.acts.is_empty() && !r.more,
                _ => r.acts.is_empty(),
            }
        {
            return Some(Heard { rest: format!("{before} {rest}"), r: whole, a, mode, left: Some((left, from)) });
        }
        if !mode && (self.meant_for_the_agent(&r.acts) || self.about_writing(&rest).is_some()) {
            return None; // "make it bigger" right after Dive wrote something is no word for the window
        }
        if !invited && !(ours && (!r.acts.is_empty() || r.more)) {
            return None;
        }
        if mode {
            // called by name, and no command here: a sentence for Dive
            return (named < 2 || !r.acts.is_empty()).then_some(Heard { rest, r, a, mode, left: None });
        }
        if r.acts.is_empty() && !r.more || so_far && !hands_free && !(ours && !r.acts.is_empty()) {
            return None;
        }
        // without hands-free mode, what the agent does at once stays with it, with all that belongs to it such as the history, and so does what may
        // still become anything
        if !hands_free && !(ours && !r.acts.is_empty()) && if r.acts.is_empty() { !BEGINS.is_match(&rest).unwrap_or(false) } else { self.agents(&rest) } {
            return None;
        }
        Some(Heard { rest, r, a, mode, left: None })
    }
    /// Only this part knows how to do these words, so the agent must not begin with them while the sentence goes on.
    pub(crate) fn ours(&self, part: &str) -> bool {
        let all = |d: &Do| !matches!(d, Do::Click { .. } | Do::Move(..) | Do::Scroll { .. } | Do::ScrollTo(..) | Do::Press(..) | Do::Switch(_) | Do::NextWindow(_) | Do::Window(..) | Do::Snap(_) | Do::Volume(_) | Do::Again(_) | Do::Undo(_) | Do::Type(_) | Do::Edit(_));
        !self.occupied() && understand(part, &self.around_now()).acts.iter().any(all)
    }
    /// "Again" and "undo that" mean what was done last, and that was done by the agent.
    fn meant_for_the_agent(&self, acts: &[Do]) -> bool {
        let ended = self.get(|s| s.ended_at);
        matches!(acts, [Do::Again(_) | Do::Undo(_) | Do::Edit(Edit::Scratch(Part::That))]) && self.here(|h| ended > h.done_at)
    }
    /// The agent can do this without a model.
    fn agents(&self, rest: &str) -> bool {
        let now = self.now();
        let view = self.get(|s| s.view.clone().filter(|_| now - s.view_at < 1.0));
        self.agent.fast_actions(rest, view.as_deref()).is_some_and(|a| !a.is_empty())
    }

    /// These take a callback of the ears when the words belong here, and say so.
    pub(crate) fn access_partial(&self, text: &str, forced: bool) -> bool {
        let now = self.now();
        self.here(|h| h.began = Some((h.began.filter(|b| now - b.1 < STILL).map_or(now, |b| b.0), now)));
        if self.deaf(text, forced) {
            return true;
        }
        let Some(h) = self.hears(text, forced, true) else { return false };
        if self.here(|x| x.early.is_some()) {
            return true;
        }
        if !h.r.acts.is_empty() && at_once(&h.rest, &h.a) {
            let acts = h.r.acts;
            self.here(|x| x.early = Some((acts.clone(), h.a)));
            self.orders(acts);
            return true;
        }
        if h.r.acts.iter().any(has_name) || h.r.more && !h.mode {
            self.set(|s| s.scout_on = true); // names are looked up on the screen
        }
        let hint = self.mode_line().map_or(String::new(), |m| m.0);
        let rest = if h.rest.chars().count() > 150 { format!("… {}", crate::hear::after_space(dive_types::py::tail(&h.rest, 150))) } else { h.rest };
        self.show("listening", &rest, &hint, 0.0, &[("raw", json!(text))]);
        true
    }
    /// Whether the names on the screen help to hear this. For a short word such as "thirty two" they are so strong that it becomes "Zoom in", and
    /// what is dictated is seldom what stands on a button.
    pub(crate) fn wants_names(&self) -> bool {
        let (mode, shown, said) = self.here(|h| (h.mode(), !h.tags.is_empty() || !h.grid.is_empty(), h.streamed.clone()));
        if mode || !shown && !self.hands_free() {
            return !mode;
        }
        if said.trim().is_empty() {
            return false; // it may be no voice at all, and then a hint alone becomes a word
        }
        let r = understand(&hailed(&said).1, &self.around_now());
        let named = |d: &Do| has_name(d) || matches!(d, Do::Switch(_) | Do::Window(_, Some(_)));
        if r.acts.is_empty() { !shown || r.more || said.split_whitespace().count() > 2 } else { r.acts.iter().any(named) }
    }
    pub(crate) fn access_early(&self, text: &str, forced: bool) -> bool {
        self.here(|h| h.streamed = text.into());
        self.deaf(text, forced) || self.hears(text, forced, false).is_some()
    }
    pub(crate) fn access_worth(&self, text: &str, forced: bool) -> bool {
        self.here(|h| h.mode() || h.shown() || h.goes() || h.asleep) || self.hands_free() || self.hears(text, forced, false).is_some()
    }
    /// Seconds of quiet that end the sentence, see Core::paused.
    pub fn on_pause(&self, text: &str, forced: bool) -> Option<f64> {
        if forced && self.get(|s| s.chord) { return None }
        let patience = self.patience();
        if self.get(|s| s.teaching.is_none()) {
            if self.deaf(text, forced) {
                return Some(patient(&patience, 0.4, false));
            }
            if let Some(h) = self.hears(text, forced, false) {
                let words = text.split_whitespace().count();
                let early = self.here(|x| {
                    x.pauses.push(words);
                    x.early.is_some()
                });
                let wait = if early { 0.0 } else { quiet(&h.r, &h.a).unwrap_or(if h.a.spelling { LETTERS } else { SPOKEN }) };
                return Some(patient(&patience, wait, h.mode && h.r.acts.is_empty()));
            }
        }
        let wait = self.paused(text, forced);
        if patience == "normal" {
            return wait;
        }
        // what the ears would take by themselves
        Some(patient(&patience, wait.unwrap_or_else(|| silence_needed(text, self.ears().map(|e| e.done()))), false))
    }
    pub(crate) fn access_heard(&self, text: &str, forced: bool) -> bool {
        let ours = self.takes(text, forced);
        self.here(|h| h.began = None);
        ours
    }
    fn takes(&self, text: &str, forced: bool) -> bool {
        let (early, pauses, asleep, streamed) = self.here(|h| (h.early.take(), std::mem::take(&mut h.pauses), h.asleep, std::mem::take(&mut h.streamed)));
        if asleep {
            let (named, rest) = self.called(text);
            let woken = understand(if named > 0 { &rest } else { text }, &Around { asleep: true, ..Default::default() }).acts == [Do::Wake];
            if !forced && named < 2 && !woken {
                self.set(State::begin_anew);
                self.agent.speaking(false);
                return true;
            }
            self.wake_up();
            if woken || rest.trim().is_empty() && !forced {
                self.over();
                return true;
            }
        }
        if let Some((done, a)) = early {
            let (named, rest) = hailed(text);
            let mut acts = understand(if named > 0 { &rest } else { text }, &a).acts;
            if acts.len() > done.len() && acts.starts_with(&done) {
                self.orders(acts.split_off(done.len()));
            }
            self.over();
            return true;
        }
        let other = || self.ears().map(|e| e.other()).unwrap_or_default();
        let Some(mut h) = self.hears(text, forced, false) else { return self.streamed_better(text, &streamed, forced) || self.other_way(text, &other()) };
        // the careful models write such a word for a breath or a chair, and the streaming one nothing
        let nothing = || h.r.acts.is_empty() && ["yeah", "okay", "oh", "so", "you"].contains(&plain(text).as_str()) && plain(&streamed).is_empty();
        if text.trim().is_empty() || h.mode && (dive_words::dictate::sounds(text) || nothing()) {
            if h.mode {
                self.over();
                self.idle();
            }
            return h.mode;
        }
        if h.r.acts.iter().any(has_name) && plain(&streamed).is_empty() && plain(&other()).is_empty() {
            self.over(); // one model of three heard it, so it was a noise
            self.idle();
            return true;
        }
        if h.r.acts.is_empty() && !h.r.more && !h.mode && let Some(acts) = second(text, &other(), &h.a) {
            h.r.acts = acts;
        }
        let (now, patience) = (self.now(), self.patience());
        if h.r.acts.is_empty() && let Some((before, _)) = self.here(|x| x.written.take().filter(|w| now < w.1)) {
            let whole = understand(&format!("{} {}", before.trim_end_matches(['.', ',', ' ', '…']), h.rest), &h.a).acts;
            if let [Do::Edit(_)] = whole[..] {
                h.r.acts = [vec![Do::Edit(Edit::Scratch(Part::That))], whole].concat();
            }
        }
        if let Some((left, from)) = h.left {
            self.over();
            self.queue(Job::Rest { left, from, whole: h.r.acts });
        } else if !h.r.acts.is_empty() {
            self.over();
            if h.r.more && h.r.acts.len() == 1 {
                let (until, mouse) = (now + patient(&patience, CARRY, false), self.hands.cursor());
                self.here(|x| x.tail = Some((h.rest, h.r.acts.clone(), mouse, until)));
            }
            self.orders(h.r.acts);
        } else if h.mode {
            self.over();
            if h.a.dictating && h.rest.split_whitespace().count() <= 5 {
                self.here(|x| x.written = Some((h.rest.clone(), now + patient(&patience, 2.0 * CARRY, false))));
            }
            self.queue(Job::Words { said: h.rest, pauses, other: hailed(&other()).1 });
        } else {
            self.waits_for_more(h.rest);
        }
        true
    }
    /// "Drag 3", and the rest is still to come.
    fn waits_for_more(&self, said: String) {
        let wait = patient(&self.patience(), CARRY, false);
        self.over();
        self.show("listening", &format!("{} …", said.trim_end_matches(['.', ',', ' '])), "", wait, &[]);
        let until = self.now() + wait;
        self.here(|x| x.carry = Some((said, until)));
    }
    /// The careful models can miss the name or a word that the streaming one got: "He died of stark dictation" for "Hey Dive, start dictation".
    fn streamed_better(&self, text: &str, streamed: &str, forced: bool) -> bool {
        let count = |s: &str| s.split_whitespace().count();
        let close = (1..=7).contains(&count(streamed)) && count(text).abs_diff(count(streamed)) < 2 && like(&plain(text), &plain(streamed)) > 0.8;
        if !close || hailed(text).0 > 0 || hailed(streamed).0 < 2 && !self.hands_free() {
            return false;
        }
        let Some(h) = self.hears(streamed, forced, false).filter(|h| !h.r.acts.is_empty() && !h.mode) else { return false };
        self.over();
        self.orders(h.r.acts);
        true
    }
    /// In hands-free mode what the agent understands by itself needs no name either: "open Spotify".
    fn other_way(&self, text: &str, other: &str) -> bool {
        if self.occupied() || self.get(|s| s.asking) || self.here(|h| h.asleep || h.off) {
            return false;
        }
        let a = self.around_now();
        if let Some(acts) = second(text, other, &a).filter(|acts| self.hands_free() || acts.iter().all(|d| belongs(d, &a))) {
            self.over();
            self.orders(acts);
            return true;
        }
        if !self.hands_free() || hailed(text).0 > 0 {
            return false;
        }
        if !self.agents(text) && !self.meant_for_the_agent(&understand(text, &a).acts) {
            // "fold", and then "shift"
            return begins(text, &a).map(|meant| self.waits_for_more(meant)).is_some();
        }
        self.over();
        self.agent.set_named(true);
        self.agent.set_by_name(true);
        self.agent.set_mended("");
        self.agent.set_again(other);
        self.submit_as(text, false, true, true);
        true
    }
    /// The sentence was dealt with here.
    fn over(&self) {
        let now = self.now();
        self.set(|s| {
            s.begin_anew();
            s.scout_on = false;
        });
        self.agent.speaking(false); // the first words may have sounded like some for a task, and that waits for the end of them
        self.here(|h| (h.carry, h.tail, h.open_until) = (None, None, now + AFTER_TASK));
    }

    // --- one thing after the other ------------------------------------------------------------------------------------------------------
    fn orders(&self, mut acts: Vec<Do>) {
        if acts.first() == Some(&Do::Stop) {
            self.halt();
            self.note("stopped", "Stopped", "", 1.2, &[]);
            acts.remove(0);
        }
        if !acts.is_empty() {
            self.queue(Job::Acts(acts));
        }
    }
    fn queue(&self, job: Job) {
        if self.here(|h| {
            h.line.push_back(job);
            !std::mem::replace(&mut h.working, true)
        }) {
            self.go("access", |c| c.works());
        }
    }
    fn works(&self) {
        while let Some(job) = self.here(|h| {
            let job = h.line.pop_front();
            h.working = job.is_some();
            job
        }) {
            if self.closed() {
                self.here(|h| (h.working, h.line) = (false, VecDeque::new()));
                return;
            }
            if !self.occupied() {
                self.hands.begin();
            }
            let wrong = match job {
                Job::Acts(acts) => self.carry_out(acts),
                Job::Words { said, pauses, other } => {
                    let done = self.words_said(&said, &pauses, &other);
                    if done.is_ok() {
                        self.idle();
                    }
                    done
                }
                Job::Rest { left, from, whole } => {
                    let back = if matches!(left[..], [Do::Move(..)]) { self.hands.glide(f64::from(from.0), f64::from(from.1)) } else { Ok(()) };
                    let done = back.and_then(|()| self.carry_out(left));
                    if matches!(whole[..], [Do::Press(..)]) {
                        self.here(|h| h.last = whole); // "again" means all three times
                    }
                    done
                }
                Job::Renew => self.renew(false),
            };
            let mouse = self.hands.cursor();
            self.here(|h| h.pointer = Some(mouse));
            match wrong {
                Err(Fault::Stopped) => self.idle(),
                Err(e) => self.note("say", &e.to_string(), "", 3.5, &[("small", json!(true))]),
                Ok(()) => {}
            }
            self.expects();
        }
    }
    /// Ends all that goes on by itself or is held.
    pub(crate) fn halt(&self) {
        let (busy, button, keys) = self.here(|h| {
            h.stops += 1;
            h.line.clear();
            h.going = None;
            (std::mem::take(&mut h.busy), h.button.take(), std::mem::take(&mut h.keys))
        });
        if busy && !self.occupied() {
            self.hands.stop();
        }
        self.let_go_of(button, &keys);
        self.clock.ring();
    }
    fn let_go_of(&self, button: Option<&'static str>, keys: &[String]) {
        if let Some(b) = button {
            (self.pc.input)(Input::Button(b, false));
        }
        for k in keys.iter().rev() {
            self.hands.raw_key(k, false);
        }
    }

    fn carry_out(&self, acts: Vec<Do>) -> Result {
        let (stops, mut last, mut touched) = (self.here(|h| h.stops), vec![], false);
        for (i, d) in acts.iter().enumerate() {
            if self.here(|h| h.stops) != stops {
                return Err(Fault::Stopped);
            }
            if i > 0 && touched {
                self.eyes.settle(&|| self.hands.check(), 0.6)?; // the next one may need what this one opened
            }
            let held = self.here(|h| h.holds());
            let said = self.does(d)?;
            touched |= !matches!(d, Do::HandsFree(_) | Do::Sleep | Do::Wake | Do::Help | Do::Menu(_) | Do::Numbers(_) | Do::More | Do::Hide | Do::Grid(_) | Do::Mark(_) | Do::Back | Do::Dictate(_) | Do::Spelling(_));
            if held {
                let until = self.now() + HOLDS;
                self.here(|h| h.until = until);
            }
            match said {
                Said::Asks(text, hint) => {
                    self.note("say", &text, &hint, 20.0, &[("small", json!(true))]);
                    return Ok(());
                }
                Said::Shows(text, card) => self.note("say", text, "", 90.0, &[("card", card)]),
                Said::Tells(text) => self.note("say", &text, "", (text.chars().count() as f64 * 0.07).clamp(2.5, 14.0), &[("small", json!(true))]),
                Said::Done if self.mode_line().is_some() || writes(d) => self.idle(),
                Said::Done if self.here(|h| h.shown()) && !touched => self.idle(),
                Said::Done if !matches!(d, Do::HandsFree(_) | Do::Menu(_) | Do::Sleep | Do::Wake | Do::Dictate(_) | Do::Spelling(_)) => self.note("done", &told(d), "", 1.2, &[]),
                Said::Done => {}
            }
            if let Some(d) = self.again_as(d) {
                last.push(d);
            }
        }
        let now = self.now();
        self.here(|h| {
            if touched {
                h.done_at = now;
            }
            if !last.is_empty() {
                h.last = last;
            }
        });
        if touched && self.here(|h| h.on.is_some()) { self.renew(true) } else { Ok(()) }
    }
    /// What "again" does after this. The mouse is there already, and numbers may have changed.
    fn again_as(&self, d: &Do) -> Option<Do> {
        Some(match d {
            Do::Click { button, times, with, .. } => Do::Click { at: At::Here, button, times: *times, with: *with },
            Do::Pick(_) if self.here(|h| h.grid.is_empty()) => Do::Click { at: At::Here, button: "left", times: 1, with: None },
            Do::Scroll { way, by, .. } => Do::Scroll { way: *way, by: *by, at: At::Here },
            Do::Move(..) | Do::Press(..) | Do::NextWindow(_) | Do::Type(_) | Do::Undo(_) | Do::Further(_) | Do::Volume(_) | Do::Snap(_) => d.clone(),
            _ => return None,
        })
    }

    fn does(&self, d: &Do) -> Result<Said> {
        match d {
            Do::HandsFree(on) => {
                self.change([("hands_free".to_string(), json!(on))].into_iter().collect());
                return Ok(Said::Tells(if *on { "Hands-free is on. Say “what can I say” for help" } else { "Hands-free is off" }.into()));
            }
            Do::Sleep => {
                self.fall_asleep();
                return Ok(Said::Done);
            }
            Do::Wake => self.wake_up(),
            Do::Menu(open) => {
                self.send(json!({"type": "window", "open": open}));
                return Ok(Said::Done);
            }
            Do::Help => {
                // in the middle of something only what goes with it. Otherwise all there is, in groups
                let plain = self.here(|h| !h.mode() && !h.goes() && h.grid.is_empty() && h.tags.is_empty());
                let rows: Vec<[&str; 2]> = HELP.iter().map(|r| [r.0, r.1]).collect();
                return Ok(if plain { Said::Shows("What you can say", json!({"title": "What you can say", "text": if self.hands_free() { "" } else { "Start with my name, or say “hands free on”." }, "view": {"kind": "table", "columns": ["", ""], "rows": rows}})) } else { Said::Tells(self.help()) });
            }
            Do::Numbers(w) => return self.number(w),
            Do::More => return self.page(false),
            Do::Hide => self.hide(),
            Do::Pick(n) => return self.pick(*n),
            Do::Open(n) => {
                let item = self.here(|h| h.tags.iter().any(|t| t.0 == *n && matches!(t.1.role.as_str(), "item" | "treeitem" | "cell")));
                return self.click(d, &At::Number(*n), "left", if item { 2 } else { 1 }, None);
            }
            Do::Click { at, button, times, with } => return self.click(d, at, button, *times, *with),
            Do::Hover(at) => {
                let Some((x, y)) = self.point(at, d)? else { return self.which() };
                self.hands.glide(x, y)?;
            }
            Do::Drag { from, to } => {
                let Some(a) = self.point(from, d)? else { return self.which() };
                let Some(b) = self.point(to, d)? else { return self.which() };
                self.busily(|| self.hands.drag(&[a, b], "left", None))?;
            }
            Do::Set(at, n) => {
                let Some((x, y)) = self.point(at, d)? else { return self.which() };
                let now = self.eyes.set_value(x as i32, y as i32, &n.to_string())?;
                return Ok(if now.is_empty() { Said::Done } else { Said::Tells(format!("Set to {now}")) });
            }
            Do::Grid(n) => return self.show_grid(*n),
            Do::Mark(at) => {
                let Some(p) = self.point(at, d)? else { return self.which() };
                self.here(|h| {
                    h.mark = Some(p);
                    h.grid.truncate(1);
                });
                self.draw_grid();
                return Ok(Said::Tells("Go to where it belongs and say “drag here”".into()));
            }
            Do::DragHere => {
                let Some(from) = self.here(|h| h.mark.take()) else { return failed("Say “mark” first, where the drag begins") };
                let Some(to) = self.point(&At::Here, d)? else { return self.which() };
                self.no_grid();
                self.busily(|| self.hands.drag(&[from, to], "left", None))?;
            }
            Do::Back => {
                self.here(|h| if h.grid.len() > 1 { h.grid.pop(); });
                self.draw_grid();
            }
            Do::Move(way, by) => return self.shove(*way, *by),
            Do::Moving(way) => {
                if self.here(|h| matches!((&h.going, &h.moved), (Some(g), _) if g.scroll) || h.going.is_none() && matches!(h.moved, Some((Do::Scroll { .. } | Do::Scrolling { .. }, _)))) {
                    return self.does(&Do::Scrolling { way: *way, at: At::Here });
                }
                self.sets_off(false, *way, (0.0, 0.0));
            }
            Do::Hold(button, at) => {
                let Some((x, y)) = self.point(at, d)? else { return self.which() };
                self.no_grid();
                self.hands.move_to(x, y)?;
                let until = self.now() + HOLDS;
                if let Some(b) = self.here(|h| h.button.replace(button)) {
                    (self.pc.input)(Input::Button(b, false));
                }
                (self.pc.input)(Input::Button(button, true));
                self.here(|h| h.until = until);
                self.tend();
                return Ok(Said::Tells("Holding. Say “let go” to end".into()));
            }
            Do::LetGo(at) => {
                if *at != At::Here || self.here(|h| !h.grid.is_empty()) {
                    let Some(to) = self.point(at, d)? else { return self.which() };
                    self.no_grid();
                    let (x, y) = self.hands.cursor();
                    // step by step, because apps follow a drag by its moves
                    for (x, y) in dive_desk::hands::way((f64::from(x), f64::from(y)), to, true) {
                        self.hands.glide(x, y)?;
                        self.hands.pause(0.008)?;
                    }
                }
                let (button, keys) = self.here(|h| (h.button.take(), std::mem::take(&mut h.keys)));
                if button.is_none() && keys.is_empty() {
                    return failed("Nothing is held");
                }
                self.let_go_of(button, &keys);
            }
            Do::Scroll { way, by, at } => {
                let Some(p) = self.scrolled(at, d)? else { return self.which() };
                self.wheel(p, *way, match by { By::Bit => 1, By::Step => 3, By::Lot => 10, By::Exactly(n) => *n as i32 })?;
                self.moved(d);
            }
            Do::Scrolling { way, at } => {
                let Some(p) = self.scrolled(at, d)? else { return self.which() };
                self.sets_off(true, *way, p);
            }
            Do::ScrollTo(way, at) => {
                let Some(p) = self.scrolled(at, d)? else { return self.which() };
                self.busily(|| self.to_the_end(p, *way))?;
            }
            Do::Further(by) => {
                let last = self.here(|h| h.moved.clone());
                match last {
                    Some((Do::Scroll { way, .. } | Do::Scrolling { way, .. }, _)) => return self.does(&Do::Scroll { way, by: *by, at: At::Here }),
                    Some((Do::Move(way, _) | Do::Moving(way), _)) => return self.does(&Do::Move(way, *by)),
                    _ => return failed("There is nothing to go on with"),
                }
            }
            Do::KeepGoing => {
                let (going, last) = self.here(|h| (h.going.is_some(), h.moved.clone()));
                match last {
                    _ if going => {}
                    Some((Do::Scroll { way, .. } | Do::Scrolling { way, .. }, _)) => return self.does(&Do::Scrolling { way, at: At::Here }),
                    Some((Do::Move(way, _) | Do::Moving(way), _)) => return self.does(&Do::Moving(way)),
                    _ => return failed("There is nothing to go on with"),
                }
            }
            Do::Faster | Do::Slower => {
                self.here(|h| if let Some(g) = &mut h.going {
                    let (least, most) = if g.scroll { (0.7, 24.0) } else { (20.0, 1800.0) };
                    g.speed = (g.speed * if *d == Do::Faster { 1.8 } else { 1.0 / 1.8 }).clamp(least, most);
                    g.next = 0.0;
                });
                self.clock.ring();
                return Ok(Said::Tells(if *d == Do::Faster { "Faster" } else { "Slower" }.into()));
            }
            Do::Stop => self.halt(),
            Do::Press(k, n) => self.press(k, *n)?,
            Do::HoldKeys(all) => {
                let until = self.now() + HOLDS;
                for k in all.split('+') {
                    if self.here(|h| {
                        let new = !h.keys.iter().any(|x| x == k);
                        if new {
                            h.keys.push(k.into());
                        }
                        h.until = until;
                        new
                    }) {
                        self.hands.raw_key(k, true);
                    }
                }
                self.tend();
                return Ok(Said::Tells(format!("Holding {all}. Say “release {}” to end", all.replace('+', " "))));
            }
            Do::LetGoKeys(all) => {
                let gone: Vec<String> = self.here(|h| {
                    let (gone, left) = std::mem::take(&mut h.keys).into_iter().partition(|k| all.split('+').any(|a| a == k));
                    h.keys = left;
                    gone
                });
                if gone.is_empty() {
                    return failed(format!("{} is not held", dive_title(all)));
                }
                self.let_go_of(None, &gone);
            }
            Do::Switch(name) => {
                let (hwnd, title) = self.window(name)?;
                self.hands.focus(hwnd)?;
                return Ok(Said::Tells(title));
            }
            Do::NextWindow(on) => {
                // the last one comes first, so that "next window" again and again goes through all of them
                let (all, front) = (self.hands.windows(), self.eyes.front());
                let mut others = all.iter().filter(|w| w.0 != front);
                let Some((hwnd, title)) = (if *on { others.next_back() } else { others.next() }) else { return failed("There is no other window") };
                self.hands.focus(*hwnd)?;
                return Ok(Said::Tells(title.clone()));
            }
            Do::Window(how, name) => {
                let hwnd = match name { Some(n) => self.window(n)?.0, None => self.eyes.front() };
                (self.pc.frame)(hwnd, *how);
            }
            Do::Snap(way) => {
                for k in [match way.0 { -1 => "win+left", 1 => "win+right", _ => "" }, match way.1 { -1 => "win+up", 1 => "win+down", _ => "" }].into_iter().filter(|k| !k.is_empty()) {
                    self.hands.keys(k)?;
                    self.hands.pause(0.12)?;
                }
            }
            Do::Volume(n) => {
                // each press is two of a hundred, so all the way down and up again needs no question what it is now
                self.hands.press("volumedown", 50, 0)?;
                if *n > 1 {
                    self.hands.press("volumeup", n / 2, 0)?;
                }
            }
            Do::Again(n) => {
                let last = self.here(|h| h.last.clone());
                if last.is_empty() {
                    return failed("There is nothing to do again yet");
                }
                let stops = self.here(|h| h.stops);
                self.busily(|| {
                    for i in 0..*n {
                        if i > 0 {
                            self.hands.pause(0.12)?;
                        }
                        for d in &last {
                            if self.here(|h| h.stops) != stops {
                                return Err(Fault::Stopped);
                            }
                            self.does(d)?;
                        }
                    }
                    Ok(())
                })?;
            }
            Do::Undo(n) => self.undo(*n)?,
            Do::Dictate(on) => {
                self.here(|h| (h.dictating, h.spelling, h.letters_until) = (*on, None, None));
                if *on {
                    self.no_grid();
                    let there = self.text_now();
                    let Ok(t) = there else { return Ok(Said::Tells("Dictation is on. Click into a text field first".into())) };
                    self.here(|h| h.text = t);
                    return Ok(Said::Tells("Dictation is on. Say “stop dictation” to end".into()));
                } else {
                    self.note("done", "Dictation ended", "", 1.5, &[("small", json!(true))]);
                }
            }
            Do::Type(text) => self.dictated(text, &[], "")?,
            Do::Spelling(on) => {
                self.here(|h| (h.spelling, h.spelled, h.letters_until) = (on.then_some(false), false, None));
                if *on {
                    return Ok(Said::Tells("Say the letters, or “stop spelling” to end".into()));
                }
                if self.mode_line().is_some() { self.idle() } else { self.note("done", "Spelling ended", "", 1.5, &[("small", json!(true))]) }
            }
            Do::SpellThat => return self.spell_that(),
            Do::Spell(letters) => {
                self.spelled(letters, false)?;
                let until = self.now() + patient(&self.patience(), CARRY, false);
                self.here(|h| if h.spelling != Some(false) { (h.spelling, h.spelled, h.letters_until) = (Some(true), true, Some(until)) });
            }
            Do::Edit(e) => return self.edit(e),
        }
        Ok(Said::Done)
    }
    /// What they said in a mode, and it was no command.
    fn words_said(&self, said: &str, pauses: &[usize], other: &str) -> Result {
        let (spelling, more) = self.here(|h| (h.spelling, h.spelled));
        self.here(|h| h.choices.clear());
        if let Some(once) = spelling {
            // the other hearing may have the letters where this one made a word of them
            if let Some(letters) = dive_words::dictate::letters(said).or_else(|| dive_words::dictate::letters(other)) {
                let until = self.now() + patient(&self.patience(), CARRY, false);
                self.here(|h| (h.spelled, h.letters_until) = (true, h.letters_until.map(|_| until)));
                return self.spelled(&letters, more);
            }
            if !once {
                return failed("I heard no letters. Say “stop spelling” to go back to words");
            }
            self.here(|h| (h.spelling, h.spelled, h.letters_until) = (None, false, None));
        }
        let now = self.now();
        self.here(|h| h.done_at = now);
        self.dictated(said, pauses, other)
    }
    /// While this runs, "stop" ends it.
    fn busily(&self, f: impl FnOnce() -> Result) -> Result {
        self.here(|h| h.busy = true);
        self.expects();
        let done = f();
        self.here(|h| h.busy = false);
        done
    }

    // --- sleep, and help ---------------------------------------------------------------------------------------------------------------
    pub(crate) fn fall_asleep(&self) {
        self.halt();
        self.hide();
        self.here(|h| (h.asleep, h.dictating, h.spelling, h.carry, h.open_until) = (true, false, None, None, 0.0));
        self.send(self.listening_event());
        self.note("say", "Sleeping", "Say “wake up” to go on", 5.0, &[("small", json!(true))]);
    }
    pub(crate) fn wake_up(&self) {
        if std::mem::take(&mut self.access.lock().asleep) {
            self.send(self.listening_event());
            self.note("say", "I’m listening", "", 2.0, &[("small", json!(true))]);
        }
    }
    /// A few things they can say now, those for what is on show first.
    fn help(&self) -> String {
        let free = self.hands_free();
        self.here(|h| {
            let all: &[&str] = if h.spelling.is_some() {
                &["b as in bravo", "capital a", "double t", "dot", "at", "space", "scratch that", "stop spelling"]
            } else if h.dictating {
                &["comma", "new line", "scratch that", "select happy birthday", "replace cat with dog", "correct cat", "capitalise that", "spell that", "go to the end", "stop dictation"]
            } else if h.goes() {
                &["stop", "faster", "slower"]
            } else if !h.grid.is_empty() {
                &["a number from 1 to 9", "click", "double click", "right click", "mark", "drag here", "back", "hide grid"]
            } else if !h.tags.is_empty() {
                &["a number", "double click 12", "right click 12", "drag 3 to 9", "scroll 5 down", "more numbers", "hide numbers"]
            } else {
                &["show numbers", "click save", "show grid", "scroll down", "press enter", "switch to mail", "start dictation", "again", "undo that", "go to sleep"]
            };
            let list = all.iter().map(|s| format!("“{s}”")).collect::<Vec<_>>().join(", ");
            format!("Say {list}{}", if free || h.shown() || h.mode() || h.goes() { "" } else { ". Start with my name, or say “hands free on”" })
        })
    }

    // --- numbers -----------------------------------------------------------------------------------------------------------------------
    fn glance(&self, w: &Where) -> (View, Vec<Element>) {
        match w {
            Where::Taskbar => (View::default(), (self.pc.bar)()),
            Where::Screen(n) => (self.eyes.look(0.35, Some(*n as usize), &self.hands.windows()), vec![]),
            Where::Window => {
                let v = self.eyes.look(0.35, None, &[]);
                // behind something that fills the screen there is no taskbar
                let bar = if (self.pc.busy)() { vec![] } else { (self.pc.bar)() };
                (v, bar)
            }
        }
    }
    fn screen_at(&self, p: Spot) -> Spot4 {
        let all = self.eyes.screens();
        area(all.iter().copied().find(|s| within(area(*s), p)).or_else(|| all.first().copied()).unwrap_or((0, 0, 1920, 1080)))
    }
    fn number(&self, w: &Where) -> Result<Said> {
        if let Where::Screen(n) = w && *n as usize > self.eyes.screens().len() {
            return failed(format!("There is no screen {n}"));
        }
        let (view, bar) = self.glance(w);
        let screens = self.eyes.screens();
        let screen = match (w, bar.first()) {
            (Where::Taskbar, Some(e)) => self.screen_at(middle(wide(e))),
            _ => screens.get(view.screen.max(1) - 1).map_or_else(|| self.screen_at((0.0, 0.0)), |s| area(*s)),
        };
        let mut all = usable(&view.elements, screen);
        // the taskbar of this screen, and not what a window covers
        all.extend(usable(&bar, screen));
        if all.is_empty() {
            return failed("Nothing here tells what can be clicked. Say “show grid”");
        }
        let places: Vec<Spot4> = all.iter().map(wide).collect();
        let sorted: Vec<Element> = order(&places).into_iter().map(|i| all[i].clone()).collect();
        self.here(|h| {
            (h.on, h.rest) = (Some(w.clone()), sorted);
            h.grid.clear();
            h.choices.clear();
            h.waiting = None;
            h.front = (view.hwnd, view.title.clone());
        });
        self.page(true)
    }
    /// Numbers for what has none yet. After the last of them it begins again.
    fn page(&self, first: bool) -> Result<Said> {
        let rest = self.here(|h| std::mem::take(&mut h.rest));
        if rest.is_empty() {
            let Some(on) = self.here(|h| h.on.clone()) else { return failed("Say “show numbers” first") };
            return if first { failed("Nothing here tells what can be clicked. Say “show grid”") } else { self.number(&on) };
        }
        let left = self.label(rest);
        let n = left.len();
        self.here(|h| h.rest = left);
        self.tend();
        self.expects();
        Ok(if n > 0 { Said::Tells(format!("{n} more did not fit. Say “more numbers”")) } else { Said::Done })
    }
    /// Draws numbers on these and gives back what found no room.
    fn label(&self, all: Vec<Element>) -> Vec<Element> {
        let screen = self.screen_at(middle(wide(&all[0])));
        let places: Vec<Spot4> = all.iter().map(wide).collect();
        let tags = place(&places, screen, self.eyes.dpi(self.eyes.front()).max(1.0));
        let (mut there, mut left, mut show) = (vec![], vec![], vec![]);
        for (e, t) in all.into_iter().zip(tags) {
            match t {
                Some(t) => {
                    there.push((t.n, e));
                    show.push(t);
                }
                None => left.push(e),
            }
        }
        self.here(|h| h.tags = there);
        (self.on_cue)(Cue { k: "numbers".into(), tags: show, ..Default::default() });
        left
    }
    /// The numbers follow what changed. moved: something was just done, so the old ones are wrong from now on.
    fn renew(&self, moved: bool) -> Result {
        let Some(on) = self.here(|h| h.on.clone()) else { return Ok(()) };
        if moved {
            (self.on_cue)(Cue { k: "hide".into(), ..Default::default() });
            self.eyes.settle(&|| self.hands.check(), 0.9)?;
        }
        if self.occupied() || self.here(|h| h.on.is_none()) {
            return Ok(());
        }
        if self.number(&on).is_err() {
            // nothing to number for now, as in a window that is just opening. The next look finds it
            self.here(|h| {
                h.tags.clear();
                h.front = Default::default();
            });
            (self.on_cue)(Cue { k: "hide".into(), ..Default::default() });
        }
        Ok(())
    }
    pub(crate) fn hide(&self) {
        let shown = self.here(|h| {
            let shown = h.shown() || h.on.is_some();
            h.tags.clear();
            h.rest.clear();
            h.grid.clear();
            h.choices.clear();
            (h.on, h.waiting, h.mark) = (None, None, None);
            shown
        });
        if shown {
            (self.on_cue)(Cue { k: "hide".into(), ..Default::default() });
            self.expects();
        }
    }
    /// The agent looks at the screen and must not see labels there (false). Afterwards they come back.
    pub(crate) fn labels(&self, back: bool) {
        let (on, grid) = self.here(|h| (h.on.is_some(), !h.grid.is_empty()));
        if back && on {
            self.queue(Job::Renew);
        } else if back && grid {
            self.draw_grid();
        } else if on || grid {
            self.halt();
            (self.on_cue)(Cue { k: "hide".into(), ..Default::default() });
        }
    }
    /// A number alone.
    fn pick(&self, n: u32) -> Result<Said> {
        if self.here(|h| !h.choices.is_empty()) {
            return self.choice(n);
        }
        if let Some(d) = self.here(|h| h.waiting.clone()) {
            let Some(name) = self.here(|h| h.tags.iter().any(|t| t.0 == n)).then(|| first_name(&d)).flatten() else { return failed(format!("There is no {n} here")) };
            // the numbers stay known until it is done, and go then
            self.here(|h| h.waiting = None);
            let done = self.does(&chosen(d, &name, n));
            if self.here(|h| h.waiting.is_none()) {
                self.hide();
            }
            return done;
        }
        if self.here(|h| !h.grid.is_empty()) {
            self.here(|h| if let Some(now) = h.grid.last().copied() && (1..=9).contains(&n) {
                let part = ninth(now, n);
                h.grid.push(part);
            });
            self.draw_grid();
            return Ok(Said::Done);
        }
        self.click(&Do::Pick(n), &At::Number(n), "left", 1, None)
    }
    fn which(&self) -> Result<Said> {
        Ok(Said::Asks("There are several. Say the number".into(), String::new()))
    }

    /// Where that is. None: several have this name, they have numbers now, and `whole` waits for one of them.
    fn point(&self, at: &At, whole: &Do) -> Result<Option<Spot>> {
        match at {
            At::Here => Ok(Some(self.here(|h| h.grid.last().copied()).map_or_else(|| { let c = self.hands.cursor(); (f64::from(c.0), f64::from(c.1)) }, middle))),
            At::Number(n) => match self.here(|h| h.tags.iter().find(|t| t.0 == *n).map(|t| wide(&t.1))) {
                Some(a) => {
                    let (s, (x, y)) = (self.screen_at(middle(a)), middle(a));
                    Ok(Some((x.clamp(s.0, s.2 - 1.0), y.clamp(s.1, s.3 - 1.0))))
                }
                None => failed(if self.here(|h| h.tags.is_empty()) { "Say “show numbers” first".into() } else { format!("There is no {n} here") }),
            },
            At::Spot(x, y) => {
                let s = self.eyes.screens().get(self.eyes.screen_of(self.eyes.front()).max(1) - 1).map_or((0.0, 0.0, 1920.0, 1080.0), |s| area(*s));
                Ok(Some((s.0 + (s.2 - s.0) * f64::from(*x) / 100.0, s.1 + (s.3 - s.1) * f64::from(*y) / 100.0)))
            }
            At::Named(name) => {
                let now = self.now();
                let view = match self.get(|s| s.view.clone().filter(|_| now - s.view_at < 0.35)) {
                    Some(v) => (*v).clone(),
                    None => self.eyes.look(0.35, None, &[]),
                };
                let mut found: Vec<Element> = named(&view.elements, name).into_iter().cloned().collect();
                if found.is_empty() {
                    found = named(&(self.pc.bar)(), name).into_iter().cloned().collect();
                }
                match found.len() {
                    0 => failed(format!("I can’t see “{name}” here. Say “show numbers”")),
                    1 => Ok(Some(middle(wide(&found[0])))),
                    _ => {
                        let places: Vec<Spot4> = found.iter().map(wide).collect();
                        let sorted = order(&places).into_iter().map(|i| found[i].clone()).collect();
                        self.no_grid();
                        self.here(|h| (h.waiting, h.on) = (Some(whole.clone()), None));
                        self.label(sorted);
                        self.expects();
                        Ok(None)
                    }
                }
            }
        }
    }
    fn click(&self, whole: &Do, at: &At, button: &str, times: u32, with: Option<&str>) -> Result<Said> {
        let Some((x, y)) = self.point(at, whole)? else { return self.which() };
        if self.here(|h| !h.grid.is_empty()) {
            self.no_grid();
            self.hands.pause(0.03)?;
        }
        // more than three are single ones
        if times <= 3 {
            self.hands.click(x, y, button, times, with)?;
        } else {
            for _ in 0..times.min(50) {
                self.hands.click(x, y, button, 1, with)?;
                self.hands.pause(0.06)?;
            }
        }
        Ok(Said::Done)
    }

    // --- the grid ----------------------------------------------------------------------------------------------------------------------
    fn show_grid(&self, n: Option<u32>) -> Result<Said> {
        let all = self.eyes.screens();
        let now = self.here(|h| h.grid.first().copied()).and_then(|g| all.iter().position(|s| area(*s) == g)).unwrap_or_else(|| self.eyes.screen_of(self.eyes.front()).max(1) - 1);
        let which = match n {
            None => now,
            Some(0) if all.len() > 1 => (now + 1) % all.len(),
            Some(n) if n > 0 && n as usize <= all.len() => n as usize - 1,
            Some(0) => return failed("There is only one screen"),
            Some(n) => return failed(format!("There is no screen {n}")),
        };
        let Some(screen) = all.get(which) else { return failed("There is no screen") };
        self.here(|h| {
            h.tags.clear();
            h.rest.clear();
            h.choices.clear();
            (h.on, h.waiting) = (None, None);
            h.grid = vec![area(*screen)];
        });
        self.draw_grid();
        self.expects();
        Ok(Said::Done)
    }
    fn draw_grid(&self) {
        let (grid, mark) = self.here(|h| {
            while h.grid.len() > 1 && h.grid.last().is_some_and(|g| (g.2 - g.0).min(g.3 - g.1) < SMALLEST) {
                h.grid.pop(); // smaller than what can be hit
            }
            (h.grid.last().copied(), h.mark)
        });
        if grid.is_some() {
            (self.on_cue)(Cue { k: "grid".into(), area: grid, came: mark, ..Default::default() });
        }
    }
    fn no_grid(&self) {
        if self.here(|h| {
            h.mark = None;
            !std::mem::take(&mut h.grid).is_empty()
        }) {
            (self.on_cue)(Cue { k: "hide".into(), ..Default::default() });
            self.expects();
        }
    }

    // --- moving and scrolling ------------------------------------------------------------------------------------------------------------
    fn moved(&self, d: &Do) {
        let now = self.now();
        self.here(|h| h.moved = Some((d.clone(), now)));
    }
    /// The nearest point that is on a screen.
    fn on_screen(&self, p: Spot) -> Spot {
        let far = |s: Spot4| ((p.0 - p.0.clamp(s.0, s.2 - 1.0)).abs() + (p.1 - p.1.clamp(s.1, s.3 - 1.0)).abs(), s);
        self.eyes.screens().iter().map(|s| far(area(*s))).min_by(|a, b| a.0.total_cmp(&b.0)).map_or(p, |(_, s)| (p.0.clamp(s.0, s.2 - 1.0), p.1.clamp(s.1, s.3 - 1.0)))
    }
    fn shove(&self, way: Way, by: By) -> Result<Said> {
        // after scrolling, "down a bit" goes on with that
        let scrolls = self.here(|h| h.going.is_some_and(|g| g.scroll) || h.going.is_none() && matches!(h.moved, Some((Do::Scroll { .. } | Do::Scrolling { .. }, _))));
        if scrolls && way.0 * way.1 == 0 && !matches!(by, By::Exactly(n) if n > 30) && self.here(|h| h.button.is_none()) {
            return self.does(&Do::Scroll { way, by, at: At::Here });
        }
        let s = self.eyes.dpi(self.eyes.front()).max(1.0);
        let far = match by { By::Bit => 12.0 * s, By::Step => 60.0 * s, By::Lot => 300.0 * s, By::Exactly(n) => f64::from(n) };
        let (x, y) = self.hands.cursor();
        let (x, y) = self.on_screen((f64::from(x) + far * f64::from(way.0), f64::from(y) + far * f64::from(way.1)));
        self.hands.glide(x, y)?;
        self.moved(&Do::Move(way, by));
        Ok(Said::Done)
    }
    /// Where a page is scrolled: at the number, at the mouse, or in the middle of the window when the mouse is beside it.
    fn scrolled(&self, at: &At, whole: &Do) -> Result<Option<Spot>> {
        if *at != At::Here || self.here(|h| !h.grid.is_empty()) {
            return self.point(at, whole);
        }
        let c = self.hands.cursor();
        let c = (f64::from(c.0), f64::from(c.1));
        Ok(Some(self.eyes.frame(self.eyes.front()).map(area).filter(|f| !within(*f, c)).map_or(c, middle)))
    }
    fn wheel(&self, (x, y): Spot, way: Way, turns: i32) -> Result {
        let mut left = turns;
        while left > 0 {
            let n = left.min(30);
            left -= n;
            if way.1 != 0 {
                self.hands.scroll(x, y, -way.1 * n)?;
            }
            if way.0 != 0 {
                if way.1 == 0 {
                    self.hands.move_to(x, y)?;
                }
                (self.pc.input)(Input::Across(way.0 * n));
            }
        }
        Ok(())
    }
    /// Turns the wheel until what is shown there does not change any more.
    fn to_the_end(&self, p: Spot, way: Way) -> Result {
        let s = self.screen_at(p);
        // a stripe through the middle is enough to see it move
        let (l, t) = ((p.0 - 150.0).max(s.0), (p.1 - 250.0).max(s.1));
        let stripe = (l as i32, t as i32, (l + 300.0).min(s.2) as i32, (t + 500.0).min(s.3) as i32);
        let (mut last, mut still) = (self.eyes.grab(stripe), 0);
        for _ in 0..80 {
            self.wheel(p, way, 30)?;
            self.hands.pause(0.09)?;
            let now = self.eyes.grab(stripe);
            still = if now == last { still + 1 } else { 0 };
            if still > 2 {
                break;
            }
            last = now;
        }
        Ok(())
    }
    fn sets_off(&self, scroll: bool, way: Way, at: Spot) {
        let (now, s) = (self.now(), self.eyes.dpi(self.eyes.front()).max(1.0));
        self.here(|h| {
            // the speed they chose stays when only the direction changes
            let speed = h.going.filter(|g| g.scroll == scroll).map_or(if scroll { 3.0 } else { 140.0 * s }, |g| g.speed);
            h.going = Some(Going { scroll, way, at, speed, next: now, last: now, until: now + GOES });
            h.moved = Some((if scroll { Do::Scrolling { way, at: At::Here } } else { Do::Moving(way) }, now));
        });
        self.expects();
        self.tend();
    }

    fn tend(&self) {
        if !self.here(|h| std::mem::replace(&mut h.keeping, true)) {
            self.go("access keeps", |c| c.tends());
        } else {
            self.clock.ring();
        }
    }
    /// Moves what moves, lets go of what was held for too long, and looks whether the numbers still fit.
    fn tends(&self) {
        let (mut looked, mut part) = (self.now(), (0.0, 0.0));
        loop {
            let (seen, now) = (self.clock.rings(), self.now());
            if self.closed() {
                self.halt();
                self.here(|h| h.keeping = false);
                return;
            }
            if self.here(|h| h.holds() && now >= h.until) {
                let (button, keys) = self.here(|h| (h.button.take(), std::mem::take(&mut h.keys)));
                self.let_go_of(button, &keys);
                self.note("say", "I let go of what was held", "", 3.0, &[("small", json!(true))]);
            }
            let running = self.occupied();
            if let Some(g) = self.here(|h| h.going.filter(|g| now >= g.next)) {
                let done = if running || now >= g.until { Err(Fault::Stopped) } else { self.goes_on_by(&g, now, &mut part) };
                self.here(|h| {
                    if let Some(x) = &mut h.going {
                        (x.next, x.last) = (now + if x.scroll { 1.0 / x.speed } else { 0.016 }, now);
                    }
                    if done.is_err() {
                        h.going = None;
                    }
                    if let Some(m) = &mut h.moved {
                        m.1 = now;
                    }
                });
                if done.is_err() && !running {
                    self.idle();
                }
            }
            let on = self.here(|h| h.on.is_some());
            if on && now - looked >= LOOKS {
                looked = now;
                let hwnd = self.eyes.front();
                let front = (hwnd, self.eyes.title(hwnd));
                if !running && self.here(|h| !h.working && h.on.as_ref() != Some(&Where::Taskbar) && h.front != front && std::mem::replace(&mut h.front, front.clone()) != front) {
                    self.queue(Job::Renew);
                }
            }
            let next = self.here(|h| {
                let next = [h.going.map(|g| g.next), h.holds().then_some(h.until), on.then_some(looked + LOOKS)].into_iter().flatten().fold(f64::INFINITY, f64::min);
                h.keeping = next.is_finite();
                h.keeping.then_some(next)
            });
            let Some(next) = next else { return self.expects() };
            self.clock.wait(next, seen);
        }
    }
    fn goes_on_by(&self, g: &Going, now: f64, part: &mut Spot) -> Result {
        if g.scroll {
            return self.wheel(g.at, g.way, 1);
        }
        let ((x, y), far) = (self.hands.cursor(), g.speed * (now - g.last).min(0.1));
        // parts of a pixel add up
        *part = (part.0 + far * f64::from(g.way.0), part.1 + far * f64::from(g.way.1));
        let step = (part.0.trunc(), part.1.trunc());
        if step == (0.0, 0.0) {
            return Ok(());
        }
        *part = (part.0 - step.0, part.1 - step.1);
        let to = self.on_screen((f64::from(x) + step.0, f64::from(y) + step.1));
        if to == (f64::from(x), f64::from(y)) {
            return Err(Fault::Stopped); // at the edge
        }
        self.hands.glide(to.0, to.1)
    }

    // --- keys and windows ----------------------------------------------------------------------------------------------------------------
    fn press(&self, combo: &str, times: u32) -> Result {
        let special = match combo {
            "capslock" => 0x14,
            "numlock" => 0x90,
            "scrolllock" => 0x91,
            "pause" => 0x13,
            _ => 0,
        };
        if special != 0 {
            (0..times.clamp(1, 20)).for_each(|_| (self.pc.input)(Input::Tap(special)));
            return Ok(());
        }
        if combo.contains("ctrl+alt+del") {
            return failed(dive_types::here("Windows keeps that one to the keyboard"));
        }
        let done = self.hands.press(combo, times, 0);
        // a sign that is on no key of this keyboard
        if matches!(done, Err(Fault::Failed(_))) && combo.chars().count() == 1 {
            return self.hands.type_text(&combo.repeat(times as usize));
        }
        done
    }
    fn window(&self, name: &str) -> Result<(isize, String)> {
        let (front, all) = (self.eyes.front(), self.hands.windows());
        let mut fits: Vec<&(isize, String)> = all.iter().filter(|w| titled(&w.1, name)).collect();
        // the one they are in already is not meant
        fits.sort_by_key(|w| w.0 == front);
        fits.first().map(|w| (*w).clone()).ok_or(Fault::Failed(format!("There is no window called “{name}”")))
    }
}
/// The name in it that still has to become a number.
fn first_name(d: &Do) -> Option<String> {
    let name = |a: &At| if let At::Named(n) = a { Some(n.clone()) } else { None };
    match d {
        Do::Click { at, .. } | Do::Hover(at) => name(at),
        Do::Drag { from, to } => name(from).or_else(|| name(to)),
        _ => None,
    }
}
