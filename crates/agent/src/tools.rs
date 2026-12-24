//! Draws with the tools of whatever drawing app is in front. What is clicked and dragged where is decided in dive_glass::tools.
use dive_glass::sketch::Item;
use dive_glass::tools::{self, Move, Tools};
use dive_types::View;

use crate::Agent;
use crate::py::R;

type Box4 = (f64, f64, f64, f64);

/// The largest part of the page where nothing is yet.
pub(crate) fn room(view: &View, page: Box4, k: f64) -> Box4 {
    let shot = view.shot.as_deref();
    let at = |x: f64, y: f64| shot.and_then(|s| { let (x, y) = (x - view.origin.0 as f64, y - view.origin.1 as f64); (x >= 0.0 && y >= 0.0 && (x as usize) < s.w && (y as usize) < s.h).then(|| s.at(x as usize, y as usize)) });
    tools::room(&view.elements, at, page, k)
}
impl Agent {
    pub(crate) fn draw_with(&self, tools: &Tools, items: &[Item], free: Box4, k: f64) -> R {
        let h = &*self.hands;
        let moves = match tools::plan(tools, items, free, k) { Ok(m) => m, Err(e) => return crate::py::run(e.to_string()) };
        for m in moves {
            match m {
                Move::Click((x, y), count) => h.click(x, y, "left", count, None)?,
                Move::Drag(points) => h.drag(&points, "left", None)?,
                Move::Type(text) => h.type_text(&text)?,
                Move::Pause(s) => h.pause(s)?,
                Move::Next => h.check()?,
            }
        }
        Ok(())
    }
}
