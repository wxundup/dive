//! What else of this PC the core and quiet.rs look at.
use std::sync::Arc;

use dive_desk::controls::Controls;
use dive_glass::notes::has_font;
use dive_types::{Element, Value, re};
use dive_words::access::Frame;

use crate::allowed;
use crate::field::{self, Field};
use crate::fonts::Came;
use crate::keys;
use crate::post::chat::{Chat, Window};
use crate::post::make::{Here, Nobody, Outside};

#[cfg_attr(windows, path = "pc_win.rs")]
#[cfg_attr(target_os = "macos", path = "pc_mac.rs")]
mod os;

/// Font names, and what came of each.
pub type Fonts = dyn Fn(&[&str]) -> Vec<Came> + Send + Sync;
/// What a window shows, as text. Made on the thread that uses it.
pub type Read = Box<dyn FnMut(isize, &str) -> String>;

/// What the hands do not do, because no model asks for it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Input {
    /// a mouse button goes down (true) or comes up
    Button(&'static str, bool),
    /// the wheel sideways, to the right when more than 0
    Across(i32),
    /// caps lock and its like
    Tap(u16),
}

/// `Pc::default()` is a pretend one that shows and changes nothing, `Pc::real` is this PC.
#[derive(Clone)]
pub struct Pc {
    /// Whether Claude Code is installed.
    pub has_claude: Arc<dyn Fn() -> bool + Send + Sync>,
    /// Whether there is a key for OpenRouter.
    pub has_key: Arc<dyn Fn() -> bool + Send + Sync>,
    /// Whether another app is recording.
    pub on_a_call: Arc<dyn Fn() -> bool + Send + Sync>,
    /// Tells how loud the others on a call are, 0 to 1. Made on the thread that uses it.
    pub others: Option<Arc<dyn Fn() -> Box<dyn FnMut() -> f32> + Send + Sync>>,
    /// Whether something fills the screen they look at, such as a game, a film or a presentation.
    pub busy: Arc<dyn Fn() -> bool + Send + Sync>,
    /// Steps back while nobody needs Dive (true), and comes back.
    pub rest: Arc<dyn Fn(bool) + Send + Sync>,
    /// What the system still keeps from Dive, see allowed.rs, and what asks for one of those.
    pub allowed: Arc<dyn Fn() -> Value + Send + Sync>,
    pub allow: Arc<dyn Fn(&str) + Send + Sync>,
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
    pub input: Arc<dyn Fn(Input) + Send + Sync>,
    pub frame: Arc<dyn Fn(isize, Frame) + Send + Sync>,
    /// What can be clicked on the taskbar.
    pub bar: Arc<dyn Fn() -> Vec<Element> + Send + Sync>,
    /// The text around the cursor.
    pub field: Arc<dyn Fn() -> Field + Send + Sync>,
    /// How many keys they pressed themselves so far.
    pub touched: Arc<dyn Fn() -> u64 + Send + Sync>,
    /// Seconds since they used the mouse or the keyboard.
    pub idle: Arc<dyn Fn() -> f64 + Send + Sync>,
    /// Gets the fonts of these names, for Dive's own writing.
    pub fonts: Arc<Fonts>,
    /// Whether Dive starts with Windows, and what changes that.
    pub starts: Arc<dyn Fn() -> bool + Send + Sync>,
    pub start: Arc<dyn Fn(bool) + Send + Sync>,
    /// The window of a messaging app. Made on the thread that uses it.
    pub chat: Arc<dyn Fn(isize) -> Box<dyn Chat> + Send + Sync>,
    /// What builds things and keeps them.
    pub outside: Arc<dyn Outside>,
    /// Hear about keys from the keyboard itself. Otherwise only Core::key tells about them.
    pub keys: bool,
}
impl Default for Pc {
    fn default() -> Self {
        Self {
            has_claude: Arc::new(|| false), has_key: Arc::new(|| false), on_a_call: Arc::new(|| false), others: None, busy: Arc::new(|| false), rest: Arc::new(|_| ()), allowed: Arc::new(|| Value::Null), allow: Arc::new(|_| ()), microphones: Arc::new(Vec::new), apps: Arc::new(Vec::new), is_window: Arc::new(|_| false),
            reader: Arc::new(|| Box::new(|_, _| String::new())), open_file: Arc::new(|_| ()), open_page: Arc::new(|_| ()), down: Arc::new(|_| false), button: Arc::new(|| (false, false)), keys: false,
            input: Arc::new(|_| ()), frame: Arc::new(|_, _| ()), bar: Arc::new(Vec::new), field: Arc::new(Field::default), touched: Arc::new(|| 0),
            idle: Arc::new(|| 0.0), fonts: Arc::new(|all| all.iter().map(|n| if has_font(n) { Came::There } else { Came::No }).collect()), starts: Arc::new(|| false), start: Arc::new(|_| ()), chat: Arc::new(|_| Box::new(Gone)), outside: Arc::new(Nobody),
        }
    }
}
impl Pc {
    pub fn real(hands: Arc<dive_desk::hands::Hands>) -> Self {
        let opens = hands.clone();
        Self {
            has_claude: Arc::new(dive_agent::has_claude),
            has_key: Arc::new(|| !dive_models::keystore::load().is_empty()),
            on_a_call: Arc::new(dive_words::judge::on_a_call),
            others: Some(Arc::new(|| { let mut m = dive_ears::call::Meter::new(|| dive_words::judge::callers().collect()); Box::new(move || m.level()) })),
            busy: Arc::new(dive_desk::screen::filled),
            rest: Arc::new(dive_models::ease::me),
            allowed: Arc::new(allowed::now),
            allow: Arc::new(allowed::ask),
            microphones: Arc::new(dive_ears::mic::microphones),
            apps: Arc::new(move || hands.apps()),
            is_window: Arc::new(os::is_window),
            reader: Arc::new(reader),
            open_file: Arc::new(os::start),
            open_page: Arc::new(|url| { dive_models::signin::open_browser(url); }),
            down: Arc::new(keys::down),
            button: Arc::new(os::button),
            input: Arc::new(os::input),
            frame: Arc::new(os::frame),
            bar: Arc::new(os::bar),
            field: Arc::new(field::around),
            touched: Arc::new(|| keys::THEIRS.load(std::sync::atomic::Ordering::Relaxed)),
            idle: Arc::new(dive_desk::hands::since_theirs),
            fonts: Arc::new(|all| crate::fonts::there(all, &dive_types::home().join("data").join("fonts"))),
            starts: Arc::new(dive_desk::logon::starts),
            start: Arc::new(|on| { let _ = dive_desk::logon::start(on); }), // the switch then shows what is so
            chat: Arc::new(|hwnd| Box::new(Window::real(hwnd, reader()))),
            outside: Arc::new(Here { open: Arc::new(move |name| { let _ = opens.open_app(name); }) }),
            keys: true,
        }
    }
}

/// A messaging window that is not there.
struct Gone;
impl Chat for Gone {
    fn glance(&mut self) -> Option<String> { None }
    fn look(&mut self) -> Option<dive_types::View> { None }
    fn open(&mut self, _: &str) -> dive_types::Result { dive_types::failed("there is no window") }
    fn send(&mut self, _: &str, _: &str) -> dive_types::Result { dive_types::failed("there is no window") }
}
/// Reads windows, also those that others cover.
fn reader() -> Read {
    let (mut ui, mut awake) = (None, None);
    Box::new(move |hwnd, _| {
        dive_desk::beside::stay_awake(hwnd, &mut awake);
        read_window(&mut ui, hwnd)
    })
}
/// What a window shows, as text, without bringing it to the front. What they typed into fields stays out, because this text goes to a model.
fn read_window(ui: &mut Option<Controls>, hwnd: isize) -> String {
    if !os::is_window(hwnd) {
        return "This window has been closed.".into();
    }
    let title = dive_desk::win::title(hwnd);
    if ui.is_none() {
        *ui = Controls::new().ok();
    }
    // it is busy, or does not say
    let all = ui.as_ref().and_then(|ui| ui.read(hwnd, "", "").ok()).unwrap_or_default();
    format!("Title: {title}\n{}", only_labels(&all))
}
/// The rows of Controls::read, without its first lines and what stands in fields. The long texts after them stay out too, because a page says there what was typed into it.
/// Only a window that has no other words, such as a terminal, is known by its text.
pub fn only_labels(all: &str) -> String {
    let all = all.split_once("Window:  ()\n").map_or("", |x| x.1).trim_end_matches("\n(cut off here)");
    let (rows, texts) = all.split_once("\nText in ").unwrap_or((all, ""));
    let rows = rows.trim_end_matches('\n');
    if texts.starts_with("document") && !rows.lines().any(|l| l.starts_with("text \"")) {
        return format!("{rows}\n{}", texts.split_once(":\n").map_or("", |t| t.1.split("\nText in ").next().unwrap_or("")));
    }
    if rows == "This window does not describe what is in it" {
        return String::new();
    }
    re!(r#"(?m)^((?:edit|combobox) "[^"\n]*"(?: #\d+)?).*$"#).replace_all(rows, "$1").into_owned()
}
