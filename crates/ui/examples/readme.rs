//! The pictures of the README that show Pip, as single frames: readme <folder>. docs/media/make.py puts them together.
use dive_types::{Value, json};
use dive_ui::app::{Held, View};
use dive_ui::fur::{GROUND, draw_pip};
use dive_ui::paint::{Canvas, Face, Paint, Rect, Type, rgb};
use dive_ui::pip::{self, Act, Look, Mood, Pip, Pose, SIZE, TOP, Want};
use dive_ui::stage::Stage;
use std::path::Path;

const EPOCH: f64 = 1.79e12;
const GREEN: u32 = 0x2c6e49;
fn look(coat: &str, ears: &str, wear: &str) -> Look {
    Look { coat: coat.into(), ears: ears.into(), wear: wear.into() }
}
fn save(to: &Path, name: &str, s: &dive_ui::paint::Shot) {
    std::fs::write(to.join(format!("{name}.png")), s.png()).expect("a file");
}
/// Pip alone, as the dot of the i. 25 pictures a second.
fn banner(p: &Paint, to: &Path) {
    let look = Look::default();
    let (mut pip, mut now) = (Pip::new(0.0), 0.0);
    pip.seed(11);
    let want = |mood| Want { mood, look: &look, held: false, level: 0.0, calm: false, speed: (0.0, 0.0), mouse: None };
    while now < 1000.0 { pip.step(now, &want(Mood::Idle)); now += 8.0 }
    let acts = [(400.0, Act::Glance(1.0, 0.3)), (1700.0, Act::Wave(1.0)), (3300.0, Act::Butterfly(1.0)), (7200.0, Act::Binky(1.0)), (8700.0, Act::Wash)];
    let (began, mut next, mut n) = (now, 0, 0);
    while now - began < 11_600.0 {
        if next < acts.len() && now - began >= acts[next].0 {
            pip.act(acts[next].1, now);
            next += 1;
        }
        pip.step(now, &want(Mood::Idle));
        if now - began >= n as f64 * 40.0 {
            // twice as large as it is put there, for smooth edges
            save(to, &format!("banner-{n:03}"), &p.picture(680, 640, 1.0, |c| c.moved(130.0, 640.0 - 430.0 * GROUND / 100.0 - 20.0, |c| draw_pip(c, 430.0, &pip.pose, &look, 83.0))).expect("a picture"));
            n += 1;
        }
        now += 4.0;
    }
}
/// The icon of dive.exe, and as a check the one in the tray, awake and asleep.
fn icon(p: &Paint, to: &Path) {
    for n in [16, 20, 24, 32, 48, 64, 128, 256] {
        for (name, look, awake) in [("icon", Look::default(), true), ("asleep", Look::default(), false), ("floppy", look("rose", "floppy", "headphones"), true)] {
            save(to, &format!("{name}-{n}"), &pip::icon(p, n, &look, awake).expect("a picture"));
        }
    }
}
/// What its ears say.
fn moods(p: &Paint, to: &Path) {
    let all = [
        ("That’s for me", GREEN, 0xffffff, Mood::Hear, look("apricot", "paddle", "none"), Pose { ..Mood::Hear.pose() }),
        ("That’s for\nsomeone else", 0xf2b44c, 0x1f2a24, Mood::Overhear, look("moss", "paddle", "none"), Mood::Overhear.pose()),
        ("Let me think", 0xd8593f, 0xffffff, Mood::Think, look("sky", "pointed", "none"), Mood::Think.pose()),
        ("Is that a yes?", 0x1b1a18, 0xffffff, Mood::Ask, look("butter", "round", "headphones"), Mood::Ask.pose()),
        ("Done", 0x2f5fa3, 0xffffff, Mood::Done, look("rose", "floppy", "bow"), Pose { arm_l: 1.0, arm_lx: -31.0, arm_ly: -4.0, arm_r: 1.0, arm_rx: 31.0, arm_ry: -4.0, ..Mood::Done.pose() }),
        ("Not listening", 0x9cc9b1, 0x1f2a24, Mood::Sleep, look("oat", "paddle", "beanie"), Mood::Sleep.pose()),
    ];
    save(to, "moods", &p.picture(2880, 652, 2.0, |c| for (i, (words, ground, ink, _, look, pose)) in all.iter().enumerate() {
        let x = i as f32 * 240.0;
        c.fill(Rect::new(x, 0.0, 240.0, 326.0), 0.0, rgb(*ground));
        c.cut(Rect::new(x, 0.0, 240.0, 326.0), |c| c.moved(x + 28.0, 118.0, |c| draw_pip(c, 184.0, pose, look, 83.0)));
        for (n, line) in words.split('\n').enumerate() {
            let t = p.text(line, Type::new(Face::Strong, 26.0), f32::INFINITY, dive_ui::paint::ONE);
            c.text(&t, x + (240.0 - t.w) / 2.0, 28.0 + n as f32 * 31.0, rgb(*ink));
        }
    }).expect("a picture"));
}
fn stage(p: (f32, f32), spot: (f32, f32), look: Value) -> Stage {
    let mut s = Stage::new(false, p, EPOCH);
    s.app.spot = spot;
    let task = |command: &str, secs: f64| json!({"at": EPOCH / 1000.0 - 300.0, "command": command, "steps": [], "result": "Done", "status": "done", "secs": secs});
    s.send(json!({"type": "settings", "settings": {"mode": "wake", "talk_key": "right ctrl", "microphone": null, "idle_mark": true, "model": "auto", "look": look, "memory": true, "decider": "free", "background_model": "opus"}, "cloud": true, "claude": true,
        "chatgpt": {"on": true, "busy": false, "email": "", "models": [], "model": ""}, "commands": [{"name": "morning setup", "about": "Opens mail", "inputs": [], "script": false}], "keys": ["right ctrl"], "mics": []}));
    s.send(json!({"type": "listening", "on": true, "problem": null}));
    s.send(json!({"type": "history", "tasks": [task("Write a shopping list in Notepad", 3.1), task("What does the second email say?", 2.2), task("Rename the photos in this folder to lowercase", 2.6), task("Turn the volume down", 0.2)]}));
    s.send(json!({"type": "state", "phase": "idle", "text": "", "hint": "", "running": false}));
    s.go(1000.0);
    s
}
/// The bar as it is: past commands, an answer, the models, and what Pip can look like.
fn panels(to: &Path) {
    const K: f32 = 1.09;
    let (w, h) = (1440.0 / K, 1090.0 / K);
    let part = |spot: (f32, f32), look: Value, go: &dyn Fn(&mut Stage)| {
        let mut s = stage((w, h), spot, look);
        go(&mut s);
        s.go(1500.0);
        s
    };
    let open = |s: &mut Stage| { s.send(json!({"type": "open"})); s.go(900.0) };
    let row = |name: &'static str| move |s: &mut Stage| { open(s); s.press("Settings"); s.go(700.0); assert!(s.press(name), "{name}"); s.go(400.0) };
    let sky = json!({"coat": "sky", "ears": "round", "wear": "headphones"});
    let refund = json!({"title": "How a refund is handled", "text": "Only old receipts need the manager.", "view": {"kind": "flow", "w": 330, "h": 330, "items": [
        {"points": [[165, 50], [165, 92]], "seg": 0, "text": ""}, {"points": [[120, 140], [70, 196]], "seg": 0, "text": "yes"}, {"points": [[210, 140], [246, 196]], "seg": 0, "text": "no"}, {"points": [[70, 240], [150, 284]], "seg": 0, "text": ""}, {"points": [[246, 240], [180, 284]], "seg": 0, "text": ""},
        {"t": "rect", "box": [105, 6, 225, 50], "text": "Customer asks"}, {"t": "diamond", "box": [66, 92, 264, 156], "text": "Under 7 days?"}, {"t": "rect", "box": [18, 196, 122, 240], "text": "Money back"}, {"t": "rect", "box": [180, 196, 312, 240], "text": "Manager decides"}, {"t": "rect", "box": [98, 284, 232, 328], "text": "Write it in the log"}]}});
    let all = [
        part((241.0 / K, 24.0), json!({"coat": "apricot"}), &open),
        part((241.0 / K, 375.0), json!({"coat": "apricot"}), &|s| s.send(json!({"type": "state", "phase": "say", "text": "x", "hint": "", "running": false, "card": refund}))),
        part((720.0 / K, 24.0), sky.clone(), &row("Model")),
        part((1200.0 / K, 24.0), sky, &row("Character")),
    ];
    for (i, s) in all.iter().enumerate() {
        save(to, &format!("panels-{i}"), &s.picture(0.0, K * 2.0));
    }
}
/// Carried over a screen by the mouse, with the bar opening to where there is room.
fn carried(to: &Path) {
    let (w, h) = (640.0f32, 340.0f32);
    let mut s = stage((w, h), (320.0, TOP), json!({"coat": "apricot"}));
    // the mouse: when it is where, and what it does there
    let way: [(f64, f32, f32); 15] = [(0.0, 460.0, 250.0), (900.0, 322.0, 44.0), (1300.0, 322.0, 44.0), (1950.0, 500.0, 150.0), (2500.0, 597.0, 132.0), (2900.0, 597.0, 132.0), (4600.0, 597.0, 144.0), (5000.0, 597.0, 140.0), (5700.0, 300.0, 130.0), (6400.0, 44.0, 278.0), (6700.0, 43.0, 278.0), (8900.0, 43.0, 205.0), (9300.0, 43.0, 205.0), (10_400.0, 322.0, 30.0), (13_200.0, 460.0, 250.0)];
    let at = |t: f64| {
        let i = way.windows(2).position(|w| t < w[1].0).unwrap_or(way.len() - 2);
        let (a, b) = (way[i], way[i + 1]);
        let k = ((t - a.0) / (b.0 - a.0)).clamp(0.0, 1.0) as f32;
        let k = k * k * (3.0 - 2.0 * k);
        (a.1 + (b.1 - a.1) * k, a.2 + (b.2 - a.2) * k)
    };
    // pressed, let go, and what Dive is told
    let mut todo: Vec<(f64, &str)> = vec![(1100.0, "down"), (2850.0, "up"), (3150.0, "says"), (4500.0, "quiet"), (4650.0, "down"), (6650.0, "up"), (7000.0, "card"), (8800.0, "quiet"), (9000.0, "down"), (10_500.0, "up")];
    let (began, mut n, mut glide, mut from, mut taken) = (s.now, 0, None::<(f64, (f32, f32), (f32, f32))>, (0.0f32, 0.0f32), 0.0);
    let (mut was, mut speed) = ((0.0f32, 0.0f32), (0.0f32, 0.0f32));
    while s.now - began < 13_200.0 {
        let t = s.now - began;
        let m = at(t);
        while todo.first().is_some_and(|d| d.0 <= t) {
            match todo.remove(0).1 {
                "down" => {
                    s.app.now = s.now;
                    s.app.mouse_down(m.0, m.1, 1, Held::default());
                }
                "up" => {
                    s.app.now = s.now;
                    s.app.mouse_up(m.0, m.1);
                    s.app.let_go();
                    let to = if m.1 < 60.0 { (w / 2.0, TOP) } else { (s.app.spot.0.clamp(42.0, w - 42.0), s.app.spot.1.clamp(TOP, h - 68.0)) };
                    glide = Some((s.now, s.app.spot, to));
                }
                "says" => s.send(json!({"type": "state", "phase": "say", "text": "Lunch with Dana is on Friday at noon.", "hint": "", "running": false})),
                "card" => s.send(json!({"type": "state", "phase": "say", "text": "x", "hint": "", "running": false, "card": {"title": "Two steps", "text": "Both take a minute.", "view": {"kind": "steps", "items": ["Take the old bulb out", "Turn the new one in"]}}})),
                _ => s.send(json!({"type": "state", "phase": "idle", "text": "", "hint": "", "running": false})),
            }
        }
        let carried = s.app.carried && glide.is_none();
        let before = s.app.carried;
        s.mouse(m.0, m.1);
        if s.app.carried && !before {
            (taken, from, was, speed) = (s.now, (s.app.spot.0 - m.0, s.app.spot.1 - m.1), m, (0.0, 0.0));
        }
        if carried {
            let k = ((s.now - taken) / 130.0).min(1.0) as f32;
            s.app.spot = (m.0 + from.0 * (1.0 - k), m.1 + from.1 * (1.0 - k) - 0.3 * SIZE * k);
            for (v, d) in [(&mut speed.0, m.0 - was.0), (&mut speed.1, m.1 - was.1)] { *v += (d / 4.0 * 1000.0 - *v) * (1.0 - (-4.0f32 / 45.0).exp()) }
            (was, s.app.speed) = (m, speed);
        } else if let Some((since, a, b)) = glide {
            let k = ((s.now - since) / 260.0).min(1.0) as f32;
            let e = 1.0 - (1.0 - k).powi(3);
            s.app.spot = (a.0 + (b.0 - a.0) * e, a.1 + (b.1 - a.1) * e);
            if k >= 1.0 {
                glide = None;
                s.app.stands();
            }
        }
        s.go(4.0);
        if t >= n as f64 * 40.0 {
            let held = s.app.carried && glide.is_none();
            let app = &s.app;
            let shot = app.p.picture(2400, 1275, 3.75, |c| {
                c.fill(Rect::new(0.0, 0.0, w, h), 0.0, rgb(GREEN));
                app.draw(c);
                pointer(c, m, held);
            }).expect("a picture");
            save(to, &format!("carry-{n:03}"), &shot);
            n += 1;
        }
    }
    assert!(todo.is_empty() && s.app.view() == View::Idle);
}
/// The arrow of the mouse.
fn pointer(c: &Canvas, (x, y): (f32, f32), held: bool) {
    let k = if held { 0.92 } else { 1.0 };
    let g = c.p.path(true, |p| {
        p.start(x, y);
        for (a, b) in [(0.0, 17.2), (3.9, 13.6), (6.6, 19.8), (9.6, 18.5), (6.9, 12.5), (12.2, 12.3)] { p.line(x + a * k, y + b * k) }
        p.close();
    });
    if let Ok(g) = g {
        c.shape(&g, rgb(0x111111));
        c.stroke(&g, 1.2, true, rgb(0xffffff));
    }
}
fn main() {
    let to = std::env::args().nth(1).expect("a folder");
    let to = Path::new(&to);
    let p = Paint::new(false).expect("Direct2D");
    icon(&p, to);
    if std::env::args().nth(2).is_some_and(|a| a == "icon") {
        return;
    }
    banner(&p, to);
    moods(&p, to);
    panels(to);
    carried(to);
}
