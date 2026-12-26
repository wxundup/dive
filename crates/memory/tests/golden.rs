//! What memory.py and research.py answered to many invented inputs (tests/golden/memory.py), compared exactly.
mod common;
use std::sync::Arc;

use common::*;
use dive_memory::memory::{self as m, Memory};
use dive_memory::{research, svg};
use dive_types::{Fault, Value, json, re};
use parking_lot::Mutex;

fn load(name: &str) -> Value {
    serde_json::from_str(&std::fs::read_to_string(format!("{}/tests/golden/{name}", env!("CARGO_MANIFEST_DIR"))).unwrap()).unwrap()
}
fn s(v: &Value) -> &str {
    v.as_str().unwrap()
}
fn list(v: &Value) -> &[Value] {
    v.as_array().unwrap()
}
fn words(w: &m::Words) -> Value {
    w.iter().map(|(k, v)| json!([k, if v.int { json!(v.v as i64) } else { json!(v.v) }])).collect()
}

/// Collects what differs, so that one run shows all of it.
#[derive(Default)]
struct Differ(Vec<String>, usize);
impl Differ {
    fn eq(&mut self, what: impl Fn() -> String, got: Value, want: &Value) {
        self.1 += 1;
        if got != *want {
            self.0.push(format!("{}\n   got {got}\n  want {want}", what()));
        }
    }
    fn end(self) {
        assert!(self.0.is_empty(), "{} of {} differ:\n{}", self.0.len(), self.1, self.0.iter().take(8).map(|x| x.chars().take(1500).collect::<String>()).collect::<Vec<_>>().join("\n"));
        println!("{} comparisons", self.1);
    }
}

#[test]
fn functions() {
    let g = load("functions.json");
    let mut d = Differ::default();
    d.eq(|| "PROMPT".into(), json!(m::PROMPT), &g["prompt"]);
    for x in list(&g["one"]) {
        let (t, at) = (s(&x["in"]), monday() + x["at"].as_f64().unwrap());
        let step = m::step_of(&json!(t));
        for (name, got) in [
            ("stem", json!(m::stem(t))),
            ("weights", words(&m::weights(t, 1))),
            ("flat", json!(m::flat(t))),
            ("fine", json!(m::fine(t))),
            ("weekdays", json!(m::weekdays(t, at))),
            ("dated", json!(m::dated(t, at))),
            ("tidy", json!([20, 100, 120].map(|n| m::tidy(t, n, at)))),
            ("to_them", json!(m::to_them(t))),
            ("about_them", json!(m::about_them(t))),
            ("uncapped", json!(m::uncapped(t))),
            ("step_of", json!([step.0, step.1])),
            ("date", json!(m::date(at))),
        ] {
            d.eq(|| format!("{name}({t:?})"), got, &x[name]);
        }
    }
    for p in list(&g["pairs"]) {
        let (a, b) = (s(&p[0]), s(&p[1]));
        d.eq(|| format!("same({a:?}, {b:?})"), json!(m::same(a, b)), &p[2]);
        for (names, i) in [(1, 3), (2, 4)] {
            d.eq(|| format!("covers({a:?}, {b:?})"), json!(m::covers(&m::weights(a, names), b)), &json!(p[i].as_f64().unwrap()));
        }
    }
    for w in list(&g["when"]) {
        d.eq(|| format!("when {w}"), json!(m::when(monday() + w[0].as_f64().unwrap(), monday() + w[1].as_f64().unwrap())), &w[2]);
    }
    for x in list(&g["steps"]) {
        let got = m::step_of(&x[0]);
        d.eq(|| format!("step_of {}", x[0]), json!([got.0, got.1]), &x[1]);
    }
    d.end();
}

fn relative(text: &str) -> String {
    re!(r"\b\d{10}(?:\.\d+)?\b")
        .replace_all(text, |c: &fancy_regex::Captures<str>| {
            let v: f64 = c.get(0).unwrap().as_str().parse().unwrap();
            if v > 1.5e9 { format!("@{:.3}", v - monday()) } else { c.get(0).unwrap().as_str().into() }
        })
        .into_owned()
}

#[test]
fn stories() {
    let g = load("stories.json");
    let mut d = Differ::default();
    for (n, story) in list(&g).iter().enumerate() {
        let (clock, folder) = (Clock::new(), Folder::new());
        let answer: Arc<Mutex<Option<String>>> = Default::default();
        let asked: Arc<Mutex<Vec<String>>> = Default::default();
        let new = || {
            let (answer, asked, clock) = (answer.clone(), asked.clone(), clock.clone());
            let ask = move |_: &str, text: &str| {
                asked.lock().push(text.to_string());
                answer.lock().clone().ok_or_else(|| Fault::Failed("no model".into()))
            };
            Memory::with_clock(&folder.0, Box::new(ask), Box::new(move || clock.now()))
        };
        let mut mem = new();
        let path = folder.0.join("data").join("memory.json");
        let place = |t: &str| re!(r"@(-?\d+(?:\.\d+)?)").replace_all(t, |c: &fancy_regex::Captures<str>| dive_types::py::float(monday() + c.get(1).unwrap().as_str().parse::<f64>().unwrap())).into_owned();
        let text = |op: &Value, key: &str, other: &str| op.get(key).map_or(other.to_string(), |v| s(v).to_string());
        let before = d.0.len();
        for (i, (op, want)) in list(&story["ops"]).iter().zip(list(&story["seen"])).enumerate() {
            let kind = s(&op["op"]);
            asked.lock().clear();
            let mut got = Value::Null;
            match kind {
                "note" => mem.note(s(&op["command"]), &text(op, "result", ""), &text(op, "status", "done"), op.get("steps").map_or(&[][..], list)),
                "remember" => got = json!(mem.remember(s(&op["fact"]))),
                "forget" => got = json!(mem.forget(s(&op["words"]))),
                "skip" => mem.skip(),
                "clear" => mem.clear(),
                "on" => mem.set_on(op["value"].as_bool().unwrap()),
                "opener" => got = json!(mem.opener()),
                "settle" => {
                    *answer.lock() = op["answer"].as_str().map(String::from);
                    got = json!(mem.settle());
                }
                "seed" => {
                    *answer.lock() = op["answer"].as_str().map(String::from);
                    let history: Vec<Value> = list(&op["history"]).iter().map(|h| {
                        let mut h = h.clone();
                        h["at"] = json!(monday() + h["at"].as_f64().unwrap());
                        h
                    }).collect();
                    got = json!(mem.seed(&history));
                }
                "later" => clock.later(op["s"].as_f64().unwrap()),
                "write" => {
                    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
                    std::fs::write(&path, place(s(&op["text"]))).unwrap();
                }
                "delete" => {
                    let _ = std::fs::remove_file(&path);
                }
                "restart" => mem = new(),
                other => panic!("{other}"),
            }
            let at = || format!("story {n}, step {i} {}", op);
            d.eq(at, got, &want["got"]);
            d.eq(at, json!(*asked.lock()), &want["asked"]);
            d.eq(at, json!(mem.due()), &want["due"]);
            if kind != "later" {
                d.eq(at, json!(mem.brief()), &want["brief"]);
                d.eq(at, mem.shown(), &want["shown"]);
                let disk = std::fs::read(&path).ok().map(|b| relative(&String::from_utf8_lossy(&b)));
                // written down on Windows, where a line ends with two characters
                let kept = want["file"].as_str().map(|f| if cfg!(windows) { f.to_string() } else { f.replace("\r\n", "\n") });
                d.eq(at, json!(disk), &json!(kept));
            }
            if d.0.len() > before {
                break; // what follows would only repeat it
            }
        }
    }
    d.end();
}

#[test]
fn research_check() {
    let g = load("research.json");
    let mut d = Differ::default();
    d.eq(|| "PROMPT".into(), json!(research::PROMPT), &g["prompt"]);
    for (i, c) in list(&g["checks"]).iter().enumerate() {
        let cards = list(&c["cards"]);
        let card = |a: &Value| match cards.iter().find(|x| x[0] == *a) {
            Some(x) if !x[1].is_null() => Ok(x[1].clone()),
            Some(_) => Err(Fault::Failed("no card".into())),
            None => panic!("check {i}: a card nobody asked for in Python: {a}"),
        };
        let strings = |v: &Value| list(v).iter().map(|x| s(x).to_string()).collect::<Vec<_>>();
        let got = research::check(&c["raw"], &strings(&c["found"]), &strings(&c["read"]), &card).ok();
        d.eq(|| format!("told {i}: {}", c["raw"]), json!(got.as_ref().map(research::told)), &c["told"]);
        // as text, so that the order of the keys counts too
        d.eq(|| format!("check {i}: {}", c["raw"]), json!(serde_json::to_string(&got).unwrap()), &json!(serde_json::to_string(&c["out"]).unwrap()));
    }
    for x in list(&g["last"]) {
        let got = research::last_object(s(&x[0])).unwrap_or(Value::Null);
        d.eq(|| format!("last_object({})", x[0]), got, &x[1]);
    }
    for x in list(&g["urls"]) {
        let u = s(&x[0]);
        d.eq(|| format!("site({u:?})"), json!(research::site(u)), &x[1]);
        d.eq(|| format!("same({u:?})"), json!(research::same(u)), &x[2]);
    }
    for x in list(&g["say"]) {
        d.eq(|| format!("say({}, {})", x[0], x[1]), json!(svg::say(x[0].as_f64().unwrap(), s(&x[1]))), &x[2]);
    }
    d.end();
}
