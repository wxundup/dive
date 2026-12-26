//! Real windows, focus, controls and the clipboard, on a desktop of our own that nobody sees: the test starts itself again there.
//! The user's windows, keyboard focus and clipboard are out of reach from it. No mouse or key is ever sent.
#![cfg(windows)]
use dive_desk::controls::Server;
use dive_desk::{canvas, hands, screen};
use dive_types::{Element, Value, json};
use std::io::{BufRead, BufReader};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::time::Duration;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::StationsAndDesktops::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, PCWSTR, PWSTR, w};

/// Runs one of the ignored tests below in a new process. desktop: on a new desktop next to the user's.
fn elsewhere(test: &str, desktop: bool) {
    let out: PathBuf = std::env::temp_dir().join(format!("dive-{test}-{}.txt", std::process::id()));
    let _ = std::fs::remove_file(&out);
    let name = format!("dive-{test}-{}", std::process::id());
    let code = unsafe {
        let kept = desktop.then(|| CreateDesktopW(&HSTRING::from(&name), None, None, DESKTOP_CONTROL_FLAGS(0), 0x1FF, None).unwrap());
        let mut line: Vec<u16> = format!("\"{}\" --exact {test} --ignored --test-threads=1\0", std::env::current_exe().unwrap().display()).encode_utf16().collect();
        let mut place: Vec<u16> = format!("WinSta0\\{name}\0").encode_utf16().collect();
        let start = STARTUPINFOW { cb: size_of::<STARTUPINFOW>() as u32, lpDesktop: if desktop { PWSTR(place.as_mut_ptr()) } else { PWSTR::null() }, ..Default::default() };
        let mut env: Vec<u16> = std::env::vars().chain([("DIVE_OUT".to_string(), out.display().to_string())]).flat_map(|(k, v)| format!("{k}={v}\0").encode_utf16().collect::<Vec<_>>()).collect();
        env.push(0);
        let mut p = PROCESS_INFORMATION::default();
        CreateProcessW(PCWSTR::null(), Some(PWSTR(line.as_mut_ptr())), None, None, false, CREATE_NO_WINDOW | CREATE_UNICODE_ENVIRONMENT, Some(env.as_ptr() as _), PCWSTR::null(), &start, &mut p).unwrap();
        if WaitForSingleObject(p.hProcess, 60_000) != WAIT_OBJECT_0 { let _ = TerminateProcess(p.hProcess, 99); }
        let mut code = 0;
        GetExitCodeProcess(p.hProcess, &mut code).unwrap();
        for h in [p.hProcess, p.hThread] { let _ = CloseHandle(h); }
        if let Some(d) = kept { let _ = CloseDesktop(d); }
        code
    };
    let said = std::fs::read_to_string(&out).unwrap_or_default();
    let _ = std::fs::remove_file(&out);
    assert!(code == 0 && said.ends_with("done"), "exit code {code}: {said}");
}
/// Whether this is the second process, with everything that goes wrong written where the first one reads it.
fn inside() -> bool {
    let Ok(out) = std::env::var("DIVE_OUT") else { return false };
    std::panic::set_hook(Box::new(move |p| { let _ = std::fs::write(&out, p.to_string()); }));
    dive_desk::dpi_aware();
    true
}
fn done() { std::fs::write(std::env::var("DIVE_OUT").unwrap(), "done").unwrap() }

#[test]
fn windows_and_their_controls() { elsewhere("on_the_desktop", true) }
#[test]
fn the_clipboard_comes_back() { elsewhere("with_a_clipboard", false) }

unsafe extern "system" fn proc(h: HWND, m: u32, a: WPARAM, b: LPARAM) -> LRESULT {
    unsafe {
        match m {
            WM_COMMAND if a.0 & 0xFFFF == 1 => { let _ = SetDlgItemTextW(h, 9, w!("It was pressed")); }
            WM_DESTROY => PostQuitMessage(0),
            _ => return DefWindowProcW(h, m, a, b),
        }
        LRESULT(0)
    }
}
/// A window of our own with one of each control, in a process of its own as every app is. Prints its handle.
/// A window process ends with the one that started it, whatever goes wrong there.
fn until_alone() {
    std::thread::spawn(|| { let _ = std::io::stdin().read_line(&mut String::new()); std::process::exit(0) });
}
/// Another process on the same desktop with a window, and its handle.
fn beside(test: &str) -> (Child, isize) {
    let mut app = Command::new(std::env::current_exe().unwrap()).args(["--exact", test, "--ignored", "--nocapture"]).env("DIVE_OUT", "NUL").stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
    let hwnd = BufReader::new(app.stdout.take().unwrap()).lines().map_while(|l| l.ok()).find_map(|l| l.strip_prefix("window ")?.parse().ok()).unwrap();
    (app, hwnd)
}
#[test]
#[ignore = "started by on_the_desktop"]
fn practice() {
    if !inside() { return }
    until_alone();
    unsafe {
        let class = WNDCLASSW { lpfnWndProc: Some(proc), lpszClassName: w!("DivePractice"), hbrBackground: HBRUSH(COLOR_WINDOW.0 as isize as _), ..Default::default() };
        RegisterClassW(&class);
        let top = CreateWindowExW(Default::default(), w!("DivePractice"), w!("Dive practice – Übung"), WS_OVERLAPPEDWINDOW, 60, 60, 700, 500, None, None, None, None).unwrap();
        let add = |class: PCWSTR, text: &str, style: i32, id: isize, n: i32| CreateWindowExW(Default::default(), class, &HSTRING::from(text), WS_CHILD | WS_VISIBLE | WINDOW_STYLE(style as u32), 10 + (n % 3) * 220, 10 + n / 3 * 60, 200, if id == 7 { 200 } else { 40 }, Some(top), Some(HMENU(id as _)), None, None).unwrap();
        add(w!("BUTTON"), "Press  me", 0, 1, 0);
        let off = add(w!("BUTTON"), "Off", 0, 2, 1);
        let _ = windows::Win32::UI::Input::KeyboardAndMouse::EnableWindow(off, false);
        add(w!("BUTTON"), "Tick", BS_AUTOCHECKBOX, 3, 2);
        add(w!("BUTTON"), "One", BS_AUTORADIOBUTTON, 4, 3);
        add(w!("EDIT"), "it's \"text\"", 0, 5, 4);
        add(w!("EDIT"), "secret", ES_PASSWORD, 6, 5);
        let pick = add(w!("COMBOBOX"), "", CBS_DROPDOWNLIST, 7, 6);
        let list = add(w!("LISTBOX"), "", LBS_NOTIFY, 8, 7);
        for t in [w!("Red"), w!("Green"), w!("Blue")] {
            SendMessageW(pick, CB_ADDSTRING, None, Some(LPARAM(t.0 as isize)));
            SendMessageW(list, LB_ADDSTRING, None, Some(LPARAM(t.0 as isize)));
        }
        add(w!("STATIC"), "Plain words", 0, 9, 8);
        add(w!("BUTTON"), "Same", 0, 10, 9);
        add(w!("BUTTON"), "Same", 0, 11, 10);
        let _ = ShowWindow(top, SW_SHOW);
        println!("\nwindow {}", top.0 as isize);
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).as_bool() { let _ = TranslateMessage(&m); DispatchMessageW(&m); }
    }
}

#[test]
#[ignore = "started by windows_and_their_controls on a desktop of its own"]
fn on_the_desktop() {
    if !inside() { return }
    let (mut app, hwnd) = beside("practice");
    let title = "Dive practice – Übung";
    // --- windows
    let h = hands::Hands::with(Box::new(hands::Real), vec![]);
    assert_eq!(h.windows(), [(hwnd, title.to_string())]);
    assert_eq!(h.find_window("dive practice").map(|w| w.0), Some(hwnd));
    assert_eq!(h.find_window("something else"), None);
    assert!(hands::process_name(hwnd).starts_with("desktop") && !hands::is_elevated(hwnd) && hands::process_name(0).is_empty());
    h.focus(hwnd).unwrap(); // Windows has no window in front on a desktop nobody sees, so whether it came there is not checked
    assert_eq!(screen::front(), 0);
    let all = screen::screens();
    let work = screen::work_area(all[0]);
    h.to_screen(hwnd, work).unwrap();
    let f = screen::frame(hwnd).unwrap();
    assert_eq!((f.2 - f.0, f.3 - f.1, f.0), (700, 500, work.0 + (work.2 - work.0 - 700) / 2));
    assert_eq!((screen::screen_of(hwnd), screen::frame(1), screen::screen_of(1)), (1, None, 1));
    assert!(screen::inside(hwnd).is_some_and(|i| i.0 >= f.0 && i.1 > f.1 && i.2 <= f.2 && i.3 <= f.3));

    // --- what the model sees
    let eyes = screen::Eyes::new();
    let seen = eyes.read(hwnd, all[0], 10.0).unwrap();
    let get = |role: &str, name: &str| -> &Element { seen.iter().find(|e| e.role == role && e.name == name).unwrap_or_else(|| panic!("no {role} {name} in {seen:?}")) };
    assert_eq!((get("button", "Press me").state.as_str(), get("button", "Off").state.as_str(), get("checkbox", "Tick").state.as_str()), ("", "disabled", "off"));
    assert!(seen.iter().any(|e| e.role == "edit" && e.state.contains(r#"value='it\'s "text"'"#)), "{seen:?}");
    assert!(!format!("{seen:?}").contains("secret"));
    get("text", "Plain words");
    let b = get("button", "Press me").area();
    assert!(b.0 >= f.0 && b.3 <= f.3 && b.2 - b.0 == 200);
    assert_eq!(eyes.read(hwnd, (f.0 - 9, f.1 - 9, f.0 - 1, f.1 - 1), 10.0).unwrap(), []); // nothing of it is on that part
    assert_eq!(eyes.read(1, all[0], 10.0).unwrap(), []); // no such window
    let (x, y) = ((b.0 + b.2) / 2, (b.1 + b.3) / 2);
    assert_eq!(eyes.name_at(x, y).as_deref(), Some("Press  me"));
    assert_eq!(eyes.set_value(x, y, "5").unwrap_err().to_string(), "this control does not take a value directly. Drag it, or click it and use the arrow keys");
    let v = eyes.look(5.0, None, &[(hwnd, title.into())]);
    assert_eq!((v.hwnd, v.title.as_str(), v.screen, v.selected.as_str(), v.origin, v.elements.len()), (0, "", 1, "", (0, 0), 0));
    let shot = v.shot.unwrap();
    assert_eq!((shot.w as i32, shot.h as i32), (all[0].2, all[0].3));

    // --- the background worker's tools
    let mut server = Server::default();
    let mut call = |tool: &str, args: Value| -> (String, bool) {
        let r = server.answer(json!({"id": 1, "method": "tools/call", "params": {"name": tool, "arguments": args}}).as_object().unwrap()).unwrap();
        (r["result"]["content"][0]["text"].as_str().unwrap().to_string(), r["result"]["isError"] == true)
    };
    let program = hands::process_name(hwnd);
    assert!(call("list_windows", json!({})).0.ends_with(&format!("{title}  ({program})")));
    let (all_, bad) = call("read_window", json!({"title": "practice"}));
    assert!(!bad);
    for want in ["button \"Press me\"\n", "button \"Off\" disabled\n", "checkbox \"Tick\" off\n", "button \"Same\"\n", "button \"Same\" #2", " = 'it\\'s \"text\"'", "(password, not readable)", "item \"Green\"", "text \"Plain words\""] { assert!(all_.contains(want), "{want} is not in {all_}") }
    assert!(!all_.contains("secret"));
    let ours = |control: &str| json!({"window": title, "control": control});
    assert_eq!(call("press", ours("button \"Press me\"")), (format!("Pressed button \"Press me\" in {title}. Read the window to see what changed"), false));
    std::thread::sleep(Duration::from_millis(200));
    assert!(call("read_window", json!({"title": title})).0.contains("text \"It was pressed\""));
    assert_eq!(call("press", ours("button \"Off\"")), ("button \"Off\" is disabled".into(), true));
    assert_eq!(call("press", ours("button \"Gone\"")).0, "There is no button \"Gone\" in this window now. Read it again");
    assert!(call("press", ours("Press me")).0.starts_with("Name the control exactly"));
    assert!(call("press", json!({"window": "practice", "control": "button \"Same\""})).0.starts_with("To act in a window, give its whole title: "));
    call("press", ours("checkbox \"Tick\""));
    assert!(call("read_window", json!({"title": title})).0.contains("checkbox \"Tick\" on"));
    // the fields have the name of the words before them, or none: take the labels from the window itself
    let line = |has: &str| all_.lines().find(|l| l.contains(has)).unwrap().to_string();
    let field_label = line("it\\'s").split(" = ").next().unwrap().to_string();
    let fill = |label: &str, text: &str, replace: bool| json!({"window": title, "control": label, "text": text, "replace": replace});
    assert!(call("fill", fill(&field_label, "new", false)).0.starts_with("There is text in it already: 'it\\'s \"text\"'"));
    assert_eq!(call("fill", fill(&field_label, "Größe 😀", true)), (format!("{field_label} in {title} now has the text"), false));
    let secret = line("(password").split(" (password").next().unwrap().to_string();
    assert_eq!(call("fill", fill(&secret, "x", true)), ("Passwords are never filled in. The user has to do that part".into(), true));
    let pick = |label: &str, option: &str| json!({"window": title, "control": label, "option": option});
    let combo = line("combobox ").split(" = ").next().unwrap().to_string();
    assert_eq!(call("choose", pick(&combo, "green")), (format!("Chose green in {combo} of {title}"), false));
    // like in Python, closing the list of a plain Windows drop-down takes the choice back, though the answer says it was chosen. So what the window shows now is not checked
    assert!(call("choose", pick(&combo, "Pink")).0.starts_with(&format!("{combo} has no 'Pink'. It has: ")));
    unsafe { std::env::set_var("DIVE_PIDS", format!("7,{}", app.id())) };
    assert!(call("list_windows", json!({})).0.ends_with("No windows are open") && call("press", ours("button \"Press me\"")).1);
    let _ = app.kill();
    let _ = app.wait();
    done();
}

/// On a desktop nobody sees, Windows takes two seconds to set a slider, so this one is on the real one, far outside every screen, and can never be active.
#[test]
#[ignore = "started by a_slider_goes_where_it_should"]
fn a_slider() {
    if !inside() { return }
    until_alone();
    unsafe {
        windows::Win32::UI::Controls::InitCommonControls();
        let top = CreateWindowExW(WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW, w!("STATIC"), w!("Dive slider"), WS_POPUP | WS_VISIBLE, -20000, -20000, 300, 100, None, None, None, None).unwrap();
        CreateWindowExW(Default::default(), w!("msctls_trackbar32"), w!(""), WS_CHILD | WS_VISIBLE, 0, 0, 300, 100, Some(top), None, None, None).unwrap(); // from 0 to 100
        println!("\nwindow {}", top.0 as isize);
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).as_bool() { DispatchMessageW(&m); }
    }
}
#[test]
fn a_slider_goes_where_it_should() {
    dive_desk::dpi_aware();
    let ((mut app, hwnd), before, eyes) = (beside("a_slider"), screen::front(), screen::Eyes::new());
    let s = screen::frame(hwnd).unwrap();
    let to = |v: &str| eyes.set_value((s.0 + s.2) / 2, (s.1 + s.3) / 2, v).map_err(|e| e.to_string());
    let got = (to("40"), to("75%"), to("200"), to("loud"));
    let _ = app.kill();
    let _ = app.wait();
    assert_ne!(before, hwnd);
    assert_ne!(screen::front(), hwnd);
    assert_eq!(got, (Ok("40".into()), Ok("75".into()), Err("it goes from 0 to 100".into()), Err("this control does not take a value directly".into())));
}

#[test]
#[ignore = "started by the_clipboard_comes_back in a window station of its own"]
fn with_a_clipboard() {
    if !inside() { return }
    use canvas::{Clipboard, Desk, RealDesk, unicode};
    unsafe {
        let s = CreateWindowStationW(None, 0, 0x37F, None).unwrap();
        SetProcessWindowStation(s).unwrap();
        SetThreadDesktop(CreateDesktopW(w!("t"), None, None, DESKTOP_CONTROL_FLAGS(0), 0x1FF, None).unwrap()).unwrap();
    }
    use windows::Win32::System::DataExchange::*;
    let format = |n: &str| unsafe { RegisterClipboardFormatW(&HSTRING::from(n)) };
    let html = (format("HTML Format"), b"<b>mine</b>\0".to_vec());
    let files = (15, vec![20, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, b'C', 0, b':', 0, 0, 0, 0, 0]); // copied files
    Clipboard::put(&[unicode("mine é 😀"), html.clone(), files.clone()], false).unwrap();
    let has = |f: u32| unsafe { IsClipboardFormatAvailable(f) }.is_ok();
    let hidden = format("CanIncludeInClipboardHistory");
    {
        let clip = Clipboard::lend().unwrap();
        clip.fill(&[unicode("Dive's")], true).unwrap();
        assert_eq!(clip.text().unwrap(), "Dive's");
        assert!(has(hidden) && !has(html.0) && !has(15));
    }
    let back = || { assert_eq!(Clipboard::lend().unwrap().text().unwrap(), "mine é 😀"); assert!(has(html.0) && has(15) && !has(hidden)) };
    back();
    // the same when it goes wrong in between, or they stop it
    let _ = std::thread::spawn(|| ()).join();
    let h = Arc::new(hands::Hands::with(Box::new(Nothing), vec![]));
    for stopped in [false, true] {
        h.begin();
        let mut desk = RealDesk::new(h.clone());
        desk.open().unwrap();
        desk.paste("a drawing").unwrap();
        assert!(has(hidden) && !has(html.0));
        if stopped { h.stop() }
        assert_eq!(desk.close(true).is_err(), stopped);
        back();
    }
    let mut desk = RealDesk::new(h.clone());
    h.begin();
    desk.open().unwrap();
    assert_eq!(desk.copy().unwrap(), ""); // nobody answers the keys
    desk.close(false).unwrap();
    back();
    done();
}
struct Nothing;
impl hands::Device for Nothing {
    fn cursor(&self) -> (i32, i32) { (0, 0) }
    fn set_cursor(&self, _: i32, _: i32) {}
    fn down(&self, _: i32) -> bool { false }
    fn desktop(&self) -> (i32, i32, i32, i32) { (0, 0, 1, 1) }
    fn send(&self, _: &[windows::Win32::UI::Input::KeyboardAndMouse::INPUT]) -> bool { true }
}
#[test]
fn a_picture_in_both_forms() {
    let mut p = dive_types::Picture::new(3, 2);
    p.rgb[..3].copy_from_slice(&[255, 84, 38]); // top left
    let both = dive_desk::canvas::pictured(&p).unwrap();
    let png = image::load_from_memory(&both[0].1).unwrap().to_rgb8();
    assert_eq!((png.dimensions(), png.get_pixel(0, 0).0), ((3, 2), [255, 84, 38]));
    let dib = &both[1].1;
    assert_eq!((dib.len(), &dib[40 + 12..40 + 16]), (40 + 24, &[38, 84, 255, 255][..]), "the rows begin at the bottom");
}
