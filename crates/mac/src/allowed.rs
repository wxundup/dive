//! What the user has allowed in System Settings, Privacy & Security. Dive needs three things: Accessibility to read and work apps, Screen Recording to see them, and the microphone.
use objc2_app_kit::NSWorkspace;
use objc2_application_services::{AXIsProcessTrusted, AXIsProcessTrustedWithOptions, kAXTrustedCheckOptionPrompt};
use objc2_avf_audio::{AVAudioApplication, AVAudioApplicationRecordPermission};
use objc2_core_foundation::{CFBoolean, CFDictionary};
use objc2_core_graphics::{CGPreflightScreenCaptureAccess, CGRequestScreenCaptureAccess};
use objc2_foundation::{NSBundle, NSString, NSURL};
use std::process::{Command, Stdio};

/// Whether Dive may read the controls of other apps, press them, type and hear the talk key.
pub fn control() -> bool { unsafe { AXIsProcessTrusted() } }
/// Whether it may see other apps. macOS tells a program only when it starts, so after a yes Dive has to start anew.
pub fn screen() -> bool { CGPreflightScreenCaptureAccess() }

/// macOS asks them, once. From the second time on it says nothing, and they have to be sent to the settings.
pub fn ask_control() -> bool {
    unsafe {
        let how = CFDictionary::from_slices(&[kAXTrustedCheckOptionPrompt], &[CFBoolean::new(true)]);
        AXIsProcessTrustedWithOptions(Some(how.as_opaque()))
    }
}
pub fn ask_screen() -> bool { CGRequestScreenCaptureAccess() }

/// None: they have not been asked yet.
pub fn microphone() -> Option<bool> {
    match unsafe { AVAudioApplication::sharedInstance().recordPermission() } {
        AVAudioApplicationRecordPermission::Granted => Some(true),
        AVAudioApplicationRecordPermission::Denied => Some(false),
        _ => None,
    }
}
/// macOS asks them, once, and this waits for what they say. Afterwards it answers at once.
pub fn ask_microphone() -> bool {
    if let Some(said) = microphone() { return said }
    let (tell, told) = std::sync::mpsc::channel();
    let answer = block2::RcBlock::new(move |yes: objc2::runtime::Bool| { let _ = tell.send(yes.as_bool()); });
    unsafe { AVAudioApplication::requestRecordPermissionWithCompletionHandler(&answer) };
    told.recv().unwrap_or(false)
}

/// What macOS tells this build from any other by: the hash of its signature. None when it has no signature.
pub fn build() -> Option<String> {
    unsafe extern "C" { fn csops(pid: libc::pid_t, what: u32, to: *mut libc::c_void, size: usize) -> libc::c_int; }
    const HASH: u32 = 5;
    let mut hash = [0u8; 20];
    // SAFETY: it writes no more than the size it is told, and 0 is this program.
    let there = unsafe { csops(0, HASH, hash.as_mut_ptr().cast(), hash.len()) } == 0;
    there.then(|| hash.iter().map(|b| format!("{b:02x}")).collect())
}
/// Takes Dive out of one list of the settings, so that macOS makes a fresh entry when it is asked the next time.
pub fn forget(what: What) {
    const OURS: &str = "com.wxundup.dive";
    // a test, or Dive built by hand, must not take away what the app was allowed
    if NSBundle::mainBundle().bundleIdentifier().is_none_or(|b| b.to_string() != OURS) { return }
    let list = match what { What::Control => "Accessibility", What::Screen => "ScreenCapture", What::Microphone => "Microphone" };
    let _ = Command::new("/usr/bin/tccutil").args(["reset", list, OURS]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status();
}
/// Whether Dive will see other apps once it has started anew. Only a new program is told, so one is started that says it and ends.
pub fn screen_after_restart() -> bool {
    let me = std::env::current_exe().and_then(|me| Command::new(me).arg(SAYS_SCREEN).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status());
    me.is_ok_and(|s| s.success())
}
/// What that program is started with.
pub const SAYS_SCREEN: &str = "--sees";

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum What { Control, Screen, Microphone }
/// Opens the page of the settings where they switch it on.
pub fn open_settings(what: What) {
    let page = match what { What::Control => "Privacy_Accessibility", What::Screen => "Privacy_ScreenCapture", What::Microphone => "Privacy_Microphone" };
    let url = NSString::from_str(&format!("x-apple.systempreferences:com.apple.preference.security?{page}"));
    if let Some(url) = NSURL::URLWithString(&url) { NSWorkspace::sharedWorkspace().openURL(&url); }
}
