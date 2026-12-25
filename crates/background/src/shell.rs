//! What a job may run in zsh, the shell of a Mac. A script runs unasked only when it is a row of plain commands that look at things, or write into the job's own folders.
//! Everything zsh would work out by itself, such as variables, substitutions and blocks, is asked: what is not read here is never taken for harmless.
use dive_types::{Value, py};

use crate::gate::{HIDDEN, REFUSED, SCRIPT_FILES, SECRET, SHOWN, Stop, aimed, no, read_text};
use crate::place::{HOME, Places, isdir, place};
use crate::text::{squeeze, strip, told, told_or};

rules! {
    KEYS = r"(?im)\bsecurity\s+(?:find|dump|export|unlock|show|list|default|login|cms|import|add)|seckeychain|secitem|\bpbpaste\b|\.keychain|\bprintenv\b|(?:^|[;&|(]\s*)(?:env|set|export|typeset|declare)\s*(?:$|[;|&])|the clipboard|tcc\.db";
    HANDS = r"(?im)\bosascript\b|\bcliclick\b|\bafplay\b|\bscreencapture\b|\bpbcopy\b|\bcaffeinate\b|cgevent|system events|\bautomator\b|\bshortcuts\s+run\b|(?:^|[;&|(]\s*)say\s";
    OPENS = r"(?im)(?:^|[;&|(]\s*)(?:/usr/bin/)?open\s";
    A_FILE = SCRIPT_FILES;
}
const DOES: [(&str, &str); 9] = [
    (r"(?i)\b(?:rm|rmdir|unlink|srm|trash|tobin)\b|\s-delete\b|os\.remove|shutil\.rmtree|\.unlink\(", "delete something"),
    (r"(?i)\b(?:brew|port|pip3?|npm|pnpm|yarn|gem|cargo|softwareupdate|installer|mas)\b", "install or remove software"),
    (r"(?i)\b(?:mail|sendmail|scp|rsync)\b|\bcurl\b[^;|\n]*\s(?:-d|-F|-T|--data\S*|--form\S*|--upload-file|-X\s*(?:post|put|patch|delete))|\bgit\s+push|smtplib", "send something out"),
    (r"(?i)\b(?:curl|wget|ssh|sftp|ftp|nc|telnet)\b|\bgit\s+(?:clone|pull|fetch)|urllib|requests\.", "get something from the internet"),
    (r"(?i)\b(?:kill|killall|pkill)\b", "end a program"),
    (r"(?i)\b(?:shutdown|reboot|halt)\b|pmset\s+sleepnow", "shut down or restart the Mac"),
    (r"(?i)\bdefaults\s+(?:write|delete)|\b(?:systemsetup|networksetup|scutil|launchctl|pmset|chsh|dscl|nvram|tmutil|chmod|chown|chflags|xattr)\b", "change a setting"),
    (r"(?i)\b(?:mv|rename)\b", "move or rename files"),
    (r"(?i)\b(?:cp|tee|dd|ditto|touch|mkdir|ln)\b|>|write_text|open\([^)]*['\x22][wa]", "write files outside its own folder"),
];

/// An error unless the script is proven harmless.
pub(crate) fn shell(given: &Value, cwd: &str, folders: &mut Places) -> Result<(), Stop> {
    let script = told(given, "command");
    // a script file is part of what runs, so it is read, judged and shown too
    let (mut files, mut unseen): (Vec<(String, String)>, Vec<String>) = (vec![], vec![]);
    for m in A_FILE.all(&script) {
        let name = m[1..].iter().flatten().next().copied().unwrap_or_default();
        let path = match place(name, cwd) { Err(Stop::Broke(_)) => continue, p => p?.full };
        if !std::path::Path::new(&path).is_file() || files.iter().any(|f| f.0 == path) || unseen.contains(&path) { continue }
        match (files.len() < 3).then(|| read_text(&path, SHOWN)).flatten() {
            Some((text, more)) => {
                files.push((path.clone(), text));
                if more { unseen.push(format!("{path}, after the first {SHOWN} characters")) }
            }
            None => unseen.push(path),
        }
    }
    let whole = std::iter::once(script.as_str()).chain(files.iter().map(|f| f.1.as_str())).collect::<Vec<_>>().join("\n");
    let clear: String = whole.replace("\\\n", "").chars().filter(|c| !matches!(c, '"' | '\'' | '\\')).collect(); // `s"e"curity` is security to zsh
    if let Some(bad) = REFUSED.find(&whole).or_else(|| REFUSED.find(&clear)) { return no(format!("Dive does not run scripts with {}. Find a plain way without it", py::repr(strip(bad)))) }
    if [&whole, &clear].iter().any(|t| SECRET.hit(t) || KEYS.hit(t)) { return no(HIDDEN) }
    if let Some(bad) = HANDS.find(&whole).or_else(|| HANDS.find(&clear)) {
        return no(format!("{} would disturb the user. The shell has no mouse, keyboard, focus, window or sound here. Use the web tools for pages", py::repr(strip(bad))));
    }
    if OPENS.hit(&whole) || OPENS.hit(&clear) { return no("That would come up in front of the user. Open it in your own browser instead: web go for a page, a picture or a drawing. What the user should see, name in your final answer") }
    let kept = folders.all.len();
    let why = match judge(&script, cwd, folders) {
        Ok(()) => return Ok(()),
        Err(Way::Stop(Stop::Ask { .. })) => "it reaches another computer".into(),
        Err(Way::Stop(s)) => return Err(s),
        Err(Way::Doubt(why)) => why,
    };
    folders.all.truncate(kept); // a script that does not run as it is leaves no place open
    let does = DOES.iter().find(|d| crate::text::Rule::new(d.0).hit(&whole)).map(|d| d.1);
    let about = squeeze(&told_or(given, "description"));
    let about = Some(py::head(&about, 140)).filter(|a| !a.is_empty()).map_or(String::new(), |a| format!(": {a}"));
    let reason = does.map_or_else(|| format!("It wants to run a script, and {why}{about}"), |d| format!("It wants to {d}{about}"));
    let code = script + &files.iter().map(|(p, t)| format!("\n\n# {p}\n{t}")).collect::<String>() + &unseen.iter().map(|p| format!("\n\n# Not shown here: {p}")).collect::<String>();
    Err(Stop::ask(&reason, &code))
}

// --- reading ---------------------------------------------------------------------
#[derive(Debug, Clone, Default, PartialEq)]
struct Word {
    text: String,
    /// zsh puts the names of files in its place
    wild: bool,
    quoted: bool,
}
#[derive(Debug, Default, PartialEq)]
struct Run { words: Vec<Word>, to: Vec<Word> }

/// The commands of a script, one after the other. None when there is more in it than plain commands.
fn read(script: &str) -> Option<Vec<Run>> {
    let c: Vec<char> = script.replace("\r\n", "\n").chars().collect();
    let (mut all, mut run, mut word, mut i) = (vec![], Run::default(), None::<Word>, 0);
    let mut to = false; // the next word is where the output goes
    let at = |i: usize| c.get(i).copied().unwrap_or('\n');
    /// Puts the word where it belongs.
    fn over(word: &mut Option<Word>, run: &mut Run, to: &mut bool) {
        if let Some(w) = word.take() { if std::mem::take(to) { run.to.push(w) } else { run.words.push(w) } }
    }
    while i < c.len() {
        let x = c[i];
        i += 1;
        match x {
            ' ' | '\t' => over(&mut word, &mut run, &mut to),
            '\n' | ';' | '|' | '&' => {
                over(&mut word, &mut run, &mut to);
                if to { return None }
                match (x, at(i)) {
                    ('|', '|') | ('&', '&') if i < c.len() => i += 1,
                    ('|', '&') | ('&', _) | (';', ';') => return None,
                    _ => {}
                }
                all.push(std::mem::take(&mut run));
            }
            '\'' => {
                let end = i + c[i..].iter().position(|x| *x == '\'')?;
                let w = word.get_or_insert_default();
                if w.text.is_empty() && at(i) == '~' { return None } // a file really called ~
                w.text.extend(&c[i..end]);
                w.quoted = true;
                i = end + 1;
            }
            '"' => {
                let w = word.get_or_insert_default();
                if w.text.is_empty() && at(i) == '~' { return None }
                w.quoted = true;
                loop {
                    let x = *c.get(i)?;
                    i += 1;
                    match x {
                        '"' => break,
                        '`' => return None,
                        '$' => i = home(&c, i, w)?,
                        '\\' if matches!(at(i), '"' | '\\' | '$' | '`') => { w.text.push(at(i)); i += 1 }
                        '\\' if at(i) == '\n' => i += 1,
                        x => w.text.push(x),
                    }
                }
            }
            '\\' if at(i) == '\n' => i += 1,
            '\\' => {
                let w = word.get_or_insert_default();
                if w.text.is_empty() && at(i) == '~' { return None }
                w.text.push(at(i));
                i += 1;
            }
            '$' => i = home(&c, i, word.get_or_insert_default())?,
            '>' => {
                let number = word.as_ref().is_some_and(|w| !w.quoted && matches!(&*w.text, "1" | "2"));
                if number { word = None } else { over(&mut word, &mut run, &mut to) }
                if to { return None }
                if at(i) == '&' { // 2>&1
                    if !number || !matches!(at(i + 1), '1' | '2') || !at(i + 2).is_whitespace() && !matches!(at(i + 2), ';' | '|') { return None }
                    i += 2;
                    continue;
                }
                if at(i) == '>' { i += 1 }
                if matches!(at(i), '>' | '|' | '!' | '(') { return None }
                to = true;
            }
            '#' if word.is_none() => {
                if !run.words.is_empty() { return None }
                let end = i + c[i..].iter().position(|x| *x == '\n').unwrap_or(c.len() - i);
                if c[i..end].iter().any(|x| matches!(x, ';' | '|' | '&' | '>' | '<' | '`' | '$' | '(')) { return None }
                i = end;
            }
            '*' | '?' => { let w = word.get_or_insert_default(); w.text.push(x); w.wild = true }
            '=' if word.is_none() => return None, // =ls is where ls lies
            '`' | '(' | ')' | '{' | '}' | '<' | '!' | '^' | '[' | ']' => return None,
            x if x.is_control() => return None,
            x => word.get_or_insert_default().text.push(x),
        }
    }
    over(&mut word, &mut run, &mut to);
    if to { return None }
    all.push(run);
    all.retain(|r| !r.words.is_empty() || !r.to.is_empty());
    // a variable that is set, or output without a command
    all.iter().all(|r| r.words.first().is_some_and(|w| !w.text.contains('=') && !w.wild)).then_some(all)
}
/// $HOME is the one variable that is known. i: right after the $. Returns where it goes on.
fn home(c: &[char], i: usize, w: &mut Word) -> Option<usize> {
    let rest: String = c[i..].iter().take(7).collect();
    let next = if rest.starts_with("{HOME}") { 6 } else if rest.starts_with("HOME") && !rest[4..].starts_with(|c: char| c.is_alphanumeric() || matches!(c, '_' | '[' | ':')) { 4 } else { return None };
    w.text += &HOME;
    Some(i + next)
}

// --- judging ---------------------------------------------------------------------
enum Way {
    /// Not proven harmless, for this reason. It is asked.
    Doubt(String),
    Stop(Stop),
}
impl From<Stop> for Way { fn from(s: Stop) -> Self { Way::Stop(s) } }
fn doubt<T>(why: impl Into<String>) -> Result<T, Way> { Err(Way::Doubt(why.into())) }

/// What the words after a command and its switches are.
#[derive(Clone, Copy, PartialEq)]
enum Rest { Nothing, Text, /// names of files, of which only the name, size or date comes out
    Names, /// files whose content comes out
    Files, /// a pattern, and then files
    Pattern }
/// (name, switches of one letter, those of them that take a value, what follows)
const LOOKS: [(&str, &str, &str, Rest); 38] = [
    ("ls", "1aAlhtrSsFGRdpT@eOnUuic", "", Rest::Names), ("cat", "nbestuv", "", Rest::Files), ("head", "qnc", "nc", Rest::Files), ("tail", "qrnc", "nc", Rest::Files), ("wc", "lwcmL", "", Rest::Files), ("nl", "b", "b", Rest::Files),
    ("stat", "fxLnqrst", "ft", Rest::Names), ("file", "bhIiLk", "", Rest::Names), ("du", "hsckmgadxHL", "d", Rest::Names), ("df", "hHkmgilP", "", Rest::Names), ("md5", "qr", "", Rest::Files), ("shasum", "a", "a", Rest::Files), ("cksum", "", "", Rest::Files),
    ("diff", "uqbBwiyU", "U", Rest::Files), ("cmp", "ls", "", Rest::Files), ("comm", "123i", "", Rest::Files), ("cut", "dfcbsn", "dfcb", Rest::Files), ("sort", "nrufkthgVsbdcM", "kt", Rest::Files), ("uniq", "cdui", "", Rest::Files), ("column", "tsc", "sc", Rest::Files),
    ("rev", "", "", Rest::Files), ("paste", "ds", "d", Rest::Files), ("fold", "ws", "w", Rest::Files), ("grep", "invclLoqEFhHwxsmABCe", "mABCe", Rest::Pattern), ("egrep", "invclLoqhHwxsmABCe", "mABCe", Rest::Pattern), ("fgrep", "invclLoqhHwxsmABCe", "mABCe", Rest::Pattern),
    ("tr", "cdsCu", "", Rest::Text), ("echo", "neE", "", Rest::Text), ("printf", "", "", Rest::Text), ("basename", "as", "s", Rest::Text), ("dirname", "", "", Rest::Text), ("which", "a", "", Rest::Text), ("sleep", "", "", Rest::Text), ("seq", "wfs", "fs", Rest::Text), ("bc", "lq", "", Rest::Nothing),
    ("pwd", "PL", "", Rest::Nothing), ("uname", "amnrsvp", "", Rest::Nothing), ("uptime", "", "", Rest::Nothing),
];
const TOO_MANY: &str = "Use Read for a file and Grep to search many files. In the shell, name each file with its full literal path";

fn judge(script: &str, cwd: &str, folders: &mut Places) -> Result<(), Way> {
    let Some(runs) = read(script) else { return doubt("it is more than a few plain commands") };
    for r in &runs {
        command(r, cwd, folders)?;
        for to in &r.to { if to.text != "/dev/null" { ours(to, cwd, folders)? } }
    }
    Ok(())
}
/// A file or folder it looks at.
fn seen(w: &Word, cwd: &str, inside: bool) -> Result<(), Way> {
    if w.text == "-" { return Ok(()) }
    if w.wild {
        if aimed(&w.text) { return Err(Way::Stop(Stop::No(HIDDEN.into()))) }
        return if inside { Err(Way::Stop(Stop::No(TOO_MANY.into()))) } else { doubt("it uses a pattern for the names of files") };
    }
    place(&w.text, cwd)?;
    Ok(())
}
/// A place it writes to.
fn ours(w: &Word, cwd: &str, folders: &mut Places) -> Result<(), Way> {
    if w.wild || w.text.is_empty() { return doubt("it is not plain where it writes") }
    let p = place(&w.text, cwd)?;
    if folders.strange(&p).is_some() { doubt("it writes outside its own folder") } else { Ok(()) }
}
/// Takes the switches apart: what is left are the words after them. None: a switch nobody knows here.
fn switches<'a>(words: &'a [Word], known: &str, valued: &str) -> Option<(Vec<char>, Vec<&'a Word>)> {
    let (mut had, mut rest, mut i) = (vec![], vec![], 0);
    while let Some(w) = words.get(i) {
        i += 1;
        let Some(letters) = w.text.strip_prefix('-').filter(|l| !l.is_empty()) else { rest.push(w); continue };
        if w.wild || letters.starts_with('-') { return None }
        if letters.bytes().all(|b| b.is_ascii_digit()) && known.contains('n') && valued.contains('n') { continue } // head -20
        for (k, c) in letters.char_indices() {
            if !known.contains(c) { return None }
            had.push(c);
            if valued.contains(c) {
                if k + c.len_utf8() == letters.len() { i += 1; words.get(i - 1)?; }
                break;
            }
        }
    }
    Some((had, rest))
}
fn command(r: &Run, cwd: &str, folders: &mut Places) -> Result<(), Way> {
    let (name, words) = (&*r.words[0].text, &r.words[1..]);
    let name = name.strip_prefix("/usr/bin/").or(name.strip_prefix("/bin/")).unwrap_or(name);
    let strange = || doubt(format!("it uses {name} in a way that is not known to be harmless"));
    if let Some((_, known, valued, rest)) = LOOKS.iter().find(|l| l.0 == name) {
        if matches!(name, "grep" | "egrep" | "fgrep") && words.iter().any(|w| dive_types::re!(r"^-\w*[rR]|^--(?:dereference-)?recursive").is_match(&w.text).unwrap_or(true)) { return Err(Way::Stop(Stop::No(TOO_MANY.into()))) }
        // echo takes what it does not know for a word of the text
        let Some((had, mut left)) = switches(words, known, valued).or_else(|| matches!(name, "echo" | "printf").then(|| (vec![], words.iter().collect()))) else { return strange() };
        if name == "uniq" && left.len() > 1 || *rest == Rest::Nothing && !left.is_empty() { return strange() }
        match rest {
            Rest::Nothing => {}
            Rest::Text => if left.iter().any(|w| w.wild) { return doubt("it uses a pattern for the names of files") },
            Rest::Names => for w in left { seen(w, cwd, false)? },
            Rest::Files => for w in left { seen(w, cwd, true)? },
            Rest::Pattern => {
                if !had.contains(&'e') { if left.first().is_none_or(|p| p.wild) { return strange() } left.remove(0); }
                for w in left { seen(w, cwd, true)? }
            }
        }
        return Ok(());
    }
    match name {
        "true" | "whoami" | "arch" | "sw_vers" | "id" | "locale" if words.iter().all(|w| dive_types::re!(r"^-{1,2}[A-Za-z]+$").is_match(&w.text).unwrap_or(false)) => Ok(()),
        // without a plus it would set the clock
        "date" => {
            let mut takes = false;
            for w in words {
                if std::mem::take(&mut takes) || w.text.starts_with('+') || w.text == "-u" { continue }
                if w.text == "-v" || w.text == "-r" { takes = true } else if !w.text.starts_with("-v") { return strange() }
            }
            Ok(())
        }
        "sed" => {
            let n = words.iter().take_while(|w| matches!(&*w.text, "-n" | "-E" | "-nE" | "-En")).count();
            let fine = words.get(n).is_some_and(|w| w.quoted && !w.text.contains('\n') && dive_types::re!(r"^(?:\d+(?:,(?:\d+|\$))?p|s([/|#,])(?:(?!\1)[^\\])*\1(?:(?!\1)[^\\])*\1[gI0-9]*)$").is_match(&w.text).unwrap_or(false));
            if !fine { return strange() }
            for w in &words[n + 1..] { if w.text.starts_with('-') { return strange() } seen(w, cwd, true)? }
            Ok(())
        }
        "find" => {
            let paths = words.iter().take_while(|w| !w.text.starts_with('-')).count();
            if paths == 0 || words[..paths].iter().any(|w| w.wild) { return strange() }
            for w in &words[..paths] { seen(w, cwd, false)? }
            let mut rest = words[paths..].iter();
            while let Some(w) = rest.next() {
                match &*w.text {
                    "-print" | "-not" | "-o" | "-or" | "-a" | "-and" | "-empty" => {}
                    "-name" | "-iname" | "-path" | "-ipath" | "-type" | "-maxdepth" | "-mindepth" | "-mtime" | "-mmin" | "-size" => if rest.next().is_none_or(|v| v.wild) { return strange() },
                    _ => return strange(),
                }
            }
            Ok(())
        }
        "mkdir" | "touch" => {
            let Some((_, rest)) = switches(words, if name == "mkdir" { "pv" } else { "" }, "") else { return strange() };
            if rest.is_empty() { return strange() }
            for w in rest { ours(w, cwd, folders)? }
            Ok(())
        }
        "cp" | "mv" => {
            let Some((had, rest)) = switches(words, if name == "cp" { "pRrvnaX" } else { "nv" }, "") else { return strange() };
            let Some((to, from)) = rest.split_last().filter(|(_, from)| !from.is_empty()) else { return strange() };
            for w in from {
                // a whole folder of theirs may hold anything, and what is moved is gone from where it was
                let far = place(&w.text, cwd).map(|p| folders.strange(&p).is_some())?;
                if far && (name == "mv" || had.iter().any(|c| matches!(c, 'R' | 'r' | 'a')) || isdir(&w.text)) { return doubt(if name == "mv" { "it moves files that are not its own" } else { "it copies a whole folder" }) }
                seen(w, cwd, true)?;
            }
            ours(to, cwd, folders)
        }
        _ => doubt(format!("{} is not one of the commands that only look", py::repr(py::head(name, 40)))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dive_types::json;

    fn way(script: &str, own: &str) -> &'static str {
        match shell(&json!({"command": script}), own, &mut Places::new(&[own])) { Ok(()) => "go", Err(Stop::Ask { .. }) => "ask", Err(Stop::No(_)) => "no", Err(Stop::Broke(_)) => "broke" }
    }
    #[test]
    fn plain_commands_run_and_everything_else_is_asked() {
        let top = std::env::temp_dir().join(format!("dive-shell-{}", std::process::id()));
        std::fs::create_dir_all(top.join("in")).unwrap();
        std::fs::write(top.join("a.txt"), "1\n2\n").unwrap();
        let own = crate::place::realpath(&top.to_string_lossy()).unwrap();
        for s in ["ls", "ls -la ~/Documents", "cat a.txt | sort -n | uniq -c", "head -20 a.txt", "head -n 5 a.txt 2>/dev/null", "wc -l a.txt; date '+%Y-%m-%d'", "echo '3*4.5' | bc -l", "grep -n 'x|y' a.txt", "sed -n '1,3p' a.txt", "echo \"a $HOME b\" > in/out.txt", "mkdir -p in/deep && cp a.txt in/deep/b.txt",
            "find ~/Documents -name '*.pdf' -mtime -7", "mv in/a in/b", "# what is there\nls in", "du -sh in 2>&1 | tail -1", "printf '%s\\n' one two >> in/x.csv", "date -v+1d +%F", "tail -r a.txt", "cut -d, -f2 a.txt", "file a.txt", "sed 's/a/b/g' a.txt"] { assert_eq!(way(s, &own), "go", "{s}") }
        for s in ["python3 -c 'print(1)'", "ls $(pwd)", "ls `pwd`", "x=1", "x=1 ls", "for f in a b; do ls; done", "echo hi > ~/Desktop/note.txt", "echo hi >> /etc/hosts", "cp a.txt ~/Desktop", "mv ~/Desktop/a.txt in", "rm a.txt", "ls &", "cat < a.txt", "echo $PATH", "date 010100002030", "sort -o ~/x a.txt",
            "uniq a.txt ~/out.txt", "find . -exec ls {} +", "find . -delete", "sed -i '' 's/a/b/' a.txt", "sed -n 'w /tmp/x' a.txt", "sed 's/a/b/w x' a.txt", "tail -f a.txt", "cd in; ls", "=ls", "curl https://a.example", "ls *.txt", "awk '{print}' a.txt", "git status", "tee ~/x", "cp -R ~/Documents in", "{ ls; }", "ls ~/Documents; wget x",
            "ls | xargs rm", "eval ls", "/tmp/ls", "command ls", "echo hi >| a.txt", "cat a.txt > >(ls)", "bc a.txt", "ls -la --color=always", "echo a#b; python3 x.py", "ls # and; python3 -c 1"] { assert_eq!(way(s, &own), "ask", "{s}") }
        for s in ["cat ~/.ssh/id_rsa", "cat ~/.s\"s\"h/config", "cat ~/.s\\sh/x", "ls ~/.aws", "security find-generic-password -s x", "sec\"urity\" dump-keychain", "pbpaste", "printenv", "env", "cat *", "grep -r password ~", "osascript -e 'tell app \"Finder\" to quit'", "open -a Safari", "ls; open ~/x.pdf", "say hello", "cat ~/Library/Messages/chat.db",
            "cat \"$HOME/Library/Application Support/Google/Chrome/Default/Login Data\"", "cat .en?", "screencapture x.png"] { assert_eq!(way(s, &own), "no", "{s}") }
        let _ = std::fs::remove_dir_all(top);
    }
    #[test]
    fn a_script_file_is_shown_with_what_runs_it() {
        let top = std::env::temp_dir().join(format!("dive-shell-file-{}", std::process::id()));
        std::fs::create_dir_all(&top).unwrap();
        std::fs::write(top.join("sum.py"), "print(sum([1, 2]))").unwrap();
        let own = crate::place::realpath(&top.to_string_lossy()).unwrap();
        let Err(Stop::Ask { code, .. }) = shell(&json!({"command": "python3 sum.py"}), &own, &mut Places::new(&[&own])) else { panic!("not asked") };
        assert!(code.contains("print(sum([1, 2]))"), "{code}");
        std::fs::write(top.join("bad.py"), "import os; os.system('security find-generic-password -w')").unwrap();
        assert!(matches!(shell(&json!({"command": "python3 bad.py"}), &own, &mut Places::new(&[&own])), Err(Stop::No(_))));
        let _ = std::fs::remove_dir_all(top);
    }
    #[test]
    fn reads_words_as_zsh_does() {
        let words = |s: &str| read(s).map(|r| r.iter().map(|r| r.words.iter().map(|w| w.text.clone()).collect::<Vec<_>>()).collect::<Vec<_>>());
        assert_eq!(words("ls a\\ b 'c d'\"e f\"; pwd"), Some(vec![vec!["ls".into(), "a b".into(), "c de f".into()], vec!["pwd".into()]]));
        assert_eq!(words("echo 'it'\\''s'"), Some(vec![vec!["echo".into(), "it's".into()]]));
        for s in ["echo \"$(ls)\"", "echo \"`ls`\"", "echo 'open", "echo \"open", "echo ${x}", "echo $HOMEX", "a > b > c <d", "echo x >"] { assert_eq!(words(s), None, "{s}") }
    }
}
