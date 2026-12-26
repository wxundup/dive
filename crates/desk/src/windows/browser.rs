//! Which browsers there are on Windows, and how Dive's own one is started on a desktop that nobody sees.
use crate::apart::Desk;
use crate::win::Held;
use std::fs::File;
use std::os::windows::io::{AsRawHandle, FromRawHandle, IntoRawHandle, OwnedHandle};
use std::path::{Path, PathBuf};
use windows::Win32::Foundation::*;
use windows::Win32::System::JobObjects::*;
use windows::Win32::System::Threading::*;

/// Programs that speak the protocol. The first is what every Windows has.
const KNOWN: [&str; 8] = ["msedge", "chrome", "thorium", "brave", "vivaldi", "chromium", "helium", "opera"];
/// The browser to use: theirs when it can be worked this way, so that pages look as they know them. Otherwise Edge or Chrome.
pub fn program() -> Option<PathBuf> {
    let theirs = crate::hands::browser().map(PathBuf::from).filter(|p| KNOWN.contains(&crate::win::stem(&p.to_string_lossy()).as_str()));
    theirs.or_else(|| {
        ["ProgramFiles(x86)", "ProgramFiles", "LOCALAPPDATA"].iter().filter_map(std::env::var_os).flat_map(|r| {
            [r"Microsoft\Edge\Application\msedge.exe", r"Google\Chrome\Application\chrome.exe"].map(|p| Path::new(&r).join(p))
        }).find(|p| p.is_file())
    })
}
/// Where its profile lies: sign-ins, history, settings.
pub fn profile() -> PathBuf {
    std::env::var_os("LOCALAPPDATA").map_or_else(std::env::temp_dir, PathBuf::from).join("Dive").join("browser")
}

/// All that ends together, also when Dive itself dies.
pub struct Cage(Held);
impl Cage {
    pub fn new() -> windows::core::Result<Self> {
        unsafe {
            let cage = Self(Held(CreateJobObjectW(None, windows::core::PCWSTR::null())?));
            cage.rank(BELOW_NORMAL_PRIORITY_CLASS)?; // what they do on the PC goes first
            Ok(cage)
        }
    }
    fn rank(&self, class: PROCESS_CREATION_FLAGS) -> windows::core::Result<()> {
        let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE | JOB_OBJECT_LIMIT_PRIORITY_CLASS;
        info.BasicLimitInformation.PriorityClass = class.0;
        unsafe { SetInformationJobObject(self.0.0, JobObjectExtendedLimitInformation, (&raw const info).cast(), size_of_val(&info) as u32) }
    }
    /// As fast as what they work with themselves, for tests where it stands for that.
    pub fn as_usual(&self) -> windows::core::Result<()> {
        self.rank(NORMAL_PRIORITY_CLASS)
    }
    pub fn take(&self, process: HANDLE) -> windows::core::Result<()> {
        unsafe { AssignProcessToJobObject(self.0.0, process) }
    }
}

/// Two ends of a pipe: ours, and the one the browser inherits.
fn pipe(they_read: bool) -> std::io::Result<(File, OwnedHandle)> {
    let (r, w) = std::io::pipe()?;
    let (r, w): (OwnedHandle, OwnedHandle) = (r.into(), w.into());
    let (ours, theirs) = if they_read { (w, r) } else { (r, w) };
    unsafe { SetHandleInformation(HANDLE(theirs.as_raw_handle()), HANDLE_FLAG_INHERIT.0, HANDLE_FLAG_INHERIT) }?;
    Ok((unsafe { File::from_raw_handle(ours.into_raw_handle()) }, theirs))
}
/// How a program learns of files that are open already: number 3 to read from and 4 to write to, as Chromium expects them.
fn table(three: HANDLE, four: HANDLE) -> Vec<u8> {
    const OPEN_PIPE: u8 = 0x01 | 0x08;
    let mut out = 5u32.to_ne_bytes().to_vec();
    out.extend([0, 0, 0, OPEN_PIPE, OPEN_PIPE]);
    for h in [INVALID_HANDLE_VALUE, INVALID_HANDLE_VALUE, INVALID_HANDLE_VALUE, three, four] { out.extend((h.0 as usize).to_ne_bytes()) }
    out
}

/// The browser, with the desktop it is on.
pub struct Running {
    pub cage: Cage,
    _desk: Desk,
    process: Held,
}
impl Running {
    /// Whether it has ended, or does so within that many milliseconds.
    pub fn ended(&self, ms: u32) -> bool { unsafe { WaitForSingleObject(self.process.0, ms) != WAIT_TIMEOUT } }
}
/// Starts it there. Returns what is written to it, what it writes, and the program itself.
pub fn start(desk: &str, exe: &Path, profile: &Path, switches: &[&str], more: &[&str]) -> Result<(File, File, Running), String> {
    let said = |e: windows::core::Error| e.message();
    let desk = Desk::open(desk).map_err(said)?;
    let (write, theirs_in) = pipe(true).map_err(|e| e.to_string())?;
    let (read, theirs_out) = pipe(false).map_err(|e| e.to_string())?;
    let files = table(HANDLE(theirs_in.as_raw_handle()), HANDLE(theirs_out.as_raw_handle()));
    let line = format!("\"{}\" --remote-debugging-pipe \"--user-data-dir={}\" {}{} about:blank", exe.display(), profile.display(), switches.join(" "), more.iter().map(|m| format!(" {m}")).collect::<String>());
    let cage = Cage::new().map_err(said)?;
    let (process, _) = desk.start(&line, None, |s| {
        s.cbReserved2 = files.len() as u16;
        s.lpReserved2 = files.as_ptr() as *mut u8;
    }, true).map_err(said)?;
    drop((theirs_in, theirs_out));
    cage.take(process.0).map_err(said)?;
    Ok((write, read, Running { cage, _desk: desk, process }))
}
/// A program that somebody starts comes to the front by itself.
pub fn comes(_child: &std::process::Child) {}
