//! What an agent is made of: who hears what it does, and everything of this PC it touches besides the hands and eyes.
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use dive_desk::canvas;
use dive_desk::sight::Word;
use dive_glass::cues::Cue;
use dive_memory::research::Saw;
use dive_models::signin::Account;
use dive_types::{Area, Brain, Check, Eyes, Hands, Map, Picture, Result, Value, failed};
use parking_lot::Mutex;

/// What is done, in words, and its kind: ("Click Save", "click").
pub type OnStep = Arc<dyn Fn(&str, &str) + Send + Sync>;
/// Asks before a risky step: the question, and the script it is about or "". True: they said yes.
pub type Confirm = Arc<dyn Fn(&str, &str) -> bool + Send + Sync>;
pub type OnCue = Arc<dyn Fn(Cue) + Send + Sync>;
pub type OnLimits = Arc<dyn Fn(Value) + Send + Sync>;
/// Makes a conversation: (kind, system, fast). kind: "haiku", "sonnet", "opus", "chatgpt", "nemotron" or a name of cloud::MODELS.
pub type Brains = Arc<dyn Fn(&str, &str, bool) -> Result<Arc<dyn Brain>> + Send + Sync>;
/// Reads the web for one question, as research::run takes it.
pub type Reader = Arc<dyn Fn(&str, Saw, Check) -> Result<String> + Send + Sync>;

/// Another clock for tests: what time it is, and letting some pass. What would run beside the task then runs at once, so that the order is always the same.
#[derive(Clone)]
pub struct Clock {
    pub now: Arc<dyn Fn() -> f64 + Send + Sync>,
    pub nap: Arc<dyn Fn(f64) + Send + Sync>,
}

/// Tells when something about the windows changed: which one is in front, a title, or what has the cursor in it.
pub trait Watch {
    /// Returns as soon as something changed, or after this many seconds.
    fn wait(&self, seconds: f64);
}

/// What else touches the PC. `Pc::default()` is a pretend one that shows and changes nothing, `Pc::real` is this PC.
#[derive(Clone)]
pub struct Pc {
    /// Whether Claude Code is installed.
    pub has_claude: Arc<dyn Fn() -> bool + Send + Sync>,
    /// Whether there is a key for OpenRouter.
    pub has_key: Arc<dyn Fn() -> bool + Send + Sync>,
    /// The program of the default browser.
    pub browser: Arc<dyn Fn() -> Option<String> + Send + Sync>,
    /// A screen without its taskbar.
    pub work_area: Arc<dyn Fn(Area) -> Area + Send + Sync>,
    /// The inside of a window in screen pixels, without its title bar and edges.
    pub inside: Arc<dyn Fn(isize) -> Option<Area> + Send + Sync>,
    /// The window at a place, 0 when there is none.
    pub owner: Arc<dyn Fn(f64, f64) -> isize + Send + Sync>,
    /// The words in a picture, line by line.
    pub read_words: Arc<dyn Fn(&Picture) -> Result<Vec<Vec<Word>>> + Send + Sync>,
    /// The mouse, keyboard and clipboard for a whiteboard. None: whiteboards cannot be used here.
    pub board: Option<Arc<dyn Fn() -> Box<dyn canvas::Desk + Send> + Send + Sync>>,
    /// Runs a script the user allowed.
    pub run_script: Arc<dyn Fn(&str, &Map<String, Value>, Check) -> Result<String> + Send + Sync>,
    /// "Wednesday 23 December 2026, 14:05"
    pub date: Arc<dyn Fn() -> String + Send + Sync>,
    /// None: windows are waited for by looking again and again.
    pub watch: Option<Arc<dyn Fn() -> Box<dyn Watch> + Send + Sync>>,
    /// Reads the web instead of the real models.
    pub reader: Option<Reader>,
    /// Fetches the facts that change from day to day.
    pub web: crate::web::Web,
    /// None: the real time
    pub clock: Option<Clock>,
}

/// What an agent is made of. `Setup::real(folder)` for this PC, `Setup::with(folder, hands, eyes)` for a pretend one.
#[derive(Clone)]
pub struct Setup {
    pub on_step: OnStep,
    pub confirm: Confirm,
    pub on_cue: OnCue,
    pub on_limits: OnLimits,
    pub folder: PathBuf,
    pub model: String,
    pub account: Option<Arc<Account>>,
    pub fast: bool,
    pub hands: Arc<dyn Hands>,
    pub eyes: Arc<dyn Eyes>,
    /// None: the real models
    pub brains: Option<Brains>,
    pub pc: Pc,
    /// One conversation and no others kept ready: for what is asked beside a task.
    pub single: bool,
    /// A conversation that is ready already.
    pub first: Option<Arc<dyn Brain>>,
    /// The saved commands of another agent. None: those in the folder.
    pub commands: Option<Arc<dive_desk::commands::Commands>>,
}
impl Setup {
    pub fn real(folder: impl Into<PathBuf>) -> Self {
        let (hands, eyes, _) = dive_desk::beside::pair();
        Self { pc: Pc::real(hands.clone()), ..Self::with(folder, hands, eyes) }
    }
    pub fn with(folder: impl Into<PathBuf>, hands: Arc<dyn Hands>, eyes: Arc<dyn Eyes>) -> Self {
        Self { on_step: Arc::new(|_, _| {}), confirm: Arc::new(|_, _| false), on_cue: Arc::new(|_| {}), on_limits: Arc::new(|_| {}), folder: folder.into(), model: "haiku".into(), account: None, fast: false, hands, eyes, brains: None, pc: Pc::default(), single: false, first: None, commands: None }
    }
}
impl Default for Pc {
    fn default() -> Self {
        Self {
            has_claude: Arc::new(|| true),
            has_key: Arc::new(|| false),
            browser: Arc::new(|| None),
            work_area: Arc::new(|screen| screen),
            inside: Arc::new(|_| None),
            owner: Arc::new(|_, _| 0),
            read_words: Arc::new(|_| Ok(vec![])),
            board: None,
            run_script: Arc::new(|_, _, _| failed("scripts cannot run here")),
            date: Arc::new(date),
            watch: None,
            reader: None,
            web: crate::web::Web::default(),
            clock: None,
        }
    }
}
impl Pc {
    pub fn real(hands: Arc<dive_desk::hands::Hands>) -> Self {
        Self {
            has_claude: Arc::new(has_claude),
            has_key: Arc::new(|| !dive_models::keystore::load().is_empty()),
            #[cfg(windows)]
            browser: Arc::new(dive_desk::hands::browser),
            // an app and the program in it can have two names, and a window belongs to the program
            #[cfg(target_os = "macos")]
            browser: Arc::new(|| Some(dive_desk::hands::executable(dive_desk::hands::browser()?.as_ref())?.to_string_lossy().into_owned())),
            work_area: Arc::new(dive_desk::screen::work_area),
            inside: Arc::new(dive_desk::screen::inside),
            owner: Arc::new(dive_glass::glass::owner),
            read_words: Arc::new(dive_desk::sight::read),
            board: Some(Arc::new(move || Box::new(canvas::RealDesk::new(hands.clone())))),
            run_script: Arc::new(dive_desk::commands::run_script),
            watch: Some(Arc::new(|| Box::new(crate::watch::Windows::new()))),
            web: crate::web::Web::real(),
            ..Self::default()
        }
    }
}

fn date() -> String {
    chrono::Local::now().format("%A %d %B %Y, %H:%M").to_string()
}

/// Whether Claude Code is installed. Looked up at most once in 20 seconds, and again after one while it is not there, because Dive may be installing it.
pub fn has_claude() -> bool {
    static KNOWN: Mutex<Option<(Instant, bool)>> = Mutex::new(None);
    if let Some((at, yes)) = *KNOWN.lock()
        && at.elapsed() < Duration::from_secs(if yes { 20 } else { 1 })
    {
        return yes;
    }
    let yes = dive_models::claude::claude_exe().is_ok();
    *KNOWN.lock() = Some((Instant::now(), yes));
    yes
}
