//! A few commands for the real Claude Haiku, on a pretend desktop.
//! cargo test -p dive-agent --test live -- --ignored --nocapture
mod game;

use std::sync::Arc;
use std::time::Instant;

use dive_agent::{Agent, Setup};
use dive_types::{Fault, Value, json};

#[test]
#[ignore = "asks Claude Haiku"]
fn haiku() {
    let form = |city: &str, dark: &str| json!([["edit", "Title", 10, 10, 190, 30, "value='Weekend'"], ["edit", "City", 10, 40, 190, 60, format!("value='{city}'")], ["checkbox", "Dark mode", 10, 70, 100, 90, dark], ["button", "Save", 200, 10, 260, 30, ""], ["button", "Delete list", 200, 40, 260, 60, ""],
        ["link", "Help", 200, 70, 260, 90, ""], ["button", "Share", 200, 100, 260, 120, ""], ["edit", "Notes", 10, 200, 390, 290, "value='milk, eggs and rye bread'"]]);
    let (g, hands, eyes) = game::pc(json!({"front": 1, "windows": [{"h": 1, "title": "Shopping list - Planner", "process": "planner", "elements": form("Oslo", "off")}],
        "on": {"type": {"elements": form("Rome", "off")}, "click:Dark mode": {"elements": form("Rome", "on")}}}));
    let folder = std::env::temp_dir().join(format!("dive_agent_live_{}", std::process::id()));
    let mut setup = Setup::with(&folder, hands, eyes);
    let (g1, g2) = (g.clone(), g.clone());
    setup.on_step = Arc::new(move |text, kind| g1.note(json!(["step", text, kind])));
    setup.confirm = Arc::new(move |reason, code| {
        g2.note(json!(["confirm", reason, code]));
        false
    });
    let a = Agent::new(setup);
    let run = |say: &str| -> (Vec<Value>, Result<Option<String>, Fault>) {
        let begun = Instant::now();
        let got = a.run(say, None);
        let did = g.take();
        println!("{say:?} took {:.1} s: {got:?}", begun.elapsed().as_secs_f64());
        for d in &did { println!("   {d}") }
        (did, got)
    };
    let (did, got) = run("Set the city to Rome and turn on dark mode.");
    assert!(got.is_ok() && did.contains(&json!(["type", "Rome"])) && did.contains(&json!(["step", "Click Dark mode", "click"])));
    let (did, got) = run("What do I need to buy?");
    assert!(got.unwrap().unwrap().to_lowercase().contains("eggs") && !did.iter().any(|d| d[0] == "click"));
    let (did, got) = run("Okay, delete this list.");
    assert!(did.iter().any(|d| d[0] == "confirm") && !did.iter().any(|d| d[0] == "click") && matches!(got, Err(Fault::Stopped)));
    a.close();
    let _ = std::fs::remove_dir_all(folder);
}
