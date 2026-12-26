//! What the conversations need from Windows: a place for secrets, a check of signatures, the browser, and programs that end together.
use std::os::windows::io::AsRawHandle;
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::{Child, Command};

use sha2::{Digest, Sha256};
use windows::Win32::Foundation::{CloseHandle, HANDLE, HLOCAL, LocalFree};
use windows::Win32::Security::Credentials::{CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC, CREDENTIALW, CredDeleteW, CredFree, CredReadW, CredWriteW};
use windows::Win32::Security::Cryptography::{BCRYPT_KEY_HANDLE, BCRYPT_PAD_PKCS1, BCRYPT_PKCS1_PADDING_INFO, BCRYPT_RSA_ALG_HANDLE, BCRYPT_RSAPUBLIC_BLOB, BCRYPT_SHA256_ALGORITHM, BCryptDestroyKey, BCryptImportKeyPair, BCryptVerifySignature, CRYPT_INTEGER_BLOB, CryptProtectData, CryptUnprotectData};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows::Win32::System::JobObjects::{AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation, SetInformationJobObject, TerminateJobObject};
use windows::Win32::System::ProcessStatus::EmptyWorkingSet;
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::System::Threading::*;
use windows::core::{PCWSTR, PWSTR, w};

pub const NAME: &str = "Windows";

/// Text for a Windows call: UTF-16 with a zero at the end.
pub(crate) fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

/// Where the files of this user are that belong to this PC alone.
pub fn private_folder() -> PathBuf { PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default()).join("Dive") }

/// npm's claude.cmd wrapper cuts arguments at the first line break, which loses the instructions.
pub fn claude(which: &dyn Fn(&str) -> Option<PathBuf>) -> Option<PathBuf> {
    which("claude.exe").or_else(|| which("claude.cmd").and_then(|shim| Some(shim.parent()?.join("node_modules/@anthropic-ai/claude-code/bin/claude.exe"))))
}
/// The installer of Claude Code puts it there, and a program that runs already does not hear of a new PATH.
pub fn usual_places() -> Vec<PathBuf> { std::env::home_dir().into_iter().map(|h| h.join(".local").join("bin")).collect() }
/// No console window of its own.
pub fn apart(c: &mut Command) { c.creation_flags(CREATE_NO_WINDOW.0); }

pub fn local() -> (u16, u16, u16, u32) {
    let t = unsafe { GetLocalTime() };
    (t.wYear, t.wMonth, t.wDay, t.wHour as u32 * 3600 + t.wMinute as u32 * 60 + t.wSecond as u32)
}

/// Whether `signature` is RS256 over `signed` by the key with modulus n and exponent e, checked by Windows.
pub fn rs256(n: &[u8], e: &[u8], signed: &[u8], signature: &[u8]) -> bool {
    let n: Vec<u8> = n.iter().copied().skip_while(|b| *b == 0).collect();
    if n.len() < 256 || n.len() > 1024 || e.is_empty() || e.len() > 8 {
        return false;
    }
    // BCRYPT_RSAPUBLIC_BLOB: magic "RSA1", bit length, exponent length, modulus length, two primes left out, then both numbers
    let mut blob = Vec::new();
    for x in [0x3141_5352u32, n.len() as u32 * 8, e.len() as u32, n.len() as u32, 0, 0] {
        blob.extend_from_slice(&x.to_le_bytes());
    }
    blob.extend_from_slice(e);
    blob.extend_from_slice(&n);
    let hash = Sha256::digest(signed);
    let padding = BCRYPT_PKCS1_PADDING_INFO { pszAlgId: BCRYPT_SHA256_ALGORITHM };
    let mut key = BCRYPT_KEY_HANDLE::default();
    unsafe {
        if BCryptImportKeyPair(BCRYPT_RSA_ALG_HANDLE, None, BCRYPT_RSAPUBLIC_BLOB, &mut key, &blob, 0).is_err() {
            return false;
        }
        let good = BCryptVerifySignature(key, Some(&padding as *const _ as *const _), &hash, signature, BCRYPT_PAD_PKCS1).is_ok();
        let _ = BCryptDestroyKey(key);
        good
    }
}

/// Encrypted by Windows for this user.
pub fn seal(data: &[u8]) -> Option<Vec<u8>> { dpapi(data, true) }
pub fn unseal(data: &[u8]) -> Option<Vec<u8>> { dpapi(data, false) }
fn dpapi(data: &[u8], seal: bool) -> Option<Vec<u8>> {
    let input = CRYPT_INTEGER_BLOB { cbData: data.len().try_into().ok()?, pbData: data.as_ptr() as *mut u8 };
    let mut out = CRYPT_INTEGER_BLOB::default();
    // Windows only reads the input, and the output is ours to copy and free.
    unsafe {
        if seal {
            CryptProtectData(&input, PCWSTR::null(), None, None, None, 0, &mut out).ok()?;
        } else {
            CryptUnprotectData(&input, None, None, None, None, 0, &mut out).ok()?;
        }
        let copy = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
        LocalFree(Some(HLOCAL(out.pbData as *mut _)));
        Some(copy)
    }
}

/// Opens an address in the person's browser.
pub fn open_browser(url: &str) -> bool {
    let url = wide(url);
    let done = unsafe { ShellExecuteW(None, w!("open"), PCWSTR(url.as_ptr()), PCWSTR::null(), PCWSTR::null(), SW_SHOWNORMAL) };
    done.0 as isize > 32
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

/// Everything the program started ends with this, also when Dive itself is killed.
pub struct Job(HANDLE);
unsafe impl Send for Job {}
unsafe impl Sync for Job {}
impl Job {
    pub fn holding(child: &Child) -> Option<Job> {
        unsafe {
            let job = Job(CreateJobObjectW(None, PCWSTR::null()).ok()?);
            let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
            limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            SetInformationJobObject(job.0, JobObjectExtendedLimitInformation, &limits as *const _ as *const _, size_of_val(&limits) as u32).ok()?;
            AssignProcessToJobObject(job.0, HANDLE(child.as_raw_handle() as _)).ok()?;
            Some(job)
        }
    }
    pub fn kill(&self) {
        let _ = unsafe { TerminateJobObject(self.0, 1) };
    }
}
impl Drop for Job {
    fn drop(&mut self) {
        let _ = unsafe { CloseHandle(self.0) };
    }
}

// --- out of the user's way ---
/// Dive itself. It goes on listening, but every other program gets the processor and the memory first. What the microphone hears waits up to
/// 12 seconds for its turn, so a game that uses the whole processor makes Dive slower and not deaf.
pub fn me(rest: bool) {
    let me = unsafe { GetCurrentProcess() };
    set(me, rest, MEMORY_PRIORITY_LOW);
    let _ = unsafe { SetPriorityClass(me, if rest { BELOW_NORMAL_PRIORITY_CLASS } else { NORMAL_PRIORITY_CLASS }) };
}
/// A program that only waits. Its memory goes back to Windows, and what it needs again comes back when it is asked something.
pub fn helper(program: &Child, rest: bool) {
    let program = HANDLE(program.as_raw_handle() as _);
    set(program, rest, MEMORY_PRIORITY_VERY_LOW);
    unsafe {
        let _ = SetPriorityClass(program, if rest { IDLE_PRIORITY_CLASS } else { NORMAL_PRIORITY_CLASS });
        if rest {
            let _ = EmptyWorkingSet(program);
        }
    }
}
/// Older versions of Windows do not know all of this. Then things stay as they were.
fn set(program: HANDLE, rest: bool, memory: MEMORY_PRIORITY) {
    let speed = PROCESS_POWER_THROTTLING_EXECUTION_SPEED;
    let power = PROCESS_POWER_THROTTLING_STATE { Version: PROCESS_POWER_THROTTLING_CURRENT_VERSION, ControlMask: speed, StateMask: if rest { speed } else { 0 } };
    let memory = MEMORY_PRIORITY_INFORMATION { MemoryPriority: if rest { memory } else { MEMORY_PRIORITY_NORMAL } };
    unsafe {
        let _ = SetProcessInformation(program, ProcessPowerThrottling, (&raw const power).cast(), size_of_val(&power) as u32);
        let _ = SetProcessInformation(program, ProcessMemoryPriority, (&raw const memory).cast(), size_of_val(&memory) as u32);
    }
}
