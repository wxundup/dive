//! Dive's own window with history and settings, the handle that the shape on the screen is clicked and carried with, and the icon next to the clock.
//! The window is drawn straight on the graphics card, only when something changed or moves. While it is closed nothing of it is there.
pub mod app;
pub mod boxes;
pub mod clock;
pub mod field;
#[cfg(windows)]
pub mod hold;
pub mod icons;
pub mod paint;
pub mod panel;
pub mod reader;
pub mod stage;
pub mod state;
#[cfg(windows)]
pub mod tray;
#[cfg(windows)]
pub mod window;

#[cfg(windows)]
pub use window::{Dot, Options, Seen, Ui};
