//! Keeps marks on what they were drawn on. It compares a strip of the window with how it looked before, leaving out Dive's own ink:
//! what changed and is found again higher or lower has scrolled.
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, OnceLock, mpsc};
use std::time::Duration;

use dive_types::{Area as Pixels, Picture};
use parking_lot::{Condvar, Mutex};

use crate::dice::Random;
use crate::glass::{Live, MOST, Mark, Shared, bounds, reach, without};
use crate::sketch::Area;
use crate::surface::{clock, real_pixels};

/// How many columns of the picture make one cell.
const BAND: usize = 16;
/// Cells hold the sum of 16 grays, so a difference of 5 is this much.
const STEP: i32 = 5 * BAND as i32;

struct Group {
    hwnd: isize,
    /// where the window is. None once it was closed.
    at: Option<Pixels>,
    marks: Vec<u64>,
    /// the words these marks are for, and how a new one looks
    hunt: Option<(String, Mark)>,
    wiped: u64,
    /// the look that is compared with, and where the marks were then
    kept: Option<(Look, i32)>,
    base: HashMap<u64, f64>,
    strip: Option<(i32, i32)>,
    speed: i32,
    /// how far the page has moved in all
    sum: i32,
    moved: f64,
    looked: f64,
    read: Option<(Look, i32)>,
    #[allow(clippy::type_complexity)]
    job: Option<(Arc<OnceLock<Option<Vec<Area>>>>, i32)>,
    lost: f64,
    /// the window has another size: nothing is where it was
    doubt: bool,
    again: bool,
    /// when the picture was last taken, when it last changed, and the last touch of a key or the mouse before that
    seen: f64,
    changed: f64,
    touched: u32,
}

/// A strip of the window as cells of 16 x 1 pixels: which of them are free of Dive's ink, and which show something.
#[derive(Clone)]
struct Look {
    cells: Vec<u16>,
    free: Vec<bool>,
    rich: Vec<bool>,
    many: usize,
    high: usize,
    x: i32,
    y: i32,
}
impl Look {
    fn same_shape(&self, o: &Look) -> bool {
        (self.many, self.high) == (o.many, o.high)
    }
    fn differ(&self, i: usize, o: &Look, j: usize) -> i32 {
        (self.cells[i] as i32 - o.cells[j] as i32).abs()
    }
}

struct Post {
    inbox: Mutex<Vec<Group>>,
    wake: Condvar,
    clear: AtomicBool,
    over: AtomicBool,
    many: AtomicUsize,
}
pub(crate) struct Follower {
    post: Arc<Post>,
    shared: Arc<Shared>,
}

impl Follower {
    pub fn new(shared: Arc<Shared>) -> Self {
        let post = Arc::new(Post { inbox: Default::default(), wake: Condvar::new(), clear: AtomicBool::new(false), over: AtomicBool::new(false), many: AtomicUsize::new(0) });
        let mut run = Run { shared: shared.clone(), post: post.clone(), dice: Random::from_int(1), reader: None };
        let _ = std::thread::Builder::new().name("follow".into()).spawn(move || run.run());
        Self { post, shared }
    }
    /// hunt: finds the same words again as the page moves, and how a new mark looks.
    pub fn add(&self, marks: Vec<u64>, hwnd: isize, hunt: Option<(String, Mark)>) {
        let at = (self.shared.world.frame)(hwnd);
        let wiped = self.shared.state.lock().wiped;
        let g = Group { hwnd, at, marks, hunt, wiped, kept: None, base: HashMap::new(), strip: None, speed: 0, sum: 0, moved: f64::NEG_INFINITY, looked: f64::NEG_INFINITY, read: None, job: None, lost: 0.0, doubt: false, again: false, seen: f64::NEG_INFINITY, changed: clock(), touched: 0 };
        let mut inbox = self.post.inbox.lock();
        inbox.push(g);
        self.post.many.fetch_add(1, Ordering::Relaxed);
        self.post.wake.notify_all();
    }
    pub fn clear(&self) {
        let mut inbox = self.post.inbox.lock();
        inbox.clear();
        self.post.clear.store(true, Ordering::Relaxed);
        self.post.many.store(0, Ordering::Relaxed);
        self.post.wake.notify_all();
    }
    pub fn many(&self) -> usize {
        self.post.many.load(Ordering::Relaxed)
    }
}
impl Drop for Follower {
    fn drop(&mut self) {
        let _hold = self.post.inbox.lock();
        self.post.over.store(true, Ordering::Relaxed);
        self.post.wake.notify_all();
    }
}

struct Run {
    shared: Arc<Shared>,
    post: Arc<Post>,
    dice: Random,
    /// reads words on the side, so that marks keep following meanwhile
    reader: Option<mpsc::Sender<Box<dyn FnOnce() + Send>>>,
}

impl Run {
    fn run(&mut self) {
        real_pixels();
        let mut groups: Vec<Group> = vec![];
        let mut rest = f64::INFINITY;
        loop {
            {
                let mut inbox = self.post.inbox.lock();
                if inbox.is_empty() && !self.post.clear.load(Ordering::Relaxed) && !self.post.over.load(Ordering::Relaxed) {
                    if rest.is_finite() { self.post.wake.wait_for(&mut inbox, Duration::from_secs_f64(rest.max(0.002))); } else { self.post.wake.wait(&mut inbox) }
                }
                if self.post.over.load(Ordering::Relaxed) {
                    return;
                }
                if self.post.clear.swap(false, Ordering::Relaxed) {
                    groups.clear();
                }
                for new in inbox.drain(..) {
                    let now = clock();
                    match groups.iter_mut().find(|g| new.hunt.is_none() && g.hwnd == new.hwnd && g.hunt.is_none() && g.lost == 0.0 && now - g.moved > 0.5) {
                        Some(old) => {
                            old.marks.extend(new.marks);
                            (old.strip, old.kept, old.changed) = (None, None, now);
                        }
                        None => groups.push(new),
                    }
                }
                self.post.many.store(groups.len(), Ordering::Relaxed);
            }
            let begun = clock();
            rest = f64::INFINITY;
            let over = std::mem::take(&mut self.shared.state.lock().over);
            if !over.is_empty() { groups.retain(|g| { let ends = g.marks.iter().any(|id| over.contains(id)); if ends { self.shared.remove(&g.marks) } !ends }) }
            groups.retain_mut(|g| {
                rest = rest.min(self.follow(g));
                let stays = g.at.is_some() && (!g.marks.is_empty() || g.hunt.is_some());
                if !stays {
                    self.shared.remove(&g.marks); // the window was closed, or nothing is left
                }
                stays
            });
            if groups.is_empty() {
                (rest, self.reader) = (f64::INFINITY, None);
            }
            rest -= clock() - begun;
        }
    }

    /// The marks of a group, for a moment.
    fn marks<T>(&self, g: &Group, with: impl FnOnce(&mut Vec<&mut Live>) -> T) -> T {
        let mut s = self.shared.state.lock();
        let mut mine: Vec<&mut Live> = s.marks.iter_mut().filter(|m| g.marks.contains(&m.id)).collect();
        with(&mut mine)
    }
    /// A copy of them, to look at in peace.
    fn copy(&self, g: &Group) -> Vec<Live> {
        self.marks(g, |all| all.iter().map(|m| (**m).clone()).collect())
    }

    // --- one step -----------------------------------------------------------------
    /// Returns how long to wait before the next look.
    fn follow(&mut self, g: &mut Group) -> f64 {
        let now = clock();
        let (Some(at), Some(was)) = ((self.shared.world.frame)(g.hwnd), g.at) else {
            g.at = None;
            return 0.25;
        };
        if at != was && at.0 > -30000 {
            let (dx, dy) = ((at.0 - was.0) as f64, (at.1 - was.1) as f64);
            if (at.2 - at.0, at.3 - at.1) != (was.2 - was.0, was.3 - was.1) {
                (g.kept, g.strip, g.doubt) = (None, None, true); // another size: look at it anew
            }
            g.at = Some(at);
            self.marks(g, |all| for m in all { m.dx += dx; m.dy += dy });
            g.base.values_mut().for_each(|v| *v += dy);
            g.changed = now;
            self.tell();
        }
        let alive: Vec<u64> = self.marks(g, |all| all.iter().filter(|m| !m.gone).map(|m| m.id).collect());
        g.marks.retain(|id| alive.contains(id));
        let Some(area) = self.area(g) else {
            self.show(g, false);
            g.changed = now;
            return 0.12;
        };
        // On a page at rest, with nobody at the keys or the mouse, four pictures a second are enough. A touch brings the usual pace back at once.
        let touched = (self.shared.world.touched)();
        if touched != g.touched {
            (g.touched, g.changed) = (touched, now);
        }
        if g.kept.is_some() && g.job.is_none() && g.lost == 0.0 && now - g.changed > 3.0 && now - g.seen < 0.24 {
            return 0.07;
        }
        g.seen = now;
        if g.strip.is_none() {
            g.strip = Some(self.strip(g, area));
        }
        let new = self.look(g, area, None);
        if !g.kept.as_ref().is_some_and(|(k, _)| k.same_shape(&new)) {
            self.keep(g, &new);
        }
        let d = self.shift(g, &new);
        if g.lost > 0.0 && now - g.lost > 600.0 {
            self.shared.remove(&g.marks); // ten minutes without the page they were on
            g.marks.clear();
            g.hunt = None;
        }
        match d {
            None => {
                // what they were drawn on is not there
                if g.lost == 0.0 { g.lost = now }
                g.changed = now;
                if now - g.lost > 0.1 {
                    self.show(g, false);
                }
            }
            Some(d) => {
                let was = g.sum;
                g.lost = 0.0;
                g.sum = g.kept.as_ref().map_or(0, |k| k.1) + d;
                g.speed = g.sum - was;
                if d != 0 {
                    (g.moved, g.changed) = (now, now);
                }
                let away = self.place(g, &new, d);
                self.show(g, true);
                if !away {
                    self.keep(g, &new);
                }
            }
        }
        self.hunt(g, &new, area, now);
        if g.moved.is_finite() && now - g.moved > 0.4 && g.lost == 0.0 {
            (g.moved, g.strip) = (f64::NEG_INFINITY, None);
        }
        if now - g.moved < 0.4 { 0.012 } else if g.lost == 0.0 || now - g.lost < 3.0 { 0.07 } else { 0.25 }
    }

    fn tell(&self) {
        self.shared.state.lock().changed = true;
        self.shared.bell.ring();
    }

    /// The part of the window that is on its screen. None while something else covers it.
    fn area(&self, g: &Group) -> Option<Pixels> {
        let (l, t, r, b) = g.at?;
        let mid = ((l + r) as f64 / 2.0, (t + b) as f64 / 2.0);
        let mon = (self.shared.world.screens)().into_iter().find(|s| s.0 as f64 <= mid.0 && mid.0 < s.2 as f64 && s.1 as f64 <= mid.1 && mid.1 < s.3 as f64).unwrap_or((l, t, r, b));
        let (l, t, r, b) = (l.max(mon.0), t.max(mon.1), r.min(mon.2), b.min(mon.3));
        if r - l < 60 || b - t < 60 {
            return None;
        }
        let spots = self.marks(g, |all| all.iter().take(12).map(|m| { let a = bounds(&m.look); ((a.0 + a.2) / 2.0 + m.dx, (a.1 + a.3) / 2.0 + m.dy) }).collect::<Vec<_>>());
        let inside = |s: &(f64, f64)| l as f64 <= s.0 && s.0 < r as f64 && t as f64 <= s.1 && s.1 < b as f64;
        [((l + r) as f64 / 2.0, (t + b) as f64 / 2.0)].into_iter().chain(spots).filter(inside).any(|s| (self.shared.world.owner)(s.0, s.1) == g.hwnd).then_some((l, t, r, b))
    }

    /// Which columns to watch: those around the marks, at least 480 pixels wide.
    fn strip(&self, g: &Group, area: Pixels) -> (i32, i32) {
        let (l, r) = (area.0 as f64, area.2 as f64);
        let ends = self.marks(g, |all| all.iter().map(|m| { let a = bounds(&m.look); (a.0 + m.dx, a.2 + m.dx) }).reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)))).unwrap_or(((l + r) / 2.0, (l + r) / 2.0));
        let (mut a, mut b) = (l.max(ends.0 - 160.0), r.min(ends.1 + 160.0));
        if b - a < 480.0 {
            let mid = ((a + b) / 2.0).max(l + 240.0).min(r - 240.0);
            (a, b) = (l.max(mid - 240.0), r.min(mid + 240.0));
        }
        let band = BAND as i32;
        let whole = |v: i32| v.div_euclid(band) * band;
        let wide = whole((b - a) as i32).max(band * 4).min(whole(area.2 - area.0));
        ((a as i32 - area.0).min(area.2 - area.0 - wide).max(0), wide)
    }

    fn look(&self, g: &Group, area: Pixels, picture: Option<&Picture>) -> Look {
        let (x, wide) = g.strip.map_or((area.0, area.2 - area.0), |s| (area.0 + s.0, s.1));
        let part = match picture {
            Some(p) => p.crop((x - area.0) as usize, 0, (x - area.0 + wide) as usize, p.h),
            None => (self.shared.world.grab)((x, area.1, x + wide, area.3)),
        };
        let (many, high) = (part.w / BAND, part.h);
        let mut cells = Vec::with_capacity(many * high);
        for row in part.rgb.chunks_exact((part.w * 3).max(1)) {
            // the grays of the Python version, so that its limits hold
            cells.extend(row.as_chunks::<{ BAND * 3 }>().0.iter().map(|c| c.as_chunks::<3>().0.iter().map(|p| ((p[0] as u32 * 19595 + p[1] as u32 * 38470 + p[2] as u32 * 7471 + 0x8000) >> 16) as u16).sum::<u16>()));
        }
        let (mut free, late) = (vec![true; cells.len()], (g.speed.abs() + 4) as f64);
        self.marks(g, |all| for m in all.iter().filter(|m| m.seen > 0.0 || m.on) {
            let (l, t, r, b) = reach(&m.look, m.k);
            let (l, t, r, b) = (l + m.dx - x as f64, t + m.dy - area.1 as f64, r + m.dx - x as f64, b + m.dy - area.1 as f64);
            let (a, c) = ((l / BAND as f64).floor() as i64, (r / BAND as f64).floor() as i64 + 1);
            if c > 0 && a < many as i64 {
                for y in ((t - late) as i64).clamp(0, high as i64) as usize..((b + late) as i64).clamp(0, high as i64) as usize {
                    free[y * many + a.max(0) as usize..y * many + (c as usize).min(many)].fill(false);
                }
            }
        });
        let mut rich = vec![false; cells.len()];
        for i in 3 * many..cells.len().saturating_sub(3 * many) {
            let c = cells[i] as i32;
            rich[i] = free[i] && ((c - cells[i - 3 * many] as i32).abs() > STEP || (c - cells[i + 3 * many] as i32).abs() > STEP);
        }
        Look { cells, free, rich, many, high, x, y: area.1 }
    }

    fn keep(&self, g: &mut Group, new: &Look) {
        g.kept = Some((new.clone(), g.sum));
        g.base = self.marks(g, |all| all.iter().map(|m| (m.id, m.dy)).collect());
    }

    /// How many pixels the page has moved up or down since the kept look: 0, or None when nothing fits any more.
    fn shift(&mut self, g: &Group, new: &Look) -> Option<i32> {
        let Some((old, sum)) = g.kept.as_ref().filter(|(k, _)| k.same_shape(new)) else { return Some(0) };
        let (mut differ, mut all) = (vec![], 0);
        for i in 0..old.cells.len() {
            if old.rich[i] && new.free[i] {
                all += 1;
                if old.differ(i, new, i) > STEP {
                    differ.push(i);
                }
            }
        }
        let some = differ.len();
        if (some as f64) < f64::max(12.0, all as f64 * 0.03) {
            return Some(0);
        }
        if some > 700 {
            for i in 0..700 {
                let j = i + self.dice.below((some - i) as u32) as usize;
                differ.swap(i, j);
            }
            differ.truncate(700);
        }
        // What looks alike and has stood there all along is no trace of a move: a row that is highlighted now looks like the row above it as it was.
        let stood: Vec<bool> = (0..old.cells.len()).map(|i| new.free[i] && old.free[i] && old.differ(i, new, i) <= STEP).collect();
        let (many, high) = (old.many as i32, old.high as i32);
        let guess = g.sum - sum + g.speed;
        let score = |d: i32| {
            let (mut n, mut hit) = (0, 0);
            for i in &differ {
                let to = *i as i32 + d * many;
                if to >= 0 && to < high * many && new.free[to as usize] && !stood[to as usize] {
                    n += 1;
                    hit += (old.differ(*i, new, to as usize) < STEP) as i32;
                }
            }
            if n as f64 >= f64::max(30.0, differ.len() as f64 * 0.12) { hit as f64 / n.max(1) as f64 } else { 0.0 }
        };
        for (range, enough) in [(guess - 50..guess + 51, 0.86), (40 - high..high - 40, 0.92)] {
            let got: Vec<(i32, f64)> = range.map(|d| (d, score(d))).collect();
            let top = got.iter().map(|g| g.1).fold(0.0, f64::max);
            if top > enough {
                return got.iter().filter(|g| g.1 >= top - 0.02).map(|g| g.0).min_by_key(|d| (d - guess).abs());
            }
        }
        if (some as f64) < all as f64 * 0.35 { Some(0) } else { None } // a video or a menu beside them
    }

    /// Moves the marks. True if what is around some of them is gone.
    fn place(&self, g: &mut Group, new: &Look, d: i32) -> bool {
        let Some((old, _)) = &g.kept else { return false };
        let (now, many, high) = (clock(), old.many as i64, old.high as i64);
        let (mut away, mut told, mut late) = (false, false, vec![]);
        let base = &mut g.base;
        let mut s = self.shared.state.lock();
        for m in s.marks.iter_mut().filter(|m| g.marks.contains(&m.id)) {
            let base = *base.entry(m.id).or_insert(m.dy - d as f64);
            let (l, t, r, b) = bounds(&m.look);
            let column = |x: f64| ((x + m.dx - old.x as f64) / BAND as f64).floor() as i64;
            let (x0, x1) = (column(l - 70.0).max(0), (column(r + 70.0) + 1).min(many));
            let (y0, y1) = (((t + base - 34.0 - old.y as f64) as i64).max(0), ((b + base + 34.0 - old.y as f64) as i64).min(high));
            // how much of what was around it is there, that many pixels lower
            let there = |d: i64| {
                let (mut n, mut hit) = (0, 0);
                for y in y0.max(-d)..y1.min(high - d) {
                    for x in x0..x1 {
                        let (i, j) = ((y * many + x) as usize, ((y + d) * many + x) as usize);
                        if old.rich[i] && new.free[j] {
                            n += 1;
                            hit += (old.differ(i, new, j) < STEP) as i32;
                        }
                    }
                }
                (n >= 10).then(|| hit as f64 / n as f64)
            };
            let (here, moved) = (there(0), if d != 0 { there(d as i64) } else { None });
            let stays = d != 0 && here.is_some_and(|h| h > 0.85 && h > moved.unwrap_or(0.0)); // a menu beside the page that does not scroll
            let dy = base + if stays { 0.0 } else { d as f64 };
            told |= dy != m.dy;
            m.dy = dy;
            if (if stays || d == 0 { here } else { moved }).is_some_and(|f| f < 0.3) {
                if m.away == 0.0 { m.away = now }
                if now - m.away < 1.5 { away = true } else { late.push(m.id) }
            } else {
                m.away = 0.0;
            }
        }
        drop(s);
        if told {
            self.tell();
        }
        if !late.is_empty() {
            self.shared.remove(&late);
        }
        away
    }

    // --- words ----------------------------------------------------------------------
    /// Reads the window again when it looks different: marks land exactly on the words, new places get one, and places that are gone lose theirs.
    fn hunt(&mut self, g: &mut Group, new: &Look, area: Pixels, now: f64) {
        let Some((words, _)) = g.hunt.clone() else { return };
        if g.job.as_ref().is_some_and(|j| j.0.get().is_some()) && let Some((job, then)) = g.job.take()
            && let Some(spots) = job.get().cloned().flatten() {
                self.found(g, &spots, g.sum - then, area);
            }
        if g.job.is_some() || now - g.looked < if now - g.moved < 0.3 { 0.12 } else { 0.3 } {
            return;
        }
        match &g.read {
            Some((old, _)) if old.same_shape(new) && old.x == new.x => {
                let (mut both, mut differ) = (0, 0);
                for i in 0..old.cells.len() {
                    if old.free[i] && new.free[i] && (old.rich[i] || new.rich[i]) {
                        both += 1;
                        differ += (old.differ(i, new, i) > STEP) as i32;
                    }
                }
                if (differ as f64) < f64::max(8.0, both as f64 * 0.004) && !(g.again && now - g.moved.max(g.looked) > 0.35) {
                    return;
                }
            }
            Some((_, sum)) if !g.doubt && g.sum == *sum && g.lost == 0.0 => {
                g.read = Some((new.clone(), g.sum)); // only other columns
                return;
            }
            _ => {}
        }
        g.read = Some((new.clone(), g.sum));
        (g.looked, g.again) = (now, now - g.moved < 0.4 || g.lost > 0.0); // read in motion: read once more when it rests
        let (picture, marks) = ((self.shared.world.grab)(area), self.copy(g));
        let d = g.kept.is_some().then(|| self.look(g, area, Some(&picture))).and_then(|l| self.shift(g, &l)); // the page may have moved on since the last look
        let then = d.map_or(g.sum, |d| g.kept.as_ref().map_or(0, |k| k.1) + d);
        let done = Arc::new(OnceLock::new());
        let (tell, world) = (done.clone(), self.shared.world.clone());
        let job = Box::new(move || {
            let read = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                let clean = without(&picture, area, &marks).ok()?;
                let (x, y) = (area.0 as f64, area.1 as f64);
                Some((world.find)(&clean, &words).ok()?.into_iter().map(|b| (b.0 + x, b.1 + y, b.2 + x, b.3 + y)).filter(|b| !(world.ours)(*b)).collect())
            }));
            let _ = tell.set(read.ok().flatten());
        });
        let reader = self.reader.get_or_insert_with(|| {
            let (to, from) = mpsc::channel::<Box<dyn FnOnce() + Send>>();
            let _ = std::thread::Builder::new().name("hunt".into()).spawn(move || from.into_iter().for_each(|job| job()));
            to
        });
        if reader.send(job).is_ok() {
            g.job = Some((done, then));
        }
    }

    fn found(&self, g: &mut Group, spots: &[Area], since: i32, area: Pixels) {
        let now = clock();
        let (since, still) = (since as f64, since == 0 && now - g.moved > 0.3);
        let unsure = g.lost > 0.0 || g.doubt;
        let (high, low) = (area.1 as f64, area.3 as f64);
        let mut fresh = vec![];
        let mut s = self.shared.state.lock();
        if s.wiped != g.wiped {
            return; // cleared meanwhile
        }
        let mut left: Vec<u64> = g.marks.clone();
        for spot in spots {
            let near = |m: &Live, off: f64| { let b = bounds(&m.look); left.contains(&m.id) && (b.0 + m.dx - spot.0).abs() < 14.0 && (b.1 + m.dy - spot.1 - off).abs() < 14.0 };
            let at = s.marks.iter().position(|m| near(m, since)).or_else(|| s.marks.iter().position(|m| since != 0.0 && near(m, 0.0)));
            let Some(m) = at.map(|i| &mut s.marks[i]) else {
                fresh.push((spot.0, spot.1 + since, spot.2, spot.3 + since));
                continue;
            };
            left.retain(|id| *id != m.id);
            (m.away, m.missed) = (0.0, 0);
            let b = bounds(&m.look);
            if still {
                m.dx = spot.0 - b.0;
                let off = spot.1 - b.1 - m.dy;
                if off.abs() > 1.5 && off.abs() < 14.0 {
                    let was = m.dy;
                    m.dy += off;
                    *g.base.entry(m.id).or_insert(was) += off;
                }
            }
        }
        s.changed = true;
        if unsure && spots.is_empty() {
            return;
        }
        let room = (MOST + left.len()).saturating_sub(g.marks.len());
        let mut gone = vec![];
        for m in s.marks.iter_mut().filter(|m| left.contains(&m.id)) {
            m.missed += still as u32;
            let y = bounds(&m.look).1 + m.dy;
            g.again |= m.missed == 1 && high < y && y < low - 20.0;
            if unsure || m.missed > 1 && high < y && y < low || m.away > 0.0 || !(high - 400.0 < y && y < low + 400.0) {
                (m.on, m.gone) = (false, true);
                gone.push(m.id);
            }
        }
        g.marks.retain(|id| !gone.contains(id));
        if let Some((_, style)) = &g.hunt {
            let made: Vec<Live> = fresh.into_iter().take(room).map(|a| self.shared.mark(Mark { area: Some(a), ..style.clone() }, 0.0)).collect();
            for m in &made {
                g.marks.push(m.id);
                g.base.insert(m.id, m.dy - (g.sum - g.kept.as_ref().map_or(g.sum, |k| k.1)) as f64);
            }
            if !made.is_empty() {
                Shared::add(&mut s, made);
            }
        }
        if unsure {
            (g.kept, g.lost, g.doubt, g.strip) = (None, 0.0, false, None);
        }
        drop(s);
        self.shared.bell.ring();
    }

    fn show(&self, g: &Group, on: bool) {
        let Some(at) = g.at else { return };
        let mut told = false;
        let mut s = self.shared.state.lock();
        for m in s.marks.iter_mut().filter(|m| g.marks.contains(&m.id)) {
            let (l, t, r, b) = bounds(&m.look);
            let (x, y) = ((l + r) / 2.0 + m.dx, (t + b) / 2.0 + m.dy);
            let inside = at.0 as f64 <= x && x <= at.2 as f64 && at.1 as f64 <= y && y <= at.3 as f64;
            let want = on && inside && m.away == 0.0 && !m.gone && (self.shared.world.owner)(x, y) == g.hwnd;
            told |= want != m.on;
            m.on = want;
        }
        drop(s);
        if told {
            self.tell();
        }
    }
}
