//! The one orange thing on the screen. Whatever Dive does, this is what shows it: a dot, a line, a picture, a triangle, and back.
//!
//! There is never a second one, and it never fades out to appear somewhere else: it always goes on from what it is and where it is.
//! What it has made stays behind in plain ink when it has to go on: words with a period of their own, a chart, a circle around something.
use std::collections::{HashMap, VecDeque};
use std::sync::Arc;

use dive_types::{Area as Pixels, Value};
use parking_lot::Mutex;

use crate::cues::Cue;
use crate::form::{At, BREATH, DOWN, Dot, Form, Hue, Kind, Look, Morph, ORANGE, POINTER, Size, Tri, YELLOW, mix, out, sine, span, takes};
use crate::glass::{Shared, World};
use crate::ground::{Ground, Map, NEVER, SELDOM, Taken, meet, taken, wide};
use crate::notes::{Do, INK, Note, Place, Style, WHITE, contrast};
use crate::picture::{Picture, Side};
use crate::script::{End, Pace, Script};
use crate::sketch::{Area, Spot};
use crate::surface::{self, Act, Bell, Button, Canvas, Color, Layer, Next, Paint, REGULAR, Result, SEMIBOLD, Sheet, Tools};
use crate::words::{Asked, CLEAR, EMPTY, LEAVES, Way, Words, colors, cross, room, unit, whole};

/// What Dive is doing, as far as the shape has a way of moving for it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mood {
    /// nothing
    #[default]
    Rest,
    /// it hears them
    Listens,
    Thinks,
    Works,
    /// it waits for a yes
    Asks,
    Done,
    Wrong,
    /// it does not listen
    Sleeps,
    /// it is not ready yet
    Starts,
    /// it only takes notes of what others say
    Overhears,
}
/// Something that goes on out of sight, as a small moon of the dot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Moon {
    /// a task, which goes round and round
    Runs,
    /// one that waits for their answer: yellow, and in its place
    Asks,
    /// it only keeps an eye on something, for as long as they want
    Keeps,
}
/// What the shape is told. A few of these come in a second, so their size does not matter.
#[allow(clippy::large_enum_variant)]
#[derive(Clone, Debug)]
pub enum Say {
    Mood(Mood),
    /// what goes on out of sight, by names. One that is missing has come to its end
    Moons(Vec<(String, Moon)>),
    /// how loud they speak, 0 to 1
    Voice(f64),
    /// what they said so far, and whether that is all
    Heard(String, bool),
    Cue(Cue),
    Note(Do),
    /// something to look at: its title and what it is, one after the other. None: it is no longer needed
    Show(Option<(String, Vec<Value>)>),
    /// marks that it draws itself, by their numbers
    Marks(Vec<u64>, bool),
    /// where it rests: a place on the screen it is on, and how far across and down that, 0 to 1. Without the second in the corner, where it always was
    Home(Option<Spot>, Option<Spot>),
    /// they hold it with the mouse, or have let it go
    Drag(Option<Spot>),
    /// the window that it has become is there, or it comes back out of that
    Tuck(bool),
    /// nothing moves by itself, whatever Windows says
    Still(bool),
    /// whether what they say is written at the foot of the screen
    Captions(bool),
    /// nobody listens, so yes and no stand below every question right away. Else they come when the mouse does, or when no answer comes
    Answers(bool),
}
/// What others may know of it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Seen {
    /// where the dot can be clicked and held, when it rests
    pub dot: Option<Area>,
    /// what it rests on: nothing, or words with this number
    pub on: Option<u64>,
    pub words: Vec<(u64, Area)>,
    /// how large a unit of the film is there
    pub unit: f64,
    pub what: &'static str,
    /// what it shows, for a screen reader
    pub says: String,
    /// where yes and no can be clicked
    pub answers: Option<[Area; 2]>,
    /// where the picture is that it shows
    pub shown: Option<Area>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Is { Rests, Sleeps, Hears, Thinks, Works, Writes(u64), Asks, Line, Shows, Marks, Pens, Acts, Types, Drags, Checks, Fails, Held, Hid }
/// Marks: their numbers, whether it draws them as a pen, and whether it has pointed there before
enum Scene { Write(Note), Show(String, Vec<Value>, f64), Marks(Vec<u64>, bool, bool), Ask(Box<Cue>), Done, Wrong }
struct Shown {
    title: String,
    left: VecDeque<Value>,
    /// the one on show, its middle, and when the line begins to become it
    now: Option<(Picture, Spot, f64)>,
    /// a unit of what is on show, and what it would be without its zoom
    u: f64,
    base: f64,
    room: Area,
    ground: Ground,
    /// the words that go with it
    note: Option<u64>,
    /// its lines stay behind in ink since
    inked: Option<f64>,
    gone: Option<f64>,
    /// how many were shown before this one
    n: usize,
    drawn: bool,
    /// its lines looked different this time, so its stops do too
    fresh: bool,
}
/// left, up: where the first of its lines begins, and how far it is above the foot. It moves there while more words come
struct Heard { words: Vec<(String, f64)>, over: Option<f64>, screen: Area, u: f64, ground: Ground, drawn: bool, left: Way, up: Way, foot: f64, room: Area }

/// Yes and no, below a question. Their places are seen from the corner of its words, so that they go along with those.
struct Answers { at: Spot, wide: [f64; 2], px: f64, ink: Color, edge: Option<Color>, since: f64, hot: [Way; 2], drawn: bool }
impl Answers {
    const WORDS: [&str; 2] = ["Yes", "No"];
    fn area(&self, i: usize) -> Area { let x = self.at.0 + if i == 1 { self.wide[0] + self.px * 1.5 } else { 0.0 }; (x, self.at.1, x + self.wide[i], self.at.1 + self.px * 1.3) }
    /// With room for a hand that shakes.
    fn touch(&self, i: usize, by: Spot) -> Area { let (a, e) = (self.area(i), self.px * 0.55); (a.0 - e + by.0, a.1 - e + by.1, a.2 + e + by.0, a.3 + e + by.1) }
}

pub struct Actor {
    world: Arc<World>,
    shared: Arc<Shared>,
    inbox: Arc<Mutex<Vec<Say>>>,
    seen: Arc<Mutex<Seen>>,
    tools: Arc<Tools>,
    morph: Morph,
    is: Is,
    since: f64,
    /// it may not go on before this
    busy: f64,
    mood: Mood,
    mooded: f64,
    voice: f64,
    level: f64,
    last: f64,
    scenes: VecDeque<Scene>,
    acts: VecDeque<Cue>,
    words: Vec<Words>,
    shown: Option<Shown>,
    marks: Vec<u64>,
    /// where the caption was told to be
    said: Option<Pixels>,
    /// where its words and pictures were told to be
    mine: Vec<(String, Pixels)>,
    /// they have said something since those marks came
    spoken: bool,
    heard: Option<Heard>,
    captions: bool,
    /// where it rests, on which screen, and a pixel for a point and a unit there
    home: Spot,
    /// a place on that screen, and how far across and down it
    wish: (Option<Spot>, Option<Spot>),
    screen: Area,
    k: f64,
    u: f64,
    still: bool,
    /// whatever Windows says
    forced: bool,
    /// the edge around it, where its color is hard to see
    edge: Way,
    rim: Color,
    looked: f64,
    touched: (u32, f64),
    filled: (bool, f64),
    tucked: bool,
    /// its moons, since when they are there and since when they are over
    moons: Vec<(String, Moon, f64, Option<f64>)>,
    held: Option<Spot>,
    told: Seen,
    /// where the last thing was that it did
    ask: Option<Area>,
    answers: Option<Answers>,
    unheard: bool,
    begun: bool,
    /// since when it works, and how much it did
    work: (f64, u32),
}
/// How large the dot is when nothing goes on, compared with the film: there the screen is empty, here people work on it.
const SMALL: f64 = 0.38;
/// How far its moons are from its middle, in units of the film.
const ORBIT: f64 = 32.0;
/// The radius of the dot at rest, in units of its screen.
pub const RESTS: f64 = 17.0 * SMALL;
/// How large it is while it hears somebody: as in the film, whose camera is close to it then.
const HEARS: f64 = 0.95;
const ASK: u64 = u64::MAX;
/// How long nobody has to touch anything until it holds still, in seconds.
const NOBODY: f64 = 90.0;
fn color(c: [f64; 3]) -> Color { Color(c[0].round() as u8, c[1].round() as u8, c[2].round() as u8, 255) }

impl Actor {
    pub(crate) fn new(world: Arc<World>, shared: Arc<Shared>, inbox: Arc<Mutex<Vec<Say>>>, seen: Arc<Mutex<Seen>>) -> Result<Self> {
        let mut me = Self {
            world, shared, inbox, seen, tools: surface::tools()?, morph: Morph { from: Look::Line { at: (0.0, 0.0), half: 0.0, k: 0.0 }, to: Look::Line { at: (0.0, 0.0), half: 0.0, k: 0.0 }, s: 0.0, d: 0.0 }, is: Is::Rests, since: 0.0, busy: 0.0, mood: Mood::Rest, mooded: 0.0, voice: 0.0, level: 0.0, last: 0.0,
            scenes: VecDeque::new(), acts: VecDeque::new(), words: vec![], shown: None, marks: vec![], said: None, mine: vec![], spoken: false, heard: None, captions: true, home: (0.0, 0.0), wish: (None, None), screen: (0.0, 0.0, 1.0, 1.0), k: 1.0, u: 1.0, still: false, forced: false, edge: Way::still(0.0), rim: INK, looked: 0.0, touched: (0, 0.0), tucked: false, moons: vec![], filled: (false, 0.0), held: None, told: Seen::default(), ask: None, answers: None, unheard: false, begun: false, work: (0.0, 0),
        };
        me.settle();
        Ok(me)
    }
    /// Finds the place where it rests.
    fn settle(&mut self) {
        let screens = (self.world.screens)();
        let s = self.wish.0.and_then(|at| screens.iter().find(|s| s.0 as f64 <= at.0 && at.0 < s.2 as f64 && s.1 as f64 <= at.1 && at.1 < s.3 as f64)).or(screens.first()).copied().unwrap_or((0, 0, 1920, 1080));
        (self.screen, self.k) = (wide(s), (self.world.scale)(s));
        self.u = unit(self.screen, self.k);
        let w = wide((self.world.work)(s));
        self.home = match self.wish.1 {
            Some(f) => (self.screen.0 + f.0 * (self.screen.2 - self.screen.0), self.screen.1 + f.1 * (self.screen.3 - self.screen.1)),
            None => (w.2 - 34.0 * self.k, w.3 - 34.0 * self.k),
        };
        let e = 12.0 * self.k;
        self.home = (self.home.0.clamp(self.screen.0 + e, self.screen.2 - e), self.home.1.clamp(self.screen.1 + e, self.screen.3 - e));
    }
    fn on(&self, at: Spot) -> (Area, f64) {
        (self.world.screens)().iter().map(|s| (wide(*s), *s)).find(|(s, _)| s.0 <= at.0 && at.0 < s.2 && s.1 <= at.1 && at.1 < s.3).map_or((self.screen, self.k), |(a, s)| (a, (self.world.scale)(s)))
    }

    // --- from one to the next -----------------------------------------------------
    fn middle(&self, now: f64) -> Spot { let f = self.morph.form(now, 0.0).bounds(); if let (true, l) = (self.morph.over(now), &self.morph.to) { l.middle(now) } else { ((f.0 + f.2) / 2.0, (f.1 + f.3) / 2.0) } }
    /// Becomes this, from whatever it is at this moment.
    fn turn(&mut self, to: Look, d: f64, now: f64) {
        let from = if self.morph.over(now) { self.morph.to.clone() } else if matches!(self.morph.from, Look::Mid(_)) || matches!(self.morph.to, Look::Mid(_)) { Look::Still(Arc::new(self.morph.form(now, self.voice))) } else { Look::Mid(Arc::new(self.morph.clone())) };
        self.morph = Morph { from, to, s: now, d: if self.still { 0.0 } else { d } };
    }
    /// Becomes a dot that is there from d seconds on. A dot goes there as it is, anything else turns into one on the way.
    #[allow(clippy::too_many_arguments)]
    fn dot(&mut self, at: At, r: f64, breath: f64, hears: f64, hue: [f64; 3], d: f64, now: f64) {
        let d = if self.still { 0.0 } else { d };
        if let (Look::Dot(o), true) = (&self.morph.to, d > 0.0) {
            let was = o.r.at(now) - breath * (now / BREATH * std::f64::consts::TAU + 1.0).sin();
            let c = if o.c.at(now) == hue { Hue::still(hue) } else { Hue { first: o.c.at(now), then: Some((now, d.min(0.3), hue)) } };
            let at = At::Blend(Arc::new(o.at.clone().settled(now)), Arc::new(at), now, d);
            self.morph.to = Look::Dot(Dot { at, r: Size { first: was, then: vec![(now, d, r)], breath }, c, hears });
            return;
        }
        // from something far away it forms where that is and then goes on, so that it does not only stretch across the screen
        self.turn(Look::Dot(Dot { at, r: Size { first: r, then: vec![], breath }, c: Hue::still(hue), hears }), d, now);
    }
    /// Seconds for a way of that length, from 0.5 as in the film to 0.8 across a screen.
    fn far(&self, from: Spot, to: Spot) -> f64 { (0.42 + (from.0 - to.0).hypot(from.1 - to.1) / self.u / 2600.0).clamp(0.5, 0.85) }
    fn go(&mut self, is: Is, now: f64) {
        if is != self.is {
            // what it leaves behind goes on as ink
            match self.is {
                Is::Writes(id) => if let Some(w) = self.words.iter_mut().find(|w| w.note.id == id) { (w.held, w.drawn) = (false, false) },
                Is::Asks => if let Some(w) = self.words.iter_mut().find(|w| w.note.id == ASK) { (w.held, w.drawn) = (false, false) },
                Is::Shows if is != Is::Line => if let Some(s) = &mut self.shown { s.inked.get_or_insert(now); s.drawn = false },
                // what was marked for the last thing they said turns into what comes next, and only within one task it stays behind
                Is::Marks if self.spoken && !matches!(is, Is::Marks | Is::Held | Is::Rests | Is::Sleeps | Is::Hid | Is::Hears) => { self.shared.finish(&self.marks); self.marks.clear() }
                Is::Marks => { self.shared.hold(&self.marks, false); if is != Is::Marks { self.marks.clear() } }
                _ => {}
            }
        }
        (self.is, self.since) = (is, now);
    }
    fn asked<'a>(&'a self, others: &'a [Taken], now: f64) -> Asked<'a> { Asked { world: &self.world, tools: &self.tools, others, now, calm: self.still, dot: self.middle(now) } }
    fn others(&self, id: u64) -> Vec<Taken> {
        let mut all: Vec<Taken> = self.words.iter().filter(|w| w.note.id != id && w.gone.is_none()).map(|w| (w.area(f64::MAX), NEVER)).collect();
        all.extend(self.shown.as_ref().filter(|s| s.gone.is_none()).map(|s| (s.room, NEVER)));
        // and where what they say is going to stand
        if self.captions { all.extend((self.world.screens)().into_iter().map(|s| { let (s, k) = (wide(s), (self.world.scale)(s)); (usual(self.foot(s, k), s, k), SELDOM) })) }
        all
    }
    /// The strip at the bottom of a screen for what they say, and the line it stands on: as far up as in the film, or right above the taskbar.
    fn foot(&self, screen: Area, k: f64) -> (Area, f64) {
        let ((px, w), mid) = (caption(screen, k), (screen.0 + screen.2) / 2.0);
        let work = (self.world.screens)().into_iter().find(|s| wide(*s) == screen).map_or(screen, |s| wide((self.world.work)(s)));
        let foot = (screen.3 - (px * 1.5).max((screen.3 - screen.1) * 0.055)).min(work.3 - px * 0.9);
        ((mid - w / 2.0 - px, foot - px * 5.0, mid + w / 2.0 + px, foot + px * 0.6), foot)
    }

    // --- what it is told ----------------------------------------------------------
    fn take(&mut self, m: Say, now: f64) -> Result<()> {
        match m {
            Say::Mood(m) => {
                if m == self.mood { return Ok(()) }
                let was = std::mem::replace(&mut self.mood, m);
                self.mooded = now;
                if m == Mood::Works && !matches!(was, Mood::Works | Mood::Asks) { self.work = (now, 0) }
                if m == Mood::Asks { self.work.1 += 9 }
                if m == Mood::Listens { self.spoken = true }
                match m {
                    Mood::Done if matches!(was, Mood::Works | Mood::Thinks | Mood::Asks) => self.scenes.push_back(Scene::Done),
                    Mood::Wrong => self.scenes.push_back(Scene::Wrong),
                    _ => {}
                }
                if was == Mood::Asks { self.answered(now) }
            }
            Say::Moons(all) => {
                let rests = matches!(self.is, Is::Rests);
                for m in self.moons.iter_mut().filter(|m| m.3.is_none()) {
                    match all.iter().find(|a| a.0 == m.0) {
                        Some(a) => m.1 = a.1,
                        None => {
                            m.3 = Some(now);
                            // it falls into the dot, which swells a little
                            if let (true, Look::Dot(d)) = (rests && !self.still, &mut self.morph.to) {
                                let r = 17.0 * SMALL * self.u;
                                d.r.then.extend([(now + 0.34, 0.1, r * 1.4), (now + 0.46, 0.3, r)]);
                            }
                        }
                    }
                }
                for (name, kind) in all { if !self.moons.iter().any(|m| m.0 == name && m.3.is_none()) { self.moons.push((name, kind, now, None)) } }
            }
            // a quiet room is a hundredth: less than a tenth of a pixel, and it would have the dot drawn anew at every frame
            Say::Voice(v) => self.level = if v < 0.025 { 0.0 } else { v.min(1.0) },
            Say::Heard(text, over) => self.hears(&text, over, now),
            Say::Cue(c) => self.cue(c, now)?,
            Say::Note(d) => self.note(d, now)?,
            Say::Show(None) => {
                self.scenes.retain(|s| !matches!(s, Scene::Show(..)));
                if let Some(s) = &mut self.shown {
                    s.gone.get_or_insert(now);
                    if let Some(w) = s.note.and_then(|id| self.words.iter_mut().find(|w| w.note.id == id)) { w.gone.get_or_insert(now); }
                }
            }
            Say::Show(Some((title, views))) => {
                self.scenes.retain(|s| !matches!(s, Scene::Show(..)));
                self.scenes.push_back(Scene::Show(title, views, now));
            }
            Say::Marks(ids, pens) => self.scenes.push_back(Scene::Marks(ids, pens, false)),
            Say::Home(on, part) => {
                self.wish = (on, part);
                self.settle();
                if matches!(self.is, Is::Rests | Is::Sleeps) && self.begun { let is = self.is; self.go(Is::Held, now); self.rest(is, now) }
            }
            Say::Drag(to) => self.drag(to, now),
            Say::Tuck(on) => {
                self.tucked = on;
                // the window draws it in the same place, so it goes and comes from one picture to the next
                if on && matches!(self.is, Is::Rests | Is::Sleeps) { self.hides(now, 0.0) }
                if !on && self.is == Is::Hid && !self.filled.0 {
                    self.rest(Is::Rests, now);
                    if let Look::Dot(d) = &mut self.morph.to { (d.at, d.r.first) = (At::Rest(self.home, SMALL * self.u), 17.0 * SMALL * self.u); d.r.then.clear() }
                }
            }
            Say::Still(on) => (self.forced, self.still) = (on, on || surface::calm()),
            Say::Captions(on) => { self.captions = on; if !on { self.heard = None } }
            Say::Answers(on) => self.unheard = on,
        }
        Ok(())
    }
    fn hears(&mut self, text: &str, over: bool, now: f64) {
        if !self.captions { return }
        let new: Vec<&str> = text.split_whitespace().collect();
        if new.is_empty() { if let Some(h) = &mut self.heard { h.over.get_or_insert(now); } return }
        let fresh = self.heard.as_ref().is_none_or(|h| h.over.is_some());
        if fresh {
            let (screen, k) = self.on(self.middle(now));
            let foot = (screen.0 + (screen.2 - screen.0) * 0.25, screen.3 - 150.0 * k, screen.2 - (screen.2 - screen.0) * 0.25, screen.3 - 40.0 * k);
            let ground = Map::new(&(self.world.grab)(whole(foot)), foot, 12.0 * k).ground(foot).1;
            let (mut room, mut foot) = self.foot(screen, k);
            // above what stands there because they have put it there
            let (px, was) = (caption(screen, k).0, foot);
            let there: Vec<Area> = self.others(0).into_iter().filter(|o| o.1 >= NEVER).map(|o| o.0).collect();
            while let Some(o) = there.iter().find(|o| meet(**o, usual((room, foot), screen, k))) { foot = o.1 - px * 0.9 }
            if foot < (screen.1 + screen.3) / 2.0 { foot = was }
            (room.1, room.3) = (room.1 + foot - was, room.3 + foot - was);
            self.heard = Some(Heard { words: vec![], over: None, screen, u: k, ground, drawn: false, left: Way::still(f64::NAN), up: Way::still(0.0), foot, room });
        }
        let Some(h) = &mut self.heard else { return };
        let mut born = h.words.last().map_or(now, |w| w.1.max(now));
        let mut words: Vec<(String, f64)> = vec![];
        for (i, w) in new.into_iter().enumerate() {
            match h.words.get(i) { Some(o) if o.0 == w || i + 1 < h.words.len() => words.push((w.into(), o.1)), _ => { words.push((w.into(), born)); born += 0.04 } }
        }
        (h.words, h.drawn) = (words, false);
        if over { h.over = Some(now) }
        // the lines stay in the middle while they get longer
        if let Ok((_, rows)) = Self::lines_of(&self.tools, h) {
            let (left, up) = (rows.last().map_or(0.0, |r| r.1) / 2.0, rows.len() as f64 - 1.0);
            if h.left.to.is_nan() { (h.left, h.up) = (Way::still(left), Way::still(up)) }
            let takes = if self.still { 0.0 } else { 0.3 };
            h.left.go(left, now, takes);
            h.up.go(up, now, takes);
        }
    }
    fn note(&mut self, d: Do, now: f64) -> Result<()> {
        match d {
            Do::Write(note) => {
                if let Some(i) = self.words.iter().position(|w| w.note.id == note.id && w.gone.is_none()) {
                    let others = self.others(note.id);
                    let mut w = self.words.remove(i);
                    let writes = w.change(note, &self.asked(&others, now), 0.36);
                    let (id, free) = (w.note.id, self.acts.is_empty() && !matches!(self.is, Is::Acts | Is::Types | Is::Drags | Is::Asks | Is::Held));
                    self.words.insert(i, w);
                    // it goes back into the line where that is different, or comes to stand at the end of what was changed
                    if free && (writes? || self.is != Is::Writes(id)) { self.writes(id, now, 0.4) }
                } else if let Some(Scene::Write(n)) = self.scenes.iter_mut().find(|s| matches!(s, Scene::Write(n) if n.id == note.id)) { *n = note } else { self.scenes.push_back(Scene::Write(note)) }
            }
            Do::Off(id) => {
                if let Some(w) = self.words.iter_mut().find(|w| w.note.id == id && w.gone.is_none()) { let end = w.pace().end(); w.gone.get_or_insert(if end > now { end + 0.3 } else { now }); }
                else { self.scenes.retain(|s| !matches!(s, Scene::Write(n) if n.id == id)) }
            }
            Do::Clear => {
                self.scenes.retain(|s| !matches!(s, Scene::Write(_)));
                for w in self.words.iter_mut().filter(|w| w.note.id != ASK) { w.gone.get_or_insert(now); }
            }
        }
        Ok(())
    }
    fn answered(&mut self, now: f64) {
        self.ask = None;
        self.scenes.retain(|s| !matches!(s, Scene::Ask(_)));
        // it goes on with what it asked about, also before the next step is told
        if self.mood == Mood::Asks { (self.mood, self.mooded) = (Mood::Works, now) }
        for w in self.words.iter_mut().filter(|w| w.note.id == ASK) { w.gone.get_or_insert(now + 0.1); }
        if self.is == Is::Asks { self.busy = now }
    }
    fn cue(&mut self, c: Cue, now: f64) -> Result<()> {
        match c.k.as_str() {
            "ask" => {
                self.acts.clear();
                self.scenes.retain(|s| !matches!(s, Scene::Ask(_)));
                let Some(b) = c.area.filter(|_| !self.still) else { return self.asks(&c, now) };
                // it flies to the button, points at it and turns yellow. Then it asks
                let (screen, k) = self.on(((b.0 + b.2) / 2.0, (b.1 + b.3) / 2.0));
                let u = unit(screen, k);
                let (to, aim) = if b.0 - 90.0 * u > screen.0 { ((b.0 - 34.0 * u, (b.1 + b.3) / 2.0), 0.0) } else { ((b.2 + 34.0 * u, (b.1 + b.3) / 2.0), std::f64::consts::PI) };
                self.rims(to, now);
                let t = self.triangle(u * 0.6, false, now);
                t.k = u * 0.6;
                t.go(now, now, 0.24, to, aim);
                t.c = Hue { first: t.c.at(now), then: Some((now + 0.16, 0.14, YELLOW)) };
                self.go(Is::Acts, now);
                self.busy = now + 0.3;
                self.scenes.push_front(Scene::Ask(Box::new(c)));
            }
            "clear" => self.answered(now),
            _ => {
                // what cannot be shown in time any more is left out: the clicks do not wait
                if self.acts.len() > 2 { self.acts.pop_front(); }
                self.acts.push_back(c);
            }
        }
        Ok(())
    }
    fn asks(&mut self, c: &Cue, now: f64) -> Result<()> {
                self.words.retain(|w| w.note.id != ASK);
                let note = Note { id: ASK, text: c.words.clone().unwrap_or_default(), style: Style::default(), place: c.area.map_or(Place::Free, Place::Near), ..Default::default() };
                let others = self.others(ASK);
                let lead = if self.still { 0.0 } else { 0.25 };
                let w = Words::asks(note, c.area, &self.asked(&others, now), lead)?;
                self.ask = c.area;
                // the triangle has just come to the button, or it is somewhere else: a dot forms there, turns yellow, and goes to the beginning of the line
                let (pen, r) = (w.pen(), w.dot(true));
                let pace = w.pace();
                self.words.push(w);
                self.go(Is::Asks, now);
                let pen = At::Hops(Arc::new(pen), pace.end() + 0.4, self.u);
                let (pen, d) = if self.still { (pen, 0.0) } else { (self.first_here(pen, now), 0.3) };
                self.dot(pen, r.0, 0.0, 0.0, YELLOW, d, now);
                self.shrinks(r, pace);
                self.busy = pace.end();
                Ok(())
    }
    /// The dot becomes as small as the period just before it gets there.
    fn shrinks(&mut self, r: (f64, f64), pace: Pace) {
        if let Look::Dot(d) = &mut self.morph.to { d.r.then.push((pace.end() - 0.3, 0.3, r.1)) }
    }
    /// From a triangle the dot forms where that is, and only then goes to where it writes.
    fn first_here(&self, pen: At, now: f64) -> At { if self.morph.to.kind() == Kind::Tri { At::Blend(Arc::new(At::Still(self.middle(now))), Arc::new(pen), now + 0.15, 0.4) } else { pen } }
    /// The dot goes into these words and writes them.
    fn writes(&mut self, id: u64, now: f64, lead: f64) {
        let Some(w) = self.words.iter_mut().find(|w| w.note.id == id) else { return };
        (w.held, w.drawn) = (true, false);
        let (pen, r, pace) = (w.pen(), w.dot(false), w.pace());
        let from = self.morph.to.kind();
        self.go(Is::Writes(id), now);
        // on the way it is there a moment after the first letter begins, as in the film
        let pen = if self.still { pen } else { self.first_here(pen, now) };
        self.dot(pen, r.0, 0.0, 0.0, ORANGE, match from { Kind::Dot => lead, Kind::Tri => 0.3, _ => lead.max(takes(from, Kind::Dot)) }, now);
        self.shrinks(r, pace);
        self.busy = pace.end().max(now + lead);
    }

    // --- acting ---------------------------------------------------------------------
    /// The triangle, from whatever there is. quick: something is clicked right now.
    fn triangle(&mut self, k: f64, quick: bool, now: f64) -> &mut Tri {
        if !matches!(self.morph.to, Look::Tri(_)) {
            let at = self.middle(now);
            let hue = if let Look::Dot(d) = &self.morph.to { d.c.at(now) } else { ORANGE };
            let c = if hue == ORANGE { Hue::still(ORANGE) } else { Hue { first: hue, then: Some((now + 0.1, 0.3, ORANGE)) } };
            let from = self.morph.to.kind();
            let tri = Tri { way: vec![crate::form::Leg { s: f64::MIN / 4.0, d: 0.0, x: at.0, y: at.1, aim: if from == Kind::Picture { DOWN } else { POINTER } }], press: vec![], nudge: vec![], k, c, turns: None };
            self.turn(Look::Tri(tri), takes(from, Kind::Tri).min(if quick { 0.1 } else { 0.3 }), now);
        }
        let Look::Tri(t) = &mut self.morph.to else { unreachable!("it has just become one") };
        t.turns = None;
        t
    }
    fn act(&mut self, c: Cue, now: f64) -> Result<()> {
        self.work.1 += 1;
        let target = c.area.unwrap_or((c.x, c.y, c.x, c.y));
        let mid = if c.x != 0.0 || c.y != 0.0 { (c.x, c.y) } else { ((target.0 + target.2) / 2.0, (target.1 + target.3) / 2.0) };
        let (screen, k) = self.on(mid);
        let u = unit(screen, k);
        let size = c.area.map_or(0.5, |a| ((a.3 - a.1) / u / 80.0).clamp(0.38, 0.55)) * u;
        let at = self.middle(now);
        let (long, still) = ((at.0 - mid.0).hypot(at.1 - mid.1) / u, self.still);
        self.rims(mid, now);
        // the click happens now, so it is there as good as at once
        let fly = |calm: bool| if still { 0.0 } else if calm { 0.22 } else { (0.05 + long * 0.00005).clamp(0.06, 0.12) };
        let near = long < 14.0;
        match c.k.as_str() {
            "type" => return self.types(&c, target, u, now),
            "drag" => {
                let start = c.points.first().copied().unwrap_or(mid);
                let t = self.triangle(size, true, now);
                t.go(now, now, fly(false), start, POINTER);
                self.go(Is::Drags, now);
                self.busy = now + 0.15;
            }
            "scroll" => {
                let aim = if c.dy > 0.0 { -DOWN } else { DOWN };
                let d = if near { 0.12 } else { fly(false) };
                let t = self.triangle(size, true, now);
                t.go(now, now, d, mid, aim);
                t.nudge = (0..3).map(|i| now + d + i as f64 * 0.2).collect();
                self.go(Is::Acts, now);
                self.busy = now + d + 0.62;
            }
            k => {
                // near an edge of the screen the body lies on the side that has room
                let far = |aim: f64| { let (x, y) = (mid.0 - aim.cos() * 52.0 * size, mid.1 - aim.sin() * 52.0 * size); (screen.0 - x).max(x - screen.2).max(screen.1 - y).max(y - screen.3).max(0.0) };
                let aim = [POINTER, -std::f64::consts::PI - POINTER, -POINTER, std::f64::consts::PI + POINTER].into_iter().min_by(|a, b| far(*a).total_cmp(&far(*b))).unwrap_or(POINTER);
                let tip = (mid.0 - aim.cos() * 11.0 * size, mid.1 - aim.sin() * 11.0 * size);
                let calm = matches!(k, "aim" | "hover" | "point");
                let d = if near { 0.0 } else { fly(calm) };
                let first = !matches!(self.morph.to, Look::Tri(_));
                let t = self.triangle(size, !calm, now);
                t.k = size;
                if !near { t.go(now, now + if first && calm { 0.05 } else { 0.0 }, d, tip, aim) }
                let there = t.way.last().map_or(now, |l| l.s + l.d).max(now);
                if !calm { t.press.push(there + 0.02) }
                if k == "point" { t.nudge = vec![there + 0.15, there + 0.5] }
                self.go(Is::Acts, now);
                self.busy = there + if calm { 0.02 } else { 0.12 };
            }
        }
        Ok(())
    }
    /// It goes into the field and the letters come up behind it: they are those of the app, so the dot only runs along with them.
    fn types(&mut self, c: &Cue, field: Area, u: f64, now: f64) -> Result<()> {
        let text: String = c.words.as_deref().unwrap_or("").lines().next().unwrap_or("").chars().take(240).collect();
        let high = field.3 - field.1;
        let px = (high * 0.46).clamp(9.0 * u, 26.0 * u);
        let pad = (high * 0.32).min(18.0 * u);
        let s = Script::new(&self.tools, if text.trim().is_empty() { "x" } else { &text }, &Style::default(), px, f64::MAX, Some(End::Open))?;
        // a long text runs on inside of the field
        let most = (field.2 - field.0 - pad * 2.0).max(px);
        let squeeze = (most / s.w.max(1.0)).min(1.0);
        let foot = if high > px * 3.4 { field.1 + pad + px } else { (field.1 + field.3) / 2.0 + px * 0.35 };
        let d = if self.still { 0.0 } else { (0.1 + text.chars().count() as f64 * 0.004).clamp(0.12, 0.4) };
        let pace = Pace { a: now + if self.still { 0.0 } else { 0.06 }, d, from: 0.0 };
        let (left, base) = (field.0 + pad, foot - s.rows[0].y);
        let pen = At::Way(Arc::new(move |t| { let p = s.at(t, &pace); (left + p.0 * squeeze, base + p.1) }));
        self.go(Is::Types, now);
        self.dot(pen, px * 0.19, 0.0, 0.0, ORANGE, 0.1, now);
        self.busy = pace.end();
        Ok(())
    }
    /// The words it is the period of.
    fn stands(&self) -> Option<u64> { match self.is { Is::Writes(id) => Some(id), Is::Asks => self.words.iter().any(|w| w.note.id == ASK && w.gone.is_none()).then_some(ASK), _ => None } }
    fn drag(&mut self, to: Option<Spot>, now: f64) {
        match to {
            Some(at) => {
                let on = self.stands();
                if let (Some(id), Some(was)) = (on, self.held) {
                    if let Some(w) = self.words.iter_mut().find(|w| w.note.id == id) { let p = w.place(now); w.moves_to((p.0 + at.0 - was.0, p.1 + at.1 - was.1), now, 0.0) }
                } else if on.is_none() {
                    if self.is != Is::Held { self.go(Is::Held, now); }
                    let r = 17.0 * SMALL * 1.35 * self.u;
                    self.dot(At::Still(at), r, 0.0, 0.0, ORANGE, 0.05, now);
                }
                self.held = Some(at);
                self.busy = now + 0.1;
            }
            None => {
                let at = self.held.take();
                if let (Is::Held, Some(at)) = (self.is, at) {
                    let (screen, _) = self.on(at);
                    self.wish = (Some(at), Some(((at.0 - screen.0) / (screen.2 - screen.0), (at.1 - screen.1) / (screen.3 - screen.1))));
                    self.settle();
                    self.rest(Is::Rests, now);
                }
            }
        }
    }

    // --- showing --------------------------------------------------------------------
    /// Finds the room for everything that is to be shown, and has the dot write what goes with it.
    fn shows(&mut self, title: String, views: Vec<Value>, now: f64) -> Result<()> {
        let under = self.scenes.iter().position(|s| matches!(s, Scene::Write(n) if n.place == Place::Under)).and_then(|i| self.scenes.remove(i));
        let under = if let Some(Scene::Write(n)) = under { Some(n) } else { None };
        if let Some(s) = self.shown.take() && let Some(w) = s.note.and_then(|id| self.words.iter_mut().find(|w| w.note.id == id)) { w.gone.get_or_insert(now); }
        let minutes = (self.world.time)();
        let n = views.len();
        let made: Vec<Picture> = views.iter().enumerate().filter_map(|(i, v)| Picture::new(&self.tools, v, if i + 1 == n { &title } else { "" }, minutes).ok()).collect();
        if made.is_empty() {
            if let Some(n) = under { self.scenes.push_front(Scene::Write(Note { place: Place::Free, ..n })) }
            return Ok(());
        }
        let (screen, k) = self.on(self.middle(now));
        let u = unit(screen, k);
        let map = Map::new(&(self.world.grab)(whole(screen)), screen, 12.0 * k);
        let not = taken(&self.world, &self.others(0), k);
        let all = made.iter().map(|p| (p.area, p.zoom)).fold((0.0f64, 0.0f64), |s, (a, z)| (s.0.max((a.2 - a.0) * z), s.1.max((a.3 - a.1) * z)));
        // a short sentence before pictures that follow each other is written large and makes room for them, as in the film. Any other stays below
        let headline = under.as_ref().is_some_and(|n| views.len() > 1 && n.text.chars().count() <= 34 && !n.text.contains('\n'));
        let mid = ((screen.0 + screen.2) / 2.0, (screen.1 + screen.3) / 2.0);
        let mut best: Option<(f64, Spot, f64, Option<Script>, Spot)> = None;
        for g in [1.0, 0.86, 0.72, 0.6, 0.5] {
            let g = g * u;
            let script = match &under { Some(n) if !headline => Some(Script::new(&self.tools, &n.text, &n.style, n.style.size.map_or(if n.text.chars().count() > 90 { 28.0 } else { 36.0 } * g, |s| s * k).max(17.0 * k), (all.0 * g).max(560.0 * g), None)?), _ => None };
            let (w, h) = (script.as_ref().map_or(0.0, |s| s.w).max(all.0 * g), all.1 * g + script.as_ref().map_or(0.0, |s| s.h + 34.0 * g));
            if (w > (screen.2 - screen.0) * 0.94 || h > (screen.3 - screen.1) * 0.86) && g > 0.51 * u { continue }
            let (at, busy) = room(&map, (w, h), mid, &not, k);
            if best.as_ref().is_none_or(|b| busy < b.2 * 0.6) { best = Some((g, at, busy, script, (w, h))) }
            if busy <= EMPTY || busy <= CLEAR && g < 0.8 * u { break }
        }
        let Some((g, at, _, script, size)) = best else { return Ok(()) };
        let room = (at.0, at.1, at.0 + size.0, at.1 + size.1);
        let ground = map.ground(room).1;
        let mut lead = 0.0;
        let mut note = None;
        if let Some(n) = under {
            let id = n.id;
            let others = self.others(id);
            let w = match script {
                Some(s) => { let place = (room.0 + (size.0 - s.w) / 2.0, room.1 + all.1 * g + 34.0 * g); Words::at(n, (screen, k), s, place, ground, &self.asked(&others, now), 0.45) }
                None => Words::new(Note { place: Place::Free, ..n }, &self.asked(&others, now), 0.45)?,
            };
            lead = w.pace().end() - now;
            self.words.push(w);
            self.writes(id, now, 0.5);
            if headline { lead += 0.6 } else { (note, lead) = (Some(id), lead + 0.12) }
        }
        self.shown = Some(Shown { title, left: views.into(), now: None, u: g, base: g, room: (room.0, room.1, room.2, room.1 + all.1 * g), ground, note, inked: None, gone: None, n: 0, drawn: false, fresh: false });
        self.busy = now + lead.max(0.0);
        if lead == 0.0 { self.next_view(now)?; }
        Ok(())
    }
    /// The next thing to look at: first the line, then what the line becomes.
    fn next_view(&mut self, now: f64) -> Result<bool> {
        let minutes = (self.world.time)();
        let wrote = if let Is::Writes(id) = self.is { self.words.iter().find(|w| w.note.id == id).map(|w| (w.area(now), w.foot(now))) } else { None };
        let Some(s) = &mut self.shown else { return Ok(false) };
        if s.gone.is_some() { return Ok(false) }
        let Some(v) = s.left.pop_front() else { return Ok(false) };
        let last = s.left.is_empty();
        let Ok(p) = Picture::new(&self.tools, &v, if last { &s.title } else { "" }, minutes) else { return Ok(true) };
        s.u = s.base * p.zoom;
        let mid = ((s.room.0 + s.room.2) / 2.0, (s.room.1 + s.room.3) / 2.0);
        let at = (mid.0 - (p.area.0 + p.area.2) / 2.0 * s.u, mid.1 - (p.area.1 + p.area.3) / 2.0 * s.u);
        let first = s.n == 0;
        // under the words it has just written, as wide as they are
        let (line, half) = match wrote { Some((a, foot)) => (((a.0 + a.2) / 2.0, foot + 44.0 * s.base), (a.2 - a.0) / 2.0), None => ((at.0 + p.line.0.0 * s.u, at.1 + p.line.0.1 * s.u), p.line.1 * s.u) };
        let (draws, holds) = if wrote.is_some() || first { (0.6, 0.8) } else { (0.5, 0.5) };
        let u = s.u;
        s.n += 1;
        // from one picture to the next as in the film: a clock or a map needs no line between them, and neither does the check mark after a deed
        let (from, kind) = (self.morph.to.kind(), v["kind"].as_str().unwrap_or(""));
        if wrote.is_none() && (from == Kind::Picture && matches!(kind, "clock" | "map" | "part") || from == Kind::Tri && (kind == "check" || v["name"] == "check")) {
            (s.now, s.drawn, s.inked) = (Some((p, at, now)), false, None);
            self.becomes(now);
            return Ok(true);
        }
        (s.now, s.drawn, s.inked) = (Some((p, at, now + holds)), false, None);
        // a headline has been read by now and leaves
        if let (Some(_), None, Is::Writes(id)) = (wrote, s.note, self.is) && let Some(w) = self.words.iter_mut().find(|w| w.note.id == id) { w.leaves = true; w.gone.get_or_insert(now + 0.55); }
        self.go(Is::Line, now);
        self.turn(Look::Line { at: line, half, k: u }, draws, now);
        self.busy = now + if self.still { 0.0 } else { holds };
        Ok(true)
    }
    /// The line becomes the picture.
    fn becomes(&mut self, now: f64) {
        let Some(s) = &mut self.shown else { return };
        let Some((p, at, since)) = &mut s.now else { return };
        *since = now;
        let (look, d, done, last, n) = (p.look(*at, s.u, now), p.takes, p.done(), s.left.is_empty(), s.n);
        s.drawn = false;
        self.go(Is::Shows, now);
        self.turn(look, d, now);
        self.busy = now + if last { done + 0.4 } else { (d + if n == 1 { 1.0 } else { 0.65 }).max(done + 0.3) };
    }
    /// Flies to something and points at it twice, before it becomes the ring around it. False: there is no need or no room for that.
    fn points(&mut self, ids: &[u64], now: f64) -> bool {
        let b = self.shared.lines(ids).iter().flatten().fold((f64::MAX, f64::MAX, f64::MIN, f64::MIN), |b, p| (b.0.min(p.0), b.1.min(p.1), b.2.max(p.0), b.3.max(p.1)));
        if self.still || ids.len() != 1 || b.0 >= b.2 { return false }
        let mid = ((b.0 + b.2) / 2.0, (b.1 + b.3) / 2.0);
        let (screen, k) = self.on(mid);
        let u = unit(screen, k);
        let right = b.0 - 60.0 * u > screen.0;
        if b.2 - b.0 > (screen.2 - screen.0) * 0.4 || b.3 - b.1 > (screen.3 - screen.1) * 0.3 || !right && b.2 + 60.0 * u > screen.2 { return false }
        self.rims(mid, now);
        let t = self.triangle(u, false, now);
        t.k = u;
        t.go(now, now, 0.7, if right { (b.0 - 4.0 * u, mid.1) } else { (b.2 + 4.0 * u, mid.1) }, if right { 0.0 } else { std::f64::consts::PI });
        t.nudge = vec![now + 0.85, now + 1.2];
        self.go(Is::Acts, now);
        self.busy = now + 1.65;
        true
    }
    /// Marks around things on the screen: it becomes them, all at once. A drawing with colors it draws as a pen.
    fn marks(&mut self, ids: Vec<u64>, pens: bool, now: f64) {
        let shared = self.shared.clone();
        if pens {
            let (way, end) = shared.schedule(&ids, now + 0.35);
            if way.is_empty() { return }
            self.go(Is::Pens, now);
            let (r, at) = (6.0 * self.u, Arc::new(way));
            self.dot(At::Way(Arc::new(move |t| crate::glass::along(&at, t))), r, 0.0, 0.0, ORANGE, 0.35, now);
            self.busy = end + 0.1;
            return;
        }
        let Some(first) = shared.lines(&ids).first().and_then(|l| l.first().copied()) else { return };
        let (screen, k) = self.on(first);
        let u = unit(screen, k);
        self.rims(first, now);
        // the marks it was until now, see go
        if self.is == Is::Marks { if self.spoken { shared.finish(&self.marks) } else { shared.hold(&self.marks, false) } }
        shared.hold(&ids, true);
        self.go(Is::Marks, now);
        self.marks.clone_from(&ids);
        self.spoken = false;
        let from = self.morph.to.kind();
        // where they were last stays the beginning of what comes next
        let last = Mutex::new(vec![]);
        let of = move |_| { let (lines, mut last) = (shared.lines(&ids), last.lock()); if !lines.is_empty() { *last = lines } last.clone() };
        self.turn(Look::Marks { of: Arc::new(of), w: 6.0 * u, c: ORANGE }, takes(from, Kind::Ring), now);
        self.busy = now + 1.0;
    }

    // --- what it does when nothing is to be done ----------------------------------------
    fn rest(&mut self, is: Is, now: f64) {
        self.go(is, now);
        let (u, home) = (self.u, self.home);
        if is == Is::Sleeps {
            let from = self.morph.to.kind();
            self.turn(Look::Dash { at: home, k: u * 0.7, since: now }, if from == Kind::Dot { 0.6 } else { 0.75 }, now);
            return;
        }
        let at = At::Rest(home, SMALL * u);
        let r = 17.0 * SMALL * u * if self.mood == Mood::Overhears { 0.7 } else { 1.0 };
        let d = if self.morph.to.kind() == Kind::Dot { self.far(self.middle(now), home) } else { 0.75 };
        self.dot(at, r, if self.mood == Mood::Overhears { 0.0 } else { 1.4 * SMALL * u }, 1.0, ORANGE, d, now);
    }
    /// Where the mood is shown: right where it is, unless that is something else's place.
    fn spot(&self, now: f64) -> Spot {
        let at = match self.is { Is::Rests | Is::Sleeps | Is::Hid => self.home, Is::Shows | Is::Line => { let m = self.middle(now); (m.0, self.shown.as_ref().map_or(m.1, |s| s.room.3 + 24.0 * s.u)) } _ => self.middle(now) };
        let (s, _) = self.on(at);
        let e = 56.0 * self.u;
        (at.0.clamp(s.0 + e, s.2 - e), at.1.clamp(s.1 + e, s.3 - e))
    }
    /// What it does next, if it has to do something else now.
    fn decides(&mut self, now: f64) -> Result<()> {
        if self.held.is_some() { return Ok(()) }
        // what is really done goes first, and never waits for its turn: of several at once only the last is shown
        if !self.acts.is_empty() && (now >= self.busy || now - self.since > 0.07 && self.is != Is::Drags || !matches!(self.is, Is::Acts | Is::Types | Is::Drags)) && let Some(c) = self.acts.pop_back() {
            self.acts.clear();
            return self.act(c, now);
        }
        if self.is == Is::Drags {
            // it goes where the mouse goes until that is let go
            let (x, y, down) = (self.world.mouse)();
            let long = now - self.since;
            if down || long < 0.35 {
                if long > 0.25 && let Look::Tri(t) = &mut self.morph.to { let k = t.k; t.go(now, now, 0.0, (x as f64 + 5.0 * k, y as f64 + 10.0 * k), POINTER) }
                self.busy = now + 0.05;
                if long < 30.0 { return Ok(()) }
            }
            if let Look::Tri(t) = &mut self.morph.to { t.press.push(now + 0.05) }
            self.go(Is::Acts, now);
            self.busy = now + 0.25;
        }
        if now < self.busy { return Ok(()) }
        if self.is == Is::Asks && self.mood == Mood::Asks { return Ok(()) }
        if self.is == Is::Line { self.becomes(now); return Ok(()) }
        // a picture comes with its words, which may arrive a moment later
        if let Some(Scene::Show(.., came)) = self.scenes.front() && now - came < 0.06 && !self.scenes.iter().any(|s| matches!(s, Scene::Write(_))) { return Ok(()) }
        // the pictures of one answer follow each other
        if self.shown.as_ref().is_some_and(|s| !s.left.is_empty() && s.gone.is_none()) && matches!(self.is, Is::Shows | Is::Writes(_)) && self.next_view(now)? { return Ok(()) }
        if let Some(scene) = self.scenes.pop_front() {
            match scene {
                Scene::Write(note) if note.place == Place::Under && self.scenes.iter().any(|s| matches!(s, Scene::Show(..))) => self.scenes.push_back(Scene::Write(note)),
                Scene::Write(note) => {
                    let id = note.id;
                    if note.place == Place::After && let Some(s) = &mut self.shown { s.gone.get_or_insert(now); }
                    let others = self.others(id);
                    let lead = match self.morph.to.kind() { Kind::Dot => 0.45, Kind::Tri => 0.55, _ => 0.8 };
                    let note = if matches!(note.place, Place::Under | Place::After) { Note { place: Place::Free, ..note } } else { note };
                    let w = Words::new(note, &self.asked(&others, now), lead)?;
                    self.words.push(w);
                    self.writes(id, now, if lead < 0.6 { 0.5 } else { 0.75 });
                    // the next thing waits until this can have been seen
                    self.busy += 0.25;
                }
                Scene::Show(title, views, _) => self.shows(title, views, now)?,
                Scene::Marks(ids, pens, pointed) => if pens || pointed || !self.scenes.is_empty() || !self.points(&ids, now) { self.marks(ids, pens, now) } else { self.scenes.push_front(Scene::Marks(ids, pens, true)) },
                Scene::Ask(c) => self.asks(&c, now)?,
                Scene::Done => if !matches!(self.is, Is::Writes(_) | Is::Shows | Is::Marks) && !self.scenes.iter().any(|s| matches!(s, Scene::Write(_) | Scene::Marks(..) | Scene::Wrong)) {
                    // a small one right there, after a longer piece of work for a moment longer
                    let long = self.work.1 > 2 || now - self.work.0 > 8.0;
                    let (at, k, d) = (self.spot(now), 0.22 * self.u, 0.3);
                    self.rims(at, now);
                    self.go(Is::Checks, now);
                    self.turn(Look::Check { at, k }, d, now);
                    self.busy = now + d + if long { 1.0 } else { 0.5 };
                },
                Scene::Wrong => {
                    let at = self.spot(now);
                    self.go(Is::Fails, now);
                    let d = if self.still { 0.0 } else { 0.4 };
                    self.turn(Look::Cross { at, k: 0.22 * self.u, since: now + d }, d, now);
                    self.busy = now + 1.3;
                }
            }
            return Ok(());
        }
        // nothing to say: it moves as Dive feels
        let stays = match self.is { Is::Writes(id) => self.words.iter().any(|w| w.note.id == id && w.gone.is_none_or(|t| now < t)), Is::Shows => self.shown.as_ref().is_some_and(|s| s.gone.is_none()), Is::Marks => !self.marks.is_empty() && !self.shared.lines(&self.marks).is_empty(), _ => false };
        // the ring around what they talk about turns into the triangle as soon as they have said what is to happen with it
        let begins = self.mood == Mood::Thinks && (self.is == Is::Marks && self.spoken || self.is == Is::Works && now - self.since < 3.0);
        if begins && now - self.mooded < 0.3 { return Ok(()) }
        match if begins { Mood::Works } else { self.mood } {
            // what it shows it is until it has something else to do, or thinks for longer
            Mood::Thinks if matches!(self.is, Is::Shows | Is::Marks | Is::Writes(_)) && now - self.mooded < 0.9 => {}
            Mood::Thinks | Mood::Starts if !matches!(self.is, Is::Thinks) => {
                let at = self.spot(now);
                let r = if matches!(self.is, Is::Rests | Is::Sleeps | Is::Hid) { 17.0 * SMALL } else { 9.0 } * self.u;
                self.go(Is::Thinks, now);
                let d = if self.morph.to.kind() == Kind::Dot { 0.25 } else { 0.5 };
                self.dot(At::Orbit(Arc::new(At::Still(at)), now, f64::MAX, if self.mood == Mood::Starts { 0.35 } else { 0.62 } * self.u), r, 0.0, 0.0, ORANGE, d, now);
                self.busy = now + 0.3;
            }
            Mood::Thinks | Mood::Starts => {}
            Mood::Works if matches!(self.is, Is::Acts | Is::Works) => {
                // nothing to point at for a while: it turns, so that it is seen that something is being done
                if now - self.since > 1.1 && let Look::Tri(t) = &mut self.morph.to { t.turns.get_or_insert(now); }
            }
            Mood::Works if stays && !begins && now - self.busy < if self.is == Is::Marks { 5.0 } else { 2.0 } => {}
            Mood::Works => {
                // a picture that goes turns into it, one that stays needs its place
                let at = if self.shown.as_ref().is_some_and(|s| s.gone.is_none()) || matches!(self.is, Is::Rests | Is::Sleeps | Is::Hid | Is::Hears) { self.spot(now) } else { self.middle(now) };
                let (u, large) = (self.u, matches!(self.is, Is::Shows | Is::Marks));
                let k = if large { 0.7 } else { 0.5 } * u;
                let d = takes(self.morph.to.kind(), Kind::Tri);
                let t = self.triangle(k, false, now);
                t.k = k;
                t.go(now, now, d.min(0.3), if begins { (at.0, at.1 + 10.0 * k) } else { at }, if large && !begins { DOWN } else { POINTER });
                t.turns = Some(now + d + 0.8);
                self.go(Is::Works, now);
                self.busy = now + d.min(0.4);
            }
            Mood::Listens if stays => {}
            Mood::Listens if self.is != Is::Hears => {
                // where it is, or at home, only larger, and it moves with the voice
                let at = self.spot(now);
                let far = matches!(self.is, Is::Acts | Is::Types | Is::Checks | Is::Fails | Is::Works);
                let at = if far { self.home } else { at };
                self.go(Is::Hears, now);
                let (d, u) = (if far { 0.5 } else { 0.3 }, self.u);
                self.dot(At::Rest(at, HEARS * u), 17.0 * HEARS * u, 1.4 * HEARS * u, 1.0, ORANGE, d, now);
            }
            Mood::Listens => {}
            Mood::Asks => if self.is != Is::Asks && now - self.mooded > 1.2 {
                // it is asked somewhere else, such as in a list: only the dot waits for the answer
                let at = self.spot(now);
                self.go(Is::Asks, now);
                let u = self.u;
                self.dot(At::Hops(Arc::new(At::Still(at)), now + 0.6, u), 8.0 * u, 0.0, 0.0, YELLOW, 0.4, now);
            },
            _ if stays => {}
            Mood::Sleeps if !self.tucked => if self.is != Is::Sleeps { self.rest(Is::Sleeps, now) },
            _ if matches!(self.is, Is::Acts | Is::Works | Is::Types) && now - self.since < 0.6 => {}
            _ => {
                if self.filled.0 || self.tucked { if self.is != Is::Hid { self.hides(now, if self.tucked { 0.0 } else { 0.45 }) } }
                else if self.is != Is::Rests { self.rest(Is::Rests, now) }
            }
        }
        Ok(())
    }
    /// A game or a film fills the screen: it goes home and becomes smaller and smaller until nothing is there.
    fn hides(&mut self, now: f64, d: f64) {
        self.go(Is::Hid, now);
        let home = self.home;
        self.dot(At::Still(home), 0.0, 0.0, 0.0, ORANGE, d, now);
    }
    /// Whether its color can be seen there, and the edge it gets where it cannot.
    fn rims(&mut self, at: Spot, now: f64) {
        let e = 14.0 * self.u;
        let (s, _) = self.on(at);
        let a = ((at.0 - e).max(s.0), (at.1 - e).max(s.1), (at.0 + e).min(s.2), (at.1 + e).min(s.3));
        if a.2 - a.0 < 4.0 || a.3 - a.1 < 4.0 { return }
        let p = (self.world.grab)(whole(a));
        let (mut least, me) = (21.0f64, color(ORANGE));
        // around it, not below it: there it would see itself
        for (x, y) in [(0, 0), (p.w - 1, 0), (0, p.h - 1), (p.w - 1, p.h - 1), (p.w / 2, 0), (p.w / 2, p.h - 1), (0, p.h / 2), (p.w - 1, p.h / 2)] {
            let c = p.at(x, y);
            let c = Color(c[0], c[1], c[2], 255);
            let sees = contrast(c, me);
            if sees < least { least = sees; self.rim = if contrast(c, INK) >= contrast(c, WHITE) { INK } else { WHITE } }
        }
        self.edge.go(if least < 2.0 { 1.0 } else { 0.0 }, now, 0.2);
        self.looked = now;
    }

    // --- time passes --------------------------------------------------------------------
    /// Takes what came and lets the time pass. When it wants to be drawn again.
    pub fn step(&mut self, now: f64) -> Result<Next> {
        let passed = (now - self.last).clamp(0.0, 0.1);
        self.last = now;
        let new = std::mem::take(&mut *self.inbox.lock());
        if !self.begun {
            // it comes out of nothing at its place
            self.begun = true;
            self.touched = ((self.world.touched)(), now);
            self.still = self.forced || surface::calm();
            let home = self.home;
            self.morph = Morph { from: Look::Dot(Dot { at: At::Still(home), r: Size::still(0.0), c: Hue::still(ORANGE), hears: 0.0 }), to: Look::Dot(Dot { at: At::Still(home), r: Size::still(0.0), c: Hue::still(ORANGE), hears: 0.0 }), s: now, d: 0.0 };
            self.rest(Is::Rests, now);
        }
        if !new.is_empty() { self.still = self.forced || surface::calm() }
        for m in new { self.take(m, now)? }
        self.voice += (self.level - self.voice) * (1.0 - (-passed / if self.level > self.voice { 0.05 } else { 0.12 }).exp());
        if self.voice < 0.004 { self.voice = 0.0 }
        // is somebody there, and does a game fill the screen? Now and then is enough
        if now - self.filled.1 > 1.0 {
            self.filled = ((self.world.filled)(), now);
            let t = (self.world.touched)();
            if t != self.touched.0 { self.touched = (t, now) }
            if self.is == Is::Hid && !self.filled.0 && !self.tucked || self.is == Is::Rests && self.filled.0 { self.busy = self.busy.min(now) }
        }
        self.decides(now)?;
        self.words.retain(|w| !w.over_at(now));
        self.moons.retain(|m| m.3.is_none_or(|t| now < t + 0.5));
        if self.shown.as_ref().is_some_and(|s| s.gone.is_some_and(|t| now > t + 0.35)) && !matches!(self.is, Is::Shows | Is::Line) { self.shown = None }
        if self.heard.as_ref().is_some_and(|h| h.over.is_some_and(|t| now > t + 0.8)) { self.heard = None }
        self.hovers(now);
        self.offers(now);
        self.grounds(now);
        self.tells(now);
        Ok(self.wants(now))
    }
    fn away(&self, now: f64) -> bool { now - self.touched.1 > NOBODY }
    /// While it rests and does nothing but breathe: where its middle is, and how deep the breath is from 0 to 1.
    fn breathes(&self, now: f64) -> Option<(Spot, f64)> {
        let Look::Dot(d) = &self.morph.to else { return None };
        if self.is != Is::Rests || self.moons.iter().any(|m| m.1 != Moon::Keeps || m.3.is_some() || now < m.2 + 0.4) || !self.moons.is_empty() && now < self.since + 0.9 || self.edge.moves(now) || self.voice > 0.0 || !self.morph.over(now) || d.r.breath <= 0.0 || d.r.then.iter().any(|s| now < s.0 + s.1) { return None }
        let (t, r) = (self.time(now), d.r.first + d.r.then.last().map_or(0.0, |s| s.2 - d.r.first));
        Some((self.middle(t), ((d.r.at(t) - r) / d.r.breath / 2.0 + 0.5).clamp(0.0, 1.0)))
    }
    fn wants(&self, now: f64) -> Next {
        let quick = !self.morph.over(now) || self.moons.iter().any(|m| m.3.is_some() || now < m.2 + 0.4) || self.is == Is::Rests && now < self.since + 0.9 && !self.moons.is_empty() || self.voice > 0.0 || self.level > 0.0 || now < self.busy || !self.scenes.is_empty() || !self.acts.is_empty() || self.edge.moves(now) || self.held.is_some()
            || self.words.iter().any(|w| w.lives(now) || w.sliding(now)) || self.shown.as_ref().is_some_and(|s| self.picture_moves(s, now)) || self.heard.as_ref().is_some_and(|h| self.heard_moves(h, now))
            || matches!(self.is, Is::Thinks | Is::Acts | Is::Works | Is::Drags | Is::Pens | Is::Hears | Is::Checks | Is::Fails) || matches!(&self.morph.to, Look::Dot(d) if d.r.then.iter().any(|s| now < s.0 + s.1) || matches!(&d.at, At::Blend(_, _, s, d) if now < s + d));
        if quick { return Next::Frame }
        let soon = |s: f64| Next::At(now + s);
        match self.is {
            Is::Hid => soon(1.0),
            // a breath takes three seconds and is a pixel or two deep: a dozen steps a second are smooth
            Is::Rests if self.still || self.away(now) => soon(1.0),
            Is::Rests if self.moons.iter().any(|m| m.1 != Moon::Keeps) => soon(1.0 / 30.0),
            Is::Rests => soon(1.0 / 12.0),
            Is::Sleeps => soon(if self.still || self.away(now) { 1.0 } else { 1.0 / 8.0 }),
            Is::Asks => Next::Frame,
            Is::Shows if self.morph.to.lives(now) && !self.still && now - self.since < 40.0 => soon(1.0 / 40.0),
            Is::Marks if !self.still && now - self.since < 6.0 => soon(1.0 / 40.0),
            Is::Marks => soon(0.1),
            _ => soon(if self.words.iter().any(|w| w.over.is_some()) { 0.02 } else { 0.1 }),
        }
    }
    /// The time as the shape sees it: it holds still when nothing may move by itself, or when nobody is there. Somebody who only talks to it counts as nobody, so what it did last goes to its end first.
    fn time(&self, now: f64) -> f64 {
        let rests = self.morph.over(now) && matches!(self.is, Is::Rests | Is::Sleeps | Is::Shows | Is::Marks | Is::Writes(_));
        if self.still && rests { self.morph.s + self.morph.d + 60.0 } else if rests && matches!(self.is, Is::Rests | Is::Sleeps) && self.away(now) { (self.touched.1 + NOBODY).max(self.since + 2.0).min(now) } else { now }
    }
    fn form(&self, now: f64) -> Form { self.within(self.morph.form(self.time(now), self.voice)) }
    /// Moved back onto its screen where it would reach over an edge that has nothing behind it. What stands around something, such as a ring or a picture, stays where that is.
    fn within(&self, mut f: Form) -> Form {
        if matches!(self.is, Is::Marks | Is::Pens | Is::Shows | Is::Line | Is::Acts | Is::Types | Is::Drags) { return f }
        let b = f.bounds();
        let mid = ((b.0 + b.2) / 2.0, (b.1 + b.3) / 2.0);
        let (s, k) = self.on(mid);
        let e = 3.0 * k;
        if b.2 - b.0 > s.2 - s.0 - e * 2.0 || b.3 - b.1 > s.3 - s.1 - e * 2.0 { return f }
        let there = |x: f64, y: f64| (self.world.screens)().iter().any(|s| s.0 as f64 <= x && x < s.2 as f64 && s.1 as f64 <= y && y < s.3 as f64);
        let x = if b.0 < s.0 + e && !there(s.0 - 1.0, mid.1) { s.0 + e - b.0 } else if b.2 > s.2 - e && !there(s.2 + 1.0, mid.1) { s.2 - e - b.2 } else { 0.0 };
        let y = if b.1 < s.1 + e && !there(mid.0, s.1 - 1.0) { s.1 + e - b.1 } else if b.3 > s.3 - e && !there(mid.0, s.3 + 1.0) { s.3 - e - b.3 } else { 0.0 };
        if x != 0.0 || y != 0.0 { for p in f.s.iter_mut().flatten() { *p = (p.0 + x, p.1 + y) } }
        f
    }
    /// The one the mouse has been on for a moment gets a close button.
    fn hovers(&mut self, now: f64) {
        if self.words.is_empty() { return }
        let (x, y, down) = (self.world.mouse)();
        let (x, y) = (x as f64, y as f64);
        for w in self.words.iter_mut().filter(|w| w.note.id != ASK) {
            let (a, e) = (w.area(now), 14.0 * w.k);
            let on = !down && w.gone.is_none() && a.0 - e <= x && x <= a.2 + e && a.1 - e <= y && y <= a.3 + e;
            // Dive's own mouse passes over it and clicks at once: that is no wish to close it
            w.over = if on { Some(w.over.unwrap_or(now)) } else if down { w.over } else { None };
            // a click goes through to what is below, so they want to see that
            if down && w.gone.is_none() && !w.pressed && w.over.is_some_and(|t| now - t > 0.15) { (self.world.clicked)(w.note.id) }
            w.pressed = down;
            let shows = w.over.is_some_and(|t| now - t > 0.45);
            w.cross.go(shows as u8 as f64, now, 0.12);
        }
    }
    /// Yes and no come below a question when somebody wants to answer with the mouse.
    fn offers(&mut self, now: f64) {
        let Some(w) = self.words.iter().find(|w| w.note.id == ASK) else { self.answers = None; return };
        let (x, y, _) = (self.world.mouse)();
        let (x, y) = (x as f64, y as f64);
        if let Some(a) = &mut self.answers {
            let p = w.place(now);
            for i in 0..2 { let r = a.touch(i, p); a.hot[i].go((r.0 <= x && x < r.2 && r.1 <= y && y < r.3) as u8 as f64, now, 0.12) }
            return;
        }
        let (q, end) = (w.area(now), w.pace().end());
        if w.gone.is_some() || self.is != Is::Asks || now < end + 0.2 || w.sliding(now) { return }
        let e = 140.0 * self.u;
        let near = [Some(q), self.ask].into_iter().flatten().any(|a| a.0 - e <= x && x <= a.2 + e && a.1 - e <= y && y <= a.3 + e);
        if !near && !self.unheard && now < end + 5.0 { return }
        let px = (w.px * 0.7).max(21.0 * w.k);
        let Ok(face) = self.tools.face(px, SEMIBOLD, false) else { return };
        let wide_ = Answers::WORDS.map(|s| self.tools.wide(&face, s));
        let (long, high) = (wide_[0] + wide_[1] + px * 1.5, px * 1.3);
        let (s, k, b) = (w.screen, w.k, self.ask);
        let all = [(q.0, q.3 + px * 0.5), (q.2 + px * 1.4, (q.1 + q.3 - high) / 2.0), (q.0, q.1 - px * 0.5 - high), (q.0 - long - px * 1.4, (q.1 + q.3 - high) / 2.0)].map(|p| (p.0, p.1, p.0 + long, p.1 + high));
        // below is where they are looked for. With their edge they can be read over anything
        let worse = |a: &(Area, (f64, Ground))| a.1.0 + if a.0.1 > q.3 { 0.0 } else if a.0.0 > q.2 { 0.03 } else { 0.6 };
        let free = |r: &Area| r.0 >= s.0 + 6.0 * k && r.1 >= s.1 + 6.0 * k && r.2 <= s.2 - 6.0 * k && r.3 <= s.3 - 6.0 * k && b.is_none_or(|b| !meet(*r, b));
        let looks = |r: Area| Map::new(&(self.world.grab)(whole(r)), r, 6.0 * k).ground(r);
        let Some((r, (_, ground))) = all.into_iter().filter(free).map(|r| (r, looks(r))).min_by(|a, b| worse(a).total_cmp(&worse(b))) else { return };
        let (ink, edge, _) = colors(&Style::default(), ground);
        self.answers = Some(Answers { at: (r.0 - q.0, r.1 - q.1), wide: wide_, px, ink, edge, since: now, hot: [Way::still(0.0); 2], drawn: false });
    }
    fn paint_answers(&self, a: &Answers, p: &Paint, now: f64) -> Result<()> {
        let gone = self.words.iter().find(|w| w.note.id == ASK).and_then(|w| w.gone).map_or(0.0, |t| span(now, t, LEAVES, sine));
        let k = if self.still { 1.0 } else { span(now, a.since, 0.25, out) } * (1.0 - gone);
        let face = self.tools.face(a.px, SEMIBOLD, false)?;
        p.within(0.0, (1.0 - k.min(1.0)) * a.px * 0.3, 1.0, k, |p| {
            for (i, word) in Answers::WORDS.iter().enumerate() {
                let r = a.area(i);
                let (foot, thick) = (r.1 + a.px * 0.92, a.px * (0.07 + 0.09 * a.hot[i].at(now)));
                let line = p.path(&[(r.0, foot + a.px * 0.26), (r.2, foot + a.px * 0.26)], false)?;
                if let Some(e) = a.edge {
                    p.stroke(&line, e.solid(0.7), thick + a.px * 0.2)?;
                    for l in p.outline(&face, word, r.0, foot)? { p.stroke(&l, e.solid(0.7), a.px * 0.2)? }
                }
                p.stroke(&line, a.ink, thick)?;
                p.write(&face, word, r.0, foot, a.ink)?;
            }
            Ok(())
        })
    }
    /// Where a close button is that can be clicked.
    pub fn button(&self, now: f64) -> Option<(u64, Pixels)> {
        self.words.iter().find(|w| w.over.is_some_and(|t| now - t > 0.45) && w.gone.is_none()).map(|w| { let (a, c, r) = (w.area(now), cross(w.k), 13.0 * w.k); (w.note.id, whole((a.0 + c.0 - r, a.1 + c.1 - r, a.0 + c.0 + r, a.1 + c.1 + r))) })
    }
    /// Words keep an ink that can be read when what is behind them changes, and so does the dot at rest.
    fn grounds(&mut self, now: f64) {
        if let Some(i) = self.words.iter().position(|w| w.gone.is_none() && w.bare() && now - w.looked > 0.8 && now > w.pace().end() + 0.4 && !w.sliding(now)) {
            let w = &mut self.words[i];
            w.looked = now;
            // only a narrow edge around the words, where nothing of ours is
            let (a, e) = (w.area(now), 9.0 * w.k);
            let (mut all, s): (Vec<Ground>, Area) = (vec![], w.screen);
            for edge in [(a.0 - e, a.1 - e, a.2 + e, a.1 - 1.0), (a.0 - e, a.3 + 1.0, a.2 + e, a.3 + e)] {
                let area = (edge.0.max(s.0), edge.1.max(s.1), edge.2.min(s.2), edge.3.min(s.3));
                if area.2 - area.0 < 8.0 || area.3 - area.1 < 3.0 { continue }
                let p = (self.world.grab)(whole(area));
                all.push(Map::new(&p, (0.0, 0.0, p.w as f64, p.h as f64), (p.h as f64).max(2.0)).ground((0.0, 0.0, p.w as f64, p.h as f64)).1);
            }
            let Some(first) = all.first().copied() else { return };
            let hard = all.iter().min_by(|a, b| contrast(a.color, w.ink).total_cmp(&contrast(b.color, w.ink))).map_or(first.color, |g| g.color);
            let calm = all.iter().all(|g| g.calm && contrast(g.color, first.color) < 1.6);
            if !calm || contrast(hard, w.ink) < 3.0 { w.stands_on(Ground { calm, color: hard }) }
        } else if now - self.looked > 2.5 && self.morph.over(now) && !self.away(now) && matches!(self.is, Is::Rests | Is::Sleeps | Is::Hears | Is::Writes(_)) {
            let at = self.middle(now);
            self.rims(at, now);
        }
    }
    /// Lets others know where it is.
    fn tells(&mut self, now: f64) {
        let rests = matches!(self.is, Is::Rests | Is::Sleeps | Is::Hears | Is::Writes(_) | Is::Asks | Is::Held | Is::Thinks) && now >= self.busy.min(self.since + 0.9);
        let dot = if !rests || self.is == Is::Hid { None } else if self.is == Is::Held { self.told.dot } else {
            let at = match (&self.is, &self.morph.to) { (Is::Rests | Is::Sleeps, _) => self.home, (_, Look::Dot(d)) => d.at.base(now), (_, l) => l.middle(now) };
            let e = 15.0 * self.k.max(self.u);
            Some((at.0 - e, at.1 - e, at.0 + e, at.1 + e)).map(|a| (a.0.round(), a.1.round(), a.2.round(), a.3.round()))
        };
        let what = match self.is { Is::Rests => "resting", Is::Sleeps => "asleep", Is::Hears => "listening", Is::Thinks => "thinking", Is::Works | Is::Acts | Is::Types | Is::Drags => "working", Is::Writes(_) => "writing", Is::Asks => "asking", Is::Line | Is::Shows => "showing", Is::Marks | Is::Pens => "marking", Is::Checks => "finished", Is::Fails => "something went wrong", Is::Held => "being moved", Is::Hid => "hidden" };
        let seen = Seen {
            dot, on: self.stands(), unit: self.u, what,
            words: self.words.iter().filter(|w| w.gone.is_none()).map(|w| (w.note.id, w.area(now))).collect(),
            says: self.shown.as_ref().filter(|s| s.gone.is_none()).and_then(|s| s.now.as_ref()).map_or(String::new(), |p| p.0.says.clone()),
            shown: self.shown.as_ref().filter(|s| s.gone.is_none()).map(|s| s.room),
            answers: self.answers.as_ref().filter(|_| self.is == Is::Asks).and_then(|a| self.words.iter().find(|w| w.note.id == ASK && w.gone.is_none()).map(|w| { let p = w.place(now); [a.touch(0, p), a.touch(1, p)] })),
        };
        // a mask over what Dive has drawn, so that it does not take it for a change of the screen
        let b = self.form(now).bounds();
        let e = 6.0 * self.u;
        (self.world.own)("one", (self.is != Is::Hid).then(|| whole((b.0 - e, b.1 - e, b.2 + e, b.3 + e))));
        let said = self.heard.is_some().then(|| self.needs(Part::Heard, now)).flatten().map(|n| whole(n.0));
        if said != self.said { (self.world.own)("heard", said); self.said = said }
        // as long as anything of them can be seen, also while they leave
        let mut mine: Vec<(String, Pixels)> = self.words.iter().map(|w| (format!("note{}", w.note.id), whole(w.seen(now)))).collect();
        for (name, part) in [("answers", Part::Answers), ("picture", Part::Picture)] { mine.extend(self.needs(part, now).map(|(a, at)| (name.to_string(), whole((a.0 + at.0, a.1 + at.1, a.2 + at.0, a.3 + at.1))))) }
        if mine != self.mine {
            for m in mine.iter().filter(|m| !self.mine.contains(m)) { (self.world.own)(&m.0, Some(m.1)) }
            for m in self.mine.iter().filter(|m| mine.iter().all(|n| n.0 != m.0)) { (self.world.own)(&m.0, None) }
            self.mine = mine;
        }
        if seen != self.told {
            for w in &mut self.words { if w.note.id != ASK && w.told != w.px { w.told = w.px; (self.world.sized)(w.note.id, w.px / w.k) } }
            self.seen.lock().clone_from(&seen);
            self.told = seen;
            (self.world.rests)();
        }
    }

    // --- painting -----------------------------------------------------------------------
    /// Everything that has a layer of its own, from the bottom up.
    fn parts(&self) -> Vec<Part> {
        let mut out: Vec<Part> = self.words.iter().map(|w| Part::Words(w.note.id)).collect();
        out.extend(self.answers.is_some().then_some(Part::Answers));
        out.extend(self.shown.is_some().then_some(Part::Picture));
        out.extend(self.heard.is_some().then_some(Part::Heard));
        out.extend((!self.moons.is_empty()).then_some(Part::Moons));
        out.push(Part::Shape);
        out.extend(self.shown.as_ref().and_then(|s| s.now.as_ref()).filter(|p| p.0.over()).map(|_| Part::Stops));
        out
    }
    /// The room a part needs, and where it stands: what is painted there moves along without being drawn again.
    fn needs(&self, part: Part, now: f64) -> Option<(Area, Spot)> {
        match part {
            Part::Words(id) => self.words.iter().find(|w| w.note.id == id).map(|w| { let (a, m) = (w.area(now), w.margin()); ((-m, -m, a.2 - a.0 + m, a.3 - a.1 + m), w.place(now)) }),
            Part::Answers => self.answers.as_ref().zip(self.words.iter().find(|w| w.note.id == ASK)).map(|(a, w)| { let (r, q, e) = (a.area(0), a.area(1), a.px * 0.5); ((r.0 - e, r.1 - e, q.2 + e, q.3 + e), w.place(now)) }),
            Part::Picture | Part::Stops => self.shown.as_ref().filter(|s| s.now.is_some()).map(|s| { let e = 24.0 * s.u; ((s.room.0 - e, s.room.1 - e, s.room.2 + e, s.room.3 + e), (0.0, 0.0)) }),
            Part::Heard => self.heard.as_ref().map(|h| (h.room, (0.0, 0.0))),
            Part::Moons => {
                let e = (ORBIT + 12.0) * SMALL * self.u;
                // around its middle, wherever it wanders and hops
                let mid = if self.is == Is::Rests { self.middle(now) } else { self.home };
                self.moon_there(now).then_some(((-e, -e, e, e), mid))
            }
            Part::Shape => { let b = self.form(now).bounds(); let e = 5.0 * self.u; (self.is != Is::Hid || !self.morph.over(now) || now < self.since + 0.5).then_some(((b.0 - e, b.1 - e, b.2 + e, b.3 + e), (0.0, 0.0))) }
        }
    }
    fn picture_moves(&self, s: &Shown, now: f64) -> bool { s.now.as_ref().is_some_and(|p| !s.drawn || now < p.2 + p.0.done() + 0.1 || p.0.marked().is_some() && now < p.2 + 2.7) || s.inked.is_some_and(|t| now < t + 0.4) || s.gone.is_some_and(|t| now < t + 0.4) }
    fn answers_move(&self, now: f64) -> bool { self.answers.as_ref().is_some_and(|a| !a.drawn || now < a.since + 0.3 || a.hot.iter().any(|h| h.moves(now - 0.02))) || self.words.iter().any(|w| w.note.id == ASK && w.gone.is_some_and(|t| now >= t)) }
    fn heard_moves(&self, h: &Heard, now: f64) -> bool { !h.drawn || h.left.moves(now - 0.02) || h.up.moves(now - 0.02) || h.words.last().is_some_and(|w| now < w.1 + 0.3) || h.over.is_some_and(|t| now > t + 0.4) }
    /// Whether a part looks different from the last time. It counts as drawn only when it was still by then: a frame that comes late would otherwise leave a letter or a tick
    /// half way for good.
    fn fresh(&mut self, part: Part, now: f64) -> bool {
        match part {
            Part::Words(id) => { let Some(i) = self.words.iter().position(|w| w.note.id == id) else { return false }; let lives = self.words[i].lives(now); self.words[i].drawn = true; self.words[i].drawn = !self.words[i].lives(now); lives }
            Part::Picture => {
                let Some(s) = &mut self.shown else { return false };
                let was = std::mem::replace(&mut s.drawn, true);
                let moves = self.shown.as_ref().is_some_and(|s| self.picture_moves(s, now));
                let Some(s) = &mut self.shown else { return false };
                (s.drawn, s.fresh) = (!moves, moves || !was);
                s.fresh
            }
            Part::Stops => self.shown.as_ref().is_some_and(|s| s.fresh),
            Part::Answers => { let lives = self.answers_move(now); if let Some(a) = &mut self.answers { a.drawn = true } let moves = self.answers_move(now); if let Some(a) = &mut self.answers { a.drawn = !moves } lives }
            Part::Heard => {
                let Some(h) = &mut self.heard else { return false };
                let was = std::mem::replace(&mut h.drawn, true);
                let moves = self.heard.as_ref().is_some_and(|h| self.heard_moves(h, now));
                if let Some(h) = &mut self.heard { h.drawn = !moves }
                moves || !was
            }
            Part::Shape | Part::Moons => true,
        }
    }
    fn paint_part(&self, part: Part, p: &Paint, now: f64) -> Result<()> {
        match part {
            Part::Words(id) => self.words.iter().find(|w| w.note.id == id).map_or(Ok(()), |w| w.paint(p, now)),
            Part::Picture => self.shown.as_ref().map_or(Ok(()), |s| self.paint_picture(s, p, now, false)),
            Part::Stops => self.shown.as_ref().map_or(Ok(()), |s| self.paint_picture(s, p, now, true)),
            Part::Answers => self.answers.as_ref().map_or(Ok(()), |a| self.paint_answers(a, p, now)),
            Part::Heard => self.heard.as_ref().map_or(Ok(()), |h| self.paint_heard(h, p, now)),
            Part::Shape => self.paint_shape(p, now),
            Part::Moons => self.paint_moons(p, now),
        }
    }
    /// They are where the dot rests, and only then.
    fn moon_there(&self, now: f64) -> bool { !self.moons.is_empty() && (self.is == Is::Rests || self.is != Is::Hid && now < self.since + 0.25) }
    /// Around the middle of the dot.
    fn paint_moons(&self, p: &Paint, now: f64) -> Result<()> {
        let (u, t) = (SMALL * self.u, self.time(now));
        // they come out when the dot is back, and are gone before it goes
        let here = if self.still { (self.is == Is::Rests) as u8 as f64 } else if self.is == Is::Rests { span(now, self.since + 0.45, 0.35, out) } else { 1.0 - span(now, self.since, 0.2, sine) };
        let (mut runs, mut stands, mut keeps) = (0, 0, false);
        for (_, kind, since, gone) in &self.moons {
            let turn = match kind {
                // one behind the other, so that none of them jumps when one comes or goes
                Moon::Runs => { runs += 1; if runs > 4 { continue } t * 1.7 - (runs - 1) as f64 * 0.8 }
                Moon::Asks => { stands += 1; if stands > 3 { continue } -0.25 * std::f64::consts::PI - (stands - 1) as f64 * 0.8 }
                Moon::Keeps => { if std::mem::replace(&mut keeps, true) { continue } 0.75 * std::f64::consts::PI }
            };
            let come = if self.still { 1.0 } else { span(now, *since, 0.4, out) } * here;
            let fall = gone.map_or(0.0, |g| if self.still { 1.0 } else { span(now, g, 0.4, |k| k * k) });
            let beat = if *kind == Moon::Asks && !self.still { 1.0 + 0.22 * (t * 5.0).sin() } else { 1.0 };
            let (far, r) = (ORBIT * u * come * (1.0 - fall), if *kind == Moon::Keeps { 4.0 } else { 6.0 } * u * come * beat);
            if r < 0.3 || fall >= 1.0 { continue }
            let at = (turn.cos() * far, turn.sin() * far);
            let rim = self.edge.at(now) * 0.8;
            let (c, edge) = if *kind == Moon::Asks { (YELLOW, Some((INK, 1.0))) } else { (ORANGE, (rim > 0.02).then_some((self.rim, rim))) };
            if let Some((e, k)) = edge { p.circle(at, r + 1.6 * self.u * 0.6, Some(e.solid(k)), None)? }
            p.circle(at, r, Some(color(c)), None)?;
        }
        Ok(())
    }
    /// All of it on one picture. For tests and films.
    pub fn paint(&self, p: &Paint, now: f64) -> Result<()> {
        for part in self.parts() { if let Some((_, at)) = self.needs(part, now) { p.within(at.0, at.1, 1.0, 1.0, |p| self.paint_part(part, p, now))? } }
        Ok(())
    }
    fn paint_shape(&self, p: &Paint, now: f64) -> Result<()> {
        let m = self.form(now);
        if m.w < 0.05 { return Ok(()) }
        // yellow needs an edge everywhere, orange only where it would not be seen
        let warn = ((m.c[1] - 84.0) / 122.0).clamp(0.0, 1.0);
        let rim = self.edge.at(now) * 0.8;
        paint_form(p, &m, color(m.c), if warn > 0.02 { Some((INK, warn, 5.0 * self.u)) } else if rim > 0.02 { Some((self.rim, rim, 3.4 * self.u)) } else { None }, 1.0)
    }
    /// The words that belong to a picture, and its lines in ink once the shape has gone on.
    fn paint_picture(&self, s: &Shown, p: &Paint, now: f64, stops: bool) -> Result<()> {
        let Some((pic, at, since)) = &s.now else { return Ok(()) };
        if now < *since { return Ok(()) }
        let gone = s.gone.map_or(0.0, |t| span(now, t, 0.3, sine));
        // the next one is on its way
        let gone = if self.is == Is::Line { 1.0 } else { gone };
        if gone >= 1.0 { return Ok(()) }
        let ink = if contrast(s.ground.color, WHITE) >= contrast(s.ground.color, INK) { WHITE } else { INK };
        let edge = (!s.ground.calm).then_some(if ink == WHITE { INK } else { WHITE });
        let t = |when: f64| if self.still { 1.0 } else { span(now, since + when, 0.4, out) };
        let to = |q: Spot| (at.0 + q.0 * s.u, at.1 + q.1 * s.u);
        if stops {
            for q in &pic.stops {
                let k = t(q.when);
                if k > 0.0 { p.within(0.0, 0.0, 1.0, k * (1.0 - gone), |p| p.circle(to(q.at), q.r * k * s.u, Some(if ink == WHITE { WHITE } else { INK }), None))? }
            }
        }
        if let Some((photo, a)) = pic.photo.as_ref().filter(|_| !stops) {
            let (l, t) = to((a.0, a.1));
            let (r, b) = to((a.2, a.3));
            // it shows as far as the frame around it is open, and goes the way it came
            let (mid, shut) = ((t + b) / 2.0, 1.0 - gone);
            let mut open = (l, mid - (mid - t) * shut, r, mid + (b - mid) * shut);
            if self.is == Is::Shows && !self.morph.over(now) { let i = self.form(now).inside(); open = (open.0.max(i.0), open.1.max(i.1), open.2.min(i.2), open.3.min(i.3)) }
            if open.0 < open.2 && open.1 < open.3 { p.clip(open, |p| p.photo(photo, (l, t, r, b)))? }
        }
        if let Some(since_) = s.inked.filter(|_| !stops) {
            let k = if self.still { 1.0 } else { span(now, since_, 0.25, sine) };
            let look = pic.look(*at, s.u, *since);
            let m = look.form(since_ + 60.0, look.needs(now), 0.0);
            paint_form(p, &m, ink, edge.map(|e| (e, 0.7, 4.0 * s.u)), k * (1.0 - gone) * 0.92)?;
        }
        let dims = pic.marked().map(|i| (i, span(now, since + 2.0, 0.5, sine)));
        for g in pic.signs.iter().filter(|_| !stops) {
            let k = t(g.when) * (1.0 - gone) * dims.filter(|d| g.of.is_some_and(|o| o != d.0)).map_or(1.0, |d| mix(1.0, 0.5, d.1));
            if k <= 0.0 { continue }
            let lines: Vec<Vec<Spot>> = g.lines.iter().map(|l| l.iter().map(|q| to((g.at.0 + q.0 * g.k, g.at.1 + q.1 * g.k))).collect()).collect();
            let all: Vec<&[Spot]> = lines.iter().map(Vec::as_slice).collect();
            // they grow out of nothing, one after the other
            p.within(0.0, (1.0 - k.min(1.0)) * 10.0 * s.u, 1.0, k, |p| {
                if let Some(e) = edge { p.stroke(&p.paths(&all)?, e.solid(0.7), 8.0 * s.u)? }
                p.stroke(&p.paths(&all)?, ink, 4.0 * s.u)
            })?;
        }
        // what stands on a line is above it
        for w in pic.words.iter().filter(|w| w.cut == stops) {
            let k = t(w.when) * (1.0 - gone) * dims.filter(|d| w.of.is_some_and(|o| o != d.0)).map_or(1.0, |d| mix(1.0, 0.5, d.1)) * if w.pale { 0.72 } else { 1.0 };
            if k <= 0.0 { continue }
            let face = self.tools.face(w.px * s.u, w.weight, false)?;
            let runs = w.count.as_ref().filter(|_| !self.still).map(|c| c.says(span(now, since + w.when, 0.95, out)));
            let text = runs.as_deref().unwrap_or(&w.text);
            // while it runs its left edge stands where it will end, because the digits differ in width and it would shake otherwise
            let long = self.tools.wide(&face, if runs.is_some() { &w.text } else { text });
            let q = to(w.at);
            let x = match w.side { Side::Left => q.0, Side::Middle => q.0 - long / 2.0, Side::Right => q.0 - long };
            p.within(0.0, 0.0, 1.0, k, |p| {
                if let Some(e) = edge.or(w.cut.then_some(s.ground.color)) {
                    for l in p.outline(&face, text, x, q.1)? { p.stroke(&l, e.solid(if w.cut { 1.0 } else { 0.7 }), if w.cut { 12.0 } else { 4.0 } * s.u)? }
                }
                p.write(&face, text, x, q.1, ink)
            })?;
        }
        Ok(())
    }
    /// The words with their marks, and which of them stand in which line, with its length.
    #[allow(clippy::type_complexity)]
    fn lines_of(tools: &Tools, h: &Heard) -> Result<(Vec<(String, f64)>, Vec<(Vec<usize>, f64)>)> {
        let ((px, most), n) = (caption(h.screen, h.u), h.words.len());
        let face = tools.face(px, REGULAR, false)?;
        let words: Vec<(String, f64)> = h.words.iter().enumerate().map(|(i, w)| { let s = format!("{}{}{}", if i == 0 { "“" } else { "" }, w.0, if i + 1 == n && h.over.is_some() { "”" } else { "" }); let long = tools.wide(&face, &s); (s, long) }).collect();
        let (gap, mut rows): (f64, Vec<(Vec<usize>, f64)>) = (tools.wide(&face, " "), vec![(vec![], 0.0)]);
        for (i, w) in words.iter().enumerate() {
            let row = rows.last_mut().expect("one at least");
            if !row.0.is_empty() && row.1 + gap + w.1 > most { rows.push((vec![i], w.1)) } else { row.1 += w.1 + if row.0.is_empty() { 0.0 } else { gap }; row.0.push(i) }
        }
        Ok((words, rows))
    }
    fn paint_heard(&self, h: &Heard, p: &Paint, now: f64) -> Result<()> {
        let px = caption(h.screen, h.u).0;
        let face = self.tools.face(px, REGULAR, false)?;
        let (words, rows) = Self::lines_of(&self.tools, h)?;
        let gap = self.tools.wide(&face, " ");
        let gone = h.over.map_or(0.0, |t| span(now, t + 0.45, 0.3, sine));
        let ink = if contrast(h.ground.color, WHITE) >= contrast(h.ground.color, INK) { WHITE } else { INK };
        let edge = if ink == WHITE { INK } else { WHITE };
        let up = h.up.at(now);
        for (j, (row, w)) in rows.iter().enumerate() {
            // only the last lines, the rest has been read
            let (above, last) = (up - j as f64, j + 1 == rows.len());
            let seen = 1.0 - (above - 2.0).clamp(0.0, 1.0);
            let (mut x, y) = ((h.screen.0 + h.screen.2) / 2.0 - if last { h.left.at(now) } else { w / 2.0 }, h.foot - above.max(0.0) * px * 1.3);
            for i in row {
                let k = if self.still { 1.0 } else { span(now, h.words[*i].1, 0.22, out) } * seen;
                if k > 0.0 {
                    p.within(0.0, (1.0 - k.min(1.0)) * 8.0 * h.u, 1.0, k * (1.0 - gone), |p| {
                        for l in p.outline(&face, &words[*i].0, x, y)? { for (wide, solid) in [(0.24, 0.2), (0.12, 0.5)] { p.stroke(&l, edge.solid(solid), px * wide)? } }
                        p.write(&face, &words[*i].0, x, y, ink)
                    })?;
                }
                x += words[*i].1 + gap;
            }
        }
        Ok(())
    }
    /// For tests and films: what it is, in a word, and the middle of it.
    pub fn now(&self, now: f64) -> (&'static str, Spot) { (self.told.what, self.middle(now)) }
    pub fn seen(&self) -> &Seen { &self.told }
    pub fn shape(&self, now: f64) -> Form { self.form(now) }
}
/// The strokes of a form with round ends. edge: around it, how solid, and how much wider it is.
pub fn paint_form(p: &Paint, m: &Form, c: Color, edge: Option<(Color, f64, f64)>, solid: f64) -> Result<()> {
    let whole = m.a.iter().all(|a| *a > 0.995);
    let all: Vec<&[Spot]> = m.s.iter().map(|s| &s[..]).collect();
    let draw = |p: &Paint, c: Color, more: f64| -> Result<()> {
        if whole { return p.stroke(&p.paths(&all)?, c, m.w + more) }
        for (s, a) in m.s.iter().zip(&m.a).filter(|s| *s.1 > 0.004) { p.within(0.0, 0.0, 1.0, *a, |p| p.stroke(&p.paths(&[s])?, c, m.w + more))? }
        Ok(())
    };
    if let Some((e, k, more)) = edge { p.within(0.0, 0.0, 1.0, k * solid, |p| draw(p, e, more))? }
    p.within(0.0, 0.0, 1.0, solid, |p| draw(p, c, 0.0))?;
    if m.fill > 0.0 {
        let points: Vec<Spot> = m.s.iter().flatten().copied().collect();
        p.within(0.0, 0.0, 1.0, solid * m.fill, |p| p.fill(&p.path(&points, true)?, c))?;
    }
    Ok(())
}

// --- on the screen ----------------------------------------------------------------------
/// Size of the letters of what they say, and how wide a line may get.
fn caption(screen: Area, k: f64) -> (f64, f64) {
    // 34 on a screen 1080 high, as in the film
    let px = 25.2 * unit(screen, k);
    (px, (screen.2 - screen.0 - 40.0 * k).min(px * 26.0))
}
/// The part of its strip that nearly every sentence needs: two lines.
fn usual((room, foot): (Area, f64), screen: Area, k: f64) -> Area { let px = caption(screen, k).0; (room.0, foot - px * 2.4, room.2, foot + px * 0.6) }
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Part { Words(u64), Answers, Picture, Heard, Moons, Shape, Stops }
/// The window it is on, which is small while it rests, and a layer for each part.
struct Pane { sheet: Sheet, layers: HashMap<Part, Layer>, breath: Breath }
/// The dot at rest in each depth of its breath, drawn once, with where its middle was then. After that a breath only moves them and shows one after the other.
#[derive(Default)]
struct Breath { of: Option<(bool, Color, bool)>, deep: Vec<Option<(Layer, Spot)>>, shows: Option<usize> }
impl Breath {
    const DEPTHS: usize = 12;
    fn hide(&mut self, sheet: &Sheet) -> Result<()> {
        if let Some(i) = self.shows.take() && let Some((l, _)) = &mut self.deep[i] { l.place(sheet, 0.0, 0.0, 0.0)?; }
        Ok(())
    }
}
pub(crate) struct Panes { actor: Actor, pane: Option<Pane>, old: Option<Pane>, button: Option<(u64, Pixels, Button)> }
impl Panes {
    pub(crate) fn new(actor: Actor) -> Self { Self { actor, pane: None, old: None, button: None } }
}
fn holds(a: Pixels, b: Pixels) -> bool { a.0 <= b.0 && a.1 <= b.1 && a.2 >= b.2 && a.3 >= b.3 }
impl Act for Panes {
    fn step(&mut self, on: &mut Canvas, now: f64) -> Result<Next> {
        if Button::pressed() && let Some((id, ..)) = self.button.take() {
            self.actor.note(Do::Off(id), now)?;
            (self.actor.world.closed)(id);
        }
        let next = self.actor.step(now)?;
        let place = self.actor.button(now);
        if self.button.as_ref().map(|b| (b.0, b.1)) != place {
            self.button = None;
            if let Some((id, a)) = place { self.button = Some((id, a, Button::new(a)?)) }
        }
        self.old = None; // what replaced it has been on the screen for a frame
        let parts: Vec<(Part, Area, Spot)> = self.actor.parts().into_iter().filter_map(|p| self.actor.needs(p, now).map(|(a, at)| (p, a, at))).collect();
        if parts.is_empty() { self.pane = None; return Ok(next) }
        let dev = on.device()?;
        // at rest a window as small as the dot, else all the screens it is on: a large one would keep films and games from the fast way to the screen
        let all = parts.iter().map(|(_, a, at)| (a.0 + at.0, a.1 + at.1, a.2 + at.0, a.3 + at.1)).reduce(|a, b| (a.0.min(b.0), a.1.min(b.1), a.2.max(b.2), a.3.max(b.3))).unwrap_or_default();
        let small = parts.iter().all(|p| matches!(p.0, Part::Shape | Part::Moons)) && matches!(self.actor.is, Is::Rests | Is::Sleeps) && self.actor.morph.over(now) && now > self.actor.since + 1.0;
        let want = if small {
            let (h, e) = (self.actor.home, 36.0 * self.actor.u);
            whole((h.0 - e, h.1 - e, h.0 + e, h.1 + e))
        } else {
            (self.actor.world.screens)().into_iter().filter(|s| (s.0 as f64) < all.2 && s.2 as f64 > all.0 && (s.1 as f64) < all.3 && s.3 as f64 > all.1).reduce(|a, b| (a.0.min(b.0), a.1.min(b.1), a.2.max(b.2), a.3.max(b.3))).unwrap_or(whole(self.actor.screen))
        };
        if self.pane.as_ref().is_none_or(|p| if small { p.sheet.area != want } else { !holds(p.sheet.area, want) }) {
            self.old = self.pane.take();
            self.pane = Some(Pane { sheet: Sheet::new(&dev, want)?, layers: HashMap::new(), breath: Breath::default() });
        }
        let Some(pane) = &mut self.pane else { return Ok(next) };
        if let Some((mid, depth)) = self.actor.breathes(now).filter(|_| small) {
            for (_, l) in pane.layers.drain() { l.remove(&pane.sheet) }
            let look = Some((self.actor.edge.to > 0.0, self.actor.rim, !self.actor.moons.is_empty()));
            if pane.breath.of != look || pane.breath.deep.is_empty() {
                for (l, _) in pane.breath.deep.drain(..).flatten() { l.remove(&pane.sheet) }
                pane.breath = Breath { of: look, deep: (0..Breath::DEPTHS).map(|_| None).collect(), shows: None };
            }
            let i = (depth * (Breath::DEPTHS - 1) as f64).round() as usize;
            if pane.breath.shows != Some(i) { pane.breath.hide(&pane.sheet)? }
            if pane.breath.deep[i].is_none() {
                let e = 18.0 * self.actor.u;
                let layer = Layer::new(&dev, &pane.sheet, whole((mid.0 - e, mid.1 - e, mid.0 + e, mid.1 + e)), None)?;
                layer.draw(|p| {
                    if self.actor.moon_there(now) { p.within(mid.0, mid.1, 1.0, 1.0, |p| self.actor.paint_moons(p, now))? }
                    self.actor.paint_part(Part::Shape, p, now)
                })?;
                pane.breath.deep[i] = Some((layer, mid));
            }
            if let Some((l, drawn)) = &mut pane.breath.deep[i] { l.glide(&pane.sheet, mid.0 - drawn.0, mid.1 - drawn.1, 1.0)?; }
            pane.breath.shows = Some(i);
            return Ok(if self.old.is_some() { Next::Frame } else { next });
        }
        pane.breath.hide(&pane.sheet)?;
        let gone: Vec<Part> = pane.layers.keys().copied().filter(|k| !parts.iter().any(|p| p.0 == *k)).collect();
        for k in gone { if let Some(l) = pane.layers.remove(&k) { l.remove(&pane.sheet) } }
        let mut below: Option<Part> = None;
        for (part, a, at) in parts {
            let need = (a.0.floor() as i32, a.1.floor() as i32, a.2.ceil() as i32, a.3.ceil() as i32);
            // what is outside of the window cannot be seen
            let s = pane.sheet.area;
            let need = if part == Part::Shape { (need.0.max(s.0), need.1.max(s.1), need.2.min(s.2).max(need.0.max(s.0) + 1), need.3.min(s.3).max(need.1.max(s.1) + 1)) } else { need };
            let large = |a: Pixels| (a.2 - a.0) as i64 * (a.3 - a.1) as i64;
            let fits = pane.layers.get(&part).is_some_and(|l| holds(l.area, need) && (large(l.area) <= large(need) * 6 || large(l.area) < 200 * 200));
            if !fits {
                if let Some(old) = pane.layers.remove(&part) { old.remove(&pane.sheet) }
                // the shape changes its room all the time, so it gets some more than it needs
                let e = if part == Part::Shape { ((need.2 - need.0).max(need.3 - need.1) / 4).clamp(16, 96) } else { 0 };
                let under = below.and_then(|b| pane.layers.get(&b));
                let layer = Layer::new(&dev, &pane.sheet, (need.0 - e, need.1 - e, need.2 + e, need.3 + e), under)?;
                pane.layers.insert(part, layer);
            }
            let fresh = self.actor.fresh(part, now);
            let Some(layer) = pane.layers.get_mut(&part) else { continue };
            if !fits || fresh { layer.draw(|p| self.actor.paint_part(part, p, now))? }
            layer.place(&pane.sheet, at.0, at.1, 1.0)?;
            below = Some(part);
        }
        Ok(if self.old.is_some() { Next::Frame } else { next })
    }
    fn forget(&mut self) { (self.pane, self.old) = (None, None) }
}
/// Everything may be called from any thread.
#[derive(Clone)]
pub struct One { inbox: Arc<Mutex<Vec<Say>>>, seen: Arc<Mutex<Seen>>, bell: Bell }
impl One {
    #[allow(clippy::type_complexity)]
    pub(crate) fn parts(world: Arc<World>, shared: Arc<Shared>, bell: Bell) -> (Self, Box<dyn FnOnce() -> Box<dyn Act> + Send>) {
        let me = Self { inbox: Default::default(), seen: Default::default(), bell };
        let (inbox, seen) = (me.inbox.clone(), me.seen.clone());
        (me, Box::new(move || match Actor::new(world, shared, inbox, seen) { Ok(a) => Box::new(Panes::new(a)), Err(e) => { eprintln!("glass: {e}"); Box::new(Nobody) } }))
    }
    /// Without any window: whoever holds the actor lets the time pass and paints it.
    pub fn unseen(world: Arc<World>, glass: &crate::glass::Glass) -> Result<(Self, Actor)> {
        let me = Self { inbox: Default::default(), seen: Default::default(), bell: Bell::new() };
        let actor = Actor::new(world, glass.shared.clone(), me.inbox.clone(), me.seen.clone())?;
        Ok((me, actor))
    }
    pub fn say(&self, what: Say) { self.inbox.lock().push(what); self.bell.ring() }
    pub fn seen(&self) -> Seen { self.seen.lock().clone() }
}
struct Nobody;
impl Act for Nobody {
    fn step(&mut self, _: &mut Canvas, _: f64) -> Result<Next> { Ok(Next::Nothing) }
    fn forget(&mut self) {}
}

#[cfg(test)]
mod tests {
    use super::*;
    /// A frame comes late now and then, for example while the ground is looked at. The tick would stay a dot for good if nothing painted it after that.
    #[test]
    fn what_moved_is_painted_once_more_when_it_is_still() {
        let world = Arc::new(World { screens: Box::new(|| vec![(0, 0, 1200, 800)]), scale: Box::new(|_| 1.0), mouse: Box::new(|| (900, 650, false)), filled: Box::new(|| false), touched: Box::new(|| 0),
            ..World::new(|a| dive_types::Picture { w: (a.2 - a.0) as usize, h: (a.3 - a.1) as usize, rgb: vec![255; ((a.2 - a.0) * (a.3 - a.1) * 3) as usize] }, |_, _| Ok(vec![])) });
        let glass = crate::glass::Glass::unseen(world.clone(), false);
        let (one, mut actor) = One::unseen(world, &glass).unwrap();
        let list = |ticks: &[usize]| Say::Note(Do::Write(crate::notes::Note { id: 1, text: "Still to bake\n- 12 rye loaves\n- 2 lemon cakes".into(), ticks: ticks.into(), ..Default::default() }));
        let mut now = 1000.0;
        let mut frame = |actor: &mut Actor, late: f64| { now += late; actor.step(now).unwrap(); actor.fresh(Part::Words(1), now) };
        one.say(Say::Still(false));
        one.say(list(&[]));
        for _ in 0..600 { frame(&mut actor, 1.0 / 60.0); }
        assert!(!frame(&mut actor, 1.0 / 60.0), "it was written long ago");
        one.say(list(&[1]));
        assert!(frame(&mut actor, 1.0 / 60.0), "the tick begins");
        assert!(frame(&mut actor, 1.0), "and is whole");
        assert!(!frame(&mut actor, 1.0 / 60.0), "once is enough");
    }
    /// Two errors shortly after each other: the word on the side is taken away while it is still being written, comes back at once, and is taken away again. The first one is still leaving then, and the second one stayed beside the dot for good.
    #[test]
    fn a_word_that_came_back_while_the_last_one_leaves_can_be_taken_away() {
        for (first, back, again) in [(0.1, 0.1, 0.1), (0.5, 0.1, 0.1), (0.1, 0.1, 1.0), (3.0, 0.05, 0.05), (3.0, 1.0, 0.1)] {
            let world = Arc::new(World { screens: Box::new(|| vec![(0, 0, 1200, 800)]), scale: Box::new(|_| 1.0), mouse: Box::new(|| (900, 650, false)), filled: Box::new(|| false), touched: Box::new(|| 0),
                ..World::new(|a| dive_types::Picture { w: (a.2 - a.0) as usize, h: (a.3 - a.1) as usize, rgb: vec![255; ((a.2 - a.0) * (a.3 - a.1) * 3) as usize] }, |_, _| Ok(vec![])) });
            let glass = crate::glass::Glass::unseen(world.clone(), false);
            let (one, mut actor) = One::unseen(world, &glass).unwrap();
            let mut now = 1000.0;
            let mut goes = |actor: &mut Actor, secs: f64| for _ in 0..(secs * 60.0) as usize { now += 1.0 / 60.0; actor.step(now).unwrap(); };
            let write = || Say::Note(Do::Write(crate::notes::Note { id: 1, text: "Didn't catch that".into(), ..Default::default() }));
            one.say(Say::Still(false));
            goes(&mut actor, 1.0);
            for (say, secs) in [(write(), first), (Say::Note(Do::Off(1)), back), (write(), again), (Say::Note(Do::Off(1)), 8.0)] { one.say(say); goes(&mut actor, secs) }
            assert!(actor.words.is_empty() && actor.scenes.is_empty(), "{first} {back} {again}: {} words, {} waiting", actor.words.len(), actor.scenes.len());
        }
    }
}
