//! The film on Windows: on a desktop nobody sees, a real browser and hands and eyes that work in it. The shape comes from its window, the page from below it.
use std::io::Write;
use std::process::{Child, Command, Stdio};
use std::thread::JoinHandle;

use super::*;
use dive_desk::{apart, screen, win};
use dive_glass::{ground::Ground, notes::{Style, WHITE}, surface::Color};
use dive_types::Area;
use windows::Win32::Foundation::{HWND, LPARAM, RECT};
use windows::Win32::Graphics::Gdi::{COLOR_WINDOW, HBRUSH};
use windows::Win32::Storage::Xps::{PRINT_WINDOW_FLAGS, PrintWindow};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, w};

pub fn run(work: impl FnOnce(PathBuf)) {
    dive_desk::dpi_aware();
    if !apart::here() {
        std::process::exit(apart::run_on(&format!("{}-film-{}", apart::NAME, std::process::id()), 0)); // once more, over there
    }
    let folder = std::env::temp_dir().join(format!("dive_film_{}", std::process::id()));
    std::fs::create_dir_all(&folder).expect("a folder to work in");
    work(folder.clone());
    let _ = std::fs::remove_dir_all(folder);
    std::process::exit(0);
}
pub struct Stage { whole: Area, browser: Child, there: isize, up: bool, tint: Option<Color> }
/// What has been filmed: the shape as often as asked, the windows below it whenever they changed.
pub struct Film { over: Arc<AtomicBool>, to: PathBuf, fps: f64, below: JoinHandle<Vec<(f64, Vec<u8>)>>, above: JoinHandle<Vec<(f64, Vec<Ink>)>> }
impl Stage {
    /// The page, in a browser with a profile of its own.
    pub fn new(folder: &Path, scene: &Scene) -> Stage {
        let whole = screen::screens()[0];
        std::fs::create_dir_all(folder.join("browser")).expect("a folder for the browser");
        let page = format!("file:///{}", scene.file().to_string_lossy().trim_start_matches(r"\\?\").replace('\\', "/"));
        let mut browser = Command::new(dive_desk::browser::program().expect("a browser"));
        browser.arg(format!("--app={page}")).arg(format!("--user-data-dir={}", folder.join("browser").display()))
            .args(["--no-first-run", "--no-default-browser-check", "--mute-audio", "--disable-sync", "--allow-browser-signin=false", "--disable-gpu", "--force-device-scale-factor=1", "--force-renderer-accessibility", "--disable-backgrounding-occluded-windows",
                "--disable-renderer-backgrounding", "--disable-features=CalculateNativeWinOcclusion,Translate", "--window-position=0,-31"]).arg(format!("--window-size={},{}", whole.2 - whole.0, whole.3 - whole.1 + 31)); // its title bar is above the screen
        if scene.open { browser.arg("--start-fullscreen"); }
        let browser = browser.stdout(Stdio::null()).stderr(Stdio::null()).spawn().expect("the browser starts");
        let begun = Instant::now();
        let there = loop {
            if let Some(w) = apart::shown().into_iter().find(|w| win::title(*w).contains(scene.title)) { break w }
            assert!(begun.elapsed() < Duration::from_secs(40), "the page did not come up");
            std::thread::sleep(Duration::from_millis(100));
        };
        if scene.open { apart::activate(there) } else { ground(whole) }
        Stage { whole, browser, there, up: scene.open, tint: scene.tint.map(|c| dive_glass::words::colors(&Style { color: Some(c.into()), ..Default::default() }, Ground { calm: true, color: WHITE }).0) }
    }
    pub fn app(&self, folder: PathBuf, brains: dive_core::Brains, web: dive_agent::web::Web, fit: impl FnOnce(dive_core::Pc) -> dive_core::Pc + Send + 'static) -> Arc<App> {
        App::start_with(folder, Default::default(), ended, |world| world, move |folder| {
            // no real key or mouse reaches this desktop, so both are messages to the windows, as they are for a task in the background
            let real = Arc::new(dive_desk::hands::Hands::with(Box::new(apart::Posted::default()), vec![]));
            let (hands, eyes, _) = dive_desk::beside::with(false, Box::new(apart::Posted::default()));
            let agent_pc = dive_agent::Pc { web, ..dive_agent::Pc::real(hands.clone()) };
            Options { folder, brains: Some(brains), linger: 30.0, hands: Some(real.clone()), eyes: Some(Arc::new(screen::Eyes::new())), own: Some((hands, eyes)), pc: Some(fit(dive_core::Pc::real(real))), agent_pc: Some(agent_pc), ..Default::default() }
        })
    }
    /// The page slides in as soon as Dive has brought it to the front.
    pub fn turn(&mut self) {
        if !self.up && apart::front() == self.there {
            self.up = true;
            unsafe { let _ = PostMessageW(Some(HWND(apart::focus_of(self.there) as _)), WM_KEYDOWN, windows::Win32::Foundation::WPARAM(0x77), LPARAM(1)); }
        }
    }
    pub fn films(&self, to: &Path, start: Instant, fps: f64) -> Film {
        let (over, whole, tint) = (Arc::new(AtomicBool::new(false)), self.whole, self.tint);
        let below = { let over = over.clone(); std::thread::spawn(move || {
            let mut out: Vec<(f64, Vec<u8>)> = vec![];
            while !over.load(SeqCst) {
                let t = start.elapsed().as_secs_f64();
                let p = apart::grab(whole);
                let packed = small(&p.rgb, p.w, p.h);
                if out.last().is_none_or(|l| l.1 != packed) { out.push((t, packed)) }
                std::thread::sleep(Duration::from_millis(50));
            }
            out
        }) };
        let above = { let over = over.clone(); std::thread::spawn(move || {
            let mut out: Vec<(f64, Vec<Ink>)> = vec![];
            let mut n = 0;
            while !over.load(SeqCst) {
                let t = start.elapsed().as_secs_f64();
                out.push((t, shape(tint)));
                n = (n + 1).max((start.elapsed().as_secs_f64() * fps) as u64);
                std::thread::sleep(Duration::from_secs_f64(n as f64 / fps).saturating_sub(start.elapsed()));
            }
            out
        }) };
        Film { over, to: to.into(), fps, below, above }
    }
    pub fn ends(mut self, film: Film, secs: f64) {
        film.over.store(true, SeqCst);
        let (below, above) = (film.below.join().expect("the page"), film.above.join().expect("the shape"));
        let _ = self.browser.kill();
        println!("{} pictures of the shape, {} of what is below", above.len(), below.len());
        let (fps, whole) = (film.fps, self.whole);

        // both together, half as large as the film's 1920 by 1080 when the screen is larger than that
        let size = (1920usize, 1080usize);
        let mut made = Command::new("ffmpeg").args(["-y", "-loglevel", "error", "-f", "rawvideo", "-pix_fmt", "rgb24", "-s", &format!("{}x{}", size.0, size.1), "-r", &fps.to_string(), "-i", "-", "-threads", "2", "-vf", "scale=out_color_matrix=bt709:out_range=tv", "-colorspace", "bt709", "-color_primaries", "bt709", "-color_trc", "bt709", "-c:v", "libx264", "-preset", "veryfast", "-crf", "14", "-pix_fmt", "yuv420p"])
            .arg(&film.to).stdin(Stdio::piped()).spawn().expect("ffmpeg");
        let mut pipe = made.stdin.take().expect("a pipe");
        let full = ((whole.2 - whole.0) as usize, (whole.3 - whole.1) as usize);
        for i in 0..(secs * fps) as usize {
            let t = i as f64 / fps;
            let Some((_, page)) = below.iter().rev().find(|b| b.0 <= t).or(below.first()) else { break };
            let mut out = page.clone();
            if let Some((_, inks)) = above.iter().rev().find(|a| a.0 <= t + 0.5 / fps) {
                for ink in inks { lay(&mut out, size, ink, (whole.0, whole.1), full) }
            }
            if pipe.write_all(&out).is_err() { break }
        }
        drop(pipe);
        let _ = made.wait();
    }
}

/// The dark ground of the film, over the whole screen.
fn ground(s: Area) {
    let (tell, told) = std::sync::mpsc::channel();
    std::thread::spawn(move || unsafe {
        let _ = COLOR_WINDOW;
        let brush = windows::Win32::Graphics::Gdi::CreateSolidBrush(windows::Win32::Foundation::COLORREF(0x0040340c));
        let class = WNDCLASSW { lpfnWndProc: Some(plain), hbrBackground: HBRUSH(brush.0), lpszClassName: w!("DiveFilmGround"), ..Default::default() };
        RegisterClassW(&class);
        let h = CreateWindowExW(Default::default(), w!("DiveFilmGround"), w!("Desk"), WS_POPUP | WS_VISIBLE, s.0, s.1, s.2 - s.0, s.3 - s.1, None, None, None, None).expect("a window");
        apart::activate(h.0 as isize);
        let _ = tell.send(());
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).as_bool() { DispatchMessageW(&m); }
    });
    let _ = told.recv();
}
unsafe extern "system" fn plain(h: HWND, m: u32, a: windows::Win32::Foundation::WPARAM, b: LPARAM) -> windows::Win32::Foundation::LRESULT { unsafe { DefWindowProcW(h, m, a, b) } }

/// The windows with the shape on them.
fn glass() -> Vec<HWND> {
    unsafe extern "system" fn one(h: HWND, to: LPARAM) -> BOOL {
        unsafe { (*(to.0 as *mut Vec<HWND>)).push(h) };
        true.into()
    }
    let mut all: Vec<HWND> = vec![];
    unsafe { let _ = EnumWindows(Some(one), LPARAM(&raw mut all as isize)); }
    all.into_iter().filter(|h| win::class(h.0 as isize) == "DiveGlass" && unsafe { IsWindowVisible(*h) }.as_bool()).collect()
}
/// What is on them at this moment, cut to the part with something on it: its left and top corner, width, and blue, green, red and how much it covers.
struct Ink { at: (i32, i32), w: usize, px: Vec<[u8; 4]> }
/// The picture of a see-through window is what it shows on black. Its few colors tell how much of what is below still comes through.
fn covers(p: [u8; 4], tint: Option<Color>) -> u8 {
    let (b, g, r) = (p[0] as f32, p[1] as f32, p[2] as f32);
    let most = r.max(g).max(b);
    if most == 0.0 { return 0 }
    if let Some(Color(tr, tg, tb, _)) = tint {
        let k = most / tr.max(tg).max(tb) as f32;
        if k <= 1.02 && [(r, tr), (g, tg), (b, tb)].iter().all(|(v, t)| (v - *t as f32 * k).abs() < 3.0) { return (k * 255.0).min(255.0) as u8 }
    }
    // the dark ink of the film is 0b2630. Everything else has one channel that is full, or nearly
    if b >= g && g >= r && b <= 50.0 && r < b * 0.42 { return (b / 48.0 * 255.0).min(255.0) as u8 }
    // that ink on its light edge: how much there is of each
    let (ink, edge) = ((b - r) / 37.0, (r - (b - r) / 37.0 * 11.0) / 255.0);
    if b > r && edge > 0.0 && ink + edge <= 1.02 && (g - ink * 38.0 - edge * 255.0).abs() < 5.0 { return ((ink + edge) * 255.0).min(255.0) as u8 }
    most as u8
}
/// What belongs to the picture of a page in a row: from its white on the left to its white on the right. Nothing shows through there. The white of a page goes on above or below, the bar of a large 7 does not.
fn page(px: &[[u8; 4]], w: usize, y: usize) -> std::ops::Range<usize> {
    let row = &px[y * w..(y + 1) * w];
    let white = |x: usize, y: Option<usize>| y.and_then(|y| px.get(y * w + x)).is_some_and(|p| p[0] & p[1] & p[2] == 255);
    let goes_on = |x: usize| (1..5).all(|n| white(x, y.checked_sub(n * 20))) || (1..5).all(|n| white(x, Some(y + n * 20)));
    let (mut out, mut from) = (0..0, None);
    for x in 0..=row.len() {
        if row.get(x).is_some_and(|p| p[0] & p[1] & p[2] == 255) { from.get_or_insert(x); continue }
        if let Some(a) = from.take() && x - a >= 120 && goes_on((a + x) / 2) { out = if out.is_empty() { a } else { out.start }..x }
    }
    out
}
fn shape(tint: Option<Color>) -> Vec<Ink> {
    glass().into_iter().filter_map(|h| {
        let mut r = RECT::default();
        unsafe { GetWindowRect(h, &mut r).ok()? };
        let (w, t) = (r.right - r.left, r.bottom - r.top);
        if w < 2 || t < 2 { return None }
        let c = screen::Canvas::new(w, t)?;
        if !unsafe { PrintWindow(h, c.dc(), PRINT_WINDOW_FLAGS(2)) }.as_bool() { return None }
        let px = c.pixels().as_chunks::<4>().0;
        let filled = |p: &[u8; 4]| p[0] | p[1] | p[2] != 0;
        let rows: Vec<usize> = (0..t as usize).filter(|y| px[y * w as usize..(y + 1) * w as usize].iter().any(filled)).collect();
        let (top, end) = (*rows.first()?, rows.last()? + 1);
        let (mut left, mut right) = (w as usize, 0);
        for y in top..end {
            let row = &px[y * w as usize..(y + 1) * w as usize];
            if let Some(x) = row.iter().position(filled) { left = left.min(x) }
            if let Some(x) = row.iter().rposition(filled) { right = right.max(x + 1) }
        }
        let mut out = Vec::with_capacity((right - left) * (end - top));
        for y in top..end {
            let row = &px[y * w as usize + left..y * w as usize + right];
            let page = page(px, w as usize, y);
            out.extend(row.iter().enumerate().map(|(x, p)| [p[0], p[1], p[2], if page.contains(&(x + left)) { 255 } else { covers(*p, tint) }]));
        }
        Some(Ink { at: (r.left + left as i32, r.top + top as i32), w: right - left, px: out })
    }).collect()
}

/// To 1920 by 1080, by the mean of the pixels that fall on each.
fn small(rgb: &[u8], w: usize, h: usize) -> Vec<u8> {
    let (ow, oh) = (1920, 1080);
    if (w, h) == (ow, oh) { return rgb.to_vec() }
    let mut out = vec![0u8; ow * oh * 3];
    let (kx, ky) = (w as f32 / ow as f32, h as f32 / oh as f32);
    for y in 0..oh {
        let (y0, fy) = { let v = (y as f32 + 0.5) * ky - 0.5; (v.max(0.0) as usize, v.fract().max(0.0)) };
        let y1 = (y0 + 1).min(h - 1);
        for x in 0..ow {
            let (x0, fx) = { let v = (x as f32 + 0.5) * kx - 0.5; (v.max(0.0) as usize, v.fract().max(0.0)) };
            let x1 = (x0 + 1).min(w - 1);
            for c in 0..3 {
                let at = |x: usize, y: usize| rgb[(y * w + x) * 3 + c] as f32;
                let v = (at(x0, y0) * (1.0 - fx) + at(x1, y0) * fx) * (1.0 - fy) + (at(x0, y1) * (1.0 - fx) + at(x1, y1) * fx) * fy;
                out[(y * ow + x) * 3 + c] = v.round() as u8;
            }
        }
    }
    out
}
/// Lays the shape over the page, at the smaller size.
fn lay(out: &mut [u8], (w, h): (usize, usize), ink: &Ink, corner: (i32, i32), full: (usize, usize)) {
    let (kx, ky) = (full.0 as f32 / w as f32, full.1 as f32 / h as f32);
    let (l, t) = ((ink.at.0 - corner.0) as f32, (ink.at.1 - corner.1) as f32);
    let high = ink.px.len() / ink.w.max(1);
    let (x0, x1) = ((l / kx).floor().max(0.0) as usize, (((l + ink.w as f32) / kx).ceil() as usize + 1).min(w));
    let (y0, y1) = ((t / ky).floor().max(0.0) as usize, (((t + high as f32) / ky).ceil() as usize + 1).min(h));
    let at = |x: i64, y: i64| if x < 0 || y < 0 || x >= ink.w as i64 || y >= high as i64 { [0.0; 4] } else { ink.px[y as usize * ink.w + x as usize].map(f32::from) };
    for y in y0..y1 {
        for x in x0..x1 {
            let (fx, fy) = ((x as f32 + 0.5) * kx - 0.5 - l, (y as f32 + 0.5) * ky - 0.5 - t);
            let (ix, iy, ax, ay) = (fx.floor() as i64, fy.floor() as i64, fx - fx.floor(), fy - fy.floor());
            let (a, b, c, d) = (at(ix, iy), at(ix + 1, iy), at(ix, iy + 1), at(ix + 1, iy + 1));
            let p: [f32; 4] = std::array::from_fn(|i| (a[i] * (1.0 - ax) + b[i] * ax) * (1.0 - ay) + (c[i] * (1.0 - ax) + d[i] * ax) * ay);
            if p[3] == 0.0 { continue }
            let to = (y * w + x) * 3;
            for i in 0..3 { out[to + i] = (p[2 - i] + out[to + i] as f32 * (1.0 - p[3] / 255.0)).min(255.0) as u8 }
        }
    }
}
