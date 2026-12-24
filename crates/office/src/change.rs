//! Changes an Office file they have, and leaves everything else in it as it was: formats, charts, pictures, other sheets.
use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::path::Path;

use calamine::{Data, Reader};
use dive_types::{Map, Value, re};
use fancy_regex::Captures;
use ironcalc_base::{Model, cell::CellValue};
use zip::{ZipArchive, ZipWriter, write::SimpleFileOptions};

use crate::sheet::{Cell, understood};
use crate::{cell, column, escaped, read::{number, plain, read}};

const LARGEST: u64 = 200_000_000;
type Parts = Vec<(String, Vec<u8>)>;

fn opened(path: &Path) -> Result<Parts, String> {
    let file = std::fs::File::open(path).map_err(|e| format!("It could not be opened: {e}"))?;
    let mut zip = ZipArchive::new(std::io::BufReader::new(file)).map_err(|e| format!("It could not be opened: {e}"))?;
    let (mut out, mut all) = (vec![], 0);
    for i in 0..zip.len() {
        let mut f = zip.by_index(i).map_err(|e| format!("It could not be opened: {e}"))?;
        if f.is_dir() { continue }
        let (name, mut b) = (f.name().map_err(|e| e.to_string())?.into_owned(), vec![]);
        all += f.by_ref().take(LARGEST).read_to_end(&mut b).map_err(|e| format!("It could not be read: {e}"))? as u64;
        if all > LARGEST { return Err("It is too large to change here. Open it with desk open".into()) }
        out.push((name, b));
    }
    Ok(out)
}
/// Puts the new file in the place of the old one only when it is whole.
fn saved(path: &Path, parts: &Parts) -> Result<(), String> {
    let near = path.with_extension(format!("dive-{}.tmp", std::process::id()));
    let write = || -> Result<(), Box<dyn std::error::Error>> {
        if let Some(d) = path.parent() { std::fs::create_dir_all(d)? }
        let mut zip = ZipWriter::new(std::fs::File::create(&near)?);
        for (name, b) in parts { zip.start_file(name.as_str(), SimpleFileOptions::default())?; zip.write_all(b)? }
        zip.finish()?.sync_all()?;
        std::fs::rename(&near, path)?;
        Ok(())
    };
    write().map_err(|e| {
        let _ = std::fs::remove_file(&near);
        format!("It could not be saved: {e}. The file is as it was. It may be open in another program")
    })
}
fn part(parts: &Parts, name: &str) -> Option<String> {
    parts.iter().find(|p| p.0.eq_ignore_ascii_case(name)).map(|p| String::from_utf8_lossy(&p.1).into_owned())
}
fn put(parts: &mut Parts, name: &str, text: String) {
    if let Some(p) = parts.iter_mut().find(|p| p.0.eq_ignore_ascii_case(name)) { p.1 = text.into_bytes() }
}
fn value<'a>(tag: &'a str, key: &str) -> Option<&'a str> {
    let at = tag.find(&format!(" {key}=\""))? + key.len() + 3;
    tag[at..].split_once('"').map(|t| t.0)
}
/// Where a relation leads, seen from the part that has it.
fn target(from: &str, to: &str) -> String {
    if let Some(t) = to.strip_prefix('/') { return t.into() }
    let mut at: Vec<&str> = from.split('/').collect();
    at.pop();
    for step in to.split('/') { if step == ".." { at.pop(); } else if step != "." { at.push(step) } }
    at.join("/")
}
fn relations(parts: &Parts, of: &str) -> Vec<(String, String, String)> {
    let (folder, name) = of.rsplit_once('/').unwrap_or(("", of));
    let xml = part(parts, &format!("{folder}/_rels/{name}.rels")).unwrap_or_default();
    re!(r"<Relationship\b[^>]*>").find_iter(&xml).flatten().filter_map(|m| { let t = m.as_str(); Some((value(t, "Id")?.to_string(), value(t, "Type")?.rsplit('/').next()?.to_string(), target(of, &plain(value(t, "Target")?)))) }).collect()
}

// --- spreadsheets
/// One row as it stands in the file: its number, its other attributes, and its cells by column.
struct Row { attrs: String, cells: BTreeMap<u16, String> }
fn rows(data: &str) -> BTreeMap<u32, Row> {
    let (mut out, mut last) = (BTreeMap::new(), 0u32);
    for m in re!(r"(?s)<row\b([^>]*?)(?:/>|>(.*?)</row>)").captures_iter(data).flatten() {
        let attrs = &m[1];
        let r = value(attrs, "r").and_then(|r| r.parse().ok()).unwrap_or(last + 1);
        last = r;
        let (mut cells, mut at) = (BTreeMap::new(), -1i32);
        for c in re!(r"(?s)<c\b[^>]*?(?:/>|>.*?</c>)").find_iter(m.get(2).map_or("", |x| x.as_str())).flatten() {
            let tag = c.as_str().split('>').next().unwrap_or("");
            let col = value(tag, "r").and_then(cell).map_or(at + 1, |x| i32::from(x.1));
            at = col;
            cells.insert(col as u16, c.as_str().to_string());
        }
        out.insert(r, Row { attrs: re!(r#"\s(?:r|spans)="[^"]*""#).replace_all(attrs, "").into_owned(), cells });
    }
    out
}
fn style(cell: Option<&String>) -> Option<u32> {
    cell.and_then(|c| value(c.split('>').next()?, "s")?.parse().ok())
}
/// Moves the places in a formula or a range down by n, from this row on. own: the sheet it stands in. A range that ends right above the new rows takes them in when `take` is set.
fn moved(f: &str, own: &str, sheet: &str, from: u32, n: u32, take: bool) -> String {
    let quoted = |s: &str| s.trim_matches('\'').replace("''", "'").eq_ignore_ascii_case(sheet);
    let shift = |c: &str, by: bool| -> String {
        let Ok(Some(m)) = re!(r"^(\$?[A-Za-z]{1,3}\$?)(\d+)$").captures(c) else { return c.into() };
        let row: u32 = m[2].parse().unwrap_or(0);
        if row >= from || by { format!("{}{}", &m[1], row + n) } else { c.into() }
    };
    f.split('"').enumerate().map(|(i, s)| if i % 2 == 1 { s.to_string() } else {
        re!(r"((?:'(?:[^']|'')+'|[\p{L}\d_.]+)!)?(?<![\p{L}\d_.$])(\$?[A-Za-z]{1,3}\$?\d+)(?::(\$?[A-Za-z]{1,3}\$?\d+))?(?![\p{L}\d_.(!])").replace_all(s, |m: &Captures<'_, str>| {
            let at = m.get(1).map_or("", |x| x.as_str());
            if !(if at.is_empty() { own.eq_ignore_ascii_case(sheet) } else { quoted(at.trim_end_matches('!')) }) { return m[0].to_string() }
            match m.get(3) {
                Some(end) => {
                    let ((a, left), (b, right)) = (cell(&m[2]).map_or((0, 0), |x| (x.0 + 1, x.1)), cell(end.as_str()).map_or((0, 0), |x| (x.0 + 1, x.1)));
                    // "B$2:B5" is a running total: each row ends at itself
                    let fixed = |c: &str| re!(r"\$\d").is_match(c).unwrap_or(false);
                    let runs = fixed(&m[2]) && !fixed(end.as_str());
                    format!("{at}{}:{}", shift(&m[2], false), shift(end.as_str(), take && b + 1 == from && (a < b || a == b && left == right) && !runs))
                }
                None => format!("{at}{}", shift(&m[2], false)),
            }
        }).into_owned()
    }).collect::<Vec<_>>().join("\"")
}
/// A style like this one that shows numbers this way. One that has a format of its own stays.
fn styled(styles: &mut String, base: u32, format: &str) -> u32 {
    let Some(open) = styles.find("<cellXfs") else { return base };
    let Some(end) = styles[open..].find("</cellXfs>").map(|e| open + e) else { return base };
    let all: Vec<String> = re!(r"(?s)<xf\b[^>]*?(?:/>|>.*?</xf>)").find_iter(&styles[open..end]).flatten().map(|m| m.as_str().to_string()).collect();
    let Some(xf) = all.get(base as usize).cloned() else { return base };
    let head = xf.split('>').next().unwrap_or("");
    if value(head, "numFmtId").is_some_and(|n| n != "0") { return base }
    let code = escaped(format);
    let known = re!(r"<numFmt\b[^>]*>").find_iter(styles).flatten().find(|m| value(m.as_str(), "formatCode") == Some(&code)).and_then(|m| value(m.as_str(), "numFmtId").map(String::from));
    let id = known.clone().unwrap_or_else(|| (re!(r#"<numFmt\b[^>]*numFmtId="(\d+)""#).captures_iter(styles.as_str()).flatten().filter_map(|m| m[1].parse::<u32>().ok()).max().unwrap_or(0).max(199) + 1).to_string());
    let tag = re!(r#"\s(?:numFmtId|applyNumberFormat)="[^"]*""#).replace_all(head, "").replacen("<xf", &format!("<xf numFmtId=\"{id}\" applyNumberFormat=\"1\""), 1);
    let new = format!("{tag}{}", &xf[head.len()..]);
    if let Some(i) = all.iter().position(|x| *x == new) { return i as u32 }
    styles.insert_str(end, &new);
    let head = styles[open..].find('>').map_or(open, |e| open + e);
    let counted = re!(r#"count="\d+""#).replace(&styles[open..head], format!("count=\"{}\"", all.len() + 1)).into_owned();
    styles.replace_range(open..head, &counted);
    if known.is_none() {
        let one = format!("<numFmt numFmtId=\"{id}\" formatCode=\"{code}\"/>");
        if let Some(at) = styles.find("</numFmts>") {
            styles.insert_str(at, &one);
        } else if let Some(at) = styles.find("<styleSheet").and_then(|s| styles[s..].find('>').map(|e| s + e + 1)) {
            styles.insert_str(at, &format!("<numFmts>{one}</numFmts>"));
        }
        *styles = re!(r#"<numFmts\b[^>]*>"#).replace(styles, "<numFmts>").into_owned();
        let n = re!(r"<numFmt\b(?!s)").find_iter(styles).count();
        *styles = styles.replacen("<numFmts>", &format!("<numFmts count=\"{n}\">"), 1);
    }
    all.len() as u32
}
fn written(at: &str, style: Option<u32>, v: &Cell) -> String {
    let s = style.filter(|s| *s > 0).map_or(String::new(), |s| format!(" s=\"{s}\""));
    match v {
        Cell::None => format!("<c r=\"{at}\"{s}/>"),
        Cell::Number(n, _) => format!("<c r=\"{at}\"{s}><v>{n}</v></c>"),
        Cell::Bool(b) => format!("<c r=\"{at}\"{s} t=\"b\"><v>{}</v></c>", u8::from(*b)),
        Cell::Text(t) => format!("<c r=\"{at}\"{s} t=\"inlineStr\"><is><t xml:space=\"preserve\">{}</t></is></c>", escaped(t)),
        Cell::Formula(f) => format!("<c r=\"{at}\"{s}><f>{}</f></c>", escaped(f.trim_start_matches('='))),
    }
}
/// The whole workbook worked out: every value, by sheet, row and column. None when it cannot be.
struct Results<'a> { model: Model<'a>, names: Vec<String> }
fn worked_out(path: &Path) -> Option<Results<'static>> {
    let mut book = calamine::open_workbook_auto(path).ok()?;
    let names = book.sheet_names();
    let mut model = Model::new_empty("book", "en", "UTC", "en").ok()?;
    let mut count = 0;
    for (i, n) in names.iter().enumerate() { if i == 0 { model.rename_sheet_by_index(0, n).ok()? } else { model.add_sheet(n).ok()? } }
    for (n, f) in book.defined_names().to_vec() { let _ = model.new_defined_name(&n, None, f.trim_start_matches('=')); }
    for (i, n) in names.iter().enumerate() {
        let i = i as u32;
        let range = book.worksheet_range(n).ok()?;
        let (top, left) = range.start().unwrap_or_default();
        for (r, c, v) in range.used_cells() {
            let (r, c) = (top as i32 + r as i32 + 1, left as i32 + c as i32 + 1);
            count += 1;
            let _ = match v { Data::Int(x) => model.update_cell_with_number(i, r, c, *x as f64), Data::Float(x) => model.update_cell_with_number(i, r, c, *x), Data::DateTime(x) => model.update_cell_with_number(i, r, c, x.as_f64()), Data::Bool(b) => model.update_cell_with_bool(i, r, c, *b), Data::Empty | Data::Error(_) => Ok(()), v => model.update_cell_with_text(i, r, c, &v.to_string()) };
        }
        let formulas = book.worksheet_formula(n).ok()?;
        let (top, left) = formulas.start().unwrap_or_default();
        for (r, c, f) in formulas.used_cells().filter(|f| !f.2.is_empty()) { let _ = model.set_user_input(i, top as i32 + r as i32 + 1, left as i32 + c as i32 + 1, format!("={}", f.trim_start_matches('='))); }
        if count > 300_000 { return None }
    }
    model.evaluate();
    Some(Results { model, names })
}

/// Changes cells of a spreadsheet and adds rows. cells: {"B4": 12, "C4": "=B4*2"}, null empties one. rows go below the last one, or before the row `before`, and look like the row above them.
pub fn change_sheet(from: &Path, to: &Path, sheet: &str, cells: &Map<String, Value>, add: &[Value], before: Option<u32>) -> Result<String, String> {
    if !crate::read::end(&from.to_string_lossy()).starts_with("xls") || matches!(crate::read::end(&from.to_string_lossy()).as_str(), "xls" | "xlsb") { return Err("Only .xlsx files are changed here. Open this one with desk open".into()) }
    if cells.is_empty() && add.is_empty() { return Err("Say what to change: cells, rows, or both".into()) }
    let mut parts = opened(from)?;
    let book = part(&parts, "xl/workbook.xml").ok_or("This is no Excel file")?;
    let related = relations(&parts, "xl/workbook.xml");
    let sheets: Vec<(String, String)> = re!(r"<(?:\w+:)?sheet\b[^>]*>").find_iter(&book).flatten().filter_map(|m| { let id = value(m.as_str(), "r:id")?; Some((plain(value(m.as_str(), "name")?), related.iter().find(|r| r.0 == id)?.2.clone())) }).collect();
    let names = || sheets.iter().map(|s| s.0.as_str()).collect::<Vec<_>>().join(", ");
    let (name, file) = match sheets.iter().find(|s| s.0.eq_ignore_ascii_case(sheet.trim())) { Some(s) => s.clone(), None if sheet.trim().is_empty() && sheets.len() == 1 => sheets[0].clone(), None => return Err(format!("Say which sheet. It has: {}", names())) };
    let mut xml = part(&parts, &file).ok_or("This sheet could not be read")?;
    let mut styles = part(&parts, "xl/styles.xml").unwrap_or_default();

    // formulas that lean on another cell stand on their own first
    if re!(r#"<f\b[^>]*t="shared""#).is_match(&xml).unwrap_or(false) {
        let all = calamine::open_workbook_auto(from).ok().and_then(|mut b| b.worksheet_formula(&name).ok()).ok_or("Its formulas could not be read")?;
        let (top, left) = all.start().unwrap_or_default();
        xml = re!(r#"(?s)(<c\b[^>]*\sr="([A-Z]+\d+)"[^>]*>)<f\b[^>]*t="shared"[^>]*?(?:/>|>.*?</f>)"#).replace_all(&xml, |m: &Captures<'_, str>| {
            let f = cell(&m[2]).and_then(|(r, c)| Some(all.get(((r.checked_sub(top)?) as usize, (u32::from(c).checked_sub(left)?) as usize))?.clone())).filter(|f| !f.is_empty());
            f.map_or_else(|| m[0].to_string(), |f| format!("{}<f>{}</f>", &m[1], escaped(&f)))
        }).into_owned();
    }
    let data = re!(r"(?s)<sheetData\b[^>]*?(?:/>|>.*?</sheetData>)").find(&xml).ok().flatten().map(|m| (m.start(), m.end())).ok_or("This sheet could not be read")?;
    let mut all = rows(&xml[data.0..data.1]);
    let last = all.iter().rev().find(|r| r.1.cells.values().any(|c| c.contains("<v") || c.contains("<f") || c.contains("<is"))).map_or(0, |r| *r.0);
    let wanted = |k: &str| cell(k).map(|(r, c)| (r + 1, c)).ok_or_else(|| format!("{k} is no name of a cell, such as B4"));
    let marked: Vec<((u32, u16), Cell)> = cells.iter().map(|(k, v)| Ok((wanted(k)?, understood(v)))).collect::<Result<_, String>>()?;

    let n = add.len() as u32;
    let mut outside = (xml[..data.0].to_string(), xml[data.1..].to_string());
    let from_row = before.filter(|b| *b > 0 && *b <= last);
    if let Some(b) = from_row && n > 0 {
        // all below goes down, here and wherever something points at it
        let below = all.split_off(&b);
        all.extend(below.into_iter().map(|(r, row)| (r + n, row)));
        let range = |s: &str| re!(r#"\b(ref|sqref|activeCell|topLeftCell)="([^"]*)""#).replace_all(s, |m: &Captures<'_, str>| format!("{}=\"{}\"", &m[1], m[2].split(' ').map(|r| moved(r, &name, &name, b, n, true)).collect::<Vec<_>>().join(" "))).into_owned();
        outside = (range(&outside.0), range(&outside.1));
        let formulas = |x: &str, own: &str| re!(r"(?s)(<(?:f|formula|formula1|formula2|c:f|xm:f|definedName)\b[^>]*>)([^<]+)(</)").replace_all(x, |m: &Captures<'_, str>| format!("{}{}{}", &m[1], escaped(&moved(&plain(&m[2]), own, &name, b, n, true)), &m[3])).into_owned();
        for row in all.values_mut() { for c in row.cells.values_mut().filter(|c| c.contains("<f")) { *c = formulas(c, &name) } }
        outside.1 = formulas(&outside.1, &name);
        for i in 0..parts.len() {
            let p = parts[i].0.clone();
            if p == file || !p.ends_with(".xml") || !(p.starts_with("xl/worksheets/") || p.starts_with("xl/charts/") || p == "xl/workbook.xml") { continue }
            let own = sheets.iter().find(|s| s.1 == p).map_or("", |s| s.0.as_str()).to_string();
            let text = String::from_utf8_lossy(&parts[i].1).into_owned();
            parts[i].1 = formulas(&text, &own).into_bytes();
        }
        for (_, kind, p) in relations(&parts, &file) {
            let Some(text) = part(&parts, &p) else { continue };
            if kind == "table" { put(&mut parts, &p, range(&text)) }
            if kind == "drawing" { put(&mut parts, &p, re!(r"<xdr:row>(\d+)</xdr:row>").replace_all(&text, |m: &Captures<'_, str>| { let r: u32 = m[1].parse().unwrap_or(0); format!("<xdr:row>{}</xdr:row>", if r + 1 >= b { r + n } else { r }) }).into_owned()) }
        }
    }
    let first = from_row.unwrap_or(last + 1);
    let mut set: Vec<((u32, u16), Cell, bool)> = marked.into_iter().map(|((r, c), v)| ((if from_row.is_some_and(|b| r >= b) { r + n } else { r }, c), v, false)).collect();
    for (i, row) in add.iter().enumerate() {
        let row = row.as_array().ok_or("rows is a list of lists: [[\"March\", 120]]")?;
        set.extend(row.iter().enumerate().map(|(c, v)| ((first + i as u32, c as u16), understood(v), true)));
        if let Some(like) = all.get(&(first.saturating_sub(1))).map(|r| r.attrs.clone()).filter(|_| first > 1) { all.entry(first + i as u32).or_insert(Row { attrs: like, cells: BTreeMap::new() }); }
    }
    let above: BTreeMap<u16, u32> = all.get(&(first.saturating_sub(1))).map(|r| r.cells.iter().filter_map(|(c, x)| Some((*c, style(Some(x))?))).collect()).unwrap_or_default();
    let mut told = vec![];
    for ((r, c), v, new) in &set {
        let at = format!("{}{r}", column(*c as usize));
        let row = all.entry(*r).or_insert(Row { attrs: String::new(), cells: BTreeMap::new() });
        let mut look = style(row.cells.get(c)).or_else(|| new.then(|| above.get(c).copied()).flatten());
        if let Cell::Number(_, Some(how)) = v { look = Some(styled(&mut styles, look.unwrap_or(0), how)) }
        row.cells.insert(*c, written(&at, look, v));
        told.push(at);
    }
    // a table that ended here goes on
    if from_row.is_none() && n > 0 && last > 0 {
        for (_, _, p) in relations(&parts, &file).into_iter().filter(|r| r.1 == "table") {
            let Some(text) = part(&parts, &p) else { continue };
            if value(&text, "totalsRowCount").is_some_and(|t| t != "0") { continue }
            put(&mut parts, &p, re!(r#"(\sref="[A-Z]+\d+:[A-Z]+)(\d+)""#).replace_all(&text, |m: &Captures<'_, str>| if m[2].parse() == Ok(last) { format!("{}{}\"", &m[1], last + n) } else { m[0].to_string() }).into_owned());
        }
    }
    let body = |all: &BTreeMap<u32, Row>| all.iter().map(|(r, row)| {
        // a cell that moved says its new place
        let cells: String = row.cells.iter().map(|(c, x)| { let at = format!("{}{r}", column(*c as usize)); if value(x.split('>').next().unwrap_or(""), "r").is_some() { re!(r#"\sr="[^"]*""#).replace(x, format!(" r=\"{at}\"")).into_owned() } else { x.replacen("<c", &format!("<c r=\"{at}\""), 1) } }).collect();
        format!("<row r=\"{r}\"{}>{cells}</row>", row.attrs)
    }).collect::<String>();
    let head = re!(r"<dimension\b[^>]*/>").replace(&outside.0, "").into_owned();
    put(&mut parts, &file, format!("{head}<sheetData>{}</sheetData>{}", body(&all), outside.1));
    if !styles.is_empty() { put(&mut parts, "xl/styles.xml", styles) }
    // the order they are worked out in is made anew, and every program works them out when it opens the file
    parts.retain(|p| !p.0.eq_ignore_ascii_case("xl/calcChain.xml"));
    for p in ["[Content_Types].xml", "xl/_rels/workbook.xml.rels"] { if let Some(t) = part(&parts, p) { put(&mut parts, p, re!(r"<(?:Override|Relationship)\b[^>]*calcChain[^>]*/>").replace_all(&t, "").into_owned()) } }
    let book = part(&parts, "xl/workbook.xml").unwrap_or(book);
    let calc = if re!(r"<calcPr\b").is_match(&book).unwrap_or(false) { re!(r#"<calcPr\b[^>]*?(/?)>"#).replace(&book, |m: &Captures<'_, str>| { let t = re!(r#"\sfullCalcOnLoad="[^"]*""#).replace(&m[0], "").into_owned(); t.replacen("<calcPr", "<calcPr fullCalcOnLoad=\"1\"", 1) }).into_owned() }
        else { let at = book.find("</definedNames>").map(|a| a + 15).or_else(|| book.find("</sheets>").map(|a| a + 9)).unwrap_or(book.len()); format!("{}<calcPr fullCalcOnLoad=\"1\"/>{}", &book[..at], &book[at..]) };
    put(&mut parts, "xl/workbook.xml", calc);

    // the results of the formulas, so that they are right also for whoever only reads the file
    let trial = std::env::temp_dir().join(format!("dive-sheet-{}-{:x}.xlsx", std::process::id(), dive_types::now().to_bits()));
    saved(&trial, &parts)?;
    let results = worked_out(&trial);
    let _ = std::fs::remove_file(&trial);
    let mut open = vec![];
    for (sheet, p) in &sheets {
        let (Some(text), Some(i)) = (part(&parts, p), results.as_ref().and_then(|r| r.names.iter().position(|n| n == sheet))) else { continue };
        let model = results.as_ref().map(|r| &r.model);
        let new = re!(r"(?s)<c\b([^>]*)>(<f\b[^>]*?(?:/>|>.*?</f>))(<v>.*?</v>|<v/>)?</c>").replace_all(&text, |m: &Captures<'_, str>| {
            let Some((r, c)) = value(&m[1], "r").and_then(cell) else { return m[0].to_string() };
            let attrs = re!(r#"\st="[^"]*""#).replace_all(&m[1], "").into_owned();
            match model.and_then(|x| x.get_cell_value_by_index(i as u32, r as i32 + 1, i32::from(c) + 1).ok()) {
                Some(CellValue::Number(x)) => format!("<c{attrs}>{}<v>{}</v></c>", &m[2], number(x)),
                Some(CellValue::Boolean(b)) => format!("<c{attrs} t=\"b\">{}<v>{}</v></c>", &m[2], u8::from(b)),
                Some(CellValue::String(s)) if !s.starts_with('#') => format!("<c{attrs} t=\"str\">{}<v>{}</v></c>", &m[2], escaped(&s)),
                Some(CellValue::String(_)) if m[1].contains("t=\"e\"") => m[0].to_string(), // it was an error before
                _ => { open.push(format!("{}{} in “{sheet}”", column(c as usize), r + 1)); format!("<c{attrs}>{}</c>", &m[2]) }
            }
        }).into_owned();
        put(&mut parts, p, new);
    }
    saved(to, &parts)?;
    let open = if open.is_empty() { String::new() } else { format!("\nThese give an error, or are only worked out when a program opens the file: {}{}. Look whether their formulas are right.", open.iter().take(12).cloned().collect::<Vec<_>>().join(", "), if open.len() > 12 { " and more" } else { "" }) };
    let now = read(&to.to_string_lossy(), &name, 1)?;
    let (low, high) = set.iter().fold((u32::MAX, 0), |(a, b), s| (a.min(s.0.0), b.max(s.0.0)));
    let near = now.lines().enumerate().filter(|(i, l)| *i < 3 || l.starts_with("Formulas") || l.split(" | ").next().and_then(|n| n.parse::<u32>().ok()).is_some_and(|r| r + 2 >= low && r <= high + 3)).map(|x| x.1).take(60).collect::<Vec<_>>().join("\n");
    Ok(format!("Saved {}. Changed: {}. Around it now, with the results of the formulas:\n{near}{open}", to.display(), if told.len() > 30 { format!("{} cells", told.len()) } else { told.join(", ") }))
}

// --- words in documents and slides
/// Puts other words in the place of these, in the look they have. changes: [{"old", "new"}]. Nothing happens unless all of the old ones are there.
pub fn change_document(from: &Path, to: &Path, changes: &[Value]) -> Result<String, String> {
    let kind = crate::read::end(&from.to_string_lossy());
    let word = matches!(kind.as_str(), "docx" | "docm" | "dotx");
    if !word && !matches!(kind.as_str(), "pptx" | "pptm") { return Err("Only .docx and .pptx files are changed here. Open this one with desk open".into()) }
    let pairs: Vec<(String, String)> = changes.iter().filter_map(|c| Some((c["old"].as_str()?.trim_matches('\n').to_string(), c["new"].as_str()?.trim_matches('\n').to_string()))).filter(|p| !p.0.is_empty()).collect();
    if pairs.is_empty() { return Err("changes is a list such as [{\"old\": \"30 April\", \"new\": \"15 May\"}]".into()) }
    if let Some(p) = pairs.iter().find(|p| p.0.contains('\n')) { return Err(format!("“{}…” goes over several paragraphs. Change one paragraph at a time", p.0.chars().take(40).collect::<String>())) }
    let mut parts = opened(from)?;
    let mut count = vec![0; pairs.len()];
    let wanted = |n: &str| if word { n.starts_with("word/") && n.ends_with(".xml") && ["document", "header", "footer", "footnotes", "endnotes"].iter().any(|w| n[5..].starts_with(w)) } else { (n.starts_with("ppt/slides/slide") || n.starts_with("ppt/notesSlides/")) && n.ends_with(".xml") };
    for p in parts.iter_mut().filter(|p| wanted(&p.0)) {
        let text = String::from_utf8_lossy(&p.1).into_owned();
        let mut new = text;
        for (i, (old, with)) in pairs.iter().enumerate() { let (t, n) = replaced(&new, if word { "w" } else { "a" }, old, with); count[i] += n; if n > 0 { new = t } }
        p.1 = new.into_bytes();
    }
    let missing: Vec<String> = pairs.iter().zip(&count).filter(|x| *x.1 == 0).map(|x| format!("“{}”", x.0.0.chars().take(80).collect::<String>())).collect();
    if !missing.is_empty() { return Err(format!("Nothing was changed, because these words are not in it: {}. Read it with read_office and take them over exactly, one paragraph at a time", missing.join(", "))) }
    saved(to, &parts)?;
    Ok(format!("Saved {}. {}", to.display(), pairs.iter().zip(&count).map(|((o, n), c)| format!("“{}” is now “{}”{}", o.chars().take(60).collect::<String>(), n.chars().take(60).collect::<String>(), if *c > 1 { format!(" in {c} places") } else { String::new() })).collect::<Vec<_>>().join("; ")))
}
/// Compared as an eye does: every quote mark and every space is like the others.
fn eyed(c: char) -> char {
    match c { '’' | '‘' | 'ʼ' => '\'', '“' | '”' | '„' => '"', '\u{a0}' | '\u{202f}' | '\t' => ' ', '\u{2011}' => '-', c => c }
}
fn replaced(xml: &str, space: &str, old: &str, new: &str) -> (String, usize) {
    // the pieces of text and where they stand, paragraph by paragraph
    let (open, close, para) = (format!("<{space}:t"), format!("</{space}:t>"), format!("</{space}:p>"));
    let (mut out, mut at, mut n) = (String::with_capacity(xml.len()), 0, 0);
    let old: Vec<char> = old.chars().map(eyed).collect();
    while at < xml.len() {
        let end = xml[at..].find(&para).map_or(xml.len(), |e| at + e + para.len());
        let block = &xml[at..end];
        at = end;
        let (mut pieces, mut look) = (vec![], 0); // (start of the text, end, its letters)
        while let Some(s) = block[look..].find(&open).map(|s| look + s) {
            let after = &block[s + open.len()..];
            look = s + open.len();
            if !after.starts_with(['>', ' ']) { continue }
            let Some(gt) = after.find('>') else { break };
            if after[..gt].ends_with('/') { continue }
            let from = look + gt + 1;
            let Some(to) = block[from..].find(&close).map(|e| from + e) else { break };
            pieces.push((s, to + close.len(), plain(&block[from..to]).chars().collect::<Vec<char>>()));
            look = to;
        }
        let all: Vec<char> = pieces.iter().flat_map(|p| p.2.iter().map(|c| eyed(*c))).collect();
        let mut hits = vec![];
        let mut i = 0;
        while i + old.len() <= all.len() { if all[i..i + old.len()] == old[..] { hits.push(i); i += old.len() } else { i += 1 } }
        if hits.is_empty() { out += block; continue }
        n += hits.len();
        // the first piece that has a letter of it takes the new words, so they look like the old ones
        let (mut done, mut start) = (0, 0);
        for (from, to, letters) in &pieces {
            out += &block[done..*from];
            let mut text = String::new();
            for (k, c) in letters.iter().enumerate() {
                let here = start + k;
                if hits.contains(&here) { text += new }
                if !hits.iter().any(|h| (*h..h + old.len()).contains(&here)) { text.push(*c) }
            }
            start += letters.len();
            let lines: Vec<String> = text.split('\n').map(|l| format!("<{space}:t{}>{}</{space}:t>", if space == "w" { " xml:space=\"preserve\"" } else { "" }, escaped(l))).collect();
            out += &if space == "w" { lines.join("<w:br/>") } else { lines.join(" ").replace("</a:t> <a:t>", " ") };
            done = *to;
        }
        out += &block[done..];
    }
    (out, n)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn places_move_down() {
        for (f, own, want) in [("SUM(B2:B9)", "Costs", "SUM(B2:B11)"), ("SUM(B2:B12)+B10", "Costs", "SUM(B2:B14)+B12"), ("B3*$C$10", "Costs", "B3*$C$12"), ("Costs!B10+B10", "Other", "Costs!B12+B10"), ("'My costs'!B10", "Other", "'My costs'!B10"), ("LOG10(B10)&\"B10\"", "Costs", "LOG10(B12)&\"B10\""), ("SUM(B:B)", "Costs", "SUM(B:B)"),
            // a list of one line grows too. The sum of a line does not take in the lines below it, and a running total ends at itself
            ("SUM(B9:B9)", "Costs", "SUM(B9:B11)"), ("SUM(B9:F9)", "Costs", "SUM(B9:F9)"), ("SUM(B$2:B9)", "Costs", "SUM(B$2:B9)"), ("SUM($B$2:$B$9)", "Costs", "SUM($B$2:$B$11)")] {
            assert_eq!(moved(f, own, "Costs", 10, 2, true), want, "{f}");
        }
    }
    #[test]
    fn words_over_several_pieces() {
        let x = "<w:p><w:r><w:t>Valid un</w:t></w:r><w:r><w:rPr><w:b/></w:rPr><w:t>til 30&#160;April</w:t></w:r><w:r><w:t xml:space=\"preserve\"> &amp; on.</w:t></w:r></w:p><w:p><w:r><w:tab/><w:t>30 April</w:t></w:r></w:p>";
        let (y, n) = replaced(x, "w", "until 30 April", "until 15 May");
        assert_eq!((n, y.contains("Valid until 15 May</w:t>"), y.contains("<w:b/></w:rPr><w:t xml:space=\"preserve\"></w:t>"), y.contains(" &amp; on.")), (1, true, true, true), "{y}");
        assert_eq!(replaced(x, "w", "30 April", "x").1, 2);
    }
}
