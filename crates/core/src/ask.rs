//! "May I do this?": asking before a risky step.
use dive_background::Job;
use dive_types::{json, py, re};
use dive_words::intent::{CHANGE, COMMAND};
use dive_words::{halts, judge};
use dive_words::lanes::{asks_model, shows, stands_alone};

use crate::core::{Core, EVER, State, hit};
use crate::hear::after_space;
use crate::side::Whose;

/// seconds they have to allow a risky step, and one with a script to read. After that it counts as no
pub const TO_ALLOW: f64 = 30.0;
pub const TO_READ: f64 = 120.0;
/// seconds an unusual answer is given to be understood
const UNDERSTAND: f64 = 3.5;
/// The hands can be stopped by others than the core, and nobody rings the bell for that. While a question is open, that is looked at this often.
const LOOK: f64 = 0.05;

impl Core {
    /// Ask before a risky step. They can say it in their own words, tap the talk key or click. No answer in time means no.
    pub fn confirm(&self, reason: &str, code: &str) -> bool {
        self.confirm_for(reason, code, None, &|| false) == Some(true)
    }

    /// job: a job in the background asks. Then no answer, or a new command instead of one, is None: it is asked again later.
    pub fn confirm_for(&self, reason: &str, code: &str, job: Option<Job>, over: &dyn Fn() -> bool) -> Option<bool> {
        self.confirm_by(0, reason, code, job, over)
    }
    /// asker: which conversation beside the task asks, 0 for the task itself.
    pub fn confirm_by(&self, asker: u64, reason: &str, code: &str, job: Option<Job>, over: &dyn Fn() -> bool) -> Option<bool> {
        // one question to them at a time
        if !self.until(EVER, || self.set(|s| !std::mem::replace(&mut s.one_question, true))) {
            return job.is_none().then_some(false);
        }
        struct Asked<'a>(&'a Core);
        impl Drop for Asked<'_> {
            fn drop(&mut self) {
                self.0.set(|s| (s.job, s.one_question, s.asking) = (None, false, false));
            }
        }
        let _asked = Asked(self);
        if job.is_some() && self.get(|s| s.running || s.talking) {
            return None;
        }
        let hands = if asker == 0 { self.theirs.clone() } else { self.set(|s| s.lane(asker).map(|l| l.mind.hands())).unwrap_or_else(|| self.theirs.clone()) };
        if job.is_none() && self.get(|s| s.over.is_some()) {
            self.until(self.get(|s| s.read_until), || hands.stopped()); // what they are reading comes first
        }
        self.replies.forget();
        let (now, theirs) = (self.now(), job.is_none());
        self.set(|s| {
            s.job = job;
            s.asker = asker;
            (s.answered, s.weighing) = (None, 0);
            s.about = (reason.into(), code.into());
            s.about_id += 1;
            s.note.clear();
            s.noted = false;
            s.weighed.clear();
            (s.asked_at, s.ask_until, s.asking) = (now, now + if code.is_empty() { TO_ALLOW } else { TO_READ }, true);
        });
        if let Some(ears) = self.ears() {
            ears.set_expecting(true);
            ears.listen(self.get(State::listening));
        }
        // so that unusual answers are not only judged by their words
        self.go("ready to ask", |c| c.agent.ready_to_ask());
        self.ask_view("", None);
        loop {
            let seen = self.clock.rings();
            let now = self.now();
            if self.closed() || self.get(|s| s.answered.is_some() || !s.asking || now >= s.ask_until && !s.talking && s.weighing == 0 || !theirs && s.at_work()) || if theirs { hands.stopped() } else { over() } {
                break;
            }
            self.clock.wait(self.get(|s| if s.ask_until > now { s.ask_until } else { EVER }).min(if theirs { now + LOOK } else { EVER }), seen);
        }
        let (answered, running) = self.set(|s| {
            s.asking = false;
            (s.answered, s.running)
        });
        if let Some(ears) = self.ears() {
            ears.set_expecting(self.expecting());
            ears.listen(self.get(State::listening));
        }
        if theirs {
            if self.sides.is_some() {
                self.front(); // whoever did not ask has gone on meanwhile
            }
            return Some(answered == Some(true));
        }
        if !running {
            self.idle();
        }
        if over() { None } else { answered }
    }

    /// The question as it is shown. note: what to say instead of the hint, None leaves it as it was.
    pub(crate) fn ask_view(&self, heard: &str, note: Option<&str>) {
        let ears = self.ears().is_some();
        let ((reason, code), note, hint) = self.set(|s| {
            if let Some(note) = note {
                s.note = note.into();
            }
            let hint = if s.listening() && ears { "Say yes or no, or what to change".into() } else { format!("Hold {} and say yes or no", s.talk_key()) };
            (s.about.clone(), s.note.clone(), hint)
        });
        let mut c = reason.chars();
        let question: String = c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default();
        let heard = if heard.chars().count() > 72 { format!("… {}", after_space(py::tail(heard, 70))) } else { heard.into() };
        self.show("asking", &question, if note.is_empty() { &hint } else { &note }, 0.0, &[("code", json!(code)), ("heard", json!(heard))]);
    }

    /// Has a model work out what an unusual answer means. Nothing waits here.
    pub(crate) fn weigh(&self, rest: &str) {
        let now = self.now();
        let ((reason, code), command) = self.set(|s| {
            s.weighed.entry(judge::plain(rest)).or_insert(json!(now));
            let command = s.lanes.iter().find(|l| l.id == s.asker).map_or(&s.command, |l| &l.command);
            (s.about.clone(), command.clone())
        });
        self.replies.ask(rest, self.asking(judge::asked(&reason, &code, &command, rest, (self.pc.on_a_call)())));
    }

    /// They said something while Dive was asking.
    pub(crate) fn answered(&self, kind: &str, rest: &str, forced: bool) {
        let now = self.now();
        let (early, sure) = self.get(|s| (s.began < s.asked_at + 0.2 && !forced, s.sure)); // they were talking already, so it is no answer to this
        if self.ends_who_asks(rest) { return }
        match kind {
            "no" => self.set(|s| s.answered = Some(false)),
            "reply" if halts::stops(rest) => self.stop(),
            "yes" | "weak" if !early => {
                if kind == "weak" && !forced && !sure && (self.pc.on_a_call)() {
                    return self.ask_view("", Some("You’re on a call, so say “allow it”"));
                }
                self.set(|s| s.answered = Some(true));
            }
            "later" => {
                self.set(|s| s.ask_until = s.ask_until.max(now + TO_ALLOW));
                self.ask_view("", Some("Take your time"));
            }
            // nobody has to work out what that means
            "reply" if self.talks_beside() && (asks_model(rest) || sure && shows(rest)) => self.goes_apart(rest),
            "reply" if !rest.is_empty() => {
                let about = self.set(|s| {
                    s.weighing += 1;
                    s.about_id
                });
                self.weigh(rest);
                let rest = rest.to_string();
                self.go("weigh", move |c| c.weighed(&rest, about, sure || forced));
            }
            _ => self.ask_view("", None),
        }
    }

    /// The question is the task's or one beside it, and there can be another conversation while it is open.
    fn talks_beside(&self) -> bool {
        self.sides.is_some() && self.get(|s| s.job.is_none())
    }
    /// They said something else than an answer. It is dealt with at once, and the question stays open below it.
    fn goes_apart(&self, rest: &str) {
        let now = self.now();
        self.set(|s| s.ask_until = s.ask_until.max(now + TO_ALLOW));
        self.for_them();
        if !self.at_once(rest) {
            self.beside(rest, Whose::New);
        }
    }

    /// A job asked, and they said something else than yes or no: how to do it differently, which the job has to hear, or a new command.
    /// apart: it is certain that it has nothing to do with the job. The job asks again later.
    pub fn instead(&self, rest: &str, apart: bool) {
        let quick = self.agent.fast_actions(rest, None).is_some_and(|q| !q.is_empty());
        if apart || quick || COMMAND.is_match(rest) && !hit(re!(r"(?i)\b(?:it|that|this|them|those|instead)\b"), rest) {
            self.for_them();
            self.agent.set_mended("");
            self.set(|s| s.asking = false);
            return self.submit_as(rest, false, true, true);
        }
        let (job, about) = self.get(|s| (s.job.as_ref().map(|j| j.id.clone()), s.about.0.clone()));
        if let Some(job) = job {
            self.quiet.work.add(&job, &format!("About what you wanted to do just now ({about}): not like that. {rest}"), Some("")); // a no opens no place
        }
        self.set(|s| s.answered = Some(false));
    }
    fn for_them(&self) {
        self.agent.set_named(true);
        self.agent.set_by_name(true);
        self.agent.set_again("");
    }

    fn weighed(&self, rest: &str, about: u64, sure: bool) {
        struct Done<'a>(&'a Core);
        impl Drop for Done<'_> {
            fn drop(&mut self) {
                self.0.set(|s| s.weighing = s.weighing.saturating_sub(1));
            }
        }
        let _done = Done(self);
        let asked = self.get(|s| s.weighed.get(&judge::plain(rest)).and_then(|t| t.as_f64())).unwrap_or(0.0);
        self.until(asked + UNDERSTAND, || !self.replies.busy(rest));
        let got = self.replies.answer(rest, 0.0);
        if self.get(|s| !s.asking || s.about_id != about || s.answered.is_some()) {
            return;
        }
        // no answer from the model: a question that Dive was asked is better answered than left
        let got = got.or_else(|| (sure && self.talks_beside() && stands_alone(rest, "")).then(|| ("apart".into(), String::new())));
        let (meant, words) = got.unwrap_or_else(|| (if CHANGE.is_match(rest) || COMMAND.is_match(rest) { "change" } else { "other" }.into(), String::new()));
        match meant.as_str() {
            "yes" | "no" => self.set(|s| s.answered = Some(meant == "yes")),
            "apart" if self.talks_beside() => self.goes_apart(rest),
            "change" | "apart" if self.get(|s| s.job.is_some()) => self.instead(rest, meant == "apart"),
            "change" => {
                self.for_them();
                self.submit_as(rest, false, true, true);
            }
            "answer" => {
                let now = self.now();
                self.set(|s| s.ask_until = s.ask_until.max(now + TO_ALLOW));
                self.ask_view("", (!words.is_empty()).then_some(&words));
            }
            _ => self.ask_view("", None),
        }
    }
}
