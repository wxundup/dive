//! Asks the program Everything (voidtools.com) where files are. It keeps a list of every file name on the PC, so it answers in hundredths of a second.
use crate::everything::Found;
use std::path::Path;
use std::sync::Once;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::*;
use windows::Win32::System::DataExchange::COPYDATASTRUCT;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{PCWSTR, w};

/// Nothing in these is a file somebody would ask for.
pub const SKIP: [&str; 12] = ["appdata", "node_modules", "windows", "program files", "program files (x86)", "programdata", "$recycle.bin", "system volume information", "site-packages", "__pycache__", "recovery", "windows.old"];

// from everything_ipc.h of its SDK
const QUERY2: usize = 18;
const NAME: u32 = 1;
const PLACE: u32 = 2;
const SIZE: u32 = 0x10;
const CHANGED: u32 = 0x40;
const LARGEST: u32 = 6;
const NEWEST: u32 = 14;
const REPLY: u32 = 0x4456;

/// None: Everything does not run or does not answer.
pub fn search(text: &str, largest: bool, most: u32) -> Option<Vec<Found>> {
    let text = text.to_string();
    std::thread::spawn(move || ask(&text, largest, most)).join().ok()? // the answer comes to a window, and that needs a thread of its own
}

/// The answer, once it is there.
type Came = std::cell::RefCell<Option<Vec<u8>>>;

fn ask(text: &str, largest: bool, most: u32) -> Option<Vec<Found>> {
    const CLASS: PCWSTR = w!("DiveAsksEverything");
    static ONCE: Once = Once::new();
    unsafe {
        let to = FindWindowW(w!("EVERYTHING_TASKBAR_NOTIFICATION"), None).or_else(|_| FindWindowW(w!("EVERYTHING_TASKBAR_NOTIFICATION_(1.5a)"), None)).ok()?;
        ONCE.call_once(|| { RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(heard), lpszClassName: CLASS, ..Default::default() }); });
        let mine = CreateWindowExW(WINDOW_EX_STYLE(0), CLASS, None, WINDOW_STYLE(0), 0, 0, 0, 0, Some(HWND_MESSAGE), None, None, None).ok()?;
        let came = Came::default();
        SetWindowLongPtrW(mine, GWLP_USERDATA, &raw const came as isize);
        let mut ask: Vec<u8> = [mine.0 as usize as u32, REPLY, 0, 0, most, NAME | PLACE | SIZE | CHANGED, if largest { LARGEST } else { NEWEST }].iter().flat_map(|n| n.to_le_bytes()).collect();
        ask.extend(text.encode_utf16().chain([0]).flat_map(u16::to_le_bytes));
        let sent = COPYDATASTRUCT { dwData: QUERY2, cbData: ask.len() as u32, lpData: ask.as_mut_ptr() as _ };
        let mut took = 0usize;
        let ok = SendMessageTimeoutW(to, WM_COPYDATA, WPARAM(mine.0 as usize), LPARAM(&raw const sent as isize), SMTO_ABORTIFHUNG, 1000, Some(&raw mut took));
        let begun = Instant::now();
        while ok.0 != 0 && took != 0 && came.borrow().is_none() && begun.elapsed() < Duration::from_secs(3) {
            MsgWaitForMultipleObjects(None, false, 50, QS_ALLINPUT);
            let mut m = MSG::default();
            while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() { DispatchMessageW(&m); }
        }
        let _ = DestroyWindow(mine);
        read(&came.take()?)
    }
}
unsafe extern "system" fn heard(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        if msg == WM_COPYDATA {
            let (sent, to) = (&*(lp.0 as *const COPYDATASTRUCT), GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const Came);
            if sent.dwData == REPLY as usize && !to.is_null() && !sent.lpData.is_null() {
                (*to).replace(Some(std::slice::from_raw_parts(sent.lpData as *const u8, sent.cbData as usize).to_vec()));
                return LRESULT(1);
            }
        }
        DefWindowProcW(hwnd, msg, wp, lp)
    }
}
/// The answer: five numbers (all, how many here, offset, what is given, order), then for each its kind and where its parts are: name, folder, size, change. None when it is not whole.
fn read(b: &[u8]) -> Option<Vec<Found>> {
    let n = |at: usize| Some(u32::from_le_bytes(b.get(at..at + 4)?.try_into().ok()?));
    let long = |at: usize| Some(u64::from_le_bytes(b.get(at..at + 8)?.try_into().ok()?));
    let words = |at: &mut usize| {
        let long = n(*at)? as usize;
        let text = b.get(*at + 4..(*at + 4).checked_add(long.checked_mul(2)?)?)?;
        *at += 4 + (long + 1) * 2;
        Some(String::from_utf16_lossy(&text.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).collect::<Vec<_>>()))
    };
    let (many, given) = (n(4)? as usize, n(12)?);
    if given & (NAME | PLACE) != NAME | PLACE { return None }
    (0..many).map(|i| {
        let (kind, mut at) = (n(20 + i * 8)?, n(24 + i * 8)? as usize);
        let (name, place) = (words(&mut at)?, words(&mut at)?);
        let size = if given & SIZE != 0 { at += 8; long(at - 8)? } else { 0 };
        let changed = if given & CHANGED != 0 { long(at)? } else { 0 };
        Some(Found { path: Path::new(&if place.ends_with(':') { format!("{place}\\") } else { place }).join(name), folder: kind & 1 != 0, size: if size == u64::MAX { 0 } else { size }, changed: if changed == u64::MAX { 0 } else { changed } })
    }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn answer(items: &[(&str, &str, u32, u64, u64)]) -> Vec<u8> {
        let mut b: Vec<u8> = [items.len() as u32, items.len() as u32, 0, NAME | PLACE | SIZE | CHANGED, NEWEST].iter().flat_map(|n| n.to_le_bytes()).collect();
        let (mut heads, mut data) = (vec![], vec![]);
        for (name, place, kind, size, changed) in items {
            heads.extend(kind.to_le_bytes());
            heads.extend(((20 + items.len() * 8 + data.len()) as u32).to_le_bytes());
            for t in [name, place] {
                data.extend((t.encode_utf16().count() as u32).to_le_bytes());
                data.extend(t.encode_utf16().chain([0]).flat_map(u16::to_le_bytes));
            }
            data.extend(size.to_le_bytes());
            data.extend(changed.to_le_bytes());
        }
        b.extend(heads);
        b.extend(data);
        b
    }
    #[test]
    fn an_answer_is_read_and_a_broken_one_is_not() {
        let whole = answer(&[("Größe.txt", r"D:\notes", 0, 12, 34), ("old", "C:", 1, u64::MAX, 5)]);
        assert_eq!(read(&whole).unwrap(), [Found { path: r"D:\notes\Größe.txt".into(), folder: false, size: 12, changed: 34 }, Found { path: r"C:\old".into(), folder: true, size: 0, changed: 5 }]);
        for cut in [0, 3, 19, 27, 60, whole.len() - 1] { assert!(read(&whole[..cut]).is_none(), "{cut}") }
        let mut wild = whole.clone();
        wild[4..8].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(read(&wild).is_none());
        wild = whole;
        wild[36..40].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(read(&wild).is_none());
    }
}
