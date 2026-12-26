//! Words that Dive writes on the screen, and how they look. script lays them out, and one has the dot write them.
use std::sync::Arc;


use crate::sketch::Area;
use crate::surface::{self, BOLD, Color, Face, REGULAR, Result, SEMIBOLD, Tools};

/// How large the letters are when nobody asks for another size, in points.
pub const SIZE: f64 = 20.0;
pub const SMALLEST: f64 = 10.0;
pub const LARGEST: f64 = 200.0;
/// The dark and the light of the film: #0b2630 and white.
pub const INK: Color = Color(0x0b, 0x26, 0x30, 255);
pub const WHITE: Color = Color(0xff, 0xff, 0xff, 255);

/// How words look. What is None is chosen so that they can be read where they stand.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Style {
    /// in points, 20 without one
    pub size: Option<f64>,
    /// a name or #rrggbb
    pub color: Option<String>,
    /// behind the words: a color, or "none"
    pub paper: Option<String>,
    /// "handwriting", "serif", "typewriter", the name of a font on this PC or of one that was added, or "each": every line in the font that it names
    pub font: Option<String>,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    /// the size is a wish: a little smaller will do where there is no room for it
    pub fits: bool,
}
impl Style {
    pub fn points(&self) -> f64 {
        self.size.unwrap_or(SIZE).clamp(SMALLEST, LARGEST)
    }
}
/// Where words go.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Place {
    /// free room near the middle of the screen they work on, or near this place
    #[default]
    Free,
    Near(Area),
    /// below the picture that it goes with
    Under,
    /// once all pictures of an answer were seen, in the place of the last one
    After,
    /// "top left", "right", "middle" and so on, on the screen they are on or would be on
    Side(String),
    /// their top left corner
    At(f64, f64),
    /// that far from where they are, in parts of the screen
    By(f64, f64),
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Note {
    pub id: u64,
    /// a line that begins with "- " is part of a list and can be ticked
    pub text: String,
    /// the lines that are done, counted from 0
    pub ticks: Vec<usize>,
    pub style: Style,
    pub place: Place,
}

/// What to write or take away.
#[derive(Clone, Debug)]
pub enum Do {
    /// writes it, or changes the one with this number
    Write(Note),
    Off(u64),
    Clear,
}

/// Font names behind the words people use for them, the first one that the computer has: those of Windows, then those of a Mac.
fn family(name: &str) -> Vec<&str> {
    match name.trim().to_lowercase().as_str() {
        "handwriting" | "handwritten" | "hand" | "cursive" | "script" => vec!["Ink Free", "Segoe Print", "Segoe Script", "Bradley Hand", "Noteworthy"],
        "serif" | "book" | "newspaper" | "times" => vec!["Georgia", "Times New Roman"],
        "typewriter" | "monospace" | "mono" | "code" => vec!["Cascadia Mono", "Consolas", "Menlo", "Courier New"],
        "comic" | "comic sans" | "comic sans ms" => vec!["Comic Sans MS"],
        _ => vec![name.trim()],
    }
}
/// Whether there is a font of that name.
pub fn has_font(name: &str) -> bool {
    let known = || -> Result<bool> { let t = surface::tools()?; for n in family(name) { if t.font(n, 20.0, REGULAR, false)?.is_some() { return Ok(true) } } Ok(false) };
    known().unwrap_or(false)
}
/// Makes a font known that is not installed, from the bytes of its file. False when it is none.
pub fn add_font(name: &str, file: Vec<u8>) -> bool {
    surface::tools().and_then(|t| t.add(name, file)).is_ok() && has_font(name)
}
/// The font that a line of a list of fonts names: "Lobster (a free look-alike)" and "Lobster: Hello" are about Lobster.
pub fn named(line: &str) -> &str {
    line.split([':', '(']).next().unwrap_or(line).trim()
}
pub const EACH: &str = "each";
/// The look of one line.
pub(crate) fn line_face(tools: &Tools, s: &Style, line: &str, px: f64) -> Result<Arc<Face>> {
    if s.font.as_deref() != Some(EACH) { return face(tools, s, px) }
    face(tools, &Style { font: Some(named(line).into()), ..s.clone() }, px)
}
pub(crate) fn face(tools: &Tools, s: &Style, px: f64) -> Result<Arc<Face>> {
    for name in s.font.iter().flat_map(|f| family(f)) {
        let weight = if s.bold || name == "Ink Free" { BOLD } else { REGULAR }; // it is thin as a hair otherwise
        if let Some(f) = tools.font(name, px, weight, s.italic)? {
            return Ok(f);
        }
    }
    let weight = SEMIBOLD; // as in the film. It has no bolder one, so script makes bold letters thicker
    if s.italic { tools.slanted(px, weight) } else { tools.face(px, weight, false) }
}

/// 1 the same to 21 black on white.
pub fn contrast(a: Color, b: Color) -> f64 {
    let light = |c: Color| { let f = |v: u8| { let v = v as f64 / 255.0; if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) } }; 0.2126 * f(c.0) + 0.7152 * f(c.1) + 0.0722 * f(c.2) };
    let (a, b) = (light(a), light(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// The same color, darker or lighter so that it can be read on this ground. None when it would no longer be that color.
pub(crate) fn readable(c: Color, ground: Color) -> Option<Color> {
    let to = if contrast(ground, WHITE) > contrast(ground, INK) { 255.0 } else { 0.0 };
    (0..6).map(|i| {
        let k = 1.0 - 0.05 * i as f64;
        let f = |v: u8| (to + (v as f64 - to) * k).round() as u8;
        Color(f(c.0), f(c.1), f(c.2), c.3)
    }).find(|c| contrast(*c, ground) >= 3.0)
}

/// The items of a text, and which of them belong to a list.
pub fn items(text: &str) -> Vec<(String, bool)> {
    let all: Vec<(String, bool)> = text.lines().map(|l| {
        let l = l.trim();
        ["- ", "• ", "* "].iter().find_map(|m| l.strip_prefix(m)).map_or_else(|| (l.to_string(), false), |rest| (rest.trim().to_string(), true))
    }).filter(|l| !l.0.is_empty()).take(40).collect();
    if all.is_empty() { vec![(" ".into(), false)] } else { all }
}
/// Which lines are points of a list, counted as `ticks` are.
pub fn points(text: &str) -> Vec<usize> {
    items(text).iter().enumerate().filter(|(_, i)| i.1).map(|(n, _)| n).collect()
}
