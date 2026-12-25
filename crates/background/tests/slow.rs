//! A PC on which PowerShell takes long. In a program of its own, because all jobs share the PowerShell that reads scripts.
#![cfg(windows)]
mod common;
use common::*;
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::System::Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32NextW, TH32CS_SNAPPROCESS};
use windows::Win32::System::Threading::{OpenProcess, PROCESS_SUSPEND_RESUME};

#[link(name = "ntdll")]
unsafe extern "system" {
    fn NtSuspendProcess(process: HANDLE) -> i32;
    fn NtResumeProcess(process: HANDLE) -> i32;
}
/// The PowerShell that this test program has started.
fn reader() -> Option<u32> {
    unsafe {
        let all = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0).ok()?;
        let mut p = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut found = None;
        while Process32NextW(all, &mut p).is_ok() {
            if p.th32ParentProcessID == std::process::id() && String::from_utf16_lossy(&p.szExeFile).to_lowercase().starts_with("powershell.exe") {
                found = Some(p.th32ProcessID);
            }
        }
        let _ = CloseHandle(all);
        found
    }
}

#[test]
fn a_slow_powershell_is_not_the_silence_of_the_job() {
    let c = Case::with(Box::new(|_, _| true), 4.0);
    let slow = unsafe { OpenProcess(PROCESS_SUSPEND_RESUME, false, reader().expect("a reader")).unwrap() };
    assert_eq!(unsafe { NtSuspendProcess(slow) }, 0);
    let job = c.start("confirm", "a");
    c.pids("a", false);
    nap(9.0);
    let then = c.now(&job);
    assert_eq!(unsafe { NtResumeProcess(slow) }, 0);
    let _ = unsafe { CloseHandle(slow) };
    assert!(!then.over(), "it was given up while Dive read its script: {}", then.result);
    let job = c.ended(&job, 30.0);
    assert_eq!((job.status, &*job.result), ("done", "then allow"));
}
