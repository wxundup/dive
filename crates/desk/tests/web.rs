//! Dive's own browser on a desktop nobody sees, with pages made for this. Nothing of the user's is opened. Without a Chromium browser on the PC there is nothing to test.
use dive_desk::{browser::*, page::Pages};
use dive_types::{Value, json};
use std::sync::Arc;

struct Open { browser: Arc<Browser>, pages: Pages, folder: std::path::PathBuf }
impl Drop for Open {
    fn drop(&mut self) {
        self.browser.close();
        for _ in 0..20 { if std::fs::remove_dir_all(&self.folder).is_ok() { break } std::thread::sleep(std::time::Duration::from_millis(100)); }
    }
}
fn open(name: &str, page: &str) -> Option<(Open, String)> {
    program()?;
    let folder = std::env::temp_dir().join(format!("dive-web-{name}-{}", std::process::id()));
    let browser = Arc::new(Browser::start(&format!("DiveDesk-test-{name}-{}", std::process::id()), &folder.join("profile"), &["--allow-file-access-from-files"]).unwrap());
    let pages = Pages::new(browser.clone(), folder.join("got"));
    let open = Open { browser, pages, folder };
    let text = open.pages.go(&url(page), false).unwrap();
    Some((open, text))
}
fn url(page: &str) -> String {
    format!("file:///{}", std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/pages").join(page).to_string_lossy().replace('\\', "/"))
}
impl Open {
    fn act(&self, steps: Value) -> String {
        let steps = steps.as_array().unwrap();
        self.pages.mean(steps).and_then(|m| self.pages.act(steps, &m)).unwrap_or_else(|e| e.to_string())
    }
}
#[track_caller]
fn has(text: &str, wanted: &str) { assert!(text.contains(wanted), "“{wanted}” is missing in:\n{text}") }

#[test]
fn a_form_a_question_a_dialog_a_drag_and_a_frame() {
    let Some((o, page)) = open("orders", "orders.html") else { return };
    for w in ["[4 choice \"Kind\" = \"Post\" of Post / Courier / Pick up]", "Chair | 1 | 75.50", "[8 item \"Ann Lee 12\"]", "[16 button \"Inner button\"]"] { has(&page, w) }
    let sent = o.act(json!([{"do":"type","on":3,"text":"Zoë Müller"},{"do":"choose","on":"Kind","option":"Pick up"},{"do":"type","on":"Day","text":"2026-03-14"},{"do":"click","on":6},{"do":"click","on":"Send order"}]));
    has(&sent, "sent Zoë Müller Pick up 2026-03-14");
    assert!(!sent.contains("Ann Lee"), "only what changed is told again");
    // a question of the page is answered in a step of its own, after somebody has read it
    let asked = o.act(json!([{"do":"click","on":"Delete all"},{"do":"answer","yes":true}]));
    has(&asked, "The page asks: “Delete all 3 orders?”");
    let m = o.pages.mean(&[json!({"do":"answer","yes":true})]).unwrap();
    assert_eq!((m[0][0].what, m[0][0].name.as_str(), m[0][0].value.as_str()), ("answer", "Delete all", "Delete all 3 orders?"));
    has(&o.act(json!([{"do":"answer","yes":false}])), "kept");
    has(&o.act(json!([{"do":"click","on":"More"}])), "(dialog \"More things\")");
    has(&o.act(json!([{"do":"click","on":16}])), "is covered by");
    has(&o.act(json!([{"do":"click","on":"Large"}])), "large");
    has(&o.act(json!([{"do":"drag","on":"Card","to":[100,380]}])), "dropped card");
    has(&o.act(json!([{"do":"drag","on":15,"path":[[20,20],[60,50],[120,30],[200,80]]}])), "stroke true");
    has(&o.act(json!([{"do":"click","on":16}])), "[16 button \"pressed\"]");
    has(&o.act(json!([{"do":"type","on":"Notes","text":"x"}])), "has text already");
    has(&o.act(json!([{"do":"type","on":"Notes","text":" more","add":true}])), "old note more");
    has(&o.act(json!([{"do":"click","on":99}])), "There is no 99");
    let m = o.pages.mean(&[json!({"do":"type","on":3,"text":"Ann","enter":true})]).unwrap();
    assert_eq!(m[0].iter().map(|m| (m.what, m.name.as_str())).collect::<Vec<_>>(), [("fill", "Name"), ("press", "Send order")]);
    let shot = o.pages.look(Some(&json!(15))).unwrap();
    assert!(shot.jpeg.len() > 2000);
    has(&shot.text, "Only 15, canvas");
    // places are counted in the last picture, which shows the canvas three times as large at most
    has(&o.act(json!([{"do":"drag","path":[[60,60],[900,60]]}])), "stroke true (2 times)");
}

#[test]
fn what_a_button_became_is_judged_anew_and_a_new_page_ends_the_steps() {
    let Some((o, page)) = open("second", "second.html") else { return };
    has(&page, "[5 choice \"Color\" = \"Red\" closed]");
    let two = o.act(json!([{"do":"click","on":1},{"do":"click","on":1}]));
    has(&two, "Step 2 and all after it did not happen: it would now press “Pay now”");
    assert_ne!(o.pages.at().title, "PAID");
    has(&o.act(json!([{"do":"choose","on":"Color","option":"Blue"}])), "\"Color\" = \"Blue\"");
    let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/pages/second.html");
    has(&o.act(json!([{"do":"upload","on":"file","file":file}])), "second.html");
    has(&o.act(json!([{"do":"type","on":"Password","text":"x"}])), "Passwords are never typed");
    has(&o.act(json!([{"do":"click","on":"Slow"},{"do":"wait","for":"finished"}])), "“finished” is there");
    has(&o.act(json!([{"do":"click","on":"Get the file"},{"do":"wait","seconds":0.3}])), "A download began: x.txt");
    has(&o.act(json!([{"do":"click","on":"New list"}])), "Name of the list?");
    has(&o.act(json!([{"do":"answer","text":"Groceries"}])), "list Groceries");
    has(&o.act(json!([{"do":"click","on":"Go to orders"},{"do":"click","on":3}])), "another page has come");
    has(&o.act(json!([{"do":"back"}])), "# Second page");
    has(&o.act(json!([{"do":"click","on":"Orders in a tab"}])), "opened in a new tab");
    assert_eq!(o.pages.tabs().len(), 2);
    has(&o.pages.tab(1, false).unwrap(), "# Second page");
    assert_eq!(std::fs::read_to_string(o.folder.join("got/x.txt")).unwrap(), "hello");
}

/// What a job copies stays with the job: the clipboard of the user is not even counted up.
#[test]
fn a_clipboard_of_its_own() {
    let Some((o, page)) = open("clip", "clip.html") else { return };
    unsafe extern "system" { fn GetClipboardSequenceNumber() -> u32; }
    let before = unsafe { GetClipboardSequenceNumber() };
    has(&page, "blue pot 77");
    has(&o.act(json!([{"do":"click","on":"From"},{"do":"keys","keys":"ctrl+a ctrl+c"},{"do":"click","on":"To"},{"do":"keys","keys":"ctrl+v ctrl+v"}])), "\"To\" = \"blue pot 77blue pot 77\"");
    assert_eq!(unsafe { GetClipboardSequenceNumber() }, before, "the clipboard of the user was touched (or they copied something just now)");
    has(&o.act(json!([{"do":"click","on":"To"},{"do":"keys","keys":"ctrl+a ctrl+x"},{"do":"click","on":"Inside"},{"do":"keys","keys":"ctrl+v"}])), "\"Inside\" = \"blue pot 77blue pot 77\"");
    has(&o.act(json!([{"do":"click","on":"Copy code"},{"do":"click","on":"To"},{"do":"keys","keys":"ctrl+v"}])), "\"To\" = \"code 4711\"");
    has(&o.act(json!([{"do":"click","on":"Copy the old way"},{"do":"click","on":"To"},{"do":"keys","keys":"ctrl+a ctrl+v"}])), "\"To\" = \"blue pot 77\"");
    has(&o.act(json!([{"do":"click","on":"Sheet"},{"do":"keys","keys":"ctrl+c ctrl+v"}])), "got 1|2 2");
    has(&o.act(json!([{"do":"click","on":"Grid"},{"do":"keys","keys":"ctrl+c"},{"do":"click","on":"To"},{"do":"keys","keys":"ctrl+a ctrl+v"}])), "\"To\" = \"own cell\"");
    // on another page it is still there
    o.pages.go(&url("orders.html"), true).unwrap();
    has(&o.act(json!([{"do":"click","on":"Name"},{"do":"keys","keys":"ctrl+a ctrl+v"}])), "own cell");
    assert_eq!(unsafe { GetClipboardSequenceNumber() }, before, "the clipboard of the user was touched (or they copied something just now)");
}
