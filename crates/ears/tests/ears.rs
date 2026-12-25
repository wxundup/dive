//! The parts that came from the Python ears do the same on the same sounds, and the whole still hears what it heard before.
//! The tests with sound need the speech models in $DIVE_HOME/models and say so when they are not there. One test at a time has them.
use std::cell::RefCell;
use std::collections::HashSet;
use std::path::Path;
use std::rc::Rc;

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

/// Plays one case and gives the sentences it heard.
fn play(l: &mut Listener, case: &Value) -> Vec<String> {
    let heard = Rc::new(RefCell::new(vec![]));
    let with = case["with"].clone();
    // the calls run on the thread that plays, so handing it over is safe
    struct Here<T>(T);
    unsafe impl<T> Send for Here<T> {}
    impl<T> Here<T> { fn get(&self) -> &T { &self.0 } }
    let (wait, with2, with3, note) = (with["wait"].as_f64(), with.clone(), with.clone(), Here(heard.clone()));
    l.calls = Calls {
        on_heard: Box::new(move |t: &str, _| if !t.is_empty() { note.get().borrow_mut().push(t.to_string()) }),
        on_pause: Box::new(move |_: &str, _| wait),
        worth: Box::new(move |t: &str, _| with2["worth_if"].as_str().map_or(with2["worth"].as_bool().unwrap_or(true), |x| t.to_lowercase().contains(x))),
        hints: Box::new(move || with3["hints"].as_array().map_or(vec![], |h| h.iter().map(|x| x.as_str().unwrap().to_string()).collect())),
        ..Default::default()
    };
    l.expect(with["expecting"].as_bool().unwrap_or(false));
    l.forget();
    let a = sound(case);
    let hold: Vec<(usize, usize)> = with["hold"].as_array().map_or(vec![], |h| h.iter().map(|x| (x[0].as_u64().unwrap() as usize, x[1].as_u64().unwrap() as usize)).collect());
    for (at, block) in a.as_chunks::<BLOCK>().0.iter().enumerate() {
        l.hold(hold.iter().any(|h| (h.0..h.1).contains(&at)));
        l.process(block, 1000.0 + at as f64 * 0.032);
    }
    l.calls = Calls::default();
    Rc::try_unwrap(heard).ok().unwrap().into_inner()
}
fn listener() -> Option<Listener> {
    if !ears::vad_model().exists() {
        println!("NOT TESTED: there are no speech models in {}", ears::vad_model().display());
        return None;
    }
    Some(Listener::with(Calls::default(), Some(dive_ears::speech::Speed::Fast)).unwrap()) // however busy this PC is
}

/// Every recording, with what is left of a sentence, talk beside it, a video, soft and loud voices: the words it took for theirs, next to those of the last time ($RECORD writes
/// them down). The models sit on the edge here and there, so one word in ten may differ.
#[test]
fn hears_what_it_heard_before() {
    let Some(mut l) = listener() else { return };
    let mut cases = golden("sounds.json");
    let (record, only, mut wrong) = (std::env::var_os("RECORD").is_some(), std::env::var("DIVE_ONLY").unwrap_or_default(), 0);
    for c in cases.as_array_mut().unwrap().iter_mut().filter(|c| c["name"].as_str().unwrap().contains(&only)) {
        let heard = play(&mut l, c);
        let before: Vec<String> = c["heard"].as_array().map_or(vec![], |h| h.iter().map(|t| t.as_str().unwrap().to_string()).collect());
        let words = |t: &[String]| dive_words::judge::plain(&t.join(" "));
        if words(&heard) != words(&before) {
            let like = dive_types::difflib::ratio(&words(&heard), &words(&before));
            wrong += (like < 0.9) as usize;
            println!("{} {}: {like:.2}\n      now    {heard:?}\n      before {before:?}", if like < 0.9 { "OTHER" } else { "near " }, c["name"]);
        }
        if record { c["heard"] = json!(heard) }
    }
    if record { std::fs::write(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden/sounds.json"), serde_json::to_string_pretty(&cases).unwrap() + "\n").unwrap(); return }
    assert!(wrong == 0, "{wrong} differ");
}
