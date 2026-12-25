//! Working in one window while they use the PC for something else: without the mouse, without the keyboard and without the window coming to the front.
//!
//! While they do nothing, Dive uses the real mouse, where they can watch it. When they are using the PC as a command begins, or take the mouse, type or go to another
//! window later, it works aside: its clicks and keys are messages to its own window, and it sees that window by what the window paints of itself. Nothing they do with
//! their own hands ends a task. Once they have been still for a while it takes the real mouse again.
//! A second conversation, which answers and does small things while a task runs, always works aside.
use crate::apart::{self, Posted};
use crate::hands::{self, Device, Hands, Real};
use crate::loan;
use crate::screen::{self, Eyes};
use crate::win::{self, h};
use dive_types::{Area, Picture, now};
use parking_lot::Mutex;
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, AtomicU64, Ordering::SeqCst};
use std::sync::{Arc, LazyLock, Weak};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// Seconds after a key in which they count as typing.
const TYPING: f64 = 3.0;
/// Seconds after an own step in which a window that comes up is taken to be what the step opened, and after it asked for an app or a page.
const COMES: f64 = 6.0;
const OPENS: f64 = 15.0;
/// Seconds in which another window comes to the front after they pressed something for it.
const SWITCHES: f64 = 1.5;
/// How long after a command the next one still goes on in its window without the mouse.
const AGAIN: Duration = Duration::from_secs(60);
/// Seconds without a key that make a pause in their typing.
const PAUSE: f64 = 0.5;
/// They did something with the mouse or the keyboard less than this many seconds before a command: then they are in the middle of something.
const AT_IT: f64 = 1.0;
/// Seconds without anything from them after which the real mouse can be used again, where its window is in front anyway. Each time they take it back this grows three times as long.
const STILL: f64 = 3.0;
/// The same when its window would come up over the one they had in front: then nobody seems to be there.
const GONE: f64 = 60.0;
/// Seconds after which a click or a key of theirs in its own window is over.
const DONE: f64 = 0.8;

/// Their keyboard while a step uses it: the window that gets it back, and what looks after that window and their keys meanwhile.
struct Lent {
    theirs: isize,
    above: Option<loan::Above>,
    keys: Option<loan::Keys>,
}

/// Everything that works in a window now, so that two of them never use the same one.
static ALL: LazyLock<Mutex<Vec<Weak<Beside>>>> = LazyLock::new(|| Mutex::new(vec![]));

#[derive(Default)]
struct Time(AtomicU64);
impl Time {
    fn at(&self) -> f64 { f64::from_bits(self.0.load(SeqCst)) }
    fn set(&self, v: f64) { self.0.store(v.to_bits(), SeqCst) }
    fn since(&self) -> f64 { now() - self.at() }
}

/// Which window one pair of hands and eyes belongs to, and whether it works there without the mouse.
pub struct Beside {
    /// without the mouse and the keyboard, now
    on: AtomicBool,
    /// never with them
    always: bool,
    /// they were in the middle of something when the command began, so what they had in front is theirs until it does something there
    along: AtomicBool,
    /// they said that the mouse is theirs, or the command began for a window behind theirs
    apart: AtomicBool,
    /// how often they took the mouse back in this command
    asides: AtomicU32,
    /// when they last clicked or typed in the very window it works in
    meddled: Time,
    /// a command is under way
    busy: AtomicBool,
    /// the window it works in, or 0
    window: AtomicIsize,
    /// the one it has done something in, which nobody else may use meanwhile
    mine: AtomicIsize,
    /// which part of it had the keyboard last
    focus: AtomicIsize,
    /// the window they had in front before a new one came up
    theirs: AtomicIsize,
    /// the one they had in front at its last step, or 0 when that was its own
    over: AtomicIsize,
    /// where the next command begins without the mouse, and until when that is so
    next: Mutex<Option<(isize, Instant)>>,
    /// where the last command ended without the mouse, what they had in front then, and when that was
    left: Mutex<Option<(isize, isize, Instant)>>,
    /// it went back there, and has done nothing in it yet
    back: AtomicBool,
    /// since when its window lies in front, or 0
    ahead: Time,
    /// a drag that would drop what it carries when it is let go
    pub(crate) carries: AtomicBool,
    began: Time,
    acted: Time,
    typed: Time,
    clicked: Time,
    opens: Time,
    /// when they last pressed what goes to another window: Alt, the Windows key or a button of the mouse
    switched: Time,
    /// counts the commands
    turn: AtomicU64,
    /// held while the guard looks, so that it changes nothing after the command
    guarding: Mutex<()>,
    me: Weak<Beside>,
    /// all windows at its last step, and when that was
    known: Mutex<(Vec<isize>, f64)>,
    looked: Mutex<Option<Instant>>,
    /// told that it is the active one: which, what was in front then, and when
    told: Mutex<Option<(isize, isize, Instant)>>,
    /// what would let go of all that is held down with the real mouse and keyboard
    held: Mutex<Vec<INPUT>>,
    pub(crate) posted: Posted,
    real: Box<dyn Device>,
    /// the window that has to get the keyboard back after a step
    lent: Mutex<Option<Lent>>,
    /// more steps follow that need it, so it is not given back yet
    keeps: AtomicBool,
    /// a new window of its own that has to stay behind theirs, and until when it may try to come to the front
    kept: Mutex<Option<(isize, isize, Instant)>>,
    awake: Mutex<Option<Awake>>,
    on_change: Mutex<Option<Box<dyn Fn(isize) + Send + Sync>>>,
}
impl Beside {
    fn new(always: bool, real: Box<dyn Device>) -> Arc<Self> {
        let me = Arc::new_cyclic(|me: &Weak<Beside>| Self {
            on: always.into(), always, along: Default::default(), apart: Default::default(), asides: Default::default(), meddled: Time::default(), busy: Default::default(), window: Default::default(), mine: Default::default(), focus: Default::default(), theirs: Default::default(), over: Default::default(), next: Mutex::default(), left: Mutex::default(), back: Default::default(), ahead: Time::default(), carries: Default::default(),
            began: Time::default(), acted: Time::default(), typed: Time::default(), clicked: Time::default(), opens: Time::default(), switched: Time::default(), turn: Default::default(), guarding: Mutex::default(), me: me.clone(), known: Mutex::default(), looked: Mutex::default(), told: Mutex::default(), held: Mutex::default(),
            posted: Posted::within(me.clone()), real, lent: Mutex::default(), keeps: Default::default(), kept: Mutex::default(), awake: Mutex::default(), on_change: Mutex::default(),
        });
        let mut all = ALL.lock();
        all.retain(|b| b.strong_count() > 0);
        all.push(Arc::downgrade(&me));
        me
    }
    /// Hears the window it steps aside to.
    pub fn on_change(&self, f: impl Fn(isize) + Send + Sync + 'static) {
        *self.on_change.lock() = Some(Box::new(f));
    }

    // --- where it is ------------------------------------------------------
    pub fn on(&self) -> bool { self.on.load(SeqCst) }
    pub fn window(&self) -> isize { self.window.load(SeqCst) }
    /// The window that lies in front for this pair: the real one, or its own while it works beside.
    pub fn front(&self) -> isize {
        if !self.on() || self.window() == 0 { return screen::front() }
        self.arrivals();
        let w = self.window();
        // a dialog of it that is open lies in front of it, as it would on the screen
        let top = unsafe { GetLastActivePopup(h(w)) }.0 as isize;
        if top != w && top != 0 && unsafe { IsWindowVisible(h(top)) }.as_bool() && !win::title(top).is_empty() { top } else { w }
    }
    /// Whether it works in a window that is not the one they see in front.
    pub fn behind(&self) -> bool {
        self.on() && self.window() != 0 && root(screen::front()) != root(self.window())
    }
    /// The window they have in front of its own. What is done beside a task is about that very window, so then there is none.
    pub(crate) fn taken(&self) -> isize {
        let front = root(screen::front());
        if self.always || !self.behind() || is_shell(front) { 0 } else { front }
    }
    /// Notes a click of theirs since the last time this was asked.
    fn clicks(&self) {
        if self.real.clicked() && self.on() { self.clicked.set(now()) } // with the real mouse they are its own
    }
    /// They have typed something since the command began, a moment ago.
    fn typing(&self) -> bool { self.typed.at() > self.began.at() && self.typed.since() < TYPING }

    // --- a command --------------------------------------------------------
    pub(crate) fn starts(&self) {
        self.on.store(self.always, SeqCst);
        if !self.busy.swap(true, SeqCst) { self.real.lights(true) }
        self.window.store(Some(root(screen::front())).filter(|w| !is_shell(*w)).unwrap_or(0), SeqCst);
        for of in [&self.mine, &self.focus, &self.over] { of.store(0, SeqCst) }
        self.began.set(now());
        self.opens.set(0.0);
        self.real.clicked();
        self.note();
        for of in [&self.along, &self.apart] { of.store(false, SeqCst) }
        self.asides.store(0, SeqCst);
        self.ahead.set(if self.window() != 0 { now() } else { 0.0 });
        if self.window() != 0 && self.real.quiet() < AT_IT { // on the empty desktop there is nothing to disturb
            self.along.store(true, SeqCst);
            self.on.store(true, SeqCst);
        }
        if let Some((w, _)) = self.next.lock().take().filter(|n| Instant::now() < n.1 && alive(n.0)) {
            self.over.store(Some(root(screen::front())).filter(|f| !is_shell(*f)).unwrap_or(0), SeqCst);
            self.apart.store(true, SeqCst);
            self.on.store(true, SeqCst);
            self.bind(w);
        }
        self.guard();
    }
    /// The next command is for this window, while they are in another one: it begins there without the mouse, and theirs stays in front.
    pub(crate) fn begin_in(&self, hwnd: isize) -> bool {
        let (w, front) = (root(hwnd), root(screen::front()));
        if self.busy.load(SeqCst) || !alive(w) || front == w || !self.always && (front == 0 || is_shell(front)) { return false }
        *self.next.lock() = Some((w, Instant::now() + Duration::from_secs(5)));
        true
    }
    /// Watches, while a command runs, for the moment in which they go to another window. That may be in the middle of a step, and the next one would already be too late.
    fn guard(&self) {
        let (me, turn) = (self.me.clone(), self.turn.fetch_add(1, SeqCst) + 1);
        let _ = std::thread::Builder::new().name("guard".into()).spawn(move || {
            let mut was = root(screen::front());
            loop {
                std::thread::sleep(Duration::from_millis(20));
                let Some(b) = me.upgrade() else { return };
                let _one = b.guarding.lock();
                if !b.busy.load(SeqCst) || b.turn.load(SeqCst) != turn { return }
                b.guards(&mut was);
            }
        });
    }
    fn guards(&self, was: &mut isize) {
        let held = self.held.lock(); // it presses nothing meanwhile, and what it holds down itself does not count
        if (self.on() || held.is_empty()) && [1, 2, 0x12, 0x5B, 0x5C].iter().any(|k| self.real.down(*k)) { self.switched.set(now()) }
        drop(held);
        self.meddles();
        if self.on() {
            self.returns();
            return self.tucks(self.lent.lock().as_ref().map_or_else(|| root(screen::front()), |l| l.theirs));
        }
        let (front, mine) = (root(screen::front()), self.window());
        if front == 0 || std::mem::replace(was, front) == front { return }
        let by_hand = self.switched.since() < SWITCHES || self.typed.since() < SWITCHES && self.typed.at() > self.acted.at().max(self.began.at());
        if by_hand && front != mine && !is_shell(front) && alive(mine) && self.known.lock().0.contains(&front) { self.step_aside(); }
    }
    /// They click or type in the very window it works in. The first click there only brings it to the front.
    fn meddles(&self) {
        self.clicks();
        if self.window() == 0 || root(screen::front()) != root(self.window()) { return self.ahead.set(0.0) }
        if self.ahead.at() == 0.0 { self.ahead.set(now()) }
        let from = self.began.at().max(self.meddled.at()).max(self.ahead.at() + 0.03);
        let clicked = self.on() && self.clicked.at() > from && self.under_mouse(); // with the real mouse the clicks are its own
        if !clicked && self.typed.at() <= from { return }
        self.step_aside();
        self.meddled.set(now());
    }
    /// What they did in its window since then: Some(true) when they clicked or typed there, Some(false) when they may have scrolled or pointed at something.
    pub(crate) fn meddled(&self, since: f64) -> Option<bool> {
        if self.meddled.at() > since { return Some(true) }
        (self.on() && !self.behind() && self.quiet() < now() - since && self.under_mouse()).then_some(false)
    }
    /// They have stopped doing things in its window, or left it.
    pub(crate) fn rested(&self) -> bool {
        self.behind() || self.meddled.since() > DONE && self.quiet() > DONE
    }
    /// Seconds since they did anything.
    fn quiet(&self) -> f64 { [&self.typed, &self.switched, &self.clicked].iter().map(|t| t.since()).fold(self.real.quiet(), f64::min) }
    /// Its own step brought its window to the front, over what they are doing: theirs comes back. When they went there themselves, it stays.
    fn returns(&self) {
        let lent = self.lent.lock(); // in the middle of a step the next letters would go to theirs
        if lent.is_some() { return }
        let (theirs, mine) = (self.over.load(SeqCst), self.window());
        if theirs == 0 || mine == 0 { return }
        if root(screen::front()) == theirs && self.takes_theirs(theirs) { return hands::to_front(theirs) } // the program was late with the step
        if root(screen::front()) != root(mine) { return }
        if self.switched.at() > self.acted.at() - 0.3 || !alive(theirs) { return self.over.store(0, SeqCst) }
        hands::to_front(theirs);
    }
    /// A list or another small window of its own that came up over theirs goes behind it, and stays above its own.
    fn tucks(&self, theirs: isize) {
        let mine = root(self.window());
        if mine == 0 || theirs == 0 || theirs == mine || is_shell(theirs) { return }
        let (mut all, mut at) = (vec![], unsafe { GetTopWindow(None) });
        while let Ok(w) = at && !w.is_invalid() {
            let id = w.0 as isize;
            if id == theirs || unsafe { IsWindowVisible(w) }.as_bool() && root(id) == mine { all.push(id) }
            at = unsafe { GetWindow(w, GW_HWNDNEXT) };
        }
        if all.first() == Some(&theirs) && all.last() == Some(&mine) || !all.contains(&theirs) { return }
        let over = all.iter().take_while(|w| **w != theirs).any(|w| *w == mine);
        all.retain(|w| *w != theirs && *w != mine);
        for w in over.then_some(mine).into_iter().chain(all.into_iter().rev()) {
            unsafe { let _ = SetWindowPos(h(w), Some(h(theirs)), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_ASYNCWINDOWPOS); }
        }
    }
    pub(crate) fn ends(&self) {
        let _done = self.guarding.try_lock_for(Duration::from_millis(200));
        let (w, front) = (self.window(), root(screen::front()));
        if self.back.swap(false, SeqCst) && self.on() && self.typed.since() > PAUSE * 3.0 && !self.real.fills() {
            hands::to_front(w); // to go there was all they asked for, and no key of theirs would go astray
            *self.left.lock() = None;
        } else if self.on() && !self.always && self.busy.load(SeqCst) {
            *self.left.lock() = Some((root(w), front, Instant::now())).filter(|l| l.0 != 0 && l.1 != l.0);
        }
        self.tell_inactive();
        if self.busy.swap(false, SeqCst) { self.real.lights(false) }
        self.on.store(self.always, SeqCst);
        for of in [&self.window, &self.mine] { of.store(0, SeqCst) }
        *self.awake.lock() = None;
    }
    /// They pressed a key.
    pub(crate) fn touch(&self) { self.typed.set(now()) }
    /// What is open, and what they have in front. All that comes after it is new.
    fn note(&self) {
        *self.known.lock() = (apart::shown(), now());
        self.theirs.store(root(screen::front()), SeqCst);
    }

    /// Whether they pressed a button of the mouse, or what switches windows, since its last step.
    pub(crate) fn pressed(&self) -> bool { self.switched.at() > self.acted.at().max(self.began.at()) }
    /// Looked at before each step while it has the mouse. They went to another window themselves, or opened one: then it stays in its own.
    pub(crate) fn watch(&self) {
        if self.on() || !self.busy.load(SeqCst) { return }
        let front = root(screen::front());
        if front == 0 || front == self.window() || is_shell(front) { return }
        if (self.pressed() || self.typed.at() > self.acted.at().max(self.began.at())) && alive(self.window()) { self.step_aside(); } else { self.window.store(front, SeqCst) }
    }
    /// Whether the real mouse is over its window.
    pub(crate) fn under_mouse(&self) -> bool {
        let (x, y) = self.real.cursor();
        self.window() != 0 && root(apart::root_at(x, y)) == root(self.window())
    }
    /// For tests: as if so many seconds had passed.
    #[doc(hidden)]
    pub fn passes(&self, seconds: f64) {
        for t in [&self.began, &self.acted, &self.typed, &self.clicked, &self.switched, &self.meddled] { if t.at() > 0.0 { t.set(t.at() - seconds) } }
    }
    /// They clicked in its window while it had the mouse.
    pub(crate) fn clicked_here(&self) { self.meddled.set(now()) }
    /// The mouse is theirs until the command is over.
    pub(crate) fn keeps_off(&self) { self.apart.store(true, SeqCst) }
    /// They have been still for a while: from here on with the real mouse and keyboard again.
    fn comes_back(&self) {
        if !self.on() || self.always || self.apart.load(SeqCst) || self.lent.lock().is_some() || self.posted.holds() || !alive(self.window()) { return }
        let (quiet, front) = (self.quiet(), root(screen::front()));
        let ahead = front == 0 || front == root(self.window()) || is_shell(front);
        let never = quiet >= self.began.since(); // the mouse only came to rest as the command began
        if quiet < if ahead || never { STILL * 3f64.powi(self.asides.load(SeqCst).min(4) as i32) } else { GONE } { return }
        if !ahead && (self.real.fills() || self.real.sounds()) { return } // a game, or a film they are watching
        self.tell_inactive();
        for of in [&self.on, &self.along, &self.back] { of.store(false, SeqCst) }
        self.over.store(0, SeqCst);
        *self.kept.lock() = None;
        if front != root(self.window()) { hands::to_front(self.window()) }
        self.note();
    }
    /// From here on without the mouse and the keyboard.
    pub fn step_aside(&self) -> bool {
        if self.on() { return true }
        if !self.busy.load(SeqCst) { return false }
        let mut held = self.held.lock(); // nothing is sent with the real ones after this
        let mut up: Vec<INPUT> = held.drain(..).rev().collect();
        if !up.is_empty() { // nothing stays pressed, and nothing is dropped halfway
            if self.carries.load(SeqCst) { up.splice(0..0, [hands::key(0x1B, false), hands::key(0x1B, true)]); }
            self.real.send(&up);
        }
        self.on.store(true, SeqCst);
        self.asides.fetch_add(1, SeqCst);
        drop(held);
        let front = root(screen::front());
        let w = Some(self.window()).filter(|w| alive(*w)).unwrap_or(if is_shell(front) { 0 } else { front });
        self.real.clicked();
        self.over.store(if front == root(w) || is_shell(front) { 0 } else { front }, SeqCst);
        self.bind(w);
        if let Some(f) = &*self.on_change.lock() { f(w) }
        true
    }
    /// It works in this window now.
    pub(crate) fn bind(&self, hwnd: isize) {
        let w = root(hwnd);
        if w != 0 && unsafe { IsIconic(h(w)) }.as_bool() { shows(w); }
        if self.window.swap(w, SeqCst) != w { self.focus.store(0, SeqCst) }
        self.note();
        self.keep_awake();
    }
    /// Browsers let a page sleep once other windows cover it: it paints nothing, lists no controls and takes no clicks. While the previews of the taskbar are open they
    /// keep all pages awake, so this tells them that such a preview is open.
    pub(crate) fn keep_awake(&self) {
        if !self.behind() || !draws_itself(self.window()) { return }
        let mut awake = self.awake.lock();
        if let Some(a) = &mut *awake { return a.again() }
        *awake = Awake::new();
        drop(awake);
        std::thread::sleep(Duration::from_millis(260)); // it paints again and lists its controls after that
    }
    /// A window that came up after the last step, such as one it opened, is where it goes on. When Windows put it in front of what they are doing, they get theirs back.
    fn arrivals(&self) {
        let (known, since) = self.known.lock().clone();
        let opening = self.opens.since() < OPENS;
        if !opening && now() - since > COMES && self.kept.lock().is_none() || self.looked.lock().replace(Instant::now()).is_some_and(|l| l.elapsed() < Duration::from_millis(20)) { return }
        self.clicks();
        self.give_back();
        let front = root(screen::front());
        let (pid, others) = (win::pid(self.window()), self.others());
        // what they do themselves opens windows too
        let idle = self.typed.at().max(self.clicked.at()) < since;
        let elsewhere = win::pid(self.theirs.load(SeqCst)) != pid;
        let theirs = others.iter().any(|b| b.opens.since() < OPENS); // then it is what the other one waits for
        let new = apart::shown().into_iter().find(|w| {
            !known.contains(w) && is_plain(*w) && root(*w) == *w && !others.iter().any(|b| b.window() == *w || b.mine.load(SeqCst) == *w)
                && (opening || !theirs && (idle || elsewhere && win::pid(*w) == pid))
        });
        let Some(w) = new else {
            if front != 0 && known.contains(&front) { self.theirs.store(front, SeqCst) }
            return
        };
        let before = if front == w { self.theirs.load(SeqCst) } else { front };
        let stays = self.typing() || before != 0 && !is_shell(before) && (before != self.window() || self.is_theirs() || self.real.fills());
        self.known.lock().0.push(w);
        self.opens.set(0.0);
        self.focus.store(0, SeqCst);
        self.window.store(w, SeqCst);
        if stays && alive(before) {
            *self.kept.lock() = Some((w, before, Instant::now() + Duration::from_secs(2)));
            if opening { self.back.store(true, SeqCst) }
            self.give_back();
        } else if !stays && front != w {
            hands::to_front(w);
        }
        self.keep_awake();
    }
    /// Puts their window back in front of a new one of its own, which goes right behind it. Some programs bring theirs to the front a moment after it came up.
    fn give_back(&self) {
        let mut kept = self.kept.lock();
        let Some((new, theirs, until)) = *kept else { return };
        if until < Instant::now() || self.clicked.since() < 2.0 || !alive(theirs) { *kept = None; return }
        if root(screen::front()) != new { return }
        unsafe { let _ = SetWindowPos(h(new), Some(h(theirs)), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE); }
        hands::to_front(theirs);
    }
    fn others(&self) -> Vec<Arc<Beside>> {
        ALL.lock().iter().filter_map(Weak::upgrade).filter(|b| !std::ptr::eq(&**b, self) && b.busy.load(SeqCst)).collect()
    }

    /// Before each own step.
    pub(crate) fn steps(&self) -> dive_types::Result {
        self.comes_back();
        if self.on() {
            if self.window() == 0 { return dive_types::failed("no window is open for you to work in: they have the mouse and the keyboard. Open an app or a page, or focus a window first") }
            *self.looked.lock() = None;
            self.returns();
            self.arrivals();
            let (w, front) = (self.window(), root(screen::front()));
            if front != 0 && front != root(w) && !is_shell(front) { self.over.store(front, SeqCst) }
            if !alive(w) { return dive_types::failed("the window you worked in is closed. Focus another one") }
            if self.always && self.others().iter().any(|b| b.mine.load(SeqCst) == w) { return dive_types::failed("your other task is working in this window right now, so nothing was done here. If the words belong to that task, reply with only {\"a\":\"pass\"}. Otherwise use another window") }
            if hands::is_elevated(w) { return dive_types::failed("this window runs as administrator, so Windows blocks control of it") }
            self.keep_awake();
            self.note();
        } else {
            self.focus.store(apart::focus_of(root(screen::front())), SeqCst);
        }
        self.acted.set(now());
        self.back.store(false, SeqCst);
        self.mine.store(self.window(), SeqCst);
        Ok(())
    }
    pub(crate) fn left(&self) -> isize {
        let front = root(screen::front());
        self.left.lock().filter(|l| l.1 == front && l.2.elapsed() < AGAIN && alive(l.0)).map_or(0, |l| l.0)
    }
    /// Before it goes to this window: true when it must stay behind, because they are busy in another one, or have been since the last command worked in it.
    pub(crate) fn stays_behind(&self, hwnd: isize) -> bool {
        let w = root(hwnd);
        let again = !self.on() && w != 0 && self.left() == w;
        if !self.stays() && !(again && { self.window.store(w, SeqCst); self.step_aside() }) { return false }
        self.back.store(self.mine.load(SeqCst) == 0, SeqCst); // nothing was done yet, so it may be all they asked for
        self.bind(hwnd);
        true
    }
    /// Before a window is brought to the front: true when it must stay behind, because they are busy in another one.
    pub(crate) fn stays(&self) -> bool {
        let front = root(screen::front());
        let busy = self.typing() || self.real.fills() || self.on() && self.window() != 0 && front != 0 && !is_shell(front) && (front != self.window() || self.is_theirs());
        busy && self.step_aside()
    }
    /// What lies in front is what they are busy with, and nothing was done there for the command.
    fn is_theirs(&self) -> bool { self.along.load(SeqCst) && self.mine.load(SeqCst) == 0 }
    /// Before something comes to the front, or a page opens: whoever works with the real mouse goes on without it, so that it stays in its own window.
    pub(crate) fn others_aside(&self) { for b in self.others() { b.step_aside(); } }
    /// It asks for an app or a page now, so the next new window is its own.
    pub(crate) fn opening(&self) {
        self.note();
        self.opens.set(now());
    }

    /// The part of its window that has the keyboard.
    pub(crate) fn focused(&self) -> isize {
        let front = self.front();
        let part = apart::focus_of(front);
        // of two windows of one program the other one may have it, and that one is theirs
        if part != 0 && part != front && root(part) == root(front) { self.focus.store(part, SeqCst); return part }
        Some(self.focus.load(SeqCst)).filter(|f| alive(*f) && root(*f) == root(front) && unsafe { IsWindowVisible(h(*f)) }.as_bool()).unwrap_or(front)
    }
    pub(crate) fn set_focus(&self, part: isize) { self.focus.store(part, SeqCst) }
    /// A browser only takes keys for its page while it thinks that it is the active one, and at a click it would bring itself to the front to become that.
    fn tell_active(&self) {
        let (w, front) = (self.window(), root(screen::front()));
        if w == 0 || w == front || !draws_itself(w) { return }
        if self.told.lock().is_some_and(|t| t.0 == w && t.1 == front && t.2.elapsed() < Duration::from_secs(2)) { return }
        if self.told.lock().is_some_and(|t| t.0 != w) { self.tell_inactive() }
        *self.told.lock() = Some((w, front, Instant::now()));
        for _ in 0..10 {
            activation(w, WA_ACTIVE);
            if self.lent.lock().is_none() || root(apart::focus_of(w)) == root(w) { break }
            std::thread::sleep(Duration::from_millis(10)); // it was busy
        }
    }
    /// Does one step in its window. Two windows of one browser share the keyboard, so there a step in one takes it from the other: when they are in the other one, the step waits
    /// until they have not typed for a moment, and they get it back right after it, or after the whole drag.
    pub(crate) fn borrow<T>(&self, step: impl FnOnce() -> T) -> T {
        if self.lent.lock().is_none() && self.shares() {
            let front = root(screen::front());
            let begun = Instant::now();
            while self.typed.since() < PAUSE && begun.elapsed() < Duration::from_secs(15) { std::thread::sleep(Duration::from_millis(20)) }
            let me = self.me.clone();
            let keys = loan::Keys::hold(front, move || if let Some(b) = me.upgrade() { b.touch() });
            *self.lent.lock() = Some(Lent { theirs: front, above: loan::Above::keep(front), keys });
            *self.told.lock() = None;
        } else if self.lent.lock().is_some() && root(apart::focus_of(self.window())) != root(self.window()) {
            *self.told.lock() = None; // they took it back between two steps
        }
        let quiet = Quiet::of(self);
        let done = step();
        drop(quiet);
        if !self.keeps.load(SeqCst) { self.returns_it() }
        done
    }
    /// Their window and its own are of one program, such as two windows of a browser.
    fn shares(&self) -> bool {
        let thread = |w: isize| unsafe { GetWindowThreadProcessId(h(w), None) };
        self.behind() && thread(root(screen::front())) == thread(self.window())
    }
    pub(crate) fn together(&self, on: bool) -> bool {
        self.keeps.store(on, SeqCst);
        if !on { self.returns_it() }
        on && self.shares()
    }
    fn returns_it(&self) {
        if self.posted.holds() { return }
        let Some(Lent { theirs, above, keys }) = self.lent.lock().take().filter(|l| alive(l.theirs)) else { return };
        let front = root(screen::front());
        if front != theirs && front != root(self.window()) && self.known.lock().0.contains(&front) {
            // they went on to a third window meanwhile, and that one stays. A new one is its own
            if let Some(a) = above { a.behind(front) }
            return;
        }
        for _ in 0..10 {
            if root(screen::front()) == theirs && !self.takes_theirs(theirs) { break }
            hands::to_front(theirs);
            std::thread::sleep(Duration::from_millis(3));
        }
        drop(above);
        self.tucks(theirs);
        drop(keys); // last, when what they typed can only go to their window
    }
    /// What they type in this window of theirs goes to its own one of the same program instead, or to one that its step has just opened.
    fn takes_theirs(&self, theirs: isize) -> bool {
        let typed = root(apart::focus_of(theirs));
        typed != theirs && (typed == root(self.window()) || !self.known.lock().0.contains(&typed))
    }
    fn tell_inactive(&self) {
        if let Some((w, ..)) = self.told.lock().take().filter(|t| root(screen::front()) != t.0) { activation(w, WA_INACTIVE) }
    }

    // --- what it sees -----------------------------------------------------
    /// A screen with nothing on it but its own window and what belongs to that.
    pub(crate) fn picture(&self, mon: Area) -> Picture {
        self.keep_awake();
        apart::grab_of(mon, &self.layers())
    }
    /// Its window and the menus and dialogs of it, front first.
    pub fn layers(&self) -> Vec<isize> {
        let w = self.window();
        let mut out: Vec<isize> = apart::shown().into_iter().filter(|x| *x == w || belongs(*x, w)).collect();
        if !out.contains(&w) { out.push(w) }
        out
    }
}

fn activation(w: isize, how: u32) {
    unsafe { SendMessageTimeoutW(h(w), WM_ACTIVATE, WPARAM(how as usize), LPARAM(0), SMTO_ABORTIFHUNG, 200, None); }
}
/// The whole window a part or a dialog belongs to.
pub fn root(hwnd: isize) -> isize {
    if hwnd == 0 { return 0 }
    unsafe {
        let mut w = match GetAncestor(h(hwnd), GA_ROOT).0 as isize { 0 => hwnd, r => r };
        while let Ok(owner) = GetWindow(h(w), GW_OWNER) { // some programs hide the owner of all their windows
            if owner.is_invalid() || !IsWindowVisible(owner).as_bool() { break }
            w = owner.0 as isize;
        }
        w
    }
}
fn alive(hwnd: isize) -> bool {
    hwnd != 0 && unsafe { IsWindow(Some(h(hwnd))) }.as_bool()
}
/// Whether a window is minimised or put away, but not gone.
pub fn put_away(hwnd: isize) -> bool {
    alive(hwnd) && unsafe { IsIconic(h(hwnd)).as_bool() || !IsWindowVisible(h(hwnd)).as_bool() }
}
/// Opens a window that was minimised or put away, behind all others, because it says nothing about itself until then. False: it is gone.
pub fn shows(hwnd: isize) -> bool {
    if !alive(hwnd) { return false }
    let w = h(hwnd);
    if put_away(hwnd) {
        unsafe {
            let _ = ShowWindow(w, SW_SHOWNOACTIVATE);
            if root(screen::front()) != hwnd { let _ = SetWindowPos(w, Some(HWND_BOTTOM), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE); }
        }
    }
    true
}
/// The desktop and the taskbar are no windows to work in beside others.
fn is_shell(hwnd: isize) -> bool {
    matches!(win::class(hwnd).as_str(), "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd" | "XamlExplorerHostIslandWindow")
}
/// A window somebody would call one.
fn is_plain(hwnd: isize) -> bool {
    let style = unsafe { GetWindowLongW(h(hwnd), GWL_EXSTYLE) } as u32;
    style & (WS_EX_TOOLWINDOW.0 | WS_EX_NOACTIVATE.0) == 0 && !win::title(hwnd).is_empty() && !is_shell(hwnd)
}
/// Browsers, and the apps that are built from one, draw everything themselves.
pub(crate) fn draws_itself(hwnd: isize) -> bool {
    let class = win::class(hwnd);
    class.starts_with("Chrome_WidgetWin") || class.starts_with("Mozilla")
}
/// Apps in the newer looks of Windows take a click only from the real mouse. Their buttons can be pressed by asking the app for it.
pub(crate) fn needs_asking(hwnd: isize) -> bool {
    let class = win::class(hwnd);
    ["DesktopChildSiteBridge", "DesktopWindowContentBridge", "InputSite", "CoreWindow", "ApplicationFrame"].iter().any(|c| class.contains(c))
}
/// A menu, a list that has dropped down or a dialog of this window. A browser says whose they are, other programs only which thread made them.
fn belongs(x: isize, w: isize) -> bool {
    unsafe {
        if GetWindow(h(x), GW_OWNER).is_ok_and(|o| !o.is_invalid() && IsWindowVisible(o).as_bool()) { return root(x) == root(w) }
        let style = GetWindowLongW(h(x), GWL_EXSTYLE) as u32;
        GetWindowThreadProcessId(h(x), None) == GetWindowThreadProcessId(h(w), None) && (style & (WS_EX_TOOLWINDOW.0 | WS_EX_NOACTIVATE.0) != 0 || win::title(x).is_empty())
    }
}

// --- the mouse and the keyboard --------------------------------------------------------

/// The real ones, or messages to its own window.
struct Either(Arc<Beside>);
impl Either {
    /// Keys that are for the whole PC, such as the volume.
    fn global(items: &[INPUT]) -> bool {
        items.iter().any(|i| i.r#type == INPUT_KEYBOARD && matches!(unsafe { i.Anonymous.ki.wVk.0 }, 0x5B | 0x5C | 0xAD..=0xB7 | 0x2C))
    }
    /// Keeps what is still down after this, as what would let it go.
    fn remember(held: &mut Vec<INPUT>, items: &[INPUT]) {
        for i in items {
            unsafe {
                if i.r#type == INPUT_KEYBOARD && i.Anonymous.ki.wVk.0 != 0 {
                    let vk = i.Anonymous.ki.wVk.0;
                    held.retain(|u| u.r#type != INPUT_KEYBOARD || u.Anonymous.ki.wVk.0 != vk);
                    if i.Anonymous.ki.dwFlags.0 & 2 == 0 { held.push(hands::key(vk, true)) }
                } else if i.r#type == INPUT_MOUSE {
                    for (on, off) in [(2, 4), (8, 16), (32, 64)] {
                        let f = i.Anonymous.mi.dwFlags.0;
                        if f & (on | off) == 0 { continue }
                        held.retain(|u| u.r#type != INPUT_MOUSE || u.Anonymous.mi.dwFlags.0 != off);
                        if f & on != 0 { held.push(hands::mouse(off, 0, 0, 0)) }
                    }
                }
            }
        }
    }
}
impl Device for Either {
    fn cursor(&self) -> (i32, i32) { if self.0.on() { self.0.posted.cursor() } else { self.0.real.cursor() } }
    fn set_cursor(&self, x: i32, y: i32) { if self.0.on() { self.0.posted.set_cursor(x, y) } else { self.0.real.set_cursor(x, y) } }
    fn down(&self, vk: i32) -> bool { self.0.real.down(vk) }
    fn caps(&self) -> bool { !self.0.on() && self.0.real.caps() }
    fn called_off(&self) -> bool { self.0.on() && self.0.posted.called_off() }
    fn desktop(&self) -> (i32, i32, i32, i32) { if self.0.on() { self.0.posted.desktop() } else { self.0.real.desktop() } }
    fn send(&self, items: &[INPUT]) -> bool {
        let mut held = self.0.held.lock();
        if !self.0.on() {
            Self::remember(&mut held, items);
            return self.0.real.send(items);
        }
        // a game only listens to the real keyboard, and keys go to the window in front. Its mouse stays theirs
        if items.iter().all(|i| i.r#type == INPUT_KEYBOARD) && self.0.real.fills() && !self.0.behind() {
            Self::remember(&mut held, items);
            return self.0.real.send(items);
        }
        drop(held);
        if Self::global(items) { return self.0.real.send(items) }
        self.0.borrow(|| { self.0.tell_active(); self.0.posted.send(items) })
    }
}

/// A browser brings its window to the front when somebody clicks in it, also when the click is a message and they are typing in another window of the same browser.
/// It leaves that out for a window that says it is never active, so for the moment of a step its window says so.
struct Quiet(isize);
impl Quiet {
    fn of(b: &Beside) -> Option<Self> {
        let w = b.window();
        let style = unsafe { GetWindowLongW(h(w), GWL_EXSTYLE) };
        if !b.behind() || !draws_itself(w) || style as u32 & WS_EX_NOACTIVATE.0 != 0 { return None }
        unsafe { SetWindowLongW(h(w), GWL_EXSTYLE, style | WS_EX_NOACTIVATE.0 as i32) };
        Some(Self(w))
    }
}
impl Drop for Quiet {
    fn drop(&mut self) {
        apart::drained(self.0); // not before it has read the step
        unsafe { SetWindowLongW(h(self.0), GWL_EXSTYLE, GetWindowLongW(h(self.0), GWL_EXSTYLE) & !(WS_EX_NOACTIVATE.0 as i32)) };
    }
}

// --- the signal ---------------------------------------------------------------------

/// Keeps the page in this window awake while other windows cover it, for as long as someone looks into it. awake: from the last look. A page that slept says at first what it showed when it fell asleep.
pub fn stay_awake(hwnd: isize, awake: &mut Option<Awake>) {
    if hwnd == 0 || !draws_itself(hwnd) || root(screen::front()) == root(hwnd) { return *awake = None }
    match awake {
        Some(a) => a.again(),
        None => {
            *awake = Awake::new();
            std::thread::sleep(Duration::from_millis(400));
        }
    }
}
/// A window of one pixel that nobody can see or click, of the kind the taskbar uses for its previews. It is there for as long as this lives.
pub struct Awake {
    window: isize,
    thread: u32,
    said: Instant,
}
impl Awake {
    fn new() -> Option<Self> {
        let (to, from) = std::sync::mpsc::channel();
        std::thread::Builder::new().name("awake".into()).spawn(move || unsafe {
            let class = windows::core::w!("TaskListThumbnailWnd");
            let me = windows::Win32::System::LibraryLoader::GetModuleHandleW(None).unwrap_or_default();
            unsafe extern "system" fn plain(w: HWND, m: u32, a: WPARAM, b: LPARAM) -> LRESULT { unsafe { DefWindowProcW(w, m, a, b) } }
            RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(plain), hInstance: me.into(), lpszClassName: class, ..Default::default() }); // it is there already the second time
            let made = CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_LAYERED | WS_EX_TRANSPARENT, class, windows::core::w!(""), WS_POPUP, 0, 0, 1, 1, None, None, Some(me.into()), None);
            let _ = to.send(made.as_ref().ok().map(|w| (w.0 as isize, windows::Win32::System::Threading::GetCurrentThreadId())));
            let Ok(w) = made else { return };
            let _ = SetLayeredWindowAttributes(w, COLORREF(0), 0, LWA_ALPHA);
            let _ = ShowWindow(w, SW_SHOWNOACTIVATE);
            let mut m = MSG::default();
            while GetMessageW(&mut m, None, 0, 0).0 > 0 { DispatchMessageW(&m); }
            let _ = ShowWindow(w, SW_HIDE);
            let _ = DestroyWindow(w);
        }).ok()?;
        let (window, thread) = from.recv().ok()??;
        Some(Self { window, thread, said: Instant::now() })
    }
    /// Once more, because a real preview that closed has ended it.
    fn again(&mut self) {
        if self.said.elapsed() < Duration::from_secs(2) { return }
        self.said = Instant::now();
        unsafe { windows::Win32::UI::Accessibility::NotifyWinEvent(EVENT_OBJECT_SHOW, h(self.window), OBJID_WINDOW.0, CHILDID_SELF as i32) }
    }
}
impl Drop for Awake {
    fn drop(&mut self) {
        unsafe { let _ = PostThreadMessageW(self.thread, WM_QUIT, WPARAM(0), LPARAM(0)); }
    }
}

// --- the pairs -----------------------------------------------------------------------

pub type Pair = (Arc<Hands>, Arc<Eyes>, Arc<Beside>);
/// Hands and eyes that begin with the real mouse and step aside when they want it back.
pub fn pair() -> Pair { with(false, Box::new(Real)) }
/// Hands and eyes that never use the mouse, for what is done beside a task.
pub fn always() -> Pair { with(true, Box::new(Real)) }
/// With another mouse and keyboard in place of the real ones.
pub fn with(always: bool, real: Box<dyn Device>) -> Pair {
    let b = Beside::new(always, real);
    let eyes = Arc::new(Eyes::beside(b.clone()));
    (Arc::new(Hands::beside(Box::new(Either(b.clone())), b.clone(), eyes.clone())), eyes, b)
}
