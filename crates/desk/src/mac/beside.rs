//! What working in a window beside theirs needs of macOS.
//!
//! A window that lies behind takes keys and clicks that are sent to its program, but a program believes that it is not the active one then, and swallows the first click.
//! The window server tells programs whether they are active with small messages, and macOS lets others send such messages too: that is how a program is told that it is
//! active while theirs stays in front. These calls have no header, so each of them is looked up, and without them only asking the app is left.
use crate::hands;
use crate::os::ax::{self, Part, hidden};
use crate::os::hands::Input;
use crate::os::keys;
use crate::win;
use dive_mac::windows;
use objc2_core_foundation::{CFArray, CFNumber, CFRetained, CFType};
use parking_lot::Mutex;
use std::ffi::c_void;
use std::path::Path;
use std::ptr::NonNull;
use std::sync::LazyLock;
use std::time::{Duration, Instant};

/// Whether a page sleeps while other windows cover it, until something keeps it awake that needs a moment.
pub const PAGES_SLEEP: bool = false;

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Serial(u32, u32);
#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    fn GetProcessForPID(pid: i32, to: *mut Serial) -> i32;
}
fn serial(pid: i32) -> Option<Serial> {
    let mut s = Serial::default();
    // SAFETY: it writes into what lives here.
    (pid > 0 && unsafe { GetProcessForPID(pid, &mut s) } == 0).then_some(s)
}
struct Hidden {
    main: Option<unsafe extern "C" fn() -> i32>,
    query: Option<unsafe extern "C" fn(i32, *const CFArray, i32) -> *mut CFType>,
    windows: Option<unsafe extern "C" fn(*mut CFType) -> *mut CFType>,
    next: Option<unsafe extern "C" fn(*mut CFType) -> bool>,
    parent: Option<unsafe extern "C" fn(*mut CFType) -> u32>,
    spaces: Option<unsafe extern "C" fn(i32, i32, *const CFArray) -> *mut CFArray>,
    front: Option<unsafe extern "C" fn(*const Serial, u32, u32) -> i32>,
    tell: Option<unsafe extern "C" fn(*const Serial, *const u8) -> i32>,
}
/// SAFETY of all of them: these are the types other window managers have called them with for years, and an app that lies in the list was found by its name.
static SERVER: LazyLock<Hidden> = LazyLock::new(|| {
    macro_rules! find { ($n:literal) => { hidden($n).map(|f| unsafe { std::mem::transmute::<NonNull<c_void>, _>(f) }) } }
    Hidden {
        main: find!(c"SLSMainConnectionID"), query: find!(c"SLSWindowQueryWindows"), windows: find!(c"SLSWindowQueryResultCopyWindows"), next: find!(c"SLSWindowIteratorAdvance"), parent: find!(c"SLSWindowIteratorGetParentID"),
        spaces: find!(c"SLSCopySpacesForWindows"), front: find!(c"_SLPSSetFrontProcessWithOptions"), tell: find!(c"SLPSPostEventRecordTo"),
    }
});
fn one(id: isize) -> CFRetained<CFArray<CFNumber>> { CFArray::from_retained_objects(&[CFNumber::new_i32(id as i32)]) }
fn taken(p: *mut CFType) -> Option<CFRetained<CFType>> { NonNull::new(p).map(|p| unsafe { CFRetained::from_raw(p) }) }
/// The window that one hangs on, such as the document of a sheet, or the button of a popover.
fn parent(id: isize) -> Option<isize> {
    let s = &*SERVER;
    let (main, query, windows, next, parent) = (s.main?, s.query?, s.windows?, s.next?, s.parent?);
    // SAFETY: see SERVER.
    unsafe {
        let found = taken(query(main(), one(id).as_opaque(), 1))?;
        let all = taken(windows(CFRetained::as_ptr(&found).as_ptr()))?;
        let all = CFRetained::as_ptr(&all).as_ptr();
        next(all).then(|| parent(all) as isize).filter(|p| *p != 0 && *p != id)
    }
}
/// Whether a window that cannot be seen lies on another space.
pub fn elsewhere(id: isize) -> bool {
    let (Some(main), Some(spaces)) = (SERVER.main, SERVER.spaces) else { return false };
    // SAFETY: see SERVER.
    NonNull::new(unsafe { spaces(main(), 7, one(id).as_opaque()) }).map(|p| unsafe { CFRetained::from_raw(p) }).is_some_and(|a| !a.is_empty())
}

fn tell(to: Serial, kind: u8, hwnd: isize, with: &[(usize, u8)]) {
    let Some(tell) = SERVER.tell else { return };
    let mut b = [0u8; 0xF8];
    (b[4], b[8]) = (0xF8, kind);
    b[0x3C..0x40].copy_from_slice(&(hwnd as u32).to_le_bytes());
    for (at, v) in with { b[*at] = *v }
    // SAFETY: see SERVER. The message is as long as it says itself.
    unsafe { tell(&to, b.as_ptr()); }
}
/// The window gets the keyboard within its program.
fn key_window(to: Serial, hwnd: isize) {
    let all: Vec<(usize, u8)> = (0x20..0x30).map(|i| (i, 0xFF)).chain([(0x3A, 0x10)]).collect();
    for kind in [1, 2] { tell(to, kind, hwnd, &all) }
}
/// Brings the program to the front with this one window.
pub fn front(pid: i32, hwnd: isize) {
    let (Some(s), Some(front)) = (serial(pid), SERVER.front) else { return };
    // SAFETY: see SERVER. 0x200 says that the user wants it.
    unsafe { front(&s, hwnd as u32, 0x200); }
    key_window(s, hwnd);
}
/// Tells a window that it is the active one now, or no longer. Nothing on the screen changes its place for that.
pub fn activation(w: isize, active: bool) {
    let Some(s) = serial(win::pid(w) as i32) else { return };
    tell(s, 0x0D, w, &[(0x8A, if active { 1 } else { 2 })]);
    if !active { return }
    std::thread::sleep(Duration::from_millis(15)); // it takes the keyboard only once it knows that it is active
    key_window(s, w);
    std::thread::sleep(Duration::from_millis(15));
}
/// The name of the program says it, but the machines of VirtualBox belong to the same app as the list of them here.
pub fn shows_another(hwnd: isize) -> bool { win::program(win::pid(hwnd)) == "virtualbox" }
/// Whether this window only takes clicks and keys while it thinks that it is the active one.
pub fn wants_telling(_hwnd: isize) -> bool { true }

/// The dialog of a window that is open in front of it, or the window itself. A sheet is a part of its window here.
pub fn popup(w: isize) -> isize {
    let all = windows::shown();
    let Some(pid) = all.iter().find(|x| x.id == w).map(|x| x.pid) else { return w };
    let asks = |x: &&windows::Win| x.pid == pid && (0..=8).contains(&x.layer) && x.alpha > 0.0 && root(x.id) == x.id
        && ax::window(x.id).is_some_and(|p| { let p = p.waits(0.3); p.yes("AXModal") || matches!(p.text("AXSubrole").as_str(), "AXDialog" | "AXSystemDialog") });
    all.iter().take_while(|x| x.id != w).find(asks).map_or(w, |x| x.id)
}
pub fn visible(w: isize) -> bool { windows::one(w).is_some_and(|w| w.shown) }
pub fn minimised(w: isize) -> bool { !visible(w) && ax::window(w).is_some_and(|w| w.yes("AXMinimized")) }
/// Theirs came back to the front as the only window of its program, so what was in front lies right behind it already.
pub fn under(_w: isize, _theirs: isize) {}
/// The menus and lists of a program that lies behind come up over everything, and they are gone after the choice. For its windows see Quiet.
pub fn tuck(_mine: isize, _theirs: isize) {}
/// Whether two windows share one keyboard: a program has one window that takes the keys.
pub fn same_keyboard(a: isize, b: isize) -> bool { let p = win::pid(a); p != 0 && p == win::pid(b) }
/// The whole window a sheet or a popover belongs to.
pub fn root(hwnd: isize) -> isize {
    static MET: Mutex<Vec<(isize, isize, Instant)>> = Mutex::new(vec![]);
    if hwnd == 0 { return 0 }
    if let Some(m) = MET.lock().iter().find(|m| m.0 == hwnd && m.2.elapsed() < Duration::from_secs(1)) { return m.1 }
    let mut w = hwnd;
    for _ in 0..4 { match parent(w) { Some(p) if windows::one(p).is_some_and(|p| p.shown) => w = p, _ => break } }
    let mut met = MET.lock();
    met.retain(|m| m.0 != hwnd && m.2.elapsed() < Duration::from_secs(1));
    met.push((hwnd, w, Instant::now()));
    w
}
/// A window that its program closed is still in the lists of the window server for a while, so one that cannot be seen has to be somewhere: minimised, hidden or on another space.
pub fn alive(hwnd: isize) -> bool {
    hwnd != 0 && windows::one(hwnd).is_some_and(|w| w.shown || elsewhere(hwnd) || ax::window(hwnd).is_some())
}
/// Whether a window is minimised or put away, but not gone.
pub fn put_away(hwnd: isize) -> bool { !visible(hwnd) && alive(hwnd) }
/// Opens a window that was minimised or put away, behind all others, because it shows nothing until then. False: it is gone.
pub fn shows(hwnd: isize) -> bool {
    if !alive(hwnd) { return false }
    if visible(hwnd) { return true }
    let before = crate::screen::front();
    if let Some(a) = win::app(win::pid(hwnd)) && a.isHidden() { a.unhide(); }
    if let Some(w) = ax::window(hwnd) && w.yes("AXMinimized") { let _ = w.switch("AXMinimized", false); }
    let begun = Instant::now();
    while !visible(hwnd) && begun.elapsed() < Duration::from_millis(800) { std::thread::sleep(Duration::from_millis(20)) }
    if before != 0 && crate::screen::front() != before { hands::to_front(before) }
    true
}
/// The programs that draw the desktop, the menu bar and what comes down from it, by the names of their files, which are the same in every language.
pub fn is_system(pid: u32) -> bool {
    matches!(win::program(pid).as_str(), "" | "dock" | "windowserver" | "window server" | "controlcenter" | "control center" | "control centre" | "notificationcenter" | "notification center" | "notification centre" | "spotlight" | "systemuiserver" | "loginwindow" | "windowmanager" | "wallpaper" | "wallpaperagent" | "screencaptureui" | "textinputmenuagent" | "menubaragent" | "universalcontrol" | "coreservicesuiagent")
}
/// The desktop, the Dock and the menu bar are no windows to work in beside others.
pub fn is_shell(hwnd: isize) -> bool { hwnd != 0 && windows::one(hwnd).is_some_and(|w| w.layer < 0 || is_system(w.pid as u32)) }
/// A window somebody would call one.
pub fn is_plain(hwnd: isize) -> bool {
    let Some(w) = windows::one(hwnd) else { return false };
    w.layer == 0 && w.alpha > 0.0 && w.area.2 - w.area.0 > 60 && !is_shell(hwnd) && (!w.title.is_empty() || ax::window(hwnd).is_some_and(|w| { let w = w.waits(0.3); !w.text("AXTitle").is_empty() || w.text("AXSubrole") == "AXStandardWindow" }))
}
/// Browsers, and the apps that are built from one, draw everything themselves.
pub fn draws_itself(hwnd: isize) -> bool {
    static MET: Mutex<Vec<(String, bool)>> = Mutex::new(vec![]);
    let Some(exe) = win::exe(win::pid(hwnd)) else { return false };
    let Some(app) = win::bundle(&exe) else { return false };
    let name = app.to_string_lossy().into_owned();
    if let Some(m) = MET.lock().iter().find(|m| m.0 == name) { return m.1 }
    let is = is_chromium(app) || app.join("Contents/MacOS/XUL").exists();
    MET.lock().push((name, is));
    is
}
/// Chrome and all that is built from Chromium bring along this list of letters.
pub fn is_chromium(app: &Path) -> bool {
    std::fs::read_dir(app.join("Contents/Frameworks")).into_iter().flatten().flatten().any(|f| {
        let f = f.path();
        f.extension().is_some_and(|e| e == "framework") && (f.join("Resources/icudtl.dat").exists() || std::fs::read_dir(f.join("Versions")).into_iter().flatten().flatten().any(|v| v.path().join("Resources/icudtl.dat").exists() || v.path().join("Helpers/chrome_crashpad_handler").exists()))
    })
}
/// On a Mac every app takes a click that is sent to it.
pub fn needs_asking(_hwnd: isize) -> bool { false }
/// A menu, a list that has dropped down, a sheet or a dialog of this window.
pub fn belongs(x: isize, w: isize) -> bool {
    let (Some(a), Some(b)) = (windows::one(x), windows::one(w)) else { return false };
    a.pid == b.pid && (a.layer > 0 || root(x) == root(w) || popup(w) == x)
}
/// What stands in the Dock.
pub fn dock() -> Option<Part> {
    let id = objc2_foundation::NSString::from_str("com.apple.dock");
    let pid = objc2_app_kit::NSRunningApplication::runningApplicationsWithBundleIdentifier(&id).iter().next()?.processIdentifier();
    Part::app(pid).waits(0.5).parts("AXChildren").into_iter().find(|p| p.role() == "AXList")
}

/// Keys that are for the whole Mac, such as the volume or cmd+tab.
pub fn global(items: &[Input]) -> bool {
    let pressed: Vec<u16> = items.iter().filter_map(|i| match i { Input::Key { number, up: false } => Some(*number), _ => None }).collect();
    !pressed.is_empty() && keys::is_whole(&pressed)
}
/// Keeps what is still down after this, as what would let it go.
pub fn remember(held: &mut Vec<Input>, items: &[Input]) {
    for i in items {
        let (off, up) = match *i { Input::Key { number, up } => (Input::Key { number, up: true }, up), Input::Button { button, up } => (Input::Button { button, up: true }, up), _ => continue };
        held.retain(|h| *h != off);
        if !up { held.push(off) }
    }
}
/// Whether all of this is keys.
pub fn only_keys(items: &[Input]) -> bool { items.iter().all(|i| matches!(i, Input::Key { .. } | Input::Letter { .. })) }

/// A program lifts its window over all others when it opens a list, a popover or a dialog of it, also while another program is the active one. As long as this lives, and a moment longer,
/// what lay over the window is raised again as soon as that happens. It takes a few hundredths of a second, and a list stays open meanwhile.
pub struct Quiet;
struct Order {
    /// the window in front, and those that lay over this one, front first
    over: Vec<isize>,
    mine: i32,
    active: i32,
    until: Instant,
}
static ORDER: Mutex<Option<Order>> = Mutex::new(None);
/// A list comes up a few hundredths of a second after it was asked for.
const LATER: Duration = Duration::from_millis(400);
impl Quiet {
    pub fn of(w: isize, behind: bool) -> Option<Self> {
        if !behind { return None }
        let w = root(w);
        let all = plain();
        let mine = all.iter().position(|x| x.id == w)?;
        let pid = all[mine].pid;
        let mut order = ORDER.lock();
        let until = Instant::now() + Duration::from_secs(5);
        match &mut *order {
            // what the step before it lifted may not be back in its place yet
            Some(o) if o.mine == pid => o.until = until,
            o => {
                let (a, me) = (all[mine].area, std::process::id() as i32);
                let active = windows::active();
                let front = all[..mine].iter().find(|x| x.pid == active && x.pid != me).map(|x| x.id);
                let over: Vec<isize> = front.into_iter().chain(all[..mine].iter().filter(|x| x.pid != me && Some(x.id) != front && x.area.0 < a.2 && x.area.2 > a.0 && x.area.1 < a.3 && x.area.3 > a.1).map(|x| x.id)).collect();
                if over.is_empty() { return None }
                let runs = o.is_some();
                *o = Some(Order { over, mine: pid, active, until });
                if !runs { let _ = std::thread::Builder::new().name("order".into()).spawn(keeps_order); }
            }
        }
        Some(Self)
    }
}
impl Drop for Quiet {
    fn drop(&mut self) { if let Some(o) = &mut *ORDER.lock() { o.until = Instant::now() + LATER } }
}
fn plain() -> Vec<windows::Win> { windows::shown().into_iter().filter(|w| w.layer == 0 && w.alpha > 0.0).collect() }
/// Where the first window of the program lies that did not lie there before.
fn lifted(over: &[isize], now: &[(isize, bool)]) -> usize { now.iter().position(|n| n.1 && !over.contains(&n.0)).unwrap_or(usize::MAX) }
/// Which windows have to be raised, one after the other, so that all of `over` (front first) lie over that one again and in their old order. The first of them goes first: macOS only lets the
/// window of the active program over the one that was in front last, and puts all others right under that.
fn to_raise(over: &[isize], now: &[(isize, bool)]) -> Vec<isize> {
    let at = |w: isize| now.iter().position(|n| n.0 == w);
    let mut below = lifted(over, now);
    let there: Vec<(isize, usize)> = over.iter().rev().filter_map(|w| Some((*w, at(*w)?))).collect();
    for (i, (_, place)) in there.iter().enumerate() {
        if *place < below { below = *place; continue }
        let (first, first_at) = there[there.len() - 1];
        let covered = first_at > lifted(over, now) || there.iter().any(|t| t.1 < first_at);
        return covered.then_some(first).into_iter().chain(there[i..there.len() - 1].iter().map(|t| t.0)).collect();
    }
    vec![]
}
fn keeps_order() {
    loop {
        {
            let mut order = ORDER.lock();
            let Some(o) = &*order else { return };
            let now = windows::active();
            // somebody clicked in it, and then it belongs in front
            let theirs = now == o.mine && (now != o.active || hands::since_theirs() < 0.5);
            if Instant::now() > o.until || theirs { *order = None; return }
            let (over, mine) = (o.over.clone(), o.mine);
            drop(order);
            let lies = || plain().iter().map(|w| (w.id, w.pid == mine)).collect::<Vec<_>>();
            let mut now = lies();
            // only when it was lifted: when they bring another window of theirs to the front, that stays there
            if now.iter().skip(lifted(&over, &now)).any(|n| over.contains(&n.0)) {
                for _ in 0..3 {
                    for w in to_raise(&over, &now) {
                        if ax::window(w).is_none_or(|w| w.waits(0.2).act("AXRaise").is_err()) { continue }
                        let (begun, above) = (Instant::now(), |now: &[(isize, bool)]| now.iter().position(|n| n.0 == w).is_none_or(|at| at < lifted(&over, now)));
                        while !above(&lies()) && begun.elapsed() < Duration::from_millis(30) { std::thread::sleep(Duration::from_millis(1)) }
                    }
                    now = lies();
                }
            }
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}
/// A page that is covered goes on here, only slower. So there is nothing to do but to say that it is looked at.
pub struct Awake;
impl Awake {
    pub fn new() -> Option<Self> { Some(Self) }
    pub fn again(&mut self) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn macos_still_has_what_has_no_header() {
        let s = &*SERVER;
        assert!(s.main.is_some() && s.query.is_some() && s.windows.is_some() && s.next.is_some() && s.parent.is_some(), "the parent of a window");
        assert!(s.spaces.is_some() && s.front.is_some() && s.tell.is_some(), "spaces, the front and what is active");
    }
    #[test]
    fn what_is_held_is_known_until_it_is_let_go() {
        let mut held = vec![];
        let key = hands::key;
        remember(&mut held, &[key(0x5B, false), key(0x41, false), key(0x41, true), Input::Button { button: 0, up: false }, Input::Move { x: 1.0, y: 2.0 }]);
        assert_eq!(held, [key(0x5B, true), Input::Button { button: 0, up: true }]);
        remember(&mut held, &[Input::Button { button: 0, up: true }, key(0x5B, true)]);
        assert!(held.is_empty());
        assert!(global(&[key(0xAF, false), key(0xAF, true)]) && global(&[key(0x5B, false), key(0x09, false)]) && !global(&[key(0x5B, false), key(0x43, false)]) && !global(&[key(0x5B, true)]));
    }
    #[test]
    fn what_lay_over_a_window_lies_there_again() {
        let over = [1, 2, 3]; // and 9 is the window of the work
        let now = |all: &[isize]| all.iter().map(|w| (*w, *w >= 9)).collect::<Vec<_>>();
        assert_eq!(to_raise(&over, &now(&[1, 2, 3, 9])), [] as [isize; 0]);
        assert_eq!(to_raise(&over, &now(&[1, 5, 2, 3, 6, 9])), [] as [isize; 0], "a new window of theirs is none of its business");
        assert_eq!(to_raise(&over, &now(&[9, 1, 2, 3])), [1, 3, 2], "it was lifted over all of them");
        assert_eq!(to_raise(&over, &now(&[1, 9, 2, 3])), [3, 2], "and under the front one");
        assert_eq!(to_raise(&over, &now(&[1, 2, 9, 3])), [3, 2]);
        assert_eq!(to_raise(&over, &now(&[1, 3, 2, 9])), [2], "the first try left them in another order");
        assert_eq!(to_raise(&over, &now(&[3, 1, 2, 9])), [1, 2]);
        assert_eq!(to_raise(&over, &now(&[10, 1, 2, 3, 9])), [1, 3, 2], "a dialog of it lies over theirs");
        assert_eq!(to_raise(&over, &now(&[9, 1, 3])), [1, 3], "one was closed meanwhile");
        assert_eq!(to_raise(&over, &now(&[1, 2, 3])), [] as [isize; 0]);
        assert_eq!((lifted(&over, &now(&[1, 2, 3])), lifted(&over, &now(&[2, 1, 3, 9])), lifted(&[1, 9], &now(&[9, 1, 10]))), (usize::MAX, 3, 2));
    }
    #[test]
    fn a_window_that_is_not_there_is_no_window() {
        for w in [0, 0x7FFF_FFF0] { assert!(!alive(w) && !put_away(w) && !shows(w) && !is_plain(w) && !is_shell(w) && !draws_itself(w) && !same_keyboard(w, w), "{w}"); assert_eq!((root(w), popup(w)), (w, w)); activation(w, true) }
    }
}
