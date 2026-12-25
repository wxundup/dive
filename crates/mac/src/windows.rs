//! The windows of all programs, by the number the window server gives them. That number is what Dive calls hwnd.
use dive_types::Area;
use objc2_core_foundation::{CFBoolean, CFDictionary, CFNumber, CFRetained, CFString, CFType, CGRect};
use objc2_core_graphics::{CGRectMakeWithDictionaryRepresentation, CGWindowListCopyWindowInfo, CGWindowListOption, kCGNullWindowID, kCGWindowAlpha, kCGWindowBounds, kCGWindowIsOnscreen, kCGWindowLayer, kCGWindowName, kCGWindowNumber, kCGWindowOwnerName, kCGWindowOwnerPID};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Win {
    pub id: isize,
    pub pid: i32,
    /// the name of the program, as macOS shows it: "Safari"
    pub app: String,
    /// empty without the permission to record the screen
    pub title: String,
    pub area: Area,
    /// 0 for those people work in. Menus, the Dock and what floats above everything have higher ones
    pub layer: i32,
    pub alpha: f64,
    /// false when it is minimised, hidden or on another space
    pub shown: bool,
}
fn all_of(how: CGWindowListOption) -> Vec<Win> {
    let Some(list) = CGWindowListCopyWindowInfo(how, kCGNullWindowID) else { return vec![] };
    // SAFETY: macOS documents it as an array of dictionaries whose keys are strings.
    let list = unsafe { CFRetained::cast_unchecked::<objc2_core_foundation::CFArray<CFDictionary<CFString, CFType>>>(list) };
    list.iter().filter_map(|w| {
        // SAFETY: these are constants of the framework.
        let get = |k: &CFString| w.get(k);
        let number = |k: &CFString| get(k).and_then(|v| v.downcast_ref::<CFNumber>().and_then(CFNumber::as_f64));
        let text = |k: &CFString| get(k).and_then(|v| v.downcast_ref::<CFString>().map(ToString::to_string)).unwrap_or_default();
        unsafe {
            let mut r = CGRect::default();
            let bounds = get(kCGWindowBounds)?;
            CGRectMakeWithDictionaryRepresentation(bounds.downcast_ref::<CFDictionary>(), &mut r);
            Some(Win {
                id: number(kCGWindowNumber)? as isize, pid: number(kCGWindowOwnerPID)? as i32, app: text(kCGWindowOwnerName), title: text(kCGWindowName), area: crate::screens::area(r),
                layer: number(kCGWindowLayer).unwrap_or(0.0) as i32, alpha: number(kCGWindowAlpha).unwrap_or(1.0),
                shown: get(kCGWindowIsOnscreen).and_then(|v| v.downcast_ref::<CFBoolean>().map(CFBoolean::as_bool)).unwrap_or(false),
            })
        }
    }).collect()
}
/// Those that can be seen now, the frontmost first.
pub fn shown() -> Vec<Win> { all_of(CGWindowListOption::OptionOnScreenOnly | CGWindowListOption::ExcludeDesktopElements) }
/// Every window there is, also hidden ones and those on other spaces.
pub fn all() -> Vec<Win> { all_of(CGWindowListOption::OptionAll | CGWindowListOption::ExcludeDesktopElements) }
pub fn one(id: isize) -> Option<Win> {
    let list = CGWindowListOption::OptionIncludingWindow;
    let Some(all) = CGWindowListCopyWindowInfo(list, id as u32) else { return None };
    (all.count() > 0).then(|| self::all().into_iter().find(|w| w.id == id))?
}
