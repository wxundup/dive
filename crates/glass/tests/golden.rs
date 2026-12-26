//! The same answers as when they were last recorded. The first ones came from the Python version, on the inputs of tests/golden/glass.py.
//! RECORD=1 cargo test -p dive-glass --test golden records them again. Look at the differences first.
use dive_glass::sketch::{self, Area, Item, Spot};
use dive_glass::{dice::Random, glass, surface};
use dive_types::{Fault, Value, json};

fn load(name: &str) -> Vec<Value> {
    serde_json::from_str(&std::fs::read_to_string(format!("{}/tests/golden/{name}.json", env!("CARGO_MANIFEST_DIR"))).unwrap()).unwrap()
}
fn f(v: &Value) -> f64 { v.as_f64().unwrap() }
fn spot(v: &Value) -> Spot { (f(&v[0]), f(&v[1])) }
fn spots(v: &Value) -> Vec<Spot> { v.as_array().unwrap().iter().map(spot).collect() }
fn area(v: &Value) -> Area { (f(&v[0]), f(&v[1]), f(&v[2]), f(&v[3])) }
fn item(v: &Value) -> Item {
    let all = ["rect", "ellipse", "diamond", "triangle", "arrow", "line", "path", "text"];
    Item { t: all.into_iter().find(|t| v["t"] == *t).unwrap(), color: v["color"].clone(), fill: v["fill"].clone(), size: f(&v["size"]), text: v["text"].as_str().map(Into::into), area: v["box"].is_array().then(|| area(&v["box"])), points: spots(&v["points"]),
        node: v["node"].as_u64().map(|n| n as usize), link: v["link"].is_array().then(|| (v["link"][0].as_u64().unwrap() as usize, v["link"][1].as_u64().unwrap() as usize)), bent: v["bent"] == true, seg: v["seg"].as_u64().unwrap() as usize }
}
fn items(v: &Value) -> Vec<Item> { v.as_array().unwrap().iter().map(item).collect() }
fn show(o: &Item) -> Value {
    json!({"t": o.t, "color": o.color, "fill": o.fill, "size": o.size, "text": o.text, "box": o.area, "points": o.points, "node": o.node, "link": o.link, "bent": o.bent, "seg": o.seg})
}
fn mark(m: &glass::Mark) -> Value {
    json!({"shape": m.shape, "box": m.area, "points": m.points, "color": m.color, "text": m.text, "wide": m.wide, "fill": m.fill, "within": m.within, "paper": m.paper, "corners": m.corners, "plain": m.plain, "size": m.size, "halo": m.halo, "left": m.left})
}
/// 3 and 3.0 are the same. Everything else has to be equal, numbers to the last digit. A Mac has another sine, whose last digits differ.
fn same(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => x.as_f64() == y.as_f64() || cfg!(target_os = "macos") && (f(a) - f(b)).abs() < 1e-9,
        (Value::Array(x), Value::Array(y)) => x.len() == y.len() && x.iter().zip(y).all(|(a, b)| same(a, b)),
        (Value::Object(x), Value::Object(y)) => x.len() == y.len() && x.iter().all(|(k, v)| y.get(k).is_some_and(|w| same(v, w))),
        _ => a == b,
    }
}

#[test]
fn as_python() {
    sketch::RULER.set(|text, size| size * text.chars().map(|c| 3 + c as u32 % 7).sum::<u32>() as f64 / 10.0);
    let all = load("glass");
    let (mut bad, mut now) = (0, all.clone());
    for (i, c) in all.iter().enumerate() {
        let a = |i: usize| &c["in"][i];
        let n = |i: usize| c["in"][i].as_u64().unwrap() as usize;
        let list = |o: Vec<Item>| Value::from(o.iter().map(show).collect::<Vec<_>>());
        let got: Result<Value, Fault> = match c["f"].as_str().unwrap() {
            "lines" => Ok(json!(sketch::lines(a(0).as_str().unwrap(), n(1)))),
            "wrap" => Ok(json!(glass::wrap(a(0).as_str().unwrap(), n(1)))),
            "number" => sketch::number(a(0), a(1).as_str().unwrap()).map(|v| json!(v)),
            "clean" => sketch::clean(a(0).as_array().unwrap(), f(a(1))).map(list),
            "flow" => sketch::flow(a(0), f(a(1)), f(a(2)), a(3) == true).map(list),
            "marks" => Ok(sketch::marks(&items(a(0)), f(a(1)), a(2) == true).iter().map(mark).collect()),
            "bounds" => Ok(json!(sketch::bounds(&items(a(0))))),
            "fit" => Ok(list(sketch::fit(&items(a(0)), area(a(1)), f(a(2))))),
            "corners" => Ok(json!(items(a(0)).iter().map(sketch::corners).collect::<Vec<_>>())),
            "excalidraw" => Ok(json!(sketch::excalidraw(&items(a(0)), f(a(1)), Some(&mut Random::from_int(a(2).as_u64().unwrap())), a(3) == true))),
            "card" => sketch::card(a(0)),
            "rounded" => Ok(json!(glass::rounded(f(a(0)), f(a(1)), f(a(2)), f(a(3)), f(a(4))))),
            "smooth" => Ok(json!(glass::smooth(&spots(a(0)), n(1)))),
            "ease" => Ok(json!(glass::ease(f(a(0))))),
            "ink" => { let k = glass::ink(a(0).as_str()); Ok(json!([k.0, k.1, k.2, k.3, k.lightness()])) }
            "random" => { let mut r = a(0).as_u64().map_or_else(|| Random::new(f(a(0))), Random::from_int); Ok(json!([r.random(), r.uniform(-3.0, 8.0), r.below(36), 1 + r.below((1 << 31) - 1), r.random()])) }
            other => panic!("{other}"),
        };
        let fine = match &got {
            Ok(v) => c.get("ok").is_some_and(|w| same(v, w)),
            Err(e) => c.get("error").is_some_and(|w| w.is_null() || *w == e.to_string()),
        };
        if !fine {
            bad += 1;
            match &got { Ok(v) => now[i]["ok"] = v.clone(), Err(e) => now[i]["error"] = json!(e.to_string()) }
            if bad <= 5 {
                let cut = |s: String| s.chars().take(400).collect::<String>();
                println!("{} {}\n  now    {}\n  before {}", c["f"], cut(c["in"].to_string()), cut(format!("{got:?}")), cut(c.get("ok").or(c.get("error")).unwrap().to_string()));
            }
        }
    }
    if std::env::var_os("RECORD").is_some() { return std::fs::write(format!("{}/tests/golden/glass.json", env!("CARGO_MANIFEST_DIR")), Value::from(now).to_string()).unwrap() }
    assert_eq!(bad, 0, "of {}", all.len());
}

#[test]
fn widths_are_close_to_those_of_qt() {
    for c in load("widths") {
        let (text, size, qt) = (c[0].as_str().unwrap(), f(&c[1]), f(&c[2]));
        let own = surface::width(text, size);
        // the letters of a Mac are wider than those of Windows, and room has to be made for them
        let (least, most) = if cfg!(target_os = "macos") { (0.96, 1.17) } else { (0.96, 1.04) };
        assert!(qt * least - 0.5 <= own && own <= qt * most + 0.5, "{text:?} at {size}: {own} here, {qt} in Qt");
    }
}
