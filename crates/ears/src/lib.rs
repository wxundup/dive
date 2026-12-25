//! Dive's ears: the microphone, speech to text, and when a sentence is over. Everything runs on this computer.
#[cfg_attr(target_os = "macos", path = "call_mac.rs")]
pub mod call;
pub mod ears;
pub mod get_models;
pub mod mic;
pub mod nano;
pub mod speech;
#[cfg_attr(windows, path = "win.rs")]
#[cfg_attr(target_os = "macos", path = "mac.rs")]
mod sys;
pub mod turn;
pub mod voice;

pub use ears::{Calls, Ears};
