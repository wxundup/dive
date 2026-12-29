//! What the program itself needs from Windows: that only one Dive runs, and that a second start reaches the first.
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::io::FromRawHandle;

use windows::Win32::Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, ERROR_PIPE_BUSY, ERROR_PIPE_CONNECTED, GetLastError, HANDLE};
use windows::Win32::Storage::FileSystem::{FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_ACCESS_DUPLEX, SECURITY_IDENTIFICATION};
use windows::Win32::System::Pipes::{ConnectNamedPipe, CreateNamedPipeW, PIPE_READMODE_BYTE, PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE, PIPE_UNLIMITED_INSTANCES, PIPE_WAIT};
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
dive --get-models     download what is missing of the speech model and the font
dive --start-menu     add Dive to the start menu, as the installer does
dive --forget-key     remove the stored OpenRouter key
dive --mcp            let Claude Code, Codex and the like give Dive tasks, see docs/guide.md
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

/// What the Dive that runs is known by. One with a folder of its own, for a test, is not taken for the installed one.
fn named(what: &str) -> HSTRING {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let own = std::env::var_os("DIVE_HOME").map(|h| { let mut n = DefaultHasher::new(); h.to_ascii_lowercase().hash(&mut n); format!("-{:x}", n.finish()) });
    HSTRING::from(format!("{what}{}", own.unwrap_or_default()))
}
pub fn runs() -> bool { unsafe { OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE, false, &named("DiveVoiceControl")).inspect(|m| { let _ = CloseHandle(*m); }).is_ok() } }

/// Closes the Dive that runs, as Quit in its menu does. 0: none runs any more.
pub fn quit() -> i32 {
    unsafe {
        if let Ok(ask) = OpenEventW(EVENT_MODIFY_STATE, false, &named("DiveQuit")) { let _ = SetEvent(ask); }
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
        let _running = CreateMutexW(None, false, &named("DiveVoiceControl"));
        let first = GetLastError() != ERROR_ALREADY_EXISTS;
        let show = CreateEventW(None, false, false, &named("DiveShowWindow"));
        if !first { // a second start just opens the window of the first, and lets it come to the front
            let _ = AllowSetForegroundWindow(ASFW_ANY);
            if let Ok(show) = show { let _ = SetEvent(show); }
            return None;
        }
        let _ = SetCurrentProcessExplicitAppUserModelID(w!("Dive.VoiceControl"));
        let quit = CreateEventW(None, false, false, &named("DiveQuit"));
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
/// The way from `dive --mcp` to the Dive that runs. Windows lets nobody but this user write there, and nobody from another computer.
fn way() -> HSTRING { named(&format!(r"\\.\pipe\Dive-agents-{}", std::env::var("USERNAME").unwrap_or_default().to_lowercase())) }
/// Answers what comes there, each visit on a thread of its own.
pub fn agents(answer: impl Fn(&str) -> String + Send + Sync + 'static) {
    let (answer, way) = (std::sync::Arc::new(answer), way());
    let mut first = FILE_FLAG_FIRST_PIPE_INSTANCE; // a program that took the name before gets nothing
    loop {
        let pipe = unsafe { CreateNamedPipeW(&way, PIPE_ACCESS_DUPLEX | first, PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS, PIPE_UNLIMITED_INSTANCES, 65_536, 65_536, 0, None) };
        if pipe.is_invalid() { return }
        first = Default::default();
        let came = unsafe { ConnectNamedPipe(pipe, None) }.is_ok() || unsafe { GetLastError() } == ERROR_PIPE_CONNECTED;
        let visit = unsafe { std::fs::File::from_raw_handle(pipe.0) };
        if !came { continue }
        let answer = answer.clone();
        std::thread::spawn(move || {
            crate::agents::visit(&visit, |line| answer(line));
            let _ = visit.sync_all(); // until it was read
        });
    }
}
/// Asks the Dive that runs. None: none does.
pub fn ask(line: &str) -> Option<String> {
    let mut opens = std::fs::OpenOptions::new();
    opens.read(true).write(true).security_qos_flags(SECURITY_IDENTIFICATION.0);
    let until = std::time::Instant::now() + std::time::Duration::from_secs(2);
    let pipe = loop {
        match opens.open(way().to_os_string()) {
            Ok(p) => break p,
            // all of them are taken for a moment
            Err(e) if e.raw_os_error() == Some(ERROR_PIPE_BUSY.0 as i32) && std::time::Instant::now() < until => std::thread::sleep(std::time::Duration::from_millis(20)),
            Err(_) => return None,
        }
    };
    crate::agents::ask(&pipe, line)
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
