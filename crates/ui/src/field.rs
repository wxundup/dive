//! A line of text that is being written: caret, selection, words, undo, and what an input method has not finished yet.
use std::cell::Cell;
use std::rc::Rc;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Field {
    pub text: String,
    /// where the caret is, and where the selection began, in bytes
    pub caret: usize,
    pub anchor: usize,
    /// what an input method is putting together at the caret, and the caret in it
    pub compose: Option<(String, usize)>,
    /// how far the text is moved to the left so that the caret shows
    pub slid: Rc<Cell<f32>>,
    /// at most this many UTF-16 units
    pub most: usize,
    pub secret: bool,
    past: Vec<(String, usize)>,
    future: Vec<(String, usize)>,
    typing: bool,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Move {
    Left,
    Right,
    WordLeft,
    WordRight,
    Start,
    End,
}
/// Belongs to the letter before it: accents, the parts of an emoji.
fn clings(c: char) -> bool {
    matches!(c as u32, 0x300..=0x36f | 0x483..=0x489 | 0x591..=0x5bd | 0x610..=0x61a | 0x64b..=0x65f | 0x900..=0x903 | 0x93a..=0x94f | 0xe31 | 0xe34..=0xe3a | 0xe47..=0xe4e
        | 0x1ab0..=0x1aff | 0x1dc0..=0x1dff | 0x200d | 0x20d0..=0x20ff | 0x3099 | 0x309a | 0xfe00..=0xfe0f | 0xfe20..=0xfe2f | 0x1f3fb..=0x1f3ff | 0xe0020..=0xe007f)
}
/// Whether a caret may stand here.
fn edge(s: &str, i: usize) -> bool {
    if i == 0 || i >= s.len() {
        return true;
    }
    if !s.is_char_boundary(i) {
        return false;
    }
    let (Some(before), Some(after)) = (s[..i].chars().next_back(), s[i..].chars().next()) else { return true };
    if clings(after) || before == '\u{200d}' {
        return false;
    }
    let flag = |c: char| (0x1f1e6..=0x1f1ff).contains(&(c as u32));
    !(flag(after) && s[..i].chars().rev().take_while(|c| flag(*c)).count() % 2 == 1)
}
fn kind(c: char) -> u8 {
    if c.is_whitespace() { 0 } else if c.is_alphanumeric() || c == '_' { 1 } else { 2 }
}
impl Field {
    pub fn new(most: usize, secret: bool) -> Field {
        Field { most, secret, ..Default::default() }
    }
    pub fn range(&self) -> (usize, usize) {
        (self.caret.min(self.anchor), self.caret.max(self.anchor))
    }
    pub fn selected(&self) -> &str {
        let (a, b) = self.range();
        &self.text[a..b]
    }
    fn go(&self, to: Move) -> usize {
        let s = &self.text;
        let left = |mut i: usize| {
            while i > 0 {
                i -= 1;
                if edge(s, i) {
                    break;
                }
            }
            i
        };
        let right = |mut i: usize| {
            while i < s.len() {
                i += 1;
                if edge(s, i) {
                    break;
                }
            }
            i
        };
        match to {
            Move::Left => left(self.caret),
            Move::Right => right(self.caret),
            Move::Start => 0,
            Move::End => s.len(),
            // a secret has no words that could be told from outside
            Move::WordLeft if self.secret => 0,
            Move::WordRight if self.secret => s.len(),
            Move::WordLeft => {
                let mut all = s[..self.caret].char_indices().rev().skip_while(|c| kind(c.1) == 0).peekable();
                let k = all.peek().map_or(0, |c| kind(c.1));
                all.take_while(|c| kind(c.1) == k).last().map_or(0, |c| c.0)
            }
            Move::WordRight => {
                let mut all = s[self.caret..].char_indices().peekable();
                let k = all.peek().map_or(0, |c| kind(c.1));
                all.skip_while(|c| kind(c.1) == k).find(|c| kind(c.1) != 0).map_or(s.len(), |c| self.caret + c.0)
            }
        }
    }
    /// Moves the caret. keep: the selection grows with it.
    pub fn step(&mut self, to: Move, keep: bool) {
        self.typing = false;
        let (a, b) = self.range();
        self.caret = match to {
            Move::Left if !keep && a != b => a,
            Move::Right if !keep && a != b => b,
            _ => self.go(to),
        };
        if !keep {
            self.anchor = self.caret;
        }
    }
    /// Puts the caret near this place, on the edge of a letter.
    pub fn put(&mut self, at: usize, keep: bool) {
        self.typing = false;
        let mut at = at.min(self.text.len());
        while !edge(&self.text, at) {
            at -= 1;
        }
        self.caret = at;
        if !keep {
            self.anchor = at;
        }
    }
    pub fn all(&mut self) {
        (self.anchor, self.caret, self.typing) = (0, self.text.len(), false);
    }
    /// Selects the word at this place.
    pub fn word(&mut self, at: usize) {
        self.put(at, false);
        if self.secret {
            return self.all();
        }
        let (s, i) = (&self.text, self.caret);
        let k = s[i..].chars().next().or(s[..i].chars().next_back()).map_or(0, kind);
        self.anchor = s[..i].char_indices().rev().take_while(|c| kind(c.1) == k).last().map_or(i, |c| c.0);
        self.caret = i + s[i..].chars().take_while(|c| kind(*c) == k).map(char::len_utf8).sum::<usize>();
    }
    fn keep(&mut self, typing: bool) {
        if !(typing && self.typing) {
            self.past.push((self.text.clone(), self.caret));
            if self.past.len() > 200 {
                self.past.remove(0);
            }
        }
        self.typing = typing;
        self.future.clear();
    }
    /// Writes over the selection. Line ends and control characters are left out, and so is what does not fit.
    pub fn insert(&mut self, new: &str) {
        let (a, b) = self.range();
        let mut room = self.most.saturating_sub(self.text.encode_utf16().count() - self.selected().encode_utf16().count());
        let new: String = new.chars().filter(|c| !c.is_control()).take_while(|c| {
            let fits = c.len_utf16() <= room;
            room = room.saturating_sub(c.len_utf16());
            fits
        }).collect();
        if new.is_empty() && a == b {
            return;
        }
        // undo goes back word by word
        self.typing &= new != " ";
        self.keep(new.chars().count() == 1 && a == b);
        self.text.replace_range(a..b, &new);
        self.caret = a + new.len();
        self.anchor = self.caret;
    }
    /// Takes away the selection, or what is between the caret and there.
    pub fn delete(&mut self, to: Move) {
        if self.caret == self.anchor {
            self.anchor = self.go(to);
        }
        let (a, b) = self.range();
        if a != b {
            self.keep(false);
            self.text.replace_range(a..b, "");
        }
        (self.caret, self.anchor) = (a, a);
    }
    pub fn undo(&mut self) {
        if let Some((text, caret)) = self.past.pop() {
            self.future.push((std::mem::replace(&mut self.text, text), self.caret));
            (self.caret, self.anchor, self.typing) = (caret, caret, false);
        }
    }
    pub fn redo(&mut self) {
        if let Some((text, caret)) = self.future.pop() {
            self.past.push((std::mem::replace(&mut self.text, text), self.caret));
            (self.caret, self.anchor, self.typing) = (caret, caret, false);
        }
    }
    pub fn clear(&mut self) {
        self.slid.set(0.0);
        *self = Field { slid: self.slid.clone(), ..Field::new(self.most, self.secret) };
    }
    /// What is to be seen, with dots for a secret, and the caret, the selection and what is being composed in it, in UTF-16.
    pub fn shown(&self) -> Shown {
        let (a, b) = self.range();
        let part = |s: &str| if self.secret { "•".repeat(s.chars().count()) } else { s.to_string() };
        let count = |s: &str| part(s).encode_utf16().count();
        match &self.compose {
            Some((new, at)) => {
                let (head, tail) = (part(&self.text[..a]), part(&self.text[b..]));
                let from = head.encode_utf16().count();
                let new_len = new.encode_utf16().count();
                Shown { text: head + new + &tail, caret: from + (*at).min(new_len), marked: (from, from), composing: Some((from, from + new_len)) }
            }
            None => Shown { text: part(&self.text), caret: count(&self.text[..self.caret]), marked: (count(&self.text[..a]), count(&self.text[..b])), composing: None },
        }
    }
    /// The byte a place in what is shown stands for.
    pub fn from_shown(&self, at: usize) -> usize {
        let (mut n, mut byte) = (0, 0);
        for c in self.text.chars() {
            if n >= at {
                break;
            }
            n += if self.secret { 1 } else { c.len_utf16() };
            byte += c.len_utf8();
        }
        byte
    }
}
#[derive(Clone, Debug, PartialEq)]
pub struct Shown {
    pub text: String,
    pub caret: usize,
    pub marked: (usize, usize),
    pub composing: Option<(usize, usize)>,
}
