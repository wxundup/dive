//! `facts [model] [out=cards.json] [only=words]`: questions about today, answered by the real models with the real web. What counts: how long it takes from the end
//! of the words to the picture, that nothing opened in front of them, and that nothing was said about looking. The numbers themselves are printed to be read.
//! The cards go into a file, which `cargo run -p dive-glass --example shape -- <folder> cards:<file>` draws.
use std::sync::Arc;

use dive_agent::{Agent, Setup, web::Web};
use dive_types::{Element, Result, View, Value, json, now};
use parking_lot::Mutex;

use crate::pretend::{FakeEyes, FakeHands, Pretend};
use crate::util::{Args, median, temp, untemp};

/// What they ask, and the kinds of picture that would do.
const ASKED: [(&str, &str); 22] = [
    ("what's the weather", "days"), ("what's the weather in Porto this week", "days"), ("what's the weather like in Tokyo tomorrow", "line days"), ("do I need an umbrella in London today", "line days"), ("is it colder in Oslo or in Helsinki right now", "bars"),
    ("wie wird das Wetter morgen in Berlin", "line days"), ("how much is bitcoin right now", "number"), ("what's 250 dollars in euros", "number"), ("what's the price of ethereum in euros", "number"),
    ("did Arsenal win their last game", "score"), ("who won the last Lakers game and what was the score", "score"), ("what's happening in the world today", "steps"), ("when does the Louvre open tomorrow", "clock icon number"),
    ("who is the prime minister of Japan", "photo icon"), ("how many people live in Iceland", "number"), ("show me what a pangolin looks like", "photo"), ("when is the next SpaceX launch", "clock icon number"), ("what's the newest version of Rust", "number"),
    ("how tall is the Burj Khalifa", "number bars photo"), ("what's Nvidia stock at", "number"), ("what time is sunset in Lisbon today", "clock"), ("how old is Keanu Reeves", "number photo"),
];

/// A PC with a note open, on which anything that opens is written down.
#[derive(Default)]
struct Desk { opened: Mutex<Vec<String>> }
impl Pretend for Desk {
    fn apps(&self) -> Vec<String> { vec!["Notepad".into(), "Chrome".into()] }
    fn click(&self, _: f64, _: f64, _: &str, _: u32) -> Result { Ok(()) }
    fn keys(&self, _: &str) -> Result { Ok(()) }
    fn type_text(&self, _: &str) -> Result { Ok(()) }
    fn open_app(&self, name: &str, _: Option<String>) -> Result<bool> { self.opened.lock().push(name.into()); Ok(false) }
    fn open_url(&self, url: &str) -> Result { self.opened.lock().push(url.into()); Ok(()) }
    fn windows(&self) -> Vec<(isize, String)> { vec![(1, "garden plan.txt - Notepad".into())] }
    fn focus(&self, _: isize) {}
    fn look(&self) -> View {
        let e = |role: &str, name: &str, x: i32, y: i32| Element::new(role, name, (x, y, x + 80, y + 24), "");
        View { hwnd: 1, title: "garden plan.txt - Notepad".into(), elements: vec![e("menuitem", "File", 10, 10), e("menuitem", "Edit", 60, 10), e("menuitem", "View", 110, 10), e("document", "Text editor", 10, 60)], size: (1568, 882), scale: 1.0, at: now(), screen: 1, ..Default::default() }
    }
    fn front(&self) -> isize { 1 }
    fn title(&self, _: isize) -> String { "garden plan.txt - Notepad".into() }
    fn size(&self) -> (i32, i32) { (1568, 882) }
    fn name_at(&self, _: i32, _: i32) -> Option<String> { None }
}

pub fn run(args: &Args) -> bool {
    let folder = temp("dive_facts_");
    let desk = Arc::new(Desk::default());
    let steps: Arc<Mutex<Vec<String>>> = Arc::default();
    let shown = steps.clone();
    let mut setup = Setup::with(&folder, Arc::new(FakeHands::new(desk.clone())), Arc::new(FakeEyes(desk.clone())));
    setup.model = args.0.iter().find(|a| !a.contains('=')).cloned().unwrap_or("auto".into());
    setup.on_step = Arc::new(move |text, _| shown.lock().push(text.into()));
    let looked: Arc<Mutex<Vec<String>>> = Arc::default();
    let (real, pages) = (Web::real(), looked.clone());
    let read = real.read.clone();
    setup.pc.web = Web { read: Arc::new(move |urls, q, stop| { let at = now(); let got = read(urls, q, stop); pages.lock().push(format!("{:.2} s, {} of {}: {}", now() - at, got.as_ref().map_or(0, Vec::len), urls.len(), urls.join(" "))); got }), ..real };
    let agent = Agent::new(setup);
    let only = args.value("only").to_lowercase();
    agent.spare().inspect(|b| { b.warm(30.0); });
    let (mut took, mut cards, mut good, mut n) = (vec![], vec![], 0, 0);
    for (asked, kinds) in ASKED.iter().filter(|(a, _)| a.to_lowercase().contains(&only)) {
        steps.lock().clear();
        looked.lock().clear();
        desk.opened.lock().clear();
        let at = now();
        let said = agent.run(asked, None);
        let t = now() - at;
        let card = agent.card().unwrap_or(Value::Null);
        let said = match said { Ok(s) => s.unwrap_or_default(), Err(e) => format!("ERROR {e}") };
        let views: Vec<Value> = card["views"].as_array().cloned().unwrap_or_else(|| if card["view"].is_null() { vec![] } else { vec![card["view"].clone()] });
        let has: Vec<String> = views.iter().map(|v| v["kind"].as_str().unwrap_or("").to_string()).collect();
        let opened = desk.opened.lock().clone();
        let tells = dive_types::re!(r"(?i)\b(?:search|look(?:ed|ing)? (?:it )?up|according to|https?:|cannot|can't|couldn't|not sure|don't know)").is_match(&said).unwrap_or(false);
        let ok = opened.is_empty() && !tells && has.iter().any(|h| kinds.split(' ').any(|k| k == h));
        (good, n) = (good + usize::from(ok), n + 1);
        took.push(t);
        println!("{} {t:5.2} s  {asked}\n       {said:?} [{}]{}", if ok { "ok    " } else { "FAILED" }, has.join(", "), if opened.is_empty() { String::new() } else { format!(" OPENED {opened:?}") });
        for l in looked.lock().iter() { println!("       {l}") }
        if !steps.lock().is_empty() { println!("       steps: {:?}", steps.lock()) }
        cards.push(json!({"asked": asked, "card": card}));
        if said.contains("hit your") { println!("the plan is used up, so this ends here"); break }
    }
    if !args.value("out").is_empty() { let _ = std::fs::write(args.value("out"), json!(cards).to_string()); }
    println!("facts: {good} of {n} right, {:.2} s in the middle, {:.2} s at most", median(&took), took.iter().copied().fold(0.0, f64::max));
    agent.close();
    untemp(&folder);
    good == n
}
