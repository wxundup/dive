//! Joins the parts of Dive: the shape on the screen, the window behind it, and the core with its ears and hands.
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::{Arc, Mutex, OnceLock, Weak};
use std::thread;
use std::time::{Duration, Instant};

use dive_core::{Core, Options};
use dive_ears::get_models::{self, Step};
use dive_glass::cues::{Cue, Cues};
use dive_glass::glass::World;
use dive_glass::one::Say;
use dive_types::{Area, Value, json};
use dive_ui::{Dot, Ui};

mod say;
pub mod update;
use update::{New, Updates};
use say::{Teller, spot};

/// How long it waits before it tries again to get the speech model.
const AGAIN: Duration = Duration::from_secs(20);
/// How long the window may take to show a script, before the question is asked without its button.
const OPENS: Duration = Duration::from_millis(700);
/// How long the very first window may wait for the letters it is written with. They come later otherwise.
const LETTERS: Duration = Duration::from_millis(1500);

/// How long after the start it looks for a new version, how often then, and how long they have to be away before Dive starts itself anew for it.
const FIRST_LOOK: Duration = Duration::from_secs(20);
const LOOKS: Duration = Duration::from_secs(6 * 3600);
const GONE: f64 = 600.0;

/// Everything that runs. Its parts call each other from their own threads, and the core comes last because it loads the longest.
pub struct App {
    me: Weak<App>,
    ui: OnceLock<Ui>,
    cues: Cues,
    core: OnceLock<Arc<Core>>,
    /// what was done in the window before there was a core
    early: Mutex<Vec<(String, Value)>>,
    teller: Mutex<Teller>,
    quit: Box<dyn Fn(Option<&str>) + Send + Sync>,
    ending: AtomicBool,
    /// there from the first start until Dive is set up, so that a restart in between goes on with it
    new: OnceLock<PathBuf>,
    /// None for a Dive that was not installed
    updates: Option<Updates>,
    /// one look or one change at a time
    updating: Mutex<()>,
}
/// Puts a version that came earlier in the place of this one. True: this program has to end now, and Dive comes back by itself.
pub fn update_at_start(open: bool) -> bool {
    let wants = dive_core::files::read_json(&dive_types::home().join("config.json")).is_none_or(|c| c["updates"] != false);
    let Some(updates) = Updates::here().filter(|_| wants && update::by_itself()) else { return false };
    updates.waits().is_some_and(|new| updates.put(&new).and_then(|()| updates.goes(open)).is_ok())
}
/// Whether Dive was never set up here. Remembers it as well.
fn is_new(folder: &std::path::Path, mark: &std::path::Path) -> bool {
    if mark.exists() { return true }
    // the settings are written with the first thing they change
    if folder.join("config.json").exists() || folder.join("data").join("history.json").exists() { return false }
    let _ = std::fs::create_dir_all(folder.join("data"));
    std::fs::write(mark, "Dive shows its setup until this file is gone.").is_ok()
}
impl App {
    /// folder: with config.json and data. quit: called when they choose Quit, or with the reason when Dive cannot show itself.
    pub fn start(folder: PathBuf, options: dive_ui::Options, listen: bool, quit: impl Fn(Option<&str>) + Send + Sync + 'static) -> Arc<App> {
        let mark = folder.join("data").join("setting-up");
        let new = is_new(&folder, &mark);
        let app = Self::start_with(folder, options, quit, |world| world, move |folder| Options { folder, listen, linger: 165.0, ..Default::default() });
        if new {
            let _ = app.new.set(mark);
            if let Some(ui) = app.ui.get() { ui.send(json!({"type": "setup", "on": true})) }
            app.letters();
        }
        app.keeps_new();
        app
    }
    /// world: may change what the shape knows of the screen, for examples that have one of their own. with: what the core works with, made on a thread of its own while the shape is there already.
    pub fn start_with(folder: PathBuf, options: dive_ui::Options, quit: impl Fn(Option<&str>) + Send + Sync + 'static, world: impl FnOnce(World) -> World, with: impl FnOnce(PathBuf) -> Options + Send + 'static) -> Arc<App> {
        let app = Arc::new_cyclic(|me: &Weak<App>| {
            // the glass tells the core on its own thread, and only as long as there is one
            let core = |f: fn(&Core)| { let me = me.clone(); move || if let Some(core) = me.upgrade().and_then(|a| a.core.get().cloned()) { f(&core) } };
            let told = |f: fn(&Core, u64)| { let me = me.clone(); move |id| if let Some(core) = me.upgrade().and_then(|a| a.core.get().cloned()) { f(&core, id) } };
            let (sizes, rests) = (me.clone(), me.clone());
            let world = world(World {
                own: Box::new(dive_desk::screen::own),
                emptied: Box::new(core(|c| c.ink(false))),
                closed: Box::new(told(Core::unwrite)),
                clicked: Box::new(told(Core::clicked_through)),
                sized: Box::new(move |id, points| if let Some(core) = sizes.upgrade().and_then(|a| a.core.get().cloned()) { core.sized(id, points) }),
                ours: Box::new(|a| dive_desk::screen::ours("note", a)),
                work: Box::new(dive_desk::screen::work_area),
                filled: Box::new(dive_desk::screen::filled),
                rests: Box::new(move || if let Some(app) = rests.upgrade() { app.rests() }),
                ..World::new(dive_desk::screen::raw, |picture, words| Ok(dive_desk::sight::find(&dive_desk::sight::read(picture)?, words)))
            });
            App { me: me.clone(), ui: OnceLock::new(), cues: Cues::new(world), core: OnceLock::new(), early: Default::default(), teller: Default::default(), quit: Box::new(quit), ending: false.into(), new: OnceLock::new(), updates: Updates::here(), updating: Default::default() }
        });
        let (mine, soon) = (Arc::downgrade(&app), Arc::downgrade(&app));
        let _ = app.ui.set(Ui::start(
            Arc::new(move |name, value| if let Some(app) = mine.upgrade() { app.called(name, value) }),
            Arc::new(move |name, value| if let Some(app) = soon.upgrade() { app.moved(name, &value) }),
            options,
        ));
        app.rests();
        let mine = Arc::downgrade(&app);
        dive_desk::hands::before_the_mouse(move || if let Some(ui) = mine.upgrade().as_ref().and_then(|a| a.ui.get()) { ui.give_way() });
        let mine = Arc::downgrade(&app);
        dive_desk::screen::window(move || mine.upgrade()?.ui.get()?.seen().frame.map(|[l, t, r, b]| (l, t, r, b)));
        let mine = app.clone();
        let _ = thread::Builder::new().name("dive-load".into()).spawn(move || mine.load(folder, with)); // the shape appears at once, the speech models load behind it
        app
    }
    /// Gets the letters that Dive writes with before its first window opens, if that is quick.
    fn letters(self: &Arc<Self>) {
        let (tell, told) = std::sync::mpsc::channel();
        let me = Arc::downgrade(self);
        thread::spawn(move || {
            if fonts() && let Some(app) = me.upgrade() && let Some(ui) = app.ui.get() { ui.send(json!({"type": "fonts"})) }
            let _ = tell.send(());
        });
        let _ = told.recv_timeout(LETTERS);
    }
    pub fn core(&self) -> Option<&Arc<Core>> {
        self.core.get()
    }
    /// The shape on the screen, for what looks at it.
    pub fn cues(&self) -> &Cues {
        &self.cues
    }
    /// A message of the core: to the shape and to the window.
    pub fn send(self: &Arc<Self>, m: Value) {
        self.tell(&m);
        if let Some(ui) = self.ui.get() { ui.send(m) }
    }
    fn tell(self: &Arc<Self>, m: &Value) {
        let mut teller = self.teller.lock().unwrap_or_else(|e| e.into_inner());
        for what in teller.take(m, self.cues.one.seen().dot) {
            match what {
                // a script stands in the window, and the question goes next to the button there once that is open
                Say::Cue(c) if c.k == "ask" && !m["code"].as_str().unwrap_or("").is_empty() => {
                    let me = self.clone();
                    thread::spawn(move || {
                        let begun = Instant::now();
                        let mut area = me.seen().allow;
                        while area.is_none() && begun.elapsed() < OPENS {
                            thread::sleep(Duration::from_millis(15));
                            area = me.seen().allow;
                        }
                        let area = area.map(|[l, t, r, b]| (l as f64, t as f64, r as f64, b as f64));
                        if me.teller.lock().unwrap_or_else(|e| e.into_inner()).asks(c.words.as_deref()) { me.cues.say(Say::Cue(Cue { area, ..c })) }
                    });
                }
                what => self.cues.say(what),
            }
        }
    }
    /// The shape rests somewhere else: the handles that it is clicked and carried with go along.
    fn rests(&self) {
        let Some(ui) = self.ui.get() else { return };
        let s = self.cues.one.seen();
        let whole = |a: (f64, f64, f64, f64)| [a.0, a.1, a.2, a.3].map(|v| v.round() as i32);
        ui.dot(Dot { at: s.dot.map(whole), words: s.on.is_some(), hidden: s.what == "hidden", says: s.says, answers: s.answers.map(|a| a.map(whole)), r: (dive_glass::one::RESTS * s.unit) as f32 });
    }
    pub fn open(&self) {
        if let Some(ui) = self.ui.get() { ui.open() }
    }
    pub fn seen(&self) -> dive_ui::Seen {
        self.ui.get().map(Ui::seen).unwrap_or_default()
    }
    pub fn close(&self) {
        if let Some(core) = self.core.get() { core.close() }
    }
    /// Closes everything, and then the program ends.
    pub fn quit(&self) { self.ends(None) }
    /// Looks for new versions as long as Dive runs, and installs one when nobody would notice.
    fn keeps_new(self: &Arc<Self>) {
        if self.updates.is_none() { return }
        self.news("fine", None, "");
        let me = Arc::downgrade(self);
        let _ = thread::Builder::new().name("dive-updates".into()).spawn(move || {
            thread::sleep(FIRST_LOOK);
            let (by_itself, mut looked) = (update::by_itself(), None::<Instant>);
            while let Some(app) = me.upgrade() {
                if app.core.get().is_some_and(|c| c.get(|s| s.cfg["updates"] != false)) {
                    if looked.is_none_or(|l| l.elapsed() > LOOKS) {
                        app.look_for_new(false);
                        looked = Some(Instant::now());
                    }
                    if by_itself && app.nobody_is_there() { app.become_new() }
                }
                drop(app);
                thread::sleep(Duration::from_secs(30));
            }
        });
    }
    /// Nothing goes on that a new start would end, and nobody has touched the computer for a while.
    fn nobody_is_there(&self) -> bool {
        let Some(core) = self.core.get() else { return false };
        dive_desk::hands::since_theirs() > GONE && core.free() && core.quiet.work.live().is_empty() && core.quiet.watches().is_empty() && self.seen().frame.is_none()
            && !dive_desk::screen::filled() && self.new.get().is_none_or(|mark| !mark.exists())
    }
    /// phase: fine, looks, gets, ready, puts or failed. more: how many percent are here, or why it failed.
    fn news(&self, phase: &str, new: Option<&New>, more: &str) {
        if let Some(ui) = self.ui.get() { ui.send(json!({"type": "update", "phase": phase, "now": update::NOW, "version": new.map(|n| &n.version), "more": more, "alone": update::by_itself()})) }
    }
    /// Looks for a newer version and gets it. asked: they want to know, so a failure is said. Otherwise the next look may go better.
    fn look_for_new(&self, asked: bool) {
        let Some(updates) = &self.updates else { return };
        let Ok(_one) = self.updating.try_lock() else { return };
        if asked { self.news("looks", None, "") }
        let done = updates.look().and_then(|new| {
            if let Some(new) = &new { updates.get(new, &|part| self.news("gets", Some(new), &part.to_string()))? }
            Ok(new)
        });
        match done {
            Ok(Some(new)) => self.news("ready", Some(&new), ""),
            Ok(None) => self.news("fine", None, ""),
            Err(why) if asked => self.news("failed", None, &why.to_string()),
            Err(_) => self.news("fine", None, ""),
        }
    }
    /// Puts the version that is here in the place of this one, and ends. Dive comes back as it was.
    fn become_new(&self) {
        let Some(updates) = &self.updates else { return };
        let Ok(_one) = self.updating.try_lock() else { return };
        let Some(new) = updates.waits() else { return };
        self.news("puts", Some(&new), "");
        match updates.put(&new).and_then(|()| updates.goes(self.seen().frame.is_some())) {
            Ok(()) => self.quit(),
            Err(why) => self.news("failed", Some(&new), &why.to_string()),
        }
    }

    /// Whoever comes second leaves it to the first, or the program would end while that one still closes.
    fn ends(&self, why: Option<&str>) {
        if self.ending.swap(true, SeqCst) { return }
        if why.is_none() && self.core.get().is_some() { update::works() } // they ended it, it did not break
        self.close();
        (self.quit)(why)
    }

    /// One call of another program, as `dive --mcp` passes it on: {"who", "tool", "args"}, and the answer {"text"} or {"wrong"}.
    pub fn for_agent(&self, line: &str) -> String {
        let said = serde(line).ok_or("Dive did not understand that".to_string()).and_then(|m| {
            let core = self.core.get().ok_or("Dive is still starting. Try again in a moment")?;
            core.for_agent(m["who"].as_str().unwrap_or(""), m["tool"].as_str().unwrap_or(""), &m["args"])
        });
        match said { Ok(text) => json!({"text": text}), Err(wrong) => json!({"wrong": wrong}) }.to_string()
    }

    fn load(self: Arc<Self>, folder: PathBuf, with: impl FnOnce(PathBuf) -> Options) {
        if let Some(saved) = dive_core::files::read_json(&folder.join("config.json")) {
            // it rests where they put it from the first picture on
            let known: dive_types::Map<String, Value> = ["spot", "captions"].iter().filter_map(|k| Some((k.to_string(), saved.get(k)?.clone()))).collect();
            self.send(json!({"type": "settings", "settings": known}));
        }
        self.send(json!({"type": "state", "phase": "starting", "text": "Starting", "hint": "", "running": false}));
        let mut options = with(folder);
        let listen = options.listen;
        let (mine, at) = (Arc::downgrade(&self), Arc::downgrade(&self));
        options.send = Arc::new(move |m| if let Some(app) = mine.upgrade() {
            if m["type"] == "again" { thread::spawn(move || app.called("again", m)); } else { app.send(m) }
        });
        options.on_cue = Arc::new(move |m| if let Some(app) = at.upgrade() { app.cue(m) });
        let core = Core::new(options);
        let early = {
            let mut early = self.early.lock().unwrap_or_else(|e| e.into_inner());
            let _ = self.core.set(core.clone());
            std::mem::take(&mut *early)
        };
        core.snapshot().into_iter().for_each(|m| self.send(m));
        early.into_iter().for_each(|(name, value)| { core.call(&name, value); });
        update::works();
        if listen {
            get_models(&core);
            core.hear();
            #[cfg(target_os = "macos")]
            dive_desk::sight::ready();
        }
    }

    /// What was done in the window.
    fn called(&self, name: &str, value: Value) {
        match name {
            "quit" => self.quit(),
            "again" | "restart" => {
                let open = self.seen().frame.is_some(); // it comes back as it was
                let next = std::env::current_exe().and_then(|exe| {
                    // macOS holds what the user allowed to an app against whoever started it, so the Finder has to do that
                    let app = exe.ancestors().find(|p| p.extension().is_some_and(|x| x == "app")).map(std::path::Path::to_path_buf);
                    let mut c = std::process::Command::new(if app.is_some() { "/usr/bin/open".into() } else { exe });
                    if let Some(app) = app { c.arg("-n").arg(app).arg("--args"); }
                    if !open { c.arg("--hidden"); }
                    c.args(["--after", &std::process::id().to_string()]).spawn()
                });
                if next.is_ok() { self.quit() }
            }
            "look_for_new" => { let me = self.me.clone(); thread::spawn(move || if let Some(app) = me.upgrade() { app.look_for_new(true) }); }
            "become_new" => { let me = self.me.clone(); thread::spawn(move || if let Some(app) = me.upgrade() { app.become_new() }); }
            "set_up" => if let Some(mark) = self.new.get() { let _ = std::fs::remove_file(mark); }
            "broken" => self.ends(Some(value.as_str().unwrap_or("unknown reason"))),
            _ => {
                let mut early = self.early.lock().unwrap_or_else(|e| e.into_inner());
                let Some(core) = self.core.get() else { return early.push((name.into(), value)) };
                drop(early);
                core.call(name, value);
            }
        }
    }
    /// They carry the shape, or have put it down.
    fn moved(&self, name: &str, value: &Value) {
        match name {
            "drag" => self.cues.say(Say::Drag(spot(value))),
            "tuck" => self.cues.say(Say::Tuck(*value == true)),
            "home" => self.cues.say(Say::Home(spot(&value["on"]), spot(&value["spot"]))),
            _ => {}
        }
    }
    fn cue(&self, m: Cue) {
        match m.k.as_str() {
            // the question itself follows with the next message
            "ask" => self.teller.lock().unwrap_or_else(|e| e.into_inner()).about = m.area,
            "away" => self.clicked(m.x, m.y),
            k => {
                if k == "unmark" && !m.ink && let Some(gone) = self.teller.lock().unwrap_or_else(|e| e.into_inner()).unshown() { self.cues.say(gone) }
                self.cues.show(m);
            }
        }
    }
    /// They clicked somewhere: on Dive itself it changes nothing, anywhere else on that screen it puts away what is on show.
    fn clicked(&self, x: f64, y: f64) {
        let (ui, one) = (self.seen(), self.cues.one.seen());
        let on = |a: (f64, f64, f64, f64)| a.0 <= x && x <= a.2 && a.1 <= y && y <= a.3;
        let window = ui.frame.map(|[l, t, r, b]| (l as f64, t as f64, r as f64, b as f64));
        if window.into_iter().chain(one.dot).chain(one.answers.into_iter().flatten()).any(on) { return }
        let Some(core) = self.core.get() else { return };
        let at = |x: f64, y: f64| dive_desk::screen::at(x as i32, y as i32);
        let here = at(x, y);
        if core.get(|s| s.kept.is_some()) && one.shown.is_none_or(|p| at((p.0 + p.2) / 2.0, (p.1 + p.3) / 2.0) == here) { core.dismiss() }
        if self.cues.glass.beside(x, y, here as Area) { core.wipe() }
    }
}

fn serde(line: &str) -> Option<Value> { line.parse().ok() }

/// Gets the letters that are missing. Whether some came.
fn fonts() -> bool {
    static ONE: Mutex<()> = Mutex::new(()); // two at once would write the same files
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let folder = dive_types::home().join("ui").join("fonts");
    let there = || get_models::FONTS.iter().all(|f| folder.join(f.0).exists());
    if there() { return false }
    let _ = get_models::fonts(&get_models::FONTS, &folder, &|_| Ok(()));
    there()
}
/// The first start: gets what is missing to hear them, and says how far it is. It goes on until all of it is there, because everything else works meanwhile.
fn get_models(core: &Core) {
    let home = dive_types::home();
    let models = home.join("models");
    fonts();
    get_models::tidy(&models);
    let way = Mutex::new(Way::default());
    while !get_models::complete(&models) {
        let tell = |step: Step| {
            let said = way.lock().unwrap_or_else(|e| e.into_inner()).hears(&step);
            if let Some((what, hint)) = said { core.loads(Some((&what, &hint))) }
            Ok(())
        };
        let Err(why) = get_models::get(&models, &tell) else { return };
        let (what, hint) = way.lock().unwrap_or_else(|e| e.into_inner()).failed(&why.to_string());
        core.loads(Some((&what, &hint)));
        thread::sleep(AGAIN);
    }
}
/// How the speech model comes, in words: what goes on, and what there is to know about it.
#[derive(Default)]
struct Way { said: String, dropped: bool, failed: bool }
impl Way {
    /// None: the same as before.
    fn hears(&mut self, step: &Step) -> Option<(String, String)> {
        self.dropped = matches!(step, Step::Again { .. });
        self.failed &= !matches!(step, Step::Getting { .. });
        let (what, hint) = match step {
            Step::Getting { done, size } => (format!("Getting the speech model: {} %", done * 100 / size.max(&1)), format!("Dive hears you once it is here. It is {}.", large(*size))),
            Step::Preparing { .. } => ("Getting the speech model ready".into(), "This takes about a minute.".into()),
            Step::Again { .. } if !self.failed => ("The connection dropped".into(), "Dive tries again and goes on where it was.".into()),
            _ => return None,
        };
        (std::mem::replace(&mut self.said, what.clone()) != what).then_some((what, hint))
    }
    fn failed(&mut self, why: &str) -> (String, String) {
        self.failed = true;
        let (what, hint) = if self.dropped { ("No internet for the speech model", "Dive goes on where it was once the internet is back.".into()) } else { ("The speech model did not come", format!("{}. Dive tries again by itself.", why.trim_end_matches('.'))) };
        self.said = what.into();
        (what.into(), hint)
    }
}
fn large(bytes: u64) -> String { if bytes < 1_000_000_000 { format!("{} MB", bytes.div_ceil(1_000_000)) } else { format!("{:.1} GB", bytes as f64 / 1e9) } }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_setup_shows_until_it_is_done_and_never_to_those_who_have_settings() {
        let folder = std::env::temp_dir().join(format!("dive_new_{}", std::process::id()));
        let mark = folder.join("data").join("setting-up");
        assert!(is_new(&folder, &mark), "nothing is there");
        std::fs::write(folder.join("config.json"), "{}").unwrap();
        assert!(is_new(&folder, &mark), "a restart in the middle goes on with it");
        std::fs::remove_file(&mark).unwrap();
        assert!(!is_new(&folder, &mark), "it was set up");
        std::fs::remove_file(folder.join("config.json")).unwrap();
        std::fs::write(folder.join("data").join("history.json"), "[]").unwrap();
        assert!(!is_new(&folder, &mark), "a Dive from before, with settings as they came");
        std::fs::remove_dir_all(&folder).unwrap();
    }
    /// Without internet every try drops three times. That must not flicker, and the first piece that arrives says that it goes on.
    #[test]
    fn the_way_of_the_speech_models_in_words() {
        let (mut way, again) = (Way::default(), Step::Again { why: "dns".into() });
        let getting = |done| Step::Getting { done, size: 2_318_000_000 };
        let first = way.hears(&getting(23_180_000)).unwrap();
        assert_eq!(first.0, "Getting the speech model: 1 %");
        assert!(first.1.contains("2.3 GB"), "{}", first.1);
        assert_eq!(way.hears(&getting(24_000_000)), None, "only when the number changes");
        assert_eq!(way.hears(&again).unwrap().0, "The connection dropped");
        assert_eq!(way.failed("Could not download a: dns").0, "No internet for the speech model");
        assert_eq!((way.hears(&again), way.hears(&again)), (None, None));
        assert_eq!(way.hears(&getting(24_000_000)).unwrap().0, "Getting the speech model: 1 %");
        assert!(way.failed("No space left on device").1.starts_with("No space left on device. "), "what is no matter of the connection is said");
    }
}
