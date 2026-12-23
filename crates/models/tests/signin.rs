//! The cases of tests/test_signin.py: signing in with ChatGPT and talking to the model, against a pretend OpenAI on this PC.
mod common;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD as B64;
use common::{Reply, Request, Server, serve};
use dive_models::chatgpt::{self, ChatGPT};
use dive_models::signin::{self, Account};
use dive_models::{http, keystore};
use dive_types::{Brain, Fault, Result, Value, json};
use sha2::{Digest, Sha256};
use windows::Win32::Security::Cryptography::*;

/// An RSA key of Windows' own making, to sign the pretend ID tokens with.
struct Key(BCRYPT_KEY_HANDLE);
unsafe impl Send for Key {}
unsafe impl Sync for Key {}
impl Key {
    fn new() -> Key {
        let mut k = BCRYPT_KEY_HANDLE::default();
        unsafe {
            BCryptGenerateKeyPair(BCRYPT_RSA_ALG_HANDLE, &mut k, 2048, 0).ok().unwrap();
            BCryptFinalizeKeyPair(k, 0).ok().unwrap();
        }
        Key(k)
    }
    /// (exponent, modulus)
    fn public(&self) -> (Vec<u8>, Vec<u8>) {
        let (mut blob, mut len) = (vec![0u8; 1024], 0);
        unsafe { BCryptExportKey(self.0, None, BCRYPT_RSAPUBLIC_BLOB, Some(&mut blob), &mut len, 0).ok().unwrap() };
        let at = |i: usize| u32::from_le_bytes(blob[i..i + 4].try_into().unwrap()) as usize;
        let (e, n) = (at(8), at(12));
        (blob[24..24 + e].to_vec(), blob[24 + e..24 + e + n].to_vec())
    }
    fn token(&self, claims: &Value) -> String {
        let signed = format!("{}.{}", B64.encode(json!({"alg": "RS256", "typ": "JWT", "kid": "1"}).to_string()), B64.encode(claims.to_string()));
        let hash = Sha256::digest(signed.as_bytes());
        let padding = BCRYPT_PKCS1_PADDING_INFO { pszAlgId: BCRYPT_SHA256_ALGORITHM };
        let (mut out, mut len) = (vec![0u8; 512], 0);
        unsafe { BCryptSignHash(self.0, Some(&padding as *const _ as *const _), &hash, Some(&mut out), &mut len, BCRYPT_PAD_PKCS1).ok().unwrap() };
        format!("{signed}.{}", B64.encode(&out[..len as usize]))
    }
}

/// The pretend OpenAI: what it saw and how it should behave.
struct O {
    seen: HashMap<String, String>,
    tokens: Vec<HashMap<String, String>>,
    revoked: Vec<HashMap<String, String>>,
    bodies: Vec<Value>,
    refresh: usize,
    live: String,
    claims: Value,
    other_key: bool,
    scope: String,
    back: Vec<(&'static str, &'static str)>,
    reply: Option<(u16, Vec<u8>)>,
    stale: usize,
    revoke: u16,
}

struct World {
    o: Arc<Mutex<O>>,
    server: Server,
    dir: PathBuf,
    a: Arc<Account>,
}
impl Drop for World {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn sse(events: &[Value]) -> Vec<u8> {
    events.iter().map(|e| format!("event: {}\ndata: {e}\n\n", e["type"].as_str().unwrap())).collect::<String>().into_bytes()
}
fn words(t: &[&str]) -> Vec<Value> {
    t.iter().map(|x| json!({"type": "response.output_text.delta", "delta": x})).chain([json!({"type": "response.completed", "response": {}})]).collect()
}
fn answer(status: u16, body: Value) -> Reply {
    Reply::Send(status, vec![], body.to_string().into_bytes())
}
fn challenge(verifier: &str) -> String {
    B64.encode(Sha256::digest(verifier.as_bytes()))
}

fn world() -> World {
    static N: AtomicUsize = AtomicUsize::new(0);
    let dir = std::env::temp_dir().join(format!("dive-models-signin-{}-{}", std::process::id(), N.fetch_add(1, Ordering::SeqCst)));
    let o = Arc::new(Mutex::new(O { seen: Default::default(), tokens: vec![], revoked: vec![], bodies: vec![], refresh: 0, live: String::new(), claims: json!({}), other_key: false,
        scope: signin::SCOPES.into(), back: vec![], reply: None, stale: 0, revoke: 200 }));
    let (state, key, other) = (o.clone(), Key::new(), Key::new());
    let auth: Arc<Mutex<String>> = Default::default();
    let here = auth.clone();
    let server = serve(move |r: &Request| {
        let mut o = state.lock().unwrap();
        if r.method == "GET" {
            if r.path.contains("jwks") {
                let (e, n) = key.public();
                return answer(200, json!({"keys": [{"kty": "RSA", "kid": "1", "use": "sig", "alg": "RS256", "n": B64.encode(n), "e": B64.encode(e)}]}));
            }
            if r.path == "/v1/models" {
                return answer(200, json!({"models": [{"slug": "gpt-x-astra", "display_name": "X Astra", "visibility": "list"}, {"slug": "gpt-x-luna", "display_name": "X Luna", "visibility": "list"}, {"slug": "secret", "visibility": "hide"}]}));
            }
            return answer(404, json!({}));
        }
        if r.path == "/v1/responses" {
            o.bodies.push(r.json());
            if o.stale > 0 {
                o.stale -= 1;
                return answer(401, json!({"detail": "no"}));
            }
            if r.headers["authorization"] != format!("Bearer {}", o.live) {
                return answer(401, json!({"detail": "no"}));
            }
            let (code, body) = o.reply.clone().unwrap_or_else(|| (200, sse(&words(&["{\"a\":\"key\",", "\"k\":\"tab\"}\n", "{\"a\":\"done\"}"]))));
            return Reply::Send(code, vec![], body);
        }
        let f: HashMap<String, String> = http::parse_qsl(&String::from_utf8_lossy(&r.body)).into_iter().collect();
        o.tokens.push(f.clone());
        if r.path.ends_with("/revoke") {
            let status = o.revoke;
            o.revoked.push(f);
            return answer(status, json!({}));
        }
        if f["grant_type"] == "refresh_token" {
            if f["refresh_token"] != format!("r{}", o.refresh) {
                return answer(400, json!({"error": "refresh_token_reused"}));
            }
            o.refresh += 1;
        } else {
            let good = challenge(&f["code_verifier"]) == o.seen["code_challenge"] && f["redirect_uri"] == o.seen["redirect_uri"];
            if !good || f["client_id"] != "oaiapp_1" {
                return answer(400, json!({"error": "invalid_grant"}));
            }
        }
        o.live = format!("access-{}", o.refresh);
        let now = dive_types::now() as i64;
        let mut claims = json!({"iss": *here.lock().unwrap(), "aud": "oaiapp_1", "sub": "u1", "email": "me@example.com", "iat": now, "exp": now + 600, "nonce": o.seen.get("nonce")});
        for (k, v) in o.claims.as_object().unwrap() {
            claims[k] = v.clone();
        }
        let idt = if o.other_key { &other } else { &key }.token(&claims);
        answer(200, json!({"access_token": o.live, "refresh_token": format!("r{}", o.refresh), "id_token": idt, "expires_in": 3600, "scope": o.scope}))
    });
    *auth.lock().unwrap() = server.url.clone();
    let a = Arc::new(Account::at(Some(dir.clone()), &server.url, &(server.url.clone() + "/v1")));
    World { o, server, dir, a }
}

impl World {
    /// What the browser does: allow it and come back to Dive.
    fn person(&self) -> impl FnOnce(&str) -> bool + '_ {
        |url: &str| {
            let mut o = self.o.lock().unwrap();
            o.seen = http::parse_qsl(url.split_once('?').unwrap().1).into_iter().collect();
            let mut q: Vec<(String, String)> = vec![("code".into(), "c".into()), ("state".into(), o.seen["state"].clone()), ("client_id".into(), "oaiapp_1".into())];
            for (k, v) in &o.back {
                q.retain(|x| x.0 != *k);
                q.push((k.to_string(), v.to_string()));
            }
            q.retain(|x| !x.1.is_empty());
            let address = format!("{}?{}", o.seen["redirect_uri"], http::urlencode(&q));
            std::thread::spawn(move || {
                let _ = http::fetch("GET", &address, &[], b"", Duration::from_secs(5));
            });
            true
        }
    }
    fn signed(&self) -> Arc<Account> {
        assert_eq!(self.a.sign_in(self.person()), Ok(true));
        self.a.clone()
    }
    fn seen(&self, k: &str) -> String {
        self.o.lock().unwrap().seen.get(k).cloned().unwrap_or_default()
    }
    fn again(&self) -> Account {
        Account::at(Some(self.dir.clone()), &self.server.url, &(self.server.url.clone() + "/v1"))
    }
}
fn fails<T: std::fmt::Debug>(r: Result<T>, says: &str) {
    match r {
        Err(Fault::Failed(why)) => assert!(why.contains(says), "{why:?} does not say {says:?}"),
        other => panic!("{says}: {other:?}"),
    }
}
fn fine() -> Result {
    Ok(())
}
fn ask(b: &ChatGPT, text: &str, pictures: &[&str]) -> Result<String> {
    let pictures: Vec<String> = pictures.iter().map(|s| s.to_string()).collect();
    b.ask(text, &pictures, false, &fine)?;
    let mut out = String::new();
    while let Some(x) = b.next(&fine)? {
        out += &x;
    }
    Ok(out)
}

#[test]
fn first_sign_in() {
    let w = world();
    let a = w.signed();
    assert_eq!((w.seen("client_id"), w.seen("agent_name_hint"), w.seen("resource"), w.seen("code_challenge_method")), ("dynamic_agent_client".into(), "Dive".into(), w.a.api.clone(), "S256".into()));
    assert!(w.seen("ext_agent_host_id").starts_with("urn:uuid:") && w.seen("scope").contains(signin::PLAN));
    assert_eq!((a.on(), a.email(), a.token(None), a.busy()), (true, "me@example.com".into(), Ok("access-0".into()), false));
    let models = a.models();
    assert_eq!(models, [("gpt-x-astra".into(), "X Astra".into()), ("gpt-x-luna".into(), "X Luna".into())]);
    assert_eq!(chatgpt::choose(&models, None), "gpt-x-luna");
    let raw = String::from_utf8_lossy(&std::fs::read(&a.path).unwrap()).into_owned();
    assert!(!raw.contains("access-0") && !raw.contains("me@example"));
    assert_eq!(w.again().token(None), Ok("access-0".into()));
}

#[test]
fn answers_that_must_not_count() {
    let w = world();
    type Change = fn(&mut O);
    let cases: [(Change, &str); 12] = [
        (|o| o.claims = json!({"nonce": "x"}), "nonce"), (|o| o.claims = json!({"aud": "other"}), "Audience"), (|o| o.claims = json!({"iss": "https://evil"}), "Issuer"),
        (|o| o.claims = json!({"exp": 1}), "Expired"), (|o| o.other_key = true, "Signature"), (|o| o.scope = "openid email".into(), "not allowed"),
        (|o| o.back = vec![("error", "access_denied")], "not allowed"), (|o| o.back = vec![("iss", "https://evil")], "did not come"), (|o| o.back = vec![("client_id", "")], "incomplete"),
        (|o| o.back = vec![("code", "")], "incomplete"), (|o| o.claims = json!({"sub": null}), "MissingRequiredClaim"), (|o| o.back = vec![("error", "server_error")], "refused the sign-in (server_error)"),
    ];
    for (change, says) in cases {
        {
            let mut o = w.o.lock().unwrap();
            (o.claims, o.other_key, o.scope, o.back) = (json!({}), false, signin::SCOPES.into(), vec![]);
            change(&mut o);
        }
        fails(w.a.sign_in(w.person()), says);
        assert!(!w.a.on());
    }
}

#[test]
fn a_stranger_cannot_answer_and_cancel_works() {
    let w = world();
    w.o.lock().unwrap().back = vec![("state", "guess")];
    let a = w.a.clone();
    let cancel = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(800));
        assert!(a.busy());
        assert_eq!(a.sign_in(|_| true), Ok(false), "one attempt at a time");
        a.cancel();
    });
    assert_eq!(w.a.sign_in(w.person()), Ok(false));
    cancel.join().unwrap();
    assert!(!w.a.on() && w.o.lock().unwrap().tokens.is_empty());
    fails(w.a.sign_in(|_| false), "The browser could not be opened");
}

#[test]
fn coming_back_uses_the_same_registration() {
    let w = world();
    let a = w.signed();
    let host = w.seen("ext_agent_host_id");
    assert_eq!(a.sign_out(), Ok(true));
    assert_eq!((w.o.lock().unwrap().revoked[0]["token"].clone(), a.on()), ("r0".into(), false));
    assert!(!a.data().contains_key("access_token"));
    w.o.lock().unwrap().back = vec![("client_id", "")];
    w.signed();
    assert_eq!((w.seen("client_id"), w.seen("ext_agent_host_id")), ("oaiapp_1".into(), host));
    assert!(!w.o.lock().unwrap().seen.contains_key("agent_name_hint"));
    w.o.lock().unwrap().claims = json!({"sub": "u2"});
    fails(a.sign_in(w.person()), "different");
}

#[test]
fn sign_out_without_an_answer_is_said() {
    let w = world();
    let a = w.signed();
    w.o.lock().unwrap().revoke = 400;
    assert_eq!(a.sign_out(), Ok(false));
    assert!(!a.on());
}

#[test]
fn one_refresh_for_many() {
    let w = world();
    let a = w.signed();
    a.set("expires", json!(0));
    let got: Vec<String> = std::thread::scope(|s| (0..8).map(|_| s.spawn(|| a.token(None).unwrap())).collect::<Vec<_>>().into_iter().map(|t| t.join().unwrap()).collect());
    assert!(got.iter().all(|t| t == "access-1"), "{got:?}");
    assert_eq!(w.o.lock().unwrap().refresh, 1);
    assert_eq!(w.again().get("refresh_token"), "r1");
}

#[test]
fn signed_out_elsewhere() {
    let w = world();
    let a = w.signed();
    a.set("expires", json!(0));
    w.o.lock().unwrap().refresh = 5;
    fails(a.token(None), "Sign in again");
    assert!(!a.on());
    fails(a.token(None), "Sign in to ChatGPT in Settings first");
}

#[test]
fn no_network() {
    let w = world();
    let a = w.signed();
    a.set("expires", json!(0));
    let gone = Account::at(Some(w.dir.clone()), "http://127.0.0.1:1", "http://127.0.0.1:1/v1");
    gone.set("expires", json!(0));
    fails(gone.token(None), "OpenAI could not be reached");
    assert!(gone.models().is_empty());
}

// --- the model
#[test]
fn a_reply_and_what_is_sent() {
    let w = world();
    let b = ChatGPT::new(w.signed(), "SYS", "gpt-x-luna");
    let got = ask(&b, "one\nActive window: A", &["AAA"]).unwrap();
    let actions: Vec<Value> = got.lines().map(|l| serde_json::from_str::<Value>(l).unwrap()["a"].clone()).collect();
    assert_eq!(actions, ["key", "done"]);
    ask(&b, "two\nActive window: B", &[]).unwrap();
    ask(&b, "three\nActive window: C", &["B1", "B2"]).unwrap();
    let o = w.o.lock().unwrap();
    let d = o.bodies.last().unwrap();
    let mut keys: Vec<&str> = d.as_object().unwrap().keys().map(String::as_str).collect();
    keys.sort();
    assert_eq!(keys, ["input", "instructions", "model", "reasoning", "store", "stream"]);
    assert_eq!((&d["store"], &d["stream"], &d["instructions"]), (&json!(false), &json!(true), &json!("SYS")));
    let roles: Vec<&str> = d["input"].as_array().unwrap().iter().map(|m| m["role"].as_str().unwrap()).collect();
    assert_eq!(roles, ["user", "assistant", "user", "assistant", "user"]);
    assert_eq!(d["input"][0]["content"], json!([{"type": "input_text", "text": "one"}]));
    let kinds: Vec<&str> = d["input"][4]["content"].as_array().unwrap().iter().map(|c| c["type"].as_str().unwrap()).collect();
    assert_eq!(kinds, ["input_image", "input_image", "input_text"]);
    assert_eq!((b.kind(), b.model(), b.needs_end(), b.broad(), b.turns()), ("chatgpt", "gpt-x-luna".into(), true, false, 3));
}

#[test]
fn an_old_token_is_renewed_once() {
    let w = world();
    let b = ChatGPT::new(w.signed(), "S", "m");
    w.o.lock().unwrap().stale = 1;
    assert!(ask(&b, "x", &[]).unwrap().contains("tab"));
    let seen = { let o = w.o.lock().unwrap(); (o.refresh, o.bodies.len()) };
    assert_eq!(seen, (1, 2));
    w.o.lock().unwrap().stale = 5;
    fails(ask(&b, "x", &[]), "Sign in again");
    assert_eq!(w.o.lock().unwrap().bodies.len(), 4);
}

#[test]
fn limits_and_broken_answers() {
    let w = world();
    let b = ChatGPT::new(w.signed(), "S", "m");
    let full = json!({"code": "subscription_sharing_usage_limit_exceeded"});
    let cut = &words(&["abc"])[..1];
    for (reply, says) in [((429, json!({"error": full}).to_string().into_bytes()), "limit"), ((200, sse(&[json!({"type": "response.failed", "response": {"error": full}})])), "limit"),
        ((403, br#"{"error":{"code":"subscription_sharing_user_not_eligible"}}"#.to_vec()), "cannot be used"),
        ((400, br#"{"error":{"code":"subscription_sharing_unsupported_capability","param":"model"}}"#.to_vec()), "model"),
        ((503, b"<html>".to_vec()), "unavailable"), ((200, sse(cut)), "broke off"), ((200, sse(&[json!({"type": "response.completed"})])), "empty"),
        ((200, sse(&[json!({"type": "response.incomplete"})])), "in the middle"), ((200, sse(&[json!({"type": "error", "code": "bad_thing"})])), "bad_thing")] {
        w.o.lock().unwrap().reply = Some(reply);
        // Failed, never Down: nothing takes over from the person's own model by itself
        fails(ask(&b, "x", &[]), says);
    }
}

/// Without a sign-in there is nothing to ask with.
#[test]
fn not_signed_in() {
    let w = world();
    let b = ChatGPT::new(w.a.clone(), "S", "m");
    assert!(!b.warm(1.0));
    fails(ask(&b, "x", &[]), "Sign in to ChatGPT in Settings first");
    assert!(w.a.models().is_empty());
}

#[test]
fn the_key_in_the_credential_manager() {
    // a name of its own: the real key is never read or changed
    let name = format!("Dive test key {}", std::process::id());
    assert_eq!(keystore::load_as(&name), "");
    keystore::save_as(&name, "sk-or-v1-invented-ünï").unwrap();
    assert_eq!(keystore::load_as(&name), "sk-or-v1-invented-ünï");
    keystore::remove_as(&name);
    keystore::remove_as(&name);
    assert_eq!(keystore::load_as(&name), "");

    for bad in ["", "two words", "smörgås", "tab\there"] {
        assert_eq!(keystore::check_at("http://127.0.0.1:1", bad).as_deref(), Some("That is not an OpenRouter key"));
    }
    let server = serve(|r| answer(match r.headers["authorization"].as_str() { "Bearer good" => 200, "Bearer odd" => 500, _ => 401 }, json!({})));
    let url = server.url.clone() + "/api/v1/key";
    assert_eq!(keystore::check_at(&url, "good"), None);
    assert_eq!(keystore::check_at(&url, "bad").as_deref(), Some("OpenRouter does not know this key"));
    assert_eq!(keystore::check_at(&url, "odd").as_deref(), Some("OpenRouter could not check the key (500). Try again"));
    assert_eq!(keystore::check_at("http://127.0.0.1:1", "good").as_deref(), Some("OpenRouter could not be reached. Try again"));
}
