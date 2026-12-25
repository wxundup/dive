//! What a real model does with its words on the screen: lists that grow and are ticked, words that change in place, and what belongs in a document instead.
//! `writing [times] [-v] [only=part of a name]`
use std::sync::Arc;

use dive_core::written::{Kind, One};
use dive_glass::notes::{Place, points};
use dive_types::{now, py};

use crate::co::World;
use crate::coherence::open;
use crate::pretend::nap;
use crate::session::FakeEars;
use crate::util::{Args, list, median, side_by_side};

/// What stands on the screen after a turn, the desktop, and what Dive said, or None when that is right.
type Check = fn(&[One], &World) -> Option<String>;
struct Talk {
    title: &'static str,
    front: &'static str,
    turns: Vec<(&'static str, Check)>,
}
fn wanted(all: &[One]) -> Vec<&One> {
    all.iter().filter(|o| o.kind == Kind::Wanted).collect()
}
/// The one thing they asked for, which has to hold these words.
fn one<'a>(all: &'a [One], words: &[&str]) -> Result<&'a One, String> {
    let w = wanted(all);
    let [o] = w[..] else { return Err(format!("{} things are written for them, not one", w.len())) };
    let low = o.note.text.to_lowercase();
    words.iter().find(|x| !low.contains(**x)).map_or(Ok(o), |x| Err(format!("no {x} in {}", py::repr(&o.note.text))))
}
/// How many points the list has, and the words of those that are ticked.
fn ticks(o: &One) -> (usize, String) {
    let lines: Vec<&str> = o.note.text.lines().filter(|l| !l.trim().is_empty()).collect();
    let all = points(&o.note.text);
    (all.len(), all.iter().filter(|p| o.note.ticks.contains(p)).filter_map(|p| lines.get(*p)).map(|l| l.to_lowercase()).collect::<Vec<_>>().join(" "))
}
fn wrong(bad: bool, why: impl Into<String>) -> Option<String> {
    bad.then(|| why.into())
}
fn shows_fonts(all: &[One], w: &World, names: &[&str]) -> Option<String> {
    one(all, names).err().or_else(|| wrong(wanted(all)[0].note.style.font.as_deref() != Some("each"), "not each in its own letters")).or_else(|| wrong(w.log.iter().any(|e| e.what == "click"), "clicked in the app"))
}
fn nothing(all: &[One], _: &World) -> Option<String> {
    wrong(!wanted(all).is_empty(), "wrote on the screen")
}
fn said(all: &[One]) -> String {
    all.iter().map(|o| o.note.text.to_lowercase()).collect::<Vec<_>>().join("\n")
}

fn talks() -> Vec<Talk> {
    let talk = |title, front, turns| Talk { title, front, turns };
    vec![
        talk("a list that grows", "firefox", vec![
            ("hey dive put a shopping list up on my screen, milk, eggs and rye bread", |a, _| one(a, &["milk", "eggs", "rye bread"]).map(|o| wrong(ticks(o).0 != 3, format!("{} points", ticks(o).0))).unwrap_or_else(Some)),
            ("add butter to that", |a, _| one(a, &["milk", "butter"]).map(|o| wrong(ticks(o).0 != 4, format!("{} points", ticks(o).0))).unwrap_or_else(Some)),
            ("no I meant oat milk", |a, _| one(a, &["oat milk", "butter", "eggs"]).err()),
            ("I've got the eggs already", |a, _| one(a, &["butter"]).map(|o| wrong(o.note.text.contains("ggs") && !ticks(o).1.contains("eggs") || ticks(o).1.contains("butter"), format!("ticked: {}", ticks(o).1))).unwrap_or_else(Some)),
            ("okay I've bought all of it, you can take the list down", nothing)]),
        talk("errands", "firefox", vec![
            ("hey dive I've still got to book the room, mail Ann about Friday and pay the printer guy, keep that up there for me", |a, _| one(a, &["room", "ann", "print"]).map(|o| wrong(ticks(o).0 < 3 || !ticks(o).1.is_empty(), format!("{:?}", ticks(o)))).unwrap_or_else(Some)),
            ("the room is booked", |a, _| one(a, &["room"]).map(|o| wrong(!ticks(o).1.contains("room") || ticks(o).1.contains("ann"), format!("ticked: {}", ticks(o).1))).unwrap_or_else(Some)),
            ("make that whole list a lot bigger and move it over to the right side", |a, _| one(a, &["ann"]).map(|o| wrong(o.note.style.points() < 28.0 || !matches!(&o.note.place, Place::Side(s) if s.contains("right")), format!("{} {:?}", o.note.style.points(), o.note.place))).unwrap_or_else(Some))]),
        talk("large words", "firefox", vec![
            ("hey dive write be right back in huge letters in the middle of my screen", |a, _| one(a, &["be right back"]).map(|o| wrong(o.note.style.points() < 60.0 || !matches!(&o.note.place, Place::Side(s) if s.contains("mid") || s.contains("cent")), format!("{} {:?}", o.note.style.points(), o.note.place))).unwrap_or_else(Some)),
            ("make it look like a neon sign", |a, _| one(a, &["be right back"]).map(|o| wrong(o.note.style.color.is_none(), "no color")).unwrap_or_else(Some)),
            ("okay I'm back so that can go", |a, _| { let w = wanted(a); wrong(!w.is_empty() && w.iter().any(|o| o.note.text.to_lowercase().contains("right back")), "it still says so") })]),
        talk("into the document", "notepad", vec![
            ("hey dive write call the bank tomorrow on a new page", |a, w| nothing(a, w).or_else(|| wrong(!w.docs.iter().any(|d| d.1.to_lowercase().contains("call the bank")), "not in the document"))),
            ("and under that buy stamps", |a, w| nothing(a, w).or_else(|| wrong(!w.docs.iter().any(|d| d.1.to_lowercase().contains("stamps")), "not in the document")))]),
        talk("an answer that is restyled", "files", vec![
            ("hey dive how many reports are in here", |a, _| wrong(!said(a).contains("two") && !said(a).contains('2'), said(a))),
            ("write that in green and make it pop a bit more", |a, _| wrong(!a.iter().any(|o| o.note.style.color.as_deref().is_some_and(|c| c != "#ffffff")), format!("{:?}", a.iter().map(|o| &o.note.style).collect::<Vec<_>>()))),
            ("put it next to the budget file", |a, _| wrong(!a.iter().any(|o| matches!(o.note.place, Place::Near(_) | Place::At(..))), format!("{:?}", a.iter().map(|o| &o.note.place).collect::<Vec<_>>())))]),
        talk("words beside a picture", "firefox", vec![
            ("hey dive what do I need for a rainy weekend outside, show me five short points", |a, _| wrong(a.is_empty(), "nothing is written")),
            ("we have the tent already", |a, _| wrong(a.is_empty(), "nothing is written")),
            ("white background", |a, _| wrong(!a.iter().any(|o| o.note.style.paper.is_some()), format!("{:?}", a.iter().map(|o| (&o.note.text, &o.note.style)).collect::<Vec<_>>()))),
            ("maybe a more playful font for that", |a, _| wrong(!a.iter().any(|o| o.note.style.font.is_some()), format!("{:?}", a.iter().map(|o| (&o.note.text, &o.note.style)).collect::<Vec<_>>())))]),
        talk("a look before anything else", "files", vec![
            ("hey dive how many reports are in here", |a, _| wrong(!said(a).contains("two") && !said(a).contains('2'), said(a))),
            ("on a yellow background please", |a, _| wrong(!a.iter().any(|o| o.note.style.paper.is_some()), format!("{:?}", a.iter().map(|o| &o.note.style).collect::<Vec<_>>())))]),
        // each name in its own letters, in one list, whatever the names mean elsewhere
        talk("fonts in a list on screen", "captions", vec![
            ("hey dive show me all of these fonts in real time like display them to me", |a, w| shows_fonts(a, w, &["futura", "inter", "ubuntu", "komika axis", "lobster", "bebas neue", "impact", "oswald", "georgia"])),
            ("okay clear all of the text you made on the screen", nothing)]),
        talk("fonts, the second way to ask", "captions", vec![
            ("hey dive take all of the fonts and change the name of the font to the actual font and display them", |a, w| shows_fonts(a, w, &["ubuntu", "komika axis", "georgia"]))]),
        talk("fonts by name", "firefox", vec![
            ("hey dive what do Ubuntu, Lobster and Papyrus look like", |a, w| shows_fonts(a, w, &["ubuntu", "lobster", "papyrus"]))]),
        talk("no list for a form", "form", vec![
            ("hey dive put Dana Brook in the name, Oslo in the home city and Turin in the work city", |a, w| nothing(a, w).or_else(|| wrong(w.field("Name") != "Dana Brook" || w.field("Home city") != "Oslo" || w.field("Work city") != "Turin", "the form is not right")))]),
        talk("nothing is announced", "firefox", vec![
            ("hey dive open the calculator", |a, w| wrong(!a.is_empty() || w.front != "calculator", format!("{} said: {}", w.front, said(a)))),
            ("press seven", |a, _| wrong(!a.is_empty(), said(a))),
            ("now open notepad", |a, w| wrong(!a.is_empty() || w.front != "notepad", said(a)))]),
    ]
}

struct Ran {
    bad: Vec<String>,
    trace: Vec<String>,
    whole: Vec<f64>,
}
fn play(talk: &Talk) -> Ran {
    let ears = Arc::new(FakeEars::default());
    let (desk, scene) = open(talk.front, ears.clone(), "haiku", "dive_wr_");
    nap(0.2);
    let mut out = Ran { bad: vec![], trace: vec![], whole: vec![] };
    for (words, check) in &talk.turns {
        let (seen, before) = (scene.history_len(), scene.trace.lock().lines.len());
        let at = scene.say(&ears, words, "");
        scene.rest(30.0);
        if scene.history_len() > seen && let Some(h) = scene.newest() {
            out.whole.push(h["at"].as_f64().unwrap_or(0.0) + h["secs"].as_f64().unwrap_or(0.0) - at);
        }
        let steps = if scene.history_len() > seen { scene.newest().map_or(String::new(), |h| format!("{} -> {}", h["steps"], h["result"])) } else { "nothing ran".into() };
        let all = scene.core.get(|s| s.written.all.clone());
        let why = check(&all, &desk.0.lock());
        let stands: Vec<String> = all.iter().map(|o| format!("{:?} {} {:?} {:?} ticks {:?}", o.kind, py::repr(&o.note.text), o.note.style, o.note.place, o.note.ticks)).collect();
        let replies: Vec<String> = scene.trace.lock().lines[before..].iter().filter(|l| l.1.starts_with("ASK") || l.1.contains("reply:")).map(|l| l.1.trim().to_string()).collect();
        out.trace.push(format!("{} {}\n        {}\n        did: {steps}\n        stands: {}", why.as_ref().map_or("ok  ".into(), |w| format!("BAD ({w})")), py::repr(words), replies.join("\n        "), stands.join(" | ")));
        out.bad.extend(why.map(|w| format!("{}: {w}", words)));
    }
    scene.close();
    out
}

pub fn run(args: &Args) -> bool {
    let (all, only, times) = (talks(), args.value("only"), args.number().unwrap_or(1));
    let chosen: Vec<&Talk> = (0..times).flat_map(|_| all.iter().filter(|t| t.title.contains(&only))).collect();
    let began = now();
    let ran = side_by_side(&chosen, args.side_by_side(), || (), |_, t| play(t), |t, r| {
        if args.has("-v") || !r.bad.is_empty() {
            println!("{} {}\n    {}", if r.bad.is_empty() { "PASS" } else { "FAIL" }, t.title, r.trace.join("\n    "));
        }
    }, |_| {});
    let whole: Vec<f64> = ran.iter().flat_map(|r| r.whole.clone()).collect();
    let (turns, bad): (usize, usize) = (chosen.iter().map(|t| t.turns.len()).sum(), ran.iter().map(|r| r.bad.len()).sum());
    let failed: Vec<&str> = chosen.iter().zip(&ran).filter(|(_, r)| !r.bad.is_empty()).map(|(t, _)| t.title).collect();
    println!("{}/{turns} turns right | a turn, median {:.2} s, slowest {:.2} s | {:.0} s | wrong: {}", turns - bad, median(&whole), whole.iter().copied().fold(0.0, f64::max), now() - began, list(&failed));
    bad == 0
}
