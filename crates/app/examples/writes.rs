//! The clip of the README in which Dive types an answer, as single frames: writes <folder>. docs/media/make.py puts them together.
//! The bakery is made up and no model is asked: the same bar and the same writing as in the app, with a clock of its own.
use dive_glass::glass::World;
use dive_glass::notes::{Board, Do, Note};
use dive_glass::surface::{Color, Plate, REGULAR, SEMIBOLD, tools};
use dive_types::{Area, Picture, Value, json};
use dive_ui::pip::TOP;
use dive_ui::stage::Stage;
use std::path::Path;
use std::sync::Arc;

const W: usize = 1200;
const H: usize = 636;
const SCALE: f32 = 1.875;

/// A page with the orders for Saturday.
fn page() -> Picture {
    let mut p = Picture::new(W, H);
    for c in p.rgb.as_chunks_mut::<3>().0 { *c = [0x2c, 0x6e, 0x49] }
    let (plate, t) = (Plate::new(&p).expect("a page"), tools().expect("Direct2D"));
    let (ink, soft, line) = (Color(0x1b, 0x24, 0x1f, 255), Color(0x52, 0x60, 0x58, 255), Color(0xdf, 0xe6, 0xe1, 255));
    plate.draw(0.0, 0.0, |p| {
        p.rounded((80.0, 98.0, 1120.0, 700.0), 16.0, Some(Color(0xe3, 0xeb, 0xe5, 255)), None)?;
        p.rect((80.0, 151.0, 1120.0, 700.0), Color(255, 255, 255, 255))?;
        let (title, head, text) = (t.face(17.0, SEMIBOLD, false)?, t.face(34.0, SEMIBOLD, false)?, t.face(20.0, REGULAR, false)?);
        p.write(&title, "Orders - Harbor Bakery", 101.0, 131.0, Color(0x3c, 0x4c, 0x43, 255))?;
        p.write(&head, "Saturday", 120.0, 205.0, ink)?;
        let rows = [("Customer", "Order", "Baked"), ("Mira Holt", "12 rye loaves", "No"), ("Café Lund", "30 almond rolls", "No"), ("Jonas Berg", "8 seed loaves", "Yes"), ("Ada Winter", "2 lemon cakes", "No"), ("Pier 9", "24 plain rolls", "Yes")];
        for (i, (a, b, c)) in rows.iter().enumerate() {
            let y = 262.0 + i as f64 * 58.0;
            for (words, x) in [(a, 120.0), (b, 262.0), (c, 440.0)] { p.write(&text, words, x, y + 9.0, if i == 0 { soft } else { ink })? }
            p.rect((120.0, y + 40.0, 500.0, y + 41.0), line)?;
        }
        Ok(())
    }).expect("a page");
    plate.picture()
}
fn part(p: &Picture, a: Area) -> Picture {
    let mut out = Picture::new((a.2 - a.0) as usize, (a.3 - a.1) as usize);
    for y in 0..out.h {
        let from = ((a.1 as usize + y).min(p.h - 1) * p.w + a.0 as usize) * 3;
        let n = out.w * 3;
        out.rgb[y * n..(y + 1) * n].copy_from_slice(&p.rgb[from..from + n]);
    }
    out
}

/// What is said when, and what the answer looks like after it.
fn talk() -> Vec<(f64, &'static str, Option<Note>)> {
    let list = Note { id: 1, text: "Still to bake:\n- 12 rye loaves\n- 30 almond rolls\n- 2 lemon cakes".into(), ..Default::default() };
    let mut big = list.clone();
    big.style.size = Some(30.0);
    let mut green = big.clone();
    green.style.color = Some("green".into());
    green.style.font = Some("handwriting".into());
    let mut done = green.clone();
    done.ticks = vec![1];
    vec![(500.0, "what’s left to bake for Saturday", Some(list)), (4600.0, "make it bigger", Some(big)), (7300.0, "green, and in handwriting", Some(green)), (10_300.0, "the rye is done", Some(done)), (13_000.0, "get rid of it", None)]
}

fn main() {
    let to = std::env::args().nth(1).expect("a folder");
    let back = Arc::new(page());
    let under = back.clone();
    let inner = (W as f32 / SCALE, H as f32 / SCALE);
    let mut s = Stage::new(false, inner, 1.79e12);
    s.app.spot = (inner.0 / 2.0, TOP);
    let state = |phase: &str, text: &str, more: Value| {
        let mut m = json!({"type": "state", "phase": phase, "text": text, "hint": "", "running": false});
        for (k, v) in more.as_object().expect("an object") { m[k.as_str()] = v.clone() }
        m
    };
    s.send(json!({"type": "settings", "settings": {"mode": "wake", "talk_key": "right ctrl", "microphone": null, "idle_mark": true, "model": "auto", "look": {"coat": "apricot"}}}));
    s.send(json!({"type": "listening", "on": true, "problem": null}));
    s.send(state("idle", "", json!({})));
    s.go(1000.0);
    let world = World { screens: Box::new(|| vec![(0, 0, W as i32, H as i32)]), scale: Box::new(|_| SCALE as f64), mouse: Box::new(|| (1190, 630, false)), pip: Box::new(|| Some((350, 0, 850, 196))), ..World::new(move |a| part(&under, a), |_, _| Ok(vec![])) };
    let (notes, mut board) = Board::unseen(world);
    let (began, mut clock, mut n) = (s.now, 100.0, 0);
    // what comes when: the words as they are heard, a moment to think, the answer
    let mut todo: Vec<(f64, Value, Option<Do>)> = vec![];
    for (at, said, note) in talk() {
        let words: Vec<&str> = said.split(' ').collect();
        let mut t = at;
        for i in 1..=words.len() {
            todo.push((t, state("listening", &words[..i].join(" "), json!({})), None));
            t += 90.0 + 45.0 * words[i - 1].len() as f64;
        }
        t += 350.0;
        if at < 1000.0 {
            todo.push((t, state("working", said, json!({"running": true})), None));
            t += 800.0;
        }
        todo.push((t, state("say", "", json!({"written": true, "with": 40.0})), Some(note.map_or(Do::Off(1), Do::Write))));
    }
    while s.now - began < 15_600.0 {
        let t = s.now - began;
        while todo.first().is_some_and(|d| d.0 <= t) {
            let (_, m, note) = todo.remove(0);
            s.send(m);
            if let Some(n) = note { notes.tell(n) }
        }
        s.go(8.0);
        clock += 0.008;
        if board.at_rest() { board.idles(clock) }
        board.step(clock).expect("a step");
        if t >= n as f64 * 40.0 {
            let plate = Plate::new(&back).expect("a picture");
            plate.draw(0.0, 0.0, |p| board.paint(p, clock)).expect("a picture");
            let mut out = plate.picture();
            let pip = s.app.p.picture(W as u32, H as u32, SCALE, |c| s.app.draw(c)).expect("a picture");
            for (o, p) in out.rgb.as_chunks_mut::<3>().0.iter_mut().zip(pip.bgra.as_chunks::<4>().0) {
                for i in 0..3 { o[i] = (p[2 - i] as u32 + o[i] as u32 * (255 - p[3] as u32) / 255).min(255) as u8 }
            }
            image::RgbImage::from_raw(W as u32, H as u32, out.rgb).expect("a picture").save(Path::new(&to).join(format!("writes-{n:03}.png"))).expect("a file");
            n += 1;
        }
    }
}
