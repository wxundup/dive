//! What Dive draws with on the screen. Colors, what is drawn when, and the measures of words are the same everywhere.
//! On Windows it is Direct2D and DirectWrite for lines and words, and DirectComposition to lay them over all windows (win). On a Mac it is CoreGraphics and CoreText, and Core Animation (mac).
//! Sheet is a see-through window that needs no memory of its own, Layer a piece of picture on it, Plate a picture in memory for tests and for looking past Dive's ink.
//! It stands alone, so that it can be joined with dive_ui::paint later.
use std::rc::Rc;
use std::sync::Arc;
use std::time::Instant;

use parking_lot::Mutex;

#[cfg(target_os = "macos")]
mod mac;
#[cfg(windows)]
mod win;
#[cfg(target_os = "macos")]
pub use mac::*;
#[cfg(windows)]
pub use win::*;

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

// --- fonts and photos -----------------------------------------------------------
pub const REGULAR: u32 = 400;
pub const SEMIBOLD: u32 = 600;
pub const BOLD: u32 = 700;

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

/// How wide words are in the font layouts are made for: Segoe UI Variable Text, and on a Mac its own font. That one sets small letters wider apart than large ones. Dive writes in another font, so the wide ones are taken for all sizes, and nothing is too narrow.
pub fn width(text: &str, size: f64) -> f64 {
    let at = if cfg!(target_os = "macos") { 13.0 } else { 100.0 };
    let measure = || -> Result<f64> { let t = tools()?; let f = t.face(at, REGULAR, true)?; Ok(t.line(&f, text)?.1 * size / at) };
    measure().unwrap_or_else(|_| text.chars().count() as f64 * size * 0.55)
}

/// A photo from a file, ready to be painted.
pub struct Photo {
    pub w: u32,
    pub h: u32,
    /// blue, green, red and a byte that is always 255
    bits: Vec<u8>,
}
impl Photo {
    pub fn open(path: &str) -> Option<Self> {
        let all = image::ImageReader::open(path).ok()?.with_guessed_format().ok()?.decode().ok()?.into_rgb8();
        let (w, h) = all.dimensions();
        (w > 1 && h > 1).then(|| Self { w, h, bits: all.pixels().flat_map(|p| [p[2], p[1], p[0], 255]).collect() })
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

/// a frame, in seconds
pub const FRAME: f64 = 0.016;
/// how long the device is kept at hand after the last thing has gone, in seconds: the next click is usually near
const KEEP: f64 = 20.0;

/// The things that are drawn, and what has to be known between two of their steps.
struct Turns {
    acts: Vec<Box<dyn Act>>,
    on: Canvas,
    /// since when nothing is shown, or 0
    empty: f64,
    failed: i32,
}
impl Turns {
    fn new(acts: Vec<Box<dyn FnOnce() -> Box<dyn Act> + Send>>) -> Self {
        Self { acts: acts.into_iter().map(|a| a()).collect(), on: Canvas::default(), empty: clock(), failed: 0 }
    }
    /// Lets each of them take a step, and shows it. Says what comes next and in how many seconds, or None as long as nobody rings.
    fn turn(&mut self) -> (Next, Option<f64>) {
        let (begun, mut next) = (clock(), Next::Nothing);
        for i in 0..self.acts.len() {
            match self.acts[i].step(&mut self.on, begun) {
                Ok(n) => { if n < next { next = n } }
                Err(e) => {
                    // the device was lost: begin anew, less and less often
                    eprintln!("glass: {e}");
                    self.forget();
                    self.on.dev = None;
                    self.failed += 1;
                    next = Next::At(begun + 0.05 * f64::from(1 << self.failed.min(7)));
                    break;
                }
            }
        }
        if let (Some(dev), true) = (&self.on.dev, next != Next::Nothing || self.empty == 0.0) {
            let _ = dev.commit();
        }
        if matches!(next, Next::Frame | Next::Told) { self.failed = 0 }
        if next != Next::Nothing { self.empty = 0.0 } else if self.empty == 0.0 { self.empty = begun }
        let now = clock();
        let wait = match next {
            Next::Frame => Some((begun + FRAME - now).max(0.001)),
            Next::At(t) => Some((t - now).max(0.001)),
            Next::Nothing if self.on.dev.is_some() => Some((self.empty + KEEP - now).max(0.001)),
            _ => None,
        };
        (next, wait)
    }
    /// After the wait: when nothing was shown for long enough, the device goes.
    fn waited(&mut self, next: Next) {
        if next == Next::Nothing && self.on.dev.is_some() && clock() >= self.empty + KEEP {
            self.on.dev = None;
        }
    }
    fn forget(&mut self) {
        self.acts.iter_mut().for_each(|a| a.forget());
    }
}
