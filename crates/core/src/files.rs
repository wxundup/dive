//! config.json and data/history.json, as the Python version wrote them.
use std::io::{ErrorKind, Write};
use std::path::Path;
use std::time::Duration;

use dive_types::{Fault, Result, Value};
use parking_lot::Mutex;
use serde_json::ser::{PrettyFormatter, Serializer};

pub fn read_json(path: &Path) -> Option<Value> {
    serde_json::from_slice(&std::fs::read(path).ok()?).ok()
}

static WRITING: Mutex<()> = Mutex::new(());

/// One at a time, because a command and a job in the background can end together. A virus scanner may hold the file for a moment.
pub fn write_json(path: &Path, value: &Value) -> Result {
    let _one = WRITING.lock();
    let mut text = vec![];
    let mut write = || -> std::io::Result<()> {
        serde::Serialize::serialize(value, &mut Serializer::with_formatter(&mut text, PrettyFormatter::with_indent(b" ")))?;
        if let Some(folder) = path.parent() {
            std::fs::create_dir_all(folder)?;
        }
        let new = path.with_file_name(format!("{}.tmp", path.file_name().unwrap_or_default().to_string_lossy()));
        // the line ends of a text file on Windows, as Python wrote them. Those inside of texts are written as \n
        let text = String::from_utf8_lossy(&text).replace('\n', "\r\n");
        std::fs::File::create(&new)?.write_all(text.as_bytes())?;
        for wait in [20, 100, 300, 0] {
            match std::fs::rename(&new, path) {
                Err(e) if e.kind() == ErrorKind::PermissionDenied && wait > 0 => std::thread::sleep(Duration::from_millis(wait)),
                done => return done,
            }
        }
        Ok(())
    };
    write().map_err(|e| Fault::Failed(e.to_string()))
}
