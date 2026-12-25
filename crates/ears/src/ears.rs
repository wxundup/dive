//! Listens all the time, on this PC. Audio is never stored and never sent anywhere.
//!
//! A tiny voice detector watches the microphone. Speech recognition only runs while someone is talking.
//! Three NVIDIA models share the work. Nemotron streams the words while they are spoken. At every pause, two versions of Parakeet, which make about
//! half as many mistakes, hear the whole sentence again. They slip up in different places, so together they do better than either: see settle().
//! They are given the names on the screen as hints.
//!
//! A slow PC falls behind with that, by eight seconds on an old laptop. There a small Parakeet hears the sentence at its pauses, and the big models stay closed: see light.
//!
//! Three things tell when a sentence is over: the voice itself (turn.rs), the words so far (intent::silence_needed), and how loud their own words
//! were. A video, a game or somebody across the room is quieter than that, so it neither keeps the sentence open nor gets into it.
use std::collections::{HashSet, VecDeque};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::thread;
use std::time::{Duration, Instant};

use dive_types::{Fault, Result, failed, now, re};
use dive_words::intent::{OVER, silence_needed};
use dive_words::wake::like;
use parking_lot::{Condvar, Mutex};
use sherpa_onnx::{OfflineRecognizer, OnlineRecognizer, OnlineStream, SileroVadModelConfig, VadModelConfig, VoiceActivityDetector};

use crate::turn::Turn;
use crate::voice::{self, Mine, Print, Voice, Speaker};
use crate::{mic, speech, turn};

/// how strongly names on the screen are preferred over words that sound like them
pub const HINT: f32 = 2.5;
pub const MAX_HINTS: usize = 150;
/// seconds; at a pause after this much, the words so far are settled, so a long sentence does not get slower
pub const SEGMENT: usize = 8;
pub const RATE: usize = 16000;
/// 32 ms
pub const BLOCK: usize = 512;
/// quiet the detector itself waits for
const VAD_HANGOVER: f64 = 0.1;
/// quiet after which the words so far are read out, before it is certain that the sentence is over
const PAUSE: f64 = 0.16;
/// samples of silence that push the last word out of the streaming model
const FLUSH: usize = RATE * 7 / 10;
/// seconds of one sentence, whatever else is heard
const LONGEST: f64 = 30.0;
const STEP: f64 = BLOCK as f64 / RATE as f64;
/// quiet after which a voice that did not sound finished is judged once more: with more silence behind it, that is easier to tell
const AGAIN: f64 = 0.32;
/// how finished a voice has to sound to need no second look
const SURE: f64 = 0.85;
/// Somebody else goes on: for that many blocks the voice was that many decibels quieter than the words before. People do get this quiet inside a
/// sentence, so it only counts when they sounded finished before it, and everything is put back when they get louder again. Set with 26 real voices.
const QUIETER: [(usize, f64); 4] = [(16, 14.0), (25, 10.0), (38, 8.0), (62, 4.0)];
/// decibels: a voice this much louder than the talk before it is a new one, near the microphone
const LOUDER: f64 = 8.0;
/// decibels below their words: not a voice, whatever the detector says
const SILENT: f64 = 28.0;
/// seconds a quieter voice may still be theirs, when they did not sound finished
const HOLDS: f64 = 1.8;
/// seconds in which a voice brings no new word: music, a crowd, a hum
const NO_WORDS: f64 = 1.4;
/// `another` when no loudness tells it, only that no words came
const NOT_WORDS: f64 = 99.0;
/// seconds without a voice after which the memory the models worked in goes back to Windows, and later their weights too
const TIDY: f64 = 20.0;
/// How much of a second the streaming model may take for a second of sound. The careful models need their share too, and the judge of the voice.
const SLOW: f64 = 0.5;
/// seconds between two looks whether a slow PC is faster by now: the first comes soon, because PCs are busy when they start
const FASTER: (f64, f64) = (60.0, 600.0);
/// seconds without a pause after which a slow PC reads out the words so far, so that no single hearing takes long
const EVERY: usize = 10;
const REST: f64 = 60.0;

/// One block of sound with its loudness, nan without a voice.
type Block = (Arc<[f32]>, f64);

/// The sum as numpy adds it up, so that both versions measure the same loudness.
fn sum(v: &[f32]) -> f32 {
    if v.len() > 128 {
        let half = v.len() / 2 / 8 * 8;
        return sum(&v[..half]) + sum(&v[half..]);
    }
    let (mut r, whole) = ([0f32; 8], v.len() / 8 * 8);
    for c in v[..whole].as_chunks::<8>().0 {
        for (r, x) in r.iter_mut().zip(c) {
            *r += x;
        }
    }
    v[whole..].iter().fold(((r[0] + r[1]) + (r[2] + r[3])) + ((r[4] + r[5]) + (r[6] + r[7])), |a, x| a + x)
}
fn strength(block: &[f32]) -> f32 {
    let squares: Vec<f32> = block.iter().map(|v| v * v).collect();
    (sum(&squares) / block.len() as f32).sqrt()
}
pub fn loudness(block: &[f32]) -> f64 {
    20.0 * (strength(block) + 1e-6).log10() as f64
}
/// How loud somebody speaks: the louder fifth begins here. Blocks without a voice are nan and do not count.
pub fn level(loud: &[f64]) -> f64 {
    let mut v: Vec<f64> = loud.iter().copied().filter(|l| !l.is_nan()).collect();
    if v.is_empty() {
        return -120.0;
    }
    let at = (v.len() - 1) as f64 * 0.8;
    let (i, t) = (at.floor() as usize, at - at.floor());
    let (_, a, above) = v.select_nth_unstable_by(i, f64::total_cmp);
    let (a, b) = (*a, above.iter().copied().reduce(f64::min).unwrap_or(*a));
    if t >= 0.5 { b - (b - a) * (1.0 - t) } else { a + (b - a) * t }
}
pub fn voiced(loud: &[f64]) -> usize {
    loud.iter().filter(|l| !l.is_nan()).count()
}
/// v[-n:]
fn last<T>(v: &[T], n: usize) -> &[T] {
    &v[v.len().saturating_sub(n)..]
}
/// v[:-n]
fn but_last<T>(v: &[T], n: usize) -> &[T] {
    &v[..v.len().saturating_sub(n)]
}
fn words(s: &str) -> usize {
    s.split_whitespace().count()
}
fn silence(samples: usize) -> Vec<f32> {
    vec![0.0; samples]
}

/// (the words to use, the other hearing). Version 3 mishears less, but sometimes leaves out the end of a sentence. Version 2 has it then.
pub fn settle(first: String, second: String) -> (String, String) {
    if (words(&first) as f64) < 0.85 * words(&second) as f64 { (second, first) } else { (first, second) }
}

/// After a long pause in the middle the careful models sometimes stop, while the streaming one has the rest: "Insert after ... the word house".
pub fn stopped_early(better: &str, streamed: &str) -> bool {
    let bare = |s: &str| s.split_whitespace().map(|w| w.trim_matches(|c: char| !c.is_alphanumeric()).to_lowercase()).filter(|w| !w.is_empty()).collect::<Vec<_>>();
    let (b, s) = (bare(better), bare(streamed));
    !b.is_empty() && s.len() > b.len() + 1 && s.starts_with(&b)
}
/// Hints can be so strong that a short sentence becomes names nobody said: "Spotify Spotify" for "show grid". streamed: what the model without
/// hints made of it.
pub fn swamped(better: &str, streamed: &str) -> bool {
    let w: Vec<String> = better.split_whitespace().map(|w| w.trim_matches(|c: char| !c.is_alphanumeric()).to_lowercase()).collect();
    let twice = |n: usize| w.windows(2 * n).any(|w| w[..n] == w[n..] && w[..n].concat().len() > 3);
    twice(1) || twice(2) || twice(3) || (1..=6).contains(&words(streamed)) && like(streamed, better) < 0.5
}

/// Names as the model takes them: separated by slashes, letters only, at most four words each. Everyday words need no hint.
pub fn spell<S: AsRef<str>>(names: &[S], known: &HashSet<String>) -> String {
    let (mut seen, mut out) = (HashSet::new(), Vec::new());
    for name in names {
        let plain = re!(r"[^A-Za-z0-9' ]+").replace_all(name.as_ref(), " ");
        let words: Vec<&str> = plain.split(' ').filter(|w| !w.is_empty()).collect();
        let joined = words.join(" ");
        if words.is_empty() || words.len() > 4 || !(4..=32).contains(&joined.len()) || joined.contains(|c: char| c.is_ascii_digit()) || words.iter().all(|w| known.contains(&w.to_lowercase())) {
            continue;
        }
        if seen.insert(joined.to_lowercase()) {
            out.push(joined);
        }
    }
    out.truncate(MAX_HINTS);
    out.join("/")
}

/// What Dive does with what is heard. All of these are called on the thread that listens, one after the other.
pub struct Calls {
    /// (text, forced): the words so far. Forced: the talk key is held, so they are for Dive.
    pub on_partial: Box<dyn Fn(&str, bool) + Send>,
    /// (text, forced): the whole sentence
    pub on_heard: Box<dyn Fn(&str, bool) + Send>,
    /// 0 to 1
    pub on_level: Box<dyn Fn(f32) + Send>,
    /// a problem, or None when it is gone
    pub on_mic: Box<dyn Fn(Option<&str>) + Send>,
    /// (text, forced): the full words at the first short pause. May return how much quiet ends this sentence.
    pub on_pause: Box<dyn Fn(&str, bool) -> Option<f64> + Send>,
    /// (text, forced): the streamed words at a pause, a moment before the careful ones
    pub on_early: Box<dyn Fn(&str, bool) + Send>,
    /// names worth listening for, asked at each pause
    pub hints: Box<dyn Fn() -> Vec<String> + Send>,
    /// (text, forced): whether these words may be for Dive; other people's talk is not heard twice
    pub worth: Box<dyn Fn(&str, bool) -> bool + Send>,
}
impl Default for Calls {
    fn default() -> Self {
        Self {
            on_partial: Box::new(|_, _| ()),
            on_heard: Box::new(|_, _| ()),
            on_level: Box::new(|_| ()),
            on_mic: Box::new(|_| ()),
            on_pause: Box::new(|_, _| None),
            on_early: Box::new(|_, _| ()),
            hints: Box::new(Vec::new),
            worth: Box::new(|_, _| true),
        }
    }
}

/// What others may read and set while it listens.
#[derive(Default)]
struct Shared {
    held: AtomicBool,
    expecting: AtomicBool,
    done: AtomicU64,
    other: Mutex<String>,
    /// what Dive knows of their voice, and the voice of the words that were heard last with how long it was heard
    mine: Mutex<Mine>,
    last: Mutex<Option<(Print, f64)>>,
    speaker: Mutex<Speaker>,
}
impl Shared {
    fn learn(&self) {
        if let Some((print, secs)) = self.last.lock().take() { self.mine.lock().learn(print, secs) }
    }
}

/// What the core reads and sets while a Listener plays a recording to it, see Listener::side.
pub struct Side(Arc<Shared>);
impl Side {
    pub fn other(&self) -> String {
        self.0.other.lock().clone()
    }
    pub fn done(&self) -> f64 {
        f64::from_bits(self.0.done.load(Relaxed))
    }
    pub fn expect(&self, on: bool) {
        self.0.expecting.store(on, Relaxed);
    }
    pub fn speaker(&self) -> Speaker {
        *self.0.speaker.lock()
    }
    pub fn learn(&self) {
        self.0.learn();
    }
}

/// The streaming model and the two careful ones.
struct Big {
    rec: OnlineRecognizer,
    careful: [OfflineRecognizer; 2],
}
impl Big {
    fn there() -> bool {
        folders().iter().all(|f| f.join(speech::PARTS[0]).exists())
    }
    /// Opens them side by side and lets each hear a second of nothing, so that the first word is not slower than the others.
    fn open() -> Result<Self> {
        let [stream, v3, v2] = folders();
        for folder in [&stream, &v3, &v2] {
            let _ = speech::prepare(folder); // one after the other, because each takes 1.2 GB of memory for 2 s. Only the first time
        }
        let cores = thread::available_parallelism().map_or(4, |n| n.get());
        let threads = (cores / 4).clamp(2, 6) as i32;
        let careful = |folder: &PathBuf| -> Result<OfflineRecognizer> {
            let model = speech::careful(folder, threads, HINT)?;
            hear(&model, &silence(RATE), "");
            Ok(model)
        };
        let (rec, first, second) = thread::scope(|s| {
            let rec = s.spawn(|| -> Result<OnlineRecognizer> {
                let rec = speech::streaming(&stream, 4)?;
                feed(&rec, &mut (Some(rec.create_stream()), String::new()), &silence(RATE));
                Ok(rec)
            });
            let (first, second) = (s.spawn(|| careful(&v3)), s.spawn(|| careful(&v2)));
            (rec.join(), first.join(), second.join())
        });
        Ok(Self { rec: rec.map_err(broke)??, careful: [first.map_err(broke)??, second.map_err(broke)??] })
    }
}
fn broke<T>(_: T) -> Fault {
    Fault::Failed("The speech models did not open".into())
}

/// The models and what the last words were: everything but the microphone. Recordings can be played to it.
pub struct Listener {
    pub calls: Calls,
    shared: Arc<Shared>,
    /// The PC is too slow for three models: the words come at the pauses, from the small one. `adapts`: found out again now and then, because other programs slow it down too.
    light: bool,
    adapts: bool,
    /// seconds the streaming model worked on this sentence, and seconds of sound it got
    worked: (f64, f64),
    /// when to look next whether the PC is faster again
    look: f64,
    /// None on a slow PC, until it turns out to be fast
    big: Option<Big>,
    opening: Option<thread::JoinHandle<Result<Big>>>,
    /// None when it is missing: then there are only the big ones
    small: Option<OfflineRecognizer>,
    turn: Arc<Turn>,
    /// None when its models are missing: then nobody's voice is known
    voice: Option<Voice>,
    /// How finished a voice sounds, 0 to 1. The turn model, unless a test gives the answers.
    pub judge: Arc<dyn Fn(&[f32]) -> f64 + Send + Sync>,
    vad: VoiceActivityDetector,
    pub known: Arc<HashSet<String>>,

    /// the sentence that is being heard, with the words the streaming model has for it
    utt: Option<(Option<OnlineStream>, String)>,
    text: String,
    forced: bool,
    /// seconds since their voice, and of the whole sentence
    quiet: f64,
    long: f64,
    flushed: bool,
    wait: Option<f64>,
    looked: bool,
    /// streamed words, careful words, settled ones, audio after those
    raw: String,
    better: String,
    settled: String,
    since: Vec<Arc<[f32]>>,
    /// how many streamed words the careful ones replace
    replaced: usize,
    /// about half a second, so the first word is never cut off
    ring: VecDeque<Block>,
    ring_size: usize,
    /// the last 8 seconds of this sentence, for Turn
    tail: VecDeque<Arc<[f32]>>,
    /// how loud each block of it was, nan without a voice
    loud: Vec<f64>,
    /// what came after their last word
    after: Vec<Block>,
    /// streamed words and blocks at the last pause
    paused: (usize, usize),
    /// how much quieter the other voice is, 0 without one
    another: f64,
    /// where it got quieter, and how finished they sounded before
    fell: Option<(usize, f64)>,
    /// blocks without a new word
    still: usize,
    stuck: f64,
    /// when the last sentence was over
    ended: f64,
    /// whether the last words were heard a second time
    again: bool,
    /// how finished the voice sounded at the last pause, 0 to 1
    done: f64,
    /// what time it is, in seconds
    now: f64,
    /// when somebody last spoke, and how much was handed back since: 0 nothing, 1 the memory they worked in, 2 the weights as well
    spoke: f64,
    rested: u8,
}

fn folder(name: &str) -> PathBuf {
    dive_types::home().join("models").join(name)
}
/// Where the models are: the streaming one, and the two careful ones.
pub fn folders() -> [PathBuf; 3] {
    ["nemotron-speech-streaming-en-0.6b", "parakeet-tdt-0.6b-v3", "parakeet-tdt-0.6b-v2"].map(folder)
}
/// All that may be mapped.
fn every() -> Vec<PathBuf> {
    folders().into_iter().chain([folder(speech::SMALL)]).collect()
}
pub fn vad_model() -> PathBuf {
    folder("silero_vad.onnx")
}

/// Gives sound to the streaming model. Whether it had enough to work on: only then there can be new words.
fn feed(rec: &OnlineRecognizer, utt: &mut (Option<OnlineStream>, String), sound: &[f32]) -> bool {
    let Some(stream) = &utt.0 else { return false };
    stream.accept_waveform(RATE as i32, sound);
    let ready = rec.is_ready(stream);
    while rec.is_ready(stream) {
        rec.decode(stream);
    }
    if ready && let Some(r) = rec.get_result(stream) {
        utt.1 = r.text.trim().to_string();
    }
    ready
}
fn hear(model: &OfflineRecognizer, sound: &[f32], names: &str) -> String {
    let s = model.create_stream_with_hotwords(names);
    s.accept_waveform(RATE as i32, sound);
    model.decode(&s);
    s.get_result().map(|r| r.text.trim().to_string()).unwrap_or_default()
}

/// Speaker voice that was, before anything is done with the words.
fn tell(voice: Option<&Voice>, sound: &[f32], shared: &Shared) {
    let secs = sound.len() as f64 / RATE as f64;
    let print = voice.and_then(|v| v.print(sound));
    *shared.speaker.lock() = print.as_ref().map_or(Speaker::Unknown, |p| shared.mine.lock().whose(p, secs));
    *shared.last.lock() = print.map(|p| (p, secs));
}

impl Listener {
    pub fn new(calls: Calls) -> Result<Self> {
        Self::with(calls, None)
    }
    /// light: whether to listen like a slow PC. None: as fast as this one is.
    pub fn with(calls: Calls, light: Option<bool>) -> Result<Self> {
        let models = dive_types::home().join("models");
        let only = light.unwrap_or_else(|| speech::marked(&models) || !Big::there());
        if !vad_model().exists() || !turn::model().exists() || !only && !Big::there() || only && !folder(speech::SMALL).join(speech::PARTS[0]).exists() {
            return failed("The speech models are missing. Start Dive again to get them");
        }
        speech::runtime()?;
        let (big, small, turn) = thread::scope(|s| {
            let big = s.spawn(|| (!only).then(Big::open).transpose());
            let small = s.spawn(|| speech::small(&models).ok().inspect(|m| { hear(m, &silence(RATE), ""); }));
            let turn = s.spawn(|| Turn::new(&turn::model()));
            (big.join(), small.join(), turn.join())
        });
        let (big, small, turn) = (big.map_err(broke)??, small.map_err(broke)?, turn.map_err(broke)??);
        let vad = VadModelConfig {
            silero_vad: SileroVadModelConfig {
                model: Some(vad_model().to_string_lossy().into_owned()),
                threshold: 0.5,
                min_silence_duration: VAD_HANGOVER as f32,
                min_speech_duration: 0.1,
                window_size: BLOCK as i32,
                max_speech_duration: LONGEST as f32 + 5.0,
            },
            sample_rate: RATE as i32,
            num_threads: 1,
            provider: Some("cpu".into()),
            ..Default::default()
        };
        let vad = VoiceActivityDetector::create(&vad, 60.0).ok_or(Fault::Failed("The voice detector does not open".into()))?;
        // words common enough to be a single piece
        let known = speech::pieces(&folder(speech::SMALL)).or_else(|_| speech::pieces(&folders()[2]))?.iter().filter_map(|p| p.strip_prefix('▁')).map(str::to_lowercase).collect();
        let (turn, voice) = (Arc::new(turn), Voice::new(&voice::models()).ok());
        let model = turn.clone();
        let mut new = Self {
            judge: Arc::new(move |sound| model.finished(sound).unwrap_or(0.0)),
            calls, shared: Arc::default(), light: only, adapts: light.is_none(), worked: (0.0, 0.0), look: f64::INFINITY, big, opening: None, small, turn, voice, vad, known: Arc::new(known),
            utt: None, text: String::new(), forced: false, quiet: 0.0, long: 0.0, flushed: false, wait: None, looked: false,
            raw: String::new(), better: String::new(), settled: String::new(), since: vec![], replaced: 0,
            ring: VecDeque::new(), ring_size: 16, tail: VecDeque::new(), loud: vec![], after: vec![], paused: (0, 0),
            another: 0.0, fell: None, still: 0, stuck: 0.0, ended: 0.0, again: false, done: 0.0, now: 0.0, spoke: 0.0, rested: 0,
        };
        new.reset(vec![]);
        if new.adapts && !only && new.small.as_ref().is_some_and(|m| speech::pace(m) > speech::PACE.0) { new.light = true }
        Ok(new)
    }

    // --- what others read ----------------------------------------------------
    pub fn side(&self) -> Side {
        Side(self.shared.clone())
    }
    /// How the last words sounded the second time, for the model to compare. Where the two differ, one of them may make more sense.
    pub fn other(&self) -> String {
        self.shared.other.lock().clone()
    }
    pub fn done(&self) -> f64 {
        self.done
    }
    /// The words of the sentence so far.
    pub fn text(&self) -> &str {
        &self.text
    }
    pub fn hold(&self, down: bool) {
        self.shared.held.store(down, Relaxed);
    }
    pub fn expect(&self, on: bool) {
        self.shared.expecting.store(on, Relaxed);
    }
    /// Whether the last words were heard a second time.
    pub fn again(&self) -> bool {
        self.again
    }
    /// Forgets everything it heard, between two recordings.
    pub fn forget(&mut self) {
        self.vad.reset();
        self.reset(vec![]);
        self.shared.other.lock().clear();
        (*self.shared.last.lock(), *self.shared.speaker.lock()) = (None, Speaker::Unknown);
        self.set_done(0.0);
        (self.again, self.ended, self.stuck, self.spoke, self.rested) = (false, 0.0, 0.0, 0.0, 0);
    }

    // --- recognition ---------------------------------------------------------
    pub fn reset(&mut self, keep: Vec<Block>) {
        (self.utt, self.forced, self.quiet, self.long) = (None, false, 0.0, 0.0);
        (self.flushed, self.wait, self.looked, self.replaced) = (false, None, false, 0);
        for s in [&mut self.text, &mut self.raw, &mut self.better, &mut self.settled] {
            s.clear();
        }
        self.since.clear();
        self.ring_size = keep.len().max(16);
        self.ring = keep.into();
        self.tail.clear();
        self.loud.clear();
        self.after.clear();
        self.paused = (0, 0);
        (self.another, self.fell, self.still) = (0.0, None, 0);
    }
    fn set_done(&mut self, done: f64) {
        self.done = done;
        self.shared.done.store(done.to_bits(), Relaxed);
    }
    fn begin(&mut self) {
        self.utt = Some((self.big.as_ref().filter(|_| !self.light).map(|b| b.rec.create_stream()), String::new()));
        self.worked = (0.0, 0.0);
    }
    fn feed(&mut self, sound: &[f32]) {
        let from = Instant::now();
        if let Some(utt) = &mut self.utt && let Some(big) = &self.big && feed(&big.rec, utt, sound) {
            self.raw.clone_from(&utt.1);
        }
        self.worked = (self.worked.0 + from.elapsed().as_secs_f64(), self.worked.1 + sound.len() as f64 / RATE as f64);
    }
    /// Nobody speaks, on a PC that was too slow: whether it still is.
    fn faster(&mut self) {
        if let Some(open) = self.opening.take_if(|o| o.is_finished()) {
            if let Ok(Ok(big)) = open.join() { (self.big, self.light) = (Some(big), false) }
            return;
        }
        if self.look == f64::INFINITY { self.look = self.now + FASTER.0 }
        if self.now < self.look || self.opening.is_some() { return }
        self.look = self.now + FASTER.1;
        let (models, Some(small)) = (dive_types::home().join("models"), &self.small) else { return };
        let pace = speech::pace(small);
        if pace > speech::PACE.0 { return speech::mark(&models, true) }
        if pace > speech::PACE.1 { return }
        if self.big.is_none() && crate::get_models::lacks(&models, speech::free(&models)).is_some() { return }
        speech::mark(&models, false); // what is missing is downloaded at the next start
        if self.big.is_some() { self.light = false } else if Big::there() { self.opening = Some(thread::spawn(Big::open)) }
    }
    /// The words of the sentence so far, from the small model alone.
    fn at_once(&mut self) {
        let (sound, Some(small)) = (self.since.concat(), &self.small) else { return };
        if sound.is_empty() { return }
        let names = spell(&(self.calls.hints)(), &self.known);
        let mut got = hear(small, &sound, &names);
        if !names.is_empty() && swamped(&got, "") {
            got = hear(small, &sound, "");
        }
        self.raw = format!("{} {got}", self.settled).trim().to_string();
    }
    fn stretch(&mut self, blocks: &[Block]) {
        self.loud.extend(blocks.iter().map(|b| b.1));
        self.tail.extend(blocks.iter().map(|b| b.0.clone()));
        let over = self.tail.len().saturating_sub(SEGMENT * RATE / BLOCK);
        self.tail.drain(..over);
    }
    /// The careful words, followed by whatever was streamed since.
    fn words(&self) -> String {
        let more: Vec<&str> = self.raw.split_whitespace().skip(self.replaced).collect();
        let better = if more.is_empty() { self.better.as_str() } else { self.better.trim_end_matches('.') };
        format!("{better} {}", more.join(" ")).trim().to_string()
    }

    /// At a pause: hear it again, better.
    fn improve(&mut self) -> String {
        self.shared.other.lock().clear();
        self.again = false;
        if self.light {
            self.paused = (words(&self.raw), self.loud.len());
            (self.better, self.replaced, self.again) = (self.raw.clone(), self.paused.0, !self.raw.is_empty());
            if self.since.len() * BLOCK > SEGMENT * RATE {
                self.settled = self.better.trim_end_matches('.').to_string();
                self.since.clear();
            }
            return self.words();
        }
        let (count, blocks) = self.paused;
        self.paused = (words(&self.raw), self.loud.len());
        // one word after a pause, such as "Dive". The streaming model often has nothing for those
        let missed = self.paused.0 == count && (4..=30).contains(&voiced(self.loud.get(blocks..).unwrap_or(&[]))) && (!self.raw.is_empty() || self.now - self.ended < 2.5);
        let meant = |me: &Self| (!me.raw.is_empty() || me.shared.expecting.load(Relaxed)) && (me.calls.worth)(&me.words(), me.forced);
        if !self.since.is_empty() && (missed || meant(self)) {
            if !self.raw.is_empty() {
                (self.calls.on_early)(&self.words(), self.forced);
            }
            let sound = self.since.concat();
            let (mut better, other) = self.hear_again(&sound);
            // unless the rest came after the pause and is kept for the next sentence
            if self.after.is_empty() && stopped_early(&better, &self.raw) {
                better.clone_from(&self.raw);
            }
            if !better.is_empty() { // an empty answer means it only heard noise; the streamed words stay
                let other = if other.is_empty() { &self.raw } else { &other };
                *self.shared.other.lock() = format!("{} {other}", self.settled).trim().to_string();
                self.better = format!("{} {better}", self.settled).trim().to_string();
                (self.replaced, self.again) = (words(&self.raw), true);
                if sound.len() > SEGMENT * RATE {
                    self.settled = self.better.trim_end_matches('.').to_string();
                    self.since.clear();
                }
            }
        }
        self.words()
    }
    /// (words, other hearing)
    pub fn hear_again(&self, sound: &[f32]) -> (String, String) {
        let names = spell(&(self.calls.hints)(), &self.known);
        let got = self.both(sound, &names);
        if names.is_empty() || !swamped(&got.0, &self.raw) {
            return got;
        }
        let without = self.both(sound, "");
        if !self.raw.is_empty() && like(&self.raw, &without.0) < like(&self.raw, &got.0) { got } else { without }
    }
    fn both(&self, sound: &[f32], names: &str) -> (String, String) {
        let Some(Big { careful: [first, second], .. }) = &self.big else { return Default::default() };
        let (first, second) = thread::scope(|s| {
            let other = s.spawn(|| hear(second, sound, names));
            (hear(first, sound, names), other.join().unwrap_or_default())
        });
        settle(first, second)
    }

    /// Nobody speaks: hands back what the models do not need now. Doing nothing at all is the rest of it.
    fn rest(&mut self) {
        let quiet = self.now - self.spoke;
        if self.rested == 0 && quiet > TIDY {
            self.rested = 1;
            let _ = self.turn.tidy();
        } else if self.rested == 1 && quiet > REST {
            self.rested = 2;
            speech::rest(&every());
        }
        if self.light && self.adapts && quiet > TIDY { self.faster() }
    }

    fn finish(&mut self) {
        let (mut text, forced) = (std::mem::take(&mut self.text), self.forced);
        let mut keep = vec![];
        if self.flushed { // the next sentence may already have begun
            let first = self.after.iter().position(|b| !b.1.is_nan()).unwrap_or(self.after.len());
            let from = first.min(self.after.len().saturating_sub(4)).saturating_sub(12);
            keep = self.after.split_off(from);
        } else {
            self.feed(&silence(FLUSH));
            if self.light { self.at_once() }
            text = self.improve();
        }
        // a short word that came after the pause, such as the "T" of "press control ... T", is over by now, and no voice would bring it back
        let short = self.shared.expecting.load(Relaxed) && !forced && {
            let word: Vec<f64> = keep.iter().map(|b: &Block| b.1).collect();
            voiced(&word) >= 3 && word.last().is_some_and(|b| b.is_nan()) && level(last(&self.loud, 160)) - level(&word) < 16.0
        };
        if self.adapts && !self.light && self.small.is_some() && self.worked.1 > 1.5 && self.worked.0 > SLOW * self.worked.1 {
            (self.light, self.look) = (true, f64::INFINITY);
            speech::rest(&folders()); // their room is worth more to the others than they are
        }
        self.reset(keep);
        if short {
            self.begin();
            let blocks: Vec<Block> = self.ring.drain(..).collect();
            self.stretch(&blocks);
            self.since.extend(blocks.iter().map(|b| b.0.clone()));
            self.feed(&blocks.iter().flat_map(|b| b.0.iter().copied()).collect::<Vec<_>>());
        }
        if !text.is_empty() {
            self.ended = self.now;
        }
        (self.calls.on_heard)(&text, forced);
    }

    /// Seconds of quiet, or of somebody else, that end this sentence.
    fn needed(&self) -> f64 {
        if let Some(wait) = self.wait {
            return wait;
        }
        let needed = silence_needed(&self.text, Some(self.done));
        // quieter, though the careful models heard no end either: that is how people sound in the middle of a sentence
        if self.another != 0.0 && !OVER.is_match(&self.text) { needed.max(if self.done < 0.95 { HOLDS } else { 1.2 }) } else { needed }
    }

    // --- whose voice is that? ------------------------------------------------
    /// The last seconds up to that many blocks ago, with a little silence behind them.
    fn before(&self, ago: usize) -> Vec<f32> {
        let len = self.tail.len();
        let upto = if ago <= len { len - ago } else { (2 * len).saturating_sub(ago) };
        let mut out = Vec::with_capacity(upto * BLOCK + RATE / 5);
        self.tail.iter().take(upto).for_each(|b| out.extend_from_slice(b));
        out.resize(out.len() + RATE / 5, 0.0);
        out
    }
    /// The last seconds of this sentence, only where somebody speaks.
    fn spoken(&self) -> Vec<f32> {
        let loud = last(&self.loud, self.tail.len());
        self.tail.iter().zip(loud).filter(|b| !b.1.is_nan()).flat_map(|b| b.0.iter().copied()).collect()
    }
    /// How finished they sounded that many blocks ago.
    fn sounded(&self, ago: usize) -> f64 {
        let sound = self.before(ago);
        (self.judge)(&sound)
    }

    /// How many of the last blocks came after their own words, while another voice goes on. 0 when it is still them.
    fn somebody_else(&mut self) -> usize {
        let n = self.loud.len();
        for (blocks, less) in QUIETER {
            let (now, before) = (last(&self.loud, blocks), last(but_last(&self.loud, blocks), 160));
            if voiced(before) < 12 || (voiced(now) as f64) < blocks as f64 / 2.0 || level(before) - level(now) < less {
                continue;
            }
            let (own, other) = (level(before), level(now));
            let from = n.saturating_sub(2 * blocks);
            let at = (from..n - blocks * 3 / 4).rev().find(|i| self.loud[*i] >= own - 6.0).unwrap_or(n - blocks) + 4; // and a soft last sound
            let (fell, sounded) = match self.fell {
                Some(f) if f.0.abs_diff(at) <= 12 => f,
                _ => (at, self.sounded(n - at)),
            };
            self.fell = Some((fell, sounded));
            if sounded < 0.5 && (n - fell) as f64 * STEP < HOLDS {
                return 0;
            }
            self.another = own - other;
            self.set_done(sounded);
            return n - fell;
        }
        self.fell = None;
        let still = self.still as f64 * STEP;
        if still >= NO_WORDS && !self.raw.is_empty() {
            if self.stuck == 0.0 {
                self.stuck = self.sounded(self.still) + 0.001;
            }
            if still >= if silence_needed(&self.words(), None) > 1.0 { 3.0 } else if self.stuck >= 0.5 { NO_WORDS } else { 2.2 } {
                self.another = NOT_WORDS;
                self.set_done(1.0);
                return self.still;
            }
        } else {
            self.stuck = 0.0;
        }
        0
    }
    fn after_loud(&self, n: usize) -> Vec<f64> {
        last(&self.after, n).iter().map(|b| b.1).collect()
    }
    /// A voice after a pause. true: theirs. false: somebody else's. None: too early to tell.
    fn back(&self) -> Option<bool> {
        if voiced(&self.loud) < 12 {
            return Some(true);
        }
        let now = self.after_loud(8);
        let less = level(last(&self.loud, 160)) - level(&now);
        let other = self.another != 0.0;
        let enough = if other { self.another / 2.0 } else if self.done >= SURE { 5.0 } else { 10.0 };
        if less < if voiced(&now) >= 6 { enough } else if other { 0.0 } else { 3.0 } {
            return Some(true);
        }
        if voiced(&self.after_loud(16)) < 12 { None } else { Some(false) } // words often begin softly
    }
    /// A single word after a pause has just ended, too short for back() to tell whose it was: "open Notepad ... Dive".
    fn one_word(&self) -> bool {
        if self.after.len() < 2 || self.after[self.after.len() - 2].1.is_nan() {
            return false;
        }
        let word = self.after_loud(16);
        voiced(&word) >= 4 && level(last(&self.loud, 160)) - level(&word) < if self.done >= SURE { 10.0 } else { 16.0 } // "um" is soft
    }
    /// Somebody near the microphone begins to talk over a video or people further away. What came before was not for Dive, so it is left out.
    fn new_voice(&mut self) -> bool {
        let (now, before) = (last(&self.loud, 12), last(but_last(&self.loud, 12), 160));
        if voiced(before) < 32 || voiced(now) < 9 || level(now) - level(before) < LOUDER {
            return false;
        }
        let over = level(before) + LOUDER / 2.0;
        if !self.raw.is_empty() && (self.calls.worth)(&self.words(), false) { // may be them all along: every word stays, only the measure is new
            let from = self.loud.len() - 12;
            self.loud[..from].fill(f64::NAN);
            return false;
        }
        let recent: Vec<Block> = self.tail.iter().cloned().zip(last(&self.loud, self.tail.len()).iter().copied()).collect();
        let near: Vec<bool> = recent.iter().map(|b| b.1 > over).collect();
        let mut first = near.len().saturating_sub(12);
        while first > 0 && near[first.saturating_sub(12)..first].iter().filter(|n| **n).count() >= 3 { // back to their first word
            first -= 1;
        }
        first += near[first..].iter().position(|n| *n).unwrap_or(0);
        let nothing: Arc<[f32]> = silence(BLOCK).into();
        let mut keep = vec![(nothing, f64::NAN); 3];
        keep.extend_from_slice(&recent[first.saturating_sub(3)..]);
        self.reset(keep);
        true
    }

    /// One 32 ms block. Separate from the microphone so recordings can be tested. now: the time in seconds.
    pub fn process(&mut self, chunk: &[f32], now: f64) {
        self.now = now;
        (self.calls.on_level)((strength(chunk) * 9.0).min(1.0));
        self.vad.accept_waveform(chunk);
        let mut voice = self.vad.detected();
        while !self.vad.is_empty() {
            self.vad.pop();
        }
        let (heard, mut loud) = (voice, if voice { loudness(chunk) } else { f64::NAN });
        let (held, sound): (bool, Arc<[f32]>) = (self.shared.held.load(Relaxed), chunk.into());
        if voice && voiced(&self.loud) >= 6 && loud < level(last(&self.loud, 160)) - SILENT {
            (loud, voice) = (f64::NAN, self.forced); // the detector lags a little behind the end of a word
        }
        let mut blocks = vec![(sound, loud)];
        if held && !self.forced {
            self.forced = true;
            if self.utt.is_none() {
                self.begin();
                self.ring.clear();
            }
        }
        if self.utt.is_none() {
            if self.ring.len() >= self.ring_size {
                self.ring.pop_front();
            }
            self.ring.extend(blocks.drain(..));
            if !voice {
                return self.rest();
            }
            self.begin();
            blocks = self.ring.drain(..).collect();
        }
        (self.spoke, self.rested) = (now, 0);
        self.long += STEP;
        let (mut talking, mut short, mut new) = (Some(voice), false, None);
        if self.flushed {
            self.after.append(&mut blocks);
            talking = if voice && !self.forced { self.back() } else { Some(voice) };
            short = !voice && self.another == 0.0 && self.one_word();
            if talking == Some(true) || short { // they went on: put back the start of the word, or all of it when it was them all along
                let first = self.after.iter().position(|b| !b.1.is_nan()).unwrap_or(0);
                let other = self.another != 0.0;
                blocks = std::mem::take(&mut self.after);
                if !other {
                    blocks.drain(..first.saturating_sub(12));
                } else if !self.again {
                    new = Some(blocks[blocks.len() - 1..].to_vec()); // the streaming model had the others already
                }
                (self.flushed, self.wait, self.looked) = (false, None, false);
                (self.another, self.fell, self.still) = (0.0, None, 0);
            }
        }
        self.quiet = if talking == Some(true) { 0.0 } else if short { VAD_HANGOVER + STEP } else { self.quiet.max(if heard { 0.0 } else { VAD_HANGOVER }) + STEP };
        let mut ended = false;
        if !self.flushed {
            self.stretch(&blocks);
            if !self.forced && self.new_voice() {
                self.begin();
                blocks = self.ring.drain(..).collect();
                new = None;
                self.stretch(&blocks);
            }
            self.since.extend(blocks.iter().map(|b| b.0.clone()));
            let ago = if voice && !self.forced { self.somebody_else() } else { 0 };
            let paused = ago > 0 || !voice && self.quiet >= PAUSE;
            let before = words(&self.raw);
            let nothing = silence(if paused { FLUSH } else { 0 });
            let mut sound: Vec<&[f32]> = new.as_ref().unwrap_or(&blocks).iter().map(|b| &*b.0).collect();
            if paused {
                sound.push(&nothing);
            }
            self.feed(&sound.concat());
            if paused && self.raw.is_empty() { // a single short word such as "no" needs a longer push
                self.feed(&nothing);
            }
            self.still = if voice && !self.light && words(&self.raw) == before { self.still + 1 } else { 0 };
            if ago > 0 { // the end of the sentence was a moment ago. What came since is kept apart, in case it was them after all
                ended = self.another == NOT_WORDS;
                let from = self.tail.len().saturating_sub(ago);
                self.after = self.tail.drain(from..).zip(last(&self.loud, ago).iter().copied()).collect();
                self.since.truncate(self.since.len().saturating_sub(ago));
                self.loud.truncate(self.loud.len().saturating_sub(ago));
                self.quiet = ago as f64 * STEP;
            }
            if self.light && (paused || self.since.len() * BLOCK > EVERY * RATE) { self.at_once() }
            let text = if !paused {
                if self.light && self.since.len() * BLOCK > EVERY * RATE { self.improve() } else { self.words() }
            } else if ago == 0 && !self.forced && (!self.raw.is_empty() || self.shared.expecting.load(Relaxed)) {
                // the voice is judged while the words are heard again
                let (judge, sound) = (self.judge.clone(), self.before(0));
                let voice = self.voice.take();
                let (spoken, shared) = (self.spoken(), self.shared.clone());
                let (text, done) = thread::scope(|s| {
                    let judged = s.spawn(|| judge(&sound));
                    let known = s.spawn(|| tell(voice.as_ref(), &spoken, &shared));
                    let text = self.improve();
                    let _ = known.join();
                    (text, judged.join())
                });
                self.voice = voice;
                self.set_done(done.unwrap_or(0.0));
                text
            } else {
                tell(self.voice.as_ref(), &self.spoken(), &self.shared);
                self.improve()
            };
            if text != self.text {
                self.text.clone_from(&text);
                (self.calls.on_partial)(&text, self.forced);
            }
            if paused {
                self.flushed = true;
                self.wait = if text.is_empty() { None } else { (self.calls.on_pause)(&text, self.forced) };
            }
        } else if self.wait.is_none() && !voice && self.another == 0.0 && !self.looked && self.quiet >= AGAIN && self.done < SURE && !self.forced {
            self.looked = true;
            let sound: Vec<f32> = self.tail.iter().chain(self.after.iter().map(|b| &b.0)).flat_map(|b| b.iter().copied()).collect();
            let done = (self.judge)(&sound);
            self.set_done(done);
        }
        if self.forced {
            if !held {
                self.finish();
            }
        } else if ended || talking.is_some() && self.quiet >= self.needed() || self.long > LONGEST {
            self.finish();
        }
    }
}

struct Inbox {
    /// blocks from the microphone. The oldest ones go when nobody comes to hear them
    audio: VecDeque<Vec<f32>>,
    last: Instant,
    open: bool,
    mic: Option<String>,
    /// why the microphone went away
    lost: bool,
    /// something other than sound changed
    woken: bool,
    close: bool,
}
type Door = Arc<(Mutex<Inbox>, Condvar)>;
const MOST: usize = 400;
/// how long an open microphone may stay silent, not even with zeros, until it counts as gone
const STALE: Duration = Duration::from_millis(2500);
const RETRY: Duration = Duration::from_secs(3);

/// The ears of Dive with the microphone. Listening happens on a thread of its own, which sleeps until there is sound.
pub struct Ears {
    door: Door,
    shared: Arc<Shared>,
    /// words that need no hint
    pub known: Arc<HashSet<String>>,
    thread: Option<thread::JoinHandle<()>>,
}
impl Ears {
    /// Takes one to two seconds. The microphone stays closed until listen(true). mic: a name from mic::microphones(), or None for the one Windows uses.
    pub fn new(mic: Option<String>, calls: Calls) -> Result<Self> {
        let listener = Listener::new(calls)?;
        let (shared, known) = (listener.shared.clone(), listener.known.clone());
        let inbox = Inbox { audio: VecDeque::new(), last: Instant::now(), open: false, mic, lost: false, woken: false, close: false };
        let door: Door = Arc::new((Mutex::new(inbox), Condvar::new()));
        let inside = door.clone();
        let thread = thread::Builder::new().name("ears".into()).spawn(move || listen(listener, &inside)).map_err(speech::fault)?;
        Ok(Self { door, shared, known, thread: Some(thread) })
    }
    fn wake(&self, change: impl FnOnce(&mut Inbox)) {
        let mut inbox = self.door.0.lock();
        change(&mut inbox);
        inbox.woken = true;
        self.door.1.notify_one();
    }
    // --- control -------------------------------------------------------------
    /// Keep the microphone open, or close it so Windows shows it is not in use.
    pub fn listen(&self, on: bool) {
        self.wake(|i| i.open = on);
    }
    /// The talk key. While held, everything counts as one sentence for Dive.
    pub fn hold(&self, down: bool) {
        self.shared.held.store(down, Relaxed);
        self.wake(|_| ());
    }
    pub fn set_mic(&self, mic: Option<String>) {
        self.wake(|i| i.mic = mic);
    }
    /// A one-word answer may come, such as "yes". The streaming model misses some of those, so silence from it does not count.
    pub fn set_expecting(&self, on: bool) {
        self.shared.expecting.store(on, Relaxed);
    }
    /// How the last words sounded the second time, for the model to compare. Where the two differ, one of them may make more sense.
    pub fn other(&self) -> String {
        self.shared.other.lock().clone()
    }
    /// How finished the voice sounded at the last pause, 0 to 1.
    pub fn done(&self) -> f64 {
        f64::from_bits(self.shared.done.load(Relaxed))
    }
    /// Speaker voice the last words were.
    pub fn speaker(&self) -> Speaker {
        *self.shared.speaker.lock()
    }
    /// The last words were theirs for certain, so Dive knows their voice better from now on.
    pub fn learn(&self) {
        self.shared.learn();
    }
    /// Where the prints of their voice are kept. None: nowhere, and what was known is forgotten.
    pub fn keep_voice(&self, file: Option<PathBuf>) {
        let mut mine = self.shared.mine.lock();
        match file { Some(f) => *mine = Mine::open(f), None => mine.forget() }
    }
    /// Sound from somewhere else than the microphone, 16 kHz mono in blocks of BLOCK, for tests.
    pub fn play(&self, block: Vec<f32>) {
        put(&self.door, block);
    }
}
impl Drop for Ears {
    fn drop(&mut self) {
        self.wake(|i| i.close = true);
        // a callback that drops the ears runs on that very thread
        if let Some(t) = self.thread.take() && t.thread().id() != thread::current().id() {
            let _ = t.join();
        }
    }
}

fn put(door: &Door, block: Vec<f32>) {
    let mut inbox = door.0.lock();
    if inbox.audio.len() >= MOST {
        inbox.audio.pop_front();
    }
    inbox.audio.push_back(block);
    inbox.last = Instant::now();
    door.1.notify_one();
}

fn listen(mut l: Listener, door: &Door) {
    let mut stream: Option<(cpal::Stream, Option<String>)> = None;
    let mut retry = Instant::now();
    loop {
        let (open, mic, lost) = {
            let mut inbox = door.0.lock();
            while inbox.audio.is_empty() && !inbox.woken {
                let until = if stream.is_some() { Some(inbox.last + STALE) } else if inbox.open || l.shared.held.load(Relaxed) { Some(retry) } else { None };
                match until {
                    Some(t) if door.1.wait_until(&mut inbox, t).timed_out() => break,
                    Some(_) => (),
                    None => door.1.wait(&mut inbox),
                }
            }
            inbox.woken = false;
            if inbox.close {
                return;
            }
            let lost = std::mem::take(&mut inbox.lost) || inbox.last.elapsed() > STALE;
            (inbox.open, inbox.mic.clone(), lost)
        };
        let want = open || l.shared.held.load(Relaxed) || l.forced;
        if stream.as_ref().is_some_and(|s| !want || lost || s.1 != mic) {
            stream = None;
            (l.calls.on_level)(0.0);
            if !want { // nobody listens now, so nothing is kept ready either
                let _ = l.turn.tidy();
                speech::rest(&every());
            }
        }
        if want && stream.is_none() && Instant::now() >= retry {
            {
                let mut inbox = door.0.lock();
                inbox.audio.clear();
                (inbox.last, inbox.lost) = (Instant::now(), false);
            }
            let (give, gone) = (door.clone(), door.clone());
            let lost = move |_| {
                let mut inbox = gone.0.lock();
                (inbox.lost, inbox.woken) = (true, true);
                gone.1.notify_one();
            };
            match mic::open(mic.as_deref(), move |b| put(&give, b), lost) {
                Ok(s) => {
                    stream = Some((s, mic));
                    (l.calls.on_mic)(None);
                }
                Err(e) => {
                    retry = Instant::now() + RETRY;
                    (l.calls.on_mic)(Some(&e.to_string()));
                }
            }
        }
        loop {
            let Some(block) = door.0.lock().audio.pop_front() else { break };
            if catch_unwind(AssertUnwindSafe(|| l.process(&block, now()))).is_err() {
                l.reset(vec![]); // one bad sentence must never make Dive deaf
            }
        }
        if l.forced && !l.shared.held.load(Relaxed) && stream.is_none() && l.utt.is_some() {
            l.finish();
        }
    }
}
