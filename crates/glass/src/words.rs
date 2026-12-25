//! Words that stand on the screen: where they went, how large they became, and how they change while they stand there.
use std::collections::HashMap;
use std::sync::Arc;

use parking_lot::Mutex;
use windows::core::Result;

use crate::form::At;
use crate::glass::{COLORS, World, ink};
use crate::ground::{Ground, Map, NEVER, Taken, against, aside, taken, wide};
use crate::notes::{INK, Note, Place, Style, WHITE, contrast, items, readable};
use crate::script::{End, Inks, Pace, Script};
use crate::sketch::{Area, Spot};
use crate::surface::{Color, Paint, Tools};

/// Something on its way from one value to another.
#[derive(Clone, Copy, Debug)]
pub struct Way { pub from: f64, pub to: f64, pub began: f64, pub takes: f64 }
impl Way {
    pub fn still(v: f64) -> Self { Self { from: v, to: v, began: 0.0, takes: 0.0 } }
    pub fn at(&self, now: f64) -> f64 { if now >= self.began + self.takes { self.to } else { self.from + (self.to - self.from) * crate::form::io(((now - self.began) / self.takes).clamp(0.0, 1.0)) } }
    pub fn go(&mut self, to: f64, now: f64, takes: f64) { if to != self.to { *self = Self { from: self.at(now), to, began: now, takes } } }
    pub fn moves(&self, now: f64) -> bool { now < self.began + self.takes }
}
/// How long words take to grow or to go somewhere else.
pub const GROWS: f64 = 0.5;
/// How long they take to leave: up and away, as in the film.
pub const LEAVES: f64 = 0.35;

/// Where they are, which the dot looks up at every moment.
#[derive(Clone)]
pub struct Stand { pub script: Arc<Script>, pub pace: Pace, pub x: Way, pub y: Way, /// of their size
    pub grown: Way }
impl Stand {
    fn pen(&self, t: f64) -> Spot { let (p, g) = (self.script.at(t, &self.pace), self.grown.at(t)); (self.x.at(t) + p.0 * g, self.y.at(t) + p.1 * g) }
}
pub struct Words {
    pub note: Note,
    pub screen: Area,
    /// pixels for a point, and for a unit of the film
    pub k: f64,
    pub u: f64,
    pub px: f64,
    /// the size that was told to whoever changes them
    pub told: f64,
    pub ground: Ground,
    pub ink: Color,
    edge: Option<Color>,
    paper: Option<Color>,
    pub stand: Arc<Mutex<Stand>>,
    /// what stood there before, and since when it leaves
    old: Option<(Arc<Script>, Inks, f64)>,
    ticked: HashMap<usize, f64>,
    pub gone: Option<f64>,
    /// the dot is their period right now, or it is on its way
    pub held: bool,
    pub looked: f64,
    /// the mouse is on them since
    pub over: Option<f64>,
    pub pressed: bool,
    pub cross: Way,
    /// it was drawn as it is
    pub drawn: bool,
    pub calm: bool,
    /// with a picture: they go with it
    pub under: bool,
    /// they do not get a period of their own when the dot goes on, because they leave right after it
    pub leaves: bool,
}

/// How much larger a unit of the film is than a pixel on this screen: its camera sees 800 of them from top to bottom while there is a page.
/// Where it is closer or further away, that is in the sizes here: `Picture::zoom`, `HEARS`, the first of `SIZES`.
pub fn unit(screen: Area, k: f64) -> f64 { k * ((screen.3 - screen.1) / k / 800.0).clamp(0.8, 1.8) }
/// The sizes of words, the largest that fits is taken: those of the film first.
const SIZES: [f64; 7] = [98.5, 80.0, 64.0, 48.0, 40.0, 32.0, 27.0];

/// Ink and paper that can be read there, whatever was asked for: the ink, the soft edge, the paper.
pub fn colors(s: &Style, ground: Ground) -> (Color, Option<Color>, Option<Color>) {
    let wanted = s.color.as_deref().filter(|c| Color::parse(c).is_some() || COLORS.iter().any(|n| n.0 == c.to_lowercase())).map(|c| ink(Some(c)));
    let given = s.paper.as_deref().map(|p| if p == "none" { None } else { Some(ink(Some(p))) });
    let on = |g: Color| if contrast(g, WHITE) >= contrast(g, INK) { WHITE } else { INK };
    let bare = on(ground.color);
    let other = |c: Color| if contrast(c, WHITE) > contrast(c, INK) { WHITE } else { INK };
    match (wanted, given) {
        (c, Some(Some(p))) => (c.filter(|c| contrast(*c, p) >= 1.3).unwrap_or(on(p)), None, Some(p)),
        (Some(c), _) => match readable(c, ground.color) { Some(c) if ground.calm => (c, None, None), Some(c) => (c, Some(other(c)), None), None => (c, Some(other(c)), None) },
        (None, _) => (bare, (!ground.calm).then(|| other(bare)), None),
    }
}

/// Free room for something of this size, near a place, and what it stands on there. The second number is how much is in the way.
pub fn room(map: &Map, (w, h): Spot, near: Spot, not: &[Taken], k: f64) -> (Spot, f64) {
    let (edge, step, a) = (22.0 * k, 22.0 * k, map.area);
    let (most_x, most_y) = ((a.2 - edge - w).max(a.0 + edge), (a.3 - 60.0 * k - h).max(a.1 + edge)); // the taskbar is at the bottom
    let far = (a.2 - a.0).hypot(a.3 - a.1);
    let (mut best, mut out, mut own) = (f64::MAX, (a.0 + edge, a.1 + edge), 1.0);
    let mut look = |x: f64, y: f64| {
        let r = (x, y, x + w, y + h);
        let busy = map.ground((r.0 - 26.0 * k, r.1 - 10.0 * k, r.2 + 26.0 * k, r.3 + 10.0 * k)).0 + against(not, r);
        // a place with nothing in it, even a thin line, is worth a way
        let cost = busy * 2.4 + if busy > CLEAR { 0.2 } else if busy > EMPTY { 0.06 } else { 0.0 } + ((r.0 + r.2) / 2.0 - near.0).hypot((r.1 + r.3) / 2.0 - near.1) / far * 0.8;
        if cost < best - 1e-9 { (best, out, own) = (cost, (x, y), busy) }
    };
    look((near.0 - w / 2.0).clamp(a.0 + edge, most_x), (near.1 - h / 2.0).clamp(a.1 + edge, most_y));
    let mut y = a.1 + edge;
    while y <= most_y {
        let mut x = a.0 + edge;
        while x <= most_x { look(x, y); x += step }
        y += step;
    }
    (out, own)
}
/// So little is in the way that words can stand there.
pub const CLEAR: f64 = 0.004;
/// Not even a thin line.
pub const EMPTY: f64 = 1e-5;

pub struct Asked<'a> { pub world: &'a World, pub tools: &'a Tools, pub others: &'a [Taken], pub now: f64, pub calm: bool, /// where the dot is
    pub dot: Spot }
fn on(world: &World, at: Spot) -> (Area, f64) {
    let screens = (world.screens)();
    let s = screens.iter().find(|s| { let s = wide(**s); s.0 <= at.0 && at.0 < s.2 && s.1 <= at.1 && at.1 < s.3 }).or(screens.first()).copied().unwrap_or((0, 0, 1920, 1080));
    (wide(s), (world.scale)(s))
}
pub fn whole(a: Area) -> dive_types::Area { (a.0 as i32, a.1 as i32, a.2 as i32, a.3 as i32) }
fn inside(at: Spot, (w, h): Spot, screen: Area, k: f64) -> Spot {
    let e = 14.0 * k;
    (at.0.min(screen.2 - e - w).max(screen.0 + e), at.1.min(screen.3 - e - h).max(screen.1 + e))
}
impl Words {
    fn made(note: Note, screen: Area, k: f64, script: Script, at: Spot, ground: Ground, a: &Asked, pace: Pace) -> Self {
        let (ink, edge, paper) = colors(&note.style, ground);
        let px = script.px;
        let stand = Stand { script: Arc::new(script), pace, x: Way::still(at.0), y: Way::still(at.1), grown: Way::still(1.0) };
        Self { screen, k, u: unit(screen, k), px, told: 0.0, ground, ink, edge, paper, stand: Arc::new(Mutex::new(stand)), old: None, ticked: note.ticks.iter().map(|i| (*i, a.now)).collect(), gone: None, held: true, looked: a.now, over: None, pressed: false, cross: Way::still(0.0), drawn: false, calm: a.calm, under: note.place == Place::Under, leaves: false, note }
    }
    /// Finds a place for them, as large as there is room for in peace, near the middle of the screen or near what they are about.
    /// `most`: no larger than this, in units. lead: seconds until the dot is there.
    pub fn new(note: Note, a: &Asked, lead: f64) -> Result<Self> {
        let near = match &note.place { Place::Near(r) => Some(((r.0 + r.2) / 2.0, (r.1 + r.3) / 2.0)), Place::At(x, y) => Some((*x, *y)), _ => None };
        let (screen, k) = on(a.world, near.unwrap_or(a.dot));
        let u = unit(screen, k);
        let mid = near.unwrap_or(((screen.0 + screen.2) / 2.0, (screen.1 + screen.3) / 2.0 - 10.0 * u));
        let map = Map::new(&(a.world.grab)(whole(screen)), screen, 12.0 * k);
        let mut not = taken(a.world, a.others, k);
        if let Place::Near(r) = &note.place { not.push(((r.0 - 8.0 * k, r.1 - 8.0 * k, r.2 + 8.0 * k, r.3 + 8.0 * k), NEVER)) }
        let (w, h) = (screen.2 - screen.0, screen.3 - screen.1);
        let sizes: Vec<f64> = match note.style.size {
            Some(_) => vec![note.style.points() * k],
            // what belongs to something small on the screen is no headline
            None => SIZES.iter().filter(|s| near.is_none() || **s <= 48.0).map(|s| s * u).collect(),
        };
        let mut found: Option<(Script, Spot, f64)> = None;
        let n = sizes.len();
        for (i, px) in sizes.into_iter().enumerate() {
            let script = Script::new(a.tools, &note.text, &note.style, px, if n == 1 { w * 0.84 } else if px >= 80.0 * u { w * 0.76 } else { (w * 0.62).min(px * 22.0) }, None)?;
            let (rows, last) = (script.rows.len(), i + 1 == n);
            let allowed = if script.listed.contains(&true) { 14 } else if px >= 80.0 * u { 1 } else if px >= 64.0 * u { 2 } else if px >= 48.0 * u { 3 } else { 6 };
            if !last && (rows > allowed || script.h > h * 0.5) { continue }
            let size = (script.w + script.px * 0.3, script.h);
            let (at, busy) = match &note.place {
                Place::Side(name) => {
                    let at = aside(&map, name, size, &not, k);
                    let r = (at.0, at.1, at.0 + size.0, at.1 + size.1);
                    (at, map.ground(r).0 + against(&not, r))
                }
                Place::At(x, y) => ((*x, *y), 0.0),
                // the period is not counted: the words are in the middle, not they and the dot
                _ => room(&map, size, (mid.0 + if script.rows.len() == 1 && near.is_none() { (size.0 - script.rows[0].wide) / 2.0 } else { 0.0 }, mid.1), &not, k),
            };
            let better = found.as_ref().is_none_or(|f| busy < f.2 * 0.6);
            if better { found = Some((script, at, busy)) }
            // a thin line behind them is no harm, but a little smaller beside it looks better
            if busy <= EMPTY || busy <= CLEAR && i > 1 || matches!(note.place, Place::At(..)) { break }
        }
        let Some((script, at, _)) = found else { return Err(windows::core::Error::empty()) };
        let at = inside(at, (script.w, script.h), screen, k);
        let ground = map.ground((at.0, at.1, at.0 + script.w, at.1 + script.h)).1;
        let d = script.takes(u, 0.0);
        Ok(Self::made(note, screen, k, script, at, ground, a, if a.calm { Pace::OVER } else { Pace { a: a.now + lead, d, from: 0.0 } }))
    }
    /// A question right beside the button it is about, as in the film: to the left of it, and the dot ends as its point.
    pub fn asks(note: Note, button: Option<Area>, a: &Asked, lead: f64) -> Result<Self> {
        let Some(b) = button else { return Self::new(note, a, lead) };
        let (screen, k) = on(a.world, ((b.0 + b.2) / 2.0, (b.1 + b.3) / 2.0));
        let u = unit(screen, k);
        let map = Map::new(&(a.world.grab)(whole(screen)), screen, 12.0 * k);
        let (gap, mid) = (46.0 * u, (b.1 + b.3) / 2.0);
        let mut found: Option<(Script, Spot, f64)> = None;
        'sizes: for px in [44.0, 36.0, 30.0, 26.0] {
            let px = note.style.size.map_or(px * u, |s| s * k);
            for most in [f64::MAX, px * 13.0, px * 9.0] {
                let (left, right) = (b.0 - gap - screen.0 - 14.0 * k, screen.2 - 14.0 * k - b.2 - gap);
                let script = Script::new(a.tools, &note.text, &note.style, px, most.min(left.max(right)).min(screen.2 - screen.0), None)?;
                let (w, h) = (script.w, script.h);
                // the middle of a single line is a third of its size above where it stands
                let y = if script.rows.len() == 1 { mid + 15.0 / 44.0 * px - script.rows[0].y } else { mid - h / 2.0 };
                let places = [(b.0 - gap - w, y), (b.2 + gap, y), ((b.0 + b.2 - w) / 2.0, b.1 - 26.0 * u - h), ((b.0 + b.2 - w) / 2.0, b.3 + 26.0 * u),
                    (b.0, b.3 + 26.0 * u), (b.2 - w, b.3 + 26.0 * u), (b.0, b.3 + 64.0 * u), (b.2 - w, b.3 + 64.0 * u), (b.0, b.3 + 110.0 * u), (b.0, b.1 - 64.0 * u - h)];
                let mut best: Option<(Spot, f64)> = None;
                for (i, at) in places.into_iter().enumerate() {
                    let r = (at.0, at.1, at.0 + w, at.1 + h);
                    if r.0 < screen.0 + 8.0 * k || r.1 < screen.1 + 8.0 * k || r.2 > screen.2 - 8.0 * k || r.3 > screen.3 - 8.0 * k { continue }
                    let e = 6.0 * k;
                    let busy = map.ground((r.0 - e, r.1 - e, r.2 + e, r.3 + e)).0 + i as f64 * 0.012 + against(a.others, r) / 2.0;
                    if best.is_none_or(|b| busy < b.1) { best = Some((at, busy)) }
                }
                let Some((at, busy)) = best else { continue };
                let clear = busy <= CLEAR + 0.012;
                if found.as_ref().is_none_or(|f| busy < f.2 * 0.6) { found = Some((script, at, busy)) }
                if clear { break 'sizes }
            }
        }
        let Some((script, at, _)) = found else { return Self::new(Note { place: Place::Near(b), ..note }, a, lead) };
        let ground = map.ground((at.0, at.1, at.0 + script.w, at.1 + script.h)).1;
        let d = script.takes(u, 0.0);
        Ok(Self::made(note, screen, k, script, at, ground, a, if a.calm { Pace::OVER } else { Pace { a: a.now + lead, d, from: 0.0 } }))
    }
    /// Words whose place is known, such as those under a picture.
    pub fn at(note: Note, (screen, k): (Area, f64), script: Script, at: Spot, ground: Ground, a: &Asked, lead: f64) -> Self {
        let d = script.takes(unit(screen, k), 0.0).min(1.1);
        Self::made(note, screen, k, script, at, ground, a, if a.calm { Pace::OVER } else { Pace { a: a.now + lead, d, from: 0.0 } })
    }
    /// The way of the dot through them.
    pub fn pen(&self) -> At { let s = self.stand.clone(); At::Way(Arc::new(move |t| s.lock().pen(t))) }
    /// Half the width of the dot while it writes, and at the end.
    pub fn dot(&self, asks: bool) -> (f64, f64) {
        let s = self.stand.lock();
        ((self.px * 0.187).min(13.0 * self.u).max(self.px * 0.135), if asks { self.px * 6.5 / 44.0 } else if s.script.end == End::Mark { self.px * 0.1 } else { s.script.r })
    }
    pub fn pace(&self) -> Pace { self.stand.lock().pace }
    /// Takes what is different. Says whether the dot has to write again.
    pub fn change(&mut self, note: Note, a: &Asked, lead: f64) -> Result<bool> {
        let was = std::mem::replace(&mut self.note, note);
        let (old, new) = (&was.style, &self.note.style);
        let again = old.color != new.color || old.font != new.font || old.bold != new.bold || old.italic != new.italic;
        let texts = (items(&was.text), items(&self.note.text));
        (self.gone, self.drawn) = (None, false);
        let px = match (new.size, old.size) { (Some(s), _) => s.clamp(crate::notes::SMALLEST, crate::notes::LARGEST) * self.k, (None, None) => self.px, (None, Some(_)) => 48.0 * self.u };
        let map = std::cell::OnceCell::new();
        let map = || map.get_or_init(|| Map::new(&(a.world.grab)(whole(self.screen)), self.screen, 12.0 * self.k));
        let not = taken(a.world, a.others, self.k);
        // larger, but beside what is there if that can be: then a little less will do
        let px = if px > self.px * 1.2 && self.note.style.fits && !matches!(self.note.place, Place::At(..) | Place::By(..)) {
            let mut found = (px, f64::MAX);
            for px in [1.0, 0.9, 0.8, 0.72, 0.65].map(|f| px * f).into_iter().filter(|p| *p >= self.px * 1.19) {
                let script = Script::new(a.tools, &self.note.text, &self.note.style, px, (self.screen.2 - self.screen.0) * 0.84, None)?;
                let size = (script.w + px * 0.3, script.h);
                let busy = match &self.note.place {
                    Place::Side(name) => { let at = aside(map(), name, size, &not, self.k); let r = (at.0, at.1, at.0 + size.0, at.1 + size.1); map().ground(r).0 + against(&not, r) }
                    _ => { let s = self.stand.lock(); room(map(), size, (s.x.to + s.script.w / 2.0, s.y.to + s.script.h / 2.0), &not, self.k).1 }
                };
                if busy < found.1 * 0.6 { found = (px, busy) }
                if busy <= CLEAR { break }
            }
            found.0
        } else { px };
        let grows = (px - self.px).abs() > 0.5;
        let takes = if a.calm { 0.0 } else { GROWS };
        let mut s = self.stand.lock();
        let wide_ = self.screen.2 - self.screen.0;
        let old_width = s.script.w;
        if grows || again || was.text != self.note.text {
            let most = if self.note.style.size.is_some() { wide_ * 0.84 } else { (wide_ * 0.62).min(px * 22.0) }.max(old_width.min(wide_ * 0.84) * (px / self.px).max(1.0));
            let script = Script::new(a.tools, &self.note.text, &self.note.style, px, most.min(wide_ * 0.92), None)?;
            let from = if again { 0.0 } else {
                // up to where both are the same
                let (mut i, mut same) = (0, 0);
                while i < texts.0.len() && i < texts.1.len() {
                    same = texts.0[i].0.chars().zip(texts.1[i].0.chars()).take_while(|(a, b)| a == b).count();
                    if texts.0[i] != texts.1[i] { break }
                    (i, same) = (i + 1, 0);
                }
                if i >= texts.1.len() { script.total } else { script.before(i, same) }
            };
            if again { self.old = Some((s.script.clone(), Inks { alone: true, ..self.inks(f64::MAX) }, a.now)) }
            if grows { s.grown = Way { from: s.grown.at(a.now) * self.px / px, to: 1.0, began: a.now, takes } }
            let write = from < script.total - 1.0;
            s.pace = if a.calm || !write { Pace { from: script.total, ..Pace::OVER } } else { Pace { a: a.now + lead, d: script.takes(self.u, from).min(1.4), from } };
            s.script = Arc::new(script);
        }
        let size = (s.script.w, s.script.h);
        let to = match (&self.note.place, was.place == self.note.place) {
            (Place::Side(name), same) if !same || grows => Some(aside(map(), name, size, &not, self.k)),
            (Place::At(x, y), false) => Some((*x, *y)),
            (Place::By(x, y), _) => Some((s.x.to + x * wide_, s.y.to + y * (self.screen.3 - self.screen.1))),
            // it grows around its middle, or as close to that as there is room
            (at, _) if grows => {
                let (x, y) = (s.x.to - (size.0 - old_width) / 2.0, s.y.to - (size.1 - size.1 * self.px / px) / 2.0);
                Some(if matches!(at, Place::At(..)) || px < self.px { (x, y) } else { room(map(), size, (x + size.0 / 2.0, y + size.1 / 2.0), &not, self.k).0 })
            }
            _ => None,
        };
        let to = inside(to.unwrap_or((s.x.to, s.y.to)), size, self.screen, self.k);
        s.x.go(to.0, a.now, takes);
        s.y.go(to.1, a.now, takes);
        let writes = s.pace.end() > a.now;
        drop(s);
        self.px = px;
        self.ticked.retain(|i, _| self.note.ticks.contains(i));
        for i in &self.note.ticks { self.ticked.entry(*i).or_insert(a.now); }
        (self.ink, self.edge, self.paper) = colors(&self.note.style, self.ground);
        self.looked = a.now - 10.0; // the ground at the new place is looked at next
        Ok(writes)
    }
    /// Somewhere else at once, or in a moment.
    pub fn moves_to(&mut self, at: Spot, now: f64, takes: f64) {
        let mut s = self.stand.lock();
        let to = inside(at, (s.script.w, s.script.h), self.screen, self.k);
        s.x.go(to.0, now, takes);
        s.y.go(to.1, now, takes);
        self.looked = now;
    }
    /// The area they take, now.
    pub fn area(&self, now: f64) -> Area {
        let s = self.stand.lock();
        let (x, y, g) = (s.x.at(now), s.y.at(now), s.grown.at(now));
        (x, y, x + s.script.w * g, y + s.script.h * g)
    }
    /// The line the last row stands on.
    pub fn foot(&self, now: f64) -> f64 { let s = self.stand.lock(); s.y.at(now) + s.script.rows.last().map_or(0.0, |r| r.y) * s.grown.at(now) }
    pub fn place(&self, now: f64) -> Spot { let s = self.stand.lock(); (s.x.at(now), s.y.at(now)) }
    pub fn sliding(&self, now: f64) -> bool { let s = self.stand.lock(); s.x.moves(now - 0.02) || s.y.moves(now - 0.02) }
    pub fn over_at(&self, now: f64) -> bool { self.gone.is_some_and(|t| now >= t + LEAVES) }
    /// Whether they look different from one moment to the next.
    pub fn lives(&self, now: f64) -> bool {
        let s = self.stand.lock();
        !self.drawn || s.script.moves(now, &s.pace) || s.grown.moves(now - 0.02) || self.gone.is_some_and(|t| now >= t) || self.old.as_ref().is_some_and(|o| now < o.2 + LEAVES + 0.03) || self.ticked.values().any(|t| now < t + 0.35) || self.cross.moves(now - 0.03)
    }
    fn inks(&self, now: f64) -> Inks {
        let gone = self.gone.filter(|_| now < f64::MAX).map_or(0.0, |t| ((now - t) / LEAVES).clamp(0.0, 1.0));
        Inks { ink: self.ink, edge: self.edge, gone: crate::form::sine(gone), alone: !self.held && !self.leaves, underline: self.note.style.underline, bold: self.note.style.bold && self.note.style.font.is_none(), ticked: self.ticked.clone(), calm: self.calm }
    }
    /// All that can be seen of them at this moment, with the paper behind them.
    pub fn seen(&self, now: f64) -> Area {
        let (a, e) = (self.area(now), 14.0 * self.k);
        let (x, y) = if self.paper.is_some() { ((self.px * 0.55 + 2.0).max(e), (self.px * 0.28 + 2.0).max(e)) } else { (e, e) };
        (a.0 - x, a.1 - y, a.2 + x, a.3 + y)
    }
    /// Room around them that belongs to their picture.
    pub fn margin(&self) -> f64 { self.px * 0.75 + 14.0 * self.k }
    /// Paints them with the top left corner at 0, 0.
    pub fn paint(&self, p: &Paint, now: f64) -> Result<()> {
        let (s, look) = (self.stand.lock().clone(), self.inks(now));
        let g = s.grown.at(now);
        if let Some(c) = self.paper {
            let (e, solid) = ((s.script.px * 0.55, s.script.px * 0.28), 1.0 - look.gone);
            let far = crate::form::span(now, s.pace.a - 0.3, 0.35, crate::form::out);
            let a = (-e.0 * g, -e.1 * g, (s.script.w * far + e.0) * g, (s.script.h + e.1) * g);
            if far > 0.0 { p.within(0.0, 0.0, 1.0, solid * far, |p| p.rounded(a, (s.script.px * 0.3 * g).min((a.3 - a.1) / 2.0), Some(c), None))? }
        }
        if let Some((script, inks, since)) = &self.old && now < since + LEAVES {
            script.paint(p, now, &Pace::OVER, &Inks { gone: crate::form::sine((now - since) / LEAVES), ..inks.clone() })?;
        }
        p.within(0.0, 0.0, g, 1.0, |p| s.script.paint(p, now, &s.pace, &look))?;
        let a = self.cross.at(now);
        if a > 0.0 {
            // to close them with the mouse: only while it rests on them
            let (at, r, on) = (cross(self.k), 11.0 * self.k, if self.ink == WHITE { INK } else { WHITE });
            p.within(0.0, 0.0, 1.0, a, |p| {
                p.circle(at, r, Some(self.ink), Some((on.solid(0.35), self.k)))?;
                for (a, b) in [(-1.0, 1.0), (1.0, -1.0)] {
                    let e = 3.6 * self.k;
                    p.stroke(&p.path(&[(at.0 - e * a, at.1 - e * b * a), (at.0 + e * a, at.1 + e * b * a)], false)?, on, 1.8 * self.k)?;
                }
                Ok(())
            })?;
        }
        Ok(())
    }
    /// What is behind them has changed: the ink that can be read there now.
    pub fn stands_on(&mut self, ground: Ground) {
        // the edge stays once it is there: words that change their look back and forth cannot be read
        let ground = Ground { calm: ground.calm && self.edge.is_none(), ..ground };
        let new = colors(&self.note.style, ground);
        if (new.0, new.1, new.2) != (self.ink, self.edge, self.paper) { (self.ink, self.edge, self.paper) = new; self.drawn = false }
        self.ground = ground;
    }
    pub fn bare(&self) -> bool { self.paper.is_none() }
}
/// Where the close button is, from their top left corner.
pub fn cross(k: f64) -> Spot { (-12.0 * k, -4.0 * k) }
