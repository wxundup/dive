//! tests/practice.py: a window to practise on: a list to drag from, one to drop on, a slider, a drawing area. Writes its state to a file.
//! `practice <state file> [quiet] [offscreen]`. quiet: it does not take the keyboard. offscreen: for checking it without showing it.
use std::cell::RefCell;
use std::path::PathBuf;

use dive_types::{Value, json};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{BeginPaint, ClientToScreen, EndPaint, InvalidateRect, LineTo, MoveToEx, PAINTSTRUCT, Rectangle, UpdateWindow};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::{DL_BEGINDRAG, DL_COPYCURSOR, DL_DRAGGING, DL_DROPPED, DL_MOVECURSOR, DL_STOPCURSOR, DRAGLISTINFO, InitCommonControls, LBItemFromPt, MakeDragList};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, PCWSTR, w};

struct Window {
    out: PathBuf,
    a: HWND,
    b: HWND,
    slider: HWND,
    pad: HWND,
    pts: Vec<(i32, i32)>,
    drag: u32,
}
thread_local!(static STATE: RefCell<Option<Window>> = const { RefCell::new(None) });
fn with<T: Default>(f: impl FnOnce(&mut Window) -> T) -> T {
    STATE.with(|s| s.try_borrow_mut().ok().and_then(|mut s| s.as_mut().map(f)).unwrap_or_default())
}

fn send(h: HWND, message: u32, w: usize, l: isize) -> isize {
    unsafe { SendMessageW(h, message, Some(WPARAM(w)), Some(LPARAM(l))) }.0
}
fn item(list: HWND, i: isize) -> String {
    let mut buf = [0u16; 256];
    let n = send(list, LB_GETTEXT, i as usize, buf.as_mut_ptr() as isize);
    String::from_utf16_lossy(&buf[..n.clamp(0, 255) as usize])
}
fn items(list: HWND) -> Vec<String> {
    (0..send(list, LB_GETCOUNT, 0, 0)).map(|i| item(list, i)).collect()
}

fn save(s: &Window) {
    let origin = |h: HWND| {
        let (mut p, mut r) = (POINT::default(), RECT::default());
        unsafe {
            let _ = ClientToScreen(h, &mut p);
            let _ = GetClientRect(h, &mut r);
        }
        json!([p.x, p.y, r.right, r.bottom])
    };
    let chosen: Vec<String> = (0..send(s.a, LB_GETCOUNT, 0, 0)).filter(|&i| send(s.a, LB_GETSEL, i as usize, 0) > 0).map(|i| item(s.a, i)).collect();
    let state: Value = json!({"a": items(s.a), "b": items(s.b), "sel": chosen, "slider": send(s.slider, WM_USER, 0, 0), "pts": s.pts.iter().map(|p| json!([p.0, p.1])).collect::<Vec<_>>(), "dpr": 1.0, "pad": origin(s.pad)});
    let _ = std::fs::write(&s.out, state.to_string());
}

/// Which list is under the cursor of a drag.
fn under(p: POINT) -> Option<(HWND, i32)> {
    with(|s| {
        [s.a, s.b].into_iter().find_map(|list| {
            let mut r = RECT::default();
            unsafe { GetWindowRect(list, &mut r).ok()? };
            (p.x >= r.left && p.x < r.right && p.y >= r.top && p.y < r.bottom).then(|| (list, unsafe { LBItemFromPt(list, p, true) }))
        })
    })
}

fn dragged(m: &DRAGLISTINFO) -> isize {
    let from = m.hWnd;
    match m.uNotification {
        x if x == DL_BEGINDRAG => 1,
        x if x == DL_DRAGGING => (if under(m.ptCursor).is_some() { DL_MOVECURSOR } else { DL_STOPCURSOR }) as isize,
        x if x == DL_DROPPED => {
            let Some((to, mut at)) = under(m.ptCursor) else { return DL_COPYCURSOR as isize };
            let mut chosen: Vec<isize> = (0..send(from, LB_GETCOUNT, 0, 0)).filter(|&i| send(from, LB_GETSEL, i as usize, 0) > 0).collect();
            if chosen.is_empty() {
                chosen = vec![send(from, LB_GETCARETINDEX, 0, 0)];
            }
            let texts: Vec<String> = chosen.iter().map(|&i| item(from, i)).collect();
            for &i in chosen.iter().rev() {
                send(from, LB_DELETESTRING, i as usize, 0);
            }
            for text in texts {
                let wide = HSTRING::from(&text);
                send(to, LB_INSERTSTRING, at as usize, wide.as_ptr() as isize);
                at = if at < 0 { at } else { at + 1 };
            }
            0
        }
        _ => 0,
    }
}

unsafe extern "system" fn window(h: HWND, message: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        let drag = with(|s| s.drag);
        if drag != 0 && message == drag {
            return LRESULT(dragged(&*(lp.0 as *const DRAGLISTINFO)));
        }
        match message {
            WM_TIMER => with(|s| save(s)),
            WM_DESTROY => PostQuitMessage(0),
            _ => {}
        }
        DefWindowProcW(h, message, wp, lp)
    }
}
unsafe extern "system" fn pad(h: HWND, message: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        let at = ((lp.0 & 0xffff) as i16 as i32, (lp.0 >> 16 & 0xffff) as i16 as i32);
        match message {
            WM_LBUTTONDOWN => with(|s| s.pts.push(at)),
            WM_MOUSEMOVE if wp.0 & 1 != 0 => {
                with(|s| s.pts.push(at));
                let _ = InvalidateRect(Some(h), None, true);
            }
            WM_PAINT => {
                let mut p = PAINTSTRUCT::default();
                let dc = BeginPaint(h, &mut p);
                let mut r = RECT::default();
                let _ = GetClientRect(h, &mut r);
                let _ = Rectangle(dc, 0, 0, r.right, r.bottom);
                for pair in with(|s| s.pts.clone()).windows(2) {
                    let _ = MoveToEx(dc, pair[0].0, pair[0].1, None);
                    let _ = LineTo(dc, pair[1].0, pair[1].1);
                }
                let _ = EndPaint(h, &p);
                return LRESULT(0);
            }
            _ => {}
        }
        DefWindowProcW(h, message, wp, lp)
    }
}

pub fn run(args: &[String]) -> bool {
    let Some(out) = args.first() else {
        println!("practice <state file> [quiet]");
        return false;
    };
    match build(PathBuf::from(out), args.iter().any(|a| a == "quiet"), args.iter().any(|a| a == "offscreen")) {
        Ok(()) => true,
        Err(e) => {
            println!("no window: {e}");
            false
        }
    }
}

fn build(out: PathBuf, quiet: bool, offscreen: bool) -> windows::core::Result<()> {
    unsafe {
        InitCommonControls();
        let module = GetModuleHandleW(None)?.into();
        for (name, proc) in [(w!("DivePractice"), window as unsafe extern "system" fn(_, _, _, _) -> _), (w!("DivePracticePad"), pad)] {
            let class = WNDCLASSW { lpfnWndProc: Some(proc), hInstance: module, lpszClassName: name, hbrBackground: windows::Win32::Graphics::Gdi::HBRUSH(6usize as _), hCursor: LoadCursorW(None, IDC_ARROW)?, ..Default::default() };
            RegisterClassW(&class);
        }
        let at = if offscreen { -32000 } else { CW_USEDEFAULT };
        let top = CreateWindowExW(if offscreen { WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE } else { WINDOW_EX_STYLE(0) }, w!("DivePractice"), w!("Dive practice"), WS_OVERLAPPEDWINDOW, at, at, 560, 660, None, None, Some(module), None)?;
        let child = |class: PCWSTR, text: PCWSTR, style: u32, x, y, w, h| CreateWindowExW(WINDOW_EX_STYLE(0), class, text, WS_CHILD | WS_VISIBLE | WINDOW_STYLE(style), x, y, w, h, Some(top), None, Some(module), None);
        // a label before a control gives it its accessible name
        let list = (LBS_EXTENDEDSEL | LBS_HASSTRINGS | LBS_NOTIFY) as u32 | WS_BORDER.0;
        child(w!("STATIC"), w!("From"), 0, 10, 6, 250, 18)?;
        let a = child(w!("LISTBOX"), w!("From"), list, 10, 26, 255, 190)?;
        child(w!("STATIC"), w!("To"), 0, 280, 6, 250, 18)?;
        let b = child(w!("LISTBOX"), w!("To"), list, 280, 26, 255, 190)?;
        child(w!("STATIC"), w!("bigrye volume"), 0, 10, 222, 200, 18)?;
        let slider = child(w!("msctls_trackbar32"), w!("bigrye volume"), 0, 10, 242, 525, 40)?;
        let pad = child(w!("DivePracticePad"), w!(""), 0, 10, 290, 525, 300)?;
        send(slider, WM_USER + 6, 1, (200 << 16) as isize); // TBM_SETRANGE
        send(slider, WM_USER + 5, 1, 100); // TBM_SETPOS
        for text in ["Alpha", "Beta", "Gamma", "Delta"] {
            let wide = HSTRING::from(text);
            send(a, LB_ADDSTRING, 0, wide.as_ptr() as isize);
        }
        let _ = MakeDragList(a);
        let _ = MakeDragList(b);
        let drag = RegisterWindowMessageW(w!("commctrl_DragListMsg"));
        STATE.with(|s| *s.borrow_mut() = Some(Window { out, a, b, slider, pad, pts: vec![], drag }));
        SetTimer(Some(top), 1, 60, None);
        let _ = ShowWindow(top, if quiet || offscreen { SW_SHOWNOACTIVATE } else { SW_SHOW });
        let _ = UpdateWindow(top);
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&m);
            DispatchMessageW(&m);
        }
    }
    Ok(())
}
