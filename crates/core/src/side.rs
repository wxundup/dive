//! What they say while a task runs and that is no part of it: a question, a drawing, another small thing. A conversation of its own answers it or does it at once.
//! The task neither stops nor waits for that. Which words are whose is decided in lanes.rs of the words; where that was wrong, the conversation hands them on.
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
use std::sync::Arc;

use dive_agent::{Agent, Brains, Setup};
use dive_types::{Eyes, Fault, Hands, Value, View, json, py};
use dive_words::intent::interrupts;
use dive_words::lanes::{belongs, follows, stands_alone};
use dive_words::persona;

use crate::ask::TO_ALLOW;
use crate::core::{AFTER_QUESTION, AFTER_TASK, Core, EVER, More, STEPS, State, list, tenth};
use crate::mind::Mind;

/// conversations beside a task at most. What is asked while both are at work comes after that
pub const MOST: usize = 2;
/// seconds without words until such a conversation is closed
const KEPT: f64 = 120.0;
/// seconds after which an answer nobody could read is not shown any more
const STALE: f64 = 20.0;
/// seconds in which "no, the other one" is about what was done beside the task
const FOLLOWS: f64 = 15.0;

/// Where the conversations beside a task come from.
#[derive(Clone)]
pub enum Sides {
    /// Agents of their own, with these hands, these eyes and the rest of the PC.
    Agents(Arc<dyn Fn() -> (Arc<dyn Hands>, Arc<dyn Eyes>, dive_agent::Pc) + Send + Sync>),
    /// Stand-ins, by their number.
    Minds(Arc<dyn Fn(u64) -> Arc<dyn Mind> + Send + Sync>),
}
impl Sides {
    /// On this PC: in one window, without the mouse and the keyboard.
    pub fn real() -> Self {
        Self::Agents(Arc::new(|| {
            let (hands, eyes, _) = dive_desk::beside::always();
            (hands.clone(), eyes, dive_agent::Pc::real(hands))
        }))
    }
}

/// How sure it is that words were for Dive: (named, by name, what else they sounded like, what was taken back)
type Heard = (bool, bool, String, String);
/// One conversation beside the task.
#[derive(Clone)]
pub struct Lane {
    pub id: u64,
    pub mind: Arc<dyn Mind>,
    pub busy: bool,
    pub command: String,
    pub began: f64,
    /// when it was used last
    pub used: f64,
    pub steps: Vec<Value>,
    /// what it does after this, each with an answer of its own
    pub(crate) next: Vec<(String, Heard)>,
    /// words on their way into it; it is looking for the last time whether there are any
    handing: usize,
    ending: bool,
    /// the settings have changed since it began, so it is not used again
    old: bool,
}
impl Lane {
    /// Changes whenever somebody may wait for it.
    pub(crate) fn at_work(&self) -> usize {
        self.busy as usize + 2 * self.handing
    }
}
/// What stands in front of the running task for a while: an answer, or what is being done beside it.
#[derive(Clone, Debug)]
pub struct Over {
    pub lane: u64,
    phase: String,
    pub text: String,
    hint: String,
    more: Vec<(String, Value)>,
    pub until: f64,
    /// long enough to have been read
    least: f64,
    /// it has been typed on the screen
    written: bool,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Whose {
    Task,
    /// what this one does or did just now
    Lane(u64),
    New,
}

impl State {
    pub(crate) fn lane(&mut self, id: u64) -> Option<&mut Lane> {
        self.lanes.iter_mut().find(|l| l.id == id)
    }
    pub fn beside(&self) -> bool {
        self.lanes.iter().any(|l| l.busy)
    }
    /// Something is being done, by the task or beside it.
    pub fn at_work(&self) -> bool {
        self.running || self.beside()
    }
    /// What the running task does now, for the line below what is in front of it.
    pub(crate) fn below(&self) -> Option<Value> {
        let last = self.steps.iter().rev().find(|l| !matches!(l["kind"].as_str(), Some("you" | "say" | "aside")));
        self.running.then(|| last.map_or_else(|| json!({"text": self.command, "kind": ""}), |l| json!({"text": l["text"], "kind": l["kind"]})))
    }
    /// They are saying something, and see their words.
    fn speaks(&self) -> bool {
        self.talking && self.phase_is(&["listening"])
    }
}
/// seconds it takes to have read this
fn reading(text: &str) -> f64 {
    (text.chars().count() as f64 * 0.05).clamp(1.5, 7.0)
}
fn quoted(steps: &[Value]) -> Vec<String> {
    steps.iter().filter(|s| !matches!(s["kind"].as_str(), Some("you" | "say" | "aside"))).filter_map(|s| s["text"].as_str().map(Into::into)).collect()
}

impl Core {
    // --- whose words -----------------------------------------------------------
    pub(crate) fn whose(&self, text: &str) -> Whose {
        if self.sides.is_none() {
            return Whose::Task;
        }
        let now = self.now();
        let (running, command, asking, asker, straight_on, last) = self.get(|s| {
            let last = s.lanes.iter().filter(|l| (l.busy || s.running && now - l.used < FOLLOWS) && l.began >= s.task_at).max_by(|a, b| a.began.total_cmp(&b.began));
            (s.running, s.command.clone(), s.asking && s.job.is_none(), s.asker, s.same_thought, last.map(|l| (l.id, l.command.clone())))
        });
        if asking {
            return if asker == 0 { Whose::Task } else { Whose::Lane(asker) };
        }
        let straight_on = straight_on && last.is_none();
        if let Some((id, _)) = last.filter(|l| follows(text, &l.1)) {
            return Whose::Lane(id);
        }
        if !running || belongs(text, &command, self.in_front(), straight_on) { Whose::Task } else { Whose::New }
    }
    /// The task works in the window they have in front.
    pub(crate) fn in_front(&self) -> bool {
        let at = self.theirs.aside();
        at == 0 || at == self.eyes.front()
    }
    /// The task has the mouse, so nobody else may use it.
    pub(crate) fn occupied(&self) -> bool {
        self.get(|s| s.running) && (self.sides.is_none() || self.in_front())
    }
    /// The words so far are for something beside the task.
    pub(crate) fn apart(&self, text: &str) -> bool {
        self.get(State::at_work) && self.whose(text) != Whose::Task
    }

    // --- the conversations -----------------------------------------------------
    /// The one for new words: the idle one that was used last, because it knows what was said, or a new one. When both are at work, the one that began last.
    fn lane_for(&self, whose: Whose) -> Option<(u64, Arc<dyn Mind>)> {
        let there = |s: &State| {
            let one = |l: &Lane| (l.id, l.mind.clone());
            if let Whose::Lane(id) = whose && let Some(l) = s.lanes.iter().find(|l| l.id == id) {
                return Some(one(l));
            }
            let idle = s.lanes.iter().filter(|l| !l.busy && !l.old).max_by(|a, b| a.used.total_cmp(&b.used));
            idle.or_else(|| s.lanes.iter().filter(|l| l.busy).max_by(|a, b| a.began.total_cmp(&b.began)).filter(|_| s.lanes.len() >= MOST)).map(one)
        };
        if let Some(l) = self.get(there) {
            return Some(l);
        }
        let _one = self.starting.lock(); // the first words of a sentence have one started, and the last ones find it
        if let Some(l) = self.get(there) {
            return Some(l);
        }
        let id = self.set(|s| {
            s.lane_ids += 1;
            s.lane_ids
        });
        let mind = match self.sides.as_ref()? {
            Sides::Minds(make) => make(id),
            Sides::Agents(pair) => self.new_side(id, pair())?,
        };
        let now = self.now();
        self.set(|s| s.lanes.push(Lane { id, mind: mind.clone(), busy: false, command: String::new(), began: 0.0, used: now, steps: vec![], next: vec![], handing: 0, ending: false, old: false }));
        Some((id, mind))
    }
    /// Has a conversation begin while they are still talking, so that nobody waits for it.
    pub(crate) fn side_ready(&self) {
        if !self.get(|s| s.lanes.iter().any(|l| !l.old)) {
            self.go("side", |c| { c.lane_for(Whose::New); });
        }
    }
    fn new_side(&self, id: u64, (hands, eyes, pc): (Arc<dyn Hands>, Arc<dyn Eyes>, dive_agent::Pc)) -> Option<Arc<dyn Mind>> {
        let task = self.dive.as_ref()?;
        // the new conversation the task keeps for later is ready now, and the task has its own
        let first = task.lend();
        let model = match task.model() {
            m if m == "auto" => first.as_ref().map_or("haiku".into(), |b| b.kind().to_string()),
            m => m,
        };
        macro_rules! back {
            (|$c:ident $(, $a:ident)*| $do:expr, $or:expr) => {{
                let me = self.me.clone();
                move |$($a),*| match me.upgrade() { Some($c) => $do, None => $or }
            }};
        }
        let cues = hands.clone();
        let (folder, brains): &(PathBuf, Option<Brains>) = &self.made_of;
        let agent = Agent::new(Setup {
            on_step: Arc::new(back!(|c, text, kind| c.side_step(id, text, kind), ())),
            confirm: Arc::new(back!(|c, reason, code| c.confirm_by(id, reason, code, None, &|| false) == Some(true), false)),
            on_cue: Arc::new(back!(|c, m| c.step_cue(&*cues, m), ())),
            on_limits: Arc::new(back!(|c, windows| c.on_limits(windows), ())),
            folder: folder.clone(), model, account: Some(self.account.clone()), fast: self.get(|s| s.on("fast")), hands, eyes, brains: brains.clone(), pc, single: true, first, commands: Some(task.commands.clone()),
        });
        agent.set_gpt(&task.gpt());
        self.fit_out(&agent);
        Some(agent)
    }
    /// The settings changed: these conversations know the old ones.
    pub(crate) fn end_sides(&self) {
        self.set(|s| s.lanes.iter_mut().for_each(|l| l.old = true));
        self.sweep_sides();
    }
    /// Closes those that nobody has used for a while.
    pub(crate) fn sweep_sides(&self) {
        let now = self.now();
        let over = self.set(|s| {
            let (over, left): (Vec<_>, Vec<_>) = std::mem::take(&mut s.lanes).into_iter().partition(|l| !l.busy && (l.old || now - l.used > KEPT));
            s.lanes = left;
            over
        });
        for l in over {
            l.mind.close();
        }
    }

    // --- one of them at work -----------------------------------------------------
    /// What the one beside has to know: what goes on, and that the words may be for that after all.
    fn brief(&self, text: &str) -> String {
        let (running, command, steps, ended) = self.get(|s| (s.running, s.command.clone(), quoted(&s.steps), s.history.first().map(|h| (h["command"].clone(), h["result"].clone()))));
        if !running {
            return ended.map_or(String::new(), |(command, result)| format!("The task before this is over: {command}, with the result {result}."));
        }
        let at = match self.theirs.aside() { 0 => self.eyes.front(), at => at };
        let (title, progress) = (self.eyes.title(at), self.agent.progress());
        let steps = if steps.is_empty() { "none yet".into() } else { list(&steps[steps.len().saturating_sub(8)..]) };
        let window = if title.is_empty() { String::new() } else { format!(" It works in the window {}.", py::repr(py::head(&title, 80))) };
        let progress = if progress.is_empty() { String::new() } else { format!(" How far it is, as it noted itself: {}.", py::repr(&progress)) };
        // a question is never handed to the task, where nobody would answer it
        let pass = if stands_alone(text, &command) { "They are for you and not for that task, so deal with them yourself." } else { "Only when the words do change, correct or add to that task, reply with nothing but {\"a\":\"pass\"}, or {\"a\":\"pass\",\"now\":true} when it has to go another way at once." };
        format!("You are doing two things at once. The first is this task, which goes on by itself while you deal with the new words: {}. Its last steps: {steps}.{progress}{window} \
The new words are most likely something else: answer them in one short say, or do them at once in as few steps as they take. Do nothing for the task, and click and type nothing in its window. Drawing marks on it is fine. If they ask what you are doing or how far it is, tell them from the steps above. \
{pass}", py::repr(py::head(&command, 600)))
    }

    /// Deals with words that are not for the running task. False: they are.
    pub(crate) fn goes_beside(&self, text: &str) -> bool {
        self.beside(text, self.whose(text))
    }
    pub(crate) fn beside(&self, text: &str, whose: Whose) -> bool {
        if whose == Whose::Task {
            return false;
        }
        let Some((id, mind)) = self.lane_for(whose) else { return false };
        let how = (self.agent.named(), self.agent.by_name(), self.agent.again(), self.agent.mended());
        self.agent.set_again(""); // how it was heard is true of these words, and not of the task
        self.agent.set_mended("");
        let (now, mut joins, mut before, mut waits) = (self.now(), false, String::new(), false);
        self.until(EVER, || self.set(|s| {
            let Some(l) = s.lane(id) else { return true };
            if l.ending {
                return false;
            }
            joins = l.busy && whose != Whose::New;
            waits = l.busy && !joins;
            if waits {
                l.next.push((text.into(), how.clone()));
            } else if joins {
                l.handing += 1;
                before = l.command.clone();
                l.command = format!("{before} {text}");
            } else {
                (l.busy, l.command, l.began) = (true, text.into(), now);
                l.steps.clear();
            }
            true
        }));
        if self.closed() {
            return true;
        }
        if joins {
            if self.get(|s| s.asking) || interrupts(text, &before) { mind.steer(text) } else { mind.hear(text, true) }
            self.set(|s| if let Some(l) = s.lane(id) { l.handing -= 1 });
            self.show_over(id, "working", text, "", 0.0, &[("kind", json!("you"))]);
            self.clock.ring();
            return true;
        }
        self.show_over(id, "working", text, "", 0.0, &[]);
        if waits {
            return true;
        }
        let view = self.set(|s| s.view.take().filter(|_| now - s.view_at < 1.0));
        self.begins_beside(id, mind, text.to_string(), how, view.map(Arc::unwrap_or_clone));
        true
    }
    fn begins_beside(&self, id: u64, mind: Arc<dyn Mind>, text: String, how: Heard, view: Option<View>) {
        mind.set_named(how.0);
        mind.set_by_name(how.1);
        mind.set_again(&how.2);
        mind.set_mended(&how.3);
        self.go("beside", move |c| c.works_beside(id, &mind, text, view));
    }
    /// A head start on words that are not over yet.
    pub(crate) fn guess_beside(&self, rest: &str, view: &View, early: bool) {
        let whose = self.whose(rest);
        let Some((id, mind)) = Some(whose).filter(|w| *w != Whose::Task).and_then(|w| self.lane_for(w)) else { return };
        if self.get(|s| s.lanes.iter().any(|l| l.id == id && l.busy)) {
            return;
        }
        self.gets_ready(&mind, rest);
        mind.guess(rest, view, early);
    }
    fn gets_ready(&self, mind: &Arc<dyn Mind>, text: &str) {
        mind.set_brief(&self.brief(text));
        mind.set_ink(self.agent.ink());
        if mind.recent().is_empty() {
            mind.set_recent(self.agent.recent());
        }
    }

    fn works_beside(&self, id: u64, mind: &Arc<dyn Mind>, mut text: String, mut view: Option<View>) {
        self.gets_ready(mind, &text);
        let ink = mind.ink();
        let ended = loop {
            match catch_unwind(AssertUnwindSafe(|| mind.run(&text, view.take()))).unwrap_or_else(|_| Err(Fault::Failed("Something went wrong".into()))) {
                Ok(result) => {
                    self.until(EVER, || self.set(|s| s.lane(id).is_none_or(|l| {
                        l.ending = l.handing == 0;
                        l.ending
                    })));
                    let late = mind.take_steers();
                    if late.is_empty() || self.closed() {
                        break Ok(result);
                    }
                    self.set(|s| if let Some(l) = s.lane(id) { l.ending = false });
                    text = late.join(" ");
                }
                Err(e) => break Err(e),
            }
        };
        // all it has to tell, before it begins with something else
        let (drawn, passed, card, sent, refused) = (mind.ink(), mind.passed(), mind.card(), mind.sent(), mind.refused());
        let now = self.now();
        let (command, steps, began, next) = self.set(|s| s.lane(id).map_or_else(Default::default, |l| {
            let was = (std::mem::take(&mut l.command), std::mem::take(&mut l.steps), l.began);
            let next = (!l.next.is_empty()).then(|| l.next.remove(0));
            (l.busy, l.ending, l.used) = (next.is_some(), false, now);
            // "no, the other one" may still be about this
            (l.command, l.began) = next.as_ref().map_or_else(|| (was.0.clone(), was.2), |n| (n.0.clone(), now));
            (was.0, was.1, was.2, next)
        }));
        if self.closed() {
            return;
        }
        if let Some((text, how)) = next {
            self.begins_beside(id, mind.clone(), text, how, None);
        }
        if drawn != ink {
            self.agent.set_ink(drawn); // "take that away" may be said to the task's own conversation
        }
        if let Some(at_once) = passed {
            self.set(|s| s.over.take_if(|o| o.lane == id));
            self.agent.set_named(true);
            return self.to_task(&command, false, true, at_once);
        }
        let (result, status) = match ended {
            Ok(Some(result)) => (result, "done"),
            Ok(None) => return self.over_with(id), // it was said to somebody else
            Err(Fault::Stopped) => ("Stopped".into(), "stopped"),
            Err(e) => (Some(py::head(&e.to_string(), 300)).filter(|e| !e.is_empty()).unwrap_or("Something went wrong").to_string(), "error"),
        };
        let secs = now - began;
        if status != "stopped" {
            let did = quoted(&steps);
            let how = if result != "Done" { format!("You answered {}", py::repr(&result)) } else if did.is_empty() { "It is done".into() } else { format!("You did it: {}", list(&did[did.len().saturating_sub(8)..])) };
            self.agent.heard_beside(&format!("While you were at work on something else, they said {}. {how}", py::repr(&command)));
        }
        if status == "done" && steps.len() < 3 && sent {
            return self.over_with(id); // the research itself is what they get
        }
        self.set(|s| s.keep_entry(json!({"at": began, "command": command, "steps": steps[steps.len().saturating_sub(STEPS)..], "result": result, "status": status, "secs": tenth(secs)})));
        self.write_history();
        self.send(self.history_event());
        if status == "done" { self.worked_in(&command) }
        self.memory.note(&command, &result, status, &steps);
        if status == "stopped" {
            return if refused { self.show_over(id, "stopped", "Not done", "", 2.5, &[]) } else { self.over_with(id) };
        }
        if !self.has_the_floor(false, false, card.is_none(), &result) {
            return;
        }
        let question = status == "done" && persona::awaits(&result);
        let now = self.now();
        self.set(|s| (s.ended_at, s.question, s.window_until) = (now, question, now + s.linger + if question { AFTER_QUESTION } else { AFTER_TASK }));
        if status == "error" {
            self.show_over(id, "error", &result, "", 8.0, &[]);
        } else if let Some(card) = card {
            self.keep(Some((&result, card.clone())));
            self.show_over(id, "say", &result, "", 20.0, &[("card", card)]);
        } else if result == "Done" {
            self.show_over(id, "done", "Done", "", 1.4, &[]);
        } else {
            self.show_over(id, "say", &result, "", if question { 15.0 } else { (result.chars().count() as f64 * 0.07).clamp(4.0, 15.0) }, &[]);
        }
    }
    /// Nothing of it stays on show.
    fn over_with(&self, id: u64) {
        self.set(|s| s.over.take_if(|o| o.lane == id));
        if !self.get(State::speaks) {
            self.front();
        }
    }
    pub fn side_step(&self, id: u64, text: &str, kind: &str) {
        if kind == "wait" {
            return;
        }
        let now = self.now();
        let shows = self.set(|s| {
            let (free, task_at, running) = (s.over.as_ref().is_none_or(|o| o.until == EVER) && now >= s.read_until, s.task_at, s.running);
            let Some(l) = s.lane(id) else { return false };
            l.steps.push(json!({"text": text, "kind": kind, "t": tenth(now - l.began)}));
            free && (l.began >= task_at || !running) // what they asked for last is in front
        });
        if shows && kind != "say" {
            self.show_over(id, "working", text, "", 0.0, &[("kind", json!(kind))]);
        }
    }

    // --- what is on show ---------------------------------------------------------
    /// Puts something in front of the running task. hold: seconds, 0 for as long as nothing else comes.
    pub(crate) fn show_over(&self, lane: u64, phase: &str, text: &str, hint: &str, hold: f64, more: More) {
        let now = self.now();
        let mut over = Over {
            lane, phase: phase.into(), text: text.into(), hint: hint.into(), more: more.iter().map(|(k, v)| ((*k).into(), v.clone())).collect(),
            until: if hold > 0.0 { now + hold } else { EVER }, least: if hold > 0.0 { now + reading(text).min(hold) } else { now }, written: false,
        };
        self.set(|s| {
            // two answers at the same moment: this one is on show until it has been read, and then the other one again
            if hold > 0.0 && let Some(old) = s.over.take().filter(|o| ["say", "error"].contains(&&*o.phase) && o.until != EVER && now < o.least && o.text != text) { s.unread.push(old) }
            if !s.unread.is_empty() && hold > 0.0 { over.until = over.least }
            s.read_until = over.least;
            s.over = Some(over);
        });
        self.put_over();
    }
    /// Something to read that is no part of the task. It is in front of it for a while, or simply on show when nothing runs.
    pub(crate) fn note(&self, phase: &str, text: &str, hint: &str, hold: f64, more: More) {
        if self.sides.is_some() && self.get(State::at_work) { self.show_over(0, phase, text, hint, hold, more) } else { self.show(phase, text, hint, hold, more) }
    }
    /// Shows it, with what the task does now below it. Their own words come first, and an open question stays: an answer is written into it.
    pub(crate) fn put_over(&self) {
        let now = self.now();
        if let Some(line) = self.set(|s| {
            let o = s.over.clone().filter(|_| s.asking && s.job.is_none())?;
            let line = match o.phase.as_str() {
                "say" | "error" if o.more.iter().all(|m| m.0 == "small") => {
                    s.ask_until = s.ask_until.max(now + TO_ALLOW);
                    o.text
                }
                "working" => format!("{} …", o.text),
                _ => String::new(),
            };
            s.noted = !line.is_empty();
            Some(line)
        }) {
            return self.ask_view("", Some(&line));
        }
        let Some((o, below)) = self.get(|s| Some((s.over.clone().filter(|_| !s.speaks() && !s.asking)?, s.below()))) else { return };
        let mut more: Vec<(&str, Value)> = o.more.iter().map(|(k, v)| (k.as_str(), v.clone())).collect();
        if let Some(below) = below {
            more.push(("under", below));
        }
        if self.set(|s| s.over.as_mut().is_some_and(|n| std::mem::replace(&mut n.written, true))) {
            more.push(("written", json!(true))); // it is on show again, and not said again
        }
        self.show(&o.phase, &o.text, &o.hint, if o.until == EVER { 0.0 } else { (o.until - now).max(0.05) }, &more);
    }
    /// What belongs on show when something in front of it is over: what is done beside the task, the task, or nothing.
    pub(crate) fn front(&self) {
        let now = self.now();
        self.set(|s| {
            s.unread.retain(|o| now - o.least < STALE);
            if s.over.is_none() && !s.unread.is_empty() {
                let mut o = s.unread.remove(0);
                o.least = now + reading(&o.text);
                o.until = if s.unread.is_empty() { o.least + 1.0 } else { o.least };
                s.read_until = o.least;
                s.over = Some(o);
            }
        });
        if self.get(|s| s.asking && s.job.is_none()) {
            // the question stays, without what was no part of it
            return if self.set(|s| s.over.is_none() && std::mem::take(&mut s.noted)) { self.ask_view("", Some("")) };
        }
        if self.get(|s| s.over.is_some()) {
            return self.put_over();
        }
        let beside = self.get(|s| s.lanes.iter().filter(|l| l.busy && (l.began >= s.task_at || !s.running)).max_by(|a, b| a.began.total_cmp(&b.began)).map(|l| (l.id, l.command.clone(), l.steps.last().cloned())));
        if let Some((id, command, step)) = beside {
            return match step {
                Some(step) => self.show_over(id, "working", step["text"].as_str().unwrap_or(""), "", 0.0, &[("kind", step["kind"].clone())]),
                None => self.show_over(id, "working", &command, "", 0.0, &[]),
            };
        }
        let task = self.get(|s| s.running.then(|| (s.command.clone(), s.steps.iter().rev().find(|l| l["kind"] != "say").cloned())));
        match task {
            Some((command, Some(step))) => self.show("working", step["text"].as_str().unwrap_or(""), &command, 0.0, &[("kind", step["kind"].clone())]),
            Some((command, None)) => self.show("working", &command, "", 0.0, &[]),
            None => self.idle(),
        }
    }
    /// The end of what was in front. Called by the clock.
    pub(crate) fn over_ends(&self) {
        let now = self.now();
        if self.set(|s| s.over.take_if(|o| now >= o.until)).is_some() && !self.get(State::speaks) {
            self.front();
        }
    }
    /// Results come one after the other: each waits until the one before it has been read, they have finished their sentence and a question is answered.
    /// fits: short enough to be read next to an open question.
    /// for_task: the result of the task itself. small: nothing to read, so it leaves an answer in front of it all its time.
    /// False: a new task has begun meanwhile, and nobody waits for the result of the old one.
    pub(crate) fn has_the_floor(&self, for_task: bool, small: bool, fits: bool, text: &str) -> bool {
        let patience = self.now() + 12.0;
        let me = self.set(|s| {
            s.lane_ids += 1;
            s.turns.push(s.lane_ids);
            s.lane_ids
        });
        loop {
            let (seen, now, mut mine) = (self.clock.rings(), self.now(), false);
            let (at, over) = self.set(|s| {
                let at = if small { s.over.as_ref().map(|o| o.until).filter(|at| *at != EVER).unwrap_or(0.0) } else { 0.0 }.max(s.read_until);
                let over = for_task && s.running;
                mine = !over && s.turns.first() == Some(&me) && now >= at && (fits || !(s.asking && s.job.is_none())) && (!s.speaks() || now >= patience);
                if mine || over {
                    s.turns.retain(|t| *t != me);
                }
                if mine {
                    s.read_until = now + if small { 1.2 } else { reading(text) };
                    if for_task {
                        s.over = None;
                    }
                }
                (at, over)
            });
            if mine || over || self.closed() {
                return mine;
            }
            self.clock.wait(if at > now { at } else if patience > now { patience } else { EVER }, seen);
        }
    }

    // --- the mouse is theirs --------------------------------------------------------
    /// The task goes on in this window without the mouse and the keyboard.
    pub fn stepped_aside(&self, hwnd: isize) {
        // once is enough, however often they take the mouse back
        if !self.set(|s| !std::mem::replace(&mut s.stepped_aside, true) && s.running) {
            return;
        }
        let title = self.eyes.title(hwnd);
        let app = title.rsplit([" - ", " – ", " — "].iter().find(|d| title.contains(**d)).copied().unwrap_or("\0")).next().unwrap_or("").trim().to_string();
        let line = if app.is_empty() { "I’ll go on, the mouse is yours".to_string() } else { format!("I’ll go on in {}, the mouse is yours", py::head(&app, 40)) };
        self.add_step("Goes on without the mouse", "aside");
        if self.sides.is_some() && self.get(|s| s.over.is_none() && !s.speaks() && !s.asking) {
            self.show_over(0, "say", &line, "", 2.6, &[("small", json!(true))]);
        }
    }
    /// Outlines and the like for a step, unless other windows cover the place.
    pub(crate) fn step_cue(&self, hands: &dyn Hands, m: dive_glass::cues::Cue) {
        let at = hands.aside();
        if at != 0 && matches!(m.k.as_str(), "click" | "type" | "key" | "scroll" | "drag" | "hover" | "set" | "ask") && at != self.eyes.front() {
            return;
        }
        self.cue(m);
    }
}
