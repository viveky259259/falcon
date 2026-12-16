use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::time::Instant;

use super::cache::McpCache;
use super::schema::{
    doctor_input_schema, explain_input_schema, fix_safe_input_schema, lint_diff_input_schema,
    lint_file_input_schema, review_input_schema, DoctorArgs, ExplainArgs, FixSafeArgs,
    LintDiffArgs, LintFileArgs, ReviewArgs,
};
use crate::doctor::Trust;

mod analysis;
mod doctor;

use analysis::*;
use doctor::*;

/// MCP tool definitions for Falcon.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolDefinition {
    pub name: String,
    pub description: String,
    #[serde(rename = "inputSchema")]
    pub input_schema: Value,
}

/// Deprecated MCP tool names retained as aliases for one release.
///
/// Mapping is `(old_name, Some(new_name))` when there's a direct equivalent,
/// or `(old_name, None)` when no canonical replacement exists (legacy callers
/// keep working, but the tool is no longer advertised in discovery).
pub const DEPRECATED_TOOLS: &[(&str, Option<&str>)] = &[
    ("falcon_check_file", Some("lint_file")),
    ("falcon_analyze", Some("review")),
    ("falcon_explain_rule", Some("explain")),
    ("falcon_fix", Some("fix_safe")),
    ("falcon_ai_score", Some("score")),
    ("falcon_conventions", Some("conventions")),
    ("falcon_provenance", None),
];

/// Every canonical tool name, in the order `tools/list` advertises them.
pub const CANONICAL_TOOLS: &[&str] = &[
    "lint_file",
    "lint_diff",
    "review",
    "explain",
    "fix_safe",
    "doctor",
    "score",
    "conventions",
    "generate_tests",
    "preflight",
    "run_app",
    "stop_app",
    "reload",
    "screenshot",
    "widget_tree",
    "interact",
    "run_flow",
    "mock_api",
    "logs",
    "tree_diff",
    "app_metrics",
    "journey",
    "verify",
    "generate_report",
];

/// The advertised surface: static analysis tools, then tools that run and
/// drive the app. `CANONICAL_TOOLS` pins the names and their order.
pub fn list_tools() -> Vec<ToolDefinition> {
    let mut tools = static_tools();
    tools.push(super::test_gen_tool::definition());
    tools.push(super::preflight_tool::definition());
    let runtime = super::runtime_inspect::definitions();
    let (start, observe): (Vec<_>, Vec<_>) = runtime
        .into_iter()
        .partition(|t| matches!(t.name.as_str(), "run_app" | "stop_app" | "reload"));
    tools.extend(start);
    tools.push(ToolDefinition {
        name: "screenshot".to_string(),
        description: super::runtime_tools::SCREENSHOT_DESCRIPTION.to_string(),
        input_schema: super::runtime_tools::screenshot_input_schema(),
    });
    let (tree, rest): (Vec<_>, Vec<_>) = observe.into_iter().partition(|t| t.name == "widget_tree");
    tools.extend(tree);
    tools.push(super::interact_tool::definition());
    tools.push(super::flow_tool::definition());
    tools.push(super::mock_tool::definition());
    tools.extend(rest);
    tools.push(super::report_tool::definition());
    tools
}

fn path_only_schema(description: &str) -> Value {
    serde_json::json!({
        "$schema": super::schema::JSON_SCHEMA_DRAFT_07,
        "type": "object",
        "properties": { "path": { "type": "string", "description": description } },
        "required": ["path"]
    })
}

fn static_tools() -> Vec<ToolDefinition> {
    vec![
        ToolDefinition {
            name: "lint_file".to_string(),
            description: "Analyze a single Dart file for lint issues. Faster than full project analysis. Use after generating or modifying code.".to_string(),
            input_schema: lint_file_input_schema(),
        },
        ToolDefinition {
            name: "lint_diff".to_string(),
            description: "Analyze only Dart files changed relative to a base git ref (default: origin/main). With triage:true, also returns a review: a verdict, must-fix bugs, should-fix risks, style counts and checks to make by hand, plus Markdown ready to post.".to_string(),
            input_schema: lint_diff_input_schema(),
        },
        ToolDefinition {
            name: "review".to_string(),
            description: "Run Falcon static analysis on a Flutter/Dart project. Returns issues with rule name, severity, file, line, and message.".to_string(),
            input_schema: review_input_schema(),
        },
        ToolDefinition {
            name: "explain".to_string(),
            description: "Explain a Falcon lint rule with examples, rationale, and fix suggestions.".to_string(),
            input_schema: explain_input_schema(),
        },
        ToolDefinition {
            name: "fix_safe".to_string(),
            description: "Generate auto-fix suggestions for lint issues in a project. Returns original and replacement code. Safe by default (preview-only).".to_string(),
            input_schema: fix_safe_input_schema(),
        },
        ToolDefinition {
            name: "doctor".to_string(),
            description: "Diagnose the project's Flutter toolchain and install what is missing. Call with just `path` to get every check's status plus the questions each fix needs (channel, version, install directory), each option carrying the reason it is suggested. Call again with `execute: true` and `decisions` filled in to perform the install.".to_string(),
            input_schema: doctor_input_schema(),
        },
        ToolDefinition {
            name: "score".to_string(),
            description: "Score the project 0-100 for AI code quality across six dimensions (resource safety, error handling, type safety, security, convention match, complexity), with findings per dimension.".to_string(),
            input_schema: path_only_schema("Path to the Flutter/Dart project directory"),
        },
        ToolDefinition {
            name: "conventions".to_string(),
            description: "Detect the project's own conventions (state management, naming, structure, imports) so generated code can match them.".to_string(),
            input_schema: path_only_schema("Path to the Flutter/Dart project directory"),
        },
    ]
}

/// The surface as seen from a given transport. Remote callers (the HTTP
/// bridge) see `doctor` described as diagnosis-only, because remote
/// execution is refused by the `Trust` gate in `execute_doctor`, and never
/// see the runtime tools, which are refused outright over that transport.
pub fn list_tools_for(trust: Trust) -> Vec<ToolDefinition> {
    let mut tools = list_tools();
    if trust == Trust::Remote {
        tools.retain(|tool| !is_runtime_tool(&tool.name));
        for tool in tools.iter_mut() {
            if tool.name == "doctor" {
                tool.description =
                    "Diagnose the project's Flutter toolchain (diagnosis only over this transport; \
                     installing is refused)"
                        .to_string();
            }
        }
    }
    tools
}

/// Execute a tool by name with the given arguments.
///
/// Accepts both the new canonical names and the deprecated old names. When an
/// old name is used we log a deprecation warning and route to the same handler.
///
/// `trust` says how much the caller is trusted: `Trust::Local` for the CLI
/// and the MCP stdio server, `Trust::Remote` for the unauthenticated HTTP
/// bridge. It gates `doctor`'s `execute: true` path — see `execute_doctor`.
pub fn execute_tool(name: &str, args: &Value, trust: Trust) -> Result<Value, String> {
    let started = Instant::now();
    let canonical_name = canonical_tool_name(name);
    let result = execute_tool_inner(name, args, trust);
    super::telemetry::record_mcp_tool_invocation(
        name,
        canonical_name,
        result.is_ok(),
        started.elapsed(),
    );
    result
}

/// Tools that act on a running app, the local toolchain or write a session
/// artefact; refused and hidden over `Trust::Remote`. `preflight` changes
/// nothing but runs `flutter`, lists local devices and reads the debug port,
/// so it is here with the read-only `widget_tree`, `logs` and `app_metrics`.
pub fn is_runtime_tool(name: &str) -> bool {
    matches!(
        name,
        "preflight"
            | "run_app"
            | "stop_app"
            | "reload"
            | "screenshot"
            | "widget_tree"
            | "interact"
            | "run_flow"
            | "mock_api"
            | "logs"
            | "tree_diff"
            | "app_metrics"
            | "journey"
            | "verify"
            | "generate_report"
    )
}

fn canonical_tool_name(name: &str) -> Option<&'static str> {
    CANONICAL_TOOLS
        .iter()
        .copied()
        .find(|canonical| *canonical == name)
        .or_else(|| {
            DEPRECATED_TOOLS
                .iter()
                .find_map(|(deprecated, canonical)| (*deprecated == name).then_some(*canonical))
                .flatten()
        })
}

fn execute_tool_inner(name: &str, args: &Value, trust: Trust) -> Result<Value, String> {
    // Deprecation routing: log + map old name to handler.
    if let Some((_, new_opt)) = DEPRECATED_TOOLS.iter().find(|(old, _)| *old == name) {
        match new_opt {
            Some(new) => log::warn!(
                "deprecated MCP tool name '{}' \u{2014} use '{}'",
                name,
                new
            ),
            None => log::warn!(
                "deprecated MCP tool name '{}' \u{2014} no canonical replacement; this tool will be removed in a future release",
                name
            ),
        }
    }

    match name {
        // New canonical names.
        "lint_file" => execute_check_file(args),
        "lint_diff" => execute_lint_diff(args),
        "review" => execute_analyze(args),
        "explain" => execute_explain_rule(args),
        "fix_safe" => execute_fix(args),
        "doctor" => execute_doctor(args, trust),
        "score" => execute_ai_score(args),
        "conventions" => execute_conventions(args),
        "generate_tests" => super::test_gen_tool::execute(args, trust),
        "screenshot" => super::runtime_tools::execute_screenshot(args, trust),
        "interact" => super::interact_tool::execute(args, trust),
        "preflight" => super::preflight_tool::execute(args, trust),
        "generate_report" => super::report_tool::execute(args, trust),
        "run_flow" => super::flow_tool::execute(args, trust),
        "mock_api" => super::mock_tool::execute(args, trust),

        // Backward-compat aliases (still dispatchable, not in list_tools()).
        "falcon_check_file" => execute_check_file(args),
        "falcon_analyze" => execute_analyze(args),
        "falcon_explain_rule" => execute_explain_rule(args),
        "falcon_fix" => execute_fix(args),
        "falcon_ai_score" => execute_ai_score(args),
        "falcon_conventions" => execute_conventions(args),
        "falcon_provenance" => execute_provenance(args),

        _ => super::runtime_inspect::dispatch(name, args, trust)
            .unwrap_or_else(|| Err(format!("Unknown tool: {}", name))),
    }
}

fn parse_args<T>(tool: &str, args: &Value) -> Result<T, String>
where
    T: for<'de> Deserialize<'de>,
{
    serde_json::from_value(args.clone()).map_err(|e| format!("Invalid {} arguments: {}", tool, e))
}

#[cfg(test)]
mod tests;
