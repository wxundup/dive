//! tests/reflexes.py: `own [times] [names]` runs hand-written reflexes (no model), `haiku [game]` has the model write one from a screenshot,
//! `agent haiku <game>` is the whole agent. Nothing real is touched.
use std::sync::Arc;

use dive_models::claude::Claude;
use dive_reflex::{Body, Reflex};
use dive_types::{Area, Brain, Check, Picture, Result, Value, View, now, py};
use parking_lot::Mutex;

use crate::games::{self, Game, H, W};
use crate::pretend::{FakeEyes, FakeHands, Pretend, nap};
use crate::util::{Args, temp};

/// The reflexes written by hand, as in the Python version.
pub fn own(name: &str) -> Option<&'static str> {
    Some(match name {
        "snake" => "def step(s):\n    if snake(400,200,995,725,17,15,'blue','red') >= 5: return 'Reached 5'",
        "catch" => "def step(s):\n    b = find('yellow',300,140,980,800)\n    p = find('blue',300,740,980,800)\n    if not b or not p: return None\n    d = b[0][0]-p[0][0]\n    if d > 20: release('left'); hold('right')\n    elif d < -20: release('right'); hold('left')\n    else: release('left'); release('right')",
        "targets" => "def step(s):\n    t = find('red',240,140,1040,800,200)\n    if t and secs() > s.get('next',0): click(t[0][0],t[0][1]); s['n'] = s.get('n',0)+1; s['next'] = secs()+0.1\n    if s.get('n',0) >= 11: return 'Clicked'",
        "retro" => "def step(s):\n    if snake(397,196,999,729,18,16,'green','red') >= 6: return 'Reached 6'",
        "dodge" => "def step(s):\n    d = lanes('orange',440,100,840,770,5)\n    p = find('red',440,690,840,770)\n    if not p or secs() < s.get('t',0): return None\n    i = int((p[0][0]-440)//80)\n    if d[i] < 250:\n        best = max([j for j in (i-1,i,i+1) if 0 <= j < 5], key=lambda j: d[j])\n        if best != i: press('right' if best > i else 'left'); s['t'] = secs() + 0.1",
        "flap" => "def step(s):\n    b = find('yellow',480,100,530,765,200)\n    if not b: return None\n    y = b[0][1]\n    p = [q for q in find('green',455,100,940,765,200) if q[1] + q[3]/2 > 740]\n    gap = min(p, key=lambda q: q[0]) if p else None\n    want = gap[1] - gap[3]/2 - 60 if gap else 430\n    if y > want and secs() > s.get('t',0): press('space'); s['t'] = secs() + 0.12",
        "runner" => "def step(s):\n    if secs() < 0.1: press('space'); return None\n    near = share(400,530,480,556,'gray')\n    if near > 0.05 and secs() > s.get('t',0): press('space'); s['t'] = secs() + 0.4",
        _ => return None,
    })
}

type Shared = Arc<Mutex<Game>>;
struct GameBody(Shared);
impl Body for GameBody {
    fn key(&self, name: &str, down: bool) { self.0.lock().key(name, down) }
    fn click(&self, x: f64, y: f64) { self.0.lock().click(x, y) }
    fn move_to(&self, _: f64, _: f64) {}
    fn check(&self) -> Result { Ok(()) }
    fn front(&self) -> bool { true }
}

/// Runs one reflex on a game. What happened in words, and how many pictures a second it saw.
pub fn play(game: &Shared, code: &str, area: Area, secs: f64, me: Option<&[f64]>) -> Result<(String, f64)> {
    let seen = game.clone();
    let mut r = Reflex::new(Box::new(move |b| seen.lock().grab(b)), Box::new(GameBody(game.clone())), Box::new(|x, y| (x, y)), vec![]);
    let told = r.run(code, area, secs, (0, 0, W as i32, H as i32), me)?;
    game.lock().film = r.strip();
    Ok((told, r.rate))
}

/// `own`: false if a game was lost.
pub fn run_own(args: &Args) -> bool {
    let n = args.number().unwrap_or(2);
    let only: Vec<&str> = args.0.iter().skip(1).find(|a| a.parse::<usize>().is_err()).map(|a| a.split(',').collect()).unwrap_or_default();
    let chosen: Vec<&str> = games::NAMES.into_iter().filter(|g| own(g).is_some() && (only.is_empty() || only.contains(g))).collect();
    let mut all = true;
    // one at a time: these are about reaction time
    for name in chosen {
        let (mut won, mut rates) = (0, vec![]);
        for k in 0..n {
            let Some(game) = games::make(name, k as u32) else { continue };
            let info = game.info;
            let game = Arc::new(Mutex::new(game));
            let told = play(&game, own(name).unwrap_or(""), info.area, 20.0, None);
            let score = game.lock().s.score;
            let (told, rate) = match told {
                Ok(t) => t,
                Err(e) => (format!("Not run: {e}"), 0.0),
            };
            won += usize::from(score >= info.want);
            rates.push(rate);
            if score < info.want {
                println!("   {name} score {score} {}", dive_types::py::head(&told, 300));
            }
        }
        all &= won == n;
        let slowest = rates.iter().copied().fold(f64::INFINITY, f64::min);
        println!("{} {name}: {won} of {n} won, {slowest:.0} looks a second", if won == n { "PASS" } else { "FAIL" });
    }
    all
}

const NONE: &str = "Controls:\n(none readable, use the screenshot)";

fn jpeg(picture: Picture) -> String {
    let size = (picture.w, picture.h);
    View { shot: Some(Arc::new(picture)), size, ..View::default() }.picture(size.0).to_string()
}

/// `haiku [game]`: the model gets a screenshot and writes the reflex, with up to three tries per game.
pub fn run_model(args: &Args) -> bool {
    let only = args.0.get(1).cloned();
    let mut all = true;
    for name in games::NAMES.into_iter().filter(|n| only.as_deref().is_none_or(|o| o == *n)) {
        let Some(first) = games::make(name, 3) else { continue };
        let info = first.info;
        let brain = match Claude::new("haiku", |_| {}, &dive_agent::SYSTEM, false) {
            Ok(b) => b,
            Err(e) => {
                println!("FAIL haiku {name}: {e}");
                return false;
            }
        };
        brain.warm(30.0);
        let game = Arc::new(Mutex::new(first));
        let mut film: Option<String> = None;
        let mut note = format!("Command: {}\nActive window: 'Game'\nOpen windows: ['Game']\n{NONE}", info.say);
        let (began, mut tries, mut trace) = (now(), 0, vec![]);
        for _ in 0..6 {
            let shot = jpeg(game.lock().picture().clone());
            let asked = now();
            let pictures: Vec<String> = std::iter::once(shot).chain(film.clone()).collect();
            let check = || Ok(());
            if let Err(e) = brain.ask(&note, &pictures, false, &check) {
                trace.push(format!("{e}"));
                break;
            }
            let mut acts: Vec<Value> = vec![];
            for a in dive_agent::lines_to_actions(std::iter::from_fn(|| brain.next(&check).transpose()), "a") {
                let Ok(a) = a else { break };
                let kind = a["a"].as_str().unwrap_or("").to_string();
                if kind == "click" && let (Some(x), Some(y)) = (a["x"].as_f64(), a["y"].as_f64()) {
                    game.lock().click(x, y);
                }
                acts.push(a);
                if ["reflex", "done", "look"].contains(&kind.as_str()) {
                    break;
                }
            }
            let wrote = now() - asked;
            let kinds: Vec<String> = acts.iter().map(|a| py::repr(a["a"].as_str().unwrap_or(""))).collect();
            trace.push(format!("({wrote:.1}, [{}])", kinds.join(", ")));
            let Some(r) = acts.iter().find(|a| a["a"] == "reflex") else { break };
            let Some(code) = r["code"].as_str().filter(|c| !c.is_empty()) else {
                if let Some(new) = games::make(name, 3) {
                    *game.lock() = new;
                }
                let measured = dive_reflex::things(&game.lock().picture());
                note = format!("{}\n\nMeasured in the picture now, color [x0,y0,x1,y1]: {measured}", dive_reflex::MANUAL);
                continue;
            };
            tries += 1;
            if std::env::var_os("CODE").is_some() {
                println!("--- haiku {name} try {tries} box {} me {}\n{code}", r["box"], r["me"]);
            }
            film = None;
            if let Some(new) = games::make(name, 3 + tries) {
                *game.lock() = new;
            }
            let number = |v: &Value| v.as_array().map(|a| a.iter().filter_map(Value::as_f64).collect::<Vec<f64>>());
            let area = number(&r["box"]).filter(|b| b.len() == 4).map_or((0, 0, W as i32, H as i32), |b| (b[0] as i32, b[1] as i32, b[2] as i32, b[3] as i32));
            let secs = r["secs"].as_f64().unwrap_or(25.0).min(25.0);
            let told = match play(&game, code, area, secs, number(&r["me"]).as_deref()) {
                Ok((told, _)) => {
                    film = game.lock().film.take().map(jpeg);
                    told
                }
                Err(e) => format!("Not run: {e}"),
            };
            let score = game.lock().s.score;
            trace.push(format!("({}, 'score', {score})", py::repr(py::head(&told, 260))));
            if score >= info.want || tries == 3 {
                break;
            }
            let second = if film.is_some() { " The second picture shows its last moments, to find out what went wrong." } else { "" };
            note = format!("The reflex ran. {told}{second}\nThe game is ready to start again. Write a better reflex.\nActive window: 'Game'\n{NONE}");
        }
        let score = game.lock().s.score;
        let won = score >= info.want;
        all &= won;
        let mut out = format!("{} haiku {name}: score {score} of {}, {tries} tries, {:.1} s", if won { "PASS" } else { "FAIL" }, info.want, now() - began);
        for t in trace {
            out.push_str("\n    ");
            out.push_str(&t);
        }
        println!("{out}");
        brain.close();
    }
    all
}

/// The game as the agent sees and plays it: the window "Game", a mouse and keys that are made up.
struct GameDesk(Shared);
impl Pretend for GameDesk {
    fn apps(&self) -> Vec<String> { vec![] }
    fn click(&self, x: f64, y: f64, _: &str, _: u32) -> Result {
        self.0.lock().click(x, y);
        Ok(())
    }
    fn keys(&self, combo: &str) -> Result {
        let key = combo.to_lowercase();
        let mut g = self.0.lock();
        g.key(&key, true);
        g.key(&key, false);
        Ok(())
    }
    fn raw_key(&self, name: &str, down: bool) { self.0.lock().key(name, down) }
    fn type_text(&self, _: &str) -> Result { Ok(()) }
    fn open_app(&self, said: &str, _: Option<String>) -> Result<bool> { dive_types::failed(format!("no installed app called {said}")) }
    fn open_url(&self, _: &str) -> Result { dive_types::failed("no browser here") }
    fn windows(&self) -> Vec<(isize, String)> { vec![(1, "Game".into())] }
    fn focus(&self, _: isize) {}
    fn look(&self) -> View {
        let picture = self.0.lock().picture().clone();
        View { size: (W, H), title: "Game".into(), hwnd: 1, shot: Some(Arc::new(picture)), at: now(), ..View::default() }
    }
    fn front(&self) -> isize { 1 }
    fn title(&self, _: isize) -> String { "Game".into() }
    fn process(&self, _: isize) -> String { "game".into() }
    fn size(&self) -> (i32, i32) { (W as i32, H as i32) }
    fn name_at(&self, _: i32, _: i32) -> Option<String> { Some(String::new()) }
    fn grab(&self, area: Area) -> Picture { self.0.lock().grab(area) }
    fn settle(&self, check: Check, _: f64) -> Result {
        nap(0.1);
        check()
    }
    fn wait_ready(&self, check: Check, longest: f64) -> Result {
        nap(longest);
        check()
    }
}

/// `agent haiku <game>`: the real agent from the spoken words to the answer.
pub fn run_agent(args: &Args) -> bool {
    let name = args.0.get(2).map(String::as_str).unwrap_or("");
    if args.0.get(1).map(String::as_str) != Some("haiku") {
        println!("Only Haiku is used here");
        return false;
    }
    let Some(first) = games::make(name, 3) else {
        println!("there is no game {name}");
        return false;
    };
    let info = first.info;
    let game = Arc::new(Mutex::new(first));
    let desk = Arc::new(GameDesk(game.clone()));
    let folder = temp("dive_reflex_");
    let began = Arc::new(Mutex::new(now()));
    let steps: Arc<Mutex<Vec<(f64, String)>>> = Arc::default();
    let (from, into) = (began.clone(), steps.clone());
    let mut setup = dive_agent::Setup::with(&folder, Arc::new(FakeHands::new(desk.clone())), Arc::new(FakeEyes(desk)));
    setup.on_step = Arc::new(move |text, _| into.lock().push((now() - *from.lock(), text.into())));
    let agent = dive_agent::Agent::new(setup);
    let end = now() + 30.0;
    while agent.spare().is_none() && now() < end {
        nap(0.05);
    }
    if let Some(b) = agent.spare() {
        b.warm(30.0);
    }
    nap(3.0);
    let again = |seed: u32| {
        if let Some(new) = games::make(name, seed) {
            *game.lock() = new;
        }
        *began.lock() = now();
    };
    let shown = || format!("[{}]", steps.lock().iter().map(|(t, s)| format!("({t:.1}, {})", py::repr(s))).collect::<Vec<_>>().join(", "));
    let said = |r: Result<Option<String>>| match r {
        Ok(Some(text)) => py::repr(&text),
        Ok(None) => "None".into(),
        Err(e) => format!("error: {e}"),
    };
    again(3);
    let answer = said(agent.run(info.say, None));
    let score = game.lock().s.score;
    let won = score >= info.want;
    println!("{} agent haiku {name}: score {score} of {} in {:.1} s, by {:?}\n   {}\n   said {answer}", if won { "PASS" } else { "FAIL" }, info.want, now() - *began.lock(), agent.who(), shown());
    steps.lock().clear();
    again(8);
    let answer = said(agent.run("nice, play it again", None));
    println!("   again: score {} in {:.1} s {} said {answer}", game.lock().s.score, now() - *began.lock(), shown());
    agent.close();
    let _ = std::fs::remove_dir_all(&folder);
    won
}
