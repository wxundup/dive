//! A real window far off the screen, played with made-up messages: how long until the first picture, what it costs at rest and while it works.
//! It never takes the keyboard, has no tray icon and does not look at the mouse. window [folder for pictures] [dpi of its screen]
use dive_types::{Value, json};
use dive_ui::{Options, Ui};
use std::sync::Arc;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::ProcessStatus::*;
use windows::Win32::System::Threading::*;
use windows::Win32::System::WindowsProgramming::QueryProcessCycleTime;
use windows::Win32::UI::WindowsAndMessaging::{GWL_EXSTYLE, GetWindowLongPtrW, GetWindowRect, IsWindowVisible};

/// Seconds of a core used so far. Counted in cycles: the times Windows keeps come in steps of 16 ms and miss short work.
fn busy() -> f64 {
    static A_SECOND: std::sync::LazyLock<f64> = std::sync::LazyLock::new(|| unsafe {
        let (t, c) = (Instant::now(), std::arch::x86_64::_rdtsc());
        std::thread::sleep(Duration::from_millis(200));
        (std::arch::x86_64::_rdtsc() - c) as f64 / t.elapsed().as_secs_f64()
    });
    let mut n = 0;
    unsafe { QueryProcessCycleTime(GetCurrentProcess(), &mut n) }.expect("cycles");
    n as f64 / *A_SECOND
}
fn memory() -> (f64, f64) {
    let mut m = PROCESS_MEMORY_COUNTERS_EX::default();
    unsafe { GetProcessMemoryInfo(GetCurrentProcess(), (&raw mut m).cast(), size_of_val(&m) as u32) }.expect("memory");
    (m.WorkingSetSize as f64 / 1048576.0, m.PrivateUsage as f64 / 1048576.0)
}
#[link(name = "user32")]
unsafe extern "system" {
    fn PrintWindow(h: HWND, dc: HDC, how: u32) -> i32;
}
/// What the window shows, asked from the window itself, so that no picture of the screen is taken.
fn picture(h: HWND) -> image::RgbaImage {
    unsafe {
        let mut r = RECT::default();
        GetWindowRect(h, &mut r).expect("a window");
        let (w, hi) = (r.right - r.left, r.bottom - r.top);
        let dc = CreateCompatibleDC(None);
        let info = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: 40, biWidth: w, biHeight: -hi, biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() };
        let mut bits = std::ptr::null_mut();
        let b = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0).expect("a bitmap");
        SelectObject(dc, b.into());
        PrintWindow(h, dc, 2);
        let _ = GdiFlush();
        let all = std::slice::from_raw_parts(bits.cast::<u8>(), (w * hi * 4) as usize);
        let out = image::RgbaImage::from_raw(w as u32, hi as u32, all.as_chunks::<4>().0.iter().flat_map(|c| [c[2], c[1], c[0], 255]).collect()).expect("a picture");
        let _ = (DeleteDC(dc), DeleteObject(b.into()));
        out
    }
}
/// A drag through the real window, as a strip of what would be on the screen every so many milliseconds. Nothing of it is on the screen.
fn drag(folder: &str, open: bool) {
    let corner = (-20_000, 80);
    let ui = Ui::start_with(Arc::new(|_, _| {}), Options { corner: Some(corner), dpi: Some(144) });
    ui.send(json!({"type": "settings", "settings": {"idle_mark": true}, "claude": true}));
    ui.send(json!({"type": "listening", "on": true}));
    ui.send(json!({"type": "state", "phase": "idle", "text": "", "running": false}));
    std::thread::sleep(Duration::from_millis(1500));
    if open { ui.open() }
    std::thread::sleep(Duration::from_millis(900));
    let [shown, hand] = ui.seen().windows.map(|h| HWND(h as _));
    let at = |h: HWND| { let mut r = RECT::default(); unsafe { GetWindowRect(h, &mut r) }.expect("a window"); r };
    let first = at(hand);
    let f = ui.frame().expect("it shows");
    let from = ((f[0] + f[2]) / 2, f[1] + 60);
    // down and to the right, a stop, back to the left, and let go near the lower right corner
    let way = |t: f64| -> (i32, i32) {
        let ease = |a: f64, b: f64| { let k = ((t - a) / (b - a)).clamp(0.0, 1.0); k * k * (3.0 - 2.0 * k) };
        ((from.0 as f64 + 420.0 * ease(0.0, 450.0) - 260.0 * ease(800.0, 1150.0) + 880.0 * ease(1150.0, 1600.0)) as i32, (from.1 as f64 + 330.0 * ease(0.0, 450.0) + 640.0 * ease(1150.0, 1600.0)) as i32)
    };
    let send = |m, (x, y): (i32, i32)| unsafe { let _ = windows::Win32::UI::WindowsAndMessaging::PostMessageW(Some(hand), m, WPARAM(1), LPARAM((((y - first.top) << 16) | ((x - first.left) & 0xffff)) as isize)); };
    send(0x201, from);
    let (began, mut up, mut all) = (Instant::now(), false, vec![]);
    while began.elapsed() < Duration::from_millis(3000) {
        let t = began.elapsed().as_secs_f64() * 1000.0;
        if t < 1700.0 { send(0x200, way(t)) } else if !up { up = true; send(0x202, way(t)) }
        if t >= all.len() as f64 * 100.0 {
            all.push((at(shown), picture(shown), (!up).then(|| way(t))));
        }
        std::thread::sleep(Duration::from_millis(4));
    }
    let (w, h) = (2560u32, 1392u32);
    let mut sheet = image::RgbaImage::from_pixel(6 * 430, 5 * 240, image::Rgba([80, 88, 98, 255]));
    for (i, (r, p, mouse)) in all.iter().enumerate() {
        let mut screen = image::RgbaImage::from_pixel(w, h, image::Rgba([214, 220, 226, 255]));
        for (x, y, c) in p.enumerate_pixels() {
            let (a, b) = (r.left - corner.0 + x as i32, r.top - corner.1 + y as i32);
            if a >= 0 && b >= 0 && a < w as i32 && b < h as i32 && (c[0] | c[1] | c[2]) != 0 { screen.put_pixel(a as u32, b as u32, *c) }
        }
        if let Some((x, y)) = mouse {
            for n in 0..10 { for m in 0..=n { let (a, b) = (x - corner.0 + m, y - corner.1 + n); if a >= 0 && b >= 0 && a < w as i32 && b < h as i32 { screen.put_pixel(a as u32, b as u32, image::Rgba([220, 30, 30, 255])) } } }
        }
        let small = image::imageops::resize(&screen, 424, 231, image::imageops::FilterType::Triangle);
        image::imageops::overlay(&mut sheet, &small, (i as i64 % 6) * 430 + 3, (i as i64 / 6) * 240 + 3);
        if [4, 9, 13, 19].contains(&i) {
            let c = (((r.left + r.right) / 2 - corner.0).max(300) - 300, ((r.top - corner.1) + 1500).max(0));
            image::imageops::crop_imm(&screen, (c.0 as u32).min(w - 600), (c.1 as u32).min(h - 500), 600, 500).to_image().save(std::path::Path::new(folder).join(format!("drag-{}{i}.png", if open { "open-" } else { "" }))).expect("a file");
        }
    }
    sheet.save(std::path::Path::new(folder).join(if open { "drag-open.png" } else { "drag.png" })).expect("a file");
}
fn main() {
    let folder = std::env::args().nth(1);
    if std::env::args().nth(2).as_deref() == Some("drag") {
        let f = folder.expect("a folder");
        std::thread::scope(|s| { for open in [false, true] { let f = &f; s.spawn(move || drag(f, open)); } });
        return;
    }
    let began = Instant::now();
    let ui = Ui::start_with(Arc::new(|_, _| {}), Options { corner: Some((-6000, 80)), dpi: std::env::args().nth(2).and_then(|v| v.parse().ok()) });
    let st = |phase: &str, text: &str, more: Value| {
        let mut m = json!({"type": "state", "phase": phase, "text": text, "hint": "", "running": false});
        m.as_object_mut().expect("an object").extend(more.as_object().cloned().unwrap_or_default());
        ui.send(m);
    };
    st("idle", "", json!({}));
    while ui.seen().first.is_none() && began.elapsed() < Duration::from_secs(5) {
        std::thread::sleep(Duration::from_millis(1));
    }
    println!("first picture after {:.0} ms, seen here after {:.0} ms", ui.seen().first.unwrap_or(-1.0), began.elapsed().as_secs_f64() * 1000.0);
    let wait = |ms| std::thread::sleep(Duration::from_millis(ms));
    let cost = |name: &str, secs: f64| {
        wait(1200);
        let (a, n) = (busy(), ui.seen().drawn);
        wait((secs * 1000.0) as u64);
        println!("{name}: {:.2} % of one core, {:.1} pictures a second", (busy() - a) / secs * 100.0, (ui.seen().drawn - n) as f64 / secs);
    };
    let shot = |name: &str| if let Some(f) = &folder {
        let h = HWND(ui.seen().windows[0] as _);
        picture(h).save(std::path::Path::new(f).join(format!("window-{name}.png"))).expect("a file");
    };
    wait(500);
    let m = memory();
    println!("memory {:.0} MB in use, {:.0} MB its own", m.0, m.1);
    unsafe {
        for h in ui.seen().windows {
            let h = HWND(h as _);
            println!("window: visible {}, style {:#x}", IsWindowVisible(h).as_bool(), GetWindowLongPtrW(h, GWL_EXSTYLE));
        }
    }
    shot("idle");
    cost("idle", 6.0);
    ui.send(json!({"type": "listening", "on": false}));
    cost("asleep", 4.0);
    ui.send(json!({"type": "listening", "on": true}));
    st("working", "Open Notepad", json!({"running": true, "kind": "open"}));
    cost("working", 4.0);
    shot("working");
    st("working", "Write a shopping list in Notepad", json!({"running": true}));
    cost("thinking", 4.0);
    st("listening", "Write a shopping list", json!({}));
    ui.send(json!({"type": "level", "value": 0.5}));
    cost("listening", 4.0);
    st("say", "Dana wants to know if Friday lunch works.", json!({}));
    cost("an answer", 3.0);
    let flow = json!({"kind": "flow", "w": 330, "h": 292, "items": [{"points": [[165, 52], [165, 96]], "seg": 0, "text": "so"}, {"points": [[165, 196], [165, 240]], "seg": 0, "text": ""}, {"t": "rect", "box": [65, 8, 265, 52], "text": "Mail arrives"}, {"t": "diamond", "box": [55, 96, 275, 196], "text": "From a person?"}, {"t": "ellipse", "box": [65, 240, 265, 284], "text": "Reply today"}]});
    st("say", "x", json!({"card": {"title": "How a mail is handled", "text": "Only mail from people needs you.", "view": flow}}));
    cost("a card with a diagram", 3.0);
    shot("card");
    st("idle", "", json!({}));
    ui.open();
    wait(700);
    shot("panel");
    cost("panel", 3.0);
    println!("frame {:?}", ui.frame());
    let m = memory();
    println!("memory {:.0} MB in use, {:.0} MB its own", m.0, m.1);
    ui.send(json!({"type": "close"}));
    wait(300);
    // one change after the other, so that it always moves
    let (a, n) = (busy(), ui.seen().drawn);
    for i in 0..20 {
        st("say", if i % 2 == 0 { "Yes" } else { "Dana wants to know if Friday lunch works. She needs an answer by Thursday." }, json!({}));
        wait(200);
    }
    println!("always moving: {:.2} % of one core, {:.1} pictures a second", (busy() - a) / 4.0 * 100.0, (ui.seen().drawn - n) as f64 / 4.0);
    // the same with cards that hold a picture
    let bars = json!({"title": "Hours this week", "text": "Tuesday was the longest day.", "view": {"kind": "bars", "unit": "h", "items": [["Monday", 6], ["Tuesday", 9], ["Wednesday", 7.5], ["Thursday", 4], ["Friday", 2.25]]}});
    let table = json!({"title": "The two plans", "text": "The yearly plan saves $24.", "view": {"kind": "table", "columns": ["", "Monthly", "Yearly"], "rows": [["Price a year", "$120", "$96"], ["Cancel any time", "Yes", "No"], ["Storage", "50 GB", "200 GB"]]}});
    let (a, n) = (busy(), ui.seen().drawn);
    for i in 0..20 {
        st("say", "x", json!({"card": if i % 2 == 0 { &bars } else { &table }}));
        wait(200);
    }
    println!("cards in turn: {:.2} % of one core, {:.1} pictures a second", (busy() - a) / 4.0 * 100.0, (ui.seen().drawn - n) as f64 / 4.0);
}
