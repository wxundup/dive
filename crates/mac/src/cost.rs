//! What a program of this user has cost so far. The tests and examples that measure Dive ask here.
#[derive(Clone, Copy, Debug, Default)]
pub struct Cost {
    /// seconds of work of the processor, on all cores together
    pub work: f64,
    /// bytes that are its own, as Activity Monitor shows them. Files that are only mapped do not count
    pub own: u64,
    /// bytes in memory right now, with what it maps
    pub now: u64,
}
/// Everything is 0 once the program has ended.
pub fn of(pid: u32) -> Cost {
    let mut about: libc::rusage_info_v2 = unsafe { std::mem::zeroed() };
    // SAFETY: the buffer is the one that belongs to version 2.
    if unsafe { libc::proc_pid_rusage(pid as i32, libc::RUSAGE_INFO_V2, (&raw mut about).cast()) } != 0 { return Cost::default() }
    // the times are ticks of the clock of the processor, and those of Apple are not a nanosecond long
    #[allow(deprecated)]
    let tick = unsafe {
        let mut t = libc::mach_timebase_info { numer: 0, denom: 0 };
        libc::mach_timebase_info(&mut t);
        // a program made for Intel is told of a clock of Intel by Rosetta, and the times are those of the real one all the same
        let (mut under, mut size) = (0i32, size_of::<i32>());
        libc::sysctlbyname(c"sysctl.proc_translated".as_ptr(), (&raw mut under).cast(), &mut size, std::ptr::null_mut(), 0);
        if under == 1 { 125.0 / 3.0 } else { f64::from(t.numer) / f64::from(t.denom.max(1)) }
    };
    Cost { work: (about.ri_user_time + about.ri_system_time) as f64 * tick / 1e9, own: about.ri_phys_footprint, now: about.ri_resident_size }
}
pub fn mine() -> Cost { of(std::process::id()) }

#[cfg(test)]
mod tests {
    #[test]
    fn counts_work_in_seconds_and_memory_in_bytes() {
        let of_the_system = || unsafe {
            let mut u: libc::rusage = std::mem::zeroed();
            libc::getrusage(libc::RUSAGE_SELF, &mut u);
            [u.ru_utime, u.ru_stime].map(|t| t.tv_sec as f64 + t.tv_usec as f64 / 1e6).iter().sum::<f64>()
        };
        let (before, from) = (super::mine(), of_the_system());
        let mut held = vec![0u8; 64 << 20];
        for n in 0..8 { held.iter_mut().for_each(|b| *b = std::hint::black_box(b.wrapping_mul(31).wrapping_add(n))) }
        let (after, to) = (super::mine(), of_the_system());
        assert!(((after.work - before.work) - (to - from)).abs() < 0.02 + (to - from) * 0.1, "{} s, and the system counts {}", after.work - before.work, to - from);
        assert!((60 << 20..90 << 20).contains(&(after.own - before.own)), "{}", after.own - before.own);
        drop(held);
    }
}
