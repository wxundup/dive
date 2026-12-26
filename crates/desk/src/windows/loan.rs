//! For the moment in which Dive uses the keyboard of a program that they are using too, such as another window of their browser: their window stays in sight,
//! and what they type meanwhile waits and goes to it right after. Nothing of this is there between two steps.
use crate::hands;
use crate::win::h;
use std::cell::RefCell;
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;
use windows::Win32::Foundation::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// Marks the keys that are handed over late, so that they do not wait again.
const LATE: usize = 0x4449_5645;
/// No step takes longer. If one does, they get their keyboard back anyway.
const LIMIT: u32 = 2000;

type Typed = Box<dyn Fn()>;
thread_local!(static KEPT: RefCell<(Vec<INPUT>, Option<Typed>)> = const { RefCell::new((vec![], None)) });

unsafe extern "system" fn pressed(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    // SAFETY: Windows passes this structure to a hook of this kind.
    let k = unsafe { *(l.0 as *const KBDLLHOOKSTRUCT) };
    if code < 0 || k.dwExtraInfo == LATE { return unsafe { CallNextHookEx(None, code, w, l) } }
    KEPT.with_borrow_mut(|(keys, typed)| {
        keys.push(again(&k));
        if !k.flags.contains(LLKHF_INJECTED) && let Some(f) = typed { f() }
    });
    LRESULT(1)
}
/// The same key once more.
fn again(k: &KBDLLHOOKSTRUCT) -> INPUT {
    let letter = k.vkCode == VK_PACKET.0 as u32; // a program typed a letter that no key stands for
    let mut flags = KEYBD_EVENT_FLAGS(0);
    if k.flags.contains(LLKHF_UP) { flags |= KEYEVENTF_KEYUP }
    if k.flags.contains(LLKHF_EXTENDED) { flags |= KEYEVENTF_EXTENDEDKEY }
    if letter { flags |= KEYEVENTF_UNICODE }
    INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: VIRTUAL_KEY(if letter { 0 } else { k.vkCode as u16 }), wScan: k.scanCode as u16, dwFlags: flags, time: 0, dwExtraInfo: LATE } } }
}

/// What they type waits for as long as this lives.
pub struct Keys {
    thread: u32,
    done: Receiver<()>,
}
impl Keys {
    /// typed is told at each key they press. None when Windows does not allow it: then a key goes wherever the keyboard is.
    pub fn hold(theirs: isize, typed: impl Fn() + Send + 'static) -> Option<Self> {
        let ((ready, begun), (end, done)) = (channel(), channel());
        std::thread::Builder::new().name("loan".into()).spawn(move || unsafe {
            KEPT.set((vec![], Some(Box::new(typed))));
            let mut m = MSG::default();
            let _ = PeekMessageW(&mut m, None, 0, 0, PM_NOREMOVE); // from here on it can be told to end
            let hook = GetModuleHandleW(None).and_then(|me| SetWindowsHookExW(WH_KEYBOARD_LL, Some(pressed), Some(me.into()), 0));
            let _ = ready.send(hook.is_ok().then(|| GetCurrentThreadId()));
            let Ok(hook) = hook else { return };
            SetTimer(None, 0, LIMIT, None);
            while GetMessageW(&mut m, None, 0, 0).0 > 0 && m.message != WM_APP {
                if m.message == WM_TIMER { hands::to_front(theirs); break }
            }
            loop {
                let keys = KEPT.with_borrow_mut(|k| std::mem::take(&mut k.0));
                if keys.is_empty() { break }
                SendInput(&keys, size_of::<INPUT>() as i32);
                let _ = PeekMessageW(&mut m, None, 0, 0, PM_NOREMOVE); // one they pressed in this very moment comes after these
            }
            let _ = UnhookWindowsHookEx(hook);
            let _ = end.send(());
        }).ok()?;
        Some(Self { thread: begun.recv().ok()??, done })
    }
}
impl Drop for Keys {
    fn drop(&mut self) {
        if unsafe { PostThreadMessageW(self.thread, WM_APP, WPARAM(0), LPARAM(0)) }.is_ok() { let _ = self.done.recv_timeout(Duration::from_millis(200)); }
    }
}

/// Keeps their window above one of the same program, which would come to the front together with the keyboard.
pub struct Above(isize);
const STAYS: SET_WINDOW_POS_FLAGS = SET_WINDOW_POS_FLAGS(SWP_NOMOVE.0 | SWP_NOSIZE.0 | SWP_NOACTIVATE.0);
fn put(w: isize, after: HWND) { unsafe { let _ = SetWindowPos(h(w), Some(after), 0, 0, 0, 0, STAYS); } }
fn above_all(w: HWND) -> bool { unsafe { GetWindowLongW(w, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST.0 != 0 } }
impl Above {
    pub fn keep(theirs: isize) -> Option<Self> {
        if above_all(h(theirs)) { return None }
        // the last of those that lie above all others, such as the taskbar and Dive itself: it goes right behind them
        let mut last = None;
        let mut w = unsafe { GetTopWindow(None) };
        while let Ok(x) = w && !x.is_invalid() && above_all(x) {
            last = Some(x);
            w = unsafe { GetWindow(x, GW_HWNDNEXT) };
        }
        put(theirs, HWND_TOPMOST);
        // the first time Windows says yes and does nothing with a window of Edge, until it was told the opposite once
        if !above_all(h(theirs)) { put(theirs, HWND_NOTOPMOST); put(theirs, HWND_TOPMOST) }
        if let Some(last) = last { put(theirs, last) }
        Some(Self(theirs))
    }
    /// They went on to this window meanwhile, so theirs goes behind it.
    pub fn behind(self, front: isize) {
        put(self.0, if above_all(h(front)) { HWND_NOTOPMOST } else { h(front) });
        std::mem::forget(self);
    }
}
impl Drop for Above {
    fn drop(&mut self) { put(self.0, HWND_NOTOPMOST) }
}
