//! An OpenAI model on the person's own ChatGPT plan, through the public Responses API. Sees screenshots and speaks the same actions as Haiku.
use std::sync::Arc;

use dive_types::{Fault, Result, Value, json, py};
use parking_lot::RwLock;

use crate::cloud::{Saw, recent};
use crate::nemotron::{Chat, Flavor, Msg, Settings};
use crate::signin::Account;
use crate::{py_str, truthy};

/// the quick families, best first. Voice control needs speed more than depth
pub const FAST: [&str; 2] = ["luna", "terra"];
pub const LIMIT: &str = "The ChatGPT plan limit for Dive is reached. See Manage usage in Settings";

/// The model to use: the wanted one while the account has it, else the quickest. `models` are (id, name).
pub fn choose(models: &[(String, String)], wanted: Option<&str>) -> String {
    let ids: Vec<&str> = models.iter().map(|m| m.0.as_str()).collect();
    if let Some(w) = wanted.filter(|w| ids.contains(w)) {
        return w.into();
    }
    FAST.iter().find_map(|f| ids.iter().find(|i| i.contains(f))).or(ids.first()).copied()
        .or(wanted.filter(|w| !w.is_empty())).unwrap_or("gpt-6-luna").into()
}

pub struct Plan {
    pub account: Arc<Account>,
    pub model: String,
    /// {"type": "web_search"} for research, and who hears what it did
    search: RwLock<(Option<Value>, Saw)>,
}

pub type ChatGPT = Chat<Plan>;

impl Chat<Plan> {
    pub fn new(account: Arc<Account>, system: &str, model: &str) -> Self {
        let flavor = Plan { account, model: model.into(), search: RwLock::new((None, Arc::new(|_, _| {}))) };
        Chat::with(flavor, Settings { prompt: dive_types::here(system).into_owned(), first_word: Some(20.0), whole: 40.0, alone: false })
    }
    pub fn set_search(&self, tools: Option<Value>, saw: Saw) {
        *self.flavor().search.write() = (tools, saw);
    }
}

/// Only the last two pictures and lists count. Older ones are stale and slow it down.
pub fn messages(history: &[Msg]) -> Vec<Value> {
    recent(history).into_iter().map(|(role, text, pictures)| {
        if role == "assistant" {
            return json!({"role": role, "content": [{"type": "output_text", "text": text}]});
        }
        let pictures = pictures.iter().map(|p| {
            let mut image = json!({"type": "input_image", "detail": "high"});
            image["image_url"] = Value::String(format!("data:image/jpeg;base64,{p}")); // moved in, not copied
            image
        });
        let mut row = json!({"role": "user"});
        row["content"] = Value::Array(pictures.chain([json!({"type": "input_text", "text": text})]).collect());
        row
    }).collect()
}

impl Plan {
    fn auth(&self, refused: Option<&str>) -> Result<Vec<(&'static str, String)>> {
        let token = self.account.token(refused)?;
        Ok(vec![("Authorization", format!("Bearer {token}")), ("Content-Type", "application/json".into()), ("Accept", "text/event-stream".into())])
    }
    /// What an error from the API means, in words for the person.
    pub fn problem(&self, e: Option<&Value>, status: u16) -> Fault {
        let none = Value::Null;
        let e = e.filter(|e| e.is_object()).unwrap_or(&none);
        let code = e.get("code").filter(|c| truthy(Some(c))).map(py_str).unwrap_or_default();
        Fault::Failed(if code == "subscription_sharing_usage_limit_exceeded" || (status == 429 && code.is_empty()) {
            LIMIT.into()
        } else if code == "subscription_sharing_user_not_eligible" {
            "This ChatGPT account cannot be used in other apps. Pick another model in Settings".into()
        } else if code == "subscription_sharing_unsupported_capability" || code == "model_not_found" {
            let what = e.get("param").filter(|p| truthy(Some(p))).map(py_str).unwrap_or_else(|| self.model.clone());
            format!("ChatGPT does not accept this here: {}. Try another ChatGPT model in Settings", py::head(&what, 60))
        } else if status == 401 || status == 403 {
            "ChatGPT did not accept Dive's sign-in. Sign in again in Settings".into()
        } else {
            let why = if !code.is_empty() { py::head(&code, 60).to_string() } else if status != 0 { status.to_string() } else { "no reason given".into() };
            format!("ChatGPT is unavailable right now ({why})")
        })
    }
}

impl Flavor for Plan {
    const NEEDS_END: bool = true;
    const KIND: &'static str = "chatgpt";
    fn model(&self) -> String {
        self.model.clone()
    }
    fn error(&self) -> Option<String> {
        (!self.account.on()).then(|| "Sign in to ChatGPT in Settings first".to_string())
    }
    fn fault(why: String) -> Fault {
        Fault::Failed(why)
    }
    fn url(&self) -> String {
        self.account.api.clone() + "/responses"
    }
    fn headers(&self) -> Result<Vec<(&'static str, String)>> {
        self.auth(None)
    }
    fn renewed(&self, sent: &[(&'static str, String)]) -> Result<Option<Vec<(&'static str, String)>>> {
        let old = sent.first().and_then(|h| h.1.strip_prefix("Bearer "));
        self.auth(old).map(Some)
    }
    fn refused(&self, status: u16, raw: &[u8]) -> Fault {
        let answer: Value = serde_json::from_slice(raw).unwrap_or_default();
        self.problem(answer.get("error"), status)
    }
    fn words(&self, d: &Value, ended: &mut bool) -> Result<Option<String>> {
        let kind = d["type"].as_str().unwrap_or("");
        let saw = self.search.read().1.clone();
        let item = &d["item"];
        if kind == "response.output_item.done" && item["type"] == "web_search_call" {
            let did = &item["action"];
            if did["type"] == "search" {
                let query = did["query"].as_str().filter(|q| !q.is_empty()).or_else(|| did["queries"][0].as_str()).unwrap_or("");
                saw("search", Some(query));
                for s in did["sources"].as_array().into_iter().flatten() {
                    saw("found", s["url"].as_str());
                }
            } else if let Some(url) = did["url"].as_str().filter(|u| !u.is_empty()) {
                saw("open", Some(url));
                saw("read", Some(url));
            }
        } else if kind == "response.output_text.annotation.added" {
            saw("found", d["annotation"]["url"].as_str());
        }
        match kind {
            "response.output_text.delta" => return Ok(d["delta"].as_str().map(Into::into)),
            "response.completed" => *ended = true,
            "response.failed" => return Err(self.problem(d["response"].get("error"), 0)),
            "error" => return Err(self.problem(Some(d.get("error").filter(|e| truthy(Some(e))).unwrap_or(d)), 0)),
            "response.incomplete" => return Err(Fault::Failed("ChatGPT stopped in the middle of its answer".into())),
            _ => {}
        }
        Ok(None)
    }
    fn request(&self, chat: &Settings, history: &[Msg], _text: &str, _pictures: &[String], _think: bool) -> (Value, f64, f64) {
        let mut body = json!({"model": self.model, "instructions": chat.prompt, "reasoning": {"effort": "low"}, "store": false, "stream": true});
        body["input"] = Value::Array(messages(history));
        if let Some(tools) = &self.search.read().0 {
            body["tools"] = tools.clone();
            body["include"] = json!(["web_search_call.action.sources"]);
        }
        (body, chat.first_word.unwrap_or(20.0), chat.whole)
    }
}
