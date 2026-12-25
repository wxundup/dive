//! What is in Dive's window without the window: plays messages, mouse and keys at a made-up time and draws what would be in it into a picture.
//! For the tests, and for looking at it (examples/shots.rs).
use crate::app::{App, Frame, Held, Key};
use crate::boxes::Node;
use crate::paint::{Paint, Rect, Shot};
use dive_types::Value;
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
        app.set_open(true);
        app.activate(true);
        app.calls.clear();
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
                let Frame { damage, next, .. } = self.app.frame(self.now);
                self.drawn += !damage.empty() as usize;
                self.next = next;
            }
            self.now = (self.now + FRAME).min(end);
        }
        self.next = self.app.frame(self.now).next;
    }
    pub fn picture(&self, scale: f32) -> Shot {
        let (w, h) = self.app.inner;
        self.app.p.picture((w * scale) as u32, (h * scale) as u32, scale, |c| self.app.draw(c)).expect("a picture")
    }
    pub fn nodes<T>(&self, mut see: impl FnMut(&Node, Rect) -> Option<T>) -> Vec<T> {
        let mut out = vec![];
        if let Some(n) = &self.app.root {
            n.walk(Rect::new(-1e6, -1e6, 2e6, 2e6), &mut |n, clip| out.extend(see(n, clip)));
        }
        out
    }
    /// Where the first thing with this name that can be clicked is.
    pub fn named(&self, name: &str) -> Option<Rect> {
        self.nodes(|n, _| (n.run.is_some() && n.name.starts_with(name)).then_some(n.r)).into_iter().next()
    }
    /// Does what a click on it does, without the mouse going there.
    pub fn press(&mut self, name: &str) -> bool {
        let all = self.nodes(|n, _| (n.run.is_some() && n.name.starts_with(name)).then_some((n.name != name, n.id)));
        let id = all.into_iter().min_by_key(|a| a.0).map(|a| a.1);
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
}
