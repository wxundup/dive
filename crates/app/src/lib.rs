//! Joins the parts of Dive: the shape at the top of the screen, the drawings, and the core with its ears and hands.
use std::path::PathBuf;
use std::sync::{Arc, OnceLock};
use std::thread;

use dive_core::{Core, Options};
use dive_ears::get_models::{self, Step};
use dive_glass::cues::{self, Cue, Cues};
use dive_types::{Area, Value, json};
use dive_ui::Ui;

/// Everything that runs. Its parts call each other from their own threads, and the core comes last because it loads the longest.
pub struct App {
    ui: OnceLock<Ui>,
    cues: Cues,
    core: OnceLock<Arc<Core>>,
    quit: Box<dyn Fn(Option<&str>) + Send + Sync>,
}
impl App {
    /// folder: with config.json and data. quit: called when they choose Quit, or with the reason when Dive cannot show itself.
    pub fn start(folder: PathBuf, options: dive_ui::Options, listen: bool, quit: impl Fn(Option<&str>) + Send + Sync + 'static) -> Arc<App> {
        let app = Arc::new_cyclic(|me: &std::sync::Weak<App>| {
            let (mine, by, over, near) = (me.clone(), me.clone(), me.clone(), me.clone());
            let world = dive_glass::glass::World {
                own: Box::new(dive_desk::screen::own),
                emptied: Box::new(move || if let Some(core) = mine.upgrade().and_then(|a| a.core.get().cloned()) { core.ink(false) }),
                closed: Box::new(move |id| if let Some(core) = by.upgrade().and_then(|a| a.core.get().cloned()) { core.unwrite(id) }),
                clicked: Box::new(move |id| if let Some(core) = over.upgrade().and_then(|a| a.core.get().cloned()) { core.clicked_through(id) }),
                ours: Box::new(|a| dive_desk::screen::ours("note", a)),
                pip: Box::new(move || near.upgrade().and_then(|a| a.ui.get().and_then(|ui| ui.seen().frame)).map(|[l, t, r, b]| (l, t, r, b))),
                ..dive_glass::glass::World::new(dive_desk::screen::grab, |picture, words| Ok(dive_desk::sight::find(&dive_desk::sight::read(picture)?, words)))
            };
            App { ui: OnceLock::new(), cues: Cues::new(world), core: OnceLock::new(), quit: Box::new(quit) }
        });
        let mine = Arc::downgrade(&app);
        let _ = app.ui.set(Ui::start_with(Arc::new(move |name, value| if let Some(app) = mine.upgrade() { app.called(name, value) }), options));
        let mine = Arc::downgrade(&app);
        dive_desk::hands::before_the_mouse(move || if let Some(ui) = mine.upgrade().as_ref().and_then(|a| a.ui.get()) { ui.give_way() });
        let mine = Arc::downgrade(&app);
        dive_desk::screen::shape(move || mine.upgrade()?.ui.get()?.seen().area.map(|[l, t, r, b]| (l, t, r, b)));
        let mine = app.clone();
        let _ = thread::Builder::new().name("dive-load".into()).spawn(move || mine.load(folder, listen)); // the shape appears at once, the speech models load behind it
        app
    }
    pub fn core(&self) -> Option<&Arc<Core>> {
        self.core.get()
    }
    pub fn send(&self, m: Value) {
        if let Some(ui) = self.ui.get() { ui.send(m) }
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

    fn load(self: Arc<Self>, folder: PathBuf, listen: bool) {
        if let Some(saved) = dive_core::files::read_json(&folder.join("config.json")) {
            // it looks as they chose it, and stands where they put it, from the first picture on
            let known: dive_types::Map<String, Value> = ["look", "spot"].iter().filter_map(|k| Some((k.to_string(), saved.get(k)?.clone()))).collect();
            self.send(json!({"type": "settings", "settings": known}));
        }
        self.send(json!({"type": "state", "phase": "starting", "text": "Starting", "hint": "", "running": false})); // it shows itself with the first message
        let problem = if listen { self.get_models().err() } else { None };
        let (mine, at) = (Arc::downgrade(&self), Arc::downgrade(&self));
        let core = Core::new(Options {
            send: Arc::new(move |m| if let Some(app) = mine.upgrade() { app.send(m) }),
            on_cue: Arc::new(move |m| if let Some(app) = at.upgrade() { app.cue(m) }),
            folder,
            listen: listen && problem.is_none(),
            linger: 30.0,
            ..Default::default()
        });
        let _ = self.core.set(core.clone());
        core.snapshot().into_iter().for_each(|m| self.send(m));
        if let Some(why) = problem {
            self.send(json!({"type": "state", "phase": "error", "text": why.to_string(), "hint": "Start Dive again to go on from here. Until then you can type", "running": false}));
        }
    }
    /// The first start: gets what is missing, and says how far it is.
    fn get_models(&self) -> dive_types::Result {
        let home = dive_types::home();
        let quiet = |_: Step| Ok(());
        get_models::fonts(&get_models::FONTS, &home.join("ui").join("fonts"), &quiet)?;
        let folder = home.join("models");
        if get_models::complete(&folder) { return Ok(()) }
        let last = std::sync::Mutex::new(String::new());
        get_models::get(&folder, &|step| {
            let text = match step {
                Step::Getting { done, size, file, of, .. } if size > 0 => format!("Getting the speech models, {file} of {of}: {} %", done * 100 / size),
                Step::Preparing { .. } => "Getting the speech models ready for this PC".into(),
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

    /// What was done in the interface.
    fn called(&self, name: &str, value: Value) {
        match name {
            "look" => if let Some(accent) = value["accent"].as_str() { cues::paint(accent) }, // the character was changed, or has just been drawn for the first time
            "quit" => { self.close(); (self.quit)(None) }
            "broken" => { self.close(); (self.quit)(Some(value.as_str().unwrap_or("unknown reason"))) }
            _ => if let Some(core) = self.core.get() { core.call(name, value); }
        }
    }
    fn cue(&self, m: Cue) {
        if m.k != "away" { return self.cues.show(m) }
        // a click: on Dive itself or on a drawing it changes nothing, beside them it puts them away. On another screen they can stay.
        let (x, y) = (m.x as i32, m.y as i32);
        let (seen, at) = (self.seen(), dive_desk::screen::at(x, y));
        let Some(core) = self.core.get() else { return };
        if seen.frame.is_some_and(|[l, t, r, b]| l <= x && x <= r && t <= y && y <= b) { return }
        if seen.visible && core.get(|s| s.kept.is_some()) && seen.frame.is_some_and(|f| dive_desk::screen::at(f[0] + 1, f[1] + 1) == at) { core.dismiss() }
        if self.cues.glass.beside(m.x, m.y, at as Area) { core.wipe() }
    }
}
