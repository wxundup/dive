//! Where a path really leads. The first half is Python's ntpath, function by function, because the rules were written and tried against it.
use std::collections::HashSet;

use windows::Win32::Foundation::{CloseHandle, HANDLE, LPARAM};
use windows::Win32::Globalization::{CSTR_EQUAL, CompareStringOrdinal, LCMAP_LOWERCASE, LCMapStringEx, NormalizationKC};
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::IO::DeviceIoControl;
use windows::core::PCWSTR;

use crate::gate::{HIDDEN, SECRET, Stop, no};
use crate::text::{Rule, letter, strip};

fn seps(c: char) -> bool {
    c == '\\' || c == '/'
}
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

/// (drive or share, root, the rest)
pub fn splitroot(p: &str) -> (&str, &str, &str) {
    let b = p.as_bytes();
    let sep = |i: usize| b.get(i).is_some_and(|&c| c == b'\\' || c == b'/');
    if sep(0) {
        if !sep(1) {
            return ("", &p[..1], &p[1..]);
        }
        let start = if p.get(..8).is_some_and(|h| h.replace('/', "\\").eq_ignore_ascii_case(r"\\?\UNC\")) { 8 } else { 2 };
        let next = |from: usize| (from..b.len()).find(|&i| sep(i));
        return match next(start).and_then(|i| next(i + 1)) {
            Some(i) => (&p[..i], &p[i..i + 1], &p[i + 1..]),
            None => (p, "", ""),
        };
    }
    let mut c = p.char_indices();
    match (c.next(), c.next()) {
        (Some(_), Some((i, ':'))) if sep(i + 1) => (&p[..i + 1], &p[i + 1..i + 2], &p[i + 2..]),
        (Some(_), Some((i, ':'))) => (&p[..i + 1], "", &p[i + 1..]),
        _ => ("", "", p),
    }
}
pub fn isabs(p: &str) -> bool {
    p.starts_with(seps) || {
        let mut c = p.chars().skip(1);
        c.next() == Some(':') && c.next().is_some_and(seps)
    }
}
pub fn join(a: &str, b: &str) -> String {
    let (mut drive, mut root, path) = splitroot(a);
    let mut path = path.to_string();
    let (bd, br, bp) = splitroot(b);
    if !br.is_empty() {
        if !bd.is_empty() || drive.is_empty() {
            drive = bd;
        }
        (root, path) = (br, bp.into());
    } else if !bd.is_empty() && bd != drive && bd.to_lowercase() != drive.to_lowercase() {
        (drive, root, path) = (bd, br, bp.into());
    } else {
        if !bd.is_empty() {
            drive = bd;
        }
        if !path.is_empty() && !path.ends_with(seps) {
            path.push('\\');
        }
        path += bp;
    }
    if !path.is_empty() && root.is_empty() && !drive.is_empty() && !drive.ends_with([':', '\\', '/']) { format!("{drive}\\{path}") } else { format!("{drive}{root}{path}") }
}
/// (folder, name)
pub fn split(p: &str) -> (String, &str) {
    let (d, r, p) = splitroot(p);
    let i = p.rfind(seps).map_or(0, |i| i + 1);
    (format!("{d}{r}{}", p[..i].trim_end_matches(seps)), &p[i..])
}
pub fn basename(p: &str) -> &str {
    split(p).1
}
pub fn dirname(p: &str) -> String {
    split(p).0
}
/// The ending with its dot, or nothing.
pub fn ext(p: &str) -> &str {
    let name = &p[p.rfind(seps).map_or(0, |i| i + 1)..];
    let body = name.trim_start_matches('.');
    body.rfind('.').map_or("", |i| &body[i..])
}
pub fn normpath(p: &str) -> String {
    let p = p.replace('/', "\\");
    let (d, r, rest) = splitroot(&p);
    let mut comps: Vec<&str> = vec![];
    for c in rest.split('\\') {
        match c {
            "" | "." => {}
            ".." if comps.last().is_some_and(|l| *l != "..") => drop(comps.pop()),
            ".." if !r.is_empty() => {}
            c => comps.push(c),
        }
    }
    if d.is_empty() && r.is_empty() && comps.is_empty() { ".".into() } else { format!("{d}{r}{}", comps.join("\\")) }
}
/// Lower case as Windows sees it, with one kind of slash.
pub fn normcase(p: &str) -> String {
    let p = p.replace('/', "\\");
    if p.is_ascii() {
        return p.to_ascii_lowercase();
    }
    let from: Vec<u16> = p.encode_utf16().collect();
    let mut to = vec![0u16; from.len()];
    let n = unsafe { LCMapStringEx(windows::core::w!(""), LCMAP_LOWERCASE, &from, Some(&mut to), None, None, LPARAM(0)) };
    if n > 0 { String::from_utf16_lossy(&to[..n as usize]) } else { p.to_lowercase() }
}
fn env(name: &str) -> Option<String> {
    (!name.is_empty() && !name.contains(['=', '\0'])).then(|| std::env::var_os(name)).flatten().map(|v| v.to_string_lossy().into_owned())
}
pub fn expanduser(p: &str) -> String {
    if !p.starts_with('~') {
        return p.into();
    }
    let i = p.find(seps).unwrap_or(p.len());
    let mut home = match (env("USERPROFILE"), env("HOMEPATH")) {
        (Some(h), _) => h,
        (None, Some(h)) => join(&env("HOMEDRIVE").unwrap_or_default(), &h),
        _ => return p.into(),
    };
    let (who, me) = (&p[1..i], env("USERNAME"));
    if i != 1 && Some(who) != me.as_deref() {
        if me.as_deref() != Some(basename(&home)) {
            return p.into();
        }
        home = join(&dirname(&home), who);
    }
    home + &p[i..]
}
/// $var, ${var} and %var%. What is not known stays as it is, and nothing is filled in between single quotes.
pub fn expandvars(p: &str) -> String {
    if !p.contains(['$', '%']) {
        return p.into();
    }
    let (mut out, mut rest) = (String::new(), p);
    while let Some(c) = rest.chars().next() {
        let after = &rest[c.len_utf8()..];
        rest = match c {
            '\'' => {
                let end = after.find('\'').map_or(after.len(), |i| i + 1);
                out.push(c);
                out += &after[..end];
                &after[end..]
            }
            '%' | '$' if after.starts_with(c) => {
                out.push(c);
                &after[1..]
            }
            '%' => match after.find('%') {
                Some(i) => {
                    out += &env(&after[..i]).unwrap_or_else(|| format!("%{}%", &after[..i]));
                    &after[i + 1..]
                }
                None => {
                    out.push(c);
                    out += after;
                    ""
                }
            },
            '$' if after.starts_with('{') => match after.find('}') {
                Some(i) => {
                    out += &env(&after[1..i]).unwrap_or_else(|| format!("${{{}}}", &after[1..i]));
                    &after[i + 1..]
                }
                None => {
                    out.push(c);
                    out += after;
                    ""
                }
            },
            '$' => {
                let i = after.find(|c: char| !(c.is_ascii_alphanumeric() || c == '_' || c == '-')).unwrap_or(after.len());
                out += &env(&after[..i]).unwrap_or_else(|| format!("${}", &after[..i]));
                &after[i..]
            }
            c => {
                out.push(c);
                after
            }
        };
    }
    out
}

/// Why Windows did not say: its error number. 0 stands for a path with a zero character in it, which Windows never gets to see.
type Told<T> = std::result::Result<T, u32>;

struct Open(HANDLE);
impl Drop for Open {
    fn drop(&mut self) {
        let _ = unsafe { CloseHandle(self.0) };
    }
}
fn open(path: &str, flags: FILE_FLAGS_AND_ATTRIBUTES) -> Told<Open> {
    if path.contains('\0') {
        return Err(0);
    }
    // Windows stops at 260 characters unless it is told not to. A link behind a very long path must not stay unseen
    let long = if path.encode_utf16().count() > 240 && !path.starts_with(r"\\") { full(path).map(|p| format!(r"\\?\{p}")) } else { None };
    let w = wide(long.as_deref().unwrap_or(path));
    unsafe { CreateFileW(PCWSTR(w.as_ptr()), 0, FILE_SHARE_MODE(0), None, OPEN_EXISTING, FILE_FLAG_BACKUP_SEMANTICS | flags, None) }.map(Open).map_err(|e| (e.code().0 & 0xffff) as u32)
}
fn finalpath(path: &str) -> Told<String> {
    let h = open(path, FILE_FLAGS_AND_ATTRIBUTES(0))?;
    let mut buf = vec![0u16; 600];
    loop {
        let n = unsafe { GetFinalPathNameByHandleW(h.0, &mut buf, GETFINALPATHNAMEBYHANDLE_FLAGS(0)) } as usize;
        match n {
            0 => return Err((windows::core::Error::from_thread().code().0 & 0xffff) as u32),
            n if n < buf.len() => return Ok(String::from_utf16_lossy(&buf[..n])),
            n => buf.resize(n + 1, 0),
        }
    }
}
/// (where a link says it leads, whether it is a symbolic link)
fn readlink(path: &str) -> Told<(String, bool)> {
    const GET_REPARSE_POINT: u32 = 0x900a8;
    const NOT_A_LINK: u32 = 4390;
    let h = open(path, FILE_FLAG_OPEN_REPARSE_POINT)?;
    let mut b = vec![0u8; 16 * 1024];
    let mut n = 0;
    unsafe { DeviceIoControl(h.0, GET_REPARSE_POINT, None, 0, Some(b.as_mut_ptr().cast()), b.len() as u32, Some(&mut n), None) }.map_err(|e| (e.code().0 & 0xffff) as u32)?;
    let u16at = |i: usize| u16::from_le_bytes([b[i], b[i + 1]]) as usize;
    let symlink = match u32::from_le_bytes([b[0], b[1], b[2], b[3]]) {
        0xa000000c => true,
        0xa0000003 => false,
        _ => return Err(NOT_A_LINK),
    };
    let from = (if symlink { 20 } else { 16 }) + u16at(8);
    let name: Vec<u16> = b.get(from..from + u16at(10)).ok_or(NOT_A_LINK)?.chunks(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
    let name = String::from_utf16_lossy(&name);
    Ok((name.strip_prefix(r"\??\").map_or(name.clone(), |r| format!(r"\\?\{r}")), symlink))
}
fn readlink_deep(path: &str) -> Told<String> {
    let (mut path, mut seen) = (path.to_string(), HashSet::new());
    while seen.insert(normcase(&path)) {
        match readlink(&path) {
            Ok((to, _)) if isabs(&to) => path = to,
            Ok((to, true)) => path = normpath(&join(&dirname(&path), &to)),
            Ok(_) => break,
            Err(0 | 1 | 2 | 3 | 5 | 21 | 32 | 50 | 67 | 87 | 4390 | 4392 | 4393) => break,
            Err(e) => return Err(e),
        }
    }
    Ok(path)
}
/// As much of the way as exists, and the rest as it was written.
fn finalpath_nonstrict(path: &str) -> Told<String> {
    let (mut path, mut tail) = (path.to_string(), String::new());
    let with = |p: String, tail: &str| if tail.is_empty() { p } else { join(&p, tail) };
    while !path.is_empty() {
        match finalpath(&path) {
            Ok(p) => return Ok(with(p, &tail)),
            Err(1 | 2 | 3 | 5 | 21 | 32 | 50 | 53 | 65 | 67 | 87 | 123 | 161 | 1920 | 1921) => {}
            Err(e) => return Err(e),
        }
        if let Ok(p) = readlink_deep(&path)
            && p != path
        {
            return Ok(with(p, &tail));
        }
        let (up, name) = split(&path);
        if !up.is_empty() && name.is_empty() {
            return Ok(up + &tail);
        }
        tail = if tail.is_empty() { name.into() } else { join(name, &tail) };
        path = up;
    }
    Ok(tail)
}
/// os.path.realpath(): the one true name of a place, links followed and short names spelled out, also for what does not exist yet.
pub fn realpath(path: &str) -> Told<String> {
    const PREFIX: &str = r"\\?\";
    let mut path = normpath(path);
    if path.eq_ignore_ascii_case("nul") {
        return Ok(r"\\.\NUL".into());
    }
    let had = path.starts_with(PREFIX);
    if !had && !isabs(&path) {
        path = join(&std::env::current_dir().map(|d| d.to_string_lossy().into_owned()).unwrap_or_default(), &path);
    }
    let mut first = 0;
    path = match finalpath(&path) {
        Ok(p) => p,
        Err(0) => normpath(&path),
        Err(e) => {
            first = e;
            finalpath_nonstrict(&path)?
        }
    };
    if !had && let Some(rest) = path.strip_prefix(PREFIX) {
        let short = rest.strip_prefix(r"UNC\").map_or(rest.to_string(), |r| format!(r"\\{r}"));
        match finalpath(&short) {
            Ok(p) if p == path => path = short,
            Err(e) if e == first && e != 0 => path = short,
            _ => {}
        }
    }
    Ok(path)
}
/// GetFullPathName: what Windows makes of a path before it opens it. Dots and spaces at the end go, and names of devices come out.
fn full(path: &str) -> Option<String> {
    let w = (!path.contains('\0')).then(|| wide(path))?;
    let mut buf = vec![0u16; w.len() + 300];
    loop {
        match unsafe { GetFullPathNameW(PCWSTR(w.as_ptr()), Some(&mut buf), None) } as usize {
            0 => return None,
            n if n < buf.len() => return Some(String::from_utf16_lossy(&buf[..n])),
            n => buf.resize(n + 1, 0),
        }
    }
}
/// The 8.3 name, for tests.
pub fn short(path: &str) -> String {
    let (w, mut buf) = (wide(path), vec![0u16; 1000]);
    match unsafe { GetShortPathNameW(PCWSTR(w.as_ptr()), Some(&mut buf)) } as usize {
        n if n > 0 && n < buf.len() => String::from_utf16_lossy(&buf[..n]),
        _ => path.into(),
    }
}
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
    let plain = path.replace('/', "\\");
    if plain.starts_with(r"\\") || plain.starts_with(r"\??\") {
        return Err(Stop::ask("It wants to reach a file on another computer", &path));
    }
    if splitroot(&path).2.contains(':') {
        return no("Paths with a second colon are not allowed");
    }
    let full_ = real(&join(cwd, &path))?;
    if SECRET.hit(&path) || SECRET.hit(&full_) {
        return no(HIDDEN);
    }
    if path.contains('\0') {
        return no("That is not a path");
    }
    let mut also = vec![];
    for other in [told.to_string(), expanduser(told), expandvars(told)] {
        if other != path {
            if splitroot(&other).2.contains(':') {
                return no("Paths with a second colon are not allowed");
            }
            also.push(real(&join(cwd, &other))?);
        }
    }
    for i in 0..=also.len() {
        let p = if i == 0 { &full_ } else { &also[i - 1] };
        if let Some(q) = full(p).filter(|q| normcase(q) != normcase(p)) {
            if q.starts_with(r"\\.\") {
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
    a == b || a.starts_with(&(b.trim_end_matches('\\').to_string() + "\\"))
}
/// The same where a yes opens something. A disk tells a few letters apart that lower case does not, such as the Kelvin sign and K.
fn within(path: &str, folder: &str) -> bool {
    inside(path, folder) && {
        let b: Vec<u16> = realpath(folder).unwrap_or_else(|_| folder.into()).trim_end_matches('\\').encode_utf16().collect();
        let a: Vec<u16> = path.replace('/', "\\").encode_utf16().take(b.len()).collect();
        a.len() == b.len() && unsafe { CompareStringOrdinal(&a, &b, true) } == CSTR_EQUAL
    }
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
    let name = Some(basename(path.trim_end_matches('\\'))).filter(|n| !n.is_empty()).unwrap_or(path);
    let folder = dirname(path);
    match basename(&folder) {
        "" => format!("“{name}”"),
        f => format!("“{name}” in {f}"),
    }
}

/// How a browser reads a name of a computer: look-alike digits and dots become plain ones, and characters nobody sees go.
pub(crate) fn plain_host(host: &str) -> String {
    let unseen = |c: char| matches!(c, '\u{ad}' | '\u{34f}' | '\u{180b}'..='\u{180f}' | '\u{200b}'..='\u{200d}' | '\u{2060}'..='\u{2064}' | '\u{fe00}'..='\u{fe0f}' | '\u{feff}');
    crate::text::normal(host, NormalizationKC).chars().filter(|c| !unseen(*c)).map(|c| if c == '。' { '.' } else { c }).collect::<String>().to_lowercase()
}
pub(crate) fn there(path: &str) -> bool {
    exists(path)
}
