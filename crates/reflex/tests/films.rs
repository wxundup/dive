//! The films of tests/golden/reflex_films.py: the games of tests/reflexes.py as Python saw them. The same reflex on the same pictures has to press the same keys at the same time and tell the same.
mod common;

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use common::{Clock, film, timed};
use dive_types::Value;

/// Python lets go of the last keys in the order of a set, which is another one at every start.
fn settled(did: &[impl AsRef<str>]) -> Vec<String> {
    let mut out: Vec<String> = did.iter().map(|d| d.as_ref().to_string()).collect();
    let end = out.last().and_then(|l| Some(l.split_once(" up ")?.1.to_string()));
    let last = out.iter().rev().take_while(|d| d.split_once(" up ").is_some_and(|p| Some(p.1) == end.as_deref())).count();
    let from = out.len() - last;
    out[from..].sort();
    out
}
fn play(folder: PathBuf) -> Vec<String> {
    let all: Value = serde_json::from_str(&std::fs::read_to_string(folder.join("films.json")).unwrap()).unwrap();
    let mut wrong = vec![];
    for game in all.as_array().unwrap() {
        let name = game["name"].as_str().unwrap();
        let film = film(&folder.join(format!("{name}.bz2")));
        let frames = game["frames"].as_u64().unwrap() as usize;
        let side = |i: usize| game["box"][i].as_i64().unwrap() as i32;
        let area = (side(0), side(1), side(2), side(3));
        for (n, run) in game["runs"].as_array().unwrap().iter().enumerate() {
            let (clock, did) = (Clock::new(), Arc::new(Mutex::new(vec![])));
            let me: Vec<f64> = run["me"].as_array().unwrap().iter().map(|v| v.as_f64().unwrap()).collect();
            let mut reflex = timed(&clock, &did, 1.0, vec![], |i, area| {
                let (at, picture) = &film[i.min(frames) - 1];
                assert_eq!(*at, area, "{name} looks at another place");
                picture.clone()
            });
            let told = reflex.run(run["code"].as_str().unwrap(), area, run["secs"].as_f64().unwrap(), (0, 0, 1280, 900), Some(&me)).unwrap_or_else(|e| format!("! {e}"));
            let keys = settled(&run["did"].as_array().unwrap().iter().map(|d| d.as_str().unwrap()).collect::<Vec<_>>());
            let did = settled(&did.lock().unwrap());
            if told != run["told"].as_str().unwrap() || did != keys {
                let first = did.iter().zip(&keys).position(|(a, b)| a != b).unwrap_or(did.len().min(keys.len()));
                wrong.push(format!("{name} {n}: {}\n   python {} {:?}\n   rust   {told} {:?}", run["code"].as_str().unwrap(), run["told"], keys.get(first..keys.len().min(first + 4)), did.get(first..did.len().min(first + 4))));
            }
            let want = run["strip"].as_u64().map(|i| &film[i as usize].1);
            let got = reflex.strip();
            if want != got.as_ref() {
                wrong.push(format!("{name} {n}: another strip, {:?} and not {:?}", got.map(|p| (p.w, p.h)), want.map(|p| (p.w, p.h))));
            }
        }
        for t in game["things"].as_array().unwrap() {
            let told = dive_reflex::things(&film[t[0].as_u64().unwrap() as usize].1);
            if told != t[1].as_str().unwrap() {
                wrong.push(format!("{name}, things in picture {}\n   python {}\n   rust   {told}", t[0], t[1]));
            }
        }
    }
    wrong
}
#[test]
fn films_as_python() {
    let own = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests").join("golden").join("films");
    let wrong = play(std::env::var_os("DIVE_WIDE").map_or(own, PathBuf::from));
    assert!(wrong.is_empty(), "{} differ:\n{}", wrong.len(), wrong.iter().take(20).cloned().collect::<Vec<_>>().join("\n"));
}
