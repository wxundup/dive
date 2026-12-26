//! Who records or plays right now. CoreAudio keeps a list of the programs that use sound, and says of each whether it listens and whether it plays.
use std::ffi::c_void;
use std::ptr::NonNull;

use objc2_core_audio::*;
use objc2_core_foundation::{CFRetained, CFString};

fn address(what: AudioObjectPropertySelector) -> AudioObjectPropertyAddress {
    AudioObjectPropertyAddress { mSelector: what, mScope: kAudioObjectPropertyScopeGlobal, mElement: kAudioObjectPropertyElementMain }
}
fn get<T: Default>(of: AudioObjectID, what: AudioObjectPropertySelector) -> Option<T> {
    let (mut out, mut long, at) = (T::default(), size_of::<T>() as u32, address(what));
    // SAFETY: the buffer is as long as said, and both live until the call is over.
    let done = unsafe { AudioObjectGetPropertyData(of, NonNull::from(&at), 0, std::ptr::null(), NonNull::from(&mut long), NonNull::from(&mut out).cast()) };
    (done == 0 && long as usize == size_of::<T>()).then_some(out)
}
/// Every program that uses sound, as CoreAudio counts them.
fn programs() -> Vec<AudioObjectID> {
    let (all, at) = (kAudioObjectSystemObject as AudioObjectID, address(kAudioHardwarePropertyProcessObjectList));
    let mut long = 0u32;
    // SAFETY: as above.
    if unsafe { AudioObjectGetPropertyDataSize(all, NonNull::from(&at), 0, std::ptr::null(), NonNull::from(&mut long)) } != 0 { return vec![] }
    let mut ids = vec![0 as AudioObjectID; long as usize / size_of::<AudioObjectID>()];
    let Some(to) = NonNull::new(ids.as_mut_ptr().cast::<c_void>()).filter(|_| !ids.is_empty()) else { return vec![] };
    if unsafe { AudioObjectGetPropertyData(all, NonNull::from(&at), 0, std::ptr::null(), NonNull::from(&mut long), to) } != 0 { return vec![] }
    ids.truncate(long as usize / size_of::<AudioObjectID>());
    ids.retain(|id| get::<i32>(*id, kAudioProcessPropertyPID) != Some(std::process::id() as i32));
    ids
}
/// Never Dive itself, and nothing of macOS that always listens, such as the one that waits for "Siri".
pub fn recording() -> Vec<String> {
    programs().into_iter().filter(|id| get::<u32>(*id, kAudioProcessPropertyIsRunningInput) == Some(1)).filter_map(|id| {
        let name = get::<usize>(id, kAudioProcessPropertyBundleID).and_then(|p| NonNull::new(p as *mut CFString))?;
        // SAFETY: CoreAudio hands this string over, so it is ours to release.
        Some(unsafe { CFRetained::from_raw(name) }.to_string())
    }).filter(|name| counts(name)).collect()
}
/// Whether another program plays something now.
pub fn playing() -> bool { programs().into_iter().any(|id| get::<u32>(id, kAudioProcessPropertyIsRunningOutput) == Some(1)) }
fn counts(name: &str) -> bool {
    let name = name.to_lowercase();
    !name.is_empty() && !name.contains("dive") && (!name.starts_with("com.apple.") || ["facetime", "avconferenced", "voicememos", "quicktime", "garageband", "logic"].iter().any(|n| name.contains(n)))
}

#[cfg(test)]
mod tests {
    #[test]
    fn what_always_listens_is_no_call() {
        for (name, is) in [("us.zoom.xos", true), ("com.apple.FaceTime", true), ("com.apple.CoreSpeech", false), ("com.apple.SiriNCService", false), ("com.hnc.Discord", true), ("", false)] { assert_eq!(super::counts(name), is, "{name}") }
        let _ = super::recording(); // whatever it finds on this Mac, it comes back
    }
}
