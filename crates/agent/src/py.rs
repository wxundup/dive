//! Python's view of what a model wrote: how it reads numbers and lists out of JSON, and what it says when something is not there. The model reads those words and corrects itself.
use dive_types::{Fault, Value, py};
pub use dive_desk::text::{one_line, repr, split, str_, strip, truthy};

/// Why an action did not work. Python tells these apart: a RuntimeError ends the conversation it came from, a ValueError does not.
#[derive(Debug, Clone, PartialEq)]
pub enum E {
    Stop,
    Down(String),
    /// RuntimeError
    Run(String),
    /// ValueError, KeyError, TypeError and the like
    Val(String),
}
pub type R<T = ()> = std::result::Result<T, E>;
impl From<Fault> for E {
    fn from(f: Fault) -> Self {
        match f {
            Fault::Stopped => E::Stop,
            Fault::Down(s) => E::Down(s),
            Fault::Failed(s) if s.starts_with("unknown key ") || s == "no key given" => E::Val(s),
            Fault::Failed(s) => E::Run(s),
        }
    }
}
impl From<E> for Fault {
    fn from(e: E) -> Self {
        match e { E::Stop => Fault::Stopped, E::Down(s) => Fault::Down(s), E::Run(s) | E::Val(s) => Fault::Failed(s) }
    }
}
pub fn run<T>(why: impl Into<String>) -> R<T> {
    Err(E::Run(why.into()))
}
pub fn val<T>(why: impl Into<String>) -> R<T> {
    Err(E::Val(why.into()))
}
/// For what raises a ValueError in Python.
pub fn valued<T>(r: dive_types::Result<T>) -> R<T> {
    r.map_err(|e| match e { Fault::Failed(s) => E::Val(s), e => e.into() })
}

pub fn kind_of(v: &Value) -> &'static str {
    match v {
        Value::Null => "NoneType",
        Value::Bool(_) => "bool",
        Value::Number(n) if n.is_f64() => "float",
        Value::Number(_) => "int",
        Value::String(_) => "str",
        Value::Array(_) => "list",
        Value::Object(_) => "dict",
    }
}
/// a.get(key) that is not None
pub fn some<'a>(a: &'a Value, key: &str) -> Option<&'a Value> {
    a.get(key).filter(|v| !v.is_null())
}
/// a[key]
pub fn need<'a>(a: &'a Value, key: &str) -> R<&'a Value> {
    a.get(key).map_or_else(|| val(py::repr(key)), Ok)
}
/// a.get(key) or None
pub fn full<'a>(a: &'a Value, key: &str) -> Option<&'a Value> {
    a.get(key).filter(|v| truthy(Some(v)))
}
/// str(a.get(key))
pub fn word(a: &Value, key: &str) -> String {
    a.get(key).map_or("None".into(), str_)
}
/// str(a.get(key) or "")
pub fn or_empty(a: &Value, key: &str) -> String {
    full(a, key).map(str_).unwrap_or_default()
}
/// A text that is used as one: a["k"].lower()
pub fn text<'a>(a: &'a Value, key: &str) -> R<&'a str> {
    let v = need(a, key)?;
    v.as_str().map_or_else(|| val(format!("'{}' object has no attribute 'lower'", kind_of(v))), Ok)
}
/// int(v)
pub fn int(v: &Value) -> R<i64> {
    match v {
        Value::Bool(b) => Ok(*b as i64),
        Value::Number(n) => Ok(n.as_i64().unwrap_or_else(|| n.as_f64().unwrap_or(0.0) as i64)),
        Value::String(s) => {
            let t = strip(s);
            let digits = t.strip_prefix(['+', '-']).unwrap_or(t);
            let plain = !digits.is_empty() && digits.split('_').all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()));
            match t.replace('_', "").parse() { Ok(n) if plain => Ok(n), _ => val(format!("invalid literal for int() with base 10: {}", py::repr(s))) }
        }
        v => val(format!("int() argument must be a string, a bytes-like object or a real number, not '{}'", kind_of(v))),
    }
}
/// float(v)
pub fn num(v: &Value) -> R<f64> {
    match v {
        Value::Bool(b) => Ok(*b as u8 as f64),
        Value::Number(n) => Ok(n.as_f64().unwrap_or(0.0)),
        Value::String(s) => dive_desk::text::float(s).map_or_else(|| val(format!("could not convert string to float: {}", py::repr(s))), Ok),
        v => val(format!("float() argument must be a string or a real number, not '{}'", kind_of(v))),
    }
}
/// v[i] of something that should be a list
pub fn at(v: &Value, i: usize) -> R<&Value> {
    match v {
        Value::Array(a) => a.get(i).map_or_else(|| val("list index out of range"), Ok),
        Value::String(_) => val("string index out of range"),
        Value::Object(_) => val(i.to_string()),
        v => val(format!("'{}' object is not subscriptable", kind_of(v))),
    }
}
/// The two numbers of a place, as in f(*v[:2])
pub fn place(v: &Value) -> R<(f64, f64)> {
    match v {
        Value::Array(a) if a.len() >= 2 => Ok((num(&a[0])?, num(&a[1])?)),
        Value::Array(_) => val("a place needs x and y"),
        v => val(format!("'{}' object is not subscriptable", kind_of(v))),
    }
}
/// v[:n]: the things of a list. A text gives its letters.
pub fn list(v: &Value, n: usize) -> R<Vec<Value>> {
    match v {
        Value::Array(a) => Ok(a.iter().take(n).cloned().collect()),
        Value::String(s) => Ok(s.chars().take(n).map(|c| c.to_string().into()).collect()),
        Value::Object(_) => val("unhashable type: 'slice'"),
        v => val(format!("'{}' object is not subscriptable", kind_of(v))),
    }
}
/// (a.get(key) or {}).items()
pub fn items(a: &Value, key: &str) -> R<dive_types::Map<String, Value>> {
    match full(a, key) {
        None => Ok(Default::default()),
        Some(Value::Object(o)) => Ok(o.clone()),
        Some(v) => val(format!("'{}' object has no attribute 'items'", kind_of(v))),
    }
}
/// The rows of a list of texts as Python shows them: ['a', 'b']
pub fn rows<S: AsRef<str>>(list: &[S]) -> String {
    let mut out = String::from("[");
    for (i, s) in list.iter().enumerate() {
        if i > 0 { out.push_str(", ") }
        out.push_str(&py::repr(s.as_ref()));
    }
    out.push(']');
    out
}
/// list[-n:]
pub fn last<T>(list: &[T], n: usize) -> &[T] {
    &list[list.len().saturating_sub(n)..]
}
/// round(x, 2)
pub fn round2(x: f64) -> f64 {
    format!("{x:.2}").parse().unwrap_or(x)
}
pub fn lower(s: &str) -> String {
    s.to_lowercase()
}

/// json.dumps(v) with its defaults: spaces after , and : and everything beyond ASCII escaped.
pub fn dumps(v: &Value) -> String {
    let mut out = String::new();
    write(v, &mut out);
    out
}
pub fn dump_list(all: &[Value]) -> String {
    let mut out = String::from("[");
    for (i, v) in all.iter().enumerate() {
        if i > 0 { out.push_str(", ") }
        write(v, &mut out);
    }
    out.push(']');
    out
}
fn quoted(s: &str, out: &mut String) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            ' '..='~' => out.push(c),
            c => c.encode_utf16(&mut [0; 2]).iter().for_each(|u| out.push_str(&format!("\\u{u:04x}"))),
        }
    }
    out.push('"');
}
fn write(v: &Value, out: &mut String) {
    match v {
        Value::Null => out.push_str("null"),
        Value::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        Value::Number(_) => out.push_str(&str_(v)),
        Value::String(s) => quoted(s, out),
        Value::Array(a) => out.push_str(&dump_list(a)),
        Value::Object(o) => {
            out.push('{');
            for (i, (k, x)) in o.iter().enumerate() {
                if i > 0 { out.push_str(", ") }
                quoted(k, out);
                out.push_str(": ");
                write(x, out);
            }
            out.push('}');
        }
    }
}
