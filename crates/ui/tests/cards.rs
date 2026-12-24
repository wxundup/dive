//! Answer cards: everything is where the page of the Python version had it (tests/golden/ui.py measured that), nothing overlaps or is cut,
//! also with odd and huge data, and mouse, scrolling, movement and screen readers get what they need.
mod common;
use common::*;
use dive_types::{Value, json};
use dive_ui::boxes::Kind;
use dive_ui::card;
use dive_ui::chart::{Mark, Play, Scene, say};
use dive_ui::paint::Rect;
use dive_ui::reader;
use dive_ui::stage::Stage;
use std::rc::Rc;

type Row = [f32; 4];
const LONG: &str = "Donaudampfschifffahrtsgesellschaft";
fn golden() -> Vec<Value> {
    include_str!("golden/cards.json").parse::<Value>().unwrap().as_array().unwrap().clone()
}
fn show(s: &mut Stage, card: &Value) {
    st(s, "say", "x", json!({"card": card}));
    s.go(1300.0);
}
fn view(v: Value) -> Value {
    json!({"title": "A title", "text": "", "view": v})
}
fn rect(v: &Value, from: usize) -> Row {
    std::array::from_fn(|i| v[i + from].as_f64().unwrap() as f32)
}
/// Every line of text on the card, from its left top corner: words, left, top, width, height.
fn lines(s: &Stage) -> Vec<(String, Row)> {
    let (d, b) = (s.dump(), s.app.body());
    d["out"].as_array().unwrap().iter().flat_map(|t| t["r"].as_array().unwrap().iter().map(|r| {
        let r = rect(r, 0);
        (t["t"].as_str().unwrap().to_string(), [r[0] - b.x, r[1] - b.y, r[2], r[3]])
    }).collect::<Vec<_>>()).collect()
}
/// The picture on the card, where it is on it, and how far its parts have come.
fn picture(s: &Stage) -> Option<(Rc<Scene>, Rect, Play)> {
    let b = s.app.body();
    s.nodes(|n, _| match &n.kind {
        Kind::Picture(p, play) => Some((p.clone(), Rect::new(n.r.x - b.x, n.r.y - b.y, n.r.w, n.r.h), play.clone())),
        _ => None,
    }).pop()
}
/// Where the bars, boxes, cells and gaps of a picture are on the card.
fn marks(scene: &Scene, at: Rect) -> Vec<(&'static str, Row)> {
    let on = |r: &Rect| [r.x + at.x, r.y + at.y, r.w, r.h];
    let mut out: Vec<(&str, Row)> = scene.marks.iter().filter_map(|m| match m {
        Mark::Bar { r, .. } => Some(("bar", on(r))),
        Mark::Box { r, .. } | Mark::Shape { r, .. } => Some(("box", on(r))),
        Mark::Gap(r) => Some(("gap", on(r))),
        _ => None,
    }).collect();
    out.extend(scene.part.kids.iter().flat_map(|r| &r.kids).map(|c| ("cell", on(&c.r))));
    out
}
fn away(a: &Row, b: &Row) -> f32 {
    (0..4).map(|i| (a[i] - b[i]).abs()).fold(0.0, f32::max)
}
#[test]
fn where_the_page_had_it() {
    let mut s = stage_high(3000.0);
    if !s.paint().has_fonts() {
        return eprintln!("no fonts of Dive here, the places were not checked");
    }
    let (mut bad, mut checked) = (vec![], 0);
    for (n, g) in golden().into_iter().enumerate() {
        let (card, page) = (&g["card"], &g["page"]);
        // the page cut a word that is longer than its column in the middle of a letter, here it goes on in the next line and the row gets higher
        if card["view"]["kind"] == "bars" && card["view"]["items"].to_string().contains(LONG) {
            continue;
        }
        show(&mut s, card);
        let (b, mine) = (s.app.body(), lines(&s));
        if (b.w - page["w"].as_f64().unwrap() as f32).abs() > 1.01 || (b.h - page["h"].as_f64().unwrap() as f32).abs() > 1.01 {
            bad.push(format!("{n} {}: {} x {}, not {} x {}", card["title"], b.w, b.h, page["w"], page["h"]));
        }
        for w in page["words"].as_array().unwrap() {
            // letters of other scripts come from another font than in the page
            if w[0].as_str().unwrap().chars().any(|c| ('\u{3040}'..'\u{30ff}').contains(&c)) {
                continue;
            }
            // the page reports lines that it hides, too
            let most = if card["view"]["kind"] == "bars" && card["view"]["items"].as_array().unwrap().iter().any(|i| i[0] == w[0]) { 2 } else if !card["report"].is_null() && w[0] == card["text"] && card["title"] != "" { 5 } else { usize::MAX };
            let rows = w[1].as_array().unwrap();
            for (i, r) in rows.iter().enumerate().take(most) {
                // it does not say how wide a line is that ends in dots
                let (r, sides) = (rect(r, 0), if rows.len() > most && i + 1 == most { 2 } else { 3 });
                let near = mine.iter().map(|m| (0..sides).map(|i| (m.1[i] - r[i]).abs()).fold(0.0, f32::max)).fold(f32::MAX, f32::min);
                checked += 1;
                if near > 0.65 {
                    bad.push(format!("{n} {}: {} at {r:?} is {near} away", card["title"], w[0]));
                }
            }
        }
        let Some((scene, at, _)) = picture(&s) else { continue };
        let mine = marks(&scene, at);
        let mut look = |what: &[&str], r: Row| {
            let near = mine.iter().filter(|m| what.contains(&m.0)).map(|m| away(&m.1, &r)).fold(f32::MAX, f32::min);
            checked += 1;
            if near > 0.6 {
                bad.push(format!("{n} {}: {what:?} at {r:?} is {near} away", card["title"]));
            }
        };
        page["bars"].as_array().unwrap().iter().for_each(|r| look(&["bar"], rect(r, 0)));
        page["cells"].as_array().unwrap().iter().for_each(|r| look(&["cell"], rect(r, 0)));
        if card["view"]["kind"] == "flow" {
            for r in page["shapes"].as_array().unwrap().iter().filter(|r| ["rect", "ellipse", "polygon"].contains(&r[0].as_str().unwrap())) {
                look(&["box", "gap"], rect(r, 1));
            }
        }
    }
    assert!(bad.is_empty(), "{} differences in {checked}\n{}", bad.len(), bad.join("\n"));
    println!("{checked} places");
}
/// What sketch lets through at most, and what it never should.
fn odd() -> Vec<Value> {
    let w = |n: usize| "W".repeat(n);
    let mut all: Vec<Value> = golden().iter().map(|g| g["card"].clone()).collect();
    all.extend([
        view(json!({"kind": "bars", "unit": w(12), "items": (0..8).map(|n| json!([w(40), if n % 2 == 0 { 1e15 } else { -1e15 }])).collect::<Vec<_>>()})),
        view(json!({"kind": "bars", "items": [["tiny", 1e-300], ["huge", 1e300], ["below", -1e300]]})),
        view(json!({"kind": "line", "unit": w(12), "items": [[w(40), 1e15], [w(40), -1e15]]})),
        view(json!({"kind": "line", "items": [["one", 5]]})),
        view(json!({"kind": "line", "items": (0..400).map(|n| json!([format!("Day {n}"), n % 7])).collect::<Vec<_>>()})),
        view(json!({"kind": "table", "columns": [w(40), "b"], "rows": [[w(80), "1"], [], ["x"]]})),
        view(json!({"kind": "table", "columns": [], "rows": (0..60).map(|n| json!([n, null, true, 2.5])).collect::<Vec<_>>()})),
        view(json!({"kind": "steps", "items": (0..120).map(|n| format!("Step {n} {}", w(n % 50))).collect::<Vec<_>>()})),
        json!({"title": w(80), "text": "i ".repeat(3000), "view": null, "job": "1", "files": 3, "report": "a.html"}),
    ]);
    all
}
#[test]
fn nothing_overlaps_and_nothing_is_cut() {
    let mut s = stage_high(9000.0);
    let mut bad = vec![];
    for (n, card) in odd().iter().enumerate() {
        show(&mut s, card);
        let (b, all, flow) = (s.app.body(), lines(&s), card["view"]["kind"] == "flow");
        let who = format!("{n} {}", card["title"].as_str().unwrap_or("").chars().take(20).collect::<String>());
        assert!(b.w <= 440.5 && b.bottom() <= s.app.inner.1, "{who} {b:?}");
        for (i, (t, r)) in all.iter().enumerate() {
            if r[0] < -0.6 || r[1] < 0.0 || r[0] + r[2] > b.w + 0.6 || r[1] + r[3] > b.h {
                bad.push(format!("{who}: {t:.30} leaves the card {r:?} of {b:?}"));
            }
            // letters reach a little into the next line everywhere, and links of a diagram cross where sketch lets them
            for (u, q) in all[i + 1..].iter().filter(|_| !flow) {
                let (x, y) = ((r[0] + r[2]).min(q[0] + q[2]) - r[0].max(q[0]), (r[1] + r[3]).min(q[1] + q[3]) - r[1].max(q[1]));
                if x > 0.6 && y > 4.5 {
                    bad.push(format!("{who}: {t:.30} and {u:.30} overlap by {x} x {y}"));
                }
            }
        }
        let Some((scene, at, play)) = picture(&s) else { continue };
        assert_eq!(play.bars.len(), scene.bars, "{who}");
        let mine = marks(&scene, at);
        for (i, (kind, r)) in mine.iter().enumerate() {
            // what is behind a label may reach out of the picture, it is cut there
            if !r.iter().all(|v| v.is_finite()) || *kind != "gap" && (r[0] < at.x - 0.6 || r[0] + r[2] > at.right() + 0.6 || r[1] < at.y - 0.6 || r[1] + r[3] > at.bottom() + 0.6) {
                bad.push(format!("{who}: a {kind} leaves the picture {r:?} of {at:?}"));
            }
            for (_, q) in mine[i + 1..].iter().filter(|m| m.0 == *kind && *kind != "gap") {
                if (r[0] + r[2]).min(q[0] + q[2]) - r[0].max(q[0]) > 0.1 && (r[1] + r[3]).min(q[1] + q[3]) - r[1].max(q[1]) > 0.1 {
                    bad.push(format!("{who}: two of {kind} overlap {r:?} {q:?}"));
                }
            }
        }
        // the words of a box are in it, and those of a cell in the cell
        for m in &scene.marks {
            let Mark::Words { rows, k, .. } = m else { continue };
            for (l, x, y) in rows {
                let (w, h, cx, cy) = (l.w * k, l.h * k, x + l.w * k / 2.0 + at.x, y + l.h * k / 2.0 + at.y);
                let home = mine.iter().filter(|m| if flow { true } else { m.0 == "cell" }).find(|m| cx >= m.1[0] - 0.6 && cx <= m.1[0] + m.1[2] + 0.6 && cy >= m.1[1] && cy <= m.1[1] + m.1[3]);
                if let Some((kind, r)) = home.filter(|h| h.0 != "gap") {
                    if w > r[2] + 0.6 || h > r[3] + 0.6 {
                        bad.push(format!("{who}: {w} x {h} words in a {kind} of {r:?}"));
                    }
                } else if flow && home.is_none() || card["view"]["kind"] == "table" {
                    bad.push(format!("{who}: words that belong to nothing at {x} {y}"));
                }
            }
        }
        // under the mouse a line chart has other words, and they fit too
        for n in 0..scene.line.as_ref().map_or(0, |l| l.at.len()) {
            let (t, x, _) = scene.over(n).unwrap();
            let low = scene.high(&Play { pick: Some(n), ..Play::default() });
            if (x < -0.6 || x + t.w > scene.w + 0.6) && t.w < scene.w || low < 116.0 {
                bad.push(format!("{who}: value {n} is cut, {x} + {}", t.w));
            }
        }
    }
    assert!(bad.is_empty(), "{} are wrong\n{}", bad.len(), bad.join("\n"));
}
#[test]
fn broken_data_shows_the_words() {
    let mut s = stage();
    for v in [
        json!(null), json!(3), json!("bars"), json!([]), json!({}), json!({"kind": "pie", "items": [["a", 1]]}), json!({"kind": 5}),
        json!({"kind": "bars"}), json!({"kind": "bars", "items": []}), json!({"kind": "bars", "items": "abc"}), json!({"kind": "bars", "items": [["a"], [], 5, null, ["b", "c"]]}),
        json!({"kind": "line", "items": []}), json!({"kind": "line", "items": {"a": 1}}),
        json!({"kind": "table"}), json!({"kind": "table", "columns": 5, "rows": 7}), json!({"kind": "table", "columns": [], "rows": [[], []]}),
        json!({"kind": "steps"}), json!({"kind": "steps", "items": 5}),
        json!({"kind": "flow"}), json!({"kind": "flow", "w": 0, "h": 10, "items": []}), json!({"kind": "flow", "w": "x", "h": 10, "items": []}),
    ] {
        show(&mut s, &json!({"title": "Plain words", "text": "And more of them", "view": v}));
        assert!(picture(&s).is_none(), "{v}");
        assert!(all_words(&s).contains("Plain words") && all_words(&s).contains("And more of them"), "{v}");
    }
    // parts that make no sense are left out, the others show
    show(&mut s, &view(json!({"kind": "flow", "w": 100, "h": 50, "items": [{"t": "rect", "box": [0, 0]}, {"points": [[1, 1]]}, {"points": [[5, 5], [5, 5]], "seg": 9, "text": "x"}, {"points": 3}, 7, null, {"t": "rect", "box": [10, 10, 60, 40], "text": "Here"}]})));
    let (scene, at, _) = picture(&s).unwrap();
    assert_eq!(marks(&scene, at).len(), 1);
    // no card at all, or one that is no card
    for c in [json!({}), json!({"title": null, "text": null}), json!({"title": 5, "text": ["x"], "view": {"kind": "bars", "items": [["a", 1]]}})] {
        show(&mut s, &c);
        s.picture(0.0, 1.0);
    }
}
#[test]
fn numbers_as_the_page_wrote_them() {
    for (v, unit, want) in [(1200.0, "$", "$1,200"), (-620.0, "$", "-$620"), (2.25, "h", "2.25 h"), (12.345, "", "12.3"), (0.004, "", "0"), (-99999.95, "%", "-100,000%"), (9.995, "", "10"), (21.0, "°C", "21°C"), (1e15, "", "1,000,000,000,000,000"), (0.125, "€", "€0.13")] {
        assert_eq!(say(v, unit), want);
    }
}
#[test]
fn its_buttons_do_what_they_say() {
    let mut s = stage();
    let card = |files: u32| json!({"title": "Compare the printers", "text": "The cheaper one.", "view": {"kind": "steps", "items": ["a", "b"]}, "job": "17", "files": files, "report": "a.html"});
    show(&mut s, &card(1));
    s.calls();
    assert!(names(&s).contains(&"Open the file".into()));
    show(&mut s, &card(3));
    s.calls();
    for (name, call, with) in [("Open the folder", "open_job", json!("17")), ("Open the report", "open_report", json!("a.html")), ("Close", "dismiss", Value::Null)] {
        let r = s.named(name).unwrap_or_else(|| panic!("{name} in {:?}", names(&s)));
        // just outside it nothing happens, at its corners it does
        s.click(r.x + r.w / 2.0, r.y - 3.0);
        s.go(50.0);
        assert_eq!(s.calls(), [], "over {name}");
        for (x, y) in [(r.x + 3.0, r.y + 3.0), (r.right() - 3.0, r.bottom() - 3.0)] {
            s.click(x, y);
            s.go(50.0);
            assert_eq!(s.calls(), [(call, with.clone())], "{name}");
        }
    }
}
#[test]
fn the_mouse_reads_a_chart() {
    let mut s = stage();
    let line = |n: usize| view(json!({"kind": "line", "unit": "$", "items": (0..n).map(|i| json!([format!("Day {i}"), i * 10])).collect::<Vec<_>>()}));
    show(&mut s, &line(6));
    let (scene, at, _) = picture(&s).unwrap();
    let (b, l) = (s.app.body(), scene.line.as_ref().unwrap());
    for (n, (x, y)) in l.at.iter().enumerate() {
        s.mouse(b.x + at.x + x + 4.0, b.y + at.y + y);
        s.go(400.0);
        let (_, _, play) = picture(&s).unwrap();
        assert_eq!(play.pick, Some(n));
        assert!(all_words(&s).contains(&format!("Day {n}")), "{}", all_words(&s));
    }
    // a card with fewer values comes while the mouse is on the last one: the page broke there
    show(&mut s, &line(2));
    assert!(picture(&s).unwrap().2.pick.is_none_or(|n| n < 2));
    s.picture(0.0, 1.0);
    s.mouse(5.0, 1000.0);
    s.go(300.0);
    assert_eq!(picture(&s).unwrap().2.pick, None);
    // a bar with a name that is cut tells all of it
    let long = "A row with a name that goes on for more than two lines of it";
    show(&mut s, &view(json!({"kind": "bars", "unit": "h", "items": [["a", 1], [long, 2]]})));
    let (scene, at, _) = picture(&s).unwrap();
    let (b, r) = (s.app.body(), scene.tips[1].0);
    s.mouse(b.x + at.x + r.x + 5.0, b.y + at.y + r.y + r.h / 2.0);
    s.go(1500.0);
    assert_eq!(scene.tips[1].1, format!("{long}: 2 h"));
    assert_eq!(s.app.tip.as_ref().map(|t| t.0.part(0, usize::MAX)).as_deref(), Some(scene.tips[1].1.as_str()));
}
#[test]
fn a_card_taller_than_the_screen_scrolls() {
    let mut some = 0;
    for high in [360.0, 420.0, 640.0] {
        let mut s = stage_high(high);
        for (n, card) in odd().iter().enumerate() {
            show(&mut s, card);
            let b = s.app.body();
            assert!(b.bottom() <= high, "{n} at {high}: {b:?}");
            let inside = |s: &Stage, name: &str| s.named(name).is_some_and(|r| r.y >= b.y && r.bottom() <= b.bottom());
            assert!(inside(&s, "Close"), "{n}");
            assert!(card["report"].is_null() || inside(&s, "Open the report"), "{n}");
            let get = |s: &Stage| s.nodes(|n, _| (n.id == card::scroll()).then(|| (n.r, n.scroll.unwrap_or(0.0), n.kids.iter().map(|k| k.r.bottom()).fold(0.0, f32::max), n.full))).pop();
            let Some((r, 0.0, _, full)) = get(&s) else { continue };
            some += (full > r.h) as usize;
            // the wheel gets to the very end of it, and no further
            for _ in 0..200 {
                s.app.wheel(r.x + 20.0, r.y + 20.0, 120.0);
            }
            s.mouse(r.x + 20.0, r.y + 20.0);
            s.go(1500.0);
            let (r, at, end, _) = get(&s).unwrap();
            // the room of the bar can be what it takes to need no bar
            assert!((at - (full - r.h).max(0.0)).abs() < 0.6, "{n} at {high} moves by {at}: {r:?} {full}");
            assert!(end == 0.0 || (end - r.bottom()).abs() < 1.0, "{n} at {high}: the end is at {end}, not {r:?}");
        }
    }
    assert!(some > 40, "{some}");
}
#[test]
fn it_comes_as_on_the_page() {
    let bars = |v: f64| view(json!({"kind": "bars", "items": [["a", 1], ["b", v], ["c", 3]]}));
    let mut s = stage();
    st(&mut s, "say", "x", json!({"card": bars(2.0)}));
    s.go(9.0);
    let first = picture(&s).unwrap();
    assert!(first.2.bars.iter().all(|k| *k < 0.1), "{:?}", first.2);
    s.go(200.0);
    let next = picture(&s).unwrap();
    assert!(Rc::ptr_eq(&first.0, &next.0), "laid out once, not in every frame");
    assert!(next.2.bars[0] > next.2.bars[1] && next.2.bars[1] > next.2.bars[2] && next.2.bars[2] > 0.0, "one after the other: {:?}", next.2);
    s.go(400.0);
    assert_eq!(picture(&s).unwrap().2.bars, [1.0; 3]);
    // another card of the same kind: the bars that are there do not grow again
    st(&mut s, "say", "x", json!({"card": bars(5.0)}));
    s.go(9.0);
    assert_eq!(picture(&s).unwrap().2.bars, [1.0; 3]);
    // at rest nothing is drawn but what blinks
    s.go(1500.0);
    let (card, end) = (s.app.body(), s.now + 1000.0);
    while s.now < end {
        // the character may do something above it
        let r = s.app.frame(s.now).damage.both(&card);
        assert!(r.h <= 12.0, "the card stays as it is: {r:?}");
        s.now += 16.0;
    }
    let line = view(json!({"kind": "line", "items": [["a", 1], ["b", 2]]}));
    st(&mut s, "say", "x", json!({"card": line}));
    s.go(100.0);
    let k = picture(&s).unwrap().2.run;
    assert!(k > 0.0 && k < 1.0, "{k}");
    // with less movement asked for in Windows, everything is there at once
    let mut s = stage();
    s.app.calm = true;
    for card in [bars(2.0), line] {
        st(&mut s, "say", "x", json!({"card": card}));
        s.go(9.0);
        let play = picture(&s).unwrap().2;
        assert!(play.run == 1.0 && play.bars.iter().all(|k| *k == 1.0), "{play:?}");
    }
}
#[test]
fn a_screen_reader_gets_all_of_it() {
    let mut s = stage();
    let mut told = |card: Value| {
        show(&mut s, &card);
        reader::tree(&mut s.app, 1.0).nodes.iter().map(|(_, n)| format!("{:?}|{}|{}", n.role(), n.label().unwrap_or_default(), n.value().unwrap_or_default())).collect::<Vec<_>>()
    };
    let t = told(json!({"title": "The plans", "text": "Yearly saves.", "report": "a", "view": {"kind": "table", "columns": ["", "Yearly"], "rows": [["Price", "$96"], ["Storage", "200 GB"]]}}));
    for w in ["Label||The plans", "Label||Yearly saves.", "Table||", "ColumnHeader|Yearly|", "Cell|Price|", "Cell|$96|", "Cell|200 GB|", "Button|Open the report|", "Button|Close|"] {
        assert!(t.iter().any(|n| n == w), "{w} in {t:?}");
    }
    assert_eq!(t.iter().filter(|n| n.starts_with("Row|")).count(), 3);
    let t = told(view(json!({"kind": "steps", "items": ["Open it", "Close it"]})));
    assert!(t.contains(&"ListItem|1. Open it|".into()) && t.contains(&"ListItem|2. Close it|".into()), "{t:?}");
    let t = told(view(json!({"kind": "bars", "unit": "$", "items": [["Q1", 1400], ["Q2", -620]]})));
    assert!(t.contains(&"Image|Q1 $1,400, Q2 -$620|".into()), "{t:?}");
    for g in golden().iter().filter(|g| g["card"]["view"]["kind"] == "flow") {
        let t = told(g["card"].clone()).join("\n");
        for o in g["card"]["view"]["items"].as_array().unwrap() {
            let words = o["text"].as_str().unwrap_or("").replace('\n', " ");
            assert!(t.contains(&words), "{words} in {t}");
        }
    }
    // every node is named once
    let tree = reader::tree(&mut s.app, 1.0);
    let mut ids: Vec<u64> = tree.nodes.iter().map(|n| n.0.0).collect();
    ids.sort(); ids.dedup();
    assert_eq!(ids.len(), tree.nodes.len());
}
#[test]
fn a_lost_graphics_device() {
    // the window makes all of it anew then: also what is on its way out must not be drawn with parts of the old one
    let mut s = stage();
    let flow = golden().into_iter().find(|g| g["card"]["view"]["kind"] == "flow" && g["card"]["view"]["items"].to_string().contains("diamond")).unwrap()["card"].clone();
    for card in [flow, view(json!({"kind": "line", "items": [["a", 1], ["b", 2]]}))] {
        show(&mut s, &card);
        let before = s.picture(0.0, 1.0);
        s.app.renew(dive_ui::paint::Paint::new(true).unwrap());
        s.go(5.0);
        assert!(before.bgra.iter().zip(&s.picture(0.0, 1.0).bgra).filter(|(a, b)| a.abs_diff(**b) > 40).count() < 400, "the same picture as before, nothing comes in again");
        st(&mut s, "working", "Next", json!({"running": true}));
        s.go(20.0);
        assert!(s.app.views.len() > 1, "the card is still on its way out");
        s.app.renew(dive_ui::paint::Paint::new(true).unwrap());
        s.go(5.0);
        s.picture(0.0, 1.0);
        s.go(1000.0);
    }
}
