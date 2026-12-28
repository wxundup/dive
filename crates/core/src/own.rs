//! The user's own model, on this computer or on a server of theirs: finding it, trying it out and choosing it.
use dive_models::{keystore, own};
use dive_types::{Map, Value, json};

use crate::core::{CHEAP, Core};

impl Core {
    /// Asks a server which models it has. Without an address it looks for the usual programs on this computer.
    pub(crate) fn find_own(&self, typed: &str) {
        let typed = typed.trim().to_string();
        if self.own_waits(json!({"url": typed})) { return }
        self.go("own", move |c| {
            let (url, all) = if typed.is_empty() {
                match own::find() {
                    Some((_, url, all)) => (url.to_string(), Ok(all)),
                    None => (String::new(), Err(("LM Studio, Ollama, llama.cpp and vLLM do not answer here. Start the server in one of them, or type an address".to_string(), false))),
                }
            } else {
                match own::address(&typed) {
                    Ok(url) => { let all = own::models(&url, &own::key(&url), 10.0); (url, all) }
                    Err(why) => (typed, Err((why, false))),
                }
            };
            let (models, wrong, locked) = match all { Ok(m) => (m, None, false), Err((why, locked)) => (vec![], Some(why), locked) };
            c.own_is(json!({"url": url, "models": models, "locked": locked}), wrong);
        });
    }
    /// The key for the server that was asked last.
    pub(crate) fn own_key(&self, key: &str) {
        let (key, url) = (key.trim().to_string(), self.get(|s| s.own["url"].as_str().unwrap_or("").to_string()));
        if key.is_empty() || own::address(&url).is_err() { return }
        if !key.chars().all(|c| c.is_ascii_graphic()) { return self.add_note("own", Some("That is not a key")) }
        match own::save_key(&url, &key) {
            Ok(()) => self.find_own(&url),
            Err(e) => self.add_note("own", Some(&e.to_string())),
        }
    }
    /// Loads that model, and has it answer from now on when it can.
    pub(crate) fn pick_own(&self, model: &str) {
        let (model, known) = (model.to_string(), self.get(|s| s.own.clone()));
        let url = known["url"].as_str().unwrap_or("").to_string();
        if !known["models"].as_array().is_some_and(|m| m.contains(&json!(model))) { return }
        let mut waits = known.clone();
        waits["loads"] = json!(model);
        if self.own_waits(waits) { return }
        self.go("own", move |c| match own::try_out(&url, &model, &own::key(&url)) {
            Ok(server) => {
                let v = server.to_json();
                own::set(Some(server));
                c.set(|s| s.cfg.insert("own".into(), v));
                c.agent.forget_small();
                c.own_is(known, None);
                c.change(Map::from_iter([("model".to_string(), json!(own::NAME))]));
            }
            Err(why) => c.own_is(known, Some(why)),
        });
    }
    pub(crate) fn drop_own(&self) {
        own::set(None);
        keystore::remove_as(own::KEY);
        let chosen = self.set(|s| { s.cfg.insert("own".into(), Value::Null); s.own = Value::Null; s.cfg("model") == own::NAME });
        self.agent.forget_small();
        if chosen {
            let next = if (self.pc.has_claude)() { "auto" } else if (self.pc.has_key)() { CHEAP } else { "chatgpt" };
            self.change(Map::from_iter([("model".to_string(), json!(next))]));
        } else {
            self.write_config();
        }
        self.add_note("own", None);
    }
    /// Shows that a server is being asked. True: one is asked already.
    fn own_waits(&self, mut shown: Value) -> bool {
        shown["busy"] = json!(true);
        let busy = self.set(|s| if s.own["busy"] == true { true } else { s.own = shown; false });
        if !busy { self.add_note("own", None) }
        busy
    }
    fn own_is(&self, shown: Value, wrong: Option<String>) {
        self.set(|s| s.own = shown);
        self.add_note("own", wrong.as_deref());
    }
}
