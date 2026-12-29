//! Draws the window with the history and the settings into pictures, without a window: shots <folder>
use dive_types::{Value, json};
use dive_ui::stage::Stage;
use std::path::Path;

const LONG: &str = "Look through the last twenty messages from Dana, find the one with the address of the new office, and write it at the top of the page I have open together with the opening hours";
const NOW: f64 = 1_797_000_000.0;
fn tasks() -> Value {
    let steps = json!([{"text": "Open Notepad", "kind": "open", "t": 0.7}, {"text": "Type “Milk, eggs, rye bread”", "kind": "type", "t": 1.4}, {"text": "Make it two dozen eggs", "kind": "you", "t": 1.9}, {"text": "Press ctrl+s", "kind": "key", "t": 2.9}]);
    json!([{"at": NOW - 300.0, "command": "Write a shopping list in Notepad", "steps": steps, "result": "Done", "status": "done", "secs": 3.1},
        {"at": NOW - 4000.0, "command": LONG, "steps": [{"text": "Click Dana", "kind": "click", "t": 0.8}], "result": "The office is at 12 Harbour Street. It opens at 8 and closes at 6, on Fridays at 4.", "status": "done", "secs": 2.2},
        {"at": NOW - 60000.0, "command": "Compare two desk lamps", "steps": [], "result": "The small one is brighter and costs less.", "status": "done", "secs": 94.0, "report": {"id": 3}, "job": 7},
        {"at": NOW - 90000.0, "command": "Delete the old screenshots", "steps": [], "result": "Stopped", "status": "stopped", "secs": 4.0},
        {"at": NOW - 91000.0, "command": "Open the control panel", "steps": [], "result": "Haiku did not answer in time", "status": "error", "secs": 25.0},
        {"at": NOW - 92000.0, "command": "Next tab", "steps": [], "result": "Done", "status": "done", "secs": 0.2}])
}
fn settings(more: Value) -> Value {
    let mut m = json!({"type": "settings", "settings": {"mode": "wake", "wake": [{"say": "Hey Dive", "heard": ["hey five"]}, {"say": "Computer", "heard": []}], "talk_key": "right ctrl", "microphone": "Microphone (Yeti Orb), MME", "model": "haiku", "memory": true, "hands_free": true}, "cloud": true, "claude": true,
        "commands": [{"name": "morning setup", "about": "Opens Discord, mail and the music player", "inputs": [], "script": false}, {"name": "tidy downloads", "about": "Sorts the files in Downloads into folders by type", "inputs": ["folder"], "script": true}],
        "memory": {"about": ["Prefers metric units", "Works on a game called Paper Boats"], "habits": ["Starts the day with mail"], "recent": []},
        "keys": ["right ctrl", "right alt", "caps lock", "f8"], "mics": [["Microphone (Yeti Orb), MME", "Microphone (Yeti Orb)"], ["Headset (Buds), MME", "Headset (Buds)"]]});
    for (k, v) in more.as_object().into_iter().flatten() {
        m[k] = v.clone();
    }
    m
}
fn state(phase: &str, text: &str, more: Value) -> Value {
    let mut m = json!({"type": "state", "phase": phase, "text": text, "hint": "", "running": false});
    for (k, v) in more.as_object().into_iter().flatten() {
        m[k] = v.clone();
    }
    m
}
fn stage(dark: bool, size: (f32, f32)) -> Stage {
    let mut s = Stage::new(true, size, NOW * 1000.0);
    s.app.l = if dark { dive_ui::app::DARK } else { dive_ui::app::LIGHT };
    s.send(settings(json!({})));
    s.send(json!({"type": "listening", "on": true, "problem": null}));
    s.send(json!({"type": "limits", "windows": {"five_hour": {"utilization": 0.03, "resetsAt": NOW + 7000.0}, "seven_day": {"utilization": 0.63, "resetsAt": NOW + 180000.0}}}));
    s.send(json!({"type": "history", "tasks": tasks()}));
    s.send(state("idle", "", json!({})));
    s.go(900.0);
    s
}
fn main() {
    let to = std::env::args().nth(1).expect("a folder");
    std::fs::create_dir_all(&to).expect("the folder");
    // the way from the dot to the window and back, one picture every 33 ms
    for (dark, tone) in [(false, "light"), (true, "dark")] {
        let mut s = stage(dark, (480.0, 640.0));
        s.app.dot = (452.0, 612.0, 9.0);
        s.app.set_open(false);
        s.go(600.0);
        for (way, open, n) in [("opens", true, 16), ("closes", false, 11)] {
            s.app.set_open(open);
            s.go(0.0);
            for i in 0..n {
                std::fs::write(Path::new(&to).join(format!("{tone}-{way}-{i:02}.png")), s.picture(0.5).png()).expect("a file");
                s.go(33.0);
            }
        }
    }
    let snap = |s: &mut Stage, name: &str| {
        s.go(700.0);
        std::fs::write(Path::new(&to).join(name).with_extension("png"), s.picture(1.5).png()).expect("a file");
    };
    let script = "import os, shutil\nfrom pathlib import Path\n\nfolder = Path.home() / 'Downloads'\nfor f in sorted(folder.iterdir()):\n    if f.is_file():\n        kind = f.suffix.lstrip('.').lower() or 'other'\n        to = folder / kind\n        to.mkdir(exist_ok=True)\n        shutil.move(str(f), str(to / f.name))\nprint('done')\n".repeat(3);
    for (dark, tone) in [(false, "light"), (true, "dark")] {
        let size = (480.0, 640.0);
        let mut s = stage(dark, size);
        snap(&mut s, &format!("{tone}-history"));
        s.press("Write a shopping");
        s.app.typed("compare two lamps");
        s.send(json!({"type": "jobs", "jobs": [{"id": 1, "title": "Find a lamp under 40 euros", "status": "running", "step": "Reads the third shop", "began": NOW - 125.0}, {"id": 2, "title": "Sort the mail from last week", "status": "asking", "began": NOW - 60.0}]}));
        snap(&mut s, &format!("{tone}-open"));
        let mut s = stage(dark, size);
        s.send(state("working", "Fills in the city", json!({"running": true, "command": "Fill in the form for the new office"})));
        s.send(json!({"type": "step", "step": {"text": "Click Home city", "kind": "click", "t": 0.8}}));
        s.send(json!({"type": "jobs", "jobs": [{"id": 1, "title": "Find a lamp under 40 euros", "status": "running", "step": "Reads the third shop", "began": NOW - 125.0}, {"id": 2, "title": "When the export of the holiday film is finished", "status": "working", "waits": true, "step": "Then: close the window", "began": NOW - 60.0}]}));
        snap(&mut s, &format!("{tone}-running"));
        let mut s = stage(dark, size);
        s.press("Settings");
        snap(&mut s, &format!("{tone}-settings"));
        s.press("Model");
        snap(&mut s, &format!("{tone}-model"));
        s.press("Your own model");
        snap(&mut s, &format!("{tone}-own"));
        let update = |phase: &str, alone: bool| json!({"type": "update", "phase": phase, "now": "1.0.0", "version": "1.0.1", "more": "", "alone": alone});
        s.send(update("ready", true));
        s.press("Your own model");
        s.go(700.0);
        s.press("Updates");
        snap(&mut s, &format!("{tone}-update"));
        let mut s = stage(dark, size);
        s.send(update("ready", false));
        snap(&mut s, &format!("{tone}-update-waits"));
        let mut s = stage(dark, size);
        s.send(state("asking", "Close 3 tabs without saving?", json!({"heard": "close everything", "running": true})));
        snap(&mut s, &format!("{tone}-ask"));
        let mut s = stage(dark, size);
        s.send(state("asking", "Run this script?", json!({"code": script, "hint": "Sorts the files in Downloads into folders", "running": true})));
        snap(&mut s, &format!("{tone}-script"));
        let mut s = stage(dark, size);
        s.send(settings(json!({"allowed": {"control": false, "screen": false, "microphone": false}})));
        snap(&mut s, &format!("{tone}-allow"));
        s.press("Allow Screen");
        s.send(settings(json!({"allowed": {"control": true, "screen": false, "microphone": true}})));
        snap(&mut s, &format!("{tone}-restart"));
    }
    let mut s = stage(false, (400.0, 420.0));
    s.send(settings(json!({"allowed": {"control": true, "screen": false, "microphone": false}})));
    s.press("Allow Screen");
    snap(&mut s, "small-allow");
    let mut s = stage(false, (400.0, 420.0));
    s.press(LONG);
    snap(&mut s, "small-history");
    s.press("Settings");
    s.press("Wake phrase");
    snap(&mut s, "small-wake");
    let mut s = stage(true, (1100.0, 760.0));
    s.press("Settings");
    s.press("Memory");
    snap(&mut s, "wide-memory");
    // the first start on a Mac, step by step, with nothing there yet
    for (dark, tone) in [(false, "light"), (true, "dark")] {
        let new = |allowed: [bool; 3], more: Value| {
            let mut m = settings(json!({"cloud": false, "claude": false, "commands": [], "memory": {"about": [], "habits": [], "recent": []}, "allowed": {"control": allowed[0], "screen": allowed[1], "microphone": allowed[2]}}));
            m["settings"] = json!({"mode": "wake", "wake": [{"say": "Hey Dive", "heard": []}], "talk_key": "right option", "microphone": null, "model": "chatgpt", "memory": true});
            for (k, v) in more.as_object().into_iter().flatten() { m[k] = v.clone() }
            m
        };
        let waits = |s: &mut Stage, what: &str, hint: &str| {
            s.send(json!({"type": "listening", "on": what.is_empty(), "problem": null, "loads": what}));
            s.send(if what.is_empty() { state("idle", "", json!({})) } else { state("starting", what, json!({"hint": hint})) });
        };
        let begins = || {
            let mut s = Stage::new(true, (480.0, 640.0), NOW * 1000.0);
            s.app.l = if dark { dive_ui::app::DARK } else { dive_ui::app::LIGHT };
            s
        };
        let comes = "Dive hears you once it is here. It is 1.1 GB.";
        let mut s = begins();
        snap(&mut s, &format!("{tone}-first-0"));
        s.send(new([false; 3], json!({})));
        waits(&mut s, "Getting the speech model: 12 %", comes);
        snap(&mut s, &format!("{tone}-first-1-allow"));
        s.press("Allow Screen");
        s.send(new([true, false, true], json!({"chatgpt": {"on": false, "busy": true}})));
        snap(&mut s, &format!("{tone}-first-2-screen"));
        let mut s = begins();
        s.send(new([true; 3], json!({})));
        waits(&mut s, "No internet for the speech model", "Dive goes on where it was once the internet is back.");
        snap(&mut s, &format!("{tone}-first-3-offline"));
        s.press("Add a key");
        snap(&mut s, &format!("{tone}-first-4-key"));
        s.send(new([true; 3], json!({"claude": true})));
        s.press("History");
        waits(&mut s, "Getting the speech model ready", "This takes about a minute.");
        snap(&mut s, &format!("{tone}-first-5-waits"));
        waits(&mut s, "", "");
        snap(&mut s, &format!("{tone}-first-6-ready"));
        s.send(new([true, true, false], json!({"claude": true})));
        s.send(json!({"type": "listening", "on": false, "problem": dive_types::MIC_BLOCKED}));
        snap(&mut s, &format!("{tone}-first-7-deaf"));
    }
    let mut s = stage(false, (620.0, 520.0));
    s.send(json!({"type": "history", "tasks": []}));
    snap(&mut s, "empty");
    s.send(settings(json!({"cloud": false, "claude": false})));
    s.send(json!({"type": "listening", "on": false, "problem": "in use"}));
    snap(&mut s, "no-model");
}
