//! Keeps the OpenRouter key in Windows Credential Manager, never in Dive's files.
use std::time::Duration;

use windows::Win32::Security::Credentials::{CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC, CREDENTIALW, CredDeleteW, CredFree, CredReadW, CredWriteW};
use windows::core::{PCWSTR, PWSTR};

use crate::{http, wide};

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

/// The same under another name, so that tests never touch the real key.
pub fn load_as(name: &str) -> String {
    let name = wide(name);
    let mut found: *mut CREDENTIALW = std::ptr::null_mut();
    // Windows hands out a credential that lives until CredFree, and the blob is read before that.
    unsafe {
        if CredReadW(PCWSTR(name.as_ptr()), CRED_TYPE_GENERIC, None, &mut found).is_err() || found.is_null() {
            return String::new();
        }
        let c = &*found;
        let bytes = if c.CredentialBlob.is_null() { &[][..] } else { std::slice::from_raw_parts(c.CredentialBlob, c.CredentialBlobSize as usize) };
        let units: Vec<u16> = bytes.as_chunks::<2>().0.iter().map(|b| u16::from_le_bytes([b[0], b[1]])).collect();
        CredFree(found as *const _);
        String::from_utf16(&units).unwrap_or_default()
    }
}

pub fn save_as(name: &str, key: &str) -> dive_types::Result {
    let (mut name, mut user) = (wide(name), wide("openrouter"));
    let mut blob: Vec<u8> = key.encode_utf16().flat_map(u16::to_le_bytes).collect();
    let c = CREDENTIALW {
        Type: CRED_TYPE_GENERIC,
        TargetName: PWSTR(name.as_mut_ptr()),
        UserName: PWSTR(user.as_mut_ptr()),
        CredentialBlobSize: blob.len() as u32,
        CredentialBlob: blob.as_mut_ptr(),
        Persist: CRED_PERSIST_LOCAL_MACHINE,
        ..Default::default()
    };
    unsafe { CredWriteW(&c, 0) }.or_else(|e| dive_types::failed(format!("Windows could not keep the key ({})", e.message())))
}

pub fn remove_as(name: &str) {
    let name = wide(name);
    let _ = unsafe { CredDeleteW(PCWSTR(name.as_ptr()), CRED_TYPE_GENERIC, None) }; // there may have been none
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
