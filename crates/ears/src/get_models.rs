//! Downloads the speech models into models/, about 1.5 GB, the one that hears when a sentence is over, and the font. Skips what is already there. Every file
//! is checked before it is used. At the end the big ones are prepared for this PC, see speech.rs, which takes another 3.6 GB on the disk.
use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{BufReader, IsTerminal, Read, Write};
use std::path::{Path, PathBuf};
use std::thread;
use std::time::Duration;

use dive_types::{Fault, Result, failed, home};
use sha2::{Digest, Sha256};

use crate::speech::{self, fault};

pub const FROM: &str = "https://github.com/k2-fsa/sherpa-onnx/releases/download/asr-models/";
pub const NEEDED: [&str; 4] = ["encoder.int8.onnx", "decoder.int8.onnx", "joiner.int8.onnx", "tokens.txt"];
/// folder or file, download, SHA-256
pub type Item = (&'static str, &'static str, &'static str);
/// Smart Turn is by Daily, BSD-2-Clause
pub const MODELS: [Item; 7] = [
    ("silero_vad.onnx", "silero_vad.onnx", "9e2449e1087496d8d4caba907f23e0bd3f78d91fa552479bb9c23ac09cbb1fd6"),
    ("smart-turn-v3.2-cpu.onnx", "https://huggingface.co/pipecat-ai/smart-turn-v3/resolve/f766f81d3cfdf7737ac64aad813d91bbfd56bf93/smart-turn-v3.2-cpu.onnx", "2bb026316b14a660486a75b1733cd3fbab8c2fd0314dc9af7be49f8cca967e4f"),
    ("wespeaker-resnet34-lm.onnx", "https://github.com/k2-fsa/sherpa-onnx/releases/download/speaker-recongition-models/wespeaker_en_voxceleb_resnet34_LM.onnx", "ce2c5db3fb2c438f1d58de35577c951bc27ea0d41ef74968de4a480a1a59e39b"),
    ("titanet-large.onnx", "https://github.com/k2-fsa/sherpa-onnx/releases/download/speaker-recongition-models/nemo_en_titanet_large.onnx", "d51abcf31717ef28162f26acb9d44dd4127c3d44c9b8624f699f3425daca8e77"),
    ("nemotron-speech-streaming-en-0.6b", "sherpa-onnx-nemotron-speech-streaming-en-0.6b-int8-2026-01-14.tar.bz2", "e4d001a058a6f736fa4f59accfd61bd03465fd2f8b4a8864079b2c3f86c74ac8"),
    ("parakeet-tdt-0.6b-v3", "sherpa-onnx-nemo-parakeet-tdt-0.6b-v3-int8.tar.bz2", "a2bc508667e1016024d4a335627c1f3d866a0b9e70a2279fed299b18e756e3d1"),
    ("parakeet-tdt-0.6b-v2", "sherpa-onnx-nemo-parakeet-tdt-0.6b-v2-int8.tar.bz2", "6fc4426b54aa549a0019b8a75b8dea59164e71790a37ac56a045ad57f915f714"),
];
/// General Sans. Its license lets everyone use it but nobody pass it on, so each copy of Dive gets it from its maker
pub const FONTS: [Item; 2] = [
    ("general-sans-500.woff2", "https://cdn.fontshare.com/wf/3RZHWSNONLLWJK3RLPEKUZOMM56GO4LJ/BPDRY7AHVI3MCDXXVXTQQ76H3UXA63S3/SB2OEB6IKZPRR6JT4GFJ2TFT6HBB6AZN.woff2", "c30377df1de8444d07161725c751f458beec07c28034df2fd275d1aa587a239f"),
    ("general-sans-600.woff2", "https://cdn.fontshare.com/wf/K46YRH762FH3QJ25IQM3VAXAKCHEXXW4/ISLWQPUZHZF33LRIOTBMFOJL57GBGQ4B/3ZLMEXZEQPLTEPMHTQDAUXP5ZZXCZAEN.woff2", "94a2a0e1ef59728eb65498ed7fe26e5af7e2858a3a4a278a89ac1f83a0544945"),
];

/// What is going on, for the one who waits.
#[derive(Debug, Clone, PartialEq)]
pub enum Step {
    There { name: String },
    /// bytes so far and in all, 0 when nobody said how many. File `file` of `of` that are missing
    Getting { name: String, done: u64, size: u64, file: usize, of: usize },
    Got { name: String, size: u64 },
    /// the connection dropped, with the reason
    Again { why: String },
    /// makes a model ready for this PC, which takes a few seconds
    Preparing { name: String },
    Ready,
    /// something that stops nothing
    Note { text: String },
}
/// Hears every step. An error from it ends the download, and nothing half finished stays behind.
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

/// Tries three times, because one of these files is 480 MB and a connection can drop.
pub fn fetch(item: Item, count: (usize, usize), path: &Path, say: Say) -> Result {
    let name = item.0;
    for left in (0..3).rev() {
        match once(item, count, path, say) {
            Ok(()) => return Ok(()),
            Err(Trouble::Final(f)) => return Err(f),
            Err(Trouble::Dropped(e)) if left == 0 => return failed(format!("Could not download {name}: {e}. Check the connection and try again")),
            Err(Trouble::Dropped(e)) => {
                say(Step::Again { why: e })?;
                thread::sleep(Duration::from_secs(3));
            }
        }
    }
    Ok(())
}

fn once((name, download, digest): Item, (file, of): (usize, usize), path: &Path, say: Say) -> std::result::Result<(), Trouble> {
    let address = if download.contains("://") { download.to_string() } else { format!("{FROM}{download}") };
    let wait = Some(Duration::from_secs(60));
    // the encryption of Windows, with the certificates it trusts
    let safe = ureq::tls::TlsConfig::builder().provider(ureq::tls::TlsProvider::NativeTls).root_certs(ureq::tls::RootCerts::PlatformVerifier).build();
    let agent: ureq::Agent = ureq::Agent::config_builder().tls_config(safe).timeout_connect(wait).timeout_recv_response(wait).timeout_per_read(wait).build().into();
    // as it is: a server that packs it once more would hide its size
    let mut r = agent.get(&address).header("accept-encoding", "identity").call().map_err(dropped)?;
    let size = r.headers().get("content-length").and_then(|v| v.to_str().ok()?.parse().ok()).unwrap_or(0u64);
    let (mut from, mut to) = (r.body_mut().as_reader(), File::create(path).map_err(dropped)?);
    let (mut seen, mut done, mut block) = (Sha256::new(), 0, vec![0; 1 << 20]);
    let mut told = u64::MAX;
    loop {
        let n = from.read(&mut block).map_err(dropped)?;
        if n == 0 {
            break;
        }
        to.write_all(&block[..n]).map_err(dropped)?;
        seen.update(&block[..n]);
        done += n as u64;
        if told != done >> 20 {
            told = done >> 20;
            say(Step::Getting { name: name.into(), done, size, file, of })?;
        }
    }
    if done < size {
        return Err(dropped("the file ended early"));
    }
    say(Step::Got { name: name.into(), size: done })?;
    let got: String = seen.finalize().iter().map(|b| format!("{b:02x}")).collect();
    if got != digest {
        return Err(Trouble::Final(Fault::Failed(format!("{name} is damaged or was changed. Nothing was installed from it. Try again"))));
    }
    Ok(())
}

fn there(to: &Path) -> bool {
    to.is_file() || NEEDED.iter().all(|n| to.join(n).is_file())
}
/// A folder that goes away again, whatever happens.
struct Temporary(PathBuf);
impl Drop for Temporary {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
/// Takes the needed files out of the archive and puts them in place, all at once.
fn unpack(download: &str, got: &Path, tmp: &Temporary, to: &Path) -> Result {
    let out = tmp.0.join("out");
    fs::create_dir(&out).map_err(fault)?;
    let packed = BufReader::with_capacity(1 << 20, File::open(got).map_err(fault)?);
    let mut archive = tar::Archive::new(bzip2::read::BzDecoder::new(packed));
    let mut found = HashSet::new();
    for m in archive.entries().map_err(fault)? {
        let mut m = m.map_err(fault)?;
        let name = m.path().ok().and_then(|p| Some(p.file_name()?.to_str()?.to_string())).unwrap_or_default();
        if m.header().entry_type().is_file() && NEEDED.contains(&name.as_str()) {
            std::io::copy(&mut m, &mut File::create(out.join(&name)).map_err(fault)?).map_err(fault)?;
            found.insert(name);
        }
    }
    if found.len() != NEEDED.len() {
        return failed(format!("{download} does not hold the expected files"));
    }
    let _ = fs::remove_dir_all(to);
    fs::rename(&out, to).map_err(fault)
}

/// Gets the models that are missing. While one is unpacked, the next one is already on its way.
pub fn models(items: &[Item], folder: &Path, say: Say) -> Result {
    fs::create_dir_all(folder).map_err(fault)?;
    let (have, missing): (Vec<Item>, Vec<Item>) = items.iter().partition(|i| there(&folder.join(i.0)));
    for i in have {
        say(Step::There { name: i.0.into() })?;
    }
    thread::scope(|s| {
        let mut unpacking = vec![];
        for (i, item) in missing.iter().enumerate() {
            let (name, download, _) = *item;
            let to = folder.join(name);
            let tmp = Temporary(folder.join(format!("tmp{}-{i}", std::process::id())));
            fs::create_dir_all(&tmp.0).map_err(fault)?;
            let got = tmp.0.join("download");
            fetch(*item, (i + 1, missing.len()), &got, say)?;
            if download.ends_with(".tar.bz2") {
                unpacking.push(s.spawn(move || unpack(download, &got, &tmp, &to)));
            } else {
                fs::rename(&got, &to).map_err(fault)?;
            }
        }
        unpacking.into_iter().try_for_each(|u| u.join().unwrap_or_else(|_| failed("The download could not be unpacked")))
    })
}

/// Everything Dive needs to hear, in that folder, ready to be opened. Dive calls this itself when it starts for the first time.
pub fn get(folder: &Path, say: Say) -> Result {
    models(&MODELS, folder, say)?;
    for name in MODELS.iter().map(|m| m.0).filter(|n| folder.join(n).is_dir()) {
        if !speech::prepared(&folder.join(name)) {
            say(Step::Preparing { name: name.into() })?;
            if let Err(e) = speech::prepare(&folder.join(name)) {
                say(Step::Note { text: format!("{e}. Dive will take longer to start and need more memory") })?;
            }
        }
    }
    say(Step::Ready)
}
/// Whether all models are there.
pub fn complete(folder: &Path) -> bool {
    MODELS.iter().all(|m| there(&folder.join(m.0)))
}

/// Without them Dive shows its text in the font of Windows, so a failure here stops nothing.
pub fn fonts(items: &[Item], folder: &Path, say: Say) -> Result {
    fs::create_dir_all(folder).map_err(fault)?;
    let missing: Vec<&Item> = items.iter().filter(|i| !folder.join(i.0).is_file()).collect();
    for (i, item) in missing.iter().enumerate() {
        let (to, part) = (folder.join(item.0), folder.join(format!("{}.part", item.0)));
        match fetch(**item, (i + 1, missing.len()), &part, say).and_then(|_| fs::rename(&part, &to).map_err(fault)) {
            Ok(()) => (),
            Err(Fault::Failed(e)) => say(Step::Note { text: format!("{e}. Dive uses the font of Windows instead") })?,
            Err(stopped) => return Err(stopped),
        }
    }
    Ok(())
}

/// The steps as lines of text.
pub fn print(step: Step) -> Result {
    match step {
        Step::There { name } => println!("{name}  already there"),
        Step::Getting { name, done, size, .. } => {
            if std::io::stdout().is_terminal() {
                print!("\r{name}  {} of {} MB", done >> 20, size >> 20);
                let _ = std::io::stdout().flush();
            }
        }
        Step::Got { name, size } => println!("\r{name}  {} MB        ", (size >> 20).max(1)),
        Step::Again { why } => println!("\nThe connection dropped ({why}). Trying again"),
        Step::Preparing { name } => println!("{name}  is made ready for this PC"),
        Step::Ready => println!("The speech models are ready"),
        Step::Note { text } => println!("{text}"),
    }
    Ok(())
}

/// get_models [folder] [--only-font]. Returns the exit code.
pub fn main(args: &[String]) -> i32 {
    if args.iter().any(|a| a == "-h" || a == "--help") {
        println!("get_models [folder] [--only-font]\n\nDownloads the speech models, about 1.5 GB, the one that hears when a sentence is over, and the font. Skips what is already there.\n\nfolder       where the models go\n--only-font  leaves out the speech models");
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
