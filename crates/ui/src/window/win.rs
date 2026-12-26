//! Windows: a window without a frame, a picture that the graphics card puts on the screen, and a thread that waits for messages.
use super::*;
use crate::paint::{Canvas, Vector2, pixels};
use accesskit::{ActivationHandler, TreeUpdate};
use accesskit_windows::Adapter;
use std::cell::Cell;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct2D::{D2D1_ANTIALIAS_MODE_ALIASED, ID2D1DeviceContext};
use windows::Win32::Graphics::Direct2D::Common::D2D_RECT_F;
use windows::Win32::Graphics::DirectComposition::*;
use windows::Win32::Graphics::Dwm::DwmFlush;
use windows::Win32::Graphics::Dxgi::Common::{DXGI_ALPHA_MODE_PREMULTIPLIED, DXGI_FORMAT_B8G8R8A8_UNORM};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::DataExchange::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Memory::*;
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
use windows::Win32::System::Threading::{CreateEventW, SetEvent};
use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent};
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Input::Ime::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{PCWSTR, w};

/// A place on the screen, in its pixels.
pub(crate) use windows::Win32::Foundation::RECT as Area;
/// A window, and a screen.
pub(crate) use windows::Win32::Foundation::HWND as Hand;
pub(super) use windows::Win32::Graphics::Gdi::HMONITOR as Screen;
/// A key, and whether it is still held since the last time.
pub(super) type Press = (u16, bool);

/// Set when there is something for the thread to do.
pub(super) struct Bell(isize);
impl Bell {
    pub(super) fn new() -> Bell {
        Bell(unsafe { CreateEventW(None, false, false, PCWSTR::null()) }.map_or(0, |h| h.0 as isize))
    }
    pub(super) fn ring(&self) {
        unsafe {
            let _ = SetEvent(HANDLE(self.0 as _));
        }
    }
}
impl Drop for Bell {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(HANDLE(self.0 as _));
        }
    }
}
/// The thread all of it is on.
pub(super) struct Runs(Option<std::thread::JoinHandle<()>>);
impl Runs {
    pub(super) fn start(post: Arc<Post>, to: std::sync::mpsc::Sender<(String, Value)>, at_once: Call, options: Options) -> Runs {
        Runs(std::thread::Builder::new().name("dive-ui".into()).spawn(move || {
            if let Err(e) = Window::run(post, to.clone(), at_once, options) {
                let _ = to.send(("broken".into(), json!(e.message().to_string())));
            }
        }).ok())
    }
    pub(super) fn end(&mut self) {
        // called from inside of a call it must not wait for itself
        if let Some(t) = self.0.take().filter(|t| t.thread().id() != std::thread::current().id()) {
            let _ = t.join();
        }
    }
}
/// What only Windows needs.
pub(super) struct Own {
    here: HINSTANCE,
    marks: Vec<HICON>,
}

// ---- messages ----

thread_local! {
    static CURSOR: Cell<Cursor> = const { Cell::new(Cursor::Arrow) };
    static HIGH: Cell<u16> = const { Cell::new(0) };
    /// the one at the shape, and the one of the window
    static READERS: RefCell<Vec<(isize, Adapter)>> = const { RefCell::new(vec![]) };
}
/// Answers a screen reader that asks for what is in a window.
pub(crate) fn reads(h: HWND, wp: WPARAM, l: LPARAM) -> Option<LRESULT> {
    // the reader's own code must not be asked while it is telling something
    let answer = READERS.with(|r| r.try_borrow_mut().ok().and_then(|mut r| r.iter_mut().find(|r| r.0 == h.0 as isize).and_then(|(_, a)| a.handle_wm_getobject(accesskit_windows::WPARAM(wp.0), accesskit_windows::LPARAM(l.0), &mut Later))));
    answer.map(|a| LRESULT(Into::<accesskit_windows::LRESULT>::into(a).0))
}
pub(super) fn read_out(h: HWND, tree: impl FnOnce() -> TreeUpdate) {
    let events = READERS.with(|r| r.borrow_mut().iter_mut().find(|r| r.0 == h.0 as isize).and_then(|(_, a)| a.update_if_active(tree)));
    if let Some(e) = events {
        e.raise();
    }
}
/// The window has the keyboard, or lost it.
pub(super) fn tell_readers(h: HWND, on: bool) {
    let events = READERS.with(|r| r.borrow_mut().iter_mut().find(|r| r.0 == h.0 as isize).and_then(|(_, a)| a.update_window_focus_state(on)));
    if let Some(e) = events {
        e.raise();
    }
}
/// From Dive's pixels to those a reader is told.
pub(super) fn for_readers(_: HWND, scale: f32) -> f32 {
    scale
}
struct Later;
impl ActivationHandler for Later {
    fn request_initial_tree(&mut self) -> Option<TreeUpdate> {
        push(Event::Reader);
        None
    }
}
struct Acts(Arc<Post>, bool);
impl accesskit::ActionHandler for Acts {
    fn do_action(&mut self, a: ActionRequest) {
        self.0.put(In::Act(self.1, a));
    }
}
fn place_of(l: LPARAM) -> (i32, i32) {
    ((l.0 & 0xffff) as i16 as i32, ((l.0 >> 16) & 0xffff) as i16 as i32)
}
/// What an input method has written so far, or in the end.
unsafe fn ime_text(c: HIMC, what: IME_COMPOSITION_STRING) -> Option<String> {
    unsafe {
        let n = ImmGetCompositionStringW(c, what, None, 0);
        if n < 0 {
            return None;
        }
        let mut b = vec![0u16; n as usize / 2];
        ImmGetCompositionStringW(c, what, Some(b.as_mut_ptr().cast()), n as u32);
        Some(String::from_utf16_lossy(&b))
    }
}
/// Only notes what happened. It is dealt with after, because some calls get here while Dive is in the middle of something.
extern "system" fn on_message(h: HWND, m: u32, wp: WPARAM, l: LPARAM) -> LRESULT {
    let (x, y) = place_of(l);
    unsafe {
        match m {
            WM_MOUSEMOVE => {
                let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 };
                let _ = TrackMouseEvent(&mut t);
                let mut at = POINT { x, y };
                let _ = ClientToScreen(h, &mut at);
                push(Event::Move(x, y, at.x, at.y));
            }
            WM_MOUSELEAVE => push(Event::Left),
            WM_LBUTTONDOWN => {
                SetCapture(h);
                push(Event::Down(x, y, GetMessageTime() as u32));
            }
            WM_LBUTTONUP => {
                push(Event::Up(x, y)); // before the next one: that it is let go is no loss
                let _ = ReleaseCapture();
            }
            WM_MOUSEWHEEL => {
                let mut at = POINT { x, y };
                let _ = ScreenToClient(h, &mut at);
                let (turns, mut lines) = (((wp.0 >> 16) & 0xffff) as i16 as f32 / 120.0, 3u32);
                let _ = SystemParametersInfoW(SPI_GETWHEELSCROLLLINES, 0, Some((&raw mut lines).cast()), Default::default());
                push(Event::Wheel(at.x, at.y, -turns * lines.min(20) as f32 * 100.0 / 3.0, false));
            }
            WM_SETCURSOR if (l.0 & 0xffff) as u32 == HTCLIENT => {
                let name = match CURSOR.get() {
                    Cursor::Arrow => IDC_ARROW,
                    Cursor::Hand => IDC_HAND,
                    Cursor::Text => IDC_IBEAM,
                    Cursor::Pulls(x, y) => if x == 0 { IDC_SIZENS } else if y == 0 { IDC_SIZEWE } else if x == y { IDC_SIZENWSE } else { IDC_SIZENESW },
                };
                SetCursor(LoadCursorW(None, name).ok());
                return LRESULT(1);
            }
            WM_KEYDOWN => push(Event::Key((wp.0 as u16, l.0 & (1 << 30) != 0))),
            WM_CHAR => {
                let c = wp.0 as u16;
                if (0xd800..0xdc00).contains(&c) {
                    HIGH.set(c);
                } else {
                    let both = [HIGH.replace(0), c];
                    let s = String::from_utf16_lossy(if (0xdc00..0xe000).contains(&c) { &both } else { &both[1..] });
                    if !s.chars().any(char::is_control) {
                        push(Event::Text(s));
                    }
                }
            }
            WM_IME_SETCONTEXT => return DefWindowProcW(h, m, wp, LPARAM(l.0 & !(ISC_SHOWUICOMPOSITIONWINDOW as isize))),
            WM_IME_STARTCOMPOSITION => push(Event::Compose(Some((String::new(), 0)))),
            WM_IME_ENDCOMPOSITION => push(Event::Compose(None)),
            WM_IME_COMPOSITION => {
                let c = ImmGetContext(h);
                if l.0 as u32 & GCS_RESULTSTR.0 != 0 {
                    if let Some(s) = ime_text(c, GCS_RESULTSTR) {
                        push(Event::Text(s));
                    }
                }
                if l.0 as u32 & GCS_COMPSTR.0 != 0 {
                    let at = ImmGetCompositionStringW(c, GCS_CURSORPOS, None, 0).max(0) as usize;
                    push(Event::Compose(ime_text(c, GCS_COMPSTR).map(|s| (s, at))));
                }
                let _ = ImmReleaseContext(h, c);
            }
            WM_ACTIVATE => {
                push(Event::Active(wp.0 & 0xffff != 0));
                return DefWindowProcW(h, m, wp, l);
            }
            WM_SIZE => push(Event::Size),
            WM_DPICHANGED => push(Event::Dpi((wp.0 & 0xffff) as u32)),
            WM_CLOSE => push(Event::Close),
            WM_DISPLAYCHANGE | WM_SETTINGCHANGE => push(Event::Screens),
            WM_GETOBJECT => return reads(h, wp, l).unwrap_or_else(|| DefWindowProcW(h, m, wp, l)),
            WM_ERASEBKGND => return LRESULT(1),
            _ => return DefWindowProcW(h, m, wp, l),
        }
    }
    LRESULT(0)
}
extern "system" fn on_front(_: HWINEVENTHOOK, _: u32, _: HWND, _: i32, _: i32, _: u32, _: u32) {
    push(Event::Front);
}

// ---- the picture ----

/// What the picture is drawn into, and what puts it on the screen.
pub(super) struct Glass {
    device: IDCompositionDesktopDevice,
    _target: IDCompositionTarget,
    visual: IDCompositionVisual2,
    surface: Option<(IDCompositionVirtualSurface, i32, i32)>,
}
impl Glass {
    pub(super) fn new(p: &Paint, h: HWND) -> Result<Glass> {
        unsafe {
            let device: IDCompositionDesktopDevice = DCompositionCreateDevice2(&p.device)?;
            let target = device.CreateTargetForHwnd(h, true)?;
            let visual = device.CreateVisual()?;
            target.SetRoot(&visual)?;
            Ok(Glass { device, _target: target, visual, surface: None })
        }
    }
    /// Draws one part of the window anew.
    /// off: where the corner of what is drawn is in the window. part: None is all of it, with what is around it.
    pub(super) fn draw(&mut self, app: &App, scale: f32, (w, h): (i32, i32), off: (i32, i32), part: Option<Rect>) -> Result<()> {
        unsafe {
            let fresh = self.surface.as_ref().is_none_or(|s| (s.1, s.2) != (w, h));
            if fresh {
                let s = self.device.CreateVirtualSurface(w as u32, h as u32, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_ALPHA_MODE_PREMULTIPLIED)?;
                self.visual.SetContent(&s)?;
                self.surface = Some((s, w, h));
            }
            let Some((surface, _, _)) = &self.surface else { return Ok(()) };
            let r = match part.filter(|_| !fresh) {
                Some(p) => {
                    let [left, top, right, bottom] = pixels(Rect::new(p.x + off.0 as f32 / scale, p.y + off.1 as f32 / scale, p.w, p.h), scale, w, h);
                    RECT { left, top, right, bottom }
                }
                None => RECT { left: 0, top: 0, right: w, bottom: h },
            };
            if r.right <= r.left || r.bottom <= r.top {
                return Ok(());
            }
            let mut at = POINT::default();
            let dc: ID2D1DeviceContext = surface.BeginDraw(Some(&r), &mut at)?;
            // the picture may lie anywhere on a larger sheet, next to those of others
            let edge = D2D_RECT_F { left: at.x as f32, top: at.y as f32, right: (at.x + r.right - r.left) as f32, bottom: (at.y + r.bottom - r.top) as f32 };
            dc.SetDpi(96.0, 96.0);
            dc.SetTransform(&windows_numerics::Matrix3x2::identity());
            dc.PushAxisAlignedClip(&edge, D2D1_ANTIALIAS_MODE_ALIASED);
            dc.Clear(None);
            let drawn = Canvas::new(&app.p, &dc, Vector2::new((at.x - r.left + off.0) as f32, (at.y - r.top + off.1) as f32), scale).map(|c| app.draw(&c));
            dc.PopAxisAlignedClip();
            surface.EndDraw()?;
            drawn?;
            self.device.Commit()
        }
    }
}

// ---- windows and screens ----

fn wide(name: &str) -> Vec<u16> {
    name.encode_utf16().chain([0]).collect()
}
pub(super) fn calm() -> bool {
    let mut on = windows::core::BOOL(1);
    unsafe {
        let _ = SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, Some((&raw mut on).cast()), Default::default());
    }
    !on.as_bool()
}
/// The whole screen, and the part of it that the task bar leaves.
pub(super) fn monitor(m: HMONITOR) -> (RECT, RECT) {
    let mut i = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    unsafe {
        let _ = GetMonitorInfoW(m, &mut i);
    }
    (i.rcMonitor, i.rcWork)
}
/// Whether windows are to be dark here.
pub(super) fn dark() -> bool {
    let (mut light, mut n) = (1u32, 4u32);
    unsafe {
        let _ = RegGetValueW(HKEY_CURRENT_USER, w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"), w!("AppsUseLightTheme"), RRF_RT_REG_DWORD, None, Some((&raw mut light).cast()), Some(&mut n));
    }
    light == 0
}
/// Milliseconds the caret shows and does not, 0: it does not blink.
pub(super) fn blink() -> f64 {
    let t = unsafe { GetCaretBlinkTime() };
    if t == u32::MAX { 0.0 } else { t as f64 }
}
pub(super) fn tray_size() -> u32 {
    unsafe { GetSystemMetricsForDpi(SM_CXSMICON, GetDpiForSystem()) }.max(16) as u32
}
pub(super) fn number(h: HWND) -> isize {
    h.0 as isize
}
/// The window that has the keyboard.
pub(super) fn front() -> HWND {
    unsafe { GetForegroundWindow() }
}
/// The window behind has the keyboard from this moment on.
pub(super) fn give_back(_: HWND, to: HWND) {
    unsafe {
        let _ = SetForegroundWindow(to);
    }
}
pub(super) fn is_small(h: HWND) -> bool {
    unsafe { IsIconic(h) }.as_bool()
}
pub(super) fn screen_at(x: i32, y: i32) -> HMONITOR {
    unsafe { MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST) }
}
pub(super) fn screen_of(h: HWND) -> HMONITOR {
    unsafe { MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST) }
}
/// The one that is worked on.
pub(super) fn screen_in_use() -> HMONITOR {
    unsafe { MonitorFromWindow(GetForegroundWindow(), MONITOR_DEFAULTTOPRIMARY) }
}
pub(super) fn where_is(h: HWND) -> Option<RECT> {
    let mut r = RECT::default();
    unsafe { GetWindowRect(h, &mut r) }.is_ok().then_some(r)
}
pub(super) fn put_at(h: HWND, a: RECT) {
    unsafe {
        let _ = SetWindowPos(h, None, a.left, a.top, a.right - a.left, a.bottom - a.top, SWP_NOZORDER | SWP_NOACTIVATE);
    }
}
/// Where a window that they carry or pull may go: anywhere.
pub(super) fn in_reach(a: RECT, _: (i32, i32)) -> RECT {
    a
}
/// front: with the keyboard in it. quiet: for a test, which leaves the keyboard alone.
pub(super) fn show(h: HWND, front: bool, quiet: bool) {
    unsafe {
        if quiet {
            let _ = ShowWindow(h, SW_SHOWNOACTIVATE);
            return;
        }
        if IsIconic(h).as_bool() {
            let _ = ShowWindow(h, if front { SW_RESTORE } else { SW_SHOWNOACTIVATE });
        } else if !IsWindowVisible(h).as_bool() {
            let _ = ShowWindow(h, if front { SW_SHOW } else { SW_SHOWNOACTIVATE });
        }
        if front {
            let _ = SetForegroundWindow(h);
            let _ = SetFocus(Some(h));
        } else {
            let _ = SetWindowPos(h, Some(HWND_TOP), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
        }
    }
}
/// Whether it lies over the windows of all others.
pub(super) fn lie_over(h: HWND, on: bool) {
    unsafe {
        let _ = SetWindowPos(h, Some(if on { HWND_TOPMOST } else { HWND_NOTOPMOST }), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
    }
}
/// Up from under the others, for one that does not lie over all of them.
pub(super) fn raise(h: HWND) {
    // Windows lets nobody take the front, but everybody lie on top for a moment
    lie_over(h, true);
    lie_over(h, false);
    show(h, true, false);
}
/// Takes these off the screen at once, from any thread. Whether one of them was there.
pub(super) fn hidden(all: [isize; 3]) -> bool {
    let mut there = false;
    for h in all {
        let h = HWND(h as _);
        unsafe {
            if !h.is_invalid() && IsWindowVisible(h).as_bool() {
                there = true;
                let _ = ShowWindow(h, SW_HIDE);
            }
        }
    }
    there
}
pub(super) fn point_with(c: Cursor) {
    CURSOR.set(c);
}
/// When and where the last click was and how many followed each other, and the same with a new one.
pub(super) fn clicks((last, lx, ly, n): (u32, i32, i32, u32), (time, x, y): (u32, i32, i32)) -> (u32, i32, i32, u32) {
    let (quick, near) = unsafe { (GetDoubleClickTime(), GetSystemMetrics(SM_CXDOUBLECLK)) };
    let n = if time.wrapping_sub(last) <= quick && (x - lx).abs() <= near && (y - ly).abs() <= near { n % 3 + 1 } else { 1 };
    (time, x, y, n)
}

impl Window {
    fn run(post: Arc<Post>, to: std::sync::mpsc::Sender<(String, Value)>, at_once: Call, options: Options) -> windows::core::Result<()> {
        unsafe {
            SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            let here = HINSTANCE(GetModuleHandleW(None)?.0);
            RegisterClassExW(&WNDCLASSEXW { cbSize: size_of::<WNDCLASSEXW>() as u32, lpfnWndProc: Some(on_message), hInstance: here, lpszClassName: w!("DiveWindow"), ..Default::default() });
            let holds = Holds::new(crate::hold::make(here)?);
            let dot = holds.all[0];
            READERS.with(|r| r.borrow_mut().push((dot.0 as isize, Adapter::new(accesskit_windows::HWND(dot.0), false, Acts(post.clone(), true)))));
            let hook = options.corner.is_none().then(|| SetWinEventHook(EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND, None, Some(on_front), 0, 0, WINEVENT_OUTOFCONTEXT));
            let mut me = Window::new(post, to, at_once, options, Own { here, marks: vec![] }, holds);
            me.live();
            if let Some(h) = hook {
                let _ = UnhookWinEvent(h);
            }
            drop(me.icon.take());
            me.shut();
            READERS.with(|r| r.borrow_mut().clear());
            Ok(())
        }
    }
    fn live(&mut self) {
        let bell = HANDLE(self.post.bell.0 as _);
        loop {
            let mut m = MSG::default();
            unsafe {
                while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                    let _ = TranslateMessage(&m);
                    DispatchMessageW(&m);
                }
            }
            let Some(wait) = self.turn() else { return };
            if wait == 0 {
                // as fast as the screen shows pictures. With no screen there may be nothing to wait for
                let t = Instant::now();
                if unsafe { DwmFlush() }.is_ok() && t.elapsed() >= Duration::from_micros(300) { continue }
            }
            unsafe { MsgWaitForMultipleObjectsEx(Some(&[bell]), if wait == 0 { 4 } else { wait }, QS_ALLINPUT, MWMO_INPUTAVAILABLE) };
        }
    }
    /// The screen waits for the picture, and not the other way around.
    pub(super) fn ready(&self) -> bool {
        true
    }
    pub(super) fn pixels(&self, screen: Screen) -> f32 {
        let (mut dpi, mut same) = (96, 96);
        unsafe {
            let _ = GetDpiForMonitor(screen, MDT_EFFECTIVE_DPI, &mut dpi, &mut same);
        }
        self.options.dpi.unwrap_or(dpi) as f32 / 96.0
    }
    /// Makes the window itself. Nothing shows it yet.
    pub(super) fn frame(&mut self, a: RECT, k: f32) -> windows::core::Result<HWND> {
        unsafe {
            let quiet = if self.options.corner.is_some() { WS_EX_NOACTIVATE } else { WS_EX_TOPMOST };
            let h = CreateWindowExW(WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOOLWINDOW | quiet, w!("DiveWindow"), w!("Dive"), WS_POPUP, a.left, a.top, a.right - a.left, a.bottom - a.top, None, None, Some(self.own.here), None)?;
            READERS.with(|r| r.borrow_mut().push((h.0 as isize, Adapter::new(accesskit_windows::HWND(h.0), false, Acts(self.post.clone(), false)))));
            for (big, metric) in [(ICON_SMALL, SM_CXSMICON), (ICON_BIG, SM_CXICON)] {
                if let Ok(i) = tray::make_icon(&tray::dot(GetSystemMetricsForDpi(metric, (k * 96.0) as u32).max(16) as u32, true)) {
                    SendMessageW(h, WM_SETICON, Some(WPARAM(big as usize)), Some(LPARAM(i.0 as isize)));
                    self.own.marks.push(i);
                }
            }
            Ok(h)
        }
    }
    /// Takes the window away for good.
    pub(super) fn gone(&mut self, h: HWND) {
        unsafe {
            READERS.with(|a| a.borrow_mut().retain(|a| a.0 != h.0 as isize));
            let _ = DestroyWindow(h);
            for i in self.own.marks.drain(..) {
                let _ = DestroyIcon(i);
            }
        }
    }
    /// It was carried to a screen with other pixels. It stays where the mouse has it and gets as large as it is there.
    pub(super) fn other_pixels(&mut self, dpi: u32) {
        let Some(r) = &mut self.room else { return };
        let scale = self.options.dpi.unwrap_or(dpi) as f32 / 96.0;
        if scale != r.scale && r.app.open {
            r.scale = scale;
            (r.panel.right, r.panel.bottom) = (r.panel.left + (r.app.inner.0 * scale) as i32, r.panel.top + (r.app.inner.1 * scale) as i32);
            if let Some(p) = &mut r.pulled { p.2 = RECT { right: p.2.left + r.panel.right - r.panel.left, bottom: p.2.top + r.panel.bottom - r.panel.top, ..p.2 } }
            r.app.change();
            self.fit(false);
        }
    }

    // ---- the keyboard ----

    /// An input method only helps where text is written, and never with a key.
    pub(super) fn input_method(&mut self) {
        let Some(r) = &mut self.room else { return };
        let on = r.app.focus != KEY && r.app.field().is_some();
        if r.ime != Some(on) {
            r.ime = Some(on);
            unsafe {
                let _ = ImmAssociateContextEx(r.h, HIMC::default(), if on { IACE_DEFAULT } else { 0 });
            }
        }
    }
    /// Its list of words goes next to the caret.
    pub(super) fn place_input_method(&self) {
        let Some(room) = &self.room else { return };
        let (r, s) = (room.app.caret_at, room.scale);
        let px = |v: f32| (v * s).round() as i32;
        let r = Rect::new(r.x + room.app.off.0, r.y + room.app.off.1, r.w, r.h);
        let (at, whole) = (POINT { x: px(r.x), y: px(r.y) }, RECT { left: px(r.x), top: px(r.y), right: px(r.right()), bottom: px(r.bottom()) });
        unsafe {
            let c = ImmGetContext(room.h);
            let _ = ImmSetCompositionWindow(c, &COMPOSITIONFORM { dwStyle: CFS_POINT, ptCurrentPos: at, rcArea: whole });
            let _ = ImmSetCandidateWindow(c, &CANDIDATEFORM { dwIndex: 0, dwStyle: CFS_EXCLUDE, ptCurrentPos: at, rcArea: whole });
            let _ = ImmReleaseContext(room.h, c);
        }
    }
    pub(super) fn keys_held() -> Held {
        let on = |k: VIRTUAL_KEY| unsafe { GetKeyState(k.0 as i32) } < 0;
        // the right Alt key of many keyboards says Ctrl too
        Held { shift: on(VK_SHIFT), ctrl: on(VK_CONTROL) && !on(VK_MENU) }
    }
    pub(super) fn key(&mut self, (k, again): Press) {
        let held = Self::keys_held();
        self.eat = false;
        let key = match VIRTUAL_KEY(k) {
            VK_TAB => Key::Tab,
            VK_RETURN => Key::Enter,
            VK_SPACE => Key::Space,
            VK_ESCAPE => Key::Esc,
            VK_LEFT => Key::Left,
            VK_RIGHT => Key::Right,
            VK_UP => Key::Up,
            VK_DOWN => Key::Down,
            VK_HOME => Key::Home,
            VK_END => Key::End,
            VK_PRIOR => Key::PageUp,
            VK_NEXT => Key::PageDown,
            VK_BACK => Key::Back,
            VK_DELETE if held.shift => return self.copy(true),
            VK_DELETE => Key::Delete,
            VK_INSERT if held.ctrl => return self.copy(false),
            VK_INSERT if held.shift => return self.paste(),
            VIRTUAL_KEY(c @ 0x41..=0x5a) if held.ctrl => match c as u8 {
                b'C' => return self.copy(false),
                b'X' => return self.copy(true),
                b'V' => return self.paste(),
                c => Key::Letter(c.to_ascii_lowercase() as char),
            },
            _ => return,
        };
        // a space that pressed a button is not written into the field that comes after
        let button = key == Key::Space && self.room.as_mut().is_some_and(|r| r.app.field().is_none());
        self.eat = self.press(key, held, again) && button;
    }
    /// Opens the clipboard. Another program may have it for a moment, such as one that keeps what was copied.
    fn clipboard(&self) -> bool {
        (0..5).any(|n| {
            if n > 0 {
                std::thread::sleep(Duration::from_millis(5));
            }
            unsafe { OpenClipboard(self.room.as_ref().map(|r| r.h)) }.is_ok()
        })
    }
    pub(super) fn keep(&self, s: &str) {
        unsafe {
            if self.clipboard() {
                let _ = EmptyClipboard();
                let s = wide(s);
                if let Ok(m) = GlobalAlloc(GMEM_MOVEABLE, s.len() * 2) {
                    let to = GlobalLock(m).cast::<u16>();
                    if !to.is_null() {
                        std::ptr::copy_nonoverlapping(s.as_ptr(), to, s.len());
                        let _ = GlobalUnlock(m);
                        // the clipboard has the memory from here on
                        let _ = SetClipboardData(CF_UNICODETEXT, Some(HANDLE(m.0)));
                    }
                }
                let _ = CloseClipboard();
            }
        }
    }
    /// What was copied last.
    pub(super) fn kept(&self) -> String {
        let mut s = String::new();
        unsafe {
            if self.clipboard() {
                if let Ok(h) = GetClipboardData(CF_UNICODETEXT) {
                    let m = HGLOBAL(h.0);
                    let from = GlobalLock(m).cast::<u16>();
                    if !from.is_null() {
                        let most = GlobalSize(m) / 2;
                        let all = std::slice::from_raw_parts(from, most.min(20_000));
                        s = String::from_utf16_lossy(&all[..all.iter().position(|c| *c == 0).unwrap_or(all.len())]);
                        let _ = GlobalUnlock(m);
                    }
                }
                let _ = CloseClipboard();
            }
        }
        s
    }
}
const CF_UNICODETEXT: u32 = 13;
const WM_MOUSELEAVE: u32 = 0x2a3;
