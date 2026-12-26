//! Films the dot becoming the window, see windows/menu.rs. Only Windows has the desktop nobody sees that it needs.
//! cargo run -p dive --example menu -- <folder>
#[cfg(windows)]
#[path = "windows/menu.rs"]
mod menu;

fn main() {
    #[cfg(windows)]
    menu::main();
    #[cfg(not(windows))]
    eprintln!("This needs a desktop of Windows.");
}
