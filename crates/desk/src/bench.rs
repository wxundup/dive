//! The programs of a background job, on the desktop nobody sees: starts them, reads and photographs their windows, works them. Runs as dive.exe --controls on that desktop.
//!
//! What a control does is decided in the crate background, by the name it is given here. So a named one is only ever worked by its name, never by its place.
use crate::apart;
use crate::canvas::Clipboard;
use crate::controls::{self, Controls, No};
use crate::hands::Hands;
use crate::mcp::{self, Said, Tool};
use crate::text::{dumps, str_};
use crate::win::{self, h};
use dive_types::{Area, Map, Picture, Value, View, json, re};
use std::collections::HashMap;
use std::io::{BufRead, Write};
use std::os::windows::process::CommandExt;
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::time::{Duration, Instant};
use windows::Win32::Graphics::Gdi::{RDW_ALLCHILDREN, RDW_FRAME, RDW_INVALIDATE, RedrawWindow};
use windows::Win32::UI::WindowsAndMessaging::*;

/// Browsers, chat, music and games, tools of Windows itself, and editors that bring back the user's own open files. Why they are not started here, and what to do instead.
fn closed(program: &str) -> Option<&'static str> {
    match program {
        "msedge" | "chrome" | "thorium" | "brave" | "vivaldi" | "chromium" | "helium" | "opera" | "firefox" | "zen" | "librewolf" | "waterfox" | "arc" | "iexplore" => Some("Pages are for the web tools: web go"),
        "cmd" | "powershell" | "pwsh" | "wt" | "windowsterminal" | "wsl" | "bash" | "git-bash" | "git-cmd" | "mintty" | "autohotkey" | "autohotkeyux" | "autohotkey64" | "wscript" | "cscript" | "mshta" | "rundll32" | "conhost" => Some("Commands are for the PowerShell tool"),
        "regedit" | "mmc" | "taskmgr" | "control" | "msconfig" | "explorer" | "msinfo32" | "resmon" | "perfmon" | "dfrgui" | "cleanmgr" | "systemsettings" | "bleachbit" | "bleachbit_console" | "systeminformer" | "processhacker" | "hwinfo64" | "anydesk" | "teamviewer" | "parsecd" | "sunshine" | "tailscale-ipn" | "virtualbox" | "odbcad32" | "iscsicpl" => Some("Tools that change Windows stay closed to you. For files use the file tools"),
        "notepad" | "notepad++" | "code" | "vscodium" | "code - insiders" | "cursor" | "windsurf" | "sublime_text" | "zed" | "devenv" | "obsidian" | "notion" | "onenote" => Some("It would bring back what the user has open in it. Read and write the files themselves with the file tools"),
        "discord" | "slack" | "telegram" | "whatsapp" | "signal" | "ms-teams" | "teams" | "spotify" | "steam" | "epicgameslauncher" | "outlook" | "olk" | "thunderbird" | "zoom" | "battle.net" | "claude" | "chatgpt" =>
            Some("It runs once for the whole PC and would come up in front of the user. Use its website with the web tools"),
        "blender" | "blender-launcher" => Some("It takes no mouse and no keys on this desktop. Write a Python script for it and run that with PowerShell: blender.exe --background --python script.py"),
        p if p.starts_with("dive") || p.contains("uninst") || p.contains("setup") || p.contains("installer") => Some("That stays closed to you"),
        _ => None,
    }
}

/// (window, title) of all that is open here, dialogs too.
fn windows() -> Vec<(isize, String)> {
    controls::windows().into_iter().map(|w| (w.0, w.1)).collect()
}

/// The window in which a program opens or saves a file. It shows the files of the user, and what is chosen in it is not seen by whoever judges the steps.
#[derive(Clone, Debug, PartialEq)]
pub enum Files {
    Open,
    /// what its field for the name holds, when that can be read
    Save(Option<String>),
}
const NOT_OPENED: &str = "Files are not opened in this window. Press Cancel in it and use desk open with the file, which works on a copy when it is one of the user's";
impl Files {
    fn of(hwnd: isize, title: &str) -> Option<Self> {
        let (opens, saves) = (re!(r"(?i)\b(?:open|load|öffnen|ouvrir|abrir|apri|openen|otwórz|öppna)\b"), re!(r"(?i)^\W*(?:save|export|speichern|exportieren|enregistrer|exporter|guardar|exportar|salva|esporta|salvar|opslaan|zapisz|spara)\b(?!.*\?)"));
        if win::class(hwnd) == "#32770" {
            // the numbers of its fields are the same in every language
            let field = win::parts(hwnd).into_iter().filter(|p| win::class(*p) == "Edit").find_map(|p| match unsafe { GetDlgCtrlID(h(p)) } { 1001 => Some((true, p)), 1148 | 1152 => Some((false, p)), _ => None });
            return match field {
                Some((true, p)) => Some(Files::Save(Some(win::held(p)))),
                Some((_, p)) if saves.is_match(title).unwrap_or(false) => Some(Files::Save(Some(win::held(p)))),
                // a picture to put in is only read
                Some(_) if !opens.is_match(title).unwrap_or(true) && re!(r"(?i)\b(?:insert|import|add|place|attach|pictures?|images?|photos?|audio|video|media|fonts?|einfügen|importieren|bild|insérer|importer|insertar|importar)\b").is_match(title).unwrap_or(false) => None,
                Some(_) => Some(Files::Open),
                None => None,
            };
        }
        // programs that draw their own, such as GIMP
        let own = win::class(hwnd).starts_with("gdk") || win::class(hwnd).starts_with("Qt");
        let short = title.split_whitespace().count() < 5 && !title.contains(" - ") && !title.contains(" — ");
        (own && short).then(|| if opens.is_match(title).unwrap_or(false) { Some(Files::Open) } else { saves.is_match(title).unwrap_or(false).then_some(Files::Save(None)) }).flatten()
    }
    /// Why a step does not happen in it. typed: the whole paths that were typed, each of them judged before. folder: where a job puts its files
    pub fn no(&self, s: &Value, typed: &[String], folder: &str) -> Option<String> {
        let (what, on) = (s["do"].as_str().unwrap_or(""), s["on"].as_str().unwrap_or(""));
        let leaves = re!(r#"(?i)^\w+ "\W*(?:cancel|close|abbrechen|schließen|annuler|fermer|cancelar|cerrar|annulla|chiudi|annuleren|sluiten|anuluj|avbryt)\W*"$"#).is_match(on).unwrap_or(false) || what == "keys" && matches!(s["keys"].as_str().map(|k| k.trim().to_lowercase()).as_deref(), Some("escape" | "esc" | "alt+f4"));
        if leaves || matches!(what, "wait" | "scroll" | "hover") { return None }
        let path = |s: &str| s.trim().trim_matches('"').replace('/', "\\").to_lowercase();
        let known = |held: &str| {
            let bare = |s: &str| { let p = path(s); std::path::Path::new(&p).with_extension("").to_string_lossy().into_owned() };
            std::path::Path::new(held.trim().trim_matches('"')).is_absolute() && typed.iter().any(|t| path(t) == path(held) || bare(t) == bare(held) || path(t) == bare(held))
        };
        match self {
            Files::Open => Some(NOT_OPENED.into()),
            Files::Save(_) if what == "type" => (!std::path::Path::new(s["text"].as_str().unwrap_or("").trim().trim_matches('"')).is_absolute()).then(|| format!("Type the whole path, such as {folder}\\name.odt")),
            Files::Save(_) if what == "choose" || on.starts_with("checkbox") || on.starts_with("combobox") || what == "keys" && s["keys"].as_str().is_some_and(|k| re!(r"(?i)^\s*(?:shift\+)?tab\s*$|^\s*ctrl\+a\s*$").is_match(k).unwrap_or(false)) => None,
            Files::Save(held) if (on.starts_with("button") || on.starts_with("splitbutton")) && held.as_deref().map_or(!typed.is_empty(), known) => None,
            Files::Save(None) if what == "keys" && !typed.is_empty() => None,
            Files::Save(_) => Some(format!("First type the whole path into the field for the file name, such as {folder}\\name.odt, then press the button that saves. Folders and files in the list are not needed")),
        }
    }
}
/// The name of a file that stands in a title and is none of `ours`. "Untitled - paint.net" has none.
pub fn stranger<'a>(title: &'a str, ours: &[String]) -> Option<&'a str> {
    let low = title.to_lowercase();
    if ours.iter().any(|o| low.contains(o.as_str())) { return None }
    re!(r"(?i)[\w(][\w ().,&'+-]*\.(?!(?:net|com|org|io|app|exe)\b)[a-z][a-z0-9]{1,4}\b").find(title).ok().flatten().map(|m| m.as_str().trim())
}
/// Whether a step saves to the file that is open, without asking where to.
fn saves(s: &Value) -> bool {
    let is = |k: &str, how: &dive_types::Re| s[k].as_str().is_some_and(|t| how.is_match(t).unwrap_or(false));
    is("keys", re!(r"(?i)(?:^|\s)(?:ctrl|control)\+s(?:\s|$)")) || is("on", re!(r#"(?i)^\w+ "\W*(?:save|speichern|enregistrer|guardar|salva|salvar|opslaan|zapisz|spara)\b(?! (?:as|a copy|copy|unter|sous|como|con nome|als|jako|som)\b)"#))
}
/// "report" of C:\x\Report.odt
fn stem(path: &str) -> String {
    std::path::Path::new(path.trim().trim_matches('"')).file_stem().map(|s| s.to_string_lossy().to_lowercase()).unwrap_or_default()
}

/// How a picture that was given lies over the screen.
#[derive(Clone, Copy)]
struct Looked {
    hwnd: isize,
    at: Area,
    scale: f64,
}
pub struct Bench {
    ui: Controls,
    hands: Hands,
    /// name of the app, program, what it is started with
    programs: Vec<(String, String, String)>,
    looked: Option<Looked>,
    told: HashMap<isize, Vec<String>>,
    /// where a program may keep what it needs for itself
    scratch: String,
    /// what was copied here last. The clipboard of Windows is the user's
    copied: Vec<(u32, Vec<u8>)>,
    /// the files that were opened here, by their names without the ending, and the whole paths that were typed
    ours: Vec<String>,
    typed: Vec<String>,
}
type Res<T = String> = std::result::Result<T, String>;
fn why(e: No) -> String {
    match e { No::Say(s) => s, No::Failed(_) => "The window did not answer. It may be busy or closed".into() }
}
fn plain(e: dive_types::Fault) -> String {
    e.to_string()
}

/// Whether a step copies or pastes.
fn clips(s: &Value) -> bool {
    let is = |k: &str, how: &dive_types::Re| s[k].as_str().is_some_and(|t| how.is_match(t).unwrap_or(false));
    is("keys", re!(r"(?i)(?:^|\s)(?:ctrl|control)\+(?:shift\+|alt\+)*(?:[cxv]|insert)(?:\s|$)|(?:^|\s)shift\+(?:insert|delete)(?:\s|$)")) || is("on", re!(r"(?i)\b(?:copy|cut|paste|copied)\b"))
}

impl Bench {
    pub fn new() -> windows::core::Result<Self> {
        let apps = crate::hands::installed().unwrap_or_default();
        Ok(Self { ui: Controls::new()?, hands: Hands::with(Box::new(apart::Posted::default()), apps), programs: crate::hands::programs().unwrap_or_default(), looked: None, told: HashMap::new(), scratch: std::env::current_dir().map(|d| d.to_string_lossy().into_owned()).unwrap_or_default(), copied: vec![], ours: vec![], typed: vec![] })
    }

    // --- programs ---------------------------------------------------------------------
    /// Which program is meant, and what it is started with.
    fn program(&self, app: &str, file: &str) -> Res<(String, String)> {
        if app.is_empty() {
            let ext = std::path::Path::new(file).extension().map(|e| format!(".{}", e.to_string_lossy())).ok_or("Name an app to open it with")?;
            return crate::hands::opens(&ext).map(|e| (e, String::new())).ok_or(format!("No program is set up for {ext} files. Name an app"));
        }
        let id = self.hands.app_to_open(app).map_err(plain)?;
        self.programs.iter().find(|p| p.0 == id).map(|p| (p.1.clone(), p.2.clone())).ok_or(format!("{app} is an app that Windows only opens on the user's own desktop. Use its website with the web tools, or another program"))
    }
    pub fn open(&mut self, app: &str, file: &str) -> Res {
        let (exe, args) = self.program(app, file)?;
        let name = win::stem(&exe);
        if let Some(no) = closed(&name) { return Err(format!("{} is not opened here. {no}", if app.is_empty() { &name } else { app })) }
        if controls::CLOSED.is_match(&format!("{app} {name}")).unwrap_or(true) { return Err("That holds passwords. It stays closed to you".into()) }
        let office = matches!(name.as_str(), "soffice" | "scalc" | "swriter" | "simpress" | "sdraw" | "sbase" | "smath");
        let theirs = || apart::theirs().into_iter().filter(|w| win::program(win::pid(w.0)) == name).map(|w| w.0).collect::<Vec<_>>();
        let had = theirs();
        if !had.is_empty() && !office { return Err(format!("The user has {name} open. A second start would come up in front of them, so do it without: use the file tools, a website or another program")) }
        let before: Vec<isize> = windows().iter().map(|w| w.0).collect();
        let mut c = Command::new(&exe);
        if !args.is_empty() { c.raw_arg(&args); }
        if office { c.arg(format!("-env:UserInstallation=file:///{}/office", crate::text::quote(&self.scratch.replace('\\', "/")))).args(["--norestore", "--nologo", "--nofirststartwizard"]); }
        if !file.is_empty() { c.arg(file); }
        c.current_dir(std::path::Path::new(&exe).parent().unwrap_or(std::path::Path::new("C:\\"))).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        let mut child = c.spawn().map_err(|e| format!("It did not start: {e}"))?;
        let begun = Instant::now();
        let new = loop {
            std::thread::sleep(Duration::from_millis(150));
            let new: Vec<_> = windows().into_iter().filter(|w| !before.contains(&w.0)).collect();
            // what comes first is often only a picture of the program that is starting
            if let Some(w) = new.first() && big(w.0) && begun.elapsed() > Duration::from_millis(600) { break w.clone() }
            if theirs().iter().any(|w| !had.contains(w)) { return Err("It came up on the user's desktop, not here. Leave it, tell the user in your final answer, and go on another way".into()) }
            let over = matches!(child.try_wait(), Ok(Some(_)));
            if begun.elapsed() > Duration::from_secs(if over { 8 } else { 40 }) {
                return match new.first() { Some(w) => self.read(&w.1), None => Err(format!("{name} started but showed no window here{}", if over { ", and it has ended" } else { " in 40 seconds. Look again with desk windows" })) };
            }
        };
        if !file.is_empty() { self.ours.push(stem(file)) }
        self.settle(new.0, 8.0);
        let now = windows().into_iter().find(|w| w.0 == new.0).or_else(|| windows().into_iter().find(|w| !before.contains(&w.0))).unwrap_or(new);
        self.read(&now.1)
    }

    // --- windows ----------------------------------------------------------------------
    pub fn windows(&self) -> String {
        let rows: Vec<String> = controls::windows().iter().map(|w| format!("{}  ({})", w.1, w.2)).collect();
        if rows.is_empty() { "No program is open on your desktop yet. desk open starts one".into() } else { rows.join("\n") }
    }
    /// The window that is meant. Without a title the one in front.
    fn window(&self, title: &str) -> Res<(isize, String, String)> {
        let all = controls::windows();
        if title.is_empty() {
            let front = apart::front();
            return all.iter().find(|w| w.0 == front).or(all.first()).cloned().ok_or(self.windows());
        }
        controls::window(all, title, false).map_err(why)
    }
    /// Menus and opened lists have small windows of their own.
    fn popups(&self, hwnd: isize) -> Vec<isize> {
        let pid = win::pid(hwnd);
        apart::shown().into_iter().filter(|w| *w != hwnd && win::pid(*w) == pid && (win::title(*w).is_empty() || win::class(*w) == "#32768")).filter(|w| apart::edge(*w).is_some_and(|e| e.2 - e.0 > 12 && e.3 - e.1 > 12)).collect()
    }
    fn lines(&self, w: &(isize, String, String)) -> Res<Vec<String>> {
        let whole = self.ui.read(w.0, &w.1, &w.2).map_err(why)?;
        // what has no name cannot be named, and the frame of a window is nothing to work with
        let idle = re!(r#"^(?:(?:button|checkbox|menuitem|slider|spinner|item|radio|splitbutton|treeitem) ""|button "(?:Minimi[sz]e|Maximi[sz]e|Restore|Close)"$|menuitem "System")"#);
        let mut out: Vec<String> = whole.trim_start_matches(controls::HEAD).lines().filter(|l| !idle.is_match(l).unwrap_or(false)).map(Into::into).collect();
        // what else lies in the folders of the user is nothing for a job, and hundreds of lines
        if let Some(f) = Files::of(w.0, &w.1) {
            let held = if let Files::Save(Some(held)) = &f { format!("= '{held}'") } else { String::new() };
            out.retain(|l| l.starts_with("Window:") || re!(r#"^(?:combobox|checkbox|text) |^button "(?!Line |Page |Filter dropdown|View Slider|Organi[sz]e|New folder)"#).is_match(l).unwrap_or(false) || l.starts_with("edit ") && !held.is_empty() && l.ends_with(&held));
            out.push(format!("({})", if f == Files::Open { NOT_OPENED.into() } else { format!("Type the whole path into the field for the file name, such as {}\\name.odt, then press the button that saves", self.folder()) }));
        }
        for p in self.popups(w.0) {
            let more: Vec<String> = self.ui.all(p).unwrap_or_default().iter().filter(|c| c.role != "text").take(80).map(|c| c.label.clone()).collect();
            if !more.is_empty() { out.push("(a menu or list is open)".into()); out.extend(more) }
        }
        Ok(out)
    }
    pub fn read(&mut self, title: &str) -> Res {
        let w = self.window(title)?;
        let lines = self.lines(&w)?;
        let few = lines.len() < 4;
        self.told.insert(w.0, lines.clone());
        Ok(format!("{}{}", lines.join("\n"), if few { "\nThis program says little about itself in words. Use desk look to see it, and places in the picture to work it" } else { "" }))
    }
    pub fn look(&mut self, title: &str) -> Res<(String, String)> {
        let w = self.window(title)?;
        apart::activate(w.0);
        let mut at = apart::edge(w.0).ok_or("It shows nothing")?;
        for p in self.popups(w.0) { if let Some(e) = apart::edge(p) { at = (at.0.min(e.0), at.1.min(e.1), at.2.max(e.2), at.3.max(e.3)) } }
        // some programs only paint what they believe is new
        unsafe { let _ = RedrawWindow(Some(h(w.0)), None, None, RDW_INVALIDATE | RDW_ALLCHILDREN | RDW_FRAME); }
        std::thread::sleep(Duration::from_millis(150));
        let shot: Picture = apart::grab(at);
        let mut view = View { shot: Some(Arc::new(shot)), ..View::default() };
        let jpeg = view.picture(1400).to_string();
        self.looked = Some(Looked { hwnd: w.0, at, scale: view.scale });
        Ok((format!("{} ({}), {} by {}. Places are counted from the top left corner of this picture", w.1, w.2, view.size.0, view.size.1), jpeg))
    }
    fn settle(&self, hwnd: isize, longest: f64) {
        let (begun, mut last, mut still) = (Instant::now(), vec![], 0);
        while begun.elapsed().as_secs_f64() < longest && still < 3 {
            std::thread::sleep(Duration::from_millis(60));
            let now = apart::edge(hwnd).map(|e| crate::screen::small(&apart::grab(e), 48, 32)).unwrap_or_default();
            if now == last { still += 1 } else { still = 0 }
            last = now;
        }
    }

    // --- working them --------------------------------------------------------------------
    fn point(&self, hwnd: isize, x: f64, y: f64) -> Res<(f64, f64)> {
        let l = self.looked.filter(|l| l.hwnd == hwnd).ok_or("Look at this window first: places are counted in its last picture")?;
        Ok((l.at.0 as f64 + x / l.scale, l.at.1 as f64 + y / l.scale))
    }
    /// The middle of a control, by its name.
    fn middle(&self, hwnd: isize, label: &str) -> Res<(f64, f64)> {
        let mut last = String::new();
        for w in std::iter::once(hwnd).chain(self.popups(hwnd)) {
            match self.ui.area(w, label) { Ok(a) => return Ok(((a.0 + a.2) as f64 / 2.0, (a.1 + a.3) as f64 / 2.0)), Err(e) => if last.is_empty() { last = why(e) } }
        }
        Err(last)
    }
    /// The place a step means. What has a name is worked by its name, because that is what was decided about.
    fn place(&self, hwnd: isize, on: &Value, x: &Value, y: &Value, presses: bool) -> Res<((f64, f64), String)> {
        if let (Some(x), Some(y)) = (x.as_f64(), y.as_f64()) {
            let at = self.point(hwnd, x, y)?;
            if presses && let Some((role, name)) = self.ui.at(at.0 as i32, at.1 as i32) {
                return Err(format!("There is {role} \"{name}\" at that place. Use it by its name: {{\"do\":\"click\",\"on\":\"{role} \\\"{name}\\\"\"}}"));
            }
            return Ok((at, format!("the place {x:.0},{y:.0}")));
        }
        let label = on.as_str().filter(|s| !s.is_empty()).ok_or("Say which one: \"on\" with a control as desk read shows it, or \"x\" and \"y\" in the last picture")?;
        Ok((self.middle(hwnd, label)?, label.into()))
    }
    /// Where the job puts its files.
    fn folder(&self) -> String {
        std::env::var("DIVE_FOLDER").unwrap_or_else(|_| self.scratch.clone())
    }
    /// Their own files are safe from what a program does here: it opens them only as copies, and saves only where that was judged.
    fn may(&mut self, hwnd: isize, title: &str, s: &Value) -> Res<()> {
        let folder = self.folder();
        let files = Files::of(hwnd, title);
        if let Some(no) = files.as_ref().and_then(|f| f.no(s, &self.typed, &folder)) { return Err(no) }
        if s["do"] == "type" && let Some(t) = s["text"].as_str() && matches!(files, Some(Files::Save(_))) {
            self.typed.push(t.trim().trim_matches('"').into());
            self.ours.push(stem(t));
        }
        if files.is_none() && saves(s) {
            let whose = unsafe { GetWindow(h(hwnd), GW_OWNER) }.map(|o| win::title(o.0 as isize)).unwrap_or_default(); // "Save changes?" belongs to the window with the file
            if let Some(name) = [title, &whose].iter().find_map(|t| stranger(t, &self.ours)) { return Err(format!("{name} was not opened with desk open, so it may be the user's own file, and it is not written over. Use Save as with a whole path, such as {folder}\\{name}")) }
        }
        Ok(())
    }
    fn step(&mut self, w: &(isize, String, String), s: &Value) -> Res {
        self.may(w.0, &win::title(w.0), s)?;
        let (hwnd, title) = (w.0, w.1.as_str());
        let (text, on) = (|k: &str| s.get(k).filter(|v| !v.is_null()).map(str_).unwrap_or_default(), s["on"].as_str().unwrap_or(""));
        let hold = s["hold"].as_str().filter(|h| !h.is_empty());
        apart::activate(hwnd);
        self.hands.begin();
        match s["do"].as_str().unwrap_or("") {
            "click" if !on.is_empty() && s["x"].is_null() => {
                let mut last = String::new();
                for p in std::iter::once(hwnd).chain(self.popups(hwnd)) {
                    match self.ui.press_in(p, title, on) { Ok(_) => return Ok(format!("pressed {on}")), Err(e) => if last.is_empty() { last = why(e) } }
                }
                if !last.contains("without the mouse") { return Err(last) }
                let (x, y) = self.middle(hwnd, on)?;
                self.hands.click(x, y, "left", 1, hold).map_err(plain)?;
                Ok(format!("clicked {on}"))
            }
            kind @ ("click" | "double" | "right") => {
                let ((x, y), label) = self.place(hwnd, &s["on"], &s["x"], &s["y"], kind != "right")?;
                self.hands.click(x, y, if kind == "right" { "right" } else { "left" }, if kind == "double" { 2 } else { 1 }, hold).map_err(plain)?;
                Ok(format!("{kind} on {label}"))
            }
            "hover" => {
                let ((x, y), label) = self.place(hwnd, &s["on"], &s["x"], &s["y"], false)?;
                self.hands.glide(x, y).map_err(plain)?;
                Ok(format!("over {label}"))
            }
            "type" => {
                let what = text("text");
                if on.is_empty() {
                    if s["x"].is_number() { let ((x, y), _) = self.place(hwnd, &Value::Null, &s["x"], &s["y"], true)?; self.hands.click(x, y, "left", 1, None).map_err(plain)?; }
                    if self.ui.secret_here() { return Err("Passwords are never typed. The user has to do that part".into()) }
                    self.hands.type_text(&what).map_err(plain)?;
                } else {
                    match self.ui.fill_in(hwnd, title, on, &what, s["replace"] == true) {
                        Ok(_) => {}
                        Err(e) => {
                            let e = why(e);
                            if !e.contains("without the keyboard") { return Err(e.replace("call fill again with replace true", "say \"replace\": true")) }
                            let (x, y) = self.middle(hwnd, on)?;
                            self.hands.click(x, y, "left", 1, None).map_err(plain)?;
                            if s["replace"] == true { self.hands.keys("ctrl+a").map_err(plain)?; }
                            self.hands.type_text(&what).map_err(plain)?;
                        }
                    }
                }
                if s["enter"] == true { self.keys(hwnd, "enter", 1)?; }
                Ok(format!("typed{}{}", if on.is_empty() { String::new() } else { format!(" in {on}") }, if s["enter"] == true { " and pressed Enter" } else { "" }))
            }
            "keys" => {
                let all = text("keys");
                for k in all.split_whitespace() { self.keys(hwnd, k, s["times"].as_u64().unwrap_or(1) as u32)?; }
                Ok(format!("pressed {all}"))
            }
            "choose" => self.ui.choose_in(hwnd, title, on, &Some(text("option")).filter(|o| !o.is_empty()).unwrap_or_else(|| text("text"))).map_err(why).map(|_| format!("chose {} in {on}", text("option"))),
            "scroll" => {
                let (x, y) = if s["x"].is_number() { self.point(hwnd, s["x"].as_f64().unwrap_or(0.0), s["y"].as_f64().unwrap_or(0.0))? } else if !on.is_empty() { self.middle(hwnd, on)? } else { let e = apart::edge(hwnd).unwrap_or_default(); ((e.0 + e.2) as f64 / 2.0, (e.1 + e.3) as f64 / 2.0) };
                self.hands.scroll(x, y, -(s["dy"].as_f64().unwrap_or(600.0) / 120.0).round() as i32).map_err(plain)?;
                Ok("scrolled".into())
            }
            "drag" => {
                let mut points = vec![];
                if let Some(path) = s["path"].as_array() {
                    for p in path { points.push(self.point(hwnd, p[0].as_f64().unwrap_or(0.0), p[1].as_f64().unwrap_or(0.0))?) }
                } else {
                    let to = &s["to"];
                    points.push(self.place(hwnd, &s["on"], &s["x"], &s["y"], false)?.0);
                    points.push(if to.is_array() { self.point(hwnd, to[0].as_f64().unwrap_or(0.0), to[1].as_f64().unwrap_or(0.0))? } else { self.place(hwnd, to, &Value::Null, &Value::Null, false)?.0 });
                }
                if points.len() < 2 { return Err("A drag needs a start and an end".into()) }
                self.hands.drag(&points, "left", hold).map_err(plain)?;
                Ok("dragged".into())
            }
            "wait" => {
                let (want, begun) = (text("for").to_lowercase(), Instant::now());
                let most = s["seconds"].as_f64().unwrap_or(if want.is_empty() { 2.0 } else { 30.0 }).clamp(0.1, 900.0);
                while begun.elapsed().as_secs_f64() < most {
                    if !want.is_empty() && (self.lines(w).is_ok_and(|l| l.iter().any(|l| l.to_lowercase().contains(&want))) || windows().iter().any(|w| w.1.to_lowercase().contains(&want))) { return Ok(format!("“{want}” is there")) }
                    std::thread::sleep(Duration::from_millis(200));
                }
                if want.is_empty() { Ok(format!("waited {most} s")) } else { Err(format!("“{want}” did not come within {most} s")) }
            }
            other => Err(format!("There is no step called “{other}”. There are: click, double, right, hover, type, keys, choose, scroll, drag, wait")),
        }
    }
    /// Lends the clipboard for one step. There is only one on the PC, and programs know no other. The user has theirs back a moment later.
    fn with_clipboard(&mut self, step: impl FnOnce(&mut Self) -> Res) -> Res {
        use windows::Win32::System::DataExchange::GetClipboardSequenceNumber;
        let theirs = Clipboard::lend().map_err(plain)?;
        if !self.copied.is_empty() { theirs.fill(&self.copied, true).map_err(plain)? }
        let (before, begun) = (unsafe { GetClipboardSequenceNumber() }, Instant::now());
        let done = step(self);
        while unsafe { GetClipboardSequenceNumber() } == before && begun.elapsed() < Duration::from_millis(400) { std::thread::sleep(Duration::from_millis(10)) }
        if unsafe { GetClipboardSequenceNumber() } != before {
            std::thread::sleep(Duration::from_millis(60)); // it writes one format after the other
            if let Ok(new) = Clipboard::lend() { self.copied = new.into_kept() }
        }
        drop(theirs);
        done
    }
    /// Enter and space on a button press it, and Enter in a dialog presses its main button. That is done by name, so that it can be judged.
    fn keys(&self, hwnd: isize, combo: &str, times: u32) -> Res<()> {
        let low = combo.to_lowercase();
        if matches!(low.as_str(), "enter" | "return" | "space") {
            let on = self.ui.focused();
            let button = on.as_ref().filter(|f| matches!(f.0, "button" | "link" | "menuitem" | "checkbox" | "radio" | "splitbutton"));
            if let Some((role, name)) = button { return Err(format!("{combo} would work {role} \"{name}\" now. Use it by its name")) }
            if low != "space" && win::class(hwnd) == "#32770" { return Err("Enter would press the main button of this dialog. Press that button by its name".into()) }
        }
        if times > 1 { self.hands.press(combo, times.min(200), 30).map_err(plain) } else { self.hands.keys(combo).map_err(plain) }
    }
    /// Steps one after the other, up to the first that does not work. Then what changed.
    pub fn act(&mut self, title: &str, steps: &[Value]) -> Res {
        let w = self.window(title)?;
        let open = || windows().into_iter().map(|w| w.0).collect::<Vec<_>>();
        let before = open();
        let seen = |hwnd| apart::edge(hwnd).map(|e| crate::screen::small(&apart::grab(e), 96, 64)).unwrap_or_default();
        let shown = seen(w.0);
        let (mut done, mut trouble): (Vec<String>, Option<String>) = (vec![], None);
        for (i, s) in steps.iter().enumerate() {
            let new = windows().into_iter().find(|n| !before.contains(&n.0));
            if let Some(n) = new { trouble = Some(format!("Step {} and all after it did not happen: another window came up", i + 1)); self.settle(n.0, 1.5); break }
            if !unsafe { IsWindow(Some(h(w.0))) }.as_bool() { trouble = Some(format!("Step {} and all after it did not happen: the window is closed", i + 1)); break }
            let did = if clips(s) { self.with_clipboard(|me| me.step(&w, s)) } else { self.step(&w, s) };
            match did {
                Ok(what) => done.push(what),
                Err(e) => { trouble = Some(format!("Step {} did not work: {e}. Nothing after it happened", i + 1)); break }
            }
            let quick = matches!(s["do"].as_str(), Some("type" | "keys" | "hover" | "drag" | "scroll"));
            if i + 1 < steps.len() { std::thread::sleep(Duration::from_millis(if quick { 25 } else { 120 })) }
        }
        self.settle(w.0, 1.5);
        let mut out = vec![];
        if !done.is_empty() { out.push(format!("Done: {}.", done.join("; "))) }
        out.extend(trouble.map(|t| format!("{t}.")));
        let all = controls::windows();
        let new: Vec<_> = all.iter().filter(|n| !before.contains(&n.0) && open().contains(&n.0)).cloned().collect();
        for n in &new {
            let lines = self.lines(n)?;
            out.push(format!("A new window came up:\n{}", lines.join("\n")));
            self.told.insert(n.0, lines);
        }
        match all.iter().find(|a| a.0 == w.0) {
            None if new.is_empty() => out.push(format!("The window is closed. Open now:\n{}", self.windows())),
            None => {}
            Some(now) => {
                let lines = self.lines(now)?;
                let had = self.told.insert(w.0, lines.clone());
                match had.as_deref().and_then(|had| mcp::difference(had, &lines, 9000)) {
                    Some(d) => {
                        let blind = d == "Nothing changed" && new.is_empty();
                        let same = blind && seen(w.0) == shown;
                        out.push(format!("Window: {}\n{d}{}", now.1, if same { ". The picture of it is the same too. Some programs, mostly for drawing and 3D, take no mouse and no keys on this desktop: use their named menus and buttons then, a website that does the same, or a script" } else if blind { " in its words, but the picture of it did. Look at it" } else { "" }));
                    }
                    None if new.is_empty() => out.push(dive_types::py::head(&lines.join("\n"), controls::LONGEST).into()),
                    None => {}
                }
            }
        }
        Ok(out.join("\n"))
    }

    // --- the server ------------------------------------------------------------------------
    pub fn run(&mut self, tool: &str, args: &Map<String, Value>) -> Said {
        let a = |n: &str| args.get(n).filter(|v| !v.is_null()).map(str_).unwrap_or_default();
        let one = |s: String| vec![mcp::text(s)];
        match tool {
            "open" => self.open(&a("app"), &a("file")).map(one),
            "windows" => Ok(one(self.windows())),
            "read" => self.read(&a("window")).map(one),
            "look" => self.look(&a("window")).map(|(t, jpeg)| vec![mcp::text(t), mcp::picture(&jpeg)]),
            _ => {
                let steps = args.get("steps").and_then(Value::as_array).cloned().unwrap_or_default();
                let mut out = one(self.act(&a("window"), &steps)?);
                if args.get("look") == Some(&json!(true)) && let Ok((t, jpeg)) = self.look("") { out.extend([mcp::text(t), mcp::picture(&jpeg)]) }
                Ok(out)
            }
        }
    }
}
fn big(hwnd: isize) -> bool {
    apart::edge(hwnd).is_some_and(|e| e.2 - e.0 > 200 && e.3 - e.1 > 100) && !re!(r"(?i)^(?:loading|starting|splash)").is_match(&win::title(hwnd)).unwrap_or(false)
}
/// The steps of `act`, the same words for pages and for programs. on: how a thing is named there.
pub fn steps(on: &str, more: Value) -> Value {
    let text = |about: &str| json!({"type": "string", "description": about});
    let mut props = json!({
        "do": {"type": "string", "enum": ["click", "double", "right", "hover", "type", "keys", "choose", "scroll", "drag", "wait"]},
        "on": {"type": ["string", "integer"], "description": on},
        "text": text("type: the text to put in"),
        "replace": {"type": "boolean", "description": "type: write over what the field has"},
        "enter": {"type": "boolean", "description": "type: press Enter after it"},
        "option": text("choose: the entry, by its name"),
        "keys": text("keys: such as ctrl+s, tab, down. Several with spaces between them"),
        "times": {"type": "integer", "description": "keys: how often"},
        "x": {"type": "number", "description": "A place in the last picture, for what has no name"}, "y": {"type": "number"},
        "to": {"type": ["string", "integer", "array"], "items": {"type": "number"}, "description": "drag: where to, named like on, or [x, y]"},
        "path": {"type": "array", "items": {"type": "array", "items": {"type": "number"}}, "description": "drag: all points [x, y] to draw through"},
        "dy": {"type": "number", "description": "scroll: pixels down, negative is up"},
        "hold": text("Keys held meanwhile, such as shift"),
        "for": text("wait: until this text is there. For a button that is disabled now, name it in on instead"),
        "seconds": {"type": "number", "description": "wait: at most this long, up to 900"},
    });
    if let (Some(p), Some(m)) = (props.as_object_mut(), more.as_object()) { p.extend(m.clone()) }
    json!({"type": "array", "items": {"type": "object", "properties": props, "required": ["do"]}, "description": "All steps you can foresee, in order. They stop at the first that does not work"})
}
pub fn tools() -> Vec<Tool> {
    let text = |about: &str| json!({"type": "string", "description": about});
    let window = text("Its title, as desk windows shows it. Left out: the one in front");
    vec![
        ("open", "Starts an installed program on your own desktop, which the user does not see, and reads its window. With a file it opens that file.", json!({"app": text("Its name, such as Blender. Left out: whatever opens such a file"), "file": text("Full path of a file to open in it")}), 0),
        ("windows", "The windows on your own desktop.", json!({}), 0),
        ("read", "What is in a window: controls, values, text. Each control is written as it has to be named: button \"Save\"", json!({"window": window}), 0),
        ("look", "A picture of a window. For drawings, layouts and programs that say little in words.", json!({"window": window}), 0),
        ("act", "Works a window on your own desktop, several steps in one call, and tells what changed. Example: [{\"do\":\"type\",\"on\":\"edit \\\"Name\\\"\",\"text\":\"Lamp\"},{\"do\":\"click\",\"on\":\"button \\\"Save\\\"\"}]",
            json!({"steps": steps("The control exactly as desk read shows it, such as button \"Next\"", json!({})), "window": window, "look": {"type": "boolean", "description": "Also give a picture after it"}}), 1),
    ]
}
/// One message per line in, one answer per line out, until the other side closes.
pub fn serve() {
    let (all, mut bench) = (tools(), None);
    let mut out = std::io::stdout();
    for line in std::io::stdin().lock().split(b'\n') {
        let Ok(line) = line else { break };
        let Ok(message) = serde_json::from_slice::<Value>(&line) else { continue };
        let reply = mcp::answer(&message, "desk", &all, |tool, args| {
            if bench.is_none() { bench = Some(Bench::new().map_err(|e| e.message())?) }
            bench.as_mut().ok_or("It did not start")?.run(tool, args)
        });
        let Some(reply) = reply else { continue };
        if out.write_all((dumps(&reply) + "\n").as_bytes()).and_then(|_| out.flush()).is_err() { break }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn files_are_only_opened_as_copies_and_saved_where_it_was_judged() {
        let typed = ["C:\\job\\Offer.odt".to_string()];
        let (save, press) = (|held: &str| Files::Save(Some(held.into())), |on: &str| json!({"do": "click", "on": on}));
        let goes = |f: Files, s: Value| f.no(&s, &typed, "C:\\job").is_none();
        for s in [press("button \"Cancel\""), json!({"do": "keys", "keys": "escape"})] { assert!(goes(Files::Open, s.clone()) && goes(save("x"), s.clone()), "{s}") }
        for s in [json!({"do": "type", "on": "edit \"File name:\"", "text": "C:\\Users\\Test\\report.odt"}), press("button \"Open\""), press("item \"report.odt\""), json!({"do": "keys", "keys": "enter"})] { assert!(!goes(Files::Open, s.clone()), "{s}") }
        assert!(goes(save("Untitled 1"), json!({"do": "type", "text": "C:\\job\\x.odt"})) && !goes(save("Untitled 1"), json!({"do": "type", "text": "x.odt"})));
        for held in ["C:\\job\\Offer.odt", "c:\\job\\offer", "C:\\job\\Offer.pdf"] { assert!(goes(save(held), press("button \"Save\"")), "{held}") }
        for held in ["Offer.odt", "report", "C:\\Users\\Test\\Offer.odt", ""] { assert!(!goes(save(held), press("button \"Save\"")), "{held}") }
        assert!(!goes(save("C:\\job\\Offer.odt"), json!({"do": "double", "on": "item \"report.odt\""})));
    }
    #[test]
    fn a_file_that_came_from_elsewhere_is_not_written_over() {
        let ours = ["offer".to_string()];
        for t in ["Offer.odt — LibreOffice Writer", "Untitled 1 — LibreOffice Writer", "Untitled - paint.net v5.1.9", "New document 1 - Inkscape", "[Untitled]-1.0 (RGB color, 1 layer)"] { assert_eq!(stranger(t, &ours), None, "{t}") }
        assert_eq!(stranger("Tax 2026.xlsx — LibreOffice Calc", &ours), Some("Tax 2026.xlsx"));
        for s in [json!({"keys": "ctrl+s"}), json!({"on": "button \"Save\""}), json!({"on": "menuitem \"Save Ctrl+S\""})] { assert!(saves(&s), "{s}") }
        for s in [json!({"keys": "ctrl+shift+s"}), json!({"on": "menuitem \"Save As...\""}), json!({"on": "button \"Safe\""})] { assert!(!saves(&s), "{s}") }
    }
}
