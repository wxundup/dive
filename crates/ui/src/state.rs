//! What Dive is doing, put together from the messages of the core, and all that was picked in the settings.
use dive_types::{Map, Value, json};

/// milliseconds after an answer or a step in which the bar says that it listens
const LISTENS: f64 = 8000.0;

pub fn text(v: &Value, k: &str) -> String {
    match v.get(k) {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Number(n)) => n.to_string(),
        _ => String::new(),
    }
}
/// As JavaScript's `if (v)`: null, false, 0 and "" are no.
pub fn yes(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) | Some(Value::Bool(false)) => false,
        Some(Value::String(s)) => !s.is_empty(),
        Some(Value::Number(n)) => n.as_f64() != Some(0.0),
        _ => true,
    }
}
fn some(v: &Value, k: &str) -> Option<String> {
    Some(text(v, k)).filter(|s| !s.is_empty())
}
fn list(v: Option<&Value>) -> &[Value] {
    v.and_then(Value::as_array).map_or(&[], Vec::as_slice)
}
fn number(v: &Value, k: &str) -> f64 {
    v.get(k).and_then(Value::as_f64).unwrap_or(0.0)
}
fn words(v: Option<&Value>) -> Vec<String> {
    list(v).iter().filter_map(|x| x.as_str().map(str::to_string)).collect()
}
/// [["id", "Name"], ...]
fn pairs(v: Option<&Value>) -> Vec<(String, String)> {
    let get = |x: &Value, n: usize| x.get(n).and_then(Value::as_str).unwrap_or("").to_string();
    list(v).iter().map(|x| (get(x, 0), get(x, 1))).collect()
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Step {
    pub text: String,
    pub kind: String,
    pub t: String,
    /// when it came, for its movement
    pub born: f64,
    pub id: u64,
}
impl Step {
    fn from(v: &Value, born: f64, id: u64) -> Step {
        let t = v.get("t").and_then(Value::as_f64).map_or(String::new(), |t| t.to_string());
        Step { text: text(v, "text"), kind: text(v, "kind"), t, born, id }
    }
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Task {
    pub at: f64,
    pub command: String,
    pub result: String,
    pub status: String,
    pub secs: f64,
    pub steps: Vec<Step>,
    pub report: Option<Value>,
    pub files: usize,
    pub job: Value,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Job {
    pub id: Value,
    pub title: String,
    pub status: String,
    pub step: String,
    pub began: Option<f64>,
    pub secs: f64,
}
impl Job {
    pub fn runs(&self) -> bool {
        !matches!(self.status.as_str(), "done" | "stopped" | "error")
    }
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Phrase {
    pub say: String,
    pub heard: Vec<String>,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Saved {
    pub name: String,
    pub about: String,
    pub asks: bool,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ChatGpt {
    pub on: bool,
    pub busy: bool,
    pub email: String,
    pub models: Vec<(String, String)>,
    pub model: String,
}
/// How much of a plan is used up, 0 to 1, and when it starts again (seconds since 1970).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Used {
    pub part: f64,
    pub again: f64,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Teach {
    pub say: String,
    pub heard: Vec<String>,
    pub of: i64,
}

#[derive(Clone, Debug)]
pub struct State {
    pub phase: String,
    pub text: String,
    pub hint: String,
    pub kind: String,
    pub code: String,
    pub heard: String,
    pub card: Option<Value>,
    /// what the task does while something else is in front of it, and the kind of that step
    pub under: Option<(String, String)>,
    /// the words are typed on the screen, so the bar does not repeat them
    pub written: bool,
    /// when they need the name again, and until when the bar says that it listens. Both in milliseconds of the own clock
    pub with: f64,
    pub says_so: f64,
    /// both in milliseconds since 1970
    pub since: Option<f64>,
    pub began: Option<f64>,
    pub running: bool,
    pub idle_mark: bool,
    pub steps: Vec<Step>,
    pub tasks: Vec<Task>,
    pub listening: bool,
    /// they said "go to sleep", so "wake up" works
    pub wakes: bool,
    pub problem: bool,
    pub limits: Option<(Option<Used>, Option<Used>)>,
    pub cloud: bool,
    pub claude: bool,
    pub chatgpt: ChatGpt,
    pub notes: Map<String, Value>,
    pub commands: Vec<Saved>,
    pub keys: Vec<String>,
    pub mics: Vec<(String, String)>,
    pub overhear: bool,
    pub teach: Option<Teach>,
    pub jobs: Vec<Job>,
    pub ink: bool,
    pub fast_problem: String,
    pub decider_problem: String,
    pub about: Vec<String>,
    pub habits: Vec<String>,
    pub recent: Vec<String>,
    pub settings: Map<String, Value>,
    count: u64,
}
impl Default for State {
    fn default() -> State {
        let settings = json!({"wake": [{"say": "Hey Dive", "heard": []}], "mode": "wake", "talk_key": "right ctrl", "idle_mark": false, "look": {"coat": "apricot", "ears": "paddle", "wear": "none"},
            "hands_free": false, "patience": "normal", "fast": false, "background_model": "opus", "decider": "free", "memory": true});
        let no = String::new;
        State {
            phase: "starting".into(), text: "Starting".into(), hint: no(), kind: no(), code: no(), heard: no(), card: None, under: None, written: false, with: 0.0, says_so: 0.0, since: None, began: None, running: false, idle_mark: true, steps: vec![], tasks: vec![],
            listening: true, wakes: false, problem: false, limits: None, cloud: false, claude: false, chatgpt: ChatGpt::default(), notes: Map::new(), commands: vec![], keys: vec![], mics: vec![], overhear: false, teach: None,
            jobs: vec![], ink: false, fast_problem: no(), decider_problem: no(), about: vec![], habits: vec![], recent: vec![], settings: settings.as_object().cloned().unwrap_or_default(), count: 0,
        }
    }
}
impl State {
    /// Takes in one message. now: milliseconds of the own clock, epoch: milliseconds since 1970. False for one that is not about this.
    pub fn take(&mut self, m: &Value, now: f64, epoch: f64) -> bool {
        match m.get("type").and_then(Value::as_str).unwrap_or("") {
            "state" => {
                let running = yes(m.get("running"));
                self.phase = text(m, "phase");
                if running && !self.running || self.phase == "idle" {
                    self.steps.clear();
                }
                self.began = if !running { None } else if self.running { self.began } else { Some(epoch) };
                self.running = running;
                (self.text, self.hint, self.kind) = (text(m, "text"), text(m, "hint"), text(m, "kind"));
                (self.code, self.heard) = (text(m, "code"), text(m, "heard"));
                self.card = m.get("card").filter(|c| yes(Some(c))).cloned();
                self.under = m.get("under").filter(|u| u.is_object()).map(|u| (text(u, "text"), text(u, "kind")));
                self.written = yes(m.get("written"));
                self.with = now + number(m, "with") * 1000.0;
                // a small pill for a while, then only the character, with its ears up
                self.says_so = if self.phase == "idle" { self.says_so } else { now + LISTENS }.min(self.with);
                self.since = Some(number(m, "began") * 1000.0).filter(|v| *v > 0.0);
                self.idle_mark = m.get("idleMark").is_none_or(|v| yes(Some(v)));
            }
            "step" => {
                let Some(s) = m.get("step") else { return false };
                if text(s, "kind") != "say" {
                    self.count += 1;
                    self.steps.push(Step::from(s, now, self.count));
                }
            }
            "history" => self.tasks = list(m.get("tasks")).iter().map(|t| Task {
                at: number(t, "at"), command: text(t, "command"), result: text(t, "result"), status: text(t, "status"), secs: number(t, "secs"),
                steps: list(t.get("steps")).iter().map(|s| Step::from(s, 0.0, 0)).collect(), report: t.get("report").filter(|v| yes(Some(v))).cloned(), files: list(t.get("files")).len(), job: t.get("job").cloned().unwrap_or(Value::Null),
            }).collect(),
            "settings" => {
                for (k, v) in m.get("settings").and_then(Value::as_object).into_iter().flatten() {
                    self.settings.insert(k.clone(), v.clone());
                }
                if m.get("keys").is_some_and(|v| v.is_array()) {
                    self.keys = words(m.get("keys"));
                }
                if m.get("mics").is_some_and(|v| v.is_array()) {
                    self.mics = pairs(m.get("mics"));
                }
                (self.cloud, self.claude) = (yes(m.get("cloud")), yes(m.get("claude")));
                if let Some(c) = m.get("chatgpt").filter(|c| c.is_object()) {
                    self.chatgpt = ChatGpt { on: yes(c.get("on")), busy: yes(c.get("busy")), email: text(c, "email"), models: pairs(c.get("models")), model: text(c, "model") };
                }
                self.notes = m.get("notes").and_then(Value::as_object).cloned().unwrap_or_default();
                self.commands = list(m.get("commands")).iter().map(|c| Saved { name: text(c, "name"), about: text(c, "about"), asks: !list(c.get("inputs")).is_empty() }).collect();
                (self.fast_problem, self.decider_problem) = (text(m, "fast_problem"), text(m, "decider_problem"));
                if let Some(k) = m.get("memory") {
                    for (name, to) in [("about", &mut self.about), ("habits", &mut self.habits), ("recent", &mut self.recent)] {
                        if k.get(name).is_some() {
                            *to = words(k.get(name));
                        }
                    }
                }
            }
            "jobs" => self.jobs = list(m.get("jobs")).iter().map(|j| Job {
                id: j.get("id").cloned().unwrap_or(Value::Null), title: text(j, "title"), status: text(j, "status"), step: text(j, "step"), began: Some(number(j, "began")).filter(|v| *v > 0.0), secs: number(j, "secs"),
            }).collect(),
            "listening" => (self.listening, self.problem, self.wakes) = (yes(m.get("on")), yes(m.get("problem")), yes(m.get("asleep"))),
            "teach" => self.teach = some(m, "say").map(|say| Teach { say, heard: words(m.get("heard")), of: number(m, "of") as i64 }),
            "ink" => self.ink = yes(m.get("on")),
            "overhear" => self.overhear = yes(m.get("on")),
            "limits" => {
                let one = |w: &Value, k: &str| w.get(k).filter(|v| v.is_object()).map(|v| Used { part: number(v, "utilization"), again: number(v, "resetsAt") });
                self.limits = m.get("windows").filter(|w| w.is_object()).map(|w| (one(w, "five_hour"), one(w, "seven_day")));
            }
            _ => return false,
        }
        true
    }
    /// One setting as text, "" when it is not there.
    pub fn set(&self, k: &str) -> &str {
        self.settings.get(k).and_then(Value::as_str).unwrap_or("")
    }
    pub fn is_on(&self, k: &str) -> bool {
        yes(self.settings.get(k))
    }
    /// What they say to call Dive.
    pub fn wake(&self) -> Vec<Phrase> {
        list(self.settings.get("wake")).iter().map(|p| Phrase { say: text(p, "say"), heard: words(p.get("heard")) }).collect()
    }
    pub fn first_wake(&self) -> String {
        self.wake().first().map(|p| p.say.clone()).unwrap_or_default()
    }
    pub fn note(&self, k: &str) -> String {
        self.notes.get(k).and_then(Value::as_str).unwrap_or("").to_string()
    }
    /// Nothing of this is for the bar to tell: it is written on the screen, or was done before their eyes.
    pub fn told(&self) -> bool {
        self.written && self.card.is_none() || self.phase == "done" && self.text == "Done"
    }
    /// They can go on without the name, and nothing else is on show.
    pub fn open(&self, now: f64) -> bool {
        now < self.with && self.listening && self.under.is_none() && (self.phase == "idle" || self.told())
    }
    /// Not listening, and it could.
    pub fn asleep(&self) -> bool {
        !self.listening && (self.set("mode") != "key" || self.is_on("hands_free"))
    }
}
/// "right ctrl" as "Right Ctrl"
pub fn title(s: &str) -> String {
    let mut start = true;
    s.chars().map(|c| {
        let word = c.is_alphanumeric() || c == '_';
        let up = if start && word { c.to_uppercase().next().unwrap_or(c) } else { c };
        start = !word;
        up
    }).collect()
}
