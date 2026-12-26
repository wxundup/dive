//! The screen stays on while Dive works or watches something. Once it goes off, browsers and the apps that are built from one (Discord, Slack, Teams) take all their
//! windows for hidden, and there is nothing left to see.
use crate::hands;
use objc2_core_foundation::CFString;
use objc2_core_graphics::{CGDisplayIsAsleep, CGMainDisplayID};
use parking_lot::Mutex;
use std::time::{Duration, Instant};

#[link(name = "IOKit", kind = "framework")]
unsafe extern "C" {
    fn IOPMAssertionCreateWithName(kind: &CFString, level: u32, why: &CFString, id: *mut u32) -> i32;
    fn IOPMAssertionDeclareUserActivity(why: &CFString, kind: u32, id: *mut u32) -> i32;
    fn IOPMAssertionRelease(id: u32) -> i32;
}
/// Whether the screen is on.
pub fn on() -> bool { !CGDisplayIsAsleep(CGMainDisplayID()) }
/// Turns it on, as a touch of the mouse does. True: it was off, and pages need a moment to come back.
pub fn wake() -> bool {
    if on() { return false }
    let mut id = 0;
    // SAFETY: the texts live as long as the call, and it writes the number of what it made.
    if unsafe { IOPMAssertionDeclareUserActivity(&CFString::from_static_str("Dive works for you"), 0, &mut id) } != 0 { return false }
    let begun = Instant::now();
    while !on() && begun.elapsed() < Duration::from_secs(3) { std::thread::sleep(Duration::from_millis(20)) }
    std::thread::sleep(Duration::from_millis(500));
    hands::not_theirs(); // nobody is there because of that
    true
}

/// How many need it now, and what macOS was asked for.
static KEPT: Mutex<(usize, Option<u32>)> = Mutex::new((0, None));
/// The screen stays on and the Mac awake for as long as this lives.
pub struct Keep(());
impl Keep {
    pub fn on() -> Self {
        let mut kept = KEPT.lock();
        kept.0 += 1;
        if kept.1.is_none() {
            let mut id = 0;
            // SAFETY: as above.
            let done = unsafe { IOPMAssertionCreateWithName(&CFString::from_static_str("PreventUserIdleDisplaySleep"), 255, &CFString::from_static_str("Dive is working or watching something for you"), &mut id) };
            kept.1 = (done == 0).then_some(id);
        }
        Self(())
    }
}
impl Drop for Keep {
    fn drop(&mut self) {
        let mut kept = KEPT.lock();
        kept.0 -= 1;
        if kept.0 == 0 && let Some(id) = kept.1.take() { unsafe { IOPMAssertionRelease(id) }; }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// How many times macOS is asked by this program to keep the screen on.
    fn asked() -> usize {
        let said = String::from_utf8_lossy(&std::process::Command::new("/usr/bin/pmset").args(["-g", "assertions"]).output().unwrap().stdout).into_owned();
        said.lines().filter(|l| l.contains(&format!("pid {}(", std::process::id())) && l.contains("PreventUserIdleDisplaySleep")).count()
    }
    #[test]
    fn the_screen_is_kept_on_once_for_all_who_need_it() {
        assert_eq!(asked(), 0);
        let (one, two) = (Keep::on(), Keep::on());
        assert_eq!(asked(), 1);
        drop(one);
        assert_eq!(asked(), 1);
        drop(two);
        assert_eq!(asked(), 0);
    }
}
