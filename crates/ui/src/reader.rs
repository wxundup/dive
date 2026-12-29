//! What a screen reader is told: in the window the same boxes that are drawn, with their names and what is written in them, and at the shape on the screen what it does and says.
use crate::app::App;
use crate::boxes::{Id, Kind, Node as Box, Use, id};
use crate::paint::{ONE, Rect};
use crate::state::State;
use accesskit::{Action, ActionData, ActionRequest, Live, Node, NodeId, Role, TextPosition, TextSelection, Toggled, Tree, TreeId, TreeUpdate};

const ROOT: NodeId = NodeId(1);
const RUN: u64 = 0x5555_5555_5555_5554;
/// At the shape: the button that opens the window, what it says, and the question with its two answers.
pub const OPEN: Id = 3;
const SAYS: Id = 5;
const ASKS: Id = 7;
pub const ALLOW: Id = 9;
pub const CANCEL: Id = 11;

fn bounds(r: Rect, scale: f32) -> accesskit::Rect {
    let s = scale as f64;
    accesskit::Rect { x0: r.x as f64 * s, y0: r.y as f64 * s, x1: r.right() as f64 * s, y1: r.bottom() as f64 * s }
}
/// What Dive says, does or asks at this moment, in words.
pub fn says(s: &State, shows: &str) -> String {
    let both = |a: &str, b: &str| if a.is_empty() || b.is_empty() { format!("{a}{b}") } else { format!("{a}. {b}") };
    match s.phase.as_str() {
        "idle" | "" => shows.into(),
        "listening" => "Listening".into(),
        "asking" => both(&both(&s.text, &s.code), &s.hint),
        "say" if !shows.is_empty() && !s.text.contains(shows) => both(&s.text, shows),
        "say" | "error" | "stopped" => both(&s.text, &s.hint),
        _ => s.text.clone(),
    }
}
/// The tree of the shape. open: the window is open. size: of the window it is told in, in pixels.
pub fn at_the_dot(s: &State, shows: &str, open: bool, size: (f32, f32)) -> TreeUpdate {
    let (all, asks) = (bounds(Rect::new(0.0, 0.0, size.0, size.1), 1.0), s.phase == "asking");
    let mut nodes = vec![];
    let mut button = |id: Id, name: &str| {
        let mut n = Node::new(Role::Button);
        n.set_label(name);
        n.set_bounds(all);
        n.add_action(Action::Click);
        nodes.push((NodeId(id), n));
        NodeId(id)
    };
    let mut top = vec![button(OPEN, if open { "Close Dive" } else { "Open Dive" })];
    let answers = if asks { vec![button(ALLOW, "Allow"), button(CANCEL, "Cancel")] } else { vec![] };
    let mut said = Node::new(Role::Status);
    said.set_live(if asks || s.phase == "error" { Live::Assertive } else { Live::Polite });
    said.set_value(says(s, shows));
    said.set_bounds(all);
    nodes.push((NodeId(SAYS), said));
    top.push(NodeId(SAYS));
    if asks {
        let mut n = Node::new(Role::AlertDialog);
        n.set_label(s.text.clone());
        n.set_bounds(all);
        n.set_children(answers);
        nodes.push((NodeId(ASKS), n));
        top.push(NodeId(ASKS));
    }
    let mut root = Node::new(Role::Window);
    root.set_label("Dive");
    root.set_children(top);
    nodes.push((ROOT, root));
    TreeUpdate { nodes, tree: Some(Tree::new(ROOT)), tree_id: TreeId::ROOT, focus: ROOT }
}
/// Everything that is in the window now. scale: from Dive's pixels to those of the screen.
pub fn tree(app: &mut App, scale: f32) -> TreeUpdate {
    let mut nodes = vec![];
    let top = app.root.as_ref().filter(|_| app.open).map_or(vec![], |n| walk(n, scale, id("window"), &mut nodes));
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
    let (x, y) = ((app.off.0 * scale) as f64, (app.off.1 * scale) as f64);
    for (_, n) in &mut nodes {
        if let Some(b) = n.bounds() { n.set_bounds(accesskit::Rect { x0: b.x0 + x, y0: b.y0 + y, x1: b.x1 + x, y1: b.y1 + y }) }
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
        _ if !b.name.is_empty() && b.id == 0 => b.name.clone(),
        _ => String::new(),
    };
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
        n.add_action(if on { Action::Collapse } else { Action::Expand });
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
/// Does what a screen reader asks for.
pub fn act(app: &mut App, a: ActionRequest) {
    let id = a.target_node.0;
    match (a.action, a.data) {
        // Windows asks for these two where a button opens something, and only when that changes it
        (Action::Click | Action::Expand | Action::Collapse, _) => app.press_on(id),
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
