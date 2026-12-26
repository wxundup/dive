//! Scripts of PowerShell: how one is started and ended, and what it may not do.
use crate::win::Held;
use dive_types::{Map, Re, Value};
use std::os::windows::io::AsRawHandle;
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::LazyLock;
use windows::Win32::Foundation::HANDLE;
use windows::Win32::System::JobObjects::*;
use windows::Win32::System::Threading::WaitForSingleObject;

const NO_WINDOW: u32 = 0x08000000;

/// Hides what it does, fetches code to run, gets more rights, weakens protection, reads secrets, or stays behind. Never offered to the user at all.
/// This catches honest mistakes and clumsy tricks. The user's yes to the visible text is the real safeguard.
pub static REFUSED: LazyLock<Re> = LazyLock::new(|| Re::new(concat!(
    r"(?i)\biex\b|invoke-expression|encodedcommand|\s-e(?:nc|c)?\s|frombase64|downloadstring|downloadfile|\brunas\b|mppreference|set-executionpolicy|\bnetsh\b|bcdedit|vssadmin|",
    r"diskpart|format-volume|clear-disk|initialize-disk|login data|\.ssh\b|cmdkey|get-credential|credentialmanager|passwordvault|scheduledtask|schtasks|currentversion\\run|",
    r"new-service|set-service|\bmshta\b|rundll32|regsvr32|certutil|bitsadmin|\b(?:powershell|pwsh|cmd|wscript|cscript)(?:\.exe)?\b|scriptblock\]?::create|invoke-command")).expect("pattern"));
/// Hard to take back: asked every time, also when the same script was allowed before.
pub static ALWAYS_ASK: LazyLock<Re> = LazyLock::new(|| Re::new(concat!(
    r"(?i)remove-item|\b(?:ri|rm|del|erase|rd|rmdir)\b|::delete|\.delete\(|tobin|stop-process|\bkill\b|taskkill|stop-computer|restart-computer|shutdown|logoff|registry|hk(?:cu|lm):|",
    r"set-itemproperty|invoke-webrequest|invoke-restmethod|\b(?:iwr|irm|curl|wget)\b|webclient|httpclient|send-mailmessage|clear-content|clear-recyclebin|uninstall")).expect("pattern"));

pub const PRELUDE: &str = r#"$ErrorActionPreference='Stop'; $ProgressPreference='SilentlyContinue'; [Console]::OutputEncoding=[Text.Encoding]::UTF8
$a = $env:DIVE_INPUT | ConvertFrom-Json
$Desktop=[Environment]::GetFolderPath('Desktop'); $Documents=[Environment]::GetFolderPath('MyDocuments'); $Pictures=[Environment]::GetFolderPath('MyPictures'); $Videos=[Environment]::GetFolderPath('MyVideos'); $Music=[Environment]::GetFolderPath('MyMusic')
$Downloads=(New-Object -ComObject Shell.Application).NameSpace('shell:Downloads').Self.Path
function ToBin($path) { Add-Type -AssemblyName Microsoft.VisualBasic; foreach ($p in $path) { $f = (Get-Item -LiteralPath $p); if ($f.PSIsContainer) { [Microsoft.VisualBasic.FileIO.FileSystem]::DeleteDirectory($f.FullName,'OnlyErrorDialogs','SendToRecycleBin') } else { [Microsoft.VisualBasic.FileIO.FileSystem]::DeleteFile($f.FullName,'OnlyErrorDialogs','SendToRecycleBin') } } }
foreach ($DiveIn in $a.PSObject.Properties) { if (-not (Test-Path -LiteralPath "variable:$($DiveIn.Name)")) { Set-Variable -Name $DiveIn.Name -Value $DiveIn.Value } }  # a model may write $folder for $a.folder
"#;

/// What the file of a script is called.
pub fn called(id: &str) -> String { format!("dive_{id}.ps1") }
/// What is written into it.
pub fn text_of(script: &str) -> Vec<u8> { format!("\u{feff}{}", script.replace('\n', "\r\n")).into_bytes() }
/// The program that runs it, without a window.
pub fn runs_it(file: &Path) -> Command {
    let mut c = Command::new("powershell.exe");
    c.args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "RemoteSigned", "-File"]).arg(file).creation_flags(NO_WINDOW);
    c
}
/// Hands over the inputs.
pub fn inputs(to: &mut Command, given: &Map<String, Value>) { to.env("DIVE_INPUT", crate::text::dumps(&Value::Object(given.clone()))); }
/// Waits for its end, but no longer than that many milliseconds.
pub fn wait(child: &std::process::Child, ms: u32) { unsafe { WaitForSingleObject(HANDLE(child.as_raw_handle()), ms); } }
/// The script and everything it started, to end them together. What it started may outlive it when it ends by itself.
pub struct Family(Option<Held>);
impl Family {
    pub fn of(child: &std::process::Child) -> Self {
        unsafe {
            let Ok(job) = CreateJobObjectW(None, None).map(Held) else { return Self(None) };
            Self(AssignProcessToJobObject(job.0, HANDLE(child.as_raw_handle())).is_ok().then_some(job))
        }
    }
    pub fn end(&self, child: &mut std::process::Child) {
        let gone = self.0.as_ref().is_some_and(|job| unsafe { TerminateJobObject(job.0, 1) }.is_ok());
        if !gone {
            let _ = Command::new("taskkill").args(["/T", "/F", "/PID", &child.id().to_string()]).stdout(Stdio::null()).stderr(Stdio::null()).creation_flags(NO_WINDOW).status();
        }
        let _ = child.wait();
    }
}
