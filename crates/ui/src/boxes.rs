//! Boxes that lay themselves out, in the few ways Dive needs: under each other, beside each other, folded, scrolled.
//! A view is built from them anew whenever something changed, then measured, placed, drawn, and asked what is under the mouse.
use crate::app::App;
use crate::paint::{Canvas, Color, Laid, Matrix3x2, Paint, Rect, Type, Wrap};
use accesskit::Role;
use std::rc::Rc;

pub type Id = u64;
/// A name for a box that stays the same from one build to the next.
pub fn id(name: &str) -> Id {
    name.bytes().fold(0xcbf29ce484222325, |h, b| (h ^ b as u64).wrapping_mul(0x100000001b3)) | 1
}
pub type Run = Rc<dyn Fn(&mut App)>;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Align {
    Start,
    Center,
    Stretch,
}
pub enum Kind {
    Column,
    Row,
    Text { text: String, t: Type, wrap: Wrap, color: Color, right: bool, laid: Option<Rc<Laid>>, line_below: bool },
    Icon { name: &'static str, size: f32, color: Color, turn: f32 },
    Draw(Rc<dyn Fn(&Canvas, Rect)>),
}
/// What a box is for the mouse, the keyboard and a screen reader.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Use {
    /// only known to be there, so that it can light up under the mouse
    #[default]
    Area,
    Button,
    Field,
    /// a text that can be selected
    Words,
    /// a script that is read, and moved with the keys
    Reading,
}
pub struct Node {
    pub kind: Kind,
    pub kids: Vec<Node>,
    pub w: Option<f32>,
    pub h: Option<f32>,
    pub min_w: f32,
    pub min_h: f32,
    pub max_w: f32,
    pub max_h: f32,
    /// takes this share of the room that is left, starting from its own width, or from nothing with flat
    pub grow: f32,
    pub flat: bool,
    pub shrink: bool,
    /// top, right, bottom, left
    pub pad: [f32; 4],
    pub margin: [f32; 4],
    pub gap: f32,
    pub align: Align,
    pub middle: bool,
    pub fill: Color,
    pub radius: f32,
    /// the line around it, and how wide that is
    pub line: Option<(Color, f32)>,
    /// how much of its height shows, 0 to 1
    pub fold: Option<f32>,
    pub clip: bool,
    /// can be scrolled, and by how much it is
    pub scroll: Option<f32>,
    pub alpha: f32,
    pub dy: f32,
    pub size: f32,
    pub id: Id,
    pub kind_of: Use,
    pub run: Option<Run>,
    pub role: Role,
    pub name: String,
    pub hint: String,
    /// what is written in it, for a screen reader
    pub value: Option<String>,
    pub checked: Option<bool>,
    pub expanded: Option<bool>,
    pub off: bool,
    /// not there for mouse and keyboard, because it is on its way out
    pub inert: bool,
    /// a list may end after this
    pub stop: bool,
    /// lies over the others and takes no room
    pub over: bool,
    /// has no say in how wide the box around it gets
    pub narrow: bool,
    /// What is selected of its words (UTF-16), and the color of that.
    pub mark: Option<(usize, usize, Color)>,
    /// moves by itself, all the time
    pub alive: bool,
    /// Shows that the keyboard is here: the color of the ring.
    pub focus: Option<Color>,
    // what the layout found
    pub r: Rect,
    /// height with nothing folded or scrolled away
    pub full: f32,
}
#[derive(Clone, Copy)]
enum Room {
    /// exactly this wide
    Exact(f32),
    /// as wide as it needs, at most this
    Most(f32),
}
impl Node {
    pub fn new(kind: Kind) -> Node {
        Node {
            kind, kids: vec![], w: None, h: None, min_w: 0.0, min_h: 0.0, max_w: f32::INFINITY, max_h: f32::INFINITY, grow: 0.0, flat: false, shrink: false, pad: [0.0; 4], margin: [0.0; 4], gap: 0.0,
            align: Align::Center, middle: false, fill: Color::NONE, radius: 0.0, line: None, fold: None, clip: false, scroll: None, alpha: 1.0, dy: 0.0, size: 1.0, id: 0, kind_of: Use::Area, run: None, role: Role::GenericContainer,
            name: String::new(), hint: String::new(), value: None, checked: None, expanded: None, off: false, inert: false, stop: false, over: false, narrow: false, mark: None, alive: false, focus: None, r: Rect::default(), full: 0.0,
        }
    }
    pub fn column(kids: Vec<Node>) -> Node {
        Node { kids, ..Node::new(Kind::Column) }
    }
    pub fn row(kids: Vec<Node>) -> Node {
        Node { kids, ..Node::new(Kind::Row) }
    }
    pub fn text(text: impl Into<String>, t: Type, wrap: Wrap, color: Color) -> Node {
        Node { shrink: true, ..Node::new(Kind::Text { text: text.into(), t, wrap, color, right: false, laid: None, line_below: false }) }
    }
    pub fn icon(name: &'static str, size: f32, color: Color) -> Node {
        Node { w: Some(size), h: Some(size), ..Node::new(Kind::Icon { name, size, color, turn: 0.0 }) }
    }
    pub fn draw(w: f32, h: f32, f: impl Fn(&Canvas, Rect) + 'static) -> Node {
        Node { w: Some(w), h: Some(h), ..Node::new(Kind::Draw(Rc::new(f))) }
    }
    pub fn pad(mut self, t: f32, r: f32, b: f32, l: f32) -> Node {
        self.pad = [t, r, b, l];
        self
    }
    pub fn margin(mut self, t: f32, r: f32, b: f32, l: f32) -> Node {
        self.margin = [t, r, b, l];
        self
    }
    pub fn wide(mut self, w: f32) -> Node {
        self.w = Some(w);
        self
    }
    pub fn high(mut self, h: f32) -> Node {
        self.h = Some(h);
        self
    }
    pub fn at_least(mut self, h: f32) -> Node {
        self.min_h = h;
        self
    }
    pub fn gap(mut self, g: f32) -> Node {
        self.gap = g;
        self
    }
    /// Takes the room that is left, whatever is in it: flex 1.
    pub fn rest(mut self) -> Node {
        (self.grow, self.flat, self.shrink) = (1.0, true, true);
        self
    }
    /// Takes the room that is left, but is never narrower than what is in it.
    pub fn rest_whole(mut self) -> Node {
        (self.grow, self.flat, self.shrink) = (1.0, false, false);
        self
    }
    pub fn top(mut self) -> Node {
        self.align = Align::Start;
        self
    }
    pub fn middle(mut self) -> Node {
        self.middle = true;
        self
    }
    pub fn right(mut self) -> Node {
        if let Kind::Text { right, .. } = &mut self.kind {
            *right = true;
        }
        self
    }
    pub fn fill(mut self, c: Color, radius: f32) -> Node {
        (self.fill, self.radius) = (c, radius);
        self
    }
    pub fn line(mut self, c: Color, wide: f32) -> Node {
        self.line = Some((c, wide));
        self
    }
    pub fn named(mut self, id: Id, role: Role, name: impl Into<String>) -> Node {
        (self.id, self.role, self.name) = (id, role, name.into());
        self
    }
    pub fn alpha(mut self, a: f32) -> Node {
        self.alpha = a;
        self
    }
    fn is_row(&self) -> bool {
        matches!(self.kind, Kind::Row)
    }

    /// Measures and places it: top left corner at x, y, as wide as it needs or exactly this wide.
    pub fn lay_out(&mut self, p: &Paint, x: f32, y: f32, w: Option<f32>) {
        self.measure(p, w.map_or(Room::Most(f32::INFINITY), Room::Exact));
        self.place(x, y);
    }
    fn measure(&mut self, p: &Paint, room: Room) {
        let (across, down) = (self.pad[1] + self.pad[3], self.pad[0] + self.pad[2]);
        let room = match (self.w, room) {
            (Some(w), _) => Room::Exact(w),
            (_, Room::Exact(w)) => Room::Exact(w.min(self.max_w).max(self.min_w)),
            (_, Room::Most(w)) => Room::Most(w.min(self.max_w)),
        };
        let inner = match room {
            Room::Exact(w) => Room::Exact((w - across).max(0.0)),
            Room::Most(w) => Room::Most((w - across).max(0.0)),
        };
        let (w, h) = self.content(p, inner);
        let (mut w, h) = (w, h + down);
        self.full = h;
        self.r.h = h;
        if h > self.max_h && self.scroll.is_some() {
            // the column at the side takes 6 of the width
            let less = match inner {
                Room::Exact(w) => Room::Exact(w - 6.0),
                Room::Most(w) => Room::Most(w - 6.0),
            };
            let (narrow, high) = self.content(p, less);
            (w, self.full) = (narrow + 6.0, high + down);
        }
        if let Room::Most(_) = room {
            if w + across < self.min_w {
                return self.measure(p, Room::Exact(self.min_w));
            }
        }
        self.r.w = match room {
            Room::Exact(w) => w,
            Room::Most(_) => w + across,
        };
        self.r.h = self.h.unwrap_or(self.full.min(self.max_h)).max(self.min_h);
        if let Some(f) = self.fold {
            self.r.h = self.full * f;
        }
    }
    /// Size of what is in it.
    fn content(&mut self, p: &Paint, room: Room) -> (f32, f32) {
        let most = match room {
            Room::Exact(w) | Room::Most(w) => w,
        };
        match &mut self.kind {
            Kind::Column => {
                let mut wide: f32 = 0.0;
                for k in &mut self.kids {
                    let side = k.margin[1] + k.margin[3];
                    k.measure(p, match room {
                        Room::Exact(w) => Room::Exact(w - side),
                        Room::Most(w) => Room::Most(w - side),
                    });
                    if !k.over && !k.narrow {
                        wide = wide.max(k.r.w + side);
                    }
                }
                if matches!(room, Room::Most(_)) {
                    for k in &mut self.kids {
                        let w = wide - k.margin[1] - k.margin[3];
                        if k.r.w != w && k.w.is_none() && !k.over {
                            k.measure(p, Room::Exact(w));
                        }
                    }
                }
                let gaps = self.gap * self.kids.len().saturating_sub(1) as f32;
                (wide, self.kids.iter().filter(|k| !k.over).map(|k| k.r.h + k.margin[0] + k.margin[2]).sum::<f32>() + gaps)
            }
            Kind::Row => {
                let gaps = self.gap * self.kids.len().saturating_sub(1) as f32;
                let mut base: Vec<f32> = vec![];
                for k in &mut self.kids {
                    k.measure(p, Room::Most(f32::INFINITY));
                    base.push(k.r.w);
                }
                let sides = self.kids.iter().map(|k| k.margin[1] + k.margin[3]).sum::<f32>() + gaps;
                let whole = base.iter().sum::<f32>() + sides;
                let (exact, target) = match room {
                    Room::Exact(w) => (true, w),
                    Room::Most(w) => (whole > w, w.min(whole)),
                };
                if exact {
                    for (b, k) in base.iter_mut().zip(&self.kids) {
                        if k.flat {
                            *b = 0.0;
                        }
                    }
                    let left = target - sides - base.iter().sum::<f32>();
                    let grow: f32 = self.kids.iter().map(|k| k.grow).sum();
                    if left > 0.0 && grow > 0.0 {
                        for (b, k) in base.iter_mut().zip(&self.kids) {
                            *b += left * k.grow / grow;
                        }
                    } else if left < 0.0 {
                        let give: f32 = base.iter().zip(&self.kids).filter(|(_, k)| k.shrink).map(|(b, _)| *b).sum();
                        for (b, k) in base.iter_mut().zip(&self.kids) {
                            if k.shrink && give > 0.0 {
                                *b = (*b + left * *b / give).max(k.min_w);
                            }
                        }
                    }
                    for (b, k) in base.iter().zip(&mut self.kids) {
                        if (k.r.w - b).abs() > 0.001 {
                            k.measure(p, Room::Exact(*b));
                        }
                    }
                }
                (target, self.kids.iter().map(|k| k.r.h + k.margin[0] + k.margin[2]).fold(0.0, f32::max))
            }
            Kind::Text { text, t, wrap, laid, .. } => {
                let l = p.text(text, *t, most, *wrap);
                let w = if (l.lines.len() > 1 || l.clipped) && most.is_finite() { most } else { l.w.min(most) };
                let h = l.h;
                *laid = Some(l);
                (w, h)
            }
            Kind::Icon { size, .. } => (*size, *size),
            Kind::Draw(_) => (0.0, 0.0),
        }
    }
    fn place(&mut self, x: f32, y: f32) {
        (self.r.x, self.r.y) = (x, y);
        let (left, top) = (x + self.pad[3], y + self.pad[0]);
        let (w, h) = (self.r.w - self.pad[1] - self.pad[3], self.r.h - self.pad[0] - self.pad[2]);
        let (gap, align, down) = (self.gap, self.align, self.scroll.map_or(0.0, |s| s.clamp(0.0, (self.full - self.r.h).max(0.0))));
        if self.is_row() {
            let used = self.kids.iter().map(|k| k.r.w + k.margin[1] + k.margin[3]).sum::<f32>() + gap * self.kids.len().saturating_sub(1) as f32;
            let mut at = left + if self.middle { (w - used) / 2.0 } else { 0.0 };
            for k in &mut self.kids {
                let room = h - k.margin[0] - k.margin[2];
                if align == Align::Stretch {
                    k.r.h = room;
                }
                let dy = if align == Align::Center { (room - k.r.h) / 2.0 } else { 0.0 };
                k.place(at + k.margin[3], top + k.margin[0] + dy);
                at += k.r.w + k.margin[1] + k.margin[3] + gap;
            }
        } else {
            let mut at = top - down;
            for k in &mut self.kids {
                k.place(left + k.margin[3], at + k.margin[0]);
                if k.over {
                    continue;
                }
                at += k.r.h + k.margin[0] + k.margin[2] + gap;
            }
        }
    }

    pub fn draw_on(&self, c: &Canvas) {
        if self.alpha <= 0.0 || self.r.empty() && self.kids.is_empty() {
            return;
        }
        let inner = |c: &Canvas| {
            if self.fill.a > 0.0 {
                c.fill(c.snap(self.r), self.radius, self.fill);
            }
            if self.scroll.is_some() || self.fold.is_some_and(|f| f < 1.0) || self.clip {
                c.clip(self.r, |c| self.inside(c));
                self.bar(c);
            } else {
                self.inside(c);
            }
            if let Some((c1, wide)) = self.line {
                c.ring(c.snap(self.r), self.radius, wide, c1);
            }
            if let Some(ring) = self.focus {
                c.ring(c.snap(self.r), self.radius, 2.0, ring);
            }
        };
        let moved = |c: &Canvas| if self.dy != 0.0 || self.size != 1.0 {
            let (x, y) = (self.r.x + self.r.w / 2.0, self.r.y + self.r.h / 2.0);
            c.with(Matrix3x2::translation(-x, -y) * Matrix3x2::scale(self.size, self.size) * Matrix3x2::translation(x, y + self.dy), inner);
        } else {
            inner(c);
        };
        if self.alpha < 1.0 { c.faint(self.alpha, moved) } else { moved(c) }
    }
    /// How far it is scrolled, as a thin bar at its side.
    fn bar(&self, c: &Canvas) {
        let over = self.full - self.r.h;
        if let (Some(at), true) = (self.scroll, over > 0.5) {
            let end = if self.kind_of == Use::Reading { 10.0 } else { 4.0 };
            let track = self.r.h - end * 2.0;
            let long = (track * self.r.h / self.full).max(16.0);
            let wide = if self.kind_of == Use::Reading { 6.0 } else { 4.0 };
            let r = Rect::new(self.r.right() - 6.0, self.r.y + end + (track - long) * (at / over).clamp(0.0, 1.0), wide, long);
            c.fill(c.snap(r), wide / 2.0, crate::paint::rgb(0x7f959d).alpha(0.75));
        }
    }
    fn inside(&self, c: &Canvas) {
        let (x, y) = (self.r.x + self.pad[3], self.r.y + self.pad[0]);
        match &self.kind {
            Kind::Column | Kind::Row => {}
            Kind::Text { laid: Some(l), color, right, line_below, .. } => {
                let x = if *right { self.r.right() - self.pad[1] - l.w } else { x };
                let y = y - if self.scroll.is_some() { self.scroll.unwrap_or(0.0).clamp(0.0, (self.full - self.r.h).max(0.0)) } else { 0.0 };
                if let Some((a, b, light)) = self.mark {
                    for r in l.marked(a, b) {
                        c.fill(Rect::new(x + r.x, y + r.y, r.w, r.h), 0.0, light.alpha(0.4));
                    }
                }
                c.text(l, x, y, *color);
                if *line_below {
                    c.fill(c.snap(Rect::new(x, y + l.base + 3.0, l.w, 1.0)), 0.0, *color);
                }
            }
            Kind::Text { .. } => {}
            Kind::Icon { name, size, color, turn } => c.icon(name, x, y, *size, *turn, *color),
            Kind::Draw(f) => f(c, self.r),
        }
        for k in &self.kids {
            k.draw_on(c);
        }
    }
    /// Every box, from the outside in, with the part of the window it can be seen in.
    pub fn walk<'a>(&'a self, clip: Rect, see: &mut dyn FnMut(&'a Node, Rect)) {
        if self.inert {
            return;
        }
        let clip = if self.scroll.is_some() || self.fold.is_some_and(|f| f < 1.0) || self.clip { clip.both(&self.r) } else { clip };
        see(self, clip);
        for k in &self.kids {
            k.walk(clip, see);
        }
    }
    /// All the words in it, for a screen reader and for tests.
    pub fn words(&self) -> String {
        let mut out: Vec<String> = vec![];
        self.walk(Rect::new(-1e6, -1e6, 2e6, 2e6), &mut |n, _| match &n.kind {
            Kind::Text { text, .. } if !text.is_empty() => out.push(text.clone()),
            _ => {}
        });
        out.join(" ")
    }
}
