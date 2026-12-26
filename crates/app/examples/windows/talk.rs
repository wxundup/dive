//! Types a conversation into the whole of Dive and takes pictures of what it writes on the screen. It all happens on a desktop nobody sees, over a made-up
//! page and in a throwaway folder. Claude Haiku answers, so it uses your Claude plan.
//! cargo run --release -p dive --example talk -- <folder for the pictures> ["a sentence" ...]
use std::path::Path;
use std::time::{Duration, Instant};

use dive_desk::{apart, screen};
use dive_types::{Area, Picture, json};
use windows::Win32::Foundation::{HWND, LPARAM, RECT};
use windows::Win32::Storage::Xps::{PRINT_WINDOW_FLAGS, PrintWindow};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::BOOL;
use windows::core::w;

const TALK: [&str; 8] = [
    "What is the capital of Peru?", "make it bigger", "can you put it on the left in red", "What do I need for a rainy weekend outside? Five short points, as a list",
    "we have the tent already", "white background", "get rid of it", "Which two of these oranges are the cheapest?",
];

/// A page with something on it, so that there is a place where nothing should be written.
fn page() {
    let (tell, told) = std::sync::mpsc::channel();
    std::thread::spawn(move || unsafe {
        let text = w!("Oranges at the market\r\n\r\nNavel   1.20\r\nBlood   2.10\r\nCara Cara   1.90\r\nValencia   0.95\r\n\r\nPrices are for one kilo and change every Friday.\r\nAsk at the counter for a bag.");
        let h = CreateWindowExW(Default::default(), w!("STATIC"), text, WS_POPUP | WS_VISIBLE, 0, 0, 1500, 1100, None, None, None, None).expect("a window");
        apart::activate(h.0 as isize);
        let _ = tell.send(());
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).as_bool() { DispatchMessageW(&m); }
    });
    let _ = told.recv();
}
/// The desktop with Dive's own windows on it. Where one can see through them, their picture is black, and only there.
fn photo(mon: Area) -> Picture {
    unsafe extern "system" fn one(h: HWND, to: LPARAM) -> BOOL {
        unsafe { (*(to.0 as *mut Vec<HWND>)).push(h) };
        true.into()
    }
    let mut out = apart::grab(mon);
    let mut all: Vec<HWND> = vec![];
    unsafe { let _ = EnumWindows(Some(one), LPARAM(&raw mut all as isize)); }
    for h in all.into_iter().rev().filter(|h| unsafe { IsWindowVisible(*h).as_bool() && GetWindowLongPtrW(*h, GWL_EXSTYLE) as u32 & WS_EX_TRANSPARENT.0 != 0 }) {
        let mut r = RECT::default();
        let _ = unsafe { GetWindowRect(h, &mut r) };
        let (w, t) = (r.right - r.left, r.bottom - r.top);
        let Some(c) = (w > 1 && t > 1).then(|| screen::Canvas::new(w, t)).flatten() else { continue };
        if !unsafe { PrintWindow(h, c.dc(), PRINT_WINDOW_FLAGS(2)) }.as_bool() { continue }
        for (i, p) in c.pixels().as_chunks::<4>().0.iter().enumerate().filter(|(_, p)| p[..3] != [0; 3]) {
            let (x, y) = (i as i32 % w + r.left - mon.0, i as i32 / w + r.top - mon.1);
            if x < 0 || y < 0 || x >= out.w as i32 || y >= out.h as i32 { continue }
            out.rgb[(y as usize * out.w + x as usize) * 3..][..3].copy_from_slice(&[p[2], p[1], p[0]]);
        }
    }
    out
}
fn save(p: &Picture, to: &Path) {
    image::RgbImage::from_raw(p.w as u32, p.h as u32, p.rgb.clone()).expect("a picture").save(to).expect("a file");
}

pub fn main() {
    dive_desk::dpi_aware();
    if !apart::here() {
        std::process::exit(apart::run_on(&format!("{}-talk-{}", apart::NAME, std::process::id()), 0)); // once more, over there
    }
    let mut args = std::env::args().skip(1);
    let to = std::path::PathBuf::from(args.next().expect("a folder for the pictures"));
    let given: Vec<String> = args.collect();
    let talk: Vec<String> = if given.is_empty() { TALK.map(String::from).to_vec() } else { given };
    std::fs::create_dir_all(&to).expect("that folder");
    page();

    let folder = std::env::temp_dir().join(format!("dive_talk_{}", std::process::id()));
    std::fs::create_dir_all(&folder).expect("a folder to work in");
    std::fs::write(folder.join("config.json"), json!({"model": "haiku", "decider": "off", "mode": "key", "microphone": "none"}).to_string()).expect("the settings");
    let app = dive_app::App::start(folder.clone(), Default::default(), false, |_| std::process::exit(1));
    let core = loop {
        if let Some(c) = app.core() { break c.clone() }
        std::thread::sleep(Duration::from_millis(10));
    };
    std::thread::sleep(Duration::from_secs(4)); // the model gets ready
    let whole = screen::screens()[0];
    for (n, says) in talk.iter().enumerate() {
        let (start, mut last, mut still) = (Instant::now(), vec![], Instant::now());
        println!("\n{n} {says}");
        core.submit(says);
        // until nothing has moved for a while
        while start.elapsed().as_secs_f64() < 25.0 && (still.elapsed().as_secs_f64() < 2.0 || start.elapsed().as_secs_f64() < 2.5 || core.get(|s| s.running)) {
            let at = start.elapsed().as_millis();
            let p = photo(whole);
            let small = screen::small(&p, 160, 90);
            if small.iter().zip(&last).any(|(a, b): (&u8, &u8)| a.abs_diff(*b) > 8) || last.is_empty() {
                save(&p, &to.join(format!("{n}-{at:05}.png")));
                (last, still) = (small, Instant::now());
            }
            std::thread::sleep(Duration::from_millis(30));
        }
        core.get(|s| println!("  {}", s.history.first().map_or(String::new(), |h| h.to_string())));
    }
    app.close();
    let _ = std::fs::remove_dir_all(folder);
    std::process::exit(0);
}
