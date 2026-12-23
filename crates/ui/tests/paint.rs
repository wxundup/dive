//! The base: movement, lines of text, the paths of icons, colors, shadows.
mod common;
use dive_ui::icons::ICONS;
use dive_ui::paint::*;

#[test]
fn easing_as_in_css() {
    for (e, want) in [(EASE_IN_OUT, [0.1292, 0.5, 0.8708]), (EASE_OUT, [0.3786, 0.6849, 0.9069])] {
        for (x, y) in [0.25, 0.5, 0.75].into_iter().zip(want) {
            assert!((e.at(x) - y).abs() < 0.002, "{e:?} {x} {}", e.at(x));
        }
    }
    assert_eq!((SETTLE.at(-1.0), SETTLE.at(0.0), SETTLE.at(1.0), SETTLE.at(9.0)), (0.0, 0.0, 1.0, 1.0));
}
#[test]
fn springs_do_not_depend_on_how_often_they_are_asked() {
    for p in [Pull { stiffness: 400.0, damping: 30.0, mass: 1.0 }, Pull { stiffness: 550.0, damping: 45.0, mass: 0.7 }, Pull { stiffness: 100.0, damping: 20.0, mass: 1.0 }, Pull { stiffness: 50.0, damping: 40.0, mass: 1.0 }] {
        let mut s = Spring::at_rest(30.0);
        s.send(400.0, p, 0.0);
        // the same worked out in very small steps
        let (mut x, mut v) = (30.0, 0.0);
        for n in 1..=100_000 {
            v += (p.stiffness * (400.0 - x) - p.damping * v) / p.mass * 5e-6;
            x += v * 5e-6;
            if n % 20_000 == 0 {
                let at = s.at(n as f64 * 0.005);
                assert!((at.0 - x).abs() < 0.05 && (at.1 - v).abs() < 2.0, "{p:?} {n}: {at:?}, not {x} {v}");
            }
        }
        // sent elsewhere on its way it goes on from where it is, as fast as it is
        let was = s.at(60.0);
        s.send(100.0, p, 60.0);
        let is = s.at(60.0);
        assert!((was.0 - is.0).abs() < 1e-6 && (was.1 - is.1).abs() < 1e-6);
        assert_eq!(s.step(5000.0), 100.0);
        assert!(s.still);
    }
}
fn pieces(s: &str) -> Vec<Piece> {
    s.split_inclusive(' ').flat_map(|w| {
        let word = w.trim_end();
        let mut out: Vec<Piece> = word.chars().map(|_| Piece { w: 10.0, len: 1, ends: false, space: false, newline: false }).collect();
        if w.len() > word.len() {
            out.push(Piece { w: 10.0, len: 1, ends: true, space: true, newline: false });
        }
        out
    }).collect()
}
#[test]
fn lines_break_where_the_page_breaks_them() {
    let lines = |s: &str, room, pretty| break_lines(&pieces(s), room, pretty).into_iter().map(|(a, b)| s[a..b].to_string()).collect::<Vec<_>>();
    assert_eq!(lines("one two three", 80.0, false), ["one two", "three"]);
    // a space at the end may stick out
    assert_eq!(lines("one two three", 70.0, false), ["one two", "three"]);
    assert_eq!(lines("abcdefghij kl", 40.0, false), ["abcd", "efgh", "ij", "kl"], "a word that is too long is cut");
    assert_eq!(lines("aaaa bbbb c d", 110.0, false), ["aaaa bbbb c", "d"]);
    assert_eq!(lines("aaaa bbbb c d", 110.0, true), ["aaaa bbbb", "c d"], "no short word alone in the last line");
    assert_eq!(break_lines(&[], 50.0, true), [(0, 0)]);
}
#[test]
fn every_icon_is_a_path() {
    for (name, d) in ICONS {
        let all = svg_steps(d);
        assert!(matches!(all.first(), Some(Step::Start(..))) && all.len() > 3, "{name}");
        for s in all {
            let ends = match s {
                Step::Start(x, y) | Step::Line(x, y) | Step::Curve(_, _, _, _, x, y) | Step::Arc(_, _, _, _, _, x, y) => [x, y],
                Step::Close => continue,
            };
            assert!(ends.iter().all(|v| (-1.0..=257.0).contains(v)), "{name}: {ends:?}");
        }
    }
    // written as short as SVG allows
    assert_eq!(svg_steps("M1.5.5h2v-3l-1-1a2,2,0,01.5.5Z"), [Step::Start(1.5, 0.5), Step::Line(3.5, 0.5), Step::Line(3.5, -2.5), Step::Line(2.5, -3.5), Step::Arc(2.0, 2.0, 0.0, false, true, 3.0, -3.0), Step::Close]);
}
#[test]
fn text_is_cut_and_measured() {
    common::fonts();
    let p = Paint::new(true).unwrap();
    let t = Type::new(Face::Strong, 15.0);
    let long = p.text("What does the second email say and does it need a reply", t, 120.0, ONE);
    assert!(long.clipped && long.lines.len() == 1 && long.w <= 120.0);
    let all = p.text("What does the second email say and does it need a reply", t, 120.0, ALL);
    assert!(!all.clipped && all.lines.len() >= 3 && all.lines.iter().all(|l| l.w <= 120.0));
    assert!((all.h - all.lines.len() as f32 * all.line).abs() < 0.01);
    // a place, and back
    let one = p.text("a\u{1f44d}bc", t, f32::INFINITY, ONE);
    for i in [0, 1, 3, 4, 5] {
        assert_eq!(one.index(one.caret(i).0 + 0.1, 0.0), i);
    }
    assert_eq!(one.part(1, 4), "\u{1f44d}b");
}
#[test]
fn shadow_is_as_soft_as_asked() {
    let p = Paint::new(true).unwrap();
    // large and small, on a sharp screen too: half as dark at the edge of a straight side, gone three times its softness away
    for scale in [1.0, 1.5] {
        for (w, h) in [(300.0, 200.0), (120.0, 90.0)] {
            let s = p.picture((400.0 * scale) as u32, (300.0 * scale) as u32, scale, |c| c.shadow(Rect::new(50.0, 50.0, w, h), 24.0, 0.0, 24.0, rgb(0).alpha(0.8))).unwrap();
            let at = |x: f32, y: f32| s.at((x * scale) as u32, (y * scale) as u32)[3] as f32 / 255.0;
            let middle = 50.0 + h / 2.0;
            assert!((at(50.0 + w / 2.0, middle) - 0.8).abs() < 0.03, "{w} {}", at(50.0 + w / 2.0, middle));
            assert!((at(50.0, middle) - 0.4).abs() < 0.03, "{w} {}", at(50.0, middle));
            assert!((at(50.0 - 12.0, middle) - 0.8 * 0.1587).abs() < 0.03, "{}", at(38.0, middle));
            assert!(at(12.0, middle) < 0.01);
            // the same on both sides
            assert!((at(50.0 - 12.0, middle) - at(50.0 + w + 11.5, middle)).abs() < 0.03);
        }
    }
}
#[test]
fn faded_things_do_not_show_through_each_other() {
    let p = Paint::new(true).unwrap();
    let s = p.picture(20, 20, 1.0, |c| c.fade(0.5, |c| {
        c.fill(Rect::new(0.0, 0.0, 20.0, 20.0), 0.0, rgb(0xff0000));
        c.fill(Rect::new(0.0, 0.0, 20.0, 20.0), 0.0, rgb(0x0000ff));
    })).unwrap();
    let [r, g, b, a] = s.at(10, 10);
    assert!(r < 3 && g < 3 && (125..=130).contains(&b.max(a).min(a)), "{r} {g} {b} {a}");
}
