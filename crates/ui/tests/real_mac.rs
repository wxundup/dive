//! The real windows on a Mac, far off every screen: what clicks and keys that are handed to them do, and how they look. The mouse, the keyboard and the clipboard of the user are left alone.
#[cfg(target_os = "macos")]
mod common;
#[cfg(not(target_os = "macos"))]
fn main() {}
#[cfg(target_os = "macos")]
fn main() {
    if std::env::args().any(|a| a == "--list") { return }
    std::panic::set_hook(Box::new(|p| { eprintln!("{p}"); std::process::exit(1) }));
    dive_mac::main_thread::run(|| {
        let only = std::env::args().skip(1).find(|a| !a.starts_with('-'));
        for (name, test) in mac::ALL {
            if only.as_ref().is_none_or(|o| name.contains(o.as_str())) {
                test();
                println!("{name} ... ok");
            }
        }
        std::process::exit(0)
    })
}

#[cfg(target_os = "macos")]
mod mac {
    use super::common::{settings, tasks};
    use dive_mac::{on_main, windows};
    use dive_types::{Value, json};
    use dive_ui::{Dot, Options, Ui, tray};
    use objc2::rc::Retained;
    use objc2::runtime::{AnyObject, Sel};
    use objc2::{MainThreadOnly, msg_send, sel};
    use objc2_app_kit::*;
    use objc2_core_foundation::{CFArray, CFRetained, CGPoint, CGRect, CGSize};
    use objc2_core_graphics::*;
    use objc2_foundation::{NSArray, NSRange, NSString};
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};

    pub const ALL: [(&str, fn()); 10] = [
        ("a_click_on_the_dot_opens_the_window", a_click_on_the_dot_opens_the_window), ("the_window_is_carried_and_pulled", the_window_is_carried_and_pulled), ("carried_over_the_screen", carried_over_the_screen), ("answers", answers),
        ("written_and_copied", written_and_copied), ("a_screen_reader_finds_it", a_screen_reader_finds_it), ("quiet_when_nothing_happens", quiet_when_nothing_happens),
        ("the_picture_fits_the_window_while_it_is_pulled", the_picture_fits_the_window_while_it_is_pulled), ("picked_in_the_menu", picked_in_the_menu), ("the_icon_shows_in_a_light_and_a_dark_bar", the_icon_shows_in_a_light_and_a_dark_bar),
    ];

    fn wait(ms: u64) { std::thread::sleep(Duration::from_millis(ms)) }
    fn until(what: &str, f: impl Fn() -> bool) {
        let t = Instant::now();
        while !f() {
            assert!(t.elapsed() < Duration::from_secs(10), "waited for {what}");
            wait(5);
        }
    }
    type Calls = Arc<Mutex<Vec<(String, Value)>>>;
    /// The window, what it called, and what it called at once.
    fn start(corner: (i32, i32), dpi: Option<u32>) -> (Ui, Calls, Calls) {
        let (calls, at_once): (Calls, Calls) = Default::default();
        let [a, b] = [&calls, &at_once].map(|c| { let c = c.clone(); Arc::new(move |name: &str, v: Value| c.lock().unwrap().push((name.to_string(), v))) });
        let ui = Ui::start(a, b, Options { corner: Some(corner), dpi, ..Default::default() });
        ui.send(settings(json!({})));
        until("the handles", || ui.seen().handles[0] != 0);
        behind();
        (ui, calls, at_once)
    }
    fn high() -> f64 { CGDisplayBounds(CGMainDisplayID()).size.height }
    /// Asks a window something on the main thread, where it lives.
    fn with<T>(h: isize, f: impl FnOnce(&NSWindow) -> T) -> T {
        on_main(|m| f(&NSApplication::sharedApplication(m).windowWithWindowNumber(h).expect("the window"))).unwrap()
    }
    fn is(h: isize) -> bool { on_main(|m| NSApplication::sharedApplication(m).windowWithWindowNumber(h).is_some()).unwrap() }
    /// Waits until nobody sees it. Asked before whether it is gone, so that a failure says whether it did not close or is only held by somebody.
    fn off(h: isize) { until("off the screen", || on_main(|m| NSApplication::sharedApplication(m).windowWithWindowNumber(h).is_none_or(|w| !w.isVisible())).unwrap()) }
    fn there(h: isize) -> bool { with(h, |w| w.isVisible()) }
    /// Whether it takes the mouse.
    fn takes(h: isize) -> bool { with(h, |w| w.isVisible() && !w.ignoresMouseEvents()) }
    fn at(h: isize) -> [i32; 4] {
        let r = with(h, |w| w.frame());
        let top = high() - r.origin.y - r.size.height;
        [r.origin.x, top, r.origin.x + r.size.width, top + r.size.height].map(|v| v.round() as i32)
    }
    /// The mouse, at a place on the screen. Only this window hears of it.
    fn mouse(h: isize, what: NSEventType, x: i32, y: i32, clicks: isize) {
        with(h, |w| {
            let at = w.convertPointFromScreen(CGPoint { x: f64::from(x) + 0.5, y: high() - f64::from(y) - 0.5 });
            let e = NSEvent::mouseEventWithType_location_modifierFlags_timestamp_windowNumber_context_eventNumber_clickCount_pressure(what, at, NSEventModifierFlags::empty(), 0.0, h, None, 0, clicks, 1.0).unwrap();
            let v = w.contentView().unwrap();
            match what {
                NSEventType::LeftMouseDown => v.mouseDown(&e),
                NSEventType::LeftMouseUp => v.mouseUp(&e),
                NSEventType::LeftMouseDragged => v.mouseDragged(&e),
                _ => v.mouseMoved(&e),
            }
        })
    }
    fn click(h: isize, x: i32, y: i32) {
        mouse(h, NSEventType::LeftMouseDown, x, y, 1);
        mouse(h, NSEventType::LeftMouseUp, x, y, 1);
    }
    /// A key, the way macOS hands it to the window that has the keyboard.
    fn key(h: isize, code: u16, letters: &str, held: NSEventModifierFlags, again: bool) {
        with(h, |w| {
            let s = NSString::from_str(letters);
            let e = NSEvent::keyEventWithType_location_modifierFlags_timestamp_windowNumber_context_characters_charactersIgnoringModifiers_isARepeat_keyCode(NSEventType::KeyDown, CGPoint::default(), held, 0.0, h, None, &s, &s, again, code).unwrap();
            if !w.performKeyEquivalent(&e) { w.contentView().unwrap().keyDown(&e) }
        })
    }
    const NONE: NSEventModifierFlags = NSEventModifierFlags::empty();
    const COMMAND: NSEventModifierFlags = NSEventModifierFlags::Command;
    const NOWHERE: NSRange = NSRange { location: objc2_foundation::NSNotFound as usize, length: 0 };
    fn view<T>(h: isize, f: impl FnOnce(&NSView) -> T) -> T { with(h, |w| f(&w.contentView().unwrap())) }
    /// What the keyboard of the user has made of keys.
    fn writes(h: isize, s: &str, over: NSRange) { view(h, |v| unsafe { msg_send![v, insertText: &*NSString::from_str(s), replacementRange: over] }) }
    fn does(h: isize, s: Sel) { view(h, |v| unsafe { msg_send![v, doCommandBySelector: s] }) }
    /// What an input method has so far, with the caret behind it.
    fn begins(h: isize, s: &str) {
        let at = NSRange::new(s.encode_utf16().count(), 0);
        view(h, |v| unsafe { msg_send![v, setMarkedText: &*NSString::from_str(s), selectedRange: at, replacementRange: NOWHERE] })
    }
    #[link(name = "CoreGraphics", kind = "framework")]
    unsafe extern "C" { fn CGWindowListCreateImageFromArray(at: CGRect, windows: &CFArray, how: u32) -> *mut CGImage; }
    /// What macOS shows of these windows, also off the screen, and nothing around them: how wide and high it is, and red, green, blue and how solid.
    fn photo(of: &[isize]) -> (usize, usize, Vec<u8>) {
        let everything = CGRect { origin: CGPoint { x: f64::INFINITY, y: f64::INFINITY }, size: CGSize::default() };
        let mut of: Vec<*const std::ffi::c_void> = of.iter().map(|h| *h as *const _).collect();
        // SAFETY: these are plain numbers, which nobody has to hold, and nobody else holds the picture
        let image = unsafe {
            let list = CFArray::new(None, of.as_mut_ptr(), of.len() as isize, std::ptr::null()).unwrap();
            CFRetained::from_raw(std::ptr::NonNull::new(CGWindowListCreateImageFromArray(everything, &list, 1)).expect("a picture of the window"))
        };
        let (wide, tall) = (CGImage::width(Some(&image)), CGImage::height(Some(&image)));
        let mut raw = vec![0u8; wide * tall * 4];
        let colors = unsafe { CGColorSpace::with_name(Some(kCGColorSpaceSRGB)) };
        let to = unsafe { CGBitmapContextCreate(raw.as_mut_ptr().cast(), wide, tall, 8, wide * 4, colors.as_deref(), CGImageAlphaInfo::PremultipliedLast.0) };
        CGContext::draw_image(to.as_deref(), CGRect { origin: CGPoint::default(), size: CGSize { width: wide as f64, height: tall as f64 } }, Some(&image));
        drop(to);
        (wide, tall, raw)
    }
    fn save(name: &str, h: isize) {
        if let Ok(to) = std::env::var("UI_SHOTS") {
            let (w, t, p) = photo(&[h]);
            image::save_buffer(format!("{to}/{name}.png"), &p, w as u32, t as u32, image::ExtendedColorType::Rgba8).unwrap();
        }
    }
    /// Ends the test when it was brought to the front, before it takes anything that is typed at this moment.
    fn behind() {
        wait(60); // macOS tells it a moment later
        let front = on_main(|_| NSWorkspace::sharedWorkspace().frontmostApplication().map(|a| a.processIdentifier())).unwrap();
        assert_ne!(front, Some(std::process::id() as i32), "the program that was in front stays there");
    }

    fn a_click_on_the_dot_opens_the_window() {
        let (ui, calls, _) = start((-9000, 80), None);
        let has = |name: &str, v: Value| calls.lock().unwrap().iter().any(|c| c.0 == name && c.1 == v);
        ui.send(json!({"type": "history", "tasks": tasks()}));
        let [dot, yes, no] = ui.seen().handles;
        for h in [dot, yes, no] {
            assert!(with(h, |w| w.level() == 1000 && !w.canBecomeKeyWindow()), "over all, and never with the keyboard");
            assert!(!takes(h), "nothing is there to click yet");
        }
        let place = [-9000, 40, -8960, 80];
        ui.dot(Dot { at: Some(place), ..Default::default() });
        until("the dot", || takes(dot) && at(dot) == place);
        assert!(!there(yes) && !there(no));
        assert_eq!(ui.seen().window, 0, "there is no window until it is opened");
        click(dot, -8980, 60);
        until("open", || ui.seen().open && has("panel", json!(true)));
        let h = ui.seen().window;
        until("a picture", || ui.seen().drawn > 0 && there(h));
        assert!(!with(h, |w| w.isKeyWindow()), "a test never takes the keyboard");
        behind();
        let f = ui.seen().frame.unwrap();
        assert_eq!(f, [-9000, 80, -8520, 720]);
        // it is really there, and looks as it should
        wait(900);
        save("open", h);
        let (w, t, p) = photo(&[h]);
        let k = w as f32 / (480.0 + 28.0);
        assert!(t as f32 == (640.0 + 28.0) * k && k >= 1.0, "{w} {t}");
        let dot_at = |x: f32, y: f32| { let i = (((y + 14.0) * k) as usize * w + ((x + 14.0) * k) as usize) * 4; [p[i], p[i + 1], p[i + 2], p[i + 3]] };
        let near = |a: [u8; 4], b: [u8; 4]| a.iter().zip(b).all(|(a, b)| a.abs_diff(b) <= 3);
        assert!(near(dot_at(240.0, 6.0), [255, 84, 38, 255]), "the head is orange: {:?}", dot_at(240.0, 6.0));
        assert_eq!(dot_at(-13.0, -13.0)[3], 0, "nothing around it");
        // keys
        writes(h, "next täb", NOWHERE);
        does(h, sel!(insertNewline:));
        until("run", || has("run", json!("next täb")));
        {
            let all = calls.lock().unwrap();
            let at = |name: &str, v: Value| all.iter().position(|c| c.0 == name && c.1 == v);
            assert!(at("panel", json!(false)) < at("run", json!("next täb")), "closed before it runs");
        }
        until("closed", || !ui.seen().open);
        off(h);
        until("gone", || !is(h));
        // a click opens it, the next closes it, and the second half of a double click does nothing
        wait(400);
        click(dot, -8980, 60);
        click(dot, -8980, 60);
        until("open again", || ui.seen().open);
        wait(400);
        assert!(ui.seen().open);
        click(dot, -8980, 60);
        until("closed", || !ui.seen().open);
        // and so does Command W
        ui.open();
        until("open", || ui.seen().open);
        key(ui.seen().window, 13, "w", COMMAND, false);
        until("closed", || !ui.seen().open);
        // and Escape, which may be asked for in two ways
        for on_a_button in [false, true] {
            ui.open();
            until("open", || ui.seen().open);
            let h = ui.seen().window;
            if on_a_button { does(h, sel!(insertTab:)) }
            key(h, 53, "\u{1b}", NONE, false);
            until("closed", || !ui.seen().open);
        }
        let t = Instant::now();
        drop(ui);
        assert!(t.elapsed() < Duration::from_secs(3));
        until("all gone", || !is(dot));
    }
    /// It opens out of the dot, is carried by its head and pulled larger at an edge, and the shape is away as long as it is there.
    fn the_window_is_carried_and_pulled() {
        let (ui, _, at_once) = start((-14_000, 80), None);
        ui.dot(Dot { at: Some([-13_600, 600, -13_570, 630]), r: 8.0, ..Default::default() });
        ui.open();
        until("open", || ui.seen().open);
        let h = ui.seen().window;
        let tucks = || at_once.lock().unwrap().iter().filter(|c| c.0 == "tuck").map(|c| c.1 == true).collect::<Vec<_>>();
        until("tucked", || tucks() == [true]);
        wait(900);
        assert_eq!(ui.seen().frame, Some([-14_000, 80, -13_520, 720]));
        assert_eq!(at(h), [-14_014, 66, -13_506, 734], "with room for its shadow, and no more");
        let drag = |from: (i32, i32), to: (i32, i32)| {
            let was = ui.seen().frame;
            mouse(h, NSEventType::LeftMouseDown, from.0, from.1, 1);
            mouse(h, NSEventType::LeftMouseDragged, to.0, to.1, 1);
            until("the mouse was seen", || ui.seen().frame != was);
            mouse(h, NSEventType::LeftMouseUp, to.0, to.1, 1);
            wait(80);
            let f = ui.seen().frame.unwrap();
            assert_eq!(at(h), [f[0] - 14, f[1] - 14, f[2] + 14, f[3] + 14], "the window is where it says");
            f
        };
        // between the words and the buttons of the head
        assert_eq!(drag((-13_700, 88), (-13_650, 118)), [-13_950, 110, -13_470, 750]);
        assert_eq!(drag((-13_469, 400), (-13_409, 400)), [-13_950, 110, -13_410, 750]);
        save("larger", h);
        assert_eq!(drag((-13_409, 400), (-13_900, 400)), [-13_950, 110, -13_550, 750], "never too small");
        // a program that lays out all windows moves it
        with(h, |w| w.setFrame_display(CGRect { origin: CGPoint { x: -13_000.0, y: high() - 900.0 }, size: w.frame().size }, true));
        until("moved", || ui.seen().frame.is_some_and(|f| f[0] == -12_986 && f[3] == 886));
        key(h, 13, "w", COMMAND, false);
        off(h);
        until("gone", || !is(h));
        assert_eq!(tucks(), [true, false], "the shape is back before it goes");
    }
    /// macOS changes the window and what is in it at different times, if nobody sees to it. Then the edge that stands still would shake.
    fn the_picture_fits_the_window_while_it_is_pulled() {
        let (ui, ..) = start((-14_000, 80), None);
        ui.open();
        until("open", || ui.seen().open);
        let h = ui.seen().window;
        wait(900);
        // a window behind it that stays as it is, through the head
        let back = on_main(|m| {
            let at = CGRect { origin: CGPoint { x: -14_400.0, y: high() - 900.0 }, size: CGSize { width: 960.0, height: 900.0 } };
            let w = unsafe { NSWindow::initWithContentRect_styleMask_backing_defer(NSWindow::alloc(m), at, NSWindowStyleMask::Borderless, NSBackingStoreType::Buffered, false) };
            unsafe { w.setReleasedWhenClosed(false) };
            w.setBackgroundColor(Some(&NSColor::whiteColor()));
            w.setAnimationBehavior(NSWindowAnimationBehavior::None);
            w.orderFrontRegardless();
            Retained::into_raw(w) as usize // the test ends with it
        }).unwrap();
        let behind = on_main(|_| unsafe { &*(back as *const NSWindow) }.windowNumber()).unwrap();
        until("the one behind", || windows::shown().iter().any(|w| w.id == behind));
        mouse(h, NSEventType::LeftMouseDown, -14_001, 400, 1);
        let pulls = std::thread::spawn(move || for n in 0..150 { mouse(h, NSEventType::LeftMouseDragged, -14_001 - n * 2, 400, 1); wait(6) });
        let (mut all, mut apart, mut lefts) = (0, 0, std::collections::HashSet::new());
        while !pulls.is_finished() {
            let (w, _, p) = photo(&[h, behind]);
            assert_eq!(w % 960, 0);
            let k = w / 960;
            // a row through the head of the window
            let p = &p[140 * k * w * 4..][..w * 4];
            let orange = |x: usize| p[x * 4] > 200 && p[x * 4 + 1] < 140;
            let (first, last) = ((0..w).find(|x| orange(*x)).unwrap(), (0..w).rev().find(|x| orange(*x)).unwrap());
            // the right edge stands still
            if last + 1 != 880 * k { apart += 1 }
            // its shadow is there up to its end
            assert!(p[(first - 10 * k) * 4] < 255 && p[(first - 12 * k) * 4] == 255, "{first} after {all} photos");
            all += 1;
            lefts.insert(first);
        }
        pulls.join().unwrap();
        // on a busy machine macOS now and then shows the new place one picture before what is in it, in whatever order it is told: 2 to 4 of 100 were seen
        assert!(apart * 10 <= all, "{apart} of {all} photos");
        assert!(lefts.len() > 10, "{} places in {all} photos", lefts.len());
    }
    /// Carried along with the mouse, let go elsewhere, and put back.
    fn carried_over_the_screen() {
        let (ui, calls, at_once) = start((-20_000, 80), None);
        let dot = ui.seen().handles[0];
        let all = dive_mac::screens::all()[0].area;
        let place = [-20_000, 40, -19_960, 80];
        ui.dot(Dot { at: Some(place), ..Default::default() });
        until("the dot", || takes(dot) && at(dot) == place);
        let drags = || at_once.lock().unwrap().iter().filter(|c| c.0 == "drag").map(|c| c.1.clone()).collect::<Vec<_>>();
        let spots = || calls.lock().unwrap().iter().filter(|c| c.0 == "spot").map(|c| c.1.clone()).collect::<Vec<_>>();
        let (down, moved, up) = (NSEventType::LeftMouseDown, NSEventType::LeftMouseDragged, NSEventType::LeftMouseUp);
        mouse(dot, down, -19_980, 60, 1);
        mouse(dot, moved, -19_979, 61, 1);
        wait(60);
        assert!(drags().is_empty(), "a hand that shakes a little does not carry it");
        let (cx, cy) = ((all.0 + all.2) / 2, (all.1 + all.3) / 2);
        for (x, y) in [(-19_000, 300), (-10_000, 400), (cx, cy)] { mouse(dot, moved, x, y, 1) }
        until("carried", || drags().last() == Some(&json!([cx, cy])));
        // what the glass says meanwhile must not take the window away from the mouse
        ui.dot(Dot { at: Some([-15_000, 40, -14_960, 80]), ..Default::default() });
        wait(60);
        assert_eq!(at(dot), place, "the window that has the mouse waits");
        assert!(spots().is_empty() && !ui.seen().open);
        mouse(dot, up, cx, cy, 1);
        until("let go", || drags().last() == Some(&Value::Null) && spots().len() == 1);
        let v = &spots()[0];
        assert!((v[0].as_f64().unwrap() - 0.5).abs() < 0.01 && (v[1].as_f64().unwrap() - 0.5).abs() < 0.01, "{v}");
        until("there", || at(dot)[0] == -15_000);
        assert!(!ui.seen().open, "carrying it is no click");
        // near to its first place it goes back there
        let free = on_main(|m| { let r = NSScreen::screens(m).firstObject().unwrap().visibleFrame(); ((r.origin.x + r.size.width) as i32, (high() - r.origin.y) as i32) }).unwrap();
        ui.dot(Dot { at: Some(place), ..Default::default() });
        until("the dot", || at(dot) == place);
        mouse(dot, down, -19_980, 60, 1);
        mouse(dot, moved, free.0 - 30, free.1 - 40, 1);
        mouse(dot, up, free.0 - 30, free.1 - 40, 1);
        until("home", || spots().len() == 2);
        assert_eq!(spots()[1], Value::Null);
        until("told", || at_once.lock().unwrap().iter().any(|c| c.0 == "home" && c.1["spot"].is_null() && c.1["on"].is_array()));
        // Dive's own mouse is about to click while they carry it: it is let go, and nothing lies in the way
        mouse(dot, down, -19_980, 60, 1);
        mouse(dot, moved, cx, cy, 1);
        until("carried", || drags().last() == Some(&json!([cx, cy])));
        let seen = || windows::shown().iter().any(|w| w.id == dot);
        assert!(seen());
        ui.give_way();
        assert!(!seen(), "macOS has taken it away when this comes back");
        until("let go", || drags().last() == Some(&Value::Null));
        until("there for the mouse again", || takes(dot));
        // a film fills the screen
        ui.dot(Dot { at: Some(place), hidden: true, ..Default::default() });
        until("gone", || !there(dot));
    }
    /// Yes and no next to a question, and a script that has to be read first.
    fn answers() {
        let (ui, calls, _) = start((-12_000, 80), Some(192));
        let last = || calls.lock().unwrap().last().cloned();
        let [_, yes, no] = ui.seen().handles;
        ui.dot(Dot { answers: Some([[-9000, 10, -8960, 40], [-8950, 10, -8920, 40]]), ..Default::default() });
        until("both", || takes(yes) && takes(no));
        click(yes, -8990, 20);
        wait(80);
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
        let ([l, t, r, b], h, f) = (ui.seen().allow.unwrap(), ui.seen().window, ui.seen().frame.unwrap());
        assert!(l > f[0] && t > f[1] && r < f[2] && b < f[3] && r - l > 40 && b - t == 40, "{l} {t} {r} {b} in {f:?}");
        wait(900);
        // two fingers slide the script along
        let before = photo(&[h]).2;
        let e = CGEvent::new_scroll_wheel_event2(None, CGScrollEventUnit::Pixel, 1, -120, 0, 0).unwrap();
        CGEvent::set_integer_value_field(Some(&e), CGEventField::ScrollWheelEventIsContinuous, 1);
        CGEvent::set_location(Some(&e), CGPoint { x: f64::from((f[0] + f[2]) / 2), y: f64::from(t - 120) });
        with(h, |w| w.contentView().unwrap().scrollWheel(&NSEvent::eventWithCGEvent(&e).unwrap()));
        wait(120);
        save("script", h);
        assert!(before != photo(&[h]).2, "it was slid along");
        calls.lock().unwrap().clear();
        click(h, (l + r) / 2, (t + b) / 2);
        until("allowed", || last() == Some(("answer".into(), json!(true))));
    }
    /// Letters, input methods, and what is copied.
    fn written_and_copied() {
        let (ui, calls, _) = start((-6000, 80), None);
        let ran = |s: &str| calls.lock().unwrap().iter().any(|c| c.0 == "run" && c.1 == s);
        let open = || {
            until("closed", || ui.seen().window == 0);
            ui.open();
            until("the window", || ui.seen().open && ui.seen().drawn > 0);
            ui.seen().window
        };
        ui.send(json!({"type": "state", "phase": "idle", "text": ""}));
        let h = open();
        let copied = || on_main(|_| NSPasteboard::generalPasteboard().changeCount()).unwrap();
        let before = copied();
        writes(h, "open näxt 日本 tab", NOWHERE);
        key(h, 0, "a", COMMAND, false);
        key(h, 7, "x", COMMAND, false);
        key(h, 9, "v", COMMAND, false);
        key(h, 9, "v", COMMAND, false);
        assert_eq!(copied(), before, "the clipboard of the user is left alone");
        for s in [sel!(deleteWordBackward:), sel!(deleteWordBackward:), sel!(moveToBeginningOfLine:), sel!(moveWordRightAndModifySelection:), sel!(deleteBackward:)] { does(h, s) }
        does(h, sel!(insertNewline:));
        until("what is left", || calls.lock().unwrap().iter().any(|c| c.0 == "run"));
        assert!(ran("näxt 日本 tabopen näxt"), "{:?}", calls.lock().unwrap());

        // Japanese: what is not finished can be seen, and is replaced by what is picked
        let h = open();
        writes(h, "go ", NOWHERE);
        for s in ["に", "にほ", "にほん"] { begins(h, s) }
        let (marked, selected, has): (NSRange, NSRange, bool) = view(h, |v| unsafe { (msg_send![v, markedRange], msg_send![v, selectedRange], msg_send![v, hasMarkedText]) });
        assert!(has && marked == NSRange::new(3, 3) && selected == NSRange::new(6, 0), "{marked:?} {selected:?}");
        // the list of words goes to where it is written
        let r: CGRect = view(h, |v| unsafe { msg_send![v, firstRectForCharacterRange: marked, actualRange: std::ptr::null_mut::<NSRange>()] });
        let f = ui.seen().frame.unwrap();
        let (x, y) = (r.origin.x, high() - r.origin.y);
        assert!(x > f64::from(f[0] + 30) && x < f64::from(f[0] + 120) && r.size.width > 20.0 && y > f64::from(f[1]) && y < f64::from(f[1] + 160), "{r:?} in {f:?}");
        wait(700);
        save("marked", h);
        // Return belongs to the input method now
        does(h, sel!(insertNewline:));
        wait(60);
        assert!(ui.seen().open);
        writes(h, "日本", NOWHERE);
        // a letter that is held, and then an accent is picked for it: it takes the place of the letter
        writes(h, "e", NOWHERE);
        writes(h, "é", NSRange::new(5, 1));
        let part: Option<Retained<objc2_foundation::NSAttributedString>> = view(h, |v| unsafe { msg_send![v, attributedSubstringForProposedRange: NSRange::new(3, 9), actualRange: std::ptr::null_mut::<NSRange>()] });
        assert_eq!(part.unwrap().string().to_string(), "日本é");
        does(h, sel!(insertNewline:));
        until("the task", || ran("go 日本é"));

        // one that is given up leaves nothing behind, and one that is only left stays
        let h = open();
        writes(h, "go on", NOWHERE);
        begins(h, "x");
        begins(h, "");
        begins(h, "!");
        view(h, |v| unsafe { let _: () = msg_send![v, unmarkText]; });
        does(h, sel!(insertNewline:));
        until("the task", || ran("go on!"));

        // an input method may help in the field and nowhere else
        let h = open();
        let helped = || view(h, |v| v.inputContext().is_some());
        until("in the field", helped);
        does(h, sel!(insertTab:));
        assert!(!helped(), "on a button");
        // where nothing is written keys do what they say themselves
        key(h, 48, "\t", NSEventModifierFlags::Shift, false);
        assert!(helped(), "and back");
    }
    /// VoiceOver finds the button at the shape and everything in the window, and can press it.
    fn a_screen_reader_finds_it() {
        let (ui, ..) = start((-16_000, 80), None);
        let dot = ui.seen().handles[0];
        ui.dot(Dot { at: Some([-16_100, 40, -16_060, 80]), ..Default::default() });
        until("the dot", || takes(dot));
        /// Everything below here, by its role, its name and where it is.
        fn all(of: &AnyObject, out: &mut Vec<(String, String, CGRect, Retained<AnyObject>)>) {
            let kids: Option<Retained<NSArray>> = unsafe { msg_send![of, accessibilityChildren] };
            for k in kids.into_iter().flatten() {
                let (role, name, at): (Option<Retained<NSString>>, Option<Retained<NSString>>, CGRect) = unsafe { (msg_send![&*k, accessibilityRole], msg_send![&*k, accessibilityTitle], msg_send![&*k, accessibilityFrame]) };
                all(&k, out);
                out.push((role.map_or(String::new(), |s| s.to_string()), name.map_or(String::new(), |s| s.to_string()), at, k));
            }
        }
        let found = |h: isize, role: &str, name: &str| view(h, |v| { let mut out = vec![]; all(v, &mut out); out.into_iter().find(|o| o.0 == role && o.1 == name).map(|o| (o.2, unsafe { msg_send![&*o.3, accessibilityPerformPress] })) });
        // nothing is told until somebody asks
        let list = |h: isize| view(h, |v| { let mut out = vec![]; all(v, &mut out); out.into_iter().map(|o| (o.0, o.1)).collect::<Vec<_>>() });
        until("the button", || found(dot, "AXButton", "Open Dive").is_some_and(|(at, pressed): (CGRect, bool)| {
            assert!((at.origin.x, at.size.width, at.size.height) == (-16_100.0, 40.0, 40.0) && high() - at.origin.y == 80.0, "{at:?}");
            pressed
        }));
        until("open", || ui.seen().open);
        let h = ui.seen().window;
        until("settings", || found(h, "AXRadioButton", "Settings").is_some_and(|(at, pressed): (CGRect, bool)| {
            let (f, x, y) = (ui.seen().frame.unwrap(), at.origin.x, high() - at.origin.y - at.size.height);
            assert!(at.size.width > 10.0 && x > f64::from(f[0]) && x < f64::from(f[2]) && y > f64::from(f[1] + 110) && y < f64::from(f[1] + 150), "{at:?} in {f:?}");
            pressed
        }));
        until("the page", || list(h).iter().any(|(_, name)| name == "Fast mode"));
    }
    /// What is picked in the menu of the icon. It is never shown here, because the menu bar is the user's.
    fn picked_in_the_menu() {
        let said: Calls = Default::default();
        let to = said.clone();
        on_main(move |_| {
            let menu = tray::Menu::new(Arc::new(move |name: &str, v: Value| to.lock().unwrap().push((name.to_string(), v))));
            for (listening, by_key) in [(true, false), (false, false), (false, true)] {
                menu.show(&tray::Face { awake: tray::dot(36, true), asleep: tray::dot(36, false), listening, by_key });
                let lines: Vec<_> = menu.all.itemArray().iter().map(|i| (i.title().to_string(), i.isEnabled())).collect();
                assert_eq!(lines[1], (if listening { "Stop listening" } else { "Start listening" }.to_string(), !by_key));
                assert_eq!((lines.len(), &*lines[0].0, &*lines[3].0), (4, "Open Dive", "Quit"));
                if !by_key { menu.all.performActionForItemAtIndex(1) }
            }
            menu.all.performActionForItemAtIndex(0);
            menu.all.performActionForItemAtIndex(3);
        });
        let all: Vec<_> = said.lock().unwrap().iter().map(|c| (c.0.clone(), c.1.clone())).collect();
        assert_eq!(all, [("listen".to_string(), json!(false)), ("listen".into(), json!(true)), ("open".into(), Value::Null), ("quit".into(), Value::Null)]);
    }
    /// macOS colors it, as it does in the menu bar: here in two windows that nobody sees.
    fn the_icon_shows_in_a_light_and_a_dark_bar() {
        for (look, ground, name) in [(unsafe { NSAppearanceNameAqua }, 1.0, "light"), (unsafe { NSAppearanceNameDarkAqua }, 0.0, "dark")] {
            let [awake, asleep] = [true, false].map(|awake| {
                let h = on_main(move |m| {
                    let at = CGRect { origin: CGPoint { x: -16_000.0, y: high() - 200.0 }, size: CGSize { width: 24.0, height: 24.0 } };
                    let w = unsafe { NSWindow::initWithContentRect_styleMask_backing_defer(NSWindow::alloc(m), at, NSWindowStyleMask::Borderless, NSBackingStoreType::Buffered, false) };
                    unsafe { w.setReleasedWhenClosed(false) };
                    w.setAppearance(NSAppearance::appearanceNamed(look).as_deref());
                    w.setBackgroundColor(Some(&NSColor::colorWithSRGBRed_green_blue_alpha(ground, ground, ground, 1.0)));
                    w.setAnimationBehavior(NSWindowAnimationBehavior::None);
                    w.setContentView(Some(&NSImageView::imageViewWithImage(&tray::picture(&tray::dot(36, awake)).unwrap(), m)));
                    w.orderFrontRegardless();
                    let n = w.windowNumber();
                    let _ = Retained::into_raw(w); // the test ends with it
                    n
                }).unwrap();
                until("the window", || windows::shown().iter().any(|w| w.id == h));
                wait(150);
                save(&format!("icon-{}-{}", name, if awake { "awake" } else { "asleep" }), h);
                let (w, tall, p) = photo(&[h]);
                p.chunks(4).filter(|c| (f64::from(c[0]) / 255.0 - ground).abs() > 0.35).count() as f32 / (w * tall) as f32
            });
            assert!(awake > 0.12 && asleep > 0.05 && asleep < awake * 0.7, "a dot and a short line in a {name} bar: {awake} {asleep}");
        }
    }
    /// A window that is still costs nothing: it draws only when something changes.
    fn quiet_when_nothing_happens() {
        let (ui, ..) = start((-15_000, 80), None);
        ui.open();
        until("a picture", || ui.seen().drawn > 0);
        // the caret of a window in front blinks twice a second
        wait(1200);
        let before = ui.seen().drawn;
        wait(1500);
        assert!(ui.seen().drawn - before <= 4, "{} pictures", ui.seen().drawn - before);
    }
}
