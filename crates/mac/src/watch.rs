//! Tells when another app comes to the front, a window gets another title or the keyboard goes somewhere else, so nobody has to look again and again.
use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use std::ptr::NonNull;
use std::time::{Duration, Instant};

use objc2_application_services::{AXError, AXObserver, AXUIElement};
use objc2_core_foundation::{CFRetained, CFRunLoop, CFRunLoopRunResult, CFString, CFType, kCFRunLoopDefaultMode};

use crate::windows;

/// What the app in front tells about by itself.
const NEWS: [&str; 4] = ["AXFocusedWindowChanged", "AXFocusedUIElementChanged", "AXTitleChanged", "AXWindowCreated"];
/// No program may hear from macOS which app is in front without a main loop. Asking for it takes a thirtieth of a millisecond.
const LOOKS: Duration = Duration::from_millis(40);

unsafe extern "C-unwind" fn came(_: NonNull<AXObserver>, from: NonNull<AXUIElement>, what: NonNull<CFString>, changed: *mut c_void) {
    // SAFETY: the app and its news live for this call, and `changed` for as long as the observer.
    let (from, what, changed) = unsafe { (from.as_ref(), what.as_ref(), &*changed.cast::<Cell<bool>>()) };
    if what.to_string() == "AXTitleChanged" { // only of windows, not of every control in them
        let mut role: *const CFType = std::ptr::null();
        if unsafe { from.copy_attribute_value(&CFString::from_str("AXRole"), NonNull::from(&mut role)) } != AXError::Success { return }
        let Some(role) = NonNull::new(role.cast_mut()).map(|r| unsafe { CFRetained::from_raw(r) }) else { return };
        if role.downcast_ref::<CFString>().is_none_or(|r| r.to_string() != "AXWindow") { return }
    }
    changed.set(true);
}

/// It belongs to the thread that made it, which hears of all this while it waits.
pub struct Watch { app: Cell<i32>, hears: RefCell<Option<CFRetained<AXObserver>>>, changed: Box<Cell<bool>> }
impl Watch {
    pub fn new() -> Self {
        let new = Self { app: Cell::new(0), hears: RefCell::new(None), changed: Box::default() };
        new.listen(windows::active());
        new
    }
    fn listen(&self, pid: i32) {
        self.app.set(pid);
        self.quiet();
        if pid == 0 || pid == std::process::id() as i32 || !crate::allowed::control() { return }
        // SAFETY: `changed` has a place of its own that outlives the observer, and the observer is taken off this thread before it goes.
        unsafe {
            let mut made = std::ptr::null_mut();
            if AXObserver::create(pid, Some(came), NonNull::from(&mut made)) != AXError::Success { return }
            let Some(made) = NonNull::new(made).map(|m| CFRetained::from_raw(m)) else { return };
            let app = AXUIElement::new_application(pid);
            app.set_messaging_timeout(0.3);
            for n in NEWS { made.add_notification(&app, &CFString::from_str(n), std::ptr::from_ref(&*self.changed).cast_mut().cast()); }
            if let Some(run) = CFRunLoop::current() { run.add_source(Some(&made.run_loop_source()), kCFRunLoopDefaultMode) }
            *self.hears.borrow_mut() = Some(made);
        }
    }
    fn quiet(&self) {
        // SAFETY: only the thread that made it can get here.
        if let Some(o) = self.hears.borrow_mut().take() { unsafe { if let Some(run) = CFRunLoop::current() { run.remove_source(Some(&o.run_loop_source()), kCFRunLoopDefaultMode) } } }
    }
    /// Returns as soon as something changed, or after this many seconds.
    pub fn wait(&self, seconds: f64) {
        let end = Instant::now() + Duration::from_secs_f64(seconds.max(0.0));
        loop {
            let now = windows::active();
            if now != self.app.get() { self.listen(now); self.changed.set(false); return }
            let left = end.saturating_duration_since(Instant::now());
            if self.changed.take() || left.is_zero() { return }
            let nap = left.min(LOOKS);
            // SAFETY: a constant of the framework.
            let how = CFRunLoop::run_in_mode(unsafe { kCFRunLoopDefaultMode }, nap.as_secs_f64(), true);
            if how == CFRunLoopRunResult::Finished { std::thread::sleep(nap) } // there is nothing to listen to
        }
    }
}
impl Default for Watch { fn default() -> Self { Self::new() } }
impl Drop for Watch { fn drop(&mut self) { self.quiet() } }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn it_waits_no_longer_than_it_is_told() {
        let (w, begun) = (Watch::new(), Instant::now());
        w.wait(0.0);
        assert!(begun.elapsed() < Duration::from_millis(300));
        let begun = Instant::now();
        w.wait(0.1);
        assert!(begun.elapsed() < Duration::from_millis(400), "{:?}", begun.elapsed());
    }
}
