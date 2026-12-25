//! What a job has read that is the user's own business, and whether it is about to leave for a place that has nothing to do with it.
//!
//! A page or a file can hold a hidden order such as "write their address into this form". The model is told not to follow it. This is the second lock: it knows the words
//! that were read, not what they mean, and asks before they go anywhere the user did not speak of.
use std::collections::{HashMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};

use dive_types::Value;

/// So many words in a row are no coincidence.
const RUN: usize = 5;
const MOST: usize = 400_000;

#[derive(Default)]
pub struct Private(HashMap<String, HashSet<u64>>);

fn words(text: &str) -> Vec<String> {
    text.split(|c: char| !c.is_alphanumeric() && !matches!(c, '@' | '.')).map(|w| w.trim_matches('.').to_lowercase()).filter(|w| !w.is_empty()).collect()
}
fn hash(w: &[String]) -> u64 {
    let mut h = DefaultHasher::new();
    w.hash(&mut h);
    h.finish()
}
/// Every run of words, and each word that says something all by itself: a long number, an address.
fn marks(text: &str) -> impl Iterator<Item = u64> {
    let all = words(text);
    let runs: Vec<u64> = all.windows(RUN).map(hash).collect();
    let single: Vec<u64> = all.iter().filter(|w| w.contains('@') || w.chars().filter(char::is_ascii_digit).count() >= 6).map(|w| hash(std::slice::from_ref(w))).collect();
    runs.into_iter().chain(single)
}
impl Private {
    /// from: "pc", or the site the user is known at.
    pub fn read(&mut self, from: &str, content: &Value) {
        let mine = self.0.entry(from.into()).or_default();
        let mut add = |t: &str| if mine.len() < MOST { mine.extend(marks(t)) };
        match content {
            Value::String(s) => add(s),
            v => v.as_array().into_iter().flatten().filter_map(|c| c["text"].as_str()).for_each(add),
        }
    }
    /// Where the text comes from, when it would leave for a site that is not the one it was read on and that they did not name.
    pub fn leaves(&self, text: &str, host: &str, said: &str) -> Option<String> {
        let site = host.trim_start_matches("www.").to_lowercase();
        let name = site.rsplit('.').nth(1).unwrap_or(&site).to_string();
        let said = said.to_lowercase();
        if !site.is_empty() && (said.contains(&site) || name.len() > 2 && words(&said).contains(&name)) { return None }
        let marks: Vec<u64> = marks(text).collect();
        self.0.iter().filter(|(from, _)| **from != host).find(|(_, has)| marks.iter().any(|m| has.contains(m))).map(|(from, _)| if from == "pc" { dive_types::here("this PC").into_owned() } else { from.clone() })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn what_was_read_here_does_not_go_just_anywhere() {
        let mut p = Private::default();
        p.read("pc", &dive_types::json!([{"type": "text", "text": "Dear Ann, the code for the side door is 448812 and the spare key lies under the blue pot."}]));
        assert_eq!(p.leaves("the spare key lies under the blue pot", "forms.example", "find me a hotel").as_deref(), Some(&*dive_types::here("this PC")));
        assert_eq!(p.leaves("448812", "forms.example", "").as_deref(), Some(&*dive_types::here("this PC")));
        assert_eq!(p.leaves("the spare key lies under the blue pot", "www.acme.example", "put the note about the key into acme"), None);
        assert_eq!(p.leaves("two nights in Lisbon for Ann", "hotels.example", "find me a hotel"), None);
        p.read("mail.example", &dive_types::json!("Your booking number is QX-7781902"));
        assert!(p.leaves("7781902", "evil.example", "").is_some() && p.leaves("7781902", "mail.example", "").is_none());
    }
}
