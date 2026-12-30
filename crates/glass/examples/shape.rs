//! Films the shape without a window, on a made-up screen: cargo run -p dive-glass --example shape -- <folder> [scene] [pictures a second]
//! Scenes: film (the story of docs/look/dive-loop.html), moods, things, asks, and states, which saves only the part around the dot for docs/media/make.py.
use std::path::Path;
use std::sync::Arc;

use dive_glass::cues::{Cue, marks};
use dive_glass::form::{out, span};
use dive_glass::glass::{Glass, Mark, Show, World};
use dive_glass::notes::{Do, Note, Place, Style};
use dive_glass::one::{Mood, Moon, One, Say};
use dive_glass::surface::{Color, Paint, Plate, REGULAR, Result, SEMIBOLD};
use dive_types::{Area, Picture, json};
use parking_lot::Mutex;

const W: usize = 1920;
const H: usize = 1080;
/// The film at the time of the page: 780 units are the height of the screen, and 800, 405 is its middle.
const Z: f64 = 1080.0 / 780.0;
fn on(x: f64, y: f64) -> (f64, f64) { ((x - 800.0) * Z + 960.0, (y - 405.0) * Z + 540.0) }
fn at(a: (f64, f64, f64, f64)) -> (f64, f64, f64, f64) { let (p, q) = (on(a.0, a.1), on(a.2, a.3)); (p.0, p.1, q.0, q.1) }
const INK: Color = Color(0x0b, 0x26, 0x30, 255);
const WHITE: Color = Color(255, 255, 255, 255);

/// The train page of the film, as it looks t seconds after it came.
fn page(p: &Paint, t: f64, did: &[(f64, &str)]) -> Result<()> {
    let at = |k: &str| did.iter().find(|d| d.1 == k).map(|d| d.0);
    let up = span(t, 0.0, 0.9, out);
    let down = at("closed").map_or(0.0, |c| span(t, c, 0.7, |k| k.powi(3)));
    if up <= 0.0 || down >= 1.0 { return Ok(()) }
    let o = on(0.0, 0.0);
    p.within(o.0, o.1 + ((1.0 - up) * 900.0 + down * 950.0) * Z, Z, 1.0, |p| {
        let word = |s: &str, x: f64, y: f64, px: f64, c: Color, w: u32, side: f64| -> Result<()> { let f = p.tools.face(px, w, false)?; let long = p.tools.wide(&f, s); p.write(&f, s, x - long * side, y, c) };
        let edge = Color(0xbc, 0xcb, 0xd0, 255);
        let boxed = |x: f64, y: f64, w: f64, h: f64, fill: Color, pen: Option<(Color, f64)>| p.rounded((x, y, x + w, y + h), 9.0, Some(fill), pen);
        for i in 0..12 { p.rounded((300.0 - i as f64 * 3.0, 112.0 - i as f64 * 3.0, 1300.0 + i as f64 * 3.0, 722.0 + i as f64 * 3.0), 14.0 + i as f64 * 3.0, Some(Color(3, 18, 24, 9)), None)? }
        p.rounded((300.0, 90.0, 1300.0, 700.0), 14.0, Some(WHITE), None)?;
        word("Trains", 340.0, 138.0, 24.0, INK, SEMIBOLD, 0.0)?;
        let typed = at("type").map_or(0.0, |s| span(t, s + 0.2, 0.5, |k| k));
        boxed(340.0, 178.0, 220.0, 56.0, WHITE, Some((edge, 1.5)))?;
        word("Lisbon", 358.0, 213.0, 26.0, INK, SEMIBOLD, 0.0)?;
        let on = at("type").is_some() && at("Thu").is_none();
        boxed(580.0, 178.0, 220.0, 56.0, WHITE, Some(if on { (INK, 3.0) } else { (edge, 1.5) }))?;
        if typed > 0.0 { word(&"Porto"[..(typed * 5.0).ceil() as usize], 598.0, 213.0, 26.0, INK, SEMIBOLD, 0.0)? } else { word("To", 598.0, 213.0, 26.0, Color(0x5d, 0x73, 0x7b, 255), REGULAR, 0.0)? }
        for (i, d) in ["Wed", "Thu", "Fri"].iter().enumerate() {
            let on = if at("Thu").is_none() { i == 0 } else { i == 1 };
            boxed(822.0 + i as f64 * 90.0, 178.0, 80.0, 56.0, if on { INK } else { WHITE }, (!on).then_some((edge, 1.5)))?;
            word(d, 862.0 + i as f64 * 90.0, 214.0, 22.0, if on { WHITE } else { INK }, SEMIBOLD, 0.5)?;
        }
        boxed(1110.0, 178.0, 150.0, 56.0, INK, None)?;
        word("Search", 1185.0, 214.0, 22.0, WHITE, SEMIBOLD, 0.5)?;
        let Some(s) = at("Search") else { return word("Pick a day and search", 340.0, 312.0, 24.0, Color(0x5d, 0x73, 0x7b, 255), REGULAR, 0.0) };
        for (i, (a, b, d, price)) in [("07:30", "10:40", "3 h 10 min", "€31.90"), ("09:10", "12:10", "3 h", "€24.50"), ("10:30", "13:45", "3 h 15 min", "€33.10")].iter().enumerate() {
            let k = span(t, s + 0.15 + i as f64 * 0.09, 0.45, out);
            let y = 268.0 + i as f64 * 104.0;
            let on = i == 1 && at("row").is_some();
            p.within(0.0, (1.0 - k) * 22.0, 1.0, k, |p| {
                p.rounded((340.0, y, 1260.0, y + 92.0), 9.0, Some(if on { Color(0xff, 0xe9, 0xe1, 255) } else { WHITE }), Some(if on { (INK, 2.5) } else { (Color(0xd5, 0xdf, 0xe2, 255), 1.5) }))?;
                word(a, 364.0, y + 57.0, 32.0, INK, SEMIBOLD, 0.0)?;
                word(&format!("to {b}"), 464.0, y + 56.0, 24.0, Color(0x48, 0x60, 0x6a, 255), REGULAR, 0.0)?;
                word(&format!("Direct, {d}"), 640.0, y + 56.0, 24.0, Color(0x48, 0x60, 0x6a, 255), REGULAR, 0.0)?;
                word(price, 1236.0, y + 57.0, 30.0, INK, SEMIBOLD, 1.0)
            })?;
        }
        if let Some(r) = at("row") {
            let k = span(t, r + 0.15, 0.35, out);
            p.within(0.0, (1.0 - k) * 16.0, 1.0, k, |p| { p.rounded((1060.0, 608.0, 1260.0, 672.0), 9.0, Some(INK), None)?; word(if at("buy").is_some() { "Bought" } else { "Buy ticket" }, 1160.0, 648.0, 22.0, WHITE, SEMIBOLD, 0.5) })?;
        }
        Ok(())
    })
}

#[allow(clippy::large_enum_variant)]
enum What { Say(Say), Marks(Vec<Mark>), Wipe, Page(&'static str), Back(&'static str) }
fn cue(k: &str, area: (f64, f64, f64, f64)) -> Cue { let area = at(area); Cue { k: k.into(), area: Some(area), x: (area.0 + area.2) / 2.0, y: (area.1 + area.3) / 2.0, ..Default::default() } }
fn say(id: u64, text: &str) -> What { What::Say(Say::Note(Do::Write(Note { id, text: text.into(), ..Default::default() }))) }
fn mood(m: Mood) -> What { What::Say(Say::Mood(m)) }
fn heard(from: f64, to: f64, text: &'static str) -> Vec<(f64, What)> {
    let words: Vec<&str> = text.split(' ').collect();
    let n = words.len();
    let mut out: Vec<(f64, What)> = (0..n).map(|i| (from + (to - from) * i as f64 / n as f64, What::Say(Say::Heard(words[..=i].join(" "), false)))).collect();
    out.push((from, mood(Mood::Listens)));
    out.push((to, What::Say(Say::Heard(text.into(), true))));
    out.push((to, mood(Mood::Thinks)));
    let mut t = from;
    while t < to { out.push((t, What::Say(Say::Voice(0.5 + 0.3 * (t * 21.0).sin() + 0.2 * (t * 34.0 + 1.0).sin())))); t += 0.03 }
    out.push((to, What::Say(Say::Voice(0.0))));
    out
}
fn show(title: &str, views: dive_types::Value) -> What { What::Say(Say::Show(Some((title.into(), views.as_array().cloned().unwrap_or_default())))) }

/// The moods of the scene "states", each for this many seconds, from the resting dot and back to it.
const STATES: [Mood; 8] = [Mood::Rest, Mood::Listens, Mood::Thinks, Mood::Works, Mood::Asks, Mood::Done, Mood::Wrong, Mood::Sleeps];
const SLOT: f64 = 6.0;

fn story(scene: &str) -> (Vec<(f64, What)>, f64) {
    let mut s: Vec<(f64, What)> = vec![];
    match scene {
        "film" => {
            s.push((0.0, What::Back("teal")));
            s.extend(heard(1.0, 3.3, "Hey Dive, what’s the weather in Porto this week?"));
            s.push((3.85, mood(Mood::Rest)));
            s.push((3.85, show("High each day in Porto, °C", json!([{"kind": "icon", "name": "sun"}, {"kind": "icon", "name": "rain"}, {"kind": "bars", "mark": "Thu", "items": [["Mon", 24], ["Tue", 25], ["Wed", 26], ["Thu", 27], ["Fri", 25], ["Sat", 17], ["Sun", 16]]}]))));
            s.push((3.86, What::Say(Say::Note(Do::Write(Note { id: 1, text: "Sunny until Friday.".into(), place: Place::Under, ..Default::default() })))));
            s.extend(heard(13.1, 14.95, "Thursday looks good. Find me a train."));
            s.push((15.1, What::Say(Say::Show(None))));
            s.push((15.2, mood(Mood::Works)));
            s.push((15.6, What::Page("up")));
            let c = |t: f64, c: Cue| (t, What::Say(Say::Cue(c)));
            let (field, thu, search, buy, row) = ((580.0, 178.0, 800.0, 234.0), (912.0, 178.0, 992.0, 234.0), (1110.0, 178.0, 1260.0, 234.0), (1060.0, 608.0, 1260.0, 672.0), (340.0, 372.0, 1260.0, 464.0));
            s.push(c(16.5, cue("aim", field)));
            s.push(c(17.3, cue("click", field)));
            s.push((17.65, What::Page("type")));
            s.push(c(17.65, Cue { words: Some("Porto".into()), ..cue("type", field) }));
            s.push(c(19.1, cue("aim", thu)));
            s.push(c(19.8, cue("click", thu)));
            s.push((19.85, What::Page("Thu")));
            s.push(c(20.0, cue("aim", search)));
            s.push(c(20.7, cue("click", search)));
            s.push((20.75, What::Page("Search")));
            s.push((21.7, What::Marks(vec![Mark { shape: "circle".into(), area: Some(at((1141.0, 405.0, 1236.0, 435.0))), ..Default::default() }])));
            s.extend(heard(24.5, 25.5, "Yes, that one."));
            s.push((25.75, mood(Mood::Works)));
            s.push((25.8, What::Wipe));
            s.push(c(26.35, Cue { x: on(925.0, 420.0).0, y: on(925.0, 420.0).1, ..cue("aim", row) }));
            s.push(c(27.0, Cue { x: on(925.0, 420.0).0, y: on(925.0, 420.0).1, ..cue("click", row) }));
            s.push((27.05, What::Page("row")));
            s.push((27.4, mood(Mood::Asks)));
            s.push(c(27.4, Cue { words: Some("Buy it for €24.50?".into()), ..cue("ask", buy) }));
            s.push((30.3, What::Say(Say::Heard("Go".into(), false))));
            s.push((30.6, What::Say(Say::Heard("Go ahead.".into(), false))));
            s.push((31.0, What::Say(Say::Heard("Go ahead.".into(), true))));
            s.push((31.1, mood(Mood::Works)));
            s.push(c(31.1, cue("clear", buy)));
            s.push(c(31.4, cue("aim", buy)));
            s.push(c(32.0, cue("click", buy)));
            s.push((32.05, What::Page("buy")));
            s.push((32.45, What::Page("closed")));
            s.push((32.5, mood(Mood::Done)));
            s.push((34.0, show("", json!([{"kind": "clock", "from": "07:50", "to": "09:10"}, {"kind": "map", "way": [[38.71, -9.14], [38.95, -8.99], [39.24, -8.69], [39.46, -8.47], [39.69, -8.5], [39.92, -8.63], [40.21, -8.43], [40.45, -8.47], [40.64, -8.65], [40.86, -8.63], [41.15, -8.61]], "stops": [["Lisbon", 38.71, -9.14, "09:10"], ["Coimbra", 40.21, -8.43, "10:50"], ["Aveiro", 40.64, -8.65, "11:20"], ["Porto", 41.15, -8.61, "12:10"]]}]))));
            s.push((40.1, What::Say(Say::Show(None))));
            s.push((40.1, mood(Mood::Rest)));
            s.push((40.1, say(2, "You leave Thursday at 09:10.")));
            s.push((44.0, What::Say(Say::Note(Do::Off(2)))));
            (s, 47.5)
        }
        // what `dive-live facts out=<file>` has kept, as Dive shows it
        cards if cards.starts_with("cards:") => {
            s.push((0.0, What::Back("teal")));
            let all: dive_types::Value = serde_json::from_str(&std::fs::read_to_string(&cards[6..]).expect("the file with the cards")).expect("cards");
            let mut t = 0.3;
            for (i, c) in all.as_array().into_iter().flatten().map(|c| &c["card"]).enumerate() {
                let (text, title) = (c["text"].as_str().unwrap_or(""), c["title"].as_str().unwrap_or(""));
                let views = c["views"].as_array().cloned().unwrap_or_else(|| if c["view"].is_null() { vec![] } else { vec![c["view"].clone()] });
                s.push((t, show(title, json!(views))));
                s.push((t, What::Say(Say::Note(Do::Write(Note { id: 100 + i as u64, text: text.into(), place: Place::Under, ..Default::default() })))));
                t += 3.6 * views.len().max(1) as f64 + 1.0;
                s.push((t - 0.4, What::Say(Say::Note(Do::Off(100 + i as u64)))));
            }
            (s, t)
        }
        "facts" => {
            s.push((0.0, What::Back("teal")));
            let mut t = 0.3;
            let sky = |n: &str| json!([{"kind": "icon", "name": n}]);
            for n in ["cloud", "cloud-sun", "cloud-moon", "moon", "cloud-fog", "cloud-snow", "cloud-lightning", "wind"] { s.push((t, show("", sky(n)))); t += 1.6 }
            for (title, v) in [
                ("Porto this week", json!([{"kind": "days", "unit": "°", "mark": "Thu", "items": [["Tue", 9, 14, "cloud-rain"], ["Wed", 8, 15, "cloud-sun"], ["Thu", 7, 18, "sun"], ["Fri", 10, 16, "cloud"], ["Sat", 11, 14, "cloud-rain"], ["Sun", 6, 12, "cloud-lightning"], ["Mon", 3, 9, "cloud-snow"]]}])),
                ("Porto today", json!([{"kind": "line", "unit": "°", "items": [["09:00", 8, "cloud-fog"], ["11:00", 11, "cloud"], ["13:00", 14, "cloud-sun"], ["15:00", 15, "sun"], ["17:00", 13, "sun"], ["19:00", 10, "moon"], ["21:00", 9, "cloud-moon"]]}])),
                ("Bitcoin", json!([{"kind": "number", "value": 87432.5, "unit": "$", "change": 2.4, "note": "since yesterday"}])),
                ("Lisbon", json!([{"kind": "number", "value": 14, "unit": "°C", "note": "feels like 12 °C"}])),
                ("Last night", json!([{"kind": "score", "sides": [["Benfica", 2], ["Porto", 1]], "note": "after extra time"}])),
                ("", json!([{"kind": "score", "sides": [["Arsenal", 1], ["Chelsea", 1]]}])),
            ] { s.push((t, show(title, v))); t += 4.0 }
            (s, t)
        }
        "moods" => {
            s.push((0.0, What::Back("white")));
            s.extend(heard(1.0, 2.6, "What do I have to do today?"));
            s.push((3.6, mood(Mood::Rest)));
            s.push((3.6, say(1, "Two things are left:\n- Call the dentist before noon\n- Send Mira the photos of the lamp")));
            s.push((7.0, What::Say(Say::Note(Do::Write(Note { id: 1, text: "Two things are left:\n- Call the dentist before noon\n- Send Mira the photos of the lamp".into(), ticks: vec![1], ..Default::default() })))));
            s.push((8.0, What::Say(Say::Note(Do::Write(Note { id: 1, text: "Two things are left:\n- Call the dentist before noon\n- Send Mira the photos of the lamp".into(), ticks: vec![1], style: Style { size: Some(60.0), ..Default::default() }, ..Default::default() })))));
            s.push((9.5, What::Say(Say::Note(Do::Write(Note { id: 1, text: "Two things are left:\n- Call the dentist before noon\n- Send Mira the photos of the lamp".into(), ticks: vec![1], style: Style { size: Some(60.0), color: Some("green".into()), ..Default::default() }, ..Default::default() })))));
            s.push((13.0, What::Say(Say::Note(Do::Off(1)))));
            s.push((14.0, mood(Mood::Works)));
            s.push((17.0, mood(Mood::Done)));
            s.push((20.0, mood(Mood::Thinks)));
            s.push((21.0, mood(Mood::Wrong)));
            s.push((21.0, say(2, "The printer is switched off.")));
            s.push((26.0, What::Say(Say::Note(Do::Off(2)))));
            s.push((27.0, mood(Mood::Sleeps)));
            s.push((31.0, What::Say(Say::Moons(vec![("a".into(), Moon::Runs), ("b".into(), Moon::Runs)]))));
            (s, 34.0)
        }
        "states" => {
            s.push((0.0, What::Back("white")));
            for (i, m) in STATES.into_iter().enumerate() {
                let t = i as f64 * SLOT;
                if m == Mood::Done { s.push((t + 0.4, mood(Mood::Works))) }
                s.push((t + if m == Mood::Done { 1.8 } else { 0.4 }, mood(m)));
                if m == Mood::Listens { s.extend((0..90).map(|n| { let v = n as f64 * 0.03; (t + 0.4 + v, What::Say(Say::Voice((0.5 + 0.3 * (v * 21.0).sin() + 0.2 * (v * 34.0 + 1.0).sin()) * (v / 0.3).min(1.0) * ((2.7 - v) / 0.3).min(1.0)))) })) }
                s.push((t + if m == Mood::Asks { 4.6 } else { 3.2 }, mood(Mood::Rest))); // it turns yellow by itself only when no question came with it
            }
            (s, STATES.len() as f64 * SLOT)
        }
        "asks" => {
            s.push((0.0, What::Back("teal")));
            s.push((0.1, What::Page("up")));
            s.push((0.1, What::Say(Say::Answers(true))));
            for (i, (area, words)) in [((1110.0, 178.0, 1260.0, 234.0), "Search for a train to Porto on Thursday?"), ((340.0, 178.0, 560.0, 234.0), "Leave this empty?"), ((912.0, 640.0, 992.0, 690.0), "Send it to everybody in the list?")].into_iter().enumerate() {
                let t = 1.5 + i as f64 * 5.0;
                s.push((t, mood(Mood::Asks)));
                s.push((t, What::Say(Say::Cue(Cue { words: Some(words.into()), ..cue("ask", area) }))));
                s.push((t + 4.0, What::Say(Say::Cue(cue("clear", area)))));
                s.push((t + 4.0, mood(Mood::Works)));
            }
            (s, 17.0)
        }
        _ => {
            s.push((0.0, What::Back("white")));
            let all = [json!({"kind": "icon", "name": "umbrella"}), json!({"kind": "icon", "name": "cat"}), json!({"kind": "part", "value": 72}), json!({"kind": "line", "unit": "h", "items": [["Mon", 6], ["Tue", 9], ["Wed", 7.5], ["Thu", 4], ["Fri", 8]]}),
                json!({"kind": "steps", "items": ["Unplug the router and wait ten seconds", "Plug it in again", "Wait until the light is steady, which takes about two minutes"]}), json!({"kind": "table", "columns": ["Train", "Leaves", "Price"], "rows": [["Direct", "09:10", "€24.50"], ["Via Coimbra", "10:30", "€33.10"]]}),
                json!({"kind": "flow", "nodes": [{"text": "In stock?", "shape": "diamond"}, "Send it", "Tell them"], "links": [[0, 1, "yes"], [0, 2, "no"]]})];
            for (i, v) in all.iter().enumerate() {
                let t = 0.5 + i as f64 * 4.5;
                s.push((t, show("How it looks", json!([v]))));
                s.push((t + 0.01, What::Say(Say::Note(Do::Write(Note { id: 10 + i as u64, text: "A sentence that goes with the picture and stays below it.".into(), place: Place::Under, ..Default::default() })))));
                s.push((t + 4.2, What::Say(Say::Show(None))));
            }
            let end = 0.5 + all.len() as f64 * 4.5 + 1.0;
            (s, end)
        }
    }
}

fn back(kind: &str) -> Picture {
    let mut p = Picture::new(W, H);
    let c: [u8; 3] = match kind { "teal" => [0x0c, 0x34, 0x40], "gray" => [128, 128, 128], _ => [255, 255, 255] };
    p.rgb.chunks_exact_mut(3).for_each(|x| x.copy_from_slice(&c));
    p
}
fn main() -> std::result::Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (folder, scene) = (args.first().cloned().unwrap_or("shape".into()), args.get(1).cloned().unwrap_or("film".into()));
    let fps: f64 = args.get(2).and_then(|f| f.parse().ok()).unwrap_or(10.0);
    std::fs::create_dir_all(&folder)?;
    for f in std::fs::read_dir(&folder)?.flatten().filter(|f| f.path().extension().is_some_and(|e| e == "png")) { std::fs::remove_file(f.path())? }
    let screen = Arc::new(Mutex::new(back("white")));
    let grab = screen.clone();
    let part = move |a: Area| {
        let p = grab.lock();
        let mut out = Picture::new((a.2 - a.0).max(1) as usize, (a.3 - a.1).max(1) as usize);
        for y in 0..out.h { for x in 0..out.w { let c = p.at((a.0 as usize + x).min(p.w - 1), (a.1 as usize + y).min(p.h - 1)); let i = (y * out.w + x) * 3; out.rgb[i..i + 3].copy_from_slice(&c) } }
        out
    };
    let world = Arc::new(World { screens: Box::new(|| vec![(0, 0, W as i32, H as i32)]), scale: Box::new(|_| 1.0), mouse: Box::new(|| (5, 5, false)), touched: Box::new({ let n = std::sync::atomic::AtomicU32::new(0); move || n.fetch_add(1, std::sync::atomic::Ordering::Relaxed) }), time: Box::new(|| 550.0), ..World::new(part, |_, _| Ok(vec![])) });
    let glass = Glass::unseen(world.clone(), false);
    let (one, mut actor) = One::unseen(world, &glass)?;
    if scene == "film" || scene == "states" { one.say(Say::Home(Some((960.0, 540.0)), Some((0.5, 0.5)))) }
    let (mut story, end) = story(&scene);
    story.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut story = std::collections::VecDeque::from(story);
    let (mut t, mut n, mut came, mut did): (f64, usize, Option<f64>, Vec<(f64, &'static str)>) = (0.0, 0, None, vec![]);
    let (mut base, mut paper) = (back("white"), false);
    let start = 1000.0;
    let (mut spent, mut was) = (0.0f64, "");
    while t < end {
        while story.front().is_some_and(|s| s.0 <= t) {
            match story.pop_front().map(|s| s.1) {
                Some(What::Say(s)) => one.say(s),
                Some(What::Marks(m)) => marks(&glass, &one, Show { marks: m, ..Default::default() }),
                Some(What::Wipe) => glass.wipe(),
                Some(What::Page("up")) => { came = Some(t); paper = true }
                Some(What::Page(k)) => if let Some(c) = came { did.push((t - c, k)); paper = true },
                Some(What::Back(k)) => { base = back(k); *screen.lock() = back(k) }
                None => {}
            }
        }
        // what is on the screen below Dive, as it would photograph it
        if paper && (n.is_multiple_of(6)) && let Some(c) = came {
            let plate = Plate::new(&base)?;
            plate.draw(0.0, 0.0, |p| page(p, t - c, &did))?;
            *screen.lock() = plate.picture();
        }
        glass.advance(1.0 / 60.0);
        let begun = std::time::Instant::now();
        actor.step(start + t)?;
        spent = spent.max(begun.elapsed().as_secs_f64());
        if actor.now(t).0 != was { was = actor.now(t).0; print!("{t:.2} {was}  ") }
        let every = (60.0 / fps).round() as usize;
        if n.is_multiple_of(every) {
            let plate = Plate::new(&base)?;
            plate.draw(0.0, 0.0, |p| {
                if let Some(c) = came { page(p, t - c, &did)? }
                for m in glass.marks().iter().filter(|m| m.seen > 0.0 && !m.held) { p.within(m.dx, m.dy, 1.0, m.seen, |p| dive_glass::glass::draw(p, &m.look, dive_glass::glass::ease((dive_glass::surface::clock() - m.born) / m.takes), m.k))? }
                actor.paint(p, start + t)
            })?;
            let mut p = plate.picture();
            if scene == "states" {
                let (l, t, w, h) = (780, 390, 360, 300);
                let mut part = Picture::new(w, h);
                for y in 0..h { part.rgb[y * w * 3..(y + 1) * w * 3].copy_from_slice(&p.rgb[((t + y) * p.w + l) * 3..][..w * 3]) }
                p = part;
            }
            image::RgbImage::from_raw(p.w as u32, p.h as u32, p.rgb).ok_or("size")?.save(Path::new(&folder).join(format!("{:04}.png", n / every)))?;
        }
        n += 1;
        t = n as f64 / 60.0;
    }
    println!("\n{} pictures, the longest step took {:.1} ms", n / (60.0 / fps).round() as usize, spent * 1000.0);
        Ok(())
}
