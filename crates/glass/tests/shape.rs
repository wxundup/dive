//! The one shape and its words on a made-up screen, without any window. With FILM=folder it also saves what it looks like.
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};

use dive_glass::cues::{Cue, marks};
use dive_glass::glass::{Glass, Mark, Show, World};
use dive_glass::notes::{Do, Note, Place, Style, contrast};
use dive_glass::one::{Actor, Mood, Moon, One, Say, Seen};
use dive_glass::surface::{Color, Next, Plate, REGULAR, SEMIBOLD, tools};
use dive_types::{Area, Picture, json};
use parking_lot::Mutex;

const W: usize = 1280;
const H: usize = 720;
type Spots = (f64, f64, f64, f64);
/// The words of the window on it.
const WORDS: Spots = (64.0, 178.0, 428.0, 640.0);
const TITLE: Spots = (64.0, 134.0, 394.0, 156.0);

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
fn part(p: &Picture, a: Area) -> Picture {
    let mut out = Picture::new((a.2 - a.0) as usize, (a.3 - a.1) as usize);
    for y in 0..out.h {
        for x in 0..out.w {
            let c = p.at((a.0.max(0) as usize + x).min(p.w - 1), (a.1.max(0) as usize + y).min(p.h - 1));
            out.rgb[(y * out.w + x) * 3..][..3].copy_from_slice(&c);
        }
    }
    out
}

type Own = Arc<Mutex<Vec<(String, dive_types::Area)>>>;
struct Stage { own: Own, one: One, actor: Actor, glass: Glass, back: Arc<Mutex<Picture>>, there: Arc<AtomicBool>, filled: Arc<AtomicBool>, now: f64, next: Next, shots: Vec<Picture> }
impl Stage {
    fn new(kind: &str) -> Self {
        let back = Arc::new(Mutex::new(screen(kind)));
        let (grab, there, filled) = (back.clone(), Arc::new(AtomicBool::new(true)), Arc::new(AtomicBool::new(false)));
        let (at, fills, n) = (there.clone(), filled.clone(), AtomicU32::new(0));
        let own = Own::default();
        let mine = own.clone();
        let world = Arc::new(World {
            own: Box::new(move |name, a| { let mut all = mine.lock(); all.retain(|o| o.0 != name); all.extend(a.map(|a| (name.to_string(), a))) }),
            screens: Box::new(|| vec![(0, 0, W as i32, H as i32)]), scale: Box::new(|_| 1.0), mouse: Box::new(|| (900, 650, false)), filled: Box::new(move || fills.load(Relaxed)),
            touched: Box::new(move || if at.load(Relaxed) { n.fetch_add(1, Relaxed) } else { n.load(Relaxed) }), ..World::new(move |a| part(&grab.lock(), a), |_, _| Ok(vec![]))
        });
        let glass = Glass::unseen(world.clone(), false);
        let (one, actor) = One::unseen(world, &glass).unwrap();
        one.say(Say::Still(false));
        let mut s = Self { own, one, actor, glass, back, there, filled, now: 1000.0, next: Next::Frame, shots: vec![] };
        s.run(1.0);
        s
    }
    fn step(&mut self) {
        self.now += 1.0 / 60.0;
        self.glass.advance(1.0 / 60.0);
        self.next = self.actor.step(self.now).unwrap();
    }
    fn run(&mut self, seconds: f64) {
        let end = self.now + seconds;
        while self.now < end - 1e-9 { self.step() }
    }
    fn note(&self, n: Note) { self.one.say(Say::Note(Do::Write(n))) }
    fn mood(&self, m: Mood) { self.one.say(Say::Mood(m)) }
    fn ring(&self, a: Spots) { marks(&self.glass, &self.one, Show { marks: vec![Mark { shape: "circle".into(), area: Some(a), ..Default::default() }], ..Default::default() }) }
    fn cue(&self, k: &str, a: Spots, words: Option<&str>) { self.one.say(Say::Cue(Cue { k: k.into(), area: Some(a), x: (a.0 + a.2) / 2.0, y: (a.1 + a.3) / 2.0, words: words.map(Into::into), ..Default::default() })) }
    fn seen(&self) -> &Seen { self.actor.seen() }
    fn what(&self) -> &'static str { self.actor.now(self.now).0 }
    fn middle(&self) -> (f64, f64) { self.actor.now(self.now).1 }
    fn area(&self, id: u64) -> Spots { self.seen().words.iter().find(|w| w.0 == id).unwrap_or_else(|| panic!("no words with {id}: {:?}", self.seen())).1 }
    fn shot(&self) -> Picture {
        let plate = Plate::new(&self.back.lock()).unwrap();
        plate.draw(0.0, 0.0, |p| self.actor.paint(p, self.now)).unwrap();
        plate.picture()
    }
    fn keep(&mut self) { let s = self.shot(); self.shots.push(s) }
    /// Saves the pictures one below the other.
    fn save(&mut self, name: &str) {
        let shots = std::mem::take(&mut self.shots);
        let Ok(folder) = std::env::var("FILM") else { return };
        let mut all = image::RgbImage::new(W as u32, (H * shots.len()) as u32);
        for (i, s) in shots.into_iter().enumerate() { image::imageops::replace(&mut all, &image::RgbImage::from_raw(W as u32, H as u32, s.rgb).unwrap(), 0, (i * H) as i64) }
        all.save(Path::new(&folder).join(format!("{name}.png"))).unwrap();
    }
}
fn note(id: u64, text: &str) -> Note { Note { id, text: text.into(), ..Default::default() } }
fn hit(a: Spots, b: Spots) -> bool { a.0 < b.2 && a.2 > b.0 && a.1 < b.3 && a.3 > b.1 }

/// Whatever comes, in any order and at any time: one shape, always there, that goes from one place to the next without a leap.
#[test]
fn there_is_always_one_shape_and_it_never_leaps() {
    for seed in 0..24u64 {
        let mut dice = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
        let mut roll = move |n: u64| { dice ^= dice << 13; dice ^= dice >> 7; dice ^= dice << 17; dice % n };
        let mut s = Stage::new(["white", "dark", "photo"][(seed % 3) as usize]);
        let (mut was, mut told) = (s.middle(), vec![]);
        for i in 0..26 {
            let place = |x: u64, y: u64| { let (x, y) = (60.0 + x as f64, 60.0 + y as f64); (x, y, x + 120.0, y + 36.0) };
            let a = place(roll(1000), roll(560));
            let k = roll(17);
            told.push(k);
            match k {
                0 => s.mood(Mood::Rest), 1 => s.mood(Mood::Listens), 2 => s.mood(Mood::Thinks), 3 => s.mood(Mood::Works), 4 => s.mood(Mood::Done), 5 => s.mood(Mood::Wrong), 6 => s.mood(Mood::Sleeps), 7 => s.one.say(Say::Moons((0..roll(4)).map(|n| (n.to_string(), [Moon::Runs, Moon::Asks, Moon::Keeps][n as usize % 3])).collect())),
                8 => s.cue("click", a, None), 9 => s.cue("type", a, Some("Porto")), 10 => s.ring(a),
                11 => s.note(note(i, "Two of them match, which one is it?")), 12 => s.one.say(Say::Note(Do::Off(i.saturating_sub(roll(4))))),
                13 => s.one.say(Say::Show(Some(("Hours".into(), vec![json!({"kind": "bars", "items": [["Mon", 6], ["Tue", 9], ["Wed", 4]], "unit": "h"}), json!({"kind": "icon", "name": "sun"})])))), 14 => s.one.say(Say::Show(None)),
                15 => { s.mood(Mood::Asks); s.cue("ask", a, Some("Send it?")) }
                _ => s.one.say(Say::Voice(roll(10) as f64 / 10.0)),
            }
            // a step that is really done has the shape there at once: it does not hold anybody up
            let acts = matches!(k, 8 | 9 | 15);
            for i in 0..4 + roll(90) {
                s.step();
                let (f, to) = (s.actor.shape(s.now), s.middle());
                assert!(!f.s.is_empty() && f.w > 0.4 && f.a.iter().any(|a| *a > 0.3), "seed {seed}: nothing is there as {} after {told:?}: {} wide, {:?}, {:?}", s.what(), f.w, f.a, f.bounds());
                let b = f.bounds();
                assert!([b.0, b.1, b.2, b.3].iter().all(|v| v.is_finite()) && b.0 > -200.0 && b.1 > -200.0 && b.2 < W as f64 + 200.0 && b.3 < H as f64 + 200.0, "seed {seed}: {b:?} as {} after {told:?}", s.what());
                // across the whole screen in a third of a second is the fastest it flies
                let far = (to.0 - was.0).hypot(to.1 - was.1);
                assert!(far < 230.0 || acts && i < 16, "seed {seed}: it leapt {far:.0} pixels to {to:?} as {} after {told:?}", s.what());
                was = to;
            }
        }
    }
}

#[test]
fn it_writes_ends_as_the_period_restyles_and_goes_home() {
    let mut s = Stage::new("white");
    let home = s.middle();
    assert!(home.0 > W as f64 * 0.9 && home.1 > H as f64 * 0.85 && s.what() == "resting", "{home:?}");
    let mut n = note(1, "Yes, I can hear you");
    s.note(n.clone());
    s.run(0.6);
    assert_eq!(s.what(), "writing");
    s.keep();
    s.run(2.0);
    let (a, dot) = (s.area(1), s.middle());
    assert!(dot.0 > a.2 - 12.0 && dot.0 < a.2 + 12.0 && dot.1 > (a.1 + a.3) / 2.0 && dot.1 < a.3 + 4.0, "it is the period: {dot:?} beside {a:?}");
    n.style.color = Some("red".into());
    s.note(n.clone());
    s.run(1.5);
    n.style.size = Some(110.0);
    s.note(n.clone());
    s.run(2.0);
    s.keep();
    let b = s.area(1);
    assert!((b.2 - b.0) / (a.2 - a.0) > 1.2 && s.seen().words.len() == 1, "{a:?} {b:?}");
    s.one.say(Say::Note(Do::Off(1)));
    s.run(2.0);
    assert!(s.seen().words.is_empty() && s.what() == "resting");
    let back = s.middle();
    assert!((back.0 - home.0).hypot(back.1 - home.1) < 3.0, "{home:?} {back:?}");
    s.save("1 written");
}

#[test]
fn it_finds_free_room_and_colors_that_can_be_read() {
    for kind in ["white", "dark", "photo"] {
        let mut s = Stage::new(kind);
        s.note(Note { place: Place::Near((420.0, 300.0, 500.0, 320.0)), ..note(1, "The shop page says 55, but there are 41 in stock. I would correct the page first, that is what people order from.") });
        s.note(note(2, "Which Andrew? Two contacts match"));
        s.run(5.0);
        s.keep();
        let all = [s.area(1), s.area(2)];
        // the letters themselves, without the room above and below them
        let inner = |a: Spots| (a.0 + 4.0, a.1 + 12.0, a.2 - 4.0, a.3 - 14.0);
        assert!(!hit(all[0], all[1]) && all.iter().all(|a| !hit(inner(*a), WORDS) && !hit(inner(*a), TITLE)), "on each other or on the text of the window: {all:?}");
        for (i, style) in [Style { color: Some("black".into()), ..Default::default() }, Style { paper: Some("yellow".into()), font: Some("handwriting".into()), ..Default::default() }, Style { font: Some("typewriter".into()), bold: true, underline: true, ..Default::default() }, Style { paper: Some("none".into()), italic: true, size: Some(34.0), color: Some("green".into()), ..Default::default() }].into_iter().enumerate() {
            s.note(Note { style, place: Place::Side(["bottom right", "right", "top right", "bottom left"][i].into()), ..note(10 + i as u64, "Restyled words") });
        }
        s.run(9.0);
        s.keep();
        s.save(&format!("2 {kind}"));
        assert_eq!(s.seen().words.len(), 6);
        let all = [1, 2, 10, 11, 12, 13].map(|id| s.area(id));
        assert!((0..6).all(|i| (0..i).all(|j| !hit(inner(all[i]), inner(all[j])))), "on each other on {kind}: {all:?}");
    }
    assert!(contrast(Color(0, 0, 0, 255), Color(255, 255, 255, 255)) > 20.9);
}

/// Dive takes itself out of its own pictures of the screen, so it has to say where all of it is, at every moment.
#[test]
fn nothing_is_seen_outside_of_what_it_calls_its_own() {
    let mut s = Stage::new("white");
    let back = s.back.lock().rgb.clone();
    let mut looks = 0;
    let mut check = |s: &mut Stage, seconds: f64, what: &str| for _ in 0..(seconds * 12.0) as usize {
        s.run(1.0 / 12.0);
        let (shot, own) = (s.shot(), s.own.lock().clone());
        let out = (0..W * H).filter(|i| shot.rgb[i * 3..i * 3 + 3].iter().zip(&back[i * 3..i * 3 + 3]).any(|(a, b)| a.abs_diff(*b) > 8)).filter(|i| { let (x, y) = ((i % W) as i32, (i / W) as i32); !own.iter().any(|(_, a)| a.0 <= x && x < a.2 && a.1 <= y && y < a.3) }).count();
        assert_eq!(out, 0, "{what}: {out} pixels of it are outside of {own:?}");
        looks += 1;
    };
    s.mood(Mood::Listens);
    s.one.say(Say::Heard("What is there to do today".into(), false));
    check(&mut s, 1.0, "listening");
    s.one.say(Say::Heard(String::new(), true));
    s.mood(Mood::Rest);
    s.note(Note { style: Style { paper: Some("yellow".into()), size: Some(44.0), ..Default::default() }, ..note(1, "Words on a paper of their own") });
    check(&mut s, 3.0, "words on paper");
    s.note(Note { style: Style { size: Some(60.0), ..Default::default() }, ..note(1, "Words on a paper of their own") });
    check(&mut s, 1.5, "larger");
    s.one.say(Say::Show(Some(("Hours".into(), vec![json!({"kind": "bars", "items": [["Mon", 4], ["Tue", 9], ["Wed", 6]]})]))));
    check(&mut s, 4.0, "a picture");
    s.one.say(Say::Show(None));
    s.one.say(Say::Note(Do::Clear));
    check(&mut s, 2.0, "all of it leaves");
    s.cue("ask", (1000.0, 600.0, 1100.0, 640.0), Some("Buy it for €24.50?"));
    s.mood(Mood::Asks);
    check(&mut s, 8.0, "a question");
    assert!(looks > 200);
}

/// What they say has its place at the bottom, so nothing else is written there.
#[test]
fn words_leave_the_place_of_what_is_said_free() {
    let mut s = Stage::new("dark");
    let low = Place::Near((W as f64 / 2.0 - 20.0, H as f64 - 90.0, W as f64 / 2.0 + 20.0, H as f64 - 86.0));
    s.note(Note { place: low, ..note(1, "Mei: Could you make me a page that splits a bill?") });
    s.run(3.0);
    s.one.say(Say::Heard("Yes, make it for her, and tell her that it takes a few minutes".into(), true));
    s.run(0.5);
    s.keep();
    let (a, said) = (s.area(1), (W as f64 * 0.33, H as f64 * 0.87, W as f64 * 0.67, H as f64 * 0.95));
    s.save("said");
    assert!(!hit(a, said), "the words {a:?} stand where the other words appear");
    // where they have put something, the line of what they say stands above it
    s.one.say(Say::Heard(String::new(), true));
    s.one.say(Say::Note(Do::Clear));
    s.run(1.0);
    s.note(Note { place: Place::Side("bottom".into()), style: Style { size: Some(30.0), ..Default::default() }, ..note(3, "The list") });
    s.run(3.0);
    let list = s.area(3);
    assert!(hit(list, said), "at the bottom, as they said: {list:?}");
    let before = s.shot();
    s.one.say(Say::Heard("And now read it to me".into(), false));
    s.run(1.0);
    let after = s.shot();
    s.shots.push(after.clone());
    s.save("said above");
    let differs = |a: &Picture, b: &Picture, r: Spots| (r.1 as usize..r.3 as usize).flat_map(|y| (r.0 as usize..r.2 as usize).map(move |x| (y * W + x) * 3)).filter(|i| a.rgb[*i..*i + 3] != b.rgb[*i..*i + 3]).count();
    assert_eq!(differs(&before, &after, list), 0, "their words run into the list");
    assert!(differs(&before, &after, (said.0, list.1 - 60.0, said.2, list.1)) > 200, "their words are not above the list");
}

/// "Make it green" makes the words green, with nothing new behind them, as long as that can be read.
#[test]
fn a_color_brings_no_paper_when_a_shade_of_it_does() {
    // whether the page still shows between the words, and the strongest color in them
    let look = |kind: &str, color: &str| {
        let mut s = Stage::new(kind);
        let style = Style { color: Some(color.into()), size: Some(40.0), ..Default::default() };
        s.note(Note { style, place: Place::Side("right".into()), ..note(1, "Forty one") });
        s.run(3.0);
        let a = s.area(1);
        // without the period, which is orange
        let p = part(&s.shot(), (a.0 as i32 + 4, a.1 as i32 + 3, a.2 as i32 - 24, a.3 as i32 - 3));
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
}

/// "Top left" is where they want it, not on what they are reading there.
#[test]
fn a_named_side_is_kept_as_far_as_there_is_room() {
    let mut s = Stage::new("white");
    s.note(Note { place: Place::Side("top right".into()), ..note(1, "Milk and eggs") });
    s.run(2.0);
    let first = s.area(1);
    assert!(first.1 < 120.0 && first.2 > 1180.0, "the corner: {first:?}");
    s.note(Note { place: Place::Side("top right".into()), ..note(2, "Bread") });
    s.run(2.0);
    let second = s.area(2);
    assert!(!hit(first, second) && second.2 > 1100.0 && second.1 < 260.0, "beside the first: {second:?}");
    // the words stand there already and are sent to a place with text
    s.note(Note { place: Place::Side("bottom left".into()), ..note(2, "Bread") });
    s.run(3.0);
    let moved = s.area(2);
    assert!(moved.0 < 120.0 && moved.1 > 360.0, "{moved:?}");
    s.keep();
    s.save("3 sides");
}

/// "Make it bigger" stays beside the text of the window as long as that can be larger there. A size they name is that size.
#[test]
fn larger_words_stay_beside_what_is_there() {
    let mut s = Stage::new("white");
    let list = "Still to bake\n- 12 rye loaves\n- 30 almond rolls\n- 2 lemon cakes";
    let mut n = Note { style: Style { size: Some(40.0), ..Default::default() }, ..note(1, list) };
    s.note(n.clone());
    s.run(4.0);
    let small = s.area(1);
    assert!(!hit(small, WORDS), "{small:?}");
    n.style = Style { size: Some(68.0), fits: true, ..Default::default() };
    s.note(n.clone());
    s.run(2.0);
    s.keep();
    let large = s.area(1);
    assert!((large.2 - large.0) / (small.2 - small.0) > 1.18 && !hit(large, WORDS), "{small:?} {large:?}");
    n.style = Style { size: Some(110.0), ..Default::default() };
    s.note(n);
    s.run(2.0);
    s.keep();
    let named = s.area(1);
    assert!((named.3 - named.1) / (small.3 - small.1) > 2.6, "{small:?} {named:?}");
    s.save("3 larger");
}

#[test]
fn words_can_still_be_read_when_the_page_changes_behind_them() {
    let mut s = Stage::new("white");
    s.note(Note { place: Place::Side("right".into()), ..note(1, "Bare words on a calm page") });
    s.run(3.0);
    let a = s.area(1);
    let light = |s: &Stage| { let p = part(&s.shot(), (a.0 as i32, a.1 as i32, a.2 as i32 - 20, a.3 as i32)); p.rgb.as_chunks::<3>().0.iter().map(|c| c[1] as f64).sum::<f64>() / (p.w * p.h) as f64 };
    assert!(light(&s) > 160.0, "dark letters on white");
    *s.back.lock() = screen("dark");
    s.run(4.0);
    assert!(light(&s) > 50.0, "light letters on dark: {}", light(&s));
    s.keep();
    s.save("4 changed");
}

/// An answer with pictures: a line, the pictures one after the other, and words that go with the last or come after it.
#[test]
fn pictures_come_one_after_the_other_between_their_words() {
    let mut s = Stage::new("dark");
    let views = vec![json!({"kind": "icon", "name": "sun"}), json!({"kind": "bars", "items": [["Mon", 24], ["Tue", 25], ["Wed", 26]], "unit": "°C", "mark": "Tue"})];
    s.one.say(Say::Show(Some(("High each day".into(), views))));
    s.note(Note { place: Place::Under, ..note(1, "Tuesday is the best day") });
    let (mut said, mut was, mut went) = (vec![], "", vec![]);
    for _ in 0..60 * 12 {
        s.step();
        let says = s.seen().says.clone();
        if s.what() != was { was = s.what(); went.push(was) }
        if !says.is_empty() && said.last() != Some(&says) { said.push(says) }
    }
    s.keep();
    assert!(said.len() == 2 && said[0].contains("sun") && said[1].contains("Tue: 25"), "{said:?}");
    // as in the film: it writes the sentence, and the sentence becomes the line that becomes the pictures
    assert!(went == ["writing", "showing"] && s.seen().words.is_empty() && s.seen().shown.is_some(), "{went:?}");
    s.note(Note { place: Place::After, ..note(2, "Take a jacket on Monday") });
    s.run(3.0);
    s.keep();
    assert!(s.seen().shown.is_none() && s.seen().words.len() == 1, "what comes after them takes their place: {:?}", s.seen());
    s.save("5 pictures");
    s.one.say(Say::Show(None));
    s.one.say(Say::Note(Do::Clear));
    s.run(3.0);
    assert!(s.seen().shown.is_none() && s.seen().words.is_empty() && s.what() == "resting", "{:?}", s.seen());
}

/// The question stands beside the button it is about, in yellow, and never on it.
#[test]
fn a_question_stands_at_its_button() {
    for button in [(900.0, 560.0, 1010.0, 596.0), (1150.0, 40.0, 1260.0, 76.0), (60.0, 660.0, 170.0, 696.0), (700.0, 300.0, 1270.0, 340.0)] {
        let mut s = Stage::new("white");
        s.one.say(Say::Answers(true));
        s.mood(Mood::Asks);
        s.cue("ask", button, Some("Buy it for €24.50?"));
        s.run(4.0);
        s.keep();
        assert_eq!(s.what(), "asking");
        let (words, answers) = (s.seen().words[0].1, s.seen().answers.expect("yes and no to click"));
        assert!(!hit(words, button) && answers.iter().all(|a| !hit(*a, button) && !hit((a.0, a.1 + 6.0, a.2, a.3), words)), "{words:?} {answers:?} at {button:?}");
        let near = (button.0 - 420.0, button.1 - 160.0, button.2 + 420.0, button.3 + 160.0);
        assert!(hit(words, near), "far from its button: {words:?} at {button:?}");
        let c = s.actor.shape(s.now).c;
        assert!(c[0] > 240.0 && c[1] > 190.0 && c[2] < 80.0, "yellow: {c:?}");
        s.save(&format!("6 asks {}", button.0));
        // the answer is there, and the state that says so comes a while later
        s.one.say(Say::Cue(Cue { k: "clear".into(), ..Default::default() }));
        s.run(2.0);
        assert!(s.what() == "working", "{}", s.what());
        s.mood(Mood::Works);
        s.run(1.0);
        assert!(s.seen().words.is_empty() && s.seen().answers.is_none());
        let c = s.actor.shape(s.now).c;
        assert!(c[1] < 100.0, "orange again: {c:?}");
    }
}

/// What it was a ring around becomes the triangle with the next command. Within one task the ring stays there in ink.
#[test]
fn a_ring_turns_into_what_comes_next() {
    for spoken in [true, false] {
        let mut s = Stage::new("white");
        s.ring((900.0, 300.0, 1000.0, 330.0));
        s.run(3.0);
        assert_eq!(s.what(), "marking");
        if spoken { s.mood(Mood::Listens); s.run(0.5); s.mood(Mood::Thinks); s.run(1.5) }
        s.mood(Mood::Works);
        s.cue("click", (700.0, 500.0, 780.0, 530.0), None);
        s.run(1.5);
        let left = s.glass.marks().iter().filter(|m| m.on && !m.gone && !m.held).count();
        assert_eq!(left, !spoken as usize);
    }
}

/// One answer marks two things and says something: the shape goes from one straight to the other and then writes, and both keep their ring.
#[test]
fn two_rings_and_an_answer_leave_both_rings() {
    let mut s = Stage::new("white");
    s.ring((900.0, 300.0, 1000.0, 330.0));
    s.ring((700.0, 500.0, 780.0, 530.0));
    s.note(note(1, "These are the two cheapest"));
    s.run(7.0);
    assert_eq!(s.what(), "writing");
    assert_eq!(s.glass.marks().iter().filter(|m| m.on && !m.gone && !m.held).count(), 2);
}

#[test]
fn a_long_text_is_there_in_four_seconds() {
    let mut s = Stage::new("dark");
    s.note(note(1, &"A longer answer has several rows, and they are written as fast as it takes. ".repeat(6)));
    s.run(4.0);
    s.keep();
    let one = s.shot();
    s.run(2.0);
    let (a, two) = (s.area(1), s.shot());
    let differ = (a.1 as usize..a.3 as usize).flat_map(|y| (a.0 as usize..a.2 as usize - 60).map(move |x| (x, y))).filter(|(x, y)| one.at(*x, *y)[1].abs_diff(two.at(*x, *y)[1]) > 40).count();
    assert_eq!(differ, 0);
    assert!(a.0 >= 0.0 && a.2 <= W as f64 && a.3 <= H as f64, "{a:?}");
    s.save("7 long");
}

/// With animations off, everything is where it ends, at once, and then holds still.
#[test]
fn without_animations_all_is_there_at_once() {
    let mut s = Stage::new("white");
    s.one.say(Say::Still(true));
    s.note(note(1, "Lima"));
    s.run(0.2);
    let (a, one) = (s.area(1), s.shot());
    s.run(3.0);
    assert!(s.area(1) == a && s.shot().rgb == one.rgb, "nothing moves any more");
    s.one.say(Say::Note(Do::Off(1)));
    s.ring((900.0, 300.0, 1000.0, 330.0));
    s.run(0.2);
    let one = s.actor.shape(s.now).bounds();
    s.run(2.0);
    assert_eq!(one, s.actor.shape(s.now).bounds());
    s.glass.wipe();
    s.mood(Mood::Thinks);
    s.mood(Mood::Rest);
    s.run(1.0);
    assert!(matches!(s.next, Next::At(t) if t > s.now + 0.9), "{:?}", s.next);
}

/// Nothing goes on: a few small steps a second for its breath, one a second when nobody is there, and none of it in a game.
#[test]
fn it_goes_home_when_nobody_touches_the_mouse_or_the_keyboard() {
    // somebody who does everything with their voice: Windows counts them as away
    let mut s = Stage::new("page");
    let was = s.actor.shape(s.now).bounds();
    s.there.store(false, Relaxed);
    s.run(120.0);
    s.mood(Mood::Thinks);
    s.run(1.0);
    s.cue("click", (100.0, 300.0, 180.0, 330.0), None);
    s.mood(Mood::Works);
    s.run(1.0);
    s.mood(Mood::Rest);
    s.run(6.0);
    let b = s.actor.shape(s.now).bounds();
    assert!([b.0 - was.0, b.1 - was.1, b.2 - was.2, b.3 - was.3].iter().all(|d| d.abs() < 6.0), "it is drawn at {b:?} instead of {was:?}");
}
#[test]
fn at_rest_it_hardly_does_anything() {
    let mut s = Stage::new("white");
    s.run(1.0);
    assert!(matches!(s.next, Next::At(t) if t > s.now + 0.07), "{:?}", s.next);
    s.there.store(false, Relaxed);
    s.run(95.0);
    assert!(matches!(s.next, Next::At(t) if t > s.now + 0.9), "{:?}", s.next);
    s.there.store(true, Relaxed);
    s.filled.store(true, Relaxed);
    s.run(3.0);
    assert_eq!(s.what(), "hidden");
    s.filled.store(false, Relaxed);
    s.run(2.0);
    assert_eq!(s.what(), "resting");
}

/// Something that was made: the line opens into a frame, and the page is inside of it.
#[test]
fn a_moon_goes_round_for_as_long_as_a_task_runs() {
    for kind in ["white", "dark"] {
        let mut s = Stage::new(kind);
        let moons = |all: &[(&str, Moon)]| Say::Moons(all.iter().map(|m| (m.0.to_string(), m.1)).collect());
        s.run(2.0);
        let plain = s.shot();
        s.one.say(moons(&[("a", Moon::Runs), ("b", Moon::Runs)]));
        s.run(1.0);
        s.keep();
        let one = s.shot();
        assert!(one.rgb != plain.rgb, "nothing is seen of what runs");
        s.run(1.0);
        s.keep();
        assert!(s.shot().rgb != one.rgb, "they stand still");
        s.one.say(moons(&[("a", Moon::Runs), ("b", Moon::Asks), ("c", Moon::Keeps)]));
        s.run(1.0);
        s.keep();
        // one comes to its end: it falls into the dot, which swells and is its old size again
        let r = |s: &Stage| s.actor.shape(s.now).w;
        let small = r(&s);
        s.one.say(moons(&[("c", Moon::Keeps)]));
        s.run(0.25);
        s.keep();
        let mut most = 0.0f64;
        for _ in 0..12 { s.step(); most = most.max(r(&s)) }
        s.keep();
        assert!(most > small * 1.2, "the dot does not swell: {small} to {most}");
        s.run(2.0);
        s.keep();
        assert!((r(&s) - small).abs() < small * 0.15, "{} is not {small}", r(&s));
        // what they only want watched costs no more than the dot alone
        assert!(!matches!(s.actor.step(s.now), Ok(dive_glass::surface::Next::Frame)));
        s.one.say(moons(&[]));
        s.run(1.0);
        s.save(&format!("moons-{kind}"));
    }
}
#[test]
fn a_photo_opens_out_of_the_line() {
    let file = std::env::temp_dir().join(format!("dive_photo_{}.png", std::process::id()));
    image::RgbImage::from_fn(1200, 750, |x, y| image::Rgb(if y < 90 { [20, 90, 60] } else if (x / 60 + y / 60) % 2 == 0 { [240, 240, 240] } else { [60, 160, 110] })).save(&file).unwrap();
    for kind in ["white", "dark"] {
        let mut s = Stage::new(kind);
        s.one.say(Say::Show(Some((String::new(), vec![json!({"kind": "photo", "path": file, "says": "the page Split It"})]))));
        s.note(Note { place: Place::Under, ..note(1, "Finished for Sam: a page that splits a bill") });
        s.run(1.6);
        for _ in 0..9 { s.run(0.12); s.keep(); }
        s.run(3.0);
        s.keep();
        let a = s.seen().shown.expect("it is on show");
        assert!(s.seen().says.contains("Split It"));
        let c = s.shot().at(((a.0 + a.2) / 2.0) as usize, (a.1 + (a.3 - a.1) * 0.08) as usize);
        assert!(c[1].abs_diff(90) < 12 && c[0].abs_diff(20) < 12, "the head of the page: {c:?}");
        s.one.say(Say::Show(None));
        s.one.say(Say::Note(Do::Clear));
        for _ in 0..4 { s.run(0.12); s.keep(); }
        s.run(3.0);
        assert!(s.seen().shown.is_none() && s.what() == "resting", "{:?}", s.seen());
        s.save(&format!("9 photo {kind}"));
    }
    let _ = std::fs::remove_file(file);
    // a file that is gone takes nothing with it
    let mut s = Stage::new("white");
    s.one.say(Say::Show(Some((String::new(), vec![json!({"kind": "photo", "path": "C:/nothing/here.jpg"})]))));
    s.note(Note { place: Place::Under, ..note(1, "Finished") });
    s.run(3.0);
    assert!(s.seen().words.len() == 1);
}

/// In the corner where it rests, and at the edges of the screen: whatever it turns into stays on the screen as a whole.
#[test]
fn it_never_reaches_over_the_edge() {
    let edge = |s: &Stage, what: &str| {
        let b = s.actor.shape(s.now).bounds();
        assert!(b.0 >= -1.0 && b.1 >= -1.0 && b.2 <= W as f64 + 1.0 && b.3 <= H as f64 + 1.0, "{what}: {b:?} as {}", s.what());
    };
    for home in [(0.999, 0.999), (0.001, 0.001), (0.999, 0.001), (0.5, 0.999)] {
        let mut s = Stage::new("dark");
        s.one.say(Say::Home(Some((10.0, 10.0)), Some(home)));
        s.run(1.0);
        for m in [Mood::Listens, Mood::Thinks, Mood::Works, Mood::Done, Mood::Rest, Mood::Listens, Mood::Wrong, Mood::Sleeps] {
            s.mood(m);
            s.one.say(Say::Voice(if m == Mood::Listens { 1.0 } else { 0.0 }));
            for _ in 0..150 { s.step(); edge(&s, &format!("{home:?} {m:?}")) }
        }
    }
    // a button in each corner: the tip is on it, and the rest lies where there is room
    let (w, h) = (W as f64, H as f64);
    for a in [(w - 40.0, 0.0, w, 30.0), (0.0, 0.0, 40.0, 30.0), (w - 40.0, h - 30.0, w, h), (0.0, h - 30.0, 40.0, h)] {
        let mut s = Stage::new("white");
        s.mood(Mood::Works);
        s.cue("click", a, None);
        s.run(0.3);
        edge(&s, &format!("{a:?}"));
        let (b, mid) = (s.actor.shape(s.now).bounds(), ((a.0 + a.2) / 2.0, (a.1 + a.3) / 2.0));
        assert!(b.0 - 12.0 <= mid.0 && mid.0 <= b.2 + 12.0 && b.1 - 12.0 <= mid.1 && mid.1 <= b.3 + 12.0, "it points at {mid:?} from {b:?}");
    }
}

/// A list of fonts shows how each of them looks, nine at a time, and all of it is on the screen.
#[test]
fn a_list_of_fonts_is_written_in_those_fonts() {
    let names = "Futura (Jost, a look-alike)\nGeorgia\nImpact\nComic Sans MS\nConsolas\nSegoe Print\nTimes New Roman\nArial\nWobbly Bobbly";
    let mut areas = vec![];
    for font in [None, Some("each".to_string())] {
        let mut s = Stage::new("dark");
        s.note(Note { style: Style { font: font.clone(), ..Default::default() }, ..note(1, names) });
        s.run(6.0);
        s.keep();
        let a = s.area(1);
        assert!(a.0 >= 0.0 && a.1 >= 0.0 && a.2 <= W as f64 && a.3 <= H as f64, "{a:?}");
        areas.push(a);
        s.save(if font.is_some() { "fonts, each its own" } else { "fonts, plain" });
    }
    assert!((areas[0].2 - areas[0].0 - (areas[1].2 - areas[1].0)).abs() > 3.0 || (areas[0].3 - areas[1].3).abs() > 3.0, "both look the same: {areas:?}");
}

/// Whatever happened before, and however late the frames come: a few seconds later the dot is at home and as large as it was.
#[test]
fn it_always_finds_its_way_home() {
    let mut seed = 7u64;
    let mut dice = move |n: u64| { seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407); (seed >> 33) % n };
    for round in 0..120 {
        let mut s = Stage::new("white");
        let was = s.actor.shape(s.now).bounds();
        let away = round % 2 == 0;
        s.there.store(!away, Relaxed);
        let slow = [1.0 / 60.0, 0.05, 0.4][(round % 3) as usize];
        let go = |s: &mut Stage, seconds: f64| {
            let end = s.now + seconds;
            while s.now < end {
                // as the thread does it: the next step when it was asked for, or whenever the PC gets to it
                s.now = match s.next { Next::At(t) => t.max(s.now + slow), _ => s.now + slow }.min(end.max(s.now + slow));
                s.next = s.actor.step(s.now).unwrap();
            }
        };
        go(&mut s, if away { 100.0 } else { 1.0 });
        let mut said = vec![];
        for _ in 0..6 {
            let what = dice(11);
            said.push(what);
            match what {
                0 => s.mood(Mood::Listens),
                1 => { s.one.say(Say::Voice(0.6)); s.one.say(Say::Heard("Hey Dive.".into(), false)) }
                2 => { s.one.say(Say::Voice(0.0)); s.one.say(Say::Heard("Hey Dive.".into(), true)) }
                3 => s.mood(Mood::Thinks),
                4 => { s.mood(Mood::Works); s.cue("click", (100.0, 300.0, 180.0, 330.0), None) }
                5 => s.mood(Mood::Wrong),
                6 => s.mood(Mood::Done),
                7 => s.mood(Mood::Overhears),
                8 => { s.one.say(Say::Tuck(true)); s.next = Next::Frame; go(&mut s, 0.6); s.one.say(Say::Tuck(false)) }
                9 => s.one.say(Say::Moons(vec![("a".into(), Moon::Runs)])),
                _ => s.mood(Mood::Rest),
            }
            s.next = Next::Frame;
            go(&mut s, [0.0, 0.1, 0.5, 2.0][dice(4) as usize]);
        }
        s.one.say(Say::Voice(0.0));
        s.one.say(Say::Heard(String::new(), true));
        s.one.say(Say::Moons(vec![]));
        s.mood(Mood::Rest);
        s.next = Next::Frame;
        go(&mut s, 12.0);
        let b = s.actor.shape(s.now).bounds();
        assert!([b.0 - was.0, b.1 - was.1, b.2 - was.2, b.3 - was.3].iter().all(|d| d.abs() < 7.0), "round {round}, {said:?}: it is drawn at {b:?} instead of {was:?}, {}", s.what());
    }
}
