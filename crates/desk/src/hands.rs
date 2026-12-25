//! Mouse, keyboard, windows and app launching. Nothing here decides anything.
use crate::beside::{self, Beside};
use crate::light;
use crate::papers;
use crate::screen::{self, Eyes, front};
use crate::text::{self, split};
use crate::win::{self, Held, h};
use dive_types::{Area, Fault, Result, difflib, failed, now, py, re};
use parking_lot::{Mutex, RwLock};
use std::sync::{Arc, LazyLock, OnceLock};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::time::Instant;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute};
use windows::Win32::Security::*;
use windows::Win32::System::Registry::*;
use windows::Win32::System::SystemInformation::GetTickCount;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::HSTRING;

pub const KEYS: [(&str, u16); 46] = [
    ("enter", 0x0D), ("return", 0x0D), ("tab", 0x09), ("esc", 0x1B), ("escape", 0x1B), ("space", 0x20), ("backspace", 0x08),
    ("delete", 0x2E), ("del", 0x2E), ("insert", 0x2D), ("home", 0x24), ("end", 0x23), ("pageup", 0x21), ("pagedown", 0x22),
    ("up", 0x26), ("down", 0x28), ("left", 0x25), ("right", 0x27), ("ctrl", 0x11), ("control", 0x11), ("shift", 0x10),
    ("alt", 0x12), ("win", 0x5B), ("windows", 0x5B), ("printscreen", 0x2C), ("menu", 0x5D),
    ("playpause", 0xB3), ("nexttrack", 0xB0), ("prevtrack", 0xB1), ("mute", 0xAD), ("volumedown", 0xAE), ("volumeup", 0xAF),
    ("plus", 0xBB), ("minus", 0xBD),
    ("f1", 0x70), ("f2", 0x71), ("f3", 0x72), ("f4", 0x73), ("f5", 0x74), ("f6", 0x75), ("f7", 0x76), ("f8", 0x77), ("f9", 0x78), ("f10", 0x79), ("f11", 0x7A), ("f12", 0x7B),
];
const EXTENDED: [u16; 12] = [0x2E, 0x2D, 0x24, 0x23, 0x21, 0x22, 0x26, 0x28, 0x25, 0x27, 0x5B, 0x5D];
/// Seconds of moving the mouse that mean they want it back.
pub const WANTS_IT: f64 = 0.25;
/// They did something in the very window it works in.
pub const MEDDLED: &str = "they clicked, typed or scrolled in this window themselves just now, so it may look different and the keyboard may be in another field. What they did there is wanted: leave it as it is, look again and go on from there";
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
        if let Some(k) = KEYS.iter().find(|k| k.0 == name) {
            out.push(k.1);
        } else if let (Some(unit), None) = (units.next(), units.next()) {
            let code = unsafe { VkKeyScanW(unit) };
            if code == -1 { return failed(format!("unknown key {name}")) }
            if (code >> 8) & 1 == 1 && !out.contains(&0x10) { out.push(0x10) }
            out.push(code as u16 & 0xFF);
        } else {
            return failed(format!("unknown key {name}"));
        }
    }
    if out.is_empty() { failed("no key given") } else { Ok(out) }
}

// --- what is sent ------------------------------------------------------------------
pub fn key(vk: u16, up: bool) -> INPUT {
    let flags = KEYBD_EVENT_FLAGS(if up { 2 } else { 0 } | if EXTENDED.contains(&vk) { 1 } else { 0 });
    let scan = unsafe { MapVirtualKeyW(vk as u32, MAPVK_VK_TO_VSC) } as u16;
    INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: VIRTUAL_KEY(vk), wScan: scan, dwFlags: flags, time: 0, dwExtraInfo: 0 } } }
}
fn letter(unit: u16, up: bool) -> INPUT {
    INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: VIRTUAL_KEY(0), wScan: unit, dwFlags: KEYBD_EVENT_FLAGS(if up { 6 } else { 4 }), time: 0, dwExtraInfo: 0 } } }
}
pub(crate) fn mouse(flags: u32, data: i32, dx: i32, dy: i32) -> INPUT {
    INPUT { r#type: INPUT_MOUSE, Anonymous: INPUT_0 { mi: MOUSEINPUT { dx, dy, mouseData: data as u32, dwFlags: MOUSE_EVENT_FLAGS(flags), time: 0, dwExtraInfo: 0 } } }
}
fn buttons(button: &str) -> (u32, u32) {
    match button { "right" => (8, 16), "middle" => (32, 64), _ => (2, 4) }
}
fn down(codes: &[u16]) -> impl Iterator<Item = INPUT> {
    codes.iter().map(|c| key(*c, false))
}
fn up(codes: &[u16]) -> impl Iterator<Item = INPUT> {
    codes.iter().rev().map(|c| key(*c, true))
}
/// A whole piece of text as key presses, in one batch for Windows.
pub fn typed(text: &str) -> Vec<INPUT> {
    let mut out = Vec::with_capacity(text.len() * 2);
    for ch in text.chars() {
        if let Some(vk) = match ch { '\n' => Some(0x0D), '\t' => Some(0x09), _ => None } {
            out.extend([key(vk, false), key(vk, true)]);
        } else {
            for unit in ch.encode_utf16(&mut [0; 2]) { out.extend([letter(*unit, false), letter(*unit, true)]) }
        }
    }
    out
}
/// The first letter of a text as the key that has it. A browser calls a letter without a key "Unidentified", and a table on a page starts to edit a cell only at a key it knows.
/// None when their keyboard makes this letter in another way, or puts letters together first.
fn as_key(ch: char, layout: HKL, caps: bool) -> Option<Vec<INPUT>> {
    if !ch.is_ascii_graphic() || caps && ch.is_ascii_alphabetic() || matches!(layout.0 as usize & 0x3FF, 0x04 | 0x11 | 0x12) { return None } // Chinese, Japanese, Korean
    let at = unsafe { VkKeyScanExW(ch as u16, layout) } as u16;
    let (vk, shift) = (at & 0xFF, at >> 8);
    let dead = unsafe { MapVirtualKeyExW(vk as u32, MAPVK_VK_TO_CHAR, Some(layout)) } & 0x8000_0000 != 0;
    if at == u16::MAX || shift > 1 || dead { return None }
    let press = [key(vk, false), key(vk, true)];
    Some(if shift == 0 { press.into() } else { [key(0x10, false)].into_iter().chain(press).chain([key(0x10, true)]).collect() })
}
/// The same for a whole text: also the first letter after each Enter and Tab, which goes into the next cell or field.
fn typed_with_keys(text: &str, first: bool, caps: bool, front: isize) -> Vec<INPUT> {
    let layout = unsafe { GetKeyboardLayout(GetWindowThreadProcessId(HWND(front as *mut _), None)) };
    let (mut out, mut starts) = (vec![], first);
    for part in text.split_inclusive(['\n', '\t']) {
        let first = part.chars().next().filter(|_| starts).and_then(|c| Some((c, as_key(c, layout, caps)?)));
        match first {
            Some((c, keys)) => { out.extend(keys); out.extend(typed(&part[c.len_utf8()..])) }
            None => out.extend(typed(part)),
        }
        starts = part.ends_with(['\n', '\t']);
    }
    out
}
/// Where an absolute mouse event points to. screen: left, top, width and height of all screens together.
pub fn absolute(x: f64, y: f64, screen: (i32, i32, i32, i32)) -> (i32, i32) {
    (((x - screen.0 as f64) * 65536.0 / screen.2 as f64) as i32 + 1, ((y - screen.1 as f64) * 65536.0 / screen.3 as f64) as i32 + 1)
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
    /// Work begins (true) that needs the screen to be on, or is over.
    fn lights(&self, _on: bool) {}
    /// Whether a drag had to be called off, because it would have ended where the real mouse is.
    fn called_off(&self) -> bool { false }
    /// Whether Windows took all of them.
    fn send(&self, items: &[INPUT]) -> bool;
    /// left, top, width and height of all screens together
    fn desktop(&self) -> (i32, i32, i32, i32);
}
/// What gets out of the way before the real mouse goes anywhere: Dive's own character, which can be carried around.
static WAY: OnceLock<Box<dyn Fn() + Send + Sync>> = OnceLock::new();
pub fn before_the_mouse(f: impl Fn() + Send + Sync + 'static) {
    let _ = WAY.set(Box::new(f));
}
fn way_free() {
    if let Some(f) = WAY.get() { f() }
}
/// When something was last pressed or moved that was not them using the PC: by Dive, or the key they hold to talk to it. And when they last did something. In milliseconds since the PC started.
static NOT_THEIRS: AtomicU32 = AtomicU32::new(0);
static THEIRS: AtomicU32 = AtomicU32::new(0);
/// What was pressed just now is not them doing something else.
pub fn not_theirs() {
    since_theirs();
    NOT_THEIRS.store(unsafe { GetTickCount() }, Ordering::SeqCst);
}
/// Seconds since they last used the mouse or the keyboard.
pub fn since_theirs() -> f64 {
    let mut last = LASTINPUTINFO { cbSize: size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
    let known = unsafe { GetLastInputInfo(&mut last) }.as_bool();
    let after = |a: u32, b: u32| a.wrapping_sub(b) as i32; // the clock starts again after 49 days
    if known && after(last.dwTime, NOT_THEIRS.load(Ordering::SeqCst)) > 30 && after(last.dwTime, THEIRS.load(Ordering::SeqCst)) > 0 { THEIRS.store(last.dwTime, Ordering::SeqCst) }
    after(unsafe { GetTickCount() }, THEIRS.load(Ordering::SeqCst)).max(0) as f64 / 1000.0
}
pub struct Real;
impl Device for Real {
    fn cursor(&self) -> (i32, i32) { win::cursor() }
    fn set_cursor(&self, x: i32, y: i32) { way_free(); unsafe { let _ = SetCursorPos(x, y); } }
    fn down(&self, vk: i32) -> bool { unsafe { GetAsyncKeyState(vk) as u16 & 0x8000 != 0 } }
    fn clicked(&self) -> bool { [1, 2, 4].map(|b| unsafe { GetAsyncKeyState(b) } != 0).contains(&true) }
    fn caps(&self) -> bool { unsafe { GetKeyState(0x14) & 1 != 0 } }
    fn send(&self, items: &[INPUT]) -> bool {
        if items.iter().any(|i| i.r#type == INPUT_MOUSE) { way_free() }
        since_theirs();
        let sent = unsafe { SendInput(items, size_of::<INPUT>() as i32) as usize == items.len() };
        NOT_THEIRS.store(unsafe { GetTickCount() }, Ordering::SeqCst); // without looking again: the last input is this one now
        sent
    }
    fn quiet(&self) -> f64 { since_theirs() }
    fn fills(&self) -> bool { screen::filled() }
    fn sounds(&self) -> bool { win::sounds() }
    fn lights(&self, on: bool) {
        static KEPT: Mutex<Vec<light::Keep>> = Mutex::new(vec![]);
        if !on { drop(KEPT.lock().pop()); return }
        KEPT.lock().push(light::Keep::on());
        light::wake();
    }
    fn desktop(&self) -> (i32, i32, i32, i32) {
        let [l, t, w, h] = [SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN].map(|n| unsafe { GetSystemMetrics(n) });
        (l, t, w.max(1), h.max(1))
    }
}

pub struct Hands {
    device: Box<dyn Device>,
    stop: AtomicBool,
    /// Wake whoever waits: the first for good once it is stopped, the second once because the pause changed.
    stopped: Held,
    changed: Held,
    /// paused while the user is talking to us
    held_until: AtomicU64,
    /// when we last pressed Escape ourselves
    own_escape: AtomicU64,
    /// where we left the cursor
    expected: Mutex<Option<(i32, i32)>>,
    /// name in small letters: what Windows calls it
    apps: Arc<RwLock<Vec<(String, String)>>>,
    /// the window these hands belong to, and the eyes for it. None: all goes to the device as it is
    beside: Option<(Arc<Beside>, Arc<Eyes>)>,
}
/// Keys such as ctrl or shift stay down meanwhile, and always come up again.
struct Holding<'a>(&'a Hands, Vec<INPUT>);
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
        self
    }
    /// With another mouse and keyboard, and these apps.
    pub fn with(device: Box<dyn Device>, apps: Vec<(String, String)>) -> Self {
        let event = |manual| Held(unsafe { CreateEventW(None, manual, false, None) }.expect("Windows has an event left"));
        Self { device, stop: AtomicBool::new(false), stopped: event(true), changed: event(false), held_until: AtomicU64::new(0), own_escape: AtomicU64::new(0), expected: Mutex::new(None), apps: Arc::new(RwLock::new(apps)), beside: None }
    }

    // --- safety -----------------------------------------------------------
    /// Sleeps to the millisecond, and no longer than until somebody says stop.
    fn nap(&self, seconds: f64, or_changed: bool) {
        thread_local!(static TIMER: Option<Held> = unsafe { CreateWaitableTimerExW(None, None, CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, TIMER_ALL_ACCESS.0) }.ok().map(Held));
        if seconds <= 0.0 { return }
        TIMER.with(|t| {
            let Some(t) = t else { return std::thread::sleep(std::time::Duration::from_secs_f64(seconds)) };
            unsafe {
                if SetWaitableTimer(t.0, &-((seconds * 1e7) as i64).max(1), 0, None, None, false).is_err() { return std::thread::sleep(std::time::Duration::from_secs_f64(seconds)) }
                let all = [self.stopped.0, t.0, self.changed.0];
                WaitForMultipleObjects(&all[..if or_changed { 3 } else { 2 }], false, INFINITE);
            }
        });
    }
    pub fn wait_while_held(&self) {
        while !self.stopped() {
            let left = self.held_until() - now();
            if left <= 0.0 { return }
            self.nap(left, true);
        }
    }
    pub fn begin(&self) {
        self.stop.store(false, Ordering::SeqCst);
        unsafe { let _ = ResetEvent(self.stopped.0); }
        *self.expected.lock() = Some(self.device.cursor());
    }
    pub fn stop(&self) {
        self.stop.store(true, Ordering::SeqCst);
        unsafe { let _ = SetEvent(self.stopped.0); }
    }
    pub fn stopped(&self) -> bool {
        self.stop.load(Ordering::SeqCst)
    }
    pub fn hold_until(&self, at: f64) {
        self.held_until.store(at.to_bits(), Ordering::SeqCst);
        unsafe { let _ = SetEvent(self.changed.0); }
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
    fn send(&self, items: &[INPUT]) -> Result {
        if self.device.send(items) { Ok(()) } else { failed("Windows blocked the input") }
    }
    /// Before each own step.
    fn step(&self) -> Result {
        self.check()?;
        let Some(b) = self.mode() else { return Ok(()) };
        let aside = b.on();
        b.steps()?;
        if aside && !b.on() { self.expect(None) } // the real mouse is wherever they left it
        Ok(())
    }
    pub fn keys(&self, combo: &str) -> Result {
        self.step()?;
        let codes = parse_keys(combo)?;
        if codes.iter().any(|c| matches!(c, 0x5B | 0x5C)) && self.aside().is_some_and(|b| b.stays()) { return failed("they are using the keyboard, so the Windows key is not yours now. Use open or focus instead") }
        if codes.contains(&0x1B) { self.escaped() }
        self.send(&down(&codes).chain(up(&codes)).collect::<Vec<_>>())
    }
    /// At most forty letters at a time, so that it stops within a word or two when they say so.
    pub fn type_text(&self, text: &str) -> Result {
        // a short text comes in a few letters at a time, as fast as they can be seen to come: a dozen times at most, one for each picture on the screen
        let n = text.chars().count();
        let (few, nap) = if n <= 160 { (n.div_ceil(12).max(2), 0.012) } else { (40, 0.004) };
        let (mut rest, mut starts, begun) = (text, true, now());
        while !rest.is_empty() {
            if self.meddled(begun)? == Some(true) { return failed(format!("{MEDDLED}. {} of {n} letters of this text were typed before that", n - rest.chars().count())) }
            self.step()?;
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
        let (dx, dy) = absolute(x, y, self.device.desktop());
        self.send(&[mouse(0x0001 | 0x4000 | 0x8000, 0, dx, dy)])?;
        self.expect(Some((x as i32, y as i32)));
        Ok(())
    }
    fn holding(&self, combo: Option<&str>) -> Result<Holding<'_>> {
        let codes = held_keys(combo)?;
        let release = Holding(self, up(&codes).collect()); // made first, so that the keys come up even when Windows took only some of them
        if !codes.is_empty() { self.send(&down(&codes).collect::<Vec<_>>())? }
        Ok(release)
    }
    /// The keys, the presses and the keys coming up again go to Windows as one batch, so nothing can get in between.
    pub fn click(&self, x: f64, y: f64, button: &str, count: u32, hold: Option<&str>) -> Result {
        self.move_to(x, y)?;
        if let Some((b, eyes)) = self.beside.as_ref().filter(|b| b.0.on()) && button == "left" && b.posted.part(x as i32, y as i32).is_some_and(beside::needs_asking) { return eyes.press(x as i32, y as i32) }
        self.nap(0.004, false); // lets hover state register before the press
        let codes = held_keys(hold)?;
        let (press, release) = buttons(button);
        let mut items: Vec<INPUT> = down(&codes).collect();
        for _ in 0..count.clamp(1, 3) { items.extend([mouse(press, 0, 0, 0), mouse(release, 0, 0, 0)]) }
        items.extend(up(&codes));
        let sent = self.send(&items);
        if sent.is_err() && !codes.is_empty() { self.device.send(&up(&codes).collect::<Vec<_>>()); }
        sent
    }
    /// A key several times, or held down for a while.
    pub fn press(&self, combo: &str, times: u32, ms: u32) -> Result {
        for _ in 0..times.clamp(1, 200) {
            if ms > 0 {
                self.check()?;
                let _held = self.holding(Some(combo))?;
                self.pause(ms.min(10000) as f64 / 1000.0)?;
            } else {
                self.keys(combo)?;
            }
            if times > 1 { self.nap(0.012, false) }
        }
        Ok(())
    }
    /// Two points: pick up, carry, drop. More points: one stroke through all of them, for drawing.
    pub fn drag(&self, points: &[(f64, f64)], button: &str, hold: Option<&str>) -> Result {
        let Some(b) = self.mode() else { return self.dragged(points, button, hold) };
        let aside = b.on();
        b.carries.store(points.len() == 2, Ordering::SeqCst);
        let mut done = self.dragged(points, button, hold);
        b.carries.store(false, Ordering::SeqCst);
        if done.is_ok() && b.on() != aside { done = self.dragged(points, button, hold) } // they took the mouse in the middle of it: once more, without
        done
    }
    fn dragged(&self, points: &[(f64, f64)], button: &str, hold: Option<&str>) -> Result {
        let (Some(&(x, y)), (press, release)) = (points.first(), buttons(button)) else { return failed("a drag needs two points") };
        let drop = points.len() == 2;
        self.move_to(x, y)?;
        self.pause(0.05)?;
        let _held = self.holding(hold)?;
        let _button = Holding(self, vec![mouse(release, 0, 0, 0)]); // comes up before the keys do, whatever happens
        self.send(&[mouse(press, 0, 0, 0)])?;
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
        if self.device.called_off() { return failed("this program leaves dragging to Windows, and that only works with the real mouse, which they are using now. Nothing was moved. Try a menu, or cut and paste, or say what is left to do") }
        Ok(())
    }
    pub fn scroll(&self, x: f64, y: f64, amount: i32) -> Result {
        self.move_to(x, y)?;
        self.send(&[mouse(0x0800, amount.clamp(-30, 30) * 120, 0, 0)])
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
    /// What Windows calls the app, or in words why there is none to open.
    pub fn app_to_open(&self, name: &str) -> Result<String> {
        let found = self.find_app(name, false);
        if let Some(id) = self.apps.read().iter().find(|a| Some(&a.0) == found.as_ref()).map(|a| a.1.clone()) { return Ok(id) }
        let near = self.near(name);
        failed(format!("no installed app called {name}. If a website by that name exists, open it with url.{}",
            if near.is_empty() { String::new() } else { format!(" Installed apps with a similar name: {}. Open one of those only if it is what they meant", near.join(", ")) }))
    }
    /// True when it was open already: it may hold the user's work, so the caller should look before typing.
    pub fn open_app(&self, name: &str) -> Result<bool> {
        self.check()?;
        if let Some((hwnd, _)) = self.find_window(name) {
            self.focus(hwnd)?;
            return Ok(true);
        }
        let app = format!("shell:AppsFolder\\{}", self.app_to_open(name)?);
        if let Some(b) = self.mode() { b.others_aside(); b.stays(); b.opening() }
        start(&app)?;
        Ok(false)
    }
    /// Opens a document by its name: the window that has it, or else the file of that name they had open last. True when it was open already.
    /// With its whole path it is that file and no other: a window only tells the name.
    pub fn open_file(&self, name: &str) -> Result<bool> {
        self.check()?;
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
        start(&file.to_string_lossy())?;
        Ok(false)
    }
    pub fn open_url(&self, url: &str) -> Result {
        self.check()?;
        let url = web_address(url)?;
        if let Some(b) = self.mode() {
            b.others_aside();
            // a new tab would come up in the window they are reading in, or another task works in
            let apart = b.stays() || b.on();
            b.opening();
            if apart && let Some(exe) = browser().filter(|b| takes_windows(b)) { return run(&exe, &["--new-window", &url]) }
        }
        start(&url)
    }
    /// Opens a page that Dive made, in the browser. Whatever else is set up to open such files, an editor for example, is passed over.
    pub fn show_file(&self, path: &str) -> Result {
        match browser() {
            Some(exe) => {
                let full = std::path::absolute(path).map(|p| p.to_string_lossy().into_owned()).unwrap_or(path.into());
                run(&exe, &[&format!("file:///{}", text::quote(&full.replace('\\', "/")))])
            }
            None => start(path),
        }
    }
    /// (hwnd, title), front first.
    pub fn windows(&self) -> Vec<(isize, String)> {
        windows()
    }
    pub fn find_window(&self, title: &str) -> Option<(isize, String)> {
        let t = title.to_lowercase();
        let t = text::strip(&t);
        windows().into_iter().find(|(hwnd, name)| {
            let n = name.to_lowercase();
            n == t || n.ends_with(&format!("- {t}")) || n.starts_with(&format!("{t} ")) || process_name(*hwnd) == t
        })
    }
    /// Moves a window to the screen with this work area. It keeps its size where that fits, and stays maximized if it was.
    pub fn to_screen(&self, hwnd: isize, area: Area) -> Result {
        self.check()?;
        let gone = |e: windows::core::Error| Fault::Failed(e.message());
        unsafe {
            let mut place = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
            GetWindowPlacement(h(hwnd), &mut place).map_err(gone)?;
            let full = place.showCmd == SW_SHOWMAXIMIZED.0 as u32;
            if full || IsIconic(h(hwnd)).as_bool() { let _ = ShowWindow(h(hwnd), SW_RESTORE); }
            let mut r = RECT::default();
            GetWindowRect(h(hwnd), &mut r).map_err(gone)?;
            let (wide, tall) = ((r.right - r.left).min(area.2 - area.0), (r.bottom - r.top).min(area.3 - area.1));
            for _ in 0..2 { // the second time corrects apps that resize themselves when the scaling changes
                SetWindowPos(h(hwnd), None, area.0 + (area.2 - area.0 - wide).div_euclid(2), area.1 + (area.3 - area.1 - tall).div_euclid(2), wide, tall, SWP_NOZORDER | SWP_NOACTIVATE).map_err(gone)?;
            }
            if full { let _ = ShowWindow(h(hwnd), SW_MAXIMIZE); }
        }
        self.focus(hwnd)
    }
    pub fn focus(&self, hwnd: isize) -> Result {
        self.check()?;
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
pub(crate) fn to_front(hwnd: isize) {
    if crate::apart::here() { return crate::apart::activate(hwnd) }
    unsafe {
        if IsIconic(h(hwnd)).as_bool() { let _ = ShowWindow(h(hwnd), SW_RESTORE); }
        // Windows only lets the foreground thread hand focus over, so join it briefly.
        let (mine, other) = (GetCurrentThreadId(), GetWindowThreadProcessId(h(screen::front()), None));
        let _ = AttachThreadInput(mine, other, true);
        let _ = BringWindowToTop(h(hwnd));
        let _ = SetForegroundWindow(h(hwnd));
        let _ = AttachThreadInput(mine, other, false);
    }
}
/// Starts a program without a window of its own for its output.
fn run(exe: &str, args: &[&str]) -> Result {
    use std::os::windows::process::CommandExt;
    std::process::Command::new(exe).args(args).creation_flags(0x08000000).spawn().map(drop).map_err(|e| Fault::Failed(e.to_string()))
}
/// Whether this browser can be told to open a page in a window of its own.
fn takes_windows(exe: &str) -> bool {
    ["chrome", "msedge", "brave", "vivaldi", "opera", "thorium", "chromium", "firefox", "librewolf", "waterfox", "zen"].iter().any(|b| win::stem(exe).contains(b))
}

fn held_keys(combo: Option<&str>) -> Result<Vec<u16>> {
    match combo { Some(c) if !c.is_empty() => parse_keys(c), _ => Ok(vec![]) }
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
fn start(what: &str) -> Result {
    win::start(what).map_err(|e| Fault::Failed(e.message()))
}
pub fn web_address(url: &str) -> Result<String> {
    let url = if url.contains("://") { url.to_string() } else { format!("https://{url}") };
    let low = url.to_lowercase();
    if low.starts_with("https://") || low.starts_with("http://") { Ok(url) } else { failed("only web addresses can be opened") }
}
/// Windows somebody would call one: with a title, on this desktop, not a tool window like our own.
pub fn windows() -> Vec<(isize, String)> {
    win::all().into_iter().filter_map(|hwnd| unsafe {
        if !IsWindowVisible(h(hwnd)).as_bool() || GetWindow(h(hwnd), GW_OWNER).is_ok_and(|o| !o.is_invalid()) { return None }
        if GetWindowLongW(h(hwnd), GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW.0 != 0 { return None }
        let title = win::title(hwnd);
        if title.is_empty() { return None }
        let mut cloaked = 0u32;
        let _ = DwmGetWindowAttribute(h(hwnd), DWMWA_CLOAKED, &mut cloaked as *mut u32 as _, 4);
        (cloaked == 0 && win::class(hwnd) != "Progman").then_some((hwnd, title))
    }).collect()
}
/// Every app in the start menu: its name in small letters, what Windows calls it, and the item itself. Asked from the shell: that takes milliseconds, where PowerShell took a second.
fn each_app(take: &mut dyn FnMut(String, String, IShellItem)) -> windows::core::Result<()> {
    use windows::Win32::System::Com::*;
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE);
        let folder: IShellItem = SHGetKnownFolderItem(&FOLDERID_AppsFolder, KF_FLAG_DEFAULT, None)?;
        let all: IEnumShellItems = folder.BindToHandler(None, &BHID_EnumItems)?;
        let read = |i: &IShellItem, how| -> Option<String> {
            let p = i.GetDisplayName(how).ok()?;
            let s = p.to_string().ok();
            CoTaskMemFree(Some(p.0 as _));
            s
        };
        loop {
            let (mut some, mut n) = ([const { None }; 32], 0);
            let _ = all.Next(&mut some, Some(&mut n));
            if n == 0 { return Ok(()) }
            for i in some.into_iter().flatten() {
                let (Some(name), Some(id)) = (read(&i, SIGDN_NORMALDISPLAY), read(&i, SIGDN_PARENTRELATIVEPARSING)) else { continue };
                let name = name.to_lowercase();
                if !name.is_empty() { take(name, id, i) }
            }
        }
    }
}
/// Every app in the start menu as (name in small letters, what Windows calls it).
pub fn installed() -> windows::core::Result<Vec<(String, String)>> {
    let mut out: Vec<(String, String)> = vec![];
    each_app(&mut |name, id, _| match out.iter_mut().find(|a| a.0 == name) { Some(a) => a.1 = id, None => out.push((name, id)) })?;
    Ok(out)
}
/// The program file behind each app, with what it is started with. Apps from the store have none: only Windows itself can start those.
pub fn programs() -> windows::core::Result<Vec<(String, String, String)>> {
    use windows::Win32::Storage::EnhancedStorage::{PKEY_Link_Arguments, PKEY_Link_TargetParsingPath};
    let mut out = vec![];
    each_app(&mut |_, id, item| unsafe {
        let Ok(item) = windows::core::Interface::cast::<IShellItem2>(&item) else { return };
        let read = |key| -> Option<String> {
            let p = item.GetString(key).ok()?;
            let s = p.to_string().ok();
            windows::Win32::System::Com::CoTaskMemFree(Some(p.0 as _));
            s
        };
        if let Some(exe) = read(&PKEY_Link_TargetParsingPath).filter(|e| e.to_lowercase().ends_with(".exe")) { out.push((id, exe, read(&PKEY_Link_Arguments).unwrap_or_default())) }
    })?;
    Ok(out)
}
/// The program that opens files of this kind, ".ods" for example.
pub fn opens(ext: &str) -> Option<String> {
    let (ext, mut n) = (HSTRING::from(ext), 1024u32);
    let mut buf = vec![0u16; n as usize];
    unsafe { AssocQueryStringW(ASSOCF_NONE, ASSOCSTR_EXECUTABLE, &ext, windows::core::w!("open"), Some(windows::core::PWSTR(buf.as_mut_ptr())), &mut n) }.ok().ok()?;
    Some(String::from_utf16_lossy(&buf[..(n as usize).saturating_sub(1)])).filter(|p| std::path::Path::new(p).is_file())
}
fn registry(root: HKEY, path: &str, value: &str) -> Option<String> {
    let (path, value, mut n) = (HSTRING::from(path), HSTRING::from(value), 0u32);
    unsafe {
        RegGetValueW(root, &path, &value, RRF_RT_REG_SZ, None, None, Some(&mut n)).ok().ok()?;
        let mut buf = vec![0u16; n as usize / 2 + 1];
        n = buf.len() as u32 * 2;
        RegGetValueW(root, &path, &value, RRF_RT_REG_SZ, None, Some(buf.as_mut_ptr() as _), Some(&mut n)).ok().ok()?;
        let end = buf.iter().position(|c| *c == 0).unwrap_or(buf.len());
        Some(String::from_utf16_lossy(&buf[..end]))
    }
}
/// The program that opens web addresses, or None.
pub fn browser() -> Option<String> {
    let kind = registry(HKEY_CURRENT_USER, r"Software\Microsoft\Windows\Shell\Associations\UrlAssociations\https\UserChoice", "ProgId")?;
    let line = registry(HKEY_CLASSES_ROOT, &format!(r"{kind}\shell\open\command"), "")?;
    let exe = match line.strip_prefix('"') { Some(rest) => rest.split('"').next()?, None => line.split(' ').next()? };
    std::path::Path::new(exe).exists().then(|| exe.to_string())
}
/// "discord" for discord.exe. Empty when Windows will not say.
pub fn process_name(hwnd: isize) -> String {
    match win::pid(hwnd) { 0 => String::new(), p => win::program(p) }
}
/// True when the window runs as administrator and we do not, so input would be dropped.
pub fn is_elevated(hwnd: isize) -> bool {
    static ADMIN: std::sync::LazyLock<bool> = std::sync::LazyLock::new(|| unsafe { IsUserAnAdmin() }.as_bool());
    if *ADMIN { return false }
    let asked = || -> windows::core::Result<bool> {
        unsafe {
            let p = Held(OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, win::pid(hwnd))?);
            let mut token = HANDLE::default();
            OpenProcessToken(p.0, TOKEN_QUERY, &mut token)?;
            let token = Held(token);
            let (mut e, mut n) = (TOKEN_ELEVATION::default(), 0);
            GetTokenInformation(token.0, TokenElevation, Some(&mut e as *mut _ as _), size_of::<TOKEN_ELEVATION>() as u32, &mut n)?;
            Ok(e.TokenIsElevated != 0)
        }
    };
    asked().unwrap_or_else(|e| e.code() == E_ACCESSDENIED)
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
        self.device.send(&[mouse(2, 0, 0, 0), mouse(4, 0, 0, 0)]);
    }
    fn raw_move(&self, x: i32, y: i32) { self.put(x, y) }
    fn cursor(&self) -> (i32, i32) { self.device.cursor() }
}
