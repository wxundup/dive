//! The tools of a job that live in Dive itself: the browser nobody sees, and a look at what the user has open. The programs on the desktop of the job are worked from there, see dive_desk::bench.
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering::SeqCst};
use std::time::Duration;

use dive_desk::browser::{Browser, profile};
use dive_desk::controls::{Controls, No};
use dive_desk::mcp::{self, Tool, picture, text};
use dive_desk::page::{Meaning, Pages};
use dive_types::{Map, Value, failed, json, now};
use parking_lot::Mutex;

/// How long the browser stays when no job uses it, in seconds.
const LINGERS: f64 = 60.0;

/// The one browser of all jobs. It starts with the first page and ends a minute after the last.
#[derive(Default)]
pub struct Web {
    open: Mutex<Option<Arc<Browser>>>,
    /// when a job used it last
    used: AtomicU64,
    /// where its sign-ins lie. None: the place for real ones
    profile: Option<PathBuf>,
    /// more switches for it, in tests
    more: Vec<String>,
    /// the browser in front of the user, while they sign in
    signing: Mutex<Option<std::process::Child>>,
}
impl Web {
    /// With its sign-ins somewhere else, and more switches: for tests.
    pub fn at(profile: PathBuf, more: Vec<String>) -> Self {
        Self { profile: Some(profile), more, ..Self::default() }
    }
    fn profile(&self) -> PathBuf {
        self.profile.clone().unwrap_or_else(profile)
    }
    fn touch(&self) {
        self.used.store(now().to_bits(), SeqCst);
    }
    pub fn browser(self: &Arc<Self>) -> dive_types::Result<Arc<Browser>> {
        self.touch();
        let mut open = self.open.lock();
        if let Some(b) = open.as_ref().filter(|b| b.alive()) {
            return Ok(b.clone());
        }
        if self.signing.lock().as_mut().is_some_and(|c| matches!(c.try_wait(), Ok(None))) {
            return failed("The user has Dive's browser open right now, to sign in. Do what works without it first and try again later");
        }
        let more: Vec<&str> = self.more.iter().map(String::as_str).collect();
        let b = Arc::new(Browser::start(&format!("{}-web-{}", dive_desk::apart::NAME, std::process::id()), &self.profile(), &more)?);
        *open = Some(b.clone());
        let me = Arc::downgrade(self);
        std::thread::spawn(move || {
            loop {
                std::thread::sleep(Duration::from_secs(5));
                let Some(me) = me.upgrade() else { break };
                let mut open = me.open.lock();
                let Some(b) = open.as_ref() else { break };
                // each job that has pages open holds it too
                if Arc::strong_count(b) == 1 && now() - f64::from_bits(me.used.load(SeqCst)) > LINGERS || !b.alive() {
                    if let Some(b) = open.take() { b.close() }
                    break;
                }
            }
        });
        Ok(b)
    }
    /// Shows it to the user, so that they can sign in where the jobs shall work for them. What they do there stays in it.
    pub fn sign_in(&self, url: &str) -> dive_types::Result {
        let mut open = self.open.lock();
        if open.as_ref().is_some_and(|b| b.alive() && Arc::strong_count(b) > 1) {
            return failed("A background task is using that browser right now. Try again when it is done");
        }
        if let Some(b) = open.take() { b.close() }
        *self.signing.lock() = Some(dive_desk::browser::show(&self.profile(), url)?);
        Ok(())
    }
    pub fn close(&self) {
        if let Some(b) = self.open.lock().take() { b.close() }
    }
}

pub fn web_tools() -> Vec<Tool> {
    let about = |s: &str| json!({"type": "string", "description": s});
    vec![
        ("go", "Opens an address in your own browser and gives you the page as text. Everything on it that can be used has a number: [12 button \"Save\"].", json!({"url": about("The address"), "new_tab": {"type": "boolean", "description": "Keep the page that is open and open this one beside it"}}), 1),
        ("page", "The open page as it is now, or the part of a long one you ask for.", json!({"find": about("Only the lines with these words"), "from": {"type": "integer", "description": "Go on from this line"}}), 0),
        ("look", "A picture of the open page. For charts, drawings, maps, layouts and to check how something looks.", json!({"on": {"type": ["integer", "string"], "description": "Only this one, by its number: larger and easier to read"}}), 0),
        ("act", "Works the open page, several steps in one call, and tells what changed. Example: [{\"do\":\"type\",\"on\":4,\"text\":\"Ann\"},{\"do\":\"choose\",\"on\":5,\"option\":\"Post\"},{\"do\":\"click\",\"on\":7}]",
            json!({"steps": dive_desk::bench::steps("The number of the thing on the page", json!({
                "do": {"type": "string", "enum": ["click", "double", "right", "hover", "type", "keys", "choose", "scroll", "drag", "wait", "back", "forward", "reload", "answer", "upload"]},
                "add": {"type": "boolean", "description": "type: go on after what the field has"},
                "yes": {"type": "boolean", "description": "answer: what to say to a question of the page"},
                "file": {"type": "string", "description": "upload: full path"},
            })), "look": {"type": "boolean", "description": "Also give a picture after it"}}), 1),
        ("tabs", "The pages you have open. With show or close, brings one to the front or closes it.", json!({"show": {"type": "integer"}, "close": {"type": "integer"}}), 0),
    ]
}
/// What the user has open: only to read.
pub fn window_tools() -> Vec<Tool> {
    vec![
        ("list_windows", "The windows the user has open on their own desktop, by title. You can read them, not work them.", json!({}), 0),
        ("read_window", "What is in one of the user's windows: controls, values, text. A page they have open says its address there, for web go.", json!({"title": {"type": "string", "description": "The title, as list_windows shows it"}}), 1),
    ]
}

/// Answers one message for one of the two sets of tools. pages: the ones of the job, made when they are first needed. meant: what each step was judged to be.
pub fn answer(message: &Value, server: &str, pages: &dyn Fn(bool) -> dive_types::Result<Arc<Pages>>, meant: &dyn Fn(&Map<String, Value>) -> Option<Vec<Vec<Meaning>>>) -> Option<Value> {
    if server == "windows" {
        return mcp::answer(message, server, &window_tools(), |tool, args| {
            let ui = Controls::new().map_err(|e| e.message())?;
            if tool == "list_windows" { return Ok(vec![text(ui.list_windows())]) }
            match ui.read_window(args["title"].as_str().unwrap_or("")) {
                Ok(t) => Ok(vec![text(t)]),
                Err(No::Say(why)) => Err(why),
                Err(No::Failed(_)) => Err("The window did not answer. It may be busy, closed, or run as administrator".into()),
            }
        });
    }
    mcp::answer(message, server, &web_tools(), |tool, args| run(tool, args, pages, meant).map_err(|e: Fail| e.0))
}
struct Fail(String);
impl From<dive_types::Fault> for Fail {
    fn from(f: dive_types::Fault) -> Self {
        Fail(f.to_string())
    }
}
fn run(tool: &str, args: &Map<String, Value>, pages: &dyn Fn(bool) -> dive_types::Result<Arc<Pages>>, meant: &dyn Fn(&Map<String, Value>) -> Option<Vec<Vec<Meaning>>>) -> Result<Vec<Value>, Fail> {
    let said = |s: String| Ok(vec![text(s)]);
    let number = |k: &str| args.get(k).and_then(|v| v.as_u64().or_else(|| v.as_str()?.trim().parse().ok()));
    let look = |p: &Pages, on: Option<&Value>| p.look(on).map(|s| vec![text(s.text), picture(&s.jpeg)]);
    match tool {
        "go" => said(pages(true)?.go(args["url"].as_str().unwrap_or(""), args.get("new_tab") == Some(&json!(true)))?),
        "page" => said(pages(false)?.page(number("from").map(|n| n as usize), args.get("find").and_then(Value::as_str).unwrap_or(""))?),
        "look" => Ok(look(&*pages(false)?, args.get("on").filter(|v| !v.is_null()))?),
        "tabs" => {
            let p = pages(false)?;
            match (number("show"), number("close")) {
                (_, Some(n)) => said(p.tab(n as usize, true)?),
                (Some(n), _) => said(p.tab(n as usize, false)?),
                _ => said(p.tabs().iter().enumerate().map(|(i, t)| format!("{} {t}", i + 1)).collect::<Vec<_>>().join("\n")),
            }
        }
        _ => {
            let p = pages(false)?;
            let steps = args.get("steps").and_then(Value::as_array).cloned().unwrap_or_default();
            let Some(meant) = meant(args) else { return Err(Fail("These steps were not judged, so they did not happen. Read the page and try again".into())) };
            let mut out = vec![text(p.act(&steps, &meant)?)];
            if args.get("look") == Some(&json!(true)) && let Ok(more) = look(&p, None) { out.extend(more) }
            Ok(out)
        }
    }
}
