//! Dive's own window with history and settings, the handle that the shape on the screen is clicked and carried with, and the icon next to the clock.
//! The window is drawn straight on the graphics card, only when something changed or moves. While it is closed nothing of it is there.
pub mod app;
pub mod boxes;
pub mod clock;
pub mod field;
pub mod hold;
pub mod icons;
pub mod morph;
pub mod paint;
pub mod panel;
pub mod reader;
pub mod setup;
pub mod stage;
pub mod state;
pub mod tray;
pub mod window;

pub use window::{Dot, Options, Seen, Ui};
