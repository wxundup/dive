//! Pictures of the screen and of windows, through ScreenCaptureKit. They come back with one pixel for each point, because that is how Dive counts places.
//! Without the permission to record the screen they are gray: asking for the picture anyway would make macOS ask the user, in the middle of something else.
use block2::RcBlock;
use dive_mac::{allowed, screens, windows};
use dive_types::{Area, Picture};
use objc2::AnyThread;
use objc2::rc::Retained;
use objc2_core_foundation::{CFData, CFRetained, CGPoint, CGRect, CGSize};
use objc2_core_graphics::{CGDataProvider, CGImage, kCGColorSpaceSRGB};
use objc2_foundation::{NSArray, NSError};
use objc2_screen_capture_kit::{SCContentFilter, SCScreenshotManager, SCShareableContent, SCStreamConfiguration};
use parking_lot::Mutex;
use std::ptr::NonNull;
use std::sync::mpsc::channel;
use std::time::{Duration, Instant};

/// How long macOS may take. It answers in some hundredths of a second, except for the first time.
const LONGEST: Duration = Duration::from_millis(2500);

struct Carry<T>(T);
// SAFETY: these objects never change after macOS made them, and one thread hands them to the next.
unsafe impl<T> Send for Carry<T> {}

/// What of the screen is wanted.
#[derive(Clone, Copy)]
pub enum Of<'a> {
    /// all of it, with Dive
    All,
    /// all of it, as if Dive were not there
    Others,
    /// only these windows, also when others lie over them
    Only(&'a [isize]),
}

/// The screens, programs and windows as ScreenCaptureKit names them. To ask for them takes longer than the picture itself, so they are kept.
static KNOWN: Mutex<Option<(Carry<Retained<SCShareableContent>>, Instant)>> = Mutex::new(None);
/// Only for tests: a program without the permission may still see its own windows.
#[cfg(test)]
pub(crate) static OWN_ONLY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
fn own_only() -> bool {
    #[cfg(test)]
    { OWN_ONLY.load(std::sync::atomic::Ordering::SeqCst) }
    #[cfg(not(test))]
    { false }
}

fn ask() -> Option<Retained<SCShareableContent>> {
    let (tell, told) = channel();
    let heard = RcBlock::new(move |c: *mut SCShareableContent, _: *mut NSError| { let _ = tell.send(unsafe { Retained::retain(c) }.map(Carry)); });
    unsafe {
        if own_only() { SCShareableContent::getCurrentProcessShareableContentWithCompletionHandler(&heard) }
        else { SCShareableContent::getShareableContentExcludingDesktopWindows_onScreenWindowsOnly_completionHandler(false, false, &heard) }
    }
    Some(told.recv_timeout(LONGEST).ok()??.0)
}
/// What is known now, asked anew when `fits` says that something is missing or it is a minute old.
fn known(fits: impl Fn(&SCShareableContent) -> bool) -> Option<Retained<SCShareableContent>> {
    let mut known = KNOWN.lock();
    if let Some((c, at)) = &*known && at.elapsed() < Duration::from_secs(60) && fits(&c.0) { return Some(c.0.clone()) }
    let new = ask()?;
    *known = Some((Carry(new.clone()), Instant::now()));
    Some(new)
}

fn filter(screen: &screens::Screen, of: Of) -> Option<Retained<SCContentFilter>> {
    let me = std::process::id() as i32;
    let has_screen = |c: &SCShareableContent| unsafe { c.displays() }.iter().any(|d| unsafe { d.displayID() } == screen.id);
    let content = match of {
        Of::All => known(has_screen),
        // a window of Dive that came up later has to be known as well
        Of::Others => { let shows = windows::shown().iter().any(|w| w.pid == me); known(|c| has_screen(c) && (!shows || unsafe { c.applications() }.iter().any(|a| unsafe { a.processID() } == me))) }
        Of::Only(all) => known(|c| { let there: Vec<isize> = unsafe { c.windows() }.iter().map(|w| unsafe { w.windowID() } as isize).collect(); has_screen(c) && all.iter().all(|w| there.contains(w)) }),
    }?;
    unsafe {
        let display = content.displays().iter().find(|d| d.displayID() == screen.id)?;
        let new = SCContentFilter::alloc();
        Some(match of {
            Of::All => SCContentFilter::initWithDisplay_excludingWindows(new, &display, &NSArray::new()),
            Of::Others => {
                let ours: Vec<_> = content.applications().iter().filter(|a| a.processID() == me).collect();
                SCContentFilter::initWithDisplay_excludingApplications_exceptingWindows(new, &display, &NSArray::from_retained_slice(&ours), &NSArray::new())
            }
            Of::Only(all) => {
                let these: Vec<_> = content.windows().iter().filter(|w| all.contains(&(w.windowID() as isize))).collect();
                SCContentFilter::initWithDisplay_includingWindows(new, &display, &NSArray::from_retained_slice(&these))
            }
        })
    }
}
fn take(filter: &SCContentFilter, part: Option<CGRect>, w: usize, h: usize) -> Option<Pixels> {
    let how = unsafe { SCStreamConfiguration::new() };
    unsafe {
        how.setWidth(w);
        how.setHeight(h);
        if let Some(part) = part { how.setSourceRect(part) }
        how.setScalesToFit(true);
        how.setPreservesAspectRatio(false);
        how.setShowsCursor(false);
        how.setColorSpaceName(kCGColorSpaceSRGB);
    }
    let (tell, told) = channel();
    let heard = RcBlock::new(move |i: *mut CGImage, _: *mut NSError| { let _ = tell.send(NonNull::new(i).map(|i| Carry(unsafe { CFRetained::retain(i) }))); });
    unsafe { SCScreenshotManager::captureImageWithFilter_configuration_completionHandler(filter, &how, Some(&heard)) };
    Pixels::of(&told.recv_timeout(LONGEST).ok()??.0)
}
/// The bytes of a picture of macOS: blue, green, red and how solid it is, with some to spare at the end of each row.
struct Pixels { w: usize, h: usize, row: usize, data: CFRetained<CFData> }
impl Pixels {
    fn of(i: &CGImage) -> Option<Self> {
        let (w, h, row) = (CGImage::width(Some(i)), CGImage::height(Some(i)), CGImage::bytes_per_row(Some(i)));
        let data = CGDataProvider::data(CGImage::data_provider(Some(i)).as_deref())?;
        (CGImage::bits_per_pixel(Some(i)) == 32 && data.len() >= row * h && row >= w * 4).then_some(Self { w, h, row, data })
    }
    fn rows(&self) -> impl Iterator<Item = &[u8]> {
        // SAFETY: nobody else has this data, so it stays as it is.
        unsafe { self.data.as_bytes_unchecked() }.chunks(self.row).take(self.h).map(|r| &r[..self.w * 4])
    }
}

fn overlap(a: Area, b: Area) -> Option<Area> {
    let o = (a.0.max(b.0), a.1.max(b.1), a.2.min(b.2), a.3.min(b.3));
    (o.0 < o.2 && o.1 < o.3).then_some(o)
}
fn local(at: Area, screen: Area) -> CGRect {
    CGRect { origin: CGPoint { x: f64::from(at.0 - screen.0), y: f64::from(at.1 - screen.1) }, size: CGSize { width: f64::from(at.2 - at.0), height: f64::from(at.3 - at.1) } }
}
fn allowed() -> bool { own_only() || allowed::screen() }

/// A part of the screen. What lies on no screen is dark.
pub fn grab(area: Area, of: Of) -> Picture {
    let (w, h) = ((area.2 - area.0).max(1) as usize, (area.3 - area.1).max(1) as usize);
    let mut out = Picture { w, h, rgb: vec![if allowed() { 32 } else { 128 }; w * h * 3] };
    if !allowed() { return out }
    objc2::rc::autoreleasepool(|_| {
        for s in screens::all() {
            let Some(o) = overlap(area, s.area) else { continue };
            let (ow, oh) = ((o.2 - o.0) as usize, (o.3 - o.1) as usize);
            let Some(p) = filter(&s, of).and_then(|f| take(&f, Some(local(o, s.area)), ow, oh)) else { continue };
            let (l, t) = ((o.0 - area.0) as usize, (o.1 - area.1) as usize);
            paste(&mut out, l, t, &p);
        }
    });
    out
}
/// Blue, green, red and the rest become red, green, blue. A whole screen is shared out over four threads.
fn paste(out: &mut Picture, l: usize, t: usize, p: &Pixels) {
    let (wide, n) = (out.w * 3, p.w.min(out.w - l));
    let rows: Vec<&[u8]> = p.rows().collect();
    let to = &mut out.rgb[t * wide..];
    let part = rows.len().div_ceil(if n * rows.len() < 500_000 { 1 } else { 4 }).max(1);
    std::thread::scope(|s| {
        for (to, rows) in to.chunks_mut(part * wide).zip(rows.chunks(part)) {
            let mut one = move || for (to, from) in to.chunks_mut(wide).zip(rows) {
                for (o, i) in to[l * 3..(l + n) * 3].as_chunks_mut::<3>().0.iter_mut().zip(from.as_chunks::<4>().0) { *o = [i[2], i[1], i[0]] }
            };
            if part >= rows.len() { one() } else { s.spawn(one); }
        }
    });
}
/// A tiny gray copy of a screen without Dive, made by the window server itself.
pub fn small(screen: Area, w: usize, h: usize) -> Option<Vec<u8>> {
    if !allowed() { return None }
    objc2::rc::autoreleasepool(|_| {
        let s = screens::all().into_iter().find(|s| s.area == screen)?;
        let p = filter(&s, Of::Others).and_then(|f| take(&f, None, w, h))?;
        Some(p.rows().flat_map(|r| r.as_chunks::<4>().0).map(crate::screen::gray).collect())
    })
}
/// What a window shows, wherever it lies.
pub fn window(hwnd: isize) -> Option<(Area, Picture)> {
    let at = windows::one(hwnd)?.area;
    if !allowed() || at.2 <= at.0 || at.3 <= at.1 { return None }
    objc2::rc::autoreleasepool(|_| {
        let content = known(|c| unsafe { c.windows() }.iter().any(|w| unsafe { w.windowID() } as isize == hwnd))?;
        let there = unsafe { content.windows() }.iter().find(|w| unsafe { w.windowID() } as isize == hwnd)?;
        let filter = unsafe { SCContentFilter::initWithDesktopIndependentWindow(SCContentFilter::alloc(), &there) };
        let mut out = Picture::new((at.2 - at.0) as usize, (at.3 - at.1) as usize);
        let p = take(&filter, None, out.w, out.h)?;
        paste(&mut out, 0, 0, &p);
        Some((at, out))
    })
}
