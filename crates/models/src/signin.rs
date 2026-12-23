//! Sign in with ChatGPT, so requests use the person's own ChatGPT plan.
//!
//! This is OpenAI's flow for open source apps: https://developers.openai.com/siwc/token-sharing-open-source/sign-in
//! Every person registers their own client while signing in, so there is no client secret and nothing to configure.
//! The tokens are encrypted by Windows for this user and kept outside the project folder. Dive never logs them.
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use dive_types::{Fault, Map, Result, Value, json, now, py};
use parking_lot::Mutex;
use sha2::{Digest, Sha256};
use windows::Win32::Foundation::{HLOCAL, LocalFree};
use windows::Win32::Security::Cryptography::{BCRYPT_KEY_HANDLE, BCRYPT_PAD_PKCS1, BCRYPT_PKCS1_PADDING_INFO, BCRYPT_RSA_ALG_HANDLE, BCRYPT_RSAPUBLIC_BLOB, BCRYPT_SHA256_ALGORITHM, BCryptDestroyKey, BCryptImportKeyPair, BCryptVerifySignature, CRYPT_INTEGER_BLOB, CryptProtectData, CryptUnprotectData};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows::core::{PCWSTR, w};

use crate::{http, py_str, truthy, wide};

pub const AUTH: &str = "https://auth.openai.com";
pub const API: &str = "https://api.openai.com/v1";
pub const NAME: &str = "Dive";
pub const NEW_CLIENT: &str = "dynamic_agent_client";
/// the permission to use the ChatGPT plan
pub const PLAN: &str = "chatgpt.tokens.use.direct";
pub const SCOPES: &str = "openid profile email offline_access resource.invoke chatgpt.tokens.use.direct";
pub const USAGE: &str = "https://chatgpt.com/settings/usage";
/// seconds to finish in the browser
pub const WAIT: f64 = 300.0;
pub const GONE: [&str; 6] = ["invalid_grant", "invalid_refresh_token", "token_expired", "refresh_token_expired", "refresh_token_invalidated", "refresh_token_reused"];

fn page(text: &str) -> String {
    format!("<!doctype html><meta charset=utf-8><title>Dive</title><body style='font:600 20px/1.5 system-ui;margin:18vh auto;max-width:26em;padding:0 1em;color:#04263d'>{text}</body>")
}

fn oops<T>(why: impl Into<String>) -> Result<T> {
    Err(Fault::Failed(why.into()))
}

/// (status, answer). The answer is {} when it is not JSON.
fn post(url: &str, fields: &[(&str, &str)]) -> Result<(u16, Value)> {
    let body = http::urlencode(fields);
    let headers = [("Content-Type", "application/x-www-form-urlencoded".to_string()), ("Connection", "close".into())];
    let (status, raw) = http::fetch("POST", url, &headers, body.as_bytes(), Duration::from_secs(20)).map_err(|_| Fault::Failed("OpenAI could not be reached".into()))?;
    let answer = serde_json::from_slice::<Value>(&raw).ok().filter(Value::is_object).unwrap_or_else(|| json!({}));
    Ok((status, answer))
}

fn code(answer: &Value) -> String {
    let e = &answer["error"];
    let e = if e.is_object() { &e["code"] } else { e };
    if truthy(Some(e)) { py_str(e) } else { String::new() }
}

/// Constant time, so that guessing learns nothing.
fn same(a: &str, b: &str) -> bool {
    a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0, |d, (x, y)| d | (x ^ y)) == 0
}

fn token_urlsafe<const N: usize>() -> String {
    URL_SAFE_NO_PAD.encode(rand::random::<[u8; N]>())
}

fn b64(s: &str) -> Option<Vec<u8>> {
    URL_SAFE_NO_PAD.decode(s.trim_end_matches('=')).ok()
}

/// Whether `signature` is RS256 over `signed` by the key with modulus n and exponent e, checked by Windows.
fn rs256(n: &[u8], e: &[u8], signed: &[u8], signature: &[u8]) -> bool {
    let n: Vec<u8> = n.iter().copied().skip_while(|b| *b == 0).collect();
    if n.len() < 256 || n.len() > 1024 || e.is_empty() || e.len() > 8 {
        return false;
    }
    // BCRYPT_RSAPUBLIC_BLOB: magic "RSA1", bit length, exponent length, modulus length, two primes left out, then both numbers
    let mut blob = Vec::new();
    for x in [0x3141_5352u32, n.len() as u32 * 8, e.len() as u32, n.len() as u32, 0, 0] {
        blob.extend_from_slice(&x.to_le_bytes());
    }
    blob.extend_from_slice(e);
    blob.extend_from_slice(&n);
    let hash = Sha256::digest(signed);
    let padding = BCRYPT_PKCS1_PADDING_INFO { pszAlgId: BCRYPT_SHA256_ALGORITHM };
    let mut key = BCRYPT_KEY_HANDLE::default();
    unsafe {
        if BCryptImportKeyPair(BCRYPT_RSA_ALG_HANDLE, None, BCRYPT_RSAPUBLIC_BLOB, &mut key, &blob, 0).is_err() {
            return false;
        }
        let good = BCryptVerifySignature(key, Some(&padding as *const _ as *const _), &hash, signature, BCRYPT_PAD_PKCS1).is_ok();
        let _ = BCryptDestroyKey(key);
        good
    }
}

/// The checked contents of an ID token: signature, issuer, audience, expiry and nonce.
pub fn who(auth: &str, id_token: &str, client_id: &str, nonce: &str) -> Result<Value> {
    claims(auth, id_token, client_id).map_err(|kind| Fault::Failed(format!("The sign-in could not be verified ({kind})"))).and_then(|claims| {
        if same(&py_str(&claims["nonce"]), nonce) { Ok(claims) } else { oops("The sign-in could not be verified (nonce)") }
    })
}

/// The names of the errors are the ones PyJWT gives them.
fn claims(auth: &str, id_token: &str, client_id: &str) -> std::result::Result<Value, &'static str> {
    let parts: Vec<&str> = id_token.split('.').collect();
    let [head64, body64, sig64] = parts[..] else { return Err("DecodeError") };
    let json_of = |s: &str| b64(s).and_then(|b| serde_json::from_slice::<Value>(&b).ok()).filter(Value::is_object);
    let head = json_of(head64).ok_or("DecodeError")?;
    let (status, keys) = http::fetch("GET", &format!("{auth}/.well-known/jwks.json"), &[("Connection", "close".into())], b"", Duration::from_secs(20))
        .map_err(|_| "PyJWKClientConnectionError")?;
    if status != 200 {
        return Err("PyJWKClientConnectionError");
    }
    let keys: Value = serde_json::from_slice(&keys).map_err(|_| "PyJWKClientError")?;
    let kid = head["kid"].as_str().ok_or("PyJWKClientError")?;
    let key = keys["keys"].as_array().into_iter().flatten()
        .find(|k| k["kid"] == kid && k["kty"] == "RSA" && (k["use"].is_null() || k["use"] == "sig"))
        .ok_or("PyJWKClientError")?;
    if head["alg"] != "RS256" {
        return Err("InvalidAlgorithmError");
    }
    let part = |name: &str| key[name].as_str().and_then(b64).ok_or("PyJWKClientError");
    let signature = b64(sig64).ok_or("DecodeError")?;
    if !rs256(&part("n")?, &part("e")?, format!("{head64}.{body64}").as_bytes(), &signature) {
        return Err("InvalidSignatureError");
    }
    let claims = json_of(body64).ok_or("DecodeError")?;
    for name in ["exp", "iat", "iss", "aud", "sub", "nonce"] {
        if claims[name].is_null() {
            return Err("MissingRequiredClaimError");
        }
    }
    let whole = |v: &Value| v.as_f64().or_else(|| v.as_str().and_then(|s| s.trim().parse::<i64>().ok()).map(|i| i as f64)).map(f64::trunc);
    let (now, leeway) = (now(), 60.0);
    if whole(&claims["iat"]).ok_or("InvalidIssuedAtError")? > now + leeway {
        return Err("ImmatureSignatureError");
    }
    if !claims["nbf"].is_null() && whole(&claims["nbf"]).ok_or("DecodeError")? > now + leeway {
        return Err("ImmatureSignatureError");
    }
    if whole(&claims["exp"]).ok_or("DecodeError")? <= now - leeway {
        return Err("ExpiredSignatureError");
    }
    if claims["iss"] != auth {
        return Err("InvalidIssuerError");
    }
    let audience = match &claims["aud"] {
        Value::String(s) => vec![s.as_str()],
        Value::Array(a) if a.iter().all(Value::is_string) => a.iter().filter_map(Value::as_str).collect(),
        _ => return Err("InvalidAudienceError"),
    };
    if !audience.contains(&client_id) {
        return Err("InvalidAudienceError");
    }
    if !claims["sub"].is_string() {
        return Err("InvalidSubjectError");
    }
    Ok(claims)
}

fn dpapi(data: &[u8], seal: bool) -> Option<Vec<u8>> {
    let input = CRYPT_INTEGER_BLOB { cbData: data.len().try_into().ok()?, pbData: data.as_ptr() as *mut u8 };
    let mut out = CRYPT_INTEGER_BLOB::default();
    // Windows only reads the input, and the output is ours to copy and free.
    unsafe {
        if seal {
            CryptProtectData(&input, PCWSTR::null(), None, None, None, 0, &mut out).ok()?;
        } else {
            CryptUnprotectData(&input, None, None, None, None, 0, &mut out).ok()?;
        }
        let copy = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
        LocalFree(Some(HLOCAL(out.pbData as *mut _)));
        Some(copy)
    }
}

/// Opens an address in the person's browser.
pub fn open_browser(url: &str) -> bool {
    let url = wide(url);
    let done = unsafe { ShellExecuteW(None, w!("open"), PCWSTR(url.as_ptr()), PCWSTR::null(), PCWSTR::null(), SW_SHOWNORMAL) };
    done.0 as isize > 32
}

pub struct Account {
    pub path: PathBuf,
    /// Where OpenAI is. Tests stand in for it.
    pub auth: String,
    pub api: String,
    /// what is kept, locked only for a moment
    data: Mutex<Map<String, Value>>,
    /// a refresh token works once, so only one refresh at a time
    lock: Mutex<()>,
    attempt: Mutex<Option<Arc<AtomicBool>>>,
}

impl Account {
    pub fn new(folder: Option<PathBuf>) -> Account {
        Self::at(folder, AUTH, API)
    }
    pub fn at(folder: Option<PathBuf>, auth: &str, api: &str) -> Account {
        let folder = folder.unwrap_or_else(|| PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default()).join("Dive"));
        let path = folder.join("chatgpt.bin");
        // none yet, or made by another Windows user
        let data = std::fs::read(&path).ok().and_then(|sealed| dpapi(&sealed, false)).and_then(|raw| serde_json::from_slice::<Map<String, Value>>(&raw).ok()).unwrap_or_default();
        Account { path, auth: auth.into(), api: api.into(), data: Mutex::new(data), lock: Mutex::new(()), attempt: Mutex::new(None) }
    }

    fn save(&self, data: &Map<String, Value>) -> Result {
        let trouble = |_| Fault::Failed("The ChatGPT sign-in could not be saved".into());
        if let Some(folder) = self.path.parent() {
            std::fs::create_dir_all(folder).map_err(trouble)?;
        }
        let sealed = serde_json::to_vec(data).ok().and_then(|raw| dpapi(&raw, true)).ok_or_else(|| Fault::Failed("Windows could not encrypt the ChatGPT sign-in".into()))?;
        let new = self.path.with_extension("bin.new");
        std::fs::write(&new, sealed).map_err(trouble)?;
        std::fs::rename(&new, &self.path).map_err(trouble)
    }

    /// A kept value, "" when there is none.
    pub fn get(&self, key: &str) -> String {
        self.data.lock().get(key).and_then(Value::as_str).unwrap_or("").to_string()
    }
    /// Everything kept, secrets included.
    pub fn data(&self) -> Map<String, Value> {
        self.data.lock().clone()
    }
    pub fn set(&self, key: &str, value: Value) {
        self.data.lock().insert(key.into(), value);
    }
    pub fn on(&self) -> bool {
        truthy(self.data.lock().get("refresh_token"))
    }
    pub fn email(&self) -> String {
        if self.on() { self.get("email") } else { String::new() }
    }
    pub fn busy(&self) -> bool {
        self.attempt.lock().is_some()
    }

    // --- signing in ----------------------------------------------------------
    pub fn cancel(&self) {
        if let Some(stop) = self.attempt.lock().as_ref() {
            stop.store(true, Ordering::SeqCst);
        }
    }

    /// Opens the browser and waits for the person to come back. Returns false when they cancelled.
    pub fn sign_in(&self, browse: impl FnOnce(&str) -> bool) -> Result<bool> {
        let stop = Arc::new(AtomicBool::new(false));
        {
            let mut attempt = self.attempt.lock();
            if attempt.is_some() {
                return Ok(false);
            }
            *attempt = Some(stop.clone());
        }
        let done = self.signing_in(browse, &stop);
        *self.attempt.lock() = None;
        done
    }

    fn signing_in(&self, browse: impl FnOnce(&str) -> bool, stop: &AtomicBool) -> Result<bool> {
        if !truthy(self.data.lock().get("host")) {
            // names this installation, says nothing about the person
            let mut b = rand::random::<[u8; 16]>();
            (b[6], b[8]) = (b[6] & 0x0f | 0x40, b[8] & 0x3f | 0x80);
            let h: String = b.iter().map(|x| format!("{x:02x}")).collect();
            let mut data = self.data.lock();
            data.insert("host".into(), format!("urn:uuid:{}-{}-{}-{}-{}", &h[..8], &h[8..12], &h[12..16], &h[16..20], &h[20..]).into());
            self.save(&data)?;
        }
        let known = Some(self.get("client_id")).filter(|c| !c.is_empty());
        let (state, nonce, verifier) = (token_urlsafe::<32>(), token_urlsafe::<32>(), token_urlsafe::<64>());
        let unopened = || Fault::Failed("Dive could not wait for the browser".into());
        let server = TcpListener::bind(("127.0.0.1", 0)).map_err(|_| unopened())?;
        server.set_nonblocking(true).map_err(|_| unopened())?;
        let redirect = format!("http://127.0.0.1:{}/auth/callback", server.local_addr().map_err(|_| unopened())?.port());
        let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
        let client = known.clone().unwrap_or_else(|| NEW_CLIENT.into());
        let mut ask: Vec<(&str, String)> = vec![("client_id", client), ("ext_agent_host_id", self.get("host")), ("response_type", "code".into()), ("redirect_uri", redirect.clone()),
            ("scope", SCOPES.into()), ("resource", self.api.clone()), ("state", state.clone()), ("nonce", nonce.clone()), ("code_challenge_method", "S256".into()), ("code_challenge", challenge)];
        if known.is_none() {
            ask.push(("agent_name_hint", NAME.into()));
        } else {
            ask.extend([("id_token_hint", self.get("id_token")), ("login_hint", self.get("email"))].into_iter().filter(|x| !x.1.is_empty()));
        }
        if !browse(&format!("{}/api/accounts/authorize?{}", self.auth, http::urlencode(&ask))) {
            return oops("The browser could not be opened");
        }
        let end = Instant::now() + Duration::from_secs_f64(WAIT);
        let back: Arc<Mutex<Vec<(String, String)>>> = Arc::default();
        // Only while somebody signs in: a look for a new connection ten times a second.
        while back.lock().is_empty() {
            if stop.load(Ordering::SeqCst) {
                return Ok(false);
            }
            if Instant::now() > end {
                return oops("Nobody finished the sign-in in the browser");
            }
            match server.accept() {
                Ok((conn, _)) => {
                    let (state, back) = (state.clone(), back.clone());
                    // a browser may open a connection it never uses, which must not hold up the real one
                    std::thread::spawn(move || callback(conn, &state, &back));
                }
                Err(_) => std::thread::sleep(Duration::from_millis(100)),
            }
        }
        drop(server);
        let back = back.lock().clone();
        let got = |k: &str| back.iter().find(|x| x.0 == k).map(|x| x.1.as_str());
        if got("iss").is_some_and(|iss| iss != self.auth) {
            return oops("The answer did not come from OpenAI");
        }
        if let Some(error) = got("error") {
            return oops(if error == "access_denied" { "ChatGPT access was not allowed".to_string() } else { format!("OpenAI refused the sign-in ({})", py::head(error, 60)) });
        }
        let client = got("client_id").map(String::from).or_else(|| known.clone()).unwrap_or_default();
        let answer_code = got("code").unwrap_or("");
        if answer_code.is_empty() || client.is_empty() || client == NEW_CLIENT || known.as_ref().is_some_and(|k| *k != client) {
            return oops("OpenAI's answer was incomplete. Try again");
        }
        let fields = [("grant_type", "authorization_code"), ("client_id", &client), ("code", answer_code), ("code_verifier", &verifier), ("redirect_uri", &redirect), ("resource", &self.api)];
        let (status, t) = post(&format!("{}/api/accounts/oauth/token", self.auth), &fields)?;
        if status != 200 || !truthy(t.get("id_token")) || !truthy(t.get("access_token")) {
            let why = code(&t);
            return oops(format!("OpenAI refused the sign-in ({})", if why.is_empty() { status.to_string() } else { py::head(&why, 60).into() }));
        }
        let id_token = py_str(&t["id_token"]);
        let claims = who(&self.auth, &id_token, &client, &nonce)?;
        let subject = self.get("subject");
        if known.is_some() && !subject.is_empty() && claims["sub"] != subject.as_str() {
            return oops("That is a different ChatGPT account than before");
        }
        if !t["scope"].as_str().unwrap_or("").split_whitespace().any(|s| s == PLAN) {
            return oops("Dive was not allowed to use the ChatGPT plan. Sign in again and allow it");
        }
        if !truthy(t.get("refresh_token")) {
            return oops("OpenAI's answer was incomplete. Try again");
        }
        let _one = self.lock.lock();
        let mut data = self.data.lock();
        data.insert("client_id".into(), client.into());
        data.insert("subject".into(), claims["sub"].clone());
        data.insert("email".into(), claims.get("email").cloned().unwrap_or(json!("")));
        data.insert("id_token".into(), id_token.into());
        self.keep(&mut data, &t)?;
        Ok(true)
    }

    fn keep(&self, data: &mut Map<String, Value>, t: &Value) -> Result {
        data.insert("access_token".into(), t["access_token"].clone());
        let refresh = if truthy(t.get("refresh_token")) { t["refresh_token"].clone() } else { data.get("refresh_token").cloned().unwrap_or_default() };
        data.insert("refresh_token".into(), refresh);
        let lasts = t["expires_in"].as_f64().or_else(|| t["expires_in"].as_str().and_then(|s| s.parse().ok())).filter(|x| *x != 0.0).unwrap_or(3600.0);
        data.insert("expires".into(), json!(now() + lasts));
        self.save(data)
    }

    // --- using it --------------------------------------------------------------
    /// A working access token. `refused` is one the API just turned down.
    pub fn token(&self, refused: Option<&str>) -> Result<String> {
        let _one = self.lock.lock();
        if !self.on() {
            return oops("Sign in to ChatGPT in Settings first");
        }
        let access = self.get("access_token");
        let expires = self.data.lock().get("expires").and_then(Value::as_f64).unwrap_or(0.0);
        if refused != Some(&access) && !access.is_empty() && now() < expires - 120.0 {
            return Ok(access);
        }
        let (client, refresh) = (self.get("client_id"), self.get("refresh_token"));
        let fields = [("grant_type", "refresh_token"), ("client_id", &client), ("refresh_token", &refresh), ("resource", &self.api)];
        let (status, t) = post(&format!("{}/api/accounts/oauth/token", self.auth), &fields)?;
        if status == 200 && truthy(t.get("access_token")) {
            self.keep(&mut self.data.lock(), &t)?;
            return Ok(self.get("access_token"));
        }
        let why = code(&t);
        if GONE.contains(&why.as_str()) {
            self.clear()?;
            return oops("ChatGPT signed Dive out. Sign in again in Settings");
        }
        oops(format!("ChatGPT access could not be renewed ({}). Try again", if why.is_empty() { status.to_string() } else { py::head(&why, 60).into() }))
    }

    /// (id, name) of the models as this account may use them.
    pub fn models(&self) -> Vec<(String, String)> {
        let Ok(token) = self.token(None) else { return vec![] };
        let headers = [("Authorization", format!("Bearer {token}")), ("Connection", "close".into())];
        let Ok((200, raw)) = http::fetch("GET", &format!("{}/models", self.api), &headers, b"", Duration::from_secs(15)) else { return vec![] };
        let answer: Value = serde_json::from_slice(&raw).unwrap_or_default();
        let listed = answer["models"].as_array().into_iter().flatten().filter(|m| m["visibility"] == "list");
        listed.map(|m| {
            let slug = m["slug"].as_str()?.to_string();
            let name = m["display_name"].as_str().filter(|n| !n.is_empty()).unwrap_or(&slug).to_string();
            Some((slug, name))
        }).collect::<Option<Vec<_>>>().unwrap_or_default()
    }

    /// The registration and the host stay, for the next sign-in.
    fn clear(&self) -> Result {
        let mut data = self.data.lock();
        data.retain(|k, _| ["host", "client_id", "subject"].contains(&k.as_str()));
        self.save(&data)
    }

    /// Ends the session at OpenAI and here. Returns whether OpenAI confirmed it.
    pub fn sign_out(&self) -> Result<bool> {
        let _one = self.lock.lock();
        let (token, client) = (self.get("refresh_token"), self.get("client_id"));
        let mut ended = false;
        if !token.is_empty() {
            for wait in 0..3 {
                std::thread::sleep(Duration::from_secs(wait));
                let fields = [("token", token.as_str()), ("token_type_hint", "refresh_token"), ("client_id", &client)];
                let Ok((status, _)) = post(&format!("{}/api/accounts/oauth/revoke", self.auth), &fields) else { continue };
                ended = status == 200;
                if status < 500 {
                    break;
                }
            }
        }
        self.clear()?;
        Ok(ended || token.is_empty())
    }
}

/// One visit to the address the browser is sent back to.
fn callback(conn: TcpStream, state: &str, back: &Mutex<Vec<(String, String)>>) {
    let _ = conn.set_nonblocking(false);
    let _ = conn.set_read_timeout(Some(Duration::from_secs(10)));
    let mut reader = BufReader::new((&conn).take(65_536));
    let mut first = String::new();
    if reader.read_line(&mut first).is_err() {
        return;
    }
    let mut line = String::new();
    while reader.read_line(&mut line).is_ok_and(|n| n > 0) && !line.trim().is_empty() {
        line.clear();
    }
    let mut words = first.split_whitespace();
    let (Some("GET"), Some(target)) = (words.next(), words.next()) else { return };
    let target = target.split('#').next().unwrap_or("");
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    // the first value of each name counts
    let mut q: Vec<(String, String)> = vec![];
    for (k, v) in http::parse_qsl(query) {
        if !q.iter().any(|x| x.0 == k) {
            q.push((k, v));
        }
    }
    let mine = path == "/auth/callback" && same(q.iter().find(|x| x.0 == "state").map_or("", |x| &x.1), state);
    let body = page(if mine { "You can close this tab and go back to Dive." } else { "This page is not part of a sign-in." });
    let status = if mine { "200 OK" } else { "404 Not Found" };
    let _ = (&conn).write_all(format!("HTTP/1.0 {status}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nReferrer-Policy: no-referrer\r\n\r\n{body}", body.len()).as_bytes());
    if mine {
        let mut back = back.lock();
        if back.is_empty() {
            *back = q;
        }
    }
}
