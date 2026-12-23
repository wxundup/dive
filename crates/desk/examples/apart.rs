//! Tries things on the desktop nobody sees. Every argument is one step: start:LINE  wait:SECONDS  windows  theirs  shot:FILE.png  read  click:X,Y  double:X,Y  right:X,Y  type:TEXT  keys:CTRL+A  drag:X,Y,X2,Y2  scroll:X,Y,N  front:TITLE
use dive_desk::{apart, hands::Hands, screen};
use std::time::{Duration, Instant};

fn main() {
    dive_desk::dpi_aware();
    let args: Vec<String> = std::env::args().skip(1).collect();
    if !apart::here() {
        let before = apart::theirs();
        let desk = apart::Desk::open(&format!("{}-{}", apart::NAME, std::process::id())).expect("a desktop");
        let exe = std::env::current_exe().unwrap();
        let line = std::iter::once(format!("\"{}\"", exe.display())).chain(args.iter().map(|a| format!("\"{}\"", a.replace('"', "\\\"")))).collect::<Vec<_>>().join(" ");
        use windows::Win32::System::{Console::*, Threading::*};
        let (child, _) = desk.start(&line, None, |s| unsafe {
            s.dwFlags = STARTF_USESTDHANDLES;
            s.hStdOutput = GetStdHandle(STD_OUTPUT_HANDLE).unwrap();
            s.hStdError = GetStdHandle(STD_ERROR_HANDLE).unwrap();
            for h in [s.hStdOutput, s.hStdError] { let _ = windows::Win32::Foundation::SetHandleInformation(h, 1, windows::Win32::Foundation::HANDLE_FLAGS(1)); }
        }, true).expect("a program there");
        unsafe { WaitForSingleObject(child.0, 100_000); let _ = TerminateProcess(child.0, 1); }
        let new: Vec<_> = apart::theirs().into_iter().filter(|w| !before.contains(w)).collect();
        println!("new on their desktop: {new:?}");
        return;
    }
    // all that is started from here ends with this program
    let _cage = unsafe {
        use windows::Win32::System::JobObjects::*;
        let job = CreateJobObjectW(None, windows::core::PCWSTR::null()).unwrap();
        let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        SetInformationJobObject(job, JobObjectExtendedLimitInformation, (&raw const info).cast(), size_of_val(&info) as u32).unwrap();
        AssignProcessToJobObject(job, windows::Win32::System::Threading::GetCurrentProcess()).unwrap();
        job
    };
    let hands = Hands::with(Box::new(apart::Posted::default()), vec![]);
    let eyes = screen::Eyes::new();
    let mut children = vec![];
    let mut mine = None;
    for a in &args {
        let (what, rest) = a.split_once(':').unwrap_or((a, ""));
        let n: Vec<f64> = rest.split(',').filter_map(|x| x.parse().ok()).collect();
        let t = Instant::now();
        if ["click", "double", "right", "type", "keys", "drag", "scroll"].contains(&what) && mine != Some(apart::front()) {
            println!("another window is in front: {:?}. It ends here", hands.windows().first());
            break;
        }
        match what {
            "start" => {
                let mut parts = split(rest).into_iter();
                match std::process::Command::new(parts.next().unwrap()).args(parts).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).spawn() { Ok(c) => children.push(c), Err(e) => println!("{e}") }
            }
            "wait" => std::thread::sleep(Duration::from_secs_f64(rest.parse().unwrap())),
            "windows" => for w in apart::shown() { println!("  {w} {:?} {:?}", dive_desk::hands::process_name(w), (screen::frame(w), hands.windows().iter().find(|x| x.0 == w).map(|x| x.1.clone()))) },
            "theirs" => println!("{:?}", apart::theirs()),
            "shot" => {
                let p = apart::grab(screen::screens()[0]);
                println!("shot in {:?}", t.elapsed());
                image::save_buffer(rest, &p.rgb, p.w as u32, p.h as u32, image::ColorType::Rgb8).unwrap();
            }
            "read" => { let v = eyes.look(1.0, None, &[]); println!("front {:?} {:?} in {:?}\n{}", v.hwnd, v.title, t.elapsed(), v.listing()) }
            "click" => hands.click(n[0], n[1], "left", 1, None).unwrap(),
            "double" => hands.click(n[0], n[1], "left", 2, None).unwrap(),
            "right" => hands.click(n[0], n[1], "right", 1, None).unwrap(),
            "type" => hands.type_text(rest).unwrap(),
            "keys" => hands.keys(rest).unwrap(),
            "drag" => hands.drag(&[(n[0], n[1]), (n[2], n[3])], "left", None).unwrap(),
            "scroll" => hands.scroll(n[0], n[1], n[2] as i32).unwrap(),
            // nothing is typed or clicked unless the window that was named is there and in front
            "front" => match hands.find_window(rest) {
                Some(w) => { apart::activate(w.0); std::thread::sleep(Duration::from_millis(100)); mine = Some(w.0) }
                None => { println!("no window {rest}, so it ends here"); break }
            },
            _ => println!("? {a}"),
        }
    }
    for c in &mut children { let _ = c.kill(); }
}
fn split(s: &str) -> Vec<String> {
    let (mut out, mut one, mut q) = (vec![], String::new(), false);
    for c in s.chars() { match c { '\'' => q = !q, ' ' if !q => if !one.is_empty() { out.push(std::mem::take(&mut one)) }, c => one.push(c) } }
    if !one.is_empty() { out.push(one) }
    out
}
