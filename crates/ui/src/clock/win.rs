use windows::Win32::Foundation::{FILETIME, SYSTEMTIME};
use windows::Win32::Globalization::{GetDateFormatEx, GetTimeFormatEx, TIME_NOSECONDS};
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::System::Time::{FileTimeToSystemTime, SystemTimeToFileTime, SystemTimeToTzSpecificLocalTime};
use windows::core::{PCWSTR, w};

pub struct Moment {
    here: SYSTEMTIME,
    now: SYSTEMTIME,
}
impl Moment {
    pub fn of(secs: f64) -> Option<Moment> {
        let ticks = ((secs + 11_644_473_600.0) * 1e7).max(0.0) as u64;
        let (mut utc, mut here) = (SYSTEMTIME::default(), SYSTEMTIME::default());
        unsafe {
            FileTimeToSystemTime(&FILETIME { dwLowDateTime: ticks as u32, dwHighDateTime: (ticks >> 32) as u32 }, &mut utc).ok()?;
            SystemTimeToTzSpecificLocalTime(None, &utc, &mut here).ok()?;
            Some(Moment { here, now: GetLocalTime() })
        }
    }
    pub fn today(&self) -> bool {
        (self.here.wYear, self.here.wMonth, self.here.wDay) == (self.now.wYear, self.now.wMonth, self.now.wDay)
    }
    /// How many days ago it was.
    pub fn gone(&self) -> u64 {
        let number = |s: &SYSTEMTIME| {
            let mut f = FILETIME::default();
            let _ = unsafe { SystemTimeToFileTime(s, &mut f) };
            ((f.dwHighDateTime as u64) << 32 | f.dwLowDateTime as u64) / 864_000_000_000
        };
        number(&self.now).saturating_sub(number(&self.here))
    }
    pub fn time(&self) -> String {
        let mut out = [0u16; 80];
        let n = unsafe { GetTimeFormatEx(PCWSTR::null(), TIME_NOSECONDS, Some(&self.here), PCWSTR::null(), Some(&mut out)) };
        String::from_utf16_lossy(&out[..(n - 1).max(0) as usize])
    }
    fn written(&self, format: PCWSTR) -> String {
        let mut out = [0u16; 80];
        let n = unsafe { GetDateFormatEx(PCWSTR::null(), Default::default(), Some(&self.here), format, Some(&mut out), PCWSTR::null()) };
        String::from_utf16_lossy(&out[..(n - 1).max(0) as usize])
    }
    pub fn short(&self) -> String {
        self.written(w!("ddd"))
    }
    pub fn weekday(&self) -> String {
        self.written(w!("dddd"))
    }
    pub fn date(&self) -> String {
        self.written(w!("d MMMM"))
    }
}
