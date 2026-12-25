//! What Dive draws with on the screen: Direct2D and DirectWrite for lines and words, DirectComposition to lay them over all windows.
//! Sheet is a see-through window that needs no memory of its own, Layer a piece of picture on it, Plate a picture in memory for tests and for looking past Dive's ink.
//! It stands alone, so that it can be joined with dive_ui::paint later.
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use dive_types::{Area, Picture};
use parking_lot::Mutex;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::{Direct2D::Common::*, Direct2D::*, Direct3D::*, Direct3D11::*, DirectComposition::*, DirectWrite::*, Dxgi::Common::*, Dxgi::*, Gdi::*};
use windows::Win32::System::{LibraryLoader::GetModuleHandleW, Threading::*};
use windows::Win32::UI::{HiDpi::*, Input::KeyboardAndMouse::*, WindowsAndMessaging::*};
use windows::core::{BOOL, IUnknown, Interface, PCWSTR, Ref, Result, implement, w};
use windows_numerics::{Matrix3x2, Vector2};

use crate::sketch::{Area as Rect, Spot};

/// Seconds that only go forward.
pub fn clock() -> f64 {
    static BEGAN: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
    BEGAN.get_or_init(Instant::now).elapsed().as_secs_f64()
}

// --- colors -------------------------------------------------------------------
/// red, green, blue, and how solid
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Color(pub u8, pub u8, pub u8, pub u8);

const NAMES: &str = "aliceblue f0f8ff antiquewhite faebd7 aqua 00ffff aquamarine 7fffd4 azure f0ffff beige f5f5dc bisque ffe4c4 black 000000 blanchedalmond ffebcd blue 0000ff blueviolet 8a2be2 brown a52a2a burlywood deb887 cadetblue 5f9ea0 chartreuse 7fff00 chocolate d2691e coral ff7f50 cornflowerblue 6495ed cornsilk fff8dc crimson dc143c cyan 00ffff darkblue 00008b darkcyan 008b8b darkgoldenrod b8860b darkgray a9a9a9 darkgreen 006400 darkgrey a9a9a9 darkkhaki bdb76b darkmagenta 8b008b darkolivegreen 556b2f darkorange ff8c00 darkorchid 9932cc darkred 8b0000 darksalmon e9967a darkseagreen 8fbc8f darkslateblue 483d8b darkslategray 2f4f4f darkslategrey 2f4f4f darkturquoise 00ced1 darkviolet 9400d3 deeppink ff1493 deepskyblue 00bfff dimgray 696969 dimgrey 696969 dodgerblue 1e90ff firebrick b22222 floralwhite fffaf0 forestgreen 228b22 fuchsia ff00ff gainsboro dcdcdc ghostwhite f8f8ff gold ffd700 goldenrod daa520 gray 808080 green 008000 greenyellow adff2f grey 808080 honeydew f0fff0 hotpink ff69b4 indianred cd5c5c indigo 4b0082 ivory fffff0 khaki f0e68c lavender e6e6fa lavenderblush fff0f5 lawngreen 7cfc00 lemonchiffon fffacd lightblue add8e6 lightcoral f08080 lightcyan e0ffff lightgoldenrodyellow fafad2 lightgray d3d3d3 lightgreen 90ee90 lightgrey d3d3d3 lightpink ffb6c1 lightsalmon ffa07a lightseagreen 20b2aa lightskyblue 87cefa lightslategray 778899 lightslategrey 778899 lightsteelblue b0c4de lightyellow ffffe0 lime 00ff00 limegreen 32cd32 linen faf0e6 magenta ff00ff maroon 800000 mediumaquamarine 66cdaa mediumblue 0000cd mediumorchid ba55d3 mediumpurple 9370db mediumseagreen 3cb371 mediumslateblue 7b68ee mediumspringgreen 00fa9a mediumturquoise 48d1cc mediumvioletred c71585 midnightblue 191970 mintcream f5fffa mistyrose ffe4e1 moccasin ffe4b5 navajowhite ffdead navy 000080 oldlace fdf5e6 olive 808000 olivedrab 6b8e23 orange ffa500 orangered ff4500 orchid da70d6 palegoldenrod eee8aa palegreen 98fb98 paleturquoise afeeee palevioletred db7093 papayawhip ffefd5 peachpuff ffdab9 peru cd853f pink ffc0cb plum dda0dd powderblue b0e0e6 purple 800080 red ff0000 rosybrown bc8f8f royalblue 4169e1 saddlebrown 8b4513 salmon fa8072 sandybrown f4a460 seagreen 2e8b57 seashell fff5ee sienna a0522d silver c0c0c0 skyblue 87ceeb slateblue 6a5acd slategray 708090 slategrey 708090 snow fffafa springgreen 00ff7f steelblue 4682b4 tan d2b48c teal 008080 thistle d8bfd8 tomato ff6347 turquoise 40e0d0 violet ee82ee wheat f5deb3 white ffffff whitesmoke f5f5f5 yellow ffff00 yellowgreen 9acd32";

impl Color {
    /// The colors Qt knew: the names of the web, and # with 3, 6, 8 (how solid first), 9 or 12 digits.
    pub fn parse(name: &str) -> Option<Color> {
        if let Some(hex) = name.strip_prefix('#') {
            if !hex.bytes().all(|c| c.is_ascii_hexdigit()) {
                return None;
            }
            let part = |i: usize, n: usize| u8::from_str_radix(&hex[i * n..i * n + n.min(2)], 16).unwrap_or(0);
            return match hex.len() {
                3 => Some(Color(part(0, 1) * 17, part(1, 1) * 17, part(2, 1) * 17, 255)),
                6 => Some(Color(part(0, 2), part(1, 2), part(2, 2), 255)),
                8 => Some(Color(part(1, 2), part(2, 2), part(3, 2), part(0, 2))),
                9 => Some(Color(part(0, 3), part(1, 3), part(2, 3), 255)),
                12 => Some(Color(part(0, 4), part(1, 4), part(2, 4), 255)),
                _ => None,
            };
        }
        let name: String = name.chars().filter(|c| !c.is_whitespace()).flat_map(char::to_lowercase).collect();
        if name == "transparent" {
            return Some(Color(0, 0, 0, 0));
        }
        let mut words = NAMES.split(' ');
        while let (Some(n), Some(hex)) = (words.next(), words.next()) {
            if n == name {
                let v = u32::from_str_radix(hex, 16).unwrap_or(0);
                return Some(Color((v >> 16) as u8, (v >> 8) as u8, v as u8, 255));
            }
        }
        None
    }
    /// The same color, that solid (0 to 1).
    pub fn solid(self, a: f64) -> Color {
        Color(self.0, self.1, self.2, (a.clamp(0.0, 1.0) * 255.0).round() as u8)
    }
    /// 0 black to 255 white, halfway between the strongest and the weakest of the three.
    pub fn lightness(self) -> u8 {
        let (a, b) = (self.0.max(self.1).max(self.2) as u32, self.0.min(self.1).min(self.2) as u32);
        (a + b).div_ceil(2) as u8
    }
}

// --- tools --------------------------------------------------------------------
/// The drawing tools, one set for all threads. Made at the first use and kept until the program ends: Direct2D does not survive being taken down while Windows ends a thread.
pub struct Tools {
    d2d: ID2D1Factory1,
    write: IDWriteFactory5,
    round: ID2D1StrokeStyle,
    dashed: ID2D1StrokeStyle,
    faces: Mutex<HashMap<(u32, u32, bool), Arc<Face>>>,
    fonts: Mutex<HashMap<(String, u32, u32, bool), Arc<Face>>>,
    own: Option<(IDWriteFontCollection, String)>,
    /// fonts that are not installed, by the name they are asked for with
    more: Mutex<HashMap<String, (IDWriteFontCollection, String)>>,
}
/// A font at a size: how far letters reach above and below their line.
pub struct Face {
    format: IDWriteTextFormat,
    pub ascent: f64,
    pub descent: f64,
    lead: f64,
}
impl Face {
    pub fn height(&self) -> f64 {
        self.ascent + self.descent
    }
}
pub const REGULAR: u32 = 400;
pub const SEMIBOLD: u32 = 600;
pub const BOLD: u32 = 700;
const SEGOE: PCWSTR = w!("Segoe UI Variable Text");

thread_local! {
    /// Tests compare with the Python version, which wrote on the glass in Segoe.
    pub static PLAIN_FONT: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}
pub fn tools() -> Result<Arc<Tools>> {
    static TOOLS: Mutex<Option<Arc<Tools>>> = Mutex::new(None);
    let mut t = TOOLS.lock();
    if t.is_none() {
        *t = Some(Arc::new(Tools::new()?));
    }
    Ok(t.clone().expect("just made"))
}

impl Tools {
    fn new() -> Result<Self> {
        unsafe {
            let d2d: ID2D1Factory1 = D2D1CreateFactory(D2D1_FACTORY_TYPE_MULTI_THREADED, None)?;
            let write: IDWriteFactory5 = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let caps = D2D1_CAP_STYLE_ROUND;
            let round = d2d.cast::<ID2D1Factory>()?.CreateStrokeStyle(&D2D1_STROKE_STYLE_PROPERTIES { startCap: caps, endCap: caps, dashCap: caps, lineJoin: D2D1_LINE_JOIN_ROUND, miterLimit: 1.0, ..Default::default() }, None)?;
            let dashed = d2d.cast::<ID2D1Factory>()?.CreateStrokeStyle(&D2D1_STROKE_STYLE_PROPERTIES { startCap: caps, endCap: caps, dashCap: caps, lineJoin: D2D1_LINE_JOIN_ROUND, miterLimit: 1.0, dashStyle: D2D1_DASH_STYLE_CUSTOM, dashOffset: 0.0 }, Some(&[2.6, 3.2]))?;
            let own = general_sans(&write).ok();
            Ok(Self { d2d, write, round, dashed, faces: Default::default(), fonts: Default::default(), own, more: Default::default() })
        }
    }
    /// The font of Dive, or Segoe, which is part of Windows.
    pub fn face(&self, px: f64, weight: u32, plain: bool) -> Result<Arc<Face>> {
        let plain = plain || PLAIN_FONT.get() || self.own.is_none();
        let weight = if plain && weight == SEMIBOLD { BOLD } else { weight }; // Qt took the bold one here, and that is the look they know
        let key = ((px * 16.0) as u32, weight, plain);
        if let Some(f) = self.faces.lock().get(&key) {
            return Ok(f.clone());
        }
        let face = unsafe {
            let weight = DWRITE_FONT_WEIGHT(weight as i32);
            let make = |name: PCWSTR, from: Option<&IDWriteFontCollection>| self.write.CreateTextFormat(name, from, weight, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, px as f32, w!("en-us"));
            let format = match &self.own {
                Some((all, name)) if !plain => make(PCWSTR(wide(name).as_ptr()), Some(all))?,
                _ => make(SEGOE, None)?,
            };
            format.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
            // the font itself, for its measures: a line of a layout may also hold letters of other fonts
            let (family, all) = (wide(self.own.as_ref().filter(|_| !plain).map_or("Segoe UI Variable Text", |o| &o.1)), self.own.as_ref().filter(|_| !plain).map(|o| o.0.clone()));
            let all = match all {
                Some(a) => a,
                None => { let mut a = None; self.write.cast::<IDWriteFactory>()?.GetSystemFontCollection(&mut a, false)?; a.ok_or_else(windows::core::Error::empty)? }
            };
            let (mut at, mut there) = (0, BOOL(0));
            all.FindFamilyName(PCWSTR(family.as_ptr()), &mut at, &mut there)?;
            let mut m = DWRITE_FONT_METRICS::default();
            if there.as_bool() {
                all.GetFontFamily(at)?.GetFirstMatchingFont(weight, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL)?.GetMetrics(&mut m);
            } else {
                (m.designUnitsPerEm, m.ascent, m.descent) = (2048, 2210, 514); // Segoe UI, which Windows takes instead
            }
            let k = px / m.designUnitsPerEm.max(1) as f64;
            let mut line = [DWRITE_LINE_METRICS::default(); 1];
            self.write.CreateTextLayout(&[120], &format, 1e5, 1e5)?.GetLineMetrics(Some(&mut line), &mut 0)?;
            Arc::new(Face { format, ascent: m.ascent as f64 * k, descent: m.descent as f64 * k, lead: line[0].baseline as f64 })
        };
        self.faces.lock().insert(key, face.clone());
        Ok(face)
    }
    /// Takes in a font from the bytes of its file, for as long as Dive runs. Nothing is installed.
    pub fn add(&self, name: &str, file: Vec<u8>) -> Result<()> {
        let font = loaded(&self.write, vec![file])?;
        self.more.lock().insert(name.to_lowercase(), font);
        Ok(())
    }
    /// A font of this PC by its name, or None when there is none of that name.
    pub fn font(&self, name: &str, px: f64, weight: u32, italic: bool) -> Result<Option<Arc<Face>>> {
        let key = (name.to_lowercase(), (px * 16.0) as u32, weight, italic);
        if let Some(f) = self.fonts.lock().get(&key) {
            return Ok(Some(f.clone()));
        }
        let face = unsafe {
            let mut all = None;
            self.write.cast::<IDWriteFactory>()?.GetSystemFontCollection(&mut all, false)?;
            let (mut all, mut family) = (all.ok_or_else(windows::core::Error::empty)?, wide(name));
            let (mut at, mut there) = (0, BOOL(0));
            all.FindFamilyName(PCWSTR(family.as_ptr()), &mut at, &mut there)?;
            let own = !there.as_bool();
            if own {
                let Some((from, named)) = self.more.lock().get(&name.to_lowercase()).cloned() else { return Ok(None) };
                (all, family, at) = (from, wide(&named), 0);
            }
            let (weight, style) = (DWRITE_FONT_WEIGHT(weight as i32), if italic { DWRITE_FONT_STYLE_ITALIC } else { DWRITE_FONT_STYLE_NORMAL });
            let format = self.write.CreateTextFormat(PCWSTR(family.as_ptr()), own.then_some(&all), weight, style, DWRITE_FONT_STRETCH_NORMAL, px as f32, w!("en-us"))?;
            format.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
            let mut m = DWRITE_FONT_METRICS::default();
            all.GetFontFamily(at)?.GetFirstMatchingFont(weight, DWRITE_FONT_STRETCH_NORMAL, style)?.GetMetrics(&mut m);
            self.measured(format, &m, px)?
        };
        self.fonts.lock().insert(key, face.clone());
        Ok(Some(face))
    }
    /// The font of Dive leaning over. It has no such letters of its own, so Windows slants them.
    pub fn slanted(&self, px: f64, weight: u32) -> Result<Arc<Face>> {
        let key = (String::new(), (px * 16.0) as u32, weight, true);
        if let Some(f) = self.fonts.lock().get(&key) {
            return Ok(f.clone());
        }
        let straight = self.face(px, weight, false)?;
        let Some((all, name)) = &self.own else { return Ok(self.font("Segoe UI", px, weight, true)?.unwrap_or(straight)) };
        let format = unsafe { self.write.CreateTextFormat(PCWSTR(wide(name).as_ptr()), Some(all), DWRITE_FONT_WEIGHT(weight as i32), DWRITE_FONT_STYLE_ITALIC, DWRITE_FONT_STRETCH_NORMAL, px as f32, w!("en-us"))? };
        unsafe { format.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)? };
        let face = Arc::new(Face { format, ascent: straight.ascent, descent: straight.descent, lead: straight.lead });
        self.fonts.lock().insert(key, face.clone());
        Ok(face)
    }
    fn measured(&self, format: IDWriteTextFormat, m: &DWRITE_FONT_METRICS, px: f64) -> Result<Arc<Face>> {
        let (k, mut line) = (px / m.designUnitsPerEm.max(1) as f64, [DWRITE_LINE_METRICS::default(); 1]);
        unsafe { self.write.CreateTextLayout(&[120], &format, 1e5, 1e5)?.GetLineMetrics(Some(&mut line), &mut 0)? };
        Ok(Arc::new(Face { format, ascent: m.ascent as f64 * k, descent: m.descent as f64 * k, lead: line[0].baseline as f64 }))
    }
    /// Where each letter of a line ends: how many characters there are up to it, and how far from the start. What is drawn as one, such as an emoji, is one step.
    pub fn steps(&self, face: &Face, text: &str) -> Result<Vec<(usize, f64)>> {
        if text.is_empty() {
            return Ok(vec![]);
        }
        let layout = self.line(face, text)?.0;
        let mut m = vec![DWRITE_CLUSTER_METRICS::default(); text.encode_utf16().count()];
        let mut n = 0;
        unsafe { layout.GetClusterMetrics(Some(&mut m), &mut n)? };
        let (mut out, mut units, mut x, mut chars) = (vec![], 0, 0.0, text.chars().peekable());
        let (mut seen, mut count) = (0, 0);
        for m in &m[..n as usize] {
            units += m.length as usize;
            x += m.width as f64;
            while seen < units && let Some(c) = chars.next() {
                seen += c.len_utf16();
                count += 1;
            }
            out.push((count, x));
        }
        Ok(out)
    }
    /// One line of words and how wide it is.
    pub fn line(&self, face: &Face, text: &str) -> Result<(IDWriteTextLayout, f64)> {
        unsafe {
            let layout = self.write.CreateTextLayout(&text.encode_utf16().collect::<Vec<_>>(), &face.format, 1e5, 1e5)?;
            let mut m = DWRITE_TEXT_METRICS::default();
            layout.GetMetrics(&mut m)?;
            Ok((layout, m.widthIncludingTrailingWhitespace as f64))
        }
    }
    pub fn wide(&self, face: &Face, text: &str) -> f64 {
        self.line(face, text).map_or(0.0, |l| l.1)
    }
    /// Many lines as one, drawn at once.
    fn paths(&self, lines: &[&[Spot]]) -> Result<ID2D1Geometry> {
        unsafe {
            let path = self.d2d.cast::<ID2D1Factory>()?.CreatePathGeometry()?;
            let sink = path.Open()?;
            for l in lines.iter().filter(|l| !l.is_empty()) {
                sink.BeginFigure(v(l[0]), D2D1_FIGURE_BEGIN_HOLLOW);
                // a point is drawn as a very short line, because nothing at all has no round ends
                sink.AddLines(&l[1..].iter().map(|p| if *p == l[0] { v((p.0, p.1 + 0.01)) } else { v(*p) }).collect::<Vec<_>>());
                sink.EndFigure(D2D1_FIGURE_END_OPEN);
            }
            sink.Close()?;
            path.cast()
        }
    }
    fn path(&self, points: &[Spot], close: bool) -> Result<ID2D1Geometry> {
        unsafe {
            let path = self.d2d.cast::<ID2D1Factory>()?.CreatePathGeometry()?;
            let sink = path.Open()?;
            sink.BeginFigure(v(points[0]), D2D1_FIGURE_BEGIN_FILLED);
            sink.AddLines(&points[1..].iter().map(|p| v(*p)).collect::<Vec<_>>());
            sink.EndFigure(if close { D2D1_FIGURE_END_CLOSED } else { D2D1_FIGURE_END_OPEN });
            sink.Close()?;
            path.cast()
        }
    }
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
fn v(p: Spot) -> Vector2 {
    Vector2 { x: p.0 as f32, y: p.1 as f32 }
}

/// General Sans from the folder of the interface. It comes packed for the web, and DirectWrite unpacks it.
fn general_sans(write: &IDWriteFactory5) -> Result<(IDWriteFontCollection, String)> {
    let files = ["500", "600"].iter().map(|n| std::fs::read(dive_types::home().join(format!("ui/fonts/general-sans-{n}.woff2"))).map_err(|_| windows::core::Error::empty())).collect::<Result<Vec<_>>>()?;
    loaded(write, files)
}
/// The font in these files, and what it calls itself.
fn loaded(write: &IDWriteFactory5, files: Vec<Vec<u8>>) -> Result<(IDWriteFontCollection, String)> {
    unsafe {
        let loader = write.CreateInMemoryFontFileLoader()?;
        write.RegisterFontFileLoader(&loader)?;
        let set = write.CreateFontSetBuilder()?;
        for mut bytes in files {
            let packed = match bytes.get(..4) { Some(b"wOF2") => Some(DWRITE_CONTAINER_TYPE_WOFF2), Some(b"wOFF") => Some(DWRITE_CONTAINER_TYPE_WOFF), _ => None };
            if let Some(kind) = packed {
                let open = write.UnpackFontFile(kind, bytes.as_ptr().cast(), bytes.len() as u32)?;
                let mut out = vec![0u8; open.GetFileSize()? as usize];
                let (mut from, mut hold) = (std::ptr::null_mut(), std::ptr::null_mut());
                open.ReadFileFragment(&mut from, 0, out.len() as u64, &mut hold)?;
                std::ptr::copy_nonoverlapping(from.cast::<u8>(), out.as_mut_ptr(), out.len());
                open.ReleaseFileFragment(hold);
                bytes = out;
            }
            set.AddFontFile(&loader.CreateInMemoryFontFileReference(write, bytes.as_ptr().cast(), bytes.len() as u32, None::<&IUnknown>)?)?; // None: it keeps a copy
        }
        let all: IDWriteFontCollection = write.CreateFontCollectionFromFontSet(&set.CreateFontSet()?)?.cast()?;
        let names = all.GetFontFamily(0)?.GetFamilyNames()?;
        let mut name = vec![0u16; names.GetStringLength(0)? as usize + 1];
        names.GetString(0, &mut name)?;
        name.pop();
        Ok((all, String::from_utf16_lossy(&name)))
    }
}

/// How wide words are in Segoe UI Variable Text, the font layouts are made for.
pub fn width(text: &str, size: f64) -> f64 {
    let measure = || -> Result<f64> { let t = tools()?; let f = t.face(100.0, REGULAR, true)?; Ok(t.line(&f, text)?.1 * size / 100.0) };
    measure().unwrap_or_else(|_| text.chars().count() as f64 * size * 0.55)
}

/// Collects the outlines of letters, to draw a soft edge around them.
#[implement(IDWriteTextRenderer)]
struct Outlines {
    d2d: ID2D1Factory,
    out: Arc<Mutex<Vec<ID2D1Geometry>>>,
}
impl IDWritePixelSnapping_Impl for Outlines_Impl {
    fn IsPixelSnappingDisabled(&self, _: *const core::ffi::c_void) -> Result<BOOL> {
        Ok(BOOL(1))
    }
    fn GetCurrentTransform(&self, _: *const core::ffi::c_void, to: *mut DWRITE_MATRIX) -> Result<()> {
        unsafe { *to = DWRITE_MATRIX { m11: 1.0, m22: 1.0, ..Default::default() } };
        Ok(())
    }
    fn GetPixelsPerDip(&self, _: *const core::ffi::c_void) -> Result<f32> {
        Ok(1.0)
    }
}
impl IDWriteTextRenderer_Impl for Outlines_Impl {
    fn DrawGlyphRun(&self, _: *const core::ffi::c_void, x: f32, y: f32, _: DWRITE_MEASURING_MODE, run: *const DWRITE_GLYPH_RUN, _: *const DWRITE_GLYPH_RUN_DESCRIPTION, _: Ref<IUnknown>) -> Result<()> {
        unsafe {
            let run = &*run;
            let Some(face) = run.fontFace.as_ref() else { return Ok(()) };
            let path = self.d2d.CreatePathGeometry()?;
            let sink = path.Open()?;
            let some = |p: *const f32| (!p.is_null()).then_some(p);
            face.GetGlyphRunOutline(run.fontEmSize, run.glyphIndices, some(run.glyphAdvances), (!run.glyphOffsets.is_null()).then_some(run.glyphOffsets), run.glyphCount, run.isSideways.as_bool(), run.bidiLevel & 1 == 1, &sink)?;
            sink.Close()?;
            self.out.lock().push(self.d2d.CreateTransformedGeometry(&path, &Matrix3x2::translation(x, y))?.cast()?);
        }
        Ok(())
    }
    fn DrawUnderline(&self, _: *const core::ffi::c_void, _: f32, _: f32, _: *const DWRITE_UNDERLINE, _: Ref<IUnknown>) -> Result<()> {
        Ok(())
    }
    fn DrawStrikethrough(&self, _: *const core::ffi::c_void, _: f32, _: f32, _: *const DWRITE_STRIKETHROUGH, _: Ref<IUnknown>) -> Result<()> {
        Ok(())
    }
    fn DrawInlineObject(&self, _: *const core::ffi::c_void, _: f32, _: f32, _: Ref<IDWriteInlineObject>, _: BOOL, _: BOOL, _: Ref<IUnknown>) -> Result<()> {
        Ok(())
    }
}

// --- painting -----------------------------------------------------------------
/// A brush on some picture: everything is multiplied by k, then moved by x and y.
pub struct Paint {
    to: ID2D1RenderTarget,
    pub tools: Arc<Tools>,
    k: f64,
    x: f64,
    y: f64,
    pub opacity: f64,
}
/// A photo from a file, ready to be painted.
pub struct Photo { pub w: u32, pub h: u32, bits: Vec<u8> }
impl Photo {
    pub fn open(path: &str) -> Option<Self> {
        let all = image::ImageReader::open(path).ok()?.with_guessed_format().ok()?.decode().ok()?.into_rgb8();
        let (w, h) = all.dimensions();
        (w > 1 && h > 1).then(|| Self { w, h, bits: all.pixels().flat_map(|p| [p[2], p[1], p[0], 255]).collect() })
    }
}
/// A line drawn once and used for its edge, its color and its filling.
pub struct Line(ID2D1Geometry);

impl Paint {
    fn new(to: ID2D1RenderTarget, x: f64, y: f64) -> Result<Self> {
        unsafe {
            to.SetAntialiasMode(D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
            to.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
        }
        let me = Self { to, tools: tools()?, k: 1.0, x, y, opacity: 1.0 };
        me.place();
        Ok(me)
    }
    /// From here on the canvas counts as this one does.
    fn place(&self) {
        let k = self.k as f32;
        unsafe { self.to.SetTransform(&Matrix3x2 { m11: k, m12: 0.0, m21: 0.0, m22: k, m31: self.x as f32, m32: self.y as f32 }) };
    }
    /// Paints with another origin and scale, then goes back.
    pub fn within<T>(&self, x: f64, y: f64, k: f64, opacity: f64, paint: impl FnOnce(&Paint) -> Result<T>) -> Result<T> {
        let p = Paint { to: self.to.clone(), tools: self.tools.clone(), k: self.k * k, x: self.x + x * self.k, y: self.y + y * self.k, opacity: self.opacity * opacity };
        p.place();
        let done = paint(&p);
        self.place();
        done
    }
    fn brush(&self, c: Color) -> Result<ID2D1SolidColorBrush> {
        let f = |v: u8| v as f32 / 255.0;
        unsafe { self.to.CreateSolidColorBrush(&D2D1_COLOR_F { r: f(c.0), g: f(c.1), b: f(c.2), a: f(c.3) * self.opacity.clamp(0.0, 1.0) as f32 }, None) }
    }
    pub fn path(&self, points: &[Spot], close: bool) -> Result<Line> {
        Ok(Line(self.tools.path(points, close)?))
    }
    pub fn paths(&self, lines: &[&[Spot]]) -> Result<Line> {
        Ok(Line(self.tools.paths(lines)?))
    }
    pub fn stroke(&self, line: &Line, c: Color, wide: f64) -> Result<()> {
        unsafe { self.to.DrawGeometry(&line.0, &self.brush(c)?, wide as f32, &self.tools.round) };
        Ok(())
    }
    pub fn fill(&self, line: &Line, c: Color) -> Result<()> {
        unsafe { self.to.FillGeometry(&line.0, &self.brush(c)?, None::<&ID2D1Brush>) };
        Ok(())
    }
    pub fn rect(&self, a: Rect, c: Color) -> Result<()> {
        unsafe { self.to.FillRectangle(&rect(a), &self.brush(c)?) };
        Ok(())
    }
    pub fn rounded(&self, a: Rect, q: f64, inside: Option<Color>, pen: Option<(Color, f64)>) -> Result<()> {
        let r = D2D1_ROUNDED_RECT { rect: rect(a), radiusX: q as f32, radiusY: q as f32 };
        unsafe {
            if let Some(c) = inside {
                self.to.FillRoundedRectangle(&r, &self.brush(c)?);
            }
            if let Some((c, wide)) = pen {
                self.to.DrawRoundedRectangle(&r, &self.brush(c)?, wide as f32, None::<&ID2D1StrokeStyle>);
            }
        }
        Ok(())
    }
    pub fn circle(&self, at: Spot, r: f64, inside: Option<Color>, pen: Option<(Color, f64)>) -> Result<()> {
        let e = D2D1_ELLIPSE { point: v(at), radiusX: r as f32, radiusY: r as f32 };
        unsafe {
            if let Some(c) = inside {
                self.to.FillEllipse(&e, &self.brush(c)?);
            }
            if let Some((c, wide)) = pen {
                self.to.DrawEllipse(&e, &self.brush(c)?, wide as f32, None::<&ID2D1StrokeStyle>);
            }
        }
        Ok(())
    }
    /// A photo, as large as this place.
    pub fn photo(&self, photo: &Photo, a: Rect) -> Result<()> {
        let how = D2D1_BITMAP_PROPERTIES { pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED }, dpiX: 96.0, dpiY: 96.0 };
        unsafe {
            let map = self.to.CreateBitmap(D2D_SIZE_U { width: photo.w, height: photo.h }, Some(photo.bits.as_ptr().cast()), photo.w * 4, &how)?;
            self.to.DrawBitmap(&map, Some(&rect(a)), self.opacity.clamp(0.0, 1.0) as f32, D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, None);
        }
        Ok(())
    }
    /// One line of words around x, standing on the line y.
    pub fn say(&self, face: &Face, text: &str, x: f64, y: f64, c: Color) -> Result<()> {
        let (layout, wide) = self.tools.line(face, text)?;
        unsafe { self.to.DrawTextLayout(v((x - wide / 2.0, y - face.lead)), &layout, &self.brush(c)?, D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT) };
        Ok(())
    }
    /// One line of words that begins at x and stands on the line y.
    pub fn write(&self, face: &Face, text: &str, x: f64, y: f64, c: Color) -> Result<()> {
        let layout = self.tools.line(face, text)?.0;
        unsafe { self.to.DrawTextLayout(v((x, y - face.lead)), &layout, &self.brush(c)?, D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT) };
        Ok(())
    }
    /// What is painted meanwhile shows only inside of this.
    pub fn clip<T>(&self, a: Rect, paint: impl FnOnce(&Paint) -> Result<T>) -> Result<T> {
        unsafe { self.to.PushAxisAlignedClip(&rect(a), D2D1_ANTIALIAS_MODE_PER_PRIMITIVE) };
        let done = paint(self);
        unsafe { self.to.PopAxisAlignedClip() };
        done
    }
    /// A dashed frame with round corners.
    pub fn dashes(&self, a: Rect, q: f64, c: Color, wide: f64) -> Result<()> {
        let r = D2D1_ROUNDED_RECT { rect: rect(a), radiusX: q as f32, radiusY: q as f32 };
        unsafe { self.to.DrawRoundedRectangle(&r, &self.brush(c)?, wide as f32, &self.tools.dashed) };
        Ok(())
    }
    /// The outlines of one line of words that begins at x and stands on the line y.
    pub fn outline(&self, face: &Face, text: &str, x: f64, y: f64) -> Result<Vec<Line>> {
        let out = Arc::new(Mutex::new(vec![]));
        let draw: IDWriteTextRenderer = Outlines { d2d: self.tools.d2d.cast()?, out: out.clone() }.into();
        unsafe { self.tools.line(face, text)?.0.Draw(None, &draw, x as f32, (y - face.lead) as f32)? };
        Ok(std::mem::take(&mut *out.lock()).into_iter().map(Line).collect())
    }
}
fn rect(a: Rect) -> D2D_RECT_F {
    D2D_RECT_F { left: a.0 as f32, top: a.1 as f32, right: a.2 as f32, bottom: a.3 as f32 }
}

/// A picture in memory to draw on, without any window. The processor draws it.
pub struct Plate {
    dc: HDC,
    bitmap: HBITMAP,
    old: HGDIOBJ,
    bits: *mut u8,
    w: usize,
    h: usize,
    to: ID2D1DCRenderTarget,
}
impl Plate {
    pub fn new(of: &Picture) -> Result<Self> {
        unsafe {
            let info = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: of.w as i32, biHeight: -(of.h as i32), biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() };
            let to = tools()?.d2d.cast::<ID2D1Factory>()?.CreateDCRenderTarget(&D2D1_RENDER_TARGET_PROPERTIES {
                r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE, pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_IGNORE }, dpiX: 96.0, dpiY: 96.0, ..Default::default() })?;
            let mut bits = std::ptr::null_mut();
            let bitmap = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0)?;
            let dc = CreateCompatibleDC(None);
            let me = Self { old: SelectObject(dc, bitmap.into()), dc, bitmap, bits: bits.cast(), w: of.w, h: of.h, to };
            for (to, from) in me.bytes().as_chunks_mut::<4>().0.iter_mut().zip(of.rgb.chunks_exact(3)) {
                (to[0], to[1], to[2], to[3]) = (from[2], from[1], from[0], 255);
            }
            me.to.BindDC(me.dc, &RECT { left: 0, top: 0, right: of.w as i32, bottom: of.h as i32 })?;
            Ok(me)
        }
    }
    #[allow(clippy::mut_from_ref)]
    fn bytes(&self) -> &mut [u8] {
        unsafe { std::slice::from_raw_parts_mut(self.bits, self.w * self.h * 4) }
    }
    /// x, y: the place that is at the top left corner of the picture.
    pub fn draw(&self, x: f64, y: f64, paint: impl FnOnce(&Paint) -> Result<()>) -> Result<()> {
        unsafe {
            self.to.BeginDraw();
            let done = Paint::new(self.to.cast()?, -x, -y).and_then(|p| paint(&p));
            self.to.EndDraw(None, None)?;
            let _ = GdiFlush();
            done
        }
    }
    pub fn picture(&self) -> Picture {
        Picture { w: self.w, h: self.h, rgb: self.bytes().as_chunks::<4>().0.iter().flat_map(|p| [p[2], p[1], p[0]]).collect() }
    }
}
impl Drop for Plate {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.old);
            let _ = DeleteObject(self.bitmap.into());
            let _ = DeleteDC(self.dc);
        }
    }
}

// --- on the screen --------------------------------------------------------------
/// All screens as (left, top, right, bottom). The main one comes first, the others from left to right.
pub fn screens() -> Vec<Area> {
    unsafe extern "system" fn one(_: HMONITOR, _: HDC, r: *mut RECT, to: LPARAM) -> BOOL {
        unsafe {
            let r = &*r;
            (*(to.0 as *mut Vec<Area>)).push((r.left, r.top, r.right, r.bottom));
        }
        BOOL(1)
    }
    let mut out: Vec<Area> = vec![];
    unsafe {
        let _ = EnumDisplayMonitors(None, None, Some(one), LPARAM(&raw mut out as isize));
    }
    out.sort_by_key(|r| ((r.0, r.1) != (0, 0), r.0, r.1));
    out
}
/// How many pixels Windows takes for one point on the screen with this area: 1.0, 1.25, 1.5 and so on.
pub fn scale(area: Area) -> f64 {
    let (mut x, mut y) = (96, 96);
    unsafe {
        let m = MonitorFromPoint(POINT { x: (area.0 + area.2) / 2, y: (area.1 + area.3) / 2 }, MONITOR_DEFAULTTONEAREST);
        let _ = GetDpiForMonitor(m, MDT_EFFECTIVE_DPI, &mut x, &mut y);
    }
    x as f64 / 96.0
}
/// Where the mouse is, and whether its left or right button is down.
pub fn mouse() -> (i32, i32, bool) {
    let mut p = POINT::default();
    unsafe {
        let _ = GetCursorPos(&mut p);
        (p.x, p.y, GetAsyncKeyState(1) < 0 || GetAsyncKeyState(2) < 0)
    }
}
/// Changes whenever a key or the mouse was used.
pub fn touched() -> u32 {
    let mut i = LASTINPUTINFO { cbSize: size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
    unsafe {
        let _ = GetLastInputInfo(&mut i);
    }
    i.dwTime
}
/// The time of day on this PC, in minutes since midnight.
pub fn minutes() -> f64 {
    let t = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
    f64::from(t.wHour) * 60.0 + f64::from(t.wMinute) + f64::from(t.wSecond) / 60.0
}
/// Places in this thread are real pixels, whatever the program says about itself.
pub fn real_pixels() {
    unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
}

/// What paints. Windows does it on the processor: its driver for that is ready in 25 ms and takes 7 MB, that of a graphics card needed 160 ms and 54 MB, and a mark is small.
/// Putting the layers together is always the work of the graphics card.
pub struct Device {
    comp: IDCompositionDesktopDevice,
}
impl Device {
    pub fn new() -> Result<Self> {
        unsafe {
            let mut d3d = None;
            for kind in [D3D_DRIVER_TYPE_WARP, D3D_DRIVER_TYPE_HARDWARE] {
                let flags = D3D11_CREATE_DEVICE_BGRA_SUPPORT | D3D11_CREATE_DEVICE_SINGLETHREADED | D3D11_CREATE_DEVICE_PREVENT_INTERNAL_THREADING_OPTIMIZATIONS;
                if D3D11CreateDevice(None, kind, HMODULE::default(), flags, None, D3D11_SDK_VERSION, Some(&mut d3d), None, None).is_ok() {
                    break;
                }
            }
            let d3d = d3d.ok_or_else(windows::core::Error::from_thread)?;
            let d2d = tools()?.d2d.CreateDevice(&d3d.cast::<IDXGIDevice>()?)?;
            Ok(Self { comp: DCompositionCreateDevice2(&d2d)? })
        }
    }
    /// Shows everything that was changed since the last time, at once.
    pub fn commit(&self) -> Result<()> {
        unsafe { self.comp.Commit() }
    }
}

thread_local! {
    /// clicks on a Button of this thread
    static PRESSED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}
unsafe extern "system" fn button(h: HWND, m: u32, a: WPARAM, b: LPARAM) -> LRESULT {
    match m {
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        WM_SETCURSOR => unsafe {
            let _ = LoadCursorW(None, IDC_HAND).map(|c| SetCursor(Some(c)));
            LRESULT(1)
        },
        WM_LBUTTONUP => {
            PRESSED.set(true);
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(h, m, a, b) },
    }
}
/// A place on the glass that takes a click, where everything else lets it through. It cannot be seen: what it looks like is drawn on a layer. It never takes the keyboard.
pub struct Button(HWND);
impl Button {
    pub fn new(a: Area) -> Result<Self> {
        unsafe {
            let here: HINSTANCE = GetModuleHandleW(None)?.into();
            RegisterClassExW(&WNDCLASSEXW { cbSize: size_of::<WNDCLASSEXW>() as u32, lpfnWndProc: Some(button), hInstance: here, lpszClassName: w!("DiveGlassButton"), ..Default::default() });
            let hwnd = CreateWindowExW(WS_EX_LAYERED | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TOPMOST, w!("DiveGlassButton"), w!("Close"), WS_POPUP, a.0, a.1, a.2 - a.0, a.3 - a.1, None, None, Some(here), None)?;
            let me = Self(hwnd);
            SetLayeredWindowAttributes(hwnd, COLORREF(0), 1, LWA_ALPHA)?; // with nothing at all the click would fall through
            SetWindowPos(hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW)?;
            Ok(me)
        }
    }
    /// Whether it was clicked since the last time.
    pub fn pressed() -> bool {
        PRESSED.take()
    }
}
impl Drop for Button {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyWindow(self.0);
        }
    }
}
/// Whether they want no movement: Settings, Accessibility, Animation effects.
pub fn calm() -> bool {
    let mut on = BOOL(1);
    unsafe {
        let _ = SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, Some((&raw mut on).cast()), Default::default());
    }
    !on.as_bool()
}

unsafe extern "system" fn proc(h: HWND, m: u32, a: WPARAM, b: LPARAM) -> LRESULT {
    match m {
        WM_NCHITTEST => LRESULT(HTTRANSPARENT as isize),
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        _ => unsafe { DefWindowProcW(h, m, a, b) },
    }
}

/// A see-through window above all others. The mouse goes through it, it never takes the keyboard, and recordings show it.
/// Windows keeps no picture for it, so its size costs nothing: only its layers do.
pub struct Sheet {
    hwnd: HWND,
    pub area: Area,
    root: IDCompositionVisual2,
    _target: IDCompositionTarget,
}
impl Sheet {
    pub fn new(dev: &Device, area: Area) -> Result<Self> {
        unsafe {
            let here: HINSTANCE = GetModuleHandleW(None)?.into();
            RegisterClassExW(&WNDCLASSEXW { cbSize: size_of::<WNDCLASSEXW>() as u32, lpfnWndProc: Some(proc), hInstance: here, lpszClassName: w!("DiveGlass"), ..Default::default() }); // from the second time on it is there already
            let (l, t, r, b) = area;
            let how = WS_EX_NOREDIRECTIONBITMAP | WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TOPMOST;
            let hwnd = CreateWindowExW(how, w!("DiveGlass"), w!("Dive"), WS_POPUP, l, t, r - l, b - t, None, None, Some(here), None)?;
            let make = || -> Result<Self> {
                SetLayeredWindowAttributes(hwnd, COLORREF(0), 255, LWA_ALPHA)?;
                let (target, root) = (dev.comp.CreateTargetForHwnd(hwnd, true)?, dev.comp.CreateVisual()?);
                target.SetRoot(&root)?;
                SetWindowPos(hwnd, Some(HWND_TOPMOST), l, t, r - l, b - t, SWP_NOACTIVATE | SWP_SHOWWINDOW)?;
                Ok(Self { hwnd, area, root, _target: target })
            };
            make().inspect_err(|_| { let _ = DestroyWindow(hwnd); })
        }
    }
    pub fn hwnd(&self) -> isize {
        self.hwnd.0 as isize
    }
}
impl Drop for Sheet {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyWindow(self.hwnd);
        }
    }
}

/// A piece of picture on a sheet. Moving and fading it does not draw it again.
pub struct Layer {
    look: IDCompositionVisual2,
    fade: IDCompositionEffectGroup,
    on: IDCompositionSurface,
    /// what it shows, in the pixels of whoever draws
    pub area: Area,
    at: (f32, f32),
    opacity: f32,
}
impl Layer {
    /// above: the layer right below the new one. None: it goes below all.
    pub fn new(dev: &Device, sheet: &Sheet, area: Area, above: Option<&Layer>) -> Result<Self> {
        unsafe {
            let (look, fade) = (dev.comp.CreateVisual()?, dev.comp.CreateEffectGroup()?);
            let on = dev.comp.CreateSurface((area.2 - area.0).max(1) as u32, (area.3 - area.1).max(1) as u32, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_ALPHA_MODE_PREMULTIPLIED)?;
            look.SetContent(&on)?;
            look.SetEffect(&fade)?;
            look.SetBitmapInterpolationMode(DCOMPOSITION_BITMAP_INTERPOLATION_MODE_LINEAR)?;
            match above {
                Some(l) => sheet.root.AddVisual(&look, true, &l.look)?,
                None => sheet.root.AddVisual(&look, true, None::<&IDCompositionVisual>)?, // "above nothing" is behind all the others
            }
            Ok(Self { look, fade, on, area, at: (f32::NAN, 0.0), opacity: 1.0 })
        }
    }
    /// Draws all of it again.
    pub fn draw(&self, paint: impl FnOnce(&Paint) -> Result<()>) -> Result<()> {
        unsafe {
            let mut at = POINT::default();
            let to: ID2D1DeviceContext = self.on.BeginDraw(None, &mut at)?;
            to.Clear(Some(&D2D1_COLOR_F::default()));
            let done = Paint::new(to.cast()?, (at.x - self.area.0) as f64, (at.y - self.area.1) as f64).and_then(|p| paint(&p));
            to.SetTransform(&Matrix3x2::identity());
            self.on.EndDraw()?;
            done
        }
    }
    /// Its area moved by that much, on that sheet. Says whether anything is different.
    pub fn place(&mut self, sheet: &Sheet, dx: f64, dy: f64, opacity: f64) -> Result<bool> { self.glide(sheet, dx.round(), dy.round(), opacity) }
    /// The same between two pixels, for something that moves so slowly that whole ones would be seen.
    pub fn glide(&mut self, sheet: &Sheet, dx: f64, dy: f64, opacity: f64) -> Result<bool> {
        let at = ((self.area.0 as f64 + dx) as f32 - sheet.area.0 as f32, (self.area.1 as f64 + dy) as f32 - sheet.area.1 as f32);
        let (moved, faded) = (at != self.at, opacity as f32 != self.opacity);
        unsafe {
            if moved {
                self.look.SetOffsetX2(at.0)?;
                self.look.SetOffsetY2(at.1)?;
            }
            if faded {
                self.fade.SetOpacity2(opacity as f32)?;
            }
        }
        (self.at, self.opacity) = (at, opacity as f32);
        Ok(moved || faded)
    }
    pub fn remove(self, sheet: &Sheet) {
        unsafe {
            let _ = sheet.root.RemoveVisual(&self.look);
        }
    }
}

// --- the thread that draws --------------------------------------------------------
/// When something wants to be drawn again.
#[derive(Clone, Copy, Debug, PartialEq, PartialOrd)]
pub enum Next {
    Frame,
    /// at that time of clock()
    At(f64),
    /// when it is told so. What it shows stays.
    Told,
    /// it shows nothing
    Nothing,
}
/// Something that is drawn on the screen.
pub trait Act {
    fn step(&mut self, on: &mut Canvas, now: f64) -> Result<Next>;
    /// The device was lost: every sheet and layer is void.
    fn forget(&mut self);
}
/// The device, made only when there is something to show.
#[derive(Default)]
pub struct Canvas {
    dev: Option<Rc<Device>>,
}
impl Canvas {
    pub fn device(&mut self) -> Result<Rc<Device>> {
        if self.dev.is_none() {
            self.dev = Some(Rc::new(Device::new()?));
        }
        Ok(self.dev.clone().expect("just made"))
    }
}

/// Wakes the thread that draws. It sleeps for as long as nothing changes.
#[derive(Clone)]
pub struct Bell(Arc<Ring>);
struct Ring {
    event: isize,
    over: AtomicBool,
}
impl Drop for Ring {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(HANDLE(self.event as _));
        }
    }
}
impl Bell {
    pub fn new() -> Self {
        let event = unsafe { CreateEventW(None, false, false, None).map_or(0, |h| h.0 as isize) };
        Self(Arc::new(Ring { event, over: AtomicBool::new(false) }))
    }
    pub fn ring(&self) {
        unsafe {
            let _ = SetEvent(HANDLE(self.0.event as _));
        }
    }
    /// Ends the thread, and takes everything off the screen.
    pub fn end(&self) {
        self.0.over.store(true, Ordering::Relaxed);
        self.ring();
    }
}

impl Default for Bell {
    fn default() -> Self {
        Self::new()
    }
}

/// a frame, in seconds
pub const FRAME: f64 = 0.016;
/// how long the device is kept at hand after the last thing has gone, in seconds: the next click is usually near
const KEEP: f64 = 20.0;

/// Starts the thread that draws. The acts are made on it.
pub fn stage(bell: Bell, acts: Vec<Box<dyn FnOnce() -> Box<dyn Act> + Send>>) {
    let run = move || unsafe {
        real_pixels();
        let mut acts: Vec<Box<dyn Act>> = acts.into_iter().map(|a| a()).collect();
        let timer = CreateWaitableTimerExW(None, None, CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, TIMER_ALL_ACCESS.0).ok();
        let (mut on, mut empty, mut failed) = (Canvas::default(), clock(), 0);
        let handles: Vec<HANDLE> = [HANDLE(bell.0.event as _)].into_iter().chain(timer).collect();
        while !bell.0.over.load(Ordering::Relaxed) {
            let (begun, mut next) = (clock(), Next::Nothing);
            for i in 0..acts.len() {
                match acts[i].step(&mut on, begun) {
                    Ok(n) => { if n < next { next = n } }
                    Err(e) => {
                        // the device was lost: begin anew, less and less often
                        eprintln!("glass: {e}");
                        acts.iter_mut().for_each(|a| a.forget());
                        on.dev = None;
                        failed += 1;
                        next = Next::At(begun + 0.05 * f64::from(1 << failed.min(7)));
                        break;
                    }
                }
            }
            if let (Some(dev), true) = (&on.dev, next != Next::Nothing || empty == 0.0) {
                let _ = dev.commit();
            }
            if matches!(next, Next::Frame | Next::Told) { failed = 0 }
            if next != Next::Nothing { empty = 0.0 } else if empty == 0.0 { empty = begun }
            let now = clock();
            let wait = match next {
                Next::Frame => Some((begun + FRAME - now).max(0.001)),
                Next::At(t) => Some((t - now).max(0.001)),
                Next::Nothing if on.dev.is_some() => Some((empty + KEEP - now).max(0.001)),
                _ => None,
            };
            let mut rest = INFINITE;
            if let Some(s) = wait {
                // the usual timers of Windows are 16 ms coarse
                if !timer.is_some_and(|t| SetWaitableTimer(t, &-((s * 1e7) as i64), 0, None, None, false).is_ok()) {
                    rest = (s * 1000.0).ceil() as u32;
                }
            } else if let Some(t) = timer {
                let _ = CancelWaitableTimer(t);
            }
            MsgWaitForMultipleObjectsEx(Some(&handles), rest, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
            let mut m = MSG::default();
            while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                DispatchMessageW(&m);
            }
            if next == Next::Nothing && on.dev.is_some() && clock() >= empty + KEEP {
                on.dev = None;
            }
        }
        acts.iter_mut().for_each(|a| a.forget());
        if let Some(t) = timer {
            let _ = CloseHandle(t);
        }
    };
    let _ = std::thread::Builder::new().name("glass".into()).stack_size(512 << 10).spawn(run);
}
