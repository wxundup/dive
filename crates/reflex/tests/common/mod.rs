//! What stands in for the screen, the keys and the clock.
#![allow(dead_code)]
use std::sync::Arc;
use std::sync::Mutex;

use dive_reflex::{Body, Reflex};
use dive_types::{Area, Picture, Result};

pub type Shared<T> = Arc<Mutex<T>>;
/// Goes on by itself only when something waits or takes a picture.
#[derive(Clone)]
pub struct Clock(pub Shared<f64>);
impl Clock {
    pub fn new() -> Self {
        Self(Arc::new(Mutex::new(100.0)))
    }
    pub fn now(&self) -> f64 {
        *self.0.lock().unwrap()
    }
    pub fn go(&self, s: f64) {
        *self.0.lock().unwrap() += s;
    }
}
/// Writes down what a reflex did, with the time when there is a clock.
pub struct Hands {
    pub did: Shared<Vec<String>>,
    pub clock: Option<Clock>,
    pub there: bool,
}
impl Hands {
    fn note(&self, what: String) {
        self.did.lock().unwrap().push(match &self.clock { Some(c) => format!("{what} {:.3}", c.now()), None => what });
    }
}
impl Body for Hands {
    fn key(&self, name: &str, down: bool) {
        self.note(format!("{name} {}", if down { "down" } else { "up" }));
    }
    fn click(&self, x: f64, y: f64) {
        self.note(format!("click {x:.3} {y:.3}"));
    }
    fn move_to(&self, x: f64, y: f64) {
        self.note(format!("move {x:.3} {y:.3}"));
    }
    fn check(&self) -> Result {
        Ok(())
    }
    fn front(&self) -> bool {
        self.there
    }
}
pub fn fill(p: &mut Picture, (l, t, r, b): (usize, usize, usize, usize), c: [u8; 3]) {
    for y in t..b.min(p.h) {
        for x in l..r.min(p.w) {
            p.rgb[(y * p.w + x) * 3..][..3].copy_from_slice(&c);
        }
    }
}
/// A reflex on a clock of its own. `grab` gets the number of the picture.
pub fn timed<'a>(clock: &Clock, did: &Shared<Vec<String>>, scale: f64, avoid: Vec<Area>, grab: impl Fn(usize, Area) -> Picture + Send + 'a) -> Reflex<'a> {
    let (a, b, c, n) = (clock.clone(), clock.clone(), clock.clone(), Mutex::new(0));
    let hands = Hands { did: did.clone(), clock: Some(clock.clone()), there: true };
    let take = move |area| {
        a.go(0.02);
        let mut n = n.lock().unwrap();
        *n += 1;
        grab(*n, area)
    };
    Reflex::new(Box::new(take), Box::new(hands), Box::new(move |x, y| (x * scale + 0.0, y * scale + 0.0)), avoid).with_clock(Box::new(move || b.now()), Box::new(move |s| c.go(s)))
}
/// Every picture of a film with the area it shows.
pub fn film(at: &std::path::Path) -> Vec<(Area, Picture)> {
    use std::io::Read;
    let mut raw = vec![];
    bzip2::read::MultiBzDecoder::new(std::fs::File::open(at).unwrap()).read_to_end(&mut raw).unwrap();
    let (mut at, mut out) = (0, vec![]);
    let mut last = Picture { w: 0, h: 0, rgb: vec![] };
    while at < raw.len() {
        let n: Vec<usize> = raw[at..at + 16].chunks(2).map(|b| i16::from_le_bytes([b[0], b[1]]) as usize).collect();
        at += 16;
        let (w, h) = (n[2] - n[0], n[3] - n[1]);
        if (last.w, last.h) != (w, h) {
            last = Picture { w, h, rgb: vec![0; w * h * 3] };
        }
        for y in n[5]..n[7] {
            let wide = (n[6] - n[4]) * 3;
            last.rgb[(y * w + n[4]) * 3..][..wide].copy_from_slice(&raw[at..at + wide]);
            at += wide;
        }
        out.push(((n[0] as i32, n[1] as i32, n[2] as i32, n[3] as i32), last.clone()));
    }
    out
}
