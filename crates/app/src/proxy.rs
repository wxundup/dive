//! The proxy that is set in Windows, as many companies have one. It goes into the environment, where the downloads, the models and Claude Code look for it.
use windows::Win32::Networking::WinHttp::*;
use windows::core::{HSTRING, PCWSTR, PWSTR, w};

/// To be called before any thread runs. Whoever set these variables already knows better.
pub fn use_that_of_windows() {
    if ["HTTPS_PROXY", "ALL_PROXY"].iter().any(|k| std::env::var_os(k).is_some()) { return }
    let Some((proxy, around)) = of_windows() else { return };
    unsafe {
        std::env::set_var("HTTPS_PROXY", proxy);
        std::env::set_var("NO_PROXY", around);
    }
}
/// Windows hands these over for good, once in the life of Dive.
fn read(p: PWSTR) -> String {
    if p.is_null() { String::new() } else { unsafe { p.to_string() }.unwrap_or_default() }
}
fn of_windows() -> Option<(String, String)> {
    unsafe {
        let mut set = WINHTTP_CURRENT_USER_IE_PROXY_CONFIG::default();
        WinHttpGetIEProxyConfigForCurrentUser(&mut set).ok()?;
        let fixed = chosen(&read(set.lpszProxy)).map(|p| (p, around(&read(set.lpszProxyBypass))));
        if fixed.is_some() { return fixed }
        if !set.lpszAutoConfigUrl.is_null() { return by_script(WINHTTP_AUTOPROXY_OPTIONS { dwFlags: WINHTTP_AUTOPROXY_CONFIG_URL, lpszAutoConfigUrl: PCWSTR(set.lpszAutoConfigUrl.0), ..Default::default() }) }
        if !set.fAutoDetect.as_bool() { return None }
    }
    // "Detect settings automatically" is on for nearly everybody and mostly finds nothing. Windows remembers that, but the first look can take long
    let (tell, told) = std::sync::mpsc::channel();
    std::thread::spawn(move || tell.send(by_script(WINHTTP_AUTOPROXY_OPTIONS { dwFlags: WINHTTP_AUTOPROXY_AUTO_DETECT, dwAutoDetectFlags: WINHTTP_AUTO_DETECT_TYPE_DHCP | WINHTTP_AUTO_DETECT_TYPE_DNS_A, ..Default::default() })));
    told.recv_timeout(std::time::Duration::from_secs(3)).ok().flatten()
}
/// A script of the network decides, so it is asked for the place most of the traffic goes to.
fn by_script(mut how: WINHTTP_AUTOPROXY_OPTIONS) -> Option<(String, String)> {
    how.fAutoLogonIfChallenged = true.into();
    unsafe {
        let session = WinHttpOpen(w!("Dive"), WINHTTP_ACCESS_TYPE_NO_PROXY, PCWSTR::null(), PCWSTR::null(), 0);
        if session.is_null() { return None }
        let _ = WinHttpSetTimeouts(session, 3000, 3000, 3000, 3000);
        let mut got = WINHTTP_PROXY_INFO::default();
        let asked = WinHttpGetProxyForUrl(session, &HSTRING::from("https://huggingface.co/"), &mut how, &mut got);
        let _ = WinHttpCloseHandle(session);
        asked.ok()?;
        chosen(&read(got.lpszProxy)).map(|p| (p, around(&read(got.lpszProxyBypass))))
    }
}
/// The one for https out of "proxy:8080" or "http=a:80;https=b:81".
fn chosen(set: &str) -> Option<String> {
    let all: Vec<&str> = set.split([';', ' ']).map(str::trim).filter(|s| !s.is_empty()).collect();
    let of = |k: &str| all.iter().find_map(|s| s.strip_prefix(k));
    let one = of("https=").or_else(|| all.iter().copied().find(|s| !s.contains('='))).or_else(|| of("http="))?;
    Some(format!("http://{}", one.trim_start_matches("http://").trim_start_matches("https://").trim_end_matches('/')))
}
/// Where it is not used. Models on this PC never go through it.
fn around(set: &str) -> String {
    let mut all = vec!["localhost", "127.0.0.1"];
    all.extend(set.split([';', ' ']).map(str::trim).filter(|s| !s.is_empty() && !s.starts_with('<')));
    all.join(",")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn what_windows_writes_there() {
        for (set, want) in [("proxy.corp:8080", Some("http://proxy.corp:8080")), ("http=a:80;https=b:81", Some("http://b:81")), ("http=a:80;ftp=c:1", Some("http://a:80")), ("http://p:3128/", Some("http://p:3128")), ("", None), ("socks=x:1", None)] {
            assert_eq!(chosen(set).as_deref(), want, "{set}");
        }
        assert_eq!(around("*.corp.local;10.*;<local>"), "localhost,127.0.0.1,*.corp.local,10.*");
        assert_eq!(around(""), "localhost,127.0.0.1");
    }
}
