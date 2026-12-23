//! Dive on the screen. Two windows of the same size at the top of the screen: one shows the picture and lets every click through,
//! the other shows nothing, is cut to the character and the bar, and takes the mouse and the keyboard there.
//! So nothing has to ask all the time where the mouse is, and at rest nothing runs at all.
use crate::app::{App, Cursor, Held, Key};
use crate::boxes::Use;
use crate::paint::{Canvas, Paint, Rect, Vector2, pixels};
use crate::panel::KEY;
use crate::tray::{Face, Icon};
use crate::{pip, reader};
use accesskit::{ActionRequest, ActivationHandler, TreeUpdate};
use accesskit_windows::Adapter;
use dive_types::{Value, json};
use parking_lot::Mutex;
use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::sync::Arc;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct2D::{D2D1_ANTIALIAS_MODE_ALIASED, ID2D1DeviceContext};
use windows::Win32::Graphics::Direct2D::Common::D2D_RECT_F;
use windows::Win32::Graphics::DirectComposition::*;
use windows::Win32::Graphics::Dwm::{DWMWA_TRANSITIONS_FORCEDISABLED, DwmFlush, DwmSetWindowAttribute};
use windows::Win32::Graphics::Dxgi::Common::{DXGI_ALPHA_MODE_PREMULTIPLIED, DXGI_FORMAT_B8G8R8A8_UNORM};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::DataExchange::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Memory::*;
use windows::Win32::System::Threading::{CreateEventW, SetEvent};
use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent};
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Input::Ime::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{PCWSTR, Result, w};

/// Size of the window at most, in pixels of a normal screen. It is larger than the shape, so nothing in it needs to scroll.
const SIZE: (f32, f32) = (760.0, 1100.0);
/// How near the mouse has to come, and how far it has to go, so that no edge can flicker.
const ENTER: f32 = 8.0;
const LEAVE: f32 = 12.0;
/// So tall it has to be for all settings to show at once. On a lower screen it is drawn smaller.
const WHOLE: f32 = 710.0;
/// Milliseconds it stays open after the mouse went off it: a hand is not steady.
const GRACE: f64 = 200.0;
/// Milliseconds until it goes away when there is nothing to show.
const HIDES: f64 = 700.0;

type Call = Arc<dyn Fn(&str, Value) + Send + Sync>;

/// For tests: a place far off the screen, without the keyboard, the tray, and what other windows do. dpi: as on a screen with this one.
#[derive(Clone, Copy, Debug, Default)]
pub struct Options {
    pub corner: Option<(i32, i32)>,
    pub dpi: Option<u32>,
}
/// What others need to know about where Dive is. All in screen pixels: left, top, right, bottom.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Seen {
    pub visible: bool,
    /// the character and the bar, with the room around them that counts as Dive
    pub frame: Option<[i32; 4]>,
    /// the same with room for the shadow and for a shape on its way to a new size: what a look at the screen leaves out
    pub area: Option<[i32; 4]>,
    /// the two windows
    pub windows: [isize; 2],
    /// milliseconds from the start until the first picture was handed to the screen
    pub first: Option<f64>,
    /// pictures drawn so far
    pub drawn: u64,
}
enum In {
    Message(Value),
    Open,
    Stop,
    Act(ActionRequest),
}
struct Post {
    all: Mutex<VecDeque<In>>,
    seen: Mutex<Seen>,
    /// set when there is something for the thread to do
    bell: isize,
}
impl Post {
    fn put(&self, m: In) {
        self.all.lock().push_back(m);
        unsafe {
            let _ = SetEvent(HANDLE(self.bell as _));
        }
    }
}
/// Dive as it is seen. It runs on a thread of its own until this is dropped.
pub struct Ui {
    post: Arc<Post>,
    thread: Option<std::thread::JoinHandle<()>>,
}
impl Ui {
    /// call: what is done in it, by name and value. Called one after the other on a thread of its own.
    pub fn start(call: Call) -> Ui {
        Ui::start_with(call, Options::default())
    }
    pub fn start_with(call: Call, options: Options) -> Ui {
        let bell = unsafe { CreateEventW(None, false, false, PCWSTR::null()) }.map_or(0, |h| h.0 as isize);
        let post = Arc::new(Post { all: Default::default(), seen: Default::default(), bell });
        let (to, from) = std::sync::mpsc::channel::<(String, Value)>();
        let _ = std::thread::Builder::new().name("dive-calls".into()).spawn(move || for (name, value) in from {
            if name == "run" {
                // typed commands are about the window behind the panel, so it comes back to the front first
                std::thread::sleep(Duration::from_millis(120));
            }
            call(&name, value);
        });
        let mine = post.clone();
        let thread = std::thread::Builder::new().name("dive-ui".into()).spawn(move || {
            if let Err(e) = Shape::run(mine, to.clone(), options) {
                let _ = to.send(("broken".into(), json!(e.message().to_string())));
            }
        }).ok();
        Ui { post, thread }
    }
    /// One message, the same as the page got.
    pub fn send(&self, m: Value) {
        self.post.put(In::Message(m));
    }
    /// Opens the panel with the keyboard in it.
    pub fn open(&self) {
        self.post.put(In::Open);
    }
    pub fn seen(&self) -> Seen {
        *self.post.seen.lock()
    }
    /// Where the character and the bar are on the screen now, None while nothing shows.
    pub fn frame(&self) -> Option<[i32; 4]> {
        self.seen().frame
    }
    pub fn visible(&self) -> bool {
        self.seen().visible
    }
}
impl Drop for Ui {
    fn drop(&mut self) {
        self.post.put(In::Stop);
        // called from inside of a call it must not wait for itself
        if let Some(t) = self.thread.take().filter(|t| t.thread().id() != std::thread::current().id()) {
            let _ = t.join();
        }
        unsafe {
            let _ = CloseHandle(HANDLE(self.post.bell as _));
        }
    }
}

// ---- what comes from Windows ----

enum Event {
    Move(i32, i32),
    Left,
    Down(i32, i32, u32),
    Up(i32, i32),
    Wheel(i32, i32, f32),
    Key(u16, bool),
    Text(String),
    Compose(Option<(String, usize)>),
    Active(bool),
    Close,
    /// other screens, another size, other settings
    Screens,
    /// something else came to the front, or a second went by
    Look,
    Reader,
}
thread_local! {
    static EVENTS: RefCell<VecDeque<Event>> = const { RefCell::new(VecDeque::new()) };
    static CURSOR: Cell<Cursor> = const { Cell::new(Cursor::Arrow) };
    /// the window may take the keyboard
    static KEYS: Cell<bool> = const { Cell::new(false) };
    static HIGH: Cell<u16> = const { Cell::new(0) };
    static READER: RefCell<Option<Adapter>> = const { RefCell::new(None) };
}
fn push(e: Event) {
    EVENTS.with(|q| q.borrow_mut().push_back(e));
}
struct Later;
impl ActivationHandler for Later {
    fn request_initial_tree(&mut self) -> Option<TreeUpdate> {
        push(Event::Reader);
        None
    }
}
struct Acts(Arc<Post>);
impl accesskit::ActionHandler for Acts {
    fn do_action(&mut self, a: ActionRequest) {
        self.0.put(In::Act(a));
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
                push(Event::Move(x, y));
            }
            WM_MOUSELEAVE => push(Event::Left),
            WM_LBUTTONDOWN => {
                SetCapture(h);
                push(Event::Down(x, y, GetMessageTime() as u32));
            }
            WM_LBUTTONUP => {
                let _ = ReleaseCapture();
                push(Event::Up(x, y));
            }
            WM_MOUSEWHEEL => {
                let mut at = POINT { x, y };
                let _ = ScreenToClient(h, &mut at);
                push(Event::Wheel(at.x, at.y, ((wp.0 >> 16) & 0xffff) as i16 as f32 / 120.0));
            }
            WM_MOUSEACTIVATE => return LRESULT(if KEYS.get() { MA_ACTIVATE } else { MA_NOACTIVATE } as isize),
            WM_SETCURSOR if (l.0 & 0xffff) as u32 == HTCLIENT => {
                let name = match CURSOR.get() {
                    Cursor::Arrow => IDC_ARROW,
                    Cursor::Hand => IDC_HAND,
                    Cursor::Text => IDC_IBEAM,
                };
                SetCursor(LoadCursorW(None, name).ok());
                return LRESULT(1);
            }
            WM_KEYDOWN => push(Event::Key(wp.0 as u16, l.0 & (1 << 30) != 0)),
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
            WM_ACTIVATE => push(Event::Active(wp.0 & 0xffff != 0)),
            WM_CLOSE => push(Event::Close),
            WM_DISPLAYCHANGE | WM_DPICHANGED | WM_SETTINGCHANGE => push(Event::Screens),
            WM_TIMER => push(Event::Look),
            WM_GETOBJECT => {
                // the reader's own code must not be asked while it is telling something
                let answer = READER.with(|r| r.try_borrow_mut().ok().and_then(|mut r| r.as_mut().and_then(|a| a.handle_wm_getobject(accesskit_windows::WPARAM(wp.0), accesskit_windows::LPARAM(l.0), &mut Later))));
                return match answer {
                    Some(a) => LRESULT(Into::<accesskit_windows::LRESULT>::into(a).0),
                    None => DefWindowProcW(h, m, wp, l),
                };
            }
            WM_ERASEBKGND => return LRESULT(1),
            _ => return DefWindowProcW(h, m, wp, l),
        }
    }
    LRESULT(0)
}
extern "system" fn on_front(_: HWINEVENTHOOK, _: u32, _: HWND, _: i32, _: i32, _: u32, _: u32) {
    push(Event::Look);
}

// ---- the picture ----

/// What the picture is drawn into, and what puts it on the screen.
struct Glass {
    device: IDCompositionDesktopDevice,
    _target: IDCompositionTarget,
    visual: IDCompositionVisual2,
    surface: Option<(IDCompositionSurface, i32, i32)>,
}
impl Glass {
    fn new(p: &Paint, h: HWND) -> Result<Glass> {
        unsafe {
            let device: IDCompositionDesktopDevice = DCompositionCreateDevice2(&p.device)?;
            let target = device.CreateTargetForHwnd(h, true)?;
            let visual = device.CreateVisual()?;
            target.SetRoot(&visual)?;
            Ok(Glass { device, _target: target, visual, surface: None })
        }
    }
    /// Draws one part of the window anew.
    fn draw(&mut self, app: &App, scale: f32, (w, h): (i32, i32), part: Rect) -> Result<()> {
        unsafe {
            let whole = self.surface.as_ref().is_none_or(|s| (s.1, s.2) != (w, h));
            if whole {
                let s = self.device.CreateSurface(w as u32, h as u32, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_ALPHA_MODE_PREMULTIPLIED)?;
                self.visual.SetContent(&s)?;
                self.surface = Some((s, w, h));
            }
            let Some((surface, _, _)) = &self.surface else { return Ok(()) };
            let r = if whole { RECT { left: 0, top: 0, right: w, bottom: h } } else { pixels(part, scale, w, h) };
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
            let drawn = Canvas::new(&app.p, &dc, Vector2::new((at.x - r.left) as f32, (at.y - r.top) as f32), scale).map(|c| app.draw(&c));
            dc.PopAxisAlignedClip();
            surface.EndDraw()?;
            drawn?;
            self.device.Commit()
        }
    }
}

// ---- the window ----

struct Shape {
    post: Arc<Post>,
    to: std::sync::mpsc::Sender<(String, Value)>,
    options: Options,
    app: App,
    glass: Option<Glass>,
    /// shows the picture
    shown: HWND,
    /// takes mouse and keyboard
    hand: HWND,
    began: Instant,
    /// where the window is, in screen pixels, and how many of them one of Dive's own is
    at: RECT,
    scale: f32,
    dpr: f32,
    /// the screen it is on
    screen: HMONITOR,
    visible: bool,
    hides: Option<f64>,
    /// when something has to be drawn next
    next: f64,
    over: bool,
    left: Option<f64>,
    cut: Vec<[i32; 5]>,
    handing: bool,
    back: HWND,
    clicks: (u32, i32, i32, u32),
    eat: bool,
    ime: Option<bool>,
    icon: Option<Icon>,
    face: Option<(bool, bool, pip::Look)>,
    told: f64,
    seen: Seen,
}
fn wide(name: &str) -> Vec<u16> {
    name.encode_utf16().chain([0]).collect()
}
fn calm() -> bool {
    let mut on = windows::core::BOOL(1);
    unsafe {
        let _ = SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, Some((&raw mut on).cast()), Default::default());
    }
    !on.as_bool()
}
/// Whether another program covers the whole screen it is on, such as a game or a film.
pub fn game_in_front() -> bool {
    unsafe {
        let h = GetForegroundWindow();
        if h.is_invalid() {
            return false;
        }
        let mut name = [0u16; 32];
        let n = GetClassNameW(h, &mut name).max(0) as usize;
        if ["Progman", "WorkerW", "XamlExplorerHostIslandWindow"].contains(&String::from_utf16_lossy(&name[..n]).as_str()) {
            return false;
        }
        let (mut at, full) = (RECT::default(), monitor(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST)).0);
        GetWindowRect(h, &mut at).is_ok() && at.left <= full.left && at.top <= full.top && at.right >= full.right && at.bottom >= full.bottom && !IsZoomed(h).as_bool()
    }
}
/// The whole screen, and the part of it that the task bar leaves.
fn monitor(m: HMONITOR) -> (RECT, RECT) {
    let mut i = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    unsafe {
        let _ = GetMonitorInfoW(m, &mut i);
    }
    (i.rcMonitor, i.rcWork)
}
impl Shape {
    fn run(post: Arc<Post>, to: std::sync::mpsc::Sender<(String, Value)>, options: Options) -> Result<()> {
        unsafe {
            SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            let began = Instant::now();
            let here = HINSTANCE(GetModuleHandleW(None)?.0);
            RegisterClassExW(&WNDCLASSEXW { cbSize: size_of::<WNDCLASSEXW>() as u32, lpfnWndProc: Some(on_message), hInstance: here, lpszClassName: w!("DiveShape"), ..Default::default() });
            let window = |style| CreateWindowExW(style | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_NOREDIRECTIONBITMAP, w!("DiveShape"), w!("Dive"), WS_POPUP, 0, 0, 1, 1, None, None, Some(here), None);
            let (shown, hand) = (window(WS_EX_LAYERED | WS_EX_TRANSPARENT)?, window(Default::default())?);
            for h in [shown, hand] {
                let on = windows::core::BOOL(1);
                let _ = DwmSetWindowAttribute(h, DWMWA_TRANSITIONS_FORCEDISABLED, (&raw const on).cast(), 4);
            }
            READER.with(|r| *r.borrow_mut() = Some(Adapter::new(accesskit_windows::HWND(hand.0), false, Acts(post.clone()))));
            let paint = Paint::new(false)?;
            let glass = Glass::new(&paint, shown)?;
            let epoch = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64() * 1000.0);
            let mut me = Shape {
                app: App::new(paint, SIZE, began.elapsed().as_secs_f64() * 1000.0, epoch, calm()), post, to, options, glass: Some(glass), shown, hand, began, at: RECT::default(), scale: 1.0, dpr: 1.0, screen: HMONITOR::default(),
                visible: false, hides: None, next: 0.0, over: false, left: None, cut: vec![], handing: false, back: HWND::default(), clicks: (0, 0, 0, 0), eat: false, ime: None, icon: None, face: None, told: 0.0, seen: Seen::default(),
            };
            me.seen.windows = [shown.0 as isize, hand.0 as isize];
            me.blinking();
            let hook = options.corner.is_none().then(|| SetWinEventHook(EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND, None, Some(on_front), 0, 0, WINEVENT_OUTOFCONTEXT));
            if options.corner.is_none() {
                let post = me.post.clone();
                let to = Mutex::new(me.to.clone());
                me.icon = Some(Icon::start(Arc::new(move |name: &str, v: Value| if name == "open" { post.put(In::Open) } else {
                    let _ = to.lock().send((name.into(), v));
                })));
            }
            me.live();
            if let Some(h) = hook {
                let _ = UnhookWinEvent(h);
            }
            drop(me.icon.take());
            READER.with(|r| r.borrow_mut().take());
            me.glass = None;
            let _ = (DestroyWindow(hand), DestroyWindow(shown));
            Ok(())
        }
    }
    fn now(&self) -> f64 {
        self.began.elapsed().as_secs_f64() * 1000.0
    }
    /// How the caret blinks here.
    fn blinking(&mut self) {
        let t = unsafe { GetCaretBlinkTime() };
        self.app.blink = if t == u32::MAX { 0.0 } else { t as f64 };
    }
    fn live(&mut self) {
        let bell = HANDLE(self.post.bell as _);
        loop {
            unsafe {
                let mut m = MSG::default();
                while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                    let _ = TranslateMessage(&m);
                    DispatchMessageW(&m);
                }
            }
            loop {
                let next = self.post.all.lock().pop_front();
                match next {
                    Some(In::Stop) => return,
                    Some(In::Message(m)) => self.message(m),
                    Some(In::Open) => self.open(),
                    Some(In::Act(a)) => {
                        reader::act(&mut self.app, a);
                        self.next = 0.0;
                    }
                    None => break,
                }
                self.calls();
            }
            while let Some(e) = EVENTS.with(|q| q.borrow_mut().pop_front()) {
                self.event(e);
                self.calls();
            }
            let now = self.now();
            if self.left.is_some_and(|t| now - t >= GRACE) {
                self.hover(false);
            }
            if self.hides.is_some_and(|t| now >= t) {
                self.hide();
            }
            let drew = self.visible && now >= self.next;
            if drew {
                self.draw(now);
                self.calls();
            }
            let moving = self.visible && self.next <= now;
            if moving {
                // as fast as the screen shows pictures. With no screen there may be nothing to wait for
                let t = Instant::now();
                unsafe {
                    if DwmFlush().is_err() || t.elapsed() < Duration::from_micros(300) {
                        MsgWaitForMultipleObjectsEx(Some(&[bell]), 4, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
                    }
                }
                continue;
            }
            let wake = [Some(self.next).filter(|_| self.visible), self.left.map(|t| t + GRACE), self.hides].into_iter().flatten().fold(f64::INFINITY, f64::min);
            let ms = if wake.is_finite() { (wake - self.now()).max(0.0).ceil() as u32 } else { u32::MAX };
            unsafe {
                MsgWaitForMultipleObjectsEx(Some(&[bell]), ms, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
            }
        }
    }
    fn draw(&mut self, now: f64) {
        let f = self.app.frame(now);
        self.next = f.next;
        self.touch();
        if !f.damage.empty() {
            let size = (self.at.right - self.at.left, self.at.bottom - self.at.top);
            let drawn = match &mut self.glass {
                Some(g) => g.draw(&self.app, self.scale, size, f.damage),
                None => Err(windows::core::Error::from(E_FAIL)),
            };
            if drawn.is_err() {
                // the graphics card went away, or its driver was changed: all of it anew
                self.glass = None;
                if let Ok(p) = Paint::new(false) {
                    self.glass = Glass::new(&p, self.shown).ok();
                    self.app.renew(p);
                }
                self.next = now + if self.glass.is_some() { 0.0 } else { 1000.0 };
                return;
            }
            self.seen.drawn += 1;
            self.seen.first.get_or_insert(self.began.elapsed().as_secs_f64() * 1000.0);
        }
        self.tell_reader(now);
        self.publish();
    }
    fn tell_reader(&mut self, now: f64) {
        // while it moves, only now and then
        if self.next <= now && now - self.told < 250.0 {
            return;
        }
        self.told = now;
        let (app, scale) = (&mut self.app, self.scale);
        let events = READER.with(|r| r.borrow_mut().as_mut().and_then(|a| a.update_if_active(|| reader::tree(app, scale))));
        if let Some(e) = events {
            e.raise();
        }
    }
    /// What was done in the app goes out. Opening and closing is done here.
    fn calls(&mut self) {
        for (name, value) in std::mem::take(&mut self.app.calls) {
            match name {
                "open" => self.open(),
                "panel" if value == json!(false) => self.shut(),
                _ => {}
            }
            let _ = self.to.send((name.into(), value));
        }
        self.tray();
        self.input_method();
    }
    fn tray(&mut self) {
        let Some(icon) = &self.icon else { return };
        let face = (self.app.s.listening, self.app.s.set("mode") == "key", self.app.look_now());
        if self.face.as_ref() != Some(&face) {
            let size = unsafe { GetSystemMetricsForDpi(SM_CXSMICON, GetDpiForSystem()) }.max(16) as u32;
            if let (Ok(awake), Ok(asleep)) = (pip::icon(&self.app.p, size, &face.2, true), pip::icon(&self.app.p, size, &face.2, false)) {
                icon.show(Face { awake, asleep, listening: face.0, by_key: face.1 });
            }
            self.face = Some(face);
        }
    }
    fn message(&mut self, m: Value) {
        if m["type"] == "state" {
            if self.app.s.phase == "idle" && m["phase"] != "idle" && !self.app.open {
                self.place();
            }
            self.app.message(&m);
            self.settle();
            self.touch();
        } else {
            self.app.message(&m);
        }
        if m["type"] != "level" {
            self.next = 0.0;
        } else if self.app.hearing() {
            self.next = self.next.min(self.now());
        }
    }

    // ---- where it is ----

    /// Top centre of the screen being worked on. It moves over only between tasks, never while it is showing something.
    fn place(&mut self) {
        unsafe {
            let front = GetForegroundWindow();
            if self.options.corner.is_none() && (self.screen.is_invalid() || !front.is_invalid() && front != self.hand) {
                self.screen = MonitorFromWindow(front, MONITOR_DEFAULTTOPRIMARY);
                if !front.is_invalid() {
                    self.screen = MonitorFromWindow(front, MONITOR_DEFAULTTONEAREST);
                }
            }
            let mut area = monitor(self.screen).1;
            if area.right <= area.left {
                // that screen is gone
                self.screen = MonitorFromWindow(HWND::default(), MONITOR_DEFAULTTOPRIMARY);
                area = monitor(self.screen).1;
            }
            let (mut dpi, mut same) = (96, 96);
            let _ = GetDpiForMonitor(self.screen, MDT_EFFECTIVE_DPI, &mut dpi, &mut same);
            let dpr = self.options.dpi.unwrap_or(dpi) as f32 / 96.0;
            let (room_w, room_h) = ((area.right - area.left) as f32 / dpr, (area.bottom - area.top) as f32 / dpr);
            let (w, h) = (SIZE.0.min(room_w).floor(), SIZE.1.min(room_h).floor());
            let left = area.left + ((((room_w - 1.0) / 2.0).floor() - (w / 2.0).floor()) * dpr).round() as i32;
            let (left, top) = self.options.corner.unwrap_or((left, area.top));
            let at = RECT { left, top, right: left + (w * dpr).round() as i32, bottom: top + (h * dpr).round() as i32 };
            let zoom = (h / WHOLE).clamp(0.75, 1.0);
            if at != self.at || dpr != self.dpr {
                (self.at, self.dpr, self.scale) = (at, dpr, dpr * zoom);
                self.app.inner = (w / zoom, h / zoom);
                self.app.change();
                self.next = 0.0;
                for h in [self.shown, self.hand] {
                    let _ = SetWindowPos(h, Some(HWND_TOPMOST), at.left, at.top, at.right - at.left, at.bottom - at.top, SWP_NOACTIVATE);
                }
                self.cut.clear();
            }
        }
    }
    fn appear(&mut self) {
        self.hides = None;
        if !self.visible {
            self.place();
            self.visible = true;
            // drawn before it shows, so that nothing old is seen
            self.app.change();
            let now = self.now();
            self.draw(now);
            unsafe {
                let _ = ShowWindow(self.shown, SW_SHOWNOACTIVATE);
                let _ = SetWindowPos(self.shown, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
                if self.options.corner.is_none() {
                    SetCoalescableTimer(Some(self.hand), 1, 1000, None, 500);
                }
            }
            self.handing = false;
            self.touch();
            self.publish();
        }
    }
    fn hide(&mut self) {
        (self.hides, self.visible, self.handing) = (None, false, false);
        self.hover(false);
        unsafe {
            let _ = KillTimer(Some(self.hand), 1);
            let _ = (ShowWindow(self.hand, SW_HIDE), ShowWindow(self.shown, SW_HIDE));
        }
        self.publish();
    }
    fn settle(&mut self) {
        let s = &self.app.s;
        let away = s.phase == "idle" && !s.idle_mark || matches!(s.phase.as_str(), "idle" | "research") && self.options.corner.is_none() && game_in_front();
        if !self.app.open && away {
            if self.visible && self.hides.is_none() {
                self.hides = Some(self.now() + HIDES);
            }
        } else {
            self.appear();
            if self.app.s.phase == "idle" && !self.app.open {
                self.place();
            }
        }
    }
    fn publish(&mut self) {
        self.seen.visible = self.visible;
        let boxes = self.app.boxes();
        let zoom = self.scale / self.dpr;
        let edges = boxes.iter().fold((f32::MAX, f32::MIN, f32::MIN, 0.0f32), |a, b| (a.0.min(b.x), a.1.max(b.right()), a.2.max(b.bottom()), a.3.max(b.w)));
        let frame = |side: f32, low: f32| {
            let px = |v: f32| (v * self.dpr) as i32;
            [self.at.left + px(edges.0 * zoom - side), self.at.top, self.at.left + px(edges.1 * zoom + side), self.at.top + px(edges.2 * zoom + low)]
        };
        // room for the shadow and the shape on its way to a new size
        let far = (260.0 - edges.3 * zoom).max(0.0) / 2.0 + 24.0;
        (self.seen.frame, self.seen.area) = if self.visible { (Some(frame(LEAVE, LEAVE)), Some(frame(far, 34.0))) } else { (None, None) };
        let mut post = self.post.seen.lock();
        if self.seen != *post {
            *post = self.seen;
        }
    }

    // ---- the mouse ----

    /// Cuts the window that takes the mouse to the character and the bar, while it may take it.
    /// While a task runs the mouse is let through there too. The character counts in every view:
    /// when only the bar did, opening it left a mouse on the character outside, which closed it again.
    fn touch(&mut self) {
        let open = self.app.open || self.app.s.phase == "asking" || !self.app.s.running;
        if !open {
            self.hover(false);
        }
        let hand = open && self.visible;
        if hand {
            let far = if self.over { LEAVE } else { ENTER } * self.dpr;
            let cut: Vec<[i32; 5]> = self.app.boxes().iter().map(|b| {
                let (w, h) = (b.w * self.scale, b.h * self.scale);
                // the character is narrow: with corners that round there was little of it left at the edge of the screen
                let c = (if w > h { 24.0 } else { 12.0 } * self.dpr).min(w / 2.0).min(h / 2.0) + far;
                let (x, y) = (b.x * self.scale - far, b.y * self.scale - far);
                [x.floor() as i32, y.floor() as i32, (x + w + far * 2.0).ceil() as i32 + 1, (y + h + far * 2.0).ceil() as i32 + 1, (c * 2.0).round() as i32]
            }).collect();
            if cut != self.cut {
                unsafe {
                    let all = CreateRectRgn(0, 0, 0, 0);
                    for r in &cut {
                        let one = CreateRoundRectRgn(r[0], r[1], r[2], r[3], r[4], r[4]);
                        CombineRgn(Some(all), Some(all), Some(one), RGN_OR);
                        let _ = DeleteObject(one.into());
                    }
                    // Windows has the region from here on
                    if SetWindowRgn(self.hand, Some(all), false) == 0 {
                        let _ = DeleteObject(all.into());
                    }
                }
                self.cut = cut;
                self.look_for_mouse();
            }
        }
        if hand != self.handing {
            self.handing = hand;
            unsafe {
                let _ = ShowWindow(self.hand, if hand { SW_SHOWNOACTIVATE } else { SW_HIDE });
                if hand {
                    let _ = SetWindowPos(self.hand, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
                }
            }
            if hand {
                self.look_for_mouse();
            }
        }
    }
    /// The mouse may lie still where the shape just came or went.
    fn look_for_mouse(&mut self) {
        if self.options.corner.is_some() {
            return;
        }
        unsafe {
            let mut at = POINT::default();
            if GetCursorPos(&mut at).is_err() {
                return;
            }
            let on = self.handing && WindowFromPoint(at) == self.hand;
            if on {
                self.event(Event::Move(at.x - self.at.left, at.y - self.at.top));
            } else if self.over {
                self.event(Event::Left);
            }
        }
    }
    fn hover(&mut self, on: bool) {
        self.left = None;
        if self.over != on {
            self.over = on;
            self.app.message(&json!({"type": "hover", "on": on}));
            self.next = 0.0;
        }
    }

    // ---- the keyboard ----

    /// Opens the panel with the keyboard in it, and remembers which window to go back to.
    fn open(&mut self) {
        self.appear();
        unsafe {
            if !self.app.open {
                self.place();
                let front = GetForegroundWindow();
                self.back = if front == self.hand { HWND::default() } else { front };
            }
            self.app.message(&json!({"type": "open"}));
            self.next = 0.0;
            self.touch();
            KEYS.set(true);
            if self.options.corner.is_none() {
                let style = GetWindowLongPtrW(self.hand, GWL_EXSTYLE);
                SetWindowLongPtrW(self.hand, GWL_EXSTYLE, style & !(WS_EX_NOACTIVATE.0 as isize));
                for h in [self.shown, self.hand] {
                    let _ = SetWindowPos(h, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
                }
                let _ = SetForegroundWindow(self.hand);
                let _ = SetFocus(Some(self.hand));
            }
        }
    }
    /// The panel closed: the window that was in front gets the keyboard back.
    fn shut(&mut self) {
        unsafe {
            KEYS.set(false);
            if self.options.corner.is_none() {
                let style = GetWindowLongPtrW(self.hand, GWL_EXSTYLE);
                SetWindowLongPtrW(self.hand, GWL_EXSTYLE, style | WS_EX_NOACTIVATE.0 as isize);
                if !self.back.is_invalid() && GetForegroundWindow() == self.hand {
                    let _ = SetForegroundWindow(self.back);
                }
            }
        }
        self.back = HWND::default();
        self.touch();
        self.settle();
        self.next = 0.0;
    }
    /// An input method only helps where text is written, and never with a key.
    fn input_method(&mut self) {
        let on = self.app.open && self.app.focus != KEY && self.app.field().is_some();
        unsafe {
            if self.ime != Some(on) {
                self.ime = Some(on);
                let _ = ImmAssociateContextEx(self.hand, HIMC::default(), if on { IACE_DEFAULT } else { 0 });
            }
        }
    }
    /// Its list of words goes next to the caret.
    fn place_input_method(&self) {
        let (r, s) = (self.app.caret_at, self.scale);
        let px = |v: f32| (v * s).round() as i32;
        let (at, whole) = (POINT { x: px(r.x), y: px(r.y) }, RECT { left: px(r.x), top: px(r.y), right: px(r.right()), bottom: px(r.bottom()) });
        unsafe {
            let c = ImmGetContext(self.hand);
            let _ = ImmSetCompositionWindow(c, &COMPOSITIONFORM { dwStyle: CFS_POINT, ptCurrentPos: at, rcArea: whole });
            let _ = ImmSetCandidateWindow(c, &CANDIDATEFORM { dwIndex: 0, dwStyle: CFS_EXCLUDE, ptCurrentPos: at, rcArea: whole });
            let _ = ImmReleaseContext(self.hand, c);
        }
    }
    fn held() -> Held {
        let on = |k: VIRTUAL_KEY| unsafe { GetKeyState(k.0 as i32) } < 0;
        // the right Alt key of many keyboards says Ctrl too
        Held { shift: on(VK_SHIFT), ctrl: on(VK_CONTROL) && !on(VK_MENU) }
    }
    fn event(&mut self, e: Event) {
        let scale = self.scale;
        let own = |v: i32| v as f32 / scale;
        self.next = self.next.min(self.now());
        match e {
            Event::Move(x, y) => {
                self.left = None;
                self.hover(true);
                CURSOR.set(self.app.mouse_moved(own(x), own(y)));
            }
            Event::Left => {
                self.app.mouse_left();
                if self.over {
                    self.left = Some(self.now());
                }
            }
            Event::Down(x, y, time) => {
                let (last, lx, ly, n) = self.clicks;
                let (quick, near) = unsafe { (GetDoubleClickTime(), GetSystemMetrics(SM_CXDOUBLECLK)) };
                let n = if time.wrapping_sub(last) <= quick && (x - lx).abs() <= near && (y - ly).abs() <= near { n % 3 + 1 } else { 1 };
                self.clicks = (time, x, y, n);
                self.app.mouse_down(own(x), own(y), n, Self::held());
            }
            Event::Up(x, y) => self.app.mouse_up(own(x), own(y)),
            Event::Wheel(x, y, turns) => {
                let mut lines = 3u32;
                unsafe {
                    let _ = SystemParametersInfoW(SPI_GETWHEELSCROLLLINES, 0, Some((&raw mut lines).cast()), Default::default());
                }
                self.app.wheel(own(x), own(y), -turns * lines.min(20) as f32 * 100.0 / 3.0);
            }
            Event::Key(k, again) => self.key(VIRTUAL_KEY(k), again),
            Event::Text(s) => {
                if !std::mem::take(&mut self.eat) {
                    self.app.typed(&s);
                }
            }
            Event::Compose(c) => {
                self.app.composing(c);
                self.place_input_method();
            }
            Event::Active(on) => {
                self.app.activate(on);
                let events = READER.with(|r| r.borrow_mut().as_mut().and_then(|a| a.update_window_focus_state(on)));
                if let Some(e) = events {
                    e.raise();
                }
                if !on && self.app.open && self.options.corner.is_none() {
                    self.app.message(&json!({"type": "close"}));
                }
            }
            Event::Close => self.app.message(&json!({"type": "close"})),
            Event::Screens => {
                self.app.calm = calm();
                self.blinking();
                self.face = None;
                if self.visible {
                    self.place();
                }
            }
            Event::Look => {
                if self.visible {
                    self.settle();
                }
            }
            Event::Reader => self.told = f64::NEG_INFINITY,
        }
        if matches!(focused(&self.app), Some(Use::Field)) {
            self.place_input_method();
        }
    }
    fn key(&mut self, k: VIRTUAL_KEY, again: bool) {
        let held = Self::held();
        self.eat = false;
        let key = match k {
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
            VK_DELETE if held.shift => return self.cut(),
            VK_DELETE => Key::Delete,
            VK_INSERT if held.ctrl => return self.copy(false),
            VK_INSERT if held.shift => return self.paste(),
            VIRTUAL_KEY(c @ 0x41..=0x5a) if held.ctrl => match c as u8 {
                b'C' => return self.copy(false),
                b'X' => return self.cut(),
                b'V' => return self.paste(),
                c => Key::Letter(c.to_ascii_lowercase() as char),
            },
            _ => return,
        };
        if again && matches!(key, Key::Enter | Key::Space | Key::Esc) && !(key == Key::Space && self.app.field().is_some()) {
            return;
        }
        // a space that pressed a button is not written into the field that comes after
        self.eat = key == Key::Space && self.app.field().is_none();
        self.app.key_down(key, held);
    }
    /// Opens the clipboard. Another program may have it for a moment, such as one that keeps what was copied.
    fn clipboard(&self) -> bool {
        (0..5).any(|n| {
            if n > 0 {
                std::thread::sleep(Duration::from_millis(5));
            }
            unsafe { OpenClipboard(Some(self.hand)) }.is_ok()
        })
    }
    fn cut(&mut self) {
        self.copy(true);
    }
    fn copy(&mut self, cut: bool) {
        if let Some(s) = self.app.copied(cut) {
            unsafe {
                if self.clipboard() {
                    let _ = EmptyClipboard();
                    let s = wide(&s);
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
    }
    fn paste(&mut self) {
        let mut s = String::new();
        unsafe {
            if self.app.field().is_some() && self.clipboard() {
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
        if !s.is_empty() {
            self.app.typed(&s);
        }
    }
}
const CF_UNICODETEXT: u32 = 13;
const WM_MOUSELEAVE: u32 = 0x2a3;
/// What has the keyboard.
fn focused(app: &App) -> Option<Use> {
    app.find(app.focus).map(|n| n.0.kind_of)
}
