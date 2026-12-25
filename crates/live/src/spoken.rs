//! Tasks said by voices instead of written down: recordings with the noise of a room go through the real ears of Dive into the core, at the pace of a microphone.
//! The folder has, for each task, `<id>-0.wav` and so on for what is said, and `<id>-room.wav` for what the room sounds like all the time. 16 kHz, mono.
//! No microphone is opened and nothing is played aloud.
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::{Arc, Weak};

use dive_core::{Core, Hearing};
use dive_ears::{Calls, Ears};
use dive_types::{Result, now};
use parking_lot::Mutex;

use crate::listening::wave;
use crate::pretend::nap;
use crate::session::Scene;

const BLOCK: usize = 512;
const RATE: f64 = 16000.0;

#[derive(Default)]
struct Room {
    /// the sound of the room, over and over
    bed: Vec<f32>,
    at: usize,
    /// what somebody is saying
    voice: VecDeque<f32>,
}
pub struct Spoken {
    ears: Ears,
    core: Arc<Mutex<Weak<Core>>>,
    room: Arc<Mutex<Room>>,
    heard: Arc<Mutex<Vec<(f64, String)>>>,
    over: Arc<AtomicBool>,
}
impl Spoken {
    /// Loads the speech models, so one is enough for many tasks.
    pub fn new() -> Result<Arc<Self>> {
        let core: Arc<Mutex<Weak<Core>>> = Arc::default();
        let heard: Arc<Mutex<Vec<(f64, String)>>> = Arc::default();
        macro_rules! back {
            (|$c:ident $(, $a:ident)*| $go:expr, $none:expr) => {{
                let core = core.clone();
                Box::new(move |$($a),*| { let c = core.lock().upgrade(); c.map_or($none, |$c| $go) })
            }};
        }
        let (into, to) = (heard.clone(), core.clone());
        let ears = Ears::new(None, Calls {
            on_partial: back!(|c, text, forced| c.on_partial(text, forced), ()),
            on_heard: Box::new(move |text, forced| {
                into.lock().push((now(), text.into()));
                let c = to.lock().upgrade();
                if let Some(c) = c { c.on_heard(text, forced) }
            }),
            on_level: back!(|c, level| c.on_level(level), ()),
            on_mic: Box::new(|_| ()),
            on_pause: back!(|c, text, forced| c.on_pause(text, forced), None),
            on_early: back!(|c, text, forced| c.on_early(text, forced), ()),
            hints: back!(|c| c.names(), vec![]),
            name: Box::new(dive_words::wake::says),
            worth: back!(|c, text, forced| c.worth(text, forced), false),
        })?;
        let me = Arc::new(Self { ears, core, room: Arc::default(), heard, over: Arc::default() });
        let (weak, room, over) = (Arc::downgrade(&me), me.room.clone(), me.over.clone());
        std::thread::spawn(move || {
            let mut next = now();
            while !over.load(SeqCst) {
                next += BLOCK as f64 / RATE;
                nap(next - now());
                let Some(me) = weak.upgrade() else { break };
                let mut r = room.lock();
                if r.bed.is_empty() { continue }
                let block: Vec<f32> = (0..BLOCK).map(|_| {
                    r.at = (r.at + 1) % r.bed.len();
                    (r.bed[r.at] + r.voice.pop_front().unwrap_or(0.0)).clamp(-1.0, 1.0)
                }).collect();
                drop(r);
                me.ears.play(block);
            }
        });
        Ok(me)
    }
    /// From now on it listens for this scene, in that room.
    pub fn enter(&self, scene: &Scene, room: &Path) {
        *self.core.lock() = Arc::downgrade(&scene.core);
        self.heard.lock().clear();
        self.ears.begin_anew(); // who sat in the last room says nothing about this one
        // $DIVE_TURN: another part of the noise goes with the words, as in hearing.rs
        let turn: usize = std::env::var("DIVE_TURN").ok().and_then(|t| t.parse().ok()).unwrap_or(0);
        let bed = wave(room);
        let at = turn * 7_777 * 16 % bed.len().max(1);
        *self.room.lock() = Room { bed, at, ..Room::default() };
        nap(1.5); // it has been listening to the room before they speak
    }
    /// Nobody is there any more.
    pub fn leave(&self) {
        *self.core.lock() = Weak::new();
        self.room.lock().bed.clear();
    }
    /// Says it, and returns when the last word was over and what Dive took down. Until Dive does something about it, or it is clear that it will not: about the end of it, when
    /// it was cut in two.
    pub fn say(&self, scene: &Scene, voice: &Path) -> (f64, String) {
        let sound = wave(voice);
        let last = sound.iter().rposition(|s| s.abs() > 0.004).unwrap_or(sound.len());
        let (seen, before) = (scene.history_len(), self.heard.lock().len());
        let at = now() + last as f64 / RATE;
        self.room.lock().voice.extend(sound);
        while now() < at + 7.0 {
            nap(0.02);
            if now() > at && self.heard.lock()[before..].last().is_some_and(|h| h.0 > at - 0.2) && (scene.busy() || scene.history_len() > seen) { break }
        }
        (at, self.heard.lock()[before..].iter().map(|h| h.1.as_str()).collect::<Vec<_>>().join(" / "))
    }
}
impl Drop for Spoken {
    fn drop(&mut self) { self.over.store(true, SeqCst) }
}
impl Hearing for Spoken {
    fn listen(&self, _: bool) {} // the microphone of this PC stays closed
    fn hold(&self, _: bool) {}
    fn set_mic(&self, _: Option<String>) {}
    fn set_expecting(&self, on: bool) { self.ears.set_expecting(on) }
    fn other(&self) -> String { self.ears.other() }
    fn others(&self) -> Vec<String> { self.ears.others() }
    fn done(&self) -> f64 { self.ears.done() }
    fn doubtful(&self) -> bool { self.ears.doubtful() }
    fn speaker(&self) -> dive_ears::voice::Speaker { self.ears.speaker() }
    fn learn(&self) { self.ears.learn() }
    fn called(&self) { self.ears.called() }
    fn perhaps_called(&self) { self.ears.perhaps_called() }
    fn did_call(&self) { self.ears.did_call() }
    fn keep_voice(&self, file: Option<PathBuf>) { self.ears.keep_voice(file) }
    fn knows(&self, word: &str) -> bool { self.ears.known.contains(word) }
}
