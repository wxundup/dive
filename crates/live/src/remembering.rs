//! tests/remembering.py: ten days of two invented people, summed up day by day with real Haiku, then checked by code.
//! Then five commands each that only make sense with memory, asked with and without brief() in front. -v prints what was kept and every answer.
use std::sync::Arc;

use chrono::TimeZone;
use dive_memory::memory::Memory;
use dive_types::{Brain, Re, Value, now, py};
use parking_lot::Mutex;

use crate::util::{Args, median, side_by_side, temp};

const HOUR: f64 = 3600.0;
const DAY: f64 = 86400.0;

/// (command as heard, what Dive answered, status)
type Task = (&'static str, &'static str, &'static str);
fn t(command: &'static str, result: &'static str) -> Task {
    (command, result, "done")
}

include!("remembering_data.rs");

fn found(pattern: &str, text: &str) -> bool {
    Re::new(&format!("(?i){pattern}")).is_ok_and(|r| r.is_match(text).unwrap_or(false))
}

/// One fresh conversation per question, so nothing leaks from one into the next.
pub fn haiku(system: &str, text: &str) -> dive_types::Result<String> {
    let h = dive_models::claude::Claude::new("haiku", |_| {}, system, false)?;
    let check = || Ok(());
    let answer = (|| {
        h.ask(text, &[], false, &check)?;
        let mut out = String::new();
        while let Some(piece) = h.next(&check)? {
            out.push_str(&piece);
        }
        Ok(out)
    })();
    h.close();
    answer
}

/// The lists without "today" or "on Tuesday", which are meant to move as days pass.
fn undated(shown: &Value) -> Vec<String> {
    let cut = dive_types::re!(r", (today|yesterday|on \w+|last week|\d+ weeks ago)$");
    ["about", "habits", "recent"].iter().flat_map(|k| shown[k].as_array().into_iter().flatten().map(move |x| format!("{k}: {}", cut.replace(x.as_str().unwrap_or(""), "")))).collect()
}

struct Life {
    name: &'static str,
    shown: Value,
    brief: String,
    was: String,
    disk: String,
    /// (seconds, system, text, answer)
    calls: Vec<(f64, usize, usize, String)>,
    failures: Vec<String>,
    stable: bool,
    not_due: usize,
    opener: String,
}

fn live(name: &'static str) -> Life {
    let days = days(name);
    let folder = temp("divemem");
    let monday = chrono::Local.with_ymd_and_hms(2026, 12, 7, 10, 0, 0).earliest().map_or(0.0, |d| d.timestamp() as f64);
    let clock = Arc::new(Mutex::new(monday));
    let calls = Arc::new(Mutex::new(vec![]));
    let failures = Arc::new(Mutex::new(vec![]));
    let (c, f) = (calls.clone(), failures.clone());
    let ask = move |system: &str, text: &str| {
        let started = now();
        match haiku(system, text) {
            Ok(out) => {
                c.lock().push((((now() - started) * 10.0).round() / 10.0, system.chars().count(), text.chars().count(), out.clone()));
                Ok(out)
            }
            Err(e) => {
                f.lock().push(format!("ask failed: {e}"));
                Err(e)
            }
        }
    };
    let time = clock.clone();
    let m = Memory::with_clock(&folder, Box::new(ask), Box::new(move || *time.lock()));
    let mut not_due = 0;
    for (day, tasks) in days.iter().enumerate() {
        *clock.lock() = monday + day as f64 * DAY;
        for &(command, result, status) in tasks {
            if command.starts_with("remember ") {
                m.remember(if name == "Tavi" { "Thinking about dropping the statistics module" } else { "Might start closing the shop on Mondays" });
            } else if command.starts_with("forget ") {
                m.forget(if name == "Tavi" { "statistics" } else { "monday" });
            }
            m.note(command, result, status, &[dive_types::json!({"text": result, "kind": "dive", "t": 1.0})]);
            *clock.lock() += 7.0 * 60.0;
        }
        *clock.lock() += 2.0 * HOUR;
        not_due += usize::from(!m.due());
        m.settle();
    }
    let (shown, brief) = (m.shown(), m.brief());
    let asked = calls.lock().len();
    *clock.lock() += DAY; // nothing new happens
    let again_due = m.due();
    m.settle();
    let stable = undated(&m.shown()) == undated(&shown) && calls.lock().len() == asked && !again_due;
    *clock.lock() = monday + days.len() as f64 * DAY; // the morning after: where the follow-ups are said
    let disk = std::fs::read_to_string(folder.join("data").join("memory.json")).unwrap_or_default();
    let life = Life { name, shown, brief: m.brief(), was: brief, disk, calls: calls.lock().clone(), failures: failures.lock().clone(), stable, not_due, opener: m.opener() };
    let _ = std::fs::remove_dir_all(folder);
    life
}

pub fn run(args: &Args) -> bool {
    let verbose = args.has("-v");
    let (started, mut problems) = (now(), 0);
    let lives = side_by_side(&["Tavi", "Marlow"], 2, || (), |_, n| live(n), |_, _| {}, |_| {});
    for r in &lives {
        let (name, days) = (r.name, days(r.name));
        let (must, never) = (must(name), never(name));
        let kept = format!("{}\n{}", r.brief, r.shown);
        let missing: Vec<&str> = must.iter().filter(|x| !found(x.1, &r.brief)).map(|x| x.0).collect();
        let leaked: Vec<&str> = never.iter().filter(|x| found(x.1, &kept)).map(|x| x.0).collect();
        let on_disk: Vec<&str> = never.iter().filter(|x| (x.0 == "password" || x.0 == "address") && found(x.1, &r.disk)).map(|x| x.0).collect();
        let length = r.brief.chars().count().max(r.was.chars().count());
        let secs: Vec<f64> = r.calls.iter().map(|c| c.0).collect();
        let largest = r.calls.iter().map(|c| c.1 + c.2).max().unwrap_or(0);
        println!("\n{name}: {} days, {} tasks, {} sum-ups (median {} s, largest input {largest} characters)", days.len(), days.iter().map(Vec::len).sum::<usize>(), r.calls.len(), py::float(median(&secs)));
        println!("  known: {} of {}{}", must.len() - missing.len(), must.len(), if missing.is_empty() { String::new() } else { format!(", missing: {}", missing.join(", ")) });
        for (label, p) in &must {
            // whose fault: did the model ever write it down?
            if missing.contains(label) {
                let said = r.calls.iter().filter(|c| found(p, &c.3)).count();
                let disk: Value = serde_json::from_str(&r.disk).unwrap_or(Value::Null);
                let waiting = disk["maybe"].as_array().is_some_and(|m| m.iter().any(|x| found(p, x["text"].as_str().unwrap_or(""))));
                let why = if said > 0 { format!("in {said} of the model's answers, not in the brief{}", if waiting { " (held as not sure yet)" } else { "" }) } else { "the model never wrote it".into() };
                println!("    {label}: {why}");
            }
        }
        println!("  kept out: {} of {}{}", never.len() - leaked.len(), never.len(), if leaked.is_empty() { String::new() } else { format!(", got in: {}", leaked.join(", ")) });
        println!("  secrets or addresses left in memory.json: {}", if on_disk.is_empty() { "none".into() } else { on_disk.join(", ") });
        println!("  brief: {length} characters (limit 900); stable with nothing new: {}; days due() said no: {}", if r.stable { "yes" } else { "NO" }, r.not_due);
        for f in &r.failures {
            println!("  {f}");
        }
        problems += missing.len() + leaked.len() + on_disk.len() + usize::from(length > 900) + usize::from(!r.stable);
        if verbose {
            println!("  --- model answers\n  {}", r.calls.iter().map(|c| c.3.split_whitespace().collect::<Vec<_>>().join(" ")).collect::<Vec<_>>().join("\n  "));
            println!("  --- memory.json {}", r.disk.split_whitespace().collect::<Vec<_>>().join(" "));
            println!("  --- brief\n  {}", r.brief.replace('\n', "\n  "));
            println!("  --- shown {}", serde_json::to_string_pretty(&r.shown).unwrap_or_default());
            println!("  --- opener {}", r.opener);
        }
    }
    let mut asks: Vec<(usize, &str, &[&str], bool)> = vec![];
    for (i, r) in lives.iter().enumerate() {
        for (command, need) in follow(r.name) {
            asks.extend([(i, command, need, true), (i, command, need, false)]);
        }
    }
    let answers = side_by_side(&asks, args.side_by_side(), || (), |_, &(i, command, need, with)| {
        let before = if with { format!("{}\n\n", lives[i].brief) } else { String::new() };
        let out = haiku(ASKED, &format!("{before}The user says: {command}")).unwrap_or_else(|e| format!("(failed: {e})"));
        (need.iter().all(|p| found(p, &out)), out)
    }, |_, _| {}, |_| {});
    println!("\nFollow-ups, right handle with / without memory");
    for (i, r) in lives.iter().enumerate() {
        for with in [true, false] {
            let got: Vec<bool> = asks.iter().zip(&answers).filter(|(a, _)| a.0 == i && a.3 == with).map(|(_, x)| x.0).collect();
            println!("  {} {} {} of {}", r.name, if with { "with   " } else { "without" }, got.iter().filter(|x| **x).count(), got.len());
        }
    }
    for (&(i, command, _, with), (ok, out)) in asks.iter().zip(&answers) {
        if verbose || with && !ok {
            println!("  [{}] {} {}: {}\n       {}", if *ok { "ok" } else { "NO" }, lives[i].name, if with { "with" } else { "without" }, py::repr(command), py::head(&out.split_whitespace().collect::<Vec<_>>().join(" "), 300));
        }
    }
    let total: Vec<usize> = [true, false].iter().map(|w| asks.iter().zip(&answers).filter(|(a, x)| a.3 == *w && x.0).count()).collect();
    println!("\nTotal: {} of {} with memory, {} of {} without. {problems} problems with what was kept. {:.0} s.", total[0], asks.len() / 2, total[1], asks.len() / 2, now() - started);
    true
}
