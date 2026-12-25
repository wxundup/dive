//! The controls of a window for the background worker, through UI Automation.
use crate::controls::{Labels, No, Said, no};
use crate::os::screen::{Told, condition, create, name, walk};
use crate::text::{self, one_line, quoted, strip};
use crate::win::{self, h};
use dive_types::{Re, py};
use std::sync::LazyLock;
use std::time::{Duration, Instant};
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BSTR, HRESULT, Interface};

pub const ROLES: [(i32, &str); 18] = [(50000, "button"), (50002, "checkbox"), (50003, "combobox"), (50004, "edit"), (50005, "link"), (50007, "item"), (50008, "list"), (50011, "menuitem"), (50013, "radio"), (50015, "slider"),
    (50016, "spinner"), (50018, "tabs"), (50019, "tab"), (50020, "text"), (50024, "treeitem"), (50029, "cell"), (50030, "document"), (50031, "splitbutton")];
/// Password stores and the windows in which Windows itself asks for a yes or a password
pub static CLOSED: LazyLock<Re> = LazyLock::new(|| Re::new(r"(?i)\b(?:keepass\w*|1password|bitwarden|lastpass|dashlane|enpass|nordpass|proton ?pass|roboform|keeper|authy|authenticator|password manager|passwords|credential manager|credentialuibroker|consent|logonui|windows security)\b").expect("pattern"));
/// What is said when an app does not answer.
pub const SILENT: &str = "The window did not answer (COMError). It may be busy, closed, or run as administrator";

/// The windows that can be seen, front first, without tool windows.
pub fn shown() -> Vec<isize> {
    win::all().into_iter().filter(|w| unsafe { IsWindowVisible(h(*w)).as_bool() && GetWindowLongW(h(*w), GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW.0 == 0 }).collect()
}

pub struct Control {
    pub label: String,
    pub role: &'static str,
    e: IUIAutomationElement,
}
impl Control {
    pub(crate) fn told(&self) -> Told<'_> { Told(&self.e) }
    pub fn enabled(&self) -> windows::core::Result<bool> { Ok(unsafe { self.e.CurrentIsEnabled() }?.as_bool()) }
    /// All the text in it, up to so many characters.
    pub fn text(&self, most: usize) -> Option<String> {
        let p = pattern::<IUIAutomationTextPattern>(&self.e, UIA_TextPatternId)?;
        unsafe { p.DocumentRange().and_then(|r| r.GetText(most as i32)) }.ok().map(|t| String::from_utf16_lossy(&t))
    }
}

/// UI Automation, with the setting that would move the focus turned off.
pub struct Controls {
    auto: IUIAutomation2,
    tree: IUIAutomationCacheRequest,
    entries: IUIAutomationCacheRequest,
    can: IUIAutomationCondition,
}
impl Controls {
    pub fn new() -> windows::core::Result<Self> {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED); // no message loop here
            let auto = create()?;
            auto.SetAutoSetFocus(false)?; // otherwise Windows gives every control the focus before it is used
            auto.SetConnectionTimeout(4000)?;
            auto.SetTransactionTimeout(4000)?;
            let tree = auto.CreateCacheRequest()?;
            for p in [UIA_NamePropertyId, UIA_ControlTypePropertyId, UIA_ValueValuePropertyId, UIA_ValueIsReadOnlyPropertyId, UIA_IsPasswordPropertyId, UIA_IsEnabledPropertyId, UIA_ToggleToggleStatePropertyId, UIA_SelectionItemIsSelectedPropertyId] {
                tree.AddProperty(p)?;
            }
            // the headings of a page: browsers say that they are words, but no control
            let headings = auto.CreateAndCondition(&auto.CreatePropertyCondition(UIA_ControlTypePropertyId, &VARIANT::from(UIA_TextControlTypeId.0))?, &auto.CreatePropertyCondition(UIA_IsContentElementPropertyId, &VARIANT::from(true))?)?;
            tree.SetTreeFilter(&auto.CreateOrCondition(&condition(&auto, ROLES.iter().map(|r| r.0))?, &headings)?)?;
            tree.SetTreeScope(TreeScope_Subtree)?;
            let entries = auto.CreateCacheRequest()?;
            entries.AddProperty(UIA_NamePropertyId)?;
            let can = auto.CreatePropertyCondition(UIA_IsSelectionItemPatternAvailablePropertyId, &VARIANT::from(true))?;
            Ok(Self { auto, tree, entries, can })
        }
    }
    /// Everything in the window, in its order.
    pub fn all(&self, hwnd: isize) -> windows::core::Result<Vec<Control>> {
        let (mut out, mut labels) = (vec![], Labels::default());
        walk(unsafe { self.auto.ElementFromHandleBuildCache(h(hwnd), &self.tree)? }, &mut |e, _| {
            let kind = unsafe { e.CachedControlType() }.map(|k| k.0).unwrap_or(0);
            if let Some((_, role)) = ROLES.iter().find(|r| r.0 == kind) && let Some(label) = labels.label(role, &name(unsafe { e.CachedName() })) {
                out.push(Control { label, role, e: e.clone() });
            }
            true
        });
        Ok(out)
    }

    /// Where a control is on the screen. It is brought into view first.
    pub(crate) fn area(&self, hwnd: isize, label: &str) -> Said<dive_types::Area> {
        let c = self.find(hwnd, label)?;
        if unsafe { c.e.CurrentIsOffscreen() }.is_ok_and(|b| b.as_bool()) && let Some(p) = pattern::<IUIAutomationScrollItemPattern>(&c.e, UIA_ScrollItemPatternId) {
            let _ = unsafe { p.ScrollIntoView() };
            std::thread::sleep(Duration::from_millis(80));
        }
        let r = win::area(unsafe { c.e.CurrentBoundingRectangle()? });
        if r.2 <= r.0 || r.3 <= r.1 { return no(format!("{label} is not to be seen now")) }
        Ok(r)
    }
    fn named(&self, e: &IUIAutomationElement) -> Option<(&'static str, String)> {
        let kind = unsafe { e.CurrentControlType() }.ok()?.0;
        let role = ROLES.iter().find(|r| r.0 == kind)?.1;
        Some((role, py::head(&one_line(&name(unsafe { e.CurrentName() })).replace('"', "'"), 80).to_string()))
    }
    /// The control at a place that does something and has a name.
    pub(crate) fn at(&self, x: i32, y: i32) -> Option<(&'static str, String)> {
        let walker = unsafe { self.auto.ControlViewWalker() }.ok()?;
        let mut e = unsafe { self.auto.ElementFromPoint(windows::Win32::Foundation::POINT { x, y }) }.ok()?;
        for _ in 0..3 {
            if let Some(n) = self.named(&e).filter(|n| matches!(n.0, "button" | "link" | "menuitem" | "checkbox" | "radio" | "splitbutton") && !n.1.is_empty()) { return Some(n) }
            e = unsafe { walker.GetParentElement(&e) }.ok()?;
        }
        None
    }
    /// What has the keyboard.
    pub(crate) fn focused(&self) -> Option<(&'static str, String)> {
        self.named(&unsafe { self.auto.GetFocusedElement() }.ok()?)
    }
    pub(crate) fn secret_here(&self) -> bool {
        unsafe { self.auto.GetFocusedElement().and_then(|e| e.CurrentIsPassword()) }.is_ok_and(|b| b.as_bool())
    }

    pub fn press_in(&self, hwnd: isize, name: &str, control: &str) -> Said {
        let Control { role, e, .. } = self.find(hwnd, control)?;
        let order: &[&str] = match role {
            "checkbox" => &["Toggle", "Invoke"],
            "radio" | "tab" | "item" | "treeitem" | "cell" => &["SelectionItem", "Invoke", "ExpandCollapse"],
            _ => &["Invoke", "Toggle", "ExpandCollapse", "SelectionItem"],
        };
        for kind in order {
            let Some(done) = (unsafe { match *kind {
                "Toggle" => pattern::<IUIAutomationTogglePattern>(&e, UIA_TogglePatternId).map(|p| p.Toggle()),
                "Invoke" => pattern::<IUIAutomationInvokePattern>(&e, UIA_InvokePatternId).map(|p| p.Invoke()),
                "SelectionItem" => pattern::<IUIAutomationSelectionItemPattern>(&e, UIA_SelectionItemPatternId).map(|p| p.Select()),
                _ => pattern::<IUIAutomationExpandCollapsePattern>(&e, UIA_ExpandCollapsePatternId).map(|p| match p.CurrentExpandCollapseState() {
                    Ok(s) if s == ExpandCollapseState_Expanded => p.Collapse(),
                    Ok(_) => p.Expand(),
                    Err(e) => Err(e),
                }),
            } }) else { continue };
            return match done {
                Ok(()) => Ok(format!("Pressed {control} in {name}. Read the window to see what changed")),
                // it took too long, which a button that opens a dialog does. It may well have worked
                Err(err) if [HRESULT(0x80131505u32 as i32), HRESULT(0x80040201u32 as i32)].contains(&err.code()) => Ok(format!("Pressed {control} in {name}, but the app has not answered yet. Look at the windows to see what happened. Do not press it again before that")),
                Err(err) => Err(err.into()),
            };
        }
        no(format!("{control} cannot be pressed without the mouse. Tell the user what is left to do"))
    }
    pub fn fill_in(&self, hwnd: isize, name: &str, control: &str, text: &str, replace: bool) -> Said {
        let Control { role, e, .. } = self.find(hwnd, control)?;
        unsafe {
            if e.CurrentIsPassword()?.as_bool() { return no("Passwords are never filled in. The user has to do that part") }
            if let Some(p) = pattern::<IUIAutomationRangeValuePattern>(&e, UIA_RangeValuePatternId).filter(|_| matches!(role, "slider" | "spinner")) {
                let Some(v) = text::float(text) else { return no(format!("could not convert string to float: {}", quoted(text))) };
                p.SetValue(v)?;
                return Ok(format!("{control} is now {}", text::g(p.CurrentValue()?)));
            }
            let Some(p) = pattern::<IUIAutomationValuePattern>(&e, UIA_ValuePatternId) else { return no(format!("{control} takes no text without the keyboard. Tell the user what is left to do")) };
            if p.CurrentIsReadOnly()?.as_bool() { return no(format!("{control} takes no text without the keyboard. Tell the user what is left to do")) }
            let read = || p.CurrentValue().map(|b| String::from_utf16_lossy(&b));
            let was = read()?;
            if !strip(&was).is_empty() && !replace {
                return no(format!("There is text in it already: {}. To write over it, call fill again with replace true", quoted(py::head(&was, 200))));
            }
            p.SetValue(&BSTR::from(text))?;
            let now = read()?;
            let bare = |s: &str| strip(&s.replace('\r', "")).to_string();
            Ok(if bare(&now) == bare(text) { format!("{control} in {name} now has the text") } else { format!("The app changed the text. {control} now has: {}", quoted(py::head(&now, 400))) })
        }
    }
    /// The entries below a control: (name, the entry)
    fn items(&self, top: &IUIAutomationElement) -> windows::core::Result<Vec<(String, IUIAutomationElement)>> {
        unsafe {
            let found = top.FindAllBuildCache(TreeScope_Subtree, &self.can, &self.entries)?;
            (0..found.Length()?).map(|i| found.GetElement(i).map(|e| (name(e.CachedName()), e))).collect()
        }
    }
    pub fn choose_in(&self, hwnd: isize, name: &str, control: &str, option: &str) -> Said {
        let Control { e, .. } = self.find(hwnd, control)?;
        let want = one_line(option).to_lowercase();
        let is = |i: &&(String, IUIAutomationElement)| one_line(&i.0).to_lowercase() == want;
        let list = pattern::<IUIAutomationExpandCollapsePattern>(&e, UIA_ExpandCollapsePatternId);
        // many apps keep the opened list in a small window of its own
        let popups = || -> Vec<isize> {
            let pid = win::pid(hwnd);
            win::all().into_iter().filter(|w| *w != hwnd && unsafe { IsWindowVisible(h(*w)) }.as_bool() && win::pid(*w) == pid).collect()
        };
        let value = pattern::<IUIAutomationValuePattern>(&e, UIA_ValuePatternId);
        let shows = || -> windows::core::Result<String> { Ok(match &value { Some(v) => one_line(&String::from_utf16_lossy(&unsafe { v.CurrentValue() }?)), None => String::new() }) };
        let mut opened = false;
        let mut pick = || -> Said {
            let mut all = self.items(&e)?;
            if let Some(list) = list.as_ref().filter(|_| !all.iter().any(|i| is(&i))) {
                let before = popups();
                unsafe { list.Expand()? };
                opened = true;
                let end = Instant::now() + Duration::from_millis(1500);
                loop {
                    all = self.items(&e)?;
                    if all.is_empty() {
                        for w in popups().into_iter().filter(|w| !before.contains(w)) { all.extend(self.items(&unsafe { self.auto.ElementFromHandle(h(w)) }?)?) }
                    }
                    if !all.is_empty() || Instant::now() >= end { break }
                    std::thread::sleep(Duration::from_millis(50));
                }
            }
            let Some((_, hit)) = all.iter().find(is) else {
                return no(format!("{control} has no {}. It has: {}", quoted(option), all.iter().take(40).map(|i| quoted(&i.0)).collect::<Vec<_>>().join(", ")));
            };
            let entry = pattern::<IUIAutomationSelectionItemPattern>(hit, UIA_SelectionItemPatternId).ok_or_else(|| No::Failed(windows::Win32::Foundation::E_NOINTERFACE.into()))?;
            unsafe { entry.Select()? };
            if value.is_some() && shows()?.to_lowercase() != want { // some lists only mark the entry until it is pressed
                if let Some(go) = pattern::<IUIAutomationInvokePattern>(hit, UIA_InvokePatternId) { unsafe { go.Invoke()? } }
            }
            Ok(shows()?)
        };
        let now = pick();
        if let Some(list) = list.as_ref().filter(|_| opened) { let _ = unsafe { list.Collapse() }; } // choosing may have closed it already
        let now = now?;
        if value.is_some() && now.to_lowercase() != want { return no(format!("The app did not take it. {control} shows {}", quoted(&now))) }
        Ok(format!("Chose {option} in {control} of {name}"))
    }
}
/// One thing a control can do, or None.
fn pattern<T: Interface>(e: &IUIAutomationElement, id: UIA_PATTERN_ID) -> Option<T> {
    unsafe { e.GetCurrentPattern(id) }.ok()?.cast().ok()
}
