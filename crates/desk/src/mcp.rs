//! The part of the Model Context Protocol that a small set of tools needs: say hello, list them, run one.
use dive_types::{Map, Value, json};

/// A tool: name, what it does, its inputs, how many of the first of them it needs.
pub type Tool = (&'static str, &'static str, Value, usize);
/// What a tool gives back: pieces of text and pictures, or why it did not work.
pub type Said = std::result::Result<Vec<Value>, String>;

pub fn text(s: impl Into<String>) -> Value {
    json!({"type": "text", "text": s.into()})
}
pub fn picture(jpeg: &str) -> Value {
    json!({"type": "image", "data": jpeg, "mimeType": "image/jpeg"})
}
/// The reply to one message, or None when it wants none.
pub fn answer(message: &Value, server: &str, tools: &[Tool], run: impl FnOnce(&str, &Map<String, Value>) -> Said) -> Option<Value> {
    let id = message.get("id").filter(|i| !i.is_null())?;
    let ok = |result: Value| Some(json!({"jsonrpc": "2.0", "id": id, "result": result}));
    let given = &message["params"];
    match message["method"].as_str() {
        Some("initialize") => ok(json!({"protocolVersion": given["protocolVersion"].as_str().unwrap_or("2025-06-18"), "capabilities": {"tools": {}}, "serverInfo": {"name": server, "version": "1"}})),
        Some("ping") => ok(json!({})),
        Some("tools/list") => {
            let all: Vec<_> = tools.iter().map(|(n, about, props, need)| {
                let need: Vec<&String> = props.as_object().into_iter().flat_map(|p| p.keys().take(*need)).collect();
                json!({"name": n, "description": dive_types::here(about), "inputSchema": {"type": "object", "properties": props, "required": need}})
            }).collect();
            ok(json!({"tools": all}))
        }
        Some("tools/call") => {
            let Some((name, _, props, need)) = tools.iter().find(|t| given["name"] == t.0) else { return Some(json!({"jsonrpc": "2.0", "id": id, "error": {"code": -32601, "message": "There is no such tool"}})) };
            let empty = Map::new();
            let args = given["arguments"].as_object().unwrap_or(&empty);
            let missing: Vec<&str> = props.as_object().into_iter().flat_map(|p| p.keys().take(*need)).filter(|k| !args.contains_key(*k)).map(String::as_str).collect();
            let (content, bad) = match if missing.is_empty() { run(name, args) } else { Err(format!("Missing: {}", missing.join(", "))) } { Ok(c) => (c, false), Err(why) => (vec![text(why)], true) };
            ok(json!({"content": content, "isError": bad}))
        }
        _ => Some(json!({"jsonrpc": "2.0", "id": id, "error": {"code": -32601, "message": "There is no such method"}})),
    }
}

/// What is new after some steps, line by line, or None when so much is that the whole is easier to read. The line above says where a new one stands.
pub fn difference(before: &[String], now: &[String], most: usize) -> Option<String> {
    use std::collections::HashSet;
    let (had, has): (HashSet<&String>, HashSet<&String>) = (before.iter().collect(), now.iter().collect());
    let fresh: Vec<usize> = (0..now.len()).filter(|i| !had.contains(&now[*i])).collect();
    let gone = before.iter().filter(|l| !has.contains(l)).count();
    if fresh.is_empty() && gone == 0 { return Some("Nothing changed".into()) }
    if fresh.len() * 2 > now.len().max(8) || fresh.iter().map(|i| now[*i].len()).sum::<usize>() > most { return None }
    let mut out = vec![format!("What is new or different ({gone} lines are gone, all other lines are as before):")];
    let mut last = usize::MAX;
    for i in fresh {
        if i > 0 && last != i - 1 && last != i.wrapping_sub(2) { out.push(format!("  after: {}", dive_types::py::head(&now[i - 1], 90))) }
        out.push(now[i].clone());
        last = i;
    }
    Some(out.join("\n"))
}
