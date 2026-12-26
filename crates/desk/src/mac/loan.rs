//! For the moment in which Dive uses the keyboard of a program that they are using too, such as another window of their browser: what they type meanwhile waits and goes to
//! their window right after. Nothing of this is there between two steps.
use crate::hands;
use dive_mac::keys::{KEYBOARD, Key, LATE, Tap};
use objc2_core_foundation::CFRetained;
use objc2_core_graphics::{CGEvent, CGEventField, CGEventTapLocation};
use parking_lot::Mutex;
use std::sync::Arc;
use std::time::Duration;

/// No step takes longer. If one does, they get their keyboard back anyway.
const LIMIT: Duration = Duration::from_millis(2000);

#[derive(Default)]
struct Kept(Vec<CFRetained<CGEvent>>);
// SAFETY: a copy of an event belongs to whoever has it, and it is behind a lock.
unsafe impl Send for Kept {}

/// What they type waits for as long as this lives.
pub struct Keys(Arc<Mutex<Option<Tap>>>);
impl Keys {
    /// typed is told at each key they press. None when macOS does not allow it: then a key goes wherever the keyboard is.
    pub fn hold(theirs: isize, typed: impl Fn() + Send + 'static) -> Option<Self> {
        let kept = Arc::new(Mutex::new(Kept::default()));
        let to = kept.clone();
        let tap = Tap::new(KEYBOARD, true, move || Box::new(move |kind, e| {
            let Some(k) = Key::of(kind, e).filter(|k| !k.ours && !k.late) else { return true };
            let Some(copy) = CGEvent::new_copy(Some(e)) else { return true };
            to.lock().0.push(copy);
            if !k.made { typed() }
            false
        }), move || loop {
            let all = std::mem::take(&mut kept.lock().0);
            if all.is_empty() { break }
            for e in &all {
                CGEvent::set_integer_value_field(Some(e), CGEventField::EventSourceUserData, LATE); // so that they do not wait again
                CGEvent::post(CGEventTapLocation::SessionEventTap, Some(e));
            }
        })?;
        let held = Arc::new(Mutex::new(Some(tap)));
        let late = Arc::downgrade(&held);
        let _ = std::thread::Builder::new().name("loan".into()).spawn(move || {
            std::thread::sleep(LIMIT);
            if let Some(tap) = late.upgrade().and_then(|h| h.lock().take()) { hands::to_front(theirs); drop(tap) }
        });
        Some(Self(held))
    }
}
impl Drop for Keys {
    fn drop(&mut self) { drop(self.0.lock().take()) }
}
/// On Windows their window has to be kept above another one of the same program. Here the keyboard of a program moves without its windows.
pub struct Above;
impl Above {
    pub fn keep(_theirs: isize) -> Option<Self> { None }
    pub fn behind(self, _front: isize) {}
}
impl Drop for Above { fn drop(&mut self) {} } // as with Quiet
