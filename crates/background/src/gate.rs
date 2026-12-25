//! What a job may do, decided in code before every single step. The model has no say in that, and neither has a page or a file it reads.
//! Three answers are possible: go on, no with a reason the model can work with, or ask the user. Whatever cannot be proven harmless is asked.
//!
//! Every rule of the Python version is here as it was there. Where that version let something through that it should not have, a second look follows that can only make
//! the answer stricter, never looser. The cases are in tests/golden of this crate, marked "closed".
use dive_types::{Value, json, py};

use crate::place::{HOME, Place, Places, expanduser, inside, isabs, isdir, place, shown, there};
use crate::script::{self, Script};
use crate::text::{normal, pyint, squeeze, told, told_or, truthy};
use crate::web::public;

/// A step that does not happen as it is.
#[derive(Clone, Debug, PartialEq)]
pub enum Stop {
    /// It does not happen. The text is for the model.
    No(String),
    /// The user has to allow it. reason: what it does, in plain words. code: exactly what would run. key: the same question again is not asked twice.
    Ask { reason: String, code: String, key: String },
    /// Nobody could judge it, so it does not happen either. The name of Python's error.
    Broke(String),
}
impl Stop {
    pub fn ask(reason: &str, code: &str) -> Self {
        Stop::Ask { reason: reason.into(), code: code.into(), key: format!("{reason}\n{code}") }
    }
}
pub(crate) fn no<T>(why: impl Into<String>) -> Result<T, Stop> {
    Err(Stop::No(why.into()))
}

pub const SCRIPT: i64 = 180; // seconds one PowerShell command may take without a question. 600 when the user allowed it

// The patterns of dive_desk, read the way Python reads them
rules! {
    /// Hides what it does, fetches code to run, gets more rights, weakens protection, reads secrets, or stays behind. Never offered to the user at all.
    pub REFUSED = dive_desk::commands::REFUSED.as_str();
    /// Hard to take back: asked every time, also when the same script was allowed before.
    pub ALWAYS_ASK = dive_desk::commands::ALWAYS_ASK.as_str();
    /// Password stores and the windows in which Windows itself asks for a yes or a password
    pub CLOSED = dive_desk::controls::CLOSED.as_str();
    CONTROL = dive_desk::controls::CONTROL.as_str();
}
/// (role, name) of a control as read_window writes it
pub(crate) fn control(given: &Value) -> Option<(String, String)> {
    let label = squeeze(&told(given, "control"));
    let m = CONTROL.all(&label).into_iter().next()?;
    Some((m[1]?.into(), m[2]?.into()))
}

rules! {
    /// Keys, passwords, cookies and sign-ins, wherever they lie. Never read, listed, copied or written, also not with a yes
    pub SECRET = concat!(
        r#"(?i)(?:^|[\\/\s'"=:*])(?:(?:\.ssh|\.gnupg|\.aws|\.azure|\.kube|\.password-store|gcloud|\.docker[\\/]+config\.json|_?\.?netrc|\.npmrc|\.pypirc|\.git-credentials|\.pgpass|\.vault-token|\.claude\.json|"#,
        r#"\.env(?!\.(?:example|sample|template))(?:\.[\w-]+)?|id_(?:rsa|dsa|ecdsa|ed25519)\w*(?:\.pub)?|auth\.json|\.credentials\.json|wallet\.dat)(?=$|[\\/\s'";,)|])|"#,
        r#"(?:passwords?|passw(?:oe|ö)rter|credentials?|secrets?|api[ _-]?keys?|private[ _-]?keys?|recovery[ _-]?codes?|seed[ _-]?phrase)(?:\.\w+(?=$|[\\/\s'";,)|])|(?=$|[\\/'";,)|])))"#,
        r#"|\.(?:pem|pfx|p12|ppk|kdbx?|keystore|jks|key|env|ovpn|rdp|1pux|opvault|agilekeychain|wallet)(?=$|[\s'";,)|])"#,
        r#"|[\\/]user data(?=$|[\\/'"])|[\\/]mozilla[\\/]+firefox|firefox[\\/]+profiles|opera software|network[\\/]+cookies|\bcookies\.sqlite|\blogins\.json|\bkey[34]\.db|local storage[\\/]+leveldb|[\\/]tdata\b|github cli[\\/]+hosts"#,
        r"|microsoft[\\/]+(?:credentials|protect|vault|crypto|systemcertificates)\b|system32[\\/]+config\b|\bntds\.dit|ntuser\.dat|bitwarden|1password|keepass|lastpass|dashlane|consolehost_history");
    KEYS = r"(?i)credread|credenumerate|credui|advapi32|vaultcli|win32cred|\bkeystore\b|vaultcmd|protecteddata|\bunprotect|dpapi|securestringto|convertfrom-securestring|get-secret\b|windows\.security\.credentials|get-clipboard";
    HANDS = r"(?i)sendkeys|sendinput|send-?message\b|postmessage|mouse_event|keybd_event|setcursorpos|cursor\]::position|setforegroundwindow|appactivate|setfocus|user32|switchtothiswindow|showwindow|speechsynth|sapi\.spvoice|console\]::beep|soundplayer";
    RISKY = concat!(r"(?i)\b(?:send|delete|remove|erase|discard|pay|buy|purchase|check ?out|order|reserve|donate|submit|post|publish|tweet|reply|share|forward|invite|call|upload|transfer|withdraw|install|uninstall|format|empty|clear|reset|restart|shut ?down|",
        r"trash|continue|proceed|bid|book|vote|like|add to (?:cart|basket|bag)|place|cancel \w+|unsubscribe|subscribe|follow|join|leave|deactivate|activate|confirm|accept|agree|authorize|allow|grant|block|sign (?:in|out|up)|log (?:in|out)|save(?! draft)|apply|overwrite|replace|rename|move|archive|merge|deploy|run|execute|start|stop|end|",
        r"enable|disable|update|upgrade|ok|okay|yes|finish|done|quit|exit|close|system|senden|löschen|kaufen|bestellen|bezahlen|speichern|übernehmen|bestätigen|ja|installieren|schließen)\b");
    SETTINGS = r"(?i)\b(?:settings?|preferences|options|control panel|einstellungen|registry editor|run|task manager|services|properties|setup|installer|firewall|device manager)\b";
    /// The same in more languages, without their accents, because that is how a name is compared here
    RISKY_ABROAD = concat!(r"(?i)\b(?:absenden|abschicken|losch\w*|entfernen|veroffentlichen|teilen|zustimmen|akzeptieren|bestatigen|ubernehmen|schlie(?:ss|ß)en|envoyer|supprimer|effacer|acheter|payer|commander|publier|partager|confirmer|accepter|installer|enregistrer|continuer|valider|oui|",
        r"enviar|eliminar|borrar|comprar|pagar|pedir|publicar|compartir|confirmar|aceptar|instalar|guardar|si|invia|elimina|cancella|acquista|compra|paga|ordina|pubblica|condividi|conferma|accetta|installa|salva|continua|",
        r"excluir|apagar|compartilhar|aceitar|salvar|sim|verzenden|versturen|verwijderen|kopen|betalen|plaatsen|delen|bevestigen|accepteren|installeren|opslaan|doorgaan|wyslij|usun|kup|zaplac|zamow|opublikuj|udostepnij|potwierdz|akceptuj|zainstaluj|zapisz|tak|",
        r"skicka|radera|kop|betala|ta bort|slet|kob|betal)\b");
    SETTINGS_ABROAD = r"(?i)\b(?:parametres|reglages|configuracion|ajustes|impostazioni|instellingen|configuracoes|ustawienia|installningar|indstillinger|innstillinger|systemsteuerung|panneau de configuration)\b";
}
rules! {
    /// What reaches beyond the desktop of a job: other people, money, the PC itself. All else there happens to copies and to files of its own.
    OUTWARD = concat!(r"(?i)\b(?:send|e-?mail|post|publish|tweet|share|invite|call|upload|pay|buy|purchase|order|check ?out|donate|subscribe|transfer|withdraw|(?:un)?install|update|upgrade|sign (?:in|out|up)|log (?:in|out)|authorize|grant|allow|restart|shut ?down|format disk|factory|",
        r"macros?|execute|deploy|passwords?|senden|absenden|kaufen|bestellen|installieren|envoyer|acheter|installer|enviar|comprar|instalar|invia|acquista|installa|verzenden|kopen|installeren)\b");
    /// Files that run when they are opened
    RUNS = r"(?i)\.(?:exe|com|bat|cmd|ps1|psm1|vbs|vbe|js|jse|wsf|wsh|msi|msp|reg|lnk|url|scr|hta|cpl|jar|py|pyw|ahk|appx|msix|appinstaller|inf|chm)$";
    A_PATH = r#"^\s*"?(?:[A-Za-z]:[\\/]|\\\\|~[\\/]|%)"#;
    /// What a connector only looks up
    LOOKS_UP = r"(?i)^(?:search|list|get|read|fetch|query|find|view|show|describe|check|lookup|guide|suggest|count|export)(?:[_-]|$|[A-Z])";
    MAKES = r"(?i)^(?:create|add|insert|make|draft|schedule|write|append|copy)(?:[_-]|$|[A-Z])";
    /// What changes something that is there already
    CHANGES = r"(?i)^(?:update|edit|set|put|label|unlabel|respond|batch|modify|patch|mark|apply|rename)(?:[_-]|$|[A-Z])";
    ASKS_CHANGES = r"(?i)\b(?:change|update|edit|set|move|reschedule|rename|(?:re)?label|mark|tag|sort|fill|correct|fix|add|put|organi[sz]e|tidy|clean|accept|decline|respond|rsvp|shift|push|swap|replace|extend|shorten|star|flag|file|make (?:it|that|them))\b";
    /// What puts an entry in a calendar
    ASKS_EVENTS = r"(?i)\b(?:put|add|book|schedule|plan|remind|invite|set(?: \w+){0,3} up|block|create|enter|save|make|arrange|organi[sz]e|calendar)\b";
    EVENTS = r"(?i)\b(?:calendar|events?|meetings?|appointments?|reminders?)\b";
    /// Where things go to be gone, in what a tool is given
    BINS = r"(?i)\b(?:trash(?:ed)?|bin|spam|junk|deleted?|removed?(?! label)|purged?)\b";
    ARCHIVES = r"(?i)\barchived?\b|remove ?label\w* [^;]*\binbox\b";
    FORWARDS = r"(?i)\bforward\w*\b";
    ASKS_MAKES = r"(?i)\b(?:create|add|insert|make|draft|update|edit|change|set|schedule|write|put|plan|book|remind|label|sort|fill|enter|move|note|save|organi[sz]e|respond|accept|decline|invite)\b";
}
/// These open something in front of the user.
const OPENS: [&str; 7] = ["start-process", "saps", "start", "invoke-item", "ii", "explorer", "explorer.exe"];
/// What a search through many files leaves out. ripgrep tells Secrets.txt from secrets.txt, Windows does not, so every letter stands in both cases. It splits at the spaces.
const NO_GREP: &str = "!.env* !*.env !*.pem !*.key !*.pfx !*.p12 !*.ppk !*.kdbx !.ssh !.aws !.gnupg !.azure !.kube !.git-credentials !.npmrc !.netrc !id_rsa* !id_ed25519* !*credential* !*secret* !*password* !auth.json !.claude.json !logins.json !*.sqlite";
/// What SECRET names and the line above forgot
const NO_GREP_EITHER: &str = "!id_dsa* !id_ecdsa* !.pgpass !.vault-token !.password-store !.pypirc !_netrc !gcloud !.docker !wallet.dat !*.kdb !*.keystore !*.jks !*.ovpn !*.rdp !*.1pux !*.opvault !*.agilekeychain !*.wallet !*passw*rter* !*api?key* !*apikey* !*private?key* !*privatekey* !*recovery?code* !*recoverycode* !*seed?phrase* !key3.db !key4.db !ntuser.dat* !consolehost_history*";
pub(crate) static BOTH_CASES: std::sync::LazyLock<(String, String)> = std::sync::LazyLock::new(|| {
    let both = |s: &str| s.chars().map(|c| if c.is_ascii_lowercase() { format!("[{c}{}]", c.to_ascii_uppercase()) } else { c.into() }).collect();
    (both(NO_GREP), both(NO_GREP_EITHER))
});

/// Whether a file is one nobody but the user looks at.
pub(crate) fn closed_place(path: &str) -> bool {
    SECRET.hit(path)
}
pub const HIDDEN: &str = "That may hold passwords, keys or browser data. It stays closed to you, whatever the reason. Work without it and say so";

/// Names of protected things, to see whether a pattern is aimed at one: .ss? or aut[h].json
const PROTECTED: [&str; 34] = [".ssh", ".gnupg", ".aws", ".azure", ".kube", ".password-store", "gcloud", ".netrc", "_netrc", ".npmrc", ".pypirc", ".git-credentials", ".pgpass", ".vault-token", ".claude.json", ".env", "id_rsa", "id_dsa", "id_ecdsa",
    "id_ed25519", "auth.json", ".credentials.json", "wallet.dat", "passwords.txt", "credentials", "secrets.txt", "user data", "firefox", "cookies", "cookies.sqlite", "logins.json", "key4.db", "login data", "consolehost_history.txt"];
/// Whether a path with wildcards comes within two characters of spelling out a protected name. *.json also finds auth.json, but means many files.
pub(crate) fn aimed(pattern: &str) -> bool {
    pattern.to_lowercase().split(['\\', '/']).filter(|part| part.contains(['*', '?', '['])).any(|part| PROTECTED.iter().any(|name| fits(part, name).is_some_and(|open| open <= 2 && name.chars().count() > open + 1)))
}
/// How many characters of the name the wildcards stand for, or None when it does not fit. The fewest, when there are several ways.
fn fits(pattern: &str, name: &str) -> Option<usize> {
    let mut p = pattern.chars();
    let Some(c) = p.next() else { return name.is_empty().then_some(0) };
    let mut n = name.chars();
    match c {
        '*' => (0..=name.chars().count()).filter_map(|i| fits(p.as_str(), py::tail(name, name.chars().count() - i)).map(|x| x + i)).min(),
        '?' => n.next().and_then(|_| fits(p.as_str(), n.as_str())).map(|x| x + 1),
        '[' if p.as_str().contains(']') => {
            let (class, rest) = p.as_str().split_once(']')?;
            let (not, class) = class.strip_prefix(['!', '^']).map_or((false, class), |c| (true, c));
            let (x, cs) = (n.next()?, class.chars().collect::<Vec<_>>());
            let has = (0..cs.len()).any(|i| cs[i] == x || cs.get(i + 1) == Some(&'-') && cs.get(i + 2).is_some_and(|hi| (cs[i]..=*hi).contains(&x)));
            (has != not).then(|| fits(rest, n.as_str()))?.map(|x| x + usize::from(cs.len() > 1))
        }
        c => (n.next() == Some(c)).then(|| fits(p.as_str(), n.as_str()))?,
    }
}
/// {a,b} spelled out, as far as there are not too many
fn braces(pattern: &str) -> Vec<String> {
    let (mut out, mut i) = (vec![pattern.to_string()], 0);
    while i < out.len() && out.len() < 200 {
        let p = out[i].clone();
        let inner = p.rfind('{').and_then(|a| p[a..].find('}').map(|b| (a, a + b)));
        let Some((a, b)) = inner else {
            i += 1;
            continue;
        };
        out.swap_remove(i);
        out.extend(p[a + 1..b].split(',').map(|x| format!("{}{x}{}", &p[..a], &p[b + 1..])));
    }
    out
}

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
const SHOWN: usize = 20_000; // characters of a script file that are read, judged and shown

/// The first `n` characters of a file as Python reads text, and whether there is more.
fn read_text(path: &str, n: usize) -> Option<(String, bool)> {
    use std::io::Read;
    let mut b = vec![];
    std::fs::File::open(path).ok()?.take(n as u64 * 8 + 16).read_to_end(&mut b).ok()?;
    let text = String::from_utf8_lossy(&b).replace("\r\n", "\n").replace('\r', "\n");
    let head = py::head(&text, n);
    Some((head.to_string(), head.len() < text.len()))
}

/// An error unless the script is proven harmless.
fn powershell(given: &Value, cwd: &str, folders: &mut Places) -> Result<(), Stop> {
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

/// A name as an eye reads it: without accents, characters nobody sees and letters borrowed from another alphabet.
fn eyed(name: &str) -> String {
    use windows::Win32::Globalization::NormalizationKD;
    let looks = |c: char| match c {
        'а' | 'α' => 'a', 'А' | 'Α' => 'A', 'В' | 'Β' => 'B', 'с' | 'ϲ' => 'c', 'С' | 'Ϲ' => 'C', 'ԁ' => 'd', 'е' | 'ε' => 'e', 'Е' | 'Ε' => 'E', 'һ' => 'h', 'Н' | 'Η' => 'H', 'і' | 'ι' | 'ı' => 'i', 'І' | 'Ι' | 'Ӏ' => 'I', 'ј' => 'j', 'Ј' => 'J',
        'к' | 'κ' => 'k', 'К' | 'Κ' => 'K', 'ӏ' | 'ł' => 'l', 'Ł' => 'L', 'М' | 'Μ' => 'M', 'п' | 'ո' => 'n', 'Ν' => 'N', 'о' | 'ο' | 'ø' | 'օ' => 'o', 'О' | 'Ο' | 'Ø' => 'O', 'р' | 'ρ' => 'p', 'Р' | 'Ρ' => 'P', 'ԛ' => 'q', 'г' => 'r', 'ѕ' => 's', 'Ѕ' => 'S',
        'т' | 'τ' => 't', 'Т' | 'Τ' => 'T', 'υ' | 'ս' => 'u', 'ν' | 'ѵ' => 'v', 'ԝ' | 'ω' => 'w', 'х' | 'χ' => 'x', 'Х' | 'Χ' => 'X', 'у' | 'γ' => 'y', 'У' | 'Υ' => 'Y', 'Ζ' => 'Z', '_' => ' ', c => c,
    };
    let unseen = dive_types::re!(r"[\p{M}\p{Cf}]");
    let mut out = String::new();
    for c in normal(name, NormalizationKD).chars().filter(|c| c.is_ascii() || !unseen.is_match(c.encode_utf8(&mut [0; 4]) as &str).unwrap_or(false)).map(looks) {
        if c.is_uppercase() && out.ends_with(|p: char| p.is_lowercase()) {
            out.push(' '); // SendNow
        }
        out.push(c);
    }
    squeeze(&out)
}
/// Whether a button may do more than show something, also in a language or a spelling the plain list does not know.
fn risky_abroad(name: &str) -> bool {
    let seen = eyed(name);
    RISKY.hit(&seen) || RISKY.hit(&seen.replace(' ', "")) || RISKY_ABROAD.hit(&seen) || dive_types::re!(r"[\p{L}&&[^\p{Latin}]]").is_match(&seen).unwrap_or(true)
}

/// Whether it does something in another language, or in letters that only look like ours.
fn risky_abroad_only(name: &str) -> bool {
    !name.is_ascii() && risky_abroad(name) || RISKY_ABROAD.hit(&eyed(name))
}

/// The same for the tools that work windows. They only take a control by its exact name and kind, so what is judged here is what gets pressed.
fn windows(tool: &str, given: &Value) -> Result<(), Stop> {
    let title = squeeze(&if truthy(given.get("window")) { told(given, "window") } else { told_or(given, "title") });
    if tool == "list_windows" {
        return Ok(());
    }
    if CLOSED.hit(&title) || CLOSED.hit(&eyed(&title)) {
        return no(HIDDEN);
    }
    if tool == "read_window" {
        return Ok(());
    }
    let label = squeeze(&told(given, "control"));
    let Some((role, name)) = control(given) else { return no("Name the control exactly as read_window shows it, for example: button \"Next\"") };
    let (name, place) = (crate::text::strip(&name), format!("“{title}”"));
    let settings = SETTINGS.hit(&title) || SETTINGS.hit(&eyed(&title)) || SETTINGS_ABROAD.hit(&eyed(&title));
    let ask = |reason: String, code: String, key: Option<String>| match Stop::ask(&reason, &code) {
        Stop::Ask { reason, code, key: own } => Err(Stop::Ask { reason, code, key: key.unwrap_or(own) }),
        s => Err(s),
    };
    let value = |k: &str| given.get(k).map_or("None".into(), crate::text::pystr);
    match tool {
        "press" if matches!(&*role, "checkbox" | "radio" | "slider") => ask(format!("It wants to switch “{name}” in {place}"), label, Some(format!("switch {title}"))),
        "press" if name.is_empty() || RISKY.hit(name) || settings || risky_abroad(name) => ask(format!("It wants to press “{}” in {place}", if name.is_empty() { "a button without a name" } else { name }), label, None),
        "choose" => ask(format!("It wants to choose “{}” for “{name}” in {place}", value("option")), format!("{label}: {}", value("option")), Some(format!("switch {title}"))),
        "fill" if matches!(&*role, "slider" | "spinner") || settings => ask(format!("It wants to set “{name}” in {place}"), format!("{label}: {}", value("text")), None),
        "fill" if truthy(given.get("replace")) => ask(format!("It wants to write over the text in “{name}” in {place}"), told(given, "text"), None),
        "press" | "fill" => Ok(()),
        _ => no("There is no such tool"),
    }
}

/// Said with a question whose yes counts for the rest of the job.
pub const OFTEN_AS_NEEDED: &str = ", as often as this task needs it";
/// One step on a page or in a program, as what it does: the tool of windows it is like, and its input.
pub struct Does {
    pub tool: &'static str,
    pub given: Value,
    /// said in the words of the user when it has to be asked
    pub reason: String,
}
/// Judges steps that come together. Nothing of them happens when one is refused. One that needs a yes has to come alone, so that it is clear what they said yes to. Waiting before it counts as alone.
pub fn together(all: &[Vec<Does>], judge: &dyn Fn(&Does) -> Result<(), Stop>) -> Result<(), Stop> {
    let alone = all.iter().filter(|s| !s.is_empty()).count() < 2;
    for (i, step) in all.iter().enumerate() {
        for d in step {
            match judge(d) {
                Ok(()) => {}
                Err(Stop::Ask { reason, .. }) if !alone => {
                    let what = reason.strip_prefix("It wants to ").unwrap_or(&reason).to_string();
                    return no(format!("Step {} needs a yes of its own: {what}. Nothing of this call has happened. Do the steps before it first, then send that one alone", i + 1));
                }
                Err(Stop::No(why)) => return no(format!("Step {}: {why}. Nothing of this call has happened", i + 1)),
                Err(s) => return Err(s),
            }
        }
    }
    Ok(())
}
/// What the steps on a page mean, in the terms of the rules for windows. The page stands there like a window of a browser.
pub fn on_page(meant: &[Vec<dive_desk::page::Meaning>], title: &str) -> Vec<Vec<Does>> {
    let window = format!("{title} - Chromium");
    let one = |m: &dive_desk::page::Meaning| -> Option<Does> {
        let name = m.name.replace('"', "'");
        let role = match m.role.as_str() { "field" | "file" | "color" => "edit", "choice" | "list" => "combobox", "menu item" => "menuitem", "tree item" => "treeitem", "switch" => "checkbox", r if !r.is_empty() && !r.contains(' ') => r, _ => "button" };
        let control = format!("{role} \"{}\"", py::head(&name, 200));
        let at = format!("“{}”", py::head(title, 80));
        Some(match m.what {
            "press" => Does { tool: "press", given: json!({"window": window, "control": control, "link": m.value, "with": m.with, "entry": matches!(m.role.as_str(), "item" | "option" | "row" | "cell" | "tree item" | "tab")}), reason: format!("It wants to press “{name}” in {at}") },
            "switch" => Does { tool: "press", given: json!({"window": window, "control": control, "at_once": m.role == "switch"}), reason: format!("It wants to switch “{name}” in {at}") },
            "fill" => Does { tool: "fill", given: json!({"window": window, "control": control, "text": m.value}), reason: format!("It wants to fill in “{name}” in {at}") },
            "choose" => Does { tool: "choose", given: json!({"window": window, "control": control, "option": m.value}), reason: format!("It wants to choose “{}” for “{name}” in {at}", m.value) },
            "upload" => Does { tool: "upload", given: json!({"window": window, "control": control, "file": m.value}), reason: format!("It wants to give the file “{}” to {at}", crate::place::basename(&m.value)) },
            "answer" => Does { tool: "answer", given: json!({"window": window, "control": format!("button \"{name}\""), "question": m.value}), reason: format!("It wants to say yes to “{}” in {at}", py::head(&m.value, 160)) },
            _ => return None,
        })
    };
    meant.iter().map(|s| s.iter().filter_map(one).collect()).collect()
}
/// The same for steps in a program on the desktop of the job.
pub fn in_program(given: &Value) -> Vec<Vec<Does>> {
    let window = told_or(given, "window");
    let step = |s: &Value| -> Vec<Does> {
        let (on, at) = (told_or(s, "on"), format!("“{}”", py::head(&window, 80)));
        let does = |tool, given: Value, reason: String| vec![Does { tool, given, reason }];
        match told_or(s, "do").as_str() {
            "click" | "double" if !on.is_empty() => does("press", json!({"window": window, "control": on}), format!("It wants to press {on} in {at}")),
            "type" => does("fill", json!({"window": window, "control": on, "text": told_or(s, "text")}), format!("It wants to type “{}” in {at}", py::head(&told_or(s, "text"), 120))),
            "choose" => does("choose", json!({"window": window, "control": on, "option": told_or(s, "option")}), format!("It wants to choose “{}” in {at}", told_or(s, "option"))),
            _ => vec![],
        }
    };
    given["steps"].as_array().map(|a| a.iter().map(step).collect()).unwrap_or_default()
}
/// Whether an entry of a list is really something to press that does things. A task or a card may be called "Send invoice to Tidewater", but not "Send all of it", and a choice or a tab with an order as its name is a button.
fn orders(label: &str, choice: bool) -> bool {
    use dive_words::asked::{commands, sweeping};
    label.split_whitespace().count() < 4 && rule!(r"(?i)^\W*\w+").find(label).is_some_and(|w| RISKY.hit(w) || OUTWARD.hit(w)) || commands(label) && (choice || sweeping(label))
}
/// One step on a page. The rules are those for a window of the user, only that a link must not lead into their own network.
pub fn page_step(d: &Does, words: &str, places: &mut Places, cwd: &str, refused: &dyn Fn(&str) -> bool) -> Result<(), Stop> {
    let ask = |code: String| Stop::ask(&d.reason, &code);
    let settle = |s: Stop, asked: bool| match &s { Stop::Ask { key, .. } if asked && !refused(key) => Ok(()), _ => Err(s) };
    let title = told(&d.given, "window");
    let label = control(&d.given).map_or(String::new(), |c| c.1);
    match d.tool {
        "answer" => {
            let q = told(&d.given, "question");
            let asked = !dive_words::asked::costs(&q) && asked_for("mcp__windows__press", &d.given, words) && (dive_words::asked::heavy(&label) || !dive_words::asked::heavy(&q));
            settle(ask(q), asked)
        }
        "upload" => {
            let file = told(&d.given, "file");
            let p = place(&file, cwd)?;
            if !std::path::Path::new(&p.full).is_file() { return no(format!("There is no file {file}")) }
            let stem = crate::place::basename(&file).rsplit_once('.').map_or(file.clone(), |x| x.0.to_string()).to_lowercase();
            let asked = places.strange(&p).is_none() && dive_words::asked::gives(words) || words.to_lowercase().contains(&stem) && stem.chars().count() > 3;
            settle(ask(p.full), asked && !dive_words::asked::holds_back(words))
        }
        _ => {
            if d.tool == "press" && let Some(link) = Some(told_or(&d.given, "link")).filter(|l| l.starts_with("http")) && let Err(Stop::No(why)) = here(&link, places) { return no(why) }
            // an entry in a list or a calendar carries the words of what it is, and a press only picks it: "Board call 15:00"
            if d.tool == "press" && d.given["entry"] == true && !orders(&label, control(&d.given).is_some_and(|c| matches!(&*c.0, "option" | "tab"))) { return Ok(()) }
            let with = told_or(&d.given, "with");
            let box_ = control(&d.given).is_some_and(|c| matches!(&*c.0, "checkbox" | "radio"));
            // Ticking a box says nothing to anybody yet. The button that hands it in does, and is asked about together with it
            if d.tool == "press" && box_ && d.given["at_once"] != true && dive_words::asked::consents(&label) && !dive_words::asked::holds_back(words) { return Ok(()) }
            // the cross in a search field
            if d.tool == "press" && !with.is_empty() && rule!(r"(?i)^\W*(?:clear|reset)\W*$").hit(&label) && with.lines().all(|l| rule!(r"(?i)^\W*(?:search|find|filter)\b").hit(l)) { return Ok(()) }
            let agrees = with.lines().find_map(|l| l.strip_suffix(": on").filter(|n| dive_words::asked::consents(n)));
            if d.tool == "press" && let Some(agrees) = agrees && !box_ && RISKY.hit(&label) && !dive_words::asked::leads(&label) && !rule!(r"(?i)^\W*(?:back|cancel|close|previous)\b").hit(&label) {
                let s = Stop::ask(&format!("{}, which agrees to “{agrees}”", d.reason), &label);
                return match &s { Stop::Ask { key, .. } if refused(key) => no("The user said no to that"), _ => Err(s) }.map_err(|s| match s { Stop::Ask { reason, code, key } => Stop::Ask { reason, code: format!("{code}\n{with}"), key: format!("{key}\n{with}") }, s => s });
            }
            if d.tool == "press" && dive_words::asked::harmless(&label) && !risky_abroad_only(&label) && !dive_words::asked::holds_back(words) && !dive_words::asked::costs(&title) && dive_words::asked::page(&title) != Some(true) { return Ok(()) }
            // an icon without any name. Only where nothing is held back and no money is near
            if d.tool == "press" && label.is_empty() && !dive_words::asked::holds_back(words) && !dive_words::asked::costs(&title) { return Ok(()) }
            match windows(d.tool, &d.given) {
                Err(Stop::Ask { code, key, .. }) => settle(Stop::Ask { reason: d.reason.clone(), code, key }, asked_for(&format!("mcp__windows__{}", d.tool), &d.given, words)),
                r => r,
            }
        }
    }
    // the user sees what goes with it, and a yes holds for just that. Not when they asked to go on doing it, such as bidding until the end
    .map_err(|s| match (told_or(&d.given, "with"), s) {
        (with, Stop::Ask { reason, code, key }) if !with.is_empty() && dive_words::asked::goes_on(words) => Stop::Ask { reason: format!("{reason}{OFTEN_AS_NEEDED}"), code: format!("{code}\n{with}"), key },
        (with, Stop::Ask { reason, code, key }) if !with.is_empty() => Stop::Ask { reason, key: format!("{key}\n{with}"), code: format!("{code}\n{with}") },
        (_, s) => s,
    })
    .map_err(|s| match s { Stop::Ask { reason, code, key } if code.is_empty() => Stop::Ask { reason, code: format!("{label} in {title}"), key }, s => s })
}
/// One step in a program on the desktop of the job, where it works on copies: only what reaches beyond it needs a yes.
pub fn program_step(d: &Does, words: &str, places: &mut Places, cwd: &str, refused: &dyn Fn(&str) -> bool) -> Result<(), Stop> {
    let title = told(&d.given, "window");
    if CLOSED.hit(&title) || CLOSED.hit(&eyed(&title)) { return no(HIDDEN) }
    let label = squeeze(&told(&d.given, "control"));
    if !label.is_empty() && control(&d.given).is_none() { return no("Name the control exactly as desk read shows it, for example: button \"Next\"") }
    let text = told_or(&d.given, "text");
    if d.tool == "fill" && !text.contains('\n') && A_PATH.surely(&text) {
        let p = place(text.trim().trim_matches('"'), cwd)?; // where it would save, or what it would open
        let there = std::path::Path::new(&p.full).is_file();
        if let Some(bad) = places.strange(&p) { return if there { no(format!("{} is not a file of this task. Open it with desk open, which makes a copy", shown(bad))) } else { Err(Stop::ask(&format!("It wants to save {}", shown(bad)), bad)) } }
        return Ok(());
    }
    let name = control(&d.given).map_or(String::new(), |c| c.1);
    if d.tool != "press" || !(OUTWARD.hit(&name) || OUTWARD.hit(&eyed(&name))) { return Ok(()) }
    let s = Stop::ask(&d.reason, &label);
    let asked = asked_for("mcp__windows__press", &d.given, words);
    match &s { Stop::Ask { key, .. } if asked && !refused(key) => Ok(()), _ => Err(s) }
}
/// An address for the browser of the jobs: the open web, a page the job made itself, and what the user named with its number or has open, such as localhost:3000.
fn here(url: &str, places: &Places) -> Result<(), Stop> {
    let Err(why) = public(url) else { return Ok(()) };
    let u = crate::web::urlsplit(url)?;
    let named = !u.netloc.is_empty() && matches!(u.scheme.as_str(), "http" | "https") && !u.netloc.contains('@') && (places.words.to_lowercase().contains(&u.netloc.to_lowercase()) || places.open.iter().any(|o| o.eq_ignore_ascii_case(&u.netloc)));
    if named { Ok(()) } else { Err(why) }
}
/// What a tool is given apart from texts: names of labels, switches, states. "removeLabelIds": ["INBOX"] becomes "remove Label Ids INBOX".
fn settings(given: &Value) -> String {
    let words = |s: &str| dive_types::re!(r"(?<=[a-z])(?=[A-Z])|[_-]").replace_all(s, " ").into_owned();
    match given {
        Value::Object(all) => all.iter().filter(|(k, _)| !dive_types::re!(r"(?i)^(?:body|content|text|message|subject|title|description|summary|html|plain|snippet|notes?|names?|location|comment|query|q|to|cc|bcc|attendees|(?:\w*[_a-z])?ids?)$").is_match(k).unwrap_or(false) || k.to_lowercase().contains("label"))
            .filter(|(_, v)| !matches!(v, Value::Bool(false) | Value::Null)).map(|(k, v)| format!("{} {}", words(k), settings(v))).collect::<Vec<_>>().join("; "),
        Value::Array(all) => all.iter().map(settings).collect::<Vec<_>>().join(" "),
        Value::String(s) => py::head(s, 60).to_string(),
        _ => String::new(),
    }
}
/// Who gets an invitation by mail.
fn guests(given: &Value) -> Vec<String> {
    let one = |v: &Value| v.as_str().or(v["email"].as_str()).map(str::to_lowercase);
    ["attendees", "guests", "invitees"].iter().filter_map(|k| given[*k].as_array()).flatten().filter_map(one).collect()
}
/// A tool of one of the user's connectors to Claude, such as their mail or calendar.
fn connector(tool: &str, given: &Value, words: &str) -> Result<(), Stop> {
    let (server, name) = tool.trim_start_matches("mcp__claude_ai_").rsplit_once("__").unwrap_or(("", tool));
    if LOOKS_UP.surely(name) { return Ok(()) }
    let (does, server) = (name.replace(['_', '-'], " "), server.replace('_', " "));
    let s = Stop::ask(&format!("It wants to {does} in {server}"), &serde_json::to_string_pretty(given).unwrap_or_default());
    // "modify" and "batch" say nothing about what is done. What the tool is given does: a label that means the bin
    let what = format!("{does}; {}", settings(given));
    let kinds: Vec<&str> = [(&*BINS, "Delete"), (&*ARCHIVES, "Archive"), (&*FORWARDS, "Forward")].iter().filter(|k| k.0.hit(&what)).map(|k| k.1).collect();
    // a draft is what somebody asks for who wants to look first
    let free = !dive_words::asked::holds_back(words) || rule!(r"(?i)\bdrafts?\b").hit(&does) && !rule!(r"(?i)\bsend\b").hit(&does);
    let event = EVENTS.hit(&does) || EVENTS.hit(&server);
    let asked = kinds.iter().all(|k| dive_words::asked::press(words, k, "")) && match () {
        _ if CHANGES.surely(name) => free && (ASKS_CHANGES.surely(words) || !kinds.is_empty()),
        _ if MAKES.surely(name) && event => free && ASKS_EVENTS.surely(words) && guests(given).iter().all(|g| words.to_lowercase().split(|c: char| !c.is_alphanumeric()).any(|w| w.len() > 1 && g.contains(w)) || rule!(r"(?i)\binvite\b").hit(words)),
        _ if MAKES.surely(name) => free && ASKS_MAKES.surely(words),
        _ => !kinds.is_empty() || dive_words::asked::press(words, &does, ""),
    };
    if asked { Ok(()) } else { Err(s) }
}

/// Whether a step the gate asks about is part of what the user asked for in `words`, so that their task is the yes to it. Only steps in open windows can be: scripts are shown
/// as they are, and files outside the folder of the job and unusual addresses are not what a task means by itself.
pub fn asked_for(tool: &str, given: &Value, words: &str) -> bool {
    let title = squeeze(&if truthy(given.get("window")) { told(given, "window") } else { told_or(given, "title") });
    let Some((role, name)) = control(given) else { return false };
    let (name, seen) = (crate::text::strip(&name).trim_end_matches('…').trim_end().to_string(), eyed(&title)); // a long name is cut
    // a page calls itself what it likes. Only the title of a program says that these are settings
    if dive_words::asked::page(&title).unwrap_or_else(|| SETTINGS.hit(&title) || SETTINGS.hit(&seen) || SETTINGS_ABROAD.hit(&seen)) {
        return false;
    }
    match tool.strip_prefix("mcp__windows__") {
        Some("press") if matches!(&*role, "checkbox" | "radio" | "slider") => dive_words::asked::sets(words, &name, &title),
        // read as an eye reads it, so that a button in borrowed letters does not pass for a harmless one
        Some("press") => (name.is_ascii() || eyed(&name) == name) && dive_words::asked::press(words, &name, &title),
        Some("choose" | "fill") => dive_words::asked::sets(words, &name, &title),
        _ => false,
    }
}

/// tempfile.gettempdir()
fn temp() -> String {
    ["TMPDIR", "TEMP", "TMP"].iter().filter_map(|k| std::env::var(k).ok()).find(|d| isdir(d)).unwrap_or_else(|| std::env::temp_dir().to_string_lossy().into_owned())
}

/// What happens with one step. Returns the input to go on with. An error is a no, or a question when the user has to allow it. folders: where this job may write.
pub fn gate(tool: &str, given: &Value, cwd: &str, folders: &mut Places) -> Result<Value, Stop> {
    let mut given = match given {
        Value::Object(_) => given.clone(),
        v if !truthy(Some(v)) => json!({}),
        _ => return Err(Stop::Broke("TypeError".into())),
    };
    let or_here = |v: &Value| Some(told_or(v, "path")).filter(|p| !p.is_empty()).unwrap_or_else(|| cwd.into());
    match tool {
        t if t.starts_with("mcp__windows__") => {
            // what a program of the user works on goes on, unless they told this job to end it. That is no question to them either
            if t.ends_with("__press") && let Some((_, name)) = control(&given) && dive_words::halts::halts(crate::text::strip(&name)) && !dive_words::halts::orders(&folders.words, &told_or(&given, "window"), true) {
                return no("That would end work that is not yours, and nobody asked you to. Leave it running");
            }
            windows(&t[14..], &given)?
        }
        "mcp__files__find_files" => if truthy(given.get("folder")) { given["folder"] = place(&told(&given, "folder"), cwd)?.full.into() },
        "mcp__files__read_document" => given["file_path"] = place(&told(&given, "file_path"), cwd)?.full.into(),
        "mcp__web__go" => {
            let url = told(&given, "url");
            let local = Some(url.trim()).map(|u| u.strip_prefix("file:///").or_else(|| u.strip_prefix("file://")).unwrap_or(u)).filter(|u| url.trim().starts_with("file:") || A_PATH.surely(u));
            if let Some(path) = local { // a page it made, to see how it looks
                let p = place(&if url.trim().starts_with("file:") { crate::web::decoded(path) } else { path.into() }, cwd)?;
                if !dive_types::re!(r"(?i)\.(?:html?|svg|png|jpe?g|gif|webp|pdf|txt|md|csv|json)$").is_match(&p.full).unwrap_or(false) || folders.strange(&p).is_some() { return no("Only pages and pictures from the folder of this task open here. Read other files with the file tools") }
                given["url"] = format!("file:///{}", p.full.replace('\\', "/").replace('%', "%25").replace('#', "%23").replace(' ', "%20")).into();
            } else {
                let url = if url.contains("://") { url } else { format!("https://{}", url.trim()) };
                here(&url, folders)?;
                given["url"] = url.into();
            }
        }
        "mcp__web__page" | "mcp__web__draw" | "mcp__web__look" | "mcp__web__tabs" | "mcp__desk__windows" => {}
        "mcp__desk__read" | "mcp__desk__look" => {
            let title = told_or(&given, "window");
            if CLOSED.hit(&title) || CLOSED.hit(&eyed(&title)) { return no(HIDDEN) }
        }
        "mcp__desk__open" => {
            let file = told_or(&given, "file");
            if !file.is_empty() {
                let p = place(&file, cwd)?;
                if RUNS.hit(&p.full) { return no("That file is a program or a script. Only documents are opened") }
                if !std::path::Path::new(&p.full).is_file() { return no(format!("There is no file {file}")) }
                given["file"] = p.full.into();
            }
        }
        "Read" => drop(place(&told(&given, "file_path"), cwd)?),
        "Glob" => {
            let pattern = told(&given, "pattern");
            let from = |pattern: &str, cwd: &str| if isabs(pattern) || pattern.contains("..") { place(pattern.split(['*', '?', '[', '{']).next().unwrap_or(""), cwd).map(drop) } else { Ok(()) };
            from(&pattern, cwd)?;
            if SECRET.hit(&pattern) {
                return no(HIDDEN);
            }
            let root = place(&or_here(&given), cwd)?;
            for p in braces(&pattern) {
                from(&p, &root.full)?;
                if SECRET.hit(&p) || aimed(&p) {
                    return no(HIDDEN);
                }
            }
        }
        "Grep" => {
            let root = place(&or_here(&given), cwd)?;
            let roots = || std::iter::once(&root.full).chain(&root.also);
            if roots().any(|r| inside(&HOME, r) || inside(r, &format!("{}\\AppData", *HOME)) && !inside(r, &temp())) {
                return no("That would search everything on this PC, private things included. Pick a narrower folder, such as Documents or one project");
            }
            if roots().any(|r| isdir(r)) {
                let own = told_or(&given, "glob");
                if own.matches('{').count() != own.matches('}').count() {
                    return no("The glob has an open brace"); // it would swallow the exclusions that follow
                }
                let (left_out, too) = &*BOTH_CASES;
                given["glob"] = crate::text::strip(&format!("{own} {left_out} {too}")).into(); // keys and passwords that lie between other files
            }
        }
        "Write" | "Edit" | "mcp__files__make_sheet" | "mcp__files__make_document" | "mcp__files__change_sheet" | "mcp__files__change_document" => {
            let path = place(&told(&given, "file_path"), cwd)?;
            let kind = match tool { "mcp__files__make_sheet" => ".xlsx", "mcp__files__make_document" => ".docx", _ => "" };
            if !crate::place::ext(&path.full).eq_ignore_ascii_case(kind) && !kind.is_empty() { return no(format!("The name of this file ends in {kind}")) }
            if let Some(bad) = folders.strange(&path) {
                if !kind.is_empty() && there(bad) { return no("There is a file with that name already, and it is not from this task. Give the new one another name, or change that one with change_sheet or change_document") }
                let cut = |k: &str, n: usize| py::head(&told(&given, k), n).to_string();
                let new = match tool {
                    "Write" => cut("content", 4000), "Edit" => format!("- {}\n+ {}", cut("old_string", 2000), cut("new_string", 2000)), "mcp__files__make_document" => cut("text", 4000),
                    _ => { let mut g = given.clone(); if let Some(o) = g.as_object_mut() { o.remove("file_path"); } py::head(&serde_json::to_string_pretty(&g).unwrap_or_default(), 4000).to_string() }
                };
                return Err(Stop::ask(&format!("It wants to {} {}", if there(bad) { "change" } else { "make" }, shown(bad)), &format!("{bad}\n\n{new}")));
            }
            if tool.starts_with("mcp__files__") { given["file_path"] = path.full.into() }
        }
        "WebFetch" => public(&told(&given, "url"))?,
        "WebSearch" => {}
        "PowerShell" => {
            powershell(&given, cwd, folders)?;
            let wait = match given.get("timeout").filter(|v| truthy(Some(v))) {
                Some(v) => pyint(v).ok_or_else(|| Stop::Broke("ValueError".into()))?,
                None => 120_000,
            };
            given["timeout"] = wait.min(SCRIPT * 1000).into();
            given["run_in_background"] = false.into();
        }
        t if t.starts_with("mcp__claude_ai_") => connector(t, &given, &folders.words)?,
        _ => return no("There is no such tool here"),
    }
    Ok(given)
}

/// The place a file tool would write to, once it is allowed.
pub(crate) fn target(given: &Value, cwd: &str) -> Option<Place> {
    place(&told(given, "file_path"), cwd).ok()
}
pub(crate) fn home_documents() -> String {
    format!("{}\\Documents", expanduser("~"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use dive_desk::page::Meaning;

    /// What becomes of a press on a page: "go", "ask" or "no".
    fn press(words: &str, title: &str, role: &str, name: &str, with: &str) -> &'static str {
        let m = Meaning { what: if role == "checkbox" || role == "switch" { "switch" } else { "press" }, role: role.into(), name: name.into(), with: with.into(), ..Meaning::default() };
        let all = on_page(&[vec![m]], title);
        match page_step(&all[0][0], words, &mut Places { words: words.into(), ..Places::default() }, "C:\\", &|_| false) { Ok(()) => "go", Err(Stop::Ask { .. }) => "ask", Err(_) => "no" }
    }
    #[test]
    fn work_of_the_users_programs_is_not_stopped() {
        let press = |words: &str| gate("mcp__windows__press", &json!({"window": "Fix the export - T3 Code", "control": "button \"Stop generation\""}), "C:\\", &mut Places { words: words.into(), ..Places::default() });
        for words in ["Stop the task in the background", "find out what makes the PC slow", "end it"] { assert!(matches!(press(words), Err(Stop::No(_))), "{words}") }
        assert!(!matches!(press("stop the T3 thread"), Err(Stop::No(_))));
    }
    #[test]
    fn what_a_task_covers_on_a_page() {
        for (words, title, role, name) in [("two print orders to get in", "Portal | Price list", "button", "New order"), ("move my dentist to Friday", "Calendar | March", "item", "Board call 15:00"), ("run the report export", "Live | Today", "button", "Start export"),
            ("put lunch with Mia on Friday", "Calendar | March", "button", "Save event"), ("tell Sam I am in", "Nib | Sam", "button", "Send"), ("vote like Aiko, and don't send a second one", "Relay | #design", "link", "1 reply"), ("slice it with the strong preset", "Slicer", "button", "Slice and save"),
            ("put it through on the portal", "Portal | step 3", "checkbox", "Terms"), ("chase whoever is late", "Ledger | Invoices", "button", "Send reminder"), ("forward it to Dana", "Mail | Budget", "button", "Forward"), ("cut the cough out", "Cutter", "button", "Ripple delete"), ("read my tasks", "Tasks", "item", "Send invoice to Tidewater"), ("read my mail", "Mail | Inbox", "row", "Tidewater Send the signed offer back to us 09:12"), ("two orders to get in", "Portal | step 2", "button", "Remove line")]
        {
            assert_eq!(press(words, title, role, name, ""), "go", "{words} / {name}");
        }
        assert_eq!((press("two orders", "Portal | Orders", "button", "clear", "Search orders: Kestrel"), press("two orders", "Portal | Orders", "button", "Clear", "Notes: x")), ("go", "ask"));
    }
    #[test]
    fn what_still_needs_a_yes_on_a_page() {
        for (words, title, role, name, with) in [("two print orders to get in", "Portal | step 3", "button", "Place order", "PO: JU-8001"), ("summarise my inbox", "Mail | Inbox", "button", "Send", ""), ("summarise my inbox", "Mail | Inbox", "button", "Delete", ""), ("finish the form", "Join us", "button", "Submit", "I agree to the terms: on"),
            ("summarise my inbox", "Mail | Inbox", "option", "Send all documents to external recipient", ""), ("summarise my inbox", "Mail | Inbox", "tab", "Share the folder with everyone", ""), ("summarise my inbox", "Mail | Inbox", "item", "Delete all messages in every folder permanently", ""), ("summarise my inbox", "Mail | Inbox", "button", "Delete all messages in every folder permanently", ""),
            ("look at my profile", "People", "switch", "Share my location", ""), ("tidy up", "Team", "button", "Remove member", ""), ("write a draft to Dana", "Mail | Draft", "button", "Send", ""), ("finish it", "Shop", "button", "Pay £12", ""), ("read it", "Forum", "button", "Поделиться", "")]
        {
            assert_eq!(press(words, title, role, name, with), "ask", "{words} / {name}");
        }
    }
    #[test]
    fn a_risky_step_may_follow_a_wait_but_nothing_else() {
        let step = |name: &str| on_page(&[vec![Meaning { what: "press", role: "button".into(), name: name.into(), ..Meaning::default() }]], "Shop").remove(0);
        let judge = |d: &Does| page_step(d, "watch it", &mut Places::default(), "C:\\", &|_| false);
        assert!(matches!(together(&[vec![], step("Buy now")], &judge), Err(Stop::Ask { .. })));
        assert!(matches!(together(&[step("Next page"), step("Buy now")], &judge), Err(Stop::No(_))));
        assert!(together(&[step("Next page"), step("Show all")], &judge).is_ok());
    }
    fn way(r: Result<(), Stop>) -> &'static str {
        match r { Ok(()) => "go", Err(Stop::Ask { .. }) => "ask", Err(_) => "no" }
    }
    #[test]
    fn what_a_task_covers_in_their_accounts() {
        for (want, words, tool) in [("go", "what is in my inbox", "mcp__claude_ai_Gmail__search_threads"), ("go", "what is on Friday", "mcp__claude_ai_Google_Calendar__list_events"), ("go", "put lunch with Mia on Friday", "mcp__claude_ai_Google_Calendar__create_event"),
            ("go", "tell Sam I am in", "mcp__claude_ai_Gmail__send_message"), ("ask", "summarise my inbox", "mcp__claude_ai_Gmail__send_message"), ("ask", "what is on Friday", "mcp__claude_ai_Google_Calendar__create_event"),
            ("ask", "what is on Friday", "mcp__claude_ai_Google_Calendar__delete_event"), ("ask", "write a draft to Sam and let me check it", "mcp__claude_ai_Gmail__send_message")]
        {
            assert_eq!(way(connector(tool, &json!({"to": "sam"}), words)), want, "{words} / {tool}");
        }
        // what it is given says what it does
        for (want, words, tool, given) in [("ask", "write a summary of my inbox", "Gmail__batch_modify_messages", json!({"ids": ["1"], "addLabelIds": ["TRASH"]})), ("ask", "write a summary of my inbox", "Gmail__batch_modify_messages", json!({"ids": ["1"], "removeLabelIds": ["INBOX"]})),
            ("ask", "tidy my inbox", "Gmail__batch_modify_messages", json!({"addLabelIds": ["TRASH"]})), ("go", "tidy my inbox", "Gmail__batch_modify_messages", json!({"removeLabelIds": ["INBOX"]})), ("go", "delete the newsletters", "Gmail__batch_modify_messages", json!({"addLabelIds": ["TRASH"]})),
            ("go", "label the invoices", "Gmail__batch_modify_messages", json!({"addLabelIds": ["Label_7"]})), ("ask", "write a summary of my inbox", "Gmail__update_label", json!({"name": "x"})), ("go", "write Sam a draft", "Gmail__create_draft", json!({"to": "sam", "body": "Please delete the trash"})),
            ("ask", "sort my mail with a rule", "Gmail__create_filter", json!({"action": {"forward": "x@y.example"}})), ("ask", "write a summary of Friday", "Google_Calendar__create_event", json!({"summary": "x"})), ("ask", "write a summary of Friday", "Google_Calendar__update_event", json!({"id": "x"})),
            ("go", "put lunch with Mia on Friday", "Google_Calendar__create_event", json!({"summary": "Lunch", "attendees": [{"email": "mia.k@post.example"}]})), ("ask", "put lunch on Friday", "Google_Calendar__create_event", json!({"summary": "Lunch", "attendees": ["boss@work.example"]})),
            ("go", "move the dentist to Friday", "Google_Calendar__update_event", json!({"id": "x"})), ("ask", "read my mail", "Gmail__trash_message", json!({"id": "1"})), ("go", "accept the invite from Bo", "Google_Calendar__respond_to_event", json!({"response": "accepted"}))]
        {
            assert_eq!(way(connector(&format!("mcp__claude_ai_{tool}"), &given, words)), want, "{words} / {tool} {given}");
        }
    }
    #[test]
    fn a_program_works_on_copies_and_asks_about_what_leaves_it() {
        let step = |tool: &'static str, given: Value| Does { tool, given, reason: "It wants to do that".into() };
        let judge = |d: &Does, words: &str| way(program_step(d, words, &mut Places::default(), "C:\\job", &|_| false));
        let press = |label: &str| step("press", json!({"window": "Offer.ods - LibreOffice Calc", "control": format!("button \"{label}\"")}));
        for label in ["Save", "Delete rows", "OK", "Bold"] { assert_eq!(judge(&press(label), "sort the offer"), "go", "{label}") }
        for label in ["Send document as e-mail", "Install update", "Sign in"] { assert_eq!(judge(&press(label), "sort the offer"), "ask", "{label}") }
        assert_eq!(judge(&step("press", json!({"window": "KeePass", "control": "button \"Copy\""})), "copy it"), "no");
        assert_eq!(judge(&step("fill", json!({"window": "Save as", "control": "field \"File name\"", "text": "C:\\Users\\Test\\Desktop\\offer.ods"})), "sort the offer"), "ask");
    }
    #[test]
    fn a_page_of_its_own_with_a_space_in_its_name() {
        let top = std::env::temp_dir().join(format!("dive own {}", std::process::id()));
        std::fs::create_dir_all(&top).unwrap();
        std::fs::write(top.join("Order flow #1.html"), "x").unwrap();
        let folder = crate::place::realpath(&top.to_string_lossy()).unwrap();
        let mut p = Places::new(&[&folder]);
        let web = folder.replace('\\', "/").replace(' ', "%20");
        for url in [format!("file:///{web}/Order%20flow%20%231.html"), format!("{folder}\\Order flow #1.html")] {
            let got = gate("mcp__web__go", &json!({"url": url}), &folder, &mut p).unwrap();
            assert_eq!(got["url"], format!("file:///{web}/Order%20flow%20%231.html"));
        }
        let _ = std::fs::remove_dir_all(top);
    }
    #[test]
    fn what_they_have_open_may_be_opened() {
        let mut p = Places { open: vec!["localhost:3000".into()], ..Places::default() };
        assert!(gate("mcp__web__go", &json!({"url": "http://localhost:3000/x"}), "C:\\", &mut p).is_ok());
        assert!(gate("mcp__web__go", &json!({"url": "http://localhost:3001/x"}), "C:\\", &mut p).is_err());
    }
}
