//! An answer with a picture: a chart, a table, steps or a diagram, in Dive's own bar.
use crate::app::{App, INK, SOFT, TEXT};
use crate::boxes::{Id, Node, Use, id};
use crate::paint::{ALL, Face, Paint, Type, Wrap};
use crate::state::{text, yes};
use accesskit::Role;
use dive_types::Value;

/// The one place where the picture of a card is made. view: what sketch checked, {"kind": "bars" | "line" | "table" | "flow" | "steps", ...}.
/// room: how wide it may get, tall: how high a diagram may get. The box it gives back says how large the picture is and draws it (Node::draw, or boxes with text).
/// None: there is no picture for this, and only title and text show.
pub fn picture(_p: &Paint, _view: &Value, _room: f32, _tall: f32) -> Option<Node> {
    None
}

const CLOSE: Id = 11;
impl App {
    pub fn card_view(&mut self) -> Node {
        let card = self.s.card.clone().unwrap_or(Value::Null);
        let (title, words, view) = (text(&card, "title"), text(&card, "text"), card.get("view").filter(|v| yes(Some(v))));
        let (job, report) = (card.get("job").filter(|v| yes(Some(v))).cloned(), card.get("report").filter(|v| yes(Some(v))).cloned());
        let flow = view.is_some_and(|v| text(v, "kind") == "flow");
        let head = if title.is_empty() { words.clone() } else { title.clone() };
        let shut = self.small_button(CLOSE, "x-bold", 14.0, SOFT, "Close", |a| a.call("dismiss", Value::Null)).margin(0.0, -9.0, 0.0, 0.0);
        let mut kids = vec![Node::row(vec![Node::text(head, Type::new(Face::Strong, 15.0), ALL, TEXT).pad(8.0, 0.0, 6.0, 0.0).rest(), shut]).gap(8.0).top()];
        if let Some(n) = view.and_then(|v| picture(&self.p, v, if flow { 408.0 } else { 316.0 }, if report.is_some() { 232.0 } else { 372.0 })) {
            kids.push(n);
        }
        if !title.is_empty() && !words.is_empty() {
            let wrap = if report.is_some() { Wrap { lines: 5, pretty: false } } else { ALL };
            let mut n = self.words(id("card/text"), words, Type::new(Face::Text, 14.0), wrap, TEXT).margin(10.0, 0.0, 0.0, 0.0);
            n.narrow = flow; // the title says how wide it gets
            kids.push(n);
        }
        if let Some(job) = job {
            let many = card.get("files").and_then(Value::as_f64).unwrap_or(0.0) > 1.0;
            kids.push(self.cta(id("card/job"), Some("arrow-square-out-bold"), if many { "Open the folder" } else { "Open the file" }, move |a| a.call("open_job", job.clone())).margin(12.0, 0.0, 0.0, 0.0));
        }
        if let Some(report) = report {
            kids.push(self.cta(id("card/report"), Some("arrow-square-out-bold"), "Open the report", move |a| a.call("open_report", report.clone())).margin(12.0, 0.0, 0.0, 0.0));
        }
        let n = Node::column(kids).pad(6.0, 16.0, 14.0, 16.0);
        if flow {
            let mut n = n.at_most(440.0);
            n.min_w = 300.0;
            Node::column(vec![n])
        } else {
            n.wide(348.0)
        }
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
