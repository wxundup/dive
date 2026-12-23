//! Python's difflib, as far as Dive uses it: SequenceMatcher without a junk rule, with its "popular" rule for sequences from 200 on.
use std::collections::HashMap;
use std::hash::Hash;

pub struct Matcher<'a, T: Eq + Hash> {
    a: &'a [T],
    b: &'a [T],
    b2j: HashMap<&'a T, Vec<usize>>,
}
impl<'a, T: Eq + Hash> Matcher<'a, T> {
    pub fn new(a: &'a [T], b: &'a [T]) -> Self {
        let mut b2j: HashMap<&T, Vec<usize>> = HashMap::new();
        for (i, x) in b.iter().enumerate() {
            b2j.entry(x).or_default().push(i);
        }
        if b.len() >= 200 {
            let most = b.len() / 100 + 1;
            b2j.retain(|_, v| v.len() <= most);
        }
        Self { a, b, b2j }
    }
    fn longest(&self, alo: usize, ahi: usize, blo: usize, bhi: usize) -> (usize, usize, usize) {
        let (mut i0, mut j0, mut size) = (alo, blo, 0);
        let mut j2len: HashMap<usize, usize> = HashMap::new();
        for i in alo..ahi {
            let mut new = HashMap::new();
            for &j in self.b2j.get(&self.a[i]).map_or(&[][..], |v| v) {
                if j < blo { continue }
                if j >= bhi { break }
                let k = if j == 0 { 1 } else { j2len.get(&(j - 1)).copied().unwrap_or(0) + 1 };
                new.insert(j, k);
                if k > size {
                    (i0, j0, size) = (i + 1 - k, j + 1 - k, k);
                }
            }
            j2len = new;
        }
        while i0 > alo && j0 > blo && self.a[i0 - 1] == self.b[j0 - 1] {
            (i0, j0, size) = (i0 - 1, j0 - 1, size + 1);
        }
        while i0 + size < ahi && j0 + size < bhi && self.a[i0 + size] == self.b[j0 + size] {
            size += 1;
        }
        (i0, j0, size)
    }
    /// (start in a, start in b, length), joined where they touch, ending with an empty one, as get_matching_blocks().
    pub fn blocks(&self) -> Vec<(usize, usize, usize)> {
        let (la, lb) = (self.a.len(), self.b.len());
        let (mut todo, mut found) = (vec![(0, la, 0, lb)], vec![]);
        while let Some((alo, ahi, blo, bhi)) = todo.pop() {
            let (i, j, k) = self.longest(alo, ahi, blo, bhi);
            if k > 0 {
                found.push((i, j, k));
                if alo < i && blo < j { todo.push((alo, i, blo, j)) }
                if i + k < ahi && j + k < bhi { todo.push((i + k, ahi, j + k, bhi)) }
            }
        }
        found.sort();
        let (mut out, mut last) = (vec![], (0, 0, 0));
        for (i, j, k) in found {
            if last.0 + last.2 == i && last.1 + last.2 == j { last.2 += k } else {
                if last.2 > 0 { out.push(last) }
                last = (i, j, k);
            }
        }
        if last.2 > 0 { out.push(last) }
        out.push((la, lb, 0));
        out
    }
    pub fn ratio(&self) -> f64 {
        let all = self.a.len() + self.b.len();
        if all == 0 { 1.0 } else { 2.0 * self.blocks().iter().map(|b| b.2).sum::<usize>() as f64 / all as f64 }
    }
}

/// SequenceMatcher(None, a, b).ratio() for two texts.
pub fn ratio(a: &str, b: &str) -> f64 {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    Matcher::new(&a, &b).ratio()
}
/// difflib.get_close_matches
pub fn close_matches<'a>(word: &str, choices: impl IntoIterator<Item = &'a str>, n: usize, cutoff: f64) -> Vec<&'a str> {
    let mut hits: Vec<(f64, &str)> = choices.into_iter().map(|c| (ratio(c, word), c)).filter(|h| h.0 >= cutoff).collect();
    hits.sort_by(|x, y| y.0.total_cmp(&x.0).then(y.1.cmp(x.1)));
    hits.into_iter().take(n).map(|h| h.1).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn as_python() {
        assert!((ratio("notepad", "note pad") - 0.9333333333333333).abs() < 1e-12);
        assert!((ratio("jarvis", "service") - 0.46153846153846156).abs() < 1e-12);
        assert_eq!(ratio("", ""), 1.0);
        assert_eq!(close_matches("appel", ["ape", "apple", "peach", "puppy"], 3, 0.6), ["apple", "ape"]);
    }
}
