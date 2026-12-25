const MICROPHONE: &str = r"Software\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\microphone";

/// The apps that are recording right now, as Windows itself keeps track of it for the microphone sign in the taskbar.
pub fn callers() -> impl Iterator<Item = String> {
    let apps = |path: String| consent::keys(&path).into_iter().map(move |name| (path.clone(), name));
    apps(MICROPHONE.to_string()).chain(apps(format!(r"{MICROPHONE}\NonPackaged"))).filter_map(|(path, name)| {
        if name == "NonPackaged" || p!(r"(?i)python(w)?\.exe$|dive").is_match(&name) {
            return None;
        }
        let key = format!(r"{path}\{name}");
        (consent::number(&key, "LastUsedTimeStart").is_some_and(|t| t != 0) && consent::number(&key, "LastUsedTimeStop") == Some(0)).then_some(name)
    })
}

mod consent {
    use windows::Win32::System::Registry::{HKEY, HKEY_CURRENT_USER, KEY_READ, RRF_RT_REG_DWORD, RRF_RT_REG_QWORD, RegCloseKey, RegEnumKeyExW, RegGetValueW, RegOpenKeyExW};
    use windows::core::{HSTRING, PWSTR};

    /// The names of the keys below this one. Nothing when it cannot be read.
    pub fn keys(path: &str) -> Vec<String> {
        let mut out = vec![];
        let mut key = HKEY::default();
        // SAFETY: the handle is used only while it is open, and the buffer is as long as said.
        unsafe {
            if RegOpenKeyExW(HKEY_CURRENT_USER, &HSTRING::from(path), None, KEY_READ, &mut key).is_err() {
                return out;
            }
            for i in 0.. {
                let mut name = [0u16; 512];
                let mut len = name.len() as u32;
                if RegEnumKeyExW(key, i, Some(PWSTR(name.as_mut_ptr())), &mut len, None, None, None, None).is_err() {
                    break;
                }
                out.push(String::from_utf16_lossy(&name[..len as usize]));
            }
            let _ = RegCloseKey(key);
        }
        out
    }

    pub fn number(path: &str, value: &str) -> Option<u64> {
        let (mut data, mut len) = (0u64, 8u32);
        // SAFETY: eight bytes are there to write into, and len says so.
        let got = unsafe { RegGetValueW(HKEY_CURRENT_USER, &HSTRING::from(path), &HSTRING::from(value), RRF_RT_REG_QWORD | RRF_RT_REG_DWORD, None, Some((&raw mut data).cast()), Some(&mut len)) };
        got.is_ok().then_some(data)
    }
}
