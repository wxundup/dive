//! What the glass costs, on windows far off every screen. tests/golden/glass_cost.py does the same with Python.
//! cost first: how soon a stroke can be seen. cost rest: memory and processor with twelve marks on a 4K screen. cost large: with marks as large as that. cost hold: shows twelve for 15 seconds.
use std::sync::Arc;
use std::sync::atomic::{AtomicI64, Ordering::Relaxed};
use std::time::Duration;

use dive_glass::glass::{Glass, Mark, Show, World};
use dive_glass::surface::{clock, real_pixels};
use dive_glass::{dice::Random, sketch};
use dive_types::{Area, Picture, json};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Storage::Xps::{PRINT_WINDOW_FLAGS, PrintWindow};
use windows::Win32::System::{ProcessStatus::*, Threading::*, WindowsProgramming::QueryProcessCycleTime};
use windows::Win32::UI::WindowsAndMessaging::FindWindowW;
use windows::core::w;

const PAGE: usize = 6000;
fn wait(s: f64) { std::thread::sleep(Duration::from_secs_f64(s)) }
fn memory() -> f64 {
    let mut m = PROCESS_MEMORY_COUNTERS_EX::default();
    unsafe { GetProcessMemoryInfo(GetCurrentProcess(), (&raw mut m).cast(), size_of_val(&m) as u32).unwrap() };
    m.PrivateUsage as f64 / 1048576.0
}
/// Seconds of processor time, counted in cycles: the usual clock only knows steps of 16 ms.
fn used() -> f64 {
    static RATE: std::sync::OnceLock<f64> = std::sync::OnceLock::new();
    let cycles = || { let mut n = 0; unsafe { QueryProcessCycleTime(GetCurrentProcess(), &mut n).unwrap() }; n as f64 };
    let rate = RATE.get_or_init(|| {
        let mut best = 0f64;
        for _ in 0..5 { let (a, t) = (cycles(), clock()); while clock() - t < 0.02 {} best = best.max((cycles() - a) / (clock() - t)) }
        best
    });
    cycles() / rate
}
fn share(name: &str, s: f64) {
    let (a, t) = (used(), clock());
    wait(s);
    println!("{name}: {:.2}% of a core", (used() - a) / (clock() - t) * 100.0);
}
/// Whether the window of the glass shows anything yet.
fn inked(w: i32, h: i32) -> bool {
    unsafe {
        let Ok(win) = FindWindowW(w!("DiveGlass"), None) else { return false };
        let screen = GetDC(None);
        let (dc, map) = (CreateCompatibleDC(Some(screen)), CreateCompatibleBitmap(screen, w, h));
        let old = SelectObject(dc, map.into());
        let _ = PrintWindow(win, dc, PRINT_WINDOW_FLAGS(2));
        SelectObject(dc, old);
        let mut raw = vec![0u8; (w * h * 4) as usize];
        let mut info = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() };
        GetDIBits(dc, map, 0, h as u32, Some(raw.as_mut_ptr().cast()), &mut info, DIB_RGB_COLORS);
        let _ = (DeleteObject(map.into()), DeleteDC(dc), ReleaseDC(None, screen));
        raw.chunks(4).any(|p| p[0].max(p[1]).max(p[2]) > 60)
    }
}
fn marks() -> Vec<Mark> {
    (0..12).map(|i| {
        let (x, y) = (-20800.0 + (i % 4) as f64 * 900.0, 3200.0 + (i / 4) as f64 * 650.0);
        Mark { shape: ["circle", "box", "underline", "highlight"][i % 4].into(), area: Some((x, y, x + 300.0, y + 80.0)), label: (i % 3 == 0).then(|| "Look here".into()), ..Default::default() }
    }).collect()
}

fn main() {
    real_pixels();
    let mode = std::env::args().nth(1).unwrap_or_default();
    let big = mode != "first";
    let area: Area = if big { (-21000, 3000, -17160, 5160) } else { (-21000, 3000, -19800, 3800) };
    // a made-up page of gray words, longer than the window
    let mut dice = Random::new(1.0);
    let (wide, mut page) = (1600usize, vec![250u8; 1600 * PAGE * 3]);
    for row in (20..PAGE - 20).step_by(30) {
        for word in 0..18 {
            if dice.random() < 0.6 {
                let (x, long, g) = (30 + word * 86, 20 + (dice.random() * 55.0) as usize, 40 + (dice.random() * 80.0) as u8);
                for y in row..row + 12 { page[(y * wide + x) * 3..(y * wide + x + long) * 3].iter_mut().enumerate().for_each(|(i, v)| if (i / 3 / 4 + y / 4) % 2 == 0 { *v = g }) }
            }
        }
    }
    let (at, page, touch) = (Arc::new(AtomicI64::new(0)), Arc::new(page), Arc::new(AtomicI64::new(0)));
    let (y, touched) = (at.clone(), touch.clone());
    let grab = move |a: Area| {
        let (l, t, r, b) = ((a.0 + 21000) as usize, (a.1 - 3000) as usize + y.load(Relaxed) as usize, (a.2 + 21000) as usize, (a.3 - 3000) as usize + y.load(Relaxed) as usize);
        let mut out = Vec::with_capacity((r - l) * (b - t) * 3);
        for y in t..b { out.extend_from_slice(&page[(y * wide + l) * 3..(y * wide + r) * 3]) }
        Picture { w: r - l, h: b - t, rgb: out }
    };
    let world = Arc::new(World { screens: Box::new(move || vec![area]), scale: Box::new(|_| 1.0), owner: Box::new(|_, _| 1), frame: Box::new(|_| Some((-21000, 3000, -19400, 4200))), touched: Box::new(move || touched.load(Relaxed) as u32), ..World::new(grab, |_, _| Ok(vec![])) });
    let before = memory();
    let began = clock();
    let glass = Glass::new(world, true);
    if !big {
        let one = || Show { marks: vec![Mark { shape: "circle".into(), area: Some((-20800.0, 3200.0, -20500.0, 3300.0)), ..Default::default() }], ..Default::default() };
        for (i, name) in ["first time", "again", "again", "again"].iter().enumerate() {
            let began = if i == 0 { began } else { clock() };
            glass.show(one());
            while !inked(1200, 800) {}
            println!("{name}: ink after {:.0} ms", (clock() - began) * 1000.0);
            wait(0.6);
            glass.wipe();
            wait(0.5);
        }
        return;
    }
    println!("memory before {before:.0} MB, with the glass at hand {:.0} MB", memory());
    if mode == "large" {
        // the worst: things that fill the screen
        let large = |shape: &str| Mark { shape: shape.into(), area: Some((-20900.0, 3100.0, -17300.0, 5000.0)), ..Default::default() };
        let (a, t) = (used(), clock());
        glass.show(Show { marks: vec![large("circle"), large("box"), large("highlight")], ..Default::default() });
        wait(1.5);
        println!("three marks as large as the screen: {:.0} ms of processor time in {:.1} s, memory {:.0} MB", (used() - a) * 1000.0, clock() - t, memory());
        return share("at rest", 2.0);
    }
    let (a, t) = (used(), clock());
    glass.show(Show { marks: marks(), ..Default::default() });
    wait(1.5);
    println!("twelve marks appear: {:.0} ms of processor time in {:.1} s", (used() - a) * 1000.0, clock() - t);
    println!("memory with marks {:.0} MB", memory());
    if mode == "hold" { println!("pid {}", std::process::id()); wait(15.0); return }
    share("marks at rest", 3.0);
    glass.wipe();
    wait(1.0);
    println!("memory after wiping {:.0} MB", memory());
    share("nothing shown", 2.0);
    glass.show(Show { marks: marks().into_iter().filter(|m| m.area.is_some_and(|a| a.2 < -19400.0 && a.3 < 4200.0)).collect(), hwnd: Some(1), words: None });
    wait(1.0);
    let (a, t) = (used(), clock());
    while clock() - t < 3.0 { touch.fetch_add(1, Relaxed); wait(0.05) }
    println!("following a page at rest, the PC in use: {:.2}% of a core", (used() - a) / (clock() - t) * 100.0);
    wait(3.5);
    share("following a page at rest, nobody there", 3.0);
    let (a, t) = (used(), clock());
    let mut late = vec![];
    while clock() - t < 2.0 {
        at.store(((clock() - t) * 400.0) as i64, Relaxed);
        touch.fetch_add(1, Relaxed);
        wait(0.008);
        late.push((glass.marks()[0].dy + at.load(Relaxed) as f64).abs());
    }
    late.sort_by(f64::total_cmp);
    println!("scrolling: {:.2}% of a core, half the time at most {:.0} px behind", (used() - a) / (clock() - t) * 100.0, late[late.len() / 2]);
    glass.wipe();
    wait(22.0);
    println!("memory 20 s after the last mark {:.0} MB", memory());

    let nodes: Vec<_> = (0..12).map(|i| format!("Step number {i} of the plan")).collect();
    let chart = json!({"way": "down", "nodes": nodes, "links": [[0, 1, "yes"], [0, 2, "no"], [1, 3], [2, 4], [3, 5], [4, 6], [6, 0, "again"]]});
    let t = clock();
    for _ in 0..200 { sketch::flow(&chart, 1.0, 1.0, false).unwrap(); }
    println!("a chart of twelve: {:.3} ms", (clock() - t) * 5.0);
}
