//! Exactly what the Python functions give, on the inputs of tests/golden/models.py.
use std::sync::Arc;

use dive_models::nemotron::{self, Flavor, Msg, Settings};
use dive_models::{chatgpt, claude, cloud, decide, http, signin};
use dive_types::{Element, Fault, Result, Value, View, json};

fn golden(name: &str) -> Vec<Value> {
    let path = format!("{}/tests/golden/{name}.json", env!("CARGO_MANIFEST_DIR"));
    serde_json::from_str(&std::fs::read_to_string(path).expect("the golden file")).expect("json")
}
fn text(v: &Value) -> &str {
    v.as_str().unwrap_or_else(|| panic!("not text: {v}"))
}
fn texts(v: &Value) -> Vec<String> {
    v.as_array().expect("list").iter().map(|x| text(x).to_string()).collect()
}
/// Numbers compare by value: Python writes 2.0 where an action was made from a float.
fn same(got: &Value, want: &Value) -> bool {
    match (got, want) {
        (Value::Number(a), Value::Number(b)) => a.as_f64() == b.as_f64(),
        (Value::Array(a), Value::Array(b)) => a.len() == b.len() && a.iter().zip(b).all(|(a, b)| same(a, b)),
        (Value::Object(a), Value::Object(b)) => a.len() == b.len() && a.iter().all(|(k, v)| b.get(k).is_some_and(|w| same(v, w))),
        (a, b) => a == b,
    }
}
macro_rules! equal {
    ($got:expr, $want:expr, $($about:tt)*) => {{
        let (got, want): (Value, &Value) = (json!($got), &$want);
        assert!(same(&got, want), "{}\n  got:  {got}\n  want: {want}", format!($($about)*));
    }};
}
fn view(v: &Value) -> View {
    let number = |x: &Value| x.as_i64().unwrap_or(0) as i32;
    let elements = v["elements"].as_array().expect("elements").iter()
        .map(|e| Element::new(text(&e[0]), text(&e[1]), (number(&e[2]), number(&e[3]), number(&e[4]), number(&e[5])), text(&e[6]))).collect();
    View { title: text(&v["title"]).into(), size: (number(&v["size"][0]) as usize, number(&v["size"][1]) as usize), origin: (number(&v["origin"][0]), number(&v["origin"][1])),
        scale: v["scale"].as_f64().expect("scale"), elements, ..Default::default() }
}

/// The view tests/golden/models.py uses for the steps.
fn standard(title: &str) -> View {
    let mut v = view(&golden("listing")[0]["view"]);
    v.title = title.into();
    v
}

#[test]
fn words_of_nemotron() {
    for row in golden("plain") {
        equal!(nemotron::plain(text(&row["in"])), row["out"], "plain {}", row["in"]);
    }
    for row in golden("words") {
        let c = text(&row["in"]);
        equal!(nemotron::beyond(c), row["beyond"], "beyond {c:?}");
        equal!(nemotron::hard(c, false), row["hard"], "hard {c:?}");
        equal!(nemotron::hard(c, true), row["talking"], "talking {c:?}");
        equal!(cloud::writes_code(c), row["code"], "code {c:?}");
        equal!(nemotron::site(c), row["site"], "site {c:?}");
    }
    for row in golden("unasked") {
        equal!(nemotron::unasked(text(&row["name"]), text(&row["role"]), text(&row["command"])), row["out"], "unasked {row}");
    }
}

#[test]
fn find_and_listing() {
    let v = standard("Profile");
    for row in golden("find") {
        let roles = texts(&row["roles"]);
        let roles: Vec<&str> = roles.iter().map(String::as_str).collect();
        match nemotron::find(text(&row["name"]), &v, &roles) {
            Ok(i) => equal!(i, row["ok"], "find {row}"),
            Err(e) => equal!(e.why, row["why"], "find {row}"),
        }
    }
    for row in golden("listing") {
        equal!(nemotron::listing(&view(&row["view"])), row["out"], "listing");
    }
}

#[test]
fn steps() {
    for row in golden("steps") {
        let v = standard(text(&row["title"]));
        let actions: Vec<Result<Value>> = row["actions"].as_array().expect("actions").iter().cloned().map(Ok).collect();
        let got: Vec<Value> = nemotron::steps(actions.into_iter(), &v, text(&row["command"]), row["talking"] == true).map(|a| a.expect("no fault")).collect();
        equal!(got, row["out"], "steps {} {:?} talking={}", row["actions"], text(&row["command"]), row["talking"]);
    }
}

#[test]
fn a_fault_in_the_reply_ends_the_steps() {
    let v = standard("Profile");
    let actions = vec![Ok(json!({"do": "press", "on": "Name"})), Err(Fault::Down("gone".into())), Ok(json!({"do": "done"}))];
    let got: Vec<Result<Value>> = nemotron::steps(actions.into_iter(), &v, "x", false).collect();
    assert_eq!(got, vec![Ok(json!({"a": "click", "id": 0})), Err(Fault::Down("gone".into()))]);
}

#[test]
fn scaled() {
    for row in golden("scaled") {
        let v = view(&row["view"]);
        let actions = match &row["action"] { Value::Array(a) => a.clone(), a => vec![a.clone()] };
        let got: Vec<Value> = cloud::scaled(actions.into_iter().map(Ok), &v, text(&row["command"]), row["grid"] == true, true).map(|a| a.expect("no fault")).collect();
        equal!(got, row["out"], "scaled {} {} grid={}", row["action"], row["command"], row["grid"]);
    }
}

#[test]
fn what_is_sent() {
    let key: nemotron::Key = Arc::new(|| "invented-key".into());
    let account = Arc::new(signin::Account::new(Some(std::env::temp_dir().join("dive-models-none"))));
    for row in golden("bodies") {
        let kind = text(&row["kind"]);
        let history: Vec<Msg> = row["history"].as_array().expect("history").iter()
            .map(|m| Msg { role: if m["role"] == "user" { "user" } else { "assistant" }, content: text(&m["content"]).into(), pictures: texts(&m["pictures"]) }).collect();
        let (said, pictures, think) = (text(&row["text"]), texts(&row["pictures"]), row["think"] == true);
        let tools = Some(row["tools"].clone()).filter(|t| !t.is_null());
        let mut full = history.clone();
        full.push(Msg { role: "user", content: said.into(), pictures: if kind == "nemotron" { vec![] } else { pictures.clone() } });
        let settings = |prompt: &str, first_word, whole| Settings { prompt: prompt.into(), first_word, whole, alone: false };
        let (body, patience, whole) = match kind {
            "nemotron" => {
                let n = nemotron::Nemotron::new(nemotron::Options { prompt: Some("SYSTEM PROMPT".into()), key: key.clone(), ..Default::default() });
                n.flavor().request(&settings("SYSTEM PROMPT", None, nemotron::WHOLE), &full, said, &pictures, think)
            }
            "chatgpt" => {
                let c = chatgpt::ChatGPT::new(account.clone(), "", "gpt-x-luna");
                c.set_search(tools, Arc::new(|_, _| {}));
                c.flavor().request(&settings(&format!("SYS {}", cloud::PIXELS), Some(20.0), 40.0), &full, said, &pictures, think)
            }
            name => {
                let system = format!("SYS\n{}\nmore", cloud::PIXELS);
                let c = cloud::Cloud::at(&system, name, key.clone(), "http://unused".into()).expect("model");
                c.set_search(tools, Arc::new(|_, _| {}));
                let about = c.about();
                let prompt = if about.grid { system.replace(cloud::PIXELS, cloud::GRID) } else { system.clone() } + if about.examples { cloud::WHOLE_COMMAND } else { "" };
                c.flavor().request(&settings(&prompt, Some(cloud::FIRST), cloud::WHOLE), &full, said, &pictures, think)
            }
        };
        equal!(body, row["body"], "body of {kind} with {} messages, tools {}", history.len(), row["tools"]);
        equal!(patience, row["patience"], "patience of {kind}");
        equal!(whole, row["whole"], "whole of {kind}");
    }
}

#[test]
fn chatgpt_choice_and_problems() {
    for row in golden("choose") {
        let models: Vec<(String, String)> = row["models"].as_array().expect("models").iter().map(|m| (text(&m[0]).into(), text(&m[1]).into())).collect();
        equal!(chatgpt::choose(&models, row["wanted"].as_str()), row["out"], "choose {row}");
    }
    let account = Arc::new(signin::Account::new(Some(std::env::temp_dir().join("dive-models-none"))));
    let c = chatgpt::ChatGPT::new(account, "", "gpt-x");
    for row in golden("problem") {
        let e = Some(&row["e"]).filter(|e| !e.is_null());
        let got = c.flavor().problem(e, row["status"].as_u64().expect("status") as u16);
        equal!(got.to_string(), row["out"], "problem {row}");
    }
}

/// What was written down on Windows, in the words of this computer.
fn here(v: &Value) -> Value { serde_json::from_str(&dive_types::here(&v.to_string())).expect("json") }

#[test]
fn what_fast_mode_says() {
    for row in golden("fast") {
        let got = claude::fast_said(text(&row["tier"]), row["state"].as_str(), row["reason"].as_str(), row["speed"].as_str());
        let got = match got { Some(why) => json!(why), None => json!("before") };
        equal!(got, here(&row["out"]), "fast {row}");
    }
}

#[test]
fn decision_questions_and_answers() {
    for row in golden("reading") {
        let k = &row["known"];
        let s = |n: &str| k[n].as_str().unwrap_or("").to_string();
        let known = decide::Known { told: if k["told"].is_null() { vec![] } else { texts(&k["told"]) }, running: k["running"] == true, asked: s("asked"), window: s("window"), call: k["call"] == true,
            called: k["called"].as_str().map(Into::into), everyday: k["everyday"] == true, since: k["since"].as_f64(), aside: k["aside"] == true };
        equal!(decide::reading(text(&row["words"]), &known).0, row["state"], "reading {k}");
    }
    let path = format!("{}/tests/golden/questions.json", env!("CARGO_MANIFEST_DIR"));
    let q: Value = serde_json::from_str(&std::fs::read_to_string(path).expect("golden")).expect("json");
    // the text of the questions, order included, was tuned
    assert_eq!(decide::READING.to_string(), here(&q["reading"][0]).to_string());
    assert_eq!(decide::HARM.to_string(), here(&q["harm"][0]).to_string());
    assert_eq!(decide::HOLDS.to_string(), here(&q["holds"][0]).to_string());
    for row in golden("gate") {
        equal!(decide::gate(text(&row["command"]), text(&row["step"]), text(&row["window"])).0, row["state"], "gate");
    }
    for row in golden("holds") {
        equal!(decide::holds(text(&row["condition"]), text(&row["title"]), text(&row["listing"])).0, row["state"], "holds");
    }
    for row in golden("read") {
        let a = row["answers"].as_object();
        let got = decide::read(a).map(|r| json!([r.dive, r.finished, r.took_back, r.level, r.quiet]));
        equal!(got, row["out"], "read {row}");
        equal!(decide::harm(a), row["harm"], "harm {row}");
        equal!(decide::r#true(a), row["true"], "true {row}");
    }
    let asked = json!({"dive": {"type": "noul"}, "level": {"type": "choice", "criteria": {"quick": "", "deep": ""}}});
    for row in golden("answers") {
        equal!(decide::read_answers(&row["reply"], &asked), row["out"], "answers {}", row["reply"]);
    }
}

#[test]
fn addresses() {
    for row in golden("urls") {
        let s = text(&row["in"]);
        equal!(http::quote_plus(s), row["quoted"], "quote {s:?}");
        equal!(http::urlencode(&[("k k", s), ("two", "2")]), row["encoded"], "encode {s:?}");
        equal!(http::parse_qsl(s), row["parsed"], "parse {s:?}");
    }
}
