//! Draws Dive in the states of tests/shots.py into pictures, without a window: shots <folder> <states | cards | research | look | behind | code | ask | accounts | morph | written>
use dive_types::{Value, json};
use dive_ui::stage::Stage;
use std::path::PathBuf;

struct Shots {
    s: Stage,
    out: PathBuf,
    name: String,
    n: usize,
    now: f64,
}
fn mix(mut a: Value, b: Value) -> Value {
    if let (Some(a), Value::Object(b)) = (a.as_object_mut(), b) {
        a.extend(b);
    }
    a
}
impl Shots {
    fn st(&mut self, phase: &str, text: &str, hint: &str, more: Value) {
        self.s.send(mix(json!({"type": "state", "phase": phase, "text": text, "hint": hint, "running": false}), more));
    }
    fn step(&mut self, text: &str, kind: &str) {
        self.s.send(json!({"type": "step", "step": {"text": text, "kind": kind, "t": 1.2}}));
    }
    fn go(&mut self, ms: f64) {
        self.s.go(ms);
    }
    fn talk(&mut self, n: usize) {
        for i in 0..n {
            self.s.send(json!({"type": "level", "value": 0.25 + 0.7 * ((i * 7) % 5) as f64 / 5.0}));
            self.go(35.0);
        }
    }
    fn press(&mut self, name: &str) {
        if !self.s.press(name) {
            eprintln!("{}-{}: no {name}", self.name, self.n);
        }
        self.go(30.0);
    }
    fn snap(&mut self, high: f32) {
        let to = self.out.join(format!("{}-{}", self.name, self.n));
        self.n += 1;
        std::fs::write(to.with_extension("png"), self.s.picture(high, 1.0).png()).expect("a file");
        std::fs::write(to.with_extension("json"), self.s.dump().to_string()).expect("a file");
    }
    fn tasks(&self) -> Vec<Value> {
        let now = self.now;
        let steps = json!([{"text": "Open Notepad", "kind": "open", "t": 0.7}, {"text": "Type “Milk, eggs, rye bread”", "kind": "type", "t": 1.4}, {"text": "Make it two dozen eggs", "kind": "you", "t": 1.9}, {"text": "Press ctrl+s", "kind": "key", "t": 2.9}]);
        vec![json!({"at": now - 300.0, "command": "Write a shopping list in Notepad", "steps": steps, "result": "Done", "status": "done", "secs": 3.1}),
            json!({"at": now - 4000.0, "command": LONG, "steps": [{"text": "Click Dana", "kind": "click", "t": 0.8}], "result": DANA, "status": "done", "secs": 2.2}),
            json!({"at": now - 90000.0, "command": "Delete the old screenshots", "steps": [], "result": "Stopped", "status": "stopped", "secs": 4.0}),
            json!({"at": now - 91000.0, "command": "Open the control panel", "steps": [], "result": "Haiku did not answer in time", "status": "error", "secs": 25.0}),
            json!({"at": now - 92000.0, "command": "Next tab", "steps": [], "result": "Done", "status": "done", "secs": 0.2}), json!({"at": now - 93000.0, "command": "Turn the volume down", "steps": [], "result": "Done", "status": "done", "secs": 0.3}),
            json!({"at": now - 94000.0, "command": "Scroll to the bottom", "steps": [], "result": "Done", "status": "done", "secs": 0.2})]
    }
    fn base(&mut self, tasks: usize) {
        self.s.send(json!({"type": "settings", "settings": {"mode": "wake", "talk_key": "right ctrl", "microphone": "Microphone (Yeti Orb), MME", "idle_mark": true, "model": "glm"}, "cloud": true, "claude": true,
            "commands": [{"name": "morning setup", "about": "Opens Discord, mail and the music player", "inputs": [], "script": false}, {"name": "tidy downloads", "about": "Sorts the files in Downloads into folders by type", "inputs": ["folder"], "script": true}],
            "keys": ["right ctrl", "right alt", "caps lock", "f8"], "mics": [["Microphone (Yeti Orb), MME", "Microphone (Yeti Orb)"], ["Headset (Buds), MME", "Headset (Buds)"]]}));
        self.s.send(json!({"type": "listening", "on": true, "problem": null}));
        self.s.send(json!({"type": "limits", "windows": {"five_hour": {"utilization": 0.03, "resetsAt": self.now + 7000.0}, "seven_day": {"utilization": 0.63, "resetsAt": self.now + 180000.0}}}));
        let mut all = self.tasks();
        all.truncate(tasks);
        self.s.send(json!({"type": "history", "tasks": all}));
        self.st("idle", "", "", json!({}));
    }
    fn card(&mut self, card: Value) {
        self.st("say", "x", "", json!({"card": card}));
        self.go(1300.0);
        self.snap(0.0);
    }
    fn open(&mut self) {
        self.s.send(json!({"type": "open"}));
    }
    fn close(&mut self) {
        self.s.send(json!({"type": "close"}));
    }
    fn settings(&mut self) {
        self.press("Settings");
        self.go(700.0);
    }
    /// The buttons of the rows, from the top.
    fn row(&mut self, n: usize) {
        let all = self.s.nodes(|n, _| n.expanded.is_some().then(|| n.name.clone()));
        self.press(&all[n].clone());
        self.go(600.0);
    }
}
/// The cards the page was measured with (tests/golden/ui.py).
fn sample() -> Vec<Value> {
    let all: Value = include_str!("../tests/golden/cards.json").parse().expect("cards");
    all.as_array().expect("a list").iter().map(|c| c["card"].clone()).collect()
}
const LONG: &str = "What does the second email say and does it need a reply before the end of the week, because I am away from Thursday";
const DANA: &str = "Dana wants to know if Friday lunch works. She needs an answer by Thursday.";

fn main() {
    let (out, name) = (PathBuf::from(std::env::args().nth(1).expect("a folder")), std::env::args().nth(2).expect("what to draw"));
    std::fs::create_dir_all(&out).expect("a folder");
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64());
    let mut x = Shots { s: Stage::new(false, (760.0, 1100.0), now * 1000.0), out, name: name.clone(), n: 0, now };
    assert!(x.s.paint().has_fonts(), "get the font first: dive --get-models --only-font");
    x.base(9);
    x.go(900.0);
    let run = json!({"running": true});
    let on = |kind: &str| json!({"running": true, "kind": kind});
    match name.as_str() {
        "states" => {
            x.snap(230.0);
            x.s.send(json!({"type": "listening", "on": false}));
            x.go(2200.0);
            x.snap(230.0);
            x.s.send(json!({"type": "listening", "on": true}));
            x.s.send(json!({"type": "hover", "on": true}));
            x.go(700.0);
            x.snap(230.0);
            x.s.send(json!({"type": "hover", "on": false}));
            for text in ["", "Write a shopping list in Notepad", "Write a shopping list in Notepad with milk and two dozen eggs and rye bread and then save it on the desktop as"] {
                x.st("listening", text, "", json!({}));
                x.talk(14);
                x.snap(230.0);
            }
            x.st("working", "Write a shopping list in Notepad", "", run.clone());
            x.go(150.0);
            for (text, kind) in [("Open Notepad", "open"), ("Type “Milk, eggs, rye bread”", "type"), ("Make it two dozen eggs", "you"), ("Press ctrl+s", "key")] {
                x.step(text, kind);
                x.st("working", text, "", on(kind));
                x.go(350.0);
            }
            x.snap(230.0);
            x.go(3200.0);
            x.snap(230.0);
            x.step("Play: reach 5 points", "reflex");
            x.st("working", "Play: reach 5 points", "", on("reflex"));
            x.go(500.0);
            x.snap(230.0);
            x.st("listening", "and turn on the weekly", "", run.clone());
            x.step("Type “Anna Smith”", "type");
            x.talk(12);
            x.snap(230.0);
            for (phase, text, hint, ms) in [("asking", "Permanently deletes 14 files", "x", 700.0), ("done", "Done", "5 steps in 3.1 s", 700.0), ("say", DANA, "", 900.0), ("stopped", "Stopped", "Say what to do instead, or “continue”", 700.0),
                ("error", "Can't open the microphone", "Pick another one in settings, or check that it is plugged in", 700.0), ("say", &[DANA, LONG, DANA, LONG].join(" "), "", 1200.0)] {
                x.st(phase, text, hint, if phase == "asking" { run.clone() } else { json!({}) });
                x.go(ms);
                x.snap(230.0);
            }
            x.st("idle", "", "", json!({}));
            x.open();
            x.go(900.0);
            x.snap(0.0);
            // the page has a hidden row above the others, so its script opens nothing here, and nothing in the settings
            x.snap(0.0);
            x.row(0);
            x.snap(0.0);
            x.settings();
            x.snap(0.0);
            x.snap(0.0);
            x.base(0);
            x.press("Settings");
            x.go(700.0);
            x.snap(0.0);
        }
        "beside" => {
            // a task goes on while they ask, draw and have something else done
            let under = |text: &str, kind: &str| json!({"running": true, "under": {"text": text, "kind": kind}});
            x.st("working", "Fill in the order form with the addresses from my list", "", run.clone());
            x.go(150.0);
            for text in ["Click Street", "Type “14 Harbour Road”"] {
                x.step(text, if text.starts_with('C') { "click" } else { "type" });
                x.st("working", text, "", on(if text.starts_with('C') { "click" } else { "type" }));
                x.go(600.0);
            }
            x.snap(230.0);
            x.st("listening", "what model are", "", under("Type “14 Harbour Road”", "type"));
            x.talk(14);
            x.snap(230.0);
            x.st("say", "I’m running on Haiku 5.5", "", under("Type “14 Harbour Road”", "type"));
            x.go(900.0);
            x.snap(230.0);
            x.step("Click Post code", "click");
            x.st("say", "I’m running on Haiku 5.5", "", under("Click Post code", "click"));
            x.go(60.0);
            x.snap(230.0);
            x.go(600.0);
            x.snap(230.0);
            x.st("working", "what’s the difference between these two plans", "", under("Click Post code", "click"));
            x.go(700.0);
            x.snap(230.0);
            x.st("working", "Circle the total", "", mix(under("Type “2130 Ashgrove, Unit 7, second floor, left door”", "type"), json!({"kind": "mark"})));
            x.go(700.0);
            x.snap(230.0);
            x.st("done", "Done", "", under("Press tab", "key"));
            x.go(700.0);
            x.snap(230.0);
            x.st("say", DANA, "", under("Fill in the order form with the addresses from my list", ""));
            x.go(1000.0);
            x.snap(230.0);
            x.st("say", "I’ll go on in Excel, the mouse is yours", "", under("Goes on without the mouse", "aside"));
            x.go(900.0);
            x.snap(230.0);
            x.st("say", "x", "", mix(under("Type “Rotterdam”", "type"), json!({"card": sample()[0].clone()})));
            x.go(1300.0);
            x.snap(0.0);
        }
        "written" => {
            // what Dive says is typed on the screen, so the bar only shows that it listens
            let on_screen = |more: Value| mix(json!({"written": true, "with": 40.0}), more);
            x.st("working", "Open Notepad", "", on("open"));
            x.go(600.0);
            x.st("done", "Done", "", json!({"with": 40.0}));
            for ms in [120.0, 700.0, 9000.0] {
                x.go(ms);
                x.snap(230.0);
            }
            x.st("say", DANA, "", on_screen(json!({})));
            x.go(700.0);
            x.snap(230.0);
            x.st("say", DANA, "", on_screen(json!({"running": true, "under": {"text": "Type “14 Harbour Road”", "kind": "type"}})));
            x.go(900.0);
            x.snap(230.0);
            x.st("say", "x", "", on_screen(json!({"card": sample()[0].clone()})));
            x.go(1300.0);
            x.snap(0.0);
            x.st("say", "x", "", on_screen(json!({"card": {"title": "The cheaper printer wins", "text": "x", "view": null, "job": "1", "files": 1}})));
            x.go(1300.0);
            x.snap(0.0);
        }
        "cards" => {
            for card in sample().into_iter().take(8) {
                x.card(card);
            }
            x.st("idle", "", "", json!({}));
            x.s.send(json!({"type": "ink", "on": true}));
            x.s.send(json!({"type": "hover", "on": true}));
            x.go(800.0);
            x.snap(0.0);
        }
        "research" => {
            for (text, kind) in [("Search music with lyrics and reading comprehension", "search"), ("Read journalofcognition.org", "read")] {
                let began = (x.s.app.epoch() - 12000.0) / 1000.0;
                x.st("research", text, "Research", json!({"kind": kind, "began": began}));
                x.go(900.0);
                x.snap(230.0);
            }
            for card in sample().into_iter().filter(|c| c["title"].as_str().is_some_and(|t| t.starts_with("Lyrics"))) {
                x.card(card);
            }
            x.open();
            x.go(700.0);
            x.settings();
            x.press("Wake phrase");
            x.go(500.0);
            for (teach, note, all) in [(None, "", vec![("Hey Dive", vec![])]), (None, "“Stop” comes up too often in normal talk. Pick a rarer word", vec![("Hey Dive", vec![])]), (Some(("Zorblax", "Zor blacks")), "", vec![("Hey Jarvis", vec![]), ("Zorblax", vec!["zor blacks"])]),
                (None, "", vec![("Hey Jarvis", vec![]), ("Assistant", vec![]), ("Zorblax", vec!["zor blacks", "so black"])])] {
                let all: Vec<Value> = all.into_iter().map(|(say, heard)| json!({"say": say, "heard": heard})).collect();
                x.s.send(json!({"type": "settings", "settings": {"wake": all}, "notes": if note.is_empty() { json!({}) } else { json!({"wake": note}) }, "claude": true}));
                x.s.send(match teach { Some((say, heard)) => json!({"type": "teach", "say": say, "heard": [heard], "of": 3}), None => json!({"type": "teach", "say": null, "heard": [], "of": 3}) });
                x.go(600.0);
                x.snap(0.0);
            }
            x.close();
            let t = mix(x.tasks()[0].clone(), json!({"command": "Why do cats purr", "result": "Mostly to keep calm.", "report": "a.html"}));
            x.s.send(json!({"type": "history", "tasks": [t]}));
            x.st("idle", "", "", json!({}));
            x.go(500.0);
            x.open();
            x.go(700.0);
            x.snap(0.0);
        }
        "look" => {
            x.open();
            x.go(700.0);
            x.settings();
            x.press("Character");
            x.go(800.0);
            x.snap(0.0);
            let pick = |x: &mut Shots, name: &str| {
                x.press(name);
                for (name, v) in x.s.calls() {
                    if name == "set" {
                        x.s.send(json!({"type": "settings", "settings": v, "cloud": true, "claude": true}));
                    }
                }
                x.go(150.0);
            };
            for names in [["Moss", "Round ears", "Headphones"], ["Sky", "Pointed ears", "Bow tie"], ["Rose", "Floppy ears", "Beanie"], ["Slate", "Paddle ears", "Nothing"]] {
                for name in names {
                    pick(&mut x, name);
                }
                x.go(600.0);
                x.snap(0.0);
            }
            pick(&mut x, "Apricot");
            x.close();
            x.go(700.0);
            x.s.send(json!({"type": "overhear", "on": true}));
            x.go(700.0);
            x.snap(0.0);
            x.st("working", "Type “Milk, eggs”", "", on("type"));
            x.step("Type “Milk, eggs”", "type");
            x.go(700.0);
            x.snap(230.0);
            x.s.send(json!({"type": "overhear", "on": false}));
            x.go(700.0);
            x.snap(230.0);
            x.st("done", "Done", "1 step in 1.1 s", json!({}));
            x.s.send(json!({"type": "overhear", "on": true}));
            x.go(700.0);
            x.snap(230.0);
        }
        "behind" => {
            let jobs = |x: &mut Shots, all: &[(&str, &str, &str)]| {
                let began = x.s.app.epoch() / 1000.0 - 75.0;
                let all: Vec<Value> = all.iter().enumerate().map(|(i, (t, a, b))| json!({"id": i.to_string(), "title": t, "status": a, "step": b, "steps": 4, "began": began, "secs": 75, "result": "", "model": "claude-opus-5-6"})).collect();
                x.s.send(json!({"type": "jobs", "jobs": all}));
            };
            let three = "Compare the three printers";
            jobs(&mut x, &[(three, "working", "Read tomsguide.com")]);
            x.go(700.0);
            x.snap(0.0);
            x.s.send(json!({"type": "hover", "on": true}));
            x.go(800.0);
            x.snap(0.0);
            jobs(&mut x, &[(three, "asking", "")]);
            x.go(700.0);
            x.snap(0.0);
            x.s.send(json!({"type": "hover", "on": false}));
            x.open();
            x.go(900.0);
            x.snap(0.0);
            jobs(&mut x, &[(three, "working", "Read tomsguide.com"), ("When the export is finished", "waiting", "Watching Exporter"), ("Sum up the week", "asking", "")]);
            x.go(600.0);
            x.snap(0.0);
            let many: Vec<String> = (0..7).map(|i| format!("Task number {i}")).collect();
            jobs(&mut x, &many.iter().map(|t| (t.as_str(), "working", "Search")).collect::<Vec<_>>());
            x.go(600.0);
            x.snap(0.0);
            x.close();
            jobs(&mut x, &[]);
            x.go(600.0);
            x.st("say", "The cheaper printer wins.", "", json!({"card": {"title": three, "text": "The cheaper printer wins. Its price is from March, so check it before you order.", "view": null, "job": "1", "files": 1}}));
            x.go(1200.0);
            x.snap(0.0);
        }
        "code" => {
            let script = "$out = Join-Path $Pictures 'Small'; New-Item -ItemType Directory -Force $out | Out-Null\nGet-ChildItem $a.folder -Filter *.png | ForEach-Object { Copy-Item $_.FullName (Join-Path $out $_.Name) }\nWrite-Output 'Copied'";
            x.st("asking", "Run this script? Copies every PNG in a folder to Pictures, Small", "x", json!({"running": true, "code": format!("{script}\nfolder = C:/Users/me/Downloads")}));
            x.go(900.0);
            x.snap(0.0);
            x.st("asking", "Run this script? Sorts files", "x", json!({"running": true, "code": format!("{script}\n").repeat(5)}));
            x.go(900.0);
            x.snap(0.0);
            x.st("idle", "", "", json!({}));
            x.open();
            x.go(900.0);
            x.settings();
            x.press("Saved commands");
            x.go(700.0);
            x.snap(0.0);
        }
        "ask" => {
            let (text, hint) = ("Send “I can come on Friday” in @Mira - Discord?", "Say yes or no, or what to change");
            for (text, hint, heard, code) in [(text, hint, "", ""), (text, hint, "yeah go for it", ""), (text, hint, "… can you change it to Saturday and say that I will bring the", ""), (text, "It goes to Mira, on Discord, as “I can come on Friday.”", "", ""), (text, "You’re on a call, so say “allow it”", "", ""),
                ("Run this script? Moves the photos from Downloads to Pictures", "It moves every .jpg file from Downloads into Pictures. Nothing else.", "", "Get-ChildItem $Downloads -Filter *.jpg | Move-Item -Destination $Pictures")] {
                x.st("asking", text, hint, json!({"running": true, "heard": heard, "code": code}));
                x.go(700.0);
                x.snap(if code.is_empty() { 230.0 } else { 0.0 });
            }
        }
        // working by voice alone: the settings for it, the modes, and what it says there
        "access" => {
            x.s.send(json!({"type": "settings", "settings": {"hands_free": true}}));
            x.open();
            x.go(900.0);
            x.settings();
            x.go(600.0);
            x.snap(0.0);
            x.press("When I pause");
            x.go(600.0);
            x.snap(0.0);
            // with Claude there are the rows for work in the background too
            x.s.send(json!({"type": "settings", "settings": {"hands_free": true, "model": "haiku", "background_model": "opus"}, "claude": true}));
            x.go(600.0);
            x.press("Background browser");
            x.go(600.0);
            x.snap(0.0);
            x.close();
            x.go(500.0);
            for (phase, text, hint) in [("listening", "Dictation", "Say “stop dictation” to end"), ("listening", "Spelling", "Say the letters, or “stop spelling”"), ("say", "There are several. Say the number", ""), ("say", "Holding. Say “let go” to end", ""), ("say", "I can’t see “banana” here. Say “show numbers”", ""),
                ("say", "1  whether\n2  Weather\n3  weathers\n4  wether", "Say a number, say it again, or “spell that”"), ("say", "Say “show numbers”, “click save”, “show grid”, “scroll down”, “press enter”, “switch to mail”, “start dictation”, “again”, “undo that”, “go to sleep”", ""), ("say", "Sleeping", "Say “wake up” to go on")] {
                x.st(phase, text, hint, json!({}));
                x.go(900.0);
                x.snap(230.0);
            }
            let rows = json!([["Click", "click save\nshow numbers, then 12"], ["Place", "show grid, then 1 to 9, then click"], ["Drag", "drag 3 to 9\ndrag invoice to archive"], ["Scroll", "scroll down\nkeep scrolling down, then stop"], ["Keys", "press enter\npress control s"], ["Write", "start dictation, then stop dictation"], ["Correct", "scratch that\nreplace cat with dog"], ["Apps", "switch to mail\nclose the window"], ["Sound", "volume 40\npause the music"], ["Answer", "make it bigger\nget rid of it"], ["Repeat", "again\nundo that"], ["Rest", "go to sleep, then wake up"]]);
            x.st("say", "What you can say", "", json!({"card": {"title": "What you can say", "text": "", "view": {"kind": "table", "columns": ["", ""], "rows": rows}}}));
            x.go(900.0);
            x.snap(0.0);
        }
        "accounts" => {
            let no = json!({"on": false, "busy": false, "email": "", "models": []});
            let me = json!({"on": true, "busy": false, "email": "someone@example.com", "models": [["a", "GPT-6.3 Astra"], ["b", "GPT-6 Luna"]], "model": "b"});
            x.base(0);
            x.s.send(json!({"type": "settings", "settings": {"model": "haiku"}, "chatgpt": no, "cloud": false, "claude": false, "commands": []}));
            x.open();
            x.go(900.0);
            x.snap(0.0);
            x.close();
            x.go(500.0);
            for (open, model, more) in [("ChatGPT", "haiku", json!({})), ("ChatGPT", "haiku", json!({"chatgpt": mix(no.clone(), json!({"busy": true}))})), ("ChatGPT Signed", "chatgpt", json!({"chatgpt": me, "claude": true})),
                ("OpenRouter", "haiku", json!({"notes": {"openrouter": "OpenRouter does not know this key"}})), ("OpenRouter", "glm", json!({"cloud": true})), ("Model", "glm", json!({"cloud": true, "claude": true}))] {
                x.base(0);
                let m = json!({"type": "settings", "settings": {"mode": "wake", "talk_key": "right ctrl", "idle_mark": true, "model": model}, "keys": ["f8"], "mics": [], "commands": [], "cloud": false, "claude": false, "chatgpt": no, "notes": {}});
                x.s.send(mix(m, more));
                x.open();
                x.go(700.0);
                x.settings();
                x.press(open);
                x.go(600.0);
                x.snap(0.0);
                x.close();
                x.go(500.0);
            }
        }
        "morph" => {
            let high = std::env::args().nth(3).and_then(|a| a.parse().ok()).unwrap_or(230.0);
            let film = |x: &mut Shots, then: f64| {
                for _ in 0..6 {
                    x.go(22.0);
                    x.snap(high);
                }
                x.go(then);
            };
            x.st("listening", "Write a shopping", "", json!({}));
            film(&mut x, 400.0);
            x.st("working", "Open Notepad", "", run.clone());
            x.step("Open Notepad", "open");
            x.go(300.0);
            x.step("Press ctrl+n", "key");
            x.st("working", "Press ctrl+n", "", run.clone());
            film(&mut x, 400.0);
            x.st("asking", "Permanently deletes 14 files", "", run);
            film(&mut x, 500.0);
            x.st("done", "Done", "2 steps in 1.1 s", json!({}));
            film(&mut x, 500.0);
            x.st("idle", "", "", json!({}));
            film(&mut x, 500.0);
            x.open();
            film(&mut x, 0.0);
        }
        _ => eprintln!("no {name}"),
    }
}
