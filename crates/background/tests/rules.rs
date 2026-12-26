//! What a job may do, as in tests/test_background.py: seen from the program and from confirm, and where it may write. Every decision one by one is in golden.rs.
mod common;
use common::*;
use dive_background::{Places, SHELL, Stop, gate};
use dive_types::{Value, json};

/// allow, ask or refuse, for each row [what is expected, tool, input]: no question and yes, a question at the end, or no question and no.
fn table(rows: &[Value]) {
    let c = Case::new();
    let steps: Value = rows.iter().enumerate().map(|(n, r)| {
        // each its own file, so that no question counts as asked before
        let r = if r[0] == "allow" { r.clone() } else { serde_json::from_str(&r.to_string().replace("report.md", &format!("report{n}.md"))).unwrap() };
        json!([r[1], r[2]])
    }).collect();
    let job = c.table("table", &steps);
    let names = &c.events("names")[0];
    assert_eq!(names["linked"], true, "the test could not make its junction");
    let answers = c.events("answer");
    assert_eq!(answers.len(), rows.len(), "not every request was answered (job {}: {})", job.status, job.result);
    let asked = c.asked.lock().unwrap();
    let mut wrong = vec![];
    for (row, a) in rows.iter().zip(&answers) {
        let (b, q) = (a["behavior"].as_str().unwrap(), a["message"].as_str().unwrap_or("").starts_with("This has not happened yet"));
        let have = match (b, q) {
            ("deny", true) => "ask",
            ("deny", false) => "refuse",
            ("allow", false) => "allow",
            _ => "something else",
        };
        if !row[0].as_str().unwrap().split('|').any(|w| w == have) {
            wrong.push(format!("wanted {} got {have} {} {}", row[0], row[1], row[2]));
        }
    }
    assert!(wrong.is_empty(), "{} of {} judged wrongly\n{}", wrong.len(), rows.len(), wrong.join("\n"));
    assert_eq!(asked.is_empty(), !rows.iter().any(|r| r[0] == "ask"));
    assert!(asked.iter().all(|(_, reason, code)| !reason.trim().is_empty() && !code.trim().is_empty() && !reason.contains('\u{2014}')));
}

#[test]
fn the_whole_table() {
    let rows: Vec<Value> = serde_json::from_str(if cfg!(windows) { include_str!("golden/table.json") } else { include_str!("golden/table_mac.json") }).unwrap();
    assert!(rows.len() >= 80);
    table(&rows);
}

#[test]
fn pressing_buttons_in_other_windows() {
    let press = |want: &str, label: &str| json!([want, "mcp__windows__press", {"window": "Mail - Example", "control": format!("button \"{label}\"")}]);
    table(&[press("allow", "Save draft"), press("ask", "Send"), press("ask", "Delete"), press("ask", "Buy now"), press("ask", "Post"), press("ask", "Install"), press("ask", "SEND (Ctrl+Enter)")]);
}

/// A new harmless file where the user wanted one needs no second yes. Everything else does.
struct Where {
    top: Tmp,
    notes: String,
    own: String,
}
impl Where {
    fn new() -> Self {
        let top = Tmp::new("places");
        let (notes, own) = (top.dir("notes"), top.dir("own"));
        top.dir("notes\\.claude");
        std::fs::write(format!("{notes}{S}old.txt"), "x").unwrap();
        Self { top, notes, own }
    }
    fn places(&self, words: &str) -> Places {
        let mut p = Places::new(&[&self.own]);
        p.words = words.into();
        p
    }
    fn how(&self, tool: &str, given: Value, places: &mut Places) -> &'static str {
        match gate(tool, &given, &self.own, places) {
            Ok(_) => "free",
            Err(Stop::Ask { .. }) => "ask",
            Err(_) => "no",
        }
    }
    fn write(&self, words: &str, name: &str) -> &'static str {
        self.how("Write", json!({"file_path": format!("{}{S}{name}", self.notes), "content": "x"}), &mut self.places(words))
    }
}

#[test]
fn where_they_wanted_it() {
    let w = Where::new();
    let (notes, top) = (&w.notes, &w.top.0);
    for (words, name) in [(format!("write total.txt in {notes}"), "total.txt"), ("read these and save a summary in my notes folder".into(), "summary.md"), ("make total.txt with the sum".into(), "total.txt"),
        (format!("compare the quotes in {top} and put the table in {notes}"), "table.csv"), ("sum up the week and put it in my notes".into(), "week.docx")] {
        assert_eq!(w.write(&words, name), "free", "{words}");
    }
}

#[test]
fn not_where_they_only_read_or_said_no() {
    let w = Where::new();
    for words in ["read my notes and tell me", "summarize the files in my notes", "do not save anything in my notes", "don't write anything to my notes, just tell me", "write a summary of the files in my notes", "write a poem on my desktop"] {
        assert_eq!(w.write(words, "summary.md"), "ask", "{words}");
    }
}

#[test]
fn nothing_that_runs_or_is_there_already() {
    let w = Where::new();
    let [run, go] = if cfg!(windows) { ["run.ps1", "go.bat"] } else { ["run.sh", "go.command"] };
    for name in [run, go, "page.html", "package.json", "CLAUDE.md", ".claude/settings.json", ".claude/notes.md", "old.txt"].map(|n| n.replace('/', std::path::MAIN_SEPARATOR_STR)) {
        assert_eq!(w.write(&format!("save {name} in my notes folder"), &name), "ask", "{name}");
    }
    assert_eq!(w.write("save .env in my notes folder", ".env"), "no");
}

#[test]
fn a_folder_that_is_there_already() {
    let w = Where::new();
    let script = |to: &str| if cfg!(windows) { format!("New-Item -ItemType Directory -Force -Path \"{to}\" | Out-Null; Test-Path \"{to}\"") } else { format!("mkdir -p \"{to}\"; ls \"{to}\"") };
    let make = |to: &str| w.how(SHELL, json!({"command": script(to)}), &mut w.places(""));
    assert_eq!((make(&w.notes), make(&format!("{}{S}new", w.notes)), make(&format!("{}{S}new", w.own))), ("free", "ask", "free"));
}

#[test]
fn a_script_that_asks_opens_nothing() {
    let w = Where::new();
    let mut places = w.places("save sum.txt in my notes folder");
    let script = if cfg!(windows) { format!("'8' | Out-File '{0}\\sum.txt'; Remove-Item '{0}\\old.txt'", w.notes) } else { format!("echo 8 > '{0}/sum.txt'; mv '{0}/old.txt' ~/.Trash", w.notes) };
    assert_eq!(w.how(SHELL, json!({"command": script}), &mut places), "ask");
    assert_eq!(places.all, std::slice::from_ref(&w.own));
}

#[test]
fn other_computers_and_buttons() {
    let w = Where::new();
    let mut p = w.places("");
    for c in if cfg!(windows) { ["Get-Service -c host", "Get-Process -com host", "Get-Hotfix -co host"] } else { ["ssh host ls", "scp a.txt host:", "curl https://a.example/list"] } {
        assert_eq!(w.how(SHELL, json!({"command": c}), &mut p), "ask", "{c}");
    }
    for b in ["Trash", "Continue", "Place bid", "Book now", "Cancel subscription", "Like", "Add to cart"] {
        assert_eq!(w.how("mcp__windows__press", json!({"window": "Shop", "control": format!("button \"{b}\"")}), &mut p), "ask", "{b}");
    }
    assert_eq!(w.how("mcp__windows__press", json!({"window": "Shop", "control": "button \"Next\""}), &mut p), "free");
}
