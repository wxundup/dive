//! tests/waiting.py: the two things Dive does while nobody looks, through the real Core with a real model: a job in the background, and
//! "when this has happened, do that". The job works in a temp folder, the condition is read from a small window of this test that is far off
//! the screen and never takes the keyboard. The desktop is the pretend one of coherence.py. `waiting [haiku]`
use std::io::{BufRead, BufReader};
use std::os::windows::process::CommandExt;
use std::process::{Command, Stdio};
use std::sync::{Arc, mpsc};

use dive_types::{now, py};
use parking_lot::Mutex;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{PCWSTR, w};

use crate::co::Desk;
use crate::pretend::{Still, nap};
use crate::session::{Scene, Setting};
use crate::util::{Args, temp};

unsafe extern "system" fn handle(hwnd: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    unsafe {
        match message {
            WM_TIMER => {
                let now = GetDlgItem(Some(hwnd), 2).unwrap_or_default();
                let _ = KillTimer(Some(hwnd), wparam.0);
                if wparam.0 == 1 {
                    let _ = SetWindowTextW(now, w!("Exporting holiday.mp4, 88%"));
                } else {
                    let _ = SetWindowTextW(now, w!("holiday.mp4 exported, 212 MB"));
                    println!("done");
                }
                LRESULT(0)
            }
            WM_DESTROY => {
                PostQuitMessage(0);
                LRESULT(0)
            }
            _ => DefWindowProcW(hwnd, message, wparam, lparam),
        }
    }
}

/// The window of the test, in a process of its own. It prints its handle, then "done" once the export is finished.
pub fn window() -> windows::core::Result<()> {
    unsafe {
        let module = GetModuleHandleW(None)?.into();
        let class = WNDCLASSW { lpfnWndProc: Some(handle), hInstance: module, lpszClassName: w!("DiveWaiting"), ..Default::default() };
        RegisterClassW(&class);
        let top = CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, w!("DiveWaiting"), w!("Holiday clip - Exporter"), WS_OVERLAPPEDWINDOW, -4000, -4000, 320, 130, None, None, Some(module), None)?;
        let label = |id: isize, text: PCWSTR, y| CreateWindowExW(WINDOW_EX_STYLE(0), w!("STATIC"), text, WS_CHILD | WS_VISIBLE, 10, y, 280, 24, Some(top), Some(HMENU(id as _)), Some(module), None);
        label(1, w!("Previous export finished yesterday"), 10)?;
        label(2, w!("Exporting holiday.mp4, 41%"), 40)?;
        let _ = ShowWindow(top, SW_SHOWNOACTIVATE);
        println!("{}", top.0 as isize);
        SetTimer(Some(top), 1, 9000, None);
        SetTimer(Some(top), 2, 17000, None);
        let mut message = MSG::default();
        while GetMessageW(&mut message, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
    Ok(())
}

pub fn run(args: &Args) -> bool {
    if args.0.first().is_some_and(|a| a != "haiku") {
        println!("Only Haiku is used here");
        return false;
    }
    let mut bad = 0;
    let mut check = |what: &str, ok: bool, more: String| {
        bad += usize::from(!ok);
        println!("{} {what} {more}", if ok { "PASS" } else { "FAIL" });
    };
    let work = temp("dive_job_");
    for (name, text) in [("monday.txt", "Mira: printer jammed again, 3 orders late"), ("tuesday.txt", "Sam: 5 orders late, courier came at noon"), ("wednesday.txt", "Mira: all on time, 0 orders late")] {
        let _ = std::fs::write(work.join(name), text);
    }
    let desk = Desk::new();
    let mut set = Setting::new("auto");
    // the real reading of a window, of this test's own window only
    let real = dive_core::Pc::real(Arc::new(dive_desk::hands::Hands::with(Box::new(Still), Default::default())));
    set.pc.reader = real.reader;
    set.pc.is_window = real.is_window;
    let scene = Scene::new(desk.clone(), "dive_wait_", set);
    scene.warm(40.0);
    desk.0.lock().front = "firefox".into();
    let child = std::env::current_exe().and_then(|exe| Command::new(exe).arg("--waiting-window").stdout(Stdio::piped()).creation_flags(0x0800_0000).spawn());
    let Ok(mut child) = child else {
        println!("FAIL the window of the test could not be started");
        return false;
    };
    let (tell, lines) = mpsc::channel();
    let out = child.stdout.take();
    std::thread::spawn(move || {
        for line in out.map(BufReader::new).into_iter().flat_map(BufRead::lines).map_while(Result::ok) {
            let _ = tell.send(line);
        }
    });
    let hwnd: isize = lines.recv_timeout(std::time::Duration::from_secs(10)).ok().and_then(|l| l.trim().parse().ok()).unwrap_or(0);
    let asked: Arc<Mutex<Vec<(String, String)>>> = Arc::default();
    let (core, into) = (Arc::downgrade(&scene.core), asked.clone());
    // the pretend desktop has no such window, so it is put in here
    scene.agent.set_on_when(move |what, then, _, _| {
        into.lock().push((what.into(), then.into()));
        match core.upgrade() {
            Some(core) => core.quiet.when(what, then, hwnd, "Holiday clip - Exporter"),
            None => Ok(()),
        }
    });
    let t0 = now();
    scene.core.submit(&format!("in the background, read the three notes in {} and write total.txt there with how many orders were late altogether", work.display()));
    let live = scene.core.quiet.work.live();
    check("the job starts at once and Dive is free", live.len() == 1 && now() - t0 < 2.0, format!("{:.2} s, {:?}", now() - t0, live.iter().map(|j| j.tier.clone()).collect::<Vec<_>>()));
    scene.core.submit("when the export is finished, open the calculator");
    let end = now() + 15.0;
    while asked.lock().is_empty() && now() < end {
        nap(0.05);
    }
    let told = asked.lock().clone();
    check("the model hands the condition over", !told.is_empty(), format!("[{}]", told.iter().map(|(a, b)| format!("({}, {})", py::repr(a), py::repr(b))).collect::<Vec<_>>().join(", ")));
    let front = || desk.0.lock().front.clone();
    check("nothing is done early", front() == "firefox", String::new());
    let _ = lines.recv_timeout(std::time::Duration::from_secs(30));
    let (shown, early) = (now(), front() == "calculator");
    while front() != "calculator" && now() - shown < 40.0 {
        nap(0.05);
    }
    check("done once it is true, not before", front() == "calculator" && !early, format!("{:.1} s after it was on the screen, decided by Haiku", now() - shown));
    let out = work.join("total.txt");
    while !scene.core.quiet.work.live().is_empty() && now() - t0 < 150.0 {
        nap(0.1);
    }
    let text = std::fs::read_to_string(&out).unwrap_or_default();
    let text = text.trim_start_matches('\u{feff}').trim();
    check("the job's file is right", text.contains('8'), format!("{:.0} s, {}", now() - t0, py::repr(py::head(text, 120))));
    nap(1.0);
    let says = || scene.events.lock().iter().filter(|(_, m)| m["type"] == "state" && m["phase"] == "say").map(|(_, m)| m["text"].as_str().unwrap_or("").to_string()).collect::<Vec<_>>();
    let first = says();
    println!("Dive said: [{}]", first.iter().map(|s| py::repr(s)).collect::<Vec<_>>().join(", "));
    scene.core.submit("how did that background job go");
    nap(9.0);
    println!("asked about it: [{}]", says().iter().skip(first.len()).map(|s| py::repr(s)).collect::<Vec<_>>().join(", "));
    let _ = child.kill();
    let _ = child.wait();
    scene.close();
    let _ = std::fs::remove_dir_all(&work);
    if bad > 0 { println!("{bad} failed") } else { println!("all good") }
    bad == 0
}
