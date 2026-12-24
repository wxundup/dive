//! An answer with a picture: a chart, a table, steps or a diagram, in Dive's own bar.
use crate::app::{App, GAP, INK, SOFT, TEXT};
use crate::boxes::{Id, Kind, Node, Use, id};
use crate::chart::{self, Flow, Play, Scene};
use crate::paint::{ALL, Color, Face, ONE, Paint, SETTLE, Type, Wrap};
use crate::state::{text, yes};
use accesskit::Role;
use dive_types::Value;
use std::rc::Rc;

const CLOSE: Id = 11;
/// The picture, and the part of a card that is scrolled when it is taller than the screen.
pub fn picture() -> Id {
    id("card/picture")
}
pub fn scroll() -> Id {
    id("card/all")
}
/// The width of a card between its edges, unless a diagram needs another one.
const WIDE: f32 = 316.0;
const HEAD: Type = Type::new(Face::Strong, 15.0);

/// What a card needs only once: where everything of its picture is, and when its parts came.
pub struct Kept {
    p: Rc<Paint>,
    card: Value,
    accent: Color,
    wide: f32,
    pub scene: Option<Rc<Scene>>,
    kind: String,
    born: Vec<f64>,
}
impl Kept {
    fn new(p: &Rc<Paint>, card: &Value, accent: Color, was: Option<Kept>, now: f64) -> Kept {
        let view = card.get("view").filter(|v| yes(Some(v))).unwrap_or(&Value::Null);
        let (kind, tall) = (text(view, "kind"), if yes(card.get("report")) { 232.0 } else { 372.0 });
        let mut wide = WIDE;
        if kind == "flow" {
            // a diagram asks for 300 and takes more if the title is long
            let head = Some(text(card, "title")).filter(|t| !t.is_empty()).unwrap_or_else(|| text(card, "text"));
            let picture = Flow::read(p, view).map_or(0.0, |f| f.wide(408.0, tall).min(300.0));
            wide = (p.text(&head, HEAD, f32::INFINITY, ONE).w + 31.0).max(picture).clamp(268.0, 408.0);
        }
        let scene = chart::scene(p, view, wide, tall, accent).map(Rc::new);
        // what was there already does not grow again
        let mut born = was.filter(|w| w.kind == kind).map(|w| w.born).unwrap_or_default();
        born.resize(scene.as_ref().map_or(0, |s| s.bars.max(1)), now);
        Kept { p: p.clone(), card: card.clone(), accent, wide, scene, kind, born }
    }
}
impl App {
    pub fn card_view(&mut self) -> Node {
        let card = self.s.card.take().unwrap_or(Value::Null);
        let n = self.card_of(&card);
        self.s.card = Some(card);
        n
    }
    fn card_of(&mut self, card: &Value) -> Node {
        let accent = self.accent();
        if self.kept.as_ref().is_none_or(|k| k.card != *card || k.accent != accent || !Rc::ptr_eq(&k.p, &self.p)) {
            if self.kept.as_ref().is_some_and(|k| k.card != *card) {
                self.scrolls.remove(&scroll());
                self.mark = None;
            }
            let was = self.kept.take();
            self.kept = Some(Kept::new(&self.p, card, accent, was, self.now));
        }
        let wide = self.kept.as_ref().map_or(WIDE, |k| k.wide);
        let (title, mut words) = (text(card, "title"), text(card, "text"));
        if self.s.written && !title.is_empty() {
            words.clear(); // they are typed on the screen, below the card
        }
        let (job, report) = (card.get("job").filter(|v| yes(Some(v))).cloned(), card.get("report").filter(|v| yes(Some(v))).cloned());
        let shut = self.small_button(CLOSE, "x-bold", 14.0, SOFT, "Close", |a| a.call("dismiss", Value::Null)).margin(0.0, -9.0, 0.0, 0.0);
        let head = if title.is_empty() { words.clone() } else { title.clone() };
        let top = Node::row(vec![Node::text(head, HEAD, ALL, TEXT).pad(8.0, 0.0, 6.0, 0.0).rest(), shut]).gap(8.0).top();
        let mut inside: Vec<Node> = self.picture_now().into_iter().collect();
        if !title.is_empty() && !words.is_empty() {
            let wrap = if report.is_some() { Wrap { lines: 5, pretty: false } } else { ALL };
            inside.push(self.words(id("card/text"), words, Type::new(Face::Text, 14.0), wrap, TEXT).margin(10.0, 0.0, 0.0, 0.0));
        }
        let mut kids = vec![top, Node::column(inside)];
        if let Some(job) = job {
            let many = card.get("files").and_then(Value::as_f64).unwrap_or(0.0) > 1.0;
            kids.push(self.cta(id("card/job"), Some("arrow-square-out-bold"), if many { "Open the folder" } else { "Open the file" }, move |a| a.call("open_job", job.clone())).margin(12.0, 0.0, 0.0, 0.0));
        }
        if let Some(report) = report {
            kids.push(self.cta(id("card/report"), Some("arrow-square-out-bold"), "Open the report", move |a| a.call("open_report", report.clone())).margin(12.0, 0.0, 0.0, 0.0));
        }
        if let Some(under) = self.under() {
            kids.push(under.margin(10.0, 0.0, 0.0, 0.0));
        }
        let mut n = Node::column(kids).pad(6.0, 16.0, 14.0, 16.0).wide(wide + 32.0);
        self.to_fit(&mut n);
        n
    }
    /// A card that is taller than the screen: title and buttons stay, what is between them is scrolled.
    fn to_fit(&mut self, n: &mut Node) {
        let (p, room) = (self.p.clone(), self.tall - GAP - 14.0);
        n.lay_out(&p, 0.0, 0.0, None);
        let over = n.r.h - room;
        if over <= 0.0 {
            return;
        }
        let at = self.scrolled(scroll());
        let list = if n.kids[1].kids.is_empty() { &mut n.kids[0].kids[0] } else {
            // its bar lies in the margin of the card, so nothing gets narrower
            let list = &mut n.kids[1];
            (list.margin[1], list.pad[1]) = (-12.0, 6.0);
            list
        };
        list.max_h = (list.r.h - over).max(60.0);
        (list.scroll, list.id) = (Some(at), scroll());
    }
    /// The picture as it is at this moment.
    fn picture_now(&mut self) -> Option<Node> {
        let (now, calm, pick) = (self.now, self.calm, self.picked);
        let kept = self.kept.as_ref()?;
        let scene = kept.scene.clone()?;
        let since = |n: usize| if calm { f64::INFINITY } else { now - kept.born.get(n).copied().unwrap_or(0.0) };
        let play = Play {
            bars: (0..scene.bars).map(|n| SETTLE.at(((since(n) - n as f64 * 35.0) / 420.0) as f32)).collect(),
            run: if scene.line.is_some() { SETTLE.at((since(0) / 600.0) as f32) } else { 1.0 },
            pick: pick.filter(|_| scene.line.is_some()),
        };
        if play.run < 1.0 || play.bars.iter().any(|k| *k < 1.0) {
            self.moves();
        }
        let mut n = Node::new(Kind::Picture(scene, play));
        n.id = picture();
        Some(n)
    }
    /// Words that can be selected with the mouse and copied.
    pub fn words(&mut self, id: Id, s: impl Into<String>, t: Type, wrap: Wrap, c: crate::paint::Color) -> Node {
        let s = s.into();
        let mut n = Node::text(s.clone(), t, wrap, c).named(id, Role::Label, s);
        n.kind_of = Use::Words;
        n.mark = self.mark.filter(|m| m.0 == id).map(|m| (m.1, m.2, self.accent()));
        n
    }
    /// The one button that matters most.
    pub fn cta(&mut self, id: Id, icon: Option<&'static str>, name: &'static str, run: impl Fn(&mut App) + 'static) -> Node {
        let mut kids: Vec<Node> = icon.map(|i| Node::icon(i, 18.0, INK)).into_iter().collect();
        kids.push(Node::text(name, Type::new(Face::Strong, 14.0), crate::paint::ONE, INK));
        let n = Node::row(kids).gap(8.0).middle().high(36.0).fill(self.accent(), 12.0);
        let mut n = self.button(n, id, name, run);
        n.size = self.press(id);
        n.focus = self.ring(id, TEXT);
        n
    }
}
