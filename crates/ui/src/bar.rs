//! What the bar shows while Dive hears, thinks, works, asks and answers.
use crate::app::{App, INK, SOFT, TEXT, WELL, WELL_2};
use crate::boxes::{Id, Node, Use, id};
use crate::paint::{ALL, Color, EASE_OUT, Face, ONE, PRETTY, Rect, SETTLE, Type, Wrap};
use crate::state::title;
use accesskit::Role;
use dive_types::{Value, json};

/// The icon of each kind of step.
pub fn step_icon(kind: &str) -> &'static str {
    match kind {
        "research" | "search" => "magnifying-glass-bold",
        "read" => "book-open-text-bold",
        "wake" => "microphone-fill",
        "mark" | "draw" | "board" | "overlay" => "pencil-simple-line-bold",
        "unmark" => "eraser-bold",
        "show" => "chart-bar-bold",
        "reflex" => "lightning-bold",
        "click" | "drag" | "hover" => "cursor-click-bold",
        "type" | "key" => "keyboard-bold",
        "scroll" => "arrows-down-up-bold",
        "open" | "focus" | "move" => "app-window-bold",
        "url" => "globe-simple-bold",
        "aside" => "app-window-bold",
        "say" => "chat-circle-text-bold",
        "you" => "arrow-bend-down-right-bold",
        _ => "check-bold",
    }
}
/// "ctrl+shift+t" as what stands on the keys.
pub fn key_names(combo: &str) -> Vec<String> {
    let mut all: Vec<&str> = combo.strip_suffix("++").unwrap_or(combo).split('+').collect();
    if combo.ends_with("++") {
        all.push("+");
    }
    all.into_iter().filter(|k| !k.is_empty()).map(|k| {
        let k = k.trim();
        match k.to_lowercase().as_str() {
            "ctrl" | "control" => "Ctrl",
            "shift" => "Shift",
            "alt" => "Alt",
            "win" | "windows" => "Win",
            "enter" | "return" => "Enter",
            "esc" | "escape" => "Esc",
            "tab" => "Tab",
            "backspace" => "Backspace",
            "delete" => "Del",
            "space" => "Space",
            "pageup" => "Page up",
            "pagedown" => "Page down",
            "left" => "←",
            "right" => "→",
            "up" => "↑",
            "down" => "↓",
            "playpause" => "Play or pause",
            "nexttrack" => "Next track",
            "prevtrack" => "Last track",
            "volumeup" => "Volume up",
            "volumedown" => "Volume down",
            "mute" => "Mute",
            _ => return if k.chars().count() == 1 { k.to_uppercase() } else { k.to_string() },
        }.to_string()
    }).collect()
}
/// What Dive is doing, or was doing until just now.
#[derive(Clone, Debug)]
pub struct Doing {
    pub key: String,
    pub kind: String,
    pub text: String,
    pub born: f64,
    pub gone: Option<f64>,
}
const SAID: Type = Type::new(Face::Strong, 15.0);
const SMALL: Type = Type::new(Face::Text, 13.0);
const WIPE: Id = 13;
const QUIT: Id = 15;
const YES: Id = 17;
const NO: Id = 19;

/// A spring without any bounce that takes this long, 0 to 1.
fn pull(ms: f64, takes: f64) -> f32 {
    let t = ms.max(0.0) * 9.2334 / takes;
    if t > 12.0 { 1.0 } else { (1.0 - (1.0 + t) * (-t).exp()) as f32 }
}
fn row(kids: Vec<Node>) -> Node {
    Node::row(kids).pad(9.0, 18.0, 7.0, 18.0).at_least(46.0)
}

impl App {
    /// A square button with only an icon.
    pub fn small_button(&mut self, id: Id, icon: &'static str, size: f32, color: Color, name: &str, run: impl Fn(&mut App) + 'static) -> Node {
        let fill = self.shade(id, if self.is_hot(id) { WELL.a } else { 0.0 });
        let n = Node::row(vec![Node::icon(icon, size, color)]).middle().wide(32.0).high(36.0).fill(fill, 12.0);
        let mut n = self.button(n, id, name, run);
        let to = self.press(id);
        n.size = self.ease(id, "press", to, 100.0, EASE_OUT);
        n
    }
    /// The light behind a box, on its way to this strength.
    pub fn shade(&mut self, id: Id, to: f32) -> Color {
        WELL.alpha(self.ease(id, "shade", to, 160.0, EASE_OUT))
    }
    /// What Dive is doing this moment. Keys look like keys.
    fn act(&mut self, d: &Doing) -> Node {
        let mut kids = vec![Node::icon(step_icon(&d.kind), 17.0, self.accent())];
        let combo = if d.kind == "key" { d.text.strip_prefix("Press ").unwrap_or(&d.text) } else { "" };
        if combo.is_empty() {
            kids.push(Node::text(d.text.clone(), SAID, ONE, TEXT).at_most(262.0));
        } else {
            let ms = self.now - d.born;
            // down with the finger, and up again
            let k = if self.calm || ms >= 220.0 { 0.0 } else if ms < 88.0 { SETTLE.at((ms / 88.0) as f32) } else { 1.0 - SETTLE.at(((ms - 88.0) / 132.0) as f32) };
            if k > 0.0 || ms < 220.0 && !self.calm {
                self.moves();
            }
            kids.push(Node::row(key_names(combo).into_iter().map(|name| {
                let word = self.p.text(&name, Type::new(Face::Strong, 13.0), f32::INFINITY, ONE);
                let wide = (word.w + 14.0).max(24.0);
                let mut n = Node::draw(wide, 24.0, move |c, r| {
                    let r = c.snap(Rect::new(r.x, r.y, r.w, r.h));
                    c.fill(r, 7.0, INK.mix(TEXT, 0.72));
                    c.clip_round(r, 7.0, |c| c.fill(Rect::new(r.x, r.y - 7.0, r.w, r.h + 5.0 + 2.0 * k), 7.0, TEXT));
                    c.text(&word, r.x + (r.w - word.w) / 2.0, r.y + (r.h - word.h) / 2.0, INK);
                });
                n.dy = 2.0 * k;
                (n.name, n.role) = (name, Role::Label);
                n
            }).collect()).gap(4.0));
        }
        Node::row(kids).gap(8.0).high(26.0)
    }
    fn doing_now(&mut self) -> Node {
        // the steps are those of the task, so they say nothing about what is done beside it
        let key = if self.s.phase == "research" || self.s.under.is_some() { self.s.text.clone() } else { format!("{}{}", self.s.steps.len(), self.s.text) };
        let all = self.newest(|a| &mut a.act, key, self.s.text.clone(), self.s.kind.clone());
        self.in_turn(all, 12.0, Self::act)
    }
    /// What the running task does while an answer or something else is in front of it: one quiet line, so it is seen that it goes on.
    pub fn under(&mut self) -> Option<Node> {
        let (text, kind) = self.s.under.clone()?;
        let all = self.newest(|a| &mut a.below, format!("{}{text}", self.s.steps.len()), text, kind);
        // it is close to the words above, so it moves less than they do
        let n = self.in_turn(all, 5.0, |a, d| {
            let mut kids = vec![Node::text(d.text.clone(), SMALL, ONE, SOFT).at_most(272.0)];
            let doing = a.doing(); // then there is an icon above it, and both words begin at the same place
            if !d.kind.is_empty() {
                let icon = Node::icon(step_icon(&d.kind), 13.0, SOFT);
                kids.insert(0, if doing { Node::row(vec![icon]).middle().wide(17.0) } else { icon });
            }
            Node::row(kids).gap(if doing { 8.0 } else { 6.0 }).high(20.0)
        });
        Some(n)
    }
    fn newest(&mut self, of: fn(&mut App) -> &mut Vec<Doing>, key: String, text: String, kind: String) -> Vec<Doing> {
        let (now, calm) = (self.now, self.calm);
        let all = of(self);
        if all.last().is_none_or(|d| d.key != key || d.gone.is_some()) {
            let first = all.is_empty();
            for d in all.iter_mut().filter(|d| d.gone.is_none()) {
                d.gone = Some(now);
            }
            all.push(Doing { key, kind: kind.clone(), text, born: if first || calm { now - 1000.0 } else { now }, gone: None });
        }
        if let Some(d) = all.last_mut() {
            d.kind = kind;
        }
        all.retain(|d| d.gone.is_none_or(|at| !calm && now - at < 100.0));
        all.clone()
    }
    /// The newest one comes up from below, the one before leaves upwards.
    fn in_turn(&mut self, all: Vec<Doing>, far: f32, draw: fn(&mut App, &Doing) -> Node) -> Node {
        let (now, mut kids) = (self.now, vec![]);
        for d in &all {
            let (mut n, k) = (draw(self, d), pull(now - d.born, 260.0));
            (n.alpha, n.dy) = (k, far * (1.0 - k));
            if let Some(at) = d.gone {
                let k = EASE_OUT.at(((now - at) / 100.0) as f32);
                (n.alpha, n.dy, n.over, n.inert) = (n.alpha * (1.0 - k), n.dy - far * k, true, true);
            }
            if k < 1.0 || d.gone.is_some() {
                self.moves();
            }
            kids.push(n);
        }
        Node::column(kids)
    }
    pub fn bar_view(&mut self) -> Node {
        let (doing, thinking, hearing, research) = (self.doing(), self.thinking(), self.hearing(), self.s.phase == "research");
        if self.s.told() && let Some((text, kind)) = self.s.under.clone() {
            // only the task that goes on beside it
            let all = self.newest(|a| &mut a.act, format!("{}{text}", self.s.steps.len()), text, kind);
            return row(vec![self.in_turn(all, 12.0, Self::act)]);
        }
        let mut kids = vec![];
        if doing {
            kids.push(self.doing_now());
        } else {
            let text = if self.waits() { "Listening".to_string() } else if self.s.text.is_empty() && hearing { "I’m listening".to_string() } else { self.s.text.clone() };
            let stagger = if self.s.phase == "say" { 18.0 } else { 0.0 };
            // a list to choose from keeps its lines
            let list = self.s.phase == "say" && text.contains('\n');
            let mut said = vec![if list { Node::text(text, SAID, ALL, TEXT) } else { self.said(&text, stagger, thinking, SAID) }];
            if !self.s.hint.is_empty() && !hearing && !thinking {
                // seven lines together
                let left = 7 - (said[0].high_at(&self.p, 310.0) / (SAID.size * SAID.line)).round() as i32;
                if left > 0 {
                    said.push(Node::text(self.s.hint.clone(), SMALL, Wrap { lines: left as u16, pretty: true }, SOFT));
                }
            }
            kids.push(Node::column(said).at_most(310.0));
        }
        let under = self.under();
        let beside = under.is_some();
        if let Some(under) = under {
            let above = kids.pop().expect("the words");
            kids.push(Node::column(vec![above, under.margin(1.0, 0.0, 0.0, 0.0)]));
        }
        if (doing || thinking || hearing && self.s.running) && !research && !beside {
            let steps = &self.s.steps;
            let steps = if doing { &steps[..steps.len().saturating_sub(1)] } else { &steps[..] };
            let mut past: Vec<_> = steps.iter().filter(|s| s.kind != "you").rev().take(5).map(|s| (step_icon(&s.kind), s.born)).collect();
            past.reverse();
            if !past.is_empty() {
                let since = self.views.last().map_or(0.0, |v| v.born);
                let icons = past.into_iter().map(|(icon, born)| {
                    let k = if self.calm || born <= since { 1.0 } else { pull(self.now - born, 280.0) };
                    if k < 1.0 {
                        self.moves();
                    }
                    let mut n = Node::icon(icon, 14.0, SOFT).alpha(k);
                    n.size = 0.5 + 0.5 * k;
                    n
                }).collect();
                kids.push(Node::row(icons).gap(6.0).margin(0.0, 0.0, 0.0, 14.0));
            }
        }
        if hearing {
            kids.push(self.level_bars().margin(0.0, 0.0, 0.0, 14.0));
        }
        if let Some(since) = self.s.since.or(self.s.began).filter(|_| (doing || thinking) && !beside) {
            let n = ((self.epoch() - since) / 1000.0).floor();
            self.wake(self.now + since + (n + 1.0) * 1000.0 - self.epoch());
            if n >= 3.0 {
                let mut t = Node::text(format!("{n} s"), SMALL.tabular(), ONE, SOFT).right().margin(0.0, 0.0, 0.0, 12.0);
                t.min_w = 24.0;
                kids.push(t);
            }
        }
        if research {
            let mut n = self.small_button(QUIT, "x-bold", 12.0, SOFT, "Stop the research", |a| a.call("stop_research", Value::Null)).wide(26.0).high(26.0).margin(0.0, -9.0, 0.0, 6.0);
            (n.radius, n.hint) = (9.0, "Stop the research".into());
            kids.push(n);
        }
        row(kids)
    }
    /// What shows while the mouse is on the character.
    pub fn peek_view(&mut self) -> Node {
        let jobs: Vec<_> = self.s.jobs.iter().filter(|j| j.runs()).cloned().collect();
        let plain = |s: String, c| Node::text(s, SAID, ONE, c);
        let mut kids = vec![];
        if let Some(job) = jobs.iter().find(|j| j.status == "asking").or(jobs.first()) {
            let mut act = vec![plain((if job.status == "asking" { "Needs your OK" } else { "Working on" }).into(), SOFT), plain(job.title.clone(), TEXT).at_most(if jobs.len() > 1 { 200.0 } else { 262.0 })];
            if jobs.len() > 1 {
                act.push(plain(format!("and {} more", jobs.len() - 1), SOFT));
            }
            kids.push(Node::row(act).gap(8.0).high(26.0));
        } else {
            let mode = self.s.set("mode");
            let says = if self.s.wakes {
                "Say “wake up”".into()
            } else if self.s.asleep() {
                "Not listening".into()
            } else if self.s.is_on("behind") {
                "Background mode".into()
            } else if self.s.is_on("hands_free") {
                "Say “what can I say”".into()
            } else if mode == "wake" {
                format!("Say “{}”", self.s.first_wake())
            } else if mode == "key" {
                format!("Hold {} and talk", title(self.s.set("talk_key")))
            } else {
                "Listening".into()
            };
            kids.push(plain(says, TEXT).at_most(310.0));
        }
        if self.s.ink {
            let fill = if self.is_hot(WIPE) { WELL.alpha(0.26) } else { WELL_2 };
            let t = Type::new(Face::Strong, 13.5);
            let n = Node::row(vec![Node::icon("eraser-bold", 13.5, TEXT), Node::text("Clear drawing", t, ONE, TEXT)]).gap(7.0).high(30.0).pad(0.0, 11.0, 0.0, 11.0).margin(-2.0, -10.0, 0.0, 14.0).fill(fill, 10.0);
            let mut n = self.button(n, WIPE, "Clear drawing", |a| a.call("wipe", Value::Null));
            n.size = self.press(WIPE);
            kids.push(n);
        }
        row(kids)
    }
    pub fn ask_view(&mut self) -> Node {
        let (s, wide) = (&self.s, !self.s.code.is_empty());
        let (small, color) = if s.heard.is_empty() { (s.hint.clone(), SOFT) } else { (format!("“{}”", s.heard), TEXT) };
        let mut head = Node::text(s.text.clone(), SAID, ALL, TEXT);
        if wide {
            head = Node::row(vec![head]).at_least(34.0);
        }
        let mut kids = vec![head];
        if wide {
            let (id, code) = (id("ask/code"), self.s.code.clone());
            let mut n = self.words(id, code, Type::new(Face::Mono, 12.5).line(1.45), ALL, TEXT).pad(9.0, 11.0, 9.0, 11.0).margin(8.0, -6.0, 4.0, -6.0).fill(WELL, 12.0);
            n.kind_of = Use::Reading;
            n.max_h = 210.0;
            n.scroll = Some(self.scrolled(id));
            (n.role, n.name) = (Role::Document, "The script".into());
            n.focus = self.ring(id, self.accent());
            kids.push(n);
        }
        kids.push(if small.is_empty() { Node::column(vec![]) } else { Node::text(small, SMALL, ALL, color) }.margin(if wide { 0.0 } else { 2.0 }, 0.0, 0.0, 0.0));
        let mut ask = Node::column(kids).pad(14.0, 18.0, 6.0, 18.0).wide(if wide { 420.0 } else { 290.0 });
        (ask.role, ask.name, ask.id) = (Role::AlertDialog, self.s.text.clone(), id("ask"));
        let button = |a: &mut App, id, name: &'static str, on: bool| {
            let t = Type::new(Face::Strong, 14.0);
            let (fill, ink) = if on { (a.tone(), INK) } else { (WELL_2, TEXT) };
            let n = Node::row(vec![Node::text(name, t, ONE, ink)]).middle().high(36.0).fill(fill, 14.0).rest();
            let mut n = a.button(n, id, name, move |a| a.call("answer", json!(on)));
            n.size = a.press(id);
            n.focus = a.ring(id, if on { TEXT } else { a.accent() });
            n
        };
        let acts = vec![button(self, YES, "Allow", true), button(self, NO, "Cancel", false)];
        Node::column(vec![ask, Node::row(vec![Node::row(acts).gap(6.0).rest()]).pad(9.0, 7.0, 7.0, 7.0).at_least(46.0)])
    }
}
/// Text under a heading, or a note.
pub fn note(s: impl Into<String>, soft: bool) -> Node {
    Node::text(s, Type::new(if soft { Face::Text } else { Face::Strong }, 13.5), PRETTY, if soft { SOFT } else { TEXT }).pad(3.0, 10.0, 6.0, 10.0)
}
