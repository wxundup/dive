//! macOS lets a program listen to the keys as they pass. It needs the permission for that, and hears nothing while a password is typed.
use std::sync::atomic::Ordering::Relaxed;

use dive_mac::keys::{KEYBOARD, Key, Tap};

use super::{OnKey, THEIRS, types_nothing};

pub use dive_mac::keys::held as down;

/// Listens until it is dropped.
pub struct Keys { _tap: Tap }
impl Keys {
    /// None as long as macOS does not allow it. It is not asked for here, see allowed.rs.
    pub fn listen(f: OnKey) -> Option<Self> {
        if !dive_mac::allowed::control() { return None }
        let heard = move || -> dive_mac::keys::Heard {
            Box::new(move |kind, event| {
                // what Dive presses itself is no yes to a question, and does not open its ears
                if let Some(k) = Key::of(kind, event).filter(|k| !k.ours) {
                    let theirs = k.down && !k.made && !types_nothing(k.number);
                    if theirs { THEIRS.fetch_add(1, Relaxed); }
                    // 0xFF: a key without a number, which still writes something
                    f(if k.number == 0 { 0xFF } else { k.number }, k.down, theirs);
                }
                true
            })
        };
        Some(Self { _tap: Tap::new(KEYBOARD, false, heard, || ())? })
    }
}
