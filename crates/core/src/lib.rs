//! Decides what was meant for Dive, when a sentence is over, what corrects what, what waits for a yes, and what the interface is told.
//! `Core` is one struct in nine files: core (what is shown, settings, accounts, research), hear (sentences), run (commands, memory), ask (may I do
//! this?), ends (whose work "stop" is about), access and typing (working the PC by voice alone, and dictation), written (its words on the screen), and beside it quiet.rs for the work in the
//! background and post for looking after their messages.
mod access;
pub mod agents;
mod allowed;
mod ask;
mod ends;
pub mod clock;
pub mod core;
pub mod field;
pub mod files;
pub mod fonts;
pub mod hear;
pub mod keys;
pub mod meter;
pub mod mind;
pub mod pc;
pub mod post;
pub mod quiet;
mod run;
pub mod side;
mod own;
mod times;
mod typing;
pub mod written;

pub use access::{HOLDS, PATIENCE, patient};
pub use crate::core::{Core, ForWhom, Options, for_whom};
pub use clock::Clock;
pub use dive_agent::Brains;
/// what Options::on_cue is given
pub use dive_glass::cues::Cue;
pub use mind::{Hearing, Mind, Work};
pub use pc::Pc;
pub use side::Sides;
