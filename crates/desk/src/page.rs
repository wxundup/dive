//! The pages of one job in Dive's own browser: read as text with a number on everything that can be used, worked by those numbers, photographed when only a picture helps.
//!
//! Several steps can be handed over at once. After them comes what changed, so nobody has to ask for the whole page again.
use crate::browser::Browser;
use dive_types::{Area, Element, Fault, Result, Value, failed, json, py};
use parking_lot::Mutex;
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

const EYES: &str = include_str!("page.js");
const CLIP: &str = include_str!("clip.js");
/// Letters of a page in one answer. The rest is there to ask for.
pub const MOST: usize = 9000;
/// The numbers of a frame from elsewhere begin at its place in the list times this.
const FRAME: u64 = 10_000;
/// how long a page may go on changing before it is read all the same, in seconds
const RESTLESS: f64 = 1.5;
/// and how long it may load
const LOADS: f64 = 10.0;

/// What a step would do, for whoever decides about it: which control, by the name the page gives it.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Meaning {
    /// press, switch, fill, choose, upload, answer, or "" for what changes nothing by itself
    pub what: &'static str,
    pub role: String,
    pub name: String,
    pub value: String,
    /// for a press: what is filled in beside it, as "Your bid: 45"
    pub with: String,
}
#[derive(Clone, Default)]
struct Part {
    id: String,
    session: String,
    /// the frame it is in, and the number of the element that holds it there
    within: usize,
    holder: u64,
}
#[derive(Clone, Debug)]
struct Question {
    text: String,
    kind: String,
}
#[derive(Default)]
struct Tab {
    target: String,
    session: String,
    parts: Vec<Part>,
    /// frames of other sites, which the browser keeps in programs of their own
    apart: Vec<(String, String)>,
    /// what was shown of it last: address, title, lines
    told: (String, String, Vec<String>),
    /// the lines there are now, when a step has read them in between and the model has not been told
    since: Vec<String>,
    question: Option<Question>,
    /// the control that was pressed last
    pressed: String,
    /// another page has come since the numbers were given out
    new: bool,
    /// what the last picture showed, if it was one thing only, and how much larger
    looked: Option<(u64, f64)>,
    /// whether there was a picture at all
    pictured: bool,
    notes: Vec<String>,
    /// where the page asks for a file right now
    chooser: Option<(String, Value)>,
    /// when it last wanted to print
    printed: f64,
    /// downloads under way: their id and name
    fetches: std::collections::HashMap<String, String>,
    loading: bool,
    asked: HashSet<String>,
    title: String,
    url: String,
    /// whether it looks like a page that knows who the user is
    signed: bool,
}
/// The page in front, for whoever decides about a step.
#[derive(Clone, Debug, Default)]
pub struct At {
    pub title: String,
    pub url: String,
    pub signed: bool,
}
pub struct Pages {
    browser: Arc<Browser>,
    tabs: Mutex<Vec<Tab>>,
    folder: PathBuf,
    /// what was copied last: words, and the same as a piece of a page
    copied: Mutex<Copied>,
}
/// Text and HTML, and when it was copied.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Copied {
    pub text: String,
    pub html: String,
    pub at: f64,
}
pub struct Shot {
    pub jpeg: String,
    pub text: String,
}

fn number(v: &Value) -> Option<u64> {
    v.as_u64().or_else(|| v.as_str().and_then(|s| s.trim().trim_matches(['[', ']']).split(' ').next()?.parse().ok()))
}
fn text(v: &Value) -> String {
    match v { Value::String(s) => s.clone(), Value::Null => String::new(), v => v.to_string() }
}
fn option(s: &Value) -> String {
    text(if s["option"].is_null() { &s["text"] } else { &s["option"] })
}
/// The answer to a question of the page, if it says one.
fn yes(s: &Value) -> Option<bool> {
    s["yes"].as_bool().or_else(|| match text(if s["yes"].is_null() { &s["text"] } else { &s["yes"] }).to_lowercase().as_str() { "yes" | "ok" | "true" => Some(true), "no" | "cancel" | "false" => Some(false), _ => None })
}
/// The same steps with a place written as "on": [660, 340] or {"x": 660, "y": 340} put where a place belongs.
fn plain(steps: &[Value]) -> Vec<Value> {
    steps.iter().map(|s| match s["on"].as_array().map(|a| (a.len(), a.first().and_then(Value::as_f64), a.get(1).and_then(Value::as_f64))) {
        Some((2, Some(x), Some(y))) => { let mut s = s.clone(); (s["on"], s["x"], s["y"]) = (Value::Null, json!(x), json!(y)); s }
        None if s["on"]["x"].is_number() && s["on"]["y"].is_number() => { let mut s = s.clone(); let at = s["on"].take(); (s["x"], s["y"]) = (at["x"].clone(), at["y"].clone()); s }
        _ => s.clone(),
    }).collect()
}
/// What a step waits for, in words. "" when it only lets time pass.
fn wanted(s: &Value) -> String {
    let what = if s["for"].is_null() { &s["on"] } else { &s["for"] };
    if what.is_null() { return String::new() }
    let what = format!("“{}”", py::head(&text(what), 80));
    match (s["over"].as_f64(), s["under"].as_f64()) {
        (Some(n), _) => format!("{what} is over {n}"),
        (_, Some(n)) => format!("{what} is under {n}"),
        _ if s["gone"] == true => format!("{what} is gone"),
        _ => format!("{what} is there"),
    }
}
/// What steps that begin with waiting wait for: "once “Total” is over 150".
pub fn until(steps: &[Value]) -> String {
    let all: Vec<String> = steps.iter().take_while(|s| s["do"] == "wait").map(wanted).filter(|w| !w.is_empty()).collect();
    if all.is_empty() { String::new() } else { format!("once {}", all.join(" and ")) }
}
/// Where the browser puts downloads until the job they belong to takes them.
pub fn landing() -> PathBuf {
    std::env::temp_dir().join(format!("dive_downloads_{}", std::process::id()))
}
fn js(v: &str) -> String {
    Value::String(v.into()).to_string()
}

/// Runs a line in the page itself, beside its own scripts.
fn evaluate(b: &Browser, session: &str, code: &str) -> Result<Value> {
    let got = b.ask_for(session, "Runtime.evaluate", json!({"expression": code, "returnByValue": true}), 3.0)?;
    if let Some(e) = got.get("exceptionDetails") { return failed(format!("The page could not do that: {}", py::head(&text(&e["exception"]["description"]), 200))) }
    Ok(got["result"]["value"].clone())
}
/// Keeps what this page copies away from the clipboard of the user.
pub fn private(b: &Browser, session: &str) {
    let _ = b.ask_for(session, "Page.addScriptToEvaluateOnNewDocument", json!({"source": CLIP, "runImmediately": true}), 3.0);
}
const COPIED: &str = "__clip.at ? {text: __clip.text, html: __clip.html, at: __clip.at} : null";
fn newer(got: &Value, copied: &mut Copied) {
    let at = got["at"].as_f64().unwrap_or(0.0);
    if at > copied.at { *copied = Copied { text: text(&got["text"]), html: text(&got["html"]), at } }
}
/// Before ctrl+c, ctrl+x or ctrl+v: keeps the browser from doing them itself. Without that the key is not sent at all.
pub fn hush(b: &Browser, sessions: &[&str]) -> Result {
    for s in sessions {
        let _ = evaluate(b, s, CLIP);
        if evaluate(b, s, "__clip.listen()").is_ok_and(|v| v == true) { return Ok(()) }
    }
    failed("Copying and pasting does not work here. Read the text and type it instead")
}
/// What ctrl+c, ctrl+x and ctrl+v do, after the page has heard of the key. sessions: the page, then its frames from elsewhere. The clipboard of Windows has no part in it.
pub fn clipboard(b: &Browser, sessions: &[&str], what: &str, copied: &mut Copied) -> Result {
    for s in sessions {
        newer(&evaluate(b, s, COPIED).unwrap_or_default(), copied);
        if evaluate(b, s, "__clip.taken")? == true {
            newer(&evaluate(b, s, COPIED).unwrap_or_default(), copied);
            return Ok(());
        }
        if what != "paste" {
            if evaluate(b, s, &format!("__clip.take('{what}')"))? == "elsewhere" { continue }
            newer(&evaluate(b, s, COPIED).unwrap_or_default(), copied);
            return Ok(());
        }
        let done = evaluate(b, s, &format!("Object.assign(__clip, {{text: {}, html: {}, at: {}}}).give()", js(&copied.text), js(&copied.html), copied.at))?;
        if done == "elsewhere" { continue }
        if done != true && !copied.text.is_empty() { b.ask_for(s, "Input.insertText", json!({"text": copied.text}), 8.0)?; }
        return Ok(());
    }
    Ok(())
}

impl Pages {
    /// folder: where downloads go.
    pub fn new(browser: Arc<Browser>, folder: PathBuf) -> Self {
        Self { browser, tabs: Mutex::default(), folder, copied: Mutex::default() }
    }
    pub fn any(&self) -> bool {
        !self.tabs.lock().is_empty()
    }

    // --- tabs -------------------------------------------------------------------------
    fn attach(&self, target: String) -> Result<Tab> {
        let b = &self.browser;
        let session = text(&b.ask("", "Target.attachToTarget", json!({"targetId": target, "flatten": true}))?["sessionId"]);
        for m in ["Page.enable", "Network.enable", "DOM.enable"] { b.ask(&session, m, json!({}))?; }
        let _ = b.ask(&session, "Page.setInterceptFileChooserDialog", json!({"enabled": true}));
        private(b, &session);
        b.ask(&session, "Target.setAutoAttach", json!({"autoAttach": true, "waitForDebuggerOnStart": false, "flatten": true}))?;
        let _ = b.ask(&session, "Emulation.setFocusEmulationEnabled", json!({"enabled": true})); // every page believes it is the one in front
        Ok(Tab { target, session, ..Tab::default() })
    }
    fn open(&self) -> Result<Tab> {
        // each in a window of its own, so that none is behind another and stops drawing
        let made = self.browser.ask("", "Target.createTarget", json!({"url": "about:blank", "newWindow": true, "width": 1300, "height": 950}))?;
        // the browser knows one folder for all jobs. Each takes its own downloads out of there, by their ids
        let _ = std::fs::create_dir_all(landing());
        let _ = self.browser.ask("", "Browser.setDownloadBehavior", json!({"behavior": "allowAndName", "downloadPath": landing(), "eventsEnabled": true}));
        self.attach(text(&made["targetId"]))
    }
    pub fn close(&self) {
        for t in self.tabs.lock().drain(..) { let _ = self.browser.ask_for("", "Target.closeTarget", json!({"targetId": t.target}), 2.0); }
    }
    fn with<T>(&self, work: impl FnOnce(&Self, &mut Tab) -> Result<T>) -> Result<T> {
        let mut tabs = self.tabs.lock();
        let Some(t) = tabs.last_mut() else { return failed("No page is open yet. Open one with go") };
        work(self, t)
    }
    /// Takes note of what happened by itself.
    fn catch_up(&self, t: &mut Tab) {
        let mine = |s: &str| s == t.session || t.apart.iter().any(|a| a.1 == s);
        for e in self.browser.events(|e| mine(&e.session)) {
            let p = &e.params;
            match e.method.as_str() {
                "Page.javascriptDialogOpening" => {
                    let (kind, said) = (text(&p["type"]), text(&p["message"]));
                    if kind == "alert" || kind == "beforeunload" {
                        let _ = self.browser.ask_for(&e.session, "Page.handleJavaScriptDialog", json!({"accept": true}), 3.0);
                        if kind == "alert" { t.notes.push(format!("The page said: “{}”", py::head(&said, 400))) }
                    } else {
                        t.question = Some(Question { text: py::head(&said, 600).into(), kind });
                    }
                }
                "Page.javascriptDialogClosed" => t.question = None,
                "Page.frameNavigated" if p["frame"]["parentId"].is_null() && e.session == t.session => {
                    t.parts.clear();
                    t.apart.clear();
                    t.asked.clear();
                    t.new = true;
                    t.looked = None;
                }
                "Page.fileChooserOpened" => {
                    t.chooser = Some((e.session.clone(), p["backendNodeId"].clone()));
                    t.notes.push("The page asks for a file. Give it one with upload, without \"on\"".into());
                }
                "Page.frameStartedLoading" if p["frameId"] == t.target => t.loading = true,
                "Page.frameStoppedLoading" if p["frameId"] == t.target => t.loading = false,
                "Page.downloadWillBegin" => { t.fetches.insert(text(&p["guid"]), text(&p["suggestedFilename"])); }
                "Page.downloadProgress" if p["state"] != "inProgress" => if let Some(name) = t.fetches.remove(p["guid"].as_str().unwrap_or("")) {
                    t.notes.push(if p["state"] == "completed" { self.fetched(p["guid"].as_str().unwrap_or(""), &name) } else { format!("The download of {name} was broken off") });
                },
                "Target.attachedToTarget" if p["targetInfo"]["type"] == "iframe" => {
                    let s = text(&p["sessionId"]);
                    let _ = self.browser.ask_for(&s, "Page.enable", json!({}), 3.0);
                    let _ = self.browser.ask_for(&s, "Page.setInterceptFileChooserDialog", json!({"enabled": true}), 3.0);
                    private(&self.browser, &s);
                    t.apart.push((text(&p["targetInfo"]["targetId"]), s));
                }
                "Target.detachedFromTarget" => t.apart.retain(|a| p["sessionId"] != a.1.as_str()),
                "Network.requestWillBeSent" if matches!(p["type"].as_str(), Some("XHR" | "Fetch" | "Document")) => { t.asked.insert(text(&p["requestId"])); }
                "Network.loadingFinished" | "Network.loadingFailed" => { t.asked.remove(p["requestId"].as_str().unwrap_or("")); }
                _ => {}
            }
        }
    }
    /// Brings a download into the folder of the job. When there is a file of that name already, the new one gets a number.
    fn fetched(&self, id: &str, name: &str) -> String {
        let name = dive_types::re!(r#"[<>:"/\\|?*\x00-\x1f]+"#).replace_all(name, " ").trim().to_string();
        let (stem, end) = name.rsplit_once('.').map_or((name.as_str(), String::new()), |n| (n.0, format!(".{}", n.1)));
        let to = (1..).map(|n| self.folder.join(if n == 1 { name.clone() } else { format!("{stem} ({n}){end}") })).find(|p| !p.exists()).unwrap_or_default();
        let from = landing().join(id);
        let put = std::fs::create_dir_all(&self.folder).and_then(|_| std::fs::rename(&from, &to).or_else(|_| std::fs::copy(&from, &to).and_then(|_| std::fs::remove_file(&from))));
        match put { Ok(()) => format!("Downloaded: {}", to.display()), Err(e) => format!("{name} was downloaded but could not be saved: {e}") }
    }
    /// A page that another one opened belongs to this job too, and is the one to look at.
    fn opened(&self, tabs: &mut Vec<Tab>) {
        let Ok(all) = self.browser.ask_for("", "Target.getTargets", json!({}), 3.0) else { return };
        let all: Vec<&Value> = all["targetInfos"].as_array().into_iter().flatten().filter(|i| i["type"] == "page").collect();
        tabs.retain(|t| all.iter().any(|i| i["targetId"] == t.target.as_str()));
        for i in &all {
            let new = !tabs.iter().any(|t| i["targetId"] == t.target.as_str()) && tabs.iter().any(|t| i["openerId"] == t.target.as_str());
            if new && let Ok(mut t) = self.attach(text(&i["targetId"])) {
                t.notes.push("This page opened in a new tab".into());
                t.loading = true;
                tabs.push(t);
            }
        }
    }

    // --- asking the page ----------------------------------------------------------------
    fn stuck(&self, t: &Tab) -> bool {
        t.question.is_some() || self.browser.waits(|e| e.method == "Page.javascriptDialogOpening" && (e.session == t.session || t.apart.iter().any(|a| a.1 == e.session)))
    }
    fn main(t: &Tab) -> Part {
        Part { id: t.target.clone(), session: t.session.clone(), ..Part::default() }
    }
    /// Runs one line of ours in a frame.
    fn run(&self, t: &Tab, part: &Part, line: &str) -> Result<Value> {
        let world = || -> Result<Value> {
            let ask = |method: &str, params: Value, seconds: f64| {
                self.browser.ask_until(&part.session, method, params, seconds, &|| self.stuck(t))
                    .unwrap_or_else(|| failed(if self.stuck(t) { "The page shows a question first" } else { "The page did not answer" }))
            };
            let made = ask("Page.createIsolatedWorld", json!({"frameId": part.id, "worldName": "dive"}), 5.0)?;
            let context = &made["executionContextId"];
            let ask = |code: String| -> Result<Value> {
                let answer = ask("Runtime.evaluate", json!({"expression": code, "contextId": context, "returnByValue": true}), 8.0)?;
                match answer.get("exceptionDetails") {
                    Some(e) => failed(format!("The page could not be read: {}", py::head(&text(&e["exception"]["description"]), 200))),
                    None => Ok(answer["result"]["value"].clone()),
                }
            };
            if ask("typeof dive === 'object'".into())? != true { ask(EYES.into())?; }
            ask(line.into())
        };
        // while a page is being replaced by the next one there is a moment without either
        world().or_else(|e| if self.stuck(t) || matches!(&e, Fault::Failed(s) if s.starts_with("The page")) { Err(e) } else { std::thread::sleep(Duration::from_millis(120)); world() })
    }
    /// The frame a number belongs to.
    fn part(&self, t: &Tab, n: u64) -> Result<Part> {
        match (n / FRAME) as usize { 0 => Ok(Self::main(t)), k => t.parts.get(k - 1).cloned().ok_or_else(|| Fault::Failed(format!("There is no {n} on this page any more"))) }
    }
    /// Where a frame begins in the picture of the page.
    fn offset(&self, t: &Tab, part: &Part) -> (f64, f64) {
        if part.holder == 0 { return (0.0, 0.0) }
        let up = if part.within == 0 { Self::main(t) } else { t.parts.get(part.within - 1).cloned().unwrap_or_default() };
        let (x, y) = self.offset(t, &up);
        let b = self.run(t, &up, &format!("(b => ({{x: b.left + (dive.node({0})?.clientLeft || 0), y: b.top + (dive.node({0})?.clientTop || 0)}}))(dive.spot({0}, true))", part.holder)).unwrap_or_default();
        (x + b["x"].as_f64().unwrap_or(0.0), y + b["y"].as_f64().unwrap_or(0.0))
    }
    /// A thing on the page, with its place in the picture.
    fn spot(&self, t: &Tab, n: u64, still: bool) -> Result<Value> {
        let part = self.part(t, n)?;
        let mut s = self.run(t, &part, &format!("dive.spot({n}, {still})"))?;
        if s["gone"] == true || s.is_null() { return failed(format!("There is no {n} on this page any more. Read the page again")) }
        let (dx, dy) = self.offset(t, &part);
        for (k, d) in [("x", dx), ("left", dx), ("y", dy), ("top", dy)] { s[k] = json!(s[k].as_f64().unwrap_or(0.0) + d) }
        if part.holder != 0 && !still && text(&s["over"]).is_empty() {
            let up = if part.within == 0 { Self::main(t) } else { t.parts.get(part.within - 1).cloned().unwrap_or_default() };
            let (ux, uy) = self.offset(t, &up);
            s["over"] = self.run(t, &up, &format!("dive.over({}, {}, {})", part.holder, s["x"].as_f64().unwrap_or(0.0) - ux, s["y"].as_f64().unwrap_or(0.0) - uy))?;
        }
        Ok(s)
    }
    /// Which one is meant: a number, or the name it has on the page.
    fn which(t: &Tab, v: &Value) -> Option<u64> {
        number(v).or_else(|| {
            let want = v.as_str()?.to_lowercase();
            let want = want.replace(['"', '“', '”'], "");
            let want = want.trim();
            let all: Vec<(u64, String, String)> = if t.since.is_empty() { &t.told.2 } else { &t.since }.iter().flat_map(|l| dive_types::re!(r#"\[(\d+) ([a-z ]+?) "([^"]*)""#).captures_iter(l.as_str()).flatten().filter_map(|c| Some((c[1].parse().ok()?, c[2].to_string(), c[3].to_lowercase()))).collect::<Vec<_>>()).collect();
            let one = |is: &dyn Fn(&(u64, String, String)) -> bool| { let mut hits = all.iter().filter(|a| is(a)); hits.next().filter(|_| hits.next().is_none()).map(|a| a.0) };
            one(&|a| a.2 == want).or_else(|| one(&|a| a.1 == want)).or_else(|| one(&|a| format!("{} {}", a.1, a.2) == want || format!("{} {}", a.2, a.1) == want)).or_else(|| if want.len() > 2 { one(&|a| a.2.starts_with(want)) } else { None })
        })
    }
    /// The same, also for words that stand on something without a number. An error says where they are when that is not clear.
    fn on(&self, t: &Tab, v: &Value) -> Result<Option<u64>> {
        if let Some(n) = Self::which(t, v) { return Ok(Some(n)) }
        let Some(words) = v.as_str() else { return Ok(None) };
        let words = words.replace(['"', '“', '”'], "");
        let got = self.run(t, &Self::main(t), &format!("dive.said({})", js(&words))).unwrap_or_default();
        let all: Vec<(u64, String)> = got.as_array().into_iter().flatten().filter_map(|h| Some((h[0].as_u64()?, text(&h[1])))).collect();
        match &all[..] {
            [] => Ok(None),
            [one] => Ok(Some(one.0)),
            _ => failed(format!("“{words}” is there {} times. Say which one by its number: {}", all.len(), all.iter().map(|(n, at)| format!("{n} in “{at}”")).collect::<Vec<_>>().join("; "))),
        }
    }
    /// A place in the last picture, in the picture of the whole page.
    fn point(&self, t: &Tab, on: Option<u64>, x: f64, y: f64) -> Result<(f64, f64)> {
        let (left, top, zoom) = self.frame(t, on, &[(x, y)])?;
        Ok((left + x / zoom, top + y / zoom))
    }
    /// Where places are counted from: the corner on the page, and how much larger the picture is. With a thing named beside them they may be meant
    /// in the last picture or from the corner of that thing. What lies in the thing is what is meant.
    fn frame(&self, t: &Tab, on: Option<u64>, all: &[(f64, f64)]) -> Result<(f64, f64, f64)> {
        let of = |n: u64, zoom: f64| -> Result<((f64, f64, f64), (f64, f64))> {
            let s = self.spot(t, n, false)?;
            let k = |k: &str| s[k].as_f64().unwrap_or(0.0);
            Ok(((k("left"), k("top"), zoom), (k("width"), k("height"))))
        };
        let last = || t.looked.map_or(Ok((0.0, 0.0, 1.0)), |(n, zoom)| of(n, zoom).map(|f| f.0));
        let Some(n) = on else { return last() };
        if let Some((l, zoom)) = t.looked && l == n { return Ok(of(n, zoom)?.0) }
        let (own, size) = of(n, 1.0)?;
        let inside = |f: &(f64, f64, f64)| all.iter().filter(|p| { let (x, y) = (f.0 + p.0 / f.2 - own.0, f.1 + p.1 / f.2 - own.1); x >= -3.0 && y >= -3.0 && x <= size.0 + 3.0 && y <= size.1 + 3.0 }).count();
        let ways = if t.pictured { [last()?, own] } else { [own, last()?] };
        let best = if inside(&ways[1]) > inside(&ways[0]) { ways[1] } else { ways[0] };
        if inside(&best) == 0 { return failed(format!("That place is not in {n}, which is {:.0} by {:.0}. Look at it on its own and count from the corner of that picture", size.0, size.1)) }
        Ok(best)
    }

    // --- reading -----------------------------------------------------------------------
    fn lines(&self, t: &mut Tab, part: Part, base: u64, depth: usize) -> Result<(Value, Vec<(String, bool)>)> {
        let mut got = self.run(t, &part, &format!("dive.read({base})"))?;
        let mut out = vec![];
        for l in got["lines"].take().as_array().into_iter().flatten() {
            let line = text(&l["t"]);
            let holder = dive_types::re!(r": frame (\d+)\)$").captures(line.as_str()).ok().flatten().and_then(|c| c[1].parse::<u64>().ok());
            out.push((holder.map_or(line.clone(), |n| line.replace(&format!(": frame {n})"), ")")), l["seen"] == true));
            if let Some(holder) = holder.filter(|_| depth < 3)
                && let Some(inner) = self.within(t, &part, holder, base) {
                let k = t.parts.iter().position(|p| p.id == inner.id).unwrap_or_else(|| { t.parts.push(inner.clone()); t.parts.len() - 1 });
                if let Ok((_, more)) = self.lines(t, inner, (k as u64 + 1) * FRAME, depth + 1) { out.extend(more) }
            }
        }
        Ok((got, out))
    }
    /// The frame that an element holds.
    fn within(&self, t: &Tab, part: &Part, holder: u64, base: u64) -> Option<Part> {
        let world = self.browser.ask(&part.session, "Page.createIsolatedWorld", json!({"frameId": part.id, "worldName": "dive"})).ok()?;
        let node = self.browser.ask(&part.session, "Runtime.evaluate", json!({"expression": format!("dive.node({holder})"), "contextId": world["executionContextId"]})).ok()?;
        let about = self.browser.ask(&part.session, "DOM.describeNode", json!({"objectId": node["result"]["objectId"]})).ok()?;
        let id = text(&about["node"]["frameId"]);
        let session = t.apart.iter().find(|a| a.0 == id).map_or(part.session.clone(), |a| a.1.clone());
        (!id.is_empty()).then_some(Part { id, session, within: (base / FRAME) as usize, holder })
    }
    /// The page in words. from: the line to begin with. find: only lines with one of these words, and what stands around them.
    pub fn page(&self, from: Option<usize>, find: &str) -> Result<String> {
        self.with(|me, t| {
            me.catch_up(t);
            me.told(t, from, find, false)
        })
    }
    /// What a model overlooks in the picture of a page it made itself.
    fn flaws(&self, t: &Tab) -> Option<String> {
        let all = self.run(t, &Self::main(t), "dive.flaws()").ok()?;
        let all: Vec<String> = all.as_array()?.iter().map(text).collect();
        (!all.is_empty()).then(|| format!("Wrong in how it looks, measured on the page. Correct it before you go on: {}.", all.join("; ")))
    }
    fn told(&self, t: &mut Tab, from: Option<usize>, find: &str, only_new: bool) -> Result<String> {
        let mut notes: Vec<String> = std::mem::take(&mut t.notes);
        notes.extend(t.fetches.values().map(|f| format!("{f} is being downloaded")));
        if let Some(q) = &t.question {
            notes.push(format!("The page asks: “{}”. Nothing else works until it is answered, with {{\"do\":\"answer\",\"yes\":true}}{}", q.text, if q.kind == "prompt" { " and \"text\"" } else { "" }));
            return Ok(notes.join("\n"));
        }
        t.parts.retain(|p| p.id != t.target);
        let main = Self::main(t);
        let (about, lines) = self.lines(t, main, 0, 0)?;
        let (url, title) = (text(&about["url"]), py::head(&text(&about["title"]), 120).to_string());
        let place = |u: &str| u.split('#').next().unwrap_or("").to_string();
        let new = place(&t.told.0) != place(&url) || t.told.1 != title && t.told.2.is_empty();
        let before = std::mem::replace(&mut t.told, (url.clone(), title.clone(), lines.iter().map(|l| l.0.clone()).collect())).2;
        t.since.clear();
        (t.title, t.url, t.new, t.signed) = (title.clone(), url.clone(), false, about["signed"] == true);
        let mut out = notes;
        out.push(format!("Page: {title}  {}", py::head(&url, 200)));
        if about["modal"] == true { out.push("A dialog is open. Only what is in it can be used now:".into()) }
        if about["ready"] != "complete" && lines.len() < 3 { out.push("(still loading)".into()) }
        if url.starts_with("file:") && (new || !only_new) { out.extend(self.flaws(t)) }
        let words: Vec<String> = find.to_lowercase().split_whitespace().map(Into::into).collect();
        if !words.is_empty() {
            // only a part of it is told now, so what is new elsewhere still has to be
            if !new { t.since = std::mem::replace(&mut t.told.2, before) }
            let hit = |l: &str| { let l = l.to_lowercase(); words.iter().all(|w| l.contains(w)) };
            let some = |l: &str| { let l = l.to_lowercase(); words.iter().any(|w| l.contains(w)) };
            let whole = lines.iter().any(|l| hit(&l.0));
            let at: Vec<usize> = (0..lines.len()).filter(|i| if whole { hit(&lines[*i].0) } else { some(&lines[*i].0) }).collect();
            if at.is_empty() { out.push(format!("Nothing on this page has “{find}”. It has {} lines", lines.len())); return Ok(out.join("\n")) }
            let mut last = 0;
            for i in (0..lines.len()).filter(|i| at.iter().any(|a| a.abs_diff(*i) <= 2)).take(120) {
                if i > last + 1 { out.push("…".into()) }
                out.push(lines[i].0.clone());
                last = i;
            }
            return Ok(out.join("\n"));
        }
        if only_new && !new {
            if let Some(d) = crate::mcp::difference(&before, &t.told.2, MOST) { out.push(d); return Ok(out.join("\n")) }
        }
        let total: usize = lines.iter().map(|l| l.0.len() + 1).sum();
        let first = lines.iter().position(|l| l.1).unwrap_or(0);
        let from = from.map_or(if total <= MOST { 0 } else { first.saturating_sub(3) }, |f| f.saturating_sub(1).min(lines.len()));
        let (mut size, mut to) = (0, from);
        while to < lines.len() && (size + lines[to].0.len() < MOST || to == from) { size += lines[to].0.len() + 1; to += 1 }
        if from > 0 { out.push(format!("(lines 1 to {from} come before this. Ask for them with from)")) }
        out.extend(lines[from..to].iter().map(|l| py::head(&l.0, 1500).to_string()));
        if to < lines.len() { out.push(format!("(line {} of {}. Ask for the rest with from: {})", to, lines.len(), to + 1)) }
        Ok(out.join("\n"))
    }
    /// A picture of what is in view, or of one thing. One pixel in it is one pixel of the page, so places in it can be used as they are.
    pub fn look(&self, on: Option<&Value>) -> Result<Shot> {
        self.with(|me, t| {
            let on = match on { Some(v) => Some(me.on(t, v)?.ok_or_else(|| Fault::Failed(format!("There is no single “{}” on the page. Use its number", text(v))))?), None => None };
            me.catch_up(t);
            if t.question.is_some() { return failed("The page shows a question first. Read the page") }
            let mut ask = json!({"format": "jpeg", "quality": 72});
            let size = me.run(t, &Self::main(t), "dive.size()")?;
            let mut about = format!("The part of the page in view, {} by {}. Places are counted from its top left corner", size[0], size[1]);
            (t.looked, t.pictured) = (None, true);
            if let Some(n) = on {
                let s = me.spot(t, n, false)?;
                let k = |k: &str| s[k].as_f64().unwrap_or(0.0);
                let (w, h) = (k("width").clamp(8.0, 1300.0), k("height").clamp(8.0, 950.0));
                let zoom = (1000.0 / w).min(800.0 / h).clamp(1.0, 3.0);
                ask["clip"] = json!({"x": k("left"), "y": k("top"), "width": w, "height": h, "scale": zoom});
                about = format!("Only {n}, {} “{}”, {:.0} by {:.0} in this picture. Places are counted from its top left corner until the next picture", text(&s["role"]), text(&s["name"]), w * zoom, h * zoom);
                t.looked = Some((n, zoom));
            }
            let got = me.browser.ask_for(&t.session, "Page.captureScreenshot", ask, 12.0)?;
            Ok(Shot { jpeg: text(&got["data"]), text: format!("Page: {}. {about}", t.title) })
        })
    }

    // --- doing --------------------------------------------------------------------------
    /// Waits until a page has taken in what was done: nothing loads and nothing changes any more.
    fn settle(&self, t: &mut Tab, least: f64) {
        let begun = Instant::now();
        std::thread::sleep(Duration::from_secs_f64(least));
        loop {
            self.catch_up(t);
            let passed = begun.elapsed().as_secs_f64();
            if t.question.is_some() || passed > LOADS { break }
            let quiet = self.run(t, &Self::main(t), "dive.quiet()").unwrap_or_default();
            let (still, ready) = (quiet[0].as_f64().unwrap_or(0.0), quiet[1] == "complete");
            let calm = still > 140.0 && t.asked.is_empty();
            if ready && !t.loading && (calm || passed > RESTLESS && still > 60.0 && t.asked.len() < 3 || passed > RESTLESS * 2.0) { break }
            std::thread::sleep(Duration::from_millis(40));
        }
        t.asked.clear();
    }
    pub fn go(&self, url: &str, new: bool) -> Result<String> {
        let mut tabs = self.tabs.lock();
        if tabs.is_empty() || new { let t = self.open()?; tabs.push(t) }
        let Some(t) = tabs.last_mut() else { return failed("No page") };
        self.catch_up(t);
        // opened a second time, a page would lose what was done on it and not saved
        let same = |a: &str, b: &str| a.trim_end_matches('/') == b.trim_end_matches('/');
        if same(&t.url, url) && t.question.is_none() {
            return Ok(format!("This page is open already and stays as it is, with all that was done on it. To load it anew, use act with reload.\n{}", self.told(t, None, "", false)?));
        }
        let got = self.browser.ask_until(&t.session, "Page.navigate", json!({"url": url}), 25.0, &|| self.stuck(t)).unwrap_or(Ok(json!({})))?;
        if let Some(e) = got["errorText"].as_str().filter(|e| !e.is_empty() && *e != "net::ERR_ABORTED") { return failed(format!("{url} did not open: {}", e.trim_start_matches("net::ERR_").replace('_', " ").to_lowercase())) }
        t.told = Default::default();
        self.settle(t, 0.1);
        self.told(t, None, "", false)
    }
    /// The pages this job has open.
    pub fn tabs(&self) -> Vec<String> {
        self.tabs.lock().iter().map(|t| format!("{}  {}", t.title, py::head(&t.url, 120))).collect()
    }
    /// Brings one of them to the front, or closes it. Counted from 1.
    pub fn tab(&self, n: usize, close: bool) -> Result<String> {
        let mut tabs = self.tabs.lock();
        if n < 1 || n > tabs.len() { return failed(format!("There are {} tabs", tabs.len())) }
        let t = tabs.remove(n - 1);
        if close { let _ = self.browser.ask("", "Target.closeTarget", json!({"targetId": t.target})); } else { tabs.push(t) }
        let Some(t) = tabs.last_mut() else { return Ok("Closed. No page is open now".into()) };
        self.catch_up(t);
        self.told(t, None, "", false)
    }
    /// What there is to draw with on the page: its controls in view, and the area of its canvas.
    pub fn tools(&self) -> Result<(Vec<Element>, Option<Area>)> {
        self.with(|me, t| {
            let got = me.run(t, &Self::main(t), "dive.tools()")?;
            let n = |v: &Value, i: usize| v[i].as_f64().unwrap_or(0.0) as i32;
            let all = got["all"].as_array().into_iter().flatten().map(|e| Element::new(&text(&e[0]), &text(&e[1]), (n(e, 3), n(e, 4), n(e, 5), n(e, 6)), &text(&e[2]))).collect();
            Ok((all, got["page"].is_array().then(|| (n(&got["page"], 0), n(&got["page"], 1), n(&got["page"], 2), n(&got["page"], 3)))))
        })
    }
    /// Many small steps that were decided together, such as a drawing, without waiting for the page after each.
    pub fn swift(&self, steps: &[Value]) -> Result {
        self.with(|me, t| {
            for s in steps {
                me.catch_up(t);
                if t.question.is_some() { return failed("the page asks something first") }
                me.step(t, s)?;
                std::thread::sleep(Duration::from_millis(15));
            }
            me.settle(t, 0.06);
            Ok(())
        })
    }
    pub fn at(&self) -> At {
        self.tabs.lock().last().map_or(Default::default(), |t| At { title: t.title.clone(), url: t.url.clone(), signed: t.signed })
    }
    /// What each step would do, before any of them happens.
    pub fn mean(&self, steps: &[Value]) -> Result<Vec<Vec<Meaning>>> {
        let steps = &plain(steps);
        self.with(|me, t| {
            me.catch_up(t);
            me.means(t, steps)
        })
    }
    fn means(&self, t: &Tab, steps: &[Value]) -> Result<Vec<Vec<Meaning>>> {
        let me = self;
            let mut out: Vec<Vec<Meaning>> = vec![];
            let mut field = None; // where the cursor will be
            for s in steps {
                let on = if matches!(s["do"].as_str(), Some("click" | "double" | "right")) { me.on(t, &s["on"]).unwrap_or(None) } else { Self::which(t, &s["on"]) };
                let thing = |n: u64| me.spot(t, n, true).unwrap_or_default();
                let as_is = |what, v: &Value, value: String| Meaning { what, role: text(&v["role"]), name: text(&v["name"]), value, with: if what == "press" { text(&v["with"]) } else { String::new() } };
                let enter = |v: &Value| if v.is_null() || text(&v["form"]).is_empty() { Meaning::default() } else { Meaning { what: "press", role: "button".into(), name: text(&v["form"]), value: "enter".into(), with: text(&v["with"]) } };
                let kind = s["do"].as_str().unwrap_or("");
                let mut typed = None;
                let last = match kind {
                    "click" | "double" | "right" => {
                        let v = match (on, s["x"].as_f64(), s["y"].as_f64()) {
                            (Some(n), None, _) | (Some(n), _, None) => thing(n),
                            (_, x, y) => { let (x, y) = me.point(t, on, x.unwrap_or(-1.0), y.unwrap_or(-1.0))?; me.run(t, &Self::main(t), &format!("dive.hit({x}, {y})")).unwrap_or_default() }
                        };
                        field = Some(v.clone());
                        let role = text(&v["role"]);
                        // named before it is there, after a wait for it
                        if let Some(name) = s["on"].as_str().filter(|_| on.is_none() && s["x"].is_null()) {
                            let name = dive_types::re!(r"(?i)^(?:button|link|tab|menu item|item|option) ").replace(name.trim(), "").replace(['"', '“', '”'], "");
                            Meaning { what: "press", role: "button".into(), name, ..Meaning::default() }
                        } else if kind == "right" || matches!(role.as_str(), "field" | "choice" | "list" | "canvas" | "place" | "") { Meaning::default() } else { as_is(if matches!(role.as_str(), "checkbox" | "radio" | "switch") { "switch" } else { "press" }, &v, text(&v["href"])) }
                    }
                    "type" => {
                        let v = on.map(thing).or(field.clone()).unwrap_or_else(|| me.run(t, &Self::main(t), "dive.cursor()").unwrap_or_default());
                        field = Some(v.clone());
                        if v["password"] == true { return failed("Passwords are never typed. The user has to sign in there once, in Dive's browser: Settings, Background, Sign in") }
                        if s["enter"] == true { typed = Some(as_is("fill", &v, text(&s["text"]))); enter(&v) } else { as_is("fill", &v, text(&s["text"])) }
                    }
                    "keys" if text(&s["keys"]).to_lowercase().split(['+', ' ']).any(|k| k == "enter" || k == "return") => {
                        let v = field.clone().unwrap_or_else(|| me.run(t, &Self::main(t), "dive.cursor()").unwrap_or_default());
                        if matches!(v["role"].as_str(), Some("button" | "link" | "menu item")) { as_is("press", &v, "enter".into()) } else { enter(&v) }
                    }
                    "paste" => {
                        let v = on.map(thing).or(field.clone()).unwrap_or_else(|| me.run(t, &Self::main(t), "dive.cursor()").unwrap_or_default());
                        if v["password"] == true { return failed("Passwords are never pasted. The user has to sign in there once, in Dive's browser: Settings, Background, Sign in") }
                        as_is("fill", &v, text(&s["text"]))
                    }
                    "choose" => as_is("choose", &on.map(thing).unwrap_or_default(), option(s)),
                    "upload" => as_is("upload", &on.map(thing).unwrap_or_default(), text(&s["file"])),
                    "answer" if yes(s) != Some(false) => Meaning { what: "answer", role: "button".into(), name: t.pressed.clone(), value: t.question.as_ref().map_or(String::new(), |q| q.text.clone()), with: String::new() },
                    _ => Meaning::default(),
                };
                out.push(typed.into_iter().chain([last]).collect());
            }
            Ok(out)
    }
    fn mouse(&self, t: &Tab, kind: &str, (x, y): (f64, f64), more: Value) -> Result {
        let mut p = json!({"type": kind, "x": x, "y": y});
        if let (Some(p), Some(m)) = (p.as_object_mut(), more.as_object()) { p.extend(m.clone()) }
        self.browser.ask_until(&t.session, "Input.dispatchMouseEvent", p, 5.0, &|| self.stuck(t)).unwrap_or(Ok(Value::Null)).map(drop)
    }
    fn click(&self, t: &Tab, at: (f64, f64), button: &str, count: u32, held: u32) -> Result {
        self.mouse(t, "mouseMoved", at, json!({"modifiers": held}))?;
        for n in 1..=count {
            let how = json!({"button": button, "clickCount": n, "buttons": if button == "right" { 2 } else { 1 }, "modifiers": held});
            self.mouse(t, "mousePressed", at, how.clone())?;
            self.mouse(t, "mouseReleased", at, how)?;
        }
        Ok(())
    }
    /// The place a step means: a number, or a place in the picture.
    fn place(&self, t: &Tab, n: &Value, x: &Value, y: &Value) -> Result<((f64, f64), String)> {
        let on = self.on(t, n)?;
        if on.is_none() && !n.is_null() { return failed(format!("There is no “{}” on the page now. Read the page and use a number from it", text(n))) }
        if let Some(n) = on.filter(|_| !x.is_number() || !y.is_number()) {
            let s = self.spot(t, n, false)?;
            let label = format!("{} “{}”", text(&s["role"]), text(&s["name"]));
            if s["disabled"] == true { return failed(format!("{label} is disabled")) }
            if let Some(over) = s["over"].as_str().filter(|o| !o.is_empty()) { return failed(format!("{label} is covered by “{over}”. Close or answer that first")) }
            return Ok(((s["x"].as_f64().unwrap_or(0.0), s["y"].as_f64().unwrap_or(0.0)), label));
        }
        match (x.as_f64(), y.as_f64()) { (Some(x), Some(y)) => Ok((self.point(t, on, x, y)?, format!("the place {x:.0},{y:.0}"))), _ => failed("Say which one: \"on\" with a number from the page, or \"x\" and \"y\" in the picture") }
    }
    fn press(&self, t: &Tab, combo: &str, times: u64) -> Result {
        let (mut held, mut main) = (0, None);
        for k in combo.split('+').map(str::trim).filter(|k| !k.is_empty()) {
            match k.to_lowercase().as_str() { "alt" => held |= 1, "ctrl" | "control" => held |= 2, "win" | "meta" | "cmd" => held |= 4, "shift" => held |= 8, _ => main = Some(k.to_string()) }
        }
        let main = main.unwrap_or_else(|| "+".into());
        let codes = crate::hands::parse_keys(&main)?;
        let vk = codes.last().copied().unwrap_or(0);
        let low = main.to_lowercase();
        let named = [("enter", "Enter"), ("return", "Enter"), ("tab", "Tab"), ("esc", "Escape"), ("escape", "Escape"), ("backspace", "Backspace"), ("delete", "Delete"), ("del", "Delete"), ("up", "ArrowUp"), ("down", "ArrowDown"), ("left", "ArrowLeft"), ("right", "ArrowRight"),
            ("home", "Home"), ("end", "End"), ("pageup", "PageUp"), ("pagedown", "PageDown"), ("insert", "Insert")].iter().find(|n| n.0 == low).map(|n| n.1.to_string());
        let letter = main.chars().count() == 1 || low == "space";
        let sign = if low == "space" { " ".to_string() } else if held & 8 != 0 { main.to_uppercase() } else { main.clone() };
        let key = named.clone().unwrap_or_else(|| if letter { sign.clone() } else { main.to_uppercase() });
        let code = if letter && main.chars().all(|c| c.is_ascii_alphabetic()) { format!("Key{}", main.to_uppercase()) } else if letter && main.chars().all(|c| c.is_ascii_digit()) { format!("Digit{main}") } else if low == "space" { "Space".into() } else { key.clone() };
        let writes = if held & 7 != 0 { "" } else if key == "Enter" { "\r" } else if letter { &sign } else { "" };
        let clip = match (held & 6 != 0, low.as_str()) { (true, "c") => "copy", (true, "x") => "cut", (true, "v") => "paste", _ => "" };
        let places: Vec<&str> = std::iter::once(t.session.as_str()).chain(t.apart.iter().map(|a| a.1.as_str())).collect();
        if !clip.is_empty() { hush(&self.browser, &places)? }
        // what the browser itself does on such keys has to be named, because no real key was pressed
        let does = match (held & 2 != 0, low.as_str()) { (true, "a") => vec!["selectAll"], (true, "z") if held & 8 == 0 => vec!["undo"], (true, "y" | "z") => vec!["redo"], (true, "b") => vec!["bold"], (true, "i") => vec!["italic"], (true, "u") => vec!["underline"], _ => vec![] };
        for _ in 0..times.clamp(1, 200) {
            let mut p = json!({"type": if writes.is_empty() { "rawKeyDown" } else { "keyDown" }, "key": key, "code": code, "windowsVirtualKeyCode": vk, "modifiers": held, "text": writes, "commands": does});
            self.browser.ask_until(&t.session, "Input.dispatchKeyEvent", p.clone(), 5.0, &|| self.stuck(t)).unwrap_or(Ok(Value::Null))?;
            (p["type"], p["text"]) = (json!("keyUp"), json!(""));
            self.browser.ask_until(&t.session, "Input.dispatchKeyEvent", p, 5.0, &|| self.stuck(t)).unwrap_or(Ok(Value::Null))?;
            if !clip.is_empty() { clipboard(&self.browser, &places, clip, &mut self.copied.lock())? }
        }
        Ok(())
    }
    fn write(&self, t: &Tab, what: &str) -> Result {
        self.browser.ask_until(&t.session, "Input.insertText", json!({"text": what}), 8.0, &|| self.stuck(t)).unwrap_or(Ok(Value::Null)).map(drop)
    }
    /// One step. Returns what it did, in a few words.
    fn step(&self, t: &mut Tab, s: &Value) -> Result<String> {
        let held = s["hold"].as_str().unwrap_or("").to_lowercase().split('+').map(|k| match k.trim() { "alt" => 1, "ctrl" | "control" => 2, "shift" => 8, _ => 0 }).sum::<u32>();
        let times = s["times"].as_u64().unwrap_or(1);
        match s["do"].as_str().unwrap_or("") {
            kind @ ("click" | "double" | "right") => {
                let (at, label) = self.place(t, &s["on"], &s["x"], &s["y"])?;
                t.pressed = label.split('“').nth(1).map_or(String::new(), |l| l.trim_end_matches('”').into());
                self.click(t, at, if kind == "right" { "right" } else { "left" }, if kind == "double" { 2 } else { times.clamp(1, 3) as u32 }, held)?;
                Ok(format!("{} {label}", match kind { "double" => "double clicked", "right" => "right clicked", _ => "clicked" }))
            }
            "hover" => {
                let (at, label) = self.place(t, &s["on"], &s["x"], &s["y"])?;
                self.mouse(t, "mouseMoved", at, json!({}))?;
                Ok(format!("over {label}"))
            }
            "type" => {
                let what = text(&s["text"]);
                let on = Self::which(t, &s["on"]);
                if on.is_none() && !s["on"].is_null() { return failed(format!("There is no single “{}” on the page. Use its number", text(&s["on"]))) }
                let mut label = "the field with the cursor".to_string();
                if on.is_none() && s["x"].is_number() { let (at, _) = self.place(t, &Value::Null, &s["x"], &s["y"])?; self.click(t, at, "left", 1, 0)?; }
                let part = on.map_or(Ok(Self::main(t)), |n| self.part(t, n))?;
                if let Some(n) = on {
                    let about = self.spot(t, n, false)?;
                    label = format!("“{}”", text(&about["name"]));
                    if about["disabled"] == true { return failed(format!("{label} is disabled")) }
                    if matches!(about["type"].as_str(), Some("date" | "time" | "datetime-local" | "month" | "week" | "color" | "range")) {
                        let now = self.run(t, &part, &format!("dive.put({n}, {})", js(&what)))?;
                        let now = text(&now["value"]);
                        if now.is_empty() { return failed(format!("{label} did not take “{what}”. A date goes in as 2026-12-31, a time as 14:30, a color as #ff8800")) }
                        return Ok(format!("{label} is now {now}"));
                    }
                    if about["edit"] != true { return failed(format!("{label} is no field to type in")) }
                    let has = text(&about["value"]);
                    if about["many"] == true && !has.is_empty() && s["replace"] != true && s["add"] != true {
                        return failed(format!("{label} has text already: “{}”. Say \"replace\":true to write over it, or \"add\":true to go on after it", py::head(&has, 200)));
                    }
                    let (x, y) = (about["x"].as_f64().unwrap_or(0.0), about["y"].as_f64().unwrap_or(0.0));
                    if about["over"].as_str().unwrap_or("").is_empty() { self.click(t, (x, y), "left", 1, 0)?; }
                    self.run(t, &part, &format!("dive.enter({n}, {})", s["add"] != true))?;
                    if s["add"] != true && !has.is_empty() && what.is_empty() { self.press(t, "delete", 1)?; }
                }
                if !what.is_empty() { self.write(t, &what)?; }
                if s["enter"] == true { std::thread::sleep(Duration::from_millis(60)); self.press(t, "enter", 1)?; }
                Ok(format!("typed in {label}{}", if s["enter"] == true { " and pressed Enter" } else { "" }))
            }
            "keys" => {
                let all = text(&s["keys"]);
                for combo in all.split_whitespace() { self.press(t, combo, times)?; }
                Ok(format!("pressed {all}"))
            }
            "paste" => {
                if !s["on"].is_null() || s["x"].is_number() { let (at, _) = self.place(t, &s["on"], &s["x"], &s["y"])?; self.click(t, at, "left", 1, 0)?; }
                let what = text(&s["text"]);
                if !what.is_empty() {
                    let mine = Copied { text: what, html: String::new(), at: dive_types::now() * 1000.0 };
                    // a page that reads the clipboard itself finds it there as well
                    let _ = evaluate(&self.browser, &t.session, &format!("{CLIP}; Object.assign(__clip, {{text: {}, html: '', at: {}}}); 1", js(&mine.text), mine.at));
                    *self.copied.lock() = mine;
                }
                self.press(t, "ctrl+v", 1)?;
                Ok("pasted".into())
            }
            "choose" => {
                let Some(n) = Self::which(t, &s["on"]) else { return failed("Say which one with \"on\"") };
                let part = self.part(t, n)?;
                let want = option(s);
                let got = self.run(t, &part, &format!("dive.choose({n}, {})", js(&want)))?;
                if let Some(all) = got["options"].as_array() { return failed(format!("There is no “{want}” in it. It has: {}", all.iter().map(text).collect::<Vec<_>>().join(", "))) }
                if got["gone"] == true { return failed(format!("There is no {n} on this page any more")) }
                if got["no"] == true { // made by the page itself: open it, then press the entry
                    let (at, _) = self.place(t, &s["on"], &Value::Null, &Value::Null)?;
                    self.click(t, at, "left", 1, 0)?;
                    self.settle(t, 0.15);
                    let main = Self::main(t);
                    let (_, lines) = self.lines(t, main, 0, 0)?;
                    let low = want.to_lowercase();
                    let is = |exact: bool| lines.iter().filter_map(|l| {
                        let c = dive_types::re!(r#"\[(\d+) (option|menu item|item|button|checkbox|radio|link|tree item) "([^"]*)""#);
                        c.captures_iter(l.0.as_str()).flatten().find(|c| { let have = c[3].to_lowercase(); if exact { have == low } else { have.starts_with(&low) } }).and_then(|c| c[1].parse::<u64>().ok())
                    }).find(|x| *x != n);
                    let Some(hit) = is(true).or_else(|| is(false)) else { return failed(format!("It is open now, but there is no “{want}” to see in it. Read the page")) };
                    let (at, _) = self.place(t, &json!(hit), &Value::Null, &Value::Null)?;
                    self.click(t, at, "left", 1, 0)?;
                    return Ok(format!("chose “{want}”"));
                }
                Ok(format!("chose “{}”", text(&got["value"])))
            }
            "scroll" => {
                let (at, label) = if s["on"].is_null() && s["x"].is_null() { ((650.0, 450.0), "the page".into()) } else { self.place(t, &s["on"], &s["x"], &s["y"])? };
                let (dx, dy) = (s["dx"].as_f64().unwrap_or(0.0), s["dy"].as_f64().unwrap_or(if s["dx"].is_null() { 600.0 } else { 0.0 }));
                self.mouse(t, "mouseWheel", at, json!({"deltaX": dx, "deltaY": dy}))?;
                std::thread::sleep(Duration::from_millis(120));
                Ok(format!("scrolled {label}"))
            }
            "drag" => {
                // a filter and a field to drag may have the same name
                let mut s = std::borrow::Cow::Borrowed(s);
                if let Some(name) = s["on"].as_str().filter(|n| n.parse::<u64>().is_err()) && let Ok(Value::Array(all)) = self.run(t, &Self::main(t), &format!("dive.grab({})", js(&name.replace(['"', '“', '”'], "")))) && all.len() == 1 { s.to_mut()["on"] = all[0].clone() }
                let mut what = String::new();
                let points: Vec<(f64, f64)> = match s["path"].as_array() {
                    Some(p) => {
                        let on = Self::which(t, &s["on"]);
                        let all: Vec<(f64, f64)> = p.iter().filter_map(|p| Some((p[0].as_f64()?, p[1].as_f64()?))).collect();
                        let (left, top, zoom) = self.frame(t, on, &all)?;
                        all.iter().map(|p| (left + p.0 / zoom, top + p.1 / zoom)).collect()
                    }
                    None => {
                        let to = if s["to"].is_array() { (&Value::Null, &s["to"][0], &s["to"][1]) } else { (&s["to"], &s["x2"], &s["y2"]) };
                        let end = if to.0.is_null() && !s["on"].is_null() && s["x"].is_number() { self.place(t, &s["on"], to.1, to.2)? } else { self.place(t, to.0, to.1, to.2)? };
                        let from = self.place(t, &s["on"], &s["x"], &s["y"])?;
                        what = format!(" {} to {}", from.1, end.1);
                        vec![from.0, end.0]
                    }
                };
                if points.len() < 2 { return failed("A drag needs a start and an end") }
                self.drag(t, &points, held)?;
                Ok(format!("dragged{what}"))
            }
            "wait" => {
                let (want, begun) = (wanted(s), Instant::now());
                let most = s["seconds"].as_f64().unwrap_or(if want.is_empty() { 2.0 } else { 30.0 }).clamp(0.1, 900.0);
                let (n, words) = (Self::which(t, &s["on"]), text(if s["for"].is_null() { &s["on"] } else { &s["for"] }));
                let part = n.map_or(Ok(Self::main(t)), |n| self.part(t, n))?;
                let ask = match n { Some(n) => format!("dive.seen({n}, null)"), None => format!("dive.seen(0, {})", js(&words)) };
                let mut last = Value::Null;
                let from = self.run(t, &Self::main(t), "dive.clock()").ok().and_then(|v| v.as_f64()).unwrap_or(f64::MAX) - 1500.0; // it may have come right after the step before
                // the words may be a guess. When something else has come instead and stays, that is what they waited for
                let (mut kept, mut still, mut next): (Option<Value>, Option<(Value, Instant)>, f64) = (None, None, 0.0);
                while begun.elapsed().as_secs_f64() < most {
                    self.catch_up(t);
                    if t.question.is_some() { return failed("the page asks something first") }
                    if !want.is_empty() && let Ok(now) = self.run(t, &part, &ask) {
                        let number = now["number"].as_f64();
                        let met = match (s["over"].as_f64(), s["under"].as_f64()) {
                            (None, None) => now["there"] == (s["gone"] != true),
                            (over, under) => number.is_some_and(|n| over.is_none_or(|o| n > o) && under.is_none_or(|u| n < u)),
                        };
                        if met {
                            // what has come can be named by the next step
                            let main = Self::main(t);
                            if let Ok((_, lines)) = self.lines(t, main, 0, 0) { t.since = lines.into_iter().map(|l| l.0).collect() }
                            return Ok(format!("{want}{} after {:.1} s", number.filter(|_| !(s["over"].is_null() && s["under"].is_null())).map_or(String::new(), |n| format!(", now {n},")), begun.elapsed().as_secs_f64()));
                        }
                        last = now;
                    }
                    if n.is_none() && !want.is_empty() && s["over"].is_null() && s["under"].is_null() && begun.elapsed().as_secs_f64() > next {
                        next += 1.0;
                        if s["gone"] != true && (0.5..12.0).contains(&begun.elapsed().as_secs_f64()) && let Ok(said) = self.run(t, &Self::main(t), &format!("dive.heard({from})")) && !text(&said).is_empty() {
                            let main = Self::main(t);
                            if let Ok((_, lines)) = self.lines(t, main, 0, 0) { t.since = lines.into_iter().map(|l| l.0).collect() }
                            return Ok(format!("{want} did not come, but the page said “{}”. When that means it is done, it is: do not look for it elsewhere and do not do it again", text(&said)));
                        }
                        let now = self.run(t, &Self::main(t), "dive.shape()").unwrap_or_default();
                        let first = kept.get_or_insert_with(|| now.clone());
                        if *first == now { still = None } else {
                            let since = still.take().filter(|s| s.0 == now).map_or_else(Instant::now, |s| s.1);
                            if since.elapsed().as_secs_f64() > 5.0 { return failed(format!("{want} did not come true, but something else has changed on the page and stays")) }
                            still = Some((now, since));
                        }
                    }
                    std::thread::sleep(Duration::from_millis(60));
                }
                if want.is_empty() { return Ok(format!("waited {most} s")) }
                failed(format!("after {most} s it was not so that {want}{}", if last["text"].is_string() { format!(". It says now: {}", py::head(&text(&last["text"]), 160)) } else { ". There is nothing of that name on the page now".into() }))
            }
            "back" | "forward" => {
                let all = self.browser.ask(&t.session, "Page.getNavigationHistory", json!({}))?;
                let at = all["currentIndex"].as_i64().unwrap_or(0) + if s["do"] == "back" { -1 } else { 1 };
                let Some(e) = usize::try_from(at).ok().and_then(|i| all["entries"].get(i)) else { return failed("There is no page to go to that way") };
                self.browser.ask(&t.session, "Page.navigateToHistoryEntry", json!({"entryId": e["id"]}))?;
                Ok("went there".into())
            }
            "reload" => self.browser.ask(&t.session, "Page.reload", json!({})).map(|_| "loaded it again".into()),
            "answer" => {
                let Some(q) = t.question.clone() else { return failed("The page asks nothing now") };
                let yes = match yes(s) { Some(y) => y, None if q.kind == "prompt" && s["text"].is_string() => true, _ => return failed("Say \"yes\": true or \"yes\": false") };
                t.question = None;
                self.browser.ask(&t.session, "Page.handleJavaScriptDialog", json!({"accept": yes, "promptText": text(&s["text"])}))?;
                Ok(if yes { "said yes" } else { "said no" }.into())
            }
            "upload" => {
                let files = json!([text(&s["file"])]);
                let on = self.on(t, &s["on"])?;
                if let Some(n) = on && self.spot(t, n, false)?["type"] == "file" {
                    let part = self.part(t, n)?;
                    let world = self.browser.ask(&part.session, "Page.createIsolatedWorld", json!({"frameId": part.id, "worldName": "dive"}))?;
                    let node = self.browser.ask(&part.session, "Runtime.evaluate", json!({"expression": format!("dive.node({n})"), "contextId": world["executionContextId"]}))?;
                    self.browser.ask(&part.session, "DOM.setFileInputFiles", json!({"files": files, "objectId": node["result"]["objectId"]}))?;
                    return Ok("gave it the file".into());
                }
                if on.is_some() || s["x"].is_number() { // a button that asks for one
                    t.chooser = None;
                    let (at, _) = self.place(t, &s["on"], &s["x"], &s["y"])?;
                    self.click(t, at, "left", 1, 0)?;
                    let begun = Instant::now();
                    while t.chooser.is_none() && begun.elapsed().as_secs_f64() < 3.0 { std::thread::sleep(Duration::from_millis(30)); self.catch_up(t) }
                }
                t.notes.retain(|n| !n.starts_with("The page asks for a file"));
                let Some((session, node)) = t.chooser.take() else { return failed("Nothing there asks for a file. Name the file field, or the button that asks for one") };
                self.browser.ask(&session, "DOM.setFileInputFiles", json!({"files": files, "backendNodeId": node}))?;
                Ok("gave it the file".into())
            }
            "pdf" => {
                // as it will be on paper, which is narrower than the window
                let own = t.url.starts_with("file:");
                let paper = |on: bool| {
                    let _ = self.browser.ask(&t.session, "Emulation.setEmulatedMedia", json!({"media": if on { "print" } else { "" }}));
                    let _ = if on { self.browser.ask(&t.session, "Emulation.setDeviceMetricsOverride", json!({"width": 794, "height": 1123, "deviceScaleFactor": 1, "mobile": false})) } else { self.browser.ask(&t.session, "Emulation.clearDeviceMetricsOverride", json!({})) };
                };
                let wrong = own.then(|| { paper(true); std::thread::sleep(Duration::from_millis(120)); let f = self.flaws(t); paper(false); f }).flatten();
                let got = self.browser.ask_for(&t.session, "Page.printToPDF", json!({"printBackground": true, "preferCSSPageSize": true}), 30.0)?;
                use base64::Engine;
                let bytes = base64::engine::general_purpose::STANDARD.decode(got["data"].as_str().unwrap_or("")).map_err(|e| Fault::Failed(e.to_string()))?;
                let pages = bytes.windows(11).filter(|w| w.starts_with(b"/Type /Page") ).count().saturating_sub(bytes.windows(12).filter(|w| *w == b"/Type /Pages").count());
                let _ = std::fs::create_dir_all(landing());
                let id = format!("page-{}", std::process::id());
                std::fs::write(landing().join(&id), &bytes).map_err(|e| Fault::Failed(e.to_string()))?;
                let name = Some(text(&s["file"])).filter(|f| !f.is_empty()).map_or(t.title.clone(), |f| f.rsplit(['/', '\\']).next().unwrap_or("").trim_end_matches(".pdf").to_string());
                let name = format!("{}.pdf", if name.trim().is_empty() { "page" } else { name.trim() });
                let _ = std::fs::remove_file(self.folder.join(&name)); // made once more, it takes the place of the first
                let size = dive_types::re!(r"/MediaBox \[0 0 ([\d.]+) ([\d.]+)\]").captures(String::from_utf8_lossy(&bytes[..bytes.len().min(400_000)]).as_ref()).ok().flatten().and_then(|m| Some((m[1].parse::<f64>().ok()?, m[2].parse::<f64>().ok()?)))
                    .map_or(String::new(), |(w, h)| format!(" of {:.0} x {:.0} mm", w * 25.4 / 72.0, h * 25.4 / 72.0));
                let pages = match pages { 0 => String::new(), 1 => format!(", 1 page{size}"), n => format!(", {n} pages{size}") };
                Ok(format!("{}{pages}{}", self.fetched(&id, &name).replace("Downloaded", "saved as PDF"), wrong.map_or(String::new(), |w| format!(". {w}"))))
            }
            other => failed(format!("There is no step called “{other}”. There are: click, double, right, hover, type, paste, keys, choose, scroll, drag, wait, back, forward, reload, answer, upload, pdf")),
        }
    }
    /// Carries something from one place to another, or draws through all points. Pages that take things over themselves need the drag of the browser, which Chromium tells us about.
    fn drag(&self, t: &mut Tab, points: &[(f64, f64)], held: u32) -> Result {
        let b = &self.browser;
        let _ = b.ask(&t.session, "Input.setInterceptDrags", json!({"enabled": true}));
        let done = (|| {
            let down = json!({"button": "left", "buttons": 1, "clickCount": 1, "modifiers": held});
            self.mouse(t, "mouseMoved", points[0], json!({"modifiers": held}))?;
            self.mouse(t, "mousePressed", points[0], down.clone())?;
            let mut carried = None;
            let carry = points.len() == 2;
            if carry { std::thread::sleep(Duration::from_millis(60)) }
            for w in points.windows(2) {
                for at in crate::hands::way(w[0], w[1], carry) {
                    match &carried {
                        None => {
                            self.mouse(t, "mouseMoved", at, json!({"button": "left", "buttons": 1, "modifiers": held}))?;
                            if let Some(e) = b.events(|e| e.session == t.session && e.method == "Input.dragIntercepted").pop() {
                                carried = Some(e.params["data"].clone());
                                b.ask(&t.session, "Input.dispatchDragEvent", json!({"type": "dragEnter", "x": at.0, "y": at.1, "data": e.params["data"]}))?;
                            }
                        }
                        Some(data) => { b.ask(&t.session, "Input.dispatchDragEvent", json!({"type": "dragOver", "x": at.0, "y": at.1, "data": data}))?; }
                    }
                }
            }
            let end = *points.last().unwrap_or(&points[0]);
            if let Some(data) = &carried {
                b.ask(&t.session, "Input.dispatchDragEvent", json!({"type": "dragOver", "x": end.0, "y": end.1, "data": data}))?;
                b.ask(&t.session, "Input.dispatchDragEvent", json!({"type": "drop", "x": end.0, "y": end.1, "data": data}))?;
            } else if carry { std::thread::sleep(Duration::from_millis(60)) }
            self.mouse(t, "mouseReleased", end, down)
        })();
        let _ = b.ask(&t.session, "Input.setInterceptDrags", json!({"enabled": false}));
        done
    }
    /// Steps one after the other, up to the first that does not work. Then what has changed. meant: what was decided about, so that nothing else happens in its place.
    pub fn act(&self, steps: &[Value], meant: &[Vec<Meaning>]) -> Result<String> {
        let steps = &plain(steps);
        let mut tabs = self.tabs.lock();
        let Some(t) = tabs.last_mut() else { return failed("No page is open yet. Open one with go") };
        let (mut done, mut trouble): (Vec<String>, Option<String>) = (vec![], None);
        for (i, s) in steps.iter().enumerate() {
            self.catch_up(t);
            let rest = |why: &str| Some(format!("Step {} and all after it did not happen: {why}", i + 1));
            if t.question.is_some() && s["do"] != "answer" { trouble = rest("the page asks something first"); break }
            if t.new && !matches!(s["do"].as_str(), Some("wait" | "scroll" | "reload" | "back" | "forward")) { trouble = rest("another page has come, with numbers of its own"); break }
            if let (Some(then), Ok(now)) = (meant.get(i), self.means(t, std::slice::from_ref(s))) {
                let other = now[0].iter().find(|n| !matches!(n.what, "" | "fill") && !then.iter().any(|m| m.what == n.what && m.name.eq_ignore_ascii_case(&n.name) && (n.what != "answer" || m.value == n.value)));
                if let Some(o) = other { trouble = rest(&format!("it would now {} “{}”", if o.what == "answer" { "answer" } else { "press" }, if o.what == "answer" { &o.value } else { &o.name })); break }
            }
            match self.step(t, s) {
                Ok(what) => done.push(what),
                Err(e) => { trouble = Some(format!("Step {} did not work: {e}. Nothing after it happened", i + 1)); break }
            }
            if i + 1 < steps.len() {
                // most steps change nothing the next one has to wait for
                let quick = matches!(s["do"].as_str(), Some("type" | "hover" | "drag" | "wait")) && s["enter"] != true;
                if quick { std::thread::sleep(Duration::from_millis(15)) } else { self.settle(t, 0.03) }
            }
        }
        self.settle(t, 0.06);
        let begun = Instant::now(); // small files are there a moment later
        while !t.fetches.is_empty() && begun.elapsed().as_secs_f64() < 2.0 { std::thread::sleep(Duration::from_millis(50)); self.catch_up(t) }
        if t.question.is_none() { // until that is answered the page says nothing, and each of these would wait to its limit. They are asked after the next step
            if let Ok(new) = evaluate(&self.browser, &t.session, COPIED) { newer(&new, &mut self.copied.lock()) } // a button of the page that copies
            if let Some(at) = evaluate(&self.browser, &t.session, "__clip.printed").ok().and_then(|v| v.as_f64()).filter(|at| *at > t.printed) {
                t.printed = at;
                t.notes.push("The page wants to print. The step {\"do\":\"pdf\"} saves it as a file".into());
            }
            if let Ok(Value::Array(said)) = self.run(t, &Self::main(t), "dive.passed()") {
                for (words, still) in said.iter().map(|s| (text(&s[0]), s[1] == true)) {
                    let done = dive_types::re!(r"(?i)\b(?:saved|sent|rendered|exported|created|added|updated|published|scheduled|booked|ordered|placed|submitted|uploaded|imported|posted|invited|done|completed?|finished|success\w*|confirmed)\b").is_match(words.as_str()).unwrap_or(false)
                        && !dive_types::re!(r"(?i)\b(?:not|errors?|fail\w*|could ?n.t|can.?t|cannot|invalid|undo ?ne)\b").is_match(words.as_str()).unwrap_or(true);
                    if still && !done { continue } // it stands in the page below
                    t.notes.push(format!("The page {}: “{words}”.{}", if still { "says" } else { "said for a moment" }, if done { " That is the proof, so do not look for it on the disk and do not do it again" } else { "" }));
                }
            }
        }
        self.opened(&mut tabs);
        let Some(t) = tabs.last_mut() else { return Ok("The page closed itself. No page is open now".into()) };
        if t.told.0.is_empty() { self.settle(t, 0.1) }
        let page = self.told(t, None, "", true)?;
        let done = if done.is_empty() { String::new() } else { format!("Done: {}.\n", done.join("; ")) };
        Ok(format!("{done}{}{page}", trouble.map_or(String::new(), |t| format!("{t}.\n"))))
    }
}
