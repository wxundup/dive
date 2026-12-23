//! What a model writes, one JSON action per line, as actions. Each comes out as soon as its line is complete.
use std::collections::VecDeque;

use dive_types::{Result, Value, json, py, re};

use crate::py::strip;

/// Each JSON object with this key as soon as its line is complete. "a" for actions, "do" for the broad steps of a small model.
pub fn lines_to_actions<I: Iterator<Item = Result<String>>>(chunks: I, key: &'static str) -> Lines<I> {
    Lines { chunks, key, buf: String::new(), out: VecDeque::new(), ended: false }
}
pub struct Lines<I> {
    chunks: I,
    key: &'static str,
    buf: String,
    out: VecDeque<Value>,
    ended: bool,
}
impl<I: Iterator<Item = Result<String>>> Iterator for Lines<I> {
    type Item = Result<Value>;
    fn next(&mut self) -> Option<Result<Value>> {
        loop {
            if let Some(a) = self.out.pop_front() { return Some(Ok(a)) }
            if self.ended { return None }
            match self.chunks.next() {
                Some(Ok(chunk)) => self.take(&chunk),
                Some(Err(e)) => {
                    self.ended = true;
                    return Some(Err(e));
                }
                None => {
                    self.ended = true;
                    parse(&std::mem::take(&mut self.buf), self.key, &mut self.out);
                }
            }
        }
    }
}
impl<I> Lines<I> {
    fn take(&mut self, chunk: &str) {
        self.buf.push_str(chunk);
        while let Some(n) = self.buf.find('\n') {
            let rest = self.buf.split_off(n + 1);
            let line = std::mem::replace(&mut self.buf, rest);
            parse(&line[..n], self.key, &mut self.out);
        }
        if self.buf.trim_end_matches(dive_desk::text::is_space).ends_with('}') // do not wait for the line break
            && let Ok(obj) = serde_json::from_str::<Value>(&self.buf)
            && obj.get(self.key).is_some_and(Value::is_string)
        {
            self.buf.clear();
            self.out.push_back(obj);
        }
    }
}

/// The value a text begins with, and where it ends.
fn first(text: &str) -> Option<(Value, usize)> {
    if text.starts_with(['{', '[', '"']) {
        let mut all = serde_json::Deserializer::from_str(text).into_iter::<Value>();
        let v = all.next()?.ok()?;
        return Some((v, all.byte_offset()));
    }
    let m = re!(r"\A(?:null|true|false|NaN|-?Infinity|-?(?:0|[1-9][0-9]*)(?:\.[0-9]+)?(?:[eE][-+]?[0-9]+)?)").find(text).ok()??;
    Some((Value::Null, m.end())) // nobody asks for anything but objects
}

fn parse(line: &str, key: &str, out: &mut VecDeque<Value>) {
    let mut line = strip(line);
    if !line.starts_with('{') {
        // the word alone, without the JSON around it
        let bare = re!(r"(?i)^[^\p{L}\p{N}_]*(done|look|hold|ignore)[^\p{L}\p{N}_]*$");
        if key != "a" { return }
        if let Ok(Some(m)) = bare.captures(line) {
            out.push_back(json!({"a": m[1].to_lowercase()}));
        } else if crate::py::split(line).nth(1).is_some() && !line.starts_with('`') {
            out.push_back(json!({"a": "prose", "text": line}));
        }
        return;
    }
    while !line.is_empty() {
        let Some((obj, end)) = first(line) else {
            out.push_back(json!({"a": "bad", "line": py::head(line, 80)}));
            return;
        };
        if obj.get(key).is_some_and(Value::is_string) { out.push_back(obj) }
        line = line[end..].trim_start_matches([' ', ',']);
    }
}

/// The words of the reply under way, piece by piece.
pub(crate) fn said<'a>(b: &'a dyn dive_types::Brain, check: dive_types::Check<'a>) -> impl Iterator<Item = Result<String>> + 'a {
    std::iter::from_fn(move || b.next(check).transpose())
}
