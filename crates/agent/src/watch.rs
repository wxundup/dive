//! Windows tells when another window comes to the front, a title changes or the cursor goes somewhere else, so nobody has to look again and again.
use std::cell::Cell;
use std::marker::PhantomData;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent};
use windows::Win32::UI::WindowsAndMessaging::*;

thread_local! { static CHANGED: Cell<bool> = const { Cell::new(false) }; }

/// Hooks of the thread that made it: Windows delivers what happened while that thread waits in `wait`.
pub struct Windows {
    hooks: Vec<HWINEVENTHOOK>,
    _here: PhantomData<*const ()>,
}
unsafe extern "system" fn heard(_: HWINEVENTHOOK, event: u32, _: HWND, object: i32, _: i32, _: u32, _: u32) {
    // titles: only those of windows, not of every control in them
    if event != EVENT_OBJECT_NAMECHANGE || object == OBJID_WINDOW.0 { CHANGED.set(true) }
}
impl Windows {
    pub fn new() -> Self {
        CHANGED.set(false);
        let hook = |event: u32| unsafe { SetWinEventHook(event, event, None, Some(heard), 0, 0, WINEVENT_OUTOFCONTEXT) };
        Self { hooks: [EVENT_SYSTEM_FOREGROUND, EVENT_OBJECT_NAMECHANGE, EVENT_OBJECT_FOCUS].map(hook).into_iter().filter(|h| !h.is_invalid()).collect(), _here: PhantomData }
    }
}
impl Default for Windows {
    fn default() -> Self { Self::new() }
}
impl crate::pc::Watch for Windows {
    fn wait(&self, seconds: f64) {
        let end = Instant::now() + Duration::from_secs_f64(seconds.max(0.0));
        loop {
            let mut m = MSG::default();
            unsafe {
                while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() { DispatchMessageW(&m); }
            }
            let left = end.saturating_duration_since(Instant::now());
            if CHANGED.take() || left.is_zero() { return }
            unsafe { MsgWaitForMultipleObjectsEx(None, (left.as_micros() as u32).div_ceil(1000), QS_ALLINPUT, MWMO_INPUTAVAILABLE); }
        }
    }
}
impl Drop for Windows {
    fn drop(&mut self) {
        for h in &self.hooks { unsafe { let _ = UnhookWinEvent(*h); } }
    }
}
