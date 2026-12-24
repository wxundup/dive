//! The opened panel: a line for commands, what goes on in the background, what was done, and the settings.
use crate::app::{App, DEEP, GAP, INK, Page, SOFT, TEXT, WELL, WELL_2, nth};
use crate::bar::{note, step_icon};
use crate::boxes::{Id, Node, Use};
use crate::field::Field;
use crate::paint::{ALL, Color, EASE_OUT, Face, ONE, PRETTY, Rect, SETTLE, Type, rgb};
use crate::pip::{COATS, EARS, Look, Mood, WEARS, still};
use crate::state::{Job, State, Task, Used, title};
use accesskit::Role;
use dive_types::{Value, json};
use std::collections::HashMap;
use windows::Win32::Foundation::{FILETIME, SYSTEMTIME};
use windows::Win32::Globalization::{GetDateFormatEx, GetTimeFormatEx, TIME_NOSECONDS};
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime};
use windows::core::{PCWSTR, w};

// Seconds until the answer starts, and what 1,000 replies cost on OpenRouter. Measured in December 2026, see docs/models.md.
type Offer = [&'static str; 5];
const PLAN: &str = "Your plan";
const CLAUDE: [Offer; 4] = [["haiku", "Claude Haiku 5.5", "", "0.6 s", PLAN], ["sonnet", "Claude Sonnet 5.6", "", "0.6 s", PLAN], ["opus", "Claude Opus 5.6", "", "0.6 s", PLAN], ["auto", "Claude, picked per task", "", "", PLAN]];
const PAID: [Offer; 4] = [["glm", "GLM 5.3 + Luna", "", "0.5 s", "$0.31"], ["luna", "GPT-6 Luna", "", "0.8 s", "$0.08"], ["deepseek", "DeepSeek 4.1 Flash", "more mistakes", "0.5 s", "$0.16"], ["qwen", "Qwen4", "", "0.9 s", "$0.18"]];
const CHATGPT: Offer = ["chatgpt", "ChatGPT", "", "", PLAN];
const NEMOTRON: Offer = ["nemotron", "Nemotron", "simple commands only", "", "Free"];
const BEHIND: [Offer; 3] = [["opus", "Claude Opus 5.6", "", "", ""], ["sonnet", "Claude Sonnet 5.6", "", "", ""], ["auto", "Picked per task", "", "", ""]];
const DECIDERS: [Offer; 3] = [["free", "Free model", "Perplexity Decider", "", "Free"], ["jev", "Paid model", "Jev", "", "About $0.01 per 1,000"], ["off", "Off", "", "", ""]];
const KINDS: [(&str, &str); 3] = [("about", "About you"), ("habits", "Habits"), ("recent", "Recent")];
const CALLED: [(&str, &str); 15] = [("apricot", "Apricot"), ("oat", "Oat"), ("butter", "Butter"), ("rose", "Rose"), ("moss", "Moss"), ("sky", "Sky"), ("slate", "Slate"), ("paddle", "Paddle ears"), ("round", "Round ears"),
    ("pointed", "Pointed ears"), ("floppy", "Floppy ears"), ("none", "Nothing"), ("headphones", "Headphones"), ("beanie", "Beanie"), ("bow", "Bow tie")];

const WIDE: f32 = 388.0;
pub const INSET: f32 = 12.0;
pub const WRITTEN: Type = Type::new(Face::Strong, 15.0);
const NAME: Type = Type::new(Face::Strong, 14.0);
const SMALL: Type = Type::new(Face::Text, 13.0);
const PICK: Type = Type::new(Face::Text, 13.5);
const BOLD: Type = Type::new(Face::Strong, 13.5);
const TINY: Type = Type::new(Face::Text, 12.5);
/// The line for commands, the key and the new wake phrase.
pub const LINE: Id = 21;
pub const KEY: Id = 23;
pub const PHRASE: Id = 25;
pub const LIST: Id = 27;

/// What was opened, picked and written in the panel. Gone when it closes.
pub struct Panel {
    /// the row that is open
    pub open: String,
    pub line: Field,
    pub key: Field,
    pub phrase: Field,
    /// the key was sent and nothing came back yet
    busy: bool,
    wakes: usize,
    kind: &'static str,
    /// what was asked twice about, and until when a second click counts
    sure: HashMap<Id, f64>,
}
impl Default for Panel {
    fn default() -> Panel {
        Panel { open: String::new(), line: Field::new(2000, false), key: Field::new(300, true), phrase: Field::new(60, false), busy: false, wakes: 0, kind: "about", sure: HashMap::new() }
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
            _ => None,
        }
    }
    /// The settings came anew: an answer to a key or a phrase that was sent.
    pub fn settings_came(&mut self, s: &State) {
        self.busy = false;
        if s.cloud && s.note("openrouter").is_empty() {
            self.key.clear();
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
        self.sure.clear();
        (self.busy, self.kind) = (false, "about");
    }
}
fn called(k: &str) -> &'static str {
    CALLED.iter().find(|c| c.0 == k).map_or("", |c| c.1)
}
fn text(s: impl Into<String>, t: Type, c: Color) -> Node {
    Node::text(s, t, ONE, c)
}
/// A time as this PC writes it, "3:45 PM", with the day in front when it is not today.
pub fn clock(secs: f64) -> String {
    unsafe {
        let ticks = ((secs + 11_644_473_600.0) * 1e7).max(0.0) as u64;
        let (mut utc, mut here) = (SYSTEMTIME::default(), SYSTEMTIME::default());
        if FileTimeToSystemTime(&FILETIME { dwLowDateTime: ticks as u32, dwHighDateTime: (ticks >> 32) as u32 }, &mut utc).is_err() || SystemTimeToTzSpecificLocalTime(None, &utc, &mut here).is_err() {
            return String::new();
        }
        let (mut out, today) = ([0u16; 80], GetLocalTime());
        let word = |b: &[u16], n: i32| String::from_utf16_lossy(&b[..(n - 1).max(0) as usize]);
        let n = GetTimeFormatEx(PCWSTR::null(), TIME_NOSECONDS, Some(&here), PCWSTR::null(), Some(&mut out));
        let time = word(&out, n);
        if (here.wYear, here.wMonth, here.wDay) == (today.wYear, today.wMonth, today.wDay) {
            return time;
        }
        let n = GetDateFormatEx(PCWSTR::null(), Default::default(), Some(&here), w!("ddd"), Some(&mut out), PCWSTR::null());
        format!("{} {time}", word(&out, n))
    }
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
            self.go_to(Page::Tasks);
        }
    }
    /// Enter in a text field.
    pub fn enter_in(&mut self, id: Id, held: crate::app::Held) {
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
    }

    // ---- pieces ----

    /// A round button inside a text field, for what Enter does.
    fn send(&mut self, id: Id, icon: &'static str, name: &str, run: impl Fn(&mut App) + 'static) -> Node {
        let n = Node::row(vec![Node::icon(icon, 15.0, INK)]).middle().wide(30.0).high(30.0).margin(0.0, 3.0, 0.0, 0.0).fill(self.accent(), 10.0);
        let mut n = self.button(n, id, name, run);
        let to = self.press(id);
        n.size = self.ease(id, "press", to, 100.0, EASE_OUT);
        n.focus = self.ring(id, TEXT);
        n
    }
    /// A text field with what is written in it, the caret and the selection.
    fn field_box(&mut self, id: Id, empty: &'static str, name: &'static str, send: Option<Node>) -> Node {
        let here = self.focus == id && self.active;
        let caret = here && self.caret_on();
        let (p, accent) = (self.p.clone(), self.accent());
        let Some(f) = self.panel.field(id) else { return Node::column(vec![]) };
        let (shown, slid, long) = (f.shown(), f.slid.clone(), if f.secret { String::new() } else { f.text.clone() });
        let words = p.text(&shown.text, WRITTEN, f32::INFINITY, ONE);
        let hint = shown.text.is_empty().then(|| p.text(empty, Type::new(Face::Text, 15.0), f32::INFINITY, ONE));
        let mut n = Node::draw(0.0, 36.0, move |c, r| {
            let (x, y) = (r.x + INSET - slid.get(), r.y + ((r.h - words.h) / 2.0).ceil() + 1.0);
            if let Some(h) = &hint {
                c.clip(Rect::new(r.x + INSET, r.y, r.w - INSET - 4.0, r.h), |c| c.text(h, r.x + INSET, y, SOFT));
            }
            c.clip(Rect::new(r.x + INSET, r.y, r.w - INSET - 3.0, r.h), |c| {
                c.text(&words, x, y, TEXT);
                let (a, b) = (words.caret(shown.marked.0).0, words.caret(shown.marked.1).0);
                if here && b > a {
                    let light = Rect::new(x + a, r.y + (r.h - 19.0) / 2.0, b - a, 19.0);
                    c.fill(light, 0.0, accent);
                    c.clip(light, |c| c.text(&words, x, y, INK));
                }
                if let Some((a, b)) = shown.composing {
                    let (a, b) = (words.caret(a).0, words.caret(b).0);
                    c.fill(c.snap(Rect::new(x + a, r.y + 27.0, b - a, 1.0)), 0.0, TEXT);
                }
                if caret {
                    c.fill(c.snap(Rect::new(x + words.caret(shown.caret).0, r.y + (r.h - 19.0) / 2.0, 1.0, 19.0)), 0.0, TEXT);
                }
            });
        });
        n.w = None;
        n.h = Some(36.0);
        let mut n = n.rest().named(id, if id == KEY { Role::PasswordInput } else { Role::TextInput }, name);
        (n.kind_of, n.value) = (Use::Field, Some(if long.is_empty() { String::new() } else { long }));
        let mut kids = vec![n];
        kids.extend(send);
        let to = if self.focus == id { WELL_2.a } else { WELL.a };
        Node::row(kids).high(36.0).fill(self.shade(nth("box", id), to), 12.0)
    }
    /// What opens under a row, and folds away again.
    fn fold(&mut self, id: Id, on: bool, make: impl FnOnce(&mut App) -> Vec<Node>) -> (Node, f32) {
        let k = self.ease(id, "fold", if on { 1.0 } else { 0.0 }, 260.0, SETTLE);
        let mut n = Node::column(if k > 0.0 { make(self) } else { vec![] });
        (n.fold, n.inert) = (Some(k), !on);
        (n, k)
    }
    fn item(&mut self, id: Id, on: bool, kids: Vec<Node>) -> Node {
        let fill = self.shade(id, if on || self.is_hot(id) { WELL.a } else { 0.0 });
        Node::column(kids).fill(fill, 14.0).named(id, Role::GenericContainer, "")
    }
    /// The settings have rows of one height, less on a low screen.
    fn row_high(&self) -> f32 {
        if self.inner.1 <= 800.0 { 29.0 } else { 33.0 }
    }
    fn group_gap(&self) -> f32 {
        if self.inner.1 <= 800.0 { 0.0 } else { 8.0 }
    }
    fn plain_row(&self, kids: Vec<Node>) -> Node {
        let y = if self.inner.1 <= 800.0 { 3.0 } else { 5.0 };
        Node::row(kids).gap(9.0).at_least(self.row_high()).pad(y, 10.0, y, 10.0)
    }
    /// A row of the settings that opens: what it is, and what is set.
    fn setting(&mut self, key: &'static str, name: &'static str, now: String, under: &str, make: impl FnOnce(&mut App) -> Vec<Node>) -> Node {
        let (on, id) = (self.panel.open == key, nth("row", key));
        let turn = self.ease(id, "turn", if on { 180.0 } else { 0.0 }, 240.0, SETTLE);
        let mut car = Node::icon("caret-down-bold", 12.0, TEXT);
        if let crate::boxes::Kind::Icon { turn: t, .. } = &mut car.kind {
            *t = turn;
        }
        let head = self.plain_row(vec![text(name, NAME, TEXT).rest_whole(), text(now.clone(), SMALL, SOFT), car]).fill(Color::NONE, 14.0);
        let mut head = self.button(head, id, format!("{name} {now}"), move |a| a.toggle(key));
        head.expanded = Some(on);
        let (fold, _) = self.fold(id, on, |a| vec![Node::column(make(a)).pad(0.0, 4.0, 5.0, 4.0)]);
        let mut kids = vec![head];
        kids.extend(why(under));
        kids.push(fold);
        self.item(nth("item", key), on, kids)
    }
    /// One line to click in an open row.
    fn pick(&mut self, id: Id, name: &str, kids: Vec<Node>, run: impl Fn(&mut App) + 'static) -> Node {
        let set = self.page == Page::Settings;
        let fill = if self.is_hot(id) { WELL } else { Color::NONE };
        let y = if set { 4.0 } else { 5.0 };
        let n = Node::row(kids).gap(8.0).at_least(if set { 30.0 } else { 32.0 }).pad(y, 10.0, y, 10.0).fill(fill, 10.0);
        let mut n = self.button(n, id, name, run);
        (n.size, n.stop) = (self.press(id), true);
        n
    }
    fn act_row(&mut self, id: Id, icon: &'static str, name: &str, run: impl Fn(&mut App) + 'static) -> Node {
        self.pick(id, name, vec![Node::text(name, BOLD, ALL, TEXT).rest(), Node::icon(icon, 13.5, TEXT)], run)
    }
    fn switch(&mut self, id: Id, on: bool) -> Node {
        let (k, wide, accent) = (self.ease(id, "slide", if on { 1.0 } else { 0.0 }, 260.0, SETTLE), if self.is_down(id) { 19.0 } else { 16.0 }, self.accent());
        let (light, wide) = (self.ease(id, "light", if on { 1.0 } else { 0.0 }, 200.0, EASE_OUT), self.ease(id, "wide", wide, 160.0, SETTLE));
        Node::draw(36.0, 22.0, move |c, r| {
            let r = c.snap(r);
            // colors mix by how much of each is there, as in a browser
            let a = WELL_2.a + (1.0 - WELL_2.a) * light;
            c.fill(r, 11.0, WELL_2.alpha(1.0).mix(accent, light / a).alpha(a));
            c.fill(Rect::new(r.x + 3.0 + 14.0 * k, r.y + 3.0, wide, 16.0), 8.0, TEXT);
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
            let n = self.plain_row(vec![text(name, NAME, TEXT).rest_whole(), Node::icon("trash-bold", 14.0, TEXT)]).fill(Color::NONE, 14.0);
            self.button(n, id, name, run)
        } else {
            self.act_row(id, "trash-bold", name, run)
        }
    }

    // ---- the settings ----

    fn choice(&mut self, key: &'static str, name: &'static str, value: String, options: Vec<[String; 5]>, under: &str, hint: &'static str, set: &'static str) -> Node {
        let now = options.iter().find(|o| o[0] == value).map_or(value.clone(), |o| o[1].clone());
        self.setting(key, name, now, under, move |a| {
            let mut kids: Vec<Node> = options.into_iter().map(|[v, label, but, start, price]| {
                let id = nth(key, &v);
                let mut words = vec![Node::text(label.clone(), PICK, ALL, TEXT)];
                if !but.is_empty() {
                    // on the same line as the name, smaller
                    let down = a.p.text("a", PICK, f32::INFINITY, ONE).base - a.p.text("a", TINY, f32::INFINITY, ONE).base;
                    words.push(text(but, TINY, SOFT).margin(down, 0.0, 0.0, 7.0));
                }
                let mut row = vec![if words.len() > 1 { Node::row(words).top().rest() } else { words.remove(0).rest() }];
                if !start.is_empty() {
                    row.push(text(start, SMALL.tabular(), SOFT).right());
                }
                if !price.is_empty() {
                    let mut n = text(price, SMALL.tabular(), SOFT).right();
                    n.min_w = 58.0;
                    row.push(n);
                }
                row.push(Node::icon("check-bold", 13.5, if v == value { TEXT } else { Color::NONE }));
                let (on, pick) = (v == value, v.clone());
                let mut n = a.pick(id, &label, row, move |a| {
                    let v = if set == "microphone" && pick.is_empty() { Value::Null } else { json!(pick) };
                    a.call("set", json!({ set: v }));
                    a.toggle(key);
                });
                (n.role, n.checked) = (Role::RadioButton, Some(on));
                n
            }).collect();
            if !hint.is_empty() {
                kids.push(note(hint, true));
            }
            kids
        })
    }
    fn wake_row(&mut self) -> Node {
        let all = self.s.wake();
        self.setting("wake", "Wake phrase", all.iter().map(|p| p.say.clone()).collect::<Vec<_>>().join(", "), "", move |a| {
            let (many, teach) = (all.len() > 1, a.s.teach.clone());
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
                let mut words = vec![Node::text(p.say.clone(), PICK, ALL, TEXT)];
                if !small.is_empty() {
                    words.push(Node::text(small, TINY, ALL, SOFT));
                }
                let id = nth("wake", &p.say);
                let hot = a.is_hot(id);
                let (mut own, on, say) = (vec![Node::row(vec![Node::column(words).rest()]).at_least(30.0).pad(4.0, 10.0, 4.0, 10.0).fill(if hot { WELL } else { Color::NONE }, 10.0).named(id, Role::GenericContainer, "").rest()], learns.is_some(), p.say.clone());
                let mut n = a.small_button(nth("teach", &p.say), "microphone-fill", 18.0, TEXT, &format!("Teach Dive how you say {}", p.say), move |a| if on { a.call("end_teaching", Value::Null) } else { a.call("teach", json!(say)) });
                if on {
                    n.fill = WELL_2;
                }
                n.hint = "Teach Dive how you say it".into();
                own.push(n);
                if many {
                    let say = p.say.clone();
                    let mut n = a.small_button(nth("drop", &p.say), "trash-bold", 18.0, TEXT, &format!("Remove {}", p.say), move |a| a.call("drop_wake", json!(say)));
                    n.hint = "Remove".into();
                    own.push(n);
                }
                let mut n = Node::row(own).gap(4.0);
                n.stop = true;
                kids.push(n);
            }
            let send = (!a.panel.phrase.text.trim().is_empty()).then(|| {
                let mut n = a.send(nth("send", 1), "check-bold", "Add the phrase", |a| a.enter_in(PHRASE, Default::default()));
                n.hint = "Add".into();
                n
            });
            let mut n = a.field_box(PHRASE, "Add one, like Hey Jarvis", "New wake phrase", send).margin(2.0, 6.0, 5.0, 6.0);
            n.stop = true;
            kids.push(n);
            kids.extend(alert(a.s.note("wake")));
            kids
        })
    }
    fn chatgpt_row(&mut self) -> Node {
        let c = self.s.chatgpt.clone();
        self.setting("chatgpt", "ChatGPT", (if c.busy { "Waiting for the browser" } else if c.on { "Signed in" } else { "Not signed in" }).into(), "", move |a| {
            let mut kids: Vec<Node> = alert(a.s.note("chatgpt")).into_iter().collect();
            if c.on {
                kids.push(note(c.email, true));
                kids.push(a.act_row(nth("gpt", "usage"), "arrow-square-out-bold", "Manage usage", |a| a.call("browse", json!("usage"))));
                kids.push(a.act_row(nth("gpt", "out"), "sign-out-bold", "Sign out", |a| a.call("sign_out", Value::Null)));
            } else if c.busy {
                kids.push(a.cta(nth("gpt", "cancel"), None, "Cancel", |a| a.call("cancel_sign_in", Value::Null)).margin(2.0, 6.0, 5.0, 6.0));
            } else {
                kids.push(note("Uses the plan you already have. No API key needed.", true));
                kids.push(a.cta(nth("gpt", "in"), Some("open-ai-logo-bold"), "Continue with ChatGPT", |a| a.call("sign_in", Value::Null)).margin(2.0, 6.0, 5.0, 6.0));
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
            let mut n = a.field_box(KEY, if cloud { "Replace the key" } else { "Paste your API key" }, "OpenRouter API key", send).margin(2.0, 6.0, 5.0, 6.0);
            n.stop = true;
            let mut kids = vec![n];
            kids.extend(alert(a.s.note("openrouter")));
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
                note("Background tasks work in this browser, out of your sight. Sign in once to each site where they should work for you, then close it.", false),
                a.act_row(nth("browser", "open"), "arrow-square-out-bold", "Open it to sign in", |a| {
                    a.close();
                    a.call("browser_sign_in", json!(""));
                }),
            ]
        })
    }
    /// The real one above shows every choice at once.
    fn character_row(&mut self) -> Node {
        let look = self.look_now();
        self.setting("look", "Character", called(&look.coat).into(), "", move |a| {
            let row = |a: &mut App, key: &'static str, name: &'static str, all: Vec<&'static str>| {
                let first = key == "coat";
                let faces = all.into_iter().map(|v| {
                    let (mut new, id) = (look.clone(), nth(key, v));
                    let on = match key {
                        "coat" => std::mem::replace(&mut new.coat, v.into()) == v,
                        "ears" => std::mem::replace(&mut new.ears, v.into()) == v,
                        _ => std::mem::replace(&mut new.wear, v.into()) == v,
                    };
                    let face = if first {
                        let c = rgb(COATS.iter().find(|c| c.0 == v).map_or(0, |c| c.1[0]));
                        Node::draw(22.0, 22.0, move |k, r| {
                            let r = k.snap(r);
                            if on {
                                k.fill(r.grow(4.0), 15.0, TEXT);
                                k.fill(r.grow(2.0), 13.0, DEEP);
                            }
                            k.fill(r, 11.0, c);
                        })
                    } else {
                        let mut shown = new.clone();
                        if key == "ears" {
                            shown.wear = "none".into();
                        }
                        Node::draw(44.0, 44.0, move |k, r| k.moved(r.x, r.y, |k| still(k, 44.0, &shown, if key == "ears" { Mood::Hear } else { Mood::Idle }, false)))
                    };
                    let fill = a.shade(id, if on && !first { WELL_2.a } else if a.is_hot(id) && !(on && first) { WELL.a } else { 0.0 });
                    let n = Node::row(vec![face]).middle().high(if first { 36.0 } else { 48.0 }).fill(fill, 12.0).rest();
                    let v = json!({"look": {"coat": new.coat, "ears": new.ears, "wear": new.wear}});
                    let mut n = a.button(n, id, called(v_name(key, &new)), move |a| a.call("set", v.clone()));
                    (n.size, n.role, n.checked, n.hint) = (a.press(id), Role::RadioButton, Some(on), n.name.clone());
                    n
                }).collect();
                let mut n = Node::row(faces).gap(4.0).pad(3.0, 6.0, 5.0, 6.0);
                (n.stop, n.role, n.name, n.id) = (true, Role::RadioGroup, name.into(), nth("faces", key));
                n
            };
            let mut kids = vec![row(a, "coat", "Color", COATS.iter().map(|c| c.0).collect()), row(a, "ears", "Ears", EARS.to_vec()), row(a, "wear", "Wears", WEARS.to_vec())];
            kids.push(a.flip(nth("look", "idle"), "Stay on screen when idle", a.s.is_on("idle_mark"), "idle_mark"));
            kids
        })
    }
    /// A line with a switch in an open row.
    fn flip(&mut self, id: Id, name: &'static str, on: bool, set: &'static str) -> Node {
        let sw = self.switch(id, on);
        let mut n = self.pick(id, name, vec![Node::text(name, PICK, ALL, TEXT).rest(), sw], move |a| a.call("set", json!({ set: !on })));
        (n.role, n.checked) = (Role::Switch, Some(on));
        n
    }
    /// One kind at a time, so that a full memory still fits on the screen.
    fn memory_row(&mut self) -> Node {
        let all = [self.s.about.clone(), self.s.habits.clone(), self.s.recent.clone()];
        let (keeps, facts) = (self.s.is_on("memory"), all[0].len() + all[1].len());
        let head = if !keeps { "Off".into() } else if facts > 0 { format!("{facts} fact{}", if facts == 1 { "" } else { "s" }) } else { "On".into() };
        self.setting("memory", "Memory", head, "", move |a| {
            let mut kids = vec![a.flip(nth("memory", "keep"), "Remember things about me", keeps, "memory")];
            let there: Vec<usize> = (0..3).filter(|i| !all[*i].is_empty()).collect();
            let now = there.iter().copied().find(|i| KINDS[*i].0 == a.panel.kind).or(there.first().copied());
            if there.len() > 1 {
                let tabs = there.iter().map(|&i| {
                    let (id, on) = (nth("kind", i), Some(i) == now);
                    let fill = a.shade(id, if on { WELL_2.a } else if a.is_hot(id) { WELL.a } else { 0.0 });
                    let n = Node::row(vec![text(KINDS[i].1, BOLD, if on { TEXT } else { SOFT })]).middle().high(28.0).fill(fill, 10.0).rest_whole();
                    let mut n = a.button(n, id, KINDS[i].1, move |a| a.panel.kind = KINDS[i].0);
                    (n.size, n.checked) = (a.press(id), Some(on));
                    n
                }).collect();
                kids.push(Node::row(tabs).gap(4.0).pad(3.0, 6.0, 5.0, 6.0));
            }
            if let Some(i) = now {
                let facts = all[i].iter().enumerate().map(|(n, f)| {
                    let drop = nth("forget", format!("{n}{f}"));
                    let color = if a.is_hot(drop) || a.focus == drop && a.focus_seen { TEXT } else { SOFT };
                    let fact = f.clone();
                    let mut x = a.small_button(drop, "x-bold", 11.0, color, &format!("Forget: {f}"), move |a| a.call("forget_fact", json!(fact))).wide(26.0).high(22.0);
                    (x.radius, x.hint) = (8.0, "Forget".into());
                    let mut li = Node::row(vec![a.words(nth("fact", format!("{n}{f}")), f.clone(), PICK.line(1.3), ALL, TEXT).pad(2.0, 0.0, 2.0, 0.0).rest(), x]).gap(6.0).top().pad(3.0, 4.0, 3.0, 10.0);
                    li.stop = true;
                    li
                }).collect();
                let mut list = Node::column(facts).pad(0.0, 0.0, 3.0, 0.0);
                (list.role, list.name, list.id) = (Role::List, KINDS[i].1.into(), nth("facts", i));
                kids.push(list);
                kids.push(a.twice(nth("twice", "memory"), "Forget everything", "Click again to forget everything", false, "forget_all"));
            } else if keeps {
                kids.push(note("Nothing yet. Passwords, addresses and health are never kept.", true));
            }
            kids
        })
    }
    fn commands_row(&mut self) -> Node {
        let all = self.s.commands.clone();
        self.setting("commands", "Saved commands", all.len().to_string(), "", move |a| all.into_iter().map(|c| {
            let (name, gone) = (c.name.clone(), c.name.clone());
            let mut n = a.pick(nth("saved", &c.name), &c.name, vec![Node::column(vec![Node::text(c.name.clone(), PICK, ALL, TEXT), Node::text(c.about.clone(), TINY, ALL, SOFT)]).rest()], move |a| a.run(&name)).rest();
            (n.off, n.hint) = (c.asks, c.about);
            let mut x = a.small_button(nth("unsave", &c.name), "trash-bold", 18.0, TEXT, &format!("Delete {}", c.name), move |a| a.call("forget", json!(gone)));
            x.hint = "Delete".into();
            let mut own = Node::row(vec![n, x]).gap(4.0);
            own.stop = true;
            own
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
    /// All rows of the settings, and whether a little air goes before each.
    /// A row that is only a switch. under: what to know while it is on.
    fn switched(&mut self, key: &'static str, name: &'static str, under: &str) -> Node {
        let (id, on) = (nth("row", key), self.s.is_on(key));
        let sw = self.switch(id, on);
        let mut n = self.plain_row(vec![text(name, NAME, TEXT).rest_whole(), sw]).fill(Color::NONE, 14.0);
        (n.pad[0], n.pad[2]) = (0.0, 0.0);
        let mut n = self.button(n, id, name, move |a| a.call("set", json!({ key: !on })));
        (n.role, n.checked) = (Role::Switch, Some(on));
        let mut kids = vec![n];
        kids.extend(why(if on { under } else { "" }));
        self.item(nth("item", key), false, kids)
    }
    fn settings_rows(&mut self) -> Vec<(Node, bool)> {
        let owned = |all: &[Offer]| all.iter().map(|o| o.map(str::to_string)).collect::<Vec<_>>();
        let two = |a: &str, b: String| [a.to_string(), b, String::new(), String::new(), String::new()];
        let set = |s: &State, k: &str, or: &str| Some(s.set(k)).filter(|v| !v.is_empty()).unwrap_or(or).to_string();
        let mut rows = vec![];
        let say = self.s.first_wake();
        let modes = vec![two("wake", format!("After “{say}”")), two("open", "To any command".into()), two("key", "Only while I hold a key".into())];
        rows.push((self.choice("mode", "Listen", set(&self.s, "mode", ""), modes, "", "", "mode"), false));
        if self.s.set("mode") != "key" {
            rows.push((self.wake_row(), false));
        }
        let keys = self.s.keys.iter().map(|k| two(k, title(k))).collect();
        rows.push((self.choice("key", "Talk key", set(&self.s, "talk_key", ""), keys, "", "", "talk_key"), false));
        rows.push((self.switched("hands_free", "Hands-free", "Say “what can I say” to see the commands"), false));
        let pauses = vec![two("quick", "Go ahead quickly".into()), two("normal", "Normal".into()), two("more", "Give me more time".into())];
        rows.push((self.choice("patience", "When I pause", set(&self.s, "patience", "normal"), pauses, "", "", "patience"), false));
        let (mic, mut mics) = (set(&self.s, "microphone", ""), vec![two("", "Windows default".into())]);
        mics.extend(self.s.mics.iter().map(|m| two(&m.0, m.1.clone())));
        if !mic.is_empty() && !mics.iter().any(|m| m[0] == mic) {
            mics.push(two(&mic, format!("{mic} (not connected)")));
        }
        rows.push((self.choice("mic", "Microphone", mic, mics, "", "", "microphone"), false));
        let (model, mut ready) = (set(&self.s, "model", ""), owned(&self.ready()));
        if ready.is_empty() {
            rows.push((self.item(nth("item", "none"), false, vec![note("Dive needs a model. Sign in or add a key below.", false)]), true));
        } else {
            if !ready.iter().any(|r| r[0] == model) {
                ready.push(two(&model, "Not set up".into()));
            }
            let hint = if self.s.cloud { "Seconds until it starts. Prices are for 1,000 replies." } else if self.s.claude { "Seconds until it starts." } else { "" };
            rows.push((self.choice("model", "Model", model.clone(), ready, "", hint, "model"), true));
        }
        let gpt = self.s.chatgpt.clone();
        if model == "chatgpt" && gpt.on && gpt.models.len() > 1 {
            let all = gpt.models.iter().map(|m| two(&m.0, m.1.clone())).collect();
            rows.push((self.choice("gpt", "ChatGPT model", gpt.model, all, "", "", "chatgpt_model"), false));
        }
        if self.s.claude {
            rows.push((self.choice("behind", "Background model", set(&self.s, "background_model", "opus"), owned(&BEHIND), "", "", "background_model"), false));
            rows.push((self.browser_row(), false));
            let problem = Some(self.s.fast_problem.clone()).filter(|p| !p.is_empty());
            rows.push((self.switched("fast", "Fast mode", problem.as_deref().unwrap_or("Paid with usage credits, not your plan")), false));
        }
        let (decider, problem) = (set(&self.s, "decider", "free"), self.s.decider_problem.clone());
        let problem = if decider == "off" { String::new() } else { problem };
        rows.push((self.choice("decide", "Decisions", decider, owned(&DECIDERS), &problem, "Checks if you are talking to Dive and if you are done.", "decider"), false));
        rows.push((self.chatgpt_row(), true));
        rows.push((self.openrouter_row(), false));
        rows.push((self.character_row(), true));
        rows.push((self.memory_row(), false));
        if !self.s.commands.is_empty() {
            rows.push((self.commands_row(), false));
        }
        if !self.s.tasks.is_empty() {
            let n = self.twice(nth("twice", "history"), "Clear history", "Click again to clear", true, "clear");
            rows.push((self.item(nth("item", "clear"), false, vec![n]), false));
        }
        rows
    }
    /// Settings are as tall as what is in them. When an open row does not fit under the others, they step aside until it is closed.
    /// Only when even that is too tall does the list scroll, and then it ends between two rows. others: height of all that is not the list.
    fn settings_list(&mut self, others: f32) -> Node {
        let (room, gap, p) = (self.inner.1 - GAP - 14.0 - others, self.group_gap(), self.p.clone());
        let mut rows = self.settings_rows();
        let open = rows.iter().position(|r| r.0.id == nth("item", &self.panel.open));
        let tall: Vec<f32> = rows.iter_mut().enumerate().map(|(i, (r, _))| {
            r.lay_out(&p, 0.0, 0.0, Some(WIDE - 12.0));
            r.kids.iter().map(|k| if k.fold.is_none() { k.r.h } else if Some(i) == open { k.full } else { 0.0 }).sum()
        }).collect();
        let mut y = 0.0;
        let ends: Vec<f32> = rows.iter().zip(&tall).map(|(r, h)| { y += h + if r.1 { gap } else { 0.0 }; y }).collect();
        let alone = open.is_some() && y > room;
        let mut most = None;
        if let Some(i) = open.filter(|i| alone && tall[*i] > room) {
            let mut inside = vec![];
            rows[i].0.walk(Rect::new(-1e6, -1e6, 2e6, 2e6), &mut |n, _| if n.stop { inside.push(n.r.bottom()) });
            most = Some(inside);
        } else if !alone && y > room {
            most = Some(ends);
        }
        let most = most.map(|all| all.into_iter().filter(|v| *v <= room).fold(120.0, f32::max).floor());
        let kids = rows.into_iter().enumerate().map(|(i, (mut n, air))| {
            let away = alone && Some(i) != open;
            let there = self.ease(n.id, "there", if away { 0.0 } else { 1.0 }, 260.0, SETTLE);
            let air = self.ease(n.id, "air", if air && !alone { gap } else { 0.0 }, 260.0, SETTLE);
            n.alpha = self.ease(n.id, "alpha", if away { 0.0 } else { 1.0 }, 140.0, EASE_OUT);
            if there < 1.0 {
                n.fold = Some(there);
            }
            n.inert = away;
            n.margin(air, 0.0, 0.0, 0.0)
        }).collect();
        let mut list = Node::column(kids);
        if let Some(most) = most {
            (list.max_h, list.scroll) = (most, Some(self.scrolled(LIST)));
        }
        list
    }

    // ---- what was done, and what is going on ----

    fn task(&mut self, t: &Task) -> Node {
        let key = t.at.to_string();
        let (on, id) = (self.panel.open == key, nth("task", &key));
        let icon = match t.status.as_str() {
            "done" => "check-bold",
            "error" => "warning-bold",
            _ => "hand-palm-fill",
        };
        let secs = format!("{:.1} s", t.secs);
        let head = Node::row(vec![Node::icon(icon, 14.0, TEXT), Node::text(t.command.clone(), NAME, if on { ALL } else { ONE }, TEXT).rest(), text(secs.clone(), SMALL, SOFT).at_most(150.0)]).gap(9.0).at_least(34.0).pad(6.0, 10.0, 6.0, 10.0).fill(Color::NONE, 14.0);
        let mut head = self.button(head, id, format!("{} {secs}", t.command), move |a| a.toggle(&key));
        head.expanded = Some(on);
        let (fold, _) = self.fold(id, on, |a| {
            let mut kids = vec![];
            if t.result != "Done" {
                kids.push(a.words(nth("result", t.at), t.result.clone(), PICK, ALL, TEXT));
            }
            if !t.steps.is_empty() {
                kids.push(Node::column(t.steps.iter().map(|s| Node::row(vec![Node::icon(step_icon(&s.kind), 13.5, SOFT), Node::text(s.text.clone(), PICK, ALL, SOFT).rest(), text(s.t.clone(), PICK.tabular(), SOFT)]).gap(7.0).pad(2.0, 0.0, 2.0, 0.0)).collect()).pad(5.0, 0.0, 0.0, 0.0));
            }
            let mut both = vec![];
            if t.report.is_some() || t.files > 0 {
                let (report, job) = (t.report.clone(), t.job.clone());
                let name = if report.is_some() { "Open the report" } else if t.files > 1 { "Open the folder" } else { "Open the file" };
                both.push(a.again(nth("show", t.at), "arrow-square-out-bold", name, move |a| {
                    a.close();
                    match &report {
                        Some(r) => a.call("open_report", r.clone()),
                        None => a.call("open_job", job.clone()),
                    }
                }));
            }
            let line = t.command.clone();
            both.push(a.again(nth("again", t.at), "arrow-clockwise-bold", "Run again", move |a| a.run(&line)));
            kids.push(Node::row(both).gap(6.0));
            vec![Node::column(kids).pad(0.0, 10.0, 9.0, 33.0)]
        });
        self.item(nth("item", t.at), on, vec![head, fold])
    }
    fn again(&mut self, id: Id, icon: &'static str, name: &'static str, run: impl Fn(&mut App) + 'static) -> Node {
        let n = Node::row(vec![Node::icon(icon, 13.5, TEXT), text(name, BOLD, TEXT)]).gap(6.0).high(30.0).pad(0.0, 11.0, 0.0, 11.0).margin(7.0, 0.0, 0.0, 0.0).fill(WELL_2, 10.0);
        let mut n = self.button(n, id, name, run);
        n.size = self.press(id);
        n
    }
    /// One that is going on in the background.
    fn job(&mut self, j: &Job) -> Node {
        let (asks, key) = (j.status == "asking", j.id.to_string());
        let secs = match j.began {
            Some(b) => {
                let n = self.epoch() / 1000.0 - b;
                self.wake(self.now + (1.0 - n.rem_euclid(1.0)) * 1000.0);
                n
            }
            None => j.secs,
        }.floor().max(0.0);
        let mut icon = Node::icon(if asks { "question-bold" } else { "circle-notch-bold" }, 14.0, self.accent());
        if !asks {
            let round = self.turning();
            if let crate::boxes::Kind::Icon { turn, .. } = &mut icon.kind {
                *turn = round;
            }
            icon.alive = true;
        }
        let mut name = text(j.title.clone(), NAME, TEXT).named(nth("job", &key), Role::Label, j.title.clone());
        name.hint = j.title.clone();
        let (open, stop) = (j.id.clone(), j.id.clone());
        let second = if asks {
            let mut n = text("Waiting for your answer", SMALL, TEXT);
            if let crate::boxes::Kind::Text { line_below, .. } = &mut n.kind {
                *line_below = true;
            }
            let id = nth("answer", &key);
            let mut n = self.button(n, id, "Waiting for your answer", move |a| a.call("open_job", open.clone()));
            n.size = self.press(id);
            Node::row(vec![n])
        } else {
            text(if j.step.is_empty() { "Starting".into() } else { j.step.clone() }, SMALL, SOFT)
        };
        let mut x = self.small_button(nth("stop", &key), "stop-fill", 14.0, TEXT, &format!("Stop: {}", j.title), move |a| a.call("stop_job", stop.clone()));
        x.hint = "Stop".into();
        let time = if secs < 60.0 { format!("{secs} s") } else { format!("{} min", (secs / 60.0).floor()) };
        Node::row(vec![icon, Node::column(vec![name, second]).rest(), text(time, SMALL.tabular(), SOFT), x]).gap(9.0).pad(5.0, 4.0, 5.0, 10.0)
    }
    /// How much of a plan is used up.
    fn used(&mut self, name: &'static str, u: Option<Used>) -> Option<Node> {
        let u = u?;
        let (part, accent) = (self.ease(nth("used", name), "part", u.part.min(1.0) as f32, 400.0, SETTLE), self.accent());
        let mut bar = Node::draw(0.0, 5.0, move |c, r| {
            let r = c.snap(r);
            c.fill(r, 3.0, WELL_2);
            // the full one squeezed to its share, as it always was: round ends get narrow with it
            c.clip_round(r, 3.0, |c| c.fill(Rect::new(r.x, r.y, r.w * part, r.h), 0.0, accent));
        }).margin(5.0, 0.0, 0.0, 0.0);
        bar.w = None;
        let head = Node::row(vec![text(name, SMALL, TEXT).rest(), text(format!("{}%", (u.part * 100.0 + 0.5).floor()), SMALL, SOFT)]);
        Some(Node::column(vec![head, bar, Node::text(format!("Resets {}", clock(u.again)), SMALL, ALL, SOFT).margin(3.0, 0.0, 0.0, 0.0)]).rest())
    }

    pub fn panel_view(&mut self) -> Node {
        let at = self.page == Page::Settings;
        let (filled, key_only) = (!self.panel.line.text.trim().is_empty(), self.s.set("mode") == "key");
        // the line
        let send = if self.s.running {
            Some(self.send(nth("send", 0), "stop-fill", "Stop", |a| a.call("stop", Value::Null)))
        } else if filled {
            Some(self.send(nth("send", 0), "arrow-up-bold", "Run", |a| a.enter_in(LINE, Default::default())))
        } else {
            None
        };
        let mut form = vec![self.field_box(LINE, "Type a command", "Command", send).rest()];
        if !key_only {
            let on = self.s.listening;
            let name = if on { "Stop listening" } else { "Start listening" };
            let mut n = self.small_button(nth("form", "mic"), if on { "microphone-fill" } else { "microphone-slash-fill" }, 18.0, TEXT, name, move |a| a.call("listen", json!(!on))).margin(0.0, 0.0, 0.0, 3.0);
            n.hint = name.into();
            form.push(n);
        }
        let gear = nth("form", "gear");
        let mut n = self.small_button(gear, "gear-six-fill", 18.0, TEXT, "Settings", move |a| {
            a.panel.open.clear();
            a.go_to(if at { Page::Tasks } else { Page::Settings });
        });
        if at {
            n.fill = self.shade(nth("on", gear), WELL_2.a);
        }
        (n.hint, n.checked) = ("Settings".into(), Some(at));
        form.push(n);
        let mut kids = vec![Node::row(form).pad(9.0, 7.0, 7.0, 7.0).at_least(46.0)];
        // in the background
        let behind = self.s.claude && filled;
        let (fold, k) = self.fold(nth("later", 0), behind, |a| {
            let id = nth("later", 1);
            let n = Node::row(vec![Node::icon("arrow-bend-down-right-bold", 14.0, TEXT), text("Do this in the background", NAME, TEXT).rest(), text("Shift+Enter", SMALL, SOFT).at_most(150.0)]).gap(9.0).at_least(34.0).pad(6.0, 10.0, 6.0, 10.0).fill(Color::NONE, 14.0);
            let n = a.button(n, id, "Do this in the background", |a| a.later());
            vec![a.item(nth("later", 2), false, vec![n])]
        });
        if k > 0.0 {
            kids.push(Node::column(vec![fold]).pad(0.0, 6.0, 0.0, 6.0));
        }
        if self.s.problem {
            let mut n = Node::text("Can't open the microphone. Pick another one in settings.", BOLD, ALL, TEXT).margin(2.0, 10.0, 6.0, 10.0);
            (n.id, n.role, n.name) = (nth("form", "problem"), Role::Alert, "Can't open the microphone. Pick another one in settings.".into());
            kids.push(n);
        }
        let jobs: Vec<Job> = self.s.jobs.iter().filter(|j| j.runs()).cloned().collect();
        if !at && !jobs.is_empty() {
            let mut rows: Vec<Node> = jobs.iter().take(if jobs.len() > 4 { 3 } else { 4 }).map(|j| self.job(j)).collect();
            if jobs.len() > 4 {
                rows.push(note(format!("And {} more", jobs.len() - 3), true));
            }
            let mut n = Node::column(rows).pad(2.0, 6.0, 0.0, 6.0);
            (n.role, n.name, n.id) = (Role::Group, "In the background".into(), nth("form", "jobs"));
            kids.push(n);
        }
        if !at {
            let rows = if !self.s.tasks.is_empty() {
                let all: Vec<Task> = self.s.tasks.iter().take(40).cloned().collect();
                all.iter().map(|t| self.task(t)).collect()
            } else if self.ready().is_empty() {
                let n = Node::row(vec![text("Pick a model to start", NAME, TEXT).rest(), Node::icon("gear-six-fill", 14.0, TEXT)]).gap(9.0).at_least(34.0).pad(6.0, 10.0, 6.0, 10.0).fill(Color::NONE, 14.0);
                let n = self.button(n, nth("form", "start"), "Pick a model to start", |a| {
                    a.panel.open = "chatgpt".into();
                    a.go_to(Page::Settings);
                });
                vec![self.item(nth("item", "start"), false, vec![n])]
            } else if jobs.is_empty() {
                vec![Node::text(format!("Nothing done yet. Say “{}, open Notepad”.", self.s.first_wake()), NAME, ALL, TEXT).pad(9.0, 10.0, 6.0, 10.0)]
            } else {
                vec![]
            };
            let mut list = Node::column(rows).pad(0.0, 6.0, 0.0, 6.0).margin(2.0, 0.0, 8.0, 0.0).named(LIST, Role::List, "");
            (list.max_h, list.scroll) = (238.0, Some(self.scrolled(LIST)));
            kids.push(list);
            return Node::column(kids).pad(3.0, 0.0, 0.0, 0.0).wide(WIDE);
        }
        let mut foot = vec![];
        if let Some((five, week)) = self.s.limits.filter(|_| self.s.claude) {
            let both: Vec<Node> = [self.used("5 hours", five), self.used("Week", week)].into_iter().flatten().collect();
            foot.push(Node::row(both).gap(14.0).top().pad(5.0, 16.0, 14.0, 16.0));
        }
        let mut others = 3.0 + 10.0;
        for n in kids.iter_mut().chain(&mut foot) {
            n.lay_out(&self.p, 0.0, 0.0, Some(WIDE - n.margin[1] - n.margin[3]));
            others += n.r.h + n.margin[0] + n.margin[2];
        }
        let list = self.settings_list(others);
        kids.push(list.pad(0.0, 6.0, 0.0, 6.0).margin(2.0, 0.0, 8.0, 0.0).named(LIST, Role::List, "Settings"));
        kids.extend(foot);
        Node::column(kids).pad(3.0, 0.0, 0.0, 0.0).wide(WIDE)
    }
}
fn v_name<'a>(key: &str, look: &'a Look) -> &'a str {
    match key {
        "coat" => &look.coat,
        "ears" => &look.ears,
        _ => &look.wear,
    }
}
/// Why a choice does not do what it says.
fn why(s: &str) -> Option<Node> {
    (!s.is_empty()).then(|| Node::text(s, SMALL, PRETTY, SOFT).pad(0.0, 10.0, 8.0, 10.0))
}
fn alert(s: String) -> Option<Node> {
    (!s.is_empty()).then(|| {
        let mut n = note(s.clone(), false);
        (n.id, n.role, n.name) = (nth("alert", &s), Role::Alert, s);
        n
    })
}
