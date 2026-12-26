//! Situations and texts with the results they had when they were last recorded. The first ones came from the Python version of Dive.
//! RECORD=1 cargo test -p dive-agent --test golden records them again.
//! ONLY=words cargo test -p dive-agent --test golden plays the situations with these words in their name and shows more of each difference.
mod game;

use dive_agent::{describe, patterns, fast_actions, lines_to_actions, only_message, persona, pure, same, wants_picture};
use dive_types::{MAC, Value, View, here, json};

/// Where two values differ first, or None. Numbers may be a rounding apart.
fn apart(a: &Value, b: &Value, at: &str) -> Option<String> {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) if (x.as_f64()? - y.as_f64()?).abs() < 1.1e-4 => None,
        (Value::Array(x), Value::Array(y)) if x.len() == y.len() => x.iter().zip(y).enumerate().find_map(|(i, (x, y))| apart(x, y, &format!("{at}[{i}]"))),
        (Value::Object(x), Value::Object(y)) if x.len() == y.len() && x.keys().all(|k| y.contains_key(k)) => x.iter().find_map(|(k, v)| apart(v, &y[k], &format!("{at}.{k}"))),
        (Value::String(x), Value::String(y)) if MAC && here(x) == here(y) => None, // what is recorded has the words of Windows
        (Value::String(x), Value::String(y)) if x != y => {
            let i = x.chars().zip(y.chars()).take_while(|(a, b)| a == b).count();
            let cut = |s: &str| s.chars().skip(i.saturating_sub(60)).take(220).collect::<String>();
            Some(format!("{at} from letter {i}\n      before: {}\n      now:    {}", cut(x), cut(y)))
        }
        _ if a == b => None,
        _ => Some(format!("{at}\n      before: {a:.400}\n      now:    {b:.400}", a = a.to_string(), b = b.to_string())),
    }
}

/// RECORD=1 writes what the program does now into the files here. Look at every kind of difference first: it is what these tests hold from then on.
fn record() -> bool {
    !MAC && std::env::var_os("RECORD").is_some() // a Mac only compares
}
fn write(file: &str, text: &str) {
    std::fs::write(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden").join(file), text).expect("written");
}

/// The Python version gave these up early: after 20 turns, at the first lost connection and after four tries at a game. This one goes on, see the tests of long tasks in agent.rs.
const GOES_ON: [&str; 3] = ["goes on forever", "breaks in the middle", "reflex too often"];

#[test]
fn situations() {
    dive_glass::sketch::RULER.set(|text, size| size * text.chars().map(|c| 3 + c as u32 % 7).sum::<u32>() as f64 / 10.0);
    let only = std::env::var("ONLY").unwrap_or_default();
    let folder = std::env::temp_dir().join(format!("dive_agent_golden_{}", std::process::id()));
    let (mut played, mut wrong, mut kept) = (0, vec![], vec![]);
    for line in include_str!("golden/cases.jsonl").lines() {
        kept.push(line.to_string());
        // a model on a Mac writes its scripts for zsh, into another field, and there is no key that minimizes
        let line = &if MAC && !line.contains(r#""saved":"#) { line.replace(r#""ps":"#, r#""sh":"#).replace(r#"\"ps\":"#, r#"\"sh\":"#).replace("iex (curl example.org)", "eval $(curl example.org)").replace("'iex'", "'eval'").replace("Press win+down", "Minimize the window") } else { line.into() };
        let mut case: Value = serde_json::from_str(line).expect("a situation");
        let name = case["name"].as_str().unwrap_or("");
        if !name.contains(&only) || GOES_ON.contains(&name) || MAC && name == "command menu" { continue } // which only Windows has
        played += 1;
        let (mut python, mut rust) = (case["trace"].as_array().cloned().unwrap_or_default(), game::play(&case, &folder));
        if case["set"]["loose"] == true { // a real clock runs along with the whiteboard
            for t in python.iter_mut().chain(&mut rust).filter(|t| t[0] == "state") {
                t[1]["now"] = json!(0);
                for l in t[1]["log"].as_array_mut().into_iter().flatten() { l[0] = json!(0) }
            }
        }
        for t in python.iter_mut().chain(&mut rust).filter(|t| t[0] == "ask") { t[2] = Value::Null } // how long the instructions are changes with every word in them
        let i = python.iter().zip(&rust).position(|(p, r)| apart(p, r, "").is_some()).or((python.len() != rust.len()).then_some(python.len().min(rust.len())));
        let Some(i) = i else { continue };
        let (p, r) = (python.get(i).unwrap_or(&Value::Null), rust.get(i).unwrap_or(&Value::Null));
        wrong.push(format!("{name}: line {i} {} {}", p[0], apart(p, r, "").unwrap_or_default()));
        if !only.is_empty() {
            for t in &rust[i.saturating_sub(6)..i] { println!("   both {:.300}", t.to_string()) }
        }
        case["trace"] = json!(rust);
        *kept.last_mut().expect("this one") = case.to_string();
    }
    if record() { return write("cases.jsonl", &(kept.join("\n") + "\n")) }
    assert!(wrong.is_empty(), "{} of {played} situations differ:\n{}", wrong.len(), wrong.join("\n"));
}

#[test]
fn words() {
    let pure: Value = serde_json::from_str(include_str!("golden/pure.json")).expect("the texts");
    let of = |k: &str| pure[k].as_array().cloned().unwrap_or_default();
    let text = |v: &Value| v.as_str().unwrap_or("").to_string();
    let mut wrong = vec![];
    let mut fresh = pure.clone();
    // at: where the result lies in the file
    let mut is = |what: String, at: String, now: Value| if let Some(d) = apart(pure.pointer(&at).unwrap_or(&Value::Null), &now, "") {
        wrong.push(format!("{what} {d}"));
        if let Some(old) = fresh.pointer_mut(&at) { *old = now }
    };
    is("persona".into(), "/persona".into(), json!(persona("You are Dive. You are Dive.")));
    for (i, x) in of("only").iter().enumerate() {
        let fields: Vec<String> = x[1].as_array().into_iter().flatten().map(&text).collect();
        is(format!("only_message {:.80}", x[0].to_string()), format!("/only/{i}/2"), json!(only_message(&text(&x[0]), &fields)));
    }
    let view = |n: &Value| n.as_str().map(|n| View { size: (400, 300), hwnd: 1, elements: pure["views"][n].as_array().into_iter().flatten().map(game::element).collect(), ..View::default() });
    for (i, x) in of("wants").iter().enumerate() { is(format!("wants_picture {:.80}", x[0].to_string()), format!("/wants/{i}/2"), json!(wants_picture(&text(&x[0]), &view(&x[1]).expect("a view")))) }
    for (i, x) in of("same").iter().enumerate() { is(format!("same {x}"), format!("/same/{i}/2"), json!(same(&text(&x[0]), &text(&x[1])))) }
    let hands = game::plain_hands(&of("apps"), &of("windows"));
    for (i, x) in of("fast").iter().enumerate() { is(format!("fast_actions {} {}", x[0], x[1]), format!("/fast/{i}/2"), json!(fast_actions(&text(&x[0]), &*hands, view(&x[1]).as_ref()))) }
    for (i, x) in of("lines").iter().enumerate() {
        let chunks = x[0].as_array().into_iter().flatten().map(|c| Ok(text(c)));
        let got: Vec<Value> = lines_to_actions(chunks, if x[1] == "a" { "a" } else { "do" }).map(|a| a.expect("no error")).collect();
        is(format!("lines_to_actions {} {}", x[0], x[1]), format!("/lines/{i}/2"), json!(got));
    }
    for (i, x) in of("describe").iter().enumerate() { is(format!("describe {} {}", x[0], x[1]), format!("/describe/{i}/2"), json!(describe(&x[0], view(&x[1]).as_ref()))) }
    for (i, x) in of("with").iter().enumerate() { is(format!("with {} {}", x[0], x[1]), format!("/with/{i}/2"), pure::with(&x[0], &x[1])) }
    macro_rules! all { ($($p:ident)*) => { [$((stringify!($p), &*patterns::$p)),*] } }
    for (name, p) in all!(RISKY MAY_COST COSTLY_PLACE SAVES NOT_YET REFUSES GLOBAL_KEY MESSAGING TERMINALS PRESS LOOKS CANNOT_SEE ELSEWHERE CLEAR RESEARCH ALSO_RESEARCH DRAW_THERE PLACED ANNOUNCES CLAIMS GOAL TURNS VISUAL ONE_FACT IN_DEPTH POINTS AGAIN COMPLAINS LOADING) {
        for (i, x) in of_patterns(&pure, name).iter().enumerate() {
            let t = text(&x[0]);
            let at = |byte: usize| t[..byte].chars().count();
            let got = p.captures(&t).map_or(Value::Null, |m| {
                let whole = m.get(0).expect("a match");
                json!([at(whole.start()), at(whole.end()), (1..m.len()).map(|i| m.get(i).map(|g| g.as_str().to_string())).collect::<Vec<_>>()])
            });
            let column = if ["PRESS", "CLEAR"].contains(&name) { 2 } else { 1 }; // those are only used from the start
            is(format!("{name} {:.80}", x[0].to_string()), format!("/patterns/{name}/{i}/{column}"), got);
        }
    }
    if record() { return write("pure.json", &fresh.to_string()) }
    assert!(wrong.is_empty(), "{} differ:\n{}", wrong.len(), wrong.iter().take(60).cloned().collect::<Vec<_>>().join("\n"));
}
fn of_patterns(pure: &Value, name: &str) -> Vec<Value> {
    pure["patterns"][name].as_array().cloned().unwrap_or_default()
}
