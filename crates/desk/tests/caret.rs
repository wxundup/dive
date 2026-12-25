//! Words are selected in a text with nothing but keys, also where lines wrap and where a list has signs that no key stops at.
use dive_desk::canvas::{Caret, select};
use dive_types::Result;

/// An editor `wide` signs across. `fixed`: signs that only ever come along with the one after them.
struct Editor { text: Vec<char>, wide: usize, fixed: char, at: usize, from: usize, keys: usize }
impl Editor {
    fn new(text: &str, wide: usize) -> Self { Self { text: text.chars().collect(), wide, fixed: '•', at: 0, from: 0, keys: 0 } }
    /// Where each line on the screen begins.
    fn lines(&self) -> Vec<usize> {
        let (mut out, mut n) = (vec![0], 0);
        for (i, c) in self.text.iter().enumerate() {
            n += 1;
            if *c == '\n' || n == self.wide { out.push(i + 1); n = 0 }
        }
        out
    }
    fn step(&mut self, key: &str) {
        let (lines, end) = (self.lines(), self.text.len());
        let row = lines.iter().rposition(|l| *l <= self.at).unwrap();
        let there = |row: usize| (lines[row] + self.at - lines[lines.iter().rposition(|l| *l <= self.at).unwrap()]).min(lines.get(row + 1).map_or(end, |n| n - 1));
        self.at = match key {
            "right" => (self.at + 1).min(end),
            "left" => self.at.saturating_sub(1),
            "down" if row + 1 < lines.len() => there(row + 1),
            "up" if row > 0 => there(row - 1),
            "ctrl+right" => (self.at + 1..end).find(|i| self.text[i - 1] == ' ' || self.text[i - 1] == '\n').unwrap_or(end),
            "ctrl+left" => (1..self.at).rev().find(|i| self.text[i - 1] == ' ').unwrap_or(0),
            _ => self.at,
        };
        if self.text.get(self.at) == Some(&self.fixed) && key != "left" { self.at += 1 } else if self.text.get(self.at) == Some(&self.fixed) { self.at = self.at.saturating_sub(1) }
    }
}
impl Caret for Editor {
    fn press(&mut self, combo: &str, times: usize) -> Result {
        for _ in 0..times {
            self.keys += 1;
            match combo {
                "ctrl+a" => (self.from, self.at) = (0, self.text.len()),
                "ctrl+home" => { self.at = 0; self.from = 0 }
                "ctrl+shift+home" => (self.from, self.at) = (self.at, 0),
                "shift+right" => self.at = (self.at + 1).min(self.text.len()),
                "right" if self.at != self.from => { self.at = self.at.max(self.from); self.from = self.at }
                k => { self.step(k); self.from = self.at }
            }
        }
        Ok(())
    }
    fn copy(&mut self) -> Result<String> {
        Ok(self.text[self.at.min(self.from)..self.at.max(self.from)].iter().collect::<String>().replace('\n', "\r\n"))
    }
}

fn long() -> String {
    (0..70).map(|i| format!("•Point {i}: {}", "the ball goes over the net and back again ".repeat(1 + i % 4))).collect::<Vec<_>>().join("\n") + "\nM\nBlocking comes last, Größe 7"
}
#[test]
fn words_are_selected_wherever_they_are() {
    for wide in [30, 80, 5000] {
        for words in ["Point 0:", "Point 1:", "Point 37: the ball", "Point 69:", "\nM", "Größe 7", "M\r\nBlocking"] {
            let mut e = Editor::new(&long(), wide);
            select(&mut e, words).unwrap_or_else(|f| panic!("{wide} {words}: {f:?}"));
            assert_eq!(e.copy().unwrap(), words.replace("\r\n", "\n").replace('\n', "\r\n"));
            assert!(e.keys < 700, "{wide} {words}: {} keys", e.keys);
        }
    }
}
#[test]
fn what_is_not_there_once_is_left_alone() {
    for (words, why) in [("Point 99", "are not in the text"), ("over the net", "times"), ("", "which words")] {
        let mut e = Editor::new(&long(), 80);
        let said = format!("{:?}", select(&mut e, words));
        assert!(said.contains(why) && e.copy().unwrap().is_empty(), "{words}: {said}");
    }
}
