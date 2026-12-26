//! A Mac: CoreGraphics draws into pictures in memory, text comes from CoreText.
use super::{Color, Face, Kept, Laid, Line, Piece, Rect, Shot, Type};
use objc2_app_kit::NSFont;
use objc2_core_foundation::{CFArray, CFAttributedString, CFBoolean, CFData, CFDictionary, CFIndex, CFNumber, CFRange, CFRetained, CFString, CFStringTokenizer, CFType, CGAffineTransform, CGFloat, CGPoint, CGRect, CGSize, kCFStringTokenizerUnitLineBreak};
use objc2_core_graphics::*;
use objc2_core_text::*;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::ptr::{NonNull, null, null_mut};
use std::rc::Rc;

/// What went wrong is only for the log.
pub type Result<T> = std::result::Result<T, &'static str>;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Vector2 {
    pub x: f32,
    pub y: f32,
}
impl Vector2 {
    pub const fn new(x: f32, y: f32) -> Vector2 {
        Vector2 { x, y }
    }
}
/// How things are moved, sized and turned, written as Direct2D has it: of two, the first one is done first.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Matrix3x2 {
    pub m11: f32,
    pub m12: f32,
    pub m21: f32,
    pub m22: f32,
    pub m31: f32,
    pub m32: f32,
}
impl Matrix3x2 {
    pub const fn translation(x: f32, y: f32) -> Matrix3x2 {
        Matrix3x2 { m11: 1.0, m12: 0.0, m21: 0.0, m22: 1.0, m31: x, m32: y }
    }
    pub const fn scale(x: f32, y: f32) -> Matrix3x2 {
        Matrix3x2 { m11: x, m12: 0.0, m21: 0.0, m22: y, m31: 0.0, m32: 0.0 }
    }
    pub fn rotation_around(degrees: f32, at: Vector2) -> Matrix3x2 {
        let (sin, cos) = degrees.to_radians().sin_cos();
        Matrix3x2::translation(-at.x, -at.y) * Matrix3x2 { m11: cos, m12: sin, m21: -sin, m22: cos, m31: 0.0, m32: 0.0 } * Matrix3x2::translation(at.x, at.y)
    }
    fn cg(self) -> CGAffineTransform {
        let [a, b, c, d, tx, ty] = [self.m11, self.m12, self.m21, self.m22, self.m31, self.m32].map(f64::from);
        CGAffineTransform { a, b, c, d, tx, ty }
    }
}
impl std::ops::Mul for Matrix3x2 {
    type Output = Matrix3x2;
    fn mul(self, o: Matrix3x2) -> Matrix3x2 {
        Matrix3x2 {
            m11: self.m11 * o.m11 + self.m12 * o.m21,
            m12: self.m11 * o.m12 + self.m12 * o.m22,
            m21: self.m21 * o.m11 + self.m22 * o.m21,
            m22: self.m21 * o.m12 + self.m22 * o.m22,
            m31: self.m31 * o.m11 + self.m32 * o.m21 + o.m31,
            m32: self.m31 * o.m12 + self.m32 * o.m22 + o.m32,
        }
    }
}

/// An outline that is ready to be filled, and whether what lies in it twice is filled too.
#[derive(Clone)]
pub struct Shape(CFRetained<CGPath>, bool);

/// Lines as they are drawn: each with the place in what is set where it begins, and how far down it stands.
pub(super) struct Layout {
    lines: Vec<(CFRetained<CTLine>, usize)>,
    line: f32,
    base: f32,
}
impl Layout {
    /// The place in what is set (UTF-16) that a point is nearest to. y: in the middle of its line.
    pub(super) fn at(&self, x: f32, y: f32) -> usize {
        let Some((line, from)) = self.lines.get((y / self.line).max(0.0) as usize) else { return 0 };
        from + unsafe { line.string_index_for_position(CGPoint { x: f64::from(x), y: 0.0 }) }.max(0) as usize
    }
    /// How far from the left the edge before this place is.
    pub(super) fn edge(&self, at: usize) -> f32 {
        let Some((line, from)) = self.lines.iter().rfind(|l| l.1 <= at) else { return 0.0 };
        unsafe { line.offset_for_string_index((at - from) as CFIndex, null_mut()) as f32 }
    }
}

pub struct Paint {
    /// General Sans, medium and semibold
    own: Option<[CFRetained<CTFontDescriptor>; 2]>,
    fonts: RefCell<HashMap<(Face, u32, bool), CFRetained<CTFont>>>,
    colors: CFRetained<CGColorSpace>,
    pub(super) kept: Kept,
}
/// The font of macOS. NSFont and CTFont are the same thing under two names.
fn system(size: f64, strong: bool) -> CFRetained<CTFont> {
    let font = NSFont::systemFontOfSize_weight(size, if strong { 0.3 } else { 0.0 });
    unsafe { CFRetained::retain(NonNull::from(&*font).cast::<CTFont>()) }
}
/// The two weights of General Sans from the files that belong to Dive. They come packed for the web, and CoreText unpacks them. Letters they do not have come from the font of macOS.
fn general_sans() -> Option<[CFRetained<CTFontDescriptor>; 2]> {
    let one = |weight: &str, strong: bool| unsafe {
        let data = std::fs::read(dive_types::home().join("ui").join("fonts").join(format!("general-sans-{weight}.woff2"))).ok()?;
        let font = CTFontManagerCreateFontDescriptorFromData(&CFData::from_bytes(&data))?;
        let others = CFArray::from_objects(&[&*system(12.0, strong).font_descriptor()]);
        Some(font.copy_with_attributes(CFDictionary::from_slices(&[kCTFontCascadeListAttribute], &[&*others]).as_opaque()))
    };
    Some([one("500", false)?, one("600", true)?])
}
/// The same font with every digit as wide as the others.
fn tabular(font: &CTFont, size: f64) -> CFRetained<CTFont> {
    unsafe {
        let (tag, one) = (CFString::from_str("tnum"), CFNumber::new_i32(1));
        let (names, values): ([&CFString; 2], [&CFType; 2]) = ([kCTFontOpenTypeFeatureTag, kCTFontOpenTypeFeatureValue], [&tag, &one]);
        let all = CFArray::from_objects(&[&*CFDictionary::from_slices(&names, &values)]);
        let more = CTFontDescriptor::with_attributes(CFDictionary::from_slices(&[kCTFontFeatureSettingsAttribute], &[&*all]).as_opaque());
        font.copy_with_attributes(size, null(), Some(&more))
    }
}
fn words(text: &[u16]) -> Result<CFRetained<CFString>> {
    unsafe { CFString::with_characters(None, text.as_ptr(), text.len() as CFIndex) }.ok_or("no text")
}
/// Where lines may end in a text that is not plain English, as the places before which the next one may begin.
fn ends(whole: &CFString, long: usize) -> Vec<bool> {
    let all = CFRange { location: 0, length: long as CFIndex };
    let (mut out, parts) = (vec![false; long + 1], unsafe { CFStringTokenizer::new(None, Some(whole), all, kCFStringTokenizerUnitLineBreak, None) });
    while let Some(parts) = parts.as_ref().filter(|p| p.advance_to_next_token().0 != 0) {
        let r = parts.current_token_range();
        if let Some(end) = out.get_mut((r.location + r.length) as usize) {
            *end = true;
        }
    }
    out
}

impl Paint {
    /// Nothing here is drawn by the graphics card, so soft changes nothing.
    pub fn new(_soft: bool) -> Result<Rc<Paint>> {
        let colors = unsafe { CGColorSpace::with_name(Some(kCGColorSpaceSRGB)) }.ok_or("no colors")?;
        Ok(Rc::new(Paint { own: general_sans(), fonts: Default::default(), colors, kept: Kept::default() }))
    }
    fn font(&self, face: Face, size: f32, digits: bool) -> CFRetained<CTFont> {
        self.fonts.borrow_mut().entry((face, size.to_bits(), digits)).or_insert_with(|| {
            let (size, strong) = (f64::from(size), face == Face::Strong);
            let font = match (face, &self.own) {
                (Face::Mono, _) => unsafe { CTFont::with_name(&CFString::from_static_str("Menlo"), size, null()) },
                (_, Some(own)) => unsafe { CTFont::with_font_descriptor(&own[usize::from(strong)], size, null()) },
                _ => system(size, strong),
            };
            if digits { tabular(&font, size) } else { font }
        }).clone()
    }
    pub(super) fn measure(&self, face: Face) -> Result<(f32, f32)> {
        let font = self.font(face, 100.0, false);
        unsafe { Ok((font.ascent() as f32 / 100.0, font.descent() as f32 / 100.0)) }
    }
    fn line(&self, text: &[u16], t: Type) -> Result<CFRetained<CTLine>> {
        let font = self.font(t.face, t.size, t.tabular);
        unsafe {
            let (names, values): ([&CFString; 2], [&CFType; 2]) = ([kCTFontAttributeName, kCTForegroundColorFromContextAttributeName], [&font, CFBoolean::new(true)]);
            let text = words(text)?;
            let set = CFAttributedString::new(None, Some(&text), Some(CFDictionary::from_slices(&names, &values).as_opaque())).ok_or("no line")?;
            Ok(CTLine::with_attributed_string(&set))
        }
    }
    /// Its letters as CoreText has them, with their widths and where a line may end.
    pub(super) fn letters(&self, text: &[u16], t: Type) -> Result<Vec<Piece>> {
        let (mut out, white) = (vec![], |c: &u16| char::from_u32(u32::from(*c)).is_some_and(char::is_whitespace));
        for (n, part) in text.split(|c| *c == 10).enumerate() {
            if n > 0 {
                out.push(Piece { w: 0.0, len: 1, ends: true, space: true, newline: true });
            }
            if part.is_empty() {
                continue;
            }
            let line = self.line(part, t)?;
            // how wide what begins at each place is, or None where nothing begins
            let mut from: Vec<Option<f64>> = vec![None; part.len()];
            // SAFETY: Apple documents it as an array of runs.
            for r in unsafe { CFRetained::cast_unchecked::<CFArray<CTRun>>(line.glyph_runs()) }.iter() {
                let many = unsafe { r.glyph_count() } as usize;
                let (mut at, mut wide, all): (Vec<CFIndex>, Vec<CGSize>, _) = (vec![0; many], vec![CGSize::default(); many], CFRange { location: 0, length: 0 });
                if let (Some(a), Some(w)) = (NonNull::new(at.as_mut_ptr()), NonNull::new(wide.as_mut_ptr())) {
                    unsafe { r.string_indices(all, a); r.advances(all, w) };
                }
                for (i, w) in at.into_iter().zip(wide) {
                    if let Some(f) = from.get_mut(i as usize) {
                        *f = Some(f.unwrap_or(0.0) + w.width);
                    }
                }
            }
            let plain = part.iter().all(|c| *c < 128);
            let whole = words(part)?;
            let may = if plain { vec![] } else { ends(&whole, part.len()) };
            // an accent belongs to its letter, even where the font has it apart
            let begins = |i: usize| i == 0 || from[i].is_some() && (plain || unsafe { whole.range_of_composed_characters_at_index(i as CFIndex) }.location == i as CFIndex);
            let mut a = 0;
            while a < part.len() {
                let b = (a + 1..part.len()).find(|&i| begins(i)).unwrap_or(part.len());
                let ends = if plain { white(&part[b - 1]) && part.get(b).is_some_and(|c| !white(c)) } else { may[b] };
                out.push(Piece { w: from[a..b].iter().flatten().sum::<f64>() as f32, len: b - a, ends, space: part[a..b].iter().all(white), newline: false });
                a = b;
            }
        }
        Ok(out)
    }
    /// Sets lines that are broken already, and says how wide the widest is.
    pub(super) fn set(&self, shown: &[u16], t: Type, lines: &[Line], line: f32, base: f32) -> Result<(Layout, f32)> {
        let (mut out, mut most) = (vec![], 0.0f64);
        for (n, l) in lines.iter().enumerate() {
            let end = lines.get(n + 1).map_or(shown.len(), |next| next.at - 1);
            let set = self.line(&shown[l.at..end], t)?;
            most = most.max(unsafe { set.typographic_bounds(null_mut(), null_mut(), null_mut()) });
            out.push((set, l.at));
        }
        Ok((Layout { lines: out, line, base }, most as f32))
    }
    /// winding: what lies in it twice is filled too.
    pub fn path(&self, winding: bool, draw: impl FnOnce(&Path)) -> Result<Shape> {
        let p = Path { path: CGMutablePath::new(), open: Cell::new(false), at: Cell::new((0.0, 0.0)) };
        draw(&p);
        // SAFETY: one that can still be changed is a path too, and nobody changes it any more.
        Ok(Shape(unsafe { CFRetained::cast_unchecked(p.path) }, winding))
    }
    /// Something empty to draw on.
    pub(crate) fn sheet(&self, w: u32, h: u32) -> Result<CFRetained<CGContext>> {
        // blue, green, red and how solid, each a byte
        let pixels = CGImageAlphaInfo::PremultipliedFirst.0 | CGImageByteOrderInfo::Order32Little.0;
        unsafe { CGBitmapContextCreate(null_mut(), w as usize, h as usize, 8, 0, Some(&self.colors), pixels) }.ok_or("no room for a picture")
    }
    /// Draws into a picture in memory: the same drawing a window gets, without one.
    pub fn picture(&self, w: u32, h: u32, scale: f32, draw: impl FnOnce(&Canvas)) -> Result<Shot> {
        let to = self.sheet(w, h)?;
        draw(&Canvas::new(self, &to, Vector2::new(0.0, 0.0), scale)?);
        let (all, long) = (CGBitmapContextGetData(Some(&to)).cast::<u8>(), CGBitmapContextGetBytesPerRow(Some(&to)));
        if all.is_null() {
            return Err("no picture");
        }
        let mut bgra = Vec::with_capacity((w * h * 4) as usize);
        for y in 0..h as usize {
            // SAFETY: this many rows of this length are there, each with some room behind it.
            bgra.extend_from_slice(unsafe { std::slice::from_raw_parts(all.add(y * long), w as usize * 4) });
        }
        Ok(Shot { w, h, bgra })
    }
}

/// Outlines, in the words of a canvas.
pub struct Path {
    path: CFRetained<CGMutablePath>,
    open: Cell<bool>,
    at: Cell<(f64, f64)>,
}
impl Path {
    fn to(&self, x: f32, y: f32) -> (f64, f64) {
        self.at.set((f64::from(x), f64::from(y)));
        self.at.get()
    }
    pub fn start(&self, x: f32, y: f32) {
        let (x, y) = self.to(x, y);
        self.open.set(true);
        unsafe { CGMutablePath::move_to_point(Some(&self.path), null(), x, y) }
    }
    pub fn line(&self, x: f32, y: f32) {
        let (x, y) = self.to(x, y);
        unsafe { CGMutablePath::add_line_to_point(Some(&self.path), null(), x, y) }
    }
    pub fn curve(&self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        let ([x1, y1, x2, y2], (x, y)) = ([x1, y1, x2, y2].map(f64::from), self.to(x, y));
        unsafe { CGMutablePath::add_curve_to_point(Some(&self.path), null(), x1, y1, x2, y2, x, y) }
    }
    /// As SVG and Direct2D have it: from where it is to a point, along an ellipse.
    #[allow(clippy::too_many_arguments)]
    pub fn arc(&self, rx: f32, ry: f32, turn: f32, large: bool, sweep: bool, x: f32, y: f32) {
        let ((x0, y0), (x, y)) = (self.at.get(), self.to(x, y));
        let (mut rx, mut ry, (sin, cos)) = (f64::from(rx).abs(), f64::from(ry).abs(), f64::from(turn).to_radians().sin_cos());
        if rx == 0.0 || ry == 0.0 || (x0, y0) == (x, y) {
            return unsafe { CGMutablePath::add_line_to_point(Some(&self.path), null(), x, y) };
        }
        // half the way between both ends, seen along the ellipse. One that is too small to reach grows until it does
        let (dx, dy) = ((x0 - x) / 2.0, (y0 - y) / 2.0);
        let (px, py) = (cos * dx + sin * dy, cos * dy - sin * dx);
        let grown = (px / rx).hypot(py / ry).max(1.0);
        (rx, ry) = (rx * grown, ry * grown);
        // where its middle is, in radii
        let (ux, uy) = (px / rx, py / ry);
        let far = ux * ux + uy * uy;
        let k = ((1.0 - far).max(0.0) / far).sqrt() * if large == sweep { -1.0 } else { 1.0 };
        let (mx, my) = (k * uy, -k * ux);
        let (from, to) = ((uy - my).atan2(ux - mx), (-uy - my).atan2(-ux - mx));
        let tau = std::f64::consts::TAU;
        let by = if sweep { (to - from).rem_euclid(tau) } else { -(from - to).rem_euclid(tau) };
        // from a circle of size 1 around nothing to where it belongs
        let there = CGAffineTransform { a: cos * rx, b: sin * rx, c: -sin * ry, d: cos * ry, tx: cos * mx * rx - sin * my * ry + (x0 + x) / 2.0, ty: sin * mx * rx + cos * my * ry + (y0 + y) / 2.0 };
        unsafe { CGMutablePath::add_relative_arc(Some(&self.path), &there, 0.0, 0.0, 1.0, from, by) }
    }
    pub fn close(&self) {
        if self.open.replace(false) {
            CGMutablePath::close_subpath(Some(&self.path));
        }
    }
}

/// Something to draw on, in Dive's own pixels, whatever the screen has.
pub struct Canvas<'a> {
    pub p: &'a Paint,
    pub dc: CFRetained<CGContext>,
    /// from Dive's pixels to those of the picture
    pub(super) base: Cell<Matrix3x2>,
    pub scale: f32,
    pub(super) alpha: Cell<f32>,
}
impl<'a> Canvas<'a> {
    /// at: where the top left corner is on what is drawn on, in its pixels.
    pub fn new(p: &'a Paint, dc: &CFRetained<CGContext>, at: Vector2, scale: f32) -> Result<Canvas<'a>> {
        let (me, c) = (Canvas { p, dc: dc.clone(), base: Cell::new(Matrix3x2::scale(scale, scale) * Matrix3x2::translation(at.x, at.y)), scale, alpha: Cell::new(1.0) }, Some(&**dc));
        CGContext::save_g_state(c);
        // CoreGraphics counts from the bottom, Dive from the top
        CGContext::concat_ctm(c, CGAffineTransform { a: 1.0, b: 0.0, c: 0.0, d: -1.0, tx: 0.0, ty: CGBitmapContextGetHeight(c) as f64 });
        CGContext::concat_ctm(c, me.base.get().cg());
        CGContext::set_text_matrix(c, CGAffineTransform { a: 1.0, b: 0.0, c: 0.0, d: -1.0, tx: 0.0, ty: 0.0 });
        CGContext::set_should_smooth_fonts(c, false);
        CGContext::set_should_subpixel_position_fonts(c, true);
        CGContext::set_should_subpixel_quantize_fonts(c, false);
        CGContext::set_fill_color_space(c, Some(&p.colors));
        CGContext::set_stroke_color_space(c, Some(&p.colors));
        Ok(me)
    }
    fn on(&self) -> Option<&CGContext> {
        Some(&self.dc)
    }
    /// What is changed about the canvas meanwhile is as before afterwards.
    fn aside(&self, draw: impl FnOnce(Option<&CGContext>)) {
        CGContext::save_g_state(self.on());
        draw(self.on());
        CGContext::restore_g_state(self.on());
    }
    /// Everything in here is moved by this first.
    pub fn with(&self, m: Matrix3x2, draw: impl FnOnce(&Self)) {
        let was = self.base.get();
        self.base.set(m * was);
        self.aside(|c| {
            CGContext::concat_ctm(c, m.cg());
            draw(self);
        });
        self.base.set(was);
    }
    /// Only this part shows, exactly there and not on whole pixels.
    pub fn cut(&self, r: Rect, draw: impl FnOnce(&Self)) {
        self.aside(|c| {
            CGContext::clip_to_rect(c, rect(r));
            draw(self);
        });
    }
    /// Nothing has to be drawn in here, because something else will cover it. The processor draws, so what is around it is done in four strips: large shapes take time also where they are cut away.
    pub fn around(&self, hole: Rect, draw: impl Fn(&Self)) {
        if hole.empty() {
            return draw(self);
        }
        let (hole, far) = (self.snap(hole), 1e4);
        let strips = [(-far, -far, far, hole.y), (-far, hole.bottom(), far, far), (-far, hole.y, hole.x, hole.bottom()), (hole.right(), hole.y, far, hole.bottom())];
        for (l, t, r, b) in strips {
            self.cut(Rect::new(l, t, r - l, b - t), &draw);
        }
    }
    /// Only what is inside of these round corners shows.
    pub fn inside(&self, r: Rect, radius: f32, draw: impl FnOnce(&Self)) {
        self.aside(|c| {
            CGContext::add_path(c, Some(&rounded(r, radius)));
            CGContext::clip(c);
            draw(self);
        });
    }
    fn parts(&self, c: Color) -> [CGFloat; 4] {
        [c.r, c.g, c.b, c.a * self.alpha.get()].map(f64::from)
    }
    fn ink(&self, c: Color) {
        unsafe { CGContext::set_fill_color(self.on(), self.parts(c).as_ptr()) }
    }
    pub fn fill(&self, r: Rect, radius: f32, c: Color) {
        if c.a > 0.0 && !r.empty() {
            self.ink(c);
            if radius > 0.0 {
                CGContext::add_path(self.on(), Some(&rounded(r, radius)));
                CGContext::fill_path(self.on());
            } else {
                CGContext::fill_rect(self.on(), rect(r));
            }
        }
    }
    /// A line just inside the edge.
    pub fn ring(&self, r: Rect, radius: f32, wide: f32, c: Color) {
        let half = r.grow(-wide / 2.0);
        if half.empty() {
            return;
        }
        unsafe { CGContext::set_stroke_color(self.on(), self.parts(c).as_ptr()) };
        CGContext::set_line_width(self.on(), f64::from(wide));
        CGContext::add_path(self.on(), Some(&rounded(half, (radius - wide / 2.0).max(0.0))));
        CGContext::stroke_path(self.on());
    }
    pub fn oval(&self, x: f32, y: f32, rx: f32, ry: f32, c: Color) {
        self.ink(c);
        CGContext::fill_ellipse_in_rect(self.on(), rect(Rect::new(x - rx, y - ry, rx * 2.0, ry * 2.0)));
    }
    pub fn shape(&self, g: &Shape, c: Color) {
        self.ink(c);
        CGContext::add_path(self.on(), Some(&g.0));
        if g.1 { CGContext::fill_path(self.on()) } else { CGContext::eo_fill_path(self.on()) }
    }
    /// x, y: the top left corner of the text's box.
    pub fn text(&self, t: &Laid, x: f32, y: f32, c: Color) {
        let m = self.base.get();
        self.aside(|to| {
            // an emoji has colors of its own, so what is to be faint is said apart from the color
            let [r, g, b, a] = self.parts(c);
            CGContext::set_alpha(to, a);
            unsafe { CGContext::set_fill_color(to, [r, g, b, 1.0].as_ptr()) };
            for (n, (line, _)) in t.layout.lines.iter().enumerate() {
                let mut on = y + n as f32 * t.layout.line + t.layout.base;
                if m.m12 == 0.0 && m.m21 == 0.0 {
                    // letters stand on whole pixels, as Direct2D has it
                    on = ((on * m.m22 + m.m32).round() - m.m32) / m.m22;
                }
                CGContext::set_text_position(to, f64::from(x), f64::from(on));
                unsafe { line.draw(&self.dc) };
            }
        });
    }
}
impl Drop for Canvas<'_> {
    fn drop(&mut self) {
        CGContext::restore_g_state(self.on());
    }
}
fn rect(r: Rect) -> CGRect {
    CGRect { origin: CGPoint { x: f64::from(r.x), y: f64::from(r.y) }, size: CGSize { width: f64::from(r.w.max(0.0)), height: f64::from(r.h.max(0.0)) } }
}
/// CoreGraphics ends the program when corners are larger than what they belong to.
fn rounded(r: Rect, radius: f32) -> CFRetained<CGPath> {
    let r = rect(r);
    let k = f64::from(radius).min(r.size.width / 2.0).min(r.size.height / 2.0).max(0.0);
    unsafe { CGPath::with_rounded_rect(r, k, k, null()) }
}
