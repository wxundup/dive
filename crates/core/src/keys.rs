//! The talk key and Escape, wherever they are pressed. The system tells about each key after it went where it belongs, so this cannot slow typing down as a keyboard hook would,
//! and between two keys nothing runs. Python asked for the state of both keys a hundred times a second.
use std::sync::atomic::AtomicU64;

#[cfg_attr(windows, path = "keys_win.rs")]
#[cfg_attr(target_os = "macos", path = "keys_mac.rs")]
mod os;
pub use os::*;

/// Letters and signs that came from a keyboard, not from a program such as Dive.
pub static THEIRS: AtomicU64 = AtomicU64::new(0);

/// Hears (key code, whether it is down). It holds nobody up, so it has to return at once.
/// The key, whether it went down, and whether it was typed by hand: a letter or the like, on a real keyboard.
pub type OnKey = Box<dyn Fn(u16, bool, bool) + Send>;

/// Whether this key only does something together with others, or is one for sound and the like.
fn types_nothing(vk: u16) -> bool { matches!(vk, 0x10..=0x14 | 0x5B..=0x5D | 0xA0..=0xB7 | 0xE8) }
