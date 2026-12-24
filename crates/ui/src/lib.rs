//! What is seen of Dive: Pip at the top of the screen, the bar that grows out from under it, the panel with history and settings, and the tray icon.
//! Drawn straight on the graphics card, only when something changed or moves.
pub mod acts;
pub mod app;
pub mod bar;
pub mod boxes;
pub mod card;
pub mod chart;
pub mod field;
pub mod fur;
pub mod icons;
pub mod paint;
pub mod panel;
pub mod pip;
pub mod reader;
pub mod shape;
pub mod stage;
pub mod state;
pub mod tray;

pub use shape::{Options, Seen, Ui};
