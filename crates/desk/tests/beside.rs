//! Dive goes on in its own window while they use the PC: on a desktop nobody sees, with a pretend mouse in place of theirs. The user's windows, mouse and keyboard are out of reach from it.
#![cfg(windows)]
use dive_desk::hands::{Device, Hands};
use dive_desk::screen::Eyes;
use dive_desk::win::{self, h};
use dive_desk::{apart, beside, browser, light};
use dive_types::{Element, Eyes as _, Fault, Hands as _, now};
use parking_lot::Mutex;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicIsize, AtomicUsize, Ordering::SeqCst};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Input::KeyboardAndMouse::INPUT;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, w};

/// This same test, started again on a desktop of its own.
fn there(test: &str, work: fn()) {
    if apart::here() {
        let out = std::env::args().find_map(|a| a.strip_prefix("out=").map(String::from)).unwrap();
        let to = out.clone();
        std::panic::set_hook(Box::new(move |p| { let _ = std::fs::write(&to, p.to_string()); }));
        dive_desk::dpi_aware();
        work();
        return std::fs::write(out, "right").unwrap();
    }
    // one after the other: each has windows and a clock of its own, and six of them at once are too slow for it on a busy PC
    static TURN: Mutex<()> = Mutex::new(());
    let _turn = TURN.lock();
    let desk = apart::Desk::open(&format!("{}-{test}-{}", apart::NAME, std::process::id())).expect("a desktop");
    let out = std::env::temp_dir().join(format!("dive_{test}_{}.txt", std::process::id()));
    let line = format!("\"{}\" --exact {test} --nocapture \"out={}\"", std::env::current_exe().unwrap().display(), out.display());
    let (child, _) = desk.start(&line, None, |_| (), false).expect("a program there");
    unsafe { if WaitForSingleObject(child.0, 90_000) != WAIT_OBJECT_0 { let _ = TerminateProcess(child.0, 9); } }
    let told = std::fs::read_to_string(&out).unwrap_or_else(|e| format!("it told nothing ({e})"));
    let _ = std::fs::remove_file(out);
    assert!(told == "right", "\n{told}");
}
fn nap(ms: u64) { std::thread::sleep(Duration::from_millis(ms)) }
#[track_caller]
fn soon(what: &str, mut f: impl FnMut() -> bool) {
    let t = Instant::now();
    while !f() { assert!(t.elapsed() < Duration::from_secs(4), "not in time: {what}"); nap(20) }
}

fn bring(w: isize) {
    let t = Instant::now();
    while { apart::activate(w); apart::front() != w } {
        assert!(t.elapsed() < Duration::from_secs(3), "{} is not in front: foreground {}, order {:?}", win::title(w), win::title(unsafe { GetForegroundWindow() }.0 as isize), apart::shown().iter().map(|w| win::title(*w)).collect::<Vec<_>>());
        nap(20);
    }
}

/// Their mouse and keyboard.
#[derive(Default)]
struct Mouse { x: AtomicI32, y: AtomicI32, pressed: AtomicBool, clicked: AtomicBool, sent: AtomicUsize, up: Mutex<Vec<u32>>, used: Mutex<f64>, fills: AtomicBool, sounds: AtomicBool }
struct Theirs(Arc<Mouse>);
impl Device for Theirs {
    fn cursor(&self) -> (i32, i32) { (self.0.x.load(SeqCst), self.0.y.load(SeqCst)) }
    fn set_cursor(&self, x: i32, y: i32) { self.0.x.store(x, SeqCst); self.0.y.store(y, SeqCst) }
    fn down(&self, _: i32) -> bool { self.0.pressed.load(SeqCst) }
    fn clicked(&self) -> bool { self.0.clicked.swap(false, SeqCst) || self.0.pressed.load(SeqCst) }
    fn quiet(&self) -> f64 { now() - *self.0.used.lock() }
    fn fills(&self) -> bool { self.0.fills.load(SeqCst) }
    fn sounds(&self) -> bool { self.0.sounds.load(SeqCst) }
    fn desktop(&self) -> (i32, i32, i32, i32) { (0, 0, 65536, 65536) }
    fn send(&self, items: &[INPUT]) -> bool {
        self.0.sent.fetch_add(items.len(), SeqCst);
        for i in items { unsafe {
            if i.r#type.0 == 0 {
                let m = i.Anonymous.mi;
                if m.dwFlags.0 & 0x8000 != 0 { self.set_cursor(m.dx - 1, m.dy - 1) } else { self.0.up.lock().push(m.dwFlags.0) }
            } else { self.0.up.lock().push(1000 + i.Anonymous.ki.wVk.0 as u32) }
        } }
        true
    }
}
impl Mouse {
    /// They do something with it now.
    fn uses(&self) { *self.used.lock() = now() }
    /// They did nothing for this many seconds.
    fn rests(&self, secs: f64) { *self.used.lock() = now() - secs }
    /// They move it for this long.
    fn moves(self: &Arc<Self>, ms: u64) -> std::thread::JoinHandle<()> {
        let m = self.clone();
        std::thread::spawn(move || { let t = Instant::now(); while t.elapsed().as_millis() < ms as u128 { m.x.fetch_add(5, SeqCst); m.uses(); nap(8) } })
    }
}
fn pair(always: bool) -> (Arc<Mouse>, Arc<Hands>, Arc<Eyes>, Arc<beside::Beside>) {
    let m = Arc::<Mouse>::default();
    let (h, e, b) = beside::with(always, Box::new(Theirs(m.clone())));
    h.starts();
    h.begin();
    (m, h, e, b)
}
impl Mouse { fn quiet_for(&self) -> f64 { now() - *self.used.lock() } }
fn look(eyes: &Eyes) -> dive_types::View { eyes.look(3.0, None, &[]) }
#[track_caller]
fn at(all: &[Element], name: &str) -> (f64, f64) {
    all.iter().find(|e| e.name == name && e.role != "text").unwrap_or_else(|| panic!("no {name} in {:?}", all.iter().map(|e| (&e.role, &e.name)).collect::<Vec<_>>())).center()
}

// --- windows of the usual kind --------------------------------------------------

static PRESSED: AtomicIsize = AtomicIsize::new(0);
unsafe extern "system" fn proc(h: HWND, m: u32, a: WPARAM, b: LPARAM) -> LRESULT {
    unsafe {
        if m == WM_COMMAND && a.0 & 0xFFFF == 1 { PRESSED.store(h.0 as isize, SeqCst); }
        DefWindowProcW(h, m, a, b)
    }
}
/// A window with a button and a field, on a thread of its own.
fn window(title: &str, at: (i32, i32, i32, i32)) -> isize { of(w!("DiveBeside"), title, at) }
fn of(class: windows::core::PCWSTR, title: &str, at: (i32, i32, i32, i32)) -> isize {
    let class = class.0 as usize;
    let (tx, rx) = std::sync::mpsc::channel();
    let title = HSTRING::from(title);
    std::thread::spawn(move || unsafe {
        let class = windows::core::PCWSTR(class as *const u16);
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc), lpszClassName: class, hbrBackground: HBRUSH((COLOR_WINDOW.0 + 1) as isize as _), ..Default::default() });
        let top = CreateWindowExW(Default::default(), class, &title, WS_OVERLAPPEDWINDOW, at.0, at.1, at.2, at.3, None, None, None, None).unwrap();
        let add = |class, text, id: isize, y| CreateWindowExW(Default::default(), class, text, WS_CHILD | WS_VISIBLE | WS_TABSTOP, 20, y, 200, 40, Some(top), Some(HMENU(id as _)), None, None).unwrap();
        add(w!("BUTTON"), w!("Save"), 1, 20);
        add(w!("EDIT"), w!(""), 2, 80);
        let _ = ShowWindow(top, SW_SHOW);
        let _ = tx.send(top.0 as isize);
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).as_bool() { let _ = TranslateMessage(&m); DispatchMessageW(&m); }
    });
    rx.recv().unwrap()
}
/// Two small ones that belong to it, shown over everything without taking the keyboard, as a browser does with a list or a note about a download. The second lies on the first.
fn notes(of: isize) -> [isize; 2] {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || unsafe {
        for (name, over) in [(w!("First"), WS_EX_TOOLWINDOW), (w!("Second"), WS_EX_TOPMOST | WS_EX_NOACTIVATE)] {
            let n = CreateWindowExW(over, w!("DiveBeside"), name, WS_POPUP, 120, 120, 200, 100, Some(h(of)), None, None, None).unwrap();
            let _ = SetWindowPos(n, Some(HWND_TOP), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW);
            let _ = tx.send(n.0 as isize);
        }
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).as_bool() { DispatchMessageW(&m); }
    });
    [rx.recv().unwrap(), rx.recv().unwrap()]
}
fn field(w: isize) -> String { win::held(unsafe { GetDlgItem(Some(h(w)), 2) }.unwrap().0 as isize) }

#[test]
fn it_goes_on_in_its_own_window() { there("it_goes_on_in_its_own_window", own_window) }
fn own_window() {
    let one = window("One", (60, 60, 500, 400));
    bring(one);
    let (m, h, eyes, b) = pair(false);
    let told = Arc::new(AtomicIsize::new(0));
    let t = told.clone();
    b.on_change(move |w| t.store(w, SeqCst));
    let v = look(&eyes);
    let (save, words) = (at(&v.elements, "Save"), v.elements.iter().find(|e| e.role == "edit").unwrap().center());
    // with the mouse, as long as nobody else wants it
    h.click(save.0, save.1, "left", 1, None).unwrap();
    assert_eq!((m.sent.load(SeqCst), h.aside(), PRESSED.load(SeqCst)), (2, 0, 0));
    // a bump
    let t = m.moves(120);
    nap(60);
    assert_eq!(h.check(), Ok(()));
    t.join().unwrap();
    assert_eq!(h.aside(), 0, "a bump does not take the mouse from it");
    // they want the mouse
    let t = m.moves(900);
    nap(60);
    let began = Instant::now();
    assert_eq!(h.check(), Ok(()));
    assert!(began.elapsed() < Duration::from_millis(500), "{:?}", began.elapsed());
    assert_eq!((h.aside(), told.load(SeqCst)), (one, one));
    // and go to another window, which covers this one
    let two = window("Two", (40, 40, 700, 600));
    m.clicked.store(true, SeqCst);
    bring(two);
    let sent = m.sent.load(SeqCst);
    let v = look(&eyes);
    assert_eq!((v.title.as_str(), v.hwnd), ("One", one));
    assert!(v.elements.iter().any(|e| e.name == "Save"), "{:?}", v.elements);
    assert_eq!(eyes.name_at(save.0 as i32, save.1 as i32).as_deref(), Some("Save"));
    h.click(save.0, save.1, "left", 1, None).unwrap();
    soon("the button in the covered window", || PRESSED.load(SeqCst) == one);
    h.click(words.0, words.1, "left", 1, None).unwrap();
    h.type_text("Written beside").unwrap();
    soon("the field in the covered window", || field(one) == "Written beside");
    h.keys("home").unwrap();
    h.keys("shift+end").unwrap();
    h.type_text("New").unwrap();
    nap(500);
    assert_eq!(field(one), "New");
    t.join().unwrap();
    assert_eq!((m.sent.load(SeqCst), field(two).as_str(), apart::front()), (sent, "", two), "nothing went to them");
    // a window it asks for stays behind theirs
    let three = window("Three", (100, 100, 400, 300));
    bring(two);
    h.focus(three).unwrap();
    assert_eq!((h.aside(), eyes.front(), apart::front()), (three, three, two));
    // the next command begins with the mouse again, once they have been still
    h.ends();
    assert_eq!(h.aside(), 0);
    m.rests(5.0);
    h.starts();
    assert_eq!((h.aside(), eyes.front()), (0, two));
}

/// A window like the one of Parsec, which only passes on what really comes from the mouse and the keyboard.
#[test]
fn another_computer_gets_the_real_mouse() { there("another_computer_gets_the_real_mouse", another) }
fn another() {
    let (one, far) = (window("One", (700, 60, 500, 400)), of(w!("MTY_Window"), "Their friend", (60, 60, 500, 400)));
    bring(far);
    let (m, h, eyes, _b) = pair(false);
    let save = at(&look(&eyes).elements, "Save");
    let sent = || std::mem::take(&mut *m.up.lock());
    // they had the mouse as they said it, and let go of it then
    h.ends();
    m.uses();
    h.starts();
    assert_eq!(h.aside(), far);
    let t = Instant::now();
    h.click(save.0, save.1, "left", 1, None).unwrap();
    assert!((250..1500).contains(&t.elapsed().as_millis()), "{:?}", t.elapsed());
    assert_eq!((h.aside(), sent(), (m.x.load(SeqCst), m.y.load(SeqCst))), (0, vec![2, 4], (save.0 as i32, save.1 as i32)));
    // each letter is a key, because the other computer is told which key it was
    h.type_text("Hi b").unwrap();
    assert_eq!(sent(), [0x10, 0x48, 0x48, 0x10, 0x49, 0x49, 0x20, 0x20, 0x42, 0x42].map(|k| 1000 + k));
    assert!(matches!(h.type_text("so \u{1F600}"), Err(Fault::Failed(e)) if e.contains("cannot be typed with one")));
    assert_eq!(sent(), [0u32; 0]);
    // these would open something here
    for k in ["win+r", "win", "alt+tab", "ctrl+esc", "alt+f4"] { assert!(matches!(h.keys(k), Err(Fault::Failed(e)) if e.contains("their own one")), "{k}"); }
    for k in ["win+d", "alt+tab"] { assert!(matches!(h.press(k, 1, 300), Err(Fault::Failed(e)) if e.contains("their own one")), "{k} for a while"); }
    let far_off = |r: dive_types::Result| matches!(r, Err(Fault::Failed(e)) if e.contains("their own one"));
    assert!(far_off(h.click(save.0, save.1, "left", 1, Some("win"))) && far_off(h.drag(&[save, (save.0 + 60.0, save.1)], "left", Some("win"))));
    assert_eq!(sent(), [0u32; 0]);
    h.press("w", 1, 30).unwrap();
    assert_eq!(sent(), [1000 + 0x57; 2]);
    h.keys("ctrl+a").unwrap();
    assert_eq!(sent(), [0x11, 0x41, 0x41, 0x11].map(|k| 1000 + k));
    // it is carried there once, also when it gets the mouse only then
    h.ends();
    m.uses();
    h.starts();
    h.drag(&[save, (save.0 + 60.0, save.1 + 40.0)], "left", None).unwrap();
    assert_eq!(sent(), [2, 4]);
    // as long as they go on it says what it needs, and nothing goes astray
    let t = m.moves(5000);
    nap(200);
    let began = Instant::now();
    let said = h.click(save.0, save.1, "left", 1, None);
    assert!(matches!(&said, Err(Fault::Failed(e)) if e.contains("let go of the mouse")), "{said:?}");
    assert!(began.elapsed() < Duration::from_millis(4200), "{:?}", began.elapsed());
    assert_eq!((sent(), PRESSED.load(SeqCst)), (vec![], 0));
    // stop is heard while it waits
    h.ends();
    h.starts();
    let (stops, began) = (h.clone(), Instant::now());
    std::thread::spawn(move || { nap(200); stops.stop() });
    assert_eq!(h.click(save.0, save.1, "left", 1, None), Err(Fault::Stopped));
    assert!(began.elapsed() < Duration::from_millis(600), "{:?}", began.elapsed());
    t.join().unwrap();
    // asked for while they are in another window: it comes up once they are still
    h.ends();
    bring(one);
    m.uses();
    h.starts();
    h.begin();
    h.focus(far).unwrap();
    h.click(save.0, save.1, "left", 1, None).unwrap();
    assert_eq!((h.aside(), apart::front(), sent()), (0, far, vec![2, 4]));
    // what is done beside a task never takes the mouse
    let (m, h, ..) = pair(true);
    m.rests(100.0);
    let said = h.click(save.0, save.1, "left", 1, None);
    assert!(matches!(&said, Err(Fault::Failed(e)) if e.contains("main task")), "{said:?}");
    assert_eq!(m.sent.load(SeqCst), 0);
}

#[test]
fn whose_window_it_is() { there("whose_window_it_is", whose) }
fn whose() {
    let (one, two) = (window("One", (60, 60, 500, 400)), window("Two", (600, 60, 500, 400)));
    bring(one);
    let (m, h, eyes, b) = pair(false);
    let save = at(&look(&eyes).elements, "Save");
    // they go to another window with the keyboard
    h.click(save.0, save.1, "left", 1, None).unwrap();
    nap(20);
    h.touched();
    bring(two);
    assert_eq!(h.check(), Ok(()));
    assert_eq!((h.aside(), b.window()), (one, one));
    // a click in their own window is none of its business
    m.set(700, 300);
    m.clicked.store(true, SeqCst);
    assert_eq!(h.check(), Ok(()));
    // the first click brings its window to the front, to look at it. The next one does something there: it goes on, after another look
    m.set(200, 300);
    m.pressed.store(true, SeqCst);
    nap(60);
    bring(one);
    m.pressed.store(false, SeqCst);
    nap(100);
    let since = now() - 0.2;
    assert!(h.check().is_ok() && h.meddled(since) != Ok(Some(true)));
    m.uses();
    m.clicked.store(true, SeqCst);
    soon("the click in its window", || h.meddled(since) == Ok(Some(true)));
    assert!(m.quiet_for() > 0.7, "it waits until they are done");
    assert_eq!((h.check(), h.stopped(), h.meddled(now())), (Ok(()), false, Ok(None)));
    h.ends();

    // while one works in a window, what is done beside it keeps out of there
    bring(one);
    let (_, h, eyes, _) = pair(false);
    h.click(save.0, save.1, "left", 1, None).unwrap();
    let (_, side, seen, _) = pair(true);
    assert_eq!((seen.front(), side.aside()), (one, one));
    assert!(matches!(side.keys("a"), Err(Fault::Failed(e)) if e.contains("other task")));
    assert!(matches!(seen.set_value(120, 160, "2026-12-24"), Err(Fault::Failed(e)) if e.contains("other task")));
    assert_eq!(field(one), "");
    side.focus(two).unwrap();
    assert_eq!((h.aside(), eyes.front(), apart::front()), (one, one, two), "the task stays in its window when another comes to the front");
    side.click(700.0, 300.0, "left", 1, None).unwrap();
    // and a drag that they interrupt is called off, and done again without the mouse
    side.ends();
    h.ends();
    bring(one);
    let (m, h, ..) = pair(false);
    let t = { let m = m.clone(); std::thread::spawn(move || { nap(150); m.moves(500).join().unwrap() }) };
    h.drag(&[(200.0, 300.0), (400.0, 350.0)], "left", None).unwrap();
    t.join().unwrap();
    assert_eq!((h.aside(), &m.up.lock()[..]), (one, &[2, 1027, 1027, 4][..]));
    h.ends();

    // while it thinks they open something with a quick click, and do nothing more: that window is theirs
    bring(one);
    let (m, h, ..) = pair(false);
    h.click(save.0, save.1, "left", 1, None).unwrap();
    nap(50);
    m.pressed.store(true, SeqCst);
    nap(60);
    m.pressed.store(false, SeqCst);
    let three = window("Three", (300, 100, 500, 400));
    bring(three);
    nap(400);
    assert_eq!((h.check(), h.aside()), (Ok(()), one));
    h.type_text("words").unwrap();
    nap(200);
    assert_eq!((field(three).as_str(), apart::front()), ("", three));
    h.ends();

    // without a click it is the one that its own step has opened
    bring(one);
    let (_, h, eyes, _) = pair(false);
    h.click(save.0, save.1, "left", 1, None).unwrap();
    let four = window("Four", (300, 100, 500, 400));
    bring(four);
    nap(100);
    assert_eq!((h.check(), h.aside(), eyes.front()), (Ok(()), 0, four));
    h.ends();
}

#[test]
fn nothing_they_do_ends_it() { there("nothing_they_do_ends_it", goes_on) }
fn goes_on() {
    let (one, two) = (window("One", (60, 60, 500, 400)), window("Two", (100, 100, 700, 600)));
    bring(one);
    let (m, h, eyes, b) = pair(false);
    let (save, words) = { let v = look(&eyes); (at(&v.elements, "Save"), v.elements.iter().find(|e| e.role == "edit").unwrap().center()) };
    h.ends();
    // they are moving the mouse as the command begins: it does not touch it
    m.uses();
    h.starts();
    h.begin();
    assert_eq!((h.aside(), eyes.front()), (one, one));
    h.click(words.0, words.1, "left", 1, None).unwrap();
    m.uses();
    h.type_text("Not with your keys").unwrap();
    soon("the field", || field(one) == "Not with your keys");
    assert_eq!(m.sent.load(SeqCst), 0);
    // they have come to rest, and its window is in front: now with the real mouse
    m.rests(3.1);
    h.click(save.0, save.1, "left", 1, None).unwrap();
    assert_eq!((h.aside(), m.sent.load(SeqCst)), (0, 2));
    // they type in it: it steps aside, waits and says so once
    let since = now();
    m.uses();
    h.touched();
    soon("aside", || h.aside() == one);
    assert_eq!(h.meddled(since), Ok(Some(true)));
    assert!(m.quiet_for() > 0.7);
    // after they took it back it takes longer, until it has the mouse again
    m.rests(3.5);
    b.passes(3.5);
    h.click(save.0, save.1, "left", 1, None).unwrap();
    assert_eq!((h.aside(), m.sent.load(SeqCst)), (one, 2));
    m.rests(9.5);
    b.passes(9.5);
    h.click(save.0, save.1, "left", 1, None).unwrap();
    assert_eq!((h.aside(), m.sent.load(SeqCst)), (0, 4));
    h.ends();

    // it is typing a long text while they click somewhere else in the same window
    m.uses();
    h.starts();
    h.begin();
    h.click(words.0, words.1, "left", 1, None).unwrap();
    m.set(200, 300);
    nap(60);
    let t = { let m = m.clone(); std::thread::spawn(move || { nap(60); m.uses(); m.clicked.store(true, SeqCst) }) };
    let done = h.type_text(&"a few words ".repeat(400));
    assert!(matches!(&done, Err(Fault::Failed(e)) if e.starts_with(dive_desk::hands::MEDDLED) && e.contains(" of 4800 letters")), "{done:?}");
    t.join().unwrap();
    h.ends();

    // what they have in front is theirs: an app it opens or goes to stays behind
    bring(two);
    m.uses();
    h.starts();
    h.focus(one).unwrap();
    assert_eq!((h.aside(), apart::front()), (one, two));
    h.click(save.0, save.1, "left", 1, None).unwrap();
    m.rests(40.0);
    b.passes(30.0);
    h.click(save.0, save.1, "left", 1, None).unwrap();
    assert_eq!((h.aside(), apart::front()), (0, one), "they did nothing at all since the command began");
    h.ends();
    bring(two);
    m.uses();
    h.starts();
    h.focus(one).unwrap();
    nap(30);
    m.uses();
    h.click(save.0, save.1, "left", 1, None).unwrap();
    m.rests(0.02);
    for (rests, sounds, fills, at) in [(20.0, false, false, two), (61.0, true, false, two), (61.0, false, true, two), (61.0, false, false, one)] {
        b.passes(200.0);
        m.rests(rests);
        m.sounds.store(sounds, SeqCst);
        m.fills.store(fills, SeqCst);
        h.click(save.0, save.1, "left", 1, None).unwrap();
        assert_eq!((apart::front(), h.aside() == 0), (at, at == one), "{rests} {sounds} {fills}");
    }
    h.ends();
    // they only asked for the window: it comes to the front at the end, unless they type, or are in something that fills the screen
    for (types, fills, at) in [(true, false, two), (false, true, two), (false, false, one)] {
        bring(two);
        m.uses();
        m.fills.store(fills, SeqCst);
        h.starts();
        h.focus(one).unwrap();
        assert_eq!(apart::front(), two);
        if types { h.touched() }
        h.ends();
        assert_eq!(apart::front(), at, "{types} {fills}");
        nap(1600);
    }
    // they said that the mouse is theirs, so it stays theirs
    m.fills.store(false, SeqCst);
    m.rests(100.0);
    bring(one);
    h.starts();
    assert_eq!(h.aside(), 0);
    assert!(dive_types::Hands::step_aside(&*h));
    h.click(save.0, save.1, "left", 1, None).unwrap();
    assert_eq!(h.aside(), one);
    h.ends();
}

#[test]
fn their_window_stays_in_front() { there("their_window_stays_in_front", in_front) }
fn in_front() {
    let (one, two) = (window("One", (60, 60, 500, 400)), window("Two", (100, 100, 700, 600)));
    bring(one);
    let (m, h, eyes, b) = pair(false);
    let save = at(&look(&eyes).elements, "Save");
    h.click(save.0, save.1, "left", 1, None).unwrap();
    // they switch in the middle of a step, and nobody asks for it
    m.pressed.store(true, SeqCst);
    nap(60);
    bring(two);
    soon("aside without a look", || h.aside() == one);
    m.pressed.store(false, SeqCst);
    nap(700);
    // a step of its own brings its window to the front, and the next one comes before anybody looked
    for next in [false, true] {
        h.click(save.0, save.1, "left", 1, None).unwrap();
        bring(one);
        if next { h.click(save.0, save.1, "left", 1, None).unwrap(); }
        soon("theirs is in front again", || apart::front() == two);
        nap(120);
        assert_eq!((apart::front(), h.aside()), (two, one));
    }
    // what pops up from its window does not cover theirs, and it still sees it
    let [first, second] = notes(one);
    let order = || apart::shown().into_iter().filter(|w| [one, two, first, second].contains(w)).collect::<Vec<_>>();
    let t = Instant::now();
    while order() != [two, second, first, one] { assert!(t.elapsed() < Duration::from_secs(4), "{:?} over theirs, in front {:?}", order().iter().map(|w| win::title(*w)).collect::<Vec<_>>(), win::title(apart::front())); nap(20) }
    assert_eq!((apart::front(), h.aside()), (two, one));
    assert_eq!(b.layers(), [second, first, one]);
    for n in [first, second] { unsafe { let _ = PostMessageW(Some(win::h(n)), WM_CLOSE, WPARAM(0), LPARAM(0)); } }
    // they go there themselves, to look at it
    m.pressed.store(true, SeqCst);
    nap(60);
    bring(one);
    m.pressed.store(false, SeqCst);
    nap(500);
    assert_eq!((apart::front(), h.aside()), (one, one));
    assert!(!h.begin_in(one), "it is a command for the window in front");
    h.ends();
    // what they waited for has come true in the one, while they are in the other
    bring(two);
    assert!(h.begin_in(one));
    h.starts();
    h.begin();
    assert_eq!((h.aside(), eyes.front(), apart::front()), (one, one, two));
    h.click(save.0, save.1, "left", 1, None).unwrap();
    bring(one);
    soon("theirs is in front again", || apart::front() == two);
    h.ends();
    h.starts();
    assert_eq!((h.aside(), eyes.front()), (0, two), "only that one command");
    // "and now the other one": it goes back to where it was, and that stays behind too
    h.focus(one).unwrap();
    assert_eq!((h.aside(), apart::front()), (one, two));
    h.click(save.0, save.1, "left", 1, None).unwrap();
    h.ends();
    assert_eq!(apart::front(), two);
    // "show me that window"
    h.starts();
    h.focus(one).unwrap();
    h.ends();
    assert_eq!(apart::front(), one);
    // and after that it is a window like any other
    bring(two);
    h.starts();
    h.focus(one).unwrap();
    assert_eq!((h.aside(), apart::front()), (0, one));
    h.ends();
}
impl Mouse { fn set(&self, x: i32, y: i32) { self.x.store(x, SeqCst); self.y.store(y, SeqCst) } }

/// What came of the drag: 1 it was called off, 2 it was dropped where the real mouse is.
static CARRIED: AtomicUsize = AtomicUsize::new(0);
/// A window that hands what is dragged over to Windows, as far as one can tell from outside: another window of the same thread takes the mouse, until Escape or the button.
unsafe extern "system" fn hands_over(w: HWND, m: u32, a: WPARAM, b: LPARAM) -> LRESULT {
    unsafe {
        use windows::Win32::UI::Input::KeyboardAndMouse::{GetCapture, ReleaseCapture, SetCapture};
        let carrier = FindWindowW(w!("CLIPBRDWNDCLASS"), w!("Test")).unwrap_or_default();
        let over = |what| { let _ = ReleaseCapture(); CARRIED.store(what, SeqCst); };
        match m {
            WM_MOUSEMOVE if a.0 & 1 != 0 && w != carrier && CARRIED.load(SeqCst) == 0 => { SetCapture(carrier); }
            WM_KEYDOWN if w == carrier && a.0 == 0x1B => over(1),
            WM_LBUTTONUP if GetCapture() == carrier => over(2),
            _ => return DefWindowProcW(w, m, a, b),
        }
        LRESULT(0)
    }
}
#[test]
fn nothing_is_dropped_where_the_real_mouse_is() { there("nothing_is_dropped_where_the_real_mouse_is", dropped) }
fn dropped() {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || unsafe {
        for (class, title, style) in [(w!("DiveCarries"), w!("Files"), WS_OVERLAPPEDWINDOW | WS_VISIBLE), (w!("CLIPBRDWNDCLASS"), w!("Test"), WS_POPUP)] {
            RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(hands_over), lpszClassName: class, ..Default::default() });
            let _ = tx.send(CreateWindowExW(Default::default(), class, title, style, 60, 60, 500, 400, None, None, None, None).unwrap().0 as isize);
        }
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).as_bool() { DispatchMessageW(&m); }
    });
    let files = rx.recv().unwrap();
    rx.recv().unwrap();
    let two = window("Two", (100, 100, 700, 600));
    bring(files);
    let (_, h, ..) = pair(false);
    h.touched();
    bring(two);
    assert_eq!((h.check(), h.aside()), (Ok(()), files));
    let done = h.drag(&[(150.0, 200.0), (400.0, 300.0)], "left", None);
    assert!(matches!(&done, Err(Fault::Failed(e)) if e.contains("Nothing was moved")), "{done:?}");
    nap(100);
    assert_eq!(CARRIED.load(SeqCst), 1);
    // where the program does it by itself, a drag goes through
    h.drag(&[(150.0, 200.0), (400.0, 300.0)], "left", None).unwrap();
    assert_eq!(CARRIED.load(SeqCst), 1);
}

// --- a browser -----------------------------------------------------------------

#[test]
fn a_page_behind_another_window() {
    if browser::program().is_none() { return }
    // pages sleep while the screen is off, and the hidden desktop cannot turn it on
    let _on = (!apart::here()).then(|| { let on = light::Keep::on(); light::wake(); on });
    there("a_page_behind_another_window", page)
}
struct Browser(std::process::Child, std::path::PathBuf);
impl Drop for Browser {
    fn drop(&mut self) {
        let _ = std::process::Command::new("taskkill").args(["/T", "/F", "/PID", &self.0.id().to_string()]).output();
        for _ in 0..30 { if std::fs::remove_dir_all(&self.1).is_ok() { break } nap(100) }
    }
}
fn open(page: &str, title: &str, at: &str, size: &str, profile: &str) -> (Browser, isize) {
    let folder = std::env::temp_dir().join(format!("dive-beside-{profile}-{}", std::process::id()));
    let url = format!("file:///{}/tests/pages/{page}", env!("CARGO_MANIFEST_DIR").replace('\\', "/"));
    let b = std::process::Command::new(browser::program().unwrap()).args([format!("--user-data-dir={}", folder.display()), "--no-first-run".into(), "--no-default-browser-check".into(), "--disable-sync".into(), "--disable-popup-blocking".into(), format!("--window-position={at}"), format!("--window-size={size}"), "--new-window".into(), url]).spawn().unwrap();
    let find = || win::all().into_iter().find(|w| win::title(*w).starts_with(title)).unwrap_or(0);
    let t = Instant::now();
    while find() == 0 { assert!(t.elapsed() < Duration::from_secs(20), "no window {title}"); nap(50) }
    (Browser(b, folder), find())
}
fn page() {
    let (_one, a) = open("beside.html", "A {", "100,100", "1000,860", "a");
    let (_same, b) = open("over.html", "B {", "60,60", "1200,960", "a"); // of the same browser, which is the harder case
    let says = |w: isize, what: &str| { let t = Instant::now(); while !win::title(w).contains(what) { assert!(t.elapsed() < Duration::from_secs(4), "no {what} in {}\ntheirs: {}", win::title(w), win::title(b)); nap(20) } };
    bring(a);
    let (m, h, eyes, _) = pair(false);
    look(&eyes);
    h.touched();
    bring(b);
    nap(1500); // long enough for the browser to let the covered page sleep
    h.touched();
    assert_eq!(h.check(), Ok(()));
    assert_eq!(h.aside(), a);
    let v = look(&eyes);
    let p = |n: &str| at(&v.elements, n);
    // looks all the time whether something of the page covers theirs, also for a moment only
    static COVERED: AtomicUsize = AtomicUsize::new(0);
    static LOOKS: AtomicBool = AtomicBool::new(true);
    std::thread::spawn(move || while LOOKS.load(SeqCst) {
        COVERED.fetch_add((apart::shown().into_iter().find(|w| *w == a || *w == b) == Some(a)) as usize, SeqCst);
        std::thread::sleep(Duration::from_millis(1));
    });
    let click = |n: &str| {
        h.click(p(n).0, p(n).1, "left", 1, None).unwrap();
        assert!(apart::focus_of(b) == b, "after {n} what they type goes to {}, in front {}, open {:?}", win::title(apart::focus_of(b)), win::title(apart::front()), apart::shown().iter().map(|w| win::title(*w)).collect::<Vec<_>>());
    };
    click("Press");
    says(a, "\"p\":1");
    click("Name");
    h.type_text("Anna Lee").unwrap();
    says(a, "Anna Lee");
    assert_eq!(eyes.name_at(p("Press").0 as i32, p("Press").1 as i32).as_deref(), Some("Press"));
    assert_eq!(eyes.text_in(Some((p("Name").0 as i32, p("Name").1 as i32))).as_deref(), Some("Anna Lee"));
    assert_eq!(eyes.cursor_at(p("Name").0 as i32, p("Name").1 as i32), Some(true));
    assert_eq!(eyes.cursor_at(p("Notes").0 as i32, p("Notes").1 as i32), Some(false));
    h.keys("ctrl+a").unwrap();
    h.type_text("Bob").unwrap();
    says(a, "\"i\":\"Bob\"");
    click("Tick");
    says(a, "\"c\":true");
    click("Notes");
    h.type_text("line\nnext").unwrap();
    says(a, "line\\nnext");
    click("Letter");
    h.type_text("Dear you").unwrap();
    says(a, "Dear you");
    assert_eq!(eyes.set_value(p("Volume").0 as i32, p("Volume").1 as i32, "40").as_deref(), Ok("40"));
    says(a, "\"r\":\"40\"");
    if let Err(e) = eyes.set_value(p("Pick").0 as i32, p("Pick").1 as i32, "three") {
        // Edge does not open it while it is covered. What the error says to do works there
        assert!(e.to_string().contains("type the first words"), "{e}");
        click("Pick");
        nap(300);
        h.type_text("three").unwrap();
    }
    says(a, "\"s\":\"three\"");
    h.keys("tab").unwrap();
    says(a, "Tab");
    // the canvas and the row below it have no names: they lie under the letter
    let (x, y) = p("Letter");
    let stroke: Vec<_> = (0..12).map(|i| (x - 100.0 + i as f64 * 12.0, y + 60.0 + (i % 3) as f64 * 15.0)).collect();
    h.drag(&stroke, "left", None).unwrap();
    soon("a stroke", || !win::title(a).contains("\"stroke\":0"));
    // the label opens with one step and gets its words with the next
    assert!(h.together(true));
    h.click(x - 60.0, y + 90.0, "left", 2, None).unwrap();
    nap(300); // time enough for their window to come back too soon, and for the words to go there
    h.type_text("Print").unwrap();
    h.together(false);
    says(a, "\"label\":\"Print\"");
    assert!(apart::focus_of(b) == b, "they have their keyboard back");
    LOOKS.store(false, SeqCst);
    assert_eq!(COVERED.load(SeqCst), 0, "their window was covered for a moment");
    let row = v.elements.iter().find(|e| e.name.starts_with("row")).map(|e| (e.l as f64 + 80.0, e.center().1)).unwrap();
    // its button only shows under the mouse. One click in ten was lost once, so once is not enough
    for n in 1..=8 {
        h.move_to(row.0, row.1 + 120.0).unwrap();
        nap(40);
        h.click(row.0, row.1, "left", 1, None).unwrap();
        says(a, &format!("\"hov\":{n}"));
    }
    h.scroll(x, y, -4).unwrap();
    soon("the wheel", || !win::title(a).contains("\"y\":0,"));
    h.scroll(x, y, 30).unwrap();
    says(a, "\"y\":0,");
    // a page it opens is where it goes on, and theirs stays in front
    click("New window");
    soon("the new window", || win::title(eyes.front()).starts_with("Second"));
    for _ in 0..20 { eyes.front(); nap(30) }
    assert!(apart::front() == b, "in front: {}, order {:?}", win::title(apart::front()), apart::shown().iter().map(|w| win::title(*w)).collect::<Vec<_>>());
    h.focus(a).unwrap();
    assert_eq!((eyes.front(), apart::front()), (a, b));
    // a thing that would be carried by Windows itself stays where it is, and never lands on theirs
    let card = v.elements.iter().find(|e| e.name == "Card").unwrap().center();
    h.drag(&[card, p("Letter")], "left", None).unwrap();
    nap(300);
    let theirs = win::title(b);
    assert!(theirs.contains("\"i\":\"\"") && theirs.contains("\"wheel\":0") && theirs.contains("\"drops\":0"), "{theirs}");
    assert_eq!((m.sent.load(SeqCst), apart::front()), (0, b), "nothing went to them");
}

#[test]
fn a_dialog_over_a_page_does_not_keep_anybody_waiting() {
    if browser::program().is_none() { return }
    let _on = (!apart::here()).then(|| { let on = light::Keep::on(); light::wake(); on });
    there("a_dialog_over_a_page_does_not_keep_anybody_waiting", dialog)
}
fn dialog() {
    let (_one, w) = open("dialog.html", "Orders", "100,100", "1000,860", "d");
    bring(w);
    let eyes = Eyes::new();
    let read = || eyes.read(w, dive_desk::screen::screens()[0], 5.0).unwrap();
    soon("the page", || read().iter().any(|e| e.name == "Print"));
    let t = Instant::now();
    while !win::title(w).contains("dialog open") { assert!(t.elapsed() < Duration::from_secs(8)); nap(20) }
    nap(300);
    for _ in 0..2 {
        let (t, all) = (Instant::now(), read());
        assert!(all.iter().any(|e| e.name == "Save") && !all.iter().any(|e| e.name == "Print"), "only the dialog: {all:?}");
        assert!(t.elapsed() < Duration::from_millis(900), "read after {:?}", t.elapsed());
    }
    let (x, y) = at(&read(), "Kind");
    let t = Instant::now();
    assert_eq!(eyes.set_value(x as i32, y as i32, "pick up").as_deref(), Ok("Pick up"));
    assert!(t.elapsed() < Duration::from_millis(900), "chosen after {:?}", t.elapsed());
    soon("what it shows", || read().iter().any(|e| e.role == "combobox" && e.state.contains("Pick up")));
}
