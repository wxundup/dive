//! The real-time games of the suite `reflexes`: they move on while Dive looks at them, drawn in the colors of the ones people play.
use std::collections::{HashSet, VecDeque};
use std::sync::LazyLock;
use std::time::Instant;

use dive_types::{Area, Picture};

use crate::draw::Draw;
use crate::pyrandom::Random;

pub const W: usize = 1280;
pub const H: usize = 900;
/// The picture is one screen refresh behind, as on a real display.
const LAG: f64 = 0.017;

static BEGUN: LazyLock<Instant> = LazyLock::new(Instant::now);
pub fn clock() -> f64 {
    BEGUN.elapsed().as_secs_f64()
}

pub struct State {
    r: Random,
    pub over: bool,
    pub score: u32,
    down: HashSet<String>,
}
impl State {
    fn held(&self, a: &str, b: &str) -> f64 {
        f64::from(u8::from(self.down.contains(a) || self.down.contains(b)))
    }
}

pub trait Rules: Send {
    fn advance(&mut self, s: &mut State, now: f64);
    fn hit(&mut self, _s: &mut State, _k: &str) {}
    fn tap(&mut self, _s: &mut State, _x: f64, _y: f64, _now: f64) {}
    fn draw(&self, s: &State, d: &mut Draw, now: f64);
}

#[derive(Clone, Copy)]
pub struct Info {
    pub name: &'static str,
    /// what is said to ask for it
    pub say: &'static str,
    pub want: u32,
    pub area: Area,
}
pub struct Game {
    pub info: Info,
    pub s: State,
    rules: Box<dyn Rules>,
    old: VecDeque<(f64, Picture)>,
    pub film: Option<Picture>,
}
impl Game {
    pub fn picture(&mut self) -> &Picture {
        let now = clock();
        self.rules.advance(&mut self.s, now);
        let mut d = Draw::new(W, H, "#111111");
        self.rules.draw(&self.s, &mut d, now);
        self.old.push_back((now, d.0));
        while self.old.len() > 1 && self.old[1].0 <= now - LAG {
            self.old.pop_front();
        }
        &self.old[0].1
    }
    pub fn grab(&mut self, b: Area) -> Picture {
        self.picture().crop(b.0.max(0) as usize, b.1.max(0) as usize, b.2.max(0) as usize, b.3.max(0) as usize)
    }
    pub fn key(&mut self, k: &str, down: bool) {
        self.rules.advance(&mut self.s, clock());
        if down {
            self.s.down.insert(k.into());
            self.rules.hit(&mut self.s, k);
        } else {
            self.s.down.remove(k);
        }
    }
    pub fn click(&mut self, x: f64, y: f64) {
        let now = clock();
        self.rules.advance(&mut self.s, now);
        self.rules.tap(&mut self.s, x, y, clock());
    }
}

pub const NAMES: [&str; 10] = ["snake", "catch", "targets", "flap", "runner", "green", "dodge", "retro", "pong", "tiles"];

pub fn make(name: &str, seed: u32) -> Option<Game> {
    let mut s = State { r: Random::new(seed), over: false, score: 0, down: HashSet::new() };
    let now = clock();
    let info = |name, say, want, area| Info { name, say, want, area };
    let (info, rules): (Info, Box<dyn Rules>) = match name {
        "snake" => (info("snake", "Play this snake game and get to five", 5, (400, 200, 995, 725)), Box::new(Snake::new(false, now))),
        "retro" => (info("retro", "Get to six in this snake game", 6, (400, 200, 995, 725)), Box::new(Snake::new(true, now))),
        "catch" => {
            let mut g = Catch { x: 640.0, bx: 0.0, by: 0.0, vx: 0.0, last: now };
            g.fresh(&mut s);
            (info("catch", "Play this game, catch six balls with the paddle using the arrow keys", 6, (300, 100, 980, 800)), Box::new(g))
        }
        "targets" => (info("targets", "Click ten of these red targets, they vanish quickly", 10, (240, 100, 1040, 800)), Box::new(Targets { at: None, due: now + 0.4, since: 0.0, missed: 0 })),
        "flap" => {
            let pipes = (0..4).map(|k| Pipe { x: 1000.0 + 270.0 * k as f64, y: s.r.randint(280, 600) as f64, passed: false }).collect();
            (info("flap", "Play this game for me, space flaps the bird. Get through five pipes", 5, (340, 100, 940, 800)), Box::new(Flap { y: 430.0, v: 0.0, go: false, last: now, pipes }))
        }
        "runner" => {
            let blocks = (0..4).map(|k| {
                let x = (1000 + 460 * k + s.r.randint(0, 160)) as f64;
                Block { x, w: [24.0, 40.0][s.r.below(2) as usize], passed: false }
            }).collect();
            (info("runner", "Play this runner game, jump over eight blocks", 8, (300, 300, 980, 620)), Box::new(Runner { h: 0.0, v: 0.0, go: false, speed: 420.0, last: now, blocks }))
        }
        "green" => {
            let due = now + s.r.uniform(1.0, 2.5);
            (info("green", "Do this reaction test five times, click as soon as it turns green", 5, (200, 150, 1080, 750)), Box::new(Green { state: "wait", times: vec![], due, since: 0.0 }))
        }
        "dodge" => (info("dodge", "Play this car game, get past ten rocks", 10, (440, 100, 840, 800)), Box::new(Dodge { lane: 2, rocks: vec![], last: now, due: now + 1.0 })),
        "pong" => {
            let v = [430.0, [-260.0, 260.0][s.r.below(2) as usize]];
            (info("pong", "Play pong for me, I am the right paddle, W is up and S is down. Hit the ball five times", 5, (240, 150, 1040, 750)), Box::new(Pong { y: 450.0, b: [500.0, 400.0], v, last: now }))
        }
        "tiles" => {
            let tiles = (0..5).map(|k| Tile { c: s.r.randint(0, 3), y: 100.0 - 175.0 * k as f64, hit: false }).collect();
            (info("tiles", "Play this piano tiles game, click the black tiles before they get to the bottom, get twenty", 20, (440, 100, 840, 800)), Box::new(Tiles { tiles, last: now, speed: 330.0 }))
        }
        _ => return None,
    };
    Some(Game { info, s, rules, old: VecDeque::new(), film: None })
}

fn step(last: &mut f64, now: f64) -> f64 {
    let dt = (now - *last).clamp(0.0, 0.1);
    *last = now;
    dt
}

/// 17 by 15 squares of 35 px, a step every 135 ms, moving smoothly. Starts with the first key. Retro: another look, and it already moves.
struct Snake {
    body: Vec<(i64, i64)>,
    dir: Option<(i64, i64)>,
    next: Vec<(i64, i64)>,
    apple: (i64, i64),
    stepped: f64,
    retro: bool,
}
impl Snake {
    fn new(retro: bool, now: f64) -> Self {
        Self { body: vec![(4, 7), (3, 7), (2, 7), (1, 7)], dir: retro.then_some((1, 0)), next: vec![], apple: if retro { (14, 3) } else { (12, 7) }, stepped: if retro { now } else { 0.0 }, retro }
    }
    fn ahead(&self) -> (i64, i64) {
        let d = self.dir.unwrap_or((1, 0));
        (self.body[0].0 + d.0, self.body[0].1 + d.1)
    }
}
impl Rules for Snake {
    fn hit(&mut self, s: &mut State, k: &str) {
        let d = match k { "left" | "a" => (-1, 0), "right" | "d" => (1, 0), "up" | "w" => (0, -1), "down" | "s" => (0, 1), _ => return };
        if s.over {
            return;
        }
        if self.dir.is_none() {
            if d != (-1, 0) {
                (self.dir, self.stepped) = (Some(d), clock());
            }
        } else if self.next.len() < 2 {
            self.next.push(d);
        }
    }
    fn advance(&mut self, s: &mut State, now: f64) {
        while self.dir.is_some() && !s.over && now - self.stepped >= 0.135 {
            self.stepped += 0.135;
            let h = self.ahead();
            self.body.insert(0, h); // it arrives in the square it was moving to, and only then turns
            if h == self.apple {
                s.score += 1;
                let free: Vec<(i64, i64)> = (0..17).flat_map(|c| (0..15).map(move |r| (c, r))).filter(|p| !self.body.contains(p)).collect();
                self.apple = free[s.r.below(free.len() as u32) as usize];
            } else {
                self.body.pop();
            }
            while !self.next.is_empty() {
                let d = self.next.remove(0);
                let now = self.dir.unwrap_or((1, 0));
                if d.0 != -now.0 || d.1 != -now.1 {
                    self.dir = Some(d);
                    break;
                }
            }
            let h = self.ahead();
            s.over = !(0..17).contains(&h.0) || !(0..15).contains(&h.1) || self.body[..self.body.len() - 1].contains(&h);
        }
    }
    fn draw(&self, s: &State, d: &mut Draw, now: f64) {
        let (x0, y0) = (400.0, 200.0);
        if self.retro {
            d.outline((394.0, 194.0, 1000.0, 730.0), "#888888", 4.0);
            d.text(400.0, 170.0, &format!("SCORE {}", s.score), "white", 11.0, false, false);
            for &(c, r) in &self.body {
                let (x, y) = (x0 + c as f64 * 35.0, y0 + r as f64 * 35.0);
                d.fill((x + 1.0, y + 1.0, x + 33.0, y + 33.0), "#2ecc40");
            }
            let (x, y) = (x0 + self.apple.0 as f64 * 35.0, y0 + self.apple.1 as f64 * 35.0);
            d.fill((x + 4.0, y + 4.0, x + 30.0, y + 30.0), "#ff4136");
            if s.over {
                d.text(650.0, 450.0, "GAME OVER", "white", 11.0, false, false);
            }
            return;
        }
        d.fill((370.0, 120.0, 1025.0, 755.0), "#578a34");
        d.fill((370.0, 120.0, 1025.0, 170.0), "#4a752c");
        d.text(420.0, 140.0, &s.score.to_string(), "white", 11.0, false, false);
        for r in 0..15 {
            for c in 0..17 {
                let (x, y) = (x0 + c as f64 * 35.0, y0 + r as f64 * 35.0);
                d.fill((x, y, x + 34.0, y + 34.0), if (r + c) % 2 == 0 { "#aad751" } else { "#a2d149" });
            }
        }
        let (ax, ay) = (x0 + self.apple.0 as f64 * 35.0 + 17.0, y0 + self.apple.1 as f64 * 35.0 + 18.0);
        d.ellipse((ax - 13.0, ay - 12.0, ax + 13.0, ay + 13.0), "#e7471d");
        d.ellipse((ax - 2.0, ay - 17.0, ax + 8.0, ay - 11.0), "#6aaa3a");
        let moving = self.dir.is_some() && !s.over;
        let f = if moving { ((now - self.stepped) / 0.135).min(1.0) } else { 1.0 };
        let mid = |c: (i64, i64)| (x0 + c.0 as f64 * 35.0 + 17.5, y0 + c.1 as f64 * 35.0 + 17.5);
        let go = |a: (f64, f64), b: (f64, f64), k: f64| (a.0 + (b.0 - a.0) * k, a.1 + (b.1 - a.1) * k);
        let n = self.body.len();
        let mut pts = vec![go(mid(self.body[0]), mid(self.ahead()), if moving { f } else { 0.0 })];
        pts.extend(self.body[..n - 1].iter().map(|c| mid(*c)));
        pts.push(go(mid(self.body[n - 1]), mid(self.body[n - 2]), if self.dir.is_some() { f } else { 0.0 }));
        d.line(&pts, "#4674e9", 28.0);
        for p in &pts {
            d.ellipse((p.0 - 14.0, p.1 - 14.0, p.0 + 14.0, p.1 + 14.0), "#4674e9");
        }
        let (dx, dy) = self.dir.map_or((1.0, 0.0), |d| (d.0 as f64, d.1 as f64));
        let near = (self.apple.0 - self.body[0].0).abs() + (self.apple.1 - self.body[0].1).abs() < 3;
        let wide = if near { 21.0 } else { 16.0 };
        let (hx, hy) = (pts[0].0 + dx * 7.0, pts[0].1 + dy * 7.0);
        d.ellipse((hx - wide, hy - wide, hx + wide, hy + wide), "#4674e9"); // the real one has a big head and opens its mouth near food, which spills into the squares beside it
        for side in [-1.0, 1.0] {
            let (ex, ey) = (pts[0].0 - dy * 9.0 * side, pts[0].1 - dx * 9.0 * side);
            d.ellipse((ex - 6.0, ey - 6.0, ex + 6.0, ey + 6.0), "white");
            d.ellipse((ex - 3.0 + dx * 2.0, ey - 3.0 + dy * 2.0, ex + 3.0 + dx * 2.0, ey + 3.0 + dy * 2.0), "#1c3a8a");
        }
        if s.over {
            d.fill((560.0, 300.0, 840.0, 600.0), "#4dc1f9");
            d.text(660.0, 520.0, "Play again", "white", 11.0, false, false);
        }
    }
}

/// A paddle that has to be under each falling ball. Arrow keys, held down.
struct Catch {
    x: f64,
    bx: f64,
    by: f64,
    vx: f64,
    last: f64,
}
impl Catch {
    fn fresh(&mut self, s: &mut State) {
        self.bx = s.r.uniform(330.0, 950.0);
        self.by = 120.0;
        self.vx = s.r.uniform(-220.0, 220.0);
    }
}
impl Rules for Catch {
    fn advance(&mut self, s: &mut State, now: f64) {
        let dt = step(&mut self.last, now);
        if s.over {
            return;
        }
        self.x = (self.x + (s.held("right", "d") - s.held("left", "a")) * 900.0 * dt).clamp(355.0, 925.0);
        self.by += 520.0 * dt;
        self.bx += self.vx * dt;
        if !(316.0 < self.bx && self.bx < 964.0) {
            self.vx = -self.vx;
            self.bx = self.bx.clamp(316.0, 964.0);
        }
        if self.by > 750.0 {
            if (self.bx - self.x).abs() < 68.0 {
                s.score += 1;
                self.fresh(s);
            } else {
                s.over = true;
            }
        }
    }
    fn draw(&self, s: &State, d: &mut Draw, _: f64) {
        d.fill((300.0, 100.0, 980.0, 800.0), "#20242c");
        d.outline((300.0, 100.0, 980.0, 800.0), "#eeeeee", 1.0);
        d.ellipse((self.bx - 14.0, self.by - 14.0, self.bx + 14.0, self.by + 14.0), "#f4d03f");
        d.fill((self.x - 55.0, 762.0, self.x + 55.0, 778.0), "#3fa9f5");
        d.text(320.0, 110.0, &format!("Caught {}", s.score), "white", 11.0, false, false);
        if s.over {
            d.text(600.0, 400.0, "GAME OVER", "white", 11.0, false, false);
        }
    }
}

/// Each target is there for 0.45 s.
struct Targets {
    at: Option<(f64, f64)>,
    due: f64,
    since: f64,
    missed: u32,
}
impl Rules for Targets {
    fn advance(&mut self, s: &mut State, now: f64) {
        if self.at.is_some() && now - self.since > 0.45 {
            self.at = None;
            self.missed += 1;
            self.due = now + 0.25;
            s.over = self.missed >= 5;
        }
        if self.at.is_none() && now >= self.due && !s.over {
            self.at = Some((s.r.randint(290, 990) as f64, s.r.randint(150, 750) as f64));
            self.since = now;
        }
    }
    fn tap(&mut self, s: &mut State, x: f64, y: f64, now: f64) {
        if self.at.is_some_and(|at| (x - at.0).powi(2) + (y - at.1).powi(2) < 28.0 * 28.0) {
            s.score += 1;
            self.at = None;
            self.due = now + 0.25;
        }
    }
    fn draw(&self, s: &State, d: &mut Draw, _: f64) {
        d.fill((240.0, 100.0, 1040.0, 800.0), "#f5f5f5");
        d.text(260.0, 110.0, &format!("Hits {}  Missed {}", s.score, self.missed), "#333333", 11.0, false, false);
        if let Some((x, y)) = self.at {
            for (r, c) in [(28.0, "#d92b2b"), (14.0, "white"), (6.0, "#d92b2b")] {
                d.ellipse((x - r, y - r, x + r, y + r), c);
            }
        }
    }
}

struct Pipe {
    x: f64,
    y: f64,
    passed: bool,
}
/// A bird that falls, and gaps to fly through. Space flaps.
struct Flap {
    y: f64,
    v: f64,
    go: bool,
    last: f64,
    pipes: Vec<Pipe>,
}
impl Rules for Flap {
    fn hit(&mut self, s: &mut State, k: &str) {
        if k == "space" && !s.over {
            (self.go, self.v) = (true, -420.0);
        }
    }
    fn advance(&mut self, s: &mut State, now: f64) {
        let dt = step(&mut self.last, now);
        if !self.go || s.over {
            return;
        }
        self.v += 1300.0 * dt;
        self.y += self.v * dt;
        for p in &mut self.pipes {
            p.x -= 190.0 * dt;
            if p.x < 460.0 && !p.passed {
                p.passed = true;
                s.score += 1;
            }
            if (p.x - 500.0).abs() < 46.0 && (self.y - p.y).abs() > 79.0 {
                s.over = true;
            }
        }
        if self.pipes[0].x < 300.0 {
            self.pipes.remove(0);
            let x = self.pipes.last().map_or(1000.0, |p| p.x + 270.0);
            self.pipes.push(Pipe { x, y: s.r.randint(280, 600) as f64, passed: false });
        }
        if !(110.0 < self.y && self.y < 760.0) {
            s.over = true;
        }
    }
    fn draw(&self, s: &State, d: &mut Draw, _: f64) {
        d.fill((340.0, 100.0, 940.0, 800.0), "#70c5ce");
        for p in &self.pipes {
            let (a, b) = ((p.x - 30.0).max(340.0), (p.x + 30.0).min(940.0));
            if a < b {
                for part in [(a, 100.0, b, p.y - 95.0), (a, p.y + 95.0, b, 770.0)] {
                    d.fill(part, "#5fb336");
                    d.outline(part, "#33521f", 1.0);
                }
            }
        }
        d.fill((340.0, 770.0, 940.0, 800.0), "#ded895");
        d.ellipse((483.0, self.y - 15.0, 517.0, self.y + 15.0), "#553333");
        d.ellipse((484.0, self.y - 14.0, 516.0, self.y + 14.0), "#f7d51d");
        d.fill((510.0, self.y - 2.0, 522.0, self.y + 6.0), "#f28c28");
        d.text(630.0, 120.0, &s.score.to_string(), "white", 11.0, false, false);
        if s.over {
            d.text(600.0, 400.0, "Game over. Press R", "black", 11.0, false, false);
        }
    }
}

struct Block {
    x: f64,
    w: f64,
    passed: bool,
}
/// A black and white runner that jumps over blocks and speeds up. Space or up jumps.
struct Runner {
    h: f64,
    v: f64,
    go: bool,
    speed: f64,
    last: f64,
    blocks: Vec<Block>,
}
impl Rules for Runner {
    fn hit(&mut self, s: &mut State, k: &str) {
        if (k == "space" || k == "up") && !s.over {
            if !self.go {
                self.go = true;
            } else if self.h == 0.0 {
                self.v = 700.0;
            }
        }
    }
    fn advance(&mut self, s: &mut State, now: f64) {
        let dt = step(&mut self.last, now);
        if !self.go || s.over {
            return;
        }
        self.speed += 12.0 * dt;
        self.h += self.v * dt;
        self.v -= 2300.0 * dt;
        if self.h <= 0.0 {
            (self.h, self.v) = (0.0, 0.0);
        }
        for b in &mut self.blocks {
            b.x -= self.speed * dt;
            if b.x + b.w < 360.0 && !b.passed {
                b.passed = true;
                s.score += 1;
            }
            if b.x < 396.0 && b.x + b.w > 364.0 && self.h < 40.0 {
                s.over = true;
            }
        }
        if self.blocks[0].x < 250.0 {
            self.blocks.remove(0);
            let x = self.blocks.last().map_or(1000.0, |b| b.x) + 460.0 + s.r.randint(0, 160) as f64;
            self.blocks.push(Block { x, w: [24.0, 40.0][s.r.below(2) as usize], passed: false });
        }
    }
    fn draw(&self, s: &State, d: &mut Draw, _: f64) {
        d.fill((300.0, 300.0, 980.0, 620.0), "#f7f7f7");
        d.fill((300.0, 560.0, 980.0, 561.0), "#535353");
        d.fill((362.0, 516.0 - self.h, 398.0, 560.0 - self.h), "#535353");
        d.text(900.0, 320.0, &format!("{:05}", s.score), "#535353", 11.0, false, false);
        for b in &self.blocks {
            let (a, z) = (b.x.max(300.0), (b.x + b.w).min(980.0));
            if a < z {
                d.fill((a, 520.0, z, 560.0), "#535353");
            }
        }
        if !self.go {
            d.text(560.0, 400.0, "Press space to start", "#535353", 11.0, false, false);
        }
        if s.over {
            d.text(580.0, 400.0, "G A M E  O V E R", "#535353", 11.0, false, false);
        }
    }
}

/// A reaction test: red for a while, then green. Five times.
struct Green {
    state: &'static str,
    times: Vec<f64>,
    due: f64,
    since: f64,
}
impl Rules for Green {
    fn advance(&mut self, s: &mut State, now: f64) {
        if self.state == "wait" && now >= self.due {
            (self.state, self.since) = ("go", now);
        }
        if self.state == "go" && now - self.since > 0.4 {
            s.over = true;
        }
        if self.state == "shown" && now - self.since > 0.8 {
            (self.state, self.due) = ("wait", now + s.r.uniform(1.0, 2.5));
        }
    }
    fn tap(&mut self, s: &mut State, x: f64, y: f64, now: f64) {
        if s.over || !(200.0 < x && x < 1080.0 && 150.0 < y && y < 750.0) {
            return;
        }
        if self.state == "go" {
            self.times.push(now - self.since);
            s.score += 1;
            (self.state, self.since) = ("shown", now);
        } else if self.state == "wait" {
            s.over = true;
        }
    }
    fn draw(&self, s: &State, d: &mut Draw, _: f64) {
        d.fill((200.0, 150.0, 1080.0, 750.0), match self.state { "wait" => "#ce2636", "go" => "#4bdb6a", _ => "#2b87d1" });
        let text = if s.over { "Too soon or too slow".into() } else { match self.state { "wait" => "Wait for green".into(), "go" => "Click!".into(), _ => format!("{:.0} ms", self.times.last().map_or(0.0, |t| t * 1000.0)) } };
        d.text(560.0, 430.0, &text, "white", 11.0, false, false);
    }
}

/// Rocks fall in five lanes, a car at the bottom moves one lane for each press of an arrow.
struct Dodge {
    lane: i64,
    rocks: Vec<(i64, f64)>,
    last: f64,
    due: f64,
}
impl Rules for Dodge {
    fn hit(&mut self, _: &mut State, k: &str) {
        self.lane = (self.lane + match k { "left" | "a" => -1, "right" | "d" => 1, _ => 0 }).clamp(0, 4);
    }
    fn advance(&mut self, s: &mut State, now: f64) {
        let dt = step(&mut self.last, now);
        if s.over {
            return;
        }
        if now > self.due {
            let lane = if s.r.random() < 0.6 { self.lane } else { s.r.randint(0, 4) };
            self.rocks.push((lane, 80.0));
            self.due = now + 0.55;
        }
        for k in &mut self.rocks {
            k.1 += 430.0 * dt;
            s.over |= k.0 == self.lane && 690.0 < k.1 + 24.0 && k.1 - 24.0 < 770.0;
        }
        s.score += self.rocks.iter().filter(|k| k.1 > 800.0).count() as u32;
        self.rocks.retain(|k| k.1 <= 800.0);
    }
    fn draw(&self, s: &State, d: &mut Draw, _: f64) {
        d.fill((440.0, 100.0, 840.0, 800.0), "#2d2d35");
        for i in 1..5 {
            let x = 440.0 + 80.0 * i as f64;
            d.fill((x, 100.0, x, 800.0), "#666666");
        }
        for &(l, y) in &self.rocks {
            let x = 80.0 * l as f64;
            d.ellipse((456.0 + x, y - 24.0, 504.0 + x, y + 24.0), "#c77b3b");
        }
        let x = 80.0 * self.lane as f64;
        d.fill((460.0 + x, 695.0, 500.0 + x, 765.0), "#e23b3b");
        d.text(450.0, 110.0, &format!("Score {}", s.score), "white", 11.0, false, false);
        if s.over {
            d.text(600.0, 400.0, "CRASHED", "white", 11.0, false, false);
        }
    }
}

/// A paddle at the right, w and s, the ball gets faster.
struct Pong {
    y: f64,
    b: [f64; 2],
    v: [f64; 2],
    last: f64,
}
impl Rules for Pong {
    fn advance(&mut self, s: &mut State, now: f64) {
        let dt = step(&mut self.last, now);
        if s.over {
            return;
        }
        let way = f64::from(u8::from(s.down.contains("s"))) - f64::from(u8::from(s.down.contains("w")));
        self.y = (self.y + way * 620.0 * dt).clamp(200.0, 700.0);
        for i in 0..2 {
            self.b[i] += self.v[i] * dt;
        }
        if !(162.0 < self.b[1] && self.b[1] < 738.0) {
            self.v[1] = -self.v[1];
            self.b[1] = self.b[1].clamp(162.0, 738.0);
        }
        if self.b[0] < 272.0 {
            self.v[0] = self.v[0].abs();
            self.b[0] = 272.0;
        }
        if self.v[0] > 0.0 && self.b[0] > 988.0 {
            if (self.b[1] - self.y).abs() < 62.0 {
                s.score += 1;
                self.v = [-self.v[0] * 1.06, s.r.uniform(-420.0, 420.0)];
            } else {
                s.over = true;
            }
        }
    }
    fn draw(&self, s: &State, d: &mut Draw, _: f64) {
        d.fill((240.0, 150.0, 1040.0, 750.0), "black");
        d.fill((639.0, 150.0, 641.0, 750.0), "#444444");
        d.fill((246.0, self.b[1] - 50.0, 260.0, self.b[1] + 50.0), "white");
        d.fill((1000.0, self.y - 50.0, 1014.0, self.y + 50.0), "white");
        let [x, y] = self.b;
        d.fill((x - 11.0, y - 11.0, x + 11.0, y + 11.0), "white");
        d.text(660.0, 160.0, &s.score.to_string(), "white", 11.0, false, false);
        if s.over {
            d.text(600.0, 430.0, "YOU LOSE", "white", 11.0, false, false);
        }
    }
}

struct Tile {
    c: i64,
    y: f64,
    hit: bool,
}
/// Black tiles slide down four columns, each has to be clicked before it leaves.
struct Tiles {
    tiles: Vec<Tile>,
    last: f64,
    speed: f64,
}
impl Rules for Tiles {
    fn advance(&mut self, s: &mut State, now: f64) {
        let dt = step(&mut self.last, now);
        if s.over {
            return;
        }
        self.speed += 4.0 * dt;
        for k in &mut self.tiles {
            k.y += self.speed * dt;
            s.over |= k.y > 800.0 && !k.hit;
        }
        self.tiles.retain(|k| k.y <= 800.0);
        while self.tiles.len() < 6 {
            let c = s.r.randint(0, 3);
            let top = self.tiles.iter().map(|k| k.y).fold(f64::INFINITY, f64::min);
            self.tiles.push(Tile { c, y: top - 175.0, hit: false });
        }
    }
    fn tap(&mut self, s: &mut State, x: f64, y: f64, _: f64) {
        if s.over || !((440.0..840.0).contains(&x) && (100.0..800.0).contains(&y)) {
            return;
        }
        let column = ((x - 440.0) / 100.0).floor() as i64;
        match self.tiles.iter_mut().find(|k| k.c == column && k.y <= y && y < k.y + 175.0) {
            Some(k) if !k.hit => {
                k.hit = true;
                s.score += 1;
            }
            Some(_) => {}
            None => s.over = true,
        }
    }
    fn draw(&self, s: &State, d: &mut Draw, _: f64) {
        d.fill((440.0, 100.0, 840.0, 800.0), "white");
        for k in &self.tiles {
            let (a, b) = (k.y.max(100.0), (k.y + 174.0).min(800.0));
            if a < b {
                let x = 440.0 + 100.0 * k.c as f64;
                d.fill((x, a, x + 99.0, b), if k.hit { "#c9c9c9" } else { "#111111" });
            }
        }
        for i in 0..5 {
            let x = 440.0 + 100.0 * i as f64;
            d.fill((x, 100.0, x, 800.0), "#999999");
        }
        d.text(640.0, 80.0, &s.score.to_string(), "#ee3333", 11.0, false, false);
        if s.over {
            d.text(610.0, 430.0, "GAME OVER", "#ee3333", 11.0, false, false);
        }
    }
}
