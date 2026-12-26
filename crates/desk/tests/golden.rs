//! The same questions as tests/golden/desk.py, and the answers of the Python version.
use dive_desk::canvas::{self, Board, Box4, Desk, Sketch};
use dive_desk::commands::{self, Commands, Save};
use dive_desk::hands::Hands;
use dive_desk::{controls, screen, sight, text};
use dive_types::{Area, Fault, Map, Picture, Result, Value, json};

fn golden(name: &str) -> Value {
    let at = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden").join(format!("{name}.json"));
    serde_json::from_slice(&std::fs::read(at).unwrap()).unwrap()
}
fn list(v: &Value) -> &Vec<Value> { v.as_array().unwrap_or_else(|| panic!("not a list: {v}")) }
fn s(v: &Value) -> &str { v.as_str().unwrap_or_else(|| panic!("not a text: {v}")) }
fn f(v: &Value) -> f64 { v.as_f64().unwrap_or_else(|| panic!("not a number: {v}")) }
fn area(v: &Value) -> Area { let n = |i: usize| v[i].as_i64().unwrap() as i32; (n(0), n(1), n(2), n(3)) }
/// Equal, where 1 and 1.0 are the same number.
fn same(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(a), Value::Number(b)) => a.as_f64() == b.as_f64(),
        (Value::Array(a), Value::Array(b)) => a.len() == b.len() && a.iter().zip(b).all(|(a, b)| same(a, b)),
        (Value::Object(a), Value::Object(b)) => a.len() == b.len() && a.iter().all(|(k, v)| b.get(k).is_some_and(|w| same(v, w))),
        _ => a == b,
    }
}
#[track_caller]
fn check(got: Value, want: &Value, about: &dyn std::fmt::Debug) {
    assert!(same(&got, want), "{about:?}\n  got {got}\n want {want}");
}
/// As tried() in the Python script.
fn tried<T: Into<Value>>(r: Result<T>) -> Value {
    match r { Ok(v) => json!({"ok": v.into()}), Err(e) => json!({"no": e.to_string()}) }
}

#[test]
fn text_as_python() {
    let g = golden("text");
    for c in list(&g["str"]) {
        assert_eq!((text::str_(&c[0]).as_str(), text::repr(&c[0]).as_str(), text::truthy(Some(&c[0]))), (s(&c[1]), s(&c[2]), c[3].as_bool().unwrap()));
        let back: Value = serde_json::from_str(&text::dumps(&c[0])).unwrap();
        assert!(text::dumps(&c[0]).is_ascii() && same(&back, &c[0]));
        if c[0].is_string() { assert_eq!(text::dumps(&c[0]), s(&c[4])) }
    }
    for c in list(&g["line"]) { assert_eq!((text::one_line(s(&c[0])).as_str(), text::strip(s(&c[0]))), (s(&c[1]), s(&c[2]))) }
    for c in list(&g["quote"]) { assert_eq!(text::quote(s(&c[0])), s(&c[1])) }
}

#[test]
fn sight_as_python() {
    let g = golden("sight");
    for c in list(&g["spell"]) { assert_eq!(sight::spell(s(&c[0])), s(&c[1]), "{c}") }
    for c in list(&g["find"]) {
        let lines: Vec<Vec<sight::Word>> = list(&c[0]).iter().map(|l| list(l).iter().map(|w| (s(&w[0]).into(), f(&w[1]), f(&w[2]), f(&w[3]), f(&w[4]))).collect()).collect();
        let got: Vec<Value> = sight::find(&lines, s(&c[1])).iter().map(|b| json!([b.0, b.1, b.2, b.3])).collect();
        check(got.into(), &c[2], &(&c[0], &c[1]));
    }
}

#[test]
fn apps_as_python() {
    let g = golden("hands");
    let apps = list(&g["apps"]).iter().map(|a| (s(&a[0]).to_string(), s(&a[1]).to_string())).collect();
    let h = Hands::with(Box::new(dive_desk::apart::Posted::default()), apps);
    for c in list(&g["find"]) {
        let n = s(&c[0]);
        check(json!([n, h.find_app(n, false), h.find_app(n, true)]), &json!([c[0], c[1], c[2]]), &n);
        let (near, want) = (h.near(n), list(&c[3]).iter().map(s).collect::<Vec<_>>()); // a name is told once now, so there is room for more of them
        assert!(near.len() >= want.len() && near.iter().zip(&want).all(|(a, b)| a == b) && (1..near.len()).all(|i| !near[..i].contains(&near[i])), "{n}: {near:?} {want:?}");
    }
}

/// What is sent to Windows.
#[cfg(windows)]
mod input {
use super::*;
use dive_desk::hands::{self, Device};
use parking_lot::Mutex;
use std::sync::Arc;
use windows::Win32::UI::Input::KeyboardAndMouse::*;

/// Real answers about the keyboard, pretend input.
#[derive(Default)]
struct Fake { log: Mutex<Vec<Value>>, batches: Mutex<Vec<usize>>, at: Mutex<(i32, i32)> }
struct Shared(Arc<Fake>);
impl Device for Shared {
    fn cursor(&self) -> (i32, i32) { *self.0.at.lock() }
    fn set_cursor(&self, x: i32, y: i32) { *self.0.at.lock() = (x, y); self.0.log.lock().push(json!(["c", x, y])) }
    fn down(&self, _: i32) -> bool { false }
    fn desktop(&self) -> (i32, i32, i32, i32) { (-1920, -31, 4480, 1471) }
    fn send(&self, items: &[INPUT]) -> bool {
        self.0.batches.lock().push(items.len());
        for i in items {
            self.0.log.lock().push(unsafe { if i.r#type == INPUT_MOUSE {
                let m = i.Anonymous.mi;
                if m.dwFlags.0 & 0x8000 != 0 { *self.0.at.lock() = (((m.dx - 1) as f64 * 4480.0 / 65536.0) as i32 - 1920, ((m.dy - 1) as f64 * 1471.0 / 65536.0) as i32 - 31) }
                json!(["m", m.dx, m.dy, m.mouseData, m.dwFlags.0])
            } else { let k = i.Anonymous.ki; json!(["k", k.wVk.0, k.wScan, k.dwFlags.0]) } });
        }
        true
    }
}
#[test]
fn hands_as_python() {
    let g = golden("hands");
    let mut layout = [0u16; 9];
    unsafe { GetKeyboardLayoutNameW(&mut layout).unwrap() };
    assert_eq!(String::from_utf16_lossy(&layout[..8]), s(&g["layout"]), "the golden file was made with another keyboard layout");
    for c in list(&g["keys"]) { check(tried(hands::parse_keys(s(&c[0])).map(|k| json!(k))), &c[1], &c[0]) }
    let text = |v: &Value| v.as_str().map(String::from);
    // RECORD=1 writes down what is sent to Windows now. Look at the differences first
    let (record, now) = (std::env::var_os("RECORD").is_some(), Mutex::new(g.clone()));
    let now = &now;
    std::thread::scope(|all| for (i, c) in list(&g["input"]).iter().enumerate() {
        all.spawn(move || {
            let fake: Arc<Fake> = Arc::new(Fake { at: Mutex::new((700, 400)), ..Default::default() });
            let h = Hands::with(Box::new(Shared(fake.clone())), vec![]);
            h.begin();
            let a = &c[1];
            let r = match s(&c[0]) {
                "type" => h.type_text(s(a)),
                "keys" => h.keys(s(a)),
                "click" => h.click(f(&a[0]), f(&a[1]), s(&a[2]), f(&a[3]) as u32, text(&a[4]).as_deref()),
                "press" => h.press(s(&a[0]), f(&a[1]) as u32, f(&a[2]) as u32),
                "scroll" => h.scroll(f(&a[0]), f(&a[1]), f(&a[2]) as i32),
                "drag" => h.drag(&list(&a[0]).iter().map(|p| (f(&p[0]), f(&p[1]))).collect::<Vec<_>>(), s(&a[1]), text(&a[2]).as_deref()),
                _ => h.glide(f(&a[0]), f(&a[1])),
            };
            if record { return now.lock()["input"][i][2]["log"] = Value::Array(fake.log.lock().clone()) }
            check(Value::Array(fake.log.lock().clone()), &c[2]["log"], &(&c[0], a));
            check(json!(r.err().map(|e| e.to_string())), &c[2]["no"], &(&c[0], a));
            // what belongs together goes to Windows together
            let batches = fake.batches.lock();
            match s(&c[0]) { "keys" | "click" => assert!(batches.len() <= 1, "{c}"), "type" => { let n = s(a).chars().count(); assert_eq!(batches.len(), n.div_ceil(if n <= 160 { n.div_ceil(12).max(2) } else { 40 })) } _ => {} }
        });
    });
    if record { std::fs::write(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden/hands.json"), now.lock().to_string()).unwrap() }
}
}

#[test]
fn screen_as_python() {
    let g = golden("screen");
    for c in list(&g["screens"]) {
        let all = screen::ordered(list(&c[0]).iter().map(area).collect());
        assert_eq!((all.clone(), screen::describe(&all).as_str()), (list(&c[1]).iter().map(area).collect(), s(&c[2])));
    }
    for c in list(&g["cover"]) {
        let (w, h, on, own) = (f(&c[0]) as usize, f(&c[1]) as usize, area(&c[2]), area(&c[3]));
        let mut px = vec![0; w * h];
        screen::cover(&mut px, (w, h), 1, on, own);
        let hit: Vec<usize> = (0..w * h).filter(|i| px[*i] != 0).collect();
        let edge = |v: &mut dyn Iterator<Item = usize>| { let v: Vec<_> = v.collect(); (*v.iter().min().unwrap(), v.iter().max().unwrap() + 1) };
        let bounds = (!hit.is_empty()).then(|| { let ((l, r), (t, b)) = (edge(&mut hit.iter().map(|i| i % w)), edge(&mut hit.iter().map(|i| i / w))); [l, t, r, b] });
        check(json!([bounds, hit.len()]), &c[4], c);
    }
    for c in list(&g["gray"]) { assert_eq!(screen::gray(&[f(&c[0][2]) as u8, f(&c[0][1]) as u8, f(&c[0][0]) as u8, 0]) as f64, f(&c[1])) }
    for c in list(&g["value"]) {
        let (low, high, step) = (f(&c[0]), f(&c[1]), f(&c[4]));
        let got = if c[2] == true { Err(Fault::Failed("this control is read only".into())) } else { screen::wanted(s(&c[5]), low, high).and_then(|w| screen::taken(w, c[3].as_f64().unwrap_or(w), low, high, step)) };
        check(tried(got), &c[6], c);
    }
    for c in list(&g["g"]) { assert_eq!(text::g(f(&c[0])), s(&c[1])) }
}

fn map(v: &Value) -> Map<String, Value> { v.as_object().unwrap().clone() }
#[test]
fn commands_as_python() {
    let g = golden("commands");
    if cfg!(windows) { assert_eq!(commands::PRELUDE, s(&g["prelude"])) }
    for c in list(&g["words"]) { assert_eq!((commands::words(s(&c[0])).as_str(), commands::mark(s(&c[0])).as_str()), (s(&c[1]), s(&c[2]))) }
    for c in list(&g["fill"]) { check(commands::fill(&c[0], &map(&c[1])), &c[2], &c[0]) }
    if cfg!(windows) { for c in list(&g["patterns"]) { check(json!([c[0], commands::REFUSED.is_match(s(&c[0])).unwrap(), commands::ALWAYS_ASK.is_match(s(&c[0])).unwrap()]), c, c) } }
    let folder = std::env::temp_dir().join(format!("dive-golden-{}", std::process::id()));
    let c = Commands::new(&folder);
    let (long, many, t) = ("x".repeat(200), json!(vec!["z".repeat(100); 7]), |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>());
    let save = |name: &str, about: &str, say: Value, inputs: &[&str], do_: Value, ps: Option<&str>| c.save(name, Save { about, say: Some(&say), inputs: &t(inputs), do_: Some(&do_), ps }).unwrap();
    save("Pick", "Picks one", json!(["take {what} please now", "grab {what}"]), &["what"], json!([{"a": "click", "on": "{what}", "t": 0.5}]), None);
    save("Morning", "", json!("good morning"), &[], json!([{"a": "open", "app": "Größe ☕"}]), None);
    save("send {who} a {thing}", &long, json!(["{a} and {a}", "tell {who} {thing}"]), &["who", "thing"], Value::Null, Some("Write-Output $who"));
    save("clean", "Cleans \u{2028} \u{7f} \u{1}", Value::Null, &["folder", "deep"], Value::Null, Some("ToBin $folder"));
    save("  Big   Name  that is much longer than forty characters  ", "5", many, &["a", "b", "c", "d", "e", "f", "g", "h"], json!([1]), None);
    save("count", "Counts", json!([]), &["n"], Value::Null, Some("Write-Output ($a.n + 1)"));
    let count = "Write-Output ($a.n + 1)";
    c.allow("count", count, &map(&json!({"n": 4}))).unwrap();
    c.allow("count", count, &map(&json!({"n": "C:\\b", "m": "a/b", "k": "z"}))).unwrap();
    c.allow("clean", "ToBin $folder", &map(&json!({"folder": "D:\\q"}))).unwrap();
    save("PICK!", "Again", json!(["take {what} please now"]), &["what"], json!([{"a": "key", "k": "a"}]), None);
    assert_eq!(std::fs::read_to_string(folder.join("data/commands.json")).unwrap(), if cfg!(windows) { s(&g["file"]).to_string() } else { s(&g["file"]).replace("\r\n", "\n") });
    assert_eq!(Commands::new(&folder).all(), c.all()); // and it reads its own file
    std::fs::remove_dir_all(&folder).unwrap();
    assert_eq!(c.listing(), s(&g["listing"]));
    for m in list(&g["match"]) { check(json!(c.matching(s(&m[0])).map(|(n, i)| json!([n, i]))), &m[1], &m[0]) }
    for m in list(&g["get"]) { check(tried(c.get(s(&m[0]))), &m[1], &m[0]) }
    if cfg!(windows) { for m in list(&g["yes"]) { check(tried(c.needs_yes(s(&m[0]), &map(&m[1]), m[2].as_str())), &m[3], m) } }
}

#[test]
fn controls_as_python() {
    let g = golden("controls");
    let wins = |v: &Value| list(v).iter().map(|w| (w[0].as_i64().unwrap() as isize, s(&w[1]).to_string(), s(&w[2]).to_string())).collect::<Vec<_>>();
    let all = controls::told_apart(wins(&g["apart"][0]));
    assert_eq!(all, wins(&g["apart"][1]));
    for c in list(&g["window"]).iter().filter(|c| cfg!(windows) || c[0] != "Windows Security") {
        let got = match controls::window(all.clone(), s(&c[0]), c[1].as_bool().unwrap()) { Ok(w) => json!({"ok": [w.0, w.1, w.2]}), Err(controls::No::Say(why)) => json!({"no": why}), Err(e) => panic!("{e:?}") };
        check(got, &c[2], c);
    }
    let mut labels = controls::Labels::default();
    let got: Vec<Value> = list(&g["labels"][0]).iter().filter_map(|n| labels.label(s(&n[0]), s(&n[1])).map(|l| json!([l, n[0]]))).collect();
    check(got.into(), &g["labels"][1], &"labels");
    assert_eq!(controls::HEAD, s(&g["head"]));
    if cfg!(windows) { for c in list(&g["closed"]) { assert_eq!(json!(controls::CLOSED.is_match(s(&c[0])).unwrap()), c[1], "{c}") } }
    for c in list(&g["control"]) { assert_eq!(json!(controls::CONTROL.is_match(s(&c[0])).unwrap()), c[1], "{c}") }
    let mut server = controls::Server::default();
    for c in list(&g["answers"]) { check(json!(server.answer(c[0].as_object().unwrap())), &c[1], &c[0]) }
}

// --- the pretend whiteboard ---------------------------------------------------------------------
type Els = Vec<Map<String, Value>>;
struct Sim { kind: &'static str, els: Els, z: f64, ox: f64, oy: f64, deaf: bool, sel: bool, undo: Vec<Els>, at: (f64, f64), log: Vec<Value>, fresh: usize }
const AREA: Box4 = (0.0, 0.0, 700.0, 500.0);
fn half(v: f64) -> i32 { (v + 0.5).floor() as i32 }
fn add_to(e: &mut Map<String, Value>, k: &str, d: f64) { let v = f(&e[k]) + d; e[k] = json!(v); }
impl Desk for Sim {
    fn open(&mut self) -> Result { Ok(()) }
    fn close(&mut self, _: bool) -> Result { Ok(()) }
    fn pause(&mut self, _: f64) -> Result { Ok(()) }
    fn grab(&mut self, a: Area) -> Picture {
        let mut p = Picture::new((a.2 - a.0) as usize, (a.3 - a.1) as usize);
        p.rgb.fill(255);
        for e in &self.els {
            let (l, t, r, b) = canvas::extent(e);
            let (l, t, r, b) = (half(l * self.z + self.ox) - a.0, half(t * self.z + self.oy) - a.1, half(r * self.z + self.ox) - a.0, half(b * self.z + self.oy) - a.1);
            let (r, b) = (r.max(l + 1).min(p.w as i32), b.max(t + 1).min(p.h as i32));
            let (l, t) = (l.max(0), t.max(0));
            let ink = if e["type"] == "text" { [60, 60, 60] } else { [10, 90, 200] };
            for y in t..b { for x in l..r { let i = (y as usize * p.w + x as usize) * 3; p.rgb[i..i + 3].copy_from_slice(&ink) } }
        }
        p
    }
    fn move_to(&mut self, x: f64, y: f64) -> Result { self.at = (x, y); self.log.push(json!(["move", x, y])); Ok(()) }
    fn click(&mut self, x: f64, y: f64) -> Result { self.at = (x, y); self.sel = false; self.log.push(json!(["click", x, y])); Ok(()) }
    fn key(&mut self, k: &str) -> Result {
        self.log.push(json!(["key", k]));
        match k {
            "ctrl+a" => self.sel = true,
            "escape" => self.sel = false,
            "delete" if self.sel => self.undo.push(std::mem::take(&mut self.els)),
            "ctrl+z" => if let Some(e) = self.undo.pop() { self.els = e },
            "shift+1" if !self.els.is_empty() => {
                let (l, t, r, b) = canvas::around(self.els.iter());
                self.z = 1f64.min((AREA.2 - 40.0) / (r - l)).min((AREA.3 - 40.0) / (b - t));
                (self.ox, self.oy) = (350.0 - (l + r) / 2.0 * self.z, 250.0 - (t + b) / 2.0 * self.z);
            }
            "ctrl+-" => { self.z *= 0.8; (self.ox, self.oy) = (350.0 + (self.ox - 350.0) * 0.8, 250.0 + (self.oy - 250.0) * 0.8) }
            _ => {}
        }
        Ok(())
    }
    fn press(&mut self, k: &str, n: i64) -> Result {
        self.log.push(json!(["press", k, n]));
        let d = (n * if k.starts_with("shift+") { 10 } else { 1 }) as f64;
        let (x, y) = match k.rsplit('+').next().unwrap() { "left" => (-d, 0.0), "right" => (d, 0.0), "up" => (0.0, -d), _ => (0.0, d) };
        let from = self.els.len() - self.fresh;
        for e in &mut self.els[from..] { add_to(e, "x", x); add_to(e, "y", y) }
        Ok(())
    }
    fn paste(&mut self, text: &str) -> Result {
        let data: Value = serde_json::from_str(text).unwrap();
        self.log.push(json!(["paste", data]));
        if self.deaf { return Ok(()) }
        let mut new: Els = list(&data["elements"]).iter().map(map).collect();
        let (l, t, r, b) = canvas::around(new.iter());
        let (x, y) = if self.kind == "excalidraw" { self.at } else { (350.0, 250.0) };
        let (dx, dy) = ((x - self.ox) / self.z - (l + r) / 2.0, (y - self.oy) / self.z - (t + b) / 2.0);
        for e in &mut new { add_to(e, "x", dx); add_to(e, "y", dy) }
        self.undo.push(self.els.clone());
        self.fresh = new.len();
        self.els.extend(new);
        Ok(())
    }
    fn copy(&mut self) -> Result<String> { self.log.push(json!(["copy"])); Ok(json!({"type": "x", "elements": self.els, "files": {"f": 1}}).to_string()) }
}
/// sketch.py for plain boxes
struct Boxes;
impl Sketch for Boxes {
    type Item = Box4;
    fn bounds(&self, i: &[Box4]) -> Box4 { i.iter().fold((f64::MAX, f64::MAX, f64::MIN, f64::MIN), |a, b| (a.0.min(b.0), a.1.min(b.1), a.2.max(b.2), a.3.max(b.3))) }
    fn fit(&self, i: &[Box4], a: Box4) -> Vec<Box4> {
        let (l, t, r, b) = self.bounds(i);
        let k = 1f64.min((a.2 - a.0) / 1f64.max(r - l)).min((a.3 - a.1) / 1f64.max(b - t));
        self.resize(i, k, (a.0 + a.2) / 2.0 - (l + r) / 2.0 * k, (a.1 + a.3) / 2.0 - (t + b) / 2.0 * k)
    }
    fn resize(&self, i: &[Box4], k: f64, dx: f64, dy: f64) -> Vec<Box4> { i.iter().map(|b| (b.0 * k + dx, b.1 * k + dy, b.2 * k + dx, b.3 * k + dy)).collect() }
    fn excalidraw(&self, items: &[Box4], k: f64, tldraw: bool) -> Vec<Value> {
        items.iter().enumerate().map(|(i, b)| json!({"id": format!("n{i}"), "type": "rectangle", "x": b.0 * k, "y": b.1 * k, "width": (b.2 - b.0) * k, "height": (b.3 - b.1) * k, "strokeColor": "#1e1e1e", "tl": tldraw})).collect()
    }
    fn width(&self, text: &str, size: f64) -> f64 { text.chars().count() as f64 * size * 0.5 }
    fn color(&self, name: &str, inside: bool) -> Option<String> {
        Some(match (name, inside) { ("red", false) => "#e03131", ("blue", true) => "#a5d8ff", ("yellow", true) => "#ffec99", _ => return None }.into())
    }
}
fn board(kind: &str, els: &Value, z: &Value, ox: &Value, oy: &Value, deaf: bool) -> Board<Sim, Boxes> {
    let kind = canvas::which(kind).unwrap();
    Board::new(kind, Sim { kind, els: list(els).iter().map(map).collect(), z: f(z), ox: f(ox), oy: f(oy), deaf, sel: false, undo: vec![], at: (0.0, 0.0), log: vec![], fresh: 0 }, Boxes, AREA, 1.0)
}
fn boxes(v: &Value) -> Vec<Box4> { list(v).iter().map(|b| (f(&b[0]), f(&b[1]), f(&b[2]), f(&b[3]))).collect() }

#[test]
fn canvas_which_and_what_is_new() {
    let g = golden("canvas");
    for c in list(&g["which"]) { assert_eq!(json!(canvas::which(s(&c[0]))), c[1]) }
    let picture = |v: &Value| { let h = s(v); Picture { w: 40, h: 30, rgb: (0..h.len()).step_by(2).map(|i| u8::from_str_radix(&h[i..i + 2], 16).unwrap()).collect() } };
    for c in list(&g["new"]) { check(json!(canvas::new_on(&picture(&c[0]), &picture(&c[1])).map(|b| [b.0, b.1, b.2, b.3])), &c[2], &"new") }
}
#[test]
fn canvas_add_as_python() {
    let g = golden("canvas");
    std::thread::scope(|all| for c in list(&g["add"]) {
        all.spawn(move || {
            let mut b = board(s(&c[0]), &c[4], &c[1], &c[2], &c[3], c[6] == true);
            let r = b.add(&boxes(&c[5]));
            check(tried(r.map(|r| json!([r.0, r.1, r.2, r.3]))), &c[7], c);
            check(json!(b.zoom), &c[8], c);
            check(json!(b.desk.log), &c[9], c);
        });
    });
}
#[test]
fn canvas_read_as_python() {
    let g = golden("canvas");
    std::thread::scope(|all| for c in list(&g["read"]) {
        all.spawn(move || {
            let mut b = board("excalidraw", &c[3], &c[0], &c[1], &c[2], false);
            let r = b.read().map(|g| g.to_vec()).map(|g| json!(g.iter().map(|g| g.iter().map(|i| b.elements[*i]["id"].clone()).collect::<Vec<_>>()).collect::<Vec<_>>()));
            check(tried(r), &c[4], c);
            check(json!(b.map.map(|m| [m.0, m.1, m.2])), &c[5], c);
            if b.map.is_some() {
                assert_eq!(b.listing(|x, y| (x, y), 1.0), s(&c[6]));
                assert_eq!(b.listing(|x, y| (x * 0.5 - 3.0, y * 0.5), 0.5), s(&c[7]));
            }
            check(json!(b.desk.log), &c[8], c);
        });
    });
}
#[test]
fn canvas_change_as_python() {
    let g = golden("canvas");
    let start = &g["start"];
    std::thread::scope(|all| for c in list(&g["change"]) {
        all.spawn(move || {
            let mut b = board("excalidraw", start, &c[0], &c[1], &c[2], false);
            b.read().unwrap();
            b.desk.log.clear();
            let r = b.change(list(&c[3]), &boxes(&c[4]));
            check(json!(r.err().map(|e| e.to_string())), &c[5], &c[3]);
            check(json!(b.desk.els), &c[6], &c[3]);
            check(json!(b.desk.log), &c[7], &c[3]);
        });
    });
}
