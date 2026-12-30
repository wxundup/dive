//! What a combo means on a Mac. Models and rules write keys the way Windows has them, so "ctrl+c" is what copies: here that is cmd+c.
//! The names that only a Mac has mean exactly that key: `control+c` is really control.
use crate::hands::parse_keys;
use dive_mac::keys as codes;
use dive_types::here::{FN, RIGHT_COMMAND};
use parking_lot::Mutex;
use std::ffi::c_void;
use std::sync::LazyLock;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};

pub const SHIFT: u16 = 0x10;
pub const COMMAND: u16 = 0x5B;
pub const CONTROL: u16 = 0xA2;
pub const OPTION: u16 = 0xA4;
/// The Windows key. No key of a Mac, so it has a number of its own until it is known what it stands for.
pub const WIN: u16 = 0x15B;
/// Keys that are held together with others, as they are written and as they are pressed.
const HELD: [u16; 12] = [0x10, 0x11, 0x12, 0xA0, 0xA1, 0xA2, 0xA3, 0xA4, 0xA5, COMMAND, RIGHT_COMMAND, FN];

/// Names that only a Mac has, and those that mean something else here.
pub fn named(name: &str) -> Option<u16> {
    Some(match name {
        "cmd" | "command" | "⌘" => COMMAND, "control" | "⌃" => CONTROL, "option" | "opt" | "⌥" => OPTION, "fn" | "globe" => FN, "win" | "windows" => WIN,
        "rightcmd" | "rightcommand" => RIGHT_COMMAND, "rightoption" | "rightalt" => 0xA5, "rightcontrol" | "rightctrl" => 0xA3, "rightshift" => 0xA1, "capslock" => 0x14, "forwarddelete" => 0x2E,
        n => match n.strip_prefix('f')?.parse::<u16>().ok()? { n @ 13..=20 => 0x6F + n, _ => return None },
    })
}

/// Where a combo has this meaning.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum In { Any, Browser, Finder, Terminal, Slides, Field }
/// What there is no key for, and what a key would not do everywhere.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Act { Minimise, Fill, Left, Right, Next, Before, Full, Spotlight, Everything, Desktop, Files, Settings, Programs, News, Switches, Copied }
impl Act {
    /// Whether it is for the whole Mac, and not for the window in front.
    pub fn is_whole(self) -> bool { !matches!(self, Act::Minimise | Act::Fill | Act::Left | Act::Right | Act::Next | Act::Before | Act::Full | Act::Copied) }
}
#[derive(Clone, Copy)]
enum Is { Keys(&'static str), Act(Act) }
use Is::Keys;

/// Every combo that is not just cmd in place of ctrl. The first one that fits counts. shift: it means the same together with Shift, which selects on the way.
const TABLE: [(&str, bool, In, Is); 79] = [
    ("alt+f4", false, In::Any, Keys("cmd+q")), ("ctrl+f4", false, In::Any, Keys("cmd+w")), ("ctrl+y", false, In::Any, Keys("cmd+shift+z")),
    // these are on control on a Mac too, and cmd would switch apps, open Spotlight or go to another window
    ("ctrl+tab", true, In::Any, Keys("control+tab")), ("ctrl+pageup", false, In::Any, Keys("control+pageup")), ("ctrl+pagedown", false, In::Any, Keys("control+pagedown")), ("ctrl+space", false, In::Any, Keys("control+space")), ("ctrl+`", false, In::Any, Keys("control+`")),
    ("ctrl+insert", false, In::Any, Keys("cmd+c")), ("shift+insert", false, In::Any, Keys("cmd+v")), ("menu", false, In::Any, Keys("control+enter")), ("shift+f10", false, In::Any, Keys("control+enter")), ("alt+tab", true, In::Any, Keys("cmd+tab")),
    // browsers
    ("alt+left", false, In::Browser, Keys("cmd+[")), ("alt+right", false, In::Browser, Keys("cmd+]")), ("alt+home", false, In::Browser, Keys("cmd+shift+h")), ("alt+d", false, In::Browser, Keys("cmd+l")), ("f5", false, In::Browser, Keys("cmd+r")), ("ctrl+f5", false, In::Browser, Keys("cmd+shift+r")),
    ("ctrl+h", false, In::Browser, Keys("cmd+y")), ("ctrl+j", false, In::Browser, Keys("cmd+option+l")), ("ctrl+u", false, In::Browser, Keys("cmd+option+u")), ("f12", false, In::Browser, Keys("cmd+option+i")), ("ctrl+shift+i", false, In::Browser, Keys("cmd+option+i")), ("ctrl+shift+delete", false, In::Browser, Keys("cmd+shift+backspace")),
    // cmd+h would hide the app: this is where Windows replaces text
    ("ctrl+h", false, In::Any, Keys("cmd+option+f")), ("f5", false, In::Slides, Keys("cmd+shift+enter")), ("shift+f5", false, In::Slides, Keys("cmd+enter")),
    // the Finder
    ("alt+left", false, In::Finder, Keys("cmd+[")), ("alt+right", false, In::Finder, Keys("cmd+]")), ("alt+up", false, In::Finder, Keys("cmd+up")), ("alt+enter", false, In::Finder, Keys("cmd+i")), ("ctrl+l", false, In::Finder, Keys("cmd+shift+g")), ("f2", false, In::Finder, Keys("enter")),
    ("shift+delete", false, In::Finder, Keys("cmd+option+backspace")), ("delete", false, In::Finder, Keys("cmd+backspace")),
    // on a Mac "delete" is the key that takes away what is before the cursor
    ("cmd+delete", true, In::Any, Keys("cmd+backspace")), ("option+delete", false, In::Any, Keys("option+backspace")), ("cmd+option+delete", false, In::Any, Keys("cmd+option+backspace")),
    // in a text
    ("ctrl+left", true, In::Any, Keys("option+left")), ("ctrl+right", true, In::Any, Keys("option+right")), ("ctrl+up", true, In::Any, Keys("option+up")), ("ctrl+down", true, In::Any, Keys("option+down")), ("ctrl+backspace", false, In::Any, Keys("option+backspace")), ("ctrl+delete", false, In::Any, Keys("option+forwarddelete")),
    ("ctrl+home", true, In::Any, Keys("cmd+up")), ("ctrl+end", true, In::Any, Keys("cmd+down")), ("home", false, In::Terminal, Keys("control+a")), ("end", false, In::Terminal, Keys("control+e")),
    // outside of a field cmd+left would go back a page
    ("home", true, In::Field, Keys("cmd+left")), ("end", true, In::Field, Keys("cmd+right")),
    // the whole Mac
    ("f11", false, In::Any, Is::Act(Act::Full)), ("printscreen", false, In::Any, Keys("cmd+shift+3")), ("alt+printscreen", false, In::Any, Keys("cmd+shift+3")), ("win+printscreen", false, In::Any, Keys("cmd+shift+3")), ("win+shift+s", false, In::Any, Keys("cmd+shift+4")), ("ctrl+shift+esc", false, In::Any, Is::Act(Act::Programs)),
    ("win+down", false, In::Any, Is::Act(Act::Minimise)), ("win+up", false, In::Any, Is::Act(Act::Fill)), ("win+left", false, In::Any, Is::Act(Act::Left)), ("win+right", false, In::Any, Is::Act(Act::Right)), ("win+shift+right", false, In::Any, Is::Act(Act::Next)), ("win+shift+left", false, In::Any, Is::Act(Act::Before)),
    ("win", false, In::Any, Is::Act(Act::Spotlight)), ("ctrl+esc", false, In::Any, Is::Act(Act::Spotlight)), ("win+s", false, In::Any, Is::Act(Act::Spotlight)), ("win+q", false, In::Any, Is::Act(Act::Spotlight)), ("win+r", false, In::Any, Is::Act(Act::Spotlight)), ("win+tab", false, In::Any, Is::Act(Act::Everything)),
    ("win+d", false, In::Any, Is::Act(Act::Desktop)), ("win+m", false, In::Any, Is::Act(Act::Desktop)), ("win+l", false, In::Any, Keys("control+cmd+q")), ("win+e", false, In::Any, Is::Act(Act::Files)), ("win+i", false, In::Any, Is::Act(Act::Settings)), ("win+n", false, In::Any, Is::Act(Act::News)), ("win+a", false, In::Any, Is::Act(Act::Switches)),
    ("win+v", false, In::Any, Is::Act(Act::Copied)), ("win+.", false, In::Any, Keys("control+cmd+space")), ("ctrl+win+o", false, In::Any, Keys("cmd+option+f5")),
];
/// What macOS does with a combo, whichever window is in front.
const WHOLE: [&str; 13] = ["cmd+tab", "cmd+shift+tab", "cmd+space", "cmd+shift+3", "cmd+shift+4", "cmd+shift+5", "control+cmd+q", "control+up", "control+down", "control+left", "control+right", "cmd+option+f5", "cmd+option+esc"];

#[derive(Clone, Debug, PartialEq)]
pub enum Meaning { Keys(Vec<u16>), Act(Act) }
struct Row { written: Vec<u16>, shift: bool, at: In, is: Meaning }

fn set(keys: &str) -> Vec<u16> { sorted(parse_keys(keys).expect("a row of the table")) }
fn sorted(mut codes: Vec<u16>) -> Vec<u16> { codes.sort_unstable(); codes.dedup(); codes }

/// What was asked for, as the keys of a Mac. place: whether they are in such an app or field. It is only asked where that makes a difference.
pub fn meaning(codes: &[u16], place: &dyn Fn(In) -> bool) -> Meaning {
    static ROWS: LazyLock<Vec<Row>> = LazyLock::new(|| TABLE.iter().map(|(from, shift, at, is)| Row { written: set(from), shift: *shift, at: *at, is: match is { Keys(k) => Meaning::Keys(parse_keys(k).expect("a row of the table")), Is::Act(a) => Meaning::Act(*a) } }).collect());
    if codes.iter().all(|c| HELD.contains(c)) { return Meaning::Keys(literal(codes)) } // pressed by itself, as games want it
    let asked = sorted(codes.to_vec());
    let fits = |r: &&Row, asked: &[u16]| r.written == asked && (r.at == In::Any || place(r.at));
    if let Some(r) = ROWS.iter().find(|r| fits(r, &asked)) { return r.is.clone() }
    if asked.contains(&SHIFT) {
        let without: Vec<u16> = asked.iter().copied().filter(|c| *c != SHIFT).collect();
        if let Some(Row { is: Meaning::Keys(k), .. }) = ROWS.iter().find(|r| r.shift && fits(r, &without)) { return Meaning::Keys([&[SHIFT], &k[..]].concat()) }
    }
    Meaning::Keys(codes.iter().map(|c| match c { 0x11 | &WIN => COMMAND, 0x12 => OPTION, c => *c }).collect())
}
/// Exactly these keys, for games and for what is held for a while.
pub fn literal(codes: &[u16]) -> Vec<u16> { codes.iter().map(|c| match c { 0x11 => CONTROL, 0x12 => OPTION, &WIN => COMMAND, c => *c }).collect() }
/// Keys that are held while the mouse clicks or drags. To copy what is dragged is option on a Mac.
pub fn held(codes: &[u16], drags: bool) -> Vec<u16> { codes.iter().map(|c| match c { 0x11 => if drags { OPTION } else { COMMAND }, 0x12 => OPTION, &WIN => COMMAND, c => *c }).collect() }
/// Whether macOS itself takes these keys, or they are for something that belongs to no window, such as the volume.
pub fn is_whole(codes: &[u16]) -> bool {
    static ALL: LazyLock<Vec<Vec<u16>>> = LazyLock::new(|| WHOLE.iter().map(|w| set(w)).collect());
    codes.iter().any(|c| matches!(c, 0xAD..=0xB7)) || ALL.contains(&sorted(codes.to_vec()))
}

// --- the keyboard they have set -------------------------------------------------------

/// The signs of an American keyboard, by the number of their key: alone and with Shift.
const SIGNS: [(u16, char, char); 21] = [(0xBA, ';', ':'), (0xBB, '=', '+'), (0xBC, ',', '<'), (0xBD, '-', '_'), (0xBE, '.', '>'), (0xBF, '/', '?'), (0xC0, '`', '~'), (0xDB, '[', '{'), (0xDC, '\\', '|'), (0xDD, ']', '}'), (0xDE, '\'', '"'),
    (0x30, '0', ')'), (0x31, '1', '!'), (0x32, '2', '@'), (0x33, '3', '#'), (0x34, '4', '$'), (0x35, '5', '%'), (0x36, '6', '^'), (0x37, '7', '&'), (0x38, '8', '*'), (0x39, '9', '(')];
/// What stands on a key, as a menu names it.
pub fn sign(number: u16) -> Option<char> { signs(number).map(|s| s.0) }
fn signs(number: u16) -> Option<(char, char)> {
    match number { 0x41..=0x5A => { let c = number as u8 as char; Some((c.to_ascii_lowercase(), c)) } n => SIGNS.iter().find(|s| s.0 == n).map(|s| (s.1, s.2)) }
}
/// The number of the key that has this letter or sign, and whether Shift belongs to it.
pub fn scan(ch: char) -> Option<(u16, bool)> {
    if ch == ' ' { return Some((0x20, false)) }
    if ch.is_ascii_alphabetic() { return Some((ch.to_ascii_uppercase() as u16, ch.is_ascii_uppercase())) }
    SIGNS.iter().find_map(|s| if s.1 == ch { Some((s.0, false)) } else if s.2 == ch { Some((s.0, true)) } else { None })
}

/// Which letter lies on which key: alone, with Shift, and with cmd, where a Greek or a Russian keyboard has Latin ones.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Layout { plain: Vec<(u16, char)>, shift: Vec<(u16, char)>, command: Vec<(u16, char)>, /** accents that wait for the next letter */ waits: Vec<char> }
impl Layout {
    pub const fn none() -> Self { Self { plain: vec![], shift: vec![], command: vec![], waits: vec![] } }
    fn american() -> Self {
        let all = |upper: bool| (0x30..=0xDE).filter_map(|n| Some((codes::code(n)?, signs(n)?))).map(|(c, s)| (c, if upper { s.1 } else { s.0 })).chain([(49, ' ')]).collect::<Vec<_>>();
        Self { plain: all(false), shift: all(true), command: all(false), waits: vec![] }
    }
    fn on(level: &[(u16, char)], ch: char) -> Option<u16> { level.iter().find(|k| k.1 == ch).map(|k| k.0) }
    /// The key for a letter of a text, and whether Shift belongs to it. None: this keyboard makes it in another way.
    pub fn types(&self, ch: char) -> Option<(u16, bool)> { Self::on(&self.plain, ch).map(|c| (c, false)).or_else(|| Self::on(&self.shift, ch).map(|c| (c, true))) }
    /// Whether this sign only comes once another key is pressed after it, as ^ does on a German keyboard.
    pub fn waits(&self, ch: char) -> bool { self.waits.contains(&ch) }
    /// The key to press for one of our numbers, and whether Shift belongs to it. On a French keyboard "a" is where an American one has "q", and cmd+q would quit.
    pub fn place(&self, number: u16, shift: bool, command: bool) -> Option<(u16, bool)> {
        let Some((plain, upper)) = signs(number) else { return codes::code(number).map(|c| (c, shift)) };
        // "?" is Shift and the key beside it on one keyboard and another key on the next
        if shift && !plain.is_ascii_alphanumeric() && let Some(k) = self.types(upper) { return Some(k) }
        if command && let Some(c) = Self::on(&self.command, plain) { return Some((c, shift)) }
        self.types(plain).map(|(c, s)| (c, s || shift)).or_else(|| codes::code(number).map(|c| (c, shift)))
    }
}
#[link(name = "Carbon", kind = "framework")]
unsafe extern "C" {
    static kTISPropertyUnicodeKeyLayoutData: *const c_void;
    fn TISCopyCurrentKeyboardLayoutInputSource() -> *mut c_void;
    fn TISGetInputSourceProperty(source: *mut c_void, what: *const c_void) -> *const objc2_core_foundation::CFData;
    fn LMGetKbdType() -> u8;
    fn UCKeyTranslate(layout: *const u8, code: u16, action: u16, held: u32, kind: u32, how: u32, dead: *mut u32, most: usize, long: *mut usize, out: *mut u16) -> i32;
    fn CFRelease(of: *const c_void);
}
/// Reads it from macOS, which only answers the main thread.
fn read(_: objc2::MainThreadMarker) -> Option<Layout> {
    // SAFETY: the source is ours to release, and what it holds lives as long as it does.
    unsafe {
        let source = TISCopyCurrentKeyboardLayoutInputSource();
        if source.is_null() { return None }
        let data = TISGetInputSourceProperty(source, kTISPropertyUnicodeKeyLayoutData);
        let found = data.as_ref().map(|d| {
            let kind = u32::from(LMGetKbdType());
            let level = |held: u32| (0..=50u16).filter(|c| !matches!(c, 36 | 48)).filter_map(|c| {
                let (mut dead, mut long, mut out) = (0, 0, [0u16; 4]);
                let done = UCKeyTranslate(d.byte_ptr(), c, 3, held, kind, 1, &mut dead, out.len(), &mut long, out.as_mut_ptr());
                let ch = char::decode_utf16(out[..long.min(4)].iter().copied()).next()?.ok()?;
                (done == 0 && !ch.is_control()).then_some((c, ch))
            }).collect::<Vec<_>>();
            let (plain, shift) = (level(0), level(2));
            // pressed as it is, such a key gives nothing yet and only leaves something behind for the next one
            let leaves = |code: u16, held: u32| { let (mut dead, mut long, mut out) = (0, 0, [0u16; 4]); UCKeyTranslate(d.byte_ptr(), code, 0, held, kind, 0, &mut dead, out.len(), &mut long, out.as_mut_ptr()) == 0 && dead != 0 };
            let waits = plain.iter().filter(|k| leaves(k.0, 0)).chain(shift.iter().filter(|k| leaves(k.0, 2))).map(|k| k.1).collect();
            Layout { plain, shift, command: level(1), waits }
        });
        CFRelease(source);
        found.filter(|l| !l.plain.is_empty())
    }
}
/// The keyboard they have set now. It is asked for anew each time, but nobody waits for the answer: that is there the next time.
pub fn layout() -> Layout {
    static NOW: LazyLock<Mutex<Option<Layout>>> = LazyLock::new(|| Mutex::new(None));
    static ASKED: AtomicBool = AtomicBool::new(false);
    if !ASKED.swap(true, SeqCst) { dive_mac::later(|m| { if let Some(l) = read(m) { *NOW.lock() = Some(l) } ASKED.store(false, SeqCst) }) }
    NOW.lock().clone().unwrap_or_else(Layout::american)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn means(keys: &str, at: &[In]) -> Meaning { meaning(&parse_keys(keys).unwrap(), &|p| at.contains(&p)) }
    #[test]
    fn combos_of_windows_do_the_same_on_a_mac() {
        let browser = &[In::Browser, In::Field][..];
        for (asked, at, does) in [
            ("ctrl+c", &[][..], "cmd+c"), ("ctrl+l", browser, "cmd+l"), ("Ctrl+T", browser, "cmd+t"), ("ctrl+z", &[], "cmd+z"), ("ctrl+shift+t", browser, "cmd+shift+t"), ("ctrl+tab", browser, "control+tab"), ("ctrl+shift+tab", browser, "shift+control+tab"),
            ("win+k", &[], "cmd+k"), ("alt+f4", &[], "cmd+q"), ("ctrl+w", &[], "cmd+w"), ("alt+left", browser, "cmd+["), ("alt+right", browser, "cmd+]"), ("alt+left", &[], "option+left"), ("home", browser, "cmd+left"), ("shift+end", browser, "shift+cmd+right"), ("home", &[In::Browser], "home"),
            ("ctrl+left", &[], "option+left"), ("ctrl+shift+right", &[], "shift+option+right"), ("ctrl+backspace", &[], "option+backspace"), ("ctrl+y", &[], "cmd+shift+z"), ("ctrl+shift+home", &[], "shift+cmd+up"), ("ctrl+shift+delete", browser, "cmd+shift+backspace"),
            // written out, a key is that key
            ("control+c", &[], "control+c"), ("cmd+d", &[], "cmd+d"), ("option+left", browser, "option+left"), ("cmd+left", &[], "cmd+left"), ("fn+f5", browser, "fn+f5"), ("cmd+delete", &[In::Finder], "cmd+backspace"),
            // nothing that hides, quits or switches by mistake
            ("ctrl+h", &[], "cmd+option+f"), ("ctrl+h", browser, "cmd+y"), ("ctrl+space", &[], "control+space"), ("ctrl+`", &[], "control+`"),
            ("f5", browser, "cmd+r"), ("f5", &[], "f5"), ("ctrl+r", &[], "cmd+r"), ("ctrl+enter", &[], "cmd+enter"), ("shift+enter", &[], "shift+enter"), ("ctrl+plus", &[], "cmd+plus"), ("ctrl+0", &[], "cmd+0"),
            ("f2", &[In::Finder], "enter"), ("f2", &[], "f2"), ("delete", &[In::Finder], "cmd+backspace"), ("delete", &[], "delete"), ("alt+tab", &[], "cmd+tab"), ("win+l", &[], "control+cmd+q"), ("ctrl+alt+1", &[], "cmd+option+1"), ("ctrl+c", &[In::Terminal], "cmd+c"), ("home", &[In::Terminal, In::Field], "control+a"),
        ] { assert_eq!(means(asked, at), Meaning::Keys(parse_keys(does).unwrap()), "{asked} in {at:?}") }
        for (asked, act) in [("win+down", Act::Minimise), ("shift+win+right", Act::Next), ("win+d", Act::Desktop), ("windows", Act::Spotlight), ("ctrl+shift+esc", Act::Programs), ("win+v", Act::Copied), ("f11", Act::Full)] {
            let codes = parse_keys(asked).unwrap();
            // the Windows key alone opens something, and so it is not one that is only held
            assert_eq!(meaning(&codes, &|_| false), Meaning::Act(act), "{asked}");
        }
        assert_eq!((literal(&parse_keys("ctrl").unwrap()), means("alt", &[])), (vec![CONTROL], Meaning::Keys(vec![OPTION])));
        assert_eq!((held(&[0x11], false), held(&[0x11], true), held(&[CONTROL], false)), (vec![COMMAND], vec![OPTION], vec![CONTROL]));
    }
    #[test]
    fn what_macos_takes_for_itself_is_known() {
        for (keys, is) in [("cmd+tab", true), ("volumeup", true), ("cmd+t", false), ("control+up", true), ("cmd+shift+z", false), ("space", false)] { assert_eq!(is_whole(&parse_keys(keys).unwrap()), is, "{keys}") }
    }
    #[test]
    fn a_key_is_found_on_every_keyboard() {
        let us = Layout::american();
        assert_eq!((us.types('a'), us.types('A'), us.types('?'), us.types('é'), us.types(' ')), (Some((0, false)), Some((0, true)), Some((44, true)), None, Some((49, false))));
        assert_eq!((us.place(0x41, false, true), us.place(0xBF, true, false), us.place(0x25, true, false)), (Some((0, false)), Some((44, true)), Some((123, true))));
        // French: a and q have changed places, and digits need Shift
        let french = Layout { plain: vec![(0, 'q'), (12, 'a'), (18, '&')], shift: vec![(0, 'Q'), (12, 'A'), (18, '1'), (43, '?')], command: vec![(0, 'q'), (12, 'a'), (18, '&')], ..Layout::none() };
        assert_eq!((french.place(0x41, false, true), french.place(0x51, false, true), french.place(0x31, false, true), french.place(0xBF, true, true)), (Some((12, false)), Some((0, false)), Some((18, true)), Some((43, true))));
        // Russian: only with cmd are there Latin letters
        let russian = Layout { plain: vec![(8, 'с')], shift: vec![(8, 'С')], command: vec![(8, 'c')], ..Layout::none() };
        assert_eq!((russian.place(0x43, false, true), russian.types('c')), (Some((8, false)), None));
        for ch in "abcXYZ019;:'\"[]{}/?<>,.-_=+`~!@#$%^&*()| \\".chars() { let (n, shift) = scan(ch).unwrap(); assert_eq!(us.place(n, shift, false), us.types(ch), "{ch}") }
    }
}
