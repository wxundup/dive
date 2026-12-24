//! Dive without a window: plays messages, mouse and keys at a made-up time and draws what would be on the screen into a picture.
//! For the tests, and for looking at it (examples/shots.rs).
use crate::app::{App, Frame, Held, Key};
use crate::boxes::{Kind, Node};
use crate::chart::Mark;
use crate::paint::{Paint, Rect, Shot};
use dive_types::{Value, json};
use std::rc::Rc;

pub struct Stage {
    pub app: App,
    pub now: f64,
    /// frames that drew something, and all that were asked for
    pub drawn: usize,
    next: f64,
}
/// Milliseconds between two pictures of a screen with 120 a second.
const FRAME: f64 = 1000.0 / 120.0;
impl Stage {
    pub fn new(soft: bool, inner: (f32, f32), epoch: f64) -> Stage {
        let p = Paint::new(soft).expect("Direct2D");
        let mut app = App::new(p, inner, 0.0, epoch, false);
        app.pip.seed(7);
        Stage { app, now: 0.0, drawn: 0, next: 0.0 }
    }
    pub fn paint(&self) -> Rc<Paint> {
        self.app.p.clone()
    }
    pub fn send(&mut self, m: Value) {
        self.app.now = self.now;
        self.app.message(&m);
        self.next = self.now;
    }
    /// Lets time pass.
    pub fn go(&mut self, ms: f64) {
        let end = self.now + ms;
        while self.now < end {
            if self.next <= self.now {
                let Frame { damage, next } = self.app.frame(self.now);
                self.drawn += !damage.empty() as usize;
                self.next = next;
            }
            self.now = (self.now + FRAME).min(end);
        }
        self.next = self.app.frame(self.now).next;
    }
    pub fn picture(&self, high: f32, scale: f32) -> Shot {
        let (w, h) = (self.app.inner.0, if high > 0.0 { high } else { self.app.inner.1 });
        self.app.p.picture((w * scale) as u32, (h * scale) as u32, scale, |c| self.app.draw(c)).expect("a picture")
    }
    pub fn nodes<T>(&self, mut see: impl FnMut(&Node, Rect) -> Option<T>) -> Vec<T> {
        let mut out = vec![];
        if let Some(v) = self.app.views.last() {
            v.node.walk(Rect::new(-1e6, -1e6, 2e6, 2e6), &mut |n, clip| out.extend(see(n, clip)));
        }
        out
    }
    /// Where the first thing with this name that can be clicked is.
    pub fn named(&self, name: &str) -> Option<Rect> {
        self.nodes(|n, _| (n.run.is_some() && n.name.starts_with(name)).then_some(n.r)).into_iter().next()
    }
    /// Does what a click on it does, without the mouse going there.
    pub fn press(&mut self, name: &str) -> bool {
        let id = self.nodes(|n, _| (n.run.is_some() && n.name.starts_with(name)).then_some(n.id)).into_iter().next();
        if let Some(id) = id {
            self.app.press_on(id);
            self.next = self.now;
        }
        id.is_some()
    }
    /// The mouse goes there.
    pub fn mouse(&mut self, x: f32, y: f32) {
        (self.next, self.app.now) = (self.now, self.now);
        self.app.mouse_moved(x, y);
    }
    pub fn click(&mut self, x: f32, y: f32) {
        self.app.now = self.now;
        self.app.mouse_down(x, y, 1, Held::default());
        self.next = self.now;
        self.go(30.0);
        self.app.mouse_up(x, y);
        self.next = self.now;
    }
    pub fn key(&mut self, key: Key, held: Held) -> bool {
        self.next = self.now;
        self.app.key_down(key, held)
    }
    /// Everything that was called since the last time.
    pub fn calls(&mut self) -> Vec<(&'static str, Value)> {
        std::mem::take(&mut self.app.calls)
    }
    /// Where every line of text is: left, top of the letters, width, height of the letters.
    pub fn dump(&self) -> Value {
        let p = &self.app.p;
        let mut out = vec![];
        let r = |v: f32| (v as f64 * 100.0).round() / 100.0;
        for v in self.nodes(|n, _| Some(match &n.kind {
            Kind::Text { text, t, laid: Some(l), right, .. } if n.alpha > 0.0 => {
                let (up, down) = p.reach(t.face, t.size);
                let x = if *right { n.r.right() - n.pad[1] - l.w } else { n.r.x + n.pad[3] };
                let y = n.r.y + n.pad[0] + l.base - up - n.scroll.unwrap_or(0.0);
                let rows: Vec<Value> = l.lines.iter().enumerate().map(|(i, line)| json!([r(x), r(y + i as f32 * l.line), r(line.w), up + down])).collect();
                vec![json!({"t": text, "r": rows, "f": format!("{:?} {}px", t.face, t.size), "dots": l.clipped})]
            }
            Kind::Words { all, at, .. } => at.iter().map(|&(i, x, y)| {
                let l = &all[i].t;
                let (up, down) = p.reach(crate::paint::Face::Strong, 15.0);
                json!({"t": l.part(0, usize::MAX), "r": [[r(n.r.x + x), r(n.r.y + y + l.base - up), r(l.w), up + down]], "f": "Strong 15px"})
            }).collect(),
            Kind::Picture(s, play) => s.shown(play).filter_map(|m| {
                let Mark::Words { text, rows, k, .. } = m else { return None };
                let all: Vec<Value> = rows.iter().flat_map(|(l, x, y)| {
                    let up = l.base - l.tall.0;
                    l.lines.iter().enumerate().map(move |(i, line)| json!([r(n.r.x + x), r(n.r.y + y + (up + i as f32 * l.line) * k), r(line.w * k), r((l.tall.0 + l.tall.1) * k)]))
                }).collect();
                Some(json!({"t": text, "r": all, "f": "picture", "dots": rows.iter().any(|l| l.0.clipped)}))
            }).collect(),
            _ => vec![],
        })) {
            out.extend(v);
        }
        let b = self.app.body();
        json!({"w": self.app.inner.0, "h": self.app.inner.1, "body": [r(b.x), r(b.y), r(b.w), r(b.h)], "out": out})
    }
}
