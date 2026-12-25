//! The base everything of Dive that is seen is drawn with: Direct2D on the graphics card, text with DirectWrite in General Sans,
//! icons, curves of movement. The same scene can be drawn into a window or into a picture in memory.
use crate::icons::ICONS;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::mem::ManuallyDrop;
use std::rc::Rc;
use windows::Win32::Foundation::{HMODULE, RECT};
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::Direct3D::*;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::IDXGIDevice;
use windows::core::{BOOL, Interface, PCWSTR, Result, w};
pub use windows_numerics::{Matrix3x2, Vector2};

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Color {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}
/// rgb(0xf7b27f)
pub const fn rgb(v: u32) -> Color {
    Color { r: ((v >> 16) & 255) as f32 / 255.0, g: ((v >> 8) & 255) as f32 / 255.0, b: (v & 255) as f32 / 255.0, a: 1.0 }
}
impl Color {
    pub const NONE: Color = Color { r: 0.0, g: 0.0, b: 0.0, a: 0.0 };
    pub const fn alpha(self, a: f32) -> Color {
        Color { a, ..self }
    }
    /// From this color to another, 0 to 1.
    pub fn mix(self, to: Color, k: f32) -> Color {
        let f = |a: f32, b: f32| a + (b - a) * k;
        Color { r: f(self.r, to.r), g: f(self.g, to.g), b: f(self.b, to.b), a: f(self.a, to.a) }
    }
    fn d2d(self, alpha: f32) -> D2D1_COLOR_F {
        D2D1_COLOR_F { r: self.r, g: self.g, b: self.b, a: self.a * alpha }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}
impl Rect {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect { x, y, w, h }
    }
    pub fn right(&self) -> f32 {
        self.x + self.w
    }
    pub fn bottom(&self) -> f32 {
        self.y + self.h
    }
    pub fn grow(&self, by: f32) -> Rect {
        Rect::new(self.x - by, self.y - by, self.w + by * 2.0, self.h + by * 2.0)
    }
    pub fn has(&self, x: f32, y: f32) -> bool {
        x >= self.x && x < self.right() && y >= self.y && y < self.bottom()
    }
    pub fn empty(&self) -> bool {
        self.w <= 0.0 || self.h <= 0.0
    }
    pub fn both(&self, o: &Rect) -> Rect {
        let (x, y) = (self.x.max(o.x), self.y.max(o.y));
        Rect::new(x, y, (self.right().min(o.right()) - x).max(0.0), (self.bottom().min(o.bottom()) - y).max(0.0))
    }
    pub fn around(&self, o: &Rect) -> Rect {
        if self.empty() {
            return *o;
        }
        if o.empty() {
            return *self;
        }
        let (x, y) = (self.x.min(o.x), self.y.min(o.y));
        Rect::new(x, y, self.right().max(o.right()) - x, self.bottom().max(o.bottom()) - y)
    }
    fn d2d(&self) -> D2D_RECT_F {
        D2D_RECT_F { left: self.x, top: self.y, right: self.right(), bottom: self.bottom() }
    }
}

// ---- movement ----

/// cubic-bezier(x1, y1, x2, y2) as in CSS: how far along a movement is at a share of its time.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ease(pub f32, pub f32, pub f32, pub f32);
/// The one most of Dive moves with: starts fast, settles long.
pub const SETTLE: Ease = Ease(0.2, 0.0, 0.0, 1.0);
pub const EASE_OUT: Ease = Ease(0.0, 0.0, 0.58, 1.0);
impl Ease {
    pub fn at(self, x: f32) -> f32 {
        if x <= 0.0 || x >= 1.0 {
            return x.clamp(0.0, 1.0);
        }
        let f = |a: f32, b: f32, t: f32| ((1.0 - 3.0 * b + 3.0 * a) * t + (3.0 * b - 6.0 * a)) * t * t + 3.0 * a * t;
        let (mut lo, mut hi) = (0.0, 1.0);
        for _ in 0..22 {
            let t = (lo + hi) / 2.0;
            if f(self.0, self.2, t) < x { lo = t } else { hi = t }
        }
        f(self.1, self.3, (lo + hi) / 2.0)
    }
}

// ---- text ----

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Face {
    /// General Sans 500
    Text,
    /// General Sans 600
    Strong,
    /// Consolas
    Mono,
}
/// How a text is set.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Type {
    pub face: Face,
    pub size: f32,
    /// height of a line, in sizes
    pub line: f32,
    /// every digit as wide as the others
    pub tabular: bool,
}
impl Type {
    pub const fn new(face: Face, size: f32) -> Type {
        Type { face, size, line: 1.35, tabular: false }
    }
    pub const fn line(self, line: f32) -> Type {
        Type { line, ..self }
    }
    pub const fn tabular(self) -> Type {
        Type { tabular: true, ..self }
    }
}
/// Where lines end when a text is wider than its room.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Wrap {
    /// 0: as many as it takes. After the last one comes an ellipsis.
    pub lines: u16,
    /// No short last line, as text-wrap: pretty.
    pub pretty: bool,
}
pub const ONE: Wrap = Wrap { lines: 1, pretty: false };
pub const ALL: Wrap = Wrap { lines: 0, pretty: false };
pub const PRETTY: Wrap = Wrap { lines: 0, pretty: true };

/// A text with its lines broken, ready to be drawn.
pub struct Laid {
    pub layout: IDWriteTextLayout,
    /// width of the widest line, height of all of them
    pub w: f32,
    pub h: f32,
    pub lines: Vec<Line>,
    pub line: f32,
    /// first baseline, from the top
    pub base: f32,
    pub clipped: bool,
    /// how far the letters reach above and below the line they stand on
    pub tall: (f32, f32),
    source: Vec<u16>,
}
/// One line: what part of the text is on it (UTF-16), and where that starts in the layout.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Line {
    pub from: usize,
    pub to: usize,
    pub at: usize,
    pub w: f32,
}
impl Laid {
    /// The character of the text (UTF-16) a point is nearest to.
    pub fn index(&self, x: f32, y: f32) -> usize {
        let n = ((y / self.line).floor().max(0.0) as usize).min(self.lines.len().saturating_sub(1));
        let Some(l) = self.lines.get(n) else { return 0 };
        let (mut after, mut inside, mut m) = (BOOL(0), BOOL(0), DWRITE_HIT_TEST_METRICS::default());
        unsafe { let _ = self.layout.HitTestPoint(x, (n as f32 + 0.5) * self.line, &mut after, &mut inside, &mut m); }
        (l.from + (m.textPosition as usize + if after.as_bool() { m.length as usize } else { 0 }).saturating_sub(l.at)).clamp(l.from, l.to)
    }
    /// Where the edge before a character is, from the left of its line, and that line.
    pub fn caret(&self, index: usize) -> (f32, usize) {
        let n = self.lines.iter().rposition(|l| l.from <= index).unwrap_or(0);
        let Some(l) = self.lines.get(n) else { return (0.0, 0) };
        let (mut x, mut y, mut m) = (0.0, 0.0, DWRITE_HIT_TEST_METRICS::default());
        unsafe { let _ = self.layout.HitTestTextPosition((l.at + index.min(l.to) - l.from) as u32, false, &mut x, &mut y, &mut m); }
        (x, n)
    }
    /// The areas a selection covers, one for each line.
    pub fn marked(&self, a: usize, b: usize) -> Vec<Rect> {
        let (a, b) = (a.min(b), a.max(b));
        let on = self.lines.iter().enumerate().filter(|(_, l)| a < l.to && b > l.from);
        on.map(|(n, l)| {
            let (x0, x1) = (self.caret_on(n, a.max(l.from)), self.caret_on(n, b.min(l.to)));
            Rect::new(x0, n as f32 * self.line, x1 - x0, self.line)
        }).collect()
    }
    fn caret_on(&self, n: usize, index: usize) -> f32 {
        let l = self.lines[n];
        let (mut x, mut y, mut m) = (0.0, 0.0, DWRITE_HIT_TEST_METRICS::default());
        unsafe { let _ = self.layout.HitTestTextPosition((l.at + index - l.from) as u32, false, &mut x, &mut y, &mut m); }
        x
    }
    pub fn part(&self, a: usize, b: usize) -> String {
        let n = self.source.len();
        String::from_utf16_lossy(&self.source[a.min(b).min(n)..a.max(b).min(n)])
    }
    pub fn len(&self) -> usize {
        self.source.len()
    }
    pub fn is_empty(&self) -> bool {
        self.source.is_empty()
    }
}

/// One piece that is never broken: its width, and whether a line may end after it.
#[derive(Clone, Copy, Debug)]
pub struct Piece {
    pub w: f32,
    pub len: usize,
    pub ends: bool,
    pub space: bool,
    pub newline: bool,
}
/// Whether a line may end between two letters of plain English, as a browser has it. Windows would break an address or yes/no after each slash.
fn ends_between(before: u16, a: u8, b: u8) -> bool {
    match a {
        b'-' if b.is_ascii_digit() => u8::try_from(before).is_ok_and(|c| c.is_ascii_alphanumeric()), // not after a minus
        b'-' => !b"!$),./:;?]}".contains(&b),
        b'?' => !b"!\"'),./:;?]}".contains(&b),
        b'$' | b'\'' | b'(' | b'/' | b'<' | b'@' | b'[' | b'^' | b'_' | b'`' | b'{' => false,
        a => !a.is_ascii_alphanumeric() && b"(<[{".contains(&b),
    }
}
/// Where lines end, as ranges of pieces without the spaces at their ends. Words too long for a line are cut, as with overflow-wrap: anywhere.
pub fn break_lines(all: &[Piece], room: f32, pretty: bool) -> Vec<(usize, usize)> {
    let mut out = vec![];
    let mut from = 0;
    loop {
        let to = (from..all.len()).find(|&i| all[i].newline).unwrap_or(all.len());
        paragraph(&all[from..to], from, room, pretty, &mut out);
        if to >= all.len() {
            return out;
        }
        from = to + 1;
        if from == all.len() {
            out.push((from, from));
            return out;
        }
    }
}
fn paragraph(all: &[Piece], base: usize, room: f32, pretty: bool, out: &mut Vec<(usize, usize)>) {
    let wide = |a: usize, b: usize| {
        let b = (a..b).rev().find(|&i| !all[i].space).map_or(a, |i| i + 1);
        (all[a..b].iter().map(|p| p.w).sum::<f32>(), b)
    };
    let mut lines: Vec<(usize, usize)> = vec![]; // from, and where the next one starts
    let mut a = 0;
    while a < all.len() {
        let (mut w, mut end, mut i) = (0.0, None, a);
        while i < all.len() {
            w += all[i].w;
            if w > room + 0.01 && !all[i].space {
                break;
            }
            i += 1;
            if all[i - 1].ends {
                end = Some(i);
            }
        }
        let next = if i == all.len() { i } else { end.unwrap_or(i.max(a + 1)) };
        lines.push((a, next));
        a = next;
    }
    if pretty && lines.len() > 1 && wide(lines[lines.len() - 1].0, all.len()).0 < room / 3.0 {
        // the last four lines once more, so that the last one is not left with a single short word
        let head = lines.len().saturating_sub(4);
        let (from, count) = (lines[head].0, lines.len() - head);
        let mut cuts = vec![from];
        cuts.extend((from + 1..all.len()).filter(|&i| all[i - 1].ends));
        cuts.push(all.len());
        let n = cuts.len();
        let mut best = vec![vec![(f32::INFINITY, 0usize); count + 1]; n];
        best[0][0] = (0.0, 0);
        for j in 1..n {
            for i in (0..j).rev() {
                let w = wide(cuts[i], cuts[j]).0;
                if w > room + 0.01 {
                    break;
                }
                let short = (room / 3.0 - w).max(0.0);
                let cost = if j == n - 1 { short * short } else { (room - w) * (room - w) };
                for k in 0..count {
                    let sum = best[i][k].0 + cost;
                    if sum < best[j][k + 1].0 {
                        best[j][k + 1] = (sum, i);
                    }
                }
            }
        }
        if best[n - 1][count].0.is_finite() {
            let (mut j, mut k, mut tail) = (n - 1, count, vec![]);
            while k > 0 {
                let i = best[j][k].1;
                tail.push((cuts[i], cuts[j]));
                (j, k) = (i, k - 1);
            }
            lines.truncate(head);
            lines.extend(tail.into_iter().rev());
        }
    }
    if lines.is_empty() {
        lines.push((0, 0));
    }
    out.extend(lines.iter().map(|&(a, b)| (base + a, base + wide(a, b).1)));
}

// ---- devices ----

pub struct Paint {
    pub d3d: ID3D11Device,
    pub device: ID2D1Device,
    factory: ID2D1Factory1,
    /// Draws into pictures. The window brings a context of its own.
    side: ID2D1DeviceContext,
    write: IDWriteFactory5,
    fonts: Option<IDWriteFontCollection1>,
    formats: RefCell<HashMap<(Face, u32), IDWriteTextFormat>>,
    heights: RefCell<HashMap<Face, (f32, f32)>>,
    tabular: IDWriteTypography,
    laid: RefCell<HashMap<u64, Rc<Laid>>>,
    icons: RefCell<HashMap<&'static str, ID2D1PathGeometry1>>,
    /// colors that run into each other: making them takes longer than drawing with them
    letters: IDWriteRenderingParams,
}

/// The two weights of General Sans, unpacked from the files that belong to Dive.
fn general_sans(write: &IDWriteFactory5) -> Result<IDWriteFontCollection1> {
    unsafe {
        let (loader, set) = (write.CreateInMemoryFontFileLoader()?, write.CreateFontSetBuilder()?);
        write.RegisterFontFileLoader(&loader)?;
        for weight in ["500", "600"] {
            let data = std::fs::read(dive_types::home().join("ui").join("fonts").join(format!("general-sans-{weight}.woff2")))
                .map_err(|e| windows::core::Error::new(windows::Win32::Foundation::E_FAIL, e.to_string()))?;
            let stream = write.UnpackFontFile(DWRITE_CONTAINER_TYPE_WOFF2, data.as_ptr().cast(), data.len() as u32)?;
            let (size, mut at, mut context) = (stream.GetFileSize()?, std::ptr::null_mut(), std::ptr::null_mut());
            stream.ReadFileFragment(&mut at, 0, size, &mut context)?;
            // without an owner the loader keeps a copy of its own
            let file = loader.CreateInMemoryFontFileReference(write, at, size as u32, None);
            stream.ReleaseFileFragment(context);
            set.AddFontFile(&file?)?;
        }
        write.CreateFontCollectionFromFontSet(&set.CreateFontSet()?)
    }
}

impl Paint {
    /// soft: draws with the processor instead of the graphics card, for tests on machines without one.
    pub fn new(soft: bool) -> Result<Rc<Paint>> {
        unsafe {
            let flags = D3D11_CREATE_DEVICE_BGRA_SUPPORT | D3D11_CREATE_DEVICE_PREVENT_INTERNAL_THREADING_OPTIMIZATIONS;
            let make = |kind| {
                let mut d = None;
                D3D11CreateDevice(None, kind, HMODULE::default(), flags, None, D3D11_SDK_VERSION, Some(&mut d), None, None)?;
                Ok::<_, windows::core::Error>(d.expect("a device"))
            };
            let d3d = if soft { make(D3D_DRIVER_TYPE_WARP)? } else { make(D3D_DRIVER_TYPE_HARDWARE).or_else(|_| make(D3D_DRIVER_TYPE_WARP))? };
            let factory: ID2D1Factory1 = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let device = factory.CreateDevice(&d3d.cast::<IDXGIDevice>()?)?;
            let side = device.CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)?;
            let write: IDWriteFactory5 = DWriteCreateFactory(DWRITE_FACTORY_TYPE_ISOLATED)?;
            let fonts = general_sans(&write).ok();
            let tabular = write.CreateTypography()?;
            // a list of features takes the place of the ones that are always on
            for tag in [DWRITE_FONT_FEATURE_TAG_TABULAR_FIGURES, DWRITE_FONT_FEATURE_TAG_KERNING, DWRITE_FONT_FEATURE_TAG_STANDARD_LIGATURES, DWRITE_FONT_FEATURE_TAG_CONTEXTUAL_ALTERNATES] {
                tabular.AddFontFeature(DWRITE_FONT_FEATURE { nameTag: tag, parameter: 1 })?;
            }
            let letters = write.cast::<IDWriteFactory3>()?.CreateCustomRenderingParams(2.2, 0.5, 0.5, 0.0, DWRITE_PIXEL_GEOMETRY_FLAT, DWRITE_RENDERING_MODE1_NATURAL_SYMMETRIC, DWRITE_GRID_FIT_MODE_DISABLED)?.cast()?;
            Ok(Rc::new(Paint { d3d, device, factory, side, write, fonts, formats: Default::default(), heights: Default::default(), tabular, laid: Default::default(), icons: Default::default(), letters }))
        }
    }
    fn family(&self, face: Face) -> (PCWSTR, Option<&IDWriteFontCollection1>, DWRITE_FONT_WEIGHT) {
        let weight = if face == Face::Strong { DWRITE_FONT_WEIGHT_SEMI_BOLD } else { DWRITE_FONT_WEIGHT_MEDIUM };
        match (face, &self.fonts) {
            (Face::Mono, _) => (w!("Consolas"), None, DWRITE_FONT_WEIGHT_NORMAL),
            // its 500 is the lightest there is. Asked for as normal, letters it does not have come from a normal font too, and not from a bold one
            (Face::Text, Some(f)) => (w!("General Sans"), Some(f), DWRITE_FONT_WEIGHT_NORMAL),
            (_, Some(f)) => (w!("General Sans"), Some(f), weight),
            _ => (w!("Segoe UI Variable Text"), None, weight),
        }
    }
    fn format(&self, face: Face, size: f32) -> Result<IDWriteTextFormat> {
        if let Some(f) = self.formats.borrow().get(&(face, size.to_bits())) {
            return Ok(f.clone());
        }
        let (name, fonts, weight) = self.family(face);
        let f = unsafe {
            let f = self.write.CreateTextFormat(name, fonts.map(|f| f.cast::<IDWriteFontCollection>()).transpose()?.as_ref(), weight, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, size, w!("en-us"))?;
            f.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
            f
        };
        self.formats.borrow_mut().insert((face, size.to_bits()), f.clone());
        Ok(f)
    }
    /// How far letters reach above and below the line they stand on, in whole pixels, as a browser counts it.
    pub fn reach(&self, face: Face, size: f32) -> (f32, f32) {
        let (up, down) = *self.heights.borrow_mut().entry(face).or_insert_with(|| self.measure(face).unwrap_or((0.96, 0.24)));
        ((up * size).round(), (down * size).round())
    }
    fn measure(&self, face: Face) -> Result<(f32, f32)> {
        let (name, fonts, weight) = self.family(face);
        unsafe {
            let all: IDWriteFontCollection = match fonts {
                Some(f) => f.cast()?,
                None => {
                    let mut all = None;
                    self.write.cast::<IDWriteFactory>()?.GetSystemFontCollection(&mut all, false)?;
                    all.expect("the fonts of Windows")
                }
            };
            let (mut index, mut there) = (0, BOOL(0));
            all.FindFamilyName(name, &mut index, &mut there)?;
            let font = all.GetFontFamily(index)?.GetFirstMatchingFont(weight, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL)?;
            let mut m = DWRITE_FONT_METRICS::default();
            font.GetMetrics(&mut m);
            Ok((m.ascent as f32 / m.designUnitsPerEm as f32, m.descent as f32 / m.designUnitsPerEm as f32))
        }
    }
    fn layout(&self, text: &[u16], t: Type) -> Result<IDWriteTextLayout> {
        unsafe {
            let l = self.write.CreateTextLayout(text, &self.format(t.face, t.size)?, 100000.0, 100000.0)?;
            let all = DWRITE_TEXT_RANGE { startPosition: 0, length: text.len() as u32 };
            if t.tabular {
                l.SetTypography(&self.tabular, all)?;
            }
            Ok(l)
        }
    }
    /// A text with its lines broken for this much room. Kept, because the same words are drawn again and again.
    pub fn text(&self, text: &str, t: Type, room: f32, wrap: Wrap) -> Rc<Laid> {
        let mut h = DefaultHasher::new();
        (text, t.face, t.size.to_bits(), t.line.to_bits(), t.tabular, room.to_bits(), wrap).hash(&mut h);
        let key = h.finish();
        if let Some(l) = self.laid.borrow().get(&key) {
            return l.clone();
        }
        let l = Rc::new(self.lay(text, t, room, wrap).or_else(|_| self.lay("?", t, room, wrap)).expect("DirectWrite sets a letter"));
        let mut all = self.laid.borrow_mut();
        if all.len() > 800 {
            all.clear();
        }
        all.insert(key, l.clone());
        l
    }
    /// Its letters, with their widths and where a line may end.
    pub fn pieces(&self, text: &[u16], t: Type) -> Result<Vec<Piece>> {
        let (layout, mut count) = (self.layout(text, t)?, 0);
        unsafe {
            let _ = layout.GetClusterMetrics(None, &mut count);
            let mut all = vec![DWRITE_CLUSTER_METRICS::default(); count as usize];
            layout.GetClusterMetrics(Some(&mut all), &mut count)?;
            let mut out: Vec<Piece> = all.iter().map(|c| Piece { w: c.width, len: c.length as usize, ends: c._bitfield & 1 != 0, space: c._bitfield & 2 != 0, newline: c._bitfield & 4 != 0 }).collect();
            let (mut at, mut before) = (0, 0);
            for p in &mut out {
                if let (Some(a), Some(b)) = (text.get(at), text.get(at + p.len)) {
                    if p.len == 1 && [a, b].iter().all(|c| (33..127).contains(*c)) {
                        p.ends = ends_between(before, *a as u8, *b as u8);
                    }
                    before = *a;
                }
                at += p.len;
            }
            Ok(out)
        }
    }
    fn lay(&self, text: &str, t: Type, room: f32, wrap: Wrap) -> Result<Laid> {
        let source: Vec<u16> = if wrap.lines == 1 { text.replace(['\n', '\r'], " ") } else { text.replace("\r\n", "\n") }.encode_utf16().collect();
        let all = self.pieces(&source, t)?;
        let at: Vec<usize> = std::iter::once(0).chain(all.iter().scan(0, |n, p| { *n += p.len; Some(*n) })).collect();
        let width = |a: usize, b: usize| all[a..b].iter().map(|p| p.w).sum::<f32>();
        let mut lines = if wrap.lines == 1 { vec![(0, all.iter().rposition(|p| !p.space).map_or(0, |i| i + 1))] } else { break_lines(&all, room, wrap.pretty) };
        let mut dots = false;
        if wrap.lines > 0 && (lines.len() > wrap.lines as usize || wrap.lines == 1 && width(0, lines[0].1) > room + 0.01) {
            lines.truncate(wrap.lines as usize);
            dots = true;
            let more = self.pieces(&[0x2026], t)?.iter().map(|p| p.w).sum::<f32>();
            let l = lines.last_mut().expect("a line");
            while l.1 > l.0 && width(l.0, l.1) + more > room {
                l.1 -= 1;
            }
        }
        let (mut shown, mut out) = (Vec::with_capacity(source.len() + lines.len() + 1), vec![]);
        for (n, &(a, b)) in lines.iter().enumerate() {
            if n > 0 {
                shown.push(10);
            }
            out.push(Line { from: at[a], to: at[b], at: shown.len(), w: width(a, b) });
            shown.extend_from_slice(&source[at[a]..at[b]]);
        }
        if dots {
            shown.push(0x2026);
        }
        let (layout, (up, down), line) = (self.layout(&shown, t)?, self.reach(t.face, t.size), (t.size * t.line * 64.0).floor() / 64.0); // a browser adds heights up in 64ths
        let base = ((line - up - down) / 2.0).floor() + up; // whole pixels, as a browser sets it
        unsafe {
            layout.cast::<IDWriteTextFormat>()?.SetLineSpacing(DWRITE_LINE_SPACING_METHOD_UNIFORM, line, base)?;
            let mut m = DWRITE_TEXT_METRICS::default();
            layout.GetMetrics(&mut m)?;
            Ok(Laid { layout, w: m.width, h: line * out.len() as f32, lines: out, line, base, clipped: dots, tall: (up, down), source })
        }
    }
    pub fn path(&self, winding: bool, draw: impl FnOnce(&Path)) -> Result<ID2D1PathGeometry1> {
        unsafe {
            let g = self.factory.CreatePathGeometry()?;
            let sink = g.Open()?;
            sink.SetFillMode(if winding { D2D1_FILL_MODE_WINDING } else { D2D1_FILL_MODE_ALTERNATE });
            let p = Path { sink, open: Cell::new(false) };
            draw(&p);
            p.end(false);
            p.sink.Close()?;
            Ok(g)
        }
    }
    fn icon(&self, name: &str) -> Option<ID2D1PathGeometry1> {
        let (key, d) = ICONS.iter().find(|i| i.0 == name)?;
        if let Some(g) = self.icons.borrow().get(key) {
            return Some(g.clone());
        }
        let g = self.path(true, |p| svg(p, d)).ok()?;
        self.icons.borrow_mut().insert(key, g.clone());
        Some(g)
    }
    /// Draws into a picture in memory: the same drawing a window gets, without one.
    pub fn picture(&self, w: u32, h: u32, scale: f32, draw: impl FnOnce(&Canvas)) -> Result<Shot> {
        unsafe {
            let (bgra, size) = (D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED }, D2D_SIZE_U { width: w, height: h });
            let make = |options| self.side.CreateBitmap(size, None, 0, &D2D1_BITMAP_PROPERTIES1 { pixelFormat: bgra, dpiX: 96.0, dpiY: 96.0, bitmapOptions: options, colorContext: Default::default() });
            let (on, back) = (make(D2D1_BITMAP_OPTIONS_TARGET)?, make(D2D1_BITMAP_OPTIONS_CPU_READ | D2D1_BITMAP_OPTIONS_CANNOT_DRAW)?);
            let dc = self.device.CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)?;
            dc.SetTarget(&on);
            dc.BeginDraw();
            dc.Clear(None);
            draw(&Canvas::new(self, &dc, Vector2::new(0.0, 0.0), scale)?);
            dc.EndDraw(None, None)?;
            back.CopyFromBitmap(None, &on, None)?;
            let map = back.Map(D2D1_MAP_OPTIONS_READ)?;
            let mut bgra = Vec::with_capacity((w * h * 4) as usize);
            for y in 0..h as usize {
                bgra.extend_from_slice(std::slice::from_raw_parts(map.bits.add(y * map.pitch as usize), w as usize * 4));
            }
            back.Unmap()?;
            Ok(Shot { w, h, bgra })
        }
    }
}

/// A picture in memory: blue, green, red, alpha, with the colors already multiplied by alpha.
#[derive(Clone, PartialEq)]
pub struct Shot {
    pub w: u32,
    pub h: u32,
    pub bgra: Vec<u8>,
}
impl Shot {
    pub fn at(&self, x: u32, y: u32) -> [u8; 4] {
        let i = ((y * self.w + x) * 4) as usize;
        [self.bgra[i + 2], self.bgra[i + 1], self.bgra[i], self.bgra[i + 3]]
    }
    /// With the colors as they are, not multiplied by alpha.
    pub fn straight(&self) -> Vec<u8> {
        let plain = |c: &[u8]| {
            let f = |v: u8| if c[3] == 0 { 0 } else { ((v as u32 * 255 + c[3] as u32 / 2) / c[3] as u32).min(255) as u8 };
            [f(c[0]), f(c[1]), f(c[2]), c[3]]
        };
        self.bgra.chunks_exact(4).flat_map(plain).collect()
    }
    pub fn png(&self) -> Vec<u8> {
        let (mut rgba, mut out) = (self.straight(), std::io::Cursor::new(vec![]));
        rgba.chunks_exact_mut(4).for_each(|c| c.swap(0, 2));
        if let Some(i) = image::RgbaImage::from_raw(self.w, self.h, rgba) {
            let _ = i.write_to(&mut out, image::ImageFormat::Png);
        }
        out.into_inner()
    }
}

/// Outlines, in the words of a canvas.
pub struct Path {
    sink: ID2D1GeometrySink,
    open: Cell<bool>,
}
impl Path {
    fn end(&self, closed: bool) {
        if self.open.replace(false) {
            unsafe { self.sink.EndFigure(if closed { D2D1_FIGURE_END_CLOSED } else { D2D1_FIGURE_END_OPEN }) }
        }
    }
    pub fn start(&self, x: f32, y: f32) {
        self.end(false);
        self.open.set(true);
        unsafe { self.sink.BeginFigure(Vector2::new(x, y), D2D1_FIGURE_BEGIN_FILLED) }
    }
    pub fn line(&self, x: f32, y: f32) {
        unsafe { self.sink.AddLine(Vector2::new(x, y)) }
    }
    pub fn curve(&self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        unsafe { self.sink.AddBezier(&D2D1_BEZIER_SEGMENT { point1: Vector2::new(x1, y1), point2: Vector2::new(x2, y2), point3: Vector2::new(x, y) }) }
    }
    #[allow(clippy::too_many_arguments)]
    pub fn arc(&self, rx: f32, ry: f32, turn: f32, large: bool, sweep: bool, x: f32, y: f32) {
        let (sweep, large) = (if sweep { D2D1_SWEEP_DIRECTION_CLOCKWISE } else { D2D1_SWEEP_DIRECTION_COUNTER_CLOCKWISE }, if large { D2D1_ARC_SIZE_LARGE } else { D2D1_ARC_SIZE_SMALL });
        unsafe { self.sink.AddArc(&D2D1_ARC_SEGMENT { point: Vector2::new(x, y), size: D2D_SIZE_F { width: rx, height: ry }, rotationAngle: turn, sweepDirection: sweep, arcSize: large }) }
    }
    pub fn close(&self) {
        self.end(true);
    }
}

/// The outline of an icon, from the d of an SVG path.
pub fn svg(p: &Path, d: &str) {
    for s in svg_steps(d) {
        match s {
            Step::Start(x, y) => p.start(x, y),
            Step::Line(x, y) => p.line(x, y),
            Step::Curve(a, b, c, d, x, y) => p.curve(a, b, c, d, x, y),
            Step::Arc(rx, ry, turn, large, sweep, x, y) => p.arc(rx, ry, turn, large, sweep, x, y),
            Step::Close => p.close(),
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    Start(f32, f32),
    Line(f32, f32),
    Curve(f32, f32, f32, f32, f32, f32),
    Arc(f32, f32, f32, bool, bool, f32, f32),
    Close,
}
pub fn svg_steps(d: &str) -> Vec<Step> {
    let (b, mut i, mut out) = (d.as_bytes(), 0, vec![]);
    let gap = |i: &mut usize| while *i < b.len() && (b[*i] == b' ' || b[*i] == b',') { *i += 1 };
    let number = |i: &mut usize| {
        gap(i);
        let (from, mut dot) = (*i, false);
        if *i < b.len() && (b[*i] == b'-' || b[*i] == b'+') {
            *i += 1;
        }
        while *i < b.len() && (b[*i].is_ascii_digit() || b[*i] == b'.' && !dot) {
            dot |= b[*i] == b'.';
            *i += 1;
        }
        d[from..*i].parse::<f32>().unwrap_or(0.0)
    };
    let flag = |i: &mut usize| {
        gap(i);
        *i += 1;
        b.get(*i - 1) == Some(&b'1')
    };
    let (mut x, mut y, mut sx, mut sy, mut cx, mut cy, mut what, mut open) = (0.0, 0.0, 0.0, 0.0, 0.0, 0.0, b'M', false);
    loop {
        gap(&mut i);
        let Some(&c) = b.get(i) else { return out };
        if c.is_ascii_alphabetic() {
            what = c;
            i += 1;
        } else if what.eq_ignore_ascii_case(&b'z') {
            return out;
        }
        let (ox, oy) = if what.is_ascii_lowercase() { (x, y) } else { (0.0, 0.0) };
        let kind = what.to_ascii_lowercase();
        if !open && !matches!(kind, b'm' | b'z') {
            out.push(Step::Start(x, y));
            open = true;
        }
        let turned;
        match kind {
            b'm' => {
                (x, y) = (ox + number(&mut i), oy + number(&mut i));
                (sx, sy, open) = (x, y, true);
                out.push(Step::Start(x, y));
                what = if what == b'm' { b'l' } else { b'L' };
                turned = (x, y);
            }
            b'l' | b'h' | b'v' => {
                if kind != b'v' {
                    x = ox + number(&mut i);
                }
                if kind != b'h' {
                    y = oy + number(&mut i);
                }
                out.push(Step::Line(x, y));
                turned = (x, y);
            }
            b'c' | b's' => {
                let (x1, y1) = if kind == b'c' { (ox + number(&mut i), oy + number(&mut i)) } else { (2.0 * x - cx, 2.0 * y - cy) };
                let (x2, y2) = (ox + number(&mut i), oy + number(&mut i));
                (x, y) = (ox + number(&mut i), oy + number(&mut i));
                out.push(Step::Curve(x1, y1, x2, y2, x, y));
                turned = (x2, y2);
            }
            b'a' => {
                let (rx, ry, turn, large, sweep) = (number(&mut i), number(&mut i), number(&mut i), flag(&mut i), flag(&mut i));
                (x, y) = (ox + number(&mut i), oy + number(&mut i));
                out.push(Step::Arc(rx, ry, turn, large, sweep, x, y));
                turned = (x, y);
            }
            b'z' => {
                out.push(Step::Close);
                (x, y, open) = (sx, sy, false);
                turned = (x, y);
            }
            _ => return out,
        }
        (cx, cy) = turned;
    }
}

/// Something to draw on, in Dive's own pixels (96 to an inch), whatever the screen has.
pub struct Canvas<'a> {
    pub p: &'a Paint,
    pub dc: ID2D1DeviceContext,
    /// from Dive's pixels to those of the screen
    base: Cell<Matrix3x2>,
    pub scale: f32,
    alpha: Cell<f32>,
    brush: ID2D1SolidColorBrush,
}
impl<'a> Canvas<'a> {
    /// at: where the top left corner is on what the context draws on, in screen pixels.
    pub fn new(p: &'a Paint, dc: &ID2D1DeviceContext, at: Vector2, scale: f32) -> Result<Canvas<'a>> {
        unsafe {
            dc.SetDpi(96.0, 96.0);
            dc.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            dc.SetTextRenderingParams(&p.letters);
            let brush = dc.CreateSolidColorBrush(&D2D1_COLOR_F { r: 0.0, g: 0.0, b: 0.0, a: 1.0 }, None)?;
            let c = Canvas { p, dc: dc.clone(), base: Cell::new(Matrix3x2 { m11: scale, m12: 0.0, m21: 0.0, m22: scale, m31: at.x, m32: at.y }), scale, alpha: Cell::new(1.0), brush };
            c.dc.SetTransform(&c.base.get());
            Ok(c)
        }
    }
    fn paint(&self, c: Color) -> &ID2D1SolidColorBrush {
        unsafe { self.brush.SetColor(&c.d2d(self.alpha.get())) }
        &self.brush
    }
    /// Everything in here is moved by this first.
    pub fn with(&self, m: Matrix3x2, draw: impl FnOnce(&Self)) {
        let was = self.base.get();
        self.base.set(m * was);
        unsafe { self.dc.SetTransform(&self.base.get()) }
        draw(self);
        self.base.set(was);
        unsafe { self.dc.SetTransform(&was) }
    }
    /// Everything in here is this much there, each piece for itself.
    pub fn faint(&self, alpha: f32, draw: impl FnOnce(&Self)) {
        let was = self.alpha.replace(self.alpha.get() * alpha);
        draw(self);
        self.alpha.set(was);
    }
    /// The same, exactly there and not on whole pixels.
    pub fn cut(&self, r: Rect, draw: impl FnOnce(&Self)) {
        unsafe {
            self.dc.PushAxisAlignedClip(&r.d2d(), D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
            draw(self);
            self.dc.PopAxisAlignedClip();
        }
    }
    /// Only what is inside of these round corners shows.
    pub fn inside(&self, r: Rect, radius: f32, draw: impl FnOnce(&Self)) {
        unsafe {
            let Ok(shape) = self.dc.GetFactory().and_then(|f| f.CreateRoundedRectangleGeometry(&rounded(r, radius))) else { return self.cut(r, draw) };
            let mut l = D2D1_LAYER_PARAMETERS1 { contentBounds: r.d2d(), geometricMask: ManuallyDrop::new(shape.cast().ok()), maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, maskTransform: Matrix3x2::identity(), opacity: 1.0, opacityBrush: ManuallyDrop::new(None), layerOptions: D2D1_LAYER_OPTIONS1_NONE };
            self.dc.PushLayer(&l, None);
            draw(self);
            self.dc.PopLayer();
            ManuallyDrop::drop(&mut l.geometricMask);
        }
    }
    pub fn clip(&self, r: Rect, draw: impl FnOnce(&Self)) {
        self.cut(self.snap(r), draw);
    }
    /// With its edges on whole pixels of the screen, so that they are sharp.
    pub fn snap(&self, r: Rect) -> Rect {
        let m = self.base.get();
        if m.m12 != 0.0 || m.m21 != 0.0 {
            return r;
        }
        let (l, t) = ((r.x * m.m11 + m.m31).round(), (r.y * m.m22 + m.m32).round());
        let (right, bottom) = ((r.right() * m.m11 + m.m31).round(), (r.bottom() * m.m22 + m.m32).round());
        Rect::new((l - m.m31) / m.m11, (t - m.m32) / m.m22, (right - l) / m.m11, (bottom - t) / m.m22)
    }
    pub fn fill(&self, r: Rect, radius: f32, c: Color) {
        if c.a > 0.0 && !r.empty() {
            unsafe { self.dc.FillRoundedRectangle(&rounded(r, radius), self.paint(c)) }
        }
    }
    /// A line just inside the edge.
    pub fn ring(&self, r: Rect, radius: f32, wide: f32, c: Color) {
        let half = r.grow(-wide / 2.0);
        unsafe { self.dc.DrawRoundedRectangle(&rounded(half, (radius - wide / 2.0).max(0.0)), self.paint(c), wide, None) }
    }
    pub fn oval(&self, x: f32, y: f32, rx: f32, ry: f32, c: Color) {
        unsafe { self.dc.FillEllipse(&D2D1_ELLIPSE { point: Vector2::new(x, y), radiusX: rx, radiusY: ry }, self.paint(c)) }
    }
    pub fn shape(&self, g: &ID2D1PathGeometry1, c: Color) {
        unsafe { self.dc.FillGeometry(g, self.paint(c), None) }
    }
    /// x, y: the top left corner of the text's box.
    pub fn text(&self, t: &Laid, x: f32, y: f32, c: Color) {
        unsafe { self.dc.DrawTextLayout(Vector2::new(x, y), &t.layout, self.paint(c), D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT) }
    }
    /// An icon, turned by this many degrees around its middle.
    pub fn icon(&self, name: &str, x: f32, y: f32, size: f32, turn: f32, c: Color) {
        if let Some(g) = self.p.icon(name) {
            let mut m = Matrix3x2::scale(size / 256.0, size / 256.0) * Matrix3x2::translation(x, y);
            if turn != 0.0 {
                m = Matrix3x2::scale(size / 256.0, size / 256.0) * spin(turn, size / 2.0, size / 2.0) * Matrix3x2::translation(x, y);
            }
            self.with(m, |k| k.shape(&g, c));
        }
    }
}
/// Turned by this many degrees around a point.
pub fn spin(degrees: f32, x: f32, y: f32) -> Matrix3x2 {
    Matrix3x2::rotation_around(degrees, Vector2::new(x, y))
}
fn rounded(r: Rect, radius: f32) -> D2D1_ROUNDED_RECT {
    let k = radius.min(r.w / 2.0).min(r.h / 2.0).max(0.0);
    D2D1_ROUNDED_RECT { rect: r.d2d(), radiusX: k, radiusY: k }
}
/// The part of a window that has to be drawn again, on whole screen pixels.
pub fn pixels(r: Rect, scale: f32, w: i32, h: i32) -> RECT {
    RECT { left: ((r.x * scale).floor() as i32).clamp(0, w), top: ((r.y * scale).floor() as i32).clamp(0, h), right: ((r.right() * scale).ceil() as i32).clamp(0, w), bottom: ((r.bottom() * scale).ceil() as i32).clamp(0, h) }
}
