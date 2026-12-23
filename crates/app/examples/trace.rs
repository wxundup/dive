use std::time::{Duration, Instant};
use dive_types::json;
fn main() {
    let t = Instant::now(); let args: Vec<String> = std::env::args().collect();
    dive_desk::dpi_aware();
    let listen = args[2] == "listen";
    let app = dive_app::App::start(args[1].clone().into(), Default::default(), listen, |_| std::process::exit(1));
    println!("started {:?}", t.elapsed());
    while app.seen().first.is_none() { std::thread::sleep(Duration::from_millis(1)) }
    println!("window {:?} own count {:?}", t.elapsed(), app.seen().first);
    while app.core().is_none() { std::thread::sleep(Duration::from_millis(1)) }
    println!("core {:?}, pictures meanwhile {}", t.elapsed(), app.seen().drawn);
    std::thread::sleep(Duration::from_secs(3));
    let d = app.seen().drawn; let t = Instant::now();
    for i in 0..8 { app.send(json!({"type":"state","phase":"working","text":format!("Step {i}"),"hint":"","running":true,"kind":"click"})); app.send(json!({"type":"step","step":{"text":format!("Step {i}"),"kind":"click","t":1.0}})); std::thread::sleep(Duration::from_millis(500)); }
    println!("pictures a second {:.0}", (app.seen().drawn - d) as f64 / t.elapsed().as_secs_f64());
    let (mut a, mut b, mut c, mut e) = Default::default();
    unsafe { let _ = windows::Win32::System::Threading::GetProcessTimes(windows::Win32::System::Threading::GetCurrentProcess(), &mut a, &mut b, &mut c, &mut e); }
    println!("kernel {} ms user {} ms", c.dwLowDateTime / 10000, e.dwLowDateTime / 10000);
    std::process::exit(0);
}
