//! The mock HTTP server: answers requests that match a rule, passes the rest
//! through to the real host, and keeps a short log of what it saw.
//!
//! Plain blocking sockets with a thread per connection, like `crate::api`.
//! Every response closes its connection, so the app opens a fresh one per
//! request and rule changes apply immediately.

use anyhow::{bail, Context, Result};
use serde::Serialize;
use std::collections::VecDeque;
use std::net::{IpAddr, SocketAddr, TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::JoinHandle;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use super::response::{build_response, error_response, write_response};
use super::rules::{MockRule, RuleSet};
use super::wire::{read_request, Request, Target};

const CLIENT_TIMEOUT: Duration = Duration::from_secs(30);
const MAX_CONNECTIONS: usize = 64;
const MAX_OBSERVED: usize = 500;

/// How to run the server.
#[derive(Debug, Clone)]
pub struct ServerConfig {
    pub host: String,
    /// 0 picks a free port.
    pub port: u16,
    /// Allow a non-loopback `host`.
    pub allow_remote: bool,
    /// Where unmatched requests go when the client did not say (plain
    /// clients such as curl). The app hook always says.
    pub upstream: Option<Target>,
    /// Directory relative `body_file` paths resolve against.
    pub base_dir: PathBuf,
    /// Print one line per request to stderr (CLI use).
    pub echo: bool,
}

/// One request the server saw. Query values whose names look secret are
/// redacted, and no headers or bodies are kept.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Observed {
    pub seq: u64,
    pub at_unix_ms: u128,
    pub method: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scheme: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub host: Option<String>,
    pub path: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub query: Option<String>,
    /// `mock`, `passthrough` or `error`.
    pub outcome: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rule: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status: Option<u16>,
    pub duration_ms: u128,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

struct Shared {
    rules: Mutex<RuleSet>,
    observed: Mutex<(u64, VecDeque<Observed>)>,
    config: ServerConfig,
    addr: SocketAddr,
    stop: AtomicBool,
    active: AtomicUsize,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// A running mock server. Dropping it stops it.
pub struct MockServer {
    shared: Arc<Shared>,
    accept: Option<JoinHandle<()>>,
}

/// Whether `host` names the loopback interface.
pub fn is_loopback_host(host: &str) -> bool {
    host.eq_ignore_ascii_case("localhost")
        || host
            .trim_start_matches('[')
            .trim_end_matches(']')
            .parse::<IpAddr>()
            .is_ok_and(|ip| ip.is_loopback())
}

impl MockServer {
    /// Bind and start serving `rules`.
    pub fn start(config: ServerConfig, rules: Vec<MockRule>) -> Result<Self> {
        if !is_loopback_host(&config.host) && !config.allow_remote {
            bail!(
                "refusing to bind the mock server to non-loopback host `{}`; \
                 pass --allow-remote if other machines must reach it",
                config.host
            );
        }
        let mut set = RuleSet::default();
        set.replace_all(rules, &config.base_dir)?;
        let listener = TcpListener::bind((config.host.as_str(), config.port))
            .with_context(|| format!("cannot bind {}:{}", config.host, config.port))?;
        let addr = listener.local_addr()?;
        let shared = Arc::new(Shared {
            rules: Mutex::new(set),
            observed: Mutex::new((0, VecDeque::new())),
            config,
            addr,
            stop: AtomicBool::new(false),
            active: AtomicUsize::new(0),
        });
        let accept_shared = shared.clone();
        let accept = std::thread::Builder::new()
            .name("falcon-mock-accept".into())
            .spawn(move || accept_loop(listener, accept_shared))?;
        Ok(Self {
            shared,
            accept: Some(accept),
        })
    }

    pub fn addr(&self) -> SocketAddr {
        self.shared.addr
    }

    pub fn base_dir(&self) -> PathBuf {
        self.shared.config.base_dir.clone()
    }

    /// Add or replace (same id) a rule. Returns its id.
    pub fn add_rule(&self, rule: MockRule) -> Result<String> {
        lock(&self.shared.rules).add(rule, &self.shared.config.base_dir)
    }

    /// Replace every rule.
    pub fn set_rules(&self, rules: Vec<MockRule>) -> Result<()> {
        lock(&self.shared.rules).replace_all(rules, &self.shared.config.base_dir)
    }

    pub fn rules(&self) -> Vec<MockRule> {
        lock(&self.shared.rules).rules().to_vec()
    }

    /// Requests seen after `since` (a `seq`), at most `limit` of the newest,
    /// plus the cursor to pass next time.
    pub fn observed(&self, since: u64, limit: usize) -> (Vec<Observed>, u64) {
        let guard = lock(&self.shared.observed);
        let items: Vec<Observed> = guard.1.iter().filter(|o| o.seq > since).cloned().collect();
        let skip = items.len().saturating_sub(limit);
        (items.into_iter().skip(skip).collect(), guard.0)
    }

    /// Stop accepting and wait for the accept thread.
    pub fn stop(mut self) {
        self.shutdown();
    }

    fn shutdown(&mut self) {
        if self.accept.is_none() {
            return;
        }
        self.shared.stop.store(true, Ordering::SeqCst);
        // Wake the blocking accept.
        let _ = TcpStream::connect_timeout(&wake_addr(self.shared.addr), Duration::from_secs(1));
        if let Some(handle) = self.accept.take() {
            let _ = handle.join();
        }
    }
}

impl Drop for MockServer {
    fn drop(&mut self) {
        self.shutdown();
    }
}

/// The address to connect to to reach a listener bound to `addr`.
fn wake_addr(addr: SocketAddr) -> SocketAddr {
    let ip = match addr.ip() {
        IpAddr::V4(v4) if v4.is_unspecified() => IpAddr::from([127, 0, 0, 1]),
        IpAddr::V6(v6) if v6.is_unspecified() => IpAddr::from([0u16, 0, 0, 0, 0, 0, 0, 1]),
        ip => ip,
    };
    SocketAddr::new(ip, addr.port())
}

fn accept_loop(listener: TcpListener, shared: Arc<Shared>) {
    for stream in listener.incoming() {
        if shared.stop.load(Ordering::SeqCst) {
            return;
        }
        let Ok(stream) = stream else { continue };
        if shared.active.fetch_add(1, Ordering::SeqCst) >= MAX_CONNECTIONS {
            shared.active.fetch_sub(1, Ordering::SeqCst);
            let mut stream = stream;
            let _ = write_response(
                &mut stream,
                &error_response(503, "too many connections"),
                false,
            );
            continue;
        }
        // The slot is released when the guard drops: after `handle` returns,
        // if it panics, or with the closure if the thread cannot start.
        let slot = Slot(shared.clone());
        let _ = std::thread::Builder::new()
            .name("falcon-mock-conn".into())
            .spawn(move || {
                handle(stream, &slot.0);
                drop(slot);
            });
    }
}

/// One of the [`MAX_CONNECTIONS`] connection slots, given back on drop.
struct Slot(Arc<Shared>);

impl Drop for Slot {
    fn drop(&mut self) {
        self.0.active.fetch_sub(1, Ordering::SeqCst);
    }
}

fn handle(mut stream: TcpStream, shared: &Shared) {
    let started = Instant::now();
    let _ = stream.set_read_timeout(Some(CLIENT_TIMEOUT));
    let _ = stream.set_write_timeout(Some(CLIENT_TIMEOUT));
    let req = match read_request(&mut stream) {
        Ok(r) => r,
        Err(e) => {
            // A bare connect (e.g. the shutdown wake-up) sends nothing.
            if !shared.stop.load(Ordering::SeqCst) {
                let _ = write_response(&mut stream, &error_response(400, &format!("{e:#}")), false);
            }
            return;
        }
    };
    let mut entry = observed_entry(&req);
    let rule = lock(&shared.rules).find(&req.info()).cloned();
    match rule {
        Some(rule) => {
            entry.outcome = "mock";
            entry.rule = rule.id.clone();
            if rule.delay_ms > 0 {
                std::thread::sleep(Duration::from_millis(rule.delay_ms));
            }
            let resp = build_response(&rule, &shared.config.base_dir)
                .unwrap_or_else(|e| error_response(500, &format!("{e:#}")));
            entry.status = Some(resp.status);
            if let Err(e) = write_response(&mut stream, &resp, req.method == "HEAD") {
                entry.error = Some(format!("{e:#}"));
            }
        }
        None => pass_through(&req, &mut stream, shared, &mut entry),
    }
    entry.duration_ms = started.elapsed().as_millis();
    record(shared, entry);
}

fn pass_through(req: &Request, stream: &mut TcpStream, shared: &Shared, entry: &mut Observed) {
    let Some(target) = req.destination().or_else(|| shared.config.upstream.clone()) else {
        entry.outcome = "error";
        entry.status = Some(502);
        let msg = "no mock rule matched and the real host is unknown; add a rule, or start the \
                   server with an upstream";
        entry.error = Some(msg.to_string());
        let _ = write_response(stream, &error_response(502, msg), false);
        return;
    };
    entry.scheme = Some(target.scheme.clone());
    entry.host.get_or_insert_with(|| target.host.clone());
    if is_loopback_host(&target.host) && target.port == shared.addr.port() {
        entry.outcome = "error";
        entry.status = Some(508);
        let msg = "the request points back at the mock server";
        entry.error = Some(msg.to_string());
        let _ = write_response(stream, &error_response(508, msg), false);
        return;
    }
    entry.outcome = "passthrough";
    match super::upstream::forward(req, &target, stream, &shared.stop) {
        Ok(status) => entry.status = Some(status),
        Err(e) => {
            let msg = format!("{e:#}");
            entry.status = Some(502);
            entry.error = Some(msg.clone());
            // Only useful if nothing was written yet; harmless otherwise.
            let _ = write_response(stream, &error_response(502, &msg), false);
        }
    }
}

fn observed_entry(req: &Request) -> Observed {
    let info = req.info();
    Observed {
        seq: 0,
        at_unix_ms: SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or_default(),
        method: req.method.clone(),
        scheme: req.destination().map(|t| t.scheme),
        host: info.host,
        path: info.path,
        query: info.query.as_deref().map(redact_query),
        outcome: "error",
        rule: None,
        status: None,
        duration_ms: 0,
        error: None,
    }
}

fn record(shared: &Shared, mut entry: Observed) {
    if shared.config.echo {
        eprintln!(
            "  {} {}{} -> {} ({}{})",
            entry.method,
            entry.host.as_deref().unwrap_or(""),
            entry.path,
            entry
                .status
                .map(|s| s.to_string())
                .unwrap_or_else(|| "-".into()),
            entry.outcome,
            entry
                .rule
                .as_deref()
                .map(|r| format!(" {r}"))
                .unwrap_or_default(),
        );
    }
    let mut guard = lock(&shared.observed);
    guard.0 += 1;
    entry.seq = guard.0;
    guard.1.push_back(entry);
    while guard.1.len() > MAX_OBSERVED {
        guard.1.pop_front();
    }
}

/// Replace the values of query parameters whose names suggest a secret.
pub fn redact_query(query: &str) -> String {
    const SECRET: &[&str] = &[
        "token",
        "key",
        "secret",
        "password",
        "passwd",
        "auth",
        "session",
        "signature",
        "credential",
    ];
    query
        .split('&')
        .map(|pair| match pair.split_once('=') {
            Some((k, _)) if SECRET.iter().any(|s| k.to_ascii_lowercase().contains(s)) => {
                format!("{k}=[redacted]")
            }
            _ => pair.to_string(),
        })
        .collect::<Vec<_>>()
        .join("&")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loopback_detection() {
        for h in ["127.0.0.1", "localhost", "::1", "[::1]", "127.0.0.2"] {
            assert!(is_loopback_host(h), "{h}");
        }
        for h in ["0.0.0.0", "192.168.1.2", "example.com", "::"] {
            assert!(!is_loopback_host(h), "{h}");
        }
    }

    #[test]
    fn refuses_non_loopback_without_allow_remote() {
        let config = ServerConfig {
            host: "0.0.0.0".into(),
            port: 0,
            allow_remote: false,
            upstream: None,
            base_dir: PathBuf::from("."),
            echo: false,
        };
        let err = MockServer::start(config, vec![]).err().unwrap();
        assert!(err.to_string().contains("non-loopback"), "{err}");
    }

    #[test]
    fn secrets_in_queries_are_redacted() {
        assert_eq!(
            redact_query("page=2&api_key=abc&access_token=xyz&q=shoes"),
            "page=2&api_key=[redacted]&access_token=[redacted]&q=shoes"
        );
    }
}
