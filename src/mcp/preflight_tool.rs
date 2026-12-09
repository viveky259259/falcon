//! The `preflight` MCP tool: is Flutter, a device, the project and the app
//! ready? Cheap enough to call before any screenshot.
//!
//! Over `Trust::Remote` (the HTTP bridge) it is refused like the other
//! runtime tools, even though it changes nothing: it runs `flutter`, lists
//! the machine's devices and talks to the app's local debug port.

use serde::Deserialize;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

use super::runtime_tools::refuse_remote;
use super::schema::JSON_SCHEMA_DRAFT_07;
use super::tools::ToolDefinition;
use crate::doctor::Trust;
use crate::runtime::preflight::{self, PreflightOptions};

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct PreflightArgs {
    #[serde(default)]
    path: Option<String>,
    #[serde(default)]
    attach: Option<String>,
    /// Defaults to true only when no run_app app is running.
    #[serde(default)]
    devices: Option<bool>,
}

pub fn definition() -> ToolDefinition {
    ToolDefinition {
        name: "preflight".to_string(),
        description: "Call first, and instead of a screenshot when you only need to know the state: in a few seconds reports whether a Flutter SDK and devices are available, the project's pub get state, whether run_app's app is running (device, uptime, VM Service, current route, last reload, recent errors) and next_steps to take. Read-only.".to_string(),
        input_schema: json!({
            "$schema": JSON_SCHEMA_DRAFT_07,
            "type": "object",
            "additionalProperties": false,
            "properties": {
                "path": { "type": "string", "description": "Flutter project directory. Defaults to the run_app project, else '.'" },
                "attach": { "type": "string", "description": "VM Service URI of a debug app not started by run_app" },
                "devices": { "type": "boolean", "description": "List devices with `flutter devices` (about 2-3s). Default: only when no run_app app is running" }
            }
        }),
    }
}

pub fn execute(args: &Value, trust: Trust) -> Result<Value, String> {
    refuse_remote(trust, "preflight")?;
    let a: PreflightArgs = serde_json::from_value(args.clone())
        .map_err(|e| format!("Invalid preflight arguments: {e}"))?;
    let session = super::app_session::preflight_snapshot(a.path.as_deref().map(Path::new));
    let path = a
        .path
        .map(PathBuf::from)
        .or_else(|| session.as_ref().map(|s| s.project.clone()))
        .unwrap_or_else(|| PathBuf::from("."));
    let report = preflight::run(PreflightOptions {
        path,
        attach: a
            .attach
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty()),
        list_devices: a
            .devices
            .unwrap_or(!session.as_ref().is_some_and(|s| s.running)),
        session,
    });
    serde_json::to_value(report).map_err(|e| format!("Failed to encode report: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refused_remotely_and_strict_about_args() {
        let err = execute(&json!({}), Trust::Remote).unwrap_err();
        assert!(err.contains("not permitted"), "{err}");
        let err = execute(&json!({"bogus": 1}), Trust::Local).unwrap_err();
        assert!(err.contains("bogus"), "{err}");
        assert_eq!(definition().input_schema["additionalProperties"], false);
    }

    /// No session and no devices listing: only the project and SDK checks
    /// run, and the call still answers.
    #[test]
    fn answers_without_a_session() {
        let dir = tempfile::tempdir().unwrap();
        let v = execute(
            &json!({"path": dir.path().display().to_string(), "devices": false}),
            Trust::Local,
        )
        .unwrap();
        assert_eq!(v["session"]["state"], "none");
        assert_eq!(v["project"]["status"], "missing");
        assert_eq!(v["devices"]["status"], "skipped");
        assert_eq!(v["ready"], false);
        assert!(v["next_steps"][0].as_str().is_some());
    }
}
