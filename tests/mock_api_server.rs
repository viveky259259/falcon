//! Integration test: the mock API server answers real HTTP requests on
//! localhost, passes unmatched ones through, and the `mock_api` MCP tool
//! drives it (server only; hooking an app needs a running Flutter app).

use falcon::doctor::Trust;
use falcon::mock_api::{MockRule, MockServer, ServerConfig};
use serde_json::{json, Value};
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::PathBuf;
use std::time::{Duration, Instant};

fn rules(v: Value) -> Vec<MockRule> {
    serde_json::from_value(v).unwrap()
}

fn config() -> ServerConfig {
    ServerConfig {
        host: "127.0.0.1".into(),
        port: 0,
        allow_remote: false,
        upstream: None,
        base_dir: PathBuf::from("."),
        echo: false,
    }
}

/// Send `raw` and read until the server closes. Returns (status, head, body).
fn send(addr: SocketAddr, raw: &str) -> (u16, String, String) {
    let mut s = TcpStream::connect(addr).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
    s.write_all(raw.as_bytes()).unwrap();
    let mut out = Vec::new();
    s.read_to_end(&mut out).unwrap();
    let text = String::from_utf8_lossy(&out).into_owned();
    let (head, body) = text.split_once("\r\n\r\n").unwrap_or((&text, ""));
    let status = head.split(' ').nth(1).unwrap().parse().unwrap();
    (status, head.to_string(), body.to_string())
}

/// A one-shot upstream that answers every request with `body`.
fn upstream(body: &'static str) -> SocketAddr {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { return };
            let mut buf = [0u8; 4096];
            let mut seen = Vec::new();
            while !seen.windows(4).any(|w| w == b"\r\n\r\n") {
                match stream.read(&mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => seen.extend_from_slice(&buf[..n]),
                }
            }
            let head = String::from_utf8_lossy(&seen).to_string();
            let echo = head.lines().next().unwrap_or("").to_string();
            let reply = format!(
                "HTTP/1.1 200 OK\r\nConnection: keep-alive\r\nX-Request-Line: {echo}\r\nContent-Length: {}\r\n\r\n{body}",
                body.len()
            );
            let _ = stream.write_all(reply.as_bytes());
        }
    });
    addr
}

#[test]
fn serves_mocks_and_passes_the_rest_through() {
    let server = MockServer::start(
        config(),
        rules(json!([
            {"id": "empty-orders", "method": "GET", "path": "/orders", "body": []},
            {"id": "page-2", "method": "GET", "path": "/orders", "host": "api.example.com", "query": {"page": "2"}, "body": {"items": [1, 2]}},
            {"id": "boom", "method": "POST", "path": "/orders", "status": 500, "body_text": "nope", "delay_ms": 150}
        ])),
    )
    .unwrap();
    let addr = server.addr();
    assert!(addr.ip().is_loopback());

    // Plain client (curl-style).
    let (status, head, body) = send(addr, "GET /orders HTTP/1.1\r\nHost: localhost\r\n\r\n");
    assert_eq!(status, 200, "{head}");
    assert_eq!(body, "[]");
    assert!(head.contains("X-Falcon-Mock: empty-orders"), "{head}");
    assert!(head.contains("Content-Type: application/json"), "{head}");
    assert!(head.contains("Connection: close"), "{head}");

    // As the app hook sends it: destination line first, https target.
    let (status, _, body) = send(
        addr,
        "FALCON-MOCK https api.example.com 443\r\nGET /orders?page=2 HTTP/1.1\r\nhost: api.example.com\r\n\r\n",
    );
    assert_eq!(status, 200);
    assert_eq!(body, r#"{"items":[1,2]}"#);

    // Status, body and delay.
    let started = Instant::now();
    let (status, _, body) = send(
        addr,
        "POST /orders HTTP/1.1\r\nHost: x\r\nContent-Length: 2\r\n\r\n{}",
    );
    assert_eq!(status, 500);
    assert_eq!(body, "nope");
    assert!(started.elapsed() >= Duration::from_millis(150));

    // Unmatched with no known destination: a clear 502.
    let (status, _, body) = send(addr, "GET /users HTTP/1.1\r\nHost: localhost\r\n\r\n");
    assert_eq!(status, 502);
    assert!(body.contains("no mock rule matched"), "{body}");

    // Unmatched with a destination: passed through, connection closed.
    let up = upstream("from upstream");
    let (status, head, body) = send(
        addr,
        &format!(
            "FALCON-MOCK http 127.0.0.1 {}\r\nGET /users?id=1&token=secret HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nConnection: keep-alive\r\n\r\n",
            up.port(),
            up.port()
        ),
    );
    assert_eq!(status, 200, "{head}");
    assert_eq!(body, "from upstream");
    assert!(
        head.contains("X-Request-Line: GET /users?id=1&token=secret HTTP/1.1"),
        "{head}"
    );
    assert!(
        head.contains("Connection: close") && !head.contains("keep-alive"),
        "{head}"
    );

    // A rule added at runtime overrides the earlier one.
    let id = server
        .add_rule(
            serde_json::from_value(json!({"method": "GET", "path": "/orders", "status": 503}))
                .unwrap(),
        )
        .unwrap();
    let (status, _, _) = send(addr, "GET /orders HTTP/1.1\r\nHost: localhost\r\n\r\n");
    assert_eq!(status, 503);

    let (seen, cursor) = server.observed(0, 100);
    assert_eq!(cursor, 6);
    let outcomes: Vec<_> = seen.iter().map(|o| (o.outcome, o.status)).collect();
    assert_eq!(
        outcomes,
        [
            ("mock", Some(200)),
            ("mock", Some(200)),
            ("mock", Some(500)),
            ("error", Some(502)),
            ("passthrough", Some(200)),
            ("mock", Some(503)),
        ]
    );
    assert_eq!(seen[1].host.as_deref(), Some("api.example.com"));
    assert_eq!(seen[1].scheme.as_deref(), Some("https"));
    assert_eq!(seen[4].query.as_deref(), Some("id=1&token=[redacted]"));
    assert_eq!(seen[5].rule.as_deref(), Some(id.as_str()));
    let (newer, _) = server.observed(4, 100);
    assert_eq!(newer.len(), 2);

    server.stop();
    assert!(TcpStream::connect_timeout(&addr, Duration::from_millis(500)).is_err());
}

#[test]
fn upstream_option_serves_plain_clients() {
    let up = upstream("relayed");
    let mut cfg = config();
    cfg.upstream = Some(
        falcon::mock_api::cli::parse_upstream(&format!("http://127.0.0.1:{}", up.port())).unwrap(),
    );
    let server = MockServer::start(cfg, vec![]).unwrap();
    let (status, _, body) = send(
        server.addr(),
        "GET /anything HTTP/1.1\r\nHost: localhost\r\n\r\n",
    );
    assert_eq!(status, 200);
    assert_eq!(body, "relayed");
}

#[test]
fn mcp_tool_runs_a_server_only_session() {
    let call = |v: Value| falcon::mcp::tools::execute_tool("mock_api", &v, Trust::Local);
    let started = call(json!({
        "action": "start",
        "hook_app": false,
        "rules": [{"method": "GET", "path": "/orders", "body": []}]
    }))
    .unwrap();
    let url = started["server"].as_str().unwrap().to_string();
    let addr: SocketAddr = url.trim_start_matches("http://").parse().unwrap();
    assert!(started["app"].is_null());

    let (status, _, body) = send(addr, "GET /orders HTTP/1.1\r\nHost: localhost\r\n\r\n");
    assert_eq!((status, body.as_str()), (200, "[]"));

    let added = call(
        json!({"action": "add_rule", "rule": {"id": "err", "path": "/orders", "status": 500}}),
    )
    .unwrap();
    assert_eq!(added["added"], "err");
    let (status, _, _) = send(addr, "GET /orders HTTP/1.1\r\nHost: localhost\r\n\r\n");
    assert_eq!(status, 500);

    let listed = call(json!({"action": "list"})).unwrap();
    assert_eq!(listed["rules"].as_array().unwrap().len(), 2);

    let seen = call(json!({"action": "observed", "since": 0})).unwrap();
    assert_eq!(seen["requests"].as_array().unwrap().len(), 2);
    assert_eq!(seen["next_cursor"], 2);

    let err = call(json!({"action": "add_rule", "rule": {"path": "no-slash"}})).unwrap_err();
    assert!(err.contains("must start with"), "{err}");

    let stopped = call(json!({"action": "stop"})).unwrap();
    assert_eq!(stopped["stopped"], true);
    assert!(TcpStream::connect_timeout(&addr, Duration::from_millis(500)).is_err());
    assert_eq!(call(json!({"action": "stop"})).unwrap()["stopped"], false);
    assert!(call(json!({"action": "observed"})).is_err());

    let err =
        falcon::mcp::tools::execute_tool("mock_api", &json!({"action": "list"}), Trust::Remote)
            .unwrap_err();
    assert!(err.contains("not permitted"), "{err}");
}
