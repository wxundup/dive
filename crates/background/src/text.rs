//! Python's way with text, as far as a decision hangs on it: which letters a pattern takes for letters, what counts as a space, what str() makes of a value.
use std::borrow::Cow;
use std::ops::Range;

use dive_types::{Re, Value, py};

/// A pattern of the Python version. It reads letters, spaces and line ends as Python does, and when it gives up on a text it says yes:
/// every pattern here stands for something that must not slip through.
pub struct Rule(Re);

/// `rules! { NAME = r"..."; }`: patterns compiled once, on first use.
macro_rules! rules {
    ($($(#[$m:meta])* $v:vis $name:ident = $p:expr;)*) => {$($(#[$m])* $v static $name: std::sync::LazyLock<$crate::text::Rule> = std::sync::LazyLock::new(|| $crate::text::Rule::new(&$p));)*};
}
/// The same where it is used: `rule!(r"...")`.
macro_rules! rule {
    ($p:expr) => {{
        static R: std::sync::LazyLock<$crate::text::Rule> = std::sync::LazyLock::new(|| $crate::text::Rule::new($p));
        &*R
    }};
}

/// A letter or digit of any script, or "_": Python's \w.
pub fn letter(c: char) -> bool {
    if c.is_ascii() {
        return c.is_ascii_alphanumeric() || c == '_';
    }
    c.is_alphanumeric() && dive_types::re!(r"[\p{L}\p{N}]").is_match(c.encode_utf8(&mut [0; 4]) as &str).unwrap_or(false)
}
/// str.isspace()
pub fn space(c: char) -> bool {
    c.is_whitespace() || ('\x1c'..='\x1f').contains(&c)
}
/// " ".join(s.split())
pub fn squeeze(s: &str) -> String {
    s.split(space).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ")
}
/// s.strip()
pub fn strip(s: &str) -> &str {
    s.trim_matches(space)
}

/// The text with every character that the two pattern engines take differently replaced by one they agree on. Character for character, so places in it can be found again.
fn view(text: &str) -> Cow<'_, str> {
    if text.bytes().all(|b| b < 0x80 && !(0x1c..0x20).contains(&b)) {
        return Cow::Borrowed(text);
    }
    let rust = dive_types::re!(r"\w");
    let one = |c: char| match c {
        '\x1c'..='\x1f' => ' ',
        c if c.is_ascii() => c,
        'İ' | 'ı' => 'i', // Python takes both for an i when case does not matter
        c if letter(c) == rust.is_match(c.encode_utf8(&mut [0; 4]) as &str).unwrap_or(false) => c,
        c if letter(c) => 'ª',
        _ => '\u{fffd}',
    };
    Cow::Owned(text.chars().map(one).collect())
}
fn back(text: &str, seen: &str, r: Range<usize>) -> Range<usize> {
    if text.len() == seen.len() && text.is_ascii() {
        return r;
    }
    let at = |b: usize| text.char_indices().nth(seen[..b].chars().count()).map_or(text.len(), |(i, _)| i);
    at(r.start)..at(r.end)
}

/// Python's $ also matches before a last line break. A $ that stands for itself, as `\$` or within brackets, stays one.
fn ends(pattern: &str) -> String {
    let (mut out, mut escaped, mut within) = (String::with_capacity(pattern.len() + 32), false, false);
    for c in pattern.chars() {
        if c == '$' && !escaped && !within { out += r"(?:\n?\z)" } else { out.push(c) }
        if !escaped && matches!(c, '[' | ']') { within = c == '[' }
        escaped = c == '\\' && !escaped;
    }
    out
}

impl Rule {
    pub fn new(pattern: &str) -> Self {
        Self(fancy_regex::RegexBuilder::new(&ends(pattern)).backtrack_limit(20_000_000).build().expect("pattern"))
    }
    /// re.search(), as a yes or no
    pub fn hit(&self, text: &str) -> bool {
        self.0.is_match(&*view(text)).unwrap_or(true)
    }
    /// The same for the few patterns that open something: when in doubt, no.
    pub fn surely(&self, text: &str) -> bool {
        self.0.is_match(&*view(text)).unwrap_or(false)
    }
    /// re.search(), the text it found
    pub fn find<'t>(&self, text: &'t str) -> Option<&'t str> {
        let seen = view(text);
        match self.0.find(&*seen) {
            Ok(m) => m.map(|m| &text[back(text, &seen, m.start()..m.end())]),
            Err(_) => Some(text),
        }
    }
    /// re.finditer(): the groups of every place it fits
    pub fn all<'t>(&self, text: &'t str) -> Vec<Vec<Option<&'t str>>> {
        let seen = view(text);
        self.0.captures_iter(&*seen).map_while(|c| c.ok()).map(|c| (0..c.len()).map(|i| c.get(i).map(|m| &text[back(text, &seen, m.start()..m.end())])).collect()).collect()
    }
    /// re.sub() with a text that is taken as it is
    pub fn sub(&self, text: &str, with: &str) -> String {
        let seen = view(text);
        let (mut out, mut last) = (String::new(), 0);
        for m in self.0.find_iter(&*seen).map_while(|m| m.ok()) {
            let r = back(text, &seen, m.start()..m.end());
            out += &text[last..r.start];
            out += with;
            last = r.end;
        }
        out + &text[last..]
    }
    /// re.split()
    pub fn split<'t>(&self, text: &'t str) -> Vec<&'t str> {
        let seen = view(text);
        let (mut out, mut last) = (vec![], 0);
        for m in self.0.find_iter(&*seen).map_while(|m| m.ok()) {
            let r = back(text, &seen, m.start()..m.end());
            out.push(&text[last..r.start]);
            last = r.end;
        }
        out.push(&text[last..]);
        out
    }
}

/// Python's str() of a value out of JSON.
pub fn pystr(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        v => pyrepr(v),
    }
}
fn pyrepr(v: &Value) -> String {
    match v {
        Value::Null => "None".into(),
        Value::Bool(b) => if *b { "True" } else { "False" }.into(),
        Value::Number(n) => match n.as_f64() {
            Some(x) if n.is_f64() => py::float(x),
            _ => n.to_string(),
        },
        Value::String(s) => py::repr(s),
        Value::Array(a) => format!("[{}]", a.iter().map(pyrepr).collect::<Vec<_>>().join(", ")),
        Value::Object(o) => format!("{{{}}}", o.iter().map(|(k, v)| format!("{}: {}", py::repr(k), pyrepr(v))).collect::<Vec<_>>().join(", ")),
    }
}
/// bool(v)
pub fn truthy(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64() != Some(0.0),
        Some(Value::String(s)) => !s.is_empty(),
        Some(Value::Array(a)) => !a.is_empty(),
        Some(Value::Object(o)) => !o.is_empty(),
    }
}
/// str(given.get(name, ""))
pub fn told(given: &Value, name: &str) -> String {
    given.get(name).map_or(String::new(), pystr)
}
/// str(given.get(name) or "")
pub fn told_or(given: &Value, name: &str) -> String {
    given.get(name).filter(|v| truthy(Some(v))).map_or(String::new(), pystr)
}
/// int(v), or None where Python raises
pub fn pyint(v: &Value) -> Option<i64> {
    match v {
        Value::Bool(b) => Some(*b as i64),
        Value::Number(n) => n.as_i64().or_else(|| n.as_f64().filter(|x| x.is_finite()).map(|x| x.trunc() as i64)),
        Value::String(s) => strip(s).replace('_', "").parse().ok(),
        _ => None,
    }
}

/// Which of Unicode's normal forms.
#[derive(Clone, Copy, PartialEq)]
pub enum Form { Kc, Kd }
/// Unicode's normal forms. The text itself when it cannot be brought into one.
#[cfg(windows)]
pub fn normal(s: &str, form: Form) -> String {
    use windows::Win32::Globalization::{NormalizationKC, NormalizationKD, NormalizeString};
    if s.is_ascii() {
        return s.into();
    }
    let wide: Vec<u16> = s.encode_utf16().collect();
    let mut out = vec![0; wide.len() * 18 + 16]; // no character grows to more than 18
    let n = unsafe { NormalizeString(if form == Form::Kc { NormalizationKC } else { NormalizationKD }, &wide, Some(&mut out)) };
    if n > 0 { String::from_utf16_lossy(&out[..n as usize]) } else { s.into() }
}
#[cfg(not(windows))]
pub fn normal(s: &str, form: Form) -> String {
    use unicode_normalization::UnicodeNormalization;
    if form == Form::Kc { s.nfkc().collect() } else { s.nfkd().collect() }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reads_letters_as_python_does() {
        let iex = Rule::new(r"(?i)\biex\b");
        assert!(iex.hit("iex\u{301}") && iex.hit("a IEX") && iex.hit("ıex") && iex.hit("İEX") && !iex.hit("iex²") && !iex.hit("éiex"));
        assert_eq!(iex.find("é\u{301} iex!"), Some("iex"));
        assert!(Rule::new(r"a$").hit("a\n") && !Rule::new(r"a$").hit("a\n\n"));
        assert_eq!(squeeze(" a\x1cb \u{a0} c"), "a b c");
    }
    #[test]
    fn a_dollar_is_the_end_or_itself() {
        let r = Rule::new(r#"^(?:a|\$\w+|[x$]+)$"#);
        for s in ["a", "a\n", "$HOME", "x$x$"] { assert!(r.hit(s), "{s}") }
        for s in ["a\nb", "$", "HOME", "$HOME x"] { assert_eq!(r.hit(s), s == "$", "{s}") }
    }
    #[test]
    fn values_as_python_writes_them() {
        let v = dive_types::json!({"a": null, "b": [true, 1, 1.5, "x'y"]});
        assert_eq!(pystr(&v), "{'a': None, 'b': [True, 1, 1.5, \"x'y\"]}");
        assert_eq!((pyint(&"  12 ".into()), pyint(&1.9.into()), pyint(&"x".into())), (Some(12), Some(1), None));
    }
}
