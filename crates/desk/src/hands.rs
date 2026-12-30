//! Mouse, keyboard, windows and app launching. Nothing here decides anything.
use crate::beside::{self, Beside};
use crate::os::hands::{BLOCKED, Bell, before, NOT_YOURS, button, held, instead, is_app, last_input, launch, letters, meant, moved, named, open_apart, scan, show, start, strokes, ticks, to_screen, typed_with_keys, wheel, whole_pc, window_of};
use crate::papers;
use crate::screen::{self, Eyes, front};
use crate::text::{self, split};
use dive_types::{Area, Fault, Result, difflib, failed, now, py, re};
use parking_lot::{Mutex, RwLock};
use std::sync::{Arc, LazyLock, OnceLock};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::time::Instant;

#[cfg(windows)]
pub use crate::os::hands::absolute;
#[cfg(target_os = "macos")]
pub use crate::os::hands::{Corner, corner, executable};
pub use crate::os::hands::{Input, Real, browser, installed, is_elevated, key, opens, process_name, programs, running, windows};
#[cfg(windows)]
pub use crate::os::hands::OURS;
pub(crate) use crate::os::hands::to_front;

pub const KEYS: [(&str, u16); 46] = [
    ("enter", 0x0D), ("return", 0x0D), ("tab", 0x09), ("esc", 0x1B), ("escape", 0x1B), ("space", 0x20), ("backspace", 0x08),
    ("delete", 0x2E), ("del", 0x2E), ("insert", 0x2D), ("home", 0x24), ("end", 0x23), ("pageup", 0x21), ("pagedown", 0x22),
    ("up", 0x26), ("down", 0x28), ("left", 0x25), ("right", 0x27), ("ctrl", 0x11), ("control", 0x11), ("shift", 0x10),
    ("alt", 0x12), ("win", 0x5B), ("windows", 0x5B), ("printscreen", 0x2C), ("menu", 0x5D),
    ("playpause", 0xB3), ("nexttrack", 0xB0), ("prevtrack", 0xB1), ("mute", 0xAD), ("volumedown", 0xAE), ("volumeup", 0xAF),
    ("plus", 0xBB), ("minus", 0xBD),
    ("f1", 0x70), ("f2", 0x71), ("f3", 0x72), ("f4", 0x73), ("f5", 0x74), ("f6", 0x75), ("f7", 0x76), ("f8", 0x77), ("f9", 0x78), ("f10", 0x79), ("f11", 0x7A), ("f12", 0x7B),
];
/// Seconds of moving the mouse that mean they want it back.
pub const WANTS_IT: f64 = 0.25;
/// They did something in the very window it works in.
pub const MEDDLED: &str = "they clicked, typed or scrolled in this window themselves just now, so it may look different and the keyboard may be in another field. What they did there is wanted: leave it as it is, look again and go on from there";
/// Keys that this computer takes for itself, so the one that a window shows never gets them, or gets them only with a setting nobody can see.
const STAYS_HERE: &str = "this window shows another computer, and this key would work on their own one instead. Click the Start button, the taskbar or the X in the picture";
fn stays_here(codes: &[u16]) -> bool {
    let (ctrl, alt) = (codes.contains(&0x11), codes.contains(&0x12));
    codes.iter().any(|c| matches!(c, 0x5B | 0x5C)) || alt && codes.iter().any(|c| matches!(c, 0x09 | 0x1B | 0x73)) || ctrl && codes.contains(&0x1B) || ctrl && alt && codes.contains(&0x2E)
}
/// Seconds it waits at most for them to be done there.
const WAITS: f64 = 30.0;

/// "ctrl+shift+t" as virtual key codes. An error on an unknown name.
pub fn parse_keys(combo: &str) -> Result<Vec<u16>> {
    let combo = combo.to_lowercase();
    let combo = text::strip(&combo);
    let parts: Vec<&str> = match combo.strip_suffix('+') {
        Some(rest) => rest.trim_end_matches('+').split('+').chain(["+"]).collect(),
        None => combo.split('+').collect(),
    };
    let mut out = vec![];
    for name in parts.into_iter().filter(|p| !p.is_empty()).map(|p| text::strip(p).replace([' ', '_'], "")) {
        let name = name.strip_prefix("arrow").filter(|n| ["up", "down", "left", "right"].contains(n)).unwrap_or(&name); // "ArrowUp", as pages call it
        let mut units = name.encode_utf16();
        if let Some(k) = named(name).or_else(|| KEYS.iter().find(|k| k.0 == name).map(|k| k.1)) {
            out.push(k);
        } else if let (Some(unit), None) = (units.next(), units.next()) {
            let Some((code, shift)) = scan(unit) else { return failed(format!("unknown key {name}")) };
            if shift && !out.contains(&0x10) { out.push(0x10) }
            out.push(code);
        } else {
            return failed(format!("unknown key {name}"));
        }
    }
    if out.is_empty() { failed("no key given") } else { Ok(out) }
}

// --- what is sent ------------------------------------------------------------------
fn down(codes: &[u16]) -> impl Iterator<Item = Input> {
    codes.iter().map(|c| key(*c, false))
}
fn up(codes: &[u16]) -> impl Iterator<Item = Input> {
    codes.iter().rev().map(|c| key(*c, true))
}
/// A whole piece of text as key presses, in one batch.
pub fn typed(text: &str) -> Vec<Input> {
    let mut out = Vec::with_capacity(text.len() * 2);
    for ch in text.chars() {
        if let Some(vk) = match ch { '\n' => Some(0x0D), '\t' => Some(0x09), _ => None } {
            out.extend([key(vk, false), key(vk, true)]);
        } else {
            letters(ch, &mut out);
        }
    }
    out
}

/// The mouse and keyboard themselves. Tests bring pretend ones.
pub trait Device: Send + Sync {
    fn cursor(&self) -> (i32, i32);
    fn set_cursor(&self, x: i32, y: i32);
    fn down(&self, vk: i32) -> bool;
    /// Whether a button of the mouse is down, or was since the last time this was asked.
    fn clicked(&self) -> bool { false }
    fn caps(&self) -> bool { false }
    /// Seconds since they did anything with their mouse or keyboard.
    fn quiet(&self) -> f64 { f64::INFINITY }
    /// Whether the window in front fills the screen, as games and films do.
    fn fills(&self) -> bool { false }
    /// Whether the PC plays something they can hear.
    fn sounds(&self) -> bool { false }
    /// Whether the screen is locked. Then it takes nothing but the keys for the sound.
    fn locked(&self) -> bool { false }
    /// Work begins (true) that needs the screen to be on, or is over.
    fn lights(&self, _on: bool) {}
    /// Whether a drag had to be called off, because it would have ended where the real mouse is.
    fn called_off(&self) -> bool { false }
    /// Whether the system took all of them.
    fn send(&self, items: &[Input]) -> bool;
    /// left, top, width and height of all screens together
    fn desktop(&self) -> (i32, i32, i32, i32);
}
pub(crate) const LOCKED: &str = "The screen is locked, so nothing can be pressed or typed until they unlock it";
/// Keys for the sound and for music work on a locked screen too.
pub(crate) fn for_sound(number: u16) -> bool { (0xAD..=0xB3).contains(&number) }
/// What gets out of the way before the real mouse goes anywhere: Dive's own character, which can be carried around.
static WAY: OnceLock<Box<dyn Fn() + Send + Sync>> = OnceLock::new();
pub fn before_the_mouse(f: impl Fn() + Send + Sync + 'static) {
    let _ = WAY.set(Box::new(f));
}
pub(crate) fn way_free() {
    if let Some(f) = WAY.get() { f() }
}
/// When something was last pressed or moved that was not them using the PC: by Dive, or the key they hold to talk to it. And when they last did something. In milliseconds since the PC started.
static NOT_THEIRS: AtomicU32 = AtomicU32::new(0);
static THEIRS: AtomicU32 = AtomicU32::new(0);
/// What was pressed just now is not them doing something else.
pub fn not_theirs() {
    since_theirs();
    mine();
}
/// The last input is one of Dive's now.
pub(crate) fn mine() { NOT_THEIRS.store(ticks(), Ordering::SeqCst); }
/// Seconds since they last used the mouse or the keyboard.
pub fn since_theirs() -> f64 {
    let (last, mine, theirs) = (last_input(), NOT_THEIRS.load(Ordering::SeqCst), THEIRS.load(Ordering::SeqCst));
    let now = ticks(); // after the others, so that none of them is later
    let new = last.map_or(theirs, |last| later(now, last, mine, theirs));
    if new != theirs { THEIRS.store(new, Ordering::SeqCst) }
    f64::from(now.wrapping_sub(new)) / 1000.0
}
/// When they last did something, as it is known now: at `last`, unless that was Dive. The clock starts again after 49 days, so what counts is how long ago each was. Which number is larger says nothing: the zero from the start would lie in the future from the 25th day on.
fn later(now: u32, last: u32, mine: u32, theirs: u32) -> u32 {
    let ago = |t: u32| now.wrapping_sub(t);
    if ago(last).saturating_add(30) < ago(mine) && ago(last) < ago(theirs) { last } else { theirs }
}

pub struct Hands {
    device: Box<dyn Device>,
    stop: AtomicBool,
    bell: Bell,
    /// paused while the user is talking to us
    held_until: AtomicU64,
    /// when we last pressed Escape ourselves
    own_escape: AtomicU64,
    /// where we left the cursor
    expected: Mutex<Option<(i32, i32)>>,
    /// name in small letters: what the system calls it
    apps: Arc<RwLock<Vec<(String, String)>>>,
    /// the window these hands belong to, and the eyes for it. None: all goes to the device as it is
    beside: Option<(Arc<Beside>, Arc<Eyes>)>,
    /// The last switch to an app that was open: the window from before, and the one that came
    switched: Mutex<Option<(isize, isize)>>,
    /// Whether these are for the real windows and apps.
    real: bool,
}
/// Keys such as ctrl or shift stay down meanwhile, and always come up again.
struct Holding<'a>(&'a Hands, Vec<Input>);
impl Drop for Holding<'_> {
    fn drop(&mut self) {
        if !self.1.is_empty() { self.0.device.send(&self.1); }
    }
}
impl Default for Hands {
    fn default() -> Self { Self::new() }
}

impl Hands {
    pub fn new() -> Self {
        Self::with(Box::new(Real), vec![]).listed()
    }
    /// The hands of a pair that works in one window (see beside.rs).
    pub(crate) fn beside(device: Box<dyn Device>, b: Arc<Beside>, eyes: Arc<Eyes>) -> Self {
        Self { beside: Some((b, eyes)), ..Self::with(device, vec![]) }.listed()
    }
    /// The installed apps are looked up once, for all hands together.
    fn listed(mut self) -> Self {
        static APPS: LazyLock<Arc<RwLock<Vec<(String, String)>>>> = LazyLock::new(|| {
            let apps = Arc::<RwLock<Vec<(String, String)>>>::default();
            let to = apps.clone();
            let _ = std::thread::Builder::new().name("apps".into()).spawn(move || match installed() {
                Ok(all) => *to.write() = all,
                Err(e) => eprintln!("could not list installed apps: {e}"),
            });
            apps
        });
        self.apps = APPS.clone();
        self.real = true;
        self
    }
    /// With another mouse and keyboard, and these apps.
    pub fn with(device: Box<dyn Device>, apps: Vec<(String, String)>) -> Self {
        Self { device, stop: AtomicBool::new(false), bell: Bell::new(), held_until: AtomicU64::new(0), own_escape: AtomicU64::new(0), expected: Mutex::new(None), apps: Arc::new(RwLock::new(apps)), beside: None, switched: Mutex::new(None), real: false }
    }

    // --- safety -----------------------------------------------------------
    fn nap(&self, seconds: f64, or_changed: bool) { self.bell.nap(seconds, or_changed) }
    pub fn wait_while_held(&self) {
        while !self.stopped() {
            let left = self.held_until() - now();
            if left <= 0.0 { return }
            self.nap(left, true);
        }
    }
    pub fn begin(&self) {
        self.stop.store(false, Ordering::SeqCst);
        self.bell.clear();
        *self.expected.lock() = Some(self.device.cursor());
    }
    pub fn stop(&self) {
        self.stop.store(true, Ordering::SeqCst);
        self.bell.stop();
    }
    pub fn stopped(&self) -> bool {
        self.stop.load(Ordering::SeqCst)
    }
    pub fn hold_until(&self, at: f64) {
        self.held_until.store(at.to_bits(), Ordering::SeqCst);
        self.bell.change();
    }
    pub fn held_until(&self) -> f64 {
        f64::from_bits(self.held_until.load(Ordering::SeqCst))
    }
    /// When we last pressed Escape ourselves. Any other Escape is theirs and means stop.
    pub fn own_escape(&self) -> f64 {
        f64::from_bits(self.own_escape.load(Ordering::SeqCst))
    }
    fn escaped(&self) {
        self.own_escape.store(now().to_bits(), Ordering::SeqCst);
    }
    pub fn expected(&self) -> Option<(i32, i32)> {
        *self.expected.lock()
    }
    pub fn expect(&self, at: Option<(i32, i32)>) {
        *self.expected.lock() = at;
    }
    /// How far they pushed the mouse since it was last put somewhere. Counted once: from then on it belongs there. For games, which a bump must not hold up.
    pub fn shoved(&self) -> i32 {
        let mut expected = self.expected.lock();
        let Some((ex, ey)) = *expected else { return 0 };
        let (x, y) = self.device.cursor();
        let far = (x - ex).abs() + (y - ey).abs();
        if far <= 40 { return 0 }
        *expected = Some((x, y));
        far
    }
    fn mode(&self) -> Option<&Beside> { self.beside.as_ref().map(|b| &*b.0) }
    /// These hands, while they work without the mouse.
    fn aside(&self) -> Option<&Beside> { self.mode().filter(|b| b.on()) }
    /// What is there on the screen, or in its own window while that lies behind theirs.
    pub(crate) fn grab(&self, area: Area) -> dive_types::Picture {
        match self.aside() { Some(b) if b.behind() => crate::apart::grab_of(area, &b.layers()), _ => screen::grab(area) }
    }
    /// The window that is in front for these hands.
    fn front(&self) -> isize { self.mode().map_or_else(front, |b| b.front()) }
    /// Whether what is sent now goes to another computer. Hands that are only made up reach none.
    fn reaches_another(&self, front: isize) -> bool { self.real && beside::distant(front) }
    /// An error once they stopped it. Waits while they talk or move the mouse.
    pub fn check(&self) -> Result {
        self.wait_while_held();
        if let (Some((ex, ey)), false, None) = (self.expected(), self.stopped(), self.aside()) {
            let (x, y) = self.device.cursor();
            if (x - ex).abs() + (y - ey).abs() > 40 { self.give_way() }
        }
        if let Some(b) = self.mode() {
            b.watch();
        }
        if self.stopped() { Err(Fault::Stopped) } else { Ok(()) }
    }
    /// They moved the mouse. A bump, or a hand that settles on it, only holds things up for a moment. A click or going on moving means they want it for themselves: then the
    /// work goes on without it, or waits until they are done where that is not possible. It never ends for this.
    fn give_way(&self) {
        let begun = Instant::now();
        let (mut rested, mut at) = (begun, self.device.cursor());
        while !self.stopped() {
            let now = self.device.cursor();
            let pressed = [1, 2].iter().any(|k| self.device.down(*k));
            if let Some(b) = self.mode() && (pressed || begun.elapsed().as_secs_f64() > WANTS_IT && rested.elapsed().as_secs_f64() < 0.1) && b.step_aside() {
                if pressed && b.under_mouse() { b.clicked_here() }
                return self.expect(None);
            }
            if pressed || now != at {
                (at, rested) = (now, Instant::now());
            } else if rested.elapsed().as_secs_f64() > 0.3 {
                self.expect(Some(at));
                return;
            }
            self.nap(0.01, false);
        }
    }
    /// What they did in its window since then: Some(true) when they clicked or typed there, and then it has waited until they were done. Some(false) when they may have scrolled.
    pub fn meddled(&self, since: f64) -> Result<Option<bool>> {
        let Some(b) = self.mode() else { return Ok(None) };
        let found = b.meddled(since);
        let begun = Instant::now();
        while found == Some(true) && !b.rested() && begun.elapsed().as_secs_f64() < WAITS { self.pause(0.05)? }
        Ok(found)
    }
    pub fn pause(&self, seconds: f64) -> Result {
        let begun = Instant::now();
        loop {
            let left = seconds - begun.elapsed().as_secs_f64();
            if left <= 0.0 { return Ok(()) }
            self.check()?;
            self.nap(left.min(0.01), false);
        }
    }

    // --- input ------------------------------------------------------------
    fn send(&self, items: &[Input]) -> Result {
        if self.device.send(items) { Ok(()) } else { failed(if self.device.locked() { LOCKED } else { BLOCKED }) }
    }
    /// Before anything that reaches their windows, also by the ways that need neither the keyboard nor the mouse.
    fn reach(&self) -> Result {
        self.check()?;
        if self.device.locked() { failed(LOCKED) } else { Ok(()) }
    }
    /// Before each own step.
    fn step(&self) -> Result {
        self.check()?;
        let Some(b) = self.mode() else { return Ok(()) };
        let aside = b.on();
        let begun = Instant::now();
        while b.waits_for_them() && begun.elapsed().as_secs_f64() < beside::ASKS { self.pause(0.02)? }
        b.steps()?;
        if aside && !b.on() { self.expect(None) } // the real mouse is wherever they left it
        Ok(())
    }
    pub fn keys(&self, combo: &str) -> Result {
        let Some(codes) = self.to_press(combo)? else { return Ok(()) };
        self.send(&down(&codes).chain(up(&codes)).collect::<Vec<_>>())
    }
    /// The keys that mean this in the window in front, when they may be pressed there. None: it was done without a key.
    fn to_press(&self, combo: &str) -> Result<Option<Vec<u16>>> {
        if !parse_keys(combo).is_ok_and(|codes| codes.iter().all(|c| for_sound(*c))) { self.reach()? }
        self.step()?;
        let front = self.front();
        let codes = meant(parse_keys(combo)?, front);
        if stays_here(&codes) && self.reaches_another(front) { return failed(STAYS_HERE) }
        if whole_pc(&codes) && self.aside().is_some_and(|b| b.stays()) { return failed(NOT_YOURS) }
        if let Some(done) = instead(&codes, front) { return done.map(|()| None) }
        if codes.contains(&0x1B) { self.escaped() }
        Ok(Some(codes))
    }
    /// At most forty letters at a time, so that it stops within a word or two when they say so.
    pub fn type_text(&self, text: &str) -> Result {
        // a short text comes in a few letters at a time, as fast as they can be seen to come: a dozen times at most, one for each picture on the screen
        let n = text.chars().count();
        let (few, nap) = if n <= 160 { (n.div_ceil(12).max(2), 0.012) } else { (40, 0.004) };
        let (mut rest, mut starts, mut checked, begun) = (text, true, 0, now());
        while !rest.is_empty() {
            if self.meddled(begun)? == Some(true) { return failed(format!("{MEDDLED}. {} of {n} letters of this text were typed before that", n - rest.chars().count())) }
            self.reach()?;
            self.step()?;
            let front = self.front();
            if self.reaches_another(front) {
                let caps = self.device.caps();
                let none: String = if checked == front { String::new() } else { rest.chars().filter(|c| strokes(*c, caps, front).is_none()).take(10).collect() };
                checked = front;
                if !none.is_empty() { return failed(format!("this window shows another computer, which only takes single keys, and {none:?} cannot be typed with one on their keyboard. Write it without them, or say what is left for them to type. {} of {n} letters were typed before that", n - rest.chars().count())) }
                let part = py::head(rest, 4); // over a network they come one by one
                rest = &rest[part.len()..];
                for c in part.chars() { self.send(&strokes(c, caps, front).unwrap_or_default())?; self.nap(0.008, false) }
                continue;
            }
            let whole = self.beside.as_ref().filter(|b| b.0.on() && beside::needs_asking(b.0.focused()));
            let part = py::head(rest, if whole.is_some() { 40 } else { few });
            rest = &rest[part.len()..];
            if let Some((_, eyes)) = whole { eyes.fill(part)?; continue }
            self.send(&typed_with_keys(part, starts, self.device.caps(), self.front()))?;
            starts = part.ends_with(['\n', '\t']);
            if !rest.is_empty() { self.nap(nap, false) }
        }
        Ok(())
    }
    /// Python: move()
    pub fn move_to(&self, x: f64, y: f64) -> Result {
        self.reach()?;
        self.step()?;
        self.put(x as i32, y as i32);
        Ok(())
    }
    fn put(&self, x: i32, y: i32) {
        self.device.set_cursor(x, y);
        self.expect(Some(self.device.cursor()));
    }
    /// Moves like a real mouse. Apps that follow a drag need these events; setting the cursor does not always send them.
    pub fn glide(&self, x: f64, y: f64) -> Result {
        self.check()?;
        self.send(&[moved(x, y, self.device.desktop())])?;
        self.expect(Some((x as i32, y as i32)));
        Ok(())
    }
    /// The keys to hold during a click or a drag.
    fn held_keys(&self, combo: Option<&str>, drags: bool) -> Result<Vec<u16>> {
        let Some(combo) = combo.filter(|c| !c.is_empty()) else { return Ok(vec![]) };
        let codes = parse_keys(combo)?;
        if stays_here(&codes) && self.reaches_another(self.front()) { return failed(STAYS_HERE) }
        Ok(held(codes, drags))
    }
    fn holding(&self, codes: Vec<u16>) -> Result<Holding<'_>> {
        let release = Holding(self, up(&codes).collect()); // made first, so that the keys come up even when only some of them were taken
        if !codes.is_empty() { self.send(&down(&codes).collect::<Vec<_>>())? }
        Ok(release)
    }
    /// The keys, the presses and the keys coming up again go out as one batch, so nothing can get in between.
    pub fn click(&self, x: f64, y: f64, which: &str, count: u32, hold: Option<&str>) -> Result {
        self.move_to(x, y)?;
        if let Some((b, eyes)) = self.beside.as_ref().filter(|b| b.0.on()) && which == "left" && b.posted.part(x as i32, y as i32).is_some_and(beside::needs_asking) { return eyes.press(x as i32, y as i32) }
        self.nap(0.004, false); // lets hover state register before the press
        let codes = self.held_keys(hold, false)?;
        if self.reaches_another(self.front()) { return self.click_there(x, y, which, count, &codes) }
        let mut items: Vec<Input> = down(&codes).collect();
        for _ in 0..count.clamp(1, 3) { items.extend([button(which, false), button(which, true)]) }
        items.extend(up(&codes));
        let sent = self.send(&items);
        if sent.is_err() && !codes.is_empty() { self.device.send(&up(&codes).collect::<Vec<_>>()); }
        sent
    }
    /// A click on another computer: it hears of the mouse a moment later, and of a press only when that lasts.
    fn click_there(&self, x: f64, y: f64, which: &str, count: u32, codes: &[u16]) -> Result {
        self.glide(x, y)?;
        self.nap(0.05, false);
        self.check()?;
        let _held = self.holding(codes.to_vec())?;
        for _ in 0..count.clamp(1, 3) {
            let up = Holding(self, vec![button(which, true)]);
            self.send(&[button(which, false)])?;
            self.nap(0.035, false);
            drop(up);
            self.nap(0.035, false);
        }
        self.nap(0.1, false); // the picture of it has to come back
        Ok(())
    }
    /// A key several times, or held down for a while.
    pub fn press(&self, combo: &str, times: u32, ms: u32) -> Result {
        for _ in 0..times.clamp(1, 200) {
            if ms > 0 {
                let Some(codes) = self.to_press(combo)? else { continue };
                let _held = self.holding(codes)?;
                self.pause(ms.min(10000) as f64 / 1000.0)?;
            } else {
                self.keys(combo)?;
            }
            if times > 1 { self.nap(0.012, false) }
        }
        Ok(())
    }
    /// Two points: pick up, carry, drop. More points: one stroke through all of them, for drawing.
    pub fn drag(&self, points: &[(f64, f64)], which: &str, hold: Option<&str>) -> Result {
        let Some(b) = self.mode() else { return self.dragged(points, which, hold) };
        self.reach()?;
        self.step()?; // it may get the mouse back here, and that is no reason to do it twice
        let aside = b.on();
        b.carries.store(points.len() == 2, Ordering::SeqCst);
        let mut done = self.dragged(points, which, hold);
        b.carries.store(false, Ordering::SeqCst);
        if done.is_ok() && b.on() != aside { done = self.dragged(points, which, hold) } // they took the mouse in the middle of it: once more, without
        done
    }
    fn dragged(&self, points: &[(f64, f64)], which: &str, hold: Option<&str>) -> Result {
        let Some(&(x, y)) = points.first() else { return failed("a drag needs two points") };
        let drop = points.len() == 2;
        self.move_to(x, y)?;
        self.pause(0.05)?;
        let _held = self.holding(self.held_keys(hold, true)?)?;
        let _button = Holding(self, vec![button(which, true)]); // comes up before the keys do, whatever happens
        self.send(&[button(which, false)])?;
        let done = self.carry(points, drop);
        if done == Err(Fault::Stopped) && drop { // Escape calls a drag off, so nothing lands halfway
            self.escaped();
            self.send(&[key(0x1B, false), key(0x1B, true)])?;
        }
        done
    }
    fn carry(&self, points: &[(f64, f64)], drop: bool) -> Result {
        self.pause(if drop { 0.09 } else { 0.02 })?; // lists only let go of an item after a moment
        for w in points.windows(2) {
            for (x, y) in way(w[0], w[1], drop) {
                self.glide(x, y)?;
                self.nap(if drop { 0.008 } else { 0.004 }, false);
                self.goes_on()?;
            }
        }
        for _ in 0..if drop { 13 } else { 2 } { // the place to drop has to notice it first
            self.pause(0.01)?;
            self.goes_on()?;
        }
        Ok(())
    }
    fn goes_on(&self) -> Result {
        if self.device.called_off() { return failed(format!("this program leaves dragging to {}, and that only works with the real mouse, which they are using now. Nothing was moved. Try a menu, or cut and paste, or say what is left to do", dive_types::here::SYSTEM)) }
        Ok(())
    }
    pub fn scroll(&self, x: f64, y: f64, amount: i32) -> Result {
        self.move_to(x, y)?;
        self.send(&[wheel(amount.clamp(-30, 30))])
    }

    // --- windows and apps -------------------------------------------------
    /// Names of the installed apps, in small letters. Empty for a moment after the start.
    pub fn apps(&self) -> Vec<String> {
        self.apps.read().iter().map(|a| a.0.clone()).collect()
    }
    /// The installed app they mean, or None. "YouTube" is not "YouTube Playlist Downloader", but "Chrome" is "Google Chrome".
    pub fn find_app(&self, name: &str, strict: bool) -> Option<String> {
        let apps = self.apps.read();
        let names = || apps.iter().map(|a| a.0.as_str());
        let name = name.to_lowercase();
        let name = name.trim_matches([' ', '.']);
        if names().any(|a| a == name) { return Some(name.into()) }
        // words in an app's name that nobody says
        let plain = re!(r"\A\(?(?:app|desktop|studio|launcher|player|browser|client|beta|preview|for|windows|new|classic|x64|64-bit|[\d.]+)\)?\z");
        let mut full: Vec<&str> = names().filter(|a| a.strip_prefix(name).and_then(|r| r.strip_prefix(' ')).is_some_and(|r| split(r).all(|w| plain.is_match(w).unwrap_or(false)))).collect();
        if full.is_empty() {
            let end = format!(" {name}");
            full = names().filter(|a| a.ends_with(&end) && !a.contains("uninstall") && split(a).count() == split(name).count() + 1).collect();
        }
        if let [one] = full[..] { return Some(one.into()) }
        if strict { return None }
        difflib::close_matches(name, names(), 1, 0.8).first().map(|a| a.to_string())
    }
    /// Installed apps with a similar name, for the model to choose from.
    pub fn near(&self, name: &str) -> Vec<String> {
        let apps = self.apps.read();
        let names = || apps.iter().map(|a| a.0.as_str());
        let name = name.to_lowercase();
        let name = name.trim_matches([' ', '.']);
        let mut out: Vec<&str> = names().filter(|a| a.contains(name) && !a.contains("uninstall")).collect();
        out.sort_by_key(|a| a.chars().count());
        out.extend(difflib::close_matches(name, names(), 3, 0.5));
        let mut seen = std::collections::HashSet::new();
        out.into_iter().filter(|a| seen.insert(*a)).take(4).map(Into::into).collect()
    }
    /// What the system calls the app, or in words why there is none to open.
    pub fn app_to_open(&self, name: &str) -> Result<String> {
        let found = self.find_app(name, false);
        if let Some(id) = self.apps.read().iter().find(|a| Some(&a.0) == found.as_ref()).map(|a| a.1.clone()) { return Ok(id) }
        let near = self.near(name);
        failed(format!("no installed app called {name}. If a website by that name exists, open it with url.{}",
            if near.is_empty() { String::new() } else { format!(" Installed apps with a similar name: {}. Open one of those only if it is what they meant", near.join(", ")) }))
    }
    /// True when it was open already: it may hold the user's work, so the caller should look before typing.
    pub fn open_app(&self, name: &str) -> Result<bool> {
        self.reach()?;
        // one that shows a window needs none of the titles, which every app has to be asked for
        if let Some(hwnd) = self.real.then(|| window_of(&name.to_lowercase())).flatten().or_else(|| self.find_window(name).map(|w| w.0)) {
            let was = self.front();
            if was != hwnd { *self.switched.lock() = Some((was, hwnd)) } // else open_now() was here before
            self.focus(hwnd)?;
            return Ok(true);
        }
        *self.switched.lock() = None;
        let app = self.app_to_open(name)?;
        if let Some(b) = self.mode() { b.others_aside(); b.stays(); b.opening() }
        launch(&app, self.aside().is_some())?;
        Ok(false)
    }
    /// Opens a document by its name: the window that has it, or else the file of that name they had open last. True when it was open already.
    /// With its whole path it is that file and no other: a window only tells the name.
    pub fn open_file(&self, name: &str) -> Result<bool> {
        self.reach()?;
        if crate::apart::here() { return failed("their documents can only be opened on their own desktop") }
        let whole = papers::at(name);
        let called = name.rsplit(['\\', '/']).next().unwrap_or(name);
        if whole.is_none() && let Some((hwnd, _)) = windows().into_iter().find(|w| papers::shows(&w.1, called)) {
            self.focus(hwnd)?;
            return Ok(true);
        }
        let file = if let Some(whole) = whole {
            if whole.is_file() && papers::runs(whole) { return failed(format!("{name} is a program or a script, so opening it would run it")) }
            whole.to_path_buf()
        } else {
            papers::find(name, &papers::recent(), papers::anywhere)?
        };
        if let Some(b) = self.mode() { b.others_aside(); b.stays(); b.opening() }
        start(&file.to_string_lossy(), self.aside().is_some())?;
        Ok(false)
    }
    pub fn open_url(&self, url: &str) -> Result {
        self.reach()?;
        let url = web_address(url)?;
        if let Some(b) = self.mode() {
            b.others_aside();
            // a new tab would come up in the window they are reading in, or another task works in
            let apart = b.stays() || b.on();
            b.opening();
            if apart && let Some(done) = open_apart(&url) { return done }
        }
        start(&url, self.aside().is_some())
    }
    /// Opens a page that Dive made, in the browser. Whatever else is set up to open such files, an editor for example, is passed over.
    pub fn show_file(&self, path: &str) -> Result { show(path) }
    /// (hwnd, title), front first.
    pub fn windows(&self) -> Vec<(isize, String)> {
        windows()
    }
    pub fn find_window(&self, title: &str) -> Option<(isize, String)> {
        let t = title.to_lowercase();
        let t = text::strip(&t);
        windows().into_iter().find(|(hwnd, name)| {
            let n = name.to_lowercase();
            n == t || n.ends_with(&format!("- {t}")) || n.starts_with(&format!("{t} ")) || is_app(*hwnd, t)
        })
    }
    /// Moves a window to the screen with this work area. It keeps its size where that fits, and stays maximized if it was.
    pub fn to_screen(&self, hwnd: isize, area: Area) -> Result {
        self.reach()?;
        to_screen(hwnd, area)?;
        self.focus(hwnd)
    }
    pub fn focus(&self, hwnd: isize) -> Result {
        self.reach()?;
        if let Some(b) = self.mode() {
            if b.stays_behind(hwnd) { return Ok(()) } // it is worked in where it lies
            b.others_aside();
            to_front(hwnd);
            b.bind(hwnd);
        } else {
            to_front(hwnd);
        }
        Ok(())
    }
}

/// The points between two points: with a soft start and end for carrying, evenly for drawing.
pub fn way((x, y): (f64, f64), (x2, y2): (f64, f64), drop: bool) -> Vec<(f64, f64)> {
    let far = (x2 - x).hypot(y2 - y);
    let n = if drop { py::round(far / 14.0).min(60) } else { py::round(far / 10.0) }.max(2);
    (1..=n).map(|i| {
        let k = i as f64 / n as f64;
        let k = if drop { k * k * (3.0 - 2.0 * k) } else { k };
        (x + (x2 - x) * k, y + (y2 - y) * k)
    }).collect()
}
pub fn web_address(url: &str) -> Result<String> {
    let url = if url.contains("://") { url.to_string() } else { format!("https://{url}") };
    let low = url.to_lowercase();
    if low.starts_with("https://") || low.starts_with("http://") { Ok(url) } else { failed("only web addresses can be opened") }
}

impl dive_types::Hands for Hands {
    fn begin(&self) { self.begin() }
    fn starts(&self) { if let Some(b) = self.mode() { b.starts() } }
    fn ends(&self) { if let Some(b) = self.mode() { b.ends() } }
    fn touched(&self) { if let Some(b) = self.mode() { b.touch() } }
    fn begin_in(&self, hwnd: isize) -> bool { self.mode().is_some_and(|b| b.begin_in(hwnd)) }
    fn left(&self) -> isize { self.mode().map_or(0, |b| b.left()) }
    fn together(&self, on: bool) -> bool { self.mode().is_some_and(|b| b.together(on)) }
    fn copy_all(&self) -> Result<String> { crate::canvas::copy_all(self) }
    fn select_text(&self, words: &str) -> Result { crate::canvas::select_text(self, words) }
    fn paste_picture(&self, picture: &dive_types::Picture) -> Result { crate::canvas::paste_picture(self, picture) }
    fn step_aside(&self) -> bool { self.mode().is_some_and(|b| { b.keeps_off(); b.step_aside() }) }
    fn meddled(&self, since: f64) -> Result<Option<bool>> { self.meddled(since) }
    fn aside(&self) -> isize { self.aside().map_or(0, |b| b.window()) }
    fn distant(&self, hwnd: isize) -> bool { beside::distant(hwnd) }
    fn taken(&self) -> isize { self.aside().map_or(0, |b| b.taken()) }
    fn check(&self) -> Result { self.check() }
    fn stop(&self) { self.stop() }
    fn stopped(&self) -> bool { self.stopped() }
    fn hold_until(&self, at: f64) { self.hold_until(at) }
    fn held_until(&self) -> f64 { self.held_until() }
    fn pause(&self, seconds: f64) -> Result { self.pause(seconds) }
    fn keys(&self, combo: &str) -> Result { self.keys(combo) }
    fn press(&self, combo: &str, times: u32, ms: u32) -> Result { self.press(combo, times, ms) }
    fn type_text(&self, text: &str) -> Result { self.type_text(text) }
    fn click(&self, x: f64, y: f64, button: &str, count: u32, hold: Option<&str>) -> Result { self.click(x, y, button, count, hold) }
    fn glide(&self, x: f64, y: f64) -> Result { self.glide(x, y) }
    fn move_to(&self, x: f64, y: f64) -> Result { self.move_to(x, y) }
    fn shoved(&self) -> i32 { self.shoved() }
    fn own_escape(&self) -> f64 { self.own_escape() }
    fn drag(&self, points: &[(f64, f64)], button: &str, hold: Option<&str>) -> Result { self.drag(points, button, hold) }
    fn scroll(&self, x: f64, y: f64, amount: i32) -> Result { self.scroll(x, y, amount) }
    fn find_app(&self, name: &str, strict: bool) -> Option<String> { self.find_app(name, strict) }
    fn apps_there(&self) -> (Vec<String>, Vec<String>) { if self.real { (running(), self.apps()) } else { (vec![], vec![]) } }
    fn main_browser(&self) -> Option<String> { browser().filter(|_| self.real).map(|b| crate::win::stem(&b)) }
    fn locked(&self) -> bool { self.device.locked() }
    fn window_before(&self) -> Option<String> { if self.real { before() } else { None } }
    fn open_now(&self, name: &str) -> Option<(isize, isize)> {
        // whoever types, plays or watches something keeps their window until all of the sentence is there
        if !self.real || since_theirs() < beside::AT_IT || self.device.fills() || self.device.locked() { return None }
        let (was, there) = (front(), window_of(name)?);
        if was == there { return None }
        *self.switched.lock() = Some((was, there));
        to_front(there);
        Some((was, there))
    }
    fn back_now(&self, (was, there): (isize, isize)) { if was != 0 && front() == there { to_front(was) } }
    fn switch_back(&self) -> bool {
        let Some((was, there)) = self.switched.lock().take() else { return false };
        let can = self.real && self.aside().is_none() && was != 0 && front() == there;
        if can { to_front(was) }
        can
    }
    fn near(&self, name: &str) -> Vec<String> { self.near(name) }
    fn open_app(&self, name: &str) -> Result<bool> { self.open_app(name) }
    fn open_file(&self, name: &str) -> Result<bool> { self.open_file(name) }
    fn open_url(&self, url: &str) -> Result { self.open_url(url) }
    fn show_file(&self, path: &str) -> Result { self.show_file(path) }
    fn windows(&self) -> Vec<(isize, String)> { self.windows() }
    fn find_window(&self, title: &str) -> Option<(isize, String)> { self.find_window(title) }
    fn focus(&self, hwnd: isize) -> Result { self.focus(hwnd) }
    fn to_screen(&self, hwnd: isize, area: Area) -> Result { self.to_screen(hwnd, area) }
    fn raw_key(&self, name: &str, down: bool) {
        if let Ok(Some(k)) = parse_keys(name).map(|k| k.last().copied()) { self.device.send(&[key(k, !down)]); }
    }
    /// Moves there, and presses a moment later, once the page has noticed the mouse.
    fn raw_click(&self, x: i32, y: i32) {
        self.put(x, y);
        self.nap(0.004, false);
        self.device.send(&[button("left", false), button("left", true)]);
    }
    fn raw_move(&self, x: i32, y: i32) { self.put(x, y) }
    fn cursor(&self) -> (i32, i32) { self.device.cursor() }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;

    /// A mouse and a keyboard behind the lock. It counts what comes to them.
    struct Locked(Arc<AtomicUsize>);
    impl Device for Locked {
        fn cursor(&self) -> (i32, i32) { (5, 5) }
        fn set_cursor(&self, _: i32, _: i32) { self.0.fetch_add(1, Ordering::SeqCst); }
        fn down(&self, _: i32) -> bool { false }
        fn send(&self, _: &[Input]) -> bool { self.0.fetch_add(1, Ordering::SeqCst); true }
        fn quiet(&self) -> f64 { 0.0 }
        fn locked(&self) -> bool { true }
        fn desktop(&self) -> (i32, i32, i32, i32) { (0, 0, 4000, 4000) }
    }
    #[test]
    fn behind_the_lock_no_way_leads_to_their_windows() {
        for always in [false, true] { // with the mouse, and beside them
            let came = Arc::new(AtomicUsize::new(0));
            let (h, _, _) = beside::with(always, Box::new(Locked(came.clone())));
            assert!(dive_types::Hands::locked(&*h));
            let ways: [(&str, Result); 9] = [
                ("key", h.keys("enter")), ("a key that is done without the keyboard", h.keys("win+v")), ("text", h.type_text("a")), ("click", h.click(9.0, 9.0, "left", 1, None)), ("drag", h.drag(&[(9.0, 9.0), (50.0, 50.0)], "left", None)),
                ("window", h.focus(1)), ("app", h.open_app("no app is called this").map(drop)), ("document", h.open_file("no document is called this.txt").map(drop)), ("page", h.open_url("https://dive.invalid")),
            ];
            for (way, done) in ways { assert_eq!(done, Err(Fault::Failed(LOCKED.into())), "{way}") }
            assert_eq!(came.load(Ordering::SeqCst), 0);
            if always { continue } // it has no window to work in yet
            h.keys("volumeup").unwrap();
            assert_eq!(came.load(Ordering::SeqCst), 1, "the sound can be changed all the same");
        }
    }
    #[test]
    fn their_input_counts_however_long_the_computer_runs() {
        const DAY: u32 = 86_400_000;
        for now in [DAY / 24, 10 * DAY, 39 * DAY, 49 * DAY] { // nothing is known yet
            assert_eq!(later(now, now - 7000, 0, 0), now - 7000, "after {now} ms");
        }
        let now = 39 * DAY;
        assert_eq!(later(now, now - 100, now - 90, now - 9000), now - 9000, "what Dive did is not theirs");
        assert_eq!(later(now, now - 100, now - 5000, now - 9000), now - 100, "they went on after it");
        assert_eq!(later(500, 200, 300u32.wrapping_sub(DAY), 100u32.wrapping_sub(DAY)), 200, "the clock began again");
    }
}
