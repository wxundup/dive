//! Which app somebody means. People call an app by a part of its name, by what it is, or by what the speech model made of it: "ego browser" is ego lite, "my browser" the one that opens
//! their pages, and "disk cord" Discord. Found here, it is in front before a model has read the sentence.
use crate::alike::{alike, common};

const BROWSERS: [&str; 24] = ["safari", "chrome", "chromium", "edge", "msedge", "firefox", "brave", "vivaldi", "opera", "arc", "zen", "thorium", "helium", "orion", "librewolf", "waterfox", "dia", "comet", "atlas", "duckduckgo", "tor browser", "ego", "ego lite", "browser"];
/// Words in the name of an app that nobody says.
const UNSAID: [&str; 17] = ["app", "desktop", "studio", "launcher", "player", "browser", "client", "beta", "preview", "for", "windows", "mac", "new", "classic", "x64", "lite", "helper"];
/// What an app is, said after its name.
const KINDS: [&str; 12] = ["browser", "app", "player", "editor", "terminal", "client", "launcher", "messenger", "window", "program", "desktop", "application"];

pub fn is_browser(app: &str) -> bool { BROWSERS.contains(&app) || app.split([' ', '.']).any(|w| BROWSERS.contains(&w)) }

/// The one that fits, or None when it could be several.
fn only<'a>(all: &[&'a str], fits: impl Fn(&str) -> bool) -> Option<&'a str> {
    let mut hits = all.iter().filter(|a| fits(a));
    hits.next().copied().filter(|one| hits.all(|a| a == one))
}
fn bare(name: &str) -> String { name.to_lowercase().split(|c: char| !c.is_alphanumeric() && !"+#.&".contains(c)).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ").trim_matches('.').into() }

/// said: what they call it. open: the apps that run, front first. all: every app there is. browser: what opens their pages. sure: they said "switch to" and not "open" or "go to", so it is one that runs
/// and may also merely sound like it. The name is one of those given.
pub fn called(said: &str, open: &[String], all: &[String], browser: Option<&str>, sure: bool) -> Option<String> {
    let said = bare(said);
    let open: Vec<&str> = open.iter().map(String::as_str).filter(|a| !a.is_empty()).collect();
    let all: Vec<&str> = all.iter().map(String::as_str).collect();
    if said.is_empty() { return None }
    if ["browser", "web browser", "internet browser", "internet"].contains(&said.as_str()) {
        let theirs = browser.map(str::to_lowercase);
        let one = open.iter().copied().find(|a| theirs.as_deref() == Some(a)).or_else(|| open.iter().copied().find(|a| is_browser(a)));
        return one.map(Into::into).or(theirs);
    }
    if let Some(one) = open.iter().chain(&all).find(|a| bare(a) == said) { return Some((*one).into()) }
    let more = |a: &str| {
        let a = bare(a);
        a.strip_prefix(&said).and_then(|r| r.strip_prefix(' ')).is_some_and(|r| r.split(' ').all(|w| UNSAID.contains(&w) || w.bytes().all(|b| b.is_ascii_digit() || b == b'.')))
            || a.strip_suffix(&said).is_some_and(|r| r.ends_with(' ') && r.trim().split(' ').count() == 1 && !r.contains("uninstall"))
    };
    if let Some(one) = only(&open, more).or_else(|| only(&all, more)) { return Some(one.into()) }
    if let Some((name, kind)) = said.rsplit_once(' ').filter(|(_, k)| KINDS.contains(k)) {
        let web = kind == "browser";
        let part = |a: &str| bare(a) == name || web && is_browser(a) && { let a = bare(a); a.split(' ').count() < 4 && a.split(' ').any(|w| w == name) };
        if let Some(one) = only(&open, part).or_else(|| only(&all, part)) { return Some(one.into()) }
        // no other browser runs, and this one sounds like it
        if web && let Some(one) = only(&open, is_browser) && one.split(' ').any(|w| alike(w, name) >= 0.55) { return Some(one.into()) }
    }
    if !sure || said.len() < 4 || said.split(' ').all(common) { return None }
    let joined = said.replace(' ', "");
    let mut by: Vec<(f64, &str)> = open.iter().map(|a| (alike(&bare(a).replace(' ', ""), &joined), *a)).filter(|a| a.0 >= 0.84 && a.1.len() > 3).collect();
    by.sort_by(|a, b| b.0.total_cmp(&a.0));
    by.dedup_by(|a, b| a.1 == b.1);
    match by[..] { [one] => Some(one.1.into()), [one, two, ..] if one.0 - two.0 > 0.08 => Some(one.1.into()), _ => None }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn s(all: &[&str]) -> Vec<String> { all.iter().map(|a| a.to_string()).collect() }

    #[test]
    fn an_app_is_found_by_whatever_they_call_it() {
        let open = s(&["ego lite", "discord", "visual studio code", "xcode", "terminal", "claude"]);
        let all = s(&["ego lite", "discord", "visual studio code", "xcode", "terminal", "claude", "spotify", "google chrome", "zed", "docker", "photos", "photo booth", "notes", "uninstall zed"]);
        let is = |said: &str| called(said, &open, &all, Some("safari"), true);
        for (said, app) in [
            ("ego browser", "ego lite"), ("ego", "ego lite"), ("Ego Lite", "ego lite"), ("eagle browser", "ego lite"), ("the browser", ""), ("browser", "ego lite"), ("disk cord", "discord"), ("this cord", "discord"),
            ("discord", "discord"), ("discord app", "discord"), ("chrome", "google chrome"), ("chrome browser", "google chrome"), ("spotify player", "spotify"), ("zed editor", "zed"), ("claud", "claude"), ("x code", "xcode"),
            ("photo editor", ""), ("budget", ""), ("settings page", ""), ("note", ""), ("the door", ""), ("code", ""), ("mail", ""),
        ] {
            assert_eq!(is(said).unwrap_or_default(), app, "{said}");
        }
        assert_eq!(called("browser", &s(&["finder"]), &all, Some("safari"), true).as_deref(), Some("safari"));
        assert_eq!(called("disk cord", &open, &all, None, false), None, "\"go to\" may be a page");
    }
}
