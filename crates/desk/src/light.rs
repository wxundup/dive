//! The screen stays on while Dive works or watches something. Once it goes off, browsers and the apps that are built from one (Discord, Slack, Teams) take all their
//! windows for hidden: they paint nothing, list no controls, and keep saying what they showed before.
use crate::hands;
use parking_lot::Mutex;
use std::sync::LazyLock;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::*;
use windows::Win32::System::Power::*;
use windows::Win32::System::SystemServices::GUID_CONSOLE_DISPLAY_STATE;
use windows::Win32::System::Threading::{POWER_REQUEST_CONTEXT_SIMPLE_STRING, REASON_CONTEXT, REASON_CONTEXT_0};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::DEVICE_NOTIFY_CALLBACK;
use windows::core::PWSTR;

static LIT: AtomicBool = AtomicBool::new(true);
static TOLD: AtomicBool = AtomicBool::new(false);

unsafe extern "system" fn told(_: *const core::ffi::c_void, _: u32, setting: *const core::ffi::c_void) -> u32 {
    // SAFETY: Windows passes this structure for the setting that was asked for.
    unsafe {
        let s = setting as *const POWERBROADCAST_SETTING;
        if !s.is_null() && (*s).DataLength >= 1 { LIT.store((*s).Data[0] != 0, SeqCst) } // 0 off, 1 on, 2 dimmed
    }
    TOLD.store(true, SeqCst);
    0
}
/// Whether the screen is on. Windows tells of each change, so this looks nowhere.
pub fn on() -> bool {
    static ASKED: LazyLock<()> = LazyLock::new(|| unsafe {
        let mut to = DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS { Callback: Some(told), Context: std::ptr::null_mut() };
        let mut handle = std::ptr::null_mut();
        let _ = PowerSettingRegisterNotification(&GUID_CONSOLE_DISPLAY_STATE, DEVICE_NOTIFY_CALLBACK, HANDLE(&raw mut to as _), &mut handle);
        let begun = Instant::now(); // it tells the state of now a moment later
        while !TOLD.load(SeqCst) && begun.elapsed() < Duration::from_millis(300) { std::thread::sleep(Duration::from_millis(2)) }
    });
    *ASKED;
    LIT.load(SeqCst)
}
/// Turns it on, as a touch of the mouse does. True: it was off, and pages need a moment to come back.
pub fn wake() -> bool {
    if on() { return false }
    let nudge = |dx| INPUT { r#type: INPUT_MOUSE, Anonymous: INPUT_0 { mi: MOUSEINPUT { dx, dwFlags: MOUSEEVENTF_MOVE, ..Default::default() } } };
    unsafe { SendInput(&[nudge(1), nudge(-1)], size_of::<INPUT>() as i32) };
    let begun = Instant::now();
    while !on() && begun.elapsed() < Duration::from_secs(3) { std::thread::sleep(Duration::from_millis(20)) }
    std::thread::sleep(Duration::from_millis(500));
    hands::not_theirs(); // nobody is there because of that
    true
}

struct Asked(HANDLE);
unsafe impl Send for Asked {}
/// How many need it now, and what Windows was asked for.
static KEPT: Mutex<(usize, Option<Asked>)> = Mutex::new((0, None));
/// The screen stays on and the PC awake for as long as this lives.
pub struct Keep(());
impl Keep {
    pub fn on() -> Self {
        let mut kept = KEPT.lock();
        kept.0 += 1;
        if kept.0 == 1 {
            let mut why: Vec<u16> = "Dive is working or watching something for you\0".encode_utf16().collect();
            let because = REASON_CONTEXT { Version: 0, Flags: POWER_REQUEST_CONTEXT_SIMPLE_STRING, Reason: REASON_CONTEXT_0 { SimpleReasonString: PWSTR(why.as_mut_ptr()) } };
            unsafe {
                if kept.1.is_none() { kept.1 = PowerCreateRequest(&because).ok().map(Asked) }
                if let Some(a) = &kept.1 { for what in [PowerRequestDisplayRequired, PowerRequestSystemRequired] { let _ = PowerSetRequest(a.0, what); } }
            }
        }
        Self(())
    }
}
impl Drop for Keep {
    fn drop(&mut self) {
        let mut kept = KEPT.lock();
        kept.0 -= 1;
        if kept.0 == 0 && let Some(a) = &kept.1 { for what in [PowerRequestDisplayRequired, PowerRequestSystemRequired] { unsafe { let _ = PowerClearRequest(a.0, what); } } }
    }
}
