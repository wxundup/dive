//! The agent's cases of tests/test_models.py and tests/test_signin.py: Haiku, Sonnet, Opus, fast mode and auto, against pretend programs. No program is started.
mod game;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::time::{Duration, Instant};

use dive_agent::{Agent, Setup};
use dive_types::{Brain, Check, Eyes, Result, json, now};
use dive_words::judge;
use parking_lot::Mutex;

struct Program {
    id: usize,
    kind: String,
    model: String,
    system: String,
    fast: bool,
    gone: AtomicBool,
    got: Mutex<Vec<String>>,
    says: Mutex<Option<String>>,
    used: Mutex<f64>,
}
impl Program {
    /// How many times it heard these words.
    fn times(&self, words: &str) -> usize { self.got.lock().iter().map(|m| m.matches(words).count()).sum() }
    /// The reply to its last message, which can be told apart from every other: which program, which turn.
    fn last(&self) -> String { format!("zq{}n{}.", self.id, self.got.lock().len()) }
}
impl Brain for Program {
    fn kind(&self) -> &str { &self.kind }
    fn label(&self) -> String { self.kind.clone() }
    fn model(&self) -> String { self.model.clone() }
    fn fast(&self) -> bool { self.fast }
    fn alive(&self) -> bool { !self.gone.load(SeqCst) }
    fn turns(&self) -> usize { self.got.lock().len() }
    fn used(&self) -> f64 { *self.used.lock() }
    fn warm(&self, _: f64) -> bool { true }
    fn ask(&self, text: &str, _: &[String], _: bool, _: Check) -> Result {
        self.got.lock().push(text.into());
        *self.used.lock() = now();
        if text == "This takes long" { until(|| !self.alive()); }
        let says = if self.kind == "haiku" && text.contains("dial") && !text.contains("apples") { "That is a dial, and I can't turn it from here".into() } else if self.kind == "haiku" && text.contains("flap") { "The flap is for you to set, so I'll leave it".into() } else { format!("The code word is {}", self.last()) };
        let ignores = self.kind == "haiku" && text.contains("vent");
        let tried = self.kind == "haiku" && text.contains("actions ran") && text.contains("screen now");
        let by_eye = self.kind == "haiku" && text.contains("crank") || tried && self.got.lock().iter().any(|m| m.contains("crank"));
        let tries = self.kind == "haiku" && (text.contains("knob") || text.contains("lever")); // a list goes on while it is at the first thing
        if tries { std::thread::sleep(Duration::from_millis(150)) }
        let spindle = self.kind == "sonnet" && self.got.lock().iter().any(|m| m.contains("spindle"));
        if spindle {
            *self.says.lock() = Some(match self.got.lock().iter().rev().take_while(|m| !m.contains("Connection check")).count() { 1 | 3 => "{\"a\":\"click\",\"id\":0}\n{\"a\":\"look\"}\n", 2 => "{\"a\":\"look\"}\n", _ => "{\"a\":\"done\"}\n" }.into());
            return Ok(());
        }
        *self.says.lock() = Some(if by_eye { format!("{{\"a\":\"drag\",\"path\":[[10,10],[{},60]]}}\n{{\"a\":\"look\"}}\n", 40 + self.got.lock().len()) } else if tried && self.got.lock().iter().any(|m| m.contains("lever")) { "{\"a\":\"say\",\"text\":\"The lever keeps snapping back, and I can't yet tell which way opens it\"}\n{\"a\":\"done\"}\n".into() } else if tries { "{\"a\":\"click\",\"id\":0}\n{\"a\":\"look\"}\n".into() } else if ignores { "{\"a\":\"ignore\"}\n".into() } else { format!("{{\"a\":\"say\",\"text\":\"{says}\"}}\n{{\"a\":\"done\"}}\n") });
        Ok(())
    }
    fn next(&self, _: Check) -> Result<Option<String>> { Ok(self.says.lock().take()) }
    fn cancel(&self) -> Result { Ok(()) }
    fn close(&self) { self.gone.store(true, SeqCst) }
}

/// An agent on a quiet PC, and every program it started.
struct Bench {
    agent: Arc<Agent>,
    eyes: Arc<dyn Eyes>,
    started: Arc<Mutex<Vec<Arc<Program>>>>,
    slow: Arc<Mutex<u64>>,
}
impl Drop for Bench {
    fn drop(&mut self) { self.agent.close() }
}
fn folder() -> std::path::PathBuf {
    static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    std::env::temp_dir().join(format!("dive_agent_brains_{}_{}", std::process::id(), N.fetch_add(1, SeqCst)))
}
fn bench(model: &str, fast: bool, change: impl FnOnce(&mut Setup)) -> Bench {
    let elements: Vec<_> = (0..14).map(|i| json!(["button", format!("Button {i}"), 0, i * 50, 90, i * 50 + 40, ""])).collect();
    let (_, hands, eyes) = game::pc(json!({"on": {}, "front": 7, "windows": [{"h": 7, "title": "Notes", "elements": elements}]}));
    let (started, slow) = (Arc::new(Mutex::new(Vec::<Arc<Program>>::new())), Arc::new(Mutex::new(0)));
    let mut setup = Setup::with(folder(), hands, eyes.clone());
    (setup.model, setup.fast) = (model.into(), fast);
    let (all, wait) = (started.clone(), slow.clone());
    setup.brains = Some(Arc::new(move |kind, system, fast| {
        let ms = *wait.lock();
        std::thread::sleep(Duration::from_millis(ms));
        let mut all = all.lock();
        let tier = dive_models::claude::tier(kind);
        let p = Arc::new(Program { id: all.len() + 900000, kind: kind.into(), model: if tier.is_none() { "gpt-6-luna" } else { kind }.into(), system: system.into(), fast: fast && tier.is_some_and(|t| t.fast), gone: false.into(), got: Mutex::default(), says: Mutex::default(), used: Mutex::new(now()) });
        all.push(p.clone());
        Ok(p as Arc<dyn Brain>)
    }));
    change(&mut setup);
    Bench { agent: Agent::new(setup), eyes, started, slow }
}
fn quiet(model: &str) -> Bench { bench(model, false, |_| {}) }
impl Bench {
    fn all(&self) -> Vec<Arc<Program>> { self.started.lock().clone() }
    /// Runs one command. The program that answered it and the message it got.
    fn task(&self, words: &str, level: Option<&str>) -> (Arc<Program>, String) {
        if let Some(level) = level { self.agent.set_level(level) }
        let before: Vec<usize> = self.all().iter().map(|p| p.got.lock().len()).collect();
        let result = self.agent.run(words, Some(self.eyes.look(0.0, None, &[]))).unwrap().unwrap_or_default();
        let (p, m) = self.all().into_iter().enumerate().filter(|(_, p)| p.system != judge::PROMPT).flat_map(|(i, p)| {
            let new: Vec<_> = p.got.lock().iter().skip(before.get(i).copied().unwrap_or(0)).filter(|m| m.contains(words)).cloned().collect();
            new.into_iter().map(move |m| (p.clone(), m))
        }).last().unwrap_or_else(|| panic!("no model was asked {words:?}; got back {result:?}"));
        assert!(result.contains(&format!("zq{}n", p.id)), "the answer of {} did not come back: {result:?}", p.kind);
        (p, m)
    }
    fn who(&self, words: &str, level: &str) -> (String, bool) {
        let p = self.task(words, Some(level)).0;
        (p.kind.clone(), p.fast)
    }
    fn alive(&self) -> Vec<String> { self.all().iter().filter(|p| p.alive()).map(|p| p.kind.clone()).collect() }
    /// At most three hold a conversation, besides those for the small questions of judge.rs.
    fn few(&self) {
        let talks = || self.all().iter().filter(|p| p.alive() && p.system != judge::PROMPT && p.system != judge::ALLOWED).count();
        assert!(until(|| talks() <= 3), "{:?} are all running", self.alive());
    }
}
fn until(yes: impl Fn() -> bool) -> bool {
    let begun = Instant::now();
    while !yes() && begun.elapsed().as_secs_f64() < 2.0 { std::thread::sleep(Duration::from_millis(5)) }
    yes()
}
const LEVELS: [(&str, &str); 3] = [("quick", "haiku"), ("careful", "sonnet"), ("deep", "opus")];

// --- fast mode
#[test]
fn switching_fast_on_and_off_does_not_keep_the_old_program() {
    let b = quiet("opus");
    assert_eq!(b.who("tell me about apples", "quick"), ("opus".into(), false));
    for (fast, words) in [(true, "tell me about pears"), (false, "tell me about plums")] {
        b.agent.use_model("opus", &b.agent.gpt(), fast);
        assert_eq!(b.who(words, "quick"), ("opus".into(), fast));
    }
}

// --- choosing
#[test]
fn a_named_model_answers_whatever_the_level() {
    for (_, tier) in LEVELS {
        let b = quiet(tier);
        for (level, _) in LEVELS { assert_eq!(b.who(&format!("tell me about {level} {tier}"), level).0, tier) }
    }
}
#[test]
fn auto_takes_the_tier_from_the_level() {
    let b = quiet("auto");
    assert_eq!(b.agent.level(), "quick");
    assert_eq!(b.task("tell me about apples", None).0.kind, "haiku");
    for (level, tier, words) in [("careful", "sonnet", "pears"), ("deep", "opus", "plums"), ("quick", "haiku", "figs"), ("deep", "opus", "dates")] {
        assert_eq!(b.who(&format!("tell me about {words}"), level), (tier.into(), false));
    }
}
#[test]
fn what_the_quick_one_gives_up_untried_goes_to_the_next() {
    let b = quiet("auto");
    assert_eq!(b.who("open the dial all the way", "quick").0, "sonnet");
    assert_eq!(b.who("tell me about apples", "quick").0, "haiku", "only for that one");
    assert_eq!(quiet("auto").who("and open the vent right up for it", "quick").0, "sonnet", "it took that for a word to somebody else");
    assert_eq!(quiet("auto").who("turn the flap all the way up", "quick").0, "sonnet", "words alone, where something was to be done");
    let b = quiet("auto");
    b.agent.set_named(false);
    b.agent.set_by_name(false);
    assert_eq!(b.agent.run("that vent is loud", None).unwrap(), None, "and that one is");
    assert_eq!(quiet("haiku").agent.run("open the dial all the way", None).unwrap().unwrap_or_default(), "That is a dial, and I can't turn it from here", "they picked Haiku themselves");
}
#[test]
fn a_list_goes_to_the_stronger_one_as_soon_as_a_part_needs_it() {
    // the second time its size was already judged anew
    for grown in [false, true] {
    let b = quiet("auto");
    b.agent.set_level("quick");
    std::thread::scope(|s| {
        s.spawn(|| { std::thread::sleep(Duration::from_millis(60)); if grown { b.agent.set_level("careful") } else { b.agent.push_later("") } b.agent.hear("then make the fades slow and gentle", true) });
        b.agent.run("open the knob", Some(b.eyes.look(0.0, None, &[]))).unwrap();
    });
    let got = |kind: &str| b.all().iter().filter(|p| p.kind == kind && p.system != judge::PROMPT).flat_map(|p| p.got.lock().clone()).collect::<Vec<_>>();
    assert_eq!(got("haiku").iter().filter(|m| m.contains("knob")).count(), 1, "only its first look: {:?}", got("haiku"));
    let all = got("sonnet");
    assert!(all.len() == 1 && all[0].contains("open the knob") && all[0].contains("fades slow"), "both at once: {all:?}, {:?}", b.all().iter().map(|p| (p.kind.clone(), p.got.lock().clone())).collect::<Vec<_>>());
    }
}
#[test]
fn what_the_quick_one_has_tried_in_vain_goes_to_the_next() {
    for (command, looks) in [("open the lever all the way", 2), ("open the crank all the way", 2)] {
        let b = quiet("auto");
        b.agent.set_level("quick");
        let said = b.agent.run(command, Some(b.eyes.look(0.0, None, &[]))).unwrap().unwrap_or_default();
        let got = |kind: &str| b.all().iter().filter(|p| p.kind == kind && p.system != judge::PROMPT).flat_map(|p| p.got.lock().clone()).collect::<Vec<_>>();
        assert_eq!(got("haiku").len(), looks, "{command}: {:?}", got("haiku"));
        assert!(got("sonnet").iter().any(|m| m.contains(command)) && !said.contains("can't"), "{command}: {said}, {:?}", got("sonnet"));
    }
}
#[test]
fn a_step_on_controls_needs_no_picture_until_it_is_asked_for() {
    let b = quiet("sonnet");
    b.agent.run("oil the spindle", Some(b.eyes.look(0.0, None, &[]))).unwrap();
    let got: Vec<bool> = b.all().iter().flat_map(|p| p.got.lock().clone()).filter(|m| m.contains("spindle") || m.contains("screen now")).map(|m| m.contains("No screenshot this time")).collect();
    assert_eq!(got[..4], [false, true, false, false]);
}
#[test]
fn auto_with_fast_leaves_haiku_alone() {
    let b = bench("auto", true, |_| {});
    for (level, fast) in [("quick", false), ("careful", true), ("deep", true), ("quick", false)] { assert_eq!(b.who(&format!("tell me about {level} things"), level).1, fast, "{level}") }
}
#[test]
fn going_back_to_a_tier_needs_no_cold_start() {
    let b = quiet("auto");
    let mut used: Vec<_> = ["quick", "deep", "quick", "deep", "quick"].iter().enumerate().map(|(i, level)| b.task(&format!("tell me about thing {i}"), Some(level)).0.id).collect();
    used.sort();
    used.dedup();
    assert_eq!(used.len(), 2, "a warm program per tier should have been kept");
}
#[test]
fn a_setting_nobody_knows_falls_back_to_haiku() {
    for start in ["banana", "haiku"] {
        let b = quiet(start);
        b.agent.use_model("banana", &b.agent.gpt(), true);
        assert_eq!(b.who("tell me about apples", "deep"), ("haiku".into(), false));
    }
}
#[test]
fn a_level_nobody_knows_falls_back_to_haiku() {
    let b = quiet("auto");
    for level in ["banana", ""] { assert_eq!(b.who(&format!("tell me about {level:?}"), level).0, "haiku") }
}

// --- what one model did, the next one has to hear, once
#[test]
fn there_and_back_again() {
    let b = quiet("auto");
    let (h, _) = b.task("tell me about the zebra wallet", Some("quick"));
    let first = h.last();
    let (o, m) = b.task("tell me about the copper lantern", Some("deep"));
    assert!(m.contains("zebra wallet") && m.contains(&first), "Opus does not know what was said and answered before");
    let second = o.last();
    let (h2, m) = b.task("tell me about the velvet anchor", Some("quick"));
    assert!(m.contains("copper lantern") && m.contains(&second), "Haiku does not know what happened meanwhile");
    let third = h2.last();
    let (h3, _) = b.task("tell me about the paper moon", Some("quick"));
    assert_eq!((h3.times("copper lantern"), h3.times(&second)), (1, 1), "told more than once");
    let (o2, _) = b.task("tell me about the iron kettle", Some("deep"));
    for words in ["velvet anchor", &third, "paper moon"] { assert_eq!(o2.times(words), 1, "Opus must hear {words:?} exactly once") }
    if o2.id == o.id { assert_eq!(o2.times("zebra wallet"), 1, "it was told that the first time already") }
    let (o3, _) = b.task("tell me about the glass harbour", Some("deep"));
    assert_eq!((o3.times("velvet anchor"), o3.times("paper moon")), (1, 1), "told more than once");
}
#[test]
fn three_tiers_in_turn_each_hear_the_others() {
    let b = quiet("auto");
    b.task("tell me about the zebra wallet", Some("quick"));
    assert!(b.task("tell me about the copper lantern", Some("careful")).1.contains("zebra wallet"));
    let m = b.task("tell me about the velvet anchor", Some("deep")).1;
    assert_eq!((m.matches("zebra wallet").count(), m.matches("copper lantern").count()), (1, 1));
    assert_eq!(b.task("tell me about the paper moon", Some("careful")).0.times("velvet anchor"), 1);
}
#[test]
fn what_dive_did_itself_is_heard_by_the_next_model() {
    let b = quiet("auto");
    b.task("tell me about the zebra wallet", Some("quick"));
    b.agent.run("next tab", None).unwrap(); // done without any model
    assert!(b.task("tell me about the copper lantern", Some("deep")).1.to_lowercase().contains("next tab"));
    assert_eq!(b.task("tell me about the velvet anchor", Some("deep")).0.times("next tab"), 1);
}
#[test]
fn changing_the_model_in_settings_keeps_the_talk() {
    let b = quiet("haiku");
    b.task("tell me about the zebra wallet", None);
    b.agent.use_model("sonnet", &b.agent.gpt(), false);
    assert!(b.task("tell me about the copper lantern", None).1.contains("zebra wallet"));
    b.agent.use_model("opus", &b.agent.gpt(), false);
    let m = b.task("tell me about the velvet anchor", None).1;
    assert!(m.contains("zebra wallet") && m.contains("copper lantern"));
}

// --- how many programs run
#[test]
fn never_more_than_three_and_none_left_at_the_end() {
    let (b, mut n) = (quiet("auto"), 0);
    for (model, fast) in [("auto", false), ("auto", true), ("opus", true), ("haiku", false), ("sonnet", false), ("auto", false)] {
        b.agent.use_model(model, &b.agent.gpt(), fast);
        for level in ["quick", "careful", "deep", "quick"] {
            n += 1;
            b.task(&format!("tell me about thing {n}"), Some(level));
            b.few();
        }
    }
    b.agent.renamed();
    std::thread::sleep(Duration::from_millis(100));
    b.few();
    b.agent.close();
    assert!(until(|| b.alive().is_empty()), "left running: {:?}", b.alive());
}
#[test]
fn closing_while_one_is_still_starting_leaves_none() {
    let b = quiet("haiku");
    *b.slow.lock() = 100;
    b.agent.use_model("auto", &b.agent.gpt(), false);
    std::thread::sleep(Duration::from_millis(20));
    b.agent.close();
    std::thread::sleep(Duration::from_millis(600));
    assert!(b.alive().is_empty(), "{:?}", b.alive());
}

// --- small questions
#[test]
fn closing_ends_one_that_answers_a_question_and_no_other_starts() {
    let b = quiet("haiku");
    let agent = b.agent.clone();
    let asked = std::thread::spawn(move || agent.who_for("This takes long", judge::PROMPT));
    assert!(until(|| b.all().iter().any(|p| p.times("This takes long") == 1)));
    b.agent.close();
    assert_eq!(b.alive(), [""; 0]);
    let _ = asked.join();
    let _ = b.agent.who_for("And this?", judge::PROMPT);
    let _ = b.agent.ask_once("", "And this?");
    std::thread::sleep(Duration::from_millis(100));
    assert_eq!(b.alive(), [""; 0]);
}
#[test]
fn they_stay_on_haiku_whatever_model_is_picked() {
    for model in ["haiku", "sonnet", "opus", "auto"] {
        let b = bench(model, true, |_| {});
        b.agent.set_level("deep");
        b.agent.ready_to_ask();
        b.agent.who_for(&format!("is this for you {model}"), judge::PROMPT).unwrap();
        b.agent.answer_to(&format!("yes go ahead {model}")).unwrap();
        for words in [format!("is this for you {model}"), format!("yes go ahead {model}")] {
            let took: Vec<_> = b.all().iter().filter(|p| p.times(&words) > 0).map(|p| (p.kind.clone(), p.fast)).collect();
            assert_eq!(took, [("haiku".to_string(), false)]);
        }
        b.agent.close();
        assert!(until(|| b.alive().is_empty()), "left running: {:?}", b.alive());
    }
}
#[test]
fn many_small_questions_reuse_their_programs() {
    let b = quiet("opus");
    for i in 0..6 {
        b.agent.who_for(&format!("words {i}"), judge::PROMPT).unwrap();
        b.agent.answer_to(&format!("reply {i}")).unwrap();
    }
    for s in [judge::PROMPT, judge::ALLOWED] { assert_eq!(b.all().iter().filter(|p| p.system == s).count(), 1) }
}

// --- without Claude
#[test]
fn dive_without_claude() {
    let account = Arc::new(dive_models::signin::Account::at(Some(folder()), "http://127.0.0.1:9", "http://127.0.0.1:9"));
    let mine = account.clone();
    let b = bench("haiku", false, |s| {
        s.pc.has_claude = Arc::new(|| false);
        s.account = Some(mine);
    });
    assert!(b.agent.spare().is_none());
    let fails = |words: &str| b.agent.run("tell me about apples", None).is_err_and(|e| e.to_string().contains(words));
    assert!(fails("not installed"));
    b.agent.use_model("banana", "gpt-6-luna", false); // one that has nobody of its own
    assert!(fails("stronger"));
    account.set("refresh_token", json!("invented"));
    let (first, _) = b.task("tell me about pears", None);
    assert_eq!(first.kind, "chatgpt");
    b.agent.use_model("chatgpt", "gpt-6-luna", false);
    assert_eq!(b.task("tell me about figs", None).0.id, first.id, "the same conversation goes on");
}
