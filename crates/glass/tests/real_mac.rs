//! The real windows on a Mac, far off every screen, on a window of this test. Nothing on the real screen is touched or looked at.
#[cfg(not(target_os = "macos"))]
fn main() {}
#[cfg(target_os = "macos")]
fn main() {
    if std::env::args().any(|a| a == "--list") { return }
    std::panic::set_hook(Box::new(|p| { eprintln!("{p}"); std::process::exit(1) }));
    dive_mac::main_thread::run(|| {
        mac::on_real_windows();
        println!("on_real_windows ... ok");
        std::process::exit(0)
    })
}

#[cfg(target_os = "macos")]
mod mac {
    use std::cell::RefCell;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicI64, AtomicUsize, Ordering::Relaxed};
    use std::time::Duration;

    use dive_glass::cues::{Cue, Cues};
    use dive_glass::glass::{Mark, Show, World, bounds};
    use dive_glass::numbers::Tag;
    use dive_glass::one::{Mood, Say};
    use dive_glass::sketch::Area;
    use dive_glass::surface::clock;
    use dive_mac::windows::Win;
    use dive_types::{Area as Pixels, Picture};
    use objc2::rc::Retained;
    use objc2::{MainThreadMarker, MainThreadOnly};
    use objc2_app_kit::{NSBackingStoreType, NSColor, NSWindow, NSWindowStyleMask, NSWorkspace};
    use objc2_core_foundation::{CGPoint, CGRect, CGSize};
    use objc2_core_graphics::*;
    use parking_lot::Mutex;

    const ONE: Pixels = (-21000, 3000, -19000, 4200);
    const TWO: Pixels = (-19000, 3000, -17000, 4200);
    /// above everything else, as the glass is
    const ABOVE: i32 = 1000;

    fn wait(ms: u64) { std::thread::sleep(Duration::from_millis(ms)) }
    /// Waits for something that has to happen, for six seconds at most.
    fn until(name: &str, so: impl Fn() -> bool) {
        let end = clock() + 6.0;
        while !so() { assert!(clock() < end, "{name}"); wait(10) }
    }
    thread_local! {
        static HOST: RefCell<Option<Retained<NSWindow>>> = const { RefCell::new(None) };
    }
    fn high() -> f64 { CGDisplayBounds(CGMainDisplayID()).size.height }
    /// A plain window. It never takes the keyboard.
    fn host(at: Pixels) -> isize {
        dive_mac::on_main(|m: MainThreadMarker| {
            let r = CGRect { origin: CGPoint { x: at.0.into(), y: high() - f64::from(at.3) }, size: CGSize { width: (at.2 - at.0).into(), height: (at.3 - at.1).into() } };
            let w = unsafe { NSWindow::initWithContentRect_styleMask_backing_defer(NSWindow::alloc(m), r, NSWindowStyleMask::Borderless, NSBackingStoreType::Buffered, false) };
            unsafe { w.setReleasedWhenClosed(false) };
            w.setBackgroundColor(Some(&NSColor::whiteColor()));
            w.orderFrontRegardless();
            let n = w.windowNumber();
            HOST.set(Some(w));
            n
        }).unwrap()
    }
    fn with_host(f: impl FnOnce(&NSWindow)) { dive_mac::on_main(|_| HOST.with_borrow(|w| f(w.as_ref().unwrap()))).unwrap() }
    /// The windows of the glass that this process has now.
    fn sheets() -> Vec<Win> {
        dive_mac::windows::shown().into_iter().filter(|w| w.pid == std::process::id() as i32 && w.layer == ABOVE).collect()
    }
    #[link(name = "CoreGraphics", kind = "framework")]
    unsafe extern "C" { fn CGWindowListCreateImage(at: CGRect, list: u32, window: u32, how: u32) -> *mut CGImage; }
    /// What macOS shows of one window of ours, even off the screen, with two pixels for each point. Nothing for one that has just gone.
    fn photo(w: &Win) -> Picture {
        let none = Picture { w: 0, h: 0, rgb: vec![] };
        let everything = CGRect { origin: CGPoint { x: f64::INFINITY, y: f64::INFINITY }, size: CGSize::default() };
        // SAFETY: the window by itself, without its frame, and nobody else holds the picture
        let Some(image) = std::ptr::NonNull::new(unsafe { CGWindowListCreateImage(everything, 1 << 3, w.id as u32, 1) }).map(|i| unsafe { objc2_core_foundation::CFRetained::from_raw(i) }) else { return none };
        let (wide, tall) = (CGImage::width(Some(&image)), CGImage::height(Some(&image)));
        let mut raw = vec![0u8; wide * tall * 4];
        let colors = unsafe { CGColorSpace::with_name(Some(kCGColorSpaceSRGB)) };
        let to = unsafe { CGBitmapContextCreate(raw.as_mut_ptr().cast(), wide, tall, 8, wide * 4, colors.as_deref(), CGImageAlphaInfo::PremultipliedLast.0) };
        CGContext::draw_image(to.as_deref(), CGRect { origin: CGPoint::default(), size: CGSize { width: wide as f64, height: tall as f64 } }, Some(&image));
        drop(to);
        Picture { w: wide, h: tall, rgb: raw.chunks(4).flat_map(|p| [p[0], p[1], p[2]]).collect() }
    }
    fn save(name: &str, p: &Picture) {
        if let Ok(to) = std::env::var("GLASS_SHOTS") { image::save_buffer(format!("{to}/{name}.png"), &p.rgb, p.w as u32, p.h as u32, image::ExtendedColorType::Rgb8).unwrap() }
    }
    /// The window at a place, not counting the glass. macOS says that itself only for places on a screen.
    fn under(x: f64, y: f64) -> isize {
        dive_mac::windows::shown().into_iter().find(|w| w.layer < ABOVE && f64::from(w.area.0) <= x && x < f64::from(w.area.2) && f64::from(w.area.1) <= y && y < f64::from(w.area.3)).map_or(0, |w| w.id)
    }
    fn front() -> i32 { NSWorkspace::sharedWorkspace().frontmostApplication().map_or(0, |a| a.processIdentifier()) }

    pub fn on_real_windows() {
        let page = host((-20900, 3100, -20100, 3900));
        wait(60); // macOS tells it a moment later
        assert_ne!(front(), std::process::id() as i32, "the program that was in front stays there");
        let (owned, emptied) = (Arc::new(Mutex::new(std::collections::BTreeMap::<String, Pixels>::new())), Arc::new(AtomicUsize::new(0)));
        let (own, empty, hand) = (owned.clone(), emptied.clone(), Arc::new(Mutex::new((-20500, 3500, true))));
        let (mouse, touch) = (hand.clone(), AtomicI64::new(0));
        // the page is a made-up pattern that never changes
        let look = |r: Pixels| Picture { w: (r.2 - r.0) as usize, h: (r.3 - r.1) as usize, rgb: (0..(r.3 - r.1)).flat_map(|y| (0..(r.2 - r.0)).flat_map(move |x| [if (x / 7 * 31 + y / 5 * 17) % 11 < 3 { 40 } else { 250 }; 3])).collect() };
        let cues = Cues::new(World {
            screens: Box::new(|| vec![ONE, TWO]), scale: Box::new(|_| 1.0),
            own: Box::new(move |name, area| { match area { Some(a) => { own.lock().insert(name.into(), a); } None => { own.lock().remove(name); } } }),
            emptied: Box::new(move || { empty.fetch_add(1, Relaxed); }), mouse: Box::new(move || *mouse.lock()), touched: Box::new(move || touch.fetch_add(1, Relaxed) as u32),
            owner: Box::new(under), ..World::new(look, |_, _| Ok(vec![]))
        });
        let glass = &cues.glass;
        // how many points like this all our windows together show on a screen
        let count = |on: Pixels, is: fn([u8; 3]) -> bool| -> usize { sheets().iter().map(|h| {
            let (r, p) = (h.area, photo(h));
            let d = p.w as f64 / f64::from((r.2 - r.0).max(1));
            let many = (0..p.w * p.h).filter(|i| { let (x, y) = (r.0 + ((i % p.w) as f64 / d) as i32, r.1 + ((i / p.w) as f64 / d) as i32); on.0 <= x && x < on.2 && on.1 <= y && y < on.3 && is([p.rgb[i * 3], p.rgb[i * 3 + 1], p.rgb[i * 3 + 2]]) }).count();
            (many as f64 / d.max(1.0).powi(2)) as usize
        }).sum() };
        let orange: fn([u8; 3]) -> bool = |c| c[0] > 240 && (60..110).contains(&c[1]) && c[2] < 70;
        let what = |name: &'static str| until(name, || cues.one.seen().what == name);
        let small = || { let s = sheets(); s.len() == 1 && s[0].area.2 - s[0].area.0 < 200 };
        until("the dot is all there is", small);
        wait(100);
        let first = photo(&sheets()[0]);
        println!("dot window {:?}, picture {}x{}", sheets()[0], first.w, first.h);
        save("mac-dot", &first);
        let dot = count(ONE, orange) + count(TWO, orange);
        assert!((40..900).contains(&dot), "small: {dot} points");
        // a breath takes 3.3 seconds: it moves up and down, becomes larger and smaller, and there is exactly one all the time
        wait(1500);
        let breath: Vec<(f64, f64)> = (0..46).map(|_| {
            wait(70);
            let p = photo(&sheets()[0]);
            let rows: Vec<(usize, usize)> = (0..p.h).map(|y| (y, (0..p.w).filter(|x| { let i = (y * p.w + x) * 3; orange([p.rgb[i], p.rgb[i + 1], p.rgb[i + 2]]) }).count())).filter(|r| r.1 > 0).collect();
            assert!(!rows.is_empty() && rows.windows(2).all(|w| w[1].0 == w[0].0 + 1), "one dot: {rows:?}");
            ((rows[0].0 + rows[rows.len() - 1].0) as f64 / 2.0, rows.iter().map(|r| r.1).max().unwrap() as f64)
        }).collect();
        let range = |f: fn(&(f64, f64)) -> f64| breath.iter().map(f).fold(f64::MIN, f64::max) - breath.iter().map(f).fold(f64::MAX, f64::min);
        assert!((1.5..24.0).contains(&range(|b| b.0)) && (1.0..16.0).contains(&range(|b| b.1)), "{breath:?}");

        let mark = |shape: &str, area: Area, color: &str| Mark { shape: shape.into(), area: Some(area), color: Some(color.into()), ..Default::default() };
        // one circle, a highlight that was asked for later but lies under it, a word, and something on the other screen
        let mut label = mark("box", (-20800.0, 3500.0, -20600.0, 3560.0), "blue");
        label.label = Some("Read this".into());
        glass.show(Show { marks: vec![mark("circle", (-20800.0, 3300.0, -20600.0, 3360.0), "red"), mark("highlight", (-20820.0, 3280.0, -20580.0, 3380.0), "yellow"), label], hwnd: Some(page), words: None });
        glass.show(Show { marks: vec![mark("box", (-18500.0, 3500.0, -18300.0, 3600.0), "green")], ..Default::default() });
        until("both screens", || sheets().iter().any(|h| h.area == ONE) && sheets().iter().any(|h| h.area == TWO));
        wait(900);
        assert_ne!(front(), std::process::id() as i32, "the keyboard stayed where it was");
        for h in sheets() { save(&format!("mac real {:?}", h.area), &photo(&h)) }
        let (red, blue, green): (fn([u8; 3]) -> bool, fn([u8; 3]) -> bool, fn([u8; 3]) -> bool) = (|c| c[0] > 240 && (80..100).contains(&c[1]) && (65..90).contains(&c[2]), |c| c[2] > 200 && c[0] < 120, |c| c[1] > 180 && c[0] < 120);
        let found = (count(ONE, red), count(ONE, blue), count(TWO, green));
        assert!(found.0 > 500 && found.1 > 500 && found.2 > 500, "{found:?}");

        // it moves along with its window, and the one on the other screen stays
        let at = |i: usize| { let m = &glass.marks()[i]; let b = bounds(&m.look); (b.0 + m.dx, b.1 + m.dy) };
        with_host(|w| w.setFrameTopLeftPoint(CGPoint { x: -20840.0, y: high() - 3140.0 }));
        until("moves along", || at(0) == (-20740.0, 3340.0));
        assert_eq!(at(3), (-18500.0, 3500.0));
        wait(100);
        let whole = (-20812, 3292, -20468, 3448); // around the new place, with room for all of the ring
        assert!(count(whole, red) > 500 && count(whole, red) == count(ONE, red), "the whole ring is where the window is now: {} of {}", count(whole, red), count(ONE, red));
        assert!(count((-20812, 3340, -20785, 3400), red) > 20 && count((-20500, 3340, -20468, 3400), red) > 20, "nothing of it is cut off at the sides");
        // hidden with it, and it comes back with it
        with_host(|w| w.orderOut(None));
        until("hidden with its window", || count(ONE, red) == 0);
        with_host(|w| w.orderFrontRegardless());
        until("back with its window", || count(ONE, red) > 500);
        assert_eq!(emptied.load(Relaxed), 0);
        cues.show(Cue { k: "unmark".into(), ..Default::default() });
        until("cleared", || count(ONE, red) + count(TWO, green) == 0 && emptied.load(Relaxed) == 1);

        // --- what Dive does ---
        cues.one.say(Say::Mood(Mood::Works));
        cues.show(Cue { k: "click".into(), x: -20500.0, y: 3500.0, came: Some((-20700.0, 3400.0)), area: Some((-20560.0, 3480.0, -20440.0, 3520.0)), ..Default::default() });
        until("the triangle is at the button", || count((-20560, 3440, -20400, 3600), orange) > 150);
        assert!(owned.lock().contains_key("one"), "and Dive keeps it out of its own pictures");
        cues.one.say(Say::Mood(Mood::Asks));
        cues.show(Cue { k: "ask".into(), area: Some((-20600.0, 3600.0, -20450.0, 3650.0)), words: Some("Send it?".into()), ..Default::default() });
        what("asking");
        let yellow: fn([u8; 3]) -> bool = |c| c[0] > 240 && (190..220).contains(&c[1]) && c[2] < 70;
        until("the yellow dot beside the button", || count((-21000, 3400, -20100, 3850), yellow) > 40);
        wait(1000);
        assert_eq!((cues.one.seen().what, count(ONE, orange)), ("asking", 0), "stays until the answer, and there is no second one");
        cues.show(Cue { k: "clear".into(), ..Default::default() });
        cues.one.say(Say::Mood(Mood::Rest));
        what("resting");
        until("the dot is all there is", small);

        // --- numbers and the grid: one sheet on each screen that has any, which lets the mouse through ---
        let tag = |n: u32, x: f64| Tag { n, area: (x, 3500.0, x + 20.0, 3517.0) };
        cues.show(Cue { k: "numbers".into(), tags: vec![tag(1, -20600.0), tag(2, -20500.0), tag(3, -18500.0)], ..Default::default() });
        until("numbers on both screens", || sheets().len() == 3);
        wait(120);
        let numbers = sheets().into_iter().find(|h| h.area == (-20604, 3496, -20476, 3521)).expect("as large as they are");
        save("mac-numbers", &photo(&numbers));
        cues.show(Cue { k: "grid".into(), area: Some((-20600.0, 3400.0, -20300.0, 3700.0)), came: Some((-20700.0, 3500.0)), ..Default::default() });
        until("the grid in their place", || sheets().len() == 2);
        wait(120);
        for h in sheets() { save(&format!("mac grid {:?}", h.area), &photo(&h)) }
        cues.show(Cue { k: "hide".into(), ..Default::default() });
        until("taken away", || sheets().len() == 1);
        assert_ne!(front(), std::process::id() as i32, "the keyboard stayed where it was");
    }
}
