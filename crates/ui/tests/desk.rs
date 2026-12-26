//! Copying, pasting and input methods in the real window. That needs a clipboard and the keyboard, and those of the user are left alone:
//! the test starts itself once more on a desktop of its own that nobody sees, which has its own clipboard and its own focus.
#![cfg(windows)]
mod common;
use common::settings;
use dive_types::{Value, json};
use dive_ui::{Options, Ui};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::*;
use windows::Win32::System::Console::*;
use windows::Win32::System::DataExchange::*;
use windows::Win32::System::Memory::*;
use windows::Win32::System::StationsAndDesktops::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Input::Ime::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{PCWSTR, PWSTR, w};

const TEXT: u32 = 13;
fn name_of(station: HWINSTA) -> String {
    let (mut b, mut n) = ([0u16; 128], 0);
    unsafe { GetUserObjectInformationW(HANDLE(station.0), UOI_NAME, Some(b.as_mut_ptr().cast()), 256, Some(&mut n)) }.expect("its name");
    String::from_utf16_lossy(&b[..(n as usize / 2).saturating_sub(1)])
}
#[test]
fn clipboard_and_input_method() {
    unsafe {
        let was = GetProcessWindowStation().unwrap();
        let Ok(own) = CreateWindowStationW(PCWSTR::null(), 0, 0x37f, None) else { return eprintln!("no desktop of its own here, the clipboard was not checked") };
        SetProcessWindowStation(own).unwrap();
        let desk = CreateDesktopW(w!("dive"), None, None, Default::default(), 0x1000_0000, None);
        SetProcessWindowStation(was).unwrap();
        desk.unwrap();
        let wide = |s: String| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
        let mut at = wide(format!("{}\\dive", name_of(own)));
        let mut line = wide(format!("\"{}\" on_its_own_desktop --exact --ignored --nocapture", std::env::current_exe().unwrap().display()));
        let out = |h| GetStdHandle(h).unwrap_or_default();
        let how = STARTUPINFOW { cb: size_of::<STARTUPINFOW>() as u32, lpDesktop: PWSTR(at.as_mut_ptr()), dwFlags: STARTF_USESTDHANDLES, hStdOutput: out(STD_OUTPUT_HANDLE), hStdError: out(STD_ERROR_HANDLE), ..Default::default() };
        let mut p = PROCESS_INFORMATION::default();
        CreateProcessW(None, Some(PWSTR(line.as_mut_ptr())), None, None, true, CREATE_NO_WINDOW, None, None, &how, &mut p).unwrap();
        let done = WaitForSingleObject(p.hProcess, 60_000) == WAIT_OBJECT_0;
        let mut code = 1;
        if done { GetExitCodeProcess(p.hProcess, &mut code).unwrap() } else { let _ = TerminateProcess(p.hProcess, 1); }
        assert!(done && code == 0, "it failed there with {code:#x}, see above");
    }
}
fn until(what: &str, mut f: impl FnMut() -> bool) {
    let t = Instant::now();
    while !f() {
        assert!(t.elapsed() < Duration::from_secs(10), "waited for {what}");
        std::thread::sleep(Duration::from_millis(5));
    }
}
fn clipboard(new: Option<&str>) -> String {
    let mut s = String::new();
    until("the clipboard", || unsafe { OpenClipboard(None) }.is_ok());
    unsafe {
        if let Some(new) = new {
            EmptyClipboard().unwrap();
            let b: Vec<u16> = new.encode_utf16().chain([0]).collect();
            let m = GlobalAlloc(GMEM_MOVEABLE, b.len() * 2).unwrap();
            std::ptr::copy_nonoverlapping(b.as_ptr(), GlobalLock(m).cast(), b.len());
            let _ = GlobalUnlock(m);
            SetClipboardData(TEXT, Some(HANDLE(m.0))).unwrap();
        } else if let Ok(h) = GetClipboardData(TEXT) {
            let from = GlobalLock(HGLOBAL(h.0)).cast::<u16>();
            s = PCWSTR(from).to_string().unwrap();
            let _ = GlobalUnlock(HGLOBAL(h.0));
        }
        CloseClipboard().unwrap();
    }
    s
}
/// Whether the window lets an input method help now. Only its own thread is told that.
static HELPED: Mutex<Option<bool>> = Mutex::new(None);
const ASK: u32 = WM_APP + 77;
extern "system" fn on_its_thread(code: i32, wp: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        let m = &*(l.0 as *const MSG);
        if code >= 0 && wp.0 == PM_REMOVE.0 as usize && m.message == ASK {
            let c = ImmGetContext(m.hwnd);
            *HELPED.lock().unwrap() = Some(!c.is_invalid());
            let _ = ImmReleaseContext(m.hwnd, c);
        }
        CallNextHookEx(None, code, wp, l)
    }
}
#[test]
#[ignore = "started by the test above"]
fn on_its_own_desktop() {
    let station = name_of(unsafe { GetProcessWindowStation() }.unwrap());
    if station.eq_ignore_ascii_case("WinSta0") {
        return eprintln!("not on the desktop of the user");
    }
    let calls = Arc::new(Mutex::new(vec![]));
    let heard = calls.clone();
    let ui = Ui::start(Arc::new(move |name: &str, v: Value| heard.lock().unwrap().push((name.to_string(), v))), Arc::new(|_: &str, _: Value| ()), Options { corner: Some((-6000, 80)), dpi: None, ..Default::default() });
    let ran = |s: &str| calls.lock().unwrap().iter().any(|c| c.0 == "run" && c.1 == s);
    ui.send(settings(json!({})));
    ui.send(json!({"type": "state", "phase": "idle", "text": ""}));
    ui.open();
    until("the first picture", || ui.seen().drawn > 0);
    // here nobody else needs the keyboard
    let open = || {
        ui.open();
        until("the window", || ui.seen().window != 0);
        let hand = HWND(ui.seen().window as _);
        // nothing counts as visible on a desktop that is not shown, but the window has the mark for it
        until("the window", || unsafe { GetWindowLongPtrW(hand, GWL_STYLE) } as u32 & WS_VISIBLE.0 != 0);
        unsafe {
            let _ = AttachThreadInput(GetCurrentThreadId(), GetWindowThreadProcessId(hand, None), true);
            let _ = (SetForegroundWindow(hand), SetFocus(Some(hand)));
        }
        until("the keyboard", || unsafe { GetFocus() } == hand);
        std::thread::sleep(Duration::from_millis(300));
        hand
    };
    let mut hand = open();
    let send = |hand, m, w: usize| unsafe { SendMessageW(hand, m, Some(WPARAM(w)), Some(LPARAM(0))) };
    let with_ctrl = |hand, k: u8| {
        let mut keys = [0u8; 256];
        keys[VK_CONTROL.0 as usize] = 0x80;
        unsafe { SetKeyboardState(&keys) }.unwrap();
        send(hand, WM_KEYDOWN, k as usize);
        // it is dealt with after the message is over
        std::thread::sleep(Duration::from_millis(60));
        unsafe { SetKeyboardState(&[0; 256]) }.unwrap();
    };
    clipboard(Some("open näxt 日本 tab"));
    with_ctrl(hand, b'V');
    with_ctrl(hand, b'A');
    with_ctrl(hand, b'C');
    until("the copy", || clipboard(None) == "open näxt 日本 tab");
    clipboard(Some("x"));
    // another program has the clipboard for a moment
    unsafe { OpenClipboard(None) }.unwrap();
    let late = std::thread::spawn(|| std::thread::sleep(Duration::from_millis(12)));
    let mut keys = [0u8; 256];
    keys[VK_CONTROL.0 as usize] = 0x80;
    unsafe { SetKeyboardState(&keys) }.unwrap();
    send(hand, WM_KEYDOWN, b'X' as usize);
    late.join().unwrap();
    unsafe { CloseClipboard() }.unwrap();
    std::thread::sleep(Duration::from_millis(60));
    unsafe { SetKeyboardState(&[0; 256]) }.unwrap();
    until("the cut", || clipboard(None) == "open näxt 日本 tab");
    with_ctrl(hand, b'V');
    send(hand, WM_KEYDOWN, VK_RETURN.0 as usize);
    until("the pasted task", || ran("open näxt 日本 tab"));

    // an input method may help in the field and nowhere else, and one that is given up leaves nothing behind
    until("closed", || ui.seen().window == 0);
    hand = open();
    let thread = unsafe { GetWindowThreadProcessId(hand, None) };
    let hook = unsafe { SetWindowsHookExW(WH_GETMESSAGE, Some(on_its_thread), None, thread) }.unwrap();
    let helped = || {
        *HELPED.lock().unwrap() = None;
        unsafe { PostMessageW(Some(hand), ASK, WPARAM(0), LPARAM(0)) }.unwrap();
        until("an answer", || HELPED.lock().unwrap().is_some());
        HELPED.lock().unwrap().unwrap()
    };
    assert!(helped(), "in the field");
    send(hand, WM_KEYDOWN, VK_TAB.0 as usize);
    std::thread::sleep(Duration::from_millis(60));
    assert!(!helped(), "on a button");
    let _ = unsafe { PostMessageW(Some(hand), WM_CLOSE, WPARAM(0), LPARAM(0)) };
    unsafe { UnhookWindowsHookEx(hook) }.unwrap();
    until("closed", || ui.seen().window == 0);
    hand = open();
    for c in "go on".encode_utf16() {
        send(hand, WM_CHAR, c as usize);
    }
    send(hand, WM_IME_STARTCOMPOSITION, 0);
    send(hand, WM_IME_ENDCOMPOSITION, 0);
    std::thread::sleep(Duration::from_millis(60));
    send(hand, WM_KEYDOWN, VK_RETURN.0 as usize);
    until("the task", || ran("go on"));
}
