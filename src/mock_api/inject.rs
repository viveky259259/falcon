//! Point a running app's `dart:io` HTTP traffic at the mock server, with no
//! change to the app's code, by evaluating Dart in the app isolate over the
//! VM Service.
//!
//! How (verified against the Dart SDK 3.13 sources in `sdk/lib/_http`):
//! - Every `HttpClient` made with `HttpClient()` comes from
//!   `HttpOverrides.current.createHttpClient` when an override is set
//!   (`http.dart`, `HttpClient` factory). We install `HttpOverrides.global`
//!   whose `createHttpClient` returns a normal client with a
//!   `connectionFactory` set.
//! - Clients that already exist are found with `getInstances` on `_HttpClient`
//!   and get the same `connectionFactory`. A `_ConnectionTarget` keeps the
//!   factory it was created with, so pooled connections and targets made
//!   before the hook would bypass it. Each patched client's `findProxy`, which
//!   `_openUrl` calls before picking a target, is wrapped to first close idle
//!   connections of such stale targets and drop the empty ones. That also
//!   catches a connection that was still being opened when the hook went in.
//! - With a `connectionFactory`, `_ConnectionTarget.connect` uses the socket
//!   it returns as is, even for `https://` URLs on a direct connection (no TLS
//!   is layered on top; `http_impl.dart`). So the factory hands back a plain
//!   socket to the mock server and first writes `FALCON-MOCK <scheme> <host>
//!   <port>` so the server knows the real destination. No certificate is
//!   needed.
//! - The factory reads the mock address from the installed override on every
//!   connection. Once the override is removed (`uninstall`) it connects
//!   directly, using the client's own `SecurityContext` and
//!   `badCertificateCallback`. If the mock server is gone (Falcon exited
//!   without stopping) the connect fails and it also connects directly. The
//!   app cannot tell the mock server from another process that later listens
//!   on the same port, which would get the requests unencrypted; the port is
//!   a fresh one per run unless the caller picks it, and a restart of the
//!   app removes the hook.
//! - Our closures carry an extra named parameter `falconMockApi`, which is how
//!   later calls recognise them without keeping any state in the app.
//!
//! Limits: debug (JIT) builds only; only `dart:io` `HttpClient` traffic
//! (`package:http`'s `IOClient`, Dio's default adapter, `NetworkImage`,
//! `WebSocket`), not `cupertino_http`, `cronet_http`, Flutter web, or native
//! SDK networking; a hot restart creates a new isolate and drops the hook.

use anyhow::{bail, Context, Result};
use serde_json::{json, Value};

use crate::runtime::connection::VmServiceClient;

const HTTP_LIBRARY: &str = "dart:_http";
const MAX_CLIENTS: usize = 500;

/// Shared helpers: type tests for our closures, the per-client factory and
/// `patch`, which gives a client the factory and drops stale pooled targets.
const HELPERS: &str = r#"
  bool oursP(Object? f) => f is String Function(Uri, Map<String, String>?, {Object? falconMockApi});
  bool oursF(Object? f) => f is Future<ConnectionTask<Socket>> Function(Uri, String?, int?, {Object? falconMockApi});
  bool ours(Object? o) => o is _HttpOverridesScope && oursP(o._findProxyFromEnvironment);
  String? mockAddr() {
    final g = HttpOverrides._global;
    if (g is _HttpOverridesScope) {
      final p = g._findProxyFromEnvironment;
      if (p is String Function(Uri, Map<String, String>?, {Object? falconMockApi})) {
        return p(Uri(), null, falconMockApi: true);
      }
    }
    return null;
  }
  bool oursW(Object? f) => f is String Function(Uri, {Object? falconMockApi});
  void tidy(_HttpClient c) {
    final hooked = mockAddr() != null;
    bool stale(_ConnectionTarget t) => oursF(t.connectionFactory) != hooked;
    for (final t in c._connectionTargets.values.toList()) {
      if (stale(t)) {
        for (final conn in t._idle.toList()) conn.closeFromExternal();
      }
    }
    c._connectionTargets.removeWhere((k, t) => t.isEmpty && stale(t));
  }
  void wrapFindProxy(_HttpClient c) {
    final fp = c._findProxy;
    if (oursW(fp)) return;
    final kind = fp == null ? 'null' : fp == HttpClient.findProxyFromEnvironment ? 'default' : 'custom';
    c._findProxy = (Uri u, {Object? falconMockApi}) {
      if (falconMockApi != null) return kind;
      tidy(c);
      return fp == null ? 'DIRECT' : fp(u);
    };
  }
  void unwrapFindProxy(_HttpClient c) {
    final w = c._findProxy;
    if (w is String Function(Uri, {Object? falconMockApi})) {
      final kind = w(Uri(), falconMockApi: true);
      if (kind == 'default') c._findProxy = HttpClient.findProxyFromEnvironment;
      if (kind == 'null') c._findProxy = null;
    }
  }
  Future<ConnectionTask<Socket>> Function(Uri, String?, int?, {Object? falconMockApi}) factoryFor(_HttpClient client) {
    return (Uri u, String? ph, int? pp, {Object? falconMockApi}) {
      final secure = u.isScheme('https');
      final port = u.port;
      Future<Socket> direct() {
        if (ph != null && pp != null) return Socket.connect(ph, pp);
        if (!secure) return Socket.connect(u.host, port);
        final cb = client._badCertificateCallback;
        return SecureSocket.connect(u.host, port, context: client._context,
            onBadCertificate: cb == null ? null : (X509Certificate c) => cb(c, u.host, port));
      }
      final addr = ph == null ? mockAddr() : null;
      if (addr == null) return Future.value(ConnectionTask.fromSocket(direct(), () {}));
      final i = addr.lastIndexOf(':');
      final sock = Socket.connect(addr.substring(0, i), int.parse(addr.substring(i + 1)),
              timeout: const Duration(seconds: 2))
          .then<Socket>((s) {
        s.write('FALCON-MOCK ${u.scheme} ${u.host} $port\r\n');
        return s;
      }, onError: (Object _) => direct());
      return Future.value(ConnectionTask.fromSocket(sock, () {}));
    };
  }
  bool patch(Object? c) {
    if (c is! _HttpClient) return false;
    final f = c._connectionFactory;
    if (f != null && !oursF(f)) return false;
    if (f == null) c._connectionFactory = factoryFor(c);
    wrapFindProxy(c);
    tidy(c);
    return true;
  }
"#;

/// Install (or re-point) the hook. `__ADDR__` is the mock server address
/// as the app must dial it, `__CLIENTS__` the scope names of live clients.
const INSTALL: &str = r#"(() {
  __HELPERS__
  final g = HttpOverrides._global;
  final prev = ours(g) ? (g as _HttpOverridesScope)._previous : g;
  HttpOverrides.global = prev;
  final scope = _HttpOverridesScope((SecurityContext? ctx) {
    final client = prev != null ? prev.createHttpClient(ctx) : _HttpClient(ctx);
    patch(client);
    return client;
  }, (Uri u, Map<String, String>? e, {Object? falconMockApi}) {
    if (falconMockApi != null) return __ADDR__;
    return prev != null ? prev.findProxyFromEnvironment(u, e) : _HttpClient._findProxyFromEnvironment(u, e);
  });
  HttpOverrides.global = scope;
  var n = 0;
  for (final c in <Object?>[__CLIENTS__]) { if (patch(c)) n++; }
  return 'OK $n';
})()"#;

/// Remove the hook: restore the previous override and clear our factory.
const UNINSTALL: &str = r#"(() {
  __HELPERS__
  final g = HttpOverrides._global;
  var restored = false;
  if (g is _HttpOverridesScope && ours(g)) {
    HttpOverrides.global = g._previous;
    restored = true;
  }
  var n = 0;
  for (final c in <Object?>[__CLIENTS__]) {
    if (c is _HttpClient && oursF(c._connectionFactory)) {
      c._connectionFactory = null;
      tidy(c);
      unwrapFindProxy(c);
      n++;
    }
  }
  return 'OK $restored $n';
})()"#;

const PROBE: &str = r#"(() {
  __HELPERS__
  return '${ours(HttpOverrides._global)} ${Platform.operatingSystem}';
})()"#;

/// A single-quoted Dart string literal for `s` (escapes `\\`, `'`, `$` and
/// line breaks), for values spliced into evaluated Dart.
fn dart_str(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('\'');
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '\'' => out.push_str("\\'"),
            '$' => out.push_str("\\$"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            c => out.push(c),
        }
    }
    out.push('\'');
    out
}

/// The install expression for `addr` and `clients` scope names.
pub fn install_expression(addr: &str, clients: &[String]) -> String {
    INSTALL
        .replace("__HELPERS__", HELPERS)
        .replace("__ADDR__", &dart_str(addr))
        .replace("__CLIENTS__", &clients.join(", "))
}

pub fn uninstall_expression(clients: &[String]) -> String {
    UNINSTALL
        .replace("__HELPERS__", HELPERS)
        .replace("__CLIENTS__", &clients.join(", "))
}

/// What the app reported about the hook.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Probe {
    pub hooked: bool,
    /// `Platform.operatingSystem`: android, ios, macos, linux, windows.
    pub os: String,
}

/// Whether the hook is installed, and the app's OS.
pub async fn probe(client: &VmServiceClient) -> Result<Probe> {
    let lib = http_library(client).await?;
    let out = evaluate(client, &lib, &PROBE.replace("__HELPERS__", HELPERS), &[]).await?;
    let (hooked, os) = out.split_once(' ').context("unexpected probe result")?;
    Ok(Probe {
        hooked: hooked == "true",
        os: os.to_string(),
    })
}

/// Install the hook pointing at `addr` (`host:port` as seen from the app).
/// Returns how many existing clients were patched.
pub async fn install(client: &VmServiceClient, addr: &str) -> Result<usize> {
    let lib = http_library(client).await?;
    let (names, scope) = live_clients(client, &lib).await?;
    let out = evaluate(client, &lib, &install_expression(addr, &names), &scope).await?;
    parse_count(&out, 1)
}

/// Remove the hook. Returns (override restored, clients restored).
pub async fn uninstall(client: &VmServiceClient) -> Result<(bool, usize)> {
    let lib = http_library(client).await?;
    let (names, scope) = live_clients(client, &lib).await?;
    let out = evaluate(client, &lib, &uninstall_expression(&names), &scope).await?;
    let restored = out.split(' ').nth(1) == Some("true");
    Ok((restored, parse_count(&out, 2)?))
}

/// Flutter's expression compiler rejects multi-line expressions. The hook
/// has no line comments, so joining lines is safe.
fn one_line(expression: &str) -> String {
    expression
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

fn parse_count(out: &str, field: usize) -> Result<usize> {
    if !out.starts_with("OK") {
        bail!("unexpected result from the app: {out}");
    }
    out.split(' ')
        .nth(field)
        .and_then(|n| n.parse().ok())
        .with_context(|| format!("unexpected result from the app: {out}"))
}

async fn http_library(client: &VmServiceClient) -> Result<String> {
    let isolate = client.get_isolate().await?;
    isolate["libraries"]
        .as_array()
        .and_then(|libs| {
            libs.iter()
                .find(|l| l["uri"].as_str() == Some(HTTP_LIBRARY))
                .and_then(|l| l["id"].as_str())
        })
        .map(str::to_string)
        .context("dart:_http is not loaded in the app; is this a Dart VM (not web) debug app?")
}

/// Ids of live `_HttpClient` objects, as evaluate scope entries `c0`, `c1`...
async fn live_clients(
    client: &VmServiceClient,
    lib: &str,
) -> Result<(Vec<String>, Vec<(String, String)>)> {
    let library = client
        .call(
            "getObject",
            json!({ "isolateId": client.isolate_id, "objectId": lib }),
        )
        .await?;
    let class = library["classes"]
        .as_array()
        .and_then(|cs| {
            cs.iter()
                .find(|c| c["name"].as_str() == Some("_HttpClient"))
                .and_then(|c| c["id"].as_str())
        })
        .context("_HttpClient class not found in dart:_http")?
        .to_string();
    let instances = client
        .call(
            "getInstances",
            json!({ "isolateId": client.isolate_id, "objectId": class, "limit": MAX_CLIENTS }),
        )
        .await?;
    let scope: Vec<(String, String)> = instances["instances"]
        .as_array()
        .map(|list| {
            list.iter()
                .filter_map(|i| i["id"].as_str())
                .enumerate()
                .map(|(n, id)| (format!("c{n}"), id.to_string()))
                .collect()
        })
        .unwrap_or_default();
    let names = scope.iter().map(|(n, _)| n.clone()).collect();
    Ok((names, scope))
}

async fn evaluate(
    client: &VmServiceClient,
    lib: &str,
    expression: &str,
    scope: &[(String, String)],
) -> Result<String> {
    let scope: serde_json::Map<String, Value> = scope
        .iter()
        .map(|(k, v)| (k.clone(), Value::String(v.clone())))
        .collect();
    let resp = client
        .call(
            "evaluate",
            json!({
                "isolateId": client.isolate_id,
                "targetId": lib,
                "expression": one_line(expression),
                "scope": scope,
                "disableBreakpoints": true,
            }),
        )
        .await
        .map_err(|e| {
            let msg: String = e.to_string().chars().take(400).collect();
            if msg.contains("\"code\":113") {
                anyhow::anyhow!(
                    "the app could not compile the hook (mock_api needs a debug build): {msg}"
                )
            } else {
                anyhow::anyhow!("evaluating the hook failed (mock_api needs a debug build): {msg}")
            }
        })?;
    if resp["type"].as_str().is_some_and(|t| t.ends_with("Error")) {
        bail!(
            "the app threw while installing the hook: {}",
            resp["message"].as_str().unwrap_or("unknown error")
        );
    }
    Ok(resp["valueAsString"]
        .as_str()
        .unwrap_or_default()
        .to_string())
}

/// How long one `adb reverse` call may take before it is killed.
const ADB_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(15);

/// The `adb` arguments for adding or removing a reverse mapping of `port`.
fn adb_reverse_args(serial: Option<&str>, port: u16, remove: bool) -> Vec<String> {
    let mut args = Vec::new();
    if let Some(s) = serial {
        args.extend(["-s".to_string(), s.to_string()]);
    }
    args.push("reverse".to_string());
    if remove {
        args.extend(["--remove".to_string(), format!("tcp:{port}")]);
    } else {
        args.extend([format!("tcp:{port}"), format!("tcp:{port}")]);
    }
    args
}

/// `adb reverse tcp:port tcp:port`, so `127.0.0.1:port` on the Android
/// device reaches the mock server on this machine. Runs on a blocking thread
/// and is killed after [`ADB_TIMEOUT`], so a hung adb cannot stall the caller.
pub async fn adb_reverse(serial: Option<&str>, port: u16, remove: bool) -> Result<()> {
    use crate::runtime::native::{Runner, SystemRunner, Tools};
    let args = adb_reverse_args(serial, port, remove);
    let out = tokio::task::spawn_blocking(move || {
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        SystemRunner.run(&Tools::detect().adb, &args, ADB_TIMEOUT)
    })
    .await
    .context("adb thread failed")?
    .map_err(|e| anyhow::anyhow!("cannot run adb: {e}"))?;
    if !out.success() {
        bail!("adb reverse failed: {}", out.message());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dart_str_escapes_quotes_dollars_and_newlines() {
        assert_eq!(dart_str("it's $5\n\\"), r"'it\'s \$5\n\\'");
    }

    #[test]
    fn install_expression_fills_placeholders() {
        let e = install_expression("127.0.0.1:4321", &["c0".into(), "c1".into()]);
        assert!(e.contains("return '127.0.0.1:4321';"), "{e}");
        assert!(e.contains("<Object?>[c0, c1]"));
        assert!(!e.contains("__"), "unfilled placeholder in {e}");
        assert!(e.starts_with("(() {") && e.ends_with("})()"));
    }

    #[test]
    fn uninstall_expression_handles_no_clients() {
        let e = uninstall_expression(&[]);
        assert!(e.contains("<Object?>[]"));
        assert!(!e.contains("__"));
    }

    #[test]
    fn expressions_have_balanced_brackets() {
        for e in [
            install_expression("10.0.2.2:1", &[]),
            uninstall_expression(&[]),
            PROBE.replace("__HELPERS__", HELPERS),
        ] {
            for (open, close) in [('(', ')'), ('{', '}'), ('[', ']')] {
                assert_eq!(
                    e.matches(open).count(),
                    e.matches(close).count(),
                    "{open}{close} in {e}"
                );
            }
        }
    }

    #[test]
    fn expressions_are_sent_on_one_line_without_line_comments() {
        for e in [
            install_expression("127.0.0.1:1", &[]),
            uninstall_expression(&[]),
        ] {
            let line = one_line(&e);
            assert!(!line.contains('\n'));
            assert!(
                !line.contains("//"),
                "a line comment would swallow the rest"
            );
        }
    }

    #[test]
    fn adb_reverse_args_add_and_remove() {
        assert_eq!(
            adb_reverse_args(Some("emulator-5554"), 8787, false),
            ["-s", "emulator-5554", "reverse", "tcp:8787", "tcp:8787"]
        );
        assert_eq!(
            adb_reverse_args(None, 1, true),
            ["reverse", "--remove", "tcp:1"]
        );
    }

    #[test]
    fn counts_are_parsed() {
        assert_eq!(parse_count("OK 3", 1).unwrap(), 3);
        assert_eq!(parse_count("OK true 2", 2).unwrap(), 2);
        assert!(parse_count("nope", 1).is_err());
    }
}
