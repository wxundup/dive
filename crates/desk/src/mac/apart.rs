//! Work that nobody sees. A Mac has no second desktop as Windows does, so the programs of a job are started hidden and are never brought to the front. They are worked through
//! the accessibility of macOS, and with clicks and keys that are sent to them alone. The same way Dive works in a window that lies behind the one they use.
use crate::beside::Beside;
use crate::hands::{Device, Real};
use crate::os::ax::{self, Part};
use crate::os::beside;
use crate::os::hands::{Input, Wire};
use crate::os::pictures::{self, Of};
use crate::win;
use dive_mac::windows::{self, Win};
use dive_types::{Area, Picture};
use objc2_app_kit::{NSPasteboard, NSPasteboardNameDrag};
use objc2_core_foundation::CGPoint;
use objc2_core_graphics::{CGEvent, CGEventField};
use parking_lot::Mutex;
use std::ffi::c_void;
use std::ptr::NonNull;
use std::sync::{LazyLock, OnceLock, Weak};
use std::time::Duration;

/// How the work of a job is told from what they do themselves.
pub const NAME: &str = "DiveDesk";
/// Under this name a program is told that it runs apart.
const SAID: &str = "DIVE_DESK";
/// The programs that were started for this job, by their numbers.
static OURS: Mutex<Vec<i32>> = Mutex::new(vec![]);
pub(crate) fn ours(pid: i32) { OURS.lock().push(pid) }
pub(crate) fn is_ours(pid: i32) -> bool { OURS.lock().contains(&pid) }

/// Runs the rest of this command line apart, with the same input and output, and returns its exit code. All that it starts is hidden.
/// skip: how many parts of the line belong to this program.
pub fn run_on(name: &str, skip: usize) -> i32 {
    let rest: Vec<_> = std::env::args_os().skip(skip).collect();
    let no = |e: &dyn std::fmt::Display| { eprintln!("No desktop of its own: {e}"); 3 }; // whoever started this reads it
    let Some((exe, args)) = rest.split_first() else { return no(&"there is nothing to start") };
    match std::process::Command::new(exe).args(args).env(SAID, name).status() { Ok(s) => s.code().unwrap_or(1), Err(e) => no(&e) }
}
/// Under which name this program runs apart. Empty: it does not.
pub fn name() -> String { std::env::var(SAID).unwrap_or_default() }
pub fn here() -> bool {
    static HERE: OnceLock<bool> = OnceLock::new();
    *HERE.get_or_init(|| name().starts_with(NAME))
}
/// The windows they can see, without those of this job. For making sure that nothing got there.
pub fn theirs() -> Vec<(isize, String)> {
    let ours = OURS.lock().clone();
    windows::shown().into_iter().filter(|w| w.layer == 0 && !ours.contains(&w.pid)).map(|w| (w.id, win::titled(&w))).filter(|w| !w.1.is_empty()).collect()
}

// --- pictures ---------------------------------------------------------------------

/// A window as it is seen, without its shadow.
pub fn edge(hwnd: isize) -> Option<Area> { windows::one(hwnd).map(|w| w.area) }
/// What a window shows, also when others lie over it.
pub fn picture(hwnd: isize) -> Option<(Area, Picture)> { pictures::window(hwnd) }
/// The windows that are there to see, front first, without Dive's own. For a job these are the ones of its own programs, which are hidden.
pub fn shown() -> Vec<isize> { there().into_iter().map(|w| w.id).collect() }
fn there() -> Vec<Win> {
    let me = std::process::id() as i32;
    if !here() { return windows::shown().into_iter().filter(|w| w.pid != me && w.alpha > 0.0 && !(w.layer > 0 && beside::is_system(w.pid as u32))).collect() }
    let ours = OURS.lock().clone();
    // a program that is hidden still says which windows it has. What else the window server lists for it was never open
    let open: Vec<isize> = ours.iter().flat_map(|p| Part::app(*p).waits(0.5).parts("AXWindows")).map(|w| w.window()).collect();
    windows::all().into_iter().filter(|w| ours.contains(&w.pid) && (w.shown || open.contains(&w.id))).collect()
}
/// A part of the screen, put together from the windows that are there.
pub fn grab(mon: Area) -> Picture { grab_of(mon, &shown()) }
/// The same with only these windows.
pub fn grab_of(mon: Area, windows: &[isize]) -> Picture {
    let windows = &windows.iter().copied().filter(|w| !crate::screen::guarded(*w)).collect::<Vec<_>>()[..]; // no picture of passwords
    if !here() { return pictures::grab(mon, Of::Only(windows)) }
    // what is hidden lies on no screen, so each window is asked for by itself
    let (w, t) = ((mon.2 - mon.0).max(1) as usize, (mon.3 - mon.1).max(1) as usize);
    let mut out = Picture { w, h: t, rgb: vec![32; w * t * 3] };
    for (at, p) in windows.iter().rev().filter(|w| edge(**w).is_some_and(|e| e.0 < mon.2 && e.2 > mon.0 && e.1 < mon.3 && e.3 > mon.1)).filter_map(|w| picture(*w)) {
        for y in 0..p.h as i32 {
            let ty = at.1 + y - mon.1;
            if ty < 0 || ty >= t as i32 { continue }
            let (l, r) = ((at.0 - mon.0).max(0), (at.0 - mon.0 + p.w as i32).min(w as i32));
            if l >= r { continue }
            let from = (y as usize * p.w + (l - (at.0 - mon.0)) as usize) * 3;
            let to = (ty as usize * w + l as usize) * 3;
            let n = (r - l) as usize * 3;
            out.rgb[to..to + n].copy_from_slice(&p.rgb[from..from + n]);
        }
    }
    out
}

// --- the mouse and the keyboard ---------------------------------------------------------

/// The window that has the keyboard here.
pub fn focused() -> isize { focus_of(front()) }
/// The window of the same program that has its keyboard, as far as that knows. The window itself when none has it.
pub fn focus_of(window: isize) -> isize {
    let pid = win::pid(window);
    if pid == 0 { return window }
    Part::app(pid as i32).waits(0.3).part("AXFocusedWindow").map(|w| w.window()).filter(|w| *w != 0).unwrap_or(window)
}
/// The window in front here. Of hidden ones it is the first that has a name.
pub fn front() -> isize {
    if !here() { return crate::os::screen::in_front() }
    there().into_iter().find(|w| w.layer == 0 && w.area.2 - w.area.0 > 20 && w.area.3 - w.area.1 > 20 && beside::is_plain(w.id)).map_or(0, |w| w.id)
}
/// Gives a window of a hidden program the keyboard within that. It stays hidden.
pub fn activate(hwnd: isize) {
    let w = beside::root(hwnd);
    beside::activation(w, true);
    if let Some(p) = ax::window(w) && !p.yes("AXMain") { let _ = p.switch("AXMain", true); }
}
/// The whole window at a point.
pub fn root_at(x: i32, y: i32) -> isize { at(&there(), x, y).map_or(0, |w| beside::root(w.id)) }
fn at(all: &[Win], x: i32, y: i32) -> Option<&Win> { all.iter().find(|w| w.area.0 <= x && x < w.area.2 && w.area.1 <= y && y < w.area.3) }

/// Says where in the window an event happens. Without that a program that is not in front takes it to be at the corner of the screen. It has no header.
fn in_window(e: &CGEvent, x: f64, y: f64) {
    type Place = unsafe extern "C" fn(&CGEvent, CGPoint);
    // SAFETY: this is what it takes, as the window server itself calls it.
    static PLACE: LazyLock<Option<Place>> = LazyLock::new(|| ax::hidden(c"CGEventSetWindowLocation").map(|f| unsafe { std::mem::transmute::<NonNull<c_void>, Place>(f) }));
    if let Some(f) = *PLACE { unsafe { f(e, CGPoint { x, y }) } }
}
/// How often something was picked up with the mouse, in any program. When this goes up, macOS carries it and follows the real mouse.
fn carried() -> isize { NSPasteboard::pasteboardWithName(unsafe { NSPasteboardNameDrag }).changeCount() }

struct Pointer {
    wire: Wire,
    /// the window a button went down in, which gets all until it comes up, and what was picked up before
    held: Option<(isize, isize)>,
}
impl Default for Pointer {
    fn default() -> Self { Self { wire: Wire::new(), held: None } }
}
/// A mouse and a keyboard for the programs here, or for one window of theirs. Nothing of it moves the real mouse.
#[derive(Default)]
pub struct Posted(Mutex<Pointer>, Weak<Beside>);
impl Posted {
    /// For the window this one works in, wherever it lies.
    pub(crate) fn within(b: Weak<Beside>) -> Self { Self(Mutex::default(), b) }
    fn under(&self, x: f64, y: f64) -> Option<Win> {
        let (x, y) = (x as i32, y as i32);
        let Some(b) = self.1.upgrade() else { return at(&there(), x, y).cloned() };
        b.layers().into_iter().filter_map(windows::one).find(|w| w.area.0 <= x && x < w.area.2 && w.area.1 <= y && y < w.area.3)
    }
    /// Whether a button or a key is down.
    pub(crate) fn holds(&self) -> bool { self.0.lock().wire.holds() }
    pub(crate) fn at(&self) -> (i32, i32) { let p = self.0.lock(); (p.wire.at.0 as i32, p.wire.at.1 as i32) }
    /// The part of its window at a point.
    pub(crate) fn part(&self, x: i32, y: i32) -> Option<isize> { self.under(x.into(), y.into()).map(|w| w.id) }
    fn focused(&self) -> isize { self.1.upgrade().map_or_else(focused, |b| b.focused()) }
    /// A button that the app offers to press is pressed by asking for it. That works in every state a window can be in.
    fn asks(&self, x: f64, y: f64) -> bool {
        let Some(w) = self.under(x, y) else { return false };
        if beside::draws_itself(w.id) { return false } // a page wants to see where the mouse was
        let Ok(e) = crate::os::screen::Reader.part(Some((x as i32, y as i32)), &[w.id]) else { return false };
        if !matches!(e.role().as_str(), "AXButton" | "AXCheckBox" | "AXRadioButton" | "AXMenuButton" | "AXPopUpButton" | "AXMenuItem" | "AXDisclosureTriangle") || !e.ask("AXEnabled").map_or(true, |v| ax::yes(&v)) { return false }
        // one that opens a menu or a dialog only answers once that is closed
        crate::os::screen::press(&e.waits(0.5)).is_some_and(|done| done.is_ok())
    }
}
impl Device for Posted {
    fn cursor(&self) -> (i32, i32) { self.at() }
    fn set_cursor(&self, x: i32, y: i32) { self.send(&[Input::Move { x: x.into(), y: y.into() }]); }
    fn down(&self, _: i32) -> bool { false } // nobody else is here
    /// A program that hands what is dragged over to macOS has it follow the real mouse, and it would land on something of theirs. Escape ends that at once.
    fn called_off(&self) -> bool {
        let mut p = self.0.lock();
        let Some((w, before)) = p.held else { return false };
        if carried() == before { return false }
        let pid = win::pid(w) as i32;
        p.wire.begin();
        for up in [false, true] { if let Some(e) = p.wire.event(&crate::hands::key(0x1B, up)) { CGEvent::post_to_pid(pid, Some(&e)) } }
        p.held = None;
        p.wire.let_go();
        true
    }
    fn send(&self, items: &[Input]) -> bool {
        if !dive_mac::allowed::control() { return false }
        if let [Input::Button { button: 0, up: false }, Input::Button { button: 0, up: true }] = items {
            let (at, held) = { let p = self.0.lock(); (p.wire.at, p.wire.holds()) };
            if !held && self.asks(at.0, at.1) { return true }
        }
        let mut p = self.0.lock();
        p.wire.begin();
        for i in items {
            let to = match i {
                Input::Key { .. } | Input::Letter { .. } => { let w = self.focused(); (w, None) }
                Input::Button { up: false, .. } => {
                    let (x, y) = p.wire.at;
                    let Some(w) = self.under(x, y) else { continue };
                    if let Some(b) = self.1.upgrade() { b.set_focus(beside::root(w.id)) } // its window stays where it is
                    p.held = Some((w.id, carried()));
                    (w.id, Some(w.area))
                }
                _ => {
                    let (x, y) = if let Input::Move { x, y } = i { (*x, *y) } else { p.wire.at };
                    let w = p.held.and_then(|h| windows::one(h.0)).or_else(|| self.under(x, y));
                    if matches!(i, Input::Button { up: true, .. }) { p.held = None }
                    match w { Some(w) => (w.id, Some(w.area)), None => { if let Input::Move { x, y } = i { p.wire.at = (*x, *y) } continue } }
                }
            };
            let (pid, Some(e)) = (win::pid(to.0) as i32, p.wire.event(i)) else { return false };
            if pid == 0 { continue }
            // a program lifts its window over all others when it is clicked, but not for a click with a number that is higher than that of any real one
            if matches!(i, Input::Button { .. }) { CGEvent::set_integer_value_field(Some(&e), CGEventField::MouseEventNumber, 2_000_000_000) }
            if let Some(a) = to.1 {
                for f in [CGEventField(51), CGEventField::MouseEventWindowUnderMousePointer, CGEventField::MouseEventWindowUnderMousePointerThatCanHandleThisEvent] { CGEvent::set_integer_value_field(Some(&e), f, to.0 as i64) }
                in_window(&e, p.wire.at.0 - f64::from(a.0), p.wire.at.1 - f64::from(a.1));
            }
            CGEvent::post_to_pid(pid, Some(&e));
            // a double click is one only when the first is over, and a menu wants to see the button come up
            if matches!(i, Input::Button { .. }) { std::thread::sleep(Duration::from_millis(3)) }
        }
        true
    }
    fn desktop(&self) -> (i32, i32, i32, i32) { Real.desktop() }
}
