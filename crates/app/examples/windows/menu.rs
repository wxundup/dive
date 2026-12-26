//! Films the dot becoming the window and the window becoming the dot, with the real glass and the real window, on a desktop nobody sees.
//! cargo run -p dive --example menu -- <folder>
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::time::{Duration, Instant};

use dive_desk::{apart, screen, win};
use dive_types::json;
use windows::Win32::Foundation::{HWND, LPARAM, RECT, WPARAM};
use windows::Win32::Storage::Xps::{PRINT_WINDOW_FLAGS, PrintWindow};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::BOOL;

/// The part of the screen that is filmed, from its lower right corner.
const PART: (i32, i32) = (560, 720);
fn windows() -> Vec<(HWND, String)> {
    unsafe extern "system" fn one(h: HWND, to: LPARAM) -> BOOL {
        unsafe { (*(to.0 as *mut Vec<HWND>)).push(h) };
        true.into()
    }
    let mut all: Vec<HWND> = vec![];
    unsafe { let _ = EnumWindows(Some(one), LPARAM(&raw mut all as isize)); }
    // from the one behind to the one in front
    all.into_iter().rev().map(|h| (h, win::class(h.0 as isize))).filter(|h| ["DiveGlass", "DiveWindow"].contains(&h.1.as_str()) && unsafe { IsWindowVisible(h.0) }.as_bool()).collect()
}
fn picture(all: (i32, i32, i32, i32)) -> (Vec<u8>, usize, usize) {
    let (left, top) = (all.2 - PART.0, all.3 - PART.1);
    let mut out = [0x78u8, 0x8c, 0x94].repeat((PART.0 * PART.1) as usize);
    let (mut dots, mut menus) = (0, 0);
    for (h, class) in windows() {
        let mut r = RECT::default();
        if unsafe { GetWindowRect(h, &mut r) }.is_err() { continue }
        let (w, t) = (r.right - r.left, r.bottom - r.top);
        if w < 2 || t < 2 { continue }
        let Some(c) = screen::Canvas::new(w, t) else { continue };
        if !unsafe { PrintWindow(h, c.dc(), PRINT_WINDOW_FLAGS(2)) }.as_bool() { continue }
        let mut orange = 0;
        for (i, p) in c.pixels().as_chunks::<4>().0.iter().enumerate() {
            if p[0] | p[1] | p[2] == 0 { continue }
            if p[2] > 200 && p[1] < 110 && p[0] < 70 { orange += 1 }
            let (x, y) = (r.left + i as i32 % w - left, r.top + i as i32 / w - top);
            // a pixel of a shadow is nearly black here
            if (0..PART.0).contains(&x) && (0..PART.1).contains(&y) && p[2].max(p[1]) > 30 { let at = ((y * PART.0 + x) * 3) as usize; out[at..at + 3].copy_from_slice(&[p[2], p[1], p[0]]) }
        }
        if class == "DiveGlass" { dots += orange } else { menus += orange }
    }
    (out, dots, menus)
}
pub fn main() {
    dive_desk::dpi_aware();
    if !apart::here() {
        std::process::exit(apart::run_on(&format!("{}-menu-{}", apart::NAME, std::process::id()), 0));
    }
    let to = PathBuf::from(std::env::args().nth(1).expect("a folder"));
    std::fs::create_dir_all(&to).expect("the folder");
    let folder = std::env::temp_dir().join(format!("dive_menu_{}", std::process::id()));
    std::fs::create_dir_all(&folder).expect("a folder to work in");
    std::fs::write(folder.join("config.json"), json!({"model": "haiku", "decider": "off", "mode": "wake", "microphone": "none", "memory": false}).to_string()).expect("the settings");
    let app = dive_app::App::start_with(folder.clone(), Default::default(), |why| { eprintln!("ended: {why:?}"); std::process::exit(1) }, |world| world, |folder| dive_core::Options { folder, listen: false, ..Default::default() });
    let begun = Instant::now();
    while app.core().is_none() || app.cues().one.seen().dot.is_none() { assert!(begun.elapsed() < Duration::from_secs(20), "it did not start"); std::thread::sleep(Duration::from_millis(20)); }
    std::thread::sleep(Duration::from_secs(2));
    let all = screen::screens()[0];
    let (over, start) = (Arc::new(AtomicBool::new(false)), Instant::now());
    let films = { let (over, to) = (over.clone(), to.clone()); std::thread::spawn(move || {
        let mut n = 0;
        while !over.load(SeqCst) {
            let t = start.elapsed().as_millis();
            let (p, dots, menus) = picture(all);
            println!("{n:03} {t:5} ms  dot on the glass {dots:5}  orange in the window {menus:6}");
            let _ = std::fs::write(to.join(format!("{n:03}.ppm")), [format!("P6 {} {} 255\n", PART.0, PART.1).as_bytes(), &p].concat());
            n += 1;
        }
    }) };
    let wait = |ms: u64| std::thread::sleep(Duration::from_millis(ms));
    // the mouse comes to the dot a moment before it is clicked
    let hold = HWND(app.seen().handles[0] as _);
    unsafe { let _ = PostMessageW(Some(hold), WM_MOUSEMOVE, WPARAM(0), LPARAM(0)); }
    wait(300);
    println!("opens at {} ms", start.elapsed().as_millis());
    app.open();
    wait(1300);
    if let Some(w) = Some(app.seen().window).filter(|w| *w != 0) {
        println!("closes at {} ms", start.elapsed().as_millis());
        unsafe { let _ = PostMessageW(Some(HWND(w as _)), WM_CLOSE, WPARAM(0), LPARAM(0)); }
    }
    wait(1100);
    over.store(true, SeqCst);
    let _ = films.join();
    app.close();
    let _ = std::fs::remove_dir_all(&folder);
    std::process::exit(0);
}
