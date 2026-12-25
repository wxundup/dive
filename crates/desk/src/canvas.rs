//! Draws on a whiteboard in the window in front, with its own shapes, and changes what is already there.
//!
//! Excalidraw and tldraw both take Excalidraw's elements from the clipboard, so a drawing arrives at once and stays editable. Excalidraw also hands its elements back,
//! which lets Dive move, center, recolor or remove them. The clipboard is put back afterwards. Any other drawing program gets strokes with the mouse.
use crate::hands::Hands;
use crate::text::{self, dumps, one_line, quoted, str_, truthy};
use crate::sight;
use dive_types::{Area, Fault, Map, Picture, Result, Value, failed, json, py, re};
use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{GlobalFree, HANDLE, HGLOBAL};
use windows::Win32::System::DataExchange::*;
use windows::Win32::System::Memory::*;
use windows::Win32::System::Ole::*;
use windows::core::HSTRING;

/// left, top, right, bottom in screen pixels, with parts of pixels
pub type Box4 = (f64, f64, f64, f64);

/// What their own buttons cover, in points: left, top, right, bottom
pub const BOARDS: [(&str, Box4); 2] = [("excalidraw", (16.0, 104.0, 16.0, 70.0)), ("tldraw", (16.0, 52.0, 176.0, 108.0))];
const PRIVATE: [&str; 3] = ["ExcludeClipboardContentFromMonitorProcessing", "CanIncludeInClipboardHistory", "CanUploadToCloudClipboard"];
const UNICODE: u32 = CF_UNICODETEXT.0 as u32;

pub fn which(title: &str) -> Option<&'static str> {
    let low = title.to_lowercase();
    BOARDS.iter().map(|b| b.0).find(|b| low.contains(b))
}

// --- the clipboard -------------------------------------------------------------------
/// Lends the clipboard for a moment. What was on it comes back, and nothing Dive puts there gets into the clipboard history.
pub struct Clipboard {
    kept: Vec<(u32, Vec<u8>)>,
}
struct Open;
impl Open {
    fn new() -> Result<Self> {
        for _ in 0..40 {
            if unsafe { OpenClipboard(None) }.is_ok() { return Ok(Self) }
            std::thread::sleep(Duration::from_millis(10));
        }
        failed("another program is holding the clipboard")
    }
    fn get(&self, format: u32) -> Option<Vec<u8>> {
        unsafe {
            let data = HGLOBAL(GetClipboardData(format).ok()?.0);
            let at = GlobalLock(data) as *const u8;
            if at.is_null() { return None }
            let bytes = std::slice::from_raw_parts(at, GlobalSize(data)).to_vec();
            let _ = GlobalUnlock(data);
            Some(bytes)
        }
    }
    fn set(&self, format: u32, bytes: &[u8]) {
        unsafe {
            let Ok(data) = GlobalAlloc(GMEM_MOVEABLE, bytes.len().max(1)) else { return };
            let at = GlobalLock(data) as *mut u8;
            if !at.is_null() {
                std::ptr::copy_nonoverlapping(bytes.as_ptr(), at, bytes.len());
                let _ = GlobalUnlock(data);
                if SetClipboardData(format, Some(HANDLE(data.0))).is_ok() { return } // it belongs to Windows now
            }
            let _ = GlobalFree(Some(data));
        }
    }
}
impl Drop for Open {
    fn drop(&mut self) {
        unsafe { let _ = CloseClipboard(); }
    }
}
pub fn unicode(text: &str) -> (u32, Vec<u8>) {
    (UNICODE, text.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect())
}
impl Clipboard {
    pub fn lend() -> Result<Self> {
        let open = Open::new()?;
        let (mut kept, mut f) = (vec![], 0);
        loop {
            f = unsafe { EnumClipboardFormats(f) };
            if f == 0 { break }
            // handles rather than bytes; Windows makes the first again from the DIB
            if [CF_BITMAP, CF_PALETTE, CF_METAFILEPICT, CF_ENHMETAFILE, CF_OWNERDISPLAY, CF_DSPBITMAP, CF_DSPMETAFILEPICT, CF_DSPENHMETAFILE].iter().any(|h| h.0 as u32 == f) || (0x0300..0x0400).contains(&f) { continue }
            if let Some(bytes) = open.get(f) { kept.push((f, bytes)) }
        }
        Ok(Self { kept })
    }
    /// What was on it, without putting it back.
    pub fn into_kept(mut self) -> Vec<(u32, Vec<u8>)> {
        let kept = std::mem::take(&mut self.kept);
        std::mem::forget(self);
        kept
    }
    pub fn fill(&self, what: &[(u32, Vec<u8>)], private: bool) -> Result {
        Self::put(what, private)
    }
    pub fn put(what: &[(u32, Vec<u8>)], private: bool) -> Result {
        let open = Open::new()?;
        unsafe { EmptyClipboard() }.map_err(|e| Fault::Failed(e.message()))?;
        for (f, bytes) in what { open.set(*f, bytes) }
        if private {
            for name in PRIVATE { open.set(unsafe { RegisterClipboardFormatW(&HSTRING::from(name)) }, &[0; 4]) }
        }
        Ok(())
    }
    pub fn text(&self) -> Result<String> {
        let open = Open::new()?;
        if unsafe { IsClipboardFormatAvailable(UNICODE) }.is_err() { return Ok(String::new()) }
        let units: Vec<u16> = open.get(UNICODE).unwrap_or_default().as_chunks::<2>().0.iter().map(|b| u16::from_le_bytes(*b)).take_while(|u| *u != 0).collect();
        Ok(String::from_utf16_lossy(&units))
    }
}
impl Drop for Clipboard {
    fn drop(&mut self) {
        let _ = Self::put(&self.kept, false);
    }
}

/// A picture in the two forms apps take: as PNG, and as Windows keeps it, from the lowest row up.
pub fn pictured(p: &Picture) -> Result<Vec<(u32, Vec<u8>)>> {
    let mut png = std::io::Cursor::new(vec![]);
    image::write_buffer_with_format(&mut png, &p.rgb, p.w as u32, p.h as u32, image::ExtendedColorType::Rgb8, image::ImageFormat::Png).map_err(|e| Fault::Failed(e.to_string()))?;
    let mut dib = vec![];
    for n in [40, p.w as i32, p.h as i32] { dib.extend(n.to_le_bytes()) }
    for n in [1u16, 32] { dib.extend(n.to_le_bytes()) }
    for n in [0i32, (p.w * p.h * 4) as i32, 0, 0, 0, 0] { dib.extend(n.to_le_bytes()) }
    for row in p.rgb.chunks_exact((p.w * 3).max(1)).rev() { dib.extend(row.as_chunks::<3>().0.iter().flat_map(|c| [c[2], c[1], c[0], 255])) }
    Ok(vec![(unsafe { RegisterClipboardFormatW(&HSTRING::from("PNG")) }, png.into_inner()), (CF_DIB.0 as u32, dib)])
}
/// The cursor in a text, moved with nothing but keys. Tests bring their own.
pub trait Caret {
    fn press(&mut self, combo: &str, times: usize) -> Result;
    /// What is selected, or "" for nothing.
    fn copy(&mut self) -> Result<String>;
}
/// The real keyboard, with their clipboard, which is only lent.
struct Keys<'a> { hands: &'a Hands, clip: Option<Clipboard>, took: bool }
impl<'a> Keys<'a> {
    fn new(hands: &'a Hands) -> Result<Self> { Ok(Self { hands, clip: Some(Clipboard::lend()?), took: false }) }
}
impl Caret for Keys<'_> {
    fn press(&mut self, combo: &str, times: usize) -> Result {
        for i in 1..=times {
            self.hands.keys(combo)?;
            if i % 10 == 0 { self.hands.pause(0.012)? }
        }
        Ok(())
    }
    fn copy(&mut self) -> Result<String> {
        use windows::Win32::System::DataExchange::GetClipboardSequenceNumber;
        let before = unsafe { GetClipboardSequenceNumber() };
        self.hands.keys("ctrl+c")?;
        let begun = Instant::now();
        while unsafe { GetClipboardSequenceNumber() } == before {
            if begun.elapsed() > Duration::from_millis(900) { return Ok(String::new()) }
            self.hands.pause(0.015)?;
        }
        self.took = true;
        self.clip.as_ref().map_or(Ok(String::new()), Clipboard::text)
    }
}
impl Drop for Keys<'_> {
    fn drop(&mut self) {
        if !self.took && let Some(c) = self.clip.take() { let _ = c.into_kept(); } // nothing was taken, so there is nothing to give back
    }
}
/// Everything where the keyboard writes. Nothing stays selected, so that the next key replaces nothing.
pub fn copy_all(hands: &Hands) -> Result<String> {
    let mut c = Keys::new(hands)?;
    c.press("ctrl+a", 1)?;
    let text = c.copy();
    c.press("right", 1)?;
    text
}
/// Selects these words in the text where the keyboard writes, wherever they are. An error leaves nothing selected.
pub fn select_text(hands: &Hands, words: &str) -> Result {
    select(&mut Keys::new(hands)?, words)
}
/// Goes there with the arrow keys and looks after each stretch how far it came, by copying what is before the cursor. So long lines that wrap and signs of a list that no key stops at do no harm.
pub fn select(c: &mut impl Caret, words: &str) -> Result {
    let plain = |t: &str| t.replace("\r\n", "\n").replace('\r', "\n");
    let words = plain(words);
    if words.is_empty() { return failed("say which words to change") }
    c.press("ctrl+a", 1)?;
    let all = plain(&c.copy()?);
    let found: Vec<usize> = all.match_indices(&words).map(|m| m.0).take(9).collect();
    if found.len() != 1 {
        c.press("right", 1)?;
        return failed(if all.is_empty() { "no text came from there. Click into the text first".to_string() } else if found.is_empty() { "those words are not in the text like that, so nothing was changed. Read it and take them letter for letter".into() } else { format!("those words are there {} times, so nothing was changed. Give more of what stands around the ones you mean", found.len()) });
    }
    let signs: Vec<char> = all.chars().collect();
    let target = all[..found[0]].chars().count();
    c.press("ctrl+home", 1)?;
    let (mut here, mut rate) = (0usize, 1.0f64);
    for _ in 0..16 {
        if here == target {
            c.press("shift+right", words.chars().count())?;
            if plain(&c.copy()?) == words { return Ok(()) }
            c.press("right", 1)?;
            break;
        }
        let on = here < target;
        let gap = &signs[here.min(target)..here.max(target)];
        let lines = gap.iter().filter(|s| **s == '\n').count();
        let (key, times) = match (lines, gap.len()) {
            (1.., _) => (if on { "down" } else { "up" }, ((lines as f64 * rate * 0.9) as usize).max(lines)),
            (0, 60..) => (if on { "ctrl+right" } else { "ctrl+left" }, gap.len() / 8),
            (0, n) => (if on { "right" } else { "left" }, n),
        };
        c.press(key, times)?;
        c.press("ctrl+shift+home", 1)?;
        let before = plain(&c.copy()?);
        if !before.is_empty() { c.press("right", 1)? }
        if !all.starts_with(&before) { break }
        let was = std::mem::replace(&mut here, before.chars().count());
        if lines > 0 {
            let passed = signs[was.min(here)..was.max(here)].iter().filter(|s| **s == '\n').count();
            rate = (times as f64 / passed.max(1) as f64).max(1.0); // a paragraph takes several lines on the screen
        }
    }
    failed("the cursor could not be brought there, and nothing was changed. Click beside those words and change them with the keyboard")
}
/// Pastes it where the keyboard writes. The clipboard is lent for that, and what was on it comes back.
pub fn paste_picture(hands: &Hands, p: &Picture) -> Result {
    let what = pictured(p)?;
    let clip = Clipboard::lend()?;
    clip.fill(&what, true)?;
    hands.keys("ctrl+v")?;
    hands.pause(0.6) // a chat app reads it a moment after the keys
}

// --- working on the page ----------------------------------------------------------------
/// The mouse, keyboard, clipboard and picture of the page. Tests bring their own.
pub trait Desk {
    /// Before the first and after the last thing on the board. well: nothing went wrong in between.
    fn open(&mut self) -> Result;
    fn close(&mut self, well: bool) -> Result;
    fn grab(&mut self, area: Area) -> Picture;
    fn key(&mut self, combo: &str) -> Result;
    fn move_to(&mut self, x: f64, y: f64) -> Result;
    fn click(&mut self, x: f64, y: f64) -> Result;
    fn press(&mut self, combo: &str, times: i64) -> Result;
    fn pause(&mut self, seconds: f64) -> Result;
    fn paste(&mut self, text: &str) -> Result;
    fn copy(&mut self) -> Result<String>;
}
/// The real mouse, keyboard, clipboard and screen.
pub struct RealDesk {
    hands: std::sync::Arc<Hands>,
    clip: Option<Clipboard>,
}
impl RealDesk {
    pub fn new(hands: std::sync::Arc<Hands>) -> Self {
        Self { hands, clip: None }
    }
}
impl Desk for RealDesk {
    fn open(&mut self) -> Result {
        self.clip = Some(Clipboard::lend()?);
        Ok(())
    }
    fn close(&mut self, well: bool) -> Result {
        let done = if well { self.hands.pause(0.06) } else { Ok(()) }; // the page reads the clipboard a moment after the keys
        self.clip = None; // what was on it comes back, also when they stopped it just now
        done
    }
    fn grab(&mut self, area: Area) -> Picture { self.hands.grab(area) }
    fn key(&mut self, combo: &str) -> Result {
        self.hands.keys(combo)?;
        self.hands.pause(0.02)
    }
    fn move_to(&mut self, x: f64, y: f64) -> Result {
        self.hands.move_to(x, y)?;
        self.hands.pause(0.03)
    }
    fn click(&mut self, x: f64, y: f64) -> Result {
        self.hands.click(x, y, "left", 1, None)?;
        self.hands.pause(0.03)
    }
    fn press(&mut self, combo: &str, times: i64) -> Result {
        for _ in 0..times {
            self.hands.keys(combo)?;
            self.hands.pause(0.004)?;
        }
        Ok(())
    }
    fn pause(&mut self, seconds: f64) -> Result { self.hands.pause(seconds) }
    fn paste(&mut self, text: &str) -> Result {
        let Some(clip) = &self.clip else { return failed("the clipboard was not lent") };
        clip.fill(&[unicode(text)], true)?;
        self.hands.keys("ctrl+v")
    }
    fn copy(&mut self) -> Result<String> {
        let Some(clip) = &self.clip else { return failed("the clipboard was not lent") };
        clip.fill(&[unicode("")], true)?;
        self.hands.keys("ctrl+c")?;
        let begun = Instant::now();
        while begun.elapsed().as_secs_f64() < 1.5 {
            self.hands.pause(0.03)?;
            let got = clip.text()?;
            if !got.is_empty() { return Ok(got) }
        }
        Ok(String::new())
    }
}

/// What the board needs of the crate glass: how big drawings are, and how they become Excalidraw's own elements.
pub trait Sketch {
    type Item: Clone;
    fn bounds(&self, items: &[Self::Item]) -> Box4;
    fn fit(&self, items: &[Self::Item], area: Box4) -> Vec<Self::Item>;
    /// Every place times k, then moved.
    fn resize(&self, items: &[Self::Item], k: f64, dx: f64, dy: f64) -> Vec<Self::Item>;
    /// k: units on the whiteboard for each screen pixel
    fn excalidraw(&self, items: &[Self::Item], k: f64, tldraw: bool) -> Vec<Value>;
    /// How wide a line of text is at this size.
    fn width(&self, text: &str, size: f64) -> f64;
    /// The color for lines (INK) or for the inside of shapes (WASH) that goes by this name.
    fn color(&self, name: &str, inside: bool) -> Option<String>;
}

// --- pictures of the board -------------------------------------------------------------------
/// The color there is most of, from every fourth pixel: the paper. Of two that are as frequent the darker red, green, blue counts.
fn paper(p: &Picture) -> [u8; 3] {
    let mut many: HashMap<[u8; 3], usize> = HashMap::new();
    for y in (0..p.h).step_by(4) { for x in (0..p.w).step_by(4) { *many.entry(p.at(x, y)).or_default() += 1 } }
    many.into_iter().max_by(|a, b| a.1.cmp(&b.1).then(b.0.cmp(&a.0))).map_or([255; 3], |m| m.0)
}
fn far(a: &[u8], b: &[u8]) -> u8 {
    a[0].abs_diff(b[0]).max(a[1].abs_diff(b[1])).max(a[2].abs_diff(b[2]))
}
fn most_apart(a: &Picture, b: &Picture) -> u8 {
    a.rgb.iter().zip(&b.rgb).map(|(a, b)| a.abs_diff(*b)).max().unwrap_or(0)
}
/// The box around every pixel that counts, or None.
fn spread(p: &Picture, counts: impl Fn(usize) -> bool) -> Option<Area> {
    let (mut l, mut t, mut r, mut b) = (usize::MAX, usize::MAX, 0, 0);
    for y in 0..p.h {
        let row = y * p.w;
        let Some(first) = (0..p.w).find(|x| counts(row + x)) else { continue };
        let last = (first..p.w).rev().find(|x| counts(row + x)).unwrap_or(first);
        (l, r, t, b) = (l.min(first), r.max(last + 1), t.min(y), y + 1);
    }
    (r > 0).then_some((l as i32, t as i32, r as i32, b as i32))
}
/// What is on the board now that was not there before. Menus that went away do not count.
pub fn new_on(before: &Picture, after: &Picture) -> Option<Area> {
    let paper = paper(after);
    spread(after, |i| { let p = &after.rgb[i * 3..i * 3 + 3]; before.rgb.get(i * 3..i * 3 + 3).is_some_and(|b| far(p, b) > 24) && far(p, &paper) > 24 })
}

/// One thing on the board: a shape with its words, or a group. The numbers count in Board::elements.
pub type Group = Vec<usize>;
type Element = Map<String, Value>;

/// area: the page in screen pixels. dpi: pixels for each point.
pub struct Board<D, S> {
    pub kind: &'static str,
    pub desk: D,
    pub sketch: S,
    pub area: Box4,
    pub dpi: f64,
    /// the part that its own buttons leave free
    pub free: Box4,
    pub center: (f64, f64),
    pub elements: Vec<Element>,
    pub groups: Vec<Group>,
    /// pixels for each unit of the board, and where its zero is on the screen
    pub map: Option<(f64, f64, f64)>,
    pub zoom: Option<f64>,
    files: Value,
}

fn num(e: &Element, k: &str) -> f64 {
    e.get(k).and_then(Value::as_f64).unwrap_or(0.0)
}
fn text_of<'a>(e: &'a Element, k: &str) -> &'a str {
    e.get(k).and_then(Value::as_str).unwrap_or("")
}
fn set(e: &mut Element, k: &str, v: f64) {
    e.insert(k.into(), json!(v));
}
fn points(e: &Element) -> Vec<(f64, f64)> {
    let at = |p: &Value, i: usize| p.get(i).and_then(Value::as_f64).unwrap_or(0.0);
    e.get("points").and_then(Value::as_array).map(|a| a.iter().map(|p| (at(p, 0), at(p, 1))).collect()).unwrap_or_default()
}
fn last_group(e: &Element) -> Option<&str> {
    e.get("groupIds").and_then(Value::as_array).and_then(|g| g.last()).and_then(Value::as_str).filter(|g| !g.is_empty())
}
fn bound_to<'a>(e: &'a Element, end: &str) -> Option<&'a str> {
    e.get(end).filter(|b| truthy(Some(b))).and_then(|b| b.get("elementId")).and_then(Value::as_str)
}
fn middle(e: &Element) -> (f64, f64) {
    (num(e, "x") + num(e, "width") / 2.0, num(e, "y") + num(e, "height") / 2.0)
}
pub fn extent(e: &Element) -> Box4 {
    let (x, y, p) = (num(e, "x"), num(e, "y"), points(e));
    if p.is_empty() { return (x, y, x + num(e, "width"), y + num(e, "height")) }
    let (low, high) = (|i: fn(&(f64, f64)) -> f64| p.iter().map(i).fold(f64::MAX, f64::min), |i: fn(&(f64, f64)) -> f64| p.iter().map(i).fold(f64::MIN, f64::max));
    (x + low(|p| p.0), y + low(|p| p.1), x + high(|p| p.0), y + high(|p| p.1))
}
pub fn around<'a>(elements: impl Iterator<Item = &'a Element>) -> Box4 {
    elements.map(extent).fold((f64::MAX, f64::MAX, f64::MIN, f64::MIN), |a, b| (a.0.min(b.0), a.1.min(b.1), a.2.max(b.2), a.3.max(b.3)))
}
/// float(v) of something a model wrote. None: it was left out, or is nothing or 0.
fn number(ed: &Element, k: &str) -> Result<Option<f64>> {
    match ed.get(k) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Number(n)) => Ok(n.as_f64()),
        Some(Value::Bool(b)) => Ok(Some(*b as u8 as f64)),
        Some(Value::String(s)) if s.is_empty() => Ok(None),
        Some(v) => match v.as_str().and_then(text::float) { Some(f) => Ok(Some(f)), None => failed(format!("{k} is not a number")) },
    }
}

impl<D: Desk, S: Sketch> Board<D, S> {
    pub fn new(kind: &'static str, desk: D, sketch: S, area: Box4, dpi: f64) -> Self {
        let e = BOARDS.iter().find(|b| b.0 == kind).map_or((0.0, 0.0, 0.0, 0.0), |b| b.1);
        Self {
            kind, desk, sketch, area, dpi,
            free: (area.0 + e.0 * dpi, area.1 + e.1 * dpi, area.2 - e.2 * dpi, area.3 - e.3 * dpi),
            center: ((area.0 + area.2) / 2.0, (area.1 + area.3) / 2.0),
            elements: vec![], groups: vec![], map: None, zoom: None, files: json!({}),
        }
    }
    /// Python: with board.desk. Lends the clipboard for what happens inside and always gives it back.
    pub fn with<T>(&mut self, work: impl FnOnce(&mut Self) -> Result<T>) -> Result<T> {
        self.desk.open()?;
        let done = work(self);
        let closed = self.desk.close(done.is_ok());
        let got = done?;
        closed.map(|_| got)
    }

    // --- seeing where things are ------------------------------------------------
    fn picture(&mut self) -> Picture {
        self.desk.grab((self.free.0 as i32, self.free.1 as i32, self.free.2 as i32, self.free.3 as i32))
    }
    fn on_screen(&self, b: Area) -> Box4 {
        (b.0 as f64 + self.free.0, b.1 as f64 + self.free.1, b.2 as f64 + self.free.0, b.3 as f64 + self.free.1)
    }
    /// Where there is something on the board, in screen pixels: whatever is not the color of the paper.
    pub fn drawn(&mut self) -> Option<Box4> {
        let p = self.picture();
        let paper = paper(&p);
        spread(&p, |i| far(&p.rgb[i * 3..i * 3 + 3], &paper) > 24).map(|b| self.on_screen(b))
    }
    /// Pixels for each unit of the board, from the percentage both programs show at the bottom left.
    fn read_zoom(&mut self) -> Result<Option<f64>> {
        let (l, _, _, b) = self.area;
        let corner = self.desk.grab((l as i32, (b - 64.0 * self.dpi) as i32, (l + 190.0 * self.dpi) as i32, b as i32));
        let lines = sight::read(&twice(&corner))?;
        let said = lines.iter().flatten().map(|w| w.0.as_str()).collect::<Vec<_>>().join(" ");
        let percent = re!(r"(\p{Nd}{2,4})\s*%").captures(&said).ok().flatten().and_then(|m| m.get(1)?.as_str().parse::<f64>().ok());
        Ok(percent.filter(|p| (10.0..=3000.0).contains(p)).map(|p| p / 100.0 * self.dpi))
    }
    /// Waits until the board changed (when there is a picture from before) and stands still.
    fn settle(&mut self, before: Option<&Picture>, most: f64) -> Result<Picture> {
        let (begun, mut last): (_, Option<Picture>) = (Instant::now(), None);
        while begun.elapsed().as_secs_f64() < most {
            self.desk.pause(0.04)?;
            let now = self.picture();
            if last.is_some_and(|l| most_apart(&now, &l) < 24) && before.is_none_or(|b| most_apart(&now, b) > 24) { return Ok(now) }
            last = Some(now);
        }
        Ok(self.picture())
    }
    /// Keyboard on the board, the selecting tool in hand, nothing selected.
    fn ready(&mut self) -> Result {
        let (l, t, r, b) = self.free;
        self.desk.click(l + (r - l) * 0.06, t + (b - t) * 0.62)?;
        for k in ["escape", "escape", "v"] { self.desk.key(k)? }
        Ok(())
    }

    // --- adding -----------------------------------------------------------------
    /// Pastes elements so that their middle is there. Excalidraw centers a paste at the mouse, tldraw in the window.
    fn put(&mut self, elements: Vec<Value>, middle: (f64, f64)) -> Result {
        let (l, t, r, b) = self.free;
        self.desk.move_to(middle.0.max(l + 4.0).min(r - 4.0), middle.1.max(t + 4.0).min(b - 4.0))?;
        self.desk.paste(&dumps(&json!({"type": "excalidraw/clipboard", "elements": elements, "files": self.files})))
    }
    /// Draws items given in screen pixels. Returns the box they take on the screen.
    pub fn add(&mut self, items: &[S::Item]) -> Result<Box4> {
        let (l, t, r, b) = self.free;
        let want = self.sketch.bounds(items);
        let items = if want.2 - want.0 > r - l - 20.0 || want.3 - want.1 > b - t - 20.0 {
            self.sketch.fit(items, (l + 10.0, t + 10.0, r - 10.0, b - 10.0))
        } else { // what lands outside the view is not seen by anyone
            self.sketch.resize(items, 1.0, (l + 10.0 - want.0).max(0.0) - (want.2 - r + 10.0).max(0.0), (t + 10.0 - want.1).max(0.0) - (want.3 - b + 10.0).max(0.0))
        };
        let want = self.sketch.bounds(&items);
        let (wide, tall) = (want.2 - want.0, want.3 - want.1);
        let middle = ((want.0 + want.2) / 2.0, (want.1 + want.3) / 2.0);
        let mut zoom = self.read_zoom()?.unwrap_or(self.dpi);
        let tldraw = self.kind == "tldraw";
        self.ready()?;
        if self.kind == "excalidraw" { self.desk.key("r")? } // puts the welcome text away, which would swallow the paste
        let mut got = (0, 0, 0, 0);
        for turn in 0..2 {
            self.desk.move_to(middle.0, middle.1)?;
            let before = self.settle(None, 0.3)?;
            let elements = self.sketch.excalidraw(&items, 1.0 / zoom, tldraw);
            self.put(elements, middle)?;
            let now = self.settle(Some(&before), 1.2)?;
            if tldraw && new_on(&before, &now).is_some() { // it is still selected, so the arrow keys carry it to its place, 10 units and then 1 at a time
                for (far, keys) in [(middle.0 - self.center.0, ["left", "right"]), (middle.1 - self.center.1, ["up", "down"])] {
                    let (steps, key) = (py::round(far.abs() / zoom), keys[(far > 0.0) as usize]);
                    self.desk.press(&format!("shift+{key}"), steps / 10)?;
                    self.desk.press(key, steps % 10)?;
                }
            }
            self.desk.key("escape")?;
            let after = self.settle(None, 0.5)?;
            let Some(seen) = new_on(&before, &after) else {
                return failed(format!("{} did not take the drawing. Look at the screen: a menu or a dialog may be open{}", self.kind,
                    if tldraw { ". If the browser asks whether tldraw may read the clipboard, tell the user to click Allow once" } else { "" }));
            };
            got = seen;
            let real = (got.2 - got.0).max(got.3 - got.1) as f64 / wide.max(tall).max(1.0);
            let inside = got.0 > 2 && got.1 > 2 && got.2 < after.w as i32 - 2 && got.3 < after.h as i32 - 2;
            if turn == 1 || self.kind != "excalidraw" || !inside || 0.9 < real && real < 1.12 || wide.max(tall) < 60.0 { break }
            zoom *= real; // the board is zoomed in or out: once more at the right size
            for _ in 0..4 { // selecting counts as a step too
                self.desk.key("ctrl+z")?;
                let now = self.settle(None, 0.3)?;
                if new_on(&before, &now).is_none() { break }
            }
            self.desk.key("r")?;
        }
        self.zoom = Some(zoom);
        Ok(self.on_screen(got))
    }

    // --- changing what is there ---------------------------------------------------
    /// Everything on an Excalidraw board, with its place on the screen. Shapes that belong together count as one thing.
    pub fn read(&mut self) -> Result<&[Group]> {
        if self.kind != "excalidraw" { return failed("tldraw does not hand over its shapes. Change them there with clicks, drags and its own buttons") }
        self.ready()?;
        self.desk.key("ctrl+a")?;
        let raw = self.desk.copy()?;
        self.desk.key("escape")?;
        let mut data: Element = serde_json::from_str(&raw).unwrap_or_default();
        self.elements = match data.get_mut("elements").map(Value::take) {
            Some(Value::Array(a)) => a.into_iter().filter_map(|e| match e { Value::Object(e) if !truthy(e.get("isDeleted")) => Some(e), _ => None }).collect(),
            _ => vec![],
        };
        self.files = data.remove("files").filter(|f| truthy(Some(f)) && !self.elements.is_empty()).unwrap_or_else(|| json!({}));
        (self.groups, self.map) = (vec![], None);
        if self.elements.is_empty() { return Ok(&[]) }
        self.map = self.fix();
        if self.map.is_none() { // part of it is out of view
            self.desk.key("shift+1")?;
            for _ in 0..3 {
                self.settle(None, 1.0)?;
                self.desk.pause(0.35)?;
                self.map = self.fix();
                if self.map.is_some() { break }
                self.desk.key("ctrl+-")?; // it fits the window, but part of it is behind the buttons
            }
        }
        if self.map.is_none() { return failed("could not tell where the drawing is on the screen") }
        self.groups = grouped(&self.elements);
        Ok(&self.groups)
    }
    /// How the board maps to the screen: (pixels per unit, x, y) from where the whole drawing is seen. None if part of it is out of view.
    fn fix(&mut self) -> Option<(f64, f64, f64)> {
        let (seen, all, free) = (self.drawn()?, around(self.elements.iter()), self.free);
        if seen.0 < free.0 + 3.0 || seen.1 < free.1 + 3.0 || seen.2 > free.2 - 3.0 || seen.3 > free.3 - 3.0 { return None }
        let (w, h, u, v) = (all.2 - all.0, all.3 - all.1, seen.2 - seen.0, seen.3 - seen.1);
        let mut k = if w > h { (u - 2.0) / w } else if h != 0.0 { (v - 2.0) / h } else { self.dpi };
        let fits = |seen: f64, whole: f64| { let x = seen.max(9.0) / (whole * k).max(9.0); 0.72 < x && x < 1.4 };
        if self.elements.iter().all(|e| text_of(e, "type") == "text") { // letters fill less than their line, so the zoom on its own button is the better guess
            const STEPS: [f64; 24] = [0.1, 0.2, 0.3, 0.4, 0.5, 0.6, 0.7, 0.8, 0.9, 1.0, 1.1, 1.2, 1.3, 1.4, 1.5, 1.6, 1.7, 1.8, 1.9, 2.0, 2.5, 3.0, 4.0, 5.0];
            let off = |z: f64| (z * self.dpi - if w > h { u / w } else { v / h }).abs();
            k = STEPS.into_iter().fold(STEPS[0], |best, z| if off(z) < off(best) { z } else { best }) * self.dpi;
        } else if !fits(u, w) || !fits(v, h) {
            return None;
        }
        self.zoom = Some(k);
        Some((k, (seen.0 + seen.2) / 2.0 - (all.0 + all.2) / 2.0 * k, (seen.1 + seen.3) / 2.0 - (all.1 + all.3) / 2.0 * k))
    }
    /// Where a thing is on the screen.
    pub fn place(&self, group: &[usize]) -> Box4 {
        let (k, dx, dy) = self.map.unwrap_or((1.0, 0.0, 0.0));
        let (l, t, r, b) = around(group.iter().filter_map(|i| self.elements.get(*i)));
        (l * k + dx, t * k + dy, r * k + dx, b * k + dy)
    }
    /// The things on the board for the model: number, kind, words, and x, y (top left), w, h in its own picture.
    pub fn listing(&self, to_view: impl Fn(f64, f64) -> (f64, f64), k: f64) -> String {
        let row = |(n, g): (usize, &Group)| {
            let es: Vec<&Element> = g.iter().map(|i| &self.elements[*i]).collect();
            let words = es.iter().filter(|e| text_of(e, "type") == "text").map(|e| one_line(&e.get("text").map(str_).unwrap_or_default())).collect::<Vec<_>>().join(" ");
            let words = py::head(&words, 60);
            let kinds: Vec<&str> = es.iter().map(|e| text_of(e, "type")).filter(|t| *t != "text" || es.len() == 1).collect();
            let (l, t, r, b) = self.place(g);
            let (x, y) = to_view(l, t);
            let end = |s: &str| bound_to(es[0], s).and_then(|id| self.groups.iter().position(|q| q.iter().any(|i| text_of(&self.elements[*i], "id") == id)));
            format!("{n} {}{} {},{} {}x{} {}{}", if let [one] = kinds[..] { one } else { "group" }, if words.is_empty() { String::new() } else { format!(" {}", quoted(words)) },
                py::fixed0(x), py::fixed0(y), py::fixed0((r - l) * k), py::fixed0((b - t) * k), es[0].get("strokeColor").map(str_).unwrap_or_default(),
                match (end("startBinding"), end("endBinding")) { (Some(a), Some(b)) => format!(" from {a} to {b}"), _ => String::new() })
        };
        self.groups.iter().take(120).enumerate().map(row).collect::<Vec<_>>().join("\n")
    }
    /// edits: {"n": number, list of numbers or "all"} with any of x, y (new top left), dx, dy, scale, w, h, color, fill, text, center, delete. Places are screen pixels.
    pub fn change(&mut self, edits: &[Value], items: &[S::Item]) -> Result {
        let Some((k, ox, oy)) = self.map else { return failed("read the board first") };
        let was: HashMap<String, (f64, f64)> = self.elements.iter().map(|e| (text_of(e, "id").into(), middle(e))).collect();
        let mut gone: HashSet<String> = HashSet::new();
        for ed in edits {
            let Some(ed) = ed.as_object() else { return failed("an edit names a thing by n and what to change") };
            self.edit(ed, (k, ox, oy), &mut gone)?;
        }
        self.follow(&was);
        let left = |b: &Value| b.get("id").and_then(Value::as_str).is_none_or(|id| !gone.contains(id));
        let mut keep: Vec<Element> = self.elements.iter().filter(|e| !gone.contains(text_of(e, "id"))).cloned().collect();
        for e in &mut keep {
            let bound: Vec<Value> = e.get("boundElements").and_then(Value::as_array).map(|a| a.iter().filter(|b| left(b)).cloned().collect()).unwrap_or_default();
            e.insert("boundElements".into(), Value::Array(bound));
            for end in ["startBinding", "endBinding"] {
                if bound_to(e, end).is_some_and(|id| gone.contains(id)) { e.insert(end.into(), Value::Null); }
            }
        }
        if !items.is_empty() {
            let moved = self.sketch.resize(items, 1.0, -ox, -oy);
            keep.extend(self.sketch.excalidraw(&moved, 1.0 / k, false).into_iter().filter_map(|e| match e { Value::Object(e) => Some(e), _ => None }));
        }
        self.ready()?;
        let before = self.picture();
        self.desk.key("ctrl+a")?;
        self.desk.key("delete")?;
        self.settle(Some(&before), 1.2)?;
        if keep.is_empty() { return Ok(()) }
        self.desk.key("r")?;
        let (l, t, r, b) = around(keep.iter());
        let empty = self.settle(None, 0.3)?;
        self.put(keep.into_iter().map(Value::Object).collect(), ((l + r) / 2.0 * k + ox, (t + b) / 2.0 * k + oy))?;
        self.settle(Some(&empty), 1.2)?;
        self.desk.key("escape")?;
        if self.drawn().is_none() { // never leave their drawing gone
            self.desk.key("ctrl+z")?;
            self.desk.key("ctrl+z")?;
            return failed("the board did not take the change, so it was undone");
        }
        Ok(())
    }
    fn edit(&mut self, ed: &Element, (k, ox, oy): (f64, f64, f64), gone: &mut HashSet<String>) -> Result {
        let all = json!("all");
        let n = ed.get("n").unwrap_or(&all);
        let one = |v: &Value| match v { Value::Number(n) => n.as_f64().map(|f| f.trunc() as i64), Value::String(s) => text::strip(s).parse().ok(), Value::Bool(b) => Some(*b as i64), _ => None };
        let picked: Vec<i64> = match n {
            Value::String(s) if s == "all" => (0..self.groups.len() as i64).collect(),
            Value::Array(a) => a.iter().map(|v| one(v).unwrap_or(-1)).collect(),
            v => vec![one(v).unwrap_or(-1)],
        };
        if picked.is_empty() || picked.iter().any(|i| !(0..self.groups.len() as i64).contains(i)) { return failed(format!("there is no thing {} on the board", str_(n))) }
        let es: Vec<usize> = picked.iter().flat_map(|i| self.groups[*i as usize].iter().copied()).collect();
        if truthy(ed.get("delete")) {
            gone.extend(es.iter().map(|i| text_of(&self.elements[*i], "id").to_string()));
            return Ok(());
        }
        let get = |k: &str| number(ed, k);
        let some = |k: &str| get(k).map(|v| v.filter(|f| *f != 0.0)); // 0 counts as left out
        let (mut l, mut t, mut r, mut b) = around(es.iter().map(|i| &self.elements[*i]));
        let (x, y, scale) = (get("x")?, get("y")?, some("scale")?);
        let f = scale.unwrap_or(1.0);
        let fx = some("w")?.map_or(f, |w| w / k / (r - l).max(1.0));
        let fy = some("h")?.map_or(f, |h| h / k / (b - t).max(1.0));
        if fx != 1.0 || fy != 1.0 {
            let (cx, cy) = if scale.is_some() && x.is_none() { ((l + r) / 2.0, (t + b) / 2.0) } else { (l, t) };
            for i in &es {
                let e = &mut self.elements[*i];
                let (x, y, w, h) = (num(e, "x"), num(e, "y"), num(e, "width"), num(e, "height"));
                for (name, v) in [("x", cx + (x - cx) * fx), ("y", cy + (y - cy) * fy), ("width", w * fx), ("height", h * fy)] { set(e, name, v) }
                if let Some(Value::Array(ps)) = e.get_mut("points") {
                    for p in ps { if let Some([x, y, ..]) = p.as_array_mut().map(|a| &mut a[..]) { *x = json!(x.as_f64().unwrap_or(0.0) * fx); *y = json!(y.as_f64().unwrap_or(0.0) * fy) } }
                }
                if truthy(e.get("fontSize")) { let size = (num(e, "fontSize") * fx.min(fy)).max(4.0); set(e, "fontSize", size) }
            }
            (l, t, r, b) = around(es.iter().map(|i| &self.elements[*i]));
        }
        let (mut dx, mut dy) = (get("dx")?.unwrap_or(0.0) / k, get("dy")?.unwrap_or(0.0) / k);
        if truthy(ed.get("center")) {
            let how = ed.get("center").map(str_).unwrap_or_default().to_lowercase();
            if how != "down" { dx += (self.center.0 - ox) / k - (l + r) / 2.0 }
            if how != "across" { dy += (self.center.1 - oy) / k - (t + b) / 2.0 }
        }
        if let Some(x) = x { dx += (x - ox) / k - l }
        if let Some(y) = y { dy += (y - oy) / k - t }
        let named = |v: &Value, inside| { let s = str_(v); self.sketch.color(&s.to_lowercase(), inside).unwrap_or(s) };
        let color = ed.get("color").filter(|c| truthy(Some(c))).map(|c| named(c, false));
        let fill = ed.get("fill").filter(|c| truthy(Some(c))).map(|c| if c == "none" { "transparent".to_string() } else { named(c, true) });
        for i in &es {
            let e = &mut self.elements[*i];
            let (x, y) = (num(e, "x") + dx, num(e, "y") + dy);
            set(e, "x", x);
            set(e, "y", y);
            if let Some(c) = &color { e.insert("strokeColor".into(), json!(c)); }
            if let Some(c) = fill.as_ref().filter(|_| text_of(e, "type") != "text") {
                e.insert("backgroundColor".into(), json!(c));
                e.insert("fillStyle".into(), json!("solid"));
            }
        }
        if let Some(new) = ed.get("text").filter(|t| !t.is_null()).map(str_) {
            let Some(i) = es.iter().find(|i| text_of(&self.elements[**i], "type") == "text") else { return failed(format!("thing {} has no words. Add a text item instead", str_(n))) };
            let e = &mut self.elements[*i];
            let size = num(e, "fontSize");
            let longest = new.split('\n').fold("", |a, b| if b.chars().count() > a.chars().count() { b } else { a });
            let wide = self.sketch.width(longest, size) * 1.06;
            if text_of(e, "textAlign") == "center" { let x = num(e, "x") + (num(e, "width") - wide) / 2.0; set(e, "x", x) }
            let tall = size * e.get("lineHeight").and_then(Value::as_f64).unwrap_or(1.25) * new.split('\n').count() as f64;
            e.insert("text".into(), json!(new));
            e.insert("originalText".into(), json!(new));
            set(e, "width", wide);
            set(e, "height", tall);
        }
        Ok(())
    }
    /// An arrow keeps hold of a box that moved.
    fn follow(&mut self, was: &HashMap<String, (f64, f64)>) {
        let close = |a: f64, b: f64| (a - b).abs() <= 1e-8 + 1e-5 * b.abs();
        for i in 0..self.elements.len() {
            let e = &self.elements[i];
            let ends: Vec<(&str, String)> = ["startBinding", "endBinding"].into_iter().filter_map(|n| bound_to(e, n).filter(|id| was.contains_key(*id)).map(|id| (n, id.to_string()))).collect();
            if text_of(e, "type") != "arrow" || ends.is_empty() { continue }
            let (id, now, old) = (text_of(e, "id").to_string(), middle(e), was.get(text_of(e, "id")).copied().unwrap_or_default());
            if !close(old.0, now.0) || !close(old.1, now.1) { continue }
            let (x, y, ps) = (num(e, "x"), num(e, "y"), points(e));
            if ps.len() < 2 { continue }
            let mut tips: Vec<(f64, f64)> = ps.iter().map(|p| (x + p.0, y + p.1)).collect();
            for (end, to) in &ends {
                let Some(now) = self.elements.iter().rfind(|q| text_of(q, "id") == to).map(middle) else { continue };
                let old = was[to];
                let n = if *end == "startBinding" { 0 } else { tips.len() - 1 };
                tips[n] = (tips[n].0 + now.0 - old.0, tips[n].1 + now.1 - old.1);
                if tips.len() == 4 { // with corners: the next point stays level with this one
                    let near = if n == 0 { 1 } else { 2 };
                    if ps[1].1.abs() < 1.0 { tips[near].1 = tips[n].1 } else { tips[near].0 = tips[n].0 }
                }
            }
            let new: Vec<(f64, f64)> = tips.iter().map(|p| (p.0 - tips[0].0, p.1 - tips[0].1)).collect();
            let size = |f: fn(&(f64, f64)) -> f64| new.iter().map(f).fold(f64::MIN, f64::max) - new.iter().map(f).fold(f64::MAX, f64::min);
            let (w, h) = (size(|p| p.0), size(|p| p.1));
            let e = &mut self.elements[i];
            for (name, v) in [("x", tips[0].0), ("y", tips[0].1), ("width", w), ("height", h)] { set(e, name, v) }
            e.insert("points".into(), new.iter().map(|p| json!([p.0, p.1])).collect());
            if let Some(words) = self.elements.iter_mut().find(|q| text_of(q, "containerId") == id) {
                let (a, b) = (tips[tips.len() / 2 - 1], tips[tips.len() / 2]);
                let (x, y) = ((a.0 + b.0 - num(words, "width")) / 2.0, (a.1 + b.1 - num(words, "height")) / 2.0);
                set(words, "x", x);
                set(words, "y", y);
            }
        }
    }
}
/// Twice as large, with soft edges, which small numbers need to be read.
fn twice(p: &Picture) -> Picture {
    let Some(full) = image::RgbImage::from_raw(p.w as u32, p.h as u32, p.rgb.clone()) else { return p.clone() };
    let big = image::imageops::resize(&full, p.w as u32 * 2, p.h as u32 * 2, image::imageops::FilterType::CatmullRom);
    Picture { w: p.w * 2, h: p.h * 2, rgb: big.into_raw() }
}
/// What belongs together: groups, and shapes with the words inside them.
pub fn grouped(elements: &[Element]) -> Vec<Group> {
    let mut by: Vec<(String, Group)> = vec![];
    for (i, e) in elements.iter().enumerate() {
        let inside = Some(text_of(e, "containerId")).filter(|c| text_of(e, "type") == "text" && !c.is_empty());
        let key = last_group(e).or(inside).unwrap_or(text_of(e, "id"));
        match by.iter_mut().find(|g| g.0 == key) { Some(g) => g.1.push(i), None => by.push((key.into(), vec![i])) }
    }
    for e in elements { // words inside a shape that is itself in a group
        let Some(key) = last_group(e) else { continue };
        let Some(at) = by.iter().position(|g| g.0 == text_of(e, "id")) else { continue };
        if key == text_of(e, "id") { continue }
        let words = by.remove(at).1;
        if let Some(g) = by.iter_mut().find(|g| g.0 == key) { g.1.extend(words) }
    }
    by.into_iter().map(|g| g.1).collect()
}
