//! Handlers for the static analysis tools: analyze, score, check, explain, fix, diff.

use super::*;

pub(super) fn execute_analyze(args: &Value) -> Result<Value, String> {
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

pub(super) fn execute_ai_score(args: &Value) -> Result<Value, String> {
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

pub(super) fn execute_check_file(args: &Value) -> Result<Value, String> {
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

pub(super) fn analyze_lint_file_source(file_path: &Path, source: &str) -> Result<Value, String> {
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

pub(super) fn execute_explain_rule(args: &Value) -> Result<Value, String> {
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

pub(super) fn execute_fix(args: &Value) -> Result<Value, String> {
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

pub(super) fn execute_conventions(args: &Value) -> Result<Value, String> {
    let args: ReviewArgs = parse_args("falcon_conventions", args)?;
    let path = args.path;
    let path = PathBuf::from(&path);

    let report = crate::ai_score::convention::detect_conventions(&path)
        .map_err(|e| format!("Convention detection failed: {}", e))?;

    serde_json::to_value(&report).map_err(|e| format!("Serialization failed: {}", e))
}

pub(super) fn execute_provenance(args: &Value) -> Result<Value, String> {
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

pub(super) fn execute_lint_diff(args: &Value) -> Result<Value, String> {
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
