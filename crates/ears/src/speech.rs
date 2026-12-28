//! The speech model, opened so that it costs little.
//!
//! As it is downloaded, it takes 1.2 s of work and 700 MB of memory of its own before it hears anything: onnxruntime reads the
//! file, improves the network and packs every weight again for this processor. So that is done once, and the result is kept next to the model, in `fast`.
//! From then on the system maps the packed weights straight from the disk. They are memory it can take back at any time, and they load only when they are used.
use std::fs;
use std::path::Path;
use std::sync::OnceLock;

use dive_types::{Fault, Result, failed};
use ort::{AsPointer, environment::Environment, logging::LogLevel, session::Session};

pub(crate) use crate::sys::free;
pub use crate::sys::memory;

/// The folder of the model, and its parts as they are downloaded.
pub const MODEL: &str = "cohere-transcribe-2.0-nano";
pub const PARTS: [&str; 2] = ["encoder.int8.onnx", "decoder.int8.onnx"];
pub(crate) const FAST: &str = "fast";
fn weights(part: &str) -> String { format!("{}.bin", part.split('.').next().unwrap_or(part)) }
const NOTE: &str = "made_for.txt";

pub(crate) fn fault(e: impl std::fmt::Display) -> Fault {
    Fault::Failed(e.to_string())
}

unsafe extern "C" {
    fn OrtGetApiBase() -> *const ort::sys::OrtApiBase;
}
/// `ort` uses the onnxruntime that is linked into sherpa-onnx, so that there is only one of it in the exe. All models work in the same piece of memory:
/// with one each, three times 270 MB stayed taken after the first long sentence.
pub fn runtime() -> Result<&'static Environment> {
    static READY: OnceLock<Option<Environment>> = OnceLock::new();
    let start = || {
        crate::sys::any_path();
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

/// What the prepared weights fit: this processor, this onnxruntime and this download.
fn made_for(folder: &Path) -> Result<String> {
    let version = unsafe { std::ffi::CStr::from_ptr(((*OrtGetApiBase()).GetVersionString)()) }.to_string_lossy().into_owned();
    let mut sizes = Vec::new();
    for part in PARTS {
        sizes.push(fs::metadata(folder.join(part)).map_err(fault)?.len().to_string());
    }
    Ok(format!("2 onnxruntime {version}, processor {}, sizes {}", crate::sys::processor(), sizes.join(" ")))
}

/// Whether that is done and still fits.
pub fn prepared(folder: &Path) -> bool {
    made_for(folder).is_ok_and(|want| fs::read_to_string(folder.join(FAST).join(NOTE)).is_ok_and(|s| s == want))
}

/// Prepares one model for this PC, about 3 s and 1.6 GB on the disk, unless that is done already. An error only means that it is opened the slow way.
pub fn prepare(folder: &Path) -> Result {
    static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(()); // two at once would write the same files
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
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
    if free(folder) < 3 << 30 {
        return failed("There is too little space on the disk to prepare the speech model");
    }
    let tmp = folder.join(format!("{FAST}.{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);
    let make = || -> Result {
        fs::create_dir_all(&tmp).map_err(fault)?;
        let env = runtime()?;
        for part in PARTS {
            let build = || -> ort::Result<Session> {
                Session::builder(env)?
                    .with_intra_threads(4)?
                    .with_optimized_model_path(tmp.join(part))?
                    .with_config_entry("session.optimized_model_external_initializers_file_name", weights(part))?
                    .with_config_entry("session.optimized_model_external_initializers_min_size_in_bytes", "1024")?
                    .with_config_entry("session.save_external_prepacked_constant_initializers", "1")?
                    .commit_from_file(folder.join(part))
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

/// Gives the room of the mapped weights back. They stay cached while nobody else needs the space, so the next word finds them within milliseconds.
pub fn rest(folder: &Path) {
    let of = folder.file_name().unwrap_or_default().to_string_lossy();
    let names: Vec<String> = PARTS.iter().map(|p| format!("\\{of}\\{FAST}\\{}", weights(p)).to_lowercase()).collect();
    crate::sys::give_back(&names);
}
