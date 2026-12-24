//! tests/glass_real.py: the real windows, far off every screen, on a window of this test. Nothing on the real screen is touched or looked at.
use std::sync::Arc;
use std::sync::atomic::{AtomicI64, AtomicUsize, Ordering::Relaxed};
use std::time::Duration;

use dive_glass::cues::{Cue, Cues};
use dive_glass::numbers::Tag;
use dive_glass::glass::{Mark, Show, World, bounds, owner};
use dive_glass::sketch::Area;
use dive_glass::surface::{clock, real_pixels};
use dive_types::{Area as Pixels, Picture};
use parking_lot::Mutex;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Storage::Xps::{PRINT_WINDOW_FLAGS, PrintWindow};
use windows::Win32::System::Threading::GetCurrentProcessId;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, w};

const ONE: Pixels = (-21000, 3000, -19000, 4200);
const TWO: Pixels = (-19000, 3000, -17000, 4200); // at 150%

fn wait(ms: u64) { std::thread::sleep(Duration::from_millis(ms)) }
/// Waits for something that has to happen, for three seconds at most.
fn until(name: &str, so: impl Fn() -> bool) {
    let end = clock() + 3.0;
    while !so() { assert!(clock() < end, "{name}"); wait(10) }
}

/// A plain window of its own thread. It never takes the keyboard.
fn host(at: Pixels) -> isize {
    let (tell, told) = std::sync::mpsc::channel();
    std::thread::spawn(move || unsafe {
        real_pixels();
        let h = CreateWindowExW(WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW, w!("STATIC"), w!("test page"), WS_POPUP | WS_DISABLED, at.0, at.1, at.2 - at.0, at.3 - at.1, None, None, None, None).unwrap();
        let _ = ShowWindow(h, SW_SHOWNOACTIVATE);
        tell.send(h.0 as isize).unwrap();
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).as_bool() { DispatchMessageW(&m); }
    });
    told.recv().unwrap()
}
/// The windows of the glass that this process has now.
fn sheets() -> Vec<HWND> {
    unsafe extern "system" fn one(h: HWND, to: LPARAM) -> BOOL {
        unsafe {
            let (mut name, mut of) = ([0u16; 32], 0);
            let n = GetClassNameW(h, &mut name) as usize;
            GetWindowThreadProcessId(h, Some(&mut of));
            if of == GetCurrentProcessId() && String::from_utf16_lossy(&name[..n]) == "DiveGlass" { (*(to.0 as *mut Vec<HWND>)).push(h) }
        }
        BOOL(1)
    }
    let mut out: Vec<HWND> = vec![];
    unsafe { let _ = EnumWindows(Some(one), LPARAM(&raw mut out as isize)); }
    out
}
fn rect(h: HWND) -> Pixels {
    let mut r = RECT::default();
    unsafe { let _ = GetWindowRect(h, &mut r); }
    (r.left, r.top, r.right, r.bottom)
}
/// What Windows shows of one window of ours, even off the screen.
fn photo(h: HWND) -> Picture {
    let r = rect(h);
    let (w, high) = (r.2 - r.0, r.3 - r.1);
    let mut raw = vec![0u8; (w * high * 4) as usize];
    unsafe {
        let screen = GetDC(None);
        let (dc, map) = (CreateCompatibleDC(Some(screen)), CreateCompatibleBitmap(screen, w, high));
        let old = SelectObject(dc, map.into());
        assert!(PrintWindow(h, dc, PRINT_WINDOW_FLAGS(2)).as_bool());
        SelectObject(dc, old);
        let mut info = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -high, biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() };
        GetDIBits(dc, map, 0, high as u32, Some(raw.as_mut_ptr().cast()), &mut info, DIB_RGB_COLORS);
        let _ = (DeleteObject(map.into()), DeleteDC(dc), ReleaseDC(None, screen));
    }
    Picture { w: w as usize, h: high as usize, rgb: raw.chunks(4).flat_map(|p| [p[2], p[1], p[0]]).collect() }
}
fn save(name: &str, p: &Picture) {
    if let Ok(to) = std::env::var("GLASS_SHOTS") { image::save_buffer(format!("{to}/{name}.png"), &p.rgb, p.w as u32, p.h as u32, image::ExtendedColorType::Rgb8).unwrap() }
}
fn front() -> isize { unsafe { GetForegroundWindow().0 as isize } }

#[test]
fn on_real_windows() {
    real_pixels();
    let page = host((-20900, 3100, -20100, 3900));
    let (owned, emptied) = (Arc::new(Mutex::new(std::collections::BTreeMap::<String, Pixels>::new())), Arc::new(AtomicUsize::new(0)));
    let (own, empty, hand) = (owned.clone(), emptied.clone(), Arc::new(Mutex::new((-20500, 3500, true))));
    let (mouse, touch) = (hand.clone(), AtomicI64::new(0));
    // the page is a made-up pattern that never changes
    let look = |r: Pixels| Picture { w: (r.2 - r.0) as usize, h: (r.3 - r.1) as usize, rgb: (0..(r.3 - r.1)).flat_map(|y| (0..(r.2 - r.0)).flat_map(move |x| [if (x / 7 * 31 + y / 5 * 17) % 11 < 3 { 40 } else { 250 }; 3])).collect() };
    let cues = Cues::new(World {
        screens: Box::new(|| vec![ONE, TWO]), scale: Box::new(|a| if a == TWO { 1.5 } else { 1.0 }),
        own: Box::new(move |name, area| { match area { Some(a) => { own.lock().insert(name.into(), a); } None => { own.lock().remove(name); } } }),
        emptied: Box::new(move || { empty.fetch_add(1, Relaxed); }), mouse: Box::new(move || *mouse.lock()), touched: Box::new(move || touch.fetch_add(1, Relaxed) as u32),
        ..World::new(look, |_, _| Ok(vec![]))
    });
    let glass = &cues.glass;
    assert!(sheets().is_empty(), "no window as long as nothing is shown");

    let mark = |shape: &str, area: Area, color: &str| Mark { shape: shape.into(), area: Some(area), color: Some(color.into()), ..Default::default() };
    // one circle, a highlight that was asked for later but lies under it, a word, and something on the other screen
    let mut label = mark("box", (-20800.0, 3500.0, -20600.0, 3560.0), "blue");
    label.label = Some("Read this".into());
    glass.show(Show { marks: vec![mark("circle", (-20800.0, 3300.0, -20600.0, 3360.0), "red"), mark("highlight", (-20820.0, 3280.0, -20580.0, 3380.0), "yellow"), label], hwnd: Some(page), words: None });
    glass.show(Show { marks: vec![mark("box", (-18500.0, 3500.0, -18300.0, 3600.0), "green")], ..Default::default() });
    until("two windows", || sheets().len() == 2);
    wait(900);
    let mut panes = sheets();
    panes.sort_by_key(|h| rect(*h).0);
    assert_eq!((rect(panes[0]), rect(panes[1])), (ONE, TWO), "each covers its screen exactly");
    for h in &panes {
        let how = unsafe { GetWindowLongW(*h, GWL_EXSTYLE) } as u32;
        for want in [WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW] { assert!(how & want.0 != 0, "{how:x}") }
        let mut hidden = 9;
        unsafe { GetWindowDisplayAffinity(*h, &mut hidden).unwrap() };
        assert_eq!(hidden, 0, "recordings show it");
    }
    assert!(!panes.iter().any(|h| h.0 as isize == front()), "the keyboard stayed where it was");
    assert_eq!(owner(-20700.0, 3330.0), page, "the mouse goes through");
    let (p, q) = (photo(panes[0]), photo(panes[1]));
    save("real-one", &p);
    save("real-two", &q);
    let count = |p: &Picture, is: fn([u8; 3]) -> bool| p.rgb.chunks(3).filter(|c| is([c[0], c[1], c[2]])).count();
    println!("red {}, yellow {}, blue {}, green {}", count(&p, |c| c[0] > 200 && c[1] < 120), count(&p, |c| c[0] > 60 && c[1] > 50 && c[2] < 40), count(&p, |c| c[2] > 200 && c[0] < 120), count(&q, |c| c[1] > 180 && c[0] < 120));
    assert!(count(&p, |c| c[0] > 200 && c[1] < 120) > 500 && count(&p, |c| c[2] > 200 && c[0] < 120) > 500 && count(&q, |c| c[1] > 180 && c[0] < 120) > 500);

    // it moves along with its window, and the one on the other screen stays
    let at = |i: usize| { let m = &glass.marks()[i]; let b = bounds(&m.look); (b.0 + m.dx, b.1 + m.dy) };
    unsafe { SetWindowPos(HWND(page as _), None, -20840, 3140, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE).unwrap() };
    until("moves along", || at(0) == (-20740.0, 3340.0));
    assert_eq!(at(3), (-18500.0, 3500.0));
    wait(100);
    let moved = photo(sheets().into_iter().find(|h| rect(*h) == ONE).unwrap());
    let column = |p: &Picture| p.rgb.chunks(3).position(|c| c[0] > 200 && c[1] < 120).map(|i| i / p.w).unwrap();
    assert!((column(&moved) as i32 - column(&p) as i32 - 40).abs() <= 1, "{} {}", column(&p), column(&moved));
    // hidden with it, and its window goes, too
    unsafe { let _ = ShowWindowAsync(HWND(page as _), SW_HIDE); }
    until("hidden with its window", || sheets().len() == 1);
    unsafe { let _ = ShowWindowAsync(HWND(page as _), SW_SHOWNOACTIVATE); }
    until("back with its window", || sheets().len() == 2);
    assert_eq!(emptied.load(Relaxed), 0);
    cues.show(Cue { k: "unmark".into(), ..Default::default() });
    until("cleared", || sheets().is_empty() && emptied.load(Relaxed) == 1);

    // --- the marks for what Dive does ---
    cues.show(Cue { k: "click".into(), x: -20500.0, y: 3500.0, came: Some((-20700.0, 3400.0)), area: Some((-20560.0, 3480.0, -20440.0, 3520.0)), ..Default::default() });
    until("outline and splash", || sheets().len() == 2);
    wait(120);
    let mut two = sheets();
    two.sort_by_key(|h| rect(*h).2 - rect(*h).0);
    assert_eq!((rect(two[0]), rect(two[1])), ((-20554, 3446, -20446, 3554), (-20576, 3464, -20424, 3536)));
    let (splash, outline) = (photo(two[0]), photo(two[1]));
    save("real-splash", &splash);
    save("real-outline", &outline);
    let accent = |c: [u8; 3]| c[0] > 150 && c[1] > 90 && c[1] < c[0] && c[2] < c[1];
    assert!(count(&splash, accent) > 100 && count(&outline, accent) > 300);
    assert_eq!(owned.lock().len(), 5);
    until("both leave", || sheets().is_empty() && owned.lock().is_empty());
    cues.show(Cue { k: "scroll".into(), x: -18000.0, y: 3500.0, dy: -3.0, ..Default::default() });
    until("arrows", || sheets().iter().any(|h| rect(*h) == (-18081, 3419, -17919, 3581))); // larger at 150%
    until("arrows leave", || sheets().is_empty());
    cues.show(Cue { k: "ask".into(), area: Some((-20600.0, 3400.0, -20000.0, 3900.0)), ..Default::default() });
    wait(1200);
    assert_eq!(sheets().len(), 1, "stays until the answer");
    save("real-ask", &photo(sheets()[0]));
    cues.show(Cue { k: "clear".into(), ..Default::default() });
    until("asked and answered", || sheets().is_empty() && owned.lock().is_empty());
    cues.show(Cue { k: "drag".into(), points: vec![(-20500.0, 3500.0), (-20300.0, 3600.0)], ..Default::default() });
    for i in 0..30 { *hand.lock() = (-20500 + i * 6, 3500 + i * 3, true); wait(16) }
    assert_eq!(rect(sheets()[0]), (-20526, 3474, -20274, 3626));
    let trail = photo(sheets()[0]);
    save("real-trail", &trail);
    assert!(count(&trail, accent) > 300);
    hand.lock().2 = false;
    until("let go", || sheets().is_empty());

    // --- numbers and the grid: one sheet on each screen that has any, which lets the mouse through ---
    let tag = |n: u32, x: f64| Tag { n, area: (x, 3500.0, x + 20.0, 3517.0) };
    cues.show(Cue { k: "numbers".into(), tags: vec![tag(1, -20600.0), tag(2, -20500.0), tag(3, -18500.0)], ..Default::default() });
    until("numbers on both screens", || sheets().len() == 2);
    wait(120);
    let mut two = sheets();
    two.sort_by_key(|h| rect(*h).0);
    assert_eq!(rect(two[0]), (-20604, 3496, -20476, 3521));
    save("real-numbers", &photo(two[0]));
    assert_eq!(owner(-20590.0, 3508.0), page, "the mouse goes through");
    cues.show(Cue { k: "grid".into(), area: Some((-20600.0, 3400.0, -20300.0, 3700.0)), came: Some((-20700.0, 3500.0)), ..Default::default() });
    until("the grid in their place", || sheets().len() == 1);
    wait(120);
    save("real-grid", &photo(sheets()[0]));
    cues.show(Cue { k: "hide".into(), ..Default::default() });
    until("taken away", || sheets().is_empty());
    assert!(!sheets().iter().any(|h| h.0 as isize == front()));
}
