//! Finds words on the screen by sight, with the text recognition built into the system. It runs on this PC in about 50 ms, in any app, also in pictures and videos.
use crate::text::{is_word, split};

pub use crate::os::sight::read;
/// On a new Mac it needs half a minute before it reads well, so that begins before anybody asks.
#[cfg(target_os = "macos")]
pub use crate::os::sight::ready;

/// A word and its place: left, top, right, bottom.
pub type Word = (String, f64, f64, f64, f64);
pub type Spot = (f64, f64, f64, f64);

/// The same for look-alikes the recognition mixes up.
pub fn spell(text: &str) -> String {
    text.to_lowercase().chars().filter(|c| is_word(*c)).map(|c| match c { '0' => 'o', 'l' | '1' | '|' => 'i', c => c }).collect()
}
/// Every place of those words as (left, top, right, bottom). At the start of a word if it is anywhere there, so "gold" is not "marigold".
pub fn find(lines: &[Vec<Word>], words: &str) -> Vec<Spot> {
    let want: Vec<String> = split(words).map(spell).filter(|w| !w.is_empty()).collect();
    let Some((last, before)) = want.split_last() else { return vec![] };
    let whole = crate::text::strip(words).to_lowercase();
    let (mut at_start, mut inside) = (vec![], vec![]);
    for line in lines {
        let seen: Vec<String> = line.iter().map(|w| spell(&w.0)).collect();
        // one word read as two
        let joined = |i: usize| i > 0 && line[i].1 - line[i - 1].3 < 0.2 * (line[i].4 - line[i].2) && line[i - 1].0.chars().next_back().is_some_and(|c| c != '_' && is_word(c));
        for i in 0..(line.len() + 1).saturating_sub(want.len()) {
            let (part, place) = (&seen[i..i + want.len()], &line[i..i + want.len()]);
            if before.is_empty() {
                let Some(k) = part[0].find(last.as_str()).map(|b| part[0][..b].chars().count()) else { continue };
                let (text, l, t, r, b) = &line[i];
                let letters: Vec<char> = text.chars().collect();
                let wide = (r - l) / letters.len().max(1) as f64;
                // which letters of the word those are, with the signs between them and the ones asked for around them: "€24.50"
                let places: Vec<usize> = (0..letters.len()).filter(|i| is_word(letters[*i])).collect();
                let place = |i: usize| places.get(i).or(places.last()).copied().unwrap_or(0);
                let (mut from, mut to) = (place(k), place(k + last.chars().count() - 1) + 1);
                let first: Vec<char> = words.trim().chars().take_while(|c| !is_word(*c)).collect();
                let then: Vec<char> = words.trim().chars().rev().take_while(|c| !is_word(*c)).collect();
                for c in first.iter().rev() { if from > 0 && letters[from - 1] == *c { from -= 1 } }
                for c in then.iter().rev() { if to < letters.len() && letters[to] == *c { to += 1 } }
                let spot = (l + wide * from as f64, *t, r.min(l + wide * to as f64), *b);
                let low = text.to_lowercase();
                let new = k == 0 && !joined(i) || low.char_indices().any(|(n, c)| !is_word(c) && low[n + c.len_utf8()..].starts_with(&whole));
                if new { at_start.push(spot) } else { inside.push(spot) }
            } else if part[..before.len()] == *before && part[before.len()].starts_with(last.as_str()) {
                let edge = |f: fn(&Word) -> f64| place.iter().map(f);
                at_start.push((place[0].1, edge(|w| w.2).fold(f64::MAX, f64::min), place[place.len() - 1].3, edge(|w| w.4).fold(f64::MIN, f64::max)));
            }
        }
    }
    if at_start.is_empty() { inside } else { at_start }
}
