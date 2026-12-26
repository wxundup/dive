//! tests/marks.py: marks on a made-up inbox, without any window. Do they land on the words, follow while it scrolls, and leave when it changes?
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering::Relaxed};
use std::time::Duration;

use dive_glass::glass::{Glass, Live, Mark, Show, World, bounds, draw, ease, without};
use dive_glass::sketch::Area;
use dive_glass::surface::{Color, Plate, REGULAR, SEMIBOLD, clock, tools};
use dive_types::Picture;
use parking_lot::Mutex;

const W: usize = 1280;
const H: usize = 900;
const ROW: usize = 39;
const TITLES: [&str; 13] = ["Invest in gold today: prices rise", "Weekly digest from the library", "Golden week travel offers", "Your bicycle is ready", "Team lunch on Friday", "Re: gold-themed invitations", "Old newsletter", "Marigold seeds shipped", "gold and silver, gold and bronze", "Notes from the meeting", "The river is high", "Tickets for the museum", "Is this gold?"];

/// A long page and where each word begins on it.
struct Page {
    all: Picture,
    gold: Vec<Area>,
    friday: Vec<Area>,
}
fn page() -> Page {
    let (tools, rows) = (tools().unwrap(), 90);
    let mut blank = Picture::new(W, rows * ROW);
    blank.rgb.fill(255);
    let plate = Plate::new(&blank).unwrap();
    let (mut gold, mut friday) = (vec![], vec![]);
    let big = tools.face(14.0, SEMIBOLD, true).unwrap();
    let small = tools.face(12.0, REGULAR, true).unwrap();
    plate.draw(0.0, 0.0, |p| {
        for i in 0..rows {
            let (t, title) = ((i * ROW) as f64, TITLES[i * 7 % 13]);
            let wide = tools.wide(&big, title);
            p.say(&big, title, 16.0 + wide / 2.0, t + 24.0, Color(32, 33, 36, 255))?;
            let more = format!("sent {} minutes ago by number {}", i * 17 % 60, i * 31 % 97);
            p.say(&small, &more, 30.0 + wide + tools.wide(&small, &more) / 2.0, t + 24.0, Color(110, 115, 120, 255))?;
            p.rect((0.0, t + 38.0, W as f64, t + 39.0), Color(236, 236, 236, 255))?;
            for (word, to) in [("gold", &mut gold), ("friday", &mut friday)] {
                let low = title.to_lowercase();
                for (at, _) in low.match_indices(word) {
                    if at == 0 || !low.as_bytes()[at - 1].is_ascii_alphanumeric() {
                        let l = 16.0 + tools.wide(&big, &title[..at]);
                        to.push((l, t + 12.0, l + tools.wide(&big, &title[at..at + word.len()]), t + 27.0));
                    }
                }
            }
        }
        Ok(())
    }).unwrap();
    let mut all = plate.picture();
    for y in 0..all.h {
        // the last column tells the reader below how far the page is scrolled
        let i = (y * W + W - 1) * 3;
        all.rgb[i..i + 3].copy_from_slice(&[(y >> 8) as u8, y as u8, 7]);
    }
    Page { all, gold, friday }
}

struct Sim {
    page: Page,
    /// from, to, begun, seconds
    way: Mutex<(f64, f64, f64, f64)>,
    front: AtomicI64,
    gone: AtomicBool,
    marks: Mutex<Vec<Live>>,
}
impl Sim {
    fn y(&self) -> f64 {
        let (a, b, t, s) = *self.way.lock();
        (a + (b - a) * ((clock() - t) / s).clamp(0.0, 1.0)).round()
    }
    fn scroll(&self, to: f64, s: f64) {
        let y = self.y();
        *self.way.lock() = (y, to, clock(), s);
    }
    /// The page with the ink on it, as a recording would show it.
    fn grab(&self, a: (i32, i32, i32, i32)) -> Picture {
        let y = self.y() as usize;
        let mut part = self.page.all.crop(a.0 as usize, a.1 as usize + y, a.2 as usize, a.3 as usize + y);
        if self.gone.load(Relaxed) { part.rgb.fill(240) }
        let plate = Plate::new(&part).unwrap();
        plate.draw(a.0 as f64, a.1 as f64, |p| {
            for m in self.marks.lock().iter().filter(|m| m.seen > 0.0) {
                p.within(m.dx, m.dy, 1.0, m.seen, |p| draw(p, &m.look, ease((clock() - m.born) / m.takes), 1.0))?;
            }
            Ok(())
        }).unwrap();
        plate.picture()
    }
}
fn wait(ms: u64) { std::thread::sleep(Duration::from_millis(ms)) }
fn mid(b: &Area) -> (f64, f64) { ((b.0 + b.2) / 2.0, (b.1 + b.3) / 2.0) }
fn far(a: &Area, b: &Area) -> f64 { (mid(a).0 - mid(b).0).abs().max((mid(a).1 - mid(b).1).abs()) }

#[test]
fn marks_follow_what_they_are_drawn_on() {
    let sim = Arc::new(Sim { page: page(), way: Mutex::new((0.0, 0.0, 0.0, 1.0)), front: AtomicI64::new(1), gone: AtomicBool::new(false), marks: Default::default() });
    let (a, b) = (sim.clone(), sim.clone());
    let find = move |picture: &Picture, words: &str| -> dive_types::Result<Vec<Area>> {
        wait(50); // as long as Windows needs to read
        assert_eq!(words, "gold");
        let c = picture.at(picture.w - 1, 0);
        if c[2] != 7 { return Ok(vec![]) }
        let y = c[0] as f64 * 256.0 + c[1] as f64;
        Ok(b.page.gold.iter().map(|g| (g.0, g.1 - y, g.2, g.3 - y)).filter(|g| g.1 > 0.0 && g.3 < picture.h as f64).collect())
    };
    let (front, touch) = (sim.clone(), AtomicI64::new(0));
    let world = World { screens: Box::new(|| vec![(0, 0, W as i32, H as i32)]), scale: Box::new(|_| 1.0), owner: Box::new(move |_, _| front.front.load(Relaxed) as isize), frame: Box::new(|_| Some((0, 0, W as i32, H as i32))), touched: Box::new(move || touch.fetch_add(1, Relaxed) as u32), ..World::new(move |r| a.grab(r), find) };
    let glass = Arc::new(Glass::unseen(Arc::new(world), true));
    let (tick, shown) = (Arc::downgrade(&glass), sim.clone());
    std::thread::spawn(move || {
        let mut was = clock();
        while let Some(g) = tick.upgrade() {
            // on a slow machine a nap takes longer, and marks fade no slower for that
            let now = clock();
            g.advance(now - was);
            was = now;
            *shown.marks.lock() = g.marks();
            drop(g);
            wait(8)
        }
    });

    let places = || glass.marks().iter().filter(|m| m.on && !m.gone).map(|m| { let b = bounds(&m.look); (b.0 + m.dx, b.1 + m.dy, b.2 + m.dx, b.3 + m.dy) }).collect::<Vec<Area>>();
    let truth = |of: &[Area]| { let y = sim.y(); of.iter().map(|g| (g.0, g.1 - y, g.2, g.3 - y)).filter(|b| b.1 > 12.0 && b.3 < H as f64 - 12.0).collect::<Vec<Area>>() };
    // how many words have a mark, how many words there are, and how many marks are on nothing
    let fit = |name: &str| {
        let (t, p) = (truth(&sim.page.gold), places());
        let hit = t.iter().filter(|a| p.iter().any(|b| far(a, b) < 9.0)).count();
        let stray = p.iter().filter(|b| b.1 > 12.0 && b.3 < H as f64 - 12.0 && !t.iter().any(|a| far(a, b) < 9.0)).count();
        println!("{name}: {hit} of {}, {stray} stray", t.len());
        assert!(hit == t.len() && stray == 0 && hit > 3, "{name}: {hit} of {}, {stray} stray", t.len());
    };
    let behind = |to: f64, ms: u64| {
        let (m, y) = (glass.marks().into_iter().find(|m| m.on).unwrap(), sim.y());
        sim.scroll(to, ms as f64 / 1000.0);
        let mut off = vec![];
        for _ in 0..ms / 25 {
            wait(25);
            if let Some(n) = glass.marks().iter().find(|n| n.id == m.id) { off.push(((n.dy - m.dy) - (y - sim.y())).abs()) }
        }
        off.sort_by(f64::total_cmp);
        off
    };

    let circle = |b: &Area| Mark { shape: "circle".into(), area: Some(*b), ..Default::default() };
    glass.show(Show { marks: truth(&sim.page.gold).iter().map(circle).collect(), hwnd: Some(1), words: Some("gold".into()) });
    wait(1400);
    fit("every gold on the page is circled");
    let off = behind(300.0, 700);
    println!("half the time at most {:.0} px behind, worst {:.0}", off[off.len() / 2], off[off.len() - 1]);
    assert!(off[off.len() / 2] < 28.0);
    wait(900);
    fit("after scrolling they are on the words again, new ones too");
    sim.scroll(900.0, 0.001);
    wait(1200);
    fit("after a jump");
    sim.scroll(0.0, 0.001);
    wait(1200);
    fit("back at the top");
    sim.front.store(2, Relaxed);
    wait(500);
    assert!(places().is_empty(), "hidden while another window is in front");
    sim.front.store(1, Relaxed);
    wait(500);
    fit("back when it is gone");
    sim.gone.store(true, Relaxed);
    wait(900);
    assert!(places().is_empty(), "gone when the page shows something else");
    sim.gone.store(false, Relaxed);
    wait(1500);
    fit("back with the page");
    glass.wipe();
    wait(400);
    assert!(glass.marks().is_empty() && glass.following() == 0, "cleared");

    let b = truth(&sim.page.friday)[0];
    glass.show(Show { marks: vec![Mark { shape: "box".into(), area: Some(b), label: Some("Lunch is here".into()), ..Default::default() }, Mark { shape: "arrow".into(), points: vec![(b.2 + 180.0, b.1 + 60.0), (b.2 + 12.0, b.3 - 4.0)], ..Default::default() }], hwnd: Some(1), words: None });
    wait(900);
    behind(100.0, 500);
    wait(500);
    let off = truth(&sim.page.friday).iter().map(|q| (places()[0].1 - q.1).abs()).fold(1e9, f64::min);
    assert!(off < 4.0, "a mark without words follows as well: {off} px off");
    assert!(glass.beside(1000.0, 850.0, (0, 0, W as i32, H as i32)) && !glass.beside(b.0 + 60.0, b.1 - 80.0, (0, 0, W as i32, H as i32)));
}

#[test]
fn words_can_be_read_through_the_ink() {
    let page = page();
    let clean = page.all.crop(0, 0, W, 400);
    let glass = Glass::unseen(Arc::new(World::new(|_| Picture::new(1, 1), |_, _| Ok(vec![]))), false);
    let marks: Vec<Live> = page.gold.iter().filter(|g| g.3 < 380.0).map(|g| {
        let mut m = glass.mark(Mark { shape: "circle".into(), area: Some((g.0, g.1 - 3.0, g.2, g.3 - 3.0)), color: Some("red".into()), ..Default::default() }, 0.0);
        (m.seen, m.dy) = (1.0, 3.0);
        m
    }).collect();
    let plate = Plate::new(&clean).unwrap();
    plate.draw(0.0, 0.0, |p| marks.iter().try_for_each(|m| p.within(m.dx, m.dy, 1.0, 1.0, |p| draw(p, &m.look, 1.0, 1.0)))).unwrap();
    let red = |p: &Picture| p.rgb.chunks(3).filter(|c| c[0] > c[1].saturating_add(60)).count();
    let inked = plate.picture();
    let read = without(&inked, (0, 0, W as i32, 400), &marks).unwrap();
    assert!(!marks.is_empty() && red(&inked) > 500 && red(&read) == 0, "{} {}", red(&inked), red(&read));
}

#[test]
fn marks_appear_and_fade() {
    let glass = Glass::unseen(Arc::new(World::new(|_| Picture::new(1, 1), |_, _| Ok(vec![]))), false);
    glass.show(Show { marks: vec![Mark { shape: "check".into(), area: Some((0.0, 0.0, 9.0, 9.0)), ..Default::default() }], ..Default::default() });
    glass.advance(0.035);
    assert!((glass.marks()[0].seen - 0.5).abs() < 1e-9);
    glass.wipe();
    glass.advance(0.03);
    assert_eq!(glass.marks().len(), 1); // it fades
    glass.advance(0.2);
    assert!(glass.marks().is_empty());
    for _ in 0..3 {
        glass.show(Show { marks: vec![Mark { shape: "check".into(), area: Some((0.0, 0.0, 9.0, 9.0)), ..Default::default() }; 90], ..Default::default() });
    }
    assert_eq!(glass.marks().len(), 200); // never more
}
