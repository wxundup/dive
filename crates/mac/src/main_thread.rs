//! macOS lets only the first thread of a program have windows. dive.app gives that thread to AppKit, and everything of Dive runs on others.
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};

use dispatch2::DispatchQueue;
use objc2::MainThreadMarker;
use objc2_app_kit::{NSApplication, NSApplicationActivationPolicy};

/// Whether somebody takes what is sent to the main thread. Without that, waiting for it would never end: in tests, and in `--do`.
static RUNS: AtomicBool = AtomicBool::new(false);

/// Runs Dive on a thread of its own and gives this one to AppKit until the program ends. Has to be called from main().
pub fn run(dive: impl FnOnce() + Send + 'static) -> ! {
    let first = MainThreadMarker::new().expect("called from main()");
    let app = NSApplication::sharedApplication(first);
    // no icon in the Dock and no menu bar of its own: it lives next to the clock
    app.setActivationPolicy(NSApplicationActivationPolicy::Accessory);
    RUNS.store(true, SeqCst);
    let _ = std::thread::Builder::new().name("dive".into()).spawn(dive);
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
        unsafe { *to.0 = Some((f.0)(m)) };
    });
    out
}
/// Does this on the main thread as soon as it is free. In the order in which it was asked.
pub fn later(f: impl FnOnce(MainThreadMarker) + Send + 'static) {
    if runs() { DispatchQueue::main().exec_async(move || f(MainThreadMarker::new().expect("the main queue"))) }
}
