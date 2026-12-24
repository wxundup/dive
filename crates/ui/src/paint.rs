//! The base everything of Dive that is seen is drawn with: Direct2D on the graphics card, text with DirectWrite in General Sans,
//! icons, soft shadows, springs. The same scene can be drawn into a window or into a picture in memory.
use crate::icons::ICONS;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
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
pub const EASE_IN_OUT: Ease = Ease(0.42, 0.0, 0.58, 1.0);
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

/// How a spring pulls.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pull {
    pub stiffness: f64,
    pub damping: f64,
    pub mass: f64,
}
/// A value on a spring. It always starts from where it is and how fast it moves now, so it can be sent somewhere else at any time.
#[derive(Clone, Copy, Debug)]
pub struct Spring {
    pub to: f64,
    from: f64,
    speed: f64,
    began: f64,
    pull: Pull,
    pub still: bool,
}
impl Spring {
    pub fn at_rest(v: f64) -> Spring {
        Spring { to: v, from: v, speed: 0.0, began: 0.0, pull: Pull { stiffness: 1.0, damping: 1.0, mass: 1.0 }, still: true }
    }
    /// Already moving, so many a second.
    pub fn thrown(from: f64, speed: f64, to: f64, pull: Pull, now: f64) -> Spring {
        Spring { to, from, speed, began: now, pull, still: false }
    }
    /// Value and speed (a second) at a time in milliseconds, worked out exactly, so it does not depend on how often it is asked.
    pub fn at(&self, now: f64) -> (f64, f64) {
        if self.still {
            return (self.to, 0.0);
        }
        let (t, p) = (((now - self.began) / 1000.0).max(0.0), self.pull);
        let (w, x0) = ((p.stiffness / p.mass).sqrt(), self.to - self.from);
        let (z, v0) = (p.damping / (2.0 * (p.stiffness * p.mass).sqrt()), -self.speed);
        // x: how far it still has to go
        let (x, v) = if z < 1.0 {
            let (d, e) = (w * (1.0 - z * z).sqrt(), (-z * w * t).exp());
            let b = (v0 + z * w * x0) / d;
            let (s, c) = (d * t).sin_cos();
            (e * (x0 * c + b * s), e * ((b * d - z * w * x0) * c - (x0 * d + z * w * b) * s))
        } else if z == 1.0 {
            let (e, b) = ((-w * t).exp(), v0 + w * x0);
            (e * (x0 + b * t), e * (b - w * (x0 + b * t)))
        } else {
            let d = w * (z * z - 1.0).sqrt();
            let (r1, r2) = (-z * w + d, -z * w - d);
            let a = (v0 - r2 * x0) / (r1 - r2);
            let (e1, e2) = ((r1 * t).exp(), (r2 * t).exp());
            (a * e1 + (x0 - a) * e2, a * r1 * e1 + (x0 - a) * r2 * e2)
        };
        (self.to - x, -v)
    }
    pub fn send(&mut self, to: f64, pull: Pull, now: f64) {
        if self.to == to {
            return;
        }
        let (v, speed) = self.at(now);
        *self = Spring { to, from: v, speed, began: now, pull, still: false };
    }
    pub fn jump(&mut self, to: f64) {
        *self = Spring::at_rest(to);
    }
    /// Where it is now. It comes to rest once nobody could see it move.
    pub fn step(&mut self, now: f64) -> f64 {
        let (v, speed) = self.at(now);
        if !self.still && (self.to - v).abs() <= 0.5 && speed.abs() <= 2.0 && now > self.began {
            self.still = true;
            return self.to;
        }
        v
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
    pub const fn tabular(self) -> Type {
        Type { tabular: true, ..self }
    }
    pub const fn line(self, line: f32) -> Type {
        Type { line, ..self }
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
    /// Draws into pictures and records what gets a shadow. The window brings a context of its own.
    side: ID2D1DeviceContext,
    write: IDWriteFactory5,
    fonts: Option<IDWriteFontCollection1>,
    formats: RefCell<HashMap<(Face, u32), IDWriteTextFormat>>,
    heights: RefCell<HashMap<Face, (f32, f32)>>,
    tabular: IDWriteTypography,
    laid: RefCell<HashMap<u64, Rc<Laid>>>,
    icons: RefCell<HashMap<&'static str, ID2D1PathGeometry1>>,
    round_ends: ID2D1StrokeStyle1,
    /// the last wide shadow, and the last drawing that was kept
    shadow: RefCell<Option<([u32; 8], ID2D1Bitmap1)>>,
    kept: RefCell<Option<Kept>>,
    /// colors that run into each other: making them takes longer than drawing with them
    runs: RefCell<HashMap<u64, ID2D1GradientStopCollection>>,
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
            let round_ends = factory.CreateStrokeStyle(&D2D1_STROKE_STYLE_PROPERTIES1 { startCap: D2D1_CAP_STYLE_ROUND, endCap: D2D1_CAP_STYLE_ROUND, dashCap: D2D1_CAP_STYLE_ROUND, lineJoin: D2D1_LINE_JOIN_ROUND, miterLimit: 10.0, ..Default::default() }, None)?;
            let letters = write.cast::<IDWriteFactory3>()?.CreateCustomRenderingParams(2.2, 0.5, 0.5, 0.0, DWRITE_PIXEL_GEOMETRY_FLAT, DWRITE_RENDERING_MODE1_NATURAL_SYMMETRIC, DWRITE_GRID_FIT_MODE_DISABLED)?.cast()?;
            Ok(Rc::new(Paint { d3d, device, factory, side, write, fonts, formats: Default::default(), heights: Default::default(), tabular, laid: Default::default(), icons: Default::default(), round_ends, shadow: Default::default(), kept: Default::default(), runs: Default::default(), letters }))
        }
    }
    pub fn has_fonts(&self) -> bool {
        self.fonts.is_some()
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
    pub fn quad(&self, x1: f32, y1: f32, x: f32, y: f32) {
        unsafe { self.sink.AddQuadraticBezier(&D2D1_QUADRATIC_BEZIER_SEGMENT { point1: Vector2::new(x1, y1), point2: Vector2::new(x, y) }) }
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
    pub fn moved(&self, x: f32, y: f32, draw: impl FnOnce(&Self)) {
        self.with(Matrix3x2::translation(x, y), draw);
    }
    /// Everything in here is this much there, each piece for itself.
    pub fn faint(&self, alpha: f32, draw: impl FnOnce(&Self)) {
        let was = self.alpha.replace(self.alpha.get() * alpha);
        draw(self);
        self.alpha.set(was);
    }
    /// Everything in here is this much there, as one picture.
    pub fn fade(&self, alpha: f32, draw: impl FnOnce(&Self)) {
        if alpha >= 0.999 {
            return draw(self);
        }
        if alpha > 0.001 {
            self.layer(None, alpha, draw);
        }
    }
    fn layer(&self, shape: Option<&ID2D1Geometry>, opacity: f32, draw: impl FnOnce(&Self)) {
        let all = D2D_RECT_F { left: f32::NEG_INFINITY, top: f32::NEG_INFINITY, right: f32::INFINITY, bottom: f32::INFINITY };
        let mut l = D2D1_LAYER_PARAMETERS1 { contentBounds: all, maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, maskTransform: Matrix3x2::identity(), opacity, layerOptions: D2D1_LAYER_OPTIONS1_NONE, ..Default::default() };
        l.geometricMask = std::mem::ManuallyDrop::new(shape.cloned());
        unsafe {
            self.dc.PushLayer(&l, None);
            std::mem::ManuallyDrop::drop(&mut l.geometricMask);
            draw(self);
            self.dc.PopLayer();
        }
    }
    pub fn clip(&self, r: Rect, draw: impl FnOnce(&Self)) {
        self.cut(self.snap(r), draw);
    }
    /// The same, exactly there and not on whole pixels.
    pub fn cut(&self, r: Rect, draw: impl FnOnce(&Self)) {
        unsafe {
            self.dc.PushAxisAlignedClip(&r.d2d(), D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
            draw(self);
            self.dc.PopAxisAlignedClip();
        }
    }
    /// Only what is inside a shape with round corners shows.
    pub fn clip_round(&self, r: Rect, radius: f32, draw: impl FnOnce(&Self)) {
        let shape = unsafe { self.p.factory.CreateRoundedRectangleGeometry(&rounded(r, radius)) };
        match shape.and_then(|s| s.cast::<ID2D1Geometry>()) {
            Ok(s) => self.layer(Some(&s), 1.0, draw),
            Err(_) => self.clip(r, draw),
        }
    }
    pub fn clip_path(&self, g: &ID2D1PathGeometry1, draw: impl FnOnce(&Self)) {
        if let Ok(g) = g.cast::<ID2D1Geometry>() {
            self.layer(Some(&g), 1.0, draw);
        }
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
    pub fn line(&self, a: (f32, f32), b: (f32, f32), wide: f32, c: Color) {
        unsafe { self.dc.DrawLine(Vector2::new(a.0, a.1), Vector2::new(b.0, b.1), self.paint(c), wide, None) }
    }
    pub fn shape(&self, g: &ID2D1PathGeometry1, c: Color) {
        unsafe { self.dc.FillGeometry(g, self.paint(c), None) }
    }
    pub fn stroke(&self, g: &ID2D1PathGeometry1, wide: f32, round: bool, c: Color) {
        unsafe { self.dc.DrawGeometry(g, self.paint(c), wide, if round { self.p.round_ends.cast::<ID2D1StrokeStyle>().ok() } else { None }.as_ref()) }
    }
    /// From one color at the top to others further down: (y, color).
    pub fn shape_down(&self, g: &ID2D1PathGeometry1, stops: &[(f32, Color)]) {
        let (Some(a), Some(b)) = (stops.first(), stops.last()) else { return };
        let all: Vec<_> = stops.iter().map(|s| ((s.0 - a.0) / (b.0 - a.0), s.1)).collect();
        self.shape_along(g, (0.0, a.0), (0.0, b.0), &all);
    }
    fn stops(&self, t: &ID2D1RenderTarget, stops: &[(f32, Color)]) -> Result<ID2D1GradientStopCollection> {
        let all: Vec<_> = stops.iter().map(|s| D2D1_GRADIENT_STOP { position: s.0, color: s.1.d2d(self.alpha.get()) }).collect();
        let mut h = DefaultHasher::new();
        all.iter().flat_map(|s| [s.position, s.color.r, s.color.g, s.color.b, s.color.a]).for_each(|v| v.to_bits().hash(&mut h));
        let (key, mut runs) = (h.finish(), self.p.runs.borrow_mut());
        if let Some(r) = runs.get(&key) {
            return Ok(r.clone());
        }
        let made = unsafe { t.CreateGradientStopCollection(&all, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP) }?;
        if runs.len() >= 96 {
            runs.clear(); // something fades, and every step of that is new
        }
        runs.insert(key, made.clone());
        Ok(made)
    }
    /// From one color to others on the way from a to b: (0 to 1, color).
    pub fn shape_along(&self, g: &ID2D1PathGeometry1, a: (f32, f32), b: (f32, f32), stops: &[(f32, Color)]) {
        unsafe {
            let line = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES { startPoint: Vector2::new(a.0, a.1), endPoint: Vector2::new(b.0, b.1) };
            let brush = self.dc.cast::<ID2D1RenderTarget>().and_then(|t| t.CreateLinearGradientBrush(&line, None, &self.stops(&t, stops)?));
            if let Ok(b) = brush {
                self.dc.FillGeometry(g, &b, None);
            }
        }
    }
    /// An oval without an edge: this color in the middle, nothing left of it at the rim.
    pub fn soft(&self, x: f32, y: f32, rx: f32, ry: f32, c: Color) {
        unsafe {
            let round = D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES { center: Vector2::new(x, y), gradientOriginOffset: Vector2::new(0.0, 0.0), radiusX: rx, radiusY: ry };
            let fall = [(0.0, c), (0.45, c.alpha(c.a * 0.74)), (0.75, c.alpha(c.a * 0.24)), (1.0, c.alpha(0.0))];
            let brush = self.dc.cast::<ID2D1RenderTarget>().and_then(|t| t.CreateRadialGradientBrush(&round, None, &self.stops(&t, &fall)?));
            if let Ok(b) = brush {
                self.dc.FillEllipse(&D2D1_ELLIPSE { point: Vector2::new(x, y), radiusX: rx, radiusY: ry }, &b);
            }
        }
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
    /// The soft shadow of a box with round corners, as in CSS: moved down by dy, blurred.
    pub fn shadow(&self, r: Rect, radius: f32, dy: f32, blur: f32, c: Color) {
        let (soft, r) = (blur / 2.0, Rect::new(r.x, r.y + dy, r.w, r.h));
        if soft * self.scale > 3.0 {
            let _ = self.wide_shadow(r, radius, soft, c);
            return;
        }
        // a thin one: boxes over each other, each a pixel larger and fainter. What lies under the box itself is covered anyway
        let (step, mut under) = (1.0 / self.scale, 0.0);
        for n in (0..=(soft * 3.0 * self.scale).ceil() as i32).rev() {
            let at = n as f32 * step;
            let want = c.a * beyond(at / soft);
            self.fill(r.grow(at + step / 2.0), radius + at + step / 2.0, c.alpha((want - under) / (1.0 - under)));
            under = want;
        }
    }
    /// Worked out here on a coarse grid, which is all that so soft a thing needs, and kept until its size changes.
    /// Its middle is the same everywhere, so a large box takes no longer than a small one.
    fn wide_shadow(&self, r: Rect, radius: f32, soft: f32, c: Color) -> Result<()> {
        const CELL: f32 = 4.0;
        let (far, radius) = ((soft * 3.0 / CELL).ceil() * CELL, radius.min(r.w / 2.0).min(r.h / 2.0));
        let most = 2.0 * (far + (radius / CELL).ceil() * CELL) + CELL * 2.0;
        let (w, h) = (r.w.min(most), r.h.min(most));
        let (nx, ny) = (((w + far * 2.0) / CELL).ceil() as usize, ((h + far * 2.0) / CELL).ceil() as usize);
        let key = [w, h, radius, soft, c.r, c.g, c.b, c.a].map(f32::to_bits);
        let mut kept = self.p.shadow.borrow_mut();
        if kept.as_ref().is_none_or(|k| k.0 != key) {
            let mut a = vec![0.0f32; nx * ny];
            for (i, v) in a.iter_mut().enumerate() {
                // how far this cell is outside of the box
                let (x, y) = (((i % nx) as f32 + 0.5) * CELL - far - w / 2.0, ((i / nx) as f32 + 0.5) * CELL - far - h / 2.0);
                let (x, y) = (x.abs() - w / 2.0 + radius, y.abs() - h / 2.0 + radius);
                let out = x.max(0.0).hypot(y.max(0.0)) + x.max(y).min(0.0) - radius;
                *v = (0.5 - out / CELL).clamp(0.0, 1.0);
            }
            // drawing it larger makes it a little softer again
            let s = (soft * soft - CELL * CELL / 6.0).sqrt() / CELL;
            let mut k: Vec<f32> = (0..=(s * 3.0).ceil() as i32).map(|n| (-(n * n) as f32 / (2.0 * s * s)).exp()).collect();
            let sum = k[0] + 2.0 * k[1..].iter().sum::<f32>();
            k.iter_mut().for_each(|v| *v /= sum);
            let mut b = vec![0.0f32; nx * ny];
            for (from, to) in a.chunks_exact(nx).zip(b.chunks_exact_mut(nx)) {
                for (n, k) in k.iter().enumerate() {
                    for x in 0..nx {
                        let (l, r) = (x.checked_sub(n).map_or(0.0, |i| from[i]), from.get(x + n).copied().unwrap_or(0.0));
                        to[x] += k * if n == 0 { l } else { l + r };
                    }
                }
            }
            a.fill(0.0);
            for (n, k) in k.iter().enumerate() {
                for y in 0..ny {
                    for from in [y.checked_sub(n), Some(y + n).filter(|v| *v < ny && n > 0)].into_iter().flatten() {
                        for x in 0..nx {
                            a[y * nx + x] += k * b[from * nx + x];
                        }
                    }
                }
            }
            let pixels: Vec<u8> = a.iter().flat_map(|v| [c.b, c.g, c.r, 1.0].map(|p| (p * c.a * v * 255.0).round() as u8)).collect();
            let size = D2D_SIZE_U { width: nx as u32, height: ny as u32 };
            let look = D2D1_BITMAP_PROPERTIES1 { pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED }, dpiX: 96.0, dpiY: 96.0, ..Default::default() };
            *kept = Some((key, unsafe { self.p.side.CreateBitmap(size, Some(pixels.as_ptr().cast()), nx as u32 * 4, &look)? }));
        }
        let Some((_, picture)) = kept.as_ref() else { return Ok(()) };
        // left and top part, the middle drawn as long as it takes, right and bottom part: (from in the picture, how much of it, where to, how long)
        let cuts = |n: usize, small: f32, whole: f32| {
            let all = n as f32 * CELL;
            let half = ((small + far * 2.0) / 2.0 / CELL).floor() * CELL;
            if whole <= small { vec![(0.0, all, 0.0, all)] } else { vec![(0.0, half, 0.0, half), (half, CELL, half, whole - small + CELL), (half + CELL, all - half - CELL, half + CELL + whole - small, all - half - CELL)] }
        };
        for (sx, sw, x, w) in cuts(nx, w, r.w) {
            for &(sy, sh, y, h) in &cuts(ny, h, r.h) {
                let from = Rect::new(sx / CELL, sy / CELL, sw / CELL, sh / CELL);
                let to = Rect::new(r.x - far + x, r.y - far + y, w, h);
                unsafe { self.dc.DrawBitmap(picture, Some(&to.d2d()), self.alpha.get(), D2D1_INTERPOLATION_MODE_LINEAR, Some(&from.d2d()), None) }
            }
        }
        Ok(())
    }
    /// Draws something that stands still most of the time, with its soft shadow under it, and keeps the picture until key changes.
    /// room: how far it reaches, with the shadow.
    pub fn kept(&self, key: u64, room: Rect, soft: f32, dy: f32, c: Color, draw: impl Fn(&Canvas)) {
        let m = self.base.get();
        // the same part of a pixel, so that it is as sharp as drawn here
        let (x, y) = (room.x * m.m11 + m.m31, room.y * m.m22 + m.m32);
        let (left, top) = (x.floor(), y.floor());
        let size = D2D_SIZE_U { width: (room.w * self.scale).ceil() as u32 + 2, height: (room.h * self.scale).ceil() as u32 + 2 };
        let mut h = DefaultHasher::new();
        (key, size.width, size.height, ((x - left) * 64.0) as i32, ((y - top) * 64.0) as i32, self.scale.to_bits()).hash(&mut h);
        let key = h.finish();
        let mut kept = self.p.kept.borrow_mut();
        if kept.as_ref().is_none_or(|k| k.key != key) {
            let was = kept.take();
            match self.keep(was, key, size, Vector2::new(m.m31 - left, m.m32 - top), soft, dy, c, &draw) {
                Ok(k) => *kept = Some(k),
                Err(_) => return draw(self),
            }
        }
        if let Some(k) = kept.as_ref() {
            unsafe {
                self.dc.SetTransform(&Matrix3x2::identity());
                let to = D2D_RECT_F { left, top, right: left + size.width as f32, bottom: top + size.height as f32 };
                self.dc.DrawBitmap(&k.whole, Some(&to), self.alpha.get(), D2D1_INTERPOLATION_MODE_NEAREST_NEIGHBOR, None, None);
                self.dc.SetTransform(&m);
            }
        }
    }
    #[allow(clippy::too_many_arguments)]
    fn keep(&self, was: Option<Kept>, key: u64, size: D2D_SIZE_U, at: Vector2, soft: f32, dy: f32, c: Color, draw: &dyn Fn(&Canvas)) -> Result<Kept> {
        unsafe {
            let side = &self.p.side;
            let mut k = match was.filter(|k| k.size == (size.width, size.height)) {
                Some(k) => k,
                None => {
                    let look = D2D1_BITMAP_PROPERTIES1 { pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED }, dpiX: 96.0, dpiY: 96.0, bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET, ..Default::default() };
                    let (plain, whole) = (side.CreateBitmap(size, None, 0, &look)?, side.CreateBitmap(size, None, 0, &look)?);
                    let blur = side.CreateEffect(&CLSID_D2D1Shadow)?;
                    blur.SetInput(0, &plain, true);
                    Kept { key, size: (size.width, size.height), plain, whole, blur }
                }
            };
            k.key = key;
            k.blur.SetValue(D2D1_SHADOW_PROP_BLUR_STANDARD_DEVIATION.0 as u32, D2D1_PROPERTY_TYPE_UNKNOWN, &(soft * self.scale).to_ne_bytes())?;
            let color: Vec<u8> = [c.r, c.g, c.b, c.a].iter().flat_map(|v| v.to_ne_bytes()).collect();
            k.blur.SetValue(D2D1_SHADOW_PROP_COLOR.0 as u32, D2D1_PROPERTY_TYPE_UNKNOWN, &color)?;
            side.SetTarget(&k.plain);
            side.BeginDraw();
            side.SetTransform(&Matrix3x2::identity());
            side.Clear(None);
            let canvas = Canvas::new(self.p, side, at, self.scale)?;
            draw(&canvas);
            side.SetTransform(&Matrix3x2::identity());
            side.SetTarget(&k.whole);
            side.Clear(None);
            side.SetTransform(&Matrix3x2::translation(0.0, dy * self.scale));
            side.DrawImage(&k.blur.GetOutput()?, None, None, D2D1_INTERPOLATION_MODE_LINEAR, D2D1_COMPOSITE_MODE_SOURCE_OVER);
            side.SetTransform(&Matrix3x2::identity());
            side.DrawBitmap(&k.plain, None, 1.0, D2D1_INTERPOLATION_MODE_NEAREST_NEIGHBOR, None, None);
            let done = side.EndDraw(None, None);
            side.SetTarget(None);
            done.map(|_| k)
        }
    }
}
/// A drawing that is kept as a picture: without its shadow, and with it.
struct Kept {
    key: u64,
    size: (u32, u32),
    plain: ID2D1Bitmap1,
    whole: ID2D1Bitmap1,
    blur: ID2D1Effect,
}
/// How much of a soft edge is left this many times its softness outside of it.
fn beyond(x: f32) -> f32 {
    let t = 1.0 / (1.0 + 0.2316419 * x);
    0.398_942_3 * (-x * x / 2.0).exp() * t * (0.319_381_53 + t * (-0.356_563_78 + t * (1.781_477_9 + t * (-1.821_256 + t * 1.330_274_4))))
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
