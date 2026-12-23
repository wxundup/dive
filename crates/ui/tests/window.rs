//! The real windows, far off every screen: what style they have, that they leave the keyboard alone, and what clicks and keys sent to them do.
mod common;
use common::{settings, tasks};
use dive_types::{Value, json};
use dive_ui::{Options, Ui, pip, tray};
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
fn cut(h: HWND) -> RECT {
    let mut r = RECT::default();
    unsafe {
        let all = CreateRectRgn(0, 0, 0, 0);
        GetWindowRgn(h, all);
        GetRgnBox(all, &mut r);
        let _ = DeleteObject(all.into());
    }
    r
}
#[test]
fn a_real_window() {
    let calls = Arc::new(Mutex::new(vec![]));
    let heard = calls.clone();
    let ui = Ui::start_with(Arc::new(move |name: &str, v: Value| heard.lock().unwrap().push((name.to_string(), v))), Options { corner: Some((-6000, 80)), dpi: None });
    let has = |name: &str, v: Value| calls.lock().unwrap().iter().any(|c| c.0 == name && c.1 == v);
    ui.send(settings(json!({})));
    ui.send(json!({"type": "listening", "on": true}));
    ui.send(json!({"type": "history", "tasks": tasks()}));
    assert!(!ui.visible());
    ui.send(json!({"type": "state", "phase": "idle", "text": ""}));
    until("the first picture", || ui.seen().first.is_some() && ui.visible());
    let [shown, hand] = ui.seen().windows.map(|h| HWND(h as _));
    let style = |h| WINDOW_EX_STYLE(unsafe { GetWindowLongPtrW(h, GWL_EXSTYLE) } as u32);
    for h in [shown, hand] {
        assert!(style(h).contains(WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE), "over all, not in the taskbar, never in front");
    }
    assert!(style(shown).contains(WS_EX_TRANSPARENT | WS_EX_LAYERED), "clicks go through the picture");
    let mut how = 0;
    unsafe { GetWindowDisplayAffinity(shown, &mut how) }.unwrap();
    assert_eq!(how, WDA_NONE.0, "a recording of the screen shows it");

    // only the character takes the mouse
    until("the cut", || cut(hand).right > 0);
    let small = cut(hand);
    assert!(small.right - small.left < 120 && small.bottom < 100, "{small:?}");
    // a click on it opens the panel
    let send = |m, w: usize, x: i32, y: i32| unsafe { PostMessageW(Some(hand), m, WPARAM(w), LPARAM(((y << 16) | (x & 0xffff)) as isize)) }.unwrap();
    let mid = (small.left + small.right) / 2;
    send(WM_LBUTTONDOWN, 1, mid, 30);
    send(WM_LBUTTONUP, 0, mid, 30);
    until("open", || has("open", Value::Null) && has("panel", json!(true)));
    until("the larger cut", || cut(hand).right - cut(hand).left > 300);
    let f = ui.frame().unwrap();
    assert!(f[0] >= -6000 && f[1] == 80 && f[2] - f[0] > 380, "{f:?}");
    // keys
    for c in "next täb".encode_utf16() {
        send(WM_CHAR, c as usize, 0, 0);
    }
    unsafe { PostMessageW(Some(hand), WM_KEYDOWN, WPARAM(0x0d), LPARAM(0)) }.unwrap();
    until("run", || has("run", json!("next täb")));
    {
        let all = calls.lock().unwrap();
        let at = |name: &str, v: Value| all.iter().position(|c| c.0 == name && c.1 == v);
        assert!(at("panel", json!(false)) < at("run", json!("next täb")), "closed before it runs");
    }
    // while it works the mouse goes through everywhere
    ui.send(json!({"type": "state", "phase": "working", "text": "Next tab", "running": true}));
    until("no hand", || !unsafe { IsWindowVisible(hand) }.as_bool());
    assert!(unsafe { IsWindowVisible(shown) }.as_bool());
    ui.send(json!({"type": "state", "phase": "asking", "text": "Closes 3 tabs", "running": true}));
    until("the hand", || unsafe { IsWindowVisible(hand) }.as_bool());
    // the mark can be turned off
    ui.send(json!({"type": "state", "phase": "idle", "text": "", "idleMark": false}));
    until("gone", || !ui.visible() && ui.frame().is_none());
    ui.open();
    until("back", || ui.visible());
    let front = unsafe { GetForegroundWindow() };
    assert!(front != hand && front != shown, "a test never takes the keyboard");
    let t = Instant::now();
    drop(ui);
    assert!(t.elapsed() < Duration::from_secs(3));
    assert!(!unsafe { IsWindow(Some(shown)) }.as_bool());
}
#[test]
fn on_a_screen_with_larger_pixels() {
    let calls = Arc::new(Mutex::new(vec![]));
    let (mut small, mut size) = ([0; 4], (0, 0));
    for dpi in [96, 144, 240] {
        let heard = calls.clone();
        let ui = Ui::start_with(Arc::new(move |name: &str, v: Value| heard.lock().unwrap().push((name.to_string(), v))), Options { corner: Some((-9000, 80)), dpi: Some(dpi) });
        ui.send(settings(json!({})));
        ui.send(json!({"type": "state", "phase": "say", "text": "x", "card": {"title": "Two steps", "text": "", "view": {"kind": "steps", "items": ["One", "Two"]}, "report": "a.html"}}));
        until("the first picture", || ui.seen().first.is_some() && ui.visible());
        std::thread::sleep(Duration::from_millis(900));
        let hand = HWND(ui.seen().windows[1] as _);
        let (mut r, k, f) = (RECT::default(), dpi as f32 / 96.0, ui.frame().unwrap());
        unsafe { GetWindowRect(hand, &mut r) }.unwrap();
        let (c, px) = (cut(hand), |v: f32| (v * k).round() as i32);
        // on a small screen with large pixels there is less room, and all of it gets smaller
        let whole = (r.right - r.left, r.bottom - r.top) == (px(size.0 as f32), px(size.1 as f32));
        if dpi == 96 {
            size = (r.right - r.left, r.bottom - r.top);
            small = [c.left, c.right, c.bottom, f[2] - f[0]];
        } else if whole {
            for (a, b) in small.iter().zip([c.left, c.right, c.bottom, f[2] - f[0]]) {
                assert!((px(*a as f32) - b).abs() <= 4, "{dpi}: {small:?} and {c:?} {f:?}");
            }
        }
        // the report button is the lowest thing on the card, in the middle of it
        calls.lock().unwrap().clear();
        let zoom = (c.right - c.left) as f32 / (small[1] - small[0]) as f32;
        let (x, y) = ((c.left + c.right) / 2, c.bottom - (34.0 * zoom) as i32);
        for m in [WM_LBUTTONDOWN, WM_LBUTTONUP] {
            unsafe { PostMessageW(Some(hand), m, WPARAM(0), LPARAM(((y << 16) | (x & 0xffff)) as isize)) }.unwrap();
        }
        until("the report", || calls.lock().unwrap().iter().any(|c| c.0 == "open_report"));
    }
}
#[test]
fn tray_icons() {
    let p = dive_ui::paint::Paint::new(true).unwrap();
    for size in [16, 20, 32] {
        let [a, b] = [true, false].map(|awake| pip::icon(&p, size, &pip::Look::default(), awake).unwrap());
        assert_eq!((a.w, a.h), (size, size));
        assert!(a.bgra != b.bgra, "awake and asleep differ");
        let full = a.bgra.iter().skip(3).step_by(4).filter(|v| **v > 200).count() as u32;
        assert!(full > size * size / 4, "it fills its place: {full}");
        let icon = tray::make_icon(&a).unwrap();
        unsafe { DestroyIcon(icon) }.unwrap();
    }
}
#[test]
fn looks_for_games_without_harm() {
    dive_desk::screen::filled();
}
#[test]
fn out_of_the_way_when_not_needed() {
    let ui = Ui::start_with(Arc::new(|_: &str, _: Value| ()), Options { corner: Some((-12000, 80)), dpi: None });
    let mut s = settings(json!({}));
    s["settings"]["idle_mark"] = json!(false);
    ui.send(s);
    let reads = |text: &str| ui.send(json!({"type": "state", "phase": "research", "text": text, "hint": "How glass is made", "kind": "read"}));
    // work in the background is seen to begin, and is gone although it goes on
    ui.send(json!({"type": "state", "phase": "say", "text": "I am reading about it"}));
    until("the bar", || ui.visible());
    reads("Search glass");
    let t = Instant::now();
    while t.elapsed() < Duration::from_secs(3) {
        reads("Read a page");
        std::thread::sleep(Duration::from_millis(200));
        assert!(ui.visible());
    }
    until("gone", || !ui.visible());
    reads("Read another page");
    std::thread::sleep(Duration::from_millis(300));
    assert!(!ui.visible(), "its steps do not bring it back");
    // what it found does, and then it stays
    ui.send(json!({"type": "state", "phase": "say", "text": "Sand and heat", "card": {"title": "Glass", "text": "Sand and heat"}}));
    until("the answer", || ui.visible());
    std::thread::sleep(Duration::from_millis(900));
    assert!(ui.visible());
    ui.send(json!({"type": "state", "phase": "idle", "text": "", "idleMark": false}));
    until("gone again", || !ui.visible());
}
