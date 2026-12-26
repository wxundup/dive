//! Paths on Windows. The first half is Python's ntpath, function by function, because the rules were written and tried against it.
use std::collections::HashSet;

use windows::Win32::Foundation::{CloseHandle, HANDLE, LPARAM};
use windows::Win32::Globalization::{CSTR_EQUAL, CompareStringOrdinal, LCMAP_LOWERCASE, LCMapStringEx};
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::IO::DeviceIoControl;
use windows::core::PCWSTR;

pub const SEP: &str = "\\";

/// Whether it leads to another computer.
pub fn elsewhere(path: &str) -> bool {
    let plain = path.replace('/', "\\");
    plain.starts_with(r"\\") || plain.starts_with(r"\??\")
}
/// Why no job may use such a path, if so.
pub fn odd(path: &str) -> Option<&'static str> { splitroot(path).2.contains(':').then_some("Paths with a second colon are not allowed") }
pub fn device(path: &str) -> bool { path.starts_with(r"\\.\") }
/// Whether the path begins with the letters of that folder as the disk compares them.
pub fn same_letters(path: &str, folder: &str) -> bool {
    let b: Vec<u16> = folder.trim_end_matches('\\').encode_utf16().collect();
    let a: Vec<u16> = path.replace('/', "\\").encode_utf16().take(b.len()).collect();
    a.len() == b.len() && unsafe { CompareStringOrdinal(&a, &b, true) } == CSTR_EQUAL
}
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
pub fn full(path: &str) -> Option<String> {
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
