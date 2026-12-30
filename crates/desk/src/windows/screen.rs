//! The screens, windows and controls of Windows, and pictures of them.
use crate::apart;
use crate::os::feed;
use crate::screen::{Listed, Seen, choice, cover, covered, gray, heal, patient, state, taken, wanted};
use crate::text::{one_line, quoted};
use crate::win::{self, h};
use dive_types::{Area, Element, Fault, Picture, Result, failed};
use parking_lot::Mutex;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BSTR, Interface};

pub const ROLES: [(i32, &str); 18] = [(50000, "button"), (50002, "checkbox"), (50003, "combobox"), (50004, "edit"), (50005, "link"), (50007, "item"),
    (50011, "menuitem"), (50013, "radio"), (50015, "slider"), (50016, "number"), (50019, "tab"), (50024, "treeitem"), (50029, "cell"),
    (50030, "document"), (50031, "splitbutton"), (50020, "text"), (50034, "column"), (50035, "column")];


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

/// The areas of all screens, in any order.
pub fn areas() -> Vec<Area> {
    unsafe extern "system" fn each(_: HMONITOR, _: HDC, r: *mut RECT, to: LPARAM) -> windows::core::BOOL {
        unsafe { (*(to.0 as *mut Vec<Area>)).push(win::area(*r)) };
        true.into()
    }
    let mut out: Vec<Area> = vec![];
    unsafe { let _ = EnumDisplayMonitors(None, None, Some(each), LPARAM(&mut out as *mut _ as isize)); }
    out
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
pub fn monitor(hwnd: isize) -> Option<Area> {
    info(unsafe { MonitorFromWindow(h(hwnd), MONITOR_DEFAULTTONEAREST) }).map(|i| win::area(i.rcMonitor))
}
/// The part of a screen that windows may take, without the taskbar.
pub fn work_area(screen: Area) -> Area {
    let r = RECT { left: screen.0, top: screen.1, right: screen.2, bottom: screen.3 };
    info(unsafe { MonitorFromRect(&r, MONITOR_DEFAULTTONEAREST) }).map_or(screen, |i| win::area(i.rcWork))
}

/// The outside of a window, or None when it is gone.
pub fn frame(hwnd: isize) -> Option<Area> {
    let mut r = RECT::default();
    unsafe { IsWindow(Some(h(hwnd))).as_bool() && GetWindowRect(h(hwnd), &mut r).is_ok() }.then(|| win::area(r))
}
/// The windows to be seen on this part of the screen, front first, and whether each hides what is behind it: a sheet over the whole screen that lets everything through does not.
pub fn stack(mon: Area) -> Vec<Seen> {
    use windows::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute};
    let me = std::process::id();
    win::all().into_iter().filter_map(|w| {
        if !unsafe { IsWindowVisible(h(w)).as_bool() } || unsafe { IsIconic(h(w)).as_bool() } { return None }
        let at = frame(w)?;
        if at.0 >= mon.2 || at.2 <= mon.0 || at.1 >= mon.3 || at.3 <= mon.1 || win::pid(w) == me { return None }
        let (mut cloaked, mut r) = (0u32, RECT::default());
        unsafe { let _ = DwmGetWindowAttribute(h(w), DWMWA_CLOAKED, &mut cloaked as *mut u32 as _, 4); }
        if cloaked != 0 { return None }
        // the frame counts the shadow at its sides as well, which hides nothing
        let seen = unsafe { DwmGetWindowAttribute(h(w), DWMWA_EXTENDED_FRAME_BOUNDS, &mut r as *mut RECT as _, size_of::<RECT>() as u32) }.map_or(at, |_| win::area(r));
        let style = unsafe { GetWindowLongW(h(w), GWL_EXSTYLE) } as u32;
        Some(Seen { program: win::program(win::pid(w)), title: win::title(w), at: seen, solid: style & (WS_EX_LAYERED.0 | WS_EX_TRANSPARENT.0 | WS_EX_TOOLWINDOW.0 | WS_EX_NOREDIRECTIONBITMAP.0) == 0 })
    }).collect()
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


/// The window they have in front.
pub fn in_front() -> isize { unsafe { GetForegroundWindow() }.0 as isize }

// --- controls -------------------------------------------------------------------------

/// Asks apps about their controls, through UI Automation.
pub struct Reader {
    auto: IUIAutomation2,
    /// The whole answer about a window in one request: only what is in view, picked out by the app itself, with every property that is needed.
    /// The filter makes Windows hand over the finished tree at once. Searching for the same controls takes three to five times as long.
    tree: IUIAutomationCacheRequest,
    chosen: IUIAutomationCacheRequest,
}
pub fn condition(auto: &IUIAutomation2, kinds: impl Iterator<Item = i32>) -> windows::core::Result<IUIAutomationCondition> {
    let all = kinds.map(|k| unsafe { auto.CreatePropertyCondition(UIA_ControlTypePropertyId, &VARIANT::from(k)) }.map(Some)).collect::<windows::core::Result<Vec<_>>>()?;
    unsafe { auto.CreateAndCondition(&auto.CreateOrConditionFromNativeArray(&all)?, &auto.ControlViewCondition()?) }
}
/// One after the other, up to the first thing asked of it: Windows fails nine times out of ten when two threads of a new process start this at once.
pub fn create() -> windows::core::Result<IUIAutomation2> {
    static ONE: parking_lot::Mutex<()> = parking_lot::Mutex::new(());
    let _one = ONE.lock();
    unsafe {
        let auto: IUIAutomation2 = CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER)?;
        auto.CreatePropertyCondition(UIA_IsOffscreenPropertyId, &VARIANT::from(false))?;
        Ok(auto)
    }
}
/// Everything the request brought along, in the order of the window, with how deep it lies. Stops when the visitor says so.
pub fn walk(root: IUIAutomationElement, visit: &mut dyn FnMut(&IUIAutomationElement, usize) -> bool) {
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
pub fn cached_text(e: &IUIAutomationElement, p: UIA_PROPERTY_ID) -> String {
    unsafe { e.GetCachedPropertyValue(p) }.ok().and_then(|v| BSTR::try_from(&v).ok()).map(|b| String::from_utf16_lossy(&b)).unwrap_or_default()
}
pub fn cached_int(e: &IUIAutomationElement, p: UIA_PROPERTY_ID) -> i32 {
    unsafe { e.GetCachedPropertyValue(p) }.ok().and_then(|v| i32::try_from(&v).ok()).unwrap_or(-1)
}
pub fn cached_yes(e: &IUIAutomationElement, p: UIA_PROPERTY_ID) -> bool {
    unsafe { e.GetCachedPropertyValue(p) }.ok().and_then(|v| bool::try_from(&v).ok()).unwrap_or(false)
}
pub fn name(b: windows::core::Result<BSTR>) -> String {
    b.map(|b| String::from_utf16_lossy(&b)).unwrap_or_default()
}

/// What an app tells about one control.
pub(crate) struct Told<'a>(pub &'a IUIAutomationElement);
impl crate::screen::Told for Told<'_> {
    fn value(&self) -> String { cached_text(self.0, UIA_ValueValuePropertyId) }
    fn pressed(&self) -> Option<bool> { match cached_int(self.0, UIA_ToggleToggleStatePropertyId) { 0 => Some(false), 1 => Some(true), _ => None } }
    fn selected(&self) -> bool { cached_yes(self.0, UIA_SelectionItemIsSelectedPropertyId) }
    fn focused(&self) -> bool { unsafe { self.0.CachedHasKeyboardFocus() }.is_ok_and(|b| b.as_bool()) }
    fn enabled(&self) -> bool { unsafe { self.0.CachedIsEnabled() }.is_ok_and(|b| b.as_bool()) }
    fn secret(&self) -> bool { unsafe { self.0.CachedIsPassword() }.is_ok_and(|b| b.as_bool()) }
}

impl Reader {
    /// Called once in each thread that asks.
    pub fn thread() { unsafe { let _ = CoInitializeEx(None, COINIT_MULTITHREADED); } }
    pub fn new() -> windows::core::Result<Self> {
        unsafe {
            let auto = create()?;
            auto.SetAutoSetFocus(false)?; // otherwise Windows brings the window to the front before each action, and where it cannot it waits two seconds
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

    /// behind: other windows lie over this one.
    /// most: characters of a text.
    pub fn controls(&self, hwnd: isize, on: Area, behind: bool, most: usize) -> Vec<Element> {
        patient(hwnd, win::class(hwnd).starts_with("Chrome_WidgetWin"), &|| self.once(hwnd, on, behind, most))
    }
    fn once(&self, hwnd: isize, on: Area, behind: bool, most: usize) -> (Vec<Element>, bool) {
        let Ok(root) = (unsafe { self.auto.ElementFromHandleBuildCache(h(hwnd), &self.tree) }) else { return (vec![], false) }; // no readable controls: the screenshot still works
        let mut out = Listed::new(on, most);
        walk(root, &mut |e, deep| {
            out.rises(deep);
            if unsafe { e.CachedIsOffscreen() }.is_ok_and(|b| b.as_bool()) || !unsafe { e.CachedIsControlElement() }.is_ok_and(|b| b.as_bool()) { return true }
            let Ok(r) = (unsafe { e.CachedBoundingRectangle() }) else { return true };
            if !out.seen(win::area(r)) { return true }
            let kind = unsafe { e.CachedControlType() }.map(|k| k.0).unwrap_or(0);
            let role = if deep > 0 && cached_yes(e, UIA_IsDialogPropertyId) {
                out.dialog(deep, cached_yes(e, UIA_WindowIsModalPropertyId));
                "dialog"
            } else if let Some((_, role)) = ROLES.iter().find(|r| r.0 == kind) { role } else { return true };
            out.add(role, &name(unsafe { e.CachedName() }), win::area(r), || state(&Told(e), role))
        });
        let page = out.page();
        (out.done(behind, &|x, y| unsafe { self.auto.ElementFromPoint(POINT { x, y }).and_then(|e| e.CurrentName()) }.ok().map(|b| name(Ok(b)))), page)
    }

    /// The words they selected. Most controls have none.
    pub fn selected(&self) -> windows::core::Result<String> {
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
    /// The name of what is at a point.
    pub fn name_at(&self, x: i32, y: i32, of: &[isize]) -> windows::core::Result<String> {
        unsafe { self.part(Some((x, y)), of)?.CurrentName() }.map(|b| String::from_utf16_lossy(&b))
    }
    /// Presses a control by asking its app for it.
    pub fn press(&self, x: i32, y: i32, of: &[isize]) -> windows::core::Result<()> {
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
    pub fn fill(&self, words: &str, of: &[isize]) -> windows::core::Result<()> {
        unsafe {
            let p = self.part(None, of)?.GetCurrentPattern(UIA_ValuePatternId)?.cast::<IUIAutomationValuePattern>()?;
            p.SetValue(&BSTR::from(format!("{}{words}", name(p.CurrentValue()))))
        }
    }

    pub fn text_in(&self, at: Option<(i32, i32)>, of: &[isize]) -> windows::core::Result<String> {
        unsafe {
            let e = self.part(at, of)?;
            if e.CurrentIsPassword()?.as_bool() { return Err(windows::Win32::Foundation::E_ACCESSDENIED.into()) }
            Ok(String::from_utf16_lossy(&e.GetCurrentPattern(UIA_ValuePatternId)?.cast::<IUIAutomationValuePattern>()?.CurrentValue()?))
        }
    }

    pub fn takes_text(&self, x: i32, y: i32, of: &[isize]) -> windows::core::Result<bool> {
        unsafe {
            let e = self.part(Some((x, y)), of)?;
            Ok(e.CurrentControlType()? == UIA_EditControlTypeId || e.GetCurrentPattern(UIA_TextPatternId).is_ok_and(|p| p.cast::<IUIAutomationTextPattern>().is_ok()))
        }
    }

    /// All the text in the field or document with the cursor. An editor often only gives it as a range and not as a value.
    pub fn written(&self, of: &[isize]) -> windows::core::Result<String> {
        self.text_in(None, of).or_else(|_| unsafe {
            let e = self.part(None, of)?;
            if e.CurrentIsPassword()?.as_bool() { return Err(windows::Win32::Foundation::E_ACCESSDENIED.into()) }
            Ok(String::from_utf16_lossy(&e.GetCurrentPattern(UIA_TextPatternId)?.cast::<IUIAutomationTextPattern>()?.DocumentRange()?.GetText(100_000)?))
        })
    }

    /// Whether the cursor is in the field at this place. An error where no field can be read.
    pub fn cursor_at(&self, x: i32, y: i32, of: &[isize]) -> windows::core::Result<bool> {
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

    pub fn put_value(&self, x: i32, y: i32, value: &str, of: &[isize]) -> Result<String> {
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
impl Reader {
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
pub struct Small {
    screen: ScreenDc,
    into: Option<Canvas>,
}
impl Small {
    pub fn new() -> Self {
        Self { screen: ScreenDc::new(), into: Canvas::new(160, 90) }
    }
    pub fn take(&mut self, mon: Area) -> Vec<u8> {
        if apart::here() { return crate::screen::small(&apart::grab(mon), 160, 90) }
        let Some(c) = &self.into else { return vec![] };
        let mut px = feed::small(mon, 160, 90).unwrap_or_else(|| small_from(self.screen.0, c, mon));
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
/// A part of the screen as it would be without Dive.
pub fn without_dive(mon: Area) -> Picture {
    let mut p = with_dive(mon);
    without_us(&mut p, mon);
    p
}
pub fn with_dive(mon: Area) -> Picture {
    let whole = areas().into_iter().find(|s| s.0 <= mon.0 && s.1 <= mon.1 && s.2 >= mon.2 && s.3 >= mon.3);
    whole.and_then(|s| feed::picture(s, mon)).unwrap_or_else(|| grab_from(ScreenDc::new().0, mon))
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
