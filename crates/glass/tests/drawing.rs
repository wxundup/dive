//! tests/test_drawing.py, the part about drawings and answers, and that words fit where they are written.
use dive_glass::sketch::{self, Item};
use dive_glass::surface::{SEMIBOLD, tools};
use dive_types::{Value, json};

fn flow(way: &str) -> Vec<Item> {
    sketch::flow(&json!({"way": way, "nodes": ["a", {"text": "is it so?", "shape": "diamond"}, "b", "c", "d", "left out"], "links": [[0, 1], [1, 2, "yes"], [1, 3, "no"], [2, 4], [0, 4], [4, 0, "again"], [3, 3]]}), 1.0, 1.0, false).unwrap()
}
fn apart(items: &[Item]) {
    let boxes: Vec<_> = items.iter().filter_map(|o| o.area).collect();
    for (i, a) in boxes.iter().enumerate() {
        for b in &boxes[i + 1..] {
            assert!(a.2 <= b.0 || b.2 <= a.0 || a.3 <= b.1 || b.3 <= a.1, "{a:?} {b:?}");
        }
    }
}

#[test]
fn flow_never_overlaps() {
    for way in ["down", "right"] {
        let items = flow(way);
        apart(&items);
        assert!(items.iter().any(|o| o.link == Some((4, 5)))); // the one without a link follows the one before
    }
}
#[test]
fn flow_refuses() {
    for bad in [json!({}), json!({"nodes": ["a"], "links": [[0, 4]]})] {
        assert!(sketch::flow(&bad, 1.0, 1.0, false).is_err());
    }
}
#[test]
fn items() {
    for bad in [json!([{"t": "blob"}]), json!([{"t": "rect", "x": 1, "y": 1}]), json!([{"t": "arrow", "points": [[1, 2]]}]), json!([{"t": "text", "x": 1, "y": 2}]), json!([{"t": "rect", "x": "a", "y": 1, "w": 2, "h": 2}]), json!([{"t": "ellipse", "x": 1, "y": 1, "w": "inf", "h": 2}]), json!([])] {
        assert!(sketch::clean(bad.as_array().unwrap(), 1.0).is_err(), "{bad}");
    }
}
#[test]
fn excalidraw() {
    let small = sketch::flow(&json!({"nodes": ["a", "b"], "links": [[0, 1, "x"]]}), 1.0, 1.0, false).unwrap();
    let out = sketch::excalidraw(&small, 1.0, None, false);
    let of = |id: &Value| out.iter().find(|e| e["id"] == *id).unwrap();
    let ids: std::collections::HashSet<_> = out.iter().map(|e| e["id"].as_str().unwrap()).collect();
    assert_eq!(ids.len(), out.len());
    for e in &out {
        if e["type"] == "text" { assert!(of(&e["containerId"])["boundElements"].as_array().unwrap().iter().any(|b| b["id"] == e["id"])) }
        if e["type"] == "arrow" { of(&e["startBinding"]["elementId"]); }
    }
    for e in sketch::excalidraw(&small, 1.3, None, true).iter().filter(|e| e["type"] == "text") {
        assert!([16, 20, 28, 36].contains(&e["fontSize"].as_i64().unwrap()));
    }
}
#[test]
fn card() {
    assert_eq!(sketch::card(&json!({"title": "T", "view": {"kind": "bars", "items": [["a", "3"]]}})).unwrap()["view"]["items"], json!([["a", 3.0]]));
    let two = json!({"views": [{"kind": "icon", "name": "sun"}, {"kind": "icon", "name": "zxqv"}]});
    assert_eq!(sketch::card(&two).unwrap()["view"]["name"], "sun", "the one that has a drawing is shown");
    assert!(sketch::card(&json!({"views": [{"kind": "icon", "name": "zxqv"}]})).is_err());
    assert_eq!(sketch::card(&json!({"view": {"kind": "pie", "items": [["a", 1], ["b", 2]]}})).unwrap()["view"]["kind"], "bars");
    for bad in [json!({}), json!({"view": {"kind": "pie", "items": []}}), json!({"title": "x"}), json!({"view": {"kind": "bars", "items": [["a", "many"]]}}), json!({"view": {"kind": "table"}})] {
        assert!(sketch::card(&bad).is_err(), "{bad}");
    }
}

/// The layouts are measured in Segoe and written in General Sans: with real words nothing overlaps and nothing sticks out.
#[test]
fn words_fit_their_boxes() {
    let tools = tools().unwrap();
    let words = ["Customer asks for a refund within the first week", "Größe prüfen", "WWWWWWWWWWWWWWWWWWWW", "Mmmmmmmm mmmmmmmm", "Read the mail, then answer it by noon", "日本語のテキスト", "Is it broken?", "Yes", "Wait until Monday, 9:30", "naïve café & Co. (25%)"];
    for way in ["down", "right"] {
        for shape in ["rect", "diamond", "ellipse"] {
            let nodes: Vec<Value> = words.iter().map(|w| json!({"text": w, "shape": shape})).collect();
            let items = sketch::flow(&json!({"way": way, "nodes": nodes, "links": [[0, 1, "yes"], [0, 2, "no"], [1, 3], [2, 4], [3, 5], [4, 6, "again and again"], [6, 0]]}), 1.0, 1.0, false).unwrap();
            apart(&items);
            for o in items.iter().filter(|o| o.area.is_some()) {
                let (a, text) = (o.area.unwrap(), o.text.as_deref().unwrap());
                // how far the longest line sticks out, in the font Python used and in ours
                let out = [true, false].map(|plain| {
                    let face = tools.face(16.0, SEMIBOLD, plain).unwrap();
                    let (rows, high) = (text.split('\n').count() as f64, if plain { 21.3 } else { face.height() }); // that of Segoe
                    text.split('\n').enumerate().map(|(i, row)| {
                        let y = ((i as f64 - (rows - 1.0) / 2.0).abs() + 0.4) * high; // the corner of the line that is farthest out
                        let half = (a.3 - a.1) / 2.0;
                        tools.wide(&face, row) - (a.2 - a.0) * match shape { "diamond" => 1.0 - y / half, "ellipse" => (1.0 - (y / half).powi(2)).max(0.0).sqrt(), _ => 1.0 }
                    }).fold(0.0, f64::max)
                });
                assert!(out[1] <= out[0].max(2.0), "{shape} {text:?} sticks out {:.0}, in Python {:.0}", out[1], out[0]);
                assert!(shape == "ellipse" || out[1] == 0.0, "{shape} {text:?} sticks out {:.0}", out[1]);
            }
        }
    }
}

#[test]
fn a_question_is_asked_once() {
    let items = sketch::flow(&json!({"nodes": ["Start", "Is the proof approved?", {"text": "Approved?", "shape": "diamond"}, "Print", "Back to design"], "links": [[0, 1], [1, 2], [2, 3, "yes"], [2, 4, "no"]]}), 1.0, 1.0, false).unwrap();
    let nodes: Vec<(&str, String)> = items.iter().filter(|i| i.node.is_some()).map(|i| (i.t, i.text.clone().unwrap_or_default().replace('\n', " "))).collect();
    assert_eq!(nodes, [("rect", "Start".to_string()), ("diamond", "Is the proof approved?".into()), ("rect", "Print".into()), ("rect", "Back to design".into())]);
    // a question with two ways out is a diamond, also when the model forgot to say so. One with a single way on stays as it is
    let items = sketch::flow(&json!({"nodes": ["In stock?", "Send", "Tell them", "All fine?"], "links": [[0, 1, "yes"], [0, 2, "no"], [1, 3]]}), 1.0, 1.0, false).unwrap();
    assert_eq!(items.iter().filter(|i| i.t == "diamond").count(), 1);
}
