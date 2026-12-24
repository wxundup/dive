//! What a screen reader is told: the same boxes that are drawn, with their names, and what is written in them.
use crate::app::{App, PIP, View};
use crate::chart::Part;
use crate::boxes::{Id, Kind, Node as Box, Use, id};
use crate::paint::{ONE, Rect};
use accesskit::{Action, ActionData, ActionRequest, Live, Node, NodeId, Role, TextPosition, TextSelection, Toggled, Tree, TreeId, TreeUpdate};

const ROOT: NodeId = NodeId(1);
const RUN: u64 = 0x5555_5555_5555_5554;

fn bounds(r: Rect, scale: f32) -> accesskit::Rect {
    let s = scale as f64;
    accesskit::Rect { x0: r.x as f64 * s, y0: r.y as f64 * s, x1: r.right() as f64 * s, y1: r.bottom() as f64 * s }
}
/// Everything that is there now. scale: from Dive's pixels to those of the screen.
pub fn tree(app: &mut App, scale: f32) -> TreeUpdate {
    let (mut nodes, mut top) = (vec![], vec![]);
    if app.view() != View::Ask {
        let mut n = Node::new(Role::Button);
        n.set_label(if app.open { "Close Dive" } else { "Open Dive" });
        n.set_bounds(bounds(app.boxes()[0], scale));
        n.add_action(Action::Click);
        n.add_action(Action::Focus);
        nodes.push((NodeId(PIP), n));
        top.push(NodeId(PIP));
    }
    let mut bar = Node::new(if app.open { Role::Group } else { Role::Status });
    if !app.open {
        bar.set_live(Live::Polite);
    }
    let mut kids = vec![];
    if let Some(v) = app.views.last().filter(|_| app.view() != View::Idle) {
        kids = walk(&v.node, scale, id("bar"), &mut nodes);
        bar.set_bounds(bounds(v.node.r, scale));
    }
    if app.s.written && !app.open {
        // it is typed on the screen, where only eyes find it
        let mut said = Node::new(Role::Label);
        said.set_value(app.s.text.clone());
        said.set_bounds(bounds(app.boxes()[0], scale));
        nodes.push((NodeId(id("said")), said));
        kids.insert(0, NodeId(id("said")));
    }
    bar.set_children(kids);
    top.push(NodeId(id("bar")));
    nodes.push((NodeId(id("bar")), bar));
    let mut root = Node::new(Role::Window);
    root.set_label("Dive");
    root.set_children(top);
    let focus = if app.focus != 0 && nodes.iter().any(|n| n.0.0 == app.focus) { NodeId(app.focus) } else { ROOT };
    nodes.push((ROOT, root));
    // the caret and the selection, so that what is written can be read letter by letter
    if let Some((r, value, secret)) = app.find(app.focus).filter(|n| n.0.kind_of == Use::Field).map(|(n, _)| (n.r, n.value.clone().unwrap_or_default(), n.role == Role::PasswordInput)) {
        let (id, p) = (app.focus, app.p.clone());
        if let Some(f) = app.field() {
            let shown = if secret { f.shown().text } else { value };
            let lengths: Vec<u8> = shown.chars().map(|c| c.len_utf8() as u8).collect();
            let at = |byte: usize| TextPosition { node: NodeId(id ^ RUN), character_index: f.text[..byte].chars().count() };
            let selection = TextSelection { anchor: at(f.anchor), focus: at(f.caret) };
            let words = p.text(&shown, crate::panel::WRITTEN, f32::INFINITY, ONE);
            let mut at = 0;
            let places: Vec<f32> = shown.chars().map(|c| { at += c.len_utf16(); words.caret(at - c.len_utf16()).0 * scale }).collect();
            let widths = places.iter().enumerate().map(|(i, x)| places.get(i + 1).copied().unwrap_or(words.w * scale) - x).collect::<Vec<_>>();
            let mut run = Node::new(Role::TextRun);
            run.set_value(shown);
            run.set_character_lengths(lengths);
            run.set_character_positions(places);
            run.set_character_widths(widths);
            run.set_bounds(bounds(Rect::new(r.x + crate::panel::INSET - f.slid.get(), r.y + 8.0, words.w, 20.0), scale));
            nodes.push((NodeId(id ^ RUN), run));
            if let Some((_, n)) = nodes.iter_mut().find(|n| n.0.0 == id) {
                n.set_children(vec![NodeId(id ^ RUN)]);
                n.set_text_selection(selection);
            }
        }
    }
    TreeUpdate { nodes, tree: Some(Tree::new(ROOT)), tree_id: TreeId::ROOT, focus }
}
/// The boxes with a name or words, without the ones that only lay out others. Gives back who is directly in here.
fn walk(b: &Box, scale: f32, parent: Id, out: &mut Vec<(NodeId, Node)>) -> Vec<NodeId> {
    let mut mine = vec![];
    if b.inert || b.fold == Some(0.0) {
        return mine;
    }
    let named = b.id != 0 && (b.role != Role::GenericContainer || b.kind_of != Use::Area);
    let words = match &b.kind {
        Kind::Text { text, .. } => text.clone(),
        Kind::Words { .. } => b.words(),
        _ if !b.name.is_empty() && b.id == 0 => b.name.clone(),
        _ => String::new(),
    };
    if let Kind::Picture(s, _) = &b.kind {
        return vec![part(&s.part, b.r, scale, id(&format!("{parent}.picture")), out)];
    }
    if !named && words.is_empty() {
        for (n, k) in b.kids.iter().enumerate() {
            mine.extend(walk(k, scale, id(&format!("{parent}.{n}")), out));
        }
        return mine;
    }
    let me = NodeId(if named { b.id } else { id(&format!("{parent}.words")) });
    let mut n = Node::new(if named { b.role } else { Role::Label });
    n.set_bounds(bounds(b.r, scale));
    match b.role {
        Role::Label | Role::Alert => n.set_value(if words.is_empty() { b.name.clone() } else { words.clone() }),
        _ if !named => n.set_value(words.clone()),
        _ => n.set_label(b.name.clone()),
    }
    if b.role == Role::Document {
        n.set_value(words);
    }
    if b.role == Role::Alert {
        n.set_live(Live::Assertive);
    }
    if !b.hint.is_empty() && b.hint != b.name {
        n.set_description(b.hint.clone());
    }
    if let Some(on) = b.checked {
        n.set_toggled(if on { Toggled::True } else { Toggled::False });
    }
    if let Some(on) = b.expanded {
        n.set_expanded(on);
    }
    if b.off {
        n.set_disabled();
    }
    if matches!(b.kind_of, Use::Button | Use::Field | Use::Reading) {
        n.add_action(Action::Focus);
    }
    if b.kind_of == Use::Button && !b.off {
        n.add_action(Action::Click);
    }
    if b.kind_of == Use::Field {
        n.add_action(Action::SetValue);
        n.add_action(Action::SetTextSelection);
        if let Some(v) = &b.value {
            n.set_value(v.clone());
        }
    }
    // what is in a button is its name already
    if b.kind_of == Use::Area && named {
        let mut kids = vec![];
        for (i, k) in b.kids.iter().enumerate() {
            kids.extend(walk(k, scale, id(&format!("{}.{i}", b.id)), out));
        }
        n.set_children(kids);
    }
    out.push((me, n));
    mine.push(me);
    mine
}
/// A picture, or a row or cell of it.
fn part(p: &Part, at: Rect, scale: f32, me: Id, out: &mut Vec<(NodeId, Node)>) -> NodeId {
    let mut n = Node::new(p.role);
    n.set_bounds(bounds(Rect::new(at.x + p.r.x, at.y + p.r.y, p.r.w, p.r.h), scale));
    if !p.name.is_empty() {
        n.set_label(p.name.clone());
    }
    let kids: Vec<NodeId> = p.kids.iter().enumerate().map(|(i, k)| part(k, at, scale, id(&format!("{me}.{i}")), out)).collect();
    n.set_children(kids);
    out.push((NodeId(me), n));
    NodeId(me)
}
/// Does what a screen reader asks for.
pub fn act(app: &mut App, a: ActionRequest) {
    let id = a.target_node.0;
    match (a.action, a.data) {
        (Action::Click, _) => app.press_on(id),
        (Action::Focus, _) => app.focus_on(id, true),
        (Action::SetValue, Some(ActionData::Value(v))) => {
            if let Some(f) = app.panel.field(id) {
                f.all();
                f.insert(&v);
            }
            app.touched_field();
        }
        (Action::SetTextSelection, Some(ActionData::SetTextSelection(s))) => {
            if let Some(f) = app.panel.field(id) {
                let byte = |n: usize| f.text.char_indices().nth(n).map_or(f.text.len(), |c| c.0);
                let (a, b) = (byte(s.anchor.character_index), byte(s.focus.character_index));
                f.put(a, false);
                f.put(b, true);
            }
            app.touched_field();
        }
        _ => {}
    }
}
