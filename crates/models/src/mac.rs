//! What the conversations need from a Mac: a place for secrets, a check of signatures, the browser, and programs that end together.
use std::os::unix::process::CommandExt;
use std::path::PathBuf;
use std::process::{Child, Command};

use chacha20poly1305::aead::{Aead, KeyInit};
use chacha20poly1305::{ChaCha20Poly1305, Key, Nonce};
use core_foundation::base::TCFType;
use core_foundation::data::CFData;
use core_foundation::dictionary::CFDictionary;
use core_foundation::string::CFString;
use dive_types::{Result, failed};
use rand::RngCore;
use security_framework::key::{Algorithm, SecKey};
use security_framework_sys::item::{kSecAttrKeyClass, kSecAttrKeyClassPublic, kSecAttrKeyType, kSecAttrKeyTypeRSA};
use security_framework_sys::key::SecKeyCreateWithData;

pub const NAME: &str = "macOS";

fn home() -> PathBuf { std::env::home_dir().unwrap_or_default() }

/// Where the files of this user are that belong to this Mac.
pub fn private_folder() -> PathBuf { home().join("Library/Application Support/Dive") }

pub fn claude(which: &dyn Fn(&str) -> Option<PathBuf>) -> Option<PathBuf> { which("claude") }
/// Where Claude Code puts itself when the PATH does not say so. A program started from the Finder has a PATH with nothing of the user's in it.
pub fn usual_places() -> Vec<PathBuf> {
    let home = home();
    [".local/bin", ".claude/local", ".npm-global/bin", ".volta/bin", ".bun/bin"].iter().map(|p| home.join(p)).chain(["/opt/homebrew/bin", "/usr/local/bin"].map(PathBuf::from)).collect()
}
/// Its own group, so that everything it starts can be ended with it. When Dive itself is killed, Claude Code sees its input close and ends, which is at once here, where it has no tools.
pub fn apart(c: &mut Command) { c.process_group(0); }

pub fn local() -> (u16, u16, u16, u32) {
    let mut t: libc::tm = unsafe { std::mem::zeroed() };
    unsafe {
        let now = libc::time(std::ptr::null_mut());
        libc::localtime_r(&now, &mut t);
    }
    ((t.tm_year + 1900) as u16, t.tm_mon as u16 + 1, t.tm_mday as u16, t.tm_hour as u32 * 3600 + t.tm_min as u32 * 60 + t.tm_sec as u32)
}

/// Whether `signature` is RS256 over `signed` by the key with modulus n and exponent e, checked by the Mac.
pub fn rs256(n: &[u8], e: &[u8], signed: &[u8], signature: &[u8]) -> bool {
    let n: Vec<u8> = n.iter().copied().skip_while(|b| *b == 0).collect();
    if n.len() < 256 || n.len() > 1024 || e.is_empty() || e.len() > 8 {
        return false;
    }
    let der = der(0x30, &[number(&n), number(e)].concat()); // RSAPublicKey of PKCS #1
    let key = unsafe {
        let what = CFDictionary::from_CFType_pairs(&[
            (CFString::wrap_under_get_rule(kSecAttrKeyType), CFString::wrap_under_get_rule(kSecAttrKeyTypeRSA)),
            (CFString::wrap_under_get_rule(kSecAttrKeyClass), CFString::wrap_under_get_rule(kSecAttrKeyClassPublic)),
        ]);
        let key = SecKeyCreateWithData(CFData::from_buffer(&der).as_concrete_TypeRef(), what.as_concrete_TypeRef(), std::ptr::null_mut());
        if key.is_null() {
            return false;
        }
        SecKey::wrap_under_create_rule(key)
    };
    key.verify_signature(Algorithm::RSASignatureMessagePKCS1v15SHA256, signed, signature).unwrap_or(false)
}
fn der(tag: u8, inside: &[u8]) -> Vec<u8> {
    let long = inside.len().to_be_bytes();
    let long = &long[long.iter().position(|b| *b != 0).unwrap_or(long.len() - 1)..];
    let mut out = vec![tag];
    if inside.len() > 127 {
        out.push(0x80 | long.len() as u8);
    }
    out.extend_from_slice(long);
    out.extend_from_slice(inside);
    out
}
fn number(x: &[u8]) -> Vec<u8> {
    let sign = if x[0] > 127 { &[0u8][..] } else { &[] }; // or it would be read as below zero
    der(2, &[sign, x].concat())
}

/// Opens an address in the person's browser.
pub fn open_browser(url: &str) -> bool {
    let web = url.get(..8).is_some_and(|s| s.eq_ignore_ascii_case("https://")) || url.get(..7).is_some_and(|s| s.eq_ignore_ascii_case("http://"));
    web && Command::new("/usr/bin/open").arg(url).status().is_ok_and(|s| s.success())
}

// --- the Keychain ---
const WHO: &str = "Dive";
/// Tests keep their secrets here, so they never touch or ask for the real Keychain.
static PRETEND: parking_lot::Mutex<Option<std::collections::HashMap<String, Vec<u8>>>> = parking_lot::Mutex::new(None);
pub fn pretend() { PRETEND.lock().get_or_insert_default(); }

fn read(name: &str) -> Option<Vec<u8>> {
    if let Some(kept) = &*PRETEND.lock() {
        return kept.get(name).cloned();
    }
    security_framework::passwords::get_generic_password(name, WHO).ok()
}
fn write(name: &str, secret: &[u8]) -> Result {
    if let Some(kept) = &mut *PRETEND.lock() {
        kept.insert(name.into(), secret.into());
        return Ok(());
    }
    security_framework::passwords::set_generic_password(name, WHO, secret).or_else(|e| failed(format!("The Keychain could not keep it ({e})")))
}
/// The same under another name, so that tests never touch the real key.
pub fn load_as(name: &str) -> String { read(name).and_then(|b| String::from_utf8(b).ok()).unwrap_or_default() }
pub fn save_as(name: &str, key: &str) -> Result { write(name, key.as_bytes()) }
pub fn remove_as(name: &str) {
    if let Some(kept) = &mut *PRETEND.lock() {
        kept.remove(name);
        return;
    }
    let _ = security_framework::passwords::delete_generic_password(name, WHO); // there may have been none
}

/// Encrypted for this user: the key is in the Keychain, and the file holds a nonce and what it hides.
pub fn seal(data: &[u8]) -> Option<Vec<u8>> {
    let mut nonce = [0u8; 12];
    rand::rng().fill_bytes(&mut nonce);
    let hidden = cipher(true)?.encrypt(&Nonce::from(nonce), data).ok()?;
    Some([&nonce[..], &hidden].concat())
}
pub fn unseal(data: &[u8]) -> Option<Vec<u8>> {
    let (nonce, hidden) = data.split_first_chunk::<12>()?;
    cipher(false)?.decrypt(&Nonce::from(*nonce), hidden).ok()
}
fn cipher(new: bool) -> Option<ChaCha20Poly1305> {
    const SEAL: &str = "Dive sign-in";
    let key: [u8; 32] = match read(SEAL).and_then(|k| k.try_into().ok()) {
        Some(key) => key,
        None if new => {
            let mut key = [0u8; 32];
            rand::rng().fill_bytes(&mut key);
            write(SEAL, &key).ok()?;
            key
        }
        None => return None,
    };
    Some(ChaCha20Poly1305::new(&Key::from(key)))
}

/// Everything the program started ends with this.
pub struct Job(i32);
impl Job {
    pub fn holding(child: &Child) -> Option<Job> { i32::try_from(child.id()).ok().filter(|id| *id > 1).map(Job) }
    pub fn kill(&self) {
        unsafe { libc::kill(-self.0, libc::SIGKILL) };
    }
}
impl Drop for Job {
    fn drop(&mut self) { self.kill() }
}

// --- out of the user's way ---
/// Dive itself. A Mac shares its processor and memory out well enough alone, and Dive has to go on listening.
pub fn me(_: bool) {}
/// A program that only waits runs in the background, as macOS calls it: the slow cores, and disk and network after everybody else.
pub fn helper(program: &Child, rest: bool) {
    unsafe { libc::setpriority(libc::PRIO_DARWIN_PROCESS, program.id(), if rest { libc::PRIO_DARWIN_BG } else { 0 }) };
}
