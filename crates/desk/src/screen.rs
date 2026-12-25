//! What the model sees: a screenshot of one screen plus the controls in the window in front there.
use crate::apart;
use crate::beside::Beside;
use crate::text::{self, one_line, quoted};
use crate::win::{self, h};
use dive_types::{Area, Check, Element, Fault, Picture, Result, WIDTH, failed, now, py};
use parking_lot::Mutex;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BSTR, Interface};

pub use dive_types::View;

/// More than fits on a screen full of table. What the model reads of it is decided in View::listing.
pub const MAX_ELEMENTS: usize = 900;
pub const ROLES: [(i32, &str); 18] = [(50000, "button"), (50002, "checkbox"), (50003, "combobox"), (50004, "edit"), (50005, "link"), (50007, "item"),
    (50011, "menuitem"), (50013, "radio"), (50015, "slider"), (50016, "number"), (50019, "tab"), (50024, "treeitem"), (50029, "cell"),
    (50030, "document"), (50031, "splitbutton"), (50020, "text"), (50034, "column"), (50035, "column")];

// --- what Dive itself shows ----------------------------------------------------

/// name: what Dive itself shows. It can be recorded and shared, so Dive has to look past it here.
static OWN: Mutex<Vec<(String, Area)>> = Mutex::new(Vec::new());
/// Where they were a moment ago, and when that was. The screen shows it a little longer, and a picture may have been taken just before.
static WAS: Mutex<Vec<(String, Area, Instant)>> = Mutex::new(Vec::new());
const LAGS: Duration = Duration::from_millis(100);

/// Says where something of Dive's is on the screen now. None: it is gone.
pub fn own(name: &str, area: Option<Area>) {
    let mut all = OWN.lock();
    if let Some(o) = all.iter().find(|o| o.0 == name && Some(o.1) != area) {
        let mut was = WAS.lock();
        was.retain(|w| w.2.elapsed() < LAGS);
        match was.iter_mut().find(|w| w.0 == name) {
            Some(w) => (w.1, w.2) = ((w.1.0.min(o.1.0), w.1.1.min(o.1.1), w.1.2.max(o.1.2), w.1.3.max(o.1.3)), Instant::now()),
            None => was.push((name.into(), o.1, Instant::now())),
        }
    }
    all.retain(|o| o.0 != name);
    if let Some(a) = area { all.push((name.into(), a)) }
}

/// Whether something of Dive's whose name starts with this covers the middle of a place.
pub fn ours(name: &str, (l, t, r, b): (f64, f64, f64, f64)) -> bool {
    let (x, y) = (((l + r) / 2.0) as i32, ((t + b) / 2.0) as i32);
    OWN.lock().iter().any(|(n, a)| n.starts_with(name) && a.0 <= x && x < a.2 && a.1 <= y && y < a.3)
}

/// Where Dive's own window is, asked anew at every look because they move it.
static WINDOW: std::sync::OnceLock<Box<dyn Fn() -> Option<Area> + Send + Sync>> = std::sync::OnceLock::new();
pub fn window(at: impl Fn() -> Option<Area> + Send + Sync + 'static) {
    let _ = WINDOW.set(Box::new(at));
}
/// Everything of Dive's that lies on this part of the screen, as far as it does. ink: with its drawings too, which may reach over the whole screen.
fn covered(mon: Area, ink: bool) -> Vec<Area> {
    let was: Vec<Area> = WAS.lock().iter().filter(|w| w.2.elapsed() < LAGS && (ink || !w.0.starts_with("ink"))).map(|w| w.1).collect();
    WINDOW.get().and_then(|at| at()).into_iter().chain(was).chain(OWN.lock().iter().filter(|o| ink || !o.0.starts_with("ink")).map(|o| o.1))
        .map(|a| (a.0.max(mon.0), a.1.max(mon.1), a.2.min(mon.2), a.3.min(mon.3))).filter(|a| a.0 < a.2 && a.1 < a.3).collect()
}
/// A place as large as the dot is filled from what is around it. For anything larger the windows below are asked what they show there.
const DOT: i32 = 96;
/// How long those may take. A program that hangs does not hold Dive up.
const ASKED: Duration = Duration::from_millis(160);
/// Takes Dive itself out of a picture of this part of the screen: what is below comes to sight.
fn without_us(p: &mut Picture, mon: Area) {
    let mut all = covered(mon, true);
    if all.is_empty() { return }
    all.sort_by_key(|a| -((a.2 - a.0) as i64 * (a.3 - a.1) as i64));
    let mut large: Vec<Area> = vec![];
    let mut small: Vec<Area> = vec![];
    for a in all {
        if large.iter().chain(&small).any(|b| b.0 <= a.0 && b.1 <= a.1 && b.2 >= a.2 && b.3 >= a.3) { continue }
        if a.2 - a.0 <= DOT && a.3 - a.1 <= DOT { small.push(a) } else { large.push(a) }
    }
    if !large.is_empty() {
        let (to, from) = std::sync::mpsc::channel();
        let parts = large.clone();
        std::thread::spawn(move || { let _ = to.send(apart::behind(&parts)); });
        let below = from.recv_timeout(ASKED).unwrap_or_default();
        for (i, a) in large.iter().enumerate() {
            match below.get(i) {
                Some(b) => for y in 0..b.h {
                    let to = (((a.1 - mon.1) as usize + y) * p.w + (a.0 - mon.0) as usize) * 3;
                    p.rgb[to..to + b.w * 3].copy_from_slice(&b.rgb[y * b.w * 3..(y + 1) * b.w * 3]);
                },
                None => { let size = (p.w, p.h); cover(&mut p.rgb, size, 3, mon, *a) }
            }
        }
    }
    for a in small { heal(p, (a.0 - mon.0, a.1 - mon.1, a.2 - mon.0, a.3 - mon.1)) }
}
/// Fills a part of a picture from its edges.
pub fn heal(p: &mut Picture, (l, t, r, b): Area) {
    let (w, h) = (p.w as i32, p.h as i32);
    if l <= 0 && r >= w && t <= 0 && b >= h { return p.rgb.fill(128) }
    let read = |p: &Picture, x: i32, y: i32| (0 <= x && x < w && 0 <= y && y < h).then(|| p.at(x as usize, y as usize));
    let sides: Vec<_> = (t..b).map(|y| (read(p, l - 1, y), read(p, r, y))).collect();
    let ends: Vec<_> = (l..r).map(|x| (read(p, x, t - 1), read(p, x, b))).collect();
    let between = |(a, z): (Option<[u8; 3]>, Option<[u8; 3]>), f: f64| match (a, z) {
        (Some(a), Some(z)) => Some([0, 1, 2].map(|i| a[i] as f64 * (1.0 - f) + z[i] as f64 * f)),
        (one, other) => one.or(other).map(|c| c.map(f64::from)),
    };
    for y in t.max(0)..b.min(h) {
        for x in l.max(0)..r.min(w) {
            let across = between(sides[(y - t) as usize], (x - l) as f64 / (r - l) as f64);
            let down = between(ends[(x - l) as usize], (y - t) as f64 / (b - t) as f64);
            let Some(c) = (match (across, down) { (Some(a), Some(d)) => Some([0, 1, 2].map(|i| (a[i] + d[i]) / 2.0)), (a, d) => a.or(d) }) else { continue };
            let to = (y as usize * p.w + x as usize) * 3;
            p.rgb[to..to + 3].copy_from_slice(&c.map(|v| v.round() as u8));
        }
    }
}
/// each: bytes for one pixel. mon: what the picture shows, b: what to cover, both in screen pixels.
pub fn cover(px: &mut [u8], (w, h): (usize, usize), each: usize, mon: Area, b: Area) {
    if b.0 >= mon.2 || b.2 <= mon.0 || b.1 >= mon.3 || b.3 <= mon.1 { return }
    let (kx, ky) = (w as f64 / (mon.2 - mon.0) as f64, h as f64 / (mon.3 - mon.1) as f64);
    // the last row and column count, as they do in Pillow
    let (l, t) = ((((b.0 - mon.0) as f64 * kx) as i64).max(0) as usize, (((b.1 - mon.1) as f64 * ky) as i64).max(0) as usize);
    let (r, b) = ((((b.2 - mon.0) as f64 * kx) as usize + 1).min(w), (((b.3 - mon.1) as f64 * ky) as usize + 1).min(h));
    for y in t..b {
        if l < r { px[(y * w + l) * each..(y * w + r) * each].fill(128) }
    }
}

// --- the screens -----------------------------------------------------------------

/// The main one comes first, the others from left to right.
pub fn ordered(mut all: Vec<Area>) -> Vec<Area> {
    all.sort_by_key(|r| ((r.0, r.1) != (0, 0), r.0, r.1));
    all
}
/// All screens as (left, top, right, bottom). The main one comes first, the others from left to right.
pub fn screens() -> Vec<Area> {
    unsafe extern "system" fn each(_: HMONITOR, _: HDC, r: *mut RECT, to: LPARAM) -> windows::core::BOOL {
        unsafe { (*(to.0 as *mut Vec<Area>)).push(win::area(*r)) };
        true.into()
    }
    let mut out: Vec<Area> = vec![];
    unsafe { let _ = EnumDisplayMonitors(None, None, Some(each), LPARAM(&mut out as *mut _ as isize)); }
    if out.is_empty() { out.push((0, 0, 1920, 1080)) } // nobody is signed in at a screen
    ordered(out)
}
/// The screen this place is on.
pub fn at(x: i32, y: i32) -> Area {
    let all = screens();
    all.iter().copied().find(|s| s.0 <= x && x < s.2 && s.1 <= y && y < s.3).unwrap_or(all[0])
}
/// Whether another program covers the whole screen it is on, such as a game, a film or a presentation.
pub fn filled() -> bool {
    unsafe {
        let window = GetForegroundWindow();
        if window.is_invalid() {
            return false;
        }
        let mut name = [0u16; 32];
        let n = GetClassNameW(window, &mut name).max(0) as usize;
        if ["Progman", "WorkerW", "XamlExplorerHostIslandWindow"].contains(&String::from_utf16_lossy(&name[..n]).as_str()) {
            return false;
        }
        let (mut at, Some(full)) = (RECT::default(), monitor(window.0 as isize)) else { return false };
        GetWindowRect(window, &mut at).is_ok() && at.left <= full.0 && at.top <= full.1 && at.right >= full.2 && at.bottom >= full.3 && !IsZoomed(window).as_bool()
    }
}
fn info(m: HMONITOR) -> Option<MONITORINFO> {
    let mut i = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    unsafe { GetMonitorInfoW(m, &mut i) }.as_bool().then_some(i)
}
/// The whole screen a window is on.
fn monitor(hwnd: isize) -> Option<Area> {
    info(unsafe { MonitorFromWindow(h(hwnd), MONITOR_DEFAULTTONEAREST) }).map(|i| win::area(i.rcMonitor))
}
/// The part of a screen that windows may take, without the taskbar.
pub fn work_area(screen: Area) -> Area {
    let r = RECT { left: screen.0, top: screen.1, right: screen.2, bottom: screen.3 };
    info(unsafe { MonitorFromRect(&r, MONITOR_DEFAULTTONEAREST) }).map_or(screen, |i| win::area(i.rcWork))
}
/// The number of the screen a window is on, counting from 1.
pub fn screen_of(hwnd: isize) -> usize {
    monitor(hwnd).and_then(|m| screens().iter().position(|r| *r == m)).map_or(1, |i| i + 1)
}
/// Empty with one screen. Without sizes: a model that reads "2560x1440" here takes places in its smaller picture for places on that.
pub fn describe_screens() -> String {
    describe(&screens())
}
pub fn describe(all: &[Area]) -> String {
    if all.len() < 2 { return String::new() }
    let side = |i: usize, r: &Area| match i {
        0 => "main",
        _ if r.2 <= 0 => "left of main",
        _ if r.0 >= all[0].2 => "right of main",
        _ if r.3 <= 0 => "above main",
        _ => "below main",
    };
    let rows: Vec<_> = all.iter().enumerate().map(|(i, r)| format!("{} ({})", i + 1, side(i, r))).collect();
    format!("Screens: {}", rows.join(", "))
}

// --- windows -------------------------------------------------------------------------

pub fn front() -> isize {
    if apart::here() { return apart::front() }
    unsafe { GetForegroundWindow() }.0 as isize
}
/// The outside of a window, or None when it is gone.
pub fn frame(hwnd: isize) -> Option<Area> {
    let mut r = RECT::default();
    unsafe { IsWindow(Some(h(hwnd))).as_bool() && GetWindowRect(h(hwnd), &mut r).is_ok() }.then(|| win::area(r))
}
/// The inside of a window, in screen pixels.
pub fn inside(hwnd: isize) -> Option<Area> {
    let (mut r, mut p) = (RECT::default(), POINT::default());
    unsafe { GetClientRect(h(hwnd), &mut r).ok()?; ClientToScreen(h(hwnd), &mut p).ok().ok()?; }
    Some((p.x, p.y, p.x + r.right, p.y + r.bottom))
}
/// Pixels for each point, for the screen a window is on.
pub fn screen_scale(hwnd: isize) -> f64 {
    match unsafe { windows::Win32::UI::HiDpi::GetDpiForWindow(h(hwnd)) } { 0 => 1.0, n => n as f64 / 96.0 }
}

// --- controls -------------------------------------------------------------------------

/// One thread that talks to UI Automation. An app that hangs holds up this thread and nobody else. It sleeps while there is nothing to ask.
type Job = Box<dyn FnOnce(&Uia) + Send>;
struct Worker {
    jobs: Sender<Job>,
    waiting: Arc<AtomicUsize>,
}
impl Worker {
    fn new(name: &str) -> Self {
        let (jobs, todo) = channel::<Job>();
        let waiting = Arc::new(AtomicUsize::new(0));
        let left = waiting.clone();
        let _ = std::thread::Builder::new().name(name.into()).spawn(move || {
            unsafe { let _ = CoInitializeEx(None, COINIT_MULTITHREADED); }
            let mut uia = Uia::new().ok();
            for job in todo {
                if uia.is_none() { uia = Uia::new().ok() } // still nothing: the job is dropped, so whoever asked hears at once that there is no answer
                // a fault in one answer must not end the thread for all later ones
                if let Some(u) = &uia { let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| job(u))); }
                left.fetch_sub(1, Ordering::SeqCst);
            }
        });
        Self { jobs, waiting }
    }
    fn ask<T: Send + 'static>(&self, f: impl FnOnce(&Uia) -> T + Send + 'static) -> Receiver<T> {
        let (tx, rx) = channel();
        self.waiting.fetch_add(1, Ordering::SeqCst);
        let _ = self.jobs.send(Box::new(move |u| { let _ = tx.send(f(u)); }));
        rx
    }
    /// Something waits in line already, behind an app that does not answer.
    fn busy(&self) -> bool {
        self.waiting.load(Ordering::SeqCst) > 1
    }
}

struct Uia {
    auto: IUIAutomation2,
    /// The whole answer about a window in one request: only what is in view, picked out by the app itself, with every property that is needed.
    /// The filter makes Windows hand over the finished tree at once. Searching for the same controls takes three to five times as long.
    tree: IUIAutomationCacheRequest,
    chosen: IUIAutomationCacheRequest,
}
pub(crate) fn condition(auto: &IUIAutomation2, kinds: impl Iterator<Item = i32>) -> windows::core::Result<IUIAutomationCondition> {
    let all = kinds.map(|k| unsafe { auto.CreatePropertyCondition(UIA_ControlTypePropertyId, &VARIANT::from(k)) }.map(Some)).collect::<windows::core::Result<Vec<_>>>()?;
    unsafe { auto.CreateAndCondition(&auto.CreateOrConditionFromNativeArray(&all)?, &auto.ControlViewCondition()?) }
}
/// One after the other, up to the first thing asked of it: Windows fails nine times out of ten when two threads of a new process start this at once.
pub(crate) fn create() -> windows::core::Result<IUIAutomation2> {
    static ONE: parking_lot::Mutex<()> = parking_lot::Mutex::new(());
    let _one = ONE.lock();
    unsafe {
        let auto: IUIAutomation2 = CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER)?;
        auto.CreatePropertyCondition(UIA_IsOffscreenPropertyId, &VARIANT::from(false))?;
        Ok(auto)
    }
}
/// Everything the request brought along, in the order of the window, with how deep it lies. Stops when the visitor says so.
pub(crate) fn walk(root: IUIAutomationElement, visit: &mut dyn FnMut(&IUIAutomationElement, usize) -> bool) {
    let mut open: Vec<(IUIAutomationElementArray, i32, i32)> = vec![];
    let mut next = Some(root);
    while let Some(e) = next.take() {
        if !visit(&e, open.len()) { return }
        if let Ok(kids) = unsafe { e.GetCachedChildren() } {
            let n = unsafe { kids.Length() }.unwrap_or(0);
            open.push((kids, 0, n));
        }
        while let Some((kids, i, n)) = open.last_mut() {
            if i < n {
                let e = unsafe { kids.GetElement(*i) };
                *i += 1;
                if let Ok(e) = e { next = Some(e); break }
            } else {
                open.pop();
            }
        }
    }
}
pub(crate) fn cached_text(e: &IUIAutomationElement, p: UIA_PROPERTY_ID) -> String {
    unsafe { e.GetCachedPropertyValue(p) }.ok().and_then(|v| BSTR::try_from(&v).ok()).map(|b| String::from_utf16_lossy(&b)).unwrap_or_default()
}
pub(crate) fn cached_int(e: &IUIAutomationElement, p: UIA_PROPERTY_ID) -> i32 {
    unsafe { e.GetCachedPropertyValue(p) }.ok().and_then(|v| i32::try_from(&v).ok()).unwrap_or(-1)
}
pub(crate) fn cached_yes(e: &IUIAutomationElement, p: UIA_PROPERTY_ID) -> bool {
    unsafe { e.GetCachedPropertyValue(p) }.ok().and_then(|v| bool::try_from(&v).ok()).unwrap_or(false)
}
pub(crate) fn name(b: windows::core::Result<BSTR>) -> String {
    b.map(|b| String::from_utf16_lossy(&b)).unwrap_or_default()
}

impl Uia {
    fn new() -> windows::core::Result<Self> {
        unsafe {
            let auto = create()?;
            auto.SetConnectionTimeout(700)?;
            auto.SetTransactionTimeout(1500)?; // a large table on a busy PC takes that long
            let tree = auto.CreateCacheRequest()?;
            for p in [UIA_NamePropertyId, UIA_ControlTypePropertyId, UIA_BoundingRectanglePropertyId, UIA_IsOffscreenPropertyId, UIA_ValueValuePropertyId, UIA_ToggleToggleStatePropertyId,
                UIA_SelectionItemIsSelectedPropertyId, UIA_HasKeyboardFocusPropertyId, UIA_IsPasswordPropertyId, UIA_IsEnabledPropertyId, UIA_IsDialogPropertyId, UIA_WindowIsModalPropertyId, UIA_IsControlElementPropertyId] {
                tree.AddProperty(p)?;
            }
            let seen = auto.CreatePropertyCondition(UIA_IsOffscreenPropertyId, &VARIANT::from(false))?;
            tree.SetTreeFilter(&seen)?; // which kinds are of use is decided in once(): twenty conditions for each part double the time
            tree.SetTreeScope(TreeScope_Subtree)?;
            tree.SetAutomationElementMode(AutomationElementMode_None)?; // nobody asks these again, so there is no need for a link to each
            let chosen = auto.CreateCacheRequest()?;
            chosen.AddProperty(UIA_IsPasswordPropertyId)?;
            chosen.AddPattern(UIA_TextPatternId)?;
            Ok(Self { auto, tree, chosen })
        }
    }

    /// What a picture would show about a control: its text, on or off, chosen, focused.
    fn state(e: &IUIAutomationElement, role: &str) -> String {
        let mut out: Vec<String> = vec![];
        if matches!(role, "edit" | "combobox" | "slider" | "number") && !unsafe { e.CachedIsPassword() }.is_ok_and(|b| b.as_bool()) {
            let value = one_line(&cached_text(e, UIA_ValueValuePropertyId));
            let more = value.chars().count().saturating_sub(80); // or its start is taken for a text that was cut off
            out.push(format!("value={}{}", quoted(py::head(&value, 80)), if more > 0 { format!(" and {more} more characters") } else { String::new() }));
        }
        if role == "checkbox" {
            match cached_int(e, UIA_ToggleToggleStatePropertyId) { 0 => out.push("off".into()), 1 => out.push("on".into()), _ => {} }
        }
        if role == "button" && cached_int(e, UIA_ToggleToggleStatePropertyId) == 1 { out.push("on".into()) } // pressed in, such as Bold or Mute
        if matches!(role, "radio" | "tab" | "item" | "treeitem") && cached_yes(e, UIA_SelectionItemIsSelectedPropertyId) { out.push("selected".into()) }
        if role != "document" && unsafe { e.CachedHasKeyboardFocus() }.is_ok_and(|b| b.as_bool()) { out.push("focused".into()) }
        if role != "text" && !unsafe { e.CachedIsEnabled() }.is_ok_and(|b| b.as_bool()) { out.push("disabled".into()) }
        out.join(" ")
    }

    /// A browser only starts to describe its page when it is asked for the first time, and until then shows its own buttons alone.
    /// behind: other windows lie over this one.
    /// most: characters of a text.
    fn controls(&self, hwnd: isize, on: Area, behind: bool, most: usize) -> Vec<Element> {
        // windows of this kind that seem to have no page, how often that was so, and until when nobody waits for one: on a busy PC a page only comes late
        static BARE: Mutex<Vec<(isize, i32, f64)>> = Mutex::new(Vec::new());
        let page = |found: &[Element]| found.iter().any(|e| e.role == "document");
        let mut found = self.once(hwnd, on, behind, most);
        if !page(&found) && win::class(hwnd).starts_with("Chrome_WidgetWin") && !BARE.lock().iter().any(|b| b.0 == hwnd && now() < b.2) {
            let begun = Instant::now();
            while begun.elapsed().as_secs_f64() < 1.3 {
                std::thread::sleep(Duration::from_millis(70));
                found = self.once(hwnd, on, behind, most);
                if page(&found) { return found }
            }
            let mut bare = BARE.lock();
            let often = bare.iter().position(|b| b.0 == hwnd).map_or(0, |i| bare.remove(i).1 + 1);
            bare.push((hwnd, often, if often == 0 { 0.0 } else { now() + 4f64.powi(often.min(8)) }));
            if bare.len() > 100 { bare.remove(0); }
        }
        found
    }
    fn once(&self, hwnd: isize, on: Area, behind: bool, most: usize) -> Vec<Element> {
        let Ok(root) = (unsafe { self.auto.ElementFromHandleBuildCache(h(hwnd), &self.tree) }) else { return vec![] }; // no readable controls: the screenshot still works
        let mut out = Vec::with_capacity(200);
        // where a dialog begins in the list, how deep it lies, and whether it keeps them from everything behind it
        let mut dialog: Option<(usize, usize, bool)> = None;
        let mut over: Option<(std::ops::Range<usize>, bool)> = None;
        walk(root, &mut |e, deep| {
            if let Some((from, _, modal)) = dialog.filter(|d| deep <= d.1) { (dialog, over) = (None, Some((from..out.len(), modal))) }
            if unsafe { e.CachedIsOffscreen() }.is_ok_and(|b| b.as_bool()) || !unsafe { e.CachedIsControlElement() }.is_ok_and(|b| b.as_bool()) { return true }
            let Ok(r) = (unsafe { e.CachedBoundingRectangle() }) else { return true };
            let (cx, cy) = ((r.left + r.right) as f64 / 2.0, (r.top + r.bottom) as f64 / 2.0);
            if r.right - r.left < 3 || r.bottom - r.top < 3 || !(on.0 as f64 <= cx && cx < on.2 as f64 && on.1 as f64 <= cy && cy < on.3 as f64) { return true }
            let kind = unsafe { e.CachedControlType() }.map(|k| k.0).unwrap_or(0);
            let role = if deep > 0 && cached_yes(e, UIA_IsDialogPropertyId) { // the last one lies on top
                dialog = Some((out.len(), deep, cached_yes(e, UIA_WindowIsModalPropertyId)));
                "dialog"
            } else if let Some((_, role)) = ROLES.iter().find(|r| r.0 == kind) { role } else { return true };
            let full = one_line(&name(unsafe { e.CachedName() }));
            let name = py::head(&full, if matches!(role, "text" | "item" | "treeitem" | "cell" | "column") { most } else if most > 240 { 400 } else { 80 });
            if !name.is_empty() || matches!(role, "edit" | "number" | "dialog") { out.push(Element::new(role, name, win::area(r), &Self::state(e, role))) }
            out.len() < MAX_ELEMENTS
        });
        if let Some((from, _, modal)) = dialog { over = Some((from..out.len(), modal)) }
        if let Some((part, modal)) = over.filter(|(part, _)| part.len() > 1) { // what lies on top comes first
            if modal || !behind && self.covered(&out, &part) { out = out.drain(part).collect() } else { out[..part.end].rotate_right(part.len()) }
        }
        out
    }

    /// Whether what lies behind a dialog cannot be reached. A browser does not say so: a box to confirm something and the window for a new mail look the same to Windows.
    /// So it asks what is under the mouse at three controls of the page.
    fn covered(&self, all: &[Element], part: &std::ops::Range<usize>) -> bool {
        let top = &all[part.start];
        let inside = |e: &Element, b: &Element| { let (x, y) = e.center(); b.l as f64 <= x && x <= b.r as f64 && b.t as f64 <= y && y <= b.b as f64 };
        let page = all.iter().find(|e| e.role == "document" && inside(top, e));
        let behind: Vec<&Element> = all.iter().enumerate().filter(|(i, e)| !part.contains(i) && matches!(e.role.as_str(), "button" | "link" | "checkbox" | "edit" | "combobox" | "tab") && !e.name.is_empty() && !inside(e, top) && page.is_none_or(|p| inside(e, p))).map(|x| x.1).collect();
        if behind.is_empty() { return false }
        [0, behind.len() / 2, behind.len() - 1].iter().all(|i| {
            let (e, (x, y)) = (behind[*i], behind[*i].center());
            let there = unsafe { self.auto.ElementFromPoint(POINT { x: x as i32, y: y as i32 }).and_then(|e| e.CurrentName()) };
            there.is_ok() && { let there = one_line(&name(there)); there.is_empty() || !e.name.contains(&there) && !there.contains(&e.name) }
        })
    }

    /// The words they selected. Most controls have none.
    fn selected(&self) -> windows::core::Result<String> {
        unsafe {
            let part = self.auto.GetFocusedElementBuildCache(&self.chosen)?;
            if part.CachedIsPassword()?.as_bool() { return Ok(String::new()) }
            let all = part.GetCachedPattern(UIA_TextPatternId)?.cast::<IUIAutomationTextPattern>()?.GetSelection()?;
            let texts = (0..all.Length()?.min(3)).map(|i| all.GetElement(i)?.GetText(400)).collect::<windows::core::Result<Vec<_>>>()?;
            Ok(texts.iter().map(|b| String::from_utf16_lossy(b)).collect::<Vec<_>>().join(" "))
        }
    }

    /// What is at a point, or with the keyboard. of: the windows to look in, front first, where others lie over them.
    fn part(&self, at: Option<(i32, i32)>, of: &[isize]) -> windows::core::Result<IUIAutomationElement> {
        unsafe {
            if of.is_empty() { return match at { Some((x, y)) => self.auto.ElementFromPoint(POINT { x, y }), None => self.auto.GetFocusedElement() } }
            let all = self.tree.Clone()?;
            all.SetAutomationElementMode(AutomationElementMode_Full)?;
            let on = |r: RECT, x: i32, y: i32| r.left <= x && x < r.right && r.top <= y && y < r.bottom;
            for &w in of {
                if at.is_some_and(|(x, y)| !frame(w).is_some_and(|f| on(RECT { left: f.0, top: f.1, right: f.2, bottom: f.3 }, x, y))) { continue }
                let (mut best, mut size) = (None, i64::MAX);
                walk(self.auto.ElementFromHandleBuildCache(h(w), &all)?, &mut |e, _| {
                    let Ok(r) = e.CachedBoundingRectangle() else { return true };
                    let fits = match at { Some((x, y)) => on(r, x, y), None => e.CachedHasKeyboardFocus().is_ok_and(|b| b.as_bool()) };
                    let area = (r.right - r.left) as i64 * (r.bottom - r.top) as i64;
                    if fits && area <= size { (best, size) = (Some(e.clone()), area) } // the innermost, and of two that lie on each other the later one
                    true
                });
                if let Some(e) = best { return Ok(e) }
            }
            Err(E_FAIL.into())
        }
    }
    /// Presses a control by asking its app for it.
    fn press(&self, x: i32, y: i32, of: &[isize]) -> windows::core::Result<()> {
        unsafe {
            let (mut e, up) = (self.part(Some((x, y)), of)?, self.auto.ControlViewWalker()?);
            for _ in 0..4 { // the point may be on the words of a button
                if let Ok(p) = e.GetCurrentPattern(UIA_InvokePatternId).and_then(|p| p.cast::<IUIAutomationInvokePattern>()) { return p.Invoke() }
                if let Ok(p) = e.GetCurrentPattern(UIA_TogglePatternId).and_then(|p| p.cast::<IUIAutomationTogglePattern>()) { return p.Toggle() }
                if let Ok(p) = e.GetCurrentPattern(UIA_SelectionItemPatternId).and_then(|p| p.cast::<IUIAutomationSelectionItemPattern>()) { return p.Select() }
                if let Ok(p) = e.GetCurrentPattern(UIA_ExpandCollapsePatternId).and_then(|p| p.cast::<IUIAutomationExpandCollapsePattern>()) { return p.Expand() }
                if e.CurrentIsKeyboardFocusable()?.as_bool() { return e.SetFocus() }
                e = up.GetParentElement(&e)?;
            }
            Err(E_FAIL.into())
        }
    }
    /// Adds words to the field that has the keyboard.
    fn fill(&self, words: &str, of: &[isize]) -> windows::core::Result<()> {
        unsafe {
            let p = self.part(None, of)?.GetCurrentPattern(UIA_ValuePatternId)?.cast::<IUIAutomationValuePattern>()?;
            p.SetValue(&BSTR::from(format!("{}{words}", name(p.CurrentValue()))))
        }
    }

    fn text_in(&self, at: Option<(i32, i32)>, of: &[isize]) -> windows::core::Result<String> {
        unsafe {
            let e = self.part(at, of)?;
            if e.CurrentIsPassword()?.as_bool() { return Err(windows::Win32::Foundation::E_ACCESSDENIED.into()) }
            Ok(String::from_utf16_lossy(&e.GetCurrentPattern(UIA_ValuePatternId)?.cast::<IUIAutomationValuePattern>()?.CurrentValue()?))
        }
    }

    fn takes_text(&self, x: i32, y: i32, of: &[isize]) -> windows::core::Result<bool> {
        unsafe {
            let e = self.part(Some((x, y)), of)?;
            Ok(e.CurrentControlType()? == UIA_EditControlTypeId || e.GetCurrentPattern(UIA_TextPatternId).is_ok_and(|p| p.cast::<IUIAutomationTextPattern>().is_ok()))
        }
    }

    /// All the text in the field or document with the cursor. An editor often only gives it as a range and not as a value.
    fn written(&self, of: &[isize]) -> windows::core::Result<String> {
        self.text_in(None, of).or_else(|_| unsafe {
            let e = self.part(None, of)?;
            if e.CurrentIsPassword()?.as_bool() { return Err(windows::Win32::Foundation::E_ACCESSDENIED.into()) }
            Ok(String::from_utf16_lossy(&e.GetCurrentPattern(UIA_TextPatternId)?.cast::<IUIAutomationTextPattern>()?.DocumentRange()?.GetText(100_000)?))
        })
    }

    /// Whether the cursor is in the field at this place. An error where no field can be read.
    fn cursor_at(&self, x: i32, y: i32, of: &[isize]) -> windows::core::Result<bool> {
        unsafe {
            let field = self.part(Some((x, y)), of)?;
            let kind = field.CurrentControlType()?;
            if kind != UIA_EditControlTypeId && kind != UIA_SpinnerControlTypeId { return Err(windows::Win32::Foundation::E_FAIL.into()) }
            if field.CurrentHasKeyboardFocus().is_ok_and(|b| b.as_bool()) { return Ok(true) }
            let Ok(focus) = self.part(None, of) else { return Ok(false) };
            let up = self.auto.ControlViewWalker()?;
            for (from, to) in [(&field, &focus), (&focus, &field)] {
                let mut e = from.clone();
                for _ in 0..4 {
                    if self.auto.CompareElements(&e, to)?.as_bool() { return Ok(true) }
                    let Ok(p) = up.GetParentElement(&e) else { break };
                    if p.CurrentControlType().is_ok_and(|k| k == UIA_DocumentControlTypeId || k == UIA_WindowControlTypeId || k == UIA_PaneControlTypeId) { break }
                    e = p;
                }
            }
            Ok(false)
        }
    }

    fn put_value(&self, x: i32, y: i32, value: &str, of: &[isize]) -> Result<String> {
        const NO: &str = "this control does not take a value directly";
        let no = |_| Fault::Failed(NO.into());
        unsafe {
            let up = self.auto.ControlViewWalker().map_err(no)?;
            let mut e = self.part(Some((x, y)), of).map_err(no)?;
            if dive_types::re!(r"\A\d{4}-\d\d-\d\d\z").is_match(value).unwrap_or(false) { // the date a field holds, whichever of its parts the point is on
                for _ in 0..4 {
                    if let Ok(p) = e.GetCurrentPattern(UIA_ValuePatternId).and_then(|p| p.cast::<IUIAutomationValuePattern>())
                        && e.CurrentControlType().is_ok_and(|k| k != UIA_SpinnerControlTypeId && k != UIA_DocumentControlTypeId)
                        && p.CurrentIsReadOnly().is_ok_and(|b| !b.as_bool()) && p.SetValue(&BSTR::from(value)).is_ok()
                    {
                        std::thread::sleep(Duration::from_millis(60));
                        let now = name(p.CurrentValue());
                        if value.split('-').all(|part| now.contains(part.trim_start_matches('0'))) { return Ok(now) }
                    }
                    match up.GetParentElement(&e) { Ok(p) => e = p, Err(_) => break }
                }
                return failed("this date field takes its parts one by one");
            }
            for _ in 0..4 { // the point may be on a part of it, such as the knob
                if e.CurrentControlType().is_ok_and(|k| k == UIA_ComboBoxControlTypeId) { return self.choose(&e, value) }
                if let Ok(p) = e.GetCurrentPattern(UIA_RangeValuePatternId).and_then(|p| p.cast::<IUIAutomationRangeValuePattern>()) {
                    let (low, high) = (p.CurrentMinimum().map_err(no)?, p.CurrentMaximum().map_err(no)?);
                    if p.CurrentIsReadOnly().map_err(no)?.as_bool() { return failed("this control is read only") }
                    let want = wanted(value, low, high)?;
                    p.SetValue(want).map_err(no)?;
                    std::thread::sleep(Duration::from_millis(60));
                    let now = p.CurrentValue().map_err(no)?;
                    return taken(want, now, low, high, p.CurrentSmallChange().map_err(no)?);
                }
                match up.GetParentElement(&e) { Ok(p) => e = p, Err(_) => break }
            }
        }
        failed(format!("{NO}. Drag it, or click it and use the arrow keys"))
    }
}
impl Uia {
    /// Picks from a dropdown without opening it. An error names what there is to pick.
    fn choose(&self, list: &IUIAutomationElement, value: &str) -> Result<String> {
        const NO: &str = "this dropdown does not tell what is in it. Click it, type the first words of the choice, then look";
        let no = |_| Fault::Failed(NO.into());
        unsafe {
            let items = self.auto.CreatePropertyCondition(UIA_ControlTypePropertyId, &VARIANT::from(UIA_ListItemControlTypeId.0)).map_err(no)?;
            let read = |from: &IUIAutomationElement| -> Vec<(String, IUIAutomationElement)> {
                let Ok(all) = from.FindAll(TreeScope_Descendants, &items) else { return vec![] };
                (0..all.Length().unwrap_or(0).min(400)).filter_map(|i| all.GetElement(i).ok()).map(|e| (one_line(&name(e.CurrentName())), e)).filter(|e| !e.0.is_empty()).collect()
            };
            let mut found = read(list);
            // some browsers tell what is in it only while it is open, and Edge does not open it in a window that others cover
            let shut = list.GetCurrentPattern(UIA_ExpandCollapsePatternId).and_then(|p| p.cast::<IUIAutomationExpandCollapsePattern>()).ok().filter(|p| found.is_empty() && p.Expand().is_ok());
            let begun = Instant::now();
            while shut.is_some() && begun.elapsed() < Duration::from_millis(500) { // it has their keyboard for 0.8 seconds at most
                std::thread::sleep(Duration::from_millis(40));
                found = read(list);
                if !found.is_empty() { break }
            }
            struct Shut(Option<IUIAutomationExpandCollapsePattern>);
            impl Drop for Shut {
                fn drop(&mut self) { // to shut one that is not open would only bring its window to the front
                    if let Some(p) = &self.0 && unsafe { p.CurrentExpandCollapseState() }.is_ok_and(|s| s != ExpandCollapseState_Collapsed) { unsafe { let _ = p.Collapse(); } }
                }
            }
            let shut = Shut(shut);
            let names: Vec<&str> = found.iter().map(|f| f.0.as_str()).collect();
            if names.is_empty() { return failed(NO) }
            let Some(i) = choice(value, &names) else {
                return failed(format!("{} is not in this dropdown. Its choices: {}", quoted(value), names.iter().take(40).map(|n| quoted(n)).collect::<Vec<_>>().join(", ")));
            };
            if shut.0.is_some() && let Ok(p) = found[i].1.GetCurrentPattern(UIA_InvokePatternId).and_then(|p| p.cast::<IUIAutomationInvokePattern>()) { // it counts once the list is shut again
                p.Invoke().map_err(no)?;
                std::thread::sleep(Duration::from_millis(80));
                return Ok(found[i].0.clone());
            }
            found[i].1.GetCurrentPattern(UIA_SelectionItemPatternId).and_then(|p| p.cast::<IUIAutomationSelectionItemPattern>()).and_then(|p| p.Select()).map_err(no)?;
            Ok(found[i].0.clone())
        }
    }
}
/// Which of these they mean: the same words, or the only one that begins with them or has them.
pub fn choice(value: &str, names: &[&str]) -> Option<usize> {
    let bare = |s: &str| s.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ");
    let (want, all) = (bare(value), names.iter().map(|n| bare(n)).collect::<Vec<_>>());
    if want.is_empty() { return names.iter().position(|n| n.trim() == value.trim()) }
    let only = |fits: &dyn Fn(&String) -> bool| { let mut hits = all.iter().enumerate().filter(|(_, n)| fits(n)); match (hits.next(), hits.next()) { (Some(h), None) => Some(h.0), _ => None } };
    all.iter().position(|n| *n == want).or_else(|| only(&|n| n.starts_with(&want))).or_else(|| only(&|n| format!(" {n} ").contains(&format!(" {want} "))))
}
/// The number they mean by "40" or "50%", if this control goes that far.
pub fn wanted(value: &str, low: f64, high: f64) -> Result<f64> {
    let number = |s: &str| text::float(s).ok_or_else(|| Fault::Failed("this control does not take a value directly".into()));
    let want = match value.strip_suffix('%') { Some(v) => low + (high - low) * number(v)? / 100.0, None => number(value)? };
    if low <= want && want <= high { Ok(want) } else { failed(format!("it goes from {} to {}", text::g(low), text::g(high))) }
}
/// Whether the control really went there.
pub fn taken(want: f64, now: f64, low: f64, high: f64, step: f64) -> Result<String> {
    if (now - want).abs() > ((high - low) / 50.0).max(step) {
        return failed(format!("it ignored the value and is at {}, from {} to {}. Drag it, or click it and use the arrow keys", text::g(now), text::g(low), text::g(high)));
    }
    Ok(text::g(now))
}

/// Two threads, so that the controls and the selected words of a window come side by side.
pub struct Eyes {
    controls: Worker,
    points: Worker,
    /// windows, and how often in a row they did not answer. 0: read before
    met: Mutex<Vec<(isize, u32)>>,
    /// the last look: window, its controls, a coarse copy of the picture, and how often in a row only the picture had changed
    last: Mutex<(isize, u64, Vec<u8>, u32)>,
    /// the window these eyes belong to. None: they see what is on the screen
    beside: Option<Arc<Beside>>,
    /// texts come whole
    whole: std::sync::atomic::AtomicBool,
}
impl Default for Eyes {
    fn default() -> Self { Self::new() }
}
impl Eyes {
    pub fn new() -> Self {
        Self { controls: Worker::new("controls"), points: Worker::new("points"), met: Mutex::new(vec![]), last: Mutex::default(), beside: None, whole: false.into() }
    }
    /// The eyes of a pair that works in one window (see beside.rs).
    pub(crate) fn beside(b: Arc<Beside>) -> Self { Self { beside: Some(b), ..Self::new() } }
    /// The window these eyes belong to, while others lie over it.
    fn behind(&self) -> Option<&Beside> { self.beside.as_deref().filter(|b| b.behind()) }
    /// The window that is in front for these eyes.
    fn front(&self) -> isize { self.beside.as_ref().map_or_else(front, |b| b.front()) }
    /// Where to look for a control, and how long: a covered window has to be searched for it.
    fn places(&self, wait: u64) -> (Vec<isize>, Duration) {
        self.behind().map_or((vec![], Duration::from_millis(wait)), |b| (b.layers(), Duration::from_millis(wait.max(1200))))
    }
    /// The controls of a window as far as they are in this area. None when it took longer than that many seconds.
    pub fn read(&self, hwnd: isize, on: Area, wait: f64) -> Option<Vec<Element>> {
        self.controls.ask(move |u| u.controls(hwnd, on, false, 240)).recv_timeout(Duration::from_secs_f64(wait)).ok()
    }
    /// Live name of whatever is under a point now, menus and popups included. None if unreadable.
    pub fn name_at(&self, x: i32, y: i32) -> Option<String> {
        let (of, wait) = self.places(250);
        self.points.ask(move |u| unsafe { u.part(Some((x, y)), &of)?.CurrentName() }.map(|b| String::from_utf16_lossy(&b))).recv_timeout(wait).ok()?.ok()
    }
    /// Puts a slider or number at a value without the mouse. Returns what it is now. An error if it cannot.
    pub fn set_value(&self, x: i32, y: i32, value: &str) -> Result<String> {
        if let Some(b) = &self.beside { b.steps()? }
        let ((of, _), value) = (self.places(0), value.to_string());
        let mut answer = self.ask_app(move |u| u.put_value(x, y, &value, &of));
        // a browser answers two seconds after it moved the slider of a page
        answer(4.0).unwrap_or_else(|| failed("this control did not answer"))
    }
    pub fn text_in(&self, at: Option<(i32, i32)>) -> Option<String> {
        let (of, wait) = self.places(400);
        self.points.ask(move |u| u.text_in(at, &of)).recv_timeout(wait).ok()?.ok()
    }
    pub fn takes_text(&self, x: i32, y: i32) -> bool {
        let (of, wait) = self.places(400);
        self.points.ask(move |u| u.takes_text(x, y, &of)).recv_timeout(wait).is_ok_and(|r| r.unwrap_or(false))
    }
    pub fn written(&self) -> Option<String> {
        let (of, wait) = self.places(600);
        self.points.ask(move |u| u.written(&of)).recv_timeout(wait).ok()?.ok()
    }
    pub fn cursor_at(&self, x: i32, y: i32) -> Option<bool> {
        let (of, wait) = self.places(400);
        self.points.ask(move |u| u.cursor_at(x, y, &of)).recv_timeout(wait).ok()?.ok()
    }
    /// Has an app do something to a control. Hands out what waits for the answer that many seconds.
    fn ask_app<T: Send + 'static>(&self, f: impl FnOnce(&Uia) -> T + Send + 'static) -> impl FnMut(f64) -> Option<T> {
        let mut first = None;
        let ask = || { let r = self.points.ask(f); first = r.recv_timeout(Duration::from_millis(800)).ok(); r };
        let answer = match &self.beside { Some(b) if b.on() => b.borrow(ask), _ => ask() };
        move |wait| first.take().or_else(|| answer.recv_timeout(Duration::from_secs_f64(wait)).ok())
    }
    /// Presses a control without the mouse.
    pub(crate) fn press(&self, x: i32, y: i32) -> Result {
        let of = self.beside.as_ref().map(|b| b.layers()).unwrap_or_default();
        self.ask_app(move |u| u.press(x, y, &of))(3.0).and_then(|r| r.ok()).ok_or_else(|| Fault::Failed("this part of the app takes clicks only from the real mouse, which they are using now. Try the keyboard, or say what is left to do".into()))
    }
    /// Adds words to the field that has the keyboard, without the keyboard.
    pub(crate) fn fill(&self, words: &str) -> Result {
        let (of, words) = (self.beside.as_ref().map(|b| b.layers()).unwrap_or_default(), words.to_string());
        self.ask_app(move |u| u.fill(&words, &of))(3.0).and_then(|r| r.ok()).ok_or_else(|| Fault::Failed("this app takes letters only from the real keyboard, which they are using now. Say what is left to do".into()))
    }
    /// The screen with the active window, or another one with the window in front there. windows: (hwnd, title), front first.
    pub fn look(&self, wait: f64, screen: Option<usize>, windows: &[(isize, String)]) -> View {
        let (active, all) = (self.front(), screens());
        let behind = self.behind();
        let mine = screen_of(active);
        let screen = screen.filter(|s| (1..=all.len()).contains(s)).unwrap_or(mine).min(all.len());
        let mon = all[screen - 1];
        let hwnd = if screen == mine { active } else {
            windows.iter().map(|w| w.0).find(|w| !unsafe { IsIconic(h(*w)) }.as_bool() && screen_of(*w) == screen).unwrap_or(0)
        };
        let covered = behind.filter(|_| hwnd == active && hwnd != 0);
        let most = if self.whole.load(std::sync::atomic::Ordering::Relaxed) { 4000 } else { 240 };
        let over = covered.is_some();
        if let Some(b) = covered { b.keep_awake() }
        let (started, clock) = (now(), Instant::now());
        // a busy app or a large page takes a second or more. A look without controls costs far more than that, so only an app that never answers gets less time
        let failed = self.met.lock().iter().find(|m| m.0 == hwnd).map(|m| m.1);
        let wait = match failed { _ if hwnd == 0 => wait, Some(0) => wait.max(3.0), None | Some(1..=2) => wait.max(1.6), _ => wait };
        while hwnd != 0 && self.controls.busy() && clock.elapsed().as_secs_f64() < wait { std::thread::sleep(Duration::from_millis(5)) }
        // no third in line behind an app that does not answer: this look goes without controls
        let controls = (hwnd != 0 && !self.controls.busy()).then(|| self.controls.ask(move |u| u.controls(hwnd, mon, over, most)));
        let chosen = (hwnd != 0 && hwnd == active && !over && !self.points.busy()).then(|| self.points.ask(|u| u.selected().unwrap_or_default()));
        let shot = covered.map_or_else(|| grab(mon), |b| b.picture(mon));
        let scale = (WIDTH as f64 / shot.w as f64).min(1568.0 / shot.h as f64).min(1.0);
        let left = || Duration::from_secs_f64((wait - clock.elapsed().as_secs_f64()).max(0.01));
        let mut elements = controls.and_then(|c| c.recv_timeout(left()).ok()).unwrap_or_default();
        if !elements.is_empty() { // a browser tells of a menu or a dialog a moment after it can be seen
            let coarse: Vec<u8> = (0..160 * 90).map(|i| { let [r, g, b] = shot.at((i % 160) * shot.w / 160, (i / 160) * shot.h / 90); gray(&[b, g, r, 0]) }).collect();
            let of = |all: &[Element]| { use std::hash::{Hash, Hasher}; let mut s = std::hash::DefaultHasher::new(); for e in all { (&e.role, &e.name, &e.state, e.l, e.t).hash(&mut s) } s.finish() };
            let before = std::mem::take(&mut *self.last.lock());
            let mut now = of(&elements);
            let late = before.0 == hwnd && before.1 == now && before.3 < 3 && changed(&coarse, &before.2); // a film changes all the time and brings no controls
            for _ in 0..if late { 3 } else { 0 } {
                std::thread::sleep(Duration::from_millis(80));
                let again = self.controls.ask(move |u| u.controls(hwnd, mon, over, most)).recv_timeout(Duration::from_secs_f64(wait)).unwrap_or_default();
                if again.is_empty() || of(&again) == now { continue }
                (now, elements) = (of(&again), again);
                break;
            }
            *self.last.lock() = (hwnd, now, coarse, if before.0 != hwnd || now != before.1 { 0 } else if late { before.3 + 1 } else { before.3 });
        }
        {
            let mut met = self.met.lock();
            let failed = met.iter().position(|m| m.0 == hwnd).map_or(0, |i| met.remove(i).1);
            if hwnd != 0 { met.push((hwnd, if elements.is_empty() { failed + 1 } else { 0 })) }
            if met.len() > 200 { met.remove(0); }
        }
        let selected = chosen.and_then(|c| c.recv_timeout(left()).ok()).map(|s| one_line(&s)).unwrap_or_default();
        View {
            jpeg: String::new(),
            size: (py::round(shot.w as f64 * scale) as usize, py::round(shot.h as f64 * scale) as usize),
            origin: (mon.0, mon.1), scale, title: if hwnd != 0 { win::title(hwnd) } else { String::new() }, hwnd: active, elements,
            shot: Some(Arc::new(shot)), at: started, screen, mouse: Some(self.beside.as_ref().filter(|b| b.on()).map_or_else(win::cursor, |b| b.posted.at())), selected,
        }
    }
    /// Wait until the screen stops changing, so the next look is not mid-animation.
    pub fn settle(&self, check: Check, longest: f64) -> Result {
        let mut small = Small::new();
        settle_with(&mut || self.small(&mut small), check, longest)
    }
    /// A wait that ends early: once something has changed and the screen has then been still for a moment.
    pub fn wait_ready(&self, check: Check, longest: f64) -> Result {
        let mut small = Small::new();
        ready_with(&mut || self.small(&mut small), check, longest)
    }
    /// A tiny copy of the screen the window in front is on.
    fn small(&self, from: &mut Small) -> Vec<u8> {
        let mon = monitor(self.front()).unwrap_or_else(|| screens()[0]);
        match self.behind() { Some(b) => apart::small(&b.picture(mon), 160, 90), None => from.take(mon) }
    }
}
/// Whether enough differs between two tiny copies of the screen to call it a change. A blinking cursor or a clock is not.
pub fn changed(a: &[u8], b: &[u8]) -> bool {
    a.iter().zip(b).filter(|(a, b)| a.abs_diff(**b) >= 12).count() >= 40
}
pub fn settle_with(look: &mut dyn FnMut() -> Vec<u8>, check: Check, longest: f64) -> Result {
    let (begun, mut last, mut still) = (Instant::now(), None::<Vec<u8>>, 0);
    while begun.elapsed().as_secs_f64() < longest {
        check()?;
        let now = look();
        if let Some(last) = &last {
            still = if changed(&now, last) { 0 } else { still + 1 };
            if still >= 2 && begun.elapsed().as_secs_f64() > 0.08 { return Ok(()) }
        }
        last = Some(now);
        std::thread::sleep(Duration::from_millis(15));
    }
    Ok(())
}
pub fn ready_with(look: &mut dyn FnMut() -> Vec<u8>, check: Check, longest: f64) -> Result {
    let begun = Instant::now();
    let (mut last, mut changed_at, mut seen) = (None::<Vec<u8>>, begun, false);
    while begun.elapsed().as_secs_f64() < longest {
        check()?;
        let now = look();
        if last.as_ref().is_some_and(|l| changed(&now, l)) { (seen, changed_at) = (true, Instant::now()) }
        if seen && changed_at.elapsed().as_secs_f64() > 0.15 { return Ok(()) }
        last = Some(now);
        std::thread::sleep(Duration::from_millis(20));
    }
    Ok(())
}

impl dive_types::Eyes for Eyes {
    fn look(&self, wait: f64, screen: Option<usize>, windows: &[(isize, String)]) -> View { self.look(wait, screen, windows) }
    fn whole(&self, on: bool) { self.whole.store(on, std::sync::atomic::Ordering::Relaxed) }
    fn settle(&self, check: Check, longest: f64) -> Result { self.settle(check, longest) }
    fn wait_ready(&self, check: Check, longest: f64) -> Result { self.wait_ready(check, longest) }
    /// Empty when unreadable. The method of the same name on this type tells that apart from a control without a name.
    fn name_at(&self, x: i32, y: i32) -> Option<String> { self.name_at(x, y) }
    fn set_value(&self, x: i32, y: i32, value: &str) -> Result<String> { self.set_value(x, y, value) }
    fn text_in(&self, at: Option<(i32, i32)>) -> Option<String> { self.text_in(at) }
    fn takes_text(&self, x: i32, y: i32) -> bool { self.takes_text(x, y) }
    fn written(&self) -> Option<String> { self.written() }
    fn cursor_at(&self, x: i32, y: i32) -> Option<bool> { self.cursor_at(x, y) }
    fn grab(&self, area: Area) -> Picture { self.behind().map_or_else(|| grab(area), |b| b.picture(area)) }
    fn screens(&self) -> Vec<Area> { screens() }
    fn screen_of(&self, hwnd: isize) -> usize { screen_of(hwnd) }
    fn front(&self) -> isize { self.front() }
    fn title(&self, hwnd: isize) -> String { win::title(hwnd) }
    fn frame(&self, hwnd: isize) -> Option<Area> { frame(hwnd) }
    fn process(&self, hwnd: isize) -> String { crate::hands::process_name(hwnd) }
    fn is_elevated(&self, hwnd: isize) -> bool { crate::hands::is_elevated(hwnd) }
    fn dpi(&self, hwnd: isize) -> f64 { screen_scale(hwnd) }
}

// --- pictures ------------------------------------------------------------------------------

/// Memory that Windows paints into, four bytes a pixel: blue, green, red, nothing. No copy is needed to read it.
pub struct Canvas {
    dc: HDC,
    bitmap: HBITMAP,
    bits: *mut u8,
    w: i32,
    h: i32,
}
impl Canvas {
    pub fn new(w: i32, h: i32) -> Option<Self> {
        let head = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() };
        let mut bits = std::ptr::null_mut();
        unsafe {
            let dc = CreateCompatibleDC(None);
            match CreateDIBSection(None, &BITMAPINFO { bmiHeader: head, ..Default::default() }, DIB_RGB_COLORS, &mut bits, None, 0) {
                Ok(bitmap) if !bits.is_null() => {
                    SelectObject(dc, bitmap.into());
                    Some(Self { dc, bitmap, bits: bits as _, w, h })
                }
                _ => { let _ = DeleteDC(dc); None }
            }
        }
    }
    pub fn dc(&self) -> HDC {
        self.dc
    }
    pub fn pixels(&self) -> &[u8] {
        unsafe {
            let _ = GdiFlush(); // so that everything has arrived
            std::slice::from_raw_parts(self.bits, self.w as usize * self.h as usize * 4)
        }
    }
    pub fn pixels_mut(&mut self) -> &mut [u8] {
        unsafe {
            let _ = GdiFlush();
            std::slice::from_raw_parts_mut(self.bits, self.w as usize * self.h as usize * 4)
        }
    }
}
impl Drop for Canvas {
    fn drop(&mut self) {
        unsafe { let _ = DeleteDC(self.dc); let _ = DeleteObject(self.bitmap.into()); }
    }
}
struct ScreenDc(HDC);
impl ScreenDc {
    fn new() -> Self { Self(unsafe { GetDC(None) }) }
}
impl Drop for ScreenDc {
    fn drop(&mut self) {
        unsafe { ReleaseDC(None, self.0); }
    }
}

/// What was last seen of each screen where Dive did not lie over it, so that nothing seems to change while its shape flies across.
static CLEAR: Mutex<Vec<(Area, Vec<u8>)>> = Mutex::new(Vec::new());
/// Tiny gray copies of the screen, 160 by 90, shrunk by Windows itself.
struct Small {
    screen: ScreenDc,
    into: Option<Canvas>,
}
impl Small {
    fn new() -> Self {
        Self { screen: ScreenDc::new(), into: Canvas::new(160, 90) }
    }
    fn take(&mut self, mon: Area) -> Vec<u8> {
        if apart::here() { return apart::small(&apart::grab(mon), 160, 90) }
        let Some(c) = &self.into else { return vec![] };
        let mut px = small_from(self.screen.0, c, mon);
        let ours = covered(mon, false);
        let mut hidden = vec![0u8; if ours.is_empty() { 0 } else { px.len() }];
        for a in ours { cover(&mut hidden, (160, 90), 1, mon, a) }
        let mut seen = CLEAR.lock();
        let before = seen.iter().position(|s| s.0 == mon);
        for (i, h) in hidden.iter().enumerate() { if *h > 0 { px[i] = before.map_or(128, |b| seen[b].1[i]) } }
        match before { Some(b) => seen[b].1.clone_from(&px), None => { if seen.len() > 7 { seen.remove(0); } seen.push((mon, px.clone())) } }
        px
    }
}
/// Every pixel is one pixel of the original, as Python got it: the averaging it asked Windows for never took effect.
pub fn small_from(from: HDC, c: &Canvas, mon: Area) -> Vec<u8> {
    unsafe {
        SetStretchBltMode(c.dc, COLORONCOLOR);
        let _ = StretchBlt(c.dc, 0, 0, c.w, c.h, Some(from), mon.0, mon.1, mon.2 - mon.0, mon.3 - mon.1, SRCCOPY);
    }
    c.pixels().as_chunks::<4>().0.iter().map(gray).collect()
}

/// How bright a pixel is, from blue, green and red.
pub fn gray(p: &[u8; 4]) -> u8 {
    ((p[2] as u32 * 19595 + p[1] as u32 * 38470 + p[0] as u32 * 7471 + 0x8000) >> 16) as u8
}

/// A part of the screen, without Dive in it.
pub fn grab(mon: Area) -> Picture {
    if apart::here() { return apart::grab(mon) }
    let mut p = raw(mon);
    without_us(&mut p, mon);
    p
}
/// A part of the screen as they see it, with all that Dive shows there.
pub fn raw(mon: Area) -> Picture {
    if apart::here() { return apart::grab(mon) }
    grab_from(ScreenDc::new().0, mon)
}
pub fn grab_from(from: HDC, mon: Area) -> Picture {
    let (w, h) = ((mon.2 - mon.0).max(1), (mon.3 - mon.1).max(1));
    let mut out = Picture::new(w as usize, h as usize);
    let Some(c) = Canvas::new(w, h) else { return out };
    if unsafe { BitBlt(c.dc, 0, 0, w, h, Some(from), mon.0, mon.1, SRCCOPY) }.is_ok() { swap(c.pixels(), &mut out.rgb) }
    out
}
/// Blue, green, red, nothing becomes red, green, blue. A whole screen is shared out over four threads.
fn swap(from: &[u8], to: &mut [u8]) {
    let one = |to: &mut [u8], from: &[u8]| for (o, i) in to.as_chunks_mut::<3>().0.iter_mut().zip(from.as_chunks::<4>().0) { *o = [i[2], i[1], i[0]] };
    let pixels = from.len() / 4;
    if pixels < 500_000 { return one(to, from) }
    let part = pixels.div_ceil(4);
    std::thread::scope(|s| for (o, i) in to.chunks_mut(part * 3).zip(from.chunks(part * 4)) { s.spawn(move || one(o, i)); });
}
