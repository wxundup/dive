//! The cases of tests/test_decide.py: decide.rs without a network, every request goes to a small server here that answers, stalls, refuses or hangs up.
mod common;

use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use common::{Reply, Server, serve};
use dive_models::decide::{self, Answers, Decider};
use dive_types::{Value, json};

const KEY: &str = "sk-or-v1-invented0000SECRET0000";

#[derive(Clone)]
enum How {
    Ok,
    Slow(f64),
    Status(u16, Vec<(String, String)>),
    Raw(Vec<u8>),
    Answers(Value),
    HangUp,
    ThenClose,
}

struct World {
    server: Server,
    plan: Arc<Mutex<Vec<How>>>,
    seen: Arc<Mutex<Vec<(Value, String, String)>>>,
    /// the model every request of the test must name
    model: Option<&'static str>,
}

fn answers(questions: &Value, value: f64) -> Value {
    let mut out = json!({});
    for (name, q) in questions.as_object().unwrap() {
        out[name] = if q["type"] == "choice" {
            let keys: Vec<&String> = q["criteria"].as_object().unwrap().keys().collect();
            let p: serde_json::Map<String, Value> = keys.iter().enumerate().map(|(i, k)| (k.to_string(), json!(if i == 0 { value } else { (1.0 - value) / (keys.len() - 1).max(1) as f64 }))).collect();
            json!({"choice": keys[0], "probabilities": p})
        } else {
            json!({"noul": value})
        };
    }
    out
}

fn world() -> World {
    let plan: Arc<Mutex<Vec<How>>> = Default::default();
    let seen: Arc<Mutex<Vec<(Value, String, String)>>> = Default::default();
    let (p, s) = (plan.clone(), seen.clone());
    let server = serve(move |r| {
        let body = r.json();
        s.lock().unwrap().push((body.clone(), r.headers.get("authorization").cloned().unwrap_or_default(), r.path.clone()));
        let how = { let mut p = p.lock().unwrap(); if p.is_empty() { How::Ok } else { p.remove(0) } };
        let q = &body["questions"];
        let value = body["state"]["n"].as_f64(); // a test can say which number it wants back, to tell answers apart
        let good = |value: f64| json!({"answers": answers(q, value)}).to_string().into_bytes();
        match how {
            How::Ok => common::ok(good(value.unwrap_or(0.9))),
            How::Slow(t) => Reply::Sleep(Duration::from_secs_f64(t), Box::new(common::ok(good(0.11)))),
            How::Status(code, headers) => Reply::Send(code, headers, json!({"error": {"code": code, "message": format!("no, key {KEY}")}}).to_string().into_bytes()),
            How::Raw(body) => common::ok(body),
            How::Answers(a) => common::ok(json!({"answers": a}).to_string()),
            How::HangUp => Reply::HangUp,
            How::ThenClose => Reply::ThenClose(200, good(0.9)),
        }
    });
    World { server, plan, seen, model: None }
}

/// Every request of a test is checked when it ends.
impl Drop for World {
    fn drop(&mut self) {
        if std::thread::panicking() {
            return;
        }
        for (body, auth, path) in self.seen.lock().unwrap().iter() {
            assert_eq!(body["provider"]["data_collection"], "deny", "a request without data_collection: deny");
            assert_eq!(body["model"], self.model.unwrap_or(decide::FREE));
            assert_eq!((auth.as_str(), path.as_str()), (format!("Bearer {KEY}").as_str(), "/api/v1/decisions"));
        }
    }
}

impl World {
    fn url(&self) -> String {
        self.server.url.clone() + "/api/v1/decisions"
    }
    fn decider(&self, model: Option<&str>) -> Decider {
        Decider::at(model, Arc::new(|| Ok(KEY.into())), self.url())
    }
    fn free(&self) -> Decider {
        self.decider(Some(decide::FREE))
    }
    fn plan(&self, how: How, times: usize) {
        *self.plan.lock().unwrap() = vec![how; times];
    }
    fn calls(&self) -> usize {
        self.seen.lock().unwrap().len()
    }
}
fn q() -> Value {
    json!({"dive": {"type": "noul", "instructions": "Is it for the assistant?"}, "level": {"type": "choice", "instructions": "How hard?", "criteria": {"quick": "a step", "deep": "long work"}}})
}
fn state() -> Value {
    json!({"newest_words": "open the calculator"})
}
fn ask(d: &Decider) -> Option<Answers> {
    d.ask(&state(), &q(), 1.2)
}
fn good(got: Option<Answers>, value: f64) {
    let got = got.expect("an answer");
    assert!((got["dive"].as_f64().unwrap() - value).abs() < 1e-9, "{got:?}");
    assert_eq!(got["level"][0], "quick");
    assert!((got["level"][1].as_f64().unwrap() - value).abs() < 1e-9);
}
fn no_key_in(d: &Decider) {
    let said = format!("{:?}", d.problem());
    assert!(!said.contains(KEY) && !said.contains("SECRET"));
}
fn short_problem(d: &Decider) {
    let p = d.problem().expect("a problem");
    assert!(!p.is_empty() && p.len() <= 160, "{p}");
    no_key_in(d);
}

#[test]
fn answers_and_what_is_sent() {
    let w = world();
    let d = w.free();
    good(ask(&d), 0.9);
    assert_eq!(w.calls(), 1);
    let sent = w.seen.lock().unwrap()[0].0.clone();
    assert_eq!((&sent["state"], &sent["questions"]), (&state(), &q()));
    assert_eq!((d.problem(), d.today()), (None, 1));
}

#[test]
fn free_is_the_default() {
    assert!(decide::FREE.ends_with(":free"));
    let w = world();
    let d = w.free();
    for _ in 0..3 {
        ask(&d);
    }
}

#[test]
fn a_failure_never_moves_to_the_paid_model() {
    let w = world();
    let d = w.free();
    for how in [How::Status(429, vec![]), How::Status(500, vec![]), How::Status(404, vec![]), How::HangUp, How::HangUp, How::HangUp] {
        w.plan(how, 3);
        ask(&d);
    }
    // every request is checked at the end: all of them named the free model
}

#[test]
fn jev_only_when_chosen() {
    let mut w = world();
    w.model = Some(decide::JEV);
    good(ask(&w.decider(Some(decide::JEV))), 0.9);
}

#[test]
fn off_sends_nothing() {
    let w = world();
    let d = w.decider(None);
    assert_eq!((ask(&d), d.problem()), (None, None));
    d.warm();
    assert_eq!(w.calls(), 0);
}

#[test]
fn no_key() {
    let w = world();
    let d = Decider::at(Some(decide::FREE), Arc::new(|| Ok(String::new())), w.url());
    assert_eq!(ask(&d), None);
    assert_eq!(d.problem().as_deref(), Some("The decision model needs an OpenRouter key"));
    assert_eq!(w.calls(), 0);
    let unreadable = Decider::at(Some(decide::FREE), Arc::new(|| dive_types::failed("locked")), w.url());
    assert_eq!(unreadable.problem().as_deref(), Some("The OpenRouter key could not be read"));
}

#[test]
fn no_network() {
    let d = Decider::at(Some(decide::FREE), Arc::new(|| Ok(KEY.into())), "http://127.0.0.1:1/api/v1/decisions".into());
    let began = Instant::now();
    assert_eq!(d.ask(&state(), &q(), 1.0), None);
    assert!(began.elapsed() < Duration::from_secs_f64(3.5));
    no_key_in(&d);
}

fn limited(w: &World, headers: Vec<(String, String)>) -> Decider {
    let d = w.free();
    w.plan(How::Status(429, headers), 1);
    assert_eq!(ask(&d), None);
    short_problem(&d);
    let calls = w.calls();
    for _ in 0..3 {
        assert_eq!(ask(&d), None);
    }
    assert_eq!(w.calls(), calls, "asked again while limited");
    d
}
fn back_after(d: &Decider, seconds: f64) {
    std::thread::sleep(Duration::from_secs_f64(seconds));
    good(ask(d), 0.9);
    assert_eq!(d.problem(), None);
}
fn header(k: &str, v: impl ToString) -> (String, String) {
    (k.into(), v.to_string())
}

#[test]
fn limit_with_the_reset_time() {
    // OpenRouter gives it in milliseconds since 1970
    let w = world();
    let d = limited(&w, vec![header("X-RateLimit-Limit", 50), header("X-RateLimit-Remaining", 0), header("X-RateLimit-Reset", ((dive_types::now() + 2.0) * 1000.0) as u64)]);
    back_after(&d, 3.5);
}
#[test]
fn limit_with_retry_after() {
    let w = world();
    let d = limited(&w, vec![header("Retry-After", 2)]);
    back_after(&d, 3.5);
}
#[test]
fn limit_without_either() {
    limited(&world(), vec![]);
}
#[test]
fn limit_with_nonsense_headers() {
    limited(&world(), vec![header("X-RateLimit-Reset", "soon"), header("Retry-After", "Wed, 21 Oct 2015 07:28:00 GMT")]);
}
#[test]
fn a_limit_until_tomorrow() {
    let d = limited(&world(), vec![header("X-RateLimit-Reset", ((dive_types::now() + 86400.0) * 1000.0) as u64)]);
    assert!(d.problem().unwrap().starts_with("The free decisions of today are used up. Dive decides by itself until "));
}
#[test]
fn twenty_free_calls_a_minute() {
    let w = world();
    let d = w.free();
    for n in 0..decide::A_MINUTE {
        assert!(d.ask(&json!({"n": n as f64 / 100.0}), &q(), 1.2).is_some());
    }
    assert_eq!(d.ask(&json!({"n": 0.99}), &q(), 1.2), None);
    assert_eq!(w.calls(), decide::A_MINUTE);
}

#[test]
fn slow_server() {
    let w = world();
    let d = w.free();
    w.plan(How::Slow(2.0), 1);
    let began = Instant::now();
    assert_eq!(d.ask(&state(), &q(), 0.3), None);
    assert!(began.elapsed() < Duration::from_secs(1));
    no_key_in(&d);
    good(d.ask(&json!({"n": 0.7}), &q(), 1.5), 0.7); // not the late answer to the question before
}
#[test]
fn the_usual_wait_is_about_a_second() {
    let w = world();
    let d = w.free();
    w.plan(How::Slow(4.0), 3);
    let began = Instant::now();
    assert_eq!(ask(&d), None);
    assert!(began.elapsed() < Duration::from_secs(2));
}

fn broken(w: &World, how: How) -> (Decider, Option<Answers>) {
    let d = w.free();
    w.plan(how, 1);
    let got = ask(&d);
    no_key_in(&d);
    std::thread::sleep(Duration::from_millis(50));
    w.plan.lock().unwrap().clear();
    (d, got)
}
#[test]
fn broken_json() {
    let w = world();
    for body in [&b"{\"answers\": {\"dive\""[..], b"<html>bad gateway</html>", b"", b"[1, 2]", b"null", b"{}", b"{\"answers\": null}", b"{\"answers\": []}"] {
        let (d, got) = broken(&w, How::Raw(body.to_vec()));
        assert!(got.is_none(), "{got:?}");
        good(ask(&d), 0.9);
    }
}
#[test]
fn an_error_inside_a_200() {
    let w = world();
    let (d, got) = broken(&w, How::Raw(json!({"error": {"code": 502, "message": format!("provider down {KEY}")}}).to_string().into_bytes()));
    assert!(got.is_none());
    no_key_in(&d);
}
#[test]
fn a_refusal_or_a_missing_answer_is_not_made_up() {
    let w = world();
    for (name, sent) in [("refusal", json!({"dive": {"refusal": "I cannot"}, "level": {"refusal": "I cannot"}})), ("missing", json!({"level": {"choice": "deep", "probabilities": {"deep": 1.0}}})),
        ("null", json!({"dive": null, "level": null})), ("wrong types", json!({"dive": {"noul": "yes"}, "level": {"choice": 3}}))] {
        let (_, got) = broken(&w, How::Answers(sent));
        let got = got.unwrap_or_default();
        assert!(!got.contains_key("dive"), "{name}");
        if name != "missing" {
            assert!(!got.contains_key("level"), "{name}");
        }
    }
}
#[test]
fn server_errors() {
    let w = world();
    for code in [401, 402, 403, 404, 500, 502, 503] {
        let d = w.free();
        w.plan(How::Status(code, vec![]), 3);
        assert_eq!(ask(&d), None, "{code}");
        no_key_in(&d);
        std::thread::sleep(Duration::from_millis(30));
        w.plan.lock().unwrap().clear();
    }
}
#[test]
fn a_rejected_key_is_said_without_the_key() {
    let w = world();
    let d = w.free();
    w.plan(How::Status(401, vec![]), 3);
    ask(&d);
    short_problem(&d);
}
#[test]
fn kept_connection_closed_by_the_other_side() {
    let w = world();
    let d = w.free();
    w.plan(How::ThenClose, 1);
    good(ask(&d), 0.9);
    std::thread::sleep(Duration::from_millis(200));
    good(d.ask(&json!({"a": 1}), &q(), 1.2), 0.9);
    good(d.ask(&json!({"a": 2}), &q(), 1.2), 0.9);
}
#[test]
fn hung_up_once_in_the_middle() {
    let w = world();
    let d = w.free();
    good(ask(&d), 0.9);
    w.plan(How::HangUp, 1);
    good(d.ask(&json!({"a": 1}), &q(), 1.2), 0.9);
}
#[test]
fn connections_are_kept() {
    let w = world();
    let d = w.free();
    d.warm();
    std::thread::sleep(Duration::from_millis(200));
    for n in 0..6 {
        d.ask(&json!({"a": n}), &q(), 1.2);
    }
    assert_eq!(w.server.connections.load(Ordering::SeqCst), 1, "a new connection for a question");
    d.close();
}

fn together(d: &Decider, states: &[Value]) -> Vec<Option<Answers>> {
    std::thread::scope(|s| states.iter().map(|state| s.spawn(|| d.ask(state, &q(), 3.0))).collect::<Vec<_>>().into_iter().map(|t| t.join().unwrap()).collect())
}
#[test]
fn two_ask_the_same() {
    let w = world();
    let d = w.free();
    w.plan(How::Slow(0.3), 2);
    for got in together(&d, &[state(), state()]) {
        good(got, 0.11);
    }
    assert_eq!(w.calls(), 1);
}
#[test]
fn each_gets_its_own_answer() {
    let w = world();
    let d = w.free();
    let values: Vec<f64> = (1..13).map(|i| i as f64 / 20.0).collect();
    let states: Vec<Value> = values.iter().map(|v| json!({"n": v})).collect();
    for _ in 0..3 {
        for (value, got) in values.iter().zip(together(&d, &states)) {
            good(got, *value);
        }
    }
}

/// The questions the code builds itself: well formed for the API, and read back without trouble.
fn formed(w: &World, state: Value, questions: &Value) -> Answers {
    assert!(state.as_object().is_some_and(|s| !s.is_empty()));
    for q in questions.as_object().unwrap().values() {
        assert!(q["type"] == "noul" || q["type"] == "choice");
        assert!(!q["instructions"].as_str().unwrap().trim().is_empty());
        if q["type"] == "choice" {
            assert!(q["criteria"].as_object().unwrap().len() >= 2);
        } else {
            assert_eq!(q["criteria"].as_object().unwrap().keys().collect::<Vec<_>>(), ["true", "false"]);
        }
    }
    assert!(!format!("{state}{questions}").contains('\u{2014}'));
    let got = w.free().ask(&state, questions, 1.2).expect("answers");
    assert_eq!(got.len(), questions.as_object().unwrap().len());
    got
}
#[test]
fn the_reading_questions() {
    let w = world();
    let known = decide::Known { told: vec!["open my mail".into(), "scroll down".into()], running: true, asked: "Which one?".into(), window: "Inbox".into(), call: true, called: Some("computer".into()), everyday: true, since: Some(3.5), aside: true };
    for k in [decide::Known::default(), known] {
        let (state, q) = decide::reading("could you pause that", &k);
        assert!(state.to_string().contains("could you pause that"));
        let r = decide::read(Some(&formed(&w, state, q))).unwrap();
        assert!([r.dive, r.finished, r.quiet].iter().all(|x| (0.0..=1.0).contains(x)), "{r:?}");
        assert!(["none", "last", "all"].contains(&r.took_back.as_str()) && decide::LEVELS.contains(&r.level.as_str()));
    }
}
#[test]
fn the_gate_and_holds_questions() {
    let w = world();
    let (state, q) = decide::gate("see the total", "Click Continue", "Payment - Shop");
    assert!(state.to_string().contains("Continue"));
    assert!((0.0..=1.0).contains(&decide::harm(Some(&formed(&w, state, q)))));
    let (state, q) = decide::holds("the download is done", "Downloads", "0 button 'Cancel'");
    assert!(state.to_string().contains("download is done"));
    assert!((0.0..=1.0).contains(&decide::r#true(Some(&formed(&w, state, q)))));
}
#[test]
fn a_long_screen_is_not_sent_whole() {
    let listing = (0..5000).map(|i| format!("{i} button 'Item {i}' 10,{i}")).collect::<Vec<_>>().join("\n");
    let (state, q) = decide::holds("the download is done", "Downloads", &listing);
    assert!(format!("{state}{q}").len() < 40000);
}
#[test]
fn part_of_an_answer_does_not_break_reading() {
    assert_eq!(decide::read(Some(&Answers::new())), None);
    assert_eq!(decide::read(None), None);
    assert_eq!(decide::harm(None), 0.0);
    assert!(decide::r#true(None) < 0.5, "no answer must not count as: the condition is true");
}
