//! Finds words on the screen by sight, with the text recognition built into Windows. It runs on this PC in about 50 ms, in any app, also in pictures and videos.
use crate::text::{is_word, split};
use dive_types::{Fault, Picture, Result, failed};
use std::sync::LazyLock;
use std::sync::mpsc::{Sender, channel};
use std::time::Duration;
use windows::Globalization::Language;
use windows::Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap};
use windows::Media::Ocr::OcrEngine;
use windows::Storage::Streams::Buffer;
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
use windows::Win32::System::WinRT::IBufferByteAccess;
use windows::core::{HSTRING, Interface};

/// A word and its place: left, top, right, bottom.
pub type Word = (String, f64, f64, f64, f64);
pub type Spot = (f64, f64, f64, f64);

type Job = Box<dyn FnOnce(&std::result::Result<OcrEngine, String>) + Send>;
/// Windows wants it off the interface's thread, and one engine is enough for everybody. Started with the first picture.
static POOL: LazyLock<Sender<Job>> = LazyLock::new(|| {
    let (tx, rx) = channel::<Job>();
    let _ = std::thread::Builder::new().name("sight".into()).spawn(move || {
        unsafe { let _ = CoInitializeEx(None, COINIT_MULTITHREADED); }
        let engine = || OcrEngine::TryCreateFromUserProfileLanguages().or_else(|_| OcrEngine::TryCreateFromLanguage(&Language::CreateLanguage(&HSTRING::from("en-US"))?));
        let engine = engine().map_err(|_| "Windows has no text recognition installed. Add a language with text recognition in Windows Settings".to_string());
        for job in rx { job(&engine) }
    });
    tx
});

fn bitmap(img: &Picture) -> windows::core::Result<SoftwareBitmap> {
    let n = (img.w * img.h * 4) as u32;
    let buffer = Buffer::Create(n)?;
    buffer.SetLength(n)?;
    // straight into the memory that Windows reads, without a copy in between
    let px = unsafe { std::slice::from_raw_parts_mut(buffer.cast::<IBufferByteAccess>()?.Buffer()?, n as usize) };
    for (o, i) in px.as_chunks_mut::<4>().0.iter_mut().zip(img.rgb.as_chunks::<3>().0) { *o = [i[2], i[1], i[0], 255] }
    SoftwareBitmap::CreateCopyFromBuffer(&buffer, BitmapPixelFormat::Bgra8, img.w as i32, img.h as i32)
}
fn recognize(engine: &OcrEngine, bitmap: &SoftwareBitmap) -> windows::core::Result<Vec<Vec<Word>>> {
    let mut out = vec![];
    for line in engine.RecognizeAsync(bitmap)?.join()?.Lines()? {
        let mut words = vec![];
        for w in line.Words()? {
            let r = w.BoundingRect()?;
            let (x, y, wide, tall) = (r.X as f64, r.Y as f64, r.Width as f64, r.Height as f64);
            words.push((w.Text()?.to_string_lossy(), x, y, x + wide, y + tall));
        }
        out.push(words);
    }
    Ok(out)
}
/// The lines of text in a picture: lists of (word, left, top, right, bottom).
pub fn read(img: &Picture) -> Result<Vec<Vec<Word>>> {
    if img.w == 0 || img.h == 0 { return Ok(vec![]) }
    let bitmap = bitmap(img).map_err(|e| Fault::Failed(e.message()))?;
    let (tx, rx) = channel();
    let _ = POOL.send(Box::new(move |engine| {
        let _ = tx.send(match engine { Ok(e) => recognize(e, &bitmap).map_err(|e| e.message()), Err(why) => Err(why.clone()) });
    }));
    match rx.recv_timeout(Duration::from_secs(6)) {
        Ok(r) => r.map_err(Fault::Failed),
        Err(_) => failed("the text recognition of Windows did not answer"),
    }
}

/// The same for look-alikes the recognition mixes up.
pub fn spell(text: &str) -> String {
    text.to_lowercase().chars().filter(|c| is_word(*c)).map(|c| match c { '0' => 'o', 'l' | '1' | '|' => 'i', c => c }).collect()
}
/// Every place of those words as (left, top, right, bottom). At the start of a word if it is anywhere there, so "gold" is not "marigold".
pub fn find(lines: &[Vec<Word>], words: &str) -> Vec<Spot> {
    let want: Vec<String> = split(words).map(spell).filter(|w| !w.is_empty()).collect();
    let Some((last, before)) = want.split_last() else { return vec![] };
    let whole = crate::text::strip(words).to_lowercase();
    let (mut at_start, mut inside) = (vec![], vec![]);
    for line in lines {
        let seen: Vec<String> = line.iter().map(|w| spell(&w.0)).collect();
        // one word read as two
        let joined = |i: usize| i > 0 && line[i].1 - line[i - 1].3 < 0.2 * (line[i].4 - line[i].2) && line[i - 1].0.chars().next_back().is_some_and(|c| c != '_' && is_word(c));
        for i in 0..(line.len() + 1).saturating_sub(want.len()) {
            let (part, place) = (&seen[i..i + want.len()], &line[i..i + want.len()]);
            if before.is_empty() {
                let Some(k) = part[0].find(last.as_str()).map(|b| part[0][..b].chars().count()) else { continue };
                let (text, l, t, r, b) = &line[i];
                let letters: Vec<char> = text.chars().collect();
                let wide = (r - l) / letters.len().max(1) as f64;
                // which letters of the word those are, with the signs between them and the ones asked for around them: "€24.50"
                let places: Vec<usize> = (0..letters.len()).filter(|i| is_word(letters[*i])).collect();
                let place = |i: usize| places.get(i).or(places.last()).copied().unwrap_or(0);
                let (mut from, mut to) = (place(k), place(k + last.chars().count() - 1) + 1);
                let signs = |all: &mut dyn Iterator<Item = char>| all.take_while(|c| !is_word(*c)).filter(|c| !c.is_whitespace()).count();
                let (first, then) = (signs(&mut words.trim().chars()), signs(&mut words.trim().chars().rev()));
                for _ in 0..first { if from > 0 && !is_word(letters[from - 1]) { from -= 1 } }
                for _ in 0..then { if to < letters.len() && !is_word(letters[to]) { to += 1 } }
                let spot = (l + wide * from as f64, *t, r.min(l + wide * to as f64), *b);
                let low = text.to_lowercase();
                let new = k == 0 && !joined(i) || low.char_indices().any(|(n, c)| !is_word(c) && low[n + c.len_utf8()..].starts_with(&whole));
                if new { at_start.push(spot) } else { inside.push(spot) }
            } else if part[..before.len()] == *before && part[before.len()].starts_with(last.as_str()) {
                let edge = |f: fn(&Word) -> f64| place.iter().map(f);
                at_start.push((place[0].1, edge(|w| w.2).fold(f64::MAX, f64::min), place[place.len() - 1].3, edge(|w| w.4).fold(f64::MIN, f64::max)));
            }
        }
    }
    if at_start.is_empty() { inside } else { at_start }
}
