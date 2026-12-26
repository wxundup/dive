//! Films the whole of Dive at work, see windows/film.rs. Only Windows has the desktop nobody sees that it needs.
//! cargo run --release -p dive --example film -- <film.mp4> [film, writes, marks, things or messages] [frames a second]
#[cfg(windows)]
#[path = "windows/film.rs"]
mod film;

fn main() {
    #[cfg(windows)]
    film::main();
    #[cfg(not(windows))]
    eprintln!("This needs a desktop of Windows.");
}
