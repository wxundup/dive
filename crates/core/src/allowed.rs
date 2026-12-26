//! What macOS keeps from a program until the user allows it. Windows has nothing of the kind but the microphone, which the ears look after.
use dive_types::Value;
#[cfg(target_os = "macos")]
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};

/// They have allowed Dive to see the screen, and it needs a new start for that.
#[cfg(target_os = "macos")]
static SEES: AtomicBool = AtomicBool::new(false);

/// {"control", "screen", "microphone"}: whether each is allowed. Null where nobody has to allow anything.
#[cfg(not(target_os = "macos"))]
pub fn now() -> Value { Value::Null }
#[cfg(target_os = "macos")]
pub fn now() -> Value {
    use dive_mac::allowed::{control, microphone, screen};
    dive_types::json!({"control": control(), "screen": screen() || SEES.load(SeqCst), "microphone": microphone() == Some(true)})
}

/// Asks for one of them. macOS shows its own question only the first time and never says whether it did, so the page of the settings opens as well.
#[cfg(not(target_os = "macos"))]
pub fn ask(_: &str) {}
#[cfg(target_os = "macos")]
pub fn ask(what: &str) {
    use dive_mac::allowed::*;
    match what {
        "control" => {
            if !control() { starts_afresh(what, What::Control) }
            if !ask_control() { open_settings(What::Control) }
        }
        "screen" => {
            if !screen() {
                // a yes from just now has to stay
                if screen_after_restart() { return SEES.store(true, SeqCst) }
                starts_afresh(what, What::Screen);
            }
            if !ask_screen() { open_settings(What::Screen) }
        }
        "microphone" => match microphone() {
            None => { std::thread::spawn(ask_microphone); }
            Some(false) => open_settings(What::Microphone),
            Some(true) => {}
        },
        _ => {}
    }
}

/// macOS holds a yes against the signature of the build that got it. For another build the switch still shows on and does not count, and neither switching it off and on nor a restart helps.
/// Only a fresh entry does. So the first time a build asks, the one that is there goes.
#[cfg(target_os = "macos")]
fn starts_afresh(name: &str, what: dive_mac::allowed::What) {
    let Some(build) = dive_mac::allowed::build() else { return };
    if first_time(&dive_types::home().join("data").join("asked.json"), name, &build) { dive_mac::allowed::forget(what) }
}
/// Whether this build has not asked for it yet. Only true once that is written down, because a second time would take away what they have just allowed.
#[cfg(any(target_os = "macos", test))]
fn first_time(file: &std::path::Path, name: &str, build: &str) -> bool {
    let mut asked = crate::files::read_json(file).filter(Value::is_object).unwrap_or_else(|| dive_types::json!({}));
    if asked[name] == build { return false }
    asked[name] = build.into();
    crate::files::write_json(file, &asked).is_ok()
}

/// Whether something in there still waits for a yes.
pub fn missing(allowed: &Value) -> bool { allowed.as_object().is_some_and(|a| a.values().any(|v| v == false)) }

#[cfg(test)]
mod tests {
    use super::first_time;

    #[test]
    fn an_old_entry_goes_once_for_each_build() {
        let folder = std::env::temp_dir().join(format!("dive-asked-{}", std::process::id()));
        let file = folder.join("asked.json");
        assert!(first_time(&file, "control", "aa") && first_time(&file, "screen", "aa"));
        assert!(!first_time(&file, "control", "aa") && !first_time(&file, "screen", "aa"), "what they have just allowed stays");
        assert!(first_time(&file, "control", "bb") && !first_time(&file, "control", "bb"), "the next build asks anew");
        std::fs::write(&file, "[broken").unwrap();
        assert!(first_time(&file, "control", "bb") && !first_time(&file, "control", "bb"));
        std::fs::remove_dir_all(&folder).unwrap();
        std::fs::write(&folder, "").unwrap();
        assert!(!first_time(&file, "control", "cc"), "it could not be written down, so nothing is taken away");
        std::fs::remove_file(&folder).unwrap();
    }
}
