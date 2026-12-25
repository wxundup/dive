//! Keeps the OpenRouter key in the Windows Credential Manager or the Keychain of the Mac, never in Dive's files.
use std::time::Duration;

use crate::http;
#[cfg(target_os = "macos")]
pub use crate::sys::pretend;
pub use crate::sys::{load_as, remove_as, save_as};


pub const NAME: &str = "Dive OpenRouter";

pub fn load() -> String {
    load_as(NAME)
}
pub fn save(key: &str) -> dive_types::Result {
    save_as(NAME, key)
}
pub fn remove() {
    remove_as(NAME)
}

/// Asks OpenRouter whether it knows this key. Returns what is wrong, or None.
pub fn check(key: &str) -> Option<String> {
    check_at("https://openrouter.ai/api/v1/key", key)
}

pub fn check_at(url: &str, key: &str) -> Option<String> {
    if key.is_empty() || !key.chars().all(|c| c.is_ascii_graphic()) {
        return Some("That is not an OpenRouter key".into());
    }
    match http::fetch("GET", url, &[("Authorization", format!("Bearer {key}")), ("Connection", "close".into())], b"", Duration::from_secs(10)) {
        Ok((200..300, _)) => None,
        Ok((401 | 403, _)) => Some("OpenRouter does not know this key".into()),
        Ok((code, _)) => Some(format!("OpenRouter could not check the key ({code}). Try again")),
        Err(_) => Some("OpenRouter could not be reached. Try again".into()),
    }
}
