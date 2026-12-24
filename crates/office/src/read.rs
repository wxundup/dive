//! The text of an Office file or a PDF, for a model to read.
use std::io::Read;
use std::path::Path;

use calamine::{Data, Reader};

use crate::column;

/// Letters of one answer. The rest is there to ask for.
const MOST: usize = 14_000;
/// Nothing in a file may take more memory than this.
const LARGEST: u64 = 80_000_000;

/// Whether this kind of file is read here.
pub fn reads(path: &str) -> bool {
    matches!(end(path).as_str(), "xlsx" | "xlsm" | "xlsb" | "xls" | "ods" | "docx" | "docm" | "pptx" | "pptm" | "odt" | "odp" | "pdf")
}
pub(crate) fn end(path: &str) -> String {
    Path::new(path).extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default()
}

/// What is in it. sheet: only this one of a spreadsheet. from: go on from this line, counted from 1.
pub fn read(path: &str, sheet: &str, from: usize) -> Result<String, String> {
    let lines = match end(path).as_str() {
        "xlsx" | "xlsm" | "xlsb" | "xls" | "ods" => table(path, sheet)?,
        "docx" | "docm" => words(path, |n| n == "word/document.xml")?,
        "pptx" | "pptm" => words(path, |n| n.starts_with("ppt/slides/slide") && n.ends_with(".xml"))?,
        "odt" | "odp" => words(path, |n| n == "content.xml")?,
        "pdf" => pages(path)?,
        e => return Err(format!("A .{e} file is not read here. Read, or a program on your desktop, may open it")),
    };
    let from = from.max(1);
    if from > lines.len() { return Ok(if lines.is_empty() { "There is nothing in it".into() } else { format!("It has only {} lines", lines.len()) }) }
    let (mut out, mut size, mut to) = (vec![], 0, from - 1);
    while to < lines.len() && (size + lines[to].len() < MOST || to + 1 == from) {
        size += lines[to].len() + 1;
        out.push(lines[to].chars().take(4000).collect::<String>());
        to += 1;
    }
    if to < lines.len() { out.push(format!("(line {to} of {}. Go on with from: {})", lines.len(), to + 1)) }
    Ok(out.join("\n"))
}

fn shown(d: &Data) -> String {
    match d {
        Data::Empty => String::new(),
        Data::Float(f) => number(*f),
        Data::DateTime(t) => date(t.as_f64()),
        Data::Error(e) => e.to_string(),
        d => d.to_string().replace(['\n', '\r'], " / ").replace('|', "¦"),
    }
}
/// Without the dust of floating point.
pub(crate) fn number(f: f64) -> String {
    let near = format!("{f:.10}");
    let near = if near.contains('.') { near.trim_end_matches('0').trim_end_matches('.') } else { &near };
    if near == "0" && f != 0.0 { format!("{f:e}") } else { near.into() }
}
/// What Excel counts in days since 1900 as a date.
fn date(days: f64) -> String {
    let (day, part) = (days.floor() as i64, ((days - days.floor()) * 86400.0).round() as i64);
    let time = format!("{:02}:{:02}", part / 3600, part % 3600 / 60);
    if day == 0 { return time }
    let (y, m, d) = civil(day - 25569);
    if part == 0 { format!("{y:04}-{m:02}-{d:02}") } else { format!("{y:04}-{m:02}-{d:02} {time}") }
}
/// Days since 1970 as year, month and day.
fn civil(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(m <= 2), m, doy - (153 * mp + 2) / 5 + 1)
}

fn table(path: &str, only: &str) -> Result<Vec<String>, String> {
    let mut book = calamine::open_workbook_auto(path).map_err(|e| format!("It could not be opened: {e}"))?;
    let names = book.sheet_names();
    if !only.is_empty() && !names.iter().any(|n| n.eq_ignore_ascii_case(only)) { return Err(format!("There is no sheet “{only}”. It has: {}", names.join(", "))) }
    let mut out = vec![];
    for name in names.iter().filter(|n| only.is_empty() || n.eq_ignore_ascii_case(only)) {
        let Ok(range) = book.worksheet_range(name) else { continue };
        let (top, left) = range.start().unwrap_or_default();
        let (rows, cols) = range.get_size();
        out.push(format!("Sheet “{name}”, {rows} rows, {cols} columns{}", if rows == 0 { ", empty" } else { "" }));
        if rows == 0 { continue }
        out.push(format!("  | {}", (0..cols).map(|c| column(left as usize + c)).collect::<Vec<_>>().join(" | ")));
        for (i, row) in range.rows().enumerate() {
            if row.iter().all(|c| matches!(c, Data::Empty)) { continue }
            out.push(format!("{} | {}", top as usize + i + 1, row.iter().map(shown).collect::<Vec<_>>().join(" | ")));
        }
        // formulas one below the other that say the same are told once
        let Ok(formulas) = book.worksheet_formula(name) else { continue };
        let (ft, fl) = formulas.start().unwrap_or_default();
        let mut said: Vec<(usize, String, usize, usize, String)> = vec![]; // column, pattern, first row, last row, as written
        for (r, c, f) in formulas.used_cells().filter(|f| !f.2.is_empty()) {
            let (row, col) = (ft as usize + r + 1, fl as usize + c);
            let like = dive_types::re!(r"(\$?)([A-Z]{1,3})(\$?)(\d+)\b").replace_all(f, |m: &fancy_regex::Captures<'_, str>| if &m[3] == "$" { m[0].to_string() } else { format!("{}{}[{}]", &m[1], &m[2], m[4].parse::<i64>().unwrap_or(0) - row as i64) }).into_owned();
            match said.iter_mut().find(|s| s.0 == col && s.1 == like && s.3 + 1 == row) { Some(s) => s.3 = row, None => said.push((col, like, row, row, f.clone())) }
        }
        if !said.is_empty() {
            let one = |s: &(usize, String, usize, usize, String)| { let c = column(s.0); if s.2 == s.3 { format!("{c}{} ={}", s.2, s.4) } else { format!("{c}{} ={} and the same down to {c}{}", s.2, s.4, s.3) } };
            out.push(format!("Formulas: {}{}", said.iter().take(60).map(one).collect::<Vec<_>>().join("; "), if said.len() > 60 { format!("; and {} more", said.len() - 60) } else { String::new() }));
        }
    }
    // a chart cannot be read, but it matters that it is there
    if let Ok(zip) = std::fs::File::open(path).map_err(|_| ()).and_then(|f| zip::ZipArchive::new(std::io::BufReader::new(f)).map_err(|_| ())) {
        let charts = zip.file_names().flatten().filter(|n| n.starts_with("xl/charts/chart")).count();
        if charts > 0 { out.push(format!("Charts in the file: {charts}")) }
    }
    Ok(out)
}

fn pages(path: &str) -> Result<Vec<String>, String> {
    // it gives up loudly on a broken file
    let all = std::panic::catch_unwind(|| pdf_extract::extract_text_by_pages(path)).map_err(|_| "It is damaged".to_string()).and_then(|r| r.map_err(|e| e.to_string())).map_err(|e| format!("Its text could not be read: {e}. Open it with web go and look at it"))?;
    if all.iter().all(|p| p.trim().is_empty()) { return Err(format!("Its {} pages are pictures without text, such as a scan. Read shows them to you", all.len())) }
    let mut out = vec![];
    for (i, p) in all.iter().enumerate() {
        out.push(format!("--- Page {} of {}", i + 1, all.len()));
        out.extend(p.lines().map(|l| l.split_whitespace().collect::<Vec<_>>().join(" ")).filter(|l| !l.is_empty()));
    }
    Ok(out)
}

/// The text in the parts of a zipped document, with tables as lines.
fn words(path: &str, wanted: impl Fn(&str) -> bool) -> Result<Vec<String>, String> {
    let file = std::fs::File::open(path).map_err(|e| format!("It could not be opened: {e}"))?;
    let mut zip = zip::ZipArchive::new(std::io::BufReader::new(file)).map_err(|e| format!("It could not be opened: {e}"))?;
    let mut parts: Vec<String> = zip.file_names().flatten().filter(|n| wanted(n)).map(|n| n.into_owned()).collect();
    parts.sort_by_key(|n| n.chars().filter(char::is_ascii_digit).collect::<String>().parse::<u32>().unwrap_or(0));
    let mut out = vec![];
    for (i, name) in parts.iter().enumerate() {
        let mut xml = String::new();
        zip.by_name(name).map_err(|e| e.to_string())?.take(LARGEST).read_to_string(&mut xml).map_err(|e| e.to_string())?;
        if name.starts_with("ppt/") { out.push(format!("--- Slide {}", i + 1)) }
        out.extend(text(&xml));
    }
    Ok(out)
}
fn text(xml: &str) -> Vec<String> {
    let (mut out, mut line, mut mark, mut cells, mut on) = (vec![], String::new(), String::new(), 0usize, false);
    let mut rest = xml;
    while let Some(at) = rest.find('<') {
        if on { line.push_str(&plain(&rest[..at])) }
        let Some(end) = rest[at..].find('>') else { break };
        let tag = &rest[at + 1..at + end];
        rest = &rest[at + end + 1..];
        let (closing, name) = tag.strip_prefix('/').map_or((false, tag), |t| (true, t));
        let name = name.split([' ', '/', '\n', '\r', '\t']).next().unwrap_or("");
        let value = |key: &str| tag.split_once(&format!("{key}=\"")).and_then(|t| t.1.split_once('"')).map(|t| t.0.to_string());
        let mut flush = |line: &mut String, mark: &mut String| { if !line.trim().is_empty() { out.push(format!("{mark}{}", line.trim())) } line.clear(); mark.clear(); };
        match (name, closing) {
            ("w:t" | "a:t", c) => on = !c && !tag.ends_with('/'),
            ("text:p" | "text:h", c) => {
                if !c && name == "text:h" { mark = "#".repeat(value("text:outline-level").and_then(|v| v.parse().ok()).unwrap_or(1)) + " " }
                on = !c && !tag.ends_with('/');
                if c { if cells > 0 { line.push(' ') } else { flush(&mut line, &mut mark) } }
            }
            ("w:pStyle", _) => if let Some(n) = value("w:val").filter(|v| v.starts_with("Heading") || v == "Title") { mark = if n == "Title" { "# ".into() } else { "#".repeat(n.trim_start_matches("Heading").parse().unwrap_or(1)) + " " } },
            ("w:numPr", false) if mark.is_empty() => mark = "- ".into(),
            ("w:tab" | "text:tab", _) if on || name == "w:tab" => line.push('\t'),
            ("w:br" | "a:br" | "text:line-break" | "text:s", _) => line.push(' '),
            ("w:p" | "a:p", true) => if cells > 0 { line.push(' ') } else { flush(&mut line, &mut mark) },
            ("w:tc" | "a:tc" | "table:table-cell", false) if !tag.ends_with('/') => cells += 1,
            ("w:tc" | "a:tc" | "table:table-cell", _) => { cells = cells.saturating_sub(1); line = line.trim_end().to_string() + " | " }
            ("w:tr" | "a:tr" | "table:table-row", true) => { line = line.trim_end_matches([' ', '|']).to_string(); mark.clear(); flush(&mut line, &mut mark) }
            _ => {}
        }
    }
    out
}
pub(crate) fn plain(s: &str) -> String {
    if !s.contains('&') { return s.into() }
    dive_types::re!(r"&#(x?)([0-9A-Fa-f]+);").replace_all(s, |m: &fancy_regex::Captures<'_, str>| u32::from_str_radix(&m[2], if m[1].is_empty() { 10 } else { 16 }).ok().and_then(char::from_u32).map_or(String::new(), String::from)).replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&apos;", "'").replace("&amp;", "&")
}

#[cfg(test)]
mod tests {
    #[test]
    fn dates_and_numbers() {
        assert_eq!((super::date(46_094.0), super::date(46_094.5), super::date(0.25)), ("2026-03-13".into(), "2026-03-13 12:00".into(), "06:00".into()));
        assert_eq!((super::number(0.1 + 0.2), super::number(3.0), super::number(1234.5)), ("0.3".into(), "3".into(), "1234.5".into()));
    }
}
