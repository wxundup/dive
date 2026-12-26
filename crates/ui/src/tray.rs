//! The icon next to the clock and its menu.
use crate::paint::Shot;
use dive_types::Value;
use std::sync::Arc;

#[cfg(target_os = "macos")]
mod mac;
#[cfg(windows)]
mod win;
#[cfg(target_os = "macos")]
pub use mac::*;
#[cfg(windows)]
pub use win::*;

#[derive(Clone)]
pub struct Face {
    pub awake: Shot,
    pub asleep: Shot,
    pub listening: bool,
    /// only listens while a key is held: there is nothing to stop
    pub by_key: bool,
}
/// The shape as an icon: the dot, or the short line it is while it sleeps.
pub fn dot(size: u32, awake: bool) -> Shot {
    let (n, k) = (size as f32, size as f32 / 2.0);
    let (long, thick) = if awake { (0.0, 0.31 * n) } else { (0.27 * n, 0.105 * n) };
    let mut bgra = vec![0u8; (size * size * 4) as usize];
    for (i, p) in bgra.chunks_exact_mut(4).enumerate() {
        let (x, y) = ((i as u32 % size) as f32 + 0.5 - k, (i as u32 / size) as f32 + 0.5 - k);
        let a = (thick + 0.5 - (x.abs() - long).max(0.0).hypot(y)).clamp(0.0, 1.0);
        for (to, c) in p.iter_mut().zip([38.0, 84.0, 255.0, 255.0]) {
            *to = (c * a).round() as u8;
        }
    }
    Shot { w: size, h: size, bgra }
}
type Say = Arc<dyn Fn(&str, Value) + Send + Sync>;
