//! The Mac side of what both systems share.
pub mod ax;
pub mod bench;
pub mod beside;
pub mod browser;
pub mod clipboard;
pub mod controls;
pub mod everything;
pub mod hands;
pub mod keys;
pub mod papers;
pub mod pictures;
pub mod screen;
pub mod shell;
pub mod sight;

/// Why the system did not do something.
pub use ax::Fail;
