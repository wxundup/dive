//! Asks Spotlight where files are.
use crate::everything::Found;
use objc2_core_foundation::{CFArray, CFRetained, CFString, CFType};
use objc2_core_services::{MDItem, MDQuery, MDQueryOptionFlags, MDQuerySortOptionFlags, kMDItemFSContentChangeDate, kMDItemFSSize, kMDItemPath, kMDQueryScopeComputer};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

/// Nothing in these is a file somebody would ask for.
pub const SKIP: [&str; 10] = ["library", "node_modules", "system", "private", "usr", "opt", "site-packages", "__pycache__", "deriveddata", "pods"];

/// What was asked for in the language of Everything, as `wording` writes it.
#[derive(Debug, Default, PartialEq)]
struct Asked { names: Vec<String>, kinds: Vec<String>, within: Vec<String>, without: Vec<String> }
fn parts(text: &str) -> Asked {
    let (mut out, mut part, mut quoted) = (vec![], String::new(), false);
    for c in text.chars().chain([' ']) {
        if c == '"' { quoted = !quoted }
        if c == ' ' && !quoted { if !part.is_empty() { out.push(std::mem::take(&mut part)) } } else { part.push(c) }
    }
    let mut all = Asked::default();
    for p in out {
        let bare = |s: &str| s.replace('"', "").to_lowercase();
        if let Some(x) = p.strip_prefix("!path:") { all.without.push(bare(x)) } else if let Some(x) = p.strip_prefix("path:") { all.within.push(x.replace('"', "")) }
        else if let Some(x) = p.strip_prefix("ext:") { all.kinds = bare(x).split(';').map(Into::into).collect() }
        else if let Some(x) = p.strip_prefix('<').and_then(|x| x.strip_suffix('>')) { all.names = bare(x).split('|').map(Into::into).collect() }
        else { all.names.push(bare(&p)) }
    }
    all
}
/// The same for Spotlight. c: large and small letters are the same, d: é is found with e.
fn query(a: &Asked) -> String {
    let safe = |s: &str| s.replace('\\', "\\\\").replace('"', "\\\"").replace('*', "\\*");
    let one = |all: &[String], how: &dyn Fn(&str) -> String| (!all.is_empty()).then(|| format!("({})", all.iter().map(|w| how(&safe(w))).collect::<Vec<_>>().join(" || ")));
    let all: Vec<String> = [one(&a.names, &|w| format!("kMDItemFSName == \"*{w}*\"cd")), one(&a.kinds, &|k| format!("kMDItemFSName == \"*.{k}\"c"))].into_iter().flatten().collect();
    if all.is_empty() { "kMDItemFSName == \"*\"".into() } else { all.join(" && ") }
}
/// The files of the user in iCloud and in what Dropbox, OneDrive and Google Drive keep on the disk lie in the Library, and so do thousands that are none.
static CLOUDS: LazyLock<[String; 2]> = LazyLock::new(|| { let home = std::env::var("HOME").unwrap_or_default().to_lowercase(); [format!("{home}/library/mobile documents/"), format!("{home}/library/cloudstorage/")] });
fn fits(a: &Asked, path: &Path) -> bool {
    let whole = path.to_string_lossy().to_lowercase();
    let own = CLOUDS.iter().find_map(|c| whole.strip_prefix(c.as_str())).map_or(whole.clone(), |rest| format!("/{rest}"));
    a.within.iter().all(|w| whole.contains(&w.to_lowercase())) && !a.without.iter().any(|w| own.contains(w.as_str()))
}
pub fn search(text: &str, largest: bool, most: u32) -> Option<Vec<Found>> {
    let a = parts(text);
    let folder = a.within.iter().find(|w| w.starts_with('/')).map(|w| PathBuf::from(if w.len() > 1 { w.trim_end_matches('/') } else { w }));
    let q = query(&a);
    // to sort every file there is by its size takes long, and a large one is what they want
    let found = if largest && a.names.is_empty() { ask(&format!("{q} && kMDItemFSSize >= 20000000"), folder.as_deref(), true, 5000)?.into_iter().filter(|f| fits(&a, &f.path)).collect() } else { vec![] };
    let mut found: Vec<Found> = if found.len() >= 40 { found } else { ask(&q, folder.as_deref(), largest, if a.names.is_empty() && a.kinds.is_empty() { most.saturating_mul(4).max(2000) } else { 20_000 })?.into_iter().filter(|f| fits(&a, &f.path)).collect() };
    if largest { found.sort_by_key(|f| std::cmp::Reverse(f.size)) } else { found.sort_by_key(|f| std::cmp::Reverse(f.changed)) }
    found.truncate(most as usize);
    Some(found)
}
/// What Spotlight finds for a question in its own language, the newest or the largest first.
pub(crate) fn ask(query: &str, folder: Option<&Path>, largest: bool, most: u32) -> Option<Vec<Found>> {
    // SAFETY: constants of the framework.
    let by = unsafe { if largest { kMDItemFSSize } else { kMDItemFSContentChangeDate } }?;
    Some(sorted(query, folder, by, most)?.into_iter().filter_map(|path| {
        let about = std::fs::symlink_metadata(&path).ok()?;
        // as Windows counts it: tenths of a microsecond since 1601
        Some(Found { folder: about.is_dir(), size: if about.is_dir() { 0 } else { about.len() }, changed: ((about.mtime() + 11_644_473_600).max(0) as u64) * 10_000_000 + about.mtime_nsec() as u64 / 100, path })
    }).collect())
}
/// The paths for a question, those with the most of `by` first. None: Spotlight is switched off, or the question is none.
pub(crate) fn sorted(query: &str, folder: Option<&Path>, by: &CFString, most: u32) -> Option<Vec<PathBuf>> {
    // SAFETY: the results stay with the query, which lives until the end of this, and they are what the framework says they are.
    unsafe {
        let q = MDQuery::new(None, Some(&CFString::from_str(query)), None, Some(CFArray::from_objects(&[by]).as_opaque()))?;
        q.set_sort_option_flags_for_attribute(Some(by), MDQuerySortOptionFlags::ReverseSortOrderFlag.0);
        let place: CFRetained<CFArray<CFString>> = match folder { Some(f) => CFArray::from_retained_objects(&[CFString::from_str(&f.to_string_lossy())]), None => CFArray::from_objects(&[kMDQueryScopeComputer?]) };
        q.set_search_scope(Some(place.as_opaque()), 0);
        q.set_max_count(most as isize);
        if !q.execute(MDQueryOptionFlags::Synchronous.0 as usize) { return None }
        Some((0..q.result_count()).filter_map(|i| {
            let item = q.result_at_index(i).cast::<MDItem>().as_ref()?;
            let at: CFRetained<CFType> = item.attribute(kMDItemPath)?;
            Some(PathBuf::from(at.downcast_ref::<CFString>()?.to_string()))
        }).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::everything::wording;

    fn w(s: &str) -> Vec<String> { s.split(' ').map(String::from).collect() }
    #[test]
    fn the_language_of_everything_is_understood() {
        let a = parts(&wording(&w("priya spend"), &w("pdf csv"), Some(Path::new("/Users/x/My files")), false));
        assert_eq!((&a.names, &a.kinds, &a.within), (&w("priya spend"), &w("pdf csv"), &vec!["priya".to_string(), "spend".into(), "/Users/x/My files/".into()]));
        assert_eq!(query(&a), r#"(kMDItemFSName == "*priya*"cd || kMDItemFSName == "*spend*"cd) && (kMDItemFSName == "*.pdf"c || kMDItemFSName == "*.csv"c)"#);
        for (path, is) in [("/Users/x/My files/Priya/spend.pdf", true), ("/Users/x/My files/spend.pdf", false), ("/Users/x/My files/.git/priya spend.pdf", false), ("/Users/x/My files/node_modules/priya spend.pdf", false), ("/Users/y/priya spend.pdf", false)] { assert_eq!(fits(&a, Path::new(path)), is, "{path}") }
        let fonts = parts("ext:ttf;otf \"Fira Code\"");
        assert_eq!((fonts.names, fonts.kinds), (vec!["fira code".to_string()], w("ttf otf")));
        assert_eq!(query(&parts("a\"\"*")), r#"(kMDItemFSName == "*a\**"cd)"#);
        assert!(fits(&parts("!path:\"/library/\""), &PathBuf::from(std::env::var("HOME").unwrap()).join("Library/CloudStorage/Dropbox/plan.txt")));
    }
    #[test]
    fn a_file_of_every_mac_is_found() {
        // TextEdit is in the list of every Spotlight that runs. Where it is switched off, as on some build machines, there is nobody to ask
        let Some(all) = ask("kMDItemFSName == \"TextEdit.app\"", None, false, 10).filter(|a| !a.is_empty()) else { return println!("Spotlight does not answer here") };
        assert!(all.iter().any(|f| f.path.ends_with("TextEdit.app") && f.folder && f.changed > 116_444_736_000_000_000), "{all:?}");
        assert!(ask("this is no question ==", None, false, 10).is_none_or(|a| a.is_empty()));
    }
}
