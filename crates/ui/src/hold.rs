//! What the shape on the screen is clicked and carried with. The shape itself lets every click through, so where it rests a window lies over it that shows nothing
//! and takes the mouse there, and one over each answer next to a question. They are never larger than that, and gone while Dive clicks itself.
use crate::window::{Event, push, reads};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::{CreateRectRgn, SetWindowRgn};
use windows::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{Result, w};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum What {
    Dot = 0,
    Yes = 1,
    No = 2,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mouse {
    Move,
    Down,
    Up,
    /// something else took the mouse away in the middle of it
    Lost,
}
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

pub struct Holds {
    pub all: [HWND; 3],
    at: [Option<[i32; 4]>; 3],
    shown: bool,
}
impl Holds {
    pub fn new(here: HINSTANCE) -> Result<Holds> {
        unsafe {
            RegisterClassExW(&WNDCLASSEXW { cbSize: size_of::<WNDCLASSEXW>() as u32, lpfnWndProc: Some(on_message), hInstance: here, lpszClassName: CLASS, ..Default::default() });
            let mut all = [HWND::default(); 3];
            for (i, h) in all.iter_mut().enumerate() {
                *h = CreateWindowExW(WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_NOREDIRECTIONBITMAP, CLASS, w!("Dive"), WS_POPUP, 0, 0, 1, 1, None, None, Some(here), None)?;
                SetWindowLongPtrW(*h, GWLP_USERDATA, i as isize);
                // nothing of it takes the mouse yet
                SetWindowRgn(*h, Some(CreateRectRgn(0, 0, 0, 0)), false);
            }
            Ok(Holds { all, at: [None; 3], shown: false })
        }
    }
    /// The dot's window stays even where it takes no mouse: a screen reader finds Dive there.
    pub fn put(&mut self, to: [Option<[i32; 4]>; 3]) {
        for (i, h) in self.all.into_iter().enumerate() {
            if to[i] == self.at[i] && self.shown {
                continue;
            }
            unsafe {
                match to[i] {
                    Some([l, t, r, b]) => {
                        if self.at[i].is_none() || !self.shown {
                            SetWindowRgn(h, None, false);
                        }
                        let _ = SetWindowPos(h, Some(HWND_TOPMOST), l, t, r - l, b - t, SWP_NOACTIVATE | SWP_SHOWWINDOW);
                    }
                    None => {
                        SetWindowRgn(h, Some(CreateRectRgn(0, 0, 0, 0)), false);
                        let _ = ShowWindow(h, if i == 0 { SW_SHOWNOACTIVATE } else { SW_HIDE });
                    }
                }
            }
        }
        (self.at, self.shown) = (to, true);
    }
    /// None of them is there any more.
    pub fn hide(&mut self) {
        self.shown = false;
        for h in self.all {
            unsafe {
                let _ = ShowWindow(h, SW_HIDE);
            }
        }
    }
    pub fn on(&self, x: i32, y: i32) -> bool {
        self.shown && self.at.iter().flatten().any(|[l, t, r, b]| *l <= x && x < *r && *t <= y && y < *b)
    }
}
impl Drop for Holds {
    fn drop(&mut self) {
        for h in self.all {
            unsafe {
                let _ = DestroyWindow(h);
            }
        }
    }
}
