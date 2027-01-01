//! A real Core over a pretend desktop, with a real model: what every suite of conversations starts from.
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock, Weak};

use dive_agent::Agent;
use dive_core::{Core, Hearing, Options};
use dive_core::mind::Works;
use dive_models::claude::Claude;
use dive_types::{Brain, Check, Result, Value, failed, json, now, py};
use parking_lot::Mutex;

use crate::pretend::{FakeEyes, FakeHands, Pretend, nap};
use crate::util::temp;

pub type Events = Arc<Mutex<Vec<(f64, Value)>>>;
/// (when, what) of the questions to the main conversation and its replies, and how many questions there were
#[derive(Default)]
pub struct Trace {
    pub lines: Vec<(f64, String)>,
    pub turns: usize,
}

/// What the ears would hand to the core, without any sound.
#[derive(Default)]
pub struct FakeEars {
    pub other: Mutex<String>,
}
impl Hearing for FakeEars {
    fn listen(&self, _: bool) {}
    fn hold(&self, _: bool) {}
    fn set_mic(&self, _: Option<String>) {}
    fn set_expecting(&self, _: bool) {}
    fn other(&self) -> String { self.other.lock().clone() }
    fn done(&self) -> f64 { 1.0 }
    fn knows(&self, _: &str) -> bool { false }
}

/// Notes when the main conversation was asked and answered.
struct Watched {
    inner: Arc<dyn Brain>,
    kind: String,
    agent: Arc<OnceLock<Weak<Agent>>>,
    trace: Arc<Mutex<Trace>>,
    reply: Mutex<(bool, bool, String)>,
}
impl Watched {
    fn main(&self) -> bool {
        let Some(agent) = self.agent.get().and_then(Weak::upgrade) else { return false };
        [agent.brain(), agent.small()].into_iter().flatten().any(|b| std::ptr::eq(Arc::as_ptr(&b).cast::<u8>(), (self as *const Watched).cast::<u8>()))
    }
}
impl Watched {
    /// A reply that was not read to its end, because the task was over.
    fn cut(&self) {
        let mut r = self.reply.lock();
        if r.0 && !r.2.is_empty() {
            self.trace.lock().lines.push((now(), format!("  reply: {}", py::head(r.2.trim(), 1500))));
        }
        *r = (false, false, String::new());
    }
}
impl Drop for Watched {
    fn drop(&mut self) {
        self.cut();
    }
}
impl Brain for Watched {
    fn kind(&self) -> &str { &self.kind }
    fn label(&self) -> String { self.inner.label() }
    fn model(&self) -> String { self.inner.model() }
    fn broad(&self) -> bool { self.inner.broad() }
    fn needs_end(&self) -> bool { self.inner.needs_end() }
    fn alive(&self) -> bool { self.inner.alive() }
    fn turns(&self) -> usize { self.inner.turns() }
    fn used(&self) -> f64 { self.inner.used() }
    fn warm(&self, seconds: f64) -> bool { self.inner.warm(seconds) }
    fn ask(&self, text: &str, pictures: &[String], think: bool, check: Check) -> Result {
        self.cut();
        let main = self.main();
        let asked = now();
        let got = self.inner.ask(text, pictures, think, check);
        got?;
        if main {
            let mut t = self.trace.lock();
            t.turns += 1;
            let said = text.split("\nActive window").next().unwrap_or("").replace('\n', " / ");
            let cards: Vec<&str> = dive_agent::cards::names().filter(|n| text.contains(&format!("How to, {n}:\n"))).collect();
            t.lines.push((asked, format!("ASK{} {} {} chars, cards [{}]: {}", if pictures.is_empty() { "" } else { "+picture" }, self.inner.label(), text.chars().count(), cards.join(" "), py::tail(&said, 150))));
        }
        *self.reply.lock() = (main, false, String::new());
        Ok(())
    }
    fn next(&self, check: Check) -> Result<Option<String>> {
        let got = self.inner.next(check);
        let mut r = self.reply.lock();
        if !r.0 {
            return got;
        }
        match &got {
            Ok(Some(piece)) => {
                if !r.1 {
                    let asked = self.trace.lock().lines.iter().rev().find(|l| l.1.starts_with("ASK")).map_or(0.0, |l| l.0);
                    self.trace.lock().lines.push((now(), format!("  first words after {:.2}", now() - asked)));
                    r.1 = true;
                }
                r.2.push_str(piece);
            }
            Ok(None) => {
                let whole = r.2.split_whitespace().collect::<Vec<_>>().join(" ");
                self.trace.lock().lines.push((now(), format!("  whole reply: {}", py::head(&whole, 1500))));
                r.0 = false;
            }
            Err(_) => {}
        }
        got
    }
    fn cancel(&self) -> Result {
        self.cut();
        self.inner.cancel()
    }
    fn close(&self) {
        self.cut();
        self.inner.close()
    }
}

/// What a scene may change about its Core.
pub struct Setting {
    /// What config.json holds before the core reads it
    pub config: Value,
    pub ears: Option<Arc<dyn Hearing>>,
    pub work: Option<Works>,
    pub browser: Arc<dyn Fn() -> Option<String> + Send + Sync>,
    pub pc: dive_core::Pc,
    /// None: Claude Haiku
    pub brains: Option<dive_agent::Brains>,
    /// Use the size that is asked for, not Haiku for everything
    pub any_size: bool,
    /// None: everything they say goes to the one conversation
    pub sides: Option<dive_core::Sides>,
}
/// The PC a scene plays on.
pub struct Body {
    pub hands: Arc<dyn dive_types::Hands>,
    pub eyes: Arc<dyn dive_types::Eyes>,
    pub agent_pc: dive_agent::Pc,
    pub on_cue: dive_agent::OnCue,
    /// those of the agent, when they are not the same
    pub own: Option<(Arc<dyn dive_types::Hands>, Arc<dyn dive_types::Eyes>)>,
}
impl Setting {
    pub fn new(model: &str) -> Self {
        Self {
            config: match model.strip_prefix("own:").and_then(|m| m.split_once(',')) {
                // own:http://127.0.0.1:8080/v1,name, and name+think for one that thinks first
                Some((url, name)) => dive_types::json!({"model": "own", "own": {"url": url, "model": name.trim_end_matches("+think"), "sees": true, "thinks": name.ends_with("+think")}}),
                None => dive_types::json!({"model": model}),
            },
            ears: None,
            work: None,
            browser: Arc::new(dive_desk::hands::browser),
            pc: dive_core::Pc { has_claude: Arc::new(|| true), fonts: Arc::new(|all| all.iter().map(|n| if n.eq_ignore_ascii_case("futura") { dive_core::fonts::Came::Like("Jost".into()) } else { dive_core::fonts::Came::There }).collect()), ..dive_core::Pc::default() },
            brains: None,
            any_size: false,
            sides: None,
        }
    }
}

pub struct Scene {
    pub core: Arc<Core>,
    pub agent: Arc<Agent>,
    pub events: Events,
    pub trace: Arc<Mutex<Trace>>,
    folder: PathBuf,
    jobs: PathBuf,
}

impl Scene {
    pub fn new(world: Arc<dyn Pretend>, prefix: &str, set: Setting) -> Scene {
        let browser = set.browser.clone();
        Self::over(Body { hands: Arc::new(FakeHands::new(world.clone())), eyes: Arc::new(FakeEyes(world)), agent_pc: dive_agent::Pc { browser, ..dive_agent::Pc::default() }, on_cue: Arc::new(|_| ()), own: None }, prefix, set)
    }
    /// The documents it is to remember having written in, the last one newest.
    pub fn wrote_in(&self, titles: &[&str]) {
        let papers = dive_desk::papers::Papers::new(&self.folder);
        for t in titles { let _ = papers.wrote_in(t); }
    }
    pub fn over(body: Body, prefix: &str, set: Setting) -> Scene {
        let folder = temp(prefix);
        let _ = std::fs::write(folder.join("config.json"), set.config.to_string());
        let jobs = temp("dive_jobs_");
        let events: Events = Arc::default();
        let trace: Arc<Mutex<Trace>> = Arc::default();
        let agent_slot: Arc<OnceLock<Weak<Agent>>> = Arc::default();
        let any = set.any_size;
        let (into, slot, traced) = (events.clone(), agent_slot.clone(), trace.clone());
        let core = Core::new(Options {
            send: Arc::new(move |m| into.lock().push((now(), m))),
            folder: folder.clone(),
            on_cue: body.on_cue,
            hands: Some(body.hands),
            eyes: Some(body.eyes),
            own: body.own,
            brains: set.brains.or_else(|| Some(Arc::new(move |kind: &str, system: &str, _| {
                let (inner, kind): (Arc<dyn Brain>, &str) = match kind {
                    "haiku" | "sonnet" | "opus" => (Arc::new(Claude::new(if any { kind } else { "haiku" }, |_| {}, system, false)?), kind),
                    // free, and it only gets words, from made-up apps
                    "nemotron" if any => (Arc::new(dive_models::nemotron::Nemotron::new(Default::default())), "small"),
                    "own" if any => (Arc::new(dive_models::own::Own::new(system)), "small"),
                    _ => return failed("only Claude here"),
                };
                Ok(Arc::new(Watched { inner, kind: kind.into(), agent: slot.clone(), trace: traced.clone(), reply: Mutex::default() }) as Arc<dyn Brain>)
            }))),
            pc: Some(set.pc),
            agent_pc: Some(body.agent_pc),
            ears: set.ears,
            sides: set.sides,
            work: set.work.or_else(|| Some(haiku_jobs(jobs.clone()))),
            // the decision model never answers, as in the Python suites without a key: it would use their OpenRouter key many times over
            decide: Some(Arc::new(|_, _, _| None)),
            ..Options::default()
        });
        let agent = core.dive.clone().expect("the core has an agent");
        // never the real files: their names would go to the model
        agent.set_on_find(|a| if a.get("name").and_then(|n| n.as_str()).is_some_and(|n| n.to_lowercase().contains("harbor")) { "1 found, newest first:\nD:\\Notes\\harbor game.txt  2 KB  2026-12-20 10:00".into() } else { "Nothing found with such a name".into() });
        let _ = agent_slot.set(Arc::downgrade(&agent));
        Scene { core, agent, events, trace, folder, jobs }
    }

    /// Until the conversation that was started ahead has answered its connection check.
    pub fn warm(&self, seconds: f64) {
        if self.agent.model() == dive_models::own::NAME { return } // it has none waiting
        let end = now() + seconds;
        loop {
            if let Some(spare) = self.agent.spare() {
                spare.warm((end - now()).max(0.0));
                return;
            }
            if now() >= end {
                return;
            }
            nap(0.05);
        }
    }
    /// For scenes in which things are said. The Python suites keep one core for every scene, so the small conversation that judges who words
    /// were for is warm after the first. Here every scene has its own core, so it is started with a question nobody waits for.
    pub fn warm_to_listen(&self, seconds: f64) {
        std::thread::scope(|s| {
            s.spawn(|| {
                let _ = self.agent.who_for("hello there", dive_words::judge::PROMPT);
            });
            self.warm(seconds);
        });
    }
    /// When each step was shown, of those after a moment.
    pub fn steps_after(&self, at: f64) -> Vec<f64> {
        self.events.lock().iter().filter(|(t, m)| *t > at && m["type"] == "step").map(|(t, _)| *t).collect()
    }
    pub fn history_len(&self) -> usize {
        self.core.get(|s| s.history.len())
    }
    pub fn newest(&self) -> Option<Value> {
        self.core.get(|s| s.history.first().cloned())
    }
    /// Running, being decided, or still waiting for the rest of a sentence.
    pub fn busy(&self) -> bool {
        let at = now();
        self.core.get(|s| s.at_work() || s.deciding > 0 || s.carry.is_some() && at < s.carry_until + 1.0)
    }
    /// Until it rests. A question about a risky step is answered no, as the pretend confirm of the Python suites did; the reasons are returned.
    pub fn rest(&self, limit: f64) -> Vec<String> {
        let end = now() + limit;
        let mut asked = vec![];
        nap(0.02);
        while self.busy() && now() < end {
            if let Some(reason) = self.core.get(|s| (s.asking && s.answered.is_none()).then(|| s.about.0.clone())) {
                asked.push(reason);
                self.core.answer(false);
            }
            nap(0.01);
        }
        nap(0.03); // the core says it rests just before it writes the history down
        asked
    }
    /// The words as `coherence` and `talking` give them: streamed all at once, a pause, then the sentence. Returns when the pause was.
    pub fn say(&self, ears: &FakeEars, text: &str, second: &str) -> f64 {
        let text = upper_first(text);
        *ears.other.lock() = if second.is_empty() { text.clone() } else { second.into() };
        self.look();
        let words: Vec<&str> = text.split_whitespace().collect();
        for i in (1..=words.len()).step_by(3) {
            self.core.on_partial(&words[..i].join(" "), false);
        }
        self.core.on_partial(&text, false);
        self.core.on_pause(&text, false);
        let at = now();
        nap(0.35);
        self.core.on_heard(&text, false);
        at
    }
    /// What the scout would have seen while they talked.
    pub fn look(&self) {
        self.core.set(|s| s.scout_on = true);
        let view = Arc::new(self.agent.eyes.look(0.0, None, &[]));
        let at = now();
        self.core.set(|s| (s.view, s.view_at) = (Some(view), at));
    }
    /// What was learned about the ways through programs in other tasks, but not in this one: the first time somebody asks for it, in a program they use every day.
    pub fn knows(&self, from: &Path, id: &str) {
        let mut all = serde_json::Map::new();
        for f in std::fs::read_dir(from).into_iter().flatten().flatten().filter(|f| std::env::var_os("DIVE_OWN").is_some() || f.path().file_stem().is_some_and(|n| n != id)) {
            let Some(Value::Object(one)) = std::fs::read(f.path()).ok().and_then(|b| serde_json::from_slice(&b).ok()) else { continue };
            for (program, told) in one {
                let into = all.entry(program).or_insert_with(|| json!([0.0, []]));
                for door in told[1].as_array().into_iter().flatten() {
                    let Some(doors) = into[1].as_array_mut() else { continue };
                    if !doors.iter().any(|d| d[0] == door[0]) { doors.push(door.clone()) }
                }
            }
        }
        let _ = std::fs::create_dir_all(self.folder.join("data"));
        let _ = std::fs::write(self.folder.join("data").join("ways.json"), Value::Object(all).to_string());
    }
    pub fn keeps(&self, into: &Path, id: &str) {
        let _ = std::fs::create_dir_all(into);
        let _ = std::fs::copy(self.folder.join("data").join("ways.json"), into.join(format!("{id}.json")));
    }
    pub fn close(self) {
        self.core.close();
        let _ = std::fs::remove_dir_all(&self.folder);
        let _ = std::fs::remove_dir_all(&self.jobs);
    }
}

pub fn upper_first(text: &str) -> String {
    let mut c = text.chars();
    c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default()
}

/// Background jobs stay in the scene's folder, never in their documents, and run on Haiku whatever size is asked for.
pub fn haiku_jobs(folder: PathBuf) -> Works {
    Box::new(move |mut set| {
        set.folder = Some(folder.to_string_lossy().into_owned());
        Arc::new(Haikus(dive_background::Jobs::new(set)))
    })
}
struct Haikus(dive_background::Jobs);
impl dive_core::Work for Haikus {
    fn all(&self) -> Vec<dive_background::Job> { self.0.all() }
    fn live(&self) -> Vec<dive_background::Job> { self.0.live() }
    fn start(&self, task: &str, _: &str, context: &str) -> Result<dive_background::Job> { self.0.start(task, "haiku", context, "") }
    fn add(&self, id: &str, text: &str, theirs: Option<&str>) -> bool { self.0.add(id, text, theirs) }
    fn stop(&self, id: &str) -> bool { self.0.stop(id) }
    fn set_fast(&self, on: bool) { self.0.set_fast(on) }
    fn closed(&self) -> bool { self.0.closed() }
    fn close(&self) { self.0.close() }
}
