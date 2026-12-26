//! From tests/test_takeover.py: the mouse, with a pretend mouse and keyboard. And how fast it lets go.
use dive_desk::hands::{Device, Hands, Input};
use dive_types::{Fault, now};
use parking_lot::Mutex;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicUsize, Ordering::SeqCst};
use std::time::{Duration, Instant};

#[derive(Default)]
struct Mouse { x: AtomicI32, button: AtomicBool, sent: AtomicUsize, down: Mutex<Vec<u16>>, blocked: AtomicBool }
struct Shared(Arc<Mouse>);
impl Device for Shared {
    fn cursor(&self) -> (i32, i32) { (self.0.x.load(SeqCst), 500) }
    fn set_cursor(&self, x: i32, _: i32) { self.0.x.store(x, SeqCst) }
    fn down(&self, _: i32) -> bool { self.0.button.load(SeqCst) }
    fn desktop(&self) -> (i32, i32, i32, i32) { (0, 0, 65536, 65536) }
    #[cfg(target_os = "macos")]
    fn send(&self, items: &[Input]) -> bool {
        self.0.sent.fetch_add(items.len(), SeqCst);
        for i in items {
            let mut down = self.0.down.lock();
            match *i {
                Input::Key { number, up: false } => down.push(number),
                Input::Key { number, up: true } => down.retain(|d| *d != number),
                Input::Button { up: false, .. } => down.push(1),
                Input::Button { up: true, .. } => down.retain(|d| *d != 1),
                Input::Move { x, .. } => self.0.x.store(x as i32, SeqCst),
                _ => {}
            }
        }
        !self.0.blocked.load(SeqCst)
    }
    #[cfg(windows)]
    fn send(&self, items: &[Input]) -> bool {
        self.0.sent.fetch_add(items.len(), SeqCst);
        for i in items { unsafe {
            if i.r#type.0 == 1 && i.Anonymous.ki.wVk.0 != 0 {
                let k = i.Anonymous.ki;
                if k.dwFlags.0 & 2 == 0 { self.0.down.lock().push(k.wVk.0) } else { self.0.down.lock().retain(|d| *d != k.wVk.0) }
            } else if i.r#type.0 == 0 {
                let m = i.Anonymous.mi;
                match m.dwFlags.0 { 2 => self.0.down.lock().push(1), 4 => self.0.down.lock().retain(|d| *d != 1), f if f & 0x8000 != 0 => self.0.x.store(m.dx - 1, SeqCst), _ => {} }
            }
        } }
        !self.0.blocked.load(SeqCst)
    }
}
fn hands() -> (Arc<Mouse>, Arc<Hands>) {
    let m = Arc::new(Mouse { x: AtomicI32::new(500), ..Default::default() });
    let h = Arc::new(Hands::with(Box::new(Shared(m.clone())), vec![]));
    h.begin();
    (m, h)
}
/// As quick on a slow machine, where every nap takes longer. Says when it moved for the last time.
fn move_for(m: Arc<Mouse>, secs: f64) -> std::thread::JoinHandle<Instant> {
    std::thread::spawn(move || {
        let (from, begun) = (m.x.load(SeqCst), Instant::now());
        let mut last = begun;
        while begun.elapsed().as_secs_f64() < secs {
            last = Instant::now();
            m.x.store(from + ((last - begun).as_secs_f64() * 900.0) as i32, SeqCst);
            wait(10);
        }
        last
    })
}
fn wait(ms: u64) { std::thread::sleep(Duration::from_millis(ms)) }

#[test]
fn a_nudge_only_holds_it_up() {
    let (m, h) = hands();
    let t = move_for(m, 0.4);
    wait(150);
    assert_eq!(h.check(), Ok(()));
    let (goes_on, last) = (Instant::now(), t.join().unwrap());
    assert!(goes_on.saturating_duration_since(last) >= Duration::from_millis(300) && !h.stopped(), "{:?}", goes_on.saturating_duration_since(last));
}
#[test]
fn it_waits_for_as_long_as_they_use_the_mouse() {
    let (m, h) = hands(); // these hands have no window of their own to go on in
    let t = move_for(m.clone(), 2.0);
    wait(150);
    let began = Instant::now();
    assert_eq!(h.check(), Ok(()));
    assert!(began.elapsed() > Duration::from_millis(1900), "{:?}", began.elapsed());
    t.join().unwrap();
    m.x.fetch_add(90, SeqCst);
    m.button.store(true, SeqCst);
    let up = m.clone();
    let t = std::thread::spawn(move || { wait(700); up.button.store(false, SeqCst) });
    let began = Instant::now();
    assert_eq!(h.check(), Ok(()));
    assert!(began.elapsed() > Duration::from_millis(900) && !h.stopped(), "{:?}", began.elapsed());
    t.join().unwrap();
}
#[test]
fn stop_ends_every_wait_at_once() {
    for (n, work) in [|h: &Hands| h.pause(5.0), |h: &Hands| { h.hold_until(now() + 5.0); h.check() }, |h: &Hands| h.press("w", 1, 5000), |h: &Hands| h.type_text(&"words ".repeat(5000))].into_iter().enumerate() {
        let (m, h) = hands();
        let other = h.clone();
        let t = std::thread::spawn(move || { let r = work(&other); (r, Instant::now()) });
        wait(200);
        let said = Instant::now();
        h.stop();
        let (r, at) = t.join().unwrap();
        assert_eq!(r, Err(Fault::Stopped), "{n}");
        assert!(at - said < Duration::from_millis(12), "{n}: {:?}", at - said);
        assert!(m.down.lock().is_empty(), "{n}: a key stayed down");
    }
}
#[test]
fn nothing_is_typed_while_they_talk() {
    let (m, h) = hands();
    dive_desk::screen::front(); // on a Mac the first question about windows takes 40 ms, any later one less than a half
    h.hold_until(now() + 60.0);
    let other = h.clone();
    let t = std::thread::spawn(move || { let r = other.type_text("he"); (r, Instant::now()) });
    wait(150);
    assert_eq!(m.sent.load(SeqCst), 0);
    let over = Instant::now();
    h.hold_until(0.0); // they are done: it goes on at once
    let (r, at) = t.join().unwrap();
    assert!(r.is_ok() && at - over < Duration::from_millis(25), "{:?}", at - over);
    assert_eq!(m.sent.load(SeqCst), 4);
}
#[test]
fn a_drag_that_is_stopped_is_called_off_and_lets_everything_go() {
    let (m, h) = hands();
    let other = h.clone();
    let t = std::thread::spawn(move || other.drag(&[(500.0, 500.0), (9000.0, 500.0)], "left", Some("ctrl")));
    wait(250);
    assert_eq!(*m.down.lock(), [if cfg!(windows) { 0x11 } else { 0xA4 }, 1]); // on a Mac it is option that copies
    h.stop();
    assert_eq!(t.join().unwrap(), Err(Fault::Stopped));
    assert!(m.down.lock().is_empty());
    assert!(now() - h.own_escape() < 1.0); // our own Escape, not theirs
}
#[test]
fn what_the_system_blocks_is_said_and_no_key_stays_down() {
    let why = if cfg!(windows) { "Windows blocked the input" } else { "macOS does not let Dive use the mouse and the keyboard yet. The user allows it in System Settings, Privacy & Security, Accessibility" };
    let (m, h) = hands();
    m.blocked.store(true, SeqCst);
    assert_eq!(h.click(500.0, 500.0, "left", 1, Some("ctrl")).unwrap_err().to_string(), why);
    assert_eq!(h.press("shift", 1, 20).unwrap_err().to_string(), why);
    assert!(m.down.lock().is_empty());
}
#[test]
fn a_shove_is_counted_once() {
    let (m, h) = hands();
    m.x.fetch_add(30, SeqCst);
    assert_eq!(h.shoved(), 0);
    m.x.fetch_add(60, SeqCst);
    assert_eq!((h.shoved(), h.shoved()), (90, 0));
    assert_eq!(h.check(), Ok(()));
}
#[test]
fn only_web_addresses_are_opened() {
    use dive_desk::hands::web_address;
    assert_eq!(web_address("example.com/a").unwrap(), "https://example.com/a");
    assert_eq!(web_address("HTTP://x").unwrap(), "HTTP://x");
    for bad in ["file:///c:/x", "ms-settings://x", "javascript://x"] { assert_eq!(web_address(bad).unwrap_err().to_string(), "only web addresses can be opened") }
}
