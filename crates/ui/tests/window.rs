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
    assert!(small.right - small.left < 120 && small.bottom - small.top < 110, "{small:?}");
    // a click on it opens the panel
    let send = |m, w: usize, x: i32, y: i32| unsafe { PostMessageW(Some(hand), m, WPARAM(w), LPARAM(((y << 16) | (x & 0xffff)) as isize)) }.unwrap();
    let (mid, high) = ((small.left + small.right) / 2, (small.top + small.bottom) / 2);
    send(WM_LBUTTONDOWN, 1, mid, high);
    send(WM_LBUTTONUP, 0, mid, high);
    until("open", || has("open", Value::Null) && has("panel", json!(true)));
    until("the larger cut", || cut(hand).right - cut(hand).left > 300);
    until("what others are told", || ui.frame().is_some_and(|f| f[2] - f[0] > 380));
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
/// Taken by the mouse, let go elsewhere, thrown over the edge, and put back.
#[test]
fn carried_over_the_screen() {
    for dpi in [96, 168] {
        let calls = Arc::new(Mutex::new(vec![]));
        let heard = calls.clone();
        let corner = (-20_000, 80);
        let ui = Ui::start_with(Arc::new(move |name: &str, v: Value| heard.lock().unwrap().push((name.to_string(), v))), Options { corner: Some(corner), dpi: Some(dpi) });
        ui.send(settings(json!({})));
        ui.send(json!({"type": "state", "phase": "idle", "text": ""}));
        until("the first picture", || ui.seen().first.is_some() && ui.visible());
        let [shown, hand] = ui.seen().windows.map(|h| HWND(h as _));
        let at = |h: HWND| { let mut r = RECT::default(); unsafe { GetWindowRect(h, &mut r) }.unwrap(); r };
        until("the cut", || cut(hand).right > 0);
        std::thread::sleep(Duration::from_millis(900));
        let free = unsafe {
            let mut i = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
            GetMonitorInfoW(MonitorFromWindow(HWND::default(), MONITOR_DEFAULTTOPRIMARY), &mut i).unwrap();
            (i.rcWork.right - i.rcWork.left, i.rcWork.bottom - i.rcWork.top)
        };
        let (first, k) = (at(shown), (at(shown).right - at(shown).left) as f32 / 900.0);
        let spots = || calls.lock().unwrap().iter().filter(|c| c.0 == "spot").map(|c| c.1.clone()).collect::<Vec<_>>();
        // the mouse, in pixels of the screen: the window that has it stands still meanwhile
        let mouse = |m, x: i32, y: i32| {
            let r = at(hand);
            unsafe { PostMessageW(Some(hand), m, WPARAM(1), LPARAM((((y - r.top) << 16) | ((x - r.left) & 0xffff)) as isize)) }.unwrap()
        };
        let c = cut(hand);
        let (x, y) = (first.left + (c.left + c.right) / 2, first.top + (c.top + c.bottom) / 2);
        let drag = |from: (i32, i32), to: (i32, i32)| {
            mouse(WM_LBUTTONDOWN, from.0, from.1);
            for i in 1..=12 {
                mouse(WM_MOUSEMOVE, from.0 + (to.0 - from.0) * i / 12, from.1 + (to.1 - from.1) * i / 12);
                std::thread::sleep(Duration::from_millis(12));
            }
            std::thread::sleep(Duration::from_millis(350)); // the hand rests, so that it is not thrown
        };
        // it hangs from the mouse by the tuft
        let to = (x - (200.0 * k) as i32, y + (220.0 * k) as i32);
        drag((x, y), to);
        let r = at(shown);
        let (left, top) = (to.0 as f32 - 450.0 * k, to.1 as f32 - (1100.0 + 0.3 * 56.0) * k);
        assert!((r.left as f32 - left).abs() <= 2.0 && (r.top as f32 - top).abs() <= 2.0, "{r:?} not {left} {top}");
        assert_eq!(at(hand), first, "the one that has the mouse waits");
        assert!(spots().is_empty() && !calls.lock().unwrap().iter().any(|c| c.0 == "open" || c.0 == "carry"));
        mouse(WM_LBUTTONUP, to.0, to.1);
        until("where it is", || spots().len() == 1);
        until("both there", || at(hand) == at(shown));
        std::thread::sleep(Duration::from_millis(500));
        let r = at(shown);
        assert!((r.left as f32 - left).abs() <= 3.0 && (r.top as f32 - top).abs() <= 3.0, "it stands where it was let go");
        let v = &spots()[0];
        let want = ((to.0 - corner.0) as f64 / free.0 as f64, (top as f64 + 1100.0 * k as f64 - corner.1 as f64) / free.1 as f64);
        assert!((v[0].as_f64().unwrap() - want.0).abs() < 0.005 && (v[1].as_f64().unwrap() - want.1).abs() < 0.005, "{v} not {want:?}");
        // the mouse finds it there: a click opens the panel, all of it on the screen
        mouse(WM_LBUTTONDOWN, to.0, to.1 + 10);
        mouse(WM_LBUTTONUP, to.0, to.1 + 10);
        until("open", || calls.lock().unwrap().iter().any(|c| c.0 == "panel" && c.1 == json!(true)));
        std::thread::sleep(Duration::from_millis(900));
        // over the edge, with the panel open: it stays open, and all of it stays on the screen
        let far = (corner.0 + free.0 + 500, corner.1 + free.1 + 400);
        drag((to.0, to.1 + 10), far);
        mouse(WM_LBUTTONUP, far.0, far.1);
        until("where it is now", || spots().len() == 2);
        until("both there again", || at(hand) == at(shown));
        std::thread::sleep(Duration::from_millis(1200));
        let f = ui.frame().unwrap();
        assert!(f[0] > corner.0 && f[1] > corner.1 && f[2] <= corner.0 + free.0 && f[3] <= corner.1 + free.1 && f[2] - f[0] > (380.0 * k) as i32, "{f:?} in {free:?}");
        assert!(!calls.lock().unwrap().iter().any(|c| c.0 == "panel" && c.1 == json!(false)));
        // near to its first place it snaps to it
        let c = cut(hand);
        let from = (at(hand).left + (450.0 * k) as i32, at(hand).top + c.top + (30.0 * k) as i32);
        drag(from, (corner.0 + free.0 / 2 + 12, corner.1 + (40.0 * k) as i32));
        mouse(WM_LBUTTONUP, corner.0 + free.0 / 2 + 12, corner.1 + (40.0 * k) as i32);
        until("home", || spots().len() == 3);
        assert_eq!(spots()[2], Value::Null);
        until("both home", || at(hand) == first && at(shown) == first);
        // and it can be put there by the settings, as after a start
        ui.send(json!({"type": "close"}));
        ui.send(settings(json!({"settings": {"spot": [0.1, 0.5]}})));
        until("there", || at(hand) != first && at(hand) == at(shown));
        let r = at(shown);
        assert!((r.left as f32 + 450.0 * k - corner.0 as f32 - free.0 as f32 * 0.1).abs() <= 2.0, "{r:?}");
        for odd in [json!([5, "x"]), json!([-3, 9]), json!("left"), json!({})] {
            ui.send(settings(json!({"settings": {"spot": odd}})));
        }
        std::thread::sleep(Duration::from_millis(200));
        assert_eq!(at(shown), first, "what is no place is the first one");
        // Dive's own mouse is about to click while they carry it: it stays where it was, and can be taken again after
        let n = spots().len();
        drag((x, y), to);
        let r = at(shown);
        ui.give_way();
        assert!(!unsafe { IsWindowVisible(hand) }.as_bool(), "nothing of it is in the way");
        until("let go", || spots().len() == n + 1);
        mouse(WM_MOUSEMOVE, to.0 + 300, to.1);
        mouse(WM_LBUTTONUP, to.0 + 300, to.1);
        until("there for the mouse again", || unsafe { IsWindowVisible(hand) }.as_bool() && at(hand) == at(shown));
        let now = at(shown);
        assert!((now.left - r.left).abs() <= 3 && (now.top - r.top).abs() <= 3, "{now:?} not {r:?}");
        let opened = || calls.lock().unwrap().iter().filter(|c| c.0 == "panel" && c.1 == json!(true)).count();
        let before = opened();
        mouse(WM_LBUTTONDOWN, to.0, to.1 + 10);
        mouse(WM_LBUTTONUP, to.0, to.1 + 10);
        until("open again", || opened() == before + 1);
    }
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
