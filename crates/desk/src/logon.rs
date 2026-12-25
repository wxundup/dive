//! Whether Dive starts together with Windows. Windows itself keeps that, so there is one place that says it, also when it is switched off in the Task Manager.
use dive_types::{Fault, Result};
use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, WIN32_ERROR};
use windows::Win32::System::Registry::*;
use windows::core::{HSTRING, w};

const HERE: &str = r"Software\Microsoft\Windows\CurrentVersion";
const NAME: windows::core::PCWSTR = w!("Dive");

fn run(under: &str) -> HSTRING { HSTRING::from(format!(r"{under}\Run")) }
/// The Task Manager notes here what it switched off: the first byte is odd then.
fn approved(under: &str) -> HSTRING { HSTRING::from(format!(r"{under}\Explorer\StartupApproved\Run")) }

pub fn starts() -> bool { starts_in(HERE) }
/// Has this program started with Windows from now on, out of the way, or no longer.
pub fn start(on: bool) -> Result {
    let exe = std::env::current_exe().map_err(|e| Fault::Failed(e.to_string()))?;
    start_in(HERE, on, &format!("\"{}\" --hidden", exe.display()))
}
fn starts_in(under: &str) -> bool {
    unsafe {
        if RegGetValueW(HKEY_CURRENT_USER, &run(under), NAME, RRF_RT_REG_SZ, None, None, None).is_err() { return false }
        let (mut note, mut n) = ([0u8; 12], 12u32);
        RegGetValueW(HKEY_CURRENT_USER, &approved(under), NAME, RRF_RT_REG_BINARY, None, Some(note.as_mut_ptr().cast()), Some(&mut n)).is_err() || note[0] & 1 == 0
    }
}
fn start_in(under: &str, on: bool, line: &str) -> Result {
    let fine = |e: WIN32_ERROR| if e.is_ok() || e == ERROR_FILE_NOT_FOUND { Ok(()) } else { Err(Fault::Failed(e.to_hresult().message())) };
    unsafe {
        fine(RegDeleteKeyValueW(HKEY_CURRENT_USER, &approved(under), NAME))?;
        if !on { return fine(RegDeleteKeyValueW(HKEY_CURRENT_USER, &run(under), NAME)) }
        let line: Vec<u16> = line.encode_utf16().chain([0]).collect();
        fine(RegSetKeyValueW(HKEY_CURRENT_USER, &run(under), NAME, REG_SZ.0, Some(line.as_ptr().cast()), line.len() as u32 * 2))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_is_switched_on_and_off_also_by_the_task_manager() {
        let under = format!(r"Software\DiveTest{}", std::process::id()); // never where Windows looks
        assert!(!starts_in(&under));
        start_in(&under, true, "\"C:\\a b\\dive.exe\" --hidden").unwrap();
        assert!(starts_in(&under));
        let off = [3u8, 0, 0, 0, 1, 2, 3, 4, 5, 6, 7, 8];
        unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, &approved(&under), NAME, REG_BINARY.0, Some(off.as_ptr().cast()), 12).ok().unwrap() }
        assert!(!starts_in(&under));
        start_in(&under, true, "dive.exe").unwrap();
        assert!(starts_in(&under));
        start_in(&under, false, "").unwrap();
        start_in(&under, false, "").unwrap();
        assert!(!starts_in(&under));
        unsafe { let _ = RegDeleteTreeW(HKEY_CURRENT_USER, &HSTRING::from(&*under)); }
    }
}
