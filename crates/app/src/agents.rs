//! `dive --mcp`: another program starts this and speaks the Model Context Protocol with it, one message a line. What Dive is to do goes on to the Dive that runs.
use std::io::{BufRead, BufReader, Read, Write};

use dive_desk::mcp;
use dive_types::{Value, json};

use crate::sys;

const NAME: &str = "dive";
/// The longest line that is read. A whole task has 8,000 letters at most.
const LONGEST: u64 = 1_000_000;

pub fn serve() {
    let tools = dive_core::agents::tools();
    let mut who = String::new();
    let mut from = BufReader::new(std::io::stdin());
    let (tx, answers) = std::sync::mpsc::channel::<String>();
    // a call may wait for a task, and others are answered meanwhile
    let writes = std::thread::spawn(move || for line in answers {
        let mut out = std::io::stdout().lock();
        if writeln!(out, "{line}").and_then(|()| out.flush()).is_err() { break }
    });
    loop {
        let mut line = String::new();
        if !matches!(from.by_ref().take(LONGEST).read_line(&mut line), Ok(1..)) { break }
        let Ok(message) = line.trim().parse::<Value>() else {
            if !line.trim().is_empty() { let _ = tx.send(json!({"jsonrpc": "2.0", "id": null, "error": {"code": -32700, "message": "That is not JSON"}}).to_string()); }
            continue;
        };
        if message["method"] == "initialize" { who = message["params"]["clientInfo"]["name"].as_str().unwrap_or("").into() }
        let (tx, tools, who) = (tx.clone(), tools.clone(), who.clone());
        std::thread::spawn(move || {
            let said = mcp::answer(&message, NAME, &tools, |tool, args| {
                let asked = json!({"who": who, "tool": tool, "args": args}).to_string();
                let said = sys::ask(&asked).and_then(|a| a.parse::<Value>().ok()).ok_or("Dive is not running. The user has to start it first")?;
                match said["text"].as_str() { Some(text) => Ok(vec![mcp::text(text)]), None => Err(said["wrong"].as_str().unwrap_or("Dive did not answer").into()) }
            });
            if let Some(said) = said { let _ = tx.send(said.to_string()); }
        });
    }
    drop(tx);
    let _ = writes.join();
}

/// One visit at the Dive that runs: a line comes, and its answer goes back.
pub fn visit<S>(stream: &S, answer: impl FnOnce(&str) -> String) where for<'a> &'a S: Read + Write {
    let mut line = String::new();
    if !matches!(BufReader::new(stream.take(LONGEST)).read_line(&mut line), Ok(1..)) { return }
    let mut back = stream;
    let _ = back.write_all((answer(&line) + "\n").as_bytes());
}
pub fn ask<S>(stream: &S, line: &str) -> Option<String> where for<'a> &'a S: Read + Write {
    let mut to = stream;
    to.write_all(format!("{line}\n").as_bytes()).ok()?;
    let mut said = String::new();
    BufReader::new(stream).read_line(&mut said).ok().filter(|n| *n > 0)?;
    Some(said)
}
