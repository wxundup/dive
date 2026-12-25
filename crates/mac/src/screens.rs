//! The screens.
use dive_types::Area;
use objc2_core_foundation::CGRect;
use objc2_core_graphics::{CGDirectDisplayID, CGDisplayBounds, CGDisplayCopyDisplayMode, CGDisplayMode, CGGetActiveDisplayList, CGMainDisplayID};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Screen {
    pub id: CGDirectDisplayID,
    pub area: Area,
    /// how many real pixels there are to a point: 2 on every Mac with a Retina screen
    pub scale: f64,
}
pub fn area(r: CGRect) -> Area {
    (r.origin.x.round() as i32, r.origin.y.round() as i32, (r.origin.x + r.size.width).round() as i32, (r.origin.y + r.size.height).round() as i32)
}
/// All of them. The main one comes first, the others from left to right.
pub fn all() -> Vec<Screen> {
    let (mut ids, mut n) = ([0; 16], 0);
    // SAFETY: the list has room for as many as are asked for.
    unsafe { CGGetActiveDisplayList(ids.len() as u32, ids.as_mut_ptr(), &mut n) };
    let main = CGMainDisplayID();
    let mut out: Vec<Screen> = ids[..n as usize].iter().map(|&id| {
        let area = area(CGDisplayBounds(id));
        let mode = CGDisplayCopyDisplayMode(id);
        let real = CGDisplayMode::pixel_width(mode.as_deref()) as f64;
        Screen { id, area, scale: (real / f64::from((area.2 - area.0).max(1))).max(1.0) }
    }).collect();
    out.sort_by_key(|s| (s.id != main, s.area.0, s.area.1));
    out
}
/// The one with this place, or the nearest.
pub fn at(x: i32, y: i32) -> Option<Screen> {
    let far = |a: Area| i64::from((a.0 - x).max(x - a.2 + 1).max(0)).pow(2) + i64::from((a.1 - y).max(y - a.3 + 1).max(0)).pow(2);
    all().into_iter().min_by_key(|s| far(s.area))
}
