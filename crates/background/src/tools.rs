//! The tools of a job that live in Dive itself: the browser nobody sees, and a look at what the user has open. The programs on the desktop of the job are worked from there, see dive_desk::bench.
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering::SeqCst};
use std::time::Duration;

use dive_desk::browser::{Browser, profile};
use dive_desk::controls::{Controls, No};
use dive_desk::mcp::{self, Tool, picture, text};
use dive_desk::page::{Meaning, Pages};
use crate::known::{Known, marks};
use dive_types::{Map, Value, failed, json, now};
use parking_lot::Mutex;

/// How long the browser stays when no job uses it, in seconds.
const LINGERS: f64 = 60.0;

/// The one browser of all jobs. It starts with the first page and ends a minute after the last.
#[derive(Default)]
pub struct Web {
    open: Mutex<Option<Arc<Browser>>>,
    /// when a job used it last
    used: AtomicU64,
    /// where its sign-ins lie. None: the place for real ones
    profile: Option<PathBuf>,
    /// more switches for it, in tests
    more: Vec<String>,
    /// the browser in front of the user, while they sign in
    signing: Mutex<Option<std::process::Child>>,
    known: Mutex<Option<Known>>,
}
impl Web {
    /// With its sign-ins somewhere else, and more switches: for tests.
    pub fn at(profile: PathBuf, more: Vec<String>) -> Self {
        Self { profile: Some(profile), more, ..Self::default() }
    }
    fn profile(&self) -> PathBuf {
        self.profile.clone().unwrap_or_else(profile)
    }
    /// The sites they signed in to.
    fn known<T>(&self, f: impl FnOnce(&mut Known) -> T) -> T {
        f(self.known.lock().get_or_insert_with(|| Known::read(&self.profile())))
    }
    /// Whether they signed in to the site of this address themselves.
    pub fn theirs(&self, url: &str) -> bool {
        self.known(|k| k.theirs(url))
    }
    /// Closes it and keeps marks of what its sign-ins look like now.
    fn shut(&self, b: &Browser) {
        if let Ok(now) = b.ask_for("", "Storage.getCookies", json!({}), 5.0) { self.known(|k| k.closes(marks(&now))) }
        b.close();
    }
    fn start(&self) -> dive_types::Result<Arc<Browser>> {
        let more: Vec<&str> = self.more.iter().map(String::as_str).collect();
        Ok(Arc::new(Browser::start(&format!("{}-web-{}", dive_desk::apart::NAME, std::process::id()), &self.profile(), &more)?))
    }
    fn touch(&self) {
        self.used.store(now().to_bits(), SeqCst);
    }
    pub fn browser(self: &Arc<Self>) -> dive_types::Result<Arc<Browser>> {
        self.touch();
        let mut open = self.open.lock();
        if let Some(b) = open.as_ref().filter(|b| b.alive()) {
            return Ok(b.clone());
        }
        if self.signing.lock().as_mut().is_some_and(|c| matches!(c.try_wait(), Ok(None))) {
            return failed("The user has Dive's browser open right now, to sign in. Do what works without it first and try again later");
        }
        let b = self.start()?;
        let held = b.ask_for("", "Storage.getCookies", json!({}), 5.0).unwrap_or_default();
        self.known(|k| k.starts(&marks(&held)));
        *open = Some(b.clone());
        let me = Arc::downgrade(self);
        std::thread::spawn(move || {
            loop {
                std::thread::sleep(Duration::from_secs(5));
                let Some(me) = me.upgrade() else { break };
                let mut open = me.open.lock();
                let Some(b) = open.as_ref() else { break };
                // each job that has pages open holds it too
                if Arc::strong_count(b) == 1 && now() - f64::from_bits(me.used.load(SeqCst)) > LINGERS || !b.alive() {
                    if let Some(b) = open.take() { me.shut(&b) }
                    break;
                }
            }
        });
        Ok(b)
    }
    /// Shows it to the user, so that they can sign in where the jobs shall work for them. What they do there stays in it.
    pub fn sign_in(&self, url: &str) -> dive_types::Result {
        let mut open = self.open.lock();
        if open.as_ref().is_some_and(|b| b.alive() && Arc::strong_count(b) > 1) {
            return failed("A background task is using that browser right now. Try again when it is done");
        }
        if let Some(b) = open.take() { self.shut(&b) }
        if !self.known(|k| k.ready()) { self.shut(&*self.start()?) } // the first time, or Dive was ended in the middle of something
        *self.signing.lock() = Some(dive_desk::browser::show(&self.profile(), url)?);
        self.known(|k| k.shows());
        Ok(())
    }
    pub fn close(&self) {
        if let Some(b) = self.open.lock().take() { self.shut(&b) }
        let _ = std::fs::remove_dir_all(dive_desk::page::landing());
    }
}

pub fn web_tools() -> Vec<Tool> {
    let about = |s: &str| json!({"type": "string", "description": s});
    vec![
        ("go", "Opens an address in your own browser and gives you the page as text. Everything on it that can be used has a number: [12 button \"Save\"].", json!({"url": about("The address"), "new_tab": {"type": "boolean", "description": "Keep the page that is open and open this one beside it"}}), 1),
        ("page", "The open page as it is now, or the part of a long one you ask for.", json!({"find": about("Only the lines with these words"), "from": {"type": "integer", "description": "Go on from this line"}}), 0),
        ("look", "A picture of the open page. For charts, drawings, maps, layouts and to check how something looks.", json!({"on": {"type": ["integer", "string"], "description": "Only this one, by its number: larger and easier to read"}}), 0),
        ("act", "Works the open page, several steps in one call, and tells what changed. Example: [{\"do\":\"type\",\"on\":4,\"text\":\"Ann\"},{\"do\":\"choose\",\"on\":5,\"option\":\"Post\"},{\"do\":\"click\",\"on\":7}]. A wait looks many times a second and the next step follows at once, so this is how to catch a moment: [{\"do\":\"wait\",\"for\":\"Oil price\",\"over\":90,\"seconds\":600},{\"do\":\"click\",\"on\":\"Sell\"}]. What is not there yet is named by the full text it will have.",
            json!({"steps": dive_desk::bench::steps("The number of the thing on the page, or the words that stand on it", json!({
                "do": {"type": "string", "enum": ["click", "double", "right", "hover", "type", "paste", "keys", "choose", "scroll", "drag", "wait", "back", "forward", "reload", "answer", "upload", "pdf"], "description": "paste: puts a longer text in at once, also a whole table into the cells of an online spreadsheet, with a tab between cells and a new line for each row. upload: gives a file to a file field or to the button that asks for one. pdf: saves the page as a PDF in the folder of this task"},
                "add": {"type": "boolean", "description": "type: go on after what the field has"},
                "yes": {"type": "boolean", "description": "answer: what to say to a question of the page"},
                "file": {"type": "string", "description": "upload: full path. pdf: a name for it"},
                "gone": {"type": "boolean", "description": "wait: until that text is gone"},
                "over": {"type": "number", "description": "wait: until the number beside that text is over this"},
                "under": {"type": "number", "description": "wait: until it is under this"},
            })), "look": {"type": "boolean", "description": "Also give a picture after it"}}), 1),
        ("draw", "Puts a whole diagram or drawing at once on the board you have open, such as Excalidraw, tldraw or any page with drawing tools, as real shapes that can be edited, and shows a picture of it. flow: Dive lays it out itself. items: a drawing of your own.", json!({
            "flow": {"type": "object", "description": "{\"nodes\":[{\"text\":\"In stock?\",\"shape\":\"diamond\",\"fill\":\"yellow\"},\"Send it\",\"Tell them\"],\"links\":[[0,1,\"yes\"],[0,2,\"no\"]],\"way\":\"down\"}. Nodes count from 0. A loop is a link back. Only the steps and branches they spoke of"},
            "items": {"type": "array", "items": {"type": "object"}, "description": "[{\"t\":\"rect\",\"x\":300,\"y\":200,\"w\":160,\"h\":80,\"text\":\"Shop\",\"color\":\"blue\",\"fill\":\"yellow\"},{\"t\":\"arrow\",\"points\":[[460,240],[560,240]],\"text\":\"pays\"}]. t: rect, ellipse, diamond, triangle, line, arrow, path (freehand through points), text (with size). x and y are places in the picture of the page"},
        }), 0),
        ("tabs", "The pages you have open. With show or close, brings one to the front or closes it.", json!({"show": {"type": "integer"}, "close": {"type": "integer"}}), 0),
    ]
}
/// What the user has open and where their files lie: only to read.
pub fn window_tools() -> Vec<Tool> {
    vec![
        ("list_windows", "The windows the user has open on their own desktop, by title. You can read them, not work them.", json!({}), 0),
        ("read_window", "What is in one of the user's windows: controls, values, text. A page they have open says its address there, for web go.", json!({"title": {"type": "string", "description": "The title, as list_windows shows it"}}), 1),
    ]
}
/// Finds, reads, makes and changes files that the file tools of Claude Code cannot.
pub fn file_tools() -> Vec<Tool> {
    let cell = "a text, a number, true, a date like 2026-03-14, a formula like =SUM(B2:B9), or null";
    vec![
        ("find_files", "Finds files and folders by name anywhere on this PC in seconds, the newest first, with size and date. The quick way whenever you do not know where a file lies.", json!({
            "name": {"type": "string", "description": "Words of the name, in any order: \"invoice priya\""},
            "kind": {"type": "string", "description": "pdf, xlsx, picture, video, document, spreadsheet ..."},
            "days": {"type": "number", "description": "Only what is new or changed in the last so many days"},
            "folder": {"type": "string", "description": "Only in this folder, full path"},
            "sort": {"type": "string", "enum": ["newest", "largest"]},
        }), 0),
        ("read_document", "What is in an Excel, Word, PowerPoint, OpenDocument or PDF file, as text, with the cells and formulas of a sheet and the pages of a PDF.", json!({
            "file_path": {"type": "string", "description": "Full path"},
            "sheet": {"type": "string", "description": "Only this sheet of a spreadsheet"},
            "from": {"type": "integer", "description": "Go on from this line of a long one"},
        }), 1),
        ("make_sheet", "Makes an Excel file (.xlsx) with formulas and charts, and answers with the results of the formulas. It gives column names, totals, numbers and dates their look by itself. Example: {\"name\":\"Costs\",\"rows\":[[\"Item\",\"Price\"],[\"Desk\",240],[\"Total\",\"=SUM(B2:B2)\"]],\"chart\":{\"kind\":\"bar\",\"title\":\"Costs\",\"names\":\"A2:A2\",\"values\":\"B2:B2\"}}.", json!({
            "file_path": {"type": "string", "description": "Full path of the new file"},
            "sheets": {"type": "array", "items": {"type": "object", "properties": {
                "name": {"type": "string"},
                "rows": {"type": "array", "items": {"type": "array"}, "description": format!("Row by row from A1. A cell is {cell}. Whatever follows from other cells is a formula")},
                "header": {"type": "integer", "description": "The row with the column names, when it is not the first. 0: there is none"},
                "formats": {"type": "object", "description": "How numbers of a column show, only where it matters: {\"C\":\"0%\",\"D\":\"$#,##0.00\"}"},
                "chart": {"type": "object", "description": "One, or a list of them", "properties": {"kind": {"type": "string", "enum": ["column", "bar", "line", "pie", "area", "scatter", "stacked"]}, "title": {"type": "string"}, "names": {"type": "string", "description": "Cells with the names: A2:A9"}, "values": {"description": "Cells with the numbers: B2:B9, or a list for several series"}, "x": {"type": "string", "description": "Title of that axis"}, "y": {"type": "string"}}},
            }, "required": ["rows"]}},
        }), 2),
        ("change_sheet", "Changes cells of an Excel file there is and adds rows to it. Formats, charts and the other sheets stay, formulas follow. Answers with the cells as they are now.", json!({
            "file_path": {"type": "string", "description": "Full path"},
            "sheet": {"type": "string", "description": "Its name. Not needed when there is only one"},
            "cells": {"type": "object", "description": format!("{{\"B4\":120,\"C4\":\"=B4*2\"}}. A cell is {cell}, which empties it")},
            "rows": {"type": "array", "items": {"type": "array"}, "description": "New rows, below the last one. They get the look of the row above"},
            "before": {"type": "integer", "description": "The new rows go in before this row, such as the row with the total, whose sums then take them in"},
        }), 1),
        ("make_document", "Makes a Word file (.docx) from Markdown: headings, lists, tables, links, bold, and pictures from the folder of this task as ![what it shows](chart.png).", json!({
            "file_path": {"type": "string", "description": "Full path of the new file"},
            "text": {"type": "string", "description": "The whole text, as Markdown"},
        }), 2),
        ("change_document", "Puts other words in the place of some in a Word or PowerPoint file there is, in the same look: to correct it, or to fill in a template.", json!({
            "file_path": {"type": "string", "description": "Full path"},
            "changes": {"type": "array", "items": {"type": "object", "properties": {"old": {"type": "string", "description": "The words exactly as they stand there, inside one paragraph"}, "new": {"type": "string"}}, "required": ["old", "new"]}},
        }), 2),
    ]
}
/// Runs one of them. The gate has judged the path, and made a copy of a file that is not theirs to change.
fn file(tool: &str, args: &Map<String, Value>) -> mcp::Said {
    let said = |k: &str| args.get(k).and_then(Value::as_str).unwrap_or("");
    let path = said("file_path");
    let whole = |v: &str| args.get(v).and_then(|n| n.as_u64().or_else(|| n.as_str()?.trim().parse().ok()));
    // a small model writes a list as text now and then
    let list = |k: &str| args.get(k).cloned().map(|v| v.as_str().and_then(|s| serde_json::from_str(s).ok()).unwrap_or(v)).unwrap_or(Value::Null);
    if tool != "find_files" && !std::path::Path::new(path).is_absolute() { return Err("Give the full path of the file".into()) }
    let file = std::path::Path::new(path);
    if matches!(tool, "read_document" | "change_sheet" | "change_document") && !file.is_file() { return Err(format!("There is no file {path}")) }
    match tool {
        "find_files" => Ok(crate::finder::find(args)),
        "read_document" => dive_office::read(path, said("sheet"), whole("from").unwrap_or(1) as usize),
        "make_sheet" => { let s = list("sheets"); dive_office::sheet(file, &if s.is_object() { json!([s]) } else { s }) }
        "change_sheet" => dive_office::change_sheet(file, file, said("sheet"), list("cells").as_object().unwrap_or(&Map::new()), list("rows").as_array().map_or(&[], Vec::as_slice), whole("before").map(|n| n as u32)),
        "make_document" => {
            // only what lies beside it goes in: a picture from elsewhere was never judged
            let beside = file.parent().map(std::path::Path::to_path_buf).unwrap_or_default();
            dive_office::document(file, said("text"), &|p| { let name = std::path::Path::new(p.trim_start_matches("file:///")).file_name()?; Some(beside.join(name)).filter(|f| f.is_file()) })
        }
        "change_document" => dive_office::change_document(file, file, list("changes").as_array().map_or(&[], Vec::as_slice)),
        _ => Err("There is no such tool".into()),
    }.map(|s| vec![text(s)])
}

/// Answers one message for one of the sets of tools. pages: the ones of the job, made when they are first needed. meant: what each step was judged to be.
pub fn answer(message: &Value, server: &str, pages: &dyn Fn(bool) -> dive_types::Result<Arc<Pages>>, meant: &dyn Fn(&Map<String, Value>) -> Option<Vec<Vec<Meaning>>>) -> Option<Value> {
    if server == "windows" {
        return mcp::answer(message, server, &window_tools(), |tool, args| {
            let ui = Controls::new().map_err(|e| e.message())?;
            if tool == "list_windows" { return Ok(vec![text(ui.list_windows())]) }
            match ui.read_window(args["title"].as_str().unwrap_or("")) {
                Ok(t) => Ok(vec![text(t)]),
                Err(No::Say(why)) => Err(why),
                Err(No::Failed(_)) => Err("The window did not answer. It may be busy, closed, or run as administrator".into()),
            }
        });
    }
    if server == "files" { return mcp::answer(message, server, &file_tools(), file) }
    mcp::answer(message, server, &web_tools(), |tool, args| run(tool, args, pages, meant).map_err(|e: Fail| e.0))
}
/// Which board this page is.
fn board(at: &dive_desk::page::At) -> Option<&'static str> {
    crate::web::urlsplit(&at.url).ok().and_then(|u| dive_desk::canvas::which(&u.host()))
}
/// A drawing arrives on a board as something pasted, in the format both of them know.
fn draw(p: &Pages, args: &Map<String, Value>) -> dive_types::Result<Vec<Value>> {
    use dive_glass::sketch;
    let kind = board(&p.at());
    let (tldraw, own) = (kind == Some("tldraw"), kind.is_none());
    let roomy = if own { 1.3 } else if tldraw { 1.25 } else { 1.15 };
    let list = |k: &str| args.get(k).filter(|v| !v.is_null()).map(|v| v.as_str().and_then(|s| serde_json::from_str(s).ok()).unwrap_or_else(|| v.clone()));
    let items = match (list("flow"), list("items")) {
        (Some(flow), _) => {
            let all = sketch::flow(&flow, 1.0, roomy, false)?;
            let (l, t, r, b) = sketch::bounds(&all);
            if own { return with_tools(p, all, true) }
            sketch::resize(&all, 1.0, 650.0 - (l + r) / 2.0, 440.0 - (t + b) / 2.0)
        }
        (None, Some(items)) => {
            let all: Vec<Value> = items.as_array().cloned().unwrap_or_default().into_iter().map(|mut it| {
                let n = |k: &str| it[k].as_f64();
                if let (Some(x), Some(y), Some(rx)) = (n("cx"), n("cy"), n("r").or(n("rx"))) { // by its middle, as in SVG
                    let ry = n("ry").unwrap_or(rx);
                    for (k, v) in [("x", x - rx), ("y", y - ry), ("w", 2.0 * rx), ("h", 2.0 * ry)] { it[k] = json!(v) }
                }
                it
            }).collect();
            sketch::clean(&all, 1.0)?
        }
        _ => return failed("Give flow or items"),
    };
    if own { return with_tools(p, items, false) }
    let (l, t, r, b) = sketch::bounds(&items);
    // its middle comes to where the mouse is, which has to be over the board
    let middle = (((l + r) / 2.0).clamp(300.0, 1000.0), ((t + b) / 2.0).clamp(200.0, 700.0));
    let zoom = dive_types::re!(r"(\d{2,3}) ?%").captures(p.page(None, "%")?.as_str()).ok().flatten().and_then(|m| m[1].parse::<f64>().ok()).map_or(1.0, |z| z / 100.0);
    let elements = sketch::excalidraw(&items, 1.0 / zoom, None, tldraw);
    let all = json!({"type": "excalidraw/clipboard", "elements": elements, "files": {}}).to_string();
    let mut steps = vec![json!({"do": "keys", "keys": "escape"}), json!({"do": "hover", "x": middle.0, "y": middle.1})];
    if !tldraw { steps.push(json!({"do": "keys", "keys": "r"})) } // puts the welcome text away, which would swallow it
    steps.extend([json!({"do": "paste", "text": all}), json!({"do": "wait", "seconds": 0.6}), json!({"do": "keys", "keys": "escape"})]);
    if l < 20.0 || t < 90.0 || r > 1260.0 || b > 740.0 { steps.extend([json!({"do": "keys", "keys": "shift+1"}), json!({"do": "wait", "seconds": 0.6})]) }
    if !tldraw { steps.push(json!({"do": "keys", "keys": "v"})) }
    let did = p.act(&steps, &[])?;
    if let Some(why) = did.lines().find(|l| l.contains("did not work") || l.contains("did not happen")) { return failed(format!("It was not drawn. {why}")) }
    let seen = p.look(None)?;
    Ok(vec![text(format!("Drawn with {} shapes. See in the picture whether all of it is there and nothing overlaps.{}", items.len(), if tldraw { "" } else { " To save it as a picture: act with keys ctrl+shift+e, then click PNG" })), text(seen.text), picture(&seen.jpeg)])
}
/// The same on any other page with drawing tools: a shape is a click on its tool and a drag. `fit`: it goes where there is room.
fn with_tools(p: &Pages, items: Vec<dive_glass::sketch::Item>, fit: bool) -> dive_types::Result<Vec<Value>> {
    use base64::Engine;
    use dive_glass::{sketch, tools::{self, Move, Tools}};
    let (all, page) = p.tools()?;
    let (Some(has), Some(page)) = (Tools::of(&all), page) else { return failed("This page has no board with shapes to draw with. Open excalidraw.com with go, or draw here with act: click and drag") };
    let page = (page.0 as f64, page.1 as f64, page.2 as f64, page.3 as f64);
    let shot = base64::prelude::BASE64_STANDARD.decode(p.look(None)?.jpeg).ok().and_then(|b| image::load_from_memory(&b).ok()).map(|i| i.to_rgb8());
    let at = |x: f64, y: f64| shot.as_ref().and_then(|s| (x >= 0.0 && y >= 0.0).then(|| s.get_pixel_checked(x as u32, y as u32)).flatten()).map(|c| c.0);
    let free = tools::room(&all, at, page, 1.0);
    let items = if fit { sketch::fit(&items, (free.0 + 24.0, free.1 + 24.0, free.2 - 24.0, free.3 - 24.0), 1.0) } else { items };
    let b = sketch::bounds(&items);
    if b.0 < page.0 || b.1 < page.1 || b.2 > page.2 || b.3 > page.3 { return failed(format!("Some of it lies outside the drawing area, which goes from {:.0},{:.0} to {:.0},{:.0} in the picture. Nothing was drawn", page.0, page.1, page.2, page.3)) }
    let place = |p: &(f64, f64)| json!([p.0, p.1]);
    let steps: Vec<Value> = tools::plan(&has, &items, free, 1.0)?.iter().filter_map(|m| Some(match m {
        Move::Click(at, n) => json!({"do": if *n == 2 { "double" } else { "click" }, "x": at.0, "y": at.1}),
        Move::Drag(all) => json!({"do": "drag", "path": all.iter().map(place).collect::<Vec<_>>()}),
        Move::Type(text) => json!({"do": "type", "text": text}),
        Move::Pause(s) => json!({"do": "wait", "seconds": s}),
        Move::Next => return None,
    })).collect();
    p.swift(&steps)?;
    let seen = p.look(None)?;
    Ok(vec![text(format!("Drawn with {} shapes. See in the picture whether all of it is there and nothing overlaps. Colors, fills and letters look the way this program draws them, and stay so. A shape is moved by dragging it with the select tool", items.len())), text(seen.text), picture(&seen.jpeg)])
}
struct Fail(String);
impl From<dive_types::Fault> for Fail {
    fn from(f: dive_types::Fault) -> Self {
        Fail(f.to_string())
    }
}
fn run(tool: &str, args: &Map<String, Value>, pages: &dyn Fn(bool) -> dive_types::Result<Arc<Pages>>, meant: &dyn Fn(&Map<String, Value>) -> Option<Vec<Vec<Meaning>>>) -> Result<Vec<Value>, Fail> {
    let said = |s: String| Ok(vec![text(s)]);
    let number = |k: &str| args.get(k).and_then(|v| v.as_u64().or_else(|| v.as_str()?.trim().parse().ok()));
    let look = |p: &Pages, on: Option<&Value>| p.look(on).map(|s| vec![text(s.text), picture(&s.jpeg)]);
    match tool {
        "go" => said(pages(true)?.go(args["url"].as_str().unwrap_or(""), args.get("new_tab") == Some(&json!(true)))?),
        "page" => said(pages(false)?.page(number("from").map(|n| n as usize), args.get("find").and_then(Value::as_str).unwrap_or(""))?),
        "look" => Ok(look(&*pages(false)?, args.get("on").filter(|v| !v.is_null()))?),
        "tabs" => {
            let p = pages(false)?;
            match (number("show"), number("close")) {
                (_, Some(n)) => said(p.tab(n as usize, true)?),
                (Some(n), _) => said(p.tab(n as usize, false)?),
                _ => said(p.tabs().iter().enumerate().map(|(i, t)| format!("{} {t}", i + 1)).collect::<Vec<_>>().join("\n")),
            }
        }
        "draw" => Ok(draw(&*pages(false)?, args)?),
        _ => {
            let p = pages(false)?;
            let steps = args.get("steps").and_then(Value::as_array).cloned().unwrap_or_default();
            let Some(meant) = meant(args) else { return Err(Fail("These steps were not judged, so they did not happen. Read the page and try again".into())) };
            let mut out = vec![text(p.act(&steps, &meant)?)];
            if args.get("look") == Some(&json!(true)) && let Ok(more) = look(&p, None) { out.extend(more) }
            Ok(out)
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    /// The user signs in with the browser in front of them. Here a second start on a hidden desktop stands for that.
    #[test]
    fn it_knows_where_they_signed_in() {
        if dive_desk::browser::program().is_none() { return }
        let folder = std::env::temp_dir().join(format!("dive-sites-{}", std::process::id()));
        let web = Arc::new(Web::at(folder.clone(), vec!["--use-mock-keychain".into()]));
        let cookie = |b: &Browser, domain: &str, value: &str| b.ask("", "Storage.setCookies", json!({"cookies": [{"name": "sid", "value": value, "domain": domain, "path": "/", "secure": true, "httpOnly": true, "expires": now() + 90000.0}]})).unwrap();
        cookie(&web.browser().unwrap(), "evil.example", "1"); // a page did that while a job was on it
        web.close();
        web.known(|k| k.shows());
        let theirs = Browser::start(&format!("DiveDesk-test-sites-{}", std::process::id()), &folder, &["--use-mock-keychain"]).unwrap();
        cookie(&theirs, ".crm.example", "2");
        theirs.close();
        let b = web.browser().unwrap();
        cookie(&b, "later.example", "3");
        assert!(web.theirs("https://app.crm.example/deals") && !web.theirs("https://evil.example/") && !web.theirs("https://later.example/"));
        drop(b);
        web.close();
        for _ in 0..40 { if std::fs::remove_dir_all(&folder).is_ok() { break } std::thread::sleep(Duration::from_millis(100)) } // it writes for a moment longer
    }
    /// With the practice board of bench/work, in a browser of its own. DIVE_SEE names a folder for the pictures.
    #[test]
    fn a_diagram_with_the_tools_of_the_page() {
        use base64::Engine;
        let Some(_) = dive_desk::browser::program() else { return };
        let folder = std::env::temp_dir().join(format!("dive-draw-{}", std::process::id()));
        let browser = Arc::new(dive_desk::browser::Browser::start(&format!("DiveDesk-test-draw-{}", std::process::id()), &folder.join("profile"), &["--use-mock-keychain"]).unwrap());
        let pages = Pages::new(browser.clone(), folder.join("got"));
        let board = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../bench/work/apps/board.html");
        pages.go(&format!("file:///{}", board.canonicalize().unwrap().to_string_lossy().trim_start_matches(r"\\?\").replace('\\', "/")), false).unwrap();
        let ask = |args: Value| draw(&pages, args.as_object().unwrap()).unwrap();
        let flow = ask(json!({"flow": {"nodes": ["Customer places order", {"text": "We check the order", "shape": "diamond"}, "Goes to print", "Delivered to customer"], "links": [[0, 1], [1, 2, "OK"], [1, 0, "not OK"], [2, 3]]}}));
        let see = |name: &str, got: &[Value]| if let Ok(to) = std::env::var("DIVE_SEE") { std::fs::write(std::path::Path::new(&to).join(name), base64::prelude::BASE64_STANDARD.decode(got[2]["data"].as_str().unwrap()).unwrap()).unwrap() };
        see("flow.jpg", &flow);
        let shapes = |kind: &str| -> String {
            pages.act(&[json!({"do": "wait", "seconds": 0.1})], &[]).unwrap();
            pages.tools().unwrap().0.iter().filter(|e| e.name.starts_with(kind)).count().to_string()
        };
        assert_eq!(shapes("Rectangle"), "1", "the tools are still there");
        let page = pages.page(None, "").unwrap();
        assert!(page.contains(" objects"), "{page}");
        let light = ask(json!({"items": [{"t": "rect", "x": 850, "y": 300, "w": 120, "h": 300, "color": "black", "fill": "black"}, {"t": "ellipse", "x": 870, "y": 320, "w": 80, "h": 80, "color": "red", "fill": "red"}, {"t": "ellipse", "x": 870, "y": 410, "w": 80, "h": 80, "color": "black", "fill": "yellow"}]}));
        see("light.jpg", &light);
        assert!(draw(&pages, json!({"items": [{"t": "rect", "x": 10, "y": 10, "w": 5000, "h": 300}]}).as_object().unwrap()).is_err_and(|e| e.to_string().contains("outside the drawing area")));
        browser.close();
        let _ = std::fs::remove_dir_all(folder);
    }
}
