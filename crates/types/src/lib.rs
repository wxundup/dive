//! What the parts of Dive share: what is on the screen, who acts on it, who answers, and small pieces of Python's behavior the port relies on.
pub mod difflib;
pub mod here;
pub mod py;

use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

pub use here::{MAC, here};
pub use serde_json::{Map, Value, json};

/// A pattern compiled once. The patterns are the ones of the Python version, lookarounds included: `re!(r"...")`.
#[macro_export]
macro_rules! re {
    ($p:expr) => {{
        static R: std::sync::LazyLock<$crate::Re> = std::sync::LazyLock::new(|| $crate::Re::new($p).expect("pattern"));
        &*R
    }};
}
pub use fancy_regex::Regex as Re;

/// Seconds since 1970, as Python's time.time().
pub fn now() -> f64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0)
}

/// Why something did not go on.
#[derive(Debug, Clone, PartialEq)]
pub enum Fault {
    /// They stopped it. Python: hands.Stopped
    Stopped,
    /// This model cannot answer now, so another one takes over. Python: nemotron.Down
    Down(String),
    /// Everything else, in words that can be shown. Python: RuntimeError and its like
    Failed(String),
}
impl std::fmt::Display for Fault {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Fault::Stopped => f.write_str("Stopped"),
            Fault::Down(s) | Fault::Failed(s) => f.write_str(s),
        }
    }
}
impl std::error::Error for Fault {}
pub fn failed<T>(why: impl Into<String>) -> Result<T> {
    Err(Fault::Failed(why.into()))
}
pub type Result<T = ()> = std::result::Result<T, Fault>;
/// Called often while something waits. An error ends the wait.
pub type Check<'a> = &'a dyn Fn() -> Result;

/// left, top, right, bottom in screen pixels.
pub type Area = (i32, i32, i32, i32);

/// A picture, three bytes a pixel: red, green, blue.
#[derive(Clone, Debug, PartialEq)]
pub struct Picture {
    pub w: usize,
    pub h: usize,
    pub rgb: Vec<u8>,
}
impl Picture {
    pub fn new(w: usize, h: usize) -> Self {
        Self { w, h, rgb: vec![0; w * h * 3] }
    }
    pub fn at(&self, x: usize, y: usize) -> [u8; 3] {
        let i = (y * self.w + x) * 3;
        [self.rgb[i], self.rgb[i + 1], self.rgb[i + 2]]
    }
    pub fn crop(&self, l: usize, t: usize, r: usize, b: usize) -> Picture {
        let (r, b) = (r.min(self.w), b.min(self.h));
        let (l, t) = (l.min(r), t.min(b));
        let mut rgb = Vec::with_capacity((r - l) * (b - t) * 3);
        for y in t..b {
            rgb.extend_from_slice(&self.rgb[(y * self.w + l) * 3..(y * self.w + r) * 3]);
        }
        Picture { w: r - l, h: b - t, rgb }
    }
}

/// One control or text on the screen, in screen pixels.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Element {
    pub role: String,
    pub name: String,
    pub l: i32,
    pub t: i32,
    pub r: i32,
    pub b: i32,
    pub state: String,
}
impl Element {
    pub fn new(role: &str, name: &str, at: Area, state: &str) -> Self {
        Self { role: role.into(), name: name.into(), l: at.0, t: at.1, r: at.2, b: at.3, state: state.into() }
    }
    pub fn area(&self) -> Area {
        (self.l, self.t, self.r, self.b)
    }
    pub fn center(&self) -> (f64, f64) {
        ((self.l + self.r) as f64 / 2.0, (self.t + self.b) as f64 / 2.0)
    }
}

pub const WIDTH: usize = 1568;

/// Why there is no microphone: the privacy settings of the system keep it from Dive.
pub const MIC_BLOCKED: &str = if MAC { "macOS blocks the microphone" } else { "Windows blocks the microphone" };
/// It is allowed since, which the system only grants to a program that starts anew.
pub const MIC_ALLOWED: &str = "The microphone is allowed now";

/// What the screen showed at one moment.
#[derive(Clone, Debug)]
pub struct View {
    pub jpeg: String,
    pub size: (usize, usize),
    pub origin: (i32, i32),
    pub scale: f64,
    pub title: String,
    /// it belongs to a browser
    pub browser: bool,
    pub hwnd: isize,
    pub elements: Vec<Element>,
    /// the full picture, only shrunk and encoded when a model needs it
    pub shot: Option<Arc<Picture>>,
    pub at: f64,
    pub screen: usize,
    /// where their mouse is, in screen pixels
    pub mouse: Option<(i32, i32)>,
    /// the words they selected in the window in front
    pub selected: String,
}
impl Default for View {
    fn default() -> Self {
        Self { jpeg: String::new(), size: (1, 1), origin: (0, 0), scale: 1.0, title: String::new(), browser: false, hwnd: 0, elements: vec![], shot: None, at: now(), screen: 1, mouse: None, selected: String::new() }
    }
}
impl View {
    /// The screenshot as base64. Coordinates follow the size that was sent.
    pub fn picture(&mut self, width: usize) -> &str {
        if let Some(shot) = &self.shot {
            self.scale = (width as f64 / shot.w as f64).min(width as f64 / shot.h as f64).min(1.0);
            use fast_image_resize::{FilterType, PixelType, ResizeAlg, ResizeOptions, Resizer, images::{Image, ImageRef}};
            let (w, h) = if self.scale < 1.0 { (py::round(shot.w as f64 * self.scale).max(1) as u32, py::round(shot.h as f64 * self.scale).max(1) as u32) } else { (shot.w as u32, shot.h as u32) };
            let mut small = Image::new(w, h, PixelType::U8x3);
            let resized = self.scale < 1.0 && ImageRef::new(shot.w as u32, shot.h as u32, &shot.rgb, PixelType::U8x3)
                .is_ok_and(|full| Resizer::new().resize(&full, &mut small, &ResizeOptions::new().resize_alg(ResizeAlg::Convolution(FilterType::Bilinear))).is_ok());
            let mut out = Vec::new();
            let mut encoder = jpeg_encoder::Encoder::new(&mut out, 72);
            encoder.set_sampling_factor(jpeg_encoder::SamplingFactor::F_2_2);
            let _ = encoder.encode(if resized { small.buffer() } else { &shot.rgb }, w as u16, h as u16, jpeg_encoder::ColorType::Rgb);
            self.jpeg = base64::Engine::encode(&base64::engine::general_purpose::STANDARD, &out);
            self.size = (w as usize, h as usize);
        }
        &self.jpeg
    }
    /// How many named things there are to act on. Few means the app does not describe itself.
    pub fn controls(&self) -> usize {
        self.elements.iter().filter(|e| !e.name.is_empty() && e.role != "text" && e.role != "document").count()
    }
    pub fn to_screen(&self, x: f64, y: f64) -> (f64, f64) {
        let (x, y) = (x.max(0.0).min(self.size.0 as f64 - 1.0), y.max(0.0).min(self.size.1 as f64 - 1.0));
        (self.origin.0 as f64 + x / self.scale, self.origin.1 as f64 + y / self.scale)
    }
    /// Name of the smallest control under a screen point.
    pub fn label_at(&self, x: f64, y: f64) -> &str {
        self.elements.iter().filter(|e| e.l as f64 <= x && x <= e.r as f64 && e.t as f64 <= y && y <= e.b as f64)
            .min_by_key(|e| (e.r - e.l) as i64 * (e.b - e.t) as i64).map_or("", |e| &e.name)
    }
    /// The controls as the model reads them. A row of a table is one line, so that it reads like a table. Words that a control says already are left out.
    /// On a full screen the plain text goes first, because the picture shows it, and then the end of the list.
    pub fn listing(&self) -> String {
        let all = &self.elements;
        let within = |a: &Element, b: &Element| { let (x, y) = a.center(); b.l as f64 <= x && x <= b.r as f64 && b.t as f64 <= y && y <= b.b as f64 };
        let place = |e: &Element| { let (x, y) = e.center(); ((x - self.origin.0 as f64) * self.scale, (y - self.origin.1 as f64) * self.scale) };
        let state = |e: &Element| if e.state.is_empty() { String::new() } else { format!(" {}", e.state) };
        let cell = |e: &Element| e.role == "cell" || e.role == "column";
        let mut lines: Vec<(bool, String)> = vec![]; // (plain text, line)
        let mut i = 0;
        while i < all.len() {
            let e = &all[i];
            if cell(e) {
                // everything that follows on the same height belongs to this row
                let mut end = i + 1;
                let mut last = e;
                while let Some(next) = all.get(end) {
                    let level = cell(next) && { let y = next.center().1; e.t as f64 <= y && y <= e.b as f64 } && next.l >= last.l;
                    if !level && (cell(next) || !within(next, last)) { break }
                    if level { last = next }
                    end += 1;
                }
                let row = &all[i..end];
                if row.iter().filter(|e| cell(e)).count() > 1 {
                    let heads = row.iter().filter(|e| cell(e)).all(|e| e.role == "column");
                    let mut parts = vec![];
                    for (n, e) in row.iter().enumerate() {
                        let inside = || row[n + 1..].iter().take_while(|k| !cell(k));
                        let holder = row[..n].iter().rfind(|k| cell(k));
                        let said = if cell(e) { inside().any(|k| k.role != "text") } else { e.role == "text" && holder.is_some_and(|h| h.name.contains(&e.name)) };
                        if said { continue }
                        parts.push(if cell(e) { format!("{} {}{}{}", i + n, e.name, if heads { format!(" x{}", py::fixed0(place(e).0)) } else { String::new() }, state(e)) } else { format!("{} {} {}{}", i + n, e.role, py::repr(&e.name), state(e)) });
                    }
                    lines.push((false, format!("{} at y {}: {}", if heads { "columns" } else { "row" }, py::fixed0(place(e).1), parts.join(" | "))));
                    i = end;
                    continue;
                }
            }
            if e.role == "column" { i += 1; continue } // the number of an empty row
            let plain = e.role == "text";
            let named = |k: &Element| !matches!(k.role.as_str(), "text" | "document" | "dialog");
            let said = plain && (all[..i].iter().rev().take(4).any(|k| named(k) && k.name.contains(&e.name) && within(e, k)) || all[i + 1..].iter().take(3).any(|k| named(k) && k.name == e.name)); // the label of the field that follows
            if !said {
                let (x, y) = place(e);
                lines.push((plain, format!("{i} {} {} {},{}{}", e.role, py::repr(&e.name), py::fixed0(x), py::fixed0(y), state(e))));
            }
            i += 1;
        }
        let size = |lines: &[(bool, String)]| lines.iter().map(|l| l.1.chars().count() + 1).sum::<usize>();
        if size(&lines) > Self::LISTED { lines.retain(|l| !l.0) }
        let (mut room, n) = (Self::LISTED, lines.len());
        lines.retain(|l| { let long = l.1.chars().count() + 1; let fits = long <= room; room = if fits { room - long } else { 0 }; fits });
        let left = n - lines.len();
        let mut out: Vec<String> = lines.into_iter().map(|l| l.1).collect();
        if left > 0 { out.push(format!("({left} more lines do not fit here: look, scroll or search for them)")) }
        out.join("\n")
    }
    /// Characters of the list that a model gets, about 6,000 tokens
    pub const LISTED: usize = 18_000;
}

/// The mouse, the keyboard, apps and windows. The real one is dive_desk::hands, tests bring their own.
pub trait Hands: Send + Sync {
    fn begin(&self);
    /// An error once they stopped it. Waits while they talk or move the mouse.
    fn check(&self) -> Result;
    /// Ends what runs.
    fn stop(&self);
    fn stopped(&self) -> bool;
    /// Nothing is pressed or clicked until then (seconds since 1970). 0: go on.
    fn hold_until(&self, at: f64);
    fn held_until(&self) -> f64;
    fn pause(&self, seconds: f64) -> Result;
    fn keys(&self, combo: &str) -> Result;
    fn press(&self, combo: &str, times: u32, ms: u32) -> Result;
    fn type_text(&self, text: &str) -> Result;
    fn click(&self, x: f64, y: f64, button: &str, count: u32, hold: Option<&str>) -> Result;
    fn glide(&self, x: f64, y: f64) -> Result;
    /// Puts the mouse there at once.
    fn move_to(&self, x: f64, y: f64) -> Result { self.glide(x, y) }
    /// How far they pushed the mouse since it was asked last, in pixels.
    fn shoved(&self) -> i32 { 0 }
    /// When Dive itself last pressed Escape, in seconds since 1970.
    fn own_escape(&self) -> f64 { 0.0 }
    /// A command begins: with the mouse, in the window in front.
    fn starts(&self) {}
    /// The next command begins in this window and without the mouse, because they are in another one now. False: that cannot be done here.
    fn begin_in(&self, _hwnd: isize) -> bool { false }
    /// The window the last command worked in without the mouse, while they are still in theirs and it was a moment ago. Otherwise 0.
    fn left(&self) -> isize { 0 }
    /// The command is over.
    fn ends(&self) {}
    /// They pressed a key themselves.
    fn touched(&self) {}
    /// From here on without the mouse and the keyboard, in the window it works in, so that they have both to themselves. False: that cannot be done here.
    fn step_aside(&self) -> bool { false }
    /// What they did themselves in the window it works in since then (seconds since 1970). Some(true): clicked or typed, and it has waited until they were done. Some(false): maybe scrolled.
    fn meddled(&self, _since: f64) -> Result<Option<bool>> { Ok(None) }
    /// The window it works in like that, or 0 while it uses the mouse and the keyboard.
    fn aside(&self) -> isize { 0 }
    /// Whether this window shows another computer, which only takes the real mouse and keyboard.
    fn distant(&self, _hwnd: isize) -> bool { false }
    /// The window they are in themselves meanwhile, or 0.
    fn taken(&self) -> isize { 0 }
    /// From here on, until it is called with false, the steps belong together, such as a double click that opens a label and the words for it. True: without this
    /// the window would lose the keyboard between them, because they are in another window that shares it.
    fn together(&self, _on: bool) -> bool { false }
    fn drag(&self, points: &[(f64, f64)], button: &str, hold: Option<&str>) -> Result;
    fn scroll(&self, x: f64, y: f64, amount: i32) -> Result;
    fn find_app(&self, name: &str, strict: bool) -> Option<String>;
    /// The apps that run now, front first, and all that are installed, in small letters.
    fn apps_there(&self) -> (Vec<String>, Vec<String>) { (vec![], vec![]) }
    /// What opens their pages, in small letters.
    fn main_browser(&self) -> Option<String> { None }
    /// The screen is locked: nothing on it can be seen or reached, and what is typed would end up where the password goes.
    fn locked(&self) -> bool { false }
    /// The title of the window they were in before this one.
    fn window_before(&self) -> Option<String> { None }
    /// Brings an app that shows a window to the front before the command has begun, while the end of the sentence is still being heard. The window from before and this one, or None when nothing was done.
    fn open_now(&self, _name: &str) -> Option<(isize, isize)> { None }
    /// They meant something else after all.
    fn back_now(&self, _was: (isize, isize)) {}
    /// Takes back the last switch to an app that was open: the window from before is in front again. False when there was none, or when they are somewhere else by now.
    fn switch_back(&self) -> bool { false }
    /// Names of installed apps that sound like this one.
    fn near(&self, name: &str) -> Vec<String>;
    /// Whether it was open already and was only brought to the front.
    fn open_app(&self, name: &str) -> Result<bool>;
    /// The same for a document, by its name.
    fn open_file(&self, name: &str) -> Result<bool> { failed(format!("no document called {name}")) }
    fn open_url(&self, url: &str) -> Result;
    fn show_file(&self, path: &str) -> Result;
    fn windows(&self) -> Vec<(isize, String)>;
    fn find_window(&self, title: &str) -> Option<(isize, String)>;
    fn focus(&self, hwnd: isize) -> Result;
    fn to_screen(&self, hwnd: isize, area: Area) -> Result;
    /// Raw key and mouse for reflexes: at once, without the checks above.
    fn raw_key(&self, name: &str, down: bool);
    fn raw_click(&self, x: i32, y: i32);
    fn raw_move(&self, x: i32, y: i32);
    fn cursor(&self) -> (i32, i32);
    /// All the text where the keyboard writes, taken with select all and copy.
    fn copy_all(&self) -> Result<String> { failed("nothing can be copied here") }
    /// Selects these words in that text, wherever they are. They have to be there exactly once.
    fn select_text(&self, _words: &str) -> Result { failed("nothing can be selected here") }
    /// Pastes a picture where the keyboard writes. Their clipboard stays as it was.
    fn paste_picture(&self, _picture: &Picture) -> Result { failed("no picture can be pasted here") }
}
/// Steps that belong together, for as long as this lives. See Hands::together.
pub struct Together<'a>(&'a dyn Hands, pub bool);
impl<'a> Together<'a> {
    pub fn new(hands: &'a dyn Hands) -> Self {
        let matters = hands.together(true);
        Self(hands, matters)
    }
}
impl Drop for Together<'_> {
    fn drop(&mut self) {
        self.0.together(false);
    }
}

/// Reads the screen. The real one is dive_desk::screen.
pub trait Eyes: Send + Sync {
    fn look(&self, wait: f64, screen: Option<usize>, windows: &[(isize, String)]) -> View;
    /// From here on a look has texts whole, such as a long message, and not only how they begin.
    fn whole(&self, _on: bool) {}
    /// Until the screen has changed and gone still.
    fn settle(&self, check: Check, longest: f64) -> Result;
    fn wait_ready(&self, check: Check, longest: f64) -> Result;
    /// None when the app does not say.
    fn name_at(&self, x: i32, y: i32) -> Option<String>;
    fn set_value(&self, x: i32, y: i32, value: &str) -> Result<String>;
    /// The text a field at this place holds now, or without a place the one that has the cursor. None when the app does not say.
    fn text_in(&self, _at: Option<(i32, i32)>) -> Option<String> { None }
    /// Whether what is there takes letters, as a field with suggestions does and a list to choose from does not.
    fn takes_text(&self, _x: i32, _y: i32) -> bool { false }
    /// All the text in the field or document with the cursor, up to 100,000 characters.
    fn written(&self) -> Option<String> { self.text_in(None) }
    /// Whether the cursor is in the text field at this place. None when that cannot be told.
    fn cursor_at(&self, _x: i32, _y: i32) -> Option<bool> { None }
    fn grab(&self, area: Area) -> Picture;
    fn screens(&self) -> Vec<Area>;
    /// Counted from 1.
    fn screen_of(&self, hwnd: isize) -> usize;
    fn front(&self) -> isize;
    fn title(&self, hwnd: isize) -> String;
    fn frame(&self, hwnd: isize) -> Option<Area>;
    fn process(&self, hwnd: isize) -> String;
    fn is_elevated(&self, hwnd: isize) -> bool;
    /// 1.0 at 96 dots per inch.
    fn dpi(&self, hwnd: isize) -> f64;
}

/// One conversation with a model. ask() begins a reply and next() hands over its words until None.
pub trait Brain: Send + Sync {
    /// "haiku", "sonnet", "opus", "chatgpt" or "small"
    fn kind(&self) -> &str;
    fn label(&self) -> String;
    /// The exact model, for those that have more than one.
    fn model(&self) -> String;
    fn fast(&self) -> bool { false }
    /// Speaks in a few broad steps and gets no pictures: Nemotron.
    fn broad(&self) -> bool { false }
    /// Ends its replies with an explicit "done".
    fn needs_end(&self) -> bool { false }
    fn alive(&self) -> bool;
    fn turns(&self) -> usize;
    /// When it was last asked, in seconds since 1970.
    fn used(&self) -> f64;
    /// Waits up to this long until the first question can be asked.
    fn warm(&self, seconds: f64) -> bool;
    fn ask(&self, text: &str, pictures: &[String], think: bool, check: Check) -> Result;
    fn next(&self, check: Check) -> Result<Option<String>>;
    /// Drops the rest of a reply nobody needs.
    fn cancel(&self) -> Result;
    /// Nobody needs it for now, or again: a program of its own then stays out of the way.
    fn rest(&self, _on: bool) {}
    fn close(&self);
}

/// What the interface shows, as the messages the Python version sent to its page: {"type": "state", ...}, "step", "history", "settings" and so on.
pub type Send_ = Arc<dyn Fn(Value) + Send + Sync>;

/// The folder Dive lives in, with ui/fonts, models, config.json and data: the one of dive.exe, or of the project when cargo built it there.
/// DIVE_HOME names another one.
pub fn home() -> std::path::PathBuf {
    let me = std::env::current_exe().unwrap_or_default();
    let project = || me.ancestors().filter(|p| p.file_name().is_some_and(|n| n.to_string_lossy().starts_with("target"))).filter_map(|p| p.parent()).find(|p| p.join("crates").is_dir() && p.join("Cargo.toml").is_file());
    std::env::var_os("DIVE_HOME").map(Into::into).or_else(|| project().map(Into::into)).or_else(|| {
        // an app on a Mac is one sealed thing, so what Dive keeps lies where such things lie there
        let sealed = me.ancestors().any(|p| p.extension().is_some_and(|x| x == "app"));
        if sealed { std::env::home_dir().map(|h| h.join("Library/Application Support/Dive")) } else { me.parent().map(Into::into) }
    }).unwrap_or_default()
}
