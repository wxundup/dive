//! The microphone, through WASAPI. It hands over 16 kHz mono in blocks of 32 ms, whatever the device itself records.
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{Device, FromSample, Sample, SampleFormat, SizedSample, Stream, StreamConfig};
use dive_types::{MIC_ALLOWED, MIC_BLOCKED, Result, failed};
use sherpa_onnx::LinearResampler;
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW};
use windows::core::{HSTRING, w};

use crate::ears::{BLOCK, RATE};
use crate::speech::fault;

/// The way the Python version named a microphone: Windows cut the names after 31 characters there. The settings of the user keep these names.
const LONGEST: usize = 31;
const KIND: &str = ", MME";

fn cut(name: &str) -> String {
    String::from_utf16_lossy(&name.encode_utf16().take(LONGEST).collect::<Vec<_>>())
}
fn name(d: &Device) -> Option<String> {
    Some(d.description().ok()?.name().to_string())
}
/// (what the settings keep, what is shown) for each microphone. Nothing is opened.
pub fn microphones() -> Vec<(String, String)> {
    let Ok(all) = cpal::default_host().input_devices() else { return vec![] };
    all.filter_map(|d| name(&d)).map(|n| (cut(&n) + KIND, cut(&n))).collect()
}
/// Whether that device is the one the settings mean.
fn same(kept: &str, name: &str) -> bool {
    let kept = kept.strip_suffix(KIND).unwrap_or(kept);
    kept == name || kept == cut(name)
}

/// Collects sound in any form and gives it out in blocks.
pub struct Blocks {
    resampler: Option<LinearResampler>,
    channels: usize,
    mono: Vec<f32>,
    rest: Vec<f32>,
}
impl Blocks {
    pub fn new(rate: u32, channels: usize) -> Result<Self> {
        let resampler = if rate as usize == RATE { None } else {
            match LinearResampler::create(rate as i32, RATE as i32) {
                Some(r) => Some(r),
                None => return failed(format!("The microphone records at {rate} Hz, which Dive cannot use")),
            }
        };
        Ok(Self { resampler, channels: channels.max(1), mono: vec![], rest: vec![] })
    }
    pub fn add<T: Sample>(&mut self, data: &[T], mut give: impl FnMut(Vec<f32>)) where f32: FromSample<T> {
        self.mono.clear();
        // the channels together, as Windows mixed them for the old version
        self.mono.extend(data.chunks_exact(self.channels).map(|f| f.iter().map(|s| f32::from_sample(*s)).sum::<f32>() / self.channels as f32));
        match &self.resampler {
            Some(r) => self.rest.extend(r.resample(&self.mono, false)),
            None => self.rest.extend_from_slice(&self.mono),
        }
        let whole = self.rest.len() / BLOCK * BLOCK;
        for block in self.rest[..whole].as_chunks::<BLOCK>().0 {
            give(block.to_vec());
        }
        self.rest.drain(..whole);
    }
}

fn start<T>(d: &Device, c: StreamConfig, mut give: impl FnMut(Vec<f32>) + Send + 'static, lost: impl Fn(String) + Send + 'static) -> Result<Stream>
where T: SizedSample + Send + 'static, f32: FromSample<T> {
    let mut blocks = Blocks::new(c.sample_rate, c.channels as usize)?;
    let trouble = move |e: cpal::Error| {
        use cpal::ErrorKind::*;
        if !matches!(e.kind(), Xrun | RealtimeDenied | DeviceChanged) {
            lost(e.to_string());
        }
    };
    d.build_input_stream(c, move |data: &[T], _: &_| blocks.add(data, &mut give), trouble, None).map_err(fault)
}

/// The two switches of that page in the settings, for the whole PC and for this user, and the one for desktop apps.
fn blocked() -> bool {
    const KEEPS: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\microphone";
    [(HKEY_LOCAL_MACHINE, ""), (HKEY_CURRENT_USER, ""), (HKEY_CURRENT_USER, r"\NonPackaged")].into_iter().any(|(root, more)| {
        let (mut said, mut n) = ([0u16; 16], 32u32);
        unsafe { RegGetValueW(root, &HSTRING::from(format!("{KEEPS}{more}")), w!("Value"), RRF_RT_REG_SZ, None, Some(said.as_mut_ptr().cast()), Some(&mut n)) }.is_ok()
            && String::from_utf16_lossy(&said).trim_end_matches('\0') == "Deny"
    })
}
/// Opens the microphone with that name, or the one Windows uses. `give` gets each block, `lost` hears once when it was unplugged or taken away.
pub fn open(mic: Option<&str>, give: impl FnMut(Vec<f32>) + Send + 'static, lost: impl Fn(String) + Send + 'static) -> Result<Stream> {
    static REFUSED: AtomicBool = AtomicBool::new(false);
    begin(mic, give, lost).or_else(|e| {
        if blocked() {
            REFUSED.store(true, Relaxed);
            return failed(MIC_BLOCKED);
        }
        // once refused, Windows goes on refusing this program until it ends
        if REFUSED.load(Relaxed) { failed(MIC_ALLOWED) } else { Err(e) }
    })
}
fn begin(mic: Option<&str>, give: impl FnMut(Vec<f32>) + Send + 'static, lost: impl Fn(String) + Send + 'static) -> Result<Stream> {
    let host = cpal::default_host();
    let device = match mic {
        Some(kept) => host.input_devices().map_err(fault)?.find(|d| name(d).is_some_and(|n| same(kept, &n))),
        None => host.default_input_device(),
    };
    let Some(d) = device else { return failed(mic.map_or("There is no microphone".into(), |m| format!("No input device matching '{m}'"))) };
    let supported = d.default_input_config().map_err(fault)?;
    let c = supported.config();
    let stream = match supported.sample_format() {
        SampleFormat::F32 => start::<f32>(&d, c, give, lost),
        SampleFormat::I16 => start::<i16>(&d, c, give, lost),
        SampleFormat::I24 => start::<cpal::I24>(&d, c, give, lost),
        SampleFormat::I32 => start::<i32>(&d, c, give, lost),
        SampleFormat::U8 => start::<u8>(&d, c, give, lost),
        SampleFormat::F64 => start::<f64>(&d, c, give, lost),
        other => failed(format!("The microphone records as {other}, which Dive cannot use")),
    }?;
    stream.play().map_err(fault)?;
    Ok(stream)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn names_as_before() {
        assert!(same("Microphone (Voicemod Virtual Au, MME", "Microphone (Voicemod Virtual Audio Device (WDM))"));
        assert!(same("Microphone (Yeti Orb), MME", "Microphone (Yeti Orb)"));
        assert!(!same("Microphone (Yeti Orb), MME", "Microphone (Yeti Orb 2)"));
        assert_eq!(cut("CABLE Output (VB-Audio Virtual Cable)"), "CABLE Output (VB-Audio Virtual ");
    }
    #[test]
    fn any_form_becomes_blocks() {
        // a tone of 440 Hz, 48 kHz, two channels, handed over in the odd pieces a device gives
        let sound: Vec<i16> = (0..48000).flat_map(|i| { let v = ((i as f32 * 440.0 * std::f32::consts::TAU / 48000.0).sin() * 16000.0) as i16; [v, v] }).collect();
        let (mut blocks, mut got) = (Blocks::new(48000, 2).unwrap(), vec![]);
        for piece in sound.chunks(2 * 479) {
            blocks.add(piece, |b| got.push(b));
        }
        assert!((30..=31).contains(&got.len()) && got.iter().all(|b| b.len() == BLOCK));
        let all: Vec<f32> = got.concat();
        let turns = all[2000..14000].windows(2).filter(|w| w[0] < 0.0 && w[1] >= 0.0).count();
        assert!((328..=332).contains(&turns), "{turns} turns in 0.75 s");
        let loud = (all[2000..14000].iter().map(|v| v * v).sum::<f32>() / 12000.0).sqrt();
        assert!((loud - 16000.0 / 32768.0 / 2f32.sqrt()).abs() < 0.01, "{loud}");
    }
}
