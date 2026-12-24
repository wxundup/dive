//! Words typed on a made-up screen, without any window. With FILM=folder it also saves what it looks like.
use std::path::Path;
use std::sync::Arc;

use dive_glass::glass::World;
use dive_glass::notes::{Board, Do, Note, Notes, Place, Style, contrast};
use dive_glass::surface::{Color, Plate, SEMIBOLD, REGULAR, tools};
use dive_types::{Area, Picture};
use parking_lot::Mutex;

const W: usize = 1280;
const H: usize = 720;
const PIP: Area = (560, 12, 720, 70);

/// A screen with a window full of text on the left and a calm page or a picture on the right.
fn screen(kind: &str) -> Picture {
    let mut p = Picture::new(W, H);
    for y in 0..H {
        for x in 0..W {
            let (u, v) = (x as f64 / W as f64, y as f64 / H as f64);
            let c = match kind {
                "white" => [255, 255, 255],
                "dark" => [28, 30, 34],
                _ => { let s = ((u * 9.0).sin() * 0.5 + (v * 7.0 + u * 4.0).cos() * 0.5) * 0.5 + 0.5; [(40.0 + 60.0 * s) as u8, (90.0 + 90.0 * v) as u8, (120.0 + 80.0 * u) as u8] }
            };
            // a photo is never the same from one point to the next
            let noise = if kind == "photo" { ((x * 7919 + y * 104729) % 61) as u8 } else { 0 };
            p.rgb[(y * W + x) * 3..(y * W + x) * 3 + 3].copy_from_slice(&c.map(|v: u8| v.saturating_add(noise)));
        }
    }
    let plate = Plate::new(&p).unwrap();
    let t = tools().unwrap();
    plate.draw(0.0, 0.0, |p| {
        let (big, small) = (t.face(17.0, SEMIBOLD, true)?, t.face(13.0, REGULAR, true)?);
        p.rounded((40.0, 110.0, 640.0, 660.0), 10.0, Some(if kind == "dark" { Color(40, 42, 48, 255) } else { Color(250, 250, 250, 255) }), Some((Color(120, 120, 120, 90), 1.0)))?;
        let ink = if kind == "dark" { Color(225, 225, 230, 255) } else { Color(35, 36, 40, 255) };
        p.write(&big, "Release checklist for the spring sale", 64.0, 150.0, ink)?;
        for i in 0..19 {
            p.write(&small, ["The banner still shows last year's date and the old price.", "Ask Mira for the two photos of the green lamp, then crop them.", "Stock for the desk lamp is at 41, the shop page says 55."][i % 3], 64.0, 190.0 + i as f64 * 24.0, ink)?;
        }
        Ok(())
    }).unwrap();
    plate.picture()
}

struct Stage {
    notes: Notes,
    board: Board,
    back: Arc<Mutex<Picture>>,
    pip: Arc<Mutex<Option<Area>>>,
    now: f64,
    shots: Vec<Picture>,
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
impl Stage {
    fn new(kind: &str) -> Self {
        let back = Arc::new(Mutex::new(screen(kind)));
        let (grab, pip) = (back.clone(), Arc::new(Mutex::new(Some(PIP))));
        let at = pip.clone();
        let world = World { screens: Box::new(|| vec![(0, 0, W as i32, H as i32)]), scale: Box::new(|_| 1.0), mouse: Box::new(|| (900, 650, false)), pip: Box::new(move || *at.lock()), ..World::new(move |a| part(&grab.lock(), a), |_, _| Ok(vec![])) };
        let (notes, board) = Board::unseen(world);
        Self { notes, board, back, pip, now: 100.0, shots: vec![] }
    }
    fn write(&self, note: Note) { self.notes.tell(Do::Write(note)) }
    fn run(&mut self, seconds: f64) {
        let end = self.now + seconds;
        while self.now < end - 1e-9 {
            self.now += 1.0 / 60.0;
            if self.board.at_rest() { self.board.idles(self.now) }
            self.board.step(self.now).unwrap();
        }
    }
    fn shot(&self) -> Picture {
        let plate = Plate::new(&self.back.lock()).unwrap();
        plate.draw(0.0, 0.0, |p| {
            p.rounded((PIP.0 as f64, PIP.1 as f64, PIP.2 as f64, PIP.3 as f64), 24.0, Some(Color(27, 24, 22, 255)), None)?;
            self.board.paint(p, self.now)
        }).unwrap();
        plate.picture()
    }
    fn keep(&mut self) { let s = self.shot(); self.shots.push(s) }
    /// A picture every so many seconds.
    fn film(&mut self, every: f64, n: usize) {
        for _ in 0..n { self.run(every); self.keep() }
    }
    fn area(&self) -> (f64, f64, f64, f64) { self.notes.stand()[0].area }
    /// Saves the pictures one below the other, cut to this part.
    fn save(&mut self, name: &str, a: Area, cols: usize) {
        let shots = std::mem::take(&mut self.shots);
        let Ok(folder) = std::env::var("FILM") else { return };
        let (w, h) = ((a.2 - a.0) as usize, (a.3 - a.1) as usize);
        let rows = shots.len().div_ceil(cols);
        let mut all = image::RgbImage::new((w * cols) as u32, (h * rows) as u32);
        for (i, s) in shots.iter().enumerate() {
            let cut = image::RgbImage::from_raw(w as u32, h as u32, part(s, a).rgb).unwrap();
            image::imageops::replace(&mut all, &cut, (i % cols * w) as i64, (i / cols * h) as i64);
        }
        all.save(Path::new(&folder).join(format!("{name}.png"))).unwrap();
    }
}
fn note(id: u64, text: &str) -> Note { Note { id, text: text.into(), ..Default::default() } }
fn hit(a: (f64, f64, f64, f64), b: (f64, f64, f64, f64)) -> bool { a.0 < b.2 && a.2 > b.0 && a.1 < b.3 && a.3 > b.1 }

#[test]
fn it_is_typed_restyled_and_wiped() {
    let mut s = Stage::new("photo");
    let mut n = note(1, "Yes, I can hear you");
    s.write(n.clone());
    s.film(1.0 / 60.0, 32);
    let a = s.area();
    let around = |a: (f64, f64, f64, f64), e: f64| ((a.0 - e) as i32, (a.1 - e) as i32, (a.2 + e) as i32, (a.3 + e) as i32);
    s.save("1 typed", around(a, 34.0), 4);
    s.run(1.5);
    assert!(s.board.at_rest(), "it stands still");
    n.style.color = Some("red".into());
    s.write(n.clone());
    s.film(1.0 / 30.0, 24);
    s.save("2 red", around(a, 34.0), 4);
    s.run(1.0);
    n.style.size = Some(54.0);
    s.write(n.clone());
    s.film(1.0 / 20.0, 16);
    s.run(1.0);
    let b = s.area();
    assert!((b.2 - b.0) / (a.2 - a.0) > 2.5, "{a:?} {b:?}");
    s.save("3 bigger", around(b, 20.0), 4);
    s.notes.tell(Do::Off(1));
    s.film(1.0 / 30.0, 9);
    s.save("4 wiped", around(b, 20.0), 3);
    assert!(s.notes.stand().is_empty());
}

#[test]
fn a_list_is_ticked_and_corrected_in_place() {
    let mut s = Stage::new("dark");
    let mut n = note(1, "Before the sale:\n- Put this year's date in the banner\n- Crop the photos of the green lamp\n- Set the stock to 41");
    s.write(n.clone());
    s.film(0.2, 8);
    s.run(1.0);
    let a = s.area();
    n.ticks = vec![1];
    s.write(n.clone());
    s.film(0.1, 4);
    n.text = n.text.replace("Crop the photos of the green lamp", "Crop both photos, then ask Mira");
    n.ticks = vec![1, 2];
    s.write(n.clone());
    s.film(0.1, 8);
    s.save("5 list", ((a.0 - 30.0) as i32, (a.1 - 20.0) as i32, (a.2 + 40.0) as i32, (a.3 + 20.0) as i32), 4);
    assert_eq!(s.notes.stand().len(), 1);
}

#[test]
fn it_finds_free_room_and_colors_that_can_be_read() {
    let words = (64.0, 134.0, 428.0, 640.0);
    for kind in ["white", "dark", "photo"] {
        let mut s = Stage::new(kind);
        s.write(Note { place: Place::Near((420.0, 300.0, 500.0, 320.0)), ..note(1, "The shop page says 55, but there are 41 in stock. I would correct the page first, that is what people order from.") });
        s.write(note(2, "Which Andrew? Two contacts match"));
        s.run(3.0);
        s.keep();
        let all: Vec<_> = s.notes.stand().iter().map(|n| n.area).collect();
        assert!(!hit(all[0], all[1]) && all.iter().all(|a| !hit(*a, (PIP.0 as f64, PIP.1 as f64, PIP.2 as f64, PIP.3 as f64))), "{all:?}");
        assert!(all.iter().all(|a| !hit(*a, words)), "it covers the text of the window: {all:?}");
        for (i, style) in [Style { color: Some("black".into()), ..Default::default() }, Style { paper: Some("yellow".into()), font: Some("handwriting".into()), ..Default::default() }, Style { font: Some("typewriter".into()), bold: true, underline: true, ..Default::default() }, Style { paper: Some("none".into()), italic: true, size: Some(34.0), color: Some("green".into()), ..Default::default() }].into_iter().enumerate() {
            s.write(Note { style, place: Place::Side(["bottom right", "right", "top right", "bottom left"][i].into()), ..note(10 + i as u64, "Restyled words") });
        }
        s.run(3.0);
        s.keep();
        s.save(&format!("6 {kind}"), (0, 0, W as i32, H as i32), 1);
    }
    assert!(contrast(Color(0, 0, 0, 255), Color(255, 255, 255, 255)) > 20.9);
}

/// "Make it green" makes the words green, with nothing new behind them, as long as that can be read.
#[test]
fn a_color_brings_no_plate_when_a_shade_of_it_does() {
    // whether the page still shows between the words, and the strongest color in them
    let look = |kind: &str, color: &str| {
        let mut s = Stage::new(kind);
        let style = Style { color: Some(color.into()), size: Some(40.0), ..Default::default() };
        s.write(Note { style, place: Place::Side("right".into()), ..note(1, "Forty one") });
        s.run(3.0);
        let a = s.area();
        let p = part(&s.shot(), (a.0 as i32 + 14, a.1 as i32 + 3, a.2 as i32 - 14, a.3 as i32 - 3));
        let page = part(&s.back.lock(), (a.0 as i32, a.1 as i32, a.0 as i32 + 1, a.1 as i32 + 1)).rgb;
        let most = *p.rgb.as_chunks::<3>().0.iter().max_by_key(|c| c.iter().map(|v| v.abs_diff(page[0]) as u32).sum::<u32>()).unwrap();
        let same = p.rgb.as_chunks::<3>().0.iter().filter(|c| c[..] == page[..]).count();
        (same * 3 > p.w * p.h, most)
    };
    let green = |c: [u8; 3]| c[1] > c[0].saturating_add(40) && c[1] > c[2].saturating_add(30);
    let (bare, c) = look("white", "green");
    assert!(bare && green(c) && contrast(Color(c[0], c[1], c[2], 255), Color(255, 255, 255, 255)) >= 2.9, "{c:?}");
    let (bare, c) = look("dark", "green");
    assert!(bare && green(c), "{c:?}");
    assert!(!look("white", "yellow").0, "a yellow that can be read on white is brown");
}

/// "Top left" is where they want it, not on what they are reading there.
#[test]
fn a_named_side_is_kept_as_far_as_there_is_room() {
    let (words, exact) = ((64.0, 134.0, 428.0, 640.0), |s: &Stage| { let a = s.notes.stand().last().unwrap().area; (a.0.round(), a.1.round()) });
    let mut s = Stage::new("white");
    s.write(Note { place: Place::Side("top right".into()), ..note(1, "Milk and eggs") });
    s.run(1.0);
    let first = s.notes.stand()[0].area;
    assert_eq!((first.1, first.2), (84.0, 1240.0), "nothing is there, so it is exactly the corner");
    s.write(Note { place: Place::Side("top right".into()), ..note(2, "Bread") });
    s.run(1.0);
    let second = s.notes.stand()[1].area;
    assert!(!hit(first, second) && second.2 == 1240.0 && second.1 < 200.0, "below the first: {second:?}");
    s.write(Note { place: Place::Side("top".into()), ..note(3, "Two contacts are called Andrew") });
    s.run(1.0);
    assert!(!hit(s.notes.stand()[2].area, words) && exact(&s).1 < 300.0, "{:?}", s.notes.stand());
    // the words stand there already and are sent to a place with text
    s.write(Note { place: Place::Side("bottom left".into()), ..note(2, "Bread") });
    s.run(1.0);
    let moved = s.notes.stand()[1].area;
    assert!(moved.0 == 40.0 && moved.1 > 360.0, "{moved:?}");
    s.keep();
    s.save("8 sides", (0, 0, W as i32, H as i32), 1);
}

#[test]
fn bare_words_get_a_plate_when_the_page_changes_behind_them() {
    let mut s = Stage::new("white");
    s.write(Note { place: Place::Side("right".into()), ..note(1, "Bare words on a calm page") });
    s.run(3.0);
    let a = s.area();
    let dark = |s: &Stage| { let (p, mut n) = (s.shot(), 0); for y in a.1 as usize..a.3 as usize { for x in a.0 as usize..a.2 as usize { n += (p.at(x, y)[0] < 60) as usize } } n as f64 / ((a.2 - a.0) * (a.3 - a.1)) };
    assert!(dark(&s) < 0.3, "no plate on white");
    let photo = screen("photo");
    *s.back.lock() = photo;
    s.run(2.5);
    assert!(dark(&s) > 0.6, "a plate on a photo: {}", dark(&s));
}

/// An answer with a picture: the card opens first, and its words come where it leaves room.
#[test]
fn words_wait_for_the_card_they_belong_to() {
    let mut s = Stage::new("dark");
    let high = |s: &Stage, h: i32| s.pip.lock().replace((480, 12, 800, h));
    s.write(Note { place: Place::Under, ..note(1, "Tuesday was the longest") });
    for h in [70, 90, 150, 230, 300, 340, 352, 356] { high(&s, h); s.run(0.04); }
    assert!(s.notes.stand().is_empty(), "the card still grows");
    s.run(0.6);
    let a = s.area();
    assert!(!hit(a, (480.0, 12.0, 800.0, 356.0)) && a.1 < 480.0, "close to it, and not on it: {a:?}");
    s.write(Note { place: Place::Under, ..note(2, "Gone before it came") });
    s.run(0.05);
    s.notes.tell(Do::Off(2));
    s.run(2.0);
    assert_eq!(s.notes.stand().len(), 1);
}

/// The card of an answer before comes back, or the character is put down on some words.
#[test]
fn words_move_out_from_under_the_card() {
    let mut s = Stage::new("dark");
    s.write(note(1, "Then check the sleeping bag too"));
    s.write(Note { place: Place::Side("right".into()), ..note(2, "Milk") });
    s.run(2.0);
    let (near, far) = (s.notes.stand()[0].area, s.notes.stand()[1].area);
    let card = (480, 12, 800, 356);
    assert!(hit(near, (480.0, 12.0, 800.0, 356.0)), "it stood below the character: {near:?}");
    for h in [90, 200, 300, 356] { s.pip.lock().replace((card.0, card.1, card.2, h)); s.run(0.05); }
    s.run(1.5);
    let now = s.notes.stand();
    assert!(!hit(now[0].area, (480.0, 12.0, 800.0, 356.0)) && now[0].area.1 < 480.0, "{:?}", now[0].area);
    assert_eq!(now[1].area, far, "nothing lies on this one");
    assert!(s.board.at_rest(), "and it stays there");
}

#[test]
fn a_long_text_is_there_in_two_seconds() {
    let mut s = Stage::new("dark");
    s.write(note(1, &"A longer answer has several rows, and they are typed as fast as it takes. ".repeat(9)));
    s.run(2.1);
    s.keep();
    let one = s.shot();
    s.run(2.0);
    let a = s.area();
    let differ = (a.1 as usize..a.3 as usize).flat_map(|y| (a.0 as usize..a.2 as usize - 60).map(move |x| (x, y))).filter(|(x, y)| one.at(*x, *y)[1].abs_diff(s.shots[0].at(*x, *y)[1]) > 40).count();
    assert_eq!(differ, 0);
    assert!(a.0 >= 0.0 && a.2 <= W as f64 && a.3 <= H as f64, "{a:?}");
    s.save("7 long", (0, 0, W as i32, H as i32), 1);
}
