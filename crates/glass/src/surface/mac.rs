//! A Mac: CoreGraphics and CoreText draw, Core Animation lays the pictures over all windows.
//! Windows and layers belong to the main thread there. The thread that draws makes the pictures, and hands over once for each frame all that is to change.
use std::cell::RefCell;
use std::collections::HashMap;
use std::mem::ManuallyDrop;
use std::ptr::{NonNull, null};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::time::Duration;

use dive_mac::{later, main_thread::runs};
use dive_types::{Area, Picture};
use objc2::rc::{Retained, autoreleasepool};
use objc2::runtime::{AnyObject, NSObjectProtocol};
use objc2::{AnyThread, DefinedClass, MainThreadMarker, MainThreadOnly, class, define_class, msg_send, sel};
use objc2_app_kit::{NSBackingStoreType, NSColor, NSColorSpace, NSCursor, NSEvent, NSFont, NSPanel, NSScreen, NSTrackingArea, NSTrackingAreaOptions, NSView, NSWindowAnimationBehavior, NSWindowCollectionBehavior, NSWindowStyleMask, NSWorkspace};
use objc2_core_foundation::{CFAbsoluteTimeGetCurrent, CFArray, CFAttributedString, CFBoolean, CFData, CFDictionary, CFIndex, CFNumber, CFRange, CFRetained, CFString, CFTimeZone, CFType, CGAffineTransform, CGFloat, CGPoint, CGRect, CGSize};
use objc2_core_graphics::*;
use objc2_core_text::*;
use objc2_foundation::{NSObject, NSQualityOfService, NSRunLoop, NSRunLoopCommonModes, NSString, NSThread};
use objc2_quartz_core::{CADisplayLink, CALayer, CATransaction};
use parking_lot::{Condvar, Mutex};

use super::{Act, Color, Next, PLAIN_FONT, Photo, SEMIBOLD, Turns, tools};
use crate::sketch::{Area as Rect, Spot};

/// What went wrong, for the log.
#[derive(Clone, Debug)]
pub struct Error(&'static str);
impl Error {
    pub fn empty() -> Self { Self("it was not there") }
}
impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { f.write_str(self.0) }
}
impl std::error::Error for Error {}
pub type Result<T> = std::result::Result<T, Error>;

// --- tools --------------------------------------------------------------------
/// The drawing tools, one set for all threads.
pub struct Tools {
    faces: Mutex<HashMap<(u32, u32, bool), Arc<Face>>>,
    fonts: Mutex<HashMap<(String, u32, u32, bool), Arc<Face>>>,
    /// General Sans, medium and semibold
    own: Option<[CFRetained<CTFontDescriptor>; 2]>,
    /// fonts that are not installed, by the name they are asked for with
    more: Mutex<HashMap<String, CFRetained<CTFontDescriptor>>>,
    colors: CFRetained<CGColorSpace>,
}
// SAFETY: fonts, their descriptions, lines and color spaces never change once they are made, and Apple allows using them from any thread.
unsafe impl Send for Tools {}
unsafe impl Sync for Tools {}
/// A font at a size: how far letters reach above and below their line.
pub struct Face {
    font: CFRetained<CTFont>,
    pub ascent: f64,
    pub descent: f64,
    /// it should be bold, and the font has no bold letters
    thin: bool,
}
// SAFETY: as above
unsafe impl Send for Face {}
unsafe impl Sync for Face {}
impl Face {
    fn new(font: CFRetained<CTFont>, thin: bool) -> Arc<Self> {
        let (ascent, descent) = unsafe { (font.ascent(), font.descent()) };
        Arc::new(Self { font, ascent, descent, thin })
    }
    pub fn height(&self) -> f64 {
        self.ascent + self.descent
    }
}
/// How far letters lean that have no leaning ones of their own: 20 degrees, as Windows does it.
const LEAN: CGAffineTransform = CGAffineTransform { a: 1.0, b: 0.0, c: 0.363_97, d: 1.0, tx: 0.0, ty: 0.0 };

impl Tools {
    pub(super) fn new() -> Result<Self> {
        let colors = unsafe { CGColorSpace::with_name(Some(kCGColorSpaceSRGB)) }.ok_or(Error("no colors"))?;
        Ok(Self { faces: Default::default(), fonts: Default::default(), own: general_sans(), more: Default::default(), colors })
    }
    /// The font of Dive, or that of macOS.
    pub fn face(&self, px: f64, weight: u32, plain: bool) -> Result<Arc<Face>> {
        let own = self.own.as_ref().filter(|_| !plain && !PLAIN_FONT.get());
        let key = ((px * 16.0) as u32, weight, own.is_none());
        if let Some(f) = self.faces.lock().get(&key) {
            return Ok(f.clone());
        }
        let font = match own {
            Some(two) => unsafe { CTFont::with_font_descriptor(&two[usize::from(weight >= SEMIBOLD)], px, null()) },
            None => system(px, weight),
        };
        let face = Face::new(font, false);
        self.faces.lock().insert(key, face.clone());
        Ok(face)
    }
    /// Takes in a font from the bytes of its file, for as long as Dive runs. Nothing is installed.
    pub fn add(&self, name: &str, file: Vec<u8>) -> Result<()> {
        let font = loaded(&file).ok_or(Error("this file is no font"))?;
        self.more.lock().insert(name.to_lowercase(), font);
        Ok(())
    }
    /// A font of this Mac by its name, or None when there is none of that name.
    pub fn font(&self, name: &str, px: f64, weight: u32, italic: bool) -> Result<Option<Arc<Face>>> {
        let key = (name.to_lowercase(), (px * 16.0) as u32, weight, italic);
        if let Some(f) = self.fonts.lock().get(&key) {
            return Ok(Some(f.clone()));
        }
        let from = match installed(name) {
            Some(family) => unsafe { CTFontDescriptor::with_attributes(CFDictionary::from_slices(&[kCTFontFamilyNameAttribute], &[&*family]).as_opaque()) },
            None => match self.more.lock().get(&key.0) { Some(f) => f.clone(), None => return Ok(None) },
        };
        let straight = unsafe { CTFont::with_font_descriptor(&from, px, null()) };
        let (bold, lean) = (CTFontSymbolicTraits::TraitBold, CTFontSymbolicTraits::TraitItalic);
        let heavy = weight >= SEMIBOLD;
        let as_asked = |want: CTFontSymbolicTraits| unsafe { straight.copy_with_symbolic_traits(px, null(), want, bold | lean) }.filter(|f| unsafe { f.symbolic_traits() } & (bold | lean) == want);
        let want = |b: bool, l: bool| (if b { bold } else { CTFontSymbolicTraits(0) }) | (if l { lean } else { CTFontSymbolicTraits(0) });
        // what the font does not have is made from what it has
        let face = if let Some(f) = as_asked(want(heavy, italic)) {
            Face::new(f, false)
        } else {
            let (some, thin) = match as_asked(want(heavy, false)) { Some(f) => (f, false), None => { let has = unsafe { straight.symbolic_traits() }.contains(bold); (straight.clone(), heavy && !has) } };
            Face::new(if italic { unsafe { some.copy_with_attributes(px, &LEAN, None) } } else { some }, thin)
        };
        self.fonts.lock().insert(key, face.clone());
        Ok(Some(face))
    }
    /// The font of Dive leaning over. It has no such letters of its own.
    pub fn slanted(&self, px: f64, weight: u32) -> Result<Arc<Face>> {
        let key = (String::new(), (px * 16.0) as u32, weight, true);
        if let Some(f) = self.fonts.lock().get(&key) {
            return Ok(f.clone());
        }
        let straight = self.face(px, weight, false)?;
        let face = Face::new(unsafe { straight.font.copy_with_attributes(px, &LEAN, None) }, false);
        self.fonts.lock().insert(key, face.clone());
        Ok(face)
    }
    /// Where each letter of a line ends: how many characters there are up to it, and how far from the start. What is drawn as one, such as an emoji, is one step.
    pub fn steps(&self, face: &Face, text: &str) -> Result<Vec<(usize, f64)>> {
        if text.is_empty() {
            return Ok(vec![]);
        }
        let line = self.line(face, text)?.0;
        // how wide what begins at each unit of the text is, or None where nothing begins
        let mut from: Vec<Option<f64>> = vec![None; text.encode_utf16().count()];
        for r in runs_of(&line) {
            let many = unsafe { r.glyph_count() } as usize;
            let (mut at, mut wide): (Vec<CFIndex>, Vec<CGSize>) = (vec![0; many], vec![CGSize::default(); many]);
            if let (Some(a), Some(w)) = (NonNull::new(at.as_mut_ptr()), NonNull::new(wide.as_mut_ptr())) {
                unsafe { r.string_indices(CFRange { location: 0, length: 0 }, a); r.advances(CFRange { location: 0, length: 0 }, w) };
            }
            for (i, w) in at.into_iter().zip(wide) { if let Some(f) = from.get_mut(i as usize) { *f = Some(f.unwrap_or(0.0) + w.width) } }
        }
        let whole = CFString::from_str(text);
        let (mut out, mut x, mut units): (Vec<(usize, f64)>, f64, usize) = (vec![], 0.0, 0);
        for (n, c) in text.chars().enumerate() {
            // an accent belongs to its letter, even where the font has it apart
            let begins = from[units].is_some() && unsafe { whole.range_of_composed_characters_at_index(units as CFIndex) }.location == units as CFIndex;
            if begins && n > 0 { out.push((n, x)) }
            x += (units..units + c.len_utf16()).filter_map(|i| from[i]).sum::<f64>();
            units += c.len_utf16();
        }
        out.push((text.chars().count(), x));
        Ok(out)
    }
    /// One line of words and how wide it is.
    pub fn line(&self, face: &Face, text: &str) -> Result<(CFRetained<CTLine>, f64)> {
        unsafe {
            let (yes, thicker) = (CFBoolean::new(true), CFNumber::new_f64(-3.0));
            let (mut names, mut values): (Vec<&CFString>, Vec<&CFType>) = (vec![kCTFontAttributeName, kCTForegroundColorFromContextAttributeName], vec![&face.font, yes]);
            if face.thin { names.push(kCTStrokeWidthAttributeName); values.push(&thicker) }
            let how = CFDictionary::from_slices(&names, &values);
            let words = CFAttributedString::new(None, Some(&CFString::from_str(text)), Some(how.as_opaque())).ok_or(Error("no line"))?;
            let line = CTLine::with_attributed_string(&words);
            let wide = line.typographic_bounds(std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut());
            Ok((line, wide))
        }
    }
    pub fn wide(&self, face: &Face, text: &str) -> f64 {
        self.line(face, text).map_or(0.0, |l| l.1)
    }
    /// Many lines as one, drawn at once.
    fn paths(&self, lines: &[&[Spot]]) -> Line {
        let path = CGMutablePath::new();
        for l in lines.iter().filter(|l| !l.is_empty()) {
            // a point is drawn as a very short line, because nothing at all has no round ends
            let all: Vec<CGPoint> = l[..1].iter().map(|p| v(*p)).chain(l[1..].iter().map(|p| if *p == l[0] { v((p.0, p.1 + 0.01)) } else { v(*p) })).collect();
            unsafe { CGMutablePath::add_lines(Some(&path), null(), all.as_ptr(), all.len()) };
        }
        Line::new(path, false)
    }
    fn path(&self, points: &[Spot], close: bool) -> Line {
        let (path, all) = (CGMutablePath::new(), points.iter().map(|p| v(*p)).collect::<Vec<_>>());
        unsafe { CGMutablePath::add_lines(Some(&path), null(), all.as_ptr(), all.len()) };
        if close { CGMutablePath::close_subpath(Some(&path)) }
        Line::new(path, false)
    }
}

fn v(p: Spot) -> CGPoint {
    CGPoint { x: p.0, y: p.1 }
}
/// The font of macOS. NSFont and CTFont are the same thing under two names.
fn system(px: f64, weight: u32) -> CFRetained<CTFont> {
    let weight = match weight { ..450 => 0.0, 450..550 => 0.23, 550..650 => 0.3, _ => 0.4 };
    let font = NSFont::systemFontOfSize_weight(px, weight);
    unsafe { CFRetained::retain(NonNull::from(&*font).cast::<CTFont>()) }
}
/// General Sans from the folder of the interface. It comes packed for the web, and CoreText unpacks it.
fn general_sans() -> Option<[CFRetained<CTFontDescriptor>; 2]> {
    let one = |n: &str| loaded(&std::fs::read(dive_types::home().join(format!("ui/fonts/general-sans-{n}.woff2"))).ok()?);
    Some([one("500")?, one("600")?])
}
/// The font in this file. Letters it does not have come from the font of macOS.
fn loaded(file: &[u8]) -> Option<CFRetained<CTFontDescriptor>> {
    unsafe {
        let font = CTFontManagerCreateFontDescriptorFromData(&CFData::from_bytes(file))?;
        let others = CFArray::from_objects(&[&*system(12.0, super::REGULAR).font_descriptor()]);
        Some(font.copy_with_attributes(CFDictionary::from_slices(&[kCTFontCascadeListAttribute], &[&*others]).as_opaque()))
    }
}
/// How this Mac writes the name of a font family, if it has it.
fn installed(name: &str) -> Option<CFRetained<CFString>> {
    let (all, name) = (unsafe { CTFontManagerCopyAvailableFontFamilyNames() }, name.to_lowercase());
    // SAFETY: Apple documents it as an array of strings.
    let all = unsafe { CFRetained::cast_unchecked::<CFArray<CFString>>(all) };
    all.iter().find(|n| n.to_string().to_lowercase() == name)
}
fn runs_of(line: &CTLine) -> Vec<CFRetained<CTRun>> {
    // SAFETY: Apple documents it as an array of runs.
    unsafe { CFRetained::cast_unchecked::<CFArray<CTRun>>(line.glyph_runs()) }.iter().collect()
}

// --- painting -----------------------------------------------------------------
/// A brush on some picture: everything is multiplied by k, then moved by x and y.
pub struct Paint {
    to: CFRetained<CGContext>,
    pub tools: Arc<Tools>,
    pub opacity: f64,
}
/// A line drawn once and used for its edge, its color and its filling.
pub struct Line {
    path: CFRetained<CGPath>,
    letters: bool,
}
impl Line {
    fn new(path: CFRetained<CGMutablePath>, letters: bool) -> Self {
        // SAFETY: one that can still be changed is a path too, and nobody changes it any more.
        Self { path: unsafe { CFRetained::cast_unchecked(path) }, letters }
    }
}

impl Paint {
    /// d: how many real pixels there are to a point. x, y: the place that is at the top left corner.
    fn new(to: CFRetained<CGContext>, high: usize, d: f64, x: f64, y: f64) -> Result<Self> {
        let (tools, c) = (tools()?, Some(&*to));
        // CoreGraphics counts from the bottom, Dive from the top
        CGContext::concat_ctm(c, CGAffineTransform { a: d, b: 0.0, c: 0.0, d: -d, tx: -x * d, ty: high as f64 + y * d });
        CGContext::set_text_matrix(c, CGAffineTransform { a: 1.0, b: 0.0, c: 0.0, d: -1.0, tx: 0.0, ty: 0.0 });
        CGContext::set_should_smooth_fonts(c, false);
        CGContext::set_should_subpixel_position_fonts(c, true);
        CGContext::set_should_subpixel_quantize_fonts(c, false);
        CGContext::set_fill_color_space(c, Some(&tools.colors));
        CGContext::set_stroke_color_space(c, Some(&tools.colors));
        CGContext::set_line_cap(c, CGLineCap::Round);
        CGContext::set_line_join(c, CGLineJoin::Round);
        Ok(Self { to, tools, opacity: 1.0 })
    }
    fn on(&self) -> Option<&CGContext> { Some(&self.to) }
    /// What is changed about the canvas meanwhile is as before afterwards.
    fn aside<T>(&self, paint: impl FnOnce(Option<&CGContext>) -> T) -> T {
        CGContext::save_g_state(self.on());
        let done = paint(self.on());
        CGContext::restore_g_state(self.on());
        done
    }
    /// Paints with another origin and scale, then goes back.
    pub fn within<T>(&self, x: f64, y: f64, k: f64, opacity: f64, paint: impl FnOnce(&Paint) -> Result<T>) -> Result<T> {
        let p = Paint { to: self.to.clone(), tools: self.tools.clone(), opacity: self.opacity * opacity };
        self.aside(|c| {
            CGContext::concat_ctm(c, CGAffineTransform { a: k, b: 0.0, c: 0.0, d: k, tx: x, ty: y });
            paint(&p)
        })
    }
    fn parts(&self, c: Color) -> [CGFloat; 4] {
        let f = |v: u8| v as f64 / 255.0;
        [f(c.0), f(c.1), f(c.2), f(c.3) * self.opacity.clamp(0.0, 1.0)]
    }
    fn ink(&self, c: Color) { unsafe { CGContext::set_fill_color(self.on(), self.parts(c).as_ptr()) } }
    fn pen(&self, c: Color, wide: f64) {
        unsafe { CGContext::set_stroke_color(self.on(), self.parts(c).as_ptr()) };
        CGContext::set_line_width(self.on(), wide);
    }
    pub fn path(&self, points: &[Spot], close: bool) -> Result<Line> {
        Ok(self.tools.path(points, close))
    }
    pub fn paths(&self, lines: &[&[Spot]]) -> Result<Line> {
        Ok(self.tools.paths(lines))
    }
    pub fn stroke(&self, line: &Line, c: Color, wide: f64) -> Result<()> {
        self.pen(c, wide);
        CGContext::add_path(self.on(), Some(&line.path));
        CGContext::stroke_path(self.on());
        Ok(())
    }
    pub fn fill(&self, line: &Line, c: Color) -> Result<()> {
        self.ink(c);
        CGContext::add_path(self.on(), Some(&line.path));
        // where a line crosses itself the inside is empty, as with Direct2D. The strokes of a letter may lie over each other
        if line.letters { CGContext::fill_path(self.on()) } else { CGContext::eo_fill_path(self.on()) }
        Ok(())
    }
    pub fn rect(&self, a: Rect, c: Color) -> Result<()> {
        if a.2 > a.0 && a.3 > a.1 {
            self.ink(c);
            CGContext::fill_rect(self.on(), rect(a));
        }
        Ok(())
    }
    pub fn rounded(&self, a: Rect, q: f64, inside: Option<Color>, pen: Option<(Color, f64)>) -> Result<()> {
        let Some(shape) = round(a, q) else { return Ok(()) };
        if let Some(c) = inside { self.fill(&shape, c)? }
        if let Some((c, wide)) = pen { self.stroke(&shape, c, wide)? }
        Ok(())
    }
    pub fn circle(&self, at: Spot, r: f64, inside: Option<Color>, pen: Option<(Color, f64)>) -> Result<()> {
        if r <= 0.0 { return Ok(()) }
        let all = rect((at.0 - r, at.1 - r, at.0 + r, at.1 + r));
        if let Some(c) = inside {
            self.ink(c);
            CGContext::fill_ellipse_in_rect(self.on(), all);
        }
        if let Some((c, wide)) = pen {
            self.pen(c, wide);
            CGContext::stroke_ellipse_in_rect(self.on(), all);
        }
        Ok(())
    }
    /// A photo, as large as this place.
    pub fn photo(&self, photo: &Photo, a: Rect) -> Result<()> {
        let image = image(&photo.bits, photo.w as usize, photo.h as usize, &self.tools.colors).ok_or(Error("no picture"))?;
        self.aside(|c| {
            CGContext::set_alpha(c, self.opacity.clamp(0.0, 1.0));
            CGContext::set_interpolation_quality(c, CGInterpolationQuality::Medium);
            // pictures stand on their feet only where the origin is at the bottom
            CGContext::concat_ctm(c, CGAffineTransform { a: 1.0, b: 0.0, c: 0.0, d: -1.0, tx: a.0, ty: a.3 });
            CGContext::draw_image(c, rect((0.0, 0.0, a.2 - a.0, a.3 - a.1)), Some(&image));
        });
        Ok(())
    }
    /// One line of words around x, standing on the line y.
    pub fn say(&self, face: &Face, text: &str, x: f64, y: f64, c: Color) -> Result<()> {
        let (line, wide) = self.tools.line(face, text)?;
        self.words(&line, x - wide / 2.0, y, c);
        Ok(())
    }
    /// One line of words that begins at x and stands on the line y.
    pub fn write(&self, face: &Face, text: &str, x: f64, y: f64, c: Color) -> Result<()> {
        self.words(&self.tools.line(face, text)?.0, x, y, c);
        Ok(())
    }
    fn words(&self, line: &CTLine, x: f64, y: f64, c: Color) {
        self.aside(|to| {
            // an emoji has colors of its own, so what is to be faint is said apart from the color
            let [r, g, b, a] = self.parts(c);
            CGContext::set_alpha(to, a);
            unsafe { CGContext::set_fill_color(to, [r, g, b, 1.0].as_ptr()); CGContext::set_stroke_color(to, [r, g, b, 1.0].as_ptr()) };
            CGContext::set_text_position(to, x, y);
            unsafe { line.draw(&self.to) };
        });
    }
    /// What is painted meanwhile shows only inside of this.
    pub fn clip<T>(&self, a: Rect, paint: impl FnOnce(&Paint) -> Result<T>) -> Result<T> {
        self.aside(|c| {
            CGContext::clip_to_rect(c, rect((a.0, a.1, a.2.max(a.0), a.3.max(a.1))));
            paint(self)
        })
    }
    /// A dashed frame with round corners.
    pub fn dashes(&self, a: Rect, q: f64, c: Color, wide: f64) -> Result<()> {
        let Some(shape) = round(a, q) else { return Ok(()) };
        let long = [2.6 * wide, 3.2 * wide];
        self.aside(|to| {
            unsafe { CGContext::set_line_dash(to, 0.0, long.as_ptr(), long.len()) };
            self.stroke(&shape, c, wide)
        })
    }
    /// The outlines of one line of words that begins at x and stands on the line y.
    pub fn outline(&self, face: &Face, text: &str, x: f64, y: f64) -> Result<Vec<Line>> {
        let line = self.tools.line(face, text)?.0;
        Ok(runs_of(&line).iter().filter_map(|r| letters(r, x, y)).collect())
    }
}
/// The outlines of letters that follow each other in one font. None for an emoji, which is a picture.
fn letters(r: &CTRun, x: f64, y: f64) -> Option<Line> {
    unsafe {
        let how = CFRetained::cast_unchecked::<CFDictionary<CFString, CFType>>(r.attributes());
        let font = how.get(kCTFontAttributeName)?.downcast::<CTFont>().ok()?;
        let many = r.glyph_count() as usize;
        let (mut which, mut at): (Vec<CGGlyph>, Vec<CGPoint>) = (vec![0; many], vec![CGPoint::default(); many]);
        let all = CFRange { location: 0, length: 0 };
        r.glyphs(all, NonNull::new(which.as_mut_ptr())?);
        r.positions(all, NonNull::new(at.as_mut_ptr())?);
        let path = CGMutablePath::new();
        for (g, p) in which.into_iter().zip(at) {
            let there = CGAffineTransform { a: 1.0, b: 0.0, c: 0.0, d: -1.0, tx: x + p.x, ty: y - p.y };
            if let Some(one) = font.path_for_glyph(g, &there) { CGMutablePath::add_path(Some(&path), null(), Some(&one)) }
        }
        (!CGPath::is_empty(Some(&path))).then(|| Line::new(path, true))
    }
}
fn rect(a: Rect) -> CGRect {
    CGRect { origin: CGPoint { x: a.0, y: a.1 }, size: CGSize { width: a.2 - a.0, height: a.3 - a.1 } }
}
/// A frame with round corners. None when there is no room in it. CoreGraphics ends the program when corners are larger than what they belong to.
fn round(a: Rect, q: f64) -> Option<Line> {
    let (w, h) = (a.2 - a.0, a.3 - a.1);
    if !(w >= 0.0 && h >= 0.0) { return None }
    let (x, y) = (q.clamp(0.0, w / 2.0), q.clamp(0.0, h / 2.0));
    Some(Line { path: unsafe { CGPath::with_rounded_rect(rect(a), x, y, null()) }, letters: false })
}
/// blue, green, red and how solid, each a byte
const PIXELS: CGBitmapInfo = CGBitmapInfo(CGImageAlphaInfo::PremultipliedFirst.0 | CGImageByteOrderInfo::Order32Little.0);
fn image(bits: &[u8], w: usize, h: usize, colors: &CGColorSpace) -> Option<CFRetained<CGImage>> {
    let from = CGDataProvider::with_cf_data(Some(&CFData::from_bytes(bits)));
    unsafe { CGImage::new(w, h, 8, 32, w * 4, Some(colors), PIXELS, from.as_deref(), null(), true, CGColorRenderingIntent::RenderingIntentDefault) }
}
/// Something empty to draw on.
fn canvas(w: usize, h: usize) -> Result<CFRetained<CGContext>> {
    unsafe { CGBitmapContextCreate(std::ptr::null_mut(), w, h, 8, 0, Some(&tools()?.colors), PIXELS.0) }.ok_or(Error("no room for a picture"))
}

/// A picture in memory to draw on, without any window.
pub struct Plate {
    to: CFRetained<CGContext>,
    w: usize,
    h: usize,
}
impl Plate {
    pub fn new(of: &Picture) -> Result<Self> {
        let me = Self { to: canvas(of.w, of.h)?, w: of.w, h: of.h };
        me.rows(|row, y| for (to, from) in row.as_chunks_mut::<4>().0.iter_mut().zip(of.rgb[y * of.w * 3..].chunks_exact(3)) { *to = [from[2], from[1], from[0], 255] });
        Ok(me)
    }
    /// Each line of the picture, from the top. CoreGraphics leaves some room behind each.
    fn rows(&self, mut f: impl FnMut(&mut [u8], usize)) {
        let (all, long) = (CGBitmapContextGetData(Some(&self.to)).cast::<u8>(), CGBitmapContextGetBytesPerRow(Some(&self.to)));
        if all.is_null() { return }
        for y in 0..self.h { f(unsafe { std::slice::from_raw_parts_mut(all.add(y * long), self.w * 4) }, y) }
    }
    /// x, y: the place that is at the top left corner of the picture.
    pub fn draw(&self, x: f64, y: f64, paint: impl FnOnce(&Paint) -> Result<()>) -> Result<()> {
        CGContext::save_g_state(Some(&self.to));
        let done = Paint::new(self.to.clone(), self.h, 1.0, x, y).and_then(|p| paint(&p));
        CGContext::restore_g_state(Some(&self.to));
        done
    }
    pub fn picture(&self) -> Picture {
        let mut rgb = Vec::with_capacity(self.w * self.h * 3);
        self.rows(|row, _| rgb.extend(row.as_chunks::<4>().0.iter().flat_map(|p| [p[2], p[1], p[0]])));
        Picture { w: self.w, h: self.h, rgb }
    }
}

// --- on the screen --------------------------------------------------------------
/// All screens as (left, top, right, bottom). The main one comes first, the others from left to right.
pub fn screens() -> Vec<Area> {
    dive_mac::screens::all().into_iter().map(|s| s.area).collect()
}
/// Places are points here, so everything is as large as it is said to be, on every screen. Layers have more pixels than that.
pub fn scale(_: Area) -> f64 { 1.0 }
/// Where the mouse is, and whether its left or right button is down.
pub fn mouse() -> (i32, i32, bool) {
    let p = CGEvent::location(CGEvent::new(None).as_deref());
    let down = |b| CGEventSource::button_state(CGEventSourceStateID::CombinedSessionState, b);
    (p.x.floor() as i32, p.y.floor() as i32, down(CGMouseButton::Left) || down(CGMouseButton::Right))
}
/// The window at a place on the screen. The glass itself lets everything through, so it does not count.
pub fn owner(x: f64, y: f64) -> isize {
    let high = CGDisplayBounds(CGMainDisplayID()).size.height;
    // SAFETY: it only asks the window server, and does so from any thread. Going through the main thread could wait for one that waits for this.
    unsafe { msg_send![class!(NSWindow), windowNumberAtPoint: CGPoint { x: x.floor() + 0.5, y: high - y.floor() - 0.5 }, belowWindowWithWindowNumber: 0isize] }
}
/// Where a window is, or None when it is gone.
pub fn frame(hwnd: isize) -> Option<Area> {
    // the only question that is also answered for a window that is hidden at the moment. The list holds numbers where others hold objects
    let one = [hwnd as usize as *const std::ffi::c_void];
    let all = unsafe { CGWindowListCreateDescriptionFromArray(CFArray::new(None, one.as_ptr().cast_mut(), 1, null()).as_deref()) }?;
    // SAFETY: Apple documents it as an array of dictionaries whose keys are strings.
    let all = unsafe { CFRetained::cast_unchecked::<CFArray<CFDictionary<CFString, CFType>>>(all) };
    let (mut r, w) = (CGRect::default(), all.iter().next()?);
    unsafe { CGRectMakeWithDictionaryRepresentation(w.get(kCGWindowBounds)?.downcast_ref::<CFDictionary>(), &mut r) }.then(|| dive_mac::screens::area(r))
}
/// Changes whenever a key or the mouse was used.
pub fn touched() -> u32 {
    CGEventSource::counter_for_event_type(CGEventSourceStateID::CombinedSessionState, CGEventType(u32::MAX)) // of any kind
}
/// The time of day on this Mac, in minutes since midnight.
pub fn minutes() -> f64 {
    let now = CFAbsoluteTimeGetCurrent();
    let here = CFTimeZone::system().map_or(0.0, |z| z.seconds_from_gmt(now));
    (now + here).rem_euclid(86400.0) / 60.0
}
/// Only Windows tells a program other places than the real ones.
pub fn real_pixels() {}
/// Whether they want no movement: System Settings, Accessibility, Reduce motion.
pub fn calm() -> bool {
    NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceMotion()
}

/// Something that only the main thread touches, held by the thread that draws.
struct Theirs<T: 'static>(Arc<Room<T>>);
struct Room<T: 'static>(RefCell<ManuallyDrop<T>>);
struct Carry<T>(T);
// SAFETY: with() needs the main thread, and what is inside is dropped there.
unsafe impl<T> Send for Room<T> {}
unsafe impl<T> Sync for Room<T> {}
unsafe impl<T> Send for Carry<T> {}
impl<T: Default> Theirs<T> {
    fn new() -> Self { Self(Arc::new(Room(RefCell::new(ManuallyDrop::new(T::default()))))) }
    fn with<R>(&self, _: MainThreadMarker, f: impl FnOnce(&mut T) -> R) -> R { f(&mut self.0.0.borrow_mut()) }
}
impl<T> Clone for Theirs<T> {
    fn clone(&self) -> Self { Self(self.0.clone()) }
}
impl<T: 'static> Drop for Room<T> {
    fn drop(&mut self) {
        // SAFETY: nobody uses it after this.
        let all = Carry(unsafe { ManuallyDrop::take(self.0.get_mut()) });
        later(move |_| drop(all));
    }
}

type Change = Box<dyn FnOnce(MainThreadMarker) + Send>;
/// What is to change on the screen, until it is handed over.
struct Post { all: RefCell<Vec<Change>>, behind: Arc<AtomicBool> }
impl Post {
    fn add(&self, change: impl FnOnce(MainThreadMarker) + Send + 'static) { self.all.borrow_mut().push(Box::new(change)) }
    fn send(&self) {
        let (all, behind) = (self.all.take(), self.behind.clone());
        if all.is_empty() { return }
        behind.store(true, Ordering::Relaxed);
        later(move |m| {
            CATransaction::begin();
            CATransaction::setDisableActions(true); // Core Animation would fade and slide everything on its own
            all.into_iter().for_each(|change| change(m));
            CATransaction::commit();
            behind.store(false, Ordering::Relaxed);
        });
    }
}
impl Drop for Post {
    fn drop(&mut self) { self.send() }
}

/// The way to the screen.
pub struct Device {
    post: Rc<Post>,
}
impl Device {
    pub fn new() -> Result<Self> {
        if !runs() { return Err(Error("nobody runs the main thread, so there are no windows")) }
        Ok(Self { post: Rc::new(Post { all: Default::default(), behind: Default::default() }) })
    }
    /// Shows everything that was changed since the last time, at once.
    pub fn commit(&self) -> Result<()> {
        self.post.send();
        Ok(())
    }
    /// The main thread has not come to the last changes yet.
    fn behind(&self) -> bool { self.post.behind.load(Ordering::Relaxed) }
}

/// Above every other window, also the menus and those of other helpers.
const ABOVE: isize = 1000; // NSScreenSaverWindowLevel
/// A window without any frame that never takes the keyboard, is on every space and over full screens.
fn panel(m: MainThreadMarker, a: Area) -> Retained<NSPanel> {
    let high = CGDisplayBounds(CGMainDisplayID()).size.height;
    let there = CGRect { origin: CGPoint { x: f64::from(a.0), y: high - f64::from(a.3) }, size: CGSize { width: f64::from(a.2 - a.0), height: f64::from(a.3 - a.1) } };
    let p = NSPanel::initWithContentRect_styleMask_backing_defer(NSPanel::alloc(m), there, NSWindowStyleMask::Borderless | NSWindowStyleMask::NonactivatingPanel, NSBackingStoreType::Buffered, false);
    unsafe { p.setReleasedWhenClosed(false) };
    p.setOpaque(false);
    p.setBackgroundColor(Some(&NSColor::clearColor()));
    p.setHasShadow(false);
    p.setColorSpace(Some(&NSColorSpace::sRGBColorSpace())); // that of the pictures. Else each of them is converted for the screen by the processor, now the graphics card does it
    p.setHidesOnDeactivate(false);
    p.setCanHide(false);
    p.setAnimationBehavior(NSWindowAnimationBehavior::None);
    p.setLevel(ABOVE);
    p.setCollectionBehavior(NSWindowCollectionBehavior::CanJoinAllSpaces | NSWindowCollectionBehavior::FullScreenAuxiliary | NSWindowCollectionBehavior::Stationary | NSWindowCollectionBehavior::IgnoresCycle);
    p
}

thread_local! {
    /// what wakes the thread that draws, on that thread
    static HERE: RefCell<Option<Bell>> = const { RefCell::new(None) };
}
define_class!(
    /// The inside of a Button.
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[name = "DiveGlassButton"]
    #[ivars = Option<Bell>]
    struct Press;
    impl Press {
        #[unsafe(method(acceptsFirstMouse:))]
        fn first(&self, _: Option<&NSEvent>) -> bool { true }
        #[unsafe(method(mouseDown:))]
        fn down(&self, _: &NSEvent) {}
        #[unsafe(method(mouseUp:))]
        fn up(&self, _: &NSEvent) { self.pressed() }
        #[unsafe(method(cursorUpdate:))]
        fn cursor(&self, _: &NSEvent) { NSCursor::pointingHandCursor().set() }
        #[unsafe(method(isAccessibilityElement))]
        fn there(&self) -> bool { true }
        #[unsafe(method_id(accessibilityRole))]
        fn role(&self) -> Retained<NSString> { NSString::from_str("AXButton") }
        #[unsafe(method_id(accessibilityLabel))]
        fn label(&self) -> Retained<NSString> { NSString::from_str("Close") }
        #[unsafe(method(accessibilityPerformPress))]
        fn press(&self) -> bool { self.pressed(); true }
    }
);
impl Press {
    fn pressed(&self) {
        if let Some(bell) = self.ivars() { bell.0.pressed.store(true, Ordering::Relaxed); bell.ring() }
    }
}
/// A place on the glass that takes a click, where everything else lets it through. It cannot be seen: what it looks like is drawn on a layer. It never takes the keyboard.
pub struct Button(Theirs<Option<Retained<NSPanel>>>);
impl Button {
    pub fn new(a: Area) -> Result<Self> {
        if !runs() { return Err(Error("nobody runs the main thread, so there are no windows")) }
        let me = Self(Theirs::new());
        let (window, bell) = (me.0.clone(), HERE.with_borrow(Clone::clone));
        later(move |m| {
            let p = panel(m, a);
            p.setBackgroundColor(Some(&NSColor::colorWithSRGBRed_green_blue_alpha(0.0, 0.0, 0.0, 1.0 / 255.0))); // with nothing at all the click would fall through
            let view = Press::alloc(m).set_ivars(bell);
            let view: Retained<Press> = unsafe { msg_send![super(view), initWithFrame: CGRect { origin: CGPoint::default(), size: p.frame().size }] };
            let how = NSTrackingAreaOptions::CursorUpdate | NSTrackingAreaOptions::ActiveAlways | NSTrackingAreaOptions::InVisibleRect;
            let area = unsafe { NSTrackingArea::initWithRect_options_owner_userInfo(NSTrackingArea::alloc(), CGRect::default(), how, Some(&view), None) };
            view.addTrackingArea(&area);
            p.setContentView(Some(&view));
            p.orderFrontRegardless();
            window.with(m, |w| *w = Some(p));
        });
        Ok(me)
    }
    /// Whether it was clicked since the last time.
    pub fn pressed() -> bool {
        HERE.with_borrow(|b| b.as_ref().is_some_and(|b| b.0.pressed.swap(false, Ordering::Relaxed)))
    }
}
impl Drop for Button {
    fn drop(&mut self) {
        let window = self.0.clone();
        later(move |m| if let Some(w) = window.with(m, Option::take) { w.close() });
    }
}

/// A see-through window above all others. The mouse goes through it, it never takes the keyboard, and recordings show it.
/// macOS keeps no picture for it, so its size costs nothing: only its layers do. It shows a window on one screen only, so a sheet over several of them has a window on each.
pub struct Sheet {
    pub area: Area,
    on: Vec<Area>,
    panes: Theirs<Vec<Pane>>,
    number: Arc<AtomicIsize>,
    post: Rc<Post>,
}
struct Pane { window: Retained<NSPanel>, root: Retained<CALayer> }
impl Sheet {
    pub fn new(dev: &Device, area: Area) -> Result<Self> {
        let mut on: Vec<Area> = screens().into_iter().map(|s| (s.0.max(area.0), s.1.max(area.1), s.2.min(area.2), s.3.min(area.3))).filter(|a| a.0 < a.2 && a.1 < a.3).collect();
        if on.is_empty() { on.push(area) }
        let me = Self { area, on: on.clone(), panes: Theirs::new(), number: Default::default(), post: dev.post.clone() };
        let (panes, number) = (me.panes.clone(), me.number.clone());
        dev.post.add(move |m| {
            let made: Vec<Pane> = on.into_iter().map(|a| {
                let (window, root) = (panel(m, a), CALayer::new());
                window.setTitle(&NSString::from_str("Dive"));
                window.setIgnoresMouseEvents(true);
                let all = CGRect { origin: CGPoint::default(), size: window.frame().size };
                root.setGeometryFlipped(true); // places are counted from the top. AppKit takes that back on the layer of a view, so it is one of its own
                root.setFrame(all);
                let (view, under) = (NSView::initWithFrame(NSView::alloc(m), all), CALayer::new());
                under.addSublayer(&root);
                view.setLayer(Some(&under));
                view.setWantsLayer(true);
                window.setContentView(Some(&view));
                window.orderFrontRegardless();
                Pane { window, root }
            }).collect();
            number.store(made.first().map_or(0, |p| p.window.windowNumber()), Ordering::Relaxed);
            panes.with(m, |p| *p = made);
        });
        Ok(me)
    }
    /// The number of its window, or 0 until it is on the screen.
    pub fn hwnd(&self) -> isize {
        self.number.load(Ordering::Relaxed)
    }
}
impl Drop for Sheet {
    fn drop(&mut self) {
        let panes = self.panes.clone();
        self.post.add(move |m| panes.with(m, |all| for p in all.drain(..) { p.window.close() }));
    }
}

/// A piece of picture on a sheet. Moving and fading it does not draw it again.
pub struct Layer {
    /// one for each window of its sheet
    looks: Theirs<Vec<Retained<CALayer>>>,
    post: Rc<Post>,
    /// what it shows, in the pixels of whoever draws
    pub area: Area,
    /// how many real pixels it has for each point
    d: f64,
    at: (f64, f64),
    opacity: f32,
}
impl Layer {
    /// above: the layer right below the new one. None: it goes below all.
    pub fn new(dev: &Device, sheet: &Sheet, area: Area, above: Option<&Layer>) -> Result<Self> {
        let d = dive_mac::screens::all().iter().map(|s| s.scale).fold(1.0, f64::max); // as sharp as the sharpest screen, so it can be moved to any of them
        let me = Self { looks: Theirs::new(), post: dev.post.clone(), area, d, at: (f64::NAN, 0.0), opacity: 1.0 };
        let (looks, panes, below) = (me.looks.clone(), sheet.panes.clone(), above.map(|l| l.looks.clone()));
        let size = CGSize { width: f64::from((area.2 - area.0).max(1)), height: f64::from((area.3 - area.1).max(1)) };
        dev.post.add(move |m| {
            let made: Vec<_> = panes.with(m, |all| all.iter().enumerate().map(|(i, p)| {
                let l = CALayer::new();
                l.setAnchorPoint(CGPoint::default());
                l.setBounds(CGRect { origin: CGPoint::default(), size });
                l.setContentsScale(d);
                match below.as_ref().and_then(|b| b.with(m, |b| b.get(i).cloned())) {
                    Some(b) => p.root.insertSublayer_above(&l, Some(&b)),
                    None => p.root.insertSublayer_atIndex(&l, 0),
                }
                l
            }).collect());
            looks.with(m, |l| *l = made);
        });
        Ok(me)
    }
    /// Draws all of it again.
    pub fn draw(&self, paint: impl FnOnce(&Paint) -> Result<()>) -> Result<()> {
        let many = |a: i32, b: i32| (f64::from((b - a).max(1)) * self.d).round() as usize;
        let (w, h) = (many(self.area.0, self.area.2), many(self.area.1, self.area.3));
        let to = canvas(w, h)?;
        paint(&Paint::new(to.clone(), h, self.d, f64::from(self.area.0), f64::from(self.area.1))?)?;
        let (picture, looks) = (Carry(CGBitmapContextCreateImage(Some(&to)).ok_or(Error("no picture"))?), self.looks.clone());
        self.post.add(move |m| {
            let picture = picture;
            let picture: &AnyObject = picture.0.as_ref();
            looks.with(m, |all| for l in all { unsafe { l.setContents(Some(picture)) } });
        });
        Ok(())
    }
    /// Its area moved by that much, on that sheet. Says whether anything is different.
    pub fn place(&mut self, sheet: &Sheet, dx: f64, dy: f64, opacity: f64) -> Result<bool> {
        let whole = |v: f64| (v * self.d).round() / self.d; // on real pixels, or letters would be blurred
        self.glide(sheet, whole(dx), whole(dy), opacity)
    }
    /// The same between two pixels, for something that moves so slowly that whole ones would be seen.
    pub fn glide(&mut self, sheet: &Sheet, dx: f64, dy: f64, opacity: f64) -> Result<bool> {
        let at = (f64::from(self.area.0) + dx, f64::from(self.area.1) + dy);
        let (moved, faded) = (at != self.at, opacity as f32 != self.opacity);
        if moved || faded {
            let (looks, on) = (self.looks.clone(), sheet.on.clone());
            self.post.add(move |m| looks.with(m, |all| for (l, s) in all.iter().zip(on) {
                if moved { l.setPosition(CGPoint { x: at.0 - f64::from(s.0), y: at.1 - f64::from(s.1) }) }
                if faded { l.setOpacity(opacity as f32) }
            }));
        }
        (self.at, self.opacity) = (at, opacity as f32);
        Ok(moved || faded)
    }
    pub fn remove(self, _: &Sheet) {
        let looks = self.looks.clone();
        self.post.add(move |m| looks.with(m, |all| for l in all.drain(..) { l.removeFromSuperlayer() }));
    }
}

// --- the thread that draws --------------------------------------------------------
/// Wakes the thread that draws. It sleeps for as long as nothing changes.
#[derive(Clone)]
pub struct Bell(Arc<Ring>);
#[derive(Default)]
struct Ring {
    told: Mutex<Told>,
    wake: Condvar,
    over: AtomicBool,
    pressed: AtomicBool,
}
#[derive(Default)]
struct Told {
    rung: bool,
    /// the screen is ready for the next picture
    frame: bool,
}
impl Bell {
    pub fn new() -> Self {
        Self(Default::default())
    }
    pub fn ring(&self) {
        self.0.told.lock().rung = true;
        self.0.wake.notify_all();
    }
    /// Ends the thread, and takes everything off the screen.
    pub fn end(&self) {
        self.0.over.store(true, Ordering::Relaxed);
        self.ring();
    }
    fn frame(&self) {
        self.0.told.lock().frame = true;
        self.0.wake.notify_all();
    }
    /// Until it rings, or for so many seconds.
    fn wait(&self, most: Option<f64>) {
        let mut told = self.0.told.lock();
        if !told.rung {
            match most { Some(s) => { self.0.wake.wait_for(&mut told, Duration::from_secs_f64(s)); } None => self.0.wake.wait(&mut told) }
        }
        told.rung = false;
    }
    /// Until the screen is ready for the next picture. Says whether it told so in time: a screen that is off does not.
    fn wait_for_frame(&self) -> bool {
        let mut told = self.0.told.lock();
        if !told.frame && !self.0.over.load(Ordering::Relaxed) { self.0.wake.wait_while_for(&mut told, |t| !t.frame && !self.0.over.load(Ordering::Relaxed), Duration::from_millis(100)); }
        told.rung = false; // what it rang for is seen in the step that comes now
        std::mem::take(&mut told.frame)
    }
}
impl Default for Bell {
    fn default() -> Self {
        Self::new()
    }
}

define_class!(
    /// Is told by the screen when it is ready for the next picture.
    #[unsafe(super(NSObject))]
    #[name = "DiveGlassPace"]
    #[ivars = Bell]
    struct Pace;
    unsafe impl NSObjectProtocol for Pace {}
    impl Pace {
        #[unsafe(method(frame:))]
        fn frame(&self, _: &CADisplayLink) { self.ivars().frame() }
    }
);
/// Keeps the pace of the fastest screen for as long as something moves.
struct Beat(Theirs<Option<Retained<CADisplayLink>>>);
impl Beat {
    fn new(bell: &Bell) -> Self {
        let me = Self(Theirs::new());
        let (link, bell) = (me.0.clone(), bell.clone());
        later(move |m| {
            let Some(screen) = NSScreen::screens(m).iter().max_by_key(|s| s.maximumFramesPerSecond()) else { return };
            let pace: Retained<Pace> = unsafe { msg_send![super(Pace::alloc().set_ivars(bell)), init] };
            let made = unsafe { screen.displayLinkWithTarget_selector(&pace, sel!(frame:)) };
            unsafe { made.addToRunLoop_forMode(&NSRunLoop::mainRunLoop(), NSRunLoopCommonModes) };
            link.with(m, |l| *l = Some(made));
        });
        me
    }
}
impl Drop for Beat {
    fn drop(&mut self) {
        let link = self.0.clone();
        later(move |m| if let Some(l) = link.with(m, Option::take) { l.invalidate() });
    }
}

/// Starts the thread that draws. The acts are made on it.
pub fn stage(bell: Bell, acts: Vec<Box<dyn FnOnce() -> Box<dyn Act> + Send>>) {
    let run = move || {
        NSThread::currentThread().setQualityOfService(NSQualityOfService::UserInteractive);
        HERE.set(Some(bell.clone()));
        let (mut turns, mut beat) = (Turns::new(acts), None);
        while !bell.0.over.load(Ordering::Relaxed) {
            if turns.on.dev.as_ref().is_some_and(|d| d.behind()) {
                // the main thread is busy with something long: more pictures would only pile up
                std::thread::sleep(Duration::from_millis(3));
                continue;
            }
            let (next, wait) = autoreleasepool(|_| turns.turn());
            if next == Next::Frame {
                beat.get_or_insert_with(|| Beat::new(&bell));
                if !bell.wait_for_frame() { beat = None }
            } else {
                beat = None;
                bell.wait(wait);
            }
            turns.waited(next);
        }
        turns.forget();
    };
    let _ = std::thread::Builder::new().name("glass".into()).stack_size(512 << 10).spawn(run);
}
