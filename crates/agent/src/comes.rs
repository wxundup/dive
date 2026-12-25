//! Waiting for an app that is coming up. No model and no list of controls is needed for that, and many apps have none while they load: a window has come, or the picture
//! has become another one and keeps still. Whoever waited then looks for itself. Looking too early costs a second, and looking too late is what they sit and wait for.
use std::collections::HashSet;

use dive_types::{Eyes, Hands, Picture};

/// seconds between two looks
pub const LOOK: f64 = 0.25;
/// seconds without any change after which it was there all along, by how often this has been waited for in a row
const NEVER: [f64; 4] = [2.5, 5.0, 10.0, 20.0];
/// seconds after the first change that something may keep moving, such as an animation
const MOVES: f64 = 5.0;
/// points compared across and down
const GRID: (usize, usize) = (72, 45);

pub struct Comes {
    hwnd: isize,
    /// the windows that were there
    first: HashSet<isize>,
    before: Vec<[u8; 3]>,
    last: Vec<[u8; 3]>,
    began: f64,
    moved: Option<f64>,
    still: usize,
    never: f64,
}
/// Some points of it, evenly spread.
fn points(p: &Picture) -> Vec<[u8; 3]> {
    if p.w < 2 || p.h < 2 { return vec![] }
    (0..GRID.0 * GRID.1).filter_map(|i| {
        let (x, y) = ((i % GRID.0 * 2 + 1) * p.w / (2 * GRID.0), (i / GRID.0 * 2 + 1) * p.h / (2 * GRID.1));
        p.rgb.get((y * p.w + x) * 3..)?.first_chunk::<3>().copied()
    }).collect()
}
/// Which part of them is another one, 0 to 1.
fn other(a: &[[u8; 3]], b: &[[u8; 3]]) -> f64 {
    if a.is_empty() || a.len() != b.len() { return 0.0 }
    a.iter().zip(b).filter(|(a, b)| a.iter().zip(*b).any(|(x, y)| x.abs_diff(*y) > 14)).count() as f64 / a.len() as f64
}
impl Comes {
    /// `seen`: the whole screen as it was when somebody last looked, if they did. What has come since then counts.
    pub fn new(eyes: &dyn Eyes, hands: &dyn Hands, hwnd: isize, tries: usize, seen: Option<&Picture>, now: f64) -> Self {
        let last = points(&Self::shot(eyes, hwnd));
        let before = seen.map(points).filter(|p| p.len() == last.len()).unwrap_or_else(|| last.clone());
        Self { hwnd, first: hands.windows().iter().map(|w| w.0).collect(), before, last, began: now, moved: None, still: 0, never: NEVER[tries.min(NEVER.len() - 1)] }
    }
    fn shot(eyes: &dyn Eyes, hwnd: isize) -> Picture {
        eyes.screens().get(eyes.screen_of(hwnd).max(1) - 1).map_or(Picture::new(0, 0), |s| eyes.grab(*s))
    }
    /// The window to go on in, once it is worth a look.
    pub fn look(&mut self, eyes: &dyn Eyes, hands: &dyn Hands, now: f64) -> Option<isize> {
        let there = hands.windows();
        let new = there.iter().find(|w| !self.first.contains(&w.0) && !w.1.trim().is_empty()).map(|w| w.0);
        let gone = self.first.contains(&self.hwnd) && !there.iter().any(|w| w.0 == self.hwnd);
        // what they do in another window meanwhile says nothing about this one
        let front = eyes.front();
        let shot = if front == self.hwnd || Some(front) == new || gone { points(&Self::shot(eyes, new.unwrap_or(self.hwnd))) } else { vec![] };
        let calm = shot.is_empty() || other(&shot, &self.last) < 0.01;
        self.still = if calm { self.still + 1 } else { 0 };
        if self.moved.is_none() && (new.is_some() || gone || other(&shot, &self.before) > 0.04) { self.moved = Some(now) }
        if !shot.is_empty() { self.last = shot }
        let ready = match self.moved {
            Some(at) => self.still >= 2 || now - at > MOVES,
            None => now - self.began > self.never,
        };
        ready.then(|| new.unwrap_or(if gone { front } else { self.hwnd }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn half(w: usize, share: f64) -> Picture {
        let mut p = Picture::new(w, 100);
        let n = p.rgb.len();
        p.rgb[..(n as f64 * share) as usize].fill(200);
        p
    }
    #[test]
    fn a_spinner_is_no_change_and_a_dialog_is() {
        let (empty, spins, dialog) = (points(&half(200, 0.0)), points(&half(200, 0.005)), points(&half(200, 0.2)));
        assert!(other(&empty, &spins) < 0.01 && other(&empty, &dialog) > 0.1 && other(&empty, &[]) == 0.0);
        assert!(points(&Picture::new(1, 1)).is_empty());
    }
}
