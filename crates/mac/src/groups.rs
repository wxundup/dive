//! Groups of programs that end together.

/// Ends every program of a group that a program of Dive leads or led. Not when the number belongs to a stranger by now: macOS gives a number out again once its
/// program is over and somebody has asked how it ended.
pub fn end(leader: i32) {
    if leader > 1 && !strange(leader) { unsafe { libc::kill(-leader, libc::SIGKILL) }; }
}
fn strange(id: i32) -> bool {
    let mut how: libc::siginfo_t = unsafe { std::mem::zeroed() };
    // asks without taking the answer away from whoever waits for this program
    let mine = unsafe { libc::waitid(libc::P_PID, id as libc::id_t, &mut how, libc::WEXITED | libc::WNOHANG | libc::WNOWAIT) } == 0;
    !mine && (unsafe { libc::kill(id, 0) } == 0 || std::io::Error::last_os_error().raw_os_error() == Some(libc::EPERM))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::process::CommandExt;
    use std::process::Command;
    #[test]
    fn a_number_that_somebody_else_has_is_left_alone() {
        assert!(strange(1), "the first program of the Mac is no child of this one");
        // somebody else's program: the child of a child
        let mut c = Command::new("/bin/sh").args(["-c", "/bin/sleep 20 & echo $!; wait"]).process_group(0).stdout(std::process::Stdio::piped()).spawn().unwrap();
        let mut line = String::new();
        std::io::BufRead::read_line(&mut std::io::BufReader::new(c.stdout.take().unwrap()), &mut line).unwrap();
        assert!(strange(line.trim().parse().unwrap()));
        let id = c.id() as i32;
        assert!(!strange(id));
        end(id);
        std::thread::sleep(std::time::Duration::from_millis(200));
        assert!(!strange(id), "it is over, and nobody has asked how it ended");
        assert!(!c.wait().unwrap().success());
        assert!(!strange(id), "nobody has the number");
    }
}
