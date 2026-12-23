//! What else of this PC the core and quiet.rs look at.
use std::sync::Arc;

use dive_desk::controls::Controls;
use dive_types::re;
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, GetWindowTextW, IsWindow, SM_SWAPBUTTON, SW_SHOWNORMAL};
use windows::core::{HSTRING, w};

use crate::keys;

/// What a window shows, as text. Made on the thread that uses it.
pub type Read = Box<dyn FnMut(isize, &str) -> String>;

/// `Pc::default()` is a pretend one that shows and changes nothing, `Pc::real` is this PC.
#[derive(Clone)]
pub struct Pc {
    /// Whether Claude Code is installed.
    pub has_claude: Arc<dyn Fn() -> bool + Send + Sync>,
    /// Whether there is a key for OpenRouter.
    pub has_key: Arc<dyn Fn() -> bool + Send + Sync>,
    /// Whether another app is recording.
    pub on_a_call: Arc<dyn Fn() -> bool + Send + Sync>,
    /// Whether something fills the screen they look at, such as a game, a film or a presentation.
    pub busy: Arc<dyn Fn() -> bool + Send + Sync>,
    /// Steps back while nobody needs Dive (true), and comes back.
    pub rest: Arc<dyn Fn(bool) + Send + Sync>,
    /// (what the settings keep, what is shown)
    pub microphones: Arc<dyn Fn() -> Vec<(String, String)> + Send + Sync>,
    /// Installed apps by name.
    pub apps: Arc<dyn Fn() -> Vec<String> + Send + Sync>,
    pub is_window: Arc<dyn Fn(isize) -> bool + Send + Sync>,
    pub reader: Arc<dyn Fn() -> Read + Send + Sync>,
    /// Opens a file or folder with whatever opens such files.
    pub open_file: Arc<dyn Fn(&str) + Send + Sync>,
    /// Opens a page of a site in the browser.
    pub open_page: Arc<dyn Fn(&str) + Send + Sync>,
    /// Whether a key is down.
    pub down: Arc<dyn Fn(u16) -> bool + Send + Sync>,
    /// The main mouse button: whether it is down, and whether it was pressed since this was asked last.
    pub button: Arc<dyn Fn() -> (bool, bool) + Send + Sync>,
    /// Hear about keys from the keyboard itself. Otherwise only Core::key tells about them.
    pub keys: bool,
}
impl Default for Pc {
    fn default() -> Self {
        Self {
            has_claude: Arc::new(|| false), has_key: Arc::new(|| false), on_a_call: Arc::new(|| false), busy: Arc::new(|| false), rest: Arc::new(|_| ()), microphones: Arc::new(Vec::new), apps: Arc::new(Vec::new), is_window: Arc::new(|_| false),
            reader: Arc::new(|| Box::new(|_, _| String::new())), open_file: Arc::new(|_| ()), open_page: Arc::new(|_| ()), down: Arc::new(|_| false), button: Arc::new(|| (false, false)), keys: false,
        }
    }
}
impl Pc {
    pub fn real(hands: Arc<dive_desk::hands::Hands>) -> Self {
        Self {
            has_claude: Arc::new(dive_agent::has_claude),
            has_key: Arc::new(|| !dive_models::keystore::load().is_empty()),
            on_a_call: Arc::new(dive_words::judge::on_a_call),
            busy: Arc::new(dive_desk::screen::filled),
            rest: Arc::new(dive_models::ease::me),
            microphones: Arc::new(dive_ears::mic::microphones),
            apps: Arc::new(move || hands.apps()),
            is_window: Arc::new(|hwnd| unsafe { IsWindow(Some(HWND(hwnd as _))) }.as_bool()),
            reader: Arc::new(|| {
                let mut ui = None;
                Box::new(move |hwnd, _| read_window(&mut ui, hwnd))
            }),
            open_file: Arc::new(start),
            open_page: Arc::new(|url| { dive_models::signin::open_browser(url); }),
            down: Arc::new(keys::down),
            button: Arc::new(|| {
                let now = unsafe { GetAsyncKeyState(if GetSystemMetrics(SM_SWAPBUTTON) != 0 { 2 } else { 1 }) } as u16;
                (now & 0x8000 != 0, now & 1 != 0)
            }),
            keys: true,
        }
    }
}

fn start(path: &str) {
    unsafe { ShellExecuteW(None, w!("open"), &HSTRING::from(path), None, None, SW_SHOWNORMAL) };
}

/// What a window shows, as text, without bringing it to the front. What they typed into fields stays out, because this text goes to a model.
fn read_window(ui: &mut Option<Controls>, hwnd: isize) -> String {
    let window = HWND(hwnd as _);
    if !unsafe { IsWindow(Some(window)) }.as_bool() {
        return "This window has been closed.".into();
    }
    let mut title = [0u16; 512];
    let long = unsafe { GetWindowTextW(window, &mut title) }.max(0) as usize;
    if ui.is_none() {
        *ui = Controls::new().ok();
    }
    // it is busy, or does not say
    let all = ui.as_ref().and_then(|ui| ui.read(hwnd, "", "").ok()).unwrap_or_default();
    format!("Title: {}\n{}", String::from_utf16_lossy(&title[..long]), only_labels(&all))
}
/// The rows of Controls::read, without its first lines, the long texts after them, and what stands in fields.
pub fn only_labels(all: &str) -> String {
    let rows = all.split_once("Window:  ()\n").map_or("", |x| x.1);
    let rows = rows.split("\n\nText in ").next().unwrap_or("").trim_end_matches("\n(cut off here)");
    if rows == "This window does not describe what is in it" {
        return String::new();
    }
    re!(r#"(?m)^((?:edit|combobox) "[^"\n]*"(?: #\d+)?).*$"#).replace_all(rows, "$1").into_owned()
}
