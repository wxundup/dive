//! The cases of tests/test_nemotron.py, and the conversations of Nemotron and the paid models against a pretend OpenRouter.
mod common;

use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use common::{Reply, Server, ok, serve, until};
use dive_models::cloud::Cloud;
use dive_models::nemotron::{self, Msg, Nemotron, find, listing, steps};
use dive_types::{Brain, Element, Fault, Result, Value, View, json};

fn view() -> View {
    let e = |role, name, top: i32, state| Element::new(role, name, (0, top, 9, top + 9), state);
    View { title: "Profile".into(), size: (900, 900), elements: vec![e("edit", "Name", 0, "value='Bob'"), e("checkbox", "Dark mode", 20, "on"), e("button", "Save draft", 40, ""),
        e("item", "Björk: Jóga", 60, ""), e("combobox", "Size", 80, "value='Small'"), e("tab", "Inbox (3)", 90, ""), e("edit", "Message Maya", 100, ""), e("button", "Delete all", 110, "")], ..Default::default() }
}
fn go_with(command: &str, talking: bool, actions: &[Value]) -> Vec<Value> {
    let v = view();
    steps(actions.iter().cloned().map(Ok), &v, command, talking).map(|a| a.expect("no fault")).collect()
}
fn go(actions: &[Value]) -> Vec<Value> {
    go_with("x", false, actions)
}
fn kinds(a: Vec<Value>) -> Vec<String> {
    a.iter().map(|a| a["a"].as_str().unwrap_or("").to_string()).collect()
}

#[test]
fn a_switch_that_is_already_right_is_left_alone() {
    assert!(go(&[json!({"do": "set", "on": "Dark mode", "to": "on"})]).is_empty());
    let off = json!({"do": "set", "on": "Dark mode", "to": "off"});
    assert_eq!(go(std::slice::from_ref(&off)), [json!({"a": "click", "id": 1})]);
    assert_eq!(go(&[off.clone(), off.clone()]).len(), 1);
    assert_eq!(go(&[json!({"do": "press", "on": "Dark mode"}), off]).len(), 1);
    assert_eq!(kinds(go(&[json!({"do": "press", "on": "Size"}), json!({"do": "choose", "on": "Size", "option": "Large"})])), ["click", "type", "key"]);
}
#[test]
fn a_named_website_is_searched_there() {
    let got = go_with("Search Reddit for chairs", false, &[json!({"do": "search", "on": "Name", "text": "chairs"})]);
    assert!(got[0]["u"].as_str().unwrap().contains("reddit.com"));
}
#[test]
fn saving_only_when_asked() {
    let press = [json!({"do": "press", "on": "Save draft"})];
    assert!(go_with("Set the name to Eva", false, &press).is_empty());
    assert_eq!(go_with("Save it", false, &press), [json!({"a": "click", "id": 2})]);
}
#[test]
fn names() {
    let v = view();
    assert_eq!(find("bjork joga", &v, &[]), Ok(3));
    assert_eq!(find("Inbox", &v, &[]), Ok(5));
    assert_eq!(find("Dark mode (checkbox, on)", &v, &[]), Ok(1));
    for bad in ["Print", "", "Message Tomasz"] {
        assert!(find(bad, &v, &[]).is_err(), "{bad}");
    }
}
#[test]
fn an_unknown_control_stops_the_reply() {
    assert_eq!(kinds(go(&[json!({"do": "press", "on": "Nope"}), json!({"do": "press", "on": "Name"})])), ["bad"]);
    assert_eq!(kinds(go(&[json!({"do": "press", "on": "Inbox"}), json!({"do": "press", "on": "Nope"})])), ["click", "look"]);
}
#[test]
fn old_controls_do_not_count_after_a_new_window() {
    assert_eq!(kinds(go(&[json!({"do": "open", "app": "Notepad"}), json!({"do": "fill", "on": "Name", "text": "x"})])), ["open", "look"]);
}
#[test]
fn half_a_condition_is_never_acted_on() {
    assert_eq!(go_with("and if it rains", true, &[json!({"do": "press", "on": "Inbox"})]), [json!({"a": "hold"})]);
}
#[test]
fn sending_needs_a_yes() {
    let got = go(&[json!({"do": "message", "on": "Message Maya", "text": "hi", "send": true})]);
    assert!(got.last().unwrap().get("risk").is_some());
    assert_eq!(go(&[json!({"do": "message", "on": "Message Maya", "text": "hi", "send": false})]).len(), 1);
}
#[test]
fn website_search_is_one_address() {
    assert_eq!(go(&[json!({"do": "go", "to": "wikipedia.org"}), json!({"do": "search", "on": "Name", "text": "black holes"})]),
        [json!({"a": "url", "u": "https://en.wikipedia.org/w/index.php?search=black+holes"})]);
    assert_eq!(go(&[json!({"do": "go", "to": "github.com"})]), [json!({"a": "url", "u": "github.com"})]);
}
#[test]
fn history_keeps_no_old_lists_and_no_unread_replies() {
    let user = |content: &str| Msg { role: "user", content: content.into(), pictures: vec![] };
    let history = [user("Command: a\nActive window: 'X'\nControls:\n- Secret"), Msg { role: "assistant", content: "ok".into(), pictures: vec![] }, user("Command: b\nActive window: 'Y'\nControls:\n- Now")];
    let sent = json!(nemotron::messages("p", &history)).to_string();
    assert!(!sent.contains("Secret") && sent.contains("Now"));
}
#[test]
fn nothing_is_destroyed_unasked() {
    let press = [json!({"do": "press", "on": "Delete all"})];
    assert_eq!(go_with("Archive the mail from Maya", false, &press)[0]["a"], "bad");
    assert_eq!(go_with("Get rid of all this", false, &press), [json!({"a": "click", "id": 7})]);
}
#[test]
fn a_question_changes_nothing() {
    let got = go_with("How many mails are there?", false, &[json!({"do": "press", "on": "Inbox"}), json!({"do": "say", "text": "3"})]);
    assert_eq!(kinds(got), ["say"]);
}
#[test]
fn words_nobody_said_are_not_typed_mid_sentence() {
    assert_eq!(go_with("set the name to", true, &[json!({"do": "fill", "on": "Name", "text": "New York"})]), [json!({"a": "done"})]);
    assert_eq!(go_with("set the name to Rome", true, &[json!({"do": "fill", "on": "Name", "text": "Rome"})])[0]["a"], "type");
}
#[test]
fn listing_of_the_controls() {
    assert!(listing(&view()).contains("- Name (field, now 'Bob')"));
}

// --- the conversation --------------------------------------------------------

fn event(text: &str) -> Vec<u8> {
    format!("data: {}\n\n", json!({"choices": [{"delta": {"content": text}}]})).into_bytes()
}
fn stream(words: &[&str]) -> Reply {
    Reply::Chunks(words.iter().map(|w| event(w)).chain([b": keep-alive\n\ndata: [DONE]\n\n".to_vec()]).collect(), Duration::ZERO)
}
type Plan = Arc<Mutex<Vec<Reply>>>;
type Seen = Arc<Mutex<Vec<Value>>>;
fn pretend() -> (Server, Plan, Seen) {
    let (plan, seen): (Plan, Seen) = Default::default();
    let (p, s) = (plan.clone(), seen.clone());
    let server = serve(move |r| {
        assert_eq!(r.headers.get("authorization").map(String::as_str), Some("Bearer invented"));
        s.lock().unwrap().push(r.json());
        let mut p = p.lock().unwrap();
        if p.is_empty() { stream(&["{\"do\":", "\"done\"}"]) } else { p.remove(0) }
    });
    (server, plan, seen)
}
fn small(server: &Server) -> Nemotron {
    Nemotron::new(nemotron::Options { prompt: Some("SYS".into()), key: Arc::new(|| "invented".into()), url: server.url.clone() + "/api/v1/chat/completions", ..Default::default() })
}
fn fine() -> Result {
    Ok(())
}
fn whole(b: &dyn Brain, text: &str, pictures: &[String]) -> Result<String> {
    b.ask(text, pictures, false, &fine)?;
    let mut out = String::new();
    while let Some(x) = b.next(&fine)? {
        out += &x;
    }
    Ok(out)
}

#[test]
fn replies_stream_on_one_connection() {
    let (server, _, seen) = pretend();
    let b = small(&server);
    assert_eq!((b.kind(), b.model(), b.broad(), b.needs_end(), b.turns(), b.warm(1.0)), ("small", "nemotron".into(), true, false, 0, true));
    assert_eq!(whole(&b, "one\nActive window: A", &["picture".into()]).unwrap(), "{\"do\":\"done\"}");
    assert_eq!(whole(&b, "two", &[]).unwrap(), "{\"do\":\"done\"}");
    assert_eq!(server.connections.load(Ordering::SeqCst), 1, "the connection stays warm");
    let sent = seen.lock().unwrap()[1].clone();
    assert_eq!(sent["provider"], Value::Null);
    assert_eq!(sent["messages"], json!([{"role": "system", "content": "SYS"}, {"role": "user", "content": "one"}, {"role": "assistant", "content": "{\"do\":\"done\"}"}, {"role": "user", "content": "two"}]));
    assert!(!sent.to_string().contains("picture"), "Nemotron gets no pictures");
    assert_eq!(b.turns(), 2);
}

#[test]
fn a_connection_closed_meanwhile_is_replaced() {
    let (server, plan, _) = pretend();
    let b = small(&server);
    plan.lock().unwrap().push(Reply::ThenClose(200, event("hello")));
    assert_eq!(whole(&b, "x", &[]).unwrap(), "hello");
    std::thread::sleep(Duration::from_millis(100));
    assert_eq!(whole(&b, "y", &[]).unwrap(), "{\"do\":\"done\"}");
    assert_eq!(server.connections.load(Ordering::SeqCst), 2);
}

#[test]
fn trouble_is_down_so_that_another_takes_over() {
    let (server, plan, _) = pretend();
    let b = small(&server);
    for (reply, says) in [(Reply::Send(401, vec![], b"{}".to_vec()), "not accepted"), (Reply::Send(402, vec![], vec![]), "no credit"), (Reply::Send(429, vec![], vec![]), "over its limit"),
        (Reply::Send(503, vec![], b"<html>".to_vec()), "unavailable (503)"), (ok("data: {\"error\":{\"code\":1}}\n\n"), "stopped answering"), (ok(""), "empty answer"),
        (ok("data: {nonsense\n\n"), "could not be reached (JSONDecodeError)"), (Reply::HangUp, "could not be reached")] {
        let twice = matches!(reply, Reply::HangUp);
        plan.lock().unwrap().extend(std::iter::repeat_n(reply, if twice { 2 } else { 1 }));
        match whole(&b, "x", &[]) {
            Err(Fault::Down(why)) => assert!(why.contains(says), "{why} / {says}"),
            other => panic!("{says}: {other:?}"),
        }
    }
    let none = Nemotron::new(nemotron::Options { key: Arc::new(String::new), ..Default::default() });
    assert!(!none.warm(1.0));
    assert_eq!(none.ask("x", &[], false, &fine), Err(Fault::Down("There is no OpenRouter key yet".into())));
}

#[test]
fn too_slow_is_said_and_cancel_from_another_thread_ends_the_wait() {
    let (server, plan, _) = pretend();
    let b = Nemotron::new(nemotron::Options { key: Arc::new(|| "invented".into()), url: server.url.clone(), first_word: Some(0.3), whole: 0.6, ..Default::default() });
    plan.lock().unwrap().push(Reply::Sleep(Duration::from_secs(3), Box::new(stream(&["late"]))));
    let began = Instant::now();
    assert_eq!(whole(&b, "x", &[]), Err(Fault::Down("The model did not answer in time".into())));
    assert!(began.elapsed() < Duration::from_secs(1));

    // half a reply, then somebody else drops it
    plan.lock().unwrap().push(Reply::Stall(event("Half a ")));
    let b = Arc::new(Nemotron::new(nemotron::Options { key: Arc::new(|| "invented".into()), url: server.url.clone(), first_word: Some(5.0), ..Default::default() }));
    b.ask("x", &[], false, &fine).unwrap();
    assert_eq!(b.next(&fine).unwrap().as_deref(), Some("Half a "));
    let closed = server.closed.load(Ordering::SeqCst);
    let other = b.clone();
    let cancel = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(100));
        other.cancel().unwrap();
    });
    let began = Instant::now();
    assert_eq!(b.next(&fine), Ok(None));
    assert!(began.elapsed() < Duration::from_secs(1));
    cancel.join().unwrap();
    assert!(until(|| server.closed.load(Ordering::SeqCst) > closed, 1.0), "the connection is dropped");
    assert_eq!(b.history().last().map(|m| m.content.clone()), Some("Half a".into()), "what was read is remembered");
    // nothing read: the question never happened
    b.ask("never", &[], false, &fine).unwrap();
    b.cancel().unwrap();
    assert!(!b.history().iter().any(|m| m.content == "never"));
}

#[test]
fn a_stop_ends_the_wait() {
    let (server, plan, _) = pretend();
    let b = small(&server);
    plan.lock().unwrap().push(Reply::Sleep(Duration::from_secs(2), Box::new(stream(&["late"]))));
    b.ask("x", &[], true, &fine).unwrap();
    let began = Instant::now();
    assert_eq!(b.next(&|| Err(Fault::Stopped)), Err(Fault::Stopped));
    assert!(began.elapsed() < Duration::from_millis(200));
    assert_eq!(b.next(&fine), Ok(None), "as a generator that raised");
}

#[test]
fn the_free_limit_of_a_minute() {
    // the count is shared by all conversations, so this only looks at its two ends
    assert!(nemotron::room(0));
    assert!(!nemotron::room(nemotron::PER_MINUTE));
}

#[test]
fn the_paid_models_count_what_they_cost_and_report_searches() {
    let (server, plan, seen) = pretend();
    let b = Cloud::at("SYS", "glm", Arc::new(|| "invented".into()), server.url.clone()).unwrap();
    assert!(Cloud::at("SYS", "nobody", Arc::new(String::new), server.url.clone()).is_none());
    let found: Arc<Mutex<Vec<String>>> = Default::default();
    let f = found.clone();
    b.set_search(Some(dive_models::cloud::web()), Arc::new(move |k, v| f.lock().unwrap().push(format!("{k} {}", v.unwrap_or("")))));
    let note = json!({"choices": [{"delta": {"content": "ok", "annotations": [{"url_citation": {"url": "https://a.example"}}]}}], "usage": {"cost": 0.25, "completion_tokens": 7}});
    plan.lock().unwrap().push(ok(format!("data: {note}\n\n")));
    assert_eq!(whole(&b, "find it", &[]).unwrap(), "ok");
    assert_eq!(*found.lock().unwrap(), ["search ", "found https://a.example"]);
    assert_eq!((b.cost(), b.out(), b.model(), b.broad(), b.kind()), (0.25, 7, "glm".into(), false, "small"));
    assert_eq!(seen.lock().unwrap()[0]["provider"]["data_collection"], "deny");
}
