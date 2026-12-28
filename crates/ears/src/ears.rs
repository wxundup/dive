//! Listens all the time, on this PC. Audio is never stored and never sent anywhere.
//!
//! A tiny voice detector watches the microphone. Speech recognition only runs while someone is talking.
//! One model does it, the one of Cohere (nano.rs). It hears a sentence only as a whole, so while somebody talks on it hears all of it so far again and again, which gives
//! the words that show meanwhile, and at every pause once more, which are the words that count. How often depends on how long that takes on this PC. On one that is too
//! slow for it the words come at the pauses.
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
use dive_words::judge;
use dive_words::wake::like;
use parking_lot::{Condvar, Mutex};
use sherpa_onnx::{SileroVadModelConfig, VadModelConfig, VoiceActivityDetector};

use crate::nano::{Nano, Sound};
use crate::turn::Turn;
use crate::voice::{self, Mine, Print, Voice, Speaker};
use crate::{mic, speech, turn};

/// seconds; at a pause after this much, the words so far are settled, so a long sentence does not get slower
pub const SEGMENT: usize = 8;
pub const RATE: usize = 16000;
/// How likely the name has to be for the model of Cohere, a logarithm, see sure_of(). On 175 sentences of strangers, each in two parts of the noise of their room, 23 of 350 were
/// below the first and 4 below the second. Of 144 made to sound alike three were above the first, all of them "Hey Di" or "Hey Diane", and "Hey Dad" is between the two.
const NAMED: f64 = -6.5;
const DOUBT: f64 = -12.0;
/// "Hey guys" was between -6 and -11 when they had said "Hey Dive", and below -13 when they meant the guys.
const GUYS: f64 = -11.5;
/// Below this what it writes without being told to expect the name has a say as well. Of 353 calls of Dive in noisy rooms 49 are between this and NAMED. "Hey Diane,
/// could you close the window?" is there too, and closed a window of theirs.
const FIRM: f64 = -4.5;
/// blocks at the beginning of a stretch of talk in which the name is looked for
const OPENING: usize = 105;
/// 32 ms
pub const BLOCK: usize = 512;
/// quiet the detector itself waits for
const VAD_HANGOVER: f64 = 0.1;
/// quiet after which the words so far are read out, before it is certain that the sentence is over
const PAUSE: f64 = 0.16;
/// seconds of one sentence, whatever else is heard
const LONGEST: f64 = 30.0;
/// samples of the room that are kept
const ROOM: usize = RATE * 7 / 10;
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
/// decibels: a few words this much quieter than their last sentence are not theirs, and when Dive waits for an answer
const FARTHER: (f64, f64) = (9.0, 15.0);
/// For the voice detector alone, which misses a third of what is said across a room: the loudest talk of late is brought to the first level, unless that
/// lifts the room itself above the second. No more than the third.
const GAIN: (f64, f64, f64) = (-16.0, -36.0, 26.0);
/// decibels below their words: not a voice, whatever the detector says
const SILENT: f64 = 28.0;
/// seconds a quieter voice may still be theirs, when they did not sound finished
const HOLDS: f64 = 1.8;
/// seconds in which a voice brings no new word: music, a crowd, a hum
const NO_WORDS: f64 = 1.4;
/// how alike two parts of one sentence are when one person said both. Different people are hardly ever above it
const SAME: f64 = 0.2;
/// seconds between something like the name and what they want
const CALLED: f64 = 3.0;
/// blocks with a voice of an ending that is heard once more together with its sentence, and how many seconds may lie between them
const SCRAP: usize = 70;
const BREATH: f64 = 1.5;
/// and below this it is certainly somebody else
const STRANGER: f64 = 0.12;
/// and from here on it is the same person
const CALLER: f64 = 0.45;
/// `another` when no loudness tells it, only that no words came
const NOT_WORDS: f64 = 99.0;
/// seconds without a voice after which the memory the models worked in goes back to Windows, and later their weights too
const TIDY: f64 = 20.0;
/// Seconds of a sentence before the first look at its words, and between two looks at least.
const LOOKS: (f64, f64) = (0.7, 0.45);
/// So much of the time while somebody talks may go into those looks. And a look that takes longer than that many seconds comes too late to be worth anything.
const SHARE: f64 = 0.35;
const LATE: f64 = 0.9;
/// Decibels above the room, and blocks with a voice: a word or two below that are a "Thank you." or a "Yeah." made of nothing. "Yeah." was -61 in a room of -55, and a real "Oh." 10 above it.
const NOISE: (f64, usize) = (6.0, 4);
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

/// The words after the last two of the better text that were streamed as well: "in February was actually" and "in February was actually 1300". They were said softly, or while somebody
/// else began to speak.
pub fn left_out(better: &str, streamed: &str) -> String {
    let bare = |w: &str| w.trim_matches(|c: char| !c.is_alphanumeric()).to_lowercase();
    let b: Vec<String> = better.split_whitespace().map(bare).filter(|w| !w.is_empty()).collect();
    let s: Vec<&str> = streamed.split_whitespace().filter(|w| !bare(w).is_empty()).collect();
    let Some(end) = b.len().checked_sub(2).map(|at| &b[at..]) else { return String::new() };
    let at = (2..s.len()).rev().find(|i| s.len() - i <= 3 && i.abs_diff(b.len()) <= 2 && bare(s[i - 2]) == end[0] && bare(s[i - 1]) == end[1]);
    at.map_or(String::new(), |i| s[i..].join(" "))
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
    /// (text, forced): the words at a pause, a moment before it is certain whether they begin with the name
    pub on_early: Box<dyn Fn(&str, bool) + Send>,
    /// what Dive is called, asked at each pause
    pub name: Box<dyn Fn() -> Vec<String> + Send>,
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
            name: Box::new(Vec::new),
            worth: Box::new(|_, _| true),
        }
    }
}

/// What others may read and set while it listens.
#[derive(Default)]
struct Shared {
    held: AtomicBool,
    expecting: AtomicBool,
    /// the name at the beginning may have been something else
    doubtful: AtomicBool,
    done: AtomicU64,
    /// when the last of their voice came in, by the clock, and how much sound waits
    spoke: AtomicU64,
    waits: AtomicU64,
    /// how the last words sounded to the other models, the likeliest first
    others: Mutex<Vec<String>>,
    /// what Dive knows of their voice, and the voice of the words that were heard last with how long it was heard
    mine: Mutex<Mine>,
    last: Mutex<Option<(Print, f64)>>,
    speaker: Mutex<Speaker>,
    /// the voice that called Dive last: as long as it does not know their voice yet, the one it answers to
    caller: Mutex<Option<(Print, f64)>>,
    /// who may have called it, until that is decided
    perhaps: Mutex<Option<(Print, f64)>>,
}
impl Shared {
    fn learn(&self) {
        if let Some((print, secs)) = self.last.lock().take() { self.mine.lock().learn(print, secs) }
    }
    fn called(&self) {
        // too short a sound says little about the voice
        *self.caller.lock() = self.last.lock().clone().filter(|l| l.1 >= 1.5);
    }
}

/// What the core reads and sets while a Listener plays a recording to it, see Listener::side.
pub struct Side(Arc<Shared>);
impl Side {
    pub fn other(&self) -> String {
        self.0.others.lock().first().cloned().unwrap_or_default()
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

fn broke<T>(_: T) -> Fault {
    Fault::Failed("The speech model did not open".into())
}

/// The model and what the last words were: everything but the microphone. Recordings can be played to it.
pub struct Listener {
    pub calls: Calls,
    shared: Arc<Shared>,
    model: Nano,
    /// Seconds it takes for a second of sound. None of it is measured when `fixed`: so a recording gives the same words every time.
    pace: f64,
    fixed: bool,
    /// how long the sentence is when its words are looked at next, and which block that was the last time
    next: f64,
    looked_at: usize,
    turn: Arc<Turn>,
    /// None when its models are missing: then nobody's voice is known
    voice: Option<Voice>,
    /// How finished a voice sounds, 0 to 1. The turn model, unless a test gives the answers.
    pub judge: Arc<dyn Fn(&[f32]) -> f64 + Send + Sync>,
    vad: VoiceActivityDetector,
    /// the loudest block of late, and how loud the last three seconds were
    top: f64,
    lately: VecDeque<f64>,
    /// how many blocks it has been far quieter than top
    below: usize,
    /// when something like the name was heard on its own
    maybe: f64,
    /// what that call alone was heard as, by each model
    lone: Vec<String>,
    pub known: Arc<HashSet<String>>,

    /// whether a sentence is being heard
    on: bool,
    text: String,
    forced: bool,
    /// seconds since their voice, and of the whole sentence
    quiet: f64,
    long: f64,
    /// its end was heard already, unless they go on
    flushed: bool,
    wait: Option<f64>,
    looked: bool,
    /// the words at the last look, those of the last pause, settled ones, audio after those
    raw: String,
    better: String,
    settled: String,
    since: Vec<Arc<[f32]>>,
    /// how many of the looked at words those of the pause replace
    replaced: usize,
    /// the settled words are talk of others
    foreign: bool,
    /// about half a second, so the first word is never cut off
    ring: VecDeque<Block>,
    ring_size: usize,
    /// the last 8 seconds of this sentence, for Turn
    tail: VecDeque<Arc<[f32]>>,
    /// how loud each block of it was, nan without a voice
    loud: Vec<f64>,
    /// what came after their last word
    after: Vec<Block>,
    /// how much of `since` the name was looked for in
    sought: usize,
    /// what the beginning was heard as, when the name was in it but not certain. A long sentence is heard anew at every pause, its beginning is not
    glimpsed: String,
    /// so many blocks of `since` were talk of others, before the name
    begins: usize,
    /// what the model wrote that was sure of the name, if it began with it
    named: String,
    /// how much quieter the other voice is, 0 without one
    another: f64,
    /// where it got quieter, and how finished they sounded before
    fell: Option<(usize, f64)>,
    /// from which block on it was compared with the voice before, how much of it, and whether it is the same person
    compared: Option<(usize, usize, f64)>,
    /// what this sentence begins with for certain: "Hey Dive,"
    first: String,
    /// how many words there were by which block
    grew: Vec<(usize, usize)>,
    /// the words that are theirs, when somebody else went on
    theirs: String,
    /// from which block on it was much louder than before, how loud that was, and whether what came before was for Dive. Whose voice it is cannot be told yet
    louder: Option<(usize, f64, bool)>,
    /// the room without a voice
    room: VecDeque<Arc<[f32]>>,
    /// what may still turn out to be the beginning of a word, which the detector notices late
    quiet_yet: VecDeque<Arc<[f32]>>,
    /// blocks without a new word, at the last look
    still: usize,
    stuck: f64,
    /// when the last sentence was over
    ended: f64,
    /// its last seconds and its words
    before: (Vec<f32>, String),
    /// how loud they were in it
    own: f64,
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
/// Where the speech model is.
pub fn model() -> PathBuf { folder(speech::MODEL) }
pub fn vad_model() -> PathBuf {
    folder("silero_vad.onnx")
}

/// What comes after the sentence that is known already, in the text of both together. about: how many words that is when it is heard alone.
pub fn goes_on(before: &str, both: &str, about: usize) -> Option<String> {
    let bare = |w: &str| w.chars().filter(|c| c.is_alphanumeric()).collect::<String>().to_lowercase();
    let known: Vec<String> = before.split_whitespace().map(bare).filter(|w| !w.is_empty()).collect();
    let all: Vec<&str> = both.split_whitespace().filter(|w| !bare(w).is_empty()).collect();
    // "Bluefin Final" may be three words this time
    let (ends, n) = (last(&known, 3).concat(), known.len().min(3));
    let places = (1..=all.len()).flat_map(|at| (n.saturating_sub(1).max(1)..=(n + 1).min(at)).map(move |n| (at, n)));
    // "I will approve the order. Do not approve the order yet": the words are there twice, and the rest is no single "yet"
    let far = |at: usize| (all.len() - at).abs_diff(about);
    let (like, at) = places.map(|(at, n)| (dive_types::difflib::ratio(&ends, &all[at - n..at].iter().map(|w| bare(w)).collect::<String>()), at)).max_by(|a, b| a.0.total_cmp(&b.0).then(far(b.1).cmp(&far(a.1))))?;
    (n > 0 && like >= 0.75 && at < all.len()).then(|| all[at..].join(" "))
}
fn has(text: &str, names: &[String]) -> bool {
    names.iter().any(|n| text.to_lowercase().contains(&n.to_lowercase()))
}
/// "He died" and "It dies" for "Hey Dive". Not "Hey Dave", who may be in the room.
fn nearly(text: &str, names: &[String]) -> bool {
    let w: Vec<&str> = text.split_whitespace().collect();
    !re!(r"(?i)^\W*(?:hey|hi)\b").is_match(text).unwrap_or(false) && names.iter().any(|n| w.get(..n.split_whitespace().count()).is_some_and(|w| dive_words::alike::alike(&w.concat(), &n.replace(' ', "")) >= 0.57))
}
#[derive(Default)]
struct Glance {
    /// The beginning of their talk, heard by somebody who expects the name: "He died" is how a stranger's "Hey Dive" comes out of a noisy room. The name is only in it when it may
    /// have been said.
    seen: String,
    /// empty unless it is certain that they said the name: the name, or what was heard with the name somewhere in it
    named: String,
    /// certain, but not by much
    weak: bool,
    /// so many blocks into the sound the name begins
    at: usize,
    /// "Hey guys", but it may well have been the name
    guys: bool,
}
/// How sure the model of Cohere is of the name at the beginning, see NAMED.
fn sure_of(model: &Nano, sound: &Sound, name: &str) -> f64 {
    let bare = name.split_once(' ').filter(|n| re!(r"(?i)^(?:hey|hi|ok|okay|yo|hello)$").is_match(n.0).unwrap_or(false)).map(|n| n.1);
    let all: Vec<String> = std::iter::once(name.to_string()).chain(bare.into_iter().flat_map(|b| [format!("Hi {b}"), format!("Hey, {b}"), format!("Okay {b}")])).collect();
    // told to expect it, it hears it easily. Not told, it writes "Hey Dave" for one, which counts too
    model.begins(sound, &all).map_or(f64::NEG_INFINITY, |(told, plain)| told + plain / 4.0)
}
/// The block at which the loudest voice in it begins, with a little before it: in a cafe the talk of the others is in the sound for a second or two before somebody says something.
fn onset(sound: &[f32]) -> usize {
    let loud: Vec<f64> = sound.as_chunks::<BLOCK>().0.iter().map(|b| loudness(b)).collect();
    let floor = level(&loud) - 9.0;
    loud.windows(6).position(|w| w[0] >= floor && w.iter().filter(|l| **l >= floor).count() > 3).unwrap_or(0).saturating_sub(5)
}
/// plain: the words as they were heard without expecting anything. heard: the sound as the model has it.
fn glance(model: &Nano, sound: &[f32], names: &[String], plain: &str, heard: Option<&Sound>) -> Glance {
    let Some(heard) = heard.filter(|_| sound.len() >= 8 * BLOCK && !names.is_empty()) else { return Glance::default() };
    let mut seen = plain.to_string();
    for n in names.iter().take(3) {
        if has(&seen, names) { break }
        let told = model.write(heard, n, "").unwrap_or_default();
        if has(&told, names) || seen.is_empty() { seen = told }
    }
    let none = |seen: String| Glance { seen, ..Glance::default() };
    let greeted = |t: &str| re!(r"(?i)^\W*(?:hey|hay|hi|high|ok|okay|yo|hello|a|he|day)\b").is_match(t).unwrap_or(false);
    let onset = Some(onset(sound)).filter(|at| *at >= 12 && sound.len() / BLOCK > at + 30);
    if !has(&seen, names) && onset.is_none() && ![&seen, plain].into_iter().any(|t| greeted(t) || nearly(t, names)) { return none(seen) }
    let sure = names.iter().map(|n| (sure_of(model, heard, n), n)).max_by(|a, b| a.0.total_cmp(&b.0));
    let Some((sure, name)) = sure else { return none(seen) };
    if sure >= NAMED { return Glance { seen, named: name.clone(), weak: sure < FIRM, ..Glance::default() } }
    // others were talking right before it: heard once more from about where the name is
    let mut sure = sure;
    let low = seen.to_ascii_lowercase();
    let places: Vec<(usize, &String)> = names.iter().flat_map(|n| low.match_indices(&n.to_ascii_lowercase()).map(|m| m.0).collect::<Vec<_>>().into_iter().map(move |i| (i, n))).collect();
    let spots = places.into_iter().rev().take(2).map(|(i, name)| ((sound.len() / BLOCK * i / low.len().max(1)).saturating_sub(12), name));
    let tried: Vec<_> = spots.collect::<Vec<_>>().into_iter().flat_map(|(at, n)| [(at, n), (at + 12, n), (at + 24, n)]).collect();
    for (at, name) in onset.map(|at| (at, name)).into_iter().chain(tried) {
        let Some(from) = sound.get(at * BLOCK..).filter(|s| at >= 4 && s.len() >= 12 * BLOCK) else { continue };
        let Ok(heard) = model.listen(from) else { continue };
        let now = sure_of(model, &heard, name);
        if now >= NAMED { return Glance { seen, named: name.clone(), weak: now < FIRM, at, ..Glance::default() } }
        sure = sure.max(now);
    }
    let guys = sure >= GUYS && re!(r"(?i)^\W*(?:hey|hi),? guys\b").is_match(plain).unwrap_or(false);
    if sure < DOUBT { for n in names { seen = seen.replace(n.as_str(), "").trim_matches([' ', ',', '.']).to_string() } } else if !has(&seen, names) { seen = format!("{name}. {seen}") }
    Glance { guys, ..none(seen) }
}
/// "He dies, draw a circle" with the name put right. sure: what the model wrote that was asked for the name, "Hey Dive, draw a". Its next word tells where the
/// request begins, whatever stands before it.
pub fn with_name(text: &str, name: &str, sure: &str) -> String {
    let bare = |w: &str| w.trim_matches(|c: char| !c.is_alphanumeric()).to_lowercase();
    let w: Vec<&str> = text.split_whitespace().collect();
    let after = sure.to_lowercase().find(&name.to_lowercase()).map(|at| sure[at + name.len()..].split_whitespace().map(bare).filter(|w| !w.is_empty()).collect::<Vec<_>>()).unwrap_or_default();
    let before = sure.split_whitespace().count().saturating_sub(after.len() + name.split_whitespace().count());
    let next = after.iter().take(3).enumerate().find_map(|(k, a)| w.iter().take(before + k + 6).position(|x| bare(x) == *a).map(|at| at.saturating_sub(k)));
    let from = next.unwrap_or_else(|| {
        // two words that sound like it, "hey guys" rather than "hey"
        let sound = |(at, n): (usize, usize)| like(&w[at..at + n].join(" ").to_lowercase(), &name.to_lowercase()) + if n == 2 { 0.2 } else { 0.0 };
        let places = (0..=before + 1).flat_map(|at| [(at, 1), (at, 2)]).filter(|(at, n)| at + n <= w.len());
        places.map(|p| (p, sound(p))).filter(|p| p.1 >= 0.5).max_by(|a, b| a.1.total_cmp(&b.1).then(b.0.cmp(&a.0))).map_or(0, |p| p.0.0 + p.0.1)
    });
    format!("{name}, {}", w[from..].join(" ")).trim_end_matches([' ', ',']).to_string()
}

/// Speaker voice that was, before anything is done with the words.
fn tell(voice: Option<&Voice>, sound: &[f32], shared: &Shared) {
    let secs = sound.len() as f64 / RATE as f64;
    let print = voice.and_then(|v| v.print(sound));
    let like = print.as_ref().filter(|_| secs >= 1.0).and_then(|p| shared.caller.lock().as_ref().map(|c| voice::alike(&c.0, p)));
    *shared.speaker.lock() = print.as_ref().map_or(Speaker::Unknown, |p| match (shared.mine.lock().whose(p, secs), like) {
        (Speaker::Unknown, Some(l)) if l < STRANGER => Speaker::NotCaller,
        (Speaker::Another, Some(l)) if l > CALLER => Speaker::Unknown, // somebody else at this PC called Dive, and goes on
        (known, _) => known,
    });
    *shared.last.lock() = print.map(|p| (p, secs));
}

impl Listener {
    pub fn new(calls: Calls) -> Result<Self> {
        Self::with(calls, None)
    }
    /// pace: the seconds it takes for a second of sound, for a recording that is to give the same words every time. None: as long as it takes.
    pub fn with(calls: Calls, pace: Option<f64>) -> Result<Self> {
        if !vad_model().exists() || !turn::model().exists() || !model().join(speech::PARTS[0]).exists() {
            return failed("The speech model is missing. Start Dive again to get it");
        }
        speech::runtime()?;
        let (model, turn) = thread::scope(|s| {
            let model = s.spawn(|| -> Result<(Nano, f64)> {
                let model = Nano::new(&model(), thread::available_parallelism().map_or(2, |n| n.get() / 2).clamp(1, 6))?;
                // a second of nothing, so that the first word is not slower than the others
                let second = silence(RATE);
                let took = (0..2).map(|_| { let from = Instant::now(); model.listen(&second).and_then(|h| model.write(&h, "", "")).map(|_| from.elapsed().as_secs_f64()) }).collect::<Result<Vec<_>>>()?;
                Ok((model, took[1]))
            });
            let turn = s.spawn(|| Turn::new(&turn::model()));
            (model.join(), turn.join())
        });
        let ((model, took), turn) = (model.map_err(broke)??, turn.map_err(broke)??);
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
        let known = model.common();
        let (turn, voice) = (Arc::new(turn), Voice::new(&voice::models()).ok());
        let judge = turn.clone();
        let mut new = Self {
            judge: Arc::new(move |sound| judge.finished(sound).unwrap_or(0.0)),
            calls, shared: Arc::default(), model, pace: pace.unwrap_or(took), fixed: pace.is_some(), next: 0.0, looked_at: 0, turn, voice, vad, top: -90.0, lately: VecDeque::new(), below: 0, maybe: f64::NEG_INFINITY, lone: vec![], known: Arc::new(known),
            on: false, text: String::new(), forced: false, quiet: 0.0, long: 0.0, flushed: false, wait: None, looked: false,
            raw: String::new(), better: String::new(), settled: String::new(), since: vec![], replaced: 0, foreign: false,
            ring: VecDeque::new(), ring_size: 16, tail: VecDeque::new(), loud: vec![], after: vec![], sought: 0, glimpsed: String::new(), begins: 0, named: String::new(),
            another: 0.0, fell: None, compared: None, louder: None, first: String::new(), grew: vec![], theirs: String::new(), room: VecDeque::new(), quiet_yet: VecDeque::new(), still: 0, stuck: 0.0, ended: 0.0, before: (vec![], String::new()), own: -90.0, again: false, done: 0.0, now: 0.0, spoke: 0.0, rested: 0,
        };
        new.reset(vec![]);
        Ok(new)
    }

    // --- what others read ----------------------------------------------------
    pub fn side(&self) -> Side {
        Side(self.shared.clone())
    }
    /// How the last words sounded the second time, for the model to compare. Where the two differ, one of them may make more sense.
    pub fn other(&self) -> String {
        self.shared.others.lock().first().cloned().unwrap_or_default()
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
        (self.room, self.quiet_yet) = (VecDeque::new(), VecDeque::new());
        (self.top, self.lately, self.below, self.maybe) = (-90.0, VecDeque::new(), 0, f64::NEG_INFINITY);
        self.reset(vec![]);
        self.shared.others.lock().clear();
        (*self.shared.last.lock(), *self.shared.speaker.lock(), *self.shared.caller.lock()) = (None, Speaker::Unknown, None);
        self.set_done(0.0);
        (self.again, self.ended, self.own, self.stuck, self.spoke, self.rested) = (false, 0.0, -90.0, 0.0, 0.0, 0);
        self.before = (vec![], String::new());
    }

    // --- recognition ---------------------------------------------------------
    pub fn reset(&mut self, keep: Vec<Block>) {
        (self.on, self.forced, self.quiet, self.long) = (false, false, 0.0, 0.0);
        (self.flushed, self.wait, self.looked, self.replaced, self.foreign) = (false, None, false, 0, false);
        for s in [&mut self.text, &mut self.raw, &mut self.better, &mut self.settled] {
            s.clear();
        }
        self.since.clear();
        self.ring_size = keep.len().max(16);
        self.ring = keep.into();
        self.tail.clear();
        self.loud.clear();
        self.after.clear();
        (self.sought, self.begins, self.next, self.looked_at) = (0, 0, LOOKS.0, 0);
        self.named.clear();
        self.glimpsed.clear();
        self.grew.clear();
        self.first.clear();
        self.theirs.clear();
        (self.another, self.fell, self.compared, self.louder, self.still) = (0.0, None, None, None, 0);
    }
    fn set_done(&mut self, done: f64) {
        self.done = done;
        self.shared.done.store(done.to_bits(), Relaxed);
    }
    /// Listens to this sound and says how long that took. Its words may come with it, when they are known to begin so.
    fn hear(&mut self, sound: &[f32], first: &str) -> Option<(Sound, String)> {
        let from = Instant::now();
        let heard = self.model.listen(sound).ok()?;
        let words = self.model.write(&heard, "", first).ok()?;
        if !self.fixed { self.pace += 0.4 * (from.elapsed().as_secs_f64() / (sound.len() as f64 / RATE as f64).max(1.0) - self.pace) }
        Some((heard, words))
    }
    /// What the sound since the settled words certainly begins with.
    fn begins_with(&self) -> String { if self.settled.is_empty() && self.begins == 0 { self.first.clone() } else { String::new() } }
    /// Seconds that a look at the words so far takes.
    fn takes(&self) -> f64 { self.pace * (self.since.len() as f64 * STEP).max(1.0) }
    /// While they talk on: the words so far. Not those of others, after their first words.
    fn look(&mut self) {
        let takes = self.takes();
        if takes > LATE || self.long < self.next { return }
        self.next = self.long + LOOKS.1.max(takes / SHARE);
        if !(self.forced || self.shared.expecting.load(Relaxed) || self.loud.len() < OPENING || (self.calls.worth)(&self.words(), self.forced)) { return }
        let (sound, first) = (self.since.concat(), self.begins_with());
        let Some((_, got)) = self.hear(&sound, &first) else { return };
        let now = format!("{} {}", self.settled, got).trim().to_string();
        let since = self.loud.len().saturating_sub(self.looked_at);
        self.still = if judge::plain(&now) == judge::plain(&self.raw) && self.looked_at > 0 { self.still + since } else { 0 };
        self.looked_at = self.loud.len();
        self.raw = now;
        self.grew.push((self.loud.len(), words(&self.raw)));
    }
    /// So much of the room without a voice. Digital silence in the middle of a noisy room confuses the models.
    fn hush(&self, samples: usize) -> Vec<f32> {
        if self.room.len() < 4 { return silence(samples) }
        self.room.iter().flat_map(|b| b.iter().copied()).cycle().take(samples).collect()
    }
    fn stretch(&mut self, blocks: &[Block]) {
        self.loud.extend(blocks.iter().map(|b| b.1));
        self.tail.extend(blocks.iter().map(|b| b.0.clone()));
        let over = self.tail.len().saturating_sub(SEGMENT * RATE / BLOCK);
        self.tail.drain(..over);
    }
    /// The words of the last pause, followed by what came since.
    fn words(&self) -> String {
        let more: Vec<&str> = self.raw.split_whitespace().skip(self.replaced).collect();
        let better = if more.is_empty() { self.better.as_str() } else { self.better.trim_end_matches('.') };
        format!("{better} {}", more.join(" ")).trim().to_string()
    }

    /// Whether this sentence comes right after what may have been the name alone.
    fn follows(&self) -> bool {
        self.now - self.long - self.maybe < CALLED
    }
    /// Whether a few words are none, or those of somebody else in the room: as quiet as the room itself, or much quieter than what they just said.
    fn scrap(&self, text: &str) -> bool {
        // with the key held every word is theirs, but where no voice was heard there is none: out of silence the model makes "And that's it for today's video."
        if self.forced && self.settled.is_empty() && voiced(&self.loud) == 0 { return true }
        if self.forced || !self.settled.is_empty() || !self.named.is_empty() || words(text) > 3 { return false }
        let loud = level(last(&self.loud, 160));
        let room = level(&self.room.iter().map(|b| loudness(b)).collect::<Vec<_>>());
        if loud < room + NOISE.0 || voiced(&self.loud) < NOISE.1 { return true }
        // but the last words of a sentence are quiet as well: "and Noor reports ... to Sam"
        let since = self.now - self.ended;
        let goes_on = since < 2.0 && re!(r"(?i)^\W*(?:to|for|at|on|in|with|and|from|by|of|until|till|before|after|under|into|as)\s+\w").is_match(text).unwrap_or(false);
        !goes_on && since < 15.0 && loud < self.own - if self.shared.expecting.load(Relaxed) { FARTHER.1 } else { FARTHER.0 }
    }
    /// Forgets the talk of others before the name, once something came after the name. "Open Notepad, hey Dive" stays as it is.
    fn skip(&mut self) -> bool {
        if self.begins == 0 || self.since.len() < self.begins + 45 { return false }
        self.since.drain(..self.begins);
        self.settled.clear();
        (self.begins, self.sought) = (0, self.sought.saturating_sub(self.begins));
        true
    }
    /// At a pause: all of it since the settled words, and whether it begins with the name.
    fn improve(&mut self) -> String {
        self.shared.others.lock().clear();
        self.shared.doubtful.store(false, Relaxed);
        self.again = false;
        let names = (self.calls.name)();
        self.skip();
        let mut sound = self.since.concat();
        if sound.is_empty() { return self.words() }
        let first = self.begins_with();
        let Some((mut whole, mut plain)) = self.hear(&sound, &first) else { return self.words() };
        // out of the noise of a room it makes a "Yeah." or a "Thank you."
        if first.is_empty() && self.scrap(&plain) { plain.clear() }
        (self.still, self.looked_at) = (0, self.loud.len());
        self.raw = format!("{} {}", self.settled, plain).trim().to_string();
        let meant = (!plain.is_empty() || self.shared.expecting.load(Relaxed)) && (self.calls.worth)(&self.raw, self.forced);
        if meant && !plain.is_empty() { (self.calls.on_early)(&self.raw, self.forced) }
        let from = self.sought.min(self.since.len());
        let opening = &sound[(from * BLOCK).min(sound.len())..sound.len().min((from + OPENING) * BLOCK)];
        if self.since.len() - from >= OPENING { self.sought = self.since.len() } // a scrap is easily misheard, so it is looked at again when there is more
        let (mut seen, mut named, mut weak, mut at, mut guys) = (String::new(), String::new(), false, 0, false);
        if !self.forced && self.named.is_empty() {
            let part = (from > 0 || sound.len() > opening.len()).then(|| self.model.listen(opening).ok()).flatten();
            let said = part.as_ref().map(|p| self.model.write(p, "", "").unwrap_or_default());
            Glance { seen, named, weak, at, guys } = glance(&self.model, opening, &names, said.as_deref().unwrap_or(&plain), part.as_ref().or(Some(&whole)));
        }
        if names.contains(&named) {
            (self.first, self.begins) = (format!("{named},"), from + at);
            if std::mem::take(&mut self.foreign) { self.settled.clear() }
            if self.begins > 0 && self.skip() {
                sound = self.since.concat();
                match self.hear(&sound, "") { Some(h) => (whole, plain) = h, None => return self.words() }
            }
        }
        self.raw = format!("{} {}", self.settled, plain).trim().to_string();
        self.grew.push((self.loud.len(), words(&self.raw)));
        let needed = !self.named.is_empty() || !named.is_empty() || has(&seen, &names) || self.follows() || meant;
        // told what it begins with, it hears the rest of a sentence better too
        let mut heard = needed.then(|| {
            let first = self.begins_with();
            let better = if first.is_empty() || has(&plain, &names) { plain.clone() } else { self.model.write(&whole, "", &first).unwrap_or_else(|_| plain.clone()) };
            let others = if better == plain || plain.is_empty() { vec![] } else { vec![plain.clone()] };
            (better, others)
        });
        // a word or two after a breath are hard to make out alone: "ten eighty" became "I have heard of people". With the sentence they belong to in front of them they are not
        if let Some((better, others)) = &mut heard && named.is_empty() && self.settled.is_empty() && voiced(&self.loud) <= SCRAP && !self.before.1.is_empty() && self.now - self.long - self.ended < BREATH && !has(better, &names) {
            let whole = [self.before.0.as_slice(), &self.hush(RATE / 5), &sound].concat();
            let after = self.model.listen(&whole).and_then(|h| self.model.write(&h, "", "")).ok().and_then(|t| goes_on(&self.before.1, &t, words(better)));
            if let Some(after) = after && judge::plain(&after) != judge::plain(better) { others.insert(0, std::mem::replace(better, after)) }
        }
        // it was as good as certain, but without being told to expect it, it wrote somebody's name there, or nothing like it
        if weak && let Some((better, others)) = &mut heard && {
            let calls = |t: &String| judge::calls_another(t);
            others.iter().any(calls) || calls(better) || !others.is_empty() && !others.iter().any(|o| has(o, &names) || nearly(o, &names) || dive_words::intent::strip_wake(o).0)
        } {
            if !has(&seen, &names) { seen = format!("{named}. {seen}") }
            named.clear();
            if words(better) < 3 && has(better, &names) && let Some(other) = others.iter().find(|o| judge::calls_another(o)) { *better = other.clone() }
        }
        // it sounded like it, but the word written there was somebody's name
        let sounded = weak && named.is_empty();
        if !named.is_empty() { self.named.clone_from(&named) }
        if self.named.is_empty() && has(&seen, &names) && words(&self.raw) < 3 { self.maybe = self.now }
        if self.named.is_empty() && self.settled.is_empty() {
            if has(&seen, &names) { self.glimpsed.clone_from(&seen) } else if from > 0 && !self.glimpsed.is_empty() { seen.clone_from(&self.glimpsed) }
        }
        if let Some((mut better, mut others)) = heard {
            // "Hey Dive." and then a pause: whether that was the name shows with what follows
            // where no name is needed there is none to be unsure of
            // written without being told to expect it: then it was not somebody else's
            let written = others.iter().any(|o| has(o, &names));
            let before = !names.is_empty() && self.settled.is_empty() && self.follows();
            if self.named.is_empty() && has(&seen, &names) && words(&better) < 3 {
                self.lone = std::iter::once(&better).chain(&others).filter(|t| judge::calls_another(t)).cloned().collect();
                self.maybe = if !written && !sounded && judge::somebody_else(&self.lone.iter().chain([&seen]).cloned().collect::<Vec<_>>(), 2) { f64::NEG_INFINITY } else { self.now };
            }
            // only heard when it was expected, and nobody else's name otherwise: written as the everyday word it leaves the question to whoever reads it
            // "Hey Dave" and "Hey Diane" are no less likely what they said
            let greets = re!(r"(?i)^\W*(?:hey|hi|ok|okay|yo|hello)\b").is_match(&better).unwrap_or(false);
            let like = !names.is_empty() && greets && dive_words::intent::strip_wake(&better).0;
            let after = |n: usize| better.split_whitespace().skip(n).collect::<Vec<_>>().join(" ");
            // the same other name, whether it was told to expect Dive or not. "Hey Dad", "Hey Dan" and "Hey Di" are what comes out of that
            // But one who says "Dive" like "Dad" would never be heard, so an order that began so is put to whoever sees the screen
            let order = || has(&seen, &names) && (guys || dive_words::intent::requests(&after(2)));
            if self.named.is_empty() && !written && judge::somebody_else(&std::iter::once(&better).chain(&others).chain([&seen]).cloned().collect::<Vec<_>>(), 2) && !order() {
            } else if self.named.is_empty() && like && self.settled.is_empty() && words(&better) < 3 && !has(&better, &names) {
                better = after(1);
            } else if self.named.is_empty() && (before || like || has(&seen, &names)) && self.settled.is_empty() && words(&better) > 2 && !has(&better, &names) {
                self.shared.doubtful.store(true, Relaxed);
                if greets {
                    others.insert(0, better.clone());
                    better = after(2);
                }
                let name = names[0].split_whitespace().last().unwrap_or("");
                // "He died, the new budgets are on"
                let rest = if nearly(&better, &names) { with_name(&better, &names[0], &seen).get(names[0].len()..).map(|r| r.trim_start_matches([',', ' ']).to_string()) } else { None };
                if before && !greets { for l in std::mem::take(&mut self.lone).iter().take(2) { others.insert(0, format!("{l} {better}")) } }
                let rest = rest.filter(|r| !r.is_empty()).unwrap_or(better);
                better = format!("{name} {rest}");
                // "dive for the sales in order": what is left of the words would make an ordinary word of it
                if !dive_words::intent::strip_wake(&better).0 { better = format!("{}, {rest}", names[0]) }
            }
            if self.named.is_empty() && has(&better, &names) { self.shared.doubtful.store(true, Relaxed) } // "Hey Diane" can come out like that
            if !self.named.is_empty() && self.settled.is_empty() && !better.is_empty() && !has(&better, &names) { better = with_name(&better, &names[0], &self.named) }
            // "hey, dive in, the water's lovely"
            if !self.named.is_empty() && self.settled.is_empty() && others.iter().any(|o| re!(r"(?i)^\W*(?:hey|hi|ok|okay)?\W*(?:dive in|diving|divin\w*)\b").is_match(o).unwrap_or(false)) { self.shared.doubtful.store(true, Relaxed) }
            // "Head died, which hero image": what is there of the name is no name of somebody
            if !self.named.is_empty() && self.settled.is_empty() { for o in others.iter_mut().filter(|o| !has(o, &names) && nearly(o, &names)) { *o = with_name(o, &names[0], &self.named) } }
            // unless the rest came after the pause and is kept for the next sentence
            let more = left_out(&better, &self.theirs);
            if !more.is_empty() { better = format!("{} {more}", better.trim_end_matches(['.', ',', '?'])) }
            if !better.is_empty() { // an empty answer means it only heard noise
                if others.is_empty() { others.push(self.raw.clone()) }
                if has(&seen, &names) { others.push(seen.clone()) } else if before { others.push(format!("{}. {better}", names[0])) }
                *self.shared.others.lock() = others.iter().map(|o| format!("{} {o}", self.settled).trim().to_string()).collect();
                self.better = format!("{} {better}", self.settled).trim().to_string();
                (self.replaced, self.again) = (words(&self.raw), true);
                if sound.len() > SEGMENT * RATE {
                    self.settled = self.better.trim_end_matches('.').to_string();
                    self.since.clear();
                    self.raw.clone_from(&self.settled); // the next look goes on after these
                    (self.replaced, self.foreign) = (words(&self.raw), false);
                }
            }
        } else if sound.len() > SEGMENT * RATE { // talk of others: what comes after it is looked at without it
            self.settled.clone_from(&self.raw);
            self.since.clear();
            (self.sought, self.foreign) = (0, true);
        }
        self.words()
    }

    /// Nobody speaks: hands back what the models do not need now. Doing nothing at all is the rest of it.
    fn rest(&mut self) {
        let quiet = self.now - self.spoke;
        if self.rested == 0 && quiet > TIDY {
            self.rested = 1;
            let _ = self.turn.tidy();
        } else if self.rested == 1 && quiet > REST {
            self.rested = 2;
            speech::rest(&model());
        }
    }

    fn finish(&mut self) {
        let (mut text, forced) = (std::mem::take(&mut self.text), self.forced);
        let mut keep = vec![];
        if self.flushed { // the next sentence may already have begun
            let first = self.after.iter().position(|b| !b.1.is_nan()).unwrap_or(self.after.len());
            let from = first.min(self.after.len().saturating_sub(4)).saturating_sub(12);
            keep = self.after.split_off(from);
        } else {
            text = self.improve();
        }
        // a short word that came after the pause, such as the "T" of "press control ... T", is over by now, and no voice would bring it back
        let short = self.shared.expecting.load(Relaxed) && !forced && {
            let word: Vec<f64> = keep.iter().map(|b: &Block| b.1).collect();
            voiced(&word) >= 3 && word.last().is_some_and(|b| b.is_nan()) && level(last(&self.loud, 160)) - level(&word) < 16.0
        };
        if !text.is_empty() && (forced || self.again) { self.own = level(last(&self.loud, 160)) }
        let heard = self.since.concat();
        let heard = heard[heard.len().saturating_sub(6 * RATE)..].to_vec();
        self.reset(keep);
        if short {
            self.on = true;
            let blocks: Vec<Block> = self.ring.drain(..).collect();
            self.stretch(&blocks);
            self.since.extend(blocks.iter().map(|b| b.0.clone()));
        }
        if !text.is_empty() {
            self.ended = self.now;
            self.before = (heard, text.clone());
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

    /// The words there were so many blocks ago, as far as they were looked at.
    fn own_words(&self, ago: usize) -> String {
        let own = self.grew.iter().rev().find(|g| g.0 <= self.loud.len().saturating_sub(ago) + 16).map_or(0, |g| g.1);
        self.raw.split_whitespace().take(own).collect::<Vec<_>>().join(" ")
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
            // a word or two are too short to know a voice by, and a loud "Hey Dive" is often followed by calmer words
            if voiced(before) < 25 && (!self.named.is_empty() || own - other < less + 6.0) { continue }
            let (fell, sounded) = match self.fell {
                Some(f) if f.0.abs_diff(at) <= 12 => f,
                _ => (at, self.sounded(n - at)),
            };
            self.fell = Some((fell, sounded));
            if sounded < 0.5 && (n - fell) as f64 * STEP < HOLDS {
                return 0;
            }
            // in the middle of a sentence it takes more to be somebody else
            if self.same_voice(fell, if sounded < 0.6 { SAME / 2.0 } else { SAME }, sounded < 0.9 && n - fell < 62) { return 0 }
            // "the Nimbus charges keep landing under office" asks for nothing yet
            if n - fell < 62 && !dive_words::intent::requests(&dive_words::intent::strip_wake(&self.own_words(n - fell)).1) { return 0 }
            // "and drop the", and then softly "fan to forty percent": the words themselves say that it goes on
            if n - fell < 125 && dive_words::intent::unfinished(&self.own_words(n - fell)) { return 0 }
            self.another = own - other;
            self.set_done(sounded);
            return n - fell;
        }
        self.fell = None;
        let still = self.still as f64 * STEP;
        if still >= NO_WORDS && self.looked_at == n && !self.raw.is_empty() {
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
    /// The voice between two blocks of this sentence, as far back as it is kept.
    fn part(&self, from: usize, upto: usize) -> Vec<f32> {
        let start = self.loud.len() - self.tail.len();
        self.tail.iter().zip(&self.loud[start..]).take(upto.saturating_sub(start)).skip(from.saturating_sub(start)).filter(|b| !b.1.is_nan()).flat_map(|b| b.0.iter().copied()).collect()
    }
    /// Whether the last blocks, from there on, are the person who spoke before. unsure: the answer when that person has said too little to be told apart.
    fn same_voice(&mut self, from: usize, enough: f64, unsure: bool) -> bool {
        let n = self.loud.len();
        if let Some((at, upto, like)) = self.compared && at.abs_diff(from) <= 12 && n - upto < 10 { return like >= enough }
        let Some(voice) = &self.voice else { return false };
        // people trail off, "what's the ... password", so a soft end is theirs until there is enough of it to tell the voice
        let Some(b) = voice.print(&self.part(from, n)) else { return true };
        let Some(a) = voice.print(&self.part(0, from)) else { return unsure };
        let like = voice::alike(&a, &b);
        self.compared = Some((from, n, like));
        like >= enough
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
        let n = self.loud.len();
        if self.louder.is_none_or(|l| l.0 >= n) {
            let (now, before) = (last(&self.loud, 12), last(but_last(&self.loud, 12), 160));
            if voiced(before) < 32 || voiced(now) < 9 || level(now) - level(before) < LOUDER {
                self.louder = None;
                return false;
            }
            let (over, mut perhaps) = (level(before) + LOUDER / 2.0, false);
            if self.named.is_empty() {
                let sound = last(&self.since, OPENING).concat();
                let heard = self.model.listen(&sound).ok();
                let plain = heard.as_ref().and_then(|h| self.model.write(h, "", "").ok()).unwrap_or_default();
                let found = glance(&self.model, &sound, &(self.calls.name)(), &plain, heard.as_ref());
                if (self.calls.name)().contains(&found.named) { (self.first, self.begins) = (format!("{},", found.named), self.since.len().saturating_sub(OPENING) + found.at) }
                perhaps = found.named.is_empty() && has(&found.seen, &(self.calls.name)());
                self.named = found.named;
            }
            let follows = self.follows();
            if perhaps { self.maybe = self.now } // what comes may still be for Dive
            self.louder = Some((n - 12, over, !self.named.is_empty() || follows || !self.raw.is_empty() && (self.calls.worth)(&self.words(), false)));
        }
        let Some((at, over, theirs)) = self.louder else { return false };
        // people lean in, or get to the part that matters. A second of it tells whether it is the same voice, a pause does not wait for that
        if !theirs && voiced(&self.loud[at..]) < 28 && voiced(last(&self.loud, 4)) > 0 { return false }
        self.louder = None;
        let like = self.voice.as_ref().and_then(|v| Some(voice::alike(&v.print(&self.part(0, at))?, &v.print(&self.part(at, n))?)));
        if theirs || like.is_some_and(|l| l >= SAME) { // may be them all along: every word stays, only the measure is new
            self.loud[..at].fill(f64::NAN);
            return false;
        }
        let recent: Vec<Block> = self.tail.iter().cloned().zip(last(&self.loud, self.tail.len()).iter().copied()).collect();
        let near: Vec<bool> = recent.iter().map(|b| b.1 > over).collect();
        let mut first = near.len().saturating_sub(12);
        while first > 0 && near[first.saturating_sub(12)..first].iter().filter(|n| **n).count() >= 3 { // back to their first word
            first -= 1;
        }
        first += near[first..].iter().position(|n| *n).unwrap_or(0);
        // a "Hey Dive" in the same breath may have been calmer
        let loudest = first;
        let breath = (first.saturating_sub(40)..first).rev().take_while(|i| !recent[*i].1.is_nan()).last();
        first = breath.unwrap_or(first);
        let nothing: Arc<[f32]> = silence(BLOCK).into();
        let mut keep = vec![(nothing, f64::NAN); 3];
        // the calmer part is kept without its loudness: it is no measure for what comes
        keep.extend(recent.iter().enumerate().skip(first.saturating_sub(3)).map(|(i, b)| (b.0.clone(), if i < loudest { f64::NAN } else { b.1 })));
        self.reset(keep);
        true
    }

    fn gain(&mut self, chunk: &[f32]) -> f32 {
        let loud = loudness(chunk);
        // whoever was loud has stopped, and the next one may sit at the other end of the room
        self.below = if loud > self.top - 12.0 { 0 } else { self.below + 1 };
        self.top = (self.top - if self.below > 47 { 0.12 } else { 0.03 }).max(loud);
        if self.lately.len() >= 94 { self.lately.pop_front(); }
        self.lately.push_back(loud);
        let mut v: Vec<f64> = self.lately.iter().copied().collect();
        let tenth = v.len() / 10;
        let floor = *v.select_nth_unstable_by(tenth, f64::total_cmp).1;
        10f64.powf((GAIN.0 - self.top).min(GAIN.1 - floor).clamp(0.0, GAIN.2) / 20.0) as f32
    }
    /// One 32 ms block. Separate from the microphone so recordings can be tested. now: the time in seconds.
    pub fn process(&mut self, chunk: &[f32], now: f64) {
        self.now = now;
        (self.calls.on_level)((strength(chunk) * 9.0).min(1.0));
        let gain = self.gain(chunk);
        if gain > 1.05 { self.vad.accept_waveform(&chunk.iter().map(|s| (s * gain).clamp(-1.0, 1.0)).collect::<Vec<_>>()) } else { self.vad.accept_waveform(chunk) }
        let mut voice = self.vad.detected();
        while !self.vad.is_empty() {
            self.vad.pop();
        }
        let (heard, mut loud) = (voice, if voice { loudness(chunk) } else { f64::NAN });
        let (held, sound): (bool, Arc<[f32]>) = (self.shared.held.load(Relaxed), chunk.into());
        if voice && voiced(&self.loud) >= 6 && loud < level(last(&self.loud, 160)) - SILENT {
            (loud, voice) = (f64::NAN, self.forced); // the detector lags a little behind the end of a word
        }
        if heard {
            self.quiet_yet.clear();
        } else {
            self.quiet_yet.push_back(sound.clone());
            if self.quiet_yet.len() > 16 && let Some(of) = self.quiet_yet.pop_front() {
                if self.room.len() >= ROOM / BLOCK { self.room.pop_front(); }
                self.room.push_back(of);
            }
        }
        let mut blocks = vec![(sound, loud)];
        if held && !self.forced {
            self.forced = true;
            if !self.on {
                self.on = true;
                self.ring.clear();
            }
        }
        if !self.on {
            if self.ring.len() >= self.ring_size {
                self.ring.pop_front();
            }
            self.ring.extend(blocks.drain(..));
            if !voice {
                return self.rest();
            }
            self.on = true;
            blocks = self.ring.drain(..).collect();
        }
        (self.spoke, self.rested) = (now, 0);
        self.long += STEP;
        let (mut talking, mut short) = (Some(voice), false);
        if self.flushed {
            self.after.append(&mut blocks);
            talking = if voice && !self.forced { self.back() } else { Some(voice) };
            short = !voice && self.another == 0.0 && self.one_word();
            if talking == Some(true) || short { // they went on: put back the start of the word, or all of it when it was them all along
                let first = self.after.iter().position(|b| !b.1.is_nan()).unwrap_or(0);
                let other = self.another != 0.0;
                blocks = std::mem::take(&mut self.after);
                if !other { blocks.drain(..first.saturating_sub(12)); }
                (self.flushed, self.wait, self.looked) = (false, None, false);
                (self.another, self.fell, self.still) = (0.0, None, 0);
            }
        }
        self.quiet = if talking == Some(true) { 0.0 } else if short { VAD_HANGOVER + STEP } else { self.quiet.max(if heard { 0.0 } else { VAD_HANGOVER }) + STEP };
        self.shared.spoke.store((now - f64::from_bits(self.shared.waits.load(Relaxed)) - self.quiet).to_bits(), Relaxed);
        let mut ended = false;
        if !self.flushed {
            self.stretch(&blocks);
            if !self.forced && self.new_voice() {
                self.on = true;
                blocks = self.ring.drain(..).collect();
                self.stretch(&blocks);
            }
            self.since.extend(blocks.iter().map(|b| b.0.clone()));
            let ago = if voice && !self.forced { self.somebody_else() } else { 0 };
            let paused = ago > 0 || !voice && self.quiet >= PAUSE;
            self.theirs.clear();
            if ago > 0 { // the end of the sentence was a moment ago. What came since is kept apart, in case it was them after all
                ended = self.another == NOT_WORDS;
                let from = self.tail.len().saturating_sub(ago);
                self.theirs = self.own_words(ago);
                self.after = self.tail.drain(from..).zip(last(&self.loud, ago).iter().copied()).collect();
                self.since.truncate(self.since.len().saturating_sub(ago));
                self.loud.truncate(self.loud.len().saturating_sub(ago));
                self.quiet = ago as f64 * STEP;
            }
            let text = if !paused {
                // without a pause for long, on a PC that is too slow for a look meanwhile
                if self.takes() > LATE && self.since.len() * BLOCK > EVERY * RATE { self.improve(); }
                if voice { self.look() }
                self.words()
            } else if ago == 0 && !self.forced {
                // the voice is judged while the words are heard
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
                if !text.is_empty() || self.shared.expecting.load(Relaxed) { self.set_done(done.unwrap_or(0.0)) }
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
    /// somebody else sits in another room now
    anew: bool,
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
        let inbox = Inbox { audio: VecDeque::new(), last: Instant::now(), open: false, mic, lost: false, woken: false, anew: false, close: false };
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
    /// A one-word answer may come, such as "yes".
    pub fn set_expecting(&self, on: bool) {
        self.shared.expecting.store(on, Relaxed);
    }
    /// How the last words sounded the second time, for the model to compare. Where the two differ, one of them may make more sense.
    pub fn other(&self) -> String {
        self.shared.others.lock().first().cloned().unwrap_or_default()
    }
    /// All the other hearings, the likeliest first.
    pub fn others(&self) -> Vec<String> {
        self.shared.others.lock().clone()
    }
    /// How finished the voice sounded at the last pause, 0 to 1.
    pub fn done(&self) -> f64 {
        f64::from_bits(self.shared.done.load(Relaxed))
    }
    /// The name at the beginning of the last words may have been something else, such as "Hey Dave".
    pub fn doubtful(&self) -> bool {
        self.shared.doubtful.load(Relaxed)
    }
    /// Speaker voice the last words were.
    pub fn speaker(&self) -> Speaker {
        *self.shared.speaker.lock()
    }
    /// The last words were theirs for certain, so Dive knows their voice better from now on.
    pub fn learn(&self) {
        self.shared.learn();
    }
    /// Whoever said the last words called Dive, so it answers to them now.
    pub fn called(&self) {
        self.shared.called();
    }
    /// Whoever said the last words may have called Dive. It turns out later, when others may have spoken since: did_call.
    pub fn perhaps_called(&self) {
        *self.shared.perhaps.lock() = self.shared.last.lock().clone().filter(|l| l.1 >= 1.5);
    }
    pub fn did_call(&self) {
        if let Some(voice) = self.shared.perhaps.lock().take() { *self.shared.caller.lock() = Some(voice) }
    }
    /// Where the prints of their voice are kept. None: nowhere, and what was known is forgotten.
    pub fn keep_voice(&self, file: Option<PathBuf>) {
        let mut mine = self.shared.mine.lock();
        match file { Some(f) => *mine = Mine::open(f), None => mine.forget() }
    }
    /// As if Dive had just been started: nothing is known of the room and of who speaks in it.
    pub fn begin_anew(&self) {
        self.wake(|i| { i.anew = true; i.audio.clear() });
    }
    /// When the last of their voice came in, by the clock, and how many seconds of sound are waiting to be heard.
    pub fn spoke(&self) -> (f64, f64) { (f64::from_bits(self.shared.spoke.load(Relaxed)), f64::from_bits(self.shared.waits.load(Relaxed))) }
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
            ended(t, Duration::from_secs(3));
        }
    }
}
/// Waits for its end, but not forever: while macOS asks whether Dive may use the microphone, or a driver hangs, the thread is stuck in there, and Dive could not be quit. False: it was left to itself.
fn ended(t: thread::JoinHandle<()>, most: Duration) -> bool {
    let until = Instant::now() + most;
    while !t.is_finished() {
        if Instant::now() >= until { return false }
        thread::sleep(Duration::from_millis(5));
    }
    t.join().is_ok()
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
            if std::mem::take(&mut inbox.anew) { l.forget() }
            let lost = std::mem::take(&mut inbox.lost) || inbox.last.elapsed() > STALE;
            (inbox.open, inbox.mic.clone(), lost)
        };
        let want = open || l.shared.held.load(Relaxed) || l.forced;
        if stream.as_ref().is_some_and(|s| !want || lost || s.1 != mic) {
            stream = None;
            (l.calls.on_level)(0.0);
            if !want { // nobody listens now, so nothing is kept ready either
                let _ = l.turn.tidy();
                speech::rest(&model());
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
            let (block, waits) = {
                let mut inbox = door.0.lock();
                if inbox.close { return } // whoever closes Dive does not wait for what has piled up here
                (inbox.audio.pop_front(), inbox.audio.len())
            };
            let Some(block) = block else { break };
            l.shared.waits.store((waits as f64 * STEP).to_bits(), Relaxed);
            if catch_unwind(AssertUnwindSafe(|| l.process(&block, now()))).is_err() {
                l.reset(vec![]); // one bad sentence must never make Dive deaf
            }
        }
        if l.forced && !l.shared.held.load(Relaxed) && stream.is_none() && l.on {
            l.finish();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Dive hung when it was told to quit while macOS still asked for the microphone.
    #[test]
    fn a_thread_that_is_stuck_does_not_keep_dive_from_ending() {
        let (answer, asked) = std::sync::mpsc::channel::<()>();
        let begun = Instant::now();
        assert!(!ended(thread::spawn(move || { let _ = asked.recv(); }), Duration::from_millis(100)), "it is still being asked");
        assert!(ended(thread::spawn(|| thread::sleep(Duration::from_millis(50))), Duration::from_secs(3)), "this one ends by itself");
        assert!(begun.elapsed() < Duration::from_secs(1));
        drop(answer);
    }
}
