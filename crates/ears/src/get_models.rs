//! Downloads the speech models into models/, about 2.6 GB, or 280 MB for a slow PC, and the font. Skips what is already there, and goes on where a download was cut off. Every file is
//! checked before it is used. At the end the big ones are prepared for this PC, see speech.rs, which takes another 3.7 GB on the disk.
use std::fs::{self, File};
use std::io::{IsTerminal, Read, Write};
use std::path::{Path, PathBuf};
use std::thread;
use std::time::Duration;

use dive_types::{Fault, Result, failed, home};
use sha2::{Digest, Sha256};

use crate::speech::{self, Speed, fault};
use dive_types::here::PC;

pub const NEEDED: [&str; 4] = ["encoder.int8.onnx", "decoder.int8.onnx", "joiner.int8.onnx", "tokens.txt"];
/// file, address, SHA-256, bytes
pub type Item = (&'static str, &'static str, &'static str, u64);
/// Every address names one version that cannot change. The archives at the sherpa-onnx releases do: two of them were replaced on 25 December 2026, and from
/// then on no new Dive could be installed. Smart Turn is by Daily, BSD-2-Clause
pub const MODELS: [Item; 18] = [
    ("smart-turn-v3.2-cpu.onnx", "https://huggingface.co/pipecat-ai/smart-turn-v3/resolve/f766f81d3cfdf7737ac64aad813d91bbfd56bf93/smart-turn-v3.2-cpu.onnx", "2bb026316b14a660486a75b1733cd3fbab8c2fd0314dc9af7be49f8cca967e4f", 8679182),
    ("wespeaker-resnet34-lm.onnx", "https://huggingface.co/csukuangfj/speaker-embedding-models/resolve/7829dca2f727a909e19d85983779c16db91a8f98/wespeaker_en_voxceleb_resnet34_LM.onnx", "ce2c5db3fb2c438f1d58de35577c951bc27ea0d41ef74968de4a480a1a59e39b", 26530589),
    ("titanet-large.onnx", "https://huggingface.co/csukuangfj/speaker-embedding-models/resolve/7829dca2f727a909e19d85983779c16db91a8f98/nemo_en_titanet_large.onnx", "d51abcf31717ef28162f26acb9d44dd4127c3d44c9b8624f699f3425daca8e77", 101405493),
    ("parakeet-tdt-110m/tokens.txt", "https://huggingface.co/punitd/sherpa-onnx-nemo-parakeet_tdt_transducer_110m-en-36000-int8/resolve/66a4fa70643dc7ce25c9b38b2f87e1b35ddad33d/tokens.txt", "450e56bd2f036fe5b6aa821865838cc5aa9d8b0106134ce9a9ba0664abe6cd10", 9953),
    ("parakeet-tdt-110m/joiner.int8.onnx", "https://huggingface.co/punitd/sherpa-onnx-nemo-parakeet_tdt_transducer_110m-en-36000-int8/resolve/66a4fa70643dc7ce25c9b38b2f87e1b35ddad33d/joiner.int8.onnx", "bf7dff69e9f2cdbe9943d70da358f38b361c115ba0105bae7e908e0d6ec782f6", 1411403),
    ("parakeet-tdt-110m/decoder.int8.onnx", "https://huggingface.co/punitd/sherpa-onnx-nemo-parakeet_tdt_transducer_110m-en-36000-int8/resolve/66a4fa70643dc7ce25c9b38b2f87e1b35ddad33d/decoder.int8.onnx", "f7c331c5504c2e593c76ed22b728e3f554af6c4a383dde862e719ced08b1da19", 3955863),
    ("parakeet-tdt-110m/encoder.int8.onnx", "https://huggingface.co/punitd/sherpa-onnx-nemo-parakeet_tdt_transducer_110m-en-36000-int8/resolve/66a4fa70643dc7ce25c9b38b2f87e1b35ddad33d/encoder.int8.onnx", "0f35509ddeb9b39002fb077d979a9fe74f06eb0bc4dd5c34f512f82e5111d657", 131113202),
    ("nemotron-speech-streaming-en-0.6b/tokens.txt", "https://huggingface.co/csukuangfj/sherpa-onnx-nemotron-speech-streaming-en-0.6b-int8-2026-01-14/resolve/f13b0c6a48186fdd9fdd8d203b9527b0b709b09f/tokens.txt", "dc0b4584ab2e4ddbf888425c076c61b736e7356a015250db7d307e6f1a8188ff", 8952),
    ("nemotron-speech-streaming-en-0.6b/joiner.int8.onnx", "https://huggingface.co/csukuangfj/sherpa-onnx-nemotron-speech-streaming-en-0.6b-int8-2026-01-14/resolve/f13b0c6a48186fdd9fdd8d203b9527b0b709b09f/joiner.int8.onnx", "a3f41dccc0f67f37e4210051d1c39a29d473c841cfc32fe574135bac890db91d", 1735862),
    ("nemotron-speech-streaming-en-0.6b/decoder.int8.onnx", "https://huggingface.co/csukuangfj/sherpa-onnx-nemotron-speech-streaming-en-0.6b-int8-2026-01-14/resolve/f13b0c6a48186fdd9fdd8d203b9527b0b709b09f/decoder.int8.onnx", "1fb1795cb46e7d0e99b2e096eae83f7e324294e895975a1a894b0384cbbe37f6", 7257753),
    ("nemotron-speech-streaming-en-0.6b/encoder.int8.onnx", "https://huggingface.co/csukuangfj/sherpa-onnx-nemotron-speech-streaming-en-0.6b-int8-2026-01-14/resolve/f13b0c6a48186fdd9fdd8d203b9527b0b709b09f/encoder.int8.onnx", "2f6ae81fe4ccd69ef04cdf048ecd49628e2d3148a6195e152a91b4d2497952dc", 652916830),
    ("parakeet-tdt-0.6b-v3/tokens.txt", "https://huggingface.co/csukuangfj/sherpa-onnx-nemo-parakeet-tdt-0.6b-v3-int8/resolve/47ae16ffe8296c615b38407145d645adf5f9e8c0/tokens.txt", "d58544679ea4bc6ac563d1f545eb7d474bd6cfa467f0a6e2c1dc1c7d37e3c35d", 93939),
    ("parakeet-tdt-0.6b-v3/joiner.int8.onnx", "https://huggingface.co/csukuangfj/sherpa-onnx-nemo-parakeet-tdt-0.6b-v3-int8/resolve/47ae16ffe8296c615b38407145d645adf5f9e8c0/joiner.int8.onnx", "cbd02f3696e9944970111fb439d9c3fd365a80374565f13f2b9c7007d253fc98", 6355277),
    ("parakeet-tdt-0.6b-v3/decoder.int8.onnx", "https://huggingface.co/csukuangfj/sherpa-onnx-nemo-parakeet-tdt-0.6b-v3-int8/resolve/47ae16ffe8296c615b38407145d645adf5f9e8c0/decoder.int8.onnx", "0222a86147299d4dee90edf95b6d13827edb42ad8b7c9cf0b2582f030937c0b5", 11845274),
    ("parakeet-tdt-0.6b-v3/encoder.int8.onnx", "https://huggingface.co/csukuangfj/sherpa-onnx-nemo-parakeet-tdt-0.6b-v3-int8/resolve/47ae16ffe8296c615b38407145d645adf5f9e8c0/encoder.int8.onnx", "269c3819b33395c9a85b68afa6378d76cb52ccb2f38cb9e657285c23e0a1ebe8", 653312901),
    ("cohere-transcribe-2.0-nano/tokens.txt", "https://huggingface.co/csukuangfj/sherpa-onnx-cohere-transcribe-2.0-nano-int8/resolve/e8087fbfca7657daa7b26e19b91f4c4ce4f366ac/tokens.txt", "21ab6cd6f8e45f78021764f2e904e66434ff3a82508463a7f0a218eada320899", 207432),
    ("cohere-transcribe-2.0-nano/decoder.int8.onnx", "https://huggingface.co/csukuangfj/sherpa-onnx-cohere-transcribe-2.0-nano-int8/resolve/e8087fbfca7657daa7b26e19b91f4c4ce4f366ac/cohere-decoder.int8.onnx", "2cf352c3c11f894d5bee528a5adbaa66751dd541655996085e3fb0d7a52ed706", 199935724),
    ("cohere-transcribe-2.0-nano/encoder.int8.onnx", "https://huggingface.co/csukuangfj/sherpa-onnx-cohere-transcribe-2.0-nano-int8/resolve/e8087fbfca7657daa7b26e19b91f4c4ce4f366ac/cohere-encoder.int8.onnx", "7625f9d004119645e2060e4838ac89eeece62b7908d69b210a4d33af56723104", 754558826),
];
/// So many of them every PC needs. The rest is for those that are fast enough
pub const FIRST: usize = 7;
/// It hears whether somebody speaks at all. By Silero, MIT
const SILERO: (&str, &[u8]) = ("silero_vad.onnx", include_bytes!("../assets/silero_vad.onnx"));
/// General Sans. Its license lets everyone use it but nobody pass it on, so each copy of Dive gets it from its maker
pub const FONTS: [Item; 2] = [
    ("general-sans-500.woff2", "https://cdn.fontshare.com/wf/3RZHWSNONLLWJK3RLPEKUZOMM56GO4LJ/BPDRY7AHVI3MCDXXVXTQQ76H3UXA63S3/SB2OEB6IKZPRR6JT4GFJ2TFT6HBB6AZN.woff2", "c30377df1de8444d07161725c751f458beec07c28034df2fd275d1aa587a239f", 22904),
    ("general-sans-600.woff2", "https://cdn.fontshare.com/wf/K46YRH762FH3QJ25IQM3VAXAKCHEXXW4/ISLWQPUZHZF33LRIOTBMFOJL57GBGQ4B/3ZLMEXZEQPLTEPMHTQDAUXP5ZZXCZAEN.woff2", "94a2a0e1ef59728eb65498ed7fe26e5af7e2858a3a4a278a89ac1f83a0544945", 23092),
];

/// What is going on, for the one who waits.
#[derive(Debug, Clone, PartialEq)]
pub enum Step {
    /// bytes so far and in all, of everything that was missing
    Getting { done: u64, size: u64 },
    /// the connection dropped, with the reason
    Again { why: String },
    /// makes a model ready for this PC, which takes a few seconds
    Preparing { name: String },
    Ready,
    /// something that stops nothing
    Note { text: String },
}
/// Hears every step. An error from it ends the download. What is there by then is kept for the next time.
pub type Say<'a> = &'a (dyn Fn(Step) -> Result + Sync);

enum Trouble {
    /// worth another try
    Dropped(String),
    Final(Fault),
}
impl From<Fault> for Trouble {
    fn from(f: Fault) -> Self {
        Trouble::Final(f)
    }
}
fn dropped(e: impl std::fmt::Display) -> Trouble {
    Trouble::Dropped(e.to_string())
}
fn long(p: &Path) -> u64 { fs::metadata(p).map_or(0, |m| m.len()) }

/// Gets one file. It gives up after three tries in a row that brought nothing, because the largest is 750 MB and some connections drop every few minutes.
/// before: what has arrived of the others, size: of all of them.
fn fetch((name, address, digest, bytes): Item, to: &Path, (before, size): (u64, u64), say: Say) -> Result {
    let part = to.with_added_extension("part");
    if let Some(p) = to.parent() { fs::create_dir_all(p).map_err(fault)?; }
    let (mut tries, mut damaged) = (0, false);
    loop {
        let had = long(&part);
        match once(address, bytes, &part, &|done| say(Step::Getting { done: before + done, size })) {
            Ok(()) if sum(&part)? == digest => break,
            Ok(()) => {
                let _ = fs::remove_file(&part);
                if damaged { return failed(format!("{name} is damaged or was changed. Nothing was installed from it. Try again")) }
                damaged = true; // on its way, perhaps
            }
            Err(Trouble::Final(f)) => return Err(f),
            Err(Trouble::Dropped(e)) => {
                tries = if long(&part) > had { 1 } else { tries + 1 };
                if tries == 3 { return failed(format!("Could not download {name}: {e}. Check the connection and try again")) }
                say(Step::Again { why: e })?;
                thread::sleep(Duration::from_secs(3));
            }
        }
    }
    // a virus scanner may still look at the new file
    for _ in 0..20 {
        if fs::rename(&part, to).is_ok() { return Ok(()) }
        thread::sleep(Duration::from_millis(500));
    }
    fs::rename(&part, to).map_err(fault)
}
fn sum(path: &Path) -> Result<String> {
    let (mut file, mut seen, mut block) = (File::open(path).map_err(fault)?, Sha256::new(), vec![0; 1 << 20]);
    loop {
        let n = file.read(&mut block).map_err(fault)?;
        if n == 0 { return Ok(seen.finalize().iter().map(|b| format!("{b:02x}")).collect()) }
        seen.update(&block[..n]);
    }
}
/// The rest of the file, after what is there already.
fn once(address: &str, bytes: u64, part: &Path, told: &dyn Fn(u64) -> Result) -> std::result::Result<(), Trouble> {
    if long(part) > bytes { let _ = fs::remove_file(part); }
    let had = long(part);
    if had == bytes && bytes > 0 { return Ok(()) }
    let wait = Some(Duration::from_secs(60));
    // the encryption of Windows, with the certificates it trusts
    let safe = ureq::tls::TlsConfig::builder().provider(ureq::tls::TlsProvider::NativeTls).root_certs(ureq::tls::RootCerts::PlatformVerifier).build();
    let agent: ureq::Agent = ureq::Agent::config_builder().tls_config(safe).timeout_connect(wait).timeout_recv_response(wait).timeout_per_read(wait).build().into();
    // as it is: packed once more it could not go on in the middle
    let mut ask = agent.get(address).header("accept-encoding", "identity");
    if had > 0 { ask = ask.header("range", format!("bytes={had}-")) }
    let mut r = ask.call().map_err(dropped)?;
    let on = had > 0 && r.status() == 206;
    let mut to = File::options().create(true).write(true).append(on).truncate(!on).open(part).map_err(fault)?;
    let (mut from, mut done, mut block, mut last) = (r.body_mut().as_reader(), if on { had } else { 0 }, vec![0; 1 << 20], u64::MAX);
    loop {
        let n = from.read(&mut block).map_err(dropped)?;
        if n == 0 { break }
        to.write_all(&block[..n]).map_err(fault)?;
        done += n as u64;
        if last != done >> 20 {
            last = done >> 20;
            told(done)?;
        }
    }
    told(done)?;
    if done < bytes { return Err(dropped("the file ended early")) }
    Ok(())
}

/// Gets what is missing of these.
pub fn models(items: &[Item], folder: &Path, say: Say) -> Result {
    let missing: Vec<&Item> = items.iter().filter(|i| !folder.join(i.0).is_file()).collect();
    let (size, mut before) = (missing.iter().map(|i| i.3).sum(), 0);
    for item in missing {
        fetch(*item, &folder.join(item.0), (before, size), say)?;
        before += item.3;
    }
    Ok(())
}

/// Everything Dive needs to hear, in that folder, ready to be opened. Dive calls this itself when it starts for the first time.
pub fn get(folder: &Path, say: Say) -> Result {
    models(&MODELS[..FIRST], folder, say)?;
    if !folder.join(SILERO.0).is_file() { fs::write(folder.join(SILERO.0), SILERO.1).map_err(fault)? }
    let mut speed = speech::look(folder);
    let room = lacks(rest(speed), folder, speech::free(folder));
    if room.is_some() { speed = if speed == Speed::Fast && lacks(rest(Speed::Fair), folder, speech::free(folder)).is_none() { Speed::Fair } else { Speed::Slow } }
    speech::mark(folder, speed);
    if speed != Speed::Fast {
        let gets = if speed == Speed::Fair { "two of the four speech models" } else { "the small speech model" };
        say(Step::Note { text: match room {
            Some(gb) => format!("This {PC} gets {gets}. For the others, which hear better, free {gb} GB more on the disk and run the installer again"),
            _ => format!("This {PC} gets {gets}. With the others it would answer seconds late"),
        } })?;
    }
    let more = rest(speed);
    models(more, folder, say)?;
    for name in more.iter().filter_map(|m| m.0.strip_suffix("/tokens.txt")) {
        if !speech::prepared(&folder.join(name)) {
            say(Step::Preparing { name: name.into() })?;
            if let Err(e) = speech::prepare(&folder.join(name)) {
                say(Step::Note { text: format!("{e}. Dive will take longer to start and need more memory") })?;
            }
        }
    }
    if speed != Speed::Fast { return say(Step::Ready) }
    // what earlier versions of Dive heard with
    let _ = fs::remove_dir_all(folder.join("parakeet-tdt-0.6b-v2"));
    say(Step::Ready)
}
/// The big ones for a PC like this. The one of Cohere stands at the end of the list.
pub fn rest(speed: Speed) -> &'static [Item] {
    match speed { Speed::Fast => &MODELS[FIRST..], Speed::Fair => &MODELS[MODELS.len() - 3..], Speed::Slow => &[] }
}
/// How many GB the disk lacks for those of these models that are not there yet. They leave one free. 0: Windows does not say how much there is.
pub fn lacks(items: &[Item], folder: &Path, free: u64) -> Option<u64> {
    let missing: u64 = items.iter().filter(|m| !folder.join(m.0).is_file()).map(|m| m.3).sum();
    (missing > 0 && free > 0 && free < missing + (1 << 30)).then(|| (missing + (1 << 30) - free).div_ceil(1 << 30))
}
/// Whether all models are there that this PC needs.
pub fn complete(folder: &Path) -> bool {
    MODELS[..FIRST].iter().chain(rest(speech::marked(folder))).map(|m| m.0).chain([SILERO.0]).all(|m| folder.join(m).is_file())
}

/// Without them Dive shows its text in the font of Windows, so a failure here stops nothing.
pub fn fonts(items: &[Item], folder: &Path, say: Say) -> Result {
    match models(items, folder, say) {
        Err(Fault::Failed(e)) => say(Step::Note { text: format!("{e}. Dive uses the font of {} instead", dive_types::here::SYSTEM) }),
        r => r,
    }
}

/// The steps as lines of text.
pub fn print(step: Step) -> Result {
    match step {
        Step::Getting { done, size } => {
            // through a pipe only at the end
            if std::io::stdout().is_terminal() {
                print!("\r  {} of {} MB   ", done.div_ceil(1 << 20), size.div_ceil(1 << 20));
                let _ = std::io::stdout().flush();
            }
            if done >= size && size > 1 << 20 { println!("\r  {} MB downloaded     ", size.div_ceil(1 << 20)) }
        }
        Step::Again { why } => println!("\n  The connection dropped ({why}). Trying again"),
        Step::Preparing { name } => println!("  Making {name} ready for this {PC}"),
        Step::Ready => println!("  The speech models are ready"),
        Step::Note { text } => println!("  {text}"),
    }
    Ok(())
}

/// get_models [folder] [--only-font]. Returns the exit code.
pub fn main(args: &[String]) -> i32 {
    if args.iter().any(|a| a == "-h" || a == "--help") {
        println!("get_models [folder] [--only-font]\n\nDownloads the speech models, about 2.6 GB, or 280 MB for a slow PC, and the font. Skips what is already there.\n\nfolder       where the models go\n--only-font  leaves out the speech models");
        return 0;
    }
    if let Some(odd) = args.iter().find(|a| a.starts_with('-') && *a != "--only-font").or(args.iter().filter(|a| !a.starts_with('-')).nth(1)) {
        eprintln!("get_models: error: unrecognized arguments: {odd}");
        return 2;
    }
    let folder = args.iter().find(|a| !a.starts_with('-')).map_or_else(|| home().join("models"), PathBuf::from);
    let done = fonts(&FONTS, &home().join("ui").join("fonts"), &print).and_then(|_| if args.iter().any(|a| a == "--only-font") { Ok(()) } else { get(&folder, &print) });
    match done {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("{e}");
            1
        }
    }
}
