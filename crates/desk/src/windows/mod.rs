//! The Windows side of what both systems share.
pub mod bench;
pub mod beside;
pub mod browser;
pub mod clipboard;
pub mod controls;
pub mod everything;
pub mod feed;
pub mod hands;
pub mod papers;
pub mod screen;
pub mod shell;
pub mod sight;

/// Why the system did not do something.
pub type Fail = windows::core::Error;
