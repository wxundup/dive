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
    let browser = Arc::new(Browser::start(&format!("DiveDesk-test-{name}-{}", std::process::id()), &folder.join("profile"), &["--allow-file-access-from-files", "--use-mock-keychain"]).unwrap());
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
    /// The file has come, now or a little later: a slow PC needs seconds before a download as much as begins.
    #[track_caller]
    fn downloaded(&self, mut text: String) {
        for _ in 0..30 {
            if text.contains("Downloaded: ") { return }
            text = self.act(json!([{"do":"wait","seconds":1}]));
        }
        panic!("no file came: {text}")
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
    let begun = std::time::Instant::now();
    let asked = o.act(json!([{"do":"click","on":"Delete all"},{"do":"answer","yes":true}]));
    assert!(begun.elapsed().as_secs() < 5, "a page that asks something answers nothing else, so nothing may wait for it: {:?}", begun.elapsed());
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
    o.downloaded(o.act(json!([{"do":"click","on":"Get the file"}])));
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
    let before = dive_desk::canvas::count();
    has(&page, "blue pot 77");
    has(&o.act(json!([{"do":"click","on":"From"},{"do":"keys","keys":"ctrl+a ctrl+c"},{"do":"click","on":"To"},{"do":"keys","keys":"ctrl+v ctrl+v"}])), "\"To\" = \"blue pot 77blue pot 77\"");
    assert_eq!(dive_desk::canvas::count(), before, "the clipboard of the user was touched (or they copied something just now)");
    has(&o.act(json!([{"do":"click","on":"To"},{"do":"keys","keys":"ctrl+a ctrl+x"},{"do":"click","on":"Inside"},{"do":"keys","keys":"ctrl+v"}])), "\"Inside\" = \"blue pot 77blue pot 77\"");
    has(&o.act(json!([{"do":"click","on":"Copy code"},{"do":"click","on":"To"},{"do":"keys","keys":"ctrl+v"}])), "\"To\" = \"code 4711\"");
    has(&o.act(json!([{"do":"click","on":"Copy the old way"},{"do":"click","on":"To"},{"do":"keys","keys":"ctrl+a ctrl+v"}])), "\"To\" = \"blue pot 77\"");
    has(&o.act(json!([{"do":"click","on":"Sheet"},{"do":"keys","keys":"ctrl+c ctrl+v"}])), "got 1|2 2");
    has(&o.act(json!([{"do":"click","on":"Grid"},{"do":"keys","keys":"ctrl+c"},{"do":"click","on":"To"},{"do":"keys","keys":"ctrl+a ctrl+v"}])), "\"To\" = \"own cell\"");
    // on another page it is still there
    o.pages.go(&url("orders.html"), true).unwrap();
    has(&o.act(json!([{"do":"click","on":"Name"},{"do":"keys","keys":"ctrl+a ctrl+v"}])), "own cell");
    assert_eq!(dive_desk::canvas::count(), before, "the clipboard of the user was touched (or they copied something just now)");
}

#[test]
fn rows_words_moments_and_downloads() {
    let Some((o, page)) = open("rows", "rows.html") else { return };
    // what lights up under the mouse has a number. A frame around a link has none
    assert_eq!(page.matches(" item]").count(), 3, "{page}");
    // and what has none is found by its words
    has(&o.act(json!([{"do":"click","on":"Spring plan"}])), "opened 2");
    has(&o.act(json!([{"do":"click","on":"Plain words that only a script listens to"}])), "heard");
    let two = o.act(json!([{"do":"click","on":"Bo Park"}]));
    has(&two, "“Bo Park” is there 2 times");
    has(&two, "“Bo Park Lunch”");
    has(&o.act(json!([{"do":"click","on":"Nobody"}])), "There is no “Nobody” on the page now");
    // a place beside a thing is meant from its corner, or in the picture they have just seen
    has(&o.act(json!([{"do":"click","on":"line","x":10,"y":20}])), "line 10,20");
    o.pages.look(None).unwrap();
    has(&o.act(json!([{"do":"click","on":"line","x":650,"y":340}])), "line 50,40");
    has(&o.act(json!([{"do":"click","on":"line","x":12,"y":22}])), "line 12,22");
    has(&o.act(json!([{"do":"click","on":"line","x":300,"y":700}])), "is not in");
    // the step after a wait comes at once
    let sold = o.act(json!([{"do":"wait","for":"Oil price","under":76,"seconds":10},{"do":"wait","for":"Oil price","over":89,"seconds":10},{"do":"click","on":"Sell"}]));
    assert!(["90", "95", "100"].iter().any(|n| sold.contains(&format!("sold at {n}"))), "{sold}");
    o.downloaded(o.act(json!([{"do":"click","on":"Save list"}])));
    assert_eq!(std::fs::read_to_string(o.folder.join("got").join("list.csv")).unwrap(), "a,b\n1,2\n");
    // no window of the system comes up for a file
    has(&o.act(json!([{"do":"click","on":"Save as"}])), "list (2).csv");
    let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/pages/second.html");
    has(&o.act(json!([{"do":"upload","on":"Send a file in","file":file}])), "got second.html");
    has(&o.act(json!([{"do":"click","on":"Send a file in"}])), "The page asks for a file");
    has(&o.act(json!([{"do":"upload","file":file}])), "gave it the file");
    has(&o.act(json!([{"do":"click","on":"Print"}])), "The page wants to print");
    has(&o.act(json!([{"do":"pdf"}])), "Letters.pdf");
    assert!(std::fs::read(o.folder.join("got").join("Letters.pdf")).unwrap().starts_with(b"%PDF"));
    has(&o.act(json!([{"do":"click","on":[650, 340]}])), "line 50,40");
}

/// A page a job made itself is measured, because a model overlooks such things in a picture.
#[test]
fn what_is_wrong_with_the_look() {
    let Some((o, page)) = open("flaws", "flaws.html") else { return };
    for w in ["“Covered words” is covered by div.a", "“Far too long for this small box” is cut off by the edge of p.a", "“First on this spot” and “Second on this spot” lie on top of each other", "“Pale on white” is hardly to be read"] { has(&page, w) }
    for w in ["“Clear heading", "“Fine on dark", "“Far below", "“also clear"] { assert!(!page.contains(w), "{w}\n{page}") }
    let done = o.act(json!([{"do":"pdf","file":"flyer"}]));
    for w in ["flyer.pdf, 2 pages", "“Covered words” is covered"] { has(&done, w) }
    has(&o.act(json!([{"do":"pdf","file":"flyer"}])), "flyer.pdf, 2 pages");
    assert_eq!(std::fs::read_dir(o.folder.join("got")).unwrap().count(), 1, "made once more, it takes the place of the first");
    assert!(!o.pages.go(&url("clip.html"), false).unwrap().contains("Wrong in how it looks"));
    // longer text at once, also where the page takes it itself
    has(&o.act(json!([{"do":"paste","on":"To","text":"one\ttwo"}])), "\"To\" = \"one two\"");
    has(&o.act(json!([{"do":"paste","on":"Sheet","text":"1\t2"}])), "got 1|2 1");
    // a message that is gone again before the page is read
    let done = o.act(json!([{"do":"click","on":"Render"},{"do":"wait","seconds":1.2}]));
    has(&done, "The page said for a moment: “Rendered teaser. It is in your library”. That is the proof");
    assert!(!o.act(json!([{"do":"wait","seconds":0.2}])).contains("for a moment"), "told once");
    // what a step has waited for is news, also when the page is searched in between
    has(&o.act(json!([{"do":"click","on":"Render"},{"do":"wait","for":"in your library","seconds":5}])), "The page says: “Rendered teaser. It is in your library”. That is the proof");
    o.act(json!([{"do":"wait","seconds":0.8}]));
    o.pages.act(&[json!({"do":"click","on":"Render"})], &[]).unwrap();
    // waiting for one word when the page answers with others
    let begun = std::time::Instant::now();
    let done = o.act(json!([{"do":"click","on":"Render"},{"do":"wait","for":"Finished","seconds":60},{"do":"click","on":"Grid"}]));
    has(&done, "“Finished” is there did not come, but the page said “Rendered teaser. It is in your library”");
    assert!(begun.elapsed().as_secs_f64() < 4.0 && !done.contains("did not work"), "{done}");
    // a filter and a thing to drag with the same name
    let done = o.act(json!([{"do":"drag","on":"Region","to":"Rows"}]));
    has(&done, "Region is in the rows");
    has(&done, "dragged item “Region” to ");
    // buttons that are built anew at every click keep their numbers, and a row that is gone takes its own along
    let page = o.pages.go(&url("clip.html"), false).unwrap();
    let n = |what: &str| page.lines().find(|l| l.contains(what)).and_then(|l| l.split('[').find(|p| p.contains("button"))?.split(' ').next()?.parse::<u64>().ok()).unwrap_or_else(|| panic!("{what}\n{page}"));
    let at = |name: &str| page.split('[').find(|p| p.contains(&format!("button \"{name}\""))).and_then(|p| p.split(' ').next()?.parse::<u64>().ok()).unwrap();
    has(&o.act(json!([{"do":"click","on":at("Red")},{"do":"click","on":at("Blue")},{"do":"click","on":"Green"},{"do":"click","on":at("Red")}])), "so far Red Blue Green Red");
    let (ann, ben) = (n("- Ann"), n("- Ben"));
    has(&o.act(json!([{"do":"click","on":ann}])), "-Ann");
    let done = o.act(json!([{"do":"click","on":ann}]));
    assert!(done.contains("There is no") && !done.contains("-Ben"), "{done}");
    has(&o.act(json!([{"do":"click","on":ben}])), "-Ann -Ben");
}

/// A finished project on a picture: its own files are there, and nothing else is, however it asks.
#[test]
fn a_picture_of_what_was_made() {
    if program().is_none() { return }
    let at = std::env::temp_dir().join(format!("dive-made-{}", std::process::id()));
    std::fs::create_dir_all(at.join("site/my files")).unwrap();
    std::fs::write(at.join("secret.css"), "body{background:#f00 !important}").unwrap();
    std::fs::write(at.join("site/my files/look.css"), "body{margin:0;background:#10203a}div{width:620px;height:800px;background:#18a058}").unwrap();
    std::fs::write(at.join("site/index.html"), r##"<!doctype html><title>x</title><link rel=stylesheet href="/my files/look.css"><link rel=stylesheet href="../secret.css"><link rel=stylesheet href="%2e%2e/secret.css"><body><div></div>
        <script>alert(1); for (const u of ["https://example.com/", "file:///C:/Windows/win.ini", "//localhost/c$/x"]) fetch(u).then(() => document.body.style.background = "#f00", () => {}); fetch("data.json").then(r => r.json()).then(d => document.querySelector("div").style.background = d.color)</script>"##).unwrap();
    std::fs::write(at.join("site/data.json"), r##"{"color":"#f0b429"}"##).unwrap();
    let to = at.join("look.jpg");
    let begun = std::time::Instant::now();
    dive_desk::made::picture(&at, &to).unwrap();
    eprintln!("taken in {:.1} s", begun.elapsed().as_secs_f64());
    let shot = image::open(&to).unwrap().into_rgb8();
    let (left, right) = (shot.get_pixel(300, 400).0, shot.get_pixel(1000, 400).0);
    let near = |a: [u8; 3], b: [u8; 3]| a.iter().zip(b).all(|(a, b)| a.abs_diff(b) < 14);
    assert!(near(left, [0xf0, 0xb4, 0x29]) && near(right, [0x10, 0x20, 0x3a]), "{left:?} {right:?}");
    // nothing to see is no picture
    std::fs::write(at.join("site/index.html"), "<!doctype html>").unwrap();
    assert!(dive_desk::made::picture(&at, &at.join("none.jpg")).is_err() && !at.join("none.jpg").exists());
    std::fs::remove_dir_all(&at).unwrap();
}
