//! Decides what was meant for Dive, when a sentence is over, what corrects what, what waits for a yes, and what the interface is told.
//! `Core` is one struct in five files: core (what is shown, settings, accounts, research), hear (sentences), run (commands, memory), ask (may I do this?),
//! and quiet.rs beside it for the work in the background.
mod access;
mod ask;
pub mod clock;
pub mod core;
pub mod field;
pub mod files;
pub mod hear;
pub mod keys;
pub mod mind;
pub mod pc;
pub mod quiet;
mod run;
mod typing;

pub use access::{HOLDS, PATIENCE, patient};
pub use crate::core::{Core, Options};
pub use clock::Clock;
pub use mind::{Hearing, Mind, Work};
pub use pc::Pc;
