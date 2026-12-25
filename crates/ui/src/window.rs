//! Dive's own window, which is there while it is open, and the thread that has it, the handles over the shape and the icon next to the clock.
//! While it is closed nothing runs here: a message of the core is taken in, and the thread sleeps again.
use crate::app::{App, Cursor, DARK, Held, Key, LIGHT, SHADOW};
use crate::boxes::Use;
use crate::hold::{Holds, Mouse, What};
use crate::paint::{Canvas, Paint, Rect, Vector2, pixels};
use crate::panel::{KEY, YES};
use crate::reader;
use crate::state::State;
use crate::tray::{self, Face, Icon};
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
use windows::core::{PCWSTR, Result, w};

/// Size of what is in the window when it opens for the first time, and the least it can be, in Dive's own pixels.
const SIZE: (f32, f32) = (480.0, 640.0);
const LEAST: (f32, f32) = (400.0, 420.0);
/// How far the middle of the dot is from the two edges of the window that it opens at, and how near the window gets to the edges of the screen.
const INSIDE: f32 = 24.0;
const EDGE: f32 = 8.0;
/// How far around its edges the window can be taken there to size it.
const PULLS: f32 = 6.0;
/// How long the last picture stays while the shape on the glass takes over, in milliseconds.
const HANDS_OVER: f64 = 70.0;
/// The way begins so much later than the first picture: by then the shape on the glass is gone.
const WAITS: f64 = 25.0;
/// What pictures are drawn with takes 100 ms to make. It is made when the mouse comes to the dot, and kept for so long without a window.
const KEEPS: f64 = 30_000.0;
/// How far the mouse has to move on the dot until it carries it instead of clicking it.
const TAKES: i32 = 4;
/// So near to its first place, in the corner above the clock, it goes back to it.
const HOME: f32 = 26.0;
/// How far that is from both edges of the part of a screen the task bar leaves, as in the glass.
const CORNER: f32 = 34.0;
/// How long the handles stay out of the way of Dive's own mouse, in milliseconds.
const YIELDS: f64 = 700.0;

type Call = Arc<dyn Fn(&str, Value) + Send + Sync>;

/// For tests: a window far off the screen, without the keyboard, the icon next to the clock, and what other windows do. dpi: as on a screen with this one.
#[derive(Clone, Copy, Debug, Default)]
pub struct Options {
    pub corner: Option<(i32, i32)>,
    pub dpi: Option<u32>,
}
/// Where the shape is, as the glass tells it. All in screen pixels: left, top, right, bottom.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Dot {
    /// where it can be clicked and carried
    pub at: Option<[i32; 4]>,
    /// how large it looks, from its middle, in screen pixels
    pub r: f32,
    /// it is the period of words, which it carries along
    pub words: bool,
    /// what it shows, in words
    pub says: String,
    /// yes and no, next to a question
    pub answers: Option<[[i32; 4]; 2]>,
    /// a film or a game fills the screen
    pub hidden: bool,
}
/// What others need to know about the window.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Seen {
    pub open: bool,
    pub frame: Option<[i32; 4]>,
    /// where the button is that allows what Dive asks about, while the window shows it
    pub allow: Option<[i32; 4]>,
    pub window: isize,
    /// those over the shape
    pub handles: [isize; 3],
    /// pictures drawn so far
    pub drawn: u64,
}
enum In {
    Message(Value),
    Open,
    Dot(Dot),
    /// the handles are gone for a moment
    Way,
    Stop,
    /// from a screen reader. True: at the shape
    Act(bool, ActionRequest),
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
/// Runs on a thread of its own until this is dropped.
pub struct Ui {
    post: Arc<Post>,
    thread: Option<std::thread::JoinHandle<()>>,
}
impl Ui {
    /// call: what is done in it, by name and value. Called one after the other on a thread of its own.
    /// at_once: the same for what cannot wait, called right from the window: "drag" with a place or nothing, "home" with a place on a screen and how far across and down it.
    pub fn start(call: Call, at_once: Call, options: Options) -> Ui {
        let bell = unsafe { CreateEventW(None, false, false, PCWSTR::null()) }.map_or(0, |h| h.0 as isize);
        let post = Arc::new(Post { all: Default::default(), seen: Default::default(), bell });
        let (to, from) = std::sync::mpsc::channel::<(String, Value)>();
        let _ = std::thread::Builder::new().name("dive-calls".into()).spawn(move || for (name, value) in from {
            if name == "run" {
                // typed commands are about the window behind this one, so that comes back to the front first
                std::thread::sleep(Duration::from_millis(120));
            }
            call(&name, value);
        });
        let mine = post.clone();
        let thread = std::thread::Builder::new().name("dive-ui".into()).spawn(move || {
            if let Err(e) = Window::run(mine, to.clone(), at_once, options) {
                let _ = to.send(("broken".into(), json!(e.message().to_string())));
            }
        }).ok();
        Ui { post, thread }
    }
    /// One message of the core.
    pub fn send(&self, m: Value) {
        self.post.put(In::Message(m));
    }
    /// Opens the window with the keyboard in it.
    pub fn open(&self) {
        self.post.put(In::Open);
    }
    pub fn dot(&self, d: Dot) {
        self.post.put(In::Dot(d));
    }
    /// Dive's own mouse is about to click somewhere: nothing of this may lie there. Comes back once it is out of the way.
    pub fn give_way(&self) {
        let mut there = false;
        for h in self.seen().handles {
            let h = HWND(h as _);
            unsafe {
                if !h.is_invalid() && IsWindowVisible(h).as_bool() {
                    there = true;
                    let _ = ShowWindow(h, SW_HIDE);
                }
            }
        }
        if there {
            self.post.put(In::Way);
        }
    }
    pub fn seen(&self) -> Seen {
        *self.post.seen.lock()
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

pub(crate) enum Event {
    /// in the window, and on the screen
    Move(i32, i32, i32, i32),
    Left,
    Down(i32, i32, u32),
    Up(i32, i32),
    Wheel(i32, i32, f32),
    Key(u16, bool),
    Text(String),
    Compose(Option<(String, usize)>),
    Active(bool),
    Size,
    /// another screen with other pixels: how many, and where the window should be there
    Dpi(u32, RECT),
    Close,
    /// other screens, another size, other settings
    Screens,
    /// something else came to the front
    Front,
    Reader,
    /// the mouse on the shape, in screen pixels
    Hold(What, Mouse, i32, i32),
}
thread_local! {
    static EVENTS: RefCell<VecDeque<Event>> = const { RefCell::new(VecDeque::new()) };
    static CURSOR: Cell<Cursor> = const { Cell::new(Cursor::Arrow) };
    static HIGH: Cell<u16> = const { Cell::new(0) };
    /// the one at the shape, and the one of the window
    static READERS: RefCell<Vec<(isize, Adapter)>> = const { RefCell::new(vec![]) };
}
pub(crate) fn push(e: Event) {
    EVENTS.with(|q| q.borrow_mut().push_back(e));
}
/// Answers a screen reader that asks for what is in a window.
pub(crate) fn reads(h: HWND, wp: WPARAM, l: LPARAM) -> Option<LRESULT> {
    // the reader's own code must not be asked while it is telling something
    let answer = READERS.with(|r| r.try_borrow_mut().ok().and_then(|mut r| r.iter_mut().find(|r| r.0 == h.0 as isize).and_then(|(_, a)| a.handle_wm_getobject(accesskit_windows::WPARAM(wp.0), accesskit_windows::LPARAM(l.0), &mut Later))));
    answer.map(|a| LRESULT(Into::<accesskit_windows::LRESULT>::into(a).0))
}
fn read_out(h: HWND, tree: impl FnOnce() -> TreeUpdate) {
    let events = READERS.with(|r| r.borrow_mut().iter_mut().find(|r| r.0 == h.0 as isize).and_then(|(_, a)| a.update_if_active(tree)));
    if let Some(e) = events {
        e.raise();
    }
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
                push(Event::Wheel(at.x, at.y, ((wp.0 >> 16) & 0xffff) as i16 as f32 / 120.0));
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
            WM_ACTIVATE => {
                push(Event::Active(wp.0 & 0xffff != 0));
                return DefWindowProcW(h, m, wp, l);
            }
            WM_SIZE => push(Event::Size),
            WM_DPICHANGED => push(Event::Dpi((wp.0 & 0xffff) as u32, *(l.0 as *const RECT))),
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
    /// off: where the corner of what is drawn is in the window. part: None is all of it, with what is around it.
    fn draw(&mut self, app: &App, scale: f32, (w, h): (i32, i32), off: (i32, i32), part: Option<Rect>) -> Result<()> {
        unsafe {
            let fresh = self.surface.as_ref().is_none_or(|s| (s.1, s.2) != (w, h));
            if fresh {
                let s = self.device.CreateVirtualSurface(w as u32, h as u32, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_ALPHA_MODE_PREMULTIPLIED)?;
                self.visual.SetContent(&s)?;
                self.surface = Some((s, w, h));
            }
            let Some((surface, _, _)) = &self.surface else { return Ok(()) };
            let r = match part.filter(|_| !fresh) {
                Some(p) => pixels(Rect::new(p.x + off.0 as f32 / scale, p.y + off.1 as f32 / scale, p.w, p.h), scale, w, h),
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

// ---- the window ----

/// The window while it is open.
struct Room {
    app: App,
    glass: Option<Glass>,
    h: HWND,
    scale: f32,
    /// when something has to be drawn next
    next: f64,
    /// the panel on the screen, and the window, which is larger by the shadow, and while it opens and closes also reaches to the dot
    panel: RECT,
    whole: RECT,
    /// all of the window has to be drawn anew
    all: bool,
    /// how the mouse holds it: which edges it pulls, or none of them to carry it, where it was then, and where the panel was
    pulled: Option<((i32, i32), (i32, i32), RECT)>,
    /// it is only the dot again, and goes at this time
    ends: f64,
    told: f64,
    ime: Option<bool>,
}
struct Window {
    post: Arc<Post>,
    to: std::sync::mpsc::Sender<(String, Value)>,
    at_once: Call,
    options: Options,
    here: HINSTANCE,
    state: State,
    room: Option<Room>,
    /// what the next window is drawn with, and until when it is kept
    spare: Option<(std::rc::Rc<Paint>, f64)>,
    holds: Holds,
    dot: Dot,
    began: Instant,
    /// where the mouse was pressed on the dot, and whether it carries it since
    press: Option<(i32, i32, bool)>,
    turned: f64,
    /// until when the handles are out of the way of Dive's own mouse
    yields: f64,
    /// the screen the dot is on, and the window it was carried away from: until another one comes to the front it stays
    screen: HMONITOR,
    stays: HWND,
    /// which window was in front before this one
    back: HWND,
    /// how large they have made it, in Dive's own pixels
    was: Option<(f32, f32)>,
    /// where the dot last rested, and how large it was
    rested: Option<(i32, i32, f32)>,
    clicks: (u32, i32, i32, u32),
    eat: bool,
    icon: Option<Icon>,
    face: Option<(bool, bool)>,
    marks: Vec<HICON>,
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
/// Whether windows are to be dark here.
fn dark() -> bool {
    let (mut light, mut n) = (1u32, 4u32);
    unsafe {
        let _ = RegGetValueW(HKEY_CURRENT_USER, w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"), w!("AppsUseLightTheme"), RRF_RT_REG_DWORD, None, Some((&raw mut light).cast()), Some(&mut n));
    }
    light == 0
}
/// Both of them.
fn around(a: RECT, b: RECT) -> RECT {
    RECT { left: a.left.min(b.left), top: a.top.min(b.top), right: a.right.max(b.right), bottom: a.bottom.max(b.bottom) }
}
fn grown(a: RECT, by: i32) -> RECT {
    RECT { left: a.left - by, top: a.top - by, right: a.right + by, bottom: a.bottom + by }
}
impl Window {
    fn run(post: Arc<Post>, to: std::sync::mpsc::Sender<(String, Value)>, at_once: Call, options: Options) -> Result<()> {
        unsafe {
            SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            let here = HINSTANCE(GetModuleHandleW(None)?.0);
            RegisterClassExW(&WNDCLASSEXW { cbSize: size_of::<WNDCLASSEXW>() as u32, lpfnWndProc: Some(on_message), hInstance: here, lpszClassName: w!("DiveWindow"), ..Default::default() });
            let holds = Holds::new(here)?;
            let mut me = Window {
                post, to, at_once, options, here, state: State::default(), room: None, spare: None, holds, dot: Dot::default(), began: Instant::now(), press: None, turned: -1e6, yields: 0.0, screen: HMONITOR::default(), stays: HWND::default(),
                back: HWND::default(), was: None, rested: None, clicks: (0, 0, 0, 0), eat: false, icon: None, face: None, marks: vec![], seen: Seen::default(),
            };
            let dot = me.holds.all[0];
            READERS.with(|r| r.borrow_mut().push((dot.0 as isize, Adapter::new(accesskit_windows::HWND(dot.0), false, Acts(me.post.clone(), true)))));
            me.seen.handles = me.holds.all.map(|h| h.0 as isize);
            me.publish();
            let hook = options.corner.is_none().then(|| SetWinEventHook(EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND, None, Some(on_front), 0, 0, WINEVENT_OUTOFCONTEXT));
            if options.corner.is_none() {
                let post = me.post.clone();
                let to = Mutex::new(me.to.clone());
                me.icon = Some(Icon::start(Arc::new(move |name: &str, v: Value| if name == "open" { post.put(In::Open) } else {
                    let _ = to.lock().send((name.into(), v));
                })));
            }
            me.tray();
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
    fn now(&self) -> f64 {
        self.began.elapsed().as_secs_f64() * 1000.0
    }
    fn live(&mut self) {
        let bell = HANDLE(self.post.bell as _);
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
    /// Does all there is to do. How many milliseconds nothing will be, None when it is over.
    fn turn(&mut self) -> Option<u32> {
        loop {
            let next = self.post.all.lock().pop_front();
            self.tick();
            match next {
                Some(In::Stop) => return None,
                Some(In::Message(m)) => self.message(m),
                Some(In::Open) => self.open(true),
                Some(In::Dot(d)) => {
                    if let Some([l, t, r, b]) = d.at.filter(|_| !d.words) { self.rested = Some(((l + r) / 2, (t + b) / 2, if d.r > 0.0 { d.r } else { (r - l) as f32 / 4.0 })) }
                    self.dot = d;
                    self.holding();
                    self.tell_at_the_dot();
                }
                Some(In::Way) => {
                    self.yields = self.now() + YIELDS;
                    self.holds.hide();
                    if self.press.take().is_some_and(|p| p.2) {
                        // the mouse goes elsewhere now, and must not take it along
                        (self.at_once)("drag", Value::Null);
                    }
                }
                Some(In::Act(true, a)) if a.action == accesskit::Action::Click => match a.target_node.0 {
                    reader::OPEN => self.clicked(),
                    reader::ALLOW => self.answer(true),
                    reader::CANCEL => self.answer(false),
                    _ => {}
                },
                Some(In::Act(true, _)) => {}
                Some(In::Act(false, a)) => if let Some(r) = &mut self.room {
                    reader::act(&mut r.app, a);
                    r.next = 0.0;
                },
                None => break,
            }
            self.calls();
        }
        while let Some(e) = EVENTS.with(|q| q.borrow_mut().pop_front()) {
            self.tick();
            self.event(e);
            self.calls();
        }
        let now = self.now();
        if self.yields > 0.0 && now >= self.yields {
            // Dive has clicked, and theirs may touch it again
            self.yields = 0.0;
            self.holding();
        }
        if self.spare.as_ref().is_some_and(|s| now >= s.1) { self.spare = None }
        if self.room.as_ref().is_some_and(|r| now >= r.next) && self.can_be_seen() {
            self.draw(now);
            self.calls();
        }
        let wake = [self.room.as_ref().map(|r| r.next).filter(|_| self.can_be_seen()), Some(self.yields).filter(|t| *t > 0.0), self.spare.as_ref().map(|s| s.1)].into_iter().flatten().fold(f64::INFINITY, f64::min);
        Some(if wake.is_finite() { (wake - self.now()).max(0.0).ceil() as u32 } else { u32::MAX })
    }
    fn tick(&mut self) {
        let now = self.now();
        if let Some(r) = &mut self.room {
            r.app.now = now;
        }
    }
    fn can_be_seen(&self) -> bool {
        self.room.as_ref().is_some_and(|r| !unsafe { IsIconic(r.h) }.as_bool())
    }
    fn draw(&mut self, now: f64) {
        let Some(r) = &mut self.room else { return };
        if now >= r.ends { return self.shut() }
        let f = r.app.frame(now);
        r.next = f.next;
        if r.app.open && !f.moves && r.whole != grown(r.panel, (SHADOW * r.scale).ceil() as i32) {
            // it is all there, so the window needs no more room than that
            self.fit(false);
        }
        let Some(r) = &mut self.room else { return };
        let (w, h, off) = (r.whole.right - r.whole.left, r.whole.bottom - r.whole.top, (r.panel.left - r.whole.left, r.panel.top - r.whole.top));
        let all = f.moves || std::mem::take(&mut r.all);
        if !f.damage.empty() || all {
            let drawn = match &mut r.glass {
                Some(g) => g.draw(&r.app, r.scale, (w, h), off, Some(f.damage).filter(|_| !all)),
                None => Err(windows::core::Error::from(E_FAIL)),
            };
            if drawn.is_err() {
                // the graphics card went away, or its driver was changed: all of it anew
                r.glass = None;
                if let Ok(p) = Paint::new(false) {
                    r.glass = Glass::new(&p, r.h).ok();
                    r.app.renew(p);
                }
                (r.all, r.next) = (true, now + if r.glass.is_some() { 0.0 } else { 1000.0 });
                return;
            }
            self.seen.drawn += 1;
        }
        if r.app.gone() && r.ends == f64::INFINITY {
            // what is left looks like the shape, and that comes back in the same place
            r.ends = now + HANDS_OVER;
            r.next = r.ends;
            (self.at_once)("tuck", json!(false));
        } else if r.ends < f64::INFINITY { r.next = r.next.min(r.ends) }
        // a reader is told, but while it moves only now and then
        if r.next > now || now - r.told >= 250.0 {
            r.told = now;
            let (app, scale) = (&mut r.app, r.scale);
            read_out(r.h, || reader::tree(app, scale));
        }
        self.publish();
    }
    /// What was done in the window goes out. Closing it is done here.
    fn calls(&mut self) {
        let calls = self.room.as_mut().map(|r| std::mem::take(&mut r.app.calls)).unwrap_or_default();
        for (name, value) in calls {
            if name == "panel" && value == json!(false) {
                self.folds();
            }
            let _ = self.to.send((name.into(), value));
        }
        self.input_method();
    }
    fn tray(&mut self) {
        let Some(icon) = &self.icon else { return };
        let face = (self.state.listening, self.state.set("mode") == "key");
        if self.face != Some(face) {
            let size = unsafe { GetSystemMetricsForDpi(SM_CXSMICON, GetDpiForSystem()) }.max(16) as u32;
            icon.show(Face { awake: tray::dot(size, true), asleep: tray::dot(size, false), listening: face.0, by_key: face.1 });
            self.face = Some(face);
        }
    }
    fn message(&mut self, m: Value) {
        let (epoch, now) = (epoch(), self.now());
        let (ran, asked, spot) = (self.state.running, self.state.phase == "asking", self.state.settings.get("spot").cloned());
        if !self.state.take(&m, now, epoch) {
            return;
        }
        if let Some(r) = &mut self.room {
            r.app.message(&m);
            r.next = 0.0;
        }
        if m["type"] == "settings" && self.state.settings.get("spot") != spot.as_ref() && self.press.is_none() {
            self.home(self.screen);
        }
        if m["type"] == "state" {
            let asks = self.state.phase == "asking";
            if asks && !asked && !self.state.code.is_empty() {
                // a script has to be read, so the window shows it. It does not take the keyboard for that
                self.open(false);
            }
            if self.state.running && !ran && let Some(r) = &self.room && unsafe { GetForegroundWindow() } == r.h {
                // the task is about the window behind this one
                self.close();
            }
            if self.state.phase == "idle" {
                self.follow();
            }
        }
        self.tray();
        self.tell_at_the_dot();
    }
    fn tell_at_the_dot(&self) {
        let (s, d, open) = (&self.state, &self.dot, self.is_open());
        let size = d.at.map_or((1.0, 1.0), |[l, t, r, b]| ((r - l) as f32, (b - t) as f32));
        read_out(self.holds.all[0], || reader::at_the_dot(s, &d.says, open, size));
    }
    fn publish(&mut self) {
        self.seen.open = self.is_open();
        self.seen.window = self.room.as_ref().map_or(0, |r| r.h.0 as isize);
        (self.seen.frame, self.seen.allow) = (None, None);
        if let Some(r) = self.room.as_ref().filter(|_| self.can_be_seen()) {
            let (f, at) = (r.panel, (r.panel.left, r.panel.top));
            self.seen.frame = Some([f.left, f.top, f.right, f.bottom]).filter(|_| r.app.open);
            self.seen.allow = r.app.find(YES).filter(|(n, clip)| !clip.both(&n.r).empty()).map(|(n, _)| {
                let px = |v: f32| (v * r.scale).round() as i32;
                [at.0 + px(n.r.x), at.1 + px(n.r.y), at.0 + px(n.r.right()), at.1 + px(n.r.bottom())]
            });
        }
        let mut post = self.post.seen.lock();
        if self.seen != *post {
            *post = self.seen;
        }
    }

    // ---- the shape ----

    /// Lays the handles over the shape, or takes them away.
    fn holding(&mut self) {
        if self.yields > 0.0 {
            return;
        }
        if self.dot.hidden || self.is_open() && self.options.corner.is_none() {
            return self.holds.hide();
        }
        let a = self.dot.answers;
        // while it is carried its window stays where the mouse has it
        let dot = if self.press.is_some_and(|p| p.2) { return } else { self.dot.at };
        self.holds.put([dot, a.map(|a| a[0]), a.map(|a| a[1])]);
    }
    fn answer(&mut self, yes: bool) {
        if self.state.phase == "asking" {
            let _ = self.to.send(("answer".into(), json!(yes)));
        }
    }
    /// The dot was clicked: the window opens, comes to the front, or closes.
    fn clicked(&mut self) {
        // the second half of a double click does not undo the first
        if self.now() - self.turned < 350.0 {
            return;
        }
        self.turned = self.now();
        let there = self.room.as_ref().is_some_and(|r| r.app.open && self.can_be_seen() && (r.app.active || self.options.corner.is_some()));
        if there { self.close() } else { self.open(true) }
    }
    fn held(&mut self, what: What, m: Mouse, x: i32, y: i32) {
        match (m, self.press) {
            (Mouse::Move, None) if what == What::Dot && self.room.is_none() && self.spare.is_none() => self.spare = Paint::new(false).ok().map(|p| (p, self.now() + KEEPS)),
            (Mouse::Down, _) => self.press = Some((x, y, false)),
            (Mouse::Move, Some((a, b, carries))) if what == What::Dot => {
                if carries || (x - a).abs().max((y - b).abs()) > TAKES {
                    self.press = Some((a, b, true));
                    (self.at_once)("drag", json!([x, y]));
                }
            }
            (Mouse::Up | Mouse::Lost, Some((_, _, carries))) => {
                self.press = None;
                if carries {
                    self.dropped(x, y, m == Mouse::Lost);
                } else if m == Mouse::Up {
                    match what {
                        What::Dot => self.clicked(),
                        What::Yes => self.answer(true),
                        What::No => self.answer(false),
                    }
                }
                self.holding();
            }
            _ => {}
        }
    }
    /// It was let go. The glass has it at the nearest place where all of it can be seen, and that is remembered.
    fn dropped(&mut self, x: i32, y: i32, lost: bool) {
        (self.at_once)("drag", Value::Null);
        if self.dot.words || lost {
            return;
        }
        let at = POINT { x, y };
        let screen = unsafe { MonitorFromPoint(at, MONITOR_DEFAULTTONEAREST) };
        let ((all, free), k) = (monitor(screen), self.pixels(screen));
        let (hx, hy) = (free.right as f32 - CORNER * k, free.bottom as f32 - CORNER * k);
        let home = (x as f32 - hx).hypot(y as f32 - hy) <= HOME * k;
        let spot = if home { Value::Null } else { json!([(x - all.left) as f64 / (all.right - all.left).max(1) as f64, (y - all.top) as f64 / (all.bottom - all.top).max(1) as f64]) };
        self.state.settings.insert("spot".into(), spot.clone());
        (self.screen, self.stays) = (screen, unsafe { GetForegroundWindow() });
        if home {
            self.home(screen);
        }
        let _ = self.to.send(("spot".into(), spot));
    }
    fn pixels(&self, screen: HMONITOR) -> f32 {
        let (mut dpi, mut same) = (96, 96);
        unsafe {
            let _ = GetDpiForMonitor(screen, MDT_EFFECTIVE_DPI, &mut dpi, &mut same);
        }
        self.options.dpi.unwrap_or(dpi) as f32 / 96.0
    }
    /// Where the dot rests: on this screen, where they have put it.
    fn home(&mut self, screen: HMONITOR) {
        self.screen = screen;
        let r = if screen.is_invalid() { RECT::default() } else { monitor(screen).0 };
        let on = (r.right > r.left).then(|| json!([(r.left + r.right) / 2, (r.top + r.bottom) / 2]));
        (self.at_once)("home", json!({"on": on, "spot": self.state.settings.get("spot")}));
    }
    /// It goes along to the screen that is being worked on, but only between tasks.
    fn follow(&mut self) {
        if self.options.corner.is_some() || self.press.is_some() || self.state.phase != "idle" {
            return;
        }
        unsafe {
            let front = GetForegroundWindow();
            if front.is_invalid() || front == self.stays || self.room.as_ref().is_some_and(|r| r.h == front) {
                return;
            }
            self.stays = HWND::default();
            let screen = MonitorFromWindow(front, MONITOR_DEFAULTTONEAREST);
            if screen != self.screen {
                self.home(screen);
            }
        }
    }

    // ---- opening and closing ----

    fn is_open(&self) -> bool {
        self.room.as_ref().is_some_and(|r| r.app.open)
    }
    /// front: with the keyboard in it, and remembers which window to go back to.
    fn open(&mut self, front: bool) {
        unsafe {
            if self.room.is_none() {
                let before = GetForegroundWindow();
                if self.make().is_err() {
                    let _ = self.to.send(("broken".into(), json!("the window could not be made")));
                    return;
                }
                self.back = before;
            } else if !self.is_open() {
                // it is on its way back into the dot, and turns around
                self.back = GetForegroundWindow();
                self.fit(true);
                if let Some(r) = &mut self.room {
                    r.app.set_open(true);
                    r.app.activate(self.options.corner.is_some());
                    r.ends = f64::INFINITY;
                }
            }
            let Some(r) = &mut self.room else { return };
            r.next = 0.0;
            if self.options.corner.is_none() {
                if IsIconic(r.h).as_bool() {
                    let _ = ShowWindow(r.h, if front { SW_RESTORE } else { SW_SHOWNOACTIVATE });
                } else if !IsWindowVisible(r.h).as_bool() {
                    let _ = ShowWindow(r.h, if front { SW_SHOW } else { SW_SHOWNOACTIVATE });
                }
                if front {
                    let _ = SetForegroundWindow(r.h);
                    let _ = SetFocus(Some(r.h));
                } else {
                    let _ = SetWindowPos(r.h, Some(HWND_TOP), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
                }
            } else {
                let _ = ShowWindow(r.h, SW_SHOWNOACTIVATE);
            }
        }
        // the first picture is the dot itself, so the shape on the glass can go. What it takes to make all this is no part of the way
        self.tick();
        if let Some(r) = &mut self.room { r.app.begins(0.0) }
        let now = self.now();
        self.draw(now);
        (self.at_once)("tuck", json!(true));
        self.tick();
        if let Some(r) = &mut self.room { r.app.begins(WAITS) }
        self.holding();
        self.tell_at_the_dot();
    }
    /// Makes the window, on the screen where the dot is.
    fn make(&mut self) -> Result<()> {
        unsafe {
            let screen = if self.screen.is_invalid() { MonitorFromWindow(GetForegroundWindow(), MONITOR_DEFAULTTOPRIMARY) } else { self.screen };
            let (area, k) = (monitor(screen).1, self.pixels(screen));
            // the dot ends up in the corner of it that is nearest to the edge of the screen
            let (x, y, _) = self.rested.unwrap_or(((area.right as f32 - CORNER * k) as i32, (area.bottom as f32 - CORNER * k) as i32, 0.0));
            let (size, edge, inside) = (self.was.unwrap_or(SIZE), (EDGE * k) as i32, (INSIDE * k) as i32);
            let place = |size: f32, dot: i32, from: i32, to: i32| {
                let long = ((size * k) as i32).min(to - from - edge * 2);
                let at = if dot > (from + to) / 2 { dot + inside - long } else { dot - inside };
                (at.clamp(from + edge, to - edge - long), long)
            };
            let ((left, w), (top, h)) = (place(size.0, x, area.left, area.right), place(size.1, y, area.top, area.bottom));
            let mut panel = RECT { left, top, right: left + w, bottom: top + h };
            if let Some((left, top)) = self.options.corner {
                panel = RECT { left, top, right: left + (SIZE.0 * k) as i32, bottom: top + (SIZE.1 * k) as i32 };
            }
            let quiet = if self.options.corner.is_some() { WS_EX_NOACTIVATE } else { WS_EX_TOPMOST };
            let h = CreateWindowExW(WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOOLWINDOW | quiet, w!("DiveWindow"), w!("Dive"), WS_POPUP, panel.left, panel.top, panel.right - panel.left, panel.bottom - panel.top, None, None, Some(self.here), None)?;
            READERS.with(|r| r.borrow_mut().push((h.0 as isize, Adapter::new(accesskit_windows::HWND(h.0), false, Acts(self.post.clone(), false)))));
            for (big, metric) in [(ICON_SMALL, SM_CXSMICON), (ICON_BIG, SM_CXICON)] {
                if let Ok(i) = tray::make_icon(&tray::dot(GetSystemMetricsForDpi(metric, (k * 96.0) as u32).max(16) as u32, true)) {
                    SendMessageW(h, WM_SETICON, Some(WPARAM(big as usize)), Some(LPARAM(i.0 as isize)));
                    self.marks.push(i);
                }
            }
            // the one that was kept may be of a graphics card that went away
            let kept = self.spare.take().and_then(|(p, _)| Glass::new(&p, h).ok().map(|g| (p, g)));
            let (paint, glass) = match kept { Some(both) => both, None => { let p = Paint::new(false)?; let g = Glass::new(&p, h)?; (p, g) } };
            let mut app = App::new(paint, SIZE, self.now(), epoch(), calm());
            app.s = self.state.clone();
            self.room = Some(Room { app, glass: Some(glass), h, scale: k, next: 0.0, panel, whole: RECT::default(), all: true, pulled: None, ends: f64::INFINITY, told: f64::NEG_INFINITY, ime: None });
            self.dress();
            self.fit(true);
            if let Some(r) = &mut self.room {
                r.app.set_open(true);
                r.app.activate(self.options.corner.is_some());
            }
            Ok(())
        }
    }
    /// Light or dark, and how the caret blinks here.
    fn dress(&mut self) {
        let Some(r) = &mut self.room else { return };
        let dark = dark();
        r.app.l = if dark { DARK } else { LIGHT };
        r.app.calm = calm();
        let t = unsafe { GetCaretBlinkTime() };
        r.app.blink = if t == u32::MAX { 0.0 } else { t as f64 };
        r.app.change();
        r.next = 0.0;
    }
    /// Gives the window the room it needs around the panel. far: up to the dot as well, for the way from there or back.
    fn fit(&mut self, far: bool) {
        let rested = self.rested;
        let Some(r) = &mut self.room else { return };
        let (k, p) = (r.scale, r.panel);
        let mut whole = grown(p, (SHADOW * k).ceil() as i32);
        if let Some((x, y, wide)) = rested {
            r.app.dot = ((x - p.left) as f32 / k, (y - p.top) as f32 / k, wide / k);
            let e = wide.ceil() as i32 + 2;
            if far { whole = around(whole, RECT { left: x - e, top: y - e, right: x + e, bottom: y + e }) }
        }
        let inner = ((p.right - p.left) as f32 / k, (p.bottom - p.top) as f32 / k);
        if inner != r.app.inner {
            r.app.inner = inner;
            r.app.change();
        }
        r.app.off = ((p.left - whole.left) as f32 / k, (p.top - whole.top) as f32 / k);
        if whole != r.whole {
            (r.whole, r.all) = (whole, true);
            unsafe {
                let _ = SetWindowPos(r.h, None, whole.left, whole.top, whole.right - whole.left, whole.bottom - whole.top, SWP_NOZORDER | SWP_NOACTIVATE);
            }
        }
        r.next = 0.0;
    }
    /// Somebody else has moved or sized the window, such as a program that lays out all of them.
    fn measure(&mut self) {
        let Some(r) = &mut self.room else { return };
        let mut now = RECT::default();
        if r.pulled.is_some() || !r.app.open || unsafe { GetWindowRect(r.h, &mut now) }.is_err() || now == r.whole { return }
        let e = |a: i32, b: i32| b - a;
        r.panel = RECT { left: now.left + e(r.whole.left, r.panel.left), top: now.top + e(r.whole.top, r.panel.top), right: now.right + e(r.whole.right, r.panel.right), bottom: now.bottom + e(r.whole.bottom, r.panel.bottom) };
        self.fit(false);
    }
    /// Which edges of the window the mouse is on.
    fn edges(r: &Room, x: f32, y: f32) -> (i32, i32) {
        let (w, h) = r.app.inner;
        let on = |v: f32, far: f32| if v < PULLS / 2.0 { -1 } else if v > far - PULLS / 2.0 { 1 } else { 0 };
        // near a corner it takes both
        let near = |v: f32, far: f32| if v < 18.0 { -1 } else if v > far - 18.0 { 1 } else { 0 };
        match (on(x, w), on(y, h)) { (0, 0) => (0, 0), (a, 0) => (a, near(y, h)), (0, b) => (near(x, w), b), both => both }
    }
    /// The mouse carries it, or pulls at its edges.
    fn pulls(&mut self, x: i32, y: i32) {
        let Some(r) = &mut self.room else { return };
        let Some(((a, b), from, was)) = r.pulled else { return };
        let (dx, dy, mut p) = (x - from.0, y - from.1, was);
        if (a, b) == (0, 0) {
            p = RECT { left: was.left + dx, top: was.top + dy, right: was.right + dx, bottom: was.bottom + dy };
        } else {
            let (w, h) = ((LEAST.0 * r.scale) as i32, (LEAST.1 * r.scale) as i32);
            if a < 0 { p.left = (was.left + dx).min(was.right - w) }
            if a > 0 { p.right = (was.right + dx).max(was.left + w) }
            if b < 0 { p.top = (was.top + dy).min(was.bottom - h) }
            if b > 0 { p.bottom = (was.bottom + dy).max(was.top + h) }
        }
        r.panel = p;
        self.fit(false);
    }
    fn close(&mut self) {
        if let Some(r) = &mut self.room {
            r.app.set_open(false);
        }
        self.calls();
    }
    /// It becomes the dot again, and what was in front before it has the keyboard from this moment on.
    fn folds(&mut self) {
        let Some(r) = &mut self.room else { return };
        r.pulled = None;
        self.was = Some(r.app.inner).filter(|_| self.options.corner.is_none());
        unsafe {
            if GetForegroundWindow() == r.h && !self.back.is_invalid() && self.options.corner.is_none() {
                let _ = SetForegroundWindow(self.back);
            }
        }
        self.back = HWND::default();
        self.fit(true);
        self.holding();
        self.publish();
        self.tell_at_the_dot();
    }
    /// The window goes.
    fn shut(&mut self) {
        let Some(mut r) = self.room.take() else { return };
        if r.ends == f64::INFINITY { (self.at_once)("tuck", json!(false)) }
        unsafe {
            if r.glass.take().is_some() { self.spare = Some((r.app.p.clone(), self.began.elapsed().as_secs_f64() * 1000.0 + KEEPS)) }
            READERS.with(|a| a.borrow_mut().retain(|a| a.0 != r.h.0 as isize));
            let _ = DestroyWindow(r.h);
            for i in self.marks.drain(..) {
                let _ = DestroyIcon(i);
            }
        }
        self.holding();
        self.publish();
        self.tell_at_the_dot();
    }

    // ---- the keyboard and the mouse ----

    /// An input method only helps where text is written, and never with a key.
    fn input_method(&mut self) {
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
    fn place_input_method(&self) {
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
    fn keys_held() -> Held {
        let on = |k: VIRTUAL_KEY| unsafe { GetKeyState(k.0 as i32) } < 0;
        // the right Alt key of many keyboards says Ctrl too
        Held { shift: on(VK_SHIFT), ctrl: on(VK_CONTROL) && !on(VK_MENU) }
    }
    fn event(&mut self, e: Event) {
        match e {
            Event::Hold(what, m, x, y) => return self.held(what, m, x, y),
            Event::Front => {
                // something else may lie over it now
                let _ = self.dot.at.map(|_| self.follow());
                return;
            }
            Event::Reader => {
                self.tell_at_the_dot();
                if let Some(r) = &mut self.room {
                    (r.told, r.next) = (f64::NEG_INFINITY, 0.0);
                    r.app.change();
                }
                return;
            }
            Event::Screens => {
                (self.face, self.screen) = (None, HMONITOR::default());
                self.tray();
                self.follow();
                return self.dress();
            }
            Event::Size => return self.measure(),
            Event::Close => return self.close(),
            Event::Dpi(dpi, to) => {
                let Some(r) = &mut self.room else { return };
                // carried to a screen with other pixels, it stays where the mouse has it and gets as large as it is there
                let scale = self.options.dpi.unwrap_or(dpi) as f32 / 96.0;
                let _ = to;
                if scale != r.scale && r.app.open {
                    r.scale = scale;
                    (r.panel.right, r.panel.bottom) = (r.panel.left + (r.app.inner.0 * scale) as i32, r.panel.top + (r.app.inner.1 * scale) as i32);
                    if let Some(p) = &mut r.pulled { p.2 = RECT { right: p.2.left + r.panel.right - r.panel.left, bottom: p.2.top + r.panel.bottom - r.panel.top, ..p.2 } }
                    r.app.change();
                    self.fit(false);
                }
                return;
            }
            _ => {}
        }
        let now = self.now();
        let Some(r) = &mut self.room else { return };
        let (scale, off) = (r.scale, r.app.off);
        let own = |x: i32, y: i32| (x as f32 / scale - off.0, y as f32 / scale - off.1);
        r.next = r.next.min(now);
        match e {
            Event::Move(_, _, x, y) if r.pulled.is_some() => return self.pulls(x, y),
            Event::Move(x, y, ..) => {
                let (x, y) = own(x, y);
                let on = r.app.mouse_moved(x, y);
                let edges = Self::edges(r, x, y);
                CURSOR.set(if edges != (0, 0) && r.app.open && !r.app.holds() { Cursor::Pulls(edges.0, edges.1) } else { on });
            }
            Event::Left => r.app.mouse_left(),
            Event::Down(x, y, time) => {
                let (last, lx, ly, n) = self.clicks;
                let (quick, near) = unsafe { (GetDoubleClickTime(), GetSystemMetrics(SM_CXDOUBLECLK)) };
                let n = if time.wrapping_sub(last) <= quick && (x - lx).abs() <= near && (y - ly).abs() <= near { n % 3 + 1 } else { 1 };
                self.clicks = (time, x, y, n);
                let (a, b) = own(x, y);
                let edges = Self::edges(r, a, b);
                // the orange head carries it, where nothing stands that can be clicked
                if r.app.open && (edges != (0, 0) || b < crate::panel::TOP && r.app.at(a, b).is_none()) {
                    r.pulled = Some((edges, (x + r.whole.left, y + r.whole.top), r.panel));
                    return;
                }
                r.app.mouse_down(a, b, n, Self::keys_held());
            }
            Event::Up(x, y) => if r.pulled.take().is_none() {
                let (x, y) = own(x, y);
                r.app.mouse_up(x, y);
            },
            Event::Wheel(x, y, turns) => {
                let mut lines = 3u32;
                unsafe {
                    let _ = SystemParametersInfoW(SPI_GETWHEELSCROLLLINES, 0, Some((&raw mut lines).cast()), Default::default());
                }
                let (x, y) = own(x, y);
                r.app.wheel(x, y, -turns * lines.min(20) as f32 * 100.0 / 3.0);
            }
            Event::Key(k, again) => self.key(VIRTUAL_KEY(k), again),
            Event::Text(s) => if !std::mem::take(&mut self.eat) { r.app.typed(&s) },
            Event::Compose(c) => {
                r.app.composing(c);
                self.place_input_method();
            }
            Event::Active(on) => {
                r.app.activate(on);
                let h = r.h.0 as isize;
                let events = READERS.with(|r| r.borrow_mut().iter_mut().find(|r| r.0 == h).and_then(|(_, a)| a.update_window_focus_state(on)));
                if let Some(e) = events {
                    e.raise();
                }
            }
            _ => {}
        }
        if self.room.as_ref().is_some_and(|r| matches!(focused(&r.app), Some(Use::Field))) {
            self.place_input_method();
        }
    }
    fn key(&mut self, k: VIRTUAL_KEY, again: bool) {
        let held = Self::keys_held();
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
        let Some(r) = &mut self.room else { return };
        if again && matches!(key, Key::Enter | Key::Space | Key::Esc) && !(key == Key::Space && r.app.field().is_some()) {
            return;
        }
        // a space that pressed a button is not written into the field that comes after
        self.eat = key == Key::Space && r.app.field().is_none();
        r.app.key_down(key, held);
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
    fn cut(&mut self) {
        self.copy(true);
    }
    fn copy(&mut self, cut: bool) {
        if let Some(s) = self.room.as_mut().and_then(|r| r.app.copied(cut)) {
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
            if self.room.as_mut().is_some_and(|r| r.app.field().is_some()) && self.clipboard() {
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
        if let Some(r) = self.room.as_mut().filter(|_| !s.is_empty()) {
            r.app.typed(&s);
        }
    }
}
/// Milliseconds since 1970.
fn epoch() -> f64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64() * 1000.0)
}
const CF_UNICODETEXT: u32 = 13;
const WM_MOUSELEAVE: u32 = 0x2a3;
/// What has the keyboard.
fn focused(app: &App) -> Option<Use> {
    app.find(app.focus).map(|n| n.0.kind_of)
}
