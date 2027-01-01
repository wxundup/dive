//! A model on the user's own computer or server: LM Studio, Ollama, vLLM, llama.cpp or whatever else speaks like OpenAI.
//! What they say and what is on their screen goes there and nowhere else, so no other model takes over when it fails.
use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
use std::time::{Duration, Instant};

use dive_types::{Fault, Result, Value, json, py};
use parking_lot::{Mutex, RwLock};

use crate::cloud::{self, GRID, PIXELS};
use crate::nemotron::{self, Chat, Flavor, Msg, Settings};
use crate::{http, keystore, truthy};

/// Its name in the settings.
pub const NAME: &str = "own";
/// Where its key is kept, for servers that want one.
pub const KEY: &str = "Dive own model";
/// Where the usual programs listen: LM Studio, Ollama, llama.cpp and vLLM.
pub const USUAL: [(&str, &str); 4] = [("LM Studio", "http://127.0.0.1:1234/v1"), ("Ollama", "http://127.0.0.1:11434/v1"), ("llama.cpp", "http://127.0.0.1:8080/v1"), ("vLLM", "http://127.0.0.1:8000/v1")];
/// Tokens it needs room for: the instructions take 4,000, and a full window with a picture, the cards for the task and the answer up to 9,000 more.
pub const ROOM: u64 = 16_000;
/// Seconds to the first word: a computer at home reads all of the instructions first, the first time.
pub const FIRST: f64 = 90.0;
pub const WHOLE: f64 = 180.0;
/// A server forgets the instructions when others use it. They are read again with the next conversation after this long.
const AGAIN: Duration = Duration::from_secs(600);

/// A small model follows what it is shown far better than what it is told.
const EXAMPLES: &str = r#"

# Examples

Command: Look for red shoes in the shop's search (3 edit 'Search products')
{"a":"type","id":3,"text":"red shoes","clear":true}
{"a":"key","k":"enter"}
{"a":"done"}
Command: New client Priya Nair, priya@mail.com, she's a wholesaler (2 edit 'Name', 3 edit 'Email', 5 combobox 'Type' =Retail, 8 button 'Save client')
{"a":"set","id":2,"value":"Priya Nair"}
{"a":"set","id":3,"value":"priya@mail.com"}
{"a":"set","id":5,"value":"Wholesale"}
{"a":"click","id":8}
{"a":"done","shows":"Priya Nair"}
Command: Ask Priya if she is coming (5 item 'Priya', no message field for her in the list yet)
{"a":"click","id":5}
{"a":"type","on":"Message","text":"Are you coming?"}
{"a":"key","k":"enter"}
{"a":"done"}
Command: what's Priya's number? (4 text 'Priya Nair', 5 text '020 7946 0018')
{"a":"say","text":"020 7946 0018"}
{"a":"done"}
Write the whole command in one reply, one line for each step. Never take a step that already ran. Every field is filled with set and its own id. When all of it is there, reply done."#;

/// 64 by 64 gray pixels, as a PNG
const GRAY: &str = "iVBORw0KGgoAAAANSUhEUgAAAEAAAABACAIAAAAlC+aJAAAAS0lEQVR42u3PMQ0AAAwDoEqv9ErYvQQckD4XAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAYHLAB8+AWnmfUycAAAAAElFTkSuQmCC";

/// The server and its model.
#[derive(Clone, Debug, PartialEq)]
pub struct Server {
    /// up to and with /v1
    pub url: String,
    pub model: String,
    /// it understands pictures
    pub sees: bool,
    /// it thinks before it answers, which takes longer
    pub thinks: bool,
}
impl Server {
    pub fn from(v: &Value) -> Option<Server> {
        let text = |k: &str| v[k].as_str().filter(|s| !s.is_empty()).map(String::from);
        Some(Server { url: text("url")?, model: text("model")?, sees: v["sees"] != false, thinks: v["thinks"] == true })
    }
    pub fn to_json(&self) -> Value {
        let mut v = json!({"url": self.url, "model": self.model, "sees": self.sees});
        if self.thinks { v["thinks"] = json!(true) }
        v
    }
}
static NOW: RwLock<Option<Server>> = RwLock::new(None);
/// how often another one was chosen, or its key changed
static TIMES: AtomicUsize = AtomicUsize::new(0);
/// The one from the settings.
pub fn now() -> Option<Server> {
    NOW.read().clone()
}
pub fn set(server: Option<Server>) {
    *NOW.write() = server;
    TIMES.fetch_add(1, SeqCst); // no conversation with the one before goes on
}

/// The address as it is used, from what somebody typed: "localhost:1234" is enough. Err: what is wrong with it.
pub fn address(typed: &str) -> std::result::Result<String, String> {
    let typed = typed.trim().trim_end_matches('/');
    if typed.is_empty() || typed.chars().any(|c| c.is_whitespace() || c.is_control()) || typed.contains('@') { return Err("That is not an address".into()) }
    let host = typed.split("://").last().unwrap_or("");
    let near = at_home(host.split(['/', ':']).next().unwrap_or(""));
    let whole = if typed.contains("://") { typed.to_string() } else { format!("{}://{typed}", if near { "http" } else { "https" }) };
    let url = http::Url::parse(&whole).map_err(|_| "That is not an address")?;
    if url.host.is_empty() { return Err("That is not an address".into()) }
    if !url.https && !near { return Err("Outside your own network the address has to begin with https, so that nobody can read along".into()) }
    let end = ["/chat/completions", "/models"].iter().find_map(|e| whole.strip_suffix(e)).unwrap_or(&whole);
    Ok(if url.path.is_empty() { format!("{whole}/v1") } else { end.to_string() })
}
/// This computer, or one in the same house or office.
fn at_home(host: &str) -> bool {
    if let Ok(ip) = host.parse::<std::net::Ipv4Addr>() { return ip.is_loopback() || ip.is_private() || ip.is_link_local() }
    let host = host.to_lowercase();
    !host.is_empty() && (!host.contains('.') || [".local", ".lan", ".home.arpa", ".internal"].iter().any(|e| host.ends_with(e)))
}

/// The key for that server. It is kept with its address, so that no other server ever gets it.
pub fn key(url: &str) -> String {
    keystore::load_as(KEY).split_once(' ').filter(|k| k.0 == url).map(|k| k.1.to_string()).unwrap_or_default()
}
pub fn save_key(url: &str, key: &str) -> Result {
    keystore::save_as(KEY, &format!("{url} {key}"))
}

fn headers(key: &str) -> Vec<(&'static str, String)> {
    let mut out = vec![("Content-Type", "application/json".to_string())];
    if !key.is_empty() { out.push(("Authorization", format!("Bearer {key}"))) }
    out
}
fn get(url: &str, key: &str, body: Option<Value>, longest: f64) -> std::result::Result<(u16, Value), String> {
    let mut all = headers(key);
    all.push(("Connection", "close".into()));
    let body = body.map(|b| b.to_string()).unwrap_or_default();
    let (code, raw) = http::fetch(if body.is_empty() { "GET" } else { "POST" }, url, &all, body.as_bytes(), Duration::from_secs_f64(longest)).map_err(|e| format!("Nothing answers there ({})", http::kind_of(&e)))?;
    Ok((code, serde_json::from_slice(&raw).unwrap_or(Value::Null)))
}
/// What a server says is wrong, in its own words where it has some.
fn wrong(code: u16, body: &Value) -> String {
    let said = [&body["error"]["message"], &body["error"], &body["message"], &body["detail"]].into_iter().find_map(Value::as_str).unwrap_or("").trim().to_string();
    let low = said.to_lowercase();
    match code {
        401 | 403 => "That server wants a key, or another one".into(),
        _ if low.contains("context") || low.contains("n_ctx") || low.contains("too long") => format!("The model has too little room for this. Load it with a context length of at least {ROOM}"),
        _ if said.is_empty() => format!("Your model is unavailable ({code})"),
        _ => format!("Your model said: {}", py::head(&said, 200)),
    }
}

/// The models a server has. Err: what is wrong, and whether it is the key.
pub fn models(url: &str, key: &str, longest: f64) -> std::result::Result<Vec<String>, (String, bool)> {
    let (code, all) = get(&format!("{url}/models"), key, None, longest).map_err(|e| (e, false))?;
    if code != 200 { return Err((wrong(code, &all), matches!(code, 401 | 403))) }
    let mut names: Vec<String> = all["data"].as_array().into_iter().flatten().filter_map(|m| m["id"].as_str()).filter(|n| !n.to_lowercase().contains("embed")).map(String::from).collect();
    names.dedup();
    if names.is_empty() { return Err(("That server has no model yet. Load one there first".into(), false)) }
    Ok(names)
}
/// The first of the usual programs that runs on this computer: its name, address and models.
pub fn find() -> Option<(&'static str, &'static str, Vec<String>)> {
    USUAL.iter().find_map(|(name, url)| models(url, "", 1.0).ok().map(|m| (*name, *url, m)))
}
/// Loads the model by asking it something small, and looks whether it has room enough and sees pictures.
pub fn try_out(url: &str, model: &str, key: &str) -> std::result::Result<Server, String> {
    let ask = json!({"model": model, "messages": [{"role": "user", "content": "Reply with the word ok."}], "max_tokens": 16, "temperature": 0, "stream": false});
    let (code, said) = get(&format!("{url}/chat/completions"), key, Some(ask), 180.0)?;
    if code != 200 { return Err(wrong(code, &said)) }
    if !said["choices"][0]["message"].is_object() { return Err("That server does not answer like OpenAI does".into()) }
    let root = url.trim_end_matches("/v1");
    let quick = |path: &str, body: Option<Value>| get(&format!("{root}{path}"), key, body, 4.0).ok().filter(|(code, _)| *code == 200).map(|x| x.1);
    let (mut room, mut sees) = (None, None);
    if let Some(all) = quick("/api/v0/models", None) { // LM Studio
        if let Some(m) = all["data"].as_array().into_iter().flatten().find(|m| m["id"] == model) {
            (room, sees) = (m["loaded_context_length"].as_u64(), Some(m["type"] != "llm"));
        }
    } else if let Some(all) = quick("/api/ps", None) { // Ollama
        room = all["models"].as_array().into_iter().flatten().find(|m| m["model"] == model || m["name"] == model).and_then(|m| m["context_length"].as_u64());
        if let Some(can) = quick("/api/show", Some(json!({"model": model}))).and_then(|m| m["capabilities"].as_array().cloned()) { sees = Some(can.contains(&json!("vision"))) }
    }
    if let Some(room) = room.filter(|r| *r < ROOM) { return Err(format!("The model has room for {room} tokens there, and Dive needs {ROOM}. Load it with a longer context length")) }
    // the others do not say, so it is shown a small gray picture. One without eyes refuses it
    let sees = match sees {
        Some(sees) => sees,
        None => {
            let ask = json!({"model": model, "messages": [{"role": "user", "content": [{"type": "text", "text": "Reply with the word ok."}, {"type": "image_url", "image_url": {"url": format!("data:image/png;base64,{GRAY}")}}]}], "max_tokens": 16, "temperature": 0, "stream": false});
            get(&format!("{url}/chat/completions"), key, Some(ask), 180.0)?.0 == 200
        }
    };
    Ok(Server { url: url.into(), model: model.into(), sees, thinks: false })
}

pub struct Mine {
    server: Option<Server>,
    key: String,
    since: usize,
}
pub type Own = Chat<Mine>;
impl Chat<Mine> {
    /// The one from the settings. Without one it says so when it is asked.
    pub fn new(system: &str) -> Self {
        let since = TIMES.load(SeqCst);
        let server = now();
        let key = server.as_ref().map(|s| key(&s.url)).unwrap_or_default();
        let made = Self::made(system, server, key, since);
        made.read_ahead();
        made
    }
    /// Has the server read the instructions before anything is asked. It keeps them, and a graphics card at home needs many seconds for them.
    pub fn read_ahead(&self) {
        static READ: Mutex<Vec<(u64, Instant)>> = Mutex::new(Vec::new());
        let mine = self.flavor();
        let Some(server) = mine.server.clone() else { return };
        let settings = self.settings();
        let which = { use std::hash::{Hash, Hasher}; let mut h = std::hash::DefaultHasher::new(); (&server.url, &server.model, &mine.key, &settings.prompt).hash(&mut h); h.finish() };
        {
            let mut read = READ.lock();
            read.retain(|r| r.1.elapsed() < AGAIN);
            if read.iter().any(|r| r.0 == which) { return }
            read.push((which, Instant::now()));
        }
        let (mut body, ..) = mine.request(&settings, &[Msg { role: "user", content: "ok".into(), pictures: vec![] }], "", &[], false);
        (body["stream"], body["max_tokens"]) = (json!(false), json!(1));
        let (url, key) = (mine.url(), mine.key.clone());
        std::thread::spawn(move || { let _ = get(&url, &key, Some(body), WHOLE); });
    }
    pub fn at(system: &str, server: Option<Server>, key: String) -> Self { Self::made(system, server, key, TIMES.load(SeqCst)) }
    fn made(system: &str, server: Option<Server>, key: String, since: usize) -> Self {
        let prompt = dive_types::here(system).replace(PIXELS, GRID) + EXAMPLES;
        Chat::with(Mine { server, key, since }, Settings { prompt, first_word: Some(FIRST), whole: WHOLE, alone: false })
    }
}
impl Flavor for Mine {
    const KIND: &'static str = "small";
    fn model(&self) -> String {
        NAME.into()
    }
    fn current(&self) -> bool {
        self.since == TIMES.load(SeqCst)
    }
    fn error(&self) -> Option<String> {
        self.server.is_none().then(|| "Choose your own model in Settings first".into())
    }
    fn fault(why: String) -> Fault {
        Fault::Down(why.replacen("The model", "Your model", 1))
    }
    fn url(&self) -> String {
        format!("{}/chat/completions", self.server.as_ref().map_or("", |s| &s.url))
    }
    fn headers(&self) -> Result<Vec<(&'static str, String)>> {
        Ok(headers(&self.key))
    }
    fn refused(&self, status: u16, raw: &[u8]) -> Fault {
        Fault::Down(wrong(status, &serde_json::from_slice(raw).unwrap_or(Value::Null)))
    }
    fn words(&self, d: &Value, _ended: &mut bool) -> Result<Option<String>> {
        if truthy(d.get("error")) { return Err(Fault::Down(wrong(500, d))) }
        nemotron::delta(d)
    }
    fn request(&self, chat: &Settings, history: &[Msg], text: &str, pictures: &[String], _think: bool) -> (Value, f64, f64) {
        let codes = cloud::writes_code(text);
        let thinks = self.server.as_ref().is_some_and(|s| s.thinks);
        let mut body = json!({"stream": true, "max_tokens": if codes { 3500 } else { 1200 } + if thinks { 2500 } else { 0 }, "temperature": if thinks { 0.6 } else { 0.0 }});
        if !thinks { body["reasoning_effort"] = json!("none") }
        body["model"] = json!(self.server.as_ref().map_or("", |s| &s.model));
        let mut messages = vec![json!({"role": "system", "content": chat.prompt})];
        let sees = self.server.as_ref().is_some_and(|s| s.sees);
        // every message of Dive stands by itself, see Agent::alone(). Only a reflex is mended from the one before
        let from = if codes { 0 } else { history.len().saturating_sub(1) };
        messages.extend(cloud::rows(&history[from..], sees).map(|mut row| {
            // text alone goes as text: some of these servers know no other form for a model without eyes
            if let Some([only]) = row["content"].as_array().map(Vec::as_slice) { row["content"] = only["text"].clone() }
            row
        }));
        if !sees && !pictures.is_empty() && let Some(Value::String(last)) = messages.last_mut().map(|m| &mut m["content"]) {
            last.push_str("\nYou cannot get pictures. Go by the list of controls, and say so when it is not enough.");
        }
        body["messages"] = Value::Array(messages);
        (body, chat.first_word.unwrap_or(FIRST), chat.whole)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_people_type() {
        for (typed, is) in [("localhost:1234", "http://localhost:1234/v1"), ("http://127.0.0.1:1234/v1/", "http://127.0.0.1:1234/v1"), ("192.168.1.20:8000/v1/chat/completions", "http://192.168.1.20:8000/v1"), ("studio.local:1234", "http://studio.local:1234/v1"),
            ("models.example.com/v1", "https://models.example.com/v1"), ("https://models.example.com/v1/models", "https://models.example.com/v1")] {
            assert_eq!(address(typed).as_deref(), Ok(is), "{typed}");
        }
        for typed in ["", "two words", "http://models.example.com/v1", "http://8.8.8.8/v1", "ftp://localhost", "http://me:secret@localhost:1"] {
            assert!(address(typed).is_err(), "{typed}");
        }
    }
    #[test]
    fn what_a_server_complains_about() {
        assert!(wrong(400, &json!({"error": "The number of tokens to keep from the initial prompt is greater than the context length."})).contains("16000"));
        assert_eq!(wrong(404, &json!({"error": {"message": "model 'x' not found"}})), "Your model said: model 'x' not found");
        assert_eq!(wrong(502, &Value::Null), "Your model is unavailable (502)");
    }
}
