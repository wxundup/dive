//! The `talk` half of the suite `listening`: whole conversations in which something is taken back or changed, on the desktop of `coherence`.
//! "~" a new breath. "+" said while the task runs. "|": the first step has time to run before the rest is said.
use std::sync::Arc;

use dive_types::{now, re};

use crate::co::World;
use crate::coherence::{Traced, open, trace_lines};
use crate::pretend::nap;
use crate::session::{FakeEars, Scene, upper_first};
use crate::util::{Args, list, side_by_side};

type Good = fn(&World) -> bool;
struct Case {
    title: &'static str,
    front: &'static str,
    turns: &'static [&'static str],
    good: Good,
}
fn case(title: &'static str, front: &'static str, turns: &'static [&'static str], good: Good) -> Case {
    Case { title, front, turns, good }
}

fn found(pattern: &str, text: &str) -> bool {
    dive_types::Re::new(pattern).is_ok_and(|r| r.is_match(text).unwrap_or(false))
}
fn clicked(w: &World, n: &str) -> bool {
    w.clicked().contains(&n)
}
fn said(w: &World) -> String {
    format!("{} {}", w.typed(), w.field("msg")).to_lowercase()
}
fn sent(w: &World) -> bool {
    w.has("key", "enter")
}
fn untouched(w: &World) -> bool {
    !w.log.iter().any(|x| ["type", "url", "open"].contains(&x.what)) && w.clicked().is_empty() && w.typed().is_empty() && w.recipes()
}

fn cases() -> Vec<Case> {
    const THREE: &str = "hey dive put Sam Okoro in the name and Oslo in the home city and Bergen in the work city";
    vec![
        case("before: called off", "firefox", &["hey dive open the calculator, actually never mind."], untouched),
        case("before: called off a long one", "discord", &["hey dive open the chat with mira and write I'm running late, you know what, don't do that."], |w| said(w).trim().is_empty() && w.clicked().is_empty()),
        case("before: something else instead", "firefox", &["hey dive open the calculator, no wait, open notepad instead."], |w| w.front == "notepad" && !w.opened("calculator")),
        case("before: a detail", "form", &["hey dive put Lisbon in the home city, sorry, Porto."], |w| w.field("Home city") == "Porto"),
        case("before: only the last part", "form", &["hey dive set the home city to Rome and the work city to Milan, actually forget the work city."], |w| w.field("Home city") == "Rome" && w.field("Work city").is_empty()),
        case("before: without punctuation", "files", &["hey dive um open the budget uh no scratch that open the team picture"], |w| clicked(w, "team.jpg") && !clicked(w, "budget.xlsx")),
        case("after step: the text is off", "firefox", &["hey dive open the calculator, and then write hello | on a new page in notepad, no, scratch that."], |w| w.typed().is_empty() && w.recipes()),
        case("after step: a detail", "form", &["hey dive put Oslo in the home city, and then put Bergen | in the work city, no wait, Turin."], |w| (w.field("Home city"), w.field("Work city")) == ("Oslo", "Turin")),
        case("after step: not that one", "form", &["hey dive put Sam Okoro in the name, and then turn on | the newsletter, actually never mind the newsletter."], |w| w.field("Name") == "Sam Okoro" && !clicked(w, "Newsletter")),
        case("twice: a detail", "form", &["hey dive set the home city to Porto, no, Lisbon, no wait, Braga."], |w| w.field("Home city") == "Braga"),
        case("twice: the words", "firefox", &["hey dive open notepad and on a new page write apples, sorry, bananas, no actually cherries."], |w| found(r"^cherries\W*$", w.typed().trim()) && w.recipes()),
        case("twice: then nothing", "files", &["hey dive open the budget, no, the team picture, no, you know what, forget it."], |w| w.clicked().is_empty()),
        case("new breath: scratch that", "form", &["hey dive set the work city to Bergen", "~scratch that"], |w| w.field("Work city").is_empty()),
        case("new breath: never mind", "notepad", &["hey dive on a new page write see you on friday", "~actually never mind"], |w| !w.typed().contains("friday") && w.recipes()),
        case("new breath: by name", "form", &["hey dive set the home city to Porto", "hey dive forget what I said"], |w| w.field("Home city").is_empty()),
        case("new breath: instead", "form", &["hey dive set the home city to Porto", "~wait no, put that in the work city instead"], |w| w.field("Work city") == "Porto" && w.field("Home city").is_empty()),
        case("during: scratch that", "form", &[THREE, "+scratch that"], |w| w.field("Work city").is_empty()),
        case("during: leave one out", "form", &[THREE, "+actually leave the work city alone"], |w| w.field("Name") == "Sam Okoro" && w.field("Home city") == "Oslo" && w.field("Work city").is_empty()),
        case("dictated: the gap", "notepad", &["hey dive on a new page write never mind the gap"], |w| found(r"never ?mind the gap", &w.typed()) && w.recipes()),
        case("dictated: a message", "discord", &["hey dive in the chat with mira type scratch that, we are on for saturday, but don't send it."], |w| re!(r"(?i)scratch that.*on for saturday").is_match(w.field("msg")).unwrap_or(false) && !sent(w)),
        case("dictated: found them", "notepad", &["hey dive start a new page and write actually never mind, I found my keys"], |w| found(r"never ?mind,? i found my keys", &w.typed()) && w.recipes()),
        case("dictated: a title", "firefox", &["hey dive search google for the song called forget what I said"], |w| w.urls().contains("forget what i said")),
        case("dictated: then taken back", "notepad", &["hey dive on a new page write wait for me, no, scratch that."], |w| !w.typed().contains("wait for me") && w.recipes()),
    ]
}

/// As the recogniser gives it: words as they come, a pause, then the sentence. Returns whether a step had run before the rest was said.
fn hear(scene: &Scene, desk: &crate::co::Desk, text: &str) -> bool {
    let head: Vec<&str> = if text.contains('|') { text.split('|').next().unwrap_or("").split_whitespace().collect() } else { vec![] };
    let text = upper_first(&text.replace('|', " ").split_whitespace().collect::<Vec<_>>().join(" "));
    let sentence: Vec<&str> = text.split_whitespace().collect();
    scene.look();
    let before = desk.0.lock().log.len();
    let mut ran = false;
    let part = |i: usize| scene.core.on_partial(&sentence[..i.min(sentence.len())].join(" "), false);
    if !head.is_empty() {
        for i in (1..head.len()).step_by(2).chain([head.len()]) {
            part(i);
        }
        let end = now() + 8.0;
        while desk.0.lock().log.len() <= before && now() < end {
            nap(0.02);
        }
        ran = desk.0.lock().log.len() > before;
    }
    for i in (head.len() + 1..=sentence.len()).step_by(3) {
        part(i);
    }
    scene.core.on_partial(&text, false);
    scene.core.on_pause(&text, false);
    nap(0.35);
    scene.core.on_heard(&text, false);
    ran
}

struct Ran {
    won: bool,
    ran: Option<bool>,
    trace: Vec<Traced>,
}

fn run_case(case: &Case) -> Ran {
    let (desk, scene) = open(case.front, Arc::new(FakeEars::default()), "haiku", "dive_li_");
    nap(0.2);
    desk.0.lock().slow = if case.turns.iter().any(|t| t.starts_with('+')) { 0.5 } else { 0.0 };
    let (mut trace, mut ran) = (vec![], None);
    for (k, t) in case.turns.iter().enumerate() {
        let t = t.trim_start_matches(['~', '+']);
        let (before, seen) = (desk.0.lock().log.len(), scene.history_len());
        let r = hear(&scene, &desk, t);
        if t.contains('|') {
            ran = Some(r);
        }
        if case.turns.get(k + 1).is_some_and(|n| n.starts_with('+')) {
            let end = now() + 20.0;
            while desk.0.lock().log.len() <= before && now() < end {
                nap(0.01);
            }
        } else {
            scene.rest(25.0);
        }
        let result = (scene.history_len() > seen).then(|| scene.newest()).flatten().map(|h| h["result"].as_str().unwrap_or("").to_string());
        trace.push((t.to_string(), desk.0.lock().log[before..].to_vec(), result));
    }
    scene.rest(25.0);
    let won = (case.good)(&desk.0.lock());
    scene.close();
    Ran { won, ran, trace }
}

pub fn run(args: &Args) -> bool {
    let only = args.value("only");
    let (i, of) = args.part().unwrap_or((1, 1));
    let all = cases();
    let chosen: Vec<&Case> = all.iter().filter(|c| c.title.contains(&only)).enumerate().filter(|(k, _)| k % of == i - 1).map(|x| x.1).collect();
    let verbose = args.has("-v");
    println!("== talk, .");
    let began = now();
    let ran = side_by_side(&chosen, args.side_by_side(), || (), |_, c| run_case(c), |c, r| {
        let note = match r.ran {
            None => "",
            Some(true) => " [the first step had run]",
            Some(false) => " [nothing ran before the end]",
        };
        let trace = if r.won && !verbose { String::new() } else { format!("|{}", trace_lines(&r.trace)) };
        println!("{} {}{note} {trace}", if r.won { "PASS" } else { "FAIL" }, c.title);
    }, |_| {});
    println!("-- talk took {:.0} s", now() - began);
    let groups: Vec<&str> = chosen.iter().map(|c| c.title.split(':').next().unwrap_or("")).fold(vec![], |mut g, n| {
        if !g.contains(&n) {
            g.push(n);
        }
        g
    });
    for group in groups {
        let of: Vec<bool> = chosen.iter().zip(&ran).filter(|(c, _)| c.title.split(':').next() == Some(group)).map(|x| x.1.won).collect();
        println!("{group:11} {}/{}", of.iter().filter(|w| **w).count(), of.len());
    }
    let bad: Vec<&str> = chosen.iter().zip(&ran).filter(|(_, r)| !r.won).map(|(c, _)| c.title).collect();
    println!("conversations right: {}/{} | wrong: {}", ran.len() - bad.len(), ran.len(), list(&bad));
    bad.is_empty()
}
