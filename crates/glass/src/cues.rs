//! What Dive shows on the screen: the one shape, what it leaves behind in ink, and the numbers for clicking by voice.
//!
//! Everything lets the mouse through. Dive acts at the same moment and never waits for any of it. It can be recorded and shared.
use std::sync::Arc;

use dive_types::Area as Pixels;
use parking_lot::Mutex;
use windows::core::Result;

use crate::glass::{Glass, Mark, Show, World, plain};
use crate::notes::Do;
use crate::numbers::{Labels, Tag};
use crate::one::{One, Say};
use crate::sketch::{Area, Spot};
use crate::surface::{self, Bell, Canvas, Layer, Paint, Sheet};

/// What to show. k: aim, click, type, scroll, drag, hover, ask or clear, and mark or unmark for drawings that stay (glass). "numbers" shows labels, "grid" the grid
/// over an area, with a ring at `came` where a drag begins, and "hide" takes both away. "note" writes words, see notes.
#[derive(Clone, Debug, Default)]
pub struct Cue {
    pub k: String,
    /// the control it is about, in screen pixels
    pub area: Option<Area>,
    pub x: f64,
    pub y: f64,
    /// where the mouse came from
    pub came: Option<Spot>,
    /// how far it scrolls
    pub dy: f64,
    /// the way of a drag
    pub points: Vec<Spot>,
    pub marks: Vec<Mark>,
    pub hwnd: Option<isize>,
    /// mark: the words they stand for. type: what is typed. ask: the question
    pub words: Option<String>,
    /// unmark: only the drawings go, an answer that stayed open does not
    pub ink: bool,
    pub tags: Vec<Tag>,
    /// "note": what is written on the screen, or taken away
    pub note: Option<Do>,
}

/// A window as large as one mark, with its picture in one or more pieces.
pub(crate) struct Spread {
    _sheet: Sheet,
    layers: Vec<Layer>,
}
impl Spread {
    pub(crate) fn new(on: &mut Canvas, area: Pixels, parts: &[Pixels]) -> Result<Self> {
        let dev = on.device()?;
        let sheet = Sheet::new(&dev, area)?;
        let mut layers = vec![];
        for part in parts {
            let mut l = Layer::new(&dev, &sheet, *part, None)?;
            l.place(&sheet, 0.0, 0.0, 1.0)?;
            layers.push(l);
        }
        Ok(Self { _sheet: sheet, layers })
    }
    pub(crate) fn draw(&self, paint: impl Fn(&Paint) -> Result<()>) -> Result<()> {
        self.layers.iter().try_for_each(|l| l.draw(&paint))
    }
}

/// All that Dive shows over other windows. It may be called from any thread.
pub struct Cues {
    pub glass: Glass,
    pub one: One,
    labels: Arc<Mutex<Option<Cue>>>,
    bell: Bell,
}
impl Cues {
    pub fn new(world: World) -> Self {
        let (world, bell) = (Arc::new(world), Bell::new());
        let (glass, ink) = Glass::parts(world.clone(), bell.clone(), true);
        let (one, shape) = One::parts(world.clone(), glass.shared.clone(), bell.clone());
        let labels = Arc::new(Mutex::new(None));
        let given = labels.clone();
        surface::stage(bell.clone(), vec![ink, Box::new(move || Box::new(Labels { world, inbox: given, now: None, on: vec![], drawn: true })), shape]);
        Self { glass, one, labels, bell }
    }
    pub fn say(&self, what: Say) { self.one.say(what) }
    pub fn show(&self, m: Cue) {
        match m.k.as_str() {
            "mark" => marks(&self.glass, &self.one, Show { marks: m.marks, hwnd: m.hwnd, words: m.words }),
            "unmark" => self.glass.wipe(),
            "note" => if let Some(note) = m.note { self.one.say(Say::Note(note)) },
            "numbers" | "grid" | "hide" => {
                *self.labels.lock() = Some(m);
                self.bell.ring();
            }
            _ => self.one.say(Say::Cue(m)),
        }
    }
}
/// How many marks the shape becomes at once. More of them, and anything with colors, it draws one after the other.
const AT_ONCE: usize = 24;
/// Marks on the screen, and what the shape does with them.
pub fn marks(glass: &Glass, one: &One, m: Show) {
    let itself = m.marks.len() <= AT_ONCE && m.marks.iter().all(plain);
    let ids = glass.shows(m, itself);
    one.say(Say::Marks(ids, !itself));
}
