//! What the glass costs, on windows far off every screen.
//! marks_cost first: how soon a stroke can be seen. marks_cost rest: memory and processor with twelve marks on a 4K screen. marks_cost large: with marks as large as that. marks_cost hold: shows twelve for 15 seconds. marks_cost pace: how many pictures a second. marks_cost shape: what the shape costs at rest and on its way.
use std::sync::Arc;
use std::sync::atomic::{AtomicI64, Ordering::Relaxed};
use std::time::Duration;

use dive_glass::glass::{Glass, Mark, Show, World};
use dive_glass::cues::{Cue, Cues};
use dive_glass::one::{Mood, Say};
use dive_glass::surface::{Act, Bell, Canvas, Color, Layer, Next, Result, Sheet, clock, real_pixels, stage};
use dive_glass::{dice::Random, sketch};
use dive_types::{Area, Picture, json};
#[cfg(windows)]
mod here {
    use dive_glass::surface::clock;
    use windows::Win32::Graphics::Gdi::*;
    use windows::Win32::Storage::Xps::{PRINT_WINDOW_FLAGS, PrintWindow};
    use windows::Win32::System::{ProcessStatus::*, Threading::*, WindowsProgramming::QueryProcessCycleTime};
    use windows::Win32::UI::WindowsAndMessaging::FindWindowW;
    use windows::core::w;

    pub fn memory() -> f64 {
        let mut m = PROCESS_MEMORY_COUNTERS_EX::default();
        unsafe { GetProcessMemoryInfo(GetCurrentProcess(), (&raw mut m).cast(), size_of_val(&m) as u32).unwrap() };
        m.PrivateUsage as f64 / 1048576.0
    }
    /// Seconds of processor time, counted in cycles: the usual clock only knows steps of 16 ms.
    pub fn used() -> f64 {
        static RATE: std::sync::OnceLock<f64> = std::sync::OnceLock::new();
        let cycles = || { let mut n = 0; unsafe { QueryProcessCycleTime(GetCurrentProcess(), &mut n).unwrap() }; n as f64 };
        let rate = RATE.get_or_init(|| {
            let mut best = 0f64;
            for _ in 0..5 { let (a, t) = (cycles(), clock()); while clock() - t < 0.02 {} best = best.max((cycles() - a) / (clock() - t)) }
            best
        });
        cycles() / rate
    }
    /// Whether the window of the glass shows anything yet.
    pub fn inked(w: i32, h: i32) -> bool {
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
    pub fn run(all: fn()) { all() }
}
#[cfg(target_os = "macos")]
mod here {
    use objc2_core_foundation::{CFRetained, CGPoint, CGRect, CGSize};
    use objc2_core_graphics::*;

    #[repr(C)]
    #[derive(Default)]
    struct Usage { uuid: [u8; 16], user: u64, system: u64, wakes: [u64; 2], pageins: u64, wired: u64, resident: u64, footprint: u64, more: [u64; 30] }
    unsafe extern "C" {
        fn proc_pid_rusage(pid: i32, kind: i32, to: *mut Usage) -> i32;
        fn mach_timebase_info(to: *mut [u32; 2]) -> i32;
    }
    fn usage() -> Usage { let mut u = Usage::default(); unsafe { proc_pid_rusage(std::process::id() as i32, 0, &mut u) }; u }
    pub fn memory() -> f64 { usage().footprint as f64 / 1048576.0 }
    /// Seconds of processor time.
    pub fn used() -> f64 {
        let (u, mut base) = (usage(), [1u32, 1]);
        unsafe { mach_timebase_info(&mut base) };
        (u.user + u.system) as f64 * f64::from(base[0]) / f64::from(base[1]) / 1e9
    }
    /// Whether the window of the glass shows anything yet.
    pub fn inked(_: i32, _: i32) -> bool {
        let me = std::process::id() as i32;
        dive_mac::windows::shown().iter().filter(|w| w.pid == me).any(|w| {
            let all = CGRect { origin: CGPoint { x: f64::INFINITY, y: f64::INFINITY }, size: CGSize::default() };
            #[allow(deprecated)] // what replaced it wants a permission even for our own windows
            let image = CGWindowListCreateImage(all, CGWindowListOption::OptionIncludingWindow, w.id as u32, CGWindowImageOption::BoundsIgnoreFraming);
            let data: Option<CFRetained<_>> = CGDataProvider::data(CGImage::data_provider(image.as_deref()).as_deref());
            data.is_some_and(|d| d.to_vec().chunks(4).any(|p| p[0].max(p[1]).max(p[2]) > 60))
        })
    }
    pub fn run(all: fn()) { dive_mac::main_thread::run(move || { all(); std::process::exit(0) }) }
}
use here::{inked, memory, used};

const PAGE: usize = 6000;
fn wait(s: f64) { std::thread::sleep(Duration::from_secs_f64(s)) }
fn share(name: &str, s: f64) {
    let (a, t) = (used(), clock());
    wait(s);
    println!("{name}: {:.2}% of a core", (used() - a) / (clock() - t) * 100.0);
}
fn marks() -> Vec<Mark> {
    (0..12).map(|i| {
        let (x, y) = (-20800.0 + (i % 4) as f64 * 900.0, 3200.0 + (i / 4) as f64 * 650.0);
        Mark { shape: ["circle", "box", "underline", "highlight"][i % 4].into(), area: Some((x, y, x + 300.0, y + 80.0)), label: (i % 3 == 0).then(|| "Look here".into()), ..Default::default() }
    }).collect()
}

/// Something that is drawn anew for each picture of the screen, three seconds long. How evenly they follow each other, and what they cost.
struct Moves { on: Option<(Sheet, Layer)>, times: Vec<f64>, tell: std::sync::mpsc::Sender<Vec<f64>> }
impl Act for Moves {
    fn step(&mut self, on: &mut Canvas, now: f64) -> Result<Next> {
        self.times.push(now);
        if now - self.times[0] > 3.0 { if self.on.take().is_some() { let _ = self.tell.send(std::mem::take(&mut self.times)); } return Ok(Next::Nothing) }
        let dev = on.device()?;
        if self.on.is_none() {
            let sheet = Sheet::new(&dev, (-21000, 3000, -19800, 3800))?;
            let layer = Layer::new(&dev, &sheet, (-20900, 3100, -20600, 3300), None)?;
            self.on = Some((sheet, layer));
        }
        let Some((sheet, layer)) = &mut self.on else { return Ok(Next::Nothing) };
        let t = now - self.times[0];
        layer.draw(|p| p.circle((-20750.0 + (t * 5.0).sin() * 60.0, 3200.0), 40.0 + 10.0 * (t * 9.0).cos(), Some(Color(255, 84, 38, 255)), None))?;
        layer.place(sheet, t * 200.0, (t * 3.0).sin() * 50.0, 1.0)?;
        Ok(Next::Frame)
    }
    fn forget(&mut self) { self.on = None }
}
fn pace() {
    let (tell, told) = std::sync::mpsc::channel();
    let (bell, a) = (Bell::new(), used());
    stage(bell.clone(), vec![Box::new(move || Box::new(Moves { on: None, times: vec![], tell }))]);
    let times = told.recv().expect("it runs");
    let mut gaps: Vec<f64> = times.windows(2).map(|w| (w[1] - w[0]) * 1000.0).collect();
    gaps.sort_by(f64::total_cmp);
    println!("{:.0} pictures a second, half of them after {:.1} ms, all but one in a hundred within {:.1} ms, the longest {:.1} ms, {:.1}% of a core", gaps.len() as f64 / 3.0, gaps[gaps.len() / 2], gaps[gaps.len() * 99 / 100], gaps[gaps.len() - 1], (used() - a) / 3.0 * 100.0);
    bell.end();
}
/// The shape as it is all day: at rest, listening, and on its way.
fn shape() {
    let look = |r: Area| Picture { w: (r.2 - r.0) as usize, h: (r.3 - r.1) as usize, rgb: vec![250; ((r.2 - r.0) * (r.3 - r.1) * 3) as usize] };
    let n = AtomicI64::new(0);
    let before = memory();
    let cues = Cues::new(World { screens: Box::new(|| vec![(-21000, 3000, -19080, 4080)]), scale: Box::new(|_| 1.0), mouse: Box::new(|| (-20500, 3500, false)), touched: Box::new(move || n.fetch_add(1, Relaxed) as u32), ..World::new(look, |_, _| Ok(vec![])) });
    wait(3.0);
    share("the dot at rest", 6.0);
    println!("memory {before:.0} MB before, {:.0} MB with it", memory());
    cues.say(Say::Mood(Mood::Listens));
    wait(0.5);
    share("listening", 4.0);
    cues.say(Say::Mood(Mood::Works));
    let (a, t) = (used(), clock());
    for i in 0..6 {
        let x = -20800.0 + f64::from(i % 2) * 1200.0;
        cues.show(Cue { k: "click".into(), x, y: 3500.0, area: Some((x - 60.0, 3480.0, x + 60.0, 3520.0)), ..Default::default() });
        wait(0.7);
    }
    println!("flying from button to button: {:.2}% of a core", (used() - a) / (clock() - t) * 100.0);
}

fn main() { here::run(all) }
fn all() {
    real_pixels();
    let mode = std::env::args().nth(1).unwrap_or_default();
    if mode == "pace" { return pace() }
    if mode == "shape" { return shape() }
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
