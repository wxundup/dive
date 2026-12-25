//! `endings`: recorded Windows voices through the real speech models, no microphone. `talk`: whole conversations
//! with the real Core and Haiku on the desktop of `coherence`. Held out: every sentence and name here is invented.
use std::collections::HashMap;
use std::io::Write;
use std::os::windows::process::CommandExt;
use std::sync::Arc;

use dive_ears::Calls;
use dive_ears::ears::Listener;
use dive_types::{now, py};
use parking_lot::Mutex;

use crate::pretend::nap;
use crate::pyrandom::Random;
use crate::util::{Args, median};

const RATE: usize = 16000;
const BLOCK: usize = 512;

pub enum Part {
    Say(&'static str),
    Pause(f64),
}
use Part::{Pause, Say};
pub struct Ending {
    pub name: String,
    pub group: &'static str,
    pub parts: Vec<Part>,
    pub voice: &'static str,
    pub after: &'static str,
    n: usize,
}
fn e(group: &'static str, n: usize, parts: Vec<Part>, after: &'static str) -> Ending {
    Ending { name: format!("{group} {n}"), group, parts, voice: if n % 2 == 1 { "David" } else { "Zira" }, after, n }
}

pub fn endings_cases() -> Vec<Ending> {
    let one = |group, n, text| e(group, n, vec![Say(text)], "silence");
    let then = |group: &'static str, n, text| e(group, n, vec![Say(text)], group);
    vec![
        one("silence", 1, "Open the calculator and work out twelve times nine."), one("silence", 2, "Scroll down to the bottom of the page."),
        one("silence", 3, "Write the report is ready on a new page."), one("silence", 4, "Search for trains to the coast on Saturday morning."),
        then("voice", 1, "Open the folder with the holiday photos."), then("voice", 2, "Turn the volume down a little."),
        then("voice", 3, "Send a message to the team that lunch is at one."), then("voice", 4, "Close the tab about gardening."),
        then("music", 1, "Open the settings and switch on dark mode."), then("music", 2, "Play the next song please."),
        then("music", 3, "Make a new folder called invoices."), then("music", 4, "Look up how long to boil an egg."),
        e("pause", 1, vec![Say("Set the home city to"), Pause(0.6), Say("Lisbon and save it.")], "silence"),
        e("pause", 2, vec![Say("Open notepad and write"), Pause(0.9), Say("remember to water the plants.")], "silence"),
        e("pause", 3, vec![Say("Search the web for a recipe with"), Pause(1.2), Say("lentils and tomatoes.")], "silence"),
        e("pause", 4, vec![Say("Open the budget sheet"), Pause(1.0), Say("and add up the second column.")], "silence"),
        e("um", 1, vec![Say("Open the chat with the design team"), Pause(0.5), Say("um.")], "silence"),
        e("um", 2, vec![Say("Take a screenshot of this window"), Pause(0.7), Say("um.")], "silence"),
        e("um", 3, vec![Say("Delete the second paragraph"), Pause(0.4), Say("uh.")], "silence"),
        e("um", 4, vec![Say("Go back to the previous page"), Pause(0.6), Say("um.")], "silence"),
        one("short", 1, "Stop."), one("short", 2, "Yes."), one("short", 3, "Undo that."), one("short", 4, "Scroll up."), one("short", 5, "New tab."), one("short", 6, "No."),
    ]
}

/// What somebody else in the room, a video or a game goes on saying. Few of these words occur in the commands.
const OTHERS: [&str; 4] = [
    "So anyway my cousin finally bought that enormous green sofa, and it would not fit through the doorway, which was hilarious, because nobody had measured anything, and the neighbours came out to watch us carry it around the garden twice.",
    "Welcome back everyone, today our gardener explains why mountain goats rarely slip, how glaciers carved these valleys thousands of years ago, and what hungry visitors usually forget when they pack their bags for such a long hike.",
    "I told him yesterday that the meeting moved, but he never checks anything, so now everybody has been waiting downstairs while the coffee gets cold and somebody ate all of the biscuits again, honestly unbelievable.",
    "The dragon has awakened, brave traveller. Gather your companions, sharpen your sword, and cross the frozen river before nightfall, or the ancient kingdom will be lost forever to the shadows beneath the tower.",
];

fn normal(r: &mut Random) -> f64 {
    (-2.0 * (1.0 - r.random()).ln()).sqrt() * (std::f64::consts::TAU * r.random()).cos()
}
fn rms(a: &[f32]) -> f32 {
    (a.iter().map(|x| (x * x) as f64).sum::<f64>() / a.len().max(1) as f64).sqrt() as f32
}
/// Chords with a beat: enough like a song for a level meter, with no words in it.
fn music(seconds: f64, seed: u32) -> Vec<f32> {
    let mut rng = Random::new(seed);
    let n = (seconds * RATE as f64) as usize;
    let mut out = vec![0.0f64; n];
    let chords = [[220.0, 277.0, 330.0], [196.0, 247.0, 294.0], [175.0, 220.0, 262.0], [247.0, 311.0, 370.0]];
    let t = |i: usize| i as f64 / RATE as f64;
    for k in 0..=(seconds * 2.0) as usize {
        let (a, b) = ((k as f64 * 0.5 * RATE as f64) as usize, n.min(((k + 1) as f64 * 0.5 * RATE as f64) as usize));
        if a >= n {
            break;
        }
        for f in chords[(k / 2) % 4] {
            let phases = [rng.random(), rng.random(), rng.random()];
            for i in a..b {
                let env = (-3.0 * (t(i) - t(a))).exp();
                out[i] += env * (1..=3).map(|h| (std::f64::consts::TAU * f * h as f64 * t(i) + phases[h - 1]).sin() / h as f64).sum::<f64>();
            }
        }
        for i in 0..(b - a).min(900) {
            out[a + i] += 2.5 * normal(&mut rng) * (-(i as f64) / 180.0).exp();
        }
    }
    let level = (out.iter().map(|x| x * x).sum::<f64>() / n.max(1) as f64).sqrt();
    out.into_iter().map(|x| (x / level) as f32).collect()
}

/// The samples of a 16 bit wave file, as -1 to 1.
pub fn wave(path: &std::path::Path) -> Vec<f32> {
    let b = std::fs::read(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let mut at = 12;
    while at + 8 <= b.len() {
        let size = u32::from_le_bytes([b[at + 4], b[at + 5], b[at + 6], b[at + 7]]) as usize;
        if &b[at..at + 4] == b"data" {
            return b[at + 8..(at + 8 + size).min(b.len())].as_chunks::<2>().0.iter().map(|s| i16::from_le_bytes(*s) as f32 / 32768.0).collect();
        }
        at += 8 + size + (size & 1);
    }
    vec![]
}

/// One recording for each piece and voice, made once, in the folder the Python version uses, so that both hear the same voices.
fn clips(cases: &[Ending]) -> impl Fn(&str, &str) -> Vec<f32> {
    let mut lines: Vec<&str> = vec![];
    for p in cases.iter().flat_map(|c| &c.parts).filter_map(|p| match p { Say(t) => Some(*t), Pause(_) => None }).chain(OTHERS) {
        if !lines.contains(&p) {
            lines.push(p);
        }
    }
    let folder = std::env::temp_dir().join("dive_listening_clips");
    let text = lines.join("\n");
    let done = folder.join("ready");
    if std::fs::read_to_string(&done).map(|t| t.replace("\r\n", "\n")).ok().as_deref() != Some(text.as_str()) {
        let _ = std::fs::create_dir_all(&folder);
        let _ = std::fs::write(folder.join("list.txt"), &text);
        let script = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("say.ps1");
        let status = std::process::Command::new("powershell").args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File"]).arg(script).arg(folder.join("list.txt")).arg(&folder).creation_flags(0x08000000).status();
        assert!(status.is_ok_and(|s| s.success()), "the voices could not be recorded");
        let _ = std::fs::write(&done, &text);
    }
    let lines: Vec<String> = lines.into_iter().map(String::from).collect();
    move |line, voice| {
        let at = lines.iter().position(|l| l == line).unwrap_or(0);
        let a = wave(&folder.join(format!("{at}-{voice}.wav")));
        let loud = |x: &f32| x.abs() > 0.01;
        let (first, last) = (a.iter().position(loud).unwrap_or(0), a.iter().rposition(loud).unwrap_or(0));
        a[first..(last + 160).min(a.len())].to_vec()
    }
}

/// (the audio, the sample where their last word ends, what they said, what the others said)
fn make(case: &Ending, load: &impl Fn(&str, &str) -> Vec<f32>) -> (Vec<f32>, usize, String, &'static str) {
    let silence = |s: f64| vec![0.0f32; (s * RATE as f64) as usize];
    let mut own = vec![silence(0.6)];
    let mut said = vec![];
    for p in &case.parts {
        match p {
            Pause(s) => own.push(silence(*s)),
            Say(t) => {
                own.push(load(t, case.voice));
                said.push(*t);
            }
        }
    }
    let mut a = own.concat();
    // the last word of the request: the "um" after it is not one
    let last = a.len() - if case.group == "um" { own[own.len() - 1].len() + own[own.len() - 2].len() } else { 0 };
    let level = rms(&own[1..].concat());
    let mut others = "";
    if case.after == "voice" {
        others = OTHERS[case.n - 1];
        let mut b = load(others, if case.voice == "David" { "Zira" } else { "David" });
        let k = 0.3 * level / rms(&b); // about 10 dB under them
        b.iter_mut().for_each(|x| *x *= k);
        while b.len() < 10 * RATE {
            b.extend_from_within(..);
        }
        b.truncate(10 * RATE);
        a.extend(silence(0.35));
        a.extend(b);
        a.extend(silence(3.0));
    } else if case.after == "music" {
        a.extend(silence(10.0));
        let m = music(a.len() as f64 / RATE as f64, case.n as u32);
        a.iter_mut().zip(m).for_each(|(x, m)| *x += m * 0.2 * level);
        a.extend(silence(3.0));
    } else {
        a.extend(silence(4.0));
    }
    let mut room = Random::new(1); // a room is never perfectly silent
    a.iter_mut().for_each(|x| *x += (normal(&mut room) * 0.0004) as f32);
    (a, last, said.join(" "), others)
}

pub fn words(text: &str) -> Vec<String> {
    let mut text = text.to_lowercase().replace('’', "'");
    for (digits, word) in [(r"\b12\b", "twelve"), (r"\b9\b", "nine"), (r"\b1\b", "one")] {
        text = dive_types::Re::new(digits).map(|r| r.replace_all(&text, word).into_owned()).unwrap_or(text);
    }
    dive_types::re!(r"[a-z0-9']+").find_iter(&text).filter_map(|m| m.ok()).map(|m| m.as_str()).filter(|w| !["um", "uh", "hmm", "mm"].contains(w)).map(|w| w.replace('\'', "")).collect()
}
/// (whole, how many words of others got in)
pub fn judge_words(said: &str, others: &str, heard: &str) -> (bool, usize) {
    let count = |w: &[String]| w.iter().fold(HashMap::new(), |mut m, w| { *m.entry(w.clone()).or_insert(0usize) += 1; m });
    let (want, got) = (words(said), words(heard));
    let (w, g) = (count(&want), count(&got));
    let missing: usize = w.iter().map(|(k, n)| n.saturating_sub(*g.get(k).unwrap_or(&0))).sum();
    let extra: Vec<(&String, usize)> = g.iter().map(|(k, n)| (k, n.saturating_sub(*w.get(k).unwrap_or(&0)))).filter(|x| x.1 > 0).collect();
    let foreign = if others.is_empty() {
        extra.iter().map(|x| x.1).sum::<usize>().saturating_sub(missing)
    } else {
        let theirs = words(others);
        extra.iter().filter(|x| theirs.contains(x.0)).map(|x| x.1).sum()
    };
    let whole = !got.is_empty() && missing <= want.len() / 8 && want.last().is_some_and(|l| got.contains(l));
    (whole, foreign)
}

struct Row {
    group: &'static str,
    secs: Option<f64>,
    whole: bool,
    foreign: usize,
    cut: bool,
}

fn endings(args: &Args) {
    let all = endings_cases();
    let load = clips(&all);
    let only = args.value("only");
    let chosen: Vec<&Ending> = all.iter().filter(|c| c.name.contains(&only)).collect();
    let parts: Vec<(usize, usize)> = args.part().map_or_else(|| (1..=4).map(|i| (i, 4)).collect(), |p| vec![p]);
    let heard = Arc::new(Mutex::new(Vec::<(f64, String)>::new()));
    let into = heard.clone();
    let calls = Calls { on_heard: Box::new(move |text, _| into.lock().push((now(), text.into()))), ..Calls::default() };
    let mut ears = match Listener::with(calls, Some(crate::hearing::like(&args.value("light")))) { // light=fair or slow: as such a PC listens
        Ok(e) => e,
        Err(e) => return println!("the speech models did not open: {e}"),
    };
    let mut rows = vec![];
    for (i, of) in parts {
        let began = now();
        for case in chosen.iter().skip(i - 1).step_by(of) {
            let (audio, last, said, others) = make(case, &load);
            ears.forget();
            heard.lock().clear();
            let start = now();
            let mut got = None;
            for (k, block) in audio.as_chunks::<BLOCK>().0.iter().enumerate() {
                // in real time, each block when a microphone would have it
                nap(start + ((k + 1) * BLOCK) as f64 / RATE as f64 - now());
                ears.process(block, now());
                got = heard.lock().iter().find(|h| !h.1.trim().is_empty()).cloned();
                if got.is_some() {
                    break;
                }
            }
            let secs = got.as_ref().map(|g| g.0 - (start + last as f64 / RATE as f64));
            let text = got.map_or_else(|| ears.text().to_string(), |g| g.1);
            let (whole, foreign) = judge_words(&said, others, &text);
            let cut = secs.is_some_and(|s| s < -0.05);
            let end = match secs {
                None => "never ended".to_string(),
                Some(s) if cut => format!("cut off {:.2} s early", -s),
                Some(s) => format!("ended {s:.2} s after the last word"),
            };
            println!("{:10} {:5} {end} | {} | {foreign} foreign | {}", case.name, case.voice, if whole { "whole" } else { "NOT WHOLE" }, py::repr(&text));
            let _ = std::io::stdout().flush();
            rows.push(Row { group: case.group, secs: secs.map(|s| (s * 100.0).round() / 100.0), whole, foreign, cut });
        }
        println!("-- part {i} of {of} took {:.0} s", now() - began);
    }
    let mut groups: Vec<&str> = vec![];
    for c in &all {
        if !groups.contains(&c.group) {
            groups.push(c.group);
        }
    }
    groups.push("all");
    for group in groups {
        let r: Vec<&Row> = rows.iter().filter(|x| group == x.group || group == "all").collect();
        if r.is_empty() {
            continue;
        }
        let t: Vec<f64> = r.iter().filter(|x| !x.cut).filter_map(|x| x.secs).collect();
        let slowest = t.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        let after = if t.is_empty() { "no number".to_string() } else { format!("median {:.2} s, slowest {slowest:.2} s", median(&t)) };
        println!("{group:8} {:2} | whole {:2} | cut off early {} | never ended {} | foreign words {:3} | after the last word: {after}",
            r.len(), r.iter().filter(|x| x.whole).count(), r.iter().filter(|x| x.cut).count(), r.iter().filter(|x| x.secs.is_none()).count(), r.iter().map(|x| x.foreign).sum::<usize>());
    }
}

pub fn run(args: &Args) -> bool {
    let half = args.0.iter().find(|a| *a == "endings" || *a == "talk").map(String::as_str);
    if half != Some("talk") {
        println!("== endings, .");
        endings(args);
    }
    let mut ok = true;
    if half != Some("endings") {
        ok = crate::listening_talk::run(args);
    }
    ok
}
