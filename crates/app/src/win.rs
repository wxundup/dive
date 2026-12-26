//! What the program itself needs from Windows: that only one Dive runs, and that a second start reaches the first.
use windows::Win32::Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE};
use windows::Win32::System::Console::{ATTACH_PARENT_PROCESS, AttachConsole};
use windows::Win32::System::Threading::{CreateEventW, CreateMutexW, EVENT_MODIFY_STATE, INFINITE, OpenEventW, OpenMutexW, OpenProcess, PROCESS_SYNCHRONIZE, SYNCHRONIZATION_SYNCHRONIZE, SetEvent, WaitForSingleObject};
use windows::Win32::UI::Shell::SetCurrentProcessExplicitAppUserModelID;
use windows::Win32::UI::WindowsAndMessaging::{ASFW_ANY, AllowSetForegroundWindow, MB_ICONERROR, MessageBoxW};
use windows::core::{HSTRING, w};

pub const HELP: &str = "Dive, voice control for Windows

dive                  start it, or open the window of the one that runs
dive --hidden         start without opening the window
dive --quit           close the one that runs
dive --do \"COMMAND\"   run one typed command and exit
dive --get-models     download what is missing of the speech models and the font
dive --start-menu     add Dive to the start menu, as the installer does
dive --forget-key     remove the stored OpenRouter key
dive --version";

pub fn main(begin: fn()) { begin() }
pub fn end(code: i32) -> ! { std::process::exit(code) }
/// A program with windows has no console of its own to print to.
pub fn console() {
    unsafe { let _ = AttachConsole(ATTACH_PARENT_PROCESS); }
}
/// Dive started itself anew: the one before has to be gone first, since only one runs.
pub fn after(before: u32) {
    unsafe {
        if let Ok(p) = OpenProcess(PROCESS_SYNCHRONIZE, false, before) {
            WaitForSingleObject(p, 10_000);
            let _ = CloseHandle(p);
        }
    }
}

/// Closes the Dive that runs, as Quit in its menu does. 0: none runs any more.
pub fn quit() -> i32 {
    unsafe {
        let runs = || OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE, false, w!("DiveVoiceControl")).inspect(|m| { let _ = CloseHandle(*m); }).is_ok();
        if let Ok(ask) = OpenEventW(EVENT_MODIFY_STATE, false, w!("DiveQuit")) { let _ = SetEvent(ask); }
        for _ in 0..100 {
            if !runs() { return 0 }
            std::thread::sleep(std::time::Duration::from_millis(200));
        }
    }
    1
}

/// What a second start, and `--quit`, ring at the Dive that runs.
pub struct Door { show: Option<isize>, quit: Option<isize> }
/// None: another one runs already, and shows its window now.
pub fn first() -> Option<Door> {
    unsafe {
        let _running = CreateMutexW(None, false, w!("DiveVoiceControl"));
        let first = GetLastError() != ERROR_ALREADY_EXISTS;
        let show = CreateEventW(None, false, false, w!("DiveShowWindow"));
        if !first { // a second start just opens the window of the first, and lets it come to the front
            let _ = AllowSetForegroundWindow(ASFW_ANY);
            if let Ok(show) = show { let _ = SetEvent(show); }
            return None;
        }
        let _ = SetCurrentProcessExplicitAppUserModelID(w!("Dive.VoiceControl"));
        let quit = CreateEventW(None, false, false, w!("DiveQuit"));
        Some(Door { show: show.ok().map(|h| h.0 as isize), quit: quit.ok().map(|h| h.0 as isize) })
    }
}
impl Door {
    pub fn answer(self, open: impl Fn() + Send + 'static, quit: impl FnOnce() + Send + 'static) {
        let rings = |h: isize| unsafe { WaitForSingleObject(HANDLE(h as _), INFINITE) }.0 == 0;
        if let Some(h) = self.show { std::thread::spawn(move || while rings(h) { open() }); }
        if let Some(h) = self.quit { std::thread::spawn(move || if rings(h) { quit() }); }
    }
}
pub fn warn(text: &str) {
    unsafe { MessageBoxW(None, &HSTRING::from(text), w!("Dive"), MB_ICONERROR); }
}
/// False while another installer runs.
pub fn only_installer() -> bool {
    unsafe {
        let _held = CreateMutexW(None, false, w!("DiveSetup")); // until the program ends
        GetLastError() != ERROR_ALREADY_EXISTS
    }
}
