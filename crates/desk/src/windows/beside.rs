//! What working in a window beside theirs needs of Windows.
use crate::apart;
use crate::hands;
use crate::screen;
use crate::win::{self, h};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// The dialog or menu of a window that is open in front of it, or the window itself.
pub fn popup(w: isize) -> isize { unsafe { GetLastActivePopup(h(w)) }.0 as isize }
pub fn visible(w: isize) -> bool { unsafe { IsWindowVisible(h(w)) }.as_bool() }
pub fn minimised(w: isize) -> bool { unsafe { IsIconic(h(w)) }.as_bool() }
/// Puts a window right behind another one.
pub fn under(w: isize, theirs: isize) {
    unsafe { let _ = SetWindowPos(h(w), Some(h(theirs)), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE); }
}
/// Whether two windows share one keyboard.
pub fn same_keyboard(a: isize, b: isize) -> bool {
    let thread = |w: isize| unsafe { GetWindowThreadProcessId(h(w), None) };
    thread(a) == thread(b)
}

/// Whatever of `mine` lies over `theirs` goes behind it, and stays above its own window.
pub fn tuck(mine: isize, theirs: isize) {
    let (mut all, mut at) = (vec![], unsafe { GetTopWindow(None) });
    while let Ok(w) = at && !w.is_invalid() {
        let id = w.0 as isize;
        if id == theirs || unsafe { IsWindowVisible(w) }.as_bool() && root(id) == mine { all.push(id) }
        at = unsafe { GetWindow(w, GW_HWNDNEXT) };
    }
    if all.first() == Some(&theirs) && all.last() == Some(&mine) || !all.contains(&theirs) { return }
    let over = all.iter().take_while(|w| **w != theirs).any(|w| *w == mine);
    all.retain(|w| *w != theirs && *w != mine);
    for w in over.then_some(mine).into_iter().chain(all.into_iter().rev()) {
        unsafe { let _ = SetWindowPos(h(w), Some(h(theirs)), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_ASYNCWINDOWPOS); }
    }
}

/// Whether a page sleeps while other windows cover it, until something keeps it awake that needs a moment.
pub const PAGES_SLEEP: bool = true;
/// Whether this window only takes clicks and keys while it thinks that it is the active one.
pub fn wants_telling(hwnd: isize) -> bool { draws_itself(hwnd) }
/// Tells a window that it is the active one now, or no longer.
pub fn activation(w: isize, active: bool) {
    unsafe { SendMessageTimeoutW(h(w), WM_ACTIVATE, WPARAM(if active { WA_ACTIVE } else { WA_INACTIVE } as usize), LPARAM(0), SMTO_ABORTIFHUNG, 200, None); }
}
/// The whole window a part or a dialog belongs to.
pub fn root(hwnd: isize) -> isize {
    if hwnd == 0 { return 0 }
    unsafe {
        let mut w = match GetAncestor(h(hwnd), GA_ROOT).0 as isize { 0 => hwnd, r => r };
        while let Ok(owner) = GetWindow(h(w), GW_OWNER) { // some programs hide the owner of all their windows
            if owner.is_invalid() || !IsWindowVisible(owner).as_bool() { break }
            w = owner.0 as isize;
        }
        w
    }
}
pub fn alive(hwnd: isize) -> bool {
    hwnd != 0 && unsafe { IsWindow(Some(h(hwnd))) }.as_bool()
}
/// Whether a window is minimised or put away, but not gone.
pub fn put_away(hwnd: isize) -> bool {
    alive(hwnd) && unsafe { IsIconic(h(hwnd)).as_bool() || !IsWindowVisible(h(hwnd)).as_bool() }
}
/// Opens a window that was minimised or put away, behind all others, because it says nothing about itself until then. False: it is gone.
pub fn shows(hwnd: isize) -> bool {
    if !alive(hwnd) { return false }
    let w = h(hwnd);
    if put_away(hwnd) {
        unsafe {
            let _ = ShowWindow(w, SW_SHOWNOACTIVATE);
            if root(screen::front()) != hwnd { let _ = SetWindowPos(w, Some(HWND_BOTTOM), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE); }
        }
    }
    true
}
/// The desktop and the taskbar are no windows to work in beside others.
pub fn is_shell(hwnd: isize) -> bool {
    matches!(win::class(hwnd).as_str(), "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd" | "XamlExplorerHostIslandWindow")
}
/// A window somebody would call one.
pub fn is_plain(hwnd: isize) -> bool {
    let style = unsafe { GetWindowLongW(h(hwnd), GWL_EXSTYLE) } as u32;
    style & (WS_EX_TOOLWINDOW.0 | WS_EX_NOACTIVATE.0) == 0 && !win::title(hwnd).is_empty() && !is_shell(hwnd)
}
/// Browsers, and the apps that are built from one, draw everything themselves.
pub fn draws_itself(hwnd: isize) -> bool {
    let class = win::class(hwnd);
    class.starts_with("Chrome_WidgetWin") || class.starts_with("Mozilla")
}
/// Windows of Parsec and of the Remote Desktop, whatever their program is called.
pub fn shows_another(hwnd: isize) -> bool { matches!(win::class(hwnd).as_str(), "MTY_Window" | "TscShellContainerClass") }
/// Apps in the newer looks of Windows take a click only from the real mouse. Their buttons can be pressed by asking the app for it.
pub fn needs_asking(hwnd: isize) -> bool {
    let class = win::class(hwnd);
    ["DesktopChildSiteBridge", "DesktopWindowContentBridge", "InputSite", "CoreWindow", "ApplicationFrame"].iter().any(|c| class.contains(c))
}
/// A menu, a list that has dropped down or a dialog of this window. A browser says whose they are, other programs only which thread made them.
pub fn belongs(x: isize, w: isize) -> bool {
    unsafe {
        if GetWindow(h(x), GW_OWNER).is_ok_and(|o| !o.is_invalid() && IsWindowVisible(o).as_bool()) { return root(x) == root(w) }
        let style = GetWindowLongW(h(x), GWL_EXSTYLE) as u32;
        GetWindowThreadProcessId(h(x), None) == GetWindowThreadProcessId(h(w), None) && (style & (WS_EX_TOOLWINDOW.0 | WS_EX_NOACTIVATE.0) != 0 || win::title(x).is_empty())
    }
}


/// Keys that are for the whole PC, such as the volume.
pub fn global(items: &[INPUT]) -> bool {
    items.iter().any(|i| i.r#type == INPUT_KEYBOARD && matches!(unsafe { i.Anonymous.ki.wVk.0 }, 0x5B | 0x5C | 0xAD..=0xB7 | 0x2C))
}
/// Keeps what is still down after this, as what would let it go.
pub fn remember(held: &mut Vec<INPUT>, items: &[INPUT]) {
    for i in items {
        unsafe {
            if i.r#type == INPUT_KEYBOARD && i.Anonymous.ki.wVk.0 != 0 {
                let vk = i.Anonymous.ki.wVk.0;
                held.retain(|u| u.r#type != INPUT_KEYBOARD || u.Anonymous.ki.wVk.0 != vk);
                if i.Anonymous.ki.dwFlags.0 & 2 == 0 { held.push(hands::key(vk, true)) }
            } else if i.r#type == INPUT_MOUSE {
                for (on, off) in [(2, 4), (8, 16), (32, 64)] {
                    let f = i.Anonymous.mi.dwFlags.0;
                    if f & (on | off) == 0 { continue }
                    held.retain(|u| u.r#type != INPUT_MOUSE || u.Anonymous.mi.dwFlags.0 != off);
                    if f & on != 0 { held.push(crate::os::hands::mouse(off, 0, 0, 0)) }
                }
            }
        }
    }
}
/// Whether all of this is keys.
pub fn only_keys(items: &[INPUT]) -> bool { items.iter().all(|i| i.r#type == INPUT_KEYBOARD) }

/// A browser brings its window to the front when somebody clicks in it, also when the click is a message and they are typing in another window of the same browser.
/// It leaves that out for a window that says it is never active, so for the moment of a step its window says so.
pub struct Quiet(isize);
impl Quiet {
    pub fn of(w: isize, behind: bool) -> Option<Self> {
        let style = unsafe { GetWindowLongW(h(w), GWL_EXSTYLE) };
        if !behind || !draws_itself(w) || style as u32 & WS_EX_NOACTIVATE.0 != 0 { return None }
        unsafe { SetWindowLongW(h(w), GWL_EXSTYLE, style | WS_EX_NOACTIVATE.0 as i32) };
        Some(Self(w))
    }
}
impl Drop for Quiet {
    fn drop(&mut self) {
        apart::drained(self.0); // not before it has read the step
        unsafe { SetWindowLongW(h(self.0), GWL_EXSTYLE, GetWindowLongW(h(self.0), GWL_EXSTYLE) & !(WS_EX_NOACTIVATE.0 as i32)) };
    }
}


/// A window of one pixel that nobody can see or click, of the kind the taskbar uses for its previews. It is there for as long as this lives.
pub struct Awake {
    window: isize,
    thread: u32,
    said: Instant,
}
impl Awake {
    pub fn new() -> Option<Self> {
        let (to, from) = std::sync::mpsc::channel();
        std::thread::Builder::new().name("awake".into()).spawn(move || unsafe {
            let class = windows::core::w!("TaskListThumbnailWnd");
            let me = windows::Win32::System::LibraryLoader::GetModuleHandleW(None).unwrap_or_default();
            unsafe extern "system" fn plain(w: HWND, m: u32, a: WPARAM, b: LPARAM) -> LRESULT { unsafe { DefWindowProcW(w, m, a, b) } }
            RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(plain), hInstance: me.into(), lpszClassName: class, ..Default::default() }); // it is there already the second time
            let made = CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_LAYERED | WS_EX_TRANSPARENT, class, windows::core::w!(""), WS_POPUP, 0, 0, 1, 1, None, None, Some(me.into()), None);
            let _ = to.send(made.as_ref().ok().map(|w| (w.0 as isize, windows::Win32::System::Threading::GetCurrentThreadId())));
            let Ok(w) = made else { return };
            let _ = SetLayeredWindowAttributes(w, COLORREF(0), 0, LWA_ALPHA);
            let _ = ShowWindow(w, SW_SHOWNOACTIVATE);
            let mut m = MSG::default();
            while GetMessageW(&mut m, None, 0, 0).0 > 0 { DispatchMessageW(&m); }
            let _ = ShowWindow(w, SW_HIDE);
            let _ = DestroyWindow(w);
        }).ok()?;
        let (window, thread) = from.recv().ok()??;
        Some(Self { window, thread, said: Instant::now() })
    }
    /// Once more, because a real preview that closed has ended it.
    pub fn again(&mut self) {
        if self.said.elapsed() < Duration::from_secs(2) { return }
        self.said = Instant::now();
        unsafe { windows::Win32::UI::Accessibility::NotifyWinEvent(EVENT_OBJECT_SHOW, h(self.window), OBJID_WINDOW.0, CHILDID_SELF as i32) }
    }
}
impl Drop for Awake {
    fn drop(&mut self) {
        unsafe { let _ = PostThreadMessageW(self.thread, WM_QUIT, WPARAM(0), LPARAM(0)); }
    }
}
