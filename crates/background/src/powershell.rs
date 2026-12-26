//! What a job may run in PowerShell. script.rs takes it apart, and this decides.
use dive_types::{Value, py};

use crate::gate::{HIDDEN, REFUSED, SECRET, SHOWN, Stop, no, read_text};
use crate::place::{Places, place};
use crate::script::{self, Script};
use crate::text::{squeeze, told, told_or};

rules! {
    KEYS = r"(?i)credread|credenumerate|credui|advapi32|vaultcli|win32cred|\bkeystore\b|vaultcmd|protecteddata|\bunprotect|dpapi|securestringto|convertfrom-securestring|get-secret\b|windows\.security\.credentials|get-clipboard";
    HANDS = r"(?i)sendkeys|sendinput|send-?message\b|postmessage|mouse_event|keybd_event|setcursorpos|cursor\]::position|setforegroundwindow|appactivate|setfocus|user32|switchtothiswindow|showwindow|speechsynth|sapi\.spvoice|console\]::beep|soundplayer";
}
/// These open something in front of the user.
const OPENS: [&str; 7] = ["start-process", "saps", "start", "invoke-item", "ii", "explorer", "explorer.exe"];
const DOES: [(&str, &str); 9] = [
    (r"(?i)remove-item|\b(?:ri|rm|del|erase|rd|rmdir)\b|::delete|\.delete\(|clear-content|clear-recyclebin|tobin", "delete something"),
    (r"(?i)\b(?:winget|choco|scoop|msiexec|pip3?|npm|pnpm|yarn|install-\w+|uninstall-\w+|add-appx\w*)\b", "install or remove software"),
    (r#"(?i)send-mailmessage|smtpclient|-method\s+['"]?(?:post|put|patch|delete)|\bgit\s+push|outlook\.application"#, "send something out"),
    (r"(?i)invoke-webrequest|invoke-restmethod|\b(?:iwr|irm|curl|wget|ssh|scp|ftp)\b|webclient|httpclient|\bgit\s+(?:clone|pull|fetch)", "get something from the internet"),
    (r"(?i)stop-process|\bkill\b|taskkill|stop-service", "end a program"),
    (r"(?i)stop-computer|restart-computer|shutdown|logoff", "shut down or restart the PC"),
    (r"(?i)registry|hk(?:cu|lm):|set-itemproperty|new-itemproperty|setx\b|setenvironmentvariable|set-\w*(?:policy|preference|adapter|volume)", "change a setting"),
    (r"(?i)move-item|rename-item|\b(?:mv|move|ren|mi|rni)\b", "move or rename files"),
    (r"(?i)set-content|add-content|out-file|export-csv|copy-item|new-item|writealltext|\bcopy\b|\bcp\b", "write files outside its own folder"),
];
static DOES_RULES: std::sync::LazyLock<Vec<crate::text::Rule>> = std::sync::LazyLock::new(|| DOES.iter().map(|d| crate::text::Rule::new(d.0)).collect());

/// An error unless the script is proven harmless.
pub(crate) fn powershell(given: &Value, cwd: &str, folders: &mut Places) -> Result<(), Stop> {
    let script = told(given, "command");
    // A script file is part of what runs, so it is read, judged and shown too
    let (mut files, mut unseen): (Vec<(String, String)>, Vec<String>) = (vec![], vec![]);
    for m in rule!(r#"(?i)(?:"([^"\n]+?\.(?:ps1|psm1|py|bat|cmd|js|vbs))"|'([^'\n]+?\.(?:ps1|psm1|py|bat|cmd|js|vbs))'|([^\s"';|&()]+\.(?:ps1|psm1|py|bat|cmd|js|vbs)))(?=$|[\s"';|)])"#).all(&script) {
        let name = m[1..].iter().flatten().next().copied().unwrap_or_default();
        let path = match place(name, cwd) {
            Err(Stop::Broke(_)) => continue,
            p => p?.full,
        };
        if !std::path::Path::new(&path).is_file() || files.iter().any(|f| f.0 == path) || unseen.contains(&path) {
            continue;
        }
        match (files.len() < 3).then(|| read_text(&path, SHOWN)).flatten() {
            Some((text, more)) => {
                files.push((path.clone(), text));
                if more {
                    unseen.push(format!("{path}, after the first {SHOWN} characters"));
                }
            }
            None => unseen.push(path),
        }
    }
    let whole = std::iter::once(script.as_str()).chain(files.iter().map(|f| f.1.as_str())).collect::<Vec<_>>().join("\n");
    let refused = |bad: &str| no(format!("Dive does not run scripts with {}. Find a plain way without it", py::repr(crate::text::strip(bad))));
    let hands = |bad: &str| no(format!("{} would disturb the user. PowerShell has no mouse, keyboard, focus, window or sound here. On your own desktop you have them: the web tools for pages, the desk tools for programs", py::repr(bad)));
    let bare = rule!(r"[\w.-]+\.(?:cmd|bat)\b").sub(&script, "");
    if let Some(bad) = REFUSED.find(&bare).or_else(|| files.iter().find_map(|f| REFUSED.find(&f.1))) {
        return refused(bad);
    }
    // `i`ex` is iex to PowerShell, and a curly quote is a quote
    let clear = script::spelled_out(&whole);
    if SECRET.hit(&whole) || KEYS.hit(&whole) || clear.as_deref().is_some_and(|c| SECRET.hit(c) || KEYS.hit(c)) {
        return no(HIDDEN);
    }
    if let Some(bad) = HANDS.find(&whole).or_else(|| clear.as_deref().and_then(|c| HANDS.find(c))) {
        return hands(bad);
    }
    if let Some(bad) = script::spelled_out(&bare).as_deref().and_then(|c| REFUSED.find(c)) {
        return refused(bad);
    }
    let mut why = "it could not be read".to_string();
    if let Some(facts) = script::parse(&script)? {
        if facts.runs.iter().any(|r| OPENS.contains(&&*r.name.to_lowercase())) {
            return no("That would come up in front of the user. Open it on your own desktop instead: web go for a page, a picture or a drawing, desk open for a program or another file. What the user should see, name in your final answer");
        }
        let kept = folders.all.len();
        match Script::new(&facts, cwd, folders).check() {
            Ok(()) => return Ok(()),
            Err(way) => {
                folders.all.truncate(kept); // a script that does not run as it is leaves no place open
                why = match way {
                    script::Way::Doubt(why) => why,
                    script::Way::Stop(Stop::Ask { .. }) => "it reaches another computer".into(),
                    script::Way::Stop(s) => return Err(s),
                };
            }
        }
    }
    let does = DOES.iter().zip(DOES_RULES.iter()).find(|(_, r)| r.hit(&whole)).map(|(d, _)| d.1);
    let about = squeeze(&told_or(given, "description"));
    let about = Some(py::head(&about, 140)).filter(|a| !a.is_empty()).map_or(String::new(), |a| format!(": {a}"));
    let reason = does.map_or_else(|| format!("It wants to run a script, and {why}{about}"), |d| format!("It wants to {d}{about}"));
    let code = script + &files.iter().map(|(p, t)| format!("\n\n# {p}\n{t}")).collect::<String>() + &unseen.iter().map(|p| format!("\n\n# Not shown here: {p}")).collect::<String>();
    Err(Stop::ask(&reason, &code))
}
