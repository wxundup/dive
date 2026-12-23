//! The download, with a small server on this PC in the place of GitHub.
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};

use dive_ears::get_models::{Item, NEEDED, Step, fonts, models};
use dive_types::Fault;
use sha2::{Digest, Sha256};

/// Serves this, and leaves out the end for the first `short` requests. Returns the address and how often it was asked.
fn serve(body: Vec<u8>, short: usize) -> (&'static str, &'static AtomicUsize) {
    let (door, asked): (_, &'static AtomicUsize) = (TcpListener::bind("127.0.0.1:0").unwrap(), Box::leak(Box::default()));
    let at = door.local_addr().unwrap();
    std::thread::spawn(move || {
        for c in door.incoming() {
            let (mut c, mut head) = (c.unwrap(), [0; 4096]);
            let _ = c.read(&mut head);
            let n = if asked.fetch_add(1, SeqCst) < short { body.len() / 2 } else { body.len() };
            let _ = write!(c, "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
            let _ = c.write_all(&body[..n]);
        }
    });
    (Box::leak(format!("http://{at}/model.tar.bz2").into_boxed_str()), asked)
}
fn sum(b: &[u8]) -> &'static str {
    Box::leak(Sha256::digest(b).iter().map(|b| format!("{b:02x}")).collect::<String>().into_boxed_str())
}
fn archive(names: &[&str]) -> Vec<u8> {
    let mut t = tar::Builder::new(bzip2::write::BzEncoder::new(vec![], bzip2::Compression::best()));
    for n in names {
        let text = format!("this is {n}");
        let mut h = tar::Header::new_gnu();
        h.set_size(text.len() as u64);
        h.set_mode(0o644);
        t.append_data(&mut h, format!("some-model/{n}"), text.as_bytes()).unwrap();
    }
    t.into_inner().unwrap().finish().unwrap()
}
struct Folder(PathBuf);
impl Folder {
    fn new(name: &str) -> Self {
        let p = std::env::temp_dir().join(format!("dive_get_models_{name}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(&p).unwrap();
        Self(p)
    }
    fn names(&self) -> Vec<String> {
        let mut v: Vec<_> = std::fs::read_dir(&self.0).unwrap().map(|f| f.unwrap().file_name().to_string_lossy().into_owned()).collect();
        v.sort();
        v
    }
}
impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
fn said(f: impl FnOnce(&(dyn Fn(Step) -> dive_types::Result + Sync)) -> dive_types::Result) -> (dive_types::Result, Vec<Step>) {
    let steps = Mutex::new(vec![]);
    let r = f(&|s| { steps.lock().unwrap().push(s); Ok(()) });
    (r, steps.into_inner().unwrap())
}

#[test]
fn gets_unpacks_and_skips() {
    let (dir, body) = (Folder::new("whole"), archive(&["README.md", "encoder.int8.onnx", "decoder.int8.onnx", "test_wavs/0.wav", "joiner.int8.onnx", "tokens.txt"]));
    let one = b"a single file".to_vec();
    let items: [Item; 2] = [("one.onnx", Box::leak(serve(one.clone(), 0).0.replace(".tar.bz2", ".onnx").into_boxed_str()), sum(&one)), ("speech", serve(body.clone(), 0).0, sum(&body))];
    let (r, steps) = said(|s| models(&items, &dir.0, s));
    r.unwrap();
    assert_eq!(dir.names(), ["one.onnx", "speech"]);
    assert_eq!(std::fs::read(dir.0.join("one.onnx")).unwrap(), one);
    for n in NEEDED {
        assert_eq!(std::fs::read_to_string(dir.0.join("speech").join(n)).unwrap(), format!("this is {n}"));
    }
    assert!(!dir.0.join("speech/README.md").exists());
    assert!(steps.contains(&Step::Getting { name: "speech".into(), done: body.len() as u64, size: body.len() as u64, file: 2, of: 2 }));
    let (r, steps) = said(|s| models(&items, &dir.0, s));
    r.unwrap();
    assert_eq!(steps, [Step::There { name: "one.onnx".into() }, Step::There { name: "speech".into() }]);
}
#[test]
fn tries_again_when_the_connection_drops() {
    let (dir, body) = (Folder::new("drops"), archive(&NEEDED));
    let (address, asked) = serve(body.clone(), 2);
    let (r, steps) = said(|s| models(&[("speech", address, sum(&body))], &dir.0, s));
    r.unwrap();
    assert_eq!((asked.load(SeqCst), steps.iter().filter(|s| matches!(s, Step::Again { .. })).count(), dir.names()), (3, 2, vec!["speech".to_string()]));
}
#[test]
fn gives_up_after_three_tries() {
    let (dir, (address, asked)) = (Folder::new("never"), serve(archive(&NEEDED), 9));
    let (r, _) = said(|s| models(&[("speech", address, "")], &dir.0, s));
    let Err(Fault::Failed(e)) = r else { panic!("{r:?}") };
    assert!(e.starts_with("Could not download speech: ") && e.ends_with(". Check the connection and try again"), "{e}");
    assert_eq!((asked.load(SeqCst), dir.names().len()), (3, 0));
}
#[test]
fn refuses_what_was_changed() {
    let (dir, (address, asked)) = (Folder::new("changed"), serve(archive(&NEEDED), 0));
    let (r, _) = said(|s| models(&[("speech", address, sum(b"something else"))], &dir.0, s));
    assert_eq!(r, Err(Fault::Failed("speech is damaged or was changed. Nothing was installed from it. Try again".into())));
    assert_eq!((asked.load(SeqCst), dir.names().len()), (1, 0));
    let body = archive(&NEEDED[1..]);
    let (r, _) = said(|s| models(&[("speech", serve(body.clone(), 0).0, sum(&body))], &dir.0, s));
    assert!(matches!(r, Err(Fault::Failed(e)) if e.ends_with("does not hold the expected files")));
    assert_eq!(dir.names().len(), 0);
}
#[test]
fn a_font_stops_nothing_and_the_user_stops_everything() {
    let dir = Folder::new("font");
    let (r, steps) = said(|s| fonts(&[("a.woff2", serve(b"font".to_vec(), 0).0, "no")], &dir.0, s));
    r.unwrap();
    assert!(matches!(steps.last(), Some(Step::Note { text }) if text.ends_with(". Dive uses the font of Windows instead")));
    let r = models(&[("speech", serve(archive(&NEEDED), 0).0, "")], &dir.0, &|_| Err(Fault::Stopped));
    assert_eq!(r, Err(Fault::Stopped));
    assert!(!dir.0.join("speech").exists() && !dir.names().iter().any(|n| n.starts_with("tmp")));
}
