//! Writing text: caret, selection, words, undo, secrets, and what an input method has not finished.
use dive_ui::field::{Field, Move::*};

fn with(s: &str) -> Field {
    let mut f = Field::new(2000, false);
    f.insert(s);
    f
}
#[test]
fn caret_goes_by_whole_letters() {
    // a letter with an accent of its own, a family, a flag, a letter outside the first 65536
    for s in ["e\u{301}", "\u{1f468}\u{200d}\u{1f469}\u{200d}\u{1f467}", "\u{1f1e9}\u{1f1f0}", "\u{1f44d}\u{1f3fd}", "\u{20bb7}", "ä"] {
        let mut f = with(&format!("a{s}b"));
        f.step(Left, false);
        f.step(Left, false);
        assert_eq!(f.caret, 1, "{s}");
        f.step(Right, false);
        assert_eq!(f.caret, 1 + s.len(), "{s}");
        f.delete(Left);
        assert_eq!(f.text, "ab", "{s}");
    }
    let mut two = with("\u{1f1e9}\u{1f1f0}\u{1f1f8}\u{1f1ea}");
    two.delete(Left);
    assert_eq!(two.text, "\u{1f1e9}\u{1f1f0}");
}
#[test]
fn words() {
    let mut f = with("open  the file, please");
    f.step(WordLeft, false);
    assert_eq!(&f.text[f.caret..], "please");
    f.step(WordLeft, false);
    assert_eq!(&f.text[f.caret..], ", please");
    f.step(WordLeft, false);
    assert_eq!(&f.text[f.caret..], "file, please");
    f.step(Start, false);
    f.step(WordRight, false);
    assert_eq!(&f.text[f.caret..], "the file, please");
    f.delete(WordLeft);
    assert_eq!(f.text, "the file, please");
    f.word(5);
    assert_eq!(f.selected(), "file");
    f.word(f.text.len());
    assert_eq!(f.selected(), "please");
}
#[test]
fn selection() {
    let mut f = with("one two");
    f.step(WordLeft, true);
    assert_eq!(f.selected(), "two");
    // an arrow without Shift goes to the end of what is selected
    f.step(Right, false);
    assert_eq!((f.caret, f.selected()), (7, ""));
    f.step(Start, true);
    f.step(Left, false);
    assert_eq!(f.caret, 0);
    f.all();
    f.insert("x");
    assert_eq!(f.text, "x");
    let mut f = with("äöü");
    f.put(3, false);
    assert_eq!(f.caret, 2, "never inside of a letter");
    f.put(99, true);
    assert_eq!(f.selected(), "öü");
}
#[test]
fn undo_takes_back_what_was_typed_together() {
    let mut f = Field::new(100, false);
    for c in ["a", "b", " ", "c"] {
        f.insert(c);
    }
    f.undo();
    assert_eq!(f.text, "ab");
    f.undo();
    assert_eq!(f.text, "");
    f.undo();
    f.redo();
    f.redo();
    assert_eq!(f.text, "ab c");
    f.all();
    f.delete(Left);
    f.undo();
    assert_eq!(f.text, "ab c");
    f.insert("!");
    f.redo();
    assert_eq!(f.text, "ab c!");
}
#[test]
fn one_line_and_not_too_much() {
    assert_eq!(with("two\r\nlines\tand\u{7}more").text, "twolinesandmore");
    let mut f = Field::new(4, false);
    f.insert("ab\u{1f44d}c");
    assert_eq!(f.text, "ab\u{1f44d}", "counted as the page did, an emoji is two");
    f.insert("c");
    assert_eq!(f.text, "ab\u{1f44d}");
    f.all();
    f.insert("wxyz");
    assert_eq!(f.text, "wxyz");
}
#[test]
fn a_secret_shows_dots() {
    let mut f = Field::new(300, true);
    f.insert("sk or-ä");
    f.step(WordLeft, true);
    let s = f.shown();
    assert_eq!((s.text.as_str(), s.marked, s.caret), ("•••••••", (0, 7), 0));
    assert_eq!(f.from_shown(7), f.text.len());
    f.word(2);
    assert_eq!(f.range(), (0, f.text.len()), "a double click does not tell where a word ends");
}
#[test]
fn input_method() {
    let mut f = with("ab");
    f.step(Left, false);
    f.compose = Some(("か\u{20bb7}".into(), 1));
    let s = f.shown();
    assert_eq!((s.text.as_str(), s.composing, s.caret), ("aか\u{20bb7}b", Some((1, 4)), 2));
    assert_eq!(f.text, "ab", "nothing is written before it is done");
    f.all();
    assert_eq!(f.shown().text, "か\u{20bb7}", "it takes the place of what is selected");
}
#[test]
fn any_keys_at_all() {
    let mut f = Field::new(30, false);
    let bits = ["a", " ", "é", "e\u{301}", "\u{1f1e9}", "\u{200d}", "\u{1f469}", ",", "\u{1f3fd}"];
    let mut n = 7u64;
    for _ in 0..20_000 {
        n = n.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        let (what, k) = ((n >> 33) as usize, (n >> 50) as usize);
        let to = [Left, Right, WordLeft, WordRight, Start, End][k % 6];
        match what % 9 {
            0..=2 => f.insert(bits[k % bits.len()]),
            3 | 4 => f.step(to, k & 64 != 0),
            5 => f.delete(to),
            6 => f.put(k % 40, k & 64 != 0),
            7 => if k & 64 != 0 { f.undo() } else { f.redo() },
            _ => f.word(k % 40),
        }
        assert!(f.text.is_char_boundary(f.caret) && f.text.is_char_boundary(f.anchor));
        assert!(f.text.encode_utf16().count() <= 30);
        f.shown();
    }
}
