//! macOS: the accessibility of the app in front.
use dive_types::py;

use super::{AFTER, FAR, Field, tidy};

pub fn reader() -> impl Fn() -> Field {
    || match dive_desk::screen::around(FAR as usize, AFTER as usize) {
        None => Field::Unknown,
        Some(None) => Field::No,
        Some(Some([before, chosen, after])) => Field::Text {
            before: py::tail(&tidy(&before), FAR as usize).into(),
            chosen: py::head(&tidy(&chosen), FAR as usize).into(),
            after: py::head(&tidy(&after), AFTER as usize).trim_end_matches('\n').into(),
        },
    }
}
