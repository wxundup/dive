//! Just enough drawing for the pictures the pretend desktops show: rectangles, ellipses, thick lines and text.
use std::sync::LazyLock;

use ab_glyph::{Font, FontVec, PxScale, ScaleFont, point};
use dive_types::Picture;
use dive_types::here::MAC;

pub type Rgb = [u8; 3];
/// "#rgb", "#rrggbb" or the names the games use.
pub fn color(s: &str) -> Rgb {
    let hex = |h: &str| u8::from_str_radix(h, 16).unwrap_or(0);
    match (s, s.len()) {
        ("white", _) => [255; 3],
        ("black", _) => [0; 3],
        (_, 4) => [hex(&s[1..2]) * 17, hex(&s[2..3]) * 17, hex(&s[3..4]) * 17],
        _ => [hex(&s[1..3]), hex(&s[3..5]), hex(&s[5..7])],
    }
}

fn load(name: &str) -> Option<FontVec> {
    let folder = if MAC { "/System/Library/Fonts/Supplemental".into() } else { format!("{}/Fonts", std::env::var("WINDIR").unwrap_or_else(|_| "C:/Windows".into())) };
    FontVec::try_from_vec(std::fs::read(format!("{folder}/{name}")).ok()?).ok()
}
static REGULAR: LazyLock<Option<FontVec>> = LazyLock::new(|| load(if MAC { "Arial.ttf" } else { "segoeui.ttf" }));
static BOLD: LazyLock<Option<FontVec>> = LazyLock::new(|| load(if MAC { "Arial Bold.ttf" } else { "segoeuib.ttf" }));

pub struct Draw(pub Picture);
impl Draw {
    pub fn new(w: usize, h: usize, fill: &str) -> Self {
        Draw(Picture { w, h, rgb: color(fill).repeat(w * h) })
    }
    fn put(&mut self, x: i64, y: i64, c: Rgb) {
        if x >= 0 && y >= 0 && (x as usize) < self.0.w && (y as usize) < self.0.h {
            let i = (y as usize * self.0.w + x as usize) * 3;
            self.0.rgb[i..i + 3].copy_from_slice(&c);
        }
    }
    /// A filled rectangle, both corners included as Pillow does it.
    pub fn fill(&mut self, a: (f64, f64, f64, f64), c: &str) {
        let c = color(c);
        let (l, t) = (a.0.round().max(0.0) as usize, a.1.round().max(0.0) as usize);
        let (r, b) = (((a.2.round() + 1.0).max(0.0) as usize).min(self.0.w), ((a.3.round() + 1.0).max(0.0) as usize).min(self.0.h));
        if l >= r {
            return;
        }
        for y in t..b {
            let row = &mut self.0.rgb[(y * self.0.w + l) * 3..(y * self.0.w + r) * 3];
            row.as_chunks_mut::<3>().0.iter_mut().for_each(|p| *p = c);
        }
    }
    pub fn outline(&mut self, a: (f64, f64, f64, f64), c: &str, width: f64) {
        let w = width - 1.0;
        for side in [(a.0, a.1, a.2, a.1 + w), (a.0, a.3 - w, a.2, a.3), (a.0, a.1, a.0 + w, a.3), (a.2 - w, a.1, a.2, a.3)] {
            self.fill(side, c);
        }
    }
    pub fn ellipse(&mut self, a: (f64, f64, f64, f64), c: &str) {
        let (cx, cy, rx, ry, c) = ((a.0 + a.2) / 2.0, (a.1 + a.3) / 2.0, (a.2 - a.0) / 2.0, (a.3 - a.1) / 2.0, color(c));
        if rx <= 0.0 || ry <= 0.0 {
            return;
        }
        for y in a.1.floor() as i64..=a.3.ceil() as i64 {
            for x in a.0.floor() as i64..=a.2.ceil() as i64 {
                if ((x as f64 - cx) / (rx + 0.25)).powi(2) + ((y as f64 - cy) / (ry + 0.25)).powi(2) <= 1.0 {
                    self.put(x, y, c);
                }
            }
        }
    }
    /// A line through the points, with round joints.
    pub fn line(&mut self, points: &[(f64, f64)], c: &str, width: f64) {
        let (col, r) = (color(c), (width / 2.0).max(0.5));
        for pair in points.windows(2) {
            let ((x0, y0), (x1, y1)) = (pair[0], pair[1]);
            let (dx, dy) = (x1 - x0, y1 - y0);
            let long = dx * dx + dy * dy;
            for y in (y0.min(y1) - r).floor() as i64..=(y0.max(y1) + r).ceil() as i64 {
                for x in (x0.min(x1) - r).floor() as i64..=(x0.max(x1) + r).ceil() as i64 {
                    let t = if long == 0.0 { 0.0 } else { (((x as f64 - x0) * dx + (y as f64 - y0) * dy) / long).clamp(0.0, 1.0) };
                    if (x as f64 - x0 - t * dx).hypot(y as f64 - y0 - t * dy) <= r {
                        self.put(x, y, col);
                    }
                }
            }
        }
    }
    /// Text with its top left corner at (x, y), or centered there.
    pub fn text(&mut self, x: f64, y: f64, text: &str, c: &str, size: f32, bold: bool, centered: bool) {
        let Some(font) = (if bold { &*BOLD } else { &*REGULAR }) else { return };
        // Pillow's size is the em, ab_glyph's the height of the line
        let scale = PxScale::from(size * font.height_unscaled() / font.units_per_em().unwrap_or(2048.0));
        let f = font.as_scaled(scale);
        let wide: f32 = text.chars().map(|ch| f.h_advance(f.glyph_id(ch))).sum();
        let (mut at, top) = if centered { (x as f32 - wide / 2.0, y as f32 - (f.ascent() - f.descent()) / 2.0) } else { (x as f32, y as f32) };
        let ink = color(c);
        for ch in text.chars() {
            let glyph = f.glyph_id(ch).with_scale_and_position(scale, point(at, top + f.ascent()));
            at += f.h_advance(f.glyph_id(ch));
            let Some(o) = font.outline_glyph(glyph) else { continue };
            let (l, t) = (o.px_bounds().min.x as i64, o.px_bounds().min.y as i64);
            o.draw(|gx, gy, cover| {
                let (px, py) = (l + gx as i64, t + gy as i64);
                if cover > 0.0 && px >= 0 && py >= 0 && (px as usize) < self.0.w && (py as usize) < self.0.h {
                    let i = (py as usize * self.0.w + px as usize) * 3;
                    let cover = cover.min(1.0);
                    for k in 0..3 {
                        self.0.rgb[i + k] = (self.0.rgb[i + k] as f32 * (1.0 - cover) + ink[k] as f32 * cover) as u8;
                    }
                }
            });
        }
    }
}
