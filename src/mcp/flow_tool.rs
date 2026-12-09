//! The `run_flow` MCP tool: run a whole multi-step check (taps, typing,
//! waits, assertions, screenshots) against the running app in one call.
//! See `crate::runtime::flow` for the format and the runner.

use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use super::runtime_tools::{
    png_images, refuse_remote, resolve_target, run_async, runtime_schema, temp_output,
    MCP_IMAGES_KEY,
};
use super::tools::ToolDefinition;
use crate::doctor::Trust;
use crate::runtime::flow::{
    self, junit, runner::slug, spec::DeepLinkStep, spec::VarDef, spec::VarSpec, Flow, FlowTarget,
    RunOptions, Step,
};

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RunFlowArgs {
    #[serde(default)]
    attach: Option<String>,
    #[serde(default)]
    path: Option<String>,
    #[serde(default)]
    device: Option<String>,
    #[serde(default)]
    file: Option<String>,
    #[serde(default)]
    steps: Option<Vec<Value>>,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    vars: Option<Value>,
    #[serde(default)]
    continue_on_failure: bool,
    #[serde(default)]
    output_dir: Option<String>,
    #[serde(default)]
    junit: Option<String>,
    #[serde(default = "default_true")]
    include_failure_image: bool,
}

fn default_true() -> bool {
    true
}

pub const DESCRIPTION: &str = "Run a whole multi-step check against the running app in one call and get one compact report: pass/fail overall and per step, with timings. Pass the steps inline (`steps`) or a YAML/JSON flow file (`file`). Steps: tap, long_press, type, scroll, back, wait_for, assert_visible, assert_not_visible, assert_text, screenshot, reload, deeplink; selectors are the same `find` object `interact` takes, plus `index`. A deeplink step ({\"deeplink\": {\"uri\": \"myapp://app/details\", \"cold\": true, \"expect_route\": \"/details\"}}) opens the link like the deep_link tool and fails when the app lands on another route. Example step list: [{\"tap\": {\"find\": {\"text\": \"Sign in\"}}}, {\"type\": {\"find\": {\"key\": \"email\"}, \"text\": \"${EMAIL}\"}}, {\"wait_for\": {\"find\": {\"text\": \"Welcome\"}, \"timeout_ms\": 8000}}, {\"assert_text\": {\"find\": {\"key\": \"greeting\"}, \"contains\": \"Hi\"}}, {\"screenshot\": \"home\"}, \"back\"]. `${VAR}` is replaced from `vars`; a var given as {\"value\": ..., \"secret\": true} (or {\"env\": NAME, \"secret\": true}) never appears in the report. Stops at the first failed step unless continue_on_failure; a failed step reports the error, near matches on screen when its selector missed, and a screenshot. Runs on one app per call: the app from run_app (only one is kept running) or the debug app whose VM Service URI you pass as `attach`. For several devices, call run_flow once per device with that device's `attach` URI. Needs a debug build.";

pub fn definition() -> ToolDefinition {
    ToolDefinition {
        name: "run_flow".to_string(),
        description: DESCRIPTION.to_string(),
        input_schema: runtime_schema(
            json!({
                "device": { "type": "string", "description": "Device id for the `flutter screenshot` fallback" },
                "steps": {
                    "type": "array",
                    "description": "The flow's steps, in order. Each is a keyword (\"back\", \"reload\", \"screenshot\") or a one-key object such as {\"tap\": {\"find\": {\"text\": \"OK\"}}}; add \"name\" to label a step in the report",
                    "items": { "type": ["object", "string"] }
                },
                "name": { "type": "string", "description": "Name for an inline flow (default 'flow')" },
                "file": { "type": "string", "description": "A flow file (.yaml, .yml or .json) instead of `steps`; relative paths are looked up in the project first" },
                "vars": {
                    "type": "object",
                    "description": "Variables for ${NAME}: a string, or {\"value\": ..., \"env\": NAME, \"secret\": true}. These override the file's vars; a var the file marks secret stays secret",
                    "additionalProperties": { "type": ["string", "number", "boolean", "object"] }
                },
                "continue_on_failure": { "type": "boolean", "default": false, "description": "Run every step even after one fails" },
                "output_dir": { "type": "string", "description": "Where screenshots go. Defaults to a new temp directory" },
                "junit": { "type": "string", "description": "Also write a JUnit XML report to this file" },
                "include_failure_image": { "type": "boolean", "default": true, "description": "Return the first failure's screenshot inline" }
            }),
            &[],
        ),
    }
}

pub fn execute(args: &Value, trust: Trust) -> Result<Value, String> {
    refuse_remote(trust, "run_flow")?;
    let a: RunFlowArgs = serde_json::from_value(args.clone())
        .map_err(|e| format!("Invalid run_flow arguments: {}", e))?;
    let mut flow = build_flow(&a)?;
    if let Some(extra) = a.vars.clone() {
        merge_vars(&mut flow, extra)?;
    }
    let vars = flow::prepare_vars(&flow, &BTreeMap::new()).map_err(|e| format!("{e:#}"))?;
    let (uri, project) = resolve_target(a.attach.as_deref(), a.path.as_deref())?;
    let screenshot_dir = a
        .output_dir
        .as_deref()
        .map(PathBuf::from)
        .unwrap_or_else(|| temp_output("falcon-mcp-flows", &slug(&vars.mask(&flow.name)), ""));
    let opts = RunOptions {
        continue_on_failure: a.continue_on_failure,
        screenshot_dir: screenshot_dir.clone(),
        screenshot_on_failure: true,
    };
    let target = FlowTarget {
        uri,
        project,
        device: a.device.clone(),
    };
    let opener = link_opener(a.path.clone(), a.device.clone());
    let result = run_async("run_flow", deadline_secs(&flow), async {
        flow::run_on_target_with(&flow, &vars, target, &opts, Some(opener)).await
    })?;
    if let Some(junit_path) = &a.junit {
        write_file(
            Path::new(junit_path),
            &junit::render(std::slice::from_ref(&result)),
        )?;
    }
    let mut out =
        serde_json::to_value(&result).map_err(|e| format!("Failed to encode result: {}", e))?;
    out["output_dir"] = json!(screenshot_dir.display().to_string());
    if a.include_failure_image {
        let shot = result
            .first_failure()
            .and_then(|s| s.screenshot.as_ref())
            .map(PathBuf::from);
        if let Some(images) = shot.and_then(|p| png_images(&[p]).ok()) {
            out[MCP_IMAGES_KEY] = images;
        }
    }
    Ok(out)
}

/// Runs a `deeplink` step through the `deep_link` tool, which may restart
/// and re-attach the app, and returns the app's VM Service URI afterwards.
fn link_opener(path: Option<String>, device: Option<String>) -> flow::LinkOpener {
    std::sync::Arc::new(move |step: &DeepLinkStep| {
        let args = super::deeplink_tool::DeepLinkArgs {
            uri: step.uri.clone(),
            cold: step.cold,
            expect_route: step.expect_route.clone(),
            path: path.clone(),
            device: device.clone(),
            timeout_ms: step.timeout_ms,
        };
        let result = super::deeplink_tool::open(&args).map_err(|e| anyhow::anyhow!(e))?;
        let project = path.as_deref().map(Path::new);
        let uri = super::app_attach::session_info(project)
            .map_err(|e| anyhow::anyhow!(e))?
            .and_then(|s| s.uri)
            .ok_or_else(|| anyhow::anyhow!("No app is running after the deep link"))?;
        Ok(flow::LinkOutcome {
            uri,
            failure: super::deeplink_tool::step_failure(&result),
        })
    })
}

/// The flow from `steps` or `file`; exactly one must be given.
fn build_flow(a: &RunFlowArgs) -> Result<Flow, String> {
    match (&a.steps, &a.file) {
        (Some(steps), None) => {
            let mut value = json!({ "steps": steps });
            if let Some(name) = &a.name {
                value["name"] = json!(name);
            }
            flow::from_value(value).map_err(|e| format!("Invalid flow: {e:#}"))
        }
        (None, Some(file)) => {
            if a.name.is_some() {
                return Err("`name` is for inline `steps`; a flow file names itself".to_string());
            }
            flow::load(&locate(file, a.path.as_deref())).map_err(|e| format!("{e:#}"))
        }
        (Some(_), Some(_)) => Err("Pass either `steps` or `file`, not both".to_string()),
        (None, None) => Err(
            "run_flow needs `steps` (the flow inline) or `file` (a YAML/JSON flow file)"
                .to_string(),
        ),
    }
}

/// A relative flow file is looked up in the project directory first.
fn locate(file: &str, project: Option<&str>) -> PathBuf {
    let path = PathBuf::from(file);
    if path.is_relative() {
        let project = project
            .map(PathBuf::from)
            .or_else(super::app_session::current_project);
        if let Some(candidate) = project.map(|p| p.join(&path)) {
            if candidate.is_file() {
                return candidate;
            }
        }
    }
    path
}

/// Add `extra` to the flow's variables. A variable the flow marks secret
/// stays secret when the caller overrides it, with a plain value or with a
/// `{ value, env }` object that leaves `secret` out.
fn merge_vars(flow: &mut Flow, extra: Value) -> Result<(), String> {
    let extra = flow::spec::parse_vars(Some(extra)).map_err(|e| format!("{e:#}"))?;
    for (name, spec) in extra {
        let was_secret = flow.vars.get(&name).is_some_and(VarSpec::is_secret);
        let spec = match spec {
            VarSpec::Value(value) if was_secret => VarSpec::Spec(VarDef {
                value: Some(value),
                env: None,
                secret: true,
            }),
            VarSpec::Spec(mut def) if was_secret => {
                def.secret = true;
                VarSpec::Spec(def)
            }
            other => other,
        };
        flow.vars.insert(name, spec);
    }
    Ok(())
}

/// Enough time for every step: its own wait plus room for settling.
fn deadline_secs(flow: &Flow) -> u64 {
    let per_step: u64 = flow
        .steps
        .iter()
        .map(|s| match &s.step {
            Step::WaitFor(w) => 30 + w.timeout_ms / 1000,
            Step::Reload(_) | Step::Scroll(_) => 150,
            Step::Deeplink(d) => 180 + d.timeout_ms / 1000,
            _ => 30,
        })
        .sum();
    (60 + per_step).min(1800)
}

fn write_file(path: &Path, text: &str) -> Result<(), String> {
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("Cannot create {}: {}", parent.display(), e))?;
    }
    std::fs::write(path, text).map_err(|e| format!("Cannot write {}: {}", path.display(), e))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(v: Value) -> RunFlowArgs {
        serde_json::from_value(v).unwrap()
    }

    #[test]
    fn needs_exactly_one_of_steps_or_file() {
        let err = execute(&json!({}), Trust::Local).unwrap_err();
        assert!(err.contains("`steps`") && err.contains("`file`"), "{err}");
        let err = build_flow(&args(json!({"steps": ["back"], "file": "f.yaml"}))).unwrap_err();
        assert!(err.contains("not both"), "{err}");
    }

    #[test]
    fn inline_steps_build_a_flow() {
        let flow = build_flow(&args(json!({
            "name": "smoke",
            "steps": [{"tap": {"find": {"text": "OK"}}}, "back"]
        })))
        .unwrap();
        assert_eq!(flow.name, "smoke");
        assert_eq!(flow.steps.len(), 2);
        let err = build_flow(&args(json!({"steps": [{"tap": {}}]}))).unwrap_err();
        assert!(
            err.contains("Invalid flow") && err.contains("step 1"),
            "{err}"
        );
    }

    #[test]
    fn a_flow_file_is_read() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("smoke.yaml"),
            "name: smoke\nsteps:\n  - back\n",
        )
        .unwrap();
        let flow = build_flow(&args(json!({
            "file": "smoke.yaml",
            "path": dir.path().to_string_lossy()
        })))
        .unwrap();
        assert_eq!(flow.name, "smoke");
        let err = build_flow(&args(json!({"file": "/no/such/flow.yaml"}))).unwrap_err();
        assert!(err.contains("Cannot read flow file"), "{err}");
    }

    #[test]
    fn overriding_a_secret_keeps_it_secret() {
        let mut flow = flow::from_value(json!({
            "vars": {"PW": {"value": "a", "secret": true}},
            "steps": ["back"]
        }))
        .unwrap();
        merge_vars(&mut flow, json!({"PW": "override", "PIN": 1234})).unwrap();
        assert!(flow.vars["PW"].is_secret());
        assert_eq!(flow.vars["PIN"], VarSpec::Value("1234".into()));
    }

    #[test]
    fn overriding_a_secret_with_an_object_keeps_it_secret() {
        let mut flow = flow::from_value(json!({
            "vars": {"CODE": {"value": "a", "secret": true}},
            "steps": ["back"]
        }))
        .unwrap();
        merge_vars(
            &mut flow,
            json!({"CODE": {"value": "4321"}, "OTHER": {"env": "HOME"}}),
        )
        .unwrap();
        assert!(flow.vars["CODE"].is_secret());
        assert!(!flow.vars["OTHER"].is_secret());
        let VarSpec::Spec(def) = &flow.vars["CODE"] else {
            panic!("expected a spec");
        };
        assert_eq!(def.value.as_deref(), Some("4321"));
    }

    #[test]
    fn undefined_vars_and_unknown_args_are_refused_before_attaching() {
        let err = execute(
            &json!({"steps": [{"tap": {"find": {"text": "${X}"}}}]}),
            Trust::Local,
        )
        .unwrap_err();
        assert!(err.contains("undefined variable"), "{err}");
        let err = execute(&json!({"steps": ["back"], "retries": 2}), Trust::Local).unwrap_err();
        assert!(err.contains("unknown field"), "{err}");
    }

    #[test]
    fn remote_is_refused_and_unreachable_app_is_an_error() {
        let err = execute(&json!({"steps": ["back"]}), Trust::Remote).unwrap_err();
        assert!(err.contains("not permitted"), "{err}");
        let err = execute(
            &json!({"steps": ["back"], "attach": "http://127.0.0.1:1/x=/"}),
            Trust::Local,
        )
        .unwrap_err();
        assert!(err.starts_with("run_flow failed"), "{err}");
    }

    #[test]
    fn deadline_grows_with_waits_and_is_capped() {
        let flow = flow::from_value(json!({"steps": [
            "back",
            {"wait_for": {"find": {"text": "a"}, "timeout_ms": 60000}}
        ]}))
        .unwrap();
        assert_eq!(deadline_secs(&flow), 60 + 30 + 90);
        let many = flow::from_value(json!({"steps": vec!["reload"; 50]})).unwrap();
        assert_eq!(deadline_secs(&many), 1800);
    }
}
