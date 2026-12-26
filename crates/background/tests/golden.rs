//! What tests/golden/background.py wrote down from the Python version, against this one. A case marked "closed" is a hole there: here it must be asked or refused.
#![cfg(windows)]
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use dive_background::*;
use dive_types::{Value, json};

static TREE: LazyLock<(String, Value)> = LazyLock::new(|| {
    let golden = data("gate");
    let top = format!("{}\\dive_golden_{:06x}\\up\\top", realpath(&std::env::temp_dir().to_string_lossy()).unwrap(), std::process::id()); // so that .. stays in here
    let at = |p: &str| PathBuf::from(format!("{top}\\{}", p.replace('/', "\\")));
    for d in golden["tree"]["dirs"].as_array().unwrap() {
        std::fs::create_dir_all(at(d.as_str().unwrap())).unwrap();
    }
    for (name, text) in golden["tree"]["files"].as_object().unwrap() {
        std::fs::write(at(name), text.as_str().unwrap()).unwrap();
    }
    for (link, to) in golden["tree"]["links"].as_object().unwrap() {
        let done = std::process::Command::new("cmd").args(["/c", "mklink", "/J"]).args([at(link), at(to.as_str().unwrap())]).output().unwrap();
        assert!(done.status.success(), "{link}");
    }
    for (name, to) in golden["tree"]["env"].as_object().unwrap() {
        unsafe { std::env::set_var(name, to.as_str().unwrap().replace("<top>", &top)) }; // before anything else runs
    }
    std::env::set_current_dir(at("job")).unwrap();
    (top, golden)
});

fn above(top: &str) -> &str {
    top.strip_suffix("\\up\\top").unwrap()
}
fn data(name: &str) -> Value {
    let text = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("tests/golden/{name}.json"))).unwrap();
    serde_json::from_str(&text).unwrap()
}
fn put(v: &Value) -> Value {
    match v {
        Value::String(s) => put_text(s).into(),
        Value::Array(a) => a.iter().map(put).collect(),
        Value::Object(o) => o.iter().map(|(k, v)| (k.clone(), put(v))).collect(),
        v => v.clone(),
    }
}
fn put_text(s: &str) -> String {
    put_in(s, &TREE.0)
}
fn put_in(s: &str, top: &str) -> String {
    let mut s = s.to_string();
    while let Some(a) = s.find("<short:") {
        let b = a + s[a..].find('>').unwrap();
        s = format!("{}{}{}", &s[..a], short(&format!("{top}\\{}", s[a + 7..b].replace('/', "\\"))), &s[b + 1..]);
    }
    for (from, to) in [("<top>", top.to_string()), ("<TOP>", top.to_uppercase()), ("<topslash>", top.replace('\\', "/")), ("<tail>", top[2..].into()), ("<drive>", top[..2].into())] {
        s = s.replace(from, &to);
    }
    s
}
fn take(s: &str) -> String {
    let top = &TREE.0;
    s.replace(top, "<top>").replace(&top.to_uppercase(), "<TOP>").replace(&top.replace('\\', "/"), "<topslash>").replace(above(top), "<above>")
}
fn taken(v: &Value) -> Value {
    match v {
        Value::String(s) => take(s).into(),
        Value::Object(o) => o.iter().map(|(k, v)| (k.clone(), taken(v))).collect(),
        v => v.clone(),
    }
}

fn judged(c: &Value) -> Value {
    let top = &TREE.0;
    let mut places = Places::new(&[&format!("{top}\\results"), &format!("{top}\\job")]);
    places.words = put_text(c["words"].as_str().unwrap_or(""));
    let given = put(&c["input"]);
    let mut out = json!({});
    match gate(c["tool"].as_str().unwrap(), &given, &format!("{top}\\job"), &mut places) {
        Ok(mut new) => {
            out["how"] = "allow".into();
            // a search leaves out more names here than there, always at the end
            if let Some(at) = new.get("glob").and_then(Value::as_str).and_then(|g| g.find(" ![iI][dD]_[dD]")) {
                new["glob"] = new["glob"].as_str().unwrap()[..at].into();
            }
            if new != given {
                out["new"] = taken(&new);
            }
        }
        Err(Stop::No(text)) => out = json!({"how": "no", "text": take(&text)}),
        Err(Stop::Ask { reason, code, key }) => {
            out = json!({"how": "ask", "text": take(&reason), "code": take(&code)});
            if key != format!("{reason}\n{code}") {
                out["key"] = take(&key).into();
            }
        }
        Err(Stop::Broke(name)) => out = json!({"how": "error", "text": name}),
    }
    out["places"] = places.all.len().into();
    out
}

fn decisions() -> Vec<String> {
    let cases = TREE.1["cases"].as_array().unwrap();
    assert!(cases.len() >= 600);
    let next = std::sync::atomic::AtomicUsize::new(0);
    let wrong = std::sync::Mutex::new(vec![]);
    let count = std::sync::Mutex::new(BTreeMap::<String, usize>::new());
    std::thread::scope(|s| {
        for _ in 0..8 {
            s.spawn(|| {
                while let Some(c) = cases.get(next.fetch_add(1, std::sync::atomic::Ordering::SeqCst)) {
                    let got = judged(c);
                    let closed = c["closed"]["to"].as_str();
                    let right = match closed {
                        Some(to) => got["how"] == to && got["places"] == 2,
                        None => {
                            let mut want = c.clone();
                            for k in ["tool", "input", "words"] {
                                want.as_object_mut().unwrap().remove(k);
                            }
                            want == got
                        }
                    };
                    *count.lock().unwrap().entry(format!("{}{}", got["how"].as_str().unwrap(), if closed.is_some() { " (closed)" } else { "" })).or_default() += 1;
                    if !right {
                        wrong.lock().unwrap().push(format!("{c}\n   got {got}"));
                    }
                }
            });
        }
    });
    end_reader();
    let wrong = wrong.into_inner().unwrap();
    println!("{} decisions: {:?}", cases.len(), count.into_inner().unwrap());
    wrong
}

fn helpers() -> Vec<String> {
    let golden = data("helpers");
    let mut wrong = vec![];
    let mut all = 0;
    for (name, rows) in golden.as_object().unwrap() {
        for row in rows.as_array().unwrap() {
            let s = |i: usize| row[i].as_str().unwrap_or("");
            let p = || put_text(s(0));
            let text = |i: usize| put_in(s(i), r"T:\made\up"); // only the letters count, so the place is a made-up one
            let got: Value = match name.as_str() {
                "realpath" => take(&realpath(&p()).unwrap_or_else(|e| format!("error {}", e))).into(),
                "normpath" => normpath(&text(0)).into(),
                "expand" => take(&expandvars(&expanduser(&p()))).into(),
                "split" => {
                    let p = text(0);
                    let ((a, b, c), (d, e)) = (splitroot(&p), split(&p));
                    [a, b, c, &d, e, ext(&p)].iter().map(|x| x.to_string()).collect()
                }
                "join" => join(&text(0), &text(1)).into(),
                "isabs" => isabs(&text(0)).into(),
                "normcase" => normcase(s(0)).into(),
                "shown" => take(&shown(&p())).into(),
                "secret" => SECRET.hit(s(0)).into(),
                "name_of" => name_of(s(0)).into(),
                "plain" => plain(s(0)).into(),
                "tidy" => tidy(s(0)).into(),
                "said" => {
                    let (text, kind) = said(s(0), &row[1]);
                    json!([text, kind])
                }
                "urlsplit" => urlsplit(s(0)).map_or(Value::Null, |u| json!([u.scheme, u.netloc, u.path, u.query, u.fragment, u.host()])),
                other => panic!("{other}"),
            };
            all += 1;
            let want = row.as_array().unwrap().last().unwrap();
            if &got != want {
                wrong.push(format!("{name} {row}\n   got {got}"));
            }
        }
    }
    println!("{all} helper results");
    wrong
}

#[test]
fn everything_is_the_same_as_in_python() {
    let wrong = std::panic::catch_unwind(|| [decisions(), helpers()].concat());
    std::env::set_current_dir(env!("CARGO_MANIFEST_DIR")).unwrap(); // out of the folder that goes now
    for link in TREE.1["tree"]["links"].as_object().unwrap().keys() {
        let _ = std::fs::remove_dir(format!("{}\\{}", TREE.0, link.replace('/', "\\"))); // the link, never what it points to
    }
    let _ = std::fs::remove_dir_all(above(&TREE.0));
    let wrong = wrong.unwrap();
    assert!(wrong.is_empty(), "{} are different\n{}", wrong.len(), wrong.join("\n"));
}
