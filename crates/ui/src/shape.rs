//! Dive on the screen. Two windows of the same size around the character: one shows the picture and lets every click through,
//! the other shows nothing, is cut to the character and the bar, and takes the mouse and the keyboard there.
//! So nothing has to ask all the time where the mouse is, and at rest nothing runs at all.
//! The character is always at the same place in them. Carrying it moves the windows, and they may hang over the edges of the screen.
use crate::app::{App, Cursor, Held, Key, REACH};
use crate::boxes::Use;
use crate::paint::{Canvas, EASE_OUT, Paint, Pull, Rect, Spring, Vector2, pixels};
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

/// Size of the windows in Dive's own pixels, and where in them the character is: its middle, and its top.
/// The largest bar fits to every side of it. Only the parts with something in them take memory.
const SIZE: (f32, f32) = (900.0, 2240.0);
const SPOT: (f32, f32) = (450.0, 1100.0);
/// How much of a screen the character and the bar take at most from top to bottom.
const TALLEST: f32 = 1100.0;
/// How near the mouse has to come, and how far it has to go, so that no edge can flicker.
const ENTER: f32 = 8.0;
const LEAVE: f32 = 12.0;
/// So tall it has to be for all settings to show at once. On a lower screen it is drawn smaller.
const WHOLE: f32 = 710.0;
/// Milliseconds it stays open after the mouse went off it: a hand is not steady.
const GRACE: f64 = 200.0;
/// Milliseconds until it goes away when there is nothing to show.
const HIDES: f64 = 700.0;
/// how long work in the background stays on show when Dive is to hide
const READS: f64 = 6000.0;
/// So near to its first place, at the top in the middle, it snaps back to it.
const HOME: f64 = 26.0;
/// How long the tuft takes to get to the mouse that carries it.
const TAKEN: f64 = 130.0;
/// To where it will stand.
const GLIDE: Pull = Pull { stiffness: 380.0, damping: 32.0, mass: 1.0 };
/// How long it stays out of the way of Dive's own mouse, and how often it looks whether theirs is on it while a task runs.
const YIELDS: f64 = 700.0;
const LOOKS: f64 = 120.0;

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
    /// the window that takes the mouse is gone for a moment
    Way,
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
    /// Dive's own mouse is about to click somewhere: nothing of this may lie there. Comes back once it is out of the way.
    pub fn give_way(&self) {
        let hand = HWND(self.seen().windows[1] as _);
        unsafe {
            if !hand.is_invalid() && IsWindowVisible(hand).as_bool() {
                self.post.put(In::Way);
                let _ = ShowWindow(hand, SW_HIDE);
            }
        }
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
    /// something else took the mouse away in the middle of it
    Lost,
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
                push(Event::Up(x, y)); // before the next one: that it is let go is no loss
                let _ = ReleaseCapture();
            }
            WM_CAPTURECHANGED => push(Event::Lost),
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
    surface: Option<(IDCompositionVirtualSurface, i32, i32)>,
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
                let s = self.device.CreateVirtualSurface(w as u32, h as u32, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_ALPHA_MODE_PREMULTIPLIED)?;
                self.visual.SetContent(&s)?;
                self.surface = Some((s, w, h));
            }
            let Some((surface, _, _)) = &self.surface else { return Ok(()) };
            let r = pixels(if whole { app.everything() } else { part }, scale, w, h);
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
    /// Gives back what the picture took.
    fn empty(&mut self) {
        self.surface = None;
        unsafe {
            let _ = (self.visual.SetContent(None), self.device.Commit());
        }
    }
}

/// What moves the character over the screen.
enum Going {
    No,
    Carried(Hand),
    /// to where it will stand
    Glides(Spring, Spring),
}
/// The mouse that carries it.
struct Hand {
    since: f64,
    /// from the mouse to its place when it was taken, in Dive's own pixels
    from: (f32, f32),
    was: (i32, i32, f64),
    /// own pixels a second
    speed: (f32, f32),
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
    /// the same for the window that takes the mouse, which comes after once the character stands
    hand_at: RECT,
    /// where the character is, in screen pixels
    pos: (f64, f64),
    going: Going,
    /// where the mouse was last
    point: (i32, i32),
    /// the screen it is on, and the part of it that the task bar leaves
    screen: HMONITOR,
    area: RECT,
    /// it was carried away from the screen with this window, and stays there until another one comes to the front
    stays: HWND,
    /// it is on its way to another screen, through its hole
    moves: bool,
    /// until when it is out of the way of Dive's own mouse
    yields: f64,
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
                app: App::new(paint, SIZE, began.elapsed().as_secs_f64() * 1000.0, epoch, calm()), post, to, options, glass: Some(glass), shown, hand, began, at: RECT::default(), scale: 1.0, dpr: 1.0,
                hand_at: RECT::default(), pos: (0.0, 0.0), going: Going::No, point: (0, 0), screen: HMONITOR::default(), area: RECT::default(), stays: HWND::default(), moves: false, yields: 0.0,
                visible: false, hides: None, next: 0.0, over: false, left: None, cut: vec![], handing: false, back: HWND::default(), clicks: (0, 0, 0, 0), eat: false, ime: None, icon: None, face: None, told: 0.0, seen: Seen::default(),
            };
            me.app.spot = SPOT;
            me.app.away = true; // it comes with the first message
            me.app.pip.vanish();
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
                self.app.now = self.now();
                match next {
                    Some(In::Stop) => return,
                    Some(In::Message(m)) => self.message(m),
                    Some(In::Open) => self.open(),
                    Some(In::Way) => {
                        (self.yields, self.next) = (self.now() + YIELDS, 0.0);
                        if matches!(self.going, Going::Carried(_)) {
                            // the mouse goes elsewhere now, and must not take it along
                            self.release();
                            let _ = unsafe { ReleaseCapture() };
                        }
                        self.touch();
                    }
                    Some(In::Act(a)) => {
                        reader::act(&mut self.app, a);
                        self.next = 0.0;
                    }
                    None => break,
                }
                self.calls();
            }
            while let Some(e) = EVENTS.with(|q| q.borrow_mut().pop_front()) {
                self.app.now = self.now();
                self.event(e);
                self.calls();
            }
            let now = self.now();
            if self.left.is_some_and(|t| now - t >= GRACE) {
                self.hover(false);
            }
            if self.hides.is_some_and(|t| now >= t) {
                if self.over || !matches!(self.going, Going::No) { self.hides = Some(now + HIDES) } else { self.leave() } // not from under the mouse
            }
            if self.yields > 0.0 && now >= self.yields {
                // Dive has clicked, and theirs may touch it again
                self.yields = 0.0;
                self.touch();
            }
            if self.app.s.with > 0.0 && now >= self.app.s.with {
                // from now on they need the name again
                self.app.s.with = 0.0;
                self.settle();
            }
            let drew = self.visible && now >= self.next;
            if drew {
                self.travel(now);
                self.draw(now);
                self.calls();
                if self.app.away && self.app.pip.gone() {
                    self.gone();
                }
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
            let looks = Some(now + LOOKS).filter(|_| self.visible && self.app.s.running && self.options.corner.is_none());
            if looks.is_some() {
                self.touch();
            }
            let wake = [Some(self.next).filter(|_| self.visible), self.left.map(|t| t + GRACE), self.hides, looks, Some(self.yields).filter(|t| *t > 0.0), Some(self.app.s.with).filter(|t| *t > now)].into_iter().flatten().fold(f64::INFINITY, f64::min);
            let ms = if wake.is_finite() { (wake - self.now()).max(0.0).ceil() as u32 } else { u32::MAX };
            unsafe {
                MsgWaitForMultipleObjectsEx(Some(&[bell]), ms, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
            }
        }
    }
    fn draw(&mut self, now: f64) {
        if self.options.corner.is_none() {
            // it glances at the mouse now and then
            let mut at = POINT::default();
            self.app.pointer = unsafe { GetCursorPos(&mut at) }.is_ok().then(|| ((at.x - self.at.left) as f32 / self.scale, (at.y - self.at.top) as f32 / self.scale));
        }
        let f = self.app.frame(now);
        self.next = if matches!(self.going, Going::No) { f.next } else { now };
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
                "carry" => {
                    self.carry();
                    continue;
                }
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
            let spot = self.app.s.settings.get("spot").cloned();
            self.app.message(&m);
            if self.visible && self.app.s.settings.get("spot") != spot.as_ref() {
                self.place();
            }
        }
        if m["type"] != "level" {
            self.next = 0.0;
        } else if self.app.hearing() {
            self.next = self.next.min(self.now());
        }
    }

    // ---- where it is ----

    /// The free part of a screen, and how many pixels of it one of a normal screen is. A test has one of its own, far off the others.
    fn measure(&self, screen: HMONITOR) -> (RECT, f32) {
        let mut area = monitor(screen).1;
        if let Some((left, top)) = self.options.corner {
            area = RECT { left, top, right: left + area.right - area.left, bottom: top + area.bottom - area.top };
        }
        let (mut dpi, mut same) = (96, 96);
        unsafe {
            let _ = GetDpiForMonitor(screen, MDT_EFFECTIVE_DPI, &mut dpi, &mut same);
        }
        (area, self.options.dpi.unwrap_or(dpi) as f32 / 96.0)
    }
    /// Where they put it on the screen being worked on, or at the top in the middle. It moves over only between tasks, never while it is showing something.
    fn place(&mut self) {
        if !matches!(self.going, Going::No) {
            return;
        }
        let mut screen = self.screen;
        unsafe {
            let front = GetForegroundWindow();
            if self.options.corner.is_none() && (screen.is_invalid() || !front.is_invalid() && front != self.hand && front != self.stays) {
                self.stays = HWND::default();
                screen = if front.is_invalid() { MonitorFromWindow(front, MONITOR_DEFAULTTOPRIMARY) } else { MonitorFromWindow(front, MONITOR_DEFAULTTONEAREST) };
            }
            let area = monitor(screen).1;
            if area.right <= area.left {
                // that screen is gone
                screen = MonitorFromWindow(HWND::default(), MONITOR_DEFAULTTOPRIMARY);
            }
        }
        let over = self.visible && screen != self.screen && !self.screen.is_invalid();
        if over && self.app.s.phase == "idle" && !self.app.open && !self.app.away && !self.app.calm {
            // into its hole here, and out of it there
            self.moves = true;
            return self.leave();
        }
        self.on_screen(screen);
        let (l, t, w, h) = (self.area.left as f64, self.area.top as f64, (self.area.right - self.area.left) as f64, (self.area.bottom - self.area.top) as f64);
        let saved = self.app.s.settings.get("spot").and_then(Value::as_array).and_then(|v| Some((v.first()?.as_f64()?, v.get(1)?.as_f64()?)));
        self.pos = match saved {
            Some((x, y)) => self.inside((l + x * w, t + y * h)),
            None => self.home(),
        };
        self.put(true);
        if over {
            self.moves = false;
            self.app.pip.vanish();
            self.app.come();
        }
    }
    /// How large everything is there. On a low screen it is drawn smaller.
    fn on_screen(&mut self, screen: HMONITOR) {
        let (area, dpr) = self.measure(screen);
        let high = ((area.bottom - area.top) as f32 / dpr).min(TALLEST);
        let scale = dpr * (high / WHOLE).clamp(0.75, 1.0);
        if scale != self.scale {
            self.app.change();
            self.cut.clear();
        }
        (self.screen, self.area, self.dpr, self.scale) = (screen, area, dpr, scale);
    }
    fn home(&self) -> (f64, f64) {
        (((self.area.left + self.area.right) as f64 / 2.0).floor(), self.area.top as f64 + (pip::TOP * self.scale).round() as f64)
    }
    /// The nearest place where all of it is on the screen.
    fn inside(&self, (x, y): (f64, f64)) -> (f64, f64) {
        let (side, low, r) = ((REACH.0 * self.scale) as f64, (REACH.1 * self.scale) as f64, self.area);
        let top = self.home().1;
        (x.min(r.right as f64 - side).max(r.left as f64 + side).round(), y.min(r.bottom as f64 - low).max(top).round())
    }
    fn window(&self, (x, y): (f64, f64)) -> RECT {
        let (left, top) = ((x - (SPOT.0 * self.scale) as f64).round() as i32, (y - (SPOT.1 * self.scale) as f64).round() as i32);
        RECT { left, top, right: left + (SIZE.0 * self.scale).ceil() as i32, bottom: top + (SIZE.1 * self.scale).ceil() as i32 }
    }
    /// Moves the picture to where the character is now, and with it the window that takes the mouse.
    fn put(&mut self, hand: bool) {
        let to = self.window(self.pos);
        let (r, k) = (self.area, self.scale);
        let room = Rect::new((r.left - to.left) as f32 / k, (r.top - to.top) as f32 / k, (r.right - r.left) as f32 / k, (r.bottom - r.top) as f32 / k);
        let tall = room.h.min(TALLEST / k * self.dpr);
        if self.app.inner != SIZE || self.app.room != room || self.app.tall != tall {
            (self.app.inner, self.app.room, self.app.tall) = (SIZE, room, tall);
            if !self.app.carried {
                self.app.change();
                self.next = 0.0;
            }
        }
        let go = |h: HWND, to: RECT| unsafe {
            let _ = SetWindowPos(h, Some(HWND_TOPMOST), to.left, to.top, to.right - to.left, to.bottom - to.top, SWP_NOACTIVATE);
        };
        if to != self.at {
            self.at = to;
            go(self.shown, to);
        }
        if hand {
            self.hand_to(to);
        }
    }
    fn hand_to(&mut self, to: RECT) {
        if to != self.hand_at {
            self.hand_at = to;
            unsafe {
                let _ = SetWindowPos(self.hand, Some(HWND_TOPMOST), to.left, to.top, to.right - to.left, to.bottom - to.top, SWP_NOACTIVATE);
            }
        }
    }

    // ---- being carried ----

    /// The mouse took the character by the tuft.
    fn carry(&mut self) {
        let (now, k) = (self.now(), self.scale as f64);
        // it was up on the bar: from here on the window goes with it
        self.pos.1 -= ((SPOT.1 - self.app.spot.1) as f64 * k).round();
        self.app.spot = SPOT;
        self.put(false);
        let from = (((self.pos.0 - self.point.0 as f64) / k) as f32, ((self.pos.1 - self.point.1 as f64) / k) as f32);
        self.going = Going::Carried(Hand { since: now, from, was: (self.point.0, self.point.1, now), speed: (0.0, 0.0) });
        (self.left, self.next, self.moves) = (None, 0.0, false);
    }
    /// One picture further, in the hand or on the way to where it will stand.
    fn travel(&mut self, now: f64) {
        match std::mem::replace(&mut self.going, Going::No) {
            Going::No => {}
            Going::Carried(mut c) => {
                if self.options.corner.is_none() {
                    let mut at = POINT::default();
                    if unsafe { GetCursorPos(&mut at) }.is_ok() {
                        self.point = (at.x, at.y);
                    }
                    let screen = unsafe { MonitorFromPoint(at, MONITOR_DEFAULTTONEAREST) };
                    if screen != self.screen {
                        self.on_screen(screen);
                    }
                }
                let ((x, y), (a, b, then)) = (self.point, c.was);
                if now > then {
                    let (dt, k) = ((now - then) as f32, self.scale);
                    let part = 1.0 - (-dt / 45.0).exp();
                    c.speed.0 += ((x - a) as f32 / k / dt * 1000.0 - c.speed.0) * part;
                    c.speed.1 += ((y - b) as f32 / k / dt * 1000.0 - c.speed.1) * part;
                    c.was = (x, y, now);
                }
                self.app.speed = c.speed;
                let t = if self.app.calm { 1.0 } else { EASE_OUT.at(((now - c.since) / TAKEN) as f32) };
                let held = (0.0, -crate::fur::GRIP / 100.0 * pip::SIZE);
                let off = (c.from.0 + (held.0 - c.from.0) * t, c.from.1 + (held.1 - c.from.1) * t);
                self.pos = (x as f64 + (off.0 * self.scale) as f64, y as f64 + (off.1 * self.scale) as f64);
                self.going = Going::Carried(c);
                self.put(false);
            }
            Going::Glides(mut x, mut y) => {
                self.pos = (x.step(now), y.step(now));
                if x.still && y.still { self.stands() } else {
                    self.put(false);
                    self.going = Going::Glides(x, y);
                }
            }
        }
    }
    /// It was let go. It stands where that was, or at the nearest place where all of it can be seen, and that is remembered.
    fn release(&mut self) {
        let now = self.now();
        if now >= self.yields {
            self.travel(now);
        }
        let Going::Carried(c) = std::mem::replace(&mut self.going, Going::No) else { return };
        let k = self.scale as f64;
        let speed = (c.speed.0 as f64 * k, c.speed.1 as f64 * k);
        // thrown a little, it flies on a little
        let mut to = self.inside((self.pos.0 + speed.0 * 0.05, self.pos.1 + speed.1 * 0.05));
        let (home, r) = (self.home(), self.area);
        let mut spot = json!([(to.0 - r.left as f64) / (r.right - r.left).max(1) as f64, (to.1 - r.top as f64) / (r.bottom - r.top).max(1) as f64]);
        if (to.0 - home.0).hypot(to.1 - home.1) <= HOME * k {
            (to, spot) = (home, Value::Null);
        }
        self.app.s.settings.insert("spot".into(), spot.clone());
        self.app.call("spot", spot);
        self.stays = match unsafe { GetForegroundWindow() } {
            front if front == self.hand => self.back,
            front => front,
        };
        self.app.now = now;
        self.app.let_go();
        self.next = 0.0;
        self.hand_to(self.window(to));
        if self.app.calm {
            self.pos = to;
            return self.stands();
        }
        self.going = Going::Glides(Spring::thrown(self.pos.0, speed.0, to.0, GLIDE, now), Spring::thrown(self.pos.1, speed.1, to.1, GLIDE, now));
    }
    fn stands(&mut self) {
        self.app.stands();
        self.put(true);
        self.next = 0.0;
        self.settle();
        self.cut.clear(); // looks where the mouse is now
        self.touch();
    }

    // ---- coming and going ----

    fn appear(&mut self) {
        self.hides = None;
        if self.app.away && !self.moves {
            self.app.come();
            self.next = 0.0;
        }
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
    /// Hops into its hole. With a film or a game in front it says no goodbye.
    fn leave(&mut self) {
        self.hides = None;
        self.app.now = self.now();
        self.app.leave(self.moves || self.options.corner.is_none() && dive_desk::screen::filled());
        self.next = 0.0;
    }
    /// The hole has closed over it.
    fn gone(&mut self) {
        if std::mem::take(&mut self.moves) {
            self.place();
            self.app.come();
            self.next = 0.0;
        } else {
            self.hide();
        }
    }
    fn hide(&mut self) {
        (self.hides, self.visible, self.handing) = (None, false, false);
        self.hover(false);
        unsafe {
            let _ = KillTimer(Some(self.hand), 1);
            let _ = (ShowWindow(self.hand, SW_HIDE), ShowWindow(self.shown, SW_HIDE));
        }
        if let Some(g) = &mut self.glass {
            g.empty();
        }
        self.publish();
    }
    fn settle(&mut self) {
        let s = &self.app.s;
        let filled = matches!(s.phase.as_str(), "idle" | "research") && self.options.corner.is_none() && dive_desk::screen::filled();
        let reads = s.phase == "research" && !s.is_on("idle_mark"); // seen to begin, then out of the way until there is something to show
        // while they need no name it stays, so that this can be seen
        if !self.app.open && (filled || reads || s.phase == "idle" && !s.idle_mark && !s.open(self.now())) {
            if self.visible && self.hides.is_none() && !self.app.away {
                self.hides = Some(self.now() + if reads && !filled { READS } else { HIDES });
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
        let (boxes, now, pip) = (self.app.boxes(), self.app.body(), self.app.pip_box());
        let around = |all: &[Rect], side: f32, low: f32| {
            let r = all.iter().fold(Rect::default(), |a, b| a.around(b));
            let (at, free, px) = (self.at, self.area, |v: f32| (v * self.scale) as i32);
            let (side, low) = ((side * self.dpr) as i32, (low * self.dpr) as i32);
            [(at.left + px(r.x) - side).max(free.left), (at.top + px(r.y) - low).max(free.top), (at.left + px(r.right()) + side).min(free.right), (at.top + px(r.bottom()) + low).min(free.bottom)]
        };
        // room for the shadow and the shape on its way to a new size
        let wide = boxes.iter().fold(0.0f32, |a, b| a.max(b.w)) * self.scale / self.dpr;
        let alone = boxes.len() == 1 && now.h < 20.0;
        let area = if alone { around(&[pip], 0.0, 0.0) } else { around(&[boxes.clone(), vec![now, pip]].concat(), (260.0 - wide).max(0.0) / 2.0 + 24.0, 34.0) };
        (self.seen.frame, self.seen.area) = if self.visible { (Some(around(&boxes, LEAVE, LEAVE)), Some(area)) } else { (None, None) };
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
        let carried = matches!(self.going, Going::Carried(_));
        let hand = self.visible && (carried || self.now() >= self.yields && (open || self.on_it()));
        if !hand {
            self.hover(false);
        }
        if hand && !carried {
            let far = if self.over { LEAVE } else { ENTER } * self.dpr;
            let cut: Vec<[i32; 5]> = self.app.boxes().iter().take(if open { 2 } else { 1 }).map(|b| {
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
    /// Whether the mouse is on the character. While a task runs it can be carried away too, and all else there lets clicks through.
    fn on_it(&self) -> bool {
        let mut at = POINT::default();
        if self.options.corner.is_some() || unsafe { GetCursorPos(&mut at) }.is_err() {
            return false;
        }
        let k = self.scale;
        self.app.boxes()[0].grow(4.0).has((at.x - self.at.left) as f32 / k, (at.y - self.at.top) as f32 / k)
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
                self.event(Event::Move(at.x - self.hand_at.left, at.y - self.hand_at.top));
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
            if on && self.app.away && !self.moves {
                // called back by the mouse while it was going
                self.appear();
                self.settle();
            }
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
        if let Event::Move(x, y) | Event::Down(x, y, _) | Event::Up(x, y) = e {
            self.point = (self.hand_at.left + x, self.hand_at.top + y);
        }
        if matches!(self.going, Going::Carried(_)) {
            match e {
                Event::Move(..) | Event::Left | Event::Down(..) | Event::Wheel(..) | Event::Look | Event::Screens => return,
                Event::Up(..) | Event::Lost => return self.release(),
                _ => {}
            }
        }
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
            Event::Lost => {}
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
