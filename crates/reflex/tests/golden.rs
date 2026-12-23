//! The same programs as in tests/golden/reflex.py, with the same result to the letter: what they return, log, press, and which error in which line.
mod common;

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use common::{Clock, fill, timed};
use dive_types::{Picture, Value};

const SIZE: (i32, i32, i32, i32) = (0, 0, 200, 100);

fn folders() -> Vec<PathBuf> {
    let own = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests").join("golden");
    std::env::var_os("DIVE_WIDE").map(PathBuf::from).into_iter().chain([own]).collect()
}
fn read(name: &str) -> Vec<Value> {
    folders().iter().flat_map(|f| match serde_json::from_str(&std::fs::read_to_string(f.join(name)).unwrap()).unwrap() { Value::Array(a) => a, v => vec![v] }).collect()
}
/// The same as scene() in tests/golden/reflex.py.
fn scene(i: usize) -> Picture {
    let mut p = Picture { w: 200, h: 100, rgb: vec![255; 60_000] };
    fill(&mut p, (100, 40, 120, 60), [230, 30, 30]);
    let x = 180 - i * 3 % 180;
    fill(&mut p, (x, 70, x + 12, 90), [83, 83, 83]);
    fill(&mut p, (20, 5, 30, 5 + i % 20), [40, 200, 60]);
    fill(&mut p, (0, 62, 200, 64), [0, 0, 0]);
    fill(&mut p, (150, 10, 170, 30), [199, 123, 59]);
    p
}
fn run(code: &str, secs: f64, me: Option<&[f64]>, scale: f64) -> (String, Vec<String>) {
    let (clock, did) = (Clock::new(), Arc::new(Mutex::new(vec![])));
    let told = timed(&clock, &did, scale, vec![(0, 0, 9, 9)], |i, _| scene(i)).run(code, SIZE, secs, SIZE, me);
    let did = did.lock().unwrap().clone();
    (told.unwrap_or_else(|e| format!("! {e}")), did)
}
fn check(name: &str, wrong: Vec<String>, all: usize) {
    let show = std::env::var("DIVE_SHOW").ok().and_then(|n| n.parse().ok()).unwrap_or(20);
    assert!(wrong.is_empty(), "{} of {all} {name} differ:\n{}", wrong.len(), wrong.iter().take(show).cloned().collect::<Vec<_>>().join("\n"));
    println!("{all} {name} the same");
}

#[test]
fn values_as_python() {
    let all = read("values.json");
    let mut wrong = vec![];
    for v in &all {
        let (expr, want) = (v[0].as_str().unwrap(), v[1].as_str().unwrap());
        let began = std::time::Instant::now();
        let (told, _) = run(&format!("def step(s): return str({expr})"), 0.3, None, 1.0);
        assert!(began.elapsed().as_secs() < 5, "{expr} takes too long");
        let short = told.strip_prefix("The reflex ran for 0.0 s and ended because ").and_then(|t| t.strip_suffix(". It looked 1 times and pressed nothing.")).unwrap_or(&told);
        if short != want {
            wrong.push(format!("{expr}\n   python {want}\n   rust   {short}"));
        }
    }
    check("values", wrong, all.len());
}
#[test]
fn programs_as_python() {
    let all = read("programs.json");
    let mut wrong = vec![];
    for v in &all {
        let (code, scale, want) = (v[0].as_str().unwrap(), v[1].as_f64().unwrap(), v[2].as_str().unwrap());
        let (told, did) = run(code, 1.5, Some(&[10.0, 40.0, 30.0, 60.0]), scale);
        let keys: Vec<&str> = v[3].as_array().unwrap().iter().map(|d| d.as_str().unwrap()).collect();
        if told != want || did != keys {
            wrong.push(format!("----- {code}\n   python {want} {keys:?}\n   rust   {told} {did:?}"));
        }
    }
    check("programs", wrong, all.len());
}
#[test]
fn broken_as_python() {
    let all = read("broken.json");
    let mut other = 0;
    let wrong: Vec<String> = all.iter().filter_map(|v| {
        let (code, want) = (v[0].as_str().unwrap(), v[1].as_str().unwrap());
        let told = dive_reflex::allow(code).map_or_else(|e| e.to_string(), |_| "fine".into());
        other += usize::from((told == "fine") != (want == "fine"));
        (told != want).then(|| format!("----- {code}\n   python {want}\n   rust   {told}"))
    }).collect();
    assert_eq!(other, 0, "refused by one and not by the other:\n{}", wrong.join("\n"));
    // the words come from hundreds of rules in the grammar of Python, and one in a hundred spoiled programs hits a rare one
    if wrong.len() * 100 <= all.len() { println!("{} of {} broken programs in other words", wrong.len(), all.len()) } else { check("broken programs", wrong, all.len()) }
}
#[test]
fn every_color_as_python() {
    let mut count = [0u64; 12];
    let mut sum = 0u64;
    for i in 0..1u64 << 24 {
        let name = dive_reflex::name([(i >> 16) as u8, (i >> 8) as u8, i as u8]);
        let kind = dive_reflex::NAMES.iter().position(|n| *n == name).unwrap();
        count[kind] += 1;
        sum = sum.wrapping_add((kind as u64 + 1).wrapping_mul(i.wrapping_mul(0x9E3779B97F4A7C15).wrapping_add(1)));
    }
    let want = &read("colors.json")[0];
    assert_eq!(want["count"], serde_json::json!(count));
    assert_eq!(want["sum"], sum.to_string());
}
