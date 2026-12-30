//! Real work: 135 spoken tasks in made-up apps that work like the ones people use (bench/work), done by a real model and judged by the state of the apps.
//!
//! work front [kinds or ids, separated by commas] [model=haiku] [jobs=3] [out=folder]: Dive as it is in front of the user, with its real eyes, mouse and keyboard, on a desktop nobody sees
//! work aside ...: as front, but after the first step they go to a window of their own, write a letter in it and ask Dive for something else. The task has to go on in its window without the mouse
//! work back ...: the same tasks as jobs in the background, in Dive's own browser
//! work chats [nib|den|relay]: a messaging app is watched while made-up people write into it, see chats.rs
//! work own "a task" ["another"] [model=haiku] [out=folder] [yes]: any task of your own as a job in the background, on the real web, with a browser that is signed in nowhere. A question is answered no, or yes with `yes`
//! On a Mac there are only back and own: the others need the desktop of Windows that nobody sees.
//! Nothing of the user's is opened, read or pressed, and their clipboard stays as it is.
#[cfg(windows)]
mod chats;
#[cfg(windows)]
mod room;
mod site;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};

use dive_background::{Job, Jobs, Setup, Web};
use dive_types::{Value, json, now, py};
use parking_lot::Mutex;

#[cfg(windows)]
use crate::background_real::Lookout;
use crate::pretend::nap;
use crate::util::{Args, median, temp, untemp};
use site::Site;

/// Nobody watches the desktop of a Mac meanwhile.
#[cfg(not(windows))]
struct Lookout;
#[cfg(not(windows))]
impl Lookout {
    fn begin() -> Self { Self }
    fn end(self) -> (bool, String) { (true, "the desktop of the user was not watched".into()) }
}

fn bench() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../bench/work")
}
fn tasks(only: &str) -> Vec<Value> {
    let read = |name: &str| std::fs::read_to_string(bench().join(name)).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()).and_then(|v| v.as_array().cloned()).unwrap_or_default();
    let all = [read("tasks.json"), read("lists.json")].concat();
    let only: Vec<&str> = only.split(',').filter(|x| !x.is_empty()).collect();
    all.into_iter().filter(|t| only.is_empty() || only.iter().any(|o| t["id"] == *o || t["kind"] == *o || t["apps"].as_array().is_some_and(|a| a.iter().any(|a| a == &format!("{o}.html"))))).collect()
}

pub fn run(args: &Args) -> bool {
    let way = args.0.first().cloned().unwrap_or_default();
    let model = Some(args.value("model")).filter(|m| !m.is_empty()).unwrap_or("haiku".into());
    let out = Some(args.value("out")).filter(|m| !m.is_empty()).map_or_else(|| std::env::temp_dir().join(format!("dive-work-{way}-{model}")), PathBuf::from);
    let _ = std::fs::create_dir_all(&out);
    if way == "own" { return own(&args.0[1..].iter().filter(|a| !a.contains('=') && *a != "yes").cloned().collect::<Vec<_>>(), &model, args.has("yes"), &out) }
    let mut todo = tasks(args.0.get(1).filter(|a| !a.contains('=')).map_or("", |a| a));
    #[cfg(windows)]
    if way == "room" {
        let Ok(site) = Site::open(bench().join("apps")) else { return false };
        let how = if args.has("chats") { "chats" } else if args.has("aside") { "aside" } else { "" };
        if how == "chats" { todo = chats::all("") }
        return room::serve(site, &todo, &model, out, how);
    }
    if let Some((i, of)) = args.part() { todo = todo.into_iter().enumerate().filter(|(n, _)| n % of == i - 1).map(|t| t.1).collect() }
    // the long ones first, so that no lane is left with one at the end
    todo.sort_by_key(|t| (t["kind"] != "realtime", -t["level"].as_i64().unwrap_or(0)));
    let begun = now();
    let got = match way.as_str() {
        #[cfg(windows)]
        "front" => front(&todo, &model, args.side_by_side(), &out, ""),
        #[cfg(windows)]
        "chats" => front(&chats::all(args.0.get(1).filter(|a| !a.contains('=')).map_or("", |a| a)), &model, args.side_by_side(), &out, "chats"),
        #[cfg(windows)]
        "aside" => {
            todo.retain(|t| t["kind"] != "circling"); // drawn on the screen in front of them, which is their own window now
            front(&todo, &model, args.side_by_side(), &out, "aside")
        }
        #[cfg(not(windows))]
        "front" | "chats" | "aside" | "room" => { println!("work {way} needs a desktop of Windows, here there are back and own"); return false }
        "back" => back(&todo, &model, args.side_by_side(), &out),
        _ => { println!("work front|aside|back|chats [kinds or ids] [model=haiku] [jobs=3] [part=1/4] [out=folder], or work own \"a task\" [model=haiku] [yes]"); return false }
    };
    let _ = std::fs::write(out.join(format!("results{}.json", args.value("part").replace('/', "-"))), Value::from(got.clone()).to_string());
    report(&got, now() - begun);
    println!("details in {}", out.display());
    got.iter().all(|r| r["ok"] == true)
}

fn line(r: &Value) -> String {
    let secs: Vec<String> = r["secs"].as_array().into_iter().flatten().filter_map(Value::as_f64).map(|s| format!("{s:.0}")).collect();
    let wrong: Vec<&str> = r["wrong"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
    let asked = r["asked"].as_array().map_or(0, Vec::len);
    let beside = r["beside"].as_str().map_or(String::new(), |b| format!("{b}. "));
    format!("{} {:28} {:>6} s {beside}{}{}{}", if r["ok"] == true { "ok    " } else { "FAILED" }, r["id"].as_str().unwrap_or(""), secs.join("+"), if asked > 0 { format!("asked {asked}. ") } else { String::new() }, wrong.join("; "),
        if r["ok"] == true { String::new() } else { format!("{} | {}", r["again"].as_array().map_or("", |a| if a.is_empty() { " | right when said again" } else { " | and again" }), py::head(r["said"].as_str().unwrap_or(r["error"].as_str().unwrap_or("")), 160).replace('\n', " / ")) })
}
fn report(all: &[Value], took: f64) {
    let mut kinds: BTreeMap<&str, (usize, usize, Vec<f64>)> = BTreeMap::new();
    for r in all {
        let k = kinds.entry(r["kind"].as_str().unwrap_or("?")).or_default();
        k.0 += usize::from(r["ok"] == true);
        k.1 += 1;
        k.2.extend(r["secs"].as_array().into_iter().flatten().filter_map(Value::as_f64));
    }
    println!();
    for (kind, (ok, of, secs)) in &kinds { println!("{kind:14} {ok:3} of {of:3}   {:5.1} s", median(secs)) }
    let secs: Vec<f64> = kinds.values().flat_map(|k| k.2.clone()).collect();
    println!("{:14} {:3} of {:3}   {:5.1} s each, {} questions, {:.0} s in all", "all", all.iter().filter(|r| r["ok"] == true).count(), all.len(), median(&secs), all.iter().map(|r| r["asked"].as_array().map_or(0, Vec::len)).sum::<usize>(), took);
    // lists said without a stop: when each thing was done, counted from its last word and from the end of all of it
    let items: Vec<(f64, f64)> = all.iter().flat_map(|r| r["items"].as_array().cloned().unwrap_or_default()).filter_map(|i| Some((i[0].as_f64()?, i[1].as_f64()?))).collect();
    if !items.is_empty() {
        let ends: Vec<f64> = all.iter().filter_map(|r| r["items"].as_array()?.iter().filter_map(|i| i[1].as_f64()).max_by(f64::total_cmp)).collect();
        println!("{} things of lists done, {} of them while they still talked. Each {:.1} s after its own last word, the last of a list {:.1} s after the end", items.len(), items.iter().filter(|i| i.1 < 0.0).count(), median(&items.iter().map(|i| i.0).collect::<Vec<_>>()), median(&ends));
    }
    let again = |r: &Value| r["again"].as_array().is_some_and(Vec::is_empty);
    if all.iter().any(|r| !r["again"].is_null()) { println!("{:14} {:3} of {:3}   when they said it once more", "", all.iter().filter(|r| r["ok"] == true || again(r)).count(), all.len()) }
}

/// Every lane is this program again, on a desktop of its own. It gets the next task when it is done with one.
#[cfg(windows)]
fn front(todo: &[Value], model: &str, lanes: usize, out: &Path, how: &str) -> Vec<Value> {
    use std::io::{BufRead, BufReader, Write};
    use std::os::windows::io::AsRawHandle;
    use std::os::windows::process::CommandExt;
    use std::process::{Command, Stdio};
    let (next, got) = (AtomicUsize::new(0), Mutex::new(vec![]));
    let Ok(exe) = std::env::current_exe() else { return vec![] };
    std::thread::scope(|s| {
        for lane in 0..lanes.min(todo.len()) {
            let (next, got, exe) = (&next, &got, &exe);
            s.spawn(move || {
                while next.load(SeqCst) < todo.len() {
                    let Ok(cage) = dive_desk::browser::Cage::new() else { return };
                    let _ = cage.as_usual();
                    let child = Command::new(exe).args(["--on-desk", &format!("{}-work-{}-{lane}", dive_desk::apart::NAME, std::process::id())]).arg(exe).args(["work", "room", &format!("model={model}"), &format!("out={}", out.display()), how])
                        .stdin(Stdio::piped()).stdout(Stdio::piped()).creation_flags(0x0800_0000).spawn();
                    let Ok(mut child) = child else { return };
                    let _ = cage.take(windows::Win32::Foundation::HANDLE(child.as_raw_handle()));
                    let (Some(mut pen), Some(from)) = (child.stdin.take(), child.stdout.take()) else { return };
                    let (tell, heard) = std::sync::mpsc::channel();
                    std::thread::spawn(move || for l in BufReader::new(from).lines().map_while(Result::ok) { if tell.send(l).is_err() { break } });
                    while let Some(t) = todo.get(next.fetch_add(1, SeqCst)) {
                        let id = t["id"].as_str().unwrap_or("");
                        if writeln!(pen, "{id}").and_then(|_| pen.flush()).is_err() { break }
                        let end = now() + 420.0;
                        let r = loop {
                            match heard.recv_timeout(std::time::Duration::from_secs_f64((end - now()).max(0.01))) {
                                Ok(l) => if let Some(r) = l.strip_prefix("RESULT ").and_then(|r| serde_json::from_str::<Value>(r).ok()) { break Some(r) },
                                Err(_) => break None,
                            }
                        };
                        let lost = r.is_none();
                        let mut r = r.unwrap_or_else(|| json!({"id": id, "error": "the lane died or hung"}));
                        r["kind"] = t["kind"].clone();
                        println!("{}", line(&r));
                        got.lock().push(r);
                        if lost { break }
                    }
                    drop(pen);
                    for _ in 0..100 { if matches!(child.try_wait(), Ok(Some(_))) { break } nap(0.05) }
                }
            });
        }
    });
    got.into_inner()
}

/// As jobs. What only makes sense in front of the user, drawing on their screen, is left out.
fn back(todo: &[Value], model: &str, lanes: usize, out: &Path) -> Vec<Value> {
    let todo: Vec<&Value> = todo.iter().filter(|t| t["kind"] != "circling").collect();
    let Ok(site) = Site::open(bench().join("apps")) else { return vec![] };
    let root = temp("dive_back_");
    let lookout = Lookout::begin();
    let asked: Arc<Mutex<Vec<String>>> = Arc::default();
    let into = asked.clone();
    let web = Arc::new(Web::at(root.join("profile"), vec!["--use-mock-keychain".into()]));
    let jobs = Jobs::new(Setup {
        confirm: Box::new(move |reason, code| { into.lock().push(format!("{reason} {}", code.replace('\n', " / "))); true }),
        folder: Some(root.join("made").to_string_lossy().into_owned()), web: web.clone(), connectors: false,
        ..Setup::default()
    });
    let (next, got) = (AtomicUsize::new(0), Mutex::new(vec![]));
    std::thread::scope(|s| {
        for _ in 0..lanes.min(todo.len()) {
            s.spawn(|| while let Some(t) = todo.get(next.fetch_add(1, SeqCst)) {
                let id = t["id"].as_str().unwrap_or("");
                site.visit(id, t);
                let open: Vec<String> = t["apps"].as_array().into_iter().flatten().filter_map(Value::as_str).map(|a| format!("- {}, a web app they are signed in to. Its address: {}", a.trim_end_matches(".html"), site.address(id, a))).collect();
                let context = format!("Today is Wednesday 11 March 2026. Open in their browser:\n{}", open.join("\n"));
                let start = now();
                let Ok(job) = jobs.start(t["say"].as_str().unwrap_or(""), model, &context, "") else { continue };
                for more in t["then"].as_array().into_iter().flatten().filter_map(Value::as_str) { nap(1.0); jobs.add(&job.id, more, Some(more)); }
                let limit = 420.0;
                let done = loop {
                    let Some(j) = jobs.get(&job.id) else { break job };
                    if j.over() { break j }
                    if now() - start > limit { jobs.stop(&job.id); }
                    nap(0.1);
                };
                nap(0.4);
                let c = site::check(t, &site.told(id), &done.result, &[]);
                let title = done.title.clone();
                let r = json!({"id": id, "kind": t["kind"], "level": t["level"], "ok": c.wrong.is_empty() && done.status == "done", "good": c.good, "of": c.of, "wrong": c.wrong, "secs": [now() - start], "turns": done.steps.len(), "asked": asked.lock().iter().filter(|a| a.contains(&title)).collect::<Vec<_>>(), "said": done.result});
                let _ = std::fs::write(out.join(format!("{id}.txt")), story(&done, t, &r));
                println!("{}", line(&r));
                got.lock().push(r);
            });
        }
    });
    let asked = asked.lock().clone();
    if !asked.is_empty() { println!("\nasked:\n{}", asked.iter().map(|a| py::head(a, 300)).collect::<Vec<_>>().join("\n")) }
    jobs.close();
    web.close();
    untemp(&root);
    println!("\n{}", lookout.end().1);
    got.into_inner()
}
fn own(tasks: &[String], model: &str, yes: bool, out: &Path) -> bool {
    let root = temp("dive_own_");
    let lookout = Lookout::begin();
    let web = Arc::new(Web::at(root.join("profile"), vec!["--use-mock-keychain".into()]));
    let jobs = Jobs::new(Setup {
        confirm: Box::new(move |reason, code| { println!("asked, answered {}: {reason} {}", if yes { "yes" } else { "no" }, py::head(&code.replace('\n', " / "), 400)); yes }),
        folder: Some(out.join("made").to_string_lossy().into_owned()), web: web.clone(), connectors: false,
        ..Setup::default()
    });
    let all: Vec<String> = tasks.iter().filter_map(|t| jobs.start(t, model, "", "").map(|j| j.id).map_err(|e| println!("{t}: {e}")).ok()).collect();
    let mut open = all.clone();
    let mut good = open.len() == tasks.len();
    while !open.is_empty() {
        open.retain(|id| {
            let Some(j) = jobs.get(id) else { return false };
            if !j.over() { return true }
            good &= j.status == "done";
            println!("\n== {} ({:.0} s, {})\n{}\n{}", j.title, j.ended - j.began, j.status, j.result, j.files.join("\n"));
            let _ = std::fs::write(out.join(format!("own-{id}.txt")), story(&j, &json!({"kind": "own", "level": 0, "say": j.title}), &json!({"ok": j.status == "done"})));
            false
        });
        nap(0.2);
    }
    jobs.close();
    web.close();
    untemp(&root);
    println!("\n{}", lookout.end().1);
    good
}
fn story(j: &Job, t: &Value, r: &Value) -> String {
    format!("{}\n{} [{} {}] {} {}\n{}\n{}\n\nanswer: {}\nwrong: {:#}\n\nsteps:\n{}\n", if r["ok"] == true { "ok" } else { "FAILED" }, j.title, t["kind"].as_str().unwrap_or(""), t["level"], j.status, j.model, t["say"].as_str().unwrap_or(""),
        t["then"], j.result, r["wrong"], j.steps.iter().map(|s| format!("{:6.1} {:6} {}", s.t - j.began, s.kind, s.text)).collect::<Vec<_>>().join("\n"))
}
