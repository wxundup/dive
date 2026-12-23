//! What a card costs: laying it out when it comes, then every frame. cargo run --release -p dive-ui --example cards_cost
use dive_types::{Value, json};
use dive_ui::stage::Stage;
use std::time::Instant;

fn main() {
    let cards: Value = include_str!("../tests/golden/cards.json").parse().expect("the cards of the tests");
    let of = |title: &str| cards.as_array().into_iter().flatten().map(|c| &c["card"]).find(|c| c["title"] == title).cloned().expect("a card");
    let heavy = cards.as_array().into_iter().flatten().map(|c| &c["card"]).filter(|c| c["view"]["kind"] == "flow").max_by_key(|c| c["view"]["items"].as_array().map_or(0, Vec::len)).cloned().expect("a diagram");
    println!("{:32} {:>10} {:>10} {:>10} {:>10}", "in milliseconds", "it comes", "a frame", "drawing", "with card");
    for (name, card) in [
        ("only words", json!({"title": "", "text": "The small one is cheaper."})), ("three steps", of("Turn on two-step sign-in")), ("five bars", of("Hours this week")), ("a line of 30 values", cards[29]["card"].clone()),
        ("a diagram of five", of("How a mail is handled")), ("the largest diagram", heavy), ("the fullest table", of("As full as it gets")),
    ] {
        // with the graphics card, as in the real window
        let mut s = Stage::new(false, (760.0, 900.0), 1.7e12);
        s.send(json!({"type": "state", "phase": "say", "text": "x"}));
        s.go(1000.0);
        s.send(json!({"type": "state", "phase": "say", "text": "x", "card": card}));
        let ms = |t: Instant| t.elapsed().as_secs_f64() * 1000.0;
        let t = Instant::now();
        s.app.frame(s.now);
        let first = ms(t);
        s.go(1500.0);
        let (mut build, mut draw, mut whole) = (vec![], vec![], vec![]);
        for n in 0..200 {
            s.now += 8.0;
            s.app.change();
            let t = Instant::now();
            s.app.frame(s.now);
            build.push(ms(t));
            if n % 4 == 0 {
                let t = Instant::now();
                let mut own = 0.0;
                s.app.p.picture(760, 900, 1.0, |c| {
                    let t = Instant::now();
                    s.app.draw(c);
                    own = ms(t);
                }).expect("a picture");
                let all = ms(t);
                let t = Instant::now();
                s.app.p.picture(760, 900, 1.0, |_| {}).expect("a picture");
                draw.push(own);
                whole.push(all - ms(t));
            }
        }
        let mid = |v: &mut Vec<f64>| { v.sort_by(f64::total_cmp); v[v.len() / 2] };
        println!("{name:32} {first:10.3} {:10.3} {:10.3} {:10.3}", mid(&mut build), mid(&mut draw), mid(&mut whole));
    }
}
