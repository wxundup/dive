//! What the ears need from a Mac.
use std::path::Path;

/// Names are kept whole here.
pub const LONGEST: usize = usize::MAX;
pub const KIND: &str = "";

/// Asks for the microphone the first time, which is when macOS shows its question, and waits for the answer.
pub fn blocked() -> bool { !dive_mac::allowed::ask_microphone() }
/// Every folder is found here, whatever its name.
pub fn any_path() {}
/// The folder of a file, in place of the function of macOS with this name. onnxruntime asks for it to find the weights beside a model, and macOS keeps the answer in one place for
/// all threads: of the models that open side by side, one looked for its weights in a mix of two folders in up to one of ten starts, and Dive stayed deaf. Here each thread has its own.
#[unsafe(no_mangle)]
unsafe extern "C" fn dirname(path: *const std::ffi::c_char) -> *const std::ffi::c_char {
    use std::os::unix::ffi::{OsStrExt, OsStringExt};
    thread_local! { static ANSWER: std::cell::RefCell<std::ffi::CString> = std::cell::RefCell::default() }
    // SAFETY: C gives a text that ends, or nothing.
    let path = if path.is_null() { &[] } else { unsafe { std::ffi::CStr::from_ptr(path) }.to_bytes() };
    let folder = match Path::new(std::ffi::OsStr::from_bytes(path)).parent() {
        Some(p) if !p.as_os_str().is_empty() => p,
        None if !path.is_empty() => Path::new("/"),
        _ => Path::new("."),
    };
    let folder = std::ffi::CString::new(folder.as_os_str().to_owned().into_vec()).unwrap_or_default();
    ANSWER.with(|a| { a.replace(folder); a.borrow().as_ptr() })
}
/// What this processor is and can do.
pub fn processor() -> String { [c"machdep.cpu.brand_string", c"hw.optional.arm.caps", c"machdep.cpu.features", c"machdep.cpu.leaf7_features"].map(|n| ask(n).iter().map(|b| format!("{b:02x}")).collect::<String>()).join(" ") }
/// Free space on the disk of a folder, in bytes.
pub fn free(folder: &Path) -> u64 {
    use std::os::unix::ffi::OsStrExt;
    let Ok(path) = std::ffi::CString::new(folder.as_os_str().as_bytes()) else { return 0 };
    let mut about: libc::statvfs = unsafe { std::mem::zeroed() };
    if unsafe { libc::statvfs(path.as_ptr(), &mut about) } != 0 { return 0 }
    about.f_bavail as u64 * about.f_frsize as u64
}
/// The memory of this Mac in GB.
pub fn memory() -> f64 { ask(c"hw.memsize").try_into().map_or(0.0, |b| u64::from_le_bytes(b) as f64 / 1_073_741_824.0) }
/// macOS takes the room of mapped files by itself as soon as somebody else needs it.
pub fn give_back(_: &[String]) {}

fn ask(name: &std::ffi::CStr) -> Vec<u8> {
    let (mut out, mut long) = (vec![0u8; 512], 512);
    if unsafe { libc::sysctlbyname(name.as_ptr(), out.as_mut_ptr().cast(), &mut long, std::ptr::null_mut(), 0) } != 0 { return vec![] }
    out.truncate(long);
    out
}
