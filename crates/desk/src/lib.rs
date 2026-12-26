//! What Dive sees of this PC and does on it: the screen and the controls in it, the mouse, the keyboard, windows and apps, words found by sight,
//! whiteboards, and the commands Dive makes for itself.
#[cfg(windows)]
#[path = "windows/mod.rs"]
mod os;
#[cfg(target_os = "macos")]
#[path = "mac/mod.rs"]
mod os;

pub mod apart;
pub mod bench;
pub mod beside;
pub mod browser;
pub mod canvas;
pub mod commands;
pub mod controls;
pub mod everything;
pub mod hands;
pub mod light;
pub mod loan;
pub mod logon;
pub mod made;
pub mod mcp;
pub mod page;
pub mod papers;
pub mod screen;
pub mod sight;
pub mod text;
pub mod win;

/// Real pixels on every screen, whatever its scaling. Has to come before the first window and the first look: call it at the start of main().
pub fn dpi_aware() {
    use windows::Win32::UI::HiDpi::*;
    // it fails when the manifest or an earlier call has set it already
    unsafe { let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2); }
}
