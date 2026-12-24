//! The character: where the bar goes around it, being carried, what it does by itself, how it comes and goes.
mod common;
use common::*;
use dive_types::{Value, json};
use dive_ui::app::{Cursor, Held, PIP, View};
use dive_ui::pip::{Act, LEAVES, Look, Mood, Pip, Pose, Want, WEARS};
use dive_ui::stage::Stage;
use std::collections::HashSet;
use std::mem::discriminant;

fn want<'a>(mood: Mood, look: &'a Look, held: bool, calm: bool) -> Want<'a> {
    Want { mood, look, held, level: 0.0, calm, speed: (0.0, 0.0), mouse: None }
}
/// Plays it for so long, and gives every pose.
fn play(p: &mut Pip, at: &mut f64, ms: f64, w: &Want) -> Vec<Pose> {
    let end = *at + ms;
    let mut out = vec![];
    while *at < end {
        p.step(*at, w);
        out.push(p.pose);
        *at += 8.0;
    }
    out
}
fn on_screen(w: f32, h: f32, spot: (f32, f32)) -> Stage {
    let mut s = Stage::new(true, (w, h), START * 1000.0);
    s.app.spot = spot;
    s.send(settings(json!({})));
    s.send(json!({"type": "listening", "on": true, "problem": null}));
    s.send(json!({"type": "history", "tasks": tasks()}));
    st(&mut s, "idle", "", json!({}));
    s.go(1000.0);
    s.calls();
    s
}
#[test]
fn the_bar_opens_to_where_there_is_room() {
    let (w, h) = (1280.0, 800.0);
    for x in [42.0, 150.0, 640.0, 1130.0, 1238.0] {
        for y in [9.0, 300.0, 600.0, 732.0] {
            let mut s = on_screen(w, h, (x, y));
            for (name, view) in [("bar", View::Bar), ("ask", View::Ask), ("card", View::Card), ("peek", View::Peek), ("panel", View::Panel), ("settings", View::Panel)] {
                match name {
                    "bar" => st(&mut s, "working", "Write a long shopping list in Notepad", json!({"running": true, "kind": "type"})),
                    "ask" => st(&mut s, "asking", "Permanently deletes 14 files", json!({"running": true})),
                    "card" => st(&mut s, "say", "x", json!({"card": {"title": "Two steps", "text": "One after the other.", "view": {"kind": "steps", "items": ["Take the old one off", "Put the new one on"]}}})),
                    "peek" => { st(&mut s, "idle", "", json!({})); s.send(json!({"type": "hover", "on": true})) }
                    "panel" => opened(&mut s),
                    _ => { s.press("Settings"); }
                }
                s.go(1200.0);
                assert_eq!(s.app.view(), view);
                let (b, all) = (s.app.body(), s.app.boxes());
                let who = format!("{name} at {x} {y}: {b:?}");
                assert!(b.x >= 7.9 && b.right() <= w - 7.9 && b.bottom() <= h - 7.9 && b.y >= 50.0, "all of it is on the screen, {who}");
                // in the middle under it as long as there is room, and moved only as far as it has to
                let middle = b.x + b.w / 2.0;
                assert!((middle - x).abs() < 0.6 || (b.x - 8.0).abs() < 0.1 && middle > x || (b.right() - w + 8.0).abs() < 0.1 && middle < x, "{who}");
                assert!(x - 14.0 > b.x && x + 14.0 < b.right(), "its paws are on the bar, {who}");
                // right below it. Only where the screen ends does it ride up
                let top = all[0].y + 3.0;
                assert!((b.y - top - 46.5).abs() < 0.2, "{who} {all:?}");
                assert!((top - y).abs() < 0.1 || top < y && (b.bottom() - h + 8.0).abs() < 0.1, "{who} {all:?}");
                assert!((all[1].x - b.x).abs() < 0.6 && (all[1].y - b.y).abs() < 0.6);
                // the character is there to be taken in every view
                assert_eq!(s.app.at(x, top + 20.0), Some(PIP), "{who}");
            }
            s.send(json!({"type": "close"}));
            s.send(json!({"type": "hover", "on": false}));
            s.go(1200.0);
            assert!((s.app.boxes()[0].y + 3.0 - y).abs() < 0.1, "and it is back where they put it");
        }
    }
}
#[test]
fn a_click_opens_and_a_drag_carries() {
    let mut s = on_screen(1280.0, 800.0, (640.0, 9.0));
    let none = Held::default();
    // a hand that shakes a little still clicks
    s.app.mouse_down(640.0, 40.0, 1, none);
    s.mouse(642.0, 42.0);
    s.app.mouse_up(642.0, 42.0);
    assert_eq!(s.calls(), [("open", Value::Null)]);
    s.go(500.0);
    opened(&mut s);
    s.app.typed("half a sent");
    s.go(100.0);
    // taken away with its panel open
    s.app.mouse_down(640.0, 40.0, 1, none);
    s.mouse(640.0, 45.0);
    assert_eq!((s.calls(), s.app.view(), s.app.carried), (vec![("carry", Value::Null)], View::Idle, true));
    s.go(400.0);
    assert!(s.app.pip.pose.hang > 0.95 && s.app.body().h < 13.0, "it hangs, and the panel is folded away");
    assert_eq!(s.app.mouse_moved(900.0, 500.0), Cursor::Hand);
    s.app.mouse_up(900.0, 500.0);
    assert_eq!(s.calls(), [], "letting go is no click");
    s.app.let_go();
    s.app.spot = (1238.0, 732.0);
    s.app.stands();
    s.go(900.0);
    assert!(s.app.pip.pose.hang < 0.05 && s.app.pip.pose.lift.abs() < 1.0);
    assert_eq!((s.app.view(), s.app.field().map(|f| f.text.clone())), (View::Panel, Some("half a sent".into())), "all as it was");
    let b = s.app.body();
    assert!((b.right() - 1272.0).abs() < 0.1 && (b.bottom() - 792.0).abs() < 0.1, "{b:?}");
    // taken from up there it does not jump
    let up = s.app.boxes()[0];
    s.app.mouse_down(1238.0, up.y + 20.0, 1, none);
    s.mouse(1238.0, up.y + 30.0);
    assert!(s.app.carried && (s.app.boxes()[0].y - up.y).abs() < 0.1);
}
#[test]
fn while_a_task_runs_it_only_waves() {
    let mut s = on_screen(1280.0, 800.0, (640.0, 9.0));
    st(&mut s, "working", "Open Notepad", json!({"running": true}));
    s.go(500.0);
    s.click(640.0, 30.0);
    assert_eq!(s.calls(), [], "the panel would close with the next step");
    assert!(matches!(s.app.pip.does(), Some(Act::Wave(_))));
}
#[test]
fn it_shows_the_step_that_began() {
    let mut s = on_screen(1280.0, 800.0, (640.0, 9.0));
    st(&mut s, "working", "Thinking", json!({"running": true}));
    s.go(300.0);
    // the mood changes with the step
    st(&mut s, "working", "Type the name", json!({"running": true, "kind": "type"}));
    s.go(100.0);
    assert_eq!(s.app.pip.does(), Some(Act::Type));
    // a quick step is still played to its end while Dive thinks about the next one
    st(&mut s, "working", "Thinking", json!({"running": true}));
    s.go(100.0);
    assert_eq!(s.app.pip.does(), Some(Act::Type));
    // but nothing of it is left once it is done
    st(&mut s, "done", "Done", json!({}));
    s.go(100.0);
    assert_ne!(s.app.pip.does(), Some(Act::Type));
}
#[test]
fn it_has_a_life_of_its_own() {
    let look = Look::default();
    let mut everything = HashSet::new();
    for (mood, least) in [(Mood::Idle, 20), (Mood::Busy, 10), (Mood::Work, 10), (Mood::Think, 6), (Mood::Ask, 6), (Mood::Tell, 6), (Mood::Hear, 5), (Mood::Overhear, 6), (Mood::Sorry, 3), (Mood::Sleep, 0)] {
        let (mut p, mut at) = (Pip::new(0.0), 0.0);
        p.seed(3);
        let (mut row, mut was, w) = (vec![], None, want(mood, &look, mood != Mood::Idle, false));
        let mut pictures = HashSet::new();
        while row.len() < 150 && at < 20_000_000.0 {
            let next = p.step(at, &w);
            let does = p.does();
            if does != was {
                was = does;
                row.extend(does);
            }
            if does.is_some() { pictures.insert(p.pose.key(&look)); }
            at = next.map_or(at + 16.0, |n| n.min(at + 5000.0)).max(at + 1.0);
        }
        assert!(row.windows(2).all(|w| discriminant(&w[0]) != discriminant(&w[1])), "{mood:?}: never the same twice in a row, {row:?}");
        let all: HashSet<_> = row.iter().map(discriminant).collect();
        assert!(all.len() >= least, "{mood:?}: {} different ones of {least}", all.len());
        assert!(mood != Mood::Sleep || row.is_empty(), "asleep it lies still");
        // of twenty things, one comes again only after a few others
        if mood == Mood::Idle {
            assert!(row.windows(6).all(|w| w[1..].iter().all(|a| discriminant(a) != discriminant(&w[0]))), "{row:?}");
        }
        everything.extend(all);
    }
    // every kind of step has something of its own
    for kind in ["type", "key", "drag", "research", "scroll", "draw", "open", "wait"] {
        let mut p = Pip::new(0.0);
        p.works(kind, 0.0);
        everything.extend(p.does().iter().map(discriminant));
    }
    assert!(everything.len() >= 30, "{}", everything.len());
}
#[test]
fn it_hops_into_its_hole_and_out_again() {
    let look = Look::default();
    let (mut p, mut at) = (Pip::new(0.0), 0.0);
    let w = want(Mood::Idle, &look, false, false);
    play(&mut p, &mut at, 1000.0, &w);
    p.leave(at, true);
    let gone = play(&mut p, &mut at, LEAVES + 60.0, &w);
    assert!(p.gone());
    let top = |all: &[Pose], f: fn(&Pose) -> f32| all.iter().map(f).fold(f32::MIN, f32::max);
    assert!(top(&gone, |p| p.lift) > 10.0 && top(&gone, |p| p.hole) > 0.9 && gone.last().unwrap().sink > 1.0, "a hop, a hole, and down");
    // nothing jumps from one picture to the next
    for w in gone.windows(2) {
        assert!((w[1].sink - w[0].sink).abs() < 0.12 && (w[1].lift - w[0].lift).abs() < 6.0, "{:?} {:?}", w[0], w[1]);
    }
    p.come(at, false);
    let back = play(&mut p, &mut at, 1500.0, &w);
    assert!(back[0].sink > 0.9 && top(&back, |p| p.lift) > 8.0 && back.last().unwrap().sink.abs() < 0.01 && !p.gone());
    // called in the middle of it, it turns around from where it is
    p.leave(at, true);
    let down = play(&mut p, &mut at, 620.0, &w);
    p.come(at, false);
    let up = play(&mut p, &mut at, 1200.0, &w);
    assert!((up[0].sink - down.last().unwrap().sink).abs() < 0.12 && up.last().unwrap().sink.abs() < 0.01 && !p.gone());
    // without movement it is gone and there at once
    p.leave(at, false);
    p.step(at, &want(Mood::Idle, &look, false, true));
    assert!(p.gone());
    p.come(at, true);
    p.step(at + 8.0, &want(Mood::Idle, &look, false, true));
    assert!(!p.gone() && p.pose.sink == 0.0 && p.pose.lift == 0.0);
}
#[test]
fn animations_switched_off_on_the_way_in() {
    let look = Look::default();
    let (mut p, mut at) = (Pip::new(0.0), 0.0);
    p.vanish();
    p.come(at, false);
    play(&mut p, &mut at, 100.0, &want(Mood::Idle, &look, false, false));
    assert!(p.travels());
    p.step(at, &want(Mood::Idle, &look, false, true));
    assert!(!p.travels() && !p.gone() && p.pose.sink == 0.0, "there, and nothing left to draw");
}
#[test]
fn in_a_hand_it_swings() {
    let look = Look::default();
    let (mut p, mut at) = (Pip::new(0.0), 0.0);
    play(&mut p, &mut at, 500.0, &want(Mood::Idle, &look, false, false));
    p.carry(at);
    let right = play(&mut p, &mut at, 600.0, &Want { speed: (900.0, 0.0), ..want(Mood::Idle, &look, false, false) });
    let left = play(&mut p, &mut at, 600.0, &Want { speed: (-900.0, 0.0), ..want(Mood::Idle, &look, false, false) });
    assert!(right.last().unwrap().sway > 15.0 && left.last().unwrap().sway < -15.0 && right.last().unwrap().hang > 0.95, "it trails behind the hand");
    assert!(right.iter().any(|p| p.kick.abs() > 0.3), "and kicks at first");
    // shaken, it gets dizzy
    for i in 0..8 {
        play(&mut p, &mut at, 120.0, &Want { speed: (if i % 2 == 0 { 1500.0 } else { -1500.0 }, 0.0), ..want(Mood::Idle, &look, false, false) });
    }
    assert!(p.pose.dizzy > 0.9);
    p.drop(at, 0.12);
    play(&mut p, &mut at, 4000.0, &want(Mood::Idle, &look, false, false));
    assert!(p.pose.hang.abs() < 0.01 && p.pose.dizzy < 0.01 && p.pose.lift.abs() < 0.5);
    // in no movement it is only held up
    p.carry(at);
    p.step(at, &want(Mood::Idle, &look, false, true));
    assert!(p.pose.hang == 1.0 && p.pose.kick == 0.0 && p.pose.sway == 0.0);
}
#[test]
fn it_is_drawn_whole_in_every_look() {
    // nothing of it may be cut off at the edge of what is drawn again
    let p = dive_ui::paint::Paint::new(true).unwrap();
    for coat in ["apricot", "slate", "unknown"] {
        for ears in dive_ui::pip::EARS {
            for wear in WEARS {
                let look = Look { coat: coat.into(), ears: ears.into(), wear: wear.into() };
                for mood in Mood::ALL {
                    let s = p.picture(96, 96, 1.0, |c| c.moved(20.0, 20.0, |c| dive_ui::pip::draw_pip(c, 56.0, &mood.pose(), &look, 83.0))).unwrap();
                    let edge = (0..96).any(|i| [(i, 0), (i, 95), (0, i), (95, i)].iter().any(|(x, y)| s.bgra[(y * 96 + x) * 4 + 3] > 8));
                    assert!(!edge, "{look:?} {mood:?}");
                }
            }
        }
    }
}
