//! The programs of a background job on Windows: which are closed to it, how one starts, and which of its windows is what.
use crate::bench::Files;
use crate::win::{self, h};
use dive_types::re;
use std::os::windows::process::CommandExt;
use std::process::{Child, Command, Stdio};
use windows::Win32::Graphics::Gdi::{RDW_ALLCHILDREN, RDW_FRAME, RDW_INVALIDATE, RedrawWindow};
use windows::Win32::UI::WindowsAndMessaging::*;

pub const BLIND: &str = ". The picture of it is the same too. Some programs, mostly for drawing and 3D, take no mouse and no keys on this desktop: use their named menus and buttons then, a website that does the same, or a script";
/// Why an app without a program of its own is not opened.
pub fn only_there(app: &str) -> String { format!("{app} is an app that Windows only opens on the user's own desktop. Use its website with the web tools, or another program") }

/// Browsers, chat, music and games, tools of Windows itself, and editors that bring back the user's own open files. Why they are not started here, and what to do instead.
pub fn closed(program: &str) -> Option<&'static str> {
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

/// Which window for files this is, if it is one.
pub fn files_of(hwnd: isize, title: &str) -> Option<Files> {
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
/// A program that was started.
pub struct Started(Child);
impl Started {
    pub fn ended(&mut self) -> bool { matches!(self.0.try_wait(), Ok(Some(_))) }
}
/// Starts one with this file. office: where LibreOffice keeps a profile of its own, or it would join the one that the user has open.
pub fn starts(exe: &str, args: &str, office: Option<&str>, file: &str) -> std::io::Result<Started> {
    let mut c = Command::new(exe);
    if !args.is_empty() { c.raw_arg(args); }
    if let Some(scratch) = office { c.arg(format!("-env:UserInstallation=file:///{}/office", crate::text::quote(&scratch.replace('\\', "/")))).args(["--norestore", "--nologo", "--nofirststartwizard"]); }
    if !file.is_empty() { c.arg(file); }
    c.current_dir(std::path::Path::new(exe).parent().unwrap_or(std::path::Path::new("C:\\"))).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    c.spawn().map(Started)
}
/// Some programs only paint what they believe is new.
pub fn repaint(hwnd: isize) { unsafe { let _ = RedrawWindow(Some(h(hwnd)), None, None, RDW_INVALIDATE | RDW_ALLCHILDREN | RDW_FRAME); } }
/// The window a dialog belongs to.
pub fn owner(hwnd: isize) -> Option<isize> { unsafe { GetWindow(h(hwnd), GW_OWNER) }.ok().map(|o| o.0 as isize) }
pub fn alive(hwnd: isize) -> bool { unsafe { IsWindow(Some(h(hwnd))) }.as_bool() }
/// A menu or an opened list has a small window of its own.
pub fn is_menu(hwnd: isize) -> bool { win::title(hwnd).is_empty() || win::class(hwnd) == "#32768" }
/// Whether Enter presses the main button of this window.
pub fn main_button(hwnd: isize) -> bool { win::class(hwnd) == "#32770" }
/// A panel that takes the folder apart from the name. Those of Windows take both in one field.
pub fn types_path(_hwnd: isize, _text: &str) -> Option<Result<String, String>> { None }
/// On a desktop of their own programs take keys.
pub fn types(_hwnd: isize, _text: &str) -> Option<Result<(), String>> { None }
pub fn presses(_hwnd: isize, _combo: &str) -> Option<Result<(), String>> { None }
