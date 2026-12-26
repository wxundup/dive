//! The real windows, far off every screen: what style they have, that they leave the keyboard alone, and what clicks and keys sent to them do.
#![cfg(windows)]
mod common;
use common::{settings, tasks};
use dive_types::{Value, json};
use dive_ui::{Dot, Options, Ui, tray};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::WindowsAndMessaging::*;

fn until(what: &str, f: impl Fn() -> bool) {
    let t = Instant::now();
    while !f() {
        assert!(t.elapsed() < Duration::from_secs(10), "waited for {what}");
        std::thread::sleep(Duration::from_millis(5));
    }
}
type Calls = Arc<Mutex<Vec<(String, Value)>>>;
/// The window, what it called, and what it called at once.
fn start(corner: (i32, i32), dpi: Option<u32>) -> (Ui, Calls, Calls) {
    let (calls, at_once): (Calls, Calls) = Default::default();
    let [a, b] = [&calls, &at_once].map(|c| { let c = c.clone(); Arc::new(move |name: &str, v: Value| c.lock().unwrap().push((name.to_string(), v))) });
    (Ui::start(a, b, Options { corner: Some(corner), dpi }), calls, at_once)
}
fn style(h: HWND) -> WINDOW_EX_STYLE {
    WINDOW_EX_STYLE(unsafe { GetWindowLongPtrW(h, GWL_EXSTYLE) } as u32)
}
fn at(h: HWND) -> [i32; 4] {
    let mut r = RECT::default();
    unsafe { GetWindowRect(h, &mut r) }.unwrap();
    [r.left, r.top, r.right, r.bottom]
}
fn there(h: HWND) -> bool {
    unsafe { IsWindowVisible(h) }.as_bool()
}
/// Whether it takes the mouse anywhere.
fn takes(h: HWND) -> bool {
    unsafe {
        let r = CreateRectRgn(0, 0, 0, 0);
        let empty = GetWindowRgn(h, r) == NULLREGION;
        let _ = DeleteObject(r.into());
        there(h) && !empty
    }
}
/// The mouse, in pixels of the screen.
fn mouse(h: HWND, m: u32, x: i32, y: i32) {
    let [l, t, ..] = at(h);
    unsafe { PostMessageW(Some(h), m, WPARAM(1), LPARAM((((y - t) << 16) | ((x - l) & 0xffff)) as isize)) }.unwrap()
}
fn click(h: HWND, x: i32, y: i32) {
    mouse(h, WM_LBUTTONDOWN, x, y);
    mouse(h, WM_LBUTTONUP, x, y);
}
#[test]
fn a_click_on_the_dot_opens_the_window() {
    let (ui, calls, _) = start((-9000, 80), None);
    let has = |name: &str, v: Value| calls.lock().unwrap().iter().any(|c| c.0 == name && c.1 == v);
    ui.send(settings(json!({})));
    ui.send(json!({"type": "history", "tasks": tasks()}));
    until("the handles", || ui.seen().handles[0] != 0);
    let [dot, yes, no] = ui.seen().handles.map(|h| HWND(h as _));
    for h in [dot, yes, no] {
        assert!(style(h).contains(WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE), "over all, not in the taskbar, never in front");
        assert!(!takes(h), "nothing is there to click yet");
    }
    let place = [-9000, 40, -8960, 80];
    ui.dot(Dot { at: Some(place), ..Default::default() });
    until("the dot", || takes(dot) && at(dot) == place);
    assert!(!there(yes) && !there(no));
    assert_eq!(ui.seen().window, 0, "there is no window until it is opened");
    let front = unsafe { GetForegroundWindow() };
    click(dot, -8980, 60);
    until("open", || ui.seen().open && has("panel", json!(true)));
    let h = HWND(ui.seen().window as _);
    until("a picture", || ui.seen().drawn > 0 && there(h));
    assert!(unsafe { GetForegroundWindow() } != h || front == h, "a test never takes the keyboard");
    let f = ui.seen().frame.unwrap();
    assert_eq!((f[0], f[1]), (-9000, 80));
    assert!(f[2] - f[0] >= 480 && f[3] - f[1] >= 640, "{f:?}");
    assert!(style(h).contains(WS_EX_TOOLWINDOW) && unsafe { GetWindowLongPtrW(h, GWL_STYLE) } as u32 & WS_CAPTION.0 == 0, "no bar with a title");
    // keys
    for c in "next täb".encode_utf16() {
        unsafe { PostMessageW(Some(h), WM_CHAR, WPARAM(c as usize), LPARAM(0)) }.unwrap();
    }
    unsafe { PostMessageW(Some(h), WM_KEYDOWN, WPARAM(0x0d), LPARAM(0)) }.unwrap();
    until("run", || has("run", json!("next täb")));
    {
        let all = calls.lock().unwrap();
        let at = |name: &str, v: Value| all.iter().position(|c| c.0 == name && c.1 == v);
        assert!(at("panel", json!(false)) < at("run", json!("next täb")), "closed before it runs");
    }
    until("gone", || !unsafe { IsWindow(Some(h)) }.as_bool() && !ui.seen().open);
    // a click opens it, the next closes it, and the second half of a double click does nothing
    std::thread::sleep(Duration::from_millis(400));
    click(dot, -8980, 60);
    click(dot, -8980, 60);
    until("open again", || ui.seen().open);
    std::thread::sleep(Duration::from_millis(400));
    assert!(ui.seen().open);
    click(dot, -8980, 60);
    until("closed", || !ui.seen().open);
    // and so does its own button
    ui.open();
    until("open", || ui.seen().open);
    unsafe { PostMessageW(Some(HWND(ui.seen().window as _)), WM_CLOSE, WPARAM(0), LPARAM(0)) }.unwrap();
    until("closed", || !ui.seen().open);
    let t = Instant::now();
    drop(ui);
    assert!(t.elapsed() < Duration::from_secs(3));
    assert!(!unsafe { IsWindow(Some(dot)) }.as_bool());
}
/// It opens out of the dot, is carried by its head and pulled larger at an edge, and the shape is away as long as it is there.
#[test]
fn the_window_is_carried_and_pulled() {
    let (ui, _, at_once) = start((-14_000, 80), Some(96));
    ui.send(settings(json!({})));
    until("the handles", || ui.seen().handles[0] != 0);
    ui.dot(Dot { at: Some([-13_600, 600, -13_570, 630]), r: 8.0, ..Default::default() });
    ui.open();
    until("open", || ui.seen().open);
    let h = HWND(ui.seen().window as _);
    let tucks = || at_once.lock().unwrap().iter().filter(|c| c.0 == "tuck").map(|c| c.1 == true).collect::<Vec<_>>();
    until("tucked", || tucks() == [true]);
    std::thread::sleep(Duration::from_millis(700));
    assert_eq!(ui.seen().frame, Some([-14_000, 80, -13_520, 720]));
    assert_eq!(at(h), [-14_014, 66, -13_506, 734], "with room for its shadow, and no more");
    let drag = |from: (i32, i32), to: (i32, i32)| {
        mouse(h, WM_LBUTTONDOWN, from.0, from.1);
        mouse(h, WM_MOUSEMOVE, to.0, to.1);
        until("the mouse was seen", || ui.seen().frame.is_some_and(|f| f != [-14_000, 80, -13_520, 720]));
        mouse(h, WM_LBUTTONUP, to.0, to.1);
        std::thread::sleep(Duration::from_millis(80));
        ui.seen().frame.unwrap()
    };
    // between the words and the buttons of the head
    assert_eq!(drag((-13_700, 88), (-13_650, 118)), [-13_950, 110, -13_470, 750]);
    assert_eq!(drag((-13_469, 400), (-13_409, 400)), [-13_950, 110, -13_410, 750]);
    assert_eq!(drag((-13_409, 400), (-13_900, 400)), [-13_950, 110, -13_550, 750], "never too small");
    unsafe { PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0)) }.unwrap();
    until("gone", || !unsafe { IsWindow(Some(h)) }.as_bool());
    assert_eq!(tucks(), [true, false], "the shape is back before it goes");
}
/// Carried along with the mouse, let go elsewhere, and put back.
#[test]
fn carried_over_the_screen() {
    let (ui, calls, at_once) = start((-20_000, 80), Some(96));
    ui.send(settings(json!({})));
    until("the handles", || ui.seen().handles[0] != 0);
    let dot = HWND(ui.seen().handles[0] as _);
    let screen = unsafe {
        let mut i = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        GetMonitorInfoW(MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY), &mut i).unwrap();
        i
    };
    let (all, free) = (screen.rcMonitor, screen.rcWork);
    let place = [-20_000, 40, -19_960, 80];
    ui.dot(Dot { at: Some(place), ..Default::default() });
    until("the dot", || takes(dot) && at(dot) == place);
    let drags = || at_once.lock().unwrap().iter().filter(|c| c.0 == "drag").map(|c| c.1.clone()).collect::<Vec<_>>();
    let spots = || calls.lock().unwrap().iter().filter(|c| c.0 == "spot").map(|c| c.1.clone()).collect::<Vec<_>>();
    mouse(dot, WM_LBUTTONDOWN, -19_980, 60);
    mouse(dot, WM_MOUSEMOVE, -19_979, 61);
    std::thread::sleep(Duration::from_millis(60));
    assert!(drags().is_empty(), "a hand that shakes a little does not carry it");
    // messages take places of 16 bits, seen from the window: the mouse goes to the screen that is there
    let (cx, cy) = ((all.left + all.right) / 2, (all.top + all.bottom) / 2);
    for (x, y) in [(-19_000, 300), (-10_000, 400), (cx, cy)] {
        mouse(dot, WM_MOUSEMOVE, x, y);
    }
    until("carried", || drags().last() == Some(&json!([cx, cy])));
    assert_eq!(at(dot), place, "the window that has the mouse waits");
    ui.dot(Dot { at: Some([cx - 20, cy - 20, cx + 20, cy + 20]), ..Default::default() });
    std::thread::sleep(Duration::from_millis(60));
    assert_eq!(at(dot), place);
    assert!(spots().is_empty() && !ui.seen().open);
    mouse(dot, WM_LBUTTONUP, cx, cy);
    until("let go", || drags().last() == Some(&Value::Null) && spots().len() == 1);
    let v = &spots()[0];
    assert!((v[0].as_f64().unwrap() - 0.5).abs() < 0.01 && (v[1].as_f64().unwrap() - 0.5).abs() < 0.01, "{v}");
    until("there", || at(dot)[0] == cx - 20);
    assert!(!ui.seen().open, "carrying it is no click");
    // near to its first place it goes back there
    let home = (free.right - 30, free.bottom - 40);
    ui.dot(Dot { at: Some(place), ..Default::default() });
    until("the dot", || at(dot) == place);
    mouse(dot, WM_LBUTTONDOWN, -19_980, 60);
    mouse(dot, WM_MOUSEMOVE, home.0, home.1);
    mouse(dot, WM_LBUTTONUP, home.0, home.1);
    until("home", || spots().len() == 2);
    assert_eq!(spots()[1], Value::Null);
    until("told", || at_once.lock().unwrap().iter().any(|c| c.0 == "home" && c.1["spot"].is_null() && c.1["on"].is_array()));
    // words are carried the same way, and that is no place to remember
    ui.dot(Dot { at: Some(place), words: true, ..Default::default() });
    mouse(dot, WM_LBUTTONDOWN, -19_980, 60);
    mouse(dot, WM_MOUSEMOVE, cx, cy);
    mouse(dot, WM_LBUTTONUP, cx, cy);
    until("let go", || drags().iter().filter(|v| v.is_null()).count() == 3);
    std::thread::sleep(Duration::from_millis(60));
    assert_eq!(spots().len(), 2);
    // Dive's own mouse is about to click while they carry it: it is let go, and nothing lies in the way
    mouse(dot, WM_LBUTTONDOWN, -19_980, 60);
    mouse(dot, WM_MOUSEMOVE, cx, cy);
    until("carried", || drags().last() == Some(&json!([cx, cy])));
    ui.give_way();
    assert!(!there(dot));
    until("let go", || drags().last() == Some(&Value::Null));
    until("there for the mouse again", || takes(dot));
    // a film fills the screen
    ui.dot(Dot { at: Some(place), hidden: true, ..Default::default() });
    until("gone", || !there(dot));
}
/// Yes and no next to a question, and a script that has to be read first.
#[test]
fn answers() {
    let (ui, calls, _) = start((-12_000, 80), Some(144));
    let last = || calls.lock().unwrap().last().cloned();
    ui.send(settings(json!({})));
    until("the handles", || ui.seen().handles[0] != 0);
    let [_, yes, no] = ui.seen().handles.map(|h| HWND(h as _));
    ui.dot(Dot { answers: Some([[-9000, 10, -8960, 40], [-8950, 10, -8920, 40]]), ..Default::default() });
    until("both", || takes(yes) && takes(no));
    click(yes, -8990, 20);
    std::thread::sleep(Duration::from_millis(80));
    assert!(last().is_none(), "nothing was asked");
    ui.send(json!({"type": "state", "phase": "asking", "text": "Close 3 tabs?", "running": true}));
    click(yes, -8990, 20);
    until("yes", || last() == Some(("answer".into(), json!(true))));
    click(no, -8940, 20);
    until("no", || last() == Some(("answer".into(), json!(false))));
    assert!(!ui.seen().open, "a short question needs no window");
    ui.send(json!({"type": "state", "phase": "idle", "text": ""}));
    ui.send(json!({"type": "state", "phase": "asking", "text": "Run this script?", "code": "print(1)\n".repeat(200), "running": true}));
    until("the button in the window", || ui.seen().allow.is_some());
    // its place on the screen is told, so that the shape can stand there
    let ([l, t, r, b], h) = (ui.seen().allow.unwrap(), HWND(ui.seen().window as _));
    let f = ui.seen().frame.unwrap();
    assert!(l > f[0] && t > f[1] && r < f[2] && b < f[3] && r - l > 60 && b - t == 60, "{l} {t} {r} {b} in {f:?}");
    calls.lock().unwrap().clear();
    let mut at = POINT { x: (l + r) / 2, y: (t + b) / 2 };
    let _ = unsafe { ScreenToClient(h, &mut at) };
    for m in [WM_LBUTTONDOWN, WM_LBUTTONUP] {
        unsafe { PostMessageW(Some(h), m, WPARAM(0), LPARAM(((at.y << 16) | (at.x & 0xffff)) as isize)) }.unwrap();
    }
    until("allowed", || last() == Some(("answer".into(), json!(true))));
}
/// A window that is still costs nothing: it draws only when something changes.
#[test]
fn quiet_when_nothing_happens() {
    let (ui, ..) = start((-15_000, 80), None);
    ui.send(settings(json!({})));
    ui.open();
    until("a picture", || ui.seen().drawn > 0);
    // the caret of a window in front blinks twice a second
    std::thread::sleep(Duration::from_millis(1200));
    let before = ui.seen().drawn;
    std::thread::sleep(Duration::from_millis(1500));
    assert!(ui.seen().drawn - before <= 4, "{} pictures", ui.seen().drawn - before);
}
#[test]
fn tray_icons() {
    for size in [16, 20, 32, 256] {
        let [a, b] = [true, false].map(|awake| tray::dot(size, awake));
        assert_eq!((a.w, a.h), (size, size));
        assert!(a.bgra != b.bgra, "awake and asleep differ");
        let full = a.bgra.iter().skip(3).step_by(4).filter(|v| **v > 200).count() as u32;
        assert!(full > size * size / 4, "it fills its place: {full}");
        let icon = tray::make_icon(&a).unwrap();
        unsafe { DestroyIcon(icon) }.unwrap();
    }
}
/// What a screen reader is told at the dot and in the window.
#[test]
fn a_screen_reader_hears_the_same() {
    use dive_ui::{reader, state::State};
    let mut s = State::default();
    let mut said = |m: Value, shows: &str| {
        s.take(&m, 0.0, 0.0);
        (reader::says(&s, shows), format!("{:?}", reader::at_the_dot(&s, shows, false, (40.0, 40.0))))
    };
    let state = |phase: &str, text: &str, more: Value| {
        let mut m = json!({"type": "state", "phase": phase, "text": text, "hint": "", "running": true});
        for (k, v) in more.as_object().into_iter().flatten() {
            m[k] = v.clone();
        }
        m
    };
    assert_eq!(said(state("listening", "", json!({})), "").0, "Listening");
    assert_eq!(said(state("say", "It rains", json!({})), "Rain, 12 degrees").0, "It rains. Rain, 12 degrees");
    assert_eq!(said(state("idle", "", json!({})), "It rains").0, "It rains", "what stands on the screen can still be read");
    assert_eq!(said(state("error", "No answer", json!({"hint": "Try again"})), "").0, "No answer. Try again");
    let (words, tree) = said(state("asking", "Close 3 tabs?", json!({"hint": "In the browser"})), "");
    assert_eq!(words, "Close 3 tabs?. In the browser");
    assert!(tree.contains("AlertDialog") && tree.contains("Allow") && tree.contains("Cancel") && tree.contains("Assertive"), "{tree}");
    assert!(!said(state("idle", "", json!({})), "").1.contains("Allow"));
}
