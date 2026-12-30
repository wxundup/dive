//! What the core asks of the agent, of its ears and of the work in the background. The real ones are used unless a test brings its own.
use std::sync::Arc;

use dive_agent::Agent;
use dive_background::{Job, Jobs};
use dive_ears::Ears;
use dive_ears::voice::Speaker;
use dive_types::{Check, Hands, Map, Result, Value, View};

/// The agent, as far as the core uses it. The names are those of `dive_agent::Agent`.
pub trait Mind: Send + Sync {
    /// The text to show at the end, or None when the words were not for Dive.
    fn run(&self, command: &str, view: Option<View>) -> Result<Option<String>>;
    fn guess(&self, command: &str, view: &View, early: bool);
    fn steer(&self, text: &str);
    fn hear(&self, text: &str, last: bool);
    fn speaking(&self, on: bool);
    fn talking(&self) -> bool;
    fn stop(&self);
    fn take_steers(&self) -> Vec<String>;
    fn close(&self);
    /// Nobody needs it for now, or again.
    fn step_back(&self, _on: bool) {}
    /// What it works with.
    fn hands(&self) -> Arc<dyn Hands>;

    // --- beside a task, see side.rs
    /// What goes on beside the next words. "" when nothing does.
    fn set_brief(&self, _line: &str) {}
    /// It found that the last words belong to the task after all: Some(whether that has to change course at once).
    fn passed(&self) -> Option<bool> { None }
    /// What was asked and answered beside it.
    fn heard_beside(&self, _line: &str) {}
    /// How far a long task is, in its own words.
    fn progress(&self) -> String { String::new() }
    fn ink(&self) -> Vec<String> { vec![] }
    fn set_recent(&self, _lines: Vec<String>) {}
    fn named(&self) -> bool { true }
    fn by_name(&self) -> bool { true }

    fn use_model(&self, model: &str, gpt: &str, fast: bool);
    /// The small model may remember that there was no key.
    fn forget_small(&self);
    /// Whether there is a conversation.
    fn has_brain(&self) -> bool;
    fn who_for(&self, text: &str, prompt: &str) -> Result<String>;
    /// The same by one who understands more, where there is one.
    fn who_well(&self, _text: &str, _prompt: &str) -> Result<String> { dive_types::failed("There is no better one") }
    /// Whether somebody quick enough can tell what is finished in a sentence that goes on, see list.rs.
    fn listens(&self) -> bool { false }
    /// For finding out what happened, see DIVE_TRACE.
    fn trace(&self, _what: &str, _text: &str) {}
    fn answer_to(&self, text: &str) -> Result<String>;
    fn ready_to_ask(&self);
    /// One question to a small model, outside of every conversation.
    fn ask_once(&self, system: &str, text: &str) -> Result<String>;
    /// The same for what needs judgement and may take a few seconds.
    fn ask_well(&self, system: &str, text: &str) -> Result<String> { self.ask_once(system, text) }
    /// Reads the web for one question and gives the report, see research.rs.
    fn research(&self, question: &str, step: Box<dyn Fn(&str, &str) + Send + Sync>, stop: Check) -> Result<Value>;
    fn renamed(&self);
    fn learn_about(&self, question: &str, found: &str, asked: &str);
    fn say_first(&self, line: &str, why: &str, yes: &str);
    fn messaging(&self) -> bool;
    fn fast_actions(&self, command: &str, view: Option<&View>) -> Option<Vec<Value>>;
    /// Brings an app that is open to the front before the command begins, see Hands.
    fn open_now(&self, _app: &str) -> Option<(isize, isize)> { None }
    fn back_now(&self, _was: (isize, isize)) {}
    /// Takes this command back, if it did no more than bring an app to the front that was open.
    fn switch_back(&self, _command: &str) -> bool { false }
    /// Whether these words do no more than bring up an app that is there, or a new tab. Then nobody has to be asked whether they were for Dive.
    fn only_brings_up(&self, _command: &str) -> bool { false }

    fn level(&self) -> String;
    fn set_level(&self, level: &str);
    fn gpt(&self) -> String;
    fn set_gpt(&self, gpt: &str);
    fn set_named(&self, on: bool);
    fn set_by_name(&self, on: bool);
    fn again(&self) -> String;
    fn set_again(&self, text: &str);
    fn mended(&self) -> String;
    fn set_mended(&self, line: &str);
    fn set_tentative(&self, text: &str);
    fn push_aside(&self, line: &str);
    /// The apps that Dive has begun something in for them. What goes on there it may end.
    fn set_used(&self, _used: &[dive_words::halts::Used]) {}
    /// Words that were not meant for Dive. Only "say that in the chat" ever uses them.
    fn overhear(&self, _words: &str) {}
    fn push_later(&self, text: &str);
    fn recent(&self) -> Vec<String>;
    fn set_ink(&self, lines: Vec<String>);
    fn set_kept(&self, line: &str);
    fn card(&self) -> Option<Value>;
    fn sent(&self) -> bool;
    fn refused(&self) -> bool;
    fn log(&self) -> Vec<(f64, Value)>;
    /// The saved commands by name.
    fn commands(&self) -> Map<String, Value>;
    fn forget_command(&self, name: &str) -> Result;
}

impl Mind for Agent {
    fn run(&self, command: &str, view: Option<View>) -> Result<Option<String>> { self.run(command, view) }
    fn guess(&self, command: &str, view: &View, early: bool) { self.guess(command, view, early) }
    fn steer(&self, text: &str) { self.steer(text) }
    fn hear(&self, text: &str, last: bool) { self.hear(text, last) }
    fn speaking(&self, on: bool) { self.speaking(on) }
    fn talking(&self) -> bool { self.talking() }
    fn stop(&self) { self.stop() }
    fn take_steers(&self) -> Vec<String> { self.take_steers() }
    fn close(&self) { self.close() }
    fn step_back(&self, on: bool) { self.step_back(on) }
    fn hands(&self) -> Arc<dyn Hands> { self.hands.clone() }
    fn set_brief(&self, line: &str) { self.set_brief(line) }
    fn passed(&self) -> Option<bool> { self.passed() }
    fn heard_beside(&self, line: &str) { self.heard_beside(line) }
    fn progress(&self) -> String { self.progress() }
    fn ink(&self) -> Vec<String> { self.ink() }
    fn set_recent(&self, lines: Vec<String>) { self.set_recent(lines) }
    fn named(&self) -> bool { self.named() }
    fn by_name(&self) -> bool { self.by_name() }

    fn use_model(&self, model: &str, gpt: &str, fast: bool) { self.use_model(model, gpt, fast) }
    fn forget_small(&self) { self.set_small(None) }
    fn has_brain(&self) -> bool { self.brain().is_some() }
    fn who_for(&self, text: &str, prompt: &str) -> Result<String> { self.who_for(text, prompt) }
    fn who_well(&self, text: &str, prompt: &str) -> Result<String> { self.who_well(text, prompt) }
    fn listens(&self) -> bool { self.listens() }
    fn trace(&self, what: &str, text: &str) { self.trace(what, text) }
    fn answer_to(&self, text: &str) -> Result<String> { self.answer_to(text) }
    fn ready_to_ask(&self) { self.ready_to_ask() }
    fn ask_once(&self, system: &str, text: &str) -> Result<String> { self.ask_once(system, text) }
    fn ask_well(&self, system: &str, text: &str) -> Result<String> { self.ask_well(system, text) }
    fn research(&self, question: &str, step: Box<dyn Fn(&str, &str) + Send + Sync>, stop: Check) -> Result<Value> {
        let read = self.reader()?;
        dive_memory::research::run(question, step, stop, |question, saw, stop| read(question, saw, stop), &dive_glass::sketch::asked_card)
    }
    fn renamed(&self) { self.renamed() }
    fn learn_about(&self, question: &str, found: &str, asked: &str) { self.learn_about(question, found, asked) }
    fn say_first(&self, line: &str, why: &str, yes: &str) { self.say_first(line, why, yes) }
    fn messaging(&self) -> bool { self.messaging() }
    fn fast_actions(&self, command: &str, view: Option<&View>) -> Option<Vec<Value>> { self.quick(command, view) }
    fn open_now(&self, app: &str) -> Option<(isize, isize)> { self.open_now(app) }
    fn back_now(&self, was: (isize, isize)) { self.back_now(was) }
    fn switch_back(&self, command: &str) -> bool { self.switch_back(command) }
    fn only_brings_up(&self, command: &str) -> bool { self.only_brings_up(command) }

    fn level(&self) -> String { self.level() }
    fn set_level(&self, level: &str) { self.set_level(level) }
    fn gpt(&self) -> String { self.gpt() }
    fn set_gpt(&self, gpt: &str) { self.set_gpt(gpt) }
    fn set_named(&self, on: bool) { self.set_named(on) }
    fn set_by_name(&self, on: bool) { self.set_by_name(on) }
    fn again(&self) -> String { self.again() }
    fn set_again(&self, text: &str) { self.set_again(text) }
    fn mended(&self) -> String { self.mended() }
    fn set_mended(&self, line: &str) { self.set_mended(line) }
    fn set_tentative(&self, text: &str) { self.set_tentative(text) }
    fn push_aside(&self, line: &str) { self.push_aside(line) }
    fn set_used(&self, used: &[dive_words::halts::Used]) { self.set_used(used) }
    fn overhear(&self, words: &str) { self.overhear(words) }
    fn push_later(&self, text: &str) { self.push_later(text) }
    fn recent(&self) -> Vec<String> { self.recent() }
    fn set_ink(&self, lines: Vec<String>) { self.set_ink(lines) }
    fn set_kept(&self, line: &str) { self.set_kept(line) }
    fn card(&self) -> Option<Value> { self.card() }
    fn sent(&self) -> bool { self.sent() }
    fn refused(&self) -> bool { !self.refused().is_empty() }
    fn log(&self) -> Vec<(f64, Value)> { self.log() }
    fn commands(&self) -> Map<String, Value> { self.commands.all() }
    fn forget_command(&self, name: &str) -> Result { self.commands.forget(name) }
}

/// What listens. The names are those of `dive_ears::Ears`.
pub trait Hearing: Send + Sync {
    /// Keep the microphone open.
    fn listen(&self, on: bool);
    /// The talk key is down.
    fn hold(&self, down: bool);
    fn set_mic(&self, mic: Option<String>);
    /// A one-word answer may come.
    fn set_expecting(&self, on: bool);
    /// How the last words sounded the second time.
    fn other(&self) -> String;
    /// All the other hearings, the likeliest first.
    fn others(&self) -> Vec<String> { vec![self.other()] }
    /// When the last sound of their voice reached the microphone, in seconds since 1970, and how many seconds of sound are waiting to be heard. 0: not known.
    fn spoke(&self) -> (f64, f64) { (0.0, 0.0) }
    /// How finished the voice sounded at the last pause, 0 to 1.
    fn done(&self) -> f64;
    /// The name at the beginning of the newest words may have been something else, such as "Hey Dave".
    fn doubtful(&self) -> bool { false }
    /// Whose voice the last words were.
    fn speaker(&self) -> Speaker { Speaker::Unknown }
    /// Those words were theirs for certain.
    fn learn(&self) {}
    /// Whoever said those words called Dive, so what they say next may be for it.
    fn called(&self) {}
    /// Whoever said those words may have called it, and then: they did.
    fn perhaps_called(&self) {}
    fn did_call(&self) {}
    /// Where to keep what is known of their voice. None forgets it.
    fn keep_voice(&self, _file: Option<std::path::PathBuf>) {}
    /// Whether the speech model knows this word without a hint.
    fn knows(&self, word: &str) -> bool;
    /// Sound from a file instead of the microphone, 16 kHz in blocks of 512, for tests.
    fn play(&self, _block: Vec<f32>) {}
}
impl Hearing for Ears {
    fn listen(&self, on: bool) { self.listen(on) }
    fn play(&self, block: Vec<f32>) { self.play(block) }
    fn hold(&self, down: bool) { self.hold(down) }
    fn set_mic(&self, mic: Option<String>) { self.set_mic(mic) }
    fn set_expecting(&self, on: bool) { self.set_expecting(on) }
    fn other(&self) -> String { self.other() }
    fn others(&self) -> Vec<String> { self.others() }
    fn spoke(&self) -> (f64, f64) { self.spoke() }
    fn done(&self) -> f64 { self.done() }
    fn doubtful(&self) -> bool { self.doubtful() }
    fn speaker(&self) -> Speaker { self.speaker() }
    fn learn(&self) { self.learn() }
    fn called(&self) { self.called() }
    fn perhaps_called(&self) { self.perhaps_called() }
    fn did_call(&self) { self.did_call() }
    fn keep_voice(&self, file: Option<std::path::PathBuf>) { self.keep_voice(file) }
    fn knows(&self, word: &str) -> bool { self.known.contains(word) }
}

/// The jobs in the background. The names are those of `dive_background::Jobs`.
pub trait Work: Send + Sync {
    fn all(&self) -> Vec<Job>;
    fn live(&self) -> Vec<Job>;
    fn start(&self, task: &str, tier: &str, context: &str) -> Result<Job>;
    /// The same for another program, see Jobs::start_for.
    fn start_for(&self, _task: &str, _tier: &str, _by: &str) -> Result<Job> { dive_types::failed("Background work needs Claude Code") }
    fn add(&self, id: &str, text: &str, theirs: Option<&str>) -> bool;
    /// More from the program that gave the job.
    fn add_for(&self, _id: &str, _text: &str) -> bool { false }
    fn stop(&self, id: &str) -> bool;
    fn set_fast(&self, on: bool);
    fn closed(&self) -> bool;
    fn close(&self);
    /// Shows the browser of the jobs, for signing in somewhere.
    fn sign_in(&self, _url: &str) -> Result<()> { dive_types::failed("Background work needs Claude Code") }
}
impl Work for Jobs {
    fn all(&self) -> Vec<Job> { self.all() }
    fn live(&self) -> Vec<Job> { self.live() }
    fn start(&self, task: &str, tier: &str, context: &str) -> Result<Job> { self.start(task, tier, context, "") }
    fn start_for(&self, task: &str, tier: &str, by: &str) -> Result<Job> { self.start_for(task, tier, "", "", by) }
    fn add(&self, id: &str, text: &str, theirs: Option<&str>) -> bool { self.add(id, text, theirs) }
    fn add_for(&self, id: &str, text: &str) -> bool { self.add_for(id, text) }
    fn stop(&self, id: &str) -> bool { self.stop(id) }
    fn set_fast(&self, on: bool) { self.set_fast(on) }
    fn closed(&self) -> bool { self.closed() }
    fn close(&self) { self.close() }
    fn sign_in(&self, url: &str) -> Result<()> { self.sign_in(url) }
}
/// Makes it from what quiet.rs wants to hear about the jobs.
pub type Works = Box<dyn FnOnce(dive_background::Setup) -> Arc<dyn Work> + Send>;
