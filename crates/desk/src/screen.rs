//! What the model sees: a screenshot of one screen plus the controls in the window in front there.
use crate::apart;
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

/// Says where something of Dive's is on the screen now. None: it is gone.
pub fn own(name: &str, area: Option<Area>) {
    let mut all = OWN.lock();
    all.retain(|o| o.0 != name);
    if let Some(a) = area { all.push((name.into(), a)) }
}

/// Where Dive's bar is, asked anew at every look because it moves by itself.
static SHAPE: std::sync::OnceLock<Box<dyn Fn() -> Option<Area> + Send + Sync>> = std::sync::OnceLock::new();
pub fn shape(at: impl Fn() -> Option<Area> + Send + Sync + 'static) {
    let _ = SHAPE.set(Box::new(at));
}

/// Paints over what Dive shows, so it neither reads itself nor waits for its own animation to end. only: just the ones that start with this.
/// each: bytes for one pixel.
fn without_us(px: &mut [u8], (w, h): (usize, usize), each: usize, mon: Area, only: &str) {
    if let Some(b) = SHAPE.get().and_then(|at| at()) { cover(px, (w, h), each, mon, b) }
    for (name, b) in OWN.lock().iter() {
        if name.starts_with(only) { cover(px, (w, h), each, mon, *b) }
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
            out.push(format!("value={}", quoted(py::head(&one_line(&cached_text(e, UIA_ValueValuePropertyId)), 80))));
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
    fn controls(&self, hwnd: isize, on: Area) -> Vec<Element> {
        static BARE: Mutex<Vec<isize>> = Mutex::new(Vec::new()); // windows of this kind that have no page
        let page = |found: &[Element]| found.iter().any(|e| e.role == "document");
        let mut found = self.once(hwnd, on);
        if !page(&found) && win::class(hwnd).starts_with("Chrome_WidgetWin") && !BARE.lock().contains(&hwnd) {
            for _ in 0..8 {
                std::thread::sleep(Duration::from_millis(70));
                found = self.once(hwnd, on);
                if page(&found) { return found }
            }
            BARE.lock().push(hwnd);
        }
        found
    }
    fn once(&self, hwnd: isize, on: Area) -> Vec<Element> {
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
            let name = py::head(&full, if matches!(role, "text" | "item" | "treeitem" | "cell" | "column") { 240 } else { 80 });
            if !name.is_empty() || matches!(role, "edit" | "number" | "dialog") { out.push(Element::new(role, name, win::area(r), &Self::state(e, role))) }
            out.len() < MAX_ELEMENTS
        });
        if let Some((from, _, modal)) = dialog { over = Some((from..out.len(), modal)) }
        if let Some((part, modal)) = over.filter(|(part, _)| part.len() > 1) { // what lies on top comes first
            if modal || self.covered(&out, &part) { out = out.drain(part).collect() } else { out[..part.end].rotate_right(part.len()) }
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

    fn text_in(&self, at: Option<(i32, i32)>) -> windows::core::Result<String> {
        unsafe {
            let e = match at { Some((x, y)) => self.auto.ElementFromPoint(POINT { x, y })?, None => self.auto.GetFocusedElement()? };
            if e.CurrentIsPassword()?.as_bool() { return Err(windows::Win32::Foundation::E_ACCESSDENIED.into()) }
            Ok(String::from_utf16_lossy(&e.GetCurrentPattern(UIA_ValuePatternId)?.cast::<IUIAutomationValuePattern>()?.CurrentValue()?))
        }
    }

    /// Whether the cursor is in the field at this place. An error where no field can be read.
    fn cursor_at(&self, x: i32, y: i32) -> windows::core::Result<bool> {
        unsafe {
            let field = self.auto.ElementFromPoint(POINT { x, y })?;
            let kind = field.CurrentControlType()?;
            if kind != UIA_EditControlTypeId && kind != UIA_SpinnerControlTypeId { return Err(windows::Win32::Foundation::E_FAIL.into()) }
            if field.CurrentHasKeyboardFocus().is_ok_and(|b| b.as_bool()) { return Ok(true) }
            let Ok(focus) = self.auto.GetFocusedElement() else { return Ok(false) };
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

    fn put_value(&self, x: i32, y: i32, value: &str) -> Result<String> {
        const NO: &str = "this control does not take a value directly";
        let no = |_| Fault::Failed(NO.into());
        unsafe {
            let up = self.auto.ControlViewWalker().map_err(no)?;
            let mut e = self.auto.ElementFromPoint(POINT { x, y }).map_err(no)?;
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
        const NO: &str = "this dropdown does not tell what is in it. Click it and look";
        let no = |_| Fault::Failed(NO.into());
        unsafe {
            let kind = |k: UIA_CONTROLTYPE_ID| self.auto.CreatePropertyCondition(UIA_ControlTypePropertyId, &VARIANT::from(k.0));
            let all = list.FindAll(TreeScope_Descendants, &kind(UIA_ListItemControlTypeId).map_err(no)?).map_err(no)?;
            let found: Vec<(String, IUIAutomationElement)> = (0..all.Length().map_err(no)?.min(400)).filter_map(|i| all.GetElement(i).ok()).map(|e| (one_line(&name(e.CurrentName())), e)).filter(|e| !e.0.is_empty()).collect();
            let names: Vec<&str> = found.iter().map(|f| f.0.as_str()).collect();
            if names.is_empty() { return failed(NO) }
            let Some(i) = choice(value, &names) else {
                return failed(format!("{} is not in this dropdown. Its choices: {}", quoted(value), names.iter().take(40).map(|n| quoted(n)).collect::<Vec<_>>().join(", ")));
            };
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
}
impl Default for Eyes {
    fn default() -> Self { Self::new() }
}
impl Eyes {
    pub fn new() -> Self {
        Self { controls: Worker::new("controls"), points: Worker::new("points"), met: Mutex::new(vec![]), last: Mutex::default() }
    }
    /// The controls of a window as far as they are in this area. None when it took longer than that many seconds.
    pub fn read(&self, hwnd: isize, on: Area, wait: f64) -> Option<Vec<Element>> {
        self.controls.ask(move |u| u.controls(hwnd, on)).recv_timeout(Duration::from_secs_f64(wait)).ok()
    }
    /// Live name of whatever is under a point now, menus and popups included. None if unreadable.
    pub fn name_at(&self, x: i32, y: i32) -> Option<String> {
        self.points.ask(move |u| unsafe { u.auto.ElementFromPoint(POINT { x, y })?.CurrentName() }.map(|b| String::from_utf16_lossy(&b)))
            .recv_timeout(Duration::from_millis(250)).ok()?.ok()
    }
    /// Puts a slider or number at a value without the mouse. Returns what it is now. An error if it cannot.
    pub fn set_value(&self, x: i32, y: i32, value: &str) -> Result<String> {
        let value = value.to_string();
        self.points.ask(move |u| u.put_value(x, y, &value)).recv_timeout(Duration::from_secs(2)).unwrap_or_else(|_| failed("this control did not answer"))
    }
    pub fn text_in(&self, at: Option<(i32, i32)>) -> Option<String> {
        self.points.ask(move |u| u.text_in(at)).recv_timeout(Duration::from_millis(400)).ok()?.ok()
    }
    pub fn cursor_at(&self, x: i32, y: i32) -> Option<bool> {
        self.points.ask(move |u| u.cursor_at(x, y)).recv_timeout(Duration::from_millis(400)).ok()?.ok()
    }
    /// The screen with the active window, or another one with the window in front there. windows: (hwnd, title), front first.
    pub fn look(&self, wait: f64, screen: Option<usize>, windows: &[(isize, String)]) -> View {
        let (active, all) = (front(), screens());
        let mine = screen_of(active);
        let screen = screen.filter(|s| (1..=all.len()).contains(s)).unwrap_or(mine).min(all.len());
        let mon = all[screen - 1];
        let hwnd = if screen == mine { active } else {
            windows.iter().map(|w| w.0).find(|w| !unsafe { IsIconic(h(*w)) }.as_bool() && screen_of(*w) == screen).unwrap_or(0)
        };
        let (started, clock) = (now(), Instant::now());
        // a busy app or a large page takes a second or more. A look without controls costs far more than that, so only an app that never answers gets less time
        let failed = self.met.lock().iter().find(|m| m.0 == hwnd).map(|m| m.1);
        let wait = match failed { _ if hwnd == 0 => wait, Some(0) => wait.max(3.0), None | Some(1..=2) => wait.max(1.6), _ => wait };
        while hwnd != 0 && self.controls.busy() && clock.elapsed().as_secs_f64() < wait { std::thread::sleep(Duration::from_millis(5)) }
        // no third in line behind an app that does not answer: this look goes without controls
        let controls = (hwnd != 0 && !self.controls.busy()).then(|| self.controls.ask(move |u| u.controls(hwnd, mon)));
        let chosen = (hwnd != 0 && hwnd == active && !self.points.busy()).then(|| self.points.ask(|u| u.selected().unwrap_or_default()));
        let shot = grab(mon);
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
                let again = self.controls.ask(move |u| u.controls(hwnd, mon)).recv_timeout(Duration::from_secs_f64(wait)).unwrap_or_default();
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
            shot: Some(Arc::new(shot)), at: started, screen, mouse: Some(win::cursor()), selected,
        }
    }
    /// Wait until the screen stops changing, so the next look is not mid-animation.
    pub fn settle(&self, check: Check, longest: f64) -> Result {
        let mut small = Small::new();
        settle_with(&mut || small.take(active_screen()), check, longest)
    }
    /// A wait that ends early: once something has changed and the screen has then been still for a moment.
    pub fn wait_ready(&self, check: Check, longest: f64) -> Result {
        let mut small = Small::new();
        ready_with(&mut || small.take(active_screen()), check, longest)
    }
}
fn active_screen() -> Area {
    monitor(front()).unwrap_or_else(|| screens()[0])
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
    fn settle(&self, check: Check, longest: f64) -> Result { self.settle(check, longest) }
    fn wait_ready(&self, check: Check, longest: f64) -> Result { self.wait_ready(check, longest) }
    /// Empty when unreadable. The method of the same name on this type tells that apart from a control without a name.
    fn name_at(&self, x: i32, y: i32) -> Option<String> { self.name_at(x, y) }
    fn set_value(&self, x: i32, y: i32, value: &str) -> Result<String> { self.set_value(x, y, value) }
    fn text_in(&self, at: Option<(i32, i32)>) -> Option<String> { self.text_in(at) }
    fn cursor_at(&self, x: i32, y: i32) -> Option<bool> { self.cursor_at(x, y) }
    fn grab(&self, area: Area) -> Picture { grab(area) }
    fn screens(&self) -> Vec<Area> { screens() }
    fn screen_of(&self, hwnd: isize) -> usize { screen_of(hwnd) }
    fn front(&self) -> isize { front() }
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
        if apart::here() { return apart::small(mon, 160, 90) }
        let Some(c) = &self.into else { return vec![] };
        let mut px = small_from(self.screen.0, c, mon);
        without_us(&mut px, (160, 90), 1, mon, "");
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

/// A part of the screen, without Dive's own shape in it.
pub fn grab(mon: Area) -> Picture {
    if apart::here() { return apart::grab(mon) }
    let mut p = grab_from(ScreenDc::new().0, mon);
    let size = (p.w, p.h);
    without_us(&mut p.rgb, size, 3, mon, "shape");
    p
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
