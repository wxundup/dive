//! A model on the user's own server, played by a pretend one on this computer.
mod common;

use std::sync::{Arc, Mutex};
use std::time::Duration;

use common::{Reply, Request, Server, ok, serve, until};
use dive_models::own::{self, Own};
use dive_types::{Brain, Result, Value, json};

type Seen = Arc<Mutex<Vec<Request>>>;
/// room: tokens the model was loaded with. kind: what LM Studio calls it.
fn studio(room: u64, kind: &'static str) -> (Server, Seen) {
    let seen = Seen::default();
    let s = seen.clone();
    let server = serve(move |r| {
        s.lock().unwrap().push(r.clone());
        match r.path.as_str() {
            "/v1/models" => ok(json!({"data": [{"id": "small-model"}, {"id": "text-embedding-x"}]}).to_string()),
            "/api/v0/models" => ok(json!({"data": [{"id": "small-model", "type": kind, "loaded_context_length": room}]}).to_string()),
            "/v1/chat/completions" if r.json()["stream"] == true => Reply::Chunks(vec![
                b"data: {\"choices\":[{\"delta\":{\"content\":\"{\\\"do\\\":\"}}]}\n\n".to_vec(), b"data: {\"choices\":[{\"delta\":{\"content\":\"\\\"done\\\"}\"}}]}\n\ndata: [DONE]\n\n".to_vec()], Duration::ZERO),
            "/v1/chat/completions" => ok(json!({"choices": [{"message": {"role": "assistant", "content": "ok"}}]}).to_string()),
            _ => Reply::Send(404, vec![], b"{}".to_vec()),
        }
    });
    (server, seen)
}
fn v1(s: &Server) -> String { s.url.clone() + "/v1" }
fn fine() -> Result { Ok(()) }
fn whole(b: &dyn Brain, text: &str, pictures: &[String]) -> Result<String> {
    b.ask(text, pictures, false, &fine)?;
    let mut out = String::new();
    while let Some(x) = b.next(&fine)? { out += &x }
    Ok(out)
}

#[test]
fn it_is_found_tried_out_and_asked() {
    let (server, seen) = studio(32_000, "vlm");
    assert_eq!(own::models(&v1(&server), "", 5.0), Ok(vec!["small-model".to_string()]), "what only makes numbers of texts is no choice");
    let is = own::try_out(&v1(&server), "small-model", "").unwrap();
    assert_eq!(is.to_json(), json!({"url": v1(&server), "model": "small-model", "sees": true}));
    let b = Own::at("SYS", Some(is), "secret".into());
    assert_eq!(whole(&b, "one\nActive window: A", &["cGljdHVyZQ==".into()]).unwrap(), "{\"do\":\"done\"}");
    let all = seen.lock().unwrap();
    let last = all.last().unwrap();
    assert_eq!((last.headers.get("authorization").map(String::as_str), last.json()["model"].clone()), (Some("Bearer secret"), json!("small-model")));
    assert!(last.json().to_string().contains("cGljdHVyZQ=="), "it sees, so it gets the picture");
}
#[test]
fn a_model_without_eyes_gets_plain_text() {
    let (server, seen) = studio(32_000, "llm");
    let is = own::try_out(&v1(&server), "small-model", "").unwrap();
    assert!(!is.sees);
    let b = Own::at("SYS", Some(is), String::new());
    whole(&b, "one", &["cGljdHVyZQ==".into()]).unwrap();
    let all = seen.lock().unwrap();
    let last = all.last().unwrap();
    assert!(!last.headers.contains_key("authorization"));
    let sent = last.json()["messages"].clone();
    assert!(!sent.to_string().contains("cGljdHVyZQ=="));
    assert!(sent.as_array().unwrap().iter().all(|m| m["content"].is_string()), "{sent}");
    assert!(sent[1]["content"].as_str().unwrap().contains("cannot get pictures"));
}
/// llama.cpp and vLLM do not say what a model can do. One without eyes refuses the picture it is tried with, and gets none later.
#[test]
fn a_server_that_says_nothing_is_tried_with_a_picture() {
    for sees in [true, false] {
        let server = serve(move |r| match r.path.as_str() {
            "/v1/chat/completions" if !sees && r.json().to_string().contains("image_url") => Reply::Send(500, vec![], b"{\"error\":{\"message\":\"image input is not supported\"}}".to_vec()),
            "/v1/chat/completions" => ok(json!({"choices": [{"message": {"role": "assistant", "content": "ok"}}]}).to_string()),
            _ => Reply::Send(404, vec![], b"{}".to_vec()),
        });
        assert_eq!(own::try_out(&v1(&server), "m", "").unwrap().sees, sees);
    }
}
/// Once another server is chosen, no conversation with the one before goes on.
#[test]
fn a_change_of_server_ends_what_was_begun() {
    let b = Own::at("SYS", None, String::new());
    assert!(b.alive());
    own::set(None);
    assert!(!b.alive());
}
#[test]
fn too_little_room_is_said_before_it_is_chosen() {
    let (server, _) = studio(4096, "vlm");
    let why = own::try_out(&v1(&server), "small-model", "").unwrap_err();
    assert!(why.contains("4096") && why.contains("16000"), "{why}");
}
#[test]
fn what_goes_wrong_is_said_and_nobody_else_takes_over() {
    let locked = serve(|_| Reply::Send(401, vec![], b"{\"error\":{\"message\":\"no\"}}".to_vec()));
    assert!(own::models(&v1(&locked), "", 5.0).unwrap_err().1, "it asks for a key");
    let empty = serve(|_| ok("{\"data\":[]}"));
    assert!(!own::models(&v1(&empty), "", 5.0).unwrap_err().1);
    let nobody = own::models("http://127.0.0.1:9/v1", "", 2.0).unwrap_err();
    assert!(nobody.0.starts_with("Nothing answers there"), "{nobody:?}");
    let none = Own::at("SYS", None, String::new());
    assert!(whole(&none, "one", &[]).is_err());
    let is = own::Server { url: v1(&locked), model: "m".into(), sees: false, thinks: false };
    let said = whole(&Own::at("SYS", Some(is), String::new()), "one", &[]).unwrap_err().to_string();
    assert!(said.contains("wants a key"), "{said}");
}
#[test]
fn a_server_in_the_settings_is_read_back() {
    let v: Value = json!({"url": "http://localhost:1234/v1", "model": "m", "sees": false});
    assert_eq!(own::Server::from(&v).unwrap().to_json(), v);
    assert_eq!(own::Server::from(&json!({"url": "", "model": "m"})), None);
}
/// The instructions are long, so the server reads them before the first question, once for all conversations.
#[test]
fn the_instructions_are_read_ahead() {
    let (server, seen) = studio(32_000, "vlm");
    let is = own::Server { url: v1(&server), model: "small-model".into(), sees: true, thinks: false };
    let (a, b) = (Own::at("SYS", Some(is.clone()), String::new()), Own::at("SYS", Some(is), String::new()));
    a.read_ahead();
    b.read_ahead();
    assert!(until(|| !seen.lock().unwrap().is_empty(), 5.0));
    std::thread::sleep(Duration::from_millis(100));
    whole(&a, "one", &[]).unwrap();
    let all = seen.lock().unwrap();
    assert_eq!(all.len(), 2, "one ahead and the question");
    assert_eq!((all[0].json()["max_tokens"].clone(), all[0].json()["stream"].clone()), (json!(1), json!(false)));
    assert_eq!(all[0].json()["messages"][0], all[1].json()["messages"][0], "what was read ahead is what the question begins with");
}
