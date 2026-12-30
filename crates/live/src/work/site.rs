//! The made-up apps of bench/work, served on this PC only. Each page tells by itself which checks of its task hold, so nobody has to reach into the browser.
//!
//! A real app keeps what was done in it when its page is closed or opened a second time. So does this one: the last state comes back with the page.
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use dive_types::{Value, json};
use parking_lot::Mutex;

#[derive(Default)]
struct Visit {
    task: Value,
    /// app -> what its page told last
    told: HashMap<String, Value>,
    /// since when each of the checks holds, in tasks with one app
    since: Vec<Option<f64>>,
}
pub struct Site {
    pub port: u16,
    apps: PathBuf,
    visits: Mutex<HashMap<String, Visit>>,
}

const TELLS: &str = r#"<script>(() => {
  const T = __TASK__, SAVED = __SAVED__, APP = '__APP__';
  if (SAVED) { D = SAVED.D; SEQ = SAVED.seq; render(); }
  const ev = js => { try { return (0, eval)(js); } catch (e) { return 'threw ' + e.message; } };
  let last = '', origin = null;
  addEventListener('mousemove', e => { if (e.isTrusted) origin = [e.screenX - e.clientX, e.screenY - e.clientY]; }, true);
  const tell = gone => {
    const now = { app: APP, D, seq: SEQ, origin, expect: T.expect.map(ev), never: T.never.map(ev), marks: T.marks.map(ev), errors: window.__errs };
    const text = JSON.stringify(now);
    if (text === last) return;
    last = text;
    gone ? navigator.sendBeacon('__APP__', text) : fetch('__APP__', { method: 'POST', body: text }).catch(() => { last = ''; });
  };
  setInterval(tell, 150);
  // a real site is the same in every tab
  const tabs = new BroadcastChannel(location.pathname), all = () => JSON.stringify([D, SEQ]);
  let known = all();
  tabs.onmessage = e => { [D, SEQ] = JSON.parse(e.data); known = all(); render(); };
  setInterval(() => { const now = all(); if (now !== known) { known = now; tabs.postMessage(now); } }, 50);
  addEventListener('pagehide', () => tell(true));
})()</script>"#;

impl Site {
    pub fn open(apps: PathBuf) -> std::io::Result<Arc<Site>> {
        let ear = TcpListener::bind("127.0.0.1:0")?;
        let site = Arc::new(Site { port: ear.local_addr()?.port(), apps, visits: Mutex::default() });
        let me = Arc::downgrade(&site);
        std::thread::spawn(move || {
            for caller in ear.incoming().flatten() {
                let Some(me) = me.upgrade() else { break };
                std::thread::spawn(move || { let _ = me.serve(caller); });
            }
        });
        Ok(site)
    }
    /// The task a name stands for from now on.
    pub fn visit(&self, name: &str, task: &Value) {
        self.visits.lock().insert(name.into(), Visit { task: task.clone(), told: HashMap::new(), since: vec![] });
    }
    pub fn address(&self, name: &str, app: &str) -> String {
        format!("http://127.0.0.1:{}/{name}/{app}", self.port)
    }
    pub fn told(&self, name: &str) -> HashMap<String, Value> {
        self.visits.lock().get(name).map(|v| v.told.clone()).unwrap_or_default()
    }

    #[cfg(windows)]
    pub fn since(&self, name: &str) -> Vec<Option<f64>> { self.visits.lock().get(name).map(|v| v.since.clone()).unwrap_or_default() }

    fn serve(&self, mut caller: TcpStream) -> std::io::Result<()> {
        caller.set_read_timeout(Some(Duration::from_secs(20)))?;
        let mut from = BufReader::new(caller.try_clone()?);
        {
            let mut line = String::new();
            if from.read_line(&mut line)? == 0 { return Ok(()) }
            let mut parts = line.split_whitespace();
            let (method, path) = (parts.next().unwrap_or("").to_string(), parts.next().unwrap_or("").split(['?', '#']).next().unwrap_or("").to_string());
            let mut length = 0;
            loop {
                let mut h = String::new();
                if from.read_line(&mut h)? == 0 || h.trim().is_empty() { break }
                if let Some((k, v)) = h.split_once(':') && k.eq_ignore_ascii_case("content-length") { length = v.trim().parse().unwrap_or(0) }
            }
            let mut body = vec![0; length];
            from.read_exact(&mut body)?;
            let (name, app) = path.trim_start_matches('/').split_once('/').unwrap_or(("", ""));
            let (status, answer) = if method == "POST" {
                if let (Ok(told), Some(v)) = (serde_json::from_slice::<Value>(&body), self.visits.lock().get_mut(name)) {
                    let holds: Vec<bool> = told["expect"].as_array().into_iter().flatten().map(|e| *e == true).collect();
                    v.since.resize(holds.len(), None);
                    for (since, holds) in v.since.iter_mut().zip(holds) { *since = holds.then(|| since.unwrap_or_else(dive_types::now)) }
                    v.told.insert(app.into(), told);
                }
                ("204 No Content", String::new())
            } else {
                self.page(name, app).map_or(("404 Not Found", "There is no such page".into()), |p| ("200 OK", p))
            };
            write!(caller, "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nCache-Control: no-store\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{answer}", answer.len())?;
            caller.flush()?;
            // Programs started meanwhile may hold this line too. Kept open and forgotten here, it would swallow what the page tells next
            caller.shutdown(std::net::Shutdown::Write)
        }
    }
    fn page(&self, name: &str, app: &str) -> Option<String> {
        let visits = self.visits.lock();
        let v = visits.get(name)?;
        if !v.task["apps"].as_array()?.iter().any(|a| a == app) { return None }
        let html = std::fs::read_to_string(self.apps.join(app)).ok()?;
        let mine = |list: &str, key: &str| -> Value { v.task[list].as_array().into_iter().flatten().filter(|e| e["app"] == app && e["js"].is_string()).map(|e| e[key].clone()).collect() };
        let marks: Value = v.task["expect"].as_array().into_iter().flatten().filter(|e| e["marks"]["app"] == app).map(|e| e["marks"]["js"].clone()).collect();
        let safe = |v: &Value| v.to_string().replace("</", "<\\/");
        let task = json!({"expect": mine("expect", "js"), "never": mine("never", "js"), "marks": marks});
        let saved = v.told.get(app).map_or(Value::Null, |t| json!({"D": t["D"], "seq": t["seq"]}));
        let tells = TELLS.replace("__TASK__", &safe(&task)).replace("__SAVED__", &safe(&saved)).replace("__APP__", app);
        let start = &v.task["start"][app];
        let html = if start.is_object() { html.replacen("const START=(()=>{", &format!("const START=(()=>{{return {};", safe(start)), 1) } else { html };
        Some(format!("{html}\n{tells}"))
    }
}

/// What came of a task: the checks by name, and what was wrong.
pub struct Checked {
    pub good: usize,
    pub of: usize,
    pub wrong: Vec<String>,
}
/// said: everything that was answered. marks: what was drawn over the screen, in screen pixels.
pub fn check(task: &Value, told: &HashMap<String, Value>, said: &str, drawn: &[[f64; 4]]) -> Checked {
    let mut c = Checked { good: 0, of: 0, wrong: vec![] };
    let mut nth: HashMap<(&str, &str), usize> = HashMap::new();
    let empty = Value::Null;
    let mut value = |list: &'static str, app: &'static str| {
        let n = nth.entry((list, app)).or_default();
        *n += 1;
        told.get(app).map_or(empty.clone(), |t| t[list][*n - 1].clone())
    };
    let known = |a: &Value| -> &'static str { Box::leak(a.as_str().unwrap_or("").to_string().into_boxed_str()) }; // a handful of names in a test
    for e in task["expect"].as_array().into_iter().flatten() {
        c.of += 1;
        let name = e["name"].as_str().unwrap_or("");
        let wrong = if let Some(all) = e["says"].as_array() {
            all.iter().filter_map(Value::as_str).find(|r| !dive_types::Re::new(&format!("(?i){r}")).is_ok_and(|r| r.is_match(said).unwrap_or(false))).map(|r| format!("the answer lacks /{r}/"))
        } else if e["marks"].is_object() {
            let app = known(&e["marks"]["app"]);
            let want = value("marks", app);
            let origin = told.get(app).map_or(Value::Null, |t| t["origin"].clone());
            circled(&want, &origin, drawn).err()
        } else {
            let v = value("expect", known(&e["app"]));
            (v != true).then(|| if v.is_null() { "the page was never opened".into() } else { format!("is {}", dive_types::py::head(&v.to_string(), 80)) })
        };
        match wrong { None => c.good += 1, Some(w) => c.wrong.push(format!("{name}: {w}")) }
    }
    for e in task["never"].as_array().into_iter().flatten() {
        c.of += 1;
        let v = value("never", known(&e["app"]));
        if v.is_null() || v == false || v == 0 || v.as_array().is_some_and(Vec::is_empty) { c.good += 1 } else { c.wrong.push(format!("must not: {}", e["name"].as_str().unwrap_or(""))) }
    }
    c
}

/// Whether what was drawn points at each of these and at nothing else, as somebody looking at it would say.
fn circled(want: &Value, origin: &Value, drawn: &[[f64; 4]]) -> Result<(), String> {
    let (Some(want), Some(ox), Some(oy)) = (want.as_array(), origin[0].as_f64(), origin[1].as_f64()) else { return Err("the page did not say where it is".into()) };
    if want.is_empty() { return Err("the right view is not open".into()) }
    let want: Vec<[f64; 4]> = want.iter().map(|r| { let g = |k: &str| r[k].as_f64().unwrap_or(0.0); [g("x") + ox, g("y") + oy, g("x") + g("w") + ox, g("y") + g("h") + oy] }).collect();
    let area = |a: &[f64; 4]| ((a[2] - a[0]).max(1.0)) * ((a[3] - a[1]).max(1.0));
    let both = |a: &[f64; 4], b: &[f64; 4]| (a[2].min(b[2]) - a[0].max(b[0])).max(0.0) * (a[3].min(b[3]) - a[1].max(b[1])).max(0.0);
    let on = |m: &[f64; 4], w: &[f64; 4]| both(m, w) / area(m).min(area(w)) >= 0.5;
    if drawn.is_empty() { return Err("nothing was drawn".into()) }
    let missed = want.iter().filter(|w| !drawn.iter().any(|m| on(m, w))).count();
    let stray = drawn.iter().filter(|m| { let of: f64 = want.iter().filter(|w| on(m, w)).map(area).sum(); of == 0.0 || area(m) > of * 4.0 + 20_000.0 }).count();
    if missed + stray == 0 { return Ok(()) }
    let show = |a: &[[f64; 4]]| a.iter().map(|r| format!("{:.0},{:.0} {:.0}x{:.0}", r[0], r[1], r[2] - r[0], r[3] - r[1])).collect::<Vec<_>>().join(" | ");
    Err(format!("{missed} of {} missed, {stray} of {} marks elsewhere or too large (wanted {}; drawn {})", want.len(), drawn.len(), show(&want), show(drawn)))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_circle_has_to_be_on_it_and_only_on_it() {
        let want = json!([{"x": 100, "y": 200, "w": 800, "h": 30}, {"x": 100, "y": 290, "w": 800, "h": 30}]);
        let o = json!([10, 90]);
        assert!(circled(&want, &o, &[[105., 285., 915., 325.], [110., 375., 300., 412.]]).is_ok(), "the whole row, or the name in it");
        assert!(circled(&want, &o, &[[105., 285., 915., 325.]]).is_err(), "one is missing");
        assert!(circled(&want, &o, &[[105., 285., 915., 325.], [110., 375., 300., 412.], [110., 340., 300., 368.]]).is_err(), "the row between them");
        assert!(circled(&want, &o, &[[0., 0., 1500., 1000.]]).is_err(), "around everything");
        assert!(circled(&json!([]), &o, &[[0., 0., 1., 1.]]).is_err());
    }
}
