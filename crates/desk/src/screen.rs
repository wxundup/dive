//! What the model sees: a screenshot of one screen plus the controls in the window in front there.
use crate::apart;
use crate::beside::Beside;
use crate::hands::{Device as _, LOCKED, Real};
use crate::text::{self, one_line, quoted};
use crate::os::beside::minimised;
use crate::os::screen::{Reader, Small, areas, in_front, monitor, stack, with_dive, without_dive};
use crate::win;
use dive_types::{Area, Check, Element, Fault, Picture, Result, WIDTH, failed, now, py};
use parking_lot::Mutex;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

#[cfg(windows)]
pub use crate::os::screen::{Canvas, ROLES, grab_from, small_from};
pub use crate::os::screen::{filled, frame, inside, screen_scale, work_area};
#[cfg(target_os = "macos")]
pub use crate::os::screen::{around, taskbar};
pub use dive_types::View;

/// More than fits on a screen full of table. What the model reads of it is decided in View::listing.
pub const MAX_ELEMENTS: usize = 900;
// --- what Dive itself shows ----------------------------------------------------

/// name: what Dive itself shows. It can be recorded and shared, so Dive has to look past it here.
pub(crate) static OWN: Mutex<Vec<(String, Area)>> = Mutex::new(Vec::new());
/// Where they were a moment ago, and when that was. The screen shows it a little longer, and a picture may have been taken just before.
pub(crate) static WAS: Mutex<Vec<(String, Area, Instant)>> = Mutex::new(Vec::new());
pub(crate) const LAGS: Duration = Duration::from_millis(100);

/// Says where something of Dive's is on the screen now. None: it is gone.
pub fn own(name: &str, area: Option<Area>) {
    let mut all = OWN.lock();
    if let Some(o) = all.iter().find(|o| o.0 == name && Some(o.1) != area) {
        let mut was = WAS.lock();
        was.retain(|w| w.2.elapsed() < LAGS);
        match was.iter_mut().find(|w| w.0 == name) {
            Some(w) => (w.1, w.2) = ((w.1.0.min(o.1.0), w.1.1.min(o.1.1), w.1.2.max(o.1.2), w.1.3.max(o.1.3)), Instant::now()),
            None => was.push((name.into(), o.1, Instant::now())),
        }
    }
    all.retain(|o| o.0 != name);
    if let Some(a) = area { all.push((name.into(), a)) }
}

/// Whether something of Dive's whose name starts with this covers the middle of a place.
pub fn ours(name: &str, (l, t, r, b): (f64, f64, f64, f64)) -> bool {
    let (x, y) = (((l + r) / 2.0) as i32, ((t + b) / 2.0) as i32);
    OWN.lock().iter().any(|(n, a)| n.starts_with(name) && a.0 <= x && x < a.2 && a.1 <= y && y < a.3)
}

/// Where Dive's own window is, asked anew at every look because they move it.
static WINDOW: std::sync::OnceLock<Box<dyn Fn() -> Option<Area> + Send + Sync>> = std::sync::OnceLock::new();
pub fn window(at: impl Fn() -> Option<Area> + Send + Sync + 'static) {
    let _ = WINDOW.set(Box::new(at));
}
/// Everything of Dive's that lies on this part of the screen, as far as it does. ink: with its drawings too, which may reach over the whole screen.
/// A Mac leaves all of it out of the picture by itself.
#[cfg(windows)]
pub(crate) fn covered(mon: Area, ink: bool) -> Vec<Area> {
    let was: Vec<Area> = WAS.lock().iter().filter(|w| w.2.elapsed() < LAGS && (ink || !w.0.starts_with("ink"))).map(|w| w.1).collect();
    WINDOW.get().and_then(|at| at()).into_iter().chain(was).chain(OWN.lock().iter().filter(|o| ink || !o.0.starts_with("ink")).map(|o| o.1))
        .map(|a| (a.0.max(mon.0), a.1.max(mon.1), a.2.min(mon.2), a.3.min(mon.3))).filter(|a| a.0 < a.2 && a.1 < a.3).collect()
}
/// Fills a part of a picture from its edges.
pub fn heal(p: &mut Picture, (l, t, r, b): Area) {
    let (w, h) = (p.w as i32, p.h as i32);
    if l <= 0 && r >= w && t <= 0 && b >= h { return p.rgb.fill(128) }
    let read = |p: &Picture, x: i32, y: i32| (0 <= x && x < w && 0 <= y && y < h).then(|| p.at(x as usize, y as usize));
    let sides: Vec<_> = (t..b).map(|y| (read(p, l - 1, y), read(p, r, y))).collect();
    let ends: Vec<_> = (l..r).map(|x| (read(p, x, t - 1), read(p, x, b))).collect();
    let between = |(a, z): (Option<[u8; 3]>, Option<[u8; 3]>), f: f64| match (a, z) {
        (Some(a), Some(z)) => Some([0, 1, 2].map(|i| a[i] as f64 * (1.0 - f) + z[i] as f64 * f)),
        (one, other) => one.or(other).map(|c| c.map(f64::from)),
    };
    for y in t.max(0)..b.min(h) {
        for x in l.max(0)..r.min(w) {
            let across = between(sides[(y - t) as usize], (x - l) as f64 / (r - l) as f64);
            let down = between(ends[(x - l) as usize], (y - t) as f64 / (b - t) as f64);
            let Some(c) = (match (across, down) { (Some(a), Some(d)) => Some([0, 1, 2].map(|i| (a[i] + d[i]) / 2.0)), (a, d) => a.or(d) }) else { continue };
            let to = (y as usize * p.w + x as usize) * 3;
            p.rgb[to..to + 3].copy_from_slice(&c.map(|v| v.round() as u8));
        }
    }
}
/// each: bytes for one pixel. mon: what the picture shows, b: what to cover, both in screen pixels.
pub fn cover(px: &mut [u8], (w, h): (usize, usize), each: usize, mon: Area, b: Area) {
    if b.0 >= mon.2 || b.2 <= mon.0 || b.1 >= mon.3 || b.3 <= mon.1 { return }
    let (kx, ky) = (w as f64 / (mon.2 - mon.0) as f64, h as f64 / (mon.3 - mon.1) as f64);
    // the last row and column count, as they do in Pillow
    let (l, t) = ((((b.0 - mon.0) as f64 * kx) as i64).max(0) as usize, (((b.1 - mon.1) as f64 * ky) as i64).max(0) as usize);
    let (r, b) = ((((b.2 - mon.0) as f64 * kx) as usize + 1).min(w), (((b.3 - mon.1) as f64 * ky) as usize + 1).min(h));
    for y in t..b {
        if l < r { px[(y * w + l) * each..(y * w + r) * each].fill(128) }
    }
}

// --- windows that hold passwords --------------------------------------------------

/// Whether this program shows web pages.
pub fn is_browser(program: &str) -> bool {
    static BROWSER: std::sync::LazyLock<dive_types::Re> = std::sync::LazyLock::new(|| dive_types::Re::new(r"(?i)\b(?:chrome|msedge|edge|firefox|brave|opera|vivaldi|zen|librewolf|waterfox|arc|thorium|chromium|safari|orion|helium|duckduckgo|ego)\b").expect("pattern"));
    BROWSER.is_match(program).unwrap_or(false)
}
/// Whether a window shows passwords: a password manager, or the question of the system for one. No picture of it goes to a model.
/// A browser says in its title what the page is about, and an article on password managers is not one.
pub fn holds_passwords(program: &str, title: &str) -> bool {
    static PAGE: std::sync::LazyLock<dive_types::Re> = std::sync::LazyLock::new(|| dive_types::Re::new(r"(?i)^(?:(?:saved |your |my )?passwords?(?: manager)?|google password manager|(?:[\w.]+ )?(?:web )?vaults?|(?:[^|]+ \| )?bitwarden web vault|(?:all )?items(?=.*1password))\b(?=\s*(?:$|[-–—|:]))").expect("pattern"));
    // these bring messages of macOS, such as "this app is damaged". They are closed to jobs, but there is no password on them
    if cfg!(target_os = "macos") && ["usernotificationcenter", "coreservicesuiagent", "ssmenuagent", "universalaccessauthwarn"].contains(&program) { return false }
    if crate::controls::CLOSED.is_match(program).unwrap_or(true) { return true }
    // on a Mac some pages of the settings are closed to jobs as well. There is no password on them, so they can be seen
    if is_browser(program) || cfg!(target_os = "macos") && program.eq_ignore_ascii_case("system settings") { return PAGE.is_match(title).unwrap_or(true) }
    crate::controls::CLOSED.is_match(title).unwrap_or(true)
}
/// The same for a window that is there.
pub fn guarded(hwnd: isize) -> bool { holds_passwords(&crate::hands::process_name(hwnd), &win::title(hwnd)) }
/// A window that can be seen. solid: it hides what is behind it.
pub struct Seen { pub program: String, pub title: String, pub at: Area, pub solid: bool }
/// What of these windows can be seen on this part of the screen. all: front first, each with whether it is wanted and whether it hides what is behind it.
fn in_sight(mon: Area, all: &[(Area, bool, bool)]) -> Vec<Area> {
    let mut out = vec![];
    for (i, (a, ..)) in all.iter().enumerate().filter(|(_, w)| w.1) {
        let mut parts = vec![(a.0.max(mon.0), a.1.max(mon.1), a.2.min(mon.2), a.3.min(mon.3))];
        for (o, ..) in all[..i].iter().filter(|w| w.2) {
            parts = parts.into_iter().flat_map(|p| {
                let c = (p.0.max(o.0), p.1.max(o.1), p.2.min(o.2), p.3.min(o.3));
                if c.0 >= c.2 || c.1 >= c.3 { return vec![p] }
                vec![(p.0, p.1, p.2, c.1), (p.0, c.3, p.2, p.3), (p.0, c.1, c.0, c.3), (c.2, c.1, p.2, c.3)]
            }).filter(|p| p.0 < p.2 && p.1 < p.3).collect();
        }
        out.extend(parts.into_iter().filter(|p| p.0 < p.2 && p.1 < p.3));
    }
    out
}
/// Makes the windows with passwords in a picture of this part of the screen gray.
fn veil(p: &mut Picture, mon: Area) {
    let all: Vec<_> = stack(mon).into_iter().map(|w| (w.at, holds_passwords(&w.program, &w.title), w.solid)).collect();
    let size = (p.w, p.h);
    for a in in_sight(mon, &all) { cover(&mut p.rgb, size, 3, mon, a) }
}

// --- the screens -----------------------------------------------------------------

/// The main one comes first, the others from left to right.
pub fn ordered(mut all: Vec<Area>) -> Vec<Area> {
    all.sort_by_key(|r| ((r.0, r.1) != (0, 0), r.0, r.1));
    all
}
/// All screens as (left, top, right, bottom). The main one comes first, the others from left to right.
pub fn screens() -> Vec<Area> {
    let mut out = areas();
    if out.is_empty() { out.push((0, 0, 1920, 1080)) } // nobody is signed in at a screen
    ordered(out)
}
/// The screen this place is on.
pub fn at(x: i32, y: i32) -> Area {
    let all = screens();
    all.iter().copied().find(|s| s.0 <= x && x < s.2 && s.1 <= y && y < s.3).unwrap_or(all[0])
}
/// The number of the screen a window is on, counting from 1.
pub fn screen_of(hwnd: isize) -> usize {
    monitor(hwnd).and_then(|m| screens().iter().position(|r| *r == m)).map_or(1, |i| i + 1)
}
/// Empty with one screen. Without sizes: a model that reads "2560x1440" here takes places in its smaller picture for places on that.
pub fn describe_screens() -> String {
    describe(&screens())
}
pub fn describe(all: &[Area]) -> String {
    if all.len() < 2 { return String::new() }
    let side = |i: usize, r: &Area| match i {
        0 => "main",
        _ if r.2 <= 0 => "left of main",
        _ if r.0 >= all[0].2 => "right of main",
        _ if r.3 <= 0 => "above main",
        _ => "below main",
    };
    let rows: Vec<_> = all.iter().enumerate().map(|(i, r)| format!("{} ({})", i + 1, side(i, r))).collect();
    format!("Screens: {}", rows.join(", "))
}

// --- windows -------------------------------------------------------------------------

pub fn front() -> isize {
    if apart::here() { return apart::front() }
    in_front()
}
// --- controls -------------------------------------------------------------------------

/// One thread that asks apps about their controls. An app that hangs holds up this thread and nobody else. It sleeps while there is nothing to ask.
type Job = Box<dyn FnOnce(&Reader) + Send>;
struct Worker {
    jobs: Sender<Job>,
    waiting: Arc<AtomicUsize>,
}
impl Worker {
    fn new(name: &str) -> Self {
        let (jobs, todo) = channel::<Job>();
        let waiting = Arc::new(AtomicUsize::new(0));
        let left = waiting.clone();
        let _ = std::thread::Builder::new().name(name.into()).spawn(move || {
            Reader::thread();
            let mut uia = Reader::new().ok();
            for job in todo {
                if uia.is_none() { uia = Reader::new().ok() } // still nothing: the job is dropped, so whoever asked hears at once that there is no answer
                // a fault in one answer must not end the thread for all later ones
                if let Some(u) = &uia { let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| job(u))); }
                left.fetch_sub(1, Ordering::SeqCst);
            }
        });
        Self { jobs, waiting }
    }
    fn ask<T: Send + 'static>(&self, f: impl FnOnce(&Reader) -> T + Send + 'static) -> Receiver<T> {
        let (tx, rx) = channel();
        self.waiting.fetch_add(1, Ordering::SeqCst);
        let _ = self.jobs.send(Box::new(move |u| { let _ = tx.send(f(u)); }));
        rx
    }
    /// Something waits in line already, behind an app that does not answer.
    fn busy(&self) -> bool {
        self.waiting.load(Ordering::SeqCst) > 1
    }
}

/// What an app tells about one control, asked only where it matters.
pub(crate) trait Told {
    fn value(&self) -> String;
    /// On or off, for what can be switched.
    fn pressed(&self) -> Option<bool>;
    fn selected(&self) -> bool;
    fn focused(&self) -> bool;
    fn enabled(&self) -> bool;
    /// A field for a password.
    fn secret(&self) -> bool;
}
/// What a picture would show about a control: its text, on or off, chosen, focused.
pub(crate) fn state(e: &impl Told, role: &str) -> String {
    let mut out: Vec<String> = vec![];
    if matches!(role, "edit" | "combobox" | "slider" | "number") && !e.secret() {
        let value = one_line(&e.value());
        let more = value.chars().count().saturating_sub(80); // or its start is taken for a text that was cut off
        out.push(format!("value={}{}", quoted(py::head(&value, 80)), if more > 0 { format!(" and {more} more characters") } else { String::new() }));
    }
    if role == "checkbox" && let Some(on) = e.pressed() { out.push(if on { "on" } else { "off" }.into()) }
    if role == "button" && e.pressed() == Some(true) { out.push("on".into()) } // pressed in, such as Bold or Mute
    if matches!(role, "radio" | "tab" | "item" | "treeitem") && e.selected() { out.push("selected".into()) }
    if role != "document" && e.focused() { out.push("focused".into()) }
    if role != "text" && !e.enabled() { out.push("disabled".into()) }
    out.join(" ")
}

/// The controls of a window as they are read, one after the other in its own order.
pub(crate) struct Listed {
    on: Area,
    most: usize,
    out: Vec<Element>,
    /// where a dialog begins in the list, how deep it lies, and whether it keeps them from everything behind it
    dialog: Option<(usize, usize, bool)>,
    over: Option<(std::ops::Range<usize>, bool)>,
}
impl Listed {
    /// on: the part of the screen that counts. most: characters of a text.
    pub fn new(on: Area, most: usize) -> Self { Self { on, most, out: Vec::with_capacity(200), dialog: None, over: None } }
    /// The next part lies this deep: what is not deeper than a dialog comes after it.
    pub fn rises(&mut self, deep: usize) {
        if let Some((from, _, modal)) = self.dialog.filter(|d| deep <= d.1) { (self.dialog, self.over) = (None, Some((from..self.out.len(), modal))) }
    }
    /// Whether something at this place can be seen there.
    pub fn seen(&self, r: Area) -> bool {
        let ((cx, cy), on) = (((r.0 + r.2) as f64 / 2.0, (r.1 + r.3) as f64 / 2.0), self.on);
        r.2 - r.0 >= 3 && r.3 - r.1 >= 3 && on.0 as f64 <= cx && cx < on.2 as f64 && on.1 as f64 <= cy && cy < on.3 as f64
    }
    /// What comes now is a dialog. The last one lies on top.
    pub fn dialog(&mut self, deep: usize, modal: bool) { self.dialog = Some((self.out.len(), deep, modal)) }
    /// False: the list is full.
    pub fn add(&mut self, role: &str, name: &str, at: Area, state: impl FnOnce() -> String) -> bool {
        let full = one_line(name);
        let name = py::head(&full, if matches!(role, "text" | "item" | "treeitem" | "cell" | "column") { self.most } else if self.most > 240 { 400 } else { 80 });
        if !name.is_empty() || matches!(role, "edit" | "number" | "dialog") { self.out.push(Element::new(role, name, at, &state())) }
        self.out.len() < MAX_ELEMENTS
    }
    /// Whether a page is in it. Asked before done(), which leaves nothing but the dialog when one covers the page.
    pub fn page(&self) -> bool { self.out.iter().any(|e| e.role == "document") }
    /// The whole list: what lies on top comes first. behind: other windows lie over this one. name_at: what the system says is at a point.
    pub fn done(self, behind: bool, name_at: &dyn Fn(i32, i32) -> Option<String>) -> Vec<Element> {
        let Self { mut out, dialog, mut over, .. } = self;
        if let Some((from, _, modal)) = dialog { over = Some((from..out.len(), modal)) }
        if let Some((part, modal)) = over.filter(|(part, _)| part.len() > 1) {
            if modal || !behind && hides(&out, &part, name_at) { out = out.drain(part).collect() } else { out[..part.end].rotate_right(part.len()) }
        }
        out
    }
}
/// A browser only starts to describe its page when it is asked for the first time, and until then shows its own buttons alone.
/// draws: this is the window of a browser, or of an app that is built from one. once: reads it, and tells whether there is a page.
pub(crate) fn patient(hwnd: isize, draws: bool, once: &dyn Fn() -> (Vec<Element>, bool)) -> Vec<Element> {
    // windows of this kind that seem to have no page, how often that was so, and until when nobody waits for one: on a busy PC a page only comes late
    static BARE: Mutex<Vec<(isize, i32, f64)>> = Mutex::new(Vec::new());
    let (mut found, mut page) = once();
    if !page && draws && !BARE.lock().iter().any(|b| b.0 == hwnd && now() < b.2) {
        let begun = Instant::now();
        while begun.elapsed().as_secs_f64() < 1.3 {
            std::thread::sleep(Duration::from_millis(70));
            (found, page) = once();
            if page { return found }
        }
        let mut bare = BARE.lock();
        let often = bare.iter().position(|b| b.0 == hwnd).map_or(0, |i| bare.remove(i).1 + 1);
        bare.push((hwnd, often, if often == 0 { 0.0 } else { now() + 4f64.powi(often.min(8)) }));
        if bare.len() > 100 { bare.remove(0); }
    }
    found
}
/// Whether what lies behind a dialog cannot be reached. A browser does not say so: a box to confirm something and the window for a new mail look the same to the system.
/// So it asks what is under the mouse at three controls of the page.
fn hides(all: &[Element], part: &std::ops::Range<usize>, name_at: &dyn Fn(i32, i32) -> Option<String>) -> bool {
    let top = &all[part.start];
    let inside = |e: &Element, b: &Element| { let (x, y) = e.center(); b.l as f64 <= x && x <= b.r as f64 && b.t as f64 <= y && y <= b.b as f64 };
    let page = all.iter().find(|e| e.role == "document" && inside(top, e));
    let behind: Vec<&Element> = all.iter().enumerate().filter(|(i, e)| !part.contains(i) && matches!(e.role.as_str(), "button" | "link" | "checkbox" | "edit" | "combobox" | "tab") && !e.name.is_empty() && !inside(e, top) && page.is_none_or(|p| inside(e, p))).map(|x| x.1).collect();
    if behind.is_empty() { return false }
    [0, behind.len() / 2, behind.len() - 1].iter().all(|i| {
        let (e, (x, y)) = (behind[*i], behind[*i].center());
        name_at(x as i32, y as i32).is_some_and(|there| { let there = one_line(&there); there.is_empty() || !e.name.contains(&there) && !there.contains(&e.name) })
    })
}
/// Which of these they mean: the same words, or the only one that begins with them or has them.
pub fn choice(value: &str, names: &[&str]) -> Option<usize> {
    let bare = |s: &str| s.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ");
    let (want, all) = (bare(value), names.iter().map(|n| bare(n)).collect::<Vec<_>>());
    if want.is_empty() { return names.iter().position(|n| n.trim() == value.trim()) }
    let only = |fits: &dyn Fn(&String) -> bool| { let mut hits = all.iter().enumerate().filter(|(_, n)| fits(n)); match (hits.next(), hits.next()) { (Some(h), None) => Some(h.0), _ => None } };
    all.iter().position(|n| *n == want).or_else(|| only(&|n| n.starts_with(&want))).or_else(|| only(&|n| format!(" {n} ").contains(&format!(" {want} "))))
}
/// The number they mean by "40" or "50%", if this control goes that far.
pub fn wanted(value: &str, low: f64, high: f64) -> Result<f64> {
    let number = |s: &str| text::float(s).ok_or_else(|| Fault::Failed("this control does not take a value directly".into()));
    let want = match value.strip_suffix('%') { Some(v) => low + (high - low) * number(v)? / 100.0, None => number(value)? };
    if low <= want && want <= high { Ok(want) } else { failed(format!("it goes from {} to {}", text::g(low), text::g(high))) }
}
/// Whether the control really went there.
pub fn taken(want: f64, now: f64, low: f64, high: f64, step: f64) -> Result<String> {
    if (now - want).abs() > ((high - low) / 50.0).max(step) {
        return failed(format!("it ignored the value and is at {}, from {} to {}. Drag it, or click it and use the arrow keys", text::g(now), text::g(low), text::g(high)));
    }
    Ok(text::g(now))
}

/// Two threads, so that the controls and the selected words of a window come side by side.
pub struct Eyes {
    controls: Worker,
    points: Worker,
    /// windows, and how often in a row they did not answer. 0: read before
    met: Mutex<Vec<(isize, u32)>>,
    /// the last look: window, its controls, a coarse copy of the picture, and how often in a row only the picture had changed
    last: Mutex<(isize, u64, Vec<u8>, u32)>,
    /// the window these eyes belong to. None: they see what is on the screen
    beside: Option<Arc<Beside>>,
    /// texts come whole
    whole: std::sync::atomic::AtomicBool,
}
impl Default for Eyes {
    fn default() -> Self { Self::new() }
}
impl Eyes {
    pub fn new() -> Self {
        Self { controls: Worker::new("controls"), points: Worker::new("points"), met: Mutex::new(vec![]), last: Mutex::default(), beside: None, whole: false.into() }
    }
    /// The eyes of a pair that works in one window (see beside.rs).
    pub(crate) fn beside(b: Arc<Beside>) -> Self { Self { beside: Some(b), ..Self::new() } }
    /// The window these eyes belong to, while others lie over it.
    fn behind(&self) -> Option<&Beside> { self.beside.as_deref().filter(|b| b.behind()) }
    /// The window that is in front for these eyes.
    fn front(&self) -> isize { self.beside.as_ref().map_or_else(front, |b| b.front()) }
    /// Where to look for a control, and how long: a covered window has to be searched for it.
    fn places(&self, wait: u64) -> (Vec<isize>, Duration) {
        self.behind().map_or((vec![], Duration::from_millis(wait)), |b| (b.layers(), Duration::from_millis(wait.max(1200))))
    }
    /// The controls of a window as far as they are in this area. None when it took longer than that many seconds.
    pub fn read(&self, hwnd: isize, on: Area, wait: f64) -> Option<Vec<Element>> {
        self.controls.ask(move |u| u.controls(hwnd, on, false, 240)).recv_timeout(Duration::from_secs_f64(wait)).ok()
    }
    /// Live name of whatever is under a point now, menus and popups included. None if unreadable.
    pub fn name_at(&self, x: i32, y: i32) -> Option<String> {
        let (of, wait) = self.places(250);
        self.points.ask(move |u| u.name_at(x, y, &of)).recv_timeout(wait).ok()?.ok()
    }
    /// Puts a slider or number at a value without the mouse. Returns what it is now. An error if it cannot.
    pub fn set_value(&self, x: i32, y: i32, value: &str) -> Result<String> {
        if !apart::here() && Real.locked() { return failed(LOCKED) }
        if let Some(b) = &self.beside { b.steps()? }
        let ((of, _), value) = (self.places(0), value.to_string());
        let mut answer = self.ask_app(move |u| u.put_value(x, y, &value, &of));
        answer(4.0).unwrap_or_else(|| failed("this control did not answer"))
    }
    pub fn text_in(&self, at: Option<(i32, i32)>) -> Option<String> {
        let (of, wait) = self.places(400);
        self.points.ask(move |u| u.text_in(at, &of)).recv_timeout(wait).ok()?.ok()
    }
    pub fn takes_text(&self, x: i32, y: i32) -> bool {
        let (of, wait) = self.places(400);
        self.points.ask(move |u| u.takes_text(x, y, &of)).recv_timeout(wait).is_ok_and(|r| r.unwrap_or(false))
    }
    pub fn written(&self) -> Option<String> {
        if guarded(self.front()) { return None }
        let (of, wait) = self.places(600);
        self.points.ask(move |u| u.written(&of)).recv_timeout(wait).ok()?.ok()
    }
    pub fn cursor_at(&self, x: i32, y: i32) -> Option<bool> {
        let (of, wait) = self.places(400);
        self.points.ask(move |u| u.cursor_at(x, y, &of)).recv_timeout(wait).ok()?.ok()
    }
    /// Has an app do something to a control. Hands out what waits for the answer that many seconds.
    fn ask_app<T: Send + 'static>(&self, f: impl FnOnce(&Reader) -> T + Send + 'static) -> impl FnMut(f64) -> Option<T> {
        let mut first = None;
        let ask = || { let r = self.points.ask(f); first = r.recv_timeout(Duration::from_millis(800)).ok(); r };
        let answer = match &self.beside { Some(b) if b.on() => b.borrow(ask), _ => ask() };
        move |wait| first.take().or_else(|| answer.recv_timeout(Duration::from_secs_f64(wait)).ok())
    }
    /// Presses a control without the mouse.
    pub(crate) fn press(&self, x: i32, y: i32) -> Result {
        let of = self.beside.as_ref().map(|b| b.layers()).unwrap_or_default();
        self.ask_app(move |u| u.press(x, y, &of))(3.0).and_then(|r| r.ok()).ok_or_else(|| Fault::Failed("this part of the app takes clicks only from the real mouse, which they are using now. Try the keyboard, or say what is left to do".into()))
    }
    /// Adds words to the field that has the keyboard, without the keyboard.
    pub(crate) fn fill(&self, words: &str) -> Result {
        let (of, words) = (self.beside.as_ref().map(|b| b.layers()).unwrap_or_default(), words.to_string());
        self.ask_app(move |u| u.fill(&words, &of))(3.0).and_then(|r| r.ok()).ok_or_else(|| Fault::Failed("this app takes letters only from the real keyboard, which they are using now. Say what is left to do".into()))
    }
    /// The screen with the active window, or another one with the window in front there. windows: (hwnd, title), front first.
    pub fn look(&self, wait: f64, screen: Option<usize>, windows: &[(isize, String)]) -> View {
        let (active, all) = (self.front(), screens());
        let behind = self.behind();
        let mine = screen_of(active);
        let screen = screen.filter(|s| (1..=all.len()).contains(s)).unwrap_or(mine).min(all.len());
        let mon = all[screen - 1];
        let hwnd = if screen == mine { active } else {
            windows.iter().map(|w| w.0).find(|w| !minimised(*w) && screen_of(*w) == screen).unwrap_or(0)
        };
        let covered = behind.filter(|_| hwnd == active && hwnd != 0);
        let most = if self.whole.load(std::sync::atomic::Ordering::Relaxed) { 4000 } else { 240 };
        let over = covered.is_some();
        if let Some(b) = covered { b.keep_awake() }
        let (started, clock) = (now(), Instant::now());
        // a busy app or a large page takes a second or more. A look without controls costs far more than that, so only an app that never answers gets less time
        let failed = self.met.lock().iter().find(|m| m.0 == hwnd).map(|m| m.1);
        let wait = match failed { _ if hwnd == 0 => wait, Some(0) => wait.max(3.0), None | Some(1..=2) => wait.max(1.6), _ => wait };
        while hwnd != 0 && self.controls.busy() && clock.elapsed().as_secs_f64() < wait { std::thread::sleep(Duration::from_millis(5)) }
        // no third in line behind an app that does not answer: this look goes without controls
        let controls = (hwnd != 0 && !self.controls.busy()).then(|| self.controls.ask(move |u| u.controls(hwnd, mon, over, most)));
        let chosen = (hwnd != 0 && hwnd == active && !over && !self.points.busy()).then(|| self.points.ask(|u| u.selected().unwrap_or_default()));
        let shot = covered.map_or_else(|| grab(mon), |b| b.picture(mon));
        let scale = (WIDTH as f64 / shot.w as f64).min(1568.0 / shot.h as f64).min(1.0);
        let left = || Duration::from_secs_f64((wait - clock.elapsed().as_secs_f64()).max(0.01));
        let mut elements = controls.and_then(|c| c.recv_timeout(left()).ok()).unwrap_or_default();
        if !elements.is_empty() { // a browser tells of a menu or a dialog a moment after it can be seen
            let coarse: Vec<u8> = (0..160 * 90).map(|i| { let [r, g, b] = shot.at((i % 160) * shot.w / 160, (i / 160) * shot.h / 90); gray(&[b, g, r, 0]) }).collect();
            let of = |all: &[Element]| { use std::hash::{Hash, Hasher}; let mut s = std::hash::DefaultHasher::new(); for e in all { (&e.role, &e.name, &e.state, e.l, e.t).hash(&mut s) } s.finish() };
            let before = std::mem::take(&mut *self.last.lock());
            let mut now = of(&elements);
            let late = before.0 == hwnd && before.1 == now && before.3 < 3 && changed(&coarse, &before.2); // a film changes all the time and brings no controls
            for _ in 0..if late { 3 } else { 0 } {
                std::thread::sleep(Duration::from_millis(80));
                let again = self.controls.ask(move |u| u.controls(hwnd, mon, over, most)).recv_timeout(Duration::from_secs_f64(wait)).unwrap_or_default();
                if again.is_empty() || of(&again) == now { continue }
                (now, elements) = (of(&again), again);
                break;
            }
            *self.last.lock() = (hwnd, now, coarse, if before.0 != hwnd || now != before.1 { 0 } else if late { before.3 + 1 } else { before.3 });
        }
        {
            let mut met = self.met.lock();
            let failed = met.iter().position(|m| m.0 == hwnd).map_or(0, |i| met.remove(i).1);
            if hwnd != 0 { met.push((hwnd, if elements.is_empty() { failed + 1 } else { 0 })) }
            if met.len() > 200 { met.remove(0); }
        }
        let mut selected = chosen.and_then(|c| c.recv_timeout(left()).ok()).map(|s| one_line(&s)).unwrap_or_default();
        if hwnd != 0 && guarded(hwnd) { // what can be pressed stays, what can be read goes
            selected.clear();
            elements.retain(|e| !matches!(e.role.as_str(), "text" | "document" | "cell"));
            for e in &mut elements { if matches!(e.role.as_str(), "edit" | "combobox") { e.state.clear() } }
        }
        View {
            jpeg: String::new(),
            size: (py::round(shot.w as f64 * scale) as usize, py::round(shot.h as f64 * scale) as usize),
            origin: (mon.0, mon.1), scale, title: if hwnd != 0 { win::title(hwnd) } else { String::new() }, browser: is_browser(&crate::hands::process_name(hwnd)), hwnd: active, elements,
            shot: Some(Arc::new(shot)), at: started, screen, mouse: Some(self.beside.as_ref().filter(|b| b.on()).map_or_else(win::cursor, |b| b.posted.at())), selected,
        }
    }
    /// Wait until the screen stops changing, so the next look is not mid-animation.
    pub fn settle(&self, check: Check, longest: f64) -> Result {
        let mut small = Small::new();
        settle_with(&mut || self.small(&mut small), check, longest)
    }
    /// A wait that ends early: once something has changed and the screen has then been still for a moment.
    pub fn wait_ready(&self, check: Check, longest: f64) -> Result {
        let mut small = Small::new();
        ready_with(&mut || self.small(&mut small), check, longest)
    }
    /// A tiny copy of the screen the window in front is on.
    fn small(&self, from: &mut Small) -> Vec<u8> {
        let mon = monitor(self.front()).unwrap_or_else(|| screens()[0]);
        match self.behind() { Some(b) => small(&b.picture(mon), 160, 90), None => from.take(mon) }
    }
}
/// Whether enough differs between two tiny copies of the screen to call it a change. A blinking cursor or a clock is not.
pub fn changed(a: &[u8], b: &[u8]) -> bool {
    a.iter().zip(b).filter(|(a, b)| a.abs_diff(**b) >= 12).count() >= 40
}
pub fn settle_with(look: &mut dyn FnMut() -> Vec<u8>, check: Check, longest: f64) -> Result {
    let (begun, mut last, mut still) = (Instant::now(), None::<Vec<u8>>, 0);
    while begun.elapsed().as_secs_f64() < longest {
        check()?;
        let now = look();
        if let Some(last) = &last {
            still = if changed(&now, last) { 0 } else { still + 1 };
            if still >= 2 && begun.elapsed().as_secs_f64() > 0.08 { return Ok(()) }
        }
        last = Some(now);
        std::thread::sleep(Duration::from_millis(15));
    }
    Ok(())
}
pub fn ready_with(look: &mut dyn FnMut() -> Vec<u8>, check: Check, longest: f64) -> Result {
    let begun = Instant::now();
    let (mut last, mut changed_at, mut seen) = (None::<Vec<u8>>, begun, false);
    while begun.elapsed().as_secs_f64() < longest {
        check()?;
        let now = look();
        if last.as_ref().is_some_and(|l| changed(&now, l)) { (seen, changed_at) = (true, Instant::now()) }
        if seen && changed_at.elapsed().as_secs_f64() > 0.15 { return Ok(()) }
        last = Some(now);
        std::thread::sleep(Duration::from_millis(20));
    }
    Ok(())
}

impl dive_types::Eyes for Eyes {
    fn look(&self, wait: f64, screen: Option<usize>, windows: &[(isize, String)]) -> View { self.look(wait, screen, windows) }
    fn whole(&self, on: bool) { self.whole.store(on, std::sync::atomic::Ordering::Relaxed) }
    fn settle(&self, check: Check, longest: f64) -> Result { self.settle(check, longest) }
    fn wait_ready(&self, check: Check, longest: f64) -> Result { self.wait_ready(check, longest) }
    /// Empty when unreadable. The method of the same name on this type tells that apart from a control without a name.
    fn name_at(&self, x: i32, y: i32) -> Option<String> { self.name_at(x, y) }
    fn set_value(&self, x: i32, y: i32, value: &str) -> Result<String> { self.set_value(x, y, value) }
    fn text_in(&self, at: Option<(i32, i32)>) -> Option<String> { self.text_in(at) }
    fn takes_text(&self, x: i32, y: i32) -> bool { self.takes_text(x, y) }
    fn written(&self) -> Option<String> { self.written() }
    fn cursor_at(&self, x: i32, y: i32) -> Option<bool> { self.cursor_at(x, y) }
    fn grab(&self, area: Area) -> Picture { self.behind().map_or_else(|| grab(area), |b| b.picture(area)) }
    fn screens(&self) -> Vec<Area> { screens() }
    fn screen_of(&self, hwnd: isize) -> usize { screen_of(hwnd) }
    fn front(&self) -> isize { self.front() }
    fn title(&self, hwnd: isize) -> String { win::title(hwnd) }
    fn frame(&self, hwnd: isize) -> Option<Area> { frame(hwnd) }
    fn process(&self, hwnd: isize) -> String { crate::hands::process_name(hwnd) }
    fn is_elevated(&self, hwnd: isize) -> bool { crate::hands::is_elevated(hwnd) }
    fn dpi(&self, hwnd: isize) -> f64 { screen_scale(hwnd) }
}

// --- pictures ------------------------------------------------------------------------------

/// How bright a pixel is, from blue, green and red.
pub fn gray(p: &[u8; 4]) -> u8 {
    ((p[2] as u32 * 19595 + p[1] as u32 * 38470 + p[0] as u32 * 7471 + 0x8000) >> 16) as u8
}

/// A part of the screen, without Dive in it.
pub fn grab(mon: Area) -> Picture {
    if apart::here() { return apart::grab(mon) }
    let mut p = without_dive(mon);
    veil(&mut p, mon);
    p
}
/// A part of the screen as they see it, with all that Dive shows there.
pub fn raw(mon: Area) -> Picture {
    if apart::here() { return apart::grab(mon) }
    with_dive(mon)
}
/// A tiny gray copy, for telling whether anything changed.
pub fn small(p: &Picture, w: usize, t: usize) -> Vec<u8> {
    (0..w * t).map(|i| {
        let [r, g, b] = p.at((i % w) * p.w / w, (i / w) * p.h / t);
        gray(&[b, g, r, 0])
    }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_with_passwords() {
        for (program, title) in [("1password", "All Items"), ("KeePassXC", "x.kdbx"), ("bitwarden", ""), if cfg!(windows) { ("explorer", "Windows Security") } else { ("securityagent", "") }, ("notepad", "passwords.txt - Notepad"), ("chrome", "Passwords - Google Chrome"),
            ("chrome", "Google Password Manager - Google Chrome"), ("msedge", "Vaults | Bitwarden Web Vault"), ("safari", "Send | Bitwarden Web Vault"), ("firefox", "Vault | 1Password — Mozilla Firefox")] {
            assert!(holds_passwords(program, title), "{program} {title}");
        }
        for (program, title) in [("chrome", "How to choose a password manager - Google Chrome"), ("msedge", "Bitwarden raises prices | News - Microsoft Edge"), ("firefox", "Keeper of the Lost Cities — Mozilla Firefox"), ("notepad", "shopping.txt - Notepad"), ("", "")] {
            assert!(!holds_passwords(program, title), "{program} {title}");
        }
    }
    #[test]
    fn only_what_shows_of_a_window_is_covered() {
        let mon = (0, 0, 100, 100);
        let area = |all: &[Area]| all.iter().map(|a| (a.2 - a.0) * (a.3 - a.1)).sum::<i32>();
        let vault = ((20, 20, 60, 60), true, false);
        assert_eq!(in_sight(mon, &[vault]), [(20, 20, 60, 60)]);
        // another window over its middle, over a corner, over all of it
        assert_eq!(area(&in_sight(mon, &[((30, 30, 50, 50), false, true), vault])), 1200);
        assert_eq!(area(&in_sight(mon, &[((0, 0, 30, 30), false, true), vault])), 1500);
        assert!(in_sight(mon, &[(mon, false, true), vault]).is_empty());
        // a sheet that lets everything through hides nothing, and neither does what lies behind
        assert_eq!(area(&in_sight(mon, &[(mon, false, false), vault, (mon, false, true)])), 1600);
        // half of it is on another screen
        assert_eq!(in_sight(mon, &[((-20, 0, 20, 10), true, true)]), [(0, 0, 20, 10)]);
    }
}
