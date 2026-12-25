//! `hearing voices=folder [jobs=3] [-v] [only=part of a name] [light=fair|slow] [turn=1]`: what the real ears take down of recordings with the noise of a room, much faster than they were said. No core, no model.
//! turn: another part of the noise goes with the words.
//! The folder is that of `spoken`, with said.json. Of each sentence: was Dive called, how many words are wrong, was it cut into pieces, how long after the last word it was there.
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};

use dive_ears::Calls;
use dive_ears::ears::Listener;
use dive_ears::speech::Speed;
use dive_types::Value;
use dive_words::intent::strip_wake;
use dive_words::wake;
use parking_lot::Mutex;

use crate::listening::{wave, words};
use crate::util::{Args, median, side_by_side};

const BLOCK: usize = 512;
const RATE: usize = 16000;

struct Clip { id: String, n: usize, text: String, place: String, accent: String }
struct Got { sure: bool, called: bool, wrong: usize, of: usize, pieces: usize, late: Option<f64>, heard: String }

/// 34.6 as somebody says it, because one model writes numbers and another words.
fn said(n: u64) -> String {
    const ONES: [&str; 20] = ["zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten", "eleven", "twelve", "thirteen", "fourteen", "fifteen", "sixteen", "seventeen", "eighteen", "nineteen"];
    const TENS: [&str; 10] = ["", "", "twenty", "thirty", "forty", "fifty", "sixty", "seventy", "eighty", "ninety"];
    let more = |rest: u64| if rest > 0 { format!(" {}", said(rest)) } else { String::new() };
    match n {
        0..20 => ONES[n as usize].into(),
        20..100 => format!("{}{}", TENS[n as usize / 10], more(n % 10)),
        100..1000 => format!("{} hundred{}", ONES[n as usize / 100], more(n % 100)),
        1000..10000 if !n.is_multiple_of(1000) && n.is_multiple_of(100) => format!("{} hundred", said(n / 100)),
        1000..1_000_000 => format!("{} thousand{}", said(n / 1000), more(n % 1000)),
        _ => n.to_string(),
    }
}
fn plain(text: &str) -> Vec<String> {
    let mut t = text.to_lowercase();
    for (from, to) in [(r"(\d),(\d{3})", "$1$2"), (r"(\d+):00\b", "$1"), (r"(\d+):(\d+)", "$1 $2"), (r"\$(\d+)", "$1 dollars"), ("%", " percent"), (r"\bmr\b\.?", "mister"), (r"\bmrs\b\.?", "missus"), (r"\bok\b", "okay"), (r"(\d+)\.(\d+)", "$1 point $2")] {
        t = fancy_regex::Regex::new(from).expect("a pattern").replace_all(&t, to).into_owned();
    }
    words(&t).iter().flat_map(|w| w.parse::<u64>().map_or_else(|_| vec![w.clone()], |n| said(n).split(' ').map(String::from).collect())).collect()
}

/// Words that have to change to make one of the other.
fn wrong(want: &[String], got: &[String]) -> usize {
    let mut d: Vec<usize> = (0..=got.len()).collect();
    for (i, w) in want.iter().enumerate() {
        let mut before = d[0];
        d[0] = i + 1;
        for (j, g) in got.iter().enumerate() {
            let now = (d[j + 1] + 1).min(d[j] + 1).min(before + usize::from(w != g));
            before = std::mem::replace(&mut d[j + 1], now);
        }
    }
    d[got.len()]
}

type Heard = Arc<Mutex<Vec<String>>>;
/// Like the core: what comes within seconds of a request may go on with it.
type Going = Arc<AtomicBool>;
/// How fast the PC is that it is to listen like.
pub(crate) fn like(light: &str) -> Speed {
    match light { "fair" => Speed::Fair, "slow" | "yes" => Speed::Slow, _ => Speed::Fast }
}
fn listener(light: Speed) -> (Listener, Heard, Going) {
    let (heard, going) = (Heard::default(), Going::default());
    let (into, goes, on) = (heard.clone(), going.clone(), going.clone());
    let l = Listener::with(Calls {
        on_heard: Box::new(move |t, _| if !t.trim().is_empty() {
            if strip_wake(t).0 { goes.store(true, SeqCst) }
            into.lock().push(t.trim().into());
        }),
        worth: Box::new(move |t, _| on.load(SeqCst) || wake::maybe(t) || strip_wake(t).0),
        name: Box::new(wake::says),
        ..Calls::default()
    }, Some(light)).expect("the speech models");
    (l, heard, going)
}

fn hear((l, heard, going): &mut (Listener, Heard, Going), folder: &std::path::Path, c: &Clip, turn: usize) -> Got {
    let (bed, voice) = (wave(&folder.join(format!("{}-room.wav", c.id))), wave(&folder.join(format!("{}-{}.wav", c.id, c.n))));
    let last = voice.iter().rposition(|s| s.abs() > 0.004).unwrap_or(voice.len());
    let begin = 3 * RATE / 2;
    let all: Vec<f32> = (0..begin + voice.len() + 4 * RATE).map(|i| (bed[(i + turn * 7 * RATE + turn * 777) % bed.len()] + i.checked_sub(begin).and_then(|k| voice.get(k)).copied().unwrap_or(0.0)).clamp(-1.0, 1.0)).collect();
    l.forget();
    if std::env::var_os("DIVE_EARS").is_some() { eprintln!("  {:?} LAST {:.2} {} {} {:?}", std::thread::current().id(), (begin + last) as f64 / RATE as f64, c.id, c.n, c.text) }
    going.store(c.n > 0, SeqCst);
    heard.lock().clear();
    let mut late = None;
    for (k, block) in all.as_chunks::<BLOCK>().0.iter().enumerate() {
        let at = ((k + 1) * BLOCK) as f64 / RATE as f64;
        let before = heard.lock().len();
        l.process(block, at);
        if heard.lock().len() > before { late = Some(at - (begin + last) as f64 / RATE as f64) }
    }
    let pieces = heard.lock().clone();
    let whole = pieces.join(" ");
    let (called, rest) = strip_wake(&whole);
    let bare = dive_types::re!(r"(?i)^hey dive,? ").replace(&c.text, "").into_owned();
    let want = plain(&bare);
    Got { sure: whole.to_lowercase().contains("hey dive"), called, wrong: wrong(&want, &plain(&rest)), of: want.len(), pieces: pieces.len(), late, heard: pieces.join(" / ") }
}

pub fn run(args: &Args) -> bool {
    let folder = PathBuf::from(args.value("voices"));
    let said: Value = std::fs::read_to_string(folder.join("said.json")).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    let (only, light) = (args.value("only"), like(&args.value("light")));
    let clips: Vec<Clip> = said.as_object().into_iter().flatten().filter(|(id, _)| id.contains(&only)).flat_map(|(id, v)| {
        v["said"].as_array().into_iter().flatten().enumerate().filter(|(_, s)| s["off"].as_f64().is_some_and(|o| o < 0.13)).map(|(n, s)| Clip {
            id: id.clone(), n, text: s["text"].as_str().unwrap_or("").into(), place: v["place"].as_str().unwrap_or("").into(), accent: v["accent"].as_str().unwrap_or("").into(),
        }).collect::<Vec<_>>()
    }).collect();
    let got = side_by_side(&clips, args.side_by_side(), || listener(light), |l, c| hear(l, &folder, c, args.value("turn").parse().unwrap_or(0)), |c, g| {
        let named = c.n == 0;
        if args.has("-v") || named && !g.called || g.wrong * 8 > g.of {
            println!("{}{:2}/{:2} wrong, {} pieces, {:.2} s | {} {} | {} | {}\n      {}", if named && !g.called { "NOT CALLED " } else { "" }, g.wrong, g.of, g.pieces, g.late.unwrap_or(f64::NAN), c.id, c.n, c.place, c.accent, g.heard);
        }
    }, |_| {});
    let mut by: BTreeMap<&str, Vec<(&Clip, &Got)>> = BTreeMap::new();
    for (c, g) in clips.iter().zip(&got) { for k in [c.place.as_str(), "~all"] { by.entry(k).or_default().push((c, g)) } }
    for (place, r) in &by {
        let named: Vec<_> = r.iter().filter(|x| x.0.n == 0).collect();
        let (bad, of): (usize, usize) = r.iter().fold((0, 0), |s, x| (s.0 + x.1.wrong, s.1 + x.1.of));
        let late: Vec<f64> = r.iter().filter_map(|x| x.1.late).collect();
        println!("{place:16} {:3} sentences | called {:3} of {:3}, {:3} without a doubt | words wrong {:4.1} % | all words right {:3} | whole {:3} | {:.2} s after the last word", r.len(), named.iter().filter(|x| x.1.called).count(), named.len(), r.iter().filter(|x| x.1.sure).count(),
            100.0 * bad as f64 / of.max(1) as f64, r.iter().filter(|x| x.1.wrong == 0).count(), r.iter().filter(|x| x.1.pieces == 1).count(), median(&late));
    }
    got.iter().zip(&clips).all(|(g, c)| c.n > 0 || g.called)
}
