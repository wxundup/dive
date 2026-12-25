//! The speech models, opened so that they cost little.
//!
//! As they are downloaded, each of the three big ones takes 1.2 s of work and 700 MB of memory of its own before it hears anything: onnxruntime reads the
//! file, improves the network and packs every weight again for this processor. So that is done once, and the result is kept next to the model, in `fast`.
//! From then on Windows maps the packed weights straight from the disk. They are memory it can take back at any time, and they load only when they are used.
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use dive_types::{Fault, Result, failed};
use ort::{AsPointer, environment::Environment, logging::LogLevel, session::Session};
use sherpa_onnx::{
    OfflineRecognizer, OfflineRecognizerConfig, OfflineTransducerModelConfig, OnlineRecognizer, OnlineRecognizerConfig, OnlineTransducerModelConfig,
};
use windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
use windows::Win32::System::{Memory::*, ProcessStatus::GetMappedFileNameW, Threading::GetCurrentProcess};
use windows::core::HSTRING;

/// The parts of one model, as they are downloaded.
pub const PARTS: [&str; 3] = ["encoder.int8.onnx", "decoder.int8.onnx", "joiner.int8.onnx"];
pub(crate) const FAST: &str = "fast";
const WEIGHTS: &str = "encoder.bin";
const NOTE: &str = "made_for.txt";

pub(crate) fn fault(e: impl std::fmt::Display) -> Fault {
    Fault::Failed(e.to_string())
}

unsafe extern "C" {
    fn OrtGetApiBase() -> *const ort::sys::OrtApiBase;
    fn setlocale(category: i32, locale: *const std::ffi::c_char) -> *mut std::ffi::c_char;
}
/// `ort` uses the onnxruntime that is linked into sherpa-onnx, so that there is only one of it in the exe. All models work in the same piece of memory:
/// with one each, three times 270 MB stayed taken after the first long sentence.
pub fn runtime() -> Result<&'static Environment> {
    static READY: OnceLock<Option<Environment>> = OnceLock::new();
    let start = || {
        // sherpa-onnx opens some files with plain C++ streams. Without this a path with ë or 田 in it, as in many user names, is not found, and then it ends the whole program
        const LC_CTYPE: i32 = 2;
        unsafe { setlocale(LC_CTYPE, c".UTF8".as_ptr()) };
        let api = unsafe { ((*OrtGetApiBase()).GetApi)(ort::sys::ORT_API_VERSION) };
        if api.is_null() {
            return None;
        }
        ort::set_api(unsafe { std::ptr::read(api) });
        let env = ort::init().with_name("dive").with_telemetry(false).build().ok()?;
        env.set_log_level(LogLevel::Error);
        let (mut place, mut rules) = (std::ptr::null_mut(), std::ptr::null_mut());
        unsafe {
            let api = ort::api();
            let made = (api.CreateCpuMemoryInfo)(ort::sys::OrtAllocatorType::OrtArenaAllocator, ort::sys::OrtMemType::OrtMemTypeDefault, &mut place);
            if !made.0.is_null() || !(api.CreateArenaCfg)(0, 1, -1, -1, &mut rules).0.is_null() {
                return None;
            }
            let shared = (api.CreateAndRegisterAllocator)(env.ptr().cast_mut(), place, rules);
            (api.ReleaseArenaCfg)(rules);
            (api.ReleaseMemoryInfo)(place);
            shared.0.is_null().then_some(env)
        }
    };
    READY.get_or_init(start).as_ref().ok_or(Fault::Failed("The speech library does not fit this version of Dive".into()))
}

/// The parts this model has: the one of Cohere has no joiner.
fn own(folder: &Path) -> impl Iterator<Item = &'static str> { PARTS.into_iter().filter(|p| *p != PARTS[2] || folder.join(p).exists()) }

/// What the prepared weights fit: this processor, this onnxruntime and this download.
fn made_for(folder: &Path) -> Result<String> {
    use std::arch::x86_64::__cpuid;
    let mut cpu = Vec::new();
    for leaf in [0u32, 1, 7, 0x8000_0002, 0x8000_0003, 0x8000_0004] {
        #[allow(unused_unsafe)]
        let r = unsafe { __cpuid(leaf) };
        // leaf 1 also says which core was asked, in ebx
        cpu.push(format!("{:x}.{:x}.{:x}.{:x}", r.eax, if leaf == 1 { 0 } else { r.ebx }, r.ecx, r.edx));
    }
    let version = unsafe { std::ffi::CStr::from_ptr(((*OrtGetApiBase()).GetVersionString)()) }.to_string_lossy().into_owned();
    let mut sizes = Vec::new();
    for part in own(folder) {
        sizes.push(fs::metadata(folder.join(part)).map_err(fault)?.len().to_string());
    }
    Ok(format!("1 onnxruntime {version}, processor {}, sizes {}", cpu.join(" "), sizes.join(" ")))
}

/// Free space on the disk of a folder, in bytes.
pub(crate) fn free(folder: &Path) -> u64 {
    let mut left = 0;
    unsafe { GetDiskFreeSpaceExW(&HSTRING::from(folder), Some(&mut left), None, None) }.map_or(0, |_| left)
}

/// Whether that is done and still fits.
pub fn prepared(folder: &Path) -> bool {
    made_for(folder).is_ok_and(|want| fs::read_to_string(folder.join(FAST).join(NOTE)).is_ok_and(|s| s == want))
}

/// Prepares one model for this PC, about 2 s and 1.2 GB on the disk, unless that is done already. An error only means that it is opened the slow way.
pub fn prepare(folder: &Path) -> Result {
    if prepared(folder) {
        return Ok(());
    }
    let (to, want) = (folder.join(FAST), made_for(folder)?);
    let _ = fs::remove_dir_all(&to);
    for left in fs::read_dir(folder).map_err(fault)?.flatten() { // of a Dive that was closed in the middle of this
        let old = left.metadata().and_then(|m| m.modified()).is_ok_and(|t| t.elapsed().is_ok_and(|t| t.as_secs() > 600));
        if old && left.file_name().to_string_lossy().starts_with("fast.") {
            let _ = fs::remove_dir_all(left.path());
        }
    }
    if free(folder) < 6 << 30 {
        return failed("There is too little space on the disk to prepare the speech models");
    }
    let tmp = folder.join(format!("{FAST}.{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);
    let make = || -> Result {
        fs::create_dir_all(&tmp).map_err(fault)?;
        let env = runtime()?;
        for part in own(folder) {
            let build = || -> ort::Result<Session> {
                let mut o = Session::builder(env)?.with_intra_threads(4)?.with_optimized_model_path(tmp.join(part))?;
                if part == PARTS[0] {
                    o = o
                        .with_config_entry("session.optimized_model_external_initializers_file_name", WEIGHTS)?
                        .with_config_entry("session.optimized_model_external_initializers_min_size_in_bytes", "1024")?
                        .with_config_entry("session.save_external_prepacked_constant_initializers", "1")?;
                }
                o.commit_from_file(folder.join(part))
            };
            build().map_err(fault)?;
        }
        fs::write(tmp.join(NOTE), &want).map_err(fault)?;
        // a virus scanner may still look at the new files
        let mut tries = 0;
        while let Err(e) = fs::rename(&tmp, &to) {
            tries += 1;
            if tries > 20 {
                return Err(fault(e));
            }
            std::thread::sleep(std::time::Duration::from_millis(250));
        }
        Ok(())
    };
    make().inspect_err(|_| {
        let _ = fs::remove_dir_all(&tmp);
    })
}

/// Writes a small file only when it says something else now.
fn put(path: &Path, text: &str) -> Result {
    if fs::read_to_string(path).is_ok_and(|s| s == text) { Ok(()) } else { fs::write(path, text).map_err(|e| Fault::Failed(format!("{}: {e}", path.display()))) }
}

/// (encoder, decoder, joiner, provider with its settings)
fn parts(folder: &Path) -> Result<([String; 3], String)> {
    let fast = prepare(folder).is_ok();
    let from = if fast { folder.join(FAST) } else { folder.to_path_buf() };
    // The threads of a model sleep until there is work. Waiting for it in a loop saved 0.01 s for each answer and cost half as much work again.
    let mut set = String::from("SessionConfig.session.intra_op.allow_spinning=0\nSessionConfig.session.use_env_allocators=1\n");
    if fast {
        set.push_str("GraphOptimizationLevel=0\n"); // it is improved already
    }
    let settings = folder.join("dive.cfg");
    put(&settings, &set)?;
    Ok((PARTS.map(|p| text(&from.join(p))), format!("cpu:{}", text(&settings))))
}
fn text(p: &Path) -> String {
    p.to_string_lossy().into_owned()
}

/// Writes the words while they are spoken.
pub fn streaming(folder: &Path, threads: i32) -> Result<OnlineRecognizer> {
    runtime()?;
    let ([encoder, decoder, joiner], provider) = parts(folder)?;
    let mut c = OnlineRecognizerConfig::default();
    c.model_config.transducer = OnlineTransducerModelConfig { encoder: Some(encoder), decoder: Some(decoder), joiner: Some(joiner) };
    c.model_config.tokens = Some(text(&folder.join("tokens.txt")));
    c.model_config.num_threads = threads;
    c.model_config.provider = Some(provider);
    c.decoding_method = Some("greedy_search".into());
    OnlineRecognizer::create(&c).ok_or(Fault::Failed("The streaming speech model does not open".into()))
}

/// Hears a whole sentence at once, and can be given names to listen for.
pub fn careful(folder: &Path, threads: i32, hint: f32) -> Result<OfflineRecognizer> {
    runtime()?;
    let vocab = folder.join("bpe.vocab");
    put(&vocab, &pieces(folder)?.iter().map(|p| format!("{p}\t-1.0\n")).collect::<String>())?;
    let ([encoder, decoder, joiner], provider) = parts(folder)?;
    let mut c = OfflineRecognizerConfig::default();
    c.model_config.transducer = OfflineTransducerModelConfig { encoder: Some(encoder), decoder: Some(decoder), joiner: Some(joiner) };
    c.model_config.tokens = Some(text(&folder.join("tokens.txt")));
    c.model_config.num_threads = threads;
    c.model_config.provider = Some(provider);
    c.model_config.model_type = Some("nemo_transducer".into());
    c.model_config.modeling_unit = Some("bpe".into());
    c.model_config.bpe_vocab = Some(text(&vocab));
    c.decoding_method = Some("modified_beam_search".into());
    c.hotwords_score = hint;
    OfflineRecognizer::create(&c).ok_or(Fault::Failed("A speech model does not open".into()))
}

pub const SMALL: &str = "parakeet-tdt-110m";
/// Seconds the small model takes for a second of sound: above the first a PC is too slow for the big ones, below the second it is not. The slowest
/// laptops sold need 0.7 and more, a fast PC 0.04. The big ones together take about three times as long as the sound lasts at 0.7.
pub const PACE: (f64, f64) = (0.2, 0.12);
/// Up to here the model of Cohere is worth its time at the end of a sentence: with it a slow PC hears its name in 97 of 100 sentences, with the small one alone in 48. For a
/// sentence of four seconds it takes seven times this long.
pub const WORTH: f64 = 0.35;
/// How many of the big speech models a PC can carry: all three, only the one of Cohere, none.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Speed { Fast, Fair, Slow }
/// What that pace allows. Below 6 GB of memory there is no room for more than the small one.
pub fn speed(pace: f64) -> Speed {
    if pace <= PACE.0 { Speed::Fast } else if pace <= WORTH && memory() > 5.5 { Speed::Fair } else { Speed::Slow }
}
/// The memory of this PC in GB.
pub fn memory() -> f64 {
    use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    let mut m = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
    if unsafe { GlobalMemoryStatusEx(&mut m) }.is_ok() { m.ullTotalPhys as f64 / 1_073_741_824.0 } else { 0.0 }
}
/// The small model, which every PC has. It leaves a core to the others.
pub fn small(folder: &Path) -> Result<OfflineRecognizer> {
    let cores = std::thread::available_parallelism().map_or(2, |n| n.get());
    careful(&folder.join(SMALL), (cores / 2).clamp(1, 4) as i32, crate::ears::HINT)
}
/// How long it takes at best, so that a moment in which something else was busy does not count.
pub fn pace(small: &OfflineRecognizer) -> f64 {
    let second = vec![0.0; crate::ears::RATE];
    (0..4).map(|_| {
        let (s, from) = (small.create_stream(), std::time::Instant::now());
        s.accept_waveform(crate::ears::RATE as i32, &second);
        small.decode(&s);
        from.elapsed().as_secs_f64()
    }).fold(f64::INFINITY, f64::min)
}
/// What this PC can carry. models: the folder with all of them.
pub fn look(models: &Path) -> Speed {
    small(models).map_or(Speed::Fast, |m| speed(pace(&m)))
}
/// A note that this PC is slow, so that it neither opens nor downloads what it cannot carry.
pub fn mark(models: &Path, speed: Speed) {
    let (file, which) = (models.join("light"), if speed == Speed::Fair { FAIR } else { "the small one" });
    let _ = if speed == Speed::Fast { fs::remove_file(file) } else { fs::write(file, format!("This PC is too slow for all of the speech models, so Dive hears with {which}. Without this file it looks again.\n")) };
}
const FAIR: &str = "the small one and the one of Cohere";
pub fn marked(models: &Path) -> Speed {
    match fs::read_to_string(models.join("light")) { Err(_) => Speed::Fast, Ok(t) if t.contains(FAIR) => Speed::Fair, Ok(_) => Speed::Slow }
}

/// The word pieces a model knows, in the form hints are spelled with.
pub fn pieces(folder: &Path) -> Result<Vec<String>> {
    let path = folder.join("tokens.txt");
    let all = fs::read_to_string(&path).map_err(|e| Fault::Failed(format!("{}: {e}", path.display())))?;
    Ok(all.lines().filter(|l| !l.trim().is_empty()).map(|l| l.rsplit_once(' ').map_or(l, |x| x.0).to_string()).collect())
}

/// Hands the mapped weights back to Windows. They stay cached while nobody else needs the space, so the next word finds them within milliseconds.
pub fn rest(folders: &[PathBuf]) {
    let names: Vec<String> = folders.iter().filter_map(|f| Some(format!("\\{}\\{FAST}\\{WEIGHTS}", f.file_name()?.to_string_lossy()).to_lowercase())).collect();
    let (mut at, mut info) = (std::ptr::null::<std::ffi::c_void>(), MEMORY_BASIC_INFORMATION::default());
    let mut name = [0u16; 1024];
    unsafe {
        while VirtualQuery(Some(at), &mut info, size_of_val(&info)) != 0 {
            if info.State == MEM_COMMIT && info.Type == MEM_MAPPED {
                let n = GetMappedFileNameW(GetCurrentProcess(), info.BaseAddress, &mut name) as usize;
                let file = String::from_utf16_lossy(&name[..n]).to_lowercase();
                if names.iter().any(|x| file.ends_with(x)) {
                    let _ = VirtualUnlock(info.BaseAddress, info.RegionSize); // it was never locked: that takes it out of the working set
                }
            }
            at = info.BaseAddress.byte_add(info.RegionSize).cast_const();
        }
    }
}
