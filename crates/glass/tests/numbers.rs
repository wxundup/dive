//! Numbers on made-up windows, drawn in memory: none covers another one, they count the way people read, and GLASS_SHOTS keeps the pictures to look at.
use dive_glass::numbers::*;
use dive_glass::sketch::Area;
use dive_glass::surface::{Color, Paint, Plate, REGULAR, tools};
use dive_types::Picture;

const W: f64 = 1280.0;
const H: f64 = 760.0;

struct Theme {
    paper: Color,
    ink: Color,
    line: Color,
}
/// A mail app with a tight tool bar, a list, a text with links and a task bar: what is hard to label.
fn window(s: f64) -> Vec<(Area, &'static str)> {
    let mut out: Vec<(Area, &str)> = vec![];
    let mut add = |x: f64, y: f64, w: f64, h: f64, name: &'static str| out.push(((x * s, y * s, (x + w) * s, (y + h) * s), name));
    for (i, name) in ["File", "Edit", "View", "Insert", "Format", "Tools", "Window", "Help"].iter().enumerate() {
        add(8.0 + 52.0 * i as f64, 4.0, 48.0, 22.0, name);
    }
    for i in 0..26 {
        add(8.0 + 26.0 * i as f64, 32.0, 24.0, 24.0, "");
    }
    for (i, name) in ["Inbox", "Starred", "Snoozed", "Sent", "Drafts", "All mail", "Spam", "Bin", "Work", "Travel"].iter().enumerate() {
        add(8.0, 70.0 + 26.0 * i as f64, 170.0, 26.0, name);
    }
    for i in 0..18 {
        add(196.0, 70.0 + 34.0 * i as f64, 18.0, 18.0, "");
        add(222.0, 66.0 + 34.0 * i as f64, 420.0, 34.0, ["Ana Kovac   The photos from Sunday", "City library   Two books are due on Friday", "Tom   Lunch?"][i % 3]);
    }
    for (i, (x, w, name)) in [(700.0, 84.0, "see the map"), (830.0, 60.0, "timetable"), (700.0, 120.0, "how to get there"), (900.0, 40.0, "here"), (948.0, 40.0, "there"), (700.0, 70.0, "tickets")].into_iter().enumerate() {
        add(x, 120.0 + 18.0 * (i / 2) as f64, w, 16.0, name);
    }
    add(690.0, 200.0, 560.0, 380.0, "Your answer");
    add(690.0, 600.0, 90.0, 34.0, "Send");
    add(790.0, 600.0, 90.0, 34.0, "Discard");
    add(1180.0, 0.0, 32.0, 28.0, "-");
    add(1212.0, 0.0, 32.0, 28.0, "o");
    add(1244.0, 0.0, 36.0, 28.0, "x");
    for i in 0..12 {
        add(330.0 + 44.0 * i as f64, 716.0, 40.0, 40.0, "");
    }
    out
}
fn paint(p: &Paint, all: &[(Area, &str)], t: &Theme, s: f64) -> windows::core::Result<()> {
    let face = tools()?.face(13.0 * s, REGULAR, true)?;
    for (a, name) in all {
        p.rounded((a.0 + 0.5, a.1 + 0.5, a.2 - 0.5, a.3 - 0.5), 3.0, None, Some((t.line, 1.0)))?;
        if name.is_empty() {
            let q = (a.2 - a.0) * 0.28;
            p.rounded((a.0 + q, a.1 + q, a.2 - q, a.3 - q), 2.0, None, Some((t.ink, 1.6 * s)))?;
        } else {
            let wide = p.tools.wide(&face, name);
            let x = if a.2 - a.0 > 150.0 * s { a.0 + 10.0 * s + wide / 2.0 } else { (a.0 + a.2) / 2.0 };
            p.say(&face, name, x, (a.1 + a.3) / 2.0 + 4.5 * s, t.ink)?;
        }
    }
    Ok(())
}
fn save(name: &str, p: &Picture) {
    if let Ok(to) = std::env::var("GLASS_SHOTS") {
        image::save_buffer(format!("{to}/{name}.png"), &p.rgb, p.w as u32, p.h as u32, image::ExtendedColorType::Rgb8).unwrap();
    }
}
const LIGHT: Theme = Theme { paper: Color(252, 252, 252, 255), ink: Color(40, 42, 46, 255), line: Color(222, 224, 228, 255) };
const DARK: Theme = Theme { paper: Color(30, 31, 34, 255), ink: Color(225, 226, 230, 255), line: Color(62, 64, 70, 255) };
fn picture(name: &str, t: &Theme, s: f64, over: impl Fn(&Paint) -> windows::core::Result<()>) {
    let mut blank = Picture::new((W * s) as usize, (H * s) as usize);
    blank.rgb.chunks_exact_mut(3).for_each(|c| c.copy_from_slice(&[t.paper.0, t.paper.1, t.paper.2]));
    let plate = Plate::new(&blank).unwrap();
    plate.draw(0.0, 0.0, |p| paint(p, &window(s), t, s).and_then(|_| over(p))).unwrap();
    save(name, &plate.picture());
}

#[test]
fn labels_keep_apart() {
    for s in [1.0, 1.5, 2.0] {
        let all = window(s);
        let areas: Vec<Area> = all.iter().map(|a| a.0).collect();
        let sorted: Vec<Area> = order(&areas).into_iter().map(|i| areas[i]).collect();
        let tags = place(&sorted, (0.0, 0.0, W * s, H * s), s);
        let shown: Vec<&Tag> = tags.iter().flatten().collect();
        assert_eq!(shown.len(), areas.len(), "all of them have room here");
        assert_eq!(shown.iter().map(|t| t.n).collect::<Vec<_>>(), (1..=shown.len() as u32).collect::<Vec<_>>());
        for (i, a) in shown.iter().enumerate() {
            assert!(a.area.0 >= 0.0 && a.area.1 >= 0.0 && a.area.2 <= W * s && a.area.3 <= H * s, "{a:?} is cut off");
            for b in &shown[i + 1..] {
                assert!(a.area.2 <= b.area.0 || b.area.2 <= a.area.0 || a.area.3 <= b.area.1 || b.area.3 <= a.area.1, "{a:?} covers {b:?}");
            }
        }
        // near what it stands for
        for (tag, a) in tags.iter().zip(&sorted) {
            let t = tag.as_ref().unwrap().area;
            assert!(t.0 <= a.2 + 2.0 && t.2 >= a.0 - 2.0 && t.1 <= a.3 + 2.0 && t.3 >= a.1 - 2.0, "{t:?} is far from {a:?}");
        }
        for (name, theme) in [("light", &LIGHT), ("dark", &DARK)] {
            let tags: Vec<Tag> = tags.iter().flatten().cloned().collect();
            picture(&format!("numbers-{name}-{s}"), theme, s, |p| draw_tags(p, &tags, s));
        }
    }
}
#[test]
fn too_many_wait_for_the_next_turn() {
    let tight: Vec<Area> = (0..400).map(|i| { let (x, y) = (f64::from(i % 40) * 9.0, f64::from(i / 40) * 9.0); (x, y, x + 9.0, y + 9.0) }).collect();
    let tags = place(&tight, (0.0, 0.0, 360.0, 90.0), 1.0);
    let shown = tags.iter().flatten().count();
    assert!((20..200).contains(&shown), "{shown}");
}
#[test]
fn people_read_in_rows() {
    // the second is a little lower, but stands beside the first. A tall panel is no row
    let a = [(100.0, 14.0, 140.0, 34.0), (0.0, 10.0, 40.0, 30.0), (50.0, 60.0, 90.0, 80.0), (0.0, 58.0, 40.0, 78.0), (200.0, 0.0, 400.0, 600.0), (10.0, 300.0, 50.0, 320.0)];
    assert_eq!(order(&a), [1, 0, 4, 3, 2, 5]);
}
#[test]
fn the_grid_is_seen_at_every_size() {
    let mut a = (0.0, 0.0, W, H);
    assert_eq!(ninth((0.0, 0.0, 90.0, 60.0), 6), (60.0, 20.0, 90.0, 40.0));
    for (i, n) in [5, 1, 9, 5].into_iter().enumerate() {
        for (name, theme) in [("light", &LIGHT), ("dark", &DARK)] {
            picture(&format!("grid-{name}-{i}"), theme, 1.0, |p| draw_grid(p, a, (i > 0).then_some((300.0, 180.0)), 1.0));
        }
        a = ninth(a, n);
    }
}
