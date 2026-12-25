//! Documents by their name: those that the system lists as opened lately, and those Dive wrote in with the user.
use std::path::{Path, PathBuf};

use dive_types::{Fault, Result, difflib, failed, re};

use crate::everything;
use crate::os::papers::{far, links, target};

pub use crate::os::papers::{at, recent, runs};

/// How many written texts are remembered.
const KEPT: usize = 8;

/// The document a window title starts with: "*plan.txt - Notepad" is plan.txt.
pub fn document(title: &str) -> String {
    let t = title.trim().trim_start_matches(['*', '●', '•', ' ']);
    let end = [" - ", " — ", " – ", " | ", " • "].iter().filter_map(|s| t.rfind(s)).max().unwrap_or(t.len());
    t[..end].trim().trim_end_matches(['*', '●', ' ']).to_string()
}
/// The words of a name, without the kind of file at its end.
fn plain(name: &str) -> String {
    let stem = match name.rsplit_once('.') {
        Some((s, kind)) if !s.is_empty() && kind.len() <= 5 && kind.chars().all(|c| c.is_ascii_alphanumeric()) && kind.chars().any(|c| c.is_ascii_alphabetic()) => s,
        _ => name,
    };
    stem.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(str::to_lowercase).collect::<Vec<_>>().join(" ")
}
/// Whether the window with this title has that document.
pub fn shows(title: &str, name: &str) -> bool {
    let want = plain(name);
    !want.is_empty() && plain(&document(title)) == want
}
/// Which of these names somebody means, the likeliest first and otherwise in their order: the same name, one that holds it, one with all of its words.
pub fn meant(name: &str, names: &[String]) -> Vec<usize> {
    let want = plain(name);
    if want.is_empty() { return vec![] }
    let fits = |n: &str| {
        let n = plain(n);
        let has: Vec<&str> = n.split(' ').collect();
        if n == want { Some(0) } else if format!(" {n} ").contains(&format!(" {want} ")) { Some(1) } else if want.split(' ').all(|w| has.contains(&w)) { Some(2) } else { None }
    };
    let mut out: Vec<(u8, usize)> = names.iter().enumerate().filter_map(|(i, n)| fits(n).map(|f| (f, i))).collect();
    out.sort();
    out.into_iter().map(|o| o.1).collect()
}
/// The document with this name among those links, or else anywhere on the PC. One on another computer is left out: asking for it can take very long.
pub fn find(name: &str, folder: &Path, everything: impl Fn(&[String]) -> Vec<PathBuf>) -> Result<PathBuf> {
    let links = links(folder);
    let names: Vec<String> = links.iter().map(|l| l.0.clone()).collect();
    let mut program = false;
    for i in meant(name, &names) {
        let Some(to) = target(&links[i].1).filter(|t| !far(t) && t.is_file()) else { continue };
        if !runs(&to) { return Ok(to) }
        program = true;
    }
    // it was not opened lately, but it may be there
    let words: Vec<String> = plain(name).split(' ').filter(|w| !w.is_empty()).map(String::from).collect();
    let there: Vec<PathBuf> = if words.is_empty() { vec![] } else { everything(&words).into_iter().filter(|p| !runs(p) && !far(p)).collect() };
    let called: Vec<String> = there.iter().map(|p| p.file_name().unwrap_or_default().to_string_lossy().into_owned()).collect();
    if let Some(i) = meant(name, &called).into_iter().find(|i| there[*i].is_file()) { return Ok(there[i].clone()) }
    if program { return failed(format!("{name} is a program or a script, so opening it would run it")) }
    let near = difflib::close_matches(&name.to_lowercase(), names.iter().map(String::as_str), 3, 0.5);
    failed(format!("no document called {name} was opened lately.{} It may be in the app it was written in, under its recent files", if near.is_empty() { String::new() } else { format!(" Names that come close: {}.", near.join(", ")) }))
}
/// Files anywhere on the PC with these words in the name, the newest first, where the program Everything runs.
pub fn anywhere(words: &[String]) -> Vec<PathBuf> {
    everything::search(&everything::wording(words, &[], None, false), false, 500).unwrap_or_default().into_iter().filter(|f| !f.folder).map(|f| f.path).collect()
}
/// The documents Dive wrote in with the user, newest first, in a file so that they are still known tomorrow.
pub struct Papers(PathBuf);
impl Papers {
    pub fn new(folder: &Path) -> Self {
        Self(folder.join("data").join("papers.json"))
    }
    pub fn all(&self) -> Vec<String> {
        std::fs::read(&self.0).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
    }
    /// Remembers the document in the window with this title. One without a name yet cannot be found again.
    pub fn wrote_in(&self, title: &str) -> Result {
        let name = document(title);
        if name.is_empty() || name.chars().count() > 120 || re!(r"(?i)^(?:untitled|new|unnamed|no name|document|sheet|book|presentation)(?:\W*(?:document|text|file|note|page|tab))*\W*\d*$").is_match(&name).unwrap_or(false) { return Ok(()) }
        let mut all = self.all();
        if all.first() == Some(&name) { return Ok(()) }
        all.retain(|n| *n != name);
        all.insert(0, name);
        all.truncate(KEPT);
        let write = || -> std::io::Result<()> {
            if let Some(d) = self.0.parent() { std::fs::create_dir_all(d)? }
            std::fs::write(&self.0, serde_json::to_vec(&all)?)
        };
        write().map_err(|e| Fault::Failed(e.to_string()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all(names: &[&str]) -> Vec<String> { names.iter().map(|n| n.to_string()).collect() }

    #[test]
    fn a_title_gives_its_document() {
        for (title, name) in [("*plan.txt - Notepad", "plan.txt"), ("Garden - beans - WordPad", "Garden - beans"), ("Trip ideas — Writer", "Trip ideas"), ("Trip ideas", "Trip ideas"), ("● main.md", "main.md")] {
            assert_eq!(document(title), name);
        }
    }
    #[test]
    fn the_likeliest_name_comes_first() {
        let names = all(&["garden plan old.txt", "Garden Plan.docx", "plan for the garden.txt", "gardener.txt"]);
        assert_eq!(meant("garden plan", &names), [1, 0, 2]);
        assert_eq!(meant("Garden Plan.docx", &names), [1, 0, 2]);
        assert!(meant("budget", &names).is_empty() && meant(".", &names).is_empty());
    }
    #[test]
    fn written_texts_are_remembered_once_and_not_without_a_name() {
        let folder = std::env::temp_dir().join(format!("dive_wrote_{}", std::process::id()));
        let papers = Papers::new(&folder);
        for t in ["plan.txt - Notepad", "Untitled - Notepad", "New Text Document - Notepad", "Document1 - Word", "trip.md - Writer", "*plan.txt - Notepad"] { papers.wrote_in(t).unwrap() }
        assert_eq!(Papers::new(&folder).all(), ["plan.txt", "trip.md"]);
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
