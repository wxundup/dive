//! Everyone who answers Dive: Claude through Claude Code, ChatGPT on the person's plan, models on OpenRouter, and the small decision model.
//! All conversations are a `dive_types::Brain`.
pub mod chatgpt;
pub mod claude;
pub mod cloud;
pub mod decide;
pub mod ease;
pub mod http;
pub mod keystore;
pub mod nemotron;
pub mod signin;

use std::collections::VecDeque;
use std::time::Duration;

use dive_types::Value;
use parking_lot::{Condvar, Mutex};

/// What a thread that reads hands to the one that answers. A waiting reader wakes at once when something arrives,
/// and whoever cancels can read the same queue, because nobody holds it while waiting.
pub(crate) struct Queue<T> {
    items: Mutex<VecDeque<T>>,
    news: Condvar,
}
impl<T> Default for Queue<T> {
    fn default() -> Self {
        Self { items: Mutex::new(VecDeque::new()), news: Condvar::new() }
    }
}
impl<T: Clone> Queue<T> {
    pub fn put(&self, x: T) {
        self.items.lock().push_back(x);
        self.news.notify_all();
    }
    /// The next one, or None after `wait`. `keep` says which ones stay for whoever asks next, such as the end.
    pub fn get(&self, wait: Duration, keep: impl Fn(&T) -> bool) -> Option<T> {
        let mut items = self.items.lock();
        if items.is_empty() {
            self.news.wait_for(&mut items, wait);
        }
        match items.front() {
            Some(x) if keep(x) => Some(x.clone()),
            _ => items.pop_front(),
        }
    }
}

/// How often something that waits asks whether it should go on.
pub(crate) const TICK: Duration = Duration::from_millis(20);

/// Python's str() of a value out of JSON.
pub(crate) fn py_str(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        v => py_repr(v),
    }
}

/// Python's repr() of a value out of JSON.
pub(crate) fn py_repr(v: &Value) -> String {
    match v {
        Value::Null => "None".into(),
        Value::Bool(b) => if *b { "True" } else { "False" }.into(),
        Value::Number(n) => number(n),
        Value::String(s) => dive_types::py::repr(s),
        Value::Array(a) => format!("[{}]", a.iter().map(py_repr).collect::<Vec<_>>().join(", ")),
        Value::Object(o) => format!("{{{}}}", o.iter().map(|(k, v)| format!("{}: {}", dive_types::py::repr(k), py_repr(v))).collect::<Vec<_>>().join(", ")),
    }
}

fn number(n: &serde_json::Number) -> String {
    match n.as_f64() {
        Some(x) if n.is_f64() => {
            if x != 0.0 && (x.abs() < 1e-4 || x.abs() >= 1e16) {
                let s = format!("{x:e}");
                let (digits, power) = s.split_once('e').unwrap_or((&s, "0"));
                let power: i32 = power.parse().unwrap_or(0);
                format!("{digits}e{}{:02}", if power < 0 { '-' } else { '+' }, power.abs())
            } else {
                dive_types::py::float(x)
            }
        }
        _ => n.to_string(),
    }
}

/// Python's json.dumps() with its defaults: spaces after , and : and everything beyond ASCII escaped.
pub(crate) fn py_dumps(v: &Value) -> String {
    fn text(s: &str, out: &mut String) {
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
            Value::Number(n) => out.push_str(&number(n)),
            Value::String(s) => text(s, out),
            Value::Array(a) => {
                out.push('[');
                for (i, x) in a.iter().enumerate() {
                    if i > 0 { out.push_str(", ") }
                    write(x, out);
                }
                out.push(']');
            }
            Value::Object(o) => {
                out.push('{');
                for (i, (k, x)) in o.iter().enumerate() {
                    if i > 0 { out.push_str(", ") }
                    text(k, out);
                    out.push_str(": ");
                    write(x, out);
                }
                out.push('}');
            }
        }
    }
    let mut out = String::new();
    write(v, &mut out);
    out
}

/// Whether Python would count this as true.
pub(crate) fn truthy(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64() != Some(0.0),
        Some(Value::String(s)) => !s.is_empty(),
        Some(Value::Array(a)) => !a.is_empty(),
        Some(Value::Object(o)) => !o.is_empty(),
    }
}

/// Text for a Windows call: UTF-16 with a zero at the end.
pub(crate) fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
