//! How long one look takes (colors, the helper functions and the code of the reflex), on the films of the tests. The same in Python: tests/golden/reflex_speed.py
//! cargo run --release -p dive-reflex --example speed
#[path = "../tests/common/mod.rs"]
mod common;

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use common::{Clock, film, timed};
use dive_types::Value;

fn main() {
    let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("golden").join("films");
    let all: Value = serde_json::from_str(&std::fs::read_to_string(folder.join("films.json")).expect("films.json")).expect("films.json");
    for game in all.as_array().expect("films") {
        let name = game["name"].as_str().expect("name");
        let (film, run) = (film(&folder.join(format!("{name}.bz2"))), &game["runs"][0]);
        let area: Vec<i32> = game["box"].as_array().expect("box").iter().map(|v| v.as_i64().unwrap_or(0) as i32).collect();
        let mut best = Duration::MAX;
        for _ in 0..3 {
            let copying = Mutex::new(Duration::ZERO);
            let mut r = timed(&Clock::new(), &Arc::new(Mutex::new(vec![])), 1.0, vec![], |i, _| {
                let t = Instant::now();
                let p = film[i - 1].1.clone();
                *copying.lock().expect("lock") += t.elapsed();
                p
            });
            let t = Instant::now();
            let _ = r.run(run["code"].as_str().expect("code"), (area[0], area[1], area[2], area[3]), run["secs"].as_f64().expect("secs"), (0, 0, 1280, 900), None);
            let (took, looks) = (t.elapsed(), r.looks);
            drop(r);
            best = best.min((took - copying.into_inner().expect("lock")) / looks);
        }
        println!("{name:8} {:7.3} ms a look, {:6.0} a second", best.as_secs_f64() * 1e3, 1.0 / best.as_secs_f64());
    }
}
