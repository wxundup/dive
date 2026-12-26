//! What every part of Dive needs on a Mac: the main thread, the screens and windows, and what the user has allowed.
//! Places are points with the origin at the top left of the main screen, as the mouse and the accessibility of macOS count them. Dive calls them pixels. A picture of the screen has more.
#![cfg(target_os = "macos")]
pub mod allowed;
pub mod cost;
pub mod groups;
pub mod keys;
pub mod main_thread;
pub mod screens;
pub mod sound;
pub mod watch;
pub mod windows;

pub use main_thread::{later, on_main};
