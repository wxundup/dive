//! Signs a release, so that every installed Dive takes it. See docs/development.md.
//! sign new-key <file>: makes the key, once. Its other half goes into `KEY` in update.rs.
//! sign <file of the key> <folder with Dive-Setup.exe and Dive.dmg>: writes update.json there.
use std::path::Path;

use dive_app::update::{self, KEY, NOW};
use dive_ears::get_models::sum;
use dive_types::{Map, Value, json};
use ed25519_dalek::{Signer, SigningKey};

fn hex(all: &[u8]) -> String { all.iter().map(|b| format!("{b:02x}")).collect() }
fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [first, second] = &args[..] else { panic!("sign new-key <file>, or sign <file of the key> <folder>") };
    if first == "new-key" {
        let key = SigningKey::from_bytes(&rand::random());
        let mut to = std::fs::File::options().write(true).create_new(true).open(second).expect("a new file: a key that is lost cannot be made again");
        std::io::Write::write_all(&mut to, hex(key.as_bytes()).as_bytes()).expect("the key");
        return println!("{:?}", key.verifying_key().to_bytes());
    }
    let key = SigningKey::from_bytes(&update::bytes(std::fs::read_to_string(first).expect("the key").trim()).expect("a key"));
    let folder = Path::new(second);
    let mut files = Map::new();
    for name in ["Dive-Setup.exe", "Dive.dmg"] {
        let at = folder.join(name);
        // a release without one of the two would leave its users without it
        files.insert(name.into(), json!({"sha256": sum(&at).unwrap_or_else(|e| panic!("{name}: {e}")), "bytes": at.metadata().expect(name).len()}));
    }
    let text = json!({"version": NOW, "files": Value::Object(files)}).to_string();
    let signed = format!("{}\n{text}", hex(&key.sign(text.as_bytes()).to_bytes()));
    update::read(&signed, &KEY).expect("what an installed Dive accepts: this is another key than the one in update.rs");
    std::fs::write(folder.join("update.json"), signed).expect("update.json");
    println!("Dive {NOW} is signed: {}", folder.join("update.json").display());
}
