//! "Stop", in all its forms: finds out whose work is meant, see dive_words::halts, and ends it at once when it is Dive's own.
use std::panic::{AssertUnwindSafe, catch_unwind};

use dive_words::halts::{self, Ends, Kind, Own, Pick, Scene, Used};
use dive_words::intent::strip_wake;
use dive_words::repair::takes_back;

use crate::core::{Core, State};

/// Dive's own work that is no job and no watch
const FRONT: &str = "front";
const READS: &str = "research";
/// apps to know about at a time
const APPS: usize = 8;
/// seconds in which another "stop" is about what has just stopped
const AGAIN: f64 = 60.0;

impl Core {
    /// What goes on, in Dive and in the apps it has worked with.
    fn scene(&self) -> Scene {
        let now = self.now();
        let mut own: Vec<Own> = self.quiet.work.live().iter().map(|j| Own { id: j.id.clone(), title: format!("{} {}", j.title, j.task), kind: None, began: j.began, front: false }).collect();
        own.extend(self.quiet.watches().iter().map(|w| Own { id: w.id.clone(), title: format!("{} {} {}", w.title, w.condition, w.then), kind: Some(Kind::Watch), began: w.began, front: false }));
        own.extend(self.post.rows(now).iter().map(|r| Own { id: r["id"].as_str().unwrap_or("").into(), title: r["title"].as_str().unwrap_or("").into(), kind: Some(Kind::Watch), began: r["began"].as_f64().unwrap_or(0.0), front: false }));
        let used: Vec<Used> = self.get(|s| s.used.clone()).into_iter().filter(|u| catch_unwind(AssertUnwindSafe(|| !self.eyes.title(u.hwnd).is_empty())).unwrap_or(false)).collect();
        let stopped = self.get(|s| {
            if let Some(r) = s.jobs.last() { own.push(Own { id: READS.into(), title: r.question.clone(), kind: Some(Kind::Search), began: r.at, front: false }) }
            if s.at_work() { own.push(Own { id: FRONT.into(), title: s.command.clone(), kind: None, began: s.started, front: true }) }
            now - s.halted < AGAIN || s.last().is_some_and(|h| h["status"] == "stopped" && now - h["at"].as_f64().unwrap_or(0.0) - h["secs"].as_f64().unwrap_or(0.0) < AGAIN)
        });
        Scene { now, own, used, stopped }
    }
    /// Whose work they want to end. None: they want nothing of the kind.
    pub(crate) fn to_end(&self, text: &str) -> Option<(Ends, Pick)> {
        let ends = halts::read(&strip_wake(text).1)?;
        let pick = halts::pick(&ends, &self.scene());
        Some((ends, pick))
    }
    /// Deals with a wish to end something of Dive's. False: it is about something else, and whoever takes the words knows by now what.
    pub(crate) fn ends(&self, text: &str) -> bool {
        let Some((ends, pick)) = self.to_end(text) else { return false };
        // "cancel that" right after something was done takes that back, and has nothing to do with a job that has been at work for a while
        let (now, said) = (self.now(), strip_wake(text).1);
        let undoes = takes_back(&said) && !dive_types::re!(r"(?i)\b(?:stop|end|kill|quit|halt)\b").is_match(&said).unwrap_or(false);
        let done = self.get(|s| s.last().filter(|h| h["status"] == "done" && h["job"].is_null()).and_then(|h| Some(h["at"].as_f64()? + h["secs"].as_f64().unwrap_or(0.0))).filter(|at| now - at < AGAIN && !s.at_work()));
        let given = |o: &Own| self.quiet.work.live().iter().any(|j| j.id == o.id && !j.by.is_empty()); // by another program, so "that" is not about it
        if undoes && let Some(at) = done && matches!(ends, Ends::It { work: false, all: false, .. }) && !self.scene().own.iter().any(|o| o.began > at && !given(o)) { return false }
        match pick {
            Pick::Own(ids) => {
                // these say it in their own words, and know more ways to
                let waits = |id: &String| self.quiet.watches().iter().any(|w| w.id == *id) || self.post.rows(self.now()).iter().any(|r| r["id"] == id.as_str());
                if !matches!(ends, Ends::It { .. }) && ids.iter().all(waits) { return false }
                self.end(&ids);
            }
            Pick::Ears => self.fall_asleep(),
            Pick::Nothing => self.say(&self.nothing(matches!(ends, Ends::It { behind: true, .. })), 0.0),
            Pick::Quiet => self.idle(),
            Pick::App(used) => {
                self.set(|s| s.used.retain(|u| *u != used)); // said again, it is about something else
                self.agent.push_aside(&halts::tells(&used));
                return false;
            }
            Pick::Else => {
                if matches!(ends, Ends::It { loose: false, .. }) && !undoes {
                    self.agent.push_aside("nothing of yours is running, so these words can only be about something that plainly goes on in front of them, such as a video or a recording. What an assistant or a terminal works on is never meant. If there is no such thing, say in a few words that nothing of yours is running, and press nothing");
                }
                return false;
            }
        }
        true
    }
    fn end(&self, ids: &[String]) {
        let title = |id: &String| self.quiet.work.live().iter().find(|j| j.id == *id).map(|j| j.title.clone()).or_else(|| self.quiet.watches().iter().find(|w| w.id == *id).map(|w| w.title.clone()))
            .or_else(|| self.get(|s| s.jobs.last().filter(|_| id == READS).map(|r| r.question.clone())));
        let names: Vec<String> = ids.iter().filter_map(title).collect();
        for id in ids {
            match id.as_str() {
                FRONT => self.stop(),
                READS => self.stop_research(),
                id => self.quiet.stop(id),
            }
        }
        let now = self.now();
        self.set(|s| s.halted = now);
        match &names[..] {
            _ if ids.len() > 1 => self.say(&format!("Stopped all {}", ids.len()), 0.0),
            [one] => self.say(&format!("Stopped “{one}”"), 0.0),
            _ => {} // the task in front shows it itself
        }
    }
    /// Everything of Dive's, for the button in the menu.
    pub fn stop_all(&self) {
        let ids: Vec<String> = self.scene().own.into_iter().map(|o| o.id).collect();
        if !ids.is_empty() { self.end(&ids) }
    }
    fn nothing(&self, behind: bool) -> String {
        let front = self.eyes.front();
        let there = catch_unwind(AssertUnwindSafe(|| halts::app_does(&self.eyes.process(front), &self.eyes.title(front)))).unwrap_or(None);
        let line = if behind { "Nothing of mine is running in the background" } else { "Nothing of mine is running" };
        if there == Some(Kind::Write) { format!("{line}. For the one in front of you, say “stop the thread”") } else { line.into() }
    }
    /// A job asks whether it may, and they say "stop": that is more than a no to this one step.
    pub(crate) fn ends_who_asks(&self, text: &str) -> bool {
        let text = strip_wake(text).1;
        if !matches!(halts::read(&text), Some(Ends::It { .. })) || text.trim_matches(|c: char| !c.is_alphanumeric()).eq_ignore_ascii_case("cancel") { return false }
        let Some((id, title)) = self.get(|s| s.job.as_ref().map(|j| (j.id.clone(), j.title.clone()))) else { return false };
        let now = self.now();
        self.set(|s| (s.answered, s.halted) = (Some(false), now));
        self.quiet.stop(&id);
        self.say(&format!("Stopped “{title}”"), 0.0);
        true
    }
    /// Keeps in mind which app a command was done in, when something goes on there from then on.
    pub(crate) fn worked_in(&self, command: &str) {
        if halts::read(command).is_some() { return }
        let left = self.theirs.left();
        let hwnd = if left != 0 { left } else { self.eyes.front() };
        let Ok((process, title)) = catch_unwind(AssertUnwindSafe(|| (self.eyes.process(hwnd), self.eyes.title(hwnd)))) else { return };
        if title.is_empty() { return }
        let there = halts::app_does(&process, &title);
        let Some(kind) = there.filter(|k| *k == Kind::Write).or_else(|| halts::begins(command)).or(there) else { return };
        let name = process.trim_end_matches(".exe");
        let app = if title.to_lowercase().contains(&name.to_lowercase()) { title } else { format!("{name} ({title})") };
        let at = self.now();
        self.set(|s| {
            s.used.retain(|u| u.hwnd != hwnd || u.kind != kind);
            s.used.push(Used { hwnd, app: dive_types::py::head(&app, 120).into(), kind, said: dive_types::py::head(command, 200).into(), at });
            s.used.drain(..s.used.len().saturating_sub(APPS));
        });
        self.agent.set_used(&self.get(|s| s.used.clone()));
    }
    #[doc(hidden)]
    pub fn used(&self) -> Vec<Used> { self.get(|s: &State| s.used.clone()) }
}
