//! Python's ways with words and numbers that this crate relies on, beyond dive_types::py.
use dive_types::{Value, py, re};

/// str.isspace(): Unicode's spaces and the four separators.
pub fn is_space(c: char) -> bool {
    c.is_whitespace() || ('\x1c'..='\x1f').contains(&c)
}
/// s.split()
pub fn split(s: &str) -> impl Iterator<Item = &str> {
    s.split(is_space).filter(|w| !w.is_empty())
}
/// " ".join(s.split())
pub fn one_line(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for w in split(s) {
        if !out.is_empty() { out.push(' ') }
        out.push_str(w);
    }
    out
}
/// s.strip()
pub fn strip(s: &str) -> &str {
    s.trim_matches(is_space)
}
/// f"{x:g}"
pub fn g(x: f64) -> String {
    if x == 0.0 || !x.is_finite() {
        return if x == 0.0 { if x.is_sign_negative() { "-0" } else { "0" }.into() } else if x.is_nan() { "nan".into() } else if x > 0.0 { "inf".into() } else { "-inf".into() };
    }
    let e = format!("{x:.5e}");
    let (digits, power) = e.split_once('e').unwrap_or((&e, "0"));
    let power: i32 = power.parse().unwrap_or(0);
    let bare = |s: &str| if s.contains('.') { s.trim_end_matches('0').trim_end_matches('.').to_string() } else { s.to_string() };
    if (-4..6).contains(&power) {
        bare(&format!("{x:.*}", (5 - power).max(0) as usize))
    } else {
        format!("{}e{}{:02}", bare(digits), if power < 0 { '-' } else { '+' }, power.abs())
    }
}
/// float(s), or None where Python raises
pub fn float(s: &str) -> Option<f64> {
    let s = strip(s);
    if s.starts_with('_') || s.ends_with('_') || s.contains("__") { return None }
    let digit = |c: Option<char>| c.is_some_and(|c| c.is_ascii_digit());
    if s.match_indices('_').any(|(i, _)| !digit(s[..i].chars().next_back()) || !digit(s[i + 1..].chars().next())) { return None }
    s.replace('_', "").parse().ok()
}
/// str(v) of something that came as JSON
pub fn str_(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        v => repr(v),
    }
}
/// repr(v) of something that came as JSON
pub fn repr(v: &Value) -> String {
    match v {
        Value::Null => "None".into(),
        Value::Bool(b) => if *b { "True" } else { "False" }.into(),
        Value::Number(n) => match n.as_f64() {
            Some(x) if n.is_f64() => float_repr(x),
            _ => n.to_string(),
        },
        Value::String(s) => quoted(s),
        Value::Array(a) => format!("[{}]", a.iter().map(repr).collect::<Vec<_>>().join(", ")),
        Value::Object(o) => format!("{{{}}}", o.iter().map(|(k, v)| format!("{}: {}", quoted(k), repr(v))).collect::<Vec<_>>().join(", ")),
    }
}
pub use dive_types::py::{float as float_repr, repr as quoted};
/// Whether Python would take it as true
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
/// json.dumps(v): one line of plain ASCII, so no code page can break it
pub fn dumps(v: &Value) -> String {
    let s = v.to_string();
    if s.is_ascii() { return s }
    let mut out = String::with_capacity(s.len() + 64);
    for c in s.chars() {
        if c.is_ascii() { out.push(c) } else {
            for u in c.encode_utf16(&mut [0; 2]) { out.push_str(&format!("\\u{u:04x}")) }
        }
    }
    out
}
/// urllib.parse.quote(s, safe="/:")
pub fn quote(s: &str) -> String {
    s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"_.-~/:".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}
/// What \w stands for in Python: letters, numbers of every kind and the underscore. In Rust's patterns it also takes accents that stand alone, and leaves out numbers such as ² and ½.
pub const WORD: &str = r"\p{L}\p{N}_";
pub fn is_word(c: char) -> bool {
    if c.is_ascii() { return c.is_ascii_alphanumeric() || c == '_' }
    re!(r"[\p{L}\p{N}]").is_match(c.encode_utf8(&mut [0; 4])).unwrap_or(false)
}
