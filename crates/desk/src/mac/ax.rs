//! Asks apps about their controls through the accessibility of macOS, and has them do something with those.
//! Each question is a message to the app, and an app answers them one after the other. So a window is asked for in one message where macOS can do that.
use dive_types::Area;
use objc2_application_services::{AXCopyMultipleAttributeOptions, AXError, AXUIElement, AXValue, AXValueType};
use objc2_core_foundation::{CFArray, CFAttributedString, CFBoolean, CFDate, CFDictionary, CFNumber, CFRange, CFRetained, CFString, CFType, CFURL, CGPoint, CGRect, CGSize, ConcreteType};
use parking_lot::Mutex;
use std::ffi::c_void;
use std::ptr::NonNull;
use std::sync::LazyLock;

/// Why an app did not do something, by the number macOS has for it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fail(pub i32);
impl Fail {
    /// It did not answer in time. What it was asked for may still happen, as with a button that opens a dialog.
    pub const LATE: Fail = Fail(-25204);
    pub const GONE: Fail = Fail(-25202);
    pub const NOTHING: Fail = Fail(-25212);
    pub const REFUSED: Fail = Fail(-25200);
    /// What Chrome answers when it is asked to describe its pages. It does so all the same, two seconds later.
    pub const NOT_KNOWN: Fail = Fail(-25208);
    pub fn message(&self) -> String {
        match self.0 {
            -25211 => "macOS does not let Dive use other apps yet. It is allowed in System Settings, Privacy & Security, Accessibility",
            -25204 => "the app did not answer",
            -25202 => "it is not there any more",
            _ => "the app does not offer that",
        }.into()
    }
}
impl std::fmt::Display for Fail {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { f.write_str(&self.message()) }
}
fn done(e: AXError) -> Result<(), Fail> { if e == AXError::Success { Ok(()) } else { Err(Fail(e.0)) } }

pub fn string(s: &str) -> CFRetained<CFString> { CFString::from_str(s) }

unsafe extern "C" {
    fn _AXUIElementGetWindow(of: &AXUIElement, id: *mut u32) -> AXError;
    fn dlsym(from: *mut c_void, name: *const std::ffi::c_char) -> *mut c_void;
}
/// A function of macOS that has no header, or None where it is gone.
pub fn hidden(name: &std::ffi::CStr) -> Option<NonNull<c_void>> { NonNull::new(unsafe { dlsym(-2isize as *mut c_void, name.as_ptr()) }) }

/// A control, a window or a whole app.
#[derive(Clone, Debug)]
pub struct Part(pub CFRetained<AXUIElement>);
// SAFETY: it is only a name for something in another program, and it never changes.
unsafe impl Send for Part {}
unsafe impl Sync for Part {}
impl PartialEq for Part {
    fn eq(&self, other: &Self) -> bool { *self.0 == *other.0 }
}
impl Part {
    pub fn app(pid: i32) -> Self {
        // nobody waits longer than this for an app, whatever it is asked. The one for everything stands for all that have no time of their own
        static LIMIT: LazyLock<()> = LazyLock::new(|| unsafe { AXUIElement::new_system_wide().set_messaging_timeout(1.5); });
        *LIMIT;
        Self(unsafe { AXUIElement::new_application(pid) })
    }
    /// The same part, asked with this much patience.
    pub fn waits(self, seconds: f32) -> Self { unsafe { self.0.set_messaging_timeout(seconds) }; self }
    pub fn pid(&self) -> i32 {
        let mut pid = 0;
        unsafe { self.0.pid(NonNull::from(&mut pid)) };
        pid
    }
    /// The number of the window it is in, or that it is.
    pub fn window(&self) -> isize {
        let mut id = 0;
        unsafe { _AXUIElementGetWindow(&self.0, &mut id) };
        id as isize
    }
    pub fn ask(&self, what: &str) -> Result<CFRetained<CFType>, Fail> {
        let mut out: *const CFType = std::ptr::null();
        done(unsafe { self.0.copy_attribute_value(&string(what), NonNull::from(&mut out)) })?;
        // SAFETY: what is copied belongs to whoever asked.
        NonNull::new(out.cast_mut()).map(|p| unsafe { CFRetained::from_raw(p) }).ok_or(Fail::NOTHING)
    }
    pub fn get<T: ConcreteType>(&self, what: &str) -> Option<CFRetained<T>> { self.ask(what).ok()?.downcast().ok() }
    pub fn text(&self, what: &str) -> String { self.ask(what).map(|v| text(&v)).unwrap_or_default() }
    pub fn yes(&self, what: &str) -> bool { self.ask(what).is_ok_and(|v| yes(&v)) }
    pub fn number(&self, what: &str) -> Option<f64> { self.get::<CFNumber>(what)?.as_f64() }
    pub fn part(&self, what: &str) -> Option<Part> { self.get(what).map(Part) }
    pub fn parts(&self, what: &str) -> Vec<Part> { self.ask(what).map(|v| parts(&v)).unwrap_or_default() }
    pub fn role(&self) -> String { self.text("AXRole") }
    pub fn area(&self) -> Option<Area> { place(self.ask("AXPosition").ok()?.as_ref(), self.ask("AXSize").ok()?.as_ref()) }
    /// The answer to a question with something in it, such as the text of a range.
    pub fn with(&self, what: &str, of: &CFType) -> Result<CFRetained<CFType>, Fail> {
        let mut out: *const CFType = std::ptr::null();
        done(unsafe { self.0.copy_parameterized_attribute_value(&string(what), of, NonNull::from(&mut out)) })?;
        // SAFETY: as above.
        NonNull::new(out.cast_mut()).map(|p| unsafe { CFRetained::from_raw(p) }).ok_or(Fail::NOTHING)
    }
    pub fn can_set(&self, what: &str) -> bool {
        let mut can = 0;
        unsafe { self.0.is_attribute_settable(&string(what), NonNull::from(&mut can)) == AXError::Success && can != 0 }
    }
    pub fn set(&self, what: &str, to: &CFType) -> Result<(), Fail> { done(unsafe { self.0.set_attribute_value(&string(what), to) }) }
    pub fn switch(&self, what: &str, on: bool) -> Result<(), Fail> { self.set(what, CFBoolean::new(on)) }
    pub fn write(&self, what: &str, to: &str) -> Result<(), Fail> { self.set(what, &string(to)) }
    pub fn actions(&self) -> Vec<String> {
        let mut out: *const CFArray = std::ptr::null();
        if unsafe { self.0.copy_action_names(NonNull::from(&mut out)) } != AXError::Success { return vec![] }
        // SAFETY: as above, and it is documented as an array of texts.
        NonNull::new(out.cast_mut()).map(|p| unsafe { CFRetained::cast_unchecked::<CFArray<CFString>>(CFRetained::from_raw(p)) }.iter().map(|s| s.to_string()).collect()).unwrap_or_default()
    }
    pub fn act(&self, what: &str) -> Result<(), Fail> { done(unsafe { self.0.perform_action(&string(what)) }) }
    /// What of this app is at a point.
    pub fn at(&self, x: i32, y: i32) -> Result<Part, Fail> {
        let mut out: *const AXUIElement = std::ptr::null();
        done(unsafe { self.0.copy_element_at_position(x as f32, y as f32, NonNull::from(&mut out)) })?;
        // SAFETY: as above.
        NonNull::new(out.cast_mut()).map(|p| Part(unsafe { CFRetained::from_raw(p) })).ok_or(Fail::NOTHING)
    }
    pub fn up(&self) -> Option<Part> { self.part("AXParent") }
}

// --- what comes back ----------------------------------------------------------------

/// Any value in words: a number as people write it, on and off as 1 and 0.
pub fn text(v: &CFType) -> String {
    if let Some(s) = v.downcast_ref::<CFString>() { return s.to_string() }
    if let Some(n) = v.downcast_ref::<CFNumber>() { return n.as_f64().map(crate::text::g).unwrap_or_default() }
    if let Some(b) = v.downcast_ref::<CFBoolean>() { return if b.as_bool() { "1" } else { "0" }.into() }
    if let Some(a) = v.downcast_ref::<CFAttributedString>() { return a.string().map(|s| s.to_string()).unwrap_or_default() }
    if let Some(u) = v.downcast_ref::<CFURL>() { return u.string().to_string() }
    if let Some(d) = v.downcast_ref::<CFDate>() { return day(d.absolute_time() + 978_307_200.0) }
    String::new()
}
/// The date of a moment, in seconds since 1970, as 2026-03-09.
pub fn day(at: f64) -> String {
    // SAFETY: both structures belong to this call.
    unsafe {
        let (t, mut out) = (at as libc::time_t, std::mem::zeroed::<libc::tm>());
        libc::localtime_r(&t, &mut out);
        format!("{:04}-{:02}-{:02}", out.tm_year + 1900, out.tm_mon + 1, out.tm_mday)
    }
}
pub fn yes(v: &CFType) -> bool {
    v.downcast_ref::<CFBoolean>().map(CFBoolean::as_bool).or_else(|| v.downcast_ref::<CFNumber>().and_then(CFNumber::as_f64).map(|n| n != 0.0)).unwrap_or(false)
}
/// An array of controls.
pub fn parts(v: &CFType) -> Vec<Part> {
    let Some(a) = v.downcast_ref::<CFArray>() else { return vec![] };
    // SAFETY: arrays of this interface hold objects.
    let a = unsafe { &*std::ptr::from_ref(a).cast::<CFArray<CFType>>() };
    a.iter().filter_map(|e| e.downcast::<AXUIElement>().ok()).map(Part).collect()
}
fn shape<T: Default>(v: &CFType, kind: AXValueType) -> Option<T> {
    let mut out = T::default();
    // SAFETY: the type of the value was asked for before, and T is the structure for it.
    unsafe { v.downcast_ref::<AXValue>().filter(|v| v.r#type() == kind)?.value(kind, NonNull::from(&mut out).cast()) }.then_some(out)
}
pub fn place(at: &CFType, size: &CFType) -> Option<Area> {
    let (origin, size) = (shape::<CGPoint>(at, AXValueType::CGPoint)?, shape::<CGSize>(size, AXValueType::CGSize)?);
    // what a window has scrolled away can lie anywhere
    let fits = |v: f64| v.is_finite() && v.abs() < 1e8;
    [origin.x, origin.y, size.width, size.height].into_iter().all(fits).then(|| dive_mac::screens::area(CGRect { origin, size }))
}
pub fn range(v: &CFType) -> Option<(usize, usize)> { shape::<Range>(v, AXValueType::CFRange).map(|r| (r.0.location.max(0) as usize, r.0.length.max(0) as usize)) }
struct Range(CFRange);
impl Default for Range { fn default() -> Self { Self(CFRange { location: 0, length: 0 }) } }
pub fn a_range(from: usize, long: usize) -> Option<CFRetained<AXValue>> {
    let r = CFRange { location: from as isize, length: long as isize };
    unsafe { AXValue::new(AXValueType::CFRange, NonNull::from(&r).cast()) }
}
pub fn a_point(x: f64, y: f64) -> Option<CFRetained<AXValue>> { unsafe { AXValue::new(AXValueType::CGPoint, NonNull::from(&CGPoint { x, y }).cast()) } }
pub fn a_size(width: f64, height: f64) -> Option<CFRetained<AXValue>> { unsafe { AXValue::new(AXValueType::CGSize, NonNull::from(&CGSize { width, height }).cast()) } }

// --- a whole window ------------------------------------------------------------------

/// What is asked about every control, in this order.
const ASKED: [&str; 15] = ["AXRole", "AXSubrole", "AXTitle", "AXDescription", "AXValue", "AXPosition", "AXSize", "AXEnabled", "AXFocused", "AXSelected", "AXPlaceholderValue", "AXHelp", "AXModal", "AXIdentifier", "AXChildren"];
pub const SUBROLE: usize = 1;
pub const TITLE: usize = 2;
pub const ABOUT: usize = 3;
pub const VALUE: usize = 4;
pub const ENABLED: usize = 7;
pub const FOCUSED: usize = 8;
pub const SELECTED: usize = 9;
pub const HINT: usize = 10;
pub const HELP: usize = 11;
pub const MODAL: usize = 12;
pub const CALLED: usize = 13;
const KIDS: usize = 14;

/// One control as its app described it, at that moment.
pub struct Node {
    pub part: Part,
    pub deep: usize,
    pub role: String,
    values: [Option<CFRetained<CFType>>; ASKED.len()],
}
// SAFETY: what an app said does not change any more, and macOS counts who holds it for all threads.
unsafe impl Send for Node {}
impl Node {
    pub fn get(&self, what: usize) -> Option<&CFType> { self.values[what].as_deref() }
    pub fn text(&self, what: usize) -> String { self.get(what).map(text).unwrap_or_default() }
    pub fn yes(&self, what: usize) -> bool { self.get(what).is_some_and(yes) }
    pub fn area(&self) -> Option<Area> { place(self.get(5)?, self.get(6)?) }
}

type Whole = unsafe extern "C" fn(&AXUIElement, &CFArray, &CFDictionary, *mut *const CFType) -> AXError;
/// Lists longer than this are not read whole: of a table with thousands of rows only those in view are.
const LONG: i32 = 400;

struct Keys { asked: CFRetained<CFArray<CFString>>, names: Vec<CFRetained<CFString>>, value: CFRetained<CFString>, whole: Option<Whole> }
// SAFETY: these never change after they were made.
unsafe impl Send for Keys {}
unsafe impl Sync for Keys {}
static KEYS: LazyLock<Keys> = LazyLock::new(|| {
    let names: Vec<_> = ASKED.iter().map(|n| string(n)).collect();
    // SAFETY: this is what the function takes, as VoiceOver calls it.
    let whole = hidden(c"AXUIElementCopyHierarchy").map(|f| unsafe { std::mem::transmute::<NonNull<c_void>, Whole>(f) });
    Keys { asked: CFArray::from_retained_objects(&names), names, value: string("value"), whole }
});
/// The names that VoiceOver gives to these: which lists to follow, how long they may be, how deep they may lie.
fn how(deep: usize) -> CFRetained<CFDictionary<CFString, CFType>> {
    let follow = CFArray::from_retained_objects(&[string("AXChildren")]);
    let (long, deep) = (CFNumber::new_i32(LONG), CFNumber::new_i32(deep as i32));
    CFDictionary::from_slices(&[&*string("AXCHAA"), &*string("AXCHMAC"), &*string("AXCHMD")], &[AsRef::<CFType>::as_ref(&*follow), AsRef::<CFType>::as_ref(&*long), AsRef::<CFType>::as_ref(&*deep)])
}

/// Everything below a part, in its order, the part itself first. seconds: how long the app may take for it. most: how many controls. deepest: how deep they may lie.
/// `into` says whether what is inside of one is of use.
pub fn tree(top: &Part, seconds: f32, most: usize, deepest: usize, into: &dyn Fn(&Node) -> bool) -> Vec<Node> {
    let top = top.clone().waits(seconds);
    if let Some(whole) = KEYS.whole {
        let mut out: *const CFType = std::ptr::null();
        let begun = std::time::Instant::now();
        // SAFETY: the lists are typed only for this file.
        let e = unsafe { whole(&top.0, KEYS.asked.as_opaque(), how(deepest).as_opaque(), &mut out) };
        if let Some(all) = NonNull::new(out.cast_mut()).map(|p| unsafe { CFRetained::from_raw(p) }) && e == AXError::Success && let Ok(all) = all.downcast::<CFDictionary>() {
            // SAFETY: from each control to what it said, and that from each name to its value.
            let all = unsafe { CFRetained::cast_unchecked::<CFDictionary<CFType, CFType>>(all) };
            let mut nodes = vec![];
            unpack(&all, top.clone(), (0, deepest), most, into, &mut nodes);
            if !nodes.is_empty() { return nodes }
        }
        if e == AXError::CannotComplete || begun.elapsed().as_secs_f32() > seconds / 2.0 { return vec![] } // it is busy, and one question after the other would take far longer
    }
    let begun = std::time::Instant::now();
    let mut nodes = vec![];
    let mut next = vec![(top, 0usize)];
    while let Some((part, deep)) = next.pop() {
        if nodes.len() >= most || begun.elapsed().as_secs_f32() > seconds { break }
        let Some(n) = one(part, deep) else { continue };
        if deep < deepest && into(&n) { next.extend(n.get(KIDS).map(parts).unwrap_or_default().into_iter().take(LONG as usize).rev().map(|p| (p, deep + 1))) }
        nodes.push(n);
    }
    nodes
}
/// One control with all that is asked about them.
pub fn one(part: Part, deep: usize) -> Option<Node> {
    let mut out: *const CFArray = std::ptr::null();
    let e = unsafe { part.0.copy_multiple_attribute_values(KEYS.asked.as_opaque(), AXCopyMultipleAttributeOptions(0), NonNull::from(&mut out)) };
    // SAFETY: what is copied belongs to whoever asked, and it holds objects.
    let all = NonNull::new(out.cast_mut()).map(|p| unsafe { CFRetained::cast_unchecked::<CFArray<CFType>>(CFRetained::from_raw(p)) })?;
    if e != AXError::Success { return None }
    let is_error = |v: &CFType| v.downcast_ref::<AXValue>().is_some_and(|v| unsafe { v.r#type() } == AXValueType::AXError);
    let mut values = [const { None }; ASKED.len()];
    for (i, v) in all.iter().enumerate().take(ASKED.len()) { if !is_error(&v) { values[i] = Some(v) } }
    let role = values[0].as_deref().map(text)?;
    Some(Node { part, deep, role, values })
}
fn unpack(all: &CFDictionary<CFType, CFType>, part: Part, (deep, deepest): (usize, usize), most: usize, into: &dyn Fn(&Node) -> bool, nodes: &mut Vec<Node>) {
    if nodes.len() >= most { return }
    let dictionary = |v: CFRetained<CFType>| v.downcast::<CFDictionary>().ok().map(|d| unsafe { CFRetained::cast_unchecked::<CFDictionary<CFString, CFType>>(d) });
    let key: &CFType = part.0.as_ref();
    let Some(said) = all.get(key).and_then(dictionary) else { return };
    let mut values = [const { None }; ASKED.len()];
    for (v, name) in values.iter_mut().zip(&KEYS.names) { *v = said.get(name).and_then(dictionary).and_then(|d| d.get(&KEYS.value)) }
    let role = values[0].as_deref().map(text).unwrap_or_default();
    let node = Node { part, deep, role, values };
    let kids = if deep < deepest && into(&node) { node.get(KIDS).map(parts).unwrap_or_default() } else { vec![] };
    let at = nodes.len();
    nodes.push(node);
    if kids.len() >= LONG as usize { // cut off there, and what is in view may come after that
        for kid in in_view(&nodes[at].part) { for mut n in tree(&kid, 0.5, most.saturating_sub(nodes.len()), deepest.saturating_sub(deep + 1), into) { n.deep += deep + 1; nodes.push(n) } }
        return;
    }
    for kid in kids { unpack(all, kid, (deep + 1, deepest), most, into, nodes) }
}
/// What of a long list is in view.
fn in_view(part: &Part) -> Vec<Part> {
    ["AXVisibleRows", "AXVisibleChildren", "AXVisibleCells"].iter().map(|n| part.parts(n)).find(|p| !p.is_empty()).unwrap_or_default().into_iter().take(LONG as usize - 1).collect()
}

// --- windows -------------------------------------------------------------------------

/// The window with this number, as its app knows it. None: the app does not say, or is not allowed to be asked.
pub fn window(hwnd: isize) -> Option<Part> {
    static MET: Mutex<Vec<(isize, Part)>> = Mutex::new(vec![]);
    if hwnd == 0 { return None }
    let known = MET.lock().iter().find(|m| m.0 == hwnd).map(|m| m.1.clone());
    if let Some(p) = known && p.window() == hwnd { return Some(p) }
    MET.lock().retain(|m| m.0 != hwnd);
    let app = Part::app(dive_mac::windows::one(hwnd)?.pid);
    // those of another space are not in the first list, but the app may still name the one it works in
    let mut all = app.parts("AXWindows");
    for more in ["AXFocusedWindow", "AXMainWindow"] { all.extend(app.part(more)) }
    let found = all.iter().find(|w| w.window() == hwnd).cloned().or_else(|| all.iter().flat_map(|w| w.parts("AXSheets")).find(|s| s.window() == hwnd))?;
    let mut met = MET.lock();
    if met.len() > 100 { met.remove(0); }
    met.push((hwnd, found.clone()));
    Some(found)
}
/// Has an app describe itself that only does so for a program that asks for it: Chrome and all that is built from Chromium.
/// Only once for each: Chrome begins to count its two seconds anew whenever it is asked again, so that its pages would never come.
pub fn wake(pid: i32) {
    static AWAKE: Mutex<Vec<i32>> = Mutex::new(vec![]);
    if AWAKE.lock().contains(&pid) { return }
    let app = Part::app(pid);
    let done = ["AXManualAccessibility", "AXEnhancedUserInterface"].map(|name| app.switch(name, true));
    if done.iter().any(|d| matches!(d, Ok(()) | Err(Fail::NOT_KNOWN))) { let mut awake = AWAKE.lock(); if awake.len() > 100 { awake.remove(0); } awake.push(pid) }
}
