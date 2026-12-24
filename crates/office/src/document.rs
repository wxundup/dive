//! Makes a Word document from Markdown: headings, paragraphs, lists, tables, quotes, code, links and pictures, in the styles of Word, so that it can be edited like one written there.
use std::collections::BTreeMap;
use std::io::Write;
use std::path::Path;

use pulldown_cmark::{Alignment, Event, Options, Parser, Tag, TagEnd};
use zip::{ZipWriter, write::SimpleFileOptions};

use crate::escaped;

const HEAD: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#;
const SPACES: &str = r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:pic="http://schemas.openxmlformats.org/drawingml/2006/picture""#;
/// The width of the text on the page, in the units of pictures (914,400 to an inch) and of tables (1,440 to an inch).
const WIDE: u64 = 5_731_200;
const WIDE_TABLE: usize = 9026;
/// A little room after a list or some code.
const GAP: &str = r#"<w:p><w:pPr><w:spacing w:after="0" w:line="140" w:lineRule="exact"/></w:pPr></w:p>"#;

fn styles() -> String {
    let head = |n: u32, size: u32, before: u32| format!(r#"<w:style w:type="paragraph" w:styleId="Heading{n}"><w:name w:val="heading {n}"/><w:basedOn w:val="Normal"/><w:next w:val="Normal"/><w:uiPriority w:val="9"/><w:qFormat/><w:pPr><w:keepNext/><w:keepLines/><w:spacing w:before="{before}" w:after="80"/><w:outlineLvl w:val="{}"/></w:pPr><w:rPr><w:b/><w:color w:val="1F2A37"/><w:sz w:val="{size}"/></w:rPr></w:style>"#, n - 1);
    format!(r#"{HEAD}<w:styles {SPACES}><w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:ascii="Calibri" w:hAnsi="Calibri" w:eastAsia="Calibri" w:cs="Calibri"/><w:sz w:val="22"/><w:lang w:val="en-US"/></w:rPr></w:rPrDefault><w:pPrDefault><w:pPr><w:spacing w:after="140" w:line="276" w:lineRule="auto"/></w:pPr></w:pPrDefault></w:docDefaults><w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/><w:qFormat/></w:style><w:style w:type="paragraph" w:styleId="Title"><w:name w:val="Title"/><w:basedOn w:val="Normal"/><w:next w:val="Normal"/><w:qFormat/><w:pPr><w:spacing w:after="200"/></w:pPr><w:rPr><w:b/><w:color w:val="1F2A37"/><w:sz w:val="48"/></w:rPr></w:style>{}{}{}{}<w:style w:type="paragraph" w:styleId="ListParagraph"><w:name w:val="List Paragraph"/><w:basedOn w:val="Normal"/><w:qFormat/><w:pPr><w:spacing w:after="60"/></w:pPr></w:style><w:style w:type="paragraph" w:styleId="Quote"><w:name w:val="Quote"/><w:basedOn w:val="Normal"/><w:qFormat/><w:pPr><w:pBdr><w:left w:val="single" w:sz="18" w:space="10" w:color="B8C2CF"/></w:pBdr><w:ind w:left="280"/></w:pPr><w:rPr><w:color w:val="4B5563"/></w:rPr></w:style><w:style w:type="paragraph" w:styleId="Code"><w:name w:val="Code"/><w:basedOn w:val="Normal"/><w:pPr><w:shd w:val="clear" w:color="auto" w:fill="F3F5F8"/><w:spacing w:after="0" w:line="252" w:lineRule="auto"/></w:pPr><w:rPr><w:rFonts w:ascii="Consolas" w:hAnsi="Consolas" w:cs="Consolas"/><w:sz w:val="19"/></w:rPr></w:style><w:style w:type="character" w:styleId="Hyperlink"><w:name w:val="Hyperlink"/><w:rPr><w:color w:val="1F5FBF"/><w:u w:val="single"/></w:rPr></w:style></w:styles>"#, head(1, 34, 360), head(2, 28, 300), head(3, 24, 240), head(4, 22, 200))
}
/// One list of points and, for every numbered list, one that begins at its own number.
fn numbering(starts: &[u64]) -> String {
    let level = |i: usize, kind: &str, text: &str| format!(r#"<w:lvl w:ilvl="{i}"><w:start w:val="1"/><w:numFmt w:val="{kind}"/><w:lvlText w:val="{text}"/><w:lvlJc w:val="left"/><w:pPr><w:ind w:left="{}" w:hanging="360"/></w:pPr></w:lvl>"#, 500 + i * 400);
    let points: String = (0..6).map(|i| level(i, "bullet", ["•", "◦", "▪"][i % 3])).collect();
    let numbers: String = (0..6).map(|i| level(i, ["decimal", "lowerLetter", "lowerRoman"][i % 3], &format!("%{}.", i + 1))).collect();
    let own: String = starts.iter().enumerate().map(|(i, s)| format!(r#"<w:num w:numId="{}"><w:abstractNumId w:val="1"/>{}</w:num>"#, i + 2, (0..6).map(|l| format!(r#"<w:lvlOverride w:ilvl="{l}"><w:startOverride w:val="{s}"/></w:lvlOverride>"#)).collect::<String>())).collect();
    format!(r#"{HEAD}<w:numbering {SPACES}><w:abstractNum w:abstractNumId="0"><w:multiLevelType w:val="hybridMultilevel"/>{points}</w:abstractNum><w:abstractNum w:abstractNumId="1"><w:multiLevelType w:val="multilevel"/>{numbers}</w:abstractNum><w:num w:numId="1"><w:abstractNumId w:val="0"/></w:num>{own}</w:numbering>"#)
}

#[derive(Default)]
struct Paper {
    body: String,
    /// the runs of the paragraph that is being written
    runs: String,
    bold: u32, italic: u32, struck: u32, code: bool,
    /// where the open link leads, and where its runs begin
    link: Option<(String, usize)>,
    links: Vec<String>,
    quote: u32,
    /// open lists: which numbering
    lists: Vec<usize>,
    /// the next paragraph begins a point
    point: bool,
    starts: Vec<u64>,
    head: Option<u32>,
    first: bool,
    pictures: Vec<(String, Vec<u8>)>,
    missing: Vec<String>,
}
impl Paper {
    fn run(&mut self, text: &str) {
        if text.is_empty() { return }
        let mut how = String::new();
        if self.link.is_some() { how += r#"<w:rStyle w:val="Hyperlink"/>"# }
        if self.code { how += r#"<w:rFonts w:ascii="Consolas" w:hAnsi="Consolas" w:cs="Consolas"/>"# }
        if self.bold > 0 { how += "<w:b/>" }
        if self.italic > 0 { how += "<w:i/>" }
        if self.struck > 0 { how += "<w:strike/>" }
        if self.code { how += r#"<w:sz w:val="20"/>"# }
        self.runs += &format!(r#"<w:r>{}<w:t xml:space="preserve">{}</w:t></w:r>"#, if how.is_empty() { String::new() } else { format!("<w:rPr>{how}</w:rPr>") }, escaped(text));
    }
    /// Ends the paragraph. more: what else it is.
    fn paragraph(&mut self, style: &str, more: &str) {
        let runs = std::mem::take(&mut self.runs);
        if runs.is_empty() { return }
        self.body += &format!(r#"<w:p><w:pPr>{}{more}</w:pPr>{runs}</w:p>"#, if style.is_empty() { String::new() } else { format!(r#"<w:pStyle w:val="{style}"/>"#) });
    }
    fn block(&mut self) {
        if let Some(n) = self.lists.last().copied() {
            let level = (self.lists.len() - 1).min(5);
            let more = if std::mem::take(&mut self.point) { format!(r#"<w:numPr><w:ilvl w:val="{level}"/><w:numId w:val="{n}"/></w:numPr>"#) } else { format!(r#"<w:ind w:left="{}"/>"#, 500 + level * 400) };
            self.paragraph("ListParagraph", &more);
        } else { self.paragraph(if self.quote > 0 { "Quote" } else { "" }, "") }
    }
    fn picture(&mut self, file: &Path, about: &str) {
        let end = file.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
        let good = matches!(end.as_str(), "png" | "jpg" | "jpeg").then(|| std::fs::read(file).ok()).flatten();
        let Some((bytes, size)) = good.and_then(|b| { let s = image::ImageReader::new(std::io::Cursor::new(&b)).with_guessed_format().ok()?.into_dimensions().ok()?; Some((b, s)) }) else { self.missing.push(file.display().to_string()); return };
        let n = self.pictures.len() + 1;
        self.pictures.push((format!("picture{n}.{end}"), bytes));
        let (w, h) = (u64::from(size.0.max(1)) * 9525, u64::from(size.1.max(1)) * 9525);
        let part = (WIDE as f64 / w as f64).min(7_000_000.0 / h as f64).min(1.0);
        let (w, h) = ((w as f64 * part) as u64, (h as f64 * part) as u64);
        self.runs += &format!(r#"<w:r><w:drawing><wp:inline distT="0" distB="0" distL="0" distR="0"><wp:extent cx="{w}" cy="{h}"/><wp:docPr id="{n}" name="Picture {n}" descr="{0}"/><a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/picture"><pic:pic><pic:nvPicPr><pic:cNvPr id="{n}" name="Picture {n}" descr="{0}"/><pic:cNvPicPr/></pic:nvPicPr><pic:blipFill><a:blip r:embed="pic{n}"/><a:stretch><a:fillRect/></a:stretch></pic:blipFill><pic:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="{w}" cy="{h}"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></pic:spPr></pic:pic></a:graphicData></a:graphic></wp:inline></w:drawing></w:r>"#, escaped(about));
    }
}

/// Makes the file. picture: turns the address of a picture in the text into a file that may go in.
pub fn document(path: &Path, markdown: &str, picture: &dyn Fn(&str) -> Option<std::path::PathBuf>) -> Result<String, String> {
    let mut p = Paper { first: true, ..Paper::default() };
    let mut table: Option<(Vec<Alignment>, Vec<Vec<String>>)> = None;
    let mut alt: Option<(String, String)> = None;
    let mut fence = false;
    for e in Parser::new_ext(markdown, Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS) {
        match e {
            Event::Text(t) => match &mut alt {
                Some(a) => a.1.push_str(&t),
                None if fence => for line in t.trim_end_matches('\n').split('\n') { p.run(if line.is_empty() { " " } else { line }); p.paragraph("Code", "") },
                None => p.run(&t),
            },
            Event::Code(t) => { p.code = true; p.run(&t); p.code = false }
            Event::SoftBreak => p.run(" "),
            Event::HardBreak => p.runs += "<w:r><w:br/></w:r>",
            Event::Html(t) | Event::InlineHtml(t) => if dive_types::re!(r"(?i)^\s*<br\s*/?>\s*$").is_match(&*t).unwrap_or(false) { p.runs += "<w:r><w:br/></w:r>" },
            Event::TaskListMarker(done) => p.run(if done { "☑ " } else { "☐ " }),
            Event::Rule => p.body += r#"<w:p><w:pPr><w:pBdr><w:bottom w:val="single" w:sz="6" w:space="1" w:color="C9D1DB"/></w:pBdr></w:pPr></w:p>"#,
            Event::Start(tag) => match tag {
                Tag::Strong => p.bold += 1,
                Tag::Emphasis => p.italic += 1,
                Tag::Strikethrough => p.struck += 1,
                Tag::Link { dest_url, .. } => p.link = Some((dest_url.to_string(), p.runs.len())),
                Tag::Image { dest_url, .. } => alt = Some((dest_url.to_string(), String::new())),
                Tag::Heading { level, .. } => p.head = Some(level as u32),
                Tag::BlockQuote(_) => p.quote += 1,
                Tag::CodeBlock(_) => { p.block(); fence = true }
                Tag::List(first) => {
                    p.block();
                    let n = first.map_or(1, |s| { p.starts.push(s); p.starts.len() + 1 });
                    p.lists.push(n);
                }
                Tag::Item => p.point = true,
                Tag::Table(a) => table = Some((a, vec![])),
                Tag::TableHead | Tag::TableRow => if let Some(t) = &mut table { t.1.push(vec![]) },
                Tag::TableCell if table.as_ref().is_some_and(|t| t.1.len() == 1) => p.bold += 1,
                _ => {}
            },
            Event::End(tag) => match tag {
                TagEnd::Strong => p.bold -= 1,
                TagEnd::Emphasis => p.italic -= 1,
                TagEnd::Strikethrough => p.struck -= 1,
                TagEnd::Link => if let Some((to, at)) = p.link.take() {
                    let own = p.runs.split_off(at.min(p.runs.len()));
                    if dive_types::re!(r"(?i)^(?:https?|mailto|tel):").is_match(to.as_str()).unwrap_or(false) {
                        p.links.push(to);
                        p.runs += &format!(r#"<w:hyperlink r:id="link{}">{own}</w:hyperlink>"#, p.links.len());
                    } else { p.runs += &own }
                },
                TagEnd::Image => if let Some((from, about)) = alt.take() { match picture(&from) { Some(f) => p.picture(&f, &about), None => p.missing.push(from) } },
                TagEnd::Heading(_) => {
                    let n = p.head.take().unwrap_or(1);
                    let title = std::mem::take(&mut p.first) && n == 1;
                    p.paragraph(&if title { "Title".to_string() } else { format!("Heading{}", n.min(4)) }, "");
                }
                TagEnd::BlockQuote(_) => { p.block(); p.quote -= 1 }
                TagEnd::CodeBlock => { fence = false; p.body += GAP }
                TagEnd::List(_) => { p.lists.pop(); if p.lists.is_empty() { p.body += GAP } }
                TagEnd::Item => { p.block(); p.point = false }
                TagEnd::Paragraph => { p.block(); p.first = false }
                TagEnd::TableCell => if let Some(t) = &mut table { if t.1.len() == 1 { p.bold -= 1 } let runs = std::mem::take(&mut p.runs); if let Some(r) = t.1.last_mut() { r.push(runs) } },
                TagEnd::Table => if let Some((align, rows)) = table.take() { p.body += &grid(&align, &rows) },
                _ => {}
            },
            _ => {}
        }
    }
    p.block();
    if p.body.is_empty() { return Err("There is no text in it".into()) }

    let page = r#"<w:sectPr><w:pgSz w:w="11906" w:h="16838"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440" w:header="708" w:footer="708" w:gutter="0"/></w:sectPr>"#;
    let links: String = p.links.iter().enumerate().map(|(i, l)| format!(r#"<Relationship Id="link{}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink" Target="{}" TargetMode="External"/>"#, i + 1, escaped(l))).collect();
    let pictures: String = p.pictures.iter().enumerate().map(|(i, f)| format!(r#"<Relationship Id="pic{}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/image" Target="media/{}"/>"#, i + 1, f.0)).collect();
    let parts: BTreeMap<&str, String> = BTreeMap::from([
        ("[Content_Types].xml", format!(r#"{HEAD}<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Default Extension="png" ContentType="image/png"/><Default Extension="jpg" ContentType="image/jpeg"/><Default Extension="jpeg" ContentType="image/jpeg"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/><Override PartName="/word/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml"/><Override PartName="/word/numbering.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.numbering+xml"/></Types>"#)),
        ("_rels/.rels", format!(r#"{HEAD}<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#)),
        ("word/_rels/document.xml.rels", format!(r#"{HEAD}<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="styles" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/><Relationship Id="numbers" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/numbering" Target="numbering.xml"/>{links}{pictures}</Relationships>"#)),
        ("word/document.xml", format!("{HEAD}<w:document {SPACES}><w:body>{}{page}</w:body></w:document>", p.body)),
        ("word/numbering.xml", numbering(&p.starts)),
        ("word/styles.xml", styles()),
    ]);
    if let Some(d) = path.parent() { std::fs::create_dir_all(d).map_err(|e| e.to_string())? }
    let save = || -> Result<(), Box<dyn std::error::Error>> {
        let mut zip = ZipWriter::new(std::fs::File::create(path)?);
        for (name, text) in &parts { zip.start_file(*name, SimpleFileOptions::default())?; zip.write_all(text.as_bytes())? }
        for (name, bytes) in &p.pictures { zip.start_file(format!("word/media/{name}"), SimpleFileOptions::default())?; zip.write_all(bytes)? }
        zip.finish()?;
        Ok(())
    };
    save().map_err(|e| format!("It could not be saved: {e}"))?;
    let missing = if p.missing.is_empty() { String::new() } else { format!("\nThese pictures are not in it. Only png and jpg files from the folder of this task can go in: {}", p.missing.join(", ")) };
    Ok(format!("Saved {}, {} words, {} pictures.{missing}", path.display(), markdown.split_whitespace().count(), p.pictures.len()))
}
fn grid(align: &[Alignment], rows: &[Vec<String>]) -> String {
    let cols = rows.iter().map(Vec::len).max().unwrap_or(1).max(1);
    // as wide as what stands in them
    let long = |c: usize| rows.iter().filter_map(|r| r.get(c)).map(|x| dive_types::re!("<[^>]*>").replace_all(x, "").chars().count()).max().unwrap_or(1).clamp(6, 40);
    let all: usize = (0..cols).map(long).sum();
    let wide: Vec<usize> = (0..cols).map(|c| WIDE_TABLE * long(c) / all).collect();
    let line = |side: &str, color: &str| format!(r#"<w:{side} w:val="single" w:sz="4" w:space="0" w:color="{color}"/>"#);
    let mut out = format!(r#"<w:tbl><w:tblPr><w:tblW w:w="{WIDE_TABLE}" w:type="dxa"/><w:tblBorders>{}{}{}</w:tblBorders><w:tblLayout w:type="fixed"/><w:tblCellMar><w:top w:w="60" w:type="dxa"/><w:left w:w="100" w:type="dxa"/><w:bottom w:w="60" w:type="dxa"/><w:right w:w="100" w:type="dxa"/></w:tblCellMar></w:tblPr><w:tblGrid>{}</w:tblGrid>"#, line("top", "8A96A6"), line("bottom", "8A96A6"), line("insideH", "D5DBE3"), wide.iter().map(|w| format!(r#"<w:gridCol w:w="{w}"/>"#)).collect::<String>());
    for (i, r) in rows.iter().enumerate() {
        out += if i == 0 { r#"<w:tr><w:trPr><w:cantSplit/><w:tblHeader/></w:trPr>"# } else { "<w:tr><w:trPr><w:cantSplit/></w:trPr>" };
        for c in 0..cols {
            let side = match align.get(c) { Some(Alignment::Right) => r#"<w:jc w:val="right"/>"#, Some(Alignment::Center) => r#"<w:jc w:val="center"/>"#, _ => "" };
            out += &format!(r#"<w:tc><w:tcPr><w:tcW w:w="{}" w:type="dxa"/>{}</w:tcPr><w:p><w:pPr><w:spacing w:after="0"/>{side}</w:pPr>{}</w:p></w:tc>"#, wide[c], if i == 0 { r#"<w:shd w:val="clear" w:color="auto" w:fill="E8EDF3"/>"# } else { "" }, r.get(c).map_or("", |x| x));
        }
        out += "</w:tr>";
    }
    out + r#"</w:tbl><w:p><w:pPr><w:spacing w:after="60"/></w:pPr></w:p>"#
}
