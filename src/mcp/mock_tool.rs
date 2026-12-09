//! The `mock_api` MCP tool: fake backend responses in the running app with
//! no code changes. See `crate::mock_api` for how the app is hooked.
//!
//! One mock server per MCP server process. `stop`, `stop_app` (for the app it
//! hooked) and the MCP server exiting all unhook the app and stop it. If
//! Falcon dies without stopping, the hook stays in the app until it restarts:
//! while nothing listens on the port the app connects directly again, but a
//! process that later listens there would get its requests unencrypted.

use serde::Deserialize;
use serde_json::{json, Value};
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard};

use super::runtime_tools::{refuse_remote, resolve_target, run_async, runtime_schema};
use super::tools::ToolDefinition;
use crate::doctor::Trust;
use crate::mock_api::app_hook::{hook_app, is_hooked, unhook_app, AppHook};
use crate::mock_api::{load_rules_file, MockRule, MockServer, ServerConfig};

pub const ACTIONS: &[&str] = &["start", "add_rule", "list", "observed", "stop"];
const HOOK_DEADLINE_SECS: u64 = 60;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct MockArgs {
    action: String,
    #[serde(default)]
    attach: Option<String>,
    #[serde(default)]
    path: Option<String>,
    #[serde(default)]
    rules: Option<Vec<MockRule>>,
    #[serde(default)]
    rules_file: Option<String>,
    #[serde(default)]
    rule: Option<MockRule>,
    #[serde(default)]
    port: Option<u16>,
    #[serde(default = "yes")]
    hook_app: bool,
    #[serde(default)]
    since: u64,
    #[serde(default = "default_limit")]
    limit: usize,
}

fn yes() -> bool {
    true
}

fn default_limit() -> usize {
    100
}

struct Session {
    server: MockServer,
    hook: Option<AppHook>,
}

static SESSION: Mutex<Option<Session>> = Mutex::new(None);

fn session() -> MutexGuard<'static, Option<Session>> {
    SESSION.lock().unwrap_or_else(|e| e.into_inner())
}

pub const DESCRIPTION: &str = "Fake backend responses in the running app without changing its code, e.g. make GET /orders return an empty list, 500 items or a 500 error. action=start runs a mock server on 127.0.0.1 with `rules` (method + path pattern, optional host and query -> status, headers, body / body_text / body_file, delay_ms) and hooks the app's dart:io HttpClient, http and https alike; requests no rule matches pass through to the real host. add_rule adds a rule, or replaces the one with the same id; the last matching rule wins. list shows the rules and whether the hook is still in place. observed lists requests seen (method, host, path, outcome, status; no headers or bodies). stop unhooks the app and stops the server; stop_app and exiting the MCP server do this too. Debug builds on desktop, the iOS simulator and Android (adb reverse; if that fails, only an emulator-* device works, via 10.0.2.2). Not supported: Flutter web, a physical iPhone, cupertino_http, cronet_http or other native HTTP stacks. A hot restart removes the hook; call start again.";

fn rule_schema(description: &str) -> Value {
    json!({
        "type": "object",
        "additionalProperties": false,
        "description": description,
        "required": ["path"],
        "properties": {
            "id": { "type": "string", "description": "Name for the rule; a rule with an existing id replaces it" },
            "method": { "type": "string", "default": "*", "description": "GET, POST, ... or * for any" },
            "path": { "type": "string", "description": "/orders, /orders/* or /orders/:id (one segment), /api/** (any rest)" },
            "host": { "type": "string", "description": "Only this host, e.g. api.example.com or *.example.com" },
            "query": { "type": "object", "additionalProperties": { "type": "string" }, "description": "Query parameters that must be present; \"*\" means any value" },
            "status": { "type": "integer", "default": 200 },
            "headers": { "type": "object", "additionalProperties": { "type": "string" } },
            "body": { "description": "JSON body (any JSON value), sent as application/json" },
            "body_text": { "type": "string", "description": "Raw text body" },
            "body_file": { "type": "string", "description": "File to send as the body; relative to the project directory" },
            "delay_ms": { "type": "integer", "default": 0, "description": "Wait before answering (max 60000)" }
        }
    })
}

pub fn definition() -> ToolDefinition {
    ToolDefinition {
        name: "mock_api".to_string(),
        description: DESCRIPTION.to_string(),
        input_schema: runtime_schema(
            json!({
                "action": { "type": "string", "enum": ACTIONS, "description": "What to do" },
                "rules": { "type": "array", "items": rule_schema("A mocked route"), "description": "start: the rules (replaces any current ones)" },
                "rules_file": { "type": "string", "description": "start: YAML or JSON file of rules, loaded before `rules`" },
                "rule": rule_schema("add_rule: the rule to add"),
                "port": { "type": "integer", "description": "start: port for the mock server; default a free one" },
                "hook_app": { "type": "boolean", "default": true, "description": "start: hook the running app. false only runs the server, for clients you point at it yourself" },
                "since": { "type": "integer", "default": 0, "description": "observed: cursor from a previous call's next_cursor" },
                "limit": { "type": "integer", "default": 100, "description": "observed: most requests to return (the newest)" }
            }),
            &["action"],
        ),
    }
}

pub fn execute(args: &Value, trust: Trust) -> Result<Value, String> {
    refuse_remote(trust, "mock_api")?;
    let a: MockArgs = serde_json::from_value(args.clone())
        .map_err(|e| format!("Invalid mock_api arguments: {}", e))?;
    match a.action.as_str() {
        "start" => start(&a),
        "add_rule" => add_rule(&a),
        "list" => Ok(list()),
        "observed" => observed(&a),
        "stop" => Ok(stop()),
        other => Err(format!(
            "Unknown action '{other}': use one of {}",
            ACTIONS.join(", ")
        )),
    }
}

/// Directory that relative `rules_file` and `body_file` paths resolve against.
fn base_dir(a: &MockArgs) -> PathBuf {
    a.path
        .as_deref()
        .map(PathBuf::from)
        .or_else(super::app_session::current_project)
        .unwrap_or_else(|| PathBuf::from("."))
}

fn collect_rules(a: &MockArgs, base: &std::path::Path) -> Result<Vec<MockRule>, String> {
    let mut rules = Vec::new();
    if let Some(file) = &a.rules_file {
        let path = crate::mock_api::rules::resolve(base, std::path::Path::new(file));
        rules.extend(load_rules_file(&path).map_err(|e| format!("{e:#}"))?);
    }
    rules.extend(a.rules.clone().unwrap_or_default());
    Ok(rules)
}

fn start(a: &MockArgs) -> Result<Value, String> {
    if a.rule.is_some() {
        return Err("start takes `rules` (a list); use add_rule for a single `rule`".to_string());
    }
    let base = base_dir(a);
    let rules = collect_rules(a, &base)?;
    let target = if a.hook_app {
        let (uri, _) = resolve_target(a.attach.as_deref(), a.path.as_deref())
            .map_err(|e| format!("{e}. Or pass hook_app: false to run only the server"))?;
        let device = match a.attach {
            None => super::app_session::current_device(),
            Some(_) => None,
        };
        Some((uri, device))
    } else {
        None
    };

    let mut guard = session();
    let restarted = guard.is_some();
    if let Some(s) = guard.as_ref() {
        s.server.set_rules(rules).map_err(|e| format!("{e:#}"))?;
    } else {
        let config = ServerConfig {
            host: "127.0.0.1".to_string(),
            port: a.port.unwrap_or(0),
            allow_remote: false,
            upstream: None,
            base_dir: base,
            echo: false,
        };
        let server = MockServer::start(config, rules).map_err(|e| format!("{e:#}"))?;
        *guard = Some(Session { server, hook: None });
    }
    let Some(s) = guard.as_mut() else {
        return Err("mock server state lost".to_string());
    };
    let port = s.server.addr().port();
    if let Some((uri, device)) = target {
        // Re-hooking a different app: unhook the old one first. The same app
        // keeps its hook record until the new hook is in, so a failed
        // re-hook still leaves `stop` something to undo.
        if let Some(old) = take_if_other_app(&mut s.hook, &uri) {
            let _ = run_async("mock_api unhook", HOOK_DEADLINE_SECS, async {
                Ok(unhook_app(&old, port).await)
            });
        }
        match run_async(
            "mock_api start",
            HOOK_DEADLINE_SECS,
            hook_app(&uri, port, device.as_deref()),
        ) {
            Ok(hook) => s.hook = Some(hook),
            Err(e) => {
                if !restarted {
                    if let Some(s) = guard.take() {
                        s.server.stop();
                    }
                }
                return Err(e);
            }
        }
    }
    let mut out = status_json(s);
    out["restarted"] = json!(restarted);
    out["next"] = json!(match s.hook {
        Some(_) => "Use the app (interact, reload or a fresh screen) to trigger requests, then screenshot or widget_tree to see the result; observed lists what the app requested.",
        None => "Point a client at the server address yourself, or call start again without hook_app: false.",
    });
    Ok(out)
}

/// Take the current hook only when it belongs to an app other than `uri`.
fn take_if_other_app(hook: &mut Option<AppHook>, uri: &str) -> Option<AppHook> {
    if hook.as_ref().is_some_and(|h| h.vm_service_uri != uri) {
        hook.take()
    } else {
        None
    }
}

fn status_json(s: &Session) -> Value {
    json!({
        "running": true,
        "server": format!("http://{}", s.server.addr()),
        "rules": s.server.rules(),
        "app": s.hook,
    })
}

fn add_rule(a: &MockArgs) -> Result<Value, String> {
    let rule = a.rule.clone().ok_or("add_rule needs `rule`")?;
    let guard = session();
    let s = guard
        .as_ref()
        .ok_or("No mock server is running: call mock_api with action start first")?;
    let id = s.server.add_rule(rule).map_err(|e| format!("{e:#}"))?;
    Ok(json!({ "added": id, "rules": s.server.rules() }))
}

fn list() -> Value {
    let guard = session();
    let Some(s) = guard.as_ref() else {
        return json!({ "running": false });
    };
    let mut out = status_json(s);
    if let Some(hook) = &s.hook {
        out["hook_in_place"] = match run_async("mock_api list", 15, is_hooked(&hook.vm_service_uri))
        {
            Ok(true) => json!(true),
            Ok(false) => json!("no: the app was hot restarted or restarted; call start again"),
            Err(e) => json!(format!("unknown: {e}")),
        };
    }
    out
}

fn observed(a: &MockArgs) -> Result<Value, String> {
    let guard = session();
    let s = guard
        .as_ref()
        .ok_or("No mock server is running: call mock_api with action start first")?;
    let (requests, cursor) = s.server.observed(a.since, a.limit.clamp(1, 500));
    Ok(json!({ "requests": requests, "next_cursor": cursor }))
}

/// Unhook the app and stop the server.
pub fn stop() -> Value {
    let Some(s) = session().take() else {
        return json!({ "stopped": false, "reason": "no mock server is running" });
    };
    let port = s.server.addr().port();
    let unhooked = s.hook.as_ref().map(|hook| {
        run_async("mock_api stop", HOOK_DEADLINE_SECS, async {
            Ok(unhook_app(hook, port).await)
        })
        .map(|u| json!(u))
        .unwrap_or_else(|e| json!({ "warnings": [e] }))
    });
    s.server.stop();
    json!({ "stopped": true, "app": unhooked })
}

/// Called before `stop_app` stops the app at `uri`: stop a mock hooked to it.
pub fn on_app_stopping(uri: Option<&str>) {
    let hooked_here = session()
        .as_ref()
        .and_then(|s| s.hook.as_ref())
        .is_some_and(|h| Some(h.vm_service_uri.as_str()) == uri);
    if hooked_here {
        stop();
    }
}

/// Called when the MCP server exits.
pub fn shutdown() {
    if session().is_some() {
        stop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refused_remotely() {
        let err = execute(&json!({"action": "list"}), Trust::Remote).unwrap_err();
        assert!(err.contains("not permitted"), "{err}");
    }

    #[test]
    fn rejects_unknown_fields_and_actions() {
        let err = execute(&json!({"action": "list", "bogus": 1}), Trust::Local).unwrap_err();
        assert!(err.contains("bogus"), "{err}");
        let err = execute(&json!({"action": "explode"}), Trust::Local).unwrap_err();
        assert!(err.contains("Unknown action"), "{err}");
        let err = execute(&json!({}), Trust::Local).unwrap_err();
        assert!(err.contains("action"), "{err}");
    }

    #[test]
    fn rule_fields_are_validated_by_serde() {
        let err = execute(
            &json!({"action": "add_rule", "rule": {"path": "/a", "staus": 1}}),
            Trust::Local,
        )
        .unwrap_err();
        assert!(err.contains("staus"), "{err}");
    }

    #[test]
    fn start_requires_list_and_an_app_unless_server_only() {
        let err = execute(
            &json!({"action": "start", "rule": {"path": "/a"}}),
            Trust::Local,
        )
        .unwrap_err();
        assert!(err.contains("add_rule"), "{err}");
        // No run_app session and no attach: explains how to proceed.
        let err = execute(
            &json!({"action": "start", "rules": [{"path": "/a"}], "path": "/nonexistent"}),
            Trust::Local,
        )
        .unwrap_err();
        assert!(err.contains("hook_app"), "{err}");
    }

    #[test]
    fn collects_rules_from_file_then_inline() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("r.yaml"), "- path: /from-file\n").unwrap();
        let a: MockArgs = serde_json::from_value(json!({
            "action": "start",
            "rules_file": "r.yaml",
            "rules": [{"path": "/inline", "status": 500}]
        }))
        .unwrap();
        let rules = collect_rules(&a, dir.path()).unwrap();
        let paths: Vec<_> = rules.iter().map(|r| r.path.as_str()).collect();
        assert_eq!(paths, ["/from-file", "/inline"]);
        assert!(a.hook_app);
        assert_eq!(a.limit, 100);
    }

    fn hook_for(uri: &str) -> AppHook {
        AppHook {
            vm_service_uri: uri.to_string(),
            os: "macos".to_string(),
            address: "127.0.0.1:1".to_string(),
            patched_clients: 0,
            adb_reverse: None,
            notes: Vec::new(),
        }
    }

    #[test]
    fn rehooking_the_same_app_keeps_its_hook_record() {
        let mut hook = Some(hook_for("ws://a"));
        assert!(take_if_other_app(&mut hook, "ws://a").is_none());
        assert_eq!(hook, Some(hook_for("ws://a")));
        assert_eq!(
            take_if_other_app(&mut hook, "ws://b"),
            Some(hook_for("ws://a"))
        );
        assert!(hook.is_none());
        assert!(take_if_other_app(&mut hook, "ws://b").is_none());
    }

    #[test]
    fn schema_is_strict_and_lists_actions() {
        let d = definition();
        assert_eq!(d.input_schema["additionalProperties"], json!(false));
        assert_eq!(d.input_schema["required"], json!(["action"]));
        assert_eq!(
            d.input_schema["properties"]["action"]["enum"],
            json!(ACTIONS)
        );
    }
}
