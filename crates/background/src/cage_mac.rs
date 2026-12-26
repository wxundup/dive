//! Programs that end together, on a Mac, and what else the jobs ask it.
use std::os::unix::process::CommandExt;
use std::process::{Child, Command};
use std::sync::atomic::{AtomicI32, Ordering::SeqCst};

type Told<T = ()> = Result<T, String>;

/// A group of programs. All that is in it ends together. When Dive itself is killed nobody ends them: Claude Code sees its input close, takes no further step, and ends once the script that runs has ended.
pub(crate) struct Cage(AtomicI32);
impl Cage {
    pub fn new() -> Told<Self> { Ok(Self(AtomicI32::new(0))) }
    /// For a program that `asleep` was used on: it leads the group.
    pub fn take(&self, child: &Child) -> Told {
        let id = i32::try_from(child.id()).ok().filter(|id| *id > 1).ok_or("it has no number")?;
        self.0.store(id, SeqCst);
        // whatever the user does on the Mac goes first
        unsafe { libc::setpriority(libc::PRIO_PGRP, id as u32, 5) };
        Ok(())
    }
    pub fn end(&self) {
        let id = self.0.swap(0, SeqCst);
        if id <= 1 { return }
        // Claude Code gives every script a group of its own, so the group of Claude Code is not all of it. Once it has ended, its number may be that of a stranger
        let mut all = vec![];
        if children(std::process::id() as i32).contains(&id) {
            unsafe { libc::kill(-id, libc::SIGSTOP) }; // so that it starts nothing more meanwhile
            all.push(id);
            let mut i = 0;
            while let Some(p) = all.get(i).copied() {
                all.extend(children(p).into_iter().filter(|c| *c > 1 && !all.contains(c)).collect::<Vec<_>>());
                i += 1;
            }
        }
        unsafe {
            libc::kill(-id, libc::SIGKILL);
            for p in all { libc::kill(p, libc::SIGKILL); }
        }
    }
}
/// The programs that a program has started and that still run.
fn children(id: i32) -> Vec<i32> {
    let mut all = vec![0i32; 4096];
    let n = unsafe { libc::proc_listchildpids(id, all.as_mut_ptr().cast(), size_of_val(&all[..]) as i32) };
    all.truncate(n.max(0) as usize);
    all
}
impl Drop for Cage {
    fn drop(&mut self) { self.end() }
}
/// In a group of its own from its first moment on, so nothing can fall between the start and the cage.
pub(crate) fn asleep(c: &mut Command) { c.process_group(0); }
pub(crate) fn wake(_: &Child) {}

/// The folder Documents of whoever uses this Mac.
pub fn documents() -> String { crate::gate::home_documents() }
/// (year, month, day, day of the week from Sunday on)
pub(crate) fn date() -> (i32, usize, u32, usize) {
    let mut t: libc::tm = unsafe { std::mem::zeroed() };
    unsafe { libc::localtime_r(&libc::time(std::ptr::null_mut()), &mut t) };
    (t.tm_year + 1900, t.tm_mon as usize + 1, t.tm_mday as u32, t.tm_wday as usize)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};
    fn runs(id: i32) -> bool { unsafe { libc::kill(id, 0) == 0 } }
    fn until(done: impl Fn() -> bool) -> bool {
        let from = Instant::now();
        while from.elapsed() < Duration::from_secs(10) { if done() { return true } std::thread::sleep(Duration::from_millis(20)) }
        false
    }
    #[test]
    fn a_script_in_a_group_of_its_own_ends_too() {
        // what Claude Code does: it stays, and gives the script a group of its own
        let mut c = Command::new("/bin/sh");
        c.args(["-c", "/usr/bin/perl -e 'setpgrp(0, 0); exec @ARGV' /bin/sh -c '/bin/sleep 60; true'; true"]);
        asleep(&mut c);
        let mut child = c.spawn().unwrap();
        let (cage, id) = (Cage::new().unwrap(), child.id() as i32);
        cage.take(&child).unwrap();
        let below = || children(id).into_iter().flat_map(|c| [vec![c], children(c)].concat()).collect::<Vec<_>>();
        assert!(until(|| below().len() == 2 && unsafe { libc::getpgid(below()[0]) } != id), "it has no group of its own, so this shows nothing: {:?}", below());
        let all = below();
        cage.end();
        assert!(!child.wait().unwrap().success());
        let gone = until(|| !all.iter().any(|p| runs(*p)));
        for p in all { unsafe { libc::kill(p, libc::SIGKILL) }; }
        assert!(gone, "the script went on");
    }
}
