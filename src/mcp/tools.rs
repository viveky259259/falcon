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

fn execute_analyze(args: &Value) -> Result<Value, String> {
    let args: ReviewArgs = parse_args("review", args)?;
    let path = args.path;
    let path = PathBuf::from(&path);

    let mut config = crate::config::FalconConfig::load(&path)
        .map_err(|e| format!("Failed to load config: {}", e))?;

    if let Some(preset_name) = args.preset.as_deref() {
        let p = crate::plugins::presets::get_preset(preset_name)
            .ok_or_else(|| crate::plugins::presets::unknown_preset_message(preset_name))?;
        config.rules = p.rules;
    }

    let falcon =
        crate::Falcon::new(config).map_err(|e| format!("Failed to initialize Falcon: {}", e))?;
    let report = falcon
        .analyze(&path)
        .map_err(|e| format!("Analysis failed: {}", e))?;

    let issues: Vec<Value> = report
        .issues
        .iter()
        .map(|i| {
            serde_json::json!({
                "rule": i.rule,
                "message": i.message,
                "severity": format!("{:?}", i.severity),
                "file": i.file.to_string_lossy(),
                "line": i.line,
                "column": i.column
            })
        })
        .collect();

    Ok(serde_json::json!({
        "file_count": report.file_count,
        "issue_count": issues.len(),
        "issues": issues
    }))
}

fn execute_ai_score(args: &Value) -> Result<Value, String> {
    let args: ReviewArgs = parse_args("falcon_ai_score", args)?;
    let path = args.path;
    let path = PathBuf::from(&path);

    let score = crate::ai_score::score::calculate_ai_score(&path)
        .map_err(|e| format!("Score calculation failed: {}", e))?;

    Ok(serde_json::json!({
        "overall": score.overall,
        "grade": score.grade.to_string(),
        "resource_safety": { "score": score.resource_safety.score, "findings": score.resource_safety.findings },
        "error_handling": { "score": score.error_handling.score, "findings": score.error_handling.findings },
        "type_safety": { "score": score.type_safety.score, "findings": score.type_safety.findings },
        "security": { "score": score.security.score, "findings": score.security.findings },
        "convention_match": { "score": score.convention_match.score, "findings": score.convention_match.findings },
        "complexity": { "score": score.complexity.score, "findings": score.complexity.findings },
        "file_count": score.file_count,
        "total_issues": score.total_issues,
        "hardcoded_credentials": score.hardcoded_credentials,
        "production_ready": score.readiness() == crate::ai_score::score::Readiness::ProductionReady
    }))
}

fn execute_check_file(args: &Value) -> Result<Value, String> {
    let args: LintFileArgs = parse_args("lint_file", args)?;
    let LintFileArgs {
        file_path,
        source,
        project_root,
    } = args;
    let file_path = PathBuf::from(&file_path);
    let use_cache = source.is_none() && project_root.is_none();

    let source = if let Some(src) = source {
        src
    } else {
        std::fs::read_to_string(&file_path).map_err(|e| format!("Failed to read file: {}", e))?
    };

    if let Some(project_root) = project_root {
        let sdk = crate::sdk::FalconSdk::new();
        let sdk_issues = sdk
            .analyze_source_with_project_context(
                &source,
                &file_path.to_string_lossy(),
                &project_root,
            )
            .map_err(|e| format!("Analysis failed: {}", e))?;

        let issue_list: Vec<Value> = sdk_issues
            .iter()
            .map(|i| {
                serde_json::json!({
                    "rule": i.rule,
                    "message": i.message,
                    "severity": i.severity,
                    "line": i.line,
                    "column": i.column
                })
            })
            .collect();

        return Ok(serde_json::json!({
            "file": file_path.to_string_lossy(),
            "issue_count": issue_list.len(),
            "issues": issue_list
        }));
    }

    let cache = use_cache.then(|| McpCache::for_file(&file_path));
    if let Some(cache) = &cache {
        if let Some(value) = cache.load_lint_file(&file_path, &source) {
            return Ok(value);
        }
    }

    let result = analyze_lint_file_source(&file_path, &source)?;
    if let Some(cache) = &cache {
        if let Err(err) = cache.store_lint_file(&file_path, &source, &result) {
            log::warn!(
                "failed to store MCP lint_file cache for {}: {}",
                file_path.display(),
                err
            );
        }
    }
    Ok(result)
}

fn analyze_lint_file_source(file_path: &Path, source: &str) -> Result<Value, String> {
    let mut parser =
        crate::parser::DartParser::new().map_err(|e| format!("Parser init failed: {}", e))?;
    let tree = parser
        .parse(source)
        .ok_or_else(|| "Failed to parse Dart source".to_string())?;

    let config = crate::config::FalconConfig::default();
    let mut registry = crate::rules::RuleRegistry::new();
    registry.register_defaults(&config);

    let issues = registry.check(tree.root_node(), source, file_path);

    let metrics = crate::metrics::calculate_file_metrics(tree.root_node(), source, &config.metrics);
    let mut all_issues = issues;
    all_issues.extend(metrics.violations());

    let issue_list: Vec<Value> = all_issues
        .iter()
        .map(|i| {
            serde_json::json!({
                "rule": i.rule,
                "message": i.message,
                "severity": format!("{:?}", i.severity),
                "line": i.line,
                "column": i.column
            })
        })
        .collect();

    Ok(serde_json::json!({
        "file": file_path.to_string_lossy(),
        "issue_count": issue_list.len(),
        "issues": issue_list
    }))
}

fn execute_explain_rule(args: &Value) -> Result<Value, String> {
    let args: ExplainArgs = parse_args("explain", args)?;
    let rule = args.rule;

    match crate::ai::explain::explain_rule(&rule) {
        Some(explanation) => Ok(serde_json::json!({
            "rule": explanation.name,
            "category": explanation.category,
            "severity": explanation.severity,
            "summary": explanation.summary,
            "why": explanation.why,
            "bad_example": explanation.bad_example,
            "good_example": explanation.good_example,
            "exceptions": explanation.exceptions
        })),
        None => Err(format!("Unknown rule: {}", rule)),
    }
}

fn execute_fix(args: &Value) -> Result<Value, String> {
    let args: FixSafeArgs = parse_args("fix_safe", args)?;
    let path = args.path;
    let path = PathBuf::from(&path);

    let config = crate::config::FalconConfig::load(&path)
        .map_err(|e| format!("Failed to load config: {}", e))?;
    let falcon = crate::Falcon::new(config).map_err(|e| format!("Failed to initialize: {}", e))?;
    let report = falcon
        .analyze(&path)
        .map_err(|e| format!("Analysis failed: {}", e))?;

    let fixes = crate::ai::fix::generate_fixes(&report.issues, &path);

    let fix_list: Vec<Value> = fixes
        .iter()
        .filter(|f| f.auto_fixable)
        .map(|f| {
            serde_json::json!({
                "rule": f.rule,
                "file": f.file.to_string_lossy(),
                "line": f.line,
                "original": f.original,
                "replacement": f.replacement,
                "description": f.description
            })
        })
        .collect();

    let preview = args.preview;
    if !preview {
        let applied = crate::ai::fix::apply_fixes(&fixes);
        Ok(serde_json::json!({
            "applied": applied,
            "fixes": fix_list
        }))
    } else {
        Ok(serde_json::json!({
            "preview": true,
            "fix_count": fix_list.len(),
            "fixes": fix_list
        }))
    }
}

fn execute_conventions(args: &Value) -> Result<Value, String> {
    let args: ReviewArgs = parse_args("falcon_conventions", args)?;
    let path = args.path;
    let path = PathBuf::from(&path);

    let report = crate::ai_score::convention::detect_conventions(&path)
        .map_err(|e| format!("Convention detection failed: {}", e))?;

    serde_json::to_value(&report).map_err(|e| format!("Serialization failed: {}", e))
}

fn execute_provenance(args: &Value) -> Result<Value, String> {
    let args: ReviewArgs = parse_args("falcon_provenance", args)?;
    let path = args.path;
    let path = PathBuf::from(&path);

    let results = crate::ai_score::provenance::analyze_project_provenance(&path)
        .map_err(|e| format!("Provenance analysis failed: {}", e))?;
    let summary = crate::ai_score::provenance::summarize_provenance(&results);

    Ok(serde_json::json!({
        "total_files": summary.total_files,
        "human_files": summary.human_files,
        "ai_files": summary.ai_files,
        "codegen_files": summary.codegen_files,
        "unknown_files": summary.unknown_files,
        "ai_percentage": summary.ai_percentage
    }))
}

fn execute_lint_diff(args: &Value) -> Result<Value, String> {
    let args: LintDiffArgs = parse_args("lint_diff", args)?;
    let path = args.path;
    let root = PathBuf::from(&path);
    let base_ref = args.base_ref;

    let changed_files = crate::review::pr_review::changed_dart_files(&root, &base_ref)
        .map_err(|e| e.to_string())?;

    if changed_files.is_empty() {
        return Ok(serde_json::json!({
            "path": path,
            "base_ref": base_ref,
            "changed_file_count": 0,
            "file_count": 0,
            "issue_count": 0,
            "changed_files": [],
            "issues": []
        }));
    }

    let config = crate::config::FalconConfig::load(&root)
        .map_err(|e| format!("Failed to load config: {}", e))?;
    let falcon =
        crate::Falcon::new(config).map_err(|e| format!("Failed to initialize Falcon: {}", e))?;
    let report = falcon
        .analyze_files_with_project_context(&root, &changed_files)
        .map_err(|e| format!("Diff analysis failed: {}", e))?;

    let issues: Vec<Value> = report
        .issues
        .iter()
        .map(|i| {
            serde_json::json!({
                "rule": i.rule,
                "message": i.message,
                "severity": format!("{:?}", i.severity),
                "file": i.file.to_string_lossy(),
                "line": i.line,
                "column": i.column
            })
        })
        .collect();
    let changed_file_values: Vec<Value> = changed_files
        .iter()
        .map(|f| {
            let display_path = f.strip_prefix(&root).unwrap_or(f);
            serde_json::json!(display_path.to_string_lossy())
        })
        .collect();

    let mut out = serde_json::json!({
        "path": path,
        "base_ref": base_ref,
        "changed_file_count": changed_file_values.len(),
        "file_count": report.file_count,
        "issue_count": issues.len(),
        "changed_files": changed_file_values,
        "issues": issues
    });
    if args.triage {
        let sources: Vec<(String, String)> = changed_files
            .iter()
            .filter_map(|f| {
                let full = if f.is_absolute() {
                    f.clone()
                } else {
                    root.join(f)
                };
                let text = std::fs::read_to_string(&full).ok()?;
                Some((
                    full.strip_prefix(&root)
                        .unwrap_or(&full)
                        .display()
                        .to_string(),
                    text,
                ))
            })
            .collect();
        let triage = crate::review::triage::triage(&report.issues, &sources, &root);
        let mut value = serde_json::to_value(&triage).map_err(|e| e.to_string())?;
        value["markdown"] = serde_json::json!(crate::review::triage::to_markdown(&triage));
        out["review"] = value;
    }
    Ok(out)
}

/// The Trust gate's actual condition, factored out so it can be tested as a
/// pure truth table (see `remote_execute_refused_truth_table` below) rather
/// than only indirectly through `execute_doctor`'s early-return control
/// flow — a test that only ever supplies malformed args to `execute_doctor`
/// can pass whether this returns `true` unconditionally for `Trust::Remote`
/// or only when `execute` is also `true`, because a parse error short-circuits
/// before this is ever reached either way. Calling this directly closes that
/// gap.
fn remote_execute_refused(execute: bool, trust: Trust) -> bool {
    execute && trust == Trust::Remote
}

/// The `doctor` MCP tool: diagnose by default, execute only when explicitly
/// asked and only when the transport is trusted to run installers.
///
/// The trust check runs before anything else touches the machine — parsing
/// `decisions`/`only` and building `DoctorOptions` never runs a fix, but
/// `crate::doctor::execute` shells out and downloads, so a `Remote` caller
/// must be refused before that path is ever reached, not partway through it.
fn execute_doctor(args: &Value, trust: Trust) -> Result<Value, String> {
    let parsed: DoctorArgs =
        serde_json::from_value(args.clone()).map_err(|e| format!("invalid doctor args: {}", e))?;

    if remote_execute_refused(parsed.execute, trust) {
        return Err(
            "executing a fix is not permitted over this transport; run `falcon doctor --fix` \
             locally, or call this tool from the MCP stdio server"
                .to_string(),
        );
    }

    let opts = crate::doctor::DoctorOptions {
        root: PathBuf::from(&parsed.path),
        fix: parsed.execute,
        yes: true,
        dry_run: false,
        only: parsed.only.clone(),
        skip: vec![],
        channel: parsed.decisions.get("flutter.channel").cloned(),
        flutter_version: parsed.decisions.get("flutter.version").cloned(),
        dir: parsed.decisions.get("flutter.dir").map(PathBuf::from),
        json: false,
        // MCP stdio speaks JSON-RPC over stdout; any println! reached while
        // applying a fix would corrupt that stream. See `DoctorOptions::silent`.
        silent: true,
        // MCP has no CLI-level equivalent of --offline today; the manifest
        // fetch stays on for this transport.
        offline: false,
    };

    if !parsed.execute {
        let diagnosis = crate::doctor::diagnose(&opts).map_err(|e| e.to_string())?;
        return serde_json::to_value(&diagnosis).map_err(|e| e.to_string());
    }

    let report = crate::doctor::execute(&opts).map_err(|e| e.to_string())?;
    serde_json::to_value(&report).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests;
