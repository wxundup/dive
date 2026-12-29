//! Downloads the speech model into models/ with the small ones for voices, 1.1 GB, and the font. Skips what is already there, and goes on where a download was cut off. Every file is
//! checked before it is used. At the end the speech model is prepared for this PC, see speech.rs, which takes another 1.6 GB on the disk.
use std::fs::{self, File};
use std::io::{IsTerminal, Read, Write};
use std::path::{Path, PathBuf};
use std::thread;
use std::time::Duration;

use dive_types::{Fault, Result, failed, home};
use sha2::{Digest, Sha256};

use crate::speech::{self, fault};
use dive_types::here::PC;

/// file, address, SHA-256, bytes
pub type Item = (&'static str, &'static str, &'static str, u64);
/// Every address names one version that cannot change. The archives at the sherpa-onnx releases do: two of them were replaced on 25 December 2026, and from
/// then on no new Dive could be installed. Smart Turn is by Daily, BSD-2-Clause
pub const MODELS: [Item; 6] = [
    ("smart-turn-v3.2-cpu.onnx", "https://huggingface.co/pipecat-ai/smart-turn-v3/resolve/f766f81d3cfdf7737ac64aad813d91bbfd56bf93/smart-turn-v3.2-cpu.onnx", "2bb026316b14a660486a75b1733cd3fbab8c2fd0314dc9af7be49f8cca967e4f", 8679182),
    ("wespeaker-resnet34-lm.onnx", "https://huggingface.co/csukuangfj/speaker-embedding-models/resolve/7829dca2f727a909e19d85983779c16db91a8f98/wespeaker_en_voxceleb_resnet34_LM.onnx", "ce2c5db3fb2c438f1d58de35577c951bc27ea0d41ef74968de4a480a1a59e39b", 26530589),
    ("titanet-large.onnx", "https://huggingface.co/csukuangfj/speaker-embedding-models/resolve/7829dca2f727a909e19d85983779c16db91a8f98/nemo_en_titanet_large.onnx", "d51abcf31717ef28162f26acb9d44dd4127c3d44c9b8624f699f3425daca8e77", 101405493),
    ("cohere-transcribe-2.0-nano/tokens.txt", "https://huggingface.co/csukuangfj/sherpa-onnx-cohere-transcribe-2.0-nano-int8/resolve/e8087fbfca7657daa7b26e19b91f4c4ce4f366ac/tokens.txt", "21ab6cd6f8e45f78021764f2e904e66434ff3a82508463a7f0a218eada320899", 207432),
    ("cohere-transcribe-2.0-nano/decoder.int8.onnx", "https://huggingface.co/csukuangfj/sherpa-onnx-cohere-transcribe-2.0-nano-int8/resolve/e8087fbfca7657daa7b26e19b91f4c4ce4f366ac/cohere-decoder.int8.onnx", "2cf352c3c11f894d5bee528a5adbaa66751dd541655996085e3fb0d7a52ed706", 199935724),
    ("cohere-transcribe-2.0-nano/encoder.int8.onnx", "https://huggingface.co/csukuangfj/sherpa-onnx-cohere-transcribe-2.0-nano-int8/resolve/e8087fbfca7657daa7b26e19b91f4c4ce4f366ac/cohere-encoder.int8.onnx", "7625f9d004119645e2060e4838ac89eeece62b7908d69b210a4d33af56723104", 754558826),
];
/// What earlier versions of Dive heard with. "light" was the note that a PC is too slow for all of them.
const BEFORE: [&str; 5] = ["parakeet-tdt-0.6b-v2", "parakeet-tdt-0.6b-v3", "parakeet-tdt-110m", "nemotron-speech-streaming-en-0.6b", "light"];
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
pub fn fetch((name, address, digest, bytes): (&str, &str, &str, u64), to: &Path, (before, size): (u64, u64), say: Say) -> Result {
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
/// Its SHA-256.
pub fn sum(path: &Path) -> Result<String> {
    let (mut file, mut seen, mut block) = (File::open(path).map_err(fault)?, Sha256::new(), vec![0; 1 << 20]);
    loop {
        let n = file.read(&mut block).map_err(fault)?;
        if n == 0 { return Ok(seen.finalize().iter().map(|b| format!("{b:02x}")).collect()) }
        seen.update(&block[..n]);
    }
}
fn agent() -> ureq::Agent {
    let wait = Some(Duration::from_secs(60));
    // the encryption of Windows, with the certificates it trusts
    let safe = ureq::tls::TlsConfig::builder().provider(ureq::tls::TlsProvider::NativeTls).root_certs(ureq::tls::RootCerts::PlatformVerifier).build();
    ureq::Agent::config_builder().tls_config(safe).timeout_connect(wait).timeout_recv_response(wait).timeout_per_read(wait).build().into()
}
/// A short text from the web, of at most so many bytes.
pub fn text(address: &str, most: u64) -> Result<String> {
    agent().get(address).call().map_err(fault)?.body_mut().with_config().limit(most).read_to_string().map_err(fault)
}
/// The rest of the file, after what is there already.
fn once(address: &str, bytes: u64, part: &Path, told: &dyn Fn(u64) -> Result) -> std::result::Result<(), Trouble> {
    if long(part) > bytes { let _ = fs::remove_file(part); }
    let had = long(part);
    if had == bytes && bytes > 0 { return Ok(()) }
    // as it is: packed once more it could not go on in the middle
    let mut ask = agent().get(address).header("accept-encoding", "identity");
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
    if let Some(gb) = lacks(&MODELS, folder, speech::free(folder)) { return failed(format!("The disk is too full for the speech model. Free {gb} GB more on it")) }
    models(&MODELS, folder, say)?;
    if !folder.join(SILERO.0).is_file() { fs::write(folder.join(SILERO.0), SILERO.1).map_err(fault)? }
    let model = folder.join(speech::MODEL);
    if !speech::prepared(&model) {
        say(Step::Preparing { name: speech::MODEL.into() })?;
        if let Err(e) = speech::prepare(&model) { say(Step::Note { text: format!("{e}. Dive will take longer to start and need more memory") })? }
    }
    tidy(folder);
    say(Step::Ready)
}
/// Takes away the speech models of earlier versions, up to 7 GB, once what Dive hears with now is there.
pub fn tidy(folder: &Path) {
    if !complete(folder) { return }
    for old in BEFORE.map(|b| folder.join(b)) { let _ = if old.is_dir() { fs::remove_dir_all(old) } else { fs::remove_file(old) }; }
}
/// How many GB the disk lacks for those of these models that are not there yet. They leave one free. 0: Windows does not say how much there is.
pub fn lacks(items: &[Item], folder: &Path, free: u64) -> Option<u64> {
    let missing: u64 = items.iter().filter(|m| !folder.join(m.0).is_file()).map(|m| m.3).sum();
    (missing > 0 && free > 0 && free < missing + (1 << 30)).then(|| (missing + (1 << 30) - free).div_ceil(1 << 30))
}
/// Whether everything is there that Dive hears with.
pub fn complete(folder: &Path) -> bool { MODELS.iter().map(|m| m.0).chain([SILERO.0]).all(|m| folder.join(m).is_file()) }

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
        Step::Ready => println!("  The speech model is ready"),
        Step::Note { text } => println!("  {text}"),
    }
    Ok(())
}

/// get_models [folder] [--only-font]. Returns the exit code.
pub fn main(args: &[String]) -> i32 {
    if args.iter().any(|a| a == "-h" || a == "--help") {
        println!("get_models [folder] [--only-font]\n\nDownloads the speech model, 1.1 GB, and the font. Skips what is already there.\n\nfolder       where the models go\n--only-font  leaves out the speech model");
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
