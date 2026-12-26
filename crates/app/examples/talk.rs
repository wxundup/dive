//! Types a conversation into the whole of Dive and takes pictures of what it writes on the screen. It all happens on a desktop nobody sees, on a Mac on a screen that is only made up,
//! over a made-up page and in a throwaway folder. Claude Haiku answers, so it uses your Claude plan.
//! cargo run --release -p dive --example talk -- <folder for the pictures> ["a sentence" ...]
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use dive_app::App;
use dive_desk::screen;
use dive_types::{Picture, json};

#[cfg(target_os = "macos")]
#[path = "alone/mac.rs"]
#[allow(dead_code)]
mod alone;

const TALK: [&str; 8] = [
    "What is the capital of Peru?", "make it bigger", "can you put it on the left in red", "What do I need for a rainy weekend outside? Five short points, as a list",
    "we have the tent already", "white background", "get rid of it", "Which two of these oranges are the cheapest?",
];

#[cfg(windows)]
mod os {
    use super::*;
    use dive_desk::apart;
    use dive_types::Area;
    use windows::Win32::Foundation::{HWND, LPARAM, RECT};
    use windows::Win32::Storage::Xps::{PRINT_WINDOW_FLAGS, PrintWindow};
    use windows::Win32::UI::WindowsAndMessaging::*;
    use windows::core::{BOOL, w};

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
    pub fn run(work: impl FnOnce(PathBuf)) {
        dive_desk::dpi_aware();
        if !apart::here() {
            std::process::exit(apart::run_on(&format!("{}-talk-{}", apart::NAME, std::process::id()), 0)); // once more, over there
        }
        let folder = std::env::temp_dir().join(format!("dive_talk_{}", std::process::id()));
        std::fs::create_dir_all(&folder).expect("a folder to work in");
        work(folder.clone());
        let _ = std::fs::remove_dir_all(folder);
        std::process::exit(0);
    }
    /// Dive over that page, and what takes a picture of both.
    pub fn start(folder: PathBuf) -> (Arc<App>, impl Fn() -> Picture) {
        page();
        let whole = screen::screens()[0];
        (App::start(folder, Default::default(), false, |_| std::process::exit(1)), move || photo(whole))
    }
}
#[cfg(target_os = "macos")]
mod os {
    use super::*;
    use crate::alone::{self, Alone};

    const PAGE: &str = "<!doctype html><meta charset=utf-8><title>Oranges</title><style>body{margin:0;padding:64px 72px;background:#fff;color:#1c1c1e;font:26px/1.5 system-ui,sans-serif}h1{font-size:44px;margin:0 0 28px}td{padding:10px 90px 10px 0;border-bottom:1px solid #d1d1d6}p{margin:28px 0 0;color:#48484a}</style><h1>Oranges at the market</h1><table><tr><td>Navel<td>1.20<tr><td>Blood<td>2.10<tr><td>Cara Cara<td>1.90<tr><td>Valencia<td>0.95</table><p>Prices are for one kilo and change every Friday.<p>Ask at the counter for a bag.";
    pub fn run(work: impl FnOnce(PathBuf) + Send + 'static) { alone::run("talk", work) }
    /// Dive over that page, and what takes a picture of both.
    pub fn start(folder: PathBuf) -> (Arc<App>, impl Fn() -> Picture) {
        std::fs::write(folder.join("page.html"), PAGE).expect("the page");
        let mac = Alone::new(&folder, Some((&folder.join("page.html"), "Oranges")), true);
        let (screen, takes) = (mac.clone(), mac.clone());
        let app = App::start_with(folder, alone::window(), |_| std::process::exit(1), move |w| screen.world(w), move |folder| {
            // without a program for Claude there is nobody who could answer
            let pc = dive_core::Pc { has_claude: Arc::new(dive_agent::has_claude), ..Default::default() };
            dive_core::Options { folder, linger: 165.0, hands: Some(mac.clone()), eyes: Some(mac.clone()), agent_pc: Some(mac.agent_pc()), pc: Some(pc), ..Default::default() }
        });
        (app, move || takes.photo())
    }
}
fn save(p: &Picture, to: &Path) {
    image::RgbImage::from_raw(p.w as u32, p.h as u32, p.rgb.clone()).expect("a picture").save(to).expect("a file");
}

fn main() {
    os::run(work)
}
fn work(folder: PathBuf) {
    let mut args = std::env::args().skip(1);
    let to = PathBuf::from(args.next().expect("a folder for the pictures"));
    let given: Vec<String> = args.collect();
    let talk: Vec<String> = if given.is_empty() { TALK.map(String::from).to_vec() } else { given };
    std::fs::create_dir_all(&to).expect("that folder");

    std::fs::write(folder.join("config.json"), json!({"model": "haiku", "decider": "off", "mode": "key", "microphone": "none"}).to_string()).expect("the settings");
    let (app, photo) = os::start(folder);
    let core = loop {
        if let Some(c) = app.core() { break c.clone() }
        std::thread::sleep(Duration::from_millis(10));
    };
    std::thread::sleep(Duration::from_secs(4)); // the model gets ready
    for (n, says) in talk.iter().enumerate() {
        let (start, mut last, mut still) = (Instant::now(), vec![], Instant::now());
        println!("\n{n} {says}");
        core.submit(says);
        // until nothing has moved for a while
        while start.elapsed().as_secs_f64() < 25.0 && (still.elapsed().as_secs_f64() < 2.0 || start.elapsed().as_secs_f64() < 2.5 || core.get(|s| s.running)) {
            let at = start.elapsed().as_millis();
            let p = photo();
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
}
