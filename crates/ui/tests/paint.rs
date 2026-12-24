//! The base: movement, lines of text, the paths of icons.
mod common;
use dive_ui::icons::ICONS;
use dive_ui::paint::*;

#[test]
fn easing_as_in_css() {
    for (e, want) in [(Ease(0.42, 0.0, 0.58, 1.0), [0.1292, 0.5, 0.8708]), (EASE_OUT, [0.3786, 0.6849, 0.9069])] {
        for (x, y) in [0.25, 0.5, 0.75].into_iter().zip(want) {
            assert!((e.at(x) - y).abs() < 0.002, "{e:?} {x} {}", e.at(x));
        }
    }
    assert_eq!((SETTLE.at(-1.0), SETTLE.at(0.0), SETTLE.at(1.0), SETTLE.at(9.0)), (0.0, 0.0, 1.0, 1.0));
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
