//! The mouse, the keyboard, windows and apps of macOS.
use crate::hands::{Device, for_sound, mine, since_theirs, typed, way_free};
use crate::light;
use crate::os::ax::{self, Fail};
use crate::os::keys::{self, Act, In, Layout, Meaning, SHIFT, WIN};
use crate::os::{beside, controls};
use crate::screen;
use crate::win;
use block2::RcBlock;
use dive_mac::{keys as codes, screens, windows as all_windows};
use dive_types::{Area, Fault, Result, failed};
use objc2::rc::Retained;
use objc2_app_kit::{NSApplicationActivationPolicy, NSRunningApplication, NSWorkspace, NSWorkspaceOpenConfiguration};
use objc2_core_foundation::{CFRetained, CGPoint};
use objc2_core_graphics::*;
use objc2_foundation::{NSArray, NSError, NSFileManager, NSString, NSURL};
use parking_lot::{Condvar, Mutex};
use std::path::{Path, PathBuf};
use std::sync::mpsc::channel;
use std::time::{Duration, Instant};

/// Why a key that is for the whole Mac is not pressed while they use the keyboard.
pub const NOT_YOURS: &str = "they are using the keyboard, so keys for the whole Mac are not yours now. Use open or focus instead";
pub const BLOCKED: &str = "macOS does not let Dive use the mouse and the keyboard yet. The user allows it in System Settings, Privacy & Security, Accessibility";

/// What is pressed, moved or typed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Input {
    Key { number: u16, up: bool },
    /// a letter, whatever key it is on
    Letter { ch: char, up: bool },
    /// 0 is the left one, 1 the right one, 2 the one in the middle
    Button { button: u8, up: bool },
    Move { x: f64, y: f64 },
    /// notches of the wheel, up from 0
    Wheel { by: i32 },
    /// the same to the right
    Across { by: i32 },
}

/// Names of keys that only this system has.
pub fn named(name: &str) -> Option<u16> { keys::named(name) }
/// The key that has this letter, and whether Shift belongs to it.
pub fn scan(unit: u16) -> Option<(u16, bool)> { keys::scan(char::from_u32(unit.into())?) }
/// What to press for what was asked for. Models and rules write keys the way Windows has them. What no key does is left as it is, see `instead`.
pub fn meant(codes: Vec<u16>, front: isize) -> Vec<u16> {
    match meaning(&codes, front) { Meaning::Keys(k) => k, Meaning::Act(_) => codes }
}
fn meaning(codes: &[u16], front: isize) -> Meaning {
    let app = std::sync::LazyLock::new(|| process_name(front));
    keys::meaning(codes, &|place| match place {
        In::Any => true,
        In::Browser => is_browser(&app),
        In::Finder => *app == "finder" && !in_a_field(front), // there delete takes away a letter
        In::Terminal => ["terminal", "iterm", "iterm2", "ghostty", "kitty", "warp", "alacritty", "wezterm", "hyper"].contains(&app.as_str()),
        In::Slides => *app == "microsoft powerpoint",
        In::Field => in_a_field(front),
    })
}
fn in_a_field(front: isize) -> bool {
    let pid = win::pid(front) as i32;
    pid != 0 && ax::Part::app(pid).waits(0.3).part("AXFocusedUIElement").is_some_and(|e| matches!(e.role().as_str(), "AXTextField" | "AXTextArea" | "AXComboBox" | "AXSearchField"))
}
fn is_browser(app: &str) -> bool { ["safari", "chrome", "chromium", "edge", "firefox", "brave", "vivaldi", "opera", "arc", "zen", "thorium", "helium", "orion", "librewolf", "waterfox", "ego lite", "dia"].iter().any(|b| app.split([' ', '.']).any(|w| w == *b) || app == *b) }
/// The same for keys that are held during a click or a drag.
pub fn held(codes: Vec<u16>, drags: bool) -> Vec<u16> { keys::held(&codes, drags) }
/// Whether these keys are for the whole Mac and not for a window.
pub fn whole_pc(codes: &[u16]) -> bool { match keys::meaning(codes, &|p| p == In::Any) { Meaning::Act(a) => a.is_whole(), _ => keys::is_whole(codes) } }
/// Does what a combo of Windows does and no key of a Mac. None: there is a key for it.
pub fn instead(codes: &[u16], front: isize) -> Option<Result> {
    let Meaning::Act(act) = meaning(codes, front) else { return None };
    Some(done(act, front))
}
fn done(act: Act, front: isize) -> Result {
    let press = |keys: &str| { let codes = crate::hands::parse_keys(keys)?; let all: Vec<Input> = codes.iter().map(|c| key(*c, false)).chain(codes.iter().rev().map(|c| key(*c, true))).collect(); if Real.send(&all) { Ok(()) } else { failed(BLOCKED) } };
    let open = |app: &str| launch(app, false);
    // the app itself shows all windows, and with a number the desktop. A key for that can be switched off in the settings
    let expose = |with: &[&str]| std::process::Command::new("/System/Applications/Mission Control.app/Contents/MacOS/Mission Control").args(with).spawn().map(drop).map_err(|e| Fault::Failed(e.to_string()));
    match act {
        Act::Spotlight => press("cmd+space"),
        Act::Everything => expose(&[]),
        Act::Desktop => expose(&["1"]),
        Act::Files => start(&std::env::var("HOME").unwrap_or("/".into()), false),
        Act::Settings => open("/System/Applications/System Settings.app"),
        Act::Programs => open("/System/Applications/Utilities/Activity Monitor.app"),
        Act::News => controls::press_extra("com.apple.menuextra.clock").or_else(|_| press("fn+n")),
        Act::Switches => controls::press_extra("com.apple.menuextra.controlcenter").or_else(|_| press("fn+c")),
        Act::Copied => failed("a Mac keeps only what was copied last, so there is no list of it"),
        Act::Minimise | Act::Fill | Act::Left | Act::Right | Act::Next | Act::Before | Act::Full => frame(front, act),
    }
}
/// Puts a window somewhere else, or out of the way.
pub(crate) fn frame(hwnd: isize, act: Act) -> Result {
    let Some(w) = ax::window(beside::root(hwnd)) else { return failed("no window is in front, or it does not say where it is") };
    let no = |e: Fail| Fault::Failed(e.message());
    let full = w.yes("AXFullScreen");
    if act == Act::Full { return w.switch("AXFullScreen", !full).map_err(no) }
    if full { // from a space of its own it comes back first
        w.switch("AXFullScreen", false).map_err(no)?;
        let begun = Instant::now();
        while w.yes("AXFullScreen") && begun.elapsed() < Duration::from_secs(2) { std::thread::sleep(Duration::from_millis(50)) }
        std::thread::sleep(Duration::from_millis(300));
    }
    if act == Act::Minimise { return w.switch("AXMinimized", true).map_err(no) }
    let Some(on) = crate::os::screen::monitor(hwnd) else { return failed("this window is on no screen") };
    let a = crate::os::screen::work_area(on);
    let middle = a.0 + (a.2 - a.0) / 2;
    match act {
        Act::Fill => put(&w, a),
        Act::Left => put(&w, (a.0, a.1, middle, a.3)),
        Act::Right => put(&w, (middle, a.1, a.2, a.3)),
        _ => {
            let mut all: Vec<Area> = crate::os::screen::areas();
            all.sort_unstable();
            if all.len() < 2 { return failed("there is only one screen") }
            let i = all.iter().position(|s| *s == on).unwrap_or(0);
            to_screen(hwnd, crate::os::screen::work_area(all[(i + if act == Act::Next { 1 } else { all.len() - 1 }) % all.len()]))
        }
    }
}
/// Where a window was before it was made to fill the screen.
static WAS: Mutex<Vec<(isize, Area)>> = Mutex::new(vec![]);
/// What the buttons in the corner of a window do.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Corner { Minimise, Fill, Back, Close }
pub fn corner(hwnd: isize, what: Corner) -> Result {
    let hwnd = beside::root(hwnd);
    let Some(w) = ax::window(hwnd) else { return failed("this window is not there any more") };
    let press = |button: &str| match w.part(button).and_then(|b| crate::os::screen::press(&b)) { Some(r) => r.map_err(|e| Fault::Failed(e.message())), None => failed("this window has no button for that") };
    match what {
        Corner::Minimise => frame(hwnd, Act::Minimise),
        Corner::Close => press("AXCloseButton"),
        Corner::Fill => {
            if let Some(a) = w.area() { let mut was = WAS.lock(); was.retain(|x| x.0 != hwnd); was.push((hwnd, a)); let many = was.len(); if many > 50 { was.remove(0); } }
            frame(hwnd, Act::Fill)
        }
        Corner::Back => {
            if w.yes("AXMinimized") { return w.switch("AXMinimized", false).map_err(|e| Fault::Failed(e.message())) }
            if w.yes("AXFullScreen") { return frame(hwnd, Act::Full) }
            let mut was = WAS.lock();
            match was.iter().position(|x| x.0 == hwnd) { Some(i) => put(&w, was.remove(i).1), None => { drop(was); press("AXZoomButton") } }
        }
    }
}
/// Twice, because an app fits a new size to the screen that the window was on before. It may keep to steps or a size of its own.
fn put(w: &ax::Part, to: Area) -> Result {
    let (Some(at), Some(size)) = (ax::a_point(to.0.into(), to.1.into()), ax::a_size((to.2 - to.0).into(), (to.3 - to.1).into())) else { return failed("there is no such place") };
    let mut done = Ok(());
    for _ in 0..2 { done = w.set("AXSize", &size).and(w.set("AXPosition", &at)); }
    done.map_err(|e| Fault::Failed(e.message()))
}

// --- what is sent ------------------------------------------------------------------
pub fn key(number: u16, up: bool) -> Input { Input::Key { number, up } }
/// A letter that no key has to stand for.
pub fn letters(ch: char, out: &mut Vec<Input>) { out.extend([Input::Letter { ch, up: false }, Input::Letter { ch, up: true }]) }
/// A button of the mouse goes down, or comes up.
pub fn button(name: &str, up: bool) -> Input { Input::Button { button: match name { "right" => 1, "middle" => 2, _ => 0 }, up } }
/// The mouse moves there, as a real one does.
pub fn moved(x: f64, y: f64, _desktop: (i32, i32, i32, i32)) -> Input { Input::Move { x, y } }
pub fn wheel(notches: i32) -> Input { Input::Wheel { by: notches } }
/// Every letter goes out as the key that has it, where the keyboard has one, so there is nothing else to do for the first one.
pub fn typed_with_keys(text: &str, _first: bool, _caps: bool, _front: isize) -> Vec<Input> { typed(text) }
/// One letter as the keys that make it on their keyboard, with Shift as a key of its own, for a window that asks which key it was. None: no key makes it.
/// Whether caps lock is on does not matter: what is sent says of itself that it is not.
pub fn strokes(ch: char, _caps: bool, _front: isize) -> Option<Vec<Input>> {
    if matches!(ch, '\n' | '\t') { return Some(typed(&ch.to_string())) }
    let layout = keys::layout();
    let shift = layout.types(ch)?.1;
    let mut out = if shift { vec![key(SHIFT, false)] } else { vec![] };
    letters(ch, &mut out);
    if shift { out.push(key(SHIFT, true)) }
    if layout.waits(ch) { letters(' ', &mut out) } // the space gives it free, or it would join the next letter
    Some(out)
}

/// How far one notch of the wheel goes, in points. As far as in the browsers of Windows.
const NOTCH: i32 = 100;
/// Makes events of what is to be done, and knows what is down meanwhile: macOS wants to hear that with each one.
pub(crate) struct Wire {
    source: Option<CFRetained<CGEventSource>>,
    layout: Layout,
    down: Vec<u16>,
    buttons: Vec<u8>,
    pub at: (f64, f64),
    /// for telling a double click: when, where, which button, how many
    last: Option<(Instant, (f64, f64), u8, i64)>,
}
// SAFETY: whoever has it is behind a lock.
unsafe impl Send for Wire {}
impl Wire {
    pub const fn new() -> Self { Self { source: None, layout: Layout::none(), down: vec![], buttons: vec![], at: (0.0, 0.0), last: None } }
    /// Before a few of them: the keyboard may be another one by now.
    pub fn begin(&mut self) {
        self.layout = keys::layout();
        if self.source.is_none() {
            self.source = CGEventSource::new(CGEventSourceStateID::Private);
            CGEventSource::set_user_data(self.source.as_deref(), codes::OURS);
            CGEventSource::set_local_events_suppression_interval(self.source.as_deref(), 0.0); // otherwise their own mouse would stand still for a moment after each of these
        }
    }
    pub fn holds(&self) -> bool { !self.down.is_empty() || !self.buttons.is_empty() }
    pub fn holds_button(&self) -> bool { !self.buttons.is_empty() }
    pub fn let_go(&mut self) { self.down.clear(); self.buttons.clear() }
    /// Whether keys such as cmd are down.
    fn flags(&self) -> CGEventFlags { CGEventFlags(self.down.iter().filter_map(|k| codes::flags(*k)).fold(0, |a, f| a | f.0)) }
    fn has(&self, flag: CGEventFlags) -> bool { self.flags().0 & flag.0 != 0 }

    pub fn event(&mut self, i: &Input) -> Option<CFRetained<CGEvent>> {
        let point = CGPoint { x: self.at.0, y: self.at.1 };
        let e = match *i {
            Input::Key { number, up } if (0xAD..=0xB7).contains(&number) => return media(number, up),
            Input::Key { number, up } => {
                let number = if number == WIN { keys::COMMAND } else { number };
                let holds = codes::flags(number).is_some();
                if holds { self.down.retain(|k| *k != number); if !up { self.down.push(number) } }
                let (code, shift) = self.layout.place(number, self.has(CGEventFlags::MaskShift), self.has(CGEventFlags(CGEventFlags::MaskCommand.0 | CGEventFlags::MaskControl.0)))?;
                let e = CGEvent::new_keyboard_event(self.source.as_deref(), code, !up)?;
                // arrows and the keys above the numbers say of themselves that they are such keys. What the user holds down now is none of ours
                let own = CGEvent::flags(Some(&e)).0 & (CGEventFlags::MaskSecondaryFn.0 | CGEventFlags::MaskNumericPad.0);
                let own = if holds || !matches!(number, 0x21..=0x28 | 0x2D | 0x2E | 0x60..=0x83) { 0 } else { own };
                CGEvent::set_flags(Some(&e), CGEventFlags(self.flags().0 | own | if shift { codes::flags(SHIFT).map_or(0, |f| f.0) } else { 0 }));
                e
            }
            Input::Letter { ch, up } => {
                // the key belongs to it where there is one, because a page asks which key it was
                let at = self.layout.types(ch);
                let e = CGEvent::new_keyboard_event(self.source.as_deref(), at.map_or(0, |a| a.0), !up)?;
                CGEvent::set_flags(Some(&e), if at.is_some_and(|a| a.1) { codes::flags(SHIFT)? } else { CGEventFlags(0) });
                let mut units = [0; 2];
                let units = ch.encode_utf16(&mut units);
                // SAFETY: as many as are said are there.
                unsafe { CGEvent::keyboard_set_unicode_string(Some(&e), units.len() as _, units.as_ptr()) };
                e
            }
            Input::Move { x, y } => {
                let kind = match self.buttons.last() { None => CGEventType::MouseMoved, Some(0) => CGEventType::LeftMouseDragged, Some(1) => CGEventType::RightMouseDragged, _ => CGEventType::OtherMouseDragged };
                let e = CGEvent::new_mouse_event(self.source.as_deref(), kind, CGPoint { x, y }, CGMouseButton(self.buttons.last().map_or(0, |b| u32::from(*b))))?;
                // a game only looks at how far it went
                for (f, by) in [(CGEventField::MouseEventDeltaX, x - self.at.0), (CGEventField::MouseEventDeltaY, y - self.at.1)] { CGEvent::set_integer_value_field(Some(&e), f, by.round() as i64) }
                self.at = (x, y);
                CGEvent::set_flags(Some(&e), self.flags());
                e
            }
            Input::Button { button, up } => {
                let kind = match (button, up) { (0, false) => CGEventType::LeftMouseDown, (0, true) => CGEventType::LeftMouseUp, (1, false) => CGEventType::RightMouseDown, (1, true) => CGEventType::RightMouseUp, (_, false) => CGEventType::OtherMouseDown, _ => CGEventType::OtherMouseUp };
                self.buttons.retain(|b| *b != button);
                if !up {
                    self.buttons.push(button);
                    let count = match self.last { Some((t, at, b, n)) if b == button && n < 3 && t.elapsed() < Duration::from_millis(400) && (at.0 - self.at.0).abs() < 5.0 && (at.1 - self.at.1).abs() < 5.0 => n + 1, _ => 1 };
                    self.last = Some((Instant::now(), self.at, button, count));
                }
                let e = CGEvent::new_mouse_event(self.source.as_deref(), kind, point, CGMouseButton(button.into()))?;
                CGEvent::set_integer_value_field(Some(&e), CGEventField::MouseEventClickState, self.last.map_or(1, |l| l.3));
                CGEvent::set_flags(Some(&e), self.flags());
                e
            }
            Input::Wheel { by } | Input::Across { by } => {
                let across = matches!(i, Input::Across { .. });
                let by = by * NOTCH;
                let e = CGEvent::new_scroll_wheel_event2(self.source.as_deref(), CGScrollEventUnit::Pixel, 2, if across { 0 } else { by }, if across { -by } else { 0 }, 0)?;
                CGEvent::set_location(Some(&e), point);
                CGEvent::set_flags(Some(&e), self.flags());
                e
            }
        };
        Some(e)
    }
}
/// Whether macOS asks for the password now. What is posted then goes to its window.
fn locked() -> bool {
    use objc2_core_foundation::{CFBoolean, CFDictionary, CFString, CFType};
    #[link(name = "ApplicationServices", kind = "framework")]
    unsafe extern "C" { fn CGSessionCopyCurrentDictionary() -> *mut CFDictionary; }
    // SAFETY: made for the caller, or null where nobody is signed in at a screen.
    let Some(d) = std::ptr::NonNull::new(unsafe { CGSessionCopyCurrentDictionary() }) else { return true };
    // SAFETY: its keys are strings.
    let d = unsafe { CFRetained::cast_unchecked::<CFDictionary<CFString, CFType>>(CFRetained::from_raw(d)) };
    // it is only there while it is locked. A no would count as one all the same
    d.get(&CFString::from_static_str("CGSSessionScreenIsLocked")).is_some_and(|v| v.downcast_ref::<CFBoolean>().is_none_or(CFBoolean::as_bool))
}
/// The keys for the volume and for music are no keys for macOS but messages of its own.
fn media(number: u16, up: bool) -> Option<CFRetained<CGEvent>> {
    use objc2_app_kit::{NSEvent, NSEventModifierFlags, NSEventType};
    let which = match number { 0xAF => 0, 0xAE => 1, 0xAD => 7, 0xB3 => 16, 0xB0 => 17, 0xB1 => 18, _ => return None };
    let state = if up { 0xB } else { 0xA };
    let e = NSEvent::otherEventWithType_location_modifierFlags_timestamp_windowNumber_context_subtype_data1_data2(NSEventType::SystemDefined, CGPoint { x: 0.0, y: 0.0 }, NSEventModifierFlags(state << 8), 0.0, 0, None, 8, (which << 16) | (state as isize) << 8, -1)?;
    let e = e.CGEvent()?;
    CGEvent::set_integer_value_field(Some(&e), CGEventField::EventSourceUserData, codes::OURS);
    // SAFETY: the same object, counted by the other of the two ways.
    Some(unsafe { CFRetained::retain(std::ptr::NonNull::from(&*e)) })
}

/// Milliseconds since the Mac started, without the time it slept, and when anything last came from a mouse or a keyboard.
pub fn ticks() -> u32 {
    unsafe extern "C" { fn clock_gettime_nsec_np(which: libc::clockid_t) -> u64; }
    (unsafe { clock_gettime_nsec_np(libc::CLOCK_UPTIME_RAW) } / 1_000_000) as u32
}
pub fn last_input() -> Option<u32> {
    // of any kind. What is counted for the hardware also starts again with the first event that is sent to one program alone, as working beside them does
    let ago = CGEventSource::seconds_since_last_event_type(CGEventSourceStateID::CombinedSessionState, CGEventType(u32::MAX));
    (ago.is_finite() && ago >= 0.0).then(|| ticks().wrapping_sub((ago * 1000.0) as u32))
}
static WIRE: Mutex<Wire> = Mutex::new(Wire::new());
pub struct Real;
impl Device for Real {
    fn cursor(&self) -> (i32, i32) { win::cursor() }
    fn set_cursor(&self, x: i32, y: i32) { self.send(&[Input::Move { x: x.into(), y: y.into() }]); }
    fn down(&self, vk: i32) -> bool {
        let state = CGEventSourceStateID::HIDSystemState;
        if matches!(vk, 1 | 2 | 4) { return CGEventSource::button_state(state, CGMouseButton(vk as u32 / 2)) }
        match codes::flags(vk as u16) { Some(f) => CGEventSource::flags_state(state).0 & f.0 & 0xFF_0000 != 0 && side_down(vk as u16), None => codes::code(vk as u16).is_some_and(|c| CGEventSource::key_state(state, c)) }
    }
    fn clicked(&self) -> bool {
        static SEEN: Mutex<u32> = Mutex::new(0);
        let state = CGEventSourceStateID::HIDSystemState;
        let now = [CGEventType::LeftMouseDown, CGEventType::RightMouseDown, CGEventType::OtherMouseDown].iter().fold(0u32, |n, k| n.wrapping_add(CGEventSource::counter_for_event_type(state, *k)));
        std::mem::replace(&mut *SEEN.lock(), now) != now || [1, 2, 4].iter().any(|b| self.down(*b))
    }
    fn send(&self, items: &[Input]) -> bool {
        if !dive_mac::allowed::control() { return false }
        if locked() && !items.iter().all(|i| matches!(i, Input::Key { up: true, .. } | Input::Letter { up: true, .. } | Input::Button { up: true, .. }) || matches!(i, Input::Key { number, .. } if for_sound(*number))) { return false }
        if items.iter().any(|i| !matches!(i, Input::Key { .. } | Input::Letter { .. })) { way_free() }
        since_theirs();
        let mut wire = WIRE.lock();
        wire.begin();
        if !wire.holds_button() { let at = win::cursor(); if (wire.at.0 as i32, wire.at.1 as i32) != at { wire.at = (at.0.into(), at.1.into()) } }
        let mut all = true;
        for i in items {
            let Some(e) = wire.event(i) else { all = false; continue };
            if let Input::Move { x, y } = *i { // the event alone arrives a moment later, and whoever looks where the mouse is now would take that for a push of theirs
                CGWarpMouseCursorPosition(CGPoint { x, y });
                CGAssociateMouseAndMouseCursorPosition(true);
            }
            CGEvent::post(CGEventTapLocation::HIDEventTap, Some(&e));
        }
        drop(wire);
        mine(); // without looking again: the last input is this one now
        all
    }
    fn quiet(&self) -> f64 { since_theirs() }
    fn fills(&self) -> bool { screen::filled() }
    fn sounds(&self) -> bool { win::sounds() }
    fn locked(&self) -> bool { locked() }
    fn lights(&self, on: bool) {
        static KEPT: Mutex<Vec<light::Keep>> = Mutex::new(vec![]);
        if !on { drop(KEPT.lock().pop()); return }
        KEPT.lock().push(light::Keep::on());
        light::wake();
    }
    fn desktop(&self) -> (i32, i32, i32, i32) {
        let a = screens::all().into_iter().map(|s| s.area).reduce(|a, b| (a.0.min(b.0), a.1.min(b.1), a.2.max(b.2), a.3.max(b.3))).unwrap_or_default();
        (a.0, a.1, (a.2 - a.0).max(1), (a.3 - a.1).max(1))
    }
}
/// 0x10, 0x11 and 0x12 are either side, the others only their own.
fn side_down(number: u16) -> bool {
    let key = |n| codes::code(n).is_some_and(|c| CGEventSource::key_state(CGEventSourceStateID::HIDSystemState, c));
    match number { 0x10 => key(0xA0) || key(0xA1), 0x11 => key(0xA2) || key(0xA3), 0x12 => key(0xA4) || key(0xA5), n => key(n) }
}

/// Wakes whoever waits: the first for good once it is stopped, the second once because the pause changed.
#[derive(Default)]
pub struct Bell { said: Mutex<(bool, bool)>, rings: Condvar }
impl Bell {
    pub fn new() -> Self { Self::default() }
    pub fn stop(&self) { self.said.lock().0 = true; self.rings.notify_all(); }
    pub fn clear(&self) { self.said.lock().0 = false }
    pub fn change(&self) { self.said.lock().1 = true; self.rings.notify_all(); }
    /// Sleeps to the millisecond, and no longer than until somebody says stop.
    pub fn nap(&self, seconds: f64, or_changed: bool) {
        if seconds <= 0.0 { return }
        let end = Instant::now() + Duration::from_secs_f64(seconds.min(1e6));
        let mut said = self.said.lock();
        while !said.0 {
            if or_changed && std::mem::take(&mut said.1) || self.rings.wait_until(&mut said, end).timed_out() { return }
        }
    }
}

// --- windows and apps -------------------------------------------------
/// Moves a window to the screen with this work area. It keeps its size where that fits, and fills the new one if it filled the old one.
pub fn to_screen(hwnd: isize, area: Area) -> Result {
    let hwnd = beside::root(hwnd);
    let Some(w) = ax::window(hwnd) else { return failed("this window does not say where it is") };
    let full = w.yes("AXFullScreen");
    if full { frame(hwnd, Act::Fill)? }
    if w.yes("AXMinimized") { let _ = w.switch("AXMinimized", false); }
    let Some(r) = w.area() else { return failed("this window does not say where it is") };
    let filled = crate::os::screen::monitor(hwnd).map(crate::os::screen::work_area).is_some_and(|a| (r.0 - a.0).abs() + (r.1 - a.1).abs() + (r.2 - a.2).abs() + (r.3 - a.3).abs() < 20);
    let (wide, tall) = if filled { (area.2 - area.0, area.3 - area.1) } else { ((r.2 - r.0).min(area.2 - area.0), (r.3 - r.1).min(area.3 - area.1)) };
    let (l, t) = (area.0 + (area.2 - area.0 - wide).div_euclid(2), area.1 + (area.3 - area.1 - tall).div_euclid(2));
    put(&w, (l, t, l + wide, t + tall))?;
    if full { w.switch("AXFullScreen", true).map_err(|e| Fault::Failed(e.message()))? }
    Ok(())
}
/// Brings this one window to the front, and the keyboard to it. The other windows of its app stay where they are.
pub fn to_front(hwnd: isize) {
    if crate::apart::here() { return crate::apart::activate(hwnd) }
    let pid = win::pid(hwnd) as i32;
    if pid == 0 { return }
    let (app, w) = (ax::Part::app(pid), ax::window(hwnd));
    if let Some(a) = win::app(pid as u32) && a.isHidden() { a.unhide(); }
    if let Some(w) = &w {
        if w.yes("AXMinimized") { let _ = w.switch("AXMinimized", false); }
        if all_windows::active() == pid { let _ = w.act("AXRaise"); let _ = w.switch("AXMain", true); }
    }
    beside::front(pid, hwnd);
    let begun = Instant::now();
    while screen::front() != beside::root(hwnd) && begun.elapsed() < Duration::from_millis(400) { std::thread::sleep(Duration::from_millis(5)) }
    if all_windows::active() != pid { // the other way, which macOS leaves to whoever is in front
        if let Some(a) = win::app(pid as u32) { a.activateWithOptions(objc2_app_kit::NSApplicationActivationOptions(0)); }
        let _ = app.switch("AXFrontmost", true);
    }
    if let Some(w) = &w && screen::front() != beside::root(hwnd) { let _ = w.act("AXRaise"); }
}
fn url(what: &str) -> Option<Retained<NSURL>> {
    if what.contains("://") || what.starts_with("x-apple.") || what.starts_with("mailto:") { return NSURL::URLWithString(&NSString::from_str(what)) }
    let full = std::path::absolute(what.strip_prefix("~/").map_or_else(|| PathBuf::from(what), |r| PathBuf::from(std::env::var("HOME").unwrap_or_default()).join(r))).ok()?;
    Some(NSURL::fileURLWithPath(&NSString::from_str(&full.to_string_lossy())))
}
/// How long an app may take to say that it is there. Whatever takes longer is taken to be on its way.
const STARTS: Duration = Duration::from_secs(8);
/// Opens files, pages or an app, and waits until macOS says that it is done. app: with this one. quiet: it stays behind what they have in front. more: what it is started with, and then it is a second one.
pub(crate) fn open(what: &[Retained<NSURL>], app: Option<&NSURL>, quiet: bool, hidden: bool, more: Option<&[String]>) -> std::result::Result<Option<Retained<NSRunningApplication>>, Fault> {
    let how = NSWorkspaceOpenConfiguration::configuration();
    how.setActivates(!quiet);
    how.setHides(hidden);
    how.setPromptsUserIfNeeded(!hidden);
    how.setAddsToRecentItems(!hidden);
    if let Some(more) = more {
        how.setCreatesNewApplicationInstance(true);
        how.setArguments(&NSArray::from_retained_slice(&more.iter().map(|m| NSString::from_str(m)).collect::<Vec<_>>()));
    }
    let (tell, told) = channel();
    let heard = RcBlock::new(move |a: *mut NSRunningApplication, e: *mut NSError| {
        // SAFETY: macOS hands both over for as long as this runs.
        let said = unsafe { match e.as_ref() { Some(e) => Err(e.localizedDescription().to_string()), None => Ok(a.as_ref().map(|a| a.processIdentifier())) } };
        let _ = tell.send(said);
    });
    let space = NSWorkspace::sharedWorkspace();
    match (what, app) {
        ([], Some(app)) => space.openApplicationAtURL_configuration_completionHandler(app, &how, Some(&heard)),
        (all, Some(app)) => space.openURLs_withApplicationAtURL_configuration_completionHandler(&NSArray::from_retained_slice(all), app, &how, Some(&heard)),
        ([one], None) => space.openURL_configuration_completionHandler(one, &how, Some(&heard)),
        _ => return Err(Fault::Failed("there is nothing to open".into())),
    }
    match told.recv_timeout(STARTS) {
        Ok(Ok(pid)) => Ok(pid.and_then(NSRunningApplication::runningApplicationWithProcessIdentifier)),
        Ok(Err(e)) => Err(Fault::Failed(e)),
        Err(_) => Ok(None),
    }
}
/// What a double click on it would do. quiet: it stays behind what they have in front.
pub fn start(what: &str, quiet: bool) -> Result {
    let Some(at) = url(what) else { return failed(format!("{what} is no address")) };
    if at.isFileURL() && !Path::new(&at.path().map(|p| p.to_string()).unwrap_or_default()).exists() { return failed(format!("there is no {what}")) }
    open(&[at], None, quiet, false, None).map(drop)
}
/// Starts an app by the folder it is.
pub fn launch(id: &str, quiet: bool) -> Result {
    let Some(at) = url(id).filter(|_| Path::new(id).exists()) else { return failed(format!("{id} is not there any more")) };
    open(&[], Some(&at), quiet, false, None).map(drop)
}
/// Opens a page in a window of its own, where the browser can be told to. None: it cannot.
pub fn open_apart(address: &str) -> Option<Result> {
    let app = browser().filter(|b| takes_windows(b))?;
    let at = url(&app)?;
    // a second one hands this over to the first and ends
    Some(open(&[], Some(&at), true, false, Some(&["--new-window".into(), address.into()])).map(drop))
}
/// Opens a page that Dive made, in the browser. Whatever else is set up to open such files, an editor for example, is passed over.
pub fn show(path: &str) -> Result {
    let Some(page) = url(path) else { return failed(format!("{path} is no file")) };
    open(&[page], browser().and_then(|b| url(&b)).as_deref(), false, false, None).map(drop)
}
/// Whether a window belongs to the app with this name, in small letters. "Chrome" is Google Chrome, and "code" is Visual Studio Code.
pub fn is_app(hwnd: isize, name: &str) -> bool { called(&process_name(hwnd), name) }
fn called(app: &str, name: &str) -> bool { !name.is_empty() && (app == name || app.ends_with(&format!(" {name}")) || app.split('.').next() == Some(name)) }
/// Whether this browser can be told to open a page in a window of its own.
fn takes_windows(app: &str) -> bool {
    let name = win::stem(app);
    is_browser(&name) && !["safari", "orion", "arc", "dia", "ego lite"].contains(&name.as_str())
}
/// Windows somebody would call one: with a title, and not our own. Front first, and after those what is minimised.
pub fn windows() -> Vec<(isize, String)> {
    let me = std::process::id() as i32;
    let fits = |w: &all_windows::Win| w.layer == 0 && w.pid != me && w.alpha > 0.0 && w.area.2 - w.area.0 > 60 && w.area.3 - w.area.1 > 40;
    let shown: Vec<_> = all_windows::shown().into_iter().filter(|w| fits(w) && !beside::is_system(w.pid as u32)).collect();
    let more: Vec<_> = all_windows::all().into_iter().filter(|w| fits(w) && !shown.iter().any(|s| s.id == w.id)).collect();
    // without the permission to record the screen only the apps themselves know their titles. They are all asked at once, and one that hangs is not waited for
    let mut pids: Vec<i32> = shown.iter().filter(|w| w.title.is_empty()).chain(&more).map(|w| w.pid).collect();
    pids.sort_unstable();
    pids.dedup();
    pids.retain(|p| NSRunningApplication::runningApplicationWithProcessIdentifier(*p).is_some_and(|a| a.activationPolicy() != NSApplicationActivationPolicy::Prohibited));
    let told: Vec<(isize, String, bool)> = std::thread::scope(|s| {
        let asks: Vec<_> = pids.iter().map(|p| s.spawn(move || ax::Part::app(*p).waits(0.3).parts("AXWindows").into_iter().take(40).filter_map(|w| {
            let w = w.waits(0.3);
            let (id, title) = (w.window(), w.text("AXTitle"));
            (id != 0).then(|| { let plain = !title.is_empty() || w.text("AXSubrole") == "AXStandardWindow"; (id, title, plain && w.yes("AXMinimized")) })
        }).collect::<Vec<_>>())).collect();
        asks.into_iter().flat_map(|a| a.join().unwrap_or_default()).collect()
    });
    let mut out: Vec<(isize, String)> = vec![];
    for w in shown {
        let said = told.iter().find(|t| t.0 == w.id).map(|t| t.1.clone());
        let title = if w.title.is_empty() { said.clone().unwrap_or_default() } else { w.title.clone() };
        if !title.trim().is_empty() || said.is_some() { out.push((w.id, win::with_app(&title, &w.app))) }
    }
    for w in more { // minimised, hidden with its app, or on another space, which only the window server tells
        let said = told.iter().find(|t| t.0 == w.id);
        let title = said.map(|t| t.1.clone()).filter(|t| !t.is_empty()).unwrap_or_else(|| w.title.clone());
        let hidden = || NSRunningApplication::runningApplicationWithProcessIdentifier(w.pid).is_some_and(|a| a.isHidden());
        if said.is_some_and(|t| t.2) || said.is_some() && hidden() || !w.title.trim().is_empty() && beside::elsewhere(w.id) { out.push((w.id, win::with_app(&title, &w.app))) }
    }
    out
}
/// The windows on show, front first, without what the system draws and our own.
fn on_show() -> Vec<all_windows::Win> {
    let me = std::process::id() as i32;
    all_windows::shown().into_iter().filter(|w| w.layer == 0 && w.pid != me && w.alpha > 0.0 && w.area.2 - w.area.0 > 60 && w.area.3 - w.area.1 > 40 && !beside::is_system(w.pid as u32)).collect()
}
/// The apps that run, by the names people know: first those that show a window, the front one first.
pub fn running() -> Vec<String> {
    let me = std::process::id() as i32;
    let mut pids: Vec<i32> = on_show().iter().map(|w| w.pid).collect();
    pids.extend(NSWorkspace::sharedWorkspace().runningApplications().iter().filter(|a| a.activationPolicy() == NSApplicationActivationPolicy::Regular).map(|a| a.processIdentifier()).filter(|p| *p != me));
    let mut out: Vec<String> = vec![];
    for p in pids {
        let name = win::program(p as u32);
        if !name.is_empty() && !out.contains(&name) { out.push(name) }
    }
    out
}
/// The front one of the windows that the app with this name shows now. No app is asked for anything, which takes a third of a second when one of them is busy.
pub fn window_of(name: &str) -> Option<isize> { on_show().into_iter().find(|w| win::program(w.pid as u32) == name).map(|w| w.id) }
/// The title of the front window of the app they were in before this one.
pub fn before() -> Option<String> {
    let now = all_windows::active();
    let id = on_show().into_iter().find(|w| w.pid != now)?.id;
    windows().into_iter().find(|w| w.0 == id).map(|w| w.1)
}
/// Where apps lie. In those of the system and of the user, and in folders in them.
fn folders() -> Vec<PathBuf> {
    let home = PathBuf::from(std::env::var("HOME").unwrap_or_default());
    ["/Applications".into(), "/System/Applications".into(), home.join("Applications"), "/System/Cryptexes/App/System/Applications".into()].into()
}
fn apps_in(folder: &Path, deep: usize, out: &mut Vec<PathBuf>) {
    for e in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        let p = e.path();
        if p.extension().is_some_and(|x| x == "app") { out.push(p) } else if deep > 0 && p.is_dir() { apps_in(&p, deep - 1, out) }
    }
}
/// Every app there is.
fn each_app() -> Vec<PathBuf> {
    let mut out = vec![];
    for f in folders() { apps_in(&f, 2, &mut out) }
    out.push("/System/Library/CoreServices/Finder.app".into());
    // whatever lies somewhere else, such as one in the downloads. What belongs to another program or to the system is none that somebody opens
    for p in crate::everything::ask("kMDItemContentType == \"com.apple.application-bundle\"", None, false, 5000).unwrap_or_default() {
        let at = p.path.to_string_lossy();
        if !out.contains(&p.path) && !at.starts_with("/System/") && !at.starts_with("/Library/") && !at.contains("/Library/") && !at.contains("/.") && at.matches(".app").count() == 1 && !at.contains("/DerivedData/") && !at.contains("/build/") && !at.contains(".xctoolchain") && !at.contains(".platform/") { out.push(p.path.clone()) }
    }
    out
}
/// Every app as (name in small letters, the folder it is). An app that is called something else in the language of the user goes by both names.
pub fn installed() -> std::result::Result<Vec<(String, String)>, Fail> {
    let mut out: Vec<(String, String)> = vec![];
    let files = NSFileManager::defaultManager();
    for p in each_app() {
        let at = p.to_string_lossy().into_owned();
        let shown = files.displayNameAtPath(&NSString::from_str(&at)).to_string();
        for name in [shown.trim_end_matches(".app").to_lowercase(), win::stem(&at)] {
            if !name.is_empty() && !out.iter().any(|a| a.0 == name) { out.push((name, at.clone())) }
        }
    }
    Ok(out)
}
/// The program file behind each app. The last part, what it is started with, is always empty here.
pub fn programs() -> std::result::Result<Vec<(String, String, String)>, Fail> {
    Ok(each_app().into_iter().filter_map(|p| { let exe = executable(&p)?; Some((p.to_string_lossy().into_owned(), exe.to_string_lossy().into_owned(), String::new())) }).collect())
}
/// The program in an app.
pub fn executable(app: &Path) -> Option<PathBuf> {
    let b = objc2_foundation::NSBundle::bundleWithPath(&NSString::from_str(&app.to_string_lossy()))?;
    Some(PathBuf::from(b.executablePath()?.to_string()))
}
/// The app that opens files of this kind, ".ods" for example.
#[allow(deprecated)] // what is newer needs one more framework and says the same
pub fn opens(ext: &str) -> Option<String> {
    use objc2_core_foundation::CFString;
    use objc2_core_services::{LSCopyDefaultApplicationURLForContentType, LSRolesMask, UTTypeCreatePreferredIdentifierForTag, kUTTagClassFilenameExtension};
    // SAFETY: a constant of the framework, and texts that live as long as the calls.
    unsafe {
        let kind = UTTypeCreatePreferredIdentifierForTag(kUTTagClassFilenameExtension, &CFString::from_str(ext.trim_start_matches('.')), None)?;
        let at = LSCopyDefaultApplicationURLForContentType(&kind, LSRolesMask::All, std::ptr::null_mut())?;
        Some(at.to_file_path()?.to_string_lossy().trim_end_matches('/').into())
    }
}
/// The app that opens web addresses, or None.
pub fn browser() -> Option<String> {
    let page = NSURL::URLWithString(&NSString::from_str("https://example.com"))?;
    let app = NSWorkspace::sharedWorkspace().URLForApplicationToOpenURL(&page)?.path()?.to_string();
    Path::new(&app).exists().then_some(app)
}
/// "discord" for Discord.app. Empty when it is gone.
pub fn process_name(hwnd: isize) -> String {
    match win::pid(hwnd) { 0 => String::new(), p => win::program(p) }
}
/// On a Mac every window takes the keys that are sent to it.
pub fn is_elevated(_hwnd: isize) -> bool { false }

#[cfg(test)]
mod tests {
    use super::*;

    fn events(items: &[Input]) -> Vec<(CGEventType, i64, u64)> {
        let mut wire = Wire::new();
        wire.begin();
        items.iter().map(|i| {
            let e = wire.event(i).expect("an event");
            (CGEvent::r#type(Some(&e)), CGEvent::integer_value_field(Some(&e), CGEventField::KeyboardEventKeycode), CGEvent::flags(Some(&e)).0 & 0x9F_0000)
        }).collect()
    }
    /// Only a locked Mac can show this. Should it not refuse, a lone shift is all that arrives.
    #[test]
    #[ignore = "the Mac has to be locked"]
    fn a_locked_mac_takes_no_key() {
        assert!(locked(), "it is not locked");
        let begun = Instant::now();
        for _ in 0..1000 { locked(); }
        println!("asking takes {:.1} µs, and Dive may control this Mac: {}", begun.elapsed().as_secs_f64() * 1e3, dive_mac::allowed::control());
        let came = || CGEventSource::counter_for_event_type(CGEventSourceStateID::CombinedSessionState, CGEventType::FlagsChanged);
        let before = came();
        assert!(!Real.send(&[key(0x10, false), key(0x10, true)]));
        std::thread::sleep(Duration::from_millis(200));
        assert_eq!(came(), before, "it arrived");
    }
    #[test]
    fn keys_say_what_is_held_with_them() {
        let (cmd, shift) = (0x10_0000, 0x2_0000);
        let c = events(&[key(0x5B, false), key(0x43, false), key(0x43, true), key(0x5B, true)]);
        assert_eq!(c, [(CGEventType::FlagsChanged, 55, cmd), (CGEventType::KeyDown, 8, cmd), (CGEventType::KeyUp, 8, cmd), (CGEventType::FlagsChanged, 55, 0)]);
        assert_eq!(events(&typed("aB\n")).iter().map(|e| (e.1, e.2)).collect::<Vec<_>>(), [(0, 0), (0, 0), (11, shift), (11, shift), (36, 0), (36, 0)]);
        assert_eq!(events(&[key(0x25, false)]), [(CGEventType::KeyDown, 123, 0x80_0000)]);
        assert_eq!(events(&[key(0xAF, false)])[0].0, CGEventType(14));
        // a letter that no key has
        let mut wire = Wire::new();
        wire.begin();
        let e = wire.event(&Input::Letter { ch: '猫', up: false }).unwrap();
        let (mut n, mut units) = (0, [0u16; 4]);
        unsafe { CGEvent::keyboard_get_unicode_string(Some(&e), 4, &mut n, units.as_mut_ptr()) };
        assert_eq!(String::from_utf16_lossy(&units[..n as usize]), "猫");
        assert_eq!(CGEvent::integer_value_field(Some(&e), CGEventField::EventSourceUserData), codes::OURS);
    }
    /// The other computer is told which key it was, so Shift has to go down and come up as a key of its own.
    #[test]
    fn a_letter_for_another_computer_is_the_keys_that_make_it() {
        let shift = 0x2_0000;
        let held = |code: i64| vec![(CGEventType::FlagsChanged, 56, shift), (CGEventType::KeyDown, code, shift), (CGEventType::KeyUp, code, shift), (CGEventType::FlagsChanged, 56, 0)];
        let plain = |code: i64| vec![(CGEventType::KeyDown, code, 0), (CGEventType::KeyUp, code, 0)];
        for (ch, want) in [('H', held(4)), ('i', plain(34)), (' ', plain(49)), ('!', held(18)), ('1', plain(18)), ('\n', plain(36)), ('\t', plain(48))] {
            for caps in [false, true] { assert_eq!(events(&strokes(ch, caps, 0).unwrap()), want, "{ch:?}") }
        }
        assert_eq!(strokes('猫', false, 0), None);
    }
    #[test]
    fn a_second_click_is_a_double_one_and_a_held_button_drags() {
        let mut wire = Wire::new();
        wire.begin();
        let mut click = |i: Input| { let e = wire.event(&i).unwrap(); (CGEvent::r#type(Some(&e)), CGEvent::integer_value_field(Some(&e), CGEventField::MouseEventClickState)) };
        click(Input::Move { x: 50.0, y: 60.0 });
        let got: Vec<_> = [false, true, false, true].map(|up| click(Input::Button { button: 0, up })).into();
        assert_eq!(got.iter().map(|g| g.1).collect::<Vec<_>>(), [1, 1, 2, 2]);
        click(Input::Move { x: 90.0, y: 60.0 });
        assert_eq!(click(Input::Button { button: 0, up: false }).1, 1);
        assert_eq!(click(Input::Move { x: 95.0, y: 60.0 }).0, CGEventType::LeftMouseDragged);
        assert_eq!(click(Input::Button { button: 0, up: true }).0, CGEventType::LeftMouseUp);
        assert_eq!(click(Input::Move { x: 99.0, y: 60.0 }).0, CGEventType::MouseMoved);
    }
    #[test]
    fn an_app_goes_by_what_people_call_it() {
        for (app, name, is) in [("google chrome", "chrome", true), ("visual studio code", "code", true), ("zoom.us", "zoom", true), ("safari", "safari", true), ("google chrome", "google", false), ("xcode", "code", false), ("notes", "", false)] { assert_eq!(called(app, name), is, "{app} {name}") }
        for (app, is) in [("google chrome", true), ("microsoft edge", true), ("firefox developer edition", true), ("safari", true), ("searchlight", false), ("discord", false), ("archive utility", false)] { assert_eq!(is_browser(app), is, "{app}") }
    }
    #[test]
    fn the_bell_wakes_who_waits() {
        let bell = std::sync::Arc::new(Bell::new());
        let begun = Instant::now();
        bell.nap(0.02, false);
        assert!(begun.elapsed() >= Duration::from_millis(20));
        let (b, begun) = (bell.clone(), Instant::now());
        std::thread::spawn(move || { std::thread::sleep(Duration::from_millis(30)); b.change(); std::thread::sleep(Duration::from_millis(30)); b.stop() });
        bell.nap(5.0, true);
        assert!(begun.elapsed() < Duration::from_millis(500));
        bell.nap(5.0, false);
        assert!(begun.elapsed() < Duration::from_millis(1000));
        bell.nap(5.0, false); // stopped stays stopped
        assert!(begun.elapsed() < Duration::from_millis(1000));
    }
    #[test]
    fn the_apps_of_every_mac_are_found() {
        let apps = installed().unwrap();
        for name in ["safari", "textedit", "system settings", "finder", "activity monitor"] { assert!(apps.iter().any(|a| a.0 == name && Path::new(&a.1).exists()), "{name}") }
        assert!(programs().unwrap().iter().any(|p| p.0.ends_with("TextEdit.app") && Path::new(&p.1).is_file()));
        assert!(opens(".txt").is_some_and(|a| a.ends_with(".app")), "{:?}", opens(".txt"));
        assert!(browser().is_some_and(|b| b.ends_with(".app")));
    }
}
