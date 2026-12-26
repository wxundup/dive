//! The text recognition of Windows.
use crate::sight::Word;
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
