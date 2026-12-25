//! The same as the Python ears, on the same sounds: tests/golden/ears.py wrote down what those did.
//! The tests with sound need the speech models in $DIVE_HOME/models and say so when they are not there. One test at a time has them.
use std::cell::RefCell;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::{Arc, Mutex};

use dive_ears::ears::{self, BLOCK, Listener};
use dive_ears::{Calls, turn};
use dive_types::{Value, json};

fn golden(name: &str) -> Value {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden").join(name);
    serde_json::from_slice(&std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))).unwrap()
}
fn wav(name: &str) -> Vec<f32> {
    let b = std::fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../../tests/sounds/say-{name}.wav"))).unwrap();
    let mut at = 12;
    loop {
        let size = u32::from_le_bytes(b[at + 4..at + 8].try_into().unwrap()) as usize;
        if &b[at..at + 4] == b"data" {
            return b[at + 8..b.len().min(at + 8 + size)].chunks_exact(2).map(|c| i16::from_le_bytes([c[0], c[1]]) as f32 / 32768.0).collect();
        }
        at += 8 + size + size % 2;
    }
}
fn line(parts: &Value) -> Vec<f32> {
    let mut out = vec![];
    for p in parts.as_array().unwrap() {
        match p[0].as_str() {
            Some(name) => out.extend(wav(name).iter().map(|v| v * p[1].as_f64().unwrap() as f32)),
            None => out.resize(out.len() + (p[0].as_f64().unwrap() * 16000.0) as usize, 0.0),
        }
    }
    out
}
fn sound(case: &Value) -> Vec<f32> {
    if let Some(raw) = case["raw"].as_str() {
        let b = std::fs::read(format!("{}/{raw}.f32", case["folder"].as_str().unwrap())).unwrap();
        return b.chunks_exact(4).map(|c| f32::from_le_bytes(c.try_into().unwrap())).collect();
    }
    let mut a = line(&case["parts"]);
    if !case["under"].is_null() {
        a.iter_mut().zip(line(&case["under"])).for_each(|(a, b)| *a += b);
    }
    a
}
fn close(a: f64, b: f64, by: f64, what: &str) {
    assert!((a - b).abs() <= by, "{what}: {a}, Python has {b}");
}

#[test]
fn features_as_python() {
    let mut most = 0f64;
    for g in golden("small.json")["features"].as_array().unwrap() {
        let mut a = wav(g["file"].as_str().unwrap().trim_start_matches("say-"));
        a.truncate(g["upto"].as_u64().map_or(a.len(), |n| n as usize));
        a.drain(..g["from"].as_u64().unwrap() as usize);
        a.iter_mut().for_each(|v| *v *= g["gain"].as_f64().unwrap() as f32);
        let f = turn::features(&a);
        assert_eq!(f.len(), 80 * 800);
        for (row, line) in [0, 1, 17, 40, 79].iter().zip(g["spots"].as_array().unwrap()) {
            for (col, want) in (0..800).step_by(37).chain([799]).zip(line.as_array().unwrap()) {
                most = most.max((f[row * 800 + col] as f64 - want.as_f64().unwrap()).abs());
            }
        }
        for (row, want) in g["sums"].as_array().unwrap().iter().enumerate() {
            most = most.max((f[row * 800..(row + 1) * 800].iter().map(|v| *v as f64).sum::<f64>() - want.as_f64().unwrap()).abs() / 800.0);
        }
    }
    println!("features differ by {most:.7} at most");
    assert!(most < 1e-4, "{most}");
}

#[test]
fn loudness_as_python() {
    let g = golden("small.json");
    let a = wav("chat");
    for b in g["loud"].as_array().unwrap() {
        let at = b["at"].as_u64().unwrap() as usize * BLOCK;
        close(ears::loudness(&a[at..at + BLOCK]), b["loud"].as_f64().unwrap(), 1e-5, "loudness");
    }
    close(ears::loudness(&[0.0; BLOCK]), g["zeros"].as_f64().unwrap(), 1e-5, "zeros");
    close(ears::loudness(&[1.0; BLOCK]), g["ones"].as_f64().unwrap(), 1e-5, "ones");
    for l in g["levels"].as_array().unwrap() {
        let loud: Vec<f64> = l["loud"].as_array().unwrap().iter().map(|v| v.as_f64().unwrap_or(f64::NAN)).collect();
        close(ears::level(&loud), l["level"].as_f64().unwrap(), 1e-9, "level");
        assert_eq!(ears::voiced(&loud) as u64, l["voiced"].as_u64().unwrap());
    }
}

#[test]
fn names_and_choice_as_python() {
    let g = golden("small.json");
    for s in g["spell"].as_array().unwrap() {
        let list = |k: &str| s[k].as_array().unwrap().iter().map(|v| v.as_str().unwrap().to_string()).collect::<Vec<_>>();
        assert_eq!(ears::spell(&list("names"), &list("known").into_iter().collect::<HashSet<_>>()), s["out"].as_str().unwrap());
    }
    for s in g["settle"].as_array().unwrap() {
        let of = |k: &str, i: usize| s[k][i].as_str().unwrap().to_string();
        assert_eq!(ears::settle(of("in", 0), of("in", 1)), (of("out", 0), of("out", 1)));
    }
}

/// The answers Python got about the voice, in order, next to the ones from here.
#[derive(Default)]
struct Answers { left: Vec<(usize, f64)>, wrong: Option<String>, apart: Vec<f64> }

/// Plays one case and notes every call in order, as the Python script does.
fn play(l: &mut Listener, case: &Value) -> (f64, Vec<Value>) {
    struct Note { at: usize, log: Vec<Value>, level: f64 }
    let note = Rc::new(RefCell::new(Note { at: 0, log: vec![], level: 0.0 }));
    let with = case["with"].clone();
    // the calls run on the thread that plays, so handing it over is safe
    struct Here<T>(T);
    unsafe impl<T> Send for Here<T> {}
    impl<T> Here<T> { fn get(&self) -> &T { &self.0 } }
    macro_rules! noting {
        ($n:ident, |$($a:ident: $t:ty),*| $body:expr) => {{ let here = Here(note.clone()); Box::new(move |$($a: $t),*| { let mut $n = here.get().borrow_mut(); $body }) }};
    }
    let (w1, w2, w3) = (with.clone(), with.clone(), with.clone());
    l.calls = Calls {
        on_partial: noting!(n, |t: &str, f: bool| { let at = n.at; n.log.push(json!([at, "partial", t, f])) }),
        on_early: noting!(n, |t: &str, f: bool| { let at = n.at; n.log.push(json!([at, "early", t, f])) }),
        on_heard: noting!(n, |t: &str, f: bool| { let at = n.at; n.log.push(json!([at, "heard", t, f])) }),
        on_pause: noting!(n, |t: &str, f: bool| { let at = n.at; n.log.push(json!([at, "pause", t, f])); w1["wait"].as_f64() }),
        on_level: noting!(n, |v: f32| n.level += v as f64),
        worth: noting!(n, |t: &str, f: bool| {
            let at = n.at;
            n.log.push(json!([at, "worth", t, f]));
            w2["worth_if"].as_str().map_or(w2["worth"].as_bool().unwrap_or(true), |x| t.to_lowercase().contains(x))
        }),
        hints: noting!(n, | | {
            let at = n.at;
            n.log.push(json!([at, "hints"]));
            w3["hints"].as_array().map_or(vec![], |h| h.iter().map(|x| x.as_str().unwrap().to_string()).collect())
        }),
        ..Default::default()
    };
    l.expect(with["expecting"].as_bool().unwrap_or(false));
    l.forget();
    let a = sound(case);
    let hold: Vec<(usize, usize)> = with["hold"].as_array().map_or(vec![], |h| h.iter().map(|x| (x[0].as_u64().unwrap() as usize, x[1].as_u64().unwrap() as usize)).collect());
    let blocks = a.len() / BLOCK;
    for at in 0..blocks {
        note.borrow_mut().at = at;
        l.hold(hold.iter().any(|h| (h.0..h.1).contains(&at)));
        let before = note.borrow().log.len();
        l.process(&a[at * BLOCK..(at + 1) * BLOCK], 1000.0 + at as f64 * 0.032);
        // what can be asked during a call does not change until the end of the block
        for e in &mut note.borrow_mut().log[before..] {
            if matches!(e[1].as_str(), Some("heard" | "pause")) {
                e.as_array_mut().unwrap().extend([json!(l.other()), json!(l.done()), json!(l.again())]);
            }
        }
    }
    l.calls = Calls::default();
    let n = Rc::try_unwrap(note).ok().unwrap().into_inner();
    (n.level / blocks.max(1) as f64, n.log)
}
/// What differs.
fn compare(case: &Value, level: f64, log: &[Value]) -> Option<String> {
    let want = case["log"].as_array().unwrap();
    if (level - case["level"].as_f64().unwrap()).abs() > 1e-5 {
        return Some(format!("level {level}, Python has {}", case["level"]));
    }
    for i in 0..want.len().max(log.len()) {
        let (Some(w), Some(g)) = (want.get(i), log.get(i)) else { return Some(format!("call {i}: {:?}, Python has {:?}", log.get(i).map(Value::to_string), want.get(i).map(Value::to_string))) };
        let (w, g) = (w.as_array().unwrap(), g.as_array().unwrap());
        let same = w.len() == g.len() && w.iter().zip(g).enumerate().all(|(k, (w, g))| if k == 5 { (w.as_f64().unwrap() - g.as_f64().unwrap()).abs() < 2e-6 } else { w == g });
        if !same {
            return Some(format!("call {i}: {}, Python has {}", json!(g), json!(w)));
        }
    }
    None
}
fn listener() -> Option<Listener> {
    if !ears::vad_model().exists() {
        println!("NOT TESTED: there are no speech models in {}", ears::vad_model().display());
        return None;
    }
    Some(Listener::with(Calls::default(), Some(false)).unwrap()) // however busy this PC is
}

/// All recordings, and those of a folder that `tests/golden/ears.py wide` filled, when $DIVE_WIDE names one.
#[test]
fn hears_as_python() {
    let Some(mut l) = listener() else { return };
    let mut cases = golden("sounds.json").as_array().unwrap().clone();
    if let Some(folder) = std::env::var_os("DIVE_WIDE").map(PathBuf::from) {
        for f in std::fs::read_dir(&folder).unwrap().map(|f| f.unwrap().path()).filter(|f| f.extension().is_some_and(|e| e == "json")) {
            for mut c in serde_json::from_slice::<Vec<Value>>(&std::fs::read(f).unwrap()).unwrap() {
                c["folder"] = json!(folder.to_string_lossy());
                c["raw"] = c["raw"].as_str().map_or(json!(c["name"].as_str().unwrap().replacen("more ", "more/", 1).replace(' ', "-")), |r| json!(r));
                cases.push(c);
            }
        }
    }
    if let Ok(only) = std::env::var("DIVE_ONLY") {
        cases.retain(|c| c["name"].as_str().unwrap().contains(&only));
    }
    // The turn model works with whole numbers and sits on the edge: in Python its answer moves by 0.2 when the picture of the sound changes by a millionth, and
    // each version of onnxruntime rounds a little differently. So the rest is compared with the very answers Python had, unless $DIVE_OWN asks for its own.
    let own = std::env::var_os("DIVE_OWN").is_some();
    let model = l.judge.clone();
    let (mut wrong, mut calls, mut apart, mut texts, mut later) = (0, 0, vec![], 0, vec![]);
    for c in &cases {
        let left = c["judged"].as_array().unwrap().iter().rev().map(|j| (j[0].as_u64().unwrap() as usize, j[1].as_f64().unwrap())).collect();
        let answers = Arc::new(Mutex::new(Answers { left, ..Default::default() }));
        if !own {
            let (model, answers) = (model.clone(), answers.clone());
            l.judge = Arc::new(move |sound| {
                let mut a = answers.lock().unwrap();
                let Some((samples, done)) = a.left.pop() else { a.wrong = Some("asked about the voice once more than Python".into()); return 0.0 };
                if samples != sound.len() {
                    a.wrong = Some(format!("asked about {} samples of the voice, Python about {samples}", sound.len()));
                }
                a.apart.push((model(sound) - done).abs());
                done
            });
        }
        let (level, log) = play(&mut l, c);
        calls += log.len();
        let mut a = answers.lock().unwrap();
        apart.append(&mut a.apart);
        let heard = |log: &[Value]| log.iter().filter(|e| e[1] == "heard" && e[2] != "").map(|e| (e[0].as_u64().unwrap(), e[2].as_str().unwrap().to_string())).collect::<Vec<_>>();
        let (here, there) = (heard(&log), heard(c["log"].as_array().unwrap()));
        let same = here.iter().map(|h| &h.1).eq(there.iter().map(|h| &h.1));
        texts += same as usize;
        if same {
            later.extend(here.iter().zip(&there).map(|(h, t)| (h.0 as f64 - t.0 as f64) * 0.032));
        }
        match a.wrong.take().or((!own && !a.left.is_empty()).then(|| "asked less about the voice than Python".into())).or(compare(c, level, &log)) {
            None => println!("same  {} ({} calls)", c["name"], log.len()),
            Some(why) => { wrong += 1; println!("OTHER {}: {why}{}", c["name"], if same { String::new() } else { format!("\n      heard {here:?}\n      Python {there:?}") }) }
        }
    }
    println!("{} of {} the same, {calls} calls. The same sentences in {texts}", cases.len() - wrong, cases.len());
    apart.sort_by(f64::total_cmp);
    if let Some(most) = apart.last() {
        println!("its own judgement of the voice, {} times: apart {:.3} in the middle, {most:.3} at most", apart.len(), apart[apart.len() / 2]);
    }
    println!("sentences ended {:.3} s later on average, from {:.2} to {:.2}", later.iter().sum::<f64>() / later.len().max(1) as f64, later.iter().copied().fold(0.0, f64::min), later.iter().copied().fold(0.0, f64::max));
    assert!(own || wrong == 0);
}
