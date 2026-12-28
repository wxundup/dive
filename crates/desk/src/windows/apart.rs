//! A desktop of its own that nobody sees: Windows keeps it beside the one on the screen, with windows, a mouse and a keyboard that have nothing to do with theirs.
//!
//! A program that is started on it stays on it, and so does all it starts. Windows hands real input only to the desktop on the screen, so here the mouse and the
//! keyboard are messages to the windows, and a picture is put together from what each window paints of itself.
use crate::beside::Beside;
use crate::hands::Device;
use crate::screen::Canvas;
use crate::win::{self, h};
use dive_types::{Area, Picture};
use parking_lot::Mutex;
use std::sync::{LazyLock, OnceLock, Weak};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Storage::Xps::{PRINT_WINDOW_FLAGS, PrintWindow};
use windows::Win32::System::StationsAndDesktops::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, HSTRING, PWSTR};

/// What the desktop is called.
pub const NAME: &str = "DiveDesk";

/// Keeps the desktop open. It goes away with the last program on it.
pub struct Desk(HDESK, String);
unsafe impl Send for Desk {}
unsafe impl Sync for Desk {}
impl Desk {
    /// Opens it, or makes it.
    pub fn open(name: &str) -> windows::core::Result<Self> {
        let desk = unsafe { CreateDesktopW(&HSTRING::from(name), None, None, DESKTOP_CONTROL_FLAGS(0), GENERIC_ALL.0, None)? };
        Ok(Self(desk, name.into()))
    }
    /// Starts a program there. inherit: it gets the handles that were made for it. Returns its handle and its number.
    pub fn start(&self, line: &str, folder: Option<&str>, set: impl FnOnce(&mut STARTUPINFOW), inherit: bool) -> windows::core::Result<(win::Held, u32)> {
        let mut desk: Vec<u16> = self.1.encode_utf16().chain([0]).collect();
        let mut line: Vec<u16> = line.encode_utf16().chain([0]).collect();
        let folder = folder.map(HSTRING::from);
        let mut start = STARTUPINFOW { cb: size_of::<STARTUPINFOW>() as u32, lpDesktop: PWSTR(desk.as_mut_ptr()), ..Default::default() };
        set(&mut start);
        let mut child = PROCESS_INFORMATION::default();
        unsafe {
            CreateProcessW(None, Some(PWSTR(line.as_mut_ptr())), None, None, inherit, CREATE_NO_WINDOW, None, folder.as_ref().map_or(windows::core::PCWSTR::null(), |f| windows::core::PCWSTR(f.as_ptr())), &start, &mut child)?;
            let _ = CloseHandle(child.hThread);
        }
        Ok((win::Held(child.hProcess), child.dwProcessId))
    }
}
impl Drop for Desk {
    fn drop(&mut self) {
        unsafe { let _ = CloseDesktop(self.0); }
    }
}
/// Runs the rest of this command line on the desktop called `name`, with the same input and output, and returns its exit code. All that it starts comes up there too.
/// skip: how many parts of the line belong to this program.
pub fn run_on(name: &str, skip: usize) -> i32 {
    use windows::Win32::System::Console::*;
    let line = unsafe { windows::Win32::System::Environment::GetCommandLineW().to_string() }.unwrap_or_default();
    let mut rest = line.as_str();
    for _ in 0..skip {
        let (mut quoted, mut end) = (false, rest.len());
        for (i, c) in rest.char_indices() { if c == '"' { quoted = !quoted } else if c == ' ' && !quoted { end = i; break } }
        rest = rest[end..].trim_start();
    }
    let no = |e: &dyn std::fmt::Display| { eprintln!("No desktop of its own: {e}"); 3 }; // whoever started this reads it
    let desk = match Desk::open(name) { Ok(d) => d, Err(e) => return no(&e) };
    let started = desk.start(rest, None, |s| unsafe {
        s.dwFlags = STARTF_USESTDHANDLES;
        [s.hStdInput, s.hStdOutput, s.hStdError] = [STD_INPUT_HANDLE, STD_OUTPUT_HANDLE, STD_ERROR_HANDLE].map(|h| GetStdHandle(h).unwrap_or_default());
        for h in [s.hStdInput, s.hStdOutput, s.hStdError] { let _ = SetHandleInformation(h, HANDLE_FLAG_INHERIT.0, HANDLE_FLAG_INHERIT); }
    }, true);
    let child = match started { Ok((child, _)) => child, Err(e) => return no(&e) };
    let mut code = 1;
    unsafe {
        WaitForSingleObject(child.0, INFINITE);
        let _ = GetExitCodeProcess(child.0, &mut code);
    }
    code as i32
}

/// The desktop this program was started on.
pub fn name() -> String {
    let (mut name, mut n) = ([0u16; 128], 0);
    unsafe {
        let Ok(d) = GetThreadDesktop(GetCurrentThreadId()) else { return String::new() };
        let _ = GetUserObjectInformationW(HANDLE(d.0), UOI_NAME, Some(name.as_mut_ptr() as _), 256, Some(&mut n));
    }
    String::from_utf16_lossy(&name[..(n as usize / 2).saturating_sub(1)])
}
/// Whether this program runs on such a desktop.
pub fn here() -> bool {
    static HERE: OnceLock<bool> = OnceLock::new();
    *HERE.get_or_init(|| name().starts_with(NAME))
}

/// The windows on their desktop, whichever this program is on. For making sure that nothing got there.
pub fn theirs() -> Vec<(isize, String)> {
    unsafe extern "system" fn each(h: HWND, to: LPARAM) -> BOOL {
        unsafe { (*(to.0 as *mut Vec<isize>)).push(h.0 as isize) };
        true.into()
    }
    let mut out: Vec<isize> = vec![];
    unsafe {
        let Ok(d) = OpenDesktopW(windows::core::w!("Default"), DESKTOP_CONTROL_FLAGS(0), false, DESKTOP_ENUMERATE.0 | DESKTOP_READOBJECTS.0) else { return vec![] };
        let _ = EnumDesktopWindows(Some(d), Some(each), LPARAM(&mut out as *mut _ as isize));
        let _ = CloseDesktop(d);
        out.into_iter().filter(|w| IsWindowVisible(h(*w)).as_bool()).map(|w| (w, win::title(w))).filter(|w| !w.1.is_empty()).collect()
    }
}

// --- pictures ---------------------------------------------------------------------

/// A window as it is seen, without the invisible edge Windows gives it.
pub fn edge(hwnd: isize) -> Option<Area> {
    let mut r = RECT::default();
    unsafe {
        if DwmGetWindowAttribute(h(hwnd), DWMWA_EXTENDED_FRAME_BOUNDS, &mut r as *mut _ as _, size_of::<RECT>() as u32).is_err() || r.right <= r.left {
            GetWindowRect(h(hwnd), &mut r).ok()?;
        }
    }
    Some(win::area(r))
}
/// What a window shows, also when others lie over it.
pub fn picture(hwnd: isize) -> Option<(Area, Picture)> {
    let mut r = RECT::default();
    unsafe { GetWindowRect(h(hwnd), &mut r).ok()? };
    let full = win::area(r);
    let (w, t) = (full.2 - full.0, full.3 - full.1);
    if w <= 0 || t <= 0 || w > 16000 || t > 16000 { return None }
    let c = Canvas::new(w, t)?;
    unsafe { PrintWindow(h(hwnd), c.dc(), PRINT_WINDOW_FLAGS(2)) }.ok().ok()?; // PW_RENDERFULLCONTENT: also what the graphics card draws
    let seen = edge(hwnd).unwrap_or(full);
    let at = (seen.0.max(full.0), seen.1.max(full.1), seen.2.min(full.2), seen.3.min(full.3));
    let mut out = Picture::new((at.2 - at.0).max(1) as usize, (at.3 - at.1).max(1) as usize);
    let px = c.pixels();
    for y in 0..out.h {
        let from = ((y as i32 + at.1 - full.1) * w + at.0 - full.0) as usize * 4;
        for x in 0..out.w {
            let (i, o) = (from + x * 4, (y * out.w + x) * 3);
            if let Some(p) = px.get(i..i + 3) { out.rgb[o..o + 3].copy_from_slice(&[p[2], p[1], p[0]]) }
        }
    }
    Some((at, out))
}
/// The windows of Dive itself: the glass over the others with its shape, the handles on that, and its own window.
pub const OURS: [&str; 4] = ["DiveGlass", "DiveGlassButton", "DiveHandle", "DiveWindow"];
/// The windows that are there to see, front first, without Dive's own.
pub fn shown() -> Vec<isize> {
    win::all().into_iter().filter(|w| !OURS.contains(&&*win::class(*w))).filter(|w| unsafe {
        let mut cloaked = 0u32;
        let _ = DwmGetWindowAttribute(h(*w), DWMWA_CLOAKED, &mut cloaked as *mut u32 as _, 4);
        IsWindowVisible(h(*w)).as_bool() && !IsIconic(h(*w)).as_bool() && cloaked == 0
    }).collect()
}
/// What the windows show at these places, as if Dive were not there.
pub fn behind(parts: &[Area]) -> Vec<Picture> {
    let mut out: Vec<Picture> = parts.iter().map(|a| Picture { w: (a.2 - a.0) as usize, h: (a.3 - a.1) as usize, rgb: vec![32; (a.2 - a.0) as usize * (a.3 - a.1) as usize * 3] }).collect();
    let mut open: Vec<bool> = vec![true; parts.len()];
    let mut layers = vec![];
    for hwnd in shown() {
        if !open.contains(&true) { break }
        let Some(at) = edge(hwnd) else { continue };
        let there: Vec<usize> = (0..parts.len()).filter(|i| { let a = parts[*i]; open[*i] && at.0 < a.2 && at.2 > a.0 && at.1 < a.3 && at.3 > a.1 }).collect();
        if there.is_empty() || unsafe { IsHungAppWindow(h(hwnd)) }.as_bool() { continue }
        let mut r = RECT::default();
        if unsafe { GetWindowRect(h(hwnd), &mut r) }.is_err() { continue }
        let full = win::area(r);
        let Some(c) = Canvas::new((full.2 - full.0).clamp(1, 16000), (full.3 - full.1).clamp(1, 16000)) else { continue };
        if !unsafe { PrintWindow(h(hwnd), c.dc(), PRINT_WINDOW_FLAGS(2)) }.as_bool() { continue }
        for i in &there { let a = parts[*i]; open[*i] = !(at.0 <= a.0 && at.1 <= a.1 && at.2 >= a.2 && at.3 >= a.3) }
        layers.push((at, full, c, there));
    }
    for (at, full, c, there) in layers.iter().rev() {
        let (px, wide) = (c.pixels(), (full.2 - full.0) as usize);
        for i in there {
            let (a, o) = (parts[*i], &mut out[*i]);
            let (l, t, r, b) = (a.0.max(at.0).max(full.0), a.1.max(at.1).max(full.1), a.2.min(at.2).min(full.2), a.3.min(at.3).min(full.3));
            for y in t..b {
                let from = ((y - full.1) as usize * wide + (l - full.0) as usize) * 4;
                let to = ((y - a.1) as usize * o.w + (l - a.0) as usize) * 3;
                let n = (r - l).max(0) as usize;
                let (Some(from), Some(to)) = (px.get(from..from + n * 4), o.rgb.get_mut(to..to + n * 3)) else { continue };
                for (f, t) in from.as_chunks::<4>().0.iter().zip(to.as_chunks_mut::<3>().0) { *t = [f[2], f[1], f[0]] }
            }
        }
    }
    out
}
/// A part of this desktop, put together from its windows.
pub fn grab(mon: Area) -> Picture { grab_of(mon, &shown()) }
/// The same with only these windows, front first.
pub fn grab_of(mon: Area, windows: &[isize]) -> Picture {
    let (w, t) = ((mon.2 - mon.0).max(1) as usize, (mon.3 - mon.1).max(1) as usize);
    let mut out = Picture { w, h: t, rgb: vec![32; w * t * 3] };
    let mut layers = vec![];
    for &hwnd in windows.iter().filter(|w| !crate::screen::guarded(**w)) {
        let Some(at) = edge(hwnd) else { continue };
        if at.0 >= mon.2 || at.2 <= mon.0 || at.1 >= mon.3 || at.3 <= mon.1 { continue }
        if let Some(p) = picture(hwnd) { layers.push(p) }
        if at.0 <= mon.0 && at.1 <= mon.1 && at.2 >= mon.2 && at.3 >= mon.3 { break } // nothing shows from behind it
    }
    for (at, p) in layers.iter().rev() {
        for y in 0..p.h as i32 {
            let ty = at.1 + y - mon.1;
            if ty < 0 || ty >= t as i32 { continue }
            let (l, r) = ((at.0 - mon.0).max(0), (at.0 - mon.0 + p.w as i32).min(w as i32));
            if l >= r { continue }
            let from = (y as usize * p.w + (l - (at.0 - mon.0)) as usize) * 3;
            let to = (ty as usize * w + l as usize) * 3;
            let n = (r - l) as usize * 3;
            out.rgb[to..to + n].copy_from_slice(&p.rgb[from..from + n]);
        }
    }
    out
}

// --- the mouse and the keyboard ---------------------------------------------------------

#[derive(Default)]
struct Pointer {
    at: (i32, i32),
    /// the window a button went down in, which gets all until it comes up
    held: Option<isize>,
    /// which buttons are down, as WM_MOUSEMOVE wants them
    buttons: u32,
    /// for telling a double click: when, where, which button, how many
    last: Option<(Instant, (i32, i32), u32, u32)>,
    /// keys that are down now
    down: Vec<u16>,
}
/// A mouse and a keyboard for this desktop, or for one window on theirs.
#[derive(Default)]
pub struct Posted(Mutex<Pointer>, Weak<Beside>);

fn place(x: i32, y: i32) -> LPARAM {
    LPARAM((((y as u16 as u32) << 16) | x as u16 as u32) as i32 as isize)
}
fn post(hwnd: isize, message: u32, w: usize, l: LPARAM) -> bool {
    let mut waiting = WAITING.lock();
    *waiting = (if waiting.1.elapsed() > Duration::from_millis(500) { 1 } else { waiting.0 + 1 }, Instant::now()); // whatever is older has been read
    drop(waiting);
    unsafe { PostMessageW(Some(h(hwnd)), message, WPARAM(w), l) }.is_ok()
}
/// While this lives, no other program gets its turn before this thread. On a busy PC one did in the middle of a click, and a button that only shows under the mouse was gone before the click was over.
struct Urgent(i32);
impl Urgent {
    fn new() -> Self {
        unsafe {
            let before = GetThreadPriority(GetCurrentThread());
            let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_TIME_CRITICAL);
            Self(before)
        }
    }
}
impl Drop for Urgent {
    fn drop(&mut self) { unsafe { let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY(self.0)); } }
}
/// How many messages went out since the last time everything was read, and when the last one did.
static WAITING: LazyLock<Mutex<(usize, Instant)>> = LazyLock::new(|| Mutex::new((0, Instant::now())));
/// Waits until a window has dealt with all of them. A program answers this question each time it goes for its next message, so the answers count them.
/// Without it a letter that follows Tab or Enter would overtake it: Windows makes those letters only when the program reads the key.
pub(crate) fn drained(hwnd: isize) {
    let messages = std::mem::take(&mut WAITING.lock().0);
    for _ in 0..messages.min(400) + 2 {
        let mut answer = 0;
        if unsafe { SendMessageTimeoutW(h(hwnd), WM_NULL, WPARAM(0), LPARAM(0), SMTO_ABORTIFHUNG, 250, Some(&mut answer)) }.0 == 0 { return }
    }
}
/// The window that has the keyboard here.
pub fn focused() -> isize { focus_of(front()) }
/// The part of a window that has the keyboard, as far as its program knows. The window itself when no part has it.
pub fn focus_of(window: isize) -> isize {
    if window == 0 { return 0 }
    unsafe {
        let mut gui = GUITHREADINFO { cbSize: size_of::<GUITHREADINFO>() as u32, ..Default::default() };
        let thread = GetWindowThreadProcessId(h(window), None);
        if GetGUIThreadInfo(thread, &mut gui).is_ok() {
            if gui.flags.contains(GUI_INMENUMODE) && !gui.hwndMenuOwner.is_invalid() { return gui.hwndMenuOwner.0 as isize }
            if !gui.hwndFocus.is_invalid() { return gui.hwndFocus.0 as isize }
        }
    }
    window
}
/// The window in front here. Windows only names one while its thread has been made active, so otherwise it is the first that can be seen.
pub fn front() -> isize {
    let f = unsafe { GetForegroundWindow() }.0 as isize;
    if f != 0 && unsafe { IsWindowVisible(h(f)) }.as_bool() { return f }
    shown().into_iter().find(|w| {
        let style = unsafe { GetWindowLongW(h(*w), GWL_EXSTYLE) } as u32;
        style & (WS_EX_TOOLWINDOW.0 | WS_EX_NOACTIVATE.0) == 0 && edge(*w).is_some_and(|e| e.2 - e.0 > 20 && e.3 - e.1 > 20) && !win::title(*w).is_empty()
    }).unwrap_or(0)
}
/// Brings a window here to the front and gives it the keyboard.
pub fn activate(hwnd: isize) {
    unsafe {
        let root = GetAncestor(h(hwnd), GA_ROOT);
        let root = if root.is_invalid() { h(hwnd) } else { root };
        if IsIconic(root).as_bool() { let _ = ShowWindow(root, SW_RESTORE); }
        // another window of the same program may have the keyboard while this one is in front
        if GetForegroundWindow() == root && GetAncestor(h(focus_of(root.0 as isize)), GA_ROOT) == root { return }
        let (mine, other) = (GetCurrentThreadId(), GetWindowThreadProcessId(root, None));
        let joined = AttachThreadInput(mine, other, true).as_bool();
        let _ = BringWindowToTop(root);
        let _ = SetForegroundWindow(root);
        let _ = SetActiveWindow(root);
        if joined { let _ = AttachThreadInput(mine, other, false); }
        if front() != root.0 as isize { // Windows raises no window here for a program that is not the active one, but it does put one above all others and back
            for at in [HWND_TOPMOST, HWND_NOTOPMOST] { let _ = SetWindowPos(root, Some(at), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE); }
        }
    }
}

/// Windows asks this before a click. An open list says no: brought to the front, it would close before the click arrives.
fn wants_front(w: isize, hit: i32, message: u32) -> bool {
    let mut answer = 0;
    unsafe {
        let root = GetAncestor(h(w), GA_ROOT);
        SendMessageTimeoutW(h(w), WM_MOUSEACTIVATE, WPARAM(root.0 as usize), LPARAM((message << 16 | hit as u16 as u32) as i32 as isize), SMTO_ABORTIFHUNG, 200, Some(&mut answer));
    }
    !matches!(answer as u32, MA_NOACTIVATE | MA_NOACTIVATEANDEAT)
}

impl Posted {
    /// For the window this one works in, wherever it lies.
    pub(crate) fn within(b: Weak<Beside>) -> Self { Self(Mutex::default(), b) }
    fn under(&self, x: i32, y: i32) -> Option<(isize, i32)> {
        let Some(b) = self.1.upgrade() else { return under(x, y) };
        let top = b.layers().into_iter().find(|w| edge(*w).is_some_and(|r| r.0 <= x && x < r.2 && r.1 <= y && y < r.3))?;
        Some(part_at(top, x, y))
    }
    /// Whether a button or a key is down.
    pub(crate) fn holds(&self) -> bool { let p = self.0.lock(); p.buttons != 0 || !p.down.is_empty() }
    pub(crate) fn at(&self) -> (i32, i32) { self.0.lock().at }
    /// The part of its window at a point.
    pub(crate) fn part(&self, x: i32, y: i32) -> Option<isize> { self.under(x, y).map(|u| u.0) }
    fn focused(&self) -> isize { self.1.upgrade().map_or_else(focused, |b| b.focused()) }
    fn button(&self, message: (u32, u32, u32), hit_message: u32, bit: u32, up: bool) {
        let (down_m, up_m, double_m) = message;
        let mut p = self.0.lock();
        let (x, y) = p.at;
        if up {
            p.buttons &= !bit;
            let Some(w) = p.held.take().or_else(|| self.under(x, y).map(|u| u.0)) else { return };
            let keys = p.buttons | mods(&p.down);
            drop(p);
            let mut c = POINT { x, y };
            unsafe { let _ = ScreenToClient(h(w), &mut c); }
            post(w, up_m, keys as usize, place(c.x, c.y));
            return;
        }
        let Some((w, hit)) = self.under(x, y) else { return };
        let count = match p.last { Some((t, at, b, n)) if b == bit && n < 2 && t.elapsed() < Duration::from_millis(450) && (at.0 - x).abs() < 5 && (at.1 - y).abs() < 5 => n + 1, _ => 1 };
        p.last = Some((Instant::now(), (x, y), bit, count));
        let keys = p.buttons | bit | mods(&p.down);
        match self.1.upgrade() {
            Some(b) => b.set_focus(w), // its window stays where it is
            None => if wants_front(w, hit, message.0) { activate(w) },
        }
        if hit != HTCLIENT as i32 {
            drop(p);
            match hit as u32 {
                HTCLOSE if bit == 1 => { post(w, WM_SYSCOMMAND, SC_CLOSE as usize, place(x, y)); }
                HTMAXBUTTON if bit == 1 => { let zoomed = unsafe { IsZoomed(h(w)) }.as_bool(); post(w, WM_SYSCOMMAND, if zoomed { SC_RESTORE } else { SC_MAXIMIZE } as usize, place(x, y)); }
                HTCAPTION | HTMINBUTTON => {} // moving a window asks for the real mouse, and there is nothing to get out of the way of
                _ => { post(w, hit_message, hit as usize, place(x, y)); }
            }
            return;
        }
        p.buttons |= bit;
        p.held = Some(w);
        drop(p);
        let mut c = POINT { x, y };
        let twice = unsafe {
            let _ = ScreenToClient(h(w), &mut c);
            count == 2 && GetClassLongPtrW(h(w), GCL_STYLE) as u32 & CS_DBLCLKS.0 != 0
        };
        // Windows takes the mouse away again right after it moved, because the real one is elsewhere. So a button that only shows under the mouse gets all of the click at once, see Urgent
        post(w, WM_MOUSEMOVE, (keys & !bit) as usize, place(c.x + 1, c.y)); // a browser passes over a move to where the mouse was last
        post(w, if twice { double_m } else { down_m }, keys as usize, place(c.x, c.y));
    }
    fn moved(&self, x: i32, y: i32) {
        let mut p = self.0.lock();
        p.at = (x, y);
        let (held, keys) = (p.held, p.buttons | mods(&p.down));
        drop(p);
        let Some(w) = held.or_else(|| self.under(x, y).filter(|u| u.1 == HTCLIENT as i32).map(|u| u.0)) else { return };
        let mut c = POINT { x, y };
        unsafe { let _ = ScreenToClient(h(w), &mut c); }
        post(w, WM_MOUSEMOVE, keys as usize, place(c.x, c.y));
    }
    fn wheel(&self, amount: i32, across: bool) {
        let p = self.0.lock();
        let ((x, y), keys) = (p.at, p.buttons | mods(&p.down));
        drop(p);
        let Some((w, _)) = self.under(x, y) else { return };
        let peg = self.1.upgrade().filter(|b| crate::beside::draws_itself(w) && b.behind()).and_then(|_| Peg::at(x, y));
        post(w, if across { WM_MOUSEHWHEEL } else { WM_MOUSEWHEEL }, ((amount as u32) << 16 | keys) as usize, place(x, y));
        if peg.is_some() { drained(w) }
    }
    fn key(&self, vk: u16, up: bool, extended: bool) {
        let mut p = self.0.lock();
        p.down.retain(|k| *k != vk);
        if !up { p.down.push(vk) }
        let down = p.down.clone();
        drop(p);
        let w = self.focused();
        if w == 0 { return }
        let alt = down.contains(&0x12) && !down.contains(&0x11) || vk == 0x12;
        let scan = unsafe { MapVirtualKeyW(vk as u32, MAPVK_VK_TO_VSC) };
        let l = 1 | scan << 16 | if extended { 1 << 24 } else { 0 } | if alt { 1 << 29 } else { 0 } | if up { 3 << 30 } else { 0 };
        let message = match (alt, up) { (true, false) => WM_SYSKEYDOWN, (true, true) => WM_SYSKEYUP, (_, false) => WM_KEYDOWN, _ => WM_KEYUP };
        // letters that are still waiting would be read with Ctrl down: "Hello" and then Ctrl+O became Ctrl+H as well
        if !up && matches!(vk, 0x11 | 0x12) && WAITING.lock().0 > 0 { drained(w) }
        with_state(w, &down, up, || {
            post(w, message, vk as usize, LPARAM(l as i32 as isize));
            if !up && !matches!(vk, 0x10..=0x12) || !down.is_empty() { drained(w) }
        });
    }
}
/// The window with which Windows itself carries something for the thread of this one.
fn carrier(w: isize) -> Option<isize> {
    unsafe {
        let mut gui = GUITHREADINFO { cbSize: size_of::<GUITHREADINFO>() as u32, ..Default::default() };
        GetGUIThreadInfo(GetWindowThreadProcessId(h(w), None), &mut gui).ok()?;
        Some(gui.hwndCapture.0 as isize).filter(|c| *c != 0 && win::class(*c) == "CLIPBRDWNDCLASS")
    }
}
/// The app asks Windows which keys are down while it reads the message, so that has to be true for its thread meanwhile. What they hold on their real
/// keyboard, such as Shift in a game, must not get into it: "bread" became "Bread", and with Ctrl it would be a shortcut.
fn with_state(w: isize, down: &[u16], up: bool, send: impl FnOnce()) {
    const HELD: [usize; 9] = [0x10, 0x11, 0x12, 0xA0, 0xA1, 0xA2, 0xA3, 0xA4, 0xA5];
    let ours = down.iter().any(|k| matches!(k, 0x10..=0x12));
    if up && !ours { return send() }
    unsafe {
        let mut m = MSG::default();
        let _ = PeekMessageW(&mut m, None, 0, 0, PM_NOREMOVE); // gives this thread a queue
        let (mine, other) = (GetCurrentThreadId(), GetWindowThreadProcessId(h(w), None));
        let joined = AttachThreadInput(mine, other, true).as_bool();
        let mut keys = [0u8; 256];
        let _ = GetKeyboardState(&mut keys);
        let mut before = keys;
        if !ours && HELD.iter().all(|k| keys[*k] & 0x80 == 0) && keys[0x14] & 1 == 0 {
            send(); // as it should be
            if joined { let _ = AttachThreadInput(mine, other, false); }
            return;
        }
        // afterwards it is as on their keyboard when it is the window they are in, and otherwise nothing is held
        let theirs = !here() && GetWindowThreadProcessId(GetForegroundWindow(), None) == other;
        for k in HELD {
            keys[k] = 0;
            before[k] = if theirs && GetAsyncKeyState(k as i32) < 0 { 0x80 } else { 0 };
        }
        keys[0x14] = 0; // letters are pressed as if Caps Lock were off
        for k in down {
            keys[*k as usize] = 0x80;
            if let Some(l) = match k { 0x10 => Some(0xA0), 0x11 => Some(0xA2), 0x12 => Some(0xA4), _ => None } { keys[l] = 0x80 }
        }
        let _ = SetKeyboardState(&keys);
        send();
        let _ = SetKeyboardState(&before);
        if joined { let _ = AttachThreadInput(mine, other, false); }
    }
}
fn mods(down: &[u16]) -> u32 {
    (if down.contains(&0x10) { 4 } else { 0 }) | if down.contains(&0x11) { 8 } else { 0 }
}
/// The whole window at a point.
pub fn root_at(x: i32, y: i32) -> isize {
    unsafe { GetAncestor(WindowFromPoint(POINT { x, y }), GA_ROOT).0 as isize }
}
/// The window at a point, and which part of it: HTCLIENT is the inside.
fn under(x: i32, y: i32) -> Option<(isize, i32)> {
    unsafe {
        let w = WindowFromPoint(POINT { x, y });
        if w.is_invalid() { return None }
        let mut hit = 0;
        SendMessageTimeoutW(w, WM_NCHITTEST, WPARAM(0), place(x, y), SMTO_ABORTIFHUNG, 200, Some(&mut hit));
        Some((w.0 as isize, if hit == 0 { HTCLIENT as i32 } else { hit as i32 }))
    }
}

/// The innermost part of this window at a point, also when other windows lie over it, and what is there.
fn part_at(top: isize, x: i32, y: i32) -> (isize, i32) {
    unsafe {
        let mut w = top;
        loop {
            let mut p = POINT { x, y };
            let _ = ScreenToClient(h(w), &mut p);
            let c = ChildWindowFromPointEx(h(w), p, CWP_SKIPINVISIBLE | CWP_SKIPTRANSPARENT);
            if c.is_invalid() || c.0 as isize == w || win::class(c.0 as isize) == "Chrome_RenderWidgetHostHWND" { break } // that one passes all on to its window
            w = c.0 as isize;
        }
        let mut hit = 0;
        SendMessageTimeoutW(h(w), WM_NCHITTEST, WPARAM(0), place(x, y), SMTO_ABORTIFHUNG, 200, Some(&mut hit));
        if hit as i32 == HTTRANSPARENT && w != top { return (GetParent(h(w)).map_or(top, |p| p.0 as isize), HTCLIENT as i32) }
        (w, if hit == 0 { HTCLIENT as i32 } else { hit as i32 })
    }
}
/// A browser hands the wheel on to whichever window of its own lies under the point, and drops it when that is another program's. It leaves the wheel alone over the
/// windows that the drivers of some touchpads put there, so this is one pixel of such a window for a moment.
struct Peg(HWND);
impl Peg {
    fn at(x: i32, y: i32) -> Option<Self> {
        unsafe {
            let class = windows::core::w!("Syn Visual Class");
            unsafe extern "system" fn plain(w: HWND, m: u32, a: WPARAM, b: LPARAM) -> LRESULT { unsafe { DefWindowProcW(w, m, a, b) } }
            let me = windows::Win32::System::LibraryLoader::GetModuleHandleW(None).unwrap_or_default();
            RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(plain), hInstance: me.into(), lpszClassName: class, ..Default::default() }); // it is there already the second time
            let w = CreateWindowExW(WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_LAYERED, class, windows::core::w!(""), WS_POPUP, x, y, 1, 1, None, None, Some(me.into()), None).ok()?;
            let _ = SetLayeredWindowAttributes(w, COLORREF(0), 1, LWA_ALPHA);
            let _ = ShowWindow(w, SW_SHOWNOACTIVATE);
            Some(Self(w))
        }
    }
}
impl Drop for Peg {
    fn drop(&mut self) {
        unsafe { let _ = DestroyWindow(self.0); }
    }
}

impl Device for Posted {
    fn cursor(&self) -> (i32, i32) { self.0.lock().at }
    fn set_cursor(&self, x: i32, y: i32) { self.moved(x, y) }
    fn down(&self, _: i32) -> bool { false } // nobody else is here
    /// Some programs hand what is dragged over to Windows, which drops it where the real mouse is: on something of theirs. Escape ends that at once.
    fn called_off(&self) -> bool {
        let Some(w) = self.0.lock().held else { return false };
        let mut was = false;
        for _ in 0..100 {
            let Some(c) = carrier(w) else { break };
            if !was { post(c, WM_KEYDOWN, 0x1B, LPARAM(1 | 1 << 16)); }
            was = true;
            std::thread::sleep(Duration::from_millis(3));
        }
        if was { let mut p = self.0.lock(); (p.held, p.buttons) = (None, 0); }
        was
    }
    fn send(&self, items: &[INPUT]) -> bool {
        let _all_at_once = Urgent::new();
        for i in items {
            unsafe {
                if i.r#type == INPUT_KEYBOARD {
                    let k = i.Anonymous.ki;
                    if k.dwFlags.0 & 4 != 0 {
                        // a letter, whatever the keyboard has
                        if k.dwFlags.0 & 2 == 0 {
                            post(self.focused(), WM_CHAR, k.wScan as usize, LPARAM(1));
                        }
                    } else {
                        self.key(k.wVk.0, k.dwFlags.0 & 2 != 0, k.dwFlags.0 & 1 != 0);
                    }
                } else if i.r#type == INPUT_MOUSE {
                    let m = i.Anonymous.mi;
                    let f = m.dwFlags.0;
                    if f & 1 != 0 && f & 0x8000 != 0 {
                        let (l, t, w, h) = self.desktop();
                        self.moved(((m.dx as f64 - 1.0) * w as f64 / 65536.0).round() as i32 + l, ((m.dy as f64 - 1.0) * h as f64 / 65536.0).round() as i32 + t);
                    }
                    for (bit, messages, nc, on, off) in [(1, (WM_LBUTTONDOWN, WM_LBUTTONUP, WM_LBUTTONDBLCLK), WM_NCLBUTTONDOWN, 2, 4), (2, (WM_RBUTTONDOWN, WM_RBUTTONUP, WM_RBUTTONDBLCLK), WM_NCRBUTTONDOWN, 8, 16), (16, (WM_MBUTTONDOWN, WM_MBUTTONUP, WM_MBUTTONDBLCLK), WM_NCMBUTTONDOWN, 32, 64)] {
                        if f & on != 0 { self.button(messages, nc, bit, false) }
                        if f & off != 0 { self.button(messages, nc, bit, true) }
                    }
                    if f & 0x0800 != 0 { self.wheel(m.mouseData as i32, false) }
                    if f & 0x1000 != 0 { self.wheel(m.mouseData as i32, true) }
                }
            }
        }
        true
    }
    fn desktop(&self) -> (i32, i32, i32, i32) { crate::hands::Real.desktop() }
}
