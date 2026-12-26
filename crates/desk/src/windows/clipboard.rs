//! The clipboard of Windows.
use dive_types::{Fault, Picture, Result, failed};
use std::time::Duration;
use windows::Win32::Foundation::{GlobalFree, HANDLE, HGLOBAL};
use windows::Win32::System::DataExchange::*;
use windows::Win32::System::Memory::*;
use windows::Win32::System::Ole::*;
use windows::core::HSTRING;

/// One form of what is on it: the number of the format, and the bytes.
pub type Piece = (u32, Vec<u8>);
const PRIVATE: [&str; 3] = ["ExcludeClipboardContentFromMonitorProcessing", "CanIncludeInClipboardHistory", "CanUploadToCloudClipboard"];
const UNICODE: u32 = CF_UNICODETEXT.0 as u32;

/// Goes up each time something is copied.
pub fn count() -> u32 { unsafe { GetClipboardSequenceNumber() } }
/// Lends the clipboard for a moment. What was on it comes back, and nothing Dive puts there gets into the clipboard history.
pub struct Clipboard {
    kept: Vec<Piece>,
}
struct Open;
impl Open {
    fn new() -> Result<Self> {
        for _ in 0..40 {
            if unsafe { OpenClipboard(None) }.is_ok() { return Ok(Self) }
            std::thread::sleep(Duration::from_millis(10));
        }
        failed("another program is holding the clipboard")
    }
    fn get(&self, format: u32) -> Option<Vec<u8>> {
        unsafe {
            let data = HGLOBAL(GetClipboardData(format).ok()?.0);
            let at = GlobalLock(data) as *const u8;
            if at.is_null() { return None }
            let bytes = std::slice::from_raw_parts(at, GlobalSize(data)).to_vec();
            let _ = GlobalUnlock(data);
            Some(bytes)
        }
    }
    fn set(&self, format: u32, bytes: &[u8]) {
        unsafe {
            let Ok(data) = GlobalAlloc(GMEM_MOVEABLE, bytes.len().max(1)) else { return };
            let at = GlobalLock(data) as *mut u8;
            if !at.is_null() {
                std::ptr::copy_nonoverlapping(bytes.as_ptr(), at, bytes.len());
                let _ = GlobalUnlock(data);
                if SetClipboardData(format, Some(HANDLE(data.0))).is_ok() { return } // it belongs to Windows now
            }
            let _ = GlobalFree(Some(data));
        }
    }
}
impl Drop for Open {
    fn drop(&mut self) {
        unsafe { let _ = CloseClipboard(); }
    }
}
pub fn unicode(text: &str) -> Piece {
    (UNICODE, text.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect())
}
impl Clipboard {
    pub fn lend() -> Result<Self> {
        let open = Open::new()?;
        let (mut kept, mut f) = (vec![], 0);
        loop {
            f = unsafe { EnumClipboardFormats(f) };
            if f == 0 { break }
            // handles rather than bytes; Windows makes the first again from the DIB
            if [CF_BITMAP, CF_PALETTE, CF_METAFILEPICT, CF_ENHMETAFILE, CF_OWNERDISPLAY, CF_DSPBITMAP, CF_DSPMETAFILEPICT, CF_DSPENHMETAFILE].iter().any(|h| h.0 as u32 == f) || (0x0300..0x0400).contains(&f) { continue }
            if let Some(bytes) = open.get(f) { kept.push((f, bytes)) }
        }
        Ok(Self { kept })
    }
    /// What was on it, without putting it back.
    pub fn into_kept(mut self) -> Vec<Piece> {
        let kept = std::mem::take(&mut self.kept);
        std::mem::forget(self);
        kept
    }
    pub fn fill(&self, what: &[Piece], private: bool) -> Result {
        Self::put(what, private)
    }
    pub fn put(what: &[Piece], private: bool) -> Result {
        let open = Open::new()?;
        unsafe { EmptyClipboard() }.map_err(|e| Fault::Failed(e.message()))?;
        for (f, bytes) in what { open.set(*f, bytes) }
        if private {
            for name in PRIVATE { open.set(unsafe { RegisterClipboardFormatW(&HSTRING::from(name)) }, &[0; 4]) }
        }
        Ok(())
    }
    pub fn text(&self) -> Result<String> {
        let open = Open::new()?;
        if unsafe { IsClipboardFormatAvailable(UNICODE) }.is_err() { return Ok(String::new()) }
        let units: Vec<u16> = open.get(UNICODE).unwrap_or_default().as_chunks::<2>().0.iter().map(|b| u16::from_le_bytes(*b)).take_while(|u| *u != 0).collect();
        Ok(String::from_utf16_lossy(&units))
    }
}
impl Drop for Clipboard {
    fn drop(&mut self) {
        let _ = Self::put(&self.kept, false);
    }
}

/// A picture in the two forms apps take: as PNG, and as Windows keeps it, from the lowest row up.
pub fn pictured(p: &Picture) -> Result<Vec<Piece>> {
    let mut png = std::io::Cursor::new(vec![]);
    image::write_buffer_with_format(&mut png, &p.rgb, p.w as u32, p.h as u32, image::ExtendedColorType::Rgb8, image::ImageFormat::Png).map_err(|e| Fault::Failed(e.to_string()))?;
    let mut dib = vec![];
    for n in [40, p.w as i32, p.h as i32] { dib.extend(n.to_le_bytes()) }
    for n in [1u16, 32] { dib.extend(n.to_le_bytes()) }
    for n in [0i32, (p.w * p.h * 4) as i32, 0, 0, 0, 0] { dib.extend(n.to_le_bytes()) }
    for row in p.rgb.chunks_exact((p.w * 3).max(1)).rev() { dib.extend(row.as_chunks::<3>().0.iter().flat_map(|c| [c[2], c[1], c[0], 255])) }
    Ok(vec![(unsafe { RegisterClipboardFormatW(&HSTRING::from("PNG")) }, png.into_inner()), (CF_DIB.0 as u32, dib)])
}
