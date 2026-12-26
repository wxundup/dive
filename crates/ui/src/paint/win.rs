//! Windows: Direct2D on the graphics card, text with DirectWrite.
use super::{Color, Face, Kept, Laid, Line, Piece, Rect, Shot, Type};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::mem::ManuallyDrop;
use std::rc::Rc;
use windows::Win32::Foundation::HMODULE;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::Direct3D::*;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::IDXGIDevice;
use windows::core::{BOOL, Interface, PCWSTR, w};
pub use windows::core::Result;
pub use windows_numerics::{Matrix3x2, Vector2};

/// An outline that is ready to be filled.
pub type Shape = ID2D1PathGeometry1;

impl Color {
    fn d2d(self, alpha: f32) -> D2D1_COLOR_F {
        D2D1_COLOR_F { r: self.r, g: self.g, b: self.b, a: self.a * alpha }
    }
}
impl Rect {
    fn d2d(&self) -> D2D_RECT_F {
        D2D_RECT_F { left: self.x, top: self.y, right: self.right(), bottom: self.bottom() }
    }
}

/// Lines as they are drawn.
pub(super) struct Layout(IDWriteTextLayout);
impl Layout {
    /// The place in what is set (UTF-16) that a point is nearest to. y: in the middle of its line.
    pub(super) fn at(&self, x: f32, y: f32) -> usize {
        let (mut after, mut inside, mut m) = (BOOL(0), BOOL(0), DWRITE_HIT_TEST_METRICS::default());
        unsafe { let _ = self.0.HitTestPoint(x, y, &mut after, &mut inside, &mut m); }
        m.textPosition as usize + if after.as_bool() { m.length as usize } else { 0 }
    }
    /// How far from the left the edge before this place is.
    pub(super) fn edge(&self, at: usize) -> f32 {
        let (mut x, mut y, mut m) = (0.0, 0.0, DWRITE_HIT_TEST_METRICS::default());
        unsafe { let _ = self.0.HitTestTextPosition(at as u32, false, &mut x, &mut y, &mut m); }
        x
    }
}

pub struct Paint {
    pub d3d: ID3D11Device,
    pub device: ID2D1Device,
    factory: ID2D1Factory1,
    /// Draws into pictures. The window brings a context of its own.
    side: ID2D1DeviceContext,
    write: IDWriteFactory5,
    fonts: Option<IDWriteFontCollection1>,
    formats: RefCell<HashMap<(Face, u32), IDWriteTextFormat>>,
    tabular: IDWriteTypography,
    /// colors that run into each other: making them takes longer than drawing with them
    letters: IDWriteRenderingParams,
    pub(super) kept: Kept,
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
            Ok(Rc::new(Paint { d3d, device, factory, side, write, fonts, formats: Default::default(), tabular, letters, kept: Kept::default() }))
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
    pub(super) fn measure(&self, face: Face) -> Result<(f32, f32)> {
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
    /// Its letters as DirectWrite has them, with their widths and where a line may end.
    pub(super) fn letters(&self, text: &[u16], t: Type) -> Result<Vec<Piece>> {
        let (layout, mut count) = (self.layout(text, t)?, 0);
        unsafe {
            let _ = layout.GetClusterMetrics(None, &mut count);
            let mut all = vec![DWRITE_CLUSTER_METRICS::default(); count as usize];
            layout.GetClusterMetrics(Some(&mut all), &mut count)?;
            Ok(all.iter().map(|c| Piece { w: c.width, len: c.length as usize, ends: c._bitfield & 1 != 0, space: c._bitfield & 2 != 0, newline: c._bitfield & 4 != 0 }).collect())
        }
    }
    /// Sets lines that are broken already. Their width comes with them.
    pub(super) fn set(&self, shown: &[u16], t: Type, _: &[Line], line: f32, base: f32) -> Result<(Layout, f32)> {
        let layout = self.layout(shown, t)?;
        unsafe {
            layout.cast::<IDWriteTextFormat>()?.SetLineSpacing(DWRITE_LINE_SPACING_METHOD_UNIFORM, line, base)?;
            let mut m = DWRITE_TEXT_METRICS::default();
            layout.GetMetrics(&mut m)?;
            Ok((Layout(layout), m.width))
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

/// Something to draw on, in Dive's own pixels (96 to an inch), whatever the screen has.
pub struct Canvas<'a> {
    pub p: &'a Paint,
    pub dc: ID2D1DeviceContext,
    /// from Dive's pixels to those of the screen
    pub(super) base: Cell<Matrix3x2>,
    pub scale: f32,
    pub(super) alpha: Cell<f32>,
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
    /// The same, exactly there and not on whole pixels.
    pub fn cut(&self, r: Rect, draw: impl FnOnce(&Self)) {
        unsafe {
            self.dc.PushAxisAlignedClip(&r.d2d(), D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
            draw(self);
            self.dc.PopAxisAlignedClip();
        }
    }
    /// Something else will cover what is in here. The graphics card draws it all the same as fast.
    pub fn around(&self, _: Rect, draw: impl Fn(&Self)) {
        draw(self);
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
        unsafe { self.dc.DrawTextLayout(Vector2::new(x, y), &t.layout.0, self.paint(c), D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT) }
    }
}
fn rounded(r: Rect, radius: f32) -> D2D1_ROUNDED_RECT {
    let k = radius.min(r.w / 2.0).min(r.h / 2.0).max(0.0);
    D2D1_ROUNDED_RECT { rect: r.d2d(), radiusX: k, radiusY: k }
}
