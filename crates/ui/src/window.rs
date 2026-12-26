//! Dive's own window, which is there while it is open, and the thread that has it, the handles over the shape and the icon next to the clock.
//! While it is closed nothing runs here: a message of the core is taken in, and the thread sleeps again.
//! How the window is made and what the system says to it is in a file for each system.
use crate::app::{App, Cursor, DARK, Held, Key, LIGHT, SHADOW};
use crate::boxes::Use;
use crate::hold::{Holds, Mouse, What};
use crate::paint::{Paint, Rect, Result};
use crate::panel::{KEY, YES};
use crate::reader;
use crate::state::{Claude, State};
use crate::tray::{self, Face, Icon};
use accesskit::ActionRequest;
use dive_types::{MAC, Value, json};
use parking_lot::Mutex;
use std::cell::RefCell;
use std::collections::VecDeque;
use std::sync::Arc;
use std::time::{Duration, Instant};

#[cfg(target_os = "macos")]
mod mac;
#[cfg(windows)]
mod win;
#[cfg(target_os = "macos")]
use mac as sys;
#[cfg(windows)]
use win as sys;
pub(crate) use sys::*;

/// Size of what is in the window when it opens for the first time, and the least it can be, in Dive's own pixels.
const SIZE: (f32, f32) = (480.0, 640.0);
const LEAST: (f32, f32) = (400.0, 420.0);
/// How far the middle of the dot is from the two edges of the window that it opens at, and how near the window gets to the edges of the screen.
const INSIDE: f32 = 24.0;
const EDGE: f32 = 8.0;
/// How far around its edges the window can be taken there to size it.
const PULLS: f32 = 6.0;
/// How long the last picture stays while the shape on the glass takes over, in milliseconds.
const HANDS_OVER: f64 = 70.0;
/// The way begins so much later than the first picture: by then the shape on the glass is gone.
const WAITS: f64 = 25.0;
/// What pictures are drawn with takes 100 ms to make. It is made when the mouse comes to the dot, and kept for so long without a window.
const KEEPS: f64 = 30_000.0;
/// How far the mouse has to move on the dot until it carries it instead of clicking it.
const TAKES: i32 = 4;
/// So near to its first place, in the corner above the clock, it goes back to it.
const HOME: f32 = 26.0;
/// How far that is from both edges of the part of a screen the task bar leaves, as in the glass.
const CORNER: f32 = 34.0;
/// How long the handles stay out of the way of Dive's own mouse, in milliseconds.
const YIELDS: f64 = 700.0;

type Call = Arc<dyn Fn(&str, Value) + Send + Sync>;

/// For tests: a window far off the screen, without the keyboard, the icon next to the clock, and what other windows do. dpi: as on a screen with this one.
#[derive(Clone, Copy, Debug, Default)]
pub struct Options {
    pub corner: Option<(i32, i32)>,
    pub dpi: Option<u32>,
    /// no icon next to the clock, for the installer
    pub bare: bool,
}
/// Where the shape is, as the glass tells it. All in screen pixels: left, top, right, bottom.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Dot {
    /// where it can be clicked and carried
    pub at: Option<[i32; 4]>,
    /// how large it looks, from its middle, in screen pixels
    pub r: f32,
    /// it is the period of words, which it carries along
    pub words: bool,
    /// what it shows, in words
    pub says: String,
    /// yes and no, next to a question
    pub answers: Option<[[i32; 4]; 2]>,
    /// a film or a game fills the screen
    pub hidden: bool,
}
/// What others need to know about the window.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Seen {
    pub open: bool,
    pub frame: Option<[i32; 4]>,
    /// where the button is that allows what Dive asks about, while the window shows it
    pub allow: Option<[i32; 4]>,
    pub window: isize,
    /// those over the shape
    pub handles: [isize; 3],
    /// pictures drawn so far
    pub drawn: u64,
}
enum In {
    Message(Value),
    Open,
    Dot(Dot),
    /// the handles are gone for a moment
    Way,
    Stop,
    /// from a screen reader. True: at the shape
    Act(bool, ActionRequest),
}
struct Post {
    all: Mutex<VecDeque<In>>,
    seen: Mutex<Seen>,
    /// rings when there is something to do
    bell: Bell,
}
impl Post {
    fn put(&self, m: In) {
        self.all.lock().push_back(m);
        self.bell.ring();
    }
}
/// Runs on a thread of its own until this is dropped. On a Mac that is the main thread, because windows belong to it.
pub struct Ui {
    post: Arc<Post>,
    runs: Runs,
}
impl Ui {
    /// call: what is done in it, by name and value. Called one after the other on a thread of its own.
    /// at_once: the same for what cannot wait, called right from the window: "drag" with a place or nothing, "home" with a place on a screen and how far across and down it.
    pub fn start(call: Call, at_once: Call, options: Options) -> Ui {
        let post = Arc::new(Post { all: Default::default(), seen: Default::default(), bell: Bell::new() });
        let (to, from) = std::sync::mpsc::channel::<(String, Value)>();
        let _ = std::thread::Builder::new().name("dive-calls".into()).spawn(move || for (name, value) in from {
            if name == "run" {
                // typed commands are about the window behind this one, so that comes back to the front first
                std::thread::sleep(Duration::from_millis(120));
            }
            call(&name, value);
        });
        let runs = Runs::start(post.clone(), to, at_once, options);
        Ui { post, runs }
    }
    /// One message of the core.
    pub fn send(&self, m: Value) {
        self.post.put(In::Message(m));
    }
    /// Opens the window with the keyboard in it.
    pub fn open(&self) {
        self.post.put(In::Open);
    }
    pub fn dot(&self, d: Dot) {
        self.post.put(In::Dot(d));
    }
    /// Dive's own mouse is about to click somewhere: nothing of this may lie there. Comes back once it is out of the way.
    pub fn give_way(&self) {
        if hidden(self.seen().handles) {
            self.post.put(In::Way);
        }
    }
    pub fn seen(&self) -> Seen {
        *self.post.seen.lock()
    }
}
impl Drop for Ui {
    fn drop(&mut self) {
        self.post.put(In::Stop);
        self.runs.end();
    }
}

// ---- what comes from the system ----

pub(crate) enum Event {
    /// in the window, and on the screen
    Move(i32, i32, i32, i32),
    Left,
    /// and what tells whether it is a double click: when it was, or on a Mac how many there were
    Down(i32, i32, u32),
    Up(i32, i32),
    /// how far down, in Dive's own pixels, and whether fingers slide it along
    Wheel(i32, i32, f32, bool),
    Key(Press),
    Text(String),
    Compose(Option<(String, usize)>),
    Active(bool),
    Size,
    /// another screen with other pixels: how many to an inch
    Dpi(u32),
    Close,
    /// other screens, another size, other settings
    Screens,
    /// something else came to the front
    Front,
    Reader,
    /// the mouse on the shape, in screen pixels
    Hold(What, Mouse, i32, i32),
}
thread_local! {
    static EVENTS: RefCell<VecDeque<Event>> = const { RefCell::new(VecDeque::new()) };
}
pub(crate) fn push(e: Event) {
    EVENTS.with(|q| q.borrow_mut().push_back(e));
}
// ---- the window ----

/// The window while it is open.
struct Room {
    app: App,
    glass: Option<Glass>,
    h: Hand,
    scale: f32,
    /// when something has to be drawn next
    next: f64,
    /// the panel on the screen, and the window, which is larger by the shadow, and while it opens and closes also reaches to the dot
    panel: Area,
    whole: Area,
    /// all of the window has to be drawn anew
    all: bool,
    /// how the mouse holds it: which edges it pulls, or none of them to carry it, where it was then, and where the panel was
    pulled: Option<((i32, i32), (i32, i32), Area)>,
    /// it is only the dot again, and goes at this time
    ends: f64,
    told: f64,
    ime: Option<bool>,
    /// it was made for the setup, so its size is not theirs
    sets_up: bool,
    /// it lies over all other windows. While they set Dive up it does not, because a browser or the settings of the system come up then
    lies: bool,
}
struct Window {
    post: Arc<Post>,
    to: std::sync::mpsc::Sender<(String, Value)>,
    at_once: Call,
    options: Options,
    own: Own,
    state: State,
    room: Option<Room>,
    /// what the next window is drawn with, and until when it is kept
    spare: Option<(std::rc::Rc<Paint>, f64)>,
    holds: Holds,
    dot: Dot,
    began: Instant,
    /// where the mouse was pressed on the dot, and whether it carries it since
    press: Option<(i32, i32, bool)>,
    turned: f64,
    /// until when the handles are out of the way of Dive's own mouse
    yields: f64,
    /// the screen the dot is on, and the window it was carried away from: until another one comes to the front it stays
    screen: Screen,
    stays: Hand,
    /// which window was in front before this one
    back: Hand,
    /// how large they have made it, in Dive's own pixels
    was: Option<(f32, f32)>,
    /// where the dot last rested, and how large it was
    rested: Option<(i32, i32, f32)>,
    clicks: (u32, i32, i32, u32),
    eat: bool,
    icon: Option<Icon>,
    face: Option<(bool, bool)>,
    seen: Seen,
}
/// Both of them.
fn around(a: Area, b: Area) -> Area {
    Area { left: a.left.min(b.left), top: a.top.min(b.top), right: a.right.max(b.right), bottom: a.bottom.max(b.bottom) }
}
fn grown(a: Area, by: i32) -> Area {
    Area { left: a.left - by, top: a.top - by, right: a.right + by, bottom: a.bottom + by }
}
impl Window {
    fn new(post: Arc<Post>, to: std::sync::mpsc::Sender<(String, Value)>, at_once: Call, options: Options, own: Own, holds: Holds) -> Window {
        let mut me = Window {
            post, to, at_once, options, own, state: State::default(), room: None, spare: None, holds, dot: Dot::default(), began: Instant::now(), press: None, turned: -1e6, yields: 0.0, screen: Screen::default(), stays: Hand::default(),
            back: Hand::default(), was: None, rested: None, clicks: (0, 0, 0, 0), eat: false, icon: None, face: None, seen: Seen::default(),
        };
        me.seen.handles = me.holds.all.map(number);
        me.publish();
        if options.corner.is_none() && !options.bare {
            let post = me.post.clone();
            let to = Mutex::new(me.to.clone());
            me.icon = Some(Icon::start(Arc::new(move |name: &str, v: Value| if name == "open" { post.put(In::Open) } else {
                let _ = to.lock().send((name.into(), v));
            })));
        }
        me.tray();
        me
    }
    fn now(&self) -> f64 {
        self.began.elapsed().as_secs_f64() * 1000.0
    }
    /// Does all there is to do. How many milliseconds nothing will be, None when it is over.
    fn turn(&mut self) -> Option<u32> {
        loop {
            let next = self.post.all.lock().pop_front();
            self.tick();
            match next {
                Some(In::Stop) => return None,
                Some(In::Message(m)) => self.message(m),
                Some(In::Open) => self.open(true),
                Some(In::Dot(d)) => {
                    if let Some([l, t, r, b]) = d.at.filter(|_| !d.words) { self.rested = Some(((l + r) / 2, (t + b) / 2, if d.r > 0.0 { d.r } else { (r - l) as f32 / 4.0 })) }
                    self.dot = d;
                    self.holding();
                    self.tell_at_the_dot();
                }
                Some(In::Way) => {
                    self.yields = self.now() + YIELDS;
                    self.holds.hide();
                    if self.press.take().is_some_and(|p| p.2) {
                        // the mouse goes elsewhere now, and must not take it along
                        (self.at_once)("drag", Value::Null);
                    }
                }
                Some(In::Act(true, a)) if a.action == accesskit::Action::Click => match a.target_node.0 {
                    reader::OPEN => self.clicked(),
                    reader::ALLOW => self.answer(true),
                    reader::CANCEL => self.answer(false),
                    _ => {}
                },
                Some(In::Act(true, _)) => {}
                Some(In::Act(false, a)) => if let Some(r) = &mut self.room {
                    reader::act(&mut r.app, a);
                    r.next = 0.0;
                },
                None => break,
            }
            self.calls();
        }
        while let Some(e) = EVENTS.with(|q| q.borrow_mut().pop_front()) {
            self.tick();
            self.event(e);
            self.calls();
        }
        let now = self.now();
        if self.yields > 0.0 && now >= self.yields {
            // Dive has clicked, and theirs may touch it again
            self.yields = 0.0;
            self.holding();
        }
        if self.spare.as_ref().is_some_and(|s| now >= s.1) { self.spare = None }
        if self.room.as_ref().is_some_and(|r| now >= r.next) && self.can_be_seen() && self.ready() {
            self.draw(now);
            self.calls();
        }
        let wake = [self.room.as_ref().map(|r| r.next).filter(|_| self.can_be_seen()), Some(self.yields).filter(|t| *t > 0.0), self.spare.as_ref().map(|s| s.1)].into_iter().flatten().fold(f64::INFINITY, f64::min);
        Some(if wake.is_finite() { (wake - self.now()).max(0.0).ceil() as u32 } else { u32::MAX })
    }
    fn tick(&mut self) {
        let now = self.now();
        if let Some(r) = &mut self.room {
            r.app.now = now;
        }
    }
    fn can_be_seen(&self) -> bool {
        self.room.as_ref().is_some_and(|r| !is_small(r.h))
    }
    fn draw(&mut self, now: f64) {
        let Some(r) = &mut self.room else { return };
        if now >= r.ends { return self.shut() }
        let f = r.app.frame(now);
        let lies = !r.app.sets_up();
        if lies != r.lies {
            r.lies = lies;
            if self.options.corner.is_none() { lie_over(r.h, lies) }
        }
        r.next = f.next;
        if r.app.open && !f.moves && r.whole != grown(r.panel, (SHADOW * r.scale).ceil() as i32) {
            // it is all there, so the window needs no more room than that
            self.fit(false);
        }
        let Some(r) = &mut self.room else { return };
        let (w, h, off) = (r.whole.right - r.whole.left, r.whole.bottom - r.whole.top, (r.panel.left - r.whole.left, r.panel.top - r.whole.top));
        let all = f.moves || std::mem::take(&mut r.all);
        if !f.damage.empty() || all {
            let part = Some(f.damage).filter(|_| !all);
            if !r.glass.as_mut().is_some_and(|g| g.draw(&r.app, r.scale, (w, h), off, part).is_ok()) {
                // the graphics card went away, or its driver was changed: all of it anew
                r.glass = None;
                if let Ok(p) = Paint::new(false) {
                    r.glass = Glass::new(&p, r.h).ok();
                    r.app.renew(p);
                }
                (r.all, r.next) = (true, now + if r.glass.is_some() { 0.0 } else { 1000.0 });
                return;
            }
            self.seen.drawn += 1;
        }
        if r.app.gone() && r.ends == f64::INFINITY {
            // what is left looks like the shape, and that comes back in the same place
            r.ends = now + HANDS_OVER;
            r.next = r.ends;
            (self.at_once)("tuck", json!(false));
        } else if r.ends < f64::INFINITY { r.next = r.next.min(r.ends) }
        // a reader is told, but while it moves only now and then
        if r.next > now || now - r.told >= 250.0 {
            r.told = now;
            let (app, scale) = (&mut r.app, for_readers(r.h, r.scale));
            read_out(r.h, || reader::tree(app, scale));
        }
        self.publish();
    }
    /// What was done in the window goes out. Closing it is done here.
    fn calls(&mut self) {
        let calls = self.room.as_mut().map(|r| std::mem::take(&mut r.app.calls)).unwrap_or_default();
        for (name, value) in calls {
            if name == "panel" && value == json!(false) {
                self.folds();
            }
            if name == "set_up" { self.state.setup = false }
            // the next window has to know it too
            self.state.screen_asked |= name == "allow" && value == "screen";
            let _ = self.to.send((name.into(), value));
        }
        self.input_method();
    }
    /// The letters Dive writes with have come: from now on it does.
    fn new_letters(&mut self) {
        self.spare = None;
        let Some(r) = &mut self.room else { return };
        if let Ok(p) = Paint::new(false) {
            r.glass = None;
            r.glass = Glass::new(&p, r.h).ok();
            r.app.renew(p);
            (r.all, r.next) = (true, 0.0);
        }
    }
    fn tray(&mut self) {
        let Some(icon) = &self.icon else { return };
        let face = (self.state.listening, self.state.set("mode") == "key");
        if self.face != Some(face) {
            let size = tray_size();
            icon.show(Face { awake: tray::dot(size, true), asleep: tray::dot(size, false), listening: face.0, by_key: face.1 });
            self.face = Some(face);
        }
    }
    fn message(&mut self, m: Value) {
        if m["type"] == "level" {
            // twenty times a second, and only the setup shows it
            if let Some(r) = self.room.as_mut().filter(|r| r.app.setup.is_some()) {
                r.app.message(&m);
                r.next = 0.0;
            }
            return;
        }
        if m["type"] == "fonts" { return self.new_letters() }
        if m["type"] == "window" {
            if m["open"] == true { self.open(true) } else if self.is_open() { self.close() }
            return;
        }
        let (epoch, now) = (epoch(), self.now());
        let (connecting, chatgpt, allowed) = (self.state.claude_is.busy(), self.state.chatgpt.on, self.state.allowed.clone());
        let (ran, asked, spot) = (self.state.running, self.state.phase == "asking", self.state.settings.get("spot").cloned());
        if !self.state.take(&m, now, epoch) {
            return;
        }
        if let Some(r) = &mut self.room {
            r.app.message(&m);
            r.next = 0.0;
        }
        // they were in the browser or in the settings of the system for it, and are done there
        let allows = ["microphone", "control", "screen"].iter().any(|k| allowed[k] == false && self.state.allowed[k] == true);
        if connecting && self.state.claude_is == Claude::Ready || self.state.chatgpt.on && !chatgpt || allows {
            if let Some(r) = self.room.as_ref().filter(|r| r.app.setup.is_some() && self.options.corner.is_none()) { raise(r.h) }
        }
        if m["type"] == "settings" && self.state.settings.get("spot") != spot.as_ref() && self.press.is_none() {
            self.home(self.screen);
        }
        if m["type"] == "state" {
            let asks = self.state.phase == "asking";
            if asks && !asked && !self.state.code.is_empty() {
                // a script has to be read, so the window shows it. It does not take the keyboard for that
                self.open(false);
            }
            if self.state.running && !ran && self.room.as_ref().is_some_and(|r| front() == r.h) {
                // the task is about the window behind this one
                self.close();
            }
            if self.state.phase == "idle" {
                self.follow();
            }
        }
        self.tray();
        self.tell_at_the_dot();
    }
    fn tell_at_the_dot(&self) {
        let (s, d, open) = (&self.state, &self.dot, self.is_open());
        let (h, size) = (self.holds.all[0], d.at.map_or((1.0, 1.0), |[l, t, r, b]| ((r - l) as f32, (b - t) as f32)));
        let k = for_readers(h, 1.0);
        let size = (size.0 * k, size.1 * k);
        read_out(h, || reader::at_the_dot(s, &d.says, open, size));
    }
    fn publish(&mut self) {
        self.seen.open = self.is_open();
        self.seen.window = self.room.as_ref().map_or(0, |r| number(r.h));
        (self.seen.frame, self.seen.allow) = (None, None);
        if let Some(r) = self.room.as_ref().filter(|_| self.can_be_seen()) {
            let (f, at) = (r.panel, (r.panel.left, r.panel.top));
            self.seen.frame = Some([f.left, f.top, f.right, f.bottom]).filter(|_| r.app.open);
            self.seen.allow = r.app.find(YES).filter(|(n, clip)| !clip.both(&n.r).empty()).map(|(n, _)| {
                let px = |v: f32| (v * r.scale).round() as i32;
                [at.0 + px(n.r.x), at.1 + px(n.r.y), at.0 + px(n.r.right()), at.1 + px(n.r.bottom())]
            });
        }
        let mut post = self.post.seen.lock();
        if self.seen != *post {
            *post = self.seen;
        }
    }

    // ---- the shape ----

    /// Lays the handles over the shape, or takes them away.
    fn holding(&mut self) {
        if self.yields > 0.0 {
            return;
        }
        if self.dot.hidden || self.is_open() && self.options.corner.is_none() {
            return self.holds.hide();
        }
        let a = self.dot.answers;
        // while it is carried its window stays where the mouse has it
        let dot = if self.press.is_some_and(|p| p.2) { return } else { self.dot.at };
        self.holds.put([dot, a.map(|a| a[0]), a.map(|a| a[1])]);
    }
    fn answer(&mut self, yes: bool) {
        if self.state.phase == "asking" {
            let _ = self.to.send(("answer".into(), json!(yes)));
        }
    }
    /// The dot was clicked: the window opens, comes to the front, or closes.
    fn clicked(&mut self) {
        // the second half of a double click does not undo the first
        if self.now() - self.turned < 350.0 {
            return;
        }
        self.turned = self.now();
        let there = self.room.as_ref().is_some_and(|r| r.app.open && self.can_be_seen() && (r.app.active || self.options.corner.is_some()));
        if there { self.close() } else { self.open(true) }
    }
    fn held(&mut self, what: What, m: Mouse, x: i32, y: i32) {
        match (m, self.press) {
            (Mouse::Move, None) if what == What::Dot && self.room.is_none() && self.spare.is_none() => self.spare = Paint::new(false).ok().map(|p| (p, self.now() + KEEPS)),
            (Mouse::Down, _) => self.press = Some((x, y, false)),
            (Mouse::Move, Some((a, b, carries))) if what == What::Dot => {
                if carries || (x - a).abs().max((y - b).abs()) > TAKES {
                    self.press = Some((a, b, true));
                    (self.at_once)("drag", json!([x, y]));
                }
            }
            (Mouse::Up | Mouse::Lost, Some((_, _, carries))) => {
                self.press = None;
                if carries {
                    self.dropped(x, y, m == Mouse::Lost);
                } else if m == Mouse::Up {
                    match what {
                        What::Dot => self.clicked(),
                        What::Yes => self.answer(true),
                        What::No => self.answer(false),
                    }
                }
                self.holding();
            }
            _ => {}
        }
    }
    /// It was let go. The glass has it at the nearest place where all of it can be seen, and that is remembered.
    fn dropped(&mut self, x: i32, y: i32, lost: bool) {
        (self.at_once)("drag", Value::Null);
        if self.dot.words || lost {
            return;
        }
        let screen = screen_at(x, y);
        let ((all, free), k) = (monitor(screen), self.pixels(screen));
        let (hx, hy) = (free.right as f32 - CORNER * k, free.bottom as f32 - CORNER * k);
        let home = (x as f32 - hx).hypot(y as f32 - hy) <= HOME * k;
        let spot = if home { Value::Null } else { json!([(x - all.left) as f64 / (all.right - all.left).max(1) as f64, (y - all.top) as f64 / (all.bottom - all.top).max(1) as f64]) };
        self.state.settings.insert("spot".into(), spot.clone());
        (self.screen, self.stays) = (screen, front());
        if home {
            self.home(screen);
        }
        let _ = self.to.send(("spot".into(), spot));
    }
    /// Where the dot rests: on this screen, where they have put it.
    fn home(&mut self, screen: Screen) {
        self.screen = screen;
        let r = if screen.is_invalid() { Area::default() } else { monitor(screen).0 };
        let on = (r.right > r.left).then(|| json!([(r.left + r.right) / 2, (r.top + r.bottom) / 2]));
        (self.at_once)("home", json!({"on": on, "spot": self.state.settings.get("spot")}));
    }
    /// It goes along to the screen that is being worked on, but only between tasks.
    fn follow(&mut self) {
        if self.options.corner.is_some() || self.press.is_some() || self.state.phase != "idle" {
            return;
        }
        let front = front();
        if front.is_invalid() || front == self.stays || self.room.as_ref().is_some_and(|r| r.h == front) {
            return;
        }
        self.stays = Hand::default();
        let screen = screen_of(front);
        if screen != self.screen {
            self.home(screen);
        }
    }

    // ---- opening and closing ----

    fn is_open(&self) -> bool {
        self.room.as_ref().is_some_and(|r| r.app.open)
    }
    /// front: with the keyboard in it, and remembers which window to go back to.
    fn open(&mut self, front: bool) {
        if self.room.is_none() {
            let before = crate::window::front();
            if self.make().is_err() {
                let _ = self.to.send(("broken".into(), json!("the window could not be made")));
                return;
            }
            self.back = before;
        } else if !self.is_open() {
            // it is on its way back into the dot, and turns around
            self.back = crate::window::front();
            self.fit(true);
            if let Some(r) = &mut self.room {
                r.app.set_open(true);
                r.app.activate(self.options.corner.is_some());
                r.ends = f64::INFINITY;
            }
        }
        let Some(r) = &mut self.room else { return };
        r.next = 0.0;
        show(r.h, front, self.options.corner.is_some());
        // the first picture is the dot itself, so the shape on the glass can go. What it takes to make all this is no part of the way
        self.tick();
        if let Some(r) = &mut self.room { r.app.begins(0.0) }
        let now = self.now();
        self.draw(now);
        (self.at_once)("tuck", json!(true));
        self.tick();
        if let Some(r) = &mut self.room { r.app.begins(WAITS) }
        self.holding();
        self.tell_at_the_dot();
    }
    /// Makes the window, on the screen where the dot is.
    fn make(&mut self) -> Result<()> {
        let screen = if self.screen.is_invalid() { screen_in_use() } else { self.screen };
        let (area, k) = (monitor(screen).1, self.pixels(screen));
        // the dot ends up in the corner of it that is nearest to the edge of the screen
        let (x, y, _) = self.rested.unwrap_or(((area.right as f32 - CORNER * k) as i32, (area.bottom as f32 - CORNER * k) as i32, 0.0));
        let sets_up = self.state.setup;
        let size = if sets_up { crate::setup::SIZE } else { self.was.unwrap_or(SIZE) };
        let (edge, inside) = ((EDGE * k) as i32, (INSIDE * k) as i32);
        let place = |size: f32, dot: i32, from: i32, to: i32| {
            let long = ((size * k) as i32).min(to - from - edge * 2);
            let at = if dot > (from + to) / 2 { dot + inside - long } else { dot - inside };
            (at.clamp(from + edge, to - edge - long), long)
        };
        let ((left, w), (top, h)) = (place(size.0, x, area.left, area.right), place(size.1, y, area.top, area.bottom));
        let mut panel = Area { left, top, right: left + w, bottom: top + h };
        if sets_up {
            // in the middle, where they look
            (panel.left, panel.top) = ((area.left + area.right - w) / 2, (area.top + area.bottom - h) / 2);
            (panel.right, panel.bottom) = (panel.left + w, panel.top + h);
        }
        if let Some((left, top)) = self.options.corner {
            panel = Area { left, top, right: left + (size.0 * k) as i32, bottom: top + (size.1 * k) as i32 };
        }
        let h = self.frame(panel, k)?;
        // the one that was kept may be of a graphics card that went away
        let kept = self.spare.take().and_then(|(p, _)| Glass::new(&p, h).ok().map(|g| (p, g)));
        let (paint, glass) = match kept { Some(both) => both, None => { let p = Paint::new(false)?; let g = Glass::new(&p, h)?; (p, g) } };
        let mut app = App::new(paint, SIZE, self.now(), epoch(), calm());
        app.s = self.state.clone();
        self.room = Some(Room { app, glass: Some(glass), h, scale: k, next: 0.0, panel, whole: Area::default(), all: true, pulled: None, ends: f64::INFINITY, told: f64::NEG_INFINITY, ime: None, sets_up, lies: true });
        self.dress();
        self.fit(true);
        if let Some(r) = &mut self.room {
            r.app.set_open(true);
            r.app.activate(self.options.corner.is_some());
        }
        Ok(())
    }
    /// Light or dark, and how the caret blinks here.
    fn dress(&mut self) {
        let Some(r) = &mut self.room else { return };
        let dark = dark();
        r.app.l = if dark { DARK } else { LIGHT };
        r.app.calm = calm();
        r.app.blink = blink();
        r.app.change();
        r.next = 0.0;
    }
    /// Gives the window the room it needs around the panel. far: up to the dot as well, for the way from there or back.
    fn fit(&mut self, far: bool) {
        let rested = self.rested;
        let Some(r) = &mut self.room else { return };
        let (k, p) = (r.scale, r.panel);
        let mut whole = grown(p, (SHADOW * k).ceil() as i32);
        if let Some((x, y, wide)) = rested {
            r.app.dot = ((x - p.left) as f32 / k, (y - p.top) as f32 / k, wide / k);
            let e = wide.ceil() as i32 + 2;
            if far { whole = around(whole, Area { left: x - e, top: y - e, right: x + e, bottom: y + e }) }
        }
        let inner = ((p.right - p.left) as f32 / k, (p.bottom - p.top) as f32 / k);
        if inner != r.app.inner {
            r.app.inner = inner;
            r.app.change();
        }
        let (off, size) = (((p.left - whole.left) as f32 / k, (p.top - whole.top) as f32 / k), |a: Area| (a.right - a.left, a.bottom - a.top));
        // a window that is only carried takes its picture along. On a Mac the processor draws, so that is worth something
        let carried = MAC && off == r.app.off && size(whole) == size(r.whole);
        r.app.off = off;
        if whole != r.whole {
            (r.whole, r.all) = (whole, r.all || !carried);
            put_at(r.h, whole);
        }
        r.next = 0.0;
    }
    /// Somebody else has moved or sized the window, such as a program that lays out all of them.
    fn measure(&mut self) {
        let Some(r) = &mut self.room else { return };
        let Some(now) = where_is(r.h).filter(|now| r.pulled.is_none() && r.app.open && *now != r.whole) else { return };
        let e = |a: i32, b: i32| b - a;
        r.panel = Area { left: now.left + e(r.whole.left, r.panel.left), top: now.top + e(r.whole.top, r.panel.top), right: now.right + e(r.whole.right, r.panel.right), bottom: now.bottom + e(r.whole.bottom, r.panel.bottom) };
        self.fit(false);
    }
    /// Which edges of the window the mouse is on.
    fn edges(r: &Room, x: f32, y: f32) -> (i32, i32) {
        let (w, h) = r.app.inner;
        let on = |v: f32, far: f32| if v < PULLS / 2.0 { -1 } else if v > far - PULLS / 2.0 { 1 } else { 0 };
        // near a corner it takes both
        let near = |v: f32, far: f32| if v < 18.0 { -1 } else if v > far - 18.0 { 1 } else { 0 };
        match (on(x, w), on(y, h)) { (0, 0) => (0, 0), (a, 0) => (a, near(y, h)), (0, b) => (near(x, w), b), both => both }
    }
    /// The mouse carries it, or pulls at its edges.
    fn pulls(&mut self, x: i32, y: i32) {
        let Some(r) = &mut self.room else { return };
        let Some(((a, b), from, was)) = r.pulled else { return };
        let (dx, dy, mut p) = (x - from.0, y - from.1, was);
        if (a, b) == (0, 0) {
            p = Area { left: was.left + dx, top: was.top + dy, right: was.right + dx, bottom: was.bottom + dy };
        } else {
            let (w, h) = ((LEAST.0 * r.scale) as i32, (LEAST.1 * r.scale) as i32);
            if a < 0 { p.left = (was.left + dx).min(was.right - w) }
            if a > 0 { p.right = (was.right + dx).max(was.left + w) }
            if b < 0 { p.top = (was.top + dy).min(was.bottom - h) }
            if b > 0 { p.bottom = (was.bottom + dy).max(was.top + h) }
        }
        r.panel = in_reach(p, (a, b));
        self.fit(false);
    }
    fn close(&mut self) {
        if let Some(r) = &mut self.room {
            r.app.set_open(false);
        }
        self.calls();
    }
    /// It becomes the dot again, and what was in front before it has the keyboard from this moment on.
    fn folds(&mut self) {
        let Some(r) = &mut self.room else { return };
        r.pulled = None;
        self.was = if r.sets_up || self.options.corner.is_some() { self.was } else { Some(r.app.inner) };
        if front() == r.h && !self.back.is_invalid() && self.options.corner.is_none() {
            give_back(r.h, self.back);
        }
        self.back = Hand::default();
        self.fit(true);
        self.holding();
        self.publish();
        self.tell_at_the_dot();
    }
    /// The window goes.
    fn shut(&mut self) {
        let Some(mut r) = self.room.take() else { return };
        if r.ends == f64::INFINITY { (self.at_once)("tuck", json!(false)) }
        if r.glass.take().is_some() { self.spare = Some((r.app.p.clone(), self.began.elapsed().as_secs_f64() * 1000.0 + KEEPS)) }
        self.gone(r.h);
        self.holding();
        self.publish();
        self.tell_at_the_dot();
    }

    // ---- the keyboard and the mouse ----

    fn event(&mut self, e: Event) {
        match e {
            Event::Hold(what, m, x, y) => return self.held(what, m, x, y),
            Event::Front => {
                // something else may lie over it now
                let _ = self.dot.at.map(|_| self.follow());
                return;
            }
            Event::Reader => {
                self.tell_at_the_dot();
                if let Some(r) = &mut self.room {
                    (r.told, r.next) = (f64::NEG_INFINITY, 0.0);
                    r.app.change();
                }
                return;
            }
            Event::Screens => {
                (self.face, self.screen) = (None, Screen::default());
                self.tray();
                self.follow();
                return self.dress();
            }
            Event::Size => return self.measure(),
            Event::Close => return self.close(),
            Event::Dpi(dpi) => return self.other_pixels(dpi),
            _ => {}
        }
        let now = self.now();
        let Some(r) = &mut self.room else { return };
        let (scale, off) = (r.scale, r.app.off);
        let own = |x: i32, y: i32| (x as f32 / scale - off.0, y as f32 / scale - off.1);
        r.next = r.next.min(now);
        match e {
            Event::Move(_, _, x, y) if r.pulled.is_some() => return self.pulls(x, y),
            Event::Move(x, y, ..) => {
                let (x, y) = own(x, y);
                let on = r.app.mouse_moved(x, y);
                let edges = Self::edges(r, x, y);
                point_with(if edges != (0, 0) && r.app.open && !r.app.holds() { Cursor::Pulls(edges.0, edges.1) } else { on });
            }
            Event::Left => r.app.mouse_left(),
            Event::Down(x, y, time) => {
                self.clicks = clicks(self.clicks, (time, x, y));
                let n = self.clicks.3;
                let (a, b) = own(x, y);
                let edges = Self::edges(r, a, b);
                // the orange head carries it, where nothing stands that can be clicked
                if r.app.open && (edges != (0, 0) || b < r.app.grip() && r.app.at(a, b).is_none()) {
                    r.pulled = Some((edges, (x + r.whole.left, y + r.whole.top), r.panel));
                    return;
                }
                r.app.mouse_down(a, b, n, Self::keys_held());
            }
            Event::Up(x, y) => if r.pulled.take().is_none() {
                let (x, y) = own(x, y);
                r.app.mouse_up(x, y);
            },
            Event::Wheel(x, y, by, slides) => {
                let (x, y) = own(x, y);
                r.app.slides = slides;
                r.app.wheel(x, y, by);
            }
            Event::Key(k) => self.key(k),
            Event::Text(s) => if !std::mem::take(&mut self.eat) { r.app.typed(&s) },
            Event::Compose(c) => {
                r.app.composing(c);
                self.place_input_method();
            }
            Event::Active(on) => {
                r.app.activate(on);
                tell_readers(r.h, on);
            }
            _ => {}
        }
        if self.room.as_ref().is_some_and(|r| matches!(focused(&r.app), Some(Use::Field))) {
            self.place_input_method();
        }
    }
    /// again: the key is still held. False when it does nothing then.
    fn press(&mut self, key: Key, held: Held, again: bool) -> bool {
        let Some(r) = &mut self.room else { return false };
        if again && matches!(key, Key::Enter | Key::Space | Key::Esc) && !(key == Key::Space && r.app.field().is_some()) {
            return false;
        }
        r.app.key_down(key, held);
        true
    }
    fn copy(&mut self, cut: bool) {
        if let Some(s) = self.room.as_mut().and_then(|r| r.app.copied(cut)) {
            self.keep(&s);
        }
    }
    fn paste(&mut self) {
        if self.room.as_mut().is_none_or(|r| r.app.field().is_none()) {
            return;
        }
        let s = self.kept();
        if let Some(r) = self.room.as_mut().filter(|_| !s.is_empty()) {
            r.app.typed(&s);
        }
    }
}
/// Milliseconds since 1970.
fn epoch() -> f64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64() * 1000.0)
}
/// What has the keyboard.
fn focused(app: &App) -> Option<Use> {
    app.find(app.focus).map(|n| n.0.kind_of)
}
