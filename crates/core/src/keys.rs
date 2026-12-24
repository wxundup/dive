//! The talk key and Escape, wherever they are pressed. Windows tells about each key after it went where it belongs (raw input), so this
//! cannot slow typing down as a keyboard hook would, and between two keys nothing runs. Python asked for the state of both keys a hundred times a second.
use std::cell::RefCell;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
use windows::Win32::UI::Input::{GetRawInputData, HRAWINPUT, RAWINPUT, RAWINPUTDEVICE, RAWINPUTHEADER, RID_INPUT, RIDEV_INPUTSINK, RIM_TYPEKEYBOARD, RegisterRawInputDevices};
use windows::Win32::UI::WindowsAndMessaging::{CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetMessageW, HWND_MESSAGE, MSG, PostMessageW, PostQuitMessage, RI_KEY_BREAK, RI_KEY_E0, RegisterClassW, WINDOW_EX_STYLE, WINDOW_STYLE, WM_CLOSE, WM_DESTROY, WM_INPUT, WNDCLASSW};
use windows::core::w;

/// Letters and signs that came from a keyboard, not from a program such as Dive.
pub static THEIRS: AtomicU64 = AtomicU64::new(0);

/// Hears (key code, whether it is down). It holds nobody up, so it has to return at once.
/// The key, whether it went down, and whether it was typed by hand: a letter or the like, on a real keyboard.
pub type OnKey = Box<dyn Fn(u16, bool, bool) + Send>;
thread_local!(static ON_KEY: RefCell<Option<OnKey>> = const { RefCell::new(None) });

/// Whether a key is down now.
pub fn down(vk: u16) -> bool {
    unsafe { GetAsyncKeyState(vk as i32) as u16 & 0x8000 != 0 }
}

/// The code that tells right from left, which Windows leaves out here.
pub fn side(vk: u16, scan: u16, second: bool) -> u16 {
    match (vk, second) {
        (0x10, _) => if scan == 0x36 { 0xA1 } else { 0xA0 },
        (0x11, _) => if second { 0xA3 } else { 0xA2 },
        (0x12, _) => if second { 0xA5 } else { 0xA4 },
        _ => vk,
    }
}

unsafe extern "system" fn heard(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match msg {
        WM_INPUT => {
            let mut input = RAWINPUT::default();
            let mut size = size_of::<RAWINPUT>() as u32;
            // SAFETY: the structure is as large as said, and the kind says which part of the union was filled in.
            unsafe {
                if GetRawInputData(HRAWINPUT(l.0 as _), RID_INPUT, Some((&raw mut input).cast()), &mut size, size_of::<RAWINPUTHEADER>() as u32) != u32::MAX && input.header.dwType == RIM_TYPEKEYBOARD.0 {
                    let k = input.data.keyboard;
                    let vk = side(k.VKey, k.MakeCode, k.Flags as u32 & RI_KEY_E0 != 0);
                    let down = k.Flags as u32 & RI_KEY_BREAK == 0;
                    let theirs = down && !input.header.hDevice.is_invalid() && !matches!(vk, 0x10..=0x14 | 0x5B..=0x5D | 0xA0..=0xB7);
                    if theirs {
                        THEIRS.fetch_add(1, Relaxed);
                    }
                    ON_KEY.with_borrow(|f| if let Some(f) = f { f(vk, down, theirs) });
                }
            }
        }
        WM_CLOSE => unsafe { let _ = DestroyWindow(hwnd); },
        WM_DESTROY => unsafe { PostQuitMessage(0) },
        _ => {}
    }
    unsafe { DefWindowProcW(hwnd, msg, w, l) }
}

/// Listens until it is dropped.
pub struct Keys {
    window: isize,
    thread: Option<std::thread::JoinHandle<()>>,
}
impl Keys {
    /// None when Windows does not allow it.
    pub fn listen(f: OnKey) -> Option<Self> {
        let (to, from) = std::sync::mpsc::channel();
        let thread = std::thread::Builder::new().name("keys".into()).spawn(move || {
            // SAFETY: the window belongs to this thread and is used by nobody else.
            unsafe {
                let open = || -> windows::core::Result<HWND> {
                    let me = GetModuleHandleW(None)?.into();
                    let class = WNDCLASSW { lpfnWndProc: Some(heard), hInstance: me, lpszClassName: w!("DiveKeys"), ..Default::default() };
                    RegisterClassW(&class); // it is there already when a second core starts
                    let window = CreateWindowExW(WINDOW_EX_STYLE(0), w!("DiveKeys"), w!(""), WINDOW_STYLE(0), 0, 0, 0, 0, Some(HWND_MESSAGE), None, Some(me), None)?;
                    // all keyboards, also while another window has the focus
                    RegisterRawInputDevices(&[RAWINPUTDEVICE { usUsagePage: 1, usUsage: 6, dwFlags: RIDEV_INPUTSINK, hwndTarget: window }], size_of::<RAWINPUTDEVICE>() as u32)?;
                    Ok(window)
                };
                let window = open();
                ON_KEY.set(Some(f));
                let _ = to.send(window.as_ref().ok().map(|w| w.0 as isize));
                if window.is_ok() {
                    let mut m = MSG::default();
                    while GetMessageW(&mut m, None, 0, 0).0 > 0 {
                        DispatchMessageW(&m);
                    }
                }
                ON_KEY.set(None);
            }
        }).ok()?;
        Some(Self { window: from.recv().ok()??, thread: Some(thread) })
    }
}
impl Drop for Keys {
    fn drop(&mut self) {
        unsafe { let _ = PostMessageW(Some(HWND(self.window as _)), WM_CLOSE, WPARAM(0), LPARAM(0)); }
        if let Some(t) = self.thread.take().filter(|t| t.thread().id() != std::thread::current().id()) {
            let _ = t.join();
        }
    }
}
