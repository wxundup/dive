use dive_types::{Element, Eyes as _};
use dive_words::access::Frame;
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, INPUT, INPUT_0, INPUT_MOUSE, MOUSE_EVENT_FLAGS, MOUSEINPUT, SendInput};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::{FindWindowW, GetSystemMetrics, IsWindow, PostMessageW, SM_SWAPBUTTON, SW_MAXIMIZE, SW_MINIMIZE, SW_RESTORE, SW_SHOWNORMAL, ShowWindowAsync, WM_CLOSE};
use windows::core::{HSTRING, w};

use super::Input;

pub fn is_window(hwnd: isize) -> bool { unsafe { IsWindow(Some(HWND(hwnd as _))) }.as_bool() }
/// Whether the main button is down, and whether it was pressed since this was asked last.
pub fn button() -> (bool, bool) {
    let now = unsafe { GetAsyncKeyState(if GetSystemMetrics(SM_SWAPBUTTON) != 0 { 2 } else { 1 }) } as u16;
    (now & 0x8000 != 0, now & 1 != 0)
}
pub fn input(what: Input) {
    let mouse = |flags: u32, data: i32| INPUT { r#type: INPUT_MOUSE, Anonymous: INPUT_0 { mi: MOUSEINPUT { mouseData: data as u32, dwFlags: MOUSE_EVENT_FLAGS(flags), ..Default::default() } } };
    let all = match what {
        Input::Button(b, down) => vec![mouse(match b { "right" => 8, "middle" => 32, _ => 2 } << u32::from(!down), 0)],
        Input::Across(n) => vec![mouse(0x1000, n.clamp(-30, 30) * 120)],
        Input::Tap(vk) => vec![dive_desk::hands::key(vk, false), dive_desk::hands::key(vk, true)],
    };
    unsafe { SendInput(&all, size_of::<INPUT>() as i32) };
}
/// Asks the window and does not wait for it.
pub fn frame(hwnd: isize, how: Frame) {
    let window = HWND(hwnd as _);
    unsafe {
        let _ = match how {
            Frame::Minimise => ShowWindowAsync(window, SW_MINIMIZE).ok(),
            Frame::Maximise => ShowWindowAsync(window, SW_MAXIMIZE).ok(),
            Frame::Restore => ShowWindowAsync(window, SW_RESTORE).ok(),
            Frame::Close => PostMessageW(Some(window), WM_CLOSE, WPARAM(0), LPARAM(0)),
        };
    }
}
pub fn bar() -> Vec<Element> {
    static EYES: std::sync::LazyLock<dive_desk::screen::Eyes> = std::sync::LazyLock::new(dive_desk::screen::Eyes::new);
    let Ok(tray) = (unsafe { FindWindowW(w!("Shell_TrayWnd"), None) }) else { return vec![] };
    let hwnd = tray.0 as isize;
    let Some(on) = EYES.frame(hwnd) else { return vec![] };
    EYES.read(hwnd, on, 0.3).unwrap_or_default()
}

pub fn start(path: &str) {
    unsafe { ShellExecuteW(None, w!("open"), &HSTRING::from(path), None, None, SW_SHOWNORMAL) };
}
