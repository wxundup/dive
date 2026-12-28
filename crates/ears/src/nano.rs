//! Cohere Transcribe 2 nano (Apache-2.0), the speech model of Dive. sherpa-onnx cannot run it yet, so this does it with onnxruntime alone.
//!
//! Because every step of the writing is in our hands, it can be asked how likely certain first words are: "Hey Dive", or "Hey Dave" after all.
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::{Arc, LazyLock};

use dive_types::Result;
use ort::{session::{Session, builder::GraphOptimizationLevel}, value::{Tensor, TensorRef}};
use parking_lot::Mutex;
use realfft::{RealFftPlanner, RealToComplex};

use crate::speech::{self, fault, runtime};

const FFT: usize = 512;
const WINDOW: usize = 400;
const HOP: usize = 160;
const BINS: usize = 128;
/// layers, one sentence, heads, the longest text, numbers for each head
const MEMORY: [usize; 5] = [4, 1, 4, 1024, 128];
const OVER: usize = 3;
/// so many of its pieces are the common ones
const COMMON: usize = 3000;

struct Tools { bands: Vec<(usize, Vec<f32>)>, window: Vec<f32>, fft: Arc<dyn RealToComplex<f32>> }
static TOOLS: LazyLock<Tools> = LazyLock::new(|| Tools {
    bands: crate::turn::bands(BINS, FFT),
    window: (0..WINDOW).map(|i| (0.5 - 0.5 * (2.0 * std::f64::consts::PI * i as f64 / (WINDOW - 1) as f64).cos()) as f32).collect(),
    fft: RealFftPlanner::new().plan_fft_forward(FFT),
});

/// 128 bands by one step for each 10 ms, each band brought to the same mean and spread, as the models of NeMo are trained. (bands, steps)
pub fn features(audio: &[f32]) -> (Vec<f32>, usize) {
    let steps = 1 + audio.len() / HOP;
    let mut x = vec![0f32; audio.len() + FFT];
    for (i, v) in audio.iter().enumerate() { x[FFT / 2 + i] = v - if i > 0 { 0.97 * audio[i - 1] } else { 0.0 } }
    let t = &*TOOLS;
    let (mut frame, mut out, mut scratch) = (t.fft.make_input_vec(), t.fft.make_output_vec(), t.fft.make_scratch_vec());
    let mut log = vec![0f32; BINS * steps];
    let side = (FFT - WINDOW) / 2;
    for step in 0..steps {
        frame.fill(0.0);
        for ((f, v), w) in frame[side..].iter_mut().zip(x[(step * HOP + side).min(x.len())..].iter().take(WINDOW)).zip(&t.window) { *f = v * w }
        t.fft.process_with_scratch(&mut frame, &mut out, &mut scratch).expect("buffers of the right size");
        for (b, (first, weights)) in t.bands.iter().enumerate() {
            let sum: f32 = weights.iter().zip(&out[*first..]).map(|(w, c)| w * c.norm_sqr()).sum();
            log[b * steps + step] = (sum + 2f32.powi(-24)).ln();
        }
    }
    for band in log.chunks_exact_mut(steps) {
        let mean = band.iter().map(|v| *v as f64).sum::<f64>() / steps as f64;
        let spread = (band.iter().map(|v| (*v as f64 - mean).powi(2)).sum::<f64>() / (steps.max(2) - 1) as f64).sqrt() + 1e-5;
        for v in band { *v = ((*v as f64 - mean) / spread) as f32 }
    }
    (log, steps)
}

type Memory = (Vec<f32>, Vec<f32>);
/// What the first model made of a piece of sound. Every question about it starts from here.
pub struct Sound { keys: Tensor<f32>, values: Tensor<f32>, steps: usize }

pub struct Nano { encoder: Mutex<Session>, decoder: Mutex<Session>, pieces: Vec<String>, ids: HashMap<String, i64> }
impl Nano {
    pub fn new(folder: &Path, threads: usize) -> Result<Self> {
        let env = runtime()?;
        let fast = speech::prepare(folder).is_ok();
        let from = if fast { folder.join(speech::FAST) } else { folder.to_path_buf() };
        let open = |part: &str| -> Result<Mutex<Session>> {
            let build = || -> ort::Result<Session> {
                let level = if fast { GraphOptimizationLevel::Disable } else { GraphOptimizationLevel::Level3 };
                Session::builder(env)?.with_intra_threads(threads)?.with_intra_op_spinning(false)?.with_env_allocators()?.with_optimization_level(level)?.commit_from_file(from.join(part))
            };
            Ok(Mutex::new(build().map_err(fault)?))
        };
        let text = std::fs::read_to_string(folder.join("tokens.txt")).map_err(fault)?;
        let (mut pieces, mut ids) = (vec![], HashMap::new());
        for (piece, id) in text.lines().filter_map(|l| l.rsplit_once(' ')).filter_map(|(p, i)| Some((p, i.parse::<usize>().ok()?))) {
            if pieces.len() <= id { pieces.resize(id + 1, String::new()) }
            pieces[id] = piece.to_string();
            ids.insert(piece.to_string(), id as i64);
        }
        Ok(Self { encoder: open(speech::PARTS[0])?, decoder: open(speech::PARTS[1])?, pieces, ids })
    }
    fn id(&self, piece: &str) -> Result<i64> { self.ids.get(piece).copied().ok_or_else(|| fault(format!("the speech model does not know {piece}"))) }
    /// Words common enough to be a single piece. The pieces are in the order in which they were learned, the commonest first.
    pub fn common(&self) -> HashSet<String> { self.pieces.iter().take(COMMON).filter_map(|p| p.strip_prefix('▁')).filter(|w| !w.is_empty()).map(str::to_lowercase).collect() }
    /// The longest pieces first, which for a few words is what its own tokenizer does.
    fn split(&self, text: &str) -> Vec<i64> {
        let all: Vec<char> = format!(" {text}").replace(' ', "▁").chars().collect();
        let (mut at, mut out) = (0, vec![]);
        while at < all.len() {
            let found = (1..=(all.len() - at).min(20)).rev().find_map(|n| Some((n, *self.ids.get(&all[at..at + n].iter().collect::<String>())?)));
            if let Some((n, id)) = found { out.push(id); at += n } else { at += 1 }
        }
        out
    }
    pub fn listen(&self, sound: &[f32]) -> Result<Sound> {
        let (bands, steps) = features(sound);
        let bands = Tensor::from_array(([1usize, BINS, steps], bands)).map_err(fault)?;
        let mut session = self.encoder.lock();
        let mut out = session.run(ort::inputs!["mel" => bands]).map_err(fault)?;
        let mut take = |name: &str| out.remove(name).ok_or_else(|| fault("no answer from the speech model"))?.downcast::<ort::value::TensorValueType<f32>>().map_err(fault);
        Ok(Sound { keys: take("n_layer_cross_k")?, values: take("n_layer_cross_v")?, steps })
    }
    /// What it would write after these pieces: for each of them the odds of all pieces that may come next, as logarithms.
    fn step(&self, s: &Sound, pieces: &[i64], memory: &mut Memory, from: usize) -> Result<Vec<Vec<f32>>> {
        let mut session = self.decoder.lock();
        let out = session.run(ort::inputs![
            "tokens" => TensorRef::from_array_view(([1usize, pieces.len()], pieces)).map_err(fault)?,
            "in_n_layer_self_k_cache" => TensorRef::from_array_view((MEMORY, &memory.0[..])).map_err(fault)?,
            "in_n_layer_self_v_cache" => TensorRef::from_array_view((MEMORY, &memory.1[..])).map_err(fault)?,
            "n_layer_cross_k" => &s.keys,
            "n_layer_cross_v" => &s.values,
            "offset" => Tensor::from_array(((), vec![from as i64])).map_err(fault)?,
        ]).map_err(fault)?;
        let odds = out["logits"].try_extract_tensor::<f32>().map_err(fault)?.1.chunks_exact(self.pieces.len()).map(<[f32]>::to_vec).collect();
        // only what is new, and what was there stays as it is
        let upto = from + pieces.len();
        for (name, keep) in [("out_n_layer_self_k_cache", &mut memory.0), ("out_n_layer_self_v_cache", &mut memory.1)] {
            let got = out[name].try_extract_tensor::<f32>().map_err(fault)?.1;
            let one = MEMORY[3] * MEMORY[4];
            for head in 0..MEMORY[0] * MEMORY[2] {
                let (a, b) = (head * one + from * MEMORY[4], head * one + upto * MEMORY[4]);
                keep[a..b].copy_from_slice(&got[a..b]);
            }
        }
        Ok(odds)
    }
    fn begin(&self, s: &Sound, before: &str) -> Result<(Memory, usize, Vec<f32>)> {
        let mut start = vec![self.id("▁")?, self.id("<|startofcontext|>")?];
        if !before.is_empty() { start.extend(self.split(before)) }
        for p in ["<|startoftranscript|>", "<|pnc|>", "<|verbatim|>", "<|en|>"] { start.push(self.id(p)?) }
        let size = MEMORY.iter().product();
        let mut memory = (vec![0f32; size], vec![0f32; size]);
        let odds = self.step(s, &start, &mut memory, 0)?.pop().unwrap_or_default();
        Ok((memory, start.len(), odds))
    }
    /// The words. before: a few words that are likely to come, never a list, which confuses it. first: what they certainly begin with.
    pub fn write(&self, s: &Sound, before: &str, first: &str) -> Result<String> {
        let (mut memory, mut at, mut odds) = self.begin(s, before)?;
        let mut out: Vec<i64> = if first.is_empty() { vec![] } else { self.split(first) };
        if !out.is_empty() {
            odds = self.step(s, &out, &mut memory, at)?.pop().unwrap_or_default();
            at += out.len();
        }
        for _ in 0..(s.steps * 12 / 100).max(32) {
            let next = odds.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1)).map_or(OVER, |m| m.0);
            if next == OVER || at + 1 >= MEMORY[3] { break }
            out.push(next as i64);
            odds = self.step(s, &[next as i64], &mut memory, at)?.pop().unwrap_or_default();
            at += 1;
        }
        let text: String = out.iter().map(|i| self.pieces[*i as usize].as_str()).filter(|p| !p.starts_with("<|")).collect();
        Ok(text.replace('▁', " ").trim().to_string())
    }
    /// How likely it is that they began with one of these phrases, as a logarithm: when it is told to expect the phrase, and when it is not.
    pub fn begins(&self, s: &Sound, phrases: &[String]) -> Result<(f64, f64)> {
        let ask = |before: &str| -> Result<f64> {
            let (memory, at, odds) = self.begin(s, before)?;
            let mut best = f64::NEG_INFINITY;
            for p in phrases {
                let ids = self.split(p);
                let mut sum = likely(&odds, ids[0] as usize);
                if ids.len() > 1 {
                    let mut memory = memory.clone();
                    for (o, id) in self.step(s, &ids[..ids.len() - 1], &mut memory, at)?.iter().zip(&ids[1..]) { sum += likely(o, *id as usize) }
                }
                best = best.max(sum);
            }
            Ok(best)
        };
        Ok((ask(&phrases[0])?, ask("")?))
    }
}
fn likely(odds: &[f32], which: usize) -> f64 {
    let most = odds.iter().copied().fold(f32::MIN, f32::max) as f64;
    odds[which] as f64 - most - odds.iter().map(|o| (*o as f64 - most).exp()).sum::<f64>().ln()
}
