//! The text recognition of macOS.
use crate::sight::Word;
use dive_types::{Fault, Picture, Result, failed};
use objc2::AnyThread;
use objc2::rc::Retained;
use objc2_core_foundation::CFData;
use objc2_core_graphics::{CGBitmapInfo, CGColorRenderingIntent, CGColorSpace, CGDataProvider, CGImage};
use objc2_foundation::{NSArray, NSDictionary, NSLocale, NSRange, NSString};
use objc2_vision::{VNImageRequestHandler, VNRecognizeTextRequest, VNRequest, VNRequestTextRecognitionLevel};
use parking_lot::{Condvar, Mutex};
use std::process::{Command, Stdio};
use std::sync::mpsc::channel;
use std::sync::{LazyLock, Once};
use std::time::{Duration, Instant};

/// The good way to read needs a model that macOS fits to the chip for each program. That takes half a minute, once for every version of macOS, and after that a tenth of a second.
/// Nothing else in the same program can be read meanwhile. So another run of this program sees to it, and until then the quick way reads, which knows fewer signs but needs nothing.
static READY: (Mutex<bool>, Condvar) = (Mutex::new(false), Condvar::new());
const PREPARES: &str = "DIVE_PREPARES_SIGHT";
/// The picture that is read to get ready. It has a word on it, because on an empty one macOS only fits the half that finds text, and not the half that reads it.
fn word() -> Picture {
    const TEXT: [&str; 7] = ["##### ##### #...# #####", "..#.. #.... #...# ..#..", "..#.. #.... .#.#. ..#..", "..#.. ####. ..#.. ..#..", "..#.. #.... .#.#. ..#..", "..#.. #.... #...# ..#..", "..#.. ##### #...# ..#.."];
    let (w, h, dot, edge) = (200, 120, 5, 40);
    let ink = |x: usize, y: usize| x >= edge && y >= edge && TEXT.get((y - edge) / dot).and_then(|r| r.as_bytes().get((x - edge) / dot)) == Some(&b'#');
    Picture { w, h, rgb: (0..w * h).flat_map(|i| [if ink(i % w, i / w) { 0 } else { 255 }; 3]).collect() }
}
/// Runs before main in every program that reads. The run that only prepares gets no further than this.
#[used]
#[unsafe(link_section = "__DATA,__mod_init_func")]
static BEFORE_MAIN: extern "C" fn() = prepare;
extern "C" fn prepare() {
    if std::env::var_os(PREPARES).is_none() { return }
    let done = objc2::rc::autoreleasepool(|_| recognize(&word(), true)).is_ok();
    unsafe { libc::_exit(i32::from(!done)) }
}
/// Whether the good way to read is there. The first call sees to it.
pub fn ready() -> bool {
    static BEGUN: Once = Once::new();
    BEGUN.call_once(|| { let _ = std::thread::Builder::new().name("sight".into()).spawn(|| {
        std::hint::black_box(prepare as extern "C" fn()); // so that it is there in the finished program. Nothing may point at BEFORE_MAIN itself: for macOS 14 the linker keeps no such place
        let Ok(me) = std::env::current_exe() else { return };
        let done = Command::new(me).env(PREPARES, "1").stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status();
        if done.is_ok_and(|s| s.success()) { *READY.0.lock() = true; READY.1.notify_all(); }
    }); });
    let (mut is, until) = (READY.0.lock(), Instant::now() + Duration::from_millis(700));
    while !*is && !READY.1.wait_until(&mut is, until).timed_out() {}
    *is
}
/// The languages of the user that can be read, best first. A page in another one is noticed by itself.
static LANGUAGES: LazyLock<Vec<String>> = LazyLock::new(|| {
    let all = unsafe { VNRecognizeTextRequest::new().supportedRecognitionLanguagesAndReturnError() }.map(|a| a.iter().map(|s| s.to_string()).collect::<Vec<_>>()).unwrap_or_default();
    let mut out: Vec<String> = vec![];
    for l in NSLocale::preferredLanguages().iter().map(|l| l.to_string()).chain(["en-US".into()]) {
        let same = |a: &&String| **a == l || a.split('-').next() == l.split('-').next();
        // "zh-Hant-TW" is zh-Hant and not the first Chinese one
        if let Some(a) = all.iter().find(|a| l.starts_with(a.as_str())).or_else(|| all.iter().find(same)) && !out.contains(a) { out.push(a.clone()) }
    }
    out
});
fn image(p: &Picture) -> Option<objc2_core_foundation::CFRetained<CGImage>> {
    let data = CGDataProvider::with_cf_data(Some(&CFData::from_bytes(&p.rgb)))?;
    unsafe { CGImage::new(p.w, p.h, 8, 24, p.w * 3, CGColorSpace::new_device_rgb().as_deref(), CGBitmapInfo(0), Some(&data), std::ptr::null(), false, CGColorRenderingIntent::RenderingIntentDefault) }
}
fn recognize(p: &Picture, well: bool) -> std::result::Result<Vec<Vec<Word>>, String> {
    let said = |e: Retained<objc2_foundation::NSError>| e.localizedDescription().to_string();
    let (w, h) = (p.w as f64, p.h as f64);
    let image = image(p).ok_or("the picture is none")?;
    unsafe {
        let ask = VNRecognizeTextRequest::new();
        ask.setRecognitionLevel(if well { VNRequestTextRecognitionLevel::Accurate } else { VNRequestTextRecognitionLevel::Fast });
        ask.setUsesLanguageCorrection(false); // a name or a code stays as it is written
        if well { ask.setRecognitionLanguages(&NSArray::from_retained_slice(&LANGUAGES.iter().map(|l| NSString::from_str(l)).collect::<Vec<_>>())); }
        ask.setAutomaticallyDetectsLanguage(well);
        let handler = VNImageRequestHandler::initWithCGImage_options(VNImageRequestHandler::alloc(), &image, &NSDictionary::new());
        handler.performRequests_error(&NSArray::from_slice(&[AsRef::<VNRequest>::as_ref(&*ask)])).map_err(said)?;
        let mut out = vec![];
        for line in ask.results().iter().flat_map(|r| r.iter()) {
            let Some(best) = line.topCandidates(1).iter().next() else { continue };
            let text = best.string().to_string();
            let (mut words, mut at) = (vec![], 0);
            for part in text.split(char::is_whitespace) {
                let long = part.encode_utf16().count();
                // from the bottom left corner, as shares of the picture
                if long > 0 && let Ok(b) = best.boundingBoxForRange_error(NSRange::new(at, long)) {
                    let (l, r) = (b.topLeft().x.min(b.bottomLeft().x), b.topRight().x.max(b.bottomRight().x));
                    let (t, b) = (b.topLeft().y.max(b.topRight().y), b.bottomLeft().y.min(b.bottomRight().y));
                    words.push((part.to_string(), l * w, (1.0 - t) * h, r * w, (1.0 - b) * h));
                }
                at += long + 1; // every space is one unit
            }
            if !words.is_empty() { out.push(words) }
        }
        Ok(out)
    }
}
/// The lines of text in a picture: lists of (word, left, top, right, bottom).
pub fn read(img: &Picture) -> Result<Vec<Vec<Word>>> {
    if img.w < 3 || img.h < 3 { return Ok(vec![]) } // Vision refuses these
    let (img, well) = (img.clone(), ready());
    let (tx, rx) = channel();
    let _ = std::thread::Builder::new().name("sight".into()).spawn(move || { let _ = tx.send(objc2::rc::autoreleasepool(|_| recognize(&img, well))); });
    match rx.recv_timeout(Duration::from_secs(6)) {
        Ok(r) => r.map_err(Fault::Failed),
        Err(_) => failed("the text recognition of macOS did not answer"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sight::find;
    use objc2_app_kit::{NSBitmapImageRep, NSColor, NSDeviceRGBColorSpace, NSFont, NSFontAttributeName, NSForegroundColorAttributeName, NSGraphicsContext, NSRectFill, NSStringDrawing};
    use objc2_foundation::{NSPoint, NSRect, NSSize};
    use std::time::Instant;

    /// Words on white, as an app would paint them.
    pub(crate) fn page(w: usize, h: usize, size: f64, rows: &[(f64, f64, &str)]) -> Picture {
        unsafe {
            let rep = NSBitmapImageRep::initWithBitmapDataPlanes_pixelsWide_pixelsHigh_bitsPerSample_samplesPerPixel_hasAlpha_isPlanar_colorSpaceName_bytesPerRow_bitsPerPixel(NSBitmapImageRep::alloc(), std::ptr::null_mut(), w as isize, h as isize, 8, 4, true, false, NSDeviceRGBColorSpace, w as isize * 4, 32).unwrap();
            NSGraphicsContext::saveGraphicsState_class();
            NSGraphicsContext::setCurrentContext(NSGraphicsContext::graphicsContextWithBitmapImageRep(&rep).as_deref());
            NSColor::whiteColor().set();
            NSRectFill(NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(w as f64, h as f64)));
            let (font, ink) = (NSFont::systemFontOfSize(size), NSColor::blackColor());
            let look = NSDictionary::from_slices(&[NSFontAttributeName, NSForegroundColorAttributeName], &[AsRef::<objc2::runtime::AnyObject>::as_ref(&*font), AsRef::<objc2::runtime::AnyObject>::as_ref(&*ink)]);
            for (x, y, text) in rows { NSString::from_str(text).drawAtPoint_withAttributes(NSPoint::new(*x, h as f64 - y - size * 1.2), Some(&look)) }
            NSGraphicsContext::restoreGraphicsState_class();
            let px = std::slice::from_raw_parts(rep.bitmapData(), w * h * 4);
            Picture { w, h, rgb: px.as_chunks::<4>().0.iter().flat_map(|p| [p[0], p[1], p[2]]).collect() }
        }
    }
    #[test]
    fn words_are_found_where_they_stand() {
        let p = page(900, 300, 15.0, &[(40.0, 30.0, "Send the report to Marigold"), (500.0, 30.0, "Größe 24,50 €"), (40.0, 200.0, "gold-7X_1l0O.txt")]);
        let lines = recognize(&p, false).unwrap(); // the good way may still be getting ready, and gives the same places
        let spot = |words: &str| *find(&lines, words).first().unwrap_or_else(|| panic!("{words} in {lines:?}"));
        let wide = |text: &str| unsafe { NSString::from_str(text).sizeWithAttributes(Some(&NSDictionary::from_slices(&[NSFontAttributeName], &[AsRef::<objc2::runtime::AnyObject>::as_ref(&*NSFont::systemFontOfSize(15.0))]))) }.width;
        for (from, before, words) in [(40.0, "Send the ", "report"), (40.0, "Send the report to ", "Marigold"), (500.0, "Größe ", "24,50")] {
            let (s, x) = (spot(words), from + wide(before) + wide(words) / 2.0);
            assert!(((s.0 + s.2) / 2.0 - x).abs() < 8.0 && ((s.1 + s.3) / 2.0 - 39.0).abs() < 8.0, "{words}: {s:?}, not {x}");
        }
        assert!(read(&Picture::new(0, 0)).unwrap().is_empty() && read(&Picture::new(200, 100)).unwrap().is_empty());
        assert!(!find(&read(&p).unwrap(), "report").is_empty());
        assert!(!find(&recognize(&word(), false).unwrap(), "TEXT").is_empty(), "what it gets ready with has to be a word");
    }
    /// How long a whole screen takes: cargo test --release -p dive-desk --lib a_whole_screen -- --ignored --nocapture
    #[test]
    #[ignore = "only measures"]
    fn a_whole_screen_of_words() {
        let words = ["invoice", "Tuesday", "meeting", "kitchen", "4,120.50", "delivery", "colour", "Priya", "window", "export"];
        let rows: Vec<(f64, f64, String)> = (0..45).flat_map(|r| (0..4).map(move |c| (30.0 + f64::from(c) * 420.0, 20.0 + f64::from(r) * 24.0, (0..5).map(|w| words[((r * 7 + c * 3 + w) % 10) as usize]).collect::<Vec<_>>().join(" ")))).collect();
        let p = page(1728, 1117, 13.0, &rows.iter().map(|r| (r.0, r.1, r.2.as_str())).collect::<Vec<_>>());
        for well in [false, false, true, true, true] { let begun = Instant::now(); let n = recognize(&p, well).unwrap().iter().map(Vec::len).sum::<usize>(); println!("{n} of 900 words in {:?}, well: {well}", begun.elapsed()) }
        println!("{:?}", recognize(&page(900, 60, 15.0, &[(40.0, 20.0, "Größe 24,50 € gold-7X_1l0O.txt 猫が好き")]), true).unwrap());
    }
}
