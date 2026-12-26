//! What Dive sees of this PC and does on it: the screen and the controls in it, the mouse, the keyboard, windows and apps, words found by sight,
//! whiteboards, and the commands Dive makes for itself.
#[cfg(windows)]
#[path = "windows/mod.rs"]
mod os;
#[cfg(target_os = "macos")]
#[path = "mac/mod.rs"]
mod os;

#[cfg_attr(windows, path = "windows/apart.rs")]
#[cfg_attr(target_os = "macos", path = "mac/apart.rs")]
pub mod apart;
pub mod bench;
pub mod beside;
pub mod browser;
pub mod canvas;
pub mod commands;
pub mod controls;
pub mod everything;
pub mod hands;
#[cfg_attr(windows, path = "windows/light.rs")]
#[cfg_attr(target_os = "macos", path = "mac/light.rs")]
pub mod light;
#[cfg_attr(windows, path = "windows/loan.rs")]
#[cfg_attr(target_os = "macos", path = "mac/loan.rs")]
pub mod loan;
#[cfg_attr(windows, path = "windows/logon.rs")]
#[cfg_attr(target_os = "macos", path = "mac/logon.rs")]
pub mod logon;
pub mod made;
pub mod mcp;
pub mod page;
pub mod papers;
pub mod screen;
pub mod sight;
pub mod text;
#[cfg_attr(windows, path = "windows/win.rs")]
#[cfg_attr(target_os = "macos", path = "mac/win.rs")]
pub mod win;

/// Real pixels on every screen, whatever its scaling. Has to come before the first window and the first look: call it at the start of main().
/// A Mac counts in points everywhere.
pub fn dpi_aware() {
    #[cfg(windows)]
    {
    use windows::Win32::UI::HiDpi::*;
    // it fails when the manifest or an earlier call has set it already
    unsafe { let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2); }
    }
}
