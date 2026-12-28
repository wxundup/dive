//! How long each command took and where the time went, for finding out what was slow. Only numbers are kept, never what was said or done.
use crate::{core::AFTER_NAME, files::write_json};
use dive_types::{Value, json};
use parking_lot::Mutex;
use std::path::PathBuf;

const KEEPS: usize = 400;

#[derive(Clone, Default)]
struct Sentence {
    /// when the voice ended, and how much sound was still waiting then
    spoke: f64,
    behind: f64,
    early: f64,
    ahead: f64,
    pause: f64,
    heard: f64,
    named: bool,
    key: bool,
}
#[derive(Default)]
struct Now {
    ear: Sentence,
    /// when they last said the name, until something is done for it
    called: f64,
    /// with when it began, whether the screen was locked then, and its steps
    task: Option<(Sentence, f64, bool, Vec<f64>)>,
}
pub struct Times {
    at: PathBuf,
    now: Mutex<Now>,
}
impl Times {
    pub fn new(at: PathBuf) -> Self { Self { at, now: Mutex::default() } }
    fn ear(&self, spoke: (f64, f64), f: impl FnOnce(&mut Sentence)) {
        let mut n = self.now.lock();
        if n.ear.heard > 0.0 { n.ear = Sentence::default() } // another sentence
        (n.ear.spoke, n.ear.behind) = spoke;
        f(&mut n.ear);
    }
    /// The words are there as they were first heard.
    pub fn early(&self, now: f64, spoke: (f64, f64)) { self.ear(spoke, |e| e.early = now) }
    /// It is certain whether the name is in them.
    pub fn pause(&self, now: f64, spoke: (f64, f64)) { self.ear(spoke, |e| e.pause = now) }
    /// The sentence is over. since: when it began. called: the name is in it. It may also have come just before, alone or with a loose end. key: they held the key.
    pub fn heard(&self, now: f64, spoke: (f64, f64), since: f64, called: bool, key: bool) {
        self.ear(spoke, |e| (e.heard, e.key) = (now, key));
        let mut n = self.now.lock();
        if called { n.called = now }
        n.ear.named = since - n.called < AFTER_NAME;
    }
    /// An app came to the front before that.
    pub fn ahead(&self, now: f64) { self.now.lock().ear.ahead = now }
    pub fn begins(&self, now: f64, locked: bool) {
        let mut n = self.now.lock();
        let ear = Some(n.ear.clone()).filter(|e| now - e.heard < 5.0).unwrap_or_default(); // or it was typed
        n.called = 0.0;
        n.task = Some((ear, now, locked, vec![]));
    }
    pub fn step(&self, now: f64) { if let Some(t) = &mut self.now.lock().task { t.3.push(now) } }
    pub fn ends(&self, now: f64, well: bool, level: &str) {
        let Some((ear, began, locked, steps)) = self.now.lock().task.take() else { return };
        // in milliseconds, from the end of their voice, or from the moment it was typed
        let from = if ear.spoke > 0.0 { ear.spoke } else if ear.heard > 0.0 { ear.heard } else { began };
        let ms = |at: f64| if at > 0.0 { json!(((at - from) * 1000.0).round() as i64) } else { Value::Null };
        let row = json!({
            "at": began.round() as i64, "spoken": ear.heard > 0.0, "behind": (ear.behind * 1000.0).round() as i64, "early": ms(ear.early), "ahead": ms(ear.ahead), "pause": ms(ear.pause), "heard": ms(ear.heard),
            "began": ms(began), "steps": steps.iter().take(60).map(|s| ms(*s)).collect::<Vec<_>>(), "done": ms(now), "well": well, "level": level,
            "named": ear.named, "key": ear.key, "locked": locked,
        });
        let mut all: Vec<Value> = std::fs::read(&self.at).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        all.push(row);
        let extra = all.len().saturating_sub(KEEPS);
        all.drain(..extra);
        if let Err(e) = write_json(&self.at, &Value::Array(all)) { eprintln!("the times could not be saved: {e}") }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_command_is_timed_from_the_end_of_the_voice() {
        let at = std::env::temp_dir().join(format!("dive-times-{}.json", std::process::id()));
        let t = Times::new(at.clone());
        t.early(100.2, (100.0, 0.0));
        t.ahead(100.21);
        t.pause(100.3, (100.0, 0.03));
        t.heard(100.32, (100.0, 0.0), 99.0, true, false);
        t.begins(100.33, false);
        t.step(100.35);
        t.ends(100.4, true, "quick");
        t.begins(200.0, true); // typed
        t.step(200.5);
        t.ends(201.0, false, "");
        let all: Vec<Value> = serde_json::from_slice(&std::fs::read(&at).unwrap()).unwrap();
        let _ = std::fs::remove_file(at);
        assert_eq!((&all[0]["early"], &all[0]["ahead"], &all[0]["heard"], &all[0]["steps"], &all[0]["done"]), (&json!(200), &json!(210), &json!(320), &json!([350]), &json!(400)));
        assert_eq!((&all[1]["spoken"], &all[1]["heard"], &all[1]["steps"], &all[1]["done"]), (&json!(false), &Value::Null, &json!([500]), &json!(1000)));
        assert_eq!((&all[0]["named"], &all[0]["locked"], &all[1]["named"], &all[1]["locked"]), (&json!(true), &json!(false), &json!(false), &json!(true)));
    }
}
