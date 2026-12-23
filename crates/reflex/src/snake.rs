//! Plays snake by itself: follows the head from square to square, steers once in each, and never into a corner it cannot leave.
use std::collections::{HashMap, HashSet, VecDeque};

use crate::ops::key;
use crate::set::Set;
use crate::value::{Key, Kind, Result, Stop, Value, raise};
use crate::{NAMES, Reflex};

type Cell = (i64, i64);
const WAYS: [Cell; 4] = [(1, 0), (-1, 0), (0, 1), (0, -1)];

/// One snake that is being played.
#[derive(Clone)]
pub struct Game {
    /// its squares, row by row
    on: Vec<Cell>,
    /// from the tail to the head
    trail: Vec<Cell>,
    dir: Option<Cell>,
    food: Option<Cell>,
    pub ate: i64,
    since: f64,
    tries: u32,
    plan: Option<Cell>,
    late: bool,
    full: f64,
    turns: Vec<bool>,
    ready: bool,
    moved: bool,
    over: bool,
    beats: Vec<f64>,
    pace: f64,
    still: f64,
    next: Option<Cell>,
}
impl Game {
    fn new(at: f64) -> Self {
        Self { on: vec![], trail: vec![], dir: None, food: None, ate: 0, since: at, tries: 0, plan: None, late: false, full: 0.4, turns: vec![], ready: false, moved: false, over: false, beats: vec![], pace: 0.0, still: at, next: None }
    }
}
fn add(a: Cell, b: Cell) -> Cell {
    (a.0 + b.0, a.1 + b.1)
}
fn beside(a: Cell, b: Cell) -> bool {
    (a.0 - b.0).abs() + (a.1 - b.1).abs() == 1
}
/// The squares in the order in which Python goes through a set of them, which decides between two that are as good.
fn set(cells: &[Cell]) -> Set {
    let mut s = Set::default();
    cells.iter().filter_map(|c| key(&Value::tuple(vec![Value::Int(c.0), Value::Int(c.1)])).ok()).for_each(|k| s.add(k));
    s
}
fn cells(s: &Set) -> Vec<Cell> {
    s.keys().filter_map(|Key(v, _)| match v { Value::Tuple(t) => match t.0[..] { [Value::Int(a), Value::Int(b)] => Some((a, b)), _ => None }, _ => None }).collect()
}
/// A snake from its tail to its head.
fn ordered(on: &[Cell], head: Cell) -> Vec<Cell> {
    let (mut out, mut at) = (vec![head], head);
    while let Some(n) = on.iter().find(|c| beside(**c, at) && !out.contains(c)) {
        at = *n;
        out.push(at);
    }
    out.reverse();
    out
}
/// The shortest way from the head to a square. The body moves on meanwhile: a square is free again once its part has left.
fn way(body: &[Cell], goal: Cell, inside: &dyn Fn(Cell) -> bool) -> Vec<Cell> {
    let leaves: HashMap<Cell, usize> = body.iter().enumerate().map(|(i, c)| (*c, i + 1)).collect();
    let head = body[body.len() - 1];
    let mut came = HashMap::from([(head, None)]);
    let mut todo = VecDeque::from([(head, 0)]);
    while let Some((at, n)) = todo.pop_front() {
        if at == goal && n > 0 {
            let (mut way, mut at) = (vec![], at);
            while let Some(Some(before)) = came.get(&at) {
                way.push(at);
                at = *before;
            }
            way.reverse();
            return way;
        }
        for d in WAYS {
            let c = add(at, d);
            if inside(c) && !came.contains_key(&c) && leaves.get(&c).copied().unwrap_or(0) < n + 1 {
                came.insert(c, Some(at));
                todo.push_back((c, n + 1));
            }
        }
    }
    vec![]
}
/// How many squares can be reached.
fn room(start: Cell, blocked: &HashSet<Cell>, cols: i64, rows: i64) -> usize {
    let (mut seen, mut todo) = (HashSet::from([start]), vec![start]);
    while let Some(at) = todo.pop() {
        for d in WAYS {
            let n = add(at, d);
            if 0 <= n.0 && n.0 < cols && 0 <= n.1 && n.1 < rows && !blocked.contains(&n) && seen.insert(n) {
                todo.push(n);
            }
        }
    }
    seen.len()
}
/// To the food, if the tail can still be reached from there. Otherwise after the tail by the longest way round, until there is room.
fn steer(body: &[Cell], d: Cell, food: Option<Cell>, inside: &dyn Fn(Cell) -> bool) -> Option<Cell> {
    let head = body[body.len() - 1];
    let to = food.map_or(vec![], |f| way(body, f, inside));
    if let Some(first) = to.first() {
        let all: Vec<Cell> = body.iter().chain(&to).copied().collect();
        let then = &all[all.len().saturating_sub(body.len() + 1)..];
        if body.len() < 6 || !way(then, then[0], inside).is_empty() {
            return Some((first.0 - head.0, first.1 - head.1));
        }
    }
    let mut best = None;
    for w in WAYS {
        let c = add(head, w);
        if !inside(c) || body[1..].contains(&c) {
            continue;
        }
        let then: Vec<Cell> = body[1..].iter().copied().chain([c]).collect();
        let tail = way(&then, then[0], inside).len();
        let score = (tail > 0, if tail > 0 { tail } else { room(c, &then.iter().copied().collect(), 80, 80) }, w == d);
        if best.is_none_or(|(b, _)| score > b) {
            best = Some((score, w));
        }
    }
    best.map(|b| b.1)
}
fn index(color: &Value) -> usize {
    NAMES.iter().position(|n| matches!(color, Value::Str(s) if s.as_str() == *n)).unwrap_or(0)
}

impl Reflex<'_> {
    /// Checks the count of the squares: the food and the snake lie in the middle of theirs.
    fn board(&mut self, at: [f64; 4], cols: i64, rows: i64, me: &Value, food: &Value) -> Result<(i64, i64)> {
        let [x0, y0, x1, y1] = at;
        let body = self.find(me, Some(at), &|| Ok(30.0))?;
        let meal = self.find(food, Some(at), &|| Ok(30.0))?;
        if body.is_empty() {
            let mut there = vec![];
            for n in NAMES {
                let v = crate::format::round_to(self.share(at, &n.into())?, 3)?;
                if v > 0.002 {
                    there.push(format!("{n} {:.1}%", v * 100.0));
                }
            }
            return raise(Kind::ValueError, format!("there is no {} snake on that board. It has {}", NAMES[index(me)], there.join(", ")));
        }
        if x0 == x1 || y0 == y1 {
            return raise(Kind::ZeroDivisionError, "float division by zero");
        }
        let off = |at: f64, start: f64, size: f64| (((at - start) / size).rem_euclid(1.0) - 0.5).abs() * 2.0;
        let wrong = |c: i64, r: i64| {
            let (w, h) = ((x1 - x0) / c as f64, (y1 - y0) / r as f64);
            let mut miss = meal.first().map_or(0.0, |f| off(f[0], x0, w) + off(f[1], y0, h));
            let b = body[0];
            if b[2].min(b[3]) < 1.3 * w.max(h) {
                miss += if b[2] >= b[3] { off(b[1], y0, h) } else { off(b[0], x0, w) };
            }
            miss + 6.0 * (w / h - 1.0).abs() + 0.06 * ((c - cols).abs() + (r - rows).abs()) as f64
        };
        let mut best: Option<(f64, Cell)> = None;
        for c in 4.max(cols.saturating_sub(3))..cols.saturating_add(4) {
            for r in 4.max(rows.saturating_sub(3))..rows.saturating_add(4) {
                let v = wrong(c, r);
                if best.is_none_or(|b| v < b.0) {
                    best = Some((v, (c, r)));
                }
            }
        }
        best.map_or_else(|| raise(Kind::ValueError, "min() iterable argument is empty"), |b| Ok(b.1))
    }

    /// Steers the snake for this picture. Returns how often the food has moved.
    pub fn snake(&mut self, at: [f64; 4], cols: i64, rows: i64, me: &Value, food: &Value) -> Result<i64> {
        let known = (index(me), index(food));
        let (cols, rows) = match self.boards.get(&known) {
            Some(b) => *b,
            None => {
                let b = self.board(at, cols, rows, me, food)?;
                self.boards.insert(known, b);
                b
            }
        };
        let g = self.cells(at, cols.clamp(1, 80) as usize, rows.clamp(1, 80) as usize);
        if cols > 80 || rows > 80 {
            return raise(Kind::IndexError, "list index out of range");
        }
        // dark orange is brown, so what is called brown is both
        let share = |c: Cell, i: usize| { let s = &g[c.1 as usize][c.0 as usize]; if i == 5 { s[5] + s[4] } else { s[i] } };
        let now = self.at;
        let mut k = self.snakes.iter().find(|s| s.0 == known).map_or_else(|| Game::new(now), |s| s.1.clone());
        let done = self.play(&mut k, cols, rows, &|c| share(c, known.0), &|c| share(c, known.1));
        match self.snakes.iter_mut().find(|s| s.0 == known) {
            Some(s) => s.1 = k,
            None => self.snakes.push((known, k)),
        }
        done
    }
    fn play(&mut self, k: &mut Game, cols: i64, rows: i64, mine: &dyn Fn(Cell) -> f64, foods: &dyn Fn(Cell) -> f64) -> Result<i64> {
        if k.over {
            return Err(Box::new(Stop::Over("the board is covered or the snake is gone, so the game is over".into())));
        }
        let at = self.at;
        let all = || (0..rows).flat_map(|r| (0..cols).map(move |c| (c, r)));
        let before: HashSet<Cell> = k.on.iter().copied().collect();
        let on: Vec<Cell> = all().filter(|c| mine(*c) > if before.contains(c) { 0.07 } else { 0.15 }).collect();
        let was = std::mem::replace(&mut k.on, on.clone());
        let has: HashSet<Cell> = on.iter().copied().collect();
        let meal = all().filter(|c| !has.contains(c)).map(|c| (foods(c), c)).fold(None, |b: Option<(f64, Cell)>, m| if b.is_some_and(|b| b >= m) { b } else { Some(m) });
        if let Some((share, c)) = meal && share > 0.15 && Some(c) != k.food {
            k.ate += k.food.is_some() as i64;
            k.food = Some(c);
        }
        if on.is_empty() {
            return Ok(k.ate);
        }
        let new = cells(&set(&on).without(&set(&was), false));
        if on != was {
            k.still = at;
        }
        let inside = |c: Cell| 0 <= c.0 && c.0 < cols && 0 <= c.1 && c.1 < rows;
        let mut due = 0.0;
        if k.beats.len() > 3 {
            // The game moves it at a fixed beat. The beat is surer than how full a square looks, because the head swells near food.
            let (b, n) = (&k.beats, k.beats.len());
            let mut apart: Vec<f64> = (0..n).flat_map(|i| (i + 4.min(n / 2)..n).map(move |j| (b[j] - b[i]) / (j - i) as f64)).collect();
            apart.sort_by(f64::total_cmp);
            k.pace = apart[apart.len() / 2];
            let mut phase: Vec<f64> = b.iter().enumerate().map(|(i, t)| t - i as f64 * k.pace).collect();
            phase.sort_by(f64::total_cmp);
            due = phase[n / 2] + n as f64 * k.pace;
        }
        if let (Some(d), Some(&head)) = (k.dir, k.trail.last()) {
            // Only the square it was steered to, or the one straight ahead, can be the next. Its head swells when it opens its mouth, and that is no step.
            let came = [k.plan.unwrap_or(d), d].into_iter().find(|w| {
                let cell = add(head, *w);
                has.contains(&cell)
                    && (mine(cell) > k.full && at > due - 0.12 * k.pace || due != 0.0 && at > due + 0.15 * k.pace)
                    && !k.trail[k.trail.len().saturating_sub(3)..].contains(&cell)
                    && (!k.trail.contains(&cell) || new.contains(&cell))
            });
            if let Some(came) = came {
                if let Some(plan) = k.plan && (plan != d || came != d) { // a turn: did it come where it was meant to?
                    k.turns.push(came != plan);
                    k.turns.drain(..k.turns.len().saturating_sub(6));
                    let missed = |t: &[bool]| t.iter().filter(|t| **t).count();
                    if k.full > 0.3 && missed(&k.turns[k.turns.len().saturating_sub(4)..]) > 1 { // the keys come too late, so notice a new square sooner
                        (k.full, k.turns, k.beats) = (0.27, vec![], vec![]);
                    } else if missed(&k.turns) > 2 { // still: this game only turns one square later
                        k.late = true;
                    }
                }
                k.beats.push(at);
                k.beats.drain(..k.beats.len().saturating_sub(14));
                (k.dir, k.since, k.ready, k.moved) = (Some(came), at, true, true);
                k.plan = if k.late { k.next.take() } else { None };
                k.trail.push(add(head, came));
            } else if k.moved && (on.len() > k.trail.len() + 9 || at - k.since > 0.8 && at - k.still > 1.2) {
                k.over = true; // something else covers the board
            } else if at - k.since > 0.3 && k.moved && !new.is_empty() { // lost: look for it again
                (k.trail, k.dir, k.beats) = (vec![], None, vec![]);
            }
        }
        if k.trail.is_empty() {
            if !was.is_empty() && !new.is_empty() && new.len() < 4 {
                let was = cells(&set(&was));
                let near = new.iter().flat_map(|n| was.iter().map(move |o| (*n, *o))).find(|(n, o)| beside(*n, *o));
                if let Some((head, o)) = near { // it moves already
                    (k.trail, k.dir, k.since, k.ready) = (ordered(&cells(&set(&on)), head), Some((head.0 - o.0, head.1 - o.1)), at, true);
                }
            } else if at - k.since > 0.4 && k.tries < 6 { // it waits for a key
                k.tries += 1;
                k.since = at;
                let tip = on.iter().copied().max().unwrap_or_default();
                if tip.0 + 1 >= cols || k.tries.is_multiple_of(3) {
                    self.press("space")?;
                } else {
                    self.press("right")?;
                    (k.trail, k.dir, k.plan) = (ordered(&cells(&set(&on)), tip), Some((1, 0)), Some((1, 0)));
                }
            }
        } else if !k.ready && at - k.since > 1.0 { // the first key did nothing
            (k.trail, k.dir, k.plan, k.since) = (vec![], None, None, at);
        }
        let Some(mut d) = k.dir.filter(|_| !k.trail.is_empty() && k.ready) else { return Ok(k.ate) };
        k.ready = false;
        while k.trail.len() > 1 && !has.contains(&k.trail[0]) {
            k.trail.remove(0);
        }
        let mut body = k.trail.clone();
        if k.late { // decide one square ahead
            d = k.plan.unwrap_or(d);
            body.push(add(body[body.len() - 1], d));
        }
        if let Some(go) = steer(&body, d, k.food, &inside) {
            *if k.late { &mut k.next } else { &mut k.plan } = Some(go);
            if go != d {
                self.press(match go { (1, 0) => "right", (-1, 0) => "left", (0, 1) => "down", _ => "up" })?;
            }
        }
        Ok(k.ate)
    }
}
