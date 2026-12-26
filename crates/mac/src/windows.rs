//! The windows of all programs, by the number the window server gives them. That number is what Dive calls hwnd.
use dive_types::Area;
use objc2_core_foundation::{CFArray, CFBoolean, CFDictionary, CFNumber, CFRetained, CFString, CFType, CGRect};
use objc2_core_graphics::{CGRectMakeWithDictionaryRepresentation, CGWindowListCopyWindowInfo, CGWindowListCreateDescriptionFromArray, CGWindowListOption, kCGNullWindowID, kCGWindowAlpha, kCGWindowBounds, kCGWindowIsOnscreen, kCGWindowLayer, kCGWindowName, kCGWindowNumber, kCGWindowOwnerName, kCGWindowOwnerPID};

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
fn all_of(how: CGWindowListOption) -> Vec<Win> { CGWindowListCopyWindowInfo(how, kCGNullWindowID).map(read).unwrap_or_default() }
fn read(list: CFRetained<CFArray>) -> Vec<Win> {
    // SAFETY: macOS documents it as an array of dictionaries whose keys are strings.
    let list = unsafe { CFRetained::cast_unchecked::<CFArray<CFDictionary<CFString, CFType>>>(list) };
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
/// The window with this number, wherever it is. Asks for this one only.
pub fn one(id: isize) -> Option<Win> {
    let mut number = id as usize as *const std::ffi::c_void;
    // SAFETY: this list holds the bare numbers and no objects, so there is nothing to keep or to let go.
    let list = unsafe { CFArray::new(None, &raw mut number, 1, std::ptr::null()) }?;
    read(unsafe { CGWindowListCreateDescriptionFromArray(Some(&list)) }?).pop()
}
/// The program that has the keyboard, by its number. It is asked from the window server, so it needs no main thread and is never late. 0: none.
pub fn active() -> i32 {
    #[repr(C)]
    #[derive(Default)]
    struct Serial(u32, u32);
    #[link(name = "ApplicationServices", kind = "framework")]
    unsafe extern "C" {
        fn GetFrontProcess(to: *mut Serial) -> i16;
        fn GetProcessPID(of: *const Serial, to: *mut i32) -> i32;
    }
    let (mut serial, mut pid) = (Serial::default(), 0);
    // SAFETY: both write into what lives here. NSWorkspace would say the same, but only while a main loop runs.
    unsafe { if GetFrontProcess(&mut serial) == 0 { GetProcessPID(&serial, &mut pid); } }
    pid
}
