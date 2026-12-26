//! Where a path really leads, and whether a job may go there. How paths are written on Windows and on a Mac is in place_win.rs and place_mac.rs.
use crate::gate::{HIDDEN, SECRET, Stop, no};
pub use crate::paths::*;
use crate::text::{Form, Rule, letter, strip};

fn exists(path: &str) -> bool {
    !path.contains('\0') && std::path::Path::new(path).exists()
}
pub fn isdir(path: &str) -> bool {
    !path.contains('\0') && std::path::Path::new(path).is_dir()
}

/// Their own folder.
pub static HOME: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| expanduser("~"));

/// A path as the tools may take it. `full` is what Python's version would act on. `also` are the other places the same words can mean, which is where a trick would hide:
/// without the variables filled in, because not every tool does that, and without the dots and spaces that Windows drops.
pub struct Place {
    pub full: String,
    pub also: Vec<String>,
}
fn real(path: &str) -> Result<String, Stop> {
    realpath(path).map_err(|_| Stop::Broke("OSError".into()))
}
/// The real place a path means, links followed. An error when it is somewhere no job may go.
pub fn place(path: &str, cwd: &str) -> Result<Place, Stop> {
    let told = strip(path).trim_matches('"');
    let path = expandvars(&expanduser(told));
    if elsewhere(&path) {
        return Err(Stop::ask("It wants to reach a file on another computer", &path));
    }
    if let Some(why) = odd(&path) {
        return no(why);
    }
    // on a Mac even a look at where a link leads can bring up a question of macOS, so what is closed anyway is not looked at
    if dive_types::MAC && SECRET.hit(&path) { return no(HIDDEN) }
    let full_ = real(&join(cwd, &path))?;
    if dive_types::MAC && full_ != "/dev/null" && device(&full_) { return no("That is a device, not a file") }
    if SECRET.hit(&path) || SECRET.hit(&full_) {
        return no(HIDDEN);
    }
    if path.contains('\0') {
        return no("That is not a path");
    }
    let mut also = vec![];
    for other in [told.to_string(), expanduser(told), expandvars(told)] {
        if other != path {
            if let Some(why) = odd(&other) {
                return no(why);
            }
            also.push(real(&join(cwd, &other))?);
        }
    }
    for i in 0..=also.len() {
        let p = if i == 0 { &full_ } else { &also[i - 1] };
        if let Some(q) = full(p).filter(|q| normcase(q) != normcase(p)) {
            if device(&q) {
                return no("That is a device, not a file");
            }
            also.push(real(&q)?);
        }
    }
    if also.iter().any(|p| SECRET.hit(p)) {
        return no(HIDDEN);
    }
    also.retain(|p| *p != full_);
    Ok(Place { full: full_, also })
}

pub fn inside(path: &str, folder: &str) -> bool {
    let (a, b) = (normcase(path), normcase(&realpath(folder).unwrap_or_else(|_| folder.into())));
    a == b || a.starts_with(&(b.trim_end_matches(SEP).to_string() + SEP))
}
/// The same where a yes opens something. A disk tells a few letters apart that lower case does not, such as the Kelvin sign and K.
fn within(path: &str, folder: &str) -> bool {
    inside(path, folder) && same_letters(path, &realpath(folder).unwrap_or_else(|_| folder.into()))
}

/// files that only hold something, never run
const PAPERS: [&str; 12] = [".txt", ".md", ".csv", ".tsv", ".docx", ".xlsx", ".pptx", ".pdf", ".rtf", ".srt", ".png", ".jpg"];
const MAKES: &str = r"(?<!\bnot )(?<!\bnever )(?<!\bdon t )(?<!\bdont )(?<!\bwithout )\b(?:write|make|create|save|put|store|export|drop|place|draft|leave)\b";
rules! {
    /// places and names other programs act on
    RUNS = r"(?i)[\\/]\.|[\\/](?:claude|agents|gemini)\.md$|[\\/]start ?up[\\/]";
}

/// The folders a job may write in, and the words the user gave it. A new file they asked for needs no second yes.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Places {
    pub all: Vec<String>,
    pub words: String,
    /// the sites they have open themselves, such as localhost:3000. Said by Dive, not by a page
    pub open: Vec<String>,
}
impl Places {
    pub fn new(folders: &[&str]) -> Self {
        Self { all: folders.iter().map(|f| f.to_string()).collect(), ..Self::default() }
    }
    pub fn ours(&mut self, path: &str) -> bool {
        if self.all.iter().any(|d| within(path, d)) {
            return true;
        }
        let folder = dirname(path);
        if exists(path) || !PAPERS.contains(&ext(path).to_lowercase().as_str()) || RUNS.hit(path) || !isdir(&folder) {
            return false;
        }
        let plain = |s: &str| format!(" {} ", s.to_lowercase().split(|c| !letter(c) || c == '_').filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" "));
        let (words, name, file) = (plain(&self.words), plain(basename(&folder)), plain(basename(path)));
        let says = |pattern: String| Rule::new(&pattern).surely(&words); // the names in it are letters and spaces only
        // "save a summary in my notes folder", "on the desktop". Not "a summary of the files in my notes": that says where to read
        let there = !strip(&name).is_empty() && says(format!(r"{MAKES}(?:(?! (?:of|from|about|not) ).){{0,80}}? (?:in|into|to|on|under|inside)(?:(?: [\p{{L}}\p{{N}}_]+){{0,2}}{name}|{})", plain(&folder)));
        if there || inside(path, &HOME) && says(format!(r"{MAKES}(?:(?! not ).){{0,60}}?{file}")) {
            self.all.push(path.into()); // what it made itself it may also correct
            return true;
        }
        false
    }
    /// Whether the task asks to change just this file of theirs, by its name. Some(false): it says a part of the name, which is worth a question.
    pub fn theirs_to_change(&self, path: &str) -> Option<bool> {
        if !PAPERS.contains(&ext(path).to_lowercase().as_str()) || RUNS.hit(path) || !inside(path, &HOME) && !self.words.to_lowercase().contains(&dirname(path).to_lowercase()) { return None }
        if dive_words::asked::holds_back(&self.words) || !rule!(r"(?i)(?<!\bnot )(?<!\bnever )(?<!\bdon't )(?<!\bwithout )\b(?:add|append|change|clean|complete|correct|edit|enter|extend|fill|fix|insert|log|mark|move|paste|put|record|remove|rename|replace|set|sort|type|update|write)\b").surely(&self.words) { return None }
        let split = |s: &str| s.to_lowercase().split(|c| !letter(c) || c == '_').filter(|w| !w.is_empty()).map(String::from).collect::<Vec<_>>();
        let name = basename(path);
        let (said, stem) = (split(&self.words), split(&name[..name.len() - ext(path).len()]));
        if stem.is_empty() { return None }
        // "from the sales sheet" says where to read
        let plain = format!(" {} ", said.join(" "));
        if ["from", "of"].iter().any(|w| ["", "my ", "the ", "our ", "this "].iter().any(|m| plain.contains(&format!(" {w} {m}{} ", stem.join(" "))))) { return None }
        if stem.iter().all(|w| said.contains(w)) && stem.iter().any(|w| w.chars().count() > 3) { return Some(true) }
        stem.iter().any(|w| w.chars().count() > 3 && w.chars().any(char::is_alphabetic) && said.contains(w)).then_some(false)
    }
    /// The first of the places the words can mean that is not ours. None when all are.
    pub fn strange<'a>(&mut self, p: &'a Place) -> Option<&'a str> {
        let kept = self.all.len();
        let bad = std::iter::once(&p.full).chain(&p.also).find(|x| !self.ours(x));
        if bad.is_some() {
            self.all.truncate(kept);
        }
        bad.map(|s| s.as_str())
    }
}

/// A place the way a person would say it.
pub fn shown(path: &str) -> String {
    let name = Some(basename(path.trim_end_matches(SEP))).filter(|n| !n.is_empty()).unwrap_or(path);
    let folder = dirname(path);
    match basename(&folder) {
        "" => format!("“{name}”"),
        f => format!("“{name}” in {f}"),
    }
}

/// How a browser reads a name of a computer: look-alike digits and dots become plain ones, and characters nobody sees go.
pub(crate) fn plain_host(host: &str) -> String {
    let unseen = |c: char| matches!(c, '\u{ad}' | '\u{34f}' | '\u{180b}'..='\u{180f}' | '\u{200b}'..='\u{200d}' | '\u{2060}'..='\u{2064}' | '\u{fe00}'..='\u{fe0f}' | '\u{feff}');
    crate::text::normal(host, Form::Kc).chars().filter(|c| !unseen(*c)).map(|c| if c == '。' { '.' } else { c }).collect::<String>().to_lowercase()
}
pub(crate) fn there(path: &str) -> bool {
    exists(path)
}
