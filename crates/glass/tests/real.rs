#![cfg(windows)]
//! tests/glass_real.py: the real windows, far off every screen, on a window of this test. Nothing on the real screen is touched or looked at.
use std::sync::Arc;
use std::sync::atomic::{AtomicI64, AtomicUsize, Ordering::Relaxed};
use std::time::Duration;

use dive_glass::cues::{Cue, Cues};
use dive_glass::numbers::Tag;
use dive_glass::one::{Mood, Say};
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
/// Waits for something that has to happen, for six seconds at most.
fn until(name: &str, so: impl Fn() -> bool) {
    let end = clock() + 6.0;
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
/// What Windows shows of one window of ours, even off the screen. Nothing for one that has just gone.
fn photo(h: HWND) -> Picture {
    let r = rect(h);
    let (w, high) = ((r.2 - r.0).max(1), (r.3 - r.1).max(1));
    let mut raw = vec![0u8; (w * high * 4) as usize];
    unsafe {
        let screen = GetDC(None);
        let (dc, map) = (CreateCompatibleDC(Some(screen)), CreateCompatibleBitmap(screen, w, high));
        let old = SelectObject(dc, map.into());
        assert!(PrintWindow(h, dc, PRINT_WINDOW_FLAGS(2)).as_bool() || !IsWindow(Some(h)).as_bool());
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
    // how many pixels like this all our windows together show on a screen
    let count = |on: Pixels, is: fn([u8; 3]) -> bool| -> usize { sheets().into_iter().map(|h| {
        let (r, p) = (rect(h), photo(h));
        (0..p.w * p.h).filter(|i| { let (x, y) = (r.0 + (i % p.w) as i32, r.1 + (i / p.w) as i32); on.0 <= x && x < on.2 && on.1 <= y && y < on.3 && is([p.rgb[i * 3], p.rgb[i * 3 + 1], p.rgb[i * 3 + 2]]) }).count()
    }).sum() };
    let orange: fn([u8; 3]) -> bool = |c| c[0] > 240 && (60..110).contains(&c[1]) && c[2] < 70;
    let what = |name: &'static str| until(name, || cues.one.seen().what == name);
    until("the dot is all there is", || sheets().len() == 1 && rect(sheets()[0]).2 - rect(sheets()[0]).0 < 200);
    wait(100);
    let dot = count(ONE, orange) + count(TWO, orange);
    assert!((40..900).contains(&dot), "small: {dot} pixels");
    // a breath takes 3.3 seconds: it moves up and down, becomes larger and smaller, and there is exactly one all the time
    wait(1500);
    let breath: Vec<(f64, f64)> = (0..46).map(|_| {
        wait(70);
        let p = photo(sheets()[0]);
        let rows: Vec<(usize, usize)> = (0..p.h).map(|y| (y, (0..p.w).filter(|x| { let i = (y * p.w + x) * 3; orange([p.rgb[i], p.rgb[i + 1], p.rgb[i + 2]]) }).count())).filter(|r| r.1 > 0).collect();
        assert!(!rows.is_empty() && rows.windows(2).all(|w| w[1].0 == w[0].0 + 1), "one dot: {rows:?}");
        ((rows[0].0 + rows[rows.len() - 1].0) as f64 / 2.0, rows.iter().map(|r| r.1).max().unwrap() as f64)
    }).collect();
    let range = |f: fn(&(f64, f64)) -> f64| breath.iter().map(f).fold(f64::MIN, f64::max) - breath.iter().map(f).fold(f64::MAX, f64::min);
    assert!((1.5..12.0).contains(&range(|b| b.0)) && (1.0..8.0).contains(&range(|b| b.1)), "{breath:?}");

    let mark = |shape: &str, area: Area, color: &str| Mark { shape: shape.into(), area: Some(area), color: Some(color.into()), ..Default::default() };
    // one circle, a highlight that was asked for later but lies under it, a word, and something on the other screen
    let mut label = mark("box", (-20800.0, 3500.0, -20600.0, 3560.0), "blue");
    label.label = Some("Read this".into());
    glass.show(Show { marks: vec![mark("circle", (-20800.0, 3300.0, -20600.0, 3360.0), "red"), mark("highlight", (-20820.0, 3280.0, -20580.0, 3380.0), "yellow"), label], hwnd: Some(page), words: None });
    glass.show(Show { marks: vec![mark("box", (-18500.0, 3500.0, -18300.0, 3600.0), "green")], ..Default::default() });
    until("both screens", || sheets().iter().any(|h| rect(*h) == ONE) && sheets().iter().any(|h| rect(*h) == TWO));
    wait(900);
    for h in &sheets() {
        let how = unsafe { GetWindowLongW(*h, GWL_EXSTYLE) } as u32;
        for want in [WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW] { assert!(how & want.0 != 0, "{how:x}") }
        let mut hidden = 9;
        unsafe { GetWindowDisplayAffinity(*h, &mut hidden).unwrap() };
        assert_eq!(hidden, 0, "recordings show it");
        assert_ne!(h.0 as isize, front(), "the keyboard stayed where it was");
    }
    assert_eq!(owner(-20700.0, 3330.0), page, "the mouse goes through");
    for h in sheets() { save(&format!("real {:?}", rect(h)), &photo(h)) }
    let (red, blue, green): (fn([u8; 3]) -> bool, fn([u8; 3]) -> bool, fn([u8; 3]) -> bool) = (|c| c[0] > 240 && (80..100).contains(&c[1]) && (65..90).contains(&c[2]), |c| c[2] > 200 && c[0] < 120, |c| c[1] > 180 && c[0] < 120);
    let found = (count(ONE, red), count(ONE, blue), count(TWO, green));
    assert!(found.0 > 500 && found.1 > 500 && found.2 > 500, "{found:?}");

    // it moves along with its window, and the one on the other screen stays
    let at = |i: usize| { let m = &glass.marks()[i]; let b = bounds(&m.look); (b.0 + m.dx, b.1 + m.dy) };
    unsafe { SetWindowPos(HWND(page as _), None, -20840, 3140, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE).unwrap() };
    until("moves along", || at(0) == (-20740.0, 3340.0));
    assert_eq!(at(3), (-18500.0, 3500.0));
    wait(100);
    let whole = (-20812, 3292, -20468, 3448); // around the new place, with room for all of the ring
    assert!(count(whole, red) > 500 && count(whole, red) == count(ONE, red), "the whole ring is where the window is now: {} of {}", count(whole, red), count(ONE, red));
    assert!(count((-20812, 3340, -20785, 3400), red) > 20 && count((-20500, 3340, -20468, 3400), red) > 20, "nothing of it is cut off at the sides");
    // hidden with it, and it comes back with it
    unsafe { let _ = ShowWindowAsync(HWND(page as _), SW_HIDE); }
    until("hidden with its window", || count(ONE, red) == 0);
    unsafe { let _ = ShowWindowAsync(HWND(page as _), SW_SHOWNOACTIVATE); }
    until("back with its window", || count(ONE, red) > 500);
    assert_eq!(emptied.load(Relaxed), 0);
    cues.show(Cue { k: "unmark".into(), ..Default::default() });
    until("cleared", || count(ONE, red) + count(TWO, green) == 0 && emptied.load(Relaxed) == 1);

    // --- what Dive does ---
    cues.one.say(Say::Mood(Mood::Works));
    cues.show(Cue { k: "click".into(), x: -20500.0, y: 3500.0, came: Some((-20700.0, 3400.0)), area: Some((-20560.0, 3480.0, -20440.0, 3520.0)), ..Default::default() });
    until("the triangle is at the button", || count((-20560, 3440, -20400, 3600), orange) > 150);
    assert_eq!(owner(-20490.0, 3512.0), page, "the mouse goes through it");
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
    until("the dot is all there is", || sheets().len() == 1 && rect(sheets()[0]).2 - rect(sheets()[0]).0 < 200);

    // --- numbers and the grid: one sheet on each screen that has any, which lets the mouse through ---
    let tag = |n: u32, x: f64| Tag { n, area: (x, 3500.0, x + 20.0, 3517.0) };
    cues.show(Cue { k: "numbers".into(), tags: vec![tag(1, -20600.0), tag(2, -20500.0), tag(3, -18500.0)], ..Default::default() });
    until("numbers on both screens", || sheets().len() == 3);
    wait(120);
    let numbers = sheets().into_iter().find(|h| rect(*h) == (-20604, 3496, -20476, 3521)).expect("as large as they are");
    save("real-numbers", &photo(numbers));
    assert_eq!(owner(-20590.0, 3508.0), page, "the mouse goes through");
    cues.show(Cue { k: "grid".into(), area: Some((-20600.0, 3400.0, -20300.0, 3700.0)), came: Some((-20700.0, 3500.0)), ..Default::default() });
    until("the grid in their place", || sheets().len() == 2);
    wait(120);
    for h in sheets() { save(&format!("grid {:?}", rect(h)), &photo(h)) }
    cues.show(Cue { k: "hide".into(), ..Default::default() });
    until("taken away", || sheets().len() == 1);
    assert!(!sheets().iter().any(|h| h.0 as isize == front()));
}

/// Somebody who does everything with their voice is "away" for Windows, and the dot has to be there all the same.
#[test]
#[ignore = "takes two minutes"]
fn the_dot_is_there_when_nobody_touches_anything() {
    real_pixels();
    let look = |r: Pixels| Picture { w: (r.2 - r.0) as usize, h: (r.3 - r.1) as usize, rgb: vec![250; ((r.2 - r.0) * (r.3 - r.1) * 3) as usize] };
    let cues = Cues::new(World { screens: Box::new(|| vec![ONE]), scale: Box::new(|_| 1.0), mouse: Box::new(|| (-20500, 3500, false)), touched: Box::new(|| 7), ..World::new(look, |_, _| Ok(vec![])) });
    let orange = || -> usize { sheets().into_iter().map(|h| photo(h).rgb.chunks(3).filter(|c| c[0] > 240 && (60..110).contains(&c[1]) && c[2] < 70).count()).sum() };
    until("the dot at first", || orange() > 40);
    wait(92_000);
    for i in 0..3 {
        cues.one.say(Say::Mood(Mood::Works));
        cues.show(Cue { k: "click".into(), x: -20500.0, y: 3500.0, area: Some((-20560.0, 3480.0, -20440.0, 3520.0)), ..Default::default() });
        wait(1500);
        cues.one.say(Say::Mood(Mood::Rest));
        until("resting", || cues.one.seen().what == "resting");
        for s in 0..8 { wait(700); let n = orange(); println!("{i} {s}: {n} orange, {:?}", sheets().iter().map(|h| rect(*h)).collect::<Vec<_>>()) }
        assert!(orange() > 40, "the dot is gone");
    }
}
