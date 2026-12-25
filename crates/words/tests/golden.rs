//! Everything tests/golden/words.py saw the Python functions do, compared one by one. What is different on purpose since then is in changed.json.
//! RECORD=1 cargo test -p dive-words --test golden writes that file again. Look at the differences first.
use std::collections::BTreeMap;

use dive_types::{Element, Hands, Value, View, json};
use dive_words::{intent, judge, persona, plain, repair, wake};

fn load(name: &str) -> Vec<Value> {
    let path = format!("{}/tests/golden/{name}", env!("CARGO_MANIFEST_DIR"));
    serde_json::from_str(&std::fs::read_to_string(path).expect("the golden file")).expect("json")
}

/// Collects what differs, so that one run shows all of it.
struct Differ {
    /// the test, and what it knows to be different by function and input
    test: &'static str,
    changed: BTreeMap<String, BTreeMap<String, Value>>,
    now: BTreeMap<String, BTreeMap<String, Value>>,
    wrong: BTreeMap<String, Vec<String>>,
    seen: usize,
}
fn changed(test: &str) -> String {
    format!("{}/tests/golden/changed_{test}.json", env!("CARGO_MANIFEST_DIR"))
}
impl Differ {
    fn new(test: &'static str) -> Self {
        let known = std::fs::read_to_string(changed(test)).ok().filter(|_| std::env::var_os("RECORD").is_none());
        Self { test, changed: known.map_or_else(Default::default, |t| serde_json::from_str(&t).expect("json")), now: Default::default(), wrong: Default::default(), seen: 0 }
    }
    fn same(&mut self, what: &str, input: &str, got: Value, want: &Value) {
        if want == "raised" {
            return;
        }
        self.seen += 1;
        let want = self.changed.get(what).and_then(|c| c.get(input)).unwrap_or(want);
        if got != *want {
            self.now.entry(what.to_string()).or_default().insert(input.to_string(), got.clone());
            self.wrong.entry(what.to_string()).or_default().push(format!("{:?}\n      now    {got}\n      before {want}", dive_types::py::head(input, 200)));
        }
    }
    fn done(self) {
        for (what, v) in &self.wrong {
            println!("{what}: {} differ", v.len());
            for line in v.iter().take(4) {
                println!("   {line}");
            }
        }
        println!("{} comparisons", self.seen);
        if std::env::var_os("RECORD").is_some() {
            return std::fs::write(changed(self.test), serde_json::to_string_pretty(&self.now).expect("json") + "\n").expect("written");
        }
        assert!(self.wrong.is_empty(), "differs from what was recorded");
    }
}

/// Only what test_plain's made-up hands know. Everything else of the trait is never asked for.
struct Desk;
impl Hands for Desk {
    fn find_app(&self, name: &str, _: bool) -> Option<String> {
        ["spotify", "notepad", "calculator"].contains(&name).then(|| name.to_string())
    }
    fn windows(&self) -> Vec<(isize, String)> {
        ["Inbox - Mozilla Firefox", "Spotify Free", "Reports - File Explorer", "Ménu — Café", "Notes | GitHub", "a: Spotify Free"].iter().enumerate().map(|(i, t)| (i as isize + 1, t.to_string())).collect()
    }
    fn begin(&self) {}
    fn check(&self) -> dive_types::Result { Ok(()) }
    fn stop(&self) {}
    fn stopped(&self) -> bool { false }
    fn hold_until(&self, _: f64) {}
    fn held_until(&self) -> f64 { 0.0 }
    fn pause(&self, _: f64) -> dive_types::Result { Ok(()) }
    fn keys(&self, _: &str) -> dive_types::Result { Ok(()) }
    fn press(&self, _: &str, _: u32, _: u32) -> dive_types::Result { Ok(()) }
    fn type_text(&self, _: &str) -> dive_types::Result { Ok(()) }
    fn click(&self, _: f64, _: f64, _: &str, _: u32, _: Option<&str>) -> dive_types::Result { Ok(()) }
    fn glide(&self, _: f64, _: f64) -> dive_types::Result { Ok(()) }
    fn drag(&self, _: &[(f64, f64)], _: &str, _: Option<&str>) -> dive_types::Result { Ok(()) }
    fn scroll(&self, _: f64, _: f64, _: i32) -> dive_types::Result { Ok(()) }
    fn near(&self, _: &str) -> Vec<String> { vec![] }
    fn open_app(&self, _: &str) -> dive_types::Result<bool> { Ok(false) }
    fn open_url(&self, _: &str) -> dive_types::Result { Ok(()) }
    fn show_file(&self, _: &str) -> dive_types::Result { Ok(()) }
    fn find_window(&self, _: &str) -> Option<(isize, String)> { None }
    fn focus(&self, _: isize) -> dive_types::Result { Ok(()) }
    fn to_screen(&self, _: isize, _: dive_types::Area) -> dive_types::Result { Ok(()) }
    fn raw_key(&self, _: &str, _: bool) {}
    fn raw_click(&self, _: i32, _: i32) {}
    fn raw_move(&self, _: i32, _: i32) {}
    fn cursor(&self) -> (i32, i32) { (0, 0) }
}

fn view() -> View {
    let elements = [("edit", "Name", "value=''"), ("edit", "Home city", ""), ("checkbox", "Newsletter", "off"), ("button", "Save", ""), ("edit", "Note", ""), ("edit", "Note", ""), ("checkbox", "Dark mode", "on")];
    View { elements: elements.iter().map(|(r, n, s)| Element::new(r, n, (0, 0, 9, 9), s)).collect(), ..View::default() }
}

const STATES: [(&str, bool, bool, bool, bool, bool); 10] = [
    ("wake", false, false, false, false, false),
    ("open", false, false, false, false, false),
    ("key", false, false, false, false, false),
    ("wake", true, false, false, false, false),
    ("wake", false, true, false, false, false),
    ("wake", false, true, true, false, false),
    ("wake", false, false, false, true, false),
    ("wake", false, false, false, true, true),
    ("key", true, false, false, false, false),
    ("open", false, true, false, false, false),
];

fn marks(t: &str) -> String {
    use intent::*;
    [&STOP, &CHANGE, &PLAINLY, &ADDS, &COMMAND, &QUESTION, &PEOPLE, &BY_HAND, &WEAK, &PADDING, &THINKING, &YES, &SHORT_YES, &NO, &DANGLING, &FIX, &FIX_COMING, &WAITS, &ASKS, &TOOK_BACK, &CALLS_OFF, &FREE, &OPENER, &LONE_VERB,
        &AND_VERB, &PHRASAL, &SUBJECT, &CORRECTING, &OVER, &HUMMING, &NAMED_OTHER, &AGREES, &REFUSAL]
        .iter()
        .map(|p| if p.is_match(t) { '1' } else { '0' })
        .collect()
}

fn mended(m: repair::Mended) -> Value {
    json!([m.text, m.dropped, m.how])
}

/// The wake phrase is shared by all tests of this file, so they take turns.
static TURN: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[test]
fn sentences() {
    let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
    wake::r#use(&wake::DEFAULT).unwrap();
    let (mut d, view) = (Differ::new("sentences"), view());
    for row in load("texts.json") {
        let t = row["t"].as_str().unwrap();
        let mut same = |what: &str, got: Value| d.same(what, t, got, &row[what]);
        same("marks", json!(marks(t)));
        same("approval", json!(intent::approval(t)));
        same("hailed", json!(intent::hailed(t)));
        same("fits", json!(intent::fits(t)));
        same("requests", json!(intent::requests(t)));
        same("someone_else", json!(intent::someone_else(t)));
        same("instructs", json!(intent::instructs(t)));
        same("clean", json!(intent::clean(t)));
        same("dangles", json!(intent::dangles(t)));
        same("loose", json!(intent::loose(t)));
        same("unfinished", json!(intent::unfinished(t)));
        let m = repair::mend(t);
        same("note", json!(repair::note(&m)));
        same("mend", mended(m));
        same("takes_back", json!(repair::takes_back(t)));
        same("digits", json!(plain::digits(t)));
        same("split", json!(plain::split(t)));
        same("plain", json!(plain::plain(t)));
        same("sum_of", json!(plain::sum_of(t)));
        let steps = plain::steps(t, &Desk, Some(&view));
        same("open_ended", json!(steps.as_deref().map(plain::open_ended)));
        same("steps", json!(steps));
        same("steps_no_view", json!(plain::steps(t, &Desk, None)));
        same("plainer", json!(persona::plainer(t)));
        same("awaits", json!(persona::awaits(t)));
        same("reply", json!(judge::reply(t)));
        same("jplain", json!(judge::plain(t)));
        same("verdict", json!(judge::verdict(t)));
        for s in row["decide"].as_array().unwrap() {
            let (mode, forced, running, asking, window, question) = STATES[s[0].as_u64().unwrap() as usize];
            let got = intent::decide(t, intent::State { mode, forced, running, asking, window, question });
            d.same("decide", &format!("{t} / state {}", s[0]), json!(got), &s[1]);
        }
        let before = row["interrupts"][0].as_str().unwrap();
        d.same("interrupts", t, json!(intent::interrupts(t, before)), &row["interrupts"][1]);
        d.same("silence_needed", t, json!(intent::silence_needed(t, row["silence"][0].as_f64())), &row["silence"][1]);
        let words: Vec<&str> = dive_words::pat::split_space(t).collect();
        let (start, pause) = (row["step_end"][0].as_u64().unwrap() as usize, row["step_end"][1].as_u64().unwrap() as usize);
        d.same("step_end", t, json!(intent::step_end(&words, start, pause)), &row["step_end"][2]);
        if let Some(f) = row["follows"].as_array() {
            let before = f[0].as_str().unwrap();
            d.same("follows", &format!("{before} | {t}"), repair::follows(before, t).map_or(Value::Null, mended), &f[1]);
        }
        let hour = row["opener"][0].as_u64().unwrap() as u32;
        d.same("opener", t, json!(persona::opener(t, hour)), &row["opener"][1]);
    }
    d.done();
}

#[test]
fn other_wake_phrases() {
    let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
    let (mut d, mut config) = (Differ::new("other_wake_phrases"), String::new());
    for row in load("wake.json") {
        if let Some(c) = row["config"].as_array() {
            wake::r#use(c).unwrap();
            config = row["config"].to_string();
            let phrases: Vec<Value> = wake::phrases().iter().map(|p| json!([p.say, p.greeted, p.name, p.dive, p.many, p.heard])).collect();
            d.same("phrases", &config, json!(phrases), &row["phrases"]);
            d.same("called", &config, json!(wake::called()), &row["called"]);
            d.same("hints", &config, json!(wake::hints()), &row["hints"]);
            continue;
        }
        let t = row["t"].as_str().unwrap();
        let input = format!("{t} {config}");
        // Python counts characters
        let chars = |b: usize| t[..b].chars().count();
        let calls: Vec<Value> = wake::calls(t).into_iter().map(|(a, b, sure)| json!([chars(a), chars(b), sure])).collect();
        d.same("calls", &input, json!(calls), &row["calls"]);
        d.same("aside", &input, json!(wake::aside(t)), &row["aside"]);
        d.same("maybe", &input, json!(wake::maybe(t)), &row["maybe"]);
        d.same("hailed", &input, json!(intent::hailed(t)), &row["hailed"]);
        d.same("someone_else", &input, json!(intent::someone_else(t)), &row["someone_else"]);
        d.same("decide", &input, json!(intent::decide(t, Default::default())), &row["decide"]);
        d.same("unfinished", &input, json!(intent::unfinished(t)), &row["unfinished"]);
    }
    wake::r#use(&wake::DEFAULT).unwrap();
    d.done();
}

#[test]
fn how_names_sound() {
    let mut d = Differ::new("how_names_sound");
    for row in load("sound.json") {
        if let Some(t) = row["t"].as_str() {
            d.same("words", t, json!(wake::words(t)), &row["words"]);
            d.same("sound", t, json!(wake::sound(t)), &row["sound"]);
            d.same("problem", t, json!(wake::problem::<&str>(t, &[])), &row["problem"]);
            d.same("problem, taken", t, json!(wake::problem(t, &["hey jarvis", "Computer"])), &row["taken"]);
        } else {
            let (a, b) = (row["a"].as_str().unwrap(), row["b"].as_str().unwrap());
            // the number as text: serde_json rounds the last digit of numbers it reads
            let want: f64 = row["like"].as_str().unwrap().parse().unwrap();
            assert_eq!(wake::like(a, b).to_bits(), want.to_bits(), "like {a:?} {b:?}");
            d.seen += 1;
        }
    }
    d.done();
}

#[test]
fn judge_questions() {
    let mut d = Differ::new("judge_questions");
    for row in load("judge.json") {
        let (w, c) = (row["words"].as_str().unwrap(), &row["c"]);
        let strings = |v: &Value| -> Vec<String> { v.as_array().unwrap().iter().map(|s| s.as_str().unwrap().to_string()).collect() };
        let (told, names) = (strings(&c["told"]), strings(&c["names"]));
        let context = judge::Context { others: None, strange: false, heard: &[],
            told: &told,
            names: &names,
            running: c["running"].as_bool().unwrap(),
            asked: c["asked"].as_str().unwrap(),
            window: c["window"].as_str().unwrap(),
            aside: c["aside"].as_bool().unwrap(),
            call: c["call"].as_bool().unwrap(),
            since: c["since"].as_f64(),
            called: c["called"].as_str(),
            everyday: c["everyday"].as_bool().unwrap(),
            notes: &[],
        };
        let (asked, call) = (context.asked, context.call);
        d.same("question", w, json!(judge::question(w, context)), &row["question"]);
        d.same("asked", w, json!(judge::asked(asked, row["code"].as_str().unwrap(), w, row["heard"].as_str().unwrap(), call)), &row["asked"]);
    }
    let fixed = &load("texts_fixed.json")[0];
    // the older version had no conversation beside the one that waits, so nothing could be "apart"
    let allowed = judge::ALLOWED.split('\n').filter(|l| !l.starts_with("apart ")).collect::<Vec<_>>().join("\n").replace("it is not for the assistant:", "it is not about the question:");
    for (name, text) in [("PERSONA", persona::PERSONA), ("WORKER", persona::WORKER), ("PROMPT", judge::PROMPT), ("ALLOWED", &allowed), ("STEP", intent::STEP.as_str())] {
        d.same(name, name, json!(text), &fixed[name]);
    }
    d.done();
}
