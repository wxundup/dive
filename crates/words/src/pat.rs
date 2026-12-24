//! Python's patterns, matched as Python matches them. The source stays as it is in the Python file; what the two engines
//! read differently is rewritten here once: \w and \s, `$`, and, for the rare text where they would disagree, \b and the dotted and dotless i.
use std::borrow::Cow;
use std::sync::{LazyLock, OnceLock};

use dive_types::Re;
pub use fancy_regex::{Captures, Match};

const WORD: &str = r"\p{L}\p{N}_";
const SPACE: &str = r"\s\x1C-\x1F";

/// A pattern of the Python version, compiled on first use and only once.
pub struct Pat {
    src: String,
    usual: OnceLock<Compiled>,
    exact: OnceLock<Compiled>,
}

struct Compiled {
    re: Re,
    /// The same without its lookarounds: it matches wherever `re` could, and fast. Most text ends here.
    gate: Option<Re>,
}

fn compile(src: &str) -> Re {
    fancy_regex::RegexBuilder::new(src).backtrack_limit(20_000_000).delegate_size_limit(64 << 20).delegate_dfa_size_limit(8 << 20).build().expect("pattern")
}

/// Text on which Rust's \b or (?i) would not agree with Python's: combining marks, joiners, İ and ı.
fn odd(text: &str) -> bool {
    static RUST: LazyLock<Re> = LazyLock::new(|| compile(r"\w"));
    static PYTHON: LazyLock<Re> = LazyLock::new(|| compile(&format!("[{WORD}]")));
    let mut buf = [0; 4];
    !text.is_ascii()
        && text.chars().filter(|c| !c.is_ascii()).any(|c| {
            let s: &str = c.encode_utf8(&mut buf);
            matches!(c, 'İ' | 'ı') || RUST.is_match(s).unwrap_or(false) != PYTHON.is_match(s).unwrap_or(false)
        })
}

fn translate(src: &str, exact: bool) -> String {
    let caseless = exact && (src.starts_with("(?i") || src.starts_with("(?si"));
    let mut out = String::with_capacity(src.len() * 2);
    let (mut chars, mut class) = (src.chars().peekable(), 0);
    while let Some(c) = chars.next() {
        match c {
            '\\' => {
                let Some(e) = chars.next() else { break };
                match (e, class > 0) {
                    ('w', false) => out += &format!("[{WORD}]"),
                    ('w', true) => out += WORD,
                    ('W', _) => out += &format!("[^{WORD}]"),
                    ('s', false) => out += &format!("[{SPACE}]"),
                    ('s', true) => out += SPACE,
                    ('S', _) => out += &format!("[^{SPACE}]"),
                    ('b', false) if exact => out += &format!("(?:(?<=[{WORD}])(?![{WORD}])|(?<![{WORD}])(?=[{WORD}]))"),
                    _ => {
                        out.push('\\');
                        out.push(e);
                    }
                }
            }
            '[' => {
                class += 1;
                out.push(c);
                if chars.next_if_eq(&'^').is_some() {
                    out.push('^');
                }
            }
            ']' if class > 0 => {
                class -= 1;
                out.push(c);
            }
            // flags and group names are not letters to be matched
            '(' if class == 0 && chars.peek() == Some(&'?') => {
                out.push(c);
                out.push(chars.next().unwrap_or('?'));
                match chars.peek() {
                    Some('P') => {
                        for n in chars.by_ref() {
                            out.push(n);
                            if n == '>' {
                                break;
                            }
                        }
                    }
                    Some('i' | 's') => {
                        for n in chars.by_ref() {
                            out.push(n);
                            if n == ')' || n == ':' {
                                break;
                            }
                        }
                    }
                    _ => {}
                }
            }
            // Python's $ also matches before a last newline
            '$' if class == 0 => out += r"(?:\n?\z)",
            'i' | 'I' if caseless && class == 0 => out += "[iİı]",
            'i' if caseless => out += "iİı",
            c => out.push(c),
        }
    }
    out
}

/// The pattern with every lookaround taken out, or None when there is none.
fn without_looks(src: &str) -> Option<String> {
    let b = src.as_bytes();
    let (mut out, mut i, mut kept, mut class) = (String::new(), 0, 0, 0);
    let (mut depth, mut from) = (0, None);
    while i < b.len() {
        match b[i] {
            b'\\' => i += 1,
            b'[' => class += 1,
            b']' if class > 0 => class -= 1,
            b'(' if class == 0 => {
                if from.is_some() {
                    depth += 1;
                } else if ["(?=", "(?!", "(?<=", "(?<!"].iter().any(|p| b[i..].starts_with(p.as_bytes())) {
                    (from, depth) = (Some(i), 1);
                }
            }
            b')' if class == 0 && from.is_some() => {
                depth -= 1;
                if depth == 0 {
                    out += &src[kept..from.take()?];
                    kept = i + 1;
                }
            }
            _ => {}
        }
        i += 1;
    }
    (kept > 0).then(|| out + &src[kept..])
}

impl Pat {
    pub fn new(src: impl Into<String>) -> Self {
        Self { src: src.into(), usual: OnceLock::new(), exact: OnceLock::new() }
    }
    fn get(&self, text: &str) -> &Compiled {
        let exact = odd(text);
        (if exact { &self.exact } else { &self.usual }).get_or_init(|| {
            let src = translate(&self.src, exact);
            Compiled { gate: without_looks(&src).map(|g| compile(&g)), re: compile(&src) }
        })
    }
    /// Where a search from `pos` has to begin, or None when there is nothing to find.
    fn start(c: &Compiled, text: &str, pos: usize) -> Option<usize> {
        if pos > text.len() {
            return None;
        }
        match &c.gate {
            Some(g) => g.find_from_pos(text, pos).ok().flatten().map(|m| m.start()),
            None => Some(pos),
        }
    }
    pub fn find_at<'t>(&self, text: &'t str, pos: usize) -> Option<Match<'t>> {
        let c = self.get(text);
        c.re.find_from_pos(text, Self::start(c, text, pos)?).ok().flatten()
    }
    /// Python's search(). A pattern that begins with ^ or \A is Python's match().
    pub fn find<'t>(&self, text: &'t str) -> Option<Match<'t>> {
        self.find_at(text, 0)
    }
    pub fn is_match(&self, text: &str) -> bool {
        self.find(text).is_some()
    }
    pub fn captures_at<'t>(&self, text: &'t str, pos: usize) -> Option<Captures<'t, str>> {
        let c = self.get(text);
        c.re.captures_from_pos(text, Self::start(c, text, pos)?).ok().flatten()
    }
    pub fn captures<'t>(&self, text: &'t str) -> Option<Captures<'t, str>> {
        self.captures_at(text, 0)
    }
    /// finditer(). None of these patterns matches nothing, so the next search begins where the last one ended.
    pub fn find_iter<'a, 't: 'a>(&'a self, text: &'t str) -> impl Iterator<Item = Match<'t>> + 'a {
        let mut at = 0;
        std::iter::from_fn(move || {
            let m = self.find_at(text, at)?;
            at = m.end();
            (m.end() > m.start()).then_some(m)
        })
    }
    /// finditer() with the groups.
    pub fn captures_iter<'a, 't: 'a>(&'a self, text: &'t str) -> impl Iterator<Item = Captures<'t, str>> + 'a {
        let mut at = 0;
        std::iter::from_fn(move || {
            let m = self.captures_at(text, at)?;
            let whole = m.get(0)?;
            at = whole.end();
            (whole.end() > whole.start()).then_some(m)
        })
    }
    pub fn split<'t>(&self, text: &'t str) -> Vec<&'t str> {
        let (mut out, mut last) = (vec![], 0);
        for m in self.find_iter(text) {
            out.push(&text[last..m.start()]);
            last = m.end();
        }
        out.push(&text[last..]);
        out
    }
    /// sub() with words that are taken as they are.
    pub fn replace<'t>(&self, text: &'t str, with: &str) -> Cow<'t, str> {
        self.replace_with(text, |_| with.to_string())
    }
    pub fn replace_with<'t>(&self, text: &'t str, with: impl Fn(&str) -> String) -> Cow<'t, str> {
        let (mut out, mut last) = (String::new(), 0);
        for m in self.find_iter(text) {
            out += &text[last..m.start()];
            out += &with(m.as_str());
            last = m.end();
        }
        if last == 0 { Cow::Borrowed(text) } else { Cow::Owned(out + &text[last..]) }
    }
}

/// A pattern written where it is used: `p!(r"...")`.
macro_rules! p {
    ($p:expr) => {{
        static P: std::sync::LazyLock<$crate::pat::Pat> = std::sync::LazyLock::new(|| $crate::pat::Pat::new($p));
        &*P
    }};
}
/// Named patterns, as the module constants of Python.
macro_rules! pats {
    ($($(#[$m:meta])* $v:vis $name:ident = $p:expr;)*) => {$($(#[$m])* $v static $name: std::sync::LazyLock<$crate::pat::Pat> = std::sync::LazyLock::new(|| $crate::pat::Pat::new($p));)*};
}

/// str.isspace()
pub fn space(c: char) -> bool {
    c.is_whitespace() || ('\x1c'..='\x1f').contains(&c)
}
/// str.split()
pub fn split_space(s: &str) -> impl DoubleEndedIterator<Item = &str> {
    s.split(space).filter(|w| !w.is_empty())
}
/// str.strip()
pub fn strip(s: &str) -> &str {
    s.trim_matches(space)
}
/// s.strip(chars)
pub fn strip_of<'a>(s: &'a str, chars: &str) -> &'a str {
    s.trim_matches(|c| chars.contains(c))
}
pub use dive_types::py::repr;
