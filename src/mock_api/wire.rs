//! Reading one HTTP/1.1 request, plus the line the app hook sends first.
//!
//! The hook in the app opens a plain TCP connection to the mock server and,
//! before the app's `HttpClient` writes its request, sends
//! `FALCON-MOCK <scheme> <host> <port>\r\n` so the server knows where the
//! request was really going (the app speaks plain HTTP to us even for
//! `https://` URLs). Clients such as curl send no such line.

use anyhow::{anyhow, bail, Context, Result};
use std::io::Read;

use super::rules::RequestInfo;

pub const PREAMBLE: &str = "FALCON-MOCK ";
const MAX_HEAD_BYTES: usize = 64 * 1024;
pub const MAX_BODY_BYTES: usize = 16 * 1024 * 1024;

/// Where the app meant to send the request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    pub scheme: String,
    pub host: String,
    pub port: u16,
}

/// A parsed request. `body` is de-chunked.
#[derive(Debug, Clone, PartialEq)]
pub struct Request {
    pub target: Option<Target>,
    pub method: String,
    /// The request-target as sent: `/path?q` or `http://host/path?q`.
    pub uri: String,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl Request {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }

    /// Path and query, with an absolute-form target reduced to origin form.
    pub fn origin_form(&self) -> String {
        match url::Url::parse(&self.uri) {
            Ok(u) if self.uri.contains("://") => match u.query() {
                Some(q) => format!("{}?{}", u.path(), q),
                None => u.path().to_string(),
            },
            _ => self.uri.clone(),
        }
    }

    /// Where the request is going: the hook's line, an absolute-form target,
    /// else the Host header (scheme unknown, so `None`).
    pub fn destination(&self) -> Option<Target> {
        if let Some(t) = &self.target {
            return Some(t.clone());
        }
        if self.uri.contains("://") {
            let u = url::Url::parse(&self.uri).ok()?;
            return Some(Target {
                scheme: u.scheme().to_string(),
                host: u.host_str()?.to_string(),
                port: u.port_or_known_default()?,
            });
        }
        None
    }

    /// The fields rules match on.
    pub fn info(&self) -> RequestInfo {
        let origin = self.origin_form();
        let (path, query) = match origin.split_once('?') {
            Some((p, q)) => (p.to_string(), Some(q.to_string())),
            None => (origin, None),
        };
        let (host, port) = match self.destination() {
            Some(t) => (Some(t.host), Some(t.port)),
            None => match self.header("host").map(split_host_port) {
                Some((h, p)) => (Some(h), p),
                None => (None, None),
            },
        };
        RequestInfo {
            method: self.method.clone(),
            host,
            port,
            path,
            query,
        }
    }

    pub fn is_upgrade(&self) -> bool {
        self.header("upgrade").is_some()
    }
}

fn split_host_port(h: &str) -> (String, Option<u16>) {
    match h
        .rsplit_once(':')
        .map(|(host, port)| (host, port.parse::<u16>()))
    {
        Some((host, Ok(port))) => (host.to_string(), Some(port)),
        _ => (h.to_string(), None),
    }
}

/// Buffered input that lets the parser look ahead.
struct Input<'a, R: Read> {
    inner: &'a mut R,
    buf: Vec<u8>,
    pos: usize,
}

impl<R: Read> Input<'_, R> {
    fn fill(&mut self) -> Result<()> {
        let mut chunk = [0u8; 8192];
        let n = self.inner.read(&mut chunk).context("reading request")?;
        if n == 0 {
            bail!("connection closed mid-request");
        }
        self.buf.extend_from_slice(&chunk[..n]);
        Ok(())
    }

    /// The next CRLF-terminated line, without the CRLF.
    fn line(&mut self, limit: usize) -> Result<String> {
        loop {
            if let Some(i) = self.buf[self.pos..].windows(2).position(|w| w == b"\r\n") {
                let line = String::from_utf8(self.buf[self.pos..self.pos + i].to_vec())
                    .map_err(|_| anyhow!("request head is not UTF-8"))?;
                self.pos += i + 2;
                return Ok(line);
            }
            if self.buf.len() - self.pos > limit {
                bail!("request line or header too long");
            }
            self.fill()?;
        }
    }

    fn take(&mut self, n: usize) -> Result<Vec<u8>> {
        while self.buf.len() - self.pos < n {
            self.fill()?;
        }
        let out = self.buf[self.pos..self.pos + n].to_vec();
        self.pos += n;
        Ok(out)
    }
}

/// Read one request from `stream`.
pub fn read_request(stream: &mut impl Read) -> Result<Request> {
    let mut input = Input {
        inner: stream,
        buf: Vec::new(),
        pos: 0,
    };
    let mut first = input.line(MAX_HEAD_BYTES)?;
    let mut target = None;
    if let Some(rest) = first.strip_prefix(PREAMBLE) {
        target = Some(parse_preamble(rest)?);
        first = input.line(MAX_HEAD_BYTES)?;
    }
    let mut parts = first.split(' ');
    let (Some(method), Some(uri), Some(version)) = (parts.next(), parts.next(), parts.next())
    else {
        bail!("malformed request line");
    };
    if !super::rules::is_token(method) || !version.starts_with("HTTP/1.") {
        bail!("malformed request line");
    }
    let mut headers = Vec::new();
    let mut head_bytes = first.len();
    loop {
        let line = input.line(MAX_HEAD_BYTES)?;
        if line.is_empty() {
            break;
        }
        head_bytes += line.len() + 2;
        if head_bytes > MAX_HEAD_BYTES {
            bail!("request headers too large");
        }
        let (k, v) = line.split_once(':').context("malformed header")?;
        headers.push((k.trim().to_string(), v.trim().to_string()));
    }
    let mut req = Request {
        target,
        method: method.to_string(),
        uri: uri.to_string(),
        headers,
        body: Vec::new(),
    };
    let chunked = req
        .header("transfer-encoding")
        .is_some_and(|v| v.to_ascii_lowercase().contains("chunked"));
    if chunked {
        req.body = read_chunked(&mut input)?;
    } else if let Some(len) = req.header("content-length") {
        let len: usize = len.parse().context("invalid Content-Length")?;
        if len > MAX_BODY_BYTES {
            bail!("request body exceeds {MAX_BODY_BYTES} bytes");
        }
        req.body = input.take(len)?;
    }
    Ok(req)
}

fn parse_preamble(rest: &str) -> Result<Target> {
    let mut it = rest.split(' ');
    let (Some(scheme), Some(host), Some(port)) = (it.next(), it.next(), it.next()) else {
        bail!("malformed {PREAMBLE}line");
    };
    if !matches!(scheme, "http" | "https") || host.is_empty() {
        bail!("malformed {PREAMBLE}line");
    }
    Ok(Target {
        scheme: scheme.to_string(),
        host: host.to_string(),
        port: port.parse().context("malformed port")?,
    })
}

fn read_chunked<R: Read>(input: &mut Input<'_, R>) -> Result<Vec<u8>> {
    let mut body = Vec::new();
    loop {
        let line = input.line(1024)?;
        let size = line.split(';').next().unwrap_or("").trim();
        let size = usize::from_str_radix(size, 16).context("invalid chunk size")?;
        if size == 0 {
            // Trailers, then the blank line.
            while !input.line(MAX_HEAD_BYTES)?.is_empty() {}
            return Ok(body);
        }
        if body
            .len()
            .checked_add(size)
            .is_none_or(|n| n > MAX_BODY_BYTES)
        {
            bail!("request body exceeds {MAX_BODY_BYTES} bytes");
        }
        body.extend(input.take(size)?);
        if !input.line(2)?.is_empty() {
            bail!("malformed chunk");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(raw: &str) -> Request {
        read_request(&mut raw.as_bytes()).unwrap()
    }

    #[test]
    fn reads_preamble_and_origin_form_request() {
        let req = parse(
            "FALCON-MOCK https api.example.com 443\r\nGET /orders?page=2 HTTP/1.1\r\nhost: api.example.com\r\n\r\n",
        );
        assert_eq!(req.method, "GET");
        let info = req.info();
        assert_eq!(info.host.as_deref(), Some("api.example.com"));
        assert_eq!(info.port, Some(443));
        assert_eq!(info.path, "/orders");
        assert_eq!(info.query.as_deref(), Some("page=2"));
        assert_eq!(req.destination().unwrap().scheme, "https");
    }

    #[test]
    fn plain_request_uses_host_header() {
        let req =
            parse("POST /login HTTP/1.1\r\nHost: localhost:8080\r\nContent-Length: 5\r\n\r\nhello");
        assert_eq!(req.body, b"hello");
        let info = req.info();
        assert_eq!(info.host.as_deref(), Some("localhost"));
        assert_eq!(info.port, Some(8080));
        assert!(req.destination().is_none());
    }

    #[test]
    fn absolute_form_gives_destination() {
        let req = parse("GET http://example.com/a/b?x=1 HTTP/1.1\r\n\r\n");
        assert_eq!(req.origin_form(), "/a/b?x=1");
        let t = req.destination().unwrap();
        assert_eq!(
            (t.scheme.as_str(), t.host.as_str(), t.port),
            ("http", "example.com", 80)
        );
    }

    #[test]
    fn huge_chunk_size_is_refused_without_overflow() {
        let raw =
            "POST /x HTTP/1.1\r\nTransfer-Encoding: chunked\r\n\r\n1\r\na\r\nffffffffffffffff\r\n";
        let err = read_request(&mut raw.as_bytes()).unwrap_err();
        assert!(format!("{err:#}").contains("exceeds"), "{err:#}");
    }

    #[test]
    fn chunked_body_is_decoded() {
        let req = parse(
            "POST /x HTTP/1.1\r\nTransfer-Encoding: chunked\r\n\r\n5\r\nhello\r\n6;ext=1\r\n world\r\n0\r\n\r\n",
        );
        assert_eq!(req.body, b"hello world");
    }

    #[test]
    fn rejects_garbage_and_bad_preamble() {
        assert!(read_request(&mut "nonsense\r\n\r\n".as_bytes()).is_err());
        assert!(
            read_request(&mut "FALCON-MOCK ftp h 1\r\nGET / HTTP/1.1\r\n\r\n".as_bytes()).is_err()
        );
        assert!(read_request(
            &mut "GET / HTTP/1.1\r\nContent-Length: 99999999999\r\n\r\n".as_bytes()
        )
        .is_err());
        assert!(
            read_request(&mut "GET / HTTP/1.1\r\nContent-Length: 10\r\n\r\nshort".as_bytes())
                .is_err()
        );
    }

    #[test]
    fn ipv6_host_header() {
        assert_eq!(
            split_host_port("[::1]:8080"),
            ("[::1]".to_string(), Some(8080))
        );
        assert_eq!(
            split_host_port("example.com"),
            ("example.com".to_string(), None)
        );
    }
}
