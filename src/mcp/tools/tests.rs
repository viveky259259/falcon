
use super::*;
use serde_json::json;
use std::path::Path;
use std::process::Command;

/// Tools safe to dispatch with empty args in a test: each fails fast on
/// a missing argument. `doctor` and `stop_app` would do real work.
const DISPATCH_PROBES: &[&str] = &[
    "lint_file",
    "lint_diff",
    "review",
    "explain",
    "fix_safe",
    "score",
    "generate_tests",
    "screenshot",
    "interact",
    "run_flow",
    "mock_api",
    "app_metrics",
    "verify",
];

/// The MCP score must agree with `falcon score`: a hardcoded credential
/// is never production ready, whatever the number.
#[test]
fn ai_score_is_not_production_ready_with_a_hardcoded_credential() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("pubspec.yaml"), "name: app\n").unwrap();
    std::fs::create_dir(dir.path().join("lib")).unwrap();
    std::fs::write(
        dir.path().join("lib/config.dart"),
        "class Config {\n  static const String password = 'hunter2-real-value';\n}\n",
    )
    .unwrap();
    let out = execute_ai_score(&json!({"path": dir.path().to_string_lossy()})).unwrap();
    assert!(out["hardcoded_credentials"].as_u64().unwrap() >= 1, "{out}");
    assert_eq!(out["production_ready"], false, "{out}");
}

#[test]
fn review_rejects_an_unknown_preset() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.dart"), "void main() {}\n").unwrap();
    let err = execute_analyze(&json!({
        "path": dir.path().to_string_lossy(),
        "preset": "bogus"
    }))
    .unwrap_err();
    assert!(err.contains("Unknown preset 'bogus'"), "{err}");
    assert!(err.contains("strict"), "{err}");
}

#[test]
fn list_tools_matches_the_canonical_surface() {
    let tools = list_tools();
    let names: Vec<&str> = tools.iter().map(|t| t.name.as_str()).collect();
    assert_eq!(names, CANONICAL_TOOLS, "advertised tools and their order");
    for canon in CANONICAL_TOOLS {
        assert!(
            names.contains(canon),
            "missing canonical tool '{}' in list_tools()",
            canon
        );
    }
    // No old names should appear in discovery.
    for (old, _) in DEPRECATED_TOOLS {
        assert!(
            !names.contains(old),
            "deprecated tool '{}' must not appear in list_tools()",
            old
        );
    }
}

#[test]
fn list_tools_have_valid_input_schemas() {
    for tool in list_tools() {
        let schema = &tool.input_schema;
        assert_eq!(
            schema.get("type").and_then(|v| v.as_str()),
            Some("object"),
            "tool '{}' inputSchema must have type=object",
            tool.name
        );
        assert!(
            schema.get("properties").is_some(),
            "tool '{}' inputSchema must declare properties",
            tool.name
        );
    }
}

#[test]
fn canonical_names_are_dispatchable() {
    // Use intentionally-bad args so handlers exit early without doing work.
    // We only assert that we DO NOT get the "Unknown tool" error path.
    for name in DISPATCH_PROBES {
        let result = execute_tool(name, &json!({}), Trust::Local);
        if let Err(e) = &result {
            assert!(
                !e.starts_with("Unknown tool"),
                "canonical tool '{}' returned Unknown tool error: {}",
                name,
                e
            );
        }
    }
}

#[test]
fn remote_listing_hides_runtime_tools_and_dispatch_refuses_them() {
    let remote: Vec<String> = list_tools_for(Trust::Remote)
        .into_iter()
        .map(|t| t.name)
        .collect();
    for name in CANONICAL_TOOLS.iter().filter(|n| is_runtime_tool(n)) {
        assert!(
            !remote.contains(&name.to_string()),
            "{name} listed remotely"
        );
        let err = execute_tool(name, &json!({}), Trust::Remote).unwrap_err();
        assert!(err.contains("not permitted"), "{name}: {err}");
    }
    assert!(remote.contains(&"lint_file".to_string()));
    assert_eq!(list_tools_for(Trust::Local).len(), CANONICAL_TOOLS.len());
}

#[test]
fn deprecated_score_and_conventions_point_at_new_names() {
    assert_eq!(canonical_tool_name("falcon_ai_score"), Some("score"));
    assert_eq!(
        canonical_tool_name("falcon_conventions"),
        Some("conventions")
    );
    assert_eq!(canonical_tool_name("interact"), Some("interact"));
    assert_eq!(canonical_tool_name("nope"), None);
}

#[test]
fn deprecated_names_still_dispatchable() {
    for (old, _) in DEPRECATED_TOOLS {
        let result = execute_tool(old, &json!({}), Trust::Local);
        if let Err(e) = &result {
            assert!(
                !e.starts_with("Unknown tool"),
                "deprecated tool '{}' must remain dispatchable (alias path), got: {}",
                old,
                e
            );
        }
    }
}

#[test]
fn unknown_tool_returns_clear_error() {
    let result = execute_tool("totally_made_up_tool", &json!({}), Trust::Local);
    match result {
        Err(e) => assert!(
            e.starts_with("Unknown tool"),
            "expected 'Unknown tool' prefix, got: {}",
            e
        ),
        Ok(v) => panic!("expected error for unknown tool, got Ok({:?})", v),
    }
}

#[test]
fn lint_diff_analyzes_changed_dart_files() {
    let repo = temp_git_repo();
    let lib = repo.path().join("lib");
    std::fs::create_dir_all(&lib).unwrap();
    std::fs::write(lib.join("main.dart"), "class Good {}\n").unwrap();
    std::fs::write(repo.path().join("README.md"), "initial\n").unwrap();
    git(repo.path(), &["add", "."]);
    git(repo.path(), &["commit", "-m", "initial"]);

    std::fs::write(
        lib.join("main.dart"),
        "class badName {\n  void run() {\n    print('debug');\n  }\n}\n",
    )
    .unwrap();
    std::fs::write(repo.path().join("README.md"), "changed\n").unwrap();
    git(repo.path(), &["add", "."]);
    git(repo.path(), &["commit", "-m", "change Dart file"]);

    let result = execute_tool(
        "lint_diff",
        &json!({ "path": repo.path().to_string_lossy(), "base_ref": "HEAD~1" }),
        Trust::Local,
    )
    .expect("lint_diff should analyze changed Dart files");

    assert_eq!(
        result.get("changed_file_count"),
        Some(&json!(1)),
        "lint_diff should ignore non-Dart changed files: {:?}",
        result
    );
    assert_eq!(result.get("file_count"), Some(&json!(1)));
    assert!(
        result
            .get("changed_files")
            .and_then(|v| v.as_array())
            .is_some_and(|files| files.contains(&json!("lib/main.dart"))),
        "changed_files should include lib/main.dart: {:?}",
        result
    );
    assert!(
        result
            .get("issue_count")
            .and_then(|v| v.as_u64())
            .unwrap_or_default()
            > 0,
        "changed Dart file should be analyzed and report issues: {:?}",
        result
    );
}

#[test]
fn lint_diff_triage_returns_a_review() {
    let repo = temp_git_repo();
    let lib = repo.path().join("lib");
    std::fs::create_dir_all(&lib).unwrap();
    std::fs::write(lib.join("main.dart"), "class Good {}\n").unwrap();
    git(repo.path(), &["add", "."]);
    git(repo.path(), &["commit", "-m", "initial"]);
    std::fs::write(
        lib.join("main.dart"),
        "class Api {\n  final String apiKey = 'sk_live_abcdef1234567890';\n}\n",
    )
    .unwrap();
    git(repo.path(), &["add", "."]);
    git(repo.path(), &["commit", "-m", "add key"]);
    let result = execute_lint_diff(&json!({
        "path": repo.path().to_string_lossy(),
        "base_ref": "HEAD~1",
        "triage": true
    }))
    .unwrap();
    let review = &result["review"];
    assert_eq!(review["verdict"], "request_changes", "{result}");
    assert!(review["must_fix"][0]["rule"] == "avoid-hardcoded-credentials");
    assert!(review["markdown"]
        .as_str()
        .unwrap()
        .contains("## Falcon review: Request changes"));
    let plain =
        execute_lint_diff(&json!({"path": repo.path().to_string_lossy(), "base_ref": "HEAD~1"}))
            .unwrap();
    assert!(plain.get("review").is_none());
}

#[test]
fn lint_diff_defaults_base_ref() {
    let repo = temp_git_repo();
    git(repo.path(), &["commit", "--allow-empty", "-m", "initial"]);

    let result = execute_tool(
        "lint_diff",
        &json!({ "path": repo.path().to_string_lossy() }),
        Trust::Local,
    )
    .expect_err("missing default origin/main should surface git diff error");
    assert!(
        result.contains("origin/main...HEAD"),
        "default base ref should be origin/main in git error: {}",
        result
    );

    let result = execute_tool(
        "lint_diff",
        &json!({ "path": repo.path().to_string_lossy(), "base_ref": "HEAD" }),
        Trust::Local,
    )
    .expect("explicit HEAD base should work");
    assert_eq!(result.get("base_ref"), Some(&json!("HEAD")));
}

fn temp_git_repo() -> tempfile::TempDir {
    let repo = tempfile::tempdir().unwrap();
    git(repo.path(), &["init"]);
    git(
        repo.path(),
        &["config", "user.email", "falcon@example.test"],
    );
    git(repo.path(), &["config", "user.name", "Falcon Test"]);
    repo
}

fn git(root: &Path, args: &[&str]) {
    let output = Command::new("git")
        .args(args)
        .current_dir(root)
        .output()
        .unwrap_or_else(|e| panic!("failed to run git {:?}: {}", args, e));
    assert!(
        output.status.success(),
        "git {:?} failed\nstdout:\n{}\nstderr:\n{}",
        args,
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn deprecated_tools_table_covers_all_old_names() {
    // Sanity: every old name must have an entry in DEPRECATED_TOOLS.
    let old_names: Vec<&str> = DEPRECATED_TOOLS.iter().map(|(o, _)| *o).collect();
    for expected in &[
        "falcon_check_file",
        "falcon_analyze",
        "falcon_explain_rule",
        "falcon_fix",
        "falcon_ai_score",
        "falcon_conventions",
        "falcon_provenance",
    ] {
        assert!(
            old_names.contains(expected),
            "DEPRECATED_TOOLS missing entry for '{}'",
            expected
        );
    }
}

/// The Trust gate's full truth table, exercised directly against
/// `remote_execute_refused` rather than through `execute_doctor`'s
/// early-return control flow. A test that only ever hands
/// `execute_doctor` malformed args (missing `path`) can't distinguish
/// "refused only when execute is true" from "refused for any Remote
/// call" — a parse error short-circuits before the gate runs either
/// way. This asserts the condition itself, for all four combinations.
#[test]
fn remote_execute_refused_truth_table() {
    assert!(
        remote_execute_refused(true, Trust::Remote),
        "execute:true over Trust::Remote must be refused"
    );
    assert!(
        !remote_execute_refused(true, Trust::Local),
        "execute:true over Trust::Local must be permitted"
    );
    assert!(
        !remote_execute_refused(false, Trust::Remote),
        "diagnosis (execute:false) over Trust::Remote must be permitted"
    );
    assert!(
        !remote_execute_refused(false, Trust::Local),
        "diagnosis (execute:false) over Trust::Local must be permitted"
    );
}
