//! Which addresses a job may open. First as Python takes an address apart, then as a browser does: where the two differ, a page in the user's own network could hide.
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

use windows::Win32::Globalization::NormalizationKC;

use crate::gate::{Stop, no};
use crate::place::plain_host;
use crate::text::normal;

/// "My%20file.html" as it is meant.
pub(crate) fn decoded(s: &str) -> String {
    let b = s.as_bytes();
    let (mut out, mut i) = (Vec::with_capacity(b.len()), 0);
    while i < b.len() {
        let hex = (b[i] == b'%').then(|| s.get(i + 1..i + 3)).flatten().and_then(|h| u8::from_str_radix(h, 16).ok());
        out.push(hex.unwrap_or(b[i]));
        i += if hex.is_some() { 3 } else { 1 };
    }
    String::from_utf8(out).unwrap_or_else(|_| s.into())
}
/// urllib.parse.urlsplit
#[derive(Debug, Default, PartialEq)]
pub struct Url {
    pub scheme: String,
    pub netloc: String,
    pub path: String,
    pub query: String,
    pub fragment: String,
}
fn odd<T>() -> Result<T, Stop> {
    Err(Stop::Broke("ValueError".into()))
}
pub fn urlsplit(url: &str) -> Result<Url, Stop> {
    let mut url = url.trim_start_matches(|c: char| c <= ' ').replace(['\t', '\r', '\n'], "");
    let mut out = Url::default();
    if let Some((s, rest)) = url.split_once(':')
        && s.starts_with(|c: char| c.is_ascii_alphabetic())
        && s.chars().all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c))
    {
        (out.scheme, url) = (s.to_lowercase(), rest.into());
    }
    if let Some(rest) = url.strip_prefix("//") {
        let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
        let (netloc, rest) = (rest[..end].to_string(), rest[end..].to_string());
        if netloc.contains('[') != netloc.contains(']') {
            return odd();
        }
        if netloc.contains('[') {
            let host = netloc.rsplit_once('@').map_or(&*netloc, |x| x.1);
            let Some((before, inner)) = host.split_once('[') else { return odd() };
            let (inner, port) = inner.split_once(']').unwrap_or((inner, ""));
            if !before.is_empty() || !port.is_empty() && !port.starts_with(':') {
                return odd();
            }
            let future = dive_types::re!(r"\Av[a-fA-F0-9]+\..+\z").is_match(inner).unwrap_or(false);
            if inner.starts_with('v') && !future || !inner.starts_with('v') && !matches!(address(inner), Some(IpAddr::V6(_))) {
                return odd();
            }
        }
        (out.netloc, url) = (netloc, rest);
    }
    if let Some((a, b)) = url.split_once('#') {
        (out.fragment, url) = (b.into(), a.into());
    }
    if let Some((a, b)) = url.split_once('?') {
        (out.query, url) = (b.into(), a.into());
    }
    out.path = url;
    let bare = out.netloc.replace(['@', ':', '#', '?'], "");
    let flat = normal(&bare, NormalizationKC);
    if flat != bare && flat.contains(['/', '?', '#', '@', ':']) {
        return odd();
    }
    Ok(out)
}
impl Url {
    /// Whether it carries a name or a password for the page.
    fn signed(&self) -> bool {
        self.netloc.rsplit_once('@').is_some_and(|(user, _)| !matches!(user, "" | ":"))
    }
    pub fn host(&self) -> String {
        let host = self.netloc.rsplit_once('@').map_or(&*self.netloc, |x| x.1);
        let host = match host.split_once('[') {
            Some((_, b)) => b.split(']').next().unwrap_or(""),
            None => host.split(':').next().unwrap_or(""),
        };
        host.split_once('%').map_or_else(|| host.to_lowercase(), |(h, zone)| format!("{}%{zone}", h.to_lowercase()))
    }
}

/// ipaddress.ip_address, without the zone
fn address(host: &str) -> Option<IpAddr> {
    if let Ok(v4) = host.parse::<Ipv4Addr>() {
        return Some(v4.into());
    }
    let (ip, zone) = host.split_once('%').map_or((host, "x"), |(a, z)| (a, z));
    (!zone.is_empty() && !zone.contains('%')).then(|| ip.parse::<Ipv6Addr>().ok()).flatten().map(Into::into)
}
fn global4(ip: Ipv4Addr) -> bool {
    let n = u32::from(ip);
    let within = |net: [u8; 4], bits: u32| (n ^ u32::from_be_bytes(net)) >> (32 - bits) == 0;
    const OURS: [([u8; 4], u32); 13] = [([0, 0, 0, 0], 8), ([10, 0, 0, 0], 8), ([100, 64, 0, 0], 10), ([127, 0, 0, 0], 8), ([169, 254, 0, 0], 16), ([172, 16, 0, 0], 12), ([192, 0, 0, 0], 24), ([192, 0, 2, 0], 24), ([192, 168, 0, 0], 16),
        ([198, 18, 0, 0], 15), ([198, 51, 100, 0], 24), ([203, 0, 113, 0], 24), ([240, 0, 0, 0], 4)];
    !OURS.iter().any(|&(net, bits)| within(net, bits)) || within([192, 0, 0, 9], 32) || within([192, 0, 0, 10], 32)
}
fn global6(ip: Ipv6Addr) -> bool {
    if let Some(v4) = ip.to_ipv4_mapped() {
        return global4(v4);
    }
    let n = u128::from(ip);
    let any = |nets: &[(&str, u32)]| nets.iter().any(|(net, bits)| net.parse::<Ipv6Addr>().is_ok_and(|m| (n ^ u128::from(m)) >> (128 - bits) == 0));
    !any(&[("::", 127), ("64:ff9b:1::", 48), ("100::", 64), ("2001::", 23), ("2001:db8::", 32), ("2002::", 16), ("3fff::", 20), ("fc00::", 7), ("fe80::", 10)])
        || any(&[("2001:1::1", 128), ("2001:1::2", 128), ("2001:3::", 32), ("2001:4:112::", 48), ("2001:20::", 28), ("2001:30::", 28)])
}
fn local(host: &str) -> bool {
    match address(host) {
        Some(IpAddr::V4(ip)) => !global4(ip),
        Some(IpAddr::V6(ip)) => !global6(ip),
        None => !host.contains('.') || [".local", ".lan", ".home", ".internal", ".localhost", ".arpa", ".box"].iter().any(|e| host.ends_with(e)) || rule!(r"\A[\d.x]+\z").hit(host),
    }
}

/// The host a browser would really go to, and what it sends along: a backslash is a slash to it, 0x7f.1 and look-alike digits are addresses, and a dot at the end means nothing.
fn browsed(url: &str) -> Option<(String, String)> {
    let url: String = url.trim_matches(|c: char| c <= ' ').chars().filter(|c| !matches!(c, '\t' | '\r' | '\n')).collect();
    let rest = &url[url.find(':')? + 1..];
    let rest = rest.trim_start_matches(['/', '\\']);
    let end = rest.find(['/', '\\', '?', '#']).unwrap_or(rest.len());
    let host = rest[..end].rsplit_once('@').map_or(&rest[..end], |x| x.1);
    let host = match host.strip_prefix('[') {
        Some(h) => h.split(']').next()?.to_string(),
        None => plain_host(&unescaped(host.split(':').next()?)),
    };
    Some((host.strip_suffix('.').map_or(host.clone(), Into::into), rest[end..].into()))
}
/// %31 is a 1
fn unescaped(s: &str) -> String {
    let (b, mut out, mut i) = (s.as_bytes(), vec![], 0);
    while i < b.len() {
        match (b[i], s.get(i + 1..i + 3).and_then(|h| u8::from_str_radix(h, 16).ok())) {
            (b'%', Some(c)) => {
                out.push(c);
                i += 3;
            }
            (c, _) => {
                out.push(c);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}
/// 127.1, 0x7f000001 and 0177.0.0.1 all are 127.0.0.1 to a browser. None: not a number at all. Some(None): a number, but no address.
fn numbered(host: &str) -> Option<Option<Ipv4Addr>> {
    let one = |p: &str| match p.strip_prefix("0x") {
        Some("") => Some(0),
        Some(h) => u64::from_str_radix(h, 16).ok(),
        None if p.len() > 1 && p.starts_with('0') => u64::from_str_radix(p, 8).ok(),
        None => p.parse().ok(),
    };
    let parts: Vec<&str> = host.split('.').collect();
    let last = parts.last()?;
    if last.is_empty() || !last.bytes().all(|b| b.is_ascii_digit()) && !last.strip_prefix("0x").is_some_and(|h| h.bytes().all(|b| b.is_ascii_hexdigit())) {
        return None;
    }
    let n: Option<Vec<u64>> = parts.iter().map(|p| one(p)).collect();
    Some(n.filter(|n| n.len() <= 4 && n[..n.len() - 1].iter().all(|x| *x < 256) && n[n.len() - 1] < 1 << (8 * (5 - n.len()))).map(|n| {
        let end = n[n.len() - 1] as u32;
        Ipv4Addr::from(n[..n.len() - 1].iter().enumerate().fold(end, |sum, (i, x)| sum | (*x as u32) << (24 - 8 * i)))
    }))
}

/// An error unless the address is an ordinary page on the open web.
pub fn public(url: &str) -> Result<(), Stop> {
    let whole = if url.contains("://") { url.to_string() } else { format!("https://{url}") };
    let u = urlsplit(&whole)?;
    let host = u.host();
    if !matches!(&*u.scheme, "http" | "https") || host.is_empty() || u.signed() {
        return no("Only ordinary web addresses can be read");
    }
    let near = |host: &str| Err(Stop::ask(&format!("It wants to open {host}, which is in your own network"), url));
    if local(&host) {
        return near(&host);
    }
    let long = |host: &str| Err(Stop::ask(&format!("It wants to open an unusually long address at {host}. An address can carry information away"), url));
    if u.query.chars().count() + u.fragment.chars().count() > 300 || rule!(r"[\w+/=-]{120,}").hit(&u.path) {
        return long(&host);
    }
    // the same questions again about where a browser would end up
    let Some((real, rest)) = browsed(&whole).filter(|(h, _)| !h.is_empty()) else { return no("Only ordinary web addresses can be read") };
    let hidden = match (address(&real), numbered(&real)) {
        (Some(IpAddr::V6(ip)), _) => {
            let n = u128::from(ip);
            let inner = Ipv4Addr::from(n as u32); // an old address in the new form
            !global6(ip) || (n >> 32 == 0 || n >> 32 == 0x64ff9b << 64) && !global4(inner)
        }
        (_, Some(ip)) => ip.is_none_or(|ip| !global4(ip)),
        _ => local(&real) || real.ends_with(".localdomain"),
    };
    if hidden {
        return near(&real);
    }
    if rest.split_once(['?', '#']).is_some_and(|x| x.1.chars().count() > 300) {
        return long(&real);
    }
    Ok(())
}
