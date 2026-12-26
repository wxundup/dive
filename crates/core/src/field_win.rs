//! Windows: UI Automation.
use dive_desk::apart;
use dive_types::py;
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx};
use windows::Win32::UI::Accessibility::*;
use windows::core::{BSTR, Interface, Result};

use super::{AFTER, FAR, Field, tidy};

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
/// Asks from the thread that made it.
pub fn reader() -> impl Fn() -> Field {
    let auto: Result<IUIAutomation> = unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER)
    };
    move || auto.as_ref().ok().and_then(|a| read(a).ok()).unwrap_or_default()
}
