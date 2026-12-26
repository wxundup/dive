//! macOS lets only the first thread of a program have windows. dive.app gives that thread to AppKit, and everything of Dive runs on others.
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};

use dispatch2::DispatchQueue;
use objc2::rc::{Retained, autoreleasepool};
use objc2::runtime::ProtocolObject;
use objc2::{MainThreadMarker, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::{NSAlert, NSApplication, NSApplicationActivationPolicy, NSApplicationDelegate};
use objc2_foundation::{NSNotification, NSObject, NSObjectProtocol, NSString};

/// Whether somebody takes what is sent to the main thread. Without that, waiting for it would never end: in tests, and in `--do`.
static RUNS: AtomicBool = AtomicBool::new(false);

/// What a click on Dive.app does while Dive runs already.
static AGAIN: std::sync::Mutex<Option<Box<dyn Fn() + Send>>> = std::sync::Mutex::new(None);
/// What starts once AppKit is ready.
static DIVE: std::sync::Mutex<Option<Box<dyn FnOnce() + Send>>> = std::sync::Mutex::new(None);
pub fn when_opened_again(f: impl Fn() + Send + 'static) { *AGAIN.lock().unwrap_or_else(|e| e.into_inner()) = Some(Box::new(f)); }

define_class!(
    // SAFETY: NSObject has no rules for what is made from it, and this has no Drop.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    struct Hears;
    unsafe impl NSObjectProtocol for Hears {}
    unsafe impl NSApplicationDelegate for Hears {
        // A program that has a window before this is brought to the front by AppKit and gets the keyboard, whatever kind of window it is. So nothing of Dive runs earlier.
        #[unsafe(method(applicationDidFinishLaunching:))]
        fn launched(&self, _: &NSNotification) {
            if let Some(dive) = DIVE.lock().unwrap_or_else(|e| e.into_inner()).take() { let _ = std::thread::Builder::new().name("dive".into()).spawn(dive); }
        }
        #[unsafe(method(applicationShouldHandleReopen:hasVisibleWindows:))]
        fn opened_again(&self, _: &NSApplication, _: bool) -> bool {
            if let Some(f) = &*AGAIN.lock().unwrap_or_else(|e| e.into_inner()) { f() }
            false
        }
    }
);
impl Hears {
    fn new(first: MainThreadMarker) -> Retained<Self> {
        let me = Self::alloc(first).set_ivars(());
        // SAFETY: init of NSObject takes nothing and gives the object back.
        unsafe { msg_send![super(me), init] }
    }
}
/// A message they have to put away before Dive ends.
pub fn warn(first: MainThreadMarker, text: &str) {
    let alert = NSAlert::new(first);
    alert.setMessageText(&NSString::from_str(text));
    NSApplication::sharedApplication(first).activate();
    alert.runModal();
}

/// Runs Dive on a thread of its own and gives this one to AppKit until the program ends. Has to be called from main().
pub fn run(dive: impl FnOnce() + Send + 'static) -> ! {
    let first = MainThreadMarker::new().expect("called from main()");
    let app = NSApplication::sharedApplication(first);
    // no icon in the Dock and no menu bar of its own: it lives next to the clock
    app.setActivationPolicy(NSApplicationActivationPolicy::Accessory);
    let hears = Hears::new(first); // the app does not hold on to it
    app.setDelegate(Some(ProtocolObject::from_ref(&*hears)));
    *DIVE.lock().unwrap_or_else(|e| e.into_inner()) = Some(Box::new(dive));
    RUNS.store(true, SeqCst);
    app.run();
    std::process::exit(0)
}
pub fn runs() -> bool { RUNS.load(SeqCst) }

struct Carry<T>(T);
// SAFETY: exec_sync waits, so what is carried is only ever used by one thread at a time.
unsafe impl<T> Send for Carry<T> {}

/// Does this on the main thread and waits for it. None when nobody has that thread.
pub fn on_main<T>(f: impl FnOnce(MainThreadMarker) -> T) -> Option<T> {
    if let Some(m) = MainThreadMarker::new() { return Some(f(m)) }
    if !runs() { return None }
    let (f, mut out) = (Carry(f), None);
    let to = Carry(&raw mut out);
    DispatchQueue::main().exec_sync(move || {
        let (f, to) = (f, to);
        let m = MainThreadMarker::new().expect("the main queue");
        // SAFETY: the caller waits until this is over, so `out` is still there.
        // Without an event nobody else lets go of what f has used.
        autoreleasepool(|_| unsafe { *to.0 = Some((f.0)(m)) });
    });
    out
}
/// Does this on the main thread as soon as it is free. In the order in which it was asked.
pub fn later(f: impl FnOnce(MainThreadMarker) + Send + 'static) {
    if runs() { DispatchQueue::main().exec_async(move || f(MainThreadMarker::new().expect("the main queue"))) }
}
