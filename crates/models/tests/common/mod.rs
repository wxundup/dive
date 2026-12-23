//! A small pretend server on this PC. Nothing leaves it.
#![allow(dead_code)]
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use dive_types::Value;

#[derive(Clone, Debug)]
pub struct Request {
    pub method: String,
    pub path: String,
    pub headers: HashMap<String, String>,
    pub body: Vec<u8>,
}
impl Request {
    pub fn json(&self) -> Value {
        serde_json::from_slice(&self.body).unwrap_or_default()
    }
}

#[derive(Clone)]
pub enum Reply {
    /// status, extra headers, body
    Send(u16, Vec<(String, String)>, Vec<u8>),
    /// the same in chunks, with a pause before each but the first
    Chunks(Vec<Vec<u8>>, Duration),
    /// reads the request and closes without a word
    HangUp,
    /// answers as if the connection stays, then closes it
    ThenClose(u16, Vec<u8>),
    Sleep(Duration, Box<Reply>),
    /// sends a head and a first chunk, then says nothing
    Stall(Vec<u8>),
}
pub fn ok(body: impl Into<Vec<u8>>) -> Reply {
    Reply::Send(200, vec![], body.into())
}

pub struct Server {
    pub url: String,
    pub port: u16,
    pub connections: Arc<AtomicUsize>,
    /// how many connections the client has closed
    pub closed: Arc<AtomicUsize>,
}

pub fn serve(handle: impl Fn(&Request) -> Reply + Send + Sync + 'static) -> Server {
    let listener = TcpListener::bind(("127.0.0.1", 0)).expect("a port");
    let port = listener.local_addr().expect("address").port();
    let (connections, closed) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)));
    let (seen, gone, handle) = (connections.clone(), closed.clone(), Arc::new(handle));
    std::thread::spawn(move || {
        for conn in listener.incoming().flatten() {
            seen.fetch_add(1, Ordering::SeqCst);
            let (handle, gone) = (handle.clone(), gone.clone());
            std::thread::spawn(move || {
                talk(conn, &*handle);
                gone.fetch_add(1, Ordering::SeqCst);
            });
        }
    });
    Server { url: format!("http://127.0.0.1:{port}"), port, connections, closed }
}

fn head(status: u16, headers: &[(String, String)], more: &str) -> Vec<u8> {
    let mut out = format!("HTTP/1.1 {status} X\r\n{more}");
    for (k, v) in headers {
        out += &format!("{k}: {v}\r\n");
    }
    (out + "\r\n").into_bytes()
}

fn talk(conn: TcpStream, handle: &dyn Fn(&Request) -> Reply) {
    let _ = conn.set_nodelay(true);
    let mut reader = BufReader::new(&conn);
    loop {
        let mut first = String::new();
        if reader.read_line(&mut first).map_or(true, |n| n == 0) {
            return;
        }
        let mut words = first.split_whitespace();
        let (method, path) = (words.next().unwrap_or("").to_string(), words.next().unwrap_or("").to_string());
        let mut headers = HashMap::new();
        loop {
            let mut line = String::new();
            if reader.read_line(&mut line).map_or(true, |n| n == 0) || line.trim().is_empty() {
                break;
            }
            if let Some((k, v)) = line.split_once(':') {
                headers.insert(k.trim().to_ascii_lowercase(), v.trim().to_string());
            }
        }
        let mut body = vec![0; headers.get("content-length").and_then(|n| n.parse().ok()).unwrap_or(0)];
        if reader.read_exact(&mut body).is_err() {
            return;
        }
        let mut reply = handle(&Request { method, path, headers, body });
        while let Reply::Sleep(t, then) = reply {
            std::thread::sleep(t);
            reply = *then;
        }
        let mut out = &conn;
        let done = match reply {
            Reply::Send(status, headers, body) => out.write_all(&head(status, &headers, &format!("Content-Length: {}\r\n", body.len()))).and_then(|()| out.write_all(&body)),
            Reply::Chunks(chunks, pause) => {
                let mut done = out.write_all(&head(200, &[], "Transfer-Encoding: chunked\r\n"));
                for (i, c) in chunks.iter().enumerate() {
                    if i > 0 {
                        std::thread::sleep(pause);
                    }
                    done = done.and_then(|()| out.write_all(format!("{:x}\r\n", c.len()).as_bytes())).and_then(|()| out.write_all(c)).and_then(|()| out.write_all(b"\r\n"));
                }
                done.and_then(|()| out.write_all(b"0\r\n\r\n"))
            }
            Reply::HangUp => return,
            Reply::ThenClose(status, body) => {
                let _ = out.write_all(&head(status, &[], &format!("Content-Length: {}\r\n", body.len()))).and_then(|()| out.write_all(&body));
                let _ = conn.shutdown(std::net::Shutdown::Both);
                return;
            }
            Reply::Stall(first) => {
                let _ = out.write_all(&head(200, &[], "Transfer-Encoding: chunked\r\n")).and_then(|()| out.write_all(format!("{:x}\r\n", first.len()).as_bytes()))
                    .and_then(|()| out.write_all(&first)).and_then(|()| out.write_all(b"\r\n"));
                let _ = reader.read(&mut [0; 1]); // until the client closes
                return;
            }
            Reply::Sleep(..) => unreachable!(),
        };
        if done.is_err() {
            return;
        }
    }
}

pub fn until(mut true_: impl FnMut() -> bool, seconds: f64) -> bool {
    let end = std::time::Instant::now() + Duration::from_secs_f64(seconds);
    while !true_() && std::time::Instant::now() < end {
        std::thread::sleep(Duration::from_millis(10));
    }
    true_()
}
