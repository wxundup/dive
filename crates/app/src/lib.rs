//! Joins the parts of Dive: the shape on the screen, the window behind it, and the core with its ears and hands.
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock, Weak};
use std::thread;
use std::time::{Duration, Instant};

use dive_core::{Core, Options};
use dive_ears::get_models::{self, Step};
use dive_glass::cues::{Cue, Cues};
use dive_glass::one::Say;
use dive_types::{Area, Value, json};
use dive_ui::{Dot, Ui};

mod say;
use say::{Teller, spot};

/// How long the window may take to show a script, before the question is asked without its button.
const OPENS: Duration = Duration::from_millis(700);

/// Everything that runs. Its parts call each other from their own threads, and the core comes last because it loads the longest.
pub struct App {
    ui: OnceLock<Ui>,
    cues: Cues,
    core: OnceLock<Arc<Core>>,
    teller: Mutex<Teller>,
    quit: Box<dyn Fn(Option<&str>) + Send + Sync>,
}
impl App {
    /// folder: with config.json and data. quit: called when they choose Quit, or with the reason when Dive cannot show itself.
    pub fn start(folder: PathBuf, options: dive_ui::Options, listen: bool, quit: impl Fn(Option<&str>) + Send + Sync + 'static) -> Arc<App> {
        Self::start_with(folder, options, quit, move |app, folder| {
            let problem = if listen { app.get_models().err() } else { None };
            (Options { folder, listen: listen && problem.is_none(), linger: 165.0, ..Default::default() }, problem.map(|p| p.to_string()))
        })
    }
    /// with: what the core works with, made on a thread of its own while the shape is there already. The second is what went wrong.
    pub fn start_with(folder: PathBuf, options: dive_ui::Options, quit: impl Fn(Option<&str>) + Send + Sync + 'static, with: impl FnOnce(&Arc<App>, PathBuf) -> (Options, Option<String>) + Send + 'static) -> Arc<App> {
        let app = Arc::new_cyclic(|me: &Weak<App>| {
            // the glass tells the core on its own thread, and only as long as there is one
            let core = |f: fn(&Core)| { let me = me.clone(); move || if let Some(core) = me.upgrade().and_then(|a| a.core.get().cloned()) { f(&core) } };
            let told = |f: fn(&Core, u64)| { let me = me.clone(); move |id| if let Some(core) = me.upgrade().and_then(|a| a.core.get().cloned()) { f(&core, id) } };
            let (sizes, rests) = (me.clone(), me.clone());
            let world = dive_glass::glass::World {
                own: Box::new(dive_desk::screen::own),
                emptied: Box::new(core(|c| c.ink(false))),
                closed: Box::new(told(Core::unwrite)),
                clicked: Box::new(told(Core::clicked_through)),
                sized: Box::new(move |id, points| if let Some(core) = sizes.upgrade().and_then(|a| a.core.get().cloned()) { core.sized(id, points) }),
                ours: Box::new(|a| dive_desk::screen::ours("note", a)),
                work: Box::new(dive_desk::screen::work_area),
                filled: Box::new(dive_desk::screen::filled),
                rests: Box::new(move || if let Some(app) = rests.upgrade() { app.rests() }),
                ..dive_glass::glass::World::new(dive_desk::screen::raw, |picture, words| Ok(dive_desk::sight::find(&dive_desk::sight::read(picture)?, words)))
            };
            App { ui: OnceLock::new(), cues: Cues::new(world), core: OnceLock::new(), teller: Default::default(), quit: Box::new(quit) }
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

    fn load(self: Arc<Self>, folder: PathBuf, with: impl FnOnce(&Arc<App>, PathBuf) -> (Options, Option<String>)) {
        if let Some(saved) = dive_core::files::read_json(&folder.join("config.json")) {
            // it rests where they put it from the first picture on
            let known: dive_types::Map<String, Value> = ["spot", "captions"].iter().filter_map(|k| Some((k.to_string(), saved.get(k)?.clone()))).collect();
            self.send(json!({"type": "settings", "settings": known}));
        }
        self.send(json!({"type": "state", "phase": "starting", "text": "Starting", "hint": "", "running": false}));
        let (mut options, problem) = with(&self, folder);
        let (mine, at) = (Arc::downgrade(&self), Arc::downgrade(&self));
        options.send = Arc::new(move |m| if let Some(app) = mine.upgrade() {
            if m["type"] == "again" { thread::spawn(move || app.called("again", m)); } else { app.send(m) }
        });
        options.on_cue = Arc::new(move |m| if let Some(app) = at.upgrade() { app.cue(m) });
        let core = Core::new(options);
        let _ = self.core.set(core.clone());
        core.snapshot().into_iter().for_each(|m| self.send(m));
        if let Some(why) = problem {
            self.send(json!({"type": "state", "phase": "error", "text": why, "hint": "Start Dive again to go on from here. Until then you can type", "running": false}));
        }
    }
    /// The first start: gets what is missing, and says how far it is.
    fn get_models(self: &Arc<Self>) -> dive_types::Result {
        let home = dive_types::home();
        let quiet = |_: Step| Ok(());
        get_models::fonts(&get_models::FONTS, &home.join("ui").join("fonts"), &quiet)?;
        let folder = home.join("models");
        if get_models::complete(&folder) { return Ok(()) }
        let last = std::sync::Mutex::new(String::new());
        get_models::get(&folder, &|step| {
            let text = match step {
                Step::Getting { done, size } => format!("Getting the speech models: {} %", done * 100 / size.max(1)),
                Step::Preparing { .. } => dive_types::here("Getting the speech models ready for this PC").into_owned(),
                Step::Again { .. } => "The connection dropped. Trying again".into(),
                _ => return Ok(()),
            };
            let mut last = last.lock().unwrap_or_else(|e| e.into_inner());
            if *last != text {
                self.send(json!({"type": "state", "phase": "starting", "text": text, "hint": "", "running": false}));
                *last = text;
            }
            Ok(())
        })
    }

    /// What was done in the window.
    fn called(&self, name: &str, value: Value) {
        match name {
            "quit" => { self.close(); (self.quit)(None) }
            "again" | "restart" => {
                let next = std::env::current_exe().and_then(|exe| {
                    // macOS holds what the user allowed to an app against whoever started it, so the Finder has to do that
                    let app = exe.ancestors().find(|p| p.extension().is_some_and(|x| x == "app")).map(std::path::Path::to_path_buf);
                    let mut c = std::process::Command::new(if app.is_some() { "/usr/bin/open".into() } else { exe });
                    if let Some(app) = app { c.arg("-n").arg(app).arg("--args"); }
                    c.args(["--hidden", "--after", &std::process::id().to_string()]).spawn()
                });
                if next.is_ok() { self.close(); (self.quit)(None) }
            }
            "broken" => { self.close(); (self.quit)(Some(value.as_str().unwrap_or("unknown reason"))) }
            _ => if let Some(core) = self.core.get() { core.call(name, value); }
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
