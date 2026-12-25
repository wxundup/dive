//! Background mode: hands a whole task to a strong model that works alone, silently, while the user goes on using the PC.
//!
//! Each job is one real Claude Code program that stays open, so more can be said while it works. It reads, searches the web, writes files, runs PowerShell and
//! reads windows through dive_desk::controls. It never gets the mouse, the keyboard or the focus.
#[macro_use]
mod text;
pub mod finder;
mod gate;
mod known;
mod jobs;
mod place;
mod private;
mod script;
mod tools;
mod web;

pub use gate::{ALWAYS_ASK, CLOSED, HIDDEN, REFUSED, SCRIPT, SECRET, Stop, asked_for, gate};
pub use jobs::{AT_ONCE, Job, Jobs, OFTEN, SILENT, Setup, Step, THINKS, TIERS, documents, judge_address, name_of, plain, said, tidy};
pub use place::{Places, expanduser, expandvars, ext, inside, isabs, join, normcase, normpath, place, realpath, short, shown, split, splitroot};
pub use script::{end_reader, parse};
pub use text::Rule;
pub use tools::Web;
pub use web::{Url, public, urlsplit};
