//! The mouse, the keyboard, windows and apps of Windows.
use crate::hands::{Device, for_sound, mine, since_theirs, typed, way_free};
use crate::light;
use crate::screen;
use crate::text;
use crate::win::{self, Held, h};
use dive_types::{Area, Fault, Result};
use parking_lot::Mutex;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute};
use windows::Win32::Security::*;
use windows::Win32::System::Registry::*;
use windows::Win32::System::RemoteDesktop::{WTS_CURRENT_SESSION, WTS_SESSIONSTATE_LOCK, WTSFreeMemory, WTSINFOEXW, WTSQuerySessionInformationW, WTSSessionInfoEx};
use windows::Win32::System::SystemInformation::GetTickCount;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::HSTRING;

pub use windows::Win32::UI::Input::KeyboardAndMouse::INPUT as Input;

const EXTENDED: [u16; 12] = [0x2E, 0x2D, 0x24, 0x23, 0x21, 0x22, 0x26, 0x28, 0x25, 0x27, 0x5B, 0x5D];
/// Why a key that is for the whole PC is not pressed while they use the keyboard.
pub const NOT_YOURS: &str = "they are using the keyboard, so the Windows key is not yours now. Use open or focus instead";

pub const BLOCKED: &str = "Windows blocked the input";

/// Names of keys that only this system has.
pub fn named(_name: &str) -> Option<u16> { None }
/// The key that has this letter, and whether Shift belongs to it.
pub fn scan(unit: u16) -> Option<(u16, bool)> {
    let code = unsafe { VkKeyScanW(unit) };
    (code != -1).then_some((code as u16 & 0xFF, (code >> 8) & 1 == 1))
}
/// What to press for what was asked for. Models and rules write keys the way Windows has them.
pub fn meant(codes: Vec<u16>, _front: isize) -> Vec<u16> { codes }
/// Does what no key does. Windows has one for all.
pub fn instead(_codes: &[u16], _front: isize) -> Option<Result> { None }
/// The same for keys that are held during a click or a drag.
pub fn held(codes: Vec<u16>, _drags: bool) -> Vec<u16> { codes }
/// Whether these keys are for the whole PC and not for a window.
pub fn whole_pc(codes: &[u16]) -> bool { codes.iter().any(|c| matches!(c, 0x5B | 0x5C)) }

// --- what is sent ------------------------------------------------------------------
/// Marks the keys that Dive presses itself.
pub const OURS: usize = 0x4449_5646;
pub fn key(vk: u16, up: bool) -> INPUT {
    let flags = KEYBD_EVENT_FLAGS(if up { 2 } else { 0 } | if EXTENDED.contains(&vk) { 1 } else { 0 });
    let scan = unsafe { MapVirtualKeyW(vk as u32, MAPVK_VK_TO_VSC) } as u16;
    INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: VIRTUAL_KEY(vk), wScan: scan, dwFlags: flags, time: 0, dwExtraInfo: OURS } } }
}
fn letter(unit: u16, up: bool) -> INPUT {
    INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: VIRTUAL_KEY(0), wScan: unit, dwFlags: KEYBD_EVENT_FLAGS(if up { 6 } else { 4 }), time: 0, dwExtraInfo: OURS } } }
}
/// A letter that no key has to stand for.
pub fn letters(ch: char, out: &mut Vec<INPUT>) {
    for unit in ch.encode_utf16(&mut [0; 2]) { out.extend([letter(*unit, false), letter(*unit, true)]) }
}
pub(crate) fn mouse(flags: u32, data: i32, dx: i32, dy: i32) -> INPUT {
    INPUT { r#type: INPUT_MOUSE, Anonymous: INPUT_0 { mi: MOUSEINPUT { dx, dy, mouseData: data as u32, dwFlags: MOUSE_EVENT_FLAGS(flags), time: 0, dwExtraInfo: 0 } } }
}
fn buttons(button: &str) -> (u32, u32) {
    match button { "right" => (8, 16), "middle" => (32, 64), _ => (2, 4) }
}
/// A button of the mouse goes down, or comes up.
pub fn button(name: &str, up: bool) -> INPUT {
    let (press, release) = buttons(name);
    mouse(if up { release } else { press }, 0, 0, 0)
}
/// The mouse moves there, as a real one does. desktop: left, top, width and height of all screens together.
pub fn moved(x: f64, y: f64, desktop: (i32, i32, i32, i32)) -> INPUT {
    let (dx, dy) = absolute(x, y, desktop);
    mouse(0x0001 | 0x4000 | 0x8000, 0, dx, dy)
}
/// So many notches of the wheel, up from 0.
pub fn wheel(notches: i32) -> INPUT { mouse(0x0800, notches * 120, 0, 0) }
/// The first letter of a text as the key that has it. A browser calls a letter without a key "Unidentified", and a table on a page starts to edit a cell only at a key it knows.
/// None when their keyboard makes this letter in another way, or puts letters together first.
fn as_key(ch: char, layout: HKL, caps: bool) -> Option<Vec<INPUT>> {
    if !ch.is_ascii_graphic() || caps && ch.is_ascii_alphabetic() || matches!(layout.0 as usize & 0x3FF, 0x04 | 0x11 | 0x12) { return None } // Chinese, Japanese, Korean
    let at = unsafe { VkKeyScanExW(ch as u16, layout) } as u16;
    let (vk, shift) = (at & 0xFF, at >> 8);
    let dead = unsafe { MapVirtualKeyExW(vk as u32, MAPVK_VK_TO_CHAR, Some(layout)) } & 0x8000_0000 != 0;
    if at == u16::MAX || shift > 1 || dead { return None }
    let press = [key(vk, false), key(vk, true)];
    Some(if shift == 0 { press.into() } else { [key(0x10, false)].into_iter().chain(press).chain([key(0x10, true)]).collect() })
}
/// The same for a whole text: also the first letter after each Enter and Tab, which goes into the next cell or field.
pub fn typed_with_keys(text: &str, first: bool, caps: bool, front: isize) -> Vec<INPUT> {
    let layout = unsafe { GetKeyboardLayout(GetWindowThreadProcessId(HWND(front as *mut _), None)) };
    let (mut out, mut starts) = (vec![], first);
    for part in text.split_inclusive(['\n', '\t']) {
        let first = part.chars().next().filter(|_| starts).and_then(|c| Some((c, as_key(c, layout, caps)?)));
        match first {
            Some((c, keys)) => { out.extend(keys); out.extend(typed(&part[c.len_utf8()..])) }
            None => out.extend(typed(part)),
        }
        starts = part.ends_with(['\n', '\t']);
    }
    out
}
/// One letter as the keys that make it on their keyboard, for a window that asks which key it was. None: no key makes it.
pub fn strokes(ch: char, caps: bool, front: isize) -> Option<Vec<INPUT>> {
    let press = |vk: u16| vec![key(vk, false), key(vk, true)];
    if let Some(vk) = match ch { '\n' => Some(0x0D), '\t' => Some(0x09), ' ' => Some(0x20), _ => None } { return Some(press(vk)) }
    let ch = if !caps || !ch.is_alphabetic() { ch } else if ch.is_uppercase() { ch.to_lowercase().next()? } else { ch.to_uppercase().next()? };
    let layout = unsafe { GetKeyboardLayout(GetWindowThreadProcessId(HWND(front as *mut _), None)) };
    let at = unsafe { VkKeyScanExW(u16::try_from(ch as u32).ok()?, layout) } as u16;
    let (vk, with) = (at & 0xFF, at >> 8);
    if at == u16::MAX || with > 7 { return None }
    let held: Vec<u16> = [(2, 0x11), (4, 0x12), (1, 0x10)].iter().filter(|k| with & k.0 != 0).map(|k| k.1).collect();
    let mut out: Vec<INPUT> = held.iter().map(|k| key(*k, false)).chain(press(vk)).chain(held.iter().rev().map(|k| key(*k, true))).collect();
    if unsafe { MapVirtualKeyExW(vk as u32, MAPVK_VK_TO_CHAR, Some(layout)) } & 0x8000_0000 != 0 && with == 0 { out.extend(press(0x20)) } // an accent that waits for its letter
    Some(out)
}
/// Where an absolute mouse event points to. screen: left, top, width and height of all screens together.
pub fn absolute(x: f64, y: f64, screen: (i32, i32, i32, i32)) -> (i32, i32) {
    (((x - screen.0 as f64) * 65536.0 / screen.2 as f64) as i32 + 1, ((y - screen.1 as f64) * 65536.0 / screen.3 as f64) as i32 + 1)
}

/// Milliseconds since the PC started, and when anything last came from a mouse or a keyboard.
pub fn ticks() -> u32 { unsafe { GetTickCount() } }
pub fn last_input() -> Option<u32> {
    let mut last = LASTINPUTINFO { cbSize: size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
    unsafe { GetLastInputInfo(&mut last) }.as_bool().then_some(last.dwTime)
}
/// Whether this session is locked.
fn locked() -> bool {
    let (mut info, mut size) = (windows::core::PWSTR::null(), 0);
    // SAFETY: Windows makes room for what it tells, and it is given back below.
    unsafe {
        if WTSQuerySessionInformationW(None, WTS_CURRENT_SESSION, WTSSessionInfoEx, &mut info, &mut size).is_err() || info.is_null() { return false }
        let about = info.0.cast::<WTSINFOEXW>();
        let locked = size as usize >= size_of::<WTSINFOEXW>() && (*about).Level == 1 && (*about).Data.WTSInfoExLevel1.SessionFlags == WTS_SESSIONSTATE_LOCK as i32;
        WTSFreeMemory(about.cast());
        locked
    }
}
pub struct Real;
impl Device for Real {
    fn cursor(&self) -> (i32, i32) { win::cursor() }
    fn set_cursor(&self, x: i32, y: i32) { way_free(); unsafe { let _ = SetCursorPos(x, y); } }
    fn down(&self, vk: i32) -> bool { unsafe { GetAsyncKeyState(vk) as u16 & 0x8000 != 0 } }
    fn clicked(&self) -> bool { [1, 2, 4].map(|b| unsafe { GetAsyncKeyState(b) } != 0).contains(&true) }
    fn caps(&self) -> bool { unsafe { GetKeyState(0x14) & 1 != 0 } }
    fn send(&self, items: &[INPUT]) -> bool {
        if locked() && !items.iter().all(|i| i.r#type == INPUT_KEYBOARD && unsafe { i.Anonymous.ki.dwFlags.contains(KEYEVENTF_KEYUP) || for_sound(i.Anonymous.ki.wVk.0) }) { return false }
        if items.iter().any(|i| i.r#type == INPUT_MOUSE) { way_free() }
        since_theirs();
        let sent = unsafe { SendInput(items, size_of::<INPUT>() as i32) as usize == items.len() };
        mine(); // without looking again: the last input is this one now
        sent
    }
    fn quiet(&self) -> f64 { since_theirs() }
    fn fills(&self) -> bool { screen::filled() }
    fn sounds(&self) -> bool { win::sounds() }
    fn locked(&self) -> bool { locked() }
    fn lights(&self, on: bool) {
        static KEPT: Mutex<Vec<light::Keep>> = Mutex::new(vec![]);
        if !on { drop(KEPT.lock().pop()); return }
        KEPT.lock().push(light::Keep::on());
        light::wake();
    }
    fn desktop(&self) -> (i32, i32, i32, i32) {
        let [l, t, w, h] = [SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN].map(|n| unsafe { GetSystemMetrics(n) });
        (l, t, w.max(1), h.max(1))
    }
}

/// Wakes whoever waits: the first for good once it is stopped, the second once because the pause changed.
pub struct Bell { stopped: Held, changed: Held }
impl Bell {
    pub fn new() -> Self {
        let event = |manual| Held(unsafe { CreateEventW(None, manual, false, None) }.expect("Windows has an event left"));
        Self { stopped: event(true), changed: event(false) }
    }
    pub fn stop(&self) { unsafe { let _ = SetEvent(self.stopped.0); } }
    pub fn clear(&self) { unsafe { let _ = ResetEvent(self.stopped.0); } }
    pub fn change(&self) { unsafe { let _ = SetEvent(self.changed.0); } }
    /// Sleeps to the millisecond, and no longer than until somebody says stop.
    pub fn nap(&self, seconds: f64, or_changed: bool) {
        thread_local!(static TIMER: Option<Held> = unsafe { CreateWaitableTimerExW(None, None, CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, TIMER_ALL_ACCESS.0) }.ok().map(Held));
        if seconds <= 0.0 { return }
        TIMER.with(|t| {
            let Some(t) = t else { return std::thread::sleep(std::time::Duration::from_secs_f64(seconds)) };
            unsafe {
                if SetWaitableTimer(t.0, &-((seconds * 1e7) as i64).max(1), 0, None, None, false).is_err() { return std::thread::sleep(std::time::Duration::from_secs_f64(seconds)) }
                let all = [self.stopped.0, t.0, self.changed.0];
                WaitForMultipleObjects(&all[..if or_changed { 3 } else { 2 }], false, INFINITE);
            }
        });
    }
}

// --- windows and apps -------------------------------------------------
/// Moves a window to the screen with this work area. It keeps its size where that fits, and stays maximized if it was.
pub fn to_screen(hwnd: isize, area: Area) -> Result {
    let gone = |e: windows::core::Error| Fault::Failed(e.message());
    unsafe {
        let mut place = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
        GetWindowPlacement(h(hwnd), &mut place).map_err(gone)?;
        let full = place.showCmd == SW_SHOWMAXIMIZED.0 as u32;
        if full || IsIconic(h(hwnd)).as_bool() { let _ = ShowWindow(h(hwnd), SW_RESTORE); }
        let mut r = RECT::default();
        GetWindowRect(h(hwnd), &mut r).map_err(gone)?;
        let (wide, tall) = ((r.right - r.left).min(area.2 - area.0), (r.bottom - r.top).min(area.3 - area.1));
        for _ in 0..2 { // the second time corrects apps that resize themselves when the scaling changes
            SetWindowPos(h(hwnd), None, area.0 + (area.2 - area.0 - wide).div_euclid(2), area.1 + (area.3 - area.1 - tall).div_euclid(2), wide, tall, SWP_NOZORDER | SWP_NOACTIVATE).map_err(gone)?;
        }
        if full { let _ = ShowWindow(h(hwnd), SW_MAXIMIZE); }
    }
    Ok(())
}
pub fn to_front(hwnd: isize) {
    if crate::apart::here() { return crate::apart::activate(hwnd) }
    unsafe {
        if IsIconic(h(hwnd)).as_bool() { let _ = ShowWindow(h(hwnd), SW_RESTORE); }
        // Windows only lets the foreground thread hand focus over, so join it briefly.
        let (mine, other) = (GetCurrentThreadId(), GetWindowThreadProcessId(h(screen::front()), None));
        let _ = AttachThreadInput(mine, other, true);
        let _ = BringWindowToTop(h(hwnd));
        let _ = SetForegroundWindow(h(hwnd));
        let _ = AttachThreadInput(mine, other, false);
    }
}
/// Starts a program without a window of its own for its output.
pub fn run(exe: &str, args: &[&str]) -> Result {
    use std::os::windows::process::CommandExt;
    std::process::Command::new(exe).args(args).creation_flags(0x08000000).spawn().map(drop).map_err(|e| Fault::Failed(e.to_string()))
}
/// What a double click on it would do. _quiet: it stays behind what they have in front, where the system can do that.
pub fn start(what: &str, _quiet: bool) -> Result {
    win::start(what).map_err(|e| Fault::Failed(e.message()))
}
/// Starts an app by what Windows calls it.
pub fn launch(id: &str, quiet: bool) -> Result { start(&format!("shell:AppsFolder\\{id}"), quiet) }
/// Opens a page in a window of its own, where the browser can be told to. None: it cannot.
pub fn open_apart(url: &str) -> Option<Result> {
    browser().filter(|b| takes_windows(b)).map(|exe| run(&exe, &["--new-window", url]))
}
/// Opens a page that Dive made, in the browser. Whatever else is set up to open such files, an editor for example, is passed over.
pub fn show(path: &str) -> Result {
    match browser() {
        Some(exe) => {
            let full = std::path::absolute(path).map(|p| p.to_string_lossy().into_owned()).unwrap_or(path.into());
            run(&exe, &[&format!("file:///{}", text::quote(&full.replace('\\', "/")))])
        }
        None => start(path, false),
    }
}
/// Whether a window belongs to the app with this name, in small letters.
pub fn is_app(hwnd: isize, name: &str) -> bool { process_name(hwnd) == name }
/// Whether this browser can be told to open a page in a window of its own.
fn takes_windows(exe: &str) -> bool {
    ["chrome", "msedge", "brave", "vivaldi", "opera", "thorium", "chromium", "firefox", "librewolf", "waterfox", "zen"].iter().any(|b| win::stem(exe).contains(b))
}
/// Windows somebody would call one: with a title, on this desktop, not a tool window like our own.
pub fn windows() -> Vec<(isize, String)> {
    win::all().into_iter().filter_map(|hwnd| unsafe {
        if !IsWindowVisible(h(hwnd)).as_bool() || GetWindow(h(hwnd), GW_OWNER).is_ok_and(|o| !o.is_invalid()) { return None }
        if GetWindowLongW(h(hwnd), GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW.0 != 0 { return None }
        let title = win::title(hwnd);
        if title.is_empty() { return None }
        let mut cloaked = 0u32;
        let _ = DwmGetWindowAttribute(h(hwnd), DWMWA_CLOAKED, &mut cloaked as *mut u32 as _, 4);
        (cloaked == 0 && win::class(hwnd) != "Progman").then_some((hwnd, title))
    }).collect()
}
/// The programs that show a window, front first. Each also goes by the end of its title, which has the name people know: "msedge" is Microsoft Edge.
pub fn running() -> Vec<String> {
    let mut out: Vec<String> = vec![];
    for (hwnd, title) in windows() {
        for name in [process_name(hwnd), title.rsplit(" - ").next().unwrap_or("").replace('\u{200b}', "").to_lowercase()] {
            if !name.is_empty() && name.chars().count() < 40 && !out.contains(&name) { out.push(name) }
        }
    }
    out
}
/// The front window of the program with this name.
pub fn window_of(name: &str) -> Option<isize> { windows().into_iter().find(|w| is_app(w.0, name)).map(|w| w.0) }
/// The title of the window they were in before this one.
pub fn before() -> Option<String> {
    let front = screen::front();
    windows().into_iter().find(|w| w.0 != front && !unsafe { IsIconic(h(w.0)) }.as_bool()).map(|w| w.1)
}
/// Every app in the start menu: its name in small letters, what Windows calls it, and the item itself. Asked from the shell: that takes milliseconds, where PowerShell took a second.
fn each_app(take: &mut dyn FnMut(String, String, IShellItem)) -> windows::core::Result<()> {
    use windows::Win32::System::Com::*;
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE);
        let folder: IShellItem = SHGetKnownFolderItem(&FOLDERID_AppsFolder, KF_FLAG_DEFAULT, None)?;
        let all: IEnumShellItems = folder.BindToHandler(None, &BHID_EnumItems)?;
        let read = |i: &IShellItem, how| -> Option<String> {
            let p = i.GetDisplayName(how).ok()?;
            let s = p.to_string().ok();
            CoTaskMemFree(Some(p.0 as _));
            s
        };
        loop {
            let (mut some, mut n) = ([const { None }; 32], 0);
            let _ = all.Next(&mut some, Some(&mut n));
            if n == 0 { return Ok(()) }
            for i in some.into_iter().flatten() {
                let (Some(name), Some(id)) = (read(&i, SIGDN_NORMALDISPLAY), read(&i, SIGDN_PARENTRELATIVEPARSING)) else { continue };
                let name = name.to_lowercase();
                if !name.is_empty() { take(name, id, i) }
            }
        }
    }
}
/// Every app in the start menu as (name in small letters, what Windows calls it).
pub fn installed() -> windows::core::Result<Vec<(String, String)>> {
    let mut out: Vec<(String, String)> = vec![];
    each_app(&mut |name, id, _| match out.iter_mut().find(|a| a.0 == name) { Some(a) => a.1 = id, None => out.push((name, id)) })?;
    Ok(out)
}
/// The program file behind each app, with what it is started with. Apps from the store have none: only Windows itself can start those.
pub fn programs() -> windows::core::Result<Vec<(String, String, String)>> {
    use windows::Win32::Storage::EnhancedStorage::{PKEY_Link_Arguments, PKEY_Link_TargetParsingPath};
    let mut out = vec![];
    each_app(&mut |_, id, item| unsafe {
        let Ok(item) = windows::core::Interface::cast::<IShellItem2>(&item) else { return };
        let read = |key| -> Option<String> {
            let p = item.GetString(key).ok()?;
            let s = p.to_string().ok();
            windows::Win32::System::Com::CoTaskMemFree(Some(p.0 as _));
            s
        };
        if let Some(exe) = read(&PKEY_Link_TargetParsingPath).filter(|e| e.to_lowercase().ends_with(".exe")) { out.push((id, exe, read(&PKEY_Link_Arguments).unwrap_or_default())) }
    })?;
    Ok(out)
}
/// The program that opens files of this kind, ".ods" for example.
pub fn opens(ext: &str) -> Option<String> {
    let (ext, mut n) = (HSTRING::from(ext), 1024u32);
    let mut buf = vec![0u16; n as usize];
    unsafe { AssocQueryStringW(ASSOCF_NONE, ASSOCSTR_EXECUTABLE, &ext, windows::core::w!("open"), Some(windows::core::PWSTR(buf.as_mut_ptr())), &mut n) }.ok().ok()?;
    Some(String::from_utf16_lossy(&buf[..(n as usize).saturating_sub(1)])).filter(|p| std::path::Path::new(p).is_file())
}
fn registry(root: HKEY, path: &str, value: &str) -> Option<String> {
    let (path, value, mut n) = (HSTRING::from(path), HSTRING::from(value), 0u32);
    unsafe {
        RegGetValueW(root, &path, &value, RRF_RT_REG_SZ, None, None, Some(&mut n)).ok().ok()?;
        let mut buf = vec![0u16; n as usize / 2 + 1];
        n = buf.len() as u32 * 2;
        RegGetValueW(root, &path, &value, RRF_RT_REG_SZ, None, Some(buf.as_mut_ptr() as _), Some(&mut n)).ok().ok()?;
        let end = buf.iter().position(|c| *c == 0).unwrap_or(buf.len());
        Some(String::from_utf16_lossy(&buf[..end]))
    }
}
/// The program that opens web addresses, or None.
pub fn browser() -> Option<String> {
    let kind = registry(HKEY_CURRENT_USER, r"Software\Microsoft\Windows\Shell\Associations\UrlAssociations\https\UserChoice", "ProgId")?;
    let line = registry(HKEY_CLASSES_ROOT, &format!(r"{kind}\shell\open\command"), "")?;
    let exe = match line.strip_prefix('"') { Some(rest) => rest.split('"').next()?, None => line.split(' ').next()? };
    std::path::Path::new(exe).exists().then(|| exe.to_string())
}
/// "discord" for discord.exe. Empty when Windows will not say.
pub fn process_name(hwnd: isize) -> String {
    match win::pid(hwnd) { 0 => String::new(), p => win::program(p) }
}
/// True when the window runs as administrator and we do not, so input would be dropped.
pub fn is_elevated(hwnd: isize) -> bool {
    static ADMIN: std::sync::LazyLock<bool> = std::sync::LazyLock::new(|| unsafe { IsUserAnAdmin() }.as_bool());
    if *ADMIN { return false }
    let asked = || -> windows::core::Result<bool> {
        unsafe {
            let p = Held(OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, win::pid(hwnd))?);
            let mut token = HANDLE::default();
            OpenProcessToken(p.0, TOKEN_QUERY, &mut token)?;
            let token = Held(token);
            let (mut e, mut n) = (TOKEN_ELEVATION::default(), 0);
            GetTokenInformation(token.0, TokenElevation, Some(&mut e as *mut _ as _), size_of::<TOKEN_ELEVATION>() as u32, &mut n)?;
            Ok(e.TokenIsElevated != 0)
        }
    };
    asked().unwrap_or_else(|e| e.code() == E_ACCESSDENIED)
}
