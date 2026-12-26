//! Where files are, from a list of every file name that is there already: the program Everything (voidtools.com) keeps one on Windows, and Spotlight on a Mac.
//! It answers in hundredths of a second. Nothing here needs it: where it does not run, the answer is None and the caller looks for itself.
use std::path::{MAIN_SEPARATOR as I, Path, PathBuf};

pub use crate::os::everything::SKIP;
#[cfg(target_os = "macos")]
pub(crate) use crate::os::everything::ask;

#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    pub path: PathBuf,
    pub folder: bool,
    pub size: u64,
    /// tenths of a microsecond since 1601
    pub changed: u64,
}

/// The search for names with these words, in the language of Everything, which the Mac side reads as well. Each word is in the name or in a folder around it, and at least one is in the name; with `any`, one is enough.
pub fn wording(words: &[String], kinds: &[String], folder: Option<&Path>, any: bool) -> String {
    let mut out: Vec<String> = vec![];
    if !words.is_empty() { out.push(format!("<{}>", words.join("|"))) }
    if !any && words.len() > 1 { out.extend(words.iter().map(|w| format!("path:{w}"))) }
    if !kinds.is_empty() { out.push(format!("ext:{}", kinds.join(";"))) }
    if let Some(f) = folder { out.push(format!("path:\"{}{I}\"", f.to_string_lossy().trim_end_matches(I))) }
    out.extend(SKIP.iter().map(|s| format!("!path:\"{I}{s}{I}\"")));
    out.push(format!("!path:\"{I}.\" !path:\"{I}~$\" !path:\"{I}$\""));
    out.join(" ")
}
/// What fits, the newest or the largest first. None: nobody is there to ask.
pub fn search(text: &str, largest: bool, most: u32) -> Option<Vec<Found>> { crate::os::everything::search(text, largest, most) }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_search_is_written_in_its_language() {
        let w = |s: &str| s.split(' ').map(String::from).collect::<Vec<_>>();
        let both = wording(&w("priya spend"), &w("pdf csv"), Some(Path::new(&format!("{I}Repos{I}"))), false);
        assert!(both.starts_with(&format!("<priya|spend> path:priya path:spend ext:pdf;csv path:\"{I}Repos{I}\" !path:\"{I}{}{I}\"", SKIP[0])), "{both}");
        assert!(wording(&w("priya spend"), &[], None, true).starts_with(&format!("<priya|spend> !path:\"{I}{}{I}\"", SKIP[0])));
    }
    /// Says how long it takes and how much it found, not what.
    #[test]
    #[ignore = "asks Everything or Spotlight about the files of this PC"]
    fn how_long_everything_takes() {
        let w = |s: &str| s.split(' ').filter(|w| !w.is_empty()).map(String::from).collect::<Vec<_>>();
        use std::time::Instant;
        for (words, kinds, largest) in [("invoice", "pdf", false), ("notes", "txt md docx", false), ("", "", true), ("zxqv nothing", "", false)] {
            let begun = Instant::now();
            let got = search(&wording(&w(words), &w(kinds), None, false), largest, 3000);
            let real = got.iter().flatten().take(50).filter(|f| f.path.exists() && std::fs::metadata(&f.path).is_ok_and(|m| m.is_dir() == f.folder && (f.folder || m.len() == f.size))).count();
            println!("{:.3} s  {words:?} {kinds:?}  {:?} found, {real} of the first 50 are there with that size", begun.elapsed().as_secs_f64(), got.map(|g| g.len()));
        }
    }
}
