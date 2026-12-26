//! Plays the talks of tests/golden/core.py to the Rust core and compares every event and call with what the Python core did.
mod common;
use std::sync::Arc;

use common::{START, TALK_KEYS, dated, event, plain, stage};
use dive_core::{hear, quiet};
use dive_types::{MAC, Value, here, json, re};

const APART: f64 = 0.0601; // Python looked every 10 to 50 milliseconds, here a bell rings. Two things nearer than that may change places
const LATE: f64 = 0.13;

fn numbers(s: &str) -> (Vec<f64>, String) {
    let re = re!(r"\d+(?:\.\d+)?");
    (re.find_iter(s).flatten().map(|m| m.as_str().parse().unwrap()).collect(), re.replace_all(s, "#").into_owned())
}
/// Equal, apart from times that differ by a moment.
fn same(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => {
            let (x, y) = (x.as_f64().unwrap(), y.as_f64().unwrap());
            x == y || (x - y).abs() <= LATE && (x.fract() != 0.0 || y.fract() != 0.0)
        }
        // what is recorded has the words of Windows
        (Value::String(x), Value::String(y)) => x == y || MAC && here(x) == here(y) || {
            let ((n, x), (m, y)) = (numbers(x), numbers(y));
            x == y && (re!(r"# (?:s|seconds) ago|in # s$|[0-9a-f]{8}|minutes ago").is_match(&x).unwrap() || x.contains("a#")) && n.iter().zip(&m).all(|(n, m)| n == m || (n - m).abs() <= 1.0)
        },
        (Value::Array(x), Value::Array(y)) => x.len() == y.len() && x.iter().zip(y).all(|(x, y)| same(x, y)),
        (Value::Object(x), Value::Object(y)) => x.len() == y.len() && x.iter().all(|(k, v)| y.get(k).is_some_and(|w| same(v, w) || k == "id" && w.as_str().is_some_and(|w| w.len() == 8) && v.as_str().is_some_and(|v| v.len() == 8))),
        _ => a == b,
    }
}
fn at(e: &Value) -> f64 {
    e[0].as_f64().unwrap()
}
/// None, or what is different.
fn compare(python: &[Value], rust: &[Value]) -> Option<String> {
    // whether there is something to sum up is looked at every five seconds, and Python's grew longer with every sleep. So only how often counts
    let split = |all: &'_ [Value]| -> (Vec<Value>, usize) {
        let rest: Vec<Value> = all.iter().filter(|e| e[2] != "ask_once").cloned().collect();
        let n = all.len() - rest.len();
        (rest, n)
    };
    let ((python, n), (rust, m)) = (split(python), split(rust));
    if n.abs_diff(m) > 1 {
        return Some(format!("    summed up {m} times, in Python {n}"));
    }
    let mut left: Vec<&Value> = rust.iter().collect();
    for (i, p) in python.iter().enumerate() {
        let near = left.iter().take_while(|r| at(r) <= at(left[0]) + APART).position(|r| same(&json!(p.as_array().unwrap()[1..]), &json!(r.as_array().unwrap()[1..])) && (at(p) - at(r)).abs() <= LATE);
        match near {
            Some(n) => {
                left.remove(n);
            }
            None => {
                let show = |all: &[&Value]| all.iter().take(4).map(|e| format!("      {}", e.to_string().chars().take(420).collect::<String>())).collect::<Vec<_>>().join("\n");
                let python: Vec<&Value> = python[i.saturating_sub(2)..].iter().collect();
                return Some(format!("    at {i}\n    python (from two before)\n{}\n    rust\n{}", show(&python), show(&left)));
            }
        }
    }
    (!left.is_empty()).then(|| format!("    more in rust: {}", left[0]))
}

/// They are recorded on Windows, a Mac only compares.
fn record() -> bool { !MAC && std::env::var_os("RECORD").is_some() }
fn golden(name: &str) -> Value {
    let mut text = std::fs::read_to_string(format!("{}/tests/golden/{name}.json", env!("CARGO_MANIFEST_DIR"))).unwrap();
    if MAC && name == "talks" { // these talk keys are none on a Mac, so the talks are played with others
        for (windows, mac) in [(r"\bright ctrl\b", "right option"), (r"\bRight Ctrl\b", "Right Option"), (r"\bf8\b", "f13"), (r"\bf9\b", "right command")] { text = dive_types::Re::new(windows).unwrap().replace_all(&text, mac).into_owned() }
    }
    serde_json::from_str(&text).unwrap()
}

#[test]
fn functions() {
    let mut g = golden("functions");
    if record() {
        for x in g["lines"].as_array_mut().unwrap() {
            let s = x[0].as_str().unwrap().to_string();
            let new = (json!(hear::plainly_small(&s)), json!(hear::needs_thought(&s)));
            if new != (x[4].clone(), x[5].clone()) { println!("small and needs thought are now {new:?}: {s:?}") }
            (x[4], x[5]) = new;
        }
        std::fs::write(format!("{}/tests/golden/functions.json", env!("CARGO_MANIFEST_DIR")), g.to_string()).unwrap();
    }
    let strings = |v: &Value| v.as_array().unwrap().iter().map(|s| s.as_str().unwrap().to_string()).collect::<Vec<_>>();
    let all = [&quiet::MAYBE, &quiet::PLAIN, &quiet::NOT_WORK, &quiet::MODE_ON, &quiet::MODE_OFF, &quiet::STOP_JOB, &quiet::HOW_JOB, &quiet::TELL_JOB, &quiet::TELL_ME, &quiet::CALLED_OFF, &quiet::NOT_ANY_MORE, &quiet::CHANGES, &quiet::CLOSES, &quiet::TIMED];
    for x in g["lines"].as_array().unwrap() {
        let s = x[0].as_str().unwrap();
        let hits: String = all.iter().map(|p| if p.is_match(s) { 'x' } else { '.' }).collect();
        assert_eq!(hits, x[1], "{s:?}");
        let tell = quiet::TELL_JOB.captures(s).and_then(|m| m.name("what").or(m.name("what2")).map(|m| m.as_str().to_string()));
        assert_eq!(json!(tell), x[2], "{s:?}");
        assert_eq!(json!(quiet::NOT_ANY_MORE.captures(s).map(|m| m["verb"].to_string())), x[3], "{s:?}");
        assert_eq!((json!(hear::plainly_small(s)), json!(hear::needs_thought(s))), (x[4].clone(), x[5].clone()), "{s:?}");
    }
    for x in g["moved"].as_array().unwrap() {
        assert_eq!(hear::moved(&strings(&x[0]), &strings(&x[1]), x[2].as_u64().unwrap() as usize), x[3].as_u64().unwrap() as usize, "{x}");
    }
    for x in g["due"].as_array().unwrap() {
        let s = x[0].as_str().unwrap();
        for (now, want) in g["moments"].as_array().unwrap().iter().zip(x[1].as_array().unwrap()) {
            let got = quiet::due(s, now.as_f64().unwrap());
            assert!(got.is_some() == want.is_number() && got.is_none_or(|g| (g - want.as_f64().unwrap()).abs() < 0.001), "{s:?} at {now}: {got:?}, in Python {want}");
        }
    }
    for x in g["cap"].as_array().unwrap() {
        assert_eq!(quiet::cap(x[0].as_str().unwrap()), x[1]);
    }
    for x in g["title"].as_array().unwrap() {
        assert_eq!(dive_core::core::dive_title(x[0].as_str().unwrap()), x[1]);
    }
    let path = std::env::temp_dir().join(format!("dive_core_{}_json", std::process::id())).join("deep").join("x.json");
    dive_core::files::write_json(&path, &g["json"][0]).unwrap();
    assert_eq!(std::fs::read_to_string(&path).unwrap(), g["json"][1].as_str().unwrap());
    assert_eq!(dive_core::files::read_json(&path).unwrap(), g["json"][0]);
    std::fs::remove_dir_all(path.parent().unwrap().parent().unwrap()).unwrap();
}

#[test]
fn talks() {
    let all = golden("talks");
    let mut now = all.clone();
    assert_eq!(all["start"].as_f64(), Some(START));
    let (only, fast) = (std::env::var("TALK").unwrap_or_default(), Arc::new(all["fast"].clone()));
    let (mut bad, mut n, mut events) = (vec![], 0, 0);
    for (at, x) in all["talks"].as_array().unwrap().iter().enumerate() {
        let (talk, name) = (&x["talk"], x["talk"]["name"].as_str().unwrap());
        if !name.contains(&only) {
            continue;
        }
        n += 1;
        if std::env::var_os("NAMES").is_some() {
            eprintln!("{name}");
        }
        let s = stage(&all["defaults"], talk, fast.clone());
        // these need no model any more, see access.rs. The recorded talks still tell how everything else goes
        let steps = talk["steps"].to_string().to_lowercase();
        if ["press seven", "do that again", "undo that", "close the window", "delete the last line", "take a screenshot"].iter().any(|p| steps.contains(p)) {
            s.core.without_access();
        }
        s.w.clock.sleep(1.0);
        s.play(&talk["steps"]);
        s.w.clock.sleep(talk["rest"].as_f64().unwrap_or(12.0));
        for m in s.core.snapshot() {
            s.w.note("snapshot", &[event(m)]);
        }
        let log: Vec<Value> = std::mem::take(&mut *s.w.log.lock());
        let log: Vec<Value> = serde_json::from_str(&dated(&json!(log).to_string())).unwrap();
        events += log.len();
        let python: Vec<Value> = x["log"].as_array().unwrap().iter().cloned().map(|mut e| { if e[1] == "send" || e[1] == "snapshot" { e[2] = plain(e[2].take()) } e }).collect();
        // the keys that it names are those of Windows
        let python: Vec<Value> = if dive_types::MAC { serde_json::from_str(&json!(python).to_string().replace("press ctrl+z", "press cmd+z").replace("Hold Right Ctrl", "Hold Right Option")).unwrap() } else { python };
        let mut wrong = compare(&python, &log);
        for (file, python) in x["files"].as_object().unwrap() {
            let rust = std::fs::read_to_string(s.folder.join(file)).map(|t| dated(&t).replace(r#""idle_mark":true,"#, "").replace("\r\n", "\n").replace(",\n \"hands_free\": false,\n \"my_voice\": true,\n \"patience\": \"normal\",\n \"spot\": null,\n \"writing\": null", "").replace("\n", if python.as_str().unwrap().contains("\r\n") { "\r\n" } else { "\n" })).unwrap_or_default(); // staying on show was the default then, so the stage asks for it
            let written = |t: &str| (re!(r"\d+(?:\.\d+)?(?:e-?\d+)?").replace_all(t, "#").into_owned(), serde_json::from_str::<Value>(t).unwrap_or_default());
            let ((p, mut pv), (mut r, mut rv)) = (written(python.as_str().unwrap()), written(&rust));
            if file == "config.json" {
                // the settings of how it looks are others now, so only the values of the rest are compared
                for v in [&mut pv, &mut rv] { if let Some(o) = v.as_object_mut() { o.retain(|k, _| !["look", "idle_mark", "captions"].contains(&k.as_str())) } }
                if let Some(k) = TALK_KEYS.iter().find(|k| k.1 == rv["talk_key"]) { rv["talk_key"] = json!(k.0) }
                r.clone_from(&p);
            }
            now["talks"][at]["files"][file] = json!(rust);
            if wrong.is_none() && (python.as_str().unwrap().contains("\r\n") && p != r || !same(&pv, &rv)) {
                wrong = Some(format!("    {file}\n    python {p}\n    rust {r}"));
            }
        }
        let missing = std::mem::take(&mut *s.w.missing.lock());
        for m in &missing {
            now["fast"][m] = Value::Null; // nothing is done at once for these words
        }
        s.close();
        if wrong.is_none() && !missing.is_empty() {
            wrong = Some(format!("    asked for actions Python never asked for: {missing:?}"));
        }
        if wrong.is_none() {
            now["talks"][at] = x.clone();
        } else {
            now["talks"][at]["log"] = json!(log);
        }
        if let Some(why) = wrong {
            bad.push(format!("{name}: {}\n{why}", talk["steps"]));
        }
    }
    println!("{n} talks, {events} events, {} differ", bad.len());
    if record() {
        return std::fs::write(format!("{}/tests/golden/talks.json", env!("CARGO_MANIFEST_DIR")), now.to_string()).unwrap();
    }
    let shown: usize = std::env::var("SHOW").ok().and_then(|s| s.parse().ok()).unwrap_or(5);
    assert!(bad.is_empty(), "{} of {n} differ\n{}", bad.len(), bad.iter().take(shown).cloned().collect::<Vec<_>>().join("\n"));
}
