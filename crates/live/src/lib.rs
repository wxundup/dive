//! Whole conversations with a real model against pretend desktops, judged by code. Run with
//! `cargo run --release -p dive-live -- <suite> ...`.
#[cfg(windows)]
pub mod access;
pub mod answers;
pub mod co;
pub mod co_cases;
pub mod draw;
pub mod ev;
pub mod pretend;
pub mod util;
pub mod games;
pub mod pyrandom;
#[cfg(windows)]
pub mod quiz;
pub mod reflexes;
#[cfg(windows)]
mod endings;
pub mod listening;
pub mod remembering;
#[cfg(windows)]
pub mod background_real;
#[cfg(windows)]
pub mod practice;
pub mod coherence;
pub mod everyday;
pub mod session;
pub mod talking;
pub mod listening_talk;
#[cfg(windows)]
pub mod waiting;
pub mod hearing;
pub mod spoken;
pub mod lists;
pub mod facts;
pub mod ordered;
pub mod whom;
pub mod work;
pub mod sim;
pub mod writing;
