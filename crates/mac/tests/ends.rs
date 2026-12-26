//! What is still to be closed is closed when macOS asks a program to end, as it does for "Quit & Reopen", from the Dock and when they log out. Nothing shows on the screen.
#[cfg(not(target_os = "macos"))]
fn main() {}

#[cfg(target_os = "macos")]
fn main() {
    use std::process::{Command, Stdio};
    use std::time::{Duration, Instant};

    use dive_mac::main_thread::{end, run, when_asked_to_end};
    use objc2::runtime::{AnyObject, NSObject};
    use objc2::{class, msg_send, sel};

    const FILE: &str = "DIVE_ENDS";
    if let Some(file) = std::env::var_os(FILE) {
        run(move || {
            let closed = file.clone();
            when_asked_to_end(move || {
                std::thread::sleep(Duration::from_millis(300));
                dive_mac::on_main(|_| ()); // it is still there for what is closed
                std::fs::write(&closed, "closed").unwrap();
                end(7)
            });
            // SAFETY: this may be called from any thread, and AppKit goes on from there on its own
            unsafe {
                let app: *mut NSObject = msg_send![class!(NSApplication), sharedApplication];
                let _: () = msg_send![app, performSelectorOnMainThread: sel!(terminate:), withObject: std::ptr::null_mut::<AnyObject>(), waitUntilDone: false];
            }
            std::thread::sleep(Duration::from_secs(60));
        })
    }
    let file = std::env::temp_dir().join(format!("dive_ends_{}", std::process::id()));
    let mut child = Command::new(std::env::current_exe().unwrap()).env(FILE, &file).stdin(Stdio::null()).spawn().unwrap();
    let begun = Instant::now();
    let status = loop {
        if let Some(s) = child.try_wait().unwrap() { break s }
        if begun.elapsed() > Duration::from_secs(20) {
            child.kill().unwrap();
            panic!("it does not end");
        }
        std::thread::sleep(Duration::from_millis(10));
    };
    let closed = std::fs::read_to_string(&file);
    let _ = std::fs::remove_file(&file);
    assert_eq!((status.code(), closed.ok().as_deref()), (Some(7), Some("closed")), "{status}");
    println!("what macOS ends closes first: ok");
}
