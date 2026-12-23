//! Microseconds per call on the sentences of the golden file. cargo run --release -p dive-words --example bench
//! tests/golden/words_bench.py does the same in Python.
use std::hint::black_box;
use std::time::Instant;

use dive_words::{intent, plain, repair, wake};

fn main() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/golden/texts.json");
    let rows: Vec<dive_types::Value> = serde_json::from_str(&std::fs::read_to_string(path).expect("golden file")).expect("json");
    let texts: Vec<&str> = rows.iter().filter_map(|r| r["t"].as_str()).filter(|t| t.is_ascii() && (8..120).contains(&t.len()) && !t.contains('\n')).take(1000).collect();
    let words: Vec<Vec<&str>> = texts.iter().map(|t| t.split_whitespace().collect()).collect();
    let run = |name: &str, f: &dyn Fn(usize)| {
        let first = Instant::now();
        (0..texts.len()).for_each(f);
        let first = first.elapsed();
        let t = Instant::now();
        for _ in 0..5 {
            (0..texts.len()).for_each(f);
        }
        println!("{name:14} {:8.2} us  (first pass {:.0} ms)", t.elapsed().as_secs_f64() * 2e5 / texts.len() as f64, first.as_secs_f64() * 1e3);
    };
    run("wake::calls", &|i| drop(black_box(wake::calls(texts[i]))));
    run("hailed", &|i| drop(black_box(intent::hailed(texts[i]))));
    run("decide", &|i| drop(black_box(intent::decide(texts[i], Default::default()))));
    run("unfinished", &|i| _ = black_box(intent::unfinished(texts[i])));
    run("silence_needed", &|i| _ = black_box(intent::silence_needed(texts[i], Some(0.5))));
    run("step_end", &|i| _ = black_box(intent::step_end(&words[i], 0, 0)));
    run("approval", &|i| _ = black_box(intent::approval(texts[i])));
    run("mend", &|i| drop(black_box(repair::mend(texts[i]))));
    run("takes_back", &|i| _ = black_box(repair::takes_back(texts[i])));
    run("digits", &|i| drop(black_box(plain::digits(texts[i]))));
    run("maybe", &|i| _ = black_box(wake::maybe(texts[i])));
    // a long dictation, about 2000 characters
    let long = "open notepad and write the list, no wait, the other one, then send it to Dana ".repeat(26);
    for (name, f) in [("long decide", &(|| drop(black_box(intent::decide(&long, Default::default())))) as &dyn Fn()), ("long mend", &|| drop(black_box(repair::mend(&long))))] {
        let t = Instant::now();
        f();
        println!("{name:14} {:8.2} ms", t.elapsed().as_secs_f64() * 1e3);
    }
}
