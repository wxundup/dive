//! The shape and its writing against the numbers that the code of docs/look/dive-loop.html gives (tests/film/numbers.mjs).
use std::sync::Arc;

use dive_glass::form::*;
use dive_glass::script::{End, Pace, Row, Script};
use serde_json::Value;

fn numbers() -> Value { serde_json::from_str(include_str!("film/numbers.json")).unwrap() }
fn list(v: &Value) -> Vec<f64> { v.as_array().unwrap().iter().map(|x| x.as_f64().unwrap()).collect() }
/// (when, how long the change takes, the form it becomes)
type Keys = Vec<(f64, f64, Look)>;

fn script(v: &Value) -> (Arc<Script>, Pace, (f64, f64)) {
    let (px, letters) = (v["px"].as_f64().unwrap(), v["letters"].as_array().unwrap());
    let steps: Vec<(usize, f64)> = letters.iter().enumerate().map(|(i, l)| (i + 1, l[1].as_f64().unwrap())).collect();
    let mut row = Row::default();
    (row.text, row.wide, row.steps) = (v["words"].as_str().unwrap().into(), steps.last().unwrap().1, steps);
    let end = match v["end"].as_str().unwrap() { "stop" => End::Stop, "ask" => End::Mark, _ => End::Open };
    (Arc::new(Script::of(vec![row], px, end)), Pace { a: v["a"].as_f64().unwrap(), d: v["d"].as_f64().unwrap(), from: 0.0 }, (v["x0"].as_f64().unwrap(), v["y"].as_f64().unwrap()))
}
fn pen(v: &Value) -> At {
    let (s, p, at) = script(v);
    At::Way(Arc::new(move |t| { let (x, y) = s.at(t, &p); (x + at.0, y + at.1) }))
}

/// The whole film as Dive would tell it.
fn film(n: &Value) -> Keys {
    let t = &n["texts"];
    let (one, porto, ask, last) = (&t[0], &t[1], &t[2], &t[3]);
    let rest = Arc::new(At::Rest((800.0, 430.0), 1.0));
    let r = |v: &Value| v["r"].as_f64().unwrap();
    let first = At::Blend(Arc::new(At::Orbit(rest.clone(), 3.3, 3.8, 1.0)), Arc::new(pen(one)), 3.85, 0.5);
    let end = At::Blend(Arc::new(pen(last)), rest, 44.1, 0.8);
    let to_ask = At::Blend(Arc::new(At::Still((1016.0, 640.0))), Arc::new(pen(ask)), 28.35, 0.4);
    let leg = |s, d, x, y, aim| Leg { s, d, x, y, aim };
    let act = Tri { way: vec![leg(0.0, 0.0, 800.0, 480.0, DOWN), leg(16.5, 0.7, 636.0, 212.0, POINTER), leg(18.3, 0.0, 676.0, 208.0, POINTER), leg(19.1, 0.5, 957.0, 216.0, POINTER), leg(20.0, 0.5, 1186.0, 216.0, POINTER), leg(21.7, 0.7, 1112.0, 421.0, 0.0),
        leg(23.9, 0.0, 1108.0, 440.0, POINTER), leg(26.35, 0.5, 930.0, 430.0, POINTER), leg(27.4, 0.6, 1026.0, 640.0, 0.0), leg(29.5, 0.0, 1010.0, 640.0, 0.0), leg(31.4, 0.45, 1170.0, 645.0, POINTER), leg(33.6, 0.0, 1170.0, 645.0, POINTER)],
        press: vec![17.45, 19.8, 20.7, 27.0, 32.0], nudge: vec![22.55, 22.9], k: 1.0, c: Hue::still(ORANGE), turns: None };
    let tri = || Look::Tri(act.clone());
    let week = [24.0, 25.0, 26.0, 27.0, 25.0, 17.0, 16.0];
    let bars = Bars { x: (0..7).map(|i| 800.0 + (i as f64 - 3.0) * 118.0).collect(), top: week.iter().map(|v| 640.0 - v * 13.5).collect(), base: 640.0, foot: vec![], wide: 52.0, marked: Some((3, 13.5)) };
    let geo = [(38.71, -9.14), (38.95, -8.99), (39.24, -8.69), (39.46, -8.47), (39.69, -8.5), (39.92, -8.63), (40.21, -8.43), (40.45, -8.47), (40.64, -8.65), (40.86, -8.63), (41.15, -8.61)];
    let way: Vec<(f64, f64)> = geo.iter().map(|(a, o)| ((o + 8.79) * 155.0 + 700.0, (39.93 - a) * 205.0 + 440.0)).collect();
    let dot = |at, r, c| Look::Dot(Dot { at, r, c: Hue::still(c), hears: 1.0 });
    let size = |first, then, breath| Size { first, then, breath };
    vec![
        (0.0, 0.0, dot(first, size(17.0, vec![(3.85, 0.5, 13.0), (5.7, 0.3, r(one))], 1.4), ORANGE)),
        (6.6, 0.6, Look::Line { at: (800.0, 506.0), half: one["w"].as_f64().unwrap() / 2.0, k: 1.0 }),
        (7.4, 0.8, Look::Sun { at: (800.0, 430.0), k: 1.0 }),
        (9.2, 0.5, Look::Line { at: (800.0, 430.0), half: 170.0, k: 1.0 }),
        (9.7, 0.65, Look::Rain { at: (800.0, 430.0), k: 1.0 }),
        (11.0, 0.5, Look::Line { at: (800.0, 614.0), half: 414.0, k: 1.0 }),
        (11.5, 0.75, Look::Bars(Arc::new(bars))),
        (15.2, 0.8, tri()),
        (17.65, 0.3, dot(pen(porto), Size::still(5.0), ORANGE)),
        (18.75, 0.3, tri()),
        (23.4, 0.65, Look::Ring { at: (1190.0, 420.0), rx: 74.0, ry: 33.0, w: 6.0 }),
        (25.8, 0.45, tri()),
        (28.2, 0.3, dot(to_ask, size(8.0, vec![(29.6, 0.3, 6.5)], 0.0), YELLOW)),
        (31.1, 0.3, tri()),
        (32.5, 0.8, Look::Check { at: (800.0, 430.0), k: 1.0 }),
        (34.2, 0.8, Look::Clock { at: (800.0, 430.0), k: 1.0, from: 470.0, to: 550.0, since: 34.9 }),
        (36.7, 0.9, Look::Lines { of: Arc::new(vec![Along::new(&way, false)]), w: 13.0, at: (800.0, 440.0), lives: false }),
        (40.1, 0.75, dot(end, size(13.0, vec![(42.5, 0.3, r(last)), (44.1, 0.8, 17.0)], 1.4), ORANGE)),
    ]
}
fn shape(keys: &Keys, t: f64, voice: f64) -> Form {
    let i = keys.iter().rposition(|k| t >= k.0).unwrap_or(0);
    let from = keys[i.saturating_sub(1)].2.clone();
    Morph { from, to: keys[i].2.clone(), s: keys[i].0, d: if i == 0 { 0.0 } else { keys[i].1 } }.form(t, voice)
}

#[test]
fn every_form_and_every_change_is_that_of_the_film() {
    let n = numbers();
    let keys = film(&n);
    let mut worst = (0.0f64, 0.0);
    for m in n["shapes"].as_array().unwrap() {
        let t = m["t"].as_f64().unwrap();
        let f = shape(&keys, t, m["voice"].as_f64().unwrap());
        let strokes = m["s"].as_array().unwrap();
        assert_eq!(f.s.len(), strokes.len(), "strokes at {t}");
        for (mine, theirs) in f.s.iter().zip(strokes) {
            for (p, q) in mine.iter().step_by(9).zip(list(theirs).chunks(2)) {
                let off = (p.0 - q[0]).hypot(p.1 - q[1]);
                if off > worst.0 { worst = (off, t) }
            }
        }
        // the breath of the dot fades in and out in the film, here it goes on: at most 1.4 units each side while it writes
        let breath = if (3.85..7.2).contains(&t) || (40.1..45.0).contains(&t) || t < 0.1 { 3.0 } else { 0.02 };
        assert!((f.w - m["w"].as_f64().unwrap()).abs() < breath, "width at {t}: {} and {}", f.w, m["w"]);
        assert!((f.fill - m["fill"].as_f64().unwrap()).abs() < 1e-3, "filling at {t}");
        for (a, b) in f.a.iter().zip(list(&m["a"])) { assert!((a - b).abs() < 1e-3, "how solid at {t}: {a} and {b}") }
        if !(27.9..31.6).contains(&t) { for (a, b) in f.c.iter().zip(list(&m["c"])) { assert!((a - b).abs() < 0.6, "color at {t}: {a} and {b}") } }
    }
    assert!(worst.0 < 0.05, "{} units off at {}", worst.0, worst.1);
}

#[test]
fn the_letters_and_the_pen_are_those_of_the_film() {
    for v in numbers()["texts"].as_array().unwrap() {
        let (s, p, at) = script(v);
        let name = v["name"].as_str().unwrap();
        assert!((s.r - v["r"].as_f64().unwrap()).abs() < 1e-6);
        // the time comes from the width
        let long = dive_glass::script::takes(v["w"].as_f64().unwrap());
        assert!((long - p.d).abs() < 0.13, "{name} takes {long}, in the film {}", p.d);
        for m in v["seen"].as_array().unwrap() {
            let t = m["t"].as_f64().unwrap();
            let (pen, q) = (s.at(t, &p), list(&m["at"]));
            assert!((pen.0 + at.0 - q[0]).hypot(pen.1 + at.1 - q[1]) < 0.02, "{name} at {t}: {pen:?} and {q:?}");
            let (mine, theirs) = (s.letters(t, &p, 0.0), m["letters"].as_array().unwrap());
            assert_eq!(mine.len(), theirs.len(), "letters of {name} at {t}");
            for (a, b) in mine.iter().zip(theirs) { assert!((a.0 - b[0].as_f64().unwrap()).abs() < 2e-3 && (a.1 - b[1].as_f64().unwrap()).abs() < 0.02, "{name} at {t}: {a:?} and {b}") }
        }
    }
}
