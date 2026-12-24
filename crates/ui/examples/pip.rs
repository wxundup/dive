//! Pip on sheets, to look at: pip <folder>. All moods, everything it can look like, the sizes it has on screens, and its movements as strips.
use dive_ui::fur::{draw_paws, draw_pip};
use dive_ui::paint::{Canvas, Rect, rgb};
use dive_ui::pip::{Act, COATS, EARS, Look, Mood, Pip, Pose, REST, WEARS, Want};
use std::path::Path;

const GROUNDS: [u32; 4] = [0xf4f1ec, 0x1f2933, 0x3f7d5a, 0xd8dee6];
fn one(c: &Canvas, x: f32, y: f32, size: f32, p: &Pose, look: &Look) {
    c.moved(x, y, |c| {
        draw_pip(c, size, p, look, 83.0);
        if p.paws > 0.02 {
            c.fill(Rect::new(-size * 0.4, size * 0.83, size * 1.8, size * 0.42), size * 0.2, rgb(0x1b1816));
            draw_paws(c, size, p, look, 83.0);
        }
    });
}
/// Where the bar goes when the character stands near the edges of a screen.
fn places(to: &Path) {
    use dive_types::{Value, json};
    use dive_ui::stage::Stage;
    let (w, h) = (1280.0f32, 800.0f32);
    let spots = [(42.0, 9.0), (640.0, 9.0), (1238.0, 9.0), (42.0, 380.0), (900.0, 300.0), (1238.0, 420.0), (42.0, 732.0), (640.0, 732.0), (1238.0, 732.0)];
    let state = |phase: &str, text: &str, more: Value| {
        let mut m = json!({"type": "state", "phase": phase, "text": text, "hint": "", "running": false});
        for (k, v) in more.as_object().into_iter().flatten() { m[k] = v.clone() }
        m
    };
    for (name, first, then) in [
        ("listening", state("listening", "Write a shopping list and open the calendar", json!({})), Value::Null),
        ("ask", state("asking", "Permanently deletes 14 files", json!({"running": true})), Value::Null),
        ("card", state("say", "", json!({"card": {"title": "Two steps", "text": "", "view": {"kind": "steps", "items": ["Take the old one off", "Put the new one on"]}, "report": "a.html"}})), Value::Null),
        ("panel", state("idle", "", json!({})), json!({"type": "open"})),
    ] {
        let p = dive_ui::paint::Paint::new(true).expect("Direct2D");
        let stages: Vec<Stage> = spots.iter().map(|spot| {
            let mut s = Stage::new(true, (w, h), 1.7e12);
            s.app.spot = *spot;
            s.send(json!({"type": "settings", "settings": {"idle_mark": true}, "claude": true}));
            s.send(json!({"type": "listening", "on": true, "problem": null}));
            s.send(first.clone());
            if !then.is_null() { s.send(then.clone()) }
            s.go(1500.0);
            s
        }).collect();
        let shots: Vec<_> = stages.iter().map(|s| s.picture(0.0, 0.5)).collect();
        let (a, b) = ((w / 2.0) as u32, (h / 2.0) as u32);
        let mut sheet = image::RgbaImage::from_pixel(a * 3 + 40, b * 3 + 40, image::Rgba([90, 100, 112, 255]));
        for (i, s) in shots.iter().enumerate() {
            let (x0, y0) = (10 + (i as u32 % 3) * (a + 10), 10 + (i as u32 / 3) * (b + 10));
            for (n, c) in s.bgra.as_chunks::<4>().0.iter().enumerate() {
                let (x, y) = (n as u32 % s.w, n as u32 / s.w);
                let over = |v: u8, back: f32| (v as f32 + back * (1.0 - c[3] as f32 / 255.0)).min(255.0) as u8;
                if x < a && y < b { sheet.put_pixel(x0 + x, y0 + y, image::Rgba([over(c[2], 214.0), over(c[1], 220.0), over(c[0], 226.0), 255])) }
            }
        }
        sheet.save(to.join(format!("places-{name}.png"))).expect("a file");
        drop(p);
    }
}
/// What one picture of it costs the processor, with the graphics card as in the real window.
fn cost() {
    let p = dive_ui::paint::Paint::new(false).expect("Direct2D");
    let look = Look::default();
    let mut all = [("standing", Mood::Idle.pose(), vec![]), ("on the bar", Pose { body: 0.0, paws: 1.0, ..Mood::Work.pose() }, vec![]), ("carried", Pose { hang: 1.0, ..REST }, vec![]), ("nothing", REST, vec![])];
    for n in 0..300 {
        for (i, (_, pose, out)) in all.iter_mut().enumerate() {
            pose.turn_x = (n as f32 * 0.1).sin();
            let t = std::time::Instant::now();
            p.picture(200, 200, 2.0, |c| if i < 3 { draw_pip(c, 56.0, pose, &look, 83.0) }).expect("a picture");
            out.push(t.elapsed().as_secs_f64() * 1000.0);
        }
    }
    for (name, _, mut v) in all {
        v.sort_by(f64::total_cmp);
        println!("{name}: {:.3} ms", v[v.len() / 2]);
    }
}
fn main() {
    let to = std::env::args().nth(1).expect("a folder");
    if to == "cost" { return cost() }
    places(Path::new(&to));
    if std::env::args().nth(2).as_deref() == Some("places") { return }
    let p = dive_ui::paint::Paint::new(true).expect("Direct2D");
    let look = Look::default();
    let save = |name: &str, w: u32, h: u32, k: f32, draw: &dyn Fn(&Canvas)| std::fs::write(Path::new(&to).join(format!("{name}.png")), p.picture(w, h, k, draw).expect("a picture").png()).expect("a file");
    save("moods", 1500, 1060, 1.0, &|c| for (i, m) in Mood::ALL.into_iter().enumerate() {
        let (x, y) = ((i % 6) as f32 * 250.0, (i / 6) as f32 * 530.0);
        c.fill(Rect::new(x, y, 250.0, 530.0), 0.0, rgb(GROUNDS[i % 4]));
        one(c, x + 45.0, y + 40.0, 160.0, &m.pose(), &look);
        one(c, x + 45.0, y + 305.0, 160.0, &Pose { body: 0.0, paws: 1.0, ..m.pose() }, &look);
    });
    save("looks", 1400, 1160, 1.0, &|c| {
        c.fill(Rect::new(0.0, 0.0, 1400.0, 1160.0), 0.0, rgb(0xe9ebee));
        for (i, coat) in COATS.iter().enumerate() {
            for (n, ears) in EARS.iter().enumerate() {
                let look = Look { coat: coat.0.into(), ears: (*ears).into(), wear: WEARS[(i + n) % 4].into() };
                let m = [Mood::Hear, Mood::Idle, Mood::Overhear, Mood::Ask][n];
                one(c, i as f32 * 200.0 + 40.0, n as f32 * 290.0 + 60.0, 130.0, &m.pose(), &look);
            }
        }
    });
    for (name, k) in [("real-1x", 1.0f32), ("real-2x", 2.0)] {
        save(name, (900.0 * k) as u32, (190.0 * k) as u32, k, &|c| for (i, g) in GROUNDS.into_iter().enumerate() {
            c.fill(Rect::new(i as f32 * 225.0, 0.0, 225.0, 190.0), 0.0, rgb(g));
            for n in 0..2 {
                let m = [Mood::Idle, Mood::Hear, Mood::Work, Mood::Done, Mood::Think, Mood::Sorry, Mood::Ask, Mood::Sleep][i * 2 + n];
                one(c, i as f32 * 225.0 + 25.0 + n as f32 * 110.0, 14.0, 56.0, &m.pose(), &look);
                one(c, i as f32 * 225.0 + 25.0 + n as f32 * 110.0, 110.0, 56.0, &Pose { body: 0.0, paws: 1.0, ..m.pose() }, &look);
            }
        });
    }
    // movements: what it looks like every so many milliseconds
    let film = |name: &str, held: bool, mood: Mood, every: f64, begin: &dyn Fn(&mut Pip, &mut f64), speed: &dyn Fn(f64) -> (f32, f32)| {
        let (mut pip, mut t, mut all) = (Pip::new(0.0), 0.0, vec![]);
        pip.seed(5);
        let want = |speed| Want { mood, look: &look, held, level: 0.0, calm: false, speed, mouse: None };
        while t < 1500.0 { pip.step(t, &want((0.0, 0.0))); t += 8.0 }
        begin(&mut pip, &mut t);
        let at = t;
        while all.len() < 20 {
            pip.step(t, &want(speed(t - at)));
            if t - at >= all.len() as f64 * every { all.push(pip.pose) }
            t += 4.0;
        }
        save(name, 1500, 420, 1.0, &|c| for (i, p) in all.iter().enumerate() {
            let (x, y) = ((i % 10) as f32 * 150.0, (i / 10) as f32 * 210.0);
            c.fill(Rect::new(x, y, 149.0, 209.0), 0.0, rgb(if i % 2 == 0 { 0xe6e9ed } else { 0xdde1e6 }));
            one(c, x + 30.0, y + 48.0, 90.0, p, &look);
        });
    };
    let none = |_: f64| (0.0, 0.0);
    // so long with nothing happening, or in a hand that moves this fast
    let pass = |p: &mut Pip, t: &mut f64, ms: f64, speed: (f32, f32)| {
        let end = *t + ms;
        while *t < end { p.step(*t, &Want { mood: Mood::Idle, look: &look, held: false, level: 0.0, calm: false, speed, mouse: None }); *t += 8.0 }
    };
    let away = |p: &mut Pip, t: &mut f64| { p.leave(*t, true); pass(p, t, 1500.0, (0.0, 0.0)); p.come(*t, false) };
    film("film-leave", false, Mood::Idle, 55.0, &|p, t| p.leave(*t, true), &none);
    film("film-come", false, Mood::Idle, 50.0, &away, &none);
    film("film-come-bar", true, Mood::Hear, 22.0, &away, &none);
    film("film-carry", false, Mood::Idle, 80.0, &|p, t| p.carry(*t), &|t| if t < 300.0 { (0.0, -200.0) } else if t < 800.0 { (900.0, 0.0) } else if t < 1100.0 { (0.0, 0.0) } else { (-600.0, 500.0) });
    film("film-land", false, Mood::Idle, 45.0, &|p, t| { p.carry(*t); pass(p, t, 1200.0, (300.0, 0.0)); p.drop(*t, 0.12) }, &none);
    film("film-shaken", false, Mood::Idle, 90.0, &|p, t| { p.carry(*t); pass(p, t, 400.0, (0.0, 0.0)) }, &|t| (if (t / 130.0) as i32 % 2 == 0 { 1500.0 } else { -1500.0 }, 0.0));
    use Act::*;
    let all = [Sniff, Flick(1.0), Glance(1.0, 0.2), Scan, Peer(1.0), Nod, Shake, Wink(1.0), Wash, Scratch(1.0), Wave(1.0), Peekaboo, Cup(1.0), Chin(1.0), Brow, Facepalm, Show(1.0), Cheer, Yawn, Stretch, Sneeze, Scissor, Groove, Hop, Binky(1.0), Thump, Droop, Loaf, Duck, Nibble, Butterfly(1.0), Read, Type, Press, Drum, Follow, Paint];
    // every act as one row of ten pictures: standing, and holding on to the bar
    for held in [false, true] {
        for (page, acts) in all.chunks(10).enumerate() {
            let rows: Vec<Vec<Pose>> = acts.iter().map(|act| {
                let (mut pip, mut t, mut out) = (Pip::new(0.0), 0.0, vec![]);
                pip.seed(5);
                let want = Want { mood: if held { Mood::Work } else { Mood::Idle }, look: &look, held, level: 0.0, calm: false, speed: (0.0, 0.0), mouse: None };
                while t < 1500.0 { pip.step(t, &want); t += 8.0 }
                pip.act(*act, t);
                let at = t;
                while out.len() < 10 {
                    pip.step(t, &want);
                    if t - at >= out.len() as f64 * act.takes() as f64 / 9.5 { out.push(pip.pose) }
                    t += 4.0;
                }
                out
            }).collect();
            save(&format!("acts-{}{page}", if held { "bar-" } else { "" }), 1300, acts.len() as u32 * 150, 1.0, &|c| for (n, row) in rows.iter().enumerate() {
                for (i, p) in row.iter().enumerate() {
                    let (x, y) = (i as f32 * 130.0, n as f32 * 150.0);
                    c.fill(Rect::new(x, y, 129.0, 149.0), 0.0, rgb(if i % 2 == 0 { 0xe6e9ed } else { 0xdde1e6 }));
                    c.cut(Rect::new(x, y, 129.0, 149.0), |c| one(c, x + 23.0, y + 34.0, 82.0, p, &look));
                }
            });
        }
    }
}
