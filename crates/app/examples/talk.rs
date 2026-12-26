//! Takes pictures of a typed conversation, see windows/talk.rs. Only Windows has the desktop nobody sees that it needs.
//! cargo run --release -p dive --example talk -- <folder for the pictures> ["a sentence" ...]
#[cfg(windows)]
#[path = "windows/talk.rs"]
mod talk;

fn main() {
    #[cfg(windows)]
    talk::main();
    #[cfg(not(windows))]
    eprintln!("This needs a desktop of Windows.");
}
