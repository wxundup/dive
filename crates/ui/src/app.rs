//! What is in Dive's window, without the window: what is shown, how it moves from one thing to the next, and what mouse and keyboard do in it.
//! It is told the time, so tests can play it at any speed and draw it into pictures.
use crate::boxes::{Id, Kind, Node, Run, Use, id};
use crate::field::{Field, Move};
use crate::paint::{Canvas, Color, EASE_OUT, Ease, Matrix3x2, Paint, Rect, SETTLE, rgb};
use crate::panel::Panel;
use crate::setup::{At, Setup};
use crate::state::State;
use accesskit::Role;
use dive_types::{Value, json};
use std::collections::HashMap;
use std::rc::Rc;

/// The colors of the window: those of the page in the film, or its dark ground where Windows is dark.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Look {
    pub dark: bool,
    pub ground: Color,
    pub ink: Color,
    /// words of less weight, and what stands in an empty field
    pub soft: Color,
    /// around a field, and between two rows
    pub edge: Color,
    pub rule: Color,
    /// under the mouse, and what is picked
    pub hover: Color,
    pub picked: Color,
    /// the one that is meant to be pressed, and its words
    pub main: Color,
    pub on_main: Color,
    pub accent: Color,
    pub asks: Color,
}
pub const LIGHT: Look = Look { dark: false, ground: rgb(0xffffff), ink: rgb(0x0b2630), soft: rgb(0x48606a), edge: rgb(0x8fa5ac), rule: rgb(0xd5dfe2), hover: rgb(0xf0f4f5), picked: rgb(0xffe9e1), main: rgb(0x0b2630), on_main: rgb(0xffffff), accent: rgb(0xff5426), asks: rgb(0xffce2e) };
pub const DARK: Look = Look { dark: true, ground: rgb(0x0c3440), ink: rgb(0xffffff), soft: rgb(0xa9cdd6), edge: rgb(0x5f8d99), rule: rgb(0x1f4d5a), hover: rgb(0x154250), picked: rgb(0x4a3f3d), main: rgb(0xffffff), on_main: rgb(0x0b2630), accent: rgb(0xff5426), asks: rgb(0xffce2e) };

/// The shape itself, and the head of the window that it becomes.
pub const ORANGE: Color = rgb(0xff5426);
/// What stands on it, in both looks.
pub const ON_ORANGE: Color = rgb(0x0b2630);

/// How long the mouse rests on something before its hint shows, in milliseconds.
const RESTS: f64 = 600.0;
const HINT: crate::paint::Type = crate::paint::Type::new(crate::paint::Face::Text, 13.0);
/// Milliseconds between two pictures of something that only turns in its place.
const LOOPS: f64 = 15.0;
/// The list below the head of the window, which scrolls.
pub const BODY: Id = 31;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Page {
    History,
    Settings,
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
    /// it is between the dot and the window
    pub moves: bool,
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Cursor {
    Arrow,
    Hand,
    Text,
    /// at an edge of the window: left or right, up or down
    Pulls(i32, i32),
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

/// How long the dot takes to become the window, and back, in milliseconds.
const OPENS: f64 = 460.0;
const CLOSES: f64 = 300.0;
/// How long the usual window takes to come up after the setup.
const COMES: f64 = 460.0;
/// Leaves its place at once and settles long, and on the way back hurries at the end.
const LEAVES: Ease = Ease(0.35, 0.0, 0.15, 1.0);
/// The corners of the window, and of the ground that comes up in it.
const CORNERS: f32 = 26.0;
const SHEET: f32 = 20.0;
/// How far its shadow reaches around it.
pub const SHADOW: f32 = 14.0;
/// How much of a way is done, where only the part between a and b counts.
fn part(k: f32, a: f32, b: f32) -> f32 {
    ((k - a) / (b - a)).clamp(0.0, 1.0)
}
fn between(a: f32, b: f32, k: f32) -> f32 {
    a + (b - a) * k
}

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
    pub l: Look,
    pub open: bool,
    /// from the dot, 0, to the window, 1
    way: Tween,
    /// where the dot is that it comes from and goes back to, seen from the corner of the window, and its radius
    pub dot: (f32, f32, f32),
    /// where the corner of all this is in the window that shows it
    pub off: (f32, f32),
    pub page: Page,
    pub panel: Panel,
    /// size of the window in Dive's own pixels
    pub inner: (f32, f32),
    pub now: f64,
    /// milliseconds since 1970 at 0 of the own clock
    pub epoch0: f64,
    /// no movement: the system is set to show none
    pub calm: bool,
    /// fingers slide the list along: it stays right under them. The turns of a wheel are made smooth instead
    pub slides: bool,
    /// the window has the keyboard
    pub active: bool,
    /// time the caret shows and does not, 0: it does not blink
    pub blink: f64,
    pub root: Option<Node>,
    pub setup: Option<Setup>,
    /// when the setup was over and the usual window came up in its place
    pub comes: f64,
    pub calls: Vec<(&'static str, Value)>,
    pub focus: Id,
    pub focus_seen: bool,
    /// brought into view with the next frame
    pub show: Option<Id>,
    /// A row that opens. The list follows until all of it is in sight, or its first line is at the top.
    pub opens: Option<Id>,
    pub mark: Option<(Id, usize, usize)>,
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
    caret_since: f64,
    pub scrolls: HashMap<Id, f32>,
    /// what the mouse rests on and since when, and the hint that shows for it
    rests: (Id, f64),
    pub tip: Option<(Rc<crate::paint::Laid>, Rect)>,
    /// where the caret of the text being written is, for the window of an input method
    pub caret_at: Rect,
}

impl App {
    pub fn new(p: Rc<Paint>, inner: (f32, f32), now: f64, epoch: f64, calm: bool) -> App {
        App {
            p, s: State::default(), l: LIGHT, open: false, way: Tween { from: 0.0, to: 0.0, began: now - CLOSES, ms: CLOSES, ease: LEAVES, seen: 0 }, dot: (inner.0 - 34.0, inner.1 - 34.0, 7.0), off: (0.0, 0.0), page: Page::History, panel: Panel::default(), inner, now, epoch0: epoch - now, calm, slides: false, active: false, blink: 530.0, root: None, setup: None, comes: f64::NEG_INFINITY, calls: vec![],
            focus: 0, focus_seen: false, show: None, opens: None, mark: None, tweens: HashMap::new(), count: 0, dirty: true, moving: false, living: false, next: 0.0, hot: vec![], down: None, drag: Drag::None, mouse: None,
            caret_since: now, scrolls: HashMap::new(), rests: (0, now), tip: None, caret_at: Rect::default(),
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
        n.focus = self.ring(id, self.l.ink);
        n
    }

    // ---- messages ----

    /// One message of the core.
    pub fn message(&mut self, m: &Value) {
        if m["type"] == "level" { return self.voice(m["value"].as_f64().unwrap_or(0.0) as f32) }
        let ran = self.s.running;
        let (settings, hears) = (m["type"] == "settings", self.s.set("mode") != "key");
        if !self.s.take(m, self.now, self.epoch()) {
            return;
        }
        if self.s.running && !ran { self.setup_sees_a_task() }
        if settings {
            self.panel.settings_came(&self.s);
            if hears && self.s.set("mode") == "key" && self.open && self.page == Page::Settings {
                self.call("end_teaching", Value::Null);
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
        let k = self.unfolded();
        // half way back it takes half as long
        let ms = if self.calm { 0.0 } else if on { OPENS } else { CLOSES };
        self.way = Tween { from: k, to: on as u8 as f32, began: self.now, ms: ms * if on { 1.0 - k } else { k } as f64, ease: if on { SETTLE } else { LEAVES }, seen: 0 };
        if on {
            (self.page, self.panel) = (Page::History, Panel::new(&self.s));
            self.scrolls.clear();
            self.tweens.clear();
            self.focus_on(if self.s.phase == "asking" { crate::panel::YES } else { crate::panel::LINE }, false);
            self.setup = None;
            if self.s.setup { self.begin_setup(if self.s.install.is_some() { At::Install } else { At::Hello }) }
        } else {
            self.left_settings();
            (self.focus, self.focus_seen, self.mark, self.tip, self.down, self.drag) = (0, false, None, None, None, Drag::None);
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
        (self.active, self.dirty, self.caret_since) = (on, true, self.now);
    }

    // ---- what shows ----

    /// How much of a window it is now: 0 is the dot.
    pub fn unfolded(&self) -> f32 {
        if self.now >= self.way.began + self.way.ms { self.way.to } else { self.way.at(self.now) }
    }
    /// The way begins so many milliseconds from now. Without animations there is none, and the window that is there already must not be the dot once more.
    pub fn begins(&mut self, later: f64) {
        self.way.began = self.now + if self.calm { 0.0 } else { later };
    }
    /// The mouse holds something in here.
    pub fn holds(&self) -> bool {
        self.down.is_some() || self.drag != Drag::None
    }
    /// It is the dot again, and nothing of the window is left.
    pub fn gone(&self) -> bool {
        !self.open && self.unfolded() <= 0.0
    }
    /// The orange shape at this moment, and how round it is.
    pub fn shape(&self) -> (Rect, f32) {
        let (k, (x, y, r)) = (self.unfolded(), self.dot);
        // it gets wide a moment before it gets high
        let (a, b) = (part(k, 0.0, 0.92), part(k, 0.06, 1.0));
        let (left, right) = (between(x - r, 0.0, a), between(x + r, self.inner.0, a));
        let (top, bottom) = (between(y - r, 0.0, b), between(y + r, self.inner.1, b));
        let shape = Rect::new(left, top, right - left, bottom - top);
        (shape, between(shape.w.min(shape.h) / 2.0, CORNERS, part(k, 0.1, 0.8)))
    }
    /// Moves everything on to this moment. Says what to draw again, and when to come back.
    pub fn frame(&mut self, now: f64) -> Frame {
        self.now = now;
        let (mut damage, due) = (Rect::default(), self.next <= now);
        if self.dirty || self.moving || self.living || due {
            let only_living = self.living && !self.dirty && !self.moving && !due;
            (self.dirty, self.moving, self.living, self.next) = (false, false, false, f64::INFINITY);
            self.count += 1;
            self.moving = self.now < self.way.began + self.way.ms || self.now < self.comes + COMES;
            if self.open { self.build() }
            let seen = self.count;
            self.tweens.retain(|_, t| t.seen == seen);
            damage = if only_living && !self.moving { self.alive().iter().fold(damage, |a, r| a.around(r)) } else { self.everything() };
        }
        let next = if self.moving || self.dirty { now } else { self.next.min(if self.living { now + LOOPS } else { f64::INFINITY }) };
        Frame { damage: damage.both(&self.everything()), next, moves: self.unfolded() != self.open as u8 as f32 }
    }
    pub fn everything(&self) -> Rect {
        Rect::new(0.0, 0.0, self.inner.0, self.inner.1)
    }
    fn alive(&self) -> Vec<Rect> {
        let mut out = vec![];
        if let Some(n) = &self.root {
            n.walk(self.everything(), &mut |n, clip| if n.alive { out.push(n.r.grow(3.0).both(&clip)) });
        }
        out
    }
    fn build(&mut self) {
        let mut node = if self.sets_up() { self.setup_view() } else { self.window_view() };
        node.lay_out(&self.p, 0.0, 0.0, Some(self.inner.0));
        self.root = Some(node);
        if self.sets_up() { self.setup_moves() }
        if !self.moving {
            // a list that got shorter has less to scroll
            let mut most = vec![];
            if let Some(n) = &self.root {
                n.walk(self.everything(), &mut |n, _| if n.scroll.is_some() { most.push((n.id, (n.full - n.r.h).max(0.0))) });
            }
            for (id, most) in most {
                if self.scrolls.get(&id).is_some_and(|v| *v > most) {
                    self.scrolls.insert(id, most);
                    self.dirty = true;
                }
            }
        }
        if let Some(y) = self.show.take().and_then(|id| self.find(id)).map(|n| n.0.r.y) {
            let top = crate::panel::TOP + 60.0;
            self.scroll_to(BODY, self.scrolls.get(&BODY).copied().unwrap_or(0.0) + y - top);
        }
        if let Some(row) = self.opens {
            if let (Some(r), Some((l, at))) = (self.find(row).map(|n| n.0.r), self.find(BODY).map(|n| (n.0.r, n.0.scroll.unwrap_or(0.0)))) {
                let more = (r.bottom() - l.bottom()).min(r.y - l.y);
                if more > 0.5 { self.scroll_to(BODY, at + more) }
            }
            if !self.moving { self.opens = None }
        }
        self.refresh_hot();
        self.find_caret();
        self.find_hint();
    }
    pub fn draw(&self, c: &Canvas) {
        let (k, (shape, round)) = (self.unfolded(), self.shape());
        let far = part(k, 0.3, 1.0);
        if far > 0.0 && !self.calm {
            // where the window itself lies over it nobody sees it
            c.around(shape.grow(-0.3 * round - 1.0), |c| for i in 1..=7 {
                let by = i as f32 * SHADOW / 7.0;
                c.fill(Rect::new(shape.x, shape.y + 3.0, shape.w, shape.h).grow(by - 3.0), round + by, rgb(0x06181f).alpha(0.035 * far));
            });
        }
        if self.sets_up() { self.draw_setup(c, shape, round); return self.draw_tip(c) }
        let k = if self.calm { k } else { k.min(0.34 + 0.66 * SETTLE.at(((self.now - self.comes) / COMES).clamp(0.0, 1.0) as f32)) };
        // the ground comes up from the foot of it. Both are only drawn where they show, so that neither has an edge of the other
        let (up, there) = (part(k, 0.34, 1.0), part(k, 0.62, 1.0));
        let top = between(shape.bottom(), crate::panel::TOP, up);
        let (over, below) = (Rect::new(-1e4, -1e4, 2e4, 1e4 + top + SHEET), Rect::new(-1e4, top + SHEET, 2e4, 1e4));
        if up <= 0.0 { c.fill(shape, round, ORANGE) } else {
            c.clip(over, |c| {
                c.fill(shape, round, ORANGE);
                c.inside(shape, round, |c| c.fill(Rect::new(shape.x, top, shape.w, SHEET * 3.0), SHEET, self.l.ground));
            });
            c.clip(below, |c| c.fill(shape, round, self.l.ground));
        }
        // what stands on each of the two goes along with it
        if let Some(n) = self.root.as_ref().filter(|_| there > 0.0) {
            let draw = |c: &Canvas| for (i, n) in n.kids.iter().enumerate() {
                let down = if i == 0 { shape.y - (1.0 - there) * 10.0 } else { top - crate::panel::TOP + (1.0 - there) * 14.0 };
                c.with(Matrix3x2::translation(shape.x, down), |c| c.faint(there, |c| n.draw_on(c)));
            };
            c.inside(shape, round, draw);
        }
        self.draw_tip(c);
    }
    fn draw_tip(&self, c: &Canvas) {
        if let Some((t, r)) = &self.tip {
            c.fill(*r, 6.0, self.l.main);
            c.text(t, r.x + 8.0, r.y + 5.0, self.l.on_main);
        }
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

    pub fn mouse_at(&self) -> Option<(f32, f32)> { self.mouse.filter(|_| self.open) }
    /// The part at the top that carries the window, where nothing stands in it that can be clicked.
    pub fn grip(&self) -> f32 { if self.sets_up() { crate::setup::GRIP } else { crate::panel::TOP } }
    fn node(&self) -> Option<&Node> {
        self.root.as_ref().filter(|_| self.open)
    }
    /// The box with this name, and the part of the window it shows in.
    pub fn find(&self, id: Id) -> Option<(&Node, Rect)> {
        let mut out = None;
        self.node()?.walk(self.everything(), &mut |n, clip| if n.id == id && id != 0 { out = Some((n, clip)) });
        out
    }
    /// The innermost thing at this place that does something.
    pub fn at(&self, x: f32, y: f32) -> Option<Id> {
        let mut out = None;
        if let Some(n) = self.node() {
            n.walk(self.everything(), &mut |n, clip| if n.kind_of != Use::Area && !n.off && n.r.has(x, y) && clip.has(x, y) { out = Some(n.id) });
        }
        out
    }
    fn refresh_hot(&mut self) {
        let mut hot = vec![];
        if let (Some((x, y)), Some(n)) = (self.mouse, self.node()) {
            n.walk(self.everything(), &mut |n, clip| if n.id != 0 && n.r.has(x, y) && clip.has(x, y) { hot.push(n.id) });
        }
        if hot != self.hot {
            self.hot = hot;
            self.dirty = true;
        }
    }
    pub fn mouse_left(&mut self) {
        self.mouse = None;
        self.refresh_hot();
    }
    pub fn mouse_moved(&mut self, x: f32, y: f32) -> Cursor {
        self.mouse = Some((x, y));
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
            n.walk(self.everything(), &mut |n, clip| if n.scroll.is_some() && n.full > n.r.h + 0.5 && x >= n.r.right() - 7.0 && n.r.has(x, y) && clip.has(x, y) { bar = Some((n.id, n.scroll.unwrap_or(0.0))) });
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
                (self.focus, self.focus_seen) = (id, false);
            }
            _ => {
                (self.focus, self.focus_seen) = (0, false);
                self.pokes(x, y);
            }
        }
    }
    pub fn mouse_up(&mut self, x: f32, y: f32) {
        self.mouse_moved(x, y);
        self.drag = Drag::None;
        if let Some(id) = self.down.take() {
            self.dirty = true;
            if self.at(x, y) == Some(id) {
                self.press_on(id);
            }
        }
    }
    /// What a click or Enter on this does.
    pub fn press_on(&mut self, id: Id) {
        self.dirty = true;
        if let Some(run) = self.find(id).filter(|n| !n.0.off).and_then(|n| n.0.run.clone()) {
            run(self);
        }
    }
    /// by: pixels down.
    pub fn wheel(&mut self, x: f32, y: f32, by: f32) {
        let mut hit = None;
        if let Some(n) = self.node() {
            n.walk(self.everything(), &mut |n, clip| if n.scroll.is_some() && n.full > n.r.h + 0.5 && n.r.has(x, y) && clip.has(x, y) { hit = Some(n.id) });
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
        if self.slides || matches!(self.drag, Drag::Bar(..)) {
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
    /// Where a letter of what is written stands, by its place in it (UTF-16).
    pub fn letter(&mut self, at: usize) -> Option<Rect> {
        let r = self.find(self.focus).filter(|n| n.0.kind_of == Use::Field)?.0.r;
        let f = self.field()?;
        let (shown, slid) = (f.shown().text, f.slid.get());
        let x = self.p.text(&shown, crate::panel::WRITTEN, f32::INFINITY, crate::paint::ONE).caret(at).0;
        Some(Rect::new(r.x + crate::panel::INSET - slid + x, r.y + (r.h - 19.0) / 2.0, 1.0, 19.0))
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
                root.walk(self.everything(), &mut |l, _| if l.scroll.is_some() && l.full > l.r.h + 0.5 && r.x >= l.r.x && r.x < l.r.right() && l.id != id && holds(l, id) { lists.push((l.id, l.r, l.scroll.unwrap_or(0.0))) });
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
        let mut out = vec![];
        if let Some(n) = self.node() {
            n.walk(self.everything(), &mut |n, _| if matches!(n.kind_of, Use::Button | Use::Field | Use::Reading) && !n.off && !n.r.empty() { out.push(n.id) });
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
            Key::PageDown => if !self.scroll_reading(160.0) { self.scroll_by(self.inner.1 * 0.7) },
            Key::PageUp => if !self.scroll_reading(-160.0) { self.scroll_by(self.inner.1 * -0.7) },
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
    fn scroll_by(&mut self, by: f32) {
        self.scroll_to(BODY, self.scrolls.get(&BODY).copied().unwrap_or(0.0) + by);
    }
    /// The hint of what the mouse rests on, once it has rested there.
    fn find_hint(&mut self) {
        let under = self.mouse.filter(|_| self.down.is_none()).and_then(|(x, y)| self.at(x, y));
        let words = under.and_then(|id| self.find(id)).map(|n| n.0.hint.clone()).unwrap_or_default();
        let id = if words.is_empty() { 0 } else { under.unwrap_or(0) };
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
        let low = if y + 22.0 + h > self.inner.1 { y - h - 8.0 } else { y + 22.0 };
        self.tip = Some((t, Rect::new((x - w / 2.0).min(self.inner.0 - w - 4.0).max(4.0).round(), low.round(), w, h)));
    }
}
fn holds(n: &Node, id: Id) -> bool {
    n.kids.iter().any(|k| k.id == id || holds(k, id))
}
/// The name of a box in a list.
pub fn nth(name: &str, n: impl std::fmt::Display) -> Id {
    id(&format!("{name}/{n}"))
}
