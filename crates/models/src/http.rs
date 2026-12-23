//! The one way Dive talks to a server: HTTP/1.1 on a plain socket, with Windows' TLS. Small on purpose, so that a connection can be
//! kept warm, read line by line while the answer streams in, and closed from another thread while somebody waits on it.
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::sync::LazyLock;
use std::time::Duration;

/// http or https, host, port and path of an address.
#[derive(Clone, Debug)]
pub struct Url {
    pub https: bool,
    pub host: String,
    pub port: u16,
    pub path: String,
}
impl Url {
    pub fn parse(url: &str) -> io::Result<Url> {
        let bad = || io::Error::new(io::ErrorKind::InvalidInput, "not an address");
        let (scheme, rest) = url.split_once("://").ok_or_else(bad)?;
        let https = match scheme {
            "https" => true,
            "http" => false,
            _ => return Err(bad()),
        };
        let cut = rest.find(['/', '?']).unwrap_or(rest.len());
        let (netloc, path) = rest.split_at(cut);
        let (host, port) = match netloc.rsplit_once(':') {
            Some((h, p)) => (h, p.parse().map_err(|_| bad())?),
            None => (netloc, if https { 443 } else { 80 }),
        };
        Ok(Url { https, host: host.into(), port, path: path.into() })
    }
}

enum Stream {
    Plain(TcpStream),
    Tls(Box<native_tls::TlsStream<TcpStream>>),
}
impl Read for Stream {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        match self { Stream::Plain(s) => s.read(buf), Stream::Tls(s) => s.read(buf) }
    }
}
impl Write for Stream {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        match self { Stream::Plain(s) => s.write(buf), Stream::Tls(s) => s.write(buf) }
    }
    fn flush(&mut self) -> io::Result<()> {
        match self { Stream::Plain(s) => s.flush(), Stream::Tls(s) => s.flush() }
    }
}

/// Making one loads Windows' certificates, so it is made once.
static TLS: LazyLock<Option<native_tls::TlsConnector>> = LazyLock::new(|| native_tls::TlsConnector::new().ok());

pub struct Conn {
    stream: BufReader<Stream>,
    socket: TcpStream,
    host: String,
    /// The answer said it is the last one, or was not read to its end.
    spent: bool,
}

impl Conn {
    /// `timeout` counts for connecting and for each read and write after it.
    pub fn open(url: &Url, timeout: Duration) -> io::Result<Conn> {
        let mut last = io::Error::new(io::ErrorKind::NotFound, "no address for this name");
        for address in (url.host.as_str(), url.port).to_socket_addrs().map_err(|e| io::Error::new(io::ErrorKind::NotFound, e))? {
            match TcpStream::connect_timeout(&address, timeout) {
                Ok(tcp) => {
                    tcp.set_read_timeout(Some(timeout))?;
                    tcp.set_write_timeout(Some(timeout))?;
                    tcp.set_nodelay(true)?;
                    let socket = tcp.try_clone()?;
                    let stream = if url.https {
                        let tls = TLS.as_ref().ok_or_else(|| io::Error::other("TLS is not available"))?;
                        Stream::Tls(Box::new(tls.connect(&url.host, tcp).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e.to_string()))?))
                    } else {
                        Stream::Plain(tcp)
                    };
                    let host = if url.port == if url.https { 443 } else { 80 } { url.host.clone() } else { format!("{}:{}", url.host, url.port) };
                    return Ok(Conn { stream: BufReader::new(stream), socket, host, spent: false });
                }
                Err(e) => last = e,
            }
        }
        Err(last)
    }

    /// The socket underneath. Shutting it down from another thread ends whatever waits on this connection.
    pub fn socket(&self) -> io::Result<TcpStream> {
        self.socket.try_clone()
    }

    pub fn reusable(&self) -> bool {
        !self.spent
    }

    /// Sends one request and reads the head of the answer.
    pub fn request(&mut self, method: &str, path: &str, headers: &[(&str, String)], body: &[u8]) -> io::Result<Head> {
        let mut out = format!("{method} {path} HTTP/1.1\r\nHost: {}\r\nAccept-Encoding: identity\r\nUser-Agent: Dive\r\n", self.host);
        for (name, value) in headers {
            if value.contains(['\r', '\n']) {
                return Err(io::Error::new(io::ErrorKind::InvalidInput, "a header with a line break"));
            }
            out += &format!("{name}: {value}\r\n");
        }
        if method != "GET" || !body.is_empty() {
            out += &format!("Content-Length: {}\r\n", body.len());
        }
        out += "\r\n";
        let mut out = out.into_bytes();
        out.extend_from_slice(body);
        self.spent = true; // until the answer has been read to its end
        let stream = self.stream.get_mut();
        stream.write_all(&out)?;
        stream.flush()?;
        loop {
            let first = self.line()?;
            if first.is_empty() {
                return Err(io::Error::new(io::ErrorKind::ConnectionAborted, "closed without an answer"));
            }
            let mut words = first.split_whitespace();
            let version = words.next().unwrap_or("");
            let status: u16 = words.next().and_then(|s| s.parse().ok()).filter(|_| version.starts_with("HTTP/")).ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "not an HTTP answer"))?;
            let mut headers = vec![];
            loop {
                let line = self.line()?;
                if line.trim().is_empty() {
                    break;
                }
                if let Some((k, v)) = line.split_once(':') {
                    headers.push((k.trim().to_ascii_lowercase(), v.trim().to_string()));
                }
                if headers.len() > 200 {
                    return Err(io::Error::new(io::ErrorKind::InvalidData, "too many headers"));
                }
            }
            if (100..200).contains(&status) {
                continue;
            }
            let get = |n: &str| headers.iter().find(|h| h.0 == n).map(|h| h.1.to_ascii_lowercase());
            let connection = get("connection").unwrap_or_default();
            let mut close = connection.contains("close") || (version == "HTTP/1.0" && !connection.contains("keep-alive"));
            let left = if status == 204 || status == 304 || method == "HEAD" {
                Left::Length(0)
            } else if get("transfer-encoding").is_some_and(|t| t.contains("chunked")) {
                Left::Chunk(0, false)
            } else if let Some(n) = get("content-length").and_then(|n| n.parse().ok()) {
                Left::Length(n)
            } else {
                close = true;
                Left::UntilClose
            };
            return Ok(Head { status, headers, left, close });
        }
    }

    fn line(&mut self) -> io::Result<String> {
        let mut line = Vec::new();
        (&mut self.stream).take(65_536).read_until(b'\n', &mut line)?;
        if !line.is_empty() && !line.ends_with(b"\n") {
            return Err(cut());
        }
        Ok(String::from_utf8_lossy(&line).trim_end_matches(['\r', '\n']).to_string())
    }

    /// The answer's body. Reading hands out whatever has arrived, without waiting for more.
    pub fn body<'a>(&'a mut self, head: &Head) -> BufReader<Body<'a>> {
        let mut body = Body { conn: self, left: head.left, close: head.close };
        body.ended();
        BufReader::new(body)
    }
}

fn cut() -> io::Error {
    io::Error::new(io::ErrorKind::UnexpectedEof, "the answer broke off")
}

#[derive(Clone, Copy)]
enum Left {
    Length(u64),
    /// bytes left of this chunk, and whether one came before
    Chunk(u64, bool),
    UntilClose,
    Nothing,
}

pub struct Head {
    pub status: u16,
    /// names in lower case
    pub headers: Vec<(String, String)>,
    left: Left,
    close: bool,
}

pub struct Body<'a> {
    conn: &'a mut Conn,
    left: Left,
    close: bool,
}
impl Body<'_> {
    fn ended(&mut self) {
        if matches!(self.left, Left::Length(0)) {
            self.left = Left::Nothing;
            self.conn.spent = self.close;
        }
    }
}
impl Read for Body<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if buf.is_empty() {
            return Ok(0);
        }
        if let Left::Chunk(0, started) = self.left {
            if started && !self.conn.line()?.is_empty() {
                return Err(cut());
            }
            let size = self.conn.line()?;
            let size = u64::from_str_radix(size.split(';').next().unwrap_or("").trim(), 16).map_err(|_| cut())?;
            if size == 0 {
                while !self.conn.line()?.is_empty() {}
                self.left = Left::Length(0);
                self.ended();
            } else {
                self.left = Left::Chunk(size, true);
            }
        }
        match self.left {
            Left::Nothing => Ok(0),
            Left::UntilClose => self.conn.stream.read(buf),
            Left::Length(n) | Left::Chunk(n, _) => {
                let most = buf.len().min(n.min(usize::MAX as u64) as usize);
                let got = self.conn.stream.read(&mut buf[..most])?;
                if got == 0 {
                    return Err(cut());
                }
                self.left = match self.left {
                    Left::Chunk(..) => Left::Chunk(n - got as u64, true),
                    _ => Left::Length(n - got as u64),
                };
                self.ended();
                Ok(got)
            }
        }
    }
}

/// One whole request on a connection of its own: (status, body).
pub fn fetch(method: &str, url: &str, headers: &[(&str, String)], body: &[u8], timeout: Duration) -> io::Result<(u16, Vec<u8>)> {
    let url = Url::parse(url)?;
    let mut conn = Conn::open(&url, timeout)?;
    let head = conn.request(method, if url.path.is_empty() { "/" } else { &url.path }, headers, body)?;
    let mut out = Vec::new();
    conn.body(&head).take(8_000_000).read_to_end(&mut out)?;
    Ok((head.status, out))
}

/// The name Python gives this kind of trouble, for messages people already know.
pub fn kind_of(e: &io::Error) -> &'static str {
    use io::ErrorKind as K;
    match e.kind() {
        K::TimedOut | K::WouldBlock => "TimeoutError",
        K::ConnectionRefused => "ConnectionRefusedError",
        K::ConnectionReset => "ConnectionResetError",
        K::ConnectionAborted => "RemoteDisconnected",
        K::UnexpectedEof => "IncompleteRead",
        K::NotFound => "gaierror",
        K::InvalidData => "SSLError",
        _ => "OSError",
    }
}

pub fn timed_out(e: &io::Error) -> bool {
    matches!(e.kind(), io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock)
}

/// urllib.parse.quote_plus
pub fn quote_plus(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'_' | b'.' | b'-' | b'~' => out.push(b as char),
            b' ' => out.push('+'),
            b => out += &format!("%{b:02X}"),
        }
    }
    out
}

/// urllib.parse.urlencode
pub fn urlencode<K: AsRef<str>, V: AsRef<str>>(fields: &[(K, V)]) -> String {
    fields.iter().map(|(k, v)| format!("{}={}", quote_plus(k.as_ref()), quote_plus(v.as_ref()))).collect::<Vec<_>>().join("&")
}

/// urllib.parse.parse_qsl: empty values are left out.
pub fn parse_qsl(query: &str) -> Vec<(String, String)> {
    fn unquote(s: &str) -> String {
        let b = s.as_bytes();
        let (mut out, mut i) = (Vec::with_capacity(b.len()), 0);
        while i < b.len() {
            let hex = (b[i] == b'%').then(|| b.get(i + 1..i + 3)).flatten().filter(|h| h.iter().all(u8::is_ascii_hexdigit));
            if let Some(byte) = hex.and_then(|h| std::str::from_utf8(h).ok()).and_then(|h| u8::from_str_radix(h, 16).ok()) {
                out.push(byte);
                i += 3;
            } else {
                out.push(if b[i] == b'+' { b' ' } else { b[i] });
                i += 1;
            }
        }
        String::from_utf8_lossy(&out).into_owned()
    }
    query.split('&').filter_map(|p| p.split_once('=')).filter(|p| !p.1.is_empty()).map(|(k, v)| (unquote(k), unquote(v))).collect()
}
