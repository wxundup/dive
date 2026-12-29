//! What the program itself needs from a Mac: that only one Dive runs, and that a second start reaches the first.
use std::fs::File;
use std::io::{BufRead, BufReader, Write};
use std::os::fd::AsRawFd;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

pub use dive_mac::main_thread::end;

pub const HELP: &str = "Dive, voice control for the Mac

dive                  start it, or open the window of the one that runs
dive --hidden         start without opening the window
dive --quit           close the one that runs
dive --do \"COMMAND\"   run one typed command and exit
dive --get-models     download what is missing of the speech model and the font
dive --forget-key     remove the stored OpenRouter key
dive --uninstall      remove what Dive keeps outside of Dive.app
dive --mcp            let Claude Code, Codex and the like give Dive tasks, see docs/guide.md
dive --version";

/// The first thread belongs to AppKit while Dive runs with its shape and window.
pub fn main(begin: fn()) {
    if std::env::args().nth(1).is_some_and(|a| a == dive_mac::allowed::SAYS_SCREEN) { std::process::exit(i32::from(!dive_mac::allowed::screen())) }
    let shows = std::env::args().nth(1).is_none_or(|a| matches!(&*a, "--hidden" | "--after"));
    if shows && elsewhere() {
        // whoever opens it where it came wants to have it: it moves in by itself
        if let Some(there) = std::env::current_exe().ok().and_then(|exe| bundle(&exe)).and_then(|from| moves_in(&from)) {
            // through the Finder's way, because macOS holds what is allowed to an app against whoever started it
            if Command::new("/usr/bin/open").arg("-n").arg(&there).status().is_ok_and(|s| s.success()) { return }
        }
        dive_mac::main_thread::run(|| {
            warn("Drag Dive into the Applications folder first, and open it there. What you allow it here would not last.");
            end(0)
        })
    }
    their_path();
    if shows { dive_mac::main_thread::run(begin) } else { begin() }
}
/// Started from the disk image it came in, or from the hidden place where macOS runs a download that was never moved.
fn elsewhere() -> bool {
    let Ok(exe) = std::env::current_exe() else { return false };
    // a second image that is open at the same time is called "Dive 1"
    let image = |name: &str| name.strip_prefix("Dive").is_some_and(|n| n.trim_start().chars().all(|c| c.is_ascii_digit()));
    exe.strip_prefix("/Volumes").is_ok_and(|e| e.iter().next().and_then(|n| n.to_str()).is_some_and(image)) || exe.iter().any(|c| c == "AppTranslocation")
}
/// The name macOS knows Dive by, as in Info.plist.
const OURS: &str = "com.wxundup.dive";
/// The app that a program is in.
fn bundle(exe: &Path) -> Option<PathBuf> { exe.ancestors().find(|p| p.extension().is_some_and(|x| x == "app")).map(Path::to_path_buf) }
/// Copies the app into the Applications folder, the one of this user where the other is not theirs to change. None: that did not work.
fn moves_in(from: &Path) -> Option<PathBuf> {
    let own = PathBuf::from(std::env::var_os("HOME")?).join("Applications");
    [PathBuf::from("/Applications"), own].iter().find_map(|folder| moves_into(from, folder, &|| quit() == 0))
}
/// closes: ends the Dive that runs there.
fn moves_into(from: &Path, folder: &Path, closes: &dyn Fn() -> bool) -> Option<PathBuf> {
    let (there, new) = (folder.join("Dive.app"), folder.join(format!(".Dive-{}.app", std::process::id())));
    let _ = std::fs::create_dir(folder);
    let works = |c: &mut Command| c.stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).status().is_ok_and(|s| s.success());
    let ours = |app: &Path| std::fs::read_to_string(app.join("Contents/Info.plist")).is_ok_and(|p| p.contains(OURS));
    let done = (|| {
        // something else of that name is not ours to replace
        if !ours(from) || there.exists() && !ours(&there) { return false }
        if !works(Command::new("/usr/bin/ditto").arg(from).arg(&new)) { return false }
        // they have let macOS open it already. With the mark of a download it would be run from a hidden place again
        works(Command::new("/usr/bin/xattr").args(["-dr", "com.apple.quarantine"]).arg(&new));
        if there.exists() && (!closes() || std::fs::remove_dir_all(&there).is_err()) { return false }
        std::fs::rename(&new, &there).is_ok()
    })();
    if !done { let _ = std::fs::remove_dir_all(&new); }
    done.then_some(there)
}
/// A program that is started from the Finder does not know where the user keeps Claude Code and other tools. Their shell does. To be called before any other thread runs.
fn their_path() {
    if std::env::var_os("TERM").is_some() { return }
    let shell = std::env::var("SHELL").unwrap_or_else(|_| "/bin/zsh".into());
    if let Some(path) = path_of(&shell).filter(|p| p.contains("/bin")) { unsafe { std::env::set_var("PATH", path) } }
}
fn path_of(shell: &str) -> Option<String> {
    let (tell, told) = std::sync::mpsc::channel();
    let asked = Command::new(shell).args(["-ilc", "printf '\\nDIVE_PATH=%s\\n' \"$PATH\""]).stdin(std::process::Stdio::null()).stderr(std::process::Stdio::null()).stdout(std::process::Stdio::piped()).spawn();
    let mut child = asked.ok()?;
    let out = child.stdout.take()?;
    // nobody waits for its end: what their shell starts along the way may keep this open for as long as it runs
    std::thread::spawn(move || { let _ = tell.send(BufReader::new(out).split(b'\n').map_while(Result::ok).find_map(|l| l.strip_prefix(b"DIVE_PATH=").map(|p| String::from_utf8_lossy(p).into_owned()))); });
    // a slow start of their shell must not keep Dive waiting
    let path = told.recv_timeout(Duration::from_secs(3)).ok().flatten();
    let _ = child.kill(); // it has said all that it was asked
    let _ = child.wait();
    path
}
/// What is started in a terminal prints there.
pub fn console() {}

fn place() -> PathBuf { dive_types::home().join("data") }
/// Dive started itself anew: the one before has to be gone first, since only one runs.
pub fn after(before: u32) {
    for _ in 0..100 {
        if unsafe { libc::kill(before as i32, 0) } != 0 { return }
        std::thread::sleep(Duration::from_millis(100));
    }
}
fn ring(what: &str) -> bool { UnixStream::connect(place().join("door")).is_ok_and(|mut d| d.write_all(format!("{what}\n").as_bytes()).is_ok()) }
/// The lock goes with the program that holds it, however that ends.
fn lock() -> Option<File> {
    let _ = std::fs::create_dir_all(place());
    let file = File::options().create(true).truncate(false).write(true).open(place().join("running")).ok()?;
    (unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } == 0).then_some(file)
}
pub fn runs() -> bool { lock().is_none() }
/// Closes the Dive that runs, as Quit in its menu does. 0: none runs any more.
pub fn quit() -> i32 {
    if lock().is_some() { return 0 }
    ring("quit");
    for _ in 0..100 {
        if lock().is_some() { return 0 }
        std::thread::sleep(Duration::from_millis(200));
    }
    1
}
/// What a second start, `--quit` and a click on Dive.app reach the Dive that runs with.
pub struct Door(Option<UnixListener>);
/// None: another one runs already, and shows its window now.
pub fn first() -> Option<Door> {
    // whoever only looks whether one runs holds it for an instant, see `runs`
    let Some(held) = lock().or_else(|| { std::thread::sleep(Duration::from_millis(50)); lock() }) else {
        ring("show");
        return None;
    };
    std::mem::forget(held); // until the program ends
    let door = place().join("door");
    let _ = std::fs::remove_file(&door);
    Some(Door(UnixListener::bind(door).ok()))
}
impl Door {
    pub fn answer(self, open: impl Fn() + Send + 'static, quit: impl Fn() + Send + Sync + 'static) {
        let open = std::sync::Arc::new(std::sync::Mutex::new(open));
        let opens = move || { (open.lock().unwrap_or_else(|e| e.into_inner()))() };
        let again = opens.clone();
        dive_mac::main_thread::when_opened_again(move || { let opens = again.clone(); std::thread::spawn(opens); });
        let quit = std::sync::Arc::new(quit);
        let asked = quit.clone();
        dive_mac::main_thread::when_asked_to_end(move || asked());
        let Some(door) = self.0 else { return };
        std::thread::spawn(move || {
            for visit in door.incoming().flatten() {
                let _ = visit.set_read_timeout(Some(Duration::from_secs(1)));
                let mut said = String::new();
                let _ = BufReader::new(visit).read_line(&mut said);
                match said.trim() { "show" => opens(), "quit" => quit(), _ => {} }
            }
        });
    }
}
/// The way from `dive --mcp` to the Dive that runs, open to this user alone.
fn way() -> PathBuf { place().join("agents") }
/// Answers what comes there, each visit on a thread of its own.
pub fn agents(answer: impl Fn(&str) -> String + Send + Sync + 'static) {
    use std::os::unix::fs::PermissionsExt;
    let answer = std::sync::Arc::new(answer);
    let _ = std::fs::remove_file(way());
    let Ok(door) = UnixListener::bind(way()) else { return };
    if std::fs::set_permissions(way(), std::fs::Permissions::from_mode(0o600)).is_err() { return }
    for visit in door.incoming().flatten() {
        let _ = visit.set_read_timeout(Some(Duration::from_secs(5))); // one that says nothing holds no thread
        let answer = answer.clone();
        std::thread::spawn(move || crate::agents::visit::<UnixStream>(&visit, |line| answer(line)));
    }
}
/// Asks the Dive that runs. None: none does.
pub fn ask(line: &str) -> Option<String> { crate::agents::ask::<UnixStream>(&UnixStream::connect(way()).ok()?, line) }
pub fn warn(text: &str) {
    eprintln!("{text}");
    dive_mac::on_main(|m| dive_mac::main_thread::warn(m, text));
}

/// Removes everything of Dive's but the app itself, which the user moves to the Trash.
pub fn uninstall() -> i32 {
    let home = dive_types::home();
    println!("This removes {} with your settings, history, saved commands, reports and the speech model,\nand the ChatGPT sign-in and OpenRouter key that Dive stored.", home.display());
    print!("Type yes to go on: ");
    let _ = std::io::stdout().flush();
    let mut line = String::new();
    if std::io::stdin().read_line(&mut line).is_err() || line.trim() != "yes" {
        println!("Nothing was removed.");
        return 0;
    }
    if quit() != 0 {
        println!("Dive is still running. Choose Quit in its menu next to the clock, then run this again.");
        return 1;
    }
    let _ = dive_desk::logon::start(false);
    dive_models::keystore::remove();
    dive_models::keystore::remove_as("Dive sign-in");
    dive_models::keystore::remove_as(dive_models::own::KEY);
    // only the folder that Dive made for itself, never one that DIVE_HOME or a build names
    if !home.ends_with("Library/Application Support/Dive") {
        println!("{} was left where it is, because this Dive was not started from Dive.app.", home.display());
    } else if let Err(e) = std::fs::remove_dir_all(&home) {
        println!("{} could not be removed: {e}", home.display());
        return 1;
    }
    println!("Done. Now move Dive.app to the Trash.");
    0
}

#[cfg(test)]
mod tests {
    use super::*;
    /// From the disk image into the Applications folder, over an older Dive but never over anything else.
    #[test]
    fn it_moves_into_the_applications_folder() {
        let folder = std::env::temp_dir().join(format!("dive_moves_{}", std::process::id()));
        let app = |at: &Path, id: &str, says: &str| {
            std::fs::create_dir_all(at.join("Contents/MacOS")).unwrap();
            std::fs::write(at.join("Contents/Info.plist"), format!("<string>{id}</string>")).unwrap();
            std::fs::write(at.join("Contents/MacOS/dive"), says).unwrap();
        };
        let (from, to) = (folder.join("image/Dive.app"), folder.join("Applications"));
        app(&from, OURS, "new");
        let there = to.join("Dive.app");
        let says = || std::fs::read_to_string(there.join("Contents/MacOS/dive")).unwrap();
        assert_eq!(bundle(&from.join("Contents/MacOS/dive")), Some(from.clone()));
        assert_eq!(moves_into(&from, &to, &|| panic!("nothing runs there")), Some(there.clone()));
        assert_eq!(says(), "new");
        app(&there, OURS, "old");
        assert_eq!(moves_into(&from, &to, &|| false), None, "the old one does not end");
        assert_eq!(says(), "old");
        assert_eq!(moves_into(&from, &to, &|| true), Some(there.clone()));
        assert_eq!(says(), "new");
        app(&there, "com.example.dive", "theirs");
        assert_eq!(moves_into(&from, &to, &|| true), None);
        assert_eq!(says(), "theirs");
        assert_eq!(std::fs::read_dir(&to).unwrap().count(), 1, "nothing is left beside it");
        std::fs::remove_dir_all(&folder).unwrap();
    }
    /// The start files of a shell say things of their own, leave programs behind that never end, or never end themselves.
    #[test]
    fn any_shell_tells_its_path_in_time() {
        let folder = std::env::temp_dir().join(format!("dive_shell_{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let shell = |name: &str, before: &str| {
            use std::os::unix::fs::PermissionsExt;
            let at = folder.join(name);
            std::fs::write(&at, format!("#!/bin/sh\nPATH=/their/bin:/bin\n{before}\neval \"$2\"\n")).unwrap();
            std::fs::set_permissions(&at, std::fs::Permissions::from_mode(0o755)).unwrap();
            let begun = std::time::Instant::now();
            (path_of(at.to_str().unwrap()), begun.elapsed().as_secs_f64())
        };
        let ((plain, _), (left, late), (stuck, waited)) = (shell("plain", "echo 'PATH=/no'; printf 'caf\\351\\n'"), shell("left", "sleep 8 &"), shell("stuck", "sleep 8"));
        std::fs::remove_dir_all(&folder).unwrap();
        assert_eq!((plain.as_deref(), left.as_deref(), stuck), (Some("/their/bin:/bin"), Some("/their/bin:/bin"), None));
        assert!(late < 2.5 && waited < 4.0, "{late} {waited}");
    }
}
