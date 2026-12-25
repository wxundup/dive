//! Programs that end together, on a Mac, and what else the jobs ask it.
use std::os::unix::process::CommandExt;
use std::process::{Child, Command};
use std::sync::atomic::{AtomicI32, Ordering::SeqCst};

type Told<T = ()> = Result<T, String>;

/// A group of programs. All that is in it ends together. When Dive itself dies, Claude Code sees its input close and ends what it has started.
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
        if id > 1 { unsafe { libc::kill(-id, libc::SIGKILL) }; }
    }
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
