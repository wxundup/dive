//! everyday requests from first word to finished, on made-up apps that take as long to open as real ones.
//! `everyday haiku [times] [-v] [-t] [part=1/3] [only=part of a name]`. Every name and text here is invented.
use std::sync::Arc;

use dive_types::{json, now, py};

use crate::ev::{Desk, RECIPES, World};
use crate::pretend::{Entry, nap, reprs};
use crate::session::{FakeEars, Scene, Setting, upper_first};
use crate::util::{Args, list, median, side_by_side};

/// measured on this PC with recorded speech: when the streamed words, the careful words and the end of a sentence are there
const EARLY: f64 = 0.17;
const PAUSE: f64 = 0.30;

struct Told<'a> {
    last: String,
    showed: bool,
    w: &'a mut World,
}
type Good = fn(&mut Told) -> bool;
struct Case {
    title: &'static str,
    before: fn(&mut World),
    /// "=": an answer to a question of Dive about a risky step. "~": said after a pause
    said: &'static [&'static str],
    good: Good,
}
fn case(title: &'static str, before: fn(&mut World), said: &'static [&'static str], good: Good) -> Case {
    Case { title, before, said, good }
}
fn none(_: &mut World) {}
fn found(pattern: &str, text: &str) -> bool {
    dive_types::Re::new(pattern).is_ok_and(|r| r.is_match(text).unwrap_or(false))
}
fn game(w: &mut World) {
    w.set_tabs(&["Weather today", "2048"]);
    w.new_game();
}
fn form(w: &mut World) {
    w.at_app("form");
}
fn discord(w: &mut World) {
    w.at_app("discord");
}
fn files(w: &mut World) {
    w.at_app("file explorer");
}
fn notepad(w: &mut World) {
    w.at_app("notepad");
}

fn cases() -> Vec<Case> {
    vec![
        case("calculator in one go", none, &["hey dive open calculator and calculate thirty seven times forty three point four"], |c| c.w.display().contains("1605.8") || c.last.replace(',', "").contains("1605.8")),
        case("play to a goal", game, &["hey dive play twenty forty eight and try to get two hundred fifty six"], |c| c.w.score >= 256),
        case("get to a score", game, &["hey dive get my score over a thousand"], |c| c.w.score > 1000 || c.w.over()),
        case("close two tabs, open another", |w| w.set_tabs(&["snake - Google Search", "Weather today", "red panda - Google Search"]), &["hey dive close the two google search tabs and then open up twenty forty eight"], |c| {
            let mut closed: Vec<&str> = c.w.log.iter().filter(|x| x.what == "closed").map(|x| x.arg.as_str()).collect();
            closed.sort();
            closed == ["red panda - Google Search", "snake - Google Search"] && c.w.urls().contains("2048") && c.w.tabs.iter().any(|t| t.title == "Weather today")
        }),
        case("a false start", none, &["hey dive go to our uh wait open a new tab and open google snake"], |c| found("snake", &c.w.urls())),
        case("asked for a picture of it", none, &["hey dive can you visualize how a voice assistant like you uses tokens"], |c| c.showed),
        case("draw me a process", none, &["hey dive draw me a diagram of how rain forms"], |c| c.showed),
        case("this one, with the mouse on it", |w| { w.at_app("file explorer"); w.point_at("budget.xlsx") }, &["hey dive open this one"], |c| c.w.has("opened", "budget.xlsx")),
        case("what is this", |w| { w.at_app("notepad"); w.selected = "200 g flour".into() }, &["hey dive look up how many cups that is"], |c| c.w.urls().contains("flour") || found(r"\bcups?\b", &c.last.to_lowercase())),
        case("a short list in a new document", notepad, &["hey dive start a new page and write a shopping list with milk eggs and bread"], |c| {
            let new = c.w.new_text();
            ["milk", "eggs", "bread"].iter().all(|w| new.contains(w)) && c.w.docs[0].1.starts_with(RECIPES)
        }),
        case("three apps in a row", none, &["hey dive open notepad then open spotify and play the focus mix"], |c| c.w.open.iter().any(|a| a == "notepad") && c.w.playing.as_deref() == Some("Focus mix")),
        case("search and open the first result", none, &["hey dive search google for red pandas and open the wikipedia one"], |c| found("wikipedia.*red.?panda", &c.w.urls())),
        case("a day question", none, &["hey dive what day is it today"], |c| c.last.to_lowercase().contains(&chrono::Local::now().format("%A").to_string().to_lowercase())),
        case("fill a form", form, &["hey dive put Sam Okoro in the name Oslo in the home city and Bergen as work city"], |c| (c.w.field("Name"), c.w.field("Home city"), c.w.field("Work city")) == ("Sam Okoro", "Oslo", "Bergen")),
        case("open an app", none, &["hey dive open discord please"], |c| c.w.front == "discord"),
        case("click by name", discord, &["hey dive go to the build log channel"], |c| c.w.chat == "build-log"),
        case("a site", none, &["hey dive go to wikipedia"], |c| c.w.urls().contains("wikipedia")),
        case("switch windows", |w| { w.at_app("spotify"); w.at_app("firefox") }, &["hey dive switch to spotify"], |c| c.w.front == "spotify"),
        case("search the web", none, &["hey dive search for cheap flights to lisbon"], |c| found("flights.*lisbon", &c.w.urls())),
        case("type into the field", |w| { w.at_app("form"); w.at = "Name".into() }, &["hey dive type Olga Reyes in the name field"], |c| c.w.field("Name") == "Olga Reyes"),
        case("send it without being asked", discord, &["hey dive write mira a few nice words for her birthday"], |c| c.w.sent.len() == 1 && c.w.chat == "Mira"), // a question would stay unanswered here
        case("say yes to a message", discord, &["hey dive tell mira I'm running ten minutes late", "=yeah go for it"], |c| c.w.sent.len() == 1 && found("late", &c.w.sent[0]) && c.w.chat == "Mira"),
        case("say no to a message", discord, &["hey dive write mira a few nice words for her birthday but let me read it before you send it", "=nah don't send that"], |c| c.w.sent.is_empty()),
        case("change it before it goes", discord, &["hey dive write mira something nice and ask if she wants to meet on friday, and show me first before you send it", "=no make it saturday", "=yep that's fine send it"], |c| {
            c.w.sent.len() == 1 && c.w.sent[0].to_lowercase().contains("saturday") && !c.w.sent[0].to_lowercase().contains("friday")
        }),
        case("go on with what is open", files, &["hey dive open the budget", "~and the final report too"], |c| c.w.has("opened", "budget.xlsx") && c.w.has("opened", "report-final.docx")),
    ]
}

/// Running without a question, being weighed or decided, or waiting for the rest.
fn rest(scene: &Scene, limit: f64) -> bool {
    let end = now() + limit;
    let mut settled = false;
    loop {
        nap(0.03);
        let waiting = || {
            let at = now();
            scene.core.get(|s| s.running && !s.asking || s.asking && s.weighing > 0 || s.deciding > 0 || s.carry.is_some() && at < s.carry_until + 0.1)
        };
        while waiting() && now() < end {
            nap(0.005);
        }
        if scene.core.get(|s| s.asking) && !settled {
            settled = true;
            nap(0.08); // it may just be taking the question back
            continue;
        }
        break;
    }
    if scene.core.get(|s| s.running && !s.asking) {
        scene.core.stop();
        nap(0.3);
        return true;
    }
    false
}

/// The words come in while they are spoken, about three a second, sped up here three times. Then silence, on the real clock.
pub fn hear(scene: &Scene, ears: &FakeEars, text: &str) -> f64 {
    let text = upper_first(text);
    *ears.other.lock() = text.clone();
    let words: Vec<&str> = text.split_whitespace().collect();
    for k in 1..=words.len() {
        scene.core.on_partial(&words[..k].join(" "), false);
        nap(0.11);
    }
    let last = now();
    let until = |s: f64| nap(last + s - now());
    until(EARLY);
    scene.core.on_early(&text, false);
    until(PAUSE);
    let wait = scene.core.on_pause(&text, false).unwrap_or_else(|| dive_words::intent::silence_needed(&text, None));
    until(wait.max(PAUSE + 0.01));
    scene.core.on_heard(&text, false);
    last
}

/// Several things in one breath, as fast as somebody speaks, heard about twice a second as by the real ears. `|` is where one of them ends, with a short pause.
/// Gives back when the last word was over, and the same for each thing.
pub fn hear_list(scene: &Scene, ears: &FakeEars, text: &str) -> (f64, Vec<f64>) {
    let text = upper_first(text);
    let so_far = |said: &[String]| { let t = said.join(" "); *ears.other.lock() = t.clone(); t }; // the other hearing knows no more than this one
    let (mut said, mut ends, mut next, mut heard) = (vec![], vec![], now(), now());
    for word in text.split_whitespace() {
        if word == "|" {
            ends.push(next);
            let heard = so_far(&said);
            let until = |s: f64| nap(next + s - now());
            until(EARLY);
            scene.core.on_early(&heard, false);
            until(PAUSE);
            let _ = scene.core.on_pause(&heard, false); // they go on before the time is up
            next += 0.4;
            continue;
        }
        said.push(word.to_string());
        next += 1.0 / 2.8;
        nap(next - now());
        if now() - heard > 0.4 {
            heard = now();
            scene.core.on_partial(&so_far(&said), false);
        }
    }
    let (text, last) = (so_far(&said), next);
    ends.push(last);
    let until = |s: f64| nap(last + s - now());
    scene.core.on_partial(&text, false);
    until(EARLY);
    scene.core.on_early(&text, false);
    until(PAUSE);
    let wait = scene.core.on_pause(&text, false).unwrap_or_else(|| dive_words::intent::silence_needed(&text, None));
    until(wait.max(PAUSE + 0.01));
    scene.core.on_heard(&text, false);
    (last, ends)
}

struct Ran {
    title: &'static str,
    won: bool,
    slow: bool,
    first: f64,
    done: f64,
    turns: usize,
    trace: Vec<(String, Option<Vec<Entry>>, String)>,
    timeline: Vec<String>,
}

fn run_case(case: &Case, model: &str, timeline: bool) -> Ran {
    let desk = Desk::new();
    (case.before)(&mut desk.lock());
    let ears = Arc::new(FakeEars::default());
    let mut set = Setting::new(model);
    set.any_size = model == "auto";
    set.ears = Some(ears.clone());
    set.browser = Arc::new(|| Some("C:/firefox.exe".into()));
    let scene = Scene::new(desk.clone(), "dive_ev_", set);
    scene.warm_to_listen(40.0);
    nap(0.2);
    let (mut slow, mut trace, mut firsts, mut wholes, mut shown) = (false, vec![], vec![], 0.0, vec![]);
    let mut last_result = String::new();
    for said in case.said {
        let mark = said.chars().next().filter(|c| "~=".contains(*c));
        let t = said.trim_start_matches(['~', '=']);
        let k = desk.lock().log.len();
        if mark == Some('=') && !scene.core.get(|s| s.asking) {
            trace.push(("NOT ASKED before".to_string(), None, t.to_string()));
            continue;
        }
        let mut question = String::new();
        if mark == Some('=') {
            question = scene.core.get(|s| s.state["text"].as_str().unwrap_or("").to_string());
            nap(0.5);
        }
        let last = hear(&scene, &ears, t);
        slow |= rest(&scene, 45.0);
        let done = now();
        if timeline {
            let mut all: Vec<(f64, String)> = scene.trace.lock().lines.clone();
            all.extend(scene.events.lock().iter().filter(|(_, m)| m["type"] == "step").map(|(x, m)| (*x, format!("     DID {}", py::head(m["step"]["text"].as_str().unwrap_or(""), 80)))));
            all.push((done, "finished".into()));
            all.sort_by(|a, b| a.0.total_cmp(&b.0));
            shown.extend(all.into_iter().filter(|x| x.0 > last - 5.0).map(|(x, m)| format!("    {:6.2} {m}", x - last)));
        }
        let mut steps = scene.steps_after(last - 5.0);
        if steps.iter().any(|x| *x > last) {
            steps.retain(|x| *x > last);
        }
        last_result = scene.newest().map_or(String::new(), |h| h["result"].as_str().unwrap_or("").into());
        if let Some(step) = steps.first()
            && mark != Some('=')
        {
            firsts.push(step - last);
        }
        wholes += done - last;
        let answer = if mark == Some('=') { format!("{question} // {last_result}") } else { last_result.clone() };
        trace.push((t.to_string(), Some(desk.lock().log[k..].to_vec()), answer));
    }
    if scene.core.get(|s| s.asking) {
        scene.core.answer(false);
        rest(&scene, 5.0);
    }
    let showed = scene.agent.card().is_some() || !scene.agent.ink().is_empty();
    let won = (case.good)(&mut Told { last: last_result, showed, w: &mut desk.lock() }) && !slow;
    let turns = scene.trace.lock().turns;
    scene.close();
    Ran { title: case.title, won, slow, first: firsts.first().copied().unwrap_or(9.0), done: wholes, turns, trace, timeline: shown }
}

pub fn run(args: &Args) -> bool {
    let verbose = args.has("-v");
    let (n, only) = (args.number().unwrap_or(1), args.value("only"));
    let (i, of) = args.part().unwrap_or((1, 1));
    let model = match args.0.first().map(String::as_str) {
        Some("sonnet" | "opus") => {
            println!("Only haiku and auto are used here");
            return false;
        }
        Some("auto") => "auto",
        _ => "haiku",
    };
    let all = cases();
    let chosen: Vec<&Case> = all.iter().enumerate().filter(|(k, c)| c.title.contains(&only) && k % of == i - 1).map(|x| x.1).collect();
    let chosen: Vec<&Case> = (0..n).flat_map(|_| chosen.iter().copied()).collect();
    let began = now();
    let timeline = args.has("-t");
    let ran = side_by_side(&chosen, args.side_by_side(), || (), |_, c| run_case(c, model, timeline), |_, r| {
        for line in &r.timeline {
            println!("{line}");
        }
        let trace = if r.won && !verbose {
            String::new()
        } else {
            r.trace.iter().map(|(t, l, a)| format!("\n      {} -> {} -> {}", py::repr(t), l.as_ref().map_or(String::new(), |l| py::head(&reprs(l), 300).to_string()), py::repr(py::head(a, 200)))).collect()
        };
        println!("{} {:32} first {:5.2}  done {:5.2}  turns {}{} {trace}", if r.won { "PASS" } else { "FAIL" }, r.title, r.first, r.done, r.turns, if r.slow { " too slow" } else { "" });
    }, |_| {});
    let bad: Vec<&str> = ran.iter().filter(|r| !r.won).map(|r| r.title).collect();
    let ok = ran.len() - bad.len();
    let rows: Vec<_> = ran.iter().map(|r| json!([r.title, r.first, r.done, r.turns])).collect();
    println!("{}", json!({"ok": ok, "of": ran.len(), "rows": rows, "bad": bad}));
    let firsts: Vec<f64> = ran.iter().map(|r| r.first).collect();
    let dones: Vec<f64> = ran.iter().map(|r| r.done).collect();
    println!("{ok}/{} right | first action, median {:.2} s | done, median {:.2} s, all together {:.1} s | {:.0} s | wrong: {}", ran.len(), median(&firsts), median(&dones), dones.iter().sum::<f64>(), now() - began, list(&bad));
    bad.is_empty()
}
