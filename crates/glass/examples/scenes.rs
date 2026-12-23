//! Paints the scenes that tests/golden/glass_scenes.py left in a folder, without a window: scenes FOLDER
//! NAME-rust.png has the font of the Python version, to compare. NAME-sans.png is how it really looks. How far they are apart is printed.
use dive_glass::cues;
use dive_glass::glass::{self, Mark};
use dive_glass::sketch::{Area, Spot};
use dive_glass::surface::{PLAIN_FONT, Plate};
use dive_types::{Picture, Value};

fn f(v: &Value) -> f64 { v.as_f64().unwrap_or(0.0) }
fn spots(v: &Value) -> Vec<Spot> { v.as_array().into_iter().flatten().map(|p| (f(&p[0]), f(&p[1]))).collect() }
fn area(v: &Value) -> Option<Area> { v.is_array().then(|| (f(&v[0]), f(&v[1]), f(&v[2]), f(&v[3]))) }
fn text(v: &Value) -> Option<String> { match v { Value::Null => None, Value::String(s) => Some(s.clone()), v => Some(v.to_string()) } }
fn open(path: &str) -> Picture {
    let im = image::open(path).expect(path).into_rgb8();
    Picture { w: im.width() as usize, h: im.height() as usize, rgb: im.into_raw() }
}

fn main() {
    let to = std::env::args().nth(1).expect("a folder");
    let scenes: Vec<Value> = serde_json::from_str(&std::fs::read_to_string(format!("{to}/scenes.json")).expect("scenes.json")).expect("json");
    for s in &scenes {
        let (name, k) = (s["name"].as_str().unwrap(), f(&s["k"]));
        let back = open(&format!("{to}/{name}-back.png"));
        for (kind, plain) in [("rust", true), ("sans", false)] {
            PLAIN_FONT.set(plain);
            let plate = Plate::new(&back).unwrap();
            plate.draw(0.0, 0.0, |p| {
                for m in s["marks"].as_array().unwrap() {
                    let yes = |n: &str| m[n] == true;
                    let mark = Mark { shape: text(&m["shape"]).unwrap(), area: area(&m["box"]), points: spots(&m["points"]), color: text(&m["color"]), label: text(&m["label"]), n: text(&m["n"]), text: text(&m["text"]), wide: m["wide"].as_f64(), fill: m["fill"].as_f64(), within: text(&m["within"]),
                        paper: yes("paper"), bare: yes("bare"), corners: yes("corners"), plain: yes("plain"), size: m["size"].as_f64(), halo: m["halo"] != false, left: yes("left"), seed: m["seed"].as_f64(), roof: m["roof"].as_f64() };
                    glass::draw(p, &mark, f(&m["f"]), k)?;
                }
                for a in s["acts"].as_array().unwrap() {
                    let (s, at) = (f(&a["s"]), f(&a["at"]));
                    match a["k"].as_str().unwrap() {
                        "outline" => cues::draw_outline(p, area(&a["box"]).unwrap(), at, a["stay"] == true, s)?,
                        "splash" => cues::draw_splash(p, (f(&a["x"]), f(&a["y"])), at, a["tail"].is_array().then(|| (f(&a["tail"][0]), f(&a["tail"][1]), f(&a["tail"][2]))), f(&a["dy"]), s)?,
                        _ => { let way = spots(&a["way"]); cues::draw_trail(p, way[0], &way, f(&a["fade"]), s)? }
                    }
                }
                Ok(())
            }).unwrap();
            let got = plate.picture();
            if plain {
                let want = open(&format!("{to}/{name}-python.png"));
                let far = got.rgb.chunks(3).zip(want.rgb.chunks(3)).map(|(a, b)| a.iter().zip(b).map(|(a, b)| a.abs_diff(*b)).max().unwrap()).collect::<Vec<u8>>();
                let inked = want.rgb.chunks(3).zip(back.rgb.chunks(3)).filter(|(a, b)| a != b).count().max(1);
                let over = |n: u8| far.iter().filter(|d| **d > n).count() as f64 / inked as f64 * 100.0;
                println!("{name:16} of the painted pixels {:5.2}% differ by more than 32, {:5.2}% by more than 96", over(32), over(96));
            }
            image::save_buffer(format!("{to}/{name}-{kind}.png"), &got.rgb, got.w as u32, got.h as u32, image::ColorType::Rgb8).unwrap();
        }
    }
}
