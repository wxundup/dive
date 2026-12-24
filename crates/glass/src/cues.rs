//! Shows on the screen itself what Dive does: an outline around the control it uses, a splash where it clicks, arrows for scrolling and a trail for dragging.
//!
//! Every mark lets the mouse through. Dive acts at the same moment and never waits for them. They can be recorded and shared.
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use dive_types::Area as Pixels;
use parking_lot::Mutex;
use windows::core::Result;

use crate::glass::{Glass, Mark, Show, World, ease as out};
use crate::notes::{Do, Notes};
use crate::numbers::{Labels, Tag};
use crate::sketch::{Area, Spot};
use crate::surface::{self, Act, Bell, Canvas, Color, Layer, Next, Paint, Sheet};

const DEEP: Color = Color(38, 22, 12, 150);
const ASK: Color = Color(0xff, 0xd2, 0x3f, 255);
static ACCENT: AtomicU32 = AtomicU32::new(0xf7b27f);

/// The marks have the color of the character.
pub fn paint(color: &str) {
    if let Some(c) = Color::parse(color) {
        ACCENT.store(u32::from_be_bytes([0, c.0, c.1, c.2]), Ordering::Relaxed);
    }
}
pub fn accent() -> Color {
    let [_, r, g, b] = ACCENT.load(Ordering::Relaxed).to_be_bytes();
    Color(r, g, b, 255)
}

/// What to show. k: click, type, scroll, drag, ask or clear, and mark or unmark for drawings that stay (glass). "numbers" shows labels, "grid" the grid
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
    pub words: Option<String>,
    /// unmark: only the drawings go, an answer that stayed open does not
    pub ink: bool,
    pub tags: Vec<Tag>,
    /// "note": what is written on the screen, or taken away
    pub note: Option<Do>,
}

// --- how they look: k is how far along they are, s the pixels for each point of size ---
pub const OUTLINE_MS: f64 = 620.0;
pub const SPLASH_MS: f64 = 460.0;
pub const TRAIL_MS: f64 = 220.0;
/// room around the control
const ROOM: f64 = 16.0;
/// width of the splash, in points
const SIZE: f64 = 108.0;

/// The outline's distance from the control and how visible it is. As long as they are the same, it need not be drawn again.
fn outline_at(k: f64, stay: bool) -> (f64, f64) {
    let gap = 4.0 + 8.0 * (1.0 - out(k / 0.28));
    (gap, if stay { 1.0 } else { (k / 0.06).min(1.0) * (1.0 - ((k - 0.45) / 0.55).max(0.0).powf(1.4)) })
}
/// Closes around a control, then fades. Yellow and lasting while Dive waits for a yes.
pub fn draw_outline(p: &Paint, area: Area, k: f64, stay: bool, s: f64) -> Result<()> {
    let ((gap, solid), (l, t, r, b)) = (outline_at(k, stay), area);
    let a = (l - gap, t - gap, r + gap, b + gap);
    let q = (9.0 * s).min((a.3 - a.1) / 2.0);
    p.within(0.0, 0.0, 1.0, solid, |p| {
        p.rounded(a, q, None, Some((DEEP, 4.5 * s)))?;
        p.rounded(a, q, None, Some((if stay { ASK } else { accent() }, 2.4 * s)))
    })
}

/// Where the mouse clicks or scrolls, with a short tail from where it came: its direction and length, in points.
pub fn draw_splash(p: &Paint, at: Spot, k: f64, tail: Option<(f64, f64, f64)>, dy: f64, s: f64) -> Result<()> {
    let faded = |solid: f64, paint: &dyn Fn(&Paint) -> Result<()>| p.within(at.0, at.1, s, solid, paint);
    if dy != 0.0 {
        let way = if dy > 0.0 { -1.0 } else { 1.0 };
        for i in 0..3 {
            let f = (k - i as f64 * 0.12) / 0.64;
            if f > 0.0 && f < 1.0 {
                let y = way * (-20.0 + i as f64 * 15.0 + 16.0 * out(f));
                faded((std::f64::consts::PI * f).sin(), &|p| {
                    let line = p.path(&[(-11.0, y - way * 5.0), (0.0, y + way * 5.0), (11.0, y - way * 5.0)], false)?;
                    p.stroke(&line, DEEP, 7.0)?;
                    p.stroke(&line, accent(), 4.0)
                })?;
            }
        }
        return Ok(());
    }
    if let Some((x, y, long)) = tail.filter(|_| k < 0.5) {
        for i in 0..10 {
            let f = i as f64 / 10.0;
            let (a, b) = (long * f, long * (f + 0.1));
            faded((1.0 - f) * 0.55 * (1.0 - k * 2.0), &|p| p.stroke(&p.path(&[(x * a, y * a), (x * b, y * b)], false)?, accent(), 7.0 * (1.0 - f) + 1.0))?;
        }
    }
    for (lag, wide) in [(0.0, 4.5), (0.2, 2.6)] {
        let g = if k > lag { out((k - lag) / (1.0 - lag)) } else { 0.0 };
        if g > 0.0 {
            let (r, wide) = (5.0 + 31.0 * g, wide * (1.0 - g * 0.55));
            faded((1.0 - k).max(0.0).powf(1.1), &|p| {
                p.circle((0.0, 0.0), r, None, Some((DEEP, wide + 2.0)))?;
                p.circle((0.0, 0.0), r, None, Some((accent(), wide)))
            })?;
        }
    }
    faded((1.0 - k * 1.7).max(0.0), &|p| p.circle((0.0, 0.0), 6.5 - 3.0 * k, Some(accent()), Some((DEEP, 1.5))))
}

/// The way the mouse went while something is dragged or drawn.
pub fn draw_trail(p: &Paint, start: Spot, way: &[Spot], fade: f64, s: f64) -> Result<()> {
    if way.len() > 1 {
        let line = p.path(way, false)?;
        p.within(0.0, 0.0, 1.0, fade * 0.5, |p| p.stroke(&line, DEEP, 6.0 * s))?;
        p.within(0.0, 0.0, 1.0, fade * 0.95, |p| p.stroke(&line, accent(), 3.2 * s))?;
    }
    p.within(0.0, 0.0, 1.0, fade, |p| p.circle(start, 9.0 * s, None, Some((accent(), 2.4 * s))))
}

// --- on the screen ---------------------------------------------------------------
pub(crate) fn whole(a: Area) -> Pixels {
    (a.0 as i32, a.1 as i32, a.2 as i32, a.3 as i32)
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
/// Says which parts of the screen Dive itself must not mistake for a change.
pub(crate) fn own(world: &World, name: &str, masks: &[Area]) {
    for i in 0..4 {
        (world.own)(&format!("{name}{i}"), masks.get(i).map(|m| whole(*m)));
    }
}

struct Outline { area: Area, stay: bool, s: f64, begun: f64, on: Option<Spread>, drawn: (f64, f64) }
struct Splash { at: Spot, dy: f64, tail: Option<(f64, f64, f64)>, s: f64, begun: f64, on: Option<Spread> }
struct Trail { area: Pixels, start: Spot, way: Vec<Spot>, s: f64, begun: f64, let_go: Option<f64>, on: Option<Spread> }

struct Marks {
    world: Arc<World>,
    inbox: Arc<Mutex<Vec<Cue>>>,
    outline: Option<Outline>,
    splash: Option<Splash>,
    trail: Option<Trail>,
}
impl Marks {
    fn scale(&self, x: f64, y: f64) -> f64 {
        let (x, y) = (x as i32, y as i32);
        (self.world.scale)((self.world.screens)().into_iter().find(|s| s.0 <= x && x < s.2 && s.1 <= y && y < s.3).unwrap_or((x, y, x, y)))
    }
    fn take(&mut self, m: Cue, now: f64) {
        match m.area {
            Some(a) if m.k != "clear" => {
                let (l, t, r, b) = (a.0.trunc(), a.1.trunc(), a.2.trunc(), a.3.trunc());
                let e = 9.0;
                own(&self.world, "outline", &[(l - e, t - e, r + e, t + 2.0), (l - e, b - 2.0, r + e, b + e), (l - e, t - e, l + 2.0, b + e), (r - 2.0, t - e, r + e, b + e)]);
                self.outline = Some(Outline { area: (l, t, r, b), stay: m.k == "ask", s: self.scale((l + r) / 2.0, (t + b) / 2.0), begun: now, on: None, drawn: (-1.0, -1.0) });
            }
            _ => self.end_outline(),
        }
        if m.k == "click" || m.k == "scroll" {
            let s = self.scale(m.x, m.y);
            let far = m.came.map_or(0.0, |c| (c.0 - m.x).hypot(c.1 - m.y));
            let tail = m.came.filter(|_| far > 24.0).map(|c| ((c.0 - m.x) / far, (c.1 - m.y) / far, (far / s).min(48.0)));
            let h = SIZE / 2.0 * s;
            own(&self.world, "splash", &[(m.x - h, m.y - h, m.x + h, m.y + h)]);
            self.splash = Some(Splash { at: (m.x, m.y), dy: m.dy, tail, s, begun: now, on: None });
        }
        if let ("drag", Some(start)) = (m.k.as_str(), m.points.first().copied()) {
            let a = m.points.iter().fold((start.0, start.1, start.0, start.1), |a, p| (a.0.min(p.0), a.1.min(p.1), a.2.max(p.0), a.3.max(p.1)));
            let area = whole((a.0 - 26.0, a.1 - 26.0, a.2 + 26.0, a.3 + 26.0));
            self.trail = Some(Trail { area, start, way: vec![start], s: self.scale(start.0, start.1), begun: now, let_go: None, on: None });
        }
    }
    fn end_outline(&mut self) {
        if self.outline.take().is_some() {
            own(&self.world, "outline", &[]);
        }
    }
    fn outline(&mut self, on: &mut Canvas, now: f64) -> Result<Next> {
        let Some(o) = &mut self.outline else { return Ok(Next::Nothing) };
        let k = (now - o.begun) * 1000.0 / OUTLINE_MS;
        if k > 1.0 && !o.stay {
            self.end_outline();
            return Ok(Next::Nothing);
        }
        if o.on.is_none() {
            let room = ROOM * o.s.max(1.0);
            let a = whole((o.area.0 - room, o.area.1 - room, o.area.2 + room, o.area.3 + room));
            // around something large only the edges are kept, not the empty middle
            let e = (room * 2.0) as i32;
            let parts = if (a.2 - a.0).min(a.3 - a.1) > 4 * e { vec![(a.0, a.1, a.2, a.1 + e), (a.0, a.3 - e, a.2, a.3), (a.0, a.1 + e, a.0 + e, a.3 - e), (a.2 - e, a.1 + e, a.2, a.3 - e)] } else { vec![a] };
            o.on = Some(Spread::new(on, a, &parts)?);
        }
        let look = outline_at(k, o.stay);
        if let Some(on) = o.on.as_ref().filter(|_| look != o.drawn) {
            on.draw(|p| draw_outline(p, o.area, k, o.stay, o.s))?;
            o.drawn = look;
        }
        // closing in, then still for a moment, then fading
        Ok(if k < 0.28 { Next::Frame } else if o.stay { Next::Told } else if k < 0.45 { Next::At(o.begun + 0.45 * OUTLINE_MS / 1000.0) } else { Next::Frame })
    }
    fn splash(&mut self, on: &mut Canvas, now: f64) -> Result<Next> {
        let Some(o) = &mut self.splash else { return Ok(Next::Nothing) };
        let k = (now - o.begun) * 1000.0 / SPLASH_MS;
        if k > 1.0 {
            self.splash = None;
            own(&self.world, "splash", &[]);
            return Ok(Next::Nothing);
        }
        if o.on.is_none() {
            let h = SIZE / 2.0 * o.s;
            let a = whole((o.at.0 - h, o.at.1 - h, o.at.0 + h, o.at.1 + h));
            o.on = Some(Spread::new(on, a, &[a])?);
        }
        if let Some(on) = &o.on {
            on.draw(|p| draw_splash(p, o.at, k, o.tail, o.dy, o.s))?;
        }
        Ok(Next::Frame)
    }
    /// Follows the mouse until it is let go.
    fn trail(&mut self, on: &mut Canvas, now: f64) -> Result<Next> {
        let Some(o) = &mut self.trail else { return Ok(Next::Nothing) };
        let mut fade = 1.0;
        if let Some(since) = o.let_go {
            fade = 1.0 - (now - since) * 1000.0 / TRAIL_MS;
            if fade <= 0.0 {
                self.trail = None;
                return Ok(Next::Nothing);
            }
        }
        let mut new = o.on.is_none() || fade < 1.0;
        if o.let_go.is_none() {
            let (x, y, down) = (self.world.mouse)();
            let (at, long) = ((x as f64, y as f64), now - o.begun);
            if o.way.last() != Some(&at) {
                o.way.push(at);
                new = true;
            }
            if !down && long > 0.35 || long > 30.0 {
                o.let_go = Some(now);
            }
        }
        if o.on.is_none() {
            o.on = Some(Spread::new(on, o.area, &[o.area])?);
        }
        if let Some(on) = o.on.as_ref().filter(|_| new) {
            on.draw(|p| draw_trail(p, o.start, &o.way, fade, o.s))?;
        }
        Ok(Next::Frame)
    }
}
impl Act for Marks {
    fn step(&mut self, on: &mut Canvas, now: f64) -> Result<Next> {
        let new = std::mem::take(&mut *self.inbox.lock());
        for m in new {
            self.take(m, now);
        }
        let mut next = Next::Nothing;
        for n in [self.outline(on, now)?, self.splash(on, now)?, self.trail(on, now)?] {
            if n < next { next = n }
        }
        Ok(next)
    }
    fn forget(&mut self) {
        if let Some(o) = &mut self.outline {
            (o.on, o.drawn) = (None, (-1.0, -1.0));
        }
        if let Some(o) = &mut self.splash { o.on = None }
        if let Some(o) = &mut self.trail { o.on = None }
    }
}

/// All that Dive shows over other windows. It may be called from any thread.
pub struct Cues {
    pub glass: Glass,
    pub notes: Notes,
    inbox: Arc<Mutex<Vec<Cue>>>,
    labels: Arc<Mutex<Option<Cue>>>,
    bell: Bell,
}
impl Cues {
    pub fn new(world: World) -> Self {
        let (world, bell, inbox) = (Arc::new(world), Bell::new(), Arc::new(Mutex::new(vec![])));
        let (glass, act) = Glass::parts(world.clone(), bell.clone(), true);
        let (notes, pen) = Notes::parts(world.clone(), bell.clone());
        let (mine, labels) = (inbox.clone(), Arc::new(Mutex::new(None)));
        let (there, given) = (world.clone(), labels.clone());
        surface::stage(bell.clone(), vec![act, pen, Box::new(move || Box::new(Marks { world, inbox: mine, outline: None, splash: None, trail: None })), Box::new(move || Box::new(Labels { world: there, inbox: given, now: None, on: vec![], drawn: true }))]);
        Self { glass, notes, inbox, labels, bell }
    }
    pub fn show(&self, m: Cue) {
        match m.k.as_str() {
            "mark" => self.glass.show(Show { marks: m.marks, hwnd: m.hwnd, words: m.words }),
            "unmark" => self.glass.wipe(),
            "note" => if let Some(note) = m.note { self.notes.tell(note) },
            "numbers" | "grid" | "hide" => {
                *self.labels.lock() = Some(m);
                self.bell.ring();
            }
            _ => {
                self.inbox.lock().push(m);
                self.bell.ring();
            }
        }
    }
}
