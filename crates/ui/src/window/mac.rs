//! A Mac: windows belong to the main thread, so all of it is there, and only when something happens. Pictures are made at the pace of the screen.
use super::*;
use crate::field::Move;
use crate::paint::{Canvas, Vector2, pixels};
use block2::RcBlock;
use dive_mac::{main_thread::runs, on_main, screens, windows};
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{AnyThread, ClassType, MainThreadMarker, define_class, msg_send, sel};
use objc2_app_kit::*;
use objc2_core_foundation::{CFRetained, CGPoint, CGRect, CGSize};
use objc2_core_graphics::*;
use objc2_foundation::{NSArray, NSDate, NSNotificationCenter, NSNumber, NSObject, NSObjectProtocol, NSRunLoop, NSRunLoopCommonModes, NSString, NSTimer, ns_string};
use objc2_quartz_core::{CADisplayLink, CALayer, CATransaction};
use std::cell::Cell;
use std::ptr::NonNull;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};

mod view;
pub(crate) use view::{Pane, all_children, focused_in, gone, hit_in, pane, tracks};
use view::{ours, read_by, reads};

/// A place on the screen, in points from the top left of the main one.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Area {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}
/// A window, by the number macOS gives it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Hand(pub isize);
impl Hand {
    pub fn is_invalid(self) -> bool {
        self.0 <= 0
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Screen(CGDirectDisplayID);
impl Screen {
    pub(super) fn is_invalid(self) -> bool {
        self.0 == 0
    }
}
/// What a key means. macOS says so itself where text is written, because everyone can set that up as they like.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Press {
    /// and whether it is still held since the last time
    Key(Key, Held, bool),
    Copy,
    Cut,
    Paste,
    /// deletes all from the caret to there
    Rest(Move),
    /// what is typed next takes the place of these letters: an accent is picked for one that is there already
    Take(usize, usize),
}

/// Brings the main thread here when there is something to do, once for all that has come until then.
pub(super) struct Bell(AtomicBool);
impl Bell {
    pub(super) fn new() -> Bell {
        Bell(AtomicBool::new(false))
    }
    pub(super) fn ring(&self) {
        if !self.0.swap(true, SeqCst) { dive_mac::later(|_| turn()) }
    }
}
pub(super) struct Runs;
impl Runs {
    pub(super) fn start(post: Arc<Post>, to: std::sync::mpsc::Sender<(String, Value)>, at_once: Call, options: Options) -> Runs {
        if !runs() { let _ = to.send(("broken".into(), json!("nobody runs the main thread, so there can be no window"))); }
        dive_mac::later(move |m| {
            QUIET.set(options.corner.is_some());
            match crate::hold::make(m) {
                Ok(all) => {
                    read_by(all[0], Acts(post.clone(), true));
                    let own = Own { clock: Clock::new(m), watches: Watches::new(m, options.corner.is_none()), board: board(options.corner.is_some()) };
                    let me = Window::new(post, to, at_once, options, own, Holds::new(all));
                    HERE.with(|h| *h.borrow_mut() = Some(me));
                    turn();
                }
                Err(e) => { let _ = to.send(("broken".into(), json!(e))); }
            }
        });
        Runs
    }
    /// The window is gone when this comes back.
    pub(super) fn end(&mut self) {
        on_main(|_| turn());
    }
}
/// What only a Mac needs.
pub(super) struct Own {
    clock: Clock,
    #[allow(dead_code)]
    watches: Watches,
    /// what is copied goes here
    board: Retained<NSPasteboard>,
}
/// A test has a clipboard of its own, and leaves that of the user alone.
fn board(own: bool) -> Retained<NSPasteboard> {
    if own { NSPasteboard::pasteboardWithUniqueName() } else { NSPasteboard::generalPasteboard() }
}
impl Drop for Own {
    fn drop(&mut self) {
        if QUIET.get() { unsafe { msg_send![&*self.board, releaseGlobally] } }
    }
}

// ---- turns ----

thread_local! {
    static HERE: RefCell<Option<Window>> = const { RefCell::new(None) };
    /// for a test: nothing of it takes the keyboard or changes the mouse
    static QUIET: Cell<bool> = const { Cell::new(false) };
    static CURSOR: Cell<Cursor> = const { Cell::new(Cursor::Arrow) };
}
/// Does all there is to do, and sees to it that the next turn comes in time.
fn turn() {
    HERE.with(|here| {
        // asked for in the middle of another turn, that one goes on with it
        let Ok(mut here) = here.try_borrow_mut() else { return };
        while let Some(me) = &mut *here {
            me.post.bell.0.store(false, SeqCst);
            let Some(wait) = me.turn() else {
                drop(me.icon.take());
                me.shut();
                *here = None;
                break;
            };
            if EVENTS.with(|q| q.borrow().is_empty()) {
                let drawn = me.seen.drawn;
                me.own.clock.wait(wait, drawn, me.room.as_ref().map(|r| r.panel));
                break;
            }
        }
    });
}
/// Something happened, and is dealt with now.
pub(crate) fn noted(e: Event) {
    push(e);
    turn();
}
/// Asks the window something. None while it is in the middle of a turn, or when there is none.
fn asked<T>(f: impl FnOnce(&mut Room) -> Option<T>) -> Option<T> {
    HERE.with(|h| h.try_borrow_mut().ok()?.as_mut()?.room.as_mut().and_then(f))
}

define_class!(
    /// Is told by the screen, by the time and by macOS.
    #[unsafe(super(NSObject))]
    #[name = "DiveBeat"]
    struct Beat;
    unsafe impl NSObjectProtocol for Beat {}
    impl Beat {
        #[unsafe(method(frame:))]
        fn frame(&self, _: &CADisplayLink) { beats() }
        #[unsafe(method(time:))]
        fn time(&self, _: &NSTimer) { beats() }
        #[unsafe(method(screens:))]
        fn screens(&self, _: &AnyObject) { noted(Event::Screens) }
        #[unsafe(method(front:))]
        fn front(&self, _: &AnyObject) { noted(Event::Front) }
    }
);
impl Beat {
    fn new() -> Retained<Beat> {
        unsafe { msg_send![Beat::alloc(), init] }
    }
}
/// The screen is ready for the next picture, or something has waited long enough.
fn beats() {
    HERE.with(|h| if let Ok(h) = h.try_borrow() && let Some(me) = &*h { me.own.clock.ready.set(true) });
    turn();
}
/// When the next turn comes. While something moves the screen says it, and after that a timer. At rest nothing runs.
struct Clock {
    beat: Retained<Beat>,
    timer: Retained<NSTimer>,
    link: Option<(Retained<CADisplayLink>, CGDirectDisplayID)>,
    /// pictures are made at the pace of the screen now
    paced: bool,
    /// and the screen is ready for one
    ready: Cell<bool>,
    drawn: u64,
}
impl Clock {
    fn new(_: MainThreadMarker) -> Clock {
        let beat = Beat::new();
        // one timer whose time is moved is what macOS does best
        let timer = unsafe { NSTimer::timerWithTimeInterval_target_selector_userInfo_repeats(1e9, &beat, sel!(time:), None, true) };
        unsafe { NSRunLoop::mainRunLoop().addTimer_forMode(&timer, NSRunLoopCommonModes) };
        Clock { beat, timer, link: None, paced: false, ready: Cell::new(false), drawn: 0 }
    }
    /// wait: in milliseconds. drawn: how many pictures there were so far. Between two of them there is always the time the screen needs.
    fn wait(&mut self, wait: u32, drawn: u64, at: Option<Area>) {
        let paced = drawn != self.drawn || wait == 0;
        self.drawn = drawn;
        self.ready.set(false);
        if paced != self.paced {
            self.paced = paced;
            if paced { self.on(at) }
            if let Some((l, _)) = &self.link { l.setPaused(!paced) }
        }
        // a screen that sleeps says nothing
        let most = if paced { 100 } else { wait };
        let then = if most == u32::MAX { NSDate::distantFuture() } else { NSDate::dateWithTimeIntervalSinceNow(f64::from(most) / 1000.0) };
        self.timer.setFireDate(&then);
    }
    /// The screen the window is on keeps the pace.
    fn on(&mut self, at: Option<Area>) {
        let Some(m) = MainThreadMarker::new() else { return };
        let id = at.and_then(|a| screens::at((a.left + a.right) / 2, (a.top + a.bottom) / 2)).map_or(0, |s| s.id);
        if self.link.as_ref().is_some_and(|l| l.1 == id) {
            return;
        }
        if let Some((l, _)) = self.link.take() { l.invalidate() }
        let Some(screen) = screen(m, Screen(id)).or_else(|| NSScreen::screens(m).firstObject()) else { return };
        // that of the screen and not of the window: it also goes on where nobody sees the window
        let link = unsafe { screen.displayLinkWithTarget_selector(&self.beat, sel!(frame:)) };
        unsafe { link.addToRunLoop_forMode(&NSRunLoop::mainRunLoop(), NSRunLoopCommonModes) };
        self.link = Some((link, id));
    }
}
impl Drop for Clock {
    fn drop(&mut self) {
        self.timer.invalidate();
        if let Some((l, _)) = self.link.take() { l.invalidate() }
    }
}
/// Has macOS say when other screens, settings or apps are there.
struct Watches {
    beat: Retained<Beat>,
    clicks: Option<Retained<AnyObject>>,
}
impl Watches {
    fn new(_: MainThreadMarker, others: bool) -> Watches {
        let (beat, here, space) = (Beat::new(), NSNotificationCenter::defaultCenter(), NSWorkspace::sharedWorkspace().notificationCenter());
        let mut clicks = None;
        unsafe {
            here.addObserver_selector_name_object(&beat, sel!(screens:), Some(NSApplicationDidChangeScreenParametersNotification), None);
            space.addObserver_selector_name_object(&beat, sel!(screens:), Some(NSWorkspaceAccessibilityDisplayOptionsDidChangeNotification), None);
            if others {
                space.addObserver_selector_name_object(&beat, sel!(front:), Some(NSWorkspaceDidActivateApplicationNotification), None);
                space.addObserver_selector_name_object(&beat, sel!(front:), Some(NSWorkspaceActiveSpaceDidChangeNotification), None);
                // from one window of an app to another on the next screen nobody says anything, but there was a click
                let heard = RcBlock::new(|_: NonNull<NSEvent>| if screens::all().len() > 1 { noted(Event::Front) });
                clicks = NSEvent::addGlobalMonitorForEventsMatchingMask_handler(NSEventMask::LeftMouseUp, &heard);
            }
        }
        Watches { beat, clicks }
    }
}
impl Drop for Watches {
    fn drop(&mut self) {
        unsafe {
            NSNotificationCenter::defaultCenter().removeObserver(&self.beat);
            NSWorkspace::sharedWorkspace().notificationCenter().removeObserver(&self.beat);
            if let Some(c) = &self.clicks { NSEvent::removeMonitor(c) }
        }
    }
}

// ---- screen readers ----

pub(crate) struct Acts(pub(super) Arc<Post>, pub(super) bool);
impl accesskit::ActionHandler for Acts {
    fn do_action(&mut self, a: ActionRequest) {
        self.0.put(In::Act(self.1, a));
    }
}
pub(super) fn read_out(h: Hand, tree: impl FnOnce() -> accesskit::TreeUpdate) {
    if let Some(e) = reads(h, |a| a.update_if_active(tree)).flatten() { e.raise() }
}
/// The window has the keyboard, or lost it.
pub(super) fn tell_readers(h: Hand, on: bool) {
    if let Some(e) = reads(h, |a| a.update_view_focus_state(on)).flatten() { e.raise() }
}
/// From Dive's pixels to those a reader is told, which are the real ones of the screen.
pub(super) fn for_readers(h: Hand, scale: f32) -> f32 {
    scale * pane(h).map_or(1.0, |p| p.backingScaleFactor() as f32)
}

// ---- the picture ----

pub(super) struct Glass {
    pane: Retained<Pane>,
    layer: Retained<CALayer>,
    /// what is drawn on, and how large it is in real pixels
    sheet: Option<(CFRetained<CGContext>, (i32, i32))>,
}
impl Glass {
    pub(super) fn new(_: &Paint, h: Hand) -> Result<Glass> {
        let pane = pane(h).ok_or("no window")?;
        let root = pane.contentView().and_then(|v| v.layer()).ok_or("nothing to draw on")?;
        let layer = CALayer::new();
        root.addSublayer(&layer);
        Ok(Glass { pane, layer, sheet: None })
    }
    /// Draws one part of the window anew.
    /// off: where the corner of what is drawn is in the window. part: None is all of it, with what is around it.
    pub(super) fn draw(&mut self, app: &App, scale: f32, (w, h): (i32, i32), off: (i32, i32), part: Option<Rect>) -> Result<()> {
        // a point has more pixels than one
        let dense = self.pane.dense();
        let (k, real) = (scale * dense, |v: i32| (v as f32 * dense).round() as i32);
        let size = (real(w), real(h));
        let fresh = self.sheet.as_ref().is_none_or(|s| s.1 != size);
        if fresh { self.sheet = Some((app.p.sheet(size.0 as u32, size.1 as u32)?, size)) }
        let Some((sheet, _)) = &self.sheet else { return Ok(()) };
        let [left, top, right, bottom] = match part.filter(|_| !fresh) {
            Some(p) => pixels(Rect::new(p.x + off.0 as f32 / scale, p.y + off.1 as f32 / scale, p.w, p.h), k, size.0, size.1),
            None => [0, 0, size.0, size.1],
        };
        if right <= left || bottom <= top {
            return Ok(());
        }
        let (c, cut) = (Some(&**sheet), CGRect { origin: CGPoint { x: f64::from(left), y: f64::from(size.1 - bottom) }, size: CGSize { width: f64::from(right - left), height: f64::from(bottom - top) } });
        CGContext::save_g_state(c);
        CGContext::clip_to_rect(c, cut);
        CGContext::clear_rect(c, cut);
        let drawn = Canvas::new(&app.p, sheet, Vector2::new(off.0 as f32 * dense, off.1 as f32 * dense), k).map(|c| app.draw(&c));
        CGContext::restore_g_state(c);
        drawn?;
        let picture = CGBitmapContextCreateImage(c).ok_or("no picture")?;
        // the window gets its new place and size together with what is in it
        CATransaction::begin();
        CATransaction::setDisableActions(true);
        self.pane.settle();
        self.layer.setFrame(CGRect { origin: CGPoint::default(), size: CGSize { width: f64::from(w), height: f64::from(h) } });
        self.layer.setContentsScale(f64::from(dense));
        let shown: &AnyObject = (*picture).as_ref();
        unsafe { self.layer.setContents(Some(shown)) };
        CATransaction::commit();
        Ok(())
    }
}
impl Drop for Glass {
    fn drop(&mut self) {
        self.layer.removeFromSuperlayer();
    }
}

// ---- windows and screens ----

/// AppKit counts from the bottom of the main screen, everything else from its top.
fn high() -> f64 {
    CGDisplayBounds(CGMainDisplayID()).size.height
}
pub(crate) fn upward(a: Area) -> CGRect {
    CGRect { origin: CGPoint { x: f64::from(a.left), y: high() - f64::from(a.bottom) }, size: CGSize { width: f64::from(a.right - a.left), height: f64::from(a.bottom - a.top) } }
}
fn downward(r: CGRect) -> Area {
    let top = high() - r.origin.y - r.size.height;
    Area { left: r.origin.x.round() as i32, top: top.round() as i32, right: (r.origin.x + r.size.width).round() as i32, bottom: (top + r.size.height).round() as i32 }
}
/// Where the mouse was then, on the screen.
pub(crate) fn mouse_at(e: &NSEvent) -> (i32, i32) {
    let at = e.CGEvent().map(|e| CGEvent::location(Some(&e))).unwrap_or_default();
    (at.x.floor() as i32, at.y.floor() as i32)
}
fn screen(m: MainThreadMarker, s: Screen) -> Option<Retained<NSScreen>> {
    NSScreen::screens(m).iter().find(|n| n.deviceDescription().objectForKey(ns_string!("NSScreenNumber")).and_then(|v| v.downcast::<NSNumber>().ok()).is_some_and(|v| v.as_u32() == s.0))
}
/// The whole screen, and the part of it that the menu bar and the Dock leave.
pub(super) fn monitor(s: Screen) -> (Area, Area) {
    let Some((l, t, r, b)) = screens::all().iter().find(|a| a.id == s.0).map(|a| a.area) else { return Default::default() };
    let all = Area { left: l, top: t, right: r, bottom: b };
    (all, MainThreadMarker::new().and_then(|m| screen(m, s)).map_or(all, |n| downward(n.visibleFrame())))
}
pub(super) fn calm() -> bool {
    NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceMotion()
}
/// Whether windows are to be dark here.
pub(super) fn dark() -> bool {
    let Some(m) = MainThreadMarker::new() else { return false };
    let (light, dark) = unsafe { (NSAppearanceNameAqua, NSAppearanceNameDarkAqua) };
    NSApplication::sharedApplication(m).effectiveAppearance().bestMatchFromAppearancesWithNames(&NSArray::from_slice(&[light, dark])).is_some_and(|n| &*n == dark)
}
/// Milliseconds the caret shows and does not.
pub(super) fn blink() -> f64 {
    530.0
}
/// The menu bar has 18 points for it.
pub(super) fn tray_size() -> u32 {
    36
}
pub(super) fn number(h: Hand) -> isize {
    h.0
}
/// The window that has the keyboard: this one, or that of the app in front.
pub(super) fn front() -> Hand {
    if let Some(h) = ours().into_iter().find(|h| pane(*h).is_some_and(|p| p.isKeyWindow())) {
        return h;
    }
    let Some(app) = NSWorkspace::sharedWorkspace().frontmostApplication() else { return Hand::default() };
    let pid = app.processIdentifier();
    windows::shown().iter().find(|w| w.pid == pid && w.layer == 0 && w.alpha > 0.0).map_or(Hand::default(), |w| Hand(w.id))
}
/// What is behind has the keyboard from this moment on. The app there was active all the time, so it only has to be let go here.
pub(super) fn give_back(own: Hand, _: Hand) {
    if let Some(p) = pane(own) {
        p.takes(false);
        p.orderOut(None);
        p.orderFrontRegardless();
    }
}
pub(super) fn is_small(h: Hand) -> bool {
    pane(h).is_none_or(|p| !p.isVisible())
}
pub(super) fn screen_at(x: i32, y: i32) -> Screen {
    screens::at(x, y).map_or(Screen::default(), |s| Screen(s.id))
}
/// The one most of it is on, or the nearest.
pub(super) fn screen_of(h: Hand) -> Screen {
    let at = where_is(h).or_else(|| windows::shown().iter().find(|w| w.id == h.0).map(|w| Area { left: w.area.0, top: w.area.1, right: w.area.2, bottom: w.area.3 }));
    at.map_or(Screen::default(), |a| screen_at((a.left + a.right) / 2, (a.top + a.bottom) / 2))
}
/// The one that is worked on.
pub(super) fn screen_in_use() -> Screen {
    let s = screen_of(front());
    if s.is_invalid() { screens::all().first().map_or(s, |s| Screen(s.id)) } else { s }
}
pub(super) fn where_is(h: Hand) -> Option<Area> {
    pane(h).map(|p| p.there())
}
/// Where it only moves it does so at once. Another size comes with the next picture.
pub(super) fn put_at(h: Hand, a: Area) {
    if let Some(p) = pane(h) { p.put(a) }
}
/// Where a window that they carry or pull may go: its head stays below the menu bar, which would lie over it.
pub(super) fn in_reach(mut a: Area, (_, b): (i32, i32)) -> Area {
    let (all, free) = monitor(screen_at((a.left + a.right) / 2, a.top));
    let under = a.top < free.top && a.top > all.top - 100 && a.right > all.left && a.left < all.right;
    if under && b <= 0 {
        if b == 0 { a.bottom += free.top - a.top }
        a.top = free.top;
    }
    a
}
/// front: with the keyboard in it. quiet: for a test, which leaves the keyboard alone.
pub(super) fn show(h: Hand, front: bool, quiet: bool) {
    let Some(p) = pane(h) else { return };
    p.takes(!quiet);
    if !p.isVisible() { p.settle() }
    if front && !quiet { p.makeKeyAndOrderFront(None) } else { p.orderFrontRegardless() }
}
/// Takes these off the screen at once, from any thread. Whether one of them was there.
pub(super) fn hidden(all: [isize; 3]) -> bool {
    on_main(|_| {
        let there: Vec<_> = all.into_iter().filter_map(|h| pane(Hand(h))).filter(|p| p.isVisible()).collect();
        for p in &there { p.orderOut(None) }
        // not only when this turn is over
        CATransaction::flush();
        !there.is_empty()
    }).unwrap_or(false)
}
pub(super) fn point_with(c: Cursor) {
    CURSOR.set(c);
    point();
}
/// Shows the mouse as it is to be here.
fn point() {
    if QUIET.get() { return }
    match CURSOR.get() {
        Cursor::Arrow => NSCursor::arrowCursor(),
        Cursor::Hand => NSCursor::pointingHandCursor(),
        Cursor::Text => NSCursor::IBeamCursor(),
        Cursor::Pulls(x, y) if NSCursor::class().responds_to(sel!(frameResizeCursorFromPosition:inDirections:)) => {
            use NSCursorFrameResizePosition as At;
            let at = match (x, y) { (0, -1) => At::Top, (0, _) => At::Bottom, (-1, 0) => At::Left, (_, 0) => At::Right, (-1, -1) => At::TopLeft, (-1, _) => At::BottomLeft, (_, -1) => At::TopRight, _ => At::BottomRight };
            NSCursor::frameResizeCursorFromPosition_inDirections(at, NSCursorFrameResizeDirections::All)
        }
        // before macOS 15 there were none for corners
        #[allow(deprecated)]
        Cursor::Pulls(0, _) => NSCursor::resizeUpDownCursor(),
        #[allow(deprecated)]
        Cursor::Pulls(..) => NSCursor::resizeLeftRightCursor(),
    }.set();
}
/// macOS has counted the clicks already. After three it begins anew.
pub(super) fn clicks(_: (u32, i32, i32, u32), (n, x, y): (u32, i32, i32)) -> (u32, i32, i32, u32) {
    (n, x, y, n.max(1).wrapping_sub(1) % 3 + 1)
}

impl Window {
    /// Only one picture for each that the screen shows.
    pub(super) fn ready(&self) -> bool {
        !self.own.clock.paced || self.own.clock.ready.replace(false)
    }
    /// Places are points here, and one of Dive's pixels is as large as a point. That a screen has more is only of interest to the picture.
    pub(super) fn pixels(&self, _: Screen) -> f32 {
        1.0
    }
    /// Makes the window itself. Nothing shows it yet.
    pub(super) fn frame(&mut self, a: Area, _: f32) -> Result<Hand> {
        let m = MainThreadMarker::new().ok_or("not the main thread")?;
        let h = view::window(m, a, self.options.dpi.map(|d| d as f32 / 96.0));
        read_by(h, Acts(self.post.clone(), false));
        Ok(h)
    }
    /// Takes the window away for good.
    pub(super) fn gone(&mut self, h: Hand) {
        gone(h);
    }
    /// It was carried to a screen with other pixels. It is as large as before there, only its picture is finer or coarser.
    pub(super) fn other_pixels(&mut self, _: u32) {
        if let Some(r) = &mut self.room {
            (r.all, r.next) = (true, 0.0);
            r.app.change();
        }
    }

    // ---- the keyboard ----

    /// An input method only helps where text is written, and never with a key.
    pub(super) fn input_method(&mut self) {
        let Some(r) = &mut self.room else { return };
        let on = r.app.focus != KEY && r.app.field().is_some();
        let begun = r.app.field().is_some_and(|f| f.compose.is_some());
        if r.ime != Some(on) || !begun {
            r.ime = Some(on);
            view::writes(r.h, on, begun);
        }
    }
    /// Its list of words goes next to the caret.
    pub(super) fn place_input_method(&self) {
        if let Some(r) = &self.room { view::moved(r.h) }
    }
    pub(super) fn keys_held() -> Held {
        view::held(NSEvent::modifierFlags_class())
    }
    pub(super) fn key(&mut self, k: Press) {
        match k {
            Press::Key(key, held, again) => { self.press(key, held, again); }
            Press::Copy => self.copy(false),
            Press::Cut => self.copy(true),
            Press::Paste => self.paste(),
            Press::Rest(to) => if let Some(r) = &mut self.room {
                if let Some(f) = r.app.field() { f.delete(to) }
                r.app.touched_field();
            },
            Press::Take(a, b) => if let Some(f) = self.room.as_mut().and_then(|r| r.app.field()).filter(|f| !f.secret) {
                let (a, b) = (f.from_shown(a), f.from_shown(b));
                f.put(a, false);
                f.put(b, true);
            },
        }
    }
    pub(super) fn keep(&self, s: &str) {
        self.own.board.clearContents();
        self.own.board.setString_forType(&NSString::from_str(s), unsafe { NSPasteboardTypeString });
    }
    /// What was copied last.
    pub(super) fn kept(&self) -> String {
        self.own.board.stringForType(unsafe { NSPasteboardTypeString }).map_or(String::new(), |s| s.to_string().chars().take(20_000).collect())
    }
}
