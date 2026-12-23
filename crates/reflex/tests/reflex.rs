//! The cases of tests/test_reflex.py: what a reflex may and may not do. Nothing here touches the screen or the keyboard.
mod common;

use std::sync::{Arc, Mutex};
use std::time::Instant;

use common::{Hands, Shared, fill};
use dive_reflex::Reflex;
use dive_types::{Area, Fault, Picture, Result, re};

const SIZE: Area = (0, 0, 200, 100);

fn picture() -> Picture {
    let mut p = Picture { w: 200, h: 100, rgb: vec![255; 60_000] };
    fill(&mut p, (100, 40, 120, 60), [230, 30, 30]);
    p
}
/// On the real clock, like the tests in Python.
fn run_with(code: &str, avoid: Vec<Area>, there: bool) -> (Result<String>, Vec<String>) {
    let did: Shared<Vec<String>> = Arc::new(Mutex::new(vec![]));
    let hands = Hands { did: did.clone(), clock: None, there };
    let told = Reflex::new(Box::new(|_| picture()), Box::new(hands), Box::new(|x, y| (x, y)), avoid).run(code, SIZE, 0.3, SIZE, None);
    let did = did.lock().unwrap().clone();
    (told, did)
}
fn run(code: &str) -> (Result<String>, Vec<String>) {
    run_with(code, vec![], true)
}
/// Every one has to be over in less than 3 seconds, however it ends. They run side by side.
fn soon(all: &[&str]) {
    std::thread::scope(|s| {
        for code in all {
            s.spawn(move || {
                let t = Instant::now();
                let (told, _) = run(code);
                assert!(t.elapsed().as_secs_f64() < 3.0, "{code}: {:?}, {told:?}", t.elapsed());
            });
        }
    });
}

#[test]
fn refuses() {
    for bad in [
        "import os\ndef step(s): pass", "def step(s): open('x')", "def step(s): s.__class__", "def step(s): ().__class__.__mro__", "def step(s): getattr(s,'x')", "def step(s): '{0.x}'.format(s)", "class A: pass\ndef step(s): pass",
        "def step(s):\n    with s: pass", "x = 1", "def step(s:", "@print\ndef step(s): pass", "def step(s): __import__('os')", "async def step(s): pass", "def step(s): eval('1')", "def step(s): f'{s.x}'", "def step(s): raise ValueError",
    ] {
        let (told, did) = run(bad);
        match told {
            Ok(told) => assert!(re!("NameError|reflex").is_match(&told).unwrap(), "{bad}: {told}"),
            Err(e) => assert!(matches!(e, Fault::Failed(_)), "{bad}"),
        }
        assert!(did.is_empty(), "{bad}");
    }
}
#[test]
fn ends() {
    soon(&[
        "def step(s):\n    while True: pass", "def step(s):\n    for i in range(10**12): pass", "def step(s):\n    try:\n        while True: pass\n    except: pass\n    while True: pass", "def step(s): return [0 for a in range(200000) for b in range(200000)]",
        "def f(n): return n and (f(n-1) or f(n-1))\ndef step(s): f(400)", "def step(s):\n    f = lambda n: n and (f(n-1) or f(n-1))\n    f(400)", "while True: pass\ndef step(s): pass",
    ]);
}
#[test]
fn big_numbers() {
    soon(&[
        "def step(s): return str(9**9**9)", "def step(s):\n    x = [0]\n    for i in range(60): x = x * 2\n    return 'x'", "def step(s): 'a' * 10**11", "def step(s): 1 << 10**11", "def step(s):\n    x = [0]\n    for i in range(60): x += x",
        "def step(s):\n    x = 9\n    for i in range(60): x *= x", "def step(s): return '%999999999d' % 1", "def step(s): return f'{1:999999999}'",
    ]);
}
#[test]
fn keys() {
    for key in ["enter", "win", "ctrl", "alt+f4", "delete", "f5", "tab", "esc"] {
        assert!(run(&format!("def step(s): press('{key}')")).0.is_err(), "{key}");
    }
    // it always lets go
    assert_eq!(run("def step(s):\n    if not s: s['x'] = 1; hold('left')").1, ["left down", "left up"]);
    assert_eq!(run("def step(s):\n    if s.get('n'): boom()\n    s['n'] = 1; hold('a')").1, ["a down", "a up"]);
}
#[test]
fn mouse() {
    let (_, did) = run("def step(s):\n    x = find('red')[0]; click(x[0],x[1]); return 'ok'");
    let at: Vec<f64> = did[0].split(' ').skip(1).map(|n| n.parse().unwrap()).collect();
    assert!((at[0] - 110.0).abs() <= 2.0 && (at[1] - 50.0).abs() <= 2.0, "{did:?}");
    assert!(run_with("def step(s): click(110,50)", vec![(90, 30, 130, 70)], true).0.is_err());
    assert!(run("def step(s): click(900,50)").0.is_err());
}
#[test]
fn other_window() {
    let (told, did) = run_with("def step(s): press('a')", vec![], false);
    assert!(told.unwrap().contains("another window") && did.is_empty());
}
#[test]
fn colors() {
    let all = [[0, 0, 0], [255, 255, 255], [83, 83, 83], [231, 71, 29], [74, 116, 233], [170, 215, 81], [255, 220, 40], [150, 60, 200], [40, 200, 220]];
    assert_eq!(all.map(dive_reflex::name), ["black", "white", "gray", "red", "blue", "green", "yellow", "purple", "cyan"]);
}
#[test]
fn counts() {
    let (told, _) = run("def step(s):\n    s['n'] = s.get('n', 5)\n    s['n'] += 1\n    a = [1, 2]; a[0] += 3; b = sum(x*2 for x in a) % 100\n    return str(s['n'] + 1) + ' ' + str(b)");
    assert!(told.unwrap().contains("finished: 7"));
}
#[test]
fn never() {
    assert!(run("def step(s): find('green')").0.unwrap().contains("never found any"));
}
/// Holes in reflex.py that are closed here.
#[test]
fn closed_holes() {
    soon(&[
        "_round = int\n_each = list\ndef step(s):\n    while True: pass", "def step(s): path((0,0), (5,5), {(5,5)}, 10**9, 10**9); return 'x'", "def step(s): return str(room((0,0), set(), 10**9, 10**9))",
        "def step(s):\n    x = []\n    for i in range(100000): x = [x]\n    s['x'] = x", "def step(s): return str(sorted(range(200000), key=lambda x: [x for y in range(200000)]))",
    ]);
    // a key that is held when the code fails before step runs
    assert_eq!(run("hold('a')\nboom()\ndef step(s): pass").1, ["a down", "a up"]);
}
/// The same text and limits as reflex.py, written down by tests/golden/reflex.py.
#[test]
fn manual() {
    let want: dive_types::Value = serde_json::from_str(include_str!("golden/colors.json")).unwrap();
    assert_eq!(dive_reflex::MANUAL, want["manual"].as_str().unwrap());
    assert_eq!(serde_json::json!([dive_reflex::LONGEST, dive_reflex::FROZEN]), want["limits"]);
    assert_eq!(serde_json::json!(dive_reflex::NAMES), want["names"]);
}
