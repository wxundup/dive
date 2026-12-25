//! What stands on the screen in Dive's own writing: its answers, its questions, and what they asked it to write down.
//!
//! An answer stays long enough to be read in peace and goes when they have moved on, a question goes with its answer, and what they asked for stays until
//! they want it gone. "Make it red" and "way bigger" need no model: words::writing understands them, and glass::notes types them again.
use dive_agent::Writing;
use dive_glass::cues::Cue;
use dive_glass::notes::{Do, EACH, LARGEST, Note, Place, SMALLEST, Style, has_font, items, named, points};
use dive_types::{Fault, Map, Result, Value, json, py, re};
use dive_words::persona;
use dive_words::writing::{self, Asked, Change};

use crate::core::{AFTER_TASK, Core, State, hit};
use crate::fonts::Came;

/// seconds a changed look holds for what Dive writes next. "From now on" keeps it for good
const LOOK: f64 = 600.0;
/// seconds in which "make it bigger" still means words that have just gone
const JUST: f64 = 120.0;
/// seconds in which what Dive did last is the place its words belong to
const THERE: f64 = 20.0;
/// what is tried when they only want another font
const FONTS: [&str; 7] = ["handwriting", "serif", "typewriter", "comic sans", "century gothic", "impact", "papyrus"];

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Answer,
    Question,
    /// they asked for it to be written
    Wanted,
}
#[derive(Clone, Debug)]
pub struct One {
    pub note: Note,
    pub kind: Kind,
    pub since: f64,
    /// when it can have been read
    pub read: f64,
    pub until: f64,
    /// nothing was done in an app for it, so "it" can only mean these words
    alone: bool,
    /// it belongs to the picture that is on show, and goes with it
    card: bool,
    /// how large the letters came out where it stands, in points
    large: Option<f64>,
}
impl One {
    /// The size it has, or would have.
    fn points(&self) -> f64 { self.note.style.size.or(self.large).unwrap_or(self.note.style.points()) }
    fn lasts(&mut self, now: f64) {
        let takes = (1.5 + self.note.text.chars().count() as f64 * 0.055).clamp(2.5, 30.0);
        (self.since, self.read) = (now, now + takes);
        self.until = match self.kind { _ if self.card => f64::INFINITY, Kind::Answer => now + (takes * 3.0).clamp(12.0, 60.0), Kind::Question => now + 60.0, Kind::Wanted => f64::INFINITY };
    }
}
#[derive(Default)]
pub struct Written {
    pub all: Vec<One>,
    ids: u64,
    /// the one that went last, and when
    last: Option<(One, f64)>,
    /// how they wanted it in this conversation, and when they said so
    look: Option<(Style, f64)>,
    fonts: usize,
    /// when they last had it changed
    changed: f64,
    /// what Dive clicked, marked or filled in last, and when
    pub(crate) spot: Option<((f64, f64, f64, f64), f64)>,
}
impl Written {
    pub(crate) fn ends(&self) -> Option<f64> {
        self.all.iter().map(|o| o.until).filter(|t| t.is_finite()).min_by(f64::total_cmp)
    }
    fn newest(&self) -> Option<&One> {
        self.all.iter().max_by(|a, b| a.since.total_cmp(&b.since))
    }
    /// Takes away those for which it is true.
    fn drops(&mut self, now: f64, goes: impl Fn(&One) -> bool, out: &mut Vec<Do>) {
        for o in self.all.extract_if(.., |o| goes(o)) {
            out.push(Do::Off(o.note.id));
            self.last = Some((o, now));
        }
    }
    fn adds(&mut self, mut one: One, now: f64) -> Do {
        self.ids += 1;
        one.note.id = self.ids;
        one.lasts(now);
        let note = one.note.clone();
        self.all.push(one);
        Do::Write(note)
    }
}

/// Python never had this: how they want it written, in config.json.
fn kept(v: &Value) -> (Style, Option<String>) {
    let word = |k: &str| v[k].as_str().filter(|s| !s.is_empty()).map(String::from);
    let on = |k: &str| v[k] == true;
    (Style { size: v["size"].as_f64().map(|n| n.clamp(SMALLEST, LARGEST)), color: word("color"), paper: word("background"), font: word("font"), bold: on("bold"), italic: on("italic"), underline: on("underline"), fits: false }, word("at"))
}
fn keeps(s: &Style, at: Option<&str>) -> Value {
    let mut out = Map::new();
    for (k, v) in [("size", json!(s.size)), ("color", json!(s.color)), ("background", json!(s.paper)), ("font", json!(s.font)), ("at", json!(at))] {
        if !v.is_null() { out.insert(k.into(), v); }
    }
    for (k, on) in [("bold", s.bold), ("italic", s.italic), ("underline", s.underline)] {
        if on { out.insert(k.into(), json!(true)); }
    }
    if out.is_empty() { Value::Null } else { Value::Object(out) }
}
/// The model counts the points of a list, the glass counts all lines.
fn lines(text: &str, done: &[usize]) -> Vec<usize> {
    let all = points(text);
    done.iter().filter_map(|n| all.get(*n).copied()).collect()
}
/// Something small on the side, such as scrolling or the volume: they are still reading.
fn beside(command: &str) -> bool {
    hit(re!(r"(?i)^(?:please |now |ok(?:ay)?,? )*(?:scroll|pause|play\b|mute|unmute|volume|louder|quieter|turn (?:it|that|this|the (?:volume|sound|music|video))|skip|next (?:song|track)|zoom|copy|page (?:up|down))"), command)
}

impl State {
    fn look(&self, now: f64) -> (Style, Option<String>) {
        let (style, at) = kept(&self.cfg["writing"]);
        (self.written.look.as_ref().filter(|l| now - l.1 < LOOK).map_or(style, |l| l.0.clone()), at)
    }
    /// Where the next words go: where they want them, else beside what Dive did last, else where there is room near the dot.
    fn place(&self, now: f64) -> Place {
        self.look(now).1.map(Place::Side).or_else(|| self.written.spot.filter(|s| now - s.1 < THERE).map(|s| Place::Near(s.0))).unwrap_or_default()
    }
}

impl Core {
    fn pen(&self, all: Vec<Do>) {
        for d in all {
            (self.on_cue)(Cue { k: "note".into(), note: Some(d), ..Default::default() });
        }
    }
    /// Something Dive says. It is typed on the screen, and an answer before it goes once it can have been read.
    pub(crate) fn writes(&self, text: &str) {
        self.puts(text, false);
    }
    /// The words that go with a picture. They stand below it as long as it is on show, or come after the last one of several.
    pub(crate) fn writes_under(&self, text: &str, after: bool) {
        let now = self.now();
        let out = self.set(|s| {
            let mut out = vec![];
            s.written.drops(now, |o| o.kind != Kind::Wanted, &mut out);
            let (style, at) = s.look(now);
            let note = Note { text: text.trim().into(), style, place: at.map_or(if after { Place::After } else { Place::Under }, Place::Side), ..Default::default() };
            out.push(s.written.adds(One { note, kind: Kind::Answer, since: now, read: now, until: now, alone: true, card: true, large: None }, now));
            out
        });
        self.pen(out);
    }
    /// The picture is gone, and with it what was written to it.
    pub(crate) fn card_gone(&self) {
        let now = self.now();
        let mut out = vec![];
        self.set(|s| s.written.drops(now, |o| o.card, &mut out));
        self.pen(out);
    }
    /// beside: what stands there stays, because this is about it.
    fn puts(&self, text: &str, beside: bool) {
        let (now, text) = (self.now(), text.trim());
        if text.is_empty() { return }
        let out = self.set(|s| {
            if let Some(o) = s.written.all.iter_mut().find(|o| o.kind != Kind::Wanted && o.note.text == text) {
                o.lasts(now);
                return vec![];
            }
            let mut out = vec![];
            if !beside {
                s.written.drops(now, |o| o.kind == Kind::Question || o.kind == Kind::Answer && !o.card && now >= o.read, &mut out);
                for o in s.written.all.iter_mut().filter(|o| o.kind == Kind::Answer && !o.card) { o.until = o.until.min(o.read) }
            }
            let alone = s.command.is_empty() || !s.steps.iter().any(|x| !matches!(x["kind"].as_str(), Some("you" | "say" | "aside" | "wait" | "look" | "unmark")));
            let (note, kind) = (Note { text: text.into(), style: s.look(now).0, place: s.place(now), ..Default::default() }, if persona::awaits(text) { Kind::Question } else { Kind::Answer });
            // "Want me to save it?", and "move it to the left" is about the same thing
            let alone = alone && !(kind == Kind::Question && hit(re!(r"(?i)\b(?:it|this|that|them|those|these)\b"), text));
            out.push(s.written.adds(One { note, kind, since: now, read: now, until: now, alone, card: false, large: None }, now));
            out
        });
        self.pen(out);
    }
    /// They have gone on to something else: what they have read goes, and what they have not a moment later.
    pub(crate) fn moved_on(&self) {
        let now = self.now();
        let out = self.set(|s| {
            let mut out = vec![];
            if beside(&s.command) { return out }
            // what the model has just written anew is what this command was about
            let begun = if s.steps.iter().any(|x| x["kind"] == "overlay") { s.started } else { f64::INFINITY };
            s.written.drops(now, |o| o.kind != Kind::Wanted && o.since < begun && (o.kind == Kind::Question || now >= o.read), &mut out);
            for o in s.written.all.iter_mut().filter(|o| o.kind != Kind::Wanted && o.since < begun) { o.until = o.until.min(o.read) }
            out
        });
        self.pen(out);
    }
    /// Takes away what has stood long enough. Called by the clock.
    pub(crate) fn fades(&self) {
        let now = self.now();
        if self.get(|s| s.written.ends().is_none_or(|t| t > now)) { return }
        let out = self.set(|s| {
            let mut out = vec![];
            if s.talking {
                // they may be saying what to change about it
                for o in s.written.all.iter_mut().filter(|o| o.until <= now) { o.until = now + 3.0 }
            } else {
                s.written.drops(now, |o| o.until <= now, &mut out);
            }
            out
        });
        self.pen(out);
    }
    /// They closed it with the button.
    pub fn unwrite(&self, id: u64) {
        let now = self.now();
        let mut out = vec![];
        self.set(|s| s.written.drops(now, |o| o.note.id == id, &mut out));
        self.pen(out);
    }
    /// The glass has found a size for words that nobody gave one, or that were only to be larger.
    pub fn sized(&self, id: u64, points: f64) {
        self.set(|s| if let Some(o) = s.written.all.iter_mut().find(|o| o.note.id == id) {
            o.large = Some(points);
            if o.note.style.fits { o.note.style.size = o.note.style.size.map(|s| s.min(points)) }
        });
    }
    /// They clicked on what is below it. Dive's own clicks change nothing, and what they asked for stays.
    pub fn clicked_through(&self, id: u64) {
        let ours = self.theirs.aside() == 0;
        if self.get(|s| !(s.running && ours) && s.written.all.iter().any(|o| o.note.id == id && o.kind != Kind::Wanted)) {
            self.unwrite(id);
        }
    }

    // --- what the model writes ---------------------------------------------------
    /// What they wanted to have there, in one line each.
    pub(crate) fn kept_there(&self) -> Vec<String> {
        self.get(|s| s.written.all.iter().filter(|o| o.kind == Kind::Wanted).map(|o| py::head(&o.note.text.replace("\n- ", ", ").replace('\n', " "), 200).to_string()).collect())
    }
    /// For its messages: what stands there now.
    pub(crate) fn written_lines(&self) -> Vec<String> {
        self.get(|s| s.written.all.iter().map(|o| {
            let done: Vec<usize> = points(&o.note.text).iter().enumerate().filter(|(_, line)| o.note.ticks.contains(line)).map(|(n, _)| n + 1).collect();
            let done = if done.is_empty() { String::new() } else { format!(", done: {done:?}") };
            format!("n {} {}, size {}{done}", o.note.id, py::repr(py::head(&o.note.text, 300)), o.points().round())
        }).collect())
    }
    fn fonts(&self, names: &[&str]) -> Vec<Came> { (self.pc.fonts)(names) }
    pub fn write(&self, w: Writing) -> Result {
        let now = self.now();
        // what cannot be had is left out and told, and the rest is done
        let mut w = w;
        let mut without = vec![];
        let had = w.n.and_then(|n| self.get(|s| s.written.all.iter().find(|o| o.note.id == n).map(|o| (o.note.style.font.clone(), o.note.text.clone()))));
        if w.font.as_deref().or(had.as_ref().and_then(|h| h.0.as_deref())) == Some(EACH) {
            // a list of fonts, each written in itself
            if let Some(text) = w.text.as_deref().or(had.as_ref().map(|h| h.1.as_str())) {
                let (all, headline) = (items(text), points(text).first() == Some(&1));
                let names: Vec<&str> = all.iter().skip(headline as usize).map(|i| named(&i.0)).collect();
                let (mut new, mut none) = (text.to_string(), vec![]);
                for (name, came) in names.iter().zip(self.fonts(&names)) {
                    match came {
                        Came::There => {}
                        // they see that it is not the real one
                        Came::Like(l) => if !new.contains(&format!("{name} (")) { new = new.replacen(name, &format!("{name} ({l}, a look-alike)"), 1) },
                        Came::No => none.push(*name),
                    }
                }
                if !none.is_empty() { without.push(format!("no font called {} is to be had anywhere, so those lines are in plain letters", none.join(" or "))) }
                w.text = Some(new);
            }
        } else if let Some(f) = w.font.as_deref().filter(|f| !f.is_empty() && *f != "auto") {
            match &self.fonts(&[f])[0] {
                Came::There => {}
                Came::Like(l) => without.push(format!("{f} is a font that is sold, so they are in {l}, a free one that looks much like it. Tell them in a few words")),
                Came::No => {
                    without.push(format!("no font called {f} is to be had. Handwriting, serif and typewriter are there"));
                    w.font = None;
                }
            }
        }
        for color in [&mut w.color, &mut w.paper] {
            let Some(name) = color.take_if(|c| !["", "auto", "none"].contains(&&**c)) else { continue };
            *color = writing::color_of(&name);
            if color.is_none() { without.push(format!("{name} is no color it knows. Give #rrggbb")) }
        }
        let styled = |mut s: Style| {
            let word = |now: &mut Option<String>, new: &Option<String>| if let Some(new) = new { *now = Some(new.clone()).filter(|n| !n.is_empty() && n != "auto") };
            word(&mut s.color, &w.color);
            word(&mut s.paper, &w.paper);
            word(&mut s.font, &w.font);
            s.size = w.size.map(|n| n.clamp(SMALLEST, LARGEST)).or(s.size);
            (s.bold, s.italic, s.underline) = (w.bold.unwrap_or(s.bold), w.italic.unwrap_or(s.italic), w.underline.unwrap_or(s.underline));
            s
        };
        let mut out = vec![];
        let found = self.set(|s| {
            if w.off {
                s.written.drops(now, |o| w.n.is_none_or(|n| n == o.note.id), &mut out);
                return !out.is_empty() || w.n.is_none();
            }
            if let Some(n) = w.n {
                let Some(o) = s.written.all.iter_mut().find(|o| o.note.id == n) else { return false };
                o.note.style = styled(o.note.style.clone());
                if let Some(t) = &w.text { o.note.text.clone_from(t) }
                if let Some(d) = &w.done { o.note.ticks = lines(&o.note.text, d) }
                if let Some(p) = &w.place { o.note.place = p.clone() }
                o.lasts(now);
                let all = points(&o.note.text).len();
                o.until = if o.kind == Kind::Wanted && all > 0 && o.note.ticks.len() >= all { now + 15.0 } else { o.until }; // the list is done with
                out.push(Do::Write(o.note.clone()));
            } else if let Some(text) = &w.text {
                let note = Note { text: text.clone(), ticks: lines(text, w.done.as_deref().unwrap_or_default()), style: styled(s.look(now).0), place: w.place.clone().unwrap_or_else(|| s.place(now)), ..Default::default() };
                out.push(s.written.adds(One { note, kind: Kind::Wanted, since: now, read: now, until: now, alone: true, card: false, large: None }, now));
            }
            if w.always { let (style, at) = s.look(now); s.written.look = None; let at = match &w.place { Some(Place::Side(name)) => Some(name.clone()), _ => at }; s.cfg.insert("writing".into(), keeps(&styled(style), at.as_deref())); }
            true
        });
        if w.always { self.write_config() }
        self.pen(out);
        if found && !without.is_empty() { return Err(Fault::Failed(format!("the words stand there, but {}. Go on without it, unless they asked for exactly that", without.join(", and ")))) }
        if found { Ok(()) } else { Err(Fault::Failed(format!("nothing with n {} is written on the screen now", w.n.unwrap_or(0)))) }
    }

    // --- what they want changed about it, without a model --------------------------
    /// These words are about what Dive wrote. In doubt they are not, and the model finds out what "it" is.
    pub(crate) fn about_writing(&self, text: &str) -> Option<Asked> {
        let asked = writing::read(text)?;
        if self.quiet.on() && !asked.named { return None } // in background mode it is for the job
        let now = self.now();
        self.get(|s| {
            if s.asking { return false }
            let (w, just) = (&s.written, s.written.last.as_ref().filter(|l| now - l.1 < JUST));
            let one = w.newest().or(just.map(|l| &l.0));
            // the last thing Dive did was to write this, and nothing else can be meant
            let mut it = one.is_some_and(|o| o.alone && !s.running && o.since >= s.ended_at - 1.0);
            // a picture, a page and the desktop have a background too: "the background". "White background" right after an answer is about that
            if hit(re!(r"(?i)\bback(?:ground|drop)\b"), text) && !hit(re!(r"(?i)\b(?:an?|on|with)\b"), text) {
                let bare = !hit(re!(r"(?i)\b(?:the|that|this|its?|no|without|colou?r|change|remove|lose|drop|delete|hide|clear)\b"), text) && !hit(re!(r"(?i)^\W*back"), text);
                it &= w.changed > 0.0 && now - w.changed < 60.0 || bare && one.is_some_and(|o| now - o.since < 60.0);
            }
            match asked.changes[..] {
                [Change::Off] => !w.all.is_empty() && (asked.named || it && !s.drawn && s.kept.is_none()), // with a picture on show, both go
                [Change::Back] => one.is_some() && (asked.named || w.all.is_empty() || it),
                _ => one.is_some() && (asked.named || it) || asked.always && asked.named,
            }
        }).then_some(asked)
    }
    /// "Make it red", "bigger", "get rid of that". False: it was about something else.
    pub(crate) fn rewrites(&self, text: &str) -> bool {
        let Some(asked) = self.about_writing(text) else { return false };
        let (now, mouse) = (self.now(), self.hands.cursor());
        let everything = hit(re!(r"(?i)\b(?:all|everything|screen)\b"), text);
        let had = self.get(|s| (s.look(now).0.font, s.written.fonts));
        let (mut font, mut like) = (None, None);
        for c in &asked.changes {
            match c {
                Change::Font(f) if f == "another" => {
                    let all: Vec<usize> = (1..=FONTS.len()).map(|n| (had.1 + n) % FONTS.len()).filter(|n| had.0.as_deref() != Some(FONTS[*n]) && has_font(FONTS[*n])).collect();
                    font = all.first().map(|n| (FONTS[*n].to_string(), *n));
                }
                Change::Font(f) => {
                    match &self.fonts(&[f])[0] {
                        Came::There => {}
                        Came::Like(l) => like = Some(format!("This is {l}. {} costs money, and they look much the same", crate::core::dive_title(f))),
                        Came::No => {
                            self.puts(&format!("I can’t find a font called {}", crate::core::dive_title(f)), true);
                            self.talks_on();
                            return true;
                        }
                    }
                    font = Some((f.clone(), had.1));
                }
                _ => {}
            }
        }
        let mut out = vec![];
        self.set(|s| {
            if asked.changes == [Change::Off] {
                let answers = s.written.all.iter().any(|o| o.kind != Kind::Wanted);
                let newest = s.written.newest().map(|o| o.note.id);
                return s.written.drops(now, |o| everything || if answers { o.kind != Kind::Wanted } else { Some(o.note.id) == newest }, &mut out);
            }
            // the one that is meant, back on the screen when it has just gone
            let stands = s.written.newest().map(|o| o.note.id).and_then(|id| s.written.all.iter().position(|o| o.note.id == id)).map(|i| s.written.all.remove(i));
            let again = stands.is_none() || asked.changes == [Change::Back];
            if again && let Some(o) = &stands { out.push(Do::Off(o.note.id)) }
            let one = stands.or_else(|| s.written.last.take().map(|l| l.0));
            let mut o = one.unwrap_or_else(|| One { note: Note { text: "Like this from now on".into(), style: s.look(now).0, place: s.place(now), ..Default::default() }, kind: Kind::Answer, since: now, read: now, until: now, alone: true, card: false, large: None });
            let (mut style, mut at, now_large) = (o.note.style.clone(), None, o.points());
            for c in &asked.changes {
                match c {
                    Change::Times(f) => (style.size, style.fits) = (Some((style.size.unwrap_or(now_large) * f).clamp(SMALLEST, LARGEST)), true),
                    Change::Points(n) => (style.size, style.fits) = (Some(n.clamp(SMALLEST, LARGEST)), false),
                    Change::Color(c) => style.color = Some(c.clone()),
                    Change::Paper(p) => style.paper = Some(if p == "plate" { "#12100f".into() } else { p.clone() }),
                    Change::Font(_) => if let Some((f, n)) = &font { (style.font, s.written.fonts) = (Some(f.clone()), *n) },
                    Change::Bold(on) => style.bold = *on,
                    Change::Italic(on) => style.italic = *on,
                    Change::Underline(on) => style.underline = *on,
                    Change::Side(name) => at = Some(Place::Side(name.clone())),
                    Change::Nudge(x, y) => at = Some(Place::By(*x, *y)),
                    Change::Here => at = Some(Place::At(mouse.0 as f64 + 14.0, mouse.1 as f64 + 14.0)),
                    Change::Elsewhere => {
                        let was = if let Place::Side(name) = &o.note.place { Some(name.clone()) } else { None };
                        at = ["top right", "bottom right", "bottom left", "top left"].into_iter().find(|c| was.as_deref() != Some(c)).map(|c| Place::Side(c.into()));
                    }
                    Change::Normal => (style, s.cfg["writing"]) = (Style::default(), Value::Null),
                    Change::Off | Change::Back => {}
                }
            }
            (s.written.look, s.written.changed) = (Some((style.clone(), now)), now);
            if asked.always {
                let side = if let Some(Place::Side(name)) = &at { Some(name.clone()) } else { kept(&s.cfg["writing"]).1 };
                s.cfg.insert("writing".into(), keeps(&style, side.as_deref()));
                s.written.look = None;
            }
            o.note.style = style;
            if let Some(at) = at { o.note.place = at }
            if again {
                out.push(s.written.adds(o, now));
            } else {
                o.lasts(now);
                out.push(Do::Write(o.note.clone()));
                if matches!(o.note.place, Place::By(..)) { o.note.place = Place::Free } // it has been moved, and stays there
                s.written.all.push(o);
            }
        });
        self.pen(out);
        if let Some(l) = like { self.puts(&l, true) }
        if asked.always || asked.changes.contains(&Change::Normal) { self.write_config() }
        self.agent.push_aside(&format!("they said {} about the words you had written on the screen, and Dive changed them", py::repr(py::head(text, 120))));
        self.talks_on();
        true
    }
    /// That was a small thing between two sentences: they go on without the name, and what was on show before comes back.
    fn talks_on(&self) {
        self.agent.speaking(false);
        let now = self.now();
        self.set(|s| {
            s.window_until = s.window_until.max(now + AFTER_TASK + s.linger);
            s.ended_at = now;
        });
        if self.sides.is_some() { self.front() } else if !self.get(|s| s.running) { self.idle() }
    }
}
