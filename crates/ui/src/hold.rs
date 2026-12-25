//! What the shape on the screen is clicked and carried with. The shape itself lets every click through, so where it rests a window lies over it that shows nothing
//! and takes the mouse there, and one over each answer next to a question. They are never larger than that, and gone while Dive clicks itself.
use crate::window::Hand;

#[cfg(target_os = "macos")]
mod mac;
#[cfg(windows)]
mod win;
#[cfg(target_os = "macos")]
use mac as sys;
#[cfg(windows)]
use win as sys;
pub(crate) use sys::make;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum What {
    Dot = 0,
    Yes = 1,
    No = 2,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mouse {
    Move,
    Down,
    Up,
    /// something else took the mouse away in the middle of it
    Lost,
}

pub(crate) struct Holds {
    /// over the dot, over yes and over no
    pub all: [Hand; 3],
    at: [Option<[i32; 4]>; 3],
    shown: bool,
}
impl Holds {
    pub fn new(all: [Hand; 3]) -> Holds {
        Holds { all, at: [None; 3], shown: false }
    }
    /// The dot's window stays even where it takes no mouse: a screen reader finds Dive there.
    pub fn put(&mut self, to: [Option<[i32; 4]>; 3]) {
        for (i, h) in self.all.into_iter().enumerate() {
            if to[i] == self.at[i] && self.shown {
                continue;
            }
            match to[i] {
                Some(at) => sys::lay(h, at, self.at[i].is_none() || !self.shown),
                None => sys::lift(h, i == 0),
            }
        }
        (self.at, self.shown) = (to, true);
    }
    /// None of them is there any more.
    pub fn hide(&mut self) {
        self.shown = false;
        self.all.into_iter().for_each(sys::hide);
    }
}
impl Drop for Holds {
    fn drop(&mut self) {
        self.all.into_iter().for_each(sys::destroy);
    }
}
