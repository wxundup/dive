//! Dictation carried out: what was said is typed where the cursor is, and changed again by voice.
//!
//! `Text` is what stands in the field as far as Dive knows. Every change is worked out on it first, and then done with as few keys as it takes: the
//! cursor walks there, what goes is deleted, what is new is typed. Before each change the app is asked what stands around the cursor. If that is
//! something else, because they typed or clicked, the app is believed. An app that does not say is trusted until they touch a key or the mouse, or
//! another window comes to the front.
use dive_types::{Result, failed, py};
use dive_words::access::{Case, Do, Edit, Part, Unit};
use dive_words::dictate::{self, Before, alternatives, cased, edge, find, range, widen};

use crate::access::Said;
use crate::core::Core;
use crate::field::{FAR, Field, tidy};

/// how many changes can be taken back
const STEPS: usize = 40;
/// seconds an app gets to show what was just typed, before it is believed that somebody else changed it
const CATCHES_UP: f64 = 0.8;

#[derive(Clone, Debug)]
struct Step {
    all: String,
    at: usize,
    last: (usize, usize),
    guessed: bool,
    /// words were typed, not changed
    typed: bool,
}
#[derive(Clone, Debug, Default)]
pub struct Text {
    pub all: String,
    /// where the cursor is, in bytes
    pub at: usize,
    /// what is selected. The cursor is at its beginning
    pub chosen: Option<(usize, usize)>,
    /// what was typed last
    last: (usize, usize),
    guessed: bool,
    signs: bool,
    caps: bool,
    pub(crate) glued: bool,
    steps: Vec<Step>,
    front: isize,
    touched: u64,
    typed_at: f64,
    /// the app said once what stands there, so an empty text really is one
    told: bool,
    /// how the words sounded the second time
    other: String,
}
impl Text {
    fn forget(&mut self) {
        *self = Self { signs: self.signs, caps: self.caps, front: self.front, touched: self.touched, ..Default::default() };
    }
    /// Whether this is what stands there. Of a long text only its end is told.
    fn fits(&self, before: &str, chosen: &str, after: &str) -> bool {
        let (from, to) = self.chosen.unwrap_or((self.at, self.at));
        let (mine, rest) = (&self.all[..from], &self.all[to..]);
        let long = before.chars().count() as i32 >= FAR - 5;
        self.told && (mine == before || long && (mine.ends_with(before) || before.ends_with(mine))) && self.all[from..to] == *chosen && (rest.starts_with(after) || after.starts_with(rest) && !rest.is_empty())
    }
    fn adopt(&mut self, before: String, chosen: &str, after: &str) {
        let at = before.len();
        self.forget();
        self.chosen = (!chosen.is_empty()).then_some((at, at + chosen.len()));
        self.all = before + chosen + after;
        (self.at, self.last, self.told) = (at, (at, at), true);
    }
    fn keep(&mut self, typed: bool) {
        self.steps.push(Step { all: self.all.clone(), at: self.at, last: self.last, guessed: self.guessed, typed });
        if self.steps.len() > STEPS {
            self.steps.remove(0);
        }
    }
    /// Where a place is after `gone` was replaced by so many bytes.
    fn after(at: usize, gone: (usize, usize), new: usize) -> usize {
        if at >= gone.1 { at - (gone.1 - gone.0) + new } else { at.min(gone.0) }
    }
}
/// How many times an arrow key goes over this. A sign with marks of its own counts once.
fn signs(s: &str) -> usize {
    s.chars().filter(|c| !matches!(*c as u32, 0x300..=0x36F | 0x200D | 0xFE00..=0xFE0F | 0x1F3FB..=0x1F3FF)).count()
}
/// The bytes both begin with, no more than `most`, and those both end with after that.
fn shared(a: &str, b: &str, most: usize) -> (usize, usize) {
    let head = a.char_indices().zip(b.chars()).take_while(|((i, x), y)| x == y && *i < most).last().map_or(0, |((i, x), _)| i + x.len_utf8());
    let tail = a[head..].chars().rev().zip(b[head..].chars().rev()).take_while(|(x, y)| x == y).map(|(x, _)| x.len_utf8()).sum();
    (head, tail)
}

impl Core {
    /// Asks the app what stands around the cursor, and keeps to it.
    fn read_field(&self, t: &mut Text) -> Result {
        let (front, touched, (down, since)) = (self.eyes.front(), (self.pc.touched)(), (self.pc.button)());
        let same = t.front == front && t.touched == touched && !down && !since;
        for turn in 0.. {
            match (self.pc.field)() {
                Field::No => return failed("Click into a text field first"),
                Field::Unknown => {
                    if !same {
                        t.forget();
                    }
                    break;
                }
                Field::Text { before, chosen, after } => {
                    let (before, chosen, after) = (tidy(&before), tidy(&chosen), tidy(&after));
                    if t.fits(&before, &chosen, &after) {
                        break;
                    }
                    if same && turn < 6 && self.now() - t.typed_at < CATCHES_UP {
                        self.until(self.now() + 0.05, || false);
                        continue;
                    }
                    t.adopt(before, &chosen, &after);
                    break;
                }
            }
        }
        (t.front, t.touched) = (front, touched);
        Ok(())
    }
    /// What they are in now, as well as it can be known.
    pub(crate) fn text_now(&self) -> Result<Text> {
        let mut t = self.here(|h| h.text.clone());
        self.read_field(&mut t)?;
        Ok(t)
    }

    fn times(&self, key: &str, n: usize) -> Result {
        for i in 0..n {
            self.hands.keys(key)?;
            if i % 40 == 39 {
                self.hands.pause(0.004)?;
            }
        }
        Ok(())
    }
    /// The cursor walks there.
    fn walk(&self, t: &mut Text, to: usize) -> Result {
        if let Some(c) = t.chosen.take() {
            // an arrow key goes to that end of what is selected, and no further
            let end = to >= c.1;
            self.hands.keys(if end { "right" } else { "left" })?;
            t.at = if end { c.1 } else { c.0 };
        }
        let (key, n) = if to < t.at { ("left", signs(&t.all[to..t.at])) } else { ("right", signs(&t.all[t.at..to])) };
        t.at = to;
        self.times(key, n)
    }
    /// Enter would send half a message, so in a chat a new line is the one that stays in the field.
    /// Whether they write messages in the window they are in. The agent looks at the window of its task, which may be another one.
    fn writes_messages(&self) -> bool {
        if self.theirs.aside() == 0 { self.agent.messaging() } else { dive_agent::messaging(&*self.eyes) }
    }
    fn write_out(&self, text: &str) -> Result {
        if text.contains('\n') && self.writes_messages() {
            for (i, line) in text.split('\n').enumerate() {
                if i > 0 {
                    self.hands.keys("shift+enter")?;
                }
                self.hands.type_text(line)?;
            }
            return Ok(());
        }
        self.hands.type_text(text)
    }
    /// Makes the field say this, with the cursor there.
    fn turn_into(&self, t: &mut Text, to: &str, at: usize) -> Result {
        if t.all != *to {
            // typing over what is selected
            if let Some(c) = t.chosen && to.starts_with(&t.all[..c.0]) && to[c.0..].ends_with(&t.all[c.1..]) && to.len() >= c.0 + t.all.len() - c.1 {
                let new = &to[c.0..to.len() - (t.all.len() - c.1)];
                if new.is_empty() { self.hands.keys("backspace")? } else { self.write_out(new)? }
                t.chosen = None;
                (t.at, t.all) = (c.0 + new.len(), to.into());
            } else {
                let far = |a: usize, b: usize| signs(&t.all[a.min(b)..a.max(b)]);
                // the change begins where the cursor is, or where the texts first differ: whichever takes fewer keys
                let (head, tail) = [t.at, usize::MAX].map(|most| shared(&t.all, to, most)).into_iter().min_by_key(|(h, l)| far(t.at, t.all.len() - l) + signs(&t.all[*h..t.all.len() - l]) + signs(&to[*h..to.len() - l])).unwrap_or_default();
                let end = t.all.len() - tail;
                self.walk(t, end)?;
                self.times("backspace", signs(&t.all[head..end]))?;
                let new = &to[head..to.len() - tail];
                self.write_out(new)?;
                (t.at, t.all) = (head + new.len(), to.into());
            }
            t.typed_at = self.now();
        }
        self.walk(t, at)
    }
    /// Keeps what they had when half of a change was stopped or failed: nothing is known any more.
    fn changed(&self, mut t: Text, done: Result) -> Result {
        if done.is_err() {
            t.forget();
        }
        self.here(|h| h.text = t);
        done
    }

    /// Types what they said. pauses: how many words came before each pause.
    pub(crate) fn dictated(&self, said: &str, pauses: &[usize], other: &str) -> Result {
        let mut t = self.text_now()?;
        t.keep(true);
        let (from, to) = t.chosen.unwrap_or((t.at, t.at));
        let before = Before { text: t.all[..from].into(), guessed: t.guessed && t.last.1 == t.at && t.chosen.is_none(), signs: t.signs, caps: t.caps, glued: t.glued };
        let w = dictate::write(said, pauses, &before);
        let begin = from - t.all[..from].chars().rev().take(w.back).map(char::len_utf8).sum::<usize>();
        let (mut new, rest) = (w.text, t.all[to..].to_string());
        if rest.starts_with(|c: char| c.is_alphanumeric()) {
            // in the middle of a sentence
            if w.guessed && new.ends_with('.') {
                new.pop();
            }
            if !new.ends_with(char::is_whitespace) {
                new.push(' ');
            }
        } else if w.guessed && new.ends_with('.') && rest.trim_start_matches(' ').starts_with(|c: char| c.is_lowercase()) {
            new.pop();
        }
        let whole = format!("{}{new}{rest}", &t.all[..begin]);
        let first = begin + new.len() - new.trim_start_matches([' ', ',']).len();
        let done = self.turn_into(&mut t, &whole, begin + new.len());
        (t.last, t.guessed, t.signs, t.glued) = ((first, begin + new.trim_end_matches(' ').len()), w.guessed && new.ends_with(['.', '?', '!']), w.signs, false);
        t.other = other.into();
        self.changed(t, done)
    }
    /// Letters they spelled. more: they belong to the word before.
    pub(crate) fn spelled(&self, letters: &str, more: bool) -> Result {
        let mut t = self.text_now()?;
        t.keep(true);
        let (from, to) = t.chosen.unwrap_or((t.at, t.at));
        let apart = !more && !t.glued && t.all[..from].ends_with(|c: char| c.is_alphanumeric() || ",.;:!?".contains(c));
        let new = if apart { format!(" {letters}") } else { letters.into() };
        let whole = format!("{}{new}{}", &t.all[..from], &t.all[to..]);
        let done = self.turn_into(&mut t, &whole, from + new.len());
        t.last = (if more { t.last.0.min(from) } else { from + usize::from(apart) }, from + new.len());
        (t.guessed, t.glued) = (false, false);
        self.changed(t, done)
    }

    fn select(&self, t: &mut Text, r: (usize, usize)) -> Result {
        self.walk(t, r.1)?;
        self.times("shift+left", signs(&t.all[r.0..r.1]))?;
        (t.at, t.chosen) = (r.0, Some(r));
        Ok(())
    }
    /// Puts something else in this place. The cursor goes back to where it was in the text.
    fn put(&self, t: &mut Text, r: (usize, usize), new: &str) -> Result {
        t.keep(false);
        let at = if t.chosen == Some(r) || t.at > r.0 && t.at < r.1 { r.0 + new.len() } else { Text::after(t.at, r, new.len()) };
        let whole = format!("{}{new}{}", &t.all[..r.0], &t.all[r.1..]);
        let last = (Text::after(t.last.0, r, new.len()), Text::after(t.last.1, r, new.len()));
        self.turn_into(t, &whole, at)?;
        t.last = if new.is_empty() { last } else { (r.0, r.0 + new.len()) };
        Ok(())
    }
    /// Takes back the last change of the text. typed: only when it was words they said.
    fn take_back(&self, t: &mut Text, typed: bool) -> Result<bool> {
        let Some(s) = t.steps.last().filter(|s| s.typed || !typed).cloned() else { return Ok(false) };
        t.steps.pop();
        self.turn_into(t, &s.all, s.at)?;
        (t.last, t.guessed) = (s.last, s.guessed);
        Ok(true)
    }
    pub(crate) fn undo(&self, times: u32) -> Result {
        let mut t = self.text_now().unwrap_or_default();
        let mut left = times.max(1);
        let mut done = Ok(());
        while left > 0 && matches!({ let b = self.take_back(&mut t, false); if let Err(e) = &b { done = Err(e.clone()) }; b }, Ok(true)) {
            left -= 1;
        }
        let mine = left < times.max(1);
        if mine || done.is_err() {
            self.changed(t, done.clone())?;
        }
        // the app takes back what is left
        if left > 0 && !mine { self.hands.press("ctrl+z", left, 0) } else { done }
    }

    pub(crate) fn edit(&self, e: &Edit) -> Result<Said> {
        let mut t = self.text_now()?;
        let done = self.edits(&mut t, e);
        self.changed(t, done.as_ref().map(|_| ()).map_err(Clone::clone).or_else(|e| if matches!(e, dive_types::Fault::Failed(_)) { Ok(()) } else { Err(e) }))?;
        done
    }
    fn edits(&self, t: &mut Text, e: &Edit) -> Result<Said> {
        const NOT_THERE: &str = "I can’t find that in the text";
        let place = |t: &Text, p: &Part| match (p, t.chosen) {
            (Part::That, Some(c)) => Some(c),
            _ => range(&t.all, t.at, t.last, p),
        };
        let words = |t: &Text, w: &str| find(&t.all[..t.at], w).or_else(|| find(&t.all, w));
        match e {
            Edit::Scratch(Part::This(Unit::All)) => {
                t.keep(false);
                self.hands.keys("ctrl+a")?;
                self.hands.keys("backspace")?;
                (t.all, t.at, t.last, t.chosen, t.guessed) = (String::new(), 0, (0, 0), None, false);
            }
            Edit::Scratch(Part::That) if t.chosen.is_none() && self.take_back(t, true)? => {}
            Edit::Scratch(p) => match place(t, p) {
                Some(r) => {
                    // what is deleted by its place takes a space along, what is selected goes as it is
                    let r = if t.chosen == Some(r) || matches!(p, Part::Last(_, Unit::Letter) | Part::Next(_, Unit::Letter)) { r } else { widen(&t.all, r) };
                    self.put(t, r, "")?;
                }
                None => return self.blind(t, p, false),
            },
            Edit::Select(Part::This(Unit::All)) => {
                self.hands.keys("ctrl+a")?;
                (t.at, t.chosen) = (0, Some((0, t.all.len())));
            }
            Edit::Select(p) => match place(t, p) {
                Some(r) => self.select(t, r)?,
                None => return self.blind(t, p, true),
            },
            Edit::Unselect => {
                let to = t.chosen.map_or(t.at, |c| c.1);
                if t.chosen.is_some() { self.walk(t, to)? } else { self.hands.keys("right")? }
            }
            Edit::Replace(old, new) => {
                let Some(r) = words(t, old) else { return failed(format!("I can’t find “{old}” in the text")) };
                let was = &t.all[r.0..r.1];
                let new = if was.starts_with(char::is_uppercase) && was.chars().skip(1).any(char::is_lowercase) { cased_first(new) } else { new.clone() };
                self.put(t, r, &new)?;
            }
            Edit::Correct(p) => {
                let p = if *p == Part::That && t.chosen.is_none() && t.all[t.last.0..t.last.1].split_whitespace().count() > 4 { &Part::Last(1, Unit::Word) } else { p };
                let Some(r) = place(t, p) else { return failed(NOT_THERE) };
                self.select(t, r)?;
                let choices = alternatives(&t.all[r.0..r.1], &t.other);
                self.here(|h| h.choices.clone_from(&choices));
                self.expects();
                let list = choices.iter().enumerate().map(|(i, c)| format!("{}  {c}", i + 1)).collect::<Vec<_>>().join("\n");
                return Ok(if list.is_empty() { Said::Asks(format!("Say what “{}” should be, or “spell that”", &t.all[r.0..r.1]), String::new()) } else { Said::Asks(list, "Say a number, say it again, or “spell that”".into()) });
            }
            Edit::Case(case, p) => {
                let Some(r) = place(t, p) else { return failed(NOT_THERE) };
                let new = cased(&t.all[r.0..r.1], *case);
                self.put(t, r, &new)?;
            }
            Edit::Mark(keys, p) => {
                let Some(r) = place(t, p) else { return failed(NOT_THERE) };
                let at = t.at.max(r.1);
                self.select(t, r)?;
                self.hands.keys(keys)?;
                self.walk(t, at)?;
            }
            Edit::Start(Unit::All) | Edit::End(Unit::All) => {
                let end = matches!(e, Edit::End(_));
                self.hands.keys(if end { "ctrl+end" } else { "ctrl+home" })?;
                (t.at, t.chosen) = (if end { t.all.len() } else { 0 }, None);
            }
            Edit::Start(u) | Edit::End(u) => {
                let end = matches!(e, Edit::End(_));
                if t.all.is_empty() {
                    self.hands.keys(if end { "end" } else { "home" })?;
                } else {
                    self.walk(t, edge(&t.all, t.at, *u, end))?;
                }
            }
            Edit::Before(w) | Edit::After(w) => {
                let Some(r) = words(t, w) else { return failed(format!("I can’t find “{w}” in the text")) };
                self.walk(t, if matches!(e, Edit::Before(_)) { r.0 } else { r.1 })?;
                t.guessed = false;
            }
            Edit::Step(n, u) => {
                let (n, on) = (n.unsigned_abs(), *n > 0);
                let r = range(&t.all, t.at, t.last, &if on { Part::Next(n, *u) } else { Part::Last(n, *u) });
                match r {
                    Some(r) => self.walk(t, if on { r.1 } else { r.0 })?,
                    None => self.times(&format!("{}{}", if *u == Unit::Word { "ctrl+" } else { "" }, if on { "right" } else { "left" }), n as usize)?,
                }
            }
            Edit::NoSpace => t.glued = true,
            Edit::Caps(on) => t.caps = *on,
        }
        Ok(Said::Done)
    }
    /// The app does not say what is there, and Dive did not type it. Then the keys that most apps know have to do.
    fn blind(&self, t: &mut Text, p: &Part, select: bool) -> Result<Said> {
        let (n, unit, on) = match p {
            Part::Last(n, u) => (*n, *u, false),
            Part::Next(n, u) => (*n, *u, true),
            Part::This(u) => (1, *u, false),
            _ if t.all.is_empty() && *p == Part::That && !select => return self.hands.keys("ctrl+z").map(|_| Said::Done),
            _ => return failed("I can’t find that in the text"),
        };
        if t.told && !t.all.is_empty() {
            return failed("There is nothing more to take");
        }
        let way = if on { "right" } else { "left" };
        match unit {
            Unit::Letter => self.times(&format!("shift+{way}"), n as usize)?,
            Unit::Word => self.times(&format!("ctrl+shift+{way}"), n as usize)?,
            _ => {
                self.hands.keys(if on { "home" } else { "end" })?;
                self.hands.keys(if on { "shift+end" } else { "shift+home" })?;
            }
        }
        if !select {
            self.hands.keys("backspace")?;
        }
        t.forget();
        Ok(Said::Done)
    }

    /// One of the ways offered for "correct that".
    pub(crate) fn choice(&self, n: u32) -> Result<Said> {
        let choices = self.here(|h| std::mem::take(&mut h.choices));
        self.expects();
        let Some(new) = choices.get(n as usize - 1) else { return failed(format!("There is no {n}")) };
        let mut t = self.text_now()?;
        let Some(r) = t.chosen else { return failed("The text has changed meanwhile") };
        let done = self.put(&mut t, r, new);
        self.changed(t, done).map(|_| Said::Done)
    }
    /// Selects the last word, so that what is spelled now takes its place.
    pub(crate) fn spell_that(&self) -> Result<Said> {
        let mut t = self.text_now()?;
        if t.chosen.is_none() {
            let Some(r) = range(&t.all, t.at, t.last, &Part::Last(1, Unit::Word)) else { return failed("There is no word to spell") };
            // the full stop after it stays
            let r = (r.0, r.0 + t.all[r.0..r.1].trim_end_matches(['.', ',', '!', '?', ' ']).len());
            let done = self.select(&mut t, r);
            self.changed(t, done)?;
        }
        self.here(|h| {
            h.choices.clear();
            (h.spelling, h.spelled, h.letters_until) = (Some(true), false, None);
        });
        self.expects();
        Ok(Said::Asks("Say the letters".into(), "For example “b as in bravo”, “capital a”, “double t”".into()))
    }
}
fn cased_first(s: &str) -> String {
    let first = s.chars().next().map_or(0, char::len_utf8);
    cased(py::head(s, 1), Case::Upper) + &s[first..]
}
/// What changes the text, so that nothing else has to be said about it.
pub(crate) fn writes(d: &Do) -> bool {
    matches!(d, Do::Edit(_) | Do::Type(_) | Do::Spell(_) | Do::SpellThat | Do::Undo(_))
}
