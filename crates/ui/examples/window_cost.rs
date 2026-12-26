//! What the window costs on a Mac, far off every screen: how many pictures a second, how much of a processor core while it opens, is carried, sized and scrolled, and at rest.
#[cfg(not(target_os = "macos"))]
fn main() {}
#[cfg(target_os = "macos")]
fn main() {
    dive_mac::main_thread::run(|| {
        mac::all();
        std::process::exit(0)
    })
}
#[cfg(target_os = "macos")]
mod mac {
    use dive_mac::{later, on_main};
    use dive_types::{Value, json};
    use dive_ui::{Dot, Options, Ui};
    use objc2_app_kit::{NSApplication, NSEvent, NSEventModifierFlags, NSEventType};
    use objc2_core_foundation::CGPoint;
    use objc2_core_graphics::*;
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    fn wait(ms: f64) { std::thread::sleep(Duration::from_secs_f64(ms / 1000.0)) }
    /// Seconds of processor time so far.
    fn used() -> f64 {
        let mut u = unsafe { std::mem::zeroed::<libc::rusage>() };
        unsafe { libc::getrusage(libc::RUSAGE_SELF, &mut u) };
        [u.ru_utime, u.ru_stime].iter().map(|t| t.tv_sec as f64 + t.tv_usec as f64 / 1e6).sum()
    }
    fn mouse(h: isize, what: NSEventType, x: i32, y: i32) {
        later(move |m| {
            let w = NSApplication::sharedApplication(m).windowWithWindowNumber(h).unwrap();
            let at = w.convertPointFromScreen(CGPoint { x: f64::from(x), y: CGDisplayBounds(CGMainDisplayID()).size.height - f64::from(y) });
            let e = NSEvent::mouseEventWithType_location_modifierFlags_timestamp_windowNumber_context_eventNumber_clickCount_pressure(what, at, NSEventModifierFlags::empty(), 0.0, h, None, 0, 1, 1.0).unwrap();
            let v = w.contentView().unwrap();
            match what { NSEventType::LeftMouseDown => v.mouseDown(&e), NSEventType::LeftMouseUp => v.mouseUp(&e), NSEventType::LeftMouseDragged => v.mouseDragged(&e), _ => v.mouseMoved(&e) }
        });
    }
    fn slide(h: isize, x: i32, y: i32, by: i32) {
        later(move |m| {
            let e = CGEvent::new_scroll_wheel_event2(None, CGScrollEventUnit::Pixel, 1, -by, 0, 0).unwrap();
            CGEvent::set_integer_value_field(Some(&e), CGEventField::ScrollWheelEventIsContinuous, 1);
            CGEvent::set_location(Some(&e), CGPoint { x: f64::from(x), y: f64::from(y) });
            NSApplication::sharedApplication(m).windowWithWindowNumber(h).unwrap().contentView().unwrap().scrollWheel(&NSEvent::eventWithCGEvent(&e).unwrap());
        });
    }
    /// Command and W.
    fn close(h: isize) {
        on_main(|m| {
            let s = objc2_foundation::NSString::from_str("w");
            let e = NSEvent::keyEventWithType_location_modifierFlags_timestamp_windowNumber_context_characters_charactersIgnoringModifiers_isARepeat_keyCode(NSEventType::KeyDown, CGPoint::default(), NSEventModifierFlags::Command, 0.0, h, None, &s, &s, false, 13).unwrap();
            NSApplication::sharedApplication(m).windowWithWindowNumber(h).unwrap().performKeyEquivalent(&e);
        });
    }
    /// Does this for so long, again and again as often as fingers and mice say something.
    fn over(ui: &Ui, name: &str, ms: f64, mut f: impl FnMut(i32)) {
        let (from, cpu, t) = (ui.seen().drawn, used(), Instant::now());
        let mut n = 0;
        while t.elapsed().as_secs_f64() * 1000.0 < ms { f(n); n += 1; wait(8.0) }
        let (s, own) = (t.elapsed().as_secs_f64(), used() - cpu);
        let pictures = ui.seen().drawn - from;
        println!("{name:<28}{:7.1} pictures a second, {:6.2} % of a core, {:5.2} ms a picture", pictures as f64 / s, own / s * 100.0, own * 1000.0 / pictures.max(1) as f64);
    }
    pub fn all() {
        let t = Instant::now();
        let p = dive_ui::paint::Paint::new(false).unwrap();
        println!("the first Paint {:.1} ms", t.elapsed().as_secs_f64() * 1000.0);
        let t = Instant::now();
        drop(dive_ui::paint::Paint::new(false));
        println!("another {:.1} ms", t.elapsed().as_secs_f64() * 1000.0);
        drop(p);
        let ui = Ui::start(Arc::new(|_: &str, _: Value| ()), Arc::new(|_: &str, _: Value| ()), Options { corner: Some((-9000, 80)), dpi: Some(192), ..Default::default() });
        let tasks: Vec<Value> = (0..200).map(|n| json!({"at": 1.7e9 - 700.0 * n as f64, "command": format!("Write shopping list number {n} in Notes"), "steps": [], "result": "Done", "status": "done", "secs": 3.1})).collect();
        ui.send(json!({"type": "settings", "settings": {"mode": "wake", "wake": [{"say": "Hey Dive", "heard": []}], "model": "glm"}, "cloud": true, "claude": true, "commands": [], "keys": [], "mics": [], "memory": {"about": [], "habits": [], "recent": []}}));
        ui.send(json!({"type": "history", "tasks": tasks}));
        ui.send(json!({"type": "state", "phase": "idle", "text": "", "hint": "", "running": false}));
        ui.dot(Dot { at: Some([-8560, 670, -8530, 700]), r: 8.0, ..Default::default() });
        wait(500.0);
        over(&ui, "closed", 2000.0, |_| wait(200.0));
        let t = Instant::now();
        ui.open();
        while ui.seen().drawn == 0 { wait(0.2) }
        println!("from open to the first picture {:.1} ms", t.elapsed().as_secs_f64() * 1000.0);
        over(&ui, "opening", 460.0, |_| ());
        wait(600.0);
        over(&ui, "open and still", 4000.0, |_| wait(400.0));
        let h = ui.seen().window;
        if std::env::args().any(|a| a == "caret") { over(&ui, "still for longer", 8000.0, |_| wait(400.0)) }
        if std::env::args().any(|a| a == "scroll") { over(&ui, "scrolling for longer", 6000.0, |_| slide(h, -8760, 500, 1)) }
        over(&ui, "the mouse over it", 1500.0, |n| mouse(h, NSEventType::MouseMoved, -8960 + n * 2, 300 + n));
        over(&ui, "scrolling", 1500.0, |_| slide(h, -8760, 500, 9));
        mouse(h, NSEventType::LeftMouseDown, -8700, 88);
        over(&ui, "carried", 1500.0, |n| mouse(h, NSEventType::LeftMouseDragged, -8700 + n, 88 + n / 2));
        mouse(h, NSEventType::LeftMouseUp, -8700, 88);
        let f = ui.seen().frame.unwrap();
        mouse(h, NSEventType::LeftMouseDown, f[2] + 1, f[1] + 300);
        over(&ui, "sized", 1500.0, |n| mouse(h, NSEventType::LeftMouseDragged, f[2] + 1 + n, f[1] + 300));
        mouse(h, NSEventType::LeftMouseUp, f[2] + 1, f[1] + 300);
        ui.send(json!({"type": "state", "phase": "working", "text": "Looking", "hint": "", "running": true}));
        wait(400.0);
        over(&ui, "a task runs", 1500.0, |_| wait(50.0));
        ui.send(json!({"type": "state", "phase": "idle", "text": "", "hint": "", "running": false}));
        wait(300.0);
        close(h);
        over(&ui, "closing", 300.0, |_| ());
        wait(500.0);
        over(&ui, "closed again", 2000.0, |_| wait(200.0));
    }
}
