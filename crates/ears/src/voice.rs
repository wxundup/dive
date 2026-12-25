//! Speaker voice is it? Two small models turn a few words into a print of the voice, and two prints of one person lie close together, whatever they say.
//!
//! ResNet34 of WeSpeaker (github.com/wenet-e2e/wespeaker, Apache-2.0) and TitaNet by NVIDIA (CC BY 4.0). Together they make half as many mistakes in a noisy
//! room as either alone: on a second of speech from 26 people they took somebody else for the right one, or the other way round, in 0.7 of 100 cases.
//! They run on this PC, in a few hundredths of a second. No sound is kept, only the prints: rows of numbers in data/voice.json, from which nobody can hear anything.
use std::path::{Path, PathBuf};

use dive_types::{Fault, Result, Value, json};
use sherpa_onnx::{SpeakerEmbeddingExtractor, SpeakerEmbeddingExtractorConfig};

use crate::ears::RATE;
use crate::speech::runtime;

/// seconds of voice below which nothing can be told
const LEAST: f64 = 0.8;
/// seconds of voice a print is kept from
const WORTH: f64 = 1.2;
/// prints it takes until Dive says whose voice it is not, and how many are kept
const KNOWN: usize = 5;
const MOST: usize = 24;
/// from here on it is theirs
const THEIRS: f64 = 0.40;

pub fn models() -> [PathBuf; 2] {
    ["wespeaker-resnet34-lm.onnx", "titanet-large.onnx"].map(|n| dive_types::home().join("models").join(n))
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum Speaker {
    /// too short, or Dive does not know their voice yet
    #[default]
    Unknown,
    Theirs,
    /// may be them, may be somebody else
    Unsure,
    Another,
    /// not whoever called Dive last. Their own voice is not known yet
    NotCaller,
}

/// One for each model.
pub type Print = [Vec<f32>; 2];
fn even(mut v: Vec<f32>) -> Vec<f32> {
    let long = v.iter().map(|x| x * x).sum::<f32>().sqrt().max(1e-9);
    v.iter_mut().for_each(|x| *x /= long);
    v
}
/// How alike two prints are, up to 1.
pub fn alike(a: &Print, b: &Print) -> f64 {
    let one = |i: usize| if a[i].len() == b[i].len() { a[i].iter().zip(&b[i]).map(|(x, y)| (x * y) as f64).sum() } else { 0.0 };
    (one(0) + one(1)) / 2.0
}

pub struct Voice([SpeakerEmbeddingExtractor; 2]);
impl Voice {
    pub fn new(models: &[PathBuf; 2]) -> Result<Self> {
        runtime()?;
        let open = |path: &Path| {
            let about = SpeakerEmbeddingExtractorConfig { model: Some(path.to_string_lossy().into_owned()), num_threads: 1, ..Default::default() };
            if path.is_file() { SpeakerEmbeddingExtractor::create(&about) } else { None }.ok_or(Fault::Failed("A model that knows voices does not open".into()))
        };
        Ok(Self([open(&models[0])?, open(&models[1])?]))
    }
    /// sound: 16 kHz, mono, only where somebody speaks.
    pub fn print(&self, sound: &[f32]) -> Option<Print> {
        if (sound.len() as f64) < LEAST * RATE as f64 { return None }
        let one = |m: &SpeakerEmbeddingExtractor| {
            let s = m.create_stream()?;
            s.accept_waveform(RATE as i32, sound);
            s.input_finished();
            if m.is_ready(&s) { m.compute(&s).map(even) } else { None }
        };
        std::thread::scope(|s| {
            let other = s.spawn(|| one(&self.0[1]));
            Some([one(&self.0[0])?, other.join().ok()??])
        })
    }
}

/// What Dive knows of their voice.
#[derive(Default)]
pub struct Mine {
    file: Option<PathBuf>,
    prints: Vec<Print>,
    /// what all of them have in common
    mean: Print,
    /// how alike their last sentences were to it, which depends on the microphone and the room
    usual: Vec<f64>,
}
impl Mine {
    pub fn open(file: PathBuf) -> Self {
        let read = || -> Option<Value> { serde_json::from_slice(&std::fs::read(&file).ok()?).ok() };
        let got = read().unwrap_or_default();
        let row = |v: &Value| v.as_array().map(|a| a.iter().filter_map(|x| Some(x.as_f64()? as f32)).collect::<Vec<f32>>()).unwrap_or_default();
        let prints = got["prints"].as_array().into_iter().flatten().map(|p| [row(&p[0]), row(&p[1])]).filter(|p| p.iter().all(|v| !v.is_empty())).collect();
        let mut new = Self { file: Some(file), prints, usual: row(&got["usual"]).into_iter().map(f64::from).collect(), ..Default::default() };
        new.settle();
        new
    }
    fn settle(&mut self) {
        self.mean = [0, 1].map(|i| {
            let long = self.prints.first().map_or(0, |p| p[i].len());
            even((0..long).map(|k| self.prints.iter().map(|p| p[i].get(k).copied().unwrap_or(0.0)).sum()).collect())
        });
    }
    fn save(&self) {
        let Some(file) = &self.file else { return };
        let _ = file.parent().map(std::fs::create_dir_all);
        let part = file.with_extension("part");
        if std::fs::write(&part, json!({"prints": self.prints, "usual": self.usual}).to_string()).is_ok() { let _ = std::fs::rename(&part, file); }
    }
    pub fn knows(&self) -> bool { self.prints.len() >= KNOWN }
    /// secs: how long the voice was heard.
    pub fn whose(&self, print: &Print, secs: f64) -> Speaker {
        if !self.knows() || secs < LEAST { return Speaker::Unknown }
        let like = alike(print, &self.mean);
        // the longer it is, the more of the voice there is in it. Some microphones and rooms make all of it less alike
        let limit: f64 = if secs < 1.4 { 0.20 } else if secs < 2.0 { 0.25 } else { 0.30 };
        let mut usual = self.usual.clone();
        usual.sort_by(f64::total_cmp);
        let usual = usual.get(usual.len() / 2).copied().unwrap_or(1.0);
        if like >= THEIRS.min(usual * 0.75) { Speaker::Theirs } else if like < limit.min(usual * 0.5) { Speaker::Another } else { Speaker::Unsure }
    }
    /// This was them for certain, or as good as: they called Dive by its name, or held the key.
    pub fn learn(&mut self, print: Print, secs: f64) {
        if secs < WORTH || self.whose(&print, secs) == Speaker::Another { return }
        if self.knows() {
            self.usual.push(alike(&print, &self.mean));
            let over = self.usual.len().saturating_sub(MOST);
            self.usual.drain(..over);
        }
        self.prints.push(print);
        if self.prints.len() > MOST { self.prints.remove(0); }
        if self.prints.len() == KNOWN {
            // one that is like none of the others was somebody else
            let odd: Vec<bool> = self.prints.iter().enumerate().map(|(i, a)| {
                let mut all: Vec<f64> = self.prints.iter().enumerate().filter(|b| b.0 != i).map(|b| alike(a, b.1)).collect();
                all.sort_by(f64::total_cmp);
                all[all.len() / 2] < 0.3
            }).collect();
            let mut at = odd.iter();
            self.prints.retain(|_| at.next() == Some(&false));
        }
        self.settle();
        self.save();
    }
    pub fn forget(&mut self) {
        if let Some(f) = &self.file { let _ = std::fs::remove_file(f); }
        *self = Self { file: self.file.take(), ..Default::default() };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// A made-up voice: `who` is the direction, `off` how far this sentence is from it.
    fn print(who: usize, off: f32, n: usize) -> Print {
        [0, 1].map(|i| {
            let mut v = vec![0.0; 40];
            v[who] = 1.0;
            v[10 + (n * 7 + i) % 30] = off;
            even(v)
        })
    }
    #[test]
    fn it_learns_one_voice_and_keeps_out_the_others() {
        let folder = std::env::temp_dir().join(format!("dive_voice_{}", std::process::id()));
        let file = folder.join("voice.json");
        let mut mine = Mine::open(file.clone());
        for n in 0..KNOWN {
            assert_eq!(mine.whose(&print(1, 0.0, 0), 3.0), Speaker::Unknown, "nobody is turned away before the voice is known");
            mine.learn(print(0, 0.8, n), 2.0);
        }
        assert!(mine.knows());
        assert_eq!(mine.whose(&print(0, 0.9, 11), 1.5), Speaker::Theirs);
        assert_eq!(mine.whose(&print(1, 0.8, 11), 1.5), Speaker::Another);
        assert_eq!(mine.whose(&print(1, 0.8, 11), 0.5), Speaker::Unknown, "half a second says nothing");
        // another voice does not get in, however often it is offered
        for n in 0..40 { mine.learn(print(1, 0.8, n), 2.0) }
        assert_eq!(mine.whose(&print(1, 0.8, 3), 2.5), Speaker::Another);
        // it is still known after a restart, and the file holds nothing but numbers
        let again = Mine::open(file.clone());
        assert_eq!((again.knows(), again.whose(&print(0, 0.8, 3), 2.0)), (true, Speaker::Theirs));
        mine.forget();
        assert!(!mine.knows() && !file.exists());
        let _ = std::fs::remove_dir_all(folder);
    }
    #[test]
    fn a_guest_among_the_first_sentences_is_sorted_out() {
        let mut mine = Mine::default();
        for n in 0..4 { mine.learn(print(if n == 2 { 1 } else { 0 }, 0.6, n), 2.0) }
        mine.learn(print(0, 0.6, 8), 2.0);
        assert_eq!(mine.prints.len(), 4);
        mine.learn(print(0, 0.6, 9), 2.0);
        assert_eq!((mine.whose(&print(0, 0.6, 3), 2.0), mine.whose(&print(1, 0.6, 3), 2.0)), (Speaker::Theirs, Speaker::Another));
    }
}
