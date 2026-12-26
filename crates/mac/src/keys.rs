//! The keyboard: what macOS calls the keys that Dive knows by the numbers of Windows, and hearing them wherever they are pressed.
use std::ffi::c_void;
use std::ptr::NonNull;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::channel;
use std::time::Duration;

use dive_types::here::{FN, RIGHT_COMMAND};
use objc2_core_foundation::{CFMachPort, CFRetained, CFRunLoop, CFRunLoopRunResult, kCFRunLoopDefaultMode};
use objc2_core_graphics::{CGEvent, CGEventField, CGEventFlags, CGEventSource, CGEventSourceStateID, CGMouseButton, CGEventTapLocation, CGEventTapOptions, CGEventTapPlacement, CGEventTapProxy, CGEventType};

/// Marks what Dive sends itself, in the user data of the event: "DIVE".
pub const OURS: i64 = 0x4449_5645;
/// The same for what they typed and what had to wait for a moment.
pub const LATE: i64 = OURS + 1;

/// (number between the crates, where the key lies on every Mac keyboard)
const KEYS: [(u16, u16); 113] = [
    (0x08, 51), (0x09, 48), (0x0D, 36), (0x0D, 76), (0x14, 57), (0x1B, 53), (0x20, 49), (0x21, 116), (0x22, 121), (0x23, 119), (0x24, 115), (0x25, 123), (0x26, 126), (0x27, 124), (0x28, 125), (0x2D, 114), (0x2E, 117),
    // the sides, and before them the ones without a side, which are pressed as the left ones
    (0x10, 56), (0x11, 59), (0x12, 58), (0xA0, 56), (0xA1, 60), (0xA2, 59), (0xA3, 62), (0xA4, 58), (0xA5, 61), (0x5B, 55), (RIGHT_COMMAND, 54), (FN, 63),
    (b'A' as u16, 0), (b'B' as u16, 11), (b'C' as u16, 8), (b'D' as u16, 2), (b'E' as u16, 14), (b'F' as u16, 3), (b'G' as u16, 5), (b'H' as u16, 4), (b'I' as u16, 34), (b'J' as u16, 38), (b'K' as u16, 40), (b'L' as u16, 37), (b'M' as u16, 46),
    (b'N' as u16, 45), (b'O' as u16, 31), (b'P' as u16, 35), (b'Q' as u16, 12), (b'R' as u16, 15), (b'S' as u16, 1), (b'T' as u16, 17), (b'U' as u16, 32), (b'V' as u16, 9), (b'W' as u16, 13), (b'X' as u16, 7), (b'Y' as u16, 16), (b'Z' as u16, 6),
    (b'0' as u16, 29), (b'1' as u16, 18), (b'2' as u16, 19), (b'3' as u16, 20), (b'4' as u16, 21), (b'5' as u16, 23), (b'6' as u16, 22), (b'7' as u16, 26), (b'8' as u16, 28), (b'9' as u16, 25),
    (0x60, 82), (0x61, 83), (0x62, 84), (0x63, 85), (0x64, 86), (0x65, 87), (0x66, 88), (0x67, 89), (0x68, 91), (0x69, 92), (0x6A, 67), (0x6B, 69), (0x6D, 78), (0x6E, 65), (0x6F, 75),
    (0x70, 122), (0x71, 120), (0x72, 99), (0x73, 118), (0x74, 96), (0x75, 97), (0x76, 98), (0x77, 100), (0x78, 101), (0x79, 109), (0x7A, 103), (0x7B, 111), (0x7C, 105), (0x7D, 107), (0x7E, 113), (0x7F, 106), (0x80, 64), (0x81, 79), (0x82, 80), (0x83, 90),
    (0xBA, 41), (0xBB, 24), (0xBC, 43), (0xBD, 27), (0xBE, 47), (0xBF, 44), (0xC0, 50), (0xDB, 33), (0xDC, 42), (0xDD, 30), (0xDE, 39), (0xE2, 10), (0x90, 71),
];
/// Where a key lies. Letters and signs are where an American keyboard has them.
pub fn code(number: u16) -> Option<u16> { KEYS.iter().find(|k| k.0 == number).map(|k| k.1) }
/// The number of the key that lies there, with its side when it has one. 0 for one Dive does not know.
pub fn number(code: u16) -> u16 { KEYS.iter().rev().find(|k| k.1 == code).map_or(0, |k| k.0) }

/// What each of the keys that are held together with others sets while it is down. The last part tells the sides apart.
const HELD: [(u16, u64, u64); 9] = [(0xA0, 0x2_0000, 0x2), (0xA1, 0x2_0000, 0x4), (0xA2, 0x4_0000, 0x1), (0xA3, 0x4_0000, 0x2000), (0xA4, 0x8_0000, 0x20), (0xA5, 0x8_0000, 0x40), (0x5B, 0x10_0000, 0x8), (RIGHT_COMMAND, 0x10_0000, 0x10), (FN, 0x80_0000, 0)];
/// The flags for this key. None: it is not one that others are held with.
pub fn flags(number: u16) -> Option<CGEventFlags> {
    let number = match number { 0x10 => 0xA0, 0x11 => 0xA2, 0x12 => 0xA4, n => n };
    HELD.iter().find(|h| h.0 == number).map(|h| CGEventFlags(h.1 | h.2))
}
/// Whether this key is down, by the flags of an event that says it changed.
pub fn is_down(number: u16, now: CGEventFlags) -> bool {
    HELD.iter().find(|h| h.0 == number).is_some_and(|h| if h.2 == 0 { now.0 & h.1 != 0 } else { now.0 & h.2 != 0 || now.0 & h.1 != 0 && now.0 & 0x207F == 0 })
}

/// Whether a key is held right now, by the keyboard itself. Of those that are held together with others the side is not told apart: whoever asks knows which one went down.
pub fn held(number: u16) -> bool {
    let state = CGEventSourceStateID::HIDSystemState;
    match flags(number) { Some(f) => CGEventSource::flags_state(state).0 & f.0 & 0xFF_0000 != 0, None => code(number).is_some_and(|c| CGEventSource::key_state(state, c)) }
}
/// The main button of the mouse: whether it is down, and whether it was pressed since this was asked last.
pub fn main_button() -> (bool, bool) {
    static SEEN: AtomicU32 = AtomicU32::new(u32::MAX);
    let state = CGEventSourceStateID::HIDSystemState;
    let now = CGEventSource::counter_for_event_type(state, CGEventType::LeftMouseDown);
    let was = SEEN.swap(now, Ordering::SeqCst);
    (CGEventSource::button_state(state, CGMouseButton::Left), was != u32::MAX && was != now)
}

const CAPS_LOCK: i32 = 1;
#[link(name = "IOKit", kind = "framework")]
unsafe extern "C" {
    fn IOServiceMatching(name: *const std::ffi::c_char) -> *mut c_void;
    fn IOServiceGetMatchingService(port: u32, matching: *mut c_void) -> u32;
    fn IOServiceOpen(service: u32, task: u32, kind: u32, to: *mut u32) -> i32;
    fn IOServiceClose(to: u32) -> i32;
    fn IOObjectRelease(of: u32) -> i32;
    fn IOHIDGetModifierLockState(to: u32, which: i32, on: *mut bool) -> i32;
    fn IOHIDSetModifierLockState(to: u32, which: i32, on: bool) -> i32;
}
/// Switches caps lock on or off, by whether it is on now. An event of its key does nothing on a Mac. Returns whether that worked.
pub fn turn_caps_lock(to: impl Fn(bool) -> bool) -> bool {
    // SAFETY: everything that is opened here is closed here, and the dictionary belongs to the search that takes it.
    unsafe {
        let service = IOServiceGetMatchingService(0, IOServiceMatching(c"IOHIDSystem".as_ptr()));
        let mut open = 0;
        #[allow(deprecated)] // the crate that is meant to be used instead has nothing but this call
        let mine = libc::mach_task_self();
        let done = service != 0 && IOServiceOpen(service, mine, 1, &mut open) == 0;
        IOObjectRelease(service);
        if !done { return false }
        let mut on = false;
        let done = IOHIDGetModifierLockState(open, CAPS_LOCK, &mut on) == 0 && IOHIDSetModifierLockState(open, CAPS_LOCK, to(on)) == 0;
        IOServiceClose(open);
        done
    }
}

/// What a tap hears of a key.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Key {
    /// 0 for one Dive does not know
    pub number: u16,
    pub down: bool,
    /// it is held, and this is not the first time that this is said
    pub again: bool,
    /// Dive sent it
    pub ours: bool,
    /// they typed it, and it comes now because it had to wait
    pub late: bool,
    /// another program sent it, or Dive
    pub made: bool,
}
impl Key {
    pub fn of(kind: CGEventType, e: &CGEvent) -> Option<Self> {
        let get = |f| CGEvent::integer_value_field(Some(e), f);
        let number = number(get(CGEventField::KeyboardEventKeycode) as u16);
        let down = match kind { CGEventType::KeyDown => true, CGEventType::KeyUp => false, CGEventType::FlagsChanged if number == 0x14 => true, CGEventType::FlagsChanged => is_down(number, CGEvent::flags(Some(e))), _ => return None };
        let mark = get(CGEventField::EventSourceUserData);
        let (ours, late) = (mark == OURS, mark == LATE);
        // what comes from a real keyboard comes from no program
        Some(Self { number, down, again: get(CGEventField::KeyboardEventAutorepeat) != 0, ours, late, made: ours || get(CGEventField::EventSourceUnixProcessID) != 0 })
    }
}
/// The three kinds of events a keyboard makes.
pub const KEYBOARD: u64 = 1 << CGEventType::KeyDown.0 | 1 << CGEventType::KeyUp.0 | 1 << CGEventType::FlagsChanged.0;

pub type Heard = Box<dyn FnMut(CGEventType, &CGEvent) -> bool>;
struct Inside { heard: Heard, port: Option<CFRetained<CFMachPort>> }

unsafe extern "C-unwind" fn came(_: CGEventTapProxy, kind: CGEventType, event: NonNull<CGEvent>, inside: *mut c_void) -> *mut CGEvent {
    // SAFETY: this is what was handed over when the tap was made. The thread that owns it is the one that runs this.
    let inside = unsafe { &mut *inside.cast::<Inside>() };
    if kind == CGEventType::TapDisabledByTimeout || kind == CGEventType::TapDisabledByUserInput {
        if let Some(p) = &inside.port { CGEvent::tap_enable(p, true) } // macOS ends a tap that was slow once
        return event.as_ptr();
    }
    if (inside.heard)(kind, unsafe { event.as_ref() }) { event.as_ptr() } else { std::ptr::null_mut() }
}

struct Loop(CFRetained<CFRunLoop>);
// SAFETY: stopping a run loop and waking it up is allowed from every thread.
unsafe impl Send for Loop {}
unsafe impl Sync for Loop {}

/// Hears events as they pass, for as long as this lives, on a thread of its own.
pub struct Tap { run: Loop, thread: Option<std::thread::JoinHandle<()>> }
impl Tap {
    /// takes: what `heard` says false to goes no further. Otherwise the events pass by themselves, and nobody waits for this program.
    /// `last` runs when it ends, before the tap goes. None when macOS does not allow it.
    pub fn new(events: u64, takes: bool, make: impl FnOnce() -> Heard + Send + 'static, last: impl FnOnce() + Send + 'static) -> Option<Self> {
        let (tell, told) = channel();
        let thread = std::thread::Builder::new().name("keys".into()).spawn(move || {
            let mut inside = Box::new(Inside { heard: make(), port: None });
            let how = if takes { CGEventTapOptions::Default } else { CGEventTapOptions::ListenOnly };
            // SAFETY: `inside` stays where it is until the tap is gone.
            let port = unsafe { CGEvent::tap_create(CGEventTapLocation::SessionEventTap, CGEventTapPlacement::HeadInsertEventTap, how, events, Some(came), (&raw mut *inside).cast()) };
            let source = port.as_deref().and_then(|p| CFMachPort::new_run_loop_source(None, Some(p), 0));
            let (Some(port), Some(source), Some(run)) = (port, source, CFRunLoop::current()) else { let _ = tell.send(None); return };
            inside.port = Some(port.clone());
            // SAFETY: a constant of the framework.
            let mode = unsafe { kCFRunLoopDefaultMode };
            run.add_source(Some(&source), mode);
            let _ = tell.send(Some(Loop(run)));
            while CFRunLoop::run_in_mode(mode, 3600.0, false) == CFRunLoopRunResult::TimedOut {}
            last();
            // what they pressed in this very moment is still heard
            CFRunLoop::run_in_mode(mode, 0.0, false);
            CGEvent::tap_enable(&port, false);
            port.invalidate();
        }).ok()?;
        Some(Self { run: told.recv_timeout(Duration::from_secs(5)).ok()??, thread: Some(thread) })
    }
}
impl Drop for Tap {
    fn drop(&mut self) {
        self.run.0.stop();
        if let Some(t) = self.thread.take().filter(|t| t.thread().id() != std::thread::current().id()) { let _ = t.join(); }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_key_is_found_both_ways() {
        for n in [0x08, 0x1B, 0x2E, 0xA1, 0xA3, 0xA5, 0x5B, 0x5C, 0xE8, 0x7C, 0x41, 0x30, 0xBF, 0x70] { assert_eq!(number(code(n).unwrap()), n, "{n:#x}") }
        assert_eq!((number(76), number(59), code(0x11), code(0x07), number(200)), (0x0D, 0xA2, Some(59), None, 0));
        let mut seen = std::collections::HashSet::new();
        assert!(KEYS.iter().filter(|k| !matches!(k.0, 0x10..=0x12)).all(|k| seen.insert(k.1)), "two keys lie in one place");
    }
    #[test]
    fn the_sides_are_told_apart() {
        let right = flags(0xA5).unwrap();
        assert!(is_down(0xA5, right) && !is_down(0xA4, right) && !is_down(0xA5, CGEventFlags(0)));
        assert!(is_down(0xA4, CGEventFlags(right.0 | 0x20)), "both are down");
        assert!(is_down(0x5B, CGEventFlags(0x10_0000)), "a program that sends no side");
        assert_eq!((flags(0x41), flags(0x12)), (None, flags(0xA4)));
    }
}
