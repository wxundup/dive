//! What the user has allowed in System Settings, Privacy & Security. Dive needs three things: Accessibility to read and work apps, Screen Recording to see them, and the microphone.
use objc2_app_kit::NSWorkspace;
use objc2_application_services::{AXIsProcessTrusted, AXIsProcessTrustedWithOptions, kAXTrustedCheckOptionPrompt};
use objc2_avf_audio::{AVAudioApplication, AVAudioApplicationRecordPermission};
use objc2_core_foundation::{CFBoolean, CFDictionary};
use objc2_core_graphics::{CGPreflightScreenCaptureAccess, CGRequestScreenCaptureAccess};
use objc2_foundation::{NSString, NSURL};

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

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum What { Control, Screen, Microphone }
/// Opens the page of the settings where they switch it on.
pub fn open_settings(what: What) {
    let page = match what { What::Control => "Privacy_Accessibility", What::Screen => "Privacy_ScreenCapture", What::Microphone => "Privacy_Microphone" };
    let url = NSString::from_str(&format!("x-apple.systempreferences:com.apple.preference.security?{page}"));
    if let Some(url) = NSURL::URLWithString(&url) { NSWorkspace::sharedWorkspace().openURL(&url); }
}
