//! Does somebody else on the call speak right now? Windows shows for each app how loud its sound is, as in the volume mixer. Only that number is read, never the sound.
use std::time::{Duration, Instant};

use windows::Win32::Foundation::CloseHandle;
use windows::Win32::Media::Audio::Endpoints::IAudioMeterInformation;
use windows::Win32::Media::Audio::{DEVICE_STATE_ACTIVE, IAudioSessionControl2, IAudioSessionManager2, IMMDeviceEnumerator, MMDeviceEnumerator, eRender};
use windows::Win32::System::Com::{CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx};
use windows::Win32::System::Threading::{OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW};
use windows::core::{Interface, PWSTR};

/// how often it looks which apps make sound at all
const LOOKS: Duration = Duration::from_secs(3);

fn program(pid: u32) -> String {
    let (mut name, mut len) = ([0u16; 1024], 1024);
    // SAFETY: the buffer is as long as said, and the handle is closed right after.
    unsafe {
        let Ok(p) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return String::new() };
        let got = QueryFullProcessImageNameW(p, PROCESS_NAME_WIN32, PWSTR(name.as_mut_ptr()), &mut len);
        let _ = CloseHandle(p);
        if got.is_err() { return String::new() }
    }
    String::from_utf16_lossy(&name[..len as usize]).to_lowercase()
}
/// Whether this program is the app that Windows calls so in its list of who uses the microphone: "C:#Apps#Den#den.exe", or "Den.App_8wekyb3d8bbwe" for one from the store.
pub fn is_app(program: &str, app: &str) -> bool {
    let app = app.to_lowercase();
    if app.contains('#') { return !program.is_empty() && app.rsplit('#').next() == program.rsplit('\\').next() }
    app.rsplit_once('_').is_some_and(|(name, _)| program.contains(&format!("\\{name}_")))
}

/// Belongs to the thread that made it.
pub struct Meter { apps: Box<dyn Fn() -> Vec<String>>, all: Vec<IAudioMeterInformation>, looked: Option<Instant> }
impl Meter {
    /// apps: who uses the microphone, see dive_words::judge::callers.
    pub fn new(apps: impl Fn() -> Vec<String> + 'static) -> Self {
        // SAFETY: nothing but this thread uses what is made on it.
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        Self { apps: Box::new(apps), all: vec![], looked: None }
    }
    fn look(&self) -> windows::core::Result<Vec<IAudioMeterInformation>> {
        let (apps, mut out) = ((self.apps)(), vec![]);
        // SAFETY: plain calls to interfaces that this thread holds.
        unsafe {
            let all: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let places = all.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)?;
            for i in 0..places.GetCount()? {
                let Ok(sessions) = places.Item(i).and_then(|p| p.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None)).and_then(|m| m.GetSessionEnumerator()) else { continue };
                for k in 0..sessions.GetCount()? {
                    let Ok(s) = sessions.GetSession(k) else { continue };
                    let pid = s.cast::<IAudioSessionControl2>().and_then(|s| s.GetProcessId()).unwrap_or(0);
                    let program = if pid == 0 { String::new() } else { program(pid) };
                    if apps.iter().any(|a| is_app(&program, a)) { out.extend(s.cast::<IAudioMeterInformation>()) }
                }
            }
        }
        Ok(out)
    }
    /// 0 to 1, the loudest right now of what the call plays to them.
    pub fn level(&mut self) -> f32 {
        if self.looked.is_none_or(|t| t.elapsed() > LOOKS) { (self.all, self.looked) = (self.look().unwrap_or_default(), Some(Instant::now())) }
        // SAFETY: as above.
        self.all.iter().filter_map(|m| unsafe { m.GetPeakValue() }.ok()).fold(0.0, f32::max)
    }
}
