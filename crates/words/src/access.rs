//! Working the PC by voice alone: what "click 12", "scroll down", "hold shift" or "delete the last three words" ask for. No model and no network.
//!
//! A sentence is a command only when every word of it fits one of the lines in `RULES`. Words that sound like the right one ("show numb hers",
//! "scroll dawn", "click ate") are taken too, when the sentence is short and exactly one command is that close. Everything else is None, and
//! goes the way of any other sentence.
use std::collections::HashSet;
use std::sync::LazyLock;

use crate::plain::{below_hundred, whole};
use crate::wake::{like, sound};

/// Across and down, each -1, 0 or 1.
pub type Way = (i32, i32);

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum By {
    Bit,
    Step,
    Lot,
    /// pixels for the mouse, turns for scrolling
    Exactly(u32),
}
#[derive(Clone, Debug, PartialEq)]
pub enum At {
    /// where the mouse is
    Here,
    Number(u32),
    Named(String),
    /// a share of the screen, across and down, in hundredths
    Spot(u32, u32),
}
#[derive(Clone, Debug, PartialEq)]
pub enum Where {
    Window,
    Taskbar,
    Screen(u32),
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Unit {
    Letter,
    Word,
    Line,
    Sentence,
    Paragraph,
    All,
}
/// What to do with a window.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Frame {
    Minimise,
    Maximise,
    Restore,
    Close,
}
/// Which words of what was dictated.
#[derive(Clone, Debug, PartialEq)]
pub enum Part {
    /// what was said last, or what is selected
    That,
    Last(u32, Unit),
    Next(u32, Unit),
    /// the sentence, line or word the cursor is in
    This(Unit),
    Words(String),
    Between(String, String),
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Case {
    Capital,
    Upper,
    Lower,
}
#[derive(Clone, Debug, PartialEq)]
pub enum Edit {
    Scratch(Part),
    Select(Part),
    Unselect,
    Replace(String, String),
    /// offers other spellings, with numbers
    Correct(Part),
    Case(Case, Part),
    /// ctrl+b and its like
    Mark(&'static str, Part),
    Start(Unit),
    End(Unit),
    Before(String),
    After(String),
    /// to the right when more than 0
    Step(i32, Unit),
    NoSpace,
    /// everything in capitals until it is switched off
    Caps(bool),
}
#[derive(Clone, Debug, PartialEq)]
pub enum Do {
    HandsFree(bool),
    Sleep,
    Wake,
    Help,
    /// Dive's own window with the past and the settings: open, or not any more
    Menu(bool),
    Numbers(Where),
    /// the numbers that did not fit at first
    More,
    Hide,
    /// a number alone: click it, zoom into it, or take that spelling
    Pick(u32),
    Click { at: At, button: &'static str, times: u32, with: Option<&'static str> },
    Open(u32),
    Hover(At),
    Drag { from: At, to: At },
    Set(At, u32),
    Grid(Option<u32>),
    Mark(At),
    DragHere,
    Back,
    Move(Way, By),
    Moving(Way),
    Hold(&'static str, At),
    LetGo(At),
    Scroll { way: Way, by: By, at: At },
    Scrolling { way: Way, at: At },
    /// to that end of the page
    ScrollTo(Way, At),
    /// more of the last move or scrolling
    Further(By),
    KeepGoing,
    Faster,
    Slower,
    Stop,
    Press(String, u32),
    HoldKeys(String),
    LetGoKeys(String),
    Switch(String),
    NextWindow(bool),
    Window(Frame, Option<String>),
    Snap(Way),
    Volume(u32),
    Again(u32),
    Undo(u32),
    Dictate(bool),
    Type(String),
    /// letter by letter from now on, or not any more
    Spelling(bool),
    /// the last word comes again, letter by letter
    SpellThat,
    Spell(String),
    Edit(Edit),
}

/// What is on show and going on while they speak.
#[derive(Clone, Debug, Default)]
pub struct Around {
    /// the largest number on show, 0 without any
    pub numbers: u32,
    pub grid: bool,
    /// the mouse moves or a page scrolls until "stop"
    pub going: bool,
    /// a mouse button or a key is held down
    pub held: bool,
    /// they moved the mouse or scrolled a moment ago, so "a bit more" means that
    pub moved: bool,
    /// the mouse was put where it is on purpose, by voice or by hand, so "click" alone is all they mean
    pub pointing: bool,
    pub dictating: bool,
    pub spelling: bool,
    pub asleep: bool,
    /// what Dive typed where the cursor is, as long as nobody else touched it
    pub typed: String,
    /// names of what can be clicked, and titles of the open windows, as plain::plain() writes them
    pub names: Vec<String>,
    pub windows: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Reading {
    /// in the order they were said. Empty when it is no command, or not a whole one
    pub acts: Vec<Do>,
    /// the words may go on and then mean something else
    pub more: bool,
}
impl Reading {
    /// The beginning of a command that needs more words: "drag 3".
    pub fn begun(&self) -> bool {
        self.acts.is_empty() && self.more
    }
}

// --- the lines -------------------------------------------------------------------------------------------------------------------
// (a|b): one of them. [a]: may be left out. <..>: a number, a direction, a key and so on, see Slot. "the" may stand anywhere.

const LEFT: Way = (-1, 0);
const RIGHT: Way = (1, 0);
const UP: Way = (0, -1);
const DOWN: Way = (0, 1);

// when a line counts: always, or only while one of these is so
const NUMBERS: u8 = 1;
const GRID: u8 = 2;
const GOING: u8 = 4;
const HELD: u8 = 8;
const MOVED: u8 = 16;
const TEXT: u8 = 32;
const SPELLING: u8 = 64;
const ASLEEP: u8 = 128;
const SHOWN: u8 = NUMBERS | GRID;

type Make = fn(&Got) -> Option<Do>;
/// When it counts, whether also while they dictate, how it is said, and what it means.
type Line = (u8, bool, &'static str, Make);

fn key(k: &str) -> Option<Do> {
    Some(Do::Press(k.into(), 1))
}
fn click(g: &Got, button: &'static str, times: u32) -> Option<Do> {
    Some(Do::Click { at: g.at(0), button, times: times * g.times(), with: None })
}
fn edit(e: Edit) -> Option<Do> {
    Some(Do::Edit(e))
}

const LINES: &[Line] = &[
    // hands-free mode
    (0, true, "[turn|switch] hands free [mode] on", |_| Some(Do::HandsFree(true))),
    (0, true, "(turn on|switch on|start|enable|enter|activate) hands free [mode]", |_| Some(Do::HandsFree(true))),
    (0, false, "hands free [mode]", |_| Some(Do::HandsFree(true))),
    (0, true, "[turn|switch] hands free [mode] off", |_| Some(Do::HandsFree(false))),
    (0, true, "(turn off|switch off|stop|end|disable|exit|leave|quit) hands free [mode]", |_| Some(Do::HandsFree(false))),
    (0, true, "(go to sleep|go sleep|sleep mode|stop listening [in] [on] [to] [me|us|this|that|it|here|now] [for now]|dont listen [to me]|(turn off|switch off|mute) [my] (microphone|mic))", |_| Some(Do::Sleep)),
    (ASLEEP, true, "(wake up|wake|start listening|listen [to me]|im back|unmute|(turn on|switch on|unmute) [my] (microphone|mic))", |_| Some(Do::Wake)),
    (0, false, "(wake up|start listening)", |_| Some(Do::Wake)),
    (0, true, "(what can i (say|do)|what do i say|show [me] [all] [my] commands|what are [my] commands|list [all] commands|voice commands)", |_| Some(Do::Help)),
    (0, false, "(help|help me|commands)", |_| Some(Do::Help)),
    // "open settings" alone means those of the system or of an app
    (0, true, "(open|show [me]|bring up|pull up|go to) (your|dives|dive) [own] (settings|menu|window|panel|history|options|preferences)", |_| Some(Do::Menu(true))),
    (0, true, "(close|hide|shut|dismiss|get rid of|put away|minimise|minimize) (your|dives|dive) [own] (settings|menu|window|panel|history|options|preferences)", |_| Some(Do::Menu(false))),
    // numbers
    (0, true, "(show|display|give|put up|bring up|turn on) [me] [all] [of] [my] (numbers|labels) [here|everywhere|on everything|on [my] screen|on [this] window|again]", |_| Some(Do::Numbers(Where::Window))),
    (0, false, "(numbers|numbers on|number everything|number [this] (window|screen|buttons|page))", |_| Some(Do::Numbers(Where::Window))),
    (0, true, "(show [me] [all] numbers (on|for|in)|number) [my] (taskbar|task bar)", |_| Some(Do::Numbers(Where::Taskbar))),
    (0, true, "(show [me] [all] numbers (on|for)|number) (screen|monitor|display) [number] <num>", |g| Some(Do::Numbers(Where::Screen(g.num(0))))),
    (0, true, "show [me] [all] numbers on [my] (other|second) (screen|monitor)", |_| Some(Do::Numbers(Where::Screen(2)))),
    (NUMBERS, true, "([show] [me] more numbers|(next|other|rest of) numbers|show [me] (more|others|rest))", |_| Some(Do::More)),
    (0, true, "(hide|remove|clear|close|turn off|take away|get rid of|lose) [all] [these|those|my] (numbers|grid|labels)", |_| Some(Do::Hide)),
    (SHOWN, true, "(numbers off|grid off|no numbers|no grid|hide [it|them|that|this|all]|cancel [it|that]|never mind|dismiss)", |_| Some(Do::Hide)),
    (SHOWN, true, "[number] <pick>", |g| Some(Do::Pick(g.num(0)))),
    // one that is not there gets an answer, too
    (NUMBERS, false, "[number] <num>", |g| (g.num(0) > 0).then(|| Do::Pick(g.num(0)))),
    (SHOWN, true, "(choose|pick|take|zoom into|zoom in on|go to) [number] <pick>", |g| Some(Do::Pick(g.num(0)))),
    (NUMBERS, true, "open [number] <pick>", |g| Some(Do::Open(g.num(0)))),
    // the mouse
    (0, true, "(left click|click on|tap on|press on|click|tap|push) [on] [number] <pick> [<times>]", |g| click(g, "left", 1)),
    (NUMBERS, true, "(select|press|hit) number <pick>", |g| click(g, "left", 1)),
    (0, true, "(double click|double tap) [on] [number] <pick>", |g| click(g, "left", 2)),
    (0, true, "triple click [on] [number] <pick>", |g| click(g, "left", 3)),
    (0, true, "right click [on] [number] <pick>", |g| click(g, "right", 1)),
    (0, true, "middle click [on] [number] <pick>", |g| click(g, "middle", 1)),
    (0, true, "(control|shift|alt) click [on] [number] <pick>", |g| with(g, At::Number(g.num(0)))),
    (0, false, "(click|left click|tap) [here|there|now|it|mouse] [<times>]", |g| Some(Do::Click { at: At::Here, button: "left", times: g.times(), with: None })),
    (0, false, "(double click|double tap) [here|there|now|it]", |_| Some(Do::Click { at: At::Here, button: "left", times: 2, with: None })),
    (0, false, "triple click [here|there|now|it]", |_| Some(Do::Click { at: At::Here, button: "left", times: 3, with: None })),
    (0, false, "right click [here|there|now|it]", |_| Some(Do::Click { at: At::Here, button: "right", times: 1, with: None })),
    (0, false, "middle click [here|there|now|it]", |_| Some(Do::Click { at: At::Here, button: "middle", times: 1, with: None })),
    (0, false, "(control|shift|alt) click [here|there|now|it]", |g| with(g, At::Here)),
    (0, false, "(left click|click on|tap on|press on|click|tap|push) [on] <name> [button|link|tab|icon]", |g| click(g, "left", 1)),
    (0, false, "(double click|double tap) [on] <name> [button|link|tab|icon]", |g| click(g, "left", 2)),
    (0, false, "triple click [on] <name>", |g| click(g, "left", 3)),
    (0, false, "right click [on] <name> [button|link|tab|icon]", |g| click(g, "right", 1)),
    (0, false, "middle click [on] <name> [button|link|tab|icon]", |g| click(g, "middle", 1)),
    (0, false, "(control|shift|alt) click [on] <name>", |g| with(g, g.at(0))),
    (0, true, "(hover over|hover on|hover|point at|point to|(move|put|bring|take) [my] (mouse|pointer|cursor) (to|on|over|onto)|mouse to) [number] <pick>", |g| Some(Do::Hover(g.at(0)))),
    (0, false, "(move|put|bring|take) [my] (mouse|pointer|cursor) (to|in|into|on) <spot> [of] [my] [screen]", |g| Some(Do::Hover(g.at(0)))),
    (0, true, "(drag|move|pull) [from] [number] <pick> (to|onto|on to|over to|on|into|and drop [it] on|and drop [it] onto) [number] <pick>", |g| Some(Do::Drag { from: g.at(0), to: g.at(1) })),
    (NUMBERS, true, "drag [from] [number] <tens to> [number] <pick>", |g| Some(Do::Drag { from: g.at(0), to: g.at(1) })),
    (0, true, "(drag to|drag it to|drag that to|drag it onto|drag onto|drag it|drag that) [number] <pick>", |g| Some(Do::Drag { from: At::Here, to: g.at(0) })),
    (0, false, "drag [from] <name> (to|onto|on to|over to|into) (<pick>|<name>)", |g| Some(Do::Drag { from: g.at(0), to: g.at(1) })),
    (0, false, "drag [from] [number] <pick> (to|onto|on to|over to|into) <name>", |g| Some(Do::Drag { from: g.at(0), to: g.at(1) })),
    (0, true, "(drag|drop|drag it|drag that|drag to|drop it|drop that|drag it to) here", |_| Some(Do::DragHere)),
    (GRID, true, "(drag|drop|drop it)", |_| Some(Do::DragHere)),
    (0, false, "set [number] <pick> to <num> [percent]", |g| Some(Do::Set(g.at(0), g.num(1)))),
    (0, false, "(move|nudge|push|shift) [my] (mouse|pointer|cursor) [to] <way> [by] [<by>]", |g| Some(Do::Move(g.way(), g.by()))),
    (0, false, "(move|nudge|push|shift) [my] (mouse|pointer|cursor) <by> [to] <way>", |g| Some(Do::Move(g.way(), g.by()))),
    (0, false, "(mouse|pointer) <way> [by] [<by>]", |g| Some(Do::Move(g.way(), g.by()))),
    (0, false, "(hover over|hover on|hover|(move|put|bring|take) [my] (mouse|pointer|cursor) (to|on|over|onto)) <name>", |g| Some(Do::Hover(g.at(0)))),
    (0, false, "(start|keep|keep on|begin) moving [my] [mouse|pointer|cursor] [to] <way> [slowly]", |g| Some(Do::Moving(g.way()))),
    (0, false, "(keep|keep on) moving [my] mouse", |_| Some(Do::KeepGoing)),
    (0, false, "move [my] (mouse|pointer|cursor) [to] <way> (until i say stop|until i stop you|slowly|and keep going)", |g| Some(Do::Moving(g.way()))),
    (MOVED | GOING, false, "(keep going|dont stop|carry on|go on)", |_| Some(Do::KeepGoing)),
    (MOVED, false, "([a] (bit|little) (more|further)|[a] little bit more|slightly more)", |_| Some(Do::Further(By::Bit))),
    (MOVED, false, "(more|further|some more|keep on)", |_| Some(Do::Further(By::Step))),
    (MOVED, false, "(a lot more|much more|a lot further|much further)", |_| Some(Do::Further(By::Lot))),
    (MOVED | GOING, false, "[now] [go] [to] <way> [<by>]", |g| Some(if g.has_by() { Do::Move(g.way(), g.by()) } else { Do::Moving(g.way()) })),
    (GOING, true, "([go|a bit|a little|much|even|move|scroll] (faster|quicker)|speed up|hurry up)", |_| Some(Do::Faster)),
    (GOING, true, "([go|a bit|a little|much|even|move|scroll] slower|slow down|[more] slowly|not so fast)", |_| Some(Do::Slower)),
    (GOING | HELD, true, "(stop|stop (moving|scrolling|it|that|here|there|now|holding) [mouse]|stop stop [stop]|halt|freeze|enough|thats enough|thats it|whoa)", |_| Some(Do::Stop)),
    (0, false, "(stop scrolling|stop moving [my] [mouse])", |_| Some(Do::Stop)),
    (0, false, "(hold|hold down|press and hold|click and hold|keep holding|grab) [my] [left] (mouse|mouse button|left button|button) [down]", |_| Some(Do::Hold("left", At::Here))),
    (0, false, "(hold|hold down|press and hold|click and hold) [my] right (mouse|mouse button|button) [down]", |_| Some(Do::Hold("right", At::Here))),
    (0, false, "(click and hold|mouse down)", |_| Some(Do::Hold("left", At::Here))),
    (NUMBERS, false, "(hold|hold on to|grab|click and hold|pick up) [number] <pick>", |g| Some(Do::Hold("left", g.at(0)))),
    (0, false, "(let go|let go of (it|[my] mouse [button]|[my] button|everything)|release|release (it|everything|all keys|all|[my] mouse [button]|[my] button)|let it go|mouse up)", |_| Some(Do::LetGo(At::Here))),
    (HELD, false, "(drop|drop it|drop that|let go here|drop here|drop it here)", |_| Some(Do::LetGo(At::Here))),
    (HELD, false, "(drop [it|that] (on|onto|at|in)|let go on|let go at) [number] <pick>", |g| Some(Do::LetGo(g.at(0)))),
    // the grid
    (0, true, "[show|display|give|put up|bring up|open] [me] [a|mouse] grid [on|again|here]", |_| Some(Do::Grid(None))),
    (0, true, "[show|display|give|put up|bring up|open] [me] [a|mouse] grid (on|for) (screen|monitor|display) [number] <num>", |g| Some(Do::Grid(Some(g.num(0))))),
    (0, true, "[show|display|give|put up|bring up|open] [me] [a|mouse] grid on [my] (other|second|next) (screen|monitor|display)", |_| Some(Do::Grid(Some(0)))),
    (GRID, true, "(mark|mark (it|this|that|here|there|this spot|spot)|drag from here|start here)", |_| Some(Do::Mark(At::Here))),
    (0, false, "(mark (here|there|this spot|this place)|drag from here)", |_| Some(Do::Mark(At::Here))),
    (SHOWN, true, "mark [number] <pick>", |g| Some(Do::Mark(g.at(0)))),
    (GRID, true, "(back|go back|zoom out|step back|undo [that]|one back)", |_| Some(Do::Back)),
    // scrolling

    (0, false, "(scroll|go|page|move) (up|down) (a page|one page)", |g| key(if g.said("up") { "pageup" } else { "pagedown" })),
    (0, false, "page (up|down) [<times>]", |g| Some(Do::Press(if g.said("up") { "pageup" } else { "pagedown" }.into(), g.times()))),
    (0, false, "scroll (up|down) <num> (page|pages|screens)", |g| Some(Do::Press(if g.said("up") { "pageup" } else { "pagedown" }.into(), g.num(0)))),
    (0, false, "(next page|previous page)", |g| key(if g.said("previous") { "pageup" } else { "pagedown" })),
    (0, true, "scroll [to] <side way> [<by>] [again]", |g| scroll(g.way(), g.by(), At::Here)),
    (NUMBERS, false, "scroll [number] <pick> <side way> [<by>]", |g| scroll(g.way(), g.by(), g.at(0))),
    (0, false, "scroll <side way> [by] <num> [times|lines|notches|clicks]", |g| scroll(g.way(), By::Exactly(if g.said("lines") || g.said("notches") || g.said("clicks") { g.num(0) } else { 3 * g.num(0) }), At::Here)), // three notches each time
    (0, false, "scroll <by> [to] <side way>", |g| scroll(g.way(), g.by(), At::Here)),
    (0, false, "scroll [to] <side way> [<by>] (in|inside|on|over|at) [number] <pick>", |g| scroll(g.way(), g.by(), g.at(0))),
    (0, false, "scroll (in|inside) [number] <pick> [to] <side way> [<by>]", |g| scroll(g.way(), g.by(), g.at(0))),
    (0, false, "(start|keep|keep on|begin) scrolling [to] <side way> [slowly]", |g| Some(Do::Scrolling { way: g.way(), at: At::Here })),
    (MOVED | GOING, false, "(keep|keep on) scrolling", |_| Some(Do::KeepGoing)),
    (0, false, "(start|keep|keep on|begin) scrolling [to] <side way> (in|inside|on) [number] <pick>", |g| Some(Do::Scrolling { way: g.way(), at: g.at(0) })),
    (0, false, "(scroll|auto scroll) [to] <side way> (until i say stop|until i stop you|slowly|and keep going|non stop)", |g| Some(Do::Scrolling { way: g.way(), at: At::Here })),
    (0, false, "auto scroll [<side way>]", |g| Some(Do::Scrolling { way: g.way_or(DOWN), at: At::Here })),
    (0, false, "(scroll|go|jump|scroll back|go back|go all [the] way|scroll all [the] way) (to|up to|down to) [very] <end>", |g| Some(Do::ScrollTo(g.way(), At::Here))),
    (0, false, "(scroll|go) all [the] way <side way>", |g| Some(Do::ScrollTo(g.way(), At::Here))),
    (0, false, "scroll [number] <pick> (to|up to|down to) [very] <end>", |g| Some(Do::ScrollTo(g.way(), g.at(0)))),
    // keys
    (0, true, "(press|hit|push|tap) [on] [key|keys|letter] <keys> [key|keys] [<times>]", |g| Some(Do::Press(g.keys(), g.times()))),
    (0, true, "(press|hit|push) [on] <nav keys> <num>", |g| Some(Do::Press(g.keys(), g.num(0)))),
    (0, false, "<bare keys> [key] [<times>]", |g| Some(Do::Press(g.keys(), g.times()))),
    (0, true, "(hold|hold down|press and hold|keep holding|press and hold down) [key] <hold keys> [key] [down]", |g| Some(Do::HoldKeys(g.keys()))),
    (0, true, "(release|let go of|let go) [key] <keys> [key]", |g| Some(Do::LetGoKeys(g.keys()))),
    // windows
    (0, false, "(next window|other window|switch windows|switch window|change window|(switch|go|change) to [my] (next|other) window)", |_| Some(Do::NextWindow(true))),
    (0, false, "(previous window|last window|(switch|go) back to [my] (last|previous|other) window|(switch|go|change) to [my] (previous|last) window)", |_| Some(Do::NextWindow(false))),
    (0, false, "(minimise|minimize) [this|that|it|current] [window]", |_| Some(Do::Window(Frame::Minimise, None))),
    (0, false, "hide [this|that|current] window", |_| Some(Do::Window(Frame::Minimise, None))),
    (0, false, "(maximise|maximize) [this|that|it|current] [window]", |_| Some(Do::Window(Frame::Maximise, None))),
    (0, false, "make [this|that|it|window] [window] (full size|bigger|full screen|as big as possible)", |_| Some(Do::Window(Frame::Maximise, None))),
    (0, false, "restore [this|that|it|current] [window]", |_| Some(Do::Window(Frame::Restore, None))),
    (0, false, "(unmaximise|unmaximize|make [this|that|it|window] [window] smaller) [window]", |_| Some(Do::Window(Frame::Restore, None))),
    (0, false, "(close|shut|quit|exit) [this|that|current] (window|app|program)", |_| Some(Do::Window(Frame::Close, None))),
    (0, false, "(minimise|minimize) <window> [window]", |g| Some(Do::Window(Frame::Minimise, Some(g.name(0))))),
    (0, false, "(maximise|maximize) <window> [window]", |g| Some(Do::Window(Frame::Maximise, Some(g.name(0))))),
    (0, false, "restore <window> [window]", |g| Some(Do::Window(Frame::Restore, Some(g.name(0))))),
    (0, false, "(close|quit) <window> [window]", |g| Some(Do::Window(Frame::Close, Some(g.name(0))))),
    (0, false, "(snap|move|put|dock) [this|that|it|window] [window] [to|on|in] [my] <way> [side|half|corner] [of] [my] [screen]", |g| if g.said("snap") || g.said("window") || g.said("dock") { Some(Do::Snap(g.way())) } else { None }),
    (0, false, "(move|send) [this|that|it] [window] to [my] (other|next|second) (screen|monitor|display)", |_| key("win+shift+right")),
    (0, false, "(switch|change|jump|go|go back|switch back) to [my] <window> [window]", |g| Some(Do::Switch(g.name(0)))),
    (0, false, "(bring up|show|show me|focus on|focus|activate) [my] <window> [window]", |g| Some(Do::Switch(g.name(0)))),
    (0, false, "(show|show me|go to) [my] desktop", |_| key("win+d")),
    (0, false, "(minimise|minimize|hide) (everything|all|all [my] windows)", |_| key("win+d")),
    (0, false, "([show|open] task view|(show|show me|list) [all] [my] [open] windows|show [task] switcher)", |_| key("win+tab")),
    (0, false, "([open|show] start menu|open start|press start)", |_| key("win")),
    (0, false, "(show|open|hide|close) [on screen] keyboard", |_| key("ctrl+win+o")),
    (0, false, "([open|show] task manager)", |_| key("ctrl+shift+esc")),
    (0, false, "(show|open) [my] notifications", |_| key("win+n")),
    (0, false, "(show|open) quick settings", |_| key("win+a")),
    // sound
    (0, false, "(volume up|louder|turn it up|turn [my] (volume|sound|music) up|turn up [my] (volume|sound|music)) [<by>]", |g| Some(Do::Press("volumeup".into(), loud(g)))),
    (0, false, "(volume down|quieter|softer|turn it down|turn [my] (volume|sound|music) down|turn down [my] (volume|sound|music)) [<by>]", |g| Some(Do::Press("volumedown".into(), loud(g)))),
    (0, false, "([set|turn] [my] volume to|volume) <num> [percent]", |g| Some(Do::Volume(g.num(0).min(100)))),
    (0, false, "(mute|unmute|mute (it|[my] (sound|volume|computer))|unmute (it|[my] (sound|volume|computer)))", |_| key("mute")),
    (0, false, "(play|pause|play pause|resume|unpause|(play|pause|stop|resume) (it|[my|this] (music|video|song|movie|film|playback|podcast)))", |_| key("playpause")),
    (0, false, "(next|skip [this|to next]) (track|song|video)", |_| key("nexttrack")),
    (0, false, "(previous|last|go back a) (track|song|video)", |_| key("prevtrack")),
    // what most apps know
    (0, false, "[open] [a] new tab", |_| key("ctrl+t")),
    (0, false, "close [this|that|current] tab", |_| key("ctrl+w")),
    (0, false, "(reopen|bring back) [last|closed|that] [closed] tab", |_| key("ctrl+shift+t")),
    (0, false, "([go to] next tab|(switch|change) tab)", |_| key("ctrl+tab")),
    (0, false, "([go to] previous tab|last tab)", |_| key("ctrl+shift+tab")),
    (0, false, "[open] [a] new window", |_| key("ctrl+n")),
    (0, false, "(refresh|reload) [this|it] [page]", |_| key("f5")),
    (0, false, "(go back|back|go back a page|go back one page|previous page)", |_| key("alt+left")),
    (0, false, "(go forward|forward|go forward a page)", |_| key("alt+right")),
    (0, false, "([go to] address bar|click address bar)", |_| key("ctrl+l")),
    (0, false, "(full screen|exit full screen|toggle full screen|leave full screen)", |_| key("f11")),
    (0, false, "zoom in [<by>]", |_| key("ctrl+plus")),
    (0, false, "zoom out [<by>]", |_| key("ctrl+minus")),
    (0, false, "(reset zoom|normal zoom|actual size)", |_| key("ctrl+0")),
    (0, true, "(copy (that|it|this)|copy selection)", |_| key("ctrl+c")),
    (0, false, "copy", |_| key("ctrl+c")),
    (0, false, "select (all|everything)", |_| key("ctrl+a")),
    (0, true, "(cut (that|it|this)|cut selection)", |_| key("ctrl+x")),
    (0, false, "cut", |_| key("ctrl+x")),
    (0, true, "(paste (that|it|this|here))", |_| key("ctrl+v")),
    (0, false, "paste", |_| key("ctrl+v")),
    (0, false, "save [it|that|this|[my] file|[my] document|[my] changes]", |_| key("ctrl+s")),
    (0, false, "(find|find on [this] page|search [this] page)", |_| key("ctrl+f")),
    (0, false, "print [it|this|that|this page]", |_| key("ctrl+p")),
    (0, false, "(take a screenshot|screenshot|take a screen shot)", |_| key("win+printscreen")),
    // once more, and back
    (0, false, "(again|repeat|repeat (that|it)|do (that|it) again|do [the] same again|once more|one more time|same again|and again)", |_| Some(Do::Again(1))),
    (0, false, "(do (that|it)|repeat (that|it)|repeat|again) [again] <times>", |g| Some(Do::Again(g.times()))),
    (0, false, "[do (that|it)] <num> more times", |g| Some(Do::Again(g.num(0)))),
    (0, true, "undo (that|it|this|last (one|thing|change)) [<times>]", |g| Some(Do::Undo(g.times()))),
    (0, false, "undo [<times>]", |g| Some(Do::Undo(g.times()))),
    (0, true, "(redo (that|it)|redo that)", |_| key("ctrl+y")),
    (0, false, "redo", |_| key("ctrl+y")),
    // writing
    (0, false, "((start|begin|take|open) [a] (dictation|dictating|typing)|dictation|dictation (on|mode)|dictate|typing mode|(turn on|switch on|switch to) dictation [mode])", |_| Some(Do::Dictate(true))),
    (0, true, "((stop|end|finish|exit|quit|leave|close) (dictation|dictating|typing)|dictation off|(turn off|switch off) dictation|command mode|(im|i am) (done|finished) (dictating|typing|with dictation)|end of dictation)", |_| Some(Do::Dictate(false))),
    (SPELLING, true, "((stop|end|finish|quit|exit) (spelling|spelling mode)|done|done spelling|finished|thats it|im done)", |_| Some(Do::Spelling(false))),
    (0, true, "((start|begin) spelling|spelling mode|spelling|spell|spell mode)", |_| Some(Do::Spelling(true))),
    (0, true, "(spell (that|this) [word] [out]|let me spell (that|it)|spell [last] word)", |_| Some(Do::SpellThat)),
    (0, true, "(spell it|spell out|spell|spell that|spell it out|spell word) <letters>", |g| Some(Do::Spell(g.text(0)))),
    (0, false, "(type|dictate) <text>", |g| typed(&g.text(0))),
    // what was dictated
    (TEXT, true, "((scratch|strike|delete|remove|erase|drop) (that|it|this)|scratch|take that back)", |_| edit(Edit::Scratch(Part::That))),
    (0, true, "(scratch|strike) (that|it|this)", |_| edit(Edit::Scratch(Part::That))),
    (0, true, "(delete|remove|erase|scratch|strike) <part>", |g| edit(Edit::Scratch(g.part()))),
    (0, true, "(clear|delete|erase) (everything|all|all text|all of it|whole thing|all of [the] text)", |_| edit(Edit::Scratch(Part::This(Unit::All)))),
    (0, true, "select <part>", |g| edit(Edit::Select(g.part()))),
    (0, true, "select (everything|all|all text|all of it|whole thing|all of [the] text)", |_| edit(Edit::Select(Part::This(Unit::All)))),
    (TEXT, true, "select (that|it|this)", |_| edit(Edit::Select(Part::That))),
    (0, true, "(unselect|deselect|select nothing|clear selection) [that|it|this|all]", |_| edit(Edit::Unselect)),
    (TEXT, true, "select [from] <words> (to|through|until) <words>", |g| edit(Edit::Select(Part::Between(g.text(0), g.text(1))))),
    (TEXT, true, "select [word|words|phrase] <words>", |g| edit(Edit::Select(Part::Words(g.text(0))))),
    (TEXT, true, "(delete|remove|erase) [word|words|phrase] <words>", |g| edit(Edit::Scratch(Part::Words(g.text(0))))),
    (TEXT, true, "replace [word|words] <words> (with|by) <new>", |g| edit(Edit::Replace(g.text(0), g.text(1)))),
    (TEXT, true, "change [word|words] <words> (to|into) <new>", |g| edit(Edit::Replace(g.text(0), g.text(1)))),
    (TEXT, true, "(correct|fix) (that|it|this|[the] last word)", |_| edit(Edit::Correct(Part::That))),
    (TEXT, true, "(correct|fix) [word|words] <words>", |g| edit(Edit::Correct(Part::Words(g.text(0))))),
    (0, true, "(capitalise|capitalize|cap) (that|it|this|last word)", |g| edit(Edit::Case(Case::Capital, if g.said("last") { Part::Last(1, Unit::Word) } else { Part::That }))),
    (TEXT, true, "(capitalise|capitalize|cap) [word|words] <words>", |g| edit(Edit::Case(Case::Capital, Part::Words(g.text(0))))),
    (0, true, "(all caps|uppercase|upper case|all capitals|make (that|it) (uppercase|upper case|all caps)) [that|it|this]", |g| if g.said("that") || g.said("it") || g.said("this") { edit(Edit::Case(Case::Upper, Part::That)) } else { edit(Edit::Caps(true)) }),
    (0, true, "(all caps on|start all caps)", |_| edit(Edit::Caps(true))),
    (0, true, "(all caps off|no caps|stop all caps|end all caps|no more caps|normal case)", |_| edit(Edit::Caps(false))),
    (TEXT, true, "(all caps|uppercase|upper case) [word|words] <words>", |g| edit(Edit::Case(Case::Upper, Part::Words(g.text(0))))),
    (0, true, "((lowercase|lower case|no caps|uncapitalise|uncapitalize) (that|it|this)|make (that|it) (lowercase|lower case))", |_| edit(Edit::Case(Case::Lower, Part::That))),
    (TEXT, true, "make [word|words] <words> (uppercase|upper case|all caps|all capitals)", |g| edit(Edit::Case(Case::Upper, Part::Words(g.text(0))))),
    (TEXT, true, "make [word|words] <words> (lowercase|lower case)", |g| edit(Edit::Case(Case::Lower, Part::Words(g.text(0))))),
    (TEXT, true, "(lowercase|lower case|no caps on|uncapitalise|uncapitalize) [word|words] <words>", |g| edit(Edit::Case(Case::Lower, Part::Words(g.text(0))))),
    (0, true, "(bold (that|it|this)|make (that|it) bold)", |_| edit(Edit::Mark("ctrl+b", Part::That))),
    (0, true, "((italicise|italicize|italic|italics) (that|it|this)|make (that|it) (italic|italics))", |_| edit(Edit::Mark("ctrl+i", Part::That))),
    (0, true, "(underline (that|it|this)|make (that|it) underlined)", |_| edit(Edit::Mark("ctrl+u", Part::That))),
    (TEXT, true, "make [word|words] <words> bold", |g| edit(Edit::Mark("ctrl+b", Part::Words(g.text(0))))),
    (TEXT, true, "make [word|words] <words> (italic|italics)", |g| edit(Edit::Mark("ctrl+i", Part::Words(g.text(0))))),
    (TEXT, true, "bold [word|words] <words>", |g| edit(Edit::Mark("ctrl+b", Part::Words(g.text(0))))),
    (TEXT, true, "(italicise|italicize) [word|words] <words>", |g| edit(Edit::Mark("ctrl+i", Part::Words(g.text(0))))),
    (TEXT, true, "underline [word|words] <words>", |g| edit(Edit::Mark("ctrl+u", Part::Words(g.text(0))))),
    (0, true, "(go|move|jump|move cursor|put cursor|cursor) (to|to very|at) (start|beginning|top) [of] [my|this] [<unit>]", |g| edit(Edit::Start(g.unit()))),
    (0, true, "(go|move|jump|move cursor|put cursor|cursor) (to|to very|at) (end|bottom) [of] [my|this] [<unit>]", |g| edit(Edit::End(g.unit()))),
    (TEXT, true, "(go|move|jump|insert|put cursor|move cursor|cursor) (before|in front of) [word|words] <words>", |g| edit(Edit::Before(g.text(0)))),
    (TEXT, true, "(go|move|jump|insert|put cursor|move cursor|cursor) (after|behind) [word|words] <words>", |g| edit(Edit::After(g.text(0)))),
    (0, true, "(go|move|move cursor|cursor) (left|back|right|forward|forwards) [a|by] [<num>] (letter|letters|character|characters|word|words)", |g| edit(Edit::Step(g.side() * g.num_or(1) as i32, if g.said("word") || g.said("words") { Unit::Word } else { Unit::Letter }))),
    (0, true, "(go|move|move cursor|cursor) (up|down) [a|by] [<num>] (line|lines)", |g| Some(Do::Press(if g.said("up") { "up" } else { "down" }.into(), g.num_or(1)))),
    (0, true, "(no space|no space (that|there|here|before that))", |_| edit(Edit::NoSpace)),
];

fn with(g: &Got, at: At) -> Option<Do> {
    let with = if g.said("control") { "ctrl" } else if g.said("shift") { "shift" } else { "alt" };
    Some(Do::Click { at, button: "left", times: 1, with: Some(with) })
}
fn scroll(way: Way, by: By, at: At) -> Option<Do> {
    Some(Do::Scroll { way, by, at })
}
/// How often a volume key is pressed. Each press is 2 in 100.
fn loud(g: &Got) -> u32 {
    match g.by() {
        By::Bit => 2,
        By::Step => 5,
        By::Lot => 15,
        By::Exactly(n) => (n / 2).clamp(1, 50),
    }
}
/// "Type hello" writes hello. "Type a letter to my landlord" wants one written, and that takes a model.
fn typed(text: &str) -> Option<Do> {
    let first = text.split_whitespace().next()?.to_lowercase();
    (!["a", "an", "my", "me", "something", "up", "in", "into", "down", "out", "about", "some", "faster", "slower", "of"].contains(&first.as_str())).then(|| Do::Type(text.into()))
}

// --- what is written as other words ------------------------------------------------------------------------------------------------

/// Words the speech models write for one of ours. Those that only look alike are found by near().
const MISHEARD: &[(&str, &[&str])] = &[
    ("right", &["write", "rite", "wright", "ride"]), ("click", &["quick", "clip", "lick", "cluck", "clicked", "clicks", "flick", "klick", "cleek", "clic"]), ("hide", &["high", "hyde", "height", "hi", "heid"]), ("show", &["so", "shoe", "sho", "shows", "showed", "shown", "chew"]),
    ("scroll", &["school", "stroll", "scrolled", "scrawl", "scrolls", "skull", "scowl"]), ("mark", &["marc", "marque", "marked"]), ("grid", &["great", "greed", "grit", "grids", "crit"]), ("mouse", &["mouth", "mice", "mouths"]), ("to", &["two", "too", "2", "tu", "do"]),
    ("drag", &["track", "drags", "dragged", "drug", "drake", "shrag", "dreg"]), ("press", &["pressed", "breast", "price", "presses", "pres"]), ("hit", &["it", "hid", "hits"]), ("hold", &["whole", "old", "holds", "hole", "holt", "cold", "fold"]), ("page", &["paige", "pages"]), ("down", &["dawn", "town", "done"]), ("up", &["op", "app"]),
    ("stop", &["top", "stopped", "stops", "stock", "step", "shop", "stopp", "stub", "stob"]), ("faster", &["fester", "pastor", "foster"]), ("slower", &["lower", "sliver"]), ("select", &["selects", "selected", "elect"]), ("spell", &["spells", "spelled", "smell"]),
    ("snap", &["nap", "snapped", "snaps"]), ("undo", &["and do", "undue", "undoes"]), ("numbers", &["number", "members", "lumbers", "numbness"]), ("double", &["dabble", "devil"]), ("caps", &["cabs", "cups"]), ("again", &["a gain"]), ("here", &["hear"]),
    ("desktop", &["desk top"]), ("dictation", &["dedication", "the dictation", "this dictation", "deck station"]), ("scratch", &["scratched", "crash"]), ("that", &["dad"]), ("hover", &["over", "hoover", "however"]), ("tab", &["tap", "tabs"]), ("back", &["bag", "beck"]),
];
/// Numbers as they get written when they stand alone.
const LIKE_NUMBERS: [(&str, u32); 30] = [
    ("won", 1), ("wan", 1), ("to", 2), ("too", 2), ("tu", 2), ("tree", 3), ("free", 3), ("for", 4), ("fore", 4), ("fife", 5), ("hive", 5), ("sex", 6), ("sicks", 6), ("sics", 6), ("sixth", 6), ("heaven", 7), ("ate", 8), ("aid", 8), ("hate", 8), ("ape", 8), ("nein", 9), ("tin", 10), ("tan", 10), ("elven", 11),
    ("leaven", 11), ("twelfth", 12), ("twenties", 20), ("thirties", 30), ("forties", 40), ("fourty", 40),
];
/// How letters sound, and the words people spell with.
pub(crate) const LETTERS: [(char, &str, &str); 26] = [
    ('a', "ay eh hey", "alpha alfa"), ('b', "be bee", "bravo"), ('c', "see sea cee", "charlie"), ('d', "dee", "delta"), ('e', "ee", "echo"), ('f', "eff ef", "foxtrot"), ('g', "gee jee", "golf"), ('h', "aitch haitch age", "hotel"), ('i', "eye aye", "india"),
    ('j', "jay", "juliet juliett"), ('k', "kay okay", "kilo"), ('l', "el ell", "lima"), ('m', "em", "mike"), ('n', "en", "november"), ('o', "oh owe", "oscar"), ('p', "pee pea", "papa"), ('q', "queue cue kew", "quebec"), ('r', "are ar", "romeo"),
    ('s', "ess es", "sierra"), ('t', "tee tea", "tango"), ('u', "you ewe", "uniform"), ('v', "vee", "victor"), ('w', "", "whiskey whisky"), ('x', "ex", "xray"), ('y', "why wye", "yankee"), ('z', "zee zed", "zulu"),
];
/// The letter a word stands for, and how surely: 0 for the letter itself or its word in the alphabet, 10 for a word that sounds like it.
pub(crate) fn letter(w: &str) -> Option<(char, u32)> {
    if w.len() == 1 && w.as_bytes()[0].is_ascii_alphabetic() {
        return w.chars().next().map(|c| (c, 0));
    }
    let has = |all: &str| all.split(' ').any(|x| x == w);
    LETTERS.iter().find(|l| !w.is_empty() && (has(l.1) || has(l.2))).map(|l| (l.0, if has(l.2) { 0 } else { 10 }))
}
/// Keys by what people call them, and what the hands call them.
const KEYS: &[(&str, &str)] = &[
    ("enter key", "enter"), ("enter", "enter"), ("return", "enter"), ("escape", "esc"), ("esc", "esc"), ("tab", "tab"), ("space bar", "space"), ("space", "space"), ("back space", "backspace"), ("backspace", "backspace"), ("delete", "delete"), ("del", "delete"),
    ("insert", "insert"), ("home", "home"), ("end", "end"), ("page up", "pageup"), ("page down", "pagedown"), ("up arrow", "up"), ("down arrow", "down"), ("left arrow", "left"), ("right arrow", "right"), ("arrow up", "up"), ("arrow down", "down"), ("arrow left", "left"),
    ("arrow right", "right"), ("up", "up"), ("down", "down"), ("left", "left"), ("right", "right"), ("caps lock", "capslock"), ("num lock", "numlock"), ("number lock", "numlock"), ("scroll lock", "scrolllock"), ("pause break", "pause"), ("break", "pause"), ("print screen", "printscreen"),
    ("context menu", "menu"), ("menu", "menu"), ("application", "menu"), ("play pause", "playpause"), ("play", "playpause"), ("next track", "nexttrack"), ("previous track", "prevtrack"), ("volume up", "volumeup"), ("volume down", "volumedown"), ("mute", "mute"),
    ("plus sign", "plus"), ("plus", "plus"), ("minus sign", "minus"), ("minus", "minus"), ("hyphen", "minus"), ("dash", "minus"), ("underscore", "_"), ("equals sign", "="), ("equals", "="), ("equal", "="), ("comma", ","), ("full stop", "."), ("period", "."), ("dot", "."), ("point", "."),
    ("semicolon", ";"), ("semi colon", ";"), ("colon", ":"), ("apostrophe", "'"), ("single quote", "'"), ("double quote", "\""), ("quotation mark", "\""), ("quote", "\""), ("back slash", "\\"), ("backslash", "\\"), ("forward slash", "/"), ("slash", "/"), ("question mark", "?"),
    ("exclamation mark", "!"), ("exclamation point", "!"), ("at sign", "@"), ("at", "@"), ("hash", "#"), ("hashtag", "#"), ("pound sign", "#"), ("number sign", "#"), ("dollar sign", "$"), ("dollar", "$"), ("percent sign", "%"), ("percent", "%"), ("caret", "^"), ("ampersand", "&"),
    ("asterisk", "*"), ("star", "*"), ("open parenthesis", "("), ("open bracket", "["), ("open square bracket", "["), ("close parenthesis", ")"), ("close bracket", "]"), ("close square bracket", "]"), ("open brace", "{"), ("close brace", "}"), ("open curly bracket", "{"),
    ("close curly bracket", "}"), ("pipe", "|"), ("vertical bar", "|"), ("tilde", "~"), ("back tick", "`"), ("backtick", "`"), ("less than", "<"), ("greater than", ">"),
];
/// Keys that get written as another word.
const LIKE_KEYS: [(&str, &str); 14] = [("center", "enter"), ("centre", "enter"), ("inter", "enter"), ("entre", "enter"), ("entered", "enter"), ("escaped", "esc"), ("tap", "tab"), ("tabs", "tab"), ("spacebar", "space"), ("dilate", "delete"), ("deleted", "delete"), ("comma's", ","), ("coma", ","), ("arrows", "down")];
const MODIFIERS: [(&str, &str); 9] = [("control", "ctrl"), ("controls", "ctrl"), ("shift", "shift"), ("alt", "alt"), ("alternate", "alt"), ("option", "alt"), ("windows", "win"), ("window", "win"), ("win", "win")];
/// Said to be polite or while thinking, before and after what matters.
const BEFORE: &[&str] = &["please", "okay", "ok", "so", "now", "and", "then", "just", "um", "uh", "erm", "hey", "well", "right", "can you", "could you", "would you", "will you", "lets", "go ahead and", "i want you to", "i want to", "id like to", "i would like to", "you can", "try to"];
const AFTER: &[&str] = &["please", "now", "for me", "thanks", "thank you", "um", "uh", "right now", "okay", "will you", "would you"];
const JOINED: [(&str, [&str; 2]); 14] = [
    ("handsfree", ["hands", "free"]), ("doubleclick", ["double", "click"]), ("rightclick", ["right", "click"]), ("leftclick", ["left", "click"]), ("middleclick", ["middle", "click"]), ("tripleclick", ["triple", "click"]), ("pageup", ["page", "up"]), ("pagedown", ["page", "down"]),
    ("spacebar", ["space", "bar"]), ("fullscreen", ["full", "screen"]), ("allcaps", ["all", "caps"]), ("onscreen", ["on", "screen"]), ("capslock", ["caps", "lock"]), ("autoscroll", ["auto", "scroll"]),
];

// --- words with their places -------------------------------------------------------------------------------------------------------

/// A word in small letters without its apostrophes, and where it stands in the text.
#[derive(Clone, Debug)]
pub(crate) struct Word {
    pub low: String,
    pub from: usize,
    pub to: usize,
}
pub(crate) fn words(text: &str) -> Vec<Word> {
    let kind = |c: char| if c.is_ascii_digit() { 1 } else if c.is_alphanumeric() || matches!(c, '\'' | '’') { 2 } else { 0 };
    let all: Vec<(usize, char)> = text.char_indices().collect();
    let (mut out, mut i): (Vec<Word>, usize) = (vec![], 0);
    let end = |i: usize| all.get(i).map_or(text.len(), |c| c.0);
    while i < all.len() {
        let (from, c) = all[i];
        let mut j = i + 1;
        if kind(c) == 0 {
            // a sign on its own was said: "press +"
            let alone = (i == 0 || all[i - 1].1.is_whitespace()) && all.get(i + 1).is_none_or(|n| n.1.is_whitespace() || n.1 == '.');
            let name = match c { '+' => "plus", '&' => "and", '@' => "at", '%' => "percent", '=' => "equals", '/' => "slash", '*' => "star", '-' => "minus", '#' => "hash", '$' => "dollar", '\\' => "backslash", _ => "" };
            if !name.is_empty() && (alone || c == '%') {
                out.push(Word { low: name.into(), from, to: end(j) });
            }
            i = j;
            continue;
        }
        while j < all.len() && (kind(all[j].1) == kind(c) || kind(c) == 1 && all[j].1 == ',' && all.get(j + 1..j + 4).is_some_and(|n| n.iter().all(|n| n.1.is_ascii_digit()))) {
            j += 1;
        }
        let low: String = text[from..end(j)].chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect();
        let to = end(j);
        if let Some((_, both)) = JOINED.iter().find(|x| x.0 == low) {
            out.extend(both.iter().map(|w| Word { low: (*w).into(), from, to }));
        } else if !low.is_empty() {
            out.push(Word { low: match low.as_str() { "ctrl" => "control".into(), "px" => "pixels".into(), "ok" => "okay".into(), "dawn" => low, _ => low }, from, to });
        }
        i = j;
    }
    out
}

// --- the lines, taken apart --------------------------------------------------------------------------------------------------------

enum Node {
    Word(&'static str),
    Any(Vec<Vec<Node>>),
    Maybe(Vec<Vec<Node>>),
    Slot(&'static str),
}
fn parse(s: &'static str, at: &mut usize) -> Vec<Vec<Node>> {
    let (b, mut all) = (s.as_bytes(), vec![vec![]]);
    let until = |from: usize, stop: &[u8]| (from..b.len()).find(|i| stop.contains(&b[*i])).unwrap_or(b.len());
    while *at < b.len() {
        let last = all.last_mut().expect("one at least");
        match b[*at] {
            b' ' => *at += 1,
            b'|' => {
                *at += 1;
                all.push(vec![]);
            }
            b')' | b']' => break,
            open @ (b'(' | b'[') => {
                *at += 1;
                let inside = parse(s, at);
                *at += 1;
                last.push(if open == b'(' { Node::Any(inside) } else { Node::Maybe(inside) });
            }
            b'<' => {
                let end = until(*at, b">");
                last.push(Node::Slot(&s[*at + 1..end]));
                *at = end + 1;
            }
            _ => {
                let end = until(*at, b" |()[]<");
                last.push(Node::Word(&s[*at..end]));
                *at = end;
            }
        }
    }
    all
}
static RULES: LazyLock<Vec<(&Line, Vec<Node>)>> = LazyLock::new(|| LINES.iter().map(|l| (l, parse(l.2, &mut 0).remove(0))).collect());
/// Every word in the lines. A word that means something here is never taken for another one.
static KNOWN: LazyLock<HashSet<&str>> = LazyLock::new(|| {
    fn gather(all: &[Node], out: &mut HashSet<&'static str>) {
        for n in all {
            match n {
                Node::Word(w) => drop(out.insert(*w)),
                Node::Any(all) | Node::Maybe(all) => all.iter().for_each(|a| gather(a, out)),
                Node::Slot(_) => {}
            }
        }
    }
    let mut out = HashSet::new();
    RULES.iter().for_each(|r| gather(&r.1, &mut out));
    out
});

/// What the places in a line were filled with.
#[derive(Clone, Debug, PartialEq)]
enum G {
    Pick(u32),
    Num(u32),
    Times(u32),
    Way(Way),
    By(By),
    Keys(String),
    Name(String),
    Text(String),
    Part(Part),
    Unit(Unit),
    Spot(u32, u32),
}
#[derive(Clone, Debug, Default)]
struct Got {
    /// words of the text used so far
    at: usize,
    /// 0 when all was said as it stands here, 10 for each word that only sounds like it
    cost: u32,
    all: Vec<G>,
    words: Vec<&'static str>,
}
macro_rules! first {
    ($g:expr, $n:expr, $($p:pat => $v:expr),+) => { $g.all.iter().filter_map(|x| match x { $($p => Some($v),)+ _ => None }).nth($n) };
}
impl Got {
    fn said(&self, w: &str) -> bool {
        self.words.contains(&w)
    }
    fn at(&self, n: usize) -> At {
        first!(self, n, G::Pick(n) => At::Number(*n), G::Name(s) => At::Named(s.clone()), G::Spot(x, y) => At::Spot(*x, *y)).unwrap_or(At::Here)
    }
    fn num(&self, n: usize) -> u32 {
        first!(self, n, G::Pick(n) => *n, G::Num(n) => *n).unwrap_or(1)
    }
    fn num_or(&self, or: u32) -> u32 {
        first!(self, 0, G::Num(n) => *n).unwrap_or(or)
    }
    fn times(&self) -> u32 {
        first!(self, 0, G::Times(n) => *n).unwrap_or(1)
    }
    fn way_or(&self, or: Way) -> Way {
        first!(self, 0, G::Way(w) => *w).unwrap_or(or)
    }
    fn way(&self) -> Way {
        self.way_or(DOWN)
    }
    fn has_by(&self) -> bool {
        self.all.iter().any(|x| matches!(x, G::By(_)))
    }
    fn by(&self) -> By {
        first!(self, 0, G::By(b) => *b).unwrap_or(By::Step)
    }
    fn keys(&self) -> String {
        first!(self, 0, G::Keys(k) => k.clone()).unwrap_or_default()
    }
    fn name(&self, n: usize) -> String {
        first!(self, n, G::Name(s) => s.clone()).unwrap_or_default()
    }
    fn text(&self, n: usize) -> String {
        first!(self, n, G::Text(s) => s.clone()).unwrap_or_default()
    }
    fn part(&self) -> Part {
        first!(self, 0, G::Part(p) => p.clone()).unwrap_or(Part::That)
    }
    fn unit(&self) -> Unit {
        first!(self, 0, G::Unit(u) => *u).unwrap_or(Unit::All)
    }
    /// -1 to the left, 1 to the right
    fn side(&self) -> i32 {
        if self.said("left") || self.said("back") { -1 } else { 1 }
    }
}

/// One text against the lines.
struct Look<'a> {
    text: &'a str,
    w: &'a [Word],
    a: &'a Around,
    /// words that only sound right count too
    loose: bool,
    more: bool,
}
/// (what it is, words used, how far off)
type Fill = (G, usize, u32);

impl Look<'_> {
    fn low(&self, i: usize) -> &str {
        self.w.get(i).map_or("", |w| &w.low)
    }
    /// Whether these words stand here.
    fn stands(&self, i: usize, words: &str) -> Option<usize> {
        let n = words.split(' ').count();
        words.split(' ').enumerate().all(|(k, w)| self.low(i + k) == w).then_some(n)
    }
    fn slice(&self, from: usize, to: usize) -> String {
        let (Some(a), Some(b)) = (self.w.get(from), self.w.get(to - 1)) else { return String::new() };
        self.text[a.from..b.to].trim_matches(|c: char| c.is_whitespace() || ",.;:!?\"“”".contains(c)).to_string()
    }

    fn all(&mut self, nodes: &[Node], from: Vec<Got>) -> Vec<Got> {
        let mut now = from;
        for n in nodes {
            let mut next = vec![];
            for g in now {
                self.one(n, g, &mut next);
            }
            if next.is_empty() {
                return next;
            }
            now = next;
        }
        now
    }
    fn one(&mut self, n: &Node, mut g: Got, out: &mut Vec<Got>) {
        match n {
            Node::Any(all) => all.iter().for_each(|a| out.extend(self.all(a, vec![g.clone()]))),
            Node::Maybe(all) => {
                all.iter().for_each(|a| out.extend(self.all(a, vec![g.clone()])));
                out.push(g);
            }
            Node::Word(w) => {
                while self.low(g.at) == "the" && *w != "the" {
                    g.at += 1;
                }
                if g.at >= self.w.len() {
                    self.more |= g.at > 0;
                    return;
                }
                if let Some((used, cost)) = self.is(g.at, w) {
                    (g.at, g.cost) = (g.at + used, g.cost + cost);
                    g.words.push(w);
                    out.push(g);
                }
            }
            Node::Slot(kind) => {
                while self.low(g.at) == "the" && *kind != "text" && *kind != "letters" {
                    g.at += 1;
                }
                if g.at >= self.w.len() {
                    self.more |= g.at > 0;
                    return;
                }
                // "delete the last ... three words"
                self.more |= *kind == "part" && ["last", "previous", "next"].contains(&self.low(g.at)) && (g.at + 1..self.w.len()).all(|i| !self.numbers(i, 200, false).is_empty() || self.low(i) == "few");
                for (what, used, cost) in self.fill(kind, g.at) {
                    let mut g = g.clone();
                    (g.at, g.cost) = (g.at + used, g.cost + cost);
                    g.all.push(what);
                    out.push(g);
                }
            }
        }
    }
    /// Whether the word here is this one, or sounds like it: how many words it takes, and how far off.
    fn is(&self, i: usize, word: &'static str) -> Option<(usize, u32)> {
        let said = self.low(i);
        if said == word {
            return Some((1, 0));
        }
        if !self.loose {
            return None;
        }
        let next = self.low(i + 1);
        if let Some((_, all)) = MISHEARD.iter().find(|m| m.0 == word) {
            if all.contains(&said) {
                return Some((1, 10));
            }
            if !next.is_empty() && all.iter().any(|a| a.split_once(' ') == Some((said, next))) {
                return Some((2, 10));
            }
        }
        let shown = self.a.grid || self.a.numbers > 0; // "click tree" is a number then
        if KNOWN.contains(said) || shown && LIKE_NUMBERS.iter().any(|l| l.0 == said) || said.chars().any(|c| c.is_ascii_digit()) {
            return None;
        }
        if near(said, word) {
            return Some((1, 10));
        }
        (!next.is_empty() && !KNOWN.contains(next) && near(&format!("{said}{next}"), word)).then_some((2, 10))
    }

    fn fill(&self, kind: &str, i: usize) -> Vec<Fill> {
        let now = self.low(i);
        let left = self.w.len() - i;
        let one = |all: &[(&str, G)]| all.iter().filter_map(|(w, g)| self.stands(i, w).map(|n| (g.clone(), n, 0))).collect::<Vec<_>>();
        match kind {
            "num" => self.numbers(i, 9999, false).into_iter().map(|(n, used, cost)| (G::Num(n), used, cost)).collect(),
            "pick" => {
                let most = if self.a.grid { 9 } else if self.a.numbers > 0 { self.a.numbers } else { 999 };
                self.numbers(i, most, self.a.grid || self.a.numbers > 0).into_iter().filter(|n| n.0 > 0).map(|(n, used, cost)| (G::Pick(n), used, cost)).collect()
            }
            // "drag 32 9": thirty to nine
            "tens to" => self.numbers(i, 999, false).into_iter().filter(|n| self.loose && n.0 > 20 && n.0 % 10 == 2 && n.2 == 0).map(|(n, used, _)| (G::Pick(n - 2), used, 10)).collect(),
            "times" => {
                let mut out = one(&[("once", G::Times(1)), ("twice", G::Times(2)), ("thrice", G::Times(3)), ("a couple of times", G::Times(2)), ("a few times", G::Times(3))]);
                out.extend(self.numbers(i, 200, false).into_iter().filter(|n| ["times", "time", "x"].contains(&self.low(i + n.1))).map(|(n, used, cost)| (G::Times(n.max(1)), used + 1, cost)));
                out
            }
            "way" => {
                let side = |w: &str| Some(match w { "left" | "leftwards" => LEFT, "right" | "rightwards" => RIGHT, "up" | "upwards" | "upward" | "top" | "upper" => UP, "down" | "downwards" | "downward" | "bottom" | "lower" => DOWN, _ => return None });
                let skip = usize::from(self.low(i + 1) == "and") + usize::from(self.low(i + 1) == "and" && self.low(i + 2) == "to") + usize::from(self.low(i + 1) == "and" && self.low(i + 2) == "to" && self.low(i + 3) == "the");
                match (side(now), side(self.low(i + 1 + skip))) {
                    (Some(a), Some(b)) if (a.0 == 0) != (b.0 == 0) => vec![(G::Way((a.0 + b.0, a.1 + b.1)), 2 + skip, 0)],
                    (Some(a), _) if !["top", "bottom", "upper", "lower"].contains(&now) => vec![(G::Way(a), 1, 0)],
                    _ => vec![],
                }
            }
            "side way" => {
                let mut out = one(&[("left", G::Way(LEFT)), ("right", G::Way(RIGHT)), ("up", G::Way(UP)), ("down", G::Way(DOWN)), ("upwards", G::Way(UP)), ("downwards", G::Way(DOWN)), ("sideways", G::Way(RIGHT))]);
                if out.is_empty() && self.loose {
                    out.extend([("up", UP), ("down", DOWN), ("right", RIGHT)].into_iter().filter_map(|(w, way)| self.is(i, w).map(|(used, cost)| (G::Way(way), used, cost))));
                }
                out
            }
            "end" => one(&[("top", G::Way(UP)), ("beginning", G::Way(UP)), ("start", G::Way(UP)), ("bottom", G::Way(DOWN)), ("end", G::Way(DOWN)), ("far left", G::Way(LEFT)), ("far right", G::Way(RIGHT)), ("left end", G::Way(LEFT)), ("right end", G::Way(RIGHT)), ("top of page", G::Way(UP)),
                ("top of the page", G::Way(UP)), ("bottom of page", G::Way(DOWN)), ("bottom of the page", G::Way(DOWN)), ("end of the page", G::Way(DOWN))]),
            "by" => {
                let mut out = one(&[("a bit", G::By(By::Bit)), ("a little", G::By(By::Bit)), ("a little bit", G::By(By::Bit)), ("a tiny bit", G::By(By::Bit)), ("a bit more", G::By(By::Bit)), ("a little more", G::By(By::Bit)), ("a tad", G::By(By::Bit)), ("a touch", G::By(By::Bit)), ("slightly", G::By(By::Bit)),
                    ("just a bit", G::By(By::Bit)), ("bit", G::By(By::Bit)), ("little", G::By(By::Bit)), ("a lot", G::By(By::Lot)), ("a lot more", G::By(By::Lot)), ("lots", G::By(By::Lot)), ("far", G::By(By::Lot)), ("a long way", G::By(By::Lot)), ("more", G::By(By::Step)), ("some more", G::By(By::Step))]);
                out.extend(self.numbers(i, 9999, false).into_iter().filter(|n| n.2 == 0).flat_map(|(n, used, _)| {
                    let unit = usize::from(["pixels", "pixel", "points", "point", "percent"].contains(&self.low(i + used)));
                    std::iter::once((G::By(By::Exactly(n)), used + unit, 0))
                }));
                out
            }
            "spot" => {
                let (mut n, mut x, mut y, mut found) = (0, 50, 50, false);
                while let Some((dx, dy)) = match self.low(i + n) { "top" | "upper" => Some((0, -48)), "bottom" | "lower" => Some((0, 48)), "left" => Some((-48, 0)), "right" => Some((48, 0)), "middle" | "center" | "centre" | "corner" | "side" | "edge" => Some((0, 0)), _ => None } {
                    (x, y, found, n) = (x + dx, y + dy, true, n + 1);
                }
                // "to the left" alone is a direction
                if found && (n > 1 || x == 50 && y == 50) { vec![(G::Spot(x.clamp(2, 98) as u32, y.clamp(2, 98) as u32), n, 0)] } else { vec![] }
            }
            "keys" => self.keys(i, false).into_iter().map(|(k, n, cost)| (G::Keys(k), n, cost)).collect(),
            "hold keys" => self.keys(i, false).into_iter().rev().map(|(k, n, cost)| (G::Keys(k), n, cost)).collect(),
            "nav keys" => self.keys(i, false).into_iter().filter(|k| ["up", "down", "left", "right", "tab", "enter", "backspace", "delete", "pageup", "pagedown"].contains(&k.0.as_str())).map(|(k, n, cost)| (G::Keys(k), n, cost)).collect(),
            "bare keys" => self.keys(i, true).into_iter().map(|(k, n, cost)| (G::Keys(k), n, cost)).collect(),
            "name" => (1..=left.min(6)).filter_map(|n| self.name(i, n)).collect(),
            "window" => (1..=left.min(6)).map(|n| self.slice(i, i + n)).zip(1..).filter(|(said, _)| self.a.windows.iter().any(|w| titled(w, said))).map(|(said, n)| (G::Name(said), n, 0)).collect(),
            "words" => (1..=left.min(12)).filter_map(|n| {
                let said = self.slice(i, i + n);
                crate::dictate::find(&self.a.typed, &said).map(|_| (G::Text(said), n, 0))
            }).collect(),
            "new" | "text" => vec![(G::Text(self.slice(i, i + left)), left, 0)],
            "letters" => crate::dictate::letters(&self.text[self.w[i].from..]).map(|s| vec![(G::Text(s), left, 0)]).unwrap_or_default(),
            "unit" => {
                let units = [("word", Unit::Word), ("line", Unit::Line), ("sentence", Unit::Sentence), ("paragraph", Unit::Paragraph), ("text", Unit::All), ("document", Unit::All), ("page", Unit::All), ("field", Unit::All), ("message", Unit::All), ("box", Unit::All)];
                units.iter().filter(|u| u.0 == now).map(|u| (G::Unit(u.1), 1, 0)).collect()
            }
            "part" => self.part(i),
            _ => unreachable!("no place is called {kind}"),
        }
    }
    fn part(&self, mut i: usize) -> Vec<Fill> {
        let from = i;
        let unit = |w: &str| Some(match w {
            "word" | "words" => Unit::Word, "letter" | "letters" | "character" | "characters" => Unit::Letter, "line" | "lines" => Unit::Line, "sentence" | "sentences" => Unit::Sentence, "paragraph" | "paragraphs" => Unit::Paragraph, _ => return None,
        });
        if let Some(n) = ["last thing i said", "last thing", "what i just said", "what i said", "last bit", "last part"].iter().find_map(|w| self.stands(i, w)) {
            return vec![(G::Part(Part::That), n, 0)];
        }
        let which = self.low(i);
        let which = if self.loose && ["lost", "list"].contains(&which) { "last" } else { which };
        if ["last", "previous", "next"].contains(&which) {
            i += 1;
            let (n, used, cost) = self.numbers(i, 200, false).into_iter().find(|n| unit(self.low(i + n.1)).is_some()).unwrap_or((1, 0, 0));
            let few = if used == 0 && self.low(i) == "few" { 1 } else { 0 };
            return unit(self.low(i + used + few)).map(|u| {
                let n = if few == 1 { 3 } else { n.max(1) };
                (G::Part(if which == "next" { Part::Next(n, u) } else { Part::Last(n, u) }), i + used + few + 1 - from, cost)
            }).into_iter().collect();
        }
        while ["that", "this", "current", "whole", "entire"].contains(&self.low(i)) {
            i += 1;
        }
        // "delete the sentence" and "delete that word", but not "delete word"
        let shown = i > from || from > 0 && self.low(from - 1) == "the";
        unit(self.low(i)).filter(|_| shown).map(|u| (G::Part(Part::This(u)), i + 1 - from, 0)).into_iter().collect()
    }
    /// A name of something on the screen. Whole sentences are no names, and neither is "here".
    fn name(&self, i: usize, n: usize) -> Option<Fill> {
        let said: Vec<&str> = (i..i + n).map(|k| self.low(k)).collect();
        let name = self.slice(i, i + n);
        // "a dress book" is there when an address book is
        let tight: String = said.concat();
        let there = self.a.names.contains(&crate::plain::plain(&name)) || n > 1 && self.a.names.iter().any(|m| m.contains(' ') && m.as_bytes()[0] == tight.as_bytes()[0] && m.len().abs_diff(tight.len()) < 4 && like(&m.replace(' ', ""), &tight) >= 0.9);
        // the field "To" of a letter has a number of its own while numbers are on show
        if n == 1 && self.a.numbers > 0 && ["to", "too", "for"].contains(&said[0]) {
            return None;
        }
        const NEVER: [&str; 50] = ["here", "there", "it", "that", "this", "i", "he", "she", "they", "we", "you", "me", "him", "them", "us", "said", "says", "say", "because", "if", "when", "but", "which", "who", "what", "then", "was", "were", "is", "are", "am", "will", "would", "could", "should", "have", "has", "had",
            "their", "her", "his", "your", "our", "where", "while", "until", "whether", "ever", "bait", "please"];
        const EMPTY: [&str; 22] = ["to", "too", "for", "on", "in", "of", "at", "with", "from", "a", "an", "and", "or", "by", "up", "down", "again", "twice", "number", "off", "as", "about"];
        if !there {
            if self.loose || name.contains([',', ';', '.', '?', '!']) || said.iter().any(|w| NEVER.contains(w)) || EMPTY.contains(&said[n - 1]) || n > 1 && ["a", "an", "for", "with", "of", "and", "to", "at"].contains(&said[0]) {
                return None;
            }
            // "click tree" with numbers on show is 3
            if n == 1 && self.a.numbers > 0 && (LIKE_NUMBERS.iter().any(|l| l.0 == said[0]) || said[0].bytes().all(|b| b.is_ascii_digit())) {
                return None;
            }
        }
        Some((G::Name(name), n, u32::from(!there && said.contains(&"and"))))
    }
    /// Every number that can begin here: (number, words, how far off). spelled: "one two" may be 12, and "ate" 8.
    fn numbers(&self, i: usize, most: u32, spelled: bool) -> Vec<(u32, usize, u32)> {
        if i >= self.w.len() || self.low(i) == "and" {
            return vec![];
        }
        let left = self.w.len().min(i + 6) - i;
        let lows: Vec<&str> = (i..i + left).map(|k| self.low(k)).collect();
        let mut out = vec![];
        let digit = |w: &str| w.parse::<u32>().ok().filter(|_| w.len() == 1).or_else(|| below_hundred(&[w]).filter(|v| v.0 < 10).map(|v| v.0 as u32)).or_else(|| (w == "oh" || w == "o").then_some(0));
        if let Ok(n) = lows[0].parse::<u32>() {
            if (20..100).contains(&n) && n.is_multiple_of(10) && let Some(o) = lows.get(1).and_then(|w| digit(w)).filter(|o| *o > 0 && self.loose) {
                out.push((n + o, 2, 10));
            }
            out.push((n, 1, 0));
        }
        let a = usize::from(lows[0] == "a" && lows.get(1) == Some(&"hundred"));
        for n in (1..=left).rev() {
            if lows[n - 1] == "and" {
                continue;
            }
            let mut said = lows[..n].to_vec();
            if a == 1 {
                said[0] = "one";
            }
            if let Some(v) = whole(&said).filter(|v| *v < 10000 && (n > 1 || a == 0)) {
                out.push((v as u32, n, 0));
            }
        }
        if left >= 3 && digit(lows[0]).is_some_and(|d| d > 0) && ["oh", "o", "zero"].contains(&lows[1]) && let (Some(a), Some(b)) = (digit(lows[0]), digit(lows[2])) {
            out.push((a * 100 + b, 3, 0));
        }
        if spelled && self.loose {
            let run = lows.iter().take(3).take_while(|w| digit(w).is_some()).count();
            for n in (2..=run).rev() {
                out.push((lows[..n].iter().fold(0, |v, w| v * 10 + digit(w).unwrap_or(0)), n, 10));
            }
        }
        if self.loose && let Some((_, v)) = LIKE_NUMBERS.iter().find(|l| l.0 == lows[0]) {
            if *v < 10 || lows.get(1).is_none_or(|w| digit(w).is_none()) {
                out.push((*v, 1, 10));
            } else if *v < 100 {
                out.push((v + digit(lows[1]).unwrap_or(0), 2, 10));
            }
        }
        // "twenty to" is 22 at the end of what was said
        if self.loose && spelled && let Some(o) = lows.get(1).and_then(|w| LIKE_NUMBERS.iter().find(|l| l.0 == *w)).filter(|o| o.1 < 10 && left == 2) {
            let tens = lows[0].parse::<u32>().ok().or_else(|| below_hundred(&lows[..1]).map(|v| v.0 as u32));
            if let Some(t) = tens.filter(|t| (20..100).contains(t) && t.is_multiple_of(10)) {
                out.push((t + o.1, 2, 10));
            }
        }
        out.retain(|n| n.0 <= most);
        out
    }
    /// "control shift t" as the hands take it: ctrl+shift+t. bare: said without "press", so only what can hardly be anything else.
    fn keys(&self, from: usize, bare: bool) -> Vec<(String, usize, u32)> {
        let (mut i, mut held) = (from, vec![]);
        let then = |i: usize| usize::from(["and", "plus"].contains(&self.low(i)) && i + 1 < self.w.len());
        let shift = |w: &str| self.loose && ["shipped", "ship", "chipped", "shifts", "shifted", "shaft", "sheft"].contains(&w);
        while let Some((said, k)) = MODIFIERS.iter().find(|m| m.0 == self.low(i) || m.0 == "shift" && shift(self.low(i))) {
            if held.contains(k) || bare && *said == "option" {
                break;
            }
            held.push(*k);
            i += 1;
            i += usize::from(self.low(i) == "key" && i + 1 < self.w.len());
            i += then(i);
        }
        let mut out = vec![];
        let mut add = |k: &str, used: usize, more: u32| {
            let mut all = held.clone();
            all.push(k);
            out.push((all.join("+"), i + used - from, more));
        };
        let now = self.low(i);
        let named = KEYS.iter().filter_map(|(w, k)| self.stands(i, w).map(|n| (n, *k))).max_by_key(|x| x.0);
        if let Some((n, k)) = named {
            if !bare || !held.is_empty() || n > 1 && k.len() > 1 && !["nexttrack", "prevtrack", "volumeup", "volumedown", "playpause", "pageup", "pagedown"].contains(&k) || ["enter", "esc", "backspace", "tab"].contains(&k) && now != "return" {
                add(k, n, 0);
            }
        }
        if ["f", "function", "eff"].contains(&now) {
            for (n, used, c) in self.numbers(i + 1, 12, false).into_iter().filter(|_| i + 1 < self.w.len()).filter(|n| n.0 > 0) {
                add(&format!("f{n}"), 1 + used, c);
            }
        }
        if !bare || !held.is_empty() {
            let skip = usize::from(["letter", "number", "digit"].contains(&now));
            let at = i + skip;
            for (n, used, c) in self.numbers(at, 9, false).into_iter().filter(|_| at < self.w.len()) {
                if !(bare && held == ["win"]) {
                    add(&n.to_string(), skip + used, c);
                }
            }
            if self.stands(at, "double u").is_some() || self.stands(at, "double you").is_some() {
                add("w", skip + 2, 0);
            }
            if let Some((c, far)) = letter(self.low(at)).filter(|c| c.1 == 0 || self.loose) {
                // "b as in bravo"
                let as_in = [["as", "in"], ["like", "in"], ["is", "in"]].iter().any(|x| self.low(at + 1) == x[0] && self.low(at + 2) == x[1]);
                let used = if as_in && at + 3 < self.w.len() { 4 } else if self.low(at + 1) == "for" && letter(self.low(at + 2)).is_some_and(|l| l.0 == c) { 3 } else { 1 };
                add(&c.to_string(), skip + used, far);
            }
            if self.loose && let Some((_, k)) = LIKE_KEYS.iter().find(|k| k.0 == now) {
                add(k, 1, 10);
            }
        }
        // the key that is held last may be all there is: "press shift"
        if !held.is_empty() && (!bare || held.len() == 1 && self.low(i) == "key" && i + 1 == self.w.len()) {
            let used = i - from - usize::from(i > from && ["and", "plus"].contains(&self.low(i - 1)));
            out.push((held.join("+"), used, 0));
        }
        out
    }
}

/// Whether a window with this title is meant: "address book" is "Ana - Address book", and "a dress book" too.
pub fn titled(title: &str, said: &str) -> bool {
    let (title, said) = (crate::plain::plain(title), crate::plain::plain(said));
    if said.len() < 3 {
        return !said.is_empty() && title.split(' ').any(|w| w == said);
    }
    if format!(" {title} ").contains(&format!(" {said} ")) {
        return true;
    }
    let (t, n): (Vec<&str>, usize) = (title.split(' ').collect(), said.split(' ').count());
    // one word more or less, because names are written apart or together
    said.len() > 4 && (n.saturating_sub(1).max(1)..=n + 1).any(|n| t.windows(n).any(|w| like(&w.join(""), &said.replace(' ', "")) >= 0.86))
}

/// Whether one word sounds like the other. Short words are too much alike to tell.
fn near(said: &str, word: &str) -> bool {
    if said.len() < 4 || word.len() < 4 || said.len().abs_diff(word.len()) > 4 {
        return false;
    }
    let (a, b) = (sound(said), sound(word));
    a.len() > 1 && a == b || like(said, word) >= 0.82
}

fn read(text: &str, w: &[Word], a: &Around, loose: bool) -> (Option<(Do, u32)>, bool) {
    let flags = [(a.numbers > 0, NUMBERS), (a.grid, GRID), (a.going, GOING), (a.held, HELD), (a.moved, MOVED), (!a.typed.is_empty(), TEXT), (a.spelling, SPELLING), (a.asleep, ASLEEP)].iter().filter(|f| f.0).fold(0, |all, f| all | f.1);
    let mut look = Look { text, w, a, loose, more: false };
    let (mut best, mut tied): (Option<(Do, u32)>, bool) = (None, false);
    for (line, nodes) in RULES.iter() {
        if line.0 != 0 && line.0 & flags == 0 || (a.dictating || a.spelling) && !line.1 || a.asleep && line.0 & ASLEEP == 0 {
            continue;
        }
        for g in look.all(nodes, vec![Got::default()]) {
            // a single word that only sounds right is nothing, unless there is something it would belong to
            if g.at < w.len() || loose && (g.cost > if w.len() > 3 { 20 } else { 10 } || line.0 == 0 && w.len() < 2 && g.cost > 0) {
                continue;
            }
            let Some(what) = (line.3)(&g) else { continue };
            match &best {
                Some((b, cost)) if g.cost > *cost || g.cost == *cost && (*b == what || g.cost < 10) => {}
                Some((_, cost)) if g.cost == *cost => tied = true,
                _ => (best, tied) = (Some((what, g.cost)), false),
            }
        }
    }
    (best.filter(|_| !tied), look.more)
}

/// Without what was said to be polite or while thinking.
fn bare(w: &[Word]) -> Vec<Word> {
    let mut w: Vec<Word> = w.iter().filter(|w| !["um", "uh", "erm", "umm", "uhm"].contains(&w.low.as_str())).cloned().collect();
    let begins = |w: &[Word], p: &str| p.split(' ').enumerate().all(|(i, p)| w.get(i).is_some_and(|w| w.low == p));
    while let Some(p) = BEFORE.iter().filter(|p| begins(&w, p)).max_by_key(|p| p.len()).filter(|p| w.len() > p.split(' ').count()) {
        w.drain(..p.split(' ').count());
    }
    while let Some(p) = AFTER.iter().map(|p| p.split(' ').count()).zip(AFTER).find(|(n, p)| w.len() > *n && begins(&w[w.len() - n..], p)) {
        w.truncate(w.len() - p.0);
    }
    w
}

/// What a sentence asks for. Pure: the same words around the same things always mean the same.
pub fn understand(text: &str, a: &Around) -> Reading {
    let all = words(text);
    if all.is_empty() {
        return Reading::default();
    }
    // "Save?" is somebody asking
    if all.len() == 1 && text.trim_end().ends_with('?') && !a.grid && a.numbers == 0 {
        return Reading::default();
    }
    // in the grid, one ninth after the other: "5 3 7", also written as 537
    if a.grid && !a.asleep && all.len() <= 4 && all.iter().all(|w| w.low.bytes().all(|b| (b'1'..=b'9').contains(&b)) || below_hundred(&[&w.low]).is_some_and(|n| (1..10).contains(&n.0))) {
        let picks = all.iter().flat_map(|w| if w.low.as_bytes()[0].is_ascii_digit() { w.low.bytes().map(|b| (b - b'0') as u32).collect() } else { vec![below_hundred(&[&w.low]).map_or(1, |n| n.0 as u32)] });
        return Reading { acts: picks.map(Do::Pick).collect(), more: false };
    }
    let less = bare(&all);
    let ways: Vec<&[Word]> = if less.len() == all.len() { vec![&all] } else { vec![&all, &less] };
    let (mut more, mut later) = (false, None);
    for w in &ways {
        match read(text, w, a, false) {
            (Some((d, 0)), m) => return Reading { more: m && !shut(&d, a), acts: vec![d] },
            (d, m) => {
                later = later.or(d);
                more |= m;
            }
        }
    }
    if let Some((acts, m)) = chain(text, &less, a) {
        return Reading { acts, more: m };
    }
    if let Some((d, _)) = later {
        return Reading { acts: vec![d], more };
    }
    if all.len() <= 8 {
        for w in &ways {
            if let (Some((d, _)), m) = read(text, w, a, true) {
                return Reading { more: m && !shut(&d, a), acts: vec![d] };
            }
        }
    }
    Reading { acts: vec![], more }
}
/// "Click 12 and then press enter": every part has to be a command.
fn chain(text: &str, w: &[Word], a: &Around) -> Option<(Vec<Do>, bool)> {
    if a.asleep || w.len() < 3 || w.len() > 24 {
        return None;
    }
    let (mut acts, mut from, mut i, mut more) = (vec![], 0, 1, false);
    while i <= w.len() {
        let joint = i < w.len() && (w[i].low == "then" || w[i].low == "and");
        if i == w.len() || joint {
            let part = bare(&w[from..i]);
            // the numbers may go away after a click, but these were said while they were there
            match read(text, &part, a, false) {
                (Some((d, c)), m) if c < 10 => {
                    acts.push(d);
                    more = m;
                }
                _ if i == w.len() => return None,
                _ => {
                    // "save and close" is one name
                    i += 1;
                    continue;
                }
            }
            while i < w.len() && ["and", "then", "after", "also"].contains(&w[i].low.as_str()) {
                i += 1;
            }
            from = i;
            if from == w.len() {
                break;
            }
        }
        i += 1;
    }
    (acts.len() > 1).then_some((acts, more))
}

fn spoken(n: u32) -> String {
    const ONES: [&str; 20] = ["", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten", "eleven", "twelve", "thirteen", "fourteen", "fifteen", "sixteen", "seventeen", "eighteen", "nineteen"];
    const TENS: [&str; 10] = ["", "", "twenty", "thirty", "forty", "fifty", "sixty", "seventy", "eighty", "ninety"];
    match n {
        0..20 => ONES[n as usize].into(),
        20..100 => format!("{} {}", TENS[n as usize / 10], ONES[n as usize % 10]).trim_end().into(),
        _ => format!("{} hundred {}", spoken(n / 100), spoken(n % 100)).trim_end().into(),
    }
}
/// No larger number on show begins with this one, as it is said: "four" may still become fourteen.
fn last_word(n: u32, a: &Around) -> bool {
    let (most, said) = (if a.grid { 9 } else { a.numbers }, spoken(n));
    n <= most && !(n + 1..=most).any(|m| spoken(m).starts_with(&said))
}
/// Whatever comes after it, this is what they meant.
fn shut(d: &Do, a: &Around) -> bool {
    match d {
        Do::Stop => a.going || a.held,
        Do::Pick(n) | Do::Open(n) => last_word(*n, a),
        Do::Click { at: At::Number(n), with: None, .. } => (a.grid || a.numbers > 0) && last_word(*n, a),
        Do::Hide | Do::Sleep | Do::Wake | Do::HandsFree(_) | Do::Menu(_) => true,
        _ => false,
    }
}
/// The words so far are a whole command that must not wait until they stop talking: "stop" while something moves. A number does wait for the first
/// short pause, because "twelve" may be the beginning of "Twelve people came".
pub fn at_once(text: &str, a: &Around) -> bool {
    let r = understand(text, a);
    r.acts == [Do::Stop] && shut(&Do::Stop, a)
}
/// One to three words that sound like the beginning of a command: "fold", and then perhaps "shift". Not enough to do anything, but worth remembering.
/// Gives what was meant.
pub fn begins(text: &str, a: &Around) -> Option<String> {
    let ours = |w: &str| MISHEARD.iter().find(|m| ["drag", "hold", "press", "scroll", "to"].contains(&m.0) && m.1.contains(&w)).map(|m| m.0);
    let said = words(text);
    let meant = said.iter().map(|w| ours(&w.low).unwrap_or(&w.low)).collect::<Vec<_>>().join(" ");
    ((1..=3).contains(&said.len()) && !text.contains('?') && said.iter().any(|w| ours(&w.low).is_some()) && understand(&meant, a).more).then_some(meant)
}
/// What was done already, and then the sentence went on: "press down ... three times". Gives all that was meant, and what is left to do of it.
pub fn completed(before: &str, done: &[Do], said: &str, a: &Around) -> Option<(Reading, Vec<Do>)> {
    // "in twelve" is easily heard as "and twelve"
    let said = match said.split_once(' ') {
        Some((w, rest)) if w.eq_ignore_ascii_case("and") && matches!(done, [Do::Scroll { .. } | Do::Scrolling { .. }]) => format!("in {rest}"),
        _ => said.into(),
    };
    let whole = understand(&format!("{} {said}", before.trim_end_matches(['.', ',', ' ', '\u{2026}'])), a);
    let ([was], [now]) = (done, &whole.acts[..]) else { return None };
    // "thank you" adds nothing
    if was == now || std::mem::discriminant(was) != std::mem::discriminant(now) {
        return None;
    }
    let left = match (was, now) {
        (Do::Press(k, n), Do::Press(l, m)) if k == l && m > n => vec![Do::Press(l.clone(), m - n)],
        _ => vec![now.clone()],
    };
    Some((whole, left))
}
/// Seconds of quiet after which these words are over. None: no command so far. What does no harm is done soon, because completed() can still add to it.
pub fn quiet(r: &Reading, a: &Around) -> Option<f64> {
    match r.acts.last() {
        None => r.more.then_some(1.6),
        // "close the window ... about cats" must not close this one
        Some(Do::Window(Frame::Close, None)) => Some(0.65),
        Some(Do::Press(k, _)) if k == "ctrl+w" => Some(0.65),
        // "press control ... c"
        Some(Do::Press(k, _)) if r.more && k.split('+').all(|k| MODIFIERS.iter().any(|m| m.1 == k)) => Some(1.2),
        // "twenty ... one"
        Some(Do::Pick(_) | Do::Click { at: At::Number(_), .. }) if r.more => Some(0.5),
        // "click ... 12", but whoever points at something wants to click right there
        Some(Do::Click { at: At::Here, .. }) if r.more => Some(if a.grid { 0.3 } else if a.numbers > 0 { 1.3 } else if a.pointing { 0.4 } else { 1.0 }),
        // "spell it: k ... o"
        Some(Do::Spell(_)) => Some(1.0),
        Some(_) => Some(if r.more { 0.3 } else { 0.0 }),
    }
}
