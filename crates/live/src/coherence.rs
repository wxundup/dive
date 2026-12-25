//! whole conversations with loose ends, remarks, misheard names, "that" and "again". Real listening rules, a real model, a
//! simulated desktop. `coherence haiku [times] [-v] [only=part of a name] [fresh|talk|talk2]`
use std::collections::HashSet;
use std::sync::Arc;

use dive_types::{now, py};

use crate::co::Desk;
use crate::co_cases::{self, Case, Told};
use crate::pretend::{Entry, nap, reprs};
use crate::session::{FakeEars, Scene, Setting};
use crate::util::{Args, list, median, side_by_side};

/// One turn as it went: what was said, what the hands did, what Dive answered.
pub type Traced = (String, Vec<Entry>, Option<String>);
pub fn trace_lines(trace: &[Traced]) -> String {
    trace.iter().map(|(t, l, r)| format!("\n      {} -> {} -> {}", py::repr(t), reprs(l), r.as_deref().map_or("None".into(), py::repr))).collect::<Vec<_>>().join(" ")
}

/// A core over the desktop with `front` in front, warm and ready.
pub fn open(front: &str, ears: Arc<FakeEars>, model: &str, prefix: &str) -> (Arc<Desk>, Scene) {
    let desk = Desk::new();
    {
        let mut w = desk.0.lock();
        let front = if front == "notes" { w.docs[0] = ("notes.txt".into(), crate::co::NOTES.into()); "notepad" } else if front == "stray" { let half = crate::co::NOTES.len() / 2; let at = crate::co::NOTES[half..].find('\n').map_or(half, |i| half + i); w.docs[0] = ("notes.txt".into(), format!("{}\nM{}", &crate::co::NOTES[..at], &crate::co::NOTES[at..])); "notepad" } else { front };
        if !w.open.iter().any(|a| a == front) {
            w.open.push(front.into());
        }
        w.front = front.into();
        w.at = if front == "notepad" { "doc".into() } else { String::new() };
    }
    let mut set = Setting::new(model);
    set.ears = Some(ears);
    let scene = Scene::new(desk.clone(), prefix, set);
    scene.wrote_in(&["rent 2025.txt - Notepad", "harbor game.txt - Notepad"]);
    scene.warm_to_listen(30.0);
    (desk, scene)
}

struct Ran {
    won: bool,
    first: Vec<f64>,
    whole: Vec<f64>,
    handed: usize,
    trace: Vec<Traced>,
}

fn run_case(case: &Case, model: &str) -> Ran {
    let ears = Arc::new(FakeEars::default());
    let (desk, scene) = open(case.front, ears.clone(), model, "dive_co_");
    nap(0.2);
    let mut told = Told::default();
    let (mut hush, mut first, mut whole, mut trace, mut handed) = (true, vec![], vec![], vec![], 0);
    desk.0.lock().slow = if case.turns.iter().any(|t| t.0.starts_with('+')) { 0.3 } else { 0.0 };
    let log_len = || desk.0.lock().log.len();
    for (k, &(t, second)) in case.turns.iter().enumerate() {
        let mark = t.chars().next().filter(|c| "~!+".contains(*c));
        let t = t.trim_start_matches(['~', '!', '+']);
        let (before, seen) = (log_len(), scene.history_len());
        let at = scene.say(&ears, t, second);
        let loose = scene.core.get(|s| s.carry.is_some());
        let next = case.turns.get(k + 1).and_then(|t| t.0.chars().next());
        if next == Some('+') {
            let end = now() + 25.0;
            while scene.core.get(|s| s.running) && log_len() <= before && now() < end {
                nap(0.01);
            }
        } else if !(loose && next == Some('~')) {
            scene.rest(25.0);
        }
        if let Some(step) = scene.steps_after(at).first() {
            first.push(step - at);
        }
        let new = (scene.history_len() > seen).then(|| scene.newest()).flatten();
        if let Some(h) = &new {
            let result = h["result"].as_str().unwrap_or("");
            told.last = result.into();
            told.asked |= result.trim_end().ends_with('?');
            told.spoke |= result != "Done" && !result.is_empty();
            whole.push(h["at"].as_f64().unwrap_or(0.0) + h["secs"].as_f64().unwrap_or(0.0) - at);
        }
        if mark == Some('!') {
            hush &= log_len() == before && scene.history_len() == seen;
        }
        trace.push((t.to_string(), desk.0.lock().log[before..].to_vec(), new.map(|h| h["result"].as_str().unwrap_or("").to_string())));
        handed += usize::from(scene.agent.who().iter().collect::<HashSet<_>>().len() > 1);
    }
    let won = hush && case.good.is_none_or(|good| good(&desk.0.lock(), &told));
    scene.close();
    Ran { won, first, whole, handed, trace }
}

pub fn run(args: &Args) -> bool {
    let name = args.0.first().cloned().unwrap_or_else(|| "haiku".into());
    if name != "haiku" {
        println!("Only Haiku is used here");
        return false;
    }
    let (verbose, times, only) = (args.has("-v"), args.number().unwrap_or(1), args.value("only"));
    let set = if args.has("tonight") { co_cases::tonight() } else if args.has("talk2") { co_cases::talk2() } else if args.has("talk") { co_cases::talk() } else if args.has("fresh") { co_cases::fresh() } else { co_cases::cases() };
    let chosen: Vec<&Case> = set.iter().filter(|c| c.title.contains(&only)).collect();
    let all: Vec<&Case> = (0..times).flat_map(|_| chosen.iter().copied()).collect();
    let began = now();
    let ran = side_by_side(&all, args.side_by_side(), || (), |_, c| run_case(c, &name), |c, r| {
        if verbose || !r.won {
            println!("{} {} | {}", if r.won { "PASS" } else { "FAIL" }, c.title, trace_lines(&r.trace));
        }
    }, |_| {});
    let mut first: Vec<f64> = ran.iter().flat_map(|r| r.first.clone()).collect();
    let whole: Vec<f64> = ran.iter().flat_map(|r| r.whole.clone()).collect();
    first.sort_by(f64::total_cmp);
    let bad: Vec<&str> = all.iter().zip(&ran).filter(|(_, r)| !r.won).map(|(c, _)| c.title).collect();
    let slowest = whole.iter().copied().fold(0.0, f64::max);
    println!("{name}: {}/{} conversations right | first action, median {:.2} s | done, median {:.2} s, slowest {slowest:.2} s | ${:.4} | {} handed over | {:.0} s | wrong: {}",
        ran.iter().filter(|r| r.won).count(), all.len(), median(&first), median(&whole), 0.0, ran.iter().map(|r| r.handed).sum::<usize>(), now() - began, list(&bad));
    bad.is_empty()
}

