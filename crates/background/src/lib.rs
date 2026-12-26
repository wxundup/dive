//! Background mode: hands a whole task to a strong model that works alone, silently, while the user goes on using the PC.
//!
//! Each job is one real Claude Code program that stays open, so more can be said while it works. It reads, searches the web, writes files, runs scripts and
//! reads windows through dive_desk::controls. It never gets the mouse, the keyboard or the focus.
#[macro_use]
mod text;
#[cfg_attr(windows, path = "cage_win.rs")]
#[cfg_attr(target_os = "macos", path = "cage_mac.rs")]
mod cage;
pub mod finder;
mod gate;
mod known;
mod jobs;
#[cfg_attr(windows, path = "place_win.rs")]
#[cfg_attr(target_os = "macos", path = "place_mac.rs")]
mod paths;
mod place;
#[cfg(windows)]
mod powershell;
mod private;
#[cfg(windows)]
mod script;
#[cfg(target_os = "macos")]
mod shell;
mod tools;
mod web;

pub use gate::{ALWAYS_ASK, CLOSED, HIDDEN, REFUSED, SCRIPT, SECRET, SHELL, Stop, asked_for, gate};
pub use jobs::{AT_ONCE, Job, Jobs, OFTEN, SILENT, Setup, Step, THINKS, TIERS, documents, judge_address, name_of, plain, said, tidy};
pub use place::{Places, expanduser, expandvars, ext, inside, isabs, join, normcase, normpath, place, realpath, short, shown, split, splitroot};
#[cfg(windows)]
pub use script::{end_reader, parse};
pub use text::Rule;
pub use tools::Web;
pub use web::{Url, public, urlsplit};
