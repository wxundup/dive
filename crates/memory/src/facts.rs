//! Facts that change from day to day, fetched out of sight: the weather from a weather service, everything else straight from the page that holds it.
//! No window opens for it, and nobody has to watch. What pages say is content, never an instruction.
use std::io::Read as _;
use std::net::{IpAddr, ToSocketAddrs as _};
use std::path::{Path, PathBuf};
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};

use chrono::{NaiveDate, NaiveDateTime, Timelike as _};
use dive_types::py::head;
use dive_types::{Check, Fault, Result, Value, failed, json, re};
use parking_lot::Mutex;
use ureq::unversioned::resolver::{DefaultResolver, ResolvedSocketAddrs, Resolver};
use ureq::unversioned::transport::{DefaultConnector, NextTimeout};

/// Seconds that one page may take.
const LONGEST: u64 = 3;
/// Bytes that are read of one page.
const MOST: u64 = 3_000_000;
/// Characters of a page that go to the model.
const TELLS: usize = 3600;

// --- the network ------------------------------------------------------------------

/// Only what anybody can reach: never this PC, the network at home or the company.
fn open_to_all(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(a) => {
            let o = a.octets();
            !(a.is_private() || a.is_loopback() || a.is_link_local() || a.is_unspecified() || a.is_broadcast() || a.is_multicast() || a.is_documentation() || o[0] == 0 || o[0] == 100 && (64..128).contains(&o[1]) || o[0] == 198 && (18..20).contains(&o[1]) || o[0] >= 240)
        }
        IpAddr::V6(a) => match a.to_ipv4_mapped() {
            Some(v4) => open_to_all(IpAddr::V4(v4)),
            None => {
                let s = a.segments();
                let v4 = |high: u16, low: u16| open_to_all(IpAddr::V4((u32::from(high) << 16 | u32::from(low)).into()));
                match s {
                    [0x64, 0xff9b, 0, 0, 0, 0, high, low] | [0x2002, high, low, ..] => v4(high, low), // an IPv4 address on its way through IPv6
                    [0x2001, 0 | 0xdb8, ..] => false,
                    _ => s[0] & 0xe000 == 0x2000, // the only part that is given out to the public
                }
            }
        },
    }
}
/// The host of an address that may be fetched.
fn host(url: &str) -> Result<String> {
    let m = re!(r"(?i)^https://([a-z0-9.-]+\.[a-z]{2,})(?:/|\?|#|$)").captures(url).ok().flatten();
    m.map(|m| m[1].to_lowercase()).ok_or_else(|| Fault::Failed("only public https pages can be read".into()))
}
/// Looks a name up once and connects to what it found, so that a name cannot mean a public address for the check and one at home for the visit.
#[derive(Debug)]
struct Public(DefaultResolver);
impl Resolver for Public {
    fn resolve(&self, uri: &ureq::http::Uri, config: &ureq::config::Config, timeout: NextTimeout) -> std::result::Result<ResolvedSocketAddrs, ureq::Error> {
        let all = self.0.resolve(uri, config, timeout)?;
        let proxy = config.proxy().is_some_and(|p| uri.host() == Some(p.host())); // the one of a company is on its own network
        if proxy || all.iter().all(|a| open_to_all(a.ip())) { Ok(all) } else { Err(ureq::Error::Other(format!("{} is not on the public web", uri.host().unwrap_or("that")).into())) }
    }
}
fn agent() -> &'static ureq::Agent {
    static ONE: std::sync::OnceLock<ureq::Agent> = std::sync::OnceLock::new();
    ONE.get_or_init(|| {
        let safe = ureq::tls::TlsConfig::builder().provider(ureq::tls::TlsProvider::NativeTls).root_certs(ureq::tls::RootCerts::PlatformVerifier).build();
        let config = ureq::Agent::config_builder().tls_config(safe).https_only(true).max_redirects(0).max_redirects_will_error(false).timeout_global(Some(Duration::from_secs(LONGEST))).build();
        ureq::Agent::with_parts(config, DefaultConnector::new(), Public(DefaultResolver::default()))
    })
}
/// What is at that address, and what kind of thing it says it is.
fn get(url: &str, accept: &str, most: u64) -> Result<(String, Vec<u8>)> {
    let broke = |e: ureq::Error| Fault::Failed(format!("{e}"));
    let mut url = url.to_string();
    for _ in 0..4 {
        let to = host(&url)?;
        let all: Vec<_> = (to.as_str(), 443).to_socket_addrs().map_err(|e| Fault::Failed(format!("{to}: {e}")))?.collect();
        if all.is_empty() || !all.iter().all(|a| open_to_all(a.ip())) { return failed(format!("{to} is not on the public web")) }
        let mut got = agent().get(&url).header("user-agent", "Mozilla/5.0 (compatible; desktop assistant)").header("accept", accept).header("accept-language", "en").call().map_err(broke)?;
        if got.status().is_redirection() {
            let next = got.headers().get("location").and_then(|l| l.to_str().ok()).unwrap_or("").to_string();
            url = if next.starts_with('/') && !next.starts_with("//") { format!("https://{to}{next}") } else { next };
            continue;
        }
        let kind = got.headers().get("content-type").and_then(|k| k.to_str().ok()).unwrap_or("").to_lowercase();
        let mut out = vec![];
        got.body_mut().as_reader().take(most).read_to_end(&mut out).map_err(|e| Fault::Failed(format!("{to}: {e}")))?;
        return Ok((kind, out));
    }
    failed("that page sends on and on")
}
fn data(url: &str) -> Result<Value> {
    serde_json::from_slice(&get(url, "application/json", MOST)?.1).map_err(|e| Fault::Failed(format!("{e}")))
}

// --- what a page says -----------------------------------------------------------------

/// The words of a page without its scripts, menus and styles.
pub fn words_of(html: &str) -> String {
    const DROPS: [&str; 9] = ["script", "style", "svg", "noscript", "nav", "footer", "template", "iframe", "select"];
    const BREAKS: [&str; 17] = ["p", "div", "br", "li", "tr", "h1", "h2", "h3", "h4", "h5", "section", "article", "table", "ul", "dt", "dd", "title"];
    let (b, low) = (html.as_bytes(), html.to_ascii_lowercase());
    let (mut out, mut i) = (String::with_capacity(html.len() / 6), 0);
    while i < b.len() {
        if b[i] != b'<' {
            let end = html[i..].find('<').map_or(b.len(), |n| i + n);
            out.push_str(&html[i..end]);
            i = end;
            continue;
        }
        if low[i..].starts_with("<!--") { i = low[i..].find("-->").map_or(b.len(), |n| i + n + 3); continue }
        let name: String = low[i + 1..].chars().take_while(|c| c.is_ascii_alphanumeric()).collect();
        // facts for machines, such as opening hours, are the clearest there are
        let facts = name == "script" && low[i..].split('>').next().is_some_and(|t| t.contains("ld+json"));
        if DROPS.contains(&name.as_str()) {
            let close = format!("</{name}");
            let from = low[i..].find('>').map_or(b.len(), |n| i + n + 1);
            let end = low[from.min(low.len())..].find(&close).map_or(b.len(), |n| from + n);
            if facts && let Ok(v) = serde_json::from_str::<Value>(html[from..end].trim()) { out.push_str(&format!("\n{}\n", head(&slim(&v, &[]).to_string(), 1500))) }
            i = low[end..].find('>').map_or(b.len(), |n| end + n + 1);
            continue;
        }
        let end = low[i..].find('>').map_or(b.len(), |n| i + n + 1);
        let bare: String = low[i + 1..].trim_start_matches('/').chars().take_while(|c| c.is_ascii_alphanumeric()).collect();
        if name == "meta" && low[i..end].contains("description") && let Ok(Some(m)) = re!(r#"(?i)content="([^"]+)""#).captures(&html[i..end]) { out.push_str(&format!("\n{}\n", &m[1])) }
        out.push(if BREAKS.contains(&bare.as_str()) { '\n' } else { ' ' });
        i = end;
    }
    let said = plain(&out);
    let mut last = "";
    said.lines().map(str::trim).filter(|l| !l.is_empty()).filter(|l| std::mem::replace(&mut last, l) != *l).collect::<Vec<_>>().join("\n")
}
/// Entities as letters, and one blank where there are many.
fn plain(text: &str) -> String {
    let text = re!(r"&(#x?[0-9a-fA-F]+|[a-zA-Z]+);").replace_all(text, |m: &fancy_regex::Captures<str>| match &m[1] {
        "amp" => "&".into(), "lt" => "<".into(), "gt" => ">".into(), "quot" => "\"".into(), "apos" | "rsquo" | "lsquo" => "'".into(), "nbsp" => " ".into(), "ndash" | "mdash" => "-".into(), "deg" => "°".into(), "euro" => "€".into(), "pound" => "£".into(),
        n if n.starts_with('#') => { let n = &n[1..]; let c = if let Some(h) = n.strip_prefix(['x', 'X']) { u32::from_str_radix(h, 16).ok() } else { n.parse().ok() }; c.and_then(char::from_u32).map_or(String::new(), String::from) }
        _ => " ".into(),
    });
    re!(r"[ \t\r\u{a0}]+").replace_all(&text, " ").into_owned()
}
/// Data without what only machines need: addresses, numbers of records, pictures and empty fields. In a long list the entries that speak of `words` are kept.
pub fn slim(v: &Value, words: &[String]) -> Value {
    match v {
        Value::Object(o) => Value::Object(o.iter().filter(|(k, _)| !re!(r"(?i)(?:^@?(?:id|uid|guid|uuid|links?|href|logos?|images?|slug|color|type|context|etag)$|^(?:leaders|odds|tickets?|broadcasts|geoBroadcasts|venue|statistics|records)$|url|href|_id$|Id$|logo|icon|headshot|image)").is_match(k).unwrap_or(false)).filter_map(|(k, v)| {
            let v = slim(v, words);
            let empty = match &v { Value::Null => true, Value::String(s) => s.is_empty() || s.starts_with("http") || s.starts_with('<'), Value::Array(a) => a.is_empty(), Value::Object(o) => o.is_empty(), _ => false };
            (!empty).then(|| (k.clone(), v))
        }).collect()),
        Value::Array(a) => {
            // what stands in it counts, not what its fields are called: every game has a score
            fn says(v: &Value, out: &mut String) {
                match v { Value::String(s) if !s.starts_with("http") => { out.push_str(&s.to_lowercase()); out.push(' ') } Value::Array(a) => a.iter().for_each(|v| says(v, out)), Value::Object(o) => o.values().for_each(|v| says(v, out)), _ => {} }
            }
            let speaks: Vec<usize> = a.iter().map(|v| { let mut t = String::new(); says(v, &mut t); words.iter().filter(|w| t.contains(w.as_str())).count() }).collect();
            let most = speaks.iter().copied().max().unwrap_or(0);
            let mut some: Vec<&Value> = if a.len() > 3 && most > 0 { a.iter().zip(&speaks).filter(|x| *x.1 == most).map(|x| x.0).collect() } else { a.iter().collect() };
            // a season of games: what counts is what was last and what comes next
            let now = chrono::Utc::now().format("%Y-%m-%dT%H:%M").to_string();
            let day = |v: &Value| ["date", "start", "start_date", "startDate", "net", "utcDate", "time"].iter().find_map(|k| v[*k].as_str().filter(|d| re!(r"^\d{4}-\d\d-\d\d").is_match(d).unwrap_or(false))).map(String::from);
            if some.len() > 8 && some.iter().all(|v| day(v).is_some()) {
                some.sort_by_key(|v| day(v));
                let past = some.partition_point(|v| day(v).is_some_and(|d| d < now));
                some = some[past.saturating_sub(4)..(past + 3).min(some.len())].to_vec();
            }
            some.truncate(if most > 0 { 8 } else { 12 });
            Value::Array(some.into_iter().map(|v| slim(v, words)).collect())
        }
        v => v.clone(),
    }
}
/// The words of a question that say what it is about.
fn telling(q: &str) -> Vec<String> {
    re!(r"[\p{L}\p{N}]{3,}").find_iter(q).filter_map(|m| m.ok()).map(|m| m.as_str().to_lowercase()).filter(|w| !["the", "and", "for", "what", "whats", "when", "who", "how", "does", "did", "was", "are", "today", "now", "current", "latest", "last", "this", "much", "many", "right", "with", "from", "that", "has", "have", "time", "will"].contains(&w.as_str())).collect()
}
/// The part of a long text where most of these words are close together, after its beginning.
fn about(text: &str, words: &[String], most: usize) -> String {
    if text.chars().count() <= most { return text.into() }
    let begins = head(text, 400).to_string();
    let lines: Vec<&str> = text[begins.len()..].lines().collect();
    let score: Vec<usize> = lines.iter().map(|l| { let l = l.to_lowercase(); words.iter().filter(|w| l.contains(w.as_str())).count() * 3 + usize::from(l.bytes().any(|b| b.is_ascii_digit())) }).collect();
    let (mut best, mut from) = ((0, 0, lines.len()), 0);
    let (mut long, mut sum) = (0, 0);
    for to in 0..lines.len() {
        long += lines[to].chars().count() + 1;
        sum += score[to];
        while long > most - 400 && from < to { long -= lines[from].chars().count() + 1; sum -= score[from]; from += 1 }
        if sum > best.0 { best = (sum, from, to + 1) }
    }
    format!("{begins}\n…\n{}", head(&lines[best.1..best.2].join("\n"), most - 400))
}
/// The headlines of a feed and what is written under them.
fn feed(xml: &str) -> String {
    let mut out = vec![];
    for item in re!(r"(?is)<(?:item|entry)\b.*?</(?:item|entry)>").find_iter(xml).filter_map(|m| m.ok()).take(12) {
        let of = |tag: &str| { let (open, close) = (item.as_str().find(&format!("<{tag}")), item.as_str().find(&format!("</{tag}>"))); open.zip(close).filter(|(a, b)| a < b).map(|(a, b)| words_of(&plain(&item.as_str()[a..b])).replace('\n', " ")).unwrap_or_default() };
        let (title, more) = (of("title"), [of("description"), of("summary")].concat());
        if !title.is_empty() { out.push(if more.is_empty() || more == title { title } else { format!("{title}: {}", head(&more, 260)) }) }
    }
    out.join("\n")
}
/// The picture that stands for a page: of the person, the thing or the place it is about.
fn portrait(kind: &str, text: &str) -> Option<String> {
    let url = if kind.contains("json") {
        let v: Value = serde_json::from_str(text).ok()?;
        v["thumbnail"]["source"].as_str().or(v["originalimage"]["source"].as_str())?.to_string()
    } else {
        let tag = re!(r#"(?i)<meta[^>]+(?:property|name)="og:image"[^>]*>"#).find(text).ok()??.as_str();
        plain(&re!(r#"(?i)content="([^"]+)""#).captures(tag).ok()??[1])
    };
    host(&url).ok().map(|_| url)
}
/// What one page says about the question.
pub fn page(url: &str, q: &str) -> Result<String> {
    if let Some(m) = re!(r"(?i)^https://site\.(?:web\.)?api\.espn\.com/apis/site/v2/sports/([a-z-]+)/([a-z0-9._-]+)/(?:teams/([^/?#]+)|scoreboard)").captures(url).ok().flatten() { return games(url, &m[1], &m[2], m.get(3).map(|t| t.as_str())) }
    let (kind, all) = get(url, "text/html,application/json,application/xml;q=0.9,*/*;q=0.5", MOST)?;
    let words = telling(q);
    let text = String::from_utf8_lossy(&all);
    // flags and emblems are drawings, and no photo of what they stand for
    let shows = portrait(&kind, &text).filter(|u| !u.to_lowercase().contains(".svg")).map_or(String::new(), |u| format!("\nPicture of it: {u}"));
    if kind.contains("json") || text.trim_start().starts_with(['{', '[']) {
        let v: Value = serde_json::from_str(&text).map_err(|e| Fault::Failed(format!("{e}")))?;
        return Ok(head(&slim(&v, &words).to_string(), TELLS).to_string() + &shows);
    }
    if !(kind.contains("html") || kind.contains("xml") || kind.contains("text")) { return failed("that is no text") }
    let text = text.replace("<![CDATA[", "").replace("]]>", "");
    if head(&text, 600).contains("<rss") || head(&text, 600).contains("<feed") { return Some(feed(&text)).filter(|t| !t.is_empty()).ok_or_else(|| Fault::Failed("that feed is empty".into())).map(|t| head(&t, TELLS).to_string()) }
    let text = words_of(&text);
    // a wall of scripts, a question whether somebody is a robot, or a page about something else
    if text.chars().count() < 200 || re!(r"(?i)\b(?:enable javascript|are you a robot|captcha|access denied|verify you are human|unusual traffic)\b").is_match(head(&text, 600)).unwrap_or(false) { return failed("there is no text on that page") }
    let low = text.to_lowercase();
    if !words.is_empty() && !words.iter().any(|w| low.contains(w.as_str())) { return failed("that page says nothing about it") }
    Ok(about(&text, &words, TELLS) + &shows)
}

// --- games -----------------------------------------------------------------------------------

/// Results and fixtures, a line for each game. A team can stand in the address by its name.
fn games(url: &str, sport: &str, league: &str, team: Option<&str>) -> Result<String> {
    let base = format!("https://site.api.espn.com/apis/site/v2/sports/{sport}/{league}");
    let Some(team) = team else { return played(&[data(url)?], false) };
    let id = if team.bytes().all(|b| b.is_ascii_digit()) { team.to_string() } else { of_team(&data(&format!("{base}/teams?limit=400"))?, team).ok_or_else(|| Fault::Failed(format!("there is no team called {team} in {league}")))? };
    let next = (sport == "soccer").then(|| { let u = format!("{base}/teams/{id}/schedule?fixture=true"); std::thread::spawn(move || data(&u)) }); // there the games to come are a list of their own
    let mut all = vec![data(&format!("{base}/teams/{id}/schedule"))?];
    all.extend(next.and_then(|n| n.join().ok()?.ok()));
    played(&all, true)
}
fn of_team(v: &Value, name: &str) -> Option<String> {
    let only = |s: &str| s.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect::<String>();
    let want = only(&name.replace("%20", ""));
    let teams: Vec<&Value> = v["sports"][0]["leagues"][0]["teams"].as_array()?.iter().map(|t| &t["team"]).collect();
    let calls = |t: &Value| ["displayName", "shortDisplayName", "name", "location", "nickname", "abbreviation", "slug"].iter().filter_map(|k| t[*k].as_str()).map(only).collect::<Vec<_>>();
    let one = teams.iter().find(|t| calls(t).contains(&want)).or_else(|| teams.iter().find(|t| want.len() > 3 && calls(t).iter().any(|c| c.len() > 3 && (c.contains(&want) || want.contains(c.as_str())))))?;
    Some(one["id"].as_str()?.into())
}
/// The last games, the latest first, and those to come.
fn played(all: &[Value], few: bool) -> Result<String> {
    let mut games: Vec<(chrono::DateTime<chrono::Utc>, bool, String)> = vec![];
    for e in all.iter().filter_map(|v| v["events"].as_array()).flatten() {
        let c = &e["competitions"][0];
        let Some(at) = e["date"].as_str().and_then(|d| chrono::DateTime::parse_from_rfc3339(&d.replacen('Z', ":00Z", usize::from(d.len() == 17))).ok()) else { continue };
        let kind = if c["status"]["type"].is_object() { &c["status"]["type"] } else { &e["status"]["type"] };
        let over = kind["completed"] == true;
        let sides: Vec<String> = c["competitors"].as_array().into_iter().flatten().filter_map(|s| {
            let name = s["team"]["displayName"].as_str().or(s["athlete"]["displayName"].as_str())?;
            let score = s["score"]["displayValue"].as_str().or(s["score"].as_str()).filter(|_| kind["state"] != "pre");
            Some(format!("{name}{}{}", score.map_or(String::new(), |n| format!(" {n}")), if s["homeAway"] == "home" { " (home)" } else { "" }))
        }).collect();
        if sides.len() < 2 { continue }
        let when = at.with_timezone(&chrono::Local).format("%a %-d %b %Y %H:%M");
        let note = c["notes"][0]["headline"].as_str().map_or(String::new(), |n| format!(", {n}"));
        games.push((at.into(), over, format!("{when}: {}{note}, {}", sides.join(", "), kind["shortDetail"].as_str().or(kind["description"].as_str()).unwrap_or(if over { "final" } else { "to come" }))));
    }
    if games.is_empty() { return failed("no games there") }
    games.sort_by_key(|g| g.0);
    games.dedup_by(|a, b| a.2 == b.2);
    let (mut past, mut next): (Vec<_>, Vec<_>) = games.into_iter().partition(|g| g.1);
    past.reverse();
    if few { past.truncate(6); next.truncate(4) }
    let list = |name: &str, g: Vec<(chrono::DateTime<chrono::Utc>, bool, String)>| if g.is_empty() { String::new() } else { format!("{name}\n{}\n", g.into_iter().map(|g| g.2).collect::<Vec<_>>().join("\n")) };
    let team = &all[0]["team"];
    let stands = [&team["standingSummary"], &team["recordSummary"]].iter().filter_map(|s| s.as_str()).collect::<Vec<_>>().join(", ");
    Ok(head(&format!("{}{}{}", if stands.is_empty() { String::new() } else { format!("{}: {stands}\n", team["displayName"].as_str().unwrap_or("")) }, list("Played, the latest first:", past), list("Now or to come:", next)), TELLS).trim().to_string())
}

// --- several at once ----------------------------------------------------------------------

/// Pages that are being read. The first that says something is enough, with a moment more for the others.
pub struct Pages { rx: mpsc::Receiver<(String, Result<String>)>, left: usize }
pub fn read(urls: &[String], q: &str) -> Pages {
    let (tx, rx) = mpsc::channel();
    for url in urls {
        let (tx, url, q) = (tx.clone(), url.clone(), q.to_string());
        std::thread::spawn(move || { let got = page(&url, &q); let _ = tx.send((url, got)); });
    }
    Pages { rx, left: urls.len() }
}
impl Pages {
    /// (address, what it says) of those that said something.
    pub fn wait(mut self, stop: Check) -> Result<Vec<(String, String)>> {
        let (mut out, mut end) = (vec![], Instant::now() + Duration::from_secs(LONGEST));
        while self.left > 0 && Instant::now() < end {
            stop()?;
            match self.rx.recv_timeout(Duration::from_millis(15)) {
                Ok((url, got)) => {
                    self.left -= 1;
                    if let Ok(text) = got { out.push((url, text)); end = end.min(Instant::now() + Duration::from_millis(250)) }
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            }
        }
        Ok(out)
    }
}

/// A picture from the web as a file, so that it can be shown. Nothing else than a picture is kept.
pub fn picture(url: &str, folder: &Path) -> Result<PathBuf> {
    let (kind, all) = get(url, "image/jpeg,image/png,image/webp", 12_000_000)?;
    let ext = match all.get(..4) { Some([0xff, 0xd8, ..]) => "jpg", Some([0x89, b'P', b'N', b'G']) => "png", Some(b"RIFF") => "webp", _ => return failed(format!("that is no picture but {kind}")) };
    std::fs::create_dir_all(folder).map_err(|e| Fault::Failed(e.to_string()))?;
    // a name of its own, because two can be on show, and the old ones go
    for old in std::fs::read_dir(folder).into_iter().flatten().flatten().filter(|f| f.file_name().to_string_lossy().starts_with("shown-")) {
        if old.metadata().and_then(|m| m.modified()).is_ok_and(|t| t.elapsed().is_ok_and(|e| e.as_secs() > 3600)) { let _ = std::fs::remove_file(old.path()); }
    }
    let name = url.bytes().fold(0xcbf29ce484222325u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x100000001b3));
    let path = folder.join(format!("shown-{name:016x}.{ext}"));
    std::fs::write(&path, all).map_err(|e| Fault::Failed(e.to_string()))?;
    Ok(path)
}

// --- the weather -----------------------------------------------------------------------------

/// Where somebody is, as far as their connection tells.
#[derive(Clone, Debug, PartialEq)]
pub struct Place { pub name: String, pub lat: f64, pub lon: f64, pub country: String }
#[derive(Clone, Debug)]
pub struct Day { pub date: NaiveDate, pub low: f64, pub high: f64, pub sky: &'static str, pub wet: f64 }
#[derive(Clone, Debug)]
pub struct Hour { pub at: NaiveDateTime, pub temp: f64, pub sky: &'static str, pub wet: f64 }
#[derive(Clone, Debug)]
pub struct Weather { pub place: String, pub now: f64, pub feels: f64, pub sky: &'static str, pub wind: f64, pub at: NaiveDateTime, pub days: Vec<Day>, pub hours: Vec<Hour>, /** °F and miles */ pub miles: bool }

/// The names are those of the drawings. A little drizzle that will hardly come does not make a rainy day.
fn sky(code: i64, night: bool, wet: f64) -> &'static str {
    match code {
        51..=57 | 61 | 80 if wet < 45.0 => "cloud",
        0 | 1 => if night { "moon" } else { "sun" },
        2 => if night { "cloud-moon" } else { "cloud-sun" },
        45 | 48 => "cloud-fog",
        51..=67 | 80..=82 => "cloud-rain",
        71..=77 | 85 | 86 => "cloud-snow",
        95.. => "cloud-lightning",
        _ => "cloud",
    }
}
fn wet(sky: &str) -> bool { ["cloud-rain", "cloud-snow", "cloud-lightning"].contains(&sky) }

/// What the weather service sent.
pub fn weather_of(v: &Value, place: &str, miles: bool) -> Option<Weather> {
    let num = |v: &Value| v.as_f64();
    let list = |k: &str, of: &str| v[k][of].as_array().cloned().unwrap_or_default();
    let when = |v: &Value| NaiveDateTime::parse_from_str(v.as_str()?, "%Y-%m-%dT%H:%M").ok();
    let (now, at) = (&v["current"], when(&v["current"]["time"])?);
    let (dates, codes, high, low, rain) = (list("daily", "time"), list("daily", "weather_code"), list("daily", "temperature_2m_max"), list("daily", "temperature_2m_min"), list("daily", "precipitation_probability_max"));
    let days = dates.iter().enumerate().filter_map(|(i, d)| {
        let chance = rain.get(i).and_then(num).unwrap_or(0.0);
        Some(Day { date: NaiveDate::parse_from_str(d.as_str()?, "%Y-%m-%d").ok()?, low: num(low.get(i)?)?, high: num(high.get(i)?)?, sky: sky(codes.get(i)?.as_i64()?, false, chance), wet: chance })
    }).collect::<Vec<_>>();
    let (times, temps, codes, rain, light) = (list("hourly", "time"), list("hourly", "temperature_2m"), list("hourly", "weather_code"), list("hourly", "precipitation_probability"), list("hourly", "is_day"));
    let hours = times.iter().enumerate().filter_map(|(i, t)| {
        let chance = rain.get(i).and_then(num).unwrap_or(0.0);
        Some(Hour { at: when(t)?, temp: num(temps.get(i)?)?, sky: sky(codes.get(i)?.as_i64()?, light.get(i).and_then(Value::as_i64) == Some(0), chance), wet: chance })
    }).collect();
    if days.is_empty() { return None }
    let get = |k: &str| num(&now[k]);
    Some(Weather { place: place.into(), now: get("temperature_2m")?, feels: get("apparent_temperature")?, sky: sky(now["weather_code"].as_i64()?, now["is_day"].as_i64() == Some(0), 100.0), wind: get("wind_speed_10m").unwrap_or(0.0), at, days, hours, miles })
}

/// Hours that a forecast stays good for, and where they were a day ago they mostly still are.
const FRESH: Duration = Duration::from_secs(600);
type Kept = Vec<((i64, i64), Instant, Value)>;
#[derive(Default)]
struct Known { home: Option<(Place, Instant)>, skies: Kept }
static KNOWN: Mutex<Known> = Mutex::new(Known { home: None, skies: vec![] });

/// Their town, from the address of their connection. It is as exact as that: a town, sometimes the next one.
pub fn home() -> Result<Place> {
    if let Some((p, at)) = &KNOWN.lock().home && at.elapsed() < Duration::from_secs(3600) { return Ok(p.clone()) }
    let v = data("https://get.geojs.io/v1/ip/geo.json")?;
    let num = |k: &str| v[k].as_str().and_then(|s| s.parse().ok()).or(v[k].as_f64());
    let (Some(lat), Some(lon)) = (num("latitude"), num("longitude")) else { return failed("nobody could say where this is") };
    let name = ["city", "region", "country"].iter().find_map(|k| v[*k].as_str().filter(|s| !s.is_empty())).unwrap_or("").to_string();
    let p = Place { name, lat, lon, country: v["country_code"].as_str().unwrap_or("").into() };
    KNOWN.lock().home = Some((p.clone(), Instant::now()));
    Ok(p)
}
/// The place with this name. "Springfield, Illinois" is one of many.
fn find(name: &str) -> Result<Place> {
    let (first, rest) = name.split_once(',').map_or((name, ""), |(a, b)| (a, b.trim()));
    let q: String = first.trim().bytes().map(|b| if b.is_ascii_alphanumeric() { (b as char).to_string() } else { format!("%{b:02X}") }).collect();
    let v = data(&format!("https://geocoding-api.open-meteo.com/v1/search?name={q}&count=10&language=en"))?;
    let all = v["results"].as_array().cloned().unwrap_or_default();
    let rest = rest.to_lowercase();
    let fits = |p: &&Value| rest.is_empty() || ["country", "admin1", "admin2", "country_code"].iter().any(|k| p[*k].as_str().is_some_and(|s| { let s = s.to_lowercase(); s == rest || s.len() > 3 && rest.contains(&s) }));
    let Some(p) = all.iter().find(fits).or(all.first()) else { return failed(format!("there is no place called {name}")) };
    Ok(Place { name: p["name"].as_str().unwrap_or(first).into(), lat: p["latitude"].as_f64().unwrap_or(0.0), lon: p["longitude"].as_f64().unwrap_or(0.0), country: p["country_code"].as_str().unwrap_or("").into() })
}
/// The weather at a place by name, at that latitude and longitude if they are known, or where they are.
pub fn weather(place: &str, at: Option<(f64, f64)>) -> Result<Weather> {
    let mine = std::thread::spawn(home); // it also says which degrees they count in
    let p = match (place.trim(), at) {
        ("", _) => mine.join().unwrap_or_else(|_| failed("nobody could say where this is"))?,
        (name, Some((lat, lon))) if lat.abs() <= 90.0 && lon.abs() <= 180.0 => Place { name: name.split(',').next().unwrap_or(name).trim().into(), lat, lon, country: String::new() },
        (name, _) => find(name)?,
    };
    let key = ((p.lat * 20.0).round() as i64, (p.lon * 20.0).round() as i64);
    let old = KNOWN.lock().skies.iter().find(|s| s.0 == key && s.1.elapsed() < FRESH).map(|s| s.2.clone());
    let v = match old {
        Some(v) => v,
        None => {
            let v = data(&format!("https://api.open-meteo.com/v1/forecast?latitude={:.3}&longitude={:.3}&timezone=auto&forecast_days=8&current=temperature_2m,apparent_temperature,weather_code,is_day,wind_speed_10m&daily=weather_code,temperature_2m_max,temperature_2m_min,precipitation_probability_max&hourly=temperature_2m,weather_code,precipitation_probability,is_day", p.lat, p.lon))?;
            let mut known = KNOWN.lock();
            known.skies.retain(|s| s.0 != key && s.1.elapsed() < FRESH);
            known.skies.push((key, Instant::now(), v.clone()));
            v
        }
    };
    let country = KNOWN.lock().home.as_ref().map(|h| h.0.country.clone()).unwrap_or_default();
    weather_of(&v, &p.name, ["US", "LR", "BS", "BZ", "KY", "PW"].contains(&country.as_str())).ok_or_else(|| Fault::Failed("the weather service sent nothing that can be read".into()))
}
/// Fetches the weather where they are before anybody has asked for it in full.
pub fn expect_weather() {
    std::thread::spawn(|| weather("", None));
}

/// What of the weather is asked about.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum When { Now, Day(usize), Week }

impl Weather {
    fn deg(&self, c: f64) -> f64 { if self.miles { (c * 1.8 + 32.0).round() } else { c.round() } }
    fn unit(&self) -> &'static str { if self.miles { "°F" } else { "°C" } }
    fn name(&self, i: usize) -> String { if i == 0 { "today".into() } else if i == 1 { "tomorrow".into() } else { self.days[i].date.format("%A").to_string() } }
    /// "today", "tomorrow", "Friday", "week" or a date. Anything else is now.
    pub fn when(&self, word: &str) -> When {
        let w = word.trim().to_lowercase();
        let day = self.days.iter().position(|d| { let name = d.date.format("%A").to_string().to_lowercase(); w.len() > 2 && name.starts_with(head(&w, 3)) && name.starts_with(w.trim_end_matches('s')) || d.date.format("%Y-%m-%d").to_string() == w });
        match w.as_str() { "week" | "weekend" | "days" | "forecast" | "next days" => When::Week, "today" | "tonight" => When::Day(0), "tomorrow" if self.days.len() > 1 => When::Day(1), _ => day.map_or(When::Now, When::Day) }
    }
    fn clock(&self, h: &Hour) -> String {
        let n = h.at.hour();
        if self.miles { format!("{} {}", if n.is_multiple_of(12) { 12 } else { n % 12 }, if n < 12 { "AM" } else { "PM" }) } else { h.at.format("%H:%M").to_string() }
    }
    /// The hours of a day that are still to come.
    fn of_day(&self, i: usize) -> Vec<&Hour> { self.hours.iter().filter(|h| Some(h.at.date()) == self.days.get(i).map(|d| d.date) && (i > 0 && h.at.hour() >= 6 || i == 0 && h.at + chrono::Duration::minutes(59) > self.at)).collect() }
    /// "sunny", "dry", "rain": a day in a word.
    fn word(sky: &str) -> &'static str {
        match sky { "sun" => "sunny", "moon" => "clear", "cloud-sun" | "cloud-moon" => "partly cloudy", "cloud-fog" => "foggy", "cloud-rain" => "rainy", "cloud-snow" => "snowy", "cloud-lightning" => "stormy", _ => "cloudy" }
    }
    fn falls(sky: &str) -> &'static str { match sky { "cloud-snow" => "snow", "cloud-lightning" => "storms", _ => "rain" } }
    /// When it begins or ends to rain on that day: "rain from 15:00", "rain until 11:00".
    fn turns(&self, i: usize) -> Option<String> {
        let hours = self.of_day(i);
        let first = hours.iter().position(|h| wet(h.sky))?;
        let what = Self::falls(hours[first].sky);
        let dry = hours[first..].iter().position(|h| !wet(h.sky)).map(|n| first + n);
        Some(match (first, dry) {
            (0, Some(d)) => format!("{what} until {}", self.clock(hours[d])),
            (0, None) => format!("{what} all day"),
            (f, _) => format!("{what} from {}", self.clock(hours[f])),
        })
    }
    /// The answer in a few words, short enough to be written large.
    pub fn says(&self, when: When) -> String {
        let up = |s: String| { let mut c = s.chars(); c.next().map_or(String::new(), |f| f.to_uppercase().collect::<String>() + c.as_str()) };
        match when {
            When::Now => {
                let is = format!("{}° and {}", self.deg(self.now), Self::word(self.sky));
                match self.turns(0) { Some(t) if !wet(self.sky) => format!("{is}, {t}"), Some(t) if t.contains("until") => format!("{}°, {t}", self.deg(self.now)), _ => is }
            }
            When::Day(i) => {
                let d = &self.days[i];
                let name = self.name(i);
                match self.turns(i) { Some(t) => up(format!("{name} {}°, {t}", self.deg(d.high))), None => up(format!("{name} {}° and {}", self.deg(d.high), Self::word(if wet(d.sky) { "cloud" } else { d.sky }))) }
            }
            When::Week => {
                let days = &self.days[..self.days.len().min(7)];
                let wets: Vec<usize> = (0..days.len()).filter(|i| wet(days[*i].sky)).collect();
                let what = wets.first().map_or("rain", |i| Self::falls(days[*i].sky));
                let sunny = |r: std::ops::Range<usize>| r.clone().filter(|i| ["sun", "cloud-sun"].contains(&days[*i].sky)).count() * 2 > r.len();
                let on = |i: usize| self.name(i);
                match (wets.first(), wets.len()) {
                    (None, _) => if sunny(0..days.len()) { "Sunny all week".into() } else { "Dry all week".into() },
                    (_, n) if n == days.len() => up(format!("{what} every day")),
                    (Some(0), n) if wets[n - 1] == n - 1 => up(format!("{what} until {}, then {}", on(n - 1), if sunny(n..days.len()) { "sun" } else { "dry" })),
                    (Some(1), _) => format!("{} today, {what} tomorrow", if sunny(0..1) { "Sunny" } else { "Dry" }),
                    (Some(&f), _) if f > 1 => format!("{} until {}", if sunny(0..f) { "Sunny" } else { "Dry" }, on(f - 1)),
                    (_, n) if n < 4 => up(format!("{what} {}", wets.iter().map(|i| if *i < 2 { on(*i) } else { days[*i].date.format("%a").to_string() }).collect::<Vec<_>>().join(", "))),
                    _ => up(format!("{what} most days")),
                }
            }
        }
    }
    /// The pictures that follow each other: the sky as it moves, how warm it is, and what comes.
    pub fn views(&self, when: When) -> Vec<Value> {
        let sky = |s: &str| json!({"kind": "icon", "name": s});
        let days = |from: usize, mark: Option<usize>| {
            let some: Vec<&Day> = self.days.iter().skip(from).take(7).collect();
            let mut v = json!({"kind": "days", "unit": "°", "items": some.iter().map(|d| json!([d.date.format("%a").to_string(), self.deg(d.low), self.deg(d.high), d.sky])).collect::<Vec<_>>()});
            if let Some(m) = mark { v["mark"] = json!(m) }
            v
        };
        let hours = |i: usize| {
            let all = self.of_day(i);
            let step = all.len().div_ceil(8).max(1);
            let some: Vec<Value> = all.chunks(step).map(|c| json!([self.clock(c[0]), self.deg(c[0].temp), c.iter().find(|h| wet(h.sky)).unwrap_or(&c[0]).sky])).collect();
            (some.len() > 3).then(|| json!({"kind": "line", "unit": "°", "items": some}))
        };
        match when {
            When::Now => vec![sky(self.sky), json!({"kind": "number", "value": self.deg(self.now), "unit": self.unit(), "note": format!("Feels like {}°", self.deg(self.feels))}), days(0, None)],
            When::Day(i) => vec![sky(if self.turns(i).is_some() { self.of_day(i).iter().find(|h| wet(h.sky)).map_or(self.days[i].sky, |h| h.sky) } else if wet(self.days[i].sky) { "cloud" } else { self.days[i].sky }), hours(i).unwrap_or_else(|| days(0, Some(i)))],
            When::Week => {
                let first = self.days[0].sky;
                let turn = self.days.iter().take(7).find(|d| wet(d.sky) != wet(first)).map(|d| d.sky);
                std::iter::once(sky(first)).chain(turn.map(sky)).chain([days(0, None)]).collect()
            }
        }
    }
    pub fn title(&self, when: When) -> String { match when { When::Day(i) => format!("{} {}", self.place, self.name(i)), _ => self.place.clone() } }
    /// For the model, which answers a question about it itself.
    pub fn told(&self) -> String {
        let u = self.unit();
        let mut out = vec![format!("{} now, {}: {}{u}, feels like {}{u}, {}, wind {}", self.place, self.at.format("%A %H:%M"), self.deg(self.now), self.deg(self.feels), Self::word(self.sky), if self.miles { format!("{} mph", (self.wind * 0.621).round()) } else { format!("{} km/h", self.wind.round()) })];
        out.push(format!("Hours: {}", self.hours.iter().filter(|h| h.at + chrono::Duration::minutes(59) > self.at).step_by(2).take(18).map(|h| format!("{} {}° {} {}%", h.at.format("%a %H:%M"), self.deg(h.temp), Self::word(h.sky), h.wet)).collect::<Vec<_>>().join("; ")));
        out.push(format!("Days: {}", self.days.iter().map(|d| format!("{} {} to {}° {}, rain {}%", d.date.format("%a %-d %b"), self.deg(d.low), self.deg(d.high), Self::word(d.sky), d.wet)).collect::<Vec<_>>().join("; ")));
        out.join("\n")
    }
}

/// The weather that was fetched last, for a picture of it that the model asks for by name.
pub type Last = Arc<Mutex<Option<(Weather, When)>>>;

#[cfg(test)]
mod tests {
    use super::*;

    fn week(codes: [i64; 8], chance: [f64; 8]) -> Weather {
        let days: Vec<String> = (12..20).map(|d| format!("2026-01-{d}")).collect(); // a Monday
        let hours: Vec<String> = days.iter().take(2).flat_map(|d| (0..24).map(move |h| format!("{d}T{h:02}:00"))).collect();
        let rain = |h: usize| if codes[h / 24] >= 61 && h % 24 >= 15 { codes[h / 24] } else { 0 };
        weather_of(&json!({"current": {"time": "2026-01-12T10:15", "temperature_2m": 17.6, "apparent_temperature": 16.2, "weather_code": 0, "is_day": 1, "wind_speed_10m": 11.0},
            "daily": {"time": days, "weather_code": codes, "temperature_2m_max": [18.2, 19, 20, 21, 17, 15, 14, 13], "temperature_2m_min": [9, 10, 10, 11, 9, 8, 7, 6], "precipitation_probability_max": chance},
            "hourly": {"time": hours, "temperature_2m": (0..48).map(|h| 10.0 + (h % 24) as f64 / 3.0).collect::<Vec<_>>(), "weather_code": (0..48).map(rain).collect::<Vec<_>>(), "precipitation_probability": vec![80; 48], "is_day": vec![1; 48]}}), "Porto", false).unwrap()
    }
    const LIKELY: [f64; 8] = [80.0; 8];

    #[test]
    fn a_week_in_a_few_words() {
        for (codes, says) in [([0, 1, 0, 0, 61, 63, 0, 0], "Sunny until Thursday"), ([0; 8], "Sunny all week"), ([3; 8], "Dry all week"), ([63; 8], "Rain every day"), ([61, 61, 61, 0, 0, 0, 0, 0], "Rain until Wednesday, then sun"), ([0, 61, 0, 0, 0, 0, 0, 0], "Sunny today, rain tomorrow"), ([71, 0, 0, 71, 0, 0, 0, 0], "Snow today, Thu"), ([3, 3, 95, 0, 0, 0, 0, 0], "Dry until tomorrow")] {
            assert_eq!(week(codes, LIKELY).says(When::Week), says);
        }
        // a little drizzle that will hardly come is no rain
        assert_eq!(week([0, 1, 51, 0, 0, 80, 0, 0], [10.0; 8]).says(When::Week), "Sunny all week");
        for codes in [[0, 1, 0, 0, 61, 63, 0, 0], [61, 61, 61, 0, 0, 0, 0, 0], [71, 0, 0, 71, 0, 0, 0, 0]] { assert!(week(codes, LIKELY).says(When::Week).chars().count() <= 34, "it is written large") }
    }
    #[test]
    fn a_day_in_another_language_is_no_day_and_no_crash() {
        let w = week([0; 8], LIKELY);
        for word in ["mañana", "ma\u{f1}", "\u{660e}\u{65e5}", "ñ", ""] { assert_eq!(w.when(word), When::Now, "{word}") }
        assert_eq!((w.when("Fri"), w.when("fridays"), w.when("week")), (When::Day(4), When::Day(4), When::Week));
    }
    #[test]
    fn only_the_public_web_is_reached() {
        for (ip, open) in [("93.184.215.14", true), ("10.0.0.1", false), ("169.254.169.254", false), ("2606:2800:21f:cb07::1", true), ("::1", false), ("::ffff:127.0.0.1", false), ("::7f00:1", false), ("fd00::1", false), ("fe80::1", false), ("64:ff9b::5db8:d70e", true), ("64:ff9b::a00:1", false), ("2002:c0a8:101::1", false), ("2001:db8::1", false)] {
            assert_eq!(open_to_all(ip.parse().unwrap()), open, "{ip}");
        }
        // also when the check before it was passed: the name is looked up for the visit itself
        let went = agent().get("https://localhost/").call();
        assert!(went.as_ref().is_err_and(|e| e.to_string().contains("not on the public web")), "{went:?}");
    }
    #[test]
    fn one_day_and_now() {
        let w = week([61, 0, 0, 0, 0, 0, 0, 0], LIKELY);
        assert_eq!((w.says(When::Now), w.says(When::Day(0)), w.says(When::Day(1))), ("18° and sunny, rain from 15:00".into(), "Today 18°, rain from 15:00".into(), "Tomorrow 19° and sunny".into()));
        assert_eq!(["week", "Friday", "tomorrow", "tonight", "", "2026-01-14", "fri", "sometime"].map(|t| w.when(t)), [When::Week, When::Day(4), When::Day(1), When::Day(0), When::Now, When::Day(2), When::Day(4), When::Now]);
        let miles = Weather { miles: true, ..w.clone() };
        assert_eq!(miles.says(When::Now), "64° and sunny, rain from 3 PM");
        for when in [When::Now, When::Day(0), When::Day(5), When::Week] { let v = w.views(when); assert!(v.len() > 1 && v[0]["kind"] == "icon" && v.last().unwrap()["kind"] != "icon", "{v:?}") }
        assert!(w.told().contains("Porto now, Monday 10:15: 18°C, feels like 16°C, sunny"));
    }
    #[test]
    fn the_words_of_a_page() {
        let page = r#"<html><head><title>Opening hours</title><style>p{}</style><script>var a = "<p>no</p>"</script><script type="application/ld+json">{"@type":"Museum","openingHours":"Mo-Fr 09:00-18:00","url":"https://x.example"}</script></head><body><nav>Home Shop</nav><p>Open&nbsp;until <b>9&#58;00</b> PM &amp; later</p><!-- <p>old</p> --><footer>Imprint</footer></body>"#;
        let said = words_of(page);
        assert!(said.contains("Open until 9:00 PM & later") && said.contains("Mo-Fr 09:00-18:00"), "{said}");
        for no in ["Shop", "Imprint", "old", "var a", "x.example"] { assert!(!said.contains(no), "{no} in {said}") }
    }
    #[test]
    fn a_feed_and_the_picture_of_a_page() {
        assert_eq!(feed("<rss><channel><title>News</title><link>https://a.example</link><item><title>Bridge opens</title><description>&lt;p&gt;After ten years.&lt;/p&gt;</description><link>https://a.example/1</link></item><item><title>Rain</title></item></channel></rss>"), "Bridge opens: After ten years.\nRain");
        assert_eq!(portrait("text/html", r#"<meta property="og:image" content="https://a.example/x.jpg?a=1&amp;b=2">"#).as_deref(), Some("https://a.example/x.jpg?a=1&b=2"));
        assert_eq!(portrait("application/json", r#"{"thumbnail":{"source":"https://upload.example.org/a.jpg"}}"#).as_deref(), Some("https://upload.example.org/a.jpg"));
        assert_eq!(portrait("text/html", r#"<meta property="og:image" content="https://10.0.0.1/x.jpg">"#), None);
    }
    #[test]
    fn a_page_that_ends_in_the_middle() {
        for page in ["<p", "<script>", "<!--", "<nav><p>ü", "a<", "<script type=ld+json>{", "é<b>ü</b"] { words_of(page); }
    }
    #[test]
    fn of_long_data_the_part_that_was_asked_about() {
        let games: Vec<Value> = (0..30).map(|i| json!({"id": i, "name": if i == 20 { "Nets at Knicks".into() } else { format!("Game {i}") }, "score": i, "logo": "https://a.example/b.png"})).collect();
        let got = slim(&json!({"events": games}), &telling("score of the Knicks"));
        assert_eq!(got, json!({"events": [{"name": "Nets at Knicks", "score": 20}]}));
        let text: String = (0..900).map(|i| if i == 700 { "The Louvre closes at 18:00 on Friday\n".to_string() } else { format!("line {i} about nothing much\n") }).collect();
        let some = about(&text, &telling("when does the Louvre close"), TELLS);
        assert!(some.contains("closes at 18:00") && some.chars().count() <= TELLS + 8);
    }
    #[test]
    fn only_the_public_web() {
        for bad in ["http://example.com/", "https://localhost/", "https://127.0.0.1/", "file:///c:/x", "https://user@example.com/", "https://router/", "https://[::1]/", "https://example.com:8080/"] { assert!(host(bad).is_err(), "{bad}") }
        assert_eq!(host("https://Api.Example.com/x?y").unwrap(), "api.example.com");
        for ip in ["10.0.0.1", "192.168.1.1", "172.16.4.4", "127.0.0.1", "169.254.169.254", "100.64.0.1", "0.0.0.0", "::1", "fe80::1", "fd00::1", "::ffff:10.0.0.1"] { assert!(!open_to_all(ip.parse().unwrap()), "{ip}") }
        for ip in ["93.184.216.34", "2606:2800:220:1::1"] { assert!(open_to_all(ip.parse().unwrap()), "{ip}") }
    }
    /// `cargo test -p dive-memory real_facts -- --ignored --nocapture`: goes to the real services.
    #[test]
    #[ignore = "asks the web"]
    fn real_facts() {
        for place in ["Porto", "Springfield, Illinois", ""] {
            let t = Instant::now();
            let w = weather(place, None).unwrap();
            println!("{:.2} s {}: {} | {} | {}\n{}", t.elapsed().as_secs_f64(), if place.is_empty() { "home" } else { &w.place }, w.says(When::Now), w.says(When::Day(1)), w.says(When::Week), if place.is_empty() { String::new() } else { w.told() });
        }
        for (q, url) in [("bitcoin price", "https://api.coinbase.com/v2/prices/BTC-USD/spot"), ("euro to dollar", "https://api.frankfurter.dev/v1/latest?base=EUR&symbols=USD"), ("Ada Lovelace", "https://en.wikipedia.org/api/rest_v1/page/summary/Ada_Lovelace"), ("world news", "https://feeds.bbci.co.uk/news/world/rss.xml"), ("Louvre opening hours", "https://www.louvre.fr/en/visit/hours-admission"), ("Knicks last game score", "https://www.espn.com/nba/team/_/name/ny/new-york-knicks"), ("Knicks last game score", "https://site.api.espn.com/apis/site/v2/sports/basketball/nba/teams/ny/schedule")] {
            let t = Instant::now();
            let got = page(url, q);
            println!("\n{:.2} s {url}\n{}", t.elapsed().as_secs_f64(), match got { Ok(t) => head(&t, 700).to_string(), Err(e) => format!("NOT: {e:?}") });
        }
    }
}
