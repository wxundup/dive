//! What a Mac needs so that the models open side by side.
#![cfg(target_os = "macos")]
use std::ffi::{CStr, CString, c_char};

use dive_ears as _; // it brings the function

unsafe extern "C" { fn dirname(path: *const c_char) -> *const c_char; }
fn folder(path: &str) -> *const c_char { unsafe { dirname(CString::new(path).unwrap().as_ptr()) } }
fn text(p: *const c_char) -> String { unsafe { CStr::from_ptr(p) }.to_str().unwrap().into() }

#[test]
fn a_folder_that_was_asked_for_stays_when_another_thread_asks_too() {
    let mine = folder("/models/one/encoder.onnx");
    std::thread::spawn(|| assert_eq!(text(folder("/models/another/decoder.onnx")), "/models/another")).join().unwrap();
    assert_eq!(text(mine), "/models/one");
    for (path, want) in [("/a", "/"), ("/", "/"), ("a", "."), ("", "."), ("a/b/", "a"), ("/Users/Zoë 田/x", "/Users/Zoë 田")] { assert_eq!(text(folder(path)), want, "{path}") }
}
