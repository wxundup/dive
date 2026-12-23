//! How long Dive itself takes, without the models and the windows. The same as tests/golden/agent_speed.py.
//! cargo test --release -p dive-agent --test speed -- --ignored --nocapture
mod game;

use std::sync::Arc;
use std::time::{Duration, Instant};

use dive_agent::{Agent, Setup};
use dive_types::{Value, json};

fn middle(mut all: Vec<Duration>) -> String {
    all.sort();
    let ms = |i: usize| all[i].as_secs_f64() * 1000.0;
    format!("{:.3} ms, 95% under {:.3} ms", ms(all.len() / 2), ms(all.len() * 95 / 100))
}
fn world(shot: Value) -> Value {
    let elements: Vec<Value> = (0..60).map(|i| json!(["button", format!("Control number {i}"), 10 + i % 6 * 250, 40 * (i / 6), 200 + i % 6 * 250, 40 * (i / 6) + 30, ""])).collect();
    json!({"front": 1, "windows": [{"h": 1, "title": "A window", "process": "planner", "shot": shot, "elements": elements}, {"h": 2, "title": "Another one"}]})
}

#[test]
#[ignore = "a measurement"]
fn speed() {
    let folder = std::env::temp_dir().join(format!("dive_agent_speed_{}", std::process::id()));
    for (what, say, shot) in [("words only", "press number seven now", json!([1600, 900])), ("with a picture", "what does this say", json!([2560, 1440]))] {
        let case = json!({"world": world(shot), "say": vec![say; 40], "replies": {"haiku": vec!["{\"a\":\"click\",\"id\":7}\n{\"a\":\"done\"}"; 40]}});
        let g = game::played(&case, &folder);
        let times = g.times.lock();
        let between = |from: &str, to: &str| {
            let (mut out, mut at, mut look) = (vec![], None, None);
            for (kind, t) in times.iter() {
                if kind == from { at = at.or(Some(*t)) }
                if kind == "look" { look = Some(*t) }
                if kind == "looked" && let (Some(l), Some(a)) = (look, &mut at) { *a += *t - l } // making the pretend window does not count
                if kind == to && let Some(at) = at.take() { out.push(*t - at) }
            }
            out
        };
        println!("{what}: from run to the message {}", middle(between("begin", "ask")));
        println!("{what}: from a line to the click {}", middle(between("line", "click")));
    }

    // They go on speaking after the first step is done: from their last words to the next message
    let (g, hands, eyes) = game::pc(json!({"on": {}, "front": 1, "windows": world(json!([1600, 900]))["windows"]}));
    let mut setup = Setup::with(&folder, hands, eyes);
    setup.brains = Some(game::brains(&g));
    let a = Agent::new(setup);
    let mut all = vec![];
    for i in 0..30 {
        g.times.lock().clear();
        a.speaking(true);
        let b: Arc<Agent> = a.clone();
        let work = std::thread::spawn(move || b.run("press number seven now", None));
        while !g.times.lock().iter().any(|t| t.0 == "ask") { std::thread::sleep(Duration::from_millis(1)) }
        std::thread::sleep(Duration::from_millis(40 + i % 7)); // it has nothing to do by now and waits
        let at = Instant::now();
        a.hear("and then number eight", true);
        let _ = work.join();
        all.push(g.times.lock().iter().filter(|t| t.0 == "ask").nth(1).expect("a second message").1 - at);
    }
    println!("from their next words to the message {}", middle(all));
    let _ = std::fs::remove_dir_all(folder);
}
