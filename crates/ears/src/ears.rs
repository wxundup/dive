//! Listens all the time, on this PC. Audio is never stored and never sent anywhere.
//!
//! A tiny voice detector watches the microphone. Speech recognition only runs while someone is talking.
//! Three NVIDIA models share the work. Nemotron streams the words while they are spoken. At every pause, two versions of Parakeet, which make about
//! half as many mistakes, hear the whole sentence again. They slip up in different places, so together they do better than either: see settle().
//! They are given the names on the screen as hints.
//!
//! A slow PC falls behind with that, by eight seconds on an old laptop. There a small Parakeet hears the sentence at its pauses, and of the big models only the one of Cohere is
//! open, or none: see light and speech::Speed.
//!
//! Three things tell when a sentence is over: the voice itself (turn.rs), the words so far (intent::silence_needed), and how loud their own words
//! were. A video, a game or somebody across the room is quieter than that, so it neither keeps the sentence open nor gets into it.
use std::collections::{HashSet, VecDeque};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
use std::sync::{Arc, OnceLock};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::thread;
use std::time::{Duration, Instant};

use dive_types::{Fault, Result, failed, now, re};
use dive_words::intent::{OVER, silence_needed};
use dive_words::judge;
use dive_words::wake::like;
use parking_lot::{Condvar, Mutex};
use sherpa_onnx::{OfflineRecognizer, OnlineRecognizer, OnlineStream, SileroVadModelConfig, VadModelConfig, VoiceActivityDetector};

use crate::nano::{Nano, Sound};
use crate::turn::Turn;
use crate::voice::{self, Mine, Print, Voice, Speaker};
use crate::speech::Speed;
use crate::{mic, speech, turn};

/// how strongly names on the screen are preferred over words that sound like them
pub const HINT: f32 = 2.5;
pub const MAX_HINTS: usize = 150;
/// seconds; at a pause after this much, the words so far are settled, so a long sentence does not get slower
pub const SEGMENT: usize = 8;
pub const RATE: usize = 16000;
/// How strongly the name of Dive is preferred when only that is asked. The small model asks at every pause and may be wrong, the best one confirms it: of
/// 102 strangers in noisy rooms it knew 99, and 5 of 48 sentences made to sound alike became the name, such as "Hey Dave". On a slow PC the small one is alone.
const MAYBE: f32 = 6.0;
/// How likely the name has to be for the model of Cohere, a logarithm, see sure_of(). On 175 sentences of strangers, each in two parts of the noise of their room, 23 of 350 were
/// below the first and 4 below the second. Of 144 made to sound alike three were above the first, all of them "Hey Di" or "Hey Diane", and "Hey Dad" is between the two.
const NAMED: f64 = -6.5;
const DOUBT: f64 = -12.0;
/// Below this the others have a say as well. Of 353 calls of Dive in noisy rooms 49 are between this and NAMED, and in 10 of those another model wrote "Hey Dad" or the like. "Hey Diane,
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
/// decibels: a few words this much quieter than their last sentence are not theirs
const FARTHER: f64 = 9.0;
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

/// How far apart two hearings are: 0 the same words, 1 nothing in common.
fn apart(a: &str, b: &str) -> f64 {
    // one model writes 34 where another writes thirty four
    let number = |w: &str| w.contains(|c: char| c.is_ascii_digit()) || re!(r"^(?:one|two|three|four|five|six|seven|eight|nine|ten|eleven|twelve|\w+teen|twenty|thirty|forty|fifty|sixty|seventy|eighty|ninety|hundred|thousand|half|point)$").is_match(w).unwrap_or(false);
    let bare = |s: &str| s.split_whitespace().map(|w| w.chars().filter(|c| c.is_alphanumeric()).collect::<String>().to_lowercase()).filter(|w| !w.is_empty() && !number(w)).collect::<Vec<_>>();
    let (a, b) = (bare(a), bare(b));
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, x) in a.iter().enumerate() {
        let mut before = std::mem::replace(&mut row[0], i + 1);
        for (j, y) in b.iter().enumerate() {
            let new = (row[j + 1] + 1).min(row[j] + 1).min(before + usize::from(x != y));
            before = std::mem::replace(&mut row[j + 1], new);
        }
    }
    row[b.len()] as f64 / a.len().max(b.len()).max(1) as f64
}
/// (the words to use, the other hearings, the likeliest first). The first is the best one, but in a noisy room it sometimes makes up a sentence. When the next two are close to
/// each other and far from it, one of them has it. The rest have no vote: with theirs more words came out wrong.
pub fn agree(first: String, others: Vec<String>) -> (String, Vec<String>) {
    let mut others: Vec<String> = others.into_iter().filter(|o| !o.is_empty()).collect();
    if others.len() < 2 {
        let (first, other) = settle(first, others.pop().unwrap_or_default());
        return (first, if other.is_empty() { vec![] } else { vec![other] });
    }
    let off = (apart(&first, &others[0]) + apart(&first, &others[1])) / 2.0;
    let use_it = cut_short(&first, &others[0]) || off > apart(&others[0], &others[1]) + 0.2;
    let other = others.remove(0);
    let (words, next) = if use_it { (other, first) } else { (first, other) };
    if !next.is_empty() { others.insert(0, next) }
    (words, others)
}

/// "When did we left?" for "when did we last speak to Dana? And": the same beginning, and then it gives up in the noise.
pub fn cut_short(first: &str, other: &str) -> bool {
    let bare = |s: &str| judge::plain(&dive_words::intent::strip_wake(s).1).split_whitespace().map(String::from).collect::<Vec<_>>();
    // the other may have the name as "A dive"
    let (a, b) = (bare(first), bare(other));
    a.len() > 1 && (0..=2).any(|skip| b.len() >= a.len() + skip + 3 && like(&a.join(" "), &b[skip..skip + a.len()].join(" ")) >= 0.75)
}

/// After a long pause in the middle the careful models sometimes stop, while the streaming one has the rest: "Insert after ... the word house".
pub fn stopped_early(better: &str, streamed: &str) -> bool {
    let bare = |s: &str| s.split_whitespace().map(|w| w.trim_matches(|c: char| !c.is_alphanumeric()).to_lowercase()).filter(|w| !w.is_empty()).collect::<Vec<_>>();
    let (b, s) = (bare(better), bare(streamed));
    !b.is_empty() && s.len() > b.len() + 1 && s.starts_with(&b)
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
    /// what Dive is called, for the same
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
            hints: Box::new(Vec::new),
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

/// The streaming model and the two careful ones. On a slow PC only the first of the careful ones.
struct Big {
    careful: Nano,
    rest: Option<(OnlineRecognizer, OfflineRecognizer)>,
}
impl Big {
    fn there() -> bool {
        folders().iter().all(|f| f.join(speech::PARTS[0]).exists())
    }
    /// The one of Cohere alone.
    fn one() -> Result<Self> {
        let [_, _, folder] = folders();
        let _ = speech::prepare(&folder);
        let careful = Nano::new(&folder, thread::available_parallelism().map_or(2, |n| n.get() / 2).clamp(1, 4))?;
        careful.write(&careful.listen(&silence(RATE))?, "", "")?;
        Ok(Self { careful, rest: None })
    }
    /// Opens them side by side and lets each hear a second of nothing, so that the first word is not slower than the others.
    fn open() -> Result<Self> {
        let [stream, v3, nano] = folders();
        for folder in [&stream, &v3, &nano] {
            let _ = speech::prepare(folder); // one after the other, because each takes 1.2 GB of memory for 2 s. Only the first time
        }
        let cores = thread::available_parallelism().map_or(4, |n| n.get());
        let threads = (cores / 4).clamp(2, 6) as i32;
        let (rec, first, second) = thread::scope(|s| {
            let rec = s.spawn(|| -> Result<OnlineRecognizer> {
                let rec = speech::streaming(&stream, 4)?;
                feed(&rec, &mut (Some(rec.create_stream()), String::new()), &silence(RATE));
                Ok(rec)
            });
            let first = s.spawn(|| -> Result<Nano> {
                let model = Nano::new(&nano, threads as usize)?;
                model.write(&model.listen(&silence(RATE))?, "", "")?;
                Ok(model)
            });
            let second = s.spawn(|| -> Result<OfflineRecognizer> {
                let model = speech::careful(&v3, threads, HINT)?;
                hear(&model, &silence(RATE), "");
                Ok(model)
            });
            (rec.join(), first.join(), second.join())
        });
        Ok(Self { careful: first.map_err(broke)??, rest: Some((rec.map_err(broke)??, second.map_err(broke)??)) })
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
    /// what the small model takes for a second of sound, as it was last measured
    pace: f64,
    /// seconds the streaming model worked on this sentence, and seconds of sound it got
    worked: (f64, f64),
    /// when to look next whether the PC is faster again
    look: f64,
    /// None on a slow PC, until it turns out to be fast
    big: Option<Big>,
    opening: Option<thread::JoinHandle<Result<Big>>>,
    /// None when it is missing: then there are only the big ones
    small: Option<OfflineRecognizer>,
    /// the small one again, to ask for the name
    ask: Option<OfflineRecognizer>,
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
    /// how much of `since` the name was looked for in
    sought: usize,
    /// what the small model made of the beginning, when the name was in it but not certain. A long sentence is heard anew at every pause, its beginning is not
    glimpsed: String,
    /// so many blocks of `since` were talk of others, before the name
    begins: usize,
    /// that talk is gone, but its words are still among the streamed ones
    skipped: bool,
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
    /// how many words were streamed by which block
    grew: Vec<(usize, usize)>,
    /// the streamed words that are theirs, when somebody else went on
    theirs: String,
    /// from which block on it was much louder than before, how loud that was, and whether what came before was for Dive. Whose voice it is cannot be told yet
    louder: Option<(usize, f64, bool)>,
    /// the room without a voice, about as much as pushes the last word out
    room: VecDeque<Arc<[f32]>>,
    /// what may still turn out to be the beginning of a word, which the detector notices late
    quiet_yet: VecDeque<Arc<[f32]>>,
    /// blocks without a new word
    still: usize,
    stuck: f64,
    /// how often in this sentence the model turned out to be only behind
    behind: usize,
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
/// Where the models are: the streaming one, and the two careful ones.
pub fn folders() -> [PathBuf; 3] {
    ["nemotron-speech-streaming-en-0.6b", "parakeet-tdt-0.6b-v3", "cohere-transcribe-2.0-nano"].map(folder)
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
    // For each of our threads ONNX Runtime remembers which of its own did which share of the work, whatever model that was for. After another model two shares can wait
    // for the same one, and as the others sleep nobody takes one over: 1.12 s of sound then took 0.23 s instead of 0.14 s, each time. A new thread remembers nothing.
    while rec.is_ready(stream) {
        thread::scope(|s| { s.spawn(|| rec.decode(stream)); });
    }
    if ready && let Some(r) = rec.get_result(stream) {
        utt.1 = r.text.trim().to_string();
    }
    ready
}
fn hear(model: &OfflineRecognizer, sound: &[f32], names: &str) -> String {
    hear_when(model, sound, names).0
}
/// The words, and for each letter the second at which its piece begins.
fn hear_when(model: &OfflineRecognizer, sound: &[f32], names: &str) -> (String, Vec<f32>) {
    let s = model.create_stream_with_hotwords(names);
    s.accept_waveform(RATE as i32, sound);
    model.decode(&s);
    let Some(r) = s.get_result() else { return Default::default() };
    let when: Vec<f32> = r.tokens.iter().zip(r.timestamps.unwrap_or_default()).flat_map(|(t, at)| std::iter::repeat_n(at, t.replace('▁', " ").len())).collect();
    let text = r.text.trim();
    let skipped = when.len().saturating_sub(text.len());
    (text.to_string(), when.into_iter().skip(skipped).collect())
}

/// Three models hear the sentence again. small: None when there is none. raw: what was streamed, if it is the same sentence. first: what it certainly begins with.
struct Again<'a> { big: Option<&'a Big>, second: Option<&'a OfflineRecognizer>, small: Option<&'a OfflineRecognizer>, raw: &'a str, whole: bool }
type Both = (String, String);
impl Again<'_> {
    /// What the second and the small one hear. On a slow PC nothing more: what the small one heard is there already.
    fn others(&self, sound: &[f32], names: &str) -> Both {
        let Some(second) = self.second else { return Default::default() };
        thread::scope(|s| {
            let small = s.spawn(|| self.small.map(|m| hear(m, sound, names)).unwrap_or_default());
            let second = hear(second, sound, names);
            (second, small.join().unwrap_or_default())
        })
    }
    /// (words, other hearings)
    fn settle(&self, sound: &[f32], heard: Option<&Sound>, (mut second, small): Both, first: &str) -> (String, Vec<String>) {
        let Some(big) = self.big else { return Default::default() };
        let careful = heard.and_then(|h| big.careful.write(h, "", first).ok()).unwrap_or_default();
        if careful.is_empty() && second.is_empty() { return Default::default() }
        if let Some(m) = self.second && swamped(&second, if careful.is_empty() { self.raw } else { &careful }) { second = hear(m, sound, "") }
        agree(careful, vec![second, small, if self.whole { self.raw.into() } else { String::new() }])
    }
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
    /// What the small model makes of the beginning of their talk, with the name as a strong hint: "He died" is how a stranger's "Hey Dive" comes out of a noisy room, and sometimes
    /// the streaming model has no words at all. The name is only in it when it may have been said.
    seen: String,
    /// empty unless it is certain that they said the name: the name, or what was heard with the name somewhere in it
    named: String,
    /// certain, but not by much
    weak: bool,
    /// so many blocks into the sound the name begins
    at: usize,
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
/// raw: the streamed words. heard: this very sound as the model of Cohere has it.
fn glance<'a>(ask: &Option<OfflineRecognizer>, big: Option<&Big>, sound: &[f32], names: &[String], raw: &str, heard: impl FnOnce() -> Option<&'a Sound>) -> Glance {
    let Some(ask) = ask.as_ref().filter(|_| sound.len() >= 8 * BLOCK) else { return Glance::default() };
    let (mut seen, when) = hear_when(ask, sound, &names.join("/"));
    let none = |seen: String| Glance { seen, ..Glance::default() };
    let Some(big) = big else { return Glance { named: if has(&seen, names) { seen.clone() } else { String::new() }, seen, weak: false, at: 0 } };
    let greeted = |t: &str| re!(r"(?i)^\W*(?:hey|hay|hi|high|ok|okay|yo|hello|a|he|day)\b").is_match(t).unwrap_or(false);
    let onset = Some(onset(sound)).filter(|at| *at >= 12 && sound.len() / BLOCK > at + 30);
    if !has(&seen, names) && onset.is_none() && ![&seen, raw].into_iter().any(|t| greeted(t) || nearly(t, names)) { return none(seen) }
    let Some(heard) = heard() else { return none(seen) };
    let sure = names.iter().map(|n| (sure_of(&big.careful, heard, n), n)).max_by(|a, b| a.0.total_cmp(&b.0));
    let Some((sure, name)) = sure else { return none(seen) };
    if sure >= NAMED { return Glance { seen, named: name.clone(), weak: sure < FIRM, at: 0 } }
    // others were talking right before it: heard once more from where the small one has the name
    let mut sure = sure;
    let low = seen.to_ascii_lowercase();
    let places: Vec<(usize, &String)> = names.iter().flat_map(|n| low.match_indices(&n.to_ascii_lowercase()).map(|m| m.0).collect::<Vec<_>>().into_iter().map(move |i| (i, n))).collect();
    let spots = places.into_iter().rev().take(2).map(|(i, name)| (when.get(i).map_or(0, |t| ((t - 0.25).max(0.0) * RATE as f32) as usize / BLOCK), name));
    // it is often off by half a second in such talk
    let tried: Vec<_> = spots.collect::<Vec<_>>().into_iter().flat_map(|(at, n)| [(at, n), (at + 12, n), (at + 24, n)]).collect();
    for (at, name) in onset.map(|at| (at, name)).into_iter().chain(tried) {
        let Some(from) = sound.get(at * BLOCK..).filter(|s| at >= 4 && s.len() >= 12 * BLOCK) else { continue };
        let Ok(heard) = big.careful.listen(from) else { continue };
        let now = sure_of(&big.careful, &heard, name);
        if now >= NAMED { return Glance { seen, named: name.clone(), weak: now < FIRM, at } }
        sure = sure.max(now);
    }
    if sure < DOUBT { for n in names { seen = seen.replace(n.as_str(), "").trim_matches([' ', ',', '.']).to_string() } } else if !has(&seen, names) { seen = format!("{name}. {seen}") }
    none(seen)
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
    /// like: to listen like such a PC. None: as fast as this one is.
    pub fn with(calls: Calls, like: Option<Speed>) -> Result<Self> {
        let models = dive_types::home().join("models");
        let speed = like.unwrap_or_else(|| match speech::marked(&models) {
            Speed::Fast if !Big::there() => Speed::Fair,
            s => s,
        });
        let only = speed != Speed::Fast;
        let one = speed == Speed::Fair && speech::memory() > 5.5 && folders()[2].join(speech::PARTS[0]).exists();
        if !vad_model().exists() || !turn::model().exists() || !only && !Big::there() || only && !folder(speech::SMALL).join(speech::PARTS[0]).exists() {
            return failed("The speech models are missing. Start Dive again to get them");
        }
        speech::runtime()?;
        let (big, small, turn) = thread::scope(|s| {
            let big = s.spawn(|| if one { Big::one().map(Some) } else { (!only).then(Big::open).transpose() });
            let small = s.spawn(|| {
                let ready = |m: Result<OfflineRecognizer>| m.ok().inspect(|m| { hear(m, &silence(RATE), ""); });
                (ready(speech::small(&models)), ready(speech::careful(&folder(speech::SMALL), 2, MAYBE)))
            });
            let turn = s.spawn(|| Turn::new(&turn::model()));
            (big.join(), small.join(), turn.join())
        });
        let (big, (small, ask), turn) = (big.map_err(broke)??, small.map_err(broke)?, turn.map_err(broke)??);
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
        let known = speech::pieces(&folder(speech::SMALL)).or_else(|_| speech::pieces(&folders()[0]))?.iter().filter_map(|p| p.strip_prefix('▁')).map(str::to_lowercase).collect();
        let (turn, voice) = (Arc::new(turn), Voice::new(&voice::models()).ok());
        let model = turn.clone();
        let mut new = Self {
            judge: Arc::new(move |sound| model.finished(sound).unwrap_or(0.0)),
            calls, shared: Arc::default(), light: only, adapts: like.is_none(), pace: 0.0, worked: (0.0, 0.0), look: f64::INFINITY, big, opening: None, small, ask, turn, voice, vad, top: -90.0, lately: VecDeque::new(), below: 0, maybe: f64::NEG_INFINITY, lone: vec![], known: Arc::new(known),
            utt: None, text: String::new(), forced: false, quiet: 0.0, long: 0.0, flushed: false, wait: None, looked: false,
            raw: String::new(), better: String::new(), settled: String::new(), since: vec![], replaced: 0,
            ring: VecDeque::new(), ring_size: 16, tail: VecDeque::new(), loud: vec![], after: vec![], paused: (0, 0), sought: 0, glimpsed: String::new(), begins: 0, skipped: false, named: String::new(),
            another: 0.0, fell: None, compared: None, louder: None, first: String::new(), grew: vec![], theirs: String::new(), room: VecDeque::new(), quiet_yet: VecDeque::new(), still: 0, stuck: 0.0, behind: 0, ended: 0.0, before: (vec![], String::new()), own: -90.0, again: false, done: 0.0, now: 0.0, spoke: 0.0, rested: 0,
        };
        new.reset(vec![]);
        if new.adapts && let Some(m) = &new.small {
            new.pace = speech::pace(m);
            new.light |= new.pace > speech::PACE.0;
        }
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
        (self.paused, self.sought, self.begins, self.skipped) = ((0, 0), 0, 0, false);
        self.named.clear();
        self.glimpsed.clear();
        self.grew.clear();
        self.first.clear();
        self.theirs.clear();
        (self.another, self.fell, self.compared, self.louder, self.still, self.behind) = (0.0, None, None, None, 0, 0);
    }
    fn set_done(&mut self, done: f64) {
        self.done = done;
        self.shared.done.store(done.to_bits(), Relaxed);
    }
    fn begin(&mut self) {
        self.utt = Some((self.big.as_ref().filter(|_| !self.light).and_then(|b| b.rest.as_ref()).map(|r| r.0.create_stream()), String::new()));
        self.worked = (0.0, 0.0);
    }
    /// Gives sound to the streaming model, see feed().
    fn feed(&mut self, sound: &[f32]) -> bool {
        let (from, mut ready) = (Instant::now(), false);
        if let Some(utt) = &mut self.utt && let Some((rec, _)) = self.big.as_ref().and_then(|b| b.rest.as_ref()) && feed(rec, utt, sound) {
            self.raw.clone_from(&utt.1);
            ready = true;
        }
        self.worked = (self.worked.0 + from.elapsed().as_secs_f64(), self.worked.1 + sound.len() as f64 / RATE as f64);
        ready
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
        self.pace = pace;
        // what is missing for this is downloaded at the next start, when there is room for it
        let speed = speech::speed(pace);
        let whole = self.big.as_ref().is_some_and(|b| b.rest.is_some());
        if !whole && crate::get_models::lacks(crate::get_models::rest(speed), &models, speech::free(&models)).is_some() { return }
        if speed != Speed::Fast { return speech::mark(&models, speed) }
        if pace > speech::PACE.1 { return }
        speech::mark(&models, speed);
        if whole { self.light = false } else if Big::there() { self.opening = Some(thread::spawn(Big::open)) }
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
    /// The careful words, followed by whatever was streamed since.
    fn words(&self) -> String {
        let more: Vec<&str> = self.raw.split_whitespace().skip(self.replaced).collect();
        let better = if more.is_empty() { self.better.as_str() } else { self.better.trim_end_matches('.') };
        format!("{better} {}", more.join(" ")).trim().to_string()
    }

    /// Whether this sentence comes right after what may have been the name alone.
    fn follows(&self) -> bool {
        self.now - self.long - self.maybe < CALLED
    }
    /// Forgets the talk of others before the name, once something came after the name. "Open Notepad, hey Dive" stays as it is.
    fn skip(&mut self) -> bool {
        if self.begins == 0 || self.since.len() < self.begins + 45 { return false }
        self.since.drain(..self.begins);
        self.settled.clear();
        (self.begins, self.sought, self.skipped) = (0, self.sought.saturating_sub(self.begins), true);
        true
    }
    /// What a slow PC has without the big models: the words of the small one, and the name when that one hears it once it expects it.
    fn improve_a_little(&mut self) {
        self.shared.others.lock().clear();
        self.shared.doubtful.store(false, Relaxed);
        self.paused = (words(&self.raw), self.loud.len());
        (self.better, self.replaced, self.again) = (self.raw.clone(), self.paused.0, !self.raw.is_empty());
        let names = (self.calls.name)();
        if !names.is_empty() && self.settled.is_empty() && !self.forced && !has(&self.raw, &names) {
            let sound = self.since.iter().take(OPENING).flat_map(|b| b.iter().copied()).collect::<Vec<_>>();
            let seen = glance(&self.ask, None, &sound, &names, &self.raw, || None).seen;
            let heard: Vec<String> = [self.raw.clone(), seen.clone()].into_iter().filter(|o| !o.is_empty()).collect();
            if has(&seen, &names) && !judge::somebody_else(&heard, heard.len()) {
                self.shared.doubtful.store(true, Relaxed);
                let name = names[0].split_whitespace().last().unwrap_or("");
                let full = with_name(&self.raw, &names[0], &seen);
                let rest = full.get(names[0].len()..).unwrap_or("").trim_start_matches([',', ' ']);
                self.better = if rest.is_empty() { seen.clone() } else { format!("{name} {rest}") };
                *self.shared.others.lock() = heard;
                self.again = true;
            }
        }
        if self.since.len() * BLOCK > SEGMENT * RATE {
            self.settled = self.better.trim_end_matches('.').to_string();
            self.since.clear();
        }
    }
    /// At a pause: hear it again, better.
    fn improve(&mut self) -> String {
        self.shared.others.lock().clear();
        self.shared.doubtful.store(false, Relaxed);
        self.again = false;
        if self.light && (self.big.is_none() || self.pace > speech::WORTH) {
            self.improve_a_little();
            return self.words();
        }
        let (count, blocks) = self.paused;
        self.paused = (words(&self.raw), self.loud.len());
        // one word after a pause, such as "Dive". The streaming model often has nothing for those, and now and then nothing for a whole sentence right after another one
        let voice = voiced(self.loud.get(blocks..).unwrap_or(&[]));
        let missed = self.paused.0 == count && voice >= 4 && if self.raw.is_empty() { self.now - self.long - self.ended < 2.5 } else { voice <= 30 };
        let look = !self.since.is_empty() && !self.forced;
        let meant = |me: &Self, seen: &str| (!me.raw.is_empty() || !seen.is_empty() || me.shared.expecting.load(Relaxed)) && (me.calls.worth)(&if me.raw.is_empty() && me.better.is_empty() { seen.into() } else { me.words() }, me.forced);
        self.skip();
        let sure = !self.since.is_empty() && (missed || !self.named.is_empty() || self.follows() || meant(self, ""));
        if sure && !self.raw.is_empty() {
            (self.calls.on_early)(&self.words(), self.forced);
        }
        // both at once, when it is certain already that they are needed
        let (names, mut sound) = ((self.calls.name)(), self.since.concat());
        let from = self.sought.min(self.since.len());
        let opening = &sound[(from * BLOCK).min(sound.len())..sound.len().min((from + OPENING) * BLOCK)];
        if self.since.len() - from >= OPENING { self.sought = self.since.len() } // a scrap is easily misheard, so it is looked at again when there is more
        let hints = spell(&(self.calls.hints)(), &self.known);
        let (ask, big, raw, look) = (&self.ask, self.big.as_ref(), self.raw.as_str(), look && self.named.is_empty());
        let second = big.filter(|_| !self.light).and_then(|b| b.rest.as_ref()).map(|r| &r.1);
        let again = Again { big, second, small: self.small.as_ref(), raw, whole: self.settled.is_empty() };
        // each piece of sound is listened to once, whoever asks first
        let (mut all, begin) = (OnceLock::new(), OnceLock::new());
        let listen = || all.get_or_init(|| big.and_then(|b| b.careful.listen(&sound).ok())).as_ref();
        let whole = from == 0 && sound.len() <= opening.len();
        let first = || if whole { listen() } else { begin.get_or_init(|| big.and_then(|b| b.careful.listen(opening).ok())).as_ref() };
        let (Glance { mut seen, mut named, weak, at }, mut others) = thread::scope(|s| {
            let others = s.spawn(|| sure.then(|| again.others(&sound, &hints)));
            if sure { s.spawn(listen); }
            (if look { glance(ask, big, opening, &names, raw, first) } else { Glance::default() }, others.join().unwrap_or_default())
        });
        if names.contains(&named) {
            (self.first, self.begins) = (format!("{named},"), from + at);
            if self.begins > 0 && self.skip() { (sound, others, all) = (self.since.concat(), None, OnceLock::new()) }
        }
        let (big, raw) = (self.big.as_ref(), self.raw.as_str());
        let second = big.filter(|_| !self.light).and_then(|b| b.rest.as_ref()).map(|r| &r.1);
        let again = Again { big, second, small: self.small.as_ref(), raw, whole: self.settled.is_empty() };
        let listen = || all.get_or_init(|| big.and_then(|b| b.careful.listen(&sound).ok())).as_ref();
        let needed = others.is_some() || !named.is_empty() || has(&seen, &names) || !sound.is_empty() && meant(self, &seen);
        let begins = if self.settled.is_empty() && self.begins == 0 { self.first.as_str() } else { "" };
        let heard = needed.then(|| {
            let others = others.unwrap_or_else(|| thread::scope(|s| { s.spawn(listen); again.others(&sound, &hints) }));
            again.settle(&sound, listen(), others, begins)
        });
        let mut heard = heard;
        // a word or two after a breath are hard to make out alone: "ten eighty" became "I have heard of people". With the sentence they belong to in front of them they are not
        if let Some((better, others)) = &mut heard && !self.light && named.is_empty() && self.settled.is_empty() && voiced(&self.loud) <= SCRAP && !self.before.1.is_empty() && self.now - self.long - self.ended < BREATH && !has(better, &names) {
            let whole = [self.before.0.as_slice(), &self.hush(RATE / 5), &sound].concat();
            let after = big.and_then(|b| b.careful.write(&b.careful.listen(&whole).ok()?, "", "").ok()).and_then(|t| goes_on(&self.before.1, &t, words(better)));
            if let Some(after) = after && judge::plain(&after) != judge::plain(better) { others.insert(0, std::mem::replace(better, after)) }
        }
        // it was as good as certain, but another model wrote somebody's name there, or none but the one that expects it wrote anything like it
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
            // one that was not told to expect the name wrote it all the same: then it was not somebody else's
            let written = others.iter().any(|o| has(o, &names));
            let before = !names.is_empty() && self.settled.is_empty() && self.follows();
            if self.named.is_empty() && has(&seen, &names) && words(&better) < 3 {
                self.lone = std::iter::once(&better).chain(&others).filter(|t| judge::calls_another(t)).cloned().collect();
                self.maybe = if !written && !sounded && judge::somebody_else(&self.lone.iter().chain([&seen]).cloned().collect::<Vec<_>>(), 2) { f64::NEG_INFINITY } else { self.now };
            }
            // only the small one heard it, and the others nobody else's name: written as the everyday word it leaves the question to whoever reads it
            // "Hey Dave" and "Hey Diane" are no less likely what they said
            let greets = re!(r"(?i)^\W*(?:hey|hi|ok|okay|yo|hello)\b").is_match(&better).unwrap_or(false);
            let like = !names.is_empty() && big.is_some() && greets && dive_words::intent::strip_wake(&better).0;
            let after = |n: usize| better.split_whitespace().skip(n).collect::<Vec<_>>().join(" ");
            // every model wrote the same other name, which they do not do for "Hey Dive": "Hey Dad", "Hey Dan" and "Hey Di" are what comes out of that
            // But one who says "Dive" like "Dad" would never be heard, so an order that began so is put to whoever sees the screen
            let order = || has(&seen, &names) && dive_words::intent::requests(&after(2));
            if self.named.is_empty() && !written && judge::somebody_else(&std::iter::once(&better).chain(&others).chain([&seen]).cloned().collect::<Vec<_>>(), 3) && !order() {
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
            if big.is_some() && self.named.is_empty() && has(&better, &names) { self.shared.doubtful.store(true, Relaxed) } // "Hey Diane" can come out like that
            if !self.named.is_empty() && self.settled.is_empty() && !better.is_empty() && !has(&better, &names) { better = with_name(&better, &names[0], &self.named) }
            // "hey, dive in, the water's lovely"
            if !self.named.is_empty() && self.settled.is_empty() && others.iter().any(|o| re!(r"(?i)^\W*(?:hey|hi|ok|okay)?\W*(?:dive in|diving|divin\w*)\b").is_match(o).unwrap_or(false)) { self.shared.doubtful.store(true, Relaxed) }
            // "Head died, which hero image": what is there of the name is no name of somebody
            if !self.named.is_empty() && self.settled.is_empty() { for o in others.iter_mut().filter(|o| !has(o, &names) && nearly(o, &names)) { *o = with_name(o, &names[0], &self.named) } }
            // out of the noise of a room the careful models often make a "Yeah." or a "Thank you." that no other hears
            if self.raw.is_empty() && seen.is_empty() && words(&better) < 4 && look && named.is_empty() { better.clear() }
            // unless the rest came after the pause and is kept for the next sentence
            let more = left_out(&better, &self.theirs);
            if !more.is_empty() { better = format!("{} {more}", better.trim_end_matches(['.', ',', '?'])) }
            if self.after.is_empty() && !self.skipped && stopped_early(&better, &self.raw) {
                better.clone_from(&self.raw);
            }
            if !better.is_empty() { // an empty answer means it only heard noise; the streamed words stay
                if others.is_empty() { others.push(self.raw.clone()) }
                if has(&seen, &names) { others.push(seen.clone()) } else if before { others.push(format!("{}. {better}", names[0])) }
                *self.shared.others.lock() = others.iter().map(|o| format!("{} {o}", self.settled).trim().to_string()).collect();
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
            self.feed(&self.hush(FLUSH));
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
        // a few words much quieter than what they just said are somebody else in the room
        let loud = level(last(&self.loud, 160));
        // but the last words of a sentence are quiet as well: "and Noor reports ... to Sam"
        let goes_on = self.now - self.ended < 2.0 && re!(r"(?i)^\W*(?:to|for|at|on|in|with|and|from|by|of|until|till|before|after|under|into|as)\s+\w").is_match(&text).unwrap_or(false);
        if !forced && !goes_on && self.raw.is_empty() && self.named.is_empty() && words(&text) < 4 && self.now - self.ended < 15.0 && loud < self.own - FARTHER { text.clear() }
        else if !text.is_empty() && (forced || self.again) { self.own = loud }
        let heard = self.since.concat();
        let heard = heard[heard.len().saturating_sub(6 * RATE)..].to_vec();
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

    /// The words there were so many blocks ago. The streaming model writes a word up to half a second after it was said.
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
                let (sound, own) = (last(&self.since, OPENING).concat(), OnceLock::new());
                let found = glance(&self.ask, self.big.as_ref(), &sound, &(self.calls.name)(), &self.raw, || own.get_or_init(|| self.big.as_ref().and_then(|b| b.careful.listen(&sound).ok())).as_ref());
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
                if self.room.len() >= FLUSH / BLOCK { self.room.pop_front(); }
                self.room.push_back(of);
            }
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
        self.shared.spoke.store((now - f64::from_bits(self.shared.waits.load(Relaxed)) - self.quiet).to_bits(), Relaxed);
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
            let mut ago = if voice && !self.forced { self.somebody_else() } else { 0 };
            let paused = ago > 0 || !voice && self.quiet >= PAUSE;
            let (before, was) = (words(&self.raw), self.raw.len()); // a long number is one word that grows
            let nothing = if paused { self.hush(FLUSH) } else { vec![] };
            let mut sound: Vec<&[f32]> = new.as_ref().unwrap_or(&blocks).iter().map(|b| &*b.0).collect();
            if paused {
                sound.push(&nothing);
            }
            let ready = self.feed(&sound.concat());
            // A single short word such as "no" needs a longer push. So does a sentence of which too little is there yet to be worth hearing again: the model works on
            // 1.12 s at a time, which the first push does not always fill up, and "Open Ego Browser" was "Open" and then forgotten
            if paused && (self.raw.is_empty() || !ready && !(self.calls.worth)(&self.words(), self.forced)) {
                self.feed(&nothing);
            }
            if words(&self.raw) > before { self.grew.push((self.loud.len(), words(&self.raw))) }
            if self.raw.len() > was {
                // no words for a while, and the push brought some: the model was only behind, and they are still talking
                if ago > 0 && self.another == NOT_WORDS && self.behind < 3 { (ago, self.another, self.stuck, self.behind) = (0, 0.0, 0.0, self.behind + 1) }
            }
            self.theirs.clear();
            self.still = if voice && !self.light && self.raw.len() == was { self.still + 1 } else { 0 };
            if ago > 0 { // the end of the sentence was a moment ago. What came since is kept apart, in case it was them after all
                ended = self.another == NOT_WORDS;
                let from = self.tail.len().saturating_sub(ago);
                self.theirs = self.own_words(ago);
                self.after = self.tail.drain(from..).zip(last(&self.loud, ago).iter().copied()).collect();
                self.since.truncate(self.since.len().saturating_sub(ago));
                self.loud.truncate(self.loud.len().saturating_sub(ago));
                self.quiet = ago as f64 * STEP;
            }
            if self.light && (paused || self.since.len() * BLOCK > EVERY * RATE) { self.at_once() }
            let text = if !paused {
                if self.light && self.since.len() * BLOCK > EVERY * RATE { self.improve_a_little() } // while they talk on it has no time for more
                self.words()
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
    /// A one-word answer may come, such as "yes". The streaming model misses some of those, so silence from it does not count.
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
        if l.forced && !l.shared.held.load(Relaxed) && stream.is_none() && l.utt.is_some() {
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
