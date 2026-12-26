//! Dictation into real text fields: a window of our own on the desktop nobody sees, with a field of each kind that Windows has. The keys are real
//! messages there, and what stands around the cursor is read as it is from any app.
#![cfg(windows)]
mod common;
use std::sync::Arc;
use std::sync::mpsc::channel;
use std::time::Duration;

use common::{DEFAULTS, START, Stage, Virtual, stage_with};
use dive_core::Pc;
use dive_desk::{apart, hands::Hands};
use dive_types::{Value, json};
use dive_words::access::Frame;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::{GetModuleHandleW, LoadLibraryW};
use windows::Win32::System::Threading::{GetExitCodeProcess, WaitForSingleObject};
use windows::Win32::UI::Input::KeyboardAndMouse::{SetFocus, SetKeyboardState};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, w};

/// what is dictated goes three times as fast as somebody speaks
const SPEED: f64 = 3.0;

unsafe extern "system" fn window(hwnd: HWND, msg: u32, wide: WPARAM, long: LPARAM) -> LRESULT {
    unsafe {
        if msg == WM_SETFOCUS && let Ok(field) = GetWindow(hwnd, GW_CHILD) {
            let _ = SetFocus(Some(field));
            return LRESULT(0);
        }
        if msg == WM_APP {
            // this thread takes the key for held down, as it does after a moment in which it was
            let mut keys = [0u8; 256];
            keys[wide.0] = if wide.0 == 0x14 { 1 } else { 0x80 };
            let _ = SetKeyboardState(&keys);
        }
        DefWindowProcW(hwnd, msg, wide, long)
    }
}
/// A window with one field in it, and its own thread. Gives the window and the field.
fn open(class: &'static str) -> (isize, isize) {
    let (to, from) = channel();
    std::thread::spawn(move || unsafe {
        let me = GetModuleHandleW(None).unwrap();
        let _ = LoadLibraryW(w!("msftedit.dll"));
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(window), hInstance: me.into(), lpszClassName: w!("DiveField"), ..Default::default() });
        let top = CreateWindowExW(WINDOW_EX_STYLE(0), w!("DiveField"), &HSTRING::from(format!("Field {class}")), WS_OVERLAPPEDWINDOW | WS_VISIBLE, 50, 50, 700, 400, None, None, Some(me.into()), None).unwrap();
        let style = WS_CHILD | WS_VISIBLE | WINDOW_STYLE((ES_MULTILINE | ES_AUTOVSCROLL | ES_WANTRETURN) as u32);
        let field = CreateWindowExW(WINDOW_EX_STYLE(0), &HSTRING::from(class), None, style, 0, 0, 680, 360, Some(top), None, Some(me.into()), None).unwrap();
        let _ = SetFocus(Some(field));
        to.send((top.0 as isize, field.0 as isize)).unwrap();
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&m);
            DispatchMessageW(&m);
        }
    });
    from.recv_timeout(Duration::from_secs(10)).expect("the window")
}
fn stands(field: isize) -> String {
    let mut all = vec![0u16; 4000];
    let n = unsafe { SendMessageW(HWND(field as _), WM_GETTEXT, Some(WPARAM(all.len())), Some(LPARAM(all.as_mut_ptr() as isize))) };
    String::from_utf16_lossy(&all[..n.0 as usize]).replace("\r\n", "\n").replace('\r', "\n")
}
fn stage() -> Stage {
    stage_with(Virtual::free(START, SPEED), &DEFAULTS, &json!({"cfg": {"hands_free": true}, "judge_else": "no"}), Arc::new(Value::Null), Arc::new(|_, _| ()), |_, o| {
        let p = o.pc.take().unwrap();
        o.pc = Some(Pc { field: Arc::new(dive_core::field::around), ..p });
        o.hands = Some(Arc::new(Hands::with(Box::new(apart::Posted::default()), vec![])));
    })
}
/// What is said, and what has to stand in the field then.
const TALK: &[(&str, &str)] = &[
    ("start dictation", ""),
    ("I went to the shop.", "I went to the shop."),
    ("and bought some milk.", "I went to the shop and bought some milk."),
    ("It was closed on Monday.", "I went to the shop and bought some milk. It was closed on Monday."),
    ("replace Monday with Tuesday", "I went to the shop and bought some milk. It was closed on Tuesday."),
    ("delete the last two words", "I went to the shop and bought some milk. It was closed"),
    ("new paragraph", "I went to the shop and bought some milk. It was closed\n\n"),
    ("Dear Tom comma thank you period", "I went to the shop and bought some milk. It was closed\n\nDear Tom, thank you."),
    ("capitalise shop", "I went to the Shop and bought some milk. It was closed\n\nDear Tom, thank you."),
    ("insert after bought", "I went to the Shop and bought some milk. It was closed\n\nDear Tom, thank you."),
    ("almost", "I went to the Shop and bought almost some milk. It was closed\n\nDear Tom, thank you."),
    ("scratch that", "I went to the Shop and bought some milk. It was closed\n\nDear Tom, thank you."),
    ("select some milk", "I went to the Shop and bought some milk. It was closed\n\nDear Tom, thank you."),
    ("bread", "I went to the Shop and bought bread. It was closed\n\nDear Tom, thank you."),
    ("go to the end", "I went to the Shop and bought bread. It was closed\n\nDear Tom, thank you."),
    ("undo that", "I went to the Shop and bought some milk. It was closed\n\nDear Tom, thank you."),
];

fn dictates(class: &'static str) -> Vec<String> {
    let (top, field) = open(class);
    apart::activate(top);
    std::thread::sleep(Duration::from_millis(300));
    let s = stage();
    let mut wrong = vec![];
    for (n, (said, want)) in TALK.iter().enumerate() {
        // somebody plays meanwhile, and holds Shift, Ctrl or Caps Lock
        unsafe { SendMessageW(HWND(top as _), WM_APP, Some(WPARAM([0x10, 0x11, 0x14][n % 3])), None); }
        s.say(said, false);
        s.w.clock.sleep(1.5);
        let got = stands(field);
        if got != *want {
            wrong.push(format!("{class}, {said:?}\n  want {want:?}\n  got  {got:?}\n  Dive takes it for {:?}", s.core.typed()));
            break;
        }
        println!("{class}: {said}");
    }
    if wrong.is_empty() {
        // somebody else writes, with the cursor at the end of it
        unsafe {
            let new = HSTRING::from("The weather is");
            SendMessageW(HWND(field as _), WM_SETTEXT, None, Some(LPARAM(new.as_ptr() as isize)));
            SendMessageW(HWND(field as _), 0xB1, Some(WPARAM(14)), Some(LPARAM(14))); // EM_SETSEL
        }
        s.w.clock.sleep(3.0);
        s.say("Very nice today.", false);
        s.w.clock.sleep(2.0);
        let got = stands(field);
        // no full stop, because they said their signs themselves before
        if got != "The weather is very nice today" {
            wrong.push(format!("{class}, after somebody else wrote there: {got:?}"));
        }
    }
    s.core.close();
    wrong.extend(frames(top).err().map(|e| format!("{class}, {e}")));
    wrong
}
/// The window itself is made large, small and closed.
fn frames(top: isize) -> Result<(), &'static str> {
    let (pc, w) = (Pc::real(Arc::new(Hands::with(Box::new(apart::Posted::default()), vec![]))), HWND(top as _));
    let soon = |how: Frame, what: &dyn Fn() -> bool, or: &'static str| {
        (pc.frame)(top, how);
        (0..100).any(|_| {
            std::thread::sleep(Duration::from_millis(20));
            what()
        }).then_some(()).ok_or(or)
    };
    unsafe {
        soon(Frame::Maximise, &|| IsZoomed(w).as_bool(), "not maximised")?;
        soon(Frame::Restore, &|| !IsZoomed(w).as_bool(), "not restored")?;
        soon(Frame::Minimise, &|| IsIconic(w).as_bool(), "not minimised")?;
        soon(Frame::Restore, &|| !IsIconic(w).as_bool(), "not restored from minimised")?;
        soon(Frame::Close, &|| !IsWindow(Some(w)).as_bool(), "not closed")
    }
}

/// This same test, started again on a desktop of its own.
fn there(test: &str, class: &'static str) {
    if apart::here() {
        let out = std::env::args().find_map(|a| a.strip_prefix("out=").map(String::from)).unwrap();
        let wrong = dictates(class);
        std::fs::write(out, if wrong.is_empty() { "right".into() } else { wrong.join("\n") }).unwrap();
        return;
    }
    let desk = apart::Desk::open(&format!("{}-{class}-{}", apart::NAME, std::process::id())).expect("a desktop");
    let out = std::env::temp_dir().join(format!("dive_{class}_{}.txt", std::process::id()));
    let line = format!("\"{}\" {test} --nocapture \"out={}\"", std::env::current_exe().unwrap().display(), out.display());
    let (child, _) = desk.start(&line, None, |_| (), false).expect("a program there");
    let mut code = 1;
    unsafe {
        WaitForSingleObject(child.0, 90_000);
        let _ = GetExitCodeProcess(child.0, &mut code);
    }
    let told = std::fs::read_to_string(&out).unwrap_or_else(|e| format!("it told nothing ({e}) and ended with {code}"));
    let _ = std::fs::remove_file(out);
    assert!(told == "right", "\n{told}");
}
#[test]
fn a_plain_field() {
    there("a_plain_field", "EDIT");
}
#[test]
fn a_rich_field() {
    there("a_rich_field", "RICHEDIT50W");
}
