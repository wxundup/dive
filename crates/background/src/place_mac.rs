//! Paths on a Mac, with the functions of place_win.rs. The disk of a Mac takes capitals and small letters, and the ways to write an é, for the same.
use unicode_normalization::UnicodeNormalization;

pub const SEP: &str = "/";

/// Whether it leads to another computer. What is mounted looks like any other folder.
pub fn elsewhere(path: &str) -> bool { path.starts_with("//") && !path.starts_with("///") || dive_types::re!(r"(?i)^(?:smb|afp|nfs|ftps?|sftp|https?)://").is_match(path).unwrap_or(true) }
/// Why no job may use such a path, if so: files called by their number, and the second half of a file, which hide what they are.
pub fn odd(path: &str) -> Option<&'static str> {
    let low = path.to_lowercase();
    (low.contains("/.vol/") || low.contains("..namedfork") || low.contains("/.nofollow/") || low.contains("/.resolve/")).then_some("Such paths are not allowed. Name the file by its folder and name")
}
pub fn device(path: &str) -> bool { path == "/dev" || path.starts_with("/dev/") }
/// Both are true names, so they have the letters of the disk. A disk can be set up to tell capitals apart, and there `Own` is not `own`.
pub fn same_letters(path: &str, folder: &str) -> bool { path.nfc().collect::<String>().starts_with(&folder.trim_end_matches('/').nfc().collect::<String>()) }

/// (nothing, root, the rest)
pub fn splitroot(p: &str) -> (&str, &str, &str) {
    let rest = p.trim_start_matches('/');
    ("", if rest.len() < p.len() { "/" } else { "" }, rest)
}
pub fn isabs(p: &str) -> bool { p.starts_with('/') }
pub fn join(a: &str, b: &str) -> String {
    if isabs(b) || a.is_empty() { b.into() } else if a.ends_with('/') { format!("{a}{b}") } else { format!("{a}/{b}") }
}
/// (folder, name)
pub fn split(p: &str) -> (String, &str) {
    let i = p.rfind('/').map_or(0, |i| i + 1);
    let folder = p[..i].trim_end_matches('/');
    (if folder.is_empty() { p[..i].into() } else { folder.into() }, &p[i..])
}
pub fn basename(p: &str) -> &str { split(p).1 }
pub fn dirname(p: &str) -> String { split(p).0 }
/// The ending with its dot, or nothing.
pub fn ext(p: &str) -> &str {
    let body = basename(p).trim_start_matches('.');
    body.rfind('.').map_or("", |i| &body[i..])
}
pub fn normpath(p: &str) -> String {
    let (_, root, rest) = splitroot(p);
    let mut parts: Vec<&str> = vec![];
    for part in rest.split('/') {
        match part {
            "" | "." => {}
            ".." if parts.last().is_some_and(|l| *l != "..") => drop(parts.pop()),
            ".." if !root.is_empty() => {}
            part => parts.push(part),
        }
    }
    if root.is_empty() && parts.is_empty() { ".".into() } else { format!("{root}{}", parts.join("/")) }
}
/// As the disk compares names.
pub fn normcase(p: &str) -> String { if p.is_ascii() { p.to_ascii_lowercase() } else { p.nfd().collect::<String>().to_lowercase().nfc().collect() } }
fn env(name: &str) -> Option<String> { (!name.is_empty() && !name.contains(['=', '\0'])).then(|| std::env::var_os(name)).flatten().map(|v| v.to_string_lossy().into_owned()) }
pub fn expanduser(p: &str) -> String {
    let Some(rest) = p.strip_prefix('~') else { return p.into() };
    let (who, after) = rest.split_at(rest.find('/').unwrap_or(rest.len()));
    let Some(home) = std::env::home_dir().map(|h| h.to_string_lossy().trim_end_matches('/').to_string()) else { return p.into() };
    if who.is_empty() || who == basename(&home) { home + after } else { join(&dirname(&home), who) + after }
}
/// $var and ${var}. What is not known stays as it is.
pub fn expandvars(p: &str) -> String {
    let (mut out, mut rest) = (String::new(), p);
    while let Some(i) = rest.find('$') {
        out += &rest[..i];
        let after = &rest[i + 1..];
        let (name, next) = match after.strip_prefix('{').and_then(|a| a.split_once('}')) {
            Some((name, next)) => (name, next),
            None => after.split_at(after.find(|c: char| !(c.is_ascii_alphanumeric() || c == '_')).unwrap_or(after.len())),
        };
        out += &env(name).unwrap_or_else(|| rest[i..rest.len() - next.len()].into());
        rest = next;
    }
    out + rest
}

/// The one true name of a place, links followed, also for what does not exist yet. An error is the number of what went wrong.
pub fn realpath(path: &str) -> Result<String, i32> {
    if path.contains('\0') { return Ok(normpath(path)) }
    let here = || std::env::current_dir().map(|d| d.to_string_lossy().into_owned()).unwrap_or_default();
    let path = if isabs(path) { path.to_string() } else { join(&here(), path) };
    // `..` counts from where a link leads, so the parts are gone through one by one
    let (mut at, mut left, mut links) = ("/".to_string(), path.split('/').rev().map(String::from).collect::<Vec<_>>(), 0);
    while let Some(part) = left.pop() {
        match &*part {
            "" | "." => continue,
            ".." => { at = dirname(&at); continue }
            _ => {}
        }
        let next = join(&at, &part);
        match std::fs::symlink_metadata(&next) {
            Ok(m) if m.file_type().is_symlink() => {
                links += 1;
                if links > 40 { return Err(libc::ELOOP) }
                let to = std::fs::read_link(&next).map_err(|e| e.raw_os_error().unwrap_or(0))?.to_string_lossy().into_owned();
                if isabs(&to) { at = "/".into() }
                left.extend(to.split('/').rev().map(String::from));
            }
            _ => at = next,
        }
    }
    Ok(spelled(&at))
}
/// The letters as they stand on the disk, as far as the place exists, and without the second way to the same disk that macOS has.
fn spelled(path: &str) -> String {
    let (mut there, mut tail) = (path.to_string(), vec![]);
    let known = loop {
        if let Ok(p) = std::fs::canonicalize(&there) { break p.to_string_lossy().into_owned() }
        let (up, name) = split(&there);
        if name.is_empty() { break there }
        tail.push(name.to_string());
        there = up;
    };
    let whole = tail.iter().rev().fold(known, |a, b| join(&a, b));
    match whole.strip_prefix("/System/Volumes/Data").filter(|r| r.is_empty() || r.starts_with('/')) { Some("") => "/".into(), Some(r) => r.into(), None => whole }
}
/// Nothing is dropped from a name here.
pub fn full(path: &str) -> Option<String> { Some(path.into()) }
/// There are no short names here.
pub fn short(path: &str) -> String { path.into() }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn paths_as_a_mac_writes_them() {
        assert_eq!((normpath("/a/./b/../c//d/"), normpath("../x"), normpath("")), ("/a/c/d".into(), "../x".into(), ".".into()));
        assert_eq!((join("/a", "b"), join("/a/", "/c"), split("/a/b.txt"), split("/a")), ("/a/b".into(), "/c".into(), ("/a".into(), "b.txt"), ("/".into(), "a")));
        assert_eq!((ext("/a/.zshrc"), ext("/a/b.tar.gz")), ("", ".gz"));
        assert_eq!(normcase("/Users/Rene\u{301}"), normcase("/users/René"));
        assert!(expanduser("~/x").ends_with("/x") && isabs(&expanduser("~/x")) && !expanduser("~/x").contains('~'));
        assert_eq!(expandvars("/a/$NOT_THERE_X/${HOME}"), format!("/a/$NOT_THERE_X/{}", std::env::var("HOME").unwrap()));
        assert!(same_letters("/a/Rene\u{301}/x", "/a/René") && !same_letters("/a/OWN/x", "/a/own"), "a disk may tell capitals apart");
        assert!(elsewhere("//server/share") && elsewhere("smb://server/x") && !elsewhere("/Users"));
    }
    #[test]
    fn links_lead_to_the_real_place() {
        let top = std::env::temp_dir().join(format!("dive-links-{}", std::process::id()));
        std::fs::create_dir_all(top.join("Real/in")).unwrap();
        let real = realpath(&top.join("Real").to_string_lossy()).unwrap();
        for (link, to) in [("link", "Real"), ("gone", "Real/none.txt"), ("round", "round")] { std::os::unix::fs::symlink(top.join(to), top.join(link)).unwrap() }
        let of = |p: &str| realpath(&top.join(p).to_string_lossy());
        assert_eq!(of("link/in").unwrap(), format!("{real}/in"));
        assert_eq!(of("link/in/../new.txt").unwrap(), format!("{real}/new.txt"));
        assert_eq!(of("gone").unwrap(), format!("{real}/none.txt"), "also a link to what is not there yet");
        assert_eq!(of("real").unwrap(), real, "the letters are those of the disk");
        assert!(of("round").is_err());
        assert_eq!(realpath("/System/Volumes/Data/Users").unwrap(), "/Users");
        let _ = std::fs::remove_dir_all(top);
    }
}
