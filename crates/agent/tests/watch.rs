//! Windows tells about a change of a title at once. With a window of this test, which is never shown.
#![cfg(windows)]
use std::sync::Arc;
use std::sync::mpsc::channel;
use std::time::{Duration, Instant};

use dive_agent::Pc;
use windows::Win32::UI::Accessibility::NotifyWinEvent;
use windows::Win32::UI::Input::KeyboardAndMouse::INPUT;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::w;

struct Still;
impl dive_desk::hands::Device for Still {
    fn cursor(&self) -> (i32, i32) { (0, 0) }
    fn set_cursor(&self, _: i32, _: i32) {}
    fn down(&self, _: i32) -> bool { false }
    fn send(&self, _: &[INPUT]) -> bool { panic!("real input") }
    fn desktop(&self) -> (i32, i32, i32, i32) { (0, 0, 400, 300) }
}

#[test]
fn a_new_title_is_heard_at_once() {
    let pc = Pc::real(Arc::new(dive_desk::hands::Hands::with(Box::new(Still), vec![])));
    let make = pc.watch.expect("the real one watches");
    let mut late = vec![];
    for _ in 0..5 {
        let (tx, rx) = channel();
        let watch = make();
        let other = std::thread::spawn(move || unsafe {
            let h = CreateWindowExW(WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW, w!("STATIC"), w!("before"), WS_POPUP, -30000, -30000, 10, 10, None, None, None, None).expect("a window");
            std::thread::sleep(Duration::from_millis(80));
            tx.send(Instant::now()).expect("somebody listens");
            SetWindowTextW(h, w!("after")).expect("a title");
            NotifyWinEvent(EVENT_OBJECT_NAMECHANGE, h, OBJID_WINDOW.0, 0); // Windows says it for real programs, but not for one without a manifest, as this test is
            std::thread::sleep(Duration::from_millis(200));
            let _ = DestroyWindow(h);
        });
        // other programs may change something too, so it looks after each time, as the agent does
        let at = loop {
            let begun = Instant::now();
            watch.wait(1.0);
            assert!(begun.elapsed() < Duration::from_millis(900), "nothing was heard");
            if let Ok(at) = rx.try_recv() { break at }
        };
        late.push(at.elapsed());
        other.join().expect("no trouble");
    }
    late.sort();
    println!("heard after {late:?}");
    assert!(late[2] < Duration::from_millis(15), "{late:?}");
}
#[test]
fn it_waits_no_longer_than_asked() {
    let watch = Pc::real(Arc::new(dive_desk::hands::Hands::with(Box::new(Still), vec![]))).watch.expect("the real one watches")();
    let begun = Instant::now();
    watch.wait(0.05);
    assert!(begun.elapsed() < Duration::from_millis(90), "{:?}", begun.elapsed());
}
