//! What stands around the cursor in the text field they are in, as the app tells it. Dictation needs it for spaces and capitals, and to notice that
//! somebody else changed the text.
use std::sync::mpsc::{Sender, channel};
use std::time::Duration;

use dive_desk::apart;
use dive_types::py;
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx};
use windows::Win32::UI::Accessibility::*;
use windows::core::{BSTR, Interface, Result};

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

fn text(r: &IUIAutomationTextRange, most: i32) -> Result<String> {
    let all: BSTR = unsafe { r.GetText(most)? };
    Ok(tidy(&String::from_utf16_lossy(&all)))
}
fn yes(v: windows::core::Result<windows::Win32::System::Variant::VARIANT>) -> bool {
    v.ok().and_then(|v| bool::try_from(&v).ok()).unwrap_or(false)
}
fn read(auto: &IUIAutomation) -> Result<Field> {
    unsafe {
        // on a desktop nobody sees Windows names no focus
        let e = if apart::here() { auto.ElementFromHandle(HWND(apart::focused() as _))? } else { auto.GetFocusedElement()? };
        if e.CurrentIsPassword().is_ok_and(|p| p.as_bool()) {
            return Ok(Field::Unknown);
        }
        let kind = e.CurrentControlType()?;
        let value = e.GetCurrentPattern(UIA_ValuePatternId).and_then(|p| p.cast::<IUIAutomationValuePattern>());
        let fixed = value.as_ref().is_ok_and(|v| v.CurrentIsReadOnly().is_ok_and(|r| r.as_bool()));
        let Ok(pattern) = e.GetCurrentPattern(UIA_TextPatternId).and_then(|p| p.cast::<IUIAutomationTextPattern>()) else {
            let still = [UIA_ButtonControlTypeId, UIA_CheckBoxControlTypeId, UIA_HyperlinkControlTypeId, UIA_ListItemControlTypeId, UIA_MenuItemControlTypeId, UIA_RadioButtonControlTypeId, UIA_TabItemControlTypeId, UIA_TreeItemControlTypeId, UIA_SliderControlTypeId, UIA_ImageControlTypeId];
            return Ok(if still.contains(&kind) && value.is_err() || fixed { Field::No } else { Field::Unknown });
        };
        let chosen = pattern.GetSelection()?;
        if chosen.Length()? == 0 {
            return Ok(if fixed { Field::No } else { Field::Unknown });
        }
        let at = chosen.GetElement(0)?;
        // a page or a document that is only there to be read. Terminals say so of themselves, too, and still take keys
        if yes(at.GetAttributeValue(UIA_IsReadOnlyAttributeId)) || fixed {
            return Ok(if kind == UIA_DocumentControlTypeId { Field::No } else { Field::Unknown });
        }
        let before = at.Clone()?;
        before.MoveEndpointByRange(TextPatternRangeEndpoint_End, &at, TextPatternRangeEndpoint_Start)?;
        before.MoveEndpointByUnit(TextPatternRangeEndpoint_Start, TextUnit_Character, -FAR)?;
        let after = at.Clone()?;
        after.MoveEndpointByRange(TextPatternRangeEndpoint_Start, &at, TextPatternRangeEndpoint_End)?;
        after.MoveEndpointByUnit(TextPatternRangeEndpoint_End, TextUnit_Character, AFTER)?;
        let before = text(&before, -1)?;
        Ok(Field::Text { before: py::tail(&before, FAR as usize).into(), chosen: text(&at, FAR)?, after: text(&after, AFTER)?.trim_end_matches('\n').into() })
    }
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
                let auto: Result<IUIAutomation> = unsafe {
                    let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
                    CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER)
                };
                for back in asked {
                    let _ = back.send(auto.as_ref().ok().and_then(|a| read(a).ok()).unwrap_or_default());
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
