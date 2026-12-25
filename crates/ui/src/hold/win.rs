//! Windows: three windows that draw nothing and are never activated.
use super::{Mouse, What};
use crate::window::{Event, push, reads};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::{CreateRectRgn, SetWindowRgn};
use windows::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{Result, w};

const CLASS: windows::core::PCWSTR = w!("DiveHandle");

/// Where the mouse is on the screen: the window may just have moved, so its own places say little.
fn place(h: HWND, l: LPARAM) -> (i32, i32) {
    let mut at = POINT { x: (l.0 & 0xffff) as i16 as i32, y: ((l.0 >> 16) & 0xffff) as i16 as i32 };
    unsafe {
        let _ = windows::Win32::Graphics::Gdi::ClientToScreen(h, &mut at);
    }
    (at.x, at.y)
}
/// Only notes what happened, as the window does.
extern "system" fn on_message(h: HWND, m: u32, wp: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        let what = match GetWindowLongPtrW(h, GWLP_USERDATA) { 1 => What::Yes, 2 => What::No, _ => What::Dot };
        let tell = |k: Mouse| { let (x, y) = place(h, l); push(Event::Hold(what, k, x, y)) };
        match m {
            WM_MOUSEMOVE => tell(Mouse::Move),
            WM_LBUTTONDOWN => {
                SetCapture(h);
                tell(Mouse::Down);
            }
            WM_LBUTTONUP => {
                tell(Mouse::Up); // before the next one: that it is let go is no loss
                let _ = ReleaseCapture();
            }
            WM_CAPTURECHANGED => push(Event::Hold(what, Mouse::Lost, 0, 0)),
            WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
            WM_SETCURSOR => {
                SetCursor(LoadCursorW(None, IDC_HAND).ok());
                return LRESULT(1);
            }
            WM_ERASEBKGND => return LRESULT(1),
            WM_GETOBJECT => return reads(h, wp, l).unwrap_or_else(|| DefWindowProcW(h, m, wp, l)),
            _ => return DefWindowProcW(h, m, wp, l),
        }
    }
    LRESULT(0)
}

pub(crate) fn make(here: HINSTANCE) -> Result<[HWND; 3]> {
    unsafe {
        RegisterClassExW(&WNDCLASSEXW { cbSize: size_of::<WNDCLASSEXW>() as u32, lpfnWndProc: Some(on_message), hInstance: here, lpszClassName: CLASS, ..Default::default() });
        let mut all = [HWND::default(); 3];
        for (i, h) in all.iter_mut().enumerate() {
            *h = CreateWindowExW(WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_NOREDIRECTIONBITMAP, CLASS, w!("Dive"), WS_POPUP, 0, 0, 1, 1, None, None, Some(here), None)?;
            SetWindowLongPtrW(*h, GWLP_USERDATA, i as isize);
            // nothing of it takes the mouse yet
            SetWindowRgn(*h, Some(CreateRectRgn(0, 0, 0, 0)), false);
        }
        Ok(all)
    }
}
/// Over this place on the screen. anew: it took no mouse until now.
pub(super) fn lay(h: HWND, [l, t, r, b]: [i32; 4], anew: bool) {
    unsafe {
        if anew {
            SetWindowRgn(h, None, false);
        }
        let _ = SetWindowPos(h, Some(HWND_TOPMOST), l, t, r - l, b - t, SWP_NOACTIVATE | SWP_SHOWWINDOW);
    }
}
/// It takes the mouse nowhere. stays: it is there all the same.
pub(super) fn lift(h: HWND, stays: bool) {
    unsafe {
        SetWindowRgn(h, Some(CreateRectRgn(0, 0, 0, 0)), false);
        let _ = ShowWindow(h, if stays { SW_SHOWNOACTIVATE } else { SW_HIDE });
    }
}
pub(super) fn hide(h: HWND) {
    unsafe {
        let _ = ShowWindow(h, SW_HIDE);
    }
}
pub(super) fn destroy(h: HWND) {
    unsafe {
        let _ = DestroyWindow(h);
    }
}
