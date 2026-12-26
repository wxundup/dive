//! The picture of the window. The processor draws it, and what is done goes into memory that the graphics card reads by itself.
use super::*;
use crate::paint::{Canvas, Vector2, pixels};
use objc2_io_surface::{IOSurfaceLockOptions, IOSurfaceRef, kIOSurfaceBytesPerElement, kIOSurfaceColorSpace, kIOSurfaceHeight, kIOSurfacePixelFormat, kIOSurfaceWidth};
use objc2_core_foundation::{CFDictionary, CFNumber, CFString};

/// Sheets are cut to multiples of this many pixels, so that a window that is pulled larger does not need others for each picture.
const STEP: usize = 256;

pub(in crate::window) struct Glass {
    pane: Retained<Pane>,
    layer: Retained<CALayer>,
    /// what is drawn on. It always has all of the picture
    sheet: Option<(CFRetained<CGContext>, usize, usize)>,
    /// what is shown, one after the other. macOS may still read the last one when the next one comes
    shown: Vec<CFRetained<IOSurfaceRef>>,
    size: (usize, usize),
}
impl Glass {
    pub(in crate::window) fn new(_: &Paint, h: Hand) -> Result<Glass> {
        let pane = pane(h).ok_or("no window")?;
        let root = pane.contentView().and_then(|v| v.layer()).ok_or("nothing to draw on")?;
        let layer = CALayer::new();
        root.addSublayer(&layer);
        Ok(Glass { pane, layer, sheet: None, shown: vec![], size: (0, 0) })
    }
    /// Draws one part of the window anew.
    /// off: where the corner of what is drawn is in the window. part: None is all of it, with what is around it.
    pub(in crate::window) fn draw(&mut self, app: &App, scale: f32, (w, h): (i32, i32), off: (i32, i32), part: Option<Rect>) -> Result<()> {
        // a point has more pixels than one
        let dense = self.pane.dense();
        let (k, real) = (scale * dense, |v: i32| (v.max(1) as f32 * dense).round() as usize);
        let size = (real(w), real(h));
        let (wide, tall) = (size.0.next_multiple_of(STEP), size.1.next_multiple_of(STEP));
        let other = self.sheet.as_ref().is_none_or(|s| (s.1, s.2) != (wide, tall));
        if other {
            self.shown.clear();
            self.sheet = Some((app.p.sheet(wide as u32, tall as u32)?, wide, tall));
        }
        let fresh = std::mem::replace(&mut self.size, size) != size || other;
        let Some((sheet, ..)) = &self.sheet else { return Ok(()) };
        let [left, top, right, bottom] = match part.filter(|_| !fresh) {
            Some(p) => pixels(Rect::new(p.x + off.0 as f32 / scale, p.y + off.1 as f32 / scale, p.w, p.h), k, size.0 as i32, size.1 as i32),
            None => [0, 0, size.0 as i32, size.1 as i32],
        };
        if right <= left || bottom <= top {
            return Ok(());
        }
        let (c, cut) = (Some(&**sheet), CGRect { origin: CGPoint { x: f64::from(left), y: tall as f64 - f64::from(bottom) }, size: CGSize { width: f64::from(right - left), height: f64::from(bottom - top) } });
        CGContext::save_g_state(c);
        CGContext::clip_to_rect(c, cut);
        CGContext::clear_rect(c, cut);
        let drawn = Canvas::new(&app.p, sheet, Vector2::new(off.0 as f32 * dense, off.1 as f32 * dense), k).map(|c| app.draw(&c));
        CGContext::restore_g_state(c);
        drawn?;
        let picture = self.filled(size, wide, tall)?;
        // the window gets its new place and size together with what is in it
        CATransaction::begin();
        CATransaction::setDisableActions(true);
        self.pane.settle();
        self.layer.setFrame(CGRect { origin: CGPoint::default(), size: CGSize { width: f64::from(w), height: f64::from(h) } });
        // the picture is at the top of its sheet, and a layer counts from the bottom
        let used = CGSize { width: size.0 as f64 / wide as f64, height: size.1 as f64 / tall as f64 };
        self.layer.setContentsRect(CGRect { origin: CGPoint { x: 0.0, y: 1.0 - used.height }, size: used });
        let picture: &AnyObject = (*picture).as_ref();
        unsafe { self.layer.setContents(Some(picture)) };
        CATransaction::commit();
        Ok(())
    }
    /// Copies what was drawn to where the graphics card finds it. With a picture of the usual kind macOS would copy it too, and into new memory each time, which takes longer.
    fn filled(&mut self, (w, h): (usize, usize), wide: usize, tall: usize) -> Result<CFRetained<IOSurfaceRef>> {
        let to = match self.shown.iter().position(|s| !s.is_in_use()) {
            Some(i) => self.shown.remove(i),
            None => {
                // three are enough
                if self.shown.len() > 2 { self.shown.remove(0); }
                surface(wide, tall)?
            }
        };
        let from = self.sheet.as_ref().map(|s| Some(&*s.0)).ok_or("nothing drawn")?;
        let (all, long) = (CGBitmapContextGetData(from).cast::<u8>(), CGBitmapContextGetBytesPerRow(from));
        // SAFETY: both have this many rows, and each is as long as said. While it is locked nobody else changes it.
        unsafe {
            if all.is_null() || to.lock(IOSurfaceLockOptions::empty(), std::ptr::null_mut()) != 0 { return Err("no room for a picture") }
            let (there, step) = (to.base_address().as_ptr().cast::<u8>(), to.bytes_per_row());
            for y in 0..h { std::ptr::copy_nonoverlapping(all.add(y * long), there.add(y * step), w * 4) }
            to.unlock(IOSurfaceLockOptions::empty(), std::ptr::null_mut());
        }
        self.shown.push(to.clone());
        Ok(to)
    }
}
impl Drop for Glass {
    fn drop(&mut self) {
        self.layer.removeFromSuperlayer();
    }
}
/// Memory for a picture that the processor and the graphics card both have.
fn surface(w: usize, h: usize) -> Result<CFRetained<IOSurfaceRef>> {
    let n = |v: usize| CFNumber::new_i64(v as i64);
    let (w, h, four, kind) = (n(w), n(h), n(4), n(u32::from_be_bytes(*b"BGRA") as usize));
    unsafe {
        let names: [&CFString; 4] = [kIOSurfaceWidth, kIOSurfaceHeight, kIOSurfaceBytesPerElement, kIOSurfacePixelFormat];
        let s = IOSurfaceRef::new(CFDictionary::from_slices(&names, &[&*w, &*h, &*four, &*kind]).as_opaque()).ok_or("no room for a picture")?;
        // without its colors macOS would take them for those of the screen
        if let Some(colors) = CGColorSpace::with_name(Some(kCGColorSpaceSRGB)).and_then(|c| CGColorSpace::property_list(&c)) { s.set_value(kIOSurfaceColorSpace, &colors) }
        Ok(s)
    }
}
