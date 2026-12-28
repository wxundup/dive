//! The download, with a small server on this PC in the place of the real one.
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};

use dive_ears::get_models::{Item, MODELS, Step, complete, fonts, lacks, models, tidy};
use dive_types::Fault;
use sha2::{Digest, Sha256};

/// Serves this, and stops after `most` bytes for the first `short` requests. `ranges`: it can go on in the middle. Returns the address and how often it was asked.
fn serve(body: Vec<u8>, short: usize, most: usize, ranges: bool) -> (&'static str, &'static AtomicUsize) {
    let (door, asked): (_, &'static AtomicUsize) = (TcpListener::bind("127.0.0.1:0").unwrap(), Box::leak(Box::default()));
    let at = door.local_addr().unwrap();
    std::thread::spawn(move || {
        for c in door.incoming() {
            let (mut c, mut head) = (c.unwrap(), [0; 4096]);
            let n = c.read(&mut head).unwrap_or(0);
            let head = String::from_utf8_lossy(&head[..n]).to_lowercase();
            let from = head.split("range: bytes=").nth(1).and_then(|r| r.split('-').next()?.parse().ok()).filter(|_| ranges).unwrap_or(0usize);
            let rest = &body[from..];
            let n = if asked.fetch_add(1, SeqCst) < short { most.min(rest.len()) } else { rest.len() };
            let _ = write!(c, "HTTP/1.1 {}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", if from > 0 { "206 Partial Content" } else { "200 OK" }, rest.len());
            let _ = c.write_all(&rest[..n]);
        }
    });
    (Box::leak(format!("http://{at}/a.onnx").into_boxed_str()), asked)
}
fn sum(b: &[u8]) -> &'static str {
    Box::leak(Sha256::digest(b).iter().map(|b| format!("{b:02x}")).collect::<String>().into_boxed_str())
}
fn item(name: &'static str, address: &'static str, body: &[u8]) -> Item { (name, address, sum(body), body.len() as u64) }
fn body() -> Vec<u8> { (0..3 << 20).map(|i: u32| (i % 251) as u8).collect() }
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
fn agains(steps: &[Step]) -> usize { steps.iter().filter(|s| matches!(s, Step::Again { .. })).count() }

#[test]
fn gets_what_is_missing_and_skips_the_rest() {
    let (dir, big, one) = (Folder::new("whole"), body(), b"a small file".to_vec());
    let items = [item("one.onnx", serve(one.clone(), 0, 0, true).0, &one), item("speech/encoder.onnx", serve(big.clone(), 0, 0, true).0, &big)];
    let (r, steps) = said(|s| models(&items, &dir.0, s));
    r.unwrap();
    assert_eq!((dir.names(), std::fs::read(dir.0.join("one.onnx")).unwrap() == one, std::fs::read(dir.0.join("speech/encoder.onnx")).unwrap() == big), (vec!["one.onnx".into(), "speech".to_string()], true, true));
    let size = (one.len() + big.len()) as u64;
    assert_eq!(steps.last(), Some(&Step::Getting { done: size, size }), "one count for all files");
    assert_eq!(said(|s| models(&items, &dir.0, s)), (Ok(()), vec![]));
}
#[test]
fn goes_on_where_the_connection_dropped() {
    let (dir, big) = (Folder::new("drops"), body());
    // four breaks, but each time something came
    let (address, asked) = serve(big.clone(), 4, 700_000, true);
    let (r, steps) = said(|s| models(&[item("a.onnx", address, &big)], &dir.0, s));
    r.unwrap();
    assert_eq!((asked.load(SeqCst), agains(&steps), std::fs::read(dir.0.join("a.onnx")).unwrap() == big), (5, 4, true));
    // a server that cannot do that sends all of it again
    let (dir, (address, _)) = (Folder::new("again"), serve(big.clone(), 1, 700_000, false));
    said(|s| models(&[item("a.onnx", address, &big)], &dir.0, s)).0.unwrap();
    assert!(std::fs::read(dir.0.join("a.onnx")).unwrap() == big);
}
#[test]
fn gives_up_when_nothing_comes_and_goes_on_the_next_time() {
    let (dir, big) = (Folder::new("never"), body());
    std::fs::write(dir.0.join("a.onnx.part"), &big[..2_000_000]).unwrap();
    let (address, asked) = serve(big.clone(), 3, 0, true);
    let (r, _) = said(|s| models(&[item("a.onnx", address, &big)], &dir.0, s));
    let Err(Fault::Failed(e)) = r else { panic!("{r:?}") };
    assert!(e.starts_with("Could not download a.onnx: ") && e.ends_with(". Check the connection and try again"), "{e}");
    assert_eq!((asked.load(SeqCst), dir.names()), (3, vec!["a.onnx.part".to_string()]));
    said(|s| models(&[item("a.onnx", address, &big)], &dir.0, s)).0.unwrap();
    assert_eq!((asked.load(SeqCst), dir.names(), std::fs::read(dir.0.join("a.onnx")).unwrap() == big), (4, vec!["a.onnx".to_string()], true));
}
#[test]
fn refuses_what_was_changed_and_gets_over_what_was_damaged() {
    let (dir, big) = (Folder::new("changed"), body());
    let (address, asked) = serve(big.clone(), 0, 0, true);
    let (r, _) = said(|s| models(&[("a.onnx", address, sum(b"something else"), big.len() as u64)], &dir.0, s));
    assert_eq!(r, Err(Fault::Failed("a.onnx is damaged or was changed. Nothing was installed from it. Try again".into())));
    assert_eq!((asked.load(SeqCst), dir.names().len()), (2, 0));
    // what was left of an earlier try is not what it should be
    std::fs::write(dir.0.join("a.onnx.part"), vec![7; 1_000_000]).unwrap();
    said(|s| models(&[item("a.onnx", address, &big)], &dir.0, s)).0.unwrap();
    assert!(std::fs::read(dir.0.join("a.onnx")).unwrap() == big);
}
#[test]
fn a_font_stops_nothing_and_the_user_stops_everything() {
    let dir = Folder::new("font");
    let (r, steps) = said(|s| fonts(&[("a.woff2", serve(b"font".to_vec(), 0, 0, true).0, "no", 4)], &dir.0, s));
    r.unwrap();
    assert!(matches!(steps.last(), Some(Step::Note { text }) if text.ends_with(&*dive_types::here(". Dive uses the font of Windows instead"))));
    let big = body();
    assert_eq!(models(&[item("a.onnx", serve(big.clone(), 0, 0, true).0, &big)], &dir.0, &|_| Err(Fault::Stopped)), Err(Fault::Stopped));
    assert!(!dir.0.join("a.onnx").exists());
}
#[test]
fn it_says_how_much_room_is_missing() {
    let dir = Folder::new("full");
    let (all, gb): (u64, _) = (MODELS.iter().map(|m| m.3).sum(), |n: u64| n << 30);
    assert_eq!([gb(1), all, all + gb(1), 0].map(|free| lacks(&MODELS, &dir.0, free)), [Some(all.div_ceil(gb(1))), Some(1), None, None]);
}
/// Dive heard with four models before. They go once the one it hears with now is there, and nothing else goes.
#[test]
fn the_models_of_before_go_once_the_new_one_is_there() {
    let dir = Folder::new("before");
    let put = |name: &str| { let p = dir.0.join(name); std::fs::create_dir_all(p.parent().unwrap()).unwrap(); std::fs::write(p, "x").unwrap() };
    let old = ["parakeet-tdt-0.6b-v3/fast/encoder.bin", "parakeet-tdt-110m/tokens.txt", "nemotron-speech-streaming-en-0.6b/encoder.int8.onnx", "light"];
    old.iter().chain(&["mine/notes.txt"]).for_each(|f| put(f));
    MODELS.iter().for_each(|m| put(m.0));
    tidy(&dir.0);
    assert!(!complete(&dir.0) && old.iter().all(|f| dir.0.join(f).exists()), "something is still missing");
    put("silero_vad.onnx");
    tidy(&dir.0);
    assert!(complete(&dir.0) && dir.0.join("mine/notes.txt").exists());
    assert!(old.iter().all(|f| !dir.0.join(f.split('/').next().unwrap()).exists()));
}
/// An address without a fixed version is one that somebody else can change under us.
#[test]
fn every_address_names_one_version() {
    for (name, address, digest, bytes) in MODELS {
        let version = address.split("/resolve/").nth(1).and_then(|r| r.split('/').next()).unwrap_or_default();
        assert!(address.starts_with("https://huggingface.co/") && version.len() == 40 && version.chars().all(|c| c.is_ascii_hexdigit()) && digest.len() == 64 && bytes > 0, "{name}: {address}");
    }
}
/// Asks the real servers whether every file is there in its size. Needs the net.
#[test]
#[ignore]
fn all_of_them_are_there() {
    for (name, address, _, bytes) in MODELS.iter().chain(&dive_ears::get_models::FONTS) {
        let safe = ureq::tls::TlsConfig::builder().provider(ureq::tls::TlsProvider::NativeTls).root_certs(ureq::tls::RootCerts::PlatformVerifier).build();
        let agent: ureq::Agent = ureq::Agent::config_builder().tls_config(safe).build().into();
        let r = agent.get(*address).header("accept-encoding", "identity").call().unwrap();
        assert_eq!(r.headers().get("content-length").and_then(|v| v.to_str().ok()?.parse().ok()), Some(*bytes), "{name}");
    }
}
