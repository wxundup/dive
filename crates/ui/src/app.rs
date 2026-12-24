//! All of what is on the screen without the window: what is shown, how it moves from one thing to the next, and what mouse and keyboard do in it.
//! It is told the time, so tests can play it at any speed and draw it into pictures.
use crate::boxes::{Id, Kind, Node, Run, Use, Word, id};
use crate::field::{Field, Move};
use crate::paint::{Canvas, Color, EASE_IN_OUT, EASE_OUT, Ease, Paint, Pull, Rect, SETTLE, Spring, rgb};
use crate::panel::Panel;
use crate::pip::{Act, EDGE, FAR, Look, Mood, PAD, Pip, SIZE, TOP, Want, draw_paws, draw_pip};
use crate::state::State;
use accesskit::Role;
use dive_types::{Value, json};
use std::collections::HashMap;
use std::rc::Rc;

pub const DEEP: Color = rgb(0x1b1816);
pub const INK: Color = rgb(0x2a1a10);
pub const TEXT: Color = rgb(0xf8f2ec);
pub const SOFT: Color = rgb(0xb5a89d);
pub const WELL: Color = rgb(0xf0d6be).alpha(0.09);
pub const WELL_2: Color = rgb(0xf0d6be).alpha(0.17);
const ASKS: Color = rgb(0xffd23f);
const BAD: Color = rgb(0xff7d70);
const GOOD: Color = rgb(0x7fd6a0);
const SPRING: Pull = Pull { stiffness: 400.0, damping: 30.0, mass: 1.0 }; // cult-ui dynamic-island
const TALL: Pull = Pull { stiffness: 550.0, damping: 45.0, mass: 0.7 }; // cult-ui morph-surface
/// Where the bar begins, below the top of the character. It covers its chin.
const CHIN: f32 = EDGE * SIZE;
/// The same below the top edge of the screen, for how much room the bar has.
pub const GAP: f32 = TOP + CHIN;
/// How near the bar comes to the edges of the screen, and the character: to the sides from its middle, and below with its feet.
const SIDE: f32 = 8.0;
const LOW: f32 = 8.0;
pub const REACH: (f32, f32) = (42.0, 68.0);
/// The bar at rest is hidden behind Pip's body.
const REST: (f32, f32) = (30.0, 12.0);
/// Where the character takes the mouse from top to bottom, seen from its place: with its feet while it stands, and what looks over the bar.
const HEAD: (f32, f32, f32) = (-3.0, 66.0, 58.0);
/// How far the mouse has to move before a click on it carries it away.
const TAKES: f32 = 4.0;
/// How far around it a click still counts: one more than LEAVE of the window.
const NEAR: f32 = 13.0;
pub const PIP: Id = 3;
/// How long the mouse rests on something before its hint shows, in milliseconds.
const RESTS: f64 = 600.0;
const HINT: crate::paint::Type = crate::paint::Type::new(crate::paint::Face::Text, 13.0);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Page {
    Tasks,
    Settings,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum View {
    Idle,
    Peek,
    Bar,
    Ask,
    Card,
    Panel,
}
/// A view on the screen, or one on its way out.
pub struct Shown {
    pub key: String,
    pub node: Node,
    pub born: f64,
    late: f64,
    gone: Option<(f64, f32)>,
}
#[derive(Clone, Copy)]
struct Tween {
    from: f32,
    to: f32,
    began: f64,
    ms: f64,
    ease: Ease,
    seen: u64,
}
impl Tween {
    fn at(&self, now: f64) -> f32 {
        self.from + (self.to - self.from) * self.ease.at(((now - self.began) / self.ms) as f32)
    }
}
/// What the window has to do after a frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frame {
    /// what has to be drawn again
    pub damage: Rect,
    /// when to come back, in milliseconds of the own clock. Now: something moves.
    pub next: f64,
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Cursor {
    Arrow,
    Hand,
    Text,
}
/// Keys that do something.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Key {
    Tab,
    Enter,
    Space,
    Esc,
    Left,
    Right,
    Up,
    Down,
    Home,
    End,
    PageUp,
    PageDown,
    Back,
    Delete,
    Letter(char),
}
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Held {
    pub shift: bool,
    pub ctrl: bool,
}
/// Milliseconds between two pictures of something that only pulses in its place.
const LOOPS: f64 = 15.0;

/// What a pressed mouse is moving.
#[derive(Clone, Copy, PartialEq)]
enum Drag {
    None,
    Field(Id),
    Words(Id),
    /// a scroll bar: the list, where the mouse took it, and how far it was scrolled
    Bar(Id, f32, f32),
}

pub struct App {
    pub p: Rc<Paint>,
    pub s: State,
    pub open: bool,
    pub page: Page,
    pub panel: Panel,
    pub pip: Pip,
    /// size of the window in Dive's own pixels
    pub inner: (f32, f32),
    /// where in it the character stands: its middle, and its top
    pub spot: (f32, f32),
    /// the part of the screen that is free for it, seen from the window
    pub room: Rect,
    /// how much of it the character and the bar take at most from top to bottom
    pub tall: f32,
    /// somebody carries it, or it is on its way to where it will stand
    pub carried: bool,
    /// it went out of the way, or is just going
    pub away: bool,
    /// how fast it is carried, and where the mouse is when it is not on the window
    pub speed: (f32, f32),
    pub pointer: Option<(f32, f32)>,
    pub now: f64,
    /// milliseconds since 1970 at 0 of the own clock
    pub epoch0: f64,
    /// no movement: Windows is set to show none
    pub calm: bool,
    /// the window has the keyboard
    pub active: bool,
    /// time the caret shows and does not, 0: it does not blink
    pub blink: f64,
    pub views: Vec<Shown>,
    pub calls: Vec<(&'static str, Value)>,
    pub focus: Id,
    pub focus_seen: bool,
    pub mark: Option<(Id, usize, usize)>,
    pub level: f32,
    hover: bool,
    w: Spring,
    h: Spring,
    fill: Tween,
    size: (f32, f32),
    tone: (Color, Color, f64),
    tweens: HashMap<(Id, &'static str), Tween>,
    count: u64,
    dirty: bool,
    moving: bool,
    living: bool,
    next: f64,
    hot: Vec<Id>,
    down: Option<Id>,
    drag: Drag,
    mouse: Option<(f32, f32)>,
    turned: f64,
    caret_since: f64,
    pub scrolls: HashMap<Id, f32>,
    old: Rect,
    pip_was: Rect,
    /// where the mouse was pressed on the character
    grab: Option<(f32, f32)>,
    pip_next: Option<f64>,
    look: Option<Look>,
    pub words: Vec<(String, f64)>,
    pub think_since: Option<f64>,
    /// the card that shows, laid out, and the value of its chart that is under the mouse
    pub kept: Option<crate::card::Kept>,
    pub picked: Option<usize>,
    pub act: Vec<crate::bar::Doing>,
    /// the same for the task below what is in front of it
    pub below: Vec<crate::bar::Doing>,
    pub bars: [f32; 4],
    bars_at: f64,
    /// what the mouse rests on and since when, and the hint that shows for it
    rests: (Id, f64),
    pub tip: Option<(Rc<crate::paint::Laid>, Rect)>,
    /// where the caret of the text being written is, for the window of an input method
    pub caret_at: Rect,
}

impl App {
    pub fn new(p: Rc<Paint>, inner: (f32, f32), now: f64, epoch: f64, calm: bool) -> App {
        App {
            p, s: State::default(), open: false, page: Page::Tasks, panel: Panel::default(), pip: Pip::new(now), inner, spot: (inner.0 / 2.0, TOP), room: Rect::new(0.0, 0.0, inner.0, inner.1), tall: inner.1, carried: false, away: false, speed: (0.0, 0.0), pointer: None, now, epoch0: epoch - now, calm, active: false, blink: 530.0, views: vec![], calls: vec![("ready", json!("dive"))],
            focus: 0, focus_seen: false, mark: None, level: 0.0, hover: false, w: Spring::at_rest(REST.0 as f64), h: Spring::at_rest(REST.1 as f64),
            fill: Tween { from: 0.0, to: 0.0, began: now - 1000.0, ms: 1.0, ease: EASE_IN_OUT, seen: 0 }, size: REST, tone: (rgb(0xf7b27f), rgb(0xf7b27f), now - 1000.0), tweens: HashMap::new(), count: 0,
            dirty: true, moving: false, living: false, next: 0.0, hot: vec![], down: None, drag: Drag::None, mouse: None, turned: -1e6, caret_since: now, scrolls: HashMap::new(), old: Rect::default(), pip_was: Rect::default(), grab: None, pip_next: None,
            look: None, words: vec![], think_since: None, kept: None, picked: None, act: vec![], below: vec![], bars: [0.0; 4], bars_at: now, rests: (0, now), tip: None, caret_at: Rect::default(),
        }
    }
    pub fn epoch(&self) -> f64 {
        self.epoch0 + self.now
    }
    pub fn call(&mut self, name: &'static str, value: Value) {
        self.calls.push((name, value));
    }
    pub fn change(&mut self) {
        self.dirty = true;
    }
    /// The graphics device went away, and this is the new one.
    pub fn renew(&mut self, p: Rc<Paint>) {
        self.p = p;
        // what is on its way out is not built again, and still has shapes that only the old one can draw
        self.views.retain(|v| v.gone.is_none());
        self.change();
    }
    /// Comes back at this time, because something shows then that is not there now.
    pub fn wake(&mut self, at: f64) {
        self.next = self.next.min(at.max(self.now + 1.0));
    }
    /// A number on its way to another one, by name. The first time it is there at once.
    pub fn ease(&mut self, id: Id, what: &'static str, to: f32, ms: f64, ease: Ease) -> f32 {
        let (now, calm, seen) = (self.now, self.calm, self.count);
        let t = self.tweens.entry((id, what)).or_insert(Tween { from: to, to, began: now - ms, ms, ease, seen });
        t.seen = seen;
        if t.to != to {
            *t = Tween { from: t.at(now), to, began: now, ms, ease, seen };
        }
        if calm {
            t.from = to;
        }
        if now - t.began < ms && t.from != t.to {
            self.moving = true;
            return t.at(now);
        }
        to
    }
    pub fn is_hot(&self, id: Id) -> bool {
        self.hot.contains(&id)
    }
    /// Smaller while it is pressed.
    pub fn press(&self, id: Id) -> f32 {
        if self.down == Some(id) && self.is_hot(id) { 0.96 } else { 1.0 }
    }
    pub fn is_down(&self, id: Id) -> bool {
        self.down == Some(id) && self.is_hot(id)
    }
    pub fn ring(&self, id: Id, c: Color) -> Option<Color> {
        (self.focus == id && self.focus_seen).then_some(c)
    }
    /// A button: takes the mouse and the keyboard, and says what it is.
    pub fn button(&mut self, mut n: Node, id: Id, name: impl Into<String>, run: impl Fn(&mut App) + 'static) -> Node {
        n = n.named(id, Role::Button, name);
        n.kind_of = Use::Button;
        n.run = Some(Rc::new(run) as Run);
        n.focus = self.ring(id, self.accent());
        n
    }
    pub fn accent(&self) -> Color {
        rgb(self.look_now().accent())
    }
    pub fn look_now(&self) -> Look {
        self.s.settings.get("look").map(Look::from).unwrap_or_default()
    }

    // ---- messages ----

    /// One message of the core, or of the window: hover, open, close, level.
    pub fn message(&mut self, m: &Value) {
        let on = m.get("on").and_then(Value::as_bool).unwrap_or(false);
        match m.get("type").and_then(Value::as_str).unwrap_or("") {
            "level" => {
                // only listening shows it, and that comes back by itself while it moves
                self.level = m.get("value").and_then(Value::as_f64).unwrap_or(0.0) as f32;
                self.pip_next = None;
                return;
            }
            "hover" => self.hover = on,
            "open" => {
                self.page = Page::Tasks;
                self.set_open(true);
            }
            "close" => self.set_open(false),
            kind => {
                let (settings, hears) = (kind == "settings", self.s.set("mode") != "key");
                let said = (self.s.phase == "say").then(|| self.s.text.clone());
                if !self.s.take(m, self.now, self.epoch()) {
                    return;
                }
                if kind == "state" {
                    let s = &self.s;
                    if s.phase == "working" && !s.kind.is_empty() {
                        self.pip.works(&s.kind, self.now);
                    } else if s.phase == "say" && said.as_ref() != Some(&s.text) {
                        // as long as it takes to say, or to write
                        let long = s.text.chars().count() as f64;
                        self.pip.talk(self.now, if s.written { (long * 14.0).clamp(600.0, 2400.0) } else { (long * 55.0).clamp(700.0, 5000.0) });
                    }
                    self.pip_next = None;
                    if self.s.phase == "asking" || self.s.phase == "working" {
                        self.set_open(false);
                    }
                }
                if settings {
                    self.panel.settings_came(&self.s);
                    if hears && self.s.set("mode") == "key" && self.open && self.page == Page::Settings {
                        self.call("end_teaching", Value::Null);
                    }
                }
            }
        }
        self.dirty = true;
    }
    pub fn set_open(&mut self, on: bool) {
        self.dirty = true;
        if self.open == on {
            return;
        }
        self.open = on;
        if on {
            self.panel = Panel::new(&self.s);
            self.scrolls.clear();
            self.focus_on(crate::panel::LINE, false);
        } else {
            self.left_settings();
            (self.focus, self.focus_seen, self.mark) = (0, false, None);
        }
        self.call("panel", json!(on));
    }
    pub fn go_to(&mut self, page: Page) {
        if self.page != page {
            self.left_settings();
            self.panel.left();
            self.page = page;
            self.scrolls.clear();
        }
        self.dirty = true;
    }
    /// Teaching a phrase only goes on while its settings are there.
    fn left_settings(&mut self) {
        if self.page == Page::Settings && self.s.set("mode") != "key" {
            self.call("end_teaching", Value::Null);
        }
    }
    /// The window got the keyboard, or lost it.
    pub fn activate(&mut self, on: bool) {
        if on && !self.active && self.open {
            self.focus_on(crate::panel::LINE, false);
        }
        (self.active, self.dirty, self.caret_since) = (on, true, self.now);
    }

    // ---- what shows ----

    pub fn view(&self) -> View {
        if self.carried || self.away {
            return View::Idle;
        }
        if self.open {
            return View::Panel;
        }
        match self.s.phase.as_str() {
            "idle" if self.waits() && !self.hover => View::Bar,
            _ if self.s.told() && self.s.under.is_none() => if self.waits() { View::Bar } else if self.hover { View::Peek } else { View::Idle },
            "asking" => View::Ask,
            "idle" if self.hover => View::Peek,
            "idle" => View::Idle,
            "say" if self.s.card.is_some() => View::Card,
            _ => View::Bar,
        }
    }
    pub fn hearing(&self) -> bool {
        matches!(self.s.phase.as_str(), "listening" | "starting") || self.waits()
    }
    /// The bar says that they can go on without the name.
    pub fn waits(&self) -> bool {
        self.s.open(self.now) && self.now < self.s.says_so
    }
    pub fn doing(&self) -> bool {
        self.s.phase == "research" || self.s.phase == "working" && !self.s.kind.is_empty() && self.s.kind != "you"
    }
    pub fn thinking(&self) -> bool {
        self.s.phase == "working" && !self.doing()
    }
    pub fn mood(&self) -> Mood {
        let s = &self.s;
        let rest = if s.asleep() { Mood::Sleep } else if s.jobs.iter().any(|j| j.runs()) { Mood::Busy } else { Mood::Idle };
        let calls = if self.open {
            rest
        } else {
            match s.phase.as_str() {
                "asking" => Mood::Ask,
                "working" if self.thinking() => Mood::Think,
                "working" | "research" => Mood::Work,
                "done" => Mood::Done,
                "say" => Mood::Tell,
                "error" => Mood::Sorry,
                "stopped" => Mood::Idle,
                "idle" if s.open(self.now) => Mood::Hear,
                "listening" => Mood::Hear,
                _ if self.hover && !s.asleep() => Mood::Hear,
                _ => rest,
            }
        };
        match calls {
            Mood::Work if s.overhear => Mood::Overwork,
            Mood::Hear | Mood::Ask | Mood::Think | Mood::Sleep => calls,
            _ if s.overhear => Mood::Overhear,
            _ => calls,
        }
    }
    fn key(&self) -> String {
        match self.view() {
            View::Bar if self.doing() || self.s.told() && self.s.under.is_some() => "do".into(),
            View::Bar if self.hearing() || self.thinking() => "words".into(),
            View::Bar => self.s.phase.clone(),
            v => format!("{v:?}"),
        }
    }

    /// Moves everything on to this moment. Says what to draw again, and when to come back.
    pub fn frame(&mut self, now: f64) -> Frame {
        self.now = now;
        let look = self.look_now();
        let view = self.view();
        // the character
        let (mut damage, mut turned) = (Rect::default(), false);
        let changed = self.dirty || self.moving;
        if changed || self.pip_next.is_none_or(|at| at <= now) {
            let face = (self.spot.0, self.spot.1 - self.raise() + SIZE * 0.55);
            let mouse = self.mouse.or(self.pointer).map(|(x, y)| (x - face.0, y - face.1, self.is_hot(PIP)));
            let want = Want { mood: self.mood(), look: &look, held: view != View::Idle, level: self.level, calm: self.calm, speed: self.speed, mouse };
            let was = self.pip.pose;
            self.pip_next = self.pip.step(now, &want);
            turned = self.pip.pose != was || self.look.as_ref() != Some(&look);
        }
        if self.look.as_ref() != Some(&look) {
            self.call("look", json!({ "accent": format!("#{:06x}", look.accent()) }));
            self.look = Some(look.clone());
            self.dirty = true;
        }
        let due = self.next <= now;
        if self.dirty || self.moving || self.living || due {
            let only_living = self.living && !self.dirty && !self.moving && !due;
            (self.dirty, self.moving, self.living, self.next) = (false, false, false, f64::INFINITY);
            self.count += 1;
            self.build(view);
            let seen = self.count;
            self.tweens.retain(|_, t| t.seen == seen);
            let shape = self.bounds().around(&self.tip.as_ref().map_or(Rect::default(), |t| t.1.grow(2.0)));
            if only_living && !self.moving {
                damage = self.alive().iter().fold(damage, |a, r| a.around(r));
            } else {
                damage = damage.around(&shape).around(&self.old);
            }
            self.old = shape;
        }
        let pip = self.pip_box();
        if turned || pip != self.pip_was {
            // it may stand elsewhere than before, or have reached further
            damage = damage.around(&pip).around(&self.pip_was);
            self.pip_was = pip;
        }
        let next = if self.moving || self.dirty || self.carried || self.pip.travels() { now } else {
            // dots that only pulse and a rabbit that scratches itself need no 180 pictures a second, whatever the screen can show. Whatever moves across it gets them all
            self.next.min(self.pip_next.unwrap_or(now + LOOPS)).min(if self.living { now + LOOPS } else { f64::INFINITY })
        };
        Frame { damage: damage.both(&Rect::new(0.0, 0.0, self.inner.0, self.inner.1)), next }
    }
    /// Where the character is drawn, with room for its ears and its shadow, and for more while it swings or jumps.
    pub fn pip_box(&self) -> Rect {
        let pad = if self.pip.pose.far() { FAR } else { PAD };
        Rect::new(self.spot.0 - SIZE / 2.0 - pad, self.spot.1 - self.raise() - pad, SIZE + pad * 2.0, SIZE + pad * 2.0)
    }
    /// Every part of the window with something in it.
    pub fn everything(&self) -> Rect {
        self.pip_box().around(&self.bounds()).around(&self.tip.as_ref().map_or(Rect::default(), |t| t.1.grow(2.0)))
    }
    /// Where the bar is now.
    pub fn body(&self) -> Rect {
        self.placed(((self.w.at(self.now).0 as f32).max(REST.0), (self.h.at(self.now).0 as f32).max(REST.1)))
    }
    /// Where a bar of this size goes: below the character, and like a menu further in where the screen ends.
    /// With too little room below it goes up, and the character rides up on it.
    fn placed(&self, (w, h): (f32, f32)) -> Rect {
        let (r, left, top) = (self.room, self.spot.0 - w / 2.0, self.spot.1 + CHIN);
        if self.carried {
            return Rect::new(left, top, w, h);
        }
        Rect::new(left.min(r.right() - SIDE - w).max(r.x + SIDE), top.min(r.bottom() - LOW - h).max(r.y + GAP).min(top), w, h)
    }
    /// How far the character is above its place now.
    fn raise(&self) -> f32 {
        self.spot.1 + CHIN - self.body().y
    }
    /// The bar with its shadow.
    fn bounds(&self) -> Rect {
        if self.fill.at(self.now) <= 0.0 { Rect::default() } else { self.body().grow(40.0).around(&Rect::default()) }
    }
    fn alive(&self) -> Vec<Rect> {
        let mut out = vec![];
        if let Some(v) = self.views.last() {
            v.node.walk(Rect::new(-1e6, -1e6, 2e6, 2e6), &mut |n, clip| if n.alive { out.push(n.r.grow(3.0).both(&clip)) });
        }
        out
    }
    fn build(&mut self, view: View) {
        let (now, calm) = (self.now, self.calm);
        if self.s.open(now) {
            for at in [self.s.says_so, self.s.with].into_iter().filter(|at| *at > now) {
                self.wake(at);
            }
        }
        // the color of the moment
        let to = match view {
            View::Ask => ASKS,
            View::Panel => self.accent(),
            _ if self.s.phase == "error" => BAD,
            _ if self.s.phase == "done" && !self.s.told() => GOOD,
            _ => self.accent(),
        };
        if self.tone.1 != to {
            self.tone = (self.tone_now(), to, now);
        }
        if !calm && now - self.tone.2 < 200.0 {
            self.moving = true;
        }
        // which view, and the ones on their way out
        let key = self.key();
        if self.views.last().is_none_or(|v| v.key != key || v.gone.is_some()) {
            let first = self.views.is_empty() && self.count == 1;
            for v in self.views.iter_mut().filter(|v| v.gone.is_none()) {
                let a = entered(now, v.born, v.late).0;
                v.gone = Some((now, if calm { 0.0 } else { a }));
            }
            if view != View::Idle {
                let late = match view { View::Panel => 80.0, View::Ask | View::Card => 60.0, _ => 30.0 };
                self.views.push(Shown { key, node: Node::column(vec![]), born: if calm || first { now - 1000.0 } else { now }, late, gone: None });
                (self.words, self.think_since, self.act, self.below) = (vec![], None, vec![], vec![]);
                (self.kept, self.picked) = (None, None);
                self.scrolls.remove(&crate::card::scroll());
            }
        }
        self.views.retain(|v| v.gone.is_none_or(|(at, a)| now - at < 80.0 && a > 0.0));
        if view != View::Idle {
            let mut node = match view {
                View::Panel => self.panel_view(),
                View::Ask => self.ask_view(),
                View::Card => self.card_view(),
                View::Peek => self.peek_view(),
                _ => self.bar_view(),
            };
            node.lay_out(&self.p, 0.0, 0.0, None);
            self.size = ((node.r.w + 0.02).round(), (node.r.h + 0.02).round());
            if let Some(v) = self.views.last_mut() {
                v.node = node;
            }
        }
        if self.views.iter().any(|v| v.gone.is_some() || entered(now, v.born, v.late).0 < 1.0) {
            self.moving = true;
        }
        // the shape, on springs that always start where it is now
        let (idle, size) = (view == View::Idle, if view == View::Idle { REST } else { self.size });
        if calm {
            self.w.jump(size.0 as f64);
            self.h.jump(size.1 as f64);
            self.fill = Tween { from: 0.0, to: if idle { 0.0 } else { 1.0 }, began: now - 1000.0, ms: 1.0, ease: EASE_IN_OUT, seen: 0 };
        } else {
            self.w.send(size.0 as f64, SPRING, now);
            self.h.send(size.1 as f64, if matches!(view, View::Panel | View::Card) { TALL } else { SPRING }, now);
            let fill = if idle { 0.0 } else { 1.0 };
            if self.fill.to != fill {
                self.fill = Tween { from: self.fill.at(now), to: fill, began: now, ms: if idle { 80.0 } else { 60.0 }, ease: EASE_IN_OUT, seen: 0 };
            }
        }
        self.w.step(now);
        self.h.step(now);
        if !self.w.still || !self.h.still || now - self.fill.began < self.fill.ms {
            self.moving = true;
        }
        let at = self.body();
        for v in &mut self.views {
            v.node.place_again(at.x, at.y);
        }
        if !self.moving {
            // a list that got shorter has less to scroll
            let mut most = vec![];
            if let Some(n) = self.node() {
                n.walk(at, &mut |n, _| if n.scroll.is_some() { most.push((n.id, (n.full - n.r.h).max(0.0))) });
            }
            for (id, most) in most {
                self.scrolls.entry(id).and_modify(|v| *v = v.min(most));
            }
        }
        self.refresh_hot();
        self.find_caret();
        self.find_hint();
    }
    fn tone_now(&self) -> Color {
        let k = if self.calm { 1.0 } else { EASE_OUT.at(((self.now - self.tone.2) / 200.0) as f32) };
        self.tone.0.mix(self.tone.1, k)
    }
    pub fn tone(&self) -> Color {
        self.tone_now()
    }
    /// What takes the mouse: the character, and the bar while there is one, at the size it is going to have.
    pub fn boxes(&self) -> Vec<Rect> {
        let (wide, stands) = (self.wide(), self.view() == View::Idle);
        let bar = self.placed(if stands { REST } else { self.size });
        let mut out = vec![Rect::new(self.spot.0 - wide / 2.0, bar.y - CHIN + HEAD.0, wide, if stands { HEAD.1 } else { HEAD.2 })];
        if !stands {
            out.push(bar);
        }
        out
    }
    fn wide(&self) -> f32 {
        if self.look_now().ears == "floppy" { 64.0 } else { 48.0 }
    }

    pub fn draw(&self, c: &Canvas) {
        let (look, pose) = (self.look_now(), &self.pip.pose);
        let (fill, body) = (self.fill.at(self.now).clamp(0.0, 1.0), self.body());
        let (left, top) = (self.spot.0 - SIZE / 2.0, body.y - CHIN);
        if !self.pip.gone() {
            c.kept(pose.key(&look), self.pip_box(), 1.5, 1.0, rgb(0x0e0905).alpha(0.38), |c| c.moved(left, top, |c| draw_pip(c, SIZE, pose, &look, EDGE * 100.0)));
        }
        if fill > 0.0 {
            c.fade(fill, |c| {
                let dark = rgb(0x0e0905);
                c.shadow(body, 24.0, 10.0, 24.0, dark.alpha(0.32));
                c.shadow(body, 24.0, 1.0, 2.0, dark.alpha(0.35));
                let edge = if !self.open && (matches!(self.s.phase.as_str(), "asking" | "error") || self.s.phase == "done" && !self.s.told()) { self.tone_now().alpha(0.62) } else { rgb(0xfae1c8).alpha(0.16) };
                c.ring(body.grow(1.0), 25.0, 1.0, edge);
                c.fill(body, 24.0, DEEP);
            });
            c.fade(fill, |c| c.clip_round(body, 24.0, |c| {
                for v in &self.views {
                    let (a, dy) = entered(self.now, v.born, v.late);
                    let a = match v.gone {
                        Some((at, from)) => from * (1.0 - EASE_IN_OUT.at(((self.now - at) / 80.0) as f32)),
                        None => a,
                    };
                    c.fade(a, |c| if dy != 0.0 { c.moved(0.0, dy, |c| v.node.draw_on(c)) } else { v.node.draw_on(c) });
                }
            }));
        }
        c.moved(left, top, |c| draw_paws(c, SIZE, pose, &look, EDGE * 100.0));
        if let Some((t, r)) = &self.tip {
            c.fill(r.grow(1.0), 9.0, rgb(0x57504a));
            c.fill(*r, 8.0, rgb(0x2b2521));
            c.text(t, r.x + 8.0, r.y + 5.0, TEXT);
        }
    }

    // ---- helpers of the bar ----

    /// Words appear one by one as they are recognised, words already shown stay still.
    pub fn said(&mut self, text: &str, stagger: f64, think: bool, t: crate::paint::Type) -> Node {
        let now = self.now;
        let all: Vec<String> = text.split_whitespace().map(str::to_string).collect();
        let plain = |w: &str| w.trim_end_matches(|c: char| !c.is_alphanumeric() && c != '_').to_string();
        let mut born = vec![];
        for (i, w) in all.iter().enumerate() {
            let at = match self.words.get(i) {
                Some((old, at)) if plain(old) == plain(w) => *at,
                _ => now + i.min(24) as f64 * stagger,
            };
            born.push((w.clone(), if self.calm { now - 1000.0 } else { at }));
        }
        self.words = born;
        let think = think && !self.calm;
        let since = if think { *self.think_since.get_or_insert(now) } else {
            self.think_since = None;
            now
        };
        self.living |= think;
        let words = std::mem::take(&mut self.words);
        let all = words.iter().map(|(w, at)| {
            let k = SETTLE.at(((now - at) / 200.0) as f32);
            if k < 1.0 {
                self.moving = true;
            }
            // the light runs from when the word came, or from when the thinking began
            let half = ((now - since.max(*at)).max(0.0) / 1100.0).fract() as f32 * 2.0;
            let alpha = if think { k + (0.5 - k) * EASE_IN_OUT.at(half.min(2.0 - half)) } else { k };
            Word { t: self.p.text(w, t, 310.0, crate::paint::ONE), alpha, dy: 5.0 * (1.0 - k) }
        }).collect();
        self.words = words;
        let space = self.p.text("a a", t, f32::INFINITY, crate::paint::ONE).w - 2.0 * self.p.text("a", t, f32::INFINITY, crate::paint::ONE).w;
        let dots = self.p.text("\u{2026}", t, f32::INFINITY, crate::paint::ONE);
        let mut n = Node::new(Kind::Words { all, color: TEXT, lines: 7, space, dots, at: vec![], more: None });
        n.alive = think;
        n
    }
    /// Four bars that follow the voice, so it is plain that Dive hears.
    pub fn level_bars(&mut self) -> Node {
        if !self.calm {
            self.living = true;
            let dt = ((self.now - self.bars_at) / 1000.0).clamp(0.0, 0.05) as f32;
            for (i, v) in self.bars.iter_mut().enumerate() {
                let to = self.level * (0.62 + 0.38 * (self.now / (92.0 + i as f64 * 23.0) + i as f64 * 1.9).sin() as f32);
                *v += (to - *v) * (1.0 - (-dt * if to > *v { 24.0 } else { 9.0 }).exp());
            }
        }
        self.bars_at = self.now;
        let (v, c) = (self.bars, self.accent());
        let mut n = Node::draw(21.0, 18.0, move |k, r| for (i, v) in v.iter().enumerate() {
            let h = 18.0 * (0.2 + 0.8 * v);
            let squeezed = Rect::new(r.x + i as f32 * 6.0, r.y + (18.0 - h) / 2.0, 3.0, h);
            k.fill(squeezed, 1.5, c);
        });
        n.alive = true;
        n
    }
    /// How far a turning circle is turned.
    pub fn turning(&mut self) -> f32 {
        if self.calm {
            return 0.0;
        }
        self.living = true;
        ((self.now / 1100.0).fract() * 360.0) as f32
    }
    pub fn moves(&mut self) {
        self.moving = true;
    }

    // ---- the mouse ----

    fn node(&self) -> Option<&Node> {
        self.views.last().filter(|v| v.gone.is_none()).map(|v| &v.node)
    }
    /// The box with this name, and the part of the window it shows in.
    pub fn find(&self, id: Id) -> Option<(&Node, Rect)> {
        let mut out = None;
        self.node()?.walk(self.body(), &mut |n, clip| if n.id == id && id != 0 { out = Some((n, clip)) });
        out
    }
    /// The parts a click on the character counts in, and while only the greeting shows, that bar too.
    fn on_head(&self, x: f32, y: f32) -> bool {
        let (view, b) = (self.view(), self.boxes());
        b[0].grow(NEAR).has(x, y) || view == View::Peek && b.get(1).is_some_and(|b| b.grow(NEAR).has(x, y))
    }
    /// The innermost thing at this place that does something. The character is PIP.
    pub fn at(&self, x: f32, y: f32) -> Option<Id> {
        let (body, quiet) = (self.body(), matches!(self.view(), View::Idle | View::Peek));
        if body.has(x, y) && self.view() != View::Idle {
            let mut out = None;
            if let Some(n) = self.node() {
                n.walk(body, &mut |n, clip| if n.kind_of != Use::Area && !n.off && n.r.has(x, y) && clip.has(x, y) { out = Some(n.id) });
            }
            if out.is_some() || !quiet {
                return out;
            }
        }
        self.on_head(x, y).then_some(PIP)
    }
    fn refresh_hot(&mut self) {
        let (mut hot, mut picked) = (vec![], None);
        if let Some((x, y)) = self.mouse {
            if let Some((n, clip)) = self.find(crate::card::picture()) {
                if let (Kind::Picture(s, _), true) = (&n.kind, clip.has(x, y)) {
                    picked = s.pick(x - n.r.x, y - n.r.y);
                }
            }
            if let Some(n) = self.node() {
                n.walk(self.body(), &mut |n, clip| if n.id != 0 && n.r.has(x, y) && clip.has(x, y) { hot.push(n.id) });
            }
            if self.at(x, y) == Some(PIP) {
                hot.push(PIP);
            }
        }
        if hot != self.hot || picked != self.picked {
            (self.hot, self.picked) = (hot, picked);
            self.dirty = true;
        }
    }
    pub fn mouse_left(&mut self) {
        self.mouse = None;
        self.refresh_hot();
    }
    pub fn mouse_moved(&mut self, x: f32, y: f32) -> Cursor {
        self.mouse = Some((x, y));
        if self.carried {
            return Cursor::Hand;
        }
        if self.grab.is_some_and(|(a, b)| (x - a).hypot(y - b) > TAKES) {
            self.take();
            return Cursor::Hand;
        }
        self.refresh_hot();
        match self.drag {
            Drag::Field(id) => {
                let at = self.field_index(id, x);
                if let (Some(at), Some(f)) = (at, self.panel.field(id)) {
                    f.put(at, true);
                    self.touched_field();
                }
            }
            Drag::Words(id) => {
                if let (Some(at), Some(m)) = (self.words_index(id, x, y), &mut self.mark) {
                    m.2 = at;
                    self.dirty = true;
                }
            }
            Drag::Bar(id, from, was) => {
                if let Some((n, _)) = self.find(id) {
                    let k = n.full / n.r.h;
                    self.scroll_to(id, was + (y - from) * k);
                }
            }
            Drag::None => {}
        }
        match self.at(x, y) {
            Some(PIP) => Cursor::Hand,
            Some(id) => match self.find(id).map(|n| n.0.kind_of) {
                Some(Use::Button) => Cursor::Hand,
                Some(Use::Field | Use::Words | Use::Reading) => Cursor::Text,
                _ => Cursor::Arrow,
            },
            None => Cursor::Arrow,
        }
    }
    /// clicks: 1, 2 for a double click, 3.
    pub fn mouse_down(&mut self, x: f32, y: f32, clicks: u32, held: Held) {
        self.mouse_moved(x, y);
        (self.dirty, self.tip, self.rests.1) = (true, None, f64::INFINITY);
        let mut bar = None;
        if let Some(n) = self.node() {
            n.walk(self.body(), &mut |n, clip| if n.scroll.is_some() && n.full > n.r.h + 0.5 && x >= n.r.right() - 7.0 && n.r.has(x, y) && clip.has(x, y) { bar = Some((n.id, n.scroll.unwrap_or(0.0))) });
        }
        if let Some((id, at)) = bar {
            self.drag = Drag::Bar(id, y, at);
            return;
        }
        let hit = self.at(x, y);
        self.mark = None;
        let kind = hit.and_then(|id| self.find(id)).map(|n| n.0.kind_of);
        match (hit, kind) {
            (Some(id), Some(Use::Field)) => {
                self.focus_on(id, false);
                let at = self.field_index(id, x).unwrap_or(0);
                if let Some(f) = self.panel.field(id) {
                    match clicks {
                        1 => f.put(at, held.shift),
                        2 => f.word(at),
                        _ => f.all(),
                    }
                }
                self.drag = if clicks == 1 { Drag::Field(id) } else { Drag::None };
                self.touched_field();
            }
            (Some(id), Some(Use::Words | Use::Reading)) => {
                self.focus = if kind == Some(Use::Reading) { id } else { 0 };
                self.focus_seen = false;
                let at = self.words_index(id, x, y).unwrap_or(0);
                self.mark = Some((id, at, at));
                if clicks > 1 {
                    let whole = self.laid(id).map(|(l, _, _)| l.part(0, usize::MAX)).unwrap_or_default();
                    let mut f = Field::new(usize::MAX, false);
                    f.text = whole.clone();
                    let byte = f.from_shown(at);
                    if clicks == 2 { f.word(byte) } else { f.all() }
                    let count = |b: usize| whole[..b].encode_utf16().count();
                    self.mark = Some((id, count(f.range().0), count(f.range().1)));
                } else {
                    self.drag = Drag::Words(id);
                }
            }
            (Some(id), _) => {
                self.down = Some(id);
                self.grab = (id == PIP).then_some((x, y));
                (self.focus, self.focus_seen) = (id, false);
            }
            _ => (self.focus, self.focus_seen) = (0, false),
        }
    }
    pub fn mouse_up(&mut self, x: f32, y: f32) {
        self.mouse_moved(x, y);
        (self.drag, self.grab) = (Drag::None, None);
        if let Some(id) = self.down.take() {
            self.dirty = true;
            if self.at(x, y) == Some(id) {
                self.press_on(id);
            }
        }
    }
    /// Somebody takes the character by the tuft. Everything else folds away until it stands again.
    fn take(&mut self) {
        // it may have been up on the bar, and stays where it is seen
        self.spot.1 -= self.raise();
        (self.carried, self.away, self.down, self.grab, self.tip) = (true, false, None, None, None);
        (self.dirty, self.pip_next) = (true, None);
        self.hot.clear();
        self.pip.carry(self.now);
        self.call("carry", Value::Null);
    }
    /// Lets go of it. It is still on its way until `stands`.
    pub fn let_go(&mut self) {
        (self.speed, self.pip_next, self.dirty) = ((0.0, 0.0), None, true);
        self.pip.drop(self.now, 0.12);
    }
    /// It stands where it was let go, and what was open opens again, to where there is room.
    pub fn stands(&mut self) {
        (self.carried, self.dirty, self.mouse) = (false, true, None);
        if self.open {
            self.focus_on(crate::panel::LINE, false); // to write on where they were
        }
    }
    /// It goes out of the way. at_once: without saying goodbye.
    pub fn leave(&mut self, at_once: bool) {
        (self.away, self.pip_next, self.dirty) = (true, None, true);
        self.pip.leave(self.now, at_once);
    }
    /// It is there again.
    pub fn come(&mut self) {
        (self.away, self.pip_next, self.dirty) = (false, None, true);
        self.pip.come(self.now, self.calm);
    }

    /// What a click or Enter on this does.
    pub fn press_on(&mut self, id: Id) {
        self.dirty = true;
        if id == PIP {
            if !self.open && (self.s.running || self.view() == View::Ask) {
                // the panel is not for now. It has noticed
                self.pip_next = None;
                return self.pip.act(Act::Wave(1.0), self.now);
            }
            // the second half of a double click does not undo the first
            if self.now - self.turned >= 350.0 {
                self.turned = self.now;
                if self.open { self.set_open(false) } else { self.call("open", Value::Null) }
            }
            return;
        }
        if let Some(run) = self.find(id).filter(|n| !n.0.off).and_then(|n| n.0.run.clone()) {
            run(self);
        }
    }
    /// by: pixels down.
    pub fn wheel(&mut self, x: f32, y: f32, by: f32) {
        let mut hit = None;
        if let Some(n) = self.node() {
            n.walk(self.body(), &mut |n, clip| if n.scroll.is_some() && n.full > n.r.h + 0.5 && n.r.has(x, y) && clip.has(x, y) { hit = Some(n.id) });
        }
        if let Some(id) = hit {
            self.scroll_to(id, self.scrolls.get(&id).copied().unwrap_or(0.0) + by);
        }
    }
    pub fn scroll_to(&mut self, id: Id, to: f32) {
        let over = self.find(id).map_or(0.0, |(n, _)| (n.full - n.r.h).max(0.0));
        self.scrolls.insert(id, to.clamp(0.0, over));
        self.dirty = true;
    }
    /// How far a list is scrolled at this moment, for building it.
    pub fn scrolled(&mut self, id: Id) -> f32 {
        let to = self.scrolls.get(&id).copied().unwrap_or(0.0);
        if matches!(self.drag, Drag::Bar(..)) {
            return self.ease(id, "scroll", to, 1.0, EASE_OUT);
        }
        self.ease(id, "scroll", to, 140.0, EASE_OUT)
    }

    // ---- text ----

    /// The words of a box as they are laid out, and where they begin.
    pub fn laid(&self, id: Id) -> Option<(Rc<crate::paint::Laid>, f32, f32)> {
        let (n, _) = self.find(id)?;
        let Kind::Text { laid: Some(l), .. } = &n.kind else { return None };
        Some((l.clone(), n.r.x + n.pad[3], n.r.y + n.pad[0] - n.scroll.unwrap_or(0.0)))
    }
    fn words_index(&self, id: Id, x: f32, y: f32) -> Option<usize> {
        self.laid(id).map(|(l, left, top)| l.index(x - left, y - top))
    }
    fn field_index(&mut self, id: Id, x: f32) -> Option<usize> {
        let left = self.find(id)?.0.r.x;
        let f = self.panel.field(id)?;
        let (shown, slid) = (f.shown().text, f.slid.get());
        let at = self.p.text(&shown, crate::panel::WRITTEN, f32::INFINITY, crate::paint::ONE).index(x - left - crate::panel::INSET + slid, 0.0);
        self.panel.field(id).map(|f| f.from_shown(at))
    }
    pub fn touched_field(&mut self) {
        self.caret_since = self.now;
        self.dirty = true;
    }
    /// Whether the caret shows now. Comes back when it changes.
    pub fn caret_on(&mut self) -> bool {
        if !self.active {
            return false;
        }
        if self.blink <= 0.0 {
            return true;
        }
        let n = ((self.now - self.caret_since) / self.blink).floor();
        self.wake(self.caret_since + (n + 1.0) * self.blink);
        n as i64 % 2 == 0
    }
    /// Slides a long text so that the caret shows, and remembers where that is.
    fn find_caret(&mut self) {
        let id = self.focus;
        let Some(r) = self.find(id).filter(|n| n.0.kind_of == Use::Field).map(|n| n.0.r) else { return };
        let (p, room) = (self.p.clone(), r.w - crate::panel::INSET - 4.0);
        if let Some(f) = self.panel.field(id) {
            let shown = f.shown();
            let words = p.text(&shown.text, crate::panel::WRITTEN, f32::INFINITY, crate::paint::ONE);
            let (x, slid) = (words.caret(shown.caret).0, f.slid.get());
            let slid = if x - slid > room { x - room } else if x < slid { x } else { slid };
            f.slid.set(slid.min(words.w - room).max(0.0));
            self.caret_at = Rect::new(r.x + crate::panel::INSET - f.slid.get() + x, r.y + (r.h - 19.0) / 2.0, 1.0, 19.0);
        }
    }
    /// The text field that has the keyboard.
    pub fn field(&mut self) -> Option<&mut Field> {
        let id = self.focus;
        self.panel.field(id)
    }
    pub fn typed(&mut self, c: &str) {
        if let Some(f) = self.field() {
            f.compose = None;
            f.insert(c);
            self.touched_field();
        }
    }
    /// What an input method has so far, and the caret in it. None: it is done.
    pub fn composing(&mut self, text: Option<(String, usize)>) {
        if let Some(f) = self.field() {
            f.compose = text;
            self.touched_field();
        }
    }
    /// What Ctrl+C takes along. cut: and takes it away.
    pub fn copied(&mut self, cut: bool) -> Option<String> {
        if let Some(f) = self.field() {
            if f.secret || f.selected().is_empty() {
                return None;
            }
            let out = f.selected().to_string();
            if cut {
                f.insert("");
                self.touched_field();
            }
            return Some(out);
        }
        let (id, a, b) = self.mark?;
        self.laid(id).map(|(l, _, _)| l.part(a, b)).filter(|s| !s.is_empty())
    }

    // ---- the keyboard ----

    pub fn focus_on(&mut self, id: Id, seen: bool) {
        if self.focus != id {
            if let Some(f) = self.field() {
                f.compose = None;
            }
        }
        (self.focus, self.focus_seen, self.caret_since, self.dirty) = (id, seen, self.now, true);
        if let Some((n, _)) = self.find(id).filter(|_| seen) {
            // brings it into view
            let r = n.r;
            let mut lists = vec![];
            if let Some(root) = self.node() {
                root.walk(self.body(), &mut |l, _| if l.scroll.is_some() && l.full > l.r.h + 0.5 && r.x >= l.r.x && r.x < l.r.right() && l.id != id && holds(l, id) { lists.push((l.id, l.r, l.scroll.unwrap_or(0.0))) });
            }
            for (list, l, at) in lists {
                if r.y < l.y {
                    self.scroll_to(list, at - (l.y - r.y));
                } else if r.bottom() > l.bottom() {
                    self.scroll_to(list, at + r.bottom() - l.bottom());
                }
            }
        }
    }
    /// Everything the keyboard can go to, in order.
    pub fn stops(&self) -> Vec<Id> {
        let mut out = if self.view() == View::Ask { vec![] } else { vec![PIP] };
        if let Some(n) = self.node() {
            n.walk(self.body(), &mut |n, _| if matches!(n.kind_of, Use::Button | Use::Field | Use::Reading) && !n.off && !n.r.empty() { out.push(n.id) });
        }
        out
    }
    pub fn key_down(&mut self, key: Key, held: Held) -> bool {
        self.dirty = true;
        let in_field = self.field().is_some();
        if in_field && self.field().is_some_and(|f| f.compose.is_some()) {
            return false; // the input method has it
        }
        let go = |app: &mut App, by: i32, round: bool| {
            let all = app.stops();
            let n = all.len() as i32;
            if n == 0 {
                return;
            }
            let to = match all.iter().position(|i| *i == app.focus) {
                Some(i) => i as i32 + by,
                None if by > 0 => 0,
                None => n - 1,
            };
            let to = if round { to.rem_euclid(n) } else { to.clamp(0, n - 1) };
            app.focus_on(all[to as usize], true);
            if let Some(f) = app.field() {
                f.all();
            }
        };
        match key {
            Key::Esc if self.open => self.set_open(false),
            Key::Tab => go(self, if held.shift { -1 } else { 1 }, true),
            Key::Down if !self.scroll_reading(40.0) => go(self, 1, false),
            Key::Up if !self.scroll_reading(-40.0) => go(self, -1, false),
            Key::PageDown => { self.scroll_reading(160.0); }
            Key::PageUp => { self.scroll_reading(-160.0); }
            Key::Enter | Key::Space if !in_field => {
                let id = self.focus;
                self.focus_seen = id != 0;
                self.press_on(id);
            }
            Key::Enter => {
                let id = self.focus;
                self.enter_in(id, held);
            }
            _ if in_field => {
                let step = |f: &mut Field| match key {
                    Key::Left => f.step(if held.ctrl { Move::WordLeft } else { Move::Left }, held.shift),
                    Key::Right => f.step(if held.ctrl { Move::WordRight } else { Move::Right }, held.shift),
                    Key::Home => f.step(Move::Start, held.shift),
                    Key::End => f.step(Move::End, held.shift),
                    Key::Back => f.delete(if held.ctrl { Move::WordLeft } else { Move::Left }),
                    Key::Delete => f.delete(if held.ctrl { Move::WordRight } else { Move::Right }),
                    Key::Letter('a') if held.ctrl => f.all(),
                    Key::Letter('z') if held.ctrl && held.shift => f.redo(),
                    Key::Letter('z') if held.ctrl => f.undo(),
                    Key::Letter('y') if held.ctrl => f.redo(),
                    _ => {}
                };
                if let Some(f) = self.field() {
                    step(f);
                }
                self.touched_field();
            }
            Key::Right => go(self, 1, false),
            Key::Left => go(self, -1, false),
            _ => return false,
        }
        true
    }
    /// Moves a long script that has the keyboard.
    fn scroll_reading(&mut self, by: f32) -> bool {
        let id = self.focus;
        if self.find(id).is_none_or(|(n, _)| n.kind_of != Use::Reading) {
            return false;
        }
        self.scroll_to(id, self.scrolls.get(&id).copied().unwrap_or(0.0) + by);
        true
    }
    /// The hint of a bar in a chart.
    fn tip_under(&self) -> Option<(Id, String)> {
        let (x, y) = self.mouse.filter(|_| self.down.is_none())?;
        let (n, clip) = self.find(crate::card::picture()).filter(|n| n.1.has(x, y))?;
        let Kind::Picture(s, _) = &n.kind else { return None };
        let i = s.tips.iter().position(|t| t.0.has(x - n.r.x, y - n.r.y)).filter(|_| !clip.empty())?;
        Some((nth("card/tip", i), s.tips[i].1.clone()))
    }
    /// The hint of what the mouse rests on, once it has rested there.
    fn find_hint(&mut self) {
        let under = self.mouse.filter(|_| self.down.is_none()).and_then(|(x, y)| self.at(x, y));
        let words = under.and_then(|id| self.find(id)).map(|n| n.0.hint.clone()).unwrap_or_default();
        let (id, words) = if words.is_empty() { self.tip_under().unwrap_or_default() } else { (under.unwrap_or(0), words) };
        if id != self.rests.0 {
            (self.rests, self.tip) = ((id, self.now), None);
        }
        if id == 0 || self.tip.is_some() {
            return;
        }
        if self.now - self.rests.1 < RESTS {
            return self.wake(self.rests.1 + RESTS);
        }
        let Some((x, y)) = self.mouse else { return };
        let t = self.p.text(&words, HINT, 300.0, crate::paint::ALL);
        let (w, h) = (t.w + 16.0, t.h + 10.0);
        let r = self.room;
        let low = if y + 22.0 + h > r.bottom().min(self.inner.1) { y - h - 8.0 } else { y + 22.0 };
        self.tip = Some((t, Rect::new((x - w / 2.0).min(r.right().min(self.inner.0) - w - 1.0).max(r.x.max(0.0) + 1.0).round(), low.round(), w, h)));
    }
}
fn holds(n: &Node, id: Id) -> bool {
    n.kids.iter().any(|k| k.id == id || holds(k, id))
}
/// How much of a view on its way in is there, and how far below its place it is.
fn entered(now: f64, born: f64, late: f64) -> (f32, f32) {
    let k = SETTLE.at(((now - born - late) / 180.0) as f32);
    (k, 4.0 * (1.0 - k))
}
/// The name of a box in a list.
pub fn nth(name: &str, n: impl std::fmt::Display) -> Id {
    id(&format!("{name}/{n}"))
}
