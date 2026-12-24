//! The icon next to the clock and its menu, on a thread of its own, so that an open menu does not hold up the rest.
use crate::paint::Shot;
use dive_types::{Value, json};
use parking_lot::Mutex;
use std::sync::Arc;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::{BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateBitmap, CreateDIBSection, DIB_RGB_COLORS, DeleteObject};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetThreadDpiAwarenessContext};
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{PCWSTR, w};

#[derive(Clone)]
pub struct Face {
    pub awake: Shot,
    pub asleep: Shot,
    pub listening: bool,
    /// only listens while a key is held: there is nothing to stop
    pub by_key: bool,
}
/// The shape as an icon: the dot, or the short line it is while it sleeps.
pub fn dot(size: u32, awake: bool) -> Shot {
    let (n, k) = (size as f32, size as f32 / 2.0);
    let (long, thick) = if awake { (0.0, 0.31 * n) } else { (0.27 * n, 0.105 * n) };
    let mut bgra = vec![0u8; (size * size * 4) as usize];
    for (i, p) in bgra.chunks_exact_mut(4).enumerate() {
        let (x, y) = ((i as u32 % size) as f32 + 0.5 - k, (i as u32 / size) as f32 + 0.5 - k);
        let a = (thick + 0.5 - (x.abs() - long).max(0.0).hypot(y)).clamp(0.0, 1.0);
        for (to, c) in p.iter_mut().zip([38.0, 84.0, 255.0, 255.0]) {
            *to = (c * a).round() as u8;
        }
    }
    Shot { w: size, h: size, bgra }
}
type Say = Arc<dyn Fn(&str, Value) + Send + Sync>;
struct Tray {
    face: Arc<Mutex<Option<Face>>>,
    say: Say,
    icon: Option<HICON>,
    there: bool,
    /// what Windows says when the task bar was started anew
    again: u32,
}
const CHANGED: u32 = WM_APP + 1;
const MOUSE: u32 = WM_APP + 2;
const LEAVE: u32 = WM_APP + 3;
const NIN_KEYSELECT: u32 = NIN_SELECT | 1;

pub struct Icon {
    face: Arc<Mutex<Option<Face>>>,
    window: Arc<Mutex<isize>>,
}
impl Icon {
    /// say: "open", "listen" with on or off, "quit".
    pub fn start(say: Say) -> Icon {
        let me = Icon { face: Default::default(), window: Default::default() };
        let (face, window) = (me.face.clone(), me.window.clone());
        let _ = std::thread::Builder::new().name("dive-tray".into()).spawn(move || unsafe { run(face, window, say) });
        me
    }
    pub fn show(&self, f: Face) {
        *self.face.lock() = Some(f);
        self.post(CHANGED);
    }
    fn post(&self, m: u32) {
        let h = *self.window.lock();
        if h != 0 {
            unsafe {
                let _ = PostMessageW(Some(HWND(h as _)), m, WPARAM(0), LPARAM(0));
            }
        }
    }
}
impl Drop for Icon {
    fn drop(&mut self) {
        self.post(LEAVE);
    }
}
unsafe fn run(face: Arc<Mutex<Option<Face>>>, window: Arc<Mutex<isize>>, say: Say) {
    unsafe {
        SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let here = GetModuleHandleW(None).map(|m| HINSTANCE(m.0)).unwrap_or_default();
        RegisterClassExW(&WNDCLASSEXW { cbSize: size_of::<WNDCLASSEXW>() as u32, lpfnWndProc: Some(on_message), hInstance: here, lpszClassName: w!("DiveTray"), ..Default::default() });
        let state = Box::into_raw(Box::new(Tray { face, say, icon: None, there: false, again: RegisterWindowMessageW(w!("TaskbarCreated")) }));
        let made = CreateWindowExW(WS_EX_TOOLWINDOW, w!("DiveTray"), w!("Dive"), WS_POPUP, 0, 0, 0, 0, None, None, Some(here), None);
        let Ok(h) = made else { return drop(Box::from_raw(state)) };
        SetWindowLongPtrW(h, GWLP_USERDATA, state as isize);
        *window.lock() = h.0 as isize;
        // what was to be shown before there was a window
        show(h, &mut *state);
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).as_bool() {
            DispatchMessageW(&m);
        }
        *window.lock() = 0;
        SetWindowLongPtrW(h, GWLP_USERDATA, 0);
        let t = Box::from_raw(state);
        let _ = Shell_NotifyIconW(NIM_DELETE, &data(h));
        if let Some(i) = t.icon {
            let _ = DestroyIcon(i);
        }
        let _ = DestroyWindow(h);
    }
}
fn data(h: HWND) -> NOTIFYICONDATAW {
    NOTIFYICONDATAW { cbSize: size_of::<NOTIFYICONDATAW>() as u32, hWnd: h, uID: 1, ..Default::default() }
}
unsafe fn show(h: HWND, t: &mut Tray) {
    unsafe {
        let Some(f) = t.face.lock().clone() else { return };
        let icon = make_icon(if f.listening || f.by_key { &f.awake } else { &f.asleep }).ok();
        let mut d = data(h);
        d.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP | NIF_SHOWTIP;
        d.uCallbackMessage = MOUSE;
        d.hIcon = icon.unwrap_or_default();
        for (to, c) in d.szTip.iter_mut().zip("Dive".encode_utf16()) {
            *to = c;
        }
        if !t.there || !Shell_NotifyIconW(NIM_MODIFY, &d).as_bool() {
            t.there = Shell_NotifyIconW(NIM_ADD, &d).as_bool();
            d.Anonymous.uVersion = NOTIFYICON_VERSION_4;
            let _ = Shell_NotifyIconW(NIM_SETVERSION, &d);
        }
        if let Some(i) = std::mem::replace(&mut t.icon, icon) {
            let _ = DestroyIcon(i);
        }
    }
}
/// A picture as an icon of Windows.
pub fn make_icon(s: &Shot) -> windows::core::Result<HICON> {
    unsafe {
        let (w, h) = (s.w as i32, s.h as i32);
        let info = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, biCompression: BI_RGB.0, ..Default::default() }, ..Default::default() };
        let mut bits = std::ptr::null_mut();
        let color = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0)?;
        std::ptr::copy_nonoverlapping(s.straight().as_ptr(), bits.cast::<u8>(), s.bgra.len());
        let mask = CreateBitmap(w, h, 1, 1, None);
        let icon = CreateIconIndirect(&ICONINFO { fIcon: true.into(), hbmMask: mask, hbmColor: color, ..Default::default() });
        let _ = (DeleteObject(color.into()), DeleteObject(mask.into()));
        icon
    }
}
/// Shows the menu, and gives back what was picked.
unsafe fn menu(h: HWND, f: &Face, x: i32, y: i32) -> windows::core::Result<i32> {
    unsafe {
        let m = CreatePopupMenu()?;
        AppendMenuW(m, MF_STRING, 1, w!("Open Dive"))?;
        AppendMenuW(m, if f.by_key { MF_STRING | MF_GRAYED } else { MF_STRING }, 2, if f.listening { w!("Stop listening") } else { w!("Start listening") })?;
        AppendMenuW(m, MF_SEPARATOR, 0, PCWSTR::null())?;
        AppendMenuW(m, MF_STRING, 3, w!("Quit"))?;
        // without this the menu stays when something else is clicked
        let _ = SetForegroundWindow(h);
        let picked = TrackPopupMenu(m, TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_BOTTOMALIGN, x, y, None, h, None);
        let _ = PostMessageW(Some(h), WM_NULL, WPARAM(0), LPARAM(0));
        let _ = DestroyMenu(m);
        Ok(picked.0)
    }
}
extern "system" fn on_message(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        let t = GetWindowLongPtrW(h, GWLP_USERDATA) as *mut Tray;
        if t.is_null() {
            return DefWindowProcW(h, m, w, l);
        }
        // only this thread has it, and nothing below keeps it across a menu
        match m {
            CHANGED => show(h, &mut *t),
            _ if m == (*t).again => {
                (*t).there = false;
                show(h, &mut *t);
            }
            LEAVE => PostQuitMessage(0),
            MOUSE => {
                let (face, say) = ((*t).face.lock().clone(), (*t).say.clone());
                match (l.0 & 0xffff) as u32 {
                    NIN_SELECT | NIN_KEYSELECT => say("open", Value::Null),
                    WM_CONTEXTMENU => {
                        if let Some(f) = face {
                            match menu(h, &f, (w.0 & 0xffff) as i16 as i32, ((w.0 >> 16) & 0xffff) as i16 as i32) {
                                Ok(1) => say("open", Value::Null),
                                Ok(2) => say("listen", json!(!f.listening)),
                                Ok(3) => say("quit", Value::Null),
                                _ => {}
                            }
                        }
                    }
                    _ => {}
                }
            }
            _ => return DefWindowProcW(h, m, w, l),
        }
        LRESULT(0)
    }
}
