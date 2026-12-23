//! desk serve: the controls server alone. desk bench: does what it is told, one JSON line each, for tests/golden/desk_bench.py.
use dive_desk::{commands, hands, screen, sight};
use dive_types::{Map, Picture, Value, View, json};
use std::io::{BufRead, Write};
use std::time::Instant;

/// A mouse and keyboard that are not there. Nothing reaches the PC.
struct Pretend(std::sync::Mutex<(i32, i32)>);
impl hands::Device for Pretend {
    fn cursor(&self) -> (i32, i32) { *self.0.lock().unwrap() }
    fn set_cursor(&self, x: i32, y: i32) { *self.0.lock().unwrap() = (x, y) }
    fn down(&self, _: i32) -> bool { false }
    fn send(&self, items: &[windows::Win32::UI::Input::KeyboardAndMouse::INPUT]) -> bool {
        let m = unsafe { items[0].Anonymous.mi };
        if items[0].r#type.0 == 0 && m.dwFlags.0 & 1 != 0 { *self.0.lock().unwrap() = ((m.dx as f64 * 2560.0 / 65536.0) as i32, (m.dy as f64 * 1440.0 / 65536.0) as i32) }
        true
    }
    fn desktop(&self) -> (i32, i32, i32, i32) { (0, 0, 2560, 1440) }
}
fn main() {
    dive_desk::dpi_aware();
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().is_some_and(|a| a == "serve") { return dive_desk::controls::serve(&args[1..]) }
    let (eyes, all, ok) = (screen::Eyes::new(), screen::screens(), || Ok(()));
    let h = hands::Hands::with(Box::new(Pretend(Default::default())), vec![]);
    h.begin();
    let raw = |path: &str, w: usize, h: usize| Picture { w, h, rgb: std::fs::read(path).expect("a raw picture") };
    let mut kept: Option<Picture> = None;
    for line in std::io::stdin().lock().lines().map_while(|l| l.ok()) {
        let words: Vec<&str> = line.split('|').collect();
        let n = |i: usize| words[i].parse::<i64>().expect("a number");
        let t = Instant::now();
        let mut ms = None;
        let r: Value = match words[0] {
            "read" => json!(eyes.read(n(1) as isize, screen::frame(n(1) as isize).unwrap(), 9.0).unwrap().iter().map(|e| json!([e.role, e.name, [e.l, e.t, e.r, e.b], e.state])).collect::<Vec<_>>()),
            "grab" => { std::hint::black_box(screen::grab(all[0])); Value::Null } // the picture is gone at once
            "look" => { // what a look does: the controls while the picture is taken
                std::thread::scope(|s| { s.spawn(|| eyes.read(n(1) as isize, all[0], 9.0)); std::hint::black_box(screen::grab(all[0])); });
                Value::Null
            }
            "settle" => { eyes.settle(&ok, 0.9).unwrap(); Value::Null }
            "load" => { kept = Some(raw(words[1], n(2) as usize, n(3) as usize)); Value::Null }
            "ocr" => json!(sight::read(kept.as_ref().unwrap()).unwrap()),
            "picture" => {
                let mut v = View { shot: Some(std::sync::Arc::new(kept.clone().unwrap())), ..Default::default() };
                let t = Instant::now();
                let size = v.picture(n(1) as usize).len();
                ms = Some(t.elapsed());
                json!(size)
            }
            "script" => json!(commands::run_script("'hi'", &Map::new(), &ok).unwrap()),
            "stop" => { let a = Instant::now(); let _ = commands::run_script("Start-Sleep 20", &Map::new(), &|| if a.elapsed().as_millis() > 700 { Err(dive_types::Fault::Stopped) } else { Ok(()) }); Value::Null }
            "apps" => json!(hands::installed().unwrap()),
            "click" => { h.click(50.0, 50.0, "left", 1, None).unwrap(); Value::Null }
            "type" => { h.type_text(&"Hello there. ".repeat(40)).unwrap(); Value::Null }
            "drag" => { h.drag(&[(100.0, 100.0), (900.0, 700.0)], "left", None).unwrap(); Value::Null }
            _ => break,
        };
        println!("{}", json!([ms.unwrap_or(t.elapsed()).as_secs_f64() * 1e3, r]));
        let _ = std::io::stdout().flush();
    }
}
