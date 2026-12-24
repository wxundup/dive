//! Small calls to Windows that several parts need.
use dive_types::Area;
use windows::Win32::Foundation::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, PWSTR};

pub fn h(hwnd: isize) -> HWND {
    HWND(hwnd as _)
}
pub fn area(r: RECT) -> Area {
    (r.left, r.top, r.right, r.bottom)
}
pub fn title(hwnd: isize) -> String {
    unsafe {
        let mut buf = vec![0u16; GetWindowTextLengthW(h(hwnd)).max(0) as usize + 1];
        let n = GetWindowTextW(h(hwnd), &mut buf).max(0) as usize;
        String::from_utf16_lossy(&buf[..n])
    }
}
pub fn class(hwnd: isize) -> String {
    let mut buf = [0u16; 257];
    let n = unsafe { GetClassNameW(h(hwnd), &mut buf) }.max(0) as usize;
    String::from_utf16_lossy(&buf[..n])
}
pub fn pid(hwnd: isize) -> u32 {
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(h(hwnd), Some(&mut pid)) };
    pid
}
/// The parts of a window, all the way down.
pub fn parts(hwnd: isize) -> Vec<isize> {
    unsafe extern "system" fn each(h: HWND, to: LPARAM) -> windows::core::BOOL {
        unsafe { (*(to.0 as *mut Vec<isize>)).push(h.0 as isize) };
        true.into()
    }
    let mut out: Vec<isize> = vec![];
    unsafe { let _ = EnumChildWindows(Some(h(hwnd)), Some(each), LPARAM(&mut out as *mut _ as isize)); }
    out
}
/// What a field of another program holds.
pub fn held(hwnd: isize) -> String {
    let (mut buf, mut n) = (vec![0u16; 2048], 0usize);
    unsafe { SendMessageTimeoutW(h(hwnd), WM_GETTEXT, WPARAM(buf.len()), LPARAM(buf.as_mut_ptr() as isize), SMTO_ABORTIFHUNG, 1000, Some(&mut n)) };
    String::from_utf16_lossy(&buf[..n.min(buf.len())])
}
/// All windows at the top level, front first.
pub fn all() -> Vec<isize> {
    unsafe extern "system" fn each(h: HWND, to: LPARAM) -> windows::core::BOOL {
        unsafe { (*(to.0 as *mut Vec<isize>)).push(h.0 as isize) };
        true.into()
    }
    let mut out: Vec<isize> = Vec::with_capacity(256);
    unsafe { let _ = EnumWindows(Some(each), LPARAM(&mut out as *mut _ as isize)); }
    out
}
pub fn cursor() -> (i32, i32) {
    let mut p = POINT::default();
    unsafe { let _ = GetCursorPos(&mut p); }
    (p.x, p.y)
}
/// A handle that closes itself.
pub struct Held(pub HANDLE);
impl Drop for Held {
    fn drop(&mut self) {
        unsafe { let _ = CloseHandle(self.0); }
    }
}
unsafe impl Send for Held {}
unsafe impl Sync for Held {}

/// "discord" for discord.exe. Empty when Windows will not say.
pub fn program(pid: u32) -> String {
    unsafe {
        let Ok(p) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return String::new() };
        let p = Held(p);
        let (mut buf, mut n) = (vec![0u16; 1024], 1024);
        if QueryFullProcessImageNameW(p.0, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut n).is_err() { return String::new() }
        stem(&String::from_utf16_lossy(&buf[..n as usize]))
    }
}
/// The name of a program without its folder and ending, in small letters.
pub fn stem(path: &str) -> String {
    std::path::Path::new(path).file_stem().map(|s| s.to_string_lossy().to_lowercase()).unwrap_or_default()
}
/// Whether the PC plays something that can be heard now.
pub fn sounds() -> bool {
    use windows::Win32::Media::Audio::{Endpoints::IAudioMeterInformation, IMMDeviceEnumerator, MMDeviceEnumerator, eConsole, eRender};
    let peak = || -> windows::core::Result<f32> {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE);
            let all: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            all.GetDefaultAudioEndpoint(eRender, eConsole)?.Activate::<IAudioMeterInformation>(CLSCTX_ALL, None)?.GetPeakValue()
        }
    };
    peak().is_ok_and(|p| p > 0.0005)
}
/// What a double click on it would do.
pub fn start(what: &str) -> windows::core::Result<()> {
    unsafe { let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE); } // some of the programs that open things need it. A thread that has it already keeps its own kind
    let r = unsafe { windows::Win32::UI::Shell::ShellExecuteW(None, windows::core::w!("open"), &HSTRING::from(what), None, None, SW_SHOWNORMAL) };
    if r.0 as isize > 32 { Ok(()) } else { Err(windows::core::Error::from_thread()) }
}
