//! `access [commands | noise | slow | fresh | dictation] [1/3] [=words]`: working the PC by voice alone, from the sound to what is done. Windows voices go to files and
//! from there into the real listener and the real core, never to the speakers. No microphone is opened, and the PC they work is a pretend one.
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::sync::{Arc, Weak};
use std::time::Instant;

use dive_core::{Clock, Core, Hearing};
use dive_ears::Calls;
use dive_ears::ears::{Listener, Side};
use dive_types::{Element, Hands, Value, json};
use parking_lot::Mutex;

use crate::listening::{wave, words};
use crate::pyrandom::Random;
use crate::util::Args;
use common::START;
use common::desk::Room;

/// The stage of the core's own tests.
#[path = "../../core/tests/common/mod.rs"]
mod common;

const RATE: usize = 16000;
const BLOCK: usize = 512;
const VOICES: [&str; 3] = ["David", "Zira", "Mark"];

/// Makes the recordings that are not there yet. Each line: a voice, a tab, and what it says as SSML.
const SAY: &str = r#"param($list, $out)
$null = [Windows.Media.SpeechSynthesis.SpeechSynthesizer, Windows.Media, ContentType = WindowsRuntime]
$null = [Windows.Storage.Streams.DataReader, Windows.Storage.Streams, ContentType = WindowsRuntime]
Add-Type -AssemblyName System.Runtime.WindowsRuntime
$wait = [System.WindowsRuntimeSystemExtensions].GetMethods() | ? { $_.Name -eq 'AsTask' -and $_.GetParameters().Count -eq 1 -and $_.GetParameters()[0].ParameterType.Name -eq 'IAsyncOperation`1' } | Select -First 1
function Wait-For($op, $type) { $t = $wait.MakeGenericMethod($type).Invoke($null, @($op)); $t.Wait(); $t.Result }
$s = New-Object Windows.Media.SpeechSynthesis.SpeechSynthesizer
$all = [Windows.Media.SpeechSynthesis.SpeechSynthesizer]::AllVoices
foreach ($l in Get-Content $list -Encoding UTF8) {
  $name, $voice, $ssml = $l -split "`t", 3
  $s.Voice = $all | ? { $_.DisplayName -eq "Microsoft $voice" } | Select -First 1
  $r = Wait-For ($s.SynthesizeSsmlToStreamAsync("<speak version='1.0' xmlns='http://www.w3.org/2001/10/synthesis' xml:lang='en-US'>$ssml</speak>")) ([Windows.Media.SpeechSynthesis.SpeechSynthesisStream])
  $reader = New-Object Windows.Storage.Streams.DataReader($r.GetInputStreamAt(0))
  $null = Wait-For ($reader.LoadAsync([uint32]$r.Size)) ([uint32])
  $b = New-Object byte[] ([int]$r.Size); $reader.ReadBytes($b); [IO.File]::WriteAllBytes("$out\$name", $b) }
"#;

fn folder() -> PathBuf {
    std::env::temp_dir().join("dive_access_clips")
}
/// The file for one recording: the same words in the same voice are recorded once.
fn file(voice: &str, ssml: &str) -> String {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let mut h = DefaultHasher::new();
    (voice, ssml).hash(&mut h);
    format!("{:016x}.wav", h.finish())
}
fn record(all: &[(&str, String)]) {
    let (folder, script) = (folder(), folder().join(format!("say-{}.ps1", std::process::id())));
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(&script, SAY).unwrap();
    let mut left: Vec<String> = all.iter().filter(|(v, s)| !folder.join(file(v, s)).exists()).map(|(v, s)| format!("{}\t{v}\t{s}", file(v, s))).collect();
    left.dedup();
    let mut running = vec![];
    for (i, part) in left.chunks(left.len().div_ceil(4).max(1)).enumerate() {
        let list = folder.join(format!("list{i}-{}.txt", std::process::id()));
        std::fs::write(&list, part.join("\n")).unwrap();
        running.push(std::process::Command::new("powershell").args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File"]).arg(&script).arg(&list).arg(&folder).creation_flags(0x08000000).spawn().unwrap());
    }
    for mut r in running {
        assert!(r.wait().is_ok_and(|s| s.success()), "the voices could not be recorded");
    }
}
fn clip(voice: &str, ssml: &str) -> Vec<f32> {
    let a = wave(&folder().join(file(voice, ssml)));
    let loud = |x: &f32| x.abs() > 0.01;
    let (first, last) = (a.iter().position(loud).unwrap_or(0), a.iter().rposition(loud).unwrap_or(0));
    a[first..(last + 160).min(a.len())].to_vec()
}

/// What stands around the pretend PC here: as many things as a full window has, with everyday names.
const NAMES: &str = "File,Edit,View,Insert,Format,Tools,Window,Help,Save,Save as,Open,Open,Print,Share,Undo,Redo,Cut,Copy,Paste,Bold,Italic,Underline,Font,Size,Color,Search,Replace,Settings,Account,Sign out,Home,Inbox,Drafts,Sent,Archive,Trash,Spam,Address book,Calendar,Tasks,Notes,\
Contacts,Photos,Music,Videos,Downloads,Documents,Pictures,Desktop,The build log,Report,Invoice,Budget,Holiday plan,Shopping list,Letter to Anna,Meeting notes,Recipes,Travel,Receipts,Back,Forward,Refresh,Bookmarks,History,Extensions,New folder,Rename,Delete,Properties,Sort,Filter,Group,List,Details,Preview,\
Zoom in,Zoom out,Full screen,Comments,Attach,Send,Reply,Forward message,Mark as read,Move,Label,Star,Next,Previous,First page,Last page,Name,Subject,To,Date,Close,Cancel,OK,Apply,Reset,More,About,Updates,Feedback,Language,Theme,Sound,Network,Privacy,Security,Storage,Battery,Display,Keyboard";

/// The core of Dive with the real listener, a pretend PC, and recordings instead of a microphone.
struct Heard {
    l: Listener,
    core: Arc<Mutex<Weak<Core>>>,
    side: Arc<dyn Hearing>,
    /// real seconds the core needed itself for the last sentence, and what was heard
    mine: Arc<Mutex<(f64, Vec<String>)>>,
    streamed: Arc<Mutex<Vec<String>>>,
}
struct Ear(Side, Arc<std::collections::HashSet<String>>);
impl Hearing for Ear {
    fn listen(&self, _: bool) {}
    fn hold(&self, _: bool) {}
    fn set_mic(&self, _: Option<String>) {}
    fn set_expecting(&self, on: bool) { self.0.expect(on) }
    fn other(&self) -> String { self.0.other() }
    fn done(&self) -> f64 { self.0.done() }
    fn knows(&self, word: &str) -> bool { self.1.contains(word) }
}
impl Heard {
    fn new() -> Self {
        let (core, mine) = (Arc::new(Mutex::new(Weak::<Core>::new())), Arc::new(Mutex::new((0.0, vec![]))));
        macro_rules! back {
            (|$c:ident $(, $a:ident)*| $do:expr, $or:expr) => {{
                let me = core.clone();
                Box::new(move |$($a),*| { let c = me.lock().upgrade(); match c { Some($c) => $do, None => $or } })
            }};
        }
        let (m, n) = (mine.clone(), mine.clone());
        let streamed = Arc::new(Mutex::new(vec![]));
        let early = streamed.clone();
        let timed = move |begun: Instant, new: bool| { let mut m = m.lock(); m.0 = begun.elapsed().as_secs_f64() + if new { 0.0 } else { m.0 } };
        let pause = timed.clone();
        let l = Listener::with(Calls {
            on_partial: back!(|c, text, forced| c.on_partial(text, forced), ()),
            on_heard: back!(|c, text, forced| { n.lock().1.push(text.into()); let begun = Instant::now(); c.on_heard(text, forced); timed(begun, false) }, ()),
            on_pause: back!(|c, text, forced| { let begun = Instant::now(); let wait = c.on_pause(text, forced); pause(begun, true); wait }, None),
            on_early: back!(|c, text, forced| { early.lock().push(text.to_string()); c.on_early(text, forced) }, ()),
            hints: back!(|c| c.names(), vec![]),
            name: Box::new(dive_words::wake::says),
            worth: back!(|c, text, forced| c.worth(text, forced), false),
            ..Default::default()
        }, Some(dive_ears::speech::Speed::Fast)).unwrap();
        let side = Arc::new(Ear(l.side(), l.known.clone()));
        Self { l, core, side, mine, streamed }
    }
    fn room(&mut self, cfg: &Value) -> Room {
        let r = Room::new(cfg.clone(), Some(self.side.clone()));
        {
            let mut is = r.pc.is.lock();
            let role = |n: &str| if ["Report", "The build log", "Invoice"].contains(&n) { "item" } else { "button" };
            is.all = NAMES.split(',').enumerate().map(|(i, n)| { let (x, y) = (i as i32 % 10 * 150 + 20, i as i32 / 10 * 60 + 40); Element::new(role(n), n, (x, y, x + 110, y + 24), "") }).collect();
        }
        *self.core.lock() = Arc::downgrade(&r.s.core);
        self.l.forget();
        r
    }
    /// Plays it into the room, as fast as the models can. Gives the seconds from the last sound to the first thing that was done.
    /// noise: how many decibels quieter than the voice, and which one.
    fn play(&mut self, r: &Room, voice: &[f32], noise: Option<(f32, u32)>) -> Option<f64> {
        let (clock, step) = (&r.s.w.clock, BLOCK as f64 / RATE as f64);
        self.mine.lock().1.clear();
        self.streamed.lock().clear();
        let mut all = vec![0.0f32; RATE * 2 / 5];
        all.extend(voice);
        let (ends, last) = (clock.now() - START + all.len() as f64 / RATE as f64, all.len());
        all.resize((all.len() + RATE * 9).next_multiple_of(BLOCK), 0.0);
        // a room is never perfectly silent
        let (db, seed) = noise.unwrap_or((45.0, 1));
        add_noise(&mut all, voice, db, seed);
        let (mut at, mut quiet, mut before) = (0, 0, 0);
        while (quiet < 45 || !self.l.text().is_empty()) && at < all.len() {
            let block = &all[at..at + BLOCK];
            at += BLOCK;
            clock.sleep(step);
            self.l.process(block, clock.now());
            let n = self.mine.lock().1.len();
            // what the core does on its other threads, before the next block
            let begun = Instant::now();
            clock.sleep(1e-6);
            if n > before {
                self.mine.lock().0 += begun.elapsed().as_secs_f64();
            }
            quiet = if at < last || n == 0 || n > before { 0 } else { quiet + 1 };
            before = n;
        }
        clock.sleep(1.0);
        r.pc.is.lock().log.first().map(|l| l.0 - ends)
    }
}
/// The same for two sentences that only differ in signs and capitals.
fn plain(s: &str) -> String {
    words(s).join(" ")
}
/// All that can be seen of what a sentence did.
fn outcome(r: &Room, moved: bool) -> String {
    let still = r.pc.cursor();
    r.s.w.clock.sleep(0.2);
    let now = r.pc.cursor();
    // how far it came until they had said it is up to the voice
    let mouse = if now != still { format!("moving {},{}", (now.0 - still.0).signum(), (now.1 - still.1).signum()) } else if moved { "still".into() } else { format!("{now:?}") };
    let mut log = r.pc.done();
    log.dedup();
    let text = if r.s.core.mode().is_some() || !r.pc.text().is_empty() { r.pc.field() } else { String::new() };
    let front = |n: Vec<String>| n.first().cloned().unwrap_or_default();
    format!("{log:?} mouse {mouse} text {text:?} numbers {} {} said {:?} mode {:?} asleep {} free {} asked {:?} grid {:.0?}", r.numbers().len(), front(r.numbers()), plain(&r.told()), r.s.core.mode(), r.s.core.asleep(), r.s.core.get(|s| s.cfg["hands_free"].clone()), r.asked().iter().map(|a| plain(a)).collect::<Vec<_>>(), r.s.core.grid())
}
/// Whether both come to the same. Who pauses in the middle of "press down ... three times" gets the first at once and then the other two, and
/// "scroll down ... in twelve" scrolls once where the mouse is before it does what was meant. "Press control, shift ... T" presses the two alone first.
fn same(want: &str, got: &str, pauses: bool) -> bool {
    if !pauses || want == got {
        return want == got;
    }
    let want = want.replace("\"press down x3\"", "\"press down\", \"press down x2\"").replace("down 3 times", "down 2 times");
    want == *got || want == got.replacen("[\"scroll -3 at 500,500\", \"scroll", "[\"scroll", 1) || want == got.replacen("[\"press ctrl+shift\", \"press ctrl+shift+t", "[\"press ctrl+shift+t", 1)
}
fn typed(r: &Room, before: &str) {
    for s in before.split(" ; ").filter(|s| !s.is_empty()) {
        r.say(s);
        r.wait(0.3);
    }
    r.wait(0.5);
    r.pc.done();
}
struct Case {
    free: bool,
    before: String,
    said: String,
}
fn cases(part: &str) -> Vec<Case> {
    let mut now = "";
    let mut out = vec![];
    for l in COMMANDS.lines().filter(|l| !l.is_empty() && !l.starts_with('#')) {
        if let Some(name) = l.strip_prefix('[') {
            now = name.trim_end_matches(']');
        } else if now == part {
            let (free, l) = l.strip_prefix("- ").map_or((true, l), |l| (false, l));
            let (before, said) = l.rsplit_once(" => ").unwrap_or(("", l));
            out.push(Case { free, before: before.into(), said: said.into() });
        }
    }
    out
}
/// pause: seconds for each "|". slow: the voice speaks slowly.
fn ssml(said: &str, pause: f64, slow: bool) -> String {
    let words = said.replace('&', "&amp;").replace(" | ", &format!(" <break time='{}ms'/> ", (pause * 1000.0) as u32));
    if slow { format!("<prosody rate='0.65'>{words}</prosody>") } else { words }
}
/// A fan and a street, this many decibels quieter than the voice, always the same.
fn add_noise(sound: &mut [f32], voice: &[f32], db: f32, seed: u32) {
    let mut room = Random::new(seed);
    let (mut low, mut noise) = (0.0f32, vec![0.0f32; sound.len()]);
    for x in &mut noise {
        let white = room.uniform(-1.7, 1.7) as f32;
        low = 0.97 * low + 0.03 * white;
        *x = low * 5.0 + white * 0.25;
    }
    let power = |a: &[f32]| (a.iter().map(|x| x * x).sum::<f32>() / a.len().max(1) as f32).sqrt();
    let k = power(voice) / power(&noise) * 10f32.powf(-db / 20.0);
    sound.iter_mut().zip(noise).for_each(|(s, n)| *s += n * k);
}
fn middle(all: &mut [f64], part: f64) -> f64 {
    all.sort_by(f64::total_cmp);
    all.get(((all.len() as f64 - 1.0) * part) as usize).copied().unwrap_or(0.0)
}

/// Commands said aloud against the same words without any mistake in hearing.
fn commands(part: &str, how: &str, only: &str, (k, n): (usize, usize)) {
    // (voice, setting, seconds of a pause, slow, noise)
    let ways: Vec<(&str, &str, f64, bool, Option<f32>)> = match how {
        "noise" => VOICES.iter().map(|v| (*v, "normal", 0.5, false, Some(12.0))).collect(),
        "slow" => VOICES.iter().flat_map(|v| [(*v, "normal", 0.7, false, None), (*v, "more", 1.3, true, None)]).collect(),
        _ => VOICES.iter().map(|v| (*v, "normal", 0.0, false, None)).collect(),
    };
    let all: Vec<Case> = cases(part).into_iter().filter(|c| c.said.contains(only)).enumerate().filter(|(i, _)| i % n == k - 1).map(|x| x.1).collect();
    record(&all.iter().flat_map(|c| ways.iter().map(|w| (w.0, ssml(&c.said, w.2, w.3)))).collect::<Vec<_>>());
    let mut h = Heard::new();
    let (mut right, mut count, mut mine, mut after) = (0, 0, vec![], vec![]);
    for (i, c) in all.iter().enumerate() {
        // what it does without any mistake in hearing
        let cfg = json!({"hands_free": c.free});
        let r = h.room(&cfg);
        typed(&r, &c.before);
        let moved = c.before.contains("keep moving");
        let nothing = outcome(&r, moved);
        r.s.close();
        let r = h.room(&cfg);
        typed(&r, &c.before);
        r.say(&c.said.replace(" | ", " "));
        r.wait(1.0);
        let want = outcome(&r, moved);
        r.s.close();
        assert!(want != nothing, "{} does nothing even without a mistake: {want}", c.said);
        for (j, (voice, patience, pause, slow, noise)) in ways.iter().enumerate() {
            // in the noise each command is said by one voice
            if how == "noise" && j != i % ways.len() {
                continue;
            }
            let r = h.room(&json!({"hands_free": c.free, "patience": patience}));
            typed(&r, &c.before);
            let late = h.play(&r, &clip(voice, &ssml(&c.said, *pause, *slow)), noise.map(|db| (db, i as u32)));
            let got = outcome(&r, moved);
            r.s.close();
            count += 1;
            let (secs, heard) = h.mine.lock().clone();
            if same(&want, &got, how == "slow") {
                right += 1;
                if secs > 0.03 {
                    println!("  {:.0} ms of its own: {}", secs * 1000.0, c.said);
                }
                mine.push(secs);
                after.extend(late);
            } else {
                println!("  {voice}{}: {} | streamed {:?} heard {heard:?} other {:?}\n    want {want}\n    got  {got}", if *slow { ", slowly" } else { "" }, c.said, h.streamed.lock(), h.side.other());
            }
        }
    }
    println!("RESULT {how} commands {right} of {count} right; Dive's own time {:.1} ms in the middle, {:.1} ms at most; from the last sound to the action {:.2} s in the middle, {:.2} s for the slowest of ten", middle(&mut mine, 0.5) * 1000.0, middle(&mut mine, 1.0) * 1000.0, middle(&mut after, 0.5), middle(&mut after, 0.9));
}
/// Words that have to change to get from one to the other.
fn wrong(want: &[String], got: &[String]) -> usize {
    let mut row: Vec<usize> = (0..=got.len()).collect();
    for (i, w) in want.iter().enumerate() {
        let mut last = std::mem::replace(&mut row[0], i + 1);
        for (j, g) in got.iter().enumerate() {
            let new = (last + usize::from(w != g)).min(row[j] + 1).min(row[j + 1] + 1);
            last = std::mem::replace(&mut row[j + 1], new);
        }
    }
    row[got.len()]
}
fn dictation(only: &str, (k, n): (usize, usize)) {
    // (voice, setting, seconds of a pause, slow, noise)
    let ways = [("David", "normal", 0.9, false, None), ("Zira", "normal", 0.9, false, None), ("Mark", "normal", 0.9, false, None), ("Zira", "more", 1.6, true, None), ("Mark", "normal", 0.9, false, Some(12.0))];
    let split = |s: &str| s.split_whitespace().map(|w| w.trim_matches(|c: char| ".,;:!?\"“”".contains(c)).to_lowercase()).filter(|w| !w.is_empty()).collect::<Vec<String>>();
    let all: Vec<(String, String)> = PASSAGES.lines().filter(|l| !l.is_empty() && !l.starts_with('#') && l.contains(only)).enumerate().filter(|(i, _)| i % n == k - 1).map(|(_, l)| l.split_once(" => ").unwrap()).map(|(a, b)| (a.into(), b.replace("\\n", "\n"))).collect();
    record(&all.iter().flat_map(|c| ways.iter().map(|w| (w.0, ssml(&c.0, w.2, w.3)))).collect::<Vec<_>>());
    let mut h = Heard::new();
    for (name, part) in [("clean", 0..3), ("slow", 3..4), ("noise", 4..5)] {
        let (mut errors, mut total, mut exact, mut count) = (0, 0, 0, 0);
        for (i, (said, want)) in all.iter().enumerate() {
            for (voice, patience, pause, slow, noise) in &ways[part.clone()] {
                let r = h.room(&json!({"hands_free": true, "patience": patience}));
                typed(&r, "start dictation");
                h.play(&r, &clip(voice, &ssml(said, *pause, *slow)), noise.map(|db| (db, i as u32)));
                let got = r.pc.text();
                r.s.close();
                let (a, b) = (split(want), split(&got));
                let bad = wrong(&a, &b);
                (errors, total, count, exact) = (errors + bad, total + a.len(), count + 1, exact + usize::from(got.trim() == want));
                if got.trim() != want {
                    println!("  {name} {voice}: {bad} wrong\n    want {want:?}\n    got  {got:?}\n    heard {:?}", h.mine.lock().1);
                }
            }
        }
        println!("RESULT {name} dictation: {errors} of {total} words wrong, {exact} of {count} passages with every sign as wanted");
    }
}

const COMMANDS: &str = include_str!("access_commands.txt");
const PASSAGES: &str = include_str!("access_dictation.txt");

pub fn run(args: &Args) -> bool {
    // "2/4": the second of four parts, to run them side by side
    let part = args.0.iter().find_map(|a| a.split_once('/')).map_or((1, 1), |(k, n)| (k.parse().unwrap_or(1), n.parse().unwrap_or(1)));
    // "=click": only what has these words in it
    let only = args.0.iter().find_map(|a| a.strip_prefix('=')).unwrap_or("");
    let is = |k: &str| args.0.iter().any(|a| a == k);
    let all = !["commands", "noise", "slow", "fresh", "dictation"].iter().any(|k| is(k));
    if all || is("commands") {
        commands("commands", "clean", only, part);
    }
    if all || is("noise") {
        commands("commands", "noise", only, part);
    }
    if all || is("slow") {
        commands("slow", "slow", only, part);
    }
    if all || is("fresh") {
        commands("fresh", "clean", only, part);
    }
    if all || is("dictation") {
        dictation(only, part);
    }
    true
}
