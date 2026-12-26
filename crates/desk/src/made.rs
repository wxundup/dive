//! What a finished project looks like: its page in a browser of its own that nobody sees, on a picture.
//!
//! Others had a say in what is on that page, so it gets nothing. Every request is answered from its folder by this program, or not at all: no network, no other files, and
//! none of the sign-ins that Dive's own browser has.
use crate::browser::Browser;
use base64::{Engine, engine::general_purpose::STANDARD};
use dive_types::{Fault, Result, Value, failed, json};
use std::path::{Component, Path, PathBuf};
use std::time::{Duration, Instant};

const HOME: &str = "https://made.invalid/";
const SIZE: (u32, u32) = (1240, 800);
/// The least time it gets to draw itself, and the most, in seconds.
const DRAWS: (f64, f64) = (1.2, 12.0);

/// The page to open first, and the folder it belongs to.
fn page(folder: &Path) -> Option<(PathBuf, String)> {
    let first = ["", "dist", "build", "docs", "public", "site"].iter().map(|d| folder.join(d)).find(|d| d.join("index.html").is_file()).map(|d| (d, "index.html".to_string()));
    first.or_else(|| {
        let mut all: Vec<String> = std::fs::read_dir(folder).ok()?.flatten().filter_map(|e| e.file_name().into_string().ok()).filter(|n| n.to_lowercase().ends_with(".html")).collect();
        (all.len() == 1).then(|| (folder.to_path_buf(), all.remove(0)))
    })
}
fn kind(file: &Path) -> &'static str {
    match file.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase().as_str() {
        "html" | "htm" => "text/html; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "json" => "application/json",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "gif" => "image/gif",
        "woff2" => "font/woff2",
        "wasm" => "application/wasm",
        _ => "application/octet-stream",
    }
}
/// The file in this folder that an address of the page means. None for all that is not in there.
fn file(folder: &Path, url: &str) -> Option<PathBuf> {
    let rest = url.strip_prefix(HOME)?.split(['?', '#']).next()?;
    let (mut bytes, mut out) = (rest.bytes(), vec![]);
    while let Some(b) = bytes.next() {
        out.push(if b != b'%' { b } else { let hex = [bytes.next()?, bytes.next()?]; u8::from_str_radix(std::str::from_utf8(&hex).ok()?, 16).ok()? });
    }
    let name = String::from_utf8(out).ok()?;
    let name = Path::new(if name.is_empty() { "index.html" } else { &name });
    if name.components().any(|c| !matches!(c, Component::Normal(_))) || name.to_string_lossy().contains([':', '\\']) { return None }
    // a link in there may still lead out
    let (at, folder) = (folder.join(name).canonicalize().ok()?, folder.canonicalize().ok()?);
    (at.starts_with(folder) && at.is_file()).then_some(at)
}

/// Takes the picture of what is in this folder and saves it as `to`. Without a page there is nothing to take.
pub fn picture(folder: &Path, to: &Path) -> Result {
    let Some((folder, first)) = page(folder) else { return failed("There is no page in it") };
    let _lit = crate::light::Keep::on(); // with the screen off, a browser draws nothing
    let own = std::env::temp_dir().join(format!("dive_look_{}_{}", std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |t| t.subsec_nanos())));
    // its profile is thrown away, so nobody has to be asked for the keys of their Mac because of it
    let browser = Browser::start(&format!("{}-look-{}", crate::apart::NAME, std::process::id()), &own, &["\"--host-resolver-rules=MAP * ~NOTFOUND\"", "--force-prefers-reduced-motion", "--use-mock-keychain"])?;
    let got = takes(&browser, &folder, &first);
    browser.close();
    for _ in 0..20 { if std::fs::remove_dir_all(&own).is_ok() { break } std::thread::sleep(Duration::from_millis(100)); }
    let jpeg = got?;
    let seen = image::load_from_memory(&jpeg).map_err(|e| Fault::Failed(e.to_string()))?.into_luma8();
    let (low, high) = seen.iter().fold((255u8, 0u8), |b, p| (b.0.min(*p), b.1.max(*p)));
    if high - low < 12 { return failed("The page stayed empty") }
    std::fs::write(to, jpeg).map_err(|e| Fault::Failed(e.to_string()))
}
fn takes(b: &Browser, folder: &Path, first: &str) -> Result<Vec<u8>> {
    let word = |v: &Value| v.as_str().unwrap_or("").to_string();
    let made = b.ask("", "Target.createTarget", json!({"url": "about:blank", "newWindow": true, "width": SIZE.0, "height": SIZE.1}))?;
    let tab = word(&b.ask("", "Target.attachToTarget", json!({"targetId": made["targetId"], "flatten": true}))?["sessionId"]);
    let _ = b.ask("", "Browser.setDownloadBehavior", json!({"behavior": "deny"}));
    b.ask(&tab, "Page.enable", json!({}))?;
    b.ask(&tab, "Fetch.enable", json!({"patterns": [{"urlPattern": "*"}]}))?;
    b.ask(&tab, "Emulation.setDeviceMetricsOverride", json!({"width": SIZE.0, "height": SIZE.1, "deviceScaleFactor": 1, "mobile": false}))?;
    // it answers only once the first request is answered, so nothing waits for it
    let gone = b.ask_until(&tab, "Page.navigate", json!({"url": format!("{HOME}{}", first.replace('%', "%25").replace(' ', "%20").replace('#', "%23").replace('?', "%3F"))}), 1.0, &|| b.waits(|e| e.method == "Fetch.requestPaused"));
    if let Some(Err(e)) = gone { return Err(e) }
    let (begun, mut loaded, mut last) = (Instant::now(), None, Instant::now());
    while begun.elapsed().as_secs_f64() < DRAWS.1 {
        for e in b.events(|e| e.session == tab) {
            match e.method.as_str() {
                "Fetch.requestPaused" => {
                    last = Instant::now();
                    let id = &e.params["requestId"];
                    match file(folder, &word(&e.params["request"]["url"])).and_then(|f| Some((kind(&f), std::fs::read(f).ok()?))) {
                        Some((kind, body)) => b.ask(&tab, "Fetch.fulfillRequest", json!({"requestId": id, "responseCode": 200, "responseHeaders": [{"name": "Content-Type", "value": kind}], "body": STANDARD.encode(body)})),
                        None => b.ask(&tab, "Fetch.failRequest", json!({"requestId": id, "errorReason": "AddressUnreachable"})),
                    }.ok();
                }
                "Page.javascriptDialogOpening" => { let _ = b.ask_for(&tab, "Page.handleJavaScriptDialog", json!({"accept": false}), 3.0); }
                "Page.loadEventFired" => loaded = Some(Instant::now()),
                _ => {}
            }
        }
        if loaded.is_some_and(|l| l.elapsed().as_secs_f64() > DRAWS.0) && last.elapsed().as_secs_f64() > 0.4 { break }
        std::thread::sleep(Duration::from_millis(15));
    }
    let shot = b.ask_for(&tab, "Page.captureScreenshot", json!({"format": "jpeg", "quality": 86}), 12.0)?;
    STANDARD.decode(word(&shot["data"])).map_err(|e| Fault::Failed(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_what_is_in_the_folder() {
        let at = std::env::temp_dir().join(format!("dive_look_test_{}", std::process::id()));
        std::fs::create_dir_all(at.join("site/my pictures")).unwrap();
        std::fs::write(at.join("key.txt"), "x").unwrap();
        std::fs::write(at.join("site/index.html"), "x").unwrap();
        std::fs::write(at.join("site/my pictures/a.png"), "x").unwrap();
        assert_eq!(page(&at), Some((at.join("site"), "index.html".into())));
        let site = at.join("site");
        for ok in ["", "index.html", "index.html?a=1#b", "my%20pictures/a.png"] { assert!(file(&site, &format!("{HOME}{ok}")).is_some(), "{ok}") }
        for no in ["../key.txt", "%2e%2e/key.txt", "..%2fkey.txt", "..%5ckey.txt", "C:/Windows/win.ini", "%2f%2fhost/a", "nothing.js", "my%20pictures", "%zz"] { assert_eq!(file(&site, &format!("{HOME}{no}")), None, "{no}") }
        for no in ["https://example.com/index.html", "file:///C:/Windows/win.ini", "https://made.invalid.example.com/index.html"] { assert_eq!(file(&site, no), None, "{no}") }
        std::fs::remove_dir_all(&at).unwrap();
    }
}
