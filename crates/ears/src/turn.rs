//! Has somebody finished what they were saying? The words alone do not tell: "open the file" and "open the file ..." look the same. The voice does.
//!
//! Smart Turn v3.2 by Daily (pipecat-ai/smart-turn-v3, BSD-2-Clause) listens to the melody of the last seconds. It runs on this PC, in a few hundredths of a second.
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock};

use dive_types::Result;
use ort::{session::{RunOptions, Session}, value::Tensor};
use parking_lot::Mutex;
use realfft::{RealFftPlanner, RealToComplex};

use crate::speech::{fault, runtime};

pub const RATE: usize = 16000;
pub const SECONDS: usize = 8;
const FFT: usize = 400;
const HOP: usize = 160;
const BINS: usize = 80;
const STEPS: usize = SECONDS * RATE / HOP;

pub fn model() -> PathBuf {
    dive_types::home().join("models").join("smart-turn-v3.2-cpu.onnx")
}

struct Tools {
    /// for each band its first frequency and its weights from there on, because the rest of them are zero
    bands: Vec<(usize, Vec<f32>)>,
    window: Vec<f32>,
    fft: Arc<dyn RealToComplex<f32>>,
}

/// The bands these models hear in, each with its first frequency and its weights: even steps up to 1000 Hz, growing ones above, each band with the same area (Slaney's scale).
pub(crate) fn bands(bins: usize, fft: usize) -> Vec<(usize, Vec<f32>)> {
    let grow = 6.4f64.ln() / 27.0;
    let top = 15.0 + 8f64.ln() / grow;
    let edges: Vec<f64> = (0..bins + 2).map(|i| {
        let mel = top * i as f64 / (bins + 1) as f64;
        if mel < 15.0 { mel * 200.0 / 3.0 } else { 1000.0 * (grow * (mel - 15.0)).exp() }
    }).collect();
    edges.windows(3).map(|e| {
        let all: Vec<f32> = (0..=fft / 2).map(|k| {
            let at = (RATE / 2) as f64 * k as f64 / (fft / 2) as f64;
            let (up, down) = ((at - e[0]) / (e[1] - e[0]), (e[2] - at) / (e[2] - e[1]));
            (up.min(down).max(0.0) * 2.0 / (e[2] - e[0])) as f32
        }).collect();
        let first = all.iter().position(|w| *w > 0.0).unwrap_or(0);
        let last = all.iter().rposition(|w| *w > 0.0).unwrap_or(0);
        (first, all[first..=last].to_vec())
    }).collect()
}
static TOOLS: LazyLock<Tools> = LazyLock::new(|| {
    let window = (0..FFT).map(|i| (0.5 - 0.5 * (2.0 * std::f64::consts::PI * i as f64 / FFT as f64).cos()) as f32).collect();
    Tools { bands: bands(BINS, FFT), window, fft: RealFftPlanner::new().plan_fft_forward(FFT) }
});

/// Whisper's picture of the last 8 seconds, 80 bands by 800 steps. Shorter audio gets its silence in front, as in the training.
pub fn features(audio: &[f32]) -> Vec<f32> {
    let n = SECONDS * RATE;
    let audio = &audio[audio.len().saturating_sub(n)..];
    let mean = audio.iter().map(|v| *v as f64).sum::<f64>() / n as f64;
    let quiet = n - audio.len();
    let var = (audio.iter().map(|v| (*v as f64 - mean).powi(2)).sum::<f64>() + quiet as f64 * mean * mean) / n as f64;
    let scale = 1.0 / (var + 1e-7).sqrt();
    // half a window more on both sides, as in a mirror
    let half = FFT / 2;
    let mut x = vec![(-mean * scale) as f32; n + FFT];
    for (to, v) in x[half + quiet..].iter_mut().zip(audio) {
        *to = ((*v as f64 - mean) * scale) as f32;
    }
    for i in 1..=half {
        x[half - i] = x[half + i];
        x[half + n - 1 + i] = x[half + n - 1 - i];
    }
    let t = &*TOOLS;
    let (mut frame, mut out, mut scratch) = (t.fft.make_input_vec(), t.fft.make_output_vec(), t.fft.make_scratch_vec());
    let (mut power, mut log) = (vec![0f32; FFT / 2 + 1], vec![0f32; BINS * STEPS]);
    let mut most = f32::MIN;
    for step in 0..STEPS {
        let at = step * HOP;
        for ((f, v), w) in frame.iter_mut().zip(&x[at..at + FFT]).zip(&t.window) {
            *f = v * w;
        }
        t.fft.process_with_scratch(&mut frame, &mut out, &mut scratch).expect("buffers of the right size");
        for (p, c) in power.iter_mut().zip(&out) {
            *p = c.norm_sqr();
        }
        for (b, (first, weights)) in t.bands.iter().enumerate() {
            let sum: f32 = weights.iter().zip(&power[*first..]).map(|(w, p)| w * p).sum();
            let v = sum.max(1e-10).log10();
            most = most.max(v);
            log[b * STEPS + step] = v;
        }
    }
    for v in &mut log {
        *v = (v.max(most - 8.0) + 4.0) / 4.0;
    }
    log
}

pub struct Turn(Mutex<Session>);
impl Turn {
    pub fn new(path: &Path) -> Result<Self> {
        let env = runtime()?;
        let build = || -> ort::Result<Session> {
            // its threads sleep between two questions instead of turning in circles
            Session::builder(env)?.with_intra_threads(2)?.with_inter_threads(1)?.with_intra_op_spinning(false)?.with_env_allocators()?.commit_from_file(path)
        };
        let turn = Self(Mutex::new(build().map_err(fault)?));
        turn.finished(&vec![0.0; RATE])?; // warm up
        Ok(turn)
    }
    /// Gives back the memory that all the models worked in. Onnxruntime does that at the end of a run that asks for it, and this one is the shortest.
    pub fn tidy(&self) -> Result {
        let mut options = RunOptions::new().map_err(fault)?;
        options.set("memory.enable_memory_arena_shrinkage", "cpu:0").map_err(fault)?;
        let picture = Tensor::from_array(([1usize, BINS, STEPS], vec![0f32; BINS * STEPS])).map_err(fault)?;
        self.0.lock().run_with_options(ort::inputs!["input_features" => picture], &options).map_err(fault)?;
        Ok(())
    }
    /// 0 to 1: how sure it is that they are done. audio: 16 kHz, mono, up to the pause.
    pub fn finished(&self, audio: &[f32]) -> Result<f64> {
        let picture = Tensor::from_array(([1usize, BINS, STEPS], features(audio))).map_err(fault)?;
        let mut session = self.0.lock();
        let out = session.run(ort::inputs!["input_features" => picture]).map_err(fault)?;
        let (_, v) = out[0].try_extract_tensor::<f32>().map_err(fault)?;
        Ok(v.first().copied().unwrap_or(0.0) as f64)
    }
}
