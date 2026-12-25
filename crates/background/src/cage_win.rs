//! Programs that end together, on Windows, and what else the jobs ask it.
use std::os::windows::io::AsRawHandle;
use std::os::windows::process::CommandExt;
use std::process::{Child, Command};
use std::sync::LazyLock;

use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::System::JobObjects::*;

use crate::gate::home_documents;

pub(crate) const NO_WINDOW: u32 = 0x0800_0000;
type Told<T = ()> = Result<T, String>;

/// Windows ends all that is in it together, also if Dive itself dies.
pub(crate) struct Cage(HANDLE);
unsafe impl Send for Cage {} // a handle belongs to the process, not to a thread
unsafe impl Sync for Cage {}
impl Cage {
    pub fn new() -> Told<Self> {
        let made = || unsafe {
            let me = Self(CreateJobObjectW(None, windows::core::PCWSTR::null())?);
            let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
            // whatever the user does on the PC goes first
            info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE | JOB_OBJECT_LIMIT_PRIORITY_CLASS;
            info.BasicLimitInformation.PriorityClass = windows::Win32::System::Threading::BELOW_NORMAL_PRIORITY_CLASS.0;
            SetInformationJobObject(me.0, JobObjectExtendedLimitInformation, (&raw const info).cast(), size_of_val(&info) as u32)?;
            windows::core::Result::Ok(me)
        };
        made().map_err(|e| e.message())
    }
    pub fn take(&self, child: &Child) -> Told {
        unsafe { AssignProcessToJobObject(self.0, HANDLE(child.as_raw_handle())) }.map_err(|e| e.message())
    }
    pub fn end(&self) {
        let _ = unsafe { TerminateJobObject(self.0, 1) };
    }
}
impl Drop for Cage {
    fn drop(&mut self) {
        let _ = unsafe { CloseHandle(self.0) };
    }
}
/// Lets a program go that was started asleep, so that it is in its cage before it does anything.
pub(crate) fn wake(child: &Child) {
    windows::core::link!("ntdll.dll" "system" fn NtResumeProcess(process: HANDLE) -> i32);
    unsafe { NtResumeProcess(HANDLE(child.as_raw_handle())) };
}
/// Starts it so, and without a console window.
pub(crate) fn asleep(c: &mut Command) {
    const ASLEEP: u32 = 4;
    c.creation_flags(NO_WINDOW | ASLEEP);
}

/// The folder Documents of whoever uses this PC.
pub fn documents() -> String {
    use windows::Win32::System::Com::CoTaskMemFree;
    use windows::Win32::UI::Shell::{FOLDERID_Documents, KF_FLAG_DEFAULT, SHGetKnownFolderPath};
    static DOCUMENTS: LazyLock<Option<String>> = LazyLock::new(|| unsafe {
        let p = SHGetKnownFolderPath(&FOLDERID_Documents, KF_FLAG_DEFAULT, None).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0.cast()));
        s
    });
    DOCUMENTS.clone().unwrap_or_else(home_documents)
}
/// (year, month, day, day of the week from Sunday on)
pub(crate) fn date() -> (i32, usize, u32, usize) {
    let t = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
    (t.wYear.into(), t.wMonth.into(), t.wDay.into(), t.wDayOfWeek.into())
}
