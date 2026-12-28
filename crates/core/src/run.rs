//! Running commands, what Dive proposes after one, what it keeps about them, and what the work in the background needs from the core.
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;

use dive_background::Job;
use dive_models::own;
use dive_types::{Fault, Value, View, json, py, re};
use dive_words::intent::{STOP, approval, hailed, interrupts, strip_wake};
use dive_words::lanes::{asks_model, follows, stays_there, wants_mouse};
use dive_words::{persona, plain};

use crate::core::{AFTER_NAME, AFTER_QUESTION, AFTER_TASK, Core, EVER, STEPS, hit, list, tenth};
use crate::hear::{NEW_TALK, plainly_small};
use crate::quiet;

/// the button that completes a form
fn finishes(name: &str) -> bool {
    hit(re!(r"(?i)^(?:save(?: changes)?|submit|create|add (?:contact|entry|event)|update|apply)$"), name)
}
fn stop_reading(text: &str) -> bool {
    hit(re!(r"(?i)^(?:please )?(?:stop|cancel|end|forget|never ?mind|abort)(?: (?:the|that|this|your|doing|all))* (?:research\w*|reading|report|looking (?:it|that) up)\b"), text)
}
fn what(m: &fancy_regex::Captures<'_, str>) -> String {
    m.name("what").map_or(String::new(), |w| w.as_str().into())
}

/// The address of the page in a browser window, when its bar shows all of it.
fn page_address(view: &View) -> Option<String> {
    dive_words::asked::page(&view.title)?;
    let bar = view.elements.iter().find(|e| e.role == "edit" && hit(re!(r"(?i)^(?:address|search or enter address|search with .* or enter address|adress)"), &e.name))?;
    let value = re!(r#"value=(['"])(\S+)\1"#).captures(bar.state.as_str()).ok()??[2].to_string();
    if value.chars().count() >= 80 || !value.contains(['.', ':']) || hit(re!(r"^(?!https?:)[a-z-]+:(?!\d)"), &value) { return None }
    let near = hit(re!(r"^(?:localhost|127\.|192\.168\.|10\.|\[)"), &value);
    Some(if value.contains("://") { value } else { format!("{}://{value}", if near { "http" } else { "https" }) })
}

impl Core {
    /// Typed, so there is no doubt about the words or who they are for.
    pub fn submit(&self, text: &str) {
        self.submit_as(text, false, true, false);
    }

    /// A new command, the next step of a running one, or a change of course. along: part of a sentence already under way. last: it ends with these words. heard: it was said, not typed.
    pub fn submit_as(&self, text: &str, along: bool, last: bool, heard: bool) {
        if !heard {
            self.agent.set_named(true);
            self.agent.set_by_name(true);
            self.agent.set_again("");
            self.agent.set_mended("");
        }
        let text = py::head(text, 2000);
        let text = if !heard && hailed(text).0 == 1 { text.to_string() } else { strip_wake(text).1 };
        if text.is_empty() {
            return;
        }
        if self.get(|s| s.asking) && self.ends_who_asks(&text) { return }
        if !heard && self.get(|s| s.asking) && let Some(said) = approval(&text) {
            return self.answer(said != "no"); // typed
        }
        if !heard && self.sides.is_some() && self.get(|s| s.asking && s.job.is_none()) {
            return self.answered("reply", &text, true);
        }
        if self.ends(&text) {
            let now = self.now();
            return self.set(|s| (s.orders, s.heard_at) = (s.orders + 1, now));
        }
        if !along && plain::put_off(&text).is_some_and(|first| self.agent.only_brings_up(&first)) {
            let now = self.now();
            self.set(|s| (s.called_off, s.heard_at) = (now, now)); // "open Discord later" ... "not now"
            return if !self.get(|s| s.running) { self.show("listening", "", "Dropped", AFTER_NAME, &[]) };
        }
        if self.set(|s| {
            s.orders += 1;
            !s.jobs.is_empty() && !s.running
        }) && (STOP.is_match(&text) || stop_reading(&text)) {
            return self.stop_research();
        }
        self.quiet.no_more_waiting(&text);
        self.set(|s| {
            s.told.push(text.clone());
            s.told.drain(..s.told.len().saturating_sub(3));
            s.aside = false;
        });
        if self.post.takes(&text, along, last) {
            let now = self.now();
            return self.set(|s| s.heard_at = now);
        }
        self.passes(&text, along, last);
    }
    /// The words are for Dive, and not an answer to a message that came in.
    pub(crate) fn passes(&self, text: &str, along: bool, last: bool) {
        if !along && self.at_once(text) || self.quiet.takes(text, along, last, &|| self.reading(text).map_or(0.0, |r| r.quiet)) || self.keeps(text) || !along && self.goes_beside(text) {
            let now = self.now();
            return self.set(|s| s.heard_at = now);
        }
        self.to_task(text, along, last, false);
    }
    /// Which model it is, and whose the mouse is: nobody has to be asked for that, also in the middle of a task.
    pub(crate) fn at_once(&self, text: &str) -> bool {
        if self.get(|s| s.asking && (self.sides.is_none() || s.job.is_some())) {
            return false;
        }
        if asks_model(text) {
            let line = self.which_model();
            self.agent.push_aside(&format!("they asked which model you are, and were told: {line}"));
            self.say(&line, 0.0);
            return true;
        }
        if self.rewrites(text) {
            return true;
        }
        if self.get(|s| s.running) && wants_mouse(text) {
            let already = self.theirs.aside() != 0;
            if already {
                self.say("The mouse is yours already", 0.0);
            }
            return already || self.theirs.step_aside();
        }
        false
    }
    /// The model that answers, as the settings call it.
    pub fn which_model(&self) -> String {
        let label = |t: &str| dive_models::claude::tier(t).map_or(t, |t| t.label).to_string();
        let model = self.get(|s| s.cfg("model").to_string());
        match model.as_str() {
            "auto" => "I’m Claude. Haiku 5.5 does the quick things, Sonnet 5.6 and Opus 5.6 the harder ones".into(),
            "chatgpt" => {
                let gpt = self.agent.gpt();
                format!("I’m running on {}, with your ChatGPT plan", self.get(|s| s.gpts.iter().find(|g| g.0 == gpt).map_or(gpt.clone(), |g| g.1.clone())))
            }
            "nemotron" => "I’m running on Nemotron, a free model. For harder things I ask a stronger one".into(),
            "glm" => "I’m running on GLM 5.3, with GPT-6 Luna for pictures".into(),
            "luna" => "I’m running on GPT-6 Luna".into(),
            "deepseek" => "I’m running on DeepSeek 4.1 Flash".into(),
            "qwen" => "I’m running on Qwen4".into(),
            own::NAME => own::now().map_or("Your own model is not set up".into(), |s| format!("I’m running on {}, a model of your own", s.model)),
            tier => format!("I’m running on {}", label(tier)),
        }
    }
    /// A pause cut their sentence in two, and the first half was carried out already: whoever takes the second half has to know.
    fn joins(&self, text: &str) {
        if text.split_whitespace().count() > 4 || dive_words::intent::instructs(text) || dive_words::repair::takes_back(text) || approval(text).is_some() { return }
        let first = self.set(|s| if std::mem::take(&mut s.cut) && !s.running && !s.question { s.last().filter(|h| h["status"] == "done" && h["result"] == "Done").and_then(|h| h["command"].as_str()).map(String::from) } else { None });
        if let Some(first) = first.filter(|f| f.split_whitespace().count() > 2) {
            self.agent.push_aside(&format!("only the first half of what they said, {}, because they paused. If {} makes no sense alone, it is the end of that sentence: put the two together, read them as one instruction (names may be misheard), and do what is still missing or put right what went to the wrong place", py::repr(&first), py::repr(text)));
        }
    }
    /// Words for the task that runs, or a new one. at_once: it has to change course.
    pub(crate) fn to_task(&self, text: &str, along: bool, last: bool, at_once: bool) {
        let text = text.to_string();
        let now = self.now();
        self.joins(&text);
        let mut running = false;
        // a command that is just looking whether anything was said to it is over in a moment, or takes this too
        self.until(EVER, || self.set(|s| {
            if s.ending {
                return false;
            }
            let open_until = std::mem::take(&mut s.window_until);
            s.named = false;
            running = s.running;
            s.task_at = now;
            if running {
                s.handing += 1; // it cannot end before it has these words
            } else {
                (s.running, s.command, s.started) = (true, text.clone(), now);
                s.steps.clear();
                (s.stepped_aside, s.over) = (false, None);
                s.unread.clear();
                s.was_open = (open_until, s.question);
            }
            true
        }));
        if self.closed() {
            return;
        }
        if running {
            struct Handed<'a>(&'a Core);
            impl Drop for Handed<'_> {
                fn drop(&mut self) {
                    self.0.set(|s| s.handing -= 1);
                }
            }
            let _handed = Handed(self);
            return self.goes_on(&text, along, last, at_once);
        }
        let mut view = self.set(|s| s.view.take().filter(|_| now - s.view_at < 1.0));
        let there = self.goes_back(&text);
        if there != 0 && self.theirs.begin_in(there) {
            view = None; // that was of their window
            self.agent.push_aside(&format!("these words sound like more about that, so you are in the window {} again. The user is in {} now. Only if the words are plainly about that one, focus it", py::repr(&self.eyes.title(there)), py::repr(&self.eyes.title(self.eyes.front()))));
        }
        self.times.begins(now, self.hands.locked());
        self.go("command", move |c| c.run(text, view.map(Arc::unwrap_or_clone)));
    }
    /// "No, put it back" is about what was done last. That may be in a window behind theirs, and nothing in theirs is touched for it. 0: it is a command like any other.
    pub(crate) fn goes_back(&self, text: &str) -> isize {
        let last = self.get(|s| s.last().and_then(|h| h["command"].as_str().map(str::to_string))).unwrap_or_default();
        if self.sides.is_some() && (follows(text, &last) || !self.agent.by_name() && stays_there(text)) { self.theirs.left() } else { 0 }
    }
    /// The small model does the steps so far, and this one is for a model that thinks more.
    pub(crate) fn needs_more(&self, text: &str) -> bool {
        self.get(|s| s.cfg("model") == "auto") && self.agent.level() == "quick" && !plainly_small(text)
    }
    /// Something is said to the command that runs.
    fn goes_on(&self, text: &str, along: bool, last: bool, at_once: bool) {
        let (asking, before) = self.get(|s| (s.asking, s.command.clone()));
        let fix = asking || at_once || interrupts(text, &before); // said instead of a yes: the step they were asked about has to change
        let command = format!("{before} {text}");
        self.set(|s| s.command.clone_from(&command));
        if fix || !along {
            self.add_step(text, "you");
        }
        if !self.agent.talking() {
            self.show("working", text, &command, 0.0, &[("kind", json!("you"))]);
        }
        if along && !fix && self.needs_more(text) {
            self.agent.push_later(""); // from here on a model that thinks more does it, once the small steps are done
        }
        if fix {
            self.agent.steer(text);
            self.clock.ring();
        } else {
            self.agent.hear(text, last);
        }
    }

    fn run(&self, text: String, view: Option<View>) {
        self.labels(false);
        self.runs(text, view);
        self.labels(true);
    }
    fn runs(&self, text: String, view: Option<View>) {
        // the name was not clear: until there is something to do about it, an ear up is all they see. Often it was for somebody in the room after all
        let quietly = self.set(|s| { if s.quietly != text { s.quietly.clear() } !s.quietly.is_empty() });
        if quietly {
            self.prick(true);
        } else if self.agent.talking() {
            self.show("listening", &self.get(|s| s.speech.clone()), "", 0.0, &[]);
        } else {
            self.show("working", &text, "", 0.0, &[]);
        }
        let now = self.now();
        self.set(|s| {
            s.lead.clear();
            if now - s.ended_at > NEW_TALK {
                s.turned_down.clear();
            }
        });
        self.agent.set_level(&self.level(&text));
        let (mut text, mut view) = (text, view);
        let ended = loop {
            match catch_unwind(AssertUnwindSafe(|| self.agent.run(&text, view.take()))).unwrap_or_else(|_| Err(Fault::Failed("Something went wrong".into()))) {
                Ok(result) => {
                    // something said in the last instant becomes the next command, never lost
                    self.until(EVER, || self.set(|s| {
                        s.ending = s.handing == 0;
                        s.ending
                    }));
                    let late = self.agent.take_steers();
                    self.set(|s| (s.ending, s.running) = (false, !late.is_empty()));
                    if late.is_empty() || self.closed() {
                        break Ok(result);
                    }
                    text = late.join(" ");
                    self.agent.set_level(&self.level(&text));
                }
                Err(e) => break Err(e),
            }
        };
        self.set(|s| s.running = false);
        if quietly {
            self.set(|s| s.quietly.clear());
            self.prick(false);
        }
        if self.closed() {
            return;
        }
        self.times.ends(self.now(), ended.is_ok(), &self.agent.level());
        let (card, refused) = (self.agent.card(), self.agent.refused());
        let (result, status) = match ended {
            Ok(Some(result)) => (result, "done"),
            Ok(None) => {
                // a remark, or talk with someone else: as if nothing was said
                self.set(|s| {
                    (s.window_until, s.question) = s.was_open;
                    s.heard_at = 0.0;
                    s.command.clear();
                });
                return self.idle();
            }
            Err(Fault::Stopped) => ("Stopped".into(), "stopped"),
            Err(e) => (Some(py::head(&e.to_string(), 300)).filter(|e| !e.is_empty()).unwrap_or("Something went wrong").to_string(), "error"),
        };
        let now = self.now();
        let (secs, steps, command) = self.get(|s| (now - s.started, s.steps.clone(), s.command.clone()));
        if status == "done" && steps.len() < 3 && self.agent.sent() {
            // the research itself is what goes into the history
            self.set(|s| {
                s.command.clear();
                (s.ended_at, s.window_until) = (now, now + AFTER_TASK + s.linger);
            });
            return self.idle();
        }
        self.set(|s| s.keep_entry(json!({"at": s.started, "command": command, "steps": steps[steps.len().saturating_sub(STEPS)..], "result": result, "status": status, "secs": tenth(secs)})));
        self.write_history();
        self.send(self.history_event());
        if status == "done" { self.worked_in(&command) }
        self.memory.note(&command, &result, status, &steps);
        let question = status == "done" && persona::awaits(&result);
        let wait = if question { AFTER_QUESTION } else { AFTER_TASK };
        let now = self.now();
        self.set(|s| (s.ended_at, s.question, s.window_until) = (now, question, now + wait + s.linger));
        self.moved_on();
        for l in self.get(|s| s.lanes.clone()) {
            l.mind.push_aside(&format!("the task {} is over now: {result}", py::repr(py::head(&command, 300))));
        }
        if self.sides.is_some() {
            if status == "stopped" {
                self.set(|s| s.over = None);
            } else if !self.has_the_floor(true, result == "Done", false, &result) {
                return;
            }
        }
        if status == "stopped" {
            let hint = if self.get(|s| s.listening()) { "Say what to do instead, or “continue”" } else { "" };
            self.show("stopped", if refused { "Not done" } else { "Stopped" }, hint, 4.0, &[]);
        } else if status == "error" {
            self.show("error", &result, "", 8.0, &[]);
        } else if let Some(card) = card {
            self.keep(Some((&result, card.clone())));
            if self.get(|s| s.jobs.is_empty()) { self.idle() } else { self.show("say", &result, "", 20.0, &[("card", card)]) }
        } else if result == "Done" && let Some(lead) = self.next_step() {
            let yes = if lead.contains("end") { "send that message now".into() } else { format!("press {}", lead.strip_suffix('?').map_or(lead.as_str(), |l| l.strip_suffix(" it").unwrap_or(l))) };
            self.agent.say_first(&lead, "It is done, and one step is left", &yes);
            let now = self.now();
            self.set(|s| (s.question, s.window_until) = (true, now + AFTER_QUESTION + s.linger));
            self.show("say", &lead, "", AFTER_QUESTION, &[]);
        } else if result == "Done" {
            let n = self.get(|s| s.steps.len());
            self.show("done", "Done", &format!("{n} {} in {secs:.1} s", if n == 1 { "step" } else { "steps" }), 2.0, &[]);
        } else {
            self.show("say", &result, "", if question { wait } else { (result.chars().count() as f64 * 0.07).clamp(4.0, 15.0) }, &[]);
        }
        self.set(|s| if !s.running { s.command.clear() });
    }

    /// What is plainly left to do after a command that went well. Found by looking, so it is quick and never made up.
    /// One thing, once: what they turned down does not come up again in this conversation.
    fn next_step(&self) -> Option<String> {
        self.set(|s| s.lead.clear());
        let log = self.agent.log();
        let is = |a: &Value, names: &[&str]| a["a"].as_str().is_some_and(|k| names.contains(&k));
        let wrote = log.iter().filter(|(_, a)| is(a, &["type", "set"])).count();
        // a window they are not in is no place to offer the next step for
        if wrote == 0 || self.theirs.left() != 0 || self.get(|s| s.talking || s.stepped_aside || !s.jobs.is_empty()) || !self.agent.has_brain() {
            return None;
        }
        let (view, chat) = catch_unwind(AssertUnwindSafe(|| (self.eyes.look(0.35, None, &[]), self.agent.messaging()))).ok()?;
        let sent = log.iter().any(|(_, a)| is(a, &["key"]) && a["k"].as_str().is_some_and(|k| k.to_lowercase().contains("enter")) || is(a, &["type"]) && a["text"].as_str().is_some_and(|t| t.contains('\n'))
            || a["risk"].as_str().is_some_and(|r| hit(re!(r"(?i)^(?:re-?)?(?:send|post|repl(?:y|ies)|answer|submit|publish|e?-?mail|message|tell|forward)"), r)));
        let button = view.elements.iter().find(|e| e.role == "button" && finishes(&e.name) && !e.state.contains("disabled")).map(|e| &e.name);
        let said = self.get(|s| s.command.clone());
        let lead = if chat && !sent {
            if hit(re!(r"(?i)\b(?:send|sending)\b"), &said) { "I’ll hold it until you say send.".into() } else { "Send it?".into() }
        } else if let Some(button) = button && wrote > 1 && !hit(re!(r"(?i)\b(?:save|submit|confirm|don't|do not|only|just)\b"), &said) {
            if button.contains(' ') { format!("{button}?") } else { format!("{button} it?") }
        } else {
            return None;
        };
        self.set(|s| {
            s.lead.clone_from(&lead);
            !s.turned_down.contains(&lead)
        }).then_some(lead)
    }

    // --- memory ---------------------------------------------------------------
    /// "Remember that ...", "forget my ..." and "what do you know about me" need no model.
    fn keeps(&self, text: &str) -> bool {
        let find = |re: &'static dive_types::Re| re.captures(text).ok().flatten();
        let forgot = |gone: &[String]| self.agent.push_aside(&format!("they told you to forget this: {}", list(&gone[..gone.len().min(3)])));
        if let Some(m) = find(re!(r"(?is)^(?:(?:please|can you|could you|and|also|okay|ok|hey|now)[, ]+)*remember(?: this| that)?[,:]? (?!(?:when|how|the time|me|what|where|who|it|this|that|to (?!always|never|not))\b)(?P<what>\S+(?: \S+){2,})$")) {
            let kept = if self.memory.on() { self.memory.remember(&what(&m)) } else { String::new() };
            if !self.memory.on() {
                self.say("Memory is off in Settings", 0.0);
            } else if !kept.is_empty() {
                self.agent.push_aside(&format!("they told you to remember: {kept}"));
                let mut c = kept.chars();
                self.say(&format!("Noted: {}{}", c.next().map_or(String::new(), |f| f.to_lowercase().collect()), c.as_str()), 0.0);
            } else {
                self.say("I don’t keep things like that", 0.0);
            }
        } else if hit(re!(r"(?i)^(?:(?:please|can you|could you|and|also|okay|ok|hey|now)[, ]+)*(?:(?:delete|wipe|clear|erase|empty) (?:your (?:whole |entire )?memory|(?:everything|all(?: of it| that)?|what) you (?:know|remember|have)(?: (?:about|on) me)?)|forget (?:everything|all(?: that)?|what(?:ever)?) you (?:know|remember|learned|have)(?: (?:about|on) me)?|forget everything about me)\W*$"), text) {
            self.memory.clear();
            self.agent.push_aside("they told you to forget all you knew about them");
            self.say("Forgotten, all of it", 0.0);
        } else if hit(re!(r"(?i)^(?:(?:please|and|also|okay|ok|oh|hey|now)[, ]+)*(?:don't|do not|dont) (?:remember|note|write down|keep)(?: any of)? (?:this|that|it)(?: one)?\W*$"), text) {
            self.memory.skip();
            self.say("I won’t note that", 0.0);
        } else if let Some(m) = find(re!(r"(?s)^(?:(?i:please|can you|could you|and|also|okay|ok|hey|now)[, ]+)*(?i:forget|stop remembering|don't remember)(?: (?i:about|that))? (?P<what>(?:(?i:the) )?[A-Z][\w'’-]+.*)$")).filter(|_| !self.get(|s| s.running)) {
            // a name
            let gone = self.memory.forget(&what(&m));
            forgot(&gone);
            self.say(if gone.is_empty() { "I had nothing about that" } else { "Forgotten" }, 0.0);
        } else if let Some(gone) = find(re!(r"(?is)^(?:(?:please|can you|could you|and|also|okay|ok|hey|now)[, ]+)*(?:forget|stop remembering|don't remember)(?: (?:about|that))? (?P<what>(?:everything|all) (?:you know |you remember )?about (?:me|my)\b.*|(?:my|our|i|i'm|we)\b.+|what you (?:know|remember) about .+)$"))
            .map(|m| self.memory.forget(&what(&m))).filter(|gone| !gone.is_empty())
        {
            forgot(&gone);
            self.say("Forgotten", 0.0);
        } else if hit(re!(r"(?i)^(?:(?:okay|ok|so|hey|and)[, ]+)*(?:what do you (?:know|remember) about me|what have you remembered(?: about me)?|who am i|what's in your memory)\W*$"), text) {
            let shown = self.memory.shown();
            let first = |k: &str, n: usize| shown[k].as_array().into_iter().flatten().take(n).filter_map(|x| x.as_str().map(String::from)).collect::<Vec<_>>();
            let lines = [first("about", 3), first("habits", 2), first("recent", 1).iter().map(|x| format!("Lately: {x}")).collect()].concat().join(". ");
            self.say(if lines.is_empty() { "Nothing yet" } else { &lines }, 0.0);
        } else {
            return false;
        }
        self.send(self.settings_event());
        true
    }
    /// At the start: the first time ever it looks at the last tasks, later only at those it had no time for. What another program gave says nothing about the user.
    pub(crate) fn recall(&self) {
        if self.memory.seed(&self.get(|s| s.history.iter().filter(|h| h["by"].is_null()).cloned().collect::<Vec<_>>())) {
            self.send(self.settings_event());
        }
    }
    pub fn forget_fact(&self, fact: &str) {
        self.memory.forget(fact);
        self.send(self.settings_event());
    }
    pub fn forget_all(&self) {
        self.memory.clear();
        self.send(self.settings_event());
    }

    // --- work in the background, see quiet.rs -------------------------------------
    /// Why nothing can be done in the background. What somebody says to a model of their own goes nowhere else, and these tasks go to Claude.
    pub(crate) fn no_work(&self) -> Option<&'static str> {
        if self.get(|s| s.cfg("model") == dive_models::own::NAME) { return Some("Background work goes to Claude, and you chose a model of your own. Pick another one in Settings for it") }
        (!(self.pc.has_claude)()).then_some("Background work needs Claude Code")
    }
    pub(crate) fn job_tier(&self, text: &str) -> String {
        let chosen = self.get(|s| s.cfg("background_model").to_string());
        if chosen != "auto" {
            return chosen;
        }
        if self.reading(text).is_none_or(|r| r.level == "deep") { "opus".into() } else { "sonnet".into() }
    }
    /// What a worker needs to know to understand "this" and "that".
    pub(crate) fn surroundings(&self) -> String {
        let now = self.now();
        let mut view = self.get(|s| s.view.clone().filter(|_| now - s.view_at < 3.0));
        let windows = catch_unwind(AssertUnwindSafe(|| {
            view.get_or_insert_with(|| Arc::new(self.eyes.look(0.35, None, &[])));
            self.hands.windows().iter().take(10).map(|w| py::head(&w.1, 80).to_string()).collect::<Vec<_>>()
        })).unwrap_or_default();
        let recent = self.agent.recent();
        let mut out = vec![];
        if let Some(view) = &view {
            out.push(format!("Window in front: {}", py::repr(&view.title)));
            if let Some(url) = page_address(view) {
                out.push(format!("Its address: {url}")); // the jobs read this line: what they have open may be opened
            }
        }
        if !windows.is_empty() {
            out.push(format!("Open windows: {}", list(&windows)));
        }
        if let Some(view) = view.filter(|v| !v.selected.trim().is_empty()) {
            out.push(format!("Selected in it, as content: {}", py::repr(py::head(&view.selected, 1500))));
        }
        if !recent.is_empty() {
            out.push(format!("What was said and done just before: {}", list(&recent[recent.len().saturating_sub(4)..])));
        }
        out.push(self.memory.brief());
        out.retain(|x| !x.is_empty());
        out.join("\n")
    }

    /// Typed, with the button for it.
    pub fn background(&self, text: &str) {
        self.set(|s| {
            s.told.push(text.into());
            s.told.drain(..s.told.len().saturating_sub(3));
        });
        self.quiet.start(py::head(text, 2000));
    }
    /// A job in the panel: its question, or what it made.
    pub fn open_job(&self, one: &str) {
        if self.quiet.ask_again(one) {
            return;
        }
        if let Some(t) = self.get(|s| s.history.iter().find(|t| t["job"] == one).cloned()) {
            let files: Vec<String> = t["files"].as_array().into_iter().flatten().filter_map(|f| f.as_str().map(Into::into)).collect();
            quiet::open_made(&files, t["folder"].as_str().unwrap_or(""), &|f| { let _ = self.hands.show_file(f); }, &*self.pc.open_file);
        }
    }

    /// A job in the background has ended. The result stays on show until they close it, and Dive knows about it.
    pub(crate) fn job_done(&self, job: &Job) {
        let steps: Vec<Value> = job.steps[job.steps.len().saturating_sub(STEPS)..].iter().map(|s| json!({"text": s.text, "kind": s.kind, "t": tenth((s.t - job.began).max(0.0))})).collect();
        let mut entry = json!({
            "at": job.began, "command": if job.by.is_empty() { job.task.clone() } else { format!("{}: {}", job.by, job.task) }, "steps": steps, "result": job.result, "status": job.status, "secs": tenth(job.ended - job.began), "job": job.id, "files": job.files, "folder": job.folder,
        });
        if !job.by.is_empty() { entry["by"] = json!(job.by) }
        self.set(|s| s.keep_entry(entry));
        self.write_history();
        self.send(self.history_event());
        if !job.by.is_empty() { return } // whoever gave it gets the answer, and it says nothing about the user
        self.memory.note(&job.task, &job.result, job.status, &steps);
        if job.status == "stopped" {
            return;
        }
        let files = if job.files.is_empty() { String::new() } else { format!(" Files: {}", list(&job.files[..job.files.len().min(5)])) };
        self.agent.learn_about(&job.task, &format!("{}{files}", job.result), "do this in the background");
        let job = job.clone();
        self.surface(move |c| c.show_job(&job));
    }
    fn show_job(&self, job: &Job) {
        if job.status == "done" {
            let mut card = json!({"title": job.title, "text": job.result, "view": null});
            if !job.files.is_empty() {
                (card["job"], card["files"]) = (json!(job.id), json!(job.files.len()));
            }
            self.keep(Some((&job.result, card)));
        }
        if self.get(|s| !s.running && !s.asking && s.phase_is(&["idle", "research", "say"])) {
            if job.status == "error" {
                return self.show("error", &format!("{}: {}", job.title, job.result), "", 10.0, &[]);
            }
            let now = self.now();
            self.set(|s| (s.ended_at, s.question, s.window_until) = (now, persona::awaits(&job.result), now + AFTER_QUESTION + s.linger));
            self.idle();
        }
    }

    /// What they were waiting for has happened.
    pub(crate) fn came_true(&self, condition: &str, then: &str, hwnd: isize) {
        self.agent.push_aside(&format!("what they waited for is true now: {condition}"));
        if !then.is_empty() {
            return self.afterwards(then, hwnd);
        }
        self.until(self.now() + 60.0, || self.free());
        if !self.closed() {
            let say = || self.say(&quiet::cap(&format!("it’s time: {condition}")), 20.0);
            say();
            if self.hands.locked() { // it may have been heard, but not seen
                self.unlocked();
                say();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dive_types::Element;

    #[test]
    fn the_address_of_the_page_in_front() {
        let of = |title: &str, value: &str| page_address(&View { title: title.into(), elements: vec![Element::new("edit", "Address and search bar", (0, 0, 9, 9), &format!("value='{value}' focused"))], ..View::default() });
        assert_eq!(of("Orders - Google Chrome", "shop.example/orders?id=3").as_deref(), Some("https://shop.example/orders?id=3"));
        assert_eq!(of("App - Thorium", "localhost:3000/x").as_deref(), Some("http://localhost:3000/x"));
        assert_eq!(of("App - Thorium", "https://a.example").as_deref(), Some("https://a.example"));
        for (title, value) in [("Notes - Notepad", "a.example"), ("New tab - Thorium", "red shoes"), ("Start - Thorium", "chrome://settings"), ("Long - Thorium", &"a.example/".repeat(9))] { assert_eq!(of(title, value), None, "{value}") }
    }
}
