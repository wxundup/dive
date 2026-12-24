//! Makes an Excel file from rows as a model writes them. The formulas are worked out here, so that every program shows their results at once and the model can check them.
use std::path::Path;

use dive_types::Value;
use ironcalc_base::{Model, cell::CellValue};
use rust_xlsxwriter::{Chart, ChartFont, ChartLine, ChartLegendPosition, ChartType, Color, Format, FormatAlign, FormatBorder, Formula, Workbook, Worksheet};

use crate::{cell, column, read::read};

/// What stands in a cell, and how it is shown when nobody said how.
pub(crate) enum Cell { None, Number(f64, Option<String>), Text(String), Bool(bool), Formula(String) }

/// "2026-03-14" and "2026-03-14 09:30" as Excel counts days.
fn date(s: &str) -> Option<(f64, &'static str)> {
    let m = dive_types::re!(r"^(\d{4})-(\d\d)-(\d\d)(?:[ T](\d\d):(\d\d)(?::\d\d)?)?$").captures(s).ok()??;
    let n = |i: usize| m.get(i).and_then(|x| x.as_str().parse::<i64>().ok());
    let (y, mo, d) = (n(1)?, n(2)?, n(3)?);
    if !(1..=12).contains(&mo) || !(1..=31).contains(&d) || y < 1901 { return None }
    let y2 = if mo <= 2 { y - 1 } else { y };
    let (era, yoe) = (y2.div_euclid(400), y2.rem_euclid(400));
    let doy = (153 * (if mo > 2 { mo - 3 } else { mo + 9 }) + 2) / 5 + d - 1;
    let days = era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468 + 25_569;
    Some(match (n(4), n(5)) { (Some(h), Some(mi)) => (days as f64 + (h * 60 + mi) as f64 / 1440.0, "yyyy-mm-dd hh:mm"), _ => (days as f64, "yyyy-mm-dd") })
}
pub(crate) fn understood(v: &Value) -> Cell {
    match v {
        Value::Null => Cell::None,
        Value::Bool(b) => Cell::Bool(*b),
        Value::Number(n) => Cell::Number(n.as_f64().unwrap_or(0.0), None),
        Value::String(s) => {
            let t = s.trim();
            if t.is_empty() { return Cell::None }
            if t.len() > 1 && t.starts_with('=') { return Cell::Formula(t.into()) }
            if let Some((d, how)) = date(t) { return Cell::Number(d, Some(how.into())) }
            // "$1,200.50", "12 %" and "-1,234" are numbers. "007" and "+44 20" are not
            if let Ok(Some(m)) = dive_types::re!(r"^(-)?([$€£])?((?:[1-9]\d{0,2}(?:,\d{3})+|0|[1-9]\d*)(?:\.(\d+))?)(\s?%)?$").captures(t)
                && let Ok(n) = m[3].replace(',', "").parse::<f64>()
            {
                let zeros = m.get(4).map_or(String::new(), |d| format!(".{}", "0".repeat(d.as_str().len())));
                let sign = if m.get(1).is_some() { -1.0 } else { 1.0 };
                if m.get(5).is_some() { return Cell::Number(sign * n / 100.0, Some(format!("0{zeros}%"))) }
                if let Some(c) = m.get(2) { return Cell::Number(sign * n, Some(format!("[${}]#,##0{zeros}", c.as_str()))) }
                if m[3].contains(',') { return Cell::Number(sign * n, Some(format!("#,##0{zeros}"))) }
            }
            Cell::Text(s.clone())
        }
        v => Cell::Text(v.to_string()),
    }
}
/// Letters in the widest column. What is longer goes on in the next line.
const WIDEST: usize = 40;
/// The name Excel allows for a sheet.
fn name(s: &str, n: usize) -> String {
    let s: String = s.chars().filter(|c| !"[]:*?/\\".contains(*c)).take(31).collect();
    if s.trim().is_empty() { format!("Sheet{}", n + 1) } else { s.trim().trim_matches('\'').to_string() }
}
/// "B2:B9" or "Costs!B2:B9" as sheet, first and last cell.
fn range(s: &str, own: &str) -> Option<(String, u32, u16, u32, u16)> {
    let (sheet, cells) = s.rsplit_once('!').map_or((own.to_string(), s), |(a, b)| (a.trim_matches('\'').to_string(), b));
    let (a, b) = cells.split_once(':').unwrap_or((cells, cells));
    let ((r1, c1), (r2, c2)) = (cell(a)?, cell(b)?);
    Some((sheet, r1.min(r2), c1.min(c2), r1.max(r2), c1.max(c2)))
}

/// Makes the file and says what is in it, with the results of the formulas. all: [{"name", "rows", "header", "formats", "widths", "chart"}]
pub fn sheet(path: &Path, all: &Value) -> Result<String, String> {
    let all: Vec<&Value> = all.as_array().map(|a| a.iter().collect()).filter(|a: &Vec<_>| !a.is_empty()).ok_or("sheets is a list with at least one sheet: {\"name\": ..., \"rows\": [[...]]}")?;
    let names: Vec<String> = all.iter().enumerate().map(|(i, s)| name(s["name"].as_str().unwrap_or(""), i)).collect();
    if let Some(n) = names.iter().enumerate().find(|(i, n)| names[..*i].iter().any(|o| o.eq_ignore_ascii_case(n))) { return Err(format!("Two sheets are called “{}”", n.1)) }
    let cells: Vec<Vec<Vec<Cell>>> = all.iter().map(|s| s["rows"].as_array().into_iter().flatten().map(|r| r.as_array().map(|r| r.iter().map(understood).collect()).unwrap_or_else(|| vec![understood(r)])).collect()).collect();
    let count: usize = cells.iter().flatten().map(Vec::len).sum();
    if count == 0 { return Err("There are no rows in it".into()) }
    if count > 200_000 { return Err("That is too much for one file made here. Write a .csv instead".into()) }

    // worked out
    let mut model = Model::new_empty("book", "en", "UTC", "en")?;
    for (i, n) in names.iter().enumerate() { if i == 0 { model.rename_sheet_by_index(0, n)? } else { model.add_sheet(n)? } }
    for (s, rows) in cells.iter().enumerate() {
        for (r, row) in rows.iter().enumerate() {
            for (c, v) in row.iter().enumerate() {
                let (s, r, c) = (s as u32, r as i32 + 1, c as i32 + 1);
                match v {
                    Cell::None => Ok(()),
                    Cell::Number(n, _) => model.update_cell_with_number(s, r, c, *n),
                    Cell::Text(t) => model.update_cell_with_text(s, r, c, t),
                    Cell::Bool(b) => model.update_cell_with_bool(s, r, c, *b),
                    Cell::Formula(f) => model.set_user_input(s, r, c, f.clone()),
                }.map_err(|e| format!("{}{r} in “{}”: {e}", column(c as usize - 1), names[s as usize]))?;
            }
        }
    }
    model.evaluate();

    // written
    let mut book = Workbook::new();
    let mut wrong: Vec<String> = vec![];
    for (i, rows) in cells.iter().enumerate() {
        let w = book.add_worksheet();
        w.set_name(&names[i]).map_err(|e| e.to_string())?;
        write(w, all[i], rows, &names, i, &model, &mut wrong).map_err(|e| format!("“{}”: {e}", names[i]))?;
    }
    if let Some(p) = path.parent() { std::fs::create_dir_all(p).map_err(|e| e.to_string())? }
    book.save(path).map_err(|e| format!("It could not be saved: {e}"))?;
    let charts: Vec<String> = all.iter().zip(&names).flat_map(|(s, n)| charts(s).into_iter().map(move |c| format!("{} “{}” in “{n}”", c["kind"].as_str().unwrap_or("column"), c["title"].as_str().unwrap_or("without a title")))).collect();
    let charts = if charts.is_empty() { String::new() } else { format!("\nCharts in it: {}", charts.join("; ")) };
    let wrong = if wrong.is_empty() { String::new() } else { format!("\nLook at these cells: {}", wrong.into_iter().take(20).collect::<Vec<_>>().join("; ")) };
    Ok(format!("Saved {}. This is in it, with the results of the formulas:\n{}{charts}{wrong}", path.display(), read(&path.to_string_lossy(), "", 1)?))
}

fn charts(how: &Value) -> Vec<Value> {
    match &how["chart"] { Value::Array(a) => a.clone(), c if c.is_object() => vec![c.clone()], _ => vec![] }
}
fn write(w: &mut Worksheet, how: &Value, rows: &[Vec<Cell>], names: &[String], here: usize, model: &Model, wrong: &mut Vec<String>) -> Result<(), String> {
    let e = |e: rust_xlsxwriter::XlsxError| e.to_string();
    let result = |r: usize, c: usize| model.get_cell_value_by_index(here as u32, r as i32 + 1, c as i32 + 1).unwrap_or(CellValue::None);
    let wide = rows.iter().map(Vec::len).max().unwrap_or(0);
    // which row names the columns: the one they say, or the first whose cells are all words
    let head = match how["header"].as_u64() {
        Some(0) => None,
        Some(n) => Some(n as usize - 1),
        None => rows.iter().take(6).position(|r| r.len() > 1 && r.iter().filter(|c| matches!(c, Cell::Text(_))).count() * 2 > r.len() && !r.iter().any(|c| matches!(c, Cell::Formula(_)))),
    }.filter(|h| *h < rows.len());
    let below = head.map_or(0, |h| h + 1);
    let filled = |r: usize| rows[r].iter().filter(|c| !matches!(c, Cell::None)).count();
    // another table further down has names for its columns too
    let heads: Vec<usize> = (0..rows.len()).filter(|r| Some(*r) == head || head.is_some_and(|h| *r > h + 1) && filled(r - 1) == 0 && filled(*r) > 1 && rows[*r].iter().all(|c| matches!(c, Cell::Text(_) | Cell::None)) && rows.get(r + 1).is_some_and(|n| n.iter().any(|c| matches!(c, Cell::Number(..) | Cell::Formula(_))))).collect();
    // one long line of its own runs on to the right and says nothing about the width of its column
    let alone = |r: usize| filled(r) == 1 && wide > 1;
    // the last row, and others that add up
    let total = |r: usize| r >= below && rows[r].iter().find_map(|c| match c { Cell::Text(t) => Some(t), _ => None }).is_some_and(|t| dive_types::re!(r"(?i)^\W*(?:(?:grand |sub ?)?totals?|sum|average|mean|balance|net|profit)\b").is_match(t).unwrap_or(false)) && rows[r].iter().any(|c| matches!(c, Cell::Formula(_) | Cell::Number(..)));
    // how a number is shown when nobody said how, and how those of a column are, all alike
    let year = |n: f64| (1800.0..2200.0).contains(&n);
    let whole = |n: f64| (n - n.round()).abs() < 1e-9;
    let alike = |all: &[f64]| -> Option<String> {
        if all.is_empty() || all.iter().all(|n| whole(*n) && year(*n)) { None } else if all.iter().all(|n| whole(*n)) { all.iter().any(|n| n.abs() >= 1000.0).then(|| "#,##0".into()) } else if all.iter().all(|n| n.abs() < 1.0) { Some("0.000".into()) } else { Some("#,##0.00".into()) }
    };
    let numbers = |c: usize| (below..rows.len()).filter_map(|r| match (rows[r].get(c), result(r, c)) { (Some(Cell::Number(n, _)), _) => Some(*n), (Some(Cell::Formula(_)), CellValue::Number(n)) => Some(n), _ => None }).collect::<Vec<f64>>();
    let told = |c: usize| how["formats"].get(column(c)).or_else(|| how["formats"].get(c)).and_then(Value::as_str).map(String::from);
    let given: Vec<Option<String>> = (0..wide).map(|c| told(c).or_else(|| {
        let own: Vec<&Option<String>> = rows.iter().skip(below).filter_map(|r| match r.get(c) { Some(Cell::Number(_, f)) => Some(f), _ => None }).collect();
        match own.first() { Some(Some(f)) if own.iter().all(|o| o.as_ref() == Some(f)) => Some(f.clone()), _ if own.iter().all(|o| o.is_none()) => alike(&numbers(c)), _ => None }
    })).collect();
    // a column of different things: each number by itself
    let mixed: Vec<bool> = (0..wide).map(|c| given[c].is_none() && rows.iter().skip(below).any(|r| matches!(r.get(c), Some(Cell::Number(_, Some(_)))))).collect();
    let day = |c: usize| given[c].as_ref().is_some_and(|f| f.starts_with("yyyy"));
    let right: Vec<bool> = (0..wide).map(|c| !day(c)).zip((0..wide).map(|c| { let n = numbers(c).len(); n > 0 && n * 2 > rows.iter().skip(below).filter(|r| !matches!(r.get(c), None | Some(Cell::None))).count() })).map(|x| x.0 && x.1).collect();
    let long = |r: usize| !alone(r) && rows[r].iter().any(|c| matches!(c, Cell::Text(t) if t.chars().count() > WIDEST));
    for (r, row) in rows.iter().enumerate() {
        let mut look = Format::new();
        if heads.contains(&r) { look = look.set_bold().set_background_color(Color::RGB(0xE8_EDF3)).set_border_bottom(FormatBorder::Thin).set_text_wrap().set_align(FormatAlign::VerticalCenter) }
        else if head.is_some_and(|h| r < h) { look = if r == 0 { look.set_bold().set_font_size(14) } else { look.set_font_color(Color::RGB(0x55_5F6B)) } }
        else if total(r) { look = look.set_bold().set_border_top(FormatBorder::Thin) }
        for (c, v) in row.iter().enumerate() {
            let (y, x) = (r as u32, c as u16);
            let mut look = look.clone();
            let numbers = if Some(r) == head { right[c] } else { matches!(rows.get(r + 1).and_then(|n| n.get(c)), Some(Cell::Number(..) | Cell::Formula(_))) };
            if heads.contains(&r) && numbers { look = look.set_align(FormatAlign::Right) }
            // words right after a column of numbers keep a little distance from them
            else if c > 0 && right[c - 1] && !right[c] && !alone(r) { look = look.set_align(FormatAlign::Left).set_indent(1) }
            if day(c) && matches!(v, Cell::Number(..) | Cell::Formula(_)) { look = look.set_align(FormatAlign::Left) }
            if long(r) && !heads.contains(&r) { look = look.set_align(FormatAlign::Top) }
            let own = match v { Cell::Number(_, Some(f)) => told(c).or(Some(f.clone())), Cell::Number(n, None) if mixed[c] => alike(&[*n]), Cell::Formula(_) if mixed[c] => match result(r, c) { CellValue::Number(n) => alike(&[n]), _ => None }, _ => given[c].clone() };
            let shown = |look: &Format| match &own { Some(f) if r >= below || head.is_none() => look.clone().set_num_format(f), _ => look.clone() };
            match v {
                Cell::None => { if heads.contains(&r) || total(r) { w.write_blank(y, x, &look).map_err(e)?; } }
                Cell::Number(n, _) => { w.write_number_with_format(y, x, *n, &shown(&look)).map_err(e)?; }
                Cell::Text(t) => { w.write_string_with_format(y, x, t, &if t.contains('\n') || t.chars().count() > WIDEST && !alone(r) { look.clone().set_text_wrap() } else { look.clone() }).map_err(e)?; }
                Cell::Bool(b) => { w.write_boolean_with_format(y, x, *b, &look).map_err(e)?; }
                Cell::Formula(f) => {
                    let mut out = Formula::new(f.as_str());
                    match result(r, c) {
                        CellValue::Number(n) => out = out.set_result(n.to_string()),
                        CellValue::Boolean(b) => out = out.set_result(if b { "TRUE" } else { "FALSE" }),
                        CellValue::String(s) => {
                            // what is not known here may still work in Excel, which works everything out again when it opens the file
                            if s.starts_with('#') { wrong.push(format!("{}{} in “{}” gives {s} ({f})", column(c), r + 1, names[here])) }
                            out = out.set_result(s);
                        }
                        CellValue::None => {}
                    }
                    w.write_formula_with_format(y, x, out, &shown(&look)).map_err(e)?;
                }
            }
        }
    }
    w.autofit();
    for c in 0..wide {
        let set = how["widths"].get(column(c)).or_else(|| how["widths"].get(c)).and_then(Value::as_f64);
        // autofit does not see the results of formulas
        let need = (0..rows.len()).filter(|r| head.is_none_or(|h| *r >= h)).filter(|r| !alone(*r)).filter_map(|r| match rows[r].get(c)? {
            // the names of columns go over two lines rather than make a column of short things wide
            Cell::Text(t) if heads.contains(&r) => Some(t.split_whitespace().map(|w| w.chars().count()).max().unwrap_or(0).max(t.chars().count().div_ceil(2) + 1).max(t.chars().count().min(14))),
            Cell::Text(t) => Some(t.chars().count().min(WIDEST) + usize::from(c > 0 && right[c - 1])), Cell::None => None, _ => Some(match result(r, c) { CellValue::Number(n) => format!("{n:.2}").len() + 2, CellValue::String(s) => s.chars().count().min(WIDEST), _ => 6 }) }).max().unwrap_or(6);
        w.set_column_width(c as u16, set.unwrap_or((need as f64 + 2.0).clamp(8.0, 50.0)).clamp(2.0, 200.0)).map_err(e)?;
    }
    if let Some(h) = head {
        w.set_freeze_panes(h as u32 + 1, 0).map_err(e)?;
        let last = (below..rows.len()).take_while(|r| !total(*r) && !rows[*r].is_empty()).last();
        if let Some(last) = last.filter(|l| *l > below + 3) { w.autofilter(h as u32, 0, last as u32, rows[h].len().max(1) as u16 - 1).map_err(e)?; }
    }
    w.set_print_fit_to_pages(1, 0);
    if !how["chart"].is_null() || wide > 7 { w.set_landscape(); }
    for (i, c) in charts(how).iter().enumerate() {
        let kind = match c["kind"].as_str().unwrap_or("column") { "bar" => ChartType::Bar, "line" => ChartType::Line, "pie" => ChartType::Pie, "area" => ChartType::Area, "scatter" => ChartType::Scatter, "stacked" => ChartType::ColumnStacked, _ => ChartType::Column };
        let mut chart = Chart::new(kind);
        let values: Vec<&str> = c["values"].as_array().map_or_else(|| c["values"].as_str().into_iter().collect(), |a| a.iter().filter_map(Value::as_str).collect());
        if values.is_empty() { return Err("A chart needs values, such as \"B2:B9\"".into()) }
        for v in &values {
            let (s, r1, c1, r2, c2) = range(v, &names[here]).ok_or_else(|| format!("{v} is no range of cells"))?;
            if !names.contains(&s) { return Err(format!("There is no sheet “{s}” for the chart")) }
            let line = chart.add_series().set_values((s.as_str(), r1, c1, r2, c2));
            if let Some((s, r1, c1, r2, c2)) = c["names"].as_str().and_then(|n| range(n, &names[here])) { line.set_categories((s.as_str(), r1, c1, r2, c2)); }
            if r1 > 0 && (values.len() > 1 || c["title"].is_null()) { line.set_name((s.as_str(), r1 - 1, c1)); }
        }
        if let Some(t) = c["title"].as_str() { chart.title().set_name(t); }
        if values.len() < 2 && kind != ChartType::Pie { chart.legend().set_hidden(); } else { chart.legend().set_position(ChartLegendPosition::Bottom); }
        for (key, axis) in [("x", true), ("y", false)] { if let Some(t) = c[key].as_str() { if axis { chart.x_axis().set_name(t); } else { chart.y_axis().set_name(t); } } }
        chart.title().set_font(ChartFont::new().set_size(13).set_bold());
        if kind != ChartType::Pie {
            chart.y_axis().set_major_gridlines_line(ChartLine::new().set_color(Color::RGB(0xE1_E5EA)));
        }
        chart.set_width(620).set_height(360);
        w.insert_chart(1 + i as u32 * 19, wide as u16 + 1, &chart).map_err(e)?;
    }
    Ok(())
}
