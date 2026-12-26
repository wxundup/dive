//! The very first start, in a folder of its own and without the microphone: first <folder> <seconds>. DIVE_HOME names the same folder.
//! For looking at the setup in its real window while another Dive runs.
fn main() {
    let mut args = std::env::args().skip(1);
    let (folder, seconds) = (args.next().expect("a folder"), args.next().and_then(|s| s.parse().ok()).unwrap_or(30));
    let run = move || {
        let app = dive_app::App::start(folder.into(), Default::default(), false, |_| std::process::exit(0));
        app.open();
        std::thread::sleep(std::time::Duration::from_secs(seconds));
        app.close();
        std::process::exit(0)
    };
    #[cfg(target_os = "macos")]
    dive_mac::main_thread::run(run);
    #[cfg(windows)]
    {
        dive_desk::dpi_aware();
        run()
    }
}
