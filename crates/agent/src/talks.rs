//! The conversations: who answers, the ones that wait, and the new ones kept warm for next time.
use std::sync::{Arc, Weak};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst};

use dive_memory::research;
use dive_models::claude::{Claude, claude_exe};
use dive_models::{chatgpt::ChatGPT, cloud, cloud::Cloud, nemotron, nemotron::Nemotron, own, own::Own};
use dive_types::{Brain, Check, Fault, Result, View, failed, json, py};
use dive_words::{judge, list, wake};

use crate::cards::{self, SYSTEM};
use crate::lines::said;
use crate::pc::Reader;
use crate::pure::{LEVELS, RICH, WARM, is_claude, is_small, is_tier, persona, same};
use crate::py::{E, R, last, rows, run};
use crate::{Agent, State};

/// Seconds a conversation stays relevant.
const KEEP_FOR: f64 = 600.0;
/// Then start over, to stay fast and cheap.
pub(crate) const KEEP_TURNS: usize = 30;

/// One conversation, and what it knows of the others.
pub(crate) struct Talk {
    pub brain: Arc<dyn Brain>,
    /// the question it answers, for those beside the talk
    asks: String,
    /// how much of what was said and done it has heard
    knows: AtomicUsize,
    /// another one has answered since
    away: AtomicBool,
    /// cards it asked for, which stay until the next command
    pub cards: parking_lot::Mutex<Vec<&'static str>>,
}
impl Talk {
    pub fn new(brain: Arc<dyn Brain>, asks: &str) -> Arc<Self> {
        Arc::new(Self { brain, asks: asks.into(), knows: AtomicUsize::new(0), away: AtomicBool::new(false), cards: Default::default() })
    }
    pub fn kind(&self) -> String {
        self.brain.kind().into()
    }
    /// It began with the short instructions, and the rest comes as cards.
    pub fn short(&self) -> bool {
        self.brain.model() == own::NAME
    }
    /// The model's own places are on a grid.
    pub fn grid(&self) -> bool {
        cloud::about(&self.brain.model()).is_some_and(|a| a.grid)
    }
}
pub(crate) fn is(a: &Option<Arc<Talk>>, b: &Arc<Talk>) -> bool {
    a.as_ref().is_some_and(|a| Arc::ptr_eq(a, b))
}
type Kept = Vec<(String, Arc<Talk>)>;
fn find(all: &Kept, kind: &str) -> Option<Arc<Talk>> {
    all.iter().find(|x| x.0 == kind).map(|x| x.1.clone())
}
fn take(all: &mut Kept, kind: &str) -> Option<Arc<Talk>> {
    let i = all.iter().position(|x| x.0 == kind)?;
    Some(all.remove(i).1)
}

/// A question asked before the words were certain.
pub(crate) struct Guess {
    command: String,
    view: Arc<View>,
    talk: Arc<Talk>,
}

impl State {
    /// One more thing that was said and done, for conversations that did not hear it themselves.
    pub fn remember(&mut self, line: String) {
        self.recent.push(line);
        self.recent.drain(..self.recent.len().saturating_sub(6));
        self.heard += 1;
        if let Some(on) = &self.on { on.knows.store(self.heard - !self.aside.is_empty() as usize, SeqCst) } // what Dive did by itself after its last answer, it has not heard
    }
    /// What a Claude missed while another one answered.
    pub fn meanwhile(&self, t: &Talk) -> Vec<String> {
        let missed = if t.away.load(SeqCst) { self.heard.saturating_sub(t.knows.load(SeqCst)) } else { 0 };
        last(&self.recent, missed).to_vec()
    }
    /// This Claude has the task now, and keeps it.
    pub fn takes(&mut self, t: &Arc<Talk>) {
        self.on = is_tier(t.brain.kind()).then(|| t.clone());
    }
    /// Its next message holds everything up to now.
    pub fn has_told(&self, t: &Arc<Talk>) {
        if is(&self.on, t) {
            t.knows.store(self.heard, SeqCst);
            t.away.store(false, SeqCst);
        }
    }
}

impl Agent {
    /// Which size of Claude answers, or would if the chosen model needs help.
    fn tier(&self) -> String {
        let now = self.now();
        self.st(|s| {
            if let Some(on) = &s.on { return on.kind() }
            let tier = if s.model == "auto" { LEVELS.iter().find(|l| l.0 == s.level).map_or("haiku", |l| l.1) } else { &s.model };
            if is_tier(tier) && s.out.get(tier).copied().unwrap_or(0.0) < now { tier.into() } else { "haiku".into() }
        })
    }
    /// Who answers fully and backs up the small models: "chatgpt", a size of Claude, or None when neither is there.
    pub(crate) fn main(&self) -> Option<String> {
        let (model, account) = self.st(|s| (s.model.clone(), s.account.clone()));
        if model == "chatgpt" { return Some(model) }
        if model == own::NAME { return None } // what goes to their own computer goes nowhere else, also when it fails
        if (self.pc.has_claude)() { return Some(self.tier()) }
        (!is_claude(&model) && account.is_some_and(|a| a.on())).then(|| "chatgpt".into())
    }

    /// Starts a conversation, unless everything is closed already.
    fn make(&self, kind: &str, system: &str, fast: bool, asks: &str) -> Result<Arc<Talk>> {
        let t = self.starts(kind, system, fast, asks)?;
        let closed = self.st(|s| {
            s.made.retain(|t| t.strong_count() > 0);
            s.made.push(Arc::downgrade(&t));
            s.closed
        });
        if closed {
            t.brain.close();
            return Err(Fault::Stopped);
        }
        Ok(t)
    }
    fn starts(&self, kind: &str, system: &str, fast: bool, asks: &str) -> Result<Arc<Talk>> {
        if let Some(make) = &self.brains { return Ok(Talk::new(make(kind, system, fast)?, asks)) }
        let alone = !asks.is_empty(); // every question stands alone
        let brain: Arc<dyn Brain> = match kind {
            "nemotron" => Arc::new(Nemotron::new(Default::default())),
            own::NAME => {
                let b = Own::new(system);
                Arc::new(if alone { b.alone() } else { b })
            }
            "chatgpt" => {
                let (account, gpt, model) = self.st(|s| (s.account.clone(), s.gpt.clone(), s.model.clone()));
                // the last resort, and what is chosen for somebody who has connected nothing yet
                if (model != "chatgpt" || !(self.pc.has_claude)()) && !account.as_ref().is_some_and(|a| a.on()) { return failed("Connect a model first: click the dot, then Settings") }
                let Some(account) = account else { return failed("Sign in to ChatGPT in Settings first") };
                let b = ChatGPT::new(account, system, &gpt);
                Arc::new(if alone { b.alone() } else { b })
            }
            k if is_tier(k) => {
                let told = self.on_limits.clone();
                Arc::new(Claude::new(k, move |info| told(info), system, fast)?)
            }
            k => match Cloud::new(system, k) {
                Some(b) => Arc::new(if alone { b.alone() } else { b }),
                None => return failed(format!("there is no model called {k}")),
            },
        };
        Ok(Talk::new(brain, asks))
    }
    /// A Claude of this size with the whole instructions.
    fn claude(&self, kind: &str) -> Result<Arc<Talk>> {
        self.make(kind, &persona(&SYSTEM), self.st(|s| s.fast), "")
    }
    fn end(&self, t: Arc<Talk>) {
        self.beside(move |_| t.brain.close());
    }
    pub(crate) fn refill_soon(&self) {
        self.beside(|a| a.refill_now(false));
    }

    /// Python: use(). Which model answers from the next command on. fast: ask Sonnet and Opus for fast mode, see claude.rs.
    pub fn use_model(&self, model: &str, gpt: &str, fast: bool) {
        self.st(|s| {
            (s.model, s.gpt, s.fast) = (model.into(), gpt.into(), fast);
            s.out.clear();
        });
        self.refill_soon();
    }
    /// The new conversation that would be used next.
    pub fn spare(&self) -> Option<Arc<dyn Brain>> {
        let tier = self.tier();
        self.st(|s| find(&s.spares, &tier).or_else(|| s.spares.first().map(|x| x.1.clone()))).map(|t| t.brain.clone())
    }
    /// Gives away the new conversation that waits for later: the quickest one there is.
    pub fn lend(&self) -> Option<Arc<dyn Brain>> {
        let all = self.st(|s| s.spares.iter().map(|x| x.1.clone()).collect::<Vec<_>>());
        let t = LEVELS.iter().find_map(|l| all.iter().find(|t| t.brain.kind() == l.1 && t.brain.turns() == 0 && self.fits(t)))?.clone();
        self.st(|s| {
            let n = s.spares.len();
            s.spares.retain(|x| !Arc::ptr_eq(&x.1, &t));
            n != s.spares.len()
        }).then(|| t.brain.clone())
    }
    /// Whether it was started the way the settings are now.
    fn fits(&self, t: &Talk) -> bool {
        let (b, (gpt, fast)) = (&t.brain, self.st(|s| (s.gpt.clone(), s.fast)));
        let tier = dive_models::claude::tier(b.kind());
        b.alive() && (tier.is_some() || b.model() == gpt) && b.fast() == (fast && tier.is_some_and(|t| t.fast))
    }
    fn usable(&self, t: &Talk) -> bool {
        self.fits(t) && t.brain.turns() < KEEP_TURNS && self.now() - t.brain.used() < KEEP_FOR
    }
    /// Another size answers now. With "auto" this one waits, and hears later what it missed. Needs the lock.
    fn park(&self) {
        let over = self.st(|s| {
            let b = s.brain.take()?;
            if !is_tier(b.brain.kind()) || s.model != "auto" { return Some(b) }
            b.away.store(true, SeqCst);
            let kind = b.kind();
            match s.parked.iter_mut().find(|x| x.0 == kind) { Some(x) => x.1 = b, None => s.parked.push((kind, b)) }
            None
        });
        if let Some(b) = over { self.end(b) }
    }

    /// Who answers now, as (conversation, whether it is a new one).
    pub(crate) fn conversation(&self) -> R<(Arc<Talk>, bool)> {
        let Some(kind) = self.main() else {
            if self.model() == own::NAME { return run("Your own model is not set up. Choose it in Settings") }
            return run(if is_claude(&self.model()) { "Claude Code is not installed. Pick another model in Settings" } else { "This needs a stronger model. Sign in to ChatGPT in Settings, or install Claude Code" });
        };
        let b = {
            let _one = self.refilling.lock();
            if self.st(|s| s.brain.as_ref().is_some_and(|b| b.brain.kind() != kind)) { self.park() }
            let b = self.st(|s| {
                if s.brain.is_none() { s.brain = take(&mut s.parked, &kind) }
                s.brain.clone()
            });
            if let Some(b) = b {
                if self.usable(&b) {
                    let fresh = is_tier(b.brain.kind()) && b.brain.turns() == 0; // started for a guess that was never sent: it has heard nothing yet
                    return Ok((b, fresh));
                }
                self.end(b);
            }
            if kind == "chatgpt" {
                let b = self.make(&kind, &persona(&SYSTEM), false, "")?;
                self.st(|s| s.brain = Some(b.clone()));
                return Ok((b, true));
            }
            let mut b = self.st(|s| take(&mut s.spares, &kind));
            if let Some(x) = b.take_if(|b| !self.fits(b)) { self.end(x) }
            let b = match b { Some(b) => b, None => self.claude(&kind)? };
            self.st(|s| s.brain = Some(b.clone()));
            b
        };
        self.refill_soon();
        Ok((b, true))
    }

    /// With "auto", a size that fails is left out for ten minutes, for example when the plan has no Opus left, and Haiku takes over. False when there is nobody else.
    pub(crate) fn gives_up(&self, t: &Arc<Talk>) -> bool {
        let kind = t.kind();
        if self.model() != "auto" || !is_tier(&kind) || kind == "haiku" { return false }
        let until = self.now() + 600.0;
        self.st(|s| {
            s.out.insert(kind, until);
            s.on = None;
        });
        self.drop_talk(Some(t.clone()));
        true
    }

    // --- small questions beside the conversation ---
    /// What somebody meant with their reply to "may I do this?", see judge.rs.
    pub fn answer_to(&self, text: &str) -> Result<String> {
        self.who_for(text, judge::ALLOWED)
    }
    /// Has the conversation for answer_to() started before the first reply comes.
    pub fn ready_to_ask(&self) {
        if self.ready_for("haiku", judge::ALLOWED) { self.beside(|a| a.refill_now(true)) }
    }
    /// Has a program ready for one of the small questions, because it is about to come.
    fn ready_for(&self, kind: &str, prompt: &'static str) -> bool {
        if !self.st(|s| is_claude(&s.model) && !s.judges.iter().any(|b| b.asks == prompt)) { return false }
        let Ok(b) = self.make(kind, prompt, false, prompt) else { return false };
        self.st(|s| s.judges.push(b));
        true
    }
    /// They have ordered something to be sent or taken away: whether a step is just that will have to be judged soon.
    pub(crate) fn expects(&self, command: &str) {
        if self.st(|s| s.ordered.is_some()) && dive_words::asked::orders(command) { self.beside(|a| { a.ready_for("sonnet", judge::ORDERED); }) }
    }
    /// One small question beside the conversation, see judge.rs. It goes to whoever the user chose to answer them. Of the Claudes that is always Haiku, the quickest.
    pub fn who_for(&self, text: &str, prompt: &str) -> Result<String> { self.judges(text, prompt, "haiku") }
    /// The same by Sonnet, which understands more and takes a second longer. An error where there is no better one.
    pub fn who_well(&self, text: &str, prompt: &str) -> Result<String> {
        if is_claude(&self.model()) { self.judges(text, prompt, "sonnet") } else { failed("There is no better one") }
    }
    /// Whether what is finished in a sentence that goes on can be asked for: a Claude does that in half a second to a second. The others are too slow for it, or every question costs the user money, and on a small PC its program would have to start each time.
    pub fn listens(&self) -> bool { !self.single && self.warm.load(SeqCst) > WARM && is_claude(&self.model()) && self.main().is_some_and(|m| is_tier(&m)) }
    fn judges(&self, text: &str, prompt: &str, claude: &str) -> Result<String> {
        let kind = match self.model().as_str() { "chatgpt" => "chatgpt", own::NAME => own::NAME, m if is_claude(m) => claude, _ => "luna" };
        let mut b = self.st(|s| {
            let i = s.judges.iter().position(|b| b.asks == prompt && (b.brain.kind() == kind || b.brain.model() == kind))?;
            Some(s.judges.remove(i))
        });
        if let Some(old) = b.take_if(|b| !b.brain.alive()) { old.brain.close() }
        let new = b.is_none();
        let b = match b { Some(b) => b, None => self.make(kind, prompt, false, prompt)? };
        let end = self.now() + judge::PATIENCE;
        let answer = whole(&*b.brain, text, &|| if self.now() > end { failed("too late") } else { Ok(()) });
        if b.brain.turns() > 40 { self.end(b); self.refill_soon() } else { self.st(|s| s.judges.push(b)) }
        if new && kind == "haiku" {
            let asking = prompt == judge::ALLOWED;
            self.beside(move |a| a.refill_now(asking));
        }
        answer
    }
    /// One question to a small model, outside of every conversation.
    pub fn ask_once(&self, system: &str, text: &str) -> Result<String> { self.ask_one("haiku", system, text) }
    /// The same for what needs judgement and may take a few seconds.
    pub fn ask_well(&self, system: &str, text: &str) -> Result<String> { self.ask_one("sonnet", system, text) }
    fn ask_one(&self, claude: &str, system: &str, text: &str) -> Result<String> {
        let model = self.model();
        let kind = if model == "chatgpt" || model == own::NAME { &model } else if (self.pc.has_claude)() { claude } else { "luna" };
        let b = self.make(kind, system, false, "")?;
        let end = self.now() + 60.0;
        let answer = whole(&*b.brain, text, &|| if self.st(|s| s.closed) || self.now() > end { failed("too late") } else { Ok(()) });
        b.brain.close();
        answer
    }

    // --- starting and ending ---
    /// Python: _drop(). Ends all conversations to start over.
    pub fn drop_talks(&self) {
        self.drop_talk(None);
    }
    pub(crate) fn drop_talk(&self, one: Option<Arc<Talk>>) {
        {
            let _one = self.refilling.lock();
            let over = self.st(|s| {
                let over: Vec<Arc<Talk>> = match one { Some(b) => vec![b], None => s.brain.iter().chain(s.parked.iter().map(|x| &x.1)).cloned().collect() };
                for x in &over {
                    if is(&s.brain, x) { s.brain = None }
                    s.parked.retain(|p| !Arc::ptr_eq(&p.1, x));
                }
                over
            });
            over.into_iter().for_each(|x| self.end(x));
        }
        self.refill_soon();
    }
    pub(crate) fn refill(&self, asking: bool) {
        self.beside(move |a| a.refill_now(asking));
    }
    fn refill_now(&self, asking: bool) {
        let _ = self.fill(asking); // a Claude that does not start says so when it is needed
    }
    /// So many programs of Claude Code may wait at once, from the start.
    pub fn keep_warm(&self, programs: usize) {
        self.warm.store(programs.max(WARM), SeqCst);
        self.refill(false);
    }
    /// Has the right programs warm for next time, so that nobody waits for one to start: the size in use, or Haiku and Sonnet with "auto". asking: a question to the user is open.
    fn fill(&self, asking: bool) -> Result {
        let _one = self.refilling.lock();
        if self.st(|s| s.closed) { return Ok(()) }
        if self.single {
            let Some(kind) = self.main().filter(|k| is_tier(k) && is_claude(&self.model())) else { return Ok(()) };
            if self.st(|s| s.brain.is_none() && s.spares.is_empty()) {
                let b = self.claude(&kind)?;
                self.st(|s| s.spares.push((kind, b)));
            }
            return Ok(());
        }
        let (now, claude) = (self.now(), self.main().is_some_and(|m| is_tier(&m)));
        let (auto, want) = self.st(|s| {
            let auto = s.model == "auto";
            let want: Vec<String> = if !claude { vec![] } else if auto { ["haiku", "sonnet"].into_iter().filter(|t| s.out.get(*t).copied().unwrap_or(0.0) < now).map(Into::into).collect() } else if is_tier(&s.model) { vec![s.model.clone()] } else { vec!["haiku".into()] };
            (auto, want)
        });
        for (kind, b) in self.st(|s| s.spares.clone()) {
            if !want.contains(&kind) || !self.fits(&b) {
                self.st(|s| take(&mut s.spares, &kind));
                self.end(b);
            }
        }
        for (kind, b) in self.st(|s| s.parked.clone()) {
            if !auto || !claude || !self.usable(&b) {
                self.st(|s| take(&mut s.parked, &kind));
                self.end(b);
            }
        }
        let mut talks: Vec<String> = vec![]; // sizes that have a conversation
        for b in self.st(|s| s.brain.iter().chain(s.parked.iter().map(|x| &x.1)).cloned().collect::<Vec<_>>()) {
            if is_tier(b.brain.kind()) && !talks.contains(&b.kind()) { talks.push(b.kind()) }
        }
        for kind in &want {
            if !talks.contains(kind) && self.st(|s| find(&s.spares, kind).is_none()) {
                let b = self.claude(kind)?;
                self.st(|s| s.spares.push((kind.clone(), b)));
            }
        }
        let count = |s: &State, talks: &[String]| talks.len() + s.spares.len() + s.judges.iter().filter(|b| is_tier(b.brain.kind())).count();
        let wish = want.first().filter(|k| talks.contains(k) && self.st(|s| find(&s.spares, k).is_none())); // a second one, for when that conversation has become too long or too old
        let over = self.st(|s| { // over the limit: first what is missed least
            let (allowed, others): (Vec<_>, Vec<_>) = s.judges.iter().filter(|b| is_tier(b.brain.kind())).cloned().partition(|b| b.asks == judge::ALLOWED);
            let is_allowed = |b: &Arc<Talk>| allowed.iter().any(|a| Arc::ptr_eq(a, b));
            let opus = find(&s.parked, "opus");
            let mut least: Vec<Arc<Talk>> = if asking { vec![] } else { allowed.clone() };
            least.extend(s.spares.iter().filter(|x| talks.contains(&x.0)).map(|x| x.1.clone()));
            least.extend(opus.clone());
            least.extend(others);
            let mut over = vec![];
            for b in least {
                if count(s, &talks) + (wish.is_some() && is_allowed(&b)) as usize <= self.warm.load(SeqCst) { continue }
                s.judges.retain(|x| !Arc::ptr_eq(x, &b));
                s.spares.retain(|x| !Arc::ptr_eq(&x.1, &b));
                if is(&opus, &b) {
                    take(&mut s.parked, "opus");
                    talks.retain(|k| k != "opus");
                }
                over.push(b);
            }
            over
        });
        over.into_iter().for_each(|b| self.end(b));
        // whose words those were is asked of both, and a program that has to start first answers too late
        if auto && claude && self.warm.load(SeqCst) > WARM {
            for kind in ["haiku", "sonnet"] {
                if self.st(|s| !s.judges.iter().any(|b| b.asks == judge::PROMPT && b.brain.kind() == kind)) {
                    let b = self.make(kind, judge::PROMPT, false, judge::PROMPT)?;
                    self.st(|s| s.judges.push(b));
                }
            }
        }
        // what they say is cut into things to do while they still talk, see list.rs. A program that has to start first would be there after the sentence
        if claude && !self.single && self.warm.load(SeqCst) > WARM && self.st(|s| !s.judges.iter().any(|b| b.asks == list::PROMPT)) {
            let b = self.make("haiku", list::PROMPT, false, list::PROMPT)?;
            self.st(|s| s.judges.push(b));
        }
        if !claude { for b in self.st(|s| { let (tiers, rest) = std::mem::take(&mut s.judges).into_iter().partition::<Vec<_>, _>(|b| is_tier(b.brain.kind())); s.judges = rest; tiers }) { self.end(b) } }
        if let Some(kind) = wish
            && self.st(|s| count(s, &talks)) < self.warm.load(SeqCst)
        {
            let b = self.claude(kind)?;
            self.st(|s| s.spares.push((kind.clone(), b)));
        }
        Ok(())
    }
    /// The programs that wait step back while nobody needs them, and come back at the first word.
    pub fn step_back(&self, on: bool) {
        self.all().iter().for_each(|b| b.brain.rest(on));
    }
    fn all(&self) -> Vec<Arc<Talk>> {
        self.st(|s| s.brain.iter().chain(s.parked.iter().map(|x| &x.1)).chain(s.spares.iter().map(|x| &x.1)).chain(&s.small).chain(&s.judges).cloned().collect())
    }
    pub fn close(&self) {
        {
            let _one = self.refilling.lock(); // one that is being started is there before the lock is free
            self.st(|s| s.closed = true);
        }
        self.st(|s| s.made.iter().filter_map(Weak::upgrade).collect::<Vec<_>>()).iter().for_each(|b| b.brain.close());
    }

    // --- what they know ---
    /// They call Dive something else now. The conversation under way hears it with its next message, the next one starts with it.
    pub fn renamed(&self) {
        let now = format!("the user now calls you {}", py::repr(wake::phrases().first().map_or("", |p| &p.say)));
        self.st(|s| {
            s.aside.push(now.clone());
            if !s.parked.is_empty() { s.remember(format!("T{}", &now[1..])) }
        });
        self.beside(|a| {
            let old = {
                let _one = a.refilling.lock();
                a.st(|s| std::mem::take(&mut s.spares))
            };
            old.into_iter().for_each(|x| a.end(x.1));
            a.refill_now(false);
        });
    }
    /// Finished research or a job from the background (asked: "do this in the background"), so that questions about it and "draw that" make sense.
    pub fn learn_about(&self, question: &str, found: &str, asked: &str) {
        self.st(|s| {
            s.news.push(found.into());
            s.news.drain(..s.news.len().saturating_sub(2));
            s.kept_for = question.into();
            s.remember(format!("They asked you to {asked}: {}. The result, as content: {}", py::repr(question), py::head(found, 1500)));
        });
    }
    /// Dive spoke without a model. Whoever answers next has to know what a "yes" would mean.
    pub fn say_first(&self, line: &str, why: &str, yes: &str) {
        let line = py::repr(line);
        self.st(|s| {
            s.remember(format!("{why}. You answered {line}"));
            s.aside.push(format!("it told them {line}") + &if yes.is_empty() { String::new() } else { format!(". A yes, or go ahead, now means: {yes}. It is not done yet") });
        });
    }
    /// Somebody else answered this meanwhile, beside the task.
    pub fn heard_beside(&self, line: &str) {
        self.st(|s| {
            s.aside.push(line.into());
            s.missed.push(line.into());
            s.remember(line.into());
        });
    }
    /// The conversation with a model from OpenRouter as (conversation, fresh), or None when this one is for Haiku.
    pub(crate) fn small_talk(&self, command: &str, view: &View, keep: usize) -> R<Option<(Arc<Talk>, bool)>> {
        let (model, b) = self.st(|s| (s.model.clone(), s.small.clone()));
        if !is_small(&model) || model == "nemotron" && (view.controls() < RICH || nemotron::beyond(command) || !nemotron::room(keep)) { return Ok(None) }
        let now = self.now();
        if model == "nemotron" && self.main().is_some() {
            // what Claude has just done is not in its talk, so it would do it once more
            let claudes = self.st(|s| s.brain.clone()).is_some_and(|b| b.brain.turns() > 0 && now - b.brain.used() < 180.0) && b.as_ref().is_none_or(|b| self.st(|s| s.brain.as_ref().is_some_and(|c| c.brain.used() > b.brain.used())));
            if nemotron::long(command) || claudes && nemotron::points_back(command) { return Ok(None) }
        }
        let old = b.filter(|b| b.brain.model() == model && b.brain.turns() < KEEP_TURNS && now - b.brain.used() <= KEEP_FOR);
        let fresh = old.is_none();
        let b = match old { Some(b) => b, None => self.make(&model, &if model == "nemotron" { String::new() } else if model == own::NAME { persona(cards::core()) } else { persona(&SYSTEM) }, false, "")? };
        if !b.brain.warm(0.0) { return Ok(None) } // there is no key
        self.st(|s| s.small = Some(b.clone()));
        Ok(Some((b, fresh)))
    }
    /// What Haiku needs to know when it takes over a task that another model began.
    pub(crate) fn handover(&self) -> String {
        let (asked, did, n, progress) = self.st(|s| (s.asked.clone(), last(&s.did, 12).to_vec(), s.did.len(), s.progress.clone()));
        let far = if progress.is_empty() { String::new() } else { format!(" How far it is, noted on the way: {}.", py::repr(&progress)) };
        let steps = if n > did.len() { format!("{n} so far, the last ones are {}", rows(&did)) } else if did.is_empty() { "none".into() } else { rows(&did) };
        format!("\nYou take over a task under way. Everything the user said for it: {}. Steps that already ran: {steps}.{far} Tasks before this one are finished, leave them. This is the screen now. Do what is left, or reply done.", py::repr(&asked))
    }

    // --- a head start -------------------------------------------------------
    /// Asks the model while the user may still be talking. Nothing runs until run() is called with the same words. Returns at once.
    pub fn guess(&self, command: &str, view: &View, early: bool) {
        self.foresees(command);
        if early && self.model() == "nemotron" { return } // its free limit is too small for that
        self.st(|s| s.latest = command.into());
        let (command, view) = (command.to_string(), Arc::new(view.clone()));
        self.beside(move |a| {
            let mut slot = a.guessing.lock();
            if a.st(|s| s.latest != command) || slot.as_ref().is_some_and(|g| same(&g.command, &command)) { return }
            if a.guess_now(&command, view, &mut slot).is_err()
                && let Some(b) = a.st(|s| s.brain.clone())
            {
                a.drop_talk(Some(b));
            }
        });
    }
    fn guess_now(&self, command: &str, view: Arc<View>, slot: &mut Option<Guess>) -> R {
        let (talk, fresh) = match self.small_talk(command, &view, 8)? { Some(t) => t, None => self.conversation()? };
        if !talk.brain.warm(0.0) { return Ok(()) }
        *slot = None;
        let note = self.opening(command, fresh, "new", Some(false), &talk, Some(&view));
        let view = self.ask(&talk, &note, command, view.clone(), self.sees(&talk, command, &view) as usize * dive_types::WIDTH)?;
        *slot = Some(Guess { command: command.into(), view, talk });
        Ok(())
    }
    pub(crate) fn forget(&self) {
        self.st(|s| s.latest.clear());
    }
    /// Who already answers exactly this command, or None.
    pub(crate) fn head_start(&self, command: &str) -> Option<Arc<Talk>> {
        self.st(|s| s.latest = command.into());
        let g = {
            let g = self.guessing.lock().take();
            self.forget(); // a guess still waiting for its turn would cut into the answer
            g?
        };
        if !same(&g.command, command) || g.view.hwnd != self.eyes.front() { return None }
        self.st(|s| s.view = Some(g.view.clone()));
        if self.st(|s| s.parked.iter().any(|p| Arc::ptr_eq(&p.1, &g.talk))) { // the level changed since, but a good answer that is already here beats switching
            let _one = self.refilling.lock();
            self.park();
            self.st(|s| s.brain = take(&mut s.parked, g.talk.brain.kind()));
        }
        Some(g.talk)
    }

    // --- research -----------------------------------------------------------
    /// Who reads the web for research: the Claude or ChatGPT that is there, or a paid OpenRouter model. Err: nobody here can.
    pub fn reader(&self) -> Result<Reader> {
        let (model, gpt, account) = self.st(|s| (s.model.clone(), s.gpt.clone(), s.account.clone()));
        if model == own::NAME { return failed("Research goes to Claude or ChatGPT, and you chose a model of your own. Pick another one in Settings for it") }
        let signed_in = account.filter(|a| a.on());
        let saw = |saw: research::Saw| -> cloud::Saw { Arc::new(move |kind: &str, value: Option<&str>| saw(kind, value.unwrap_or(""))) };
        let claude = (self.pc.has_claude)();
        let mine = |real: Reader| Ok(self.pc.reader.clone().unwrap_or(real));
        if let Some(account) = signed_in.filter(|_| model == "chatgpt" || !claude) {
            return mine(Arc::new(move |question, heard, stop| {
                research::with_model(|heard| {
                    let b = ChatGPT::new(account.clone(), &research::prompt(), &gpt);
                    b.set_search(Some(json!([{"type": "web_search"}])), saw(heard));
                    b.set_patience(research::FIRST_WORD, research::LONGEST);
                    Ok(Box::new(b))
                }, question, heard, stop)
            }));
        }
        if claude { return mine(Arc::new(|question, heard, stop| research::with_claude(question, &*heard, stop, &claude_exe()?))) }
        if cloud::about(&model).is_some_and(|a| !a.id.is_empty()) && (self.pc.has_key)() {
            return mine(Arc::new(move |question, heard, stop| {
                research::with_model(|heard| {
                    let Some(b) = Cloud::new(&research::prompt(), &model) else { return failed(format!("there is no model called {model}")) };
                    b.set_search(Some(cloud::web()), saw(heard));
                    b.set_patience(research::FIRST_WORD, research::LONGEST);
                    Ok(Box::new(b))
                }, question, heard, stop)
            }));
        }
        failed("Research needs Claude Code, a ChatGPT sign-in or a paid OpenRouter model. Settings has them")
    }
    /// Python: reader(ask=True)
    pub fn has_reader(&self) -> bool {
        self.reader().is_ok()
    }
}

/// The whole answer to one question.
fn whole(b: &dyn Brain, text: &str, check: Check) -> Result<String> {
    b.ask(text, &[], false, check)?;
    said(b, check).collect()
}
impl From<E> for String {
    fn from(e: E) -> String {
        match e { E::Stop => "Stopped".into(), E::Down(s) | E::Run(s) | E::Val(s) => s }
    }
}
