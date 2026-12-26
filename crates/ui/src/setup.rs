//! The setup: a few steps with one big thing in each, and the orange shape that becomes that thing. Between two steps it fills the window and lets go
//! of the next one. What is there already is never asked for, and what is missing Dive gets by itself.
use crate::app::{App, DARK, LIGHT, Look, ORANGE, nth};
use crate::boxes::{Id, Node};
use crate::morph::{self, Body, Form, Spot};
use crate::paint::{ALL, Canvas, Color, EASE_OUT, Ease, Face, ONE, PRETTY, Rect, SETTLE, Type, rgb};
use crate::panel::{KEY, LINE};
use crate::state::{Claude, Install, title};
use accesskit::Role;
use dive_types::{MAC, MIC_BLOCKED, Value, here, json};
use std::f32::consts::TAU;

/// Size of the window while it is set up.
pub const SIZE: (f32, f32) = (560.0, 680.0);
/// The part at the top that the window is carried with.
pub const GRIP: f32 = 56.0;
/// How long the shape takes to fill the window, and to let go of it again, in milliseconds.
const FILLS: f64 = 340.0;
const LETS_GO: f64 = 480.0;
/// By then it is as good as the dot that it lands as, and that turns into the next figure.
const LANDED: f32 = 0.045;
const RUSHES: Ease = Ease(0.5, 0.0, 0.8, 0.45);
/// How long it stays with something that is done, before the next step comes by itself.
const DONE: f64 = 1250.0;
/// Between two pictures while it only breathes.
const BREATHES: f64 = 33.0;
/// And while a figure goes on by itself: every picture of a usual screen, and every second one of a quick one.
const GOES_ON: f64 = 12.0;
const INK: Color = rgb(0x0b2630);

const YELLOW: Look = Look { dark: false, ground: rgb(0xffce2e), ink: INK, soft: rgb(0x3b4420), edge: rgb(0x5a5526), rule: rgb(0xd9ad1c), hover: rgb(0xf3bd14), picked: rgb(0xf3bd14), main: INK, on_main: rgb(0xffffff), accent: INK, asks: ORANGE };
const PALE: Look = Look { dark: false, ground: rgb(0xa9cdd6), ink: INK, soft: rgb(0x1f424e), edge: rgb(0x3f6c79), rule: rgb(0x8bb6c1), hover: rgb(0x97c0ca), picked: rgb(0x97c0ca), main: INK, on_main: rgb(0xffffff), accent: ORANGE, asks: rgb(0xffce2e) };

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Who { Claude, ChatGpt, OpenRouter }
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum At {
    /// Dive itself comes onto this computer
    Install,
    Hello,
    /// who does the thinking
    Mind,
    /// that one is installed, signed in to and connected
    Link(Who),
    Key,
    /// something the system keeps from Dive: "microphone", "control", "screen"
    Allow(&'static str),
    /// the speech models are on their way
    Ears,
    Ready,
    /// over: the window is the usual one from here on
    Over,
}
impl At {
    fn look(self) -> Look {
        match self {
            At::Hello | At::Ready => DARK,
            At::Install | At::Link(_) => PALE,
            At::Allow(_) => YELLOW,
            _ => LIGHT,
        }
    }
    /// The shape fills the window between these two. Otherwise it only turns from one figure into the other.
    fn parts(self, to: At) -> bool { self.look() != to.look() || matches!(self, At::Ears) || matches!(to, At::Ears | At::Over) }
}
/// What the shape is at this moment.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Figure { Dot, Voice, Pointer, Eye, Microphone, Check, Cross, Arrives, Around, Row }

pub struct Setup {
    pub at: At,
    /// on its way there, with the window full of the shape
    next: Option<At>,
    /// when it began to fill the window, or to let go of it
    turned: f64,
    body: Body,
    fresh: bool,
    /// the dot that it lands as, before it becomes the next figure
    lands: (f32, f32, f32),
    figure: Figure,
    /// since when it is this figure, and since when these words stand here
    since: f64,
    says: (String, f64),
    /// when what this step is about was done
    done: Option<f64>,
    /// what they put off
    later: Vec<&'static str>,
    /// they were sent to the system to allow this
    asked: Vec<&'static str>,
    row: usize,
    liquid: Liquid,
    /// how far the download is, as last heard, 0 to 1
    part: f32,
    voice: f32,
    /// where the shape has room
    stage: Rect,
    mouse: Option<Spot>,
}
impl Setup {
    /// opens: when the window is all there.
    pub fn new(at: At, now: f64, opens: f64) -> Setup {
        Setup {
            at, next: None, turned: opens, body: Body::new(&morph::dot(), now), fresh: true, lands: (0.0, 0.0, 0.0), figure: Figure::Dot, since: opens, says: (String::new(), opens), done: None, later: vec![], asked: vec![], row: 0,
            liquid: Liquid::default(), part: 0.0, voice: 0.0, stage: Rect::default(), mouse: None,
        }
    }
    /// How much of the window is the shape, 0 to 1.
    fn covers(&self, now: f64) -> f32 {
        let k = |ms: f64| ((now - self.turned) / ms).clamp(0.0, 1.0) as f32;
        if self.next.is_some() { RUSHES.at(k(FILLS)) } else { let c = 1.0 - SETTLE.at(k(LETS_GO)); if c < LANDED { 0.0 } else { c } }
    }
}

// ---- what comes next ----

impl App {
    /// The window is the setup now, and not the history or a question.
    pub fn sets_up(&self) -> bool { self.setup.is_some() && self.s.phase != "asking" }
    pub fn begin_setup(&mut self, at: At) {
        // without animations nothing fills the window and shrinks
        let opens = if self.calm { self.now - LETS_GO } else if self.open && self.unfolded() >= 1.0 { self.now } else { self.now + 260.0 };
        self.setup = Some(Setup::new(at, self.now, opens));
        if !matches!(at, At::Install | At::Link(_)) && !self.s.claude_is.busy() { self.call("claude_check", Value::Null) }
        (self.focus, self.focus_seen) = (if at == At::Mind { nth("mind", 0) } else { MAIN }, false);
        self.change();
    }
    /// From the usual window straight to it: they have chosen already.
    pub fn connect_claude(&mut self) {
        self.begin_setup(At::Link(Who::Claude));
        self.pick_mind(Who::Claude);
    }
    fn has_mind(&self) -> bool { self.s.claude_is == Claude::Ready || self.s.chatgpt.on || self.s.cloud }
    /// What the system still keeps from Dive, and they have not put off.
    fn missing(&self) -> Option<&'static str> {
        let later = self.setup.as_ref().map(|s| s.later.clone()).unwrap_or_default();
        let blocked = |k: &str| if self.s.allowed.is_object() { self.s.allowed[k] == false || k == "screen" && self.s.screen_came } else { k == "microphone" && self.s.problem == MIC_BLOCKED };
        ["microphone", "control", "screen"].into_iter().find(|k| blocked(k) && !later.contains(k))
    }
    /// The next step that is needed after this one.
    fn after(&self, at: At) -> At {
        let later = |k: &str| self.setup.as_ref().is_some_and(|s| s.later.contains(&k));
        if !matches!(at, At::Link(_)) && !later("mind") {
            if self.s.claude_is == Claude::Ready && at == At::Hello { return At::Link(Who::Claude) } // says that it is there
            if !self.has_mind() { return At::Mind }
        }
        if let Some(k) = self.missing() { return At::Allow(k) }
        if !self.s.loads.is_empty() && at != At::Ears { return At::Ears }
        At::Ready
    }
    fn step_on(&mut self) {
        if let Some(at) = self.setup.as_ref().map(|s| s.at) { let to = self.after(at); self.step_to(to) }
    }
    fn step_to(&mut self, to: At) {
        let (now, calm) = (self.now, self.calm);
        let Some(s) = &mut self.setup else { return };
        if s.next.is_some() || s.at == to { return }
        if !calm && s.at.parts(to) { (s.next, s.turned) = (Some(to), now) } else { self.arrive(to) }
        self.change();
    }
    fn arrive(&mut self, to: At) {
        let (now, turned) = (self.now, if self.calm { self.now - LETS_GO } else { self.now });
        if to == At::Over {
            self.setup = None;
            self.comes = now;
            self.end_setup();
            return self.focus_on(LINE, false);
        }
        let Some(s) = &mut self.setup else { return };
        if s.at.parts(to) { (s.turned, s.fresh) = (turned, true) }
        (s.at, s.next, s.done, s.says.0) = (to, None, None, String::new());
        let first = match to { At::Key => KEY, At::Mind => nth("mind", s.row), _ => MAIN };
        self.focus_on(first, false);
    }
    /// It does not come again by itself.
    fn end_setup(&mut self) {
        if std::mem::take(&mut self.s.setup) { self.call("set_up", Value::Null) }
    }
    fn put_off(&mut self, what: &'static str) {
        if let Some(s) = &mut self.setup { s.later.push(what) }
        self.step_on();
    }
    fn pick_mind(&mut self, who: Who) {
        match who {
            Who::Claude => self.call("claude_connect", Value::Null),
            Who::ChatGpt => self.call("sign_in", Value::Null),
            Who::OpenRouter if !self.s.cloud => return self.step_to(At::Key),
            Who::OpenRouter => {}
        }
        if who == Who::Claude { self.s.claude_is = Claude::Checking }
        self.step_to(At::Link(who));
    }
    /// A task began: whoever has said one at the last step is done with all of it.
    pub fn setup_sees_a_task(&mut self) {
        if self.setup.as_ref().is_some_and(|s| s.at == At::Ready) { self.end_setup() }
    }
    pub fn voice(&mut self, level: f32) {
        if let Some(s) = &mut self.setup { s.voice = s.voice.max(level.clamp(0.0, 1.0)); if s.at == At::Ready { self.change() } }
    }
    /// A finger on the shape itself, or on what lies around it.
    pub fn pokes(&mut self, x: f32, y: f32) {
        let calm = self.calm;
        let Some(s) = self.setup.as_mut().filter(|_| !calm) else { return };
        if s.at == At::Ears { s.liquid.push(x, 620.0) } else if s.figure != Figure::Row { s.body.poke(x, y) }
        self.change();
    }
    /// Steps that end by themselves.
    fn goes_on_alone(&mut self) {
        let Some((at, done)) = self.setup.as_ref().filter(|s| s.next.is_none()).map(|s| (s.at, s.done)) else { return };
        let is_done = match at {
            At::Link(Who::Claude) => self.s.claude_is == Claude::Ready,
            At::Link(Who::ChatGpt) => self.s.chatgpt.on,
            At::Link(Who::OpenRouter) => self.s.cloud,
            At::Allow(k) => if self.s.allowed.is_object() { self.s.allowed[k] == true && !(k == "screen" && self.s.screen_came) } else { self.s.problem != MIC_BLOCKED },
            At::Key if self.s.cloud => return self.step_to(At::Link(Who::OpenRouter)),
            At::Mind if self.has_mind() => return self.step_to(At::Link(if self.s.claude_is == Claude::Ready { Who::Claude } else if self.s.chatgpt.on { Who::ChatGpt } else { Who::OpenRouter })),
            At::Ears if self.s.loads.is_empty() => return self.step_on(),
            _ => false,
        };
        match done {
            _ if !is_done => if let Some(s) = &mut self.setup { s.done = None },
            None => {
                let now = self.now;
                if let Some(s) = &mut self.setup { s.done = Some(now) }
                self.wake(now + DONE);
            }
            Some(at) if self.now >= at + DONE => self.step_on(),
            Some(at) => self.wake(at + DONE),
        }
    }
}

// ---- what stands in it ----

const MAIN: Id = 41;
const SAYS: Id = 43;
const FACT: Type = Type::new(Face::Text, 17.0);
const ROW: Type = Type::new(Face::Strong, 25.0);
const QUIET: Type = Type::new(Face::Strong, 15.5);
/// Everything in a step but the shape: what it says, a fact, and what there is to press.
#[derive(Default)]
struct Words { says: String, fact: String, main: Option<(&'static str, fn(&mut App))>, quiet: Vec<(&'static str, fn(&mut App))>, wrong: bool }

impl App {
    fn setup_words(&self, at: At) -> Words {
        let s = &self.s;
        let done = self.setup.as_ref().is_some_and(|s| s.done.is_some());
        let mut w = Words::default();
        match at {
            At::Install => match &s.install {
                Some(Install::Failed(why)) => {
                    (w.says, w.fact, w.wrong) = ("Dive was not installed".into(), why.clone(), true);
                    w.main = Some(("Try again", |a| a.call("install", Value::Null)));
                }
                Some(Install::Done) => w.says = "Dive is installed".into(),
                _ => w.says = "Installing Dive".into(),
            },
            At::Hello => {
                w.says = "Say it, and it’s done".into();
                w.main = Some(("Set up Dive", |a| a.step_on()));
                w.quiet = vec![("Skip", |a| a.step_to(At::Over))];
            }
            At::Mind => {
                w.says = "Who should do the thinking?".into();
                w.quiet = vec![("Decide later", |a| a.put_off("mind"))];
            }
            At::Link(who) => {
                let name = match who { Who::Claude => "Claude", Who::ChatGpt => "ChatGPT", Who::OpenRouter => "OpenRouter" };
                let back: (&str, fn(&mut App)) = ("Back", |a| { a.call(if matches!(a.setup.as_ref().map(|s| s.at), Some(At::Link(Who::ChatGpt))) { "cancel_sign_in" } else { "claude_cancel" }, Value::Null); a.step_to(At::Mind) });
                let signs = |w: &mut Words| (w.says, w.fact) = (format!("Sign in to {name} in your browser"), "Dive goes on by itself once you are in.".into());
                let fails = |w: &mut Words, why: &str| (w.says, w.fact, w.wrong) = (format!("{name} is not connected"), why.into(), true);
                if done { w.says = format!("{name} is connected"); return w }
                w.quiet = vec![back];
                match (who, &s.claude_is) {
                    (Who::Claude, Claude::Installing(n)) => {
                        w.says = "Installing Claude Code".into();
                        w.fact = if *n >= 1_000_000 { format!("{} MB so far", n / 1_000_000) } else { "Dive gets it from Anthropic.".into() };
                    }
                    (Who::Claude, Claude::Signing) => { signs(&mut w); w.quiet.insert(0, ("Open the page again", |a| a.call("claude_page", Value::Null))) }
                    (Who::Claude, Claude::Failed(why)) => { fails(&mut w, why); w.main = Some(("Try again", |a| a.pick_mind(Who::Claude))) }
                    (Who::Claude, Claude::Out(_)) => { fails(&mut w, "The sign-in was not finished."); w.main = Some(("Try again", |a| a.pick_mind(Who::Claude))) }
                    (Who::Claude, _) => w.says = "Looking for Claude Code".into(),
                    (Who::ChatGpt, _) if !s.note("chatgpt").is_empty() && !s.chatgpt.busy => { fails(&mut w, &s.note("chatgpt")); w.main = Some(("Try again", |a| a.pick_mind(Who::ChatGpt))) }
                    _ => signs(&mut w),
                }
            }
            At::Key => {
                (w.says, w.fact) = ("Paste your OpenRouter key".into(), s.note("openrouter"));
                w.wrong = !w.fact.is_empty();
                w.main = Some(("Connect", |a| a.enter_in(KEY, Default::default())));
                w.quiet = vec![("Get a key", |a| a.call("browse", json!("key"))), ("Back", |a| a.step_to(At::Mind))];
            }
            At::Allow(k) => {
                let asked = self.setup.as_ref().is_some_and(|s| s.asked.contains(&k));
                let (says, fact, finished) = match k {
                    "microphone" => ("Let Dive hear you", "Your voice becomes text on this computer and stays here.", "Dive can hear you"),
                    "control" => ("Let Dive click and type", "Switch Dive on in the list that opens.", "Dive can click and type"),
                    _ => ("Let Dive see your screen", "Switch Dive on in the list that opens. It works after a restart.", "Dive can see your screen"),
                };
                if done { w.says = finished.into(); return w }
                // an entry of an older Dive shows on there and does not count
                let fact = match k {
                    "control" if MAC && asked => "Switch Dive on in the list. If it is on and nothing happens, remove it there with the minus button and open the list again.",
                    "screen" if MAC && asked => "Switch Dive on in the list, then restart it here. If that does not help, remove it there with the minus button and open the list again.",
                    _ => fact,
                };
                (w.says, w.fact) = (says.into(), here(fact).into_owned());
                w.main = Some(("Allow", |a| {
                    let Some(At::Allow(k)) = a.setup.as_ref().map(|s| s.at) else { return };
                    if let Some(s) = &mut a.setup { s.asked.push(k) }
                    a.s.screen_asked |= k == "screen";
                    if MAC || a.s.allowed.is_object() { a.call("allow", json!(k)) } else { a.call("allow_mic", Value::Null) }
                }));
                w.quiet = vec![("Not now", |a| if let Some(At::Allow(k)) = a.setup.as_ref().map(|s| s.at) { a.put_off(k) })];
                if k == "screen" && (asked || s.screen_came || s.screen_asked) {
                    let again = w.main.take();
                    w.main = Some(("Restart Dive", |a| a.call("restart", Value::Null)));
                    if s.screen_came { (w.says, w.fact) = ("One restart, and Dive sees your screen".into(), String::new()) } else if let Some((_, run)) = again.filter(|_| self.inner.0 >= 480.0) { w.quiet.insert(0, ("Open the list again", run)) }
                } else if asked { w.main = w.main.map(|(_, run)| ("Open it again", run)) }
            }
            At::Ears => {
                (w.says, w.fact) = (s.loads.split(':').next().unwrap_or("").to_string(), s.hint.clone());
                w.main = Some(("Type until then", |a| a.step_to(At::Over)));
            }
            At::Ready | At::Over => {
                let say = here("open Notepad");
                w.says = if s.set("mode") == "key" { format!("Hold {} and say “{say}”", title(s.set("talk_key"))) } else { format!("Say “{}, {say}”", s.first_wake()) };
                w.fact = if s.phase == "listening" && !s.text.is_empty() { format!("“{}”", s.text) } else if !s.problem.is_empty() { "Dive can’t open a microphone. Plug one in, or pick another in Settings.".into() } else if !self.has_mind() { "Pick who does the thinking in Settings, or only simple commands work.".into() } else { String::new() };
                w.wrong = !s.problem.is_empty();
                w.main = Some(("Done", |a| { a.end_setup(); a.set_open(false) }));
            }
        }
        w
    }
    /// All of the setup but the shape, which is drawn around it.
    pub fn setup_view(&mut self) -> Node {
        self.goes_on_alone();
        let now = self.now;
        if let Some(to) = self.setup.as_ref().and_then(|s| s.next.filter(|_| now >= s.turned + FILLS)) { self.arrive(to) }
        let Some(at) = self.setup.as_ref().map(|s| s.at) else { return self.window_view() };
        let (was, words) = (self.l, self.setup_words(at));
        self.l = at.look();
        let node = self.setup_node(at, words);
        self.l = was;
        node
    }
    fn setup_node(&mut self, at: At, words: Words) -> Node {
        let (l, (w, h), now) = (self.l, self.inner, self.now);
        let (left, tight) = (if w < 480.0 { 28.0 } else { 44.0 }, h < 520.0);
        // new words come up a little
        if let Some(s) = &mut self.setup && s.says.0 != words.says {
            let first = s.says.0.is_empty();
            s.says = (words.says.clone(), if first { s.turned } else { now });
        }
        let came = self.setup.as_ref().map_or(1.0, |s| if self.calm { 1.0 } else { EASE_OUT.at(((now - s.says.1) / 260.0).clamp(0.0, 1.0) as f32) });
        if came < 1.0 { self.moves() }
        let size = (w / 13.0).clamp(29.0, 41.0) * if tight { 0.88 } else { 1.0 };
        let mut says = Node::text(words.says.clone(), Type::new(Face::Strong, size).line(1.1), PRETTY, l.ink).named(SAYS, Role::Status, format!("{} {}", words.says, words.fact).trim().to_string());
        (says.alpha, says.dy) = (came, (1.0 - came) * 12.0);
        let mut kids = vec![];
        if at == At::Mind {
            kids.push(says);
            kids.push(self.minds(left, tight).margin(if tight { 10.0 } else { 26.0 }, 0.0, 0.0, 0.0));
        } else {
            if at == At::Ears {
                let part = self.setup.as_ref().map_or(0.0, |s| s.part);
                kids.push(Node::text(format!("{} %", (part * 100.0).round()), Type::new(Face::Strong, if tight { 76.0 } else { 128.0 }).line(1.0).tabular(), ONE, l.ink).margin(0.0, 0.0, 14.0, -4.0));
            }
            kids.push(says);
        }
        if !words.fact.is_empty() {
            let mut n = Node::text(words.fact.clone(), FACT, PRETTY, if at == At::Ears { l.ink } else { l.soft }).margin(12.0, 0.0, 0.0, 0.0);
            n.alpha = came;
            if words.wrong { n = n.named(nth("setup", "wrong"), Role::Alert, words.fact.clone()) }
            kids.push(n);
        }
        if at == At::Key { kids.push(Node::row(vec![self.field_box(KEY, "sk-or-…", "OpenRouter key", None).rest()]).margin(20.0, 0.0, 0.0, 0.0)) }
        let mut row = vec![];
        if let Some((name, run)) = words.main { row.push(self.setup_button(name, run)) }
        for (name, run) in &words.quiet { row.push(self.quiet_button(name, *run)) }
        if !row.is_empty() {
            // a quiet one alone stands with its words under the others
            let first = if words.main.is_none() { -12.0 } else { 0.0 };
            kids.push(Node::row(row).gap(8.0).high(52.0).margin(if tight { 12.0 } else { 26.0 }, 0.0, 0.0, first));
        } else if at != At::Mind { kids.push(Node::column(vec![]).high(if tight { 64.0 } else { 78.0 })) } // the words stay where they were
        let foot = if tight { 22.0 } else { 40.0 };
        let mut below = Node::column(kids).pad(0.0, left, foot, left);
        below.lay_out(&self.p, 0.0, 0.0, Some(w));
        let room = (h - GRIP - below.r.h).max(0.0);
        if let Some(s) = &mut self.setup { s.stage = Rect::new(left, GRIP, w - left * 2.0, room) }
        // the shape stands above the words, but the list of minds begins at the top
        let (above, under) = if at == At::Mind { (room.min(if tight { 0.0 } else { 18.0 }), 0.0) } else { (room, 0.0) };
        let close = self.setup_close();
        let top = Node::row(if MAC { vec![close, Node::column(vec![]).rest()] } else { vec![Node::column(vec![]).rest(), close] }).high(GRIP).pad(0.0, if MAC { left } else { 12.0 }, 0.0, 18.0);
        Node::column(vec![top, Node::column(vec![]).high(above), below, Node::column(vec![]).high(under)])
    }
    fn setup_button(&mut self, name: &'static str, run: fn(&mut App)) -> Node {
        let l = self.l;
        let k = self.ease(MAIN, "over", if self.is_hot(MAIN) { 1.0 } else { 0.0 }, 160.0, EASE_OUT);
        let n = Node::row(vec![Node::text(name, Type::new(Face::Strong, 17.0), ONE, l.on_main)]).middle().high(52.0).pad(0.0, 26.0, 0.0, 26.0).fill(l.main.mix(ORANGE, k * 0.16), 11.0);
        let mut n = self.button(n, MAIN, name, run);
        (n.size, n.focus) = (self.press(MAIN), self.ring(MAIN, ORANGE));
        n
    }
    fn quiet_button(&mut self, name: &'static str, run: fn(&mut App)) -> Node {
        let (l, id) = (self.l, nth("quiet", name));
        let k = self.ease(id, "over", if self.is_hot(id) { 1.0 } else { 0.0 }, 120.0, EASE_OUT);
        let n = Node::row(vec![Node::text(name, QUIET, ONE, l.ink)]).middle().high(44.0).pad(0.0, 12.0, 0.0, 12.0).fill(l.ink.alpha(0.1 * k), 9.0);
        let mut n = self.button(n, id, name, run);
        n.size = self.press(id);
        n
    }
    fn setup_close(&mut self) -> Node {
        if MAC { return self.close_button() }
        let (l, id) = (self.l, nth("form", "close"));
        let k = self.ease(id, "near", if self.is_hot(id) { 1.0 } else { 0.0 }, 120.0, EASE_OUT);
        let n = Node::row(vec![Node::icon("x-bold", 15.0, l.ink)]).middle().wide(36.0).high(36.0).fill(l.ink.alpha(0.1 * k), 9.0);
        let mut n = self.button(n, id, "Close", |a| a.set_open(false));
        n.hint = "Close".into();
        n
    }
    /// Three who can think, one under the other. The shape lies under the one that the mouse or the keyboard is on.
    fn minds(&mut self, left: f32, tight: bool) -> Node {
        let l = self.l;
        // they share what the headline and the last line leave
        let high = if tight { 50.0 } else { ((self.inner.1 - 316.0) / 3.0).clamp(64.0, 132.0) };
        let there = self.s.claude || self.s.claude_is == Claude::Out(true);
        let all = [(Who::Claude, "Claude", if there { "On your Claude plan" } else { "Your Claude plan. Dive installs Claude Code." }), (Who::ChatGpt, "ChatGPT", "On the plan you already have"), (Who::OpenRouter, "OpenRouter", "With an API key, paid for what you use")];
        for i in 0..all.len() {
            let id = nth("mind", i);
            if self.is_hot(id) || self.focus == id && self.focus_seen { if let Some(s) = &mut self.setup { s.row = i } }
        }
        let row = self.setup.as_ref().map_or(0, |s| s.row);
        let rows = all.into_iter().enumerate().map(|(i, (who, name, about))| {
            let id = nth("mind", i);
            let k = self.ease(id, "on", if i == row { 1.0 } else { 0.0 }, 200.0, EASE_OUT);
            let words = Node::column(vec![Node::text(name, if tight { Type::new(Face::Strong, 19.0) } else { ROW }, ONE, l.ink), Node::text(about, Type::new(Face::Text, if tight { 14.0 } else { 15.5 }), ALL, l.soft.mix(INK, k))]).rest();
            let mut go = Node::icon("arrow-up-bold", 22.0, INK.alpha(k));
            if let crate::boxes::Kind::Icon { turn, .. } = &mut go.kind { *turn = 90.0 }
            let n = Node::row(vec![words, go]).gap(12.0).at_least(high).pad(5.0, 22.0, 5.0, 22.0);
            let mut n = self.button(n, id, format!("{name}. {about}"), move |a| a.pick_mind(who));
            (n.radius, n.focus) = (18.0, None); // the shape is what shows where the keyboard is
            n
        }).collect();
        Node::column(rows).margin(0.0, 12.0 - left, 0.0, 12.0 - left)
    }
}

// ---- the shape in it ----

impl App {
    fn figure(&self, s: &Setup) -> Figure {
        if s.done.is_some() { return Figure::Check }
        match s.at {
            // it shows what it can do, one after the other
            At::Hello => {
                let t = self.now - s.turned;
                if self.calm || t < 1500.0 { return Figure::Dot }
                [Figure::Voice, Figure::Pointer, Figure::Eye, Figure::Check, Figure::Dot][((t - 1500.0) / 1900.0) as usize % 5]
            }
            At::Install => match self.s.install { Some(Install::Failed(_)) => Figure::Cross, Some(Install::Done) => Figure::Check, _ => Figure::Arrives },
            At::Mind => Figure::Row,
            At::Link(Who::Claude) => match &self.s.claude_is { Claude::Installing(_) => Figure::Arrives, Claude::Failed(_) | Claude::Out(_) => Figure::Cross, _ => Figure::Around },
            At::Link(Who::ChatGpt) if !self.s.note("chatgpt").is_empty() && !self.s.chatgpt.busy => Figure::Cross,
            At::Link(_) => Figure::Around,
            At::Allow("microphone") => Figure::Microphone,
            At::Allow("control") => Figure::Pointer,
            At::Allow(_) => Figure::Eye,
            At::Ready => Figure::Voice,
            At::Key | At::Ears | At::Over => Figure::Dot,
        }
    }
    /// Moves the shape on to this moment, once everything else has its place.
    pub fn setup_moves(&mut self) {
        let (now, calm, inner) = (self.now, self.calm, self.inner);
        let row = self.setup.as_ref().and_then(|s| self.find(nth("mind", s.row))).map(|n| n.0.r);
        let pressed = self.setup.as_ref().is_some_and(|s| self.is_down(nth("mind", s.row)));
        let mouse = self.mouse_at();
        let loads: String = self.s.loads.chars().filter(char::is_ascii_digit).collect();
        let to = loads.parse::<f32>().map(|p| (p / 100.0).min(1.0)).ok().or(self.s.loads.ends_with("ready").then_some(1.0));
        let part = self.setup.as_ref().map(|s| to.unwrap_or(s.part));
        let level = part.map_or(0.0, |p| self.ease(nth("setup", "ears"), "level", p, 700.0, SETTLE));
        let Some(mut s) = self.setup.take() else { return };
        let figure = self.figure(&s);
        if figure != s.figure { (s.figure, s.since) = (figure, now) }
        s.part = part.unwrap_or(0.0);
        let covers = s.covers(now);
        let t = if calm { 0.0 } else { (now / 1000.0) as f32 };
        // how large it is, and where: on the left above the words
        let r = (s.stage.h * 0.5 - 14.0).min(s.stage.w * 0.5).clamp(20.0, 176.0);
        let (x, y) = (s.stage.x + r, s.stage.y + s.stage.h / 2.0);
        s.voice *= 0.82;
        let eyes = |t: f32| { let b = t % 3.7; if calm || b > 0.24 { 1.0 } else { (b / 0.12 - 1.0).abs() } };
        s.lands = if let (Figure::Row, Some(q)) = (figure, row) { (q.x + q.w / 2.0, q.y + q.h / 2.0, q.h / 2.0) } else { (x, y, r) };
        // what stands still still hangs a little loose
        let (lean, y) = if calm || matches!(figure, Figure::Row | Figure::Voice | Figure::Around | Figure::Arrives) { (0.0, y) } else { (0.035 * (t * 1.25).sin(), y + 3.0 * (t * 1.9).sin()) };
        let hangs = |f: Form| morph::leaning(f, lean);
        let form: Form = match figure {
            _ if covers > 0.0 && s.next.is_none() => morph::placed(morph::dot(), s.lands.0, s.lands.1, s.lands.2),
            _ if s.next.is_some() => morph::placed(morph::dot(), s.body.middle.0, s.body.middle.1, s.body.half.min(r) * 0.9),
            Figure::Row => {
                let q = row.unwrap_or(s.stage).grow(if pressed { -3.0 } else { 0.0 });
                std::array::from_fn(|_| morph::block(q.x, q.y, q.w, q.h, 18.0))
            }
            Figure::Dot => morph::placed(morph::dot(), x, y, if s.at == At::Hello { r } else { r * 0.8 }),
            Figure::Voice => morph::placed(morph::voice(if s.at == At::Hello && !calm { 0.4 + 0.3 * (t * 3.1).sin() } else { s.voice }, t), x, y, r * 0.94),
            Figure::Pointer => morph::placed(hangs(morph::pointer()), x - r * 0.12, y, r * 0.92),
            Figure::Eye => morph::placed(hangs(morph::eye(eyes(t))), x + r * 0.06, y, r),
            Figure::Microphone => morph::placed(hangs(morph::microphone()), x - r * 0.22, y, r * 0.96),
            Figure::Check => morph::placed(hangs(morph::check()), x - r * 0.04, y, r),
            Figure::Cross => morph::placed(hangs(morph::cross()), x - r * 0.24, y, r),
            Figure::Arrives => morph::placed(morph::arrives(t / 1.3 % 1.0), x - r * 0.06, y, r),
            Figure::Around => morph::placed(morph::around(t * 2.3), x, y, r),
        };
        if std::mem::take(&mut s.fresh) { s.body.jump(&morph::placed(morph::dot(), s.lands.0, s.lands.1, s.lands.2), now) }
        if calm { s.body.jump(&form, now) } else {
            // under the words it only follows, elsewhere it leans to the mouse
            let near = mouse.filter(|_| figure != Figure::Row);
            s.body.go(&form, now, near, if figure == Figure::Dot { 3.4 } else { 0.0 });
        }
        let quick = mouse.zip(s.mouse).map_or(0.0, |(a, b)| (a.0 - b.0).hypot(a.1 - b.1));
        if s.at == At::Ears {
            let top = inner.1 * (1.0 - level.max(0.05));
            let top = top + (-40.0 - top) * covers;
            if !calm && let Some((mx, my)) = mouse.filter(|m| (m.1 - top).abs() < 90.0) { s.liquid.push(mx, quick * 9.0 * if my > top { 1.0 } else { -1.0 }) }
            s.liquid.go(top, now, calm);
        }
        s.mouse = mouse;
        let goes_on = s.voice > 0.02 || matches!(figure, Figure::Arrives | Figure::Around) || figure == Figure::Voice && s.at == At::Hello;
        let busy = covers > 0.0 || quick > 0.0 || now - s.since < 700.0 || !goes_on && s.body.restless() || s.at == At::Ears && s.liquid.restless();
        self.setup = Some(s);
        if !calm { if busy { self.moves() } else { self.wake(now + if goes_on { GOES_ON } else { BREATHES }) } }
    }
    /// The ground, the shape, the words, and over them the shape while it fills the window.
    pub fn draw_setup(&self, c: &Canvas, shape: Rect, round: f32) {
        let (Some(s), Some(root)) = (&self.setup, &self.root) else { return c.fill(shape, round, ORANGE) };
        let (l, k) = (s.at.look(), self.unfolded());
        // folding away it is all orange before it is small
        let covers = s.covers(self.now).max(if self.open { 0.0 } else { SETTLE.at(((1.0 - k) / 0.18).min(1.0)) });
        if covers >= 1.0 { return c.fill(shape, round, ORANGE) }
        c.fill(shape, round, l.ground);
        c.inside(shape, round, |c| {
            if s.at == At::Ears { s.liquid.draw(c, self.inner) } else {
                s.body.draw(c, ORANGE);
                if s.figure == Figure::Eye { self.pupil(c, s, l.ground) }
            }
            root.draw_on(c);
            if covers > 0.0 && (s.at != At::Ears || !self.open) {
                // on its way out it begins inside of the shape, and has left it a moment later
                let (x, y, r) = if s.next.is_some() || !self.open { (s.body.middle.0, s.body.middle.1, s.body.half * (covers * 7.0).min(1.0)) } else { s.lands };
                let to = |a: f32, b: f32| a + (b - a) * covers;
                let q = Rect::new(to(x - r, shape.x), to(y - r, shape.y), to(r * 2.0, shape.w), to(r * 2.0, shape.h));
                let k = covers * covers * covers;
                c.fill(q, q.w.min(q.h) / 2.0 * (1.0 - k) + round * k, ORANGE);
            }
        });
    }
    /// It looks where the mouse is.
    fn pupil(&self, c: &Canvas, s: &Setup, ground: Color) {
        let k = if self.calm { 1.0 } else { SETTLE.at(((self.now - s.since - 160.0) / 380.0).clamp(0.0, 1.0) as f32) };
        let ((x, y), r) = (s.body.middle, s.body.half / 1.1);
        let open = (s.body.high() / (r * 0.68)).clamp(0.0, 1.0);
        let (dx, dy) = match s.mouse {
            Some((mx, my)) => { let (dx, dy) = (mx - x, my - y); let far = dx.hypot(dy).max(1.0); let by = (far / 260.0).min(1.0) * r * 0.24 / far; (dx * by, dy * by * 0.6) }
            None => { let t = if self.calm { 0.0 } else { (self.now / 1000.0) as f32 }; (r * 0.2 * (t * TAU / 5.2).sin(), 0.0) }
        };
        let (a, b) = (r * 0.42 * k, r * 0.2 * k);
        c.oval(x + dx, y + dy, a, a * open, ground);
        c.oval(x + dx * 1.3, y + dy * 1.3, b, b * open, ORANGE);
    }
}

// ---- what fills up ----

const DROPS: usize = 72;
/// The top of a liquid: each piece hangs on its neighbors.
struct Liquid { y: [f32; DROPS], v: [f32; DROPS], top: f32, time: f64, pushed: Vec<(f32, f32)>, wide: f32, sway: f32 }
impl Default for Liquid {
    fn default() -> Liquid { Liquid { y: [0.0; DROPS], v: [0.0; DROPS], top: 0.0, time: 0.0, pushed: vec![], wide: SIZE.0, sway: 0.0 } }
}
impl Liquid {
    fn push(&mut self, x: f32, by: f32) { self.pushed.push((x, by.clamp(-900.0, 900.0))) }
    fn go(&mut self, top: f32, now: f64, calm: bool) {
        let mut left = ((now - self.time) / 1000.0).clamp(0.0, 0.05) as f32;
        (self.top, self.time) = (top, now);
        if calm { self.y = [0.0; DROPS]; return }
        self.sway = (now / 1000.0) as f32;
        for (x, by) in std::mem::take(&mut self.pushed) {
            for (i, v) in self.v.iter_mut().enumerate() {
                let far = (i as f32 / (DROPS - 1) as f32 * self.wide - x) / 34.0;
                *v += by * (-far * far).exp();
            }
        }
        while left > 0.0 {
            let dt = left.min(0.004);
            left -= dt;
            let y = self.y;
            for (i, v) in self.v.iter_mut().enumerate() {
                let (a, b) = (y[i.saturating_sub(1)], y[(i + 1).min(DROPS - 1)]);
                *v += ((a + b - 2.0 * y[i]) * 2600.0 - y[i] * 24.0 - *v * 2.2) * dt;
            }
            for (y, v) in self.y.iter_mut().zip(&self.v) { *y = (*y + v * dt).clamp(-46.0, 46.0) }
        }
    }
    fn restless(&self) -> bool { self.v.iter().any(|v| v.abs() > 4.0) }
    fn draw(&self, c: &Canvas, (w, h): (f32, f32)) {
        let at = |i: usize| {
            let x = i as f32 / (DROPS - 1) as f32;
            let sway = if self.sway == 0.0 { 0.0 } else { (x * 7.0 + self.sway * 1.5).sin() * 5.0 + (x * 12.0 - self.sway * 1.1).sin() * 2.6 };
            (x * w, self.top + self.y[i] + sway)
        };
        if let Ok(g) = c.p.path(true, |p| {
            p.start(0.0, h + 1.0);
            (0..DROPS).for_each(|i| { let (x, y) = at(i); p.line(x, y) });
            p.line(w, h + 1.0);
            p.close();
        }) { c.shape(&g, ORANGE) }
    }
}
