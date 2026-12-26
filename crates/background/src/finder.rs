//! Finds files by their name on the whole computer in a few seconds: first where people keep them, then everywhere else. Only names, sizes and dates, never what is in them.
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
use std::time::{Duration, Instant};

use dive_desk::everything::{self, SKIP};
use dive_types::{MAC, Map, Value};
use parking_lot::Mutex;

use crate::gate::closed_place;
use crate::place::HOME;

/// How long it looks, and how many it names.
const MOST: Duration = Duration::from_secs(6);
const NAMED: usize = 25;
const PICTURES: &str = "png jpg jpeg gif webp bmp heic tif tiff svg";
const KINDS: [(&str, &str); 7] = [
    ("picture image photo screenshot", PICTURES), ("video film movie recording", "mp4 mov mkv avi webm m4v wmv"), ("sound audio music song", "mp3 wav flac m4a ogg aac wma opus"),
    ("document text", "pdf doc docx odt rtf txt md pages"), ("sheet spreadsheet table", "xlsx xls xlsm ods csv tsv numbers"), ("slides presentation deck", "pptx ppt odp key"), ("archive", "zip 7z rar tar gz"),
];

struct Hit { path: PathBuf, folder: bool, size: u64, changed: u64, fits: usize }

/// The words of a name: "Q1-ad_Spend.csv" is q1, ad, spend and csv.
fn words(s: &str) -> Vec<String> {
    s.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(String::from).collect()
}
fn kinds(asked: &str) -> Vec<String> {
    words(asked).iter().flat_map(|k| {
        let one = k.trim_end_matches('s');
        KINDS.iter().find(|(names, _)| names.split(' ').any(|n| n.trim_end_matches('s') == one)).map_or(vec![k.clone()], |(_, ends)| ends.split(' ').map(String::from).collect())
    }).collect()
}
/// Tenths of a microsecond since 1601, as Windows counts.
fn ticks(at: std::io::Result<std::time::SystemTime>) -> u64 { at.ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| ((d.as_secs_f64() + 11_644_473_600.0) * 1e7) as u64) }
#[cfg(windows)]
fn local(ticks: u64) -> (i32, i32, i32, i32, i32) {
    use windows::Win32::{Foundation::{FILETIME, SYSTEMTIME}, System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime}};
    let (mut utc, mut t) = (SYSTEMTIME::default(), SYSTEMTIME::default());
    let at = FILETIME { dwLowDateTime: ticks as u32, dwHighDateTime: (ticks >> 32) as u32 };
    let _ = unsafe { FileTimeToSystemTime(&at, &mut utc).and_then(|()| SystemTimeToTzSpecificLocalTime(None, &utc, &mut t)) };
    (t.wYear.into(), t.wMonth.into(), t.wDay.into(), t.wHour.into(), t.wMinute.into())
}
#[cfg(not(windows))]
fn local(ticks: u64) -> (i32, i32, i32, i32, i32) {
    let mut t: libc::tm = unsafe { std::mem::zeroed() };
    unsafe { libc::localtime_r(&((ticks / 10_000_000) as i64 - 11_644_473_600), &mut t) };
    (t.tm_year + 1900, t.tm_mon + 1, t.tm_mday, t.tm_hour, t.tm_min)
}
fn date(ticks: u64) -> String {
    let (year, month, day, hour, minute) = local(ticks);
    format!("{year}-{month:02}-{day:02} {hour:02}:{minute:02}")
}
fn size(n: u64) -> String {
    match n { 0..1_000 => format!("{n} B"), 1_000..1_000_000 => format!("{} KB", n / 1000), 1_000_000..1_000_000_000 => format!("{:.1} MB", n as f64 / 1e6), _ => format!("{:.1} GB", n as f64 / 1e9) }
}

/// Answers the tool find_files.
pub fn find(args: &Map<String, Value>) -> String {
    let said = |k: &str| args.get(k).and_then(Value::as_str).unwrap_or("").trim().to_string();
    let (name, folder) = (said("name"), said("folder"));
    let (want, kinds, days, largest) = (words(&name), kinds(&said("kind")), args.get("days").and_then(Value::as_f64), said("sort") == "largest");
    if want.is_empty() && kinds.is_empty() && days.is_none() && !largest { return "Say something about it: words of its name, a kind, or how many days old it is at most".into() }
    let since = days.map(|d| ((dive_types::now() - d * 86400.0 + 11_644_473_600.0) * 1e7) as u64);
    let own = if folder.is_empty() { PathBuf::from(&*HOME) } else { PathBuf::from(&folder) };
    if !own.is_dir() { return format!("There is no folder {folder}") }
    let known = everywhere(&want, &kinds, (!folder.is_empty()).then_some(&*own), since, largest);
    let quick = known.is_some();
    let (mut hits, mut left) = known.map_or_else(|| walk(vec![own], &want, &kinds, since), |k| (k, 0));
    // what lies among their own files is what they mean. Only without it all drives are looked through
    let far = !quick && folder.is_empty() && !hits.iter().any(|h| h.fits == want.len());
    if far {
        let (more, rest) = walk(elsewhere(), &want, &kinds, since);
        hits.extend(more);
        left = rest;
    }
    let best = hits.iter().map(|h| h.fits).max().unwrap_or(0);
    let mut hits: Vec<&Hit> = hits.iter().filter(|h| h.fits == best && !(largest && h.folder)).collect();
    if largest { hits.sort_by_key(|h| std::cmp::Reverse(h.size)) } else { hits.sort_by_key(|h| std::cmp::Reverse(h.changed)) }
    let mut out = vec![match (hits.len(), best < want.len()) {
        (0, _) => "Nothing found with such a name".to_string(),
        (n, true) => format!("No name has all of these words. {n} have {best} of them:"),
        (n, _) if n > NAMED => format!("{n} found, the {} {NAMED}:", if largest { "largest" } else { "newest" }),
        (n, _) => format!("{n} found, {} first:", if largest { "largest" } else { "newest" }),
    }];
    out.extend(hits.iter().take(NAMED).map(|h| if h.folder { format!("{}{}  folder  {}", h.path.display(), std::path::MAIN_SEPARATOR, date(h.changed)) } else { format!("{}  {}  {}", h.path.display(), size(h.size), date(h.changed)) }));
    if folder.is_empty() && !far && !quick { out.push(format!("Only {} was looked through. For another drive name it as folder", *HOME)) }
    if left > 0 { out.push(format!("Not everything was looked at in {} seconds. Name a folder to look deeper there", MOST.as_secs())) }
    out.join("\n")
}
/// Where files can lie outside the folder of the user.
#[cfg(windows)]
fn elsewhere() -> Vec<PathBuf> {
    use windows::{Win32::Storage::FileSystem::GetDriveTypeW, core::HSTRING};
    ('A'..='Z').map(|c| PathBuf::from(format!("{c}:\\"))).filter(|d| unsafe { GetDriveTypeW(&HSTRING::from(d.as_os_str())) == 3 }).collect()
}
#[cfg(not(windows))]
fn elsewhere() -> Vec<PathBuf> {
    // the disk of the Mac itself stands under Volumes as a link
    let disks = std::fs::read_dir("/Volumes").into_iter().flatten().flatten().filter(|d| d.file_type().is_ok_and(|t| t.is_dir())).map(|d| d.path());
    [PathBuf::from("/Users/Shared"), PathBuf::from("/Applications")].into_iter().chain(disks).collect()
}

/// The same from the program Everything, where it runs, in hundredths of a second. None: nobody to ask, and then the folders are looked through.
fn everywhere(want: &[String], kinds: &[String], folder: Option<&Path>, since: Option<u64>, largest: bool) -> Option<Vec<Hit>> {
    if want.is_empty() && kinds.is_empty() && since.is_some() { return None } // what came lately can be old by its date of change, and that is all it knows
    if folder.is_some_and(|f| f.components().any(|c| { let c = c.as_os_str().to_string_lossy().to_lowercase(); c.starts_with('.') || SKIP.contains(&&*c) })) { return None }
    let most = if since.is_some() { 20_000 } else { 3000 };
    let known = [false, true].into_iter().take(if want.len() > 1 { 2 } else { 1 }).find_map(|any| {
        let found = everything::search(&everything::wording(want, kinds, folder, any), largest, most)?;
        let hits: Vec<Hit> = found.into_iter().filter_map(|f| {
            let fits = fits(want, &f.path.file_name()?.to_string_lossy(), &words(&f.path.parent()?.file_name().unwrap_or_default().to_string_lossy()))?;
            if f.folder && !(kinds.is_empty() && !want.is_empty()) || closed_place(&f.path.to_string_lossy()) { return None }
            if let Some(s) = since { let about = f.path.metadata().ok()?; if ticks(about.modified()).max(ticks(about.created())) < s { return None } }
            Some(Hit { path: f.path, folder: f.folder, size: f.size, changed: f.changed, fits })
        }).collect();
        (hits.iter().any(|h| any || h.fits == want.len())).then_some(hits)
    });
    // it may leave out a drive. Where it knows the folder, nothing found means that there is nothing
    known.or_else(|| everything::search(&everything::wording(&[], &[], Some(folder.unwrap_or(Path::new(&*HOME))), false), false, 1).filter(|f| !f.is_empty()).map(|_| vec![]))
}
/// How many of the words a name has. One of them has to stand in the name itself, the others may stand in the name of its folder: "Priya" in "From Priya\invoice.pdf"
fn fits(want: &[String], name: &str, near: &[String]) -> Option<usize> {
    let low = name.to_lowercase();
    if want.is_empty() { return Some(0) }
    if !want.iter().any(|w| low.contains(w.as_str())) { return None }
    Some(want.iter().filter(|w| low.contains(w.as_str()) || near.iter().any(|o| o.contains(w.as_str()))).count())
}

/// Folder by folder, the near ones first, on several threads. Says how many folders it did not get to.
fn walk(roots: Vec<PathBuf>, want: &[String], kinds: &[String], since: Option<u64>) -> (Vec<Hit>, usize) {
    let (begun, open, busy, hits) = (Instant::now(), Mutex::new(VecDeque::from(roots.clone())), AtomicUsize::new(0), Mutex::new(Vec::<Hit>::new()));
    let home = PathBuf::from(&*HOME);
    let look = |folder: &Path| {
        let near = words(&folder.file_name().unwrap_or_default().to_string_lossy());
        let (mut below, mut found) = (vec![], vec![]);
        for e in std::fs::read_dir(folder).into_iter().flatten().flatten() {
            let (Ok(kind), name) = (e.file_type(), e.file_name().to_string_lossy().into_owned()) else { continue };
            let low = name.to_lowercase();
            if kind.is_symlink() || low.starts_with('.') || low.starts_with('$') { continue }
            let path = e.path();
            // an app is one thing to them, and what the apps keep is nothing they look for
            let app = MAC && low.ends_with(".app");
            if MAC && low == "library" && folder == home { continue }
            if kind.is_dir() && !app {
                if SKIP.contains(&&*low) || path == home { continue }
                below.push(path.clone());
            }
            if kind.is_dir() && !app && !(kinds.is_empty() && !want.is_empty()) { continue }
            if !kinds.is_empty() && !path.extension().is_some_and(|x| kinds.iter().any(|k| x.eq_ignore_ascii_case(k))) { continue }
            let Some(fits) = fits(want, &name, &near) else { continue };
            let Ok(about) = e.metadata() else { continue };
            let changed = ticks(about.modified());
            if since.is_some_and(|s| changed.max(ticks(about.created())) < s) || closed_place(&path.to_string_lossy()) { continue }
            found.push(Hit { path, folder: kind.is_dir(), size: about.len(), changed, fits });
        }
        (below, found)
    };
    std::thread::scope(|s| {
        for _ in 0..8 {
            s.spawn(|| {
                while begun.elapsed() < MOST {
                    let next = { let mut open = open.lock(); let next = open.pop_front(); if next.is_some() { busy.fetch_add(1, SeqCst); } next };
                    let Some(folder) = next else {
                        if busy.load(SeqCst) == 0 { break }
                        std::thread::sleep(Duration::from_millis(1));
                        continue;
                    };
                    let (below, found) = look(&folder);
                    open.lock().extend(below);
                    if !found.is_empty() { hits.lock().extend(found) }
                    busy.fetch_sub(1, SeqCst);
                }
            });
        }
    });
    let left = open.lock().len();
    (hits.into_inner(), left)
}

/// Whether a script goes through everything on the PC, which takes minutes and which find_files does in seconds.
pub fn sweeps(script: &str) -> bool {
    if MAC {
        let whole = r#"(?:/|~/?|\$HOME/?|\$\{HOME\}/?|/Users/?|/Users/[^/\s;|&"']+/?|(?:~|\$HOME|/Users/[^/\s;|&"']+)/Library/?|/System/Volumes/Data/?)["']?(?=$|[\s;|&)])"#;
        return dive_types::Re::new(&format!(r#"(?:^|[;|&(\n]\s*)(?:find\s+["']?{whole}(?!.*-maxdepth\s+[0-3]\b)|(?:ls\s+-\w*R\w*|grep\s+-\w*[rR]\w*(?:\s+-\S+)*\s+\S+)\s+["']?{whole})"#)).is_ok_and(|r| r.is_match(script).unwrap_or(false));
    }
    let whole = dive_types::re!(r#"(?i)(?:^|[\s'"(,=])(?:[a-z]:\\?|[a-z]:\\Users(?:\\[^\\'"\s;|)]+)?\\?|(?:\$env:USERPROFILE|\$HOME|~|\$env:(?:LOCAL)?APPDATA|\$env:TEMP|[a-z]:\\Users\\[^\\'"\s;|)]+\\AppData(?:\\(?:Local|Roaming)(?:\\Temp)?)?)\\?)(?=$|[\s'"),;|])"#);
    dive_types::re!(r"(?i)\s-r(?:ec(?:u(?:r(?:se?)?)?)?)?\b|\bdir\b[^\n;|]*\s/s\b|\bwhere(?:\.exe)?\s+/r\b").is_match(script).unwrap_or(false) && !dive_types::re!(r"(?i)\s-depth\s+[0-3]\b").is_match(script).unwrap_or(false) && whole.is_match(script).unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use dive_types::json;

    #[test]
    fn finds_by_name_kind_and_age() {
        let folder = std::env::temp_dir().join(format!("dive-finder-{}", std::process::id()));
        for f in ["From Priya/Q1-ad_spend.csv", "From Priya/notes.txt", "old/spend report.pdf", "node_modules/ad spend.csv", "keys/passwords.csv"] {
            let p = folder.join(f);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, "x".repeat(f.len() * 100)).unwrap();
        }
        let ask = |v: Value| { let mut v = v; v["folder"] = folder.to_string_lossy().into(); find(v.as_object().unwrap()) };
        let one = ask(json!({"name": "priya ad spend"}));
        assert!(one.starts_with("1 found") && one.contains("Q1-ad_spend.csv"), "{one}");
        let part = ask(json!({"name": "spend budget"}));
        assert!(part.starts_with("No name has all of these words. 2 have 1 of them"), "{part}");
        assert!(ask(json!({"kind": "documents"})).starts_with("2 found"));
        let sheets = ask(json!({"kind": "spreadsheet", "days": 1}));
        assert!(sheets.starts_with("1 found") && !sheets.contains("passwords"), "{sheets}");
        assert!(ask(json!({"sort": "largest"})).contains("found, largest first"));
        assert!(ask(json!({"name": "zebra"})).starts_with("Nothing found"));
        let _ = std::fs::remove_dir_all(folder);
    }
    /// Says how long it takes and how much it found, not what.
    #[test]
    #[ignore = "looks through the folders of this PC"]
    fn how_long_it_takes() {
        for ask in [json!({"name": "invoice", "kind": "pdf"}), json!({"kind": "video", "days": 7}), json!({"sort": "largest"}), json!({"name": "zxqv nothing"})] {
            let begun = Instant::now();
            let got = find(ask.as_object().unwrap());
            println!("{:.2} s  {ask}  {}  {}", begun.elapsed().as_secs_f64(), got.lines().next().unwrap_or(""), got.contains("Not everything"));
        }
    }
    #[test]
    fn knows_a_sweep_of_the_whole_pc() {
        if MAC {
            for s in ["find ~ -name '*.mp4'", "find / -name x", "ls; find \"$HOME\" -type f", "find /Users/test -name x | head", "find ~/Library -name x", "ls -laR ~", "ls -R /Users", "grep -r budget ~/", "grep -rl -i budget /Users/test"] { assert!(sweeps(s), "{s}") }
            for s in ["find ~/Documents -name x", "find ~ -maxdepth 2 -name x", "ls -la ~", "ls -R ~/Documents", "grep -n x ~/a.txt", "grep -r budget ~/Documents", "find ~/Library/Fonts -name x", "cat /Users/test/a.txt"] { assert!(!sweeps(s), "{s}") }
            return;
        }
        for s in ["Get-ChildItem $env:USERPROFILE -Recurse -Filter *.mp4", "Get-ChildItem -Path 'C:\\Users\\Test' -Recurse -File", "gci C:\\ -r -Include x", "Get-ChildItem \"C:\\Users\\Test\\AppData\\Local\\Temp\" -Recurse", "dir C:\\ /s"] { assert!(sweeps(s), "{s}") }
        for s in ["Get-ChildItem 'C:\\Users\\Test\\Documents' -Recurse", "Get-ChildItem $env:USERPROFILE", "Get-ChildItem $env:USERPROFILE -Recurse -Depth 2", "Get-Content C:\\Users\\Test\\a.txt"] { assert!(!sweeps(s), "{s}") }
    }
}
