//! What is in the window: a question that is open, a line for commands, what goes on in the background, what was done, and the settings.
use crate::app::{App, BODY, Held, ON_ORANGE, ORANGE, Page, nth};
use crate::boxes::{Id, Kind, Node, Use, id};
use crate::clock::{clock, when};
use crate::field::Field;
use crate::paint::{ALL, Color, EASE_OUT, Face, ONE, PRETTY, Rect, SETTLE, Type, rgb};
use crate::state::{Job, State, Task, Update, Used, title};
use accesskit::Role;
use dive_types::{MAC, MIC_BLOCKED, Value, here, json};
use std::collections::HashMap;

// Seconds until the answer starts, and what 1,000 replies cost on OpenRouter. Measured in December 2026, see docs/models.md.
type Offer = [&'static str; 5];
const PLAN: &str = "Your plan";
const CLAUDE: [Offer; 4] = [["haiku", "Claude Haiku 5.5", "", "0.6 s", PLAN], ["sonnet", "Claude Sonnet 5.6", "", "0.6 s", PLAN], ["opus", "Claude Opus 5.6", "", "0.6 s", PLAN], ["auto", "Claude, picked per task", "", "", PLAN]];
const PAID: [Offer; 4] = [["glm", "GLM 5.3 + Luna", "", "0.5 s", "$0.31"], ["luna", "GPT-6 Luna", "", "0.8 s", "$0.08"], ["deepseek", "DeepSeek 4.1 Flash", "more mistakes", "0.5 s", "$0.16"], ["qwen", "Qwen4", "", "0.9 s", "$0.18"]];
const CHATGPT: Offer = ["chatgpt", "ChatGPT", "", "", PLAN];
const NEMOTRON: Offer = ["nemotron", "Nemotron", "simple commands only", "", "Free"];
const BEHIND: [Offer; 3] = [["opus", "Claude Opus 5.6", "", "", ""], ["sonnet", "Claude Sonnet 5.6", "", "", ""], ["auto", "Picked per task", "", "", ""]];
const DECIDERS: [Offer; 3] = [["free", "Free model", "Perplexity Decider", "", "Free"], ["jev", "Paid model", "Jev", "", "About $0.01 per 1,000"], ["off", "Off", "", "", ""]];
/// What macOS keeps from Dive until the user allows it: its name there, and what Dive needs it for.
const RIGHTS: [[&str; 3]; 3] = [["control", "Accessibility", "to work your apps"], ["screen", "Screen Recording", "to see your screen"], ["microphone", "Microphone", "to hear you"]];
const KINDS: [(&str, &str); 3] = [("about", "About you"), ("habits", "Habits"), ("recent", "Recent")];

/// The close button of a Mac.
const RED: Color = rgb(0xff5f57);
/// The room at both sides, and how wide lines get at most.
const SIDE: f32 = 26.0;
const WIDEST: f32 = 640.0;
/// How high the orange head is, and the line with the two pages below it.
pub const TOP: f32 = 128.0;
const HEAD: f32 = 52.0;
const STATUS: Type = Type::new(Face::Strong, 22.0);
const DAY: Type = Type::new(Face::Strong, 14.0);
/// The corners of everything that has some, as on the page of the film.
const ROUND: f32 = 9.0;
pub const INSET: f32 = 13.0;
pub const WRITTEN: Type = Type::new(Face::Strong, 15.5);
const TAB: Type = Type::new(Face::Strong, 17.0);
const NAME: Type = Type::new(Face::Strong, 15.0);
const ASKED: Type = Type::new(Face::Strong, 19.0);
const SMALL: Type = Type::new(Face::Text, 14.0);
const PICK: Type = Type::new(Face::Text, 14.5);
const BOLD: Type = Type::new(Face::Strong, 14.5);
const TINY: Type = Type::new(Face::Text, 13.0);
/// The line for commands, the key and the new wake phrase, and the two answers.
pub const LINE: Id = 21;
pub const KEY: Id = 23;
pub const PHRASE: Id = 25;
/// The address of their own model server, and its key.
pub const ADDRESS: Id = 27;
pub const OWN_KEY: Id = 29;
pub const YES: Id = 17;
pub const NO: Id = 19;

/// What was opened, picked and written in the window. Gone when it closes.
pub struct Panel {
    /// the row that is open
    pub open: String,
    pub line: Field,
    pub key: Field,
    pub phrase: Field,
    /// the key was sent and nothing came back yet
    busy: bool,
    address: Field,
    own_key: Field,
    wakes: usize,
    kind: &'static str,
    /// what was asked twice about, and until when a second click counts
    sure: HashMap<Id, f64>,
}
impl Default for Panel {
    fn default() -> Panel {
        Panel { open: String::new(), line: Field::new(2000, false), key: Field::new(300, true), phrase: Field::new(60, false), address: Field::new(300, false), own_key: Field::new(300, true), busy: false, wakes: 0, kind: "about", sure: HashMap::new() }
    }
}
impl Panel {
    pub fn new(s: &State) -> Panel {
        Panel { wakes: s.wake().len(), ..Panel::default() }
    }
    pub fn field(&mut self, id: Id) -> Option<&mut Field> {
        match id {
            LINE => Some(&mut self.line),
            KEY => Some(&mut self.key),
            PHRASE => Some(&mut self.phrase),
            ADDRESS => Some(&mut self.address),
            OWN_KEY => Some(&mut self.own_key),
            _ => None,
        }
    }
    /// The settings came anew: an answer to a key or a phrase that was sent.
    pub fn settings_came(&mut self, s: &State) {
        self.busy = false;
        if s.cloud && s.note("openrouter").is_empty() {
            self.key.clear();
        }
        if s.own.busy || !s.own.models.is_empty() {
            self.address.clear();
            self.own_key.clear();
        }
        let n = s.wake().len();
        if n > self.wakes {
            self.phrase.clear();
        }
        self.wakes = n;
    }
    /// What was begun in the settings is forgotten with them.
    pub fn left(&mut self) {
        self.key.clear();
        self.phrase.clear();
        self.address.clear();
        self.own_key.clear();
        self.sure.clear();
        (self.busy, self.kind) = (false, "about");
    }
}
/// The icon of each kind of step.
fn step_icon(kind: &str) -> &'static str {
    match kind {
        "research" | "search" => "magnifying-glass-bold",
        "read" => "book-open-text-bold",
        "wake" => "microphone-fill",
        "mark" | "draw" | "picture" | "board" | "overlay" => "pencil-simple-line-bold",
        "unmark" => "eraser-bold",
        "show" => "chart-bar-bold",
        "reflex" => "lightning-bold",
        "click" | "drag" | "hover" => "cursor-click-bold",
        "type" | "key" => "keyboard-bold",
        "scroll" => "arrows-down-up-bold",
        "open" | "focus" | "move" | "aside" => "app-window-bold",
        "url" => "globe-simple-bold",
        "say" => "chat-circle-text-bold",
        "you" => "arrow-bend-down-right-bold",
        _ => "check-bold",
    }
}
fn text(s: impl Into<String>, t: Type, c: Color) -> Node {
    Node::text(s, t, ONE, c)
}

impl App {
    fn close(&mut self) {
        self.set_open(false);
    }
    fn run(&mut self, line: &str) {
        let line = line.trim().to_string();
        if !line.is_empty() {
            self.close();
            self.call("run", json!(line));
        }
    }
    fn later(&mut self) {
        let line = self.panel.line.text.trim().to_string();
        if self.s.claude && !line.is_empty() {
            self.call("background", json!(line));
            self.panel.line.clear();
            self.panel.open.clear();
        }
    }
    /// Enter in a text field.
    pub fn enter_in(&mut self, id: Id, held: Held) {
        match id {
            LINE if held.shift && self.s.claude && !self.panel.line.text.trim().is_empty() => self.later(),
            LINE => {
                let line = self.panel.line.text.clone();
                self.run(&line);
            }
            PHRASE => {
                let line = self.panel.phrase.text.trim().to_string();
                if !line.is_empty() {
                    self.call("new_wake", json!(line));
                }
            }
            ADDRESS | OWN_KEY if !self.s.own.busy => {
                let (line, to) = if id == ADDRESS { (&self.panel.address, "find_own") } else { (&self.panel.own_key, "own_key") };
                let line = line.text.trim().to_string();
                if !line.is_empty() {
                    self.call(to, json!(line));
                }
            }
            KEY => {
                let key = self.panel.key.text.trim().to_string();
                if !key.is_empty() && !self.panel.busy {
                    self.panel.busy = true;
                    self.call("save_key", json!(key));
                }
            }
            _ => {}
        }
        self.change();
    }
    fn toggle(&mut self, key: &str) {
        self.panel.open = if self.panel.open == key { String::new() } else { key.into() };
        self.opens = (!self.panel.open.is_empty()).then(|| nth("item", key));
    }

    // ---- pieces ----

    /// The light behind something the mouse is on.
    fn shade(&mut self, id: Id) -> Color {
        let k = self.ease(id, "shade", if self.is_hot(id) { 1.0 } else { 0.0 }, 120.0, EASE_OUT);
        self.l.hover.alpha(k)
    }
    /// A button with only an icon.
    fn small_button(&mut self, id: Id, icon: &'static str, name: &str, hint: &str, run: impl Fn(&mut App) + 'static) -> Node {
        let n = Node::row(vec![Node::icon(icon, 17.0, self.l.ink)]).middle().wide(36.0).high(36.0).fill(self.shade(id), ROUND);
        let mut n = self.button(n, id, name, run);
        (n.size, n.hint) = (self.press(id), hint.into());
        n
    }
    /// A button with words. main: the one that is meant to be pressed.
    fn big_button(&mut self, id: Id, icon: Option<&'static str>, name: &str, main: bool, run: impl Fn(&mut App) + 'static) -> Node {
        let l = self.l;
        let ink = if main { l.on_main } else { l.ink };
        let mut kids: Vec<Node> = icon.map(|i| Node::icon(i, 16.0, ink)).into_iter().collect();
        kids.push(text(name, BOLD, ink));
        let fill = if main { l.main } else { self.shade(id) };
        let mut n = Node::row(kids).gap(8.0).middle().high(40.0).pad(0.0, 18.0, 0.0, 18.0).fill(fill, ROUND);
        if !main {
            n = n.line(l.edge, 1.5);
        }
        let mut n = self.button(n, id, name, run);
        n.size = self.press(id);
        if main {
            n.focus = self.ring(id, l.accent);
        }
        n
    }
    /// Words that can be selected.
    fn words(&mut self, id: Id, s: impl Into<String>, t: Type, c: Color) -> Node {
        let s = s.into();
        let mut n = Node::text(s.clone(), t, ALL, c).named(id, Role::Label, s);
        n.kind_of = Use::Words;
        n.mark = self.mark.filter(|m| m.0 == id).map(|m| (m.1, m.2, self.l.accent));
        n
    }
    /// A note in a row.
    fn note(&self, s: impl Into<String>, soft: bool) -> Node {
        Node::text(s, if soft { SMALL } else { BOLD }, PRETTY, if soft { self.l.soft } else { self.l.ink }).pad(4.0, 0.0, 8.0, 0.0)
    }
    fn alert(&self, s: String) -> Option<Node> {
        (!s.is_empty()).then(|| {
            let mut n = self.note(s.clone(), false);
            (n.id, n.role, n.name) = (nth("alert", &s), Role::Alert, s);
            n
        })
    }
    /// Why a choice does not do what it says.
    fn why(&self, s: &str) -> Option<Node> {
        (!s.is_empty()).then(|| Node::text(s, SMALL, PRETTY, self.l.soft).pad(0.0, 40.0, 12.0, 0.0))
    }
    /// What Enter does, at the end of a text field.
    fn send(&mut self, id: Id, icon: &'static str, name: &str, run: impl Fn(&mut App) + 'static) -> Node {
        let n = Node::row(vec![Node::icon(icon, 15.0, self.l.on_main)]).middle().wide(34.0).high(34.0).margin(0.0, 5.0, 0.0, 0.0).fill(self.l.main, 6.0);
        let mut n = self.button(n, id, name, run);
        (n.size, n.focus) = (self.press(id), self.ring(id, self.l.accent));
        n
    }
    /// A text field with what is written in it, the caret and the selection.
    pub fn field_box(&mut self, id: Id, empty: &'static str, name: &'static str, send: Option<Node>) -> Node {
        let here = self.focus == id && self.active;
        let caret = here && self.caret_on();
        let (p, l) = (self.p.clone(), self.l);
        let Some(f) = self.panel.field(id) else { return Node::column(vec![]) };
        let (shown, slid, long) = (f.shown(), f.slid.clone(), if f.secret { String::new() } else { f.text.clone() });
        let words = p.text(&shown.text, WRITTEN, f32::INFINITY, ONE);
        let hint = shown.text.is_empty().then(|| p.text(empty, Type::new(Face::Text, 15.5), f32::INFINITY, ONE));
        let mut n = Node::draw(0.0, 44.0, move |c, r| {
            let (x, y) = (r.x + INSET - slid.get(), r.y + ((r.h - words.h) / 2.0).ceil());
            if let Some(h) = &hint {
                c.clip(Rect::new(r.x + INSET, r.y, r.w - INSET - 4.0, r.h), |c| c.text(h, r.x + INSET, y, l.soft));
            }
            c.clip(Rect::new(r.x + INSET, r.y, r.w - INSET - 3.0, r.h), |c| {
                let (a, b) = (words.caret(shown.marked.0).0, words.caret(shown.marked.1).0);
                if here && b > a {
                    c.fill(Rect::new(x + a, r.y + (r.h - 22.0) / 2.0, b - a, 22.0), 0.0, l.accent.alpha(0.35));
                }
                c.text(&words, x, y, l.ink);
                if let Some((a, b)) = shown.composing {
                    let (a, b) = (words.caret(a).0, words.caret(b).0);
                    c.fill(c.snap(Rect::new(x + a, r.y + 32.0, b - a, 1.0)), 0.0, l.ink);
                }
                if caret {
                    c.fill(c.snap(Rect::new(x + words.caret(shown.caret).0, r.y + (r.h - 22.0) / 2.0, 2.0, 22.0)), 0.0, l.accent);
                }
            });
        });
        n.w = None;
        let mut n = n.rest().named(id, if id == KEY || id == OWN_KEY { Role::PasswordInput } else { Role::TextInput }, name);
        (n.kind_of, n.value) = (Use::Field, Some(long));
        let mut kids = vec![n];
        kids.extend(send);
        let on = self.focus == id && self.active;
        let n = Node::row(kids).high(44.0).fill(l.ground, ROUND);
        if id == LINE { return if on && self.focus_seen { n.line(ON_ORANGE, 2.5) } else { n } }
        n.line(if on { l.ink } else { l.edge }, if on { 2.5 } else { 1.5 })
    }
    /// What opens under a row, and folds away again.
    fn fold(&mut self, id: Id, on: bool, make: impl FnOnce(&mut App) -> Vec<Node>) -> (Node, f32) {
        let k = self.ease(id, "fold", if on { 1.0 } else { 0.0 }, 240.0, SETTLE);
        let mut n = Node::column(if k > 0.0 { make(self) } else { vec![] });
        (n.fold, n.inert) = (Some(k), !on);
        (n, k)
    }
    /// A line between two rows.
    fn rule(&self) -> Node {
        let c = self.l.rule;
        let mut n = Node::draw(0.0, 1.0, move |k, r| k.fill(k.snap(r), 0.0, c));
        n.w = None;
        n
    }
    fn plain_row(&self, kids: Vec<Node>) -> Node {
        Node::row(kids).gap(12.0).at_least(50.0).pad(6.0, 10.0, 6.0, 10.0).margin(0.0, -10.0, 0.0, -10.0)
    }
    /// A row of the settings that opens: what it is, and what is set.
    fn setting(&mut self, key: &'static str, name: &'static str, now: String, under: &str, make: impl FnOnce(&mut App) -> Vec<Node>) -> Node {
        let (on, id, l) = (self.panel.open == key, nth("row", key), self.l);
        let turn = self.ease(id, "turn", if on { 180.0 } else { 0.0 }, 240.0, SETTLE);
        let mut car = Node::icon("caret-down-bold", 13.0, l.soft);
        if let Kind::Icon { turn: t, .. } = &mut car.kind {
            *t = turn;
        }
        let head = self.plain_row(vec![text(name, NAME, l.ink).rest_whole(), text(now.clone(), SMALL, l.soft), car]).fill(self.shade(id), ROUND);
        let mut head = self.button(head, id, format!("{name} {now}"), move |a| a.toggle(key));
        head.expanded = Some(on);
        let (fold, _) = self.fold(id, on, |a| vec![Node::column(make(a)).pad(2.0, 0.0, 16.0, 0.0)]);
        let mut kids = vec![head];
        kids.extend(self.why(under));
        kids.push(fold);
        Node::column(kids).named(nth("item", key), Role::GenericContainer, "")
    }
    /// One line to click in an open row.
    fn pick(&mut self, id: Id, name: &str, on: bool, kids: Vec<Node>, run: impl Fn(&mut App) + 'static) -> Node {
        let fill = if on { self.l.picked } else { self.shade(id) };
        let n = Node::row(kids).gap(10.0).at_least(38.0).pad(6.0, 12.0, 6.0, 12.0).fill(fill, ROUND);
        self.button(n, id, name, run)
    }
    fn act_row(&mut self, id: Id, icon: &'static str, name: &str, run: impl Fn(&mut App) + 'static) -> Node {
        let ink = self.l.ink;
        self.pick(id, name, false, vec![Node::text(name, BOLD, ALL, ink).rest(), Node::icon(icon, 15.0, ink)], run)
    }
    fn switch(&mut self, id: Id, on: bool) -> Node {
        let (k, l) = (self.ease(id, "slide", if on { 1.0 } else { 0.0 }, 220.0, SETTLE), self.l);
        Node::draw(42.0, 24.0, move |c, r| {
            let r = c.snap(r);
            // off: an empty line with a dot at its beginning. On: full, and the dot at its end
            c.fill(r, 12.0, l.main.alpha(k));
            c.ring(r, 12.0, 1.5, l.edge.mix(l.main, k));
            c.oval(r.x + 12.0 + 18.0 * k, r.y + 12.0, 6.5, 6.5, l.soft.mix(l.accent, k));
        })
    }
    /// Cannot be undone, so it takes a second click.
    fn twice(&mut self, id: Id, name: &'static str, again: &'static str, setting: bool, call: &'static str) -> Node {
        let sure = self.panel.sure.get(&id).copied().filter(|t| *t > self.now);
        if let Some(t) = sure {
            self.wake(t);
        }
        let name = if sure.is_some() { again } else { name };
        let run = move |a: &mut App| {
            if a.panel.sure.remove(&id).is_some_and(|t| t > a.now) {
                a.call(call, Value::Null);
            } else {
                let until = a.now + 3000.0;
                a.panel.sure.insert(id, until);
            }
        };
        if setting {
            let n = self.plain_row(vec![text(name, NAME, self.l.ink).rest_whole(), Node::icon("trash-bold", 15.0, self.l.ink)]).fill(self.shade(id), ROUND);
            self.button(n, id, name, run)
        } else {
            self.act_row(id, "trash-bold", name, run)
        }
    }

    // ---- the settings ----

    fn choice(&mut self, key: &'static str, name: &'static str, value: String, options: Vec<[String; 5]>, under: &str, hint: &'static str, set: &'static str) -> Node {
        let now = options.iter().find(|o| o[0] == value).map_or(value.clone(), |o| o[1].clone());
        self.setting(key, name, now, under, move |a| {
            let l = a.l;
            let mut kids: Vec<Node> = options.into_iter().map(|[v, label, but, start, price]| {
                let (id, on) = (nth(key, &v), v == value);
                let mut words = vec![Node::text(label.clone(), if on { BOLD } else { PICK }, ALL, l.ink)];
                if !but.is_empty() {
                    // on the same line as the name, smaller
                    let down = a.p.text("a", PICK, f32::INFINITY, ONE).base - a.p.text("a", TINY, f32::INFINITY, ONE).base;
                    words.push(text(but, TINY, l.soft).margin(down, 0.0, 0.0, 8.0));
                }
                let mut row = vec![if words.len() > 1 { Node::row(words).top().rest() } else { words.remove(0).rest() }];
                if !start.is_empty() {
                    row.push(text(start, SMALL.tabular(), l.soft).right());
                }
                if !price.is_empty() {
                    let mut n = text(price, SMALL.tabular(), l.soft).right();
                    n.min_w = 66.0;
                    row.push(n);
                }
                row.push(Node::icon("check-bold", 15.0, if on { l.accent } else { Color::NONE }));
                let pick = v.clone();
                let mut n = a.pick(id, &label, on, row, move |a| {
                    let v = if set == "microphone" && pick.is_empty() { Value::Null } else { json!(pick) };
                    a.call("set", json!({ set: v }));
                    a.toggle(key);
                });
                (n.role, n.checked) = (Role::RadioButton, Some(on));
                n
            }).collect();
            if !hint.is_empty() {
                kids.push(a.note(hint, true));
            }
            kids
        })
    }
    fn wake_row(&mut self) -> Node {
        let all = self.s.wake();
        self.setting("wake", "Wake phrase", all.iter().map(|p| p.say.clone()).collect::<Vec<_>>().join(", "), "", move |a| {
            let (many, teach, l) = (all.len() > 1, a.s.teach.clone(), a.l);
            let mut kids = vec![];
            for p in all {
                let learns = teach.as_ref().filter(|t| t.say == p.say);
                let small = if let Some(t) = learns {
                    let left = t.of - t.heard.len() as i64;
                    let heard = t.heard.last().map_or(String::new(), |h| format!("Heard “{h}”. "));
                    heard + "Say it " + &if left == 1 { "once more".to_string() } else { format!("{left}{} times", if t.heard.is_empty() { "" } else { " more" }) }
                } else if !p.heard.is_empty() {
                    format!("Also hears “{}”", p.heard.iter().take(3).cloned().collect::<Vec<_>>().join("”, “"))
                } else {
                    String::new()
                };
                let mut words = vec![Node::text(p.say.clone(), PICK, ALL, l.ink)];
                if !small.is_empty() {
                    words.push(Node::text(small, TINY, ALL, l.soft));
                }
                let (on, say) = (learns.is_some(), p.say.clone());
                let mut own = vec![Node::row(vec![Node::column(words).rest()]).at_least(38.0).pad(4.0, 12.0, 4.0, 12.0).named(nth("wake", &p.say), Role::GenericContainer, "").rest()];
                let mut n = a.small_button(nth("teach", &p.say), "microphone-fill", &format!("Teach Dive how you say {}", p.say), "Teach Dive how you say it", move |a| if on { a.call("end_teaching", Value::Null) } else { a.call("teach", json!(say)) });
                if on {
                    n.fill = l.picked;
                }
                own.push(n);
                if many {
                    let say = p.say.clone();
                    own.push(a.small_button(nth("drop", &p.say), "trash-bold", &format!("Remove {}", p.say), "Remove", move |a| a.call("drop_wake", json!(say))));
                }
                kids.push(Node::row(own).gap(4.0));
            }
            let send = (!a.panel.phrase.text.trim().is_empty()).then(|| {
                let mut n = a.send(nth("send", 1), "check-bold", "Add the phrase", |a| a.enter_in(PHRASE, Default::default()));
                n.hint = "Add".into();
                n
            });
            kids.push(a.field_box(PHRASE, "Add one, like Hey Jarvis", "New wake phrase", send).margin(6.0, 0.0, 0.0, 0.0));
            kids.extend(a.alert(a.s.note("wake")));
            kids
        })
    }
    fn chatgpt_row(&mut self) -> Node {
        let c = self.s.chatgpt.clone();
        self.setting("chatgpt", "ChatGPT", (if c.busy { "Waiting for the browser" } else if c.on { "Signed in" } else { "Not signed in" }).into(), "", move |a| {
            let mut kids: Vec<Node> = a.alert(a.s.note("chatgpt")).into_iter().collect();
            if c.on {
                kids.push(a.note(c.email, true));
                kids.push(a.act_row(nth("gpt", "usage"), "arrow-square-out-bold", "Manage usage", |a| a.call("browse", json!("usage"))));
                kids.push(a.act_row(nth("gpt", "out"), "sign-out-bold", "Sign out", |a| a.call("sign_out", Value::Null)));
            } else if c.busy {
                let n = a.big_button(nth("gpt", "cancel"), None, "Cancel", false, |a| a.call("cancel_sign_in", Value::Null));
                kids.push(Node::row(vec![n]));
            } else {
                kids.push(a.note("Uses the plan you already have. No API key needed.", true));
                let n = a.big_button(nth("gpt", "in"), Some("open-ai-logo-bold"), "Continue with ChatGPT", true, |a| a.call("sign_in", Value::Null));
                kids.push(Node::row(vec![n]));
            }
            kids
        })
    }
    fn openrouter_row(&mut self) -> Node {
        let cloud = self.s.cloud;
        self.setting("openrouter", "OpenRouter", (if cloud { "Key saved" } else { "No key" }).into(), "", move |a| {
            let send = (!a.panel.key.text.trim().is_empty()).then(|| {
                let busy = a.panel.busy;
                let mut n = a.send(nth("send", 2), if busy { "arrow-clockwise-bold" } else { "check-bold" }, "Save the key", |a| a.enter_in(KEY, Default::default()));
                (n.hint, n.off) = ("Save".into(), busy);
                n
            });
            let mut kids = vec![a.field_box(KEY, if cloud { "Replace the key" } else { "Paste your API key" }, "OpenRouter API key", send).margin(2.0, 0.0, 6.0, 0.0)];
            kids.extend(a.alert(a.s.note("openrouter")));
            kids.push(a.act_row(nth("router", "get"), "arrow-square-out-bold", "Get a key", |a| a.call("browse", json!("key"))));
            if cloud {
                kids.push(a.act_row(nth("router", "drop"), "trash-bold", "Remove the key", |a| a.call("remove_key", Value::Null)));
            }
            kids
        })
    }
    /// Background tasks have a browser of their own, which they never see. This shows it, so that they can sign in there.
    fn browser_row(&mut self) -> Node {
        self.setting("browser", "Background browser", String::new(), "", |a| {
            vec![
                a.note("Background tasks work in this browser, out of your sight. Sign in once to each site where they should work for you, then close it.", true),
                a.act_row(nth("browser", "open"), "arrow-square-out-bold", "Open it to sign in", |a| {
                    a.close();
                    a.call("browser_sign_in", json!(""));
                }),
            ]
        })
    }
    /// A line with a switch in an open row.
    fn flip(&mut self, id: Id, name: &'static str, on: bool, set: &'static str) -> Node {
        let (sw, ink) = (self.switch(id, on), self.l.ink);
        let mut n = self.pick(id, name, false, vec![Node::text(name, PICK, ALL, ink).rest(), sw], move |a| a.call("set", json!({ set: !on })));
        (n.role, n.checked) = (Role::Switch, Some(on));
        n
    }
    /// One kind at a time, so that a full memory stays easy to read.
    fn memory_row(&mut self) -> Node {
        let all = [self.s.about.clone(), self.s.habits.clone(), self.s.recent.clone()];
        let (keeps, facts) = (self.s.is_on("memory"), all[0].len() + all[1].len());
        let head = if !keeps { "Off".into() } else if facts > 0 { format!("{facts} fact{}", if facts == 1 { "" } else { "s" }) } else { "On".into() };
        self.setting("memory", "Memory", head, "", move |a| {
            let l = a.l;
            let mut kids = vec![a.flip(nth("memory", "keep"), "Remember things about me", keeps, "memory")];
            let there: Vec<usize> = (0..3).filter(|i| !all[*i].is_empty()).collect();
            let now = there.iter().copied().find(|i| KINDS[*i].0 == a.panel.kind).or(there.first().copied());
            if there.len() > 1 {
                let tabs = there.iter().map(|&i| {
                    let (id, on) = (nth("kind", i), Some(i) == now);
                    let fill = if on { l.picked } else { a.shade(id) };
                    let n = Node::row(vec![text(KINDS[i].1, BOLD, if on { l.ink } else { l.soft })]).middle().high(34.0).fill(fill, ROUND).rest_whole();
                    let mut n = a.button(n, id, KINDS[i].1, move |a| a.panel.kind = KINDS[i].0);
                    n.checked = Some(on);
                    n
                }).collect();
                kids.push(Node::row(tabs).gap(6.0).pad(6.0, 0.0, 6.0, 0.0));
            }
            if let Some(i) = now {
                let facts = all[i].iter().enumerate().map(|(n, f)| {
                    let (drop, fact) = (nth("forget", format!("{n}{f}")), f.clone());
                    let mut x = a.small_button(drop, "x-bold", &format!("Forget: {f}"), "Forget", move |a| a.call("forget_fact", json!(fact))).wide(28.0).high(26.0);
                    if let Kind::Icon { size, color, .. } = &mut x.kids[0].kind {
                        (*size, *color) = (11.0, l.soft);
                        (x.kids[0].w, x.kids[0].h) = (Some(11.0), Some(11.0));
                    }
                    Node::row(vec![a.words(nth("fact", format!("{n}{f}")), f.clone(), PICK.line(1.35), l.ink).pad(3.0, 0.0, 3.0, 0.0).rest(), x]).gap(8.0).top().pad(3.0, 6.0, 3.0, 12.0)
                }).collect();
                let mut list = Node::column(facts).pad(0.0, 0.0, 4.0, 0.0);
                (list.role, list.name, list.id) = (Role::List, KINDS[i].1.into(), nth("facts", i));
                kids.push(list);
                kids.push(a.twice(nth("twice", "memory"), "Forget everything", "Click again to forget everything", false, "forget_all"));
            } else if keeps {
                kids.push(a.note("Nothing yet. Passwords, addresses and health are never kept.", true));
            }
            kids
        })
    }
    fn commands_row(&mut self) -> Node {
        let all = self.s.commands.clone();
        self.setting("commands", "Saved commands", all.len().to_string(), "", move |a| all.into_iter().map(|c| {
            let (name, gone, l) = (c.name.clone(), c.name.clone(), a.l);
            let mut n = a.pick(nth("saved", &c.name), &c.name, false, vec![Node::column(vec![Node::text(c.name.clone(), PICK, ALL, l.ink), Node::text(c.about.clone(), TINY, ALL, l.soft)]).rest()], move |a| a.run(&name)).rest();
            (n.off, n.hint) = (c.asks, c.about);
            let x = a.small_button(nth("unsave", &c.name), "trash-bold", &format!("Delete {}", c.name), "Delete", move |a| a.call("forget", json!(gone)));
            Node::row(vec![n, x]).gap(4.0)
        }).collect())
    }
    /// All models that can be used now.
    fn ready(&self) -> Vec<Offer> {
        let s = &self.s;
        let mut out = vec![];
        if s.claude {
            out.extend(CLAUDE);
        }
        if s.chatgpt.on {
            out.push(CHATGPT);
        }
        if s.cloud {
            out.extend(PAID);
            out.push(NEMOTRON);
        }
        out
    }
    /// A model on their own computer or server.
    fn own_row(&mut self) -> Node {
        let (own, model) = (self.s.own.clone(), self.s.own_model());
        let now = if !own.loads.is_empty() { "Loading".into() } else if own.busy { "Looking".into() } else if model.is_empty() { "Not set up".into() } else { model.clone() };
        self.setting("own", "Your own model", now, "", move |a| {
            let mut kids: Vec<Node> = vec![];
            for name in &own.models {
                let on = *name == model;
                let row = vec![Node::text(name.clone(), if on { BOLD } else { PICK }, ALL, a.l.ink).rest(), Node::icon("check-bold", 15.0, if on { a.l.accent } else { Color::NONE })];
                let pick = name.clone();
                let mut n = a.pick(nth("own", name), name, on, row, move |a| a.call("pick_own", json!(pick)));
                (n.role, n.checked, n.off) = (Role::RadioButton, Some(on), own.busy);
                kids.push(n);
            }
            if !own.loads.is_empty() { kids.push(a.note(format!("Loading {}. The first time that can take a minute.", own.loads), true)) }
            kids.extend(a.alert(a.s.note("own")));
            if own.locked {
                let send = (!a.panel.own_key.text.trim().is_empty()).then(|| a.send(nth("send", 4), "check-bold", "Save the key", |a| a.enter_in(OWN_KEY, Default::default())));
                kids.push(a.field_box(OWN_KEY, "Paste its key", "Key of your server", send).margin(2.0, 0.0, 6.0, 0.0));
            }
            let mut find = a.act_row(nth("own", "find"), "magnifying-glass-bold", &here("Look on this PC"), |a| a.call("find_own", json!("")));
            find.off = own.busy;
            kids.push(find);
            let send = (!a.panel.address.text.trim().is_empty()).then(|| {
                let mut n = a.send(nth("send", 3), "check-bold", "Ask this address", |a| a.enter_in(ADDRESS, Default::default()));
                n.off = own.busy;
                n
            });
            kids.push(a.field_box(ADDRESS, "Or type an address, like localhost:1234", "Address of your server", send).margin(2.0, 0.0, 6.0, 0.0));
            kids.push(a.note("LM Studio, Ollama, llama.cpp, vLLM or any server that speaks like OpenAI. Your commands and your screen then go there only.", true));
            if !model.is_empty() { kids.push(a.act_row(nth("own", "drop"), "trash-bold", "Stop using it", |a| a.call("drop_own", Value::Null))) }
            kids
        })
    }
    /// New versions of Dive: how far that is, and whether it goes by itself.
    fn update_row(&mut self, u: Update) -> Node {
        let now = match u.phase.as_str() {
            "looks" => "Looking".into(),
            "gets" => format!("Getting {}: {} %", u.version, u.more),
            "ready" => format!("{} is ready", u.version),
            "puts" => format!("Installing {}", u.version),
            "failed" => "Did not work".into(),
            _ => u.now.clone(),
        };
        self.setting("update", "Updates", now, "", move |a| {
            let mut kids = vec![a.flip(nth("update", "auto"), if u.alone { "Update by itself" } else { "Get new versions by itself" }, a.s.settings.get("updates") != Some(&json!(false)), "updates")];
            if u.phase == "failed" { kids.extend(a.alert(u.more.clone())) }
            let busy = matches!(u.phase.as_str(), "looks" | "gets" | "puts");
            if u.phase == "ready" { kids.push(a.act_row(nth("update", "now"), "arrow-clockwise-bold", "Restart and update", |a| a.call("become_new", Value::Null))) }
            else {
                let mut n = a.act_row(nth("update", "look"), "magnifying-glass-bold", "Look for a new version", |a| a.call("look_for_new", Value::Null));
                n.off = busy;
                kids.push(n);
            }
            let how = if u.alone { "A new version is installed while you are away, or when Dive starts." } else { "macOS will ask again what Dive may do, so a new version is installed when you say so." };
            kids.push(a.note(format!("You have Dive {}. {how}", u.now), true));
            kids
        })
    }
    /// A new version that waits for them.
    fn update_box(&mut self) -> Option<Node> {
        let u = self.s.update.clone().filter(|u| u.phase == "ready" && !u.alone)?;
        let way = self.big_button(nth("update", "box"), None, "Update", false, |a| a.call("become_new", Value::Null));
        Some(Node::column(vec![self.offer(&format!("Dive {} is ready", u.version), "macOS will ask again what Dive may do", vec![way])]).pad(8.0, 0.0, 20.0, 0.0).named(id("update"), Role::Group, "A new version of Dive"))
    }
    /// A row that is only a switch. under: what to know while it is on.
    fn switched(&mut self, key: &'static str, name: &'static str, on: bool, under: &str) -> Node {
        let id = nth("row", key);
        let sw = self.switch(id, on);
        let n = self.plain_row(vec![text(name, NAME, self.l.ink).rest_whole(), sw]).fill(self.shade(id), ROUND);
        let mut n = self.button(n, id, name, move |a| a.call("set", json!({ key: !on })));
        (n.role, n.checked) = (Role::Switch, Some(on));
        let mut kids = vec![n];
        kids.extend(self.why(if on { under } else { "" }));
        Node::column(kids).named(nth("item", key), Role::GenericContainer, "")
    }
    /// All rows of the settings.
    fn settings_rows(&mut self) -> Vec<Node> {
        let owned = |all: &[Offer]| all.iter().map(|o| o.map(str::to_string)).collect::<Vec<_>>();
        let two = |a: &str, b: String| [a.to_string(), b, String::new(), String::new(), String::new()];
        let set = |s: &State, k: &str, or: &str| Some(s.set(k)).filter(|v| !v.is_empty()).unwrap_or(or).to_string();
        let mut rows = vec![];
        let say = self.s.first_wake();
        let modes = vec![two("wake", format!("After “{say}”")), two("open", "To any command".into()), two("key", "Only while I hold a key".into())];
        rows.push(self.choice("mode", "Listen", set(&self.s, "mode", ""), modes, "", "", "mode"));
        if self.s.set("mode") != "key" {
            rows.push(self.wake_row());
        }
        let keys = self.s.keys.iter().map(|k| two(k, title(k))).collect();
        rows.push(self.choice("key", "Talk key", set(&self.s, "talk_key", ""), keys, "", "", "talk_key"));
        rows.push(self.switched("hands_free", "Hands-free", self.s.is_on("hands_free"), "Say “what can I say” to see the commands"));
        rows.push(self.switched("startup", if MAC { "Open at login" } else { "Start with Windows" }, self.s.is_on("startup"), ""));
        rows.push(self.switched("my_voice", "Only my voice", self.s.settings.get("my_voice") != Some(&json!(false)), &here("Learns it when you say the name. Kept on this PC as numbers, never as sound.")));
        let pauses = vec![two("quick", "Go ahead quickly".into()), two("normal", "Normal".into()), two("more", "Give me more time".into())];
        rows.push(self.choice("patience", "When I pause", set(&self.s, "patience", "normal"), pauses, "", "", "patience"));
        let (mic, mut mics) = (set(&self.s, "microphone", ""), vec![two("", if MAC { "System default" } else { "Windows default" }.into())]);
        mics.extend(self.s.mics.iter().map(|m| two(&m.0, m.1.clone())));
        if !mic.is_empty() && !mics.iter().any(|m| m[0] == mic) {
            mics.push(two(&mic, format!("{mic} (not connected)")));
        }
        rows.push(self.choice("mic", "Microphone", mic, mics, "", "", "microphone"));
        rows.push(self.switched("captions", "Show what I say", self.s.settings.get("captions") != Some(&json!(false)), ""));
        let (model, mut ready) = (set(&self.s, "model", ""), owned(&self.ready()));
        let own = self.s.own_model();
        if !own.is_empty() { ready.push(["own".into(), own, String::new(), String::new(), "Yours".into()]) }
        if ready.is_empty() {
            rows.push(self.note("Dive needs a model. Sign in or add a key below.", false).pad(16.0, 0.0, 16.0, 0.0));
        } else {
            if !ready.iter().any(|r| r[0] == model) {
                ready.push(two(&model, "Not set up".into()));
            }
            let hint = if self.s.cloud { "Seconds until it starts. Prices are for 1,000 replies." } else if self.s.claude { "Seconds until it starts." } else { "" };
            rows.push(self.choice("model", "Model", model.clone(), ready, "", hint, "model"));
        }
        let gpt = self.s.chatgpt.clone();
        if model == "chatgpt" && gpt.on && gpt.models.len() > 1 {
            let all = gpt.models.iter().map(|m| two(&m.0, m.1.clone())).collect();
            rows.push(self.choice("gpt", "ChatGPT model", gpt.model, all, "", "", "chatgpt_model"));
        }
        if self.s.claude {
            rows.push(self.choice("behind", "Background model", set(&self.s, "background_model", "opus"), owned(&BEHIND), "", "", "background_model"));
            rows.push(self.browser_row());
            rows.push(self.switched("agents", "Tasks from other agents", self.s.is_on("agents"), &here("Claude Code, Codex and other programs on this PC may give Dive work in the background. It still asks you before anything that counts. The guide says how to connect them.")));
            let problem = Some(self.s.fast_problem.clone()).filter(|p| !p.is_empty());
            rows.push(self.switched("fast", "Fast mode", self.s.is_on("fast"), problem.as_deref().unwrap_or("Paid with usage credits, not your plan")));
        }
        let (decider, problem) = (set(&self.s, "decider", "free"), self.s.decider_problem.clone());
        let problem = if decider == "off" { String::new() } else { problem };
        if model != "own" { rows.push(self.choice("decide", "Decisions", decider, owned(&DECIDERS), &problem, "Checks if you are talking to Dive and if you are done.", "decider")) }
        rows.push(self.chatgpt_row());
        rows.push(self.openrouter_row());
        rows.push(self.own_row());
        rows.push(self.memory_row());
        if !self.s.commands.is_empty() {
            rows.push(self.commands_row());
        }
        if let Some(u) = self.s.update.clone() { rows.push(self.update_row(u)) }
        if !self.s.tasks.is_empty() {
            rows.push(self.twice(nth("twice", "history"), "Clear history", "Click again to clear", true, "clear"));
        }
        rows
    }

    // ---- what was done, and what is going on ----

    fn task(&mut self, t: &Task) -> Node {
        let (key, l) = (t.at.to_string(), self.l);
        let (on, id) = (self.panel.open == key, nth("task", &key));
        // what it was, by the last thing that was done for it. What went wrong stands out
        let (icon, color) = match t.status.as_str() {
            "done" => (t.steps.iter().rev().find(|s| !matches!(s.kind.as_str(), "key" | "wait" | "look" | "you")).map_or("check-bold", |s| step_icon(&s.kind)), l.soft),
            "error" => ("x-bold", l.accent),
            _ => ("stop-fill", l.soft),
        };
        let secs = format!("{:.1} s", t.secs);
        let when = when(t.at).0;
        // under the mouse the time makes room for doing it again. Not what another program gave: from here it would count as their own words, and those are a yes
        let end = if self.is_hot(id) && !self.s.running && t.by.is_empty() {
            let line = t.command.clone();
            let mut n = self.small_button(nth("redo", &key), "arrow-clockwise-bold", &format!("Again: {}", t.command), "Do it again", move |a| a.run(&line));
            n.margin = [-6.0, -6.0, -6.0, 0.0];
            n
        } else {
            text(when.clone(), SMALL.tabular(), l.soft)
        };
        let head = self.plain_row(vec![Node::icon(icon, 16.0, color), Node::text(t.command.clone(), NAME, if on { ALL } else { ONE }, l.ink).rest(), end]).fill(self.shade(id), ROUND);
        let mut head = self.button(head, id, format!("{} {when}", t.command), move |a| a.toggle(&key));
        head.expanded = Some(on);
        let (fold, _) = self.fold(id, on, |a| {
            let mut kids = vec![];
            if t.result != "Done" {
                kids.push(a.words(nth("result", t.at), t.result.clone(), PICK, l.ink).margin(0.0, 0.0, 6.0, 0.0));
            }
            kids.extend(t.steps.iter().map(|s| Node::row(vec![Node::icon(step_icon(&s.kind), 14.0, l.soft), Node::text(s.text.clone(), PICK, ALL, l.soft).rest(), text(s.t.clone(), SMALL.tabular(), l.soft)]).gap(9.0).pad(3.0, 0.0, 3.0, 0.0)));
            if !t.steps.is_empty() {
                kids.push(text(format!("Took {secs}"), SMALL, l.soft).pad(4.0, 0.0, 0.0, 23.0));
            }
            let mut both = vec![];
            if t.report.is_some() || t.files > 0 {
                let (report, job) = (t.report.clone(), t.job.clone());
                let name = if report.is_some() { "Open the report" } else if t.files > 1 { "Open the folder" } else { "Open the file" };
                both.push(a.big_button(nth("show", t.at), Some("arrow-square-out-bold"), name, false, move |a| match &report {
                    Some(r) => a.call("open_report", r.clone()),
                    None => a.call("open_job", job.clone()),
                }));
            }
            if t.by.is_empty() {
                let line = t.command.clone();
                both.push(a.big_button(nth("again", t.at), Some("arrow-clockwise-bold"), "Run again", false, move |a| a.run(&line)));
            }
            if !both.is_empty() { kids.push(Node::row(both).gap(8.0).margin(10.0, 0.0, 0.0, 0.0)) }
            vec![Node::column(kids).pad(0.0, 0.0, 16.0, 27.0)]
        });
        Node::column(vec![head, fold]).named(nth("item", t.at), Role::GenericContainer, "")
    }
    /// Ends one thing that goes on. It says so, because it is what they look for when something has to end now.
    fn stop_button(&mut self, id: Id, name: &str, run: impl Fn(&mut App) + 'static) -> Node {
        let l = self.l;
        let n = Node::row(vec![Node::icon("stop-fill", 12.0, l.ink), text("Stop", BOLD, l.ink)]).gap(7.0).middle().high(32.0).pad(0.0, 12.0, 0.0, 12.0).fill(self.shade(id), ROUND).line(l.edge, 1.5);
        let mut n = self.button(n, id, name, run);
        n.size = self.press(id);
        n
    }
    /// What Dive does itself right now, or the research it reads for: with its own way to end it, like all that goes on.
    fn goes_on(&mut self, key: &'static str, title: String, step: String, call: &'static str) -> Node {
        let l = self.l;
        let mut icon = Node::icon("circle-notch-bold", 16.0, l.accent);
        let round = self.turning();
        if let Kind::Icon { turn, .. } = &mut icon.kind { *turn = round }
        icon.alive = true;
        let mut name = text(title.clone(), NAME, l.ink).named(nth("job", key), Role::Label, title.clone());
        name.hint = title.clone();
        let x = self.stop_button(nth("stop", key), &format!("Stop: {title}"), move |a| a.call(call, Value::Null));
        Node::row(vec![icon, Node::column(vec![name, text(step, SMALL, l.soft)]).rest(), x]).gap(12.0).pad(7.0, 0.0, 7.0, 0.0)
    }
    /// One that is going on in the background.
    fn job(&mut self, j: &Job) -> Node {
        let (asks, key, l) = (j.status == "asking", j.id.to_string(), self.l);
        let secs = match j.began {
            Some(b) => {
                let n = self.epoch() / 1000.0 - b;
                self.wake(self.now + (1.0 - n.rem_euclid(1.0)) * 1000.0);
                n
            }
            None => j.secs,
        }.floor().max(0.0);
        let mut icon = Node::icon(if asks { "question-bold" } else { "circle-notch-bold" }, 16.0, if asks { l.ink } else { l.accent });
        if !asks {
            let round = self.turning();
            if let Kind::Icon { turn, .. } = &mut icon.kind {
                *turn = round;
            }
            icon.alive = true;
        }
        let mut name = text(j.title.clone(), NAME, l.ink).named(nth("job", &key), Role::Label, j.title.clone());
        name.hint = j.title.clone();
        let (open, stop) = (j.id.clone(), j.id.clone());
        let second = if asks {
            let mut n = text("Waiting for your answer", SMALL, l.ink);
            if let Kind::Text { line_below, .. } = &mut n.kind {
                *line_below = true;
            }
            Node::row(vec![self.button(n, nth("answer", &key), "Waiting for your answer", move |a| a.call("open_job", open.clone()))])
        } else {
            text(if j.step.is_empty() { "Starting".into() } else { j.step.clone() }, SMALL, l.soft)
        };
        let x = self.stop_button(nth("stop", &key), &format!("Stop: {}", j.title), move |a| a.call("stop_job", stop.clone()));
        let time = if secs < 60.0 { format!("{secs} s") } else { format!("{} min", (secs / 60.0).floor()) };
        Node::row(vec![icon, Node::column(vec![name, second]).rest(), text(time, SMALL.tabular(), l.soft), x]).gap(12.0).pad(7.0, 0.0, 7.0, 0.0)
    }
    /// How much of a plan is used up.
    fn used(&mut self, name: &'static str, u: Option<Used>) -> Option<Node> {
        let (u, l) = (u?, self.l);
        let part = self.ease(nth("used", name), "part", u.part.min(1.0) as f32, 400.0, SETTLE);
        let mut bar = Node::draw(0.0, 7.0, move |c, r| {
            let r = c.snap(r);
            c.fill(r, 3.5, l.rule);
            c.fill(Rect::new(r.x, r.y, (r.w * part).max(7.0), r.h), 3.5, l.accent);
        }).margin(6.0, 0.0, 5.0, 0.0);
        bar.w = None;
        let head = Node::row(vec![text(name, BOLD, l.ink).rest(), text(format!("{}%", (u.part * 100.0 + 0.5).floor()), BOLD.tabular(), l.ink)]);
        Some(Node::column(vec![head, bar, Node::text(format!("Resets {}", clock(u.again)), SMALL, ALL, l.soft)]).rest())
    }
    /// The question that is open. With a script this is where it is read.
    fn ask_box(&mut self) -> Node {
        let (l, wide) = (self.l, !self.s.code.is_empty());
        let mut kids = vec![Node::text(self.s.text.clone(), ASKED, ALL, l.ink)];
        if wide {
            let (id, code) = (id("ask/code"), self.s.code.clone());
            let mut n = self.words(id, code, Type::new(Face::Mono, 13.0).line(1.45), l.ink).pad(11.0, 13.0, 11.0, 13.0).margin(10.0, 0.0, 4.0, 0.0).line(l.edge, 1.5);
            (n.kind_of, n.max_h, n.scroll, n.radius) = (Use::Reading, (self.inner.1 - 330.0).clamp(120.0, 420.0), Some(self.scrolled(id)), ROUND);
            (n.role, n.name, n.focus) = (Role::Document, "The script".into(), self.ring(id, l.ink));
            kids.push(n);
        }
        let small = if self.s.heard.is_empty() { self.s.hint.clone() } else { format!("“{}”", self.s.heard) };
        if !small.is_empty() {
            kids.push(Node::text(small, SMALL, ALL, l.soft).margin(4.0, 0.0, 0.0, 0.0));
        }
        let yes = self.big_button(YES, None, "Allow", true, |a| a.call("answer", json!(true)));
        let no = self.big_button(NO, None, "Cancel", false, |a| a.call("answer", json!(false)));
        kids.push(Node::row(vec![yes, no]).gap(8.0).margin(14.0, 0.0, 0.0, 0.0));
        let mut n = Node::column(kids).pad(20.0, 0.0, 22.0, 0.0);
        (n.role, n.name, n.id) = (Role::AlertDialog, self.s.text.clone(), id("ask"));
        n
    }
    /// What there is to do, what it is for, and the buttons that do it.
    fn offer(&self, name: &str, small: &str, ways: Vec<Node>) -> Node {
        let mut row = vec![Node::column(vec![Node::text(name, NAME, ALL, self.l.ink), Node::text(small, SMALL, ALL, self.l.soft)]).rest()];
        row.extend(ways);
        Node::row(row).gap(8.0).margin(12.0, 0.0, 0.0, 0.0)
    }
    /// The ways to a model, as long as there is none. Claude Code is noticed once it is installed.
    fn model_box(&mut self) -> Node {
        let (l, busy) = (self.l, self.s.chatgpt.busy);
        let mut kids = vec![Node::text("Pick a model to start", ASKED, ALL, l.ink)];
        let get = self.big_button(nth("first", "claude"), None, if self.s.claude { "Sign in" } else { "Get Claude Code" }, false, |a| a.connect_claude());
        kids.push(self.offer("Claude", "on your Claude plan", vec![get]));
        let sign = if busy { self.big_button(nth("first", "cancel"), None, "Cancel", false, |a| a.call("cancel_sign_in", Value::Null)) } else { self.big_button(nth("first", "chatgpt"), None, "Sign in", false, |a| a.call("sign_in", Value::Null)) };
        kids.push(self.offer("ChatGPT", if busy { "waiting for the browser" } else { "on the plan you already have" }, vec![sign]));
        kids.extend(self.alert(self.s.note("chatgpt")));
        let key = self.big_button(nth("first", "key"), None, "Add a key", false, |a| {
            a.show_row("openrouter");
            a.focus_on(KEY, false);
        });
        kids.push(self.offer("OpenRouter", "with an API key, paid for what you use", vec![key]));
        let mut n = Node::column(kids).pad(6.0, 0.0, 8.0, 0.0);
        (n.role, n.name, n.id) = (Role::Group, "Pick a model to start".into(), id("first"));
        n
    }
    /// Opens a row of the settings and brings it into view.
    fn show_row(&mut self, key: &'static str) {
        self.go_to(Page::Settings);
        self.panel.open = key.into();
        self.focus_on(nth("row", key), false);
        self.show = Some(nth("item", key));
    }
    /// What macOS still keeps from Dive, with a way to allow each. Gone once all of it is allowed.
    fn allow_box(&mut self) -> Option<Node> {
        let (l, came) = (self.l, self.s.screen_came);
        let missing: Vec<_> = RIGHTS.into_iter().filter(|r| self.s.allowed[r[0]] == false || r[0] == "screen" && came).collect();
        if missing.is_empty() { return None }
        let mut kids = vec![Node::text("Allow Dive on this Mac", ASKED, ALL, l.ink)];
        for (i, [key, name, what_for]) in missing.into_iter().enumerate() {
            let (came, anew) = (key == "screen" && came, key == "screen" && (came || self.s.screen_asked));
            let small = if came { "allowed, works after a restart" } else if anew { "works after a restart" } else { what_for };
            let mut ways = vec![];
            if !came {
                let mut n = self.big_button(nth("allow", key), None, "Allow", i == 0 && !anew, move |a| {
                    a.s.screen_asked |= key == "screen";
                    a.call("allow", json!(key));
                });
                n.name = format!("Allow {name}");
                ways.push(n);
            }
            if anew { ways.push(self.big_button(nth("allow", "anew"), None, "Restart", i == 0, |a| a.call("restart", Value::Null))) }
            kids.push(self.offer(name, small, ways));
        }
        let mut n = Node::column(kids).pad(20.0, 0.0, 22.0, 0.0);
        (n.role, n.name, n.id) = (Role::Group, "Allow Dive on this Mac".into(), id("allow"));
        Some(n)
    }

    fn history_page(&mut self) -> Vec<Node> {
        let l = self.l;
        let filled = !self.panel.line.text.trim().is_empty();
        let mut kids = vec![];
        // in the background
        let behind = self.s.claude && filled;
        let (fold, k) = self.fold(nth("later", 0), behind, |a| {
            let id = nth("later", 1);
            let n = a.plain_row(vec![Node::icon("arrow-bend-down-right-bold", 15.0, l.ink), text("Do this in the background", NAME, l.ink).rest(), text(if MAC { "Shift-Return" } else { "Shift+Enter" }, SMALL, l.soft)]).fill(a.shade(id), ROUND);
            vec![a.button(n, id, "Do this in the background", |a| a.later())]
        });
        if k > 0.0 {
            kids.push(fold.margin(8.0, 0.0, 0.0, 0.0));
        }
        // on a Mac the place for what is not allowed says it
        if !self.s.problem.is_empty() && !(self.s.problem == MIC_BLOCKED && self.s.allowed.is_object()) {
            let blocked = self.s.problem == MIC_BLOCKED;
            let why = if blocked && MAC { "macOS keeps the microphone from Dive. Switch it on in System Settings, Privacy & Security, Microphone." } else if blocked { "Windows keeps the microphone from every app. Switch it on for apps and for desktop apps." } else { "Dive can't open a microphone. Plug one in, or pick another in Settings." };
            kids.extend(self.alert(why.into()).map(|n| n.margin(12.0, 0.0, 0.0, 0.0)));
            if blocked {
                let n = self.big_button(nth("form", "allow"), Some("microphone-fill"), "Allow the microphone", true, |a| {
                    a.call("allow_mic", Value::Null);
                    a.set_open(false); // it would lie over the switches
                });
                kids.push(Node::row(vec![n]).margin(12.0, 0.0, 0.0, 0.0));
            }
        }
        if self.s.ink {
            let n = self.big_button(nth("form", "wipe"), Some("eraser-bold"), "Clear drawing", false, |a| a.call("wipe", Value::Null));
            kids.push(Node::row(vec![n]).margin(12.0, 0.0, 0.0, 0.0));
        }
        // all that goes on, each with its own stop
        let jobs: Vec<Job> = self.s.jobs.iter().filter(|j| j.runs()).cloned().collect();
        let mut rows = vec![];
        if self.s.running && !self.s.command.is_empty() {
            rows.push(self.goes_on("front", self.s.command.clone(), self.s.steps.last().map_or("Working on it".into(), |s| s.text.clone()), "stop"));
        }
        if self.s.phase == "research" {
            rows.push(self.goes_on("research", "Research".into(), self.s.text.clone(), "stop_research"));
        }
        rows.extend(jobs.iter().map(|j| self.job(j)).collect::<Vec<_>>());
        if !rows.is_empty() {
            if rows.len() > 1 {
                let n = self.big_button(nth("form", "all"), Some("stop-fill"), &format!("Stop all {}", rows.len()), false, |a| a.call("stop_all", Value::Null));
                rows.push(Node::row(vec![n]).margin(8.0, 0.0, 4.0, 0.0));
            }
            let mut n = Node::column(rows).margin(12.0, 0.0, 0.0, 0.0);
            (n.role, n.name, n.id) = (Role::Group, "Going on now".into(), nth("form", "jobs"));
            kids.push(n);
        }
        let mut rows = vec![];
        // before the settings have come nobody knows whether there is one
        let lost = !self.s.keys.is_empty() && self.ready().is_empty();
        if lost { rows.push(self.model_box()) }
        let waits = self.s.phase == "starting" && !self.s.hint.is_empty();
        if waits { rows.push(Node::text(self.s.hint.clone(), NAME, ALL, l.ink).margin(if lost { 14.0 } else { 0.0 }, 0.0, 10.0, 0.0)) }
        if !self.s.tasks.is_empty() {
            let all: Vec<Task> = self.s.tasks.iter().take(40).cloned().collect();
            let mut day = String::new();
            for t in &all {
                let of = when(t.at).1;
                if of != day {
                    rows.push(text(of.clone(), DAY, l.soft).margin(if day.is_empty() { 4.0 } else { 18.0 }, 0.0, 4.0, 0.0));
                    day = of;
                }
                rows.push(self.task(t));
            }
        } else if !lost && jobs.is_empty() && self.s.loads.is_empty() && !self.s.keys.is_empty() {
            let say = here("open Notepad");
            let how = if self.s.set("mode") == "key" { format!(" Hold {} and say “{say}”.", title(self.s.set("talk_key"))) } else if self.s.problem.is_empty() { format!(" Say “{}, {say}”.", self.s.first_wake()) } else { String::new() };
            rows.push(Node::text(format!("Nothing done yet.{how}"), NAME, ALL, l.ink));
        }
        let n = Node::column(rows).margin(14.0, 0.0, 24.0, 0.0).named(nth("form", "tasks"), Role::List, "History");
        kids.push(n);
        kids
    }
    fn settings_page(&mut self) -> Vec<Node> {
        let mut kids = vec![];
        if let Some((five, week)) = self.s.limits.filter(|_| self.s.claude) {
            let both: Vec<Node> = [self.used("5 hours", five), self.used("Week", week)].into_iter().flatten().collect();
            kids.push(Node::row(both).gap(28.0).top().margin(20.0, 0.0, 14.0, 0.0));
        }
        let mut rows = vec![];
        for (i, n) in self.settings_rows().into_iter().enumerate() {
            if i > 0 {
                rows.push(self.rule());
            }
            rows.push(n);
        }
        kids.push(Node::column(rows).margin(6.0, 0.0, 24.0, 0.0).named(nth("form", "settings"), Role::List, "Settings"));
        kids
    }
    /// What Dive does now, in a few words.
    fn status(&self) -> String {
        let (s, jobs) = (&self.s, self.s.jobs.iter().filter(|j| j.runs()).count());
        match s.phase.as_str() {
            "asking" => "Waiting for your answer".into(),
            "listening" => "Listening".into(),
            "starting" => s.text.clone(),
            "" => "Starting".into(),
            _ if s.running => if s.text.is_empty() { "Working on it".into() } else { s.text.clone() },
            _ if !s.loads.is_empty() => s.loads.clone(),
            _ if s.problem == MIC_BLOCKED => "Microphone blocked".into(),
            _ if !s.problem.is_empty() => "No microphone".into(),
            _ if jobs == 1 => "1 task in the background".into(),
            _ if jobs > 1 => format!("{jobs} tasks in the background"),
            _ if s.set("mode") == "key" => format!("Hold {} and talk", s.set("talk_key")),
            _ if !s.listening => "Not listening".into(),
            _ => format!("Say “{}”", s.first_wake()),
        }
    }
    /// Where every window on a Mac has it. The cross comes with the mouse.
    pub fn close_button(&mut self) -> Node {
        let id = nth("form", "close");
        let near = self.ease(id, "near", if self.is_hot(id) { 1.0 } else { 0.0 }, 120.0, EASE_OUT);
        let n = Node::draw(22.0, 36.0, move |c, r| {
            let (x, y) = (r.x + 7.0, r.y + r.h / 2.0);
            c.oval(x, y, 7.0, 7.0, ON_ORANGE);
            c.oval(x, y, 5.5, 5.5, RED);
            c.icon("x-bold", x - 4.0, y - 4.0, 8.0, 0.0, ON_ORANGE.alpha(near));
        });
        let mut n = self.button(n, id, "Close", |a| a.set_open(false));
        (n.hint, n.radius, n.focus) = ("Close".into(), 18.0, self.ring(id, ON_ORANGE));
        n
    }
    /// The orange part, which the shape has become: what it does, the line for commands, and the small circle that it goes back into.
    fn head(&mut self, left: f32) -> Node {
        let status = self.status();
        let mut says = text(status.clone(), STATUS, ON_ORANGE).rest().named(nth("form", "status"), Role::Status, status);
        says.hint = self.s.text.clone();
        let mut top = if MAC { vec![self.close_button(), says] } else { vec![says] };
        // before it can hear them there is nothing to switch
        if self.s.set("mode") != "key" && self.s.loads.is_empty() {
            let on = self.s.listening;
            let name = if on { "Stop listening" } else { "Start listening" };
            let mut n = self.small_button(nth("form", "mic"), if on { "microphone-fill" } else { "microphone-slash-fill" }, name, name, move |a| a.call("listen", json!(!on)));
            let lit = self.ease(nth("form", "mic"), "lit", if self.is_hot(nth("form", "mic")) { 0.14 } else { 0.0 }, 120.0, EASE_OUT);
            (n.fill, n.focus) = (ON_ORANGE.alpha(lit), self.ring(nth("form", "mic"), ON_ORANGE));
            for k in &mut n.kids { if let Kind::Icon { color, size, .. } = &mut k.kind { (*color, *size) = (ON_ORANGE, 19.0) } }
            top.push(n);
        }
        // the last to come and the first to go
        let id = nth("form", "dot");
        let (k, near) = (((self.unfolded() - 0.72) / 0.28).clamp(0.0, 1.0), self.ease(id, "near", if self.is_hot(id) { 1.0 } else { 0.0 }, 160.0, SETTLE));
        let n = Node::draw(36.0, 36.0, move |c, r| {
            let (x, y) = (r.x + r.w / 2.0, r.y + r.h / 2.0);
            c.oval(x, y, (13.0 + near * 2.0) * k, (13.0 + near * 2.0) * k, ON_ORANGE);
            c.oval(x, y, (4.0 - near * 0.5) * k, (4.0 - near * 0.5) * k, ORANGE);
        }).margin(0.0, 0.0, 0.0, 2.0);
        let mut n = self.button(n, id, "Back to the dot", |a| a.set_open(false));
        (n.size, n.hint, n.radius, n.focus) = (self.press(id), "Back to the dot".into(), 18.0, self.ring(id, ON_ORANGE));
        top.push(n);
        let filled = !self.panel.line.text.trim().is_empty();
        let send = if self.s.running {
            Some(self.send(nth("send", 0), "stop-fill", "Stop", |a| a.call("stop", Value::Null)))
        } else if filled {
            Some(self.send(nth("send", 0), "arrow-up-bold", "Run", |a| a.enter_in(LINE, Default::default())))
        } else {
            None
        };
        let line = self.field_box(LINE, "Or type a command", "Command", send);
        Node::column(vec![Node::row(top).gap(2.0).high(60.0).margin(0.0, -9.0, 0.0, 0.0), line]).high(TOP).pad(4.0, left, 0.0, left)
    }
    /// Everything in the window.
    pub fn window_view(&mut self) -> Node {
        let (l, wide) = (self.l, (self.inner.0 - SIDE * 2.0).min(WIDEST));
        let left = (self.inner.0 - wide) / 2.0;
        let top = self.head(left);
        // two pages, with a line under the one that is open
        let mut head = vec![];
        let (mut x, mut line) = (0.0, (0.0, 0.0));
        for (page, name) in [(Page::History, "History"), (Page::Settings, "Settings")] {
            let (id, on) = (nth("page", name), self.page == page);
            let t = self.p.text(name, TAB, f32::INFINITY, ONE);
            if on {
                line = (x, t.w);
            }
            x += t.w + 28.0;
            let n = Node::row(vec![text(name, TAB, if on || self.is_hot(id) { l.ink } else { l.soft })]).high(HEAD - 3.0).margin(0.0, 28.0, 0.0, 0.0);
            let mut n = self.button(n, id, name, move |a| {
                a.panel.open.clear();
                a.go_to(page);
            });
            (n.role, n.checked) = (Role::Tab, Some(on));
            head.push(n);
        }
        head.push(Node::column(vec![]).rest());
        // which model answers, one click from picking another one
        let model = self.s.set("model").to_string();
        if let Some(name) = self.ready().iter().find(|o| o[0] == model).map(|o| o[1].trim_start_matches("Claude ")) {
            let id = nth("form", "model");
            let short = if model == "auto" { "Picked per task" } else { name };
            let n = Node::row(vec![text(short, BOLD, l.ink), Node::icon("caret-down-bold", 12.0, l.soft)]).gap(7.0).high(34.0).pad(0.0, 10.0, 0.0, 10.0).margin(0.0, -10.0, 0.0, 0.0).fill(self.shade(id), ROUND);
            let mut n = self.button(n, id, format!("Model: {name}"), |a| a.show_row("model"));
            n.size = self.press(id);
            head.push(n);
        }
        let (a, w) = (self.ease(nth("head", "line"), "x", line.0, 260.0, SETTLE), self.ease(nth("head", "line"), "w", line.1, 260.0, SETTLE));
        let mut under = Node::draw(0.0, 3.0, move |c, r| {
            c.fill(c.snap(Rect::new(r.x, r.y + 2.0, r.w, 1.0)), 0.0, l.rule);
            c.fill(c.snap(Rect::new(r.x + left + a, r.y, w, 3.0)), 1.5, l.accent);
        });
        under.w = None;
        let mut kids = if self.s.phase == "asking" { vec![self.ask_box(), self.rule()] } else { vec![] };
        kids.extend(self.allow_box().into_iter().flat_map(|n| [n, self.rule()]));
        if self.page == Page::History { kids.extend(self.update_box().into_iter().flat_map(|n| [n, self.rule()])) }
        kids.extend(if self.page == Page::Settings { self.settings_page() } else { self.history_page() });
        let page = Node::row(vec![Node::column(kids).wide(wide)]).top().pad(0.0, 0.0, 0.0, left);
        let mut body = Node::column(vec![page]).named(BODY, Role::ScrollView, if self.page == Page::Settings { "Settings" } else { "History" });
        (body.max_h, body.scroll) = ((self.inner.1 - TOP - HEAD).max(60.0), Some(self.scrolled(BODY)));
        Node::column(vec![top, Node::row(head).pad(0.0, left, 0.0, left), under, body])
    }
}
