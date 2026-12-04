//! Pass-through: send an unmatched request on to the real host and relay the
//! answer. HTTPS upstreams use the system trust store (via `native-tls`), so a
//! backend with a self-signed certificate fails here even if the app itself
//! would accept it.

use anyhow::{bail, Context, Result};
use std::io::{ErrorKind, Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use super::wire::{Request, Target};

const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
const READ_TIMEOUT: Duration = Duration::from_secs(60);
const PUMP_TICK: Duration = Duration::from_millis(20);
const MAX_RESPONSE_HEAD: usize = 64 * 1024;

/// Hop-by-hop headers that the relay sets itself.
const HOP_HEADERS: &[&str] = &[
    "connection",
    "keep-alive",
    "proxy-connection",
    "transfer-encoding",
    "content-length",
    "te",
];

enum Stream {
    Plain(TcpStream),
    Tls(Box<native_tls::TlsStream<TcpStream>>),
}

impl Stream {
    fn tcp(&self) -> &TcpStream {
        match self {
            Stream::Plain(s) => s,
            Stream::Tls(s) => s.get_ref(),
        }
    }
}

impl Read for Stream {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        match self {
            Stream::Plain(s) => s.read(buf),
            Stream::Tls(s) => s.read(buf),
        }
    }
}

impl Write for Stream {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        match self {
            Stream::Plain(s) => s.write(buf),
            Stream::Tls(s) => s.write(buf),
        }
    }
    fn flush(&mut self) -> std::io::Result<()> {
        match self {
            Stream::Plain(s) => s.flush(),
            Stream::Tls(s) => s.flush(),
        }
    }
}

fn connect(target: &Target) -> Result<Stream> {
    let addrs: Vec<_> = (target.host.as_str(), target.port)
        .to_socket_addrs()
        .with_context(|| format!("cannot resolve {}", target.host))?
        .collect();
    let mut last = None;
    let tcp = addrs
        .iter()
        .find_map(|a| match TcpStream::connect_timeout(a, CONNECT_TIMEOUT) {
            Ok(s) => Some(s),
            Err(e) => {
                last = Some(e);
                None
            }
        })
        .with_context(|| match &last {
            Some(e) => format!("cannot connect to {}:{}: {e}", target.host, target.port),
            None => format!("no address for {}", target.host),
        })?;
    tcp.set_read_timeout(Some(READ_TIMEOUT))?;
    tcp.set_write_timeout(Some(READ_TIMEOUT))?;
    if target.scheme == "https" {
        let connector = native_tls::TlsConnector::new()?;
        let tls = connector
            .connect(&target.host, tcp)
            .map_err(|e| anyhow::anyhow!("TLS to {} failed: {e}", target.host))?;
        Ok(Stream::Tls(Box::new(tls)))
    } else {
        Ok(Stream::Plain(tcp))
    }
}

/// The request as it goes upstream: origin form, one request per connection.
pub fn upstream_head(req: &Request, target: &Target) -> String {
    let mut head = format!("{} {} HTTP/1.1\r\n", req.method, req.origin_form());
    let mut has_host = false;
    for (k, v) in &req.headers {
        let lower = k.to_ascii_lowercase();
        if HOP_HEADERS.contains(&lower.as_str()) {
            continue;
        }
        has_host |= lower == "host";
        head.push_str(&format!("{k}: {v}\r\n"));
    }
    if !has_host {
        let default_port = if target.scheme == "https" { 443 } else { 80 };
        if target.port == default_port {
            head.push_str(&format!("Host: {}\r\n", target.host));
        } else {
            head.push_str(&format!("Host: {}:{}\r\n", target.host, target.port));
        }
    }
    if req.is_upgrade() {
        head.push_str("Connection: Upgrade\r\n");
    } else {
        head.push_str("Connection: close\r\n");
    }
    let sends_body = !req.body.is_empty()
        || req.header("content-length").is_some()
        || req.header("transfer-encoding").is_some();
    if sends_body {
        head.push_str(&format!("Content-Length: {}\r\n", req.body.len()));
    }
    head.push_str("\r\n");
    head
}

/// Rewrite the upstream response head so the client closes after it (or
/// keeps the upgrade). Returns the status and the new head.
pub fn rewrite_response_head(head: &str) -> Result<(u16, String)> {
    let mut lines = head.split("\r\n");
    let status_line = lines.next().unwrap_or_default();
    let status: u16 = status_line
        .split(' ')
        .nth(1)
        .and_then(|s| s.parse().ok())
        .context("upstream sent a malformed status line")?;
    let mut out = format!("{status_line}\r\n");
    for line in lines.filter(|l| !l.is_empty()) {
        let name = line
            .split(':')
            .next()
            .unwrap_or("")
            .trim()
            .to_ascii_lowercase();
        if matches!(
            name.as_str(),
            "connection" | "keep-alive" | "proxy-connection"
        ) {
            continue;
        }
        out.push_str(line);
        out.push_str("\r\n");
    }
    out.push_str(if status == 101 {
        "Connection: Upgrade\r\n\r\n"
    } else {
        "Connection: close\r\n\r\n"
    });
    Ok((status, out))
}

/// Forward `req` to `target` and relay the response to `client`. Returns
/// the upstream status. Upgrades (WebSockets) are relayed until either side
/// closes or `stop` is set.
pub fn forward(
    req: &Request,
    target: &Target,
    client: &mut TcpStream,
    stop: &AtomicBool,
) -> Result<u16> {
    let mut up = connect(target)?;
    up.write_all(upstream_head(req, target).as_bytes())?;
    up.write_all(&req.body)?;
    up.flush()?;

    let mut buf = Vec::new();
    let mut chunk = [0u8; 16 * 1024];
    let head_end = loop {
        if let Some(i) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break i + 4;
        }
        if buf.len() > MAX_RESPONSE_HEAD {
            bail!("upstream response head too large");
        }
        let n = up.read(&mut chunk).context("reading upstream response")?;
        if n == 0 {
            bail!("upstream closed before sending a response");
        }
        buf.extend_from_slice(&chunk[..n]);
    };
    let head = String::from_utf8_lossy(&buf[..head_end]).into_owned();
    let (status, head) = rewrite_response_head(&head)?;
    client.write_all(head.as_bytes())?;
    client.write_all(&buf[head_end..])?;
    if status == 101 {
        pump(client, &mut up, stop)?;
        return Ok(status);
    }
    loop {
        match up.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => client.write_all(&chunk[..n])?,
            // Some servers reset instead of closing after `Connection: close`.
            Err(e) if e.kind() == ErrorKind::ConnectionReset => break,
            Err(e) => return Err(e).context("reading upstream body"),
        }
    }
    client.flush()?;
    Ok(status)
}

/// Copy both ways until one side closes. Polls with short read timeouts
/// because a TLS stream cannot be split across threads.
fn pump(client: &mut TcpStream, up: &mut Stream, stop: &AtomicBool) -> Result<()> {
    client.set_read_timeout(Some(PUMP_TICK))?;
    up.tcp().set_read_timeout(Some(PUMP_TICK))?;
    let mut buf = [0u8; 16 * 1024];
    while !stop.load(Ordering::Relaxed) {
        match client.read(&mut buf) {
            Ok(0) => return Ok(()),
            Ok(n) => {
                up.write_all(&buf[..n])?;
                up.flush()?;
            }
            Err(e) if is_timeout(&e) => {}
            Err(e) => return Err(e.into()),
        }
        match up.read(&mut buf) {
            Ok(0) => return Ok(()),
            Ok(n) => {
                client.write_all(&buf[..n])?;
            }
            Err(e) if is_timeout(&e) => {}
            Err(e) => return Err(e.into()),
        }
    }
    Ok(())
}

fn is_timeout(e: &std::io::Error) -> bool {
    matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn req(raw: &str) -> Request {
        super::super::wire::read_request(&mut raw.as_bytes()).unwrap()
    }

    fn target(scheme: &str, port: u16) -> Target {
        Target {
            scheme: scheme.into(),
            host: "api.example.com".into(),
            port,
        }
    }

    #[test]
    fn upstream_head_forces_close_and_reframes_body() {
        let r = req("POST /x?y=1 HTTP/1.1\r\nHost: api.example.com\r\nConnection: keep-alive\r\nTransfer-Encoding: chunked\r\n\r\n3\r\nabc\r\n0\r\n\r\n");
        let head = upstream_head(&r, &target("https", 443));
        assert!(head.starts_with("POST /x?y=1 HTTP/1.1\r\n"), "{head}");
        assert!(head.contains("Connection: close\r\n"));
        assert!(head.contains("Content-Length: 3\r\n"));
        assert!(!head.to_ascii_lowercase().contains("keep-alive"));
        assert!(!head.to_ascii_lowercase().contains("transfer-encoding"));
    }

    #[test]
    fn upstream_head_adds_host_with_port_when_missing() {
        let r = req("GET http://api.example.com:8080/a HTTP/1.1\r\n\r\n");
        let head = upstream_head(&r, &target("http", 8080));
        assert!(head.starts_with("GET /a HTTP/1.1\r\n"), "{head}");
        assert!(head.contains("Host: api.example.com:8080\r\n"));
        assert!(!head.contains("Content-Length"));
    }

    #[test]
    fn response_head_is_rewritten_to_close() {
        let (status, head) =
            rewrite_response_head("HTTP/1.1 200 OK\r\nConnection: keep-alive\r\nKeep-Alive: timeout=5\r\nContent-Length: 2\r\n\r\n")
                .unwrap();
        assert_eq!(status, 200);
        assert_eq!(
            head,
            "HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\n"
        );
        let (status, head) = rewrite_response_head(
            "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n\r\n",
        )
        .unwrap();
        assert_eq!(status, 101);
        assert!(head.ends_with("Connection: Upgrade\r\n\r\n"));
        assert!(rewrite_response_head("garbage\r\n\r\n").is_err());
    }
}
