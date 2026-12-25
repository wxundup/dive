//! What macOS keeps from a program until the user allows it. Windows has nothing of the kind but the microphone, which the ears look after.
use dive_types::Value;

/// {"control", "screen", "microphone"}: whether each is allowed. Null where nobody has to allow anything.
#[cfg(not(target_os = "macos"))]
pub fn now() -> Value { Value::Null }
#[cfg(target_os = "macos")]
pub fn now() -> Value {
    use dive_mac::allowed::{control, microphone, screen};
    dive_types::json!({"control": control(), "screen": screen(), "microphone": microphone() == Some(true)})
}

/// Asks for one of them. macOS shows its own question only the first time and never says whether it did, so the page of the settings opens as well.
#[cfg(not(target_os = "macos"))]
pub fn ask(_: &str) {}
#[cfg(target_os = "macos")]
pub fn ask(what: &str) {
    use dive_mac::allowed::*;
    match what {
        "control" => if !ask_control() { open_settings(What::Control) },
        "screen" => if !ask_screen() { open_settings(What::Screen) },
        "microphone" => match microphone() {
            None => { std::thread::spawn(ask_microphone); }
            Some(false) => open_settings(What::Microphone),
            Some(true) => {}
        },
        _ => {}
    }
}

/// Whether something in there still waits for a yes.
pub fn missing(allowed: &Value) -> bool { allowed.as_object().is_some_and(|a| a.values().any(|v| v == false)) }
