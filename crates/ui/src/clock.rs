//! Times and days, written the way this computer writes them.
#[cfg_attr(windows, path = "clock/win.rs")]
#[cfg_attr(target_os = "macos", path = "clock/mac.rs")]
mod sys;
use sys::Moment;

/// The time of day alone, and the day it is on: "Today", "Yesterday", "Tuesday", "3 December". secs: since 1970.
pub(crate) fn when(secs: f64) -> (String, String) {
    let Some(m) = Moment::of(secs) else { return Default::default() };
    let day = match m.gone() {
        0 => "Today".into(),
        1 => "Yesterday".into(),
        2..=6 => m.weekday(),
        _ => m.date(),
    };
    (m.time(), day)
}
/// A time as this computer writes it, "3:45 PM", with the day in front when it is not today.
pub fn clock(secs: f64) -> String {
    Moment::of(secs).map_or(String::new(), |m| if m.today() { m.time() } else { format!("{} {}", m.short(), m.time()) })
}
