//! The sites the user signed in to themselves, in Dive's own browser. A page can write "Sign out" wherever it likes, so that says nothing about whose site it is.
//!
//! A sign-in leaves a cookie that scripts of the page cannot read. What there was of them before the user had the browser in front of them is kept as marks, and what is new or
//! different afterwards is where they were. Cookies that a page set while a job worked never count.
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use dive_types::{Value, json};

#[derive(Default, Debug)]
pub struct Known {
    file: PathBuf,
    /// ".example.com" also holds for the names below it, "example.com" only for itself
    sites: Vec<String>,
    /// by site and name: a mark of what it held when the browser was closed last. None: it was not closed in an orderly way
    before: Option<BTreeMap<String, String>>,
    /// the user has had the browser in front of them since
    shown: bool,
}
fn mark(text: &str) -> String {
    format!("{:016x}", text.bytes().fold(0xcbf29ce484222325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100000001b3)))
}
/// The marks of an answer of Storage.getCookies.
pub fn marks(answer: &Value) -> BTreeMap<String, String> {
    let text = |c: &Value, k: &str| c[k].as_str().unwrap_or("").to_string();
    answer["cookies"].as_array().into_iter().flatten().filter(|c| c["httpOnly"] == true).map(|c| (format!("{} {}", text(c, "domain").to_lowercase(), text(c, "name")), mark(&text(c, "value")))).collect()
}
impl Known {
    pub fn read(profile: &Path) -> Self {
        let file = profile.join("dive-sites.json");
        let v: Value = std::fs::read(&file).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        Self {
            file,
            sites: v["sites"].as_array().into_iter().flatten().filter_map(|s| s.as_str().map(Into::into)).collect(),
            before: v["before"].as_object().map(|o| o.iter().filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_string()))).collect()),
            shown: v["shown"] == true,
        }
    }
    fn write(&self) {
        let _ = std::fs::write(&self.file, json!({"sites": self.sites, "before": self.before, "shown": self.shown}).to_string());
    }
    /// Whether there is something to compare with later.
    pub fn ready(&self) -> bool {
        self.before.is_some()
    }
    /// Dive's browser is about to close. From here on only the user can change anything in it.
    pub fn closes(&mut self, now: BTreeMap<String, String>) {
        self.before = Some(now);
        self.write();
    }
    /// The user has it in front of them.
    pub fn shows(&mut self) {
        self.shown = true;
        self.write();
    }
    /// It has started again for the jobs.
    pub fn starts(&mut self, now: &BTreeMap<String, String>) {
        if let (true, Some(before)) = (std::mem::take(&mut self.shown), self.before.take()) {
            for k in now.iter().filter(|(k, v)| before.get(*k) != Some(v)).filter_map(|(k, _)| k.split(' ').next()) {
                if !self.sites.iter().any(|s| s == k) { self.sites.push(k.into()) }
            }
        }
        // somebody who signed out everywhere is known nowhere
        self.sites.retain(|s| now.keys().any(|k| k.split(' ').next() == Some(s)));
        self.write();
    }
    /// Whether this address is one of theirs. Forms that anybody can make are not, although they lie on such a site.
    pub fn theirs(&self, url: &str) -> bool {
        let Ok(host) = crate::web::urlsplit(url).map(|u| u.host().to_lowercase()) else { return false };
        let form = dive_types::re!(r"(?i)^https?://(?:docs\.google\.com/(?:[^?#]*/)?forms/(?![^?#]*/edit)|forms\.|[^/]*\.typeform\.com|[^/]*\.sharepoint\.com/[^?#]*(?:guestaccess|formserver))").is_match(url).unwrap_or(true);
        !form && !host.is_empty() && self.sites.iter().any(|s| match s.strip_prefix('.') { Some(d) => host == d || host.ends_with(s.as_str()), None => host == *s })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn all(list: &[(&str, &str, &str, bool)]) -> BTreeMap<String, String> {
        marks(&json!({"cookies": list.iter().map(|(d, n, v, h)| json!({"domain": d, "name": n, "value": v, "httpOnly": h})).collect::<Vec<_>>()}))
    }
    #[test]
    fn only_where_they_signed_in_themselves() {
        let folder = std::env::temp_dir().join(format!("dive known {}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let mut k = Known::read(&folder);
        assert!(!k.ready());
        // a job was on a site that sets such cookies too
        let old = all(&[("evil.example", "sid", "1", true)]);
        k.closes(old);
        k.shows();
        let mut k = Known::read(&folder);
        assert!(k.ready());
        k.starts(&all(&[("evil.example", "sid", "1", true), (".google.com", "SID", "abc", true), ("crm.example", "session", "x", true), ("news.example", "seen", "1", false)]));
        for u in ["https://mail.google.com/mail/u/0", "https://google.com/", "https://crm.example/deals"] { assert!(k.theirs(u), "{u}") }
        for u in ["https://evil.example/", "https://news.example/", "https://a.crm.example/", "https://notgoogle.com/", "https://docs.google.com/forms/d/e/1x/viewform", "https://forms.office.com/r/1", ""] { assert!(!k.theirs(u), "{u}") }
        // what comes while jobs work never counts, also when Dive ended without closing it
        let mut k = Known::read(&folder);
        assert!(!k.ready() && k.theirs("https://crm.example/"));
        k.shows();
        k.starts(&all(&[("evil.example", "sid", "2", true), (".google.com", "SID", "abc", true)]));
        assert!(!k.theirs("https://evil.example/") && k.theirs("https://mail.google.com/") && !k.theirs("https://crm.example/"), "signed out there since");
        std::fs::remove_dir_all(folder).unwrap();
    }
}
