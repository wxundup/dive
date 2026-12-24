//! A second conversation while a task runs, and the task while they talk to somebody else.
mod game;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use dive_agent::{Agent, Setup};
use dive_types::{Brain, Check, Eyes, Result, json, now};
use parking_lot::Mutex;

type During = Box<dyn FnOnce(Arc<Agent>) + Send>;
/// What the programs of one bench share: what they say next, and what happens while they say it.
#[derive(Default)]
struct Script {
    says: Mutex<VecDeque<(&'static str, Option<During>)>>,
    got: Mutex<Vec<String>>,
    started: AtomicUsize,
    agent: OnceLock<std::sync::Weak<Agent>>,
}
struct Program {
    script: Arc<Script>,
    kind: String,
    says: Mutex<Option<String>>,
    turns: AtomicUsize,
    gone: AtomicBool,
}
impl Brain for Program {
    fn kind(&self) -> &str { &self.kind }
    fn label(&self) -> String { self.kind.clone() }
    fn model(&self) -> String { self.kind.clone() }
    fn fast(&self) -> bool { false }
    fn alive(&self) -> bool { !self.gone.load(SeqCst) }
    fn turns(&self) -> usize { self.turns.load(SeqCst) }
    fn used(&self) -> f64 { now() }
    fn warm(&self, _: f64) -> bool { true }
    fn ask(&self, text: &str, _: &[String], _: bool, _: Check) -> Result {
        self.script.got.lock().push(text.into());
        self.turns.fetch_add(1, SeqCst);
        let (says, during) = self.script.says.lock().pop_front().expect("one more reply than expected");
        if let Some(f) = during { f(self.script.agent.get().and_then(std::sync::Weak::upgrade).expect("an agent")) }
        *self.says.lock() = Some(says.into());
        Ok(())
    }
    fn next(&self, _: Check) -> Result<Option<String>> { Ok(self.says.lock().take()) }
    fn cancel(&self) -> Result { Ok(()) }
    fn close(&self) { self.gone.store(true, SeqCst) }
}
struct Bench {
    agent: Arc<Agent>,
    eyes: Arc<dyn Eyes>,
    script: Arc<Script>,
}
impl Drop for Bench {
    fn drop(&mut self) { self.agent.close() }
}
fn bench(says: Vec<(&'static str, Option<During>)>, change: impl FnOnce(&mut Setup)) -> Bench {
    static N: AtomicUsize = AtomicUsize::new(0);
    let folder = std::env::temp_dir().join(format!("dive_agent_beside_{}_{}", std::process::id(), N.fetch_add(1, SeqCst)));
    let elements: Vec<_> = (0..8).map(|i| json!(["button", format!("Button {i}"), 0, i * 50, 90, i * 50 + 40, ""])).collect();
    let (_, hands, eyes) = game::pc(json!({"on": {}, "front": 7, "windows": [{"h": 7, "title": "Notes", "elements": elements}]}));
    let script = Arc::new(Script { says: Mutex::new(says.into()), ..Default::default() });
    let mut setup = Setup::with(folder, hands, eyes);
    let all = script.clone();
    setup.brains = Some(Arc::new(move |kind, _, _| {
        all.started.fetch_add(1, SeqCst);
        Ok(Arc::new(Program { script: all.clone(), kind: kind.into(), says: Mutex::default(), turns: 0.into(), gone: false.into() }) as Arc<dyn Brain>)
    }));
    change(&mut setup);
    let eyes = setup.eyes.clone();
    let agent = Agent::new(setup);
    let _ = script.agent.set(Arc::downgrade(&agent));
    Bench { agent, eyes, script }
}
impl Bench {
    fn run(&self, words: &str) -> Option<String> { self.agent.run(words, Some(self.eyes.look(0.0, None, &[]))).unwrap() }
    fn got(&self) -> Vec<String> { self.script.got.lock().clone() }
}
fn until(yes: impl Fn() -> bool) -> bool {
    let begun = Instant::now();
    while !yes() && begun.elapsed().as_secs_f64() < 3.0 { std::thread::sleep(Duration::from_millis(5)) }
    yes()
}

#[test]
fn it_knows_what_goes_on_and_hands_words_over() {
    for (says, passed) in [("{\"a\":\"pass\"}\n", Some(false)), ("{\"a\":\"pass\",\"now\":true}\n", Some(true))] {
        let b = bench(vec![(says, None), ("{\"a\":\"say\",\"text\":\"Lima\"}\n{\"a\":\"done\"}\n", None)], |s| s.single = true);
        b.agent.set_brief("You are doing two things at once. The first is this task: 'fill in the form'. When the words are for that task, reply with {\"a\":\"pass\"}.");
        assert_eq!((b.run("use the work address"), b.agent.passed()), (None, passed));
        assert!(b.got()[0].contains("fill in the form"), "{}", b.got()[0]);
        assert_eq!((b.run("what's the capital of Peru").as_deref(), b.agent.passed()), (Some("Lima"), None), "an old one does not count again");
    }
}
/// The task has put a box around something. A circle they ask for beside it does not take that away, and their next circle does take the last one away.
#[test]
fn a_drawing_beside_leaves_the_marks_of_the_task() {
    const MARK: &str = "{\"a\":\"mark\",\"id\":2,\"shape\":\"circle\"}\n{\"a\":\"done\"}\n";
    for (brief, first) in [("You are doing two things at once.", vec!["mark"]), ("", vec!["unmark", "mark"])] {
        let cues = Arc::new(Mutex::new(vec![]));
        let to = cues.clone();
        let b = bench(vec![(MARK, None), (MARK, None)], |s| (s.single, s.on_cue) = (true, Arc::new(move |c: dive_glass::cues::Cue| if c.k.ends_with("mark") { to.lock().push(c.k) })));
        b.agent.set_brief(brief);
        b.agent.set_ink(vec!["box Duplicate".into()]);
        b.run("circle button 2");
        assert_eq!(std::mem::take(&mut *cues.lock()), first);
        b.agent.set_ink(b.agent.ink());
        b.run("circle button 2");
        assert_eq!(*cues.lock(), ["unmark", "mark"]);
    }
}
#[test]
fn the_task_itself_cannot_hand_its_words_to_nobody() {
    let b = bench(vec![("{\"a\":\"pass\"}\n", None), ("{\"a\":\"say\",\"text\":\"All right\"}\n{\"a\":\"done\"}\n", None)], |_| {});
    assert_eq!((b.run("rename the file to Holiday").as_deref(), b.agent.passed()), (Some("All right"), None));
}
#[test]
fn a_ready_conversation_is_lent() {
    let b = bench(vec![("{\"a\":\"say\",\"text\":\"Lima\"}\n{\"a\":\"done\"}\n", None)], |_| {});
    assert!(until(|| b.script.started.load(SeqCst) > 0));
    std::thread::sleep(Duration::from_millis(100));
    let n = b.script.started.load(SeqCst);
    let lent = b.agent.lend().expect("one was ready");
    assert_eq!((lent.kind(), lent.turns()), ("haiku", 0));
    let c = bench(vec![], |s| (s.single, s.first) = (true, Some(lent.clone())));
    assert_eq!(c.run("what's the capital of Peru").as_deref(), Some("Lima"));
    assert_eq!((lent.turns(), c.script.started.load(SeqCst)), (1, 0), "it had to start one");
    // the task gets a new one for later
    b.script.says.lock().push_back(("{\"a\":\"say\",\"text\":\"Here\"}\n{\"a\":\"done\"}\n", None));
    b.run("tell me where I am");
    assert!(until(|| b.script.started.load(SeqCst) > n));
}
/// While they write a letter, a task that goes on beside it stays out of there, unless they spoke of the letter or the task has been in it before.
#[test]
fn it_stays_out_of_the_window_they_are_in() {
    const GO: &str = "{\"a\":\"focus\",\"title\":\"Letter\"}\n{\"a\":\"type\",\"text\":\"stuck\"}\n{\"a\":\"done\"}\n";
    const DONE: (&str, Option<During>) = ("{\"a\":\"say\",\"text\":\"Done\"}\n{\"a\":\"done\"}\n", None);
    let pc = json!({"on": {}, "front": 7, "aside": 7, "taken": 9, "windows": [{"h": 7, "title": "Chats", "elements": [["edit", "Search", 0, 0, 90, 40, ""]]}, {"h": 9, "title": "Letter to Anna", "elements": [["edit", "Text", 0, 0, 90, 40, ""]]}]});
    for (words, goes) in [("offer to take that email off him, in the thread", false), ("put the answer into my letter", true), ("work out the total and put it in here", true)] {
        let (game, hands, eyes) = game::pc(pc.clone());
        let b = bench(vec![(GO, None), DONE, DONE, DONE], |s| (s.hands, s.eyes) = (hands, eyes));
        b.run(words);
        assert!(b.got()[0].contains("Letter to Anna (they are in this one now)"), "{}", b.got()[0]);
        assert_eq!(b.got().iter().any(|g| g.contains("working in that window themselves")), !goes, "{:?}", b.got());
        let did = game.take();
        assert_eq!((did.contains(&json!(["focus", 9])), did.contains(&json!(["type", "stuck"]))), (goes, goes), "{did:?}");
    }
}
/// They click or type in the very window it works in. The step it had in mind is not done, and it looks again instead of stopping.
#[test]
fn they_do_something_in_its_window_and_it_looks_again() {
    let pc = |meddled: serde_json::Value| json!({"on": {}, "front": 7, "aside": 7, "meddled": meddled, "windows": [{"h": 7, "title": "Form", "elements": [["button", "Next", 0, 0, 90, 40, ""], ["button", "Back", 100, 0, 190, 40, ""]]}]});
    for (meddled, again) in [(json!(true), true), (json!(false), false), (json!(null), false)] {
        let (game, hands, eyes) = game::pc(pc(meddled.clone()));
        let b = bench(vec![("{\"a\":\"click\",\"id\":0}\n{\"a\":\"done\"}\n", None), ("{\"a\":\"click\",\"id\":0}\n{\"a\":\"say\",\"text\":\"On it\"}\n{\"a\":\"done\"}\n", None), ("{\"a\":\"done\"}\n", None)], |s| (s.hands, s.eyes) = (hands, eyes));
        b.run("go on to the next page of that form");
        assert_eq!(b.got().iter().any(|g| g.contains(dive_desk::hands::MEDDLED)), again, "{meddled}: {:?}", b.got());
        let clicks = game.take().iter().filter(|d| d[0] == "click").count();
        assert!(clicks >= 1, "{meddled}: it goes on, and does not end");
    }
}
/// Between two steps of a task they talk to somebody, or ask something that is answered beside it. The task waits for the end of that and goes on.
#[test]
fn a_task_does_not_end_because_they_talk() {
    const CLICK: &str = "{\"a\":\"click\",\"id\":1}\n";
    /// the look at how it came out
    const LOOKS: (&str, Option<During>) = ("{\"a\":\"done\"}\n", None);
    fn talk(words: Option<&'static str>) -> Option<During> {
        Some(Box::new(move |a| {
            a.speaking(true);
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(250));
                if let Some(w) = words { a.hear(w, true) }
                a.speaking(false);
            });
        }))
    }
    let b = bench(vec![(CLICK, talk(None)), ("{\"a\":\"click\",\"id\":2}\n{\"a\":\"say\",\"text\":\"Both are pressed\"}\n{\"a\":\"done\"}\n", None), LOOKS], |_| {});
    assert_eq!(b.run("press the first button, look what comes and press the second").as_deref(), Some("Both are pressed"));
    assert_eq!(b.got().len(), 3);
    assert!(b.got()[1].contains("Continue the command"), "{}", b.got()[1]);
    // words for the task are its next step
    let b = bench(vec![(CLICK, talk(Some("then press the third one"))), ("{\"a\":\"click\",\"id\":3}\n{\"a\":\"say\",\"text\":\"It says hello\"}\n{\"a\":\"done\"}\n", None), LOOKS], |_| {});
    assert_eq!(b.run("press the first button").as_deref(), Some("It says hello"));
    assert!(b.got()[1].contains("then press the third one"), "{}", b.got()[1]);
}
