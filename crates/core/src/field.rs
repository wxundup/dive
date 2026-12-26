//! What stands around the cursor in the text field they are in, as the app tells it. Dictation needs it for spaces and capitals, and to notice that
//! somebody else changed the text.
use std::sync::mpsc::{Sender, channel};
use std::time::Duration;

#[cfg_attr(windows, path = "field_win.rs")]
#[cfg_attr(target_os = "macos", path = "field_mac.rs")]
mod os;

/// letters read before the cursor, and after it
pub const FAR: i32 = 2000;
const AFTER: i32 = 600;
/// seconds an app may take to answer
const PATIENCE: Duration = Duration::from_millis(350);

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Field {
    /// what they are in takes no text: a button, a list, a page to read
    No,
    /// the app does not say
    #[default]
    Unknown,
    /// at most FAR letters before the cursor. chosen: what is selected there
    Text { before: String, chosen: String, after: String },
}

/// As dictation counts it: one sign for the end of a line, and plain spaces.
pub fn tidy(s: &str) -> String {
    s.replace("\r\n", "\n").replace(['\r', '\u{b}', '\u{2029}'], "\n").replace(['\u{a0}', '\u{202f}'], " ").replace(['\u{200b}', '\u{fffc}', '\u{feff}'], "")
}

type Ask = Sender<Sender<Field>>;
/// Asks on a thread of its own, because an app that hangs would hold up whoever asks.
pub fn around() -> Field {
    static LINE: parking_lot::Mutex<Option<Ask>> = parking_lot::Mutex::new(None);
    let (to, from) = channel();
    {
        let mut line = LINE.lock();
        if line.as_ref().is_none_or(|l| l.send(to.clone()).is_err()) {
            let (ask, asked) = channel::<Sender<Field>>();
            let _ = ask.send(to.clone());
            *line = Some(ask);
            let _ = std::thread::Builder::new().name("field".into()).spawn(move || {
                let read = os::reader();
                for back in asked {
                    let _ = back.send(read());
                }
            });
        }
    }
    drop(to);
    from.recv_timeout(PATIENCE).unwrap_or_else(|_| {
        *LINE.lock() = None; // the next one does not wait behind the app that hangs
        Field::Unknown
    })
}
